use zeroize::Zeroizing;

use super::{
    Result,
    crypto::{self, Sealed},
    invalid,
    membership::{
        Candidate, EpochSecrets, Genesis, OperatorAction, OperatorStatement, Proposal,
        RecoveryAuthorization, RecoveryOffer,
    },
    snapshot::Snapshot,
    wire::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Put => "PUT",
            Self::Post => "POST",
        }
    }
}

pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub response_limit: usize,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait Transport {
    fn execute(&self, request: Request) -> Result<Response>;
}

pub const SNAPSHOT_CLEANUP: &str = "Relay is reclaiming snapshot storage";

#[derive(Debug, Clone)]
pub struct Target {
    pub heads: Vec<Head>,
    pub roster: Digest,
    pub base: Digest,
    pub checkpoint: Digest,
}

pub struct Bootstrap {
    pub epoch: u64,
    pub tip: Digest,
    pub revisions: Vec<Vec<u8>>,
    pub handoff: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lease {
    pub id: Group,
    pub expires: u64,
    pub checkpoint: Digest,
    pub heads: Vec<Head>,
}

pub struct Client<'a> {
    transport: &'a dyn Transport,
    origin: String,
    group: Group,
    generation: Group,
    signing: Zeroizing<[u8; 32]>,
    relay_clock: Option<&'a dyn Fn() -> Result<u64>>,
}

#[derive(Clone, Copy)]
struct Auth<'a> {
    seconds: u64,
    epoch: Option<u64>,
    read_key: Option<&'a [u8; 32]>,
    recovery: Option<RecoveryAuth<'a>>,
}

#[derive(Clone, Copy)]
struct RecoveryAuth<'a> {
    locator: Digest,
    seed: &'a [u8; 32],
    read_only: bool,
}

impl<'a> Auth<'a> {
    fn recovery(seconds: u64, offer: &RecoveryOffer, seed: &'a [u8; 32]) -> Self {
        Self {
            seconds,
            epoch: None,
            read_key: None,
            recovery: Some(RecoveryAuth {
                locator: EpochSecrets::locator(&offer.secrets.recovery),
                seed,
                read_only: false,
            }),
        }
    }
}

impl<'a> Client<'a> {
    pub fn new(
        transport: &'a dyn Transport,
        origin: &str,
        group: Group,
        generation: Group,
        signing: Zeroizing<[u8; 32]>,
    ) -> Result<Self> {
        validate_origin(origin)?;
        Ok(Self {
            transport,
            origin: origin.into(),
            group,
            generation,
            signing,
            relay_clock: None,
        })
    }

    pub fn with_relay_clock(mut self, clock: &'a dyn Fn() -> Result<u64>) -> Self {
        self.relay_clock = Some(clock);
        self
    }

    fn group_route(&self) -> String {
        format!("/v1/groups/{}", base64url(&self.group))
    }
    fn epoch_route(&self, epoch: u64) -> String {
        format!("{}/epochs/{epoch}", self.group_route())
    }

    pub fn time(&self) -> Result<u64> {
        let response = self.execute(Method::Get, "/v1/time", Vec::new(), 64, None)?;
        let value = decode(&response, 64)?;
        let [seconds, generation] = tuple(&value)?;
        if fixed::<16>(generation)? != self.generation {
            return Err(invalid("Relay generation changed"));
        }
        number(seconds)
    }

    pub fn create(
        &self,
        genesis: &Genesis,
        operator: &Device,
        signature: &[u8; 64],
        seconds: u64,
    ) -> Result<()> {
        if genesis.request.group != self.group
            || genesis.request.origin != self.origin
            || genesis.request.generation != self.generation
            || genesis.keys.candidate()?.sign != crypto::public_key(&self.signing)
        {
            return Err(invalid("Staged genesis does not match the relay client"));
        }
        let body = genesis.create_body(operator, signature)?;
        let raw = self.execute(
            Method::Post,
            "/v1/groups",
            body,
            256,
            Some(Auth {
                seconds,
                epoch: None,
                read_key: None,
                recovery: None,
            }),
        )?;
        let expected = array([bytes(self.group), bytes(crypto::digest(&genesis.roster))]);
        if raw != encode(&expected) {
            return Err(invalid(
                "Relay creation acknowledgment contradicts staged genesis",
            ));
        }
        Ok(())
    }

    pub fn acquire_initial(&self, roster: Digest, seconds: u64) -> Result<Lease> {
        self.request_lease(
            array([text("initial"), bytes(roster), Value::Null]),
            seconds,
        )
    }

