use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialFinalization, CredentialRequest,
    CredentialResponse, Identifiers, Ristretto255, ServerLogin, ServerLoginStartParameters,
    ServerRegistration, ServerSetup, key_exchange::tripledh::TripleDh,
};
use rand::{SeedableRng, rngs::StdRng};
use sha2::Sha256;
use zeroize::Zeroizing;

use super::{
    Result,
    crypto::{self, digest},
    invalid,
    membership::{Admission, AdmissionTarget, Candidate, DeviceKeys, EpochSecrets, Proposal},
    wire::*,
};
use crate::storage::Store;

const PAIR_LIFETIME: u64 = 300;
const PAIR_LIMIT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PairingPin {
    pub revision: u64,
    pub manifest: Digest,
    pub floor: u64,
    pub deletions: Digest,
}

impl PairingPin {
    pub(super) fn value(self, target: AdmissionTarget) -> Value {
        array([target.value(), uint(self.revision), bytes(self.manifest), array([uint(self.floor), bytes(self.deletions)])])
    }

    pub(super) fn parse(value: &Value) -> Result<(AdmissionTarget, Self)> {
        let [target, revision, manifest, evidence] = tuple(value)?;
        let [floor, deletions] = tuple(evidence)?;
        Ok((AdmissionTarget::parse(target)?, Self {
            revision: natural(revision)?,
            manifest: fixed(manifest)?,
            floor: natural(floor)?,
            deletions: fixed(deletions)?,
        }))
    }
}

struct Suite;

impl CipherSuite for Suite {
    type OprfCs = Ristretto255;
    type KeGroup = Ristretto255;
    type KeyExchange = TripleDh;
    type Ksf = Argon2<'static>;
}

fn ksf() -> Argon2<'static> {
    Argon2::new(
        Algorithm::Argon2id,
        Version::V0x13,
        Params::new(65_536, 3, 4, None).unwrap(),
    )
}

fn rng() -> Result<StdRng> {
    let seed = Zeroizing::new(crypto::random()?);
    Ok(StdRng::from_seed(*seed))
}

fn failure<T>(_: T) -> crate::storage::StoreError {
    invalid("Pairing authentication failed")
}

#[derive(Clone, Copy)]
struct Invitation {
    id: Group,
    expires: u64,
}

impl Invitation {
    fn check(self, now: u64) -> Result<()> {
        if now >= self.expires {
            return Err(invalid("Pairing invitation expired"));
        }
        Ok(())
    }
}

struct Binding {
    joiner: Vec<u8>,
    sponsor: Vec<u8>,
    context: Vec<u8>,
}

impl Binding {
    fn new(id: Group) -> Self {
        Self {
            joiner: encode(&array([uint(1), bytes(id), text("joiner")])),
            sponsor: encode(&array([uint(1), bytes(id), text("sponsor")])),
            context: encode(&array([text("ararat-sync/v1/pair-3"), bytes(id)])),
        }
    }

    fn ids(&self) -> Identifiers<'_> {
        Identifiers {
            client: Some(&self.joiner),
            server: Some(&self.sponsor),
        }
    }

    fn server(&self) -> ServerLoginStartParameters<'_, '_> {
        ServerLoginStartParameters {
            context: Some(&self.context),
            identifiers: self.ids(),
        }
    }
}

pub struct Sponsor {
    invitation: Invitation,
    setup: ServerSetup<Suite>,
    registration: Option<ServerRegistration<Suite>>,
    login: Option<(ServerLogin<Suite>, Device)>,
}

impl Sponsor {
    pub fn create(now: u64) -> Result<(Self, Zeroizing<String>)> {
        let expires = now
            .checked_add(PAIR_LIFETIME)
            .ok_or_else(|| invalid("Invitation expiry overflow"))?;
        let id = crypto::random()?;
        let code = loop {
            let value = u32::from_ne_bytes(crypto::random()?);
            if value < 4_200_000_000 {
                break Zeroizing::new(format!("{:08}", value % 100_000_000));
            }
        };
        let mut rng = rng()?;
        let setup = ServerSetup::<Suite>::new(&mut rng);
        let registration =
            ClientRegistration::<Suite>::start(&mut rng, code.as_bytes()).map_err(failure)?;
        let reply =
            ServerRegistration::start(&setup, registration.message, &id).map_err(failure)?;
        let binding = Binding::new(id);
        let finish = registration
            .state
            .finish(
                &mut rng,
                code.as_bytes(),
                reply.message,
                ClientRegistrationFinishParameters::new(binding.ids(), Some(&ksf())),
            )
            .map_err(failure)?;
        Ok((
            Self {
                invitation: Invitation { id, expires },
                setup,
                registration: Some(ServerRegistration::finish(finish.message)),
                login: None,
            },
            code,
        ))
    }

    pub fn id(&self) -> Group {
        self.invitation.id
    }

