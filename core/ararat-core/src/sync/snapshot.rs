use super::{
    Result, invalid,
    crypto::{self, BlobKeys},
    wire::*,
};

pub mod state;

pub(super) const CHUNK_PAYLOAD: usize = CHUNK_LIMIT - 4;

pub struct Snapshot {
    pub manifest: Vec<u8>,
    pub chunks: Vec<Vec<u8>>,
}

pub(super) fn seal_genesis(group: Group, secret: &[u8; 32], id: Group, seed: &[u8; 32]) -> Result<Snapshot> {
    let author = crypto::digest(&crypto::public_key(seed));
    let plain = encode(&array([Value::Null, array([]), Clock::default().value(), array([])]));
    let sealed = BlobKeys::new(secret, group, 1).seal(
        Header {
            group,
            epoch: 1,
            device: author,
            coordinate: Coordinate::Chunk { snapshot: id, index: 0 },
            previous: None,
            revision: 1,
            name: [0; 32],
            checkpoint: None,
            guard: None,
        },
        &plain,
        seed,
    )?;
    let statement = array([
        uint(1), bytes(group), uint(1), bytes(author), bytes(id), text("genesis"),
        Value::Null, Value::Null, array([]), uint(plain.len() as u64),
        array([array([uint(0), bytes(sealed.header.name), bytes(crypto::digest(&sealed.raw))])]),
    ]);
    let signature = crypto::sign(seed, &array([text("ararat-sync/v1/snapshot"), statement.clone()]));
    Ok(Snapshot {
        manifest: encode(&array([statement, bytes(signature)])),
        chunks: vec![sealed.raw],
    })
}
