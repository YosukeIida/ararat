#[path = "sync_support/http_origin.rs"]
mod http_origin;
use http_origin::loopback;
mod sync_support;

use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Arc,
};

use ararat_core::{
    storage::{Store, StoreError},
    sync::{
        catchup::CatchUp,
        crypto::{Epoch, derive, digest, public_key, sign, verify},
        membership::{
            AdmissionTarget, DeviceKeys, EpochSecrets, Proposal, RecoveryRotation,
            RecoverySelection,
        },
        pairing::{Joiner, Sponsor},
        snapshot::{self, Snapshot},
        transport::{Client as SyncClient, Request, Response, Transport},
        wire::*,
    },
};
use zeroize::Zeroizing;

use sync_support::{
    opaque_peer::{OpaqueJoiner, OpaqueSponsor},
    *,
};

const OPERATOR: [u8; 32] = [66; 32];
const RECOVERY: [u8; 32] = [47; 32];
const STAGING_ORIGIN: &str = "https://ararat-sync-staging.invalid";

const REHEARSAL: &str = "https://ararat-sync-rehearsal.invalid";

fn rehearsal_origin() -> &'static str {
    match std::env::var("ARARAT_SYNC_SCENARIO").as_deref() {
        Ok("rehearsal-local") => loopback(),
        Ok("rehearsal") => REHEARSAL,
        _ => panic!("Use scripts/rehearsal.mjs"),
    }
}

fn rehearsal_generation() -> [u8; 16] {
    unhex(&std::env::var("REHEARSAL_HEX").unwrap()).unwrap()
}

struct CurlTransport<'a>(&'a str);

impl Transport for CurlTransport<'_> {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        let route = request.url.strip_prefix(self.0).unwrap();
        let headers: Vec<_> = request
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.clone()))
            .collect();
        let (status, body) = http(route, request.method.as_str(), &headers, &request.body);
        assert!(body.len() <= request.response_limit);
        Ok(Response { status, body })
    }
}

fn tuple<const N: usize>(value: &Value) -> &[Value; N] {
    value.as_array().unwrap().as_slice().try_into().unwrap()
}

