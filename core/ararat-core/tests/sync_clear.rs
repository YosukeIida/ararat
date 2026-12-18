mod sync_support;
mod sync_world;
use ararat_core::model::*;
use sync_world::*;
fn archive_many(world: &mut World, tag: &str, n: usize) -> Vec<Id> {
    let mut ids = Vec::new();
    world.macs[0].edit(|w| {
        let mut ops = Vec::new();
        for k in 0..n {
            ops.extend(
                w.create_tab("w", &format!("https://{tag}{k}.test"))
                    .unwrap(),
            );
            let id = w.selected("w").unwrap().to_owned();
            ops.extend(w.archive_item(&id).unwrap());
            ids.push(id);
        }
        ops
    });
    ids.sort_unstable();
    ids
}
fn clear_rows(w: &World, mac: usize) -> (i64, i64) {
    let db = rusqlite::Connection::open(&w.macs[mac].path).unwrap();
    let n = |q: &str| db.query_row(q, [], |r| r.get::<_, i64>(0)).unwrap();
    (
        n("SELECT count(*) FROM sync_clear"),
        n("SELECT count(*) FROM sync_clear_cursor"),
    )
}
fn advance(world: &mut World) {
    for _ in 0..6 {
        world.converge().unwrap();
        if let Some(w) = world.macs[0].store().sync_advance_clear().unwrap() {
            world.macs[0].workspace = w;
        }
    }
}
fn import_arc(world: &mut World, mac: usize) {
    let json = include_str!("fixtures/arc-sidebar-synthetic.json");
    let m = &mut world.macs[mac];
    let (mut imported, _) =
        ararat_core::import::arc_sidebar(json, None, None, None, Some(Profile::Default), None)
            .unwrap();
    for s in &mut imported.spaces {
        s.profile = Profile::Default;
    }
    imported.profile_names.clear();
    let mut next = m.workspace.clone();
    let mut ops = ararat_core::import::bind_imported_items(&next, &mut imported);
    ops.retain(|op| !matches!(op, Op::Put(Record::Item(i)) if imported.items.contains_key(&i.id)));
    ops.extend(imported.to_ops());
    for op in &ops {
        next.apply(op);
    }
    let conflict = m
        .store()
        .write_import(ops, false, false, world.clock)
        .unwrap();
    assert!(conflict.is_none());
    m.workspace = next;
}

fn clear(w: &mut World, ids: Vec<Id>) -> bool {
    let mac = &mut w.macs[0];
    if let Some(now) = mac.store().confirm_clear(ids).unwrap() {
        mac.workspace = now;
        true
    } else {
        false
    }
}

fn finish(w: &mut World) {
    advance(w);
    assert_eq!(clear_rows(w, 0), (0, 0));
}

fn preview(w: &World) -> Vec<Id> {
    let m = &w.macs[0];
    m.store().sync_clear_preview(m.workspace.clone(), Some(&Profile::Default)).unwrap()
}

#[test]
fn confirmation_records_ids_in_order_even_when_the_list_is_reversed() {
    let mut w = World::new(2);
    let ids = archive_many(&mut w, "order", 65);
    w.converge().unwrap();
    assert!(clear(&mut w, ids.iter().rev().cloned().collect()));
    let db = rusqlite::Connection::open(&w.macs[0].path).unwrap();
    let recorded = db.prepare("SELECT item FROM sync_clear ORDER BY ordinal").unwrap()
        .query_map([], |row| row.get::<_, String>(0)).unwrap()
        .collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(recorded, ids);
    let remaining = w.macs[0].workspace.archive();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, ids[64]);
}

#[test]
fn a_waiting_tab_can_return_locally_or_on_another_mac() {
    for second in [false, true] {
        for mac in 0..2 {
            let mut w = World::new(2);
            let ids = archive_many(&mut w, "a", if second { 2 } else { 66 });
            w.converge().unwrap();
            let back = ids.last().unwrap();
            let purges = w.macs[0]
                .workspace
                .history_purges
                .values()
                .filter(|(_, id, _)| id == back)
                .count();
            assert!(clear(
                &mut w,
                ids[..ids.len() - usize::from(second)].to_vec()
            ));
            if second {
                assert!(!clear(&mut w, vec![back.clone()]));
            }
            assert!(!preview(&w).contains(back));
            w.macs[mac].edit(|x| x.restore_item("w", back).unwrap());
            w.reopen(mac);
            finish(&mut w);
            for m in &w.macs {
                assert!(m.workspace.items.contains_key(back));
                assert!(!m.workspace.is_archived(back));
                assert!(!m.workspace.items.contains_key(&ids[0]));
            }
            assert_eq!(
                w.macs[0]
                    .workspace
                    .history_purges
                    .values()
                    .filter(|(_, id, _)| id == back)
                    .count(),
                purges
            );
        }
    }
}

