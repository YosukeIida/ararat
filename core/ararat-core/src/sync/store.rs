use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{Item, ItemKind, Kind, Lifecycle, Op, Profile, ProfileId, Record, SidebarTree, Workspace};
use crate::storage::{self, Store};

use super::{
    Result,
    catchup::Staged,
    clock::{Sample, Stamp},
    crypto::{self, Epoch, Sealed},
    invalid,
    merge::{Batch, LogState, persistence::load_state},
    membership::AdmissionTarget,
    pairing::PairingPin,
    pins::{PinStorage, Pins},
    records::{self, Body, Edit, ItemState},
    roster::Roster,
    wire::{self, Clock, Coordinate, Device, Digest, Dot, Group, Head, Header, Key, Log, Verb},
};

mod batches;
mod checkpoint;
mod initial_publish;
pub(super) use initial_publish::{apply_mapping, local_keys, read_backup};
mod rebase;
mod review;
pub use initial_publish::{InitialRole, Publication, PublicationStep};
pub(crate) use rebase::stored_repair;
pub(crate) use review::retry_after_update;
use rebase::{rebase_intents, repair_local, replay};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sync_configuration (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    scope TEXT NOT NULL,
    clock TEXT NOT NULL,
    paused TEXT
);
CREATE TABLE IF NOT EXISTS sync_outbox (
    ordinal INTEGER PRIMARY KEY AUTOINCREMENT,
    intent BLOB NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    name BLOB,
    blob BLOB,
    CHECK ((name IS NULL) = (blob IS NULL))
);
CREATE TABLE IF NOT EXISTS sync_log (
    coordinate BLOB PRIMARY KEY,
    proof BLOB NOT NULL,
    raw BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_anchor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    pins BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_resume (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    body BLOB NOT NULL,
    signature BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_download (
    scope BLOB NOT NULL,
    path TEXT PRIMARY KEY,
    body BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_retired_checkpoint (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    hash BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_checkpoint_release (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    lease BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_checkpoint_retry (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    checkpoint BLOB NOT NULL,
    retry_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_checkpoint_upload (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    target BLOB NOT NULL,
    manifest BLOB NOT NULL,
    chunks BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_checkpoint_progress (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    stage BLOB NOT NULL,
    uploaded INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS sync_frontier (
    kind TEXT NOT NULL, schema INTEGER NOT NULL, id TEXT NOT NULL, state BLOB NOT NULL,
    PRIMARY KEY(kind,schema,id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_log_validation (
    kind TEXT NOT NULL, schema INTEGER NOT NULL, id TEXT NOT NULL, state BLOB NOT NULL,
    PRIMARY KEY(kind,schema,id)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_log_context (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    state BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_fence (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    reason TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_removed (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1)
);
CREATE TRIGGER IF NOT EXISTS sync_clear_removal AFTER DELETE ON sync_fence
BEGIN DELETE FROM sync_removed; END;
CREATE TABLE IF NOT EXISTS sync_time (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    sample BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_clear (
    ordinal INTEGER PRIMARY KEY,
    item TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS sync_clear_cursor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    verified INTEGER NOT NULL,
    staged INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_selected (
    former TEXT PRIMARY KEY,
    page BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_previous_local (
    revision BLOB PRIMARY KEY,
    records BLOB NOT NULL,
    intents BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_pair_anchor (
    rendezvous BLOB PRIMARY KEY,
    device BLOB NOT NULL,
    target BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_initial_publish (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    body BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_initial_edit (
    ordinal INTEGER PRIMARY KEY,
    body BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_local_key (
    kind TEXT NOT NULL,
    id TEXT NOT NULL,
    PRIMARY KEY (kind, id)
) WITHOUT ROWID;
";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Scope {
    group: Group,
    generation: Group,
    base: Digest,
    epoch: u64,
    genesis: Digest,
    device: Device,
}

impl Scope {
    fn new(epoch: &Epoch, device: Device) -> Self {
        Self {
            group: epoch.group(),
            generation: epoch.generation(),
            base: epoch.base(),
            epoch: epoch.epoch(),
            genesis: epoch.genesis_hash(),
            device,
        }
    }

    fn read(db: &Connection) -> Result<Option<Self>> {
        let raw: Option<String> = db
            .query_row(
                "SELECT scope FROM sync_configuration WHERE only_row = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw.map(|raw| serde_json::from_str(&raw)).transpose()?)
    }

    fn check(db: &Connection, epoch: &Epoch) -> Result<Self> {
        let scope = Self::read(db)?.ok_or_else(|| invalid("Sync is disabled"))?;
        if scope != Self::new(epoch, scope.device) {
            return Err(invalid("Workspace sync scope mismatch"));
        }
        if is_fenced(db)? {
            return Err(invalid("This sync incarnation is fenced"));
        }
        let paused: Option<String> =
            db.query_row("SELECT paused FROM sync_configuration", [], |row| {
                row.get(0)
            })?;
        if let Some(message) = paused {
            return Err(crate::storage::StoreError::new(message));
        }
        Ok(scope)
    }
}

pub(super) fn is_fenced(db: &Connection) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM sync_fence)", [], |r| r.get(0))?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriterState {
    Unsealed,
    Sealed,
    Uncertain,
    Accepted,
    Oversized,
    Paused,
    Fenced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewItem {
    pub key: Key,
    pub label: String,
    pub address: Option<String>,
    pub shared_name: Option<String>,
    pub shared_place: Option<String>,
    pub deleted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewGroup {
    pub id: String,
    pub items: Vec<ReviewItem>,
    pub detached: bool,
    pub reason: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pending {
    pub reviews: Vec<ReviewGroup>,
    pub visits_only: bool,
    pub visits_first: bool,
    pub queued: u64,
    pub sealed: u64,
    pub oversized: u64,
    pub blocked: u64,
    pub dependent: u64,
    pub examples: Vec<String>,
    pub first: Option<i64>,
    pub paused: bool,
}

pub(super) fn coordinate(dot: Dot) -> Vec<u8> {
    [
        dot.epoch.to_be_bytes().as_slice(),
        dot.device.as_slice(),
        dot.seq.to_be_bytes().as_slice(),
    ]
    .concat()
}

pub(super) fn stored_dot(key: [u8; 48]) -> Dot {
    Dot {
        epoch: u64::from_be_bytes(key[..8].try_into().unwrap()),
        device: key[8..40].try_into().unwrap(),
        seq: u64::from_be_bytes(key[40..].try_into().unwrap()),
    }
}

fn load_bodies(db: &Connection) -> Result<BTreeMap<Dot, Vec<u8>>> {
    let mut bodies = BTreeMap::new();
    let mut scan = db.prepare_cached("SELECT coordinate, raw FROM sync_log WHERE length(raw) > 0")?;
    let mut rows = scan.query([])?;
    while let Some(row) = rows.next()? {
        let key: [u8; 48] = row.get(0)?;
        let dot = stored_dot(key);
        bodies.insert(dot, row.get(1)?);
    }
    Ok(bodies)
}

fn load_clock(db: &Connection) -> Result<Clock> {
    let raw: String = db.query_row("SELECT clock FROM sync_configuration", [], |row| row.get(0))?;
    Ok(serde_json::from_str(&raw)?)
}

fn save_clock(db: &Connection, clock: Clock) -> Result<()> {
    db.execute(
        "UPDATE sync_configuration SET clock = ?1",
        [serde_json::to_string(&clock)?],
    )?;
    Ok(())
}

fn pending_keys(db: &Connection) -> Result<BTreeSet<Key>> {
    scan_pending(db, |_| Ok(()))
}

fn scan_pending(
    db: &Connection,
    mut visit: impl FnMut(&Edit) -> Result<()>,
) -> Result<BTreeSet<Key>> {
    let mut scan = db.prepare_cached("SELECT intent FROM sync_outbox ORDER BY ordinal")?;
    let mut rows = scan.query([])?;
    let mut keys = initial_publish::local_keys(db)?;
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(0)?;
        for edit in serde_json::from_slice::<Vec<Edit>>(&raw)? {
            visit(&edit)?;
            keys.insert(edit.key);
        }
    }
    Ok(keys)
}

const LOCAL_EDIT: &str = "Local edits changed during sync. Try again.";

fn check_read_pins(tx: &Transaction<'_>, current: &Pins, expected: &Pins, history: Option<Digest>, reason: &str) -> Result<()> {
    if current == expected {
        return Ok(());
    }
    if current.generation > expected.generation &&
        current == &(Pins { generation: current.generation, ..expected.clone() }) {
        if let Some(token) = history {
            tx.execute_batch(HISTORY)?;
            if tx.query_row("SELECT EXISTS(SELECT 1 FROM temp.sync_history
                WHERE token = ?1 AND version = (SELECT data_version FROM pragma_data_version)
                AND latest = (SELECT pins FROM sync_anchor WHERE only_row = 1))", [token], |r| r.get(0))? {
                return Ok(());
            }
        }
        return Err(invalid(LOCAL_EDIT));
    }
    Err(invalid(reason))
}

pub(super) fn sample(db: &Connection) -> Result<Option<Sample>> {
    let raw: Option<Vec<u8>> = db
        .query_row("SELECT sample FROM sync_time", [], |r| r.get(0))
        .optional()?;
    Ok(raw.as_deref().map(serde_json::from_slice).transpose()?)
}

pub(crate) fn import_conflict(
    tx: &Transaction<'_>,
    ops: &[Op],
    platform: Option<&dyn PinStorage>,
    changes_space: bool,
    now: u64,
) -> Result<Option<storage::ImportConflict>> {
    let syncing: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_initial_publish) OR
         (EXISTS(SELECT 1 FROM sync_configuration) AND NOT EXISTS(SELECT 1 FROM sync_removed))",
        [], |row| row.get(0),
    )?;
    if !syncing && !super::replica::installed(tx)? {
        return Ok(None);
    }
    if changes_space {
        return Ok(Some(storage::ImportConflict::Space));
    }
    let before = storage::load(tx)?;
    let mut after = before.clone();
    for op in ops {
        after.apply(op);
    }
    if super::replica::installed(tx)? {
        return super::replica::import_conflict(tx, &before, &after, now);
    }
    let state = load_state(tx)?;
    let (edits, _, _) = capture_edits(tx, ops, platform, &before, &mut after, &state)?;
    let moved = |key: &Key| {
        key.kind == "item" && before.items.get(&key.id).is_some_and(|old| {
            after.items.get(&key.id).is_some_and(|new| old.profile_id != new.profile_id)
        })
    };
    let clock = match Scope::read(tx)? {
        Some(scope) => load_clock(tx)?.advance(Some(state.high_water()), now, scope.device)?,
        None => Clock { millis: now, ..Default::default() },
    };
    let envelope = Log { base: [0; 32], dependencies: state.heads(), clock, operations: Vec::new() };
    let overhead = wire::encode(&envelope.value()).len();
    let mut large = Vec::new();
    for unit in batches::units(&edits, &before)? {
        let Some(root) = unit.iter().map(|&i| &edits[i].key)
            .find(|key| moved(key)) else { continue };
        let mut bytes = 0;
        let mut count = 0;
        for &i in &unit {
            let edit = &edits[i];
            let verb = if edit.after.is_none() {
                Verb::Delete
            } else if edit.before.is_none() && records::entity(&edit.key.kind) {
                Verb::Create
            } else {
                Verb::Put
            };
            let op = edit.operation(verb, clock, edit.before.as_deref())?;
            for field in records::expand(&op, edit.before.as_deref())? {
                count += 1;
                bytes += wire::encode(&field.value()).len();
            }
        }
        if !batches::fits(overhead, bytes, count) {
            large.push(root.id.clone());
        }
    }
    Ok((!large.is_empty()).then_some(storage::ImportConflict::Items(large)))
}

fn local_only(op: &Op) -> bool {
    let kind = match op {
        Op::Put(record) => record.kind(),
        Op::Delete(kind, _) => *kind,
    };
    match kind {
        Kind::Window | Kind::LastClosedWindow | Kind::LittleWindow | Kind::LittleWindowDevice
        | Kind::DownloadDevice | Kind::RepairedToday | Kind::FolderState | Kind::SectionState | Kind::HistoryPurge
        | Kind::HistoryProfile | Kind::WebStoreExtensions | Kind::ProfileDeletion => true,
        Kind::ProfileBinding | Kind::RetiredProfile | Kind::KeyBinding | Kind::Space
        | Kind::Item | Kind::ArchiveAfter | Kind::LastSelected | Kind::Settings
        | Kind::RoutingRule | Kind::RoutingDefault | Kind::ProfileName => false,
    }
}

pub(crate) fn write(
    tx: &Transaction<'_>,
    ops: &[Op],
    storage: Option<&dyn PinStorage>,
) -> Result<()> {
    if super::replica::installed(tx)? {
        if ops.iter().all(local_only) {
            return storage::write_ops(tx, ops, true);
        }
        let before = storage::load(tx)?;
        storage::write_ops(tx, ops, true)?;
        return super::replica::capture(tx, &before, &storage::load(tx)?, storage.and_then(|p| p.clock()));
    }
    write_edits(tx, ops, storage)?;
    if ops.iter().all(local_only) { return Ok(()); }
    prune_clear(tx, storage, None)
}

fn queued_clear(db: &Connection) -> Result<Vec<String>> {
    let mut query = db.prepare_cached("SELECT item FROM sync_clear WHERE ordinal > (SELECT staged FROM sync_clear_cursor)")?;
    Ok(query.query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?)
}

pub(crate) fn waiting_clear(db: &Connection, platform: Option<&dyn PinStorage>) -> Result<HashSet<String>> {
    let ids = queued_clear(db)?;
    if ids.is_empty() || is_fenced(db)? || Scope::read(db)?.is_none() {
        return Ok(HashSet::new());
    }
    Pins::check(db, platform)?;
    Ok(ids.into_iter().collect())
}

fn prune_clear(tx: &Transaction<'_>, platform: Option<&dyn PinStorage>, workspace: Option<&Workspace>) -> Result<()> {
    let waiting = queued_clear(tx)?;
    if waiting.is_empty() { return Ok(()); }
    let view = clear_view(tx, platform, workspace)?;
    let mut remove = tx.prepare_cached("DELETE FROM sync_clear WHERE item = ?1")?;
    for id in waiting {
        if !view.is_archived(&id) {
            remove.execute([id])?;
        }
    }
    Ok(())
}

fn clear_view(tx: &Transaction<'_>, platform: Option<&dyn PinStorage>, workspace: Option<&Workspace>) -> Result<Workspace> {
    let mut view = match workspace {
        Some(view) => view.clone(),
        None => storage::load(tx)?,
    };
    if let Some(reading) = platform.and_then(|p| p.clock())
        && let Some(now) = sample(tx)?.and_then(|s| s.corrected_time(&reading))
    {
        return view.derive_sync_archive(now, &pending_stamps(tx)?).map_err(|e| invalid(&e.0));
    }
    view.repair_tree();
    Ok(view)
}

fn write_edits(tx: &Transaction<'_>, ops: &[Op], storage: Option<&dyn PinStorage>) -> Result<()> {
    let local = ops.iter().all(local_only);
    if local && !tx.query_row("SELECT EXISTS(SELECT 1 FROM uncaptured_edits)", [], |r| r.get::<_, bool>(0))? {
        return storage::write_ops(tx, ops, true);
    }
    if Scope::read(tx)?.is_none() {
        return initial_publish::write_local(tx, ops, storage);
    }
    if is_fenced(tx)? {
        return storage::write_ops(tx, ops, true);
    }
    let (Some(platform), Ok(pins)) = (storage, Pins::check(tx, storage)) else {
        tx.execute_batch("DROP TABLE IF EXISTS temp.sync_checked;
                          INSERT OR IGNORE INTO uncaptured_edits VALUES (1)")?;
        return storage::write_ops(tx, ops, true);
    };
    let recovered = recover_edits(tx, None)?;
    if local {
        storage::write_ops(tx, ops, true)?;
    }
    if (!local && capture(tx, ops, platform)?) || recovered {
        commit_edits(tx, pins, platform, recovered)?;
    }
    Ok(())
}

fn commit_edits(tx: &Transaction<'_>, pins: Pins, platform: &dyn PinStorage, recovered: bool) -> Result<()> {
    if recovered {
        return pins.write(tx, platform);
    }
    let prior = Pins::mirror(tx)?;
    pins.replace(tx, platform, prior.as_deref())?;
    tx.execute("UPDATE temp.sync_history SET latest = (SELECT pins FROM sync_anchor WHERE only_row = 1)
        WHERE latest = ?1 AND version = (SELECT data_version FROM pragma_data_version)", [prior])?;
    Ok(())
}

const JOURNAL_CURSOR: &str = "CREATE TABLE IF NOT EXISTS sync_journal_cursor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    seq INTEGER NOT NULL
)";

fn detached_archive(mut item: records::ItemBody, stamp: u64) -> Result<Vec<u8>> {
    item.state = ItemState::Archived;
    item.archived_at.get_or_insert(stamp);
    if item.membership.parent.is_some() {
        item.membership.previous_parent = item.membership.parent.take();
    }
    Ok(serde_json::to_vec(&item)?)
}

pub(super) const HISTORY: &str = "CREATE TEMP TABLE IF NOT EXISTS sync_history (
    id INTEGER PRIMARY KEY, version INTEGER, token BLOB, latest BLOB
)";

const CHECKED: &str = "CREATE TEMP TABLE IF NOT EXISTS sync_checked (
    id INTEGER PRIMARY KEY, version INTEGER, installed INTEGER, checkpoint BLOB, frontier BLOB
)";

fn recover_edits(tx: &Transaction<'_>, relay_millis: Option<u64>) -> Result<bool> {
    tx.execute_batch(CHECKED)?;
    tx.execute_batch(HISTORY)?;
    if tx.execute(
        "INSERT INTO temp.sync_checked (id, version) VALUES (1, (SELECT data_version FROM pragma_data_version))
         ON CONFLICT(id) DO UPDATE SET version = excluded.version WHERE version <> excluded.version",
        [],
    )? == 0 {
        return Ok(false);
    }
    let uncaptured = tx.execute("DELETE FROM uncaptured_edits", [])? != 0;
    let local = storage::load(tx)?;
    let state = load_state(tx)?;
    let excluded = initial_publish::local_keys(tx)?;
    let replay = replay(tx, &local, &state)?;
    let before = replay.visible_records()?;
    let mut shared_roots = BTreeSet::new();
    for (key, raw) in before
        .iter()
        .filter(|(key, _)| key.kind == "space" && key.schema == 1)
    {
        if let Some(Body::Space(space)) = records::parse(key, raw)? {
            shared_roots.extend([space.pinned, space.today, space.favorites]);
        }
    }
    let after = super::initial::project_archive(&local, Some(&before), &shared_roots)?;
    let retired = |id: &str| {
        let key = Key::v1("profile_deletion", id);
        after.contains_key(&key) && !before.contains_key(&key)
    };
    tx.execute_batch(JOURNAL_CURSOR)?;
    let cursor: Option<i64> = tx
        .query_row("SELECT seq FROM sync_journal_cursor", [], |row| row.get(0))
        .optional()?;
    let mut journal = tx.prepare_cached(
        "SELECT body IS NULL FROM journal WHERE kind = ?1 AND id = ?2 AND seq > ?3 ORDER BY seq DESC LIMIT 1",
    )?;
    let mut edits = Vec::new();
    let mut deletes = Vec::new();
    for key in before
        .keys()
        .chain(after.keys().filter(|key| !before.contains_key(*key)))
    {
        let old = before.get(key);
        let new = after.get(key);
        if key.kind == "key_binding" && !crate::key_bindings::known_command(&key.id) { continue; }
        if old == new || key.schema != 1 || excluded.contains(key) {
            continue;
        }
        if replay.opaque.contains(key) {
            if !uncaptured {
                continue;
            }
            let Some(Op::Delete(kind, id)) = records::deletion(&local, key) else {
                continue;
            };
            let deleted = journal.query_row(params![kind.as_str(), id, cursor.unwrap_or(0)],
                |row| row.get::<_, bool>(0)).optional()?;
            if deleted != Some(new.is_none()) {
                continue;
            }
            let mut edit = Edit::between(key.clone(), old.cloned(), new.cloned())?;
            edit.newer = true;
            edit.generation = replay.generations.get(&edit.entity_key()).copied();
            note_owner_edit(&mut edit);
            edits.push(edit);
            continue;
        }
        let mut previous_item = None;
        if let Some(raw) = old {
            let Some(body) = records::parse(key, raw)? else {
                continue;
            };
            let needs_evidence = match &body {
                Body::DeviceLabel(_) | Body::InitialReady(_) => continue,
                Body::ProfileName(_) | Body::ArchiveAfter(_) => !retired(&key.id),
                Body::Space(_) | Body::RoutingRule(_) => true,
                Body::RoutingDefault(target) => {
                    !matches!(target, records::Target::LittleWindow { profile } if retired(profile))
                }
                Body::Settings(settings) if *settings == Default::default() && new.is_none() => {
                    continue;
                }
                _ => false,
            };
            if let Body::Item(item) = body {
                previous_item = Some(item);
            } else if needs_evidence {
                let Some(Op::Delete(kind, id)) = records::deletion(&local, key) else {
                    continue;
                };
                let evidence = journal
                    .query_row(params![kind.as_str(), id, cursor.unwrap_or(0)], |row| {
                        row.get::<_, bool>(0)
                    })
                    .optional()?;
                if cursor.is_none()
                    && records::materialize(&local, &local, key, body, 0)?.is_empty()
                {
                    if evidence.is_some() {
                        tx.execute(
                            "INSERT OR IGNORE INTO sync_local_key VALUES (?1, ?2)",
                            params![key.kind, key.id],
                        )?;
                    }
                    continue;
                }
                if (cursor.is_some() || new.is_none()) && evidence != Some(new.is_none()) {
                    continue;
                }
            }
        }
        let mut value = new.cloned();
        if let Some(raw) = new {
            let deleted = |profile: &str| after.contains_key(&Key::v1("profile_deletion", profile));
            match records::parse(key, raw)? {
                Some(Body::Space(space)) if old.is_none() && deleted(&space.profile) => continue,
                Some(Body::RoutingRule(rule)) if old.is_none() && deleted(&rule.profile) => {
                    continue;
                }
                Some(Body::Item(item))
                    if !previous_item.is_some_and(|prior| {
                        prior.profile == item.profile && prior.same_placement(&item)
                    }) && !local.is_archived(&key.id)
                        && !item
                            .membership
                            .parent
                            .as_ref()
                            .and_then(|id| local.items.get(id))
                            .is_some_and(|parent| {
                                matches!(
                                    parent.kind,
                                    crate::model::ItemKind::Split { .. }
                                        | crate::model::ItemKind::Folder
                                ) && parent.profile_id == local.items[&key.id].profile_id
                            })
                        && (deleted(&item.profile)
                            || local.item_root(&key.id).is_none_or(|root| {
                                !shared_roots.contains(root)
                                    && !local.spaces.iter().any(|space| space.owns_root(root))
                            })) =>
                {
                    value = Some(detached_archive(
                        item,
                        local.items[&key.id].lifecycle_changed_at,
                    )?);
                    if value.as_ref() == old {
                        continue;
                    }
                }
                _ => {}
            }
        }
        let mut edit = Edit::between(key.clone(), old.cloned(), value)?;
        edit.generation = replay.generations.get(&edit.entity_key()).copied();
        if key.kind == "last_selected" {
            if excluded.contains(&Key::v1("item", &key.id)) {
                continue;
            }
            if let Some(raw) = new {
                let minute: u64 = serde_json::from_slice(raw)?;
                if let Some(old) = old
                    && serde_json::from_slice::<u64>(old)? >= minute
                {
                    continue;
                }
                if let Some(now) = relay_millis {
                    edit.after = Some(serde_json::to_vec(&minute.min(now / 60_000))?);
                } else {
                    edit.stamp = Some(Stamp::Recovered(minute));
                }
            } else if local.items.contains_key(&key.id)
                || !before.contains_key(&Key::v1("item", &key.id))
            {
                continue;
            }
        }
        if new.is_none() {
            deletes.push(edit);
        } else {
            edits.push(edit);
        }
    }
    if deletes.is_empty()
        && !before.keys().any(|key| key.kind == "profile_name")
        && edits.iter().all(|edit| edit.newer || edit.key.kind == "profile_name")
    {
        edits.retain(|edit| edit.newer);
    }
    edits.sort_by_cached_key(|edit| match edit.key.kind.as_str() {
        "profile_name" | "profile_deletion" => (0, 0),
        "space" => (1, 0),
        "item" => (2, local.ancestors(&edit.key.id).count()),
        _ => (3, 0),
    });
    let changed = enqueue(tx, &edits)?;
    Ok(enqueue(tx, &deletes)? || changed)
}

fn record_journal_position(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(JOURNAL_CURSOR)?;
    tx.execute(
        "INSERT OR REPLACE INTO sync_journal_cursor VALUES (1, COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'journal'), 0))",
        [],
    )?;
    Ok(())
}

fn capture(tx: &Transaction<'_>, ops: &[Op], platform: &dyn PinStorage) -> Result<bool> {
    let before = storage::load(tx)?;
    storage::write_ops(tx, ops, true)?;
    let mut after = storage::load(tx)?;
    let state = load_state(tx)?;
    let (edits, corrections, reviewing) = capture_edits(tx, ops, Some(platform), &before, &mut after, &state)?;
    storage::write_ops(tx, &corrections, false)?;
    let changed = enqueue_local(tx, &edits)?;
    if edits.iter().any(|edit| edit.newer) || changed && reviewing {
        let now = state.high_water();
        rebase_intents(tx, &after, &state, now.millis, now)?;
    }
    Ok(changed)
}

fn enqueue_local(tx: &Transaction<'_>, edits: &[Edit]) -> Result<bool> {
    if !edits.is_empty() && visits(edits) && join_visits(tx, edits)? {
        return Ok(true);
    }
    enqueue(tx, edits)
}

fn capture_edits(
    tx: &Transaction<'_>,
    ops: &[Op],
    platform: Option<&dyn PinStorage>,
    before: &Workspace,
    after: &mut Workspace,
    state: &LogState,
) -> Result<(Vec<Edit>, Vec<Op>, bool)> {
    let reading = platform.and_then(PinStorage::clock);
    let corrected = sample(tx)?.and_then(|sample| sample.now(reading.as_ref()?));
    let pinned = |workspace: &Workspace, id: &str| {
        workspace.space_of(id).is_some_and(|space| {
            workspace
                .ancestors(id)
                .any(|ancestor| ancestor.id == space.pinned)
        })
    };
    let stamp: BTreeSet<_> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Put(Record::LastSelected { item, .. }) => Some(item.clone()),
            Op::Put(Record::Item(item))
                if let ItemKind::Tab { url, .. } = &item.kind
                    && (before.items.get(&item.id).is_some_and(
                        |old| matches!(&old.kind, ItemKind::Tab { url: old, .. } if old != url),
                    ) || pinned(after, &item.id) && !pinned(before, &item.id)) =>
            {
                Some(item.id.clone())
            }
            _ => None,
        })
        .collect();
    let corrections: Vec<_> = stamp
        .iter()
        .filter_map(|item| {
            let at = corrected.map(|at| at / 60_000 * 60_000).or_else(|| {
                (!after.last_selected.contains_key(item))
                    .then(|| after.items.get(item).map(|p| p.lifecycle_changed_at))
                    .flatten()
            })?;
            Some(Op::Put(Record::LastSelected {
                item: item.clone(),
                at,
            }))
        })
        .collect();
    for op in &corrections {
        after.apply(op);
    }
    let mut reopened = BTreeMap::new();
    let mut creating = BTreeSet::new();
    let mut opaque = state.opaque_keys();
    let mut reviewing = false;
    let prior_pending = scan_pending(tx, |edit| {
        reviewing |= edit.review.is_some();
        if edit.newer { opaque.insert(edit.key.clone()); }
        if edit.starts_generation() {
            creating.insert(edit.key.clone());
        }
        let key = &edit.key;
        if key.kind != "item"
            || !before.is_archived(&key.id)
            || !after.items.contains_key(&key.id)
            || after.is_archived(&key.id)
            || edit.before.is_some()
                && edit.after.is_some()
                && !edit.fields.iter().any(|field| field == "membership")
        {
            return Ok(());
        }
        if let Some(raw) = &edit.after
            && let Some(Body::Item(item)) = records::parse(key, raw)?
            && item.state == ItemState::Archived
            && item.membership.parent.is_none()
        {
            reopened.insert(key.clone(), item);
        } else {
            reopened.remove(key);
        }
        Ok(())
    })?;
    let local = initial_publish::local_keys(tx)?;
    let original_items = &before.items;
    let mut before = super::initial::project_archive(before, None, &BTreeSet::new())?;
    for (key, archived) in reopened {
        if let Some(raw) = before.get_mut(&key)
            && let Some(Body::Item(mut item)) = records::parse(&key, raw)?
        {
            item.membership = archived.membership;
            item.archived_at = archived.archived_at;
            item.source_today = archived.source_today;
            item.state = ItemState::Archived;
            *raw = serde_json::to_vec(&item)?;
        }
    }
    let mut after = super::initial::project_archive(after, Some(&before), &BTreeSet::new())?;
    before.retain(|key, _| !local.contains(key));
    after.retain(|key, _| !local.contains(key));
    let mut changed = BTreeSet::new();
    changed.extend(
        stamp
            .into_iter()
            .map(|id| Key::v1("last_selected", &id))
            .filter(|key| after.contains_key(key)),
    );
    for key in before.keys().chain(after.keys()) {
        if before.get(key) != after.get(key) {
            changed.insert(key.clone());
            if key.kind == "item"
                && let (Some(old), Some(new)) = (before.get(key), after.get(key))
                && matches!(records::parse(key, old)?, Some(Body::Item(item)) if item.state == ItemState::Archived)
                && matches!(records::parse(key, new)?, Some(Body::Item(item)) if item.state == ItemState::Live)
            {
                let active = Key::v1("last_selected", &key.id);
                if after.contains_key(&active) {
                    changed.insert(active);
                }
            }
        }
    }
    if changed.is_empty() {
        return Ok((Vec::new(), corrections, reviewing));
    }
    let winning = state.affected_rows(&changed)?;
    for key in after.keys().filter(|key| key.kind == "profile_name") {
        if !winning.contains_key(key) && !prior_pending.contains(key) {
            changed.insert(key.clone());
        }
    }
    let mut edits = Vec::new();
    for key in changed {
        if key.kind == "key_binding" && !crate::key_bindings::known_command(&key.id) { continue; }
        let mut old = before.get(&key).cloned();
        let new = after.get(&key).cloned();
        if key.kind == "item"
            && prior_pending.contains(&key)
            && let Some(raw) = &old
            && let Some(Body::Item(item)) = records::parse(&key, raw)?
            && item.membership.parent.is_some()
            && before.contains_key(&Key::v1("profile_deletion", &item.profile))
            && let Some(raw) = &new
            && matches!(records::parse(&key, raw)?, Some(Body::Item(next)) if next.profile != item.profile)
        {
            old = Some(detached_archive(
                item,
                original_items[&key.id].lifecycle_changed_at,
            )?);
        }
        if new.is_none() && !winning.contains_key(&key) && !prior_pending.contains(&key) && !opaque.contains(&key) {
            continue;
        }
        let mut edit = Edit::between(key, old, new)?;
        edit.newer = opaque.contains(&edit.key);
        note_owner_edit(&mut edit);
        if edit.starts_generation() {
            creating.insert(edit.key.clone());
        }
        let entity = edit.entity_key();
        if !creating.contains(&entity) {
            edit.generation = winning.get(&entity).and_then(|e| e.generation);
        }
        if corrected.is_none()
            && edit.key.kind == "last_selected"
            && let Some(raw) = &edit.after
        {
            edit.stamp = Some(Stamp::capture(reading.clone(), raw)?);
        }
        edits.push(edit);
    }
    Ok((edits, corrections, reviewing))
}

fn visible_hold(edit: &Edit) -> bool {
    edit.key.kind != "last_selected" && !visits(std::slice::from_ref(edit))
}

fn note_owner_edit(edit: &mut Edit) {
    if visible_hold(edit) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default().as_millis() as u64;
        edit.owner_millis = Some([now, now]);
    }
}

fn visits(edits: &[Edit]) -> bool {
    edits.iter().all(|edit| match edit.key.kind.as_str() {
        "last_selected" => edit.after.is_some(),
        "item" => edit.fields == ["kind"] && edit.after.as_deref().is_some_and(|raw| {
            matches!(records::parse(&edit.key, raw), Ok(Some(Body::Item(item)))
                if matches!(item.kind, records::ItemBodyKind::Tab { .. }))
        }),
        _ => false,
    })
}

pub(crate) fn separate_visits(tx: &Transaction<'_>) -> Result<()> {
    tx.execute(
        "INSERT OR REPLACE INTO sync_visit_boundary SELECT 1, ordinal FROM sync_outbox ORDER BY ordinal DESC LIMIT 1",
        [],
    )?;
    Ok(())
}

fn separate_visits_after_move(tx: &Transaction<'_>, before: &Workspace, after: &Workspace) -> Result<()> {
    if before.items.iter().any(|(id, old)| after.items.get(id).is_some_and(|new| {
        old.membership.parent != new.membership.parent || old.membership.order != new.membership.order
    })) {
        separate_visits(tx)?;
    }
    Ok(())
}

fn join_visits(tx: &Transaction<'_>, edits: &[Edit]) -> Result<bool> {
    if let Some((ordinal, raw)) = tx.query_row(
            "SELECT ordinal, intent FROM sync_outbox WHERE status = 'queued' AND blob IS NULL
             AND ordinal > COALESCE((SELECT ordinal FROM sync_visit_boundary), 0)
             AND ordinal = (SELECT MAX(ordinal) FROM sync_outbox)", [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Vec<u8>>(1)?)),
        ).optional()?
    {
        let mut batch: Vec<Edit> = serde_json::from_slice(&raw)?;
        if visits(&batch) {
            for edit in edits {
                if let Some(old) = batch.iter_mut().find(|old| old.key == edit.key) {
                    old.after = edit.after.clone();
                    old.stamp = edit.stamp.clone();
                } else {
                    batch.push(edit.clone());
                }
            }
            let combined = serde_json::to_vec(&batch)?;
            if combined.len() <= wire::LOG_LIMIT {
                tx.execute("UPDATE sync_outbox SET intent = ?1 WHERE ordinal = ?2",
                    params![combined, ordinal])?;
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn confirm_intent(tx: &Transaction<'_>, ordinal: i64, dot: Dot) -> Result<()> {
    let raw: Vec<u8> = tx.query_row("DELETE FROM sync_outbox WHERE ordinal = ?1 RETURNING intent",
        [ordinal], |row| row.get(0))?;
    let mut created: BTreeSet<_> = serde_json::from_slice::<Vec<Edit>>(&raw)?
        .into_iter().filter(Edit::starts_generation).map(|edit| edit.key).collect();
    if created.is_empty() { return Ok(()); }
    let mut query = tx.prepare_cached("SELECT ordinal, intent FROM sync_outbox WHERE ordinal > ?1 ORDER BY ordinal")?;
    let mut rows = query.query([ordinal])?;
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(1)?;
        let mut edits: Vec<Edit> = serde_json::from_slice(&raw)?;
        for edit in edits.iter().filter(|edit| edit.starts_generation()) {
            created.remove(&edit.key);
        }
        if created.is_empty() { break; }
        let mut changed = false;
        for edit in &mut edits {
            if !edit.newer && created.contains(&edit.entity_key()) {
                edit.generation = Some(dot.into());
                changed = true;
            }
        }
        if changed {
            tx.execute("UPDATE sync_outbox SET intent = ?1 WHERE ordinal = ?2",
                params![serde_json::to_vec(&edits)?, row.get::<_, i64>(0)?])?;
        }
    }
    Ok(())
}

fn enqueue(tx: &Transaction<'_>, edits: &[Edit]) -> Result<bool> {
    if !edits.is_empty() {
        tx.execute(
            "INSERT INTO sync_outbox (intent) VALUES (?1)",
            [serde_json::to_vec(edits)?],
        )?;
    }
    Ok(!edits.is_empty())
}

impl Store {
    pub(crate) fn sync_pin_pairing(&self, target: AdmissionTarget, rendezvous: Group, device: Device, anchor: Option<PairingPin>) -> Result<()> {
        self.sync_transaction(move |tx| {
            let encoded = wire::encode(&anchor.map_or_else(|| target.value(), |pin| pin.value(target)));
            let prior = tx.query_row(
                "SELECT device, target FROM sync_pair_anchor WHERE rendezvous = ?1",
                [rendezvous], |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
            ).optional()?;
            if let Some((prior_device, prior_target)) = prior {
                if prior_device != device || prior_target != encoded {
                    return Err(invalid("A different lineage is already pinned for this invitation"));
                }
            } else {
                tx.execute("INSERT INTO sync_pair_anchor VALUES (?1, ?2, ?3)", params![rendezvous, device, encoded])?;
            }
            Ok(())
        })
    }

    pub fn sync_paired_pin(&self, device: Device) -> Result<(AdmissionTarget, PairingPin)> {
        self.sync_transaction(move |tx| {
            let raw: Vec<u8> = tx.query_row(
                "SELECT target FROM sync_pair_anchor WHERE device = ?1",
                [device], |row| row.get(0),
            )?;
            let value = wire::decode(&raw, 256)?;
            PairingPin::parse(&value)
        })
    }

    pub fn sync_paired_target(&self, rendezvous: Group, device: Device) -> Result<AdmissionTarget> {
        self.sync_transaction(move |tx| {
            let raw: Vec<u8> = tx.query_row(
                "SELECT target FROM sync_pair_anchor WHERE rendezvous = ?1 AND device = ?2",
                params![rendezvous, device], |row| row.get(0),
            )?;
            let value = wire::decode(&raw, 256)?;
            AdmissionTarget::parse(wire::tuple::<4>(&value).map_or(&value, |a| &a[0]))
        })
    }

    pub fn sync_update_notice(&self) -> Result<bool> {
        self.sync_transaction(|tx| {
            Ok(tx.query_row("SELECT EXISTS(SELECT 1 FROM legacy_sync_notice)", [], |row| row.get(0))?)
        })
    }

    pub fn dismiss_sync_update_notice(&self) -> Result<()> {
        self.sync_transaction(|tx| {
            tx.execute("DELETE FROM legacy_sync_notice", [])?;
            Ok(())
        })
    }

    pub fn sync_enabled(&self) -> bool {
        self.sync_active.load(Ordering::Acquire)
    }

    pub fn sync_record_sample(&self, sample: Sample) -> Result<()> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            if is_fenced(tx)? {
                return Err(invalid("This sync incarnation is fenced"));
            }
            let recovered = recover_edits(tx, None)?;
            let corrected = settle_stamps(tx, &sample)?;
            tx.execute(
                "INSERT OR REPLACE INTO sync_time VALUES (1, ?1)",
                [serde_json::to_vec(&sample)?],
            )?;
            tx.execute("UPDATE temp.sync_checked SET installed = total_changes() + 1
                        WHERE installed = total_changes() - 1", [])?;
            let renewed = refresh_selected(tx, &sample, platform.as_ref())?;
            if corrected || renewed || recovered {
                commit_edits(tx, pins, platform.as_ref(), recovered)?;
            }
            Ok(())
        })
    }

    pub fn sync_archive_view(&self, mut workspace: Workspace) -> Result<Workspace> {
        if !self.sync_enabled() {
            return Ok(workspace);
        }
        let Some(reading) = self.pins.as_ref().and_then(|p| p.clock()) else {
            return Ok(workspace);
        };
        self.sync_transaction(move |tx| {
            if let Some(now) = sample(tx)?.and_then(|sample| sample.corrected_time(&reading)) {
                let pending = pending_stamps(tx)?;
                workspace.last_selected = storage::load(tx)?.last_selected;
                workspace = workspace
                    .derive_sync_archive(now, &pending)
                    .map_err(|e| invalid(&e.0))?;
            }
            Ok(workspace)
        })
    }

    pub fn replica_clear_preview(&self, mut view: Workspace, profile: Option<&Profile>) -> Vec<String> {
        Self::archive_ids(&mut view, &self.waiting_clear(), |view, id| view.archive_visible_in(id, profile))
    }

    pub fn sync_clear_preview(
        &self,
        workspace: Workspace,
        profile: Option<&Profile>,
    ) -> Result<Vec<String>> {
        let mut view = self.sync_archive_view(workspace)?;
        Ok(Self::archive_ids(&mut view, &self.waiting_clear(), |view, id| view.archive_visible_in(id, profile)))
    }

    pub(super) fn archive_ids(view: &mut Workspace, waiting: &HashSet<String>, include: impl Fn(&Workspace, &str) -> bool) -> Vec<String> {
        view.repair_tree();
        let tree = SidebarTree::new(view);
        let mut ids = Vec::new();
        for root in view
            .archive_except(waiting)
            .into_iter()
            .filter(|item| include(view, &item.id))
        {
            ids.push(&root.id);
            ids.extend(
                tree.archived_members(&root.id)
                    .into_iter()
                    .filter(|item| !waiting.contains(&item.id))
                    .map(|item| &item.id),
            );
        }
        let folders = ids.len();
        ids.extend(view.items.values().filter(|item| {
            !waiting.contains(&item.id) && matches!(item.kind, ItemKind::Folder)
                && view.is_archived(&item.id)
                && (!view.item_profile_is_blocked(&item.id) || view.item_profile_is_retired(&item.id))
                && include(view, &item.id)
        }).map(|item| &item.id));
        ids[folders..].sort_unstable();
        let mut seen = HashSet::new();
        ids.into_iter().filter(|id| seen.insert(*id)).cloned().collect()
    }

    pub fn confirm_clear(&self, items: Vec<String>) -> Result<Option<Workspace>> {
        self.advance_clear(Some(items))
    }

    pub fn sync_advance_clear(&self) -> Result<Option<Workspace>> {
        self.advance_clear(None)
    }

    fn advance_clear(&self, listed: Option<Vec<String>>) -> Result<Option<Workspace>> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            let mut confirmed = None;
            if let Some(mut items) = listed {
                let synced = Scope::read(tx)?.is_some();
                let mut view = if synced { clear_view(tx, platform.as_deref(), None)? } else { storage::load(tx)? };
                let archived: HashSet<_> = Self::archive_ids(&mut view, &Default::default(), |_, _| true).into_iter().collect();
                items.retain(|id| archived.contains(id));
                if items.is_empty() {
                    return Ok(None);
                }
                if !synced {
                    let ops = view.delete_archive_ids(items, true);
                    write(tx, &ops, platform.as_deref())?;
                    return Ok(Some(storage::load(tx)?));
                }
                items.sort_unstable();
                confirmed = Some(view);
                tx.execute("INSERT INTO sync_clear_cursor VALUES (1, 0, 0) ON CONFLICT(only_row) DO NOTHING", [])?;
                let mut insert = tx.prepare_cached("INSERT INTO sync_clear (item) VALUES (?1)
                    ON CONFLICT(item) DO UPDATE SET ordinal = (SELECT MAX(ordinal) + 1 FROM sync_clear)
                    WHERE ordinal <= (SELECT staged FROM sync_clear_cursor)")?;
                for item in items {
                    insert.execute([item])?;
                }
            }
            let platform = platform.ok_or_else(|| invalid("Independent sync pins are required"))?;
            let cursor: Option<(i64, i64)> = tx
                .query_row("SELECT verified, staged FROM sync_clear_cursor", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()?;
            let Some((mut verified, staged)) = cursor else {
                return Ok(None);
            };
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            if is_fenced(tx)? {
                return Err(invalid("This sync incarnation is fenced"));
            }
            let state = load_state(tx)?;
            if staged > verified {
                let deleted = deleted_items(&state);
                let mut pending = BTreeSet::new();
                scan_pending(tx, |edit| {
                    if !edit.newer && edit.key.kind == "item" && edit.after.is_none() {
                        pending.insert(edit.key.id.clone());
                    }
                    Ok(())
                })?;
                let mut sent = tx.prepare_cached("SELECT item FROM sync_clear WHERE ordinal > ?1 AND ordinal <= ?2")?;
                for row in sent.query_map([verified, staged], |r| r.get::<_, String>(0))? {
                    let id = row?;
                    if !deleted.contains(&id) && pending.contains(&id) {
                        return Ok(None);
                    }
                }
                verified = staged;
            }
            let mut select = tx.prepare_cached(
                "SELECT ordinal, item FROM sync_clear WHERE ordinal > ?1 ORDER BY ordinal LIMIT 64",
            )?;
            loop {
                let page: Vec<(i64, String)> = select
                    .query_map([verified], |r| Ok((r.get(0)?, r.get(1)?)))?
                    .collect::<std::result::Result<_, _>>()?;
                let Some((last, _)) = page.last() else {
                    tx.execute("DELETE FROM sync_clear", [])?;
                    tx.execute("DELETE FROM sync_clear_cursor", [])?;
                    pins.write(tx, platform.as_ref())?;
                    return Ok(None);
                };
                let local = match &confirmed {
                    Some(view) => view,
                    None => confirmed.insert(clear_view(tx, Some(platform.as_ref()), None)?),
                };
                let mut ids: Vec<_> = page.iter()
                    .filter(|(_, id)| local.is_archived(id))
                    .map(|(_, id)| id.clone()).collect();
                if ids.is_empty() {
                    verified = *last;
                    continue;
                }
                let roots: BTreeSet<_> = ids.iter().filter_map(|id| {
                    local.ancestors(id)
                        .filter(|item| matches!(item.kind, ItemKind::Folder | ItemKind::Split { .. }) && local.is_archived(&item.id))
                        .last()
                }).map(|item| &item.id).collect();
                if !roots.is_empty() {
                    tx.execute("DELETE FROM sync_clear WHERE ordinal <= ?1", [verified])?;
                    let tree = SidebarTree::new(local);
                    let mut claim = tx.prepare_cached(
                        "UPDATE sync_clear SET ordinal = ?1 WHERE item = ?2 AND ordinal > ?3",
                    )?;
                    for root in roots {
                        for item in std::iter::once(&local.items[root]).chain(tree.archived_members(root)) {
                            if local.is_archived(&item.id) && claim.execute(params![verified, item.id, last])? > 0 {
                                ids.push(item.id.clone());
                                verified -= 1;
                            }
                        }
                    }
                }
                let ops = local.archive_delete_ops(&ids);
                tx.execute(
                    "UPDATE sync_clear_cursor SET verified = ?1, staged = ?2",
                    params![verified, last],
                )?;
                write_edits(tx, &ops, Some(platform.as_ref()))?;
                repair_local(tx, &state)?;
                return Ok(Some(storage::load(tx)?));
            }
        })
    }

    pub fn enable_sync(
        &self,
        epoch: &Epoch,
        device: Device,
        genesis: &super::snapshot::Verified,
    ) -> Result<()> {
        if !genesis.is_genesis(epoch) {
            return Err(invalid(
                "Sync activation requires the signed empty genesis snapshot",
            ));
        }
        epoch.key(epoch.revision(), &device)?;
        let scope = Scope::new(epoch, device);
        let pins = Pins {
            group: scope.group,
            epoch: scope.epoch,
            roster_revision: epoch.revision(),
            roster_hash: epoch.roster_tip(),
            base: scope.base,
            heads: Vec::new(),
            device,
            generation: 0,
        };
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            if let Some(current) = Scope::read(tx)? {
                return if current == scope {
                    Pins::check(tx, Some(platform.as_ref())).map(|_| ())
                } else {
                    Err(invalid("Workspace sync scope is already set"))
                };
            }
            let existing = records::project(&storage::load(tx)?)?;
            if existing.keys().any(|key| key.kind != "profile_name") {
                return Err(invalid("Occupied workspaces require initial sync preview"));
            }
            tx.execute(
                "INSERT INTO sync_configuration (only_row, scope, clock) VALUES (1, ?1, ?2)",
                params![
                    serde_json::to_string(&scope)?,
                    serde_json::to_string(&Clock::default())?
                ],
            )?;
            pins.write(tx, platform.as_ref())
        })?;
        self.sync_active.store(true, Ordering::Release);
        Ok(())
    }

    pub fn sync_pending(&self) -> Result<Pending> {
        if self.is_private() {
            return Ok(Pending::default());
        }
        self.sync_transaction(move |tx| {
            let mut pending = tx.query_row(
                "SELECT COUNT(CASE WHEN status = 'queued' THEN 1 END),
                    COUNT(blob), MIN(CASE WHEN status = 'queued' OR blob IS NOT NULL THEN ordinal END),
                    EXISTS(SELECT 1 FROM sync_configuration WHERE paused IS NOT NULL)
                 FROM sync_outbox",
                [],
                |row| Ok(Pending {
                    queued: row.get::<_, i64>(0)? as u64, sealed: row.get::<_, i64>(1)? as u64, first: row.get(2)?,
                    paused: row.get(3)?, ..Default::default()
                }),
            )?;
            let mut query = tx.prepare_cached(
                "SELECT status, intent FROM sync_outbox
                 WHERE status IN ('blocked', 'large', 'dependent', 'review')
                 ORDER BY status <> 'blocked', status = 'dependent', ordinal",
            )?;
            let mut scan = tx.prepare_cached("SELECT intent FROM sync_outbox WHERE status = 'queued' ORDER BY ordinal")?;
            let mut rows = scan.query([])?;
            let mut visits_only = pending.queued > 0;
            let mut visits_first = false;
            while let Some(row) = rows.next()? {
                if !visits(&serde_json::from_slice::<Vec<Edit>>(&row.get::<_, Vec<u8>>(0)?)?) {
                    visits_only = false;
                    break;
                }
                visits_first = true;
            }
            pending.visits_only = visits_only;
            pending.visits_first = visits_first;
            let mut rows = query.query([])?;
            let mut examples: Vec<(Edit, String)> = Vec::new();
            let mut workspace = None;
            let mut shared = None;
            while let Some(row) = rows.next()? {
                let status: String = row.get(0)?;
                let raw = row.get::<_, Vec<u8>>(1)?;
                let mut edits: Vec<Edit> = serde_json::from_slice(&raw)?;
                if status == "review" {
                    if workspace.is_none() { workspace = Some(storage::load(tx)?); }
                    let local = workspace.as_ref().unwrap();
                    if shared.is_none() {
                        let state = load_state(tx)?;
                        shared = Some((rebase::shared_view(local, &state)?, state));
                    }
                    let (view, state) = shared.as_ref().unwrap();
                    pending.reviews.push(review::group(local, view, state, &raw, &edits)?);
                    continue;
                }
                if status == "blocked" {
                    edits.retain(visible_hold);
                }
                let count = edits.len() as u64;
                match status.as_str() {
                    "blocked" => pending.blocked += count,
                    "dependent" => pending.dependent += count,
                    "large" => {
                        pending.oversized += 1;
                        pending.dependent += edits.iter().filter(|e| e.key.kind == "last_selected").count() as u64;
                    }
                    _ => return Err(invalid("Unexpected hold status")),
                }
                let grouped = status == "large" && edits.iter().filter(|edit| edit.key.kind == "item").count() > 1;
                let mut named = false;
                for edit in edits {
                    if examples.len() == 4 {
                        if status != "large" || examples.iter().any(|(_, reason)| reason != "blocked") {
                            break;
                        }
                        examples.pop();
                    }
                    let reason = if status == "large" && edit.key.kind == "last_selected" && named {
                        "dependent"
                    } else if status == "large" && named {
                        continue;
                    } else if grouped {
                        if edit.key.kind == "space" { "rebind" } else { "split" }
                    } else {
                        &status
                    };
                    named = true;
                    examples.push((edit, reason.to_owned()));
                }
            }
            if !examples.is_empty() {
                let workspace = match workspace { Some(ws) => ws, None => storage::load(tx)? };
                for (edit, status) in examples {
                    pending.examples.push(super::initial::review::pending_label(&workspace, &edit, &status)?);
                }
            }
            Ok(pending)
        })
    }

    pub(super) fn cached_read(&self, scope: Digest, path: String) -> Result<Option<Vec<u8>>> {
        self.sync_transaction(move |tx| {
            Ok(tx.query_row("SELECT body FROM sync_download WHERE scope = ?1 AND path = ?2",
                params![scope.as_slice(), path], |row| row.get(0)).optional()?)
        })
    }

    pub(super) fn save_read(&self, scope: Digest, path: String, body: Vec<u8>) -> Result<()> {
        self.sync_transaction(move |tx| {
            tx.execute("INSERT OR REPLACE INTO sync_download VALUES (?1, ?2, ?3)",
                params![scope.as_slice(), path, body])?;
            Ok(())
        })
    }

    pub(super) fn clear_reads(&self, keep: Option<Digest>) -> Result<()> {
        self.sync_transaction(move |tx| {
            tx.execute("DELETE FROM sync_download WHERE scope IS NOT ?1", [keep.as_ref().map(|v| v.as_slice())])?;
            Ok(())
        })
    }

    pub(super) fn verified_tail(&self, epoch: &Epoch, pins: &mut Pins, checkpoint: Digest, replay: bool)
        -> Result<Option<(LogState, BTreeMap<Dot, Vec<u8>>, bool)>> {
        if pins.epoch != epoch.epoch() {
            return Ok(None);
        }
        let scope = Scope::new(epoch, pins.device);
        let mut expected = pins.clone();
        let platform = self.pins.clone();
        let (generation, tail) = self.sync_transaction(move |tx| {
            let current = Pins::check(tx, platform.as_deref())?;
            if is_fenced(tx)?
                || Scope::read(tx)?.as_ref() != Some(&scope) {
                return Err(invalid("Verified state does not match independent pins"));
            }
            expected.generation = expected.generation.max(current.generation);
            check_read_pins(tx, &current, &expected, None, "Verified state does not match independent pins")?;
            let state = load_state(tx)?;
            let raw = load_bodies(tx)?;
            let retired: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_retired_checkpoint WHERE hash = ?1)",
                [checkpoint.as_slice()], |row| row.get(0))?;
            let tail = ((replay || state.checkpoint == Some(checkpoint)) && state.heads() == current.heads)
                .then_some((state, raw, retired));
            Ok((current.generation, tail))
        })?;
        pins.generation = generation;
        Ok(tail)
    }

    pub fn sync_state(&self) -> Result<LogState> {
        self.sync_transaction(|tx| load_state(tx))
    }

    pub fn writer_state(&self) -> Result<Option<WriterState>> {
        if self.is_private() {
            return Ok(None);
        }
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            if Scope::read(tx)?.is_none() {
                return Ok(None);
            }
            if is_fenced(tx)? || Pins::check(tx, platform.as_deref()).is_err() {
                return Ok(Some(WriterState::Fenced));
            }
            let paused: Option<String> =
                tx.query_row("SELECT paused FROM sync_configuration", [], |row| {
                    row.get(0)
                })?;
            if paused.is_some() {
                return Ok(Some(WriterState::Paused));
            }
            let status: Option<String> = tx
                .query_row(
                    "SELECT status FROM sync_outbox WHERE status <> 'review' ORDER BY status IN ('blocked', 'large', 'dependent'), status = 'blocked', ordinal LIMIT 1",
                    [],
                    |row| row.get(0),
                )
                .optional()?;
            match status.as_deref() {
                None => Ok(None),
                Some("queued") => Ok(Some(WriterState::Unsealed)),
                Some("sealed") => Ok(Some(WriterState::Sealed)),
                Some("uncertain") => Ok(Some(WriterState::Uncertain)),
                Some("accepted") => Ok(Some(WriterState::Accepted)),
                Some("large" | "dependent") => Ok(Some(WriterState::Oversized)),
                Some("blocked") => {
                    let mut query = tx.prepare_cached("SELECT intent FROM sync_outbox WHERE status = 'blocked'")?;
                    let mut rows = query.query([])?;
                    while let Some(row) = rows.next()? {
                        let edits: Vec<Edit> = serde_json::from_slice(&row.get::<_, Vec<u8>>(0)?)?;
                        if edits.iter().any(visible_hold) {
                            return Ok(Some(WriterState::Oversized));
                        }
                    }
                    Ok(None)
                }
                _ => Err(invalid("Invalid durable writer state")),
            }
        })
    }

    pub fn independent_pins(&self) -> Result<Option<Pins>> {
        self.pins
            .as_deref()
            .ok_or_else(|| invalid("Independent sync pins are unavailable"))?
            .read()?
            .as_deref()
            .map(Pins::decode)
            .transpose()
    }

    pub fn pause_sync(&self, error: &super::Error) -> Result<()> {
        if error.1 != crate::storage::StoreFailure::Other
            || error.0 == LOCAL_EDIT
            || error.0 == super::transport::SNAPSHOT_CLEANUP
        {
            return Ok(());
        }
        let reason = error.0.clone();
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            let changed = tx.execute(
                "UPDATE sync_configuration SET paused = ?1 WHERE paused IS NOT ?1",
                [&reason],
            )?;
            if changed > 0 {
                pins.write(tx, platform.as_ref())?;
            }
            Ok(())
        })
    }

    pub fn fence_restored_sync(&self) -> Result<()> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            if Scope::read(tx)?.is_none() || is_fenced(tx)? {
                return Ok(());
            }
            let reason = "Restored local workspace";
            if let Some(platform) = platform.as_deref() {
                let mirror = Pins::mirror(tx)?;
                let independent = platform.read()?;
                if let Some(raw) = mirror.filter(|raw| independent.as_ref() == Some(raw)) {
                    return fence(tx, Pins::decode(&raw)?, platform, reason);
                }
            }
            tx.execute("INSERT INTO sync_fence VALUES (1, ?1)", [reason])?;
            Ok(())
        })
    }

    pub fn fence_removed_sync(&self, roster: &Roster, tip: Digest, epoch: u64) -> Result<bool> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        let roster = roster.clone();
        self.sync_transaction(move |tx| {
            let scope = Scope::read(tx)?.ok_or_else(|| invalid("Sync is disabled"))?;
            let independent = platform.read()?;
            let mirror = Pins::mirror(tx)?;
            let restored = independent != mirror;
            let raw = independent.as_deref().or(mirror.as_deref())
                .ok_or_else(|| invalid("Workspace has no matching independent writer anchor"))?;
            let pins = Pins::decode(raw)?;
            let latest = roster.tip();
            if pins.group != scope.group || roster.group != scope.group
                || roster.generation != scope.generation
                || roster.revisions[0].hash != scope.genesis
                || roster.revision(pins.roster_revision)?.hash != pins.roster_hash
                || latest.hash != tip
                || latest.epoch != epoch
            {
                return Err(invalid("Bootstrap does not extend the pinned roster"));
            }
            if latest.members.contains_key(&pins.device) {
                if restored {
                    return Err(invalid("Independent sync pins fence this incarnation"));
                }
                return Ok(false);
            }
            tx.execute("INSERT OR IGNORE INTO sync_removed VALUES (1)", [])?;
            if restored {
                tx.execute("INSERT OR IGNORE INTO sync_fence VALUES (1, 'Restored local workspace')", [])?;
            } else if !is_fenced(tx)? {
                fence(
                    tx,
                    pins,
                    platform.as_ref(),
                    "Signed roster no longer admits this device",
                )?;
            }
            Ok(true)
        })
    }

    pub fn prepare_sync_profiles(
        &self,
        staged: Staged,
        reenrollment: bool,
        allocate: impl FnOnce(u64, Vec<String>, Vec<String>) -> Result<Vec<String>>,
    ) -> Result<Staged> {
        let (mut staged, missing, registered, existing) = self.sync_transaction(move |tx| {
            let local = storage::load(tx)?;
            let excluded = if reenrollment || staged.confirmed_recovery {
                initial_publish::local_keys(tx)?
            } else {
                pending_keys(tx)?
            };
            let (missing, existing) = sync_profiles(&staged.state, &local, &excluded)?;
            Ok((staged, missing, registered_directories(&local), existing))
        })?;
        if !missing.is_empty() || !existing.is_empty() {
            let names = allocate(missing.len() as u64, registered, existing)?;
            if names.len() != missing.len() {
                return Err(invalid("Could not prepare every new profile"));
            }
            staged.directories = missing.into_iter().zip(names).collect();
        }
        Ok(staged)
    }

    pub fn install_reenrollment(
        &self,
        epoch: std::sync::Arc<Epoch>,
        staged: Staged,
        device: Device,
        approval: Digest,
    ) -> Result<Workspace> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let previous = Scope::read(tx)?.ok_or_else(|| invalid("Sync is disabled"))?;
            let raw = platform
                .read()?
                .ok_or_else(|| invalid("Fresh recovery requires explicit unpinned activation"))?;
            let mut pins = Pins::decode(&raw)?;
            if !is_fenced(tx)? && Pins::check(tx, Some(platform.as_ref())).is_ok() {
                return Err(invalid("Re-enrollment requires a fenced incarnation"));
            }
            if staged.pins != pins
                || previous.device != pins.device
                || previous.genesis != epoch.genesis_hash()
                || previous.generation != epoch.generation()
                || staged.roster != epoch.roster_tip()
                || !epoch
                    .roster()
                    .permits_reenrollment(pins.device, device, approval)
            {
                return Err(invalid(
                    "The signed transition does not replace the confirmed writer",
                ));
            }
            let local = replace_local_cut(tx, &staged, approval)?;
            repair_local(tx, &staged.state)?;
            tx.execute_batch("DELETE FROM sync_fence; DELETE FROM sync_time;")?;
            install_cut(tx, &staged, &epoch, device)?;
            save_clock(tx, staged.state.high_water())?;
            let workspace = installed_workspace(tx, &local, &staged.state, storage::load(tx)?)?;
            prune_clear(tx, Some(platform.as_ref()), Some(&workspace))?;
            pins.device = device;
            pins.epoch = epoch.epoch();
            pins.base = epoch.base();
            pins.roster_hash = epoch.roster_tip();
            pins.roster_revision = epoch.revision();
            pins.heads = staged.state.heads();
            pins.replace(tx, platform.as_ref(), Some(&raw))?;
            Ok(workspace)
        })
    }

    pub fn install_sync(
        &self,
        epoch: std::sync::Arc<Epoch>,
        staged: Staged,
        relay_millis: u64,
    ) -> Result<Workspace> {
        self.install(epoch, staged, relay_millis, false)?
            .ok_or_else(|| invalid("Missing installed workspace"))
    }

    pub fn install_sync_if_changed(
        &self,
        epoch: std::sync::Arc<Epoch>,
        staged: Staged,
        relay_millis: u64,
    ) -> Result<Option<Workspace>> {
        self.install(epoch, staged, relay_millis, true)
    }

    fn install(
        &self,
        epoch: std::sync::Arc<Epoch>,
        staged: Staged,
        relay_millis: u64,
        skip_idle: bool,
    ) -> Result<Option<Workspace>> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let previous = Scope::read(tx)?.ok_or_else(|| invalid("Sync is disabled"))?;
            let mut pins = Pins::check(tx, Some(platform.as_ref()))?;
            if is_fenced(tx)? || staged.roster != epoch.roster_tip() ||
                previous.device != pins.device || previous.group != epoch.group() ||
                previous.genesis != epoch.genesis_hash() || previous.generation != epoch.generation() {
                return Err(invalid("Frozen target no longer matches the durable writer"));
            }
            check_read_pins(tx, &pins, &staged.pins, staged.history, "Frozen target no longer matches the durable writer")?;
            if epoch.latest_key(&previous.device).is_err() {
                fence(tx, pins, platform.as_ref(), "Signed roster no longer admits this device")?;
                return Ok(Err(invalid("Signed roster no longer admits this device")));
            }
            tx.execute_batch(CHECKED)?;
            if skip_idle && !staged.confirmed_recovery && !staged.retired && staged.directories.is_empty()
                && previous.epoch == epoch.epoch() && pins.roster_hash == staged.roster
                && pins.heads == staged.checkpoint_cutoff && pins.heads == staged.state.heads()
                && tx.query_row("SELECT EXISTS(SELECT 1 FROM temp.sync_checked
                    WHERE version = (SELECT data_version FROM pragma_data_version)
                    AND installed = total_changes() AND checkpoint = ?1 AND frontier = ?2)",
                    params![staged.checkpoint, staged.checkpoint_frontier], |r| r.get::<_, bool>(0))?
            {
                let clock = load_clock(tx)?.advance(Some(staged.state.high_water()), relay_millis, previous.device)?;
                clock.advance(None, relay_millis, previous.device)?;
                save_clock(tx, clock)?;
                pins.write(tx, platform.as_ref())?;
                tx.execute("UPDATE temp.sync_checked SET installed = total_changes() + 1", [])?;
                return Ok(Ok(None));
            }
            if pins.heads == staged.checkpoint_cutoff &&
                load_state(tx)?.frontier_digest() != staged.checkpoint_frontier {
                return Err(invalid("Signed checkpoint disagrees with the locally verified cut"));
            }
            let pending: Option<(i64, Vec<u8>)> = tx.query_row(
                "SELECT ordinal, blob FROM sync_outbox WHERE blob IS NOT NULL ORDER BY ordinal LIMIT 1",
                [], |r| Ok((r.get(0)?, r.get(1)?)),
            ).optional()?;
            let end = staged.old_cutoff.iter().find(|head| head.dot.device == previous.device);
            let mut known_own = pins.heads.iter().find(|head| head.dot.device == previous.device)
                .map_or(0, |head| head.dot.seq);
            let mut confirmed = None;
            if !staged.confirmed_recovery && let Some((ordinal, raw)) = pending {
                let attempt = Sealed::stored(raw)?;
                let Coordinate::Log(seq) = attempt.header.coordinate else { return Err(invalid("Invalid durable outbox coordinate")); };
                let dot = Dot { epoch: attempt.header.epoch, device: previous.device, seq };
                let accepted = (dot.epoch == previous.epoch && end.is_some_and(|h| h.dot.seq >= seq))
                    .then(|| staged.links.get(&dot).copied()).flatten();
                if let Some(accepted) = accepted {
                    if accepted != attempt.chain {
                        fence(tx, pins, platform.as_ref(), "Verified stream contradicts sealed bytes")?;
                        return Ok(Err(invalid("Verified stream contradicts sealed bytes")));
                    }
                    confirmed = Some((ordinal, dot));
                    known_own = seq;
                } else if end.is_some_and(|h| h.dot.seq >= seq) {
                    return Err(invalid("Missing signed evidence for the uncertain append"));
                } else if dot.epoch != epoch.epoch() || attempt.header.checkpoint != Some(staged.checkpoint) {
                    if end.map_or(0, |h| h.dot.seq) != seq - 1 || end.map(|h| h.digest) != attempt.header.previous {
                        return Err(invalid("New checkpoint does not prove absence of the uncertain append"));
                    }
                    tx.execute("UPDATE sync_outbox SET status = 'queued', name = NULL, blob = NULL WHERE ordinal = ?1", [ordinal])?;
                }
            }
            if !staged.confirmed_recovery && end.is_some_and(|head| head.dot.seq > known_own) {
                fence(tx, pins, platform.as_ref(), "Verified stream contains an unexpected own append")?;
                return Ok(Err(invalid("Verified stream contains an unexpected own append")));
            }
            if !staged.confirmed_recovery {
                recover_edits(tx, Some(relay_millis))?;
            }
            if let Some((ordinal, dot)) = confirmed {
                confirm_intent(tx, ordinal, dot)?;
            }
            let state = &staged.state;
            let clock = if previous.epoch == epoch.epoch() { load_clock(tx)? } else { state.high_water() };
            let clock = clock.advance(Some(state.high_water()), relay_millis, previous.device)?;
            let mut stable = false;
            let local = if staged.confirmed_recovery {
                replace_local_cut(tx, &staged, staged.roster)?
            } else {
                let mut local = storage::load(tx)?;
                let pending = pending_keys(tx)?;
                stable = pending.is_empty() && staged.directories.is_empty() && !staged.retired;
                bind_profiles(tx, &staged, &mut local, &pending)?;
                storage::write_ops(tx, &state.materialization(&local, &local, &pending)?, false)?;
                rebase_intents(tx, &local, state, relay_millis, clock.advance(None, relay_millis, previous.device)?)?;
                local
            };
            repair_local(tx, state)?;
            install_cut(tx, &staged, &epoch, previous.device)?;
            save_clock(tx, clock)?;
            let workspace = if staged.confirmed_recovery {
                storage::load(tx)?
            } else {
                restore_selected(tx, &local, state, platform.as_ref(), relay_millis)?
            };
            let workspace = installed_workspace(tx, &local, state, workspace)?;
            prune_clear(tx, Some(platform.as_ref()), Some(&workspace))?;
            separate_visits_after_move(tx, &local, &workspace)?;
            pins.epoch = epoch.epoch();
            pins.base = epoch.base();
            pins.roster_hash = epoch.roster_tip();
            pins.roster_revision = epoch.revision();
            pins.heads = state.heads();
            pins.write(tx, platform.as_ref())?;
            if stable && local == workspace && tx.query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM sync_outbox)
                    AND NOT EXISTS(SELECT 1 FROM sync_clear_cursor)
                    AND NOT EXISTS(SELECT 1 FROM sync_selected)", [], |r| r.get::<_, bool>(0))?
            {
                tx.execute("UPDATE temp.sync_checked SET installed = total_changes() + 1,
                            checkpoint = ?1, frontier = ?2", params![staged.checkpoint, state.frontier_digest()])?;
            }
            Ok(Ok(Some(workspace)))
        })?
    }

    pub fn sync_mark_sent(&self, name: Digest) -> Result<()> {
        self.transition_send(name, "uncertain")
    }

    pub fn sync_mark_acknowledged(&self, name: Digest) -> Result<()> {
        self.transition_send(name, "accepted")
    }

    fn transition_send(&self, name: Digest, status: &'static str) -> Result<()> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            let changed = tx.execute(
                "UPDATE sync_outbox SET status = ?1 WHERE name = ?2 AND
                 ordinal = (SELECT MIN(ordinal) FROM sync_outbox WHERE status IN ('queued', 'sealed', 'uncertain', 'accepted')) AND
                 (status = 'uncertain' OR (?1 = 'uncertain' AND status = 'sealed'))
                 AND NOT EXISTS (SELECT 1 FROM sync_configuration WHERE paused IS NOT NULL)
                 AND NOT EXISTS (SELECT 1 FROM sync_fence)",
                params![status, name],
            )?;
            if changed == 0 {
                return Err(invalid("Send state does not match the sealed outbox"));
            }
            pins.write(tx, platform.as_ref())
        })
    }

    pub fn seal_sync(
        &self,
        epoch: std::sync::Arc<Epoch>,
        seed: zeroize::Zeroizing<[u8; 32]>,
        relay_millis: u64,
    ) -> Result<Option<Sealed>> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let scope = Scope::check(tx, &epoch)?;
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            if epoch.roster_revision(&pins.roster_hash) != Some(pins.roster_revision) {
                return Err(invalid("Writer roster is behind its independent pin"));
            }
            if crypto::digest(&crypto::public_key(&seed)) != scope.device {
                return Err(invalid("Sync writer key mismatch"));
            }
            let edited_hold: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_outbox WHERE status = 'queued' AND ordinal >
                 (SELECT MIN(ordinal) FROM sync_outbox WHERE status IN ('large', 'dependent','review')))
                 AND NOT EXISTS(SELECT 1 FROM sync_outbox WHERE blob IS NOT NULL)",
                [], |row| row.get(0),
            )?;
            if edited_hold {
                let state = load_state(tx)?;
                let clock = load_clock(tx)?.advance(Some(state.high_water()), relay_millis, scope.device)?;
                rebase_intents(tx, &storage::load(tx)?, &state, relay_millis, clock)?;
                repair_local(tx, &state)?;
            }
            let mut changed = edited_hold;
            'candidate: loop {
                let pending = tx
                    .query_row(
                        "SELECT ordinal, intent, name, blob FROM sync_outbox WHERE status IN ('queued', 'sealed', 'uncertain', 'accepted') ORDER BY ordinal LIMIT 1",
                        [],
                        |row| {
                            Ok((
                                row.get::<_, i64>(0)?,
                                row.get::<_, Vec<u8>>(1)?,
                                row.get::<_, Option<Vec<u8>>>(2)?,
                                row.get::<_, Option<Vec<u8>>>(3)?,
                            ))
                        },
                    )
                    .optional()?;
                let Some((ordinal, intent, name, blob)) = pending else {
                    if changed { pins.write(tx, platform.as_ref())?; }
                    return Ok(None);
                };
                if let (Some(name), Some(raw)) = (name, blob) {
                    let opened = epoch.open(
                        &raw,
                        &name
                            .try_into()
                            .map_err(|_| invalid("Invalid outbox object name"))?,
                    )?;
                    return Ok(Some(Sealed {
                        header: opened.header,
                        chain: opened.chain,
                        raw,
                    }));
                }
                let state = load_state(tx)?;
                let clock =
                    load_clock(tx)?.advance(Some(state.high_water()), relay_millis, scope.device)?;
                if clock.millis > relay_millis.saturating_add(5 * 60_000) {
                    return Err(invalid("Local sync clock is ahead of relay time"));
                }
                let entries = state.winning();
                let mut operations = Vec::new();
                let opaque = state.opaque_keys();
                let edits = serde_json::from_slice::<Vec<Edit>>(&intent)?;
                if edits.iter().any(|edit| {
                    opaque.contains(&edit.key) || edit.generation.is_some()
                        && edit.generation != entries.get(&edit.entity_key()).and_then(|entry| entry.generation)
                }) {
                    rebase_intents(tx, &storage::load(tx)?, &state, relay_millis, clock)?;
                    pins.write(tx, platform.as_ref())?;
                    return Ok(None);
                }
                let mut lengths = Vec::new();
                for mut edit in edits.iter().cloned() {
                    match edit.stamp.take() {
                        Some(Stamp::Captured(_)) => return Err(invalid("Waiting for a fresh relay clock sample")),
                        Some(Stamp::Recovered(local)) => {
                            edit.after = Some(serde_json::to_vec(&local.min(relay_millis / 60_000))?);
                        }
                        None => {}
                    }
                    let current = entries
                        .get(&edit.key)
                        .and_then(|entry| entry.operation.body.as_deref());
                    let verb = match (
                        edit.after.is_some(),
                        entries.get(&edit.key).map(|entry| entry.operation.verb),
                    ) {
                        (false, _) => Verb::Delete,
                        (true, None)
                            if records::entity(&edit.key.kind)
                                || edit.key.kind == "profile_deletion" =>
                        {
                            Verb::Create
                        }
                        (true, Some(Verb::Delete))
                            if records::entity(&edit.key.kind) && edit.before.is_none() =>
                        {
                            Verb::Restore
                        }
                        (true, Some(Verb::Delete)) if records::entity(&edit.key.kind) => {
                            return Err(invalid("Pending edit's entity was deleted"));
                        }
                        _ => Verb::Put,
                    };
                    let op = match edit.checked_operation(verb, clock, current) {
                        Ok(op) => op,
                        Err(records::ApplyError::Invalid(error)) => return Err(error),
                        Err(records::ApplyError::Conflict(key, _)) => {
                            review::hold(tx, &storage::load(tx)?, &state, ordinal, key)?;
                            changed = true;
                            continue 'candidate;
                        }
                    };
                    let fields = records::expand(&op, current)?;
                    lengths.push(fields.len());
                    operations.extend(fields);
                }
                let mut log = Log {
                    base: state.basis(&epoch),
                    dependencies: state.heads(),
                    clock,
                    operations,
                };
                let mut payload = wire::encode(&log.value());
                if payload.len() > wire::LOG_LIMIT - 4 {
                    if !batches::cut(tx, ordinal, &edits, &lengths, &mut log, &state)? {
                        rebase_intents(tx, &storage::load(tx)?, &state, relay_millis, clock)?;
                        repair_local(tx, &state)?;
                        pins.write(tx, platform.as_ref())?;
                        return Ok(None);
                    }
                    payload = wire::encode(&log.value());
                }
                let previous = state.head(&scope.device);
                let seq = previous
                    .map_or(Some(1), |head| head.dot.seq.checked_add(1))
                    .ok_or_else(|| invalid("Log sequence overflow"))?;
                let tag = Dot {
                    epoch: scope.epoch,
                    device: scope.device,
                    seq,
                };
                state.validate(
                    &epoch,
                    &Batch {
                        head: Head {
                            dot: tag,
                            digest: [0; 32],
                        },
                        log,
                    },
                )?;
                let sealed = epoch.seal(
                    Header {
                        group: scope.group,
                        epoch: scope.epoch,
                        device: scope.device,
                        coordinate: Coordinate::Log(seq),
                        previous: previous.map(|head| head.digest),
                        revision: epoch.revision(),
                        name: [0; 32],
                        checkpoint: Some(state.basis(&epoch)),
                        guard: None,
                    },
                    &payload,
                    &seed,
                )?;
                tx.execute(
                    "UPDATE sync_outbox SET status = 'sealed', name = ?1, blob = ?2 WHERE ordinal = ?3",
                    params![sealed.header.name, sealed.raw, ordinal],
                )?;
                save_clock(tx, clock)?;
                pins.write(tx, platform.as_ref())?;
                return Ok(Some(sealed));
            }
        })
    }

    pub fn receive_sync(
        &self,
        epoch: std::sync::Arc<Epoch>,
        expected_name: Digest,
        raw: Vec<u8>,
        relay_millis: u64,
    ) -> Result<Workspace> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let scope = Scope::check(tx, &epoch)?;
            let mut pins = Pins::check(tx, Some(platform.as_ref()))?;
            if epoch.roster_revision(&pins.roster_hash) != Some(pins.roster_revision) {
                return Err(invalid("Read roster is behind its independent pin"));
            }
            let opened = match epoch.open(&raw, &expected_name) {
                Err(error) if error.0 == "Unsupported sync envelope version" => {
                    tx.execute("UPDATE sync_configuration SET paused = ?1", [&error.0])?;
                    pins.write(tx, platform.as_ref())?;
                    return Ok(Err(error));
                }
                other => other?,
            };
            let mut state = load_state(tx)?;
            let local = storage::load(tx)?;
            let Some((batch, changed)) = state.admit_with_bound(&epoch, opened, Some(relay_millis))? else { return Ok(Ok(local)); };
            recover_edits(tx, Some(relay_millis))?;
            if batch.head.dot.device == scope.device {
                let expected: Option<(i64, Vec<u8>)> = tx.query_row(
                    "SELECT ordinal, blob FROM sync_outbox WHERE status IN ('sealed', 'uncertain', 'accepted') ORDER BY ordinal LIMIT 1", [],
                    |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
                if let Some((ordinal, _)) = expected.filter(|(_, blob)| *blob == raw) {
                    confirm_intent(tx, ordinal, batch.head.dot)?;
                } else {
                    return Err(invalid("Own verified log differs from the sealed outbox"));
                }
            }
            state.save_receipt(tx, batch.head.dot, &changed, &raw)?;
            let clock = load_clock(tx)?.advance(Some(batch.log.clock), relay_millis, scope.device)?;
            save_clock(tx, clock)?;
            let mut reviewing = false;
            let pending = scan_pending(tx, |edit| {
                reviewing |= edit.review.is_some();
                Ok(())
            })?;
            storage::write_ops(tx, &state.materialization(&local, &local, &pending)?, false)?;
            if reviewing || !pending.is_disjoint(&state.opaque_keys()) {
                rebase_intents(tx, &local, &state, relay_millis, clock)?;
            }
            repair_local(tx, &state)?;
            let workspace = installed_workspace(tx, &local, &state, storage::load(tx)?)?;
            prune_clear(tx, Some(platform.as_ref()), Some(&workspace))?;
            separate_visits_after_move(tx, &local, &workspace)?;
            record_journal_position(tx)?;
            pins.heads = state.heads();
            pins.roster_revision = epoch.revision();
            pins.roster_hash = epoch.roster_tip();
            pins.write(tx, platform.as_ref())?;
            Ok(Ok(workspace))
        })?
    }
}

