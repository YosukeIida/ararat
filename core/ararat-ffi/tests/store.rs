#[path = "../../ararat-core/tests/fixtures/temp_db.rs"]
mod temp_db;
use temp_db::fresh_db;

use std::path::Path;
use std::sync::Arc;

use ararat_core::{import, storage::Store};
use ararat_ffi::{CoreError, LittleWindowFrame, LiveCause, LiveStrip, LiveTab, LiveTransaction, Profile, RowKind, SplitFactor, SplitPaneKind, WorkspaceStore, import_arc_sidebar};
use rusqlite::Connection;

const FIXTURE: &str = include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");

#[test]
fn little_window_closed_without_a_space_survives_reopen_and_restores_in_its_profile() {
    let path = fresh_db("little-without-space");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.create_space("w".into(), "Home".into(), "home".into()).unwrap();
    store.register_regular_profiles(vec!["Work".into()]).unwrap();
    let url = "https://little.test/";
    let closed = store.archive_little_window("w".into(), "Work".into(), url.into(), "Little".into()).unwrap();
    assert!(closed.archive.is_empty());
    assert_eq!(closed.spaceless_archives.len(), 1);
    assert_eq!(closed.spaceless_archives[0].profile.directory, "Work");
    assert_eq!(closed.spaceless_archives[0].tab_count, 1);
    assert_eq!(closed.spaceless_archives[0].search_terms, ["Little", url]);
    drop(store);

    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.create_space_in_profile("w".into(), "New".into(), "new".into(), "Work".into()).unwrap();
    let shown = store.show_space_selecting("w".into(), "new".into()).unwrap();
    assert_eq!(shown.archive.len(), 1);
    let row = &shown.archive[0];
    assert_eq!(row.url, url);
    assert_eq!(row.title, "Little");
    let restored = store.restore_item("w".into(), row.id.clone(), None).unwrap();
    assert_eq!(restored.selected_id.as_ref(), Some(&row.id));
    assert_eq!(restored.shown_space_id.as_deref(), Some("new"));
    assert!(restored.archive.is_empty());
}

#[test]
fn clearing_the_visible_archive_keeps_each_spaceless_profiles_tabs() {
    let store = WorkspaceStore::open(fresh_db("archive-counts").display().to_string()).unwrap();
    store.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.show_space("w".into(), "space-work".into()).unwrap();
    store.register_regular_profiles(vec!["First".into(), "Second".into(), "Empty".into()]).unwrap();
    for directory in ["First", "Second"] {
        store.create_space_in_profile("w".into(), directory.into(), directory.into(), directory.into()).unwrap();
    }
    for directory in ["First", "Second", "First", "Default"] {
        store.archive_little_window("w".into(), directory.into(), "https://archive.test".into(), "Tab".into()).unwrap();
    }
    for directory in ["First", "Second"] {
        store.live_delete_space("w".into(), directory.into()).unwrap();
    }
    store.show_space("w".into(), "space-work".into()).unwrap();
    let preview = store.replica_clear_archive_preview("w".into()).unwrap();
    assert_eq!(preview.len(), 1);
    let cleared = store.confirm_replica_clear_archive("w".into(), preview).unwrap();
    assert!(cleared.archive.is_empty());
    assert_eq!(cleared.spaceless_archives.iter().map(|row| (row.profile.directory.as_str(), row.tab_count))
        .collect::<Vec<_>>(), [("First", 2), ("Second", 1)]);
}

#[test]
fn a_new_space_shows_its_profiles_archive_again_without_sync() {
    for (space, directory) in [("space-home", "Profile 1"), ("space-work", "Default")] {
        let store = WorkspaceStore::open(fresh_db(&format!("archive-{space}")).display().to_string()).unwrap();
        store.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
        store.show_space("w".into(), space.into()).unwrap();
        let id = store.create_tab("w".into(), "https://archive.test".into()).unwrap().selected_id.unwrap();
        store.archive_item("w".into(), id.clone()).unwrap();
        store.live_delete_space("w".into(), space.into()).unwrap();
        let elsewhere = store.snapshot("w".into());
        assert!(!elsewhere.archive.iter().any(|row| row.id == id));
        assert_eq!(elsewhere.spaceless_archives.len(), 1);
        let summary = &elsewhere.spaceless_archives[0];
        assert_eq!(summary.profile.directory, directory);
        assert!(!store.replica_clear_archive_preview("w".into()).unwrap().iter().any(|row| row.id == id));
        assert!(matches!(store.restore_item("w".into(), id.clone(), None),
            Err(CoreError::Edit { message }) if message == "Choose New Space… in this profile before restoring tabs."));
        store.create_space_in_profile("w".into(), "New".into(), "new".into(), directory.into()).unwrap();
        let shown = store.show_space_selecting("w".into(), "new".into()).unwrap();
        assert!(shown.spaceless_archives.is_empty());
        assert_eq!(summary.tab_count, shown.archive.iter().map(|row| row.tab_count).sum::<u32>());
        if directory == "Default" {
            assert!(summary.search_terms.iter().any(|term| term == "https://b.example.com"));
            assert!(shown.archive.iter().any(|row| row.id == "split-1" && row.tab_count == 2));
            assert!(shown.archive.iter().any(|row| row.id == "tab-spec"));
        }
        assert_eq!(shown.archive.iter().filter(|row| row.id == id).count(), 1);
        let restored = store.restore_item("w".into(), id.clone(), None).unwrap();
        assert_eq!(restored.shown_space_id.as_deref(), Some("new"));
        assert_eq!(restored.selected_id, Some(id));
    }
}

#[test]
fn logical_profile_ids_survive_registration_and_reopen_but_change_on_directory_reuse() {
    use ararat_core::model::ProfileId;
    let path = fresh_db("logical-profile-reuse");
    let first = WorkspaceStore::open(path.display().to_string()).unwrap();
    let second = WorkspaceStore::open(fresh_db("logical-profile-other-store").display().to_string()).unwrap();
    for store in [&first, &second] {
        store.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
        assert!(store.unresolved_profile_items().is_empty());
    }
    let original = first.logical_profile_id("Default".into()).unwrap();
    assert_eq!(original.len(), 16);
    assert_ne!(original, second.logical_profile_id("Default".into()).unwrap());
    first.rename_profile("w".into(), "Default".into(), "Personal".into()).unwrap();
    first.register_regular_profiles(vec!["Default".into(), "Default".into()]).unwrap();
    drop(first);

    let first = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(first.logical_profile_id("Default".into()), Some(original.clone()));
    first.live_delete_space("w".into(), "space-work".into()).unwrap();
    let old_preview = first.preview_profile_deletion("Default".into(), vec![]).unwrap();
    first.begin_profile_deletion(old_preview.clone()).unwrap();
    first.finish_profile_deletion("Default".into()).unwrap();
    first.register_regular_profiles(vec!["Default".into()]).unwrap();
    assert_eq!(first.logical_profile_id("Default".into()), None);
    first.reconcile_regular_profiles(vec![], vec!["Default".into()]).unwrap();
    let replacement = first.logical_profile_id("Default".into()).unwrap();
    assert_ne!(replacement, original);
    assert!(first.begin_profile_deletion(old_preview).is_err());
    assert!(first.pending_profile_deletion().is_none());
    let original = ProfileId(original.try_into().unwrap());
    let replacement = ProfileId(replacement.try_into().unwrap());
    first.create_space_in_profile("w".into(), "New Default".into(), "new-default".into(), "Default".into()).unwrap();
    first.show_space("w".into(), "new-default".into()).unwrap();
    let created = first.create_tab("w".into(), "https://new-default.example/".into()).unwrap().selected_id.unwrap();
    let disk = Store::open(&path).unwrap().1;
    assert!(disk.retired_profiles.contains(&original));
    assert_eq!(disk.items[&created].profile_id, Some(replacement));
    for id in ["split-1", "tab-a", "tab-b"] { assert_eq!(disk.items[id].profile_id, Some(original)); }

    let shown_profile = disk.archive_display_profile("split-1").unwrap();
    let space = disk.spaces.iter().find(|space| space.profile == shown_profile).unwrap();
    first.show_space("w".into(), space.id.clone()).unwrap();
    let snapshot = first.snapshot("w".into());
    let entry = snapshot.archive.iter().find(|entry| entry.id == "split-1").unwrap();
    assert!(snapshot.spaceless_archives.is_empty());
    assert_eq!(entry.tab_count, 2);
    let candidates = entry.restore_profiles.as_ref().unwrap();
    assert!(candidates.iter().any(|profile| profile.directory == shown_profile.directory()));
    let chosen = &candidates.iter().find(|profile| profile.directory != shown_profile.directory()).unwrap().directory;
    assert!(first.restore_item("w".into(), "split-1".into(), None).is_err());
    assert!(first.restore_item("w".into(), "split-1".into(), Some("Missing".into())).is_err());
    assert_eq!(first.snapshot("w".into()), snapshot);
    let restored = first.restore_item("w".into(), "split-1".into(), Some(chosen.clone())).unwrap();
    assert!(!restored.archive.iter().any(|entry| entry.id == "split-1"));
    let disk = Store::open(&path).unwrap().1;
    let restored = disk.logical_profile_id(chosen);
    for id in ["split-1", "tab-a", "tab-b"] { assert_eq!(disk.items[id].profile_id, restored); }
}

#[test]
fn arc_space_rebind_updates_live_and_archived_descendants_in_one_install() {
    let path = fresh_db("logical-profile-arc-rebind");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.archive_item("w".into(), "split-1".into()).unwrap();
    let rebound = FIXTURE.replacen("\"profile\": { \"default\": true }",
        "\"profile\": { \"custom\": { \"_0\": { \"directoryBasename\": \"Profile 1\" } } }", 1)
        .replace("pin-work", "pin-rebound");
    store.import_arc_sidebar("w".into(), rebound, None, None, None, None, None).unwrap();
    let disk = Store::open(&path).unwrap().1;
    let new_owner = disk.logical_profile_id("Profile 1");
    assert!(new_owner.is_some());
    for id in ["split-1", "tab-a", "tab-b", "tab-spec", "pin-rebound"] { assert_eq!(disk.items[id].profile_id, new_owner); }
    assert_eq!(disk.items["split-1"].membership.parent.as_deref(), Some("pin-rebound"));
    assert_eq!(disk.items["split-1"].lifecycle, ararat_core::model::Lifecycle::Archived);
    assert_eq!(disk.items["tab-spec"].lifecycle, ararat_core::model::Lifecycle::Unloaded);
    assert!(store.snapshot("w".into()).archive.iter().any(|item| item.id == "split-1" && item.tab_count == 2));
}