#[test]
fn undo_and_rearchive_need_a_new_confirmation() {
    let mut w = World::new(2);
    let first = archive_many(&mut w, "a", 1);
    let tab = w.macs[0].open_tab("https://undo.test");
    w.converge().unwrap();
    assert!(clear(&mut w, first));
    let (ops, batch) = w.macs[0].workspace.clear_today("home").unwrap();
    w.macs[0].store().write_confirmed(ops).unwrap();
    assert!(!clear(&mut w, vec![tab.clone()]));
    w.macs[0].edit(|x| x.undo_clear_today("w", &batch, None).unwrap());
    assert!(!w.macs[0].workspace.is_archived(&tab));
    w.macs[0].edit(|x| x.archive_item(&tab).unwrap());
    finish(&mut w);
    assert!(w.macs[0].workspace.is_archived(&tab));
    assert!(clear(&mut w, vec![tab.clone()]));
    finish(&mut w);
    assert!(!w.macs[0].workspace.items.contains_key(&tab));
}

#[test]
fn restoring_a_waiting_split_keeps_both_panes() {
    let mut w = World::new(2);
    let first = archive_many(&mut w, "a", 1);
    let a = w.macs[0].open_tab("https://a.test");
    let b = w.macs[0].open_tab("https://b.test");
    w.macs[0].edit(|x| x.make_split(&a, &b, SplitSide::Right).unwrap().0);
    let split = w.macs[0].workspace.items[&a]
        .membership
        .parent
        .clone()
        .unwrap();
    w.macs[0].edit(|x| x.archive_item(&split).unwrap());
    w.converge().unwrap();
    assert!(clear(&mut w, first));
    assert!(!clear(&mut w, vec![a.clone(), b.clone(), split.clone()]));
    w.macs[0].edit(|x| x.restore_item("w", &split).unwrap());
    finish(&mut w);
    for id in [a, b, split] {
        assert!(w.macs[0].workspace.items.contains_key(&id));
    }
}

#[test]
fn waiting_expiry_is_rechecked_at_relay_time() {
    for action in ["expire", "extend", "select"] {
        let mut w = World::new(2);
        let first = archive_many(&mut w, "a", 1);
        w.macs[0].edit(|x| x.set_archive_after(Profile::Default, ArchiveAfter::Hours12));
        let tab = w.macs[0].open_tab("https://expire.test");
        w.macs[0].open_tab("https://selected.test");
        w.converge().unwrap();
        w.clock += 13 * 3_600_000;
        w.receive(0).unwrap();
        let m = &w.macs[0];
        assert!(!m.workspace.is_archived(&tab));
        assert!(
            m.store()
                .sync_clear_preview(m.workspace.clone(), Some(&Profile::Default))
                .unwrap()
                .contains(&tab)
        );
        assert!(clear(&mut w, first));
        assert!(!clear(&mut w, vec![tab.clone()]));
        assert!(!preview(&w).contains(&tab));
        match action {
            "extend" => {
                w.macs[0].edit(|x| x.set_archive_after(Profile::Default, ArchiveAfter::Days7))
            }
            "select" => w.macs[0].edit(|x| x.select_item("w", &tab).unwrap()),
            _ => {}
        }
        finish(&mut w);
        assert_eq!(
            w.macs[0].workspace.items.contains_key(&tab),
            action != "expire",
            "{action}"
        );
    }
}

