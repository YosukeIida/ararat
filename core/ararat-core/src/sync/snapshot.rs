use super::{
    Result,
    crypto::{self, Epoch},
    invalid,
    merge::State,
    wire::*,
};

const MAX_CHUNKS: usize = 900;
const CHUNK_PAYLOAD: usize = CHUNK_LIMIT - 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Genesis,
    Periodic,
}

pub struct Snapshot {
    pub manifest: Vec<u8>,
    pub chunks: Vec<Vec<u8>>,
}

pub struct Verified {
    state: State,
    group: Group,
    epoch: u64,
    purpose: Purpose,
    hash: Digest,
}

impl Verified {
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn hash(&self) -> Digest {
        self.hash
    }
    pub(crate) fn is_genesis(&self, scope: &Epoch) -> bool {
        self.purpose == Purpose::Genesis
            && self.group == scope.group()
            && self.epoch == scope.epoch()
            && self.hash == scope.base()
    }
}

pub fn seal(
    epoch: &Epoch,
    state: &State,
    purpose: Purpose,
    snapshot: Group,
    seed: &[u8; 32],
) -> Result<Snapshot> {
    let author = crypto::digest(&crypto::public_key(seed));
    let genesis = purpose == Purpose::Genesis;
    if genesis
        && (!state.heads().is_empty()
            || state.high_water() != Clock::default()
            || epoch.revision() != 1)
    {
        return Err(invalid("Genesis snapshot must be empty"));
    }
    let base = (!genesis).then(|| epoch.base());
    let plain = encode(&state.snapshot_value(base));
    if plain.len().div_ceil(CHUNK_PAYLOAD) > MAX_CHUNKS {
        return Err(invalid("Snapshot exceeds its chunk limit"));
    }
    let mut index = Vec::new();
    let mut chunks = Vec::new();
    for (i, chunk) in plain.chunks(CHUNK_PAYLOAD).enumerate() {
        let index_value = i as u64;
        let sealed = epoch.seal(
            Header {
                group: epoch.group(),
                epoch: epoch.epoch(),
                device: author,
                coordinate: Coordinate::Chunk {
                    snapshot,
                    index: index_value,
                },
                previous: None,
                revision: epoch.revision(),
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
        bytes(epoch.group()),
        uint(epoch.epoch()),
        bytes(author),
        bytes(snapshot),
        text(if genesis { "genesis" } else { "periodic" }),
        optional((!genesis).then(|| epoch.roster_tip())),
        optional(base),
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
    let (purpose, revision) = match string(purpose)? {
        "genesis"
            if roster.is_null()
                && base.is_none()
                && cutoff.is_empty()
                && manifest_hash == epoch.base()
                && expected_count == 1 =>
        {
            (Purpose::Genesis, 1)
        }
        "periodic"
            if maybe_fixed(roster)? == Some(epoch.roster_tip()) && base == Some(epoch.base()) =>
        {
            (Purpose::Periodic, epoch.revision())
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
            || opened.header.revision != revision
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
    let state = State::from_snapshot(&value, base, &cutoff, epoch, relay_millis)?;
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
    })
}