fn base64url(input: &[u8]) -> String {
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

fn http(route: &str, method: &str, headers: &[(&str, String)], body: &[u8]) -> (u16, Vec<u8>) {
    let origin = if std::env::var("ARARAT_SYNC_SCENARIO").as_deref() == Ok("staging") {
        "http://127.0.0.1:8787"
    } else {
        loopback()
    };
    http_at(origin, route, method, headers, body)
}

fn http_at(origin: &str, route: &str, method: &str, headers: &[(&str, String)], body: &[u8]) -> (u16, Vec<u8>) {
    assert!(route.starts_with('/'));
    let mut command = Command::new("curl");
    let rehearsal = matches!(std::env::var("ARARAT_SYNC_SCENARIO").as_deref(), Ok("rehearsal" | "rehearsal-local"));
    let mut parts = route.split('?').next().unwrap().rsplit('/');
    let last = parts.next().unwrap();
    let kind = if last.len() >= 22 { parts.next().unwrap_or("unknown") } else { last };
    let timestamp = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    command.args([
        "--disable",
        "--silent",
        "--show-error",
        "--noproxy",
        "*",
        "--proto",
        "=http",
        "--max-time",
        "10",
        "--request",
        method,
        "--write-out",
        if rehearsal { "\n%header{cf-ray}\n%{http_code}" } else { "%{http_code}" },
        "--url",
        &format!("{origin}{route}"),
    ]);
    for (key, value) in headers {
        command.args(["--header", &format!("{key}: {value}")]);
    }
    if method != "GET" {
        command.args([
            "--header",
            "Content-Type: application/cbor",
            "--data-binary",
            "@-",
        ]);
    }
    let mut process = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = process.stdin.take().unwrap().write_all(body);
    let mut output = process.wait_with_output().unwrap();
    if !output.status.success() || sent.is_err() {
        let reason = String::from_utf8_lossy(&output.stderr);
        eprintln!("unix_ms={} {method} {kind} connection={} reason={reason:?} write={sent:?}", timestamp(), output.status);
        assert!(rehearsal, "curl failed");
        return (0, Vec::new());
    }
    let status = output.stdout.split_off(output.stdout.len() - 3);
    if rehearsal {
        assert_eq!(output.stdout.pop(), Some(b'\n'));
        let at = output.stdout.iter().rposition(|&b| b == b'\n').unwrap();
        let ray = output.stdout.split_off(at);
        if status[0] == b'5' || status == b"408" {
            eprintln!("unix_ms={} {method} {kind} HTTP {} cf-ray={:?} body_hex={}",
                timestamp(), String::from_utf8_lossy(&status), String::from_utf8_lossy(&ray[1..]), hex(&output.stdout));
        }
    }
    (
        std::str::from_utf8(&status).unwrap().parse().unwrap(),
        output.stdout,
    )
}

struct Client {
    origin: &'static str,
    timestamp: u64,
    relay_seed: Zeroizing<[u8; 32]>,
}

impl Client {
    fn request(
        &self,
        method: &str,
        target: &str,
        body: &[u8],
        epoch: Option<u64>,
        ticket: u8,
        read: bool,
    ) -> (u16, Vec<u8>) {
        let device = device(&A);
        let nonce = [ticket; 16];
        let statement = |role| {
            array([
                text("ararat-sync/v1/request"),
                text(role),
                text(method),
                text(self.origin),
                text(target),
                bytes(device),
                epoch.map_or(Value::Null, uint),
                uint(self.timestamp),
                bytes(nonce),
                bytes(digest(body)),
            ])
        };
        let mut headers = vec![
            ("Ararat-Auth-Device", base64url(&device)),
            ("Ararat-Auth-Time", self.timestamp.to_string()),
            ("Ararat-Auth-Nonce", base64url(&nonce)),
            (
                "Ararat-Auth-Device-Proof",
                base64url(&sign(&A, &statement("device"))),
            ),
        ];
        if read {
            headers.push((
                "Ararat-Auth-Epoch-Proof",
                base64url(&sign(&self.relay_seed, &statement("epoch-read"))),
            ));
        }
        http(target, method, &headers, body)
    }
}

fn signed_roster(statement: Value, signer: &Value) -> Vec<u8> {
    let signature = sign(
        &A,
        &array([
            text("ararat-sync/v1/roster"),
            statement.clone(),
            signer.clone(),
        ]),
    );
    encode(&array([statement, signer.clone(), bytes(signature)]))
}

fn genesis(
    origin: &str,
    generation: Group,
    operator: &[u8; 32],
    snapshot: &Snapshot,
    original: &[u8],
) -> (Vec<u8>, Vec<u8>) {
    let original = decode(original, 4096).unwrap();
    let [statement, signer, _] = tuple(&original);
    let mut statement = statement.as_array().unwrap().clone();
    statement[2] = bytes(generation);
    let recovery = |purpose| recovery_key(&RECOVERY, purpose);
    let capsule = capsule(CAPSULE, &RECOVERY, &CONTENT, GROUP, public_key(&A));
    statement[8] = bytes(*recovery("locator"));
    statement[10] = bytes(public_key(&recovery("read")));
    statement[11] = bytes(public_key(&recovery("admit")));
    statement[12] = bytes(digest(&capsule));
    let roster = signed_roster(array(statement), signer);
    let scope = [
        text(origin),
        bytes(generation),
        bytes(GROUP),
        bytes(digest(&roster)),
    ];
    let signature = sign(
        operator,
        &array(std::iter::once(text("ararat-sync/v1/provision")).chain(scope.clone())),
    );
    let provision = array(scope.into_iter().chain([bytes(signature)]));
    let request = encode(&array([
        bytes(&roster),
        provision,
        bytes(&snapshot.manifest),
        bytes(&snapshot.chunks[0]),
        bytes(capsule),
    ]));
    (roster, request)
}

fn peer_epoch(genesis: Vec<u8>, add_template: &[u8], generation: Group) -> Arc<Epoch> {
    let entry = decode(&genesis, 4096).unwrap();
    let [initial, _, _] = tuple(&entry);
    let initial = initial.as_array().unwrap();
    let template = decode(add_template, 4096).unwrap();
    let [statement, signer, _] = tuple(&template);
    let mut statement = statement.as_array().unwrap().clone();
    statement[2] = bytes(generation);
    let prior = bytes(digest(&genesis));
    statement[5] = prior.clone();
    statement[8..13].clone_from_slice(&initial[8..13]);
    let [candidate, rendezvous, _] = tuple(&statement[15]);
    let members = statement[7].as_array().unwrap();
    let [_, sign_key, seal_key] = members
        .iter()
        .map(tuple)
        .find(|[id, _, _]| id == candidate)
        .unwrap();
    let proof = sign(
        &B,
        &array([
            text("ararat-sync/v1/admit"),
            bytes(GROUP),
            prior,
            uint(2),
            rendezvous.clone(),
            candidate.clone(),
            sign_key.clone(),
            seal_key.clone(),
        ]),
    );
    statement[15] = array([candidate.clone(), rendezvous.clone(), bytes(proof)]);
    let add = signed_roster(array(statement), signer);
    Arc::new(
        Epoch::verify_roster(&[genesis, add], GROUP, generation, public_key(&A), &CONTENT).unwrap(),
    )
}

struct Mailbox<'a> {
    sponsor: &'a SyncClient<'a>,
    newcomer: SyncClient<'a>,
    rendezvous: Group,
    slot: Group,
    sign: Device,
    expires: u64,
    now: u64,
}

