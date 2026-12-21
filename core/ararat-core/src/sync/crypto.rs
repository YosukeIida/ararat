use std::{convert::Infallible, sync::Arc};

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use hpke::{
    Deserializable, Kem, OpModeR, OpModeS, Serializable, aead::ChaCha20Poly1305, kdf::HkdfSha256,
    kem::X25519HkdfSha256,
};
use sha2::{Digest as _, Sha256};
use zeroize::Zeroizing;

use super::{
    Result, invalid,
    roster::{Revision, Roster},
    wire::*,
};

pub fn digest(input: &[u8]) -> Digest {
    Sha256::digest(input).into()
}

pub fn sign(seed: &[u8; 32], value: &Value) -> [u8; 64] {
    SigningKey::from_bytes(seed).sign(&encode(value)).to_bytes()
}

pub fn public_key(seed: &[u8; 32]) -> Device {
    SigningKey::from_bytes(seed).verifying_key().to_bytes()
}

pub fn verify(public: &Device, value: &Value, signature: &[u8; 64]) -> Result<()> {
    VerifyingKey::from_bytes(public)
        .and_then(|key| key.verify_strict(&encode(value), &Signature::from_bytes(signature)))
        .map_err(|_| invalid("Invalid sync signature"))
}

pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut value = [0; N];
    getrandom::fill(&mut value).map_err(|_| invalid("OS randomness unavailable"))?;
    Ok(value)
}

pub fn derive(secret: &[u8; 32], salt: &[u8], info: Value) -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0; 32]);
    Hkdf::<Sha256>::new(Some(salt), secret)
        .expand(&encode(&info), &mut *key)
        .expect("32-byte HKDF");
    key
}

pub fn epoch_key(
    secret: &[u8; 32],
    group: Group,
    epoch: u64,
    purpose: &str,
) -> Zeroizing<[u8; 32]> {
    derive(
        secret,
        b"ararat-sync/v1/epoch",
        array([text(purpose), bytes(group), uint(epoch)]),
    )
}

pub struct Epoch {
    roster: Arc<Roster>,
    revision: u64,
    pub(super) keys: BlobKeys,
}

pub(super) struct BlobKeys {
    content: Zeroizing<[u8; 32]>,
    names: Zeroizing<[u8; 32]>,
}

impl BlobKeys {
    pub(super) fn new(secret: &[u8; 32], group: Group, epoch: u64) -> Self {
        Self {
            content: epoch_key(secret, group, epoch, "content"),
            names: epoch_key(secret, group, epoch, "name"),
        }
    }
}

impl Epoch {
    pub fn verify_roster(
        entries: &[Vec<u8>],
        group: Group,
        generation: Group,
        genesis: Device,
        secret: &[u8; 32],
    ) -> Result<Self> {
        let roster = Arc::new(Roster::verify(entries, group, generation, genesis)?);
        let epoch = roster.tip().epoch;
        Self::from_roster(roster, epoch, secret)
    }

    pub fn from_roster(roster: Arc<Roster>, epoch: u64, secret: &[u8; 32]) -> Result<Self> {
        let index = roster
            .revisions
            .iter()
            .rposition(|r| r.epoch == epoch)
            .ok_or_else(|| invalid("Epoch is missing from the verified roster"))?;
        let relay = epoch_key(secret, roster.group, epoch, "relay");
        if public_key(&relay) != roster.read_key(&roster.revisions[index]) {
            return Err(invalid(
                "Epoch secret does not match the verified relay key",
            ));
        }
        Ok(Self {
            keys: BlobKeys::new(secret, roster.group, epoch),
            roster,
            revision: index as u64 + 1,
        })
    }

