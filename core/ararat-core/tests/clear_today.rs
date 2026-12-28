use std::collections::HashSet;

use ararat_core::import::arc_sidebar;
use ararat_core::model::{Item, ItemKind, Lifecycle, Membership, Op, Record, WindowState, Workspace};

fn add(ws: &mut Workspace, id: &str, parent: &str, order: &str, kind: ItemKind) {
    ws.items.insert(id.into(), Item {
        profile_id: None,
        id: id.into(), membership: Membership { parent: Some(parent.into()), order: order.into(), hlc: Default::default(), previous_parent: None },
        title: None, kind, lifecycle: Lifecycle::Open, lifecycle_changed_at: 0, archive: None,
    });
}

fn workspace() -> Workspace {
    let mut ws = arc_sidebar(include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None).unwrap().0;
    // today-work is empty in the fixture; add a loaded and an unloaded tab and select the latter.
    add(&mut ws, "a", "today-work", "a0", ItemKind::Tab { url: "https://a.example".into(), saved_title: None });
    add(&mut ws, "b", "today-work", "b0", ItemKind::Tab { url: "https://b.example".into(), saved_title: None });
    ws.items.get_mut("b").unwrap().lifecycle = Lifecycle::Unloaded;
    ws.windows.insert("one".into(), WindowState {
        id: "one".into(), shown_space: Some("space-work".into()), selected: Some("b".into()),
        history: vec!["b".into()], space_history: vec![], departure_selections: Default::default(), selection_writes: Default::default(), frame: None, sidebar_width: None, sidebar_hidden: false, changed_at: 0,
    });
    ws
}

fn archived(ops: &[Op]) -> Vec<&str> {
    ops.iter().filter_map(|op| match op {
        Op::Put(Record::Item(item)) if item.lifecycle == Lifecycle::Archived => Some(item.id.as_str()),
        _ => None,
    }).collect()
}

#[test]
fn clearing_today_archives_every_row_in_one_batch_and_keeps_the_other_lists() {
    let mut ws = workspace();
    let pins: Vec<_> = ws.outline("pin-work").into_iter().map(|(_, item)| (item.id.clone(), item.lifecycle)).collect();
    let favourite = ws.items["tab-mail"].clone();
    let (ops, _) = ws.clear_today("space-work").unwrap();
    for id in ["a", "b"] {
        assert!(ws.is_archived(id), "{id}");
    }
    // One action: every archived row carries the same instant and all of them ride the one
    // batch the caller writes as a single transaction (the undo unit).
    let stamps: HashSet<u64> = ["a", "b"].iter().map(|id| ws.items[*id].lifecycle_changed_at).collect();
    assert_eq!(stamps.len(), 1);
    let mut batch = archived(&ops);
    batch.sort();
    assert_eq!(batch, ["a", "b"]);
    // Pins and favourites keep their tabs.
    for (id, lifecycle) in pins {
        assert_eq!(ws.items[&id].lifecycle, lifecycle, "{id}");
    }
    assert_eq!(ws.items["tab-mail"], favourite);
    // The window leaves the rows that went to the Archive.
    assert!(ws.selected("one").is_none_or(|id| !["a", "b"].contains(&id)));
    ws.check_tree().unwrap();
}

#[test]
fn clearing_today_replays_on_a_peer_and_a_second_clear_writes_nothing() {
    let base = workspace();
    let mut ws = base.clone();
    let (ops, _) = ws.clear_today("space-work").unwrap();
    let mut peer = base;
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    let before = ws.clone();
    assert!(ws.clear_today("space-work").unwrap().0.is_empty());
    assert_eq!(ws, before);
    assert!(ws.clear_today("missing").is_err());
    assert_eq!(ws, before);
}

#[test]
fn clearing_today_archives_a_split_at_its_root() {
    let mut ws = workspace();
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    let (ops, _) = ws.clear_today("space-work").unwrap();
    for id in ["split-1", "tab-a", "tab-b"] {
        assert!(ws.is_archived(id), "{id}");
    }
    let mut batch = archived(&ops);
    batch.sort();
    assert_eq!(batch, ["a", "b", "split-1"]);
}

