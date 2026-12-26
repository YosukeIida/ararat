mod fixtures;

use ararat_core::{model::{ItemKind, Kind, Lifecycle, Op, Profile, ProfileId, Record, SidebarTree}, storage::{ProfileDeletionStep, Store}};

fn workspace() -> ararat_core::model::Workspace {
    let mut ws = fixtures::arc_workspace_with_open_tabs();
    for id in ["tab-a", "tab-b"] { ws.items.get_mut(id).unwrap().membership.parent = Some("today-work".into()); }
    let parents: Vec<_> = ws.items.values().filter_map(|item| item.membership.parent.clone()).collect();
    ws.items.retain(|id, item| !matches!(item.kind, ItemKind::Split { .. }) || parents.contains(id));
    ws
}

#[test]
fn archive_lists_only_closed_and_archived_tabs_newest_first() {
    let mut ws = workspace();
    ws.close_item("tab-a").unwrap();
    let first = ws.items["tab-a"].lifecycle_changed_at;
    let ops = ws.close_item("tab-b").unwrap();
    assert!(ws.items["tab-b"].lifecycle_changed_at > first);
    assert!(ops.iter().any(|op| matches!(op, Op::Put(Record::Item(item)) if item.lifecycle_changed_at > first)));
    ws.items.get_mut("tab-a").unwrap().lifecycle = Lifecycle::Archived;
    ws.close_item("tab-mail").unwrap();
    assert_eq!(ws.archive().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["tab-b", "tab-a"]);
}

#[test]
fn restoring_keeps_the_today_membership_and_persists_synced_and_local_changes_together() {
    let mut ws = workspace();
    ws.select_item("one", "tab-b").unwrap();
    let membership = ws.items["tab-a"].membership.clone();
    ws.close_item("tab-a").unwrap();
    let closed_at = ws.items["tab-a"].lifecycle_changed_at;
    ws.show_space("one", "space-home").unwrap();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = count();
    let ops = ws.restore_item("one", "tab-a").unwrap();
    assert!(ops.iter().any(|op| matches!(op, Op::Put(Record::LastSelected { item, .. }) if item == "tab-b")));
    assert_eq!(ws.items["tab-a"].lifecycle, Lifecycle::Open);
    assert!(ws.items["tab-a"].lifecycle_changed_at > closed_at);
    assert_eq!(ws.items["tab-a"].membership, membership);
    assert_eq!(ws.selected("one"), Some("tab-a"));
    assert_eq!(ws.windows["one"].history[0], "tab-a");
    assert_eq!(ws.shown_space("one"), Some("space-work"));
    assert!(ws.archive().is_empty());
    store.write(ops); store.flush().unwrap();
    assert_eq!(count(), before + 1);
    drop(store);
    assert_eq!(Store::open(&path).unwrap().1, ws);
    assert!(ws.restore_item("one", "tab-a").is_err());
}

#[test]
fn restore_requires_a_same_profile_today_when_the_original_space_is_gone() {
    let mut ws = workspace();
    ws.close_item("tab-a").unwrap();
    ws.show_space("one", "space-home").unwrap();
    ws.spaces.retain(|space| space.id != "space-work");
    let archived = ws.clone();
    assert!(ws.restore_item("one", "tab-a").is_err());
    assert_eq!(ws, archived);
    let mut ws = workspace();
    ws.create_space("one", "First", "first").unwrap();
    ws.create_space("one", "Second", "second").unwrap();
    ws.close_item("tab-a").unwrap();
    ws.spaces.retain(|space| space.id != "space-work");
    ws.show_space("one", "second").unwrap();
    ws.restore_item("one", "tab-a").unwrap();
    assert_eq!(ws.items["tab-a"].membership.parent.as_deref(), Some("first:today"));
    assert_eq!(ws.selected("one"), Some("tab-a"));
}

#[test]
fn old_database_versions_are_rejected_without_a_migration() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("CREATE TABLE records (kind TEXT, id TEXT, body TEXT)").unwrap();
    drop(conn);
    assert!(matches!(Store::open(&path), Err(ararat_core::storage::OpenError::Store(e)) if e.0.contains("unsupported database version")));
}

