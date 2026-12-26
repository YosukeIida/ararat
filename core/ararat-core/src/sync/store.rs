use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{ItemKind, Kind, Lifecycle, Op, Profile, ProfileId, Record, SidebarTree, Workspace};
use crate::storage::{self, Store};

use super::{
    Result,
    crypto::{self, Epoch},
    invalid,
    merge::{LogState, persistence::load_state},
    membership::AdmissionTarget,
    pairing::PairingPin,
    pins::{PinStorage, Pins},
    records::{self, Body, Edit, ItemState},
    wire::{self, Clock, Device, Digest, Dot, Group, Key, Verb},
};

mod initial_publish;
pub(super) use initial_publish::{apply_mapping, local_keys, read_backup};
mod rebase;
mod review;
pub(crate) use rebase::stored_repair;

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

pub(crate) fn import_conflict(
    tx: &Transaction<'_>,
    ops: &[Op],
    changes_space: bool,
    now: u64,
) -> Result<Option<storage::ImportConflict>> {
    if !super::replica::installed(tx)? {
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
    super::replica::import_conflict(tx, &before, &after, now)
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
    storage::write_ops(tx, ops, true)?;
    Ok(())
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
    use crate::sync::{merge::Batch, wire::{Head, Log}};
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
            cleanup_removed_items(&tx, &before, &state, &local_keys(&tx).unwrap(), &mut result).unwrap();
            assert!(result.history_purges.is_empty());
        }
    }
}
