use super::*;
use crate::sync::replica::ack_test::{Pins, edit, initial, install};

#[test]
fn held_ancestor_blocks_an_edit_under_an_unchanged_parent() -> Result<()> {
    let mut local = Workspace::default();
    local
        .profile_bindings
        .insert("Default".into(), crate::model::ProfileId([1; 16]));
    local.create_space("w", "Home", "home").unwrap();
    local
        .create_folder("outer", "Outer", "home:pinned", 0, &[])
        .unwrap();
    local
        .create_folder("inner", "Inner", "outer", 0, &[])
        .unwrap();
    let before = local.clone();
    local
        .create_folder("leaf", "Leaf", "inner", 0, &[])
        .unwrap();
    let intent = changes(&before, &local, &BTreeSet::new(), None)?.unwrap();
    assert!(intent.depends_on(&BTreeSet::from(["outer".into()]), &local)?);
    assert!(!intent.depends_on(&BTreeSet::from(["unrelated".into()]), &local)?);
    Ok(())
}

#[test]
fn prepared_batch_must_fit_the_writers_full_day() -> Result<()> {
    let (m, _, mut pin) = initial();
    for i in 2..=8 {
        pin.stored.members.push((public_key(&[i; 32]), [i; 16]));
    }
    let mut p = Prepared {
        placements: Vec::new(),
        cost: 5672,
        slot: Slot {
            scope: m.scope,
            author: m.signer,
            incarnation: [1; 16],
            sequence: 1,
            operation: [1; 16],
            expires: 0,
        },
        clock: Clock::default(),
        dependencies: array([]),
        reads: array([]),
        writes: array([]),
        rows: array([]),
    };
    assert!(p.fits(&pin, 0)?);
    p.cost += 1;
    assert!(!p.fits(&pin, 0)?);
    Ok(())
}

