use super::*;
use crate::sync::{
    membership::RecoveryAuthorization,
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
    pub fn rotation_base(
        &self,
        old: &Digest,
        new: &Digest,
        lease: &RotationLease,
    ) -> Result<RotationBase> {
        self.ensure_running()?;
        if old == new || self.anchor.is_none() || self.pins.read()? != self.anchor {
            return Err(invalid("Invalid rotation state"));
        }
        self.image.base(old, new, lease, crypto::random)
    }
}

impl Image {
    fn base(
        &self,
        old: &Digest,
        new: &Digest,
        lease: &RotationLease,
        mut nonce: impl FnMut() -> Result<[u8; 24]>,
    ) -> Result<RotationBase> {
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
        let index = array([
            bytes(lease.id),
            uint(count as u64),
            bytes(digest),
            uint(data as u64),
            uint(old as u64),
            manifest.positions,
            array(chunks.iter().enumerate().map(|(i, c)| entry(i, c))),
        ]);
        directory.base = hash_value("index", &index);
        let base = RotationBase {
            index,
            directory,
            chunks,
        };
        base.check(lease)?;
        Ok(base)
    }
}

#[cfg(test)]
#[path = "rotation_test.rs"]
pub(crate) mod tests;
