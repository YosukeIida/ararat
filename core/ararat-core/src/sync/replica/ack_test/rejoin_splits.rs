use super::*;
use crate::model::SplitSide;
use crate::sync::initial::{Choice, Choices, Preview, Resolution, exclude_local_edits, remote_records, review_workspace};

fn tab(id: &str) -> Key { Key::v1("item", id) }

fn split_workspace() -> Workspace {
    let mut ws = first_join_workspace();
    with_split(&mut ws);
    ws
}

fn add_private(ws: &mut Workspace, beside: &str, side: SplitSide) -> Key {
    let (_, added) = ws.add_split_pane(beside, side).unwrap();
    ws.set_tab_url(&added.pane, "https://private.test/").unwrap();
    tab(&added.pane)
}

fn shared_part(ws: &Workspace, saved: &BTreeSet<Key>) -> Result<Workspace> {
    let mut records = records::project(ws)?;
    let mut excluded = saved.clone();
    exclude_local_edits(&mut records, &mut excluded)?;
    let mut shared = ws.clone();
    for key in excluded.iter().filter(|key| key.kind == "item") { shared.items.remove(&key.id); }
    for item in shared.items.values_mut() {
        if let crate::model::ItemKind::Split { width_factors, .. } = &mut item.kind {
            width_factors.retain(|(pane, _)| !excluded.contains(&tab(pane)));
        }
    }
    Ok(shared)
}

fn items(records: &records::Projection) -> Result<BTreeMap<String, records::ItemBody>> {
    records.iter().filter(|(key, _)| key.kind == "item").map(|(key, raw)| {
        let Some(records::Body::Item(item)) = records::parse(key, raw)? else { unreachable!() };
        Ok((key.id.clone(), item))
    }).collect()
}

fn group_of(shared: &Workspace) -> Result<State> {
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), shared, 1, None)?;
    Ok(state)
}

fn rejoin(local: &Workspace, saved: &BTreeSet<Key>, state: State, prior: Option<&State>) -> Result<(Workspace, State, Preview, BTreeSet<Key>)> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(local.to_ops())?;
    let db = Connection::open(&path)?;
    for key in saved { db.execute("INSERT INTO sync_local_key VALUES (?1,?2)", [&key.kind, &key.id])?; }
    if let Some(prior) = prior {
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), prior.clone())?;
    }
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    if prior.is_some() {
        store.with_replica(|mac| { mac.image.removed = true; mac.save() })?;
    }
    let widths = Resolution { key: tab("split"), field: "kind".into(), choice: Choice::Local };
    let preview = install_rejoin(&store, dir.path(), Map::default(), state.clone(), Choices { values: vec![widths], ..Default::default() })?;
    let here = store.replica_local()?;
    here.check_tree().unwrap();
    let keys = super::super::super::store::local_keys(&db)?;
    let base = if state.winning().is_empty() { Workspace::default() } else { shared_part(local, saved)? };
    let after = published_join(state, &base, &preview)?;
    Ok((here, after, preview, keys))
}

fn check(name: &str, local: &Workspace, saved: &BTreeSet<Key>, here: &Workspace, after: &State, preview: &Preview, keys: &BTreeSet<Key>) -> Result<()> {
    assert_eq!(pages(here, false), pages(local, false), "{name}: open pages");
    assert_eq!(pages(here, true), pages(local, true), "{name}: archived pages");
    let there = remote_records(after);
    let text = format!("{:?}", there.iter().map(|(k, v)| (k, String::from_utf8_lossy(v))).collect::<Vec<_>>());
    assert!(!text.contains("private.test"), "{name}: private page sent");
    for key in saved {
        assert!(!text.contains(&key.id) && !text.contains(&preview.mapping.id(&key.id)), "{name}: private id sent");
        assert!(keys.contains(&tab(&preview.mapping.id(&key.id))), "{name}: exclusion lost");
    }
    let mut mine = records::project(here)?;
    let mut excluded = keys.clone();
    exclude_local_edits(&mut mine, &mut excluded)?;
    assert_eq!(&excluded, keys, "{name}: exclusions grow");
    mine.retain(|key, _| !excluded.contains(key));
    let (mine, there) = (items(&mine)?, items(&there)?);
    assert_eq!(mine.keys().collect::<Vec<_>>(), there.keys().collect::<Vec<_>>(), "{name}: shared items differ");
    for (id, item) in &mine {
        assert_eq!((&item.membership.parent, &item.membership.order, item.state), (&there[id].membership.parent, &there[id].membership.order, there[id].state), "{name}: {id}");
    }
    for split in local.items.values().filter(|i| matches!(i.kind, crate::model::ItemKind::Split { .. })) {
        let before: Vec<_> = local.children(&split.id).into_iter().map(|i| preview.mapping.id(&i.id)).collect();
        let now: Vec<_> = here.children(&preview.mapping.id(&split.id)).into_iter().map(|i| i.id.clone()).collect();
        assert_eq!(now, before, "{name}: pane order");
        let old = local.split_factors(&split.id).unwrap();
        let new = here.split_factors(&preview.mapping.id(&split.id)).unwrap();
        for ((_, a), (_, b)) in old.iter().zip(&new) { assert!((a - b).abs() < 1e-9, "{name}: widths {old:?} {new:?}"); }
    }
    Ok(())
}

