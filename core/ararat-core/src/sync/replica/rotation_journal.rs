use super::*;
use crate::sync::{membership::DeviceKeys, transport::Bootstrap};

#[derive(Serialize, Deserialize, PartialEq)]
pub(super) enum Phase {
    Freeze,
    Writing,
    Committed,
    Superseded,
    Upload,
    Check,
    Renew,
    CancelFreeze,
    Abort(Group),
}

#[derive(Serialize, Deserialize)]
pub(super) struct Job {
    pub tip: Digest,
    pub revision: u64,
    pub seal: Device,
    pub lost: Vec<Device>,
    pub keep: Vec<Device>,
    pub reviewed: Vec<Device>,
    pub phase: Phase,
    pub conflicts: u8,
    pub body: Value,
    pub next: usize,
    pub expires: u64,
}

#[derive(Default)]
pub(super) struct Record(Option<Vec<u8>>);

fn current(db: &Connection) -> Result<Option<Vec<u8>>> {
    Ok(db
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| {
            r.get(0)
        })
        .optional()?)
}

#[cfg(test)]
thread_local! {
    pub(super) static LOCKS: std::cell::RefCell<Vec<std::time::Duration>> = const { std::cell::RefCell::new(Vec::new()) };
}

impl Record {
    pub fn load(db: &Connection) -> Result<Self> {
        Ok(Self(current(db)?))
    }

    pub fn job(&self, signer: &Device) -> Result<Job> {
        let raw = self
            .0
            .as_deref()
            .ok_or_else(|| invalid("No pending rotation"))?;
        let (signature, data) = raw
            .split_at_checked(64)
            .ok_or_else(|| invalid("Incomplete rotation"))?;
        crypto::verify(
            signer,
            &crypto::item::statement("local-rotation", &bytes(data)),
            signature.try_into().unwrap(),
        )?;
        unpack(data)
    }

    fn transaction<'a>(&self, replica: &'a Replica<'_>) -> Result<Transaction<'a>> {
        let tx = Transaction::new_unchecked(replica.db, TransactionBehavior::Immediate)?;
        if current(&tx)? != self.0
            || replica.anchor.is_none()
            || replica.pins.read()? != replica.anchor
            || tx.query_row(
                "SELECT anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
                [],
                |r| r.get::<_, Vec<u8>>(0),
            )? != *replica.anchor.as_ref().unwrap()
        {
            return Err(invalid("Stale rotation writer"));
        }
        Ok(tx)
    }

    fn write(
        &self,
        replica: &Replica<'_>,
        f: impl FnOnce(&Transaction<'_>) -> Result<()>,
    ) -> Result<()> {
        #[cfg(test)]
        let start = std::time::Instant::now();
        let tx = self.transaction(replica)?;
        f(&tx)?;
        tx.commit()?;
        #[cfg(test)]
        LOCKS.with_borrow_mut(|times| times.push(start.elapsed()));
        Ok(())
    }

    pub fn stage(
        &mut self,
        replica: &Replica<'_>,
        signing: &Digest,
        job: &mut Job,
        chunks: &[Vec<u8>],
    ) -> Result<()> {
        job.phase = Phase::Writing;
        self.save(replica, signing, job, true)?;
        for (i, chunk) in chunks.iter().enumerate() {
            self.write(replica, |tx| {
                tx.execute(
                    "INSERT INTO sync_rotation VALUES(?1,?2)",
                    params![i as i64, chunk],
                )?;
                Ok(())
            })?;
        }
        job.phase = Phase::Upload;
        self.save(replica, signing, job, false)
    }

    pub fn save(
        &mut self,
        replica: &Replica<'_>,
        signing: &Digest,
        job: &Job,
        clear: bool,
    ) -> Result<()> {
        let data = pack(job)?;
        let mut raw = crypto::sign(
            signing,
            &crypto::item::statement("local-rotation", &bytes(&data)),
        )
        .to_vec();
        raw.extend(data);
        self.write(replica, |tx| {
            if clear {
                tx.execute("DELETE FROM sync_rotation", [])?;
            }
            tx.execute("INSERT OR REPLACE INTO sync_rotation VALUES(-1,?1)", [&raw])?;
            Ok(())
        })?;
        self.0 = Some(raw);
        Ok(())
    }

    pub fn verified(
        &mut self,
        replica: &Replica<'_>,
        signing: &Digest,
        job: &mut Job,
        outcome: RotationStep,
    ) -> Step {
        job.phase = match outcome {
            RotationStep::Committed(_) => Phase::Committed,
            RotationStep::Superseded => Phase::Superseded,
            _ => return Err(invalid("Unverified rotation").into()),
        };
        self.save(replica, signing, job, false)?;
        Ok(outcome)
    }

    pub fn clear(&self, replica: &Replica<'_>, outcome: RotationStep) -> Step {
        self.write(replica, |tx| {
            tx.execute("DELETE FROM sync_rotation", [])?;
            Ok(())
        })?;
        Ok(outcome)
    }
}

pub(super) fn chunk(db: &Connection, n: usize, expected: &Value) -> Result<Vec<u8>> {
    let raw: Vec<u8> = db.query_row(
        "SELECT data FROM sync_rotation WHERE slot=?1",
        [n as i64],
        |r| r.get(0),
    )?;
    if entry(n, &raw) != *expected {
        return Err(invalid("Saved chunk differs from signed index"));
    }
    Ok(raw)
}

impl Job {
    pub fn review(
        client: &Client<'_>,
        epoch: &Epoch,
        signer: Device,
        content: &Digest,
        selection: RecoverySelection<'_>,
        reviewed: &[Device],
    ) -> Result<Self> {
        let roster = epoch.roster();
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let job = Job {
            tip: epoch.roster_tip(),
            revision: epoch.revision(),
            seal: roster
                .tip()
                .members
                .get(&signer)
                .ok_or_else(|| invalid("Missing sponsor"))?
                .seal,
            lost: selection.lost.to_vec(),
            keep: selection.keep.to_vec(),
            reviewed: reviewed.to_vec(),
            phase: Phase::Freeze,
            conflicts: 0,
            body: Value::Null,
            next: 0,
            expires: 0,
        };
        let (_, candidates) = Proposal::survivors(epoch, signer, selection)?;
        if !client.matches_state(epoch.group(), epoch.generation())
            || roster.tip().hash != job.tip
            || crypto::public_key(&read) != roster.read_key(roster.tip())
            || candidates != reviewed
        {
            return Err(invalid("Rotation review does not match verified roster"));
        }
        Ok(job)
    }