#[test]
fn arc_reimport_of_waiting_folder_children_and_of_sent_or_unsent_rows() {
    for mode in ["remote", "unsealed", "lost", "waiting"] {
        let mut w = World::new(2);
        import_arc(&mut w, 0);
        let first = archive_many(&mut w, "a", 1);
        let tab = "tab-spec".to_string();
        w.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
        w.converge().unwrap();
        if mode == "waiting" {
            assert!(clear(&mut w, first));
        }
        assert_eq!(clear(&mut w, vec![tab.clone()]), mode != "waiting");
        if mode == "lost" {
            w.upload(0, Delivery::LostRequest).unwrap();
        }
        if mode == "remote" {
            w.upload(0, Delivery::Acknowledged).unwrap();
            w.receive(1).unwrap();
            assert!(!w.macs[1].workspace.items.contains_key(&tab));
        }
        import_arc(&mut w, usize::from(mode == "remote"));
        w.reopen(0);
        finish(&mut w);
        for mac in &w.macs {
            assert!(mac.workspace.items.contains_key(&tab), "{mode}");
        }
        let next = archive_many(&mut w, "b", 1);
        w.converge().unwrap();
        assert!(clear(&mut w, next.clone()));
        finish(&mut w);
        for m in &w.macs {
            assert!(!m.workspace.items.contains_key(&next[0]));
        }
    }
}

#[test]
fn a_second_confirmation_includes_a_recreated_archive_row() {
    let mut w = World::new(2);
    let ids = archive_many(&mut w, "x", 65);
    w.converge().unwrap();
    let back = &ids[0];
    let row = w.macs[1].workspace.items[back].clone();
    assert!(clear(&mut w, ids.clone()));
    w.send(0);
    w.receive(1).unwrap();
    w.macs[1].edit(|ws| {
        let op = Op::Put(Record::Item(row));
        ws.apply(&op);
        vec![op]
    });
    w.macs[0].workspace = w.macs[0].store().sync_advance_clear().unwrap().unwrap();
    w.send(1);
    w.receive(0).unwrap();
    assert!(w.macs[0].workspace.is_archived(back));
    assert!(preview(&w).contains(back));
    clear(&mut w, vec![back.clone()]);
    finish(&mut w);
    for m in &w.macs {
        assert!(!m.workspace.items.contains_key(back));
    }
}

#[test]
fn a_concurrent_restore_of_a_staged_tab_preserves_the_selected_page_under_a_new_id() {
    for delivery in [
        None,
        Some(Delivery::LostRequest),
        Some(Delivery::LostReceipt),
        Some(Delivery::Acknowledged),
    ] {
        let mut w = World::new(2);
        let ids = archive_many(&mut w, "race", 1);
        let tab = &ids[0];
        w.converge().unwrap();
        assert!(clear(&mut w, ids.clone()));
        if let Some(d) = delivery {
            assert!(w.upload(0, d).unwrap());
        }
        w.macs[1].edit(|ws| ws.restore_item("w", tab).unwrap());
        assert_eq!(w.macs[1].workspace.selected("w"), Some(tab.as_str()));
        finish(&mut w);
        let other = &w.macs[1].workspace;
        let selected = other.selected("w").unwrap();
        assert_ne!(selected, tab);
        assert!(
            matches!(&other.items[selected].kind, ItemKind::Tab { url, .. } if url.starts_with("https://race0.test"))
        );
        assert!(other.history_purges.values().any(|(_, id, _)| id == tab));
        for m in &w.macs {
            assert!(!m.workspace.items.contains_key(tab));
            assert!(m.workspace.items.contains_key(selected));
        }
    }
}

fn restart_and_check(w: &mut World, ids: Vec<Id>) {
    assert!(clear(w, ids.clone()));
    w.reopen(0);
    w.converge().unwrap();
    for mac in &w.macs {
        for id in &ids {
            assert!(
                !mac.workspace.items.contains_key(id) || mac.workspace.is_archived(id),
                "{id}"
            );
        }
    }
    finish(w);
    for mac in &w.macs {
        assert!(ids.iter().all(|id| !mac.workspace.items.contains_key(id)));
    }
}

#[test]
fn a_split_stays_together_on_either_side_of_the_clear_boundary() {
    for before in 61..=64 {
        for position in 0..3 {
            let mut w = World::new(2);
            let keep = w.macs[0].open_tab("https://keep.test");
            let ids: Vec<_> = (0..before + 3).map(|i| format!("row-{i:03}")).collect();
            let split = &ids[before + position];
            w.macs[0].edit(|x| {
                let mut ops = Vec::new();
                for (i, id) in ids.iter().enumerate() {
                    let mut item = x.items[&keep].clone();
                    item.id = id.clone();
                    item.membership.order = format!("V{i:08}z");
                    if id == split {
                        item.kind = ItemKind::Split { orientation: Orientation::Horizontal, width_factors: vec![] };
                    } else if i >= before {
                        item.membership.parent = Some(split.clone());
                    }
                    let op = Op::Put(Record::Item(item));
                    x.apply(&op);
                    ops.push(op);
                }
                for id in ids[..before].iter().chain([split]) {
                    ops.extend(x.archive_item(id).unwrap());
                }
                ops
            });
            w.converge().unwrap();
            restart_and_check(&mut w, ids);
        }
    }
}

