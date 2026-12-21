use super::*;
use crate::sync::crypto::item::{ITEM_LIMIT, hash_value, statement};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

pub fn request_digest(raw: &[u8]) -> Result<Digest> {
    if raw.len() > LOG_LIMIT {
        return Err(invalid("Commit too large"));
    }
    Ok(hash_value("request", &bytes(raw)))
}

pub fn entry_hash(id: Digest, desc: &Value) -> Result<Digest> {
    fields(desc)?;
    Ok(hash_value("entry", &array([bytes(id), desc.clone()])))
}

pub fn state_root(tree: Digest, base: Digest, bitmap: &[u8]) -> Digest {
    hash_value(
        "root",
        &array([
            bytes(tree),
            bytes(base),
            bytes(hash_value("bitmap", &bytes(bitmap))),
        ]),
    )
}

fn fields(desc: &Value) -> Result<(Group, Group, Digest, bool)> {
    let [generation, version, hash, deleted] = tuple(desc)?;
    Ok((
        fixed(generation)?,
        fixed(version)?,
        fixed(hash)?,
        deleted
            .as_bool()
            .ok_or_else(|| invalid("Missing deletion flag"))?,
    ))
}

pub fn leaf(id: Digest, desc: &Value) -> Result<Value> {
    let (generation, version, hash, deleted) = fields(desc)?;
    if deleted {
        return Err(invalid("Tombstone in live tree"));
    }
    Ok(array([
        bytes(id),
        bytes(generation),
        bytes(version),
        bytes(hash),
    ]))
}

pub fn leaf_hash(id: Digest, desc: &Value) -> Result<Digest> {
    Ok(hash_value("leaf", &leaf(id, desc)?))
}

pub fn verify_leaf(expected: Digest, leaf: &Value) -> Result<()> {
    let [id, g, v, d] = tuple(leaf)?;
    fixed::<32>(id)?;
    fixed::<16>(g)?;
    fixed::<16>(v)?;
    fixed::<32>(d)?;
    if hash_value("leaf", leaf) != expected {
        return Err(invalid("Leaf mismatch"));
    }
    Ok(())
}

fn pair(left: Digest, right: Digest) -> Digest {
    hash_value("pair", &array([bytes(left), bytes(right)]))
}

static EMPTY: LazyLock<[Digest; 257]> = LazyLock::new(|| {
    let mut empty = [[0; 32]; 257];
    empty[256] = hash_value("empty", &Value::Null);
    for depth in (0..256).rev() {
        empty[depth] = pair(empty[depth + 1], empty[depth + 1]);
    }
    empty
});

fn ascend(key: &mut Digest, bit: usize) -> (Digest, bool) {
    let mask = 128 >> (bit % 8);
    let mut sibling = *key;
    sibling[bit / 8] ^= mask;
    let right = key[bit / 8] & mask != 0;
    key[bit / 8] &= !mask;
    (sibling, right)
}

// shortcut: caches up to 257 nodes per leaf, compact paths for the 100000-item benchmark in unit 5
#[derive(Default)]
pub struct Tree(BTreeMap<(usize, Digest), Digest>);
impl Tree {
    fn get(&self, depth: usize, key: Digest) -> Digest {
        self.0.get(&(depth, key)).copied().unwrap_or(EMPTY[depth])
    }

    pub fn root(&self) -> Digest {
        self.get(0, [0; 32])
    }

    pub fn set(&mut self, mut id: Digest, desc: Option<&Value>) -> Result<()> {
        let mut hash = desc
            .map(|d| leaf_hash(id, d))
            .transpose()?
            .unwrap_or(EMPTY[256]);
        for depth in (0..=256).rev() {
            if hash == EMPTY[depth] {
                self.0.remove(&(depth, id));
            } else {
                self.0.insert((depth, id), hash);
            }
            if depth == 0 {
                break;
            }
            let (sibling, right) = ascend(&mut id, depth - 1);
            let other = self.get(depth, sibling);
            hash = if right {
                pair(other, hash)
            } else {
                pair(hash, other)
            };
        }
        Ok(())
    }

    pub fn proof(&self, mut id: Digest) -> Value {
        let mut path = vec![];
        for bit in (0..256).rev() {
            let (sibling, _) = ascend(&mut id, bit);
            if let Some(hash) = self.0.get(&(bit + 1, sibling)) {
                path.push(array([uint(bit as u64), bytes(hash)]));
            }
        }
        array(path)
    }
}