pub(super) fn pending_stamps(db: &Connection) -> Result<BTreeSet<String>> {
    let mut query = db.prepare_cached(
        "SELECT intent FROM sync_outbox WHERE blob IS NULL ORDER BY ordinal",
    )?;
    let mut rows = query.query([])?;
    let mut pending = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(0)?;
        for edit in serde_json::from_slice::<Vec<Edit>>(&raw)? {
            if edit.stamp.is_some() {
                pending.insert(edit.key.id);
            }
        }
    }
    Ok(pending)
}

fn settle_stamps(tx: &Transaction<'_>, sample: &Sample) -> Result<bool> {
    let mut scan = tx.prepare_cached(
        "SELECT ordinal, intent FROM sync_outbox WHERE blob IS NULL ORDER BY ordinal",
    )?;
    let mut rows = scan.query([])?;
    let mut updates = Vec::new();
    let mut ops = Vec::new();
    while let Some(row) = rows.next()? {
        let (ordinal, raw): (i64, Vec<u8>) = (row.get(0)?, row.get(1)?);
        let mut edits: Vec<Edit> = serde_json::from_slice(&raw)?;
        let mut changed = false;
        for edit in &mut edits {
            if let Some(stamp) = edit.stamp.take() {
                let minute = match stamp {
                    Stamp::Captured(reading) => sample.captured_minute(Some(&reading)),
                    Stamp::Recovered(local) => local.min(sample.relay_millis / 60_000),
                };
                edit.after = Some(serde_json::to_vec(&minute)?);
                ops.push(Op::Put(Record::LastSelected {
                    item: edit.key.id.clone(),
                    at: minute * 60_000,
                }));
                changed = true;
            }
        }
        if changed {
            updates.push((ordinal, serde_json::to_vec(&edits)?));
        }
    }
    for (ordinal, raw) in &updates {
        tx.execute(
            "UPDATE sync_outbox SET intent = ?1 WHERE ordinal = ?2",
            params![raw, ordinal],
        )?;
    }
    storage::write_ops(tx, &ops, false)?;
    Ok(!updates.is_empty())
}