    pub fn renew_initial(&self, id: Group, seconds: u64) -> Result<Lease> {
        let lease = self.request_lease(array([text("renew"), bytes(id)]), seconds)?;
        if lease.id != id {
            return Err(invalid("Relay changed the lease during renewal"));
        }
        Ok(lease)
    }

    pub fn release_initial(&self, id: Group, seconds: u64) -> Result<()> {
        let path = format!("{}/exclusive-lease", self.group_route());
        let raw = self.execute(
            Method::Post,
            &path,
            encode(&array([text("release"), bytes(id)])),
            128,
            Some(Auth {
                seconds,
                epoch: None,
                read_key: None,
                recovery: None,
            }),
        )?;
        if raw != encode(&array([])) {
            return Err(invalid("Invalid lease release receipt"));
        }
        Ok(())
    }

    fn request_lease(&self, body: Value, seconds: u64) -> Result<Lease> {
        self.request_lease_with(
            body,
            Auth {
                seconds,
                epoch: None,
                read_key: None,
                recovery: None,
            },
        )
    }

    fn request_lease_with(&self, body: Value, auth: Auth<'_>) -> Result<Lease> {
        let path = format!("{}/exclusive-lease", self.group_route());
        let raw = self.execute(Method::Post, &path, encode(&body), 1024, Some(auth))?;
        let value = decode(&raw, 1024)?;
        let [id, expires, checkpoint, frozen] = tuple(&value)?;
        let expires = natural(expires)?;
        if expires <= auth.seconds {
            return Err(invalid("Relay issued an expired lease"));
        }
        Ok(Lease {
            id: fixed(id)?,
            expires,
            checkpoint: fixed(checkpoint)?,
            heads: heads(frozen)?,
        })
    }

    pub fn submit_membership(&self, proposal: &Proposal, seconds: u64) -> Result<(u64, Digest)> {
        let path = format!("{}/membership", self.group_route());
        let auth = Auth { seconds, epoch: None, read_key: None, recovery: None };
        if let Some(rotation) = &proposal.rotation {
            self.upload_snapshot_chunks(&rotation.snapshot, rotation.lease, auth)?;
        }
        self.proposal_receipt(
            self.execute(
                Method::Post,
                &path,
                encode(&proposal.value()),
                256,
                Some(Auth {
                    seconds,
                    epoch: None,
                    read_key: None,
                    recovery: None,
                }),
            )?,
            proposal,
        )
    }

    pub fn acquire_rotation(&self, roster: Digest, snapshot: Group, seconds: u64) -> Result<Lease> {
        self.request_lease(array([text("rotation"), bytes(roster), bytes(snapshot)]), seconds)
    }

    pub fn release_rotation(&self, id: Group, recovery: Option<&RecoveryAuthorization>, seconds: u64) -> Result<()> {
        let seed = recovery.map(RecoveryAuthorization::admit_seed);
        let auth = Self::rotation_auth(recovery.zip(seed.as_deref()), seconds);
        let raw = self.execute(Method::Post, &format!("{}/exclusive-lease", self.group_route()),
            encode(&array([text("release"), bytes(id)])), 128, Some(auth))?;
        let [] = tuple(&decode(&raw, 128)?)?;
        Ok(())
    }

