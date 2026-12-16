mod sync_support;

use ararat_core::{
    storage::Store,
    sync::{
        WriterState,
        clock::{Reading, Sample},
        merge::State,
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
        &State::default(),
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
