use super::*;
use crate::sync::{membership::DeviceKeys, transport::{Bootstrap, MAX_ROTATION_LEASE_FROM_SIGNATURE}};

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
    RejectedAdd,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Job {
    #[serde(default)]
    pub approval: Option<Digest>,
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
pub(super) struct Record(Option<Vec<u8>>, bool);

impl Record {
    pub(super) fn recovery(db: &Connection, rejoin: bool) -> Result<Self> {
        Ok(Self(current(db, rejoin)?, rejoin))
    }

    fn delete(&self, tx: &Transaction<'_>) -> Result<()> {
        tx.execute("DELETE FROM sync_rotation WHERE (slot < -1) = ?1", [self.1])?;
        Ok(())
    }

    fn slot(&self, n: i64) -> i64 {
        if self.1 { -3 - n } else { n }
    }
}

fn current(db: &Connection, rejoin: bool) -> Result<Option<Vec<u8>>> {
    Ok(db
        .query_row("SELECT data FROM sync_rotation WHERE slot=?1", [if rejoin { -2 } else { -1 }], |r| {
            r.get(0)
        })
        .optional()?)
}

#[cfg(test)]
thread_local! {
    pub(super) static LOCKS: std::cell::RefCell<Vec<std::time::Duration>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(super) trait Writer {
    fn transaction(&self) -> Result<Transaction<'_>>;
}

impl Writer for Replica<'_> {
    fn transaction(&self) -> Result<Transaction<'_>> {
        let tx = Transaction::new_unchecked(self.db, TransactionBehavior::Immediate)?;
        if self.anchor.is_none()
            || self.pins.read()? != self.anchor
            || tx.query_row(
                "SELECT anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
                [],
                |r| r.get::<_, Vec<u8>>(0),
            )? != *self.anchor.as_ref().unwrap()
        {
            return Err(invalid("Stale rotation writer"));
        }
        Ok(tx)
    }
}

impl Record {
    pub fn finish_recovery(&self, replica: &Replica<'_>, notice: Option<Digest>) -> Result<()> {
        let raw = self.0.as_deref().ok_or_else(|| invalid("Missing recovery journal"))?;
        let tx = replica.transaction()?;
        Replica::rotation_installed(&tx, replica.image.pin.stored.local, Some((digest(raw), notice)))?;
        tx.commit()?;
        Ok(())
    }

    pub fn pending(&self) -> bool { self.0.is_some() }

    pub(super) fn fingerprint(&self) -> Option<Digest> {
        self.0.as_deref().map(digest)
    }

    pub fn load(db: &Connection) -> Result<Self> {
        Self::recovery(db, false)
    }