    pub fn renew_rotation(
        &self, lease: Group, candidate: Candidate, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<()> {
        let Some(recovery) = recovery else {
            self.renew_initial(lease, seconds)?;
            return Ok(());
        };
        let (group, epoch, revision, _) = recovery.scope();
        if group != self.group || candidate.sign != crypto::public_key(&self.signing) {
            return Err(invalid("Rotation renewal does not match the candidate"));
        }
        let seed = recovery.admit_seed();
        let path = format!("/v1/recovery/{}/prepare", base64url(&recovery.locator()));
        let body = encode(&array([bytes(group), uint(epoch), uint(revision), bytes(candidate.id),
            bytes(candidate.sign), bytes(candidate.seal), bytes(lease)]));
        let raw = self.execute(Method::Post, &path, body, 128,
            Some(Self::rotation_auth(Some((recovery, &seed)), seconds)))?;
        let value = decode(&raw, 128)?;
        let [expiry] = tuple(&value)?;
        if natural(expiry)? <= seconds { return Err(invalid("Relay returned an expired rotation registration")); }
        Ok(())
    }

    pub fn put_rotation_chunk(
        &self, lease: Group, index: usize, chunk: Vec<u8>, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<()> {
        let seed = recovery.map(RecoveryAuthorization::admit_seed);
        self.upload_snapshot_chunk(lease, index, chunk, Self::rotation_auth(recovery.zip(seed.as_deref()), seconds))
    }

    pub fn commit_rotation(
        &self, body: Vec<u8>, expected: Digest, revision: u64, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<()> {
        let seed = recovery.map(RecoveryAuthorization::admit_seed);
        let route = recovery.map_or_else(|| format!("{}/membership", self.group_route()), |recovery|
            format!("/v1/recovery/{}/devices", base64url(&recovery.locator())));
        let raw = self.execute(Method::Post, &route, body, 256, Some(Self::rotation_auth(recovery.zip(seed.as_deref()), seconds)))?;
        if raw != encode(&array([uint(revision), bytes(expected)])) {
            return Err(invalid("Rotation receipt names a different roster entry"));
        }
        Ok(())
    }

    fn rotation_auth<'proof>(recovery: Option<(&RecoveryAuthorization, &'proof [u8; 32])>, seconds: u64) -> Auth<'proof> {
        Auth {
            seconds, epoch: None, read_key: None,
            recovery: recovery.map(|(offer, seed)| RecoveryAuth { locator: offer.locator(), seed, read_only: false }),
        }
    }

    pub fn create_pair(&self, rendezvous: Group, seconds: u64) -> Result<u64> {
        let path = format!("{}/pair/{}", self.group_route(), base64url(&rendezvous));
        let result = self.signed_pair(Method::Post, &path, rendezvous, array([]), seconds)?;
        let [expires] = tuple(&result)?;
        natural(expires)
    }

    pub fn reserve_pair(&self, rendezvous: Group, sign: Device) -> Result<(Group, u64)> {
        let result = self.slot_pair(Method::Post, rendezvous, None, array([text("reserve"), bytes(sign)]))?;
        let [slot, expires] = tuple(&result)?;
        Ok((fixed(slot)?, natural(expires)?))
    }

    pub fn send_pair(&self, rendezvous: Group, slot: Option<Group>, ordinal: u64, payload: &[u8], seconds: u64) -> Result<()> {
        let role = if slot.is_some() { "joiner" } else { "sponsor" };
        let body = array([text("send"), array([text(role), uint(ordinal), bytes(payload)])]);
        let result = self.pair(Method::Post, rendezvous, slot, body, seconds)?;
        let [] = tuple(&result)?;
        Ok(())
    }

    pub fn poll_pair(&self, rendezvous: Group, slot: Option<Group>, ordinal: u64, seconds: u64) -> Result<Option<Vec<u8>>> {
        let result = self.pair(Method::Get, rendezvous, slot, Value::Null, seconds)?;
        let role = if slot.is_some() { "sponsor" } else { "joiner" };
        let entries = list(&result)?;
        if entries.len() > 8 { return Err(invalid("Pairing queue exceeds its limit")); }
        for (index, entry) in entries.iter().enumerate() {
            let [from, sequence, message] = tuple(entry)?;
            let sequence = natural(sequence)?;
            if string(from)? != role || sequence != index as u64 + 1 {
                return Err(invalid("Pairing queue is out of order"));
            }
            if sequence == ordinal {
                return Ok(Some(message.as_bytes().filter(|body| body.len() <= 4096)
                    .ok_or_else(|| invalid("Invalid pairing payload"))?.clone()));
            }
        }
        Ok(None)
    }

    fn pair(&self, method: Method, rendezvous: Group, slot: Option<Group>, body: Value, seconds: u64) -> Result<Value> {
        if slot.is_some() {
            self.slot_pair(method, rendezvous, slot, body)
        } else {
            self.signed_pair(method, &format!("/v1/pair/{}", base64url(&rendezvous)), rendezvous, body, seconds)
        }
    }

    fn signed_pair(&self, method: Method, path: &str, rendezvous: Group, body: Value, seconds: u64) -> Result<Value> {
        let body = if method == Method::Get { Vec::new() } else { encode(&body) };
        let response = self.execute_request(method, path, body, 16 * 1024, Some(Auth {
            seconds, epoch: None, read_key: None, recovery: None,
        }), Some(rendezvous))?;
        decode(&response, 16 * 1024)
    }