pub fn verify_path(root: Digest, mut id: Digest, desc: Option<&Value>, path: &Value) -> Result<()> {
    let mut hash = desc
        .map(|d| leaf_hash(id, d))
        .transpose()?
        .unwrap_or(EMPTY[256]);
    let mut steps = list(path)?.iter().peekable();
    for bit in (0..256).rev() {
        let mut other = EMPTY[bit + 1];
        if let Some(step) = steps.peek() {
            let [index, sibling] = tuple(step)?;
            if number(index)? == bit as u64 {
                other = fixed(sibling)?;
                if other == EMPTY[bit + 1] {
                    return Err(invalid("Redundant proof step"));
                }
                steps.next();
            }
        }
        let (_, right) = ascend(&mut id, bit);
        hash = if right {
            pair(other, hash)
        } else {
            pair(hash, other)
        };
    }
    if steps.next().is_some() || hash != root {
        return Err(invalid("Invalid sparse path"));
    }
    Ok(())
}

fn signed(domain: &str, seed: &Digest, value: Value) -> Value {
    let sig = crypto::sign(seed, &statement(domain, &value));
    array([value, bytes(sig)])
}

fn check(domain: &str, key: &Device, expected: &Value, envelope: &Value) -> Result<()> {
    let [value, sig] = tuple(envelope)?;
    if value != expected {
        return Err(invalid("Unexpected signed fields"));
    }
    crypto::verify(key, &statement(domain, value), &fixed(sig)?)
}

fn scope_fields(scope: &Value) -> Result<(Group, u64)> {
    let [protocol, deployment, group, epoch, revision, hash] = tuple(scope)?;
    if number(protocol)? != 2 {
        return Err(invalid("Unsupported state protocol"));
    }
    fixed::<16>(deployment)?;
    natural(revision)?;
    fixed::<32>(hash)?;
    Ok((fixed(group)?, natural(epoch)?))
}

#[derive(Clone)]
pub struct Slot {
    pub scope: Value,
    pub author: Device,
    pub incarnation: Group,
    pub sequence: u64,
    pub operation: Group,
    pub expires: u64,
}

impl Slot {
    fn value(&self) -> Result<Value> {
        scope_fields(&self.scope)?;
        if self.sequence == 0 {
            return Err(invalid("Missing writer sequence"));
        }
        Ok(array([
            self.scope.clone(),
            bytes(self.author),
            bytes(self.incarnation),
            uint(self.sequence),
            bytes(self.operation),
            uint(self.expires),
        ]))
    }

    pub fn sign(&self, seed: &Digest) -> Result<Value> {
        if crypto::digest(&crypto::public_key(seed)) != self.author {
            return Err(invalid("Wrong slot signer"));
        }
        Ok(signed("slot", seed, self.value()?))
    }

    pub fn ticket(
        &self,
        request: &Value,
        id: Group,
        issued: u64,
        parent: Digest,
        revision: u64,
    ) -> Result<Value> {
        if issued >= self.expires
            || self.expires - issued > 60
            || revision < 2
            || tuple::<2>(request)?[0] != self.value()?
        {
            return Err(invalid("Invalid reservation"));
        }
        Ok(array([
            request.clone(),
            bytes(id),
            uint(issued),
            uint(self.expires.min(issued.saturating_add(5))),
            bytes(parent),
            uint(revision),
        ]))
    }

    pub fn check(
        &self,
        key: &Device,
        live: &Value,
        ticket: &Value,
        now: u64,
        parent: Digest,
        revision: u64,
    ) -> Result<()> {
        let [request, id, issued, expires, _, _] = tuple(ticket)?;
        check("slot", key, &self.value()?, request)?;
        if crypto::digest(key) != self.author
            || live != ticket
            || number(issued)? > now
            || now >= number(expires)?
            || self.ticket(request, fixed(id)?, number(issued)?, parent, revision)? != *ticket
        {
            return Err(invalid("Invalid or expired ticket"));
        }
        Ok(())
    }
}

fn positions(value: &Value) -> Result<()> {
    let entries = list(value)?;
    if entries.len() > MAX_MEMBERS {
        return Err(invalid("Too many positions"));
    }
    let mut last = None;
    for entry in entries {
        let [device, incarnation, seq, digest] = tuple(entry)?;
        let id = fixed::<32>(device)?;
        fixed::<16>(incarnation)?;
        natural(seq)?;
        fixed::<32>(digest)?;
        if last >= Some(id) {
            return Err(invalid("Unordered writer positions"));
        }
        last = Some(id);
    }
    Ok(())
}

