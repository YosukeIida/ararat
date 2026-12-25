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