#[test]
fn review_counts_match_a_model_of_the_operations() -> Result<()> {
    use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
    type Model = Vec<Vec<(Key, BTreeSet<Group>)>>;
    let mut seen = [0usize; 6];
    for seed in 0..300u64 {
        let mut rng = StdRng::seed_from_u64(seed);
        let db = Connection::open_in_memory()?;
        let pins = Pins::default();
        install(&db, &pins)?;
        db.execute_batch(
            "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
        )?;
        let mut mac = Replica::open(&db, &pins)?;
        let mut model: Model = vec![];
        for step in 0..25 {
            match rng.gen_range(0..6) {
                0 | 1 => {
                    let mut keys: Vec<_> = (0..8).collect();
                    keys.shuffle(&mut rng);
                    keys.truncate(rng.gen_range(1..5));
                    let ops: Vec<_> = keys
                        .iter()
                        .map(|k| {
                            let mut op = edit(&format!("k{k}"));
                            op.body = Some(format!("{step}").into_bytes());
                            op
                        })
                        .collect();
                    let before = ops
                        .iter()
                        .map(|op| {
                            model.iter().flatten().any(|(k, _)| *k == op.key).then(|| {
                                mac.image
                                    .queue
                                    .iter()
                                    .rev()
                                    .flat_map(|i| i.ops.iter())
                                    .find(|o| o.key == op.key)
                                    .unwrap()
                                    .body
                                    .clone()
                                    .unwrap()
                            })
                        })
                        .collect();
                    mac.enqueue(ops, before, vec![])?;
                    let intent = mac.image.queue.back().unwrap();
                    let id = *intent.edits.keys().next().unwrap();
                    model.push(
                        intent
                            .ops
                            .iter()
                            .map(|op| (op.key.clone(), BTreeSet::from([id])))
                            .collect(),
                    );
                    seen[0] += 1;
                }
                2 if mac.image.queue.len() > 1 => {
                    let next = mac.image.queue[1].clone();
                    mac.image.queue[0].plan = Plan::Open;
                    let mut first = mac.image.queue[0].clone();
                    if first.combine(&next) {
                        first.id = crypto::random()?;
                        mac.image.queue.drain(..2);
                        mac.image.queue.push_front(first);
                        let b = model.remove(1);
                        for (k, ids) in b {
                            if let Some(p) = model[0].iter_mut().find(|p| p.0 == k) {
                                p.1.extend(ids)
                            } else {
                                model[0].push((k, ids))
                            }
                        }
                        seen[1] += 1;
                    }
                }
                3 if !mac.image.queue.is_empty() => {
                    let at = rng.gen_range(0..mac.image.queue.len());
                    let whole = mac.image.queue[at].clone();
                    if whole.ops.len() < 2 {
                        continue;
                    }
                    let mut order: Vec<usize> = (0..whole.ops.len()).collect();
                    order.shuffle(&mut rng);
                    let cut = rng.gen_range(1..order.len());
                    let rows = model.remove(at);
                    mac.image.queue.remove(at);
                    for half in [&order[cut..], &order[..cut]] {
                        let mut part = whole.part(half)?;
                        part.plan = Plan::Open;
                        mac.image.queue.insert(at, part);
                        model.insert(at, half.iter().map(|&i| rows[i].clone()).collect());
                    }
                    mac.save()?;
                    seen[2] += 1;
                }
                4 if !mac.image.queue.is_empty() => {
                    mac.image.rebase_held(&Workspace::default())?;
                    let mut next: Vec<(Key, BTreeSet<Group>)> = Vec::new();
                    for (k, ids) in model.drain(..).flatten() {
                        if let Some(p) = next.iter_mut().find(|p| p.0 == k) {
                            p.1.extend(ids);
                        } else {
                            next.push((k, ids));
                        }
                    }
                    model.push(next);
                    mac.save()?;
                    seen[3] += 1;
                }
                5 if !mac.image.queue.is_empty() => {
                    let drop: BTreeSet<_> = (0..8)
                        .filter(|_| rng.gen_bool(0.3))
                        .map(|k| Key::v1("future", &format!("k{k}")))
                        .collect();
                    for intent in &mut mac.image.queue {
                        for op in &mut intent.ops {
                            op.verb = if drop.contains(&op.key) {
                                Verb::Restore
                            } else {
                                Verb::Put
                            }
                        }
                        intent.id = crypto::random()?;
                    }
                    mac.discard_due(drop.clone())?;
                    for rows in &mut model {
                        rows.retain(|(k, _)| !drop.contains(k))
                    }
                    model.retain(|v| !v.is_empty());
                    seen[4] += 1;
                }
                _ => {}
            }
            let actual: Model = mac
                .image
                .queue
                .iter()
                .map(|i| {
                    assert!(
                        i.edits
                            .values()
                            .all(|s| !s.is_empty() && s.iter().all(|&n| n < i.ops.len())),
                        "seed {seed} step {step}"
                    );
                    i.ops
                        .iter()
                        .enumerate()
                        .map(|(n, op)| {
                            (
                                op.key.clone(),
                                i.edits
                                    .iter()
                                    .filter(|(_, s)| s.contains(&n))
                                    .map(|(id, _)| *id)
                                    .collect(),
                            )
                        })
                        .collect()
                })
                .collect();
            assert_eq!(actual, model, "seed {seed} step {step}");
            let ids = model
                .iter()
                .flatten()
                .flat_map(|r| &r.1)
                .collect::<BTreeSet<_>>()
                .len();
            assert_eq!(mac.pending(), ids);
            mac.save()?;
            assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, ids as u64);
            if rng.gen_bool(0.3) {
                mac = Replica::open(&db, &pins)?;
                assert_eq!(mac.pending(), ids);
                seen[5] += 1;
            }
        }
    }
    assert!(seen.into_iter().all(|n| n > 0));
    Ok(())
}

#[test]
fn reverting_an_edit_inherits_the_latest_local_body() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let op = edit("tab");
    mac.queue(vec![op.clone()], vec![])?;
    let mut source = mac.image.queue.pop_front().unwrap();
    source.local.insert(op.key.clone(), Some(b"false".to_vec()));
    let mut merged = source.part(&[])?;
    merged
        .history
        .insert(op.key.clone(), vec![(b"true".to_vec(), vec![])]);
    merged.track_edit(&source, 0, &op, Some(b"true"), &Workspace::default())?;
    assert_eq!(merged.local, source.local);
    Ok(())
}