#[test]
fn version_one_database_is_refused_without_changes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version = 1; CREATE TABLE records (kind TEXT, id TEXT, body TEXT);").unwrap();
    assert_eq!(Store::open(&path).err().unwrap(), ararat_core::storage::StoreError::new("unsupported database version; use a new database".into()).into());
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0)).unwrap();
    assert_eq!(version, 1);
}

#[test]
fn deleting_archived_tabs_removes_only_the_item_and_persists_a_journal_tombstone() {
    let mut ws = workspace();
    for id in ["tab-a", "tab-b"] { ws.close_item(id).unwrap(); }
    ws.items.get_mut("tab-b").unwrap().lifecycle = Lifecycle::Archived;
    assert_eq!(ws.archive().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["tab-b", "tab-a"]);
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let before: i64 = conn.query_row("SELECT count(*) FROM journal", [], |row| row.get(0)).unwrap();
    let mut expected = ws.clone(); expected.items.remove("tab-a");
    let ops = ws.delete_archive_item("tab-a").unwrap();
    assert!(matches!(&ops[0], Op::Delete(ararat_core::model::Kind::Item, id) if id == "tab-a"));
    assert!(matches!(&ops[1], Op::Put(Record::HistoryPurge { item, .. }) if item == "tab-a"));
    for op in &ops[1..] { expected.apply(op); }
    assert_eq!(ws, expected);
    store.write(ops); store.flush().unwrap();
    assert_eq!(conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap(), before + 1);
    assert_eq!(conn.query_row("SELECT kind, id, body FROM journal ORDER BY seq DESC LIMIT 1", [], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))).unwrap(), ("item".into(), "tab-a".into(), None));
    drop(store);
    assert_eq!(Store::open(&path).unwrap().1, expected);
    assert!(ws.restore_item("one", "tab-a").is_err());
    ws.delete_archive_item("tab-b").unwrap();
    assert!(ws.archive().is_empty());
}

#[test]
fn deleting_unknown_or_non_archived_items_is_rejected_without_changes() {
    let mut ws = workspace();
    ws.close_item("tab-mail").unwrap();
    let before = ws.clone();
    for id in ["missing", "tab-a", "tab-mail", "folder-docs", "today-work"] {
        assert!(ws.delete_archive_item(id).is_err());
        assert_eq!(ws, before);
    }
}

#[test]
fn folder_restore_preserves_position_replays_and_survives_reopen() {
    for archived in [false, true] {
        let mut ws = workspace();
        for id in ["tab-a", "tab-b"] { ws.items.get_mut(id).unwrap().membership.parent = Some("folder-docs".into()); }
        ws.items.get_mut("tab-a").unwrap().membership.order = "B".into();
        ws.items.get_mut("tab-b").unwrap().membership.order = "C".into();
        ws.items.get_mut("tab-spec").unwrap().membership.order = "A".into();
        if archived { ws.archive_item("tab-a").unwrap(); }
        else { ws.items.get_mut("folder-docs").unwrap().membership.parent = Some("today-work".into()); ws.close_item("tab-a").unwrap(); }
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap(); drop(store);
        ws = Store::open(&path).unwrap().1;
        let before = ws.clone();
        let ops = ws.restore_item("one", "tab-a").unwrap();
        assert_eq!(ws.items["tab-a"].membership.parent.as_deref(), Some("folder-docs"));
        assert!(ws.items["tab-spec"].membership.order < ws.items["tab-a"].membership.order);
        assert!(ws.items["tab-a"].membership.order < ws.items["tab-b"].membership.order);
        let mut replay = before;
        for op in &ops { replay.apply(op); }
        assert_eq!(replay, ws);
        let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap(); drop(store);
        assert_eq!(Store::open(&path).unwrap().1, ws);
    }
}

#[test]
fn folder_restore_handles_missing_neighbours_deleted_and_archived_folders() {
    for situation in ["neighbours gone", "deleted", "archived"] {
        let mut ws = workspace();
        ws.items.get_mut("tab-a").unwrap().membership.parent = Some("folder-docs".into());
        ws.archive_item("tab-a").unwrap();
        match situation {
            "deleted" => { ws.items.remove("folder-docs"); }
            "archived" => ws.items.get_mut("folder-docs").unwrap().lifecycle = Lifecycle::Archived,
            _ => { ws.items.remove("tab-spec"); ws.items.remove("tab-b"); }
        }
        ws.restore_item("one", "tab-a").unwrap();
        assert_eq!(ws.items["tab-a"].membership.parent.as_deref(), Some(if situation == "neighbours gone" { "folder-docs" } else { "today-work" }));
    }
}

