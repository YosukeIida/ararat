mod sync_support;

use ararat_core::{
    storage::Store,
    sync::clock::{Reading, Sample},
};
use rusqlite::Connection;
use std::sync::atomic::Ordering;

use sync_support::*;

#[test]
fn continuous_relay_time_corrects_captured_minutes_and_expires_on_reboot() {
    let reading = |boot, millis| Reading {
        boot: String::from(boot),
        monotonic_millis: millis,
    };
    let sample = Sample {
        reading: reading("new", 100_000),
        relay_millis: 660_000,
    };
    assert_eq!(sample.captured_minute(Some(&reading("new", 99_999))), 10);
    assert_eq!(sample.captured_minute(Some(&reading("old", 1_000_000))), 11);
    assert_eq!(sample.now(&reading("new", 160_000)), Some(720_000));
    assert_eq!(sample.now(&reading("new", 400_001)), None);
    assert_eq!(sample.now(&reading("old", 160_000)), None);
}

#[test]
fn pinned_browser_preserves_an_existing_local_workspace_without_accessing_pins() {
    let path = temporary("local");
    let pins = pins(&path);
    let records = || {
        Connection::open(&path)
            .unwrap()
            .prepare("SELECT kind, id, body FROM records ORDER BY kind, id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<Vec<(String, String, String)>>>()
            .unwrap()
    };
    let (plain, mut workspace) = Store::open(&path).unwrap();
    plain
        .write_confirmed(workspace.create_space("w", "Work", "work").unwrap())
        .unwrap();
    drop(plain);
    let before = records();
    let (opened, mut local) = Store::open_pinned(&path, Some(false), pins.clone()).unwrap();
    assert_eq!(records(), before);
    assert!(!opened.sync_enabled());
    assert_eq!(opened.sync_restored_device().unwrap(), None);
    assert!(!opened.replica_active());
    opened
        .write_confirmed(local.create_space("w", "Home", "home").unwrap())
        .unwrap();
    drop(opened);
    let (reopened, persisted) = Store::open_pinned(&path, Some(true), pins.clone()).unwrap();
    assert_eq!(persisted, local);
    assert!(!reopened.sync_enabled());
    assert_eq!(reopened.sync_restored_device().unwrap(), None);
    drop(reopened);
    assert_eq!(pins.reads.load(Ordering::SeqCst), 0);
    assert_eq!(pins.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn a_sync_member_launches_and_saves_edits_without_reading_pins() {
    let path = temporary("member");
    drop(reopen(&path));
    let pins = pins(&path);
    local_state::start(&Connection::open(&path).unwrap(), &pins, A);
    let reads = pins.reads.load(Ordering::SeqCst);
    let (member, mut workspace) = Store::open_pinned(&path, Some(false), pins.clone()).unwrap();
    assert!(member.replica_active());
    let mut ops = vec![workspace.bind_profile("Default", PROFILE).unwrap()];
    workspace.apply(&ops[0]);
    ops.extend(workspace.create_space("w", "Work", "work").unwrap());
    member.write_confirmed(ops).unwrap();
    assert_eq!(member.replica_pending().unwrap().edits, 1);
    assert_eq!(pins.reads.load(Ordering::SeqCst), reads);
}

#[test]
fn pinned_browser_uses_the_channel_shortcut_only_on_first_migration() {
    for enabled in [true, false] {
        let path = temporary("shortcut");
        std::fs::File::create(&path).unwrap();
        for requested in [enabled, !enabled] {
            let (_, workspace) = Store::open_pinned(&path, Some(requested), pins(&path)).unwrap();
            assert_eq!(workspace.little_window_device.hot_key.is_some(), enabled);
        }
    }
}

#[test]
fn archive_deletions_leave_the_same_history_purges_with_and_without_sync() {
    use ararat_core::model::{Profile, ProfileName, SplitSide, Workspace};
    let mut ws = Workspace::default();
    ws.apply(&ararat_core::model::Op::Put(
        ararat_core::model::Record::ProfileBinding {
            directory: "Default".into(),
            profile_id: PROFILE,
        },
    ));
    ws.apply(&ararat_core::model::Op::Put(
        ararat_core::model::Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName {
                name: "Personal".into(),
                user_renamed: true,
            },
        },
    ));
    let mut tabs = Vec::new();
    ws.create_space("w", "Today", "one").unwrap();
    for n in 0..7 {
        ws.create_tab("w", &format!("https://example.test/{n}"))
            .unwrap();
        tabs.push(ws.selected("w").unwrap().to_owned());
    }
    ws.archive_item(&tabs[0]).unwrap();
    ws.make_split(&tabs[2], &tabs[3], SplitSide::Right).unwrap();
    ws.create_folder("folder", "Folder", &ws.spaces[0].pinned.clone(), 0, &tabs[4..5])
        .unwrap();
    ws.archive_item(&tabs[4]).unwrap();
    let now = ws.last_selected.values().max().unwrap() + 48 * 60 * 60_000;
    assert!(!ws.is_archived(&tabs[1]));
    ws.auto_archive(now).unwrap();
    assert!(ws.is_archived(&tabs[1]));
    let local = ws.clone();
    let (off, _) = Store::open(&temporary("purge-off")).unwrap();
    off.write_confirmed(local.to_ops()).unwrap();
    let collect = |prior: &std::collections::HashMap<String, (Profile, String, u64)>, cleared: Workspace| {
        let mut purges: Vec<_> = cleared
            .history_purges
            .iter()
            .filter(|(id, _)| !prior.contains_key(*id))
            .map(|(_, (profile, item, at))| {
                assert!(*at > 0);
                assert!(!cleared.items.contains_key(item));
                assert!(!cleared.history_profiles.contains_key(item));
                (item.clone(), profile.directory().to_owned())
            })
            .collect();
        purges.sort();
        purges
    };
    let run_off = |mut current: Workspace| {
        let prior = current.history_purges.clone();
        for id in &tabs[..2] {
            let ops = current.delete_archive_item(id).unwrap();
            off.write_confirmed(ops.clone()).unwrap();
            for op in &ops { current.apply(op); }
        }
        let ids = off.replica_clear_preview(current, Some(&Profile::Default));
        let cleared = off.confirm_clear(ids).unwrap().unwrap();
        collect(&prior, cleared)
    };
    let expected = run_off(local);

    let relay = sync_support::local_state::LocalState::default();
    relay.restarts.set(1);
    let on = sync_support::local_state::Mac::new(A);
    on.edit(|w| {
        let ops = ws.to_ops();
        *w = ws.clone();
        ops
    });
    on.sync(&relay, sync_support::local_state::NOW);
    let run_on = |mut current: Workspace| {
        let prior = current.history_purges.clone();
        for id in &tabs[..2] {
            let ops = current.delete_archive_item(id).unwrap();
            on.store.write_confirmed(ops.clone()).unwrap();
            for op in &ops { current.apply(op); }
        }
        let ids = on.store.replica_clear_preview(current, Some(&Profile::Default));
        on.store
            .confirm_replica_clear("w".into(), ids.into_iter().collect())
            .unwrap();
        on.sync(&relay, sync_support::local_state::NOW + 100);
        collect(&prior, on.view())
    };
    assert_eq!(expected.len(), 6);
    assert_eq!(run_on(ws), expected);
}

#[test]
fn restored_history_is_newer_than_the_pending_purge_after_restart() {
    use ararat_core::model::{Op, Record};
    let path = temporary("future-purge");
    let (db, mut ws) = reopen(&path);
    let mut ops = ws.create_space("w", "Today", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://example.test/").unwrap());
    let id = ws.selected("w").unwrap().to_owned();
    let live = 4_000_000_000_000;
    ws.items.get_mut(&id).unwrap().lifecycle_changed_at = live;
    ops.push(Op::Put(Record::Item(ws.items[&id].clone())));
    ops.extend(ws.archive_item(&id).unwrap());
    db.write_confirmed(ops).unwrap();
    drop(db);
    let (_db, mut ws) = reopen(&path);
    let purge = ws.history_purges.values().find(|(_, item, _)| item == &id).unwrap().2;
    assert!(purge > live);
    ws.restore_item("w", &id).unwrap();
    assert!(ws.items[&id].lifecycle_changed_at > purge);
}