#[test]
fn deletion_waits_for_held_items_below_shared_folders() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), crate::model::ProfileId([1; 16]));
    local.create_space("w", "Gone", "gone").unwrap();
    let root = local.spaces.iter().find(|s| s.id == "gone").unwrap().pinned.clone();
    for id in ["near", "middle", "far", "archived", "below", "one", "two", "orphan"] {
        local.create_folder(id, id, &root, 0, &[]).unwrap();
    }
    let parents = BTreeMap::from([("middle", "near"), ("far", "middle"), ("below", "archived"), ("one", "two"), ("two", "one"), ("orphan", "missing")]);
    let device = [3; 32];
    let mut ops = Vec::new();
    for (key, mut body) in records::project(&local)? {
        if key.kind == "item" {
            let mut item: records::ItemBody = serde_json::from_slice(&body)?;
            if let Some(&parent) = parents.get(key.id.as_str()) { item.membership.parent = Some(parent.into()); }
            if key.id == "archived" {
                item.state = records::ItemState::Archived;
                item.archived_at = Some(1);
            }
            body = serde_json::to_vec(&item)?;
        }
        ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
    }
    mac.image.state.merge_verified(crate::sync::merge::Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 }, &[], Clock { millis: 1, counter: 0, device }, ops)?;
    mac.queue(vec![Operation { key: Key::v1("space", "gone"), verb: Verb::Delete, body: None }], vec![])?;
    let deletion = mac.image.queue[0].clone();
    for (id, waits) in [("near", true), ("middle", true), ("far", true), ("below", false), ("one", false), ("orphan", false), ("absent", false)] {
        assert_eq!(mac.waits_for(&deletion, &BTreeSet::from([id.into()]), &local)?, waits, "{id}");
    }
    mac.queue(vec![Operation { key: Key::v1("item", "near"), verb: Verb::Delete, body: None }], vec![])?;
    let folder_deletion = mac.image.queue.back().unwrap();
    assert!(mac.waits_for(folder_deletion, &BTreeSet::from(["far".into()]), &local)?);
    assert!(!mac.waits_for(folder_deletion, &BTreeSet::from(["below".into()]), &local)?);
    Ok(())
}

fn folder_send(members: u8, count: usize) -> Result<Option<bool>> {
    use crate::model::{ItemKind, ProfileId, ProfileName};
    use crate::sync::initial::{Choices, publication_operations, remote_records, replica_preview};
    let mut base = Workspace::default();
    base.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    base.profile_names.insert("Default".into(), ProfileName { name: "Home".into(), user_renamed: true });
    base.create_space("w", "Home", "home").unwrap();
    base.create_space("w", "Extra", "extra").unwrap();
    base.create_tab("w", "https://example.com/").unwrap();
    let tab = base.selected("w").unwrap().to_owned();
    base.profile_bindings.insert("Profile 1".into(), ProfileId([5; 16]));
    base.profile_names.insert("Profile 1".into(), base.profile_names["Default"].clone());
    for op in base.create_space_in_profile_ops("Live", "live", "Profile 1").unwrap() {
        base.apply(&op);
    }
    base.create_folder("folder", "Docs", "extra:pinned", 0, std::slice::from_ref(&tab)).unwrap();
    for i in 1..count {
        let mut item = base.items[&tab].clone();
        item.id = format!("tab-{i:05}");
        item.title = Some(format!("Pinned article {i}"));
        item.membership.order = format!("V{i:08}z");
        item.kind = ItemKind::Tab {
            url: format!("https://example.com/articles/{}", item.id),
            saved_title: Some(format!("Article number {}", item.id)),
        };
        base.last_selected.insert(item.id.clone(), 1_800_000_000_000);
        base.items.insert(item.id.clone(), item);
    }
    let mut shared = base.clone();
    shared.delete_space("extra").unwrap();
    shared.delete_space("home").unwrap();
    shared.profile_names.remove("Default");
    shared.profile_bindings.remove("Default");
    shared.retired_profiles.insert(ProfileId([4; 16]));
    let mut state = State::default();
    let mut seen: Vec<merge::Dot> = vec![];
    let dot = |n: u8, seq| merge::Dot { epoch: 1, device: [n; 32], incarnation: [n + 100; 16], seq };
    let publish = |state: &mut State, before: &Workspace, after: &Workspace, dot: merge::Dot, seen: &[merge::Dot], millis| -> Result<()> {
        let clock = Clock { millis, counter: 0, device: dot.device };
        let current = remote_records(state);
        let mut fields = vec![];
        for op in publication_operations(changes(before, after, &BTreeSet::new(), None)?.unwrap().ops, &current, clock)? {
            fields.extend(records::expand(&op, current.get(&op.key).map(Vec::as_slice))?);
        }
        state.merge_verified(dot, seen, clock, fields)
    };
    for n in 3..members {
        state.advance_verified(dot(n, 1), &[], Clock { millis: 1, counter: 0, device: [n; 32] })?;
        seen.push(dot(n, 1));
    }
    publish(&mut state, &Workspace::default(), &base, dot(1, 1), &seen, 1_800_000_000_000)?;
    seen.push(dot(1, 1));
    let prior = state.clone();
    publish(&mut state, &base, &shared, dot(2, 1), &seen, 1_800_000_000_001)?;
    seen.push(dot(2, 1));
    let mut choices = Choices::default();
    choices.kept.insert(crate::sync::wire::hex(&[4; 16]), crate::sync::wire::hex(&[7; 16]));
    let review = replica_preview([42; 16], &base, &choices, &state, Some(&prior))?;
    assert!(review.conflicts.is_empty());

    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let me = mac.image.pin.stored.local;
    for n in 1..members { mac.image.pin.stored.members.push(([n; 32], [n + 100; 16])); }
    mac.image.pin.stored.members.sort();
    let mut parent = mac.image.pin.manifest()?;
    parent.positions = array(seen.iter().map(|d| array([bytes(d.device), bytes(d.incarnation), uint(d.seq), bytes([0; 32])])));
    mac.image.state = state;
    let moved = |key: &Key| matches!(key.kind.as_str(), "item" | "last_selected") && (key.id == "folder" || key.id == tab || key.id.starts_with("tab-"));
    let expand = |rows: Vec<Operation>, state: &State, clock| -> Result<Vec<Operation>> {
        let current = remote_records(state);
        let mut fields = vec![];
        for op in publication_operations(rows, &current, clock)? {
            fields.extend(records::expand(&op, current.get(&op.key).map(Vec::as_slice))?);
        }
        Ok(fields)
    };
    if !review.ready() { return Ok(None); }
    let (rows, rest): (Vec<_>, Vec<_>) = review.batches.iter().flatten().cloned().partition(|op| moved(&op.key));
    assert_eq!(rows.iter().filter(|op| op.key.kind == "item").count(), count + 1);
    let (dot, deps) = mac.image.next_position(&parent)?;
    let clock = mac.image.state.high_water().advance(None, 1_800_000_100_000, me)?;
    let fields = expand(rest, &mac.image.state, clock)?;
    mac.image.state.merge_verified(dot, &deps, clock, fields)?;
    seen.push(dot);
    seen.sort_by_key(|d| d.device);
    parent.positions = array(seen.iter().map(|d| array([bytes(d.device), bytes(d.incarnation), uint(d.seq), bytes([0; 32])])));
    let clock = mac.image.state.high_water().advance(None, 1_800_000_200_000, me)?;
    let fields = expand(rows, &mac.image.state, clock)?;
    let intent = Intent {
        history: BTreeMap::new(), edits: BTreeMap::new(), plan: Plan::Open, id: [1; 16], ops: vec![], before: vec![],
        references: vec![], action: Action::Edit, local: BTreeMap::new(), expires: 0,
    };
    let keys = ItemKeys::new(&[2; 32], [42; 16], 1);
    let packet = mac.image.prepare(&keys, None, &parent, &intent, fields, clock)?;
    Ok(Some(packet.fits(&mac.image.pin, 0)?))
}

