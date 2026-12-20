use ararat_core::sync::wire::{Group, array, bytes, encode, text, uint};
use argon2::{Algorithm, Argon2, Params, Version};
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialFinalization, CredentialRequest,
    CredentialResponse, Identifiers, Ristretto255, ServerLogin, ServerLoginStartParameters,
    ServerRegistration, ServerSetup, key_exchange::tripledh::TripleDh,
};
use rand::{SeedableRng, rngs::StdRng};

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

fn rng() -> StdRng {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).unwrap();
    StdRng::from_seed(seed)
}

struct Scope {
    joiner: Vec<u8>,
    sponsor: Vec<u8>,
    context: Vec<u8>,
}

impl Scope {
    fn new(label: &str, rendezvous: Group) -> Self {
        let side = |name| encode(&array([uint(1), bytes(rendezvous), text(name)]));
        Self {
            joiner: side("joiner"),
            sponsor: side("sponsor"),
            context: encode(&array([text(label), bytes(rendezvous)])),
        }
    }

    fn ids(&self) -> Identifiers<'_> {
        Identifiers {
            client: Some(&self.joiner),
            server: Some(&self.sponsor),
        }
    }
}

pub struct OpaqueJoiner {
    scope: Scope,
    code: String,
    login: ClientLogin<Suite>,
}

impl OpaqueJoiner {
    pub fn start(label: &str, rendezvous: Group, code: &str) -> (Self, Vec<u8>) {
        let start = ClientLogin::<Suite>::start(&mut rng(), code.as_bytes()).unwrap();
        (
            Self {
                scope: Scope::new(label, rendezvous),
                code: code.into(),
                login: start.state,
            },
            start.message.serialize().to_vec(),
        )
    }

    pub fn finish(self, ke2: &[u8]) -> Option<Vec<u8>> {
        self.login
            .finish(
                self.code.as_bytes(),
                CredentialResponse::deserialize(ke2).unwrap(),
                ClientLoginFinishParameters::new(
                    Some(&self.scope.context),
                    self.scope.ids(),
                    Some(&ksf()),
                ),
            )
            .ok()
            .map(|finished| finished.message.serialize().to_vec())
    }
}

pub struct OpaqueSponsor(ServerLogin<Suite>);

impl OpaqueSponsor {
    pub fn start(label: &str, rendezvous: Group, code: &str, ke1: &[u8]) -> (Self, Vec<u8>) {
        let mut rng = rng();
        let scope = Scope::new(label, rendezvous);
        let setup = ServerSetup::<Suite>::new(&mut rng);
        let registration = ClientRegistration::<Suite>::start(&mut rng, code.as_bytes()).unwrap();
        let reply = ServerRegistration::start(&setup, registration.message, &rendezvous).unwrap();
        let upload = registration
            .state
            .finish(
                &mut rng,
                code.as_bytes(),
                reply.message,
                ClientRegistrationFinishParameters::new(scope.ids(), Some(&ksf())),
            )
            .unwrap();
        let started = ServerLogin::start(
            &mut rng,
            &setup,
            Some(ServerRegistration::finish(upload.message)),
            CredentialRequest::deserialize(ke1).unwrap(),
            &rendezvous,
            ServerLoginStartParameters {
                context: Some(&scope.context),
                identifiers: scope.ids(),
            },
        )
        .unwrap();
        (Self(started.state), started.message.serialize().to_vec())
    }

    pub fn finish(self, ke3: &[u8]) -> bool {
        self.0
            .finish(CredentialFinalization::deserialize(ke3).unwrap())
            .is_ok()
    }
}
