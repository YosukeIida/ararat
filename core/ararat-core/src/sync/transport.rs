use zeroize::Zeroizing;
use super::clock::{Reading, Sample};
use std::{collections::BTreeMap, sync::{Arc, Mutex}};

use super::{
    Result,
    crypto::{self, Sealed, item::hash_value},
    invalid,
    membership::{
        Candidate, EpochSecrets, Genesis, OperatorAction, OperatorStatement, Proposal,
        RecoveryAuthorization, RecoveryOffer,
    },
    snapshot::{CHUNK_PAYLOAD, Snapshot},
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

#[derive(Debug, PartialEq)]
pub struct DailyLimit {
    pub reset: Option<u64>,
}

pub struct Limits {
    pub logs: u64,
    pub bytes: u64,
    pub metadata: u64,
    pub available: u64,
    pub(super) used: u64,
    reset: Option<u64>,
}

impl Limits {
    pub(super) fn parse(value: &Value, seconds: u64) -> Result<Self> {
        let [tail, size, logs, bytes, metadata, available, used, protection, reset] = tuple(value)?;
        let logs = number(logs)?;
        let bytes = number(bytes)?;
        let metadata = number(metadata)?;
        let available = number(available)?;
        if number(tail)? > logs.min(1024) || number(size)? > bytes.min(8 * 1024 * 1024)
            || logs > 100_000 || bytes > 224 * 1024 * 1024 || metadata > 16 * 1024 * 1024
            || available > 1_000_000_000 || number(protection)? > 30_000
        {
            return Err(invalid("Invalid relay capacity"));
        }
        let used = number(used)?;
        let reset = match reset {
            Value::Null => None,
            value => Some(natural(value)?),
        };
        if used > 50_000 || reset.is_some_and(|at| at != (seconds / 86400 + 1).saturating_mul(86400)) {
            return Err(invalid("Invalid daily write limits"));
        }
        Ok(Limits { logs, bytes, metadata, available, used, reset })
    }

    pub fn daily_reset(&self, charge: u64) -> Option<DailyLimit> {
        (50_000 - self.used < charge).then_some(DailyLimit { reset: self.reset })
    }
}

pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub response_limit: usize,
}

impl Request {
    pub fn is_history_range(&self) -> bool {
        self.method == Method::Get && (self.url.contains("/log-range?") || self.url.contains("/proof-range?"))
    }
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn range_limit(&self) -> bool {
        self.status == 429 && self.body == encode(&array([uint(429), text("range")]))
    }
    pub fn busy_delay(&self) -> Option<u64> {
        self.delay(429)
    }

    fn delay(&self, status: u64) -> Option<u64> {
        let value = decode(&self.body, 32).ok()?;
        let [code, delay] = tuple(&value).ok()?;
        let seconds = natural(delay).ok()?;
        (number(code).ok()? == status && (1..=86400).contains(&seconds)).then_some(seconds)
    }
    pub fn lease_wait(&self) -> Option<u64> {
        if self.status != 409 {
            return None;
        }
        let value = decode(&self.body, 32).ok()?;
        let [code, retry] = tuple(&value).ok()?;
        let seconds = natural(retry).ok()?;
        (number(code).ok()? == 409 && seconds <= 1800).then_some(seconds)
    }
}

struct RelaySample {
    time: Sample,
    after_401: bool,
}

#[derive(Default)]
pub struct RelayClock(Mutex<BTreeMap<(String, Group), RelaySample>>);

pub trait Transport {
    fn relay_clock(&self) -> Option<(Arc<RelayClock>, Option<Reading>)> { None }
    fn execute(&self, request: Request) -> Result<Response>;
}

pub(super) const CUT_MOVED: &str = "Checkpoint cut changed during publication";
pub(super) const RANGE_HEAD: &str = "Relay rejected the fixed history end";
pub const SNAPSHOT_CLEANUP: &str = "Relay is reclaiming snapshot storage";

#[derive(Debug, Clone)]
pub struct Target {
    pub heads: Vec<Head>,
    pub roster: Digest,
    pub base: Digest,
    pub checkpoint: Digest,
    acknowledgments: Value,
}