#[test]
fn an_approved_folder_move_fits_in_one_send() -> Result<()> {
    for (members, count) in [(3, 401), (5, 288), (8, 224)] {
        assert_eq!(folder_send(members, count)?, Some(true), "{members} Macs, {count} tabs");
    }
    assert_ne!(folder_send(8, 339)?, Some(false), "approved a folder that the sender holds");
    Ok(())
}

#[test]
fn profile_changes_and_deletions_keep_their_read_dependencies_and_send_order() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let old = Key::v1("profile_name", &hex(&[1; 16]));
    let new = Key::v1("profile_name", &hex(&[2; 16]));
    let retired = Key::v1("profile_deletion", &old.id);
    let name = |key| Operation {
        key, verb: Verb::Put, body: Some(br#"{"name":"Work","user_renamed":true}"#.to_vec()),
    };
    let device = [3; 32];
    mac.image.state.merge_verified(
        crate::sync::merge::Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 },
        &[], Clock { millis: 1, counter: 0, device }, vec![name(old.clone())],
    )?;
    let refs = vec![old.clone(), Key::v1("space", "work")];
    mac.queue(vec![
        Operation { key: old.clone(), verb: Verb::Delete, body: None },
        name(new.clone()),
        Operation { key: retired.clone(), verb: Verb::Put, body: Some(b"true".to_vec()) },
    ], refs.clone())?;
    assert_eq!(mac.image.queue[0].part(&[1])?.references, refs);
    mac.queue(vec![edit("a"), edit("b")], vec![])?;
    mac.image.rebase_held(&Workspace::default())?;
    let batches: Vec<_> = mac.image.queue.iter().map(|intent| {
        (intent.ops.iter().map(|op| op.key.clone()).collect::<Vec<_>>(), intent.references.clone())
    }).collect();
    assert_eq!(batches, vec![
        (vec![new], refs.clone()),
        (vec![retired], refs.clone()),
        (vec![edit("a").key, edit("b").key], vec![]),
        (vec![old], refs),
    ]);
    Ok(())
}