    fn slot_pair(&self, method: Method, rendezvous: Group, slot: Option<Group>, body: Value) -> Result<Value> {
        let response = self.transport.execute(Request {
            method,
            url: format!("{}/v1/pair/{}", self.origin, base64url(&rendezvous)),
            headers: slot.into_iter().map(|slot| ("Ararat-Pair-Slot".into(), base64url(&slot)))
                .chain((method != Method::Get).then(|| ("Content-Type".into(), "application/cbor".into())))
                .collect(),
            body: if method == Method::Get { Vec::new() } else { encode(&body) },
            response_limit: 16 * 1024,
        })?;
        if response.status != 200 { return Err(invalid(&format!("Relay returned HTTP {}", response.status))); }
        decode(&response.body, 16 * 1024)
    }

    fn proposal_receipt(&self, raw: Vec<u8>, proposal: &Proposal) -> Result<(u64, Digest)> {
        let exact = decode(&raw, 256)?;
        let [revision, hash] = tuple(&exact)?;
        let hash = fixed(hash)?;
        let value = decode(&proposal.roster, CHUNK_LIMIT)?;
        let [statement, _, _] = tuple(&value)?;
        let revision = natural(revision)?;
        if hash != crypto::digest(&proposal.roster)
            || revision != natural(&tuple::<17>(statement)?[4])?
        {
            return Err(invalid("Membership receipt names a different roster entry"));
        }
        Ok((revision, hash))
    }

    pub fn publish_checkpoint(
        &self,
        snapshot: &Snapshot,
        roster: Digest,
        lease: Group,
        seconds: u64,
    ) -> Result<Digest> {
        let manifest = decode(&snapshot.manifest, CHUNK_LIMIT)?;
        let [statement, _] = tuple(&manifest)?;
        let snapshot_id = fixed::<16>(&tuple::<11>(statement)?[4])?;
        let body = encode(&array([bytes(snapshot_id), bytes(roster), bytes(lease)]));
        let auth = Auth {
            seconds,
            epoch: None,
            read_key: None,
            recovery: None,
        };
        let scope = self.group_route();
        let route = format!("{scope}/snapshot-stage");
        let mut opened = self.execute(Method::Post, &route, body.clone(), 128, Some(auth));
        for _ in 0..88 {
            if !opened.as_ref().is_err_and(|error| error.0 == SNAPSHOT_CLEANUP) { break; }
            opened = self.execute(Method::Post, &route, body.clone(), 128, Some(auth));
        }
        let raw = opened?;
        let response = decode(&raw, 128)?;
        let [stage, expires] = tuple(&response)?;
        let stage = fixed::<16>(stage)?;
        if natural(expires)? <= seconds {
            return Err(invalid("Expired checkpoint stage"));
        }
        self.upload_snapshot_chunks(snapshot, stage, auth)?;
        let body = encode(&array([bytes(stage), bytes(&snapshot.manifest)]));
        let raw = self.execute(
            Method::Post,
            &format!("{scope}/snapshots"),
            body,
            128,
            Some(auth),
        )?;
        let hash = crypto::digest(&snapshot.manifest);
        if raw != encode(&array([bytes(hash)])) {
            return Err(invalid("Relay committed a different checkpoint"));
        }
        Ok(hash)
    }

    fn upload_snapshot_chunks(
        &self,
        snapshot: &Snapshot,
        stage: Group,
        auth: Auth<'_>,
    ) -> Result<()> {
        for (index, chunk) in snapshot.chunks.iter().enumerate() {
            self.upload_snapshot_chunk(stage, index, chunk.clone(), auth)?;
        }
        Ok(())
    }

    fn upload_snapshot_chunk(&self, stage: Group, index: usize, chunk: Vec<u8>, auth: Auth<'_>) -> Result<()> {
        let path = format!("{}/snapshot-stage/{}/{index}", self.group_route(), base64url(&stage));
        let expected = encode(&array([bytes(crypto::digest(&chunk))]));
        let raw = self.execute(Method::Put, &path, chunk, 128, Some(auth))?;
        if raw != expected {
            return Err(invalid("Relay stored a different checkpoint chunk"));
        }
        Ok(())
    }

    pub fn lookup_recovery(&self, phrase: &str, seconds: u64) -> Result<RecoveryOffer> {
        let entropy = EpochSecrets::entropy(phrase)?;
        let locator = EpochSecrets::locator(&entropy);
        let seed = EpochSecrets::recovery_key(&entropy, "read");
        let path = format!("/v1/recovery/{}", base64url(&locator));
        let raw = self.execute(
            Method::Get,
            &path,
            Vec::new(),
            2048,
            Some(Auth {
                seconds,
                epoch: None,
                read_key: None,
                recovery: Some(RecoveryAuth {
                    locator,
                    seed: &seed,
                    read_only: true,
                }),
            }),
        )?;
        RecoveryOffer::open(entropy, &raw)
    }

