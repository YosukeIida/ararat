use super::{
    Result,
    crypto::{self, BlobKeys, Epoch},
    invalid,
    merge::{SnapshotCut, LogState},
    wire::*,
};

const MAX_CHUNKS: usize = 900;
pub(super) const CHUNK_PAYLOAD: usize = CHUNK_LIMIT - 4;
pub(super) const RETIRED_CHECKPOINT_AUTHOR: &str = "Periodic checkpoint author was removed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Genesis,
    Periodic,
    Rotation,
}

pub struct Snapshot {
    pub manifest: Vec<u8>,
    pub chunks: Vec<Vec<u8>>,
}

pub(super) fn chunk_names(manifest: &[u8]) -> Result<Vec<Digest>> {
    let manifest = decode(manifest, 128 * 1024)?;
    let [statement, _] = tuple(&manifest)?;
    let fields = tuple::<11>(statement)?;
    let list = list(&fields[10])?;
    if list.len() > MAX_CHUNKS { return Err(invalid("Too many snapshot chunks")); }
    list.iter().map(|entry| { let [_, name, _] = tuple(entry)?; fixed(name) }).collect()
}

pub struct Verified {
    state: LogState,
    group: Group,
    epoch: u64,
    purpose: Purpose,
    hash: Digest,
    cutoff: Vec<Head>,
}

impl Verified {
    pub fn state(&self) -> &LogState {
        &self.state
    }
    pub fn hash(&self) -> Digest {
        self.hash
    }
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
    pub fn cutoff(&self) -> &[Head] {
        &self.cutoff
    }
    pub(crate) fn is_genesis(&self, scope: &Epoch) -> bool {
        self.purpose == Purpose::Genesis
            && self.group == scope.group()
            && self.epoch == scope.epoch()
            && self.hash == scope.base()
    }
}

pub(super) fn seal_genesis(group: Group, secret: &[u8; 32], id: Group, seed: &[u8; 32]) -> Result<Snapshot> {
    Build {
        group,
        epoch: 1,
        revision: 1,
        purpose: Purpose::Genesis,
        roster: None,
        base: None,
        keys: &BlobKeys::new(secret, group, 1),
        floor: Clock::default(),
    }.seal(&LogState::default(), id, seed)
}

pub fn seal(
    epoch: &Epoch,
    state: &LogState,
    purpose: Purpose,
    snapshot: Group,
    seed: &[u8; 32],
) -> Result<Snapshot> {
    let author = crypto::digest(&crypto::public_key(seed));
    epoch.latest_key(&author)?;
    if purpose == Purpose::Rotation {
        return Err(invalid("A rotation needs the new epoch secret"));
    }
    let genesis = purpose == Purpose::Genesis;
    if genesis
        && (!state.heads().is_empty()
            || state.high_water() != Clock::default()
            || epoch.revision() != 1)
    {
        return Err(invalid("Genesis snapshot must be empty"));
    }
    let build = Build {
        group: epoch.group(),
        epoch: epoch.epoch(),
        revision: epoch.revision(),
        purpose,
        roster: (!genesis).then(|| epoch.roster_tip()),
        base: (!genesis).then(|| epoch.base()),
        keys: &epoch.keys,
        floor: state.high_water(),
    };
    build.seal(state, snapshot, seed)
}

pub fn seal_rotation(
    previous: &Epoch,
    cut: &LogState,
    new_secret: &[u8; 32],
    snapshot_id: Group,
    seed: &[u8; 32],
    floor: Option<Clock>,
) -> Result<Snapshot> {
    let epoch = previous
        .epoch()
        .checked_add(1)
        .ok_or_else(|| invalid("Epoch overflow"))?;
    Build {
        group: previous.group(),
        epoch,
        revision: previous.revision(),
        purpose: Purpose::Rotation,
        roster: Some(previous.roster_tip()),
        base: Some(previous.base()),
        keys: &BlobKeys::new(new_secret, previous.group(), epoch),
        floor: floor.unwrap_or_else(|| cut.high_water()),
    }
    .seal(cut, snapshot_id, seed)
}

