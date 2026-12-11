use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::Ordering;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{Item, ItemKind, Kind, Op, Profile, Record, SidebarTree, Workspace};
use crate::storage::{self, Store};

use super::{
    Result,
    catchup::Staged,
    clock::{Sample, Stamp},
    crypto::{self, Epoch, Sealed},
    invalid,
    merge::{Batch, State},
    membership::AdmissionTarget,
    pins::{PinStorage, Pins},
    records::{self, Body, Edit, ItemState},
    roster::Roster,
    wire::{self, Clock, Coordinate, Device, Digest, Dot, Group, Head, Header, Key, Log, Verb},
};

mod initial_publish;
pub use initial_publish::{InitialRole, Publication, PublicationStep};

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
    digest BLOB NOT NULL,
    payload BLOB NOT NULL,
    raw BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS sync_anchor (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    pins BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_checkpoint (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    checkpoint BLOB NOT NULL
);
CREATE TABLE IF NOT EXISTS sync_fence (
    only_row INTEGER PRIMARY KEY CHECK (only_row = 1),
    reason TEXT NOT NULL
);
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
            return Err(crate::storage::StoreError(message));
        }
        Ok(scope)
    }
}

fn is_fenced(db: &Connection) -> Result<bool> {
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

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pending {
    pub queued: u64,
    pub sealed: u64,
    pub oversized: u64,
    pub paused: bool,
}

fn coordinate(dot: Dot) -> Vec<u8> {
    [
        dot.epoch.to_be_bytes().as_slice(),
        dot.device.as_slice(),
        dot.seq.to_be_bytes().as_slice(),
    ]
    .concat()
}

fn load_state(db: &Connection) -> Result<State> {
    let mut state = State::default();
    let checkpoint: Option<Vec<u8>> = db
        .query_row("SELECT checkpoint FROM sync_checkpoint", [], |r| r.get(0))
        .optional()?;
    if let Some(raw) = checkpoint {
        let (epoch, hash, clock, heads) = serde_json::from_slice(&raw)?;
        state.set_checkpoint(epoch, hash, clock, heads);
    }
    let mut scan =
        db.prepare_cached("SELECT coordinate, digest, payload FROM sync_log ORDER BY coordinate")?;
    let mut rows = scan.query([])?;
    while let Some(row) = rows.next()? {
        let (key, digest, payload): (Vec<u8>, Vec<u8>, Vec<u8>) =
            (row.get(0)?, row.get(1)?, row.get(2)?);
        let key: [u8; 48] = key
            .try_into()
            .map_err(|_| invalid("Invalid stored sync coordinate"))?;
        let dot = Dot {
            epoch: u64::from_be_bytes(key[..8].try_into().unwrap()),
            device: key[8..40].try_into().unwrap(),
            seq: u64::from_be_bytes(key[40..].try_into().unwrap()),
        };
        let head = Head {
            dot,
            digest: digest
                .try_into()
                .map_err(|_| invalid("Invalid stored sync digest"))?,
        };
        let log = Log::parse(&wire::decode(&payload, wire::LOG_LIMIT - 4)?)?;
        state.load_batch(Batch { head, log });
    }
    Ok(state)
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
    let mut scan = db.prepare_cached("SELECT intent FROM sync_outbox")?;
    let mut rows = scan.query([])?;
    let mut keys = initial_publish::local_keys(db)?;
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(0)?;
        for edit in serde_json::from_slice::<Vec<Edit>>(&raw)? {
            keys.insert(edit.key);
        }
    }
    Ok(keys)
}

fn sample(db: &Connection) -> Result<Option<Sample>> {
    let raw: Option<Vec<u8>> = db
        .query_row("SELECT sample FROM sync_time", [], |r| r.get(0))
        .optional()?;
    Ok(raw.as_deref().map(serde_json::from_slice).transpose()?)
}

pub(crate) fn write(
    tx: &Transaction<'_>,
    ops: &[Op],
    storage: Option<&dyn PinStorage>,
) -> Result<()> {
    if Scope::read(tx)?.is_none() {
        return initial_publish::write_local(tx, ops, storage);
    }
    if is_fenced(tx)? {
        return storage::write_ops(tx, ops, true);
    }
    let Ok(pins) = Pins::check(tx, storage) else {
        return storage::write_ops(tx, ops, true);
    };
    let platform = storage.expect("verified independent pins");
    if capture(tx, ops, platform)? {
        pins.write(tx, platform)?;
    }
    Ok(())
}