impl<'a> Mailbox<'a> {
    fn open(
        sponsor: &'a SyncClient<'a>,
        transport: &'a CurlTransport<'a>,
        rendezvous: Group,
    ) -> Self {
        let keys = DeviceKeys::generate().unwrap();
        let sign = keys.candidate().unwrap().sign;
        let newcomer =
            SyncClient::new(transport, loopback(), [0; 16], GENERATION, keys.signing).unwrap();
        sponsor.create_pair(rendezvous, 0).unwrap();
        let (slot, expires) = newcomer.reserve_pair(rendezvous, sign).unwrap();
        Self {
            sponsor,
            newcomer,
            rendezvous,
            slot,
            sign,
            expires,
            now: expires - 300,
        }
    }

    fn deliver_ke1(&self, ke1: &[u8]) -> Vec<u8> {
        let payload = encode(&array([bytes(self.sign), bytes(ke1)]));
        self.newcomer
            .send_pair(self.rendezvous, Some(self.slot), 1, &payload, 0)
            .unwrap();
        let received = self
            .sponsor
            .poll_pair(self.rendezvous, None, 1, 0)
            .unwrap()
            .unwrap();
        let received = decode(&received, 4096).unwrap();
        let [_, ke1] = tuple(&received);
        ke1.as_bytes().unwrap().clone()
    }

    fn deliver_ke2(&self, ke2: &[u8]) -> Vec<u8> {
        self.sponsor
            .send_pair(self.rendezvous, None, 1, ke2, 0)
            .unwrap();
        self.newcomer
            .poll_pair(self.rendezvous, Some(self.slot), 1, 0)
            .unwrap()
            .unwrap()
    }

    fn assert_handshake_stopped(&self) {
        assert_eq!(
            self.sponsor.poll_pair(self.rendezvous, None, 2, 0).unwrap(),
            None
        );
    }
}

#[track_caller]
fn successful(response: (u16, Vec<u8>)) -> Vec<u8> {
    assert_eq!(response.0, 200, "relay error {}", hex(&response.1));
    response.1
}

