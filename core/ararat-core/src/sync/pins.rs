use rusqlite::{Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::{
    Result, invalid,
    wire::{Device, Digest, Group, Head},
};

pub trait PinStorage: Send + Sync {
    fn allocate_profiles(&self, _: u64, _: Vec<String>, _: Vec<String>) -> Result<Vec<String>> {
        Err(invalid("Profile allocation unavailable"))
    }
    fn remove_legacy_sync(&self, _backup: Option<String>) -> bool {
        false
    }
    fn read(&self) -> Result<Option<Vec<u8>>>;
    fn compare_and_set(&self, expected: Option<&[u8]>, next: &[u8]) -> Result<()>;
    fn clock(&self) -> Option<super::clock::Reading> {
        None
    }
    fn relay_sample(&self) -> Option<super::clock::Sample> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pins {
    pub group: Group,
    pub epoch: u64,
    pub roster_revision: u64,
    pub roster_hash: Digest,
    pub base: Digest,
    pub heads: Vec<Head>,
    pub device: Device,
    pub generation: u64,
}

impl Pins {
    pub fn decode(raw: &[u8]) -> Result<Self> {
        let pins: Self = serde_json::from_slice(raw)?;
        if pins.epoch == 0
            || pins.roster_revision == 0
            || pins.generation == 0
            || pins
                .heads
                .iter()
                .any(|h| h.dot.epoch != pins.epoch || h.dot.seq == 0)
            || !pins
                .heads
                .windows(2)
                .all(|pair| pair[0].dot.device < pair[1].dot.device)
        {
            return Err(invalid("Invalid independent sync pins"));
        }
        Ok(pins)
    }

    pub(super) fn mirror(db: &Connection) -> Result<Option<Vec<u8>>> {
        Ok(db
            .query_row("SELECT pins FROM sync_anchor WHERE only_row = 1", [], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub(super) fn check(db: &Connection, storage: Option<&dyn PinStorage>) -> Result<Self> {
        let raw = Self::mirror(db)?
            .ok_or_else(|| invalid("Workspace has no matching independent writer anchor"))?;
        let independent = storage
            .ok_or_else(|| invalid("Independent sync pins are unavailable"))?
            .read()?;
        if independent.as_deref() != Some(&raw) {
            return Err(invalid("Independent sync pins fence this incarnation"));
        }
        Self::decode(&raw)
    }

    pub(super) fn write(self, tx: &Transaction<'_>, storage: &dyn PinStorage) -> Result<()> {
        let prior = Self::mirror(tx)?;
        self.replace(tx, storage, prior.as_deref())
    }

    pub(super) fn replace(
        mut self,
        tx: &Transaction<'_>,
        storage: &dyn PinStorage,
        prior: Option<&[u8]>,
    ) -> Result<()> {
        let generation = prior
            .map(Self::decode)
            .transpose()?
            .map_or(0, |p| p.generation);
        self.generation = generation
            .checked_add(1)
            .ok_or_else(|| invalid("Sync writer generation exhausted"))?;
        let next = serde_json::to_vec(&self)?;
        tx.execute("INSERT OR REPLACE INTO sync_anchor VALUES (1, ?1)", [&next])?;
        storage.compare_and_set(prior, &next)
    }
}

use super::{
    catchup::continuity::{Deletions, Directory, deletion_digest},
    crypto::{digest, item::hash_value},
    snapshot::state::Manifest,
    wire::{LOG_LIMIT, MAX_MEMBERS, decode, fixed, list, natural, tuple},
};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct StoredPin {
    pub(super) local: Device,
    pub(super) generation: u64,
    pub(super) signed: Vec<u8>,
    pub(super) members: Vec<(Device, Group)>,
    pub(super) directory: Digest,
    pub(super) deletion_hash: Digest,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct StatePin {
    pub(super) stored: StoredPin,
    prior: Option<Digest>,
    saved_revision: u64,
    pub(super) floor: u64,
    pub(super) ancestors: BTreeMap<u64, Digest>,
    pub(super) own: BTreeMap<(Group, u64), (u64, Digest)>,
    pub(super) deletions: Deletions,
}

impl StatePin {
    pub fn from_trusted(
        signed: &[u8],
        members: Vec<(Device, Group)>,
        directory: &Directory,
        local: Device,
    ) -> Result<Self> {
        let mut pin = Self {
            stored: StoredPin {
                local,
                generation: 0,
                signed: signed.to_vec(),
                members,
                directory: directory.digest()?,
                deletion_hash: deletion_digest(&Deletions::new()),
            },
            prior: None,
            deletions: Deletions::new(),
            saved_revision: 0,
            floor: 0,
            ancestors: BTreeMap::new(),
            own: BTreeMap::new(),
        };
        let manifest = pin.manifest()?;
        pin.member(local)?;
        if let Some(parent) = manifest.parent {
            pin.ancestors.insert(manifest.revision - 1, parent);
        }
        for entry in list(&manifest.positions)? {
            let [writer, inc, seq, hash] = tuple(entry)?;
            if fixed::<32>(writer)? == local {
                pin.own.insert(
                    (fixed(inc)?, natural(seq)?),
                    (manifest.revision, fixed(hash)?),
                );
            }
        }
        Ok(pin)
    }

    pub(super) fn member(&self, id: Device) -> Result<(Device, Group)> {
        self.stored
            .members
            .iter()
            .copied()
            .find(|(key, _)| digest(key) == id)
            .ok_or_else(|| invalid("Unauthorized state writer"))
    }

    pub(super) fn manifest(&self) -> Result<Manifest> {
        if self.stored.members.len() > MAX_MEMBERS
            || self
                .stored
                .members
                .iter()
                .enumerate()
                .any(|(i, (key, inc))| {
                    self.stored.members[..i]
                        .iter()
                        .any(|(k, c)| k == key || inc == c)
                })
        {
            return Err(invalid("Invalid pinned roster"));
        }
        let envelope = decode(&self.stored.signed, LOG_LIMIT)?;
        let signer = fixed(&tuple::<7>(&tuple::<2>(&envelope)?[0])?[6])?;
        let manifest = Manifest::from_signed(&self.member(signer)?.0, &self.stored.signed)?;
        for position in list(&manifest.positions)? {
            let [id, inc, _, _] = tuple(position)?;
            if let Ok((_, active)) = self.member(fixed(id)?)
                && active != fixed::<16>(inc)?
            {
                return Err(invalid("Unknown pinned incarnation"));
            }
        }
        Ok(manifest)
    }

    pub fn hash(&self) -> Digest {
        hash_value(
            "manifest",
            &decode(&self.stored.signed, LOG_LIMIT).expect("verified manifest"),
        )
    }

    pub fn deletions(&self) -> &Deletions {
        &self.deletions
    }
    pub fn with_deletions(mut self, entries: Deletions) -> Result<Self> {
        if deletion_digest(&entries) != self.stored.deletion_hash {
            return Err(invalid("Invalid pinned deletion evidence"));
        }
        self.deletions = entries;
        Ok(self)
    }

    pub fn generation(&self) -> u64 {
        self.stored.generation
    }

    pub fn check(db: &Connection, storage: &dyn PinStorage) -> Result<Self> {
        let raw = Pins::mirror(db)?.ok_or_else(|| invalid("Missing state pin"))?;
        if storage.read()?.as_deref() != Some(&raw) {
            return Err(invalid("Independent state pin fences this database"));
        }
        let mut pin = Self {
            stored: serde_json::from_slice(&raw)?,
            prior: Some(digest(&raw)),
            deletions: Deletions::new(),
            saved_revision: 0,
            floor: 0,
            ancestors: BTreeMap::new(),
            own: BTreeMap::new(),
        };
        if pin.stored.generation == 0 {
            return Err(invalid("Invalid writer generation"));
        }
        let head = pin.manifest()?;
        pin.saved_revision = head.revision;
        if let Some(parent) = head.parent {
            pin.ancestors.insert(head.revision - 1, parent);
        }
        let mut statement =
            db.prepare("SELECT incarnation,sequence,revision,hash FROM sync_state_own")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            pin.own.insert(
                (row.get(0)?, u64::from_be_bytes(row.get(1)?)),
                (u64::from_be_bytes(row.get(2)?), row.get(3)?),
            );
        }
        Ok(pin)
    }

    pub fn install(&self, tx: &Transaction<'_>, storage: &dyn PinStorage) -> Result<()> {
        let raw = Pins::mirror(tx)?;
        if raw.as_deref().map(digest) != self.prior {
            return Err(invalid("State pin changed during verification"));
        }
        let mut next = self.stored.clone();
        next.generation = self
            .stored
            .generation
            .checked_add(1)
            .ok_or_else(|| invalid("Writer generation exhausted"))?;
        tx.execute_batch("CREATE TABLE IF NOT EXISTS sync_state_own(
            incarnation BLOB NOT NULL,sequence BLOB NOT NULL,revision BLOB NOT NULL,hash BLOB NOT NULL,
            PRIMARY KEY(incarnation,sequence));")?;
        let mut insert = tx.prepare("INSERT INTO sync_state_own VALUES (?1,?2,?3,?4)")?;
        for ((inc, seq), (revision, hash)) in &self.own {
            if *revision > self.saved_revision {
                insert.execute(rusqlite::params![
                    inc,
                    seq.to_be_bytes(),
                    revision.to_be_bytes(),
                    hash
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM sync_state_own WHERE revision <= ?1",
            [self.floor.to_be_bytes()],
        )?;
        let bytes = serde_json::to_vec(&next)?;
        tx.execute(
            "INSERT OR REPLACE INTO sync_anchor VALUES (1, ?1)",
            [&bytes],
        )?;
        storage.compare_and_set(raw.as_deref(), &bytes)
    }
}
