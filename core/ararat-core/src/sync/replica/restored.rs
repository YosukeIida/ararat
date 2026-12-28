use super::*;

impl Image {
    pub(super) fn matches_commit(&self, proof: &Value) -> Result<bool> {
        if let Some(raw) = &self.attempt {
            return Ok(tuple::<2>(&decode(raw, LOG_LIMIT)?)?[0] == *proof);
        }
        let Some((revision, hash)) = self.receipt else { return Ok(false) };
        Ok(self.revision()?.checked_add(1) == Some(revision)
            && hash_value("manifest", &tuple::<2>(proof)?[1]) == hash)
    }

    fn ahead(&self, proof: &Value) -> Result<bool> {
        let local = self.pin.stored.local;
        let (key, incarnation) = self.pin.member(local)?;
        let [first, second] = tuple(proof)?;
        let (scope, writer, revision) = if second.is_bytes() {
            let [scope, writer, position, hash, time] = tuple(first)?;
            crypto::verify(&key, &crypto::item::statement("ack", first), &fixed(second)?)?;
            natural(time)?;
            if fixed::<32>(hash)? == self.pin.hash() {
                return Ok(false);
            }
            (scope.clone(), fixed::<16>(writer)?, natural(position)?)
        } else {
            if self.matches_commit(proof)? {
                return Ok(false);
            }
            let batch = Batch::from_signed(&key, &encode(first))?;
            let manifest = Manifest::from_signed(&key, &encode(second))?;
            manifest.verify_proof(&key, &batch, proof)?;
            let slot = batch.slot(&key)?;
            if slot.author != local || manifest.signer != local {
                return Ok(false);
            }
            (manifest.scope, slot.incarnation, manifest.revision)
        };
        let current = self.pin.manifest()?;
        Ok(writer == incarnation && revision > current.revision
            && tuple::<6>(&scope)?[..4] == tuple::<6>(&current.scope)?[..4])
    }

    pub(super) fn restored_copy(&self, db: &Connection, pins: &dyn PinStorage) -> Result<bool> {
        let proof: Option<Vec<u8>> = db.query_row(
            "SELECT proof FROM sync_restored_copy WHERE slot=1 AND device=?1 AND typeof(proof)='blob'",
            [self.pin.stored.local], |r| r.get(0),
        ).optional()?;
        let Some(raw) = proof else { return Ok(false) };
        let Some(anchor) = pins.read()? else { return Ok(false) };
        let (_, stored, _): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(&anchor)?;
        if stored.local != self.pin.stored.local || stored.signed != self.pin.stored.signed {
            return Ok(false);
        }
        if decode(&raw, LOG_LIMIT).and_then(|proof| self.ahead(&proof)).unwrap_or(false) {
            return Ok(true);
        }
        db.execute("DELETE FROM sync_restored_copy WHERE device=?1 AND proof=?2",
            params![stored.local, raw])?;
        Ok(false)
    }
}

impl Replica<'_> {
    pub(super) fn inspect_copy_ack(&self, row: &Value) -> Result<()> {
        if !row.is_null() {
            let [highest, _, _] = tuple(row)?;
            if natural(&tuple::<5>(&tuple::<2>(highest)?[0])?[2])? > self.image.revision()? {
                self.inspect_copy_proof(highest)?;
            }
        }
        Ok(())
    }

    pub(super) fn inspect_copy_proof(&self, proof: &Value) -> Result<()> {
        if !self.image.ahead(proof).unwrap_or(false) {
            return Ok(());
        }
        let tx = Transaction::new_unchecked(self.db, TransactionBehavior::Immediate)?;
        let anchor: Vec<u8> = tx.query_row(
            "SELECT anchor FROM sync_replica ORDER BY slot DESC LIMIT 1", [], |r| r.get(0),
        )?;
        if Some(&anchor) != self.anchor.as_ref() || self.pins.read()?.as_ref() != Some(&anchor) {
            return Err(invalid("Stale writer"));
        }
        tx.execute("INSERT OR REPLACE INTO sync_restored_copy VALUES(1,?1,?2)",
            params![self.image.pin.stored.local, encode(proof)])?;
        tx.commit()?;
        Err(crate::sync::Error::restored_writer())
    }
}
