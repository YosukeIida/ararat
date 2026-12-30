// Why not store local window state separately: lifecycle and selection must commit together,
// while only synced records enter the journal (architecture 5.2).

use std::collections::HashSet;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::sync::atomic::AtomicBool;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::model::{Kind, LittleWindowDevice, Op, Profile, ProfileDeletionState, Record, Workspace};
use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
use crate::sync::pins::PinStorage;

pub const BATCH_WINDOW: Duration = Duration::from_secs(1);
pub const INITIAL_MEET_RULE_ID: &str = "ararat-default-google-meet";
const MAX_BACKOFF: Duration = Duration::from_secs(30);
const BUSY_TIMEOUT: Duration = Duration::from_millis(200);

// Why not one column per field: kinds written by a newer version must survive an older one
// untouched (architecture 8.3), and an opaque body table keeps rows it cannot read.
// shortcut: apart from profile deletion, keep journal history until the sync client can acknowledge uploads (phase 8).
pub const SCHEMA_VERSION: i64 = 12;
pub(crate) const CLEAR_SYNC: &str = "
    DELETE FROM uncaptured_edits;
    DELETE FROM sync_configuration;
    DELETE FROM sync_outbox;
    DELETE FROM sync_log;
    DELETE FROM sync_anchor;
    DELETE FROM sync_download;
    DELETE FROM sync_resume;
    DELETE FROM sync_range_limit;
    DELETE FROM sync_retired_checkpoint;
    DELETE FROM sync_checkpoint_release;
    DELETE FROM sync_checkpoint_retry;
    DELETE FROM sync_checkpoint_upload;
    DELETE FROM sync_checkpoint_progress;
    DELETE FROM sync_frontier; DELETE FROM sync_log_context; DELETE FROM sync_log_validation;
    DELETE FROM sync_fence;
    DELETE FROM sync_removed;
    DELETE FROM sync_time;
    DELETE FROM sync_clear;
    DELETE FROM sync_clear_cursor;
    DELETE FROM sync_selected;
    DELETE FROM sync_pair_anchor;
    DELETE FROM sync_initial_publish;
    DELETE FROM sync_initial_edit;
    DELETE FROM sync_local_key;
    DELETE FROM sync_visit_boundary;
    DROP TABLE IF EXISTS sync_journal_cursor;