    pub(super) fn removed_by(&self, roster: &Roster) -> Result<bool> {
        for (index, admission) in roster.revisions.iter().enumerate().skip(1) {
            for (id, member) in &admission.members {
                if roster.admission_revision(id) != Some(index as u64 + 1)
                    || !roster.admitted_by_recovery(id) || roster.tip().members.contains_key(id) {
                    continue;
                }
                let Ok(job) = self.job(&member.sign) else { continue };
                if job.approval.is_some() && matches!(job.phase, Phase::Freeze | Phase::Check | Phase::RejectedAdd | Phase::Committed)
                    && job.revision == index as u64 && job.tip == roster.revision(job.revision)?.hash
                    && job.seal == member.seal {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    pub(super) fn verify_orphan(&self, roster: &Roster, seconds: u64, lost: &[Device]) -> Result<bool> {
        let blocked = || invalid("Finish the pending recovery first");
        let expired = |expires: u64| {
            seconds >= expires || expires > seconds.saturating_add(MAX_ROTATION_LEASE_FROM_SIGNATURE)
        };
        let raw = self.0.as_deref().ok_or_else(blocked)?;
        let Some(data) = raw.get(64..) else { return Ok(false) };
        let Ok(job) = unpack::<Job>(data) else { return Ok(false) };
        if job.approval.is_none() {
            return Err(blocked());
        }
        let parent = match roster.revision(job.revision) {
            Ok(parent) if parent.hash == job.tip => parent,
            _ => return Ok(false),
        };
        if let Ok(next) = roster.revision(job.revision.saturating_add(1))
            && let Some((id, _)) = next.members.iter()
                .find(|(id, member)| !parent.members.contains_key(*id) && member.seal == job.seal)
        {
            if !roster.admitted_by_recovery(id) { return Err(blocked()); }
            if !roster.tip().members.contains_key(id) { return Ok(false); }
            if lost.contains(id) { return Ok(true); }
            return Err(invalid(&format!(
                "Earlier recovery joined {}", crate::sync::transport::base64url(id)
            )));
        }
        if matches!(job.phase, Phase::Freeze | Phase::Abort(_)) && matches!(job.shape(), Ok(JobBody::Short)) {
            return if expired(job.expires) { Ok(false) } else { Err(blocked()) };
        }
        let entry = match job.shape() {
            Ok(JobBody::Full([entry, ..])) => entry,
            _ => return Err(blocked()),
        };
        let Ok(proposed) = roster.with_proposal(job.revision, binary(entry)?) else { return Ok(false) };
        let (id, member) = proposed.tip().members.iter()
            .find(|(id, _)| !parent.members.contains_key(*id)).ok_or_else(blocked)?;
        if !proposed.admitted_by_recovery(id) || member.seal != job.seal {
            return Err(blocked());
        }
        if self.job(&member.sign).is_err() { return Ok(false); }
        if roster.admission_hash(id).is_none() && job.phase != Phase::Committed && (job.tip != roster.tip().hash
            || job.lost.is_empty() || job.expires > 0 && expired(job.expires)) {
            return Ok(false);
        }
        Err(blocked())
    }

    pub(super) fn discard_orphan(&mut self, pending: &impl Writer) -> Result<()> {
        self.clear(pending, RotationStep::Review)?;
        self.0 = None;
        Ok(())
    }

    pub fn job(&self, signer: &Device) -> Result<Job> {
        let raw = self
            .0
            .as_deref()
            .ok_or_else(|| invalid("No pending rotation"))?;
        let unreadable = || invalid("Unreadable sync record");
        let (signature, data) = raw.split_at_checked(64).ok_or_else(unreadable)?;
        crypto::verify(
            signer,
            &crypto::item::statement("local-rotation", &bytes(data)),
            signature.try_into().unwrap(),
        ).map_err(|_| unreadable())?;
        unpack(data).map_err(|_| unreadable())
    }

    fn write(
        &self,
        replica: &impl Writer,
        f: impl FnOnce(&Transaction<'_>) -> Result<()>,
    ) -> Result<()> {
        #[cfg(test)]
        let start = std::time::Instant::now();
        let tx = replica.transaction()?;
        if current(&tx, self.1)? != self.0 {
            return Err(invalid("Stale rotation writer"));
        }
        f(&tx)?;
        tx.commit()?;
        #[cfg(test)]
        LOCKS.with_borrow_mut(|times| times.push(start.elapsed()));
        Ok(())
    }

    pub fn stage(
        &mut self,
        replica: &impl Writer,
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
                    params![self.slot(i as i64), chunk],
                )?;
                Ok(())
            })?;
        }
        job.phase = Phase::Upload;
        self.save(replica, signing, job, false)
    }

    pub fn save(
        &mut self,
        replica: &impl Writer,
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
                self.delete(tx)?;
            }
            tx.execute("INSERT OR REPLACE INTO sync_rotation VALUES(?1,?2)", params![self.slot(-1), &raw])?;
            Ok(())
        })?;
        self.0 = Some(raw);
        Ok(())
    }

    pub fn verified(
        &mut self,
        replica: &impl Writer,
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

    pub fn clear(&self, replica: &impl Writer, outcome: RotationStep) -> Step {
        self.write(replica, |tx| {
            self.delete(tx)?;
            Ok(())
        })?;
        Ok(outcome)
    }
}