fn refresh_selected(
    tx: &Transaction<'_>,
    sample: &Sample,
    platform: &dyn PinStorage,
) -> Result<bool> {
    let mut workspace = storage::load(tx)?;
    let roots: BTreeSet<_> = workspace
        .windows
        .values()
        .filter_map(|window| window.selected.as_ref())
        .map(|id| workspace.outermost_split(id).unwrap_or_else(|| id.clone()))
        .collect();
    let mut ops = Vec::new();
    for id in roots {
        let mut candidates = vec![id.clone()];
        candidates.extend(
            workspace
                .outline_entries(&id)
                .into_iter()
                .map(|(_, item, _)| item.id.clone()),
        );
        if candidates
            .iter()
            .filter(|id| {
                workspace
                    .items
                    .get(*id)
                    .is_some_and(|item| matches!(item.kind, ItemKind::Tab { .. }))
            })
            .any(|id| {
                workspace
                    .last_selected
                    .get(id)
                    .is_none_or(|last| sample.relay_millis.saturating_sub(*last) >= 5 * 60_000)
            })
        {
            ops.extend(workspace.stamp_selection(&id, sample.relay_millis));
        }
    }
    if ops.is_empty() {
        return Ok(false);
    }
    capture(tx, &ops, platform)
}

fn fence(tx: &Transaction<'_>, pins: Pins, platform: &dyn PinStorage, reason: &str) -> Result<()> {
    tx.execute("INSERT OR REPLACE INTO sync_fence VALUES (1, ?1)", [reason])?;
    pins.write(tx, platform)
}