#[test]
fn restoring_in_a_collapsed_folder_expands_ancestors_in_the_replayed_transaction() {
    let mut ws = workspace();
    ws.items.get_mut("tab-a").unwrap().membership.parent = Some("folder-docs".into());
    ws.archive_item("tab-a").unwrap();
    ws.folder_collapsed.insert("folder-docs".into(), true);
    let mut replay = ws.clone();
    let ops = ws.restore_item("one", "tab-a").unwrap();
    assert!(!ws.folder_collapsed["folder-docs"]);
    assert!(ws.is_selectable("tab-a"));
    for op in &ops { replay.apply(op); }
    assert_eq!(replay, ws);
}

fn split_workspace() -> ararat_core::model::Workspace {
    let mut ws = fixtures::arc_workspace_with_open_tabs();
    ws.move_item("split-1", "today-work", 0, false).unwrap();
    ws
}

#[test]
fn whole_split_archive_restores_members_order_orientation_and_factors() {
    for action in ["archive", "close", "clear", "delete", "auto"] {
        let mut ws = split_workspace();
        ws.show_space("one", "space-work").unwrap();
        let kind = ws.items["split-1"].kind.clone();
        let members: Vec<_> = ws.children("split-1").iter().map(|item| (item.id.clone(), item.membership.order.clone())).collect();
        match action {
            "archive" => { ws.archive_item("split-1").unwrap(); }
            "close" => { ws.close_item("split-1").unwrap(); }
            "clear" => { ws.clear_today("space-work").unwrap(); }
            "delete" => {
                ws.create_space("one", "Other", "other").unwrap();
                ws.delete_space("space-work").unwrap();
            }
            _ => { ws.last_selected.insert("tab-a".into(), 1); ws.last_selected.insert("tab-b".into(), 1); ws.auto_archive(u64::MAX).unwrap(); }
        }
        assert!(ws.archive().iter().any(|item| item.id == "split-1"), "{action}");
        assert!(!ws.archive().iter().any(|item| item.id == "tab-a" || item.id == "tab-b"), "{action}");
        let ops = ws.restore_item("one", "split-1").unwrap();
        assert_eq!(ws.items["split-1"].kind, kind);
        for (id, order) in &members {
            assert_eq!(ws.items[id].lifecycle, Lifecycle::Open);
            assert_eq!(&ws.items[id].membership.order, order);
        }
        assert!(members.iter().any(|(id, _)| Some(id.as_str()) == ws.selected("one")));
        assert!(!ops.is_empty());
        ws.check_tree().unwrap();
    }
}

#[test]
fn a_single_archived_pane_is_an_independent_entry() {
    let mut ws = split_workspace();
    ws.archive_item("tab-a").unwrap();
    assert!(ws.archive().iter().any(|item| item.id == "tab-a"));
    assert!(!ws.archive().iter().any(|item| item.id == "split-1"));
    ws.restore_item("one", "tab-a").unwrap();
    assert_eq!(ws.items["tab-a"].lifecycle, Lifecycle::Open);
}

#[test]
fn clear_archive_deletes_whole_groups_only_in_the_requested_profile_and_replays() {
    let mut ws = split_workspace();
    ws.archive_item("split-1").unwrap();
    ws.archive_item("tab-mail").unwrap();
    let profile = ws.archive_profile("split-1").unwrap().clone();
    ws.items.get_mut("tab-mail").unwrap().archive.as_mut().unwrap().profile = ararat_core::model::Profile::Named("other".into());
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let (store, _) = Store::open(&path).unwrap();
    store.write_confirmed(ws.to_ops()).unwrap();
    let listed = store.replica_clear_preview(ws, Some(&profile));
    let ws = store.confirm_clear(listed).unwrap().unwrap();
    assert_eq!(ws, Store::open(&path).unwrap().1);
    for id in ["split-1", "tab-a", "tab-b"] { assert!(!ws.items.contains_key(id)); }
    assert_eq!(ws.archive().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["tab-mail"]);
    let listed = store.replica_clear_preview(ws, Some(&profile));
    assert!(listed.is_empty());
    assert!(store.confirm_clear(listed).unwrap().is_none());
}