    pub fn prepare_recovery(
        &self,
        offer: &RecoveryOffer,
        candidate: Candidate,
        lease: Option<Group>,
        seconds: u64,
    ) -> Result<u64> {
        if offer.group != self.group || candidate.sign != crypto::public_key(&self.signing) {
            return Err(invalid(
                "Recovery registration does not match the candidate client",
            ));
        }
        let seed = EpochSecrets::recovery_key(&offer.secrets.recovery, "admit");
        let auth = Auth::recovery(seconds, offer, &seed);
        let path = format!(
            "/v1/recovery/{}/prepare",
            base64url(&EpochSecrets::locator(&offer.secrets.recovery))
        );
        let mut body = vec![
            bytes(offer.group),
            uint(offer.epoch),
            uint(offer.claimed_revision),
            bytes(candidate.id),
            bytes(candidate.sign),
            bytes(candidate.seal),
        ];
        body.extend(lease.map(bytes));
        let raw = self.execute(Method::Post, &path, encode(&array(body)), 128, Some(auth))?;
        let value = decode(&raw, 128)?;
        let [expires] = tuple(&value)?;
        let expires = natural(expires)?;
        if expires <= seconds {
            return Err(invalid("Relay granted an expired provisional registration"));
        }
        Ok(expires)
    }

    pub fn begin_recovery(
        &self,
        offer: &RecoveryOffer,
        candidate: Candidate,
        operator: &Device,
        seconds: u64,
    ) -> Result<crypto::Epoch> {
        self.prepare_recovery(offer, candidate, None, seconds)?;
        let bootstrap = self.bootstrap(seconds, operator)?;
        let epoch = offer.verify_roster(self.generation, &bootstrap.revisions)?;
        if bootstrap.tip != epoch.roster_tip() || bootstrap.epoch != epoch.epoch() {
            return Err(invalid("Recovery lookup and signed bootstrap disagree"));
        }
        Ok(epoch)
    }

    pub fn submit_recovery(
        &self,
        offer: &RecoveryOffer,
        proposal: &Proposal,
        seconds: u64,
    ) -> Result<(u64, Digest)> {
        let seed = EpochSecrets::recovery_key(&offer.secrets.recovery, "admit");
        let auth = Auth::recovery(seconds, offer, &seed);
        if let Some(rotation) = &proposal.rotation {
            self.upload_snapshot_chunks(&rotation.snapshot, rotation.lease, auth)?;
        }
        let path = format!(
            "/v1/recovery/{}/devices",
            base64url(&EpochSecrets::locator(&offer.secrets.recovery))
        );
        let raw = self.execute(
            Method::Post,
            &path,
            encode(&proposal.value()),
            256,
            Some(auth),
        )?;
        self.proposal_receipt(raw, proposal)
    }

    pub fn acquire_recovery_rotation(
        &self,
        offer: &RecoveryOffer,
        snapshot: Group,
        seconds: u64,
    ) -> Result<Lease> {
        let seed = EpochSecrets::recovery_key(&offer.secrets.recovery, "admit");
        self.request_lease_with(
            array([text("rotation"), bytes(offer.tip), bytes(snapshot)]),
            Auth::recovery(seconds, offer, &seed),
        )
    }