#[test]
fn web_store_extension_observations_cannot_recreate_a_deleted_or_forbidden_profile_record() {
    use ararat_ffi::{ObservedExtension, WebStoreExtension};
    let path = fresh_db("extension-profile-deletion");
    let open = || WorkspaceStore::open(path.display().to_string()).unwrap();
    let db = open();
    db.create_space("w".into(), "Work".into(), "work".into()).unwrap();
    db.register_regular_profiles(vec!["Unused".into()]).unwrap();
    let installed = |id: &str| ObservedExtension {
        metadata: WebStoreExtension { id: id.into(), name: id.into(), icon: None }, from_web_store: true,
    };
    let first = installed("first");
    let late = installed("late");
    for profile in ["Default", "Unused"] {
        db.replace_web_store_extensions(profile.into(), vec![first.clone()]).unwrap();
    }
    let stale = open();
    db.begin_profile_deletion(db.preview_profile_deletion("Unused".into(), vec![]).unwrap()).unwrap();
    db.replace_web_store_extensions("Unused".into(), vec![late.clone()]).unwrap();
    db.drop_web_store_extensions("Unused".into()).unwrap();
    assert_eq!(db.web_store_extensions("Unused".into()), [first.metadata.clone()]);
    db.finish_profile_deletion("Unused".into()).unwrap();
    for profile in ["Unused", "Unregistered", "System Profile", "Guest Profile", "../elsewhere"] {
        db.replace_web_store_extensions(profile.into(), vec![late.clone()]).unwrap();
        assert!(db.web_store_extensions(profile.into()).is_empty());
    }
    assert!(stale.replace_web_store_extensions("Unused".into(), vec![late]).is_err());
    drop(stale);
    drop(db);
    let reopened = open();
    assert_eq!(reopened.web_store_extensions("Default".into()), [first.metadata]);
    let conn = Connection::open(&path).unwrap();
    let mut records = conn.prepare("SELECT id FROM records WHERE kind='web_store_extensions'").unwrap();
    let profiles = records.query_map([], |row| row.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(profiles, ["Default"]);
}

#[test]
fn profile_deletion_cancellation_keeps_data_and_releases_the_pending_slot() {
    let path = fresh_db("profile-cancel");
    let open = || WorkspaceStore::open(path.display().to_string()).unwrap();
    let db = open();
    db.create_space("w".into(), "Work".into(), "work".into()).unwrap();
    db.register_regular_profiles(vec!["First".into(), "Second".into()]).unwrap();
    db.rename_profile("w".into(), "First".into(), "Personal".into()).unwrap();
    db.create_space_in_profile("w".into(), "First space".into(), "first-space".into(), "First".into()).unwrap();
    db.show_space("w".into(), "first-space".into()).unwrap();
    let archived = db.archive_little_window("w".into(), "First".into(), "https://cancelled.example/".into(), "Kept".into())
        .unwrap().archive[0].id.clone();
    db.live_delete_space("w".into(), "first-space".into()).unwrap();
    let stale = open();
    for registered in [true, false] {
        db.begin_profile_deletion(db.preview_profile_deletion("First".into(), vec![]).unwrap()).unwrap();
        assert!(db.cancel_profile_deletion("Second".into(), registered).is_err());
        db.cancel_profile_deletion("First".into(), registered).unwrap();
        let reopened = open();
        assert!(reopened.pending_profile_deletion().is_none());
        assert_eq!(reopened.is_regular_profile_registered("First".into()), registered);
        assert!(reopened.finish_profile_deletion("First".into()).is_err());
        assert!(Store::open(&path).unwrap().1.items.contains_key(&archived));
        assert!(!reopened.snapshot("w".into()).archive.iter().any(|row| row.id == archived));
        assert!(stale.begin_profile_deletion(stale.preview_profile_deletion("First".into(), vec![]).unwrap()).is_err());
        let conn = Connection::open(&path).unwrap();
        let body: String = conn.query_row("SELECT body FROM records WHERE kind = 'profile_name' AND id = 'First'", [], |row| row.get(0)).unwrap();
        assert!(body.contains("Personal"));
    }
    db.begin_profile_deletion(db.preview_profile_deletion("Second".into(), vec![]).unwrap()).unwrap();
    db.finish_profile_deletion("Second".into()).unwrap();
}

#[test]
fn profile_deletion_accepts_the_preview_fallback_after_another_profile_becomes_most_recent() {
    let path = fresh_db("profile-deletion-fallback-recency");
    let db = WorkspaceStore::open(path.display().to_string()).unwrap();
    db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    db.register_regular_profiles(vec!["Unused".into()]).unwrap();
    db.create_tab("w".into(), "https://work.example/".into()).unwrap();
    let preview = db.preview_profile_deletion("Unused".into(), vec![]).unwrap();
    assert_eq!(preview.fallback, "Default");

    db.show_space("other".into(), "space-home".into()).unwrap();
    db.create_tab("other".into(), "https://home.example/".into()).unwrap();
    assert_eq!(db.preview_profile_deletion("Unused".into(), vec![]).unwrap().fallback, "Profile 1");
    db.begin_profile_deletion(preview).unwrap();
    assert_eq!(db.pending_profile_deletion().unwrap().fallback, "Default");
}

#[test]
fn profile_deletion_prefers_a_registered_fallback_and_replaces_one_that_is_lost() {
    let path = fresh_db("profile-deletion-registered-fallback");
    let open = || WorkspaceStore::open(path.display().to_string()).unwrap();
    let db = open();
    db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    db.register_regular_profiles(vec!["Unused".into(), "No space".into()]).unwrap();
    db.create_tab("w".into(), "https://work.example/".into()).unwrap();
    let fallback = |registered: &[&str]| db.preview_profile_deletion("Unused".into(),
        registered.iter().map(|id| id.to_string()).collect()).unwrap().fallback;
    assert_eq!(fallback(&["Default", "Profile 1"]), "Default");
    assert_eq!(fallback(&["Profile 1"]), "Profile 1");
    assert_eq!(fallback(&["No space", "Unused"]), "Default");
    assert!(db.resumable_profile_deletion(vec![]).is_err());

    db.begin_profile_deletion(db.preview_profile_deletion("Unused".into(), vec!["Profile 1".into()]).unwrap()).unwrap();
    let resumed = |registered: &[&str]| {
        let saved = db.pending_profile_deletion();
        let intent = db.resumable_profile_deletion(registered.iter().map(|id| id.to_string()).collect()).unwrap();
        assert_eq!(db.pending_profile_deletion(), saved);
        db.resume_profile_deletion(intent.clone()).unwrap();
        assert_eq!(db.pending_profile_deletion(), Some(intent.clone()));
        intent.fallback
    };
    assert_eq!(resumed(&["Default", "Profile 1"]), "Profile 1");
    assert_eq!(resumed(&[]), "Profile 1");
    assert_eq!(resumed(&["No space", "Unused"]), "Profile 1");
    assert_eq!(resumed(&["Default"]), "Default");
    drop(db);

    let db = open();
    assert_eq!(db.pending_profile_deletion().unwrap().fallback, "Default");
    db.finish_profile_deletion("Unused".into()).unwrap();
    assert!(db.pending_profile_deletion().is_none());
}

#[test]
fn profile_deletion_rejects_the_preview_fallback_after_it_loses_its_last_space() {
    let path = fresh_db("profile-deletion-fallback-space");
    let db = WorkspaceStore::open(path.display().to_string()).unwrap();
    db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    db.register_regular_profiles(vec!["Unused".into()]).unwrap();
    let preview = db.preview_profile_deletion("Unused".into(), vec![]).unwrap();
    assert_eq!(preview.fallback, "Default");
    db.live_delete_space("w".into(), "space-work".into()).unwrap();
    assert!(db.is_regular_profile_registered("Default".into()));
    assert!(db.begin_profile_deletion(preview).is_err());
    assert!(db.pending_profile_deletion().is_none());
}

#[test]
fn profile_deletion_resumes_after_reopen_and_keeps_the_workspace_items_and_journal() {
    use ararat_ffi::{ArchiveAfter, Destination, MatchStyle, Rule, UrlCondition};
    let path = fresh_db("profile-deletion");
    let open = || WorkspaceStore::open(path.display().to_string()).unwrap();
    let db = open();
    let named = Profile::Named("Profile 1".into());
    let private = WorkspaceStore::open_private(Profile::Default);
    assert!(!private.is_regular_profile_registered("Default".into()));
    assert!(private.preview_profile_deletion("Default".into(), vec![]).is_err());
    let survivor = Destination::LittleWindow(named.clone());
    db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    db.rename_profile("w".into(), "Default".into(), "Same name".into()).unwrap();
    db.rename_profile("w".into(), "Profile 1".into(), "Same name".into()).unwrap();
    assert!(db.preview_profile_deletion("Default".into(), vec![]).is_err());
    db.register_regular_profiles(vec!["Unused".into(), "../test".into(), "System Profile".into(), "Guest Profile".into()]).unwrap();
    assert_eq!(db.snapshot("w".into()).profiles.len(), 3);
    let unused = db.preview_profile_deletion("Unused".into(), vec![]).unwrap();
    db.begin_profile_deletion(unused).unwrap();
    db.finish_profile_deletion("Unused".into()).unwrap();
    db.set_archive_after("w".into(), "space-work".into(), ArchiveAfter::Days30).unwrap();
    for (id, profile) in [("old-rule", Profile::Default), ("keep-rule", named.clone())] {
        let rule = Rule { id: id.into(), conditions: vec![UrlCondition { style: MatchStyle::Contains, text: id.into() }],
            destination: Destination::LittleWindow(profile.clone()), profile };
        db.add_rule("w".into(), rule).unwrap();
    }
    db.archive_little_window("w".into(), "Profile 1".into(), "https://keep.example/".into(), "keep".into()).unwrap();
    let closed = db.create_tab("w".into(), "https://closed.example/".into()).unwrap().selected_id.unwrap();
    db.close_item("w".into(), closed.clone()).unwrap();
    db.select_item("w".into(), "tab-spec".into()).unwrap();
    db.set_folder_collapsed("w".into(), "folder-docs".into(), true).unwrap();
    db.live_delete_space("w".into(), "space-work".into()).unwrap();
    let first_preview = db.preview_profile_deletion("Default".into(), vec![]).unwrap();
    assert_eq!(first_preview.rule_count, 1);
    db.add_rule("w".into(), Rule { id: "incoming".into(), conditions: vec![], destination: Destination::LittleWindow(Profile::Default), profile: named }).unwrap();
    assert!(db.begin_profile_deletion(first_preview).is_err());
    let preview = db.preview_profile_deletion("Default".into(), vec![]).unwrap();
    assert_eq!(preview.fallback, "Profile 1");
    assert_eq!(preview.rule_count, 2);
    let stale = open();
    assert!(db.is_regular_profile_registered("Default".into()));
    db.begin_profile_deletion(preview.clone()).unwrap();
    assert!(!db.is_regular_profile_registered("Default".into()));
    assert!(stale.begin_profile_deletion(preview).is_err());
    assert_eq!(db.route("https://old-rule.example".into()).destination, survivor);
    assert!(db.restore_item("w".into(), "tab-spec".into(), None).is_err());
    assert_eq!(db.history_admission("tab-spec".into()).stamp, 0);
    drop(db);

    let db = open();
    for _ in 0..2 {
        let snapshot = open().snapshot("w".into());
        let deleting = snapshot.deleting_profile.unwrap();
        assert_eq!((deleting.directory.as_str(), deleting.name.as_str()), ("Default", "Same name"));
        assert!(snapshot.profiles.iter().all(|p| p.directory != "Default"));
    }
    let intent = db.pending_profile_deletion().unwrap();
    assert_eq!((intent.directory.as_str(), intent.fallback.as_str()), ("Default", "Profile 1"));
    assert_eq!(db.snapshot("w".into()).profiles.len(), 1);
    assert!(db.pending_history_purges().unwrap().is_empty());
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("INSERT INTO records VALUES ('web_store_extensions','Default','[]'),('web_store_extensions','Profile 1','[]')").unwrap();
    let extensions = |id: &str| conn.query_row("SELECT count(*) FROM records WHERE kind='web_store_extensions' AND id=?1",
        [id], |r| r.get::<_, i64>(0)).unwrap();
    let journals = |id: &str| conn.prepare("SELECT seq,body FROM journal WHERE id=?1 AND body IS NOT NULL ORDER BY seq").unwrap()
        .query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    let keep = journals("keep-rule");
    let retained: Vec<_> = ["tab-spec", "split-1", "tab-a", "tab-b", "space-work", "today-work", "pin-work", "folder-docs"]
        .into_iter().map(|id| (id, journals(id))).collect();
    assert!(!keep.is_empty() && retained.iter().all(|(_, entries)| !entries.is_empty()));
    conn.execute_batch("CREATE TRIGGER fail_profile_finish BEFORE DELETE ON records WHEN old.kind='profile_name'
        BEGIN SELECT RAISE(ABORT,'injected deletion failure'); END").unwrap();
    assert!(db.finish_profile_deletion("Default".into()).is_err());
    assert!(!journals("tab-spec").is_empty() && db.pending_profile_deletion().is_some());
    assert_eq!(extensions("Default"), 1);
    conn.execute_batch("DROP TRIGGER fail_profile_finish").unwrap();
    assert_eq!(db.finish_profile_deletion("Default".into()).unwrap(), "Same name");
    db.finish_profile_deletion("Default".into()).unwrap();
    assert_eq!((extensions("Default"), extensions("Profile 1")), (0, 1));
    assert!(stale.rename_profile("w".into(), "Default".into(), "Late write".into()).is_err());
    drop(stale);
    drop(db);

    let db = open();
    assert!(db.pending_profile_deletion().is_none());
    assert_eq!(db.blocked_profile_directories(), ["Default", "Unused"]);
    let late = db.live_apply(LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine,
        strips: vec![LiveStrip { window: "w".into(), active: None, tabs: vec![LiveTab { off_the_record: false,
            profile: Profile::Default, live_id: "late".into(), item: None, opener: None, navigated: true,
            url: Some("https://late.example/".into()), title: None }] }] }).unwrap();
    assert!(!late.applied && late.adopted.is_empty());
    db.register_regular_profiles(vec!["Default".into(), "Unused".into()]).unwrap();
    assert!(db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).is_err());
    assert!(db.preview_profile_deletion("Profile 1".into(), vec![]).is_err());
    let snapshot = db.snapshot("w".into());
    assert_eq!(snapshot.profiles.len(), 1);
    assert_eq!((snapshot.profiles[0].directory.as_str(), snapshot.profiles[0].name.as_str()), ("Profile 1", "Same name"));
    assert!(snapshot.archive.iter().any(|row| row.url == "https://keep.example/"));
    assert!(snapshot.archive.iter().any(|row| row.id == closed && row.url == "https://closed.example/"));
    assert!(snapshot.archive.iter().any(|row| row.id == "tab-spec" && row.url == "https://docs.example.com/spec"));
    assert!(snapshot.archive.iter().any(|row| row.id == "split-1" && row.tab_count == 2));
    assert!(!snapshot.archive.iter().any(|row| row.id == "tab-a" || row.id == "tab-b"));
    assert_eq!(db.routing().default, survivor);
    assert_eq!(db.routing().rules.len(), 1);
    assert_eq!(journals("keep-rule"), keep);
    for (id, entries) in retained {
        assert_eq!(journals(id), entries, "changed retained journal for {id}");
    }
    assert!(journals("old-rule").is_empty() && journals("incoming").is_empty());
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind='item' AND body IS NULL", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
    assert_eq!(conn.query_row("SELECT body FROM records WHERE kind='profile_deletion' AND id='Default'", [], |row| row.get::<_, String>(0)).unwrap(), "true");
    let (_, ws) = Store::open(&path).unwrap();
    ws.check_tree().unwrap();
    assert_eq!(ws.items["tab-spec"].membership.parent.as_deref(), Some("folder-docs"));
    assert_eq!(ws.items["folder-docs"].membership.parent.as_deref(), Some("pin-work"));
    assert!(ws.items.contains_key("pin-home"));
    assert!(ws.history_purges.values().all(|(p, _, _)| p.directory() != "Default"));
    assert!(ws.history_profiles.values().all(|p| p.directory() != "Default"));
    assert!(ws.last_selected.contains_key("tab-spec") && ws.archive_after.is_empty());
}