    pub fn group(&self) -> Group {
        self.roster.group
    }
    pub fn generation(&self) -> Group {
        self.roster.generation
    }
    pub fn epoch(&self) -> u64 {
        self.current().epoch
    }
    pub fn base(&self) -> Digest {
        self.current().base
    }
    pub fn roster_tip(&self) -> Digest {
        self.current().hash
    }
    pub fn genesis_hash(&self) -> Digest {
        self.roster.revisions[0].hash
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn cutoff(&self) -> &[Head] {
        &self.current().cutoff
    }
    pub fn roster(&self) -> &Roster {
        &self.roster
    }

    pub fn expects_acknowledgment(&self, device: &Device) -> bool {
        self.epoch() > 1 && self.epoch_base_revision().1.members.contains_key(device)
    }

    fn current(&self) -> &Revision {
        &self.roster.revisions[self.revision as usize - 1]
    }

    pub(super) fn epoch_base_revision(&self) -> (u64, &Revision) {
        self.roster
            .revisions
            .iter()
            .enumerate()
            .find(|(_, r)| r.epoch == self.epoch())
            .map(|(index, r)| (index as u64 + 1, r))
            .expect("verified epoch contains its base")
    }

    pub(super) fn roster_revision(&self, hash: &Digest) -> Option<u64> {
        self.roster
            .revisions
            .iter()
            .take(self.revision as usize)
            .position(|r| &r.hash == hash)
            .map(|index| index as u64 + 1)
    }

    pub fn open_roster_handoff(
        &self,
        device: &Device,
        secret: &[u8; 32],
        raw: &[u8],
    ) -> Result<Zeroizing<[[u8; 32]; 3]>> {
        self.roster.open_handoff(self.epoch(), device, secret, raw)
    }

    pub(super) fn key(&self, revision: u64, device: &Device) -> Result<Device> {
        if revision > self.revision {
            return Err(invalid("Blob names a future roster revision"));
        }
        self.roster
            .revision(revision)?
            .members
            .get(device)
            .map(|member| member.sign)
            .ok_or_else(|| invalid("Blob author not authorized by the roster"))
    }

    pub(super) fn latest_key(&self, device: &Device) -> Result<Device> {
        self.key(self.revision, device)
    }

    pub(super) fn can_mark_initial_ready(&self, device: Device) -> bool {
        digest(&self.roster.genesis_key) == device
            || self.roster.revisions.iter().take(self.revision as usize)
                .find(|revision| revision.recovery.is_some() && !revision.members.contains_key(&digest(&self.roster.genesis_key)))
                .is_some_and(|revision| revision.author == device)
    }

    pub(super) fn header_key(&self, header: &Header) -> Result<Device> {
        let revision = self.roster.revision(header.revision)?;
        if revision.epoch == header.epoch {
            return self.key(header.revision, &header.device);
        }
        let (base_revision, base) = self.epoch_base_revision();
        if matches!(header.coordinate, Coordinate::Chunk { .. })
            && header.revision + 1 == base_revision
            && header.device == base.author
        {
            return self.key(base_revision, &header.device);
        }
        Err(invalid(
            "Blob authorizing revision belongs to another epoch",
        ))
    }

    pub(super) fn check_sealed_head(&self, header: &Header, chain: Digest) -> Result<()> {
        if let Coordinate::Log(seq) = header.coordinate {
            self.roster.verify_replacement_head(Head {
                dot: Dot {
                    epoch: header.epoch,
                    device: header.device,
                    seq,
                },
                digest: chain,
            })?;
        }
        Ok(())
    }

    pub fn seal(&self, header: Header, payload: &[u8], seed: &[u8; 32]) -> Result<Sealed> {
        let key = self.header_key(&header)?;
        self.latest_key(&header.device)?;
        if key != public_key(seed) {
            return Err(invalid("Blob signing key mismatch"));
        }
        self.check_header(&header)?;
        self.keys.seal(header, payload, seed)
    }

    fn check_header(&self, header: &Header) -> Result<()> {
        if header.group != self.group() || header.epoch != self.epoch() {
            return Err(invalid("Blob outside authorized group or epoch"));
        }
        Header::parse(&header.value())?;
        Ok(())
    }

    pub fn open(&self, raw: &[u8], expected_name: &Digest) -> Result<Opened> {
        self.open_named(raw, Some(expected_name))
    }

    pub(super) fn open_named(&self, raw: &[u8], expected_name: Option<&Digest>) -> Result<Opened> {
        let blob = decode(raw, LOG_LIMIT + 512)?;
        let [header_value, nonce, sealed, signature] = tuple(&blob)?;
        let header_version = number(&tuple::<11>(header_value)?[0])?;
        let header = if header_version == 1 {
            Header::parse(header_value)?
        } else {
            let mut compatible = list(header_value)?.to_vec();
            compatible[0] = uint(1);
            Header::parse(&array(compatible))?
        };
        self.check_header(&header)?;
        let (nonce, sealed, signature) = (fixed(nonce)?, binary(sealed)?, fixed(signature)?);
        let limit = header.coordinate.limit();
        if sealed.len() < 1040 || sealed.len() > limit + 16 || (sealed.len() - 16) % 1024 != 0 {
            return Err(invalid("Invalid sealed bucket length"));
        }
        let sealed_hash = digest(sealed);
        verify(
            &self.header_key(&header)?,
            &signature_input(header_value, nonce, sealed_hash),
            &signature,
        )?;
        if expected_name.is_some_and(|name| *name != header.name) || header.name != self.keys.name(&header) {
            return Err(invalid("Blob name mismatch"));
        }
        if header_version != 1 {
            return Err(invalid("Unsupported sync envelope version"));
        }
        let chain = chain_digest(header_value, nonce, sealed_hash, signature);
        self.check_sealed_head(&header, chain)?;
        let padded = decrypt(&self.keys.content, &nonce, sealed, &encode(header_value))?;
        let payload = unpad(&padded)?.to_vec();
        Ok(Opened {
            header,
            payload,
            chain,
        })
    }

    pub(super) fn detached(&self, raw: &[u8]) -> Result<(Header, Head)> {
        let value = decode(raw, 512)?;
        let [header, nonce, ciphertext, signature] = tuple(&value)?;
        let nonce = fixed(nonce)?;
        let ciphertext = fixed(ciphertext)?;
        let signature = fixed(signature)?;
        let scope = Header::parse(header)?;
        self.check_header(&scope)?;
        let Coordinate::Log(seq) = scope.coordinate else {
            return Err(invalid("Detached link is not a log"));
        };
        if self.keys.name(&scope) != scope.name {
            return Err(invalid("Detached link has an invalid name"));
        }
        verify(
            &self.header_key(&scope)?,
            &signature_input(header, nonce, ciphertext),
            &signature,
        )?;
        let digest = chain_digest(header, nonce, ciphertext, signature);
        self.check_sealed_head(&scope, digest)?;
        let head = Head {
            dot: Dot {
                epoch: scope.epoch,
                device: scope.device,
                seq,
            },
            digest,
        };
        Ok((scope, head))
    }
}

impl BlobKeys {
    fn name(&self, header: &Header) -> Digest {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(&*self.names).expect("32-byte HMAC key");
        mac.update(&encode(&header.name_input()));
        mac.finalize().into_bytes().into()
    }