#[test]
fn clear_includes_a_nested_split_and_tabs_under_an_archived_folder() {
    let mut w = World::new(2);
    w.macs[0].edit(|x| x.create_folder("f", "Old", "home:pinned", 0, &[]).unwrap());
    let keep = w.macs[0].open_tab("https://keep.test");
    w.macs[0].edit(|x| {
        let mut folder = x.items["f"].clone();
        folder.lifecycle = Lifecycle::Archived;
        let mut ops = vec![Op::Put(Record::Item(folder))];
        for i in 0..135 {
            let mut item = x.items[&keep].clone();
            item.id = format!("row-{i:03}");
            item.membership.parent = Some(
                match i {
                    0 | 1 => "f",
                    2 | 3 => "row-001",
                    _ => "row-003",
                }
                .into(),
            );
            if matches!(i, 1 | 3) {
                item.kind = ItemKind::Split {
                    orientation: Orientation::Horizontal,
                    width_factors: vec![],
                };
            }
            ops.push(Op::Put(Record::Item(item)));
        }
        for op in &ops {
            x.apply(op);
        }
        ops
    });
    w.converge().unwrap();
    for id in ["row-004", "row-005"] {
        w.macs[0].edit(|x| x.rename_tab(id, &"a".repeat(550_000)).unwrap());
        w.converge().unwrap();
    }
    let m = &w.macs[0];
    let ids = m
        .store()
        .sync_clear_preview(m.workspace.clone(), Some(&Profile::Default))
        .unwrap();
    assert_eq!(ids.len(), 136);
    restart_and_check(&mut w, ids);
    for mac in &w.macs {
        assert!(!mac.workspace.items.contains_key("f"));
        assert!(mac.workspace.items.contains_key(&keep));
    }
}

#[test]
fn deleting_the_contents_of_an_archived_folder_can_span_logs() {
    let mut w = World::new(2);
    let keep = w.macs[0].open_tab("https://keep.test");
    w.macs[0].edit(|x| {
        let mut ops = x.create_folder("f", "Old", "home:pinned", 0, &[]).unwrap();
        let mut folder = x.items["f"].clone();
        folder.lifecycle = Lifecycle::Archived;
        ops.push(Op::Put(Record::Item(folder)));
        for i in 0..70 {
            let mut item = x.items[&keep].clone();
            item.id = format!("{i:016000}");
            item.membership.parent = Some("f".into());
            ops.push(Op::Put(Record::Item(item)));
        }
        for op in &ops {
            x.apply(op);
        }
        ops
    });
    w.converge().unwrap();
    checkpoint(&mut w);
    let m = &w.macs[0];
    let ids = m
        .store()
        .sync_clear_preview(m.workspace.clone(), Some(&Profile::Default))
        .unwrap();
    assert!(ids.iter().map(String::len).sum::<usize>() > ararat_core::sync::wire::LOG_LIMIT);
    assert!(clear(&mut w, ids.clone()));
    assert!(w.sync(0).unwrap());
    w.reopen(0);
    w.receive(1).unwrap();
    let left = ids
        .iter()
        .filter(|id| w.macs[1].workspace.items.contains_key(*id))
        .count();
    assert!(left > 0 && left < ids.len());
    finish(&mut w);
    for mac in &w.macs {
        assert!(ids.iter().all(|id| !mac.workspace.items.contains_key(id)));
    }
}