#[derive(Clone)]
pub struct Batch {
    pub ticket: Value,
    pub clock: Clock,
    pub floor: u64,
    pub dependencies: Value,
    pub reads: Value,
    pub writes: Value,
}

impl Batch {
    pub fn from_signed(key: &Device, raw: &[u8]) -> Result<Self> {
        let envelope = decode(raw, LOG_LIMIT)?;
        let [value, _] = tuple(&envelope)?;
        let [ticket, clock, floor, dependencies, reads, writes] = tuple(value)?;
        let batch = Self {
            ticket: ticket.clone(),
            clock: Clock::parse(clock)?,
            floor: number(floor)?,
            dependencies: dependencies.clone(),
            reads: reads.clone(),
            writes: writes.clone(),
        };
        batch.slot(key)?;
        check("batch", key, &batch.value()?, &envelope)?;
        Ok(batch)
    }

    fn slot(&self, key: &Device) -> Result<Slot> {
        let [request, _, issued, _, parent, revision] = tuple(&self.ticket)?;
        let [scope, author, incarnation, seq, operation, expires] =
            tuple(&tuple::<2>(request)?[0])?;
        let slot = Slot {
            scope: scope.clone(),
            author: fixed(author)?,
            incarnation: fixed(incarnation)?,
            sequence: natural(seq)?,
            operation: fixed(operation)?,
            expires: natural(expires)?,
        };
        slot.check(
            key,
            &self.ticket,
            &self.ticket,
            number(issued)?,
            fixed(parent)?,
            natural(revision)?,
        )?;
        if self.clock.device != slot.author
            || self.clock.millis > number(issued)?.saturating_add(300).saturating_mul(1000)
            || self.floor >= number(revision)?
        {
            return Err(invalid("Invalid batch authority or floor"));
        }
        Ok(slot)
    }

    fn value(&self) -> Result<Value> {
        positions(&self.dependencies)?;
        if list(&self.reads)?.len() > 2048 {
            return Err(invalid("Read set exceeds wire limit"));
        }
        let mut reads = BTreeMap::new();
        let mut ordinals = BTreeSet::new();
        for entry in list(&self.reads)? {
            let [id, old, ordinal] = tuple(entry)?;
            let id = fixed::<32>(id)?;
            if reads.last_key_value().is_some_and(|(prev, _)| *prev >= id) {
                return Err(invalid("Unordered read set"));
            }
            let previous = if old.is_null() {
                None
            } else {
                Some(fields(old)?)
            };
            if !ordinal.is_null() {
                let [base, index, hash] = tuple(ordinal)?;
                fixed::<32>(base)?;
                if fixed::<32>(hash)? != entry_hash(id, old)?
                    || number(index)? >= 100000
                    || !ordinals.insert(number(index)?)
                {
                    return Err(invalid("Invalid base version"));
                }
            }
            reads.insert(id, previous);
        }
        let mut last = None;
        for entry in list(&self.writes)? {
            let [id, new] = tuple(entry)?;
            let id = fixed::<32>(id)?;
            let (generation, version, _, deleted) = fields(new)?;
            let valid = match reads.get(&id) {
                None => false,
                Some(None) => !deleted,
                Some(Some((g, v, _, was_deleted))) => {
                    version != *v
                        && if *was_deleted && !deleted {
                            generation != *g
                        } else {
                            generation == *g
                        }
                }
            };
            if !valid || last >= Some(id) {
                return Err(invalid("Invalid write precondition or order"));
            }
            last = Some(id);
        }
        if last.is_none() {
            return Err(invalid("Empty batch"));
        }
        Ok(array([
            self.ticket.clone(),
            self.clock.value(),
            uint(self.floor),
            self.dependencies.clone(),
            self.reads.clone(),
            self.writes.clone(),
        ]))
    }

    pub fn sign(&self, seed: &Digest) -> Result<Value> {
        self.slot(&crypto::public_key(seed))?;
        Ok(signed("batch", seed, self.value()?))
    }