pub(super) fn chunk(db: &Connection, n: usize, expected: &Value, rejoin: bool) -> Result<Vec<u8>> {
    let raw: Vec<u8> = db.query_row(
        "SELECT data FROM sync_rotation WHERE slot=?1",
        [if rejoin { -3 - n as i64 } else { n as i64 }],
        |r| r.get(0),
    )?;
    if entry(n, &raw) != *expected {
        return Err(invalid("Saved chunk differs from signed index"));
    }
    Ok(raw)
}

pub(super) enum JobBody<'a> {
    Short,
    Digest(&'a Value),
    Full(&'a [Value; 7]),
}

impl Job {
    pub(super) fn shape(&self) -> Result<JobBody<'_>> {
        if tuple::<2>(&self.body).is_ok() {
            return Ok(JobBody::Short);
        }
        if let Ok([digest, _, _]) = tuple::<3>(&self.body) {
            return Ok(JobBody::Digest(digest));
        }
        tuple::<7>(&self.body).map(JobBody::Full)
    }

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
            approval: None,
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
    Pending(Option<Vec<Device>>),
    Committed(Digest),
    Superseded(Digest),
    Unseen(Digest),
}

impl Record {
    fn status(&self, replica: &Replica<'_>, keys: &DeviceKeys) -> Result<Option<RotationStatus>> {
        let candidate = keys.candidate()?;
        if candidate.id != replica.image.pin.stored.local {
            return Err(crate::sync::Error::unreadable_sync());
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
        let Ok(job) = self.job(&candidate.sign) else { return Ok(Some(RotationStatus::Pending(None))) };
        if candidate.seal != job.seal {
            return Err(invalid("Rotation key changed"));
        }
        let hash = || -> Result<_> { Ok(digest(binary(&tuple::<7>(&job.body)?[0])?)) };
        Ok(Some(match job.phase {
            Phase::Committed => RotationStatus::Committed(hash()?),
            Phase::Superseded => RotationStatus::Superseded(hash()?),
            _ => RotationStatus::Pending(Some(job.lost)),
        }))
    }
}

impl Replica<'_> {
    pub fn can_cancel_rotation(&self, keys: &DeviceKeys) -> Result<bool> {
        let record = Record::load(self.db)?;
        Ok(record.pending() && record.job(&keys.candidate()?.sign).map_or(true, |job| matches!(job.phase,
            Phase::Freeze | Phase::Writing | Phase::Upload | Phase::Renew)))
    }

    pub fn rotation_status(&self, keys: &DeviceKeys) -> Result<Option<RotationStatus>> {
        Record::load(self.db)?.status(self, keys)
    }

    pub(in crate::sync::replica) fn resolve_rotation(&self, roster: &Roster) -> Result<Option<(Digest, Option<Digest>)>> {
        let record = Record::load(self.db)?;
        let Some(raw) = &record.0 else { return Ok(None) };
        let local = self.image.pin.stored.local;
        let signer = roster.tip().members.get(&local).ok_or_else(|| invalid("Missing sponsor"))?;
        let Ok(job) = record.job(&signer.sign) else {
            let epoch = roster.tip().epoch;
            let notice = roster.revisions.iter().find(|r| r.epoch == epoch).map(|r| r.hash);
            return Ok(Some((digest(raw), notice)));
        };
        let prior = roster.revision(job.revision)?;
        let next = roster.revision(job.revision.checked_add(1).ok_or_else(|| invalid("Invalid rotation revision"))?)?;
        let own = match job.phase {
            Phase::Freeze | Phase::CancelFreeze => false,
            Phase::Abort(_) if tuple::<2>(&job.body).is_ok() => false,
            _ => digest(binary(&tuple::<7>(&job.body)?[0])?) == next.hash,
        };
        if prior.hash != job.tip || signer.seal != job.seal
            || (matches!(job.phase, Phase::Committed | Phase::Superseded) && !own)
            || (job.phase == Phase::Superseded && next.epoch == roster.tip().epoch)
        {
            return Err(invalid("Rotation differs from verified roster"));
        }
        Ok(Some((digest(raw), ((own || next.author == local) && next.epoch == roster.tip().epoch).then_some(next.hash))))
    }

