mod fixtures;

#[path = "fixtures/temp_db.rs"]
mod temp_db;
use temp_db::fresh_db;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use ararat_core::import::arc_sidebar;
use ararat_core::model::{Kind, LittleWindowFrame, LittleWindowHotKey, Op, Profile, ProfileId, Record, Workspace};
use ararat_core::storage::{OpenError, Store, StoreError};
use rusqlite::Connection;

const FIXTURE: &str = include_str!("fixtures/arc-sidebar-synthetic.json");

#[test]
fn same_named_databases_survive_reopen_and_leave_no_directory_after_thread_exit() {
    let first = fresh_db("same");
    let db = Connection::open(&first).unwrap();
    db.execute_batch("CREATE TABLE here(x)").unwrap();
    for fail in [false, true] {
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let path = fresh_db("same");
            send.send(path.clone()).unwrap();
            let db = Connection::open(&path).unwrap();
            db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE here(x)").unwrap();
            drop(db);
            let reopened = Connection::open(&path).unwrap();
            reopened.execute("INSERT INTO here VALUES (1)", []).unwrap();
            send.send(path).unwrap();
            assert!(!fail, "intentional failure");
        });
        let second = receive.recv().unwrap();
        assert_ne!(first.parent(), second.parent());
        assert_eq!(receive.recv().unwrap(), second);
        assert_eq!(worker.join().is_err(), fail);
        assert!(!second.parent().unwrap().exists());
        assert!(first.exists());
    }
    db.execute("INSERT INTO here VALUES (2)", []).unwrap();
}

#[test]
fn initial_global_shortcut_is_independent_and_preview_can_opt_in() {
    let stable = fresh_db("stable-shortcut");
    let preview = fresh_db("preview-shortcut");
    let shortcut = Some(LittleWindowHotKey::default_shortcut());
    let (_, stable_workspace) = Store::open_browser(&stable, true).unwrap();
    assert_eq!(stable_workspace.little_window_device.hot_key, shortcut);

    let (store, workspace) = Store::open_browser(&preview, false).unwrap();
    assert!(workspace.little_window_device.hot_key.is_none());
    drop(store);

    let (store, mut workspace) = Store::open_browser(&preview, false).unwrap();
    assert!(workspace.little_window_device.hot_key.is_none());
    store.write(workspace.set_little_window_hot_key(shortcut.clone()));
    store.flush().unwrap();
    drop(store);

    let (_, workspace) = Store::open_browser(&preview, false).unwrap();
    assert_eq!(workspace.little_window_device.hot_key, shortcut);
}

fn imported() -> Workspace {
    arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0
}

fn item_count(path: &PathBuf) -> i64 {
    let conn = Connection::open(path).unwrap();
    conn.query_row("SELECT count(*) FROM records WHERE kind = 'item'", [], |r| r.get(0)).unwrap()
}

fn wait_until(message: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out after 10 seconds: {message}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// Why not replay local selection: it is deliberately absent from the sync journal.
fn assert_journal_matches_records(path: &PathBuf) {
    let conn = Connection::open(path).unwrap();
    let mut records = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT kind, id, body FROM records WHERE kind NOT IN ('window', 'last_selected')").unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(r) = rows.next().unwrap() {
        records.insert((r.get::<_, String>(0).unwrap(), r.get::<_, String>(1).unwrap()), r.get::<_, String>(2).unwrap());
    }
    let mut replayed = BTreeMap::new();
    let mut stmt = conn.prepare("SELECT kind, id, body FROM journal ORDER BY seq").unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(r) = rows.next().unwrap() {
        let key = (r.get::<_, String>(0).unwrap(), r.get::<_, String>(1).unwrap());
        match r.get::<_, Option<String>>(2).unwrap() {
            Some(body) => replayed.insert(key, body),
            None => replayed.remove(&key),
        };
    }
    assert_eq!(records, replayed);
}