pub(super) fn registered_directories(local: &Workspace) -> Vec<String> {
    local
        .profile_bindings
        .keys()
        .chain(local.profile_names.keys())
        .chain(local.profile_deletions.keys())
        .cloned()
        .collect()
}

pub(super) fn sync_profiles(
    state: &super::merge::State,
    local: &Workspace,
    excluded: &BTreeSet<Key>,
) -> Result<(Vec<ProfileId>, Vec<String>)> {
    let winners = state.winning();
    let mut missing = Vec::new();
    let mut existing = Vec::new();
    for (key, entry) in winners {
        if key.schema != 1
            || key.kind != "profile_name"
            || entry.operation.body.is_none()
            || excluded.contains(key)
        {
            continue;
        }
        let deletion = Key::v1("profile_deletion", &key.id);
        let id = ProfileId(wire::unhex(&key.id)?);
        if winners.contains_key(&deletion)
            || excluded.contains(&deletion)
            || local.retired_profiles.contains(&id)
        {
            continue;
        }
        match local.bound_directory(id) {
            None => missing.push(id),
            Some(name)
                if name.starts_with("Sync-") && !local.profile_deletions.contains_key(name) =>
            {
                existing.push(name.to_owned())
            }
            _ => {}
        }
    }
    Ok((missing, existing))
}

