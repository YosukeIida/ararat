mod sync_support;
use sync_support::*;

#[test]
fn failed_checkpoint_upgrade_preserves_version_seven_and_pending_edits_for_retry() {
    let path = temporary("failed-upgrade");
    let (db, mut ws) = reopen(&path);
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://first.test").unwrap());
    let first = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://second.test").unwrap());
    let second = ws.selected("w").unwrap().to_owned();
    db.write_confirmed(ops).unwrap();
    drop(db);
    let pins = sync_support::pins(&path);
    *pins.legacy.lock().unwrap() = Some(vec![7]);
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute_batch(
        "DROP TRIGGER sync_clear_removal;
         DROP TABLE sync_removed;
         DROP TABLE sync_download;
         DROP TABLE sync_retired_checkpoint;
         DROP TABLE sync_checkpoint_release;
         DROP TABLE sync_checkpoint_retry;
         DROP TABLE sync_checkpoint_upload;
         DROP TABLE sync_checkpoint_progress;
         INSERT INTO sync_outbox(intent, status) VALUES (x'01', 'queued');
         PRAGMA user_version = 7;
         CREATE INDEX sync_checkpoint_upload ON sync_outbox(status);",
    )
    .unwrap();
    drop(sql);

    let before = std::fs::read(&path).unwrap();
    let error = ararat_core::storage::Store::open(&path).err().unwrap();
    assert!(matches!(error, ararat_core::storage::OpenError::Store(ref e) if e.0.contains("sync_checkpoint_upload")), "{error:?}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let sql = rusqlite::Connection::open(&path).unwrap();
    let version = || {
        sql.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(version(), 7);
    let queued: i64 = sql
        .query_row(
            "SELECT count(*) FROM sync_outbox WHERE status = 'queued'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(queued > 0);
    sql.execute_batch("DROP INDEX sync_checkpoint_upload")
        .unwrap();
    let (store, workspace) = reopen(&path);
    assert_eq!(version(), 12);
    assert!(pins.legacy.lock().unwrap().is_none());
    assert_eq!(
        sql.query_row("SELECT count(*) FROM sync_outbox", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    for tab in [&first, &second] {
        assert!(workspace.items.contains_key(tab));
    }
    drop(store);
}

#[test]
fn newer_database_version_is_refused_without_changing_a_byte() {
    use ararat_core::storage::Store;
    use std::fs;

    let path = temporary("newer");
    let (db, mut ws) = reopen(&path);
    db.write_confirmed(ws.create_space("w", "Trip", "trip").unwrap()).unwrap();
    drop(db);
    let db = rusqlite::Connection::open(&path).unwrap();
    let version = ararat_core::storage::SCHEMA_VERSION;
    db.pragma_update(None, "user_version", version + 1).unwrap();
    let check = |suffixes: &[&str]| {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("workspace.sqlite");
        fs::copy(&path, &copy).unwrap();
        for suffix in suffixes {
            fs::copy(format!("{}{suffix}", path.display()), dir.path().join(format!("workspace.sqlite{suffix}"))).unwrap();
        }
        let snapshot = || fs::read_dir(dir.path()).unwrap().map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), fs::read(entry.path()).unwrap())
        }).collect::<std::collections::BTreeMap<_, _>>();
        let before = snapshot();
        let error = Store::open(&copy).err().unwrap();
        assert!(snapshot() == before, "workspace files changed ({suffixes:?})");
        assert_eq!(error, ararat_core::storage::OpenError::NewerData);
    };
    check(&["-wal"]);
    check(&["-wal", "-shm"]);
    drop(db);
    check(&[]);
    let db = rusqlite::Connection::open(&path).unwrap();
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
fn version_twelve_keeps_local_edits_and_rolls_back_a_failed_reset() {
    for removed in [false, true] {
        let path = temporary("reset");
        let (db, mut ws) = reopen(&path);
        let mut ops = ws.create_space("w", "Home", "home").unwrap();
        ops.extend(ws.create_tab("w", "https://shared.test").unwrap());
        let tab = ws.selected("w").unwrap().to_owned();
        ops.extend(ws.archive_item(&tab).unwrap());
        ops.extend(ws.create_tab("w", "https://waiting.test").unwrap());
        ops.extend(ws.create_tab("w", "https://held.test").unwrap());
        db.write_confirmed(ops).unwrap();
        drop(db);
        let sql = rusqlite::Connection::open(&path).unwrap();
        sql.execute_batch("PRAGMA user_version=8;
            INSERT OR IGNORE INTO uncaptured_edits VALUES (1);
            INSERT INTO sync_outbox(intent,status) VALUES(x'01','queued');
            INSERT INTO sync_outbox(intent,status) VALUES(x'02','queued');
            UPDATE sync_outbox SET status='oversized' WHERE ordinal=(SELECT max(ordinal) FROM sync_outbox);
            INSERT INTO sync_configuration(only_row,scope,clock) VALUES(1,'{}','{}');
            INSERT INTO sync_anchor(only_row,pins) VALUES(1,x'01');
            CREATE TRIGGER fail_reset BEFORE DELETE ON sync_anchor BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        if removed {
            sql.execute_batch(
                "INSERT INTO sync_fence VALUES (1,'removed'); INSERT INTO sync_removed VALUES (1);",
            )
            .unwrap();
        }
        let before = records(&sql);
        let count = |table: &str| {
            sql.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        };
        let version = || {
            sql.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let queued = count("sync_outbox");
        assert!(queued > 1);
        let pins = sync_support::pins(&path);
        *pins.legacy.lock().unwrap() = Some(vec![8]);
        assert!(ararat_core::storage::Store::open_pinned(&path, None, pins.clone()).is_err());
        assert_eq!(version(), 8);
        assert_eq!(count("legacy_sync_notice"), 0);
        assert!(pins.legacy.lock().unwrap().is_some());
        assert_eq!(count("sync_outbox"), queued);
        assert_eq!(count("uncaptured_edits"), 1);
        assert_eq!(count("sync_configuration"), 1);
        assert_eq!(records(&sql), before);
        sql.execute_batch("DROP TRIGGER fail_reset").unwrap();
        let (store, _) = reopen(&path);
        assert!(!store.replica_active());
        assert_eq!(version(), 12);
        assert_eq!(count("uncaptured_edits"), 0);
        assert_eq!(records(&sql), before);
        assert!(pins.legacy.lock().unwrap().is_none());
        for table in sql
            .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name GLOB 'sync_*'")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
        {
            assert_eq!(count(&table.unwrap()), 0);
        }
        drop(store);
        *pins.slot.lock().unwrap() = Some(vec![1]);
        let (store, _) = reopen(&path);
        assert_eq!(pins.slot.lock().unwrap().as_deref(), Some([1u8].as_slice()));
        drop(store);
    }
}

#[test]
fn version_twelve_preserves_pairing_only_workspace_without_a_notice() {
    let path = sync_support::temporary("plain-nine");
    let (db, mut ws) = sync_support::reopen(&path);
    db.write_confirmed(ws.create_space("w", "Plain", "plain").unwrap())
        .unwrap();
    db.write_confirmed(ws.create_tab("w", "https://plain.test").unwrap())
        .unwrap();
    assert!(!db.sync_update_notice().unwrap());
    drop(db);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version=9;
        INSERT INTO sync_pair_anchor VALUES (X'01', X'02', X'03');").unwrap();
    let before = records(&conn);
    let (db, _) = sync_support::reopen(&path);
    assert!(!db.replica_active());
    assert!(!db.sync_update_notice().unwrap());
    assert_eq!(before, records(&conn));
}

#[test]
fn version_twelve_retries_legacy_cleanup_after_reset_commit() {
    let path = sync_support::temporary("interrupted-reset");
    drop(sync_support::reopen(&path));
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version=8").unwrap();
    conn.execute("INSERT INTO sync_initial_publish VALUES (1, ?1)", [br#"{"backup":"pending.sqlite"}"#.as_slice()]).unwrap();
    let pins = sync_support::pins(&path);
    *pins.legacy.lock().unwrap() = Some(vec![8]);
    assert!(ararat_core::storage::Store::open(&path).unwrap().0.sync_update_notice().unwrap());
    assert_eq!(conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).unwrap(), 12);
    assert!(pins.legacy.lock().unwrap().is_some());
    conn.execute_batch("PRAGMA user_version=11").unwrap();
    pins.interrupt_cleanup.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(sync_support::reopen(&path).0.sync_update_notice().unwrap());
    assert_eq!(conn.query_row("SELECT backup FROM legacy_sync_cleanup", [], |r| r.get::<_, String>(0)).unwrap(), "pending.sqlite");
    *pins.legacy.lock().unwrap() = Some(vec![8]);
    *pins.slot.lock().unwrap() = Some(vec![12]);
    drop(sync_support::reopen(&path));
    assert!(pins.legacy.lock().unwrap().is_none());
    drop(sync_support::reopen(&path));
    assert_eq!(*pins.slot.lock().unwrap(), Some(vec![12]));
}

#[test]
fn version_twelve_resets_old_log_and_accepts_the_first_new_receipt() {
    use ararat_core::{
        model::{Op, ProfileName, Record},
        sync::replica::Progress,
    };
    for version in 2..=11 {
        let path = temporary("old-log");
        let (setup, mut workspace) = reopen(&path);
        let ops = vec![
            Op::Put(Record::ProfileName {
                directory: "Default".into(),
                value: ProfileName {
                    name: "Personal".into(),
                    user_renamed: true,
                },
            }),
            Op::Put(Record::ProfileBinding {
                directory: "Default".into(),
                profile_id: PROFILE,
            }),
        ];
        setup.write_confirmed(ops.clone()).unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        drop((setup, workspace));
        let pins = sync_support::pins(&path);
        *pins.legacy.lock().unwrap() = Some(vec![8]);
        assert!(pins.legacy.lock().unwrap().is_some());
        let sql = rusqlite::Connection::open(&path).unwrap();
        sql.execute_batch(
            "INSERT INTO sync_configuration(only_row,scope,clock) VALUES (1,'{}','{}');
             INSERT INTO sync_reset VALUES (1, X'01');
             DROP TABLE sync_log;
             CREATE TABLE sync_log (coordinate BLOB PRIMARY KEY, digest BLOB NOT NULL,
                 payload BLOB NOT NULL, raw BLOB NOT NULL) WITHOUT ROWID;
             DROP TABLE sync_frontier;
             CREATE TABLE sync_checkpoint (only_row INTEGER PRIMARY KEY, checkpoint BLOB NOT NULL);",
        )
        .unwrap();
        if version == 9 {
            sql.execute_batch("DROP TABLE sync_resume").unwrap();
        }
        sql.pragma_update(None, "user_version", version).unwrap();
        let before = records(&sql);
        let (db, _) = reopen(&path);
        assert_eq!(sql.query_row("SELECT count(*) FROM sync_configuration", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert_eq!(records(&sql), before);
        assert!(pins.legacy.lock().unwrap().is_none());
        assert!(!db.replica_active());
        assert_eq!(sql.query_row("SELECT count(*) FROM sync_reset", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
        assert!(pins.slot.lock().unwrap().is_none());
        assert!(db.sync_update_notice().unwrap());
        assert_eq!(
            sql.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
                .unwrap(),
            12
        );
        drop(db);
        drop(sql);
        let connection = rusqlite::Connection::open(&path).unwrap();
        sync_support::local_state::install_members(&connection, pins.as_ref(), A, 0, &[A, B]);
        drop(connection);
        let (store, mut workspace) = reopen(&path);
        let relay = sync_support::local_state::LocalState::default();
        relay.restarts.set(1);
        let client = sync_support::local_state::archive_client(&relay, A);
        let mut ops = vec![Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName {
                name: "Synced".into(),
                user_renamed: true,
            },
        })];
        for op in &ops {
            workspace.apply(op);
        }
        ops.extend(
            workspace
                .create_space("owner", "One", "one")
                .unwrap(),
        );
        store.write_confirmed(ops).unwrap();
        let connection = rusqlite::Connection::open(&path).unwrap();
        let mut replica =
            ararat_core::sync::replica::Replica::open(&connection, pins.as_ref()).unwrap();
        assert_eq!(replica.pending(), 1);
        let progress = replica
            .sync(
                &client,
                &CONTENT,
                &CONTENT,
                sync_support::local_state::NOW,
                128,
                &workspace,
            )
            .unwrap();
        assert_eq!(progress, Progress::Current);
        assert_eq!(replica.pending(), 0);
        let view = store.replica_local().unwrap();
        assert_eq!(view.profile_names["Default"].name, "Synced");
        assert_eq!(view.spaces[0].id, "one");
    }
}

#[test]
fn reopening_version_twelve_removes_the_old_notice_trigger() {
    let path = sync_support::temporary("old-notice-trigger");
    drop(sync_support::reopen(&path));
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute_batch("INSERT INTO legacy_sync_notice VALUES (1);
        CREATE TRIGGER IF NOT EXISTS dismiss_legacy_sync_notice AFTER INSERT ON sync_configuration
        BEGIN DELETE FROM legacy_sync_notice; END;").unwrap();
    assert!(sync_support::reopen(&path).0.sync_update_notice().unwrap());
    assert!(!sql.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='dismiss_legacy_sync_notice')",
        [], |r| r.get::<_, bool>(0)).unwrap());
}

#[test]
fn a_database_written_by_0_0_9_keeps_every_local_record() {
    let path = sync_support::temporary("written-by-0-0-9");
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute_batch(include_str!("fixtures/workspace-0.0.9.sql")).unwrap();
    let count = |table: &str| sql.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get::<_, i64>(0)).unwrap();
    let before = records(&sql);
    assert_eq!((before.len(), count("sync_outbox"), count("sync_configuration")), (94, 4, 1));
    let (db, ws) = sync_support::reopen(&path);
    assert_eq!(records(&sql), before);
    assert_eq!((count("sync_outbox"), count("sync_configuration")), (0, 0));
    assert!(db.sync_update_notice().unwrap());
    assert_eq!(ws.items.values().filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. })).count(), 28);
    assert_eq!(ws.download_device.directory, "/tmp/dl");
    drop((db, ws));
    let (db, ws) = sync_support::reopen(&path);
    assert_eq!(records(&sql), before);
    assert_eq!(ws.spaces.len(), 3);
    assert!(!ws.settings.tooltips_shown && !ws.settings.new_tab_row_shown);
    assert!(ws.items.keys().any(|id| ws.is_archived(id)));
    assert!(db.sync_update_notice().unwrap());
    db.dismiss_sync_update_notice().unwrap();
    drop(db);
    assert!(!sync_support::reopen(&path).0.sync_update_notice().unwrap());
}

#[test]
fn updating_ends_an_unfinished_clear_and_keeps_its_tabs_in_archive() {
    use ararat_core::model::Profile;
    let path = sync_support::temporary("unfinished-clear");
    let (db, mut ws) = sync_support::reopen(&path);
    db.write_confirmed(ws.create_space("w", "Home", "home").unwrap()).unwrap();
    db.write_confirmed(ws.create_tab("w", "https://wait.test").unwrap()).unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    db.write_confirmed(ws.archive_item(&id).unwrap()).unwrap();
    drop(db);
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute("INSERT INTO sync_clear (item) VALUES (?1)", [&id]).unwrap();
    sql.execute_batch("INSERT INTO sync_clear_cursor VALUES (1,0,0);
        INSERT INTO sync_previous_local VALUES (x'01', x'0203', x'0405'); PRAGMA user_version=9;").unwrap();
    let (db, ws) = sync_support::reopen(&path);
    let n = |t: &str| sql.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap();
    assert_eq!((n("sync_clear"), n("sync_clear_cursor"), n("sync_previous_local")), (0, 0, 1));
    assert!(ws.is_archived(&id));
    assert_eq!(db.replica_clear_preview(ws, Some(&Profile::Default)), [id.clone()]);
    assert!(!db.confirm_clear(vec![id.clone()]).unwrap().unwrap().items.contains_key(&id));
}
