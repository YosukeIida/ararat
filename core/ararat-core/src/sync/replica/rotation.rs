use super::*;
use crate::sync::{
    crypto::Epoch,
    membership::{DeviceKeys, EpochSecrets, Proposal, RecoveryAuthorization, RecoverySelection},
    snapshot::CHUNK_PAYLOAD,
    transport::RotationLease,
};
use crate::storage::{StoreError, StoreFailure::Http};
use zeroize::Zeroizing;

pub struct RotationBase {
    pub index: Value,
    pub directory: Directory,
    chunks: Vec<Vec<u8>>,
}

pub(super) fn entry(n: usize, data: &[u8]) -> Value {
    array([
        uint(n as u64),
        uint(data.len() as u64),
        bytes(hash_value("chunk", &bytes(data))),
    ])
}

pub(super) fn bounded(count: usize, data: usize, old: usize, new: usize) -> Result<()> {
    if count > 100_000
        || !(1..=900).contains(&data)
        || !(1..=49).contains(&old)
        || !(1..=49).contains(&new)
    {
        return Err(invalid("Invalid rotation size"));
    }
    Ok(())
}

impl RotationBase {
    fn check(&self, lease: &RotationLease) -> Result<()> {
        let [stage, _, _, _, _, _, entries] = tuple(&self.index)?;
        let entries = list(entries)?;
        if fixed::<16>(stage)? != lease.id
            || hash_value("index", &self.index) != self.directory.base
            || entries.len() != self.chunks.len()
            || self.chunks.iter().map(|c| c.len() as u64).sum::<u64>() > lease.reserved_bytes
            || self
                .chunks
                .iter()
                .enumerate()
                .any(|(i, c)| entries[i] != entry(i, c))
        {
            return Err(invalid("Rotation chunks do not match reservation or index"));
        }
        Ok(())
    }

    pub fn upload(
        &self,
        client: &Client<'_>,
        lease: &RotationLease,
        recovery: Option<&RecoveryAuthorization>,
        seconds: u64,
    ) -> Result<()> {
        self.check(lease)?;
        for (i, chunk) in self.chunks.iter().enumerate() {
            client.upload_rotation(lease.id, i as u64, chunk, recovery, seconds)?;
        }
        Ok(())
    }
}

impl Replica<'_> {
    pub fn rotation_base(&self, old: &Digest, new: &Digest) -> Result<RotationPayload> {
        self.ensure_running()?;
        if old == new || self.anchor.is_none() || self.pins.read()? != self.anchor {
            return Err(invalid("Invalid rotation state"));
        }
        self.image.base(old, new, crypto::random)
    }
}