fn capture(tx: &Transaction<'_>, ops: &[Op], platform: &dyn PinStorage) -> Result<bool> {
    let reading = platform.clock();
    let corrected = sample(tx)?.and_then(|sample| sample.now(reading.as_ref()?));
    let before = storage::load(tx)?;
    storage::write_ops(tx, ops, true)?;
    let mut after = storage::load(tx)?;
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
                    ) || pinned(&after, &item.id) && !pinned(&before, &item.id)) =>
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
    storage::write_ops(tx, &corrections, false)?;
    let local = initial_publish::local_keys(tx)?;
    let mut before = records::project(&before)?;
    let mut after = records::project(&after)?;
    before.retain(|key, _| !local.contains(key));
    after.retain(|key, _| !local.contains(key));
    let state = load_state(tx)?;
    let winning = state.winners();
    let prior_pending = pending_keys(tx)?;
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
        return Ok(false);
    }
    for key in after.keys().filter(|key| key.kind == "profile_name") {
        if !winning.contains_key(key) && !prior_pending.contains(key) {
            changed.insert(key.clone());
        }
    }
    let mut edits = Vec::new();
    for key in changed {
        if state.opaque_key(&key) {
            return Err(invalid("A newer schema blocks this record's local edit"));
        }
        let old = before.get(&key).cloned();
        let new = after.get(&key).cloned();
        if new.is_none() && !winning.contains_key(&key) && !prior_pending.contains(&key) {
            continue;
        }
        let mut edit = Edit::between(key, old, new)?;
        if corrected.is_none() && edit.key.kind == "last_selected" && edit.after.is_some() {
            edit.stamp = Some(Stamp(reading.clone()));
        }
        edits.push(edit);
    }
    if !edits.is_empty() {
        tx.execute(
            "INSERT INTO sync_outbox (intent) VALUES (?1)",
            [serde_json::to_vec(&edits)?],
        )?;
    }
    Ok(!edits.is_empty())
}