struct Build<'a> {
    group: Group,
    epoch: u64,
    revision: u64,
    purpose: Purpose,
    roster: Option<Digest>,
    base: Option<Digest>,
    keys: &'a BlobKeys,
    floor: Clock,
}

impl Build<'_> {
    fn seal(&self, state: &LogState, snapshot: Group, seed: &[u8; 32]) -> Result<Snapshot> {
        let author = crypto::digest(&crypto::public_key(seed));
        let plain = encode(&state.snapshot_value_at(self.base, self.floor));
        if plain.len().div_ceil(CHUNK_PAYLOAD) > MAX_CHUNKS {
            return Err(invalid("Snapshot exceeds its chunk limit"));
        }
        let mut index = Vec::new();
        let mut chunks = Vec::new();
        for (i, chunk) in plain.chunks(CHUNK_PAYLOAD).enumerate() {
            let index_value = i as u64;
            let sealed = self.keys.seal(
                Header {
                    group: self.group,
                    epoch: self.epoch,
                    device: author,
                    coordinate: Coordinate::Chunk {
                        snapshot,
                        index: index_value,
                    },
                    previous: None,
                    revision: self.revision,
                    name: [0; 32],
                    checkpoint: None,
                    guard: None,
                },
                chunk,
                seed,
            )?;
            index.push(array([
                uint(index_value),
                bytes(sealed.header.name),
                bytes(crypto::digest(&sealed.raw)),
            ]));
            chunks.push(sealed.raw);
        }
        let statement = array([
            uint(1),
            bytes(self.group),
            uint(self.epoch),
            bytes(author),
            bytes(snapshot),
            text(match self.purpose {
                Purpose::Genesis => "genesis",
                Purpose::Periodic => "periodic",
                Purpose::Rotation => "rotation",
            }),
            optional(self.roster),
            optional(self.base),
            array(state.heads().iter().map(Head::value)),
            uint(plain.len() as u64),
            array(index),
        ]);
        let signature = crypto::sign(
            seed,
            &array([text("ararat-sync/v1/snapshot"), statement.clone()]),
        );
        Ok(Snapshot {
            manifest: encode(&array([statement, bytes(signature)])),
            chunks,
        })
    }
}

pub(super) fn historical_cut(epoch: &Epoch, raw: &[u8], hash: Digest) -> Result<Vec<Head>> {
    let value = decode(raw, CHUNK_LIMIT)?;
    let [statement, signature] = tuple(&value)?;
    let [v, group, number, author, id, purpose, roster, source, cut, length, index] = tuple(statement)?;
    version(v)?;
    fixed::<16>(id)?;
    let count = natural(length)?.div_ceil(CHUNK_PAYLOAD as u64);
    if crypto::digest(raw) != hash || fixed::<16>(group)? != epoch.group()
        || natural(number)? != epoch.epoch() || string(purpose)? != "periodic"
        || fixed::<32>(source)? != epoch.base() || count > MAX_CHUNKS as u64
        || list(index)?.len() as u64 != count
    {
        return Err(invalid("Invalid historical checkpoint scope"));
    }
    let revision = epoch.roster_revision(&fixed(roster)?)
        .filter(|n| *n >= epoch.epoch_base_revision().0)
        .ok_or_else(|| invalid("Historical checkpoint roster is outside the epoch"))?;
    crypto::verify(
        &epoch.key(revision, &fixed(author)?)?,
        &array([text("ararat-sync/v1/snapshot"), statement.clone()]),
        &fixed(signature)?,
    )?;
    heads(cut)
}