    pub fn verify(&self, key: &Device, envelope: &Value, rows: &[Value]) -> Result<()> {
        let slot = self.slot(key)?;
        let (group, epoch) = scope_fields(&slot.scope)?;
        check("batch", key, &self.value()?, envelope)?;
        let writes = list(&self.writes)?;
        if writes.len() != rows.len()
            || encode(envelope).len() + encode(&array(rows.to_vec())).len() > LOG_LIMIT
        {
            return Err(invalid("Invalid batch size"));
        }
        for (write, row) in writes.iter().zip(rows) {
            let [id, desc] = tuple(write)?;
            let (g, v, hash, deleted) = fields(desc)?;
            let [body, sig] = tuple(row)?;
            let [aad, nonce, cipher] = tuple(body)?;
            fixed::<24>(nonce)?;
            let len = binary(cipher)?.len();
            if encode(row).len() > ITEM_LIMIT
                || len < 1040
                || len % 1024 != 16
                || hash_value("row", row) != hash
                || *aad
                    != array([
                        uint(2),
                        bytes(group),
                        uint(epoch),
                        bytes(slot.author),
                        bytes(slot.operation),
                        id.clone(),
                        bytes(g),
                        bytes(v),
                        Value::Bool(deleted),
                    ])
            {
                return Err(invalid("Row does not match signed write"));
            }
            crypto::verify(
                key,
                &statement("item", &bytes(hash_value("ciphertext", body))),
                &fixed(sig)?,
            )?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct Manifest {
    pub scope: Value,
    pub revision: u64,
    pub positions: Value,
    pub root: Digest,
    pub transition: Digest,
    pub parent: Option<Digest>,
    pub signer: Device,
}

impl Manifest {
    pub fn from_signed(key: &Device, raw: &[u8]) -> Result<Self> {
        let envelope = decode(raw, LOG_LIMIT)?;
        let [value, _] = tuple(&envelope)?;
        let [scope, revision, positions, root, transition, parent, signer] = tuple(value)?;
        let manifest = Self {
            scope: scope.clone(),
            revision: natural(revision)?,
            positions: positions.clone(),
            root: fixed(root)?,
            transition: fixed(transition)?,
            parent: maybe_fixed(parent)?,
            signer: fixed(signer)?,
        };
        manifest.verify(key, &envelope)?;
        Ok(manifest)
    }

    fn value(&self, key: &Device) -> Result<Value> {
        scope_fields(&self.scope)?;
        positions(&self.positions)?;
        if crypto::digest(key) != self.signer
            || self.revision == 0
            || self.parent.is_none() != (self.revision == 1)
        {
            return Err(invalid("Invalid manifest signer or parent"));
        }
        Ok(array([
            self.scope.clone(),
            uint(self.revision),
            self.positions.clone(),
            bytes(self.root),
            bytes(self.transition),
            optional(self.parent),
            bytes(self.signer),
        ]))
    }

    pub fn sign(&self, seed: &Digest) -> Result<Value> {
        Ok(signed(
            "manifest",
            seed,
            self.value(&crypto::public_key(seed))?,
        ))
    }
    pub fn verify(&self, key: &Device, envelope: &Value) -> Result<()> {
        check("manifest", key, &self.value(key)?, envelope)
    }

    pub fn proof(&self, seed: &Digest, batch: &Batch, signed: Value) -> Result<Value> {
        let proof = array([signed, self.sign(seed)?]);
        self.verify_proof(&crypto::public_key(seed), batch, &proof)?;
        Ok(proof)
    }

    pub fn verify_commit(&self, key: &Device, batch: &Batch, raw: &[u8]) -> Result<()> {
        let value = decode(raw, LOG_LIMIT)?;
        let [proof, rows] = tuple(&value)?;
        self.verify_proof(key, batch, proof)?;
        batch.verify(key, &tuple::<2>(proof)?[0], list(rows)?)
    }

    pub fn verify_proof(&self, key: &Device, batch: &Batch, proof: &Value) -> Result<()> {
        let [signed, manifest] = tuple(proof)?;
        self.verify(key, manifest)?;
        let slot = batch.slot(key)?;
        check("batch", key, &batch.value()?, signed)?;
        let [_, _, _, _, parent, revision] = tuple(&batch.ticket)?;
        let position = array([
            bytes(slot.author),
            bytes(slot.incarnation),
            uint(slot.sequence),
            bytes(self.transition),
        ]);
        if self.scope != slot.scope
            || self.parent != Some(fixed(parent)?)
            || self.revision != number(revision)?
            || self.transition != hash_value("batch", signed)
            || !list(&self.positions)?.contains(&position)
        {
            return Err(invalid("Transition does not match manifest"));
        }
        Ok(())
    }
}