#[test]
fn reset_ends_an_unfinished_clear_and_keeps_the_recovery_copy() {
    let mut w = World::new(2);
    let ids = archive_many(&mut w, "old", 65);
    w.converge().unwrap();
    assert!(clear(&mut w, ids.clone()));
    assert!(preview(&w).is_empty());
    w.macs[0].store = None;
    let db = rusqlite::Connection::open(&w.macs[0].path).unwrap();
    db.execute("INSERT INTO sync_resume VALUES (1, x'01', x'02')", []).unwrap();
    db.execute_batch(
        "INSERT INTO sync_previous_local VALUES (x'01', x'0203', x'0405');
        PRAGMA user_version=8",
    )
    .unwrap();
    w.reopen(0);

    assert_eq!(db.query_row("SELECT count(*) FROM sync_resume", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    assert_eq!(clear_rows(&w, 0), (0, 0));
    assert!(w.macs[0].workspace.is_archived(&ids[64]));
    assert_eq!(preview(&w), vec![ids[64].clone()]);
    assert!(
        ids[..64]
            .iter()
            .all(|id| !w.macs[0].workspace.items.contains_key(id))
    );
    assert!(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_previous_local WHERE revision=x'01' AND records=x'0203' AND intents=x'0405')",
        [], |row| row.get::<_, bool>(0)
    ).unwrap());
}

#[test]
fn clearing_a_deleted_space_includes_its_empty_and_nested_folders() {
    for first in [0, 1] {
        let mut w = World::new(2);
        w.macs[0].edit(|x| x.create_space("w", "Trip", "trip").unwrap());
        for (id, parent) in [("outer", "trip:pinned"), ("inner", "outer"), ("empty", "outer")] {
            w.macs[0].edit(|x| x.create_folder(id, id, parent, 0, &[]).unwrap());
        }
        let tab = w.macs[0].open_tab("https://old.test");
        w.macs[0].edit(|x| x.move_item(&tab, "inner", 0, false).unwrap());
        w.macs[0].edit(|x| x.show_space("w", "home").unwrap());
        let keep = w.macs[0].open_tab("https://keep.test");
        w.converge().unwrap();
        for mac in &mut w.macs { mac.edit(|x| x.set_folder_collapsed("inner", true).unwrap()); }
        w.macs[0].edit(|x| x.delete_space("trip").unwrap());
        w.converge().unwrap();
        let m = &w.macs[0];
        let mut ids = m.store().sync_clear_preview(m.workspace.clone(), Some(&Profile::Default)).unwrap();
        assert_eq!(ids[0], tab);
        let mut expected = vec![tab, "empty".into(), "inner".into(), "outer".into()];
        expected.sort();
        let before = m.workspace.items.len();
        assert!(clear(&mut w, ids.clone()));
        ids.sort_unstable();
        w.reopen(0);
        w.macs[1].edit(|x| x.rename_tab(&keep, "Kept").unwrap());
        w.send(first);
        w.send(1 - first);
        finish(&mut w);
        for mac in &w.macs {
            let left: Vec<_> = expected.iter().filter(|id| mac.workspace.items.contains_key(*id)).collect();
            assert!(left.is_empty(), "listed {ids:?}, left {left:?}");
            assert!(!mac.workspace.folder_collapsed.contains_key("inner"));
            assert_eq!(ids, expected);
            assert_eq!(before - mac.workspace.items.len(), ids.len());
            assert!(mac.workspace.items.contains_key(&keep));
        }
    }
}

#[test]
fn clearing_an_archived_tab_leaves_its_live_folder_and_a_concurrent_arrival() {
    for first in [0, 1] {
        let mut w = World::new(2);
        w.macs[0].edit(|x| x.create_folder("f", "Live", "home:pinned", 0, &[]).unwrap());
        let old = w.macs[0].open_tab("https://old.test");
        let arriving = w.macs[0].open_tab("https://new.test");
        w.macs[0].edit(|x| x.move_item(&old, "f", 0, false).unwrap());
        w.macs[0].edit(|x| x.archive_item(&old).unwrap());
        w.converge().unwrap();
        let m = &w.macs[0];
        let ids = m.store().sync_clear_preview(m.workspace.clone(), Some(&Profile::Default)).unwrap();
        assert_eq!(ids, [old.clone()]);
        w.macs[1].edit(|x| x.move_item(&arriving, "f", 0, false).unwrap());
        assert!(clear(&mut w, ids));
        w.reopen(0);
        w.send(first);
        w.send(1 - first);
        finish(&mut w);
        for mac in &w.macs {
            assert!(!mac.workspace.items.contains_key(&old));
            assert!(mac.workspace.items.contains_key("f"));
            assert_eq!(mac.workspace.items[&arriving].membership.parent.as_deref(), Some("f"));
            assert!(!mac.workspace.is_archived(&arriving));
        }
    }
}

