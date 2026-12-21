mod sync_support;

use ararat_core::{
    storage::Store,
    sync::{
        WriterState,
        clock::{Reading, Sample},
        merge::LogState,
        wire::{Key, Operation, Verb},
    },
};
use rusqlite::Connection;
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

use sync_support::*;

#[test]
fn interruption_after_each_independent_write_fences_the_reopened_incarnation() {
    let (epoch, genesis, _, _) = fixture();
    let now = 1_796_000_000_000;
    for phase in ["edit", "seal", "send", "ack", "receive", "restore"] {
        let path = temporary(phase);
        let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
        let edit = workspace.create_space("owner", "One", "space").unwrap();
        if phase != "edit" {
            origin.write_confirmed(edit.clone()).unwrap();
        }
        let sealed = match phase {
            "edit" | "seal" | "restore" => None,
            _ => origin
                .seal_sync(epoch.clone(), Zeroizing::new(A), now)
                .unwrap(),
        };
        if matches!(phase, "ack" | "receive") {
            origin
                .sync_mark_sent(sealed.as_ref().unwrap().header.name)
                .unwrap();
        }
        if phase == "receive" {
            origin
                .sync_mark_acknowledged(sealed.as_ref().unwrap().header.name)
                .unwrap();
        }
        let before = origin.independent_pins().unwrap().unwrap();
        pins(&path).fail_after_write.store(true, Ordering::SeqCst);
        let failure = match phase {
            "edit" => origin.write_confirmed(edit).unwrap_err(),
            "seal" => origin
                .seal_sync(epoch.clone(), Zeroizing::new(A), now)
                .unwrap_err(),
            "send" => origin
                .sync_mark_sent(sealed.unwrap().header.name)
                .unwrap_err(),
            "ack" => origin
                .sync_mark_acknowledged(sealed.unwrap().header.name)
                .unwrap_err(),
            "receive" => {
                let sealed = sealed.unwrap();
                origin
                    .receive_sync(epoch.clone(), sealed.header.name, sealed.raw, now)
                    .unwrap_err()
            }
            "restore" => origin.fence_restored_sync().unwrap_err(),
            _ => unreachable!(),
        };
        assert!(failure.0.contains("Interrupted"), "{phase}");
        assert_eq!(
            origin.independent_pins().unwrap().unwrap().generation,
            before.generation + 1
        );
        drop(origin);
        let (reopened, _) = reopen(&path);
        assert_eq!(reopened.writer_state().unwrap(), Some(WriterState::Fenced));
        assert!(
            reopened
                .seal_sync(epoch.clone(), Zeroizing::new(A), now)
                .is_err()
        );
        assert!(reopened.sync_state().unwrap().heads().is_empty());
    }
}

