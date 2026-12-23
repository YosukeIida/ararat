use super::*;
use crate::storage::Store;
use crate::sync::{
    initial::{Choices, Preview},
    membership::{AdmissionTarget, RecoveryOffer},
};
use std::{path::Path, sync::Arc};

#[derive(Serialize, Deserialize)]
pub struct RecoveryPlan {
    auth: RecoveryAuthorization,
    generation: Group,
    genesis: Device,
    device: Device,
    approval: Digest,
    parent: Digest,
    lost: Vec<Device>,
    keep: Vec<Device>,
    reviewed: Vec<Device>,
}

pub enum RecoveryStep {
    Pending,
    Review,
    Joined(Recovered),
}

pub struct Recovered {
    pub epoch: Epoch,
    pub secrets: EpochSecrets,
    device: Device,
    head: Value,
    parent: Digest,
    approval: Digest,
}

struct Pending<'a>(&'a Connection, &'a dyn PinStorage);

impl saved::Writer for Pending<'_> {
    fn transaction(&self) -> Result<Transaction<'_>> {
        let tx = Transaction::new_unchecked(self.0, TransactionBehavior::Immediate)?;
        creator::retired(&tx, self.1)?;
        Ok(tx)
    }
}

impl RecoveryCandidate<'_> {
    pub fn plan(
        &self,
        offer: &RecoveryOffer,
        keys: &DeviceKeys,
        selection: RecoverySelection<'_>,
        reviewed: &[Device],
        approval: Digest,
    ) -> Result<RecoveryPlan> {
        let candidate = keys.candidate()?;
        let epoch = &self.epoch;
        let auth = offer.authorization();
        if auth.scope()
            != (
                epoch.group(),
                epoch.epoch(),
                epoch.revision(),
                epoch.roster_tip(),
            )
            || offer.secrets.verifiers(epoch.group(), epoch.epoch())
                != epoch.roster().tip().verifiers[..4]
            || offer.genesis != epoch.roster().genesis_key
            || candidate.id != self.current.pin.stored.local
            || candidate.admitted(epoch.roster())?
        {
            return Err(StoreError::join_changed());
        }
        let expected = if selection.lost.is_empty() {
            if !selection.keep.is_empty() || epoch.roster().active_devices().len() >= MAX_MEMBERS {
                return Err(invalid("Recovery needs a free slot or an explicit removal"));
            }
            vec![]
        } else {
            Proposal::recovery_members(
                epoch,
                candidate,
                RecoverySelection {
                    lost: selection.lost,
                    keep: selection.keep,
                },
            )?
            .1
        };
        if expected != reviewed {
            return Err(StoreError::join_changed());
        }
        Ok(RecoveryPlan {
            auth,
            generation: epoch.generation(),
            genesis: epoch.roster().genesis_key,
            device: candidate.id,
            approval,
            parent: self.current.pin.hash(),
            lost: selection.lost.to_vec(),
            keep: selection.keep.to_vec(),
            reviewed: expected,
        })
    }

    pub fn stage(
        self,
        plan: &RecoveryPlan,
        store: &Store,
        keys: &DeviceKeys,
        offer: &RecoveryOffer,
        backup: &Path,
        choices: &Choices,
    ) -> Result<()> {
        self.stage_with(plan, store, keys, offer, backup, choices, || Ok(()))
    }

    pub fn stage_with(
        self,
        plan: &RecoveryPlan,
        store: &Store,
        keys: &DeviceKeys,
        offer: &RecoveryOffer,
        backup: &Path,
        choices: &Choices,
        save: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let preview = self.preview(backup, choices)?;
        let checked = self.plan(
            offer,
            keys,
            plan.selection(),
            &plan.reviewed,
            preview.approved_content,
        )?;
        if !preview.ready()
            || !store.replica_backup_matches(backup)?
            || store.sync_enabled()
            || checked.approval != plan.approval
            || checked.parent != plan.parent
            || checked.auth.scope() != plan.auth.scope()
            || checked.genesis != plan.genesis
            || checked.auth.locator() != plan.auth.locator()
        {
            return Err(StoreError::join_changed());
        }
        let epoch = &self.epoch;
        let client = self.current.client;
        plan.check(client, keys)?;
        let mut job = Job {
            approval: Some(plan.approval),
            tip: epoch.roster_tip(),
            revision: epoch.revision(),
            seal: keys.candidate()?.seal,
            lost: plan.lost.clone(),
            keep: plan.keep.clone(),
            reviewed: plan.reviewed.clone(),
            phase: Phase::Freeze,
            conflicts: 0,
            body: Value::Null,
            next: 0,
            expires: 0,
        };
        let parent = self.current.pin.manifest()?;
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let pending = Pending(db, pins);
            let old = creator::retired(db, pins)?;
            if let Some(prior) = &old {
                prior.check_rejoin(epoch.group(), parent.revision, plan.parent, plan.device)?;
            }
            let mut record = Record::recovery(db, old.is_some())?;
            if record.pending() {
                let previous = record.job(&keys.candidate()?.sign)?;
                if previous.phase != Phase::Check
                    || previous.approval.is_none()
                    || previous.seal != job.seal
                    || epoch.roster().revision(previous.revision)?.hash != previous.tip
                    || epoch.roster().admission_revision(&plan.device).is_some()
                {
                    return Err(invalid("Finish the pending recovery first"));
                }
            }
            save()?;
            if plan.lost.is_empty() {
                let admission = keys.admit(&AdmissionTarget::current(epoch), None)?;
                let proposal = Proposal::add(epoch, &offer.secrets, admission, None)?;
                let tip = digest(&proposal.roster);
                let head = Manifest {
                    scope: array([
                        uint(2),
                        bytes(epoch.generation()),
                        bytes(epoch.group()),
                        uint(epoch.epoch()),
                        uint(epoch.revision() + 1),
                        bytes(tip),
                    ]),
                    revision: parent
                        .revision
                        .checked_add(1)
                        .ok_or_else(|| invalid("Revision exhausted"))?,
                    positions: parent.positions,
                    root: parent.root,
                    transition: tip,
                    parent: Some(plan.parent),
                    signer: plan.device,
                }
                .sign(&keys.signing)?;
                job.body = array([
                    bytes(&proposal.roster),
                    proposal.handoffs(),
                    Value::Null,
                    Value::Null,
                    Value::Null,
                    head,
                    Value::Null,
                ]);
                job.phase = Phase::Upload;
                return record.save(&pending, &keys.signing, &job, true);
            }
            let (members, _) =
                Proposal::recovery_members(epoch, keys.candidate()?, plan.selection())?;
            let secrets = EpochSecrets::generate()?;
            let current = self.current;
            let replica = Replica::new_install(
                db,
                pins,
                current.pin,
                current.directory,
                current.map,
                current.state,
            )?;
            let payload =
                replica
                    .image
                    .base(&offer.secrets.content, &secrets.content, crypto::random)?;
            let mut tree = Tree::default();
            for (id, desc, rev) in &payload.directory.entries {
                if rev.is_none() {
                    tree.set(*id, Some(desc))?;
                }
            }
            job.body = array([bytes(plan.parent), uint(payload.size())]);
            let now = client.time()?;
            record.save(&pending, &keys.signing, &job, true)?;
            let lease = match client.freeze_rotation(
                job.tip,
                plan.parent,
                payload.size(),
                Some(&plan.auth),
                now,
            ) {
                Ok(lease) => lease,
                Err(error @ StoreError(_, Http(409 | 507, _))) => {
                    record.clear(&pending, RotationStep::Review)?;
                    return Err(if matches!(error.1, Http(409, _)) {
                        StoreError::join_changed()
                    } else {
                        error
                    });
                }
                Err(e) => return Err(e),
            };
            let base = payload.bind(&lease)?;
            let (proposal, capsule) = Proposal::recovery_entry(
                epoch,
                &members,
                &secrets,
                base.directory.base,
                keys,
                &plan.auth,
            )?;
            job.body = switch_body(
                client,
                epoch,
                &replica.image.pin,
                &base,
                &members,
                proposal,
                lease.id,
                capsule,
                tree.root(),
            )?;
            job.expires = lease.expires;
            record.stage(&pending, &keys.signing, &mut job, &base.chunks)
        })
    }
}