    pub fn bootstrap(&self, seconds: u64, operator: &Device) -> Result<Bootstrap> {
        let mut revisions = Vec::new();
        let mut handoff = None;
        let mut frozen = None;
        let mut provision = None;
        loop {
            let target = format!("{}/bootstrap?after={}", self.group_route(), revisions.len());
            let raw = self.execute(
                Method::Get,
                &target,
                Vec::new(),
                LOG_LIMIT,
                Some(Auth {
                    seconds,
                    epoch: None,
                    read_key: None,
                    recovery: None,
                }),
            )?;
            let value = decode(&raw, LOG_LIMIT)?;
            let [epoch, tip, entries, box_value, proof] = tuple(&value)?;
            let scope = (natural(epoch)?, fixed(tip)?);
            if frozen.is_some_and(|p| p != scope) || provision.as_ref().is_some_and(|p| p != proof)
            {
                return Err(invalid("Roster changed during bootstrap"));
            }
            frozen = Some(scope);
            provision = Some(proof.clone());
            if let Some(boxed) = (!box_value.is_null())
                .then(|| binary(box_value))
                .transpose()?
            {
                if boxed.len() > 256 || handoff.as_deref().is_some_and(|p| p != boxed) {
                    return Err(invalid("Invalid or changing bootstrap handoff"));
                }
                handoff = Some(boxed.to_vec());
            }
            let entries = list(entries)?;
            if entries.len() > 16 || revisions.len() + entries.len() > 512 {
                return Err(invalid("Bootstrap roster page exceeds limits"));
            }
            for item in entries {
                let entry = binary(item)?;
                if entry.len() > CHUNK_LIMIT {
                    return Err(invalid("Bootstrap roster entry exceeds its limit"));
                }
                revisions.push(entry.to_vec());
            }
            if revisions
                .last()
                .is_some_and(|entry| crypto::digest(entry) == scope.1)
            {
                let [origin, generation, group, genesis, signature] = tuple(proof)?;
                if string(origin)? != self.origin
                    || fixed::<16>(generation)? != self.generation
                    || fixed::<16>(group)? != self.group
                    || fixed::<32>(genesis)? != crypto::digest(&revisions[0])
                {
                    return Err(invalid("Provisioning proof does not match the bootstrap"));
                }
                OperatorStatement {
                    kind: OperatorAction::Provision,
                    origin: self.origin.clone(),
                    generation: self.generation,
                    group: self.group,
                    roster: Some(fixed(genesis)?),
                }
                .verify(operator, &fixed(signature)?)?;
                return Ok(Bootstrap {
                    epoch: scope.0,
                    tip: scope.1,
                    revisions,
                    handoff,
                });
            }
            if entries.is_empty() {
                return Err(invalid("Bootstrap did not reach the advertised roster"));
            }
        }
    }

    pub fn heads(&self, epoch: u64, seconds: u64, read_key: &[u8; 32]) -> Result<Target> {
        let path = format!("{}/blobs", self.epoch_route(epoch));
        let raw = self.read(&path, epoch, seconds, read_key, 16 * 1024)?;
        let value = decode(&raw, 16 * 1024)?;
        let [streams, roster, base, checkpoint, _] = tuple(&value)?;
        let heads = heads(streams)?;
        if heads.iter().any(|head| head.dot.epoch != epoch) {
            return Err(invalid("Relay head is outside the requested epoch"));
        }
        Ok(Target {
            heads,
            roster: fixed(roster)?,
            base: fixed(base)?,
            checkpoint: fixed(checkpoint)?,
        })
    }

    pub fn verified_acks(&self, epoch: &crypto::Epoch, seconds: u64, key: &[u8; 32]) -> Result<Vec<Device>> {
        let path = format!("{}/blobs", self.epoch_route(epoch.epoch()));
        let raw = self.read(&path, epoch.epoch(), seconds, key, 16 * 1024)?;
        let value = decode(&raw, 16 * 1024)?;
        let [_, roster, _, _, acks] = tuple(&value)?;
        if fixed::<32>(roster)? != epoch.roster_tip() {
            return Err(invalid("Acknowledgments are outside the verified roster"));
        }
        let (_, rotation) = epoch.epoch_base_revision();
        let entries = list(acks)?;
        if entries.len() > 8 || (epoch.epoch() == 1 && !entries.is_empty()) {
            return Err(invalid("Invalid acknowledgment list"));
        }
        let mut verified = std::collections::BTreeSet::new();
        for entry in entries {
            let [id, hash, signature] = tuple(entry)?;
            let id = fixed(id)?;
            let key = rotation.members.get(&id).ok_or_else(|| invalid("Acknowledgment signer did not survive the rotation"))?;
            if fixed::<32>(hash)? != rotation.hash || !verified.insert(id) {
                return Err(invalid("Invalid acknowledgment scope"));
            }
            crypto::verify(&key.sign, &self.ack_statement(epoch.epoch(), rotation.hash, id), &fixed(signature)?)?;
        }
        Ok(verified.into_iter().collect())
    }