#[test]
fn profile_deletion_keeps_the_surviving_history_of_a_restored_tab() {
    let path = fresh_db("profile-deletion-restored");
    let db = WorkspaceStore::open(path.display().to_string()).unwrap();
    db.import_arc_sidebar("w".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    db.live_delete_space("w".into(), "space-work".into()).unwrap();
    let conn = Connection::open(&path).unwrap();
    let saved_items = || conn.prepare("SELECT body FROM journal WHERE kind='item' AND id='tab-spec' ORDER BY seq").unwrap()
        .query_map([], |r| r.get::<_, String>(0)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    let before_restore = saved_items();
    assert!(db.restore_item("w".into(), "tab-spec".into(), None).is_err());
    db.begin_profile_deletion(db.preview_profile_deletion("Default".into(), vec![]).unwrap()).unwrap();
    db.finish_profile_deletion("Default".into()).unwrap();
    db.restore_item("w".into(), "tab-spec".into(), Some("Profile 1".into())).unwrap();
    db.set_tab_url("w".into(), "tab-spec".into(), "https://survivor.example/".into()).unwrap();
    let saved = saved_items();
    assert_eq!(saved.len(), before_restore.len() + 2);
    assert_eq!(&saved[..before_restore.len()], before_restore.as_slice());
    assert!(saved.last().unwrap().contains("https://survivor.example/"));
    let (_, ws) = Store::open(&path).unwrap();
    ws.check_tree().unwrap();
    assert_eq!(ws.items["tab-spec"].membership.parent.as_deref(), Some("today-home"));
    assert_eq!(ws.items["tab-spec"].membership.previous_parent.as_deref(), Some("folder-docs"));
}

#[test]
fn profile_deletion_preserves_other_profiles_archived_under_a_reassigned_space() {
    use ararat_core::model::{ArchiveInfo, Lifecycle, Profile as CoreProfile};
    let path = fresh_db("profile-deletion-shared-archive");
    let (disk, _) = Store::open(&path).unwrap();
    let (mut ws, _) = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap();
    for op in ws.register_profiles(["Empty".into()]) { ws.apply(&op); }
    for (id, directory) in [("named-archive", "Profile 1"), ("space-free-archive", "Empty")] {
        let mut item = ws.items["tab-spec"].clone();
        item.id = id.into();
        item.lifecycle = Lifecycle::Archived;
        item.archive = Some(ArchiveInfo {
            profile: CoreProfile::from_directory(directory),
            source: "tabs".into(),
            group: None,
            source_today: None,
        });
        ws.items.insert(item.id.clone(), item);
    }
    disk.write_confirmed(ws.to_ops()).unwrap();
    drop(disk);
    let db = WorkspaceStore::open(path.display().to_string()).unwrap();
    db.live_delete_space("w".into(), "space-work".into()).unwrap();
    db.begin_profile_deletion(db.preview_profile_deletion("Default".into(), vec![]).unwrap()).unwrap();
    db.finish_profile_deletion("Default".into()).unwrap();
    let (_, ws) = Store::open(&path).unwrap();
    ws.check_tree().unwrap();
    assert_eq!(ws.items["folder-docs"].membership.parent.as_deref(), Some("pin-work"));
    assert_eq!(ws.items["named-archive"].membership.parent.as_deref(), Some("folder-docs"));
    assert_eq!(ws.items["space-free-archive"].membership.parent.as_deref(), Some("folder-docs"));
    assert_eq!(ws.archive_profile("space-free-archive").unwrap().directory(), "Empty");
    assert!(!db.snapshot("w".into()).archive.iter().any(|row| row.id == "space-free-archive"));
    db.begin_profile_deletion(db.preview_profile_deletion("Empty".into(), vec![]).unwrap()).unwrap();
    db.finish_profile_deletion("Empty".into()).unwrap();
    let (_, ws) = Store::open(&path).unwrap();
    ws.check_tree().unwrap();
    assert!(ws.items.contains_key("pin-work"));
    let archive = db.snapshot("w".into()).archive;
    assert!(archive.iter().any(|row| row.id == "space-free-archive"));
    assert!(archive.iter().any(|row| row.id == "named-archive"));
}

#[test]
fn reimport_preserves_a_profile_rename_across_reopen() {
    let path = fresh_db("profile-rename").display().to_string();
    let window = "window".to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    let import = |store: &WorkspaceStore, names: &str| {
        store.import_arc_sidebar(window.clone(), FIXTURE.into(), None, None, None, None, Some(names.into()))
            .unwrap().snapshot
    };
    let first = import(&store, include_str!("../../ararat-core/tests/fixtures/arc-local-state-synthetic.json"));
    assert_eq!(first.profiles[1].name, "日本語");
    assert!(store.rename_profile(window.clone(), "Profile 1".into(), " \t".into()).is_err());
    let renamed = store.rename_profile(window.clone(), "Profile 1".into(), "  Personal  ".into()).unwrap();
    assert_eq!(renamed.profiles[0].name, renamed.profiles[1].name);
    assert_eq!(renamed.spaces[1].profile, first.spaces[1].profile);
    drop(store);

    let store = WorkspaceStore::open(path).unwrap();
    let final_view = import(&store, r#"{"profile":{"info_cache":{"Default":{"name":"New default"},"Profile 1":{"name":"Arc edit"}}}}"#);
    assert_eq!(final_view.profiles[0].name, "New default");
    assert_eq!(final_view.profiles[1].name, "Personal");
    assert_eq!(final_view.profiles[1].directory, "Profile 1");
    assert_eq!(final_view.profiles[2].directory, "Profile 2");
}

#[test]
fn favorites_container_survives_reopen() {
    let path = fresh_db("new-favorites").display().to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    store.create_space("window".into(), "Work".into(), "work".into()).unwrap();
    let snapshot = store.create_space("window".into(), "Other".into(), "other".into()).unwrap();
    assert_eq!(snapshot.spaces[0].favorites_id.as_deref(), Some("work:favorites"));
    assert_eq!(snapshot.spaces[1].favorites_id.as_deref(), Some("other:favorites"));
    drop(store);
    assert_eq!(WorkspaceStore::open(path).unwrap().snapshot("window".into()).spaces[0].favorites_id.as_deref(), Some("work:favorites"));
}

#[test]
fn reimport_does_not_duplicate_favorites_or_write_profile_ownership() {
    let path = fresh_db("reimport-favorites");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    for _ in 0..2 {
        let imported = store.import_arc_sidebar("window".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
        assert_eq!(imported.report.favourite_tabs, 1);
        assert_eq!(imported.snapshot.spaces[0].favorites.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["tab-mail"]);
        assert!(imported.snapshot.spaces[1].favorites.is_empty());
    }
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind = 'favorites'", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn reimport_keeps_a_mapped_tab_open() {
    let path = fresh_db("reimport-live-tab");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let import = || store.import_arc_sidebar("window".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let item = "tab-mail".to_string();
    let url = "https://mail.example.com/".to_string();
    assert!(import().spaces[0].favorites[0].unloaded);
    store.show_space("window".into(), "space-work".into()).unwrap();
    let open = store.live_open("window".into(), item.clone(), url).unwrap();
    store.live_apply(LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine,
        strips: vec![LiveStrip { window: "window".into(), tabs: vec![LiveTab {
            off_the_record: false, profile: Profile::Default, live_id: open.id.clone(), item: Some(item.clone()),
            opener: None, navigated: false, url: None, title: None,
        }], active: Some(open.id.clone()) }] }).unwrap();
    let snapshot = import();
    assert!(!snapshot.spaces[0].favorites[0].unloaded);
    assert_eq!(snapshot.selected_id.as_deref(), Some(item.as_str()));
    assert_eq!(store.live_tab(item), Some(open.id));
    assert!(snapshot.spaces[0].pinned.iter().filter(|row| row.kind == RowKind::Tab).all(|row| row.unloaded));
}

#[test]
fn cancelled_close_is_flushed_and_does_not_release_a_history_purge() {
    let path = fresh_db("cancel-close");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.create_space("one".into(), "Work".into(), "work".into()).unwrap();
    let item = store.create_tab("one".into(), "https://stay.example/".into()).unwrap().selected_id.unwrap();
    let open = store.live_open("one".into(), item.clone(), "https://stay.example/".into()).unwrap();
    store.live_apply(LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine,
        strips: vec![LiveStrip { window: "one".into(), tabs: vec![LiveTab {
            off_the_record: false, profile: Profile::Default, live_id: open.id.clone(), item: Some(item.clone()),
            opener: None, navigated: false, url: None, title: None,
        }], active: Some(open.id.clone()) }] }).unwrap();
    let before = store.snapshot("one".into());
    let close = store.live_archive(item.clone()).unwrap();
    assert!(store.pending_history_purges().unwrap().is_empty());
    assert!(store.history_admission(item.clone()).purges.is_empty());
    assert!(store.live_cancel_close(close.id.clone()).unwrap());
    assert_eq!(store.snapshot("one".into()), before);
    assert_eq!(store.live_tab(item.clone()), Some(open.id));
    assert!(store.pending_history_purges().unwrap().is_empty());
    assert!(!store.live_cancel_close(close.id).unwrap());
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("one".into()).archive, before.archive);
    let close = store.live_archive(item.clone()).unwrap();
    assert!(store.pending_history_purges().unwrap().is_empty());
    assert!(store.live_settle_close(close.id));
    assert_eq!(store.pending_history_purges().unwrap().len(), 1);
    let prior_purge = store.pending_history_purges().unwrap()[0].id.clone();
    store.restore_item("one".into(), item.clone(), None).unwrap();
    store.live_open("one".into(), item.clone(), "https://stay.example/".into()).unwrap();
    let close = store.live_archive(item.clone()).unwrap();
    assert_eq!(store.pending_history_purges().unwrap().iter().map(|purge| &purge.id).collect::<Vec<_>>(), vec![&prior_purge]);
    assert_eq!(store.history_admission(item).purges.len(), 1);
    assert!(store.live_cancel_close(close.id).unwrap());
    assert_eq!(store.pending_history_purges().unwrap().len(), 1);
}

fn records(path: &Path) -> Vec<(String, String, String)> {
    let conn = Connection::open(path).unwrap();
    let mut stmt = conn.prepare("SELECT kind, id, body FROM records ORDER BY kind, id").unwrap();
    stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
}

#[test]
fn import_close_and_reopen_preserves_the_snapshot() {
    let path = fresh_db("reopen").display().to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    assert!(store.snapshot("test".into()).spaces.is_empty());
    let imported = store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let mut preview = import_arc_sidebar(FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    for space in &mut preview.spaces {
        let actual = imported.spaces.iter().find(|s| s.id == space.id).unwrap();
        for row in space.favorites.iter_mut().chain(&mut space.pinned).chain(&mut space.today) {
            row.last_selected_at = actual.favorites.iter().chain(&actual.pinned).chain(&actual.today).find(|r| r.id == row.id).unwrap().last_selected_at;
        }
    }
    assert_eq!(imported, preview);
    assert_eq!(store.last_error(), None);
    drop(store);
    assert_eq!(WorkspaceStore::open(path).unwrap().snapshot("test".into()), imported);
}

#[test]
fn a_second_import_merges_records_and_matches_reopening() {
    let path = fresh_db("merge").display().to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let merged = store.import_arc_sidebar("test".into(), FIXTURE.replace("tab-a", "tab-new"), None, None, None, None, None).unwrap().snapshot;
    let rows = &merged.spaces[0].pinned;
    assert!(rows.iter().any(|r| r.id == "tab-a"));
    assert!(rows.iter().any(|r| r.id == "tab-new"));
    drop(store);
    assert_eq!(WorkspaceStore::open(path).unwrap().snapshot("test".into()), merged);
}

#[test]
fn a_stored_cycle_is_repaired_once_on_open() {
    let path = fresh_db("cycle");
    let mut workspace = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0;
    workspace.items.get_mut("folder-docs").unwrap().membership.parent = Some("tab-spec".into());
    assert!(workspace.check_tree().is_err());
    let (store, _) = Store::open(&path).unwrap();
    store.write(workspace.to_ops());
    store.flush().unwrap();
    drop(store);
    let before = records(&path);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let snapshot = store.snapshot("test".into());
    assert!(snapshot.spaces.iter().flat_map(|s| s.pinned.iter().chain(&s.today)).any(|r| r.id == "tab-spec"));
    assert_eq!(store.snapshot("test".into()), snapshot);
    store.flush().unwrap();
    drop(store);
    let repaired = records(&path);
    assert_ne!(repaired, before);
    workspace.repair_tree();
    workspace.check_tree().unwrap();
    assert_eq!(Store::open(&path).unwrap().1, workspace);
    assert_eq!(records(&path), repaired);
}

#[test]
fn the_store_can_be_shared_between_two_threads() {
    let store = WorkspaceStore::open(fresh_db("threads").display().to_string()).unwrap();
    std::thread::scope(|scope| {
        let writer = Arc::clone(&store);
        let reader = Arc::clone(&store);
        let imported = scope.spawn(move || writer.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot);
        let read = scope.spawn(move || {
            reader.snapshot("test".into());
            reader.flush().unwrap();
            assert_eq!(reader.last_error(), None);
        });
        read.join().unwrap();
        assert_eq!(imported.join().unwrap(), store.snapshot("test".into()));
    });
}

#[test]
fn store_failures_cross_the_ffi_boundary() {
    let store = WorkspaceStore::open(fresh_db("errors").display().to_string()).unwrap();
    assert!(matches!(store.import_arc_sidebar("test".into(), "invalid".into(), None, None, None, None, None), Err(CoreError::Import { .. })));
    assert!(store.snapshot("test".into()).spaces.is_empty());
    let path = fresh_db("busy");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(matches!(store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None), Err(CoreError::Store { .. })));
    assert!(store.last_error().is_some());
    blocker.execute_batch("ROLLBACK").unwrap();
    assert!(store.snapshot("test".into()).spaces.is_empty());
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    assert_eq!(store.last_error(), None);
}

#[test]
fn empty_purge_query_does_not_flush_unrelated_pending_changes() {
    let path = fresh_db("empty-purge-no-flush");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    store.select_item("test".into(), "tab-a".into()).unwrap();
    assert!(store.pending_history_purges().unwrap().is_empty());
    assert!(matches!(store.flush(), Err(CoreError::Store { .. })));
    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
}

#[test]
fn set_tab_url_flushes_and_reports_a_write_error() {
    let path = fresh_db("set-url");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    // Every other content edit flushes; the edit's write error must reach the caller too.
    let result = store.set_tab_url("test".into(), "tab-a".into(), "https://example.org/b".into());
    assert!(matches!(result, Err(CoreError::Store { .. })));
    assert!(store.last_error().is_some());
    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    assert_eq!(store.last_error(), None);
}

fn today_fixture() -> String {
    use serde_json::json;
    let mut sidebar: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
    let items = sidebar["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
    let split = items.iter().position(|v| v == "split-1").unwrap();
    items.drain(split..split + 2);
    for pair in items.chunks_exact_mut(2) {
        match pair[0].as_str().unwrap() {
            "pin-work" => pair[1]["childrenIds"] = json!(["folder-docs"]),
            "today-work" => pair[1]["childrenIds"] = json!(["tab-a", "tab-b", "easel-1"]),
            "tab-a" | "tab-b" => pair[1]["parentID"] = json!("today-work"),
            _ => {}
        }
    }
    sidebar.to_string()
}

#[test]
fn closing_a_today_tab_persists_lifecycle_and_successor_before_returning() {
    let path = fresh_db("close-today");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    store.select_item("test".into(), "tab-b".into()).unwrap();
    store.select_item("test".into(), "tab-a".into()).unwrap();
    let closed = store.close_item("test".into(), "tab-a".into()).unwrap();
    assert_eq!(closed.selected_id.as_deref(), Some("tab-b"));
    assert!(!closed.spaces[0].today.iter().any(|r| r.id == "tab-a"));
    let (_, disk) = Store::open(&path).unwrap();
    assert_eq!(disk.items["tab-a"].lifecycle, ararat_core::model::Lifecycle::Closed);
    assert_eq!(disk.selected("test"), Some("tab-b"));
    let conn = Connection::open(&path).unwrap();
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind = 'window'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    let body: String = conn.query_row("SELECT body FROM journal WHERE kind = 'item' AND id = 'tab-a' ORDER BY seq DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    assert!(body.contains("Closed"));
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), closed);
}

#[test]
fn invalid_closes_write_neither_records_nor_journal() {
    let path = fresh_db("invalid-close");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let original = store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    let before = records(&path);
    let journal_count = || Connection::open(&path).unwrap().query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let count = journal_count();
    for id in ["unknown", "folder-docs"] {
        assert!(matches!(store.close_item("test".into(), id.into()), Err(CoreError::Edit { .. })));
        store.flush().unwrap();
        assert_eq!(store.snapshot("test".into()), original);
        assert_eq!(records(&path), before);
        assert_eq!(journal_count(), count);
    }
}

#[test]
fn a_failed_close_flush_keeps_the_edit_for_retry() {
    let path = fresh_db("close-busy");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    store.select_item("test".into(), "tab-b".into()).unwrap();
    store.select_item("test".into(), "tab-a".into()).unwrap();
    store.flush().unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(matches!(store.close_item("test".into(), "tab-a".into()), Err(CoreError::Store { .. })));
    assert_eq!(store.snapshot("test".into()).selected_id.as_deref(), Some("tab-b"));
    let (_, before_retry) = Store::open(&path).unwrap();
    assert_eq!(before_retry.items["tab-a"].lifecycle, ararat_core::model::Lifecycle::Open);
    assert_eq!(before_retry.selected("test"), Some("tab-a"));
    assert!(before_retry.history_purges.is_empty());
    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    assert!(store.pending_history_purges().unwrap().iter().any(|purge| purge.item == "tab-a"));
    let expected = store.snapshot("test".into()); drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), expected);
}

#[test]
fn live_apply_delivers_adoption_when_flush_fails_and_storage_retries() {
    let path = fresh_db("live-busy");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let transaction = LiveTransaction { off_the_record: false, epoch:  1, rev: 0, cause: LiveCause::Chrome,
        strips: vec![LiveStrip { window: "test".into(), active: Some("live-new".into()), tabs: vec![LiveTab { off_the_record: false,
            profile: Profile::Default, live_id: "live-new".into(), item: None, opener: None, navigated: true,
            url: Some("https://example.com/".into()), title: None,
        }] }] };
    let outcome = store.live_apply(transaction.clone()).unwrap();
    assert!(outcome.applied);
    assert!(outcome.persistence_error.is_some());
    assert_eq!(outcome.adopted.len(), 1);
    let adopted = outcome.adopted[0].item.clone();
    assert!(!store.live_apply(transaction).unwrap().applied);
    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    let (_, disk) = Store::open(&path).unwrap();
    assert!(disk.items.contains_key(&adopted));
}

fn split_today_fixture() -> String {
    FIXTURE.replace("\"childrenIds\": [\"folder-docs\", \"split-1\"]", "\"childrenIds\": [\"folder-docs\"]")
        .replace("\"id\": \"split-1\", \"parentID\": \"pin-work\"", "\"id\": \"split-1\", \"parentID\": \"today-work\"")
        .replace("\"childrenIds\": [\"easel-1\"]", "\"childrenIds\": [\"split-1\", \"easel-1\"]")
}

#[test]
fn a_surviving_split_with_an_unloaded_member_stays_selected_and_can_be_closed() {
    let path = fresh_db("surviving-split");
    let mut ws = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    ws.select_item("test", "tab-spec").unwrap();
    ws.select_item("test", "tab-a").unwrap();
    ws.items.get_mut("tab-b").unwrap().lifecycle = ararat_core::model::Lifecycle::Unloaded;
    let (disk, _) = Store::open(&path).unwrap();
    disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.close_item("test".into(), "tab-a".into()).unwrap().selected_id.as_deref(), Some("tab-b"));
    let reopened = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(reopened.snapshot("test".into()).selected_id.as_deref(), Some("tab-b"));
    drop(reopened);
    assert_eq!(store.close_item("test".into(), "split-1".into()).unwrap().selected_id.as_deref(), Some("tab-spec"));
}

#[test]
fn split_layout_collapses_nested_single_panes_and_persists_factors_on_their_original_slots() {
    use ararat_core::model::{ItemKind, Orientation};
    let path = fresh_db("split-layout");
    let mut ws = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    let mut nested = ws.items["tab-a"].clone();
    nested.id = "nested".into();
    nested.membership.parent = Some("split-1".into());
    nested.kind = ItemKind::Split { orientation: Orientation::Vertical, width_factors: vec![] };
    ws.items.get_mut("tab-a").unwrap().membership.parent = Some("nested".into());
    ws.items.insert(nested.id.clone(), nested);
    let (disk, _) = Store::open(&path).unwrap();
    disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let layout = store.split_layout("tab-a".into()).unwrap();
    assert_eq!(layout.kind, SplitPaneKind::SplitHorizontal);
    assert!(layout.children.iter().any(|pane| pane.id == "tab-a" && pane.children.is_empty()));
    assert!(layout.children.iter().all(|pane| pane.id != "nested"));
    let factors = layout.children.iter().map(|pane| SplitFactor { id: pane.id.clone(), factor: if pane.id == "tab-a" { 3.0 } else { 1.0 } }).collect();
    store.set_split_factors("split-1".into(), factors).unwrap();
    drop(store);
    let layout = WorkspaceStore::open(path.display().to_string()).unwrap().split_layout("tab-b".into()).unwrap();
    assert_eq!(layout.children.iter().find(|pane| pane.id == "tab-a").unwrap().factor, 0.75);
    let disk = Store::open(&path).unwrap().1;
    assert_eq!(disk.items["tab-a"].membership.parent.as_deref(), Some("nested"));
    let ItemKind::Split { width_factors, .. } = &disk.items["split-1"].kind else { panic!() };
    assert!(width_factors.contains(&("nested".into(), 3.0)));
}