impl RecoveryPlan {
    fn selection(&self) -> RecoverySelection<'_> {
        RecoverySelection {
            lost: &self.lost,
            keep: &self.keep,
        }
    }

    fn check(&self, client: &Client<'_>, keys: &DeviceKeys) -> Result<()> {
        let candidate = keys.candidate()?;
        if !client.matches_state(self.auth.scope().0, self.generation)
            || candidate.id != self.device
            || crypto::public_key(&client.signing) != candidate.sign
        {
            return Err(invalid("Recovery client changed"));
        }
        Ok(())
    }

    fn confirmed(
        &self,
        client: &Client<'_>,
        keys: &DeviceKeys,
        operator: &Device,
        job: &Job,
    ) -> Result<Option<Recovered>> {
        let (group, old_epoch, revision, hash) = self.auth.scope();
        let bootstrap = client.replica_bootstrap(client.time()?, operator)?;
        let roster = Roster::verify(&bootstrap.revisions, group, self.generation, self.genesis)?;
        let tip = roster.tip();
        if tip.hash != bootstrap.tip
            || tip.epoch != bootstrap.epoch
            || roster.revision(revision)?.hash != hash
        {
            return Err(invalid("Unexpected recovery roster"));
        }
        if tip.hash == hash {
            return Ok(None);
        }
        let [entry, _, _, _, _, head, _] = tuple(&job.body)?;
        let entry = digest(binary(entry)?);
        if roster.revision(revision + 1)?.hash != entry || !keys.candidate()?.admitted(&roster)? {
            return Err(StoreError::join_changed());
        }
        let rotated = !self.lost.is_empty();
        let next = tip.epoch;
        if roster.revision(revision + 1)?.epoch != old_epoch + u64::from(rotated) {
            return Err(StoreError::join_changed());
        }
        let delivery = bootstrap
            .handoff
            .ok_or_else(|| invalid("Missing recovery handoff"))?;
        let opened = roster.open_handoff(next, &self.device, &keys.sealing, &delivery)?;
        let secrets = EpochSecrets {
            content: Zeroizing::new(opened[1]),
            recovery: Zeroizing::new(opened[0]),
        };
        if secrets.verifiers(group, next) != tip.verifiers[..4] {
            return Err(invalid("Invalid recovery handoff"));
        }
        Ok(Some(Recovered {
            epoch: Epoch::from_roster(Arc::new(roster), next, &secrets.content)?,
            secrets,
            device: self.device,
            head: head.clone(),
            parent: self.parent,
            approval: self.approval,
        }))
    }

    pub fn cancel(&self, store: &Store, keys: &DeviceKeys) -> Result<()> {
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let record = Record::recovery(db, creator::retired(db, pins)?.is_some())?;
            let candidate = keys.candidate()?;
            if candidate.id != self.device { return Err(invalid("Wrong recovery candidate")); }
            if record.pending() {
                let job = record.job(&candidate.sign)?;
                if job.approval != Some(self.approval) || job.tip != self.auth.scope().3
                    || !matches!(job.phase, Phase::Freeze | Phase::Writing | Phase::Upload) {
                    return Err(invalid("Confirm recovery status before cancelling"));
                }
                record.clear(&Pending(db, pins), RotationStep::Review)?;
            }
            Ok(())
        })
    }

    pub fn advance(
        &self,
        store: &Store,
        client: &Client<'_>,
        keys: &DeviceKeys,
        operator: &Device,
        backup: &Path,
    ) -> Result<RecoveryStep> {
        self.check(client, keys)?;
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let pending = Pending(db, pins);
            let rejoin = installed(db)? && creator::retired(db, pins).is_ok_and(|r| r.is_some());
            let mut record = Record::recovery(db, rejoin)?;
            if !record.pending() {
                saved::Writer::transaction(&pending)?.rollback()?;
                return Ok(RecoveryStep::Review);
            }
            let mut job = record.job(&keys.candidate()?.sign)?;
            let (_, _, revision, tip) = self.auth.scope();
            if job.tip != tip
                || job.revision != revision
                || job.approval != Some(self.approval)
                || job.seal != keys.candidate()?.seal
                || job.lost != self.lost
                || job.keep != self.keep
                || job.reviewed != self.reviewed
            {
                return Err(invalid("Recovery confirmation changed"));
            }
            if job.phase == Phase::Committed && installed(db)? && !rejoin {
                if Replica::open(db, pins)?.image.pin.stored.local != self.device {
                    return Err(invalid("Wrong installed recovery device"));
                }
            } else {
                saved::Writer::transaction(&pending)?.rollback()?;
            }
            let now = client.time()?;
            let auth = Some(&self.auth);
            if matches!(job.phase, Phase::Check | Phase::Committed) {
                if let Some(done) = self.confirmed(client, keys, operator, &job)? {
                    if job.phase != Phase::Committed {
                        job.phase = Phase::Committed;
                        record.save(&pending, &keys.signing, &job, false)?;
                    }
                    return Ok(RecoveryStep::Joined(done));
                }
                if job.phase == Phase::Committed {
                    return Err(invalid("Missing confirmed recovery"));
                }
                job.phase = Phase::Renew;
            }
            let review = |lease| {
                if let Some(id) = lease {
                    match client.abort_rotation(id, auth, now) {
                        Ok(()) | Err(StoreError(_, Http(401 | 409, _))) => {}
                        Err(e) => return Err(e),
                    }
                }
                record.clear(&pending, RotationStep::Review)?;
                Ok(RecoveryStep::Review)
            };
            if job.phase == Phase::Freeze {
                let [hash, size] = tuple(&job.body)?;
                return match client.freeze_rotation(tip, fixed(hash)?, number(size)?, auth, now) {
                    Ok(lease) => review(Some(lease.id)),
                    Err(StoreError(_, Http(401 | 409, _))) => review(None),
                    Err(e) => Err(e),
                };
            }
            let [entry, _, lease, index, ..] = tuple::<7>(&job.body)?;
            let id = (!lease.is_null()).then(|| fixed::<16>(lease)).transpose()?;
            if job.phase == Phase::Writing {
                return review(id);
            }
            if let Some(id) = id {
                let entries = list(&tuple::<7>(index)?[6])?;
                if job.phase == Phase::Renew || now.saturating_add(120) >= job.expires {
                    let (expires, next) = match client.renew_rotation_stage(id, auth, now) {
                        Err(StoreError(_, Http(401 | 409, _))) => return review(None),
                        other => other?,
                    };
                    if next > entries.len() as u64 {
                        return Err(invalid("Invalid recovery cursor"));
                    }
                    job.next = next as usize;
                    job.expires = expires;
                    job.phase = Phase::Upload;
                    record.save(&pending, &keys.signing, &job, false)?;
                    return Ok(RecoveryStep::Pending);
                }
                if let Some(expected) = entries.get(job.next) {
                    let chunk = saved::chunk(db, job.next, expected, rejoin)?;
                    match client.upload_rotation(id, job.next as u64, &chunk, auth, now) {
                        Ok(()) => job.next += 1,
                        Err(StoreError(_, Http(401, _))) => return review(None),
                        Err(StoreError(_, Http(409, _))) => job.phase = Phase::Renew,
                        Err(e) => return Err(e),
                    }
                    record.save(&pending, &keys.signing, &job, false)?;
                    return Ok(RecoveryStep::Pending);
                }
            }
            if !store.replica_backup_matches(backup)? {
                return review(id);
            }
            let expected = array([uint(revision + 1), bytes(digest(binary(entry)?))]);
            job.phase = Phase::Check;
            record.save(&pending, &keys.signing, &job, false)?;
            let result = if id.is_some() {
                client
                    .rotation_request("switch", job.body.clone(), auth, now)
                    .map(|r| r.0)
            } else {
                client.admit_recovered(&self.auth, &job.body, now)
            };
            match result {
                Ok(receipt) if receipt == expected => Ok(RecoveryStep::Pending),
                Ok(_) => Err(invalid("Invalid recovery receipt")),
                Err(error @ StoreError(_, Http(507 | 429, _))) => {
                    job.phase = Phase::Upload;
                    record.save(&pending, &keys.signing, &job, false)?;
                    Err(error)
                }
                Err(StoreError(_, Http(401 | 409, _))) => {
                    match self.confirmed(client, keys, operator, &job) {
                        Ok(Some(_)) => return Ok(RecoveryStep::Pending),
                        Ok(None) => {}
                        Err(StoreError(_, Http(401, _))) => return Ok(RecoveryStep::Review),
                        Err(error) => return Err(error),
                    }
                    record.clear(&pending, RotationStep::Review)?;
                    Ok(RecoveryStep::Review)
                }
                Err(e) => Err(e),
            }
        })
    }
}

