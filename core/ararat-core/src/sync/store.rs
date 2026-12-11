use std::collections::BTreeSet;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::model::{Op, Workspace};
use crate::storage::{self, Store};

use super::{
    Result,
    crypto::{self, Epoch, Sealed},
    invalid,
    merge::{Batch, State},
    records::{self, Body, Edit, ItemState},
    wire::{self, Clock, Coordinate, Device, Digest, Dot, Group, Head, Header, Key, Log, Verb},
};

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
    let mut keys = BTreeSet::new();
    while let Some(row) = rows.next()? {
        let raw: Vec<u8> = row.get(0)?;
        for edit in serde_json::from_slice::<Vec<Edit>>(&raw)? {
            keys.insert(edit.key);
        }
    }
    Ok(keys)
}

pub(crate) fn write(tx: &Transaction<'_>, ops: &[Op]) -> Result<()> {
    if Scope::read(tx)?.is_none() {
        return storage::write_ops(tx, ops, true);
    }
    let before = storage::load(tx)?;
    storage::write_ops(tx, ops, true)?;
    let after = storage::load(tx)?;
    let before = records::project(&before)?;
    let after = records::project(&after)?;
    let state = load_state(tx)?;
    let winning = state.winners();
    let prior_pending = pending_keys(tx)?;
    let mut changed = BTreeSet::new();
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
        return Ok(());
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
        edits.push(Edit::between(key, old, new)?);
    }
    if !edits.is_empty() {
        tx.execute(
            "INSERT INTO sync_outbox (intent) VALUES (?1)",
            [serde_json::to_vec(&edits)?],
        )?;
    }
    Ok(())
}

impl Store {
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
        self.sync_transaction(move |tx| {
            if let Some(current) = Scope::read(tx)? {
                return if current == scope {
                    Ok(())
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
            Ok(())
        })
    }

    pub fn sync_pending(&self) -> Result<Pending> {
        if self.is_private() {
            return Ok(Pending::default());
        }
        self.sync_transaction(move |tx| {
            let (queued, sealed, oversized): (i64, i64, i64) = tx.query_row(
                "SELECT
                COUNT(CASE WHEN status = 'queued' THEN 1 END),
                COUNT(CASE WHEN status = 'sealed' THEN 1 END),
                COUNT(CASE WHEN status = 'oversized' THEN 1 END)
                FROM sync_outbox",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let paused = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_configuration WHERE paused IS NOT NULL)",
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

    pub fn seal_sync(
        &self,
        epoch: std::sync::Arc<Epoch>,
        seed: zeroize::Zeroizing<[u8; 32]>,
        relay_millis: u64,
    ) -> Result<Option<Sealed>> {
        self.sync_transaction(move |tx| {
            let scope = Scope::check(tx, &epoch)?;
            if crypto::digest(&crypto::public_key(&seed)) != scope.device {
                return Err(invalid("Sync writer key mismatch"));
            }
            let pending = tx
                .query_row(
                    "SELECT ordinal, intent, name, blob FROM sync_outbox ORDER BY ordinal LIMIT 1",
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
            let entries = state.winners();
            let mut operations = Vec::new();
            for edit in serde_json::from_slice::<Vec<Edit>>(&intent)? {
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
                base: epoch.base(),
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
                    checkpoint: Some(epoch.base()),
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
        self.sync_transaction(move |tx| {
            let scope = Scope::check(tx, &epoch)?;
            let opened = match epoch.open(&raw, &expected_name) {
                Err(error) if error.0 == "Unsupported sync envelope version" => {
                    tx.execute("UPDATE sync_configuration SET paused = ?1", [&error.0])?;
                    return Ok(Err(error));
                }
                other => other?,
            };
            let mut state = load_state(tx)?;
            let local = storage::load(tx)?;
            let Some(batch) = state.admit(&epoch, opened, relay_millis)? else { return Ok(Ok(local)); };
            if batch.head.dot.device == scope.device {
                let expected: Option<(i64, Vec<u8>)> = tx.query_row(
                    "SELECT ordinal, blob FROM sync_outbox WHERE status = 'sealed' ORDER BY ordinal LIMIT 1", [],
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
            Ok(Ok(storage::load(tx)?))
        })?
    }
}