impl Store {
    pub(crate) fn sync_pin_pairing(&self, target: AdmissionTarget, rendezvous: Group, device: Device) -> Result<()> {
        self.sync_transaction(move |tx| {
            let encoded = wire::encode(&target.value());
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

    pub fn sync_paired_target(&self, rendezvous: Group, device: Device) -> Result<AdmissionTarget> {
        self.sync_transaction(move |tx| {
            let raw: Vec<u8> = tx.query_row(
                "SELECT target FROM sync_pair_anchor WHERE rendezvous = ?1 AND device = ?2",
                params![rendezvous, device], |row| row.get(0),
            )?;
            AdmissionTarget::parse(&wire::decode(&raw, 256)?)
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
            let corrected = settle_stamps(tx, &sample)?;
            tx.execute(
                "INSERT OR REPLACE INTO sync_time VALUES (1, ?1)",
                [serde_json::to_vec(&sample)?],
            )?;
            let renewed = refresh_selected(tx, &sample, platform.as_ref())?;
            if corrected || renewed {
                pins.write(tx, platform.as_ref())?;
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

    pub fn sync_clear_preview(
        &self,
        workspace: Workspace,
        profile: Option<&Profile>,
    ) -> Result<Vec<String>> {
        let mut view = self.sync_archive_view(workspace)?;
        view.repair_tree();
        let tree = SidebarTree::new(&view);
        let mut ids = BTreeSet::new();
        for root in view
            .archive()
            .into_iter()
            .filter(|item| view.archive_visible_in(&item.id, profile))
        {
            ids.insert(root.id.clone());
            ids.extend(
                tree.archived_members(&root.id)
                    .into_iter()
                    .map(|item| item.id.clone()),
            );
        }
        Ok(ids.into_iter().collect())
    }

    pub fn sync_freeze_clear(&self, items: Vec<String>) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            if is_fenced(tx)? {
                return Err(invalid("This sync incarnation is fenced"));
            }
            tx.execute("INSERT INTO sync_clear_cursor VALUES (1, 0, 0)", [])?;
            let mut insert = tx.prepare_cached("INSERT INTO sync_clear (item) VALUES (?1)")?;
            for item in items {
                insert.execute([item])?;
            }
            pins.write(tx, platform.as_ref())
        })
    }

    pub fn sync_advance_clear(&self) -> Result<Option<Workspace>> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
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
            let winning = state.winners();
            let deleted = |id: &str| {
                winning
                    .get(&Key::v1("item", id))
                    .is_some_and(|entry| entry.operation.verb == Verb::Delete)
            };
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
                if page.iter().all(|(_, id)| deleted(id)) {
                    verified = *last;
                    continue;
                }
                if staged > verified {
                    return Ok(None);
                }
                let local = storage::load(tx)?;
                let mut ops = Vec::new();
                for (_, id) in page.iter().filter(|(_, id)| !deleted(id)) {
                    if local.items.contains_key(id) {
                        ops.push(Op::Delete(Kind::Item, id.clone()));
                    }
                    if local.last_selected.contains_key(id) {
                        ops.push(Op::Delete(Kind::LastSelected, id.clone()));
                    }
                    if local.folder_collapsed.contains_key(id) {
                        ops.push(Op::Delete(Kind::FolderState, id.clone()));
                    }
                }
                if ops.is_empty() {
                    return Err(invalid(
                        "Frozen Archive items are missing without verified tombstones",
                    ));
                }
                tx.execute(
                    "UPDATE sync_clear_cursor SET verified = ?1, staged = ?2",
                    params![verified, last],
                )?;
                write(tx, &ops, Some(platform.as_ref()))?;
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
            let (queued, sealed, oversized): (i64, i64, i64) = tx.query_row(
                "SELECT
                COUNT(CASE WHEN status = 'queued' THEN 1 END),
                    COUNT(CASE WHEN status IN ('sealed', 'uncertain', 'accepted') THEN 1 END),
                COUNT(CASE WHEN status = 'oversized' THEN 1 END)
                FROM sync_outbox",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let paused = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_configuration WHERE paused IS NOT NULL)
                    OR EXISTS(SELECT 1 FROM sync_outbox WHERE status = 'blocked')",
                [],
                |row| row.get(0),
            )?;
            Ok(Pending {
                queued: queued as u64,
                sealed: sealed as u64,
                oversized: oversized as u64,
                paused,
            })
        })
    }

    pub fn sync_state(&self) -> Result<State> {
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
                    "SELECT status FROM sync_outbox ORDER BY ordinal LIMIT 1",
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
                Some("oversized") => Ok(Some(WriterState::Oversized)),
                Some("blocked") => Ok(Some(WriterState::Paused)),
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

    pub fn pause_sync(&self, reason: String) -> Result<()> {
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
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            let latest = roster.tip();
            if roster.group != scope.group
                || roster.generation != scope.generation
                || roster.revisions[0].hash != scope.genesis
                || roster.revision(pins.roster_revision)?.hash != pins.roster_hash
                || latest.hash != tip
                || latest.epoch != epoch
            {
                return Err(invalid("Bootstrap does not extend the pinned roster"));
            }
            if latest.members.contains_key(&pins.device) {
                return Ok(false);
            }
            if !is_fenced(tx)? {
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
            replace_local_cut(tx, &staged.state, approval)?;
            tx.execute_batch("DELETE FROM sync_fence; DELETE FROM sync_time;")?;
            install_cut(tx, &staged, &epoch, device)?;
            save_clock(tx, staged.state.high_water())?;
            let workspace = storage::load(tx)?;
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
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let previous = Scope::read(tx)?.ok_or_else(|| invalid("Sync is disabled"))?;
            let mut pins = Pins::check(tx, Some(platform.as_ref()))?;
            if is_fenced(tx)? || pins != staged.pins || staged.roster != epoch.roster_tip() ||
                previous.device != pins.device || previous.group != epoch.group() ||
                previous.genesis != epoch.genesis_hash() || previous.generation != epoch.generation() {
                return Err(invalid("Frozen target no longer matches the durable writer"));
            }
            if epoch.latest_key(&previous.device).is_err() {
                fence(tx, pins, platform.as_ref(), "Signed roster no longer admits this device")?;
                return Ok(Err(invalid("Signed roster no longer admits this device")));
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
                    confirmed = Some(ordinal);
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
            if let Some(ordinal) = confirmed {
                tx.execute("DELETE FROM sync_outbox WHERE ordinal = ?1", [ordinal])?;
            }
            let state = &staged.state;
            let local = storage::load(tx)?;
            if staged.confirmed_recovery {
                replace_local_cut(tx, state, staged.roster)?;
            } else {
                storage::write_ops(tx, &state.materialization(&local, &pending_keys(tx)?)?, false)?;
                rebase_intents(tx, &local, state, relay_millis)?;
            }
            install_cut(tx, &staged, &epoch, previous.device)?;
            let clock = if previous.epoch == epoch.epoch() { load_clock(tx)? } else { state.high_water() };
            save_clock(tx, clock.advance(Some(state.high_water()), relay_millis, previous.device)?)?;
            let workspace = if staged.confirmed_recovery {
                storage::load(tx)?
            } else {
                restore_selected(tx, &local, state, platform.as_ref(), relay_millis)?
            };
            pins.epoch = epoch.epoch();
            pins.base = epoch.base();
            pins.roster_hash = epoch.roster_tip();
            pins.roster_revision = epoch.revision();
            pins.heads = state.heads();
            pins.write(tx, platform.as_ref())?;
            Ok(Ok(workspace))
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
                 ordinal = (SELECT MIN(ordinal) FROM sync_outbox) AND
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
            let pending = tx
                .query_row(
                    "SELECT ordinal, intent, name, blob, status FROM sync_outbox ORDER BY ordinal LIMIT 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, Vec<u8>>(1)?,
                            row.get::<_, Option<Vec<u8>>>(2)?,
                            row.get::<_, Option<Vec<u8>>>(3)?,
                            row.get::<_, String>(4)?,
                        ))
                    },
                )
                .optional()?;
            let Some((ordinal, intent, name, blob, status)) = pending else {
                return Ok(None);
            };
            if status == "blocked" { return Err(invalid("A pending edit or its prerequisite needs resolution")); }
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
            let entries = state.winners();
            let mut operations = Vec::new();
            for edit in serde_json::from_slice::<Vec<Edit>>(&intent)? {
                if edit.stamp.is_some() {
                    return Err(invalid("Waiting for a fresh relay clock sample"));
                }
                if state.opaque_key(&edit.key) {
                    return Err(invalid("A newer schema blocks this pending edit"));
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
                operations.push(edit.operation(verb, clock, current)?);
            }
            let log = Log {
                base: state.basis(&epoch),
                dependencies: state.heads(),
                clock,
                operations,
            };
            let payload = wire::encode(&log.value());
            if payload.len() > wire::LOG_LIMIT - 4 {
                tx.execute(
                    "UPDATE sync_outbox SET status = 'oversized' WHERE ordinal = ?1",
                    [ordinal],
                )?;
                pins.write(tx, platform.as_ref())?;
                return Ok(None);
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
            Ok(Some(sealed))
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
            let Some(batch) = state.admit(&epoch, opened, relay_millis)? else { return Ok(Ok(local)); };
            if batch.head.dot.device == scope.device {
                let expected: Option<(i64, Vec<u8>)> = tx.query_row(
                    "SELECT ordinal, blob FROM sync_outbox WHERE status IN ('sealed', 'uncertain', 'accepted') ORDER BY ordinal LIMIT 1", [],
                    |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
                if let Some((ordinal, _)) = expected.filter(|(_, blob)| *blob == raw) {
                    tx.execute("DELETE FROM sync_outbox WHERE ordinal = ?1", [ordinal])?;
                } else {
                    return Err(invalid("Own verified log differs from the sealed outbox"));
                }
            }
            tx.execute("INSERT INTO sync_log (coordinate, digest, payload, raw) VALUES (?1, ?2, ?3, ?4)",
                params![coordinate(batch.head.dot), batch.head.digest, wire::encode(&batch.log.value()), raw])?;
            let clock = load_clock(tx)?.advance(Some(batch.log.clock), relay_millis, scope.device)?;
            save_clock(tx, clock)?;
            storage::write_ops(tx, &state.materialization(&local, &pending_keys(tx)?)?, false)?;
            let workspace = storage::load(tx)?;
            pins.heads = state.heads();
            pins.roster_revision = epoch.revision();
            pins.roster_hash = epoch.roster_tip();
            pins.write(tx, platform.as_ref())?;
            Ok(Ok(workspace))
        })?
    }
}

fn pending_stamps(db: &Connection) -> Result<BTreeSet<String>> {
    let mut query = db.prepare_cached(
        "SELECT intent FROM sync_outbox WHERE status = 'queued' ORDER BY ordinal",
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
        "SELECT ordinal, intent FROM sync_outbox WHERE status = 'queued' ORDER BY ordinal",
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
                let minute = sample.captured_minute(stamp.0.as_ref());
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

fn replace_local_cut(tx: &Transaction<'_>, state: &State, revision: Digest) -> Result<()> {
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
    let local = storage::load(tx)?;
    let excluded = initial_publish::local_keys(tx)?;
    let winners = state.winners();
    let mut ops = Vec::new();
    for key in records::project(&local)?.keys() {
        if !winners.contains_key(key) && !excluded.contains(key) {
            ops.extend(records::deletion(&local, key));
        }
    }
    ops.extend(state.materialization(&local, &excluded)?);
    storage::write_ops(tx, &ops, false)?;
    tx.execute_batch(
        "DELETE FROM sync_outbox; DELETE FROM sync_selected;
         DELETE FROM sync_clear; DELETE FROM sync_clear_cursor;",
    )?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct SelectedPage {
    item: Item,
    windows: Vec<String>,
}

fn restore_selected(
    tx: &Transaction<'_>,
    before: &Workspace,
    state: &State,
    platform: &dyn PinStorage,
    relay_millis: u64,
) -> Result<Workspace> {
    let entries = state.winners();
    let mut selected = BTreeMap::<String, SelectedPage>::new();
    for (window, record) in &before.windows {
        let Some(item) = record.selected.as_ref().and_then(|id| before.items.get(id)) else {
            continue;
        };
        let pages = if matches!(item.kind, ItemKind::Split { .. }) {
            before
                .outline_entries(&item.id)
                .into_iter()
                .map(|(_, page, _)| page)
                .collect()
        } else {
            vec![item]
        };
        let mut selected_one = false;
        for item in pages
            .into_iter()
            .filter(|page| matches!(page.kind, ItemKind::Tab { .. }))
        {
            let key = Key::v1("item", &item.id);
            if entries
                .get(&key)
                .is_some_and(|e| e.operation.verb == Verb::Delete)
            {
                let pending = selected
                    .entry(item.id.clone())
                    .or_insert_with(|| SelectedPage {
                        item: item.clone(),
                        windows: Vec::new(),
                    });
                if !selected_one {
                    pending.windows.push(window.clone());
                    selected_one = true;
                }
            }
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
    for (id, raw) in pending {
        if !after.items.contains_key(&id) {
            let page: SelectedPage = serde_json::from_slice(&raw)?;
            let Some(recreated) = after
                .recreate_sync_page(page.item, &page.windows, relay_millis)
                .map_err(|e| invalid(&e.0))?
            else {
                continue;
            };
            ops.extend(recreated);
        }
        tx.execute("DELETE FROM sync_selected WHERE former = ?1", [&id])?;
    }
    if !ops.is_empty() {
        capture(tx, &ops, platform)?;
    }
    storage::load(tx)
}

fn rebase_intents(tx: &Transaction<'_>, local: &Workspace, state: &State, now: u64) -> Result<()> {
    let mut query =
        tx.prepare_cached("SELECT ordinal, intent, status FROM sync_outbox ORDER BY ordinal")?;
    let rows: Vec<(i64, Vec<u8>, String)> = query
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?;
    let mut view = state.workspace(local)?;
    let winning = state.winners();
    let mut settled: BTreeMap<_, _> = winning
        .iter()
        .map(|(key, entry)| (key.clone(), entry.operation.body.clone()))
        .collect();
    let mut blocked = false;
    for (ordinal, raw, status) in rows {
        let original: Vec<Edit> = serde_json::from_slice(&raw)?;
        if matches!(status.as_str(), "sealed" | "accepted" | "uncertain") {
            for edit in original {
                settled.insert(edit.key, edit.after);
            }
            continue;
        }
        let batch_keys: BTreeSet<_> = original
            .iter()
            .filter(|edit| edit.after.is_some())
            .map(|edit| edit.key.clone())
            .collect();
        let mut new_roots = BTreeSet::new();
        for edit in &original {
            if edit.key.kind == "space"
                && edit.before.is_none()
                && let Some(raw) = edit.after.as_deref()
                && let Some(Body::Space(space)) = records::parse(&edit.key, raw)?
            {
                new_roots.extend([space.pinned, space.today, space.favorites]);
            }
        }
        let mut edits = Vec::new();
        let mut ops = Vec::new();
        for edit in original {
            if blocked || state.opaque_key(&edit.key) {
                blocked = true;
                break;
            }
            let current = settled.get(&edit.key).and_then(|raw| raw.as_deref());
            if current == edit.after.as_deref() && edit.stamp.is_none() {
                continue;
            }
            if records::entity(&edit.key.kind)
                && (edit.before.is_some() && edit.after.is_some() && current.is_none()
                    || edit.before.is_none() && edit.after.is_some() && current.is_some())
            {
                blocked = true;
                break;
            }
            let after = edit.reapply(current)?;
            let mut rebased = Edit::between(edit.key, current.map(<[u8]>::to_vec), after)?;
            rebased.stamp = edit.stamp;
            repair_rebased_create(&mut rebased, &view, &batch_keys, &new_roots, now)?;
            let body = rebased
                .after
                .as_deref()
                .map(|body| records::parse(&rebased.key, body))
                .transpose()?
                .flatten();
            if let Some(body) = body {
                ops.extend(records::materialize(&view, &rebased.key, body, now)?);
            } else if rebased.after.is_none() {
                ops.extend(records::deletion(&view, &rebased.key));
            }
            edits.push(rebased);
        }
        if blocked {
            tx.execute(
                "UPDATE sync_outbox SET status = 'blocked' WHERE ordinal = ?1",
                [ordinal],
            )?;
            continue;
        }
        if edits.is_empty() {
            tx.execute("DELETE FROM sync_outbox WHERE ordinal = ?1", [ordinal])?;
            continue;
        }
        tx.execute(
            "UPDATE sync_outbox SET intent = ?1, status = 'queued' WHERE ordinal = ?2",
            params![serde_json::to_vec(&edits)?, ordinal],
        )?;
        for edit in edits {
            settled.insert(edit.key, edit.after);
        }
        for op in &ops {
            view.apply(op);
        }
        storage::write_ops(tx, &ops, false)?;
    }
    Ok(())
}

fn repair_rebased_create(
    edit: &mut Edit,
    view: &Workspace,
    batch: &BTreeSet<Key>,
    new_roots: &BTreeSet<String>,
    now: u64,
) -> Result<()> {
    let Some(raw) = edit
        .after
        .as_deref()
        .filter(|_| edit.before.is_none() && edit.key.kind == "item")
    else {
        return Ok(());
    };
    let Some(Body::Item(mut item)) = records::parse(&edit.key, raw)? else {
        return Ok(());
    };
    let Some(parent) = item.membership.parent.as_deref() else {
        return Ok(());
    };
    if batch.contains(&Key::v1("item", parent)) || new_roots.contains(parent) {
        return Ok(());
    }
    let material = records::materialize(view, &edit.key, Body::Item(item.clone()), now)?;
    let Some(page) = material.iter().find_map(|op| {
        if let Op::Put(Record::Item(page)) = op {
            Some(page)
        } else {
            None
        }
    }) else {
        return Ok(());
    };
    let profile = view.placement_profile(page);
    if view
        .destination_space(page, parent, page.profile_id, profile.as_ref(), true)
        .is_some()
    {
        return Ok(());
    }
    item.membership.previous_parent = item.membership.parent.take();
    if let Some(space) = view.fallback_today(
        page,
        page.profile_id,
        profile.as_ref(),
        item.source_today.as_deref(),
    ) {
        item.membership.parent = Some(space.today.clone());
    } else {
        item.state = ItemState::Archived;
    }
    edit.after = Some(serde_json::to_vec(&item)?);
    Ok(())
}

fn install_cut(tx: &Transaction<'_>, staged: &Staged, epoch: &Epoch, device: Device) -> Result<()> {
    tx.execute("DELETE FROM sync_log", [])?;
    let mut insert = tx.prepare_cached("INSERT INTO sync_log VALUES (?1, ?2, ?3, ?4)")?;
    for (dot, batch) in &staged.state.batches {
        let raw = staged.raw.get(dot).map_or(&[][..], Vec::as_slice);
        insert.execute(params![
            coordinate(*dot),
            batch.head.digest,
            wire::encode(&batch.log.value()),
            raw
        ])?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO sync_checkpoint VALUES (1, ?1)",
        [serde_json::to_vec(&(
            epoch.epoch(),
            staged.checkpoint,
            staged.state.checkpoint_clock,
            &staged.state.checkpoint_heads,
        ))?],
    )?;
    tx.execute(
        "UPDATE sync_configuration SET scope = ?1, paused = NULL",
        [serde_json::to_string(&Scope::new(epoch, device))?],
    )?;
    Ok(())
}
