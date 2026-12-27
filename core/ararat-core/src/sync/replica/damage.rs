use super::*;
use crate::storage::{Store, StoreFailure};
use crate::sync::pins::StoredPin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalDamage {
    Position,
    Membership,
    State,
}

struct Found {
    damage: LocalDamage,
    anchor: Option<Vec<u8>>,
    drop_pin: bool,
}

fn pin_damaged(raw: &[u8], image: &Image) -> bool {
    let Ok((_, saved, _)) = unpack::<(Digest, StoredPin, Option<Value>)>(raw) else { return true };
    let same = saved.signed == image.pin.stored.signed;
    let members = saved.members == image.pin.stored.members;
    let local = saved.local;
    let Ok(pin) = StatePin::from_trusted(&saved.signed, saved.members, &image.directory, local) else { return true };
    let position = |pin: &StatePin| -> Result<(Value, u64)> {
        let manifest = pin.manifest()?;
        Ok((tuple::<6>(&manifest.scope)?[2].clone(), manifest.revision))
    };
    let (Ok((group, revision)), Ok((current, _))) = (position(&pin), position(&image.pin)) else { return true };
    same && !members || group != current || local == image.pin.stored.local && revision < image.pin.floor
}

fn readable(db: &Connection, sql: &str) -> Result<()> {
    let mut query = db.prepare(sql)?;
    let mut rows = query.query([])?;
    while rows.next()?.is_some() {}
    Ok(())
}

fn inspect(db: &Connection, saved: Option<&[u8]>, credential: Option<Device>, verified: &VerifiedMap) -> Result<Option<Found>> {
    let state = || Ok(Some(Found { damage: LocalDamage::State, anchor: None, drop_pin: true }));
    if !installed(db)? {
        return if saved.is_some() { state() } else { Ok(None) };
    }
    let (slot, raw, anchor, prior): (i64, Vec<u8>, Vec<u8>, Option<Vec<u8>>) = db.query_row(
        "SELECT slot,image,anchor,prior FROM sync_replica ORDER BY slot DESC LIMIT 1", [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    if !db.table_exists(None, "sync_rows")? {
        return state();
    }
    readable(db, "SELECT k,v FROM sync_rows")?;
    if db.table_exists(None, "sync_outbox")? {
        readable(db, "SELECT ordinal,intent FROM sync_outbox WHERE status='state'")?;
    }
    let loaded = Rows::load(db, &raw).and_then(|(image, ..)| {
        image.cache(Some(verified))?;
        let expected = image.anchor(&raw)?;
        Ok((image, expected))
    });
    let Ok((mut image, expected)) = loaded else { return state() };
    if slot == 1 {
        let readable = anchor == expected && (saved == Some(&anchor) || saved == prior.as_deref());
        return if readable { Ok(None) } else { state() };
    }
    let local = image.pin.stored.local;
    let captured = image.import_pending(db).is_ok();
    let intact = saved == Some(&expected);
    let pin = saved.is_some_and(|raw| !intact && pin_damaged(raw, &image));
    let owned = credential == Some(local);
    let damage = if !captured || credential.is_none() && saved.is_some()
        || pin && !owned || anchor != expected && !intact {
        LocalDamage::Membership
    } else if pin || anchor != expected {
        use rusqlite::Error::{InvalidColumnType, Utf8Error};
        if !db.table_exists(None, "sync_local_key")? {
            LocalDamage::Membership
        } else {
            match super::super::store::local_keys(db) {
                Ok(_) => LocalDamage::Position,
                Err(InvalidColumnType(..) | Utf8Error(..)) => LocalDamage::Membership,
                Err(e) => return Err(e.into()),
            }
        }
    } else {
        return Ok(None);
    };
    Ok(Some(Found {
        damage,
        drop_pin: damage == LocalDamage::Membership || !intact,
        anchor: (anchor != expected).then_some(expected),
    }))
}

impl Store {
    pub fn replica_damage(&self, credential: Option<Device>) -> Result<Option<LocalDamage>> {
        self.with_replica_connection(|db, pins| {
            Ok(inspect(db, pins.read()?.as_deref(), credential, &self.replica.verified)?.map(|found| found.damage))
        })
    }

    pub fn repair_replica(&self, credential: Option<Device>, approved: LocalDamage) -> Result<bool> {
        if approved != LocalDamage::Position && credential.is_some() {
            return Err(invalid("Remove the sync keys first"));
        }
        let pins = self.pins.clone().ok_or_else(|| invalid("Independent sync pins are required"))?;
        let verified = self.replica.verified.clone();
        let _connection = self.replica_db.lock().unwrap();
        let (drop_pin, active) = self.sync_transaction(move |tx| {
            let saved = pins.read()?;
            let found = inspect(tx, saved.as_deref(), credential, &verified)?.filter(|found| found.damage == approved)
                .ok_or_else(|| super::super::Error("The sync data changed.".into(), StoreFailure::SyncReview))?;
            if found.damage != LocalDamage::Position { super::super::store::repair_local_keys(tx)?; }
            if found.damage == LocalDamage::State {
                schema(tx)?;
                tx.execute_batch("DELETE FROM sync_replica; DELETE FROM sync_rows; DELETE FROM sync_pages;
                    DELETE FROM sync_pace; DELETE FROM sync_outbox WHERE status='state';
                    DELETE FROM sync_restored_copy; DELETE FROM sync_retirement; DELETE FROM sync_removals;
                    DELETE FROM sync_rotation; DELETE FROM sync_rotation_notice; DELETE FROM sync_pair_anchor;")?;
            }
            if let Some(anchor) = found.anchor {
                tx.execute("UPDATE sync_replica SET anchor=?1 WHERE slot=0", [anchor])?;
            }
            Ok((found.drop_pin, installed(tx)?))
        })?;
        self.replica_active.store(active, std::sync::atomic::Ordering::Release);
        Ok(drop_pin)
    }
}