    pub(super) fn seal(
        &self,
        mut header: Header,
        payload: &[u8],
        seed: &[u8; 32],
    ) -> Result<Sealed> {
        let padded = pad(payload, header.coordinate.limit())?;
        let nonce = random::<24>()?;
        header.name = self.name(&header);
        let header_value = header.value();
        let sealed = encrypt(&self.content, &nonce, &padded, &encode(&header_value))?;
        let sealed_hash = digest(&sealed);
        let signature = sign(seed, &signature_input(&header_value, nonce, sealed_hash));
        let chain = chain_digest(&header_value, nonce, sealed_hash, signature);
        let raw = encode(&array([
            header_value,
            bytes(nonce),
            bytes(sealed),
            bytes(signature),
        ]));
        Ok(Sealed { header, chain, raw })
    }
}

#[derive(Debug)]
pub struct Sealed {
    pub header: Header,
    pub chain: Digest,
    pub raw: Vec<u8>,
}

impl Sealed {
    pub(super) fn stored(raw: Vec<u8>) -> Result<Self> {
        let value = decode(&raw, LOG_LIMIT + 512)?;
        let [header, nonce, sealed, signature] = tuple(&value)?;
        Ok(Self {
            header: Header::parse(header)?,
            chain: chain_digest(
                header,
                fixed(nonce)?,
                digest(binary(sealed)?),
                fixed(signature)?,
            ),
            raw,
        })
    }
}

#[derive(Debug)]
pub struct Opened {
    pub(crate) header: Header,
    pub(crate) chain: Digest,
    pub(crate) payload: Vec<u8>,
}

fn signature_input(header: &Value, nonce: [u8; 24], sealed_hash: Digest) -> Value {
    array([
        text("ararat-sync/v1/blob"),
        header.clone(),
        bytes(nonce),
        bytes(sealed_hash),
    ])
}

fn chain_digest(header: &Value, nonce: [u8; 24], sealed_hash: Digest, sig: [u8; 64]) -> Digest {
    digest(&encode(&array([
        header.clone(),
        bytes(nonce),
        bytes(sealed_hash),
        bytes(sig),
    ])))
}

pub(super) fn pad(payload: &[u8], limit: usize) -> Result<Zeroizing<Vec<u8>>> {
    if payload.len() > limit - 4 {
        return Err(invalid("Sync payload exceeds its padded size limit"));
    }
    let mut padded = Zeroizing::new(Vec::with_capacity(
        (payload.len() + 4).next_multiple_of(1024),
    ));
    padded.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    padded.extend_from_slice(payload);
    padded.resize((payload.len() + 4).next_multiple_of(1024), 0);
    Ok(padded)
}

pub(super) fn unpad(padded: &[u8]) -> Result<&[u8]> {
    let (prefix, rest) = padded
        .split_first_chunk::<4>()
        .ok_or_else(|| invalid("Missing payload length"))?;
    let n = u32::from_be_bytes(*prefix) as usize;
    if n > rest.len()
        || (n + 4).next_multiple_of(1024) != padded.len()
        || rest[n..].iter().any(|&b| b != 0)
    {
        return Err(invalid("Invalid sync padding"));
    }
    Ok(&rest[..n])
}

pub(super) fn encrypt(key: &[u8; 32], nonce: &[u8; 24], msg: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(nonce), Payload { msg, aad })
        .map_err(|_| invalid("Sync encryption failed"))
}