#[test]
fn space_switch_reopens_a_split_with_only_unloaded_members() {
    let path = fresh_db("unloaded-split-switch");
    let mut ws = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    ws.select_item("test", "tab-a").unwrap();
    ws.show_space("test", "space-home").unwrap();
    for id in ["tab-a", "tab-b"] { ws.items.get_mut(id).unwrap().lifecycle = ararat_core::model::Lifecycle::Unloaded; }
    let (disk, _) = Store::open(&path).unwrap();
    disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let selected = store.show_space_selecting("test".into(), "space-work".into()).unwrap();
    assert_eq!(selected.selected_id.as_deref(), Some("tab-a"));
    assert!(!selected.spaces[0].today.iter().find(|row| row.id == "tab-b").unwrap().unloaded);
}

#[test]
fn a_stored_folder_from_another_mac_reads_as_loaded_and_a_split_keeps_its_state() {
    use ararat_core::model::{ItemKind, Lifecycle};
    let path = fresh_db("received-folder");
    let mut ws = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    let received: Vec<_> = ws.items.values_mut()
        .filter(|item| !matches!(item.kind, ItemKind::Container))
        .map(|item| { item.lifecycle = Lifecycle::Unloaded; item.id.clone() }).collect();
    assert!(received.contains(&"folder-docs".to_owned()) && received.contains(&"split-1".to_owned()));
    let (disk, _) = Store::open(&path).unwrap();
    disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);

    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let snapshot = store.snapshot("test".into());
    let rows: Vec<_> = snapshot.spaces.iter()
        .flat_map(|space| space.favorites.iter().chain(&space.pinned).chain(&space.today))
        .filter(|row| received.contains(&row.id)).collect();
    for kind in [RowKind::Folder, RowKind::Split, RowKind::Tab] { assert!(rows.iter().any(|row| row.kind == kind)); }
    for row in rows { assert_eq!(row.unloaded, row.kind != RowKind::Folder, "{}", row.id); }
    drop(store);
    assert_eq!(Store::open(&path).unwrap().1.items["folder-docs"].lifecycle, Lifecycle::Unloaded);
}

#[test]
fn space_switch_reopens_unloaded_siblings_of_the_selected_member() {
    let path = fresh_db("unloaded-split-sibling");
    let mut ws = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    ws.select_item("test", "tab-a").unwrap();
    ws.items.get_mut("tab-b").unwrap().lifecycle = ararat_core::model::Lifecycle::Unloaded;
    let (disk, _) = Store::open(&path).unwrap();
    disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let selected = store.show_space_selecting("test".into(), "space-work".into()).unwrap();
    assert_eq!(selected.selected_id.as_deref(), Some("tab-a"));
    assert!(!selected.spaces[0].today.iter().find(|row| row.id == "tab-b").unwrap().unloaded);
}

#[test]
fn restoration_candidate_keeps_the_selected_split_member() {
    let path = fresh_db("restore-split-member");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), split_today_fixture(), None, None, None, None, None).unwrap();
    store.select_item("test".into(), "tab-b".into()).unwrap();
    store.flush().unwrap();
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.restoration_candidate("test".into()).unwrap().id, "tab-b");
}

#[test]
fn closing_a_live_split_returns_close_commands_for_all_members() {
    let path = fresh_db("close-live-split");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), split_today_fixture(), None, None, None, None, None).unwrap();
    store.select_item("test".into(), "split-1".into()).unwrap();
    let a = store.live_open("test".into(), "tab-a".into(), "https://a.example.com".into()).unwrap();
    let b = store.live_open("test".into(), "tab-b".into(), "https://b.example.com".into()).unwrap();
    let targets = store.live_close_split("split-1".into()).unwrap();
    assert_eq!(targets.len(), 2);
    assert!(targets.iter().any(|target| target.live_id == a.id && target.command.item == "tab-a"));
    assert!(targets.iter().any(|target| target.live_id == b.id && target.command.item == "tab-b"));
    assert!(store.snapshot("test".into()).spaces[0].today.iter().all(|row| row.id != "split-1"));
    drop(store);
    assert!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()).spaces[0].today.iter().all(|row| row.id != "split-1"));
}

#[test]
fn split_close_and_both_member_orders_leave_no_empty_selection_after_reopen() {
    for (index, order) in [vec!["split-1"], vec!["tab-a", "tab-b"], vec!["tab-b", "tab-a"]].into_iter().enumerate() {
        let path = fresh_db(&format!("split-close-{index}"));
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        store.import_arc_sidebar("test".into(), split_today_fixture(), None, None, None, None, None).unwrap().snapshot;
        store.select_item("test".into(), "split-1".into()).unwrap();
        for id in order { store.close_item("test".into(), id.into()).unwrap(); }
        let closed = store.snapshot("test".into());
        assert!(closed.spaces[0].today.is_empty());
        assert_eq!(closed.selected_id, None);
        let (_, disk) = Store::open(&path).unwrap();
        for id in ["tab-a", "tab-b"] { assert!(disk.is_archived(id)); }
        assert_eq!(disk.is_archived("split-1"), index == 0);
        let conn = Connection::open(&path).unwrap();
        assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind = 'window'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE body LIKE '%Closed%'", [], |r| r.get::<_, i64>(0)).unwrap(), if index == 0 { 1 } else { 2 });
        drop(store);
        assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), closed);
    }
}

#[test]
fn selecting_rows_persists_time_and_history_locally() {
    let path = fresh_db("local-clicks");
    let mut workspace = import::arc_sidebar(&split_today_fixture(), None, None, None, None, None).unwrap().0;
    for id in ["tab-spec", "tab-mail", "tab-a", "tab-b"] {
        workspace.items.get_mut(id).unwrap().lifecycle = ararat_core::model::Lifecycle::Open;
    }
    let (disk, _) = Store::open(&path).unwrap(); disk.write(workspace.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = count();
    for id in ["tab-spec", "tab-mail", "split-1"] { store.select_item("test".into(), id.into()).unwrap(); }
    store.flush().unwrap();
    assert_eq!(count(), before);
    let expected = store.snapshot("test".into()); drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), expected);
}

#[test]
fn folders_are_rejected_and_selecting_hidden_tabs_persists_local_expansion() {
    let path = fresh_db("hidden-selection");
    let mut ws = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0;
    ws.folder_collapsed.insert("folder-docs".into(), true);
    let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap(); drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let before = records(&path);
    for id in ["folder-docs", "unknown"] { assert!(store.select_item("test".into(), id.into()).is_err()); }
    store.flush().unwrap();
    assert_eq!(records(&path), before);
    assert_eq!(store.snapshot("test".into()).selected_id, None);
    store.select_item("test".into(), "tab-spec".into()).unwrap(); store.flush().unwrap();
    let (disk, reopened) = Store::open(&path).unwrap();
    assert!(!reopened.folder_collapsed["folder-docs"]);
    assert_eq!(reopened.selected("test"), Some("tab-spec")); drop(disk);
}

#[test]
fn recent_selection_wins_and_unloading_is_visible_and_persistent() {
    let path = fresh_db("mru-unload");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    store.select_item("one".into(), "tab-b".into()).unwrap();
    store.select_item("one".into(), "tab-a".into()).unwrap();
    let closed = store.close_item("one".into(), "tab-a".into()).unwrap();
    assert_eq!(closed.selected_id.as_deref(), Some("tab-b"));
    for id in ["tab-spec", "tab-mail"] {
        let previous = store.snapshot("one".into()).selected_id;
        store.select_item("one".into(), id.into()).unwrap();
        let unloaded = store.close_item("one".into(), id.into()).unwrap();
        assert_eq!(unloaded.selected_id, previous);
        assert!(unloaded.spaces.iter().flat_map(|s| s.favorites.iter().chain(&s.pinned)).any(|r| r.id == id && r.unloaded));
        let loaded = store.select_item("one".into(), id.into()).unwrap();
        assert!(loaded.spaces.iter().flat_map(|s| s.favorites.iter().chain(&s.pinned)).any(|r| r.id == id && !r.unloaded));
    }
    store.select_item("two".into(), "tab-b".into()).unwrap();
    store.flush().unwrap();
    let one = store.snapshot("one".into()); let two = store.snapshot("two".into());
    assert_eq!(one.selected_id.as_deref(), Some("tab-mail"));
    assert_eq!(two.selected_id.as_deref(), Some("tab-b"));
    drop(store);
    let reopened = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(reopened.snapshot("one".into()), one);
    assert_eq!(reopened.snapshot("two".into()), two);
    assert_eq!(Connection::open(&path).unwrap().query_row("SELECT count(*) FROM journal WHERE kind = 'window'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn shown_space_is_local_persistent_and_limits_successors_after_reopen() {
    let path = fresh_db("shown-space");
    let mut ws = import::arc_sidebar(&today_fixture(), None, None, None, None, None).unwrap().0;
    for id in ["tab-a", "tab-b"] { ws.items.get_mut(id).unwrap().membership.parent = Some("today-home".into()); }
    for id in ["tab-spec", "tab-a", "tab-b"] {
        ws.items.get_mut(id).unwrap().lifecycle = ararat_core::model::Lifecycle::Open;
    }
    let (disk, _) = Store::open(&path).unwrap(); disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = count();
    store.select_item("test".into(), "tab-spec".into()).unwrap();
    store.show_space("test".into(), "space-home".into()).unwrap();
    for id in ["tab-a", "tab-b"] { store.select_item("test".into(), id.into()).unwrap(); }
    store.flush().unwrap();
    assert_eq!(count(), before);
    let saved = records(&path);
    assert!(store.show_space("test".into(), "missing".into()).is_err());
    store.flush().unwrap();
    assert_eq!(records(&path), saved);
    drop(store);
    let (_, restored) = Store::open(&path).unwrap();
    assert_eq!(restored.windows["test"].shown_space.as_deref(), Some("space-home"));
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.close_item("test".into(), "tab-b".into()).unwrap().selected_id.as_deref(), Some("tab-a"));
    assert_eq!(store.close_item("test".into(), "tab-a".into()).unwrap().selected_id, None);
    assert_eq!(count(), before + 2);
}

#[test]
fn archive_and_restore_cross_the_boundary_and_persist() {
    let path = fresh_db("archive-restore");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    store.close_item("test".into(), "tab-a".into()).unwrap();
    let closed = store.close_item("test".into(), "tab-b".into()).unwrap();
    assert_eq!(closed.archive.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["tab-b", "tab-a"]);
    store.show_space("test".into(), "space-home".into()).unwrap();
    let restored = store.restore_item("test".into(), "tab-a".into(), None).unwrap();
    assert_eq!(restored.selected_id.as_deref(), Some("tab-a"));
    assert_eq!(restored.shown_space_id.as_deref(), Some("space-work"));
    assert_eq!(restored.spaces[0].today[0].id, "tab-a");
    assert_eq!(restored.archive.len(), 1);
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), restored);
}

#[test]
fn creating_a_space_persists_the_snapshot_and_journals_one_complete_change() {
    let path = fresh_db("create-space");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    store.show_space("test".into(), "space-home".into()).unwrap();
    store.flush().unwrap();
    let conn = Connection::open(&path).unwrap();
    let before: i64 = conn.query_row("SELECT count(*) FROM journal", [], |row| row.get(0)).unwrap();
    let created = store.create_space("test".into(), "  Project Notes  ".into(), "created-space".into()).unwrap();
    assert_eq!(created.spaces.len(), 3);
    assert_eq!(created.spaces[2].title, "Project Notes");
    assert_eq!(created.spaces[2].profile_name, created.spaces[1].profile_name);
    assert!(created.spaces[2].today.is_empty() && created.spaces[2].pinned.is_empty());
    assert_eq!(created.shown_space_id.as_deref(), Some("created-space"));
    assert_eq!(created.selected_id, None);
    assert_eq!(conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap(), before + 4);
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), created);
}

#[test]
fn rejected_space_names_write_no_records_or_journal() {
    let path = fresh_db("reject-space");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let before = records(&path);
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap();
    let journal = count();
    for name in ["", " \t\n", "\u{3000}"] {
        assert!(store.create_space("test".into(), name.into(), "new-space".into()).is_err());
        store.flush().unwrap();
        assert_eq!(records(&path), before);
        assert_eq!(count(), journal);
    }
}

#[test]
fn deleting_an_archive_entry_removes_only_its_record_and_persists_the_tombstone() {
    let path = fresh_db("archive-delete");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    for id in ["tab-a", "tab-b"] { store.close_item("test".into(), id.into()).unwrap(); }
    let before = records(&path);
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap();
    let journal = count();
    let remaining = store.delete_archive_item("test".into(), "tab-a".into()).unwrap();
    assert_eq!(remaining.archive.iter().map(|entry| entry.id.as_str()).collect::<Vec<_>>(), ["tab-b"]);
    assert!(remaining.archive[0].lifecycle_changed_at > 0);
    assert_eq!(remaining.archive[0].tab_count, 1);
    let synced = |rows: Vec<(String, String, String)>| rows.into_iter().filter(|(kind, _, _)| !matches!(kind.as_str(), "history_purge" | "history_profile")).collect::<Vec<_>>();
    assert_eq!(synced(records(&path)), synced(before.into_iter().filter(|(kind, id, _)| !matches!(kind.as_str(), "item" | "last_selected") || id != "tab-a").collect()));
    assert_eq!(count(), journal + 1);
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE id='tab-a' AND body IS NULL", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
    let after = records(&path);
    for id in ["missing", "tab-a", "tab-mail", "folder-docs"] {
        assert!(store.delete_archive_item("test".into(), id.into()).is_err());
        store.flush().unwrap();
        assert_eq!(records(&path), after);
        assert_eq!(count(), journal + 1);
    }
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), remaining);
}

#[test]
fn archived_split_count_matches_the_tabs_deleted() {
    let path = fresh_db("archive-split-count");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), split_today_fixture(), None, None, None, None, None).unwrap();
    let archived = store.archive_item("test".into(), "split-1".into()).unwrap();
    let listed = store.replica_clear_archive_preview("test".into()).unwrap();
    assert_eq!(listed.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(), ["split-1", "tab-a", "tab-b"]);
    let row = archived.archive.iter().find(|entry| entry.id == "split-1").unwrap();
    assert_eq!(row.tab_count, 2);
    store.delete_archive_item("test".into(), row.id.clone()).unwrap();
    let (_, disk) = Store::open(&path).unwrap();
    for id in ["split-1", "tab-a", "tab-b"] { assert!(!disk.items.contains_key(id)); }
}

#[test]
fn archive_deletes_that_fail_to_commit_preserve_the_list_and_are_not_retried() {
    let path = fresh_db("archive-delete-busy");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap();
    let before = store.archive_item("test".into(), "tab-a".into()).unwrap();
    let records_before = records(&path);
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(matches!(store.delete_archive_item("test".into(), "tab-a".into()), Err(CoreError::Store { .. })));
    assert!(matches!(store.confirm_replica_clear_archive("test".into(), store.replica_clear_archive_preview("test".into()).unwrap()), Err(CoreError::Store { .. })));
    assert_eq!(store.snapshot("test".into()), before);
    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    assert_eq!(records(&path), records_before);
    assert!(store.confirm_replica_clear_archive("test".into(), store.replica_clear_archive_preview("test".into()).unwrap()).unwrap().archive.is_empty());
}

#[test]
fn archive_pinned_tab_survives_reopen() {
    let path = fresh_db("archive-pin").display().to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    store.select_item("test".into(), "tab-spec".into()).unwrap();
    let archived = store.archive_item("test".into(), "tab-spec".into()).unwrap();
    assert!(!archived.spaces[0].pinned.iter().any(|row| row.id == "tab-spec"));
    assert!(archived.archive.iter().any(|row| row.id == "tab-spec"));
    drop(store);
    assert_eq!(WorkspaceStore::open(path).unwrap().snapshot("test".into()), archived);
}

#[test]
fn folder_archive_restore_keeps_order_and_survives_reopen() {
    let path = fresh_db("folder-restore");
    let mut ws = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0;
    ws.items.get_mut("tab-a").unwrap().membership.parent = Some("folder-docs".into());
    ws.items.get_mut("tab-a").unwrap().membership.order = "A".into();
    ws.items.get_mut("tab-spec").unwrap().membership.order = "B".into();
    let (disk, _) = Store::open(&path).unwrap(); disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.archive_item("test".into(), "tab-a".into()).unwrap();
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let snapshot = store.restore_item("test".into(), "tab-a".into(), None).unwrap();
    let rows = &snapshot.spaces[0].pinned;
    let index = rows.iter().position(|row| row.id == "tab-a").unwrap();
    assert_eq!(rows[index - 1].id, "folder-docs");
    assert_eq!(rows[index + 1].id, "tab-spec");
    assert_eq!(rows[index].depth, 1);
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), snapshot);
}