impl Image {
    fn base(
        &self,
        old: &Digest,
        new: &Digest,
        mut nonce: impl FnMut() -> Result<[u8; 24]>,
    ) -> Result<RotationPayload> {
        let manifest = self.pin.manifest()?;
        let [_, _, group, epoch, _, _] = tuple(&manifest.scope)?;
        let group = fixed(group)?;
        let epoch = natural(epoch)?;
        let prior = ItemKeys::new(old, group, epoch);
        let next = epoch
            .checked_add(1)
            .ok_or_else(|| invalid("Epoch overflow"))?;
        let names = ItemKeys::new(new, group, next);
        let key = crypto::derive(
            new,
            b"ararat-sync/v2/epoch",
            array([text("base"), bytes(group), uint(next)]),
        );
        let mut seal = |aad: Value, value: Value| -> Result<Value> {
            let iv = nonce()?;
            let raw = Zeroizing::new(encode(&value));
            let padded = crypto::pad(&raw, 900 * CHUNK_PAYLOAD)?;
            Ok(array([
                bytes(iv),
                Value::Bytes(crypto::encrypt(&key, &iv, &padded, &encode(&aad))?),
            ]))
        };
        let clock = seal(Value::Null, self.state.high_water().value())?;
        let mut deleted = self.pin.deletions().clone();
        for (i, (id, desc, rev)) in self.directory.entries.iter().enumerate() {
            if let Some(rev) = rev
                && self.map.bitmap[i / 8] & (128 >> (i % 8)) == 0
            {
                deleted.insert(*id, (desc.clone(), *rev));
            }
        }
        deleted.retain(|_, (_, rev)| *rev > self.pin.floor);
        let count = self.map.items.len() + deleted.len();
        bounded(count, 1, 1, 1)?;
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for (k, entries) in &self.state.entries {
            groups
                .entry(names.name(family(k), &k.id))
                .or_default()
                .extend(entries);
        }
        let mut directory = Directory::default();
        let mut rows = vec![];
        let mut size = 0;
        for (id, entries) in groups {
            let k = &entries[0].operation.key;
            let old_id = prior.name(family(k), &k.id);
            let tombstone = entries
                .iter()
                .any(|e| e.operation.key.kind == family(k) && e.operation.verb == Verb::Delete);
            let (desc, revision) = if let Some(desc) = self.map.items.get(&old_id) {
                (desc, None)
            } else if let Some((desc, rev)) = deleted.get(&old_id) {
                (desc, Some(*rev))
            } else if tombstone {
                continue;
            } else {
                return Err(invalid("Missing rotation descriptor"));
            };
            let (generation, version, _, removed) = fields(desc)?;
            if removed != tombstone || removed != revision.is_some() {
                return Err(invalid("Rotation deletion mismatch"));
            }
            let aad = array([
                bytes(id),
                bytes(generation),
                bytes(version),
                revision.map_or(Value::Null, uint),
            ]);
            let row = seal(aad, array(entries.into_iter().map(entry_value)))?;
            size += encode(&row).len();
            if size > 900 * CHUNK_PAYLOAD {
                return Err(invalid("Rotation body too large"));
            }
            let desc =
                crypto::item::descriptor(generation, version, hash_value("row", &row), removed);
            directory.entries.push((id, desc, revision));
            rows.push(row);
        }
        if rows.len() != count {
            return Err(invalid("Incomplete rotation state"));
        }
        let previous = array([
            array(
                self.map
                    .items
                    .iter()
                    .map(|(id, d)| array([bytes(id), d.clone()])),
            ),
            bytes(&self.map.bitmap),
        ]);
        let mut chunks = vec![];
        let mut append = |v: Value| {
            let raw = encode(&v);
            chunks.extend(raw.chunks(CHUNK_PAYLOAD).map(<[u8]>::to_vec));
            raw.len().div_ceil(CHUNK_PAYLOAD)
        };
        let data = append(array([clock, array(rows)]));
        let old = append(previous);
        let entries = directory.value()?;
        let digest = hash_value("directory", &entries);
        bounded(count, data, old, append(entries))?;
        let fields = [
            uint(count as u64),
            bytes(digest),
            uint(data as u64),
            uint(old as u64),
            manifest.positions,
            array(chunks.iter().enumerate().map(|(i, c)| entry(i, c))),
        ];
        Ok(RotationPayload {
            fields,
            directory,
            chunks,
        })
    }
}

pub struct RotationPayload {
    fields: [Value; 6],
    directory: Directory,
    chunks: Vec<Vec<u8>>,
}

impl RotationPayload {
    pub fn size(&self) -> u64 {
        self.chunks.iter().map(|c| c.len() as u64).sum()
    }

    pub fn bind(self, lease: &RotationLease) -> Result<RotationBase> {
        if self.size() > lease.reserved_bytes {
            return Err(invalid("Insufficient rotation reservation"));
        }
        let index = array(std::iter::once(bytes(lease.id)).chain(self.fields));
        let mut directory = self.directory;
        directory.base = hash_value("index", &index);
        Ok(RotationBase {
            index,
            directory,
            chunks: self.chunks,
        })
    }
}

#[path = "rotation_journal.rs"]
mod saved;
#[path = "recovery_commit.rs"]
mod recovery_commit;
pub use recovery_commit::{RecoveryPlan, RecoveryStep, Recovered};
pub use saved::RotationStatus;
use saved::{Job, JobBody, Phase, Record};

pub enum RotationStep {
    Staged(RotationLease),
    Pending,
    Ready,
    Committed(EpochSecrets),
    Superseded,
    Review,
    Cancelled,
}

type Step = Result<RotationStep>;

