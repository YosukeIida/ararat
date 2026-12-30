use super::*;
use crate::storage::{Store, StoreFailure};
use crate::sync::{
    initial::{Choices, Preview},
    membership::{AdmissionTarget, RecoveryOffer},
    transport::MAX_ROTATION_LEASE_FROM_SIGNATURE,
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
    revisions: Vec<Vec<u8>>,
    pub epoch: Epoch,
    pub secrets: EpochSecrets,
    pub not_removed: Vec<Device>,
    device: Device,
    head: Option<Value>,
    parent: Digest,
    approval: Option<Digest>,
}

struct Pending<'a>(&'a Connection, &'a dyn PinStorage, Option<creator::Retirement>);

struct Restored<'a>(&'a Pending<'a>, &'a [u8], &'a Recovered);

impl saved::Writer for Restored<'_> {
    fn transaction(&self) -> Result<Transaction<'_>> {
        let Restored(pending, expected, done) = self;
        let tx = Transaction::new_unchecked(pending.0, TransactionBehavior::Immediate)?;
        let (image, anchor) = creator::installed_image(&tx)?;
        let local = image.pin.stored.local;
        if anchor != *expected || local == done.device || pending.1.read()?.is_some() {
            return Err(uncertain());
        }
        let proof = image.missing_keys_proof(done.epoch.roster(), &done.revisions)?;
        tx.execute("INSERT INTO sync_retirement VALUES(1,?1,?2)", params![local, proof])?;
        creator::admission_prior(&tx, pending.1, pending.2, true)?;
        Ok(tx)
    }
}

impl saved::Writer for Pending<'_> {
    fn transaction(&self) -> Result<Transaction<'_>> {
        let tx = Transaction::new_unchecked(self.0, TransactionBehavior::Immediate)?;
        creator::admission_prior(&tx, self.1, self.2, true)?;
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
        self.stage_with(plan, store, keys, offer, backup, choices, false, |_| Ok(()))
    }

    pub fn stage_with(
        self,
        plan: &RecoveryPlan,
        store: &Store,
        keys: &DeviceKeys,
        offer: &RecoveryOffer,
        backup: &Path,
        choices: &Choices,
        missing_plan: bool,
        save: impl FnOnce(RecoveryPlan) -> Result<()>,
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
        if missing_plan { store.remember_missing_keys(epoch.roster(), &self.entries)?; }
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let pending = Pending(db, pins, store.retirement());
            let old = creator::admission_prior(db, pins, store.retirement(), !missing_plan)?;
            if let Some(prior) = &old {
                if pins.read()?.is_none() { prior.check_previous_group(epoch.roster())?; }
                prior.check_rejoin(epoch.group(), parent.revision, plan.parent, plan.device)?;
            }
            let mut record = Record::recovery(db, old.is_some())?;
            let orphan = record.pending() && (missing_plan || record.job(&keys.candidate()?.sign).is_err());
            let replacing = orphan && record.verify_orphan(epoch.roster(), client.fresh_time()?, &plan.lost)?;
            if orphan && !replacing {
                record.discard_orphan(&pending)?;
            }
            if !replacing && record.pending() && !record.removed_by(epoch.roster())? {
                let previous = record.job(&keys.candidate()?.sign)?;
                if !matches!(previous.phase, Phase::Check | Phase::RejectedAdd | Phase::Freeze | Phase::Upload | Phase::Abort(_))
                    || matches!(previous.phase, Phase::Freeze | Phase::Upload | Phase::Abort(_)) && previous.tip == job.tip
                    || previous.approval.is_none()
                    || previous.seal != job.seal
                    || epoch.roster().revision(previous.revision)?.hash != previous.tip
                    || epoch.roster().admission_revision(&plan.device).is_some()
                {
                    return Err(uncertain());
                }
                if previous.tip == job.tip && previous.lost.is_empty() && plan.lost.is_empty() {
                    let Ok(JobBody::Full([_, _, _, _, _, head, _])) = previous.shape() else {
                        return Err(invalid("Unexpected CBOR tuple length"));
                    };
                    if Manifest::from_signed(&keys.candidate()?.sign, &encode(head))?.parent == Some(plan.parent) {
                        save(checked)?;
                        job.body = previous.body;
                        job.phase = Phase::Check;
                        return record.save(&pending, &keys.signing, &job, true);
                    }
                }
            }
            save(checked)?;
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
                job.phase = if record.pending() && !replacing { Phase::Check } else { Phase::Upload };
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
                Some(&store.replica),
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
            job.expires = now.saturating_add(MAX_ROTATION_LEASE_FROM_SIGNATURE);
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
                    return Err(error);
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

fn uncertain() -> StoreError {
    invalid("Ararat couldn’t confirm whether this Mac joined. Resume recovery to check.")
}

fn unavailable_group() -> StoreError {
    invalid("Ararat can’t verify the old sync group. Your edits stay on this Mac. Resume recovery to check again. If this continues, ask your sync server operator whether the group was retired. For the Ararat sync server, open an issue at github.com/YosukeIida/ararat/issues.")
}

fn retired_mismatch() -> StoreError {
    invalid("This sync group has been retired. Ararat can’t match the saved recovery record to this plan. Your edits stay on this Mac. Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase.")
}

fn check_failure(error: StoreError) -> StoreError {
    match error.1 {
        Http(401 | 404, _) => uncertain(),
        _ => error,
    }
}

struct CancelWithPin<'a>(&'a Connection, &'a dyn PinStorage, Digest);

impl saved::Writer for CancelWithPin<'_> {
    fn transaction(&self) -> Result<Transaction<'_>> {
        let tx = Transaction::new_unchecked(self.0, TransactionBehavior::Immediate)?;
        let (_, current) = creator::newer_recovery_pin(&tx, self.1)?.ok_or_else(uncertain)?;
        if current != self.2 {
            return Err(invalid("This Mac’s sync data changed. Try Cancel Recovery again."));
        }
        Ok(tx)
    }
}

pub enum Cancellation {
    Newer(Device),
    Restored,
    Active,
    Refreshable,
    Review,
}

enum Confirmation {
    Unchanged,
    NotJoined,
    Removed(u64),
    Joined(Recovered),
}