#[test]
fn a_tab_moved_into_the_deleted_space_during_clear_survives() {
    for first in [0, 1] {
        let mut w = World::new(2);
        w.macs[0].edit(|x| x.create_space("w", "Trip", "trip").unwrap());
        w.macs[0].edit(|x| x.create_folder("f", "Old", "trip:pinned", 0, &[]).unwrap());
        let old = w.macs[0].open_tab("https://old.test");
        w.macs[0].edit(|x| x.move_item(&old, "f", 0, false).unwrap());
        w.macs[0].edit(|x| x.show_space("w", "home").unwrap());
        let arriving = w.macs[0].open_tab("https://new.test");
        w.converge().unwrap();
        w.macs[1].edit(|x| x.move_item(&arriving, "f", 0, false).unwrap());
        w.macs[0].edit(|x| x.delete_space("trip").unwrap());
        w.send(0);
        let m = &w.macs[0];
        let ids = m.store().sync_clear_preview(m.workspace.clone(), Some(&Profile::Default)).unwrap();
        assert!(clear(&mut w, ids));
        w.reopen(0);
        w.sign_without_seeing_each_other([first, 1 - first]);
        finish(&mut w);
        for mac in &w.macs {
            assert!(!mac.workspace.items.contains_key(&old));
            assert!(mac.workspace.items.contains_key(&arriving));
            assert!(!mac.workspace.is_archived(&arriving));
        }
    }
}

#[test]
fn clearing_without_sync_removes_only_the_archived_folders_in_this_profile() {
    let path = sync_support::temporary("local-clear");
    let (store, mut ws) = ararat_core::storage::Store::open(&path).unwrap();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_space("w", "Trip", "trip").unwrap();
    ws.create_folder("empty", "Old", "trip:pinned", 0, &[]).unwrap();
    ws.set_folder_collapsed("empty", true).unwrap();
    ws.delete_space("trip").unwrap();
    store.write_confirmed(ws.to_ops()).unwrap();
    assert!(store.sync_clear_preview(ws.clone(), Some(&Profile::Named("Other".into()))).unwrap().is_empty());
    let ids = store.sync_clear_preview(ws, Some(&Profile::Default)).unwrap();
    assert_eq!(ids, ["empty"]);
    store.confirm_clear(ids).unwrap().unwrap();
    drop(store);
    let (_, ws) = ararat_core::storage::Store::open(&path).unwrap();
    assert!(!ws.items.contains_key("empty"));
    assert!(!ws.folder_collapsed.contains_key("empty"));
}

#[test]
fn final_page_no_longer_expired_does_not_hide_a_later_archive() {
    let mut w = World::new(2);
    let first = archive_many(&mut w, "a", 1);
    w.macs[0].edit(|x| x.set_archive_after(Profile::Default, ArchiveAfter::Hours12));
    let tab = w.macs[0].open_tab("https://expire.test");
    w.macs[0].open_tab("https://selected.test");
    w.converge().unwrap();
    w.clock += 13 * 3_600_000;
    w.receive(0).unwrap();
    assert!(clear(&mut w, first));
    assert!(!clear(&mut w, vec![tab.clone()]));
    w.send(0);
    assert!(w.macs[0].store().waiting_clear().contains(&tab));
    *sync_support::pins(&w.macs[0].path).reading.lock().unwrap() = None;
    assert!(w.macs[0].store().sync_advance_clear().unwrap().is_none());
    assert_eq!(clear_rows(&w, 0), (0, 0));
    w.set_clocks();
    w.macs[0].edit(|x| x.archive_item(&tab).unwrap());
    assert!(preview(&w).contains(&tab));
}

#[test]
fn the_next_confirmation_omits_waiting_folders() {
    let mut w = World::new(2);
    let first = archive_many(&mut w, "a", 1);
    w.macs[0].edit(|x| x.create_space("w", "Trip", "trip").unwrap());
    w.macs[0].edit(|x| x.create_folder("empty", "Empty", "trip:pinned", 0, &[]).unwrap());
    w.macs[0].edit(|x| x.delete_space("trip").unwrap());
    w.converge().unwrap();
    assert!(clear(&mut w, first));
    assert_eq!(preview(&w), ["empty"]);
    assert!(!clear(&mut w, vec!["empty".into()]));
    assert!(preview(&w).is_empty());
    w.reopen(0);
    assert!(preview(&w).is_empty());
    finish(&mut w);
}