    pub fn start(&mut self, ke1: &[u8], reserved_signer: Device, now: u64) -> Result<Vec<u8>> {
        self.invitation.check(now)?;
        let Some(password) = self.registration.take() else {
            self.login = None;
            return Err(invalid(
                "Invitation has already consumed its one pairing attempt",
            ));
        };
        let binding = Binding::new(self.invitation.id);
        let result = ServerLogin::start(
            &mut rng()?,
            &self.setup,
            Some(password),
            CredentialRequest::deserialize(ke1).map_err(failure)?,
            &self.invitation.id,
            binding.server(),
        )
        .map_err(failure)?;
        self.login = Some((result.state, reserved_signer));
        Ok(result.message.serialize().to_vec())
    }

    pub fn finish(&mut self, ke3: &[u8], now: u64) -> Result<SponsorChannel> {
        self.invitation.check(now)?;
        let (attempt, reserved_signer) = self
            .login
            .take()
            .ok_or_else(|| invalid("Pairing attempt is unavailable"))?;
        let result = attempt
            .finish(CredentialFinalization::deserialize(ke3).map_err(failure)?)
            .map_err(failure)?;
        Ok(SponsorChannel {
            channel: Channel::new(self.invitation, Side::Sponsor, &result.session_key),
            reserved_signer,
            candidate: None,
            target: None,
        })
    }
}

pub struct Joiner {
    invitation: Invitation,
    login: ClientLogin<Suite>,
    code: Zeroizing<String>,
}

impl Joiner {
    pub fn start(
        id: Group,
        code: Zeroizing<String>,
        expires: u64,
        now: u64,
    ) -> Result<(Self, Vec<u8>)> {
        let invitation = Invitation { id, expires };
        invitation.check(now)?;
        if code.len() != 8
            || !code.bytes().all(|digit| digit.is_ascii_digit())
            || expires - now > PAIR_LIFETIME
        {
            return Err(invalid("Invalid invitation or eight-digit code"));
        }
        let start = ClientLogin::<Suite>::start(&mut rng()?, code.as_bytes()).map_err(failure)?;
        Ok((
            Self {
                invitation,
                login: start.state,
                code,
            },
            start.message.serialize().to_vec(),
        ))
    }

    pub fn finish(self, ke2: &[u8], now: u64) -> Result<(JoinerChannel, Vec<u8>)> {
        self.invitation.check(now)?;
        let binding = Binding::new(self.invitation.id);
        let result = self
            .login
            .finish(
                self.code.as_bytes(),
                CredentialResponse::deserialize(ke2).map_err(failure)?,
                ClientLoginFinishParameters::new(
                    Some(&binding.context),
                    binding.ids(),
                    Some(&ksf()),
                ),
            )
            .map_err(|_| {
                invalid("Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation.")
            })?;
        Ok((
            JoinerChannel {
                channel: Channel::new(self.invitation, Side::Joiner, &result.session_key),
                target: None,
                anchor: None,
            },
            result.message.serialize().to_vec(),
        ))
    }
}

#[derive(Clone, Copy)]
enum Side {
    Joiner,
    Sponsor,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Joiner => "joiner",
            Self::Sponsor => "sponsor",
        }
    }
    fn peer(self) -> Self {
        match self {
            Self::Joiner => Self::Sponsor,
            Self::Sponsor => Self::Joiner,
        }
    }
}

struct Channel {
    invitation: Invitation,
    side: Side,
    send: Zeroizing<[u8; 32]>,
    receive: Zeroizing<[u8; 32]>,
    sent: u64,
    received: u64,
    closed: bool,
}

impl Channel {
    fn new(invitation: Invitation, side: Side, session_key: &[u8]) -> Self {
        let hkdf = Hkdf::<Sha256>::new(Some(b"ararat-sync/v1/pair"), session_key);
        let key = |direction: Side| {
            let mut key = Zeroizing::new([0; 32]);
            hkdf.expand(
                &encode(&array([text(direction.name()), bytes(invitation.id)])),
                &mut *key,
            )
            .expect("Fixed 32-byte HKDF output");
            key
        };
        Self {
            invitation,
            side,
            send: key(side),
            receive: key(side.peer()),
            sent: 0,
            received: 0,
            closed: false,
        }
    }

    fn aad(&self, side: Side, ordinal: u64) -> Vec<u8> {
        encode(&array([
            uint(1),
            bytes(self.invitation.id),
            text(side.name()),
            uint(ordinal),
        ]))
    }

    fn seal(&mut self, value: &Value, now: u64) -> Result<Vec<u8>> {
        self.invitation.check(now)?;
        if self.closed {
            return Err(invalid("Pairing channel is closed"));
        }
        let ordinal = self
            .sent
            .checked_add(1)
            .ok_or_else(|| invalid("Pairing ordinal overflow"))?;
        let nonce = crypto::random()?;
        let protected = crypto::pad(&encode(value), PAIR_LIMIT - 1024)?;
        let ciphertext = crypto::encrypt(
            &self.send,
            &nonce,
            &protected,
            &self.aad(self.side, ordinal),
        )?;
        self.sent = ordinal;
        Ok(encode(&array([bytes(nonce), bytes(ciphertext)])))
    }