    pub fn acknowledge(&self, epoch: &crypto::Epoch, seconds: u64) -> Result<()> {
        let (_, rotation) = epoch.epoch_base_revision();
        let id = crypto::digest(&crypto::public_key(&self.signing));
        if !rotation.members.contains_key(&id) {
            return Ok(());
        }
        let signature = crypto::sign(&self.signing, &self.ack_statement(epoch.epoch(), rotation.hash, id));
        let body = encode(&array([bytes(id), bytes(rotation.hash), bytes(signature)]));
        let path = format!("{}/ack", self.epoch_route(epoch.epoch()));
        let raw = self.execute(Method::Post, &path, body, 128, Some(Auth { seconds, epoch: Some(epoch.epoch()), read_key: None, recovery: None }))?;
        let [] = tuple(&decode(&raw, 128)?)?;
        Ok(())
    }

    fn ack_statement(&self, epoch: u64, rotation: Digest, id: Device) -> Value {
        array([text("ararat-sync/v1/epoch-ack"), bytes(self.group), uint(epoch), bytes(rotation), bytes(id)])
    }

    pub(super) fn read(
        &self,
        target: &str,
        epoch: u64,
        seconds: u64,
        read_key: &[u8; 32],
        cap: usize,
    ) -> Result<Vec<u8>> {
        self.execute(
            Method::Get,
            target,
            Vec::new(),
            cap,
            Some(Auth {
                seconds,
                epoch: Some(epoch),
                read_key: Some(read_key),
                recovery: None,
            }),
        )
    }