#[test]
fn reopening_restores_the_imported_workspace() {
    let path = fresh_db("round-trip");
    let ws = imported();
    {
        let (store, empty) = Store::open(&path).unwrap();
        assert_eq!(empty.profile_directories(), ["Default"]);
        assert!(empty.spaces.is_empty() && empty.items.is_empty());
        store.write(ws.to_ops());
        store.flush().unwrap();
    }
    let (_store, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened, ws);
    assert_journal_matches_records(&path);
}

#[test]
fn moves_and_deletes_reach_disk_as_in_memory() {
    let path = fresh_db("moves");
    let mut ws = imported();
    let (store, _) = Store::open(&path).unwrap();
    store.write(ws.to_ops());

    let mut spec = ws.items["tab-spec"].clone();
    spec.membership.parent = Some("today-work".into());
    let edits = vec![Op::Put(Record::Item(spec)), Op::Delete(Kind::Item, "tab-a".into())];
    for op in &edits {
        ws.apply(op);
    }
    store.write(edits);
    store.flush().unwrap();
    drop(store);

    let (_store, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened, ws);
    assert!(!reopened.items.contains_key("tab-a"));
    assert_journal_matches_records(&path);
}

#[test]
fn writes_commit_in_the_background_without_a_flush() {
    let path = fresh_db("window");
    let (store, _) = Store::open(&path).unwrap();
    store.write(imported().to_ops());
    assert_eq!(item_count(&path), 0);
    wait_until("background commit did not write any items", || item_count(&path) > 0);
}

#[test]
fn steady_writes_do_not_postpone_the_commit_forever() {
    let path = fresh_db("steady");
    let (store, _) = Store::open(&path).unwrap();
    let ops = imported().to_ops();
    wait_until("background commit did not write any records during steady writes", || {
        store.write(ops.clone());
        item_count(&path) > 0
    });
}

#[test]
fn a_failed_commit_is_retried_without_a_flush() {
    let path = fresh_db("retry");
    let (store, _) = Store::open(&path).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    store.write(imported().to_ops());
    wait_until("blocked background commit did not report an error", || store.last_error().is_some());
    assert_eq!(item_count(&path), 0);

    blocker.execute_batch("ROLLBACK").unwrap();
    wait_until("background retry did not write records and clear the error", || {
        item_count(&path) > 0 && store.last_error().is_none()
    });
}