    fn open<T>(
        &mut self,
        raw: &[u8],
        now: u64,
        parse: impl FnOnce(&Value) -> Result<T>,
    ) -> Result<T> {
        self.invitation.check(now)?;
        if self.closed {
            return Err(invalid("Pairing channel is closed"));
        }
        let ordinal = self
            .received
            .checked_add(1)
            .ok_or_else(|| invalid("Pairing ordinal overflow"))?;
        self.closed = true;
        let frame = decode(raw, PAIR_LIMIT)?;
        let [nonce, sealed] = tuple(&frame)?;
        let plain = crypto::decrypt(
            &self.receive,
            &fixed(nonce)?,
            binary(sealed)?,
            &self.aad(self.side.peer(), ordinal),
        )?;
        let message = parse(&decode(crypto::unpad(&plain)?, PAIR_LIMIT)?)?;
        self.received = ordinal;
        self.closed = false;
        Ok(message)
    }
}

pub struct SponsorChannel {
    channel: Channel,
    reserved_signer: Device,
    candidate: Option<Candidate>,
    target: Option<AdmissionTarget>,
}

impl SponsorChannel {
    pub fn receive_candidate(&mut self, raw: &[u8], now: u64) -> Result<Candidate> {
        let candidate = self.channel.open(raw, now, |value| {
            let candidate = Candidate::parse(value)?;
            if self.candidate.is_some() || candidate.sign != self.reserved_signer {
                return Err(invalid("Candidate does not match the reserved signing key"));
            }
            Ok(candidate)
        })?;
        self.candidate = Some(candidate);
        Ok(candidate)
    }

    pub fn confirm(
        &mut self,
        candidate: Candidate,
        target: AdmissionTarget,
        now: u64,
    ) -> Result<Vec<u8>> {
        self.offer(candidate, target, target.value(), now)
    }

    pub fn confirm_replica(&mut self, candidate: Candidate, target: AdmissionTarget, pin: PairingPin, now: u64) -> Result<Vec<u8>> {
        self.offer(candidate, target, pin.value(target), now)
    }

    fn offer(&mut self, candidate: Candidate, target: AdmissionTarget, message: Value, now: u64) -> Result<Vec<u8>> {
        if self.candidate != Some(candidate) || self.target.is_some() {
            self.channel.closed = true;
            return Err(invalid("Pairing confirmation does not match the candidate"));
        }
        let protected = self.channel.seal(&message, now)?;
        self.target = Some(target);
        Ok(protected)
    }

    pub fn admit(
        &mut self,
        raw: &[u8],
        epoch: &crypto::Epoch,
        secrets: &EpochSecrets,
        keys: &DeviceKeys,
        now: u64,
    ) -> Result<Proposal> {
        let target = AdmissionTarget::current(epoch);
        let candidate = self
            .candidate
            .ok_or_else(|| invalid("Missing pairing candidate"))?;
        let rendezvous = self.channel.invitation.id;
        let proposal = self.channel.open(raw, now, |value| {
            let [id, token, proof] = tuple(value)?;
            if self.target != Some(target)
                || fixed::<32>(id)? != candidate.id
                || fixed::<16>(token)? != rendezvous
            {
                return Err(invalid(
                    "Pairing proof belongs to a different invitation or roster revision",
                ));
            }
            Proposal::add(
                epoch,
                secrets,
                Admission {
                    candidate,
                    rendezvous: Some(rendezvous),
                    proof: fixed(proof)?,
                },
                Some(keys),
            )
        })?;
        self.channel.closed = true;
        Ok(proposal)
    }
}

pub struct JoinerChannel {
    anchor: Option<PairingPin>,
    channel: Channel,
    target: Option<AdmissionTarget>,
}

impl JoinerChannel {
    pub fn send_candidate(&mut self, candidate: Candidate, now: u64) -> Result<Vec<u8>> {
        if self.channel.sent != 0 {
            return Err(invalid("Pairing identity already sent"));
        }
        self.channel.seal(&candidate.value(), now)
    }

    pub fn receive_target(&mut self, raw: &[u8], now: u64) -> Result<AdmissionTarget> {
        let (target, anchor) = self.channel.open(raw, now, |value| {
            if tuple::<4>(value).is_ok() {
                let (target, pin) = PairingPin::parse(value)?;
                Ok((target, Some(pin)))
            } else {
                Ok((AdmissionTarget::parse(value)?, None))
            }
        })?;
        self.anchor = anchor;
        self.target = Some(target);
        Ok(target)
    }

    pub fn admit(
        &mut self,
        store: &Store,
        target: AdmissionTarget,
        keys: &DeviceKeys,
        now: u64,
    ) -> Result<Vec<u8>> {
        if self.target != Some(target) || self.channel.sent != 1 {
            self.channel.closed = true;
            return Err(invalid(
                "Pairing confirmation does not match the sponsor's lineage",
            ));
        }
        let admission = keys.admit(&target, Some(self.channel.invitation.id))?;
        store.sync_pin_pairing(
            target,
            self.channel.invitation.id,
            digest(&admission.candidate.sign),
            self.anchor,
        )?;
        let protected = self.channel.seal(&admission.value(), now)?;
        self.channel.closed = true;
        Ok(protected)
    }
}