    pub fn blob(
        &self,
        epoch: u64,
        name: Digest,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<u8>> {
        let path = format!("{}/blobs/{}", self.epoch_route(epoch), base64url(&name));
        self.read(&path, epoch, seconds, read_key, LOG_LIMIT + 512)
    }

    pub fn manifest(
        &self,
        epoch: u64,
        hash: Digest,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<u8>> {
        let path = format!("{}/snapshots/{}", self.epoch_route(epoch), base64url(&hash));
        self.read(&path, epoch, seconds, read_key, CHUNK_LIMIT)
    }

    pub fn stream(
        &self,
        epoch: u64,
        device: Device,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<(Head, Digest)>> {
        let path = format!(
            "{}/blobs?device={}&after={after}&limit=32",
            self.epoch_route(epoch),
            base64url(&device)
        );
        let raw = self.read(&path, epoch, seconds, read_key, 16 * 1024)?;
        let value = decode(&raw, 16 * 1024)?;
        let [terminal, entries] = tuple(&value)?;
        let [last, name, chain] = tuple(terminal)?;
        let last = number(last)?;
        if last == 0 {
            if !name.is_null() || !chain.is_null() {
                return Err(invalid("Invalid empty stream head"));
            }
        } else {
            fixed::<32>(name)?;
            fixed::<32>(chain)?;
        }
        let entries = list(entries)?;
        if entries.len() > 32 {
            return Err(invalid("Stream page exceeds its limit"));
        }
        entries
            .iter()
            .enumerate()
            .map(|(offset, value)| {
                let [seq, name, digest] = tuple(value)?;
                let seq = natural(seq)?;
                if after.checked_add(offset as u64 + 1) != Some(seq) || seq > last {
                    return Err(invalid("Stream page has a missing or reordered log"));
                }
                Ok((
                    Head {
                        dot: Dot { epoch, device, seq },
                        digest: fixed(digest)?,
                    },
                    fixed(name)?,
                ))
            })
            .collect()
    }

    pub fn detached(
        &self,
        head: Head,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<Vec<u8>>> {
        let epoch = head.dot.epoch;
        let path = format!(
            "{}/proofs?device={}&after={after}&limit=32",
            self.epoch_route(epoch),
            base64url(&head.dot.device)
        );
        let raw = self.read(&path, epoch, seconds, read_key, 32 * 1024)?;
        let value = decode(&raw, 32 * 1024)?;
        let [links, _exclusion] = tuple(&value)?;
        let links = list(links)?;
        if links.len() > 32 {
            return Err(invalid("Proof page exceeds its limit"));
        }
        Ok(links.iter().map(encode).collect())
    }

    pub fn append(&self, sealed: &Sealed, seconds: u64) -> Result<()> {
        let path = format!(
            "{}/blobs/{}",
            self.epoch_route(sealed.header.epoch),
            base64url(&sealed.header.name)
        );
        let raw = self.execute(
            Method::Put,
            &path,
            sealed.raw.clone(),
            512,
            Some(Auth {
                seconds,
                epoch: Some(sealed.header.epoch),
                read_key: None,
                recovery: None,
            }),
        )?;
        let expected = match sealed.header.coordinate {
            Coordinate::Log(seq) => array([
                uint(sealed.header.epoch),
                bytes(sealed.header.device),
                uint(seq),
                bytes(sealed.chain),
            ]),
            _ => return Err(invalid("Only a log can be appended")),
        };
        if raw != encode(&expected) {
            return Err(invalid(
                "Relay acknowledgment does not match the sealed edit",
            ));
        }
        Ok(())
    }

    fn execute(
        &self,
        method: Method,
        target: &str,
        body: Vec<u8>,
        cap: usize,
        auth: Option<Auth<'_>>,
    ) -> Result<Vec<u8>> {
        self.execute_request(method, target, body, cap, auth, None)
    }

    fn execute_request(
        &self,
        method: Method,
        target: &str,
        body: Vec<u8>,
        cap: usize,
        auth: Option<Auth<'_>>,
        pairing: Option<Group>,
    ) -> Result<Vec<u8>> {
        let mut headers = Vec::new();
        if let Some(auth) = auth {
            let seconds = self.relay_clock.map_or(Ok(auth.seconds), |clock| clock())?;
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(|_| invalid("OS randomness unavailable"))?;
            let device = crypto::digest(&crypto::public_key(&self.signing));
            let raw_digest = crypto::digest(&body);
            let message = |role| {
                array([
                    text("ararat-sync/v1/request"),
                    text(role),
                    text(method.as_str()),
                    text(&self.origin),
                    text(target),
                    bytes(
                        auth.recovery.filter(|_| target.starts_with("/v1/recovery/"))
                            .map(|recovery| recovery.locator.to_vec())
                            .or_else(|| pairing.map(|id| id.to_vec()))
                            .unwrap_or_else(|| device.to_vec()),
                    ),
                    auth.epoch.map_or(Value::Null, uint),
                    uint(seconds),
                    bytes(nonce),
                    bytes(raw_digest),
                ])
            };
            headers.extend([
                ("Ararat-Auth-Time".into(), seconds.to_string()),
                ("Ararat-Auth-Nonce".into(), base64url(&nonce)),
            ]);
            if !auth.recovery.is_some_and(|recovery| recovery.read_only) {
                headers.extend([
                    ("Ararat-Auth-Device".into(), base64url(&device)),
                    (
                        "Ararat-Auth-Device-Proof".into(),
                        base64url(&crypto::sign(&self.signing, &message("device"))),
                    ),
                ]);
            }
            if let Some(recovery) = auth.recovery {
                let (role, header) = if recovery.read_only {
                    ("recovery-read", "Ararat-Auth-Recovery-Read-Proof")
                } else {
                    ("recovery-admit", "Ararat-Auth-Recovery-Admit-Proof")
                };
                headers.push((
                    header.into(),
                    base64url(&crypto::sign(recovery.seed, &message(role))),
                ));
            }
            if let Some(seed) = auth.read_key {
                headers.push((
                    "Ararat-Auth-Epoch-Proof".into(),
                    base64url(&crypto::sign(seed, &message("epoch-read"))),
                ));
            }
        }
        if !body.is_empty() {
            headers.push(("Content-Type".into(), "application/cbor".into()));
        }
        let response = self.transport.execute(Request {
            method,
            url: format!("{}{target}", self.origin),
            headers,
            body,
            response_limit: cap,
        })?;
        if response.body.len() > cap {
            return Err(invalid("Relay body exceeds its route limit"));
        }
        if response.status != 200 {
            if response.status == 409 && response.body == encode(&array([uint(409), uint(0)])) {
                return Err(invalid(SNAPSHOT_CLEANUP));
            }
            return Err(invalid(&format!("Relay returned HTTP {}", response.status)));
        }
        Ok(response.body)
    }
}

pub(super) fn validate_origin(origin: &str) -> Result<()> {
    let url = url::Url::parse(origin).map_err(|_| invalid("Invalid relay origin"))?;
    if url.origin().ascii_serialization() != origin
        || !(url.scheme() == "https"
            || url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
    {
        return Err(invalid("Sync requires a pinned HTTPS or loopback origin"));
    }
    Ok(())
}

pub fn base64url(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut buffer = 0_u32;
    let mut bits = 0;
    let mut encoded = String::new();
    for &byte in input {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            encoded.push(ALPHABET[((buffer >> bits) & 63) as usize] as char);
        }
    }
    if bits != 0 {
        encoded.push(ALPHABET[((buffer << (6 - bits)) & 63) as usize] as char);
    }
    encoded
}