#[test]
fn a_restored_database_keeps_the_newer_independent_tombstone_pin() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("restore");
    let backup = temporary("before-tombstone");
    let (origin, _) = store(&path, &A, &epoch, &genesis, "Default");
    Connection::open(&path)
        .unwrap()
        .execute("VACUUM INTO ?1", [backup.to_str().unwrap()])
        .unwrap();
    let key = Key::v1("retired_future_record", "one");
    let gone = seal(
        &LogState::default(),
        &epoch,
        &B,
        vec![Operation {
            key: key.clone(),
            verb: Verb::Delete,
            body: None,
        }],
        10,
    );
    origin
        .receive_sync(epoch.clone(), gone.header.name, gone.raw, 10)
        .unwrap();
    let newer = origin.independent_pins().unwrap().unwrap();
    assert_eq!(newer.heads[0].digest, gone.chain);
    assert_eq!(
        origin.sync_state().unwrap().winners()[&key].operation.verb,
        Verb::Delete
    );
    let (restored, _) = Store::open_pinned(&backup, None, pins(&path)).unwrap();
    assert_eq!(restored.writer_state().unwrap(), Some(WriterState::Fenced));
    assert_eq!(restored.independent_pins().unwrap(), Some(newer));
    assert!(restored.seal_sync(epoch, Zeroizing::new(A), 11).is_err());
}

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
fn derived_archive_respects_the_strict_minute_boundary_and_never_writes() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("archive-clock");
    let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    let reading = Reading {
        boot: "fixture".into(),
        monotonic_millis: 0,
    };
    let initial = 60_000_000;
    let sample_at = |relay_millis| {
        origin
            .sync_record_sample(Sample {
                reading: reading.clone(),
                relay_millis,
            })
            .unwrap()
    };
    sample_at(initial);
    origin
        .write_confirmed(workspace.create_space("w", "Today", "space").unwrap())
        .unwrap();
    origin
        .write_confirmed(
            workspace
                .create_tab("w", "https://example.test/selected-one")
                .unwrap(),
        )
        .unwrap();
    let one = workspace.selected("w").unwrap().to_owned();
    origin
        .write_confirmed(
            workspace
                .create_tab("w", "https://example.test/selected-two")
                .unwrap(),
        )
        .unwrap();
    let two = workspace.selected("w").unwrap().to_owned();
    let (ops, split) = workspace
        .make_split(&one, &two, ararat_core::model::SplitSide::Right)
        .unwrap();
    origin.write_confirmed(ops).unwrap();
    origin
        .write_confirmed(
            workspace
                .create_tab("w", "https://example.test/idle")
                .unwrap(),
        )
        .unwrap();
    let idle = workspace.selected("w").unwrap().to_owned();
    origin
        .write_confirmed(workspace.select_item("w", &split.split).unwrap())
        .unwrap();
    let threshold = initial + 12 * 60 * 60_000;
    sample_at(threshold);
    assert!(
        !origin
            .sync_archive_view(workspace.clone())
            .unwrap()
            .is_archived(&idle)
    );
    sample_at(threshold + 60_000);
    let before = origin.independent_pins().unwrap();
    let counts = origin.sync_pending().unwrap();
    let view = origin.sync_archive_view(workspace.clone()).unwrap();
    assert!(view.is_archived(&idle));
    assert_eq!(view.items[&idle].lifecycle_changed_at, threshold + 60_000);
    assert!(!view.is_archived(&one) && !view.is_archived(&two));
    assert!(!reopen(&path).1.is_archived(&idle));
    assert_eq!(origin.independent_pins().unwrap(), before);
    assert_eq!(origin.sync_pending().unwrap(), counts);

    *pins(&path).reading.lock().unwrap() = Some(Reading {
        boot: reading.boot.clone(),
        monotonic_millis: 60 * 60_000,
    });
    assert!(
        origin
            .sync_archive_view(workspace.clone())
            .unwrap()
            .is_archived(&idle)
    );
    *pins(&path).reading.lock().unwrap() = Some(Reading {
        boot: "new".into(),
        monotonic_millis: 0,
    });
    assert!(
        !origin
            .sync_archive_view(workspace.clone())
            .unwrap()
            .is_archived(&idle)
    );
    let away = threshold + 13 * 60 * 60_000;
    let mut window = workspace.windows["w"].clone();
    window.selected = Some(idle);
    origin
        .write_confirmed(vec![ararat_core::model::Op::Put(
            ararat_core::model::Record::Window(window),
        )])
        .unwrap();
    let after_reboot = pins(&path).reading.lock().unwrap().clone().unwrap();
    origin
        .sync_record_sample(Sample {
            reading: after_reboot,
            relay_millis: away,
        })
        .unwrap();
    origin
        .write_confirmed(vec![ararat_core::model::Op::Put(
            ararat_core::model::Record::LastSelected {
                item: split.split,
                at: away,
            },
        )])
        .unwrap();
    let stored = reopen(&path).1;
    assert!(away - stored.last_selected[&one] > 12 * 60 * 60_000);
    let view = origin.sync_archive_view(stored).unwrap();
    assert!(!view.is_archived(&one) && !view.is_archived(&two));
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
    assert_eq!(opened.writer_state().unwrap(), None);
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
fn pinned_browser_resumes_a_member_with_matching_pins() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("member");
    drop(store(&path, &A, &epoch, &genesis, "Default"));
    let pins = pins(&path);
    let reads = pins.reads.load(Ordering::SeqCst);
    let (member, mut workspace) = Store::open_pinned(&path, Some(false), pins.clone()).unwrap();
    assert_eq!(pins.reads.load(Ordering::SeqCst), reads);
    assert!(member.sync_enabled());
    assert_eq!(member.sync_restored_device().unwrap(), None);
    member
        .write_confirmed(workspace.create_space("w", "Work", "work").unwrap())
        .unwrap();
    assert_eq!(member.writer_state().unwrap(), Some(WriterState::Unsealed));
    member
        .seal_sync(epoch, Zeroizing::new(A), 1_796_000_000_000)
        .unwrap();
    assert_eq!(member.writer_state().unwrap(), Some(WriterState::Sealed));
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
    use ararat_core::model::{Profile, SplitSide, Workspace};
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("purge-parity");
    let (on, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Today", "one").unwrap();
    let mut tabs = Vec::new();
    for n in 0..7 {
        ops.extend(ws.create_tab("w", &format!("https://example.test/{n}")).unwrap());
        tabs.push(ws.selected("w").unwrap().to_owned());
    }
    ops.extend(ws.archive_item(&tabs[0]).unwrap());
    ops.extend(ws.make_split(&tabs[2], &tabs[3], SplitSide::Right).unwrap().0);
    ops.extend(ws.create_folder("folder", "Folder", &ws.spaces[0].pinned.clone(), 0, &tabs[4..5]).unwrap());
    ops.extend(ws.archive_item(&tabs[4]).unwrap());
    on.write_confirmed(ops).unwrap();
    let now = ws.last_selected.values().max().unwrap() + 48 * 60 * 60_000;
    on.sync_record_sample(Sample {
        reading: Reading { boot: "fixture".into(), monotonic_millis: 0 },
        relay_millis: now,
    }).unwrap();
    let expired = on.sync_archive_view(ws.clone()).unwrap();
    assert!(expired.is_archived(&tabs[1]) && !ws.is_archived(&tabs[1]));
    let mut local = expired;
    local.history_purges = ws.history_purges.clone();
    let (off, _) = Store::open(&temporary("purge-off")).unwrap();
    off.write_confirmed(local.to_ops()).unwrap();
    let run = |db: &Store, mut current: Workspace| {
        let prior = current.history_purges.clone();
        for id in &tabs[..2] {
            let mut view = db.sync_archive_view(current.clone()).unwrap();
            let ops = view.delete_archive_item(id).unwrap();
            db.write_confirmed(ops.clone()).unwrap();
            for op in &ops { current.apply(op); }
        }
        let ids = db.sync_clear_preview(current, Some(&Profile::Default)).unwrap();
        let cleared = db.confirm_clear(ids).unwrap().unwrap();
        let mut purges: Vec<_> = cleared.history_purges.iter()
            .filter(|(id, _)| !prior.contains_key(*id))
            .map(|(_, (profile, item, at))| {
                assert!(*at > 0);
                assert!(!cleared.items.contains_key(item));
                assert!(!cleared.history_profiles.contains_key(item));
                (item.clone(), profile.directory().to_owned())
            }).collect();
        purges.sort();
        purges
    };
    let expected = run(&off, local);
    assert_eq!(expected.len(), 6);
    assert_eq!(run(&on, ws), expected);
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

#[test]
fn snapshot_archive_matches_fresh_derivation_after_each_edit_and_clock_jump() {
    use ararat_core::model::{ArchiveAfter, Profile};
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("snapshot-archive");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let base = 1_796_000_000_000;
    let reading = |minute| Reading {
        boot: "fixture".into(),
        monotonic_millis: minute * 60_000u64,
    };
    let sample = |relay_millis| {
        db.sync_record_sample(Sample {
            reading: reading(0),
            relay_millis,
        })
        .unwrap()
    };
    sample(base);
    db.write_confirmed(ws.create_space("w", "Today", "space").unwrap())
        .unwrap();
    db.write_confirmed(ws.show_space("other", "space").unwrap())
        .unwrap();
    let mut tabs = Vec::new();
    for i in 0..6 {
        db.write_confirmed(
            ws.create_tab("w", &format!("https://example.test/{i}"))
                .unwrap(),
        )
        .unwrap();
        tabs.push(ws.selected("w").unwrap().to_owned());
    }
    db.write_confirmed(ws.select_item("other", &tabs[0]).unwrap())
        .unwrap();
    let connection = Connection::open(&path).unwrap();
    let _ = db.snapshot_archive_view(ws.clone()).unwrap();
    connection
        .execute(
            "UPDATE records SET body='0' WHERE kind='last_selected' AND id=?1",
            [&tabs[1]],
        )
        .unwrap();
    assert!(
        db.sync_archive_view(ws.clone())
            .unwrap()
            .is_archived(&tabs[1])
    );
    assert!(
        db.snapshot_archive_view(ws.clone())
            .unwrap()
            .is_archived(&tabs[1])
    );
    connection
        .execute(
            "UPDATE records SET body=?1 WHERE kind='last_selected' AND id=?2",
            [&base.to_string(), &tabs[1]],
        )
        .unwrap();
    let mut seed = 12345u64;
    for step in 0..120 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let id = &tabs[(seed >> 32) as usize % tabs.len()];
        let window = if seed & 1 == 0 { "w" } else { "other" };
        match step {
            0..=3 => *pins(&path).reading.lock().unwrap() = Some(reading([720, 721, 719, 0][step])),
            4 => {
                let log = seal(&LogState::default(), &epoch, &B, vec![note("received")], base);
                ws = db
                    .receive_sync(epoch.clone(), log.header.name, log.raw, base)
                    .unwrap();
            }
            5 => db.write_confirmed(ws.archive_item(id).unwrap()).unwrap(),
            6 => {
                let archived = ws.archive()[0].id.clone();
                db.write_confirmed(ws.restore_item(window, &archived).unwrap())
                    .unwrap();
            }
            _ => match (seed >> 16) % 8 {
                0 => *pins(&path).reading.lock().unwrap() = Some(reading(seed % 1600)),
                1 => {
                    *pins(&path).reading.lock().unwrap() = Some(Reading {
                        boot: "new".into(),
                        monotonic_millis: 0,
                    })
                }
                2 => sample(base + seed % 100_000_000),
                3 => db
                    .write_confirmed(ws.set_archive_after(
                        Profile::Default,
                        if seed & 1 == 0 {
                            ArchiveAfter::Hours12
                        } else {
                            ArchiveAfter::Hours24
                        },
                    ))
                    .unwrap(),
                _ if ws.is_archived(id) => db
                    .write_confirmed(ws.restore_item(window, id).unwrap())
                    .unwrap(),
                4 => db.write_confirmed(ws.archive_item(id).unwrap()).unwrap(),
                _ => db
                    .write_confirmed(ws.select_item(window, id).unwrap())
                    .unwrap(),
            },
        }
        assert_snapshot_archive(&db, &ws);
    }
}

#[test]
fn snapshot_archive_protects_selection_and_offline_navigation_in_the_same_minute() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("snapshot-navigation");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let mut reading = Reading {
        boot: "fixture".into(),
        monotonic_millis: 0,
    };
    db.sync_record_sample(Sample {
        reading: reading.clone(),
        relay_millis: 1_796_000_000_000,
    })
    .unwrap();
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://idle.test").unwrap());
    let tab = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://visible.test").unwrap());
    db.write_confirmed(ops).unwrap();
    reading.monotonic_millis = 721 * 60_000;
    *pins(&path).reading.lock().unwrap() = Some(reading);
    let archived = |ws| db.snapshot_archive_view(ws).unwrap().is_archived(&tab);
    assert!(archived(ws.clone()));
    let mut selected = ws.clone();
    selected.select_item("w", &tab).unwrap();
    assert!(!archived(selected));
    assert!(archived(ws.clone()));
    for url in ["https://redirect.test", "https://idle.test"] {
        db.write_confirmed(ws.set_tab_url(&tab, url).unwrap()).unwrap();
    }
    assert!(!archived(ws));
}