#[test]
fn rejoining_leaves_every_split_shape_whole_and_syncing() -> Result<()> {
    let mut shapes: Vec<(&str, Workspace, BTreeSet<Key>)> = Vec::new();
    let mut ws = split_workspace();
    let left = add_private(&mut ws, "two", SplitSide::Left);
    let right = add_private(&mut ws, "one", SplitSide::Right);
    shapes.push(("two private panes", ws.clone(), BTreeSet::from([left.clone(), right.clone()])));
    let mut foldered = ws.clone();
    let pinned = foldered.spaces.iter().find(|s| s.id == "home").unwrap().pinned.clone();
    foldered.create_folder("box", "Box", &pinned, 0, &[]).unwrap();
    foldered.move_item("split", "box", 0, false).unwrap();
    assert_eq!(foldered.items["split"].membership.parent.as_deref(), Some("box"));
    shapes.push(("inside a folder", foldered, BTreeSet::from([left.clone(), right.clone()])));
    let mut archived = ws.clone();
    archived.archive_item("split").unwrap();
    shapes.push(("archived", archived, BTreeSet::from([left, right])));
    shapes.push(("every pane private", split_workspace(), BTreeSet::from([tab("one"), tab("two"), tab("split")])));
    for (name, local, saved) in shapes {
        let shared = group_of(&shared_part(&local, &saved)?)?;
        for (group, state, prior) in [
            ("same group", shared.clone(), Some(&shared)),
            ("same group from phrase", shared.clone(), None),
            ("another group", State::default(), None),
        ] {
            let name = format!("{name}, {group}");
            let (here, after, preview, keys) = rejoin(&local, &saved, state, prior)?;
            check(&name, &local, &saved, &here, &after, &preview, &keys)?;
        }
    }
    Ok(())
}

#[test]
fn undoing_the_split_lets_a_page_too_large_to_send_stay_here() -> Result<()> {
    let mut local = split_workspace();
    let shared = group_of(&shared_part(&local, &BTreeSet::from([tab("one")]))?)?;
    local.set_tab_url("one", &format!("https://private.test/{}", "x".repeat(1024 * 1024))).unwrap();
    local.move_item("one", "home:today", 0, false).unwrap();
    assert!(!local.items.contains_key("split"));
    let preview = review_workspace([42; 16], &local, &Choices::default(), &shared, Some(&shared), BTreeSet::from([tab("one")]))?;
    assert!(preview.too_large.is_empty(), "{}", preview.review()?["oversized"]);
    assert_eq!(preview.mapping.id("two"), "two");
    Ok(())
}