fn switch_body(
    client: &Client<'_>, epoch: &Epoch, pin: &StatePin, base: &RotationBase,
    members: &BTreeMap<Device, crate::sync::roster::Member>, proposal: Proposal,
    lease: Group, capsule: Vec<u8>, tree: Digest,
) -> Result<Value> {
    let signer = digest(&crypto::public_key(&client.signing));
    let generation = epoch.generation();
    let group = epoch.group();
    let hash = pin.hash();
    let parent = pin.manifest()?;
    let directory = &base.directory;
    let tip = digest(&proposal.roster);
    let bitmap = vec![0; directory.entries.len().div_ceil(8)];
    let root = state_root(tree, directory.base, &bitmap);
    let mut positions = vec![];
    for p in list(&parent.positions)? {
        if members.contains_key(&fixed::<32>(&tuple::<4>(p)?[0])?) {
            positions.push(p.clone());
        }
    }
    let head = Manifest {
        scope: array([
            uint(2),
            bytes(generation),
            bytes(group),
            uint(epoch.epoch() + 1),
            uint(epoch.revision() + 1),
            bytes(tip),
        ]),
        revision: parent
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Revision exhausted"))?,
        positions: array(positions),
        root,
        transition: tip,
        parent: Some(hash),
        signer,
    }
    .sign(&client.signing)?;
    let link = array([
        bytes(hash),
        bytes(hash_value("manifest", &head)),
        bytes(parent.root),
        bytes(root),
        bytes(tip),
        bytes(directory.base),
        tuple::<7>(&base.index)?[2].clone(),
    ]);
    let signature =
        crypto::sign(&client.signing, &crypto::item::statement("rotation", &link));
    let body = array([
        bytes(&proposal.roster),
        proposal.handoffs(),
        bytes(lease),
        base.index.clone(),
        Value::Bytes(capsule),
        head,
        bytes(signature),
    ]);
    Ok(body)
}

impl Replica<'_> {
    pub fn prepare_rotation(
        &self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        selection: RecoverySelection<'_>,
        reviewed: &[Device],
    ) -> Result<()> {
        self.ensure_running()?;
        if self.image.handoff.is_some() {
            return Err(invalid("Finish installing the previous rotation"));
        }
        let signer = digest(&crypto::public_key(&client.signing));
        self.check_sponsor(epoch, signer)?;
        let job = Job::review(client, epoch, signer, content, selection, reviewed)?;
        Record::default().save(self, &client.signing, &job, true)
    }

    fn stage_rotation(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        seconds: u64,
        record: &mut Record,
        job: &mut Job,
    ) -> Step {
        let signer = self.image.pin.stored.local;
        let group = epoch.group();
        let read = crypto::epoch_key(content, group, epoch.epoch(), "relay");
        if crypto::public_key(&read) != epoch.roster().read_key(epoch.roster().tip()) {
            return Err(invalid("Rotation content key changed"));
        }
        if job.body == Value::Null {
            if self.sync(
                client,
                content,
                &read,
                seconds,
                128,
                &self.local_workspace()?,
            )? != Progress::Current
            {
                return Err(invalid("Sync must finish before rotation"));
            }
            self.check_sponsor(epoch, signer)?;
        }
        let selection = RecoverySelection {
            lost: &job.lost,
            keep: &job.keep,
        };
        let (members, _) = Proposal::survivors(epoch, signer, selection)?;
        let secrets = EpochSecrets::generate()?;

        let (payload, tree, lease) = loop {
            let hash = self.image.pin.hash();
            let payload = self.rotation_base(content, &secrets.content)?;
            let mut tree = Tree::default();
            for (id, desc, rev) in &payload.directory.entries {
                if rev.is_none() {
                    tree.set(*id, Some(desc))?;
                }
            }
            let tree = tree.root();
            let request = array([bytes(hash), uint(payload.size())]);
            if job.body != request {
                job.body = request;
                record.save(self, &client.signing, job, false)?;
            }
            match client.freeze_rotation(epoch.roster_tip(), hash, payload.size(), None, seconds) {
                Ok(mut lease) => {
                    match client.renew_rotation_stage(lease.id, None, seconds) {
                        Ok((expires, 0)) => {
                            lease.expires = expires;
                            break (payload, tree, lease);
                        }
                        Ok(_) => match client.abort_rotation(lease.id, None, seconds) {
                            Ok(()) | Err(StoreError(_, Http(409, _))) => {}
                            Err(e) => return Err(e),
                        },
                        Err(StoreError(_, Http(409, _))) => {}
                        Err(e) => return Err(e),
                    }
                    job.body = Value::Null;
                    record.save(self, &client.signing, job, false)?;
                    return Ok(RotationStep::Pending);
                }
                Err(StoreError(_, Http(409, _))) => {
                    job.body = Value::Null;
                    job.conflicts += 1;
                    if job.conflicts == 3 {
                        return Ok(RotationStep::Review);
                    }
                    record.save(self, &client.signing, job, false)?;
                    drop(payload);
                    let session = self.image.session(client, content, &read, seconds, 128)?;
                    if self.receive(&session, &mut None)?.is_some() || self.image.pin.hash() == hash
                    {
                        return Err(StoreError::http(409));
                    }
                    self.check_sponsor(epoch, signer)?;
                }
                Err(e) => return Err(e),
            }
        };
        let build = || -> Result<_> {
            self.check_sponsor(epoch, signer)?;
            let base = payload.bind(&lease)?;
            let directory = &base.directory;
            let (proposal, capsule) = Proposal::rotation_roster(
                epoch,
                &client.signing,
                &members,
                &secrets,
                directory.base,
                &[],
            )?;
            let body = switch_body(client, epoch, &self.image.pin, &base, &members, proposal,
                lease.id, capsule, tree)?;
            Ok((base, body))
        };
        let (base, body) = build().inspect_err(|_| {
            let _ = client.abort_rotation(lease.id, None, seconds);
        })?;
        job.body = body;
        job.expires = lease.expires;
        job.next = 0;
        record.stage(self, &client.signing, job, &base.chunks)?;
        Ok(RotationStep::Staged(lease))
    }
}

