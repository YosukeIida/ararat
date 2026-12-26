use crate::sync::{
    Result,
    crypto::{
        self,
        item::{hash_value, statement},
    },
    invalid,
    pins::StatePin,
    roster::Roster,
    snapshot::state::{Batch, Manifest, Tree, fields, state_root},
    wire::*,
};
use std::collections::{BTreeMap, BTreeSet};

pub type Deletions = BTreeMap<Digest, (Value, u64)>;

#[cfg(any(test, feature = "test-counts"))]
thread_local! {
    pub static TREE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) fn deletion_digest(entries: &Deletions) -> Digest {
    hash_value(
        "deletions",
        &array(
            entries
                .iter()
                .map(|(id, (desc, rev))| array([bytes(id), desc.clone(), uint(*rev)])),
        ),
    )
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct Directory {
    pub base: Digest,
    pub entries: Vec<(Digest, Value, Option<u64>)>,
}

impl Directory {
    pub fn digest(&self) -> Result<Digest> {
        Ok(hash_value("directory", &self.value()?))
    }

    pub(in crate::sync) fn value(&self) -> Result<Value> {
        if self.entries.len() > 100000 {
            return Err(invalid("Oversized base directory"));
        }
        let mut entries = vec![];
        let mut ids = BTreeSet::new();
        for (id, desc, deletion) in &self.entries {
            if !ids.insert(id) || fields(desc)?.3 != deletion.is_some() || *deletion == Some(0) {
                return Err(invalid("Invalid base deletion"));
            }
            entries.push(array([
                bytes(id),
                desc.clone(),
                deletion.map_or(Value::Null, uint),
            ]));
        }
        Ok(array(entries))
    }
}

#[derive(Default, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Map {
    pub items: BTreeMap<Digest, Value>,
    pub bitmap: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum VerifyError {
    BelowFloor,
    MissingProofs,
    MissingDirectory,
    Rollback,
    Fork,
    InvalidProof(crate::sync::Error),
    InvalidMembership(crate::sync::Error),
}

impl From<crate::sync::Error> for VerifyError {
    fn from(error: crate::sync::Error) -> Self {
        Self::InvalidProof(error)
    }
}

type Verification<T> = std::result::Result<T, VerifyError>;

#[derive(Clone)]
pub struct CachedMap {
    map: Map,
    pub(in crate::sync) tree: Tree,
}

impl CachedMap {
    pub(in crate::sync) fn matches(&self, map: &Map) -> bool {
        self.map == *map
    }
}

pub enum Source<'a> {
    Cached(&'a CachedMap),
    Pinned(Map),
    Current(Map),
}

#[derive(Clone, Copy)]
pub struct HeadCut {
    pub revision: u64,
    pub hash: Digest,
    pub floor: u64,
}

pub struct Candidate {
    pub pin: StatePin,
    pub cache: CachedMap,
}

pub type Authorities = BTreeMap<u64, BTreeMap<Device, (Device, Group)>>;

struct Step {
    revision: u64,
    batch: Batch,
    root: Digest,
}

pub(in crate::sync) fn verify_history(
    pin: &mut StatePin, proofs: &[Vec<u8>], target: HeadCut, roster: &Roster, successor: Option<Device>,
) -> Verification<()> {
    chain(pin, proofs, target, Some(roster), successor, &mut Authorities::new()).map(|_| ())
}

fn chain(
    pin: &mut StatePin,
    proofs: &[Vec<u8>],
    target: HeadCut,
    roster: Option<&Roster>,
    successor: Option<Device>,
    authorities: &mut Authorities,
) -> Verification<Vec<Step>> {
    let mut parent = pin.manifest()?;
    if parent.revision < target.floor {
        return Err(VerifyError::BelowFloor);
    }
    if target.revision < parent.revision {
        return Err(VerifyError::Rollback);
    }
    if target.revision.checked_sub(parent.revision) != Some(proofs.len() as u64) {
        return Err(VerifyError::MissingProofs);
    }
    let mut steps = Vec::new();
    let mut known = BTreeMap::new();
    let mut limits = BTreeMap::new();
    for raw in proofs {
        let proof = decode(raw, LOG_LIMIT)?;
        let [signed, envelope] = tuple(&proof)?;
        if tuple::<2>(signed)?[0].as_text() == Some("membership") {
            let roster = roster.ok_or_else(|| invalid("Missing membership authority"))?;
            let previous = pin
                .stored
                .members
                .iter()
                .map(|&(key, inc)| (crypto::digest(&key), (key, inc)))
                .collect();
            pin.advance_roster(roster, &encode(envelope), None)
                .map_err(|error| match error {
                    VerifyError::InvalidProof(cause) => VerifyError::InvalidMembership(cause),
                    other => other,
                })?;
            parent = pin.manifest()?;
            if fixed::<32>(&tuple::<2>(signed)?[1])? != parent.transition {
                return Err(invalid("Invalid membership proof").into());
            }
            if roster.replacement_for(pin.stored.local) == Some(parent.signer)
                && successor.is_some_and(|id| roster.lineage(parent.signer, id).is_some())
            {
                pin.stored.local = parent.signer;
                pin.own.clear();
            }
            pin.member(pin.stored.local)?;
            authorities.insert(parent.revision, previous);
            continue;
        }
        let signer = fixed(&tuple::<7>(&tuple::<2>(envelope)?[0])?[6])?;
        let (key, incarnation) = pin.member(signer)?;
        let next = encode(envelope);
        let manifest = Manifest::from_signed(&key, &next)?;
        let batch = Batch::from_signed(&key, &encode(signed))?;
        manifest.verify_proof(&key, &batch, &proof)?;
        let slot = batch.slot(&key)?;
        let parent_hash = pin.hash();
        if manifest.scope != parent.scope
            || slot.incarnation != incarnation
            || manifest.revision != parent.revision + 1
        {
            return Err(invalid("Discontinuous state authority or parent").into());
        }
        if manifest.parent != Some(parent_hash) {
            return Err(VerifyError::Fork);
        }
        let mut expected = BTreeMap::new();
        for entry in list(&parent.positions)? {
            let [author, inc, seq, hash] = tuple(entry)?;
            let id = fixed::<32>(author)?;
            let writer = (id, fixed::<16>(inc)?);
            let seq = natural(seq)?;
            let hash = fixed::<32>(hash)?;
            if let Some((prior, digest)) = limits.insert(writer, (seq, hash))
                && prior != seq
            {
                known.insert((writer, prior), digest);
            }
            expected.insert(id, entry.clone());
        }
        for entry in list(&batch.dependencies)? {
            let [author, inc, seq, hash] = tuple(entry)?;
            let writer = (fixed::<32>(author)?, fixed::<16>(inc)?);
            let seq = natural(seq)?;
            let hash = fixed::<32>(hash)?;
            let &(last, tip) = limits
                .get(&writer)
                .ok_or_else(|| invalid("Unknown writer dependency"))?;
            if writer.0 == pin.stored.local
                && pin
                    .own
                    .get(&(writer.1, seq))
                    .is_some_and(|(_, saved)| *saved != hash)
            {
                return Err(VerifyError::Fork);
            }
            if seq > last
                || (seq == last && hash != tip)
                || known
                    .get(&(writer, seq))
                    .is_some_and(|saved| *saved != hash)
            {
                return Err(invalid("Unverified writer dependency").into());
            }
        }
        let mut last = 0;
        if let Some(entry) = expected.get(&signer) {
            let [_, inc, seq, _] = tuple(entry)?;
            if fixed::<16>(inc)? != incarnation {
                return Err(invalid("Writer incarnation changed").into());
            }
            last = natural(seq)?;
        }
        expected.insert(
            signer,
            array([
                bytes(signer),
                bytes(slot.incarnation),
                uint(slot.sequence),
                bytes(manifest.transition),
            ]),
        );
        if last.checked_add(1) != Some(slot.sequence)
            || manifest.positions != array(expected.into_values())
        {
            return Err(invalid("Invalid writer positions").into());
        }
        if signer == pin.stored.local {
            pin.own.insert(
                (incarnation, slot.sequence),
                (manifest.revision, manifest.transition),
            );
        }
        steps.push(Step {
            revision: manifest.revision,
            batch,
            root: manifest.root,
        });
        pin.ancestors.insert(parent.revision, parent_hash);
        parent = manifest;
        pin.stored.signed = next;
    }
    if pin.hash() != target.hash {
        return Err(VerifyError::Fork);
    }
    pin.floor = target.floor;
    pin.own.retain(|_, (revision, _)| *revision > target.floor);
    Ok(steps)
}

fn reads(batch: &Batch) -> Result<BTreeMap<Digest, (&Value, &Value)>> {
    list(&batch.reads)?
        .iter()
        .map(|read| {
            let [id, old, ordinal] = tuple(read)?;
            Ok((fixed(id)?, (old, ordinal)))
        })
        .collect()
}

fn recreates(batch: &Batch, id: &Digest) -> Result<bool> {
    for write in list(&batch.writes)? {
        let [key, new] = tuple(write)?;
        if fixed::<32>(key)? == *id {
            return Ok(live(new)?.is_some());
        }
    }
    Ok(false)
}

fn live(value: &Value) -> Result<Option<&Value>> {
    Ok(if value.is_null() || fields(value)?.3 {
        None
    } else {
        Some(value)
    })
}

pub(in crate::sync) fn restore_batch(
    map: &mut Map,
    batch: &Batch,
    mut overwritten: Option<&mut BTreeMap<Digest, Value>>,
) -> Result<()> {
    let reads = reads(batch)?;
    for write in list(&batch.writes)? {
        let [id, new] = tuple(write)?;
        let id = fixed(id)?;
        let &(old, ordinal) = reads.get(&id).ok_or_else(|| invalid("Missing read"))?;
        if map.items.get(&id) != live(new)? {
            return Err(invalid("Current descriptor mismatch"));
        }
        if !ordinal.is_null() {
            let index = number(&tuple::<3>(ordinal)?[1])? as usize;
            let byte = map
                .bitmap
                .get_mut(index / 8)
                .ok_or_else(|| invalid("Missing bitmap byte"))?;
            let mask = 128 >> (index % 8);
            if *byte & mask == 0 {
                return Err(invalid("Missing base mask"));
            }
            *byte &= !mask;
        }
        if let Some(deletions) = overwritten.as_deref_mut() {
            deletions.remove(&id);
            if ordinal.is_null() && !old.is_null() && fields(old)?.3 {
                deletions.insert(id, old.clone());
            }
        }
        if let Some(value) = live(old)? {
            map.items.insert(id, value.clone());
        } else {
            map.items.remove(&id);
        }
    }
    Ok(())
}

pub(in crate::sync) fn verify_pairing_prefix(
    pin: &StatePin,
    base: Digest,
    map: Map,
    proofs: &[Vec<u8>],
    target: HeadCut,
    roster: &Roster,
    successor: Option<Device>,
) -> Verification<Candidate> {
    let mut next = pin.clone();
    let steps = chain(&mut next, proofs, target, Some(roster), successor, &mut Authorities::new())?;
    let mut tree = Tree::default();
    for (&id, desc) in &map.items {
        tree.set(id, Some(desc))?;
    }
    let mut prior = map.clone();
    let mut root = tree.clone();
    for step in steps.iter().rev() {
        if state_root(root.root(), base, &prior.bitmap) != step.root {
            return Err(VerifyError::Fork);
        }
        restore_batch(&mut prior, &step.batch, None)?;
        for write in list(&step.batch.writes)? {
            let id = fixed(&tuple::<2>(write)?[0])?;
            root.set(id, prior.items.get(&id))?;
        }
    }
    if state_root(root.root(), base, &prior.bitmap) != pin.manifest()?.root {
        return Err(VerifyError::Fork);
    }
    for step in steps {
        for write in list(&step.batch.writes)? {
            let [id, desc] = tuple(write)?;
            let id = fixed(id)?;
            if fields(desc)?.3 {
                next.deletions.insert(id, (desc.clone(), step.revision));
            } else {
                next.deletions.remove(&id);
            }
        }
    }
    next.stored.deletion_hash = deletion_digest(&next.deletions);
    Ok(Candidate { pin: next, cache: CachedMap { map, tree } })
}

pub fn verify(
    pin: &StatePin,
    directory: &Directory,
    source: Source<'_>,
    proofs: &[Vec<u8>],
    target: HeadCut,
) -> Verification<Candidate> {
    Ok(verify_epoch(pin, directory, source, proofs, target, None)?.0)
}

pub fn verify_epoch(
    pin: &StatePin,
    directory: &Directory,
    source: Source<'_>,
    proofs: &[Vec<u8>],
    target: HeadCut,
    roster: Option<&Roster>,
) -> Verification<(Candidate, Authorities)> {
    verify_epoch_with_pin(pin, directory, source, proofs, target, roster, None, |_| Ok(()))
}

pub(in crate::sync) fn verify_epoch_with_pin(
    pin: &StatePin,
    directory: &Directory,
    source: Source<'_>,
    proofs: &[Vec<u8>],
    target: HeadCut,
    roster: Option<&Roster>,
    successor: Option<Device>,
    inspect: impl FnOnce(&Map) -> Result<()>,
) -> Verification<(Candidate, Authorities)> {
    let mut next = pin.clone();
    let mut authorities = BTreeMap::new();
    let steps = chain(&mut next, proofs, target, roster, successor, &mut authorities)?;
    if directory.digest()? != pin.stored.directory
        || directory
            .entries
            .iter()
            .any(|(_, _, r)| r.is_some_and(|n| n > target.revision - proofs.len() as u64))
    {
        return Err(invalid("Base directory mismatch").into());
    }
    let (mut map, cached) = match source {
        Source::Cached(CachedMap { map, tree }) => (map.clone(), Some(tree.clone())),
        Source::Pinned(map) => (map, None),
        Source::Current(mut map) => {
            for step in steps.iter().rev() { restore_batch(&mut map, &step.batch, None)?; }
            (map, None)
        }
    };
    if map.bitmap.len() != directory.entries.len().div_ceil(8) || map.items.len() > 100000 {
        return Err(invalid("Invalid state size").into());
    }
    let mut base = BTreeMap::new();
    if deletion_digest(&pin.deletions) != pin.stored.deletion_hash {
        return Err(invalid("Missing pinned deletion evidence").into());
    }
    let mut deleted = std::mem::take(&mut next.deletions);
    for (index, (id, desc, revision)) in directory.entries.iter().enumerate() {
        if map.bitmap[index / 8] & (128 >> (index % 8)) == 0 {
            if map.items.get(id) != live(desc)? {
                return Err(invalid("Invalid unmasked base").into());
            }
            base.insert(*id, index);
            if let Some(revision) = revision {
                deleted.insert(*id, (desc.clone(), *revision));
            }
        }
    }
    let mut tree = if let Some(tree) = cached {
        tree
    } else {
        #[cfg(any(test, feature = "test-counts"))]
        TREE_BUILDS.with(|count| count.set(count.get() + 1));
        let mut tree = Tree::default();
        for (&id, desc) in &map.items {
            tree.set(id, Some(desc))?;
        }
        tree
    };
    if state_root(tree.root(), directory.base, &map.bitmap) != pin.manifest()?.root {
        return Err(invalid("Pinned root mismatch").into());
    }
    inspect(&map)?;
    for step in steps {
        let batch = &step.batch;
        for (id, (old, ordinal)) in reads(batch)? {
            let tombstone = deleted.get(&id);
            let collected = tombstone.is_some_and(|(_, revision)| *revision <= batch.floor);
            let prior = map.items.get(&id).or_else(|| {
                tombstone
                    .filter(|_| !collected || base.contains_key(&id))
                    .map(|(desc, _)| desc)
            });
            if prior.unwrap_or(&Value::Null) != old {
                return Err(invalid("Read precondition mismatch").into());
            }
            if collected && base.contains_key(&id) && !recreates(batch, &id)? {
                return Err(invalid("Collected base deletion without a recreation").into());
            }
            match base.get(&id) {
                Some(index) => {
                    let [hash, n, _] = tuple(ordinal)?;
                    if fixed::<32>(hash)? != directory.base || number(n)? != *index as u64 {
                        return Err(invalid("Wrong base coordinate").into());
                    }
                }
                None if !ordinal.is_null() => {
                    return Err(invalid("Unexpected base coordinate").into());
                }
                None => {}
            }
        }
        for write in list(&batch.writes)? {
            let [id, new] = tuple(write)?;
            let id = fixed(id)?;
            if let Some(index) = base.remove(&id) {
                map.bitmap[index / 8] |= 128 >> (index % 8);
            }
            tree.set(id, live(new)?)?;
            if fields(new)?.3 {
                map.items.remove(&id);
                deleted.insert(id, (new.clone(), step.revision));
            } else {
                deleted.remove(&id);
                map.items.insert(id, new.clone());
            }
        }
        if map.items.len() > 100000
            || state_root(tree.root(), directory.base, &map.bitmap) != step.root
        {
            return Err(invalid("Transition root mismatch").into());
        }
    }
    deleted.retain(|id, _| !base.contains_key(id));
    next.stored.deletion_hash = deletion_digest(&deleted);
    next.deletions = deleted;
    Ok((
        Candidate {
            pin: next,
            cache: CachedMap { map, tree },
        },
        authorities,
    ))
}

impl Candidate {
    pub fn map(&self) -> &Map {
        &self.cache.map
    }
    pub fn change_roster(
        &self,
        roster: &Roster,
        signed: &[u8],
        rotation: Option<(&Directory, [u8; 64])>,
    ) -> Verification<Self> {
        let mut pin = self.pin.clone();
        let cache = pin
            .advance_roster(roster, signed, rotation)?
            .unwrap_or_else(|| self.cache.clone());
        Ok(Self { pin, cache })
    }
}

impl StatePin {
    fn advance_roster(
        &mut self,
        roster: &Roster,
        signed: &[u8],
        rotation: Option<(&Directory, [u8; 64])>,
    ) -> Verification<Option<CachedMap>> {
        let parent = self.manifest()?;
        let [_, deployment, group, epoch, revision, hash] = tuple(&parent.scope)?;
        let number = natural(revision)?;
        let previous = roster.revision(number)?;
        let current = roster.revision(number + 1)?;
        if roster.group != fixed::<16>(group)?
            || roster.generation != fixed::<16>(deployment)?
            || previous.epoch != natural(epoch)?
            || previous.hash != fixed::<32>(hash)?
            || current.recovery.is_some()
        {
            return Err(invalid("Roster does not extend pinned authority").into());
        }
        let prior = self.hash();
        let mut members = vec![];
        for (&id, member) in &current.members {
            let incarnation = if previous.members.contains_key(&id) {
                self.member(id)?.1
            } else {
                current.hash[..16].try_into().unwrap()
            };
            members.push((member.sign, incarnation));
        }
        self.stored.members = members;
        self.ancestors.insert(parent.revision, prior);
        self.stored.signed = signed.to_vec();
        let next = self.manifest()?;
        let mut positions = vec![];
        for entry in list(&parent.positions)? {
            if previous.epoch == current.epoch
                || current
                    .members
                    .contains_key(&fixed::<32>(&tuple::<4>(entry)?[0])?)
            {
                positions.push(entry.clone());
            }
        }
        let signer = if current.members.contains_key(&current.author) {
            current.author
        } else {
            *current
                .members
                .keys()
                .find(|id| !previous.members.contains_key(*id))
                .ok_or_else(|| invalid("No admitted signer"))?
        };
        if next.scope
            != array([
                uint(2),
                deployment.clone(),
                group.clone(),
                uint(current.epoch),
                uint(number + 1),
                bytes(current.hash),
            ])
            || next.signer != signer
            || parent.revision.checked_add(1) != Some(next.revision)
            || next.transition != current.hash
            || next.positions != array(positions)
        {
            return Err(invalid("Invalid membership manifest").into());
        }
        if next.parent != Some(prior) {
            return Err(VerifyError::Fork);
        }
        let cache = match rotation {
            None if previous.epoch == current.epoch && parent.root == next.root => {
                return Ok(None);
            }
            Some((directory, signature))
                if current.epoch != previous.epoch && directory.base == current.base =>
            {
                if directory
                    .entries
                    .iter()
                    .any(|(_, _, r)| r.is_some_and(|n| n > parent.revision))
                {
                    return Err(invalid("Future deletion in rotation base").into());
                }
                let hash = directory.digest()?;
                let link = array([
                    bytes(prior),
                    bytes(self.hash()),
                    bytes(parent.root),
                    bytes(next.root),
                    bytes(current.hash),
                    bytes(current.base),
                    bytes(hash),
                ]);
                crypto::verify(
                    &self.member(next.signer)?.0,
                    &statement("rotation", &link),
                    &signature,
                )?;
                let mut items = BTreeMap::new();
                let mut tree = Tree::default();
                for (id, value, _) in &directory.entries {
                    if let Some(desc) = live(value)? {
                        tree.set(*id, Some(desc))?;
                        items.insert(*id, desc.clone());
                    }
                }
                let bitmap = vec![0; directory.entries.len().div_ceil(8)];
                if state_root(tree.root(), directory.base, &bitmap) != next.root {
                    return Err(invalid("Invalid rotation root").into());
                }
                self.stored.directory = hash;
                self.deletions.clear();
                self.stored.deletion_hash = deletion_digest(&self.deletions);
                CachedMap {
                    map: Map { items, bitmap },
                    tree,
                }
            }
            _ => return Err(invalid("Missing or unexpected rotation link").into()),
        };
        Ok(Some(cache))
    }
}