impl Recovered {
    fn current<'a>(
        &self,
        client: &'a Client<'a>,
        download: &mut JoinDownload,
    ) -> Result<Creator<'a>> {
        if !client.matches_state(self.epoch.group(), self.epoch.generation())
            || digest(&crypto::public_key(&client.signing)) != self.device
        {
            return Err(invalid("Wrong recovery device"));
        }
        let current = Creator::read_current(
            client,
            &self.epoch,
            &self.secrets.content,
            download,
            AdmissionTarget::current(&self.epoch),
            None,
            false,
            Some(&self.head),
        )?;
        *download = JoinDownload::default();
        if current.pin.manifest()?.revision < natural(&tuple::<7>(&tuple::<2>(&self.head)?[0])?[1])?
        {
            return Err(invalid("Recovery admission missing"));
        }
        Ok(current)
    }

    pub fn preview(
        &self,
        client: &Client<'_>,
        download: &mut JoinDownload,
        backup: &Path,
        choices: &Choices,
    ) -> Result<Preview> {
        self.current(client, download)?.preview(backup, choices)
    }

    pub fn install(
        &self,
        store: &Store,
        client: &Client<'_>,
        download: &mut JoinDownload,
        backup: &Path,
        choices: &Choices,
        approval: Digest,
    ) -> Result<()> {
        let current = self.current(client, download)?;
        let preview = current.preview(backup, choices)?;
        if approval != preview.approved_content
            && !(current.pin.hash() == hash_value("manifest", &self.head)
                && approval == self.approval
                && current
                    .review_at(backup, choices, self.parent)?
                    .0
                    .approved_content
                    == approval)
        {
            return Err(StoreError::join_changed());
        }
        current.install_as(
            store,
            backup,
            choices,
            preview.approved_content,
            Change::Recover,
        )
    }
}