pub struct HistoryPage {
    pub entries: Vec<Vec<u8>>,
    pub exclusion: Option<(u64, u64, Vec<u8>)>,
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

#[derive(Debug, PartialEq, Eq)]
pub struct RotationLease {
    pub id: Group,
    pub expires: u64,
    pub reserved_bytes: u64,
}

const ROTATION_CHUNKS: u64 = 998;

fn rotation_expiry(value: &Value, signed_at: u64) -> Result<u64> {
    let expires = natural(value)?;
    if expires <= signed_at || expires - signed_at > 1800 + 120 {
        return Err(invalid("Invalid rotation lease expiry"));
    }
    Ok(expires)
}

pub struct Client<'a> {
    transport: &'a dyn Transport,
    pub(super) leased: bool,
    pair_version: &'static str,
    download: Option<(&'a crate::storage::Store, Digest)>,
    origin: String,
    group: Group,
    generation: Group,
    pub(super) signing: Zeroizing<[u8; 32]>,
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
            leased: false,
            pair_version: "v1",
            download: None,
        })
    }

    pub fn under_lease(mut self) -> Self {
        self.leased = true;
        self
    }

    pub fn with_relay_clock(mut self, clock: &'a dyn Fn() -> Result<u64>) -> Self {
        self.relay_clock = Some(clock);
        self
    }

    pub(super) fn downloading<'b>(
        &'b self,
        store: &'b crate::storage::Store,
        scope: Digest,
    ) -> Client<'b> {
        Client {
            transport: self.transport,
            leased: self.leased,
            pair_version: self.pair_version,
            download: Some((store, scope)),
            origin: self.origin.clone(),
            group: self.group,
            generation: self.generation,
            signing: self.signing.clone(),
            relay_clock: self.relay_clock,
        }
    }

    fn group_route(&self) -> String {
        format!("/v1/groups/{}", base64url(&self.group))
    }
    fn epoch_route(&self, epoch: u64) -> String {
        format!("{}/epochs/{epoch}", self.group_route())
    }

    pub(super) fn request_time(&self, seconds: u64) -> Result<u64> {
        if let Some(clock) = self.relay_clock {
            return clock();
        }
        match self.transport.relay_clock() {
            Some((clock, reading)) => self.estimate(&clock, reading).map_or_else(|| self.fresh_time(), Ok),
            None => Ok(seconds),
        }
    }

    pub fn time(&self) -> Result<u64> {
        self.cached_time().map_or_else(|| self.fresh_time(), Ok)
    }

    pub(super) fn cached_time(&self) -> Option<u64> {
        let (clock, reading) = self.transport.relay_clock()?;
        self.estimate(&clock, reading)
    }

    fn estimate(&self, clock: &RelayClock, reading: Option<Reading>) -> Option<u64> {
        let key = (self.origin.clone(), self.generation);
        Some(clock.0.lock().unwrap().get(&key)?.time.now(&reading?)? / 1000)
    }

    pub fn fresh_time(&self) -> Result<u64> {
        self.fetch_time(false)
    }

    fn fetch_time(&self, after_401: bool) -> Result<u64> {
        let key = (self.origin.clone(), self.generation);
        if let Some((clock, _)) = self.transport.relay_clock() {
            clock.0.lock().unwrap().remove(&key);
        }
        let response = self.execute(Method::Get, "/v1/time", Vec::new(), 64, None)?;
        let value = decode(&response, 64)?;
        let [seconds, generation] = tuple(&value)?;
        if fixed::<16>(generation)? != self.generation {
            return Err(invalid("Relay generation changed"));
        }
        let seconds = number(seconds)?;
        if let Some((clock, Some(reading))) = self.transport.relay_clock() {
            let relay_millis = seconds.checked_mul(1000).ok_or_else(|| invalid("Relay time overflow"))?;
            clock.0.lock().unwrap().insert(key, RelaySample {
                time: Sample { reading, relay_millis }, after_401,
            });
        }
        Ok(seconds)
    }

    pub fn create(
        &self,
        genesis: &Genesis,
        operator: &Device,
        signature: &[u8; 64],
        seconds: u64,
    ) -> Result<()> {
        self.create_at(genesis, operator, signature, seconds, None)
    }

    pub fn create_replica(
        &self,
        genesis: &Genesis,
        operator: &Device,
        signature: &[u8; 64],
        seconds: u64,
    ) -> Result<()> {
        let head = super::replica::creator_head(&genesis.epoch()?, &self.signing)?;
        self.create_at(genesis, operator, signature, seconds, Some(head))
    }

    fn create_at(
        &self,
        genesis: &Genesis,
        operator: &Device,
        signature: &[u8; 64],
        seconds: u64,
        head: Option<Value>,
    ) -> Result<()> {
        if genesis.request.group != self.group
            || genesis.request.origin != self.origin
            || genesis.request.generation != self.generation
            || genesis.keys.candidate()?.sign != crypto::public_key(&self.signing)
        {
            return Err(invalid("Staged genesis does not match the relay client"));
        }
        let body = genesis.create_body(operator, signature)?;
        let (route, body) = match head {
            Some(head) => ("/v2/groups", encode(&array([bytes(body), head]))),
            None => ("/v1/groups", body),
        };
        let raw = self.execute(
            Method::Post,
            route,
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

    pub(super) fn with_renewal<T>(&self, lease: &Lease, seconds: u64, read: impl FnOnce(&Client<'_>) -> Result<T>) -> Result<T> {
        let expiry = std::cell::Cell::new(lease.expires);
        let clock = || {
            let now = self.request_time(seconds)?;
            if now.saturating_add(300) >= expiry.get() {
                expiry.set(self.renew_initial(lease.id, now)?.expires);
            }
            Ok(now)
        };
        let client = Client::new(self.transport, &self.origin, self.group, self.generation, self.signing.clone())?;
        read(&client.with_relay_clock(&clock))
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
        let request = || self.execute(Method::Post, &path, encode(&body), 1024, Some(auth));
        let raw = match request() {
            Err(error) if error.0 == "Relay request failed" && tuple::<3>(&body).is_ok() => {
                request()?
            }
            result => result?,
        };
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

    pub(super) fn submit_admission(&self, proposal: &Proposal, head: Value, seconds: u64) -> Result<()> {
        let mut body = proposal.value();
        body.as_array_mut().unwrap().extend([head, Value::Null]);
        let raw = self.execute(Method::Post, &format!("/v2/groups/{}/membership", base64url(&self.group)),
            encode(&body), 256, Some(Auth { seconds, epoch: None, read_key: None, recovery: None }))?;
        self.proposal_receipt(raw, proposal)?;
        Ok(())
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

    pub(super) fn rotation_request(
        &self, action: &str, body: Value, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<(Value, u64)> {
        let seed = recovery.map(RecoveryAuthorization::admit_seed);
        let auth = Self::rotation_auth(recovery.zip(seed.as_deref()), seconds);
        let path = format!("/v2/groups/{}/{action}", base64url(&self.group));
        let cap = if action == "freeze" { LOG_LIMIT } else { 128 };
        let (response, signed_at) = self.exchange(Method::Post, &path, encode(&body), cap, Some(auth), None)?;
        match response.status {
            200 => Ok((decode(&response.body, cap)?, signed_at.unwrap())),
            409 if recovery.is_some() => Err(super::Error::http_retry(409, response.lease_wait().filter(|t| *t > 0))),
            507 => {
                eprintln!("Sync rotation {action} returned HTTP 507");
                Err(super::Error::http_retry(507, response.delay(507)))
            }
            status => Err(super::Error::http(status)),
        }
    }

    pub(super) fn admit_recovered(
        &self, auth: &RecoveryAuthorization, body: &Value, seconds: u64,
    ) -> Result<Value> {
        let path = format!("/v2/recovery/{}/devices", base64url(&auth.locator()));
        let seed = auth.admit_seed();
        let proof = Self::rotation_auth(Some((auth, &seed)), seconds);
        let raw = self.execute(Method::Post, &path, encode(body), 128, Some(proof))?;
        decode(&raw, 128)
    }

    pub fn freeze_rotation(
        &self, roster: Digest, head: Digest, reserved_bytes: u64,
        recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<RotationLease> {
        if !(1..=ROTATION_CHUNKS * CHUNK_PAYLOAD as u64).contains(&reserved_bytes) {
            return Err(invalid("Invalid rotation reservation"));
        }
        let body = array([bytes(roster), bytes(head), uint(reserved_bytes)]);
        let (value, at) = self.rotation_request("freeze", body, recovery, seconds)?;
        let [id, expiry, frozen] = tuple(&value)?;
        let [manifest, _] = tuple(frozen)?;
        let [scope, ..] = tuple::<7>(manifest)?;
        let [version, generation, group, _, _, tip] = tuple(scope)?;
        if number(version)? != 2 || !self.matches_state(fixed(group)?, fixed(generation)?)
            || fixed::<32>(tip)? != roster || hash_value("manifest", frozen) != head
        {
            return Err(invalid("Rotation head does not match the verified state"));
        }
        Ok(RotationLease { id: fixed(id)?, expires: rotation_expiry(expiry, at)?, reserved_bytes })
    }

    pub fn renew_rotation_stage(
        &self, id: Group, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<(u64, u64)> {
        let (value, at) = self.rotation_request("renew", array([bytes(id)]), recovery, seconds)?;
        let [expiry, next] = tuple(&value)?;
        let next = number(next)?;
        if next > ROTATION_CHUNKS {
            return Err(invalid("Invalid next rotation chunk"));
        }
        Ok((rotation_expiry(expiry, at)?, next))
    }

    pub fn upload_rotation(
        &self, id: Group, index: u64, data: &[u8], recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<()> {
        if index >= ROTATION_CHUNKS || data.is_empty() || data.len() > CHUNK_PAYLOAD {
            return Err(invalid("Invalid rotation chunk"));
        }
        let chunk = bytes(data);
        let expected = hash_value("chunk", &chunk);
        let body = array([bytes(id), uint(index), chunk]);
        let (value, _) = self.rotation_request("upload", body, recovery, seconds)?;
        let [digest] = tuple(&value)?;
        if fixed::<32>(digest)? != expected {
            return Err(invalid("Rotation chunk digest mismatch"));
        }
        Ok(())
    }

    pub fn abort_rotation(
        &self, id: Group, recovery: Option<&RecoveryAuthorization>, seconds: u64,
    ) -> Result<()> {
        let (value, _) = self.rotation_request("abort", array([bytes(id)]), recovery, seconds)?;
        if !value.is_null() {
            return Err(invalid("Invalid rotation abort response"));
        }
        Ok(())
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

    pub fn for_replica_pair(mut self) -> Self {
        self.pair_version = "v2";
        self
    }

    pub fn create_pair(&self, rendezvous: Group, seconds: u64) -> Result<u64> {
        let path = format!("/{}/groups/{}/pair/{}", self.pair_version, base64url(&self.group), base64url(&rendezvous));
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
            self.signed_pair(method, &format!("/{}/pair/{}", self.pair_version, base64url(&rendezvous)), rendezvous, body, seconds)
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
            url: format!("{}/{}/pair/{}", self.origin, self.pair_version, base64url(&rendezvous)),
            headers: slot.into_iter().map(|slot| ("Ararat-Pair-Slot".into(), base64url(&slot)))
                .chain((method != Method::Get).then(|| ("Content-Type".into(), "application/cbor".into())))
                .collect(),
            body: if method == Method::Get { Vec::new() } else { encode(&body) },
            response_limit: 16 * 1024,
        })?;
        if response.status != 200 { return Err(super::Error::http(response.status)); }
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
        lease: Option<Group>,
        seconds: u64,
        progress: Option<&crate::storage::Store>,
    ) -> Result<Digest> {
        let manifest = decode(&snapshot.manifest, CHUNK_LIMIT)?;
        let [statement, _] = tuple(&manifest)?;
        let snapshot_id = fixed::<16>(&tuple::<11>(statement)?[4])?;
        let body = encode(&array([bytes(snapshot_id), bytes(roster), lease.map_or(Value::Null, bytes)]));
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
        let mut expires = natural(expires)?;
        if expires <= seconds {
            return Err(invalid("Expired checkpoint stage"));
        }
        let start = match progress {
            Some(store) => store.checkpoint_position(stage)?,
            None => 0,
        };
        for (index, chunk) in snapshot.chunks.iter().enumerate().skip(start) {
            let now = self.request_time(seconds)?;
            if expires <= now.saturating_add(600) {
                if let Some(id) = lease { self.renew_initial(id, now)?; }
                let raw = self.execute(Method::Post, &route, encode(&array([text("renew"), bytes(stage)])), 128, Some(auth))?;
                let value = decode(&raw, 128)?;
                let [id, end] = tuple(&value)?;
                expires = natural(end)?;
                if fixed::<16>(id)? != stage || expires <= now {
                    return Err(invalid("Invalid checkpoint stage renewal"));
                }
            }
            self.upload_snapshot_chunk(stage, index, chunk.clone(), auth)?;
            if let Some(store) = progress { store.checkpoint_uploaded(stage, index + 1)?; }
        }
        let body = encode(&array([bytes(stage), bytes(&snapshot.manifest)]));
        let raw = self.execute(
            Method::Post,
            &format!("{scope}/snapshots"),
            body,
            128,
            Some(auth),
        ).map_err(|error| {
            if error.0 == "Relay returned HTTP 409" { invalid(CUT_MOVED) } else { error }
        })?;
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
        self.lookup_at("v1", EpochSecrets::entropy(phrase)?, seconds)
    }

    pub fn lookup_replica_recovery(&self, phrase: &str, seconds: u64) -> Result<RecoveryOffer> {
        self.lookup_at("v2", EpochSecrets::entropy(phrase)?, seconds)
    }

    pub(super) fn lookup_at(&self, version: &str, entropy: Zeroizing<[u8; 32]>, seconds: u64) -> Result<RecoveryOffer> {
        let locator = EpochSecrets::locator(&entropy);
        let seed = EpochSecrets::recovery_key(&entropy, "read");
        let path = format!("/{version}/recovery/{}", base64url(&locator));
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

    pub fn begin_replica_recovery(
        &self, offer: &RecoveryOffer, candidate: Candidate, operator: &Device, seconds: u64,
    ) -> Result<crypto::Epoch> {
        Ok(self.replica_recovery_roster(offer, candidate, operator, seconds)?.0)
    }

    pub(super) fn replica_recovery_roster(
        &self, offer: &RecoveryOffer, candidate: Candidate, operator: &Device, seconds: u64,
    ) -> Result<(crypto::Epoch, Vec<Vec<u8>>)> {
        self.register_recovery("v2", offer, candidate, None, seconds)?;
        let bootstrap = self.replica_bootstrap(seconds, operator)?;
        Ok((self.verify_recovery(offer, &bootstrap)?, bootstrap.revisions))
    }

    pub fn prepare_recovery(
        &self, offer: &RecoveryOffer, candidate: Candidate, lease: Option<Group>, seconds: u64,
    ) -> Result<u64> {
        self.register_recovery("v1", offer, candidate, lease, seconds)
    }

    fn register_recovery(
        &self, version: &str,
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
            "/{version}/recovery/{}/prepare",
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
        self.recovery_epoch(offer, operator, seconds)
    }

    pub fn recovery_epoch(&self, offer: &RecoveryOffer, operator: &Device, seconds: u64) -> Result<crypto::Epoch> {
        self.verify_recovery(offer, &self.bootstrap(seconds, operator)?)
    }

    fn verify_recovery(&self, offer: &RecoveryOffer, bootstrap: &Bootstrap) -> Result<crypto::Epoch> {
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
        self.bootstrap_after(seconds, operator, Vec::new())
    }

    pub fn bootstrap_after(
        &self,
        seconds: u64,
        operator: &Device,
        revisions: Vec<Vec<u8>>,
    ) -> Result<Bootstrap> {
        self.bootstrap_at(&self.group_route(), seconds, operator, revisions)
    }

    pub fn replica_bootstrap(&self, seconds: u64, operator: &Device) -> Result<Bootstrap> {
        let route = format!("/v2/groups/{}", base64url(&self.group));
        self.bootstrap_at(&route, seconds, operator, Vec::new())
    }

    fn bootstrap_at(
        &self,
        route: &str,
        seconds: u64,
        operator: &Device,
        mut revisions: Vec<Vec<u8>>,
    ) -> Result<Bootstrap> {
        let mut handoff = None;
        let mut frozen = None;
        let mut provision = None;
        loop {
            let target = format!("{route}/bootstrap?after={}", revisions.len());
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
        let [streams, roster, base, checkpoint, acknowledgments] = tuple(&value)?;
        let heads = heads(streams)?;
        if heads.iter().any(|head| head.dot.epoch != epoch) {
            return Err(invalid("Relay head is outside the requested epoch"));
        }
        Ok(Target {
            heads,
            roster: fixed(roster)?,
            base: fixed(base)?,
            checkpoint: fixed(checkpoint)?,
            acknowledgments: acknowledgments.clone(),
        })
    }

    pub(super) fn check_acks(&self, epoch: &crypto::Epoch, target: &Target) -> Result<()> {
        let acks = &target.acknowledgments;
        if target.roster != epoch.roster_tip() {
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
            let key = rotation
                .members
                .get(&id)
                .ok_or_else(|| invalid("Acknowledgment signer did not survive the rotation"))?;
            if fixed::<32>(hash)? != rotation.hash || !verified.insert(id) {
                return Err(invalid("Invalid acknowledgment scope"));
            }
            crypto::verify(
                &key.sign,
                &self.ack_statement(epoch.epoch(), rotation.hash, id),
                &fixed(signature)?,
            )?;
        }
        Ok(())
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
        if let Some((db, scope)) = self.download
            && let Some(body) = db.cached_read(scope, target.to_owned())?
        {
            if body.len() > cap {
                return Err(invalid("Saved response exceeds route limit"));
            }
            return Ok(body);
        }
        let body = self.execute(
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
        )?;
        if let Some((db, scope)) = self.download {
            db.save_read(scope, target.to_owned(), body.clone())?;
        }
        Ok(body)
    }

    pub(super) fn bodies(
        &self,
        epoch: u64,
        names: &[Digest],
        seconds: u64,
        key: &[u8; 32],
    ) -> Result<Vec<Vec<u8>>> {
        if let [name] = names {
            return self.blob(epoch, *name, seconds, key).map(|body| vec![body]);
        }
        let query = names
            .iter()
            .map(|name| base64url(name))
            .collect::<Vec<_>>()
            .join(",");
        let path = format!("{}/blobs?names={query}", self.epoch_route(epoch));
        let limit = 2 * LOG_LIMIT;
        let raw = match self.read(&path, epoch, seconds, key, limit) {
            Err(e) if e.0 == "Relay returned HTTP 413" => {
                let (a, b) = names.split_at(names.len() / 2);
                let mut result = self.bodies(epoch, a, seconds, key)?;
                result.extend(self.bodies(epoch, b, seconds, key)?);
                return Ok(result);
            }
            result => result?,
        };
        let value = decode(&raw, limit)?;
        let pairs = list(&value)?;
        if pairs.len() != names.len() {
            return Err(invalid("Incomplete batch of sync data"));
        }
        pairs
            .iter()
            .zip(names)
            .map(|(pair, expected)| {
                let [name, body] = tuple(pair)?;
                if fixed::<32>(name)? != *expected {
                    return Err(invalid("Sync batch names are out of order"));
                }
                Ok(binary(body)?.to_vec())
            })
            .collect()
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

    pub fn log_range(
        &self,
        head: Head,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<HistoryPage> {
        self.history_range(head, after, seconds, read_key, false)
    }

    pub fn proof_range(
        &self,
        head: Head,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<HistoryPage> {
        self.history_range(head, after, seconds, read_key, true)
    }

    fn history_range(
        &self,
        head: Head,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
        proofs: bool,
    ) -> Result<HistoryPage> {
        let Dot { epoch, device, seq: through } = head.dot;
        if through == 0 || after > through {
            return Err(invalid("Invalid history range"));
        }
        let (route, limit) = if proofs { ("proof-range", 512) } else { ("log-range", 256) };
        let path = format!(
            "{}/{route}?device={}&after={after}&through={through}&chain={}",
            self.epoch_route(epoch), base64url(&device), base64url(&head.digest)
        );
        let raw = self.read(&path, epoch, seconds, read_key, 2 * LOG_LIMIT)?;
        let value = decode(&raw, 2 * LOG_LIMIT)?;
        let [page, excluded] = tuple(&value)?;
        let rows = list(page)?;
        if rows.len() > limit || rows.is_empty() != (after == through) {
            return Err(invalid("Invalid history page length"));
        }
        let mut entries = Vec::with_capacity(rows.len());
        for row in rows {
            let [seq, body] = tuple(row)?;
            let seq = natural(seq)?;
            let body = binary(body)?;
            if after.checked_add(entries.len() as u64 + 1) != Some(seq) || seq > through
                || body.is_empty() || body.len() > LOG_LIMIT + 512 {
                return Err(invalid("Invalid history page entry"));
            }
            entries.push(body.to_vec());
        }
        let exclusion = if excluded.is_null() {
            None
        } else {
            let [first, last, signed] = tuple(excluded)?;
            let (first, last, signed) = (natural(first)?, natural(last)?, binary(signed)?);
            if !proofs || first > last || signed.is_empty() {
                return Err(invalid("Invalid history exclusion"));
            }
            Some((first, last, signed.to_vec()))
        };
        Ok(HistoryPage { entries, exclusion })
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

    pub fn limits(&self, epoch: u64, seconds: u64, key: &[u8; 32]) -> Result<Limits> {
        let raw = self.read(
            &format!("{}/limits", self.epoch_route(epoch)),
            epoch,
            seconds,
            key,
            256,
        )?;
        let value = decode(&raw, 256)?;
        Limits::parse(&value, seconds)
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

    pub fn state_request(&self, epoch: u64, read_key: &Digest, seconds: u64, action: &str, body: Vec<u8>) -> Result<Response> {
        if !matches!(action, "slot" | "commit" | "release" | "page" | "base" | "ack" | "limits") {
            return Err(invalid("Unknown state route"));
        }
        let path = format!("/v2/groups/{}/epochs/{epoch}/{action}", base64url(&self.group));
        let auth = Auth { seconds, epoch: Some(epoch), read_key: Some(read_key), recovery: None };
        let (method, cap) = if action == "limits" { (Method::Get, 256) } else { (Method::Post, 2 * LOG_LIMIT) };
        self.exchange(method, &path, body, cap, Some(auth), None).map(|(response, _)| response)
    }

    pub(super) fn matches_state(&self, group: Group, generation: Group) -> bool {
        self.group == group && self.generation == generation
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
        let range = method == Method::Get && (target.contains("/log-range?") || target.contains("/proof-range?"));
        let (response, signed_at) = self.exchange(method, target, body, cap, auth, pairing)?;
        if response.status != 200 {
            let missing = match response.status {
                404 => target.contains("/blobs/") || target.contains("/blobs?names=") || target.contains("/snapshots/"),
                429 if range && response.range_limit() => {
                    let reset = signed_at.and_then(|seconds| (seconds / 86400 + 1).checked_mul(86400))
                        .ok_or_else(|| invalid("Invalid relay time"))?;
                    return Err(crate::storage::StoreError::history_limit(reset));
                }
                409 if range => {
                    if response.body == encode(&array([uint(409), text("head")])) {
                        return Err(invalid(RANGE_HEAD));
                    }
                    response.body == encode(&array([uint(409), text("missing")]))
                }
                _ => false,
            };
            if method == Method::Get && missing {
                return Err(invalid(
                    "Some sync data is missing, so this Mac can’t finish yet. Try again later.",
                ));
            }
            if response.status == 409 && target.starts_with("/v2/recovery/") {
                return Err(super::Error::http_retry(409, response.lease_wait().filter(|t| *t > 0)));
            }
            if response.status == 409 && response.body == encode(&array([uint(409), uint(0)])) {
                return Err(invalid(SNAPSHOT_CLEANUP));
            }
            if let Some(seconds) = response.lease_wait() {
                return Err(invalid(&format!(
                    "Waiting for the exclusive sync lease. It expires in {seconds} seconds unless renewed."
                )));
            }
            if response.status == 507 && target.starts_with("/v2/") {
                return Err(super::Error::http_retry(507, response.delay(507)));
            }
            if response.status == 507 && target.starts_with("/v1/") && response.body == encode(&array([uint(507), uint(300)])) {
                return Err(invalid(
                    "Sending is waiting for a checkpoint. The relay log limit is 1,024 entries or 8 MiB.",
                ));
            }
            if response.status == 507 && method == Method::Put && target.contains("/blobs/") {
                return Err(invalid(
                    "Sending is waiting for relay storage or write quota. Edits remain on this Mac.",
                ));
            }
            return Err(super::Error::http(response.status));
        }
        Ok(response.body)
    }

    fn exchange(
        &self,
        method: Method,
        target: &str,
        body: Vec<u8>,
        cap: usize,
        auth: Option<Auth<'_>>,
        pairing: Option<Group>,
    ) -> Result<(Response, Option<u64>)> {
        let signed_at = auth.map(|a| self.request_time(a.seconds)).transpose()?;
        let send = |body: Vec<u8>, signed_at| {
            let headers = self.headers(method, target, &body, auth, pairing, signed_at)?;
            let response = self.transport.execute(Request {
                method, url: format!("{}{target}", self.origin), headers, body, response_limit: cap,
            })?;
            if response.body.len() > cap {
                return Err(invalid("Relay body exceeds its route limit"));
            }
            Ok((response, signed_at))
        };
        if auth.is_none() {
            return send(body, None);
        }
        let first = send(body.clone(), signed_at)?;
        if first.0.status != 401 {
            return Ok(first);
        }
        if let Some((clock, Some(reading))) = self.transport.relay_clock()
            && let Some(sample) = clock.0.lock().unwrap().get(&(self.origin.clone(), self.generation))
            && sample.after_401 && sample.time.now(&reading).is_some()
        {
            return Ok(first);
        }
        let now = self.fetch_time(true).map_err(|error| match error.1 {
            crate::storage::StoreFailure::Http(429, _) => error,
            _ => super::Error::network(),
        })?;
        send(body, Some(now))
    }

    fn headers(
        &self, method: Method, target: &str, body: &[u8], auth: Option<Auth<'_>>,
        pairing: Option<Group>, signed_at: Option<u64>,
    ) -> Result<Vec<(String, String)>> {
        let mut headers = Vec::new();
        if let (Some(auth), Some(seconds)) = (auth, signed_at) {
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(|_| invalid("OS randomness unavailable"))?;
            let device = crypto::digest(&crypto::public_key(&self.signing));
            let raw_digest = crypto::digest(body);
            let message = |role: &str| {
                let v2 = target.starts_with("/v2/") && !role.starts_with("recovery-");
                array([
                    text(if v2 { "ararat-sync/v2/request" } else { "ararat-sync/v1/request" }),
                    text(role),
                    text(method.as_str()),
                    text(&self.origin),
                    text(target),
                    bytes(
                        auth.recovery
                            .filter(|_| target.starts_with("/v1/recovery/") || target.starts_with("/v2/recovery/"))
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
        Ok(headers)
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

#[cfg(test)]
mod tests {
    use crate::sync::http_origin::loopback;
    use super::*;
    use std::cell::Cell;

    struct Bulk {
        status: u16,
        body: Vec<u8>,
        requests: Cell<usize>,
    }

    impl Transport for Bulk {
        fn execute(&self, request: Request) -> Result<Response> {
            self.requests.update(|n| n + 1);
            if request.url.contains("?names=") || request.url.contains("-range?") || request.url.ends_with("/limits") {
                return Ok(Response {
                    status: self.status,
                    body: self.body.clone(),
                });
            }
            let index = if request.url.ends_with(&base64url(&[1; 32])) {
                1
            } else {
                2
            };
            Ok(Response {
                status: 200,
                body: vec![index],
            })
        }
    }

    #[test]
    fn rotation_at_five_minutes_to_midnight_is_not_a_checkpoint_request() {
        struct Refusal(bool);

        impl Transport for Refusal {
            fn execute(&self, request: Request) -> Result<Response> {
                assert!(request.url.contains("/v2/groups/") && request.url.ends_with("/freeze"));
                assert_eq!(request.headers.iter().any(|(name, _)| name == "Ararat-Auth-Recovery-Admit-Proof"), self.0);
                Ok(Response { status: 507, body: encode(&array([uint(507), uint(300)])) })
            }
        }

        let auth: RecoveryAuthorization = serde_json::from_value(serde_json::json!({
            "group": vec![1; 16], "epoch": 1, "revision": 1,
            "tip": vec![4; 32], "entropy": vec![5; 32]
        })).unwrap();
        for recovery in [None, Some(&auth)] {
            let relay = Refusal(recovery.is_some());
            let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
            let err = client.freeze_rotation([4; 32], [6; 32], 1, recovery, 86100).unwrap_err();
            assert_eq!(err.1, crate::storage::StoreFailure::Http(507, Some(300)));
        }
    }

    #[test]
    fn relay_limit_preserves_v1_checkpoint_and_bounds_v2_delays() {
        struct Limited(Value);
        impl Transport for Limited {
            fn execute(&self, _: Request) -> Result<Response> {
                Ok(Response { status: 507, body: encode(&self.0) })
            }
        }
        for (seconds, expected) in [(1, Some(1)), (300, Some(300)), (86400, Some(86400)), (0, None), (86401, None)] {
            let relay = Limited(array([uint(507), uint(seconds)]));
            let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
            let run = |url| client.execute(Method::Post, url, vec![], 128, None).unwrap_err();
            assert_eq!(run("/v2/recovery/test/prepare"), super::super::Error::http_retry(507, expected));
            let v1 = run("/v1/recovery/test/prepare");
            if seconds == 300 {
                assert!(v1.0.contains("waiting for a checkpoint"));
            } else {
                assert_eq!(v1, super::super::Error::http(507));
            }
        }
        let relay = Limited(array([uint(507)]));
        let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
        assert_eq!(client.freeze_rotation([4;32], [6;32], 1, None, 86100).unwrap_err(), super::super::Error::http(507));
    }

    #[test]
    fn only_daily_range_refusals_pause_history() {
        let read = |reason| {
            let relay = Bulk {
                status: 429,
                body: encode(&array([uint(429), reason])),
                requests: Cell::new(0),
            };
            let head = Head { dot: Dot { epoch: 1, device: [4; 32], seq: 2 }, digest: [5; 32] };
            let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
            client.with_relay_clock(&|| Ok(86400)).proof_range(head, 0, 1, &[4; 32]).err().unwrap()
        };
        assert_eq!(read(uint(60)).0, "Relay returned HTTP 429");
        assert_eq!(read(text("range")).1, crate::storage::StoreFailure::HistoryLimit(172800));
    }

    #[test]
    fn only_explicit_range_gaps_report_missing_data() {
        let read = |reason| {
            let relay = Bulk {
                status: 409,
                body: encode(&array([uint(409), reason])),
                requests: Cell::new(0),
            };
            let head = Head { dot: Dot { epoch: 1, device: [4; 32], seq: 2 }, digest: [5; 32] };
            let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
            client.proof_range(head, 0, 1, &[4; 32]).err().unwrap().0
        };
        assert_eq!(read(Value::Null), "Relay returned HTTP 409");
        assert_eq!(read(text("head")), RANGE_HEAD);
        assert_eq!(read(text("missing")), "Some sync data is missing, so this Mac can’t finish yet. Try again later.");
    }

    #[test]
    fn ranges_stop_at_the_signed_head_and_reject_missing_or_repeated_entries() {
        let read = |seqs: &[u64], end, after| {
            let relay = Bulk {
                status: 200,
                body: encode(&array([array(seqs.iter().map(|&seq| array([uint(seq), bytes([7])]))), Value::Null])),
                requests: Cell::new(0),
            };
            let head = Head { dot: Dot { epoch: 1, device: [4; 32], seq: end }, digest: [5; 32] };
            Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32]))
                .unwrap().log_range(head, after, 1, &[4; 32])
        };
        assert!(read(&[], 5, 5).unwrap().entries.is_empty());
        assert_eq!(read(&[4, 5], 6, 3).unwrap().entries, [vec![7], vec![7]]);
        for seqs in [&[][..], &[3], &[5], &[4, 4], &[4, 6], &[4, 5, 6]] {
            assert!(read(seqs, 5, 3).is_err());
        }
        assert!(read(&(1..=257).collect::<Vec<_>>(), 257, 0).is_err());
    }

    #[test]
    fn capacity_requires_complete_and_bounded_counters() {
        let read = |fields: &[u64]| {
            let relay = Bulk {
                status: 200,
                body: encode(&array(fields.iter().copied().map(uint))),
                requests: Cell::new(0),
            };
            Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32]))
                .unwrap().limits(1, 1, &[4; 32])
        };
        let mut fields = [0, 0, 75_000, 168 * LOG_LIMIT as u64, 0, 0, 0, 0, 86400];
        let limits = read(&fields).unwrap();
        assert_eq!(limits.logs, 75_000);
        assert_eq!(limits.bytes, 168 * LOG_LIMIT as u64);
        assert_eq!(limits.available, 0);
        assert!(read(&fields[..6]).is_err());
        for index in 2..=7 {
            let saved = fields[index];
            fields[index] = u64::MAX;
            assert!(read(&fields).is_err());
            fields[index] = saved;
        }
    }

    #[test]
    fn daily_quota_boundary() {
        let relay = Bulk {
            status: 200,
            body: encode(&array([0, 0, 0, 0, 0, 0, 49992, 0, 86400].map(uint))),
            requests: Cell::new(0),
        };
        let client = Client::new(
            &relay,
            loopback(),
            [1; 16],
            [2; 16],
            Zeroizing::new([3; 32]),
        )
        .unwrap();
        assert_eq!(client.limits(1, 1, &[4; 32]).unwrap().daily_reset(9), Some(DailyLimit { reset: Some(86400) }));
        assert_eq!(client.limits(1, 1, &[4; 32]).unwrap().daily_reset(8), None);
        let mut fields = [0, 0, 0, 0, 0, 0, 49999, 0, 0].map(uint);
        fields[8] = Value::Null;
        let relay = Bulk { body: encode(&array(fields)), ..relay };
        let client = Client::new(&relay, loopback(), [1; 16], [2; 16], Zeroizing::new([3; 32])).unwrap();
        assert_eq!(client.limits(1, 1, &[4; 32]).unwrap().daily_reset(9), Some(DailyLimit { reset: None }));
    }

    #[test]
    fn split_oversized_reads_and_reject_reordered_or_incomplete_results() {
        let pair = |i| array([bytes([i; 32]), bytes([i])]);
        let run = |status, body| {
            let relay = Bulk {
                status,
                body: encode(&body),
                requests: Cell::new(0),
            };
            let client = Client::new(
                &relay,
                loopback(),
                [1; 16],
                [2; 16],
                Zeroizing::new([3; 32]),
            )
            .unwrap();
            let result = client.bodies(1, &[[1; 32], [2; 32]], 1, &[4; 32]);
            (result, relay.requests.get())
        };
        let (result, requests) = run(413, array([]));
        assert_eq!(requests, 3);
        assert_eq!(result.unwrap(), [vec![1], vec![2]]);
        assert!(run(200, array([pair(2), pair(1)])).0.is_err());
        assert!(run(200, array([pair(1)])).0.is_err());
        assert!(run(200, array([pair(1), pair(1)])).0.is_err());
        assert_eq!(
            run(404, array([])).0.unwrap_err().0,
            "Some sync data is missing, so this Mac can’t finish yet. Try again later."
        );
    }
}