pub(super) fn decrypt(key: &[u8; 32], nonce: &[u8; 24], msg: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg, aad })
        .map(Zeroizing::new)
        .map_err(|_| invalid("Sync authentication failed"))
}

#[derive(Debug, Clone, Copy)]
pub struct HandoffScope {
    pub group: Group,
    pub epoch: u64,
    pub revision: u64,
    pub device: Device,
    pub prior_roster: Digest,
    pub recipient: Device,
}

pub(super) fn sealing_public(secret: &[u8; 32]) -> Result<Device> {
    let private = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(secret)
        .map_err(|_| invalid("Invalid device sealing key"))?;
    Ok(X25519HkdfSha256::sk_to_pk(&private).to_bytes().into())
}

fn handoff_scope(scope: HandoffScope) -> (Vec<u8>, Vec<u8>) {
    (
        encode(&array([
            text("ararat-sync/v1/handoff"),
            bytes(scope.group),
            uint(scope.epoch),
            uint(scope.revision),
            bytes(scope.device),
        ])),
        encode(&array([bytes(scope.prior_roster), bytes(scope.recipient)])),
    )
}

struct Ephemeral(Option<Zeroizing<[u8; 32]>>);

impl hpke::rand_core::TryRng for Ephemeral {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> std::result::Result<u32, Self::Error> {
        panic!("HPKE KEM requests a 32-byte seed")
    }
    fn try_next_u64(&mut self) -> std::result::Result<u64, Self::Error> {
        panic!("HPKE KEM requests a 32-byte seed")
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> std::result::Result<(), Self::Error> {
        dest.copy_from_slice(&*self.0.take().expect("HPKE KEM requests one ephemeral seed"));
        Ok(())
    }
}
impl hpke::rand_core::TryCryptoRng for Ephemeral {}

pub fn seal_handoff(scope: HandoffScope, secrets: &[[u8; 32]; 3]) -> Result<Vec<u8>> {
    let recipient = <X25519HkdfSha256 as Kem>::PublicKey::from_bytes(&scope.recipient)
        .map_err(|_| invalid("Invalid handoff recipient"))?;
    let (info, aad) = handoff_scope(scope);
    let mut rng = Ephemeral(Some(Zeroizing::new(random()?)));
    let mut plaintext = Zeroizing::new(Vec::with_capacity(103));
    plaintext.push(0x83);
    for secret in secrets {
        plaintext.extend_from_slice(&[0x58, 0x20]);
        plaintext.extend_from_slice(secret);
    }
    let (key, sealed) =
        hpke::single_shot_seal_with_rng::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &OpModeS::Base,
            &recipient,
            &info,
            &plaintext,
            &aad,
            &mut rng,
        )
        .map_err(|_| invalid("HPKE handoff seal failed"))?;
    Ok(encode(&array([bytes(key.to_bytes()), bytes(sealed)])))
}

