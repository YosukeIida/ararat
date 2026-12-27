use ararat_core::{import::arc_sidebar, live::{Cause, Live, Strip, Transaction}, model::{Lifecycle, Profile}, storage::Store};

#[test]
fn lifecycle_purges_are_local_and_durable_but_empty_epoch_is_not_a_delete() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    assert!(!path.exists());
    let mut ws = arc_sidebar(include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None).unwrap().0;
    let (store, _) = Store::open(&path).unwrap();
    store.write(ws.to_ops());
    store.flush().unwrap();
    let (ops, _) = Live::new().apply(&mut ws, Transaction { off_the_record: false,
        epoch: 1, rev: 0, cause: Cause::Engine,
        strips: vec![Strip { window: "one".into(), tabs: vec![], active: None }],
    });
    assert!(ws.history_purges.is_empty());
    store.write(ops);
    store.write(ws.archive_item("tab-spec").unwrap());
    store.flush().unwrap();
    let loaded = Store::open(&path).unwrap().1;
    assert_eq!(loaded.items["tab-spec"].lifecycle, Lifecycle::Archived);
    assert_eq!(loaded.history_purges.values().collect::<Vec<_>>(), vec![&(Profile::Default, "tab-spec".into(), loaded.items["tab-spec"].lifecycle_changed_at)]);
    let purge_at = loaded.items["tab-spec"].lifecycle_changed_at;
    ws.restore_item("one", "tab-spec").unwrap();
    assert!(ws.items["tab-spec"].lifecycle_changed_at > purge_at);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let count: u32 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'history_purge'", [], |row| row.get(0)).unwrap();
    assert_eq!(count, 0);
    drop(conn);
    drop(store);
}

#[test]
fn deleting_a_space_records_its_unloaded_tabs_with_the_old_profile() {
    let mut ws = arc_sidebar(include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None).unwrap().0;
    ws.show_space("one", "space-home").unwrap();
    let ops = ws.create_tab("one", "https://named.example/").unwrap();
    for op in ops { ws.apply(&op); }
    let id = ws.selected("one").unwrap().to_string();
    ws.items.get_mut(&id).unwrap().lifecycle = Lifecycle::Unloaded;
    ws.delete_space("space-home").unwrap();
    assert!(ws.history_purges.values().any(|(profile, item, _)| *profile == Profile::Named("Profile 1".into()) && item == &id));
    assert_eq!(ws.items[&id].lifecycle, Lifecycle::Archived);
    ws.history_purges.clear();
    let archived_at = ws.items[&id].lifecycle_changed_at;
    ws.delete_archive_item(&id).unwrap();
    assert!(ws.history_purges.values().any(|(profile, item, changed_at)| *profile == Profile::Named("Profile 1".into()) && item == &id && *changed_at > archived_at));
    assert!(!ws.history_profiles.contains_key(&id));
}

#[test]
fn deletion_on_a_slow_mac_purges_history_from_before_the_received_archive() {
    let mut ws = ararat_core::model::Workspace::default();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://slow.test/").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.archive_item(&id).unwrap();
    ws.history_purges.clear();
    let archived_at = 4_000_000_000_000;
    ws.items.get_mut(&id).unwrap().lifecycle_changed_at = archived_at;
    let archived = ws.items[&id].clone();
    ws.delete_archive_item(&id).unwrap();
    let cutoff = ws.history_purges.values().find(|(_, item, _)| item == &id).unwrap().2;
    assert!(cutoff > archived_at);
    ws.items.insert(id.clone(), archived);
    ws.restore_item("w", &id).unwrap();
    assert!(ws.items[&id].lifecycle_changed_at > cutoff);
}

#[test]
fn a_pending_deletion_from_a_fast_mac_does_not_date_other_tabs_in_the_future() {
    let mut ws = ararat_core::model::Workspace::default();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://fast.test/").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.archive_item(&id).unwrap();
    ws.history_purges.clear();
    let future = 4_000_000_000_000;
    ws.items.get_mut(&id).unwrap().lifecycle_changed_at = future;
    ws.delete_archive_item(&id).unwrap();
    ws.create_tab("w", "https://local.test/").unwrap();
    let local = ws.selected("w").unwrap().to_owned();
    assert!(ws.items[&local].lifecycle_changed_at < future);
    ws.history_purges.clear();
    ws.archive_item(&local).unwrap();
    assert!(ws.items[&local].lifecycle_changed_at < future);
}

#[test]
fn undoing_a_clear_or_reopening_a_returned_tab_dates_it_after_its_pending_purge() {
    let mut ws = ararat_core::model::Workspace::default();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://fast.test/").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    let cutoff = |ws: &ararat_core::model::Workspace| ws.history_purges.values()
        .filter(|(_, item, _)| item == &id).map(|(_, _, at)| *at).max().unwrap();
    ws.items.get_mut(&id).unwrap().lifecycle_changed_at = 4_000_000_000_000;
    let (_, batch) = ws.clear_today("home").unwrap();
    assert!(cutoff(&ws) > 4_000_000_000_000);
    ws.undo_clear_today("w", &batch, None).unwrap();
    assert!(ws.items[&id].lifecycle_changed_at > cutoff(&ws));
    let mut returned = ws.items[&id].clone();
    ws.archive_item(&id).unwrap();
    ws.delete_archive_item(&id).unwrap();
    returned.lifecycle = Lifecycle::Unloaded;
    returned.lifecycle_changed_at = 1;
    ws.items.insert(id.clone(), returned);
    ws.select_item("w", &id).unwrap();
    assert!(ws.items[&id].lifecycle_changed_at > cutoff(&ws));
}

#[test]
fn deleting_a_folder_queues_each_tab_including_unloaded_split_members() {
    let mut ws = arc_sidebar(include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None).unwrap().0;
    ws.move_item("split-1", "folder-docs", 1, false).unwrap();
    ws.items.get_mut("tab-b").unwrap().lifecycle = Lifecycle::Unloaded;
    ws.delete_folder("folder-docs").unwrap();
    let mut items: Vec<_> = ws.history_purges.values().map(|(profile, item, _)| {
        assert_eq!(*profile, Profile::Default);
        item.as_str()
    }).collect();
    items.sort();
    assert_eq!(items, ["tab-a", "tab-b", "tab-spec"]);
}
