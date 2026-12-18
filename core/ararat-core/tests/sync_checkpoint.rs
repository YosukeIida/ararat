mod sync_support;
mod sync_world;
use ararat_core::sync::{
    catchup::CatchUp,
    crypto::{digest, epoch_key},
    snapshot::{self, Purpose},
    transport::{Client, base64url},
};
use sync_world::*;
use zeroize::Zeroizing;
#[test]
fn recovery_replays_multiple_checkpoint_cuts() {
    let (mut w, _) = World::with_shared_tab();
    let epoch = w.relay.epoch.clone();
    let mut key = String::new();
    for i in 0..3 {
        let state = w.macs[0].store().sync_state().unwrap();
        let periodic = snapshot::seal(&epoch, &state, Purpose::Periodic, [36 + i; 16], &A).unwrap();
        if i == 0 {
            let chunk = w.relay.snapshot.chunks[0].clone();
            let v = ararat_core::sync::wire::decode(&chunk, 4096).unwrap();
            let name = ararat_core::sync::wire::Header::parse(&v.as_array().unwrap()[0])
                .unwrap()
                .name;
            w.relay.history.insert(base64url(&name), chunk);
        }
        let old = std::mem::replace(&mut w.relay.snapshot, periodic);
        key = base64url(&digest(&old.manifest));
        w.relay.history.insert(key.clone(), old.manifest);
        w.receive(0).unwrap();
        w.macs[0].open_tab("https://post.test");
        assert!(w.upload(0, Delivery::Acknowledged).unwrap());
        w.receive(0).unwrap();
    }
    let client = Client::new(&w.relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, epoch.epoch(), "relay"),
        relay_millis: w.clock,
        recovery_approval: None,
    };
    let replay = catch
        .verified_prefix(&client, &w.relay.heads(), false)
        .unwrap();
    assert_eq!(
        replay.state.winners(),
        w.macs[0].store().sync_state().unwrap().winners()
    );
    let raw = w.relay.history.get_mut(&key).unwrap();
    *raw.last_mut().unwrap() ^= 1;
    let client = Client::new(&w.relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    assert!(
        catch
            .verified_prefix(&client, &w.relay.heads(), false)
            .is_err()
    );
}

#[test]
fn pinned_reader_ignores_unneeded_bodies_but_rejects_a_fork_rollback_and_missing_suffix() {
    let (mut w, _) = World::with_shared_tab();
    let first = w.relay.logs.len() - 1;
    let original = w.relay.logs[first].raw.clone();
    w.relay.logs[first].raw.clear();
    w.receive(1).unwrap();
    let digest = w.relay.logs[first].chain;
    w.relay.logs[first].chain = [9; 32];
    assert!(w.receive(1).is_err());
    w.relay.logs[first].chain = digest;
    let head = w.relay.logs.pop().unwrap();
    assert!(w.receive(1).is_err());
    w.relay.logs.push(head);
    w.relay.logs[first].raw = original;
    w.macs[0].open_tab("https://suffix.test");
    assert!(w.upload(0, Delivery::Acknowledged).unwrap());
    w.relay.logs.last_mut().unwrap().raw.clear();
    assert!(w.receive(1).is_err());
}