    pub(in crate::sync::replica) fn release_orphan_recovery(
        tx: &Transaction<'_>, rejoin: bool, roster: &Roster, seconds: u64,
    ) -> Result<()> {
        let record = Record::recovery(tx, rejoin)?;
        if record.pending() {
            record.verify_orphan(roster, seconds, &[])?;
            record.delete(tx)?;
        }
        Ok(())
    }

    pub(in crate::sync::replica) fn check_rotation(tx: &Transaction<'_>, expected: Option<Digest>) -> Result<()> {
        if current(tx, false)?.as_deref().map(digest) != expected {
            return Err(invalid("Stale rotation writer"));
        }
        Ok(())
    }

    pub(in crate::sync::replica) fn rotation_installed(tx: &Transaction<'_>, local: Device, expected: Option<(Digest, Option<Digest>)>) -> Result<()> {
        Self::check_rotation(tx, expected.map(|v| v.0))?;
        if let Some((_, notice)) = expected {
            tx.execute("DELETE FROM sync_rotation_notice WHERE device=?1", [local])?;
            tx.execute("DELETE FROM sync_rotation WHERE slot>=-1", [])?;
            if let Some(hash) = notice {
                tx.execute(
                    "INSERT OR REPLACE INTO sync_rotation_notice VALUES(?1,?2)",
                    params![local, hash],
                )?;
            }
        }
        Ok(())
    }

    pub(in crate::sync::replica) fn carry_rotation_notice(&self, epoch: &Epoch, new: Device) -> Result<()> {
        self.db.execute("DELETE FROM sync_rotation_notice WHERE device=?1", [new])?;
        let local = self.image.pin.stored.local;
        let Some(current) = epoch.roster().revisions.iter().find(|r| r.epoch == epoch.epoch()).map(|r| r.hash) else {
            return Ok(());
        };
        let own = Record::load(self.db)?.job(&self.image.pin.member(local)?.0)
            .and_then(|job| Ok(digest(binary(&tuple::<7>(&job.body)?[0])?) == current)).unwrap_or(false);
        self.db.execute(
            "INSERT OR REPLACE INTO sync_rotation_notice SELECT ?1,?2 WHERE ?3
                OR EXISTS(SELECT 1 FROM sync_rotation_notice WHERE device=?4 AND hash=?2)",
            params![new, current, own, local],
        )?;
        Ok(())
    }

    pub fn check_rotation_phrase(
        &self, keys: &DeviceKeys, epoch: &Epoch, secrets: &EpochSecrets, notice: Option<Digest>,
    ) -> Result<()> {
        self.ensure_running()?;
        self.check_sponsor(epoch, keys.candidate()?.id)?;
        let roster = epoch.roster();
        let current = roster.revisions.iter().find(|r| r.epoch == epoch.epoch()).map(|r| r.hash);
        let allowed = match self.rotation_status(keys)? {
            None => notice.is_none(),
            Some(RotationStatus::Unseen(hash)) => current == Some(hash) && notice == current,
            _ => false,
        };
        if !allowed || self.image.handoff.is_some() || epoch.roster_tip() != roster.tip().hash
            || secrets.verifiers(epoch.group(), epoch.epoch()) != roster.tip().verifiers[..4]
        {
            return Err(invalid("Finish syncing before showing the recovery phrase"));
        }
        Ok(())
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