#[test]
fn a_failed_commit_keeps_the_batch_and_reports_it() {
    let path = fresh_db("busy");
    let (store, _) = Store::open(&path).unwrap();
    let blocker = Connection::open(&path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();

    store.write(imported().to_ops());
    assert!(store.flush().is_err());
    assert!(store.last_error().is_some());

    blocker.execute_batch("ROLLBACK").unwrap();
    store.flush().unwrap();
    assert_eq!(store.last_error(), None);
    drop(store);
    assert_eq!(Store::open(&path).unwrap().1, imported());
}

#[test]
fn rows_of_unknown_kinds_survive() {
    let path = fresh_db("unknown");
    drop(Store::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .execute("INSERT INTO records (kind, id, body) VALUES ('from-the-future', 'x', '{}')", [])
        .unwrap();
    let (store, ws) = Store::open(&path).unwrap();
    assert_eq!(ws.profile_directories(), ["Default"]);
    assert_eq!(ws.to_ops().len(), 1);
    store.write(imported().to_ops());
    store.flush().unwrap();
    let conn = Connection::open(&path).unwrap();
    let kept: i64 = conn
        .query_row("SELECT count(*) FROM records WHERE kind = 'from-the-future'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 1);
}

#[test]
fn version_two_registers_existing_profiles_once_and_preserves_display_names() {
    let path = fresh_db("profile-registry-upgrade");
    let (db, _) = Store::open(&path).unwrap();
    let mut ws = imported();
    ws.rename_profile("Profile 1".into(), "Work").unwrap();
    db.write_confirmed(ws.to_ops()).unwrap();
    drop(db);
    let conn = Connection::open(&path).unwrap();
    conn.execute_batch("DELETE FROM records WHERE kind='profile_name' AND id='Default';
        INSERT INTO records VALUES('archive_after','{\"Named\":\"Space-free\"}','\"Days7\"');
        PRAGMA user_version = 2").unwrap();
    let (db, ws) = Store::open(&path).unwrap();
    assert_eq!(ws.profile_directories(), ["Default", "Profile 1", "Space-free"]);
    assert!(ws.profile_directories().iter().all(|directory| ws.logical_profile_id(directory).is_some()));
    assert_eq!(ws.profile_display_name("Profile 1"), "Work");
    drop(db);
    let before: i64 = conn.query_row("SELECT count(*) FROM journal", [], |r| r.get(0)).unwrap();
    let (_, reopened) = Store::open(&path).unwrap();
    assert_eq!(ws, reopened);
    assert_eq!(conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap(), before);
}

#[test]
fn version_three_assigns_known_owners_and_lists_ambiguous_archives_for_preview() {
    let path = fresh_db("logical-profile-upgrade");
    let (store, _) = Store::open(&path).unwrap();
    let mut workspace = imported();
    store.write_confirmed(workspace.to_ops()).unwrap();
    let mut reassigned = workspace.spaces.iter().find(|space| space.id == "space-work").unwrap().clone();
    reassigned.profile = Profile::Named("Profile 1".into());
    store.write_confirmed(vec![Op::Put(Record::Space(reassigned))]).unwrap();
    workspace.delete_space("space-work").unwrap();
    let mut unknown = workspace.items["tab-spec"].clone();
    unknown.id = "ambiguous".into();
    unknown.archive = None;
    unknown.membership.parent = Some("pin-work".into());
    workspace.items.insert(unknown.id.clone(), unknown);
    store.write_confirmed(workspace.to_ops()).unwrap();
    store.write_confirmed(vec![Op::Delete(Kind::Space, "space-work".into())]).unwrap();
    drop(store);

    let conn = Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 3).unwrap();
    let (_, upgraded) = Store::open(&path).unwrap();
    let owner = upgraded.logical_profile_id("Default").unwrap();
    let survivor = upgraded.logical_profile_id("Profile 1").unwrap();
    assert_ne!(owner, survivor);
    assert_eq!(upgraded.items["tab-spec"].profile_id, Some(owner));
    assert_eq!(upgraded.items["pin-home"].profile_id, Some(survivor));
    assert_eq!(upgraded.items["ambiguous"].profile_id, None);
    assert_eq!(upgraded.unresolved_profile_items(), ["ambiguous"]);
    assert!(upgraded.archive_visible_in("ambiguous", Some(&Profile::Named("Profile 1".into()))));
    assert_eq!(Store::open(&path).unwrap().1, upgraded);
}

#[test]
fn a_logical_profile_binding_is_unique_in_both_directions_even_with_two_writers() {
    let path = fresh_db("profile-binding-uniqueness");
    let (first, workspace) = Store::open(&path).unwrap();
    let (second, _) = Store::open(&path).unwrap();
    let id = ProfileId([1; 16]);
    first.write_confirmed(vec![workspace.bind_profile("Default", id).unwrap()]).unwrap();
    let bind = |directory: &str, profile_id| Op::Put(Record::ProfileBinding { directory: directory.into(), profile_id });
    assert!(second.write_confirmed(vec![bind("Default", ProfileId([2; 16]))]).is_err());
    assert!(second.write_confirmed(vec![bind("Other", id)]).is_err());
    let (_, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened.logical_profile_id("Default"), Some(id));
    assert_eq!(reopened.bound_directory(id), Some("Default"));
    assert_eq!(reopened.logical_profile_id("Other"), None);
}

const CRASH_DB: &str = "ARARAT_CRASH_DB";
const CHURN_DB: &str = "ARARAT_CHURN_DB";

// Runs as a no-op in the normal test run; `killed_process_keeps_every_flushed_batch` starts it
// in a child process that aborts with a batch still unflushed.
#[test]
fn crash_child() {
    let Ok(path) = std::env::var(CRASH_DB) else { return };
    let (store, _) = Store::open(PathBuf::from(path).as_path()).unwrap();
    store.write(imported().to_ops());
    store.flush().unwrap();
    store.write(vec![Op::Delete(Kind::Item, "tab-spec".into())]);
    std::process::abort();
}

// Runs as a no-op in the normal test run; `kills_during_a_stream_of_commits_leave_journal_and_records_agreeing`
// starts it and kills it at varying times while large batches are being committed.
#[test]
fn churn_child() {
    let Ok(path) = std::env::var(CHURN_DB) else { return };
    let (store, _) = Store::open(PathBuf::from(path).as_path()).unwrap();
    let mut ws = imported();
    for round in 0.. {
        let ops: Vec<Op> = ws.items.values().cloned().map(|mut item| {
            item.title = Some(format!("round {round}"));
            Op::Put(Record::Item(item))
        }).collect();
        for op in &ops {
            ws.apply(op);
        }
        for _ in 0..50 {
            store.write(ops.clone());
        }
        store.flush().unwrap();
        if round == 0 {
            println!("ready");
        }
    }
}

// Why not a hook that aborts between the record writes and COMMIT: it would put test-only code in
// the writer. This is stress coverage: kills after the first commit, while large commits follow one
// another, usually land inside one, but no run is guaranteed to.
#[test]
fn kills_during_a_stream_of_commits_leave_journal_and_records_agreeing() {
    let path = fresh_db("churn");
    for delay in [3, 11, 23, 37, 53, 71] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["churn_child", "--exact", "--nocapture"])
            .env(CHURN_DB, &path)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("ready") {
            line.clear();
            assert!(std::io::BufRead::read_line(&mut out, &mut line).unwrap() > 0, "child ended early");
        }
        std::thread::sleep(Duration::from_millis(delay));
        child.kill().unwrap();
        child.wait().unwrap();
        Store::open(&path).unwrap();
        assert!(item_count(&path) > 0);
        assert_journal_matches_records(&path);
    }
}

#[test]
fn killed_process_keeps_every_flushed_batch() {
    let path = fresh_db("crash");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["crash_child", "--exact", "--nocapture"])
        .env(CRASH_DB, &path)
        .status()
        .unwrap();
    assert!(!status.success(), "the child should have aborted");

    let (_store, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened, imported());
    assert_journal_matches_records(&path);
}