#[test]
fn failed_checkpoint_upgrade_preserves_version_seven_and_pending_edits_for_retry() {
    let mut world = World::with_shared_spaces(&[]);
    let mac = &mut world.macs[0];
    let tabs = ["https://first.test", "https://second.test"].map(|url| mac.open_tab(url));
    mac.store = None;
    let path = mac.path.clone();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP TRIGGER sync_clear_removal;
         DROP TABLE sync_removed;
         DROP TABLE sync_download;
         DROP TABLE sync_retired_checkpoint;
         DROP TABLE sync_checkpoint_release;
         DROP TABLE sync_checkpoint_retry;
         DROP TABLE sync_checkpoint_upload;
         DROP TABLE sync_checkpoint_progress;
         PRAGMA user_version = 7;
         CREATE INDEX sync_checkpoint_upload ON sync_outbox(status);",
    )
    .unwrap();
    drop(db);

    let before = std::fs::read(&path).unwrap();
    let error = ararat_core::storage::Store::open(&path).err().unwrap();
    assert!(matches!(error, ararat_core::storage::OpenError::Store(ref e) if e.0.contains("sync_checkpoint_upload")), "{error:?}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let db = rusqlite::Connection::open(&path).unwrap();
    let version = || {
        db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(version(), 7);
    let queued: i64 = db
        .query_row(
            "SELECT count(*) FROM sync_outbox WHERE status = 'queued'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(queued > 0);
    db.execute_batch("DROP INDEX sync_checkpoint_upload")
        .unwrap();
    world.reopen(0);
    assert_eq!(version(), 10);
    assert!(sync_support::pins(&path).slot.lock().unwrap().is_none());
    assert_eq!(
        db.query_row("SELECT count(*) FROM sync_outbox", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    let mac = &world.macs[0];
    {
        for tab in &tabs {
            assert!(mac.workspace.items.contains_key(tab));
        }
    }
}

#[test]
fn newer_database_version_is_refused_without_changing_a_byte() {
    use ararat_core::storage::Store;
    use std::fs;

    let mut world = World::with_shared_spaces(&["trip"]);
    let mac = &mut world.macs[0];
    mac.store = None;
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    let version = ararat_core::storage::SCHEMA_VERSION;
    db.pragma_update(None, "user_version", version + 1).unwrap();
    let check = |suffixes: &[&str]| {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace.sqlite");
        fs::copy(&mac.path, &path).unwrap();
        for suffix in suffixes {
            fs::copy(format!("{}{suffix}", mac.path.display()), dir.path().join(format!("workspace.sqlite{suffix}"))).unwrap();
        }
        let snapshot = || fs::read_dir(dir.path()).unwrap().map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), fs::read(entry.path()).unwrap())
        }).collect::<std::collections::BTreeMap<_, _>>();
        let before = snapshot();
        let error = Store::open(&path).err().unwrap();
        assert!(snapshot() == before, "workspace files changed ({suffixes:?})");
        assert_eq!(error, ararat_core::storage::OpenError::NewerData);
    };
    check(&["-wal"]);
    check(&["-wal", "-shm"]);
    drop(db);
    check(&[]);
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    db.execute_batch("PRAGMA journal_mode = DELETE").unwrap();
    drop(db);
    check(&[]);
}