pub fn open_handoff(
    scope: HandoffScope,
    secret: &[u8; 32],
    raw: &[u8],
    expected_digest: &Digest,
) -> Result<Zeroizing<[[u8; 32]; 3]>> {
    if raw.len() > 256 || &digest(raw) != expected_digest {
        return Err(invalid("Handoff does not match its signed digest"));
    }
    let secret = <X25519HkdfSha256 as Kem>::PrivateKey::from_bytes(secret)
        .map_err(|_| invalid("Invalid handoff key"))?;
    if X25519HkdfSha256::sk_to_pk(&secret).to_bytes().as_slice() != scope.recipient {
        return Err(invalid("Handoff recipient mismatch"));
    }
    let (info, aad) = handoff_scope(scope);
    let value = decode(raw, 256)?;
    let [key, sealed] = tuple(&value)?;
    let key = <X25519HkdfSha256 as Kem>::EncappedKey::from_bytes(binary(key)?)
        .map_err(|_| invalid("Invalid encapsulation"))?;
    let plaintext = Zeroizing::new(
        hpke::single_shot_open::<ChaCha20Poly1305, HkdfSha256, X25519HkdfSha256>(
            &OpModeR::Base,
            &secret,
            &key,
            &info,
            binary(sealed)?,
            &aad,
        )
        .map_err(|_| invalid("HPKE handoff authentication failed"))?,
    );
    let canonical_prefix = |offset| plaintext.get(offset..offset + 2) == Some(&[0x58, 0x20]);
    if plaintext.len() != 103
        || plaintext[0] != 0x83
        || ![1, 35, 69].into_iter().all(canonical_prefix)
    {
        return Err(invalid("Invalid HPKE handoff plaintext"));
    }
    let mut result = Zeroizing::new([[0; 32]; 3]);
    for (i, secret) in result.iter_mut().enumerate() {
        secret.copy_from_slice(&plaintext[3 + i * 34..35 + i * 34]);
    }
    Ok(result)
}

#[cfg(test)]
#[path = "../../tests/fixtures/sync-v2/vectors.rs"]
mod vectors;

pub mod item;