#[test]
fn folder_restore_fallbacks_and_missing_neighbours_cross_the_boundary() {
    for situation in ["deleted", "archived", "neighbours gone", "collapsed"] {
        let path = fresh_db(&format!("folder-restore-{situation}"));
        let mut ws = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0;
        ws.items.get_mut("tab-a").unwrap().membership.parent = Some("folder-docs".into());
        ws.archive_item("tab-a").unwrap();
        match situation {
            "deleted" => { ws.items.remove("folder-docs"); }
            "archived" => ws.items.get_mut("folder-docs").unwrap().lifecycle = ararat_core::model::Lifecycle::Archived,
            "collapsed" => { ws.folder_collapsed.insert("folder-docs".into(), true); },
            _ => { ws.items.remove("tab-spec"); ws.items.remove("tab-b"); }
        }
        let (disk, _) = Store::open(&path).unwrap(); disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        let snapshot = store.restore_item("test".into(), "tab-a".into(), None).unwrap();
        assert_eq!(snapshot.selected_id.as_deref(), Some("tab-a"));
        if ["deleted", "archived"].contains(&situation) { assert_eq!(snapshot.spaces[0].today[0].id, "tab-a"); }
        else { assert_eq!(snapshot.spaces[0].pinned.iter().find(|row| row.id == "tab-a").unwrap().depth, 1); }
        drop(store);
        let (disk, reopened) = Store::open(&path).unwrap();
        assert_eq!(reopened.items["tab-a"].membership.parent.as_deref(), Some(if ["deleted", "archived"].contains(&situation) { "today-work" } else { "folder-docs" }));
        if situation == "collapsed" { assert!(!reopened.folder_collapsed["folder-docs"]); }
        drop(disk);
        assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), snapshot);
    }
}

#[test]
fn space_edits_flush_complete_records_and_local_window_changes() {
    use ararat_ffi::{Appearance, Look, LookColor};
    let path = fresh_db("space-look-edits");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let view = store.rename_space("one".into(), "space-work".into(), "  Research  ".into()).unwrap();
    assert_eq!(view.spaces[0].title, "Research");
    let view = store.set_space_icon("one".into(), "space-work".into(), Some("👩🏽‍💻".into())).unwrap();
    assert_eq!(view.spaces[0].icon.as_deref(), Some("👩🏽‍💻"));
    let look = Look { colors: vec![LookColor { red: 0.1, green: 0.2, blue: 0.3, x: 0.4, y: 0.5 }], opacity: 0.6, grain: 0.7, glass: true, appearance: Appearance::Dark };
    let view = store.set_space_look("one".into(), "space-work".into(), Some(look.clone())).unwrap();
    assert_eq!(view.spaces[0].look.as_ref(), Some(&look));
    let (_, disk) = Store::open(&path).unwrap(); assert_eq!(disk.spaces[0].look.as_ref().unwrap().opacity, 0.6);
    let conn = Connection::open(&path).unwrap();
    let body: String = conn.query_row("SELECT body FROM journal WHERE kind='space' AND id='space-work' ORDER BY seq DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    let ararat_core::model::Record::Space(record) = ararat_core::model::Record::parse(ararat_core::model::Kind::Space, "space-work", &body).unwrap() else { panic!("expected space") };
    assert!(record.look.unwrap().glass);
    store.set_space_icon("one".into(), "space-work".into(), None).unwrap();
    store.set_space_look("one".into(), "space-work".into(), None).unwrap();
    let view = store.move_space("one".into(), "space-home".into(), 0).unwrap(); assert_eq!(view.spaces[0].id, "space-home");
    for window in ["one", "two"] { store.show_space(window.into(), "space-work".into()).unwrap(); store.select_item(window.into(), "tab-spec".into()).unwrap(); }
    let deleted = store.live_delete_space("one".into(), "space-work".into()).unwrap().snapshot;
    assert_eq!(deleted.shown_space_id.as_deref(), Some("space-home")); assert_eq!(deleted.selected_id, None); assert!(deleted.archive.is_empty());
    assert_eq!(store.snapshot("two".into()).shown_space_id.as_deref(), Some("space-home"));
    let (_, disk) = Store::open(&path).unwrap(); disk.check_tree().unwrap();
    assert_eq!(disk.items["folder-docs"].lifecycle, ararat_core::model::Lifecycle::Archived);
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind='space' AND id='space-work' AND body IS NULL", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    assert!(store.restore_item("one".into(), "tab-spec".into(), None).is_err());
    drop(store); assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("one".into()), deleted);
}

#[test]
fn rejected_space_edits_write_neither_records_nor_journal() {
    let path = fresh_db("space-edit-rejections");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let original = store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let before = records(&path);
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap(); let journal = count();
    assert!(store.rename_space("one".into(), "space-work".into(), " \n".into()).is_err());
    assert!(store.set_space_icon("one".into(), "space-work".into(), Some(" ".into())).is_err());
    assert!(store.set_space_look("one".into(), "space-work".into(), Some(ararat_ffi::Look { colors: vec![], opacity: 0.0, grain: 0.0, glass: false, appearance: ararat_ffi::Appearance::Auto })).is_err());
    assert!(store.move_space("one".into(), "space-work".into(), 2).is_err());
    assert!(store.live_delete_space("one".into(), "missing".into()).is_err());
    store.flush().unwrap(); assert_eq!(records(&path), before); assert_eq!(count(), journal); assert_eq!(store.snapshot("one".into()), original);
    store.live_delete_space("one".into(), "space-home".into()).unwrap(); let before = records(&path); let journal = count();
    assert!(store.live_delete_space("one".into(), "space-work".into()).is_err());
    store.flush().unwrap(); assert_eq!(records(&path), before); assert_eq!(count(), journal);
}

#[test]
fn snapshot_repairs_live_items_in_deleted_space_roots_without_writing_the_view_back() {
    for root in ["pin-work", "today-work", "space-work:favorites"] {
        let path = fresh_db(&format!("space-delete-concurrent-{root}"));
        let mut ws = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0;
        let mut moved = ws.items["tab-mail"].clone();
        ws.delete_space("space-work").unwrap();
        moved.membership.parent = Some(root.into());
        ws.items.insert(moved.id.clone(), moved);
        let (store, _) = Store::open(&path).unwrap(); store.write(ws.to_ops()); store.flush().unwrap(); drop(store);
        let before = records(&path);
        let store = WorkspaceStore::open(path.display().to_string()).unwrap(); let view = store.snapshot("one".into());
        assert!(view.spaces[0].today.iter().any(|row| row.id == "tab-mail"));
        store.flush().unwrap(); drop(store); assert_eq!(records(&path), before);
        assert_eq!(Store::open(&path).unwrap().1.items["tab-mail"].membership.parent.as_deref(), Some(root));
    }
}

#[test]
fn profile_archive_options_times_and_auto_archive_persist_across_ffi_reopen() {
    use ararat_ffi::ArchiveAfter;
    let path = fresh_db("auto-archive");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let imported = store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    let row = imported.spaces[0].today.iter().find(|r| r.id == "tab-a").unwrap();
    let started = row.last_selected_at.unwrap();
    for value in [ArchiveAfter::Hours12, ArchiveAfter::Hours24, ArchiveAfter::Days7, ArchiveAfter::Days30] {
        let snapshot = store.set_archive_after("test".into(), "space-work".into(), value).unwrap();
        assert_eq!(snapshot.spaces[0].archive_after, value);
    }
    store.set_archive_after("test".into(), "space-work".into(), ArchiveAfter::Hours12).unwrap();
    let archived = store.live_auto_archive("test".into(), started + 12 * 3_600_000 + 1, vec![]).unwrap().unwrap().snapshot;
    assert!(archived.archive.iter().any(|i| i.id == "tab-a"));
    assert!(!archived.spaces[0].today.iter().any(|i| i.id == "tab-a"));
    store.flush().unwrap(); drop(store);
    let reopened = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(reopened.snapshot("test".into()), archived);
}

#[test]
fn idle_auto_archive_returns_none_without_publishing_or_writing() {
    let path = fresh_db("auto-archive-idle");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let imported = store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    let now = imported.spaces[0].today.iter().find(|r| r.id == "tab-a").unwrap().last_selected_at.unwrap();
    let before = records(&path);
    assert_eq!(store.live_auto_archive("test".into(), now, vec![]).unwrap(), None);
    assert_eq!(records(&path), before);
}

#[test]
fn item_edit_calls_flush_synced_changes_and_local_folder_state_before_returning() {
    let path = fresh_db("item-edits");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").replace(r#""profile": { "custom": { "_0": { "directoryBasename": "Profile 1" } } }"#, r#""profile": { "default": true }"#), None, None, None, None, None).unwrap().snapshot;
    store.select_item("one".into(), "tab-spec".into()).unwrap();
    store.create_folder("one".into(), "new".into(), "New".into(), "pin-home".into(), 0, vec![]).unwrap();
    store.move_item("one".into(), "tab-spec".into(), "new".into(), 0, false).unwrap();
    let renamed = store.rename_tab("one".into(), "tab-spec".into(), "Custom".into()).unwrap();
    assert_eq!(renamed.spaces[1].pinned.iter().find(|r| r.id == "tab-spec").unwrap().title, "Custom");
    store.rename_folder("one".into(), "new".into(), "Folder".into()).unwrap();
    let before = records(&path);
    let folded = store.set_folder_collapsed("one".into(), "new".into(), true).unwrap();
    assert_eq!(folded.selected_id.as_deref(), Some("tab-spec"));
    assert_eq!(folded.shown_space_id.as_deref(), Some("space-work"));
    // The collapsed folder keeps the selected tab's own row (the holder rule, U25b D1):
    // the folder and the path down to the current tab stay, nothing else does.
    assert!(folded.spaces[1].pinned.iter().any(|r| r.id == "new"));
    assert!(folded.spaces[1].pinned.iter().any(|r| r.id == "tab-spec"));
    assert_eq!(Store::open(&path).unwrap().1.folder_collapsed["new"], true);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind != "folder_state").count(), before.len());
    let after = store.delete_folder("one".into(), "new".into()).unwrap();
    assert!(after.spaces[1].pinned.is_empty());
    assert!(after.archive.iter().any(|item| item.id == "tab-spec" && item.title == "Custom"));
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("one".into()), after);
}

#[test]
fn a_same_position_move_writes_no_records_or_journal_rows() {
    let path = fresh_db("noop-item-move"); let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let before = records(&path);
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let journal = count(); let view = store.snapshot("one".into());
    assert_eq!(store.move_item("one".into(), "split-1".into(), "pin-work".into(), 1, false).unwrap(), view);
    assert_eq!(records(&path), before); assert_eq!(count(), journal);
}

#[test]
fn unpin_refreshes_local_usage_in_the_same_persisted_edit() {
    let path = fresh_db("unpin-usage");
    let mut ws = import::arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0; ws.stamp_selection("tab-spec", 1_000);
    let (disk, _) = Store::open(&path).unwrap(); disk.write(ws.to_ops()); disk.flush().unwrap(); drop(disk);
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let journal = count();
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    store.move_item("one".into(), "tab-spec".into(), "today-work".into(), 0, false).unwrap();
    let (disk, reopened) = Store::open(&path).unwrap();
    assert!(reopened.last_selected["tab-spec"] >= now); assert_eq!(count(), journal + 1); drop(disk);
    store.live_auto_archive("one".into(), now + 1, vec![]).unwrap();
    let (disk, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened.items["tab-spec"].lifecycle, ararat_core::model::Lifecycle::Unloaded); drop(disk);
}

#[test]
fn folder_drop_opens_in_the_move_call_and_flushes_both_states() {
    let path = fresh_db("folder-drop");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("drag".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    store.set_folder_collapsed("drag".into(), "folder-docs".into(), true).unwrap();
    let conn = Connection::open(&path).unwrap();
    let before: i64 = conn.query_row("SELECT max(seq) FROM journal", [], |r| r.get(0)).unwrap();
    let moved = store.move_item("drag".into(), "tab-mail".into(), "folder-docs".into(), 0, true).unwrap();
    assert!(moved.spaces[0].pinned.iter().any(|row| row.id == "tab-mail" && row.parent_id == "folder-docs"));
    assert!(!moved.spaces[0].pinned.iter().find(|row| row.id == "folder-docs").unwrap().collapsed);
    let ops: Vec<(String, String)> = conn.prepare("SELECT kind,id FROM journal WHERE seq > ?").unwrap()
        .query_map([before], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    assert_eq!(ops, [("item".into(), "tab-mail".into())]);
    let (_, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened.folder_collapsed.get("folder-docs"), Some(&false));
    assert_eq!(reopened.items["tab-mail"].membership.parent.as_deref(), Some("folder-docs"));
}

#[test]
fn window_import_reports_and_preserves_dates_and_local_state() {
    let windows = include_str!("../../ararat-core/tests/fixtures/StorableWindows.json");
    let preview = import_arc_sidebar(FIXTURE.into(), Some(windows.into()), None, None, None, None).unwrap();
    assert_eq!(preview.report.differing_folder_states, 1);
    assert_eq!(preview.report.skipped_dates, 1);
    let path = fresh_db("import-windows");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.arc_favicon_backfill(FIXTURE.into()).unwrap().is_empty());
    let imported = store.import_arc_sidebar("test".into(), FIXTURE.into(), Some(windows.into()), None, None, None, None).unwrap();
    assert_eq!(imported.report, preview.report);
    let rows = &imported.snapshot.spaces[0].pinned;
    assert!(rows.iter().find(|r| r.id == "folder-docs").unwrap().collapsed);
    assert!(!rows.iter().any(|r| r.id == "tab-spec"));
    assert!(imported.favicon_profiles.iter().any(|profile|
        profile.page_urls.iter().any(|url| url == "https://docs.example.com/spec")));
    assert_eq!(store.arc_favicon_backfill(FIXTURE.into()).unwrap(), imported.favicon_profiles);
    assert_eq!(rows.iter().find(|r| r.id == "tab-a").unwrap().last_selected_at, Some(1_678_307_200_000));
    assert!(imported.snapshot.spaces[0].favorites.iter().find(|r| r.id == "tab-mail").unwrap().last_selected_at.is_some());
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), imported.snapshot);
    let conn = Connection::open(path).unwrap();
    let count: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind IN ('folder_state','last_selected')", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
    for windows in [None, Some("{".into())] {
        let imported = import_arc_sidebar(FIXTURE.into(), windows.clone(), None, None, None, None).unwrap();
        assert_eq!(imported.report.missing_windows, windows.is_none());
        assert_eq!(imported.report.windows_error.is_some(), windows.is_some());
        assert!(!imported.snapshot.spaces.is_empty());
        let store = WorkspaceStore::open(fresh_db(if windows.is_none() { "missing-windows" } else { "bad-windows" }).display().to_string()).unwrap();
        let stored = store.import_arc_sidebar("test".into(), FIXTURE.into(), windows, None, None, None, None).unwrap();
        assert_eq!(stored.report, imported.report);
        assert_eq!(stored.snapshot.spaces.len(), imported.snapshot.spaces.len());
    }
}

#[test]
fn key_bindings_ffi_reads_sets_clears_resets_and_reopens() {
    use ararat_ffi::KeyCombination;
    let path = fresh_db("key-bindings").display().to_string();
    let store = WorkspaceStore::open(path.clone()).unwrap();
    let defaults = store.key_bindings();
    assert_eq!(defaults, ararat_ffi::default_key_bindings());
    assert_eq!(defaults.len(), 46);
    let binding = |rows: Vec<ararat_ffi::KeyBinding>, id: &str| rows.into_iter().find(|row| row.command == id).unwrap();
    // U27b: the two site commands cross the boundary with no key, like every row.
    for id in ["clear_cache_site", "clear_cookies_site"] {
        assert_eq!(binding(defaults.clone(), id).key, None);
        assert!(!binding(defaults.clone(), id).customized);
    }
    let key = KeyCombination { key: "s".into(), command: true, control: false, option: false, shift: false };
    let changed = store.set_key_binding("close_tab".into(), Some(key.clone())).unwrap();
    assert_eq!(binding(changed.clone(), "close_tab").key, Some(key));
    assert!(binding(changed.clone(), "close_tab").customized);
    assert_eq!(binding(changed.clone(), "toggle_sidebar").key, None);
    assert!(binding(changed.clone(), "toggle_sidebar").customized);
    assert_eq!(WorkspaceStore::open(path.clone()).unwrap().key_bindings(), changed);
    assert!(matches!(store.set_key_binding("unknown".into(), None), Err(CoreError::Edit { .. })));
    let invalid = KeyCombination { key: "x".into(), command: false, control: false, option: false, shift: false };
    assert!(matches!(store.set_key_binding("close_tab".into(), Some(invalid)), Err(CoreError::Edit { .. })));
    assert_eq!(store.key_bindings(), changed);
    let cleared = store.set_key_binding("close_tab".into(), None).unwrap();
    assert_eq!(binding(cleared, "close_tab").key, None);
    let reset = store.reset_key_binding("close_tab".into()).unwrap();
    assert_eq!(binding(reset, "close_tab"), binding(defaults.clone(), "close_tab"));
    assert_eq!(store.reset_all_key_bindings().unwrap(), defaults);
    assert_eq!(WorkspaceStore::open(path).unwrap().key_bindings(), defaults);
}