fn records(db: &rusqlite::Connection) -> Vec<(String, String, String)> {
    db.prepare("SELECT kind, id, body FROM records ORDER BY kind, id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn version_ten_keeps_local_edits_and_rolls_back_a_failed_reset() {
    for removed in [false, true] {
        let (mut world, tab) = World::with_shared_tab();
        let mac = &mut world.macs[0];
        mac.edit(|w| w.archive_item(&tab).unwrap());
        mac.open_tab("https://waiting.test");
        mac.open_tab("https://held.test");
        mac.store = None;
        let db = rusqlite::Connection::open(&mac.path).unwrap();
        db.execute_batch("PRAGMA user_version=8;
            INSERT OR IGNORE INTO uncaptured_edits VALUES (1);
            UPDATE sync_outbox SET status='oversized' WHERE ordinal=(SELECT max(ordinal) FROM sync_outbox);
            CREATE TRIGGER fail_reset BEFORE DELETE ON sync_anchor BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        if removed {
            db.execute_batch(
                "INSERT INTO sync_fence VALUES (1,'removed'); INSERT INTO sync_removed VALUES (1);",
            )
            .unwrap();
        }
        let before = records(&db);
        let count = |table: &str| {
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        let version = || {
            db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let queued = count("sync_outbox");
        assert!(queued > 1);
        let pins = sync_support::pins(&mac.path);
        assert!(ararat_core::storage::Store::open_pinned(&mac.path, None, pins.clone()).is_err());
        assert_eq!(version(), 8);
        assert!(pins.slot.lock().unwrap().is_some());
        assert_eq!(count("sync_outbox"), queued);
        assert_eq!(count("uncaptured_edits"), 1);
        assert_eq!(count("sync_configuration"), 1);
        assert_eq!(records(&db), before);
        db.execute_batch("DROP TRIGGER fail_reset").unwrap();
        world.reopen(0);
        assert!(!world.macs[0].store().sync_enabled());
        assert_eq!(version(), 10);
        assert_eq!(count("uncaptured_edits"), 0);
        assert_eq!(records(&db), before);
        assert!(pins.slot.lock().unwrap().is_none());
        for table in db
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name GLOB 'sync_*'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
        {
            assert_eq!(count(&table.unwrap()), 0);
        }
        *pins.slot.lock().unwrap() = Some(vec![1]);
        world.reopen(0);
        assert_eq!(pins.slot.lock().unwrap().as_deref(), Some([1u8].as_slice()));
    }
}

#[test]
fn version_ten_without_sync_preserves_the_workspace() {
    let path = sync_support::temporary("plain-nine");
    let (db, mut ws) = sync_support::reopen(&path);
    db.write_confirmed(ws.create_space("w", "Plain", "plain").unwrap())
        .unwrap();
    db.write_confirmed(ws.create_tab("w", "https://plain.test").unwrap())
        .unwrap();
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version=8").unwrap();
    let before = records(&conn);
    let (db, _) = sync_support::reopen(&path);
    assert!(!db.sync_enabled());
    assert_eq!(before, records(&conn));
}

#[test]
fn version_ten_retries_legacy_cleanup_after_reset_commit() {
    let path = sync_support::temporary("interrupted-reset");
    drop(sync_support::reopen(&path));
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version=8").unwrap();
    conn.execute("INSERT INTO sync_initial_publish VALUES (1, ?1)", [br#"{"backup":"pending.sqlite"}"#.as_slice()]).unwrap();
    let pins = sync_support::pins(&path);
    *pins.slot.lock().unwrap() = Some(vec![8]);
    drop(ararat_core::storage::Store::open(&path).unwrap());
    assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 10);
    assert!(pins.slot.lock().unwrap().is_some());
    pins.interrupt_cleanup.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(sync_support::reopen(&path));
    assert_eq!(conn.query_row("SELECT backup FROM legacy_sync_cleanup", [], |r| r.get::<_, String>(0)).unwrap(), "pending.sqlite");
    *pins.slot.lock().unwrap() = Some(vec![8]);
    drop(sync_support::reopen(&path));
    assert!(pins.slot.lock().unwrap().is_none());
    *pins.slot.lock().unwrap() = Some(vec![9]);
    drop(sync_support::reopen(&path));
    assert_eq!(*pins.slot.lock().unwrap(), Some(vec![9]));
}

#[test]
fn version_ten_adds_resume_without_resetting_a_version_nine_writer() {
    let (mut world, _) = World::with_shared_tab();
    let mac=&mut world.macs[0];
    let pins=mac.store().independent_pins().unwrap();
    mac.store=None;
    let sql=rusqlite::Connection::open(&mac.path).unwrap();
    sql.execute_batch("DROP TABLE sync_resume; PRAGMA user_version=9;").unwrap();
    let before=records(&sql);
    world.reopen(0);
    assert_eq!(world.macs[0].store().independent_pins().unwrap(),pins);
    assert!(world.macs[0].store().sync_enabled());
    assert_eq!(records(&sql),before);
    assert_eq!(sql.query_row("SELECT count(*) FROM sync_resume", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    assert_eq!(sql.pragma_query_value(None,"user_version",|r|r.get::<_,i64>(0)).unwrap(),10);
}