#[test]
fn archive_tabs_below_undo_restores_the_batch_in_place() {
    let mut ws = workspace();
    add(&mut ws, "top", "today-work", "00", ItemKind::Tab { url: "https://top.example".into(), saved_title: None });
    add(&mut ws, "other", "today-home", "z0", ItemKind::Tab { url: "https://other.example".into(), saved_title: None });
    add(&mut ws, "folder", "today-work", "z0", ItemKind::Folder);
    add(&mut ws, "nested", "folder", "a0", ItemKind::Tab { url: "https://nested.example".into(), saved_title: None });
    ws.move_item("split-1", "today-work", 3, false).unwrap();

    let before = ws.clone();
    for anchor in ["other", "tab-a"] {
        assert!(ws.archive_today("space-work", Some(anchor)).is_err());
        assert_eq!(ws, before);
    }
    let (ops, batch) = ws.archive_today("space-work", Some("a")).unwrap();
    let mut ids = archived(&ops);
    ids.sort();
    assert_eq!(ids, ["b", "split-1"]);
    for id in &ids {
        assert_eq!(ws.items[*id].lifecycle_changed_at, batch.changed_at);
    }
    for (id, item) in &before.items {
        if !ids.contains(&id.as_str()) { assert_eq!(&ws.items[id], item, "{id}"); }
    }

    ws.undo_clear_today("one", &batch, Some("b")).unwrap();
    for id in ids {
        assert_eq!(ws.items[id].membership, before.items[id].membership, "{id}");
        assert_eq!(ws.items[id].lifecycle, Lifecycle::Unloaded, "{id}");
    }
    assert_eq!(ws.selected("one"), Some("b"));
    assert!(ws.undo_clear_today("one", &batch, Some("b")).unwrap().is_empty());
    ws.check_tree().unwrap();
}

#[test]
fn archiving_below_keeps_a_visible_folder_tab_as_the_next_selection() {
    let mut ws = workspace();
    let kind = ws.items["a"].kind.clone();
    add(&mut ws, "last", "today-work", "c0", kind.clone());
    add(&mut ws, "folder", "today-work", "d0", ItemKind::Folder);
    add(&mut ws, "nested", "folder", "a0", kind);
    let (_, batch) = ws.archive_today("space-work", Some("a")).unwrap();
    assert_eq!(batch.items.len(), 2);
    assert_eq!(ws.selected("one"), Some("nested"));
}

#[test]
fn undo_keeps_order_folder_and_split_and_skips_changed_rows() {
    let mut ws = workspace();
    add(&mut ws, "folder", "today-work", "c0", ItemKind::Folder);
    add(&mut ws, "nested", "folder", "a0", ItemKind::Tab { url: "https://nested.example".into(), saved_title: None });
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    let before: Vec<_> = ["a", "b", "nested", "split-1", "tab-a", "tab-b"].iter()
        .map(|id| ((*id).to_string(), ws.items[*id].membership.clone())).collect();
    let (_, batch) = ws.clear_today("space-work").unwrap();
    ws.restore_item("one", "a").unwrap();
    let restored = ws.items["a"].clone();
    ws.undo_clear_today("one", &batch, Some("b")).unwrap();
    assert_eq!(ws.items["a"], restored);
    for (id, membership) in before.into_iter().filter(|(id, _)| id != "a") {
        assert_eq!(ws.items[&id].membership, membership, "{id}");
        assert_eq!(ws.items[&id].lifecycle, Lifecycle::Unloaded, "{id}");
    }
    assert_eq!(ws.selected("one"), Some("b"));
    ws.check_tree().unwrap();
}

#[test]
fn undo_of_second_clear_does_not_restore_the_first_batch() {
    let mut ws = workspace();
    let (_, first) = ws.clear_today("space-work").unwrap();
    add(&mut ws, "later", "today-work", "z0", ItemKind::Tab { url: "https://later.example".into(), saved_title: None });
    let (_, second) = ws.clear_today("space-work").unwrap();
    ws.undo_clear_today("one", &second, None).unwrap();
    assert_eq!(ws.items["later"].lifecycle, Lifecycle::Unloaded);
    assert_eq!(ws.items["a"].lifecycle, Lifecycle::Archived);
    assert_ne!(first.changed_at, second.changed_at);
}

#[test]
fn undo_replays_and_is_idempotent_with_a_selected_split_member() {
    let mut ws = workspace();
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    ws.select_item("one", "tab-b").unwrap();
    let (_, batch) = ws.clear_today("space-work").unwrap();
    let mut peer = ws.clone();
    let ops = ws.undo_clear_today("one", &batch, Some("tab-b")).unwrap();
    for op in &ops { peer.apply(op); }
    assert_eq!(peer, ws);
    assert_eq!(ws.selected("one"), Some("tab-b"));
    assert!(ws.undo_clear_today("one", &batch, Some("tab-b")).unwrap().is_empty());
}

#[test]
fn undo_skips_split_members_when_the_split_changed() {
    let mut ws = workspace();
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    let (_, batch) = ws.clear_today("space-work").unwrap();
    ws.items.get_mut("split-1").unwrap().title = Some("changed".into());
    ws.undo_clear_today("one", &batch, Some("tab-b")).unwrap();
    for id in ["split-1", "tab-a", "tab-b"] { assert!(ws.is_archived(id)); }
    assert_ne!(ws.selected("one"), Some("tab-b"));
}