#[test]
fn selection_time_and_window_selection_stay_local() {
    let path = fresh_db("local-selection");
    let (store, _) = Store::open(&path).unwrap();
    let mut ws = fixtures::arc_workspace_with_open_tabs(); store.write(ws.to_ops()); store.flush().unwrap();
    let conn = Connection::open(&path).unwrap();
    let journal_count = || conn.query_row("SELECT count(*) FROM journal", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = journal_count();
    for id in ["tab-spec", "tab-a", "split-1"] { store.write(ws.select_item("test", id).unwrap()); }
    let frame = ararat_core::model::LittleWindowFrame { x: -120.0, y: 80.0, width: 1000.0, height: 700.0 };
    store.write(ws.set_window_presentation("test", Some(frame), 260.0, true).unwrap());
    assert!(ws.set_window_presentation("test", None, 260.0, true).unwrap().is_empty());
    for width in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(ws.set_window_presentation("test", None, width, false).is_err());
    }
    assert!(ws.set_window_presentation("test", Some(ararat_core::model::LittleWindowFrame { width: 0.0, ..frame }), 260.0, false).is_err());
    store.flush().unwrap();
    assert_eq!(journal_count(), before);
    assert_eq!(conn.query_row("SELECT count(*) FROM journal WHERE kind = 'window'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    drop(store);
    let reopened = Store::open(&path).unwrap().1;
    assert_eq!(reopened.selected("test"), Some("tab-a"));
    assert_eq!(reopened.windows["test"], ws.windows["test"]);
    assert_eq!(reopened.windows["test"].frame, Some(frame));
}

#[test]
fn closing_remembers_the_last_regular_frame_on_this_device() {
    let path = fresh_db("last-closed-window");
    let mut ws = fixtures::arc_workspace_with_open_tabs();
    ws.select_item("test", "tab-a").unwrap();
    let (store, _) = Store::open(&path).unwrap();
    let frame = LittleWindowFrame { x: -120.0, y: 80.0, width: 1000.0, height: 700.0 };
    ws.set_window_presentation("test", Some(frame), 260.0, false).unwrap();
    store.write(ws.to_ops());
    store.flush().unwrap();
    drop(store);

    let (store, mut ws) = Store::open(&path).unwrap();
    assert_eq!(ws.last_closed_window_frame, None);
    assert!(ws.close_window("test", true).is_empty());
    assert_eq!(ws.windows["test"].frame, Some(frame));
    assert_eq!(ws.last_closed_window_frame, None);
    let ops = ws.close_window("test", false);
    assert_eq!(ops, vec![Op::Put(Record::LastClosedWindow(frame)), Op::Delete(Kind::Window, "test".into())]);
    assert_eq!(ws.last_closed_window_frame, Some(frame));
    store.write(ops);
    store.flush().unwrap();
    drop(store);

    let (_, reopened) = Store::open(&path).unwrap();
    assert_eq!(reopened.last_closed_window_frame, Some(frame));
    assert!(!reopened.windows.contains_key("test"));
    assert_eq!(Connection::open(&path).unwrap().query_row(
        "SELECT count(*) FROM journal WHERE kind = 'last_closed_window'", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn closing_a_private_window_does_not_remember_its_frame() {
    let mut ws = Workspace::private(Default::default());
    ws.show_space("test", "private").unwrap();
    let frame = LittleWindowFrame { x: 20.0, y: 80.0, width: 900.0, height: 700.0 };
    ws.set_window_presentation("test", Some(frame), 260.0, false).unwrap();
    assert_eq!(ws.close_window("test", false), vec![Op::Delete(Kind::Window, "test".into())]);
    assert_eq!(ws.last_closed_window_frame, None);
}

#[test]
fn old_item_errors_name_the_record_and_explain_the_lifecycle_format() {
    let path = fresh_db("old-lifecycle");
    drop(Store::open(&path).unwrap());
    let mut item = serde_json::to_value(&imported().items["tab-spec"]).unwrap();
    item.as_object_mut().unwrap().remove("lifecycle");
    item.as_object_mut().unwrap().remove("collapsed");
    Connection::open(&path).unwrap().execute("INSERT INTO records (kind, id, body) VALUES ('item', 'tab-spec', ?1)", [item.to_string()]).unwrap();
    let OpenError::Store(StoreError(error, _)) = Store::open(&path).err().unwrap() else { panic!() };
    assert!(error.contains("record item/tab-spec"), "{error}");
    assert!(error.contains("this database predates lifecycle; delete it or re-import"), "{error}");
}
#[test]
fn a_window_record_without_departure_selections_has_no_remembered_departures() {
    let window: ararat_core::model::WindowState = serde_json::from_str(
        r#"{"id":"one","shown_space":"work","selected":"tab","history":["tab"],"space_history":["work"]}"#,
    ).unwrap();
    assert!(window.departure_selections.is_empty());
    assert_eq!(window.selected.as_deref(), Some("tab"));
}

fn stored_workspace(name: &str) -> (PathBuf, Store) {
    let path = fresh_db(name);
    let (store, _) = Store::open(&path).unwrap();
    store.write(imported().to_ops());
    store.flush().unwrap();
    (path, store)
}

#[test]
fn current_workspace_opens_without_a_temporary_directory() {
    const CHILD: &str = "ARARAT_NO_TEMP_DB";
    if let Some(path) = std::env::var_os(CHILD) {
        assert!(tempfile::tempdir().is_err());
        let path = std::path::Path::new(&path);
        assert!(Store::open(path).unwrap().1.items.contains_key("tab-spec"));
        assert!(Store::open_browser(path, false).unwrap().1.items.contains_key("tab-spec"));
        return;
    }

    let (path, _store) = stored_workspace("no-temp");
    assert!(path.with_extension("sqlite-wal").metadata().unwrap().len() > 0);
    let result = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "current_workspace_opens_without_a_temporary_directory"])
        .env(CHILD, &path)
        .env("TMPDIR", path.with_extension("missing"))
        .output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
}

#[test]
fn current_workspace_ignores_wal_frames_from_a_different_generation() {
    let (path, store) = stored_workspace("stale-frames");
    drop(store);
    let other = fresh_db("other-generation");
    let db = Connection::open(&other).unwrap();
    db.execute_batch("PRAGMA journal_mode = WAL").unwrap();
    db.pragma_update(None, "user_version", ararat_core::storage::SCHEMA_VERSION + 1).unwrap();
    let mut wal = std::fs::read(other.with_extension("sqlite-wal")).unwrap();
    let first_frame_salt = 32 + 8;
    wal[first_frame_salt] ^= 1;
    std::fs::write(path.with_extension("sqlite-wal"), wal).unwrap();
    let (_, workspace) = Store::open(&path).unwrap();
    assert!(workspace.items.contains_key("tab-spec"));
}

#[test]
fn current_workspace_reopens_while_another_connection_commits() {
    let (path, _store) = stored_workspace("concurrent-opens");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE counter(n INTEGER); INSERT INTO counter VALUES(0)").unwrap();
    std::thread::scope(|scope| {
        let (committed, next) = std::sync::mpsc::sync_channel(0);
        scope.spawn(move || loop {
            db.execute("UPDATE counter SET n = n + 1", []).unwrap();
            if committed.send(()).is_err() { break; }
        });
        for _ in 0..12 {
            next.recv().unwrap();
            assert!(Store::open(&path).unwrap().1.items.contains_key("tab-spec"));
            assert!(Store::open_browser(&path, false).unwrap().1.items.contains_key("tab-spec"));
        }
    });
}

const REPAIR_DB: &str = "ARARAT_REPAIR_DB";
const REPAIR_STOP: &str = "ARARAT_REPAIR_STOP";

struct QuitPins(bool);

impl ararat_core::sync::pins::PinStorage for QuitPins {
    fn remove_legacy_sync(&self, _: Option<String>) -> bool {
        println!("ready");
        if self.0 { std::process::abort(); }
        true
    }
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> { Ok(None) }
    fn compare_and_set(&self, _: Option<&[u8]>, _: &[u8]) -> Result<(), StoreError> { Ok(()) }
}

#[test]
fn legacy_repair_child() {
    let Ok(path) = std::env::var(REPAIR_DB) else { return };
    println!("ready");
    let _ = Store::open_pinned(PathBuf::from(path).as_path(), None,
        std::sync::Arc::new(QuitPins(std::env::var(REPAIR_STOP).unwrap() == "between")));
}

#[test]
fn quitting_while_an_old_broken_tree_is_repaired_loses_nothing() {
    let slow = |on: &str| format!("CREATE TRIGGER slow BEFORE {on} BEGIN SELECT count(*) FROM (WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n LIMIT 100000000000) SELECT x FROM n); END;");
    for (stop, trigger, upgraded) in [
        ("clearing", slow("DELETE ON sync_configuration"), false),
        ("between", String::new(), true),
        ("repairing", slow("INSERT ON records"), true),
    ] {
        let path = fresh_db(&format!("legacy-repair-{stop}"));
        let db = Connection::open(&path).unwrap();
        db.execute_batch(include_str!("fixtures/legacy-tree/0.0.9-unsent-stay.sql")).unwrap();
        db.execute_batch(&trigger).unwrap();
        db.pragma_update(None, "journal_mode", "WAL").unwrap();
        let state = |db: &Connection| (
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0)).unwrap(),
            db.query_row("SELECT count(*) FROM sync_configuration", [], |r| r.get::<_, i64>(0)).unwrap(),
            db.prepare("SELECT kind, id, body FROM records ORDER BY 1, 2").unwrap()
                .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).unwrap()
                .map(Result::unwrap).collect::<Vec<_>>());
        let before = state(&db);
        drop(db);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["legacy_repair_child", "--exact", "--nocapture"])
            .env(REPAIR_DB, &path).env(REPAIR_STOP, stop)
            .stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut out = std::io::BufRead::lines(std::io::BufReader::new(child.stdout.take().unwrap()));
        for _ in 0..if stop == "clearing" { 1 } else { 2 } { assert!(out.any(|line| line.unwrap().ends_with("ready"))); }
        if stop != "between" {
            std::thread::sleep(Duration::from_millis(300));
            assert!(child.try_wait().unwrap().is_none(), "{stop}: the child was not inside the write");
            child.kill().unwrap();
        }
        assert!(!child.wait().unwrap().success());

        let db = Connection::open(&path).unwrap();
        let stopped = state(&db);
        assert_eq!(stopped.2, before.2, "{stop}");
        assert_eq!((stopped.0 > before.0, stopped.1), if upgraded { (true, 0) } else { (false, 1) }, "{stop}");
        db.execute_batch("DROP TRIGGER IF EXISTS slow").unwrap();
        drop(db);
        let (store, view) = Store::open(&path).unwrap();
        drop(store);
        view.check_tree().unwrap();
        let (_, stored) = Store::open(&path).unwrap();
        stored.check_tree().unwrap();
        assert_eq!(stored.items.len(), before.2.iter().filter(|(kind, ..)| kind == "item").count(), "{stop}");
    }
}