impl RecoveryPlan {
    pub const KEY_MISMATCH: &'static str = "This Mac’s sync keys don’t match its saved sync data, so Ararat can’t finish or cancel recovery. Your spaces, tabs and unsent edits stay on this Mac. Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase.";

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
        resuming: bool,
        previous: Option<&Client<'_>>,
        newer: Option<&Image>,
    ) -> Result<Confirmation> {
        let (group, old_epoch, revision, hash) = self.auth.scope();
        let absent = |roster: &Roster| {
            if let Some(image) = newer { image.check_previous_group(roster)?; }
            Ok(if roster.tip().hash == hash { Confirmation::Unchanged } else { Confirmation::NotJoined })
        };
        let now = client.time().map_err(|error| match error.1 {
            Http(404, _) => unavailable_group(),
            _ => error,
        })?;
        let bootstrap = match client.replica_bootstrap(now, operator) {
            Err(StoreError(_, Http(401, _))) if resuming && job.phase != Phase::Committed => {
                let lookup = client.lookup_at("v2", Zeroizing::new(self.auth.entropy), client.time()?);
                let offer = match (lookup, previous) {
                    (Err(StoreError(_, Http(401 | 404, _))), Some(previous)) => {
                        let reply = previous.replica_bootstrap(previous.time()?, operator)?;
                        let roster = Roster::verify(&reply.revisions, group, self.generation, self.genesis)?;
                        if roster.tip().hash != reply.tip || roster.tip().epoch != reply.epoch
                            || roster.revision(revision)?.hash != hash || reply.tip == hash
                            || roster.admission_revision(&self.device).is_some() {
                            return Err(uncertain());
                        }
                        return absent(&roster);
                    }
                    (Err(StoreError(_, Http(404, _))), None) => return Err(uncertain()),
                    (result, _) => result?,
                };
                if offer.group != group || offer.genesis != self.genesis {
                    return Err(uncertain());
                }
                let current = client.begin_replica_recovery(&offer, keys.candidate()?, operator, client.time()?)?;
                if current.roster().revision(revision)?.hash != hash
                    || current.roster().admission_revision(&self.device).is_some() {
                    return Err(uncertain());
                }
                return absent(current.roster());
            }
            result => result?,
        };
        let roster = Roster::verify(&bootstrap.revisions, group, self.generation, self.genesis)?;
        let tip = roster.tip();
        if tip.hash != bootstrap.tip
            || tip.epoch != bootstrap.epoch
            || roster.revision(revision)?.hash != hash
        {
            return Err(invalid("Unexpected recovery roster"));
        }
        if tip.hash == hash {
            return absent(&roster);
        }
        match roster.admission_revision(&self.device) {
            None if job.phase != Phase::Committed => return absent(&roster),
            Some(at) if at == revision + 1 && roster.admitted_by_recovery(&self.device) => (),
            _ => return Err(uncertain()),
        }
        let admission = roster.revision(revision + 1)?;
        let head = match job.shape()? {
            JobBody::Short | JobBody::Digest(_) if matches!(job.phase, Phase::Freeze | Phase::Committed) => None,
            JobBody::Full([entry, _, _, _, _, head, _]) => {
                if digest(binary(entry)?) == admission.hash {
                    if admission.epoch != old_epoch + u64::from(!job.lost.is_empty()) {
                        return Err(StoreError::join_changed());
                    }
                    Some(head.clone())
                } else {
                    None
                }
            }
            _ => return Err(invalid("Unexpected CBOR tuple length")),
        };
        let next = tip.epoch;
        if !keys.candidate()?.admitted(&roster)? {
            return Ok(Confirmation::Removed(next));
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
        let not_removed = tip.members.keys().copied()
            .filter(|id| !self.keep.contains(id) && (self.lost.contains(id) || self.reviewed.contains(id)))
            .collect();
        Ok(Confirmation::Joined(Recovered {
            revisions: bootstrap.revisions,
            epoch: Epoch::from_roster(Arc::new(roster), next, &secrets.content)?,
            secrets,
            device: self.device,
            approval: (head.is_some() && job.lost == self.lost).then_some(self.approval),
            head,
            parent: self.parent,
            not_removed,
        }))
    }

    fn unread(&self, seal: Device) -> Job {
        let (_, _, revision, tip) = self.auth.scope();
        Job {
            approval: Some(self.approval), tip, revision, seal, lost: self.lost.clone(), keep: self.keep.clone(),
            reviewed: self.reviewed.clone(), phase: Phase::Freeze, conflicts: 0,
            body: array([bytes(self.parent), uint(0)]), next: 0, expires: 0,
        }
    }

    pub fn check_conflict(&self, client: &Client<'_>, operator: &Device) -> Result<()> {
        self.auth.check_conflict(client, self.generation, operator, Some(self.parent))
    }

    pub fn refresh(
        &self, store: &Store, client: &Client<'_>, keys: &DeviceKeys,
        operator: &Device, backup: &Path, choices: &Choices,
        save: impl FnOnce(RecoveryPlan, Digest) -> Result<()>,
    ) -> Result<bool> {
        self.check(client, keys)?;
        if !matches!(self.check_cancel(store, keys)?, Cancellation::Refreshable) || !store.replica_backup_matches(backup)? {
            return Ok(false);
        }
        let offer = client.lookup_at("v2", Zeroizing::new(self.auth.entropy), client.time()?)?;
        if offer.authorization().scope() != self.auth.scope() || offer.genesis != self.genesis {
            return Ok(false);
        }
        let current = RecoveryCandidate::read(client, &offer, keys, operator, &mut JoinDownload::default())?;
        if current.current.pin.hash() == self.parent
            || current.current.review_at(backup, choices, self.parent)?.0.approved_content != self.approval {
            return Ok(false);
        }
        let approval = current.preview(backup, choices)?.approved_content;
        let next = current.plan(&offer, keys, self.selection(), &self.reviewed, approval)?;
        current.stage_with(&next, store, keys, &offer, backup, choices, false, |checked| save(checked, approval))?;
        Ok(true)
    }

    pub fn retry(
        &self, store: &Store, client: &Client<'_>, keys: &DeviceKeys,
        operator: &Device, backup: &Path, choices: &Choices,
    ) -> Result<()> {
        self.check(client, keys)?;
        let offer = client.lookup_at("v2", zeroize::Zeroizing::new(self.auth.entropy), client.time()?)?;
        if offer.authorization().scope() != self.auth.scope() || offer.genesis != self.genesis {
            return Err(StoreError::join_changed());
        }
        if !matches!(self.check_cancel(store, keys)?, Cancellation::Refreshable) {
            let bootstrap = client.replica_bootstrap(client.time()?, operator)?;
            let epoch = offer.verify_roster(self.generation, &bootstrap.revisions)?;
            if epoch.roster_tip() != bootstrap.tip || epoch.epoch() != bootstrap.epoch
                || !store.replica_backup_matches(backup)? {
                return Err(StoreError::join_changed());
            }
            return Ok(());
        }
        let current = RecoveryCandidate::read(client, &offer, keys, operator, &mut JoinDownload::default())?;
        if current.current.pin.hash() != self.parent || !store.replica_backup_matches(backup)?
            || current.preview(backup, choices)?.approved_content != self.approval {
            return Err(StoreError::join_changed());
        }
        current.stage(self, store, keys, &offer, backup, choices)
    }

    fn removal_record(&self, pending: &Pending<'_>, keys: &DeviceKeys, expected: Digest) -> Result<(Record, Option<(Device, Digest)>)> {
        let &Pending(db, pins, retirement) = pending;
        schema(db)?;
        let candidate = keys.candidate()?;
        if candidate.id != self.device { return Err(invalid(Self::KEY_MISMATCH)); }
        let mismatch = || invalid("Ararat can’t match the saved recovery record to this plan. Your edits stay on this Mac. Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase.");
        let (rejoin, newer) = match creator::admission_prior(db, pins, retirement, true) {
            Err(e) if e.1 != StoreFailure::Other => return Err(e),
            Ok(prior) => {
                if prior.as_ref().is_some_and(|image| image.pin.stored.local == self.device) {
                    return Err(invalid(Self::KEY_MISMATCH));
                }
                (prior.is_some(), None)
            }
            Err(e) if e.0 == "Missing signed retirement" => {
                let (image, pin) = creator::newer_recovery_pin(db, pins)?.ok_or_else(|| invalid(Self::KEY_MISMATCH))?;
                if image.pin.stored.local == self.device { return Err(invalid(Self::KEY_MISMATCH)); }
                (true, Some((image.pin.stored.local, pin)))
            }
            Err(e) if self.restored_anchor(db, pins, &e)
                .map_err(|e| if e.1 == StoreFailure::Other { mismatch() } else { e })?.is_some() => (true, None),
            Err(_) => return Err(invalid(Self::KEY_MISMATCH)),
        };
        let record = Record::recovery(db, rejoin)?;
        if record.fingerprint().is_some_and(|current| current != expected) {
            let job = record.job(&candidate.sign).map_err(|_| mismatch())?;
            let parent = match job.shape() {
                Ok(JobBody::Short) => fixed::<32>(&tuple::<2>(&job.body)?[0]).ok(),
                Ok(JobBody::Full([_, _, _, _, _, head, _])) =>
                    Manifest::from_signed(&candidate.sign, &encode(head)).ok().and_then(|m| m.parent),
                _ => None,
            };
            if parent != Some(self.parent) || !self.matches_confirmation(&job, candidate.seal).unwrap_or(false) {
                return Err(mismatch());
            }
        }
        Ok((record, newer))
    }

    pub fn check_removal(&self, store: &Store, keys: &DeviceKeys, expected: Digest) -> Result<Cancellation> {
        store.with_replica_connection(|db, pins| {
            let (_, newer) = self.removal_record(&Pending(db, pins, store.retirement()), keys, expected)?;
            Ok(match newer {
                Some((writer, _)) => Cancellation::Newer(writer),
                None => Cancellation::Restored,
            })
        })
    }

    pub fn finish_removal(&self, store: &Store, client: &Client<'_>, keys: &DeviceKeys, expected: Digest) -> Result<bool> {
        self.check(client, keys)?;
        store.with_replica_connection(|db, pins| {
            let pending = Pending(db, pins, store.retirement());
            let (record, newer) = self.removal_record(&pending, keys, expected)?;
            if record.pending() {
                if let Some((_, pin)) = newer {
                    record.clear(&CancelWithPin(db, pins, pin), RotationStep::Review)?;
                } else {
                    record.clear(&pending, RotationStep::Review)?;
                }
            }
            Ok(newer.is_some())
        })
    }

    pub fn can_cancel(&self, store: &Store, keys: &DeviceKeys) -> bool {
        matches!(self.check_cancel(store, keys), Ok(Cancellation::Active | Cancellation::Refreshable | Cancellation::Newer(_) | Cancellation::Restored))
    }

    fn late_add(&self, job: &Job, seal: Device) -> bool {
        let (_, _, revision, tip) = self.auth.scope();
        matches!(job.phase, Phase::Check | Phase::Committed)
            && job.tip == tip && job.revision == revision && job.seal == seal
            && job.approval.is_some() && job.lost.is_empty() && job.keep.is_empty()
            && job.reviewed.is_empty() && (!self.lost.is_empty() || job.approval != Some(self.approval))
    }

    fn matches_confirmation(&self, job: &Job, seal: Device) -> Result<bool> {
        let (_, _, revision, tip) = self.auth.scope();
        if job.tip == tip && job.revision == revision && job.approval == Some(self.approval)
            && job.seal == seal && job.lost == self.lost && job.keep == self.keep && job.reviewed == self.reviewed {
            return Ok(true);
        }
        if matches!(job.phase, Phase::Check | Phase::RejectedAdd | Phase::Abort(_))
            || matches!(job.phase, Phase::Freeze | Phase::Upload) && job.tip != tip {
            return Ok(false);
        }
        Err(invalid("Recovery confirmation changed"))
    }

    fn newer_record(&self, db: &Connection, keys: &DeviceKeys, image: &Image) -> Result<(Record, bool)> {
        let candidate = keys.candidate()?;
        if candidate.id != self.device || self.device == image.pin.stored.local { return Err(uncertain()); }
        let record = Record::recovery(db, true)?;
        let mut unsent = false;
        if record.pending() {
            let job = record.job(&candidate.sign)?;
            if job.phase == Phase::Committed || !self.matches_confirmation(&job, candidate.seal)? {
                return Err(uncertain());
            }
            unsent = self.lost.is_empty() && job.phase == Phase::Upload;
        }
        Ok((record, unsent))
    }

    fn restored_anchor(&self, db: &Connection, pins: &dyn PinStorage, error: &StoreError) -> Result<Option<Vec<u8>>> {
        if error.0 != "Recovery already installed" || pins.read()?.is_some()
            || db.query_row("SELECT EXISTS(SELECT 1 FROM sync_retirement)", [], |r| r.get::<_, bool>(0))? {
            return Ok(None);
        }
        let (image, anchor) = creator::installed_image(db)?;
        if image.pin.stored.local == self.device || Record::recovery(db, true)?.pending() {
            return Err(uncertain());
        }
        Ok(Some(anchor))
    }

    pub fn check_cancel(&self, store: &Store, keys: &DeviceKeys) -> Result<Cancellation> {
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let prior = match creator::admission_prior(db, pins, store.retirement(), true) {
                Err(e) if e.0 == "Missing signed retirement" => {
                    let (image, _) = creator::newer_recovery_pin(db, pins)?.ok_or(e)?;
                    self.newer_record(db, keys, &image)?;
                    return Ok(Cancellation::Newer(image.pin.stored.local));
                }
                Err(e) if self.restored_anchor(db, pins, &e)?.is_some() && keys.candidate()?.id == self.device => {
                    return Ok(Cancellation::Restored);
                }
                other => other?,
            };
            let record = Record::recovery(db, prior.is_some())?;
            let candidate = keys.candidate()?;
            if candidate.id != self.device { return Err(invalid("Wrong recovery candidate")); }
            if record.pending() {
                let job = record.job(&candidate.sign)?;
                if !self.matches_confirmation(&job, candidate.seal)? {
                    return Ok(Cancellation::Review);
                }
                if !matches!(job.phase, Phase::Freeze | Phase::Writing | Phase::Upload | Phase::RejectedAdd | Phase::Abort(_)) {
                    return Err(invalid("Confirm recovery status before cancelling"));
                }
                if job.phase != Phase::RejectedAdd { return Ok(Cancellation::Active); }
            }
            Ok(Cancellation::Refreshable)
        })
    }

    pub fn review_retirement(
        &self, store: &Store, client: &Client<'_>, keys: &DeviceKeys, operator: &Device,
    ) -> Result<()> {
        self.check(client, keys)?;
        client.verify_retirement(operator).map_err(|error| match error.1 {
            Http(403 | 404, _) | crate::storage::StoreFailure::Other => unavailable_group(),
            _ => error,
        })?;
        store.with_replica_connection(|db, pins| {
            let pending = Pending(db, pins, store.retirement());
            let prior = match creator::admission_prior(db, pins, store.retirement(), true) {
                Err(e) if self.restored_anchor(db, pins, &e)?.is_some() => return Ok(()),
                other => other?,
            };
            if prior.as_ref().is_some_and(|image| image.pin.stored.local == self.device) {
                return Err(invalid("Recovery already installed"));
            }
            let record = Record::recovery(db, prior.is_some())?;
            if record.pending() {
                let candidate = keys.candidate()?;
                let job = record.job(&candidate.sign).map_err(|_| retired_mismatch())?;
                if !self.late_add(&job, candidate.seal) && !self.matches_confirmation(&job, candidate.seal).unwrap_or(false) {
                    return Err(retired_mismatch());
                }
                record.clear(&pending, RotationStep::Review)?;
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
        self.advance_with(store, client, keys, operator, backup, false, None, None, &mut false, |_| Ok(()))
    }

    pub fn advance_with(
        &self,
        store: &Store,
        client: &Client<'_>,
        keys: &DeviceKeys,
        operator: &Device,
        backup: &Path,
        cancel: bool,
        saved_epoch: Option<u64>,
        previous: Option<&Client<'_>>,
        retired: &mut bool,
        mut removed: impl FnMut(Digest) -> Result<()>,
    ) -> Result<RecoveryStep> {
        self.check(client, keys)?;
        let mut newer_cancel = false;
        store.with_replica_connection(|db, pins| {
            schema(db)?;
            let pending = Pending(db, pins, store.retirement());
            let prior = creator::admission_prior(db, pins, store.retirement(), true);
            if cancel && saved_epoch.is_none() && prior.as_ref().is_err_and(|e| e.0 == "Missing signed retirement") {
                let (image, pin) = creator::newer_recovery_pin(db, pins)?.ok_or_else(|| invalid(Self::KEY_MISMATCH))?;
                newer_cancel = true;
                let (record, unsent) = self.newer_record(db, keys, &image)?;
                let job = self.unread(keys.candidate()?.seal);
                let previous = previous.map(Client::for_recovery_cancel);
                let result = self.confirmed(&client.for_recovery_cancel(), keys, operator, &job, true, previous.as_ref(), Some(&image))?;
                match result {
                    Confirmation::NotJoined => (),
                    Confirmation::Unchanged if unsent => (),
                    Confirmation::Unchanged => return Err(invalid("The device list hasn’t changed. On another Mac in this sync group, add a device or remove a lost device. Then click Cancel Recovery here. If you can’t use another Mac, contact your sync server operator.")),
                    _ => return Err(invalid(Self::KEY_MISMATCH)),
                }
                let writer = CancelWithPin(db, pins, pin);
                if record.pending() {
                    record.clear(&writer, RotationStep::Review)?;
                } else {
                    let tx = saved::Writer::transaction(&writer)?;
                    if Record::recovery(&tx, true)?.pending() { return Err(uncertain()); }
                    tx.rollback()?;
                }
                return Ok(RecoveryStep::Review);
            }
            let restore = match &prior {
                Err(e) => self.restored_anchor(db, pins, e)?,
                Ok(_) => None,
            };
            let rejoin = restore.is_some() || prior.is_ok_and(|r| r.is_some());
            let mut record = Record::recovery(db, rejoin)?;
            let client = &client.for_recovery_cancel();
            if restore.is_some() && saved_epoch.is_none() {
                client.verify_retirement(operator)?;
                *retired = true;
                return Ok(RecoveryStep::Review);
            }
            if restore.is_none() && !record.pending() {
                saved::Writer::transaction(&pending)?.rollback()?;
                if !rejoin && !cancel {
                    let notice = client.verify_retirement(operator);
                    *retired = notice.is_ok();
                    if saved_epoch.is_none() || !matches!(notice, Err(StoreError(_, Http(404, _)))) {
                        return Ok(RecoveryStep::Review);
                    }
                }
            }
            let candidate = keys.candidate()?;
            let confirm = |job: &Job, early: bool| {
                let failure = |error: StoreError| match error.1 {
                    Http(404, _) if rejoin => unavailable_group(),
                    _ => check_failure(error),
                };
                if let Some(epoch) = saved_epoch {
                    return match self.confirmed(client, keys, operator, job, false, None, None).map_err(failure)? {
                        Confirmation::Joined(done) if done.epoch.epoch() >= epoch => Ok(Confirmation::Joined(done)),
                        removed @ Confirmation::Removed(at) if at >= epoch && record.pending() => Ok(removed),
                        _ => Err(uncertain()),
                    };
                }
                if !cancel || !early {
                    return self.confirmed(client, keys, operator, job, true, None, None).map_err(failure);
                }
                let previous = previous.map(Client::for_recovery_cancel);
                self.confirmed(client, keys, operator, job, true, previous.as_ref(), None).map_err(failure)
            };
            let mut job = match record.job(&candidate.sign) {
                Err(error) if !record.pending() || error.0 == "Unreadable sync record" || !self.lost.is_empty() => {
                    if !record.pending() || error.0 == "Unreadable sync record" {
                        match confirm(&self.unread(candidate.seal), !record.pending())? {
                            Confirmation::Joined(mut done) => {
                                let (_, old_epoch, revision, _) = self.auth.scope();
                                let admission = done.epoch.roster().revision(revision + 1)?;
                                let mut job = self.unread(candidate.seal);
                                job.phase = Phase::Committed;
                                if admission.epoch == old_epoch {
                                    job.lost.clear();
                                    job.keep.clear();
                                    job.reviewed.clear();
                                } else {
                                    job.expires = 0;
                                    job.body = array([bytes(admission.hash), Value::Null, Value::Null]);
                                }
                                if let Some(anchor) = restore {
                                    record.save(&Restored(&pending, &anchor, &done), &keys.signing, &job, true)?;
                                } else {
                                    record.save(&pending, &keys.signing, &job, true)?;
                                }
                                done.approval = done.not_removed.is_empty().then_some(self.approval);
                                return Ok(RecoveryStep::Joined(done));
                            }
                            _ if !record.pending() => return Ok(RecoveryStep::Review),
                            Confirmation::Removed(_) => {
                                removed(record.fingerprint().ok_or_else(|| invalid("Missing recovery journal"))?)?;
                                record.clear(&pending, RotationStep::Review)?;
                                return Ok(RecoveryStep::Review);
                            }
                            _ if self.lost.is_empty() => return Ok(RecoveryStep::Review),
                            _ => (),
                        }
                    }
                    let offer = client.lookup_at("v2", Zeroizing::new(self.auth.entropy), client.time()?)
                        .map_err(check_failure)?;
                    if offer.genesis != self.genesis || offer.authorization().scope() != self.auth.scope() {
                        return Err(uncertain());
                    }
                    let epoch = client.begin_replica_recovery(&offer, candidate, operator, client.time()?)
                        .map_err(check_failure)?;
                    if record.verify_orphan(epoch.roster(), client.fresh_time()?, &self.lost)? {
                        return Ok(RecoveryStep::Review);
                    }
                    return if error.0 == "Unreadable sync record" { Ok(RecoveryStep::Review) } else { Err(error) };
                }
                result => result?,
            };
            let (_, _, revision, tip) = self.auth.scope();
            let late_add = !cancel && self.late_add(&job, candidate.seal);
            if !late_add && !self.matches_confirmation(&job, candidate.seal)? {
                if client.verify_retirement(operator).is_ok() {
                    return Err(retired_mismatch());
                }
                return Ok(RecoveryStep::Review);
            }
            if job.phase == Phase::Committed && installed(db)? && !rejoin {
                if Replica::load_writer(db, pins, false, Some(&store.replica))?.image.pin.stored.local != self.device {
                    return Err(invalid("Wrong installed recovery device"));
                }
            } else {
                saved::Writer::transaction(&pending)?.rollback()?;
            }
            if cancel && !matches!(job.phase, Phase::Committed | Phase::Freeze | Phase::Writing | Phase::Upload | Phase::RejectedAdd | Phase::Abort(_)) {
                return Err(invalid("Confirm recovery status before cancelling"));
            }
            let abandon_upload = cancel && self.lost.is_empty() && job.phase == Phase::Upload;
            let auth = Some(&self.auth);
            let mut retire = |record: &Record| {
                removed(record.fingerprint().ok_or_else(|| invalid("Missing recovery journal"))?)?;
                record.clear(&pending, RotationStep::Review)?;
                Ok(RecoveryStep::Review)
            };
            let mut not_joined = false;
            if saved_epoch.is_some() || matches!(job.phase, Phase::Freeze | Phase::Check | Phase::RejectedAdd | Phase::Committed)
                || cancel && self.lost.is_empty()
            {
                match confirm(&job, abandon_upload)? {
                    Confirmation::Removed(_) => return retire(&record),
                    Confirmation::Unchanged | Confirmation::NotJoined if abandon_upload => {
                        record.clear(&pending, RotationStep::Review)?;
                        return Ok(RecoveryStep::Review);
                    }
                    Confirmation::Unchanged | Confirmation::NotJoined if late_add => return Ok(RecoveryStep::Review),
                    Confirmation::NotJoined => not_joined = true,
                    Confirmation::Unchanged => (),
                    Confirmation::Joined(done) => {
                        if job.phase != Phase::Committed {
                            job.phase = Phase::Committed;
                            record.save(&pending, &keys.signing, &job, false)?;
                        }
                        return Ok(RecoveryStep::Joined(done));
                    }
                }
                if job.phase == Phase::Committed {
                    return Err(invalid("Missing confirmed recovery"));
                }
                if job.phase == Phase::RejectedAdd && !cancel && !not_joined {
                    return Ok(RecoveryStep::Review);
                }
                if job.phase == Phase::Check { job.phase = Phase::Renew; }
            }
            let now = client.time()?;
            let mut review = |lease, record: &mut Record, mut job: Job| {
                if let Some(id) = lease {
                    if job.phase != Phase::Abort(id) {
                        job.phase = Phase::Abort(id);
                        record.save(&pending, &keys.signing, &job, false)?;
                    }
                    match client.abort_rotation(id, auth, now) {
                        Ok(()) => {}
                        Err(error @ StoreError(_, Http(code @ (401 | 409), _))) => {
                            if matches!(job.shape(), Ok(JobBody::Full(_))) {
                                let live = code == 401 && client.fresh_time()? < job.expires;
                                match self.confirmed(client, keys, operator, &job, true, None, None).map_err(check_failure)? {
                                    Confirmation::Joined(_) => {
                                        job.phase = Phase::Committed;
                                        record.save(&pending, &keys.signing, &job, false)?;
                                        return Ok(RecoveryStep::Pending);
                                    }
                                    Confirmation::Removed(_) => {
                                        job.phase = Phase::Committed;
                                        record.save(&pending, &keys.signing, &job, false)?;
                                        return retire(record);
                                    }
                                    Confirmation::Unchanged if live => return Err(error),
                                    Confirmation::Unchanged | Confirmation::NotJoined => {}
                                }
                            }
                        }
                        Err(e) => return Err(e),
                    }
                }
                record.clear(&pending, RotationStep::Review)?;
                Ok(RecoveryStep::Review)
            };
            if let Phase::Abort(id) = job.phase {
                return review(Some(id), &mut record, job);
            }
            if job.phase == Phase::Freeze {
                let [hash, size] = tuple(&job.body)?;
                return match client.freeze_rotation(tip, fixed(hash)?, number(size)?, auth, now) {
                    Ok(lease) => review(Some(lease.id), &mut record, job),
                    Err(StoreError(_, Http(401 | 409, _))) => review(None, &mut record, job),
                    Err(e) => Err(e),
                };
            }
            let Ok(JobBody::Full([entry, _, lease, index, ..])) = job.shape() else {
                return Err(invalid("Unexpected CBOR tuple length"));
            };
            let id = (!lease.is_null()).then(|| fixed::<16>(lease)).transpose()?;
            if cancel || not_joined || job.phase == Phase::Writing {
                return review(id, &mut record, job);
            }
            if let Some(id) = id {
                let entries = list(&tuple::<7>(index)?[6])?;
                if job.phase == Phase::Renew || now.saturating_add(120) >= job.expires {
                    let (expires, next) = match client.renew_rotation_stage(id, auth, now) {
                        Err(StoreError(_, Http(401 | 409, _))) => return review(Some(id), &mut record, job),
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
                        Err(StoreError(_, Http(401, _))) => return review(Some(id), &mut record, job),
                        Err(StoreError(_, Http(409, _))) => job.phase = Phase::Renew,
                        Err(e) => return Err(e),
                    }
                    record.save(&pending, &keys.signing, &job, false)?;
                    return Ok(RecoveryStep::Pending);
                }
            }
            if !store.replica_backup_matches(backup)? {
                return review(id, &mut record, job);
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
                Err(error @ StoreError(_, Http(400 | 401 | 409 | 429 | 507, _))) => {
                    match self.confirmed(client, keys, operator, &job, false, None, None).map_err(check_failure)? {
                        Confirmation::Joined(_) => return Ok(RecoveryStep::Pending),
                        Confirmation::Removed(_) => return retire(&record),
                        Confirmation::Unchanged if matches!(error.1, Http(409, _)) => {
                            if id.is_some() {
                                match review(id, &mut record, job)? {
                                    RecoveryStep::Review => (),
                                    other => return Ok(other),
                                }
                            } else {
                                job.phase = Phase::RejectedAdd;
                                record.save(&pending, &keys.signing, &job, false)?;
                            }
                            if matches!(error.1, Http(409, None)) {
                                self.check_conflict(client, operator)?;
                            }
                            return Err(error);
                        }
                        Confirmation::Unchanged if id.is_none() && matches!(error.1, Http(400, _)) => {
                            job.phase = Phase::RejectedAdd;
                            record.save(&pending, &keys.signing, &job, false)?;
                            return Ok(RecoveryStep::Review);
                        }
                        Confirmation::Unchanged | Confirmation::NotJoined => {}
                    }
                    if matches!(error.1, Http(429 | 507, _)) {
                        job.phase = Phase::Upload;
                        record.save(&pending, &keys.signing, &job, false)?;
                        return Err(error);
                    }
                    review(id, &mut record, job)
                }
                Err(e) => Err(e),
            }
        }).or_else(|error| match error.1 {
            crate::storage::StoreFailure::RelayGenerationChanged | Http(403, _) => {
                self.review_retirement(store, client, keys, operator)?;
                *retired = true;
                Ok(RecoveryStep::Review)
            }
            _ => Err(error),
        }).map_err(|error| match error.1 {
            _ if newer_cancel && error.0 == uncertain().0 => invalid(Self::KEY_MISMATCH),
            _ if newer_cancel && (error.0 == unavailable_group().0 || matches!(error.1, Http(404, _))) =>
                invalid("Ararat can’t verify the old sync group. Try Cancel Recovery again when the server is available. If this continues, ask your sync server operator whether the group was retired."),
            Http(404, _) => unavailable_group(),
            _ if error.0 == "Missing signed retirement" => invalid(Self::KEY_MISMATCH),
            _ => error,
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
            self.head.as_ref(),
        )?;
        *download = JoinDownload::default();
        if let Some(head) = &self.head
            && current.pin.manifest()?.revision < natural(&tuple::<7>(&tuple::<2>(head)?[0])?[1])?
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
        let head_matches = match &self.head { Some(head) => current.pin.hash() == hash_value("manifest", head), None => current.pin.manifest()?.signer == self.device };
        if approval != preview.approved_content
            && !(head_matches
                && Some(approval) == self.approval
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
            Some(&self.not_removed),
        )
    }
}

impl RecoveryPlan {
    pub fn finish(&self, store: &Store, keys: &DeviceKeys) -> Result<()> {
        store.with_replica(|replica| {
            let manifest = replica.image.pin.manifest()?;
            let scope = tuple::<6>(&manifest.scope)?;
            let (group, epoch, revision, _) = self.auth.scope();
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
            let seal = keys.candidate()?.seal;
            if job.phase != Phase::Committed
                || !self.late_add(&job, seal) && !self.matches_confirmation(&job, seal)?
            {
                return Err(invalid("Unconfirmed recovery installation"));
            }
            let notice = if !job.lost.is_empty() && natural(&scope[3])? == epoch + 1 {
                match job.shape() {
                    Ok(JobBody::Digest(hash)) => Some(fixed::<32>(hash)?),
                    Ok(JobBody::Full([entry, ..])) => Some(digest(binary(entry)?)),
                    _ => None,
                }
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
    Pending(&db, &pins, None).transaction()?.rollback()?;
    install(&db, &pins)?;
    let empty = Pins::default();
    assert!(Pending(&db, &empty, None).transaction().is_err());
    assert!(Replica::open(&db, &empty).is_err());
    db.execute("DELETE FROM sync_replica", [])?;
    assert!(Pending(&db, &pins, None).transaction().is_err());
    assert!(Replica::open(&db, &pins).is_err());
    Ok(())
}

#[test]
fn restored_member_cannot_cancel_its_own_or_another_pending_recovery() -> Result<()> {
    recovery_restart("restored_conflict")
}

#[test]
fn restored_member_can_cancel_after_verified_retirement() -> Result<()> {
    recovery_restart("restored_retired")
}

#[test]
fn restored_member_requires_confirmed_join_before_rebuilding_recovery() -> Result<()> {
    recovery_restart("restored_member")
}

#[test]
fn reconfirmed_join_resumes_the_earlier_admission() -> Result<()> {
    recovery_restart("plan")
}

#[test]
fn replaced_add_requires_new_approval() -> Result<()> {
    recovery_restart("add")
}

#[test]
fn replaced_upload_cannot_cancel_join() -> Result<()> {
    recovery_restart("upload")
}

#[test]
fn verified_removal_finishes_after_restoring_an_earlier_upload() -> Result<()> {
    recovery_restart("removed_upload")
}

#[test]
fn verified_removal_finishes_without_overwriting_a_newer_pin() -> Result<()> {
    recovery_restart("newer_removed")
}

#[test]
fn newer_pin_preserves_recovery_and_explains_how_to_get_help() -> Result<()> {
    recovery_restart("newer")
}

#[test]
fn newer_pin_allows_cancelling_unsent_add_without_roster_change() -> Result<()> {
    recovery_restart("newer_upload")
}

#[test]
fn newer_pin_rejects_conflicting_roster() -> Result<()> {
    recovery_restart("newer_conflict")
}

#[test]
fn newer_pin_cancels_only_after_a_later_roster_excludes_admission() -> Result<()> {
    recovery_restart("newer_cancel")
}

#[test]
fn retired_recovery_with_another_key_preserves_the_record() -> Result<()> {
    recovery_restart("other_key")
}

#[test]
fn retired_recovery_with_an_older_plan_preserves_the_record() -> Result<()> {
    recovery_restart("old_plan")
}

#[test]
fn retirement_on_a_mac_without_sync_data() -> Result<()> {
    recovery_restart("fresh")
}

#[test]
fn cancellation_requires_signed_evidence_after_relaunch() -> Result<()> {
    recovery_restart("matrix")
}

#[test]
fn failed_cancel_on_restored_member_allows_resuming_the_original_check() -> Result<()> {
    recovery_restart("restored_cancel")
}

#[test]
fn returned_pin_keeps_recovery_until_the_relay_confirms_admission() -> Result<()> {
    recovery_restart("returned")
}

#[test]
fn returned_pin_resumes_admission_after_the_journal_was_cleared() -> Result<()> {
    recovery_restart("cleared")
}

#[test]
fn replaced_upload_stays_pending_offline() -> Result<()> {
    recovery_restart("offline")
}

#[test]
fn replaced_upload_stays_pending_without_relay_time() -> Result<()> {
    recovery_restart("offline_time")
}

#[test]
fn replaced_freeze_resumes_join() -> Result<()> {
    recovery_restart("freeze")
}

#[test]
fn replaced_freeze_cannot_cancel_join() -> Result<()> {
    recovery_restart("cancel")
}

#[test]
fn orphan_freeze_waits_until_expiry() -> Result<()> {
    recovery_restart("orphan")
}

#[test]
fn confirmed_requires_admission_at_next_revision() -> Result<()> {
    recovery_restart("revision")
}

#[test]
fn confirmed_rejects_pairing_as_recovery() -> Result<()> {
    recovery_restart("paired")
}

#[test]
fn orphan_rejects_pairing_as_recovery() -> Result<()> {
    recovery_restart("paired_orphan")
}

#[test]
fn orphan_rejects_paired_proposal() -> Result<()> {
    recovery_restart("paired_proposal")
}

#[cfg(test)]
fn recovery_restart(case: &str) -> Result<()> {
    use crate::sync::membership::Genesis;
    use crate::sync::replica::ack_test::Pins;
    use crate::sync::transport::{Request, Response, Transport};

    struct Relay(Value, Value);
    impl Transport for Relay {
        fn execute(&self, request: Request) -> Result<Response> {
            let body = if request.url.ends_with("/v1/time") {
                array([uint(1_796_000_000), bytes([43; 16])])
            } else if request.url.ends_with("/freeze") {
                return Ok(Response { status: 403, body: encode(&array([uint(403), Value::Null])) });
            } else if request.url.ends_with("/devices") {
                self.1.clone()
            } else {
                assert!(request.url.contains("/bootstrap?"));
                self.0.clone()
            };
            Ok(Response { status: 200, body: encode(&body) })
        }
    }

    let origin = "https://example.com";
    let generation = [43; 16];
    let operator = [77; 32];
    let g = Genesis::generate(origin.into(), generation)?;
    let epoch = g.epoch()?;
    let keys = DeviceKeys::generate()?;
    let candidate = keys.candidate()?;
    let proposal = Proposal::add(&epoch, &g.secrets, keys.admit(&AdmissionTarget::current(&epoch), None)?, None)?;
    let relay = Relay(array([
        uint(1), bytes(digest(&proposal.roster)), array([bytes(&g.roster), bytes(&proposal.roster)]),
        bytes(&proposal.boxes[&candidate.id]), g.request.provision_tuple(&g.request.sign(&operator)),
    ]), Value::Null);
    let client = Client::new(&relay, origin, epoch.group(), generation, keys.signing.clone())?;
    let raw = encode(&array([bytes(epoch.group()), uint(1), bytes(epoch.roster_tip()), bytes(&g.capsule), uint(1)]));
    let mut plan = RecoveryPlan {
        auth: RecoveryOffer::open(g.secrets.recovery.clone(), &raw)?.authorization(),
        generation, genesis: g.keys.candidate()?.sign, device: candidate.id, approval: [2; 32], parent: [1; 32],
        reviewed: vec![], lost: vec![], keep: vec![],
    };
    let mut job = Job {
        approval: Some([1; 32]), tip: epoch.roster_tip(), revision: 1, seal: candidate.seal,
        lost: vec![], keep: vec![], reviewed: vec![], phase: Phase::Check, conflicts: 0,
        body: array([bytes(&proposal.roster), proposal.handoffs(), Value::Null, Value::Null, Value::Null,
            array([text("head")]), Value::Null]),
        next: 0, expires: 0,
    };
    let dir = tempfile::tempdir().unwrap();
    let pins = Arc::new(Pins::default());
    let open = || Store::open_pinned(&dir.path().join("w.sqlite"), None, pins.clone());
    if case == "restored_conflict" {
        open().unwrap().0.with_replica_connection(|db, _| ack_test::install(db, &Pins::default()))?;
        let store = open().unwrap().0;
        assert!(plan.can_cancel(&store, &keys));
        let mut local = DeviceKeys::generate()?;
        *local.signing = [45; 32];
        plan.device = local.candidate()?.id;
        assert!(!plan.can_cancel(&store, &local));
        plan.device = candidate.id;
        store.remember_missing_keys(epoch.roster(), &[g.roster.clone()])?;
        store.with_replica_connection(|db, pins| {
            Record::recovery(db, true)?.save(&Pending(db, pins, None), &local.signing, &job, true)?;
            db.execute("DELETE FROM sync_retirement", [])?;
            Ok(())
        })?;
        assert!(!plan.can_cancel(&store, &keys));
        store.with_replica_connection(|db, _| {
            assert!(Record::recovery(db, true)?.pending());
            Ok(())
        })?;
        return Ok(());
    }
    if case == "restored_member" {
        open().unwrap().0.with_replica_connection(|db, _| ack_test::install(db, &Pins::default()))?;
        let resume = |epoch| plan.advance_with(&open().unwrap().0, &client, &keys, &crypto::public_key(&operator),
            dir.path(), false, Some(epoch), None, &mut false, |_| panic!());
        let check = |joined| open().unwrap().0.with_replica_connection(|db, pins| {
            assert!(pins.read()?.is_none());
            assert_eq!(db.query_row("SELECT EXISTS(SELECT 1 FROM sync_retirement)", [], |r| r.get::<_, bool>(0))?, joined);
            let record = Record::recovery(db, true)?;
            assert_eq!(record.pending(), joined);
            if joined { assert!(record.job(&candidate.sign)?.phase == Phase::Committed); }
            Ok(())
        });
        assert!(resume(2).is_err());
        check(false)?;
        for _ in 0..2 {
            assert!(matches!(resume(1)?, RecoveryStep::Joined(_)));
            check(true)?;
        }
        return Ok(());
    }
    let returned = matches!(case, "restored_cancel" | "returned" | "cleared" | "matrix") || case.starts_with("newer");
    let prior_group = if case == "newer_conflict" { epoch.group() } else { [42; 16] };
    let old = Pins::default();
    if returned {
        open().unwrap().0.with_replica_connection(|db, _| ack_test::install_in_group(db, &old, prior_group))?;
        if case == "newer_conflict" {
            let other = Genesis::generate(origin.into(), generation)?;
            open().unwrap().0.remember_missing_keys(other.epoch()?.roster(), &[other.roster.clone()])?;
        } else {
            open().unwrap().0.remember_missing_keys(epoch.roster(), &[g.roster.clone()])?;
        }
    }
    open().unwrap().0.with_replica_connection(|db, pins| {
        schema(db)?;
        if case == "restored_retired" { return ack_test::install(db, &Pins::default()); }
        Record::recovery(db, returned)?.save(&Pending(db, pins, None), &keys.signing, &job, true)
    })?;
    if matches!(case, "removed_upload" | "newer_removed") {
        let store = open().unwrap().0;
        job.approval = Some(plan.approval);
        let tip = digest(&proposal.roster);
        let head = Manifest {
            scope: array([uint(2), bytes(generation), bytes(epoch.group()), uint(1), uint(2), bytes(tip)]),
            revision: 2, positions: array([]), root: [3; 32], transition: tip,
            parent: Some(plan.parent), signer: candidate.id,
        }.sign(&keys.signing)?;
        job.body = array([bytes(&proposal.roster), proposal.handoffs(), Value::Null, Value::Null,
            Value::Null, head, Value::Null]);
        let save = |job: &Job, signing: &Digest| store.with_replica_connection(|db, pins| {
            let mut record = Record::recovery(db, returned)?;
            record.save(&Pending(db, pins, None), signing, job, true)?;
            Ok(record.fingerprint().unwrap())
        });
        let removed = save(&job, &keys.signing)?;
        if returned {
            let later = Connection::open_in_memory()?;
            ack_test::install_in_group(&later, &pins, prior_group)?;
            Replica::open(&later, &*pins)?.save()?;
            assert!(matches!(plan.check_cancel(&store, &keys)?, Cancellation::Newer(_)));
        } else {
            job.phase = Phase::Upload;
            let foreign = save(&job, &g.keys.signing)?;
            assert!(plan.finish_removal(&store, &client, &keys, removed).is_err());
            let current = || store.with_replica_connection(|db, _| Ok(Record::recovery(db, false)?.fingerprint()));
            assert_eq!(current()?, Some(foreign));
            let upload = save(&job, &keys.signing)?;
            assert_ne!(upload, removed);
            plan.parent[0] ^= 1;
            assert!(plan.finish_removal(&store, &client, &keys, removed).is_err());
            plan.parent[0] ^= 1;
            plan.approval[0] ^= 1;
            assert!(plan.finish_removal(&store, &client, &keys, removed).is_err());
            plan.approval[0] ^= 1;
            assert_eq!(current()?, Some(upload));
            assert!(plan.can_cancel(&store, &keys));
        }
        let before = pins.read()?;
        for _ in 0..2 {
            assert_eq!(plan.finish_removal(&store, &client, &keys, removed)?, returned);
            assert_eq!(pins.read()?, before);
            store.with_replica_connection(|db, _| {
                assert!(!Record::recovery(db, returned)?.pending());
                Ok(())
            })?;
        }
        return Ok(());
    }
    if case == "newer" {
        let later = Connection::open_in_memory()?;
        ack_test::install(&later, &*pins)?;
        Replica::open(&later, &*pins)?.save()?;
        let newer = pins.read()?;
        assert_ne!(newer, old.read()?);
        for _ in 0..2 {
            let store = open().unwrap().0;
            assert!(!plan.can_cancel(&store, &keys));
            let error = plan.advance(&store, &client, &keys, &crypto::public_key(&operator), dir.path()).err().unwrap();
            assert!(error.0.contains("can’t finish or cancel recovery"), "{}", error.0);
            assert!(error.0.contains("github.com/YosukeIida/ararat/issues"));
            assert!(error.0.contains("Don’t include your recovery phrase"));
            assert_eq!(pins.read()?, newer);
            store.with_replica_connection(|db, _| {
                assert!(Record::recovery(db, true)?.pending());
                Ok(())
            })?;
        }
        return Ok(());
    }
    if case.starts_with("newer_") || matches!(case, "matrix" | "fresh" | "restored_cancel" | "restored_retired" | "other_key" | "old_plan") {
        let rejoin = returned;
        use crate::sync::membership::{OperatorAction, OperatorStatement};
        struct Changed(&'static str, Value, std::cell::Cell<bool>);
        impl Transport for Changed {
            fn execute(&self, request: Request) -> Result<Response> {
                let (status, body) = if self.0 == "offline" {
                    return Err(invalid("offline"));
                } else if self.0 == "gone" {
                    (404, Value::Null)
                } else if request.url.ends_with("/v1/time") {
                    let generation = if self.0.starts_with("phrase") || matches!(self.0, "published" | "blocked" | "group404")
                        || self.0 == "live" && !self.2.replace(true) { 43 } else { 44 };
                    (200, array([uint(1_796_000_000), bytes([generation; 16])]))
                } else if self.0 == "group404" {
                    (404, Value::Null)
                } else if request.url.contains("/retired/") {
                    if self.0 == "absent" { (404, Value::Null) } else { (200, self.1.clone()) }
                } else if matches!(self.0, "published" | "blocked") {
                    (403, array([uint(403), Value::Null]))
                } else {
                    let status = if self.0 == "phrase404" && !request.url.contains("/bootstrap?") { 404 } else { 401 };
                    (status, array([uint(status as u64), Value::Null]))
                };
                Ok(Response { status, body: encode(&body) })
            }
        }
        job.approval = Some(plan.approval);
        let public = crypto::public_key(&operator);
        let another = DeviceKeys::generate()?;
        if case == "restored_cancel" {
            plan.approval = [1; 32];
            let (restored, _) = Store::open_pinned(&dir.path().join("before.sqlite"), None, pins.clone()).unwrap();
            restored.with_replica_connection(|db, _| ack_test::install(db, &Pins::default()))?;
            assert!(plan.can_cancel(&restored, &keys));
            assert!(matches!(plan.check_cancel(&restored, &keys)?, Cancellation::Restored));
            for response in ["absent", "offline"] {
                let changed = Changed(response, Value::Null, false.into());
                let relay = Client::new(&changed, origin, epoch.group(), generation, keys.signing.clone())?;
                assert!(plan.advance_with(&restored, &relay, &keys, &public, dir.path(),
                    true, None, None, &mut false, |_| panic!()).is_err());
            }
            let resumed = plan.advance(&open().unwrap().0, &client, &keys, &public, dir.path())?;
            assert!(matches!(resumed, RecoveryStep::Joined(_)));
            return Ok(());
        }
        if case == "restored_retired" {
            let notice = OperatorStatement {
                kind: OperatorAction::Retire, origin: origin.into(), generation, group: epoch.group(), roster: None,
            };
            for valid in [false, true] {
                let signature = notice.sign(if valid { &operator } else { &[0; 32] });
                let changed = Changed("published", array([notice.value(), bytes(signature)]), false.into());
                let client = Client::new(&changed, origin, epoch.group(), generation, keys.signing.clone())?;
                let mut retired = false;
                let result = plan.advance_with(&open().unwrap().0, &client, &keys, &public,
                    dir.path(), false, Some(1), None, &mut retired, |_| panic!());
                if valid {
                    assert!(matches!(result?, RecoveryStep::Review) && retired);
                    assert!(plan.can_cancel(&open().unwrap().0, &keys));
                } else {
                    assert!(result.is_err() && !retired);
                }
                let cancel = plan.advance_with(&open().unwrap().0, &client, &keys, &public,
                    dir.path(), true, None, None, &mut false, |_| panic!());
                assert_eq!(matches!(cancel, Ok(RecoveryStep::Review)), valid);
                assert!(pins.read()?.is_none());
            }
            return Ok(());
        }
        if matches!(case, "other_key" | "old_plan") {
            job.tip = [9; 32];
            let signer = if case == "other_key" { &another.signing } else { &keys.signing };
            open().unwrap().0.with_replica_connection(|db, pins| {
                Record::recovery(db, false)?.save(&Pending(db, pins, None), signer, &job, true)
            })?;
            let notice = OperatorStatement {
                kind: OperatorAction::Retire, origin: origin.into(), generation, group: epoch.group(), roster: None,
            };
            let changed = Changed("retired", array([notice.value(), bytes(notice.sign(&operator))]), false.into());
            let client = Client::new(&changed, origin, epoch.group(), generation, keys.signing.clone())?;
            for _ in 0..2 {
                let store = open().unwrap().0;
                let step = plan.advance(&store, &client, &keys, &public, dir.path());
                assert!(matches!(step, Err(ref e) if e.0.contains("This sync group has been retired.") && e.0.contains("github.com/YosukeIida/ararat/issues")), "{:?}", step.err());
                assert!(!plan.can_cancel(&store, &keys));
                store.with_replica_connection(|db, _| {
                    assert!(Record::recovery(db, false)?.pending());
                    Ok(())
                })?;
            }
            return Ok(());
        }
        let add = Proposal::add(&epoch, &g.secrets, another.admit(&AdmissionTarget::current(&epoch), None)?, None)?;
        let provision = g.request.provision_tuple(&g.request.sign(&operator));
        let advanced = Relay(array([
            uint(1), bytes(digest(&add.roster)), array([bytes(&g.roster), bytes(&add.roster)]),
            Value::Null, provision.clone(),
        ]), Value::Null);
        let stale = Relay(array([
            uint(1), bytes(epoch.roster_tip()), array([bytes(&g.roster)]), Value::Null, provision,
        ]), Value::Null);
        if case.starts_with("newer_") {
            if case == "newer_upload" { job.phase = Phase::Upload; }
            open().unwrap().0.with_replica_connection(|db, pins| {
                Record::recovery(db, true)?.save(&Pending(db, pins, None), &keys.signing, &job, true)
            })?;
            let later = Connection::open_in_memory()?;
            ack_test::install_in_group(&later, &pins, prior_group)?;
            Replica::open(&later, &*pins)?.save()?;
            let newer = pins.read()?;
            let offline = Changed("offline", Value::Null, false.into());
            let cancel = |relay: &dyn Transport| {
                let client = Client::new(relay, origin, epoch.group(), generation, keys.signing.clone())?;
                plan.advance_with(&open().unwrap().0, &client, &keys, &public,
                    dir.path(), true, None, None, &mut false, |_| panic!())
            };
            let pending = || open().unwrap().0.with_replica_connection(|db, _| Ok(Record::recovery(db, true)?.pending()));
            if case == "newer_upload" {
                assert!(cancel(&relay).is_err());
                assert!(pending()?);
                assert!(matches!(cancel(&stale)?, RecoveryStep::Review));
                assert!(!pending()?);
                assert_eq!(pins.read()?, newer);
                assert!(cancel(&stale).err().unwrap().0.contains("another Mac"));
                return Ok(());
            }
            if case == "newer_conflict" {
                assert!(plan.can_cancel(&open().unwrap().0, &keys));
                assert!(cancel(&advanced).is_err());
                assert!(pending()?);
                return Ok(());
            }
            let raw = newer.as_ref().unwrap();
            let (anchor, mut foreign, extra): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(raw)?;
            foreign.local = [99; 32];
            let wrong = pack(&(anchor, foreign, extra))?;
            pins.compare_and_set(Some(raw), &wrong)?;
            assert!(!plan.can_cancel(&open().unwrap().0, &keys));
            assert!(cancel(&advanced).is_err());
            assert!(pending()?);
            pins.compare_and_set(Some(&wrong), raw)?;
            assert!(plan.can_cancel(&open().unwrap().0, &keys));
            struct AdvancePin<'a>(&'a Pins, &'a Relay);
            impl Transport for AdvancePin<'_> {
                fn execute(&self, request: Request) -> Result<Response> {
                    if request.url.contains("/bootstrap?") {
                        let raw = self.0.read()?.unwrap();
                        let (anchor, mut pin, extra): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(&raw)?;
                        pin.generation += 1;
                        self.0.compare_and_set(Some(&raw), &pack(&(anchor, pin, extra))?)?;
                    }
                    self.1.execute(request)
                }
            }
            assert!(cancel(&AdvancePin(&pins, &advanced)).err().unwrap().0.contains("Try Cancel Recovery again"));
            assert!(pending()?);
            let newer = pins.read()?;
            assert_ne!(newer.as_deref(), Some(raw.as_slice()));
            assert!(plan.can_cancel(&open().unwrap().0, &keys));
            assert!(cancel(&stale).err().unwrap().0.contains("another Mac"));
            for check in [&offline as &dyn Transport, &stale, &relay] {
                assert!(cancel(check).is_err());
                assert!(pending()?);
                assert_eq!(pins.read()?, newer);
            }
            assert!(matches!(cancel(&advanced)?, RecoveryStep::Review));
            assert!(!pending()?);
            assert!(cancel(&offline).is_err());
            assert!(matches!(cancel(&advanced)?, RecoveryStep::Review));
            assert_eq!(pins.read()?, newer);
            return Ok(());
        }
        let witness = |relay| Client::new(relay, origin, epoch.group(), generation, g.keys.signing.clone());
        let advanced = witness(&advanced)?;
        let stale = witness(&stale)?;
        let joined = witness(&relay)?;
        let mut missing_guidance = Vec::new();
        for returned in [false, true] {
            if returned && !rejoin { break; }
            if returned { pins.compare_and_set(None, &old.read()?.unwrap())?; }
            let body = job.body.clone();
            for (phase, lost) in ["check", "committed", "upload", "empty", "freeze", "writing"]
                .into_iter().flat_map(|phase| [(phase, false), (phase, true)]) {
                plan.lost = if lost { vec![g.keys.candidate()?.id] } else { vec![] };
                job.lost = plan.lost.clone();
                job.body = body.clone();
                if phase == "freeze" { job.body = array([bytes(plan.parent), uint(42)]); }
                if (phase == "writing" || lost && phase == "upload") && let Value::Array(fields) = &mut job.body {
                    fields[2] = bytes([7; 16]);
                }
                for case in ["offline", "phrase401", "phrase404", "phrase_stale", "phrase_joined",
                             "blocked", "other", "origin", "provision", "older", "forged", "absent", "gone", "group404", "missing", "different", "published", "live", "retired", "joined"] {
                    if (lost || !rejoin || matches!(phase, "freeze" | "writing")) &&
                        !matches!(case, "blocked" | "other" | "origin" | "provision" | "older" | "forged" | "published" | "retired") { continue; }
                    open().unwrap().0.with_replica_connection(|db, pins| {
                        let mut record = Record::recovery(db, rejoin)?;
                        let pending = Pending(db, pins, None);
                        if phase != "empty" {
                            job.phase = match phase {
                                "freeze" => Phase::Freeze, "writing" => Phase::Writing,
                                "check" => Phase::Check, "committed" => Phase::Committed, _ => Phase::Upload,
                            };
                            record.save(&pending, &keys.signing, &job, true)?;
                        } else if record.pending() {
                            record.clear(&pending, RotationStep::Review)?;
                        }
                        Ok(())
                    })?;
                    let notice = OperatorStatement {
                        kind: if case == "provision" { OperatorAction::Provision } else { OperatorAction::Retire },
                        origin: if case == "origin" { "https://other.example" } else { origin }.into(),
                        generation: if case == "older" { [42; 16] } else { generation },
                        group: if case == "other" { [0; 16] } else { epoch.group() },
                        roster: match case { "missing" => None, "different" => Some([0; 32]), _ => Some(epoch.roster_tip()) },
                    };
                    let signer = if matches!(case, "forged" | "blocked") { &[0; 32] } else { &operator };
                    let changed = Changed(case, array([notice.value(), bytes(notice.sign(signer))]), false.into());
                    let other = Client::new(&changed, origin, epoch.group(), generation, keys.signing.clone())?;
                    if case == "live" {
                        assert!(matches!(other.replica_bootstrap(other.time()?, &public),
                            Err(StoreError(_, crate::storage::StoreFailure::TemporaryNetwork))));
                        changed.2.set(false);
                    }
                    let check = if case == "joined" { &client } else { &other };
                    let store = open().unwrap().0;
                    let early = !matches!(phase, "check" | "committed");
                    assert_eq!(plan.can_cancel(&store, &keys), early);
                    let previous = match case {
                        "phrase_stale" => Some(&stale),
                        "phrase_joined" => Some(&joined),
                        _ => returned.then_some(&advanced),
                    };
                    let mut retired = false;
                    let step = plan.advance_with(&store, check, &keys, &public, dir.path(), early, None, previous, &mut retired, |_| panic!());
                    if case == "joined" {
                        assert!(matches!(step, Ok(RecoveryStep::Joined(_))));
                    } else if matches!(case, "retired" | "missing" | "different" | "published" | "live")
                        || early && returned && matches!(case, "phrase401" | "phrase404") {
                        assert!(matches!(step, Ok(RecoveryStep::Review)), "{phase} {case} lost={lost}: {:?}", step.err());
                        assert!(plan.can_cancel(&open().unwrap().0, &keys));
                        if matches!(case, "retired" | "published") {
                            assert!(retired);
                            let reopened = open().unwrap().0;
                            let mut verified = false;
                            let resumed = plan.advance_with(&reopened, check, &keys, &public, dir.path(), false, None, previous, &mut verified, |_| panic!())?;
                            assert!(verified && matches!(resumed, RecoveryStep::Review), "{phase} {case}");
                            let cancel = plan.advance_with(&reopened, check, &keys, &public, dir.path(), true, None, previous, &mut false, |_| panic!())?;
                            assert!(matches!(cancel, RecoveryStep::Review));
                        }
                        store.with_replica_connection(|db, _| {
                            assert!(!Record::recovery(db, rejoin)?.pending());
                            Ok(())
                        })?;
                    } else {
                        assert!(!retired && step.is_err(), "{phase} {case}");
                        if case == "phrase404" && !returned {
                            assert_eq!(step.err().unwrap().0, uncertain().0);
                        } else if matches!(case, "absent" | "gone" | "group404" | "forged" | "blocked" | "other" | "origin" | "provision" | "older") {
                            let retry = plan.advance_with(&open().unwrap().0, check, &keys, &public, dir.path(), early, None, previous, &mut false, |_| panic!());
                            for result in [step, retry] {
                                let message = result.err().unwrap().0;
                                if !message.contains("sync server operator") || !message.contains("Resume recovery") {
                                    missing_guidance.push((returned, lost, phase, case, message));
                                }
                            }
                        }
                        store.with_replica_connection(|db, _| {
                            assert_eq!(Record::recovery(db, rejoin)?.pending(), phase != "empty");
                            Ok(())
                        })?;
                    }
                }
            }
            job.body = body;
        }
        assert!(missing_guidance.is_empty(), "{missing_guidance:?}");
        return Ok(());
    }
    if case != "plan" {
        let owner = g.keys.candidate()?.id;
        job.approval = Some(plan.approval);
        if returned || matches!(case, "offline" | "offline_time") {
            job.phase = Phase::Upload;
            let other = Proposal::add(&epoch, &g.secrets, keys.admit(&AdmissionTarget::current(&epoch), None)?, None)?;
            assert_ne!(proposal.roster, other.roster);
            job.body = array([bytes(other.roster), Value::Null, Value::Null, Value::Null, Value::Null,
                array([text("replacement")]), Value::Null]);
            open().unwrap().0.with_replica_connection(|db, pins| {
                Record::recovery(db, returned)?.save(&Pending(db, pins, None), &keys.signing, &job, true)
            })?;
            struct Offline(bool);
            impl Transport for Offline {
                fn execute(&self, request: Request) -> Result<Response> {
                    if !self.0 && request.url.ends_with("/v1/time") {
                        return Ok(Response { status: 200, body: encode(&array([uint(1_796_000_000), bytes([43; 16])])) });
                    }
                    Err(invalid("offline"))
                }
            }
            let offline = Offline(case == "offline_time");
            let failing = Client::new(&offline, origin, epoch.group(), generation, keys.signing.clone())?;
            if returned {
                if case == "cleared" {
                    open().unwrap().0.with_replica_connection(|db, pins| {
                        Record::recovery(db, true)?.clear(&Pending(db, pins, None), RotationStep::Review)?;
                        Ok(())
                    })?;
                }
                pins.compare_and_set(None, &old.read()?.unwrap())?;
                assert!(open().unwrap().0.moved_pairing()?);
                assert!(plan.can_cancel(&open().unwrap().0, &keys));
                assert!(plan.advance_with(&open().unwrap().0, &failing, &keys, &crypto::public_key(&operator),
                    dir.path(), true, None, None, &mut false, |_| panic!()).is_err());
                let step = plan.advance_with(&open().unwrap().0, &client, &keys, &crypto::public_key(&operator),
                    dir.path(), true, None, None, &mut false, |_| panic!())?;
                assert!(matches!(step, RecoveryStep::Joined(_)));
                assert!(!plan.can_cancel(&open().unwrap().0, &keys));
                assert_eq!(pins.read()?, old.read()?);
                return Ok(());
            }
            let step = plan.advance_with(&open().unwrap().0, &failing, &keys, &crypto::public_key(&operator),
                dir.path(), true, None, None, &mut false, |_| panic!());
            assert!(step.is_err());
            let pending = open().unwrap().0.with_replica_connection(|db, _| {
                Ok(Record::recovery(db, false)?.pending())
            })?;
            assert!(pending);
            return Ok(());
        }
        if case == "revision" {
            plan.lost = vec![owner];
            plan.reviewed = vec![owner];
            job.lost = plan.lost.clone();
            job.reviewed = plan.reviewed.clone();
            job.phase = Phase::Freeze;
            job.body = array([bytes(plan.parent), uint(42)]);
            job.expires = 1_796_001_800;
            open().unwrap().0.with_replica_connection(|db, pins| {
                Record::recovery(db, false)?.save(&Pending(db, pins, None), &keys.signing, &job, true)
            })?;
            let other = DeviceKeys::generate()?;
            let first = Proposal::add(&epoch, &g.secrets, other.admit(&AdmissionTarget::current(&epoch), None)?, None)?;
            let second_roster = epoch.roster().with_proposal(1, &first.roster)?;
            let second = Epoch::from_roster(Arc::new(second_roster), 1, &g.secrets.content)?;
            let third = Proposal::add(&second, &g.secrets, keys.admit(&AdmissionTarget::current(&second), None)?, None)?;
            let joined = second.roster().with_proposal(2, &third.roster)?;
            assert_eq!(joined.admission_revision(&candidate.id), Some(3));
            assert!(joined.admitted_by_recovery(&candidate.id));
            let ahead = Relay(array([
                uint(1), bytes(digest(&third.roster)),
                array([bytes(&g.roster), bytes(&first.roster), bytes(&third.roster)]),
                bytes(&third.boxes[&candidate.id]), g.request.provision_tuple(&g.request.sign(&operator)),
            ]), Value::Null);
            let ahead = Client::new(&ahead, origin, epoch.group(), generation, keys.signing.clone())?;
            let result = plan.confirmed(&ahead, &keys, &crypto::public_key(&operator), &job, true, None, None);
            assert!(matches!(result, Err(error) if error.0 == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."));
            return Ok(());
        }
        if case == "paired" {
            let paired = Proposal::add(&epoch, &g.secrets,
                keys.admit(&AdmissionTarget::current(&epoch), Some([7; 16]))?, Some(&g.keys))?;
            let joined = epoch.roster().with_proposal(1, &paired.roster)?;
            assert_eq!(joined.admission_revision(&candidate.id), Some(2));
            assert!(!joined.admitted_by_recovery(&candidate.id));
            let ahead = Relay(array([
                uint(1), bytes(digest(&paired.roster)),
                array([bytes(&g.roster), bytes(&paired.roster)]),
                bytes(&paired.boxes[&candidate.id]), g.request.provision_tuple(&g.request.sign(&operator)),
            ]), Value::Null);
            let ahead = Client::new(&ahead, origin, epoch.group(), generation, keys.signing.clone())?;
            let result = plan.confirmed(&ahead, &keys, &crypto::public_key(&operator), &job, true, None, None);
            assert!(matches!(result, Err(error) if error.0 == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."));
            return Ok(());
        }
        if case == "paired_orphan" {
            let paired = Proposal::add(&epoch, &g.secrets,
                keys.admit(&AdmissionTarget::current(&epoch), Some([7; 16]))?, Some(&g.keys))?;
            let joined = epoch.roster().with_proposal(1, &paired.roster)?;
            assert!(!joined.admitted_by_recovery(&candidate.id));
            open().unwrap().0.with_replica_connection(|db, _| {
                let error = Record::recovery(db, false)?.verify_orphan(&joined, job.expires, &[candidate.id]).unwrap_err();
                assert_eq!(error.0, "Finish the pending recovery first");
                Ok(())
            })?;
            return Ok(());
        }
        if case == "paired_proposal" {
            let paired = Proposal::add(&epoch, &g.secrets,
                keys.admit(&AdmissionTarget::current(&epoch), Some([7; 16]))?, Some(&g.keys))?;
            job.body = array([bytes(&paired.roster), paired.handoffs(), Value::Null, Value::Null, Value::Null,
                Value::Null, Value::Null]);
            open().unwrap().0.with_replica_connection(|db, pins| {
                let mut record = Record::recovery(db, false)?;
                record.save(&Pending(db, pins, None), &keys.signing, &job, true)?;
                let error = record.verify_orphan(epoch.roster(), 0, &[]).unwrap_err();
                assert_eq!(error.0, "Finish the pending recovery first");
                Ok(())
            })?;
            return Ok(());
        }
        if matches!(case, "add" | "upload") {
            if case == "upload" { job.phase = Phase::Upload; }
            let other = Proposal::add(&epoch, &g.secrets, keys.admit(&AdmissionTarget::current(&epoch), None)?, None)?;
            assert_ne!(proposal.roster, other.roster);
            job.body = array([bytes(other.roster), Value::Null, Value::Null, Value::Null, Value::Null,
                array([text("replacement")]), Value::Null]);
        } else {
            plan.lost = vec![owner];
            plan.reviewed = vec![owner];
            job.lost = plan.lost.clone();
            job.reviewed = plan.reviewed.clone();
            job.phase = Phase::Freeze;
            job.body = array([bytes(plan.parent), uint(42)]);
            job.expires = 1_796_001_800;
        }
        open().unwrap().0.with_replica_connection(|db, pins| {
            let mut record = Record::recovery(db, false)?;
            record.save(&Pending(db, pins, None), &keys.signing, &job, true)?;
            if case == "orphan" {
                assert!(record.verify_orphan(epoch.roster(), job.expires - 1, &[]).is_err());
                assert!(!record.verify_orphan(epoch.roster(), job.expires, &[])?);
                let joined = epoch.roster().with_proposal(1, &proposal.roster)?;
                assert!(record.verify_orphan(&joined, job.expires, &[]).is_err());
                assert!(record.verify_orphan(&joined, job.expires, &[candidate.id])?);
                job.phase = Phase::Committed;
                record.save(&Pending(db, pins, None), &keys.signing, &job, true)?;
                assert!(record.verify_orphan(&joined, job.expires, &[candidate.id])?);
                assert!(record.verify_orphan(epoch.roster(), job.expires, &[]).is_err());
                job.phase = Phase::Check;
                record.save(&Pending(db, pins, None), &keys.signing, &job, true)?;
                assert!(record.verify_orphan(epoch.roster(), job.expires, &[]).is_err());
            }
            Ok(())
        })?;
        if case == "orphan" { return Ok(()); }
        if case == "freeze" {
            let public = crypto::public_key(&operator);
            let joined = epoch.roster().with_proposal(1, &proposal.roster)?;
            let active = Epoch::from_roster(Arc::new(joined), 1, &g.secrets.content)?;
            let (remove, _) = Proposal::rotation_roster(&active, &g.keys.signing,
                &epoch.roster().tip().members, &EpochSecrets::generate()?, [8; 32], &[])?;
            let removed = Relay(array([
                uint(2), bytes(digest(&remove.roster)), array([bytes(&g.roster), bytes(&proposal.roster), bytes(&remove.roster)]),
                Value::Null, g.request.provision_tuple(&g.request.sign(&operator)),
            ]), Value::Null);
            let former = Client::new(&removed, origin, epoch.group(), generation, keys.signing.clone())?;
            assert!(matches!(plan.confirmed(&former, &keys, &public, &job, true, None, None)?, Confirmation::Removed(_)));
            assert!(plan.confirmed(&client, &keys, &[0; 32], &job, true, None, None).is_err());
        }
        for cancel in [matches!(case, "cancel" | "upload"), false] {
            let step = plan.advance_with(&open().unwrap().0, &client, &keys, &crypto::public_key(&operator),
                dir.path(), cancel, None, None, &mut false, |_| panic!())?;
            let RecoveryStep::Joined(done) = step else { panic!() };
            assert!(done.approval.is_none());
            assert_eq!(done.not_removed, plan.lost);
            assert_eq!(done.epoch.roster_tip(), digest(&proposal.roster));
        }
        return Ok(());
    }
    let unchanged = Relay(array([
        uint(1), bytes(epoch.roster_tip()), array([bytes(&g.roster)]), Value::Null,
        g.request.provision_tuple(&g.request.sign(&operator)),
    ]), array([uint(2), bytes(digest(&proposal.roster))]));
    let retry = Client::new(&unchanged, origin, epoch.group(), generation, keys.signing.clone())?;
    let backup = dir.path().join("backup");
    open().unwrap().0.sync_backup(backup.clone())?;
    let advance = |plan: &RecoveryPlan| plan.advance(&open().unwrap().0, &retry, &keys, &crypto::public_key(&operator), &backup);
    assert!(matches!(advance(&plan)?, RecoveryStep::Review));
    plan.approval = [1; 32];
    assert!(matches!(advance(&plan)?, RecoveryStep::Pending));
    plan.approval = [2; 32];
    for _ in 0..2 {
        let step = plan.advance(&open().unwrap().0, &client, &keys, &crypto::public_key(&operator), dir.path())?;
        assert!(matches!(step, RecoveryStep::Joined(done) if done.not_removed.is_empty()));
    }
    let present = g.keys.candidate()?.id;
    let gone = [9; 32];
    for (lost, reviewed, keep, expected) in [
        (vec![present], vec![present], vec![], vec![present]),
        (vec![gone], vec![gone, present], vec![], vec![present]),
        (vec![gone], vec![gone, present], vec![present], vec![]),
    ] {
        plan.lost = lost;
        plan.reviewed = reviewed;
        plan.keep = keep;
        let step = plan.advance(&open().unwrap().0, &client, &keys, &crypto::public_key(&operator), &backup)?;
        assert!(matches!(step, RecoveryStep::Joined(done) if done.not_removed == expected));
    }
    Ok(())
}