#[test]
fn archive_below_accepts_the_pane_shown_in_place_of_its_split() {
    let mut ws = workspace();
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    ws.archive_item("tab-a").unwrap();
    let (_, batch) = ws.archive_today("space-work", Some("tab-b")).unwrap();
    assert_eq!(batch.items.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    assert!(!ws.is_archived("tab-b"));
    assert!(ws.is_archived("tab-a"));
}

#[test]
fn clearing_private_today_removes_open_split_children_and_leaves_nothing_to_undo() {
    use ararat_core::model::Profile;
    let mut ws = Workspace::private(Profile::Default);
    let root = ws.spaces[0].today.clone();
    let source = workspace();
    for id in ["split-1", "tab-a", "tab-b", "a"] {
        let mut item = source.items[id].clone();
        if id == "split-1" || id == "a" { item.membership.parent = Some(root.clone()); }
        ws.items.insert(item.id.clone(), item);
    }
    ws.select_item("one", "tab-b").unwrap();
    ws.select_item("two", "a").unwrap();
    let mut replay = ws.clone();
    let (ops, batch) = ws.clear_today("private").unwrap();
    for op in &ops { replay.apply(op); }
    assert_eq!(ws, replay);
    assert!(ws.children(&root).is_empty());
    assert!(!ws.items.contains_key("tab-a") && !ws.items.contains_key("tab-b"));
    assert!(ws.selected("one").is_none() && ws.selected("two").is_none());
    assert!(ws.history_purges.is_empty() && batch.items.is_empty());
    assert!(ws.undo_clear_today("one", &batch, Some("tab-b")).unwrap().is_empty());
    ws.check_tree().unwrap();
}

#[test]
#[cfg(feature = "test-counts")]
fn today_batches_scan_the_tree_independently_of_the_number_of_tabs() {
    use ararat_core::model::{CHILDREN_BY_PARENT_SCANS, CHILDREN_SCANS, TREE_CHECKS};
    fn count<T>(checks: usize, lists: usize, action: impl FnOnce() -> T) -> T {
        TREE_CHECKS.set(0);
        CHILDREN_SCANS.set(0);
        CHILDREN_BY_PARENT_SCANS.set(0);
        let result = action();
        assert_eq!(TREE_CHECKS.get(), checks);
        assert!(CHILDREN_SCANS.get() + CHILDREN_BY_PARENT_SCANS.get() <= lists);
        result
    }
    let mut ws = workspace();
    for n in 0..100 {
        let mut tab = ws.items["a"].clone();
        tab.id = format!("tab-{n}");
        ws.last_selected.insert(tab.id.clone(), 1);
        ws.items.insert(tab.id.clone(), tab);
    }
    let mut clear = ws.clone();
    let (_, batch) = count(1, 1, || clear.clear_today("space-work").unwrap());
    assert_eq!(batch.items.len(), 102);
    count(1, 2, || clear.undo_clear_today("one", &batch, Some("b")).unwrap());
    assert_eq!(clear.selected("one"), Some("b"));
    count(1, 2, || ararat_core::live::Live::new().archive_today(&mut clear, "space-work", None).unwrap());
    count(0, 1, || clear.restore_item("one", "b").unwrap());
    assert_eq!(CHILDREN_BY_PARENT_SCANS.get(), 0);
    count(1, 1, || clear.delete_space("space-work").unwrap());
    count(1, 1, || ws.auto_archive(4_000_000_000_000).unwrap());
    assert_eq!(ws.history_purges.len(), 100);
}

#[test]
#[cfg(feature = "test-counts")]
fn archiving_below_from_the_last_tab_reaches_the_anchor_without_revisiting_closed_tabs() {
    use ararat_core::model::SUCCESSOR_PROBES;
    let mut ws = workspace();
    let kind = ws.items["a"].kind.clone();
    for n in 0..100 {
        add(&mut ws, &format!("row-{n:02}"), "today-work", "c0", kind.clone());
    }
    ws.select_item("one", "row-99").unwrap();
    ws.windows.get_mut("one").unwrap().history.truncate(1);
    SUCCESSOR_PROBES.set(0);
    let (_, batch) = ws.archive_today("space-work", Some("a")).unwrap();
    assert_eq!(batch.items.len(), 101);
    assert_eq!(ws.selected("one"), Some("a"));
    assert!(SUCCESSOR_PROBES.get() <= 2 * batch.items.len());
}