#[test]
fn a_full_database_is_a_local_storage_failure() {
    use ararat_core::storage::{StoreError, StoreFailure};
    let db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE a(x); PRAGMA max_page_count=1;").unwrap();
    let full: StoreError = db.execute("INSERT INTO a VALUES(zeroblob(100000))", []).unwrap_err().into();
    assert_eq!(full.1, StoreFailure::LocalStorage);
    let absent: StoreError = db.query_row("SELECT x FROM a", [], |r| r.get::<_, i64>(0)).unwrap_err().into();
    assert_eq!(absent.1, StoreFailure::Other);
}

#[test]
fn unreadable_workspace_preserves_the_database_and_crash_files() {
    use std::fs;

    let source = fresh_db("source");
    drop(Store::open_browser(&source, false).unwrap());
    let db = Connection::open(&source).unwrap();
    let page: u32 = db.query_row("SELECT rootpage FROM sqlite_schema WHERE name='records'", [], |r| r.get(0)).unwrap();
    let size: u32 = db.pragma_query_value(None, "page_size", |r| r.get(0)).unwrap();
    db.execute_batch("INSERT INTO profile_deletion_revision VALUES(1, 1)").unwrap();
    for damage in ["records", "header", "other"] {
        let path = fresh_db(damage);
        let mut bytes = fs::read(&source).unwrap();
        match damage {
            "records" => bytes[((page - 1) * size) as usize] = 0xff,
            "header" => bytes[0] = 0xff,
            _ => bytes = b"not a database".to_vec(),
        }
        fs::write(&path, bytes).unwrap();
        for suffix in ["-wal", "-shm"] {
            fs::copy(format!("{}{suffix}", source.display()), format!("{}{suffix}", path.display())).unwrap();
        }
        let snapshot = || fs::read_dir(path.parent().unwrap()).unwrap().map(|entry| {
            let entry = entry.unwrap();
            (entry.file_name(), fs::read(entry.path()).unwrap())
        }).collect::<BTreeMap<_, _>>();
        let before = snapshot();
        assert!(matches!(Store::open_browser(&path, false), Err(OpenError::Store(_))));
        assert!(snapshot() == before, "{damage} changed workspace files");
    }
}