fn bind_profiles(
    tx: &Transaction<'_>,
    staged: &Staged,
    local: &mut Workspace,
    excluded: &BTreeSet<Key>,
) -> Result<()> {
    if !staged
        .directories
        .keys()
        .copied()
        .eq(sync_profiles(&staged.state, local, excluded)?.0)
    {
        return Err(invalid("The profiles changed during sync. Try again."));
    }
    bind_directories(tx, &staged.directories, local)
}

pub(super) fn bind_directories(
    tx: &Transaction<'_>,
    directories: &BTreeMap<ProfileId, String>,
    local: &mut Workspace,
) -> Result<()> {
    if directories.is_empty() {
        return Ok(());
    }
    let mut registered = registered_directories(local);
    let mut ops = Vec::new();
    for (&profile_id, directory) in directories {
        if !directory.starts_with("Sync-")
            || !Profile::regular_directory(directory)
            || registered
                .iter()
                .any(|name| name.eq_ignore_ascii_case(directory))
        {
            return Err(invalid(
                "The new profile directory is already in use or invalid.",
            ));
        }
        registered.push(directory.clone());
        let op = Op::Put(Record::ProfileBinding {
            directory: directory.clone(),
            profile_id,
        });
        local.apply(&op);
        ops.push(op);
    }
    storage::write_ops(tx, &ops, false)
}