#[test]
fn key_bindings_import_report_crosses_ffi_and_preserves_existing_overrides() {
    use ararat_ffi::KeyCombination;
    let path = fresh_db("key-bindings-import").display().to_string();
    let store = WorkspaceStore::open(path).unwrap();
    let changed = store.set_key_binding("close_tab".into(), Some(KeyCombination {
        key: "x".into(), command: true, control: false, option: false, shift: false,
    })).unwrap();
    for (json, count) in [(r#"{"version":1,"userOverrides":[]}"#, 0),
        (r#"{"version":1,"userOverrides":[{"opaque":true}]}"#, 1)] {
        let preview = import_arc_sidebar(FIXTURE.into(), None, Some(json.into()), None, None, None).unwrap();
        let imported = store.import_arc_sidebar("test".into(), FIXTURE.into(), None, Some(json.into()), None, None, None).unwrap();
        assert_eq!(preview.report, imported.report);
        assert_eq!(imported.report.skipped_key_bindings, count);
        assert!(!imported.report.missing_key_bindings);
        assert_eq!(imported.report.key_bindings_error, None);
        assert_eq!(store.key_bindings(), changed);
    }
    let imported = store.import_arc_sidebar("test".into(), FIXTURE.into(), None, Some("\u{fffd}".into()), None, None, None).unwrap();
    assert!(imported.report.key_bindings_error.is_some());
    assert_eq!(store.key_bindings(), changed);
}

#[test]
fn merged_key_binding_conflicts_cross_ffi_without_writes_and_can_be_taken_over() {
    use ararat_core::{key_bindings::KeyCombination, model::Workspace};
    let key = KeyCombination { key: "x".into(), command: true, control: false, option: false, shift: false };
    let a = Workspace::default().set_key_binding("close_tab", Some(key.clone())).unwrap();
    let b = Workspace::default().set_key_binding("pin_tab", Some(key)).unwrap();
    let mut tables = Vec::new();
    for (index, ops) in [a.iter().chain(&b), b.iter().chain(&a)].into_iter().enumerate() {
        let path = fresh_db(&format!("merged-keys-{index}"));
        let (disk, _) = Store::open(&path).unwrap();
        disk.write(ops.cloned().collect());
        disk.flush().unwrap();
        drop(disk);
        let before = records(&path);
        let journal_count = || Connection::open(&path).unwrap().query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap();
        let count = journal_count();
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        let rows = store.key_bindings();
        let close = rows.iter().find(|row| row.command == "close_tab").unwrap();
        let pin = rows.iter().find(|row| row.command == "pin_tab").unwrap();
        assert_eq!(close.key.as_ref().unwrap().key, "x");
        assert!(!close.conflicting);
        assert_eq!(pin.key, None);
        assert_eq!(pin.assigned_key, close.key);
        assert_eq!(close.assigned_key, close.key);
        assert!(pin.conflicting && pin.customized);
        assert_eq!(records(&path), before);
        assert_eq!(journal_count(), count);
        tables.push(rows);
        let assigned = store.set_key_binding("settings".into(), Some(ararat_ffi::KeyCombination {
            key: "x".into(), command: true, control: false, option: false, shift: false,
        })).unwrap();
        assert!(assigned.iter().all(|row| !row.conflicting));
        let cleared = store.set_key_binding("settings".into(), None).unwrap();
        for id in ["close_tab", "pin_tab"] {
            let row = cleared.iter().find(|row| row.command == id).unwrap();
            assert_eq!(row.key, None);
            assert!(!row.conflicting);
        }
    }
    assert_eq!(tables[0], tables[1]);
}

// The snapshot carries each space's `Profile` itself, so Swift's pane reads the shown
// space's profile from the field and never maps the display name back: a named profile
// called "Default" is not the built-in one, though its display name is "Default".
#[test]
fn the_snapshot_carries_each_spaces_profile() {
    let snapshot = import_arc_sidebar(FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    let work = snapshot.spaces.iter().find(|s| s.id == "space-work").unwrap();
    let home = snapshot.spaces.iter().find(|s| s.id == "space-home").unwrap();
    assert_eq!(work.profile, Profile::Default);
    assert_eq!(work.profile_name, "Default");
    assert_eq!(home.profile, Profile::Named("Profile 1".into()));
    assert_eq!(home.profile_name, "Profile 1");
    // The same space under a custom profile named "Default": the field keeps it named while
    // the display name collapses to "Default".
    let renamed = import_arc_sidebar(FIXTURE.replace("\"directoryBasename\": \"Profile 1\"", "\"directoryBasename\": \"Default\"").into(), None, None, None, None, None).unwrap().snapshot;
    let renamed_home = renamed.spaces.iter().find(|s| s.id == "space-home").unwrap();
    assert_eq!(renamed_home.profile, Profile::Named("Default".into()));
    assert_eq!(renamed_home.profile_name, "Default");
}

#[test]
fn command_bar_session_keeps_a_snapshot_and_can_be_dropped() {
    let store = WorkspaceStore::open(fresh_db("command-bar").display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    let session = store.command_bar_session("test".into(), false);
    assert!(session.query("settings".into(), vec![]).rows.iter().any(|s| matches!(&s.target, ararat_ffi::SuggestionTarget::Command { id } if id == "settings")));
    store.set_key_binding("settings".into(), None).unwrap();
    assert!(session.query("settings".into(), vec![]).rows.iter().any(|s| matches!(&s.target, ararat_ffi::SuggestionTarget::Command { id } if id == "settings") && s.key.is_some()));
    drop(session);
    assert!(store.command_bar_session("test".into(), false).query("settings".into(), vec![]).rows.iter().any(|s| matches!(&s.target, ararat_ffi::SuggestionTarget::Command { id } if id == "settings") && s.key.is_none()));
}

#[test]
fn command_bar_query_takes_history_rows_and_the_store_creates_and_edits_tabs() {
    let store = WorkspaceStore::open(fresh_db("command-bar-actions").display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.rename_tab("test".into(), "tab-a".into(), "GitHub".into()).unwrap();

    // The typed row leads (D1) and the workspace rows follow.
    let result = store.command_bar_session("test".into(), false).query("docs".into(), vec![]);
    assert!(matches!(result.rows[0].target, ararat_ffi::SuggestionTarget::SearchTerms { .. }), "the typed row is first");
    assert!(result.rows.iter().any(|s| matches!(&s.target, ararat_ffi::SuggestionTarget::Tab { id, .. } if id == "tab-spec")));
    assert!(!result.private_window);

    // History arrives from the engine per query (D5): the core scores it and the row says History.
    let history = vec![ararat_ffi::HistoryEntry {
        title: "Design tokens reference".into(),
        url: "https://docs.example.org/design/tokens".into(),
        last_visit: 0,
    }];
    let rows = store.command_bar_session("test".into(), false).query("design tokens".into(), history.clone()).rows;
    assert!(rows.iter().any(|s| matches!(&s.target, ararat_ffi::SuggestionTarget::History { url } if url == "https://docs.example.org/design/tokens") && s.subtitle == "History"));
    // A private window withholds them and marks the result so the bar can show its note (D7).
    let private = store.command_bar_session("test".into(), true).query("design tokens".into(), history);
    assert!(private.private_window);
    assert!(!private.rows.iter().any(|s| matches!(s.target, ararat_ffi::SuggestionTarget::History { .. })));

    // create_tab puts a selected tab in the shown space's Today; set_tab_url edits it.
    let before = store.snapshot("test".into());
    let shown = before.shown_space_id.clone().unwrap_or_else(|| before.spaces[0].id.clone());
    let created = store.create_tab("test".into(), "https://example.org/from-bar".into()).unwrap();
    let created_id = created.selected_id.clone().unwrap();
    let space = created.spaces.iter().find(|space| space.id == shown).unwrap();
    assert!(space.today.iter().any(|row| row.id == created_id && row.url.as_deref() == Some("https://example.org/from-bar")));
    let edited = store.set_tab_url("test".into(), created_id.clone(), "https://example.org/edited".into()).unwrap();
    let space = edited.spaces.iter().find(|space| space.id == shown).unwrap();
    assert!(space.today.iter().any(|row| row.id == created_id && row.url.as_deref() == Some("https://example.org/edited")));
    assert!(store.set_tab_url("test".into(), "folder-docs".into(), "https://example.org/".into()).is_err());
}

// U25b D1: the collapsed pinned section is a core record, and a collapsed holder (folder or
// section) keeps the current row's path visible in the snapshot.
#[test]
fn a_collapsed_pinned_section_survives_reopen_and_keeps_the_current_pin_visible() {
    let path = fresh_db("section");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let imported = store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    assert!(!store.section_collapsed("space-work".into()));
    store.select_item("one".into(), "tab-spec".into()).unwrap();
    let collapsed = store.set_section_collapsed("one".into(), "space-work".into(), true).unwrap();
    assert!(store.section_collapsed("space-work".into()));
    // The current tab is inside the pinned folder, so its path stays and nothing else does.
    let pinned: Vec<_> = collapsed.spaces[0].pinned.iter().map(|row| row.id.as_str()).collect();
    assert_eq!(pinned, ["folder-docs", "tab-spec"]);
    // Favourites and Today are other containers and draw the same rows as before.
    assert_eq!(collapsed.spaces[0].favorites, imported.spaces[0].favorites);
    assert_eq!(collapsed.spaces[0].today, imported.spaces[0].today);
    // The record is device-only like FolderState: it stays out of the journal, so a sync
    // does not carry it, while the records table brings it back on reopen.
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'section_state'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 0);
    drop(conn);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.section_collapsed("space-work".into()));
    assert_eq!(store.snapshot("one".into()).spaces[0].pinned.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        ["folder-docs", "tab-spec"]);
    let expanded = store.set_section_collapsed("one".into(), "space-work".into(), false).unwrap();
    assert!(!store.section_collapsed("space-work".into()));
    assert_eq!(expanded.spaces[0].pinned.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        imported.spaces[0].pinned.iter().map(|row| row.id.as_str()).collect::<Vec<_>>());
    drop(store);
}

#[test]
fn an_open_empty_folder_emits_the_no_tabs_row_the_ui_draws() {
    let path = fresh_db("no-tabs");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.create_folder("one".into(), "empty".into(), "Empty".into(), "pin-work".into(), 1, vec![]).unwrap();
    let snapshot = store.snapshot("one".into());
    let pinned = &snapshot.spaces[0].pinned;
    let position = pinned.iter().position(|row| row.id == "empty").unwrap();
    let marker = &pinned[position + 1];
    assert_eq!(marker.kind, RowKind::NoTabs);
    assert_eq!(marker.parent_id, "empty");
    assert_eq!(marker.depth, pinned[position].depth + 1);
    assert_eq!(marker.title, "No tabs");
    assert_eq!(marker.url, None);
    // A folder that still holds a tab shows none.
    assert!(!pinned.iter().any(|row| row.kind == RowKind::NoTabs && row.parent_id == "folder-docs"));
    // A collapsed empty folder draws no marker either: its rows are closed.
    store.set_folder_collapsed("one".into(), "empty".into(), true).unwrap();
    assert!(!store.snapshot("one".into()).spaces[0].pinned.iter().any(|row| row.kind == RowKind::NoTabs));
    // Archive the folder's only tab and the marker comes back under the folder.
    store.set_folder_collapsed("one".into(), "empty".into(), false).unwrap();
    store.archive_item("one".into(), "tab-spec".into()).unwrap();
    let after = store.snapshot("one".into());
    let pinned = &after.spaces[0].pinned;
    let position = pinned.iter().position(|row| row.id == "folder-docs").unwrap();
    assert_eq!(pinned[position + 1].kind, RowKind::NoTabs);
    assert_eq!(pinned[position + 1].parent_id, "folder-docs");
    drop(store);
}

// U25b D6: Clear is one batch (one store write, all rows sharing an instant), archives the
// loaded and the unloaded rows of the shown space's Today, and leaves pins alone.
#[test]
fn clear_today_archives_every_today_row_at_once_and_keeps_pins() {
    let path = fresh_db("clear-today");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let imported = store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    assert!(imported.spaces[0].today.is_empty());
    let a = store.create_tab("one".into(), "https://a.example/".into()).unwrap().selected_id.unwrap();
    let b = store.create_tab("one".into(), "https://b.example/".into()).unwrap().selected_id.unwrap();
    let before = store.snapshot("one".into());
    assert_eq!(before.spaces[0].today.len(), 2);
    let cleared = store.clear_today("one".into(), "space-work".into()).unwrap().snapshot;
    assert!(cleared.spaces[0].today.is_empty());
    assert_eq!(cleared.spaces[0].pinned, before.spaces[0].pinned);
    assert_eq!(cleared.spaces[0].favorites, before.spaces[0].favorites);
    let archived: Vec<_> = cleared.archive.iter().filter(|entry| [a.as_str(), b.as_str()].contains(&entry.id.as_str())).collect();
    assert_eq!(archived.len(), 2);
    assert_eq!(archived[0].lifecycle_changed_at, archived[1].lifecycle_changed_at);
    assert!(cleared.selected_id.is_none());
    // The rows are on disk: a reopen reads the empty Today and the archive entries once.
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let reopened = store.snapshot("one".into());
    assert!(reopened.spaces[0].today.is_empty());
    assert!(reopened.archive.iter().any(|entry| entry.id == a));
    assert!(reopened.archive.iter().any(|entry| entry.id == b));
    // Clearing an empty Today writes nothing and answers with the same snapshot.
    assert_eq!(store.clear_today("one".into(), "space-work".into()).unwrap().snapshot, reopened);
    assert!(store.clear_today("one".into(), "missing".into()).is_err());
    drop(store);
}

#[test]
fn live_clear_undo_persists_the_selected_split_member() {
    let path = fresh_db("undo-clear-split");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), split_today_fixture(), None, None, None, None, None).unwrap();
    store.select_item("one".into(), "tab-b".into()).unwrap();
    let cleared = store.live_archive_today("one".into(), "space-work".into(), None).unwrap();
    let restored = store.undo_clear_today("one".into(), cleared.batch.unwrap()).unwrap();
    assert_eq!(restored.selected_id.as_deref(), Some("tab-b"));
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let reopened = store.snapshot("one".into());
    assert_eq!(store.restoration_candidate("one".into()).unwrap().id, "tab-b");
    for id in ["split-1", "tab-a", "tab-b"] {
        assert!(reopened.spaces[0].today.iter().any(|row| row.id == id && row.unloaded), "{id}");
    }
    drop(store);
}

// U25b D5: the New Tab row switch is a synced workspace record, shown by default.
#[test]
fn the_new_tab_row_setting_reads_through_the_ffi_and_survives_reopen() {
    let path = fresh_db("settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.settings().new_tab_row_shown);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    store.set_new_tab_row_shown("one".into(), false).unwrap();
    assert!(!store.settings().new_tab_row_shown);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(!store.settings().new_tab_row_shown);
    store.set_new_tab_row_shown("one".into(), true).unwrap();
    assert!(store.settings().new_tab_row_shown);
    drop(store);
    // Back at the built-in value, no row restates it; both writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

// U27h D8: the Little Window's frame is a device record: it survives a reopen and stays out
// of the sync journal.
#[test]
fn the_little_window_frame_reads_through_the_ffi_and_stays_off_the_journal() {
    let path = fresh_db("little-window-frame");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.little_window_frame(), None);
    let frame = LittleWindowFrame { x: 120.0, y: 80.0, width: 640.0, height: 400.0 };
    store.set_little_window_frame(Some(frame)).unwrap();
    assert_eq!(store.little_window_frame(), Some(frame));
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "little_window").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.little_window_frame(), Some(frame));
    // A moved frame replaces the one record; forgetting it removes the row.
    let moved = LittleWindowFrame { x: 300.0, y: 200.0, width: 720.0, height: 480.0 };
    store.set_little_window_frame(Some(moved)).unwrap();
    assert_eq!(store.little_window_frame(), Some(moved));
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "little_window").count(), 1);
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'little_window'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 0);
    drop(conn);
    store.set_little_window_frame(None).unwrap();
    assert_eq!(store.little_window_frame(), None);
    drop(store);
}

