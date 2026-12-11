use std::{collections::BTreeMap, convert::Infallible};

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

use super::{Result, invalid, wire::*};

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

fn random<const N: usize>() -> Result<[u8; N]> {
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

pub struct Epoch {
    group: Group,
    generation: Group,
    epoch: u64,
    base: Digest,
    revisions: Vec<BTreeMap<Device, Member>>,
    handoffs: BTreeMap<Device, (HandoffScope, Digest)>,
    content: Zeroizing<[u8; 32]>,
    names: Zeroizing<[u8; 32]>,
    roster_tip: Digest,
    genesis_hash: Digest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Member {
    sign: Device,
    seal: Device,
}

fn members(value: &Value) -> Result<BTreeMap<Device, Member>> {
    let entries = list(value)?;
    if entries.is_empty() || entries.len() > MAX_MEMBERS {
        return Err(invalid("Invalid roster member count"));
    }
    let mut result = BTreeMap::new();
    for entry in entries {
        let [id, sign, seal] = tuple(entry)?;
        let (id, sign, seal) = (fixed(id)?, fixed(sign)?, fixed(seal)?);
        if id != digest(&sign)
            || result
                .last_key_value()
                .is_some_and(|(previous, _)| previous >= &id)
        {
            return Err(invalid("Invalid roster member order or identity"));
        }
        VerifyingKey::from_bytes(&sign)
            .ok()
            .filter(|key| !key.is_weak())
            .ok_or_else(|| invalid("Invalid member signing key"))?;
        result.insert(id, Member { sign, seal });
    }
    Ok(result)
}

impl Epoch {
    pub fn verify_roster(
        entries: &[Vec<u8>],
        group: Group,
        generation: Group,
        genesis: Device,
        secret: &[u8; 32],
    ) -> Result<Self> {
        if entries.is_empty() || entries.len() > 512 {
            return Err(invalid("Invalid roster revision count"));
        }
        let content = derive(
            secret,
            b"ararat-sync/v1/epoch",
            array([text("content"), bytes(group), uint(1)]),
        );
        let names = derive(
            secret,
            b"ararat-sync/v1/epoch",
            array([text("name"), bytes(group), uint(1)]),
        );
        let relay = derive(
            secret,
            b"ararat-sync/v1/epoch",
            array([text("relay"), bytes(group), uint(1)]),
        );
        let mut base = None;
        let mut previous = None;
        let mut stable_fields = None;
        let mut revisions: Vec<BTreeMap<Device, Member>> = Vec::new();
        let mut handoffs = BTreeMap::new();
        for (i, encoded) in entries.iter().enumerate() {
            let entry = decode(encoded, CHUNK_LIMIT)?;
            let [statement, signer, signature] = tuple(&entry)?;
            let [
                v,
                g,
                generation_value,
                epoch,
                rev,
                prior,
                action,
                rows,
                locator,
                epoch_read,
                recovery_read,
                recovery_admit,
                capsule,
                boxes,
                epoch_base,
                admission,
                recovery,
            ] = tuple(statement)?;
            version(v)?;
            let revision = i as u64 + 1;
            if fixed::<16>(g)? != group
                || fixed::<16>(generation_value)? != generation
                || number(epoch)? != 1
                || number(rev)? != revision
                || maybe_fixed(prior)? != previous
                || !recovery.is_null()
                || fixed::<32>(epoch_read)? != public_key(&relay)
            {
                return Err(invalid("Roster scope or predecessor mismatch"));
            }
            let fields = [
                fixed::<32>(locator)?,
                fixed(recovery_read)?,
                fixed(recovery_admit)?,
                fixed(capsule)?,
            ];
            let [manifest, cutoff] = tuple(epoch_base)?;
            let manifest = fixed(manifest)?;
            if !heads(cutoff)?.is_empty()
                || base.is_some_and(|prior| prior != manifest)
                || stable_fields.is_some_and(|prior| prior != fields)
            {
                return Err(invalid("Unexpected epoch-base or recovery change"));
            }
            base = Some(manifest);
            stable_fields = Some(fields);
            let [role, signer_id] = tuple(signer)?;
            let signer_id = fixed(signer_id)?;
            let next = members(rows)?;
            let signer_key = if let Some(current) = revisions.last() {
                if string(action)? != "add"
                    || next.len() != current.len() + 1
                    || current
                        .iter()
                        .any(|(id, member)| next.get(id) != Some(member))
                {
                    return Err(invalid("Invalid add-only roster delta"));
                }
                let [candidate, rendezvous, proof] = tuple(admission)?;
                let candidate_id = fixed(candidate)?;
                let candidate_key = next
                    .get(&candidate_id)
                    .filter(|_| !current.contains_key(&candidate_id))
                    .ok_or_else(|| invalid("Unknown admission candidate"))?;
                let rendezvous = maybe_fixed::<16>(rendezvous)?;
                let [box_entry] = tuple(boxes)?;
                let [address, box_hash] = tuple(box_entry)?;
                if fixed::<32>(address)? != candidate_id {
                    return Err(invalid("Handoff address mismatch"));
                }
                let prior_roster =
                    previous.ok_or_else(|| invalid("Missing admission predecessor"))?;
                handoffs.insert(
                    candidate_id,
                    (
                        HandoffScope {
                            group,
                            epoch: 1,
                            revision,
                            device: candidate_id,
                            prior_roster,
                            recipient: candidate_key.seal,
                        },
                        fixed::<32>(box_hash)?,
                    ),
                );
                verify(
                    &candidate_key.sign,
                    &array([
                        text("ararat-sync/v1/admit"),
                        bytes(group),
                        optional(previous),
                        uint(revision),
                        optional(rendezvous),
                        bytes(candidate_id),
                        bytes(candidate_key.sign),
                        bytes(candidate_key.seal),
                    ]),
                    &fixed(proof)?,
                )?;
                match string(role)? {
                    "device" if rendezvous.is_some() => current
                        .get(&signer_id)
                        .map(|member| member.sign)
                        .ok_or_else(|| invalid("Roster signer is not active"))?,
                    "recovery" if rendezvous.is_none() && signer_id == fields[2] => signer_id,
                    _ => return Err(invalid("Invalid admission signer")),
                }
            } else {
                if string(action)? != "create"
                    || string(role)? != "device"
                    || signer_id != digest(&genesis)
                    || next.len() != 1
                    || next.get(&signer_id).is_none_or(|m| m.sign != genesis)
                    || !admission.is_null()
                    || !list(boxes)?.is_empty()
                {
                    return Err(invalid("Invalid signed genesis"));
                }
                genesis
            };
            verify(
                &signer_key,
                &array([
                    text("ararat-sync/v1/roster"),
                    statement.clone(),
                    signer.clone(),
                ]),
                &fixed(signature)?,
            )?;
            previous = Some(digest(encoded));
            revisions.push(next);
        }
        Ok(Self {
            group,
            generation,
            epoch: 1,
            base: base.ok_or_else(|| invalid("Missing signed genesis"))?,
            revisions,
            handoffs,
            content,
            names,
            roster_tip: previous.unwrap(),
            genesis_hash: digest(&entries[0]),
        })
    }

    pub fn group(&self) -> Group {
        self.group
    }
    pub fn generation(&self) -> Group {
        self.generation
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn base(&self) -> Digest {
        self.base
    }
    pub fn roster_tip(&self) -> Digest {
        self.roster_tip
    }
    pub fn genesis_hash(&self) -> Digest {
        self.genesis_hash
    }
    pub fn revision(&self) -> u64 {
        self.revisions.len() as u64
    }

    pub fn open_roster_handoff(
        &self,
        device: &Device,
        secret: &[u8; 32],
        raw: &[u8],
    ) -> Result<Zeroizing<[[u8; 32]; 3]>> {
        let (scope, expected_digest) = self
            .handoffs
            .get(device)
            .ok_or_else(|| invalid("No signed handoff for this recipient"))?;
        let opened = open_handoff(*scope, secret, raw, expected_digest)?;
        let genesis = self.revisions[0]
            .values()
            .next()
            .expect("verified genesis has one author");
        if opened[2] != genesis.sign {
            return Err(invalid("Handoff does not name the pinned genesis key"));
        }
        Ok(opened)
    }
    pub(super) fn key(&self, revision: u64, device: &Device) -> Result<Device> {
        let index = revision
            .checked_sub(1)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| invalid("Invalid roster revision"))?;
        self.revisions
            .get(index)
            .and_then(|roster| roster.get(device))
            .map(|m| m.sign)
            .filter(|_| {
                self.revisions
                    .last()
                    .is_some_and(|roster| roster.contains_key(device))
            })
            .ok_or_else(|| invalid("Blob author not authorized by the roster"))
    }

    fn name(&self, header: &Header) -> Digest {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(&*self.names).expect("32-byte HMAC key");
        mac.update(&encode(&header.name_input()));
        mac.finalize().into_bytes().into()
    }

    pub fn seal(&self, mut header: Header, payload: &[u8], seed: &[u8; 32]) -> Result<Sealed> {
        let key = self.key(header.revision, &header.device)?;
        if key != public_key(seed) {
            return Err(invalid("Blob signing key mismatch"));
        }
        self.check_header(&header)?;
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

    fn check_header(&self, header: &Header) -> Result<()> {
        if header.group != self.group || header.epoch != self.epoch {
            return Err(invalid("Blob outside authorized group or epoch"));
        }
        Header::parse(&header.value())?;
        Ok(())
    }

    pub fn open(&self, raw: &[u8], expected_name: &Digest) -> Result<Opened> {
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
            &self.key(header.revision, &header.device)?,
            &signature_input(header_value, nonce, sealed_hash),
            &signature,
        )?;
        if &header.name != expected_name || header.name != self.name(&header) {
            return Err(invalid("Blob name mismatch"));
        }
        if header_version != 1 {
            return Err(invalid("Unsupported sync envelope version"));
        }
        let padded = decrypt(&self.content, &nonce, sealed, &encode(header_value))?;
        let payload = unpad(&padded)?.to_vec();
        Ok(Opened {
            header,
            payload,
            chain: chain_digest(header_value, nonce, sealed_hash, signature),
        })
    }
}

#[derive(Debug)]
pub struct Sealed {
    pub header: Header,
    pub chain: Digest,
    pub raw: Vec<u8>,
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

fn pad(payload: &[u8], limit: usize) -> Result<Zeroizing<Vec<u8>>> {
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

fn unpad(padded: &[u8]) -> Result<&[u8]> {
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

fn encrypt(key: &[u8; 32], nonce: &[u8; 24], msg: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    XChaCha20Poly1305::new(key.into())
        .encrypt(XNonce::from_slice(nonce), Payload { msg, aad })
        .map_err(|_| invalid("Sync encryption failed"))
}

fn decrypt(key: &[u8; 32], nonce: &[u8; 24], msg: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    XChaCha20Poly1305::new(key.into())
        .decrypt(XNonce::from_slice(nonce), Payload { msg, aad })
        .map(Zeroizing::new)
        .map_err(|_| invalid("Sync authentication failed"))
}

#[derive(Clone, Copy)]
pub struct HandoffScope {
    pub group: Group,
    pub epoch: u64,
    pub revision: u64,
    pub device: Device,
    pub prior_roster: Digest,
    pub recipient: Device,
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