#[test]
fn confirmed_profile_deletion_keeps_a_nested_split_in_the_surviving_archive() {
    let mut ws = split_workspace();
    let mut inner = ws.items["split-1"].clone();
    inner.id = "inner".into();
    inner.membership.parent = Some("split-1".into());
    inner.membership.order = ws.items["tab-b"].membership.order.clone();
    let mut third = ws.items["tab-b"].clone();
    third.id = "third".into();
    third.membership.parent = Some(inner.id.clone());
    third.membership.order = ararat_core::order::key_between(Some(&third.membership.order), None);
    ws.items.get_mut("tab-b").unwrap().membership.parent = Some(inner.id.clone());
    if let ItemKind::Split { width_factors, .. } = &mut inner.kind {
        *width_factors = vec![("tab-b".into(), 0.4), (third.id.clone(), 0.6)];
    }
    if let ItemKind::Split { width_factors, .. } = &mut ws.items.get_mut("split-1").unwrap().kind {
        *width_factors = vec![("tab-a".into(), 0.3), (inner.id.clone(), 0.7)];
    }
    ws.items.insert(inner.id.clone(), inner);
    ws.items.insert(third.id.clone(), third);
    ws.show_space("one", "space-work").unwrap();
    ws.close_item("split-1").unwrap();
    ws.delete_space("space-work").unwrap();

    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace.sqlite");
    let (store, _) = Store::open(&path).unwrap();
    store.write_confirmed(ws.to_ops()).unwrap();
    let survivor = Profile::Named("Profile 1".into());
    store.delete_profile("Default".into(), ProfileDeletionStep::Begin { fallback: "Profile 1".into(), rule_count: 0 }).unwrap();
    assert!(!Store::open(&path).unwrap().1.archive().iter().any(|item| item.id == "split-1"));
    let resume = rusqlite::Connection::open(&path).unwrap();
    resume.execute("INSERT INTO sync_resume VALUES (1, x'01', x'02')", []).unwrap();
    store.delete_profile("Default".into(), ProfileDeletionStep::Finish).unwrap();
    assert_eq!(resume.query_row("SELECT count(*) FROM sync_resume", [], |r| r.get::<_, i64>(0)).unwrap(), 0);

    drop(store);

    let (store, mut reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened.items, ws.items);
    assert_eq!(reopened.archive_profile("split-1"), Some(&Profile::Default));
    assert_eq!(reopened.archive_display_profile("split-1"), Some(survivor.clone()));
    assert!(reopened.archive().iter().any(|item| item.id == "split-1"));
    assert!(reopened.archive().iter().all(|item| !["tab-a", "inner", "tab-b", "third"].contains(&item.id.as_str())));
    assert_eq!(SidebarTree::new(&reopened).archived_members("split-1").iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
        ["tab-a", "inner", "tab-b", "third"]);

    let listed = store.replica_clear_preview(reopened.clone(), Some(&survivor));
    let cleared = store.confirm_clear(listed).unwrap().unwrap();
    assert!(cleared.history_purges.is_empty());
    for id in ["split-1", "tab-a", "inner", "tab-b", "third"] { assert!(!cleared.items.contains_key(id)); }

    assert!(reopened.restore_item("one", "split-1").is_err());
    assert_eq!(reopened.restore_profiles("split-1"), Some(vec!["Profile 1"]));
    reopened.restore_item_in_profile("one", "split-1", Some("Profile 1")).unwrap();
    assert_eq!(reopened.items["split-1"].membership.parent.as_deref(), Some("today-home"));
    for id in ["tab-a", "inner", "tab-b", "third"] {
        assert_eq!(reopened.items[id].lifecycle, Lifecycle::Open);
        assert_eq!(reopened.items[id].membership, ws.items[id].membership);
    }
}