#[test]
fn only_the_included_pane_is_sent() -> Result<()> {
    let mut local = split_workspace();
    let left = add_private(&mut local, "two", SplitSide::Left);
    let right = add_private(&mut local, "one", SplitSide::Right);
    let saved = BTreeSet::from([left.clone(), right.clone()]);
    let shared = group_of(&shared_part(&local, &saved)?)?;
    let look = |ws: &_, choices: &_| review_workspace([42; 16], ws, choices, &shared, Some(&shared), saved.clone());
    let first = look(&local, &Choices::default())?;
    let offered = first.review()?["saved_local"].as_array().unwrap().len();
    assert_eq!(offered, 2);
    let mut choices = first.choices;
    assert!(choices.keep_local.remove(&left));
    let next = look(&local, &choices)?;
    assert!(next.added.contains(&left), "{:?}", next.added);
    let sent = |preview: &Preview| preview.batches.iter().flatten().any(|op| op.key.id.contains(&right.id)
        || op.body.as_ref().is_some_and(|raw| String::from_utf8_lossy(raw).contains(&right.id)));
    assert!(!sent(&next));
    local.set_tab_url("spec", "https://moved.test/").unwrap();
    local.create_tab("w", "https://new.test/").unwrap();
    let moved = look(&local, &next.choices)?;
    assert!(moved.added.contains(&left) && !sent(&moved));
    assert!(moved.review()?["saved_local"].as_array().unwrap().len() == 2);
    let mut again = moved.choices.clone();
    again.keep_local.insert(left.clone());
    let kept = look(&local, &again)?;
    assert!(!kept.added.contains(&left) && !sent(&kept));
    let other = review_workspace([43; 16], &local, &moved.choices, &State::default(), None, saved.clone())?;
    assert!(!other.added.contains(&left));
    Ok(())
}

#[test]
fn a_split_given_a_new_id_keeps_its_panes_widths_and_private_page() -> Result<()> {
    let mut local = split_workspace();
    let private = add_private(&mut local, "one", SplitSide::Right);
    local.set_split_factors("split", vec![("two".into(), 1.0), ("one".into(), 3.0), (private.id.clone(), 4.0)]).unwrap();
    let mut other = on_another_mac(&split_workspace());
    other.archive_item("split").unwrap();
    let state = group_of(&other)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let (store, _) = crate::storage::Store::open_pinned(&path, None, std::sync::Arc::new(Pins::default())).unwrap();
    store.write_confirmed(local.to_ops())?;
    let db = Connection::open(&path)?;
    db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&private.id])?;
    let choices = Choices { profiles: BTreeMap::from([("04".repeat(16), "05".repeat(16))]), ..Default::default() };
    let preview = install_rejoin(&store, dir.path(), Map::default(), state.clone(), choices)?;
    let id = |id: &str| preview.mapping.id(id);
    for key in ["split", "one", "two", &private.id] { assert_ne!(id(key), key); }
    let here = store.replica_local()?;
    here.check_tree().unwrap();
    let panes = |ws: &Workspace, split: &str| ws.children(split).into_iter().map(|item| item.id.clone()).collect::<Vec<_>>();
    assert_eq!(panes(&here, &id("split")), panes(&local, "split").iter().map(|pane| id(pane)).collect::<Vec<_>>());
    for (pane, width) in local.split_factors("split").unwrap() {
        assert!(here.split_factors(&id("split")).unwrap().contains(&(id(&pane), width)), "{pane}");
    }
    let there = published_join(state, &other, &preview)?.workspace(&other)?;
    there.check_tree().unwrap();
    assert!(!there.items.contains_key(&id(&private.id)) && !pages(&there, false).contains(&"https://private.test/".to_owned()));
    let mut shared = pages(&here, false);
    shared.retain(|page| page != "https://private.test/");
    assert_eq!(pages(&there, false), shared);
    assert_eq!(there.split_factors(&id("split")).unwrap().iter().map(|(_, width)| *width).collect::<Vec<_>>(), [0.75, 0.25]);
    assert!(super::super::super::store::local_keys(&db)?.is_superset(&preview.local_only));
    assert_eq!(preview.local_only, BTreeSet::from([tab(&id(&private.id))]));
    Ok(())
}

#[test]
fn a_page_too_large_to_send_does_not_block_rejoining_when_it_shares_a_split() -> Result<()> {
    let mut local = split_workspace();
    let shared = group_of(&shared_part(&local, &BTreeSet::from([tab("one")]))?)?;
    local.set_tab_url("one", &format!("https://private.test/{}", "x".repeat(1024 * 1024))).unwrap();
    for (state, prior) in [(shared.clone(), Some(&shared)), (State::default(), None)] {
        let preview = review_workspace([42; 16], &local, &Choices::default(), &state, prior, BTreeSet::from([tab("one")]))?;
        assert!(preview.ready(), "{}", preview.review()?["oversized"]);
    }
    Ok(())
}