fn deleted_items(state: &super::merge::State) -> BTreeSet<String> {
    let opaque = state.opaque_keys();
    state.winning().iter().filter_map(|(key, entry)| {
        (key.schema == 1 && key.kind == "item" && entry.operation.verb == Verb::Delete
            && !opaque.contains(key)).then(|| key.id.clone())
    }).collect()
}

fn installed_workspace(tx: &Transaction<'_>, before: &Workspace, state: &LogState, mut after: Workspace) -> Result<Workspace> {
    cleanup_removed_items(tx, before, state, &pending_keys(tx)?, &mut after)?;
    Ok(after)
}

pub(super) fn cleanup_removed_items(
    tx: &Transaction<'_>,
    before: &Workspace,
    state: &super::merge::State,
    pending: &BTreeSet<Key>,
    after: &mut Workspace,
) -> Result<()> {
    let mut removed: Vec<_> = before.items.values()
        .filter(|item| (matches!(item.kind, ItemKind::Tab { .. }) || before.folder_collapsed.contains_key(&item.id))
            && !after.items.contains_key(&item.id))
        .map(|item| item.id.clone()).collect();
    if removed.is_empty() { return Ok(()); }
    let deleted = deleted_items(state);
    removed.retain(|id| deleted.contains(id) && !pending.contains(&Key::v1("item", id)));
    let ops: Vec<_> = before.archive_delete_ops(&removed).into_iter().filter(|op| match op {
        Op::Put(Record::HistoryPurge { .. }) => true,
        Op::Delete(Kind::HistoryProfile, id) => after.history_profiles.contains_key(id),
        Op::Delete(Kind::FolderState, id) => after.folder_collapsed.contains_key(id),
        _ => false,
    }).collect();
    if !ops.is_empty() {
        storage::write_ops(tx, &ops, false)?;
        for op in &ops { after.apply(op); }
    }
    Ok(())
}

