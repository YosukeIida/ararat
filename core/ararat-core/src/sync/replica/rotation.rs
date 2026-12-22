use super::*;
use crate::sync::{
    crypto::Epoch,
    membership::{EpochSecrets, Proposal, RecoveryAuthorization, RecoverySelection},
    snapshot::CHUNK_PAYLOAD,
    transport::{RotationError, RotationLease},
};
use zeroize::Zeroizing;

pub struct RotationBase {
    pub index: Value,
    pub directory: Directory,
    chunks: Vec<Vec<u8>>,
}

fn entry(n: usize, data: &[u8]) -> Value {
    array([
        uint(n as u64),
        uint(data.len() as u64),
        bytes(hash_value("chunk", &bytes(data))),
    ])
}

fn bounded(count: usize, data: usize, old: usize, new: usize) -> Result<()> {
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
    ) -> std::result::Result<(), RotationError> {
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

pub struct PendingRotation {
    lease: RotationLease,
    base: RotationBase,
    body: Value,
    secrets: EpochSecrets,
    genesis: Device,
    signer: Device,
    group: Group,
    generation: Group,
    revision: u64,
}

impl Replica<'_> {
    pub fn prepare_rotation(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        selection: RecoverySelection<'_>,
        reviewed: &[Device],
        seconds: u64,
    ) -> std::result::Result<PendingRotation, RotationError> {
        self.ensure_running()?;
        let signer = digest(&crypto::public_key(&client.signing));
        self.check_sponsor(epoch, signer)?;
        let group = epoch.group();
        let generation = epoch.generation();
        let roster = epoch.roster();
        let read = crypto::epoch_key(content, group, epoch.epoch(), "relay");
        let (members, candidates) = Proposal::survivors(epoch, signer, selection)?;
        if !client.matches_state(group, generation)
            || roster.tip().hash != epoch.roster_tip()
            || crypto::public_key(&read) != roster.read_key(roster.tip())
            || candidates != reviewed
        {
            return Err(invalid("Rotation review does not match verified roster").into());
        }
        let secrets = EpochSecrets::generate()?;
        let mut retried = false;
        let (payload, tree, lease, hash) = loop {
            let hash = self.image.pin.hash();
            let payload = self.rotation_base(content, &secrets.content)?;
            let mut tree = Tree::default();
            for (id, desc, rev) in &payload.directory.entries {
                if rev.is_none() {
                    tree.set(*id, Some(desc))?;
                }
            }
            let tree = tree.root();
            match client.freeze_rotation(epoch.roster_tip(), hash, payload.size(), None, seconds) {
                Ok(lease) => break (payload, tree, lease, hash),
                Err(RotationError::Http(409)) if !retried => {
                    drop(payload);
                    let session = self.image.session(client, content, &read, seconds, 128)?;
                    if self.receive(&session, &mut None)?.is_some() || self.image.pin.hash() == hash
                    {
                        return Err(RotationError::Http(409));
                    }
                    self.check_sponsor(epoch, signer)?;
                    retried = true;
                }
                Err(e) => return Err(e),
            }
        };
        let build = || -> Result<_> {
            self.check_sponsor(epoch, signer)?;
            let parent = self.image.pin.manifest()?;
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
                bytes(lease.id),
                base.index.clone(),
                Value::Bytes(capsule),
                head,
                bytes(signature),
            ]);
            Ok((base, body))
        };
        let (base, body) = build().inspect_err(|_| {
            let _ = client.abort_rotation(lease.id, None, seconds);
        })?;
        Ok(PendingRotation {
            lease,
            base,
            body,
            secrets,
            genesis: roster.genesis_key,
            signer,
            group,
            generation,
            revision: epoch.revision() + 1,
        })
    }
}

impl PendingRotation {
    pub fn lease(&self) -> &RotationLease {
        &self.lease
    }

    fn check_client(&self, client: &Client<'_>) -> Result<()> {
        if !client.matches_state(self.group, self.generation)
            || digest(&crypto::public_key(&client.signing)) != self.signer
        {
            return Err(invalid("Rotation client changed"));
        }
        Ok(())
    }

    pub fn upload(
        &self,
        client: &Client<'_>,
        seconds: u64,
    ) -> std::result::Result<(), RotationError> {
        self.check_client(client)?;
        self.base.upload(client, &self.lease, None, seconds)
    }

    pub fn switch(
        &self,
        client: &Client<'_>,
        operator: &Device,
        seconds: u64,
    ) -> std::result::Result<&EpochSecrets, RotationError> {
        self.check_client(client)?;
        let (receipt, _) = client.rotation_request("switch", self.body.clone(), None, seconds)?;
        let roster = binary(&tuple::<7>(&self.body)?[0])?;
        if receipt != array([uint(self.revision), bytes(digest(roster))]) {
            return Err(invalid("Invalid rotation receipt").into());
        }
        let bootstrap = client.replica_bootstrap(seconds, operator)?;
        let verified = Epoch::verify_roster(
            &bootstrap.revisions,
            self.group,
            self.generation,
            self.genesis,
            &self.secrets.content,
        )?;
        let entry = verified.roster().revision(self.revision)?;
        if entry.hash != digest(roster)
            || entry.epoch != verified.epoch()
            || bootstrap.epoch != verified.epoch()
        {
            return Err(invalid("Rotation differs from verified roster").into());
        }
        Ok(&self.secrets)
    }
}

#[cfg(test)]
#[path = "rotation_test.rs"]
pub(crate) mod tests;
