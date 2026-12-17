use rusqlite::{Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};

use super::{
    Result, invalid,
    wire::{Device, Digest, Group, Head},
};

pub trait PinStorage: Send + Sync {
    fn remove_legacy_sync(&self, _backup: Option<String>) -> bool { false }
    fn read(&self) -> Result<Option<Vec<u8>>>;
    fn compare_and_set(&self, expected: Option<&[u8]>, next: &[u8]) -> Result<()>;
    fn clock(&self) -> Option<super::clock::Reading> {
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