#[test]
fn retired_items_use_the_smallest_logical_profile_and_a_local_rescue_view() {
    let mut ws = split_workspace();
    for op in ws.register_profiles(["No space".into()]) { ws.apply(&op); }
    for (directory, byte) in [("Default", 3), ("Profile 1", 2), ("No space", 1)] {
        let op = ws.bind_profile(directory, ProfileId([byte; 16])).unwrap();
        ws.apply(&op);
    }
    for id in ["split-1", "tab-a", "tab-b"] {
        ws.items.get_mut(id).unwrap().profile_id = Some(ProfileId([3; 16]));
    }
    ws.archive_item("tab-a").unwrap();
    ws.delete_space("space-work").unwrap();
    ws.apply(&Op::Put(Record::RetiredProfile(ProfileId([3; 16]))));
    let named = Profile::Named("Profile 1".into());
    assert_eq!(ws.archive_display_profile("tab-a"), Some(Profile::Named("No space".into())));
    assert!(ws.archive_visible_in("tab-a", Some(&named)));

    let mut deleted = ws.clone();
    deleted.history_purges.clear();
    let mut reused = deleted.clone();
    reused.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    reused.history_profiles.retain(|_, profile| *profile != Profile::Default);
    reused.delete_archive_item("split-1").unwrap();
    assert!(reused.history_purges.is_empty());
    deleted.delete_archive_item("split-1").unwrap();
    assert!(deleted.history_purges.values().any(|(profile, id, _)|
        profile == &Profile::Default && id == "tab-a"));
    assert!(deleted.history_purges.values().all(|(profile, _, _)| profile == &Profile::Default));

    ws.apply(&Op::Put(Record::RetiredProfile(ProfileId([1; 16]))));
    assert_eq!(ws.archive_display_profile("tab-a"), Some(named));
    ws.apply(&Op::Put(Record::RetiredProfile(ProfileId([2; 16]))));
    ws.apply(&Op::Delete(Kind::Space, "space-home".into()));
    assert!(ws.archive_visible_in("tab-a", None));
    assert_eq!(ws.items["tab-a"].profile_id, Some(ProfileId([3; 16])));
}

#[test]
fn little_window_archive_uses_recent_profile_space_and_skips_placeholder() {
    let mut ws = split_workspace();
    ws.show_space("one", "space-work").unwrap();
    assert!(ws.archive_little_window("one", &Default::default(), "about:blank", "").unwrap().is_empty());
    ws.archive_little_window("one", &Default::default(), "https://little.example", "Little").unwrap();
    let entry = ws.archive()[0];
    let id = entry.id.clone();
    assert_eq!(entry.archive.as_ref().unwrap().source, "littleArc");
    assert_eq!(entry.membership.parent.as_deref(), Some("today-work"));
    ws.restore_item("one", &id).unwrap();
    assert_eq!(ws.selected("one"), Some(id.as_str()));
}

#[test]
fn restore_preserves_pinned_today_and_favorite_memberships() {
    for parent in ["pin-work", "today-work", "space-work:favorites"] {
        let mut ws = workspace();
        let item = ws.items.get_mut("tab-a").unwrap();
        item.membership.parent = Some(parent.into());
        let before = item.membership.clone();
        ws.archive_item("tab-a").unwrap();
        assert_eq!(ws.items["tab-a"].membership, before);
        ws.restore_item("one", "tab-a").unwrap();
        assert_eq!(ws.items["tab-a"].membership, before);
        assert_eq!(ws.outline(parent).iter().filter(|(_, row)| row.id == "tab-a").count(), 1);
        assert!(ws.archive().is_empty());
    }
}

#[test]
fn restore_checks_ancestors_above_the_parent_and_prefers_the_source_today() {
    let mut ws = workspace();
    ws.create_space("one", "First", "first").unwrap();
    ws.move_space("first", 0).unwrap();
    ws.create_folder("outer", "Outer", "pin-work", 0, &[]).unwrap();
    ws.move_item("folder-docs", "outer", 0, false).unwrap();
    ws.archive_item("tab-spec").unwrap();
    ws.items.get_mut("outer").unwrap().lifecycle = Lifecycle::Archived;
    ws.restore_item("one", "tab-spec").unwrap();
    assert_eq!(ws.items["tab-spec"].membership.parent.as_deref(), Some("today-work"));
}