fn replace_local_cut(tx: &Transaction<'_>, staged: &Staged, revision: Digest) -> Result<Workspace> {
    let state = &staged.state;
    let mut records = tx.prepare_cached("SELECT kind, id, body FROM records ORDER BY kind, id")?;
    let rows: Vec<(String, String, String)> = records
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut intents = tx.prepare_cached("SELECT intent FROM sync_outbox ORDER BY ordinal")?;
    let intents: Vec<Vec<u8>> = intents
        .query_map([], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    tx.execute(
        "INSERT INTO sync_previous_local VALUES (?1, ?2, ?3)",
        params![
            revision,
            serde_json::to_vec(&rows)?,
            serde_json::to_vec(&intents)?
        ],
    )?;
    let mut local = storage::load(tx)?;
    tx.execute("DELETE FROM sync_outbox WHERE status NOT IN ('blocked','review')", [])?;
    let mut excluded = pending_keys(tx)?;
    review::detach_missing(tx, state, &mut excluded)?;
    let winners = state.winning();
    let mut ops = Vec::new();
    for key in records::project(&local)?.keys() {
        if !winners.contains_key(key) && !excluded.contains(key) {
            ops.extend(records::deletion(&local, key));
        }
    }
    bind_profiles(tx, staged, &mut local, &excluded)?;
    ops.extend(state.materialization(&local, &local, &excluded)?);
    storage::write_ops(tx, &ops, false)?;
    tx.execute_batch(
        "DELETE FROM sync_selected;
         DELETE FROM sync_clear; DELETE FROM sync_clear_cursor;",
    )?;
    Ok(local)
}

#[derive(Serialize, Deserialize)]
struct SelectedPage {
    item: Item,
    windows: Vec<String>,
}

fn restore_selected(
    tx: &Transaction<'_>,
    before: &Workspace,
    state: &LogState,
    platform: &dyn PinStorage,
    relay_millis: u64,
) -> Result<Workspace> {
    let deleted = deleted_items(state);
    let mut selected = BTreeMap::<String, SelectedPage>::new();
    for (window, record) in &before.windows {
        let Some(item) = record.selected.as_ref().and_then(|id| before.items.get(id)) else {
            continue;
        };
        if item.lifecycle != Lifecycle::Open || before.is_archived(&item.id) {
            continue;
        }
        let item = match item.kind {
            ItemKind::Tab { .. } => item,
            ItemKind::Split { .. } => {
                let Some(id) = before.focused_member(window, &item.id, |pane| pane.lifecycle == Lifecycle::Open) else {
                    continue;
                };
                &before.items[&id]
            }
            _ => continue,
        };
        if deleted.contains(&item.id) {
            selected
                .entry(item.id.clone())
                .or_insert_with(|| SelectedPage {
                    item: item.clone(),
                    windows: Vec::new(),
                })
                .windows.push(window.clone());
        }
    }
    for (id, page) in selected {
        tx.execute(
            "INSERT OR IGNORE INTO sync_selected VALUES (?1, ?2)",
            params![id, serde_json::to_vec(&page)?],
        )?;
    }
    let mut query = tx.prepare_cached("SELECT former, page FROM sync_selected ORDER BY former")?;
    let pending: Vec<(String, Vec<u8>)> = query
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut after = storage::load(tx)?;
    let mut ops = Vec::new();
    let held = if pending.is_empty() { BTreeSet::new() } else { review::keys(tx)? };
    for (id, raw) in pending {
        if !after.items.contains_key(&id) && !held.contains(&Key::v1("item", &id)) {
            let page: SelectedPage = serde_json::from_slice(&raw)?;
            if page.item.lifecycle == Lifecycle::Open && !page.windows.is_empty() {
                let Some(recreated) = after
                    .recreate_sync_page(page.item, &page.windows, relay_millis)
                    .map_err(|e| invalid(&e.0))?
                else {
                    continue;
                };
                ops.extend(recreated);
            }
        }
        tx.execute("DELETE FROM sync_selected WHERE former = ?1", [&id])?;
    }
    for window in after.windows.values() {
        if window.selected.as_ref().is_some_and(|id| !after.items.contains_key(id) || after.is_archived(id)) {
            let mut cleared = window.clone();
            cleared.select(None);
            cleared.changed_at = relay_millis;
            ops.push(Op::Put(Record::Window(cleared)));
        }
    }
    if !ops.is_empty() {
        capture(tx, &ops, platform)?;
    }
    storage::load(tx)
}

fn install_cut(tx: &Transaction<'_>, staged: &Staged, epoch: &Epoch, device: Device) -> Result<()> {
    tx.execute_batch("DELETE FROM sync_download; DELETE FROM sync_resume;")?;
    record_journal_position(tx)?;
    tx.execute("DELETE FROM sync_retired_checkpoint", [])?;
    if staged.needs_active_author() {
        tx.execute("INSERT INTO sync_retired_checkpoint VALUES (1, ?1)", [staged.advertised.as_slice()])?;
    }
    staged.state.save_cut(tx, &staged.raw)?;
    tx.execute(
        "UPDATE sync_configuration SET scope = ?1, paused = NULL",
        [serde_json::to_string(&Scope::new(epoch, device))?],
    )?;
    Ok(())
}

#[cfg(test)]
mod purge_tests {
    use super::*;

    #[test]
    fn pending_and_opaque_items_keep_their_history() {
        let mut db = Connection::open_in_memory().unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(SCHEMA).unwrap();
        tx.execute_batch(
            "CREATE TABLE records(kind TEXT, id TEXT, body TEXT, PRIMARY KEY(kind,id));
             CREATE TABLE journal(kind TEXT, id TEXT, body TEXT)",
        )
        .unwrap();
        let mut before = Workspace::default();
        before.create_space("w", "Home", "home").unwrap();
        let after = before.clone();
        before.create_tab("w", "https://history.test").unwrap();
        let id = before.selected("w").unwrap();
        let mut state = LogState::default();
        let device = [1; 32];
        for schema in [1, 2] {
            let seq = schema as u64;
            state.load_batch(Batch {
                head: Head {
                    dot: Dot {
                        epoch: 1,
                        device,
                        seq,
                    },
                    digest: [schema as u8; 32],
                },
                log: Log {
                    base: [0; 32],
                    dependencies: state.heads(),
                    clock: Clock {
                        millis: seq,
                        counter: 0,
                        device,
                    },
                    operations: vec![wire::Operation {
                        key: Key {
                            schema,
                            ..Key::v1("item", id)
                        },
                        verb: Verb::Delete,
                        body: None,
                    }],
                },
            });
            if schema == 1 {
                assert!(deleted_items(&state).contains(id));
                tx.execute(
                    "INSERT INTO sync_local_key(kind,id) VALUES ('item',?1)",
                    [id],
                )
                .unwrap();
            } else {
                tx.execute("DELETE FROM sync_local_key", []).unwrap();
                assert!(!deleted_items(&state).contains(id));
            }
            let result = installed_workspace(&tx, &before, &state, after.clone()).unwrap();
            assert!(result.history_purges.is_empty());
        }
    }
}