#[test]
fn a_width_changed_on_another_mac_asks_nothing_when_rejoining() -> Result<()> {
    let mut local = split_workspace();
    local.set_split_factors("split", vec![("two".into(), 1.0), ("one".into(), 3.0)]).unwrap();
    let private = add_private(&mut local, "one", SplitSide::Right);
    let saved = BTreeSet::from([private.clone()]);
    let base = shared_part(&local, &saved)?;
    let shared = group_of(&base)?;
    local.set_split_factors("split", vec![("two".into(), 0.125), ("one".into(), 0.375), (private.id.clone(), 0.5)]).unwrap();
    let preview = review_workspace([42; 16], &local, &Choices::default(), &shared, Some(&shared), saved.clone())?;
    assert!(preview.ready(), "{}", preview.review()?["questions"]);
    let (here, after, preview, keys) = rejoin(&local, &saved, shared.clone(), Some(&shared))?;
    check("same ratios", &local, &saved, &here, &after, &preview, &keys)?;
    assert_eq!(after.workspace(&base)?.split_factors("split"), base.split_factors("split"));
    local.set_split_factors("split", vec![("two".into(), 0.25), ("one".into(), 0.25), (private.id, 0.5)]).unwrap();
    assert!(!review_workspace([42; 16], &local, &Choices::default(), &shared, Some(&shared), saved)?.ready());
    Ok(())
}

#[test]
fn rejoining_applies_the_chosen_widths_on_both_macs() -> Result<()> {
    check_width_answers(false)
}

#[test]
fn either_answer_about_split_widths_keeps_the_private_pane_here() -> Result<()> {
    check_width_answers(true)
}

fn check_width_answers(with_private: bool) -> Result<()> {
    for choice in [Choice::Local, Choice::Remote] {
        let mut local = split_workspace();
        local.set_split_factors("split", vec![("two".into(), 1.0), ("one".into(), 3.0)]).unwrap();
        let private = with_private.then(|| add_private(&mut local, "one", SplitSide::Right));
        let saved = private.iter().cloned().collect();
        let base = shared_part(&local, &saved)?;
        let shared = group_of(&base)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.sqlite");
        let pins = std::sync::Arc::new(Pins::default());
        crate::storage::Store::open(&path).unwrap().0.write_confirmed(local.to_ops())?;
        let db = Connection::open(&path)?;
        if let Some(key) = &private {
            db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&key.id])?;
        }
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), shared.clone())?;
        let (store, mut current) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
        store.with_replica(|mac| { mac.image.removed = true; mac.save() })?;
        let remaining = if with_private { 0.5 } else { 1.0 };
        let mut factors = vec![("one".into(), remaining / 2.0), ("two".into(), remaining / 2.0)];
        if let Some(key) = &private { factors.push((key.id.clone(), 0.5)); }
        store.write_confirmed(current.set_split_factors("split", factors).unwrap())?;
        let review = review_workspace([42; 16], &current, &Choices::default(), &shared, Some(&shared), saved)?;
        assert!(review.conflicts.iter().any(|q| q.key == tab("split") && q.field == "kind"));
        let choices = Choices { values: vec![Resolution { key: tab("split"), field: "kind".into(), choice }], ..Default::default() };
        let preview = install_rejoin(&store, dir.path(), Map::default(), shared.clone(), choices)?;
        let here = store.replica_local()?;
        let widths = here.split_factors("split").unwrap();
        let after = published_join(shared, &base, &preview)?;
        let there = after.workspace(&base)?;
        let there = there.split_factors("split").unwrap();
        let expected = if choice == Choice::Local { [0.5, 0.5] } else { [0.75, 0.25] };
        assert_eq!(there, [("one".into(), expected[0]), ("two".into(), expected[1])]);
        for (id, width) in there {
            assert!(widths.iter().any(|(pane, w)| pane == &id && (w - width * remaining).abs() < 1e-9));
        }
        let Some(private) = private else { continue };
        assert!(widths.contains(&(preview.mapping.id(&private.id), 0.5)));
        for op in preview.batches.iter().flatten() {
            let raw = String::from_utf8_lossy(op.body.as_deref().unwrap_or_default());
            for hidden in [&private.id, &preview.mapping.id(&private.id)] {
                assert_ne!(&op.key.id, hidden);
                assert!(!raw.contains(hidden) && !raw.contains("private.test"));
            }
        }
        if choice == Choice::Local {
            let records::ItemBodyKind::Split { width_factors, .. } = &items(&remote_records(&after))?["split"].kind else { panic!() };
            assert_eq!(width_factors, &[("one".into(), 0.5), ("two".into(), 0.5)]);
        }
    }
    Ok(())
}