    pub fn confirmed(
        &self,
        epoch: &Epoch,
        keys: &DeviceKeys,
        bootstrap: Bootstrap,
    ) -> Result<Option<RotationStep>> {
        let [roster, boxes, ..] = tuple::<7>(&self.body)?;
        let candidate = keys.candidate()?;
        let verified = Roster::verify(
            &bootstrap.revisions,
            epoch.group(),
            epoch.generation(),
            epoch.roster().genesis_key,
        )?;
        let tip = verified.tip();
        if bootstrap.epoch != tip.epoch || verified.revision(self.revision)?.hash != self.tip {
            return Err(invalid("Rotation differs from verified roster"));
        }
        if tip.hash == self.tip {
            return Ok(None);
        }
        let committed = verified.revision(self.revision + 1)?;
        if committed.hash != digest(binary(roster)?) {
            return Ok(None);
        }
        if committed.epoch != verified.revision(self.revision)?.epoch + 1 {
            return Err(invalid("Unexpected rotation epoch"));
        }
        if tip.epoch != committed.epoch {
            return Ok(Some(RotationStep::Superseded));
        }
        for delivery in list(boxes)? {
            let [recipient, data] = tuple(delivery)?;
            if fixed::<32>(recipient)? == candidate.id {
                let opened = verified.open_handoff(
                    tip.epoch,
                    &candidate.id,
                    &keys.sealing,
                    binary(data)?,
                )?;
                let secrets = EpochSecrets {
                    content: Zeroizing::new(opened[1]),
                    recovery: Zeroizing::new(opened[0]),
                };
                if secrets.verifiers(epoch.group(), tip.epoch) != tip.verifiers[..4] {
                    return Err(invalid("Handoff keys do not match the signed verifiers"));
                }
                return Ok(Some(RotationStep::Committed(secrets)));
            }
        }
        Err(invalid("Missing sponsor handoff"))
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RotationStatus {
    Pending,
    Committed(Digest),
    Superseded(Digest),
    Unseen(Digest),
}

impl Record {
    fn status(&self, replica: &Replica<'_>, keys: &DeviceKeys) -> Result<Option<RotationStatus>> {
        let candidate = keys.candidate()?;
        if candidate.id != replica.image.pin.stored.local {
            return Err(invalid("Rotation device changed"));
        }
        if self.0.is_none() {
            let hash = replica
                .db
                .query_row(
                    "SELECT hash FROM sync_rotation_notice WHERE device=?1",
                    [candidate.id],
                    |r| r.get(0),
                )
                .optional()?;
            return Ok(hash.map(RotationStatus::Unseen));
        }
        let job = self.job(&candidate.sign)?;
        if candidate.seal != job.seal {
            return Err(invalid("Rotation key changed"));
        }
        let hash = || -> Result<_> { Ok(digest(binary(&tuple::<7>(&job.body)?[0])?)) };
        Ok(Some(match job.phase {
            Phase::Committed => RotationStatus::Committed(hash()?),
            Phase::Superseded => RotationStatus::Superseded(hash()?),
            _ => RotationStatus::Pending,
        }))
    }
}

impl Replica<'_> {
    pub fn rotation_status(&self, keys: &DeviceKeys) -> Result<Option<RotationStatus>> {
        Record::load(self.db)?.status(self, keys)
    }

    pub fn rotation_installed(&self, keys: &DeviceKeys, hash: Digest) -> Result<()> {
        let record = Record::load(self.db)?;
        let notify = match record.status(self, keys)? {
            Some(RotationStatus::Committed(h)) if h == hash => true,
            Some(RotationStatus::Superseded(h)) if h == hash => false,
            _ => {
                return Err(invalid(
                    "Rotation installation does not match verified switch",
                ));
            }
        };
        record.write(self, |tx| {
            tx.execute("DELETE FROM sync_rotation", [])?;
            if notify {
                tx.execute(
                    "INSERT OR REPLACE INTO sync_rotation_notice VALUES(?1,?2)",
                    params![self.image.pin.stored.local, hash],
                )?;
            }
            Ok(())
        })
    }

    pub fn rotation_phrase_seen(&self, hash: Digest) -> Result<()> {
        Record::load(self.db)?.write(self, |tx| {
            tx.execute(
                "DELETE FROM sync_rotation_notice WHERE device=?1 AND hash=?2",
                params![self.image.pin.stored.local, hash],
            )?;
            Ok(())
        })
    }
}