";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS uncaptured_edits (id INTEGER PRIMARY KEY CHECK(id = 1));
CREATE TABLE IF NOT EXISTS sync_reset (id INTEGER PRIMARY KEY CHECK(id = 1), manifest BLOB NOT NULL);
DROP TRIGGER IF EXISTS dismiss_legacy_sync_notice;
CREATE TABLE IF NOT EXISTS sync_profile_removals (id INTEGER PRIMARY KEY AUTOINCREMENT, message TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS legacy_sync_notice (id INTEGER PRIMARY KEY CHECK(id = 1));
CREATE TABLE IF NOT EXISTS legacy_sync_cleanup (id INTEGER PRIMARY KEY CHECK(id = 1), backup TEXT);
CREATE TABLE IF NOT EXISTS sync_range_limit (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    deployment BLOB NOT NULL,
    group_id BLOB NOT NULL,
    reset INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_visit_boundary (id INTEGER PRIMARY KEY CHECK(id = 1), ordinal INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS profile_deletion_revision (id INTEGER PRIMARY KEY CHECK(id = 1), revision INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS records (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    body TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
CREATE UNIQUE INDEX IF NOT EXISTS profile_binding_id ON records(body) WHERE kind = 'profile_binding';
CREATE TABLE IF NOT EXISTS journal (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    body TEXT
);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreFailure {
    RelayGenerationChanged,
    TemporaryNetwork,
    Http(u16, Option<u64>),
    DatabaseBusy,
    SyncDatabaseBusy,
    DatabaseCorrupt,
    LocalStorage,
    SyncReview,
    GroupKeyChanged,
    JoinPending,
    JoinChanged,
    UnknownRosterRevision,
    RestoredWriter,
    ReplacementHistoryNotCovered,
    HistoryLimit(u64),
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError(pub String, pub StoreFailure);

impl StoreError {
    const BACKUP: &'static str = "Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase.";

    pub fn unreadable_sync() -> Self {
        Self::new(format!("Ararat can’t read or verify this Mac’s saved sync data. Your spaces and tabs stay on this Mac. {}", Self::BACKUP))
    }

    fn sync_guidance(mut self) -> Self {
        if self.1 == StoreFailure::DatabaseCorrupt {
            self.0 = format!("Ararat can’t read this Mac’s workspace database, including its sync data. {}", Self::BACKUP);
        }
        self
    }

    pub fn new(message: String) -> Self {
        Self(message, StoreFailure::Other)
    }

    pub(crate) fn unknown_roster_revision() -> Self {
        Self("Unknown roster revision".into(), StoreFailure::UnknownRosterRevision)
    }

    pub(crate) fn restored_writer() -> Self {
        Self("Restored sync writer".into(), StoreFailure::RestoredWriter)
    }

    pub fn history_limit(reset: u64) -> Self {
        Self("Bulk history will resume at midnight UTC.".into(), StoreFailure::HistoryLimit(reset))
    }

    pub fn stale_reset() -> Self {
        Self("Stale reset confirmation".into(), StoreFailure::SyncReview)
    }

    pub fn join_changed() -> Self {
        Self("The local or remote inputs need a new preview approval".into(), StoreFailure::JoinChanged)
    }

    pub fn replacement_history_not_covered() -> Self {
        Self("Replacement history does not cover the independent pin".into(), StoreFailure::ReplacementHistoryNotCovered)
    }

    pub fn network() -> Self {
        Self("Relay request failed".into(), StoreFailure::TemporaryNetwork)
    }

    pub fn http(status: u16) -> Self {
        Self::http_retry(status, None)
    }

    pub fn http_retry(status: u16, retry_after: Option<u64>) -> Self {
        let kind = match status {
            408 | 500 | 502 | 503 | 504 => StoreFailure::TemporaryNetwork,
            _ => StoreFailure::Http(status, retry_after),
        };
        Self(format!("Relay returned HTTP {status}"), kind)
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::{DatabaseBusy, DatabaseCorrupt, DatabaseLocked, NotADatabase};
        let kind = match e.sqlite_error_code() {
            Some(DatabaseBusy | DatabaseLocked) => StoreFailure::DatabaseBusy,
            Some(DatabaseCorrupt | NotADatabase) => StoreFailure::DatabaseCorrupt,
            Some(_) => StoreFailure::LocalStorage,
            None => StoreFailure::Other,
        };
        Self(e.to_string(), kind)
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(e: serde_json::Error) -> Self {
        StoreError::new(e.to_string())
    }
}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::new(e.to_string())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum OpenError {
    NewerData,
    Store(StoreError),
}

impl<T: Into<StoreError>> From<T> for OpenError {
    fn from(error: T) -> Self {
        Self::Store(error.into())
    }
}

fn check_version(conn: &Connection) -> Result<i64, OpenError> {
    let version = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > SCHEMA_VERSION { return Err(OpenError::NewerData); }
    Ok(version)
}

pub fn has_newer_data(path: &Path) -> bool {
    matches!(probe_workspace(path, false), Some(OpenError::NewerData))
}

fn probe_workspace(path: &Path, browser: bool) -> Option<OpenError> {
    use rusqlite::{ErrorCode, OpenFlags};
    use std::fs;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    let path = path.canonicalize().ok()?;
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let wal = Path::new(&wal);
    let stamp = |file: &Path| {
        let m = file.metadata().ok()?;
        Some((m.ino(), m.len(), m.modified().ok()?))
    };
    let files = || Some((stamp(&path)?, if wal.try_exists().ok()? { Some(stamp(wal)?) } else { None }));
    let (database, journal) = files()?;
    let dir;
    let conn = if journal.is_some_and(|(_, len, _)| len > 0) {
        dir = tempfile::tempdir().ok()?;
        let copy = dir.path().join("workspace.sqlite");
        if browser {
            let mut out = fs::File::options().write(true).create_new(true).mode(0o600).open(&copy).ok()?;
            let copied = std::io::copy(&mut fs::File::open(&path).ok()?, &mut out).ok()?;
            if copied != database.1 { return None; }
        } else {
            fs::copy(&path, &copy).ok()?;
        }
        fs::copy(wal, dir.path().join("workspace.sqlite-wal")).ok()?;
        Connection::open(copy).ok()?
    } else {
        let mut uri = url::Url::from_file_path(&path).ok()?;
        uri.set_query(Some("immutable=1"));
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI;
        Connection::open_with_flags(uri.as_str(), flags).ok()?
    };
    let check = || -> rusqlite::Result<i64> {
        let version = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if browser && version <= SCHEMA_VERSION {
            for (table, sql) in [
                ("records", "SELECT kind, id, body FROM records"),
                ("profile_deletion_revision", "SELECT MAX(revision) FROM profile_deletion_revision"),
                ("legacy_sync_cleanup", "SELECT backup FROM legacy_sync_cleanup"),
                ("sync_replica", "SELECT 1 FROM sync_replica LIMIT 1"),
            ] {
                if conn.table_exists(None, table)? {
                    let mut stmt = conn.prepare(sql)?;
                    let mut rows = stmt.query([])?;
                    while rows.next()?.is_some() {}
                }
            }
        }
        Ok(version)
    };
    let error = match check() {
        Ok(version) if version > SCHEMA_VERSION => OpenError::NewerData,
        Err(e) if browser && matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)) => e.into(),
        _ => return None,
    };
    (files()? == (database, journal)).then_some(error)
}

type SyncJob = Box<dyn FnOnce(Result<&mut Connection, StoreError>) + Send>;

pub enum ImportConflict {
    Space,
    Items(Vec<String>),
}

enum Msg {
    Sync(SyncJob),
    Write(Vec<Op>),
    Import(Vec<Op>, bool, bool, u64, Sender<Result<Option<ImportConflict>, StoreError>>),
    Flush(Vec<Op>, Sender<Result<(), StoreError>>),
    DeleteProfile { target: String, step: ProfileDeletionStep, reply: Sender<Result<Vec<Op>, StoreError>> },
}

pub enum ProfileDeletionStep {
    Begin { fallback: String, rule_count: u64 },
    KeepAsNew,
    ChangeFallback { fallback: String },
    Cancel { registered: bool },
    Finish,
}

#[derive(Default)]
struct ClearQueue {
    changes: Mutex<Option<u64>>,
    ids: Mutex<Arc<HashSet<String>>>,
}

impl ClearQueue {
    fn refresh(&self, conn: &Connection) {
        let now = Some(conn.total_changes());
        let mut seen = self.changes.lock().unwrap();
        if *seen == now { return; }
        if !crate::sync::replica::installed(conn).unwrap_or(false) {
            *seen = now;
            *self.ids.lock().unwrap() = Arc::new(HashSet::new());
            return;
        }
        if !self.ids.lock().unwrap().is_empty()
            && let Ok(ids) = crate::sync::replica::waiting_clear(conn) {
            *self.ids.lock().unwrap() = Arc::new(ids);
            *seen = now;
        }
    }
}

pub struct Store {
    pub(crate) path: Option<std::path::PathBuf>,
    pub(crate) replica: crate::sync::replica::ReplicaRuntime,
    pub(crate) last_receive: Mutex<crate::sync::replica::PollCache>,
    pub(crate) replica_db: Mutex<Option<Connection>>,
    pub(crate) replica_active: AtomicBool,
    clear_queue: Arc<ClearQueue>,
    tx: Option<Sender<Msg>>,
    error: Arc<Mutex<Option<String>>>,
    writer: Option<JoinHandle<()>>,
    pub(crate) pins: Option<Arc<dyn PinStorage>>,
    pub(crate) relay_unknown: AtomicBool,
}

impl Store {
    pub fn profile_removals(&self) -> Result<Vec<(i64, String)>, StoreError> {
        self.sync_transaction(|tx| {
            let mut query = tx.prepare("SELECT id, message FROM sync_profile_removals ORDER BY id")?;
            Ok(query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub fn dismiss_profile_removals(&self, through: i64) -> Result<(), StoreError> {
        self.sync_transaction(move |tx| {
            tx.execute("DELETE FROM sync_profile_removals WHERE id <= ?1", [through])?;
            Ok(())
        })
    }

    pub fn replica_notices(&self) -> Result<(u64, Vec<crate::sync::replica::Notice>), StoreError> {
        self.sync_transaction(crate::sync::replica::saved_notices)
    }

    pub fn replica_pending(&self) -> Result<crate::sync::replica::PendingCounts, StoreError> {
        self.sync_transaction(crate::sync::replica::pending_count)
    }

    pub fn with_replica<T>(&self, run: impl FnOnce(&mut crate::sync::replica::Replica<'_>) -> Result<T, StoreError>) -> Result<T, StoreError> {
        self.with_replica_connection(|db, pins| run(&mut crate::sync::replica::Replica::load_writer(db, pins, false, Some(&self.replica))?))
    }

    pub(crate) fn with_replica_connection<T>(&self, run: impl FnOnce(&Connection, &dyn PinStorage) -> Result<T, StoreError>) -> Result<T, StoreError> {
        self.with_locked_replica(|db, pins| {
            let result = run(db, pins);
            if !self.waiting_clear().is_empty() {
                let refreshed = self.refresh_replica_clear();
                if result.is_ok() { refreshed?; }
            }
            result
        })
    }

    pub(crate) fn with_locked_replica<T>(&self, run: impl FnOnce(&Connection, &dyn PinStorage) -> Result<T, StoreError>) -> Result<T, StoreError> {
        let connection = self.replica_db.lock().unwrap();
        let (Some(db), Some(pins)) = (connection.as_ref(), self.pins.as_deref()) else {
            return Err(StoreError::new("Independent sync pins are required".into()));
        };
        self.flush()?;
        run(db, pins).map_err(StoreError::sync_guidance)
    }

    fn refresh_replica_clear(&self) -> Result<(), StoreError> {
        let queue = self.clear_queue.clone();
        self.sync_transaction(move |db| {
            let ids = crate::sync::replica::waiting_clear(db)?;
            *queue.ids.lock().unwrap() = Arc::new(ids);
            Ok(())
        })
    }

    pub fn confirm_replica_clear(&self, window: String, ids: HashSet<String>) -> Result<(), StoreError> {
        self.queue_replica_clear(window, ids, false).map(|_| ())
    }

    pub fn queue_replica_clear(&self, window: String, ids: HashSet<String>, single_row: bool) -> Result<bool, StoreError> {
        let pins = self.pins.clone().ok_or_else(|| StoreError::new("Independent sync pins are required".into()))?;
        let verified = self.replica.verified.clone();
        let queued = self.sync_transaction(move |tx| crate::sync::replica::capture_clear(tx, pins.as_ref(), &verified, &window, &ids, single_row))?;
        if queued { self.refresh_replica_clear()?; }
        Ok(queued)
    }

    pub fn waiting_clear(&self) -> Arc<HashSet<String>> {
        self.clear_queue.ids.lock().unwrap().clone()
    }

    pub fn open(path: &Path) -> Result<(Store, Workspace), OpenError> {
        Self::open_workspace(path, None, None)
    }

    pub fn open_browser(path: &Path, enable_initial_shortcut: bool) -> Result<(Store, Workspace), OpenError> {
        Self::open_workspace(path, Some(enable_initial_shortcut), None)
    }

    pub fn open_pinned(path: &Path, browser_shortcut: Option<bool>, pins: Arc<dyn PinStorage>) -> Result<(Store, Workspace), OpenError> {
        Self::open_workspace(path, browser_shortcut, Some(pins))
    }

    fn open_workspace(path: &Path, browser_shortcut: Option<bool>, pins: Option<Arc<dyn PinStorage>>) -> Result<(Store, Workspace), OpenError> {
        if let Some(error) = probe_workspace(path, browser_shortcut.is_some()) { return Err(error); }
        let mut conn = Connection::open(path)?;
        let version = check_version(&conn)?;
        let existing: bool = conn.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name = 'records')", [], |row| row.get(0))?;
        if version < 2 && (version != 0 || existing) { return Err(StoreError::new("unsupported database version; use a new database".into()).into()); }
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        if mode != "wal" {
            return Err(StoreError::new(format!("journal_mode is {mode}, not wal")).into());
        }
        // FULL rather than NORMAL: it also survives power loss, at one fsync per batch.
        conn.execute_batch("PRAGMA synchronous = FULL;")?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        if version < SCHEMA_VERSION {
            let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let current_version = check_version(&tx)?;
            tx.execute_batch(SCHEMA)?;
            let reset = (2..=11).contains(&current_version);
            if reset {
                tx.execute_batch("DROP TABLE IF EXISTS sync_log; DROP TABLE IF EXISTS sync_checkpoint;")?;
            }
            tx.execute_batch(crate::sync::store::SCHEMA)?;
            if current_version == 0 && let Some(enable_initial_shortcut) = browser_shortcut {
                write_ops(&tx, &[Op::Put(Record::RoutingRule {
                    order: crate::order::key_between(None, None),
                    rule: Rule {
                        id: INITIAL_MEET_RULE_ID.into(),
                        conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "meet.google.com".into() }],
                        destination: Destination::Space(SpaceTarget::MostRecent),
                        profile: Profile::Default,
                    },
                })], true)?;
                if !enable_initial_shortcut {
                    let record = Record::LittleWindowDevice(LittleWindowDevice { hot_key: None, ..LittleWindowDevice::default() });
                    tx.execute("INSERT OR IGNORE INTO records (kind, id, body) VALUES (?1, ?2, ?3)",
                        params![record.kind().as_str(), record.id(), record.body()])?;
                }
            }
            if current_version < 4 {
                let ws = load(&tx)?;
                let directories = std::iter::once("Default")
                    .chain(ws.spaces.iter().map(|s| s.profile.directory()))
                    .chain(ws.archive_after.keys().map(|p| p.directory()))
                    .chain(ws.history_profiles.values().map(|p| p.directory()))
                    .chain(ws.history_purges.values().map(|(p, _, _)| p.directory()))
                    .chain(ws.routing_rules.values().map(|r| r.rule.profile.directory()))
                    .chain(ws.routing_rules.values().map(|s| &s.rule.destination).chain([&ws.routing_default])
                        .filter_map(|d| d.little_window_profile()).map(|p| p.directory()))
                    .chain(ws.items.values().filter_map(|i| i.archive.as_ref().map(|a| a.profile.directory())));
                write_ops(&tx, &ws.register_profiles(directories.map(str::to_owned)), true)?;
                if current_version != 0 || browser_shortcut.is_some() {
                    let ops = crate::profile_deletion::backfill_profile_ownership(&tx, load(&tx)?)?;
                    write_ops(&tx, &ops, true)?;
                }
            }
            if reset {
                #[derive(serde::Deserialize)]
                struct Publication { backup: String }
                let backup = tx.query_row("SELECT body FROM sync_initial_publish", [], |row| {
                    let body: Vec<u8> = row.get(0)?;
                    Ok(serde_json::from_slice::<Publication>(&body).ok().map(|p| p.backup))
                }).optional()?.flatten();
                tx.execute("INSERT INTO legacy_sync_cleanup VALUES (1, ?1)
                    ON CONFLICT(id) DO UPDATE SET backup = COALESCE(excluded.backup, legacy_sync_cleanup.backup)", [backup])?;
                tx.execute("INSERT OR IGNORE INTO legacy_sync_notice SELECT 1
                    WHERE EXISTS(SELECT 1 FROM sync_configuration) OR EXISTS(SELECT 1 FROM sync_initial_publish)", [])?;
                tx.execute("DELETE FROM sync_reset", [])?;
                tx.execute_batch(CLEAR_SYNC)?;
            }
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        } else {
            conn.execute_batch(SCHEMA)?;
        }
        if let Some(storage) = &pins
            && let Some(backup) = conn.query_row("SELECT backup FROM legacy_sync_cleanup", [], |row| row.get(0)).optional()?
            && storage.remove_legacy_sync(backup)
        {
            conn.execute("DELETE FROM legacy_sync_cleanup", [])?;
        }
        if let Some(pins) = pins.as_deref() {
            let _ = crate::sync::replica::resume_installation(&conn, pins);
        }
        let read = conn.transaction()?;
        let mut workspace = load(&read)?;
        let mut revision = deletion_revision(&read)?;
        let replica_active = crate::sync::replica::installed(&read)?;
        let clear_queue = Arc::new(ClearQueue::default());
        if replica_active {
            *clear_queue.ids.lock().unwrap() = Arc::new(crate::sync::replica::waiting_clear(&read).unwrap_or_default());
        }
        let repair = if replica_active { Vec::new() } else { launch_repair(&read, &workspace)? };
        read.commit()?;
        let mut unrepaired = false;
        if !repair.is_empty() {
            match repair_at_launch(&mut conn) {
                Ok(repaired) => (workspace, revision) = repaired,
                Err(_) => {
                    for op in &repair { workspace.apply(op); }
                    unrepaired = true;
                }
            }
        }

        let replica_db = if pins.is_some() {
            let db = Connection::open(path)?;
            db.busy_timeout(BUSY_TIMEOUT)?;
            db.execute_batch("PRAGMA synchronous = FULL;")?;
            Some(db)
        } else {
            None
        };
        if !replica_active {
            clear_queue.refresh(&conn);
        }
        let (tx, rx) = mpsc::channel();
        let error = Arc::new(Mutex::new(None));
        let writer = {
            let clear_queue = clear_queue.clone();
            let error = error.clone();
            let pins = pins.clone();
            thread::Builder::new().name("ararat-storage".into()).spawn(move || run(conn, rx, &error, revision, pins.as_deref(), unrepaired, clear_queue))?
        };
        Ok((Store { path: Some(path.to_owned()), replica: Default::default(), last_receive: Default::default(), replica_active: AtomicBool::new(replica_active), replica_db: Mutex::new(replica_db), clear_queue, tx: Some(tx), error, writer: Some(writer), pins, relay_unknown: AtomicBool::new(false) }, workspace))
    }

    pub fn private() -> Store {
        Store { path: None, replica: Default::default(), last_receive: Default::default(), replica_active: AtomicBool::new(false), replica_db: Default::default(), clear_queue: Default::default(), tx: None, error: Arc::new(Mutex::new(None)), writer: None, pins: None, relay_unknown: AtomicBool::new(false) }
    }

    // Returns at once; the ops are committed within BATCH_WINDOW, or retried until they are.
    pub fn write(&self, ops: Vec<Op>) {
        if self.tx.is_some() { self.send(Msg::Write(ops)); }
    }

    // On failure the batch stays queued for the next retry; nothing is dropped.
    pub fn flush(&self) -> Result<(), StoreError> {
        self.write_confirmed(Vec::new())
    }

    pub fn write_confirmed(&self, ops: Vec<Op>) -> Result<(), StoreError> {
        if self.tx.is_none() { return Ok(()); }
        let (ack, done) = mpsc::channel();
        self.send(Msg::Flush(ops, ack));
        done.recv().expect("storage writer stopped")
    }

    pub fn write_import(&self, ops: Vec<Op>, changes_space: bool, loaded: bool, now: u64) -> Result<Option<ImportConflict>, StoreError> {
        if self.is_private() { return Err(StoreError::new("Import requires a regular workspace.".into())); }
        let (ack, done) = mpsc::channel();
        self.send(Msg::Import(ops, changes_space, loaded, now, ack));
        done.recv().expect("storage writer stopped")
    }

    pub fn delete_profile(&self, target: String, step: ProfileDeletionStep) -> Result<Vec<Op>, StoreError> {
        if self.tx.is_none() { return Err(StoreError::new("Cannot delete profiles in a private workspace.".into())); }
        let (ack, done) = mpsc::channel();
        self.send(Msg::DeleteProfile { target, step, reply: ack });
        done.recv().expect("storage writer stopped")
    }

    pub(crate) fn is_private(&self) -> bool { self.tx.is_none() }

    fn sync_failure(&self, mut error: StoreError) -> StoreError {
        if error.1 == StoreFailure::DatabaseBusy && self.replica_active() {
            error.1 = StoreFailure::SyncDatabaseBusy;
        }
        error.sync_guidance()
    }

    pub(crate) fn sync_transaction<T: Send + 'static>(&self,
        apply: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T, StoreError> + Send + 'static) -> Result<T, StoreError> {
        if self.is_private() { return Err(StoreError::new("Sync is unavailable in private workspaces".into())); }
        let (reply, result) = mpsc::channel();
        let clear_queue = self.clear_queue.clone();
        self.send(Msg::Sync(Box::new(move |conn| {
            let result = conn.and_then(|conn| {
                let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let output = apply(&tx)?;
                tx.commit()?;
                clear_queue.refresh(conn);
                Ok(output)
            });
            let _ = reply.send(result);
        })));
        result.recv().expect("storage writer stopped").map_err(|error| self.sync_failure(error))
    }

    pub fn sync_backup(&self, path: std::path::PathBuf) -> Result<Workspace, StoreError> {
        if self.is_private() { return Err(StoreError::new("Sync is unavailable in private workspaces".into())); }
        let (reply, result) = mpsc::channel();
        self.send(Msg::Sync(Box::new(move |source| {
            let copied = source.and_then(|source| {
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options.open(&path)?;
                let mut target = Connection::open(&path)?;
                {
                    let backup = rusqlite::backup::Backup::new(source, &mut target)?;
                    backup.run_to_completion(128, Duration::from_millis(10), None)?;
                }
                load(&target)
            });
            let _ = reply.send(copied);
        })));
        result.recv().expect("storage writer stopped").map_err(|error| self.sync_failure(error))
    }

    // The last failed commit, cleared by the next successful one. The adapter shows it to the user.
    pub fn last_error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    fn send(&self, msg: Msg) {
        self.tx.as_ref().unwrap().send(msg).expect("storage writer stopped");
    }
}

// The quit path calls flush() and reports its error first: drop makes one last attempt and
// cannot tell anyone if it fails.
impl Drop for Store {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static WORKSPACE_LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn load(conn: &Connection) -> Result<Workspace, StoreError> {
    #[cfg(test)]
    WORKSPACE_LOADS.set(WORKSPACE_LOADS.get() + 1);
    let mut workspace = Workspace::default();
    let mut stmt = conn.prepare("SELECT kind, id, body FROM records")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let (kind, id, body): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let Some(kind) = Kind::parse(&kind) else { continue };
        let record = Record::parse(kind, &id, &body).map_err(|error| {
            let predates_lifecycle = kind == Kind::Item && serde_json::from_str::<serde_json::Value>(&body)
                .is_ok_and(|value| value.is_object() && value.get("lifecycle").is_none());
            let cause = if predates_lifecycle {
                "this database predates lifecycle; delete it or re-import".to_string()
            } else { error.to_string() };
            StoreError::new(format!("record {}/{id}: {cause}", kind.as_str()))
        })?;
        workspace.apply(&Op::Put(record));
    }
    Ok(workspace)
}

fn repair_at_launch(conn: &mut Connection) -> Result<(Workspace, i64), StoreError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    write_repair(&tx)?;
    let repaired = (load(&tx)?, deletion_revision(&tx)?);
    tx.commit()?;
    Ok(repaired)
}


fn launch_repair(tx: &rusqlite::Transaction<'_>, workspace: &Workspace) -> Result<Vec<Op>, StoreError> {
    if crate::sync::replica::installed(tx)? { return Ok(Vec::new()); }
    let mut repaired = workspace.clone();
    let mut ops = repaired.delete_archive_ids(Vec::new(), true);
    if repaired.check_tree().is_ok() { return Ok(ops); }
    ops.extend(repaired.repair_tree());
    if repaired.check_tree().is_err() { return Ok(Vec::new()); }
    Ok(ops)
}

fn write_repair(tx: &rusqlite::Transaction<'_>) -> Result<(), StoreError> {
    let repair = launch_repair(tx, &load(tx)?)?;
    write_ops(tx, &repair, false)
}

// The deadline counts from the first unflushed op and later writes do not move it, so steady
// editing still commits every BATCH_WINDOW.
fn run(mut conn: Connection, rx: Receiver<Msg>, error: &Mutex<Option<String>>, mut deletion_revision: i64, pins: Option<&dyn PinStorage>, mut unrepaired: bool, clear_queue: Arc<ClearQueue>) {
    let mut pending = Vec::new();
    let mut due = unrepaired.then(|| Instant::now() + BATCH_WINDOW);
    let mut backoff = BATCH_WINDOW;
    loop {
        let msg = match due {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            // Checked before receiving: with writes still queued, recv_timeout would keep
            // returning them and the commit would never come due.
            Some(due) if Instant::now() >= due => Err(RecvTimeoutError::Timeout),
            Some(due) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
        };
        let result = match msg {
            Ok(Msg::Sync(job)) => {
                let result = commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired).map(|_| &mut conn);
                job(result);
                pending.is_empty()
            }
            Ok(Msg::Import(ops, changes_space, loaded, now, ack)) => {
                let result = commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired).and_then(|_| {
                    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    check_deletion_revision(&tx, deletion_revision)?;
                    let conflict = crate::sync::store::import_conflict(&tx, &ops, changes_space, now)?;
                    if conflict.is_none() && !loaded {
                        crate::sync::store::write_at(&tx, &ops, pins, Some(now))?;
                        tx.commit()?;
                    }
                    Ok(conflict)
                });
                *error.lock().unwrap() = result.as_ref().err().map(|e| e.0.clone());
                clear_queue.refresh(&conn);
                let _ = ack.send(result);
                pending.is_empty()
            }
            Ok(Msg::DeleteProfile { target, step, reply }) => {
                let result = commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired).and_then(|_| {
                    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
                    check_deletion_revision(&tx, deletion_revision)?;
                    let ws = load(&tx)?;
                    let ops = match step {
                        ProfileDeletionStep::KeepAsNew => ws.keep_deleted_elsewhere(&target).map_err(|e| StoreError::new(e.0))?,
                        ProfileDeletionStep::Begin { fallback, rule_count } => {
                            ws.check_deletion_target(&target).map_err(|e| StoreError::new(e.0))?;
                            if !ws.is_deletion_fallback(&fallback) || ws.profile_deletion_rule_count(&target) != rule_count {
                                return Err(StoreError::new("The affected profiles or routes changed. Confirm deletion again.".into()));
                            }
                            vec![Op::Put(Record::ProfileDeletion { directory: target, state: ProfileDeletionState::Pending(fallback) })]
                        }
                        ProfileDeletionStep::ChangeFallback { fallback } => {
                            if !matches!(ws.profile_deletions.get(&target), Some(ProfileDeletionState::Pending(_))) {
                                return Err(StoreError::new("No pending profile deletion.".into()));
                            }
                            if !ws.is_deletion_fallback(&fallback) {
                                return Err(StoreError::new("Profile ownership changed during deletion.".into()));
                            }
                            vec![Op::Put(Record::ProfileDeletion { directory: target, state: ProfileDeletionState::Pending(fallback) })]
                        }
                        ProfileDeletionStep::Cancel { registered } => {
                            if !matches!(ws.profile_deletions.get(&target), Some(ProfileDeletionState::Pending(_))) {
                                return Err(StoreError::new("No pending profile deletion.".into()));
                            }
                            vec![if registered { Op::Delete(Kind::ProfileDeletion, target) }
                                else { Op::Put(Record::ProfileDeletion { directory: target, state: ProfileDeletionState::Blocked }) }]
                        }
                        ProfileDeletionStep::Finish => {
                            tx.execute("DELETE FROM sync_resume", [])?;
                            crate::profile_deletion::purge(&tx, &ws, &target)?
                        }
                    };
                    tx.execute("INSERT OR REPLACE INTO profile_deletion_revision VALUES (1, ?1)", [deletion_revision + 1])?;
                    crate::sync::store::write(&tx, &ops, pins)?;
                    tx.commit()?;
                    deletion_revision += 1;
                    Ok(ops)
                });
                *error.lock().unwrap() = result.as_ref().err().map(|e| e.0.clone());
                clear_queue.refresh(&conn);
                let _ = reply.send(result);
                pending.is_empty()
            }
            Ok(Msg::Write(ops)) => {
                pending.extend(ops);
                due.get_or_insert_with(|| Instant::now() + BATCH_WINDOW);
                continue;
            }
            Ok(Msg::Flush(ops, ack)) => {
                let queued = pending.len();
                pending.extend(ops);
                let result = commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired);
                // Why not retry everything: a failed confirmed write must stay unapplied.
                if result.is_err() { pending.truncate(queued); }
                let drained = pending.is_empty();
                clear_queue.refresh(&conn);
                let _ = ack.send(result);
                drained
            }
            Err(RecvTimeoutError::Timeout) => commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired).is_ok(),
            Err(RecvTimeoutError::Disconnected) => {
                let _ = commit(&mut conn, &mut pending, error, deletion_revision, pins, &mut unrepaired);
                return;
            }
        };
        clear_queue.refresh(&conn);
        if result && !unrepaired {
            due = None;
            backoff = BATCH_WINDOW;
        } else {
            due = Some(Instant::now() + backoff);
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    }
}

fn commit(conn: &mut Connection, pending: &mut Vec<Op>, error: &Mutex<Option<String>>, deletion_revision: i64, pins: Option<&dyn PinStorage>, unrepaired: &mut bool) -> Result<(), StoreError> {
    if pending.is_empty() && !*unrepaired {
        return Ok(());
    }
    let result = write_batch(conn, pending, deletion_revision, pins, *unrepaired);
    *error.lock().unwrap() = result.as_ref().err().map(|e| e.0.clone());
    if result.is_ok() {
        pending.clear();
        *unrepaired = false;
    }
    result
}

fn deletion_revision(conn: &Connection) -> Result<i64, StoreError> {
    Ok(conn.query_row("SELECT COALESCE(MAX(revision), 0) FROM profile_deletion_revision", [], |r| r.get(0))?)
}

fn check_deletion_revision(tx: &rusqlite::Transaction<'_>, expected: i64) -> Result<(), StoreError> {
    if deletion_revision(tx)? != expected { return Err(StoreError::new("A profile was deleted in another session. Reopen this workspace.".into())); }
    Ok(())
}

fn write_batch(conn: &mut Connection, ops: &[Op], deletion_revision: i64, pins: Option<&dyn PinStorage>, unrepaired: bool) -> Result<(), StoreError> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_deletion_revision(&tx, deletion_revision)?;
    if unrepaired { write_repair(&tx)?; }
    crate::sync::store::write(&tx, ops, pins)?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn write_ops(tx: &rusqlite::Transaction<'_>, ops: &[Op], journaled: bool) -> Result<(), StoreError> {
    {
        let mut put = tx.prepare_cached("INSERT OR REPLACE INTO records (kind, id, body) VALUES (?1, ?2, ?3)")?;
        let mut delete = tx.prepare_cached("DELETE FROM records WHERE kind = ?1 AND id = ?2")?;
        let mut journal = tx.prepare_cached("INSERT INTO journal (kind, id, body) VALUES (?1, ?2, ?3)")?;
        for op in ops {
            if matches!(op, Op::Delete(Kind::RetiredProfile, _)) {
                return Err(StoreError::new("A logical profile retirement is permanent.".into()));
            }
            let (kind, id, body) = match op {
                Op::Put(record) => (record.kind(), record.id(), Some(record.body())),
                Op::Delete(kind, id) => (*kind, id.clone(), None),
            };
            if kind == Kind::Item && body.is_none() {
                delete.execute(params![Kind::RepairedToday.as_str(), id])?;
            }
            if kind == Kind::ProfileBinding && let Some(body) = &body {
                let conflicts: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM records WHERE
                    (kind='profile_binding' AND ((id=?1 AND body<>?2) OR (id<>?1 AND body=?2)))
                    OR (kind='retired_profile' AND id=?2))",
                    params![id, body], |row| row.get(0))?;
                if conflicts { return Err(StoreError::new("The logical profile or directory cannot be rebound.".into())); }
            }
            match &body {
                Some(body) => put.execute(params![kind.as_str(), id, body])?,
                None => delete.execute(params![kind.as_str(), id])?,
            };
            if journaled && !matches!(kind, Kind::Window | Kind::LastClosedWindow | Kind::LittleWindow | Kind::LittleWindowDevice | Kind::DownloadDevice | Kind::LastSelected | Kind::RepairedToday | Kind::FolderState | Kind::SectionState | Kind::HistoryPurge | Kind::HistoryProfile | Kind::WebStoreExtensions | Kind::ProfileDeletion | Kind::ProfileBinding | Kind::RetiredProfile) {
                journal.execute(params![kind.as_str(), id, body])?;
            }
        }
    }
    if journaled && ops.iter().any(|op| matches!(op, Op::Put(Record::Item(_))))
        && tx.query_row("SELECT EXISTS(SELECT 1 FROM records WHERE kind='repaired_today')", [], |row| row.get::<_,bool>(0))?
    {
        let mut view = load(tx)?;
        let deletes = view.prune_today_protection();
        if !deletes.is_empty() { write_ops(tx, &deletes, false)?; }
    }
    Ok(())
}

#[test]
fn local_writes_need_neither_readable_items_nor_sync_tables() {
    let mut db = Connection::open_in_memory().unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db.execute("INSERT INTO records VALUES ('item', 'broken', 'invalid')", []).unwrap();
    let purge = Op::Put(Record::HistoryPurge {
        id: "one".into(), profile: Profile::Default, item: "tab".into(), changed_at: 1,
    });
    write_batch(&mut db, &[purge], 0, None, false).unwrap();
    write_batch(&mut db, &[Op::Delete(Kind::HistoryPurge, "one".into())], 0, None, false).unwrap();
    assert_eq!(db.query_row("SELECT count(*) FROM records", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn a_launch_waits_for_a_short_write_and_then_repairs() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut db = Connection::open(file.path()).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL").unwrap();
    db.execute_batch(SCHEMA).unwrap();
    db.execute_batch(crate::sync::store::SCHEMA).unwrap();
    let mut workspace = Workspace::default();
    let mut ops = workspace.create_space("w", "Home", "home").unwrap();
    ops.extend(workspace.create_tab("w", "https://example.test/").unwrap());
    let id = workspace.selected("w").unwrap().to_owned();
    let mut item = workspace.items[&id].clone();
    item.membership.parent = Some("missing".into());
    ops.push(Op::Put(Record::Item(item)));
    write_batch(&mut db, &ops, 0, None, false).unwrap();
    assert!(load(&db).unwrap().check_tree().is_err());

    let other = Connection::open(file.path()).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    other.execute(
        "UPDATE records SET body = json_set(body, '$.title', 'Meanwhile') WHERE kind = 'item' AND id = ?1",
        [&id],
    ).unwrap();
    db.busy_handler(Some(move |_| other.execute_batch("COMMIT").is_ok())).unwrap();
    let (repaired, _) = repair_at_launch(&mut db).unwrap();
    assert_eq!(repaired.items[&id].title.as_deref(), Some("Meanwhile"));
    repaired.check_tree().unwrap();
    load(&db).unwrap().check_tree().unwrap();
}