impl RecoveryPlan {
    pub fn finish(&self, store: &Store, keys: &DeviceKeys) -> Result<()> {
        store.with_replica(|replica| {
            let manifest = replica.image.pin.manifest()?;
            let scope = tuple::<6>(&manifest.scope)?;
            let (group, epoch, revision, tip) = self.auth.scope();
            if fixed::<16>(&scope[1])? != self.generation
                || fixed::<16>(&scope[2])? != group
                || natural(&scope[4])? <= revision
                || replica.image.pin.stored.local != self.device
                || keys.candidate()?.id != self.device
            {
                return Err(invalid("Wrong installed recovery device"));
            }
            let record = Record::load(replica.db)?;
            if !record.pending() {
                return Ok(());
            }
            let job = record.job(&keys.candidate()?.sign)?;
            if job.phase != Phase::Committed
                || job.approval != Some(self.approval)
                || job.tip != tip
                || job.revision != revision
                || job.seal != keys.candidate()?.seal
                || job.lost != self.lost
                || job.keep != self.keep
                || job.reviewed != self.reviewed
            {
                return Err(invalid("Unconfirmed recovery installation"));
            }
            let notice = if !self.lost.is_empty() && natural(&scope[3])? == epoch + 1 {
                Some(digest(binary(&tuple::<7>(&job.body)?[0])?))
            } else {
                None
            };
            record.finish_recovery(replica, notice)
        })
    }
}

#[test]
fn recovery_requires_both_empty_before_install() -> Result<()> {
    use crate::sync::replica::ack_test::{Pins, install};
    use saved::Writer;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    schema(&db)?;
    Pending(&db, &pins).transaction()?.rollback()?;
    install(&db, &pins)?;
    let empty = Pins::default();
    assert!(Pending(&db, &empty).transaction().is_err());
    assert!(Replica::open(&db, &empty).is_err());
    db.execute("DELETE FROM sync_replica", [])?;
    assert!(Pending(&db, &pins).transaction().is_err());
    assert!(Replica::open(&db, &pins).is_err());
    Ok(())
}