impl Replica<'_> {
    pub fn advance_rotation(
        &mut self,
        client: &Client<'_>,
        keys: &DeviceKeys,
        epoch: &Epoch,
        content: &Digest,
        operator: &Device,
        seconds: u64,
        cancel: bool,
    ) -> Step {
        if self.image.handoff.is_some() {
            return Err(invalid("Save rotated credentials first").into());
        }
        let mut record = Record::load(self.db)?;
        let candidate = keys.candidate()?;
        let confirmed =
            |job: &Job| job.confirmed(epoch, keys, client.replica_bootstrap(seconds, operator)?);
        let discard =
            |replica: &Self, record: &mut Record, job: Option<&mut Job>, abort, outcome| -> Step {
                let released = match abort {
                    Some(id) => match client.abort_rotation(id, None, seconds) {
                        Ok(()) => true,
                        Err(StoreError(_, Http(409, _))) => false,
                        Err(e) => return Err(e),
                    },
                    None => false,
                };
                if let Some(job) = job {
                    if !released
                        && tuple::<7>(&job.body).is_ok()
                        && let Some(result) = confirmed(job)?
                    {
                        return record.verified(replica, &client.signing, job, result);
                    }
                    if matches!(outcome, RotationStep::Pending) {
                        job.phase = Phase::Freeze;
                        job.body = Value::Null;
                        record.save(replica, &client.signing, job, true)?;
                        return Ok(outcome);
                    }
                }
                record.clear(replica, outcome)
            };
        let Ok(mut job) = record.job(&candidate.sign) else {
            return discard(self, &mut record, None, None, RotationStep::Review);
        };
        if candidate.seal != job.seal || candidate.id != self.image.pin.stored.local {
            return discard(self, &mut record, None, None, RotationStep::Review);
        }
        if crypto::public_key(&client.signing) != candidate.sign
            || !client.matches_state(epoch.group(), epoch.generation())
        {
            return Err(invalid("Rotation client changed"));
        }
        if matches!(
            job.phase,
            Phase::Check | Phase::Committed | Phase::Superseded
        ) {
            if let Some(outcome) = confirmed(&job)? {
                return record.verified(self, &client.signing, &mut job, outcome);
            }
            if job.phase != Phase::Check {
                return Err(invalid("Missing confirmed rotation"));
            }
            job.phase = Phase::Renew;
        }
        if epoch.roster_tip() != job.tip {
            return discard(
                self,
                &mut record,
                Some(&mut job),
                None,
                RotationStep::Review,
            );
        }
        self.ensure_running()?;
        self.check_sponsor(epoch, candidate.id)?;
        if job.phase == Phase::Writing && !cancel {
            let id = fixed(&tuple::<7>(&job.body)?[2])?;
            match discard(
                self,
                &mut record,
                Some(&mut job),
                Some(id),
                RotationStep::Pending,
            )? {
                RotationStep::Pending => (),
                other => return Ok(other),
            }
        }
        if job.phase == Phase::Freeze && !cancel {
            return match self.stage_rotation(client, epoch, content, seconds, &mut record, &mut job)
            {
                Ok(RotationStep::Review) => discard(
                    self,
                    &mut record,
                    Some(&mut job),
                    None,
                    RotationStep::Review,
                ),
                result => result,
            };
        }
        if let Phase::Abort(id) = job.phase {
            return discard(
                self,
                &mut record,
                Some(&mut job),
                Some(id),
                RotationStep::Cancelled,
            );
        }
        if matches!(job.phase, Phase::Freeze | Phase::CancelFreeze) {
            if job.body == Value::Null {
                return discard(
                    self,
                    &mut record,
                    Some(&mut job),
                    None,
                    RotationStep::Cancelled,
                );
            }
            job.phase = Phase::CancelFreeze;
            record.save(self, &client.signing, &job, false)?;
            let [hash, size] = tuple(&job.body)?;
            match client.freeze_rotation(job.tip, fixed(hash)?, number(size)?, None, seconds) {
                Ok(lease) => {
                    job.phase = Phase::Abort(lease.id);
                    record.save(self, &client.signing, &job, false)?;
                    return discard(
                        self,
                        &mut record,
                        Some(&mut job),
                        Some(lease.id),
                        RotationStep::Cancelled,
                    );
                }
                Err(StoreError(_, Http(403 | 409 | 507, _))) => {
                    return discard(
                        self,
                        &mut record,
                        Some(&mut job),
                        None,
                        RotationStep::Cancelled,
                    );
                }
                Err(e) => return Err(e),
            }
        }
        let [roster, _, stage, index, ..] = tuple::<7>(&job.body)?;
        let id = fixed(stage)?;
        let entries = list(&tuple::<7>(index)?[6])?;
        if cancel {
            job.phase = Phase::Abort(id);
            record.save(self, &client.signing, &job, false)?;
            return discard(
                self,
                &mut record,
                Some(&mut job),
                Some(id),
                RotationStep::Cancelled,
            );
        }
        let mut refusal = None;
        if job.phase == Phase::Upload && seconds.saturating_add(120) < job.expires {
            let result = if let Some(expected) = entries.get(job.next) {
                let chunk = saved::chunk(self.db, job.next, expected, false)?;
                client.upload_rotation(id, job.next as u64, &chunk, None, seconds)
            } else {
                job.phase = Phase::Check;
                record.save(self, &client.signing, &job, false)?;
                match client.rotation_request("switch", job.body.clone(), None, seconds) {
                    Ok((receipt, _)) => {
                        if receipt
                            != array([uint(epoch.revision() + 1), bytes(digest(binary(roster)?))])
                        {
                            return Err(invalid("Invalid rotation receipt"));
                        }
                        let outcome =
                            confirmed(&job)?.ok_or_else(|| invalid("Unconfirmed rotation"))?;
                        return record.verified(self, &client.signing, &mut job, outcome);
                    }
                    Err(e) => Err(e),
                }
            };
            match result {
                Ok(()) => {
                    job.next += 1;
                    record.save(self, &client.signing, &job, false)?;
                    return Ok(if job.next == entries.len() {
                        RotationStep::Ready
                    } else {
                        RotationStep::Pending
                    });
                }
                Err(error @ StoreError(_, Http(403, _))) if job.phase == Phase::Check => {
                    if let Some(outcome) = confirmed(&job)? {
                        return record.verified(self, &client.signing, &mut job, outcome);
                    }
                    return Err(error);
                }
                Err(error @ StoreError(_, Http(code @ (409 | 507), _))) => {
                    if job.phase == Phase::Check {
                        if let Some(outcome) = confirmed(&job)? {
                            return record.verified(self, &client.signing, &mut job, outcome);
                        }
                        if code == 409 {
                            job.conflicts += 1;
                        }
                    }
                    job.phase = Phase::Renew;
                    record.save(self, &client.signing, &job, false)?;
                    if code == 507 {
                        refusal = Some(error);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        match client.renew_rotation_stage(id, None, seconds) {
            Ok((expires, next)) => {
                if next > entries.len() as u64 {
                    return Err(invalid("Renew exceeds signed index"));
                }
                job.next = next as usize;
                job.expires = expires;
                job.phase = Phase::Upload;
                if job.conflicts >= 3 {
                    return discard(
                        self,
                        &mut record,
                        Some(&mut job),
                        Some(id),
                        RotationStep::Review,
                    );
                }
                record.save(self, &client.signing, &job, false)?;
            }
            Err(StoreError(_, Http(409, _))) => {
                let outcome = if job.conflicts >= 3 {
                    RotationStep::Review
                } else {
                    RotationStep::Pending
                };
                let result = discard(self, &mut record, Some(&mut job), None, outcome)?;
                if !matches!(result, RotationStep::Pending) {
                    return Ok(result);
                }
            }
            Err(e) => return Err(e),
        }
        refusal.map_or(Ok(RotationStep::Pending), Err)
    }
}

#[cfg(test)]
#[path = "rotation_test.rs"]
pub(crate) mod tests;