// U27d: the Appearance pane's Tooltips switch is the same synced workspace record, on by
// default, and it survives a reopen.
#[test]
fn the_tooltips_setting_reads_through_the_ffi_and_survives_reopen() {
    let path = fresh_db("tooltips-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.settings().tooltips_shown);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    store.set_tooltips_shown("one".into(), false).unwrap();
    assert!(!store.settings().tooltips_shown);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(!store.settings().tooltips_shown);
    // The New Tab row's own value is untouched by the Tooltips record.
    assert!(store.settings().new_tab_row_shown);
    store.set_tooltips_shown("one".into(), true).unwrap();
    assert!(store.settings().tooltips_shown);
    drop(store);
    // Back at the built-in value, no row restates it; both writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

// U27k D5: the Theme is the same synced workspace record, System by default, and a Dark or
// Light choice survives a reopen; a second store on the same file reads it back.
#[test]
fn the_theme_reads_through_the_ffi_and_survives_reopen() {
    use ararat_ffi::Theme;
    let path = fresh_db("theme-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().theme, Theme::System);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    store.set_theme("one".into(), Theme::Dark).unwrap();
    assert_eq!(store.settings().theme, Theme::Dark);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().theme, Theme::Dark);
    // The switches that share the record keep their own values.
    assert!(store.settings().new_tab_row_shown && store.settings().tooltips_shown);
    store.set_theme("one".into(), Theme::Light).unwrap();
    assert_eq!(store.settings().theme, Theme::Light);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().theme, Theme::Light);
    store.set_theme("one".into(), Theme::System).unwrap();
    assert_eq!(store.settings().theme, Theme::System);
    drop(store);
    // Back at the built-in value, no row restates it; all three writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 3);
}

// U27w W1: the Websites pane's eight defaults are the same synced workspace record, at the
// board's values until changed, and a change survives a reopen as one row.
#[test]
fn the_site_defaults_read_through_the_ffi_and_survive_reopen() {
    use ararat_ffi::SitePermissionValue;
    let path = fresh_db("site-defaults-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let initial = store.settings().site_defaults;
    assert_eq!(initial.camera, SitePermissionValue::Ask);
    assert_eq!(initial.popups, SitePermissionValue::Block);
    assert_eq!(initial.sound, SitePermissionValue::Allow);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let mut changed = initial.clone();
    changed.notifications = SitePermissionValue::Block;
    // Location accepts Allow as a default; Camera and Microphone do not (checked below).
    changed.location = SitePermissionValue::Allow;
    store.set_site_defaults("one".into(), changed.clone()).unwrap();
    assert_eq!(store.settings().site_defaults, changed);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    // A default Chromium refuses for its kind is refused here and writes nothing, so the pane
    // and Chromium cannot disagree.
    let mut refused = changed.clone();
    refused.camera = SitePermissionValue::Allow;
    assert!(matches!(store.set_site_defaults("one".into(), refused), Err(CoreError::Edit { .. })));
    let mut refused = changed.clone();
    refused.sound = SitePermissionValue::Ask;
    assert!(matches!(store.set_site_defaults("one".into(), refused), Err(CoreError::Edit { .. })));
    assert_eq!(store.settings().site_defaults, changed);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().site_defaults, changed);
    // The switches that share the record keep their own values.
    assert!(store.settings().new_tab_row_shown && store.settings().tooltips_shown);
    store.set_site_defaults("one".into(), ararat_ffi::SiteDefaults {
        camera: SitePermissionValue::Ask, microphone: SitePermissionValue::Ask, location: SitePermissionValue::Ask,
        notifications: SitePermissionValue::Ask, popups: SitePermissionValue::Block,
        automatic_downloads: SitePermissionValue::Ask, sound: SitePermissionValue::Allow, auto_picture_in_picture: SitePermissionValue::Ask,
    }).unwrap();
    drop(store);
    // Back at the built-in values, no row restates them; both writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

// U27c: the Spaces pane's scroll direction is the same synced workspace record, Natural by
// default, and it survives a reopen.
#[test]
fn the_space_scroll_direction_reads_through_the_ffi_and_survives_reopen() {
    use ararat_ffi::SpaceScrollDirection;
    let path = fresh_db("space-scroll-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().space_scroll_direction, SpaceScrollDirection::Natural);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    store.set_space_scroll_direction("one".into(), SpaceScrollDirection::Reversed).unwrap();
    assert_eq!(store.settings().space_scroll_direction, SpaceScrollDirection::Reversed);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().space_scroll_direction, SpaceScrollDirection::Reversed);
    // The New Tab row's own value is untouched by the direction's record.
    assert!(store.settings().new_tab_row_shown);
    store.set_space_scroll_direction("one".into(), SpaceScrollDirection::Natural).unwrap();
    assert_eq!(store.settings().space_scroll_direction, SpaceScrollDirection::Natural);
    drop(store);
    // Back at the built-in value, no row restates it; both writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

// Design's review-1 decision 3: selection ignores the section's collapse, so the candidates
// are the space's rows as if the section were open; the holder rule then keeps the chosen
// pin visible.
#[test]
fn choosing_a_row_ignores_the_sections_collapse() {
    let path = fresh_db("section-selection");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let imported = store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap().snapshot;
    assert_eq!(imported.spaces[0].today_count, 0);
    store.select_item("one".into(), "tab-mail".into()).unwrap();
    store.set_section_collapsed("one".into(), "space-work".into(), true).unwrap();
    // A link routed to a pin under the collapsed section selects it and the pin shows.
    assert_eq!(store.item_space("tab-spec".into()).as_deref(), Some("space-work"));
    let routed = store.show_space_selecting_tab("one".into(), "space-work".into(), "tab-spec".into()).unwrap();
    assert_eq!(routed.selected_id.as_deref(), Some("tab-spec"));
    assert_eq!(routed.spaces[0].pinned.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
        ["folder-docs", "tab-spec"]);
    // Switching to the space with an empty Today keeps a selection instead of clearing it.
    store.show_space("one".into(), "space-home".into()).unwrap();
    let back = store.show_space_selecting("one".into(), "space-work".into()).unwrap();
    let selected = back.selected_id.expect("a pin stays selected");
    assert!(back.spaces[0].pinned.iter().any(|row| row.id == selected));
    drop(store);
}

// Review 1, 6b: the section record names the space, so deleting the space deletes it.
#[test]
fn deleting_a_space_removes_its_section_record() {
    let path = fresh_db("section-delete");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.set_section_collapsed("one".into(), "space-work".into(), true).unwrap();
    assert!(store.section_collapsed("space-work".into()));
    store.live_delete_space("one".into(), "space-work".into()).unwrap();
    assert!(!store.section_collapsed("space-work".into()));
    assert!(!records(&path).iter().any(|(kind, id, _)| kind == "section_state" && id == "space-work"));
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(!store.section_collapsed("space-work".into()));
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "section_state"));
    drop(store);
}

// Design's review-1 decision 3 as review 2 read it: choosing a row ignores collapse, closed
// folders included.
#[test]
fn choosing_a_row_ignores_a_closed_folder() {
    let path = fresh_db("folder-selection");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.select_item("one".into(), "tab-mail".into()).unwrap();
    store.set_folder_collapsed("one".into(), "folder-docs".into(), true).unwrap();
    // A link routed to a pin inside the closed folder selects it. Selecting a hidden row
    // opens its ancestors (the existing rule), so the folder shows open with its pin.
    let routed = store.show_space_selecting_tab("one".into(), "space-work".into(), "tab-spec".into()).unwrap();
    assert_eq!(routed.selected_id.as_deref(), Some("tab-spec"));
    let folder = routed.spaces[0].pinned.iter().find(|row| row.id == "folder-docs").unwrap();
    assert!(!folder.collapsed);
    assert!(routed.spaces[0].pinned.iter().any(|row| row.id == "tab-spec"));
    // A space switch keeps a last selection inside a closed folder without opening it: the
    // pin's row is there while its folder is still collapsed, so only the path shows it.
    store.set_folder_collapsed("one".into(), "folder-docs".into(), true).unwrap();
    store.show_space("one".into(), "space-home".into()).unwrap();
    let back = store.show_space_selecting("one".into(), "space-work".into()).unwrap();
    assert_eq!(back.selected_id.as_deref(), Some("tab-spec"));
    let pinned = &back.spaces[0].pinned;
    assert!(pinned.iter().find(|row| row.id == "folder-docs").unwrap().collapsed);
    assert!(pinned.iter().any(|row| row.id == "tab-spec"));
    drop(store);
}

#[test]
fn privacy_mismatch_is_an_error_before_any_state_or_revision_changes() {
    let path = fresh_db("privacy-contract");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("test".into(), today_fixture(), None, None, None, None, None).unwrap();
    let before = store.snapshot("test".into());
    let db = Connection::open(&path).unwrap();
    let journal_before: i64 = db.query_row("SELECT count(*) FROM journal", [], |row| row.get(0)).unwrap();
    let tab = LiveTab { off_the_record: true, profile: Profile::Default, live_id: "private".into(), item: None, opener: None, navigated: true, url: Some("https://private.example/".into()), title: None };
    let mut tx = LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Chrome, strips: vec![LiveStrip { window: "test".into(), tabs: vec![tab], active: Some("private".into()) }] };
    assert!(matches!(store.live_apply(tx.clone()), Err(CoreError::Live { .. })));
    let regular = LiveTab { off_the_record: false, profile: Profile::Default, live_id: "regular".into(), item: None, opener: None, navigated: false, url: None, title: None };
    let mixed = LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine, strips: vec![
        LiveStrip { window: "regular".into(), tabs: vec![regular], active: None }, tx.strips[0].clone(),
    ] };
    assert!(matches!(store.live_apply(mixed), Err(CoreError::Live { .. })));
    let empty_private = LiveTransaction { off_the_record: true, epoch: 1, rev: 0, cause: LiveCause::Engine, strips: vec![] };
    assert!(matches!(store.live_apply(empty_private), Err(CoreError::Live { .. })));
    tx.off_the_record = true;
    assert!(matches!(store.live_apply(tx.clone()), Err(CoreError::Live { .. })));
    assert_eq!(store.snapshot("test".into()), before);
    assert_eq!(db.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap(), journal_before);
    tx.off_the_record = false;
    tx.strips[0].tabs[0].off_the_record = false;
    assert!(store.live_apply(tx).unwrap().applied);
    let expected = store.snapshot("test".into());
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("test".into()), expected);
}

#[test]
fn private_workspace_is_volatile_isolated_and_rejects_persistent_operations() {
    let dir = fresh_db("private-directory");
    std::fs::create_dir(&dir).unwrap();
    let one = WorkspaceStore::open_private(Profile::Default);
    let other = WorkspaceStore::open_private(Profile::Named("Profile 1".into()));
    let snapshot = one.create_tab("w".into(), "https://private.example/a".into()).unwrap();
    let id = snapshot.selected_id.unwrap();
    assert_eq!(snapshot.spaces.len(), 1);
    assert!(snapshot.spaces[0].pinned.is_empty() && snapshot.spaces[0].favorites.is_empty());
    assert!(other.snapshot("w".into()).spaces[0].today.is_empty());
    assert!(one.import_arc_sidebar("w".into(), today_fixture(), None, None, None, None, None).is_err());
    assert!(one.archive_little_window("w".into(), "Default".into(), "https://private.example/".into(), "Private".into()).is_err());
    assert!(one.create_space("w".into(), "x".into(), "x".into()).is_err());
    assert!(one.create_folder("w".into(), "f".into(), "f".into(), "private:today".into(), 0, vec![]).is_err());
    assert!(one.move_item("w".into(), id.clone(), "private:pinned".into(), 0, false).is_err());
    assert!(other.move_item("w".into(), id.clone(), "private:today".into(), 0, false).is_err());
    one.select_item("w".into(), id.clone()).unwrap();
    let bar = one.command_bar_session("w".into(), false);
    let history = vec![ararat_ffi::HistoryEntry { title: "private.example history".into(), url: "https://history.example/".into(), last_visit: 1 }];
    assert!(!bar.query("history".into(), history).rows.iter().any(|row| matches!(row.target, ararat_ffi::SuggestionTarget::History { .. })));
    let closed = one.archive_item("w".into(), id).unwrap();
    assert!(closed.archive.is_empty() && closed.spaces[0].today.is_empty());
    assert!(one.pending_history_purges().unwrap().is_empty());
    one.set_window_presentation("w".into(), ararat_ffi::WindowPresentation {
        frame: None, sidebar_width: Some(280.0), sidebar_hidden: true,
    }).unwrap();
    assert!(one.kept_windows().is_empty());
    assert!(one.restoration_candidate("w".into()).is_none());
    one.create_tab("w".into(), "https://private.example/b".into()).unwrap();
    let cleared = one.clear_today("w".into(), "private".into()).unwrap();
    assert!(cleared.batch.is_none());
    assert!(cleared.snapshot.archive.is_empty() && cleared.snapshot.spaces[0].today.is_empty());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    let regular = WorkspaceStore::open(dir.join("regular.sqlite").display().to_string()).unwrap();
    regular.create_space("w".into(), "Regular".into(), "regular".into()).unwrap();
    let regular_tab = regular.create_tab("w".into(), "https://regular.example/".into()).unwrap();
    let regular_id = regular_tab.selected_id.unwrap();
    assert!(one.move_item("w".into(), regular_id, "private:today".into(), 0, false).is_err());
    assert!(one.snapshot("w".into()).spaces[0].today.is_empty());
    assert_eq!(regular.snapshot("w".into()).spaces[0].today.len(), 1);
    drop(regular);
    std::fs::remove_file(dir.join("regular.sqlite")).unwrap();
    drop(one); drop(other);
    std::fs::remove_dir(dir).unwrap();
    assert!(WorkspaceStore::open_private(Profile::Default).snapshot("w".into()).spaces[0].today.is_empty());
}

// U27i D8/D9: the Little Window's Open-in destination and close-after ride the synced settings
// record (they survive a reopen and reach the journal); "Remember its size and place" and the
// global shortcut stay on the device beside the frame (they survive a reopen off the journal).
#[test]
fn the_little_window_settings_read_through_the_ffi_and_the_device_stays_off_the_journal() {
    use ararat_ffi::{LittleWindowHotKey, LittleWindowOpenIn};
    let path = fresh_db("little-window-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().little_window_open_in, LittleWindowOpenIn::MostRecent);
    assert!(store.settings().little_window_close_after);
    assert!(store.little_window_device().remember_frame);
    assert_eq!(store.little_window_device().hot_key.map(|key| key.key), Some("n".into()));
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings" || kind == "little_window_device"));
    let snapshot = store.set_little_window_open_in("one".into(), LittleWindowOpenIn::Space("work".into())).unwrap();
    assert_eq!(snapshot.spaces.len(), store.snapshot("one".into()).spaces.len());
    store.set_little_window_close_after("one".into(), false).unwrap();
    store.set_little_window_remember_frame(false).unwrap();
    let custom = LittleWindowHotKey { key_code: 35, key: "p".into(), command: true, control: false, option: true, shift: false };
    store.set_little_window_hot_key(Some(custom.clone())).unwrap();
    assert_eq!(store.settings().little_window_open_in, LittleWindowOpenIn::Space("work".into()));
    assert!(!store.settings().little_window_close_after);
    assert!(!store.little_window_device().remember_frame);
    assert_eq!(store.little_window_device().hot_key, Some(custom.clone()));
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().little_window_open_in, LittleWindowOpenIn::Space("work".into()));
    assert!(!store.settings().little_window_close_after);
    assert!(!store.little_window_device().remember_frame);
    assert_eq!(store.little_window_device().hot_key, Some(custom));
    // The synced pair reached the journal; the device record never does.
    let conn = Connection::open(&path).unwrap();
    let settings: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    let device: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'little_window_device'", [], |row| row.get(0)).unwrap();
    assert_eq!(settings, 2);
    assert_eq!(device, 0);
    drop(conn);
    // Turning the global shortcut off is a stored None, not the built-in record.
    store.set_little_window_hot_key(None).unwrap();
    assert_eq!(store.little_window_device().hot_key, None);
    // Back at every built-in value, both device rows and the settings row are gone.
    store.set_little_window_hot_key(Some(LittleWindowHotKey { key_code: 45, key: "n".into(), command: true, control: false, option: true, shift: false })).unwrap();
    store.set_little_window_remember_frame(true).unwrap();
    store.set_little_window_open_in("one".into(), LittleWindowOpenIn::MostRecent).unwrap();
    store.set_little_window_close_after("one".into(), true).unwrap();
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let kinds = records(&path);
    assert!(!kinds.iter().any(|(kind, _, _)| kind == "little_window_device"));
    assert_eq!(store.settings().little_window_open_in, LittleWindowOpenIn::MostRecent);
    assert!(store.settings().little_window_close_after);
    assert!(store.little_window_device().remember_frame);
    drop(store);
}