#[test]
fn restoring_a_root_keeps_an_independent_nested_archive_and_stamps_only_the_root() {
    let mut ws = split_workspace();
    let mut inner = ws.items["split-1"].clone();
    inner.id = "inner".into();
    inner.membership.parent = Some("split-1".into());
    ws.items.get_mut("tab-b").unwrap().membership.parent = Some(inner.id.clone());
    ws.items.insert(inner.id.clone(), inner);
    ws.archive_item("tab-b").unwrap();
    let independent = ws.items["tab-b"].clone();
    let other_pane = ws.items["tab-a"].clone();
    let ops = ws.archive_item("split-1").unwrap();
    assert_eq!(ops.iter().filter_map(|op| match op {
        Op::Put(Record::Item(item)) => Some(item.id.as_str()),
        _ => None,
    }).collect::<Vec<_>>(), ["split-1"]);
    assert_eq!(ws.items["tab-a"], other_pane);
    assert!(ws.is_archived("tab-a"));
    assert_eq!(ws.archive().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["split-1"]);

    let ops = ws.restore_item("one", "split-1").unwrap();
    assert_eq!(ops.iter().filter_map(|op| match op {
        Op::Put(Record::LastSelected { item, .. }) => Some(item.as_str()),
        _ => None,
    }).collect::<Vec<_>>(), ["split-1"]);
    assert_eq!(ws.items["tab-b"], independent);
    assert_eq!(ws.archive().iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["tab-b"]);
    let root_membership = ws.items["split-1"].membership.clone();
    ws.collapse_splits();
    assert_eq!(ws.items["tab-a"].membership.parent, root_membership.parent);
    assert_eq!(ws.items["tab-a"].membership.order, root_membership.order);
    assert!(!ws.items.contains_key("split-1") && !ws.items.contains_key("inner"));
}

#[test]
fn archive_clock_edges() {
    let mut ws = ararat_core::model::Workspace::default();
    ws.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://archive.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.archive_item(&id).unwrap();
    let key = ararat_core::sync::wire::Key::v1("item", &id);
    let raw = ararat_core::sync::records::project(&ws).unwrap();
    let mut item: serde_json::Value = serde_json::from_slice(&raw[&key]).unwrap();
    let valid = |item: &serde_json::Value| {
        ararat_core::sync::records::parse(&key, &serde_json::to_vec(item).unwrap()).is_ok()
    };
    item.as_object_mut().unwrap().remove("archived_at");
    assert!(!valid(&item));
    for value in ["null", "-1", "0.1", "18446744073709551616"] {
        item["archived_at"] = serde_json::from_str(value).unwrap();
        assert!(!valid(&item));
    }
    for at in [0, u64::MAX] {
        item["archived_at"] = at.into();
        assert!(valid(&item));
    }
    item["state"] = "live".into();
    item["source_today"] = serde_json::Value::Null;
    assert!(!valid(&item));
    let mut tab = ws.items.remove(&id).unwrap();
    for (name, stamp) in [("é", u64::MAX), ("é", u64::MAX), ("old", 0)] {
        tab.id = name.into();
        tab.lifecycle_changed_at = stamp;
        ws.items.insert(name.into(), tab.clone());
    }
    assert_eq!(
        ws.archive()
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>(),
        ["é", "é", "old"]
    );
    ws.restore_item("w", "é").unwrap();
    assert_ne!(ws.items["é"].lifecycle_changed_at, u64::MAX);
    ws.archive_item("é").unwrap();
    assert_ne!(ws.items["é"].lifecycle_changed_at, u64::MAX);
}

#[test]
fn empty_archived_split_is_stored_but_hidden() {
    use ararat_core::model::SplitSide;
    let mut ws = ararat_core::model::Workspace::default();
    ws.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://left.test").unwrap();
    let a = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://right.test").unwrap();
    let b = ws.selected("w").unwrap().to_owned();
    let (_, change) = ws.make_split(&b, &a, SplitSide::Right).unwrap();
    let split = change.split;
    ws.archive_item(&split).unwrap();
    assert!(ws.archive().iter().any(|i| i.id == split));
    ws.items.remove(&a);
    ws.items.remove(&b);
    assert!(ws.archive().iter().all(|i| i.id != split));
    assert!(
        ararat_core::sync::records::project(&ws)
            .unwrap()
            .contains_key(&ararat_core::sync::wire::Key::v1("item", &split))
    );
}