#[test]
#[ignore = "npm test in server starts the local Worker and runs this test"]
fn signed_edit_survives_lost_ack_and_replays_into_a_separate_sqlite_store() {
    let (origin, expected_generation, operator) =
        match std::env::var("ARARAT_SYNC_SCENARIO").as_deref() {
            Ok("local") => (loopback(), GENERATION, OPERATOR),
            Ok("rehearsal" | "rehearsal-local") => (rehearsal_origin(), rehearsal_generation(), OPERATOR),
            Ok("staging") => (STAGING_ORIGIN, [44; 16], [67; 32]),
            _ => panic!("Run the local or staging script in server/"),
        };
    let local = std::env::var("ARARAT_SYNC_SCENARIO").unwrap() == "local";
    if local {
        SyncClient::new(
            &CurlTransport(STAGING_ORIGIN),
            STAGING_ORIGIN,
            GROUP,
            expected_generation,
            Zeroizing::new(A),
        )
        .unwrap()
        .time()
        .unwrap();
    }
    let time = successful(http("/v1/time", "GET", &[], &[]));
    let time = decode(&time, 1024).unwrap();
    let [timestamp, generation] = tuple(&time);
    assert_eq!(
        generation.as_bytes().unwrap().as_slice(),
        expected_generation
    );
    let client = Client {
        origin,
        timestamp: u64::try_from(timestamp.as_integer().unwrap()).unwrap(),
        relay_seed: derive(
            &CONTENT,
            b"ararat-sync/v1/epoch",
            array([text("relay"), bytes(GROUP), uint(1)]),
        ),
    };

    let (_, _, snapshot, lineage) = fixture();
    let (roster, request) = genesis(
        client.origin,
        expected_generation,
        &operator,
        &snapshot,
        &lineage[0],
    );
    let create = client.request("POST", "/v1/groups", &request, None, 1, false);
    assert_eq!(
        successful(create),
        encode(&array([bytes(GROUP), bytes(digest(&roster))]))
    );
    assert_eq!(
        client
            .request("POST", "/v1/groups", &request, None, 2, false)
            .0,
        409
    );

    let group = format!("/v1/groups/{}", base64url(&GROUP));
    let base = format!("{group}/epochs/1");
    let bootstrap = successful(client.request(
        "GET",
        &format!("{group}/bootstrap?after=0"),
        &[],
        None,
        3,
        false,
    ));
    let bootstrap = decode(&bootstrap, 4096).unwrap();
    let [epoch_number, tip, revisions, own_box, _] = tuple(&bootstrap);
    assert_eq!(
        u64::try_from(epoch_number.as_integer().unwrap()).unwrap(),
        1
    );
    assert_eq!(tip.as_bytes().unwrap().as_slice(), digest(&roster));
    assert!(own_box.is_null());
    let [entry] = tuple(revisions);
    assert_eq!(entry.as_bytes().unwrap().as_slice(), roster);
    let epoch = Arc::new(
        Epoch::verify_roster(
            std::slice::from_ref(&roster),
            GROUP,
            expected_generation,
            public_key(&A),
            &CONTENT,
        )
        .unwrap(),
    );
    let manifest = successful(client.request(
        "GET",
        &format!("{base}/snapshots/{}", base64url(&epoch.base())),
        &[],
        Some(1),
        4,
        true,
    ));
    let chunk = decode(&snapshot.chunks[0], 4096).unwrap();
    let [header, _, _, _] = tuple(&chunk);
    let name = Header::parse(header).unwrap().name;
    let inline = successful(client.request(
        "GET",
        &format!("{base}/blobs/{}", base64url(&name)),
        &[],
        Some(1),
        5,
        true,
    ));
    let genesis = snapshot::verify(
        &epoch,
        &Snapshot {
            manifest,
            chunks: vec![inline],
        },
        0,
    )
    .unwrap();
    let path_a = temporary("http-a");
    let path_b = temporary("http-b");
    let (origin, mut workspace) = store(&path_a, &A, &epoch, &genesis, "Default");
    let peer_epoch = peer_epoch(roster, &lineage[1], expected_generation);
    let (peer, _) = store(
        &path_b,
        &B,
        &peer_epoch,
        &genesis,
        "Other profile directory",
    );

    let stream = format!(
        "{base}/blobs?device={}&after=0&limit=8",
        base64url(&device(&A))
    );
    let empty = successful(client.request("GET", &stream, &[], Some(1), 6, true));
    assert_eq!(
        empty,
        encode(&array([
            array([uint(0), Value::Null, Value::Null]),
            array([])
        ]))
    );
    assert_eq!(
        client.request("GET", &stream, &[], Some(1), 7, false).0,
        401
    );

    origin
        .write_confirmed(
            workspace
                .create_space("owner", "Through the relay", "relay-space")
                .unwrap(),
        )
        .unwrap();
    let millis = client.timestamp * 1000;
    let sent = origin
        .seal_sync(epoch.clone(), Zeroizing::new(A), millis)
        .unwrap()
        .unwrap();
    let blob = format!("{base}/blobs/{}", base64url(&sent.header.name));

    assert_eq!(
        client.request("PUT", &blob, &sent.raw, Some(1), 8, false).0,
        200
    );
    assert_eq!(
        client.request("PUT", &blob, &sent.raw, Some(1), 8, false).0,
        401
    );
    let accepted = successful(client.request("PUT", &blob, &sent.raw, Some(1), 9, false));
    assert_eq!(
        accepted,
        encode(&array([
            uint(1),
            bytes(device(&A)),
            uint(1),
            bytes(sent.chain)
        ]))
    );

    let conflict = seal(&Default::default(), &epoch, &A, Vec::new(), millis);
    assert_eq!(conflict.header.name, sent.header.name);
    assert_ne!(conflict.chain, sent.chain);
    assert_eq!(
        client
            .request("PUT", &blob, &conflict.raw, Some(1), 10, false)
            .0,
        409
    );
    assert_eq!(
        client
            .request("PUT", &blob, &conflict.raw, Some(1), 10, false)
            .0,
        401
    );

    let link = array([uint(1), bytes(sent.header.name), bytes(sent.chain)]);
    let read = successful(client.request("GET", &stream, &[], Some(1), 11, true));
    assert_eq!(read, encode(&array([link.clone(), array([link])])));
    let heads = successful(client.request("GET", &format!("{base}/blobs"), &[], Some(1), 12, true));
    assert_eq!(
        heads,
        encode(&array([
            array([array([
                uint(1),
                bytes(device(&A)),
                uint(1),
                bytes(sent.chain)
            ])]),
            bootstrap.as_array().unwrap()[1].clone(),
            bytes(epoch.base()),
            bytes(epoch.base()),
            array([]),
        ]))
    );
    let downloaded = successful(client.request("GET", &blob, &[], Some(1), 13, true));
    assert_eq!(downloaded, sent.raw);
    let transport = CurlTransport(client.origin);
    let relay_clock = || Ok(client.timestamp);
    let sync = SyncClient::new(
        &transport,
        client.origin,
        GROUP,
        expected_generation,
        Zeroizing::new(A),
    )
    .unwrap()
    .with_relay_clock(&relay_clock);
    assert!(sync.time().unwrap().abs_diff(client.timestamp) < 30);
    let bootstrapped = sync.bootstrap(0, &public_key(&operator)).unwrap();
    assert_eq!(bootstrapped.tip, epoch.roster_tip());
    assert_eq!(bootstrapped.revisions.len(), 1);
    let phrase = EpochSecrets {
        content: Zeroizing::new(CONTENT),
        recovery: Zeroizing::new(RECOVERY),
    }
    .phrase()
    .unwrap();
    let another = EpochSecrets::generate().unwrap().phrase().unwrap();
    assert_eq!(
        sync.lookup_recovery(&another, 0).err().unwrap().0,
        "Relay returned HTTP 401"
    );
    let recovery = sync.lookup_recovery(&phrase, 0).unwrap();
    assert_eq!(recovery.claimed_revision, 1);
    assert_eq!(recovery.tip, bootstrapped.tip);
    assert!(
        recovery
            .verify_roster(expected_generation, &bootstrapped.revisions)
            .is_ok()
    );
    origin.sync_mark_sent(sent.header.name).unwrap();
    sync.append(&sent, 0).unwrap();
    if local {
        let head = sync.heads(1, 0, &client.relay_seed).unwrap().heads[0];
        let logs = sync.log_range(head, 0, 0, &client.relay_seed).unwrap();
        assert_eq!(logs.entries, [sent.raw.clone()]);
        let proofs = sync.proof_range(head, 0, 0, &client.relay_seed).unwrap();
        assert_eq!(digest(&proofs.entries[0]), head.digest);
        assert!(proofs.exclusion.is_none());
    }
    let staged = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &client.relay_seed,
        relay_millis: millis,
        recovery_approval: None,
    }
    .fetch(&sync, origin.independent_pins().unwrap().unwrap(), true)
    .unwrap();
    origin.install_sync(epoch, staged, millis).unwrap();
    assert_eq!(origin.sync_pending().unwrap().sealed, 0);
    if local {
        let operator_key = public_key(&operator);
        let unchanged = || {
            let after = sync.bootstrap(0, &operator_key).unwrap();
            assert_eq!((after.tip, after.revisions.len()), (bootstrapped.tip, 1));
        };

        let (mut sponsor, code) = Sponsor::create(client.timestamp).unwrap();
        let mailbox = Mailbox::open(&sync, &transport, sponsor.id());
        let (old, ke1) = OpaqueJoiner::start(OLD_PAIR, sponsor.id(), &code);
        let ke2 = sponsor
            .start(&mailbox.deliver_ke1(&ke1), mailbox.sign, mailbox.now)
            .unwrap();
        assert!(old.finish(&mailbox.deliver_ke2(&ke2)).is_none());
        mailbox.assert_handshake_stopped();
        unchanged();

        let rendezvous = [93; 16];
        let mailbox = Mailbox::open(&sync, &transport, rendezvous);
        let code = Zeroizing::new("01234567".to_string());
        let (joiner, ke1) =
            Joiner::start(rendezvous, code.clone(), mailbox.expires, mailbox.now).unwrap();
        let (_, ke2) =
            OpaqueSponsor::start(OLD_PAIR, rendezvous, &code, &mailbox.deliver_ke1(&ke1));
        assert!(
            joiner
                .finish(&mailbox.deliver_ke2(&ke2), mailbox.now)
                .is_err()
        );
        mailbox.assert_handshake_stopped();
        unchanged();

        let (mut sponsor, code) = Sponsor::create(client.timestamp).unwrap();
        let mailbox = Mailbox::open(&sync, &transport, sponsor.id());
        let (joiner, ke1) =
            Joiner::start(sponsor.id(), code, mailbox.expires, mailbox.now).unwrap();
        let ke2 = sponsor
            .start(&mailbox.deliver_ke1(&ke1), mailbox.sign, mailbox.now)
            .unwrap();
        let (_, ke3) = joiner
            .finish(&mailbox.deliver_ke2(&ke2), mailbox.now)
            .unwrap();
        assert!(sponsor.finish(&ke3, mailbox.now).is_ok());

        let keys = DeviceKeys::generate().unwrap();
        let joiner = SyncClient::new(
            &transport,
            client.origin,
            GROUP,
            expected_generation,
            keys.signing.clone(),
        )
        .unwrap()
        .with_relay_clock(&relay_clock);
        let prepared = joiner
            .begin_recovery(&recovery, keys.candidate().unwrap(), &operator_key, 0)
            .unwrap();
        let admission = keys
            .admit(&AdmissionTarget::current(&prepared), None)
            .unwrap();
        let proposal = Proposal::add(&prepared, &recovery.secrets, admission, None).unwrap();
        let (revision, tip) = joiner.submit_recovery(&recovery, &proposal, 0).unwrap();
        assert_eq!(revision, 2);
        let admitted = joiner.bootstrap(0, &operator_key).unwrap();
        assert_eq!(admitted.tip, tip);
        assert_eq!(admitted.revisions.len(), 2);
        let registered = Epoch::verify_roster(
            &admitted.revisions,
            GROUP,
            expected_generation,
            public_key(&A),
            &CONTENT,
        )
        .unwrap();
        assert_eq!(registered.roster_tip(), tip);
        assert_eq!(
            joiner
                .blob(1, sent.header.name, 0, &client.relay_seed)
                .unwrap(),
            downloaded
        );

        let keys = DeviceKeys::generate().unwrap();
        let recovering = SyncClient::new(
            &transport,
            client.origin,
            GROUP,
            expected_generation,
            keys.signing.clone(),
        )
        .unwrap()
        .with_relay_clock(&relay_clock);
        let offer = recovering.lookup_recovery(&phrase, 0).unwrap();
        let prepared = recovering
            .begin_recovery(&offer, keys.candidate().unwrap(), &operator_key, 0)
            .unwrap();
        let snapshot_id = [92; 16];
        let lease = recovering
            .acquire_recovery_rotation(&offer, snapshot_id, 0)
            .unwrap();
        assert_eq!(lease.heads.len(), 1);
        assert_eq!(lease.heads[0].digest, sent.chain);
        let proposal = Proposal::recover_rotate(RecoveryRotation {
            epoch: &prepared,
            secrets: &offer.secrets,
            candidate: &keys,
            selection: RecoverySelection {
                lost: &[device(&A)],
                keep: &[],
            },
            lease: lease.id,
            snapshot_id,
            cut: &Default::default(),
            frozen: &lease.heads,
            floor: Some(Clock {
                millis,
                counter: 0,
                device: keys.candidate().unwrap().id,
            }),
        })
        .unwrap();
        let (revision, tip) = recovering.submit_recovery(&offer, &proposal, 0).unwrap();
        assert_eq!(revision, 3);
        assert_eq!(recovering.bootstrap(0, &operator_key).unwrap().tip, tip);
        assert!(sync.lookup_recovery(&phrase, 0).is_err());
    }
    peer.receive_sync(peer_epoch, sent.header.name, downloaded, millis)
        .unwrap();
    assert_eq!(peer.sync_pending().unwrap().queued, 0);
    drop(peer);
    let (_, installed) = Store::open(&path_b).unwrap();
    assert!(
        installed
            .spaces
            .iter()
            .any(|space| space.title == "Through the relay")
    );
}

#[test]
fn strict_signature_acceptance_matches_the_worker_cases() {
    let key = public_key(&A);
    let signature = sign(&A, &uint(3));
    assert!(verify(&key, &uint(3), &signature).is_ok());
    assert!(verify(&key, &uint(4), &signature).is_err());
    let mut weak = [0; 32];
    weak[0] = 1;
    assert!(verify(&weak, &uint(3), &signature).is_err());
    let mut weak_r = signature;
    weak_r[..32].copy_from_slice(&weak);
    assert!(verify(&key, &uint(3), &weak_r).is_err());
    let mut bad_s = signature;
    bad_s[32..].fill(255);
    assert!(verify(&key, &uint(3), &bad_s).is_err());
}

#[path = "sync_http/checkpoint.rs"]
mod checkpoint;

#[path = "sync_http/state.rs"]
mod state;
#[path = "sync_http/measure.rs"]
mod measure;