// U27p P2/P3: the Privacy pane's record is the same synced workspace record, at the board's
// values until changed, and a change survives a reopen as one row.
#[test]
fn the_privacy_record_reads_through_the_ffi_and_survives_reopen() {
    use ararat_ffi::{HistoryRetention, PrivacySettings, ThirdPartyCookies};
    let path = fresh_db("privacy-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().privacy, PrivacySettings {
        third_party_cookies: ThirdPartyCookies::Block,
        global_privacy_control: true,
        history_retention: HistoryRetention::Year,
    });
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let changed = PrivacySettings { third_party_cookies: ThirdPartyCookies::Allow,
        global_privacy_control: false, history_retention: HistoryRetention::Week };
    store.set_privacy("one".into(), changed.clone()).unwrap();
    assert_eq!(store.settings().privacy, changed);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    // The same record again writes nothing.
    store.set_privacy("one".into(), changed.clone()).unwrap();
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().privacy, changed);
    // The fields that share the record keep their own values.
    assert!(store.settings().new_tab_row_shown && store.settings().site_defaults.notifications
        == ararat_ffi::SitePermissionValue::Ask);
    store.set_privacy("one".into(), PrivacySettings {
        third_party_cookies: ThirdPartyCookies::Block,
        global_privacy_control: true,
        history_retention: HistoryRetention::Year,
    }).unwrap();
    drop(store);
    // Back at the built-in values, no row restates them; both writes reached the synced journal.
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

// P5b: When Ararat opens is the same synced workspace record, Restore until changed, and a
// change survives a reopen as one row.
#[test]
fn the_startup_choice_reads_through_the_ffi_and_survives_reopen() {
    use ararat_ffi::StartupBehavior;
    let path = fresh_db("startup-settings");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().startup, StartupBehavior::RestoreWindows);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    store.set_startup("one".into(), StartupBehavior::NewWindow).unwrap();
    assert_eq!(store.settings().startup, StartupBehavior::NewWindow);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    // The same value again writes nothing.
    store.set_startup("one".into(), StartupBehavior::NewWindow).unwrap();
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 1);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.settings().startup, StartupBehavior::NewWindow);
    // The fields that share the record keep their own values.
    assert!(store.settings().new_tab_row_shown);
    store.set_startup("one".into(), StartupBehavior::RestoreWindows).unwrap();
    drop(store);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'settings'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 2);
}

#[test]
fn live_auto_archive_returns_close_targets_and_the_committed_snapshot() {
    let path = fresh_db("live-auto-archive");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    let before = store.import_arc_sidebar("one".into(), today_fixture(), None, None, None, None, None).unwrap().snapshot;
    let a = store.live_open("one".into(), "tab-a".into(), "https://a.test/".into()).unwrap();
    let pin = store.live_open("one".into(), "tab-spec".into(), "https://pin.test/".into()).unwrap();
    store.select_item("one".into(), "tab-b".into()).unwrap();
    let batch = store.live_auto_archive("one".into(), u64::MAX, vec![]).unwrap().unwrap();
    assert_eq!(batch.targets.len(), 1);
    assert_eq!(batch.targets[0].live_id, a.id);
    assert_eq!(batch.targets[0].command.item, "tab-a");
    assert_eq!(store.live_tab("tab-spec".into()), Some(pin.id));
    assert_eq!(batch.snapshot.selected_id.as_deref(), Some("tab-b"));
    assert!(batch.snapshot.spaces[0].today.iter().any(|row| row.id == "tab-b"));
    assert_eq!(batch.snapshot.spaces[0].favorites, before.spaces[0].favorites);
    assert!(batch.snapshot.archive.iter().any(|entry| entry.id == "tab-a"));
    assert_eq!(batch.snapshot, store.snapshot("one".into()));
    assert!(store.live_settle_close(batch.targets[0].command.id.clone()));
    assert!(store.live_auto_archive("one".into(), u64::MAX, vec![]).unwrap().is_none());
}

#[test]
fn live_delete_shown_space_returns_only_its_loaded_rows_and_the_neighbour_snapshot() {
    let path = fresh_db("live-delete-space");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), today_fixture(), None, None, None, None, None).unwrap();
    let a = store.live_open("one".into(), "tab-a".into(), "https://a.test/".into()).unwrap();
    let pin = store.live_open("one".into(), "tab-spec".into(), "https://pin.test/".into()).unwrap();
    let favorite = store.live_open("one".into(), "tab-mail".into(), "https://favorite.test/".into()).unwrap();
    let batch = store.live_delete_space("one".into(), "space-work".into()).unwrap();
    let mut ids: Vec<_> = batch.targets.iter().map(|target| target.live_id.clone()).collect();
    ids.sort();
    let mut expected = vec![a.id, pin.id, favorite.id]; expected.sort();
    assert_eq!(ids, expected);
    assert_eq!(batch.snapshot.shown_space_id.as_deref(), Some("space-home"));
    assert_eq!(store.live_tab("tab-mail".into()), None);
    assert_eq!(batch.snapshot, store.snapshot("one".into()));
    assert!(store.live_delete_space("one".into(), "space-home".into()).is_err());
    for target in batch.targets { assert!(store.live_settle_close(target.command.id)); }
    drop(store);
    assert_eq!(WorkspaceStore::open(path.display().to_string()).unwrap().snapshot("one".into()).spaces.len(), 1);
}

#[test]
fn archive_groups_and_clear_are_profile_scoped_and_persist_in_one_edit() {
    let path = fresh_db("archive-groups-clear");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.import_arc_sidebar("one".into(), FIXTURE.into(), None, None, None, None, None).unwrap();
    store.move_item("one".into(), "split-1".into(), "today-work".into(), 0, false).unwrap();
    let archived = store.archive_item("one".into(), "split-1".into()).unwrap();
    assert_eq!(archived.archive.len(), 1);
    assert_eq!(archived.archive[0].id, "split-1");
    assert_eq!(archived.archive[0].title, "A / B");
    let restored = store.restore_item("one".into(), "split-1".into(), None).unwrap();
    assert!(restored.archive.is_empty());
    let layout = store.split_layout("split-1".into()).unwrap();
    assert_eq!(layout.children.iter().map(|pane| pane.id.as_str()).collect::<Vec<_>>(), ["tab-a", "tab-b"]);
    store.archive_item("one".into(), "split-1".into()).unwrap();
    store.archive_little_window("one".into(), "Profile 1".into(), "https://little.test".into(), "Little".into()).unwrap();
    assert_eq!(store.snapshot("one".into()).archive.len(), 1);
    store.show_space("two".into(), "space-home".into()).unwrap();
    assert_eq!(store.snapshot("two".into()).archive[0].url, "https://little.test");
    let conn = Connection::open(&path).unwrap();
    let count = || conn.query_row("SELECT count(*) FROM journal", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = count();
    assert!(store.confirm_replica_clear_archive("one".into(), store.replica_clear_archive_preview("one".into()).unwrap()).unwrap().archive.is_empty());
    assert_eq!(count(), before + 3);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.snapshot("one".into()).archive.is_empty());
    assert_eq!(store.snapshot("two".into()).archive[0].url, "https://little.test");
    let (_, disk) = Store::open(&path).unwrap();
    for id in ["split-1", "tab-a", "tab-b"] { assert!(!disk.items.contains_key(id)); }
    assert_eq!(disk.archive()[0].archive.as_ref().unwrap().source, "littleArc");
}

// P5b: When Ararat opens is Open a new window, so the launch discards the kept Window records
// through the FFI, as a user's close does one at a time. The spaces and their rows stay.
#[test]
fn the_launch_discard_removes_the_kept_window_records_through_the_ffi() {
    let path = fresh_db("discard-windows");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    store.create_space("one".into(), "Work".into(), "work".into()).unwrap();
    store.show_space("two".into(), "work".into()).unwrap();
    store.set_window_presentation("two".into(), ararat_ffi::WindowPresentation {
        frame: None, sidebar_width: Some(260.0), sidebar_hidden: true,
    }).unwrap();
    let kept = store.kept_windows();
    assert_eq!(kept.first().unwrap().presentation.sidebar_width, Some(260.0));
    assert!(kept.first().unwrap().presentation.sidebar_hidden);
    assert_eq!(kept.first().map(|w| w.id.as_str()), Some("two"));
    // F9: each record carries the space a launch adopting it would show.
    assert_eq!(kept.first().and_then(|w| w.shown_space.as_deref()), Some("work"));
    store.discard_kept_windows().unwrap();
    assert!(store.kept_windows().is_empty());
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.kept_windows().is_empty());
    assert!(store.snapshot("fresh".into()).spaces.iter().any(|space| space.id == "work"));
}

// folder is refused before anything is written.
#[test]
fn the_download_device_reads_through_the_ffi_refuses_a_relative_folder_and_stays_out_of_the_journal() {
    use ararat_ffi::DownloadDevice;
    let path = fresh_db("download-device");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.download_device(), DownloadDevice::default());
    let refused = store.set_download_device(DownloadDevice { directory: "Desktop".into(), ask_where_to_save: false });
    assert!(refused.is_err());
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "download_device"));
    let changed = DownloadDevice { directory: "/Users/someone/Desktop".into(), ask_where_to_save: true };
    store.set_download_device(changed.clone()).unwrap();
    assert_eq!(store.download_device(), changed);
    // F3: the pair is a device record, so its row exists but never enters the sync journal.
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "download_device").count(), 1);
    assert_eq!(records(&path).iter().filter(|(kind, _, _)| kind == "settings").count(), 0);
    drop(store);
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert_eq!(store.download_device(), changed);
    let conn = Connection::open(&path).unwrap();
    let journalled: i64 = conn.query_row("SELECT count(*) FROM journal WHERE kind = 'download_device'", [], |row| row.get(0)).unwrap();
    assert_eq!(journalled, 0);
    // The startup choice is the synced one and keeps its own value beside it.
    store.set_startup("one".into(), ararat_ffi::StartupBehavior::NewWindow).unwrap();
    assert_eq!(store.settings().startup, ararat_ffi::StartupBehavior::NewWindow);
    assert_eq!(store.download_device(), changed);
    drop(store);
}

#[test]
fn warn_before_quitting_defaults_on_and_survives_reopen() {
    let path = fresh_db("warn-before-quitting");
    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(store.settings().warn_before_quitting);
    store.set_warn_before_quitting("one".into(), false).unwrap();
    drop(store);

    let store = WorkspaceStore::open(path.display().to_string()).unwrap();
    assert!(!store.settings().warn_before_quitting);
    assert_eq!(store.settings().startup, ararat_ffi::StartupBehavior::RestoreWindows);
    store.set_warn_before_quitting("one".into(), true).unwrap();
    drop(store);
    assert!(!records(&path).iter().any(|(kind, _, _)| kind == "settings"));
}

#[test]
fn only_a_newer_workspace_returns_newer_data() {
    assert_eq!(ararat_core::storage::SCHEMA_VERSION, 12);
    for version in 2..=11 {
        let path = fresh_db(&format!("old-{version}"));
        let name = path.display().to_string();
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", version).unwrap();
        drop(db);
        assert_eq!(ararat_ffi::newer_workspace_message(name.clone()), None);
        drop(WorkspaceStore::open_browser(name, true).unwrap());
        let db = Connection::open(&path).unwrap();
        assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 12);
    }
    let path = fresh_db("newer");
    let open = || WorkspaceStore::open_browser(path.display().to_string(), true);
    let warning = || ararat_ffi::newer_workspace_message(path.display().to_string());
    drop(open().unwrap());
    assert_eq!(warning(), None);
    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA journal_mode = DELETE; BEGIN EXCLUSIVE").unwrap();
    assert_eq!(warning(), None);
    assert!(matches!(open(), Err(CoreError::Store { message }) if message == "database is locked"));
    db.execute_batch("ROLLBACK").unwrap();
    db.pragma_update(None, "user_version", ararat_core::storage::SCHEMA_VERSION + 1).unwrap();
    drop(db);
    assert!(matches!(open(), Err(CoreError::NewerData { message }) if warning() == Some(message.clone())));
    std::fs::write(&path, b"not a database").unwrap();
    assert_eq!(warning(), None);
    assert!(matches!(open(), Err(CoreError::Store { message }) if message == "file is not a database"));
}

#[test]
fn deleted_elsewhere_can_be_canceled_resumed_or_kept_without_reusing_the_id() {
    use ararat_core::model::{Kind, Op, Record};
    let path = fresh_db("deleted-elsewhere");
    let open = || WorkspaceStore::open(path.display().to_string()).unwrap();
    let db = open();
    db.create_space("w".into(), "Home".into(), "home".into()).unwrap();
    db.register_regular_profiles(vec!["Work".into(), "Sync-unopened".into()]).unwrap();
    db.rename_profile("w".into(), "Work".into(), "Research".into()).unwrap();
    let old = db.logical_profile_id("Work".into()).unwrap();
    drop(db);
    {
        let (store, view) = Store::open(&path).unwrap();
        store.write_confirmed(vec![
            Op::Put(Record::RetiredProfile(view.logical_profile_id("Work").unwrap())),
            Op::Put(Record::RetiredProfile(view.logical_profile_id("Sync-unopened").unwrap())),
            Op::Delete(Kind::ProfileName, "Sync-unopened".into()),
        ]).unwrap();
    }
    let db = open();
    let snapshot = db.snapshot("w".into());
    assert_eq!(snapshot.profiles.len(), 1);
    assert_eq!(snapshot.deleted_elsewhere.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Sync-unopened", "Research"]);
    assert!(db.keep_as_new_profile("w".into(), "Default".into()).is_err());
    let plan = db.preview_profile_deletion("Work".into(), vec![]).unwrap();
    db.begin_profile_deletion(plan.clone()).unwrap();
    assert!(db.keep_as_new_profile("w".into(), "Work".into()).is_err());
    assert_eq!(db.snapshot("w".into()).deleted_elsewhere.len(), 1);
    db.cancel_profile_deletion("Work".into(), true).unwrap();
    assert_eq!(db.snapshot("w".into()).deleted_elsewhere, snapshot.deleted_elsewhere);
    let kept = db.keep_as_new_profile("w".into(), "Work".into()).unwrap();
    assert!(kept.profiles.iter().any(|p| p.directory == "Work" && p.name == "Research"));
    assert_eq!(kept.spaces, snapshot.spaces);
    assert!(db.begin_profile_deletion(plan).is_err());
    assert!(db.pending_profile_deletion().is_none());
    let new = db.logical_profile_id("Work".into()).unwrap();
    assert_ne!(old, new);
    db.begin_profile_deletion(db.preview_profile_deletion("Sync-unopened".into(), vec![]).unwrap()).unwrap();
    drop(db);
    let db = open();
    let pending = db.resumable_profile_deletion(vec![]).unwrap();
    assert_eq!(pending.directory, "Sync-unopened");
    db.resume_profile_deletion(pending).unwrap();
    db.finish_profile_deletion("Sync-unopened".into()).unwrap();
    assert_eq!(db.confirmed_profile_directories(), ["Sync-unopened"]);
    assert!(db.snapshot("w".into()).deleted_elsewhere.is_empty());
    assert_eq!(db.logical_profile_id("Work".into()), Some(new));
}