pub fn verify(epoch: &Epoch, snapshot: &Snapshot, relay_millis: u64) -> Result<Verified> {
    let manifest = decode(&snapshot.manifest, CHUNK_LIMIT)?;
    let [statement, signature] = tuple(&manifest)?;
    let [
        v,
        group,
        epoch_value,
        author,
        id,
        purpose,
        roster,
        base,
        cutoff,
        plain_len,
        index,
    ] = tuple(statement)?;
    version(v)?;
    let group = fixed(group)?;
    let epoch_value = natural(epoch_value)?;
    if group != epoch.group() || epoch_value != epoch.epoch() {
        return Err(invalid("Snapshot outside authorized scope"));
    }
    let author = fixed(author)?;
    let id = fixed(id)?;
    let base = maybe_fixed(base)?;
    let cutoff = heads(cutoff)?;
    let plain_len =
        usize::try_from(natural(plain_len)?).map_err(|_| invalid("Snapshot length overflow"))?;
    let index = list(index)?;
    let expected_count = plain_len.div_ceil(CHUNK_PAYLOAD);
    if expected_count > MAX_CHUNKS
        || index.len() != expected_count
        || snapshot.chunks.len() != expected_count
    {
        return Err(invalid("Snapshot chunk count or length mismatch"));
    }
    let manifest_hash = crypto::digest(&snapshot.manifest);
    let roster = maybe_fixed(roster)?;
    let (base_revision, epoch_base) = epoch.epoch_base_revision();
    let (purpose, revision, chunk_revision) = match string(purpose)? {
        "genesis"
            if roster.is_none()
                && base.is_none()
                && cutoff.is_empty()
                && manifest_hash == epoch.base()
                && expected_count == 1 =>
        {
            (Purpose::Genesis, 1, 1)
        }
        "periodic" if base == Some(epoch.base()) => {
            epoch.latest_key(&author).map_err(|_| invalid(RETIRED_CHECKPOINT_AUTHOR))?;
            let revision = roster
                .and_then(|hash| epoch.roster_revision(&hash))
                .filter(|n| *n >= base_revision)
                .ok_or_else(|| invalid("Checkpoint roster is outside the epoch"))?;
            (Purpose::Periodic, revision, revision)
        }
        "rotation"
            if base_revision > 1
                && manifest_hash == epoch.base()
                && cutoff == epoch.cutoff()
                && roster == epoch_base.predecessor
                && epoch_base.author == author
                && base == Some(epoch.roster().revision(base_revision - 1)?.base) =>
        {
            (Purpose::Rotation, base_revision, base_revision - 1)
        }
        _ => return Err(invalid("Snapshot purpose, base or roster mismatch")),
    };
    crypto::verify(
        &epoch.key(revision, &author)?,
        &array([text("ararat-sync/v1/snapshot"), statement.clone()]),
        &fixed(signature)?,
    )?;
    let mut plaintext = Vec::with_capacity(plain_len);
    for (i, (entry, chunk)) in index.iter().zip(&snapshot.chunks).enumerate() {
        let [position, name, hash] = tuple(entry)?;
        if chunk.len() > CHUNK_LIMIT + 512
            || number(position)? != i as u64
            || fixed::<32>(hash)? != crypto::digest(chunk)
        {
            return Err(invalid("Snapshot chunk index or digest mismatch"));
        }
        let opened = epoch.open(chunk, &fixed(name)?)?;
        if opened.header.device != author
            || opened.header.revision != chunk_revision
            || opened.header.coordinate
                != (Coordinate::Chunk {
                    snapshot: id,
                    index: i as u64,
                })
            || opened.payload.len() != (plain_len - plaintext.len()).min(CHUNK_PAYLOAD)
        {
            return Err(invalid("Snapshot chunk scope or plaintext length mismatch"));
        }
        plaintext.extend(opened.payload);
    }
    let value = decode(&plaintext, MAX_CHUNKS * CHUNK_PAYLOAD)?;
    let state = LogState::from_snapshot(
        &value,
        SnapshotCut {
            base,
            heads: &cutoff,
            epoch,
            rotation: purpose == Purpose::Rotation,
            hash: manifest_hash,
            relay_millis,
        },
    )?;
    if purpose == Purpose::Rotation
        && epoch_base
            .recovery
            .as_ref()
            .and_then(|r| r.floor)
            .is_some_and(|floor| floor != state.high_water())
    {
        return Err(invalid(
            "Rotation manifest does not use the signed clock floor",
        ));
    }
    if purpose == Purpose::Genesis
        && (!state.frontiers().is_empty() || state.high_water() != Clock::default())
    {
        return Err(invalid("Non-empty genesis snapshot"));
    }
    Ok(Verified {
        state,
        group,
        epoch: epoch_value,
        purpose,
        hash: manifest_hash,
        cutoff,
    })
}

pub mod state;
