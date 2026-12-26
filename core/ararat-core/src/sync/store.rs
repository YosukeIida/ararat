use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{Item, ItemKind, Kind, Lifecycle, Op, Profile, ProfileId, Record, SidebarTree, Workspace};
use crate::storage::{self, Store};

use super::{
    Result,
    clock::{Sample, Stamp},
    crypto::{self, Epoch},
    invalid,
    merge::{LogState, persistence::load_state},
    membership::AdmissionTarget,
    pairing::PairingPin,
    pins::{PinStorage, Pins},
    records::{self, Body, Edit, ItemState},
    wire::{self, Clock, Device, Digest, Dot, Group, Key, Log, Verb},
};

mod batches;
mod initial_publish;
pub(super) use initial_publish::{apply_mapping, local_keys, read_backup};
mod rebase;
mod review;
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
}

pub(super) fn is_fenced(db: &Connection) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM sync_fence)", [], |r| r.get(0))?)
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

fn load_clock(db: &Connection) -> Result<Clock> {
    let raw: String = db.query_row("SELECT clock FROM sync_configuration", [], |row| row.get(0))?;
    Ok(serde_json::from_str(&raw)?)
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

fn stored_body(tx: &Transaction<'_>, kind: Kind, id: &str) -> Result<Option<String>> {
    Ok(tx
        .query_row(
            "SELECT body FROM records WHERE kind = ?1 AND id = ?2",
            params![kind.as_str(), id],
            |row| row.get(0),
        )
        .optional()?)
}

fn selection_view(tx: &Transaction<'_>, ops: &[Op]) -> Result<Option<Workspace>> {
    let mut selected_items = BTreeSet::new();
    let mut new_items = BTreeMap::new();
    for op in ops {
        match op {
            Op::Put(Record::Window(_)) | Op::Delete(Kind::Window, _)
            | Op::Put(Record::FolderState { .. }) | Op::Delete(Kind::FolderState, _) => {}
            Op::Put(Record::LastSelected { item, .. }) => { selected_items.insert(item.clone()); }
            Op::Delete(Kind::LastSelected, id) => { selected_items.insert(id.clone()); }
            Op::Put(Record::Item(item)) => { new_items.insert(item.id.clone(), item.clone()); }
            _ => return Ok(None),
        }
    }
    let mut view = Workspace::default();
    for id in &selected_items {
        if let Some(body) = stored_body(tx, Kind::LastSelected, id)? {
            let Ok(record) = Record::parse(Kind::LastSelected, id, &body) else { return Ok(None); };
            view.apply(&Op::Put(record));
        }
    }
    let mut loaded_items = BTreeSet::new();
    for (id, new) in &new_items {
        let Some(body) = stored_body(tx, Kind::Item, id)? else { return Ok(None); };
        let Ok(Record::Item(old)) = Record::parse(Kind::Item, id, &body) else { return Ok(None); };
        let mut normalized = old.clone();
        normalized.lifecycle = new.lifecycle;
        normalized.lifecycle_changed_at = new.lifecycle_changed_at;
        if old.lifecycle != Lifecycle::Unloaded || new.lifecycle != Lifecycle::Open || normalized != *new {
            return Ok(None);
        }
        view.apply(&Op::Put(Record::Item(old)));
        loaded_items.insert(id.clone());
    }
    for id in selected_items {
        if loaded_items.contains(&id) { continue; }
        if let Some(body) = stored_body(tx, Kind::Item, &id)? {
            let Ok(record @ Record::Item(_)) = Record::parse(Kind::Item, &id, &body) else { return Ok(None); };
            view.apply(&Op::Put(record));
        }
    }
    Ok(Some(view))
}

pub(crate) fn write(tx: &Transaction<'_>, ops: &[Op], storage: Option<&dyn PinStorage>) -> Result<()> {
    write_at(tx, ops, storage, None)
}

pub(crate) fn write_at(
    tx: &Transaction<'_>,
    ops: &[Op],
    storage: Option<&dyn PinStorage>,
    imported: Option<u64>,
) -> Result<()> {
    if super::replica::installed(tx)? {
        if ops.iter().all(local_only) {
            return storage::write_ops(tx, ops, true);
        }
        let mut ops = std::borrow::Cow::Borrowed(ops);
        let mut imported = imported;
        let sample = storage.and_then(PinStorage::relay_sample);
        let reading = sample.as_ref().map(|s| s.reading.clone()).or_else(|| storage.and_then(PinStorage::clock));
        if let Some(sample) = &sample {
            let minute = sample.relay_millis / 60_000;
            for i in 0..ops.len() {
                if let Op::Put(Record::LastSelected { item, at }) = &ops[i] {
                    let age = imported.map_or(0, |wall| (wall / 60_000).saturating_sub(at / 60_000));
                    let corrected = minute.saturating_sub(age);
                    if corrected != at / 60_000 {
                        let op = Op::Put(Record::LastSelected { item: item.clone(), at: corrected * 60_000 });
                        ops.to_mut()[i] = op;
                    }
                }
            }
            imported = imported.map(|_| sample.relay_millis);
        }
        let activity = reading.map(|reading| (reading, if sample.is_none() { &*ops } else { &[] }));
        if let Some(before) = selection_view(tx, &ops)? {
            let mut after = before.clone();
            for op in ops.iter() { after.apply(op); }
            storage::write_ops(tx, &ops, true)?;
            return super::replica::capture(tx, &before, &after, activity, imported);
        }
        return write_captured(tx, &ops, activity, imported);
    }
    write_edits(tx, ops, storage)?;
    if ops.iter().all(local_only) { return Ok(()); }
    prune_clear(tx, storage, None)
}

pub(in crate::sync) fn write_captured(
    tx: &Transaction<'_>,
    ops: &[Op],
    activity: Option<(super::clock::Reading, &[Op])>,
    imported: Option<u64>,
) -> Result<()> {
    let before = storage::load(tx)?;
    storage::write_ops(tx, ops, true)?;
    super::replica::capture(tx, &before, &storage::load(tx)?, activity, imported)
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

    pub fn replica_clear_preview(&self, mut view: Workspace, profile: Option<&Profile>) -> Vec<String> {
        Self::archive_ids(&mut view, &self.waiting_clear(), |view, id| view.archive_visible_in(id, profile))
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

    pub fn confirm_clear(&self, mut items: Vec<String>) -> Result<Option<Workspace>> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            let mut view = storage::load(tx)?;
            let archived: HashSet<_> = Self::archive_ids(&mut view, &Default::default(), |_, _| true).into_iter().collect();
            items.retain(|id| archived.contains(id));
            if items.is_empty() {
                return Ok(None);
            }
            let ops = view.delete_archive_ids(items, true);
            write(tx, &ops, platform.as_deref())?;
            Ok(Some(storage::load(tx)?))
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

#[cfg(test)]
mod purge_tests {
    use crate::sync::{merge::Batch, wire::Head};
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
            let mut result = after.clone();
            cleanup_removed_items(&tx, &before, &state, &pending_keys(&tx).unwrap(), &mut result).unwrap();
            assert!(result.history_purges.is_empty());
        }
    }
}
