use super::*;
use ararat_core::model::{ProfileName, Workspace};
use ararat_core::sync::{
    catchup::continuity::{Directory, Map},
    merge::State,
    pins::{PinStorage, StatePin},
    replica::*,
    snapshot::state::*,
};
use rusqlite::Connection;
use std::{
    cell::{Cell, RefCell},
    sync::atomic::Ordering,
};

const NOW: u64 = 1796000000;
fn initial() -> Vec<u8> {
    encode(
        &Manifest {
            scope: array([
                uint(2),
                bytes(GENERATION),
                bytes(GROUP),
                uint(1),
                uint(1),
                bytes([9; 32]),
            ]),
            revision: 1,
            positions: array([]),
            root: state_root(Tree::default().root(), [8; 32], &[]),
            transition: [7; 32],
            parent: None,
            signer: device(&A),
        }
        .sign(&A)
        .unwrap(),
    )
}
fn start(db: &Connection, pins: &MemoryPins, key: Digest) {
    install_floor(db, pins, key, 0);
}
fn install_floor(db: &Connection, pins: &MemoryPins, key: Digest, floor: u64) {
    install_members(db, pins, key, floor, &[A, B]);
}
fn install_members(db: &Connection, pins: &MemoryPins, key: Digest, floor: u64, members: &[Digest]) {
    use ararat_core::sync::catchup::continuity::{HeadCut, Source, verify};
    let directory = Directory {
        base: [8; 32],
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &initial(),
        members.iter().enumerate().map(|(i, k)| (public_key(k), [i as u8 + 1; 16])).collect(),
        &directory,
        device(&key),
    )
    .unwrap();
    let pin = verify(
        &pin,
        &directory,
        Source::Pinned(Map {
            items: Default::default(),
            bitmap: vec![],
        }),
        &[],
        HeadCut {
            revision: 1,
            hash: pin.hash(),
            floor,
        },
    )
    .unwrap()
    .pin;
    Replica::install(
        db,
        pins,
        pin,
        directory,
        Map {
            items: Default::default(),
            bitmap: vec![],
        },
        State::default(),
    )
    .unwrap();
}
fn edit(id: &str) -> Operation {
    Operation {
        key: Key::v1("future", id),
        verb: Verb::Put,
        body: Some(b"true".to_vec()),
    }
}
#[test]
fn interrupted_activation_and_restored_writer() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let old = pins.read().unwrap();
    pins.fail_after_write.store(true, Ordering::SeqCst);
    assert!(
        Replica::open(&db, &pins)
            .unwrap()
            .queue(vec![edit("one")], vec![])
            .is_err()
    );
    assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 1);
    *pins.slot.lock().unwrap() = old;
    assert!(Replica::open(&db, &pins).is_err());
}

#[derive(Default)]
struct Relay {
    live: Option<&'static str>,
    drop_commit: Cell<bool>,
    request_errors: Cell<usize>,
    trip: Cell<Option<(&'static str, &'static str)>>,
    held: RefCell<Option<Request>>,
    release: Cell<&'static str>,
    deliver: Cell<u16>,
    uploaded: Cell<u64>,
    rotation: RefCell<Vec<(String, Vec<u8>, String)>>,
    switch_status: Cell<u16>,
    relay_time: Cell<u64>,
    fault: Cell<&'static str>,
    attempts: RefCell<Vec<Vec<u8>>>,
}
impl Transport for Relay {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if let Some(origin) = self.live {
            let route = r.url.strip_prefix(origin).unwrap();
            let action = route.rsplit('/').next().unwrap();
            if matches!(action, "upload" | "switch") {
                self.rotation.borrow_mut().push((action.into(), r.body.clone(), String::new()));
            }
            let commit = action == "commit";
            let result = CurlTransport(origin).execute(r)?;
            if commit && result.status == 200 && self.drop_commit.replace(false) {
                return Err(StoreError::network());
            }
            if matches!(result.status, 0 | 408 | 500 | 502 | 503 | 504) {
                self.request_errors.set(self.request_errors.get() + 1);
                return Err(StoreError::network());
            }
            return Ok(result);
        }
        let path = r.url.strip_prefix(loopback()).unwrap();
        if path == "/v1/time" {
            let mut request = r;
            request.headers.push((
                "X-Test-Clock".into(),
                (self.relay_time.get() * 1000).to_string(),
            ));
            return CurlTransport(loopback()).execute(request);
        }
        assert!(path.starts_with("/v2/"));
        let action = path.rsplit('/').next().unwrap();
        if matches!(action, "freeze" | "upload" | "renew" | "switch" | "abort") {
            let proof = r.headers.iter().find(|(k,_)| k == "Ararat-Auth-Device-Proof").unwrap();
            self.rotation.borrow_mut().push((action.into(),r.body.clone(),proof.1.clone()));
        }
        if (self.release.get() == action || self.release.get() == "any") && action != "switch" {
            if let Some(held) = self.held.borrow_mut().take() {
                self.deliver.set(CurlTransport(loopback()).execute(held)?.status);
            }
        }
        if let Some((target, mode)) = self.trip.get() && target == action {
            self.trip.set(None);
            match mode {
                "drop" => return Err(StoreError::new("request lost".into())),
                "lose" => { CurlTransport(loopback()).execute(r)?; return Err(StoreError::new("reply lost".into())); }
                "hold" => { *self.held.borrow_mut() = Some(r); return Err(StoreError::new("request timed out".into())); }
                "401_twice" => {
                    self.trip.set(Some((target, "401")));
                    return Ok(Response { status: 401, body: vec![] });
                }
                "401" => return Ok(Response { status: 401, body: vec![] }),
                "daily" => return Ok(Response { status: 507, body: encode(&array([uint(507), uint(300)])) }),
                "507" => return Ok(Response { status: 507, body: vec![] }),
                "429" => return Ok(Response { status: 429, body: vec![] }),
                "403" => return Ok(Response { status: 403, body: vec![] }),
                _ => unreachable!(),
            }
        }
        if action == "upload" {
            let value = decode(&r.body, LOG_LIMIT).unwrap();
            let chunk = tuple::<3>(&value)[2].as_bytes().unwrap();
            self.uploaded.set(self.uploaded.get() + chunk.len() as u64);
        }
        let fault = self.fault.get();
        if action == "switch" && matches!(fault, "before_switch" | "conflict") {
            self.fault.set("");
            if fault == "conflict" {
                return Ok(Response {status:409,body:vec![]});
            }
            return Err(StoreError::new("request lost".into()));
        }
        if action == "upload" && fault == "full" {
            self.fault.set("");
            return Ok(Response {status:507,body:vec![]});
        }
        if action == "commit" {
            self.attempts.borrow_mut().push(r.body.clone());
        }
        if fault == action || action == "commit" && fault == "drop" {
            self.fault.set("");
            if fault == "drop" {
                return Err(StoreError::new("request lost".into()));
            }
        }
        if action == "commit" && fault == "archive_limit" {
            self.fault.set("");
            let mut request = r;
            request.headers.push(("X-Test-Quota".into(), "1".into()));
            return CurlTransport(loopback()).execute(request);
        }
        if action == "commit" && fault == "quota" {
            self.fault.set("");
            return Ok(Response {
                status: 429,
                body: encode(&array([uint(429), uint(60)])),
            });
        }
        let changed = action == "switch" && fault == "wrong_receipt";
        let lost = fault == action;
        let lose_receipt = fault == "archive_receipt" && action == "commit";
        let switching = action == "switch";
        let result = CurlTransport(loopback()).execute(r)?;
        if switching {
            self.switch_status.set(result.status);
        }
        if changed {
            self.fault.set("");
            return Ok(Response { status: 200, body: encode(&array([uint(3), bytes([0; 32])])) });
        }
        if lose_receipt && result.status == 200 {
            self.fault.set("");
            return Err(StoreError::new("expiry receipt lost".into()));
        }
        if lost {
            if fault == "switch" {
                assert_eq!(result.status, 200);
            }
            return Err(StoreError::new("reply lost".into()));
        }
        Ok(result)
    }
}

struct RotationReply(u16, Value);

impl Transport for RotationReply {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if request.url.ends_with("/v1/time") {
            return Ok(Response {
                status: 200,
                body: encode(&array([uint(100), bytes(GENERATION)])),
            });
        }
        if self.0 == 0 {
            return Err(StoreError::network());
        }
        Ok(Response {
            status: self.0,
            body: encode(&self.1),
        })
    }
}

fn rotation_client(relay: &RotationReply) -> SyncClient<'_> {
    SyncClient::new(relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap()
}

#[test]
fn rotation_preserves_http_status_and_network_errors() {
    let abort = |status| {
        rotation_client(&RotationReply(status, Value::Null)).abort_rotation([1; 16], None, 100)
    };
    for status in [401, 403, 409, 429, 507] {
        assert_eq!(abort(status), Err(StoreError::http(status)));
    }
    assert_eq!(abort(0), Err(StoreError::network()));
}

#[test]
fn rotation_signs_the_device_and_recovery_proofs_in_their_own_domains() {
    use ararat_core::sync::membership::RecoveryOffer;
    use base64ct::{Base64UrlUnpadded, Encoding};

    struct CandidateRelay;
    impl Transport for CandidateRelay {
        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            let path = format!("/v2/groups/{}/abort", base64url(&GROUP));
            assert_eq!(request.url, format!("{}{path}", loopback()));
            let header = |name: &str| &request.headers.iter().find(|(k, _)| k == name).unwrap().1;
            let mut nonce = [0; 16];
            Base64UrlUnpadded::decode(header("Ararat-Auth-Nonce"), &mut nonce).unwrap();
            let proof = |domain, role, seed| {
                let value = array([
                    text(domain),
                    text(role),
                    text("POST"),
                    text(loopback()),
                    text(&path),
                    bytes(device(&A)),
                    Value::Null,
                    uint(NOW),
                    bytes(nonce),
                    bytes(digest(&request.body)),
                ]);
                base64url(&sign(seed, &value))
            };
            assert_eq!(
                header("Ararat-Auth-Device-Proof"),
                &proof("ararat-sync/v2/request", "device", &A)
            );
            assert_eq!(
                header("Ararat-Auth-Recovery-Admit-Proof"),
                &proof(
                    "ararat-sync/v1/request",
                    "recovery-admit",
                    &recovery_key(&RECOVERY, "admit")
                )
            );
            Ok(Response {
                status: 200,
                body: encode(&Value::Null),
            })
        }
    }
    let offer = array([
        bytes(GROUP),
        uint(1),
        bytes([9; 32]),
        bytes(capsule(CAPSULE, &RECOVERY, &CONTENT, GROUP, device(&B))),
        uint(1),
    ]);
    let auth = RecoveryOffer::open(Zeroizing::new(RECOVERY), &encode(&offer))
        .unwrap()
        .authorization();
    let client = SyncClient::new(
        &CandidateRelay,
        loopback(),
        GROUP,
        GENERATION,
        Zeroizing::new(A),
    )
    .unwrap();
    client.abort_rotation([1; 16], Some(&auth), NOW).unwrap();
}

#[test]
fn rotation_rejects_changed_head_and_invalid_stage_receipts() {
    let head = decode(&initial(), LOG_LIMIT).unwrap();
    let hash = hash_value("manifest", &head);
    let freeze = |id: &[u8], expires, expected, tip| {
        let relay = RotationReply(200, array([bytes(id), uint(expires), head.clone()]));
        rotation_client(&relay).freeze_rotation(tip, expected, 5, None, 100)
    };
    let tip = [9; 32];
    let id = [1; 16];
    assert_eq!(freeze(&id, 1900, hash, tip).unwrap().reserved_bytes, 5);
    assert!(freeze(&id, 1900, [0; 32], tip).is_err());
    assert!(freeze(&id, 1900, hash, [0; 32]).is_err());
    assert!(freeze(&id[..15], 1900, hash, tip).is_err());
    assert!(freeze(&id, 100, hash, tip).is_err());
    assert!(freeze(&id, u64::MAX, hash, tip).is_err());
    let renew = |next| {
        rotation_client(&RotationReply(200, array([uint(1900), uint(next)])))
            .renew_rotation_stage(id, None, 100)
    };
    assert_eq!(renew(998).unwrap(), (1900, 998));
    assert!(renew(999).is_err());
    let relay = RotationReply(200, array([bytes([0; 32])]));
    let client = rotation_client(&relay);
    assert!(client.upload_rotation(id, 0, b"abc", None, 100).is_err());
    assert!(client.abort_rotation(id, None, 100).is_err());
}

#[test]
#[ignore]
fn rotation_requests() {
    let seed = array([
        bytes(initial()),
        bytes(public_key(&CONTENT)),
        array([array([bytes(device(&A)), bytes(public_key(&A))])]),
        bytes([8; 32]),
    ]);
    assert_eq!(http("/seed-state", "POST", &[], &encode(&seed)).0, 200);
    let relay = Relay::default();
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let hash = hash_value("manifest", &decode(&initial(), LOG_LIMIT).unwrap());
    let midnight = (NOW / 86400 + 1) * 86400;
    let freeze = |size, t| client.freeze_rotation([9; 32], hash, size, None, t);
    let t = midnight - 60;
    relay.fault.set("freeze");
    assert!(freeze(5, t).is_err());
    let lease = freeze(5, t + 1).unwrap();
    assert_eq!(lease.expires, t + 1800);
    assert_eq!(freeze(5, t + 2).unwrap(), lease);
    assert_eq!(freeze(6, t + 3), Err(StoreError::http(409)));
    let upload = |n, chunk: &[u8], at| client.upload_rotation(lease.id, n, chunk, None, at);
    assert_eq!(upload(1, b"abc", t + 4), Err(StoreError::http(409)));
    relay.fault.set("upload");
    assert!(upload(0, b"abc", t + 5).is_err());
    assert_eq!(
        client
            .renew_rotation_stage(lease.id, None, t + 5)
            .unwrap()
            .1,
        1
    );
    upload(0, b"abc", t + 6).unwrap();
    assert_eq!(upload(0, b"xyz", t + 7), Err(StoreError::http(409)));
    assert_eq!(upload(1, b"def", t + 8), Err(StoreError::http(507)));
    let (expiry, next) = client
        .renew_rotation_stage(lease.id, None, midnight)
        .unwrap();
    assert_eq!((expiry, next), (midnight + 1800, 1));
    upload(next, b"de", lease.expires).unwrap();
    assert_eq!(
        client.renew_rotation_stage(lease.id, None, expiry),
        Err(StoreError::http(409))
    );
    assert_eq!(upload(1, b"de", expiry), Err(StoreError::http(409)));

    let fresh = freeze(5, expiry).unwrap();
    assert_ne!(fresh.id, lease.id);
    client.abort_rotation(fresh.id, None, expiry).unwrap();
    assert_eq!(
        client.renew_rotation_stage(fresh.id, None, expiry),
        Err(StoreError::http(409))
    );
    let restarted = freeze(5, expiry).unwrap();
    assert_ne!(fresh.id, restarted.id);
    client
        .upload_rotation(restarted.id, 0, b"abcde", None, expiry)
        .unwrap();
    client.abort_rotation(restarted.id, None, expiry).unwrap();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mac = Replica::open(&db, &pins).unwrap();
    let payload = mac.rotation_base(&CONTENT, &[77; 32]).unwrap();
    let lease = freeze(payload.size(), expiry).unwrap();
    let base = payload.bind(&lease).unwrap();
    base.upload(&client, &lease, None, expiry).unwrap();
    assert_eq!(client.renew_rotation_stage(lease.id, None, expiry).unwrap().1, 3);
}

#[test]
#[ignore]
fn two_writers() {
    let seed = array([
        bytes(initial()),
        bytes(public_key(&CONTENT)),
        array([A, B].map(|s| array([bytes(device(&s)), bytes(public_key(&s))]))),
        bytes([8; 32]),
    ]);
    assert_eq!(http("/seed-state", "POST", &[], &encode(&seed)).0, 200);
    let relay = Relay::default();
    let (a, b) = (
        Connection::open_in_memory().unwrap(),
        Connection::open_in_memory().unwrap(),
    );
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let run = |db: &Connection, p: &MemoryPins, s, t| {
        Replica::open(db, p)?.sync(&client(s), &CONTENT, &CONTENT, t, 1, &Workspace::default())
    };
    let mut t = NOW;
    for (i, (fault, delay)) in [
        ("slot", 1),
        ("drop", 1),
        ("commit", 1),
        ("commit", 8),
        ("drop", 8),
        ("quota", 61),
    ]
    .into_iter()
    .enumerate()
    {
        let id = i.to_string();
        Replica::open(&a, &pa)
            .unwrap()
            .queue(vec![edit(&id), edit(&format!("other{i}"))], vec![])
            .unwrap();
        relay.fault.set(fault);
        let result = run(&a, &pa, A, t);
        if fault == "quota" {
            assert!(matches!(result.unwrap(), Progress::Wait(_)))
        } else {
            assert!(result.is_err())
        }
        t += delay;
        for _ in 0..5 {
            match run(&a, &pa, A, t).unwrap() {
                Progress::Wait(until) => t = until,
                Progress::Current => break,
                _ => {}
            }
        }
        assert_eq!(Replica::open(&a, &pa).unwrap().pending(), 0);
        assert_eq!(run(&b, &pb, B, t).unwrap(), Progress::Current);
        assert!(
            Replica::open(&b, &pb)
                .unwrap()
                .state()
                .frontiers()
                .contains_key(&edit(&id).key)
        );
        t += 65;
    }
    let attempts = relay.attempts.borrow();
    assert_eq!(attempts[1], attempts[2]);
    assert_eq!(attempts[3], attempts[4]);
    assert_eq!(attempts[5], attempts[6]);
    assert_eq!(attempts[7], attempts[8]);
    assert_ne!(attempts[8], attempts[9]);
    let old = attempts[7].clone();
    drop(attempts);
    assert_eq!(
        client(A)
            .state_request(1, &CONTENT, t, "commit", old)
            .unwrap()
            .status,
        409
    );
    Replica::open(&b, &pb)
        .unwrap()
        .queue(vec![edit("back")], vec![])
        .unwrap();
    assert_eq!(run(&b, &pb, B, t).unwrap(), Progress::Current);
    assert_eq!(run(&a, &pa, A, t).unwrap(), Progress::Current);
    assert_eq!(
        Replica::open(&a, &pa).unwrap().state(),
        Replica::open(&b, &pb).unwrap().state()
    );
    t += 70;
    let (ws, id) = archive_fixture();
    let mut writer = Replica::open(&a, &pa).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    let sync = |db: &Connection, p: &MemoryPins, s, t| {
        Replica::open(db, p)?.sync(&client(s), &CONTENT, &CONTENT, t, 128, &ws)
    };
    assert_eq!(sync(&a, &pa, A, t).unwrap(), Progress::Current);
    assert_eq!(sync(&b, &pb, B, t).unwrap(), Progress::Current);
    let mut reader = Replica::open(&b, &pb).unwrap();
    assert!(reader.workspace(&ws).unwrap().is_archived(&id));
    reader.clear_archive(std::slice::from_ref(&id)).unwrap();
    relay.fault.set("quota");
    assert_eq!(sync(&b, &pb, B, t).unwrap(), Progress::Wait(t + 60));
    relay.fault.set("commit");
    assert!(sync(&b, &pb, B, t + 61).is_err());
    assert_eq!(sync(&b, &pb, B, t + 68).unwrap(), Progress::Current);
    assert_eq!(sync(&a, &pa, A, t + 68).unwrap(), Progress::Current);
    for (db, p) in [(&a, &pa), (&b, &pb)] {
        let replica = Replica::open(db, p).unwrap();
        assert_eq!(replica.pending(), 0);
        assert!(!replica.workspace(&ws).unwrap().items.contains_key(&id));
    }
    let mut live = ws.clone();
    live.create_tab("w", "https://expiry.test").unwrap();
    let tab = live.selected("w").unwrap().to_owned();
    let mut closed = live.clone();
    closed.archive_item(&tab).unwrap();
    let mut writer = Replica::open(&a, &pa).unwrap();
    writer.queue_workspace(&ws, &live).unwrap();
    writer.queue_workspace(&live, &closed).unwrap();
    t += 140;
    assert_eq!(sync(&a, &pa, A, t).unwrap(), Progress::Current);
    t += 365 * 86400;
    relay.relay_time.set(t);
    relay.fault.set("archive_limit");
    let midnight = (t / 86400 + 1) * 86400;
    assert_eq!(sync(&b, &pb, B, t).unwrap(), Progress::Current);
    let waiting = Replica::open(&b, &pb).unwrap();
    assert_eq!(waiting.archive_retention(&ws, t * 1000).unwrap().overdue, 1);
    assert_eq!(sync(&b, &pb, B, midnight - 1).unwrap(), Progress::Current);
    t = midnight;
    relay.relay_time.set(t);
    relay.fault.set("archive_receipt");
    assert!(sync(&b, &pb, B, t).is_err());
    assert_eq!(sync(&b, &pb, B, t + 1).unwrap(), Progress::Current);
    assert_eq!(sync(&a, &pa, A, t + 1).unwrap(), Progress::Current);
    for (db, p) in [(&a, &pa), (&b, &pb)] {
        let replica = Replica::open(db, p).unwrap();
        assert!(!replica.workspace(&closed).unwrap().items.contains_key(&tab));
        assert_eq!(replica.archive_removals().unwrap(), 1);
    }
}

#[derive(Default)]
struct Crash {
    pins: MemoryPins,
    before: std::sync::atomic::AtomicBool,
}
impl PinStorage for Crash {
    fn allocate_profiles(&self, count: u64, _: Vec<String>, existing: Vec<String>) -> Result<Vec<String>, StoreError> {
        assert_eq!(count, 1);
        assert!(existing.is_empty());
        Ok(vec!["Sync-Remote".into()])
    }
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.pins.read()
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<(), StoreError> {
        if self.before.swap(false, Ordering::SeqCst) {
            return Err(StoreError::new("before Keychain".into()));
        }
        self.pins.compare_and_set(old, new)
    }
}
#[test]
fn clear_archive_keeps_only_confirmed_ids_across_both_crashes() {
    let dir = tempfile::tempdir().unwrap();
    let open = || Connection::open(dir.path().join("store")).unwrap();
    let pins = Crash::default();
    start(&open(), &pins.pins, A);
    pins.before.store(true, Ordering::SeqCst);
    let ids: Vec<_> = (0..65).map(|i| i.to_string()).collect();
    assert!(
        Replica::open(&open(), &pins)
            .unwrap()
            .clear_archive(&ids)
            .is_err()
    );
    assert_eq!(Replica::open(&open(), &pins).unwrap().pending(), 1);
    pins.pins.fail_after_write.store(true, Ordering::SeqCst);
    assert!(
        Replica::open(&open(), &pins)
            .unwrap()
            .queue(vec![edit("later")], vec![])
            .is_err()
    );
    assert_eq!(Replica::open(&open(), &pins).unwrap().pending(), 2);
}
struct Script(
    RefCell<std::collections::VecDeque<Response>>,
    RefCell<Vec<Value>>,
);
impl Transport for Script {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        assert!(r.url.ends_with("/page"));
        self.1.borrow_mut().push(decode(&r.body, 512).unwrap());
        Ok(self.0.borrow_mut().pop_front().unwrap())
    }
}
fn page(rev: u64, base: u8) -> Response {
    let head = array([
        array([
            uint(2),
            uint(rev),
            array([]),
            Value::Null,
            Value::Null,
            Value::Null,
            Value::Null,
        ]),
        Value::Null,
    ]);
    Response {
        status: 200,
        body: encode(&array([
            head,
            array([array([uint(rev), bytes([0])])]),
            array([]),
            array([bytes([base; 32]), uint(rev), uint(1), bytes([255; 32])]),
            Value::Bool(false),
            Value::Null,
        ])),
    }
}
fn retry(status: u16, delay: Value) -> Response {
    Response {
        status,
        body: encode(&array([uint(status.into()), delay])),
    }
}
#[test]
fn cursor_survives_quota_one_freeze_under_churn_and_restart_on_base_change() {
    let relay = Script(
        RefCell::new(
            [
                page(2, 8),
                retry(429, uint(70)),
                page(3, 8),
                page(4, 8),
                retry(409, uint(3)),
                page(5, 8),
                page(6, 8),
                retry(409, Value::Null),
                page(7, 7),
            ]
            .into(),
        ),
        RefCell::default(),
    );
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let run = |t| {
        Replica::open(&db, &pins)
            .unwrap()
            .sync(&client, &CONTENT, &CONTENT, t, 1, &Workspace::default())
            .unwrap()
    };
    assert_eq!(run(NOW), Progress::Wait(NOW + 70));
    assert_eq!(run(NOW + 69), Progress::Wait(NOW + 70));
    let Progress::Wait(t) = run(NOW + 70) else {
        panic!()
    };
    assert!((NOW + 73..=NOW + 75).contains(&t));
    assert_eq!(run(t), Progress::NewBase);
    let requests = relay.1.borrow();
    assert_eq!(requests[1], requests[2]);
    assert_eq!(requests[4], requests[5]);
    assert_eq!(tuple::<3>(&requests[4])[2], Value::Bool(true));
    assert_eq!(
        requests
            .iter()
            .filter(|v| tuple::<3>(v)[2] == Value::Bool(true))
            .count(),
        2
    );
    assert_eq!(tuple::<3>(requests.last().unwrap())[0], uint(1));
    assert!(Replica::open(&db, &pins).unwrap().needs_fetch(2).unwrap());
}

#[derive(Default)]
struct LocalState {
    interrupt_commit: Cell<bool>,
    busy_ack_after: Cell<Option<usize>>,
    lose_commit_reply: Cell<bool>,
    expiry_refusal: Cell<Option<Value>>,
    time_reads: Cell<u32>,
    fail_time: Cell<bool>,
    relay_time: Cell<u64>,
    commits: RefCell<Vec<Value>>,
    busy: Cell<bool>,
    expire: Cell<bool>,
    substitute: RefCell<Option<Value>>,
    origin: RefCell<Option<(Value, Digest, u64)>>,
    restarts: Cell<u32>,
    lose_body: Cell<bool>,
}
#[path = "archive_clear.rs"]
mod clear4a;
#[path = "archive_races.rs"]
mod review4a;

impl Transport for LocalState {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/release") {
            return Ok(Response {status: 200, body: encode(&Value::Null)});
        }
        if r.url.ends_with("/time") {
            self.time_reads.set(self.time_reads.get() + 1);
            if self.fail_time.take() {
                return Err(StoreError::new("clock unavailable".into()));
            }
            return Ok(Response {
                status: 200,
                body: encode(&array([uint(self.relay_time.get()), bytes(GENERATION)])),
            });
        }
        if r.url.ends_with("/limits") {
            return Ok(Response {
                status: 200,
                body: encode(&array([0; 8].map(uint).into_iter().chain([Value::Null]))),
            });
        }
        let value = decode(&r.body, LOG_LIMIT).unwrap();
        let now = r
            .headers
            .iter()
            .find(|(k, _)| k == "Ararat-Auth-Time")
            .unwrap()
            .1
            .parse::<u64>()
            .unwrap();
        let mut commits = self.commits.borrow_mut();
        let (initial_head, base, first) = self
            .origin
            .borrow()
            .clone()
            .unwrap_or_else(|| (decode(&initial(), LOG_LIMIT).unwrap(), [8; 32], 1));
        let head = commits
            .last()
            .map(|v| tuple::<2>(&tuple::<2>(v)[0])[1].clone())
            .unwrap_or(initial_head);
        let rev = first + commits.len() as u64;
        let body = match r.url.rsplit('/').next().unwrap() {
            "page" => {
                let [cursor, limit, _] = tuple(&value);
                let (after, start, last) = if let Some(n) = cursor.as_integer() {
                    (
                        u64::try_from(n).unwrap(),
                        u64::try_from(n).unwrap(),
                        &[255; 32][..],
                    )
                } else {
                    let [_, after, start, last] = tuple(cursor);
                    (
                        u64::try_from(after.as_integer().unwrap()).unwrap(),
                        u64::try_from(start.as_integer().unwrap()).unwrap(),
                        last.as_bytes().unwrap().as_slice(),
                    )
                };
                let mut rows = std::collections::BTreeMap::new();
                let mut proofs = vec![];
                for (i, commit) in commits
                    .iter()
                    .enumerate()
                    .skip((start - first).saturating_sub(1) as usize)
                {
                    let [proof, bodies] = tuple(commit);
                    let index = i as u64 + first + 1;
                    if index > after {
                        proofs.push(array([uint(index), bytes(encode(proof))]));
                    }
                    let batch = &tuple::<2>(&tuple::<2>(proof)[0])[0];
                    for (w, row) in tuple::<6>(batch)[5]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(bodies.as_array().unwrap())
                    {
                        let [id, desc] = tuple(w);
                        rows.insert(
                            id.as_bytes().unwrap(),
                            (
                                index,
                                array([
                                    uint(index),
                                    id.clone(),
                                    bytes(encode(&array([desc.clone(), row.clone()]))),
                                ]),
                            ),
                        );
                    }
                }
                let mut items = rows
                    .into_iter()
                    .filter(|(key, (index, _))| (*index, key.as_slice()) > (start, last))
                    .map(|(_, item)| item)
                    .collect::<Vec<_>>();
                items.sort_by_key(|v| v.0);
                if self.lose_body.replace(false) {
                    items.pop();
                }
                let room = usize::try_from(limit.as_integer().unwrap()).unwrap() - proofs.len();
                let done = items.len() <= room;
                items.truncate(room);
                let (pos, key) = if done {
                    (rev, bytes([255; 32]))
                } else if let Some((index, item)) = items.last() {
                    (*index, tuple::<3>(item)[1].clone())
                } else {
                    (start, bytes(last))
                };
                array([
                    head,
                    array(proofs),
                    array(items.into_iter().map(|p| p.1)),
                    array([bytes(base), uint(rev), uint(pos), key]),
                    Value::Bool(done),
                    Value::Null,
                ])
            }
            "slot" => {
                if self.busy.replace(false) {
                    return Ok(retry(409, uint(3)));
                }
                let now = if self.expire.replace(false) {
                    now - 6
                } else {
                    now
                };
                let ticket = array([
                    value,
                    bytes([self.restarts.get() as u8; 16]),
                    uint(now),
                    uint(now + 5),
                    bytes(ararat_core::sync::crypto::item::hash_value(
                        "manifest", &head,
                    )),
                    uint(rev + 1),
                ]);
                array([ticket, head, uint(0)])
            }
            "ack" => {
                match self.busy_ack_after.take() {
                    Some(0) => return Err(StoreError::http(429)),
                    Some(n) => self.busy_ack_after.set(Some(n - 1)),
                    None => {}
                }
                array([Value::Null, Value::Null])
            }
            "commit" => {
                if let Some(i) = commits.iter().position(|v| *v == value) {
                    return Ok(Response {
                        status: 200,
                        body: encode(&array([uint(first + i as u64 + 1), bytes(request_digest(&r.body).unwrap())])),
                    });
                }
                let manifest = &tuple::<2>(&tuple::<2>(&value)[0])[1];
                if tuple::<7>(&tuple::<2>(manifest)[0])[1] != uint(rev + 1) {
                    return Ok(retry(409, Value::Null));
                }
                if self.interrupt_commit.take() {
                    return Err(StoreError::new("offline".into()));
                }
                if commit_fields(&value)[2].is_array()
                    && let Some(delay) = self.expiry_refusal.take()
                {
                    return Ok(retry(507, delay));
                }
                if self.restarts.get() == 0 {
                    self.restarts.set(1);
                    return Ok(retry(409, Value::Null));
                }
                commits.push(self.substitute.take().unwrap_or(value));
                if self.lose_commit_reply.take() {
                    return Err(StoreError::new("reply lost".into()));
                }
                array([uint(rev + 1), bytes(request_digest(&r.body).unwrap())])
            }
            _ => panic!(),
        };
        Ok(Response {
            status: 200,
            body: encode(&body),
        })
    }
}
#[test]
fn one_commit_after_eviction_busy_and_crashes_around_receiving_pin() {
    let relay = LocalState::default();
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut sender = Replica::open(&db, &pins).unwrap();
    sender.queue(vec![edit("a")], vec![]).unwrap();
    let send = |t| {
        Replica::open(&db, &pins)
            .unwrap()
            .sync(
                &client(A),
                &CONTENT,
                &CONTENT,
                t,
                128,
                &Workspace::default(),
            )
            .unwrap()
    };
    relay.busy.set(true);
    let Progress::Wait(until) = send(NOW) else {
        panic!()
    };
    assert!((NOW + 3..=NOW + 5).contains(&until));
    assert_eq!(send(NOW + 2), Progress::Wait(until));
    assert_eq!(send(until), Progress::Current);
    assert_eq!(relay.commits.borrow().len(), 1);
    for before in [true, false] {
        let peer = Connection::open_in_memory().unwrap();
        let crash = Crash::default();
        start(&peer, &crash.pins, B);
        let pull = || {
            Replica::open(&peer, &crash).unwrap().sync(
                &client(B),
                &CONTENT,
                &CONTENT,
                until,
                128,
                &Workspace::default(),
            )
        };
        relay.lose_body.set(true);
        assert!(pull().is_err());
        assert!(
            Replica::open(&peer, &crash)
                .unwrap()
                .needs_fetch(2)
                .unwrap()
        );
        crash.before.store(before, Ordering::SeqCst);
        crash.pins.fail_after_write.store(!before, Ordering::SeqCst);
        assert!(pull().is_err());
        let recovered = Replica::open(&peer, &crash).unwrap();
        assert!(!recovered.needs_fetch(2).unwrap());
        assert_eq!(
            recovered.state(),
            Replica::open(&db, &pins).unwrap().state()
        );
        assert_eq!(pull().unwrap(), Progress::Current);
    }
}

fn archive_fixture() -> (Workspace, String) {
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), PROFILE);
    ws.profile_names.insert(
        "Default".into(),
        ProfileName {
            name: "Home".into(),
            user_renamed: true,
        },
    );
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://archive.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.archive_item(&id).unwrap();
    (ws, id)
}
#[test]
fn clear_rechecks_shared_archive_before_deleting() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (ws, id) = archive_fixture();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    assert_eq!(
        writer
            .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
            .unwrap(),
        Progress::Current
    );
    assert!(
        writer
            .state()
            .frontiers()
            .contains_key(&Key::v1("item", &id))
    );
    writer
        .clear_archive(&[id.clone(), "missing".into()])
        .unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    assert_eq!(
        writer
            .sync(&client, &CONTENT, &CONTENT, NOW + 1, 128, &ws)
            .unwrap(),
        Progress::Current
    );
    assert!(!writer.workspace(&ws).unwrap().items.contains_key(&id));
}

#[test]
fn store_captures_local_changes_and_activates_remote_records() {
    use ararat_core::model::{Op, Record};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace");
    let pins = Arc::new(MemoryPins::default());
    let (store, local) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    if local.logical_profile_id("Default").is_none() {
        store
            .write_confirmed(vec![local.bind_profile("Default", PROFILE).unwrap()])
            .unwrap();
    }
    let db = Connection::open(&path).unwrap();
    start(&db, &pins, A);
    let value = ProfileName {
        name: "Writer".into(),
        user_renamed: true,
    };
    store
        .write_confirmed(vec![Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value,
        })])
        .unwrap();
    let relay = LocalState::default();
    relay.restarts.set(1);
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let mut writer = Replica::open(&db, pins.as_ref()).unwrap();
    assert_eq!(writer.pending(), 1);
    assert_eq!(
        writer
            .sync(
                &client(A),
                &CONTENT,
                &CONTENT,
                NOW,
                128,
                &Workspace::default()
            )
            .unwrap(),
        Progress::Current
    );
    assert_eq!(Replica::open(&db, pins.as_ref()).unwrap().pending(), 0);
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM sync_outbox WHERE status='state'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    let peer = Connection::open_in_memory().unwrap();
    let other = MemoryPins::default();
    start(&peer, &other, B);
    let mut reader = Replica::open(&peer, &other).unwrap();
    reader
        .sync(
            &client(B),
            &CONTENT,
            &CONTENT,
            NOW,
            128,
            &Workspace::default(),
        )
        .unwrap();
    let mut op = reader
        .state()
        .winners()
        .into_values()
        .find(|e| e.operation.key.kind == "profile_name")
        .unwrap()
        .operation;
    op.body = Some(br#"{"name":"Reader","user_renamed":true}"#.to_vec());
    reader.queue(vec![op], vec![]).unwrap();
    reader
        .sync(
            &client(B),
            &CONTENT,
            &CONTENT,
            NOW + 1,
            128,
            &Workspace::default(),
        )
        .unwrap();
    writer
        .sync(
            &client(A),
            &CONTENT,
            &CONTENT,
            NOW + 1,
            128,
            &Workspace::default(),
        )
        .unwrap();
    drop(store);
    let (_, ws) = Store::open_pinned(&path, None, pins).unwrap();
    assert_eq!(ws.profile_names["Default"].name, "Reader");
}

#[test]
fn replica_restarts_profile_activation_after_interrupted_pin_write() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let client = |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let source = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&source, &pins, A);
    let (ws, id) = archive_fixture();
    let mut writer = Replica::open(&source, &pins).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    assert_eq!(writer.sync(&client(A), &CONTENT, &CONTENT, NOW, 128, &ws).unwrap(), Progress::Current);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replica");
    let crash = Arc::new(Crash::default());
    let open = || Store::open_pinned(&path, None, crash.clone()).unwrap();
    let (store, local) = open();
    start(&Connection::open(&path).unwrap(), &crash.pins, B);
    crash.pins.fail_after_write.store(true, Ordering::SeqCst);
    assert!(store.with_replica(|reader| reader.sync(
        &client(B), &CONTENT, &CONTENT, NOW, 128, &local
    )).is_err());
    drop(store);
    let (store, _) = open();
    let recovered = store.with_replica(|reader| reader.local_workspace()).unwrap();
    assert_eq!(recovered.logical_profile_id("Sync-Remote"), Some(PROFILE));
    assert_eq!(recovered.profile_names["Sync-Remote"].name, "Home");
    assert!(recovered.is_archived(&id));
}

#[test]
fn concurrent_restore_survives_clear_after_restart() {
    concurrent_clear(true);
}
#[test]
fn archived_body_change_survives_clear() {
    concurrent_clear(false)
}
fn concurrent_clear(restore: bool) {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (ws, id) = archive_fixture();
    let mut restored = ws.clone();
    if restore {
        restored.restore_item("w", &id).unwrap();
    } else {
        restored.items.get_mut(&id).unwrap().title = Some("Changed".into());
    }
    let a = Connection::open_in_memory().unwrap();
    let b = Connection::open_in_memory().unwrap();
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let run = |db: &Connection, p: &MemoryPins, s, t| {
        Replica::open(db, p)
            .unwrap()
            .sync(&client(s), &CONTENT, &CONTENT, t, 128, &ws)
            .unwrap()
    };
    Replica::open(&a, &pa)
        .unwrap()
        .queue_workspace(&Workspace::default(), &ws)
        .unwrap();
    assert_eq!(run(&a, &pa, A, NOW), Progress::Current);
    assert_eq!(run(&b, &pb, B, NOW), Progress::Current);
    Replica::open(&a, &pa)
        .unwrap()
        .clear_archive(std::slice::from_ref(&id))
        .unwrap();
    Replica::open(&b, &pb)
        .unwrap()
        .queue_workspace(&ws, &restored)
        .unwrap();
    assert_eq!(run(&b, &pb, B, NOW + 1), Progress::Current);
    assert_eq!(run(&a, &pa, A, NOW + 2), Progress::Current);
    let writer = Replica::open(&a, &pa).unwrap();
    assert_eq!(writer.pending(), 0);
    let view = writer.workspace(&ws).unwrap();
    assert!(view.items.contains_key(&id));
    assert_eq!(view.is_archived(&id), !restore);
    assert_eq!(view.items[&id].title, restored.items[&id].title);
    assert_eq!(relay.commits.borrow().len(), 2);
}

#[test]
fn hints_are_coalesced_and_requests_are_paced_across_reopen() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let relay = LocalState::default();
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    assert!(!mac.accept_hint(1).unwrap());
    assert!(mac.accept_hint(10).unwrap());
    assert!(!mac.accept_hint(10).unwrap());
    assert!(!mac.accept_hint(9).unwrap());
    for _ in 0..48 {
        assert_eq!(
            mac.sync(&client, &CONTENT, &CONTENT, NOW, 128, &Workspace::default())
                .unwrap(),
            Progress::Current
        )
    }
    let mut mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(
        mac.sync(
            &client,
            &CONTENT,
            &CONTENT,
            NOW + 59,
            128,
            &Workspace::default()
        )
        .unwrap(),
        Progress::Wait(NOW + 60)
    );
    assert_eq!(
        mac.sync(
            &client,
            &CONTENT,
            &CONTENT,
            NOW + 60,
            128,
            &Workspace::default()
        )
        .unwrap(),
        Progress::Current
    );
}

#[test]
fn overwritten_body_during_paging_extends_the_verified_cut() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Connection::open_in_memory().unwrap();
    let b = Connection::open_in_memory().unwrap();
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let mut writer = Replica::open(&a, &pa).unwrap();
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut replies = std::collections::VecDeque::new();
    for (i, body) in [b"true".as_slice(), b"false"].into_iter().enumerate() {
        let mut op = edit("changing");
        op.body = Some(body.to_vec());
        writer.queue(vec![op], vec![]).unwrap();
        writer
            .sync(
                &client,
                &CONTENT,
                &CONTENT,
                NOW + i as u64,
                128,
                &Workspace::default(),
            )
            .unwrap();
        let page = client
            .state_request(
                1,
                &CONTENT,
                NOW,
                "page",
                encode(&array([uint(1 + i as u64), uint(128), Value::Bool(false)])),
            )
            .unwrap();
        let value = decode(&page.body, LOG_LIMIT).unwrap();
        let [head, proofs, items, cursor, _, _] = tuple(&value);
        let changed = if i == 0 {
            let id = &tuple::<3>(&items.as_array().unwrap()[0])[1];
            array([bytes([8; 32]), uint(2), uint(2), id.clone()])
        } else {
            cursor.clone()
        };
        replies.push_back(Response {
            status: 200,
            body: encode(&array([
                head.clone(),
                proofs.clone(),
                items.clone(),
                changed,
                Value::Bool(i > 0),
                Value::Null,
            ])),
        });
    }
    let script = Script(RefCell::new(replies), RefCell::default());
    let client = SyncClient::new(&script, loopback(), GROUP, GENERATION, Zeroizing::new(B)).unwrap();
    let mut reader = Replica::open(&b, &pb).unwrap();
    assert_eq!(
        reader
            .sync(
                &client,
                &CONTENT,
                &CONTENT,
                NOW + 2,
                128,
                &Workspace::default()
            )
            .unwrap(),
        Progress::Current
    );
    assert_eq!(reader.state(), writer.state());
    assert_eq!(
        reader.state().frontiers()[&edit("changing").key][0]
            .operation
            .body
            .as_deref(),
        Some(b"false".as_slice())
    );
}

struct Race<'a> {
    relay: &'a LocalState,
    before_slot: Cell<Option<Value>>,
    local: Cell<Option<(&'a Store, Vec<ararat_core::model::Op>)>>,
    released: Cell<bool>,
}
impl Transport for Race<'_> {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/slot")
            && let Some((store, ops)) = self.local.take()
        {
            store.write_confirmed(ops)?;
        }
        if r.url.ends_with("/slot")
            && let Some(commit) = self.before_slot.take()
        {
            self.relay.commits.borrow_mut().push(commit)
        }
        if r.url.ends_with("/release") {
            self.released.set(true);
            self.relay.restarts.set(2);
            return Ok(Response {
                status: 200,
                body: encode(&Value::Null),
            });
        }
        self.relay.execute(r)
    }
}
#[test]
fn slot_releases_only_for_changed_dependencies() {
    for conflict in [false, true] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let a = Connection::open_in_memory().unwrap();
        let b = Connection::open_in_memory().unwrap();
        let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
        start(&a, &pa, A);
        start(&b, &pb, B);
        let mut writer = Replica::open(&a, &pa).unwrap();
        let client =
            SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        writer.queue(vec![edit("changed")], vec![]).unwrap();
        writer
            .sync(&client, &CONTENT, &CONTENT, NOW, 128, &Workspace::default())
            .unwrap();
        let race = Race {
            relay: &relay,
            before_slot: Cell::new(relay.commits.borrow_mut().pop()),
            local: Cell::default(),
            released: Cell::default(),
        };
        let client =
            SyncClient::new(&race, loopback(), GROUP, GENERATION, Zeroizing::new(B)).unwrap();
        let mut second = Replica::open(&b, &pb).unwrap();
        second
            .queue(
                vec![edit("new")],
                if conflict {
                    vec![edit("changed").key]
                } else {
                    vec![]
                },
            )
            .unwrap();
        assert_eq!(
            second
                .sync(
                    &client,
                    &CONTENT,
                    &CONTENT,
                    NOW + 1,
                    128,
                    &Workspace::default()
                )
                .unwrap(),
            Progress::Current
        );
        assert_eq!(race.released.get(), conflict);
        assert_eq!(relay.commits.borrow().len(), 2);
    }
}

struct InterruptSigning<'a> {
    relay: &'a LocalState,
    pins: &'a Crash,
    before: bool,
}
impl Transport for InterruptSigning<'_> {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if request.url.ends_with("/slot") {
            self.pins.before.store(self.before, Ordering::SeqCst);
            self.pins
                .pins
                .fail_after_write
                .store(!self.before, Ordering::SeqCst);
        }
        self.relay.execute(request)
    }
}
#[test]
fn crashes_either_side_of_the_attempt_pin_send_exactly_once() {
    for before in [true, false] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let db = Connection::open_in_memory().unwrap();
        let pins = Crash::default();
        start(&db, &pins.pins, A);
        let interrupted = InterruptSigning {
            relay: &relay,
            pins: &pins,
            before,
        };
        let first =
            SyncClient::new(&interrupted, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        let mut writer = Replica::open(&db, &pins).unwrap();
        writer.queue(vec![edit("durable")], vec![]).unwrap();
        assert!(
            writer
                .sync(&first, &CONTENT, &CONTENT, NOW, 128, &Workspace::default())
                .is_err()
        );
        assert!(relay.commits.borrow().is_empty());
        let client =
            SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        for _ in 0..2 {
            let mut reopened = Replica::open(&db, &pins).unwrap();
            assert_eq!(
                reopened
                    .sync(
                        &client,
                        &CONTENT,
                        &CONTENT,
                        NOW + 1,
                        128,
                        &Workspace::default()
                    )
                    .unwrap(),
                Progress::Current
            );
            assert_eq!(reopened.pending(), 0);
            assert!(
                reopened
                    .state()
                    .frontiers()
                    .contains_key(&edit("durable").key)
            );
        }
        assert_eq!(relay.commits.borrow().len(), 1);
    }
}

fn run(mac: &mut Replica<'_>, relay: &dyn Transport, seed: Digest) -> Result<Progress, StoreError> {
    let client = SyncClient::new(relay, loopback(), GROUP, GENERATION, Zeroizing::new(seed)).unwrap();
    mac.sync(&client, &CONTENT, &CONTENT, NOW, 128, &Workspace::default())
}
#[test]
fn receipt_fork_and_unrecognized_local_commit_preserve_queue() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut first = Replica::open(&db, &pins).unwrap();
    first.queue(vec![edit("fork")], vec![]).unwrap();
    assert_eq!(run(&mut first, &relay, A).unwrap(), Progress::Current);
    let original = relay.commits.borrow()[0].clone();
    for (expected, pending) in [("Receipt fork", false), ("Restored sync writer", true), ("Restored sync writer", false)] {
        let local = Connection::open_in_memory().unwrap();
        let saved = MemoryPins::default();
        start(&local, &saved, A);
        let mut mac = Replica::open(&local, &saved).unwrap();
        mac.queue(vec![edit("original")], vec![]).unwrap();
        if expected == "Receipt fork" {
            relay.substitute.replace(relay.commits.borrow_mut().pop());
        } else if pending {
            let offline = LocalState::default();
            offline.interrupt_commit.set(true);
            assert_eq!(run(&mut mac, &offline, A).unwrap_err().0, "offline");
            relay.restarts.set(0);
        }
        assert_eq!(run(&mut mac, &relay, A).unwrap_err().0, expected);
        drop(mac);
        if expected == "Restored sync writer" {
            let reopened = Replica::open(&local, &saved).and_then(|mut m| run(&mut m, &relay, A));
            assert_eq!(reopened.unwrap_err().0, expected);
            assert_eq!(&*relay.commits.borrow(), &[original.clone()]);
            let proof: Vec<u8> = local.query_row(
                "DELETE FROM sync_restored_copy RETURNING proof", [], |r| r.get(0),
            ).unwrap();
            assert_eq!(proof, encode(&tuple::<2>(&original)[0]));
        }
        assert_eq!(Replica::open(&local, &saved).unwrap().pending(), 1);
    }
}
#[test]
fn accepted_attempt_after_lost_reply_is_consumed_once() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    relay.lose_commit_reply.set(true);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue(vec![edit("accepted")], vec![]).unwrap();
    assert_eq!(run(&mut mac, &relay, A).unwrap_err().0, "reply lost");
    relay.restarts.set(0);
    let mut resumed = Replica::open(&db, &pins).unwrap();
    assert_eq!(run(&mut resumed, &relay, A).unwrap(), Progress::Current);
    assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 0);
    assert_eq!(relay.commits.borrow().len(), 1);
}

#[test]
fn current_or_unsigned_local_commit_is_not_copy_evidence() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue(vec![edit("sent")], vec![]).unwrap();
    assert_eq!(run(&mut mac, &relay, A).unwrap(), Progress::Current);
    let mut proof = tuple::<2>(&relay.commits.borrow()[0])[0].clone();
    db.execute("INSERT INTO sync_restored_copy VALUES(1,?1,?2)",
        rusqlite::params![device(&A), encode(&proof)]).unwrap();
    assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 0);
    let local = Connection::open_in_memory().unwrap();
    let saved = MemoryPins::default();
    start(&local, &saved, A);
    proof.as_array_mut().unwrap()[1].as_array_mut().unwrap()[1] = bytes([0; 64]);
    local.execute("INSERT INTO sync_restored_copy VALUES(1,?1,?2)",
        rusqlite::params![device(&A), encode(&proof)]).unwrap();
    let mut restored = Replica::open(&local, &saved).unwrap();
    restored.queue(vec![edit("original")], vec![]).unwrap();
    relay.commits.borrow_mut()[0].as_array_mut().unwrap()[0] = proof;
    assert_eq!(run(&mut restored, &relay, A).unwrap_err().0, "State continuity check failed");
    assert_eq!(Replica::open(&local, &saved).unwrap().pending(), 1);
}
#[test]
fn slot_conflict_rechecks_once_and_keeps_the_edit() {
    #[derive(Default)]
    struct Conflict {
        relay: LocalState,
        sends: Cell<usize>,
        pages: Cell<usize>,
    }
    impl Transport for Conflict {
        fn execute(&self, r: Request) -> Result<Response, StoreError> {
            if r.url.ends_with("/slot") {
                self.sends.set(self.sends.get() + 1);
                return Ok(retry(409, Value::Null));
            }
            if r.url.ends_with("/page") {
                self.pages.set(self.pages.get() + 1);
            }
            self.relay.execute(r)
        }
    }
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue(vec![edit("queued")], vec![]).unwrap();
    let conflict = Conflict::default();
    assert_eq!(run(&mut mac, &conflict, A).unwrap_err().0, "Writer sequence rejected");
    assert_eq!((conflict.pages.get(), conflict.sends.get()), (2, 2));
    let mut resumed = Replica::open(&db, &pins).unwrap();
    assert_eq!(resumed.pending(), 1);
    conflict.relay.restarts.set(1);
    assert_eq!(run(&mut resumed, &conflict.relay, A).unwrap(), Progress::Current);
    assert_eq!(resumed.pending(), 0);
    assert_eq!(conflict.relay.commits.borrow().len(), 1);
}

#[test]
fn stale_pin_after_open_sends_nothing() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    pins.slot.lock().unwrap().take();
    let relay = Script(
        RefCell::new([retry(409, Value::Null)].into()),
        RefCell::default(),
    );
    assert_eq!(run(&mut mac, &relay, A).unwrap_err().0, "Stale writer");
    assert!(relay.1.borrow().is_empty());
}
#[test]
fn interrupted_activation_checks_prior_before_writing() {
    let db = Connection::open_in_memory().unwrap();
    let crash = Crash::default();
    start(&db, &crash.pins, A);
    crash.before.store(true, Ordering::SeqCst);
    assert!(
        Replica::open(&db, &crash)
            .unwrap()
            .queue(vec![edit("pending")], vec![])
            .is_err()
    );
    crash.pins.slot.lock().unwrap().take();
    let writes = crash.pins.writes.load(Ordering::SeqCst);
    assert_eq!(
        Replica::open(&db, &crash).err().unwrap().0,
        "Restored sync writer"
    );
    assert_eq!(crash.pins.writes.load(Ordering::SeqCst), writes);
}
#[test]
fn expired_ticket_retries_but_lower_floor_stops() {
    for floor in [0, 1] {
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        install_floor(&db, &pins, A, floor);
        let relay = LocalState::default();
        relay.restarts.set(1);
        relay.expire.set(floor == 0);
        let mut mac = Replica::open(&db, &pins).unwrap();
        mac.queue(vec![edit("pending")], vec![]).unwrap();
        let result = run(&mut mac, &relay, A);
        if floor == 0 {
            assert_eq!(result.unwrap(), Progress::Current);
            assert_eq!(relay.commits.borrow().len(), 1);
        } else {
            assert_eq!(result.unwrap_err().0, "Invalid collection floor");
            assert!(relay.commits.borrow().is_empty());
        }
    }
}
#[test]
fn local_write_does_not_load_shared_workspace() {
    use ararat_core::model::{Kind, Op};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    let db = Connection::open(&path).unwrap();
    start(&db, &pins, A);
    db.execute("INSERT INTO records VALUES ('item','broken','invalid')", [])
        .unwrap();
    store
        .write_confirmed(vec![Op::Delete(Kind::HistoryPurge, "one".into())])
        .unwrap();
}
#[test]
fn clear_releases_when_unrelated_commit_advances_parent() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (ws, id) = archive_fixture();
    let a = Connection::open_in_memory().unwrap();
    let b = Connection::open_in_memory().unwrap();
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let mut writer = Replica::open(&a, &pa).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    run(&mut writer, &relay, A).unwrap();
    writer.clear_archive(&[id]).unwrap();
    let mut peer = Replica::open(&b, &pb).unwrap();
    peer.queue(vec![edit("unrelated")], vec![]).unwrap();
    run(&mut peer, &relay, B).unwrap();
    let race = Race {
        relay: &relay,
        before_slot: Cell::new(relay.commits.borrow_mut().pop()),
        local: Cell::default(),
        released: Cell::default(),
    };
    let client = SyncClient::new(&race, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    assert_eq!(
        writer
            .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
            .unwrap(),
        Progress::Current
    );
    assert!(race.released.get());
    assert_eq!(relay.commits.borrow().len(), 3);
}

#[derive(Default)]
struct ChangingRelay {
    inner: LocalState,
    rotated: Cell<bool>,
    lose: Cell<bool>,
    lookups: Cell<u32>,
    corrupt: Cell<bool>,
    wrong_revision: Cell<bool>,
}
impl Transport for ChangingRelay {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        let commit = r.url.ends_with("/commit");
        if self.rotated.get() {
            if r.url.contains("/epochs/1/") {
                return Ok(retry(409, Value::Null));
            }
            assert!(commit);
            self.lookups.set(self.lookups.get() + 1);
            assert_eq!(encode(&self.inner.commits.borrow()[0]), r.body);
            if self.corrupt.get() {
                return Ok(Response {
                    status: 200,
                    body: encode(&array([uint(2), bytes([0; 32])])),
                });
            }
            return Ok(Response {
                status: 200,
                body: encode(&array([
                    uint(if self.wrong_revision.get() { 3 } else { 2 }),
                    bytes(request_digest(&r.body).unwrap()),
                ])),
            });
        }
        let response = self.inner.execute(r)?;
        if commit {
            self.rotated.set(true);
            if self.lose.get() {
                return Err(StoreError::new("lost".into()));
            }
        }
        Ok(response)
    }
}
#[test]
fn new_base_resigns_unsent_intent_once() {
    transition("unsent")
}
#[test]
fn new_base_reconciles_lost_reply_after_epoch_conflict() {
    transition("lost")
}
#[test]
fn new_base_rejects_wrong_receipt_revision() {
    transition("revision")
}
#[test]
fn new_base_with_stale_pin_never_queries_receipt() {
    transition("stale")
}
#[test]
fn new_base_rejects_wrong_receipt_digest() {
    transition("corrupt")
}
#[test]
fn roster_rejects_a_transition_that_omits_a_receipted_attempt() {
    transition("fork")
}
#[test]
fn new_base_reconciles_saved_receipt() {
    transition("received")
}
#[test]
fn membership_proof_resumes_in_same_epoch() {
    transition("membership")
}
fn transition(case: &str) {
    use ararat_core::sync::{
        crypto::item::hash_value,
        membership::{DeviceRotation, Genesis},
        merge::LogState,
    };
    let genesis = Genesis::generate("https://example.com".into(), [1; 16]).unwrap();
    let epoch = genesis.epoch().unwrap();
    let seed = *genesis.keys.signing;
    let author = device(&seed);
    let scope = |e: &Epoch| {
        array([
            uint(2),
            bytes(e.generation()),
            bytes(e.group()),
            uint(e.epoch()),
            uint(e.revision()),
            bytes(e.roster_tip()),
        ])
    };
    let old = Manifest {
        scope: scope(&epoch),
        revision: 1,
        root: state_root(Tree::default().root(), epoch.base(), &[]),
        transition: epoch.base(),
        parent: None,
        signer: author,
        positions: array([]),
    }
    .sign(&seed)
    .unwrap();
    let directory = Directory {
        base: epoch.base(),
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &encode(&old),
        vec![(public_key(&seed), [1; 16])],
        &directory,
        author,
    )
    .unwrap();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    Replica::install(
        &db,
        &pins,
        pin,
        directory,
        Map {
            items: Default::default(),
            bitmap: vec![],
        },
        State::default(),
    )
    .unwrap();
    let relay = ChangingRelay::default();
    relay
        .inner
        .origin
        .replace(Some((old.clone(), epoch.base(), 1)));
    relay.inner.restarts.set(1);
    let client = SyncClient::new(
        &relay,
        loopback(),
        epoch.group(),
        epoch.generation(),
        Zeroizing::new(seed),
    )
    .unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue(vec![edit("queued")], vec![]).unwrap();
    let local = Workspace::default();
    let sync = |m: &mut Replica<'_>| {
        m.sync(
            &client,
            &genesis.secrets.content,
            &CONTENT,
            NOW,
            128,
            &local,
        )
    };
    let lost = matches!(case, "lost" | "corrupt" | "stale" | "revision");
    relay.wrong_revision.set(case == "revision");
    let committed = lost || case == "received";
    relay.corrupt.set(case == "corrupt");
    let membership = case == "membership";
    if lost {
        relay.lose.set(true);
        assert!(sync(&mut mac).is_err());
        mac = Replica::open(&db, &pins).unwrap();
    } else if case == "unsent" {
        relay.inner.busy.set(true);
        assert!(matches!(
            mac.sync(
                &client,
                &genesis.secrets.content,
                &CONTENT,
                NOW - 10,
                128,
                &local
            )
            .unwrap(),
            Progress::Wait(_)
        ));
        relay.rotated.set(true);
    }
    if !membership {
        assert_eq!(sync(&mut mac).unwrap(), Progress::NewBase);
    }
    let parent = if committed {
        tuple::<2>(&tuple::<2>(&relay.inner.commits.borrow()[0])[0])[1].clone()
    } else {
        old
    };
    let prior = Manifest::from_signed(&public_key(&seed), &encode(&parent)).unwrap();
    let peer = DeviceKeys::generate().unwrap();
    let proposal = if membership {
        Proposal::add(
            &epoch,
            &genesis.secrets,
            peer.admit(&AdmissionTarget::current(&epoch), None).unwrap(),
            None,
        )
        .unwrap()
    } else {
        Proposal::rotate(DeviceRotation {
            epoch: &epoch,
            author: &genesis.keys,
            selection: RecoverySelection {
                lost: &[],
                keep: &[],
            },
            lease: [5; 16],
            snapshot_id: [6; 16],
            cut: &LogState::default(),
        })
        .unwrap()
    };
    let content = proposal
        .rotation
        .map_or(*genesis.secrets.content, |p| *p.secrets.content);
    let next = Epoch::verify_roster(
        &[genesis.roster, proposal.roster],
        epoch.group(),
        epoch.generation(),
        public_key(&seed),
        &content,
    )
    .unwrap();
    let signer = if membership { *peer.signing } else { seed };
    let mut dir = Directory {
        base: next.base(),
        entries: vec![],
    };
    let mut tree = Tree::default();
    if committed {
        let name =
            ararat_core::sync::crypto::item::ItemKeys::new(&content, next.group(), next.epoch())
                .name("future", "queued");
        let desc = array([
            bytes([1; 16]),
            bytes([2; 16]),
            bytes([3; 32]),
            Value::Bool(false),
        ]);
        tree.set(name, Some(&desc)).unwrap();
        dir.entries.push((name, desc, None));
    }
    let root = state_root(
        tree.root(),
        next.base(),
        &vec![0; dir.entries.len().div_ceil(8)],
    );
    let hash = hash_value("manifest", &parent);
    let rev = prior.revision + 1;
    let signed = Manifest {
        scope: scope(&next),
        revision: rev,
        root,
        transition: next.roster_tip(),
        parent: Some(hash),
        signer: device(&signer),
        positions: prior.positions,
    }
    .sign(&signer)
    .unwrap();
    let rotation = if membership {
        let proof = array([
            array([text("membership"), bytes(next.roster_tip())]),
            signed.clone(),
        ]);
        let response = array([
            signed.clone(),
            array([array([uint(rev), bytes(encode(&proof))])]),
            array([]),
            array([bytes(next.base()), uint(rev), uint(rev), bytes([255; 32])]),
            Value::Bool(true),
            Value::Null,
        ]);
        let script = Script(
            RefCell::new(
                [Response {
                    status: 200,
                    body: encode(&response),
                }]
                .into(),
            ),
            RefCell::default(),
        );
        let page = SyncClient::new(
            &script,
            loopback(),
            epoch.group(),
            epoch.generation(),
            Zeroizing::new(seed),
        )
        .unwrap();
        assert_eq!(
            mac.sync(&page, &content, &CONTENT, NOW, 128, &local)
                .unwrap(),
            Progress::NewBase
        );
        None
    } else {
        let link = array([
            text("ararat-sync/v2/rotation"),
            array([
                bytes(hash),
                bytes(hash_value("manifest", &signed)),
                bytes(prior.root),
                bytes(root),
                bytes(next.roster_tip()),
                bytes(next.base()),
                bytes(dir.digest().unwrap()),
            ]),
        ]);
        Some((dir, sign(&seed, &link)))
    };
    assert_eq!(mac.pending(), 1);
    db.execute("INSERT OR IGNORE INTO sync_pages VALUES(0,x'')", [])
        .unwrap();
    if !matches!(case, "lost" | "unsent") {
        mac = Replica::open(&db, &pins).unwrap();
    }
    if case == "stale" {
        pins.slot.lock().unwrap().take();
    }
    let result = mac.change_roster(
        next.roster(),
        &encode(&signed),
        rotation,
        &client,
        &genesis.secrets.content,
        &CONTENT,
        NOW,
    );
    if case == "fork" {
        assert_eq!(result.unwrap_err().0, "Receipt fork");
        assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 1);
        return;
    }
    if case == "stale" {
        assert!(result.is_err());
        assert_eq!(relay.lookups.get(), 0);
        return;
    }
    if matches!(case, "corrupt" | "revision") {
        assert_eq!(result.unwrap_err().0, "Wrong commit receipt");
        assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 1);
        return;
    }
    assert_eq!(result.unwrap(), None);
    assert_eq!(
        db.query_row("SELECT count(*) FROM sync_pages", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(relay.lookups.get(), u32::from(case == "lost"));
    let current = LocalState::default();
    current.restarts.set(1);
    current.origin.replace(Some((signed, next.base(), rev)));
    let client = SyncClient::new(
        &current,
        loopback(),
        next.group(),
        next.generation(),
        Zeroizing::new(seed),
    )
    .unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(
        mac.sync(&client, &content, &CONTENT, NOW, 128, &local)
            .unwrap(),
        Progress::Current
    );
    assert_eq!(mac.pending(), 0);
    assert!(mac.state().frontiers().contains_key(&edit("queued").key));
    if committed {
        assert!(current.commits.borrow().is_empty());
        mac.queue(vec![edit("next")], vec![]).unwrap();
        assert_eq!(
            mac.sync(&client, &content, &CONTENT, NOW, 128, &local)
                .unwrap(),
            Progress::Current
        );
        assert_eq!(current.commits.borrow().len(), 1);
        assert_eq!(
            mac.state().frontiers()[&edit("next").key][0].dot.epoch,
            next.epoch()
        );
        return;
    }
    assert_eq!(
        current.commits.borrow().len() + relay.inner.commits.borrow().len(),
        1
    );
    let commits = current.commits.borrow();
    let [batch, head] = tuple(&tuple::<2>(&commits[0])[0]);
    let batch = Batch::from_signed(&public_key(&seed), &encode(batch)).unwrap();
    let slot = &tuple::<6>(&batch.ticket)[0];
    assert_eq!(tuple::<6>(&tuple::<2>(slot)[0])[5], uint(NOW + 30));
    assert_eq!(
        Manifest::from_signed(&public_key(&seed), &encode(head))
            .unwrap()
            .scope,
        scope(&next)
    );
}

use ararat_core::sync::{
    crypto::item::hash_value,
    membership::{DeviceRotation, Genesis},
    merge::LogState,
};

fn roster_scope(e: &Epoch) -> Value {
    array([
        uint(2),
        bytes(e.generation()),
        bytes(e.group()),
        uint(e.epoch()),
        uint(e.revision()),
        bytes(e.roster_tip()),
    ])
}
fn two_members() -> (Genesis, DeviceKeys, Vec<Vec<u8>>, Epoch) {
    let genesis = Genesis::generate("https://example.com".into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let peer = DeviceKeys::generate().unwrap();
    let add = Proposal::add(
        &epoch,
        &genesis.secrets,
        peer.admit(&AdmissionTarget::current(&epoch), None).unwrap(),
        None,
    )
    .unwrap();
    let history = vec![genesis.roster.clone(), add.roster];
    let joined = Epoch::verify_roster(
        &history,
        epoch.group(),
        GENERATION,
        public_key(&genesis.keys.signing),
        &genesis.secrets.content,
    )
    .unwrap();
    (genesis, peer, history, joined)
}
fn joined_head(epoch: &Epoch, seed: &Digest) -> Value {
    Manifest {
        scope: roster_scope(epoch),
        revision: 1,
        positions: array([]),
        root: state_root(Tree::default().root(), epoch.base(), &[]),
        transition: epoch.roster_tip(),
        parent: None,
        signer: device(seed),
    }
    .sign(seed)
    .unwrap()
}
#[test]
fn creator_approval_binds_the_backup_head_and_exclusions() {
    use ararat_core::{
        model::{Op, Record},
        sync::initial::Choices,
    };
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let relay = LocalState::default();
    let head = joined_head(&epoch, &genesis.keys.signing);
    relay.origin.replace(Some((head.clone(), epoch.base(), 1)));
    let client = SyncClient::new(
        &relay,
        loopback(),
        epoch.group(),
        GENERATION,
        genesis.keys.signing.clone(),
    )
    .unwrap();
    let creator = || Creator::verify(&client, &epoch, &genesis.secrets.content).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let backup = dir.path().join("backup");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    let (local, id) = archive_fixture();
    store.write_confirmed(local.to_ops()).unwrap();
    store.sync_backup(backup.clone()).unwrap();
    let mut choices = Choices::default();
    let key = Key::v1("item", &id);
    choices.keep_local.insert(key.clone());
    let preview = creator().preview(&backup, &choices).unwrap();
    assert!(preview.ready());
    assert!(creator()
        .install(
            &store,
            &backup,
            &Choices::default(),
            preview.approved_content
        )
        .is_err());
    let another = dir.path().join("another");
    store.sync_backup(another.clone()).unwrap();
    assert!(creator()
        .install(&store, &another, &choices, preview.approved_content)
        .is_err());
    relay.origin.replace(Some((head.clone(), [0; 32], 1)));
    assert!(Creator::verify(&client, &epoch, &genesis.secrets.content).is_err());
    relay.origin.replace(Some((head, epoch.base(), 1)));
    assert!(!store.replica_active());
    assert!(pins.read().unwrap().is_none());
    pins.fail_after_write.store(true, Ordering::SeqCst);
    let failure = creator()
        .install(&store, &backup, &choices, preview.approved_content)
        .unwrap_err();
    assert!(store.replica_active(), "{failure:?}, {:?}", preview.mapping);
    drop(store);
    let (store, ws) = Store::open_pinned(&path, None, pins).unwrap();
    assert!(ws.items.contains_key(&preview.mapping.id(&id)));
    store
        .write_confirmed(vec![Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName {
                name: "After restart".into(),
                user_renamed: true,
            },
        })])
        .unwrap();
    store
        .with_replica(|replica| {
            assert!(replica.pending() >= 2);
            let read = ararat_core::sync::crypto::epoch_key(
                &genesis.secrets.content,
                epoch.group(),
                1,
                "relay",
            );
            assert_eq!(
                replica.sync(&client, &genesis.secrets.content, &read, NOW, 128, &ws)?,
                Progress::Current
            );
            let winners = replica.state().winners();
            assert!(!winners.contains_key(&key));
            assert!(!winners.contains_key(&Key::v1("item", &preview.mapping.id(&id))));
            assert!(winners.keys().any(|k| k.kind == "space"));
            assert_eq!(
                replica.local_workspace()?.profile_names["Default"].name,
                "After restart"
            );
            Ok(())
        })
        .unwrap();
}

fn install_pair(
    db: &Connection,
    pins: &MemoryPins,
    epoch: &Epoch,
    head: &Value,
    seeds: [Digest; 2],
    local: Digest,
) {
    let dir = Directory {
        base: epoch.base(),
        entries: vec![],
    };
    let members = seeds
        .iter()
        .enumerate()
        .map(|(i, k)| (public_key(k), [i as u8 + 1; 16]))
        .collect();
    let pin = StatePin::from_trusted(&encode(head), members, &dir, device(&local)).unwrap();
    Replica::install(
        db,
        pins,
        pin,
        dir,
        Map {
            items: Default::default(),
            bitmap: vec![],
        },
        State::default(),
    )
    .unwrap();
}
#[test]
fn rotation_removing_this_device_stops_before_activation() {
    let (genesis, peer, mut history, epoch) = two_members();
    let a = *genesis.keys.signing;
    let b = *peer.signing;
    let head = joined_head(&epoch, &a);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    install_pair(&db, &pins, &epoch, &head, [a, b], b);
    let proposal = Proposal::rotate(DeviceRotation {
        epoch: &epoch,
        author: &genesis.keys,
        selection: RecoverySelection {
            lost: &[device(&b)],
            keep: &[],
        },
        lease: [5; 16],
        snapshot_id: [6; 16],
        cut: &LogState::default(),
    })
    .unwrap();
    history.push(proposal.roster);
    let next = Epoch::verify_roster(
        &history,
        epoch.group(),
        GENERATION,
        public_key(&a),
        &proposal.rotation.unwrap().secrets.content,
    )
    .unwrap();
    let dir = Directory {
        base: next.base(),
        entries: vec![],
    };
    let hash = hash_value("manifest", &head);
    let root = state_root(Tree::default().root(), next.base(), &[]);
    let signed = Manifest {
        scope: roster_scope(&next),
        revision: 2,
        positions: array([]),
        root,
        transition: next.roster_tip(),
        parent: Some(hash),
        signer: device(&a),
    }
    .sign(&a)
    .unwrap();
    let link = array([
        text("ararat-sync/v2/rotation"),
        array([
            bytes(hash),
            bytes(hash_value("manifest", &signed)),
            bytes(state_root(Tree::default().root(), epoch.base(), &[])),
            bytes(root),
            bytes(next.roster_tip()),
            bytes(next.base()),
            bytes(dir.digest().unwrap()),
        ]),
    ]);
    let relay = LocalState::default();
    let client = SyncClient::new(
        &relay,
        loopback(),
        epoch.group(),
        GENERATION,
        Zeroizing::new(b),
    )
    .unwrap();
    let old = pins.read().unwrap();
    let err = Replica::open(&db, &pins)
        .unwrap()
        .change_roster(
            next.roster(),
            &encode(&signed),
            Some((dir, sign(&a, &link))),
            &client,
            &genesis.secrets.content,
            &CONTENT,
            NOW,
        )
        .unwrap_err();
    assert_eq!(err.0, "Unauthorized state writer");
    assert_eq!(pins.read().unwrap(), old);
}

#[test]
#[ignore]
fn receive_before_admission() {
    admission(&["one"], &[None])
}
#[test]
#[ignore]
fn receive_across_admission() {
    admission(&["one", "two"], &[Some("after")])
}

#[test]
#[ignore]
fn overwritten_across_admission() {
    admission(&["one", "two"], &[Some("one")])
}
#[test]
#[ignore]
fn two_admissions_with_overwrite() {
    admission(&["one"], &[Some("two"), Some("one")])
}
#[test]
#[ignore]
fn two_admissions_without_overwrite() {
    admission(&["one"], &[Some("two"), Some("three")])
}
#[test]
#[ignore]
fn three_admissions_with_overwrites() {
    admission(&["one"], &[Some("two"), Some("one"), Some("two")])
}
fn admission(initial: &[&str], after: &[Option<&str>]) {
    let (genesis, peer, mut history, epoch) = two_members();
    let a = *genesis.keys.signing;
    let b = *peer.signing;
    let head = joined_head(&epoch, &a);
    let seed = array([
        bytes(encode(&head)),
        bytes(public_key(&CONTENT)),
        array([a, b].map(|s| array([bytes(device(&s)), bytes(public_key(&s))]))),
        bytes(epoch.base()),
    ]);
    assert_eq!(http("/seed-state", "POST", &[], &encode(&seed)).0, 200);
    let da = Connection::open_in_memory().unwrap();
    let db = Connection::open_in_memory().unwrap();
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    install_pair(&da, &pa, &epoch, &head, [a, b], a);
    install_pair(&db, &pb, &epoch, &head, [a, b], b);
    let relay = Relay::default();
    let client = |seed| {
        SyncClient::new(
            &relay,
            loopback(),
            epoch.group(),
            GENERATION,
            Zeroizing::new(seed),
        )
        .unwrap()
    };
    let mut writer = Replica::open(&da, &pa).unwrap();
    let mut reader = Replica::open(&db, &pb).unwrap();
    let content = &genesis.secrets.content;
    let sync = |mac: &mut Replica<'_>, seed| {
        mac.sync(
            &client(seed),
            content,
            &CONTENT,
            NOW,
            1,
            &Workspace::default(),
        )
        .unwrap()
    };
    reader.queue(vec![edit("pending")], vec![]).unwrap();
    for name in initial {
        writer.queue(vec![edit(name)], vec![]).unwrap();
        assert_eq!(sync(&mut writer, a), Progress::Current);
    }
    let mut rosters = vec![];
    for name in after {
        let current =
            Epoch::verify_roster(&history, epoch.group(), GENERATION, public_key(&a), content)
                .unwrap();
        let incoming = DeviceKeys::generate().unwrap();
        let add = Proposal::add(
            &current,
            &genesis.secrets,
            incoming
                .admit(&AdmissionTarget::current(&current), None)
                .unwrap(),
            None,
        )
        .unwrap();
        history.push(add.roster);
        let next =
            Epoch::verify_roster(&history, epoch.group(), GENERATION, public_key(&a), content)
                .unwrap();
        let last = decode(relay.attempts.borrow().last().unwrap(), LOG_LIMIT).unwrap();
        let prior = &tuple::<2>(&tuple::<2>(&last)[0])[1];
        let parent = Manifest::from_signed(&public_key(&a), &encode(prior)).unwrap();
        let signed = Manifest {
            scope: roster_scope(&next),
            revision: parent.revision + 1,
            positions: parent.positions,
            root: parent.root,
            transition: next.roster_tip(),
            parent: Some(hash_value("manifest", prior)),
            signer: device(&incoming.signing),
        }
        .sign(&incoming.signing)
        .unwrap();
        let admission = array([
            signed.clone(),
            bytes(public_key(&incoming.signing)),
            bytes(device(&incoming.signing)),
        ]);
        assert_eq!(
            http("/admit-state", "POST", &[], &encode(&admission)).0,
            200
        );
        assert_eq!(sync(&mut writer, a), Progress::NewBase);
        assert_eq!(
            writer
                .change_roster(
                    next.roster(),
                    &encode(&signed),
                    None,
                    &client(a),
                    content,
                    &CONTENT,
                    NOW
                )
                .unwrap(),
            None
        );
        rosters.push((next, encode(&signed)));
        if let Some(name) = name {
            let mut op = edit(name);
            op.body = Some(b"false".to_vec());
            writer.queue(vec![op], vec![]).unwrap();
            assert_eq!(sync(&mut writer, a), Progress::Current);
        }
    }
    let overwrite = after.contains(&Some("one"));
    for (i, (next, signed)) in rosters.iter().enumerate() {
        assert_eq!(sync(&mut reader, b), Progress::NewBase);
        reader = Replica::open(&db, &pb).unwrap();
        assert_eq!(reader.pending(), 1);
        let retained = || db.query_row("SELECT COUNT(*) FROM sync_pages WHERE slot=-1", [], |row| row.get::<_, i64>(0)).unwrap();
        assert_eq!(retained(), 1);
        if i == 0 {
            let before = reader.state().frontiers();
            for name in initial {
                assert_eq!(before.contains_key(&edit(name).key), !overwrite);
            }
            assert!(!before.contains_key(&edit("after").key));
        }
        if overwrite && i > 0 {
            assert!(
                reader
                    .change_roster(next.roster(), &[], None, &client(b), content, &CONTENT, NOW)
                    .is_err()
            );
            assert!(reader.state().frontiers().is_empty());
        }
        let writes = pb.writes.load(Ordering::SeqCst);
        assert_eq!(
            reader
                .change_roster(
                    next.roster(),
                    signed,
                    None,
                    &client(b),
                    content,
                    &CONTENT,
                    NOW
                )
                .unwrap(),
            None
        );
        reader = Replica::open(&db, &pb).unwrap();
        assert_eq!(reader.pending(), 1);
        assert_eq!(retained(), i64::from(i + 1 < rosters.len()));
        if overwrite && i + 1 < rosters.len() {
            assert_eq!(pb.writes.load(Ordering::SeqCst), writes);
            assert!(reader.state().frontiers().is_empty());
        }
    }
    if overwrite {
        assert_eq!(
            reader.state().frontiers()[&edit("one").key][0]
                .operation
                .body
                .as_deref(),
            Some(b"false".as_slice())
        );
        assert!(reader.state().frontiers().contains_key(&edit("two").key));
    }
    assert_eq!(sync(&mut reader, b), Progress::Current);
    assert_eq!(reader.pending(), 0);
    assert_eq!(sync(&mut writer, a), Progress::Current);
    assert!(
        writer
            .state()
            .frontiers()
            .contains_key(&edit("pending").key)
    );
    writer.queue(vec![edit("back")], vec![]).unwrap();
    assert_eq!(sync(&mut writer, a), Progress::Current);
    assert_eq!(sync(&mut reader, b), Progress::Current);
    assert!(reader.state().frontiers().contains_key(&edit("back").key));
    assert_eq!(reader.state(), writer.state());
}

#[test]
fn pin_writes_are_per_commit() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let relay = LocalState::default();
    relay.restarts.set(1);
    let mut writer = Replica::open(&db, &pins).unwrap();
    for (index, edits) in [1, 2, 16, 64].into_iter().enumerate() {
        writer
            .queue(
                (0..edits)
                    .map(|i| edit(&format!("batch-{index}-{i}")))
                    .collect(),
                vec![],
            )
            .unwrap();
        let before = pins.writes.load(Ordering::SeqCst);
        assert_eq!(run(&mut writer, &relay, A).unwrap(), Progress::Current);
        assert_eq!(relay.commits.borrow().len(), index + 1);
        assert_eq!(pins.writes.load(Ordering::SeqCst) - before, 2);
        assert_eq!(run(&mut writer, &relay, A).unwrap(), Progress::Current);
        assert_eq!(pins.writes.load(Ordering::SeqCst) - before, 2);
    }
}

#[test]
fn a_single_edit_updates_only_its_frontier_and_descriptor() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let relay = LocalState::default();
    relay.restarts.set(1);
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer
        .queue(vec![edit("one"), edit("two")], vec![])
        .unwrap();
    run(&mut writer, &relay, A).unwrap();
    db.execute_batch("CREATE TEMP TABLE updates(k BLOB);
        CREATE TEMP TRIGGER changes AFTER UPDATE ON sync_rows BEGIN INSERT INTO updates VALUES (new.k); END;").unwrap();
    let mut op = edit("one");
    op.body = Some(b"false".to_vec());
    writer.queue(vec![op], vec![]).unwrap();
    let writes = pins.writes.load(Ordering::SeqCst);
    run(&mut writer, &relay, A).unwrap();
    assert_eq!(pins.writes.load(Ordering::SeqCst) - writes, 2);
    assert_eq!(
        db.query_row("SELECT count(*) FROM updates", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    assert_eq!(Replica::open(&db, &pins).unwrap().state(), writer.state());
    db.execute(
        "DELETE FROM sync_rows WHERE k IN (SELECT k FROM updates)",
        [],
    )
    .unwrap();
    assert!(Replica::open(&db, &pins).is_err());
}

#[test]
#[ignore]
fn measure_one_edit_at_capacity() {
    for n in [1000, 100000] {
        measure_edit(n)
    }
}

fn measure_edit(n: usize) {
    use ararat_core::{
        model::{Op, Record},
        sync::{crypto::item::ItemKeys, merge::Dot, records},
    };
    use std::time::Instant;
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("workspace");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    let db = Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA wal_autocheckpoint=0").unwrap();
    let wal = || {
        std::fs::metadata(temp.path().join("workspace-wal"))
            .unwrap()
            .len()
    };
    let reset = || db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), PROFILE);
    ws.profile_names.insert(
        "Default".into(),
        ProfileName {
            name: "Home".into(),
            user_renamed: true,
        },
    );
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://bench.test").unwrap();
    let mut tab = ws.items[ws.selected("w").unwrap()].clone();
    for i in ws.items.len()..n {
        let mut item = tab.clone();
        item.id = format!("tab-{i:06}");
        item.membership.order = format!("a{i:06}V");
        ws.items.insert(item.id.clone(), item);
    }
    store.write_confirmed(ws.to_ops()).unwrap();
    let author = device(&A);
    let keys = ItemKeys::new(&CONTENT, GROUP, 1);
    let mut tree = Tree::default();
    let mut dir = Directory {
        base: [8; 32],
        entries: vec![],
    };
    let mut map = Map {
        items: Default::default(),
        bitmap: vec![],
    };
    let mut ops = vec![];
    for (key, body) in records::project(&ws).unwrap() {
        if !matches!(key.kind.as_str(), "item" | "space") {
            continue;
        }
        let name = keys.name(&key.kind, &key.id);
        let desc = array([
            bytes([1; 16]),
            bytes([2; 16]),
            bytes(digest(&body)),
            Value::Bool(false),
        ]);
        tree.set(name, Some(&desc)).unwrap();
        dir.entries.push((name, desc.clone(), None));
        map.items.insert(name, desc);
        ops.extend(
            records::expand(
                &Operation {
                    key,
                    verb: Verb::Create,
                    body: Some(body),
                },
                None,
            )
            .unwrap(),
        );
    }
    assert!(dir.entries.len() >= n - 10 && dir.entries.len() <= n);
    map.bitmap = vec![0; dir.entries.len().div_ceil(8)];
    let dot = Dot {
        epoch: 1,
        device: author,
        incarnation: [1; 16],
        seq: 1,
    };
    let mut state = State::default();
    state
        .merge_verified(
            dot,
            &[],
            Clock {
                millis: NOW * 1000,
                counter: 0,
                device: author,
            },
            ops,
        )
        .unwrap();
    let mut manifest = Manifest::from_signed(&public_key(&A), &initial()).unwrap();
    manifest.positions = array([array([
        bytes(author),
        bytes([1; 16]),
        uint(1),
        bytes([4; 32]),
    ])]);
    manifest.root = state_root(tree.root(), dir.base, &map.bitmap);
    let signed = manifest.sign(&A).unwrap();
    let pin = StatePin::from_trusted(
        &encode(&signed),
        vec![(public_key(&A), [1; 16])],
        &dir,
        author,
    )
    .unwrap();
    Replica::install(&db, pins.as_ref(), pin, dir, map, state).unwrap();
    let mut writer = Replica::open(&db, pins.as_ref()).unwrap();
    let relay = LocalState::default();
    relay.origin.replace(Some((signed, [8; 32], 1)));
    relay.restarts.set(1);
    db.execute_batch("CREATE TEMP TABLE timing(start REAL, elapsed REAL);
        CREATE TEMP TRIGGER staged AFTER INSERT ON sync_replica BEGIN INSERT INTO timing(start) VALUES(julianday('now')); END;
        CREATE TEMP TRIGGER activated AFTER UPDATE OF slot ON sync_replica BEGIN UPDATE timing SET elapsed=(julianday('now')-start)*86400000 WHERE elapsed IS NULL; END;").unwrap();
    let mut edits = vec![];
    let mut wals = vec![];
    for k in 0..5 {
        let before = pins.writes.load(Ordering::SeqCst);
        reset();
        tab.title = Some(format!("changed {k}"));
        let now = Instant::now();
        store
            .write_confirmed(vec![Op::Put(Record::Item(tab.clone()))])
            .unwrap();
        edits.push(now.elapsed().as_secs_f64() * 1000.);
        wals.push(wal());
        assert_eq!(pins.writes.load(Ordering::SeqCst), before);
        reset();
        let now = Instant::now();
        assert_eq!(run(&mut writer, &relay, A).unwrap(), Progress::Current);
        let activation: f64 = db
            .query_row(
                "SELECT elapsed FROM timing ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let writes = pins.writes.load(Ordering::SeqCst) - before;
        assert_eq!(writes, 2);
        assert_eq!(relay.commits.borrow().len(), k + 1);
        println!(
            "sync n={n} commit={} pin_writes={writes} activation_ms={activation:.1} total={:?} wal={}",
            k + 1,
            now.elapsed(),
            wal()
        );
    }
    edits.sort_by(f64::total_cmp);
    wals.sort();
    println!(
        "BENCH mode=v2 n={n} edit_ms={edits:.1?} median={:.1} wal={wals:?}",
        edits[2]
    );
}

#[derive(Default)]
struct PacedRelay {
    inner: LocalState,
    used: Cell<u64>,
    unavailable: Cell<bool>,
    reads: Cell<u32>,
    slots: Cell<u32>,
    commits: Cell<u32>,
    refuse: Cell<bool>,
    throttle: Cell<bool>,
}

impl Transport for PacedRelay {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/limits") {
            self.reads.set(self.reads.get() + 1);
            if self.unavailable.get() {
                return Err(StoreError::new("limits unavailable".into()));
            }
            return Ok(Response {
                status: 200,
                body: encode(&array(
                    [0, 0, 0, 0, 0, 0, self.used.get(), 0]
                        .map(uint)
                        .into_iter()
                        .chain([Value::Null]),
                )),
            });
        }
        if r.url.ends_with("/slot") {
            self.slots.set(self.slots.get() + 1);
            if self.throttle.take() {
                return Ok(retry(429, uint(60)));
            }
        }
        if r.url.ends_with("/commit") {
            self.commits.set(self.commits.get() + 1);
            if self.refuse.get() {
                return Ok(retry(507, Value::Null));
            }
        }
        self.inner.execute(r)
    }
}

fn paced_sender<'a>(db: &'a Connection, pins: &'a MemoryPins, now: u64) -> Replica<'a> {
    start(db, pins, A);
    let mut mac = Replica::open(db, pins).unwrap();
    mac.queue(vec![edit("one")], vec![]).unwrap();
    mac.schedule(now, false).unwrap();
    mac
}

impl PacedRelay {
    fn run(&self, mac: &mut Replica<'_>, now: u64) -> Progress {
        let client =
            SyncClient::new(self, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        mac.sync(&client, &CONTENT, &CONTENT, now, 128, &Workspace::default())
            .unwrap()
    }
}

#[test]
fn capacity_507_suspends_commits_across_reopen() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = PacedRelay::default();
    relay.refuse.set(true);
    paced_sender(&db, &pins, NOW);
    let reset = NOW + 86400 - NOW % 86400;
    for t in [3, 300, 600, 900] {
        let mut mac = Replica::open(&db, &pins).unwrap();
        assert_eq!(relay.run(&mut mac, NOW + t), Progress::Wait(reset));
        assert_eq!(mac.pending(), 1);
    }
    assert_eq!(relay.commits.get(), 1);
    assert_eq!(relay.slots.get(), 1);
    assert_eq!(relay.reads.get(), 1);
    let status = Replica::open(&db, &pins).unwrap().send_status().unwrap();
    assert_eq!(status.limit, Some(Limit::Capacity(reset)));
}

#[test]
fn slot_throttle_refreshes_limits_before_retry() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = PacedRelay::default();
    let mut mac = paced_sender(&db, &pins, NOW);
    relay.throttle.set(true);
    assert_eq!(relay.run(&mut mac, NOW + 3), Progress::Wait(NOW + 63));
    relay.used.set(50000);
    assert_eq!(
        relay.run(&mut mac, NOW + 63),
        Progress::Wait(NOW + 86400 - NOW % 86400)
    );
    assert_eq!(relay.reads.get(), 2);
    assert_eq!(relay.slots.get(), 1);
}

#[test]
fn midnight_refreshes_recent_limits_and_reserves_both_writers_acks() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = PacedRelay::default();
    let reset = NOW + 86400 - NOW % 86400;
    let mut mac = paced_sender(&db, &pins, reset - 100);
    relay.used.set(49971);
    assert_eq!(relay.run(&mut mac, reset - 97), Progress::Wait(reset));
    assert_eq!(relay.slots.get(), 0);
    relay.used.set(0);
    let Progress::Wait(at) = relay.run(&mut mac, reset) else {
        panic!()
    };
    assert!((reset + 1..=reset + 2).contains(&at));
    assert_eq!(relay.reads.get(), 2);
}

#[test]
fn idle_midnight_refreshes_even_without_a_send() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = PacedRelay::default();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let reset = NOW + 86400 - NOW % 86400;
    mac.schedule(reset - 1, false).unwrap();
    assert_eq!(relay.run(&mut mac, reset - 1), Progress::Current);
    assert_eq!(relay.run(&mut mac, reset), Progress::Current);
    assert_eq!(relay.reads.get(), 2);
}

struct Refusing<'a> {
    paced: PacedRelay,
    delay: Value,
    interrupt: Option<&'a Connection>,
    pages: Cell<u32>,
    attempts: RefCell<Vec<Vec<u8>>>,
}

impl Transport for Refusing<'_> {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/page") {
            self.pages.set(self.pages.get() + 1);
        }
        if r.url.ends_with("/commit") {
            self.attempts.borrow_mut().push(r.body.clone());
            if self.attempts.borrow().len() > 1 {
                return self.paced.execute(r);
            }
            if let Some(db) = self.interrupt {
                db.execute_batch("CREATE TEMP TRIGGER stop BEFORE INSERT ON sync_replica BEGIN SELECT RAISE(ABORT,'killed'); END;").unwrap();
            }
            return Ok(retry(507, self.delay.clone()));
        }
        self.paced.execute(r)
    }
}

fn refusing(delay: Value, interrupt: Option<&Connection>) -> Refusing<'_> {
    Refusing {
        paced: PacedRelay::default(),
        attempts: RefCell::default(),
        delay,
        interrupt,
        pages: Cell::new(0),
    }
}

const MIDNIGHT: u64 = NOW + 86400 - NOW % 86400;

#[test]
fn interrupted_after_refusal() {
    for delay in [Value::Null, uint(MIDNIGHT - NOW - 3)] {
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let relay = refusing(delay, Some(&db));
        let client =
            SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        let mut mac = paced_sender(&db, &pins, NOW);
        let result = mac.sync(
            &client,
            &CONTENT,
            &CONTENT,
            NOW + 3,
            128,
            &Workspace::default(),
        );
        assert!(result.is_err());
        db.execute_batch("DROP TRIGGER stop").unwrap();
        let mut mac = Replica::open(&db, &pins).unwrap();
        let pages = relay.pages.get();
        mac.sync(
            &client,
            &CONTENT,
            &CONTENT,
            NOW + 300,
            128,
            &Workspace::default(),
        )
        .unwrap();
        assert!(relay.pages.get() > pages);
        assert_eq!(mac.pending(), 0);
        let attempts = relay.attempts.borrow();
        assert_eq!(attempts[0], attempts[1]);
    }
}

#[test]
fn ordinary_reply_one_second_later() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = refusing(uint(MIDNIGHT - NOW - 4), None);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut mac = paced_sender(&db, &pins, NOW);
    let progress = mac
        .sync(
            &client,
            &CONTENT,
            &CONTENT,
            NOW + 3,
            128,
            &Workspace::default(),
        )
        .unwrap();
    let status = Replica::open(&db, &pins).unwrap().send_status().unwrap();
    assert_eq!(status.limit, Some(Limit::Ordinary(MIDNIGHT)));
    assert_eq!(progress, Progress::Wait(MIDNIGHT));
}

struct Edge<'a> {
    paced: PacedRelay,
    first: RefCell<Option<Response>>,
    clock: Cell<u64>,
    replied: u64,
    interrupt: Option<(&'a Connection, &'a str)>,
    pages: Cell<u32>,
    bodies: RefCell<Vec<Vec<u8>>>,
}
impl Transport for Edge<'_> {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/page") {
            self.pages.set(self.pages.get() + 1);
        }
        if r.url.ends_with("/commit") {
            self.bodies.borrow_mut().push(r.body.clone());
            if let Some(reply) = self.first.take() {
                if let Some((db, sql)) = self.interrupt {
                    db.execute_batch(sql).unwrap();
                }
                self.clock.set(self.replied);
                return Ok(reply);
            }
        }
        self.paced.execute(r)
    }
}
impl<'a> Edge<'a> {
    fn new(
        first: Response,
        sent: u64,
        replied: u64,
        interrupt: Option<(&'a Connection, &'a str)>,
    ) -> Self {
        let paced = PacedRelay::default();
        paced.inner.restarts.set(1);
        Self {
            paced,
            first: RefCell::new(Some(first)),
            clock: Cell::new(sent),
            replied,
            interrupt,
            pages: Cell::new(0),
            bodies: RefCell::default(),
        }
    }
    fn sync(&self, mac: &mut Replica<'_>) -> Result<Progress, StoreError> {
        let clock = || Ok(self.clock.get());
        let client = SyncClient::new(self, loopback(), GROUP, GENERATION, Zeroizing::new(A))
            .unwrap()
            .with_relay_clock(&clock);
        mac.sync(&client, &CONTENT, &CONTENT, 0, 128, &Workspace::default())
    }
    fn at(&self, mac: &mut Replica<'_>, t: u64) -> Progress {
        self.clock.set(t);
        self.sync(mac).unwrap()
    }
}

#[test]
fn every_failure_point_leaves_db_and_memory_consistent() {
    let abort = |on: &str| {
        format!("CREATE TEMP TRIGGER stop BEFORE {on} BEGIN SELECT RAISE(ABORT,'killed'); END;")
    };
    for (point, sql, staged) in [
        ("pace", abort("UPDATE ON sync_pace"), false),
        ("journal", abort("INSERT ON sync_replica"), false),
        ("activate", abort("UPDATE ON sync_replica"), true),
        ("pins", "CREATE TEMP TABLE unused(x)".into(), true),
    ] {
        for delay in [Value::Null, uint(MIDNIGHT - NOW - 3)] {
            let capacity = delay.is_null();
            let db = Connection::open_in_memory().unwrap();
            let pins = MemoryPins::default();
            let relay = Edge::new(retry(507, delay), NOW + 3, NOW + 3, Some((&db, &sql)));
            let mut mac = paced_sender(&db, &pins, NOW);
            if point == "pins" {
                relay.sync_until_commit(&mut mac, &pins);
            } else {
                assert!(relay.sync(&mut mac).is_err(), "{point}");
            }
            let (pages, commits) = (relay.pages.get(), relay.bodies.borrow().len());
            assert_eq!(mac.pending(), 1);
            db.execute_batch("DROP TRIGGER IF EXISTS stop").unwrap();
            relay.clock.set(NOW + 300);
            assert!(relay.sync(&mut mac).is_err());
            assert!(mac.queue(vec![edit("two")], vec![]).is_err());
            assert_eq!(
                (relay.pages.get(), relay.bodies.borrow().len()),
                (pages, commits),
                "{point}"
            );
            drop(mac);

            let mut mac = Replica::open(&db, &pins).unwrap();
            assert_eq!(mac.pending(), 1);
            let limit = mac.send_status().unwrap().limit;
            let want = if capacity {
                Limit::Capacity(MIDNIGHT)
            } else {
                Limit::Ordinary(MIDNIGHT)
            };
            assert_eq!(limit, staged.then_some(want), "{point}");
            let progress = relay.at(&mut mac, NOW + 300);
            assert!(relay.pages.get() > pages, "{point}");
            let bodies = relay.bodies.borrow();
            if staged && capacity {
                assert_eq!(
                    (progress, bodies.len(), mac.pending()),
                    (Progress::Wait(MIDNIGHT), 1, 1)
                );
            } else {
                assert_eq!(
                    (progress, bodies.len(), mac.pending()),
                    (Progress::Current, 2, 0),
                    "{point}"
                );
                assert_eq!(bodies[0] == bodies[1], !staged, "{point}");
            }
        }
    }
}
impl Edge<'_> {
    fn sync_until_commit(&self, mac: &mut Replica<'_>, pins: &MemoryPins) {
        struct Arm<'a, 'b>(&'a Edge<'b>, &'a MemoryPins);
        impl Transport for Arm<'_, '_> {
            fn execute(&self, r: Request) -> Result<Response, StoreError> {
                if r.url.ends_with("/commit") {
                    self.1.fail_after_write.store(true, Ordering::SeqCst);
                }
                self.0.execute(r)
            }
        }
        let arm = Arm(self, pins);
        let client =
            SyncClient::new(&arm, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        assert!(
            mac.sync(
                &client,
                &CONTENT,
                &CONTENT,
                NOW + 3,
                128,
                &Workspace::default()
            )
            .is_err()
        );
    }
}

#[test]
fn other_waits_keep_the_attempt() {
    for (status, delay, due) in [
        (429, uint(60), NOW + 63),
        (429, Value::Null, MIDNIGHT),
        (429, uint(MIDNIGHT - NOW - 3), MIDNIGHT),
        (409, uint(3), NOW + 6),
    ] {
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let relay = Edge::new(retry(status, delay), NOW + 3, NOW + 3, None);
        let mut mac = paced_sender(&db, &pins, NOW);
        let Progress::Wait(at) = relay.sync(&mut mac).unwrap() else {
            panic!()
        };
        assert!((due..=due + 2).contains(&at), "{status}");
        drop(mac);
        let mut mac = Replica::open(&db, &pins).unwrap();
        assert_eq!(relay.at(&mut mac, NOW + 4), Progress::Wait(at));
        assert_eq!(relay.bodies.borrow().len(), 1);
        relay.at(&mut mac, at + 3);
        let bodies = relay.bodies.borrow();
        assert_eq!(bodies.len(), 2, "{status}");
        assert_eq!(bodies[0], bodies[1], "{status}");
        assert_eq!(mac.pending(), 0);
    }
}

#[test]
fn ordinary_refusal_rereads_limits_before_the_next_send() {
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let relay = Edge::new(retry(507, uint(MIDNIGHT - NOW - 3)), NOW + 3, NOW + 3, None);
    let mut mac = paced_sender(&db, &pins, NOW);
    assert_eq!(relay.sync(&mut mac).unwrap(), Progress::Wait(MIDNIGHT));
    relay.paced.used.set(50000);
    assert_eq!(relay.at(&mut mac, NOW + 300), Progress::Wait(MIDNIGHT));
    assert_eq!(
        (relay.paced.reads.get(), relay.bodies.borrow().len()),
        (2, 1)
    );
}

#[test]
fn refused_edit_is_bundled_with_later_edits() {
    for reopen in [false, true] {
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let relay = Edge::new(retry(507, Value::Null), NOW + 3, NOW + 3, None);
        let mut mac = paced_sender(&db, &pins, NOW);
        assert_eq!(relay.sync(&mut mac).unwrap(), Progress::Wait(MIDNIGHT));
        if reopen {
            drop(mac);
            mac = Replica::open(&db, &pins).unwrap();
        }
        mac.queue(vec![edit("two")], vec![]).unwrap();
        for t in [0, 5] {
            relay.at(&mut mac, MIDNIGHT + t);
        }
        assert_eq!(
            (relay.bodies.borrow().len(), mac.pending()),
            (2, 0),
            "{reopen}"
        );
    }
}

#[test]
fn creator_splits_publication() {
    publish_tabs(400, false);
}

#[test]
#[ignore]
fn measure_creator_wal() {
    publish_tabs(4000, true);
}

fn publish_tabs(n: usize, measure: bool) {
    use ararat_core::sync::initial::Choices;
    struct Relay {
        inner: LocalState,
        db: Connection,
        path: std::path::PathBuf,
    }
    impl Transport for Relay {
        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            if request.url.ends_with("/slot") {
                let count = self.inner.commits.borrow().len();
                if count > 0 {
                    println!(
                        "commit={count} wal={}",
                        std::fs::metadata(&self.path).unwrap().len()
                    );
                }
                assert_eq!(
                    self.db
                        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r
                            .get::<_, i64>(0))
                        .unwrap(),
                    0
                );
            }
            self.inner.execute(request)
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let backup = dir.path().join("backup");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    let relay = Relay {
        inner: LocalState::default(),
        db: Connection::open(&path).unwrap(),
        path: dir.path().join("store-wal"),
    };
    relay.inner.restarts.set(1);
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let head = joined_head(&epoch, &genesis.keys.signing);
    relay.inner.origin.replace(Some((head, epoch.base(), 1)));
    let client = SyncClient::new(
        &relay,
        loopback(),
        epoch.group(),
        GENERATION,
        genesis.keys.signing.clone(),
    )
    .unwrap();
    let (mut local, _) = archive_fixture();
    local.create_tab("w", "https://bench.test").unwrap();
    let tab = local.items[local.selected("w").unwrap()].clone();
    for i in 1..n {
        let mut item = tab.clone();
        item.id = format!("tab-{i:06}");
        item.membership.order = format!("a{i:06}V");
        local.last_selected.insert(item.id.clone(), NOW * 1000);
        local.items.insert(item.id.clone(), item);
    }
    store.write_confirmed(local.to_ops()).unwrap();
    store.sync_backup(backup.clone()).unwrap();
    let choices = Choices::default();
    let creator = Creator::verify(&client, &epoch, &genesis.secrets.content).unwrap();
    let preview = creator.preview(&backup, &choices).unwrap();
    creator
        .install(&store, &backup, &choices, preview.approved_content)
        .unwrap();
    assert_eq!(store.replica_pending().unwrap().edits, 1);
    let read =
        ararat_core::sync::crypto::epoch_key(&genesis.secrets.content, epoch.group(), 1, "relay");
    relay
        .db
        .execute_batch("PRAGMA wal_autocheckpoint=0")
        .unwrap();
    let mut replica = Replica::open(&relay.db, pins.as_ref()).unwrap();
    let ws = replica.local_workspace().unwrap();
    let mut now = NOW;
    loop {
        match replica.sync(&client, &genesis.secrets.content, &read, now, 128, &ws).unwrap() {
            Progress::Current => break,
            Progress::Wait(next) if next > now && next < NOW + 3600 => now = next,
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(replica.pending(), 0);
    let count = relay.inner.commits.borrow().len();
    assert!(count > 1, "{count}");
    if !measure {
        return;
    }
    println!(
        "commit={count} wal={}",
        std::fs::metadata(&relay.path).unwrap().len()
    );
}

#[test]
fn creator_keeps_excluded_space_and_tab_through_edits_and_receive() {
    use ararat_core::{
        model::{Op, Record},
        sync::initial::Choices,
    };
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let relay = LocalState::default();
    let head = joined_head(&epoch, &genesis.keys.signing);
    relay.origin.replace(Some((head, epoch.base(), 1)));
    let client = SyncClient::new(
        &relay,
        loopback(),
        epoch.group(),
        GENERATION,
        genesis.keys.signing.clone(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    let backup = dir.path().join("backup");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
    let (mut local, _) = archive_fixture();
    local.create_tab("w", "https://kept.test").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    local.create_space("w", "Private", "private").unwrap();
    store.write_confirmed(local.to_ops()).unwrap();
    store.sync_backup(backup.clone()).unwrap();
    let mut choices = Choices::default();
    choices.keep_local.insert(Key::v1("item", &id));
    choices.keep_local.insert(Key::v1("space", "private"));
    let creator = || Creator::verify(&client, &epoch, &genesis.secrets.content).unwrap();
    let preview = creator().preview(&backup, &choices).unwrap();
    local.create_tab("w", "https://later.test").unwrap();
    store.write_confirmed(local.to_ops()).unwrap();
    assert!(
        creator()
            .install(&store, &backup, &choices, preview.approved_content)
            .is_err()
    );
    assert!(!store.replica_active());
    assert!(
        store
            .replica_local()
            .unwrap()
            .items
            .contains_key(local.selected("w").unwrap())
    );
    let backup = dir.path().join("updated");
    store.sync_backup(backup.clone()).unwrap();
    let preview = creator().preview(&backup, &choices).unwrap();
    creator()
        .install(&store, &backup, &choices, preview.approved_content)
        .unwrap();
    let private = preview.mapping.id("private");
    assert!(
        store
            .replica_local()
            .unwrap()
            .spaces
            .iter()
            .any(|s| s.id == private)
    );
    let kept = preview.mapping.id(&id);
    let mut item = store.replica_local().unwrap().items[&kept].clone();
    item.title = Some("Edited after install".into());
    store
        .write_confirmed(vec![Op::Put(Record::Item(item))])
        .unwrap();
    let read =
        ararat_core::sync::crypto::epoch_key(&genesis.secrets.content, epoch.group(), 1, "relay");
    store
        .with_replica(|replica| {
            let ws = replica.local_workspace()?;
            assert_eq!(replica.pending(), 1);
            assert_eq!(
                replica.sync(&client, &genesis.secrets.content, &read, NOW, 128, &ws)?,
                Progress::Current
            );
            let winners = replica.state().winners();
            assert!(!winners.contains_key(&Key::v1("item", &id)));
            assert!(!winners.contains_key(&Key::v1("item", &kept)));
            let after = replica.local_workspace()?;
            assert_eq!(
                after.items[&kept].title.as_deref(),
                Some("Edited after install")
            );
            let mut before = after.clone();
            before.items.remove(&kept);
            let mut incoming = after.clone();
            incoming.items.get_mut(&kept).unwrap().title = Some("Shared".into());
            replica.queue_workspace(&before, &incoming)?;
            assert_eq!(
                replica.sync(&client, &genesis.secrets.content, &read, NOW, 128, &after)?,
                Progress::Current
            );
            assert!(
                replica
                    .state()
                    .winners()
                    .contains_key(&Key::v1("item", &kept))
            );
            assert_eq!(
                replica.local_workspace()?.items[&kept].title.as_deref(),
                Some("Edited after install")
            );
            Ok(())
        })
        .unwrap();
}

#[test]
fn offline_restore_loses_to_archive_expiry() {
    received_deletion(true, false, false);
}

#[test]
fn offline_restore_loses_to_clear_archive() {
    received_deletion(true, true, false);
}

#[test]
fn offline_rename_loses_without_notice() {
    received_deletion(false, true, false);
}

#[test]
fn committed_restore_followed_by_deletion_has_no_notice() {
    received_deletion(true, false, true);
}

fn received_deletion(restore: bool, clear: bool, committed: bool) {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    ws.create_tab("w", "https://due.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    ws.items.get_mut(&tab).unwrap().title = Some("Notes".into());
    let (a, b) = (
        Connection::open_in_memory().unwrap(),
        Connection::open_in_memory().unwrap(),
    );
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let (ca, cb) = (client(A), client(B));
    let mut ma = Replica::open(&a, &pa).unwrap();
    let mut mb = Replica::open(&b, &pb).unwrap();
    ma.queue_workspace(&Workspace::default(), &ws).unwrap();
    let live = ws.clone();
    ws.archive_item(&tab).unwrap();
    ma.queue_workspace(&live, &ws).unwrap();
    ma.sync(&ca, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    let due = NOW + 365 * 86400;
    mb.sync(&cb, &CONTENT, &CONTENT, due - 100, 128, &ws)
        .unwrap();
    let mut local = ws.clone();
    if restore {
        local.restore_item("w", &tab).unwrap();
    } else {
        local.items.get_mut(&tab).unwrap().title = Some("Changed".into());
    }
    ma.queue_workspace(&ws, &local).unwrap();
    if committed {
        ma.sync(&ca, &CONTENT, &CONTENT, due - 80, 128, &local)
            .unwrap();
        assert_eq!(ma.pending(), 0);
        mb.sync(&cb, &CONTENT, &CONTENT, due - 70, 128, &local)
            .unwrap();
    }
    if clear {
        mb.clear_archive(std::slice::from_ref(&tab)).unwrap();
    } else if committed {
        mb.queue(
            vec![Operation {
                key: Key::v1("item", &tab),
                verb: Verb::Delete,
                body: None,
            }],
            vec![],
        )
        .unwrap();
    }
    relay.relay_time.set(due);
    mb.sync(&cb, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
    assert_eq!(mb.archive_removals().unwrap(), usize::from(!clear && !committed));
    ma.sync(&ca, &CONTENT, &CONTENT, due + 60, 128, &local)
        .unwrap();
    assert!(mb.notices().is_empty());
    let mut reopened = Replica::open(&a, &pa).unwrap();
    assert!(!reopened.workspace(&local).unwrap().items.contains_key(&tab));
    assert_eq!(reopened.pending(), 0);
    if restore && !committed {
        assert_eq!(
            reopened.notices(),
            &[Notice::RestoreDiscarded {
                key: Key::v1("item", &tab),
                title: "Notes".into(),
                url: Some("https://due.test".into()),
                reason: RestoreLoss::RemoteDeletion,
            }]
        );
    } else {
        assert!(reopened.notices().is_empty());
    }
    if restore && !committed {
        let removed = usize::from(!clear);
        assert_eq!(reopened.archive_removals().unwrap(), removed);
        reopened.dismiss_restores(reopened.restore_offset(), 1).unwrap();
        assert_eq!(reopened.archive_removals().unwrap(), removed);
    }
    assert!(Replica::open(&a, &pa).unwrap().notices().is_empty());
}

mod restore_notices {
    use super::*;
    use ararat_core::model::SplitSide;

    struct Pair {
        a: Connection,
        b: Connection,
        pa: MemoryPins,
        pb: MemoryPins,
        relay: LocalState,
    }
    impl Pair {
        fn new(shared: &Workspace) -> Self {
            Self::with_database(shared, Connection::open_in_memory().unwrap())
        }
        fn with_database(shared: &Workspace, a: Connection) -> Self {
            let relay = LocalState::default();
            relay.restarts.set(1);
            let p = Pair {
                a,
                b: Connection::open_in_memory().unwrap(),
                pa: MemoryPins::default(),
                pb: MemoryPins::default(),
                relay,
            };
            start(&p.a, &p.pa, A);
            start(&p.b, &p.pb, B);
            Replica::open(&p.a, &p.pa)
                .unwrap()
                .queue_workspace(&Workspace::default(), shared)
                .unwrap();
            p.sync(true, NOW, shared);
            p.sync(false, NOW + 1, shared);
            p
        }
        fn sync(&self, first: bool, at: u64, ws: &Workspace) {
            let (db, pins, key) = if first {
                (&self.a, &self.pa, A)
            } else {
                (&self.b, &self.pb, B)
            };
            let client = SyncClient::new(
                &self.relay,
                loopback(),
                GROUP,
                GENERATION,
                Zeroizing::new(key),
            )
            .unwrap();
            assert_eq!(
                Replica::open(db, pins)
                    .unwrap()
                    .sync(&client, &CONTENT, &CONTENT, at, 128, ws)
                    .unwrap(),
                Progress::Current
            );
        }
        fn delete(&self, ids: &[String], ws: &Workspace) {
            Replica::open(&self.b, &self.pb)
                .unwrap()
                .queue(
                    ids.iter()
                        .map(|id| Operation {
                            key: Key::v1("item", id),
                            verb: Verb::Delete,
                            body: None,
                        })
                        .collect(),
                    vec![],
                )
                .unwrap();
            self.sync(false, NOW + 2, ws);
        }
        fn edits(&self, steps: &[Workspace]) {
            for pair in steps.windows(2) {
                Replica::open(&self.a, &self.pa)
                    .unwrap()
                    .queue_workspace(&pair[0], &pair[1])
                    .unwrap();
            }
        }
        fn result(&self, at: u64, ws: &Workspace) -> Vec<(String, Option<String>)> {
            self.sync(true, at, ws);
            Replica::open(&self.a, &self.pa)
                .unwrap()
                .notices()
                .iter()
                .map(|n| match n {
                    Notice::RestoreDiscarded { title, url, .. } => (title.clone(), url.clone()),
                    other => panic!("{other:?}"),
                })
                .collect()
        }
    }
    #[test]
    fn little_window_reaches_the_peer_with_no_spaces_on_either_mac() {
        let mut before = Workspace::default();
        before.profile_bindings.insert("Default".into(), PROFILE);
        before.profile_names.insert(
            "Default".into(),
            ProfileName { name: "Home".into(), user_renamed: true },
        );
        let pair = Pair::new(&before);
        let mut closed = before.clone();
        closed.archive_little_window("w", &Default::default(), "https://little.test", "Little").unwrap();
        let id = closed.archive()[0].id.clone();
        pair.edits(&[before.clone(), closed.clone()]);
        pair.sync(true, NOW + 2, &closed);
        pair.sync(false, NOW + 3, &before);
        let peer = Replica::open(&pair.b, &pair.pb).unwrap().workspace(&before).unwrap();
        assert_eq!(peer.archive()[0].id, id);
        assert_eq!(peer.archive()[0].display_title(), "Little");
    }

    fn calm(ws: &mut Workspace) {
        ws.last_selected.clear();
    }
    fn tab(ws: &mut Workspace, url: &str, title: &str) -> String {
        ws.create_tab("w", url).unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        ws.items.get_mut(&id).unwrap().title = Some(title.into());
        id
    }
    struct Conflict<'a>(&'a LocalState, RefCell<Option<Vec<u8>>>);
    impl Transport for Conflict<'_> {
        fn execute(&self, r: Request) -> Result<Response, StoreError> {
            if r.url.ends_with("/commit") {
                let mut first = self.1.borrow_mut();
                if first.is_none() {
                    *first = Some(r.body);
                    return Err(StoreError::new("request lost".into()));
                }
                if first.as_ref() == Some(&r.body) {
                    return Ok(retry(409, Value::Null));
                }
            }
            self.0.execute(r)
        }
    }

    #[test]
    fn conflict_empties_the_queue_after_a_lost_rename_or_restore() {
        for restore in [false, true] {
            let (ws, id) = archive_fixture();
            let p = Pair::new(&ws);
            let mut next = ws.clone();
            if restore {
                next.restore_item("w", &id).unwrap();
                next.last_selected = ws.last_selected.clone();
            } else {
                next.items.get_mut(&id).unwrap().title = Some("Renamed".into());
            }
            p.edits(&[ws.clone(), next.clone()]);
            let relay = Conflict(&p.relay, RefCell::default());
            let c =
                SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            let run = |at| {
                Replica::open(&p.a, &p.pa).unwrap().sync(
                    &c,
                    &CONTENT,
                    &CONTENT,
                    NOW + at,
                    128,
                    &next,
                )
            };
            assert!(run(2).is_err());
            p.delete(&[id], &ws);
            for at in [60, 120] {
                assert_eq!(run(at).unwrap(), Progress::Current);
                let mac = Replica::open(&p.a, &p.pa).unwrap();
                assert_eq!(mac.pending(), 0);
                assert_eq!(mac.notices().len(), usize::from(restore));
            }
        }
    }

    #[test]
    fn deletion_of_a_held_restore_notifies_once() {
        let (ws, id) = archive_fixture();
        let p = Pair::new(&ws);
        let mut next = ws.clone();
        next.restore_item("w", &id).unwrap();
        next.items.get_mut(&id).unwrap().membership.parent = Some("unknown".into());
        next.items.get_mut(&id).unwrap().title = Some("Recovered".into());
        next.last_selected = ws.last_selected.clone();
        p.edits(&[ws.clone(), next.clone()]);
        p.sync(true, NOW + 1, &next);
        assert_eq!(Replica::open(&p.a, &p.pa).unwrap().pending(), 1);
        p.delete(&[id], &ws);
        for at in [3, 4] {
            assert_eq!(
                p.result(NOW + at, &next),
                vec![("Recovered".into(), Some("https://archive.test".into()))]
            );
            assert_eq!(Replica::open(&p.a, &p.pa).unwrap().pending(), 0);
        }
    }

    #[test]
    fn queued_move_and_nested_creation_survive_deleted_destination() {
        for nested in [false, true] {
            let (mut ws, _) = archive_fixture();
            let id = tab(&mut ws, "https://free.test", "Free");
            ws.create_folder("target", "Target", &ws.spaces[0].pinned.clone(), 0, &[])
                .unwrap();
            let p = Pair::new(&ws);
            let mut one = ws.clone();
            if nested {
                one.create_folder("inner", "Inner", "target", 0, &[])
                    .unwrap();
            }
            let mut two = one.clone();
            two.move_item(&id, if nested { "inner" } else { "target" }, 0, true)
                .unwrap();
            p.edits(&[ws.clone(), one, two.clone()]);
            p.delete(&["target".into()], &ws);
            p.sync(true, NOW + 3, &two);
            p.sync(false, NOW + 4, &ws);
            let a = Replica::open(&p.a, &p.pa).unwrap();
            let b = Replica::open(&p.b, &p.pb).unwrap();
            assert_eq!(a.pending(), 0);
            assert_eq!(a.state().winners(), b.state().winners());
            let view = b.workspace(&ws).unwrap();
            let root = if nested { "inner" } else { &id };
            assert_eq!(
                view.items[root].membership.parent.as_ref(),
                Some(&ws.spaces[0].today)
            );
            if nested {
                assert_eq!(view.items[&id].membership.parent.as_deref(), Some("inner"));
            }
        }
    }

    #[test]
    fn empty_clear_refreshes_the_item_restored_on_the_peer() {
        let (ws, id) = archive_fixture();
        let p = Pair::new(&ws);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("replica");
        let pins = Arc::new(Names::default());
        let (store, local) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        start(&Connection::open(&path).unwrap(), &pins.0.pins, B);
        drop(store);
        let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
        let client =
            SyncClient::new(&p.relay, loopback(), GROUP, GENERATION, Zeroizing::new(B)).unwrap();
        let run = |at| {
            store
                .with_replica(|r| r.sync(&client, &CONTENT, &CONTENT, at, 128, &local))
                .unwrap()
        };
        assert_eq!(run(NOW + 1), Progress::Current);
        store
            .with_replica(|r| r.clear_archive(std::slice::from_ref(&id)))
            .unwrap();
        let mut restored = ws.clone();
        restored.restore_item("w", &id).unwrap();
        p.edits(&[ws, restored.clone()]);
        p.sync(true, NOW + 2, &restored);
        assert_eq!(run(NOW + 3), Progress::Current);
        let local = store.with_replica(|r| r.local_workspace()).unwrap();
        assert!(local.items.contains_key(&id) && !local.is_archived(&id));
    }

    #[test]
    fn clear_after_a_hold_excludes_its_own_expired_tab_from_pending() {
        let (mut ws, archived) = archive_fixture();
        let id = tab(&mut ws, "https://expired.test", "Expired");
        let other = tab(&mut ws, "https://other.test", "Current");
        ws.last_selected.insert(id.clone(), 1);
        ws.last_selected.insert(other, NOW * 1000);
        let p = Pair::new(&ws);
        let mut bad = ws.clone();
        bad.items.get_mut(&archived).unwrap().membership.parent = Some("unknown".into());
        p.edits(&[ws.clone(), bad]);
        let mut writer = Replica::open(&p.a, &p.pa).unwrap();
        writer.clear_archive(std::slice::from_ref(&id)).unwrap();
        writer
            .queue(vec![edit("dependent")], vec![Key::v1("item", &archived)])
            .unwrap();
        p.sync(true, NOW + 2, &ws);
        let writer = Replica::open(&p.a, &p.pa).unwrap();
        assert_eq!(writer.pending(), 2);
        assert_eq!(writer.send_status().unwrap().limit, Some(Limit::Validation));
        assert!(!writer.workspace(&ws).unwrap().items.contains_key(&id));
        assert!(
            !writer
                .state()
                .winners()
                .contains_key(&edit("dependent").key)
        );
    }

    #[test]
    fn a_hold_does_not_start_the_send_window_for_later_edits() {
        let (ws, id) = archive_fixture();
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        start(&db, &pins, A);
        let relay = PacedRelay::default();
        relay.inner.restarts.set(1);
        let c = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        let run = |now| {
            Replica::open(&db, &pins)
                .unwrap()
                .sync(&c, &CONTENT, &CONTENT, now, 128, &ws)
                .unwrap()
        };
        let mut mac = Replica::open(&db, &pins).unwrap();
        mac.queue_workspace(&Workspace::default(), &ws).unwrap();
        assert_eq!(run(NOW), Progress::Current);
        let mut bad = ws.clone();
        bad.items.get_mut(&id).unwrap().membership.parent = Some("unknown".into());
        let mut mac = Replica::open(&db, &pins).unwrap();
        mac.queue_workspace(&ws, &bad).unwrap();
        mac.schedule(NOW + 1, false).unwrap();
        assert_eq!(run(NOW + 20), Progress::Current);
        let before = relay.commits.get();
        for n in 0..10 {
            let mut mac = Replica::open(&db, &pins).unwrap();
            mac.queue(vec![edit(&format!("typed{n}"))], vec![]).unwrap();
            mac.schedule(NOW + 100 + n, false).unwrap();
            assert!(matches!(run(NOW + 100 + n), Progress::Wait(_)));
        }
        assert_eq!(run(NOW + 130), Progress::Current);
        assert_eq!(relay.commits.get() - before, 1);
        assert_eq!(Replica::open(&db, &pins).unwrap().pending(), 1);
    }

    #[test]
    fn latest_restore_and_title_win() {
        use ararat_core::model::ItemKind;
        enum Step {
            Restore,
            Rename,
            RestoreAgain,
            Archive,
            Close,
            Delete,
            Purge,
        }
        use Step::*;
        for (steps, title, saved, expected) in [
            (
                vec![Restore, Rename],
                Some("Notes"),
                Some("Saved"),
                Some("Renamed"),
            ),
            (
                vec![Restore, Archive, RestoreAgain],
                Some("Notes"),
                None,
                Some("Second"),
            ),
            (vec![Restore, Archive], None, None, None),
            (vec![Restore, Close], None, None, None),
            (vec![Restore, Archive, Purge], None, None, None),
            (vec![Restore, Delete], None, None, None),
            (vec![Restore], Some("Notes"), Some("Saved"), Some("Notes")),
            (vec![Restore], None, Some("Saved"), Some("Saved")),
            (vec![Restore], None, None, Some("https://due.test")),
        ] {
            let (mut ws, _) = archive_fixture();
            let id = tab(&mut ws, "https://due.test", "Notes");
            let item = ws.items.get_mut(&id).unwrap();
            if let ItemKind::Tab { saved_title, .. } = &mut item.kind {
                *saved_title = saved.map(String::from);
            }
            item.title = title.map(String::from);
            ws.archive_item(&id).unwrap();
            let p = Pair::new(&ws);
            let mut local = ws.clone();
            for step in steps {
                let before = local.clone();
                match step {
                    Archive => {
                        local.archive_item(&id).unwrap();
                    }
                    Close => {
                        local.close_item(&id).unwrap();
                    }
                    Purge => {
                        local.delete_archive_item(&id).unwrap();
                    }
                    Delete => {
                        local.items.remove(&id);
                    }
                    Rename => local.items.get_mut(&id).unwrap().title = Some("Renamed".into()),
                    Restore | RestoreAgain => {
                        local.restore_item("w", &id).unwrap();
                        if matches!(step, RestoreAgain) {
                            local.items.get_mut(&id).unwrap().title = Some("Second".into());
                        }
                    }
                }
                Replica::open(&p.a, &p.pa)
                    .unwrap()
                    .queue_workspace(&before, &local)
                    .unwrap();
            }
            p.delete(std::slice::from_ref(&id), &ws);
            let got = p.result(NOW + 3, &local);
            assert_eq!(
                got,
                expected
                    .into_iter()
                    .map(|title| (title.to_owned(), Some("https://due.test".into())))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn row_without_the_senders_clock_stays_pending() {
        let (ws, _) = archive_fixture();
        let p = Pair::new(&ws);
        let id = &ws.spaces[0].id;
        let mut mac = Replica::open(&p.a, &p.pa).unwrap();
        mac.queue(
            vec![Operation {
                key: Key::v1("space", id),
                verb: Verb::Delete,
                body: None,
            }],
            vec![],
        )
        .unwrap();
        p.sync(true, NOW + 2, &ws);
        assert_eq!(p.relay.commits.borrow().len(), 2);
        let mut stale = edit(id);
        stale.key = Key::v1("ext_space_test", id);
        let mut mac = Replica::open(&p.a, &p.pa).unwrap();
        mac.queue(vec![stale], vec![]).unwrap();
        mac.queue(vec![edit("independent")], vec![]).unwrap();
        p.sync(true, NOW + 3, &ws);
        p.sync(false, NOW + 4, &ws);
        assert_eq!(Replica::open(&p.a, &p.pa).unwrap().pending(), 1);
        assert!(
            Replica::open(&p.b, &p.pb)
                .unwrap()
                .state()
                .winners()
                .contains_key(&edit("independent").key)
        );
    }

    #[test]
    fn orphaned_values_are_dropped_and_invalid_edits_do_not_block_sync() {
        let (ws, id) = archive_fixture();
        let p = Pair::new(&ws);
        let mut mac = Replica::open(&p.a, &p.pa).unwrap();
        let mut orphan = edit("missing");
        orphan.key = Key::v1("ext_item_example", "missing");
        mac.queue(vec![orphan, edit("kept")], vec![]).unwrap();
        let mut bad = ws.clone();
        bad.items.get_mut(&id).unwrap().membership.parent = Some("missing".into());
        mac.queue_workspace(&ws, &bad).unwrap();
        mac.queue(vec![edit("later")], vec![]).unwrap();
        p.sync(true, NOW + 1, &ws);
        p.sync(false, NOW + 2, &ws);
        let mut peer = Replica::open(&p.b, &p.pb).unwrap();
        for key in ["kept", "later"] {
            assert!(peer.state().winners().contains_key(&edit(key).key));
        }
        peer.queue(vec![edit("return")], vec![]).unwrap();
        p.sync(false, NOW + 3, &ws);
        p.sync(true, NOW + 4, &ws);
        let mac = Replica::open(&p.a, &p.pa).unwrap();
        assert_eq!(mac.pending(), 1);
        assert!(mac.state().winners().contains_key(&edit("return").key));
    }

    #[test]
    fn large_clear_keeps_deleted_panes_off_both_macs_after_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = Store::open(&dir.path().join("preview")).unwrap();
        for (count, offset) in [
            (65, 0), (65, 62), (66, 0), (66, 62), (66, 63),
            (129, 0), (129, 62), (129, 63), (129, 126),
        ] {
            let (mut ws, template) = archive_fixture();
            let left = tab(&mut ws, "https://left.test", "Left");
            let right = tab(&mut ws, "https://right.test", "Right");
            ws.make_split(&right, &left, SplitSide::Right).unwrap();
            let split = ws.outermost_split(&left).unwrap();
            ws.archive_item(&split).unwrap();
            let time = ws.items[&split].lifecycle_changed_at;
            let original = ws.items.remove(&template).unwrap();
            for i in 0..count - 3 {
                let mut item = original.clone();
                item.id = format!("tab-{i}");
                item.lifecycle_changed_at = if i < offset { time + 1 } else { time - 1 };
                ws.items.insert(item.id.clone(), item);
            }
            calm(&mut ws);
            let ids = store.replica_clear_preview(ws.clone(), Some(&ws.spaces[0].profile));
            assert_eq!(ids.len(), count);
            assert_eq!(ids[offset], split);
            let p = Pair::new(&ws);
            let start = p.relay.commits.borrow().len();
            let mut writer = Replica::open(&p.a, &p.pa).unwrap();
            writer.clear_archive(&ids).unwrap();
            p.relay.lose_commit_reply.set(true);
            let client = SyncClient::new(&p.relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            assert_eq!(writer.sync(&client, &CONTENT, &CONTENT, NOW + 2, 128, &ws).unwrap_err().0, "reply lost");
            drop(writer);
            p.relay.restarts.set(0);
            p.sync(true, NOW + 3, &ws);
            p.sync(false, NOW + 4, &ws);
            let mut written = std::collections::HashSet::new();
            for commit in &p.relay.commits.borrow()[start..] {
                assert!(encode(commit).len() <= LOG_LIMIT);
                for write in commit_fields(commit)[5].as_array().unwrap() {
                    assert!(written.insert(tuple::<2>(write)[0].as_bytes().unwrap().clone()));
                }
            }
            assert_eq!(written.len(), count);
            for mac in [Replica::open(&p.a, &p.pa).unwrap(), Replica::open(&p.b, &p.pb).unwrap()] {
                let view = mac.workspace(&ws).unwrap();
                for id in &ids {
                    assert!(!view.items.contains_key(id), "{count} IDs, split at {offset}, retained {id}");
                }
            }
        }
    }

    #[test]
    fn large_clear_removes_nested_folders_and_spares_an_unlisted_pane() {
        let (mut ws, template) = archive_fixture();
        let original = ws.items.remove(&template).unwrap();
        for i in 0..61 {
            let mut item = original.clone();
            item.id = format!("tab-{i}");
            ws.items.insert(item.id.clone(), item);
        }
        ws.create_folder("outer", "Outer", "home:pinned", 0, &[]).unwrap();
        ws.create_folder("sub", "Sub", "outer", 0, &[]).unwrap();
        let outer = ws.items.get_mut("outer").unwrap();
        outer.lifecycle = ararat_core::model::Lifecycle::Archived;
        outer.archive = original.archive;
        let left = tab(&mut ws, "https://left.test", "Left");
        let right = tab(&mut ws, "https://right.test", "Right");
        ws.make_split(&right, &left, SplitSide::Right).unwrap();
        let split = ws.outermost_split(&left).unwrap();
        ws.archive_item(&split).unwrap();
        calm(&mut ws);
        let mut ids: Vec<_> = (0..61).map(|i| format!("tab-{i}")).collect();
        ids.extend([split, left, "outer".into(), "sub".into()]);
        let p = Pair::new(&ws);
        Replica::open(&p.a, &p.pa).unwrap().clear_archive(&ids).unwrap();
        p.sync(true, NOW + 2, &ws);
        p.sync(false, NOW + 3, &ws);
        for mac in [Replica::open(&p.a, &p.pa).unwrap(), Replica::open(&p.b, &p.pb).unwrap()] {
            let view = mac.workspace(&ws).unwrap();
            assert_eq!(view.items[&right].membership.parent.as_deref(), Some("home:today"));
            assert!(ids.iter().all(|id| !view.items.contains_key(id)));
        }
    }

    #[test]
    fn restored_container_notifies_only_its_tabs() {
        for (folder, clear) in [(false, false), (false, true), (true, false)] {
            let (mut ws, archived) = archive_fixture();
            let one = tab(&mut ws, "https://one.test", "One");
            let two = tab(&mut ws, "https://two.test", "Two");
            let root = if folder {
                ws.create_folder(
                    "folder",
                    "Group",
                    &ws.spaces[0].pinned.clone(),
                    0,
                    &[one.clone(), two.clone()],
                )
                .unwrap();
                let archive = ws.items[&archived].archive.clone();
                let item = ws.items.get_mut("folder").unwrap();
                item.lifecycle = ararat_core::model::Lifecycle::Archived;
                item.archive = archive;
                "folder".to_owned()
            } else {
                ws.make_split(&two, &one, SplitSide::Right).unwrap();
                let split = ws.outermost_split(&one).unwrap();
                ws.archive_item(&split).unwrap();
                split
            };
            calm(&mut ws);
            let p = Pair::new(&ws);
            let mut restored = ws.clone();
            if folder {
                let item = restored.items.get_mut(&root).unwrap();
                item.lifecycle = ararat_core::model::Lifecycle::Open;
                item.archive = None;
            } else {
                restored.restore_item("w", &root).unwrap();
            }
            calm(&mut restored);
            p.edits(&[ws.clone(), restored.clone()]);
            let ids = [root, one, two];
            if clear {
                Replica::open(&p.b, &p.pb)
                    .unwrap()
                    .clear_archive(&ids)
                    .unwrap();
                p.sync(false, NOW + 2, &ws);
            } else {
                p.delete(&ids, &ws);
            }
            let mut got = p.result(NOW + 3, &restored);
            got.sort();
            assert_eq!(
                got,
                [
                    ("One".into(), Some("https://one.test".into())),
                    ("Two".into(), Some("https://two.test".into()))
                ]
            );
        }
    }

    struct Hook<'a>(&'a LocalState, RefCell<Option<Box<dyn FnOnce() + 'a>>>);
    impl Transport for Hook<'_> {
        fn execute(&self, r: Request) -> Result<Response, StoreError> {
            let page = r.url.ends_with("/page");
            let reply = self.0.execute(r);
            if page && let Some(f) = self.1.borrow_mut().take() {
                f()
            }
            reply
        }
    }

    #[derive(Default)]
    struct Names(Crash);
    impl PinStorage for Names {
        fn allocate_profiles(
            &self,
            n: u64,
            _: Vec<String>,
            _: Vec<String>,
        ) -> Result<Vec<String>, StoreError> {
            Ok((0..n).map(|i| format!("Sync-{i}")).collect())
        }
        fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
            self.0.read()
        }
        fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<(), StoreError> {
            self.0.compare_and_set(old, new)
        }
    }
    fn store_case(during: bool, crash: Option<bool>, expiry: bool, selected: bool) -> (Vec<Notice>, bool, bool) {
        let (mut ws, _) = archive_fixture();
        let other = tab(&mut ws, "https://other.test", "Other");
        let id = tab(&mut ws, "https://due.test", "Notes");
        let live = ws.clone();
        ws.archive_item(&id).unwrap();
        let relay = LocalState::default();
        relay.restarts.set(1);
        let client =
            |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
        let source = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        start(&source, &pins, A);
        let mut peer = Replica::open(&source, &pins).unwrap();
        peer.queue_workspace(&Workspace::default(), &live).unwrap();
        peer.queue_workspace(&live, &ws).unwrap();
        peer.sync(&client(A), &CONTENT, &CONTENT, NOW, 128, &ws)
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("replica");
        let own = Arc::new(Names::default());
        let (store, local) = Store::open_pinned(&path, None, own.clone()).unwrap();
        start(&Connection::open(&path).unwrap(), &own.0.pins, B);
        drop(store);
        let (store, _) = Store::open_pinned(&path, None, own.clone()).unwrap();
        store
            .with_replica(|r| r.sync(&client(B), &CONTENT, &CONTENT, NOW, 128, &local))
            .unwrap();
        drop(store);
        let (store, mut local) = Store::open_pinned(&path, None, own.clone()).unwrap();
        assert!(local.is_archived(&id));
        let mut ops = local.restore_item("w", &id).unwrap();
        if !selected {
            ops.extend(local.select_item("w", &other).unwrap());
        }
        if !during {
            store.write_confirmed(ops.clone()).unwrap();
        }
        let at = if expiry {
            NOW + 365 * 86400
        } else {
            peer.clear_archive(std::slice::from_ref(&id)).unwrap();
            NOW + 1
        };
        relay.relay_time.set(at);
        peer.sync(&client(A), &CONTENT, &CONTENT, at, 128, &ws)
            .unwrap();
        let write = || {
            if during {
                store.write_confirmed(ops).unwrap()
            }
        };
        let hook = Hook(&relay, RefCell::new(Some(Box::new(write))));
        let c = SyncClient::new(&hook, loopback(), GROUP, GENERATION, Zeroizing::new(B)).unwrap();
        match crash {
            Some(true) => own.0.pins.fail_after_write.store(true, Ordering::SeqCst),
            Some(false) => own.0.before.store(true, Ordering::SeqCst),
            None => {}
        }
        let result = store.with_replica(|r| r.sync(&c, &CONTENT, &CONTENT, at + 1, 128, &local));
        assert_eq!(result.is_err(), crash.is_some());
        let check = |view: &Workspace| {
            use ararat_core::model::{ItemKind, Lifecycle};
            assert!(!view.items.contains_key(&id));
            let pages: Vec<_> = view.items.values().filter(|item|
                matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://due.test")
            ).collect();
            assert_eq!(pages.len(), usize::from(selected));
            if selected {
                let page = pages[0];
                assert_eq!(page.lifecycle, Lifecycle::Open);
                assert!(!view.is_archived(&page.id));
                assert_eq!(view.selected("w"), Some(page.id.as_str()));
                Some(page.id.clone())
            } else {
                assert_eq!(view.selected("w"), Some(other.as_str()));
                None
            }
        };
        let recreated = store
            .with_replica(|r| {
                assert_eq!(r.notices().len(), usize::from(!selected));
                assert_eq!(r.archive_removals()?, usize::from(expiry));
                Ok(check(&r.local_workspace()?))
            })
            .unwrap();
        store
            .with_replica(|r| r.sync(&client(B), &CONTENT, &CONTENT, at + 2, 128, &local))
            .unwrap();
        let (first, saved) = store.replica_notices().unwrap();
        assert_eq!(first, 0);
        if expiry {
            store.with_replica(|r| r.dismiss_archive_removals(1)).unwrap();
            assert_eq!(store.replica_notices().unwrap(), (first, saved.clone()));
        }
        let (notices, shared) = store
            .with_replica(|r| {
                Ok((
                    r.notices().to_vec(),
                    r.workspace(&local)?.items.contains_key(&id),
                ))
            })
            .unwrap();
        assert_eq!(notices, saved);
        drop(hook);
        drop(store);
        let (_, ws) = Store::open_pinned(&path, None, own).unwrap();
        assert_eq!(check(&ws), recreated);
        (notices, shared, ws.items.contains_key(&id))
    }
    #[test]
    fn store_removes_the_tab() {
        for expiry in [false, true] {
            let (n, shared, local) = store_case(false, None, expiry, false);
            assert_eq!(n.len(), 1);
            assert!(!shared && !local);
        }
    }
    #[test]
    fn store_restore_during_receive() {
        for expiry in [false, true] {
            let (n, shared, local) = store_case(true, None, expiry, false);
            assert_eq!(n.len(), 1);
            assert!(!shared && !local);
        }
    }

    #[test]
    fn failed_import_does_not_damage_the_replica() {
        let (mut ws, _) = archive_fixture();
        let id = tab(&mut ws, "https://due.test", "Notes");
        ws.archive_item(&id).unwrap();
        let p = Pair::new(&ws);
        p.a.execute_batch(
            "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY, intent BLOB, status TEXT)",
        )
        .unwrap();
        p.delete(std::slice::from_ref(&id), &ws);
        let mut mac = Replica::open(&p.a, &p.pa).unwrap();
        let bad = || {
            p.a.execute(
                "INSERT INTO sync_outbox(intent,status) VALUES(x'00','state')",
                [],
            )
            .unwrap();
        };
        let hook = Hook(&p.relay, RefCell::new(Some(Box::new(bad))));
        let c = SyncClient::new(&hook, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        let failed = mac.sync(&c, &CONTENT, &CONTENT, NOW + 3, 128, &ws);
        assert!(failed.is_err());
        p.a.execute("DELETE FROM sync_outbox", []).unwrap();
        assert!(mac.save_pending().is_err());
        drop(mac);
        let again = Replica::open(&p.a, &p.pa).map(|_| ());
        assert!(again.is_ok());
    }

    #[test]
    fn failed_clear_import_requires_reopening_before_save() {
        struct DuringSlot<'a>(&'a Pair);
        impl Transport for DuringSlot<'_> {
            fn execute(&self, r: Request) -> Result<Response, StoreError> {
                let slot = r.url.ends_with("/slot");
                let reply = self.0.relay.execute(r);
                if slot {
                    self.0.a.execute("INSERT INTO sync_outbox(intent,status) VALUES(x'00','state')", []).unwrap();
                }
                reply
            }
        }
        let (ws, id) = archive_fixture();
        let p = Pair::new(&ws);
        p.a.execute_batch("CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY, intent BLOB, status TEXT)").unwrap();
        let mut writer = Replica::open(&p.a, &p.pa).unwrap();
        writer.clear_archive(std::slice::from_ref(&id)).unwrap();
        let commits = p.relay.commits.borrow().len();
        assert!(writer.sync(&archive_client(&DuringSlot(&p), A), &CONTENT, &CONTENT, NOW + 2, 128, &ws).is_err());
        assert_eq!(p.a.execute("DELETE FROM sync_outbox", []).unwrap(), 1);
        assert_eq!(p.relay.commits.borrow().len(), commits);
        assert!(writer.save_pending().is_err());
        drop(writer);
        p.sync(true, NOW + 3, &ws);
        assert_eq!(p.relay.commits.borrow().len(), commits + 1);
        assert!(!Replica::open(&p.a, &p.pa).unwrap().workspace(&ws).unwrap().items.contains_key(&id));
    }

    #[test]
    fn failed_dismiss_keeps_notice_and_requires_reopening() {
        let (mut ws, id) = archive_fixture();
        let other = tab(&mut ws, "https://other.test", "Other");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("replica");
        let p = Pair::with_database(&ws, Connection::open(&path).unwrap());
        let mut restored = ws.clone();
        restored.restore_item("w", &id).unwrap();
        p.edits(&[ws.clone(), restored.clone()]);
        p.delete(&[id], &ws);
        assert_eq!(p.result(NOW + 3, &restored).len(), 1);
        let mut writer = Replica::open(&p.a, &p.pa).unwrap();
        let saved = writer.notices().to_vec();
        p.a.busy_timeout(std::time::Duration::ZERO).unwrap();
        let blocker = Connection::open(&path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(writer.dismiss_restores(writer.restore_offset(), 1).is_err());
        assert!(writer.notices().is_empty());
        blocker.execute_batch("ROLLBACK").unwrap();
        assert!(writer.save_pending().is_err());
        drop(writer);
        p.delete(std::slice::from_ref(&other), &ws);
        let mut reopened = Replica::open(&p.a, &p.pa).unwrap();
        assert_eq!(reopened.notices(), saved);
        assert_eq!(reopened.sync(&archive_client(&p.relay, A), &CONTENT, &CONTENT, NOW + 5, 128, &restored).unwrap(), Progress::Current);
        assert!(!reopened.workspace(&restored).unwrap().items.contains_key(&other));
        assert_eq!(reopened.notices(), saved);
    }

    #[test]
    fn renewed_timer_only_tab() {
        let (mut ws, _) = archive_fixture();
        let id = tab(&mut ws, "https://due.test", "Notes");
        let other = tab(&mut ws, "https://other.test", "Other");
        calm(&mut ws);
        ws.last_selected.insert(id.clone(), 1);
        ws.last_selected.insert(other, NOW * 1000);
        let p = Pair::new(&ws);
        let mut renewed = ws.clone();
        renewed.renew_expired(&id, NOW * 1000);
        p.edits(&[ws.clone(), renewed.clone()]);
        Replica::open(&p.b, &p.pb)
            .unwrap()
            .clear_archive(std::slice::from_ref(&id))
            .unwrap();
        p.sync(false, NOW + 2, &ws);
        p.result(NOW + 3, &renewed);
        let left = Replica::open(&p.a, &p.pa)
            .unwrap()
            .workspace(&renewed)
            .unwrap()
            .items
            .contains_key(&id);
        assert!(!left);
        p.sync(false, NOW + 4, &ws);
        assert_eq!(p.relay.commits.borrow().len(), 2);
    }

    #[test]
    fn confirmed_first_edit_then_pending_rename() {
        for rename in [false, true] {
            let (mut ws, _) = archive_fixture();
            let id = tab(&mut ws, "https://due.test", "Notes");
            ws.archive_item(&id).unwrap();
            let p = Pair::new(&ws);
            let mut restored = ws.clone();
            restored.restore_item("w", &id).unwrap();
            p.edits(&[ws.clone(), restored.clone()]);
            struct Lost<'a>(
                &'a LocalState,
                Cell<bool>,
                RefCell<Option<(Vec<u8>, Response)>>,
            );
            impl Transport for Lost<'_> {
                fn execute(&self, r: Request) -> Result<Response, StoreError> {
                    let commit = r.url.ends_with("/commit");
                    if commit
                        && let Some((body, saved)) = &*self.2.borrow()
                        && *body == r.body
                    {
                        return Ok(Response {
                            status: saved.status,
                            body: saved.body.clone(),
                        });
                    }
                    let body = r.body.clone();
                    let reply = self.0.execute(r);
                    if commit && self.1.replace(false) {
                        *self.2.borrow_mut() = Some((body, reply?));
                        return Err(StoreError::new("lost".into()));
                    }
                    reply
                }
            }
            let lost = Lost(&p.relay, Cell::new(true), RefCell::default());
            let c =
                SyncClient::new(&lost, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            assert!(
                Replica::open(&p.a, &p.pa)
                    .unwrap()
                    .sync(&c, &CONTENT, &CONTENT, NOW + 1, 128, &restored)
                    .is_err()
            );
            if rename {
                let mut next = restored.clone();
                next.items.get_mut(&id).unwrap().title = Some("Renamed".into());
                p.edits(&[restored.clone(), next]);
            }
            p.sync(false, NOW + 2, &ws);
            p.delete(std::slice::from_ref(&id), &ws);
            let out = Replica::open(&p.a, &p.pa).unwrap().sync(
                &c,
                &CONTENT,
                &CONTENT,
                NOW + 3,
                128,
                &restored,
            );
            assert!(out.is_ok() && Replica::open(&p.a, &p.pa).unwrap().notices().is_empty());
        }
    }

    #[test]
    fn restore_an_hour_after_the_last_visit() {
        let (mut ws, _) = archive_fixture();
        let id = tab(&mut ws, "https://due.test", "Notes");
        ws.archive_item(&id).unwrap();
        for at in ws.last_selected.values_mut() {
            *at = (NOW - 7200) * 1000;
        }
        let p = Pair::new(&ws);
        let mut restored = ws.clone();
        restored.restore_item("w", &id).unwrap();
        for at in restored.last_selected.values_mut() {
            *at = (*at).min((NOW - 60) * 1000);
        }
        p.edits(&[ws.clone(), restored.clone()]);
        p.delete(std::slice::from_ref(&id), &ws);
        assert_eq!(p.result(NOW + 3, &restored).len(), 1);
        p.sync(true, NOW + 70, &restored);
        p.sync(false, NOW + 71, &ws);
        assert_eq!(p.relay.commits.borrow().len(), 2);
    }

    #[test]
    fn selected_restore_is_recreated_once_across_pin_failures() {
        for expiry in [false, true] {
            for crash in [None, Some(false), Some(true)] {
                let (notices, shared, local) = store_case(false, crash, expiry, true);
                assert!(notices.is_empty());
                assert!(!shared && !local);
            }
        }
    }

    #[test]
    fn crash_around_the_pin_write() {
        for after in [false, true] {
            let (n, shared, local) = store_case(false, Some(after), true, false);
            assert_eq!(n.len(), 1);
            assert!(!shared && !local);
        }
    }
}

#[test]
fn archive_retention_shared_deadline_and_verified_count() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, old) = archive_fixture();
    ws.create_tab("w", "https://new.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    let live = ws.clone();
    ws.archive_item(&id).unwrap();
    let (a, b) = (
        Connection::open_in_memory().unwrap(),
        Connection::open_in_memory().unwrap(),
    );
    let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
    start(&a, &pa, A);
    start(&b, &pb, B);
    let client =
        |s| SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(s)).unwrap();
    let mut writer = Replica::open(&a, &pa).unwrap();
    writer
        .queue_workspace(&Workspace::default(), &live)
        .unwrap();
    let reading = |ms| ararat_core::sync::clock::Reading {
        boot: "same".into(),
        monotonic_millis: ms,
    };
    *pa.reading.lock().unwrap() = Some(reading(0));
    writer.queue_workspace(&live, &ws).unwrap();
    *pa.reading.lock().unwrap() = Some(reading(90_000));
    let due = NOW + 365 * 86400;
    writer
        .sync(&client(A), &CONTENT, &CONTENT, NOW + 90, 128, &ws)
        .unwrap();
    let mut other = Replica::open(&b, &pb).unwrap();
    other
        .sync(&client(B), &CONTENT, &CONTENT, due - 1, 128, &ws)
        .unwrap();
    for replica in [&writer, &other] {
        let notice = replica
            .archive_retention(&ws, (due - 7 * 86400) * 1000)
            .unwrap();
        assert_eq!(notice.deadlines.get(&id), Some(&(due * 1000)));
        assert!(!notice.deadlines.contains_key(&old));
        assert_eq!(notice.within_week, 1);
        assert_eq!(
            replica
                .archive_retention(&ws, (due - 7 * 86400) * 1000 - 1)
                .unwrap()
                .within_week,
            0
        );
        assert_eq!(
            replica.archive_retention(&ws, due * 1000).unwrap().overdue,
            1
        );
    }
    relay.relay_time.set(due);
    relay.fail_time.set(true);
    assert_eq!(
        other
            .sync(&client(B), &CONTENT, &CONTENT, due, 128, &ws)
            .unwrap(),
        Progress::Current
    );
    assert!(other.workspace(&ws).unwrap().items.contains_key(&id));
    other
        .sync(&client(B), &CONTENT, &CONTENT, due, 128, &ws)
        .unwrap();
    writer
        .sync(&client(A), &CONTENT, &CONTENT, due + 1, 128, &ws)
        .unwrap();
    for (db, pins) in [(&a, &pa), (&b, &pb)] {
        let mut mac = Replica::open(db, pins).unwrap();
        let view = mac.workspace(&ws).unwrap();
        assert!(view.items.contains_key(&old));
        assert!(!view.items.contains_key(&id));
        let shown = mac.archive_removals().unwrap();
        assert_eq!(shown, 1);
        assert_eq!(mac.archive_removals().unwrap(), shown);
        mac.dismiss_archive_removals(shown + 1).unwrap();
        assert_eq!(mac.archive_removals().unwrap(), 0);
    }
}

#[test]
fn archive_retention_restore_and_rename() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    ws.create_tab("w", "https://explicit.test").unwrap();
    let explicit = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://timer.test").unwrap();
    let timer = ws.selected("w").unwrap().to_owned();
    ws.windows.clear();
    ws.last_selected.clear();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&explicit).unwrap();
    ws.stamp_selection(&timer, NOW * 1000);
    writer.queue_workspace(&before, &ws).unwrap();
    writer
        .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
        .unwrap();
    let before = ws.clone();
    ws.items.get_mut(&explicit).unwrap().title = Some("renamed".into());
    writer.queue_workspace(&before, &ws).unwrap();
    writer
        .sync(&client, &CONTENT, &CONTENT, NOW + 60, 128, &ws)
        .unwrap();
    let due = NOW + 365 * 86400;
    let notice = writer.archive_retention(&ws, due * 1000).unwrap();
    assert_eq!(notice.deadlines[&explicit], due * 1000);
    assert!(!notice.deadlines.contains_key(&timer));
    let before = ws.clone();
    let boot = |name: &str| {
        Some(ararat_core::sync::clock::Reading {
            boot: name.into(),
            monotonic_millis: 0,
        })
    };
    *pins.reading.lock().unwrap() = boot("before");
    ws.restore_item("w", &explicit).unwrap();
    ws.last_selected.remove(&explicit);
    ws.stamp_selection(&timer, (due + 86400) * 1000);
    writer.queue_workspace(&before, &ws).unwrap();
    *pins.reading.lock().unwrap() = boot("after");
    relay.relay_time.set(due + 86400);
    writer
        .sync(&client, &CONTENT, &CONTENT, due + 86400, 128, &ws)
        .unwrap();
    ws.windows.clear();
    let winners = writer.state().winners();
    let raw = winners[&Key::v1("item", &explicit)]
        .operation
        .body
        .as_ref()
        .unwrap();
    assert!(
        serde_json::from_slice::<serde_json::Value>(raw)
            .unwrap()
            .get("retention")
            .is_none()
    );
    let notice = writer.archive_retention(&ws, (due + 86400) * 1000).unwrap();
    assert_eq!(notice.overdue, 0);
    assert!(notice.deadlines.is_empty());
    assert_eq!(writer.archive_removals().unwrap(), 0);
}

#[test]
fn archive_retention_split_uses_shared_start_and_keeps_old_entries() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, old) = archive_fixture();
    ws.create_tab("w", "https://left.test").unwrap();
    let left = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://right.test").unwrap();
    let right = ws.selected("w").unwrap().to_owned();
    let (_, pair) = ws
        .make_split(&left, &right, ararat_core::model::SplitSide::Right)
        .unwrap();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    let live = ws.clone();
    ws.archive_item(&pair.split).unwrap();
    writer.queue_workspace(&live, &ws).unwrap();
    writer
        .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
        .unwrap();
    let due = NOW + 365 * 86400;
    let notice = writer.archive_retention(&ws, due * 1000).unwrap();
    assert_eq!(notice.deadlines[&left], due * 1000);
    assert_eq!(notice.deadlines[&right], due * 1000);
    assert_eq!(notice.overdue, 2);
    relay.relay_time.set(due);
    writer
        .sync(&client, &CONTENT, &CONTENT, due, 128, &ws)
        .unwrap();
    let view = writer.workspace(&ws).unwrap();
    assert!(!view.items.contains_key(&left) && !view.items.contains_key(&right));
    assert!(view.items.contains_key(&old));
    let commits = relay.commits.borrow();
    let reads = commit_fields(commits.last().unwrap())[4]
        .as_array()
        .unwrap();
    let keys = ararat_core::sync::crypto::item::ItemKeys::new(&CONTENT, GROUP, 1);
    for (family, id) in [
        ("item", &pair.split),
        ("item", &left),
        ("item", &right),
        ("item", &ws.spaces[0].today),
        ("space", &ws.spaces[0].id),
    ] {
        assert!(
            reads
                .iter()
                .any(|r| tuple::<3>(r)[0] == bytes(keys.name(family, id))),
            "{family} {id}"
        );
    }
    assert_eq!(writer.archive_removals().unwrap(), 2);
}

#[test]
fn archive_retention_excludes_old_activity_policy_changes_and_selected_tabs() {
    use ararat_core::model::{ArchiveAfter, Profile};
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    ws.create_tab("w", "https://unmarked.test").unwrap();
    let old = ws.selected("w").unwrap().to_owned();
    ws.windows.clear();
    ws.last_selected.insert(old.clone(), 60000);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer.queue_workspace(&Workspace::default(), &ws).unwrap();
    let before = ws.clone();
    ws.set_archive_after(Profile::Default, ArchiveAfter::Hours24);
    writer.queue_workspace(&before, &ws).unwrap();
    relay.relay_time.set(NOW);
    writer
        .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
        .unwrap();
    assert!(writer.workspace(&ws).unwrap().items.contains_key(&old));
    assert!(
        writer
            .archive_retention(&ws, NOW * 1000)
            .unwrap()
            .deadlines
            .is_empty()
    );
    let before = ws.clone();
    ws.select_item_at("w", &old, NOW * 1000).unwrap();
    writer.queue_workspace(&before, &ws).unwrap();
    let later = NOW + 396 * 86400;
    relay.relay_time.set(later);
    writer
        .sync(&client, &CONTENT, &CONTENT, later, 128, &ws)
        .unwrap();
    assert!(writer.workspace(&ws).unwrap().items.contains_key(&old));
    ws.windows.clear();
    assert_eq!(writer.archive_retention(&ws, later * 1000).unwrap().overdue, 0);
    assert_eq!(writer.archive_removals().unwrap(), 0);
}

#[test]
fn archive_retention_little_window_but_not_detached_repair() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, old) = archive_fixture();
    ws.create_tab("w", "https://detached.test").unwrap();
    let detached = ws.selected("w").unwrap().to_owned();
    let before = ws.clone();
    ws.archive_item(&detached).unwrap();
    let item = ws.items.get_mut(&detached).unwrap();
    item.membership.parent = None;
    item.archive.as_mut().unwrap().source_today = None;
    ws.archive_little_window(
        "w",
        &ararat_core::model::Profile::Default,
        "https://little.test",
        "Little",
    )
    .unwrap();
    let little = ws
        .items
        .keys()
        .find(|id| !before.items.contains_key(*id))
        .unwrap()
        .clone();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let client = SyncClient::new(&relay, loopback(), GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let mut writer = Replica::open(&db, &pins).unwrap();
    writer
        .queue_workspace(&Workspace::default(), &before)
        .unwrap();
    writer.queue_workspace(&before, &ws).unwrap();
    writer
        .sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws)
        .unwrap();
    let notice = writer.archive_retention(&ws, NOW * 1000).unwrap();
    assert!(!notice.deadlines.contains_key(&old));
    assert!(!notice.deadlines.contains_key(&detached));
    assert_eq!(notice.deadlines[&little], (NOW + 365 * 86400) * 1000);
}

fn archive_client(relay: &dyn Transport, key: Digest) -> SyncClient<'_> {
    SyncClient::new(relay, loopback(), GROUP, GENERATION, Zeroizing::new(key)).unwrap()
}

fn commit_fields(value: &Value) -> &[Value; 6] {
    tuple(&tuple::<2>(&tuple::<2>(&tuple::<2>(value)[0])[0])[0])
}

#[test]
fn archive_retention_refusal_leaves_edits_and_receives_running() {
    for delay in [Value::Null, uint(1234)] {
        let relay = PacedRelay::default();
        relay.inner.restarts.set(1);
        let (mut ws, _) = archive_fixture();
        ws.create_tab("w", "https://due.test").unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        let a = Connection::open_in_memory().unwrap();
        let b = Connection::open_in_memory().unwrap();
        let (pa, pb) = (MemoryPins::default(), MemoryPins::default());
        start(&a, &pa, A);
        start(&b, &pb, B);
        let ca = archive_client(&relay, A);
        let cb = archive_client(&relay, B);
        let mut mac = Replica::open(&a, &pa).unwrap();
        mac.queue_workspace(&Workspace::default(), &ws).unwrap();
        let before = ws.clone();
        ws.archive_item(&id).unwrap();
        mac.queue_workspace(&before, &ws).unwrap();
        mac.sync(&ca, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
        let due = NOW + 365 * 86400;
        let reset = (due / 86400 + 1) * 86400;
        relay.inner.relay_time.set(due);
        relay.inner.expiry_refusal.set(Some(delay));
        mac.schedule(due, false).unwrap();
        for t in [due, due + 12] {
            mac.sync(&ca, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        }
        assert!(relay.inner.expiry_refusal.take().is_none());
        let mut mac = Replica::open(&a, &pa).unwrap();
        assert_eq!(mac.send_status().unwrap().limit, None);
        assert_eq!(mac.pending(), 0);
        mac.queue(vec![edit("after")], vec![]).unwrap();
        for t in [due + 120, due + 135] {
            mac.sync(&ca, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        }
        assert_eq!(mac.pending(), 0);
        let mut peer = Replica::open(&b, &pb).unwrap();
        relay.inner.relay_time.set(due - 1);
        peer.queue(vec![edit("peer")], vec![]).unwrap();
        peer.sync(&cb, &CONTENT, &CONTENT, due + 150, 128, &ws)
            .unwrap();
        assert!(peer.state().winners().contains_key(&edit("after").key));
        relay.inner.relay_time.set(reset - 1);
        mac.sync(&ca, &CONTENT, &CONTENT, reset - 1, 128, &ws)
            .unwrap();
        assert!(mac.state().winners().contains_key(&edit("peer").key));
        assert!(mac.workspace(&ws).unwrap().items.contains_key(&id));
        relay.inner.relay_time.set(reset);
        for t in [reset, reset + 12, reset + 60] {
            mac.sync(&ca, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        }
        assert_eq!(mac.archive_removals().unwrap(), 1);
    }
}

#[test]
fn archive_retention_rechecks_changes_during_slot() {
    for change in ["local", "remote", "unrelated", "saved"] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let (mut ws, _) = archive_fixture();
        ws.create_tab("w", "https://due.test").unwrap();
        let tab = ws.selected("w").unwrap().to_owned();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("workspace");
        let pa = Arc::new(MemoryPins::default());
        let (store, local) = Store::open_pinned(&path, None, pa.clone()).unwrap();
        if local.logical_profile_id("Default").is_none() {
            store
                .write_confirmed(vec![local.bind_profile("Default", PROFILE).unwrap()])
                .unwrap();
        }
        let a = Connection::open(&path).unwrap();
        start(&a, &pa, A);
        let mut writer = Replica::open(&a, pa.as_ref()).unwrap();
        writer.queue_workspace(&Workspace::default(), &ws).unwrap();
        let live = ws.clone();
        ws.archive_item(&tab).unwrap();
        writer.queue_workspace(&live, &ws).unwrap();
        writer
            .sync(
                &archive_client(&relay, A),
                &CONTENT,
                &CONTENT,
                NOW,
                128,
                &ws,
            )
            .unwrap();
        let mut restored = ws.clone();
        let ops = restored.restore_item("w", &tab).unwrap();
        let due = NOW + 365 * 86400;
        let commit = if change == "local" {
            None
        } else {
            let b = Connection::open_in_memory().unwrap();
            let pb = MemoryPins::default();
            start(&b, &pb, B);
            let mut peer = Replica::open(&b, &pb).unwrap();
            if matches!(change, "remote" | "saved") {
                peer.queue_workspace(&ws, &restored).unwrap();
            } else {
                peer.queue(vec![edit("unrelated")], vec![]).unwrap();
            }
            peer.sync(
                &archive_client(&relay, B),
                &CONTENT,
                &CONTENT,
                due - 1,
                128,
                &ws,
            )
            .unwrap();
            relay.commits.borrow_mut().pop()
        };
        if change == "saved" {
            relay.relay_time.set(due);
            relay.interrupt_commit.set(true);
            let client = archive_client(&relay, A);
            assert!(writer.sync(&client, &CONTENT, &CONTENT, due, 128, &ws).is_err());
            assert!(!relay.interrupt_commit.get());
            drop(writer);
            relay.commits.borrow_mut().push(commit.unwrap());
            relay.restarts.set(0);
            let mut reopened = Replica::open(&a, pa.as_ref()).unwrap();
            assert_eq!(reopened.pending(), 0);
            reopened.sync(&client, &CONTENT, &CONTENT, due + 1, 128, &ws).unwrap();
            let (_, records) = Store::open_pinned(&path, None, pa.clone()).unwrap();
            assert!(records.items.contains_key(&tab) && !records.is_archived(&tab));
            continue;
        }
        let race = Race {
            relay: &relay,
            before_slot: Cell::new(commit),
            local: Cell::new((change == "local").then_some((&store, ops))),
            released: Cell::default(),
        };
        relay.relay_time.set(due);
        writer
            .sync(&archive_client(&race, A), &CONTENT, &CONTENT, due, 128, &ws)
            .unwrap();
        assert!(race.released.get(), "{change}");
        if change == "remote" {
            let local = writer.local_workspace().unwrap();
            assert!(local.items.contains_key(&tab) && !local.is_archived(&tab));
        }
        let view = writer.workspace(&ws).unwrap();
        if change == "unrelated" {
            assert!(!view.items.contains_key(&tab));
        } else {
            assert!(
                view.items.contains_key(&tab) && !view.is_archived(&tab),
                "{change}"
            );
            assert_eq!(writer.archive_removals().unwrap(), 0);
        }
    }
}

#[test]
fn archive_retention_batches_use_the_latest_start() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let mut ids = vec![];
    for i in 0..130 {
        ws.create_tab("w", &format!("https://tab{i}.test")).unwrap();
        ids.push(ws.selected("w").unwrap().to_owned());
    }
    ids.sort();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    for (i, group) in [&ids[1..], &ids[..1]].into_iter().enumerate() {
        let before = ws.clone();
        for id in group {
            ws.archive_item(id).unwrap();
        }
        mac.queue_workspace(&before, &ws).unwrap();
        mac.sync(&c, &CONTENT, &CONTENT, NOW + 60 * i as u64, 128, &ws)
            .unwrap();
    }
    let t = NOW + 366 * 86400;
    relay.relay_time.set(t);
    mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
    let commits = relay.commits.borrow();
    let batches: Vec<_> = commits
        .iter()
        .map(commit_fields)
        .filter_map(|fields| {
            Some((
                fields[5].as_array().unwrap().len(),
                fields[2].as_array()?[1].clone(),
            ))
        })
        .collect();
    assert_eq!(
        batches,
        [(128, uint((NOW + 60) * 1000)), (2, uint(NOW * 1000))]
    );
    assert_eq!(mac.archive_removals().unwrap(), 130);
}

#[test]
fn archive_retention_reinstall_preserves_unreported_removals() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    ws.create_tab("w", "https://reinstall.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://later.test").unwrap();
    let later = ws.selected("w").unwrap().to_owned();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&id).unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&later).unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW + 60, 128, &ws).unwrap();
    let due = NOW + 365 * 86400;
    relay.relay_time.set(due);
    mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
    assert!(!mac.workspace(&ws).unwrap().items.contains_key(&id));
    let shown = mac.archive_removals().unwrap();
    assert_eq!(shown, 1);
    relay.relay_time.set(due + 60);
    mac.sync(&c, &CONTENT, &CONTENT, due + 60, 128, &ws).unwrap();
    assert_eq!(mac.archive_removals().unwrap(), 2);
    mac.dismiss_archive_removals(shown).unwrap();
    drop(mac);
    db.execute_batch("DELETE FROM sync_replica; DELETE FROM sync_rows;")
        .unwrap();
    pins.slot.lock().unwrap().take();
    start(&db, &pins, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(mac.archive_removals().unwrap(), 1);
    mac.dismiss_archive_removals(1).unwrap();
    assert_eq!(mac.archive_removals().unwrap(), 0);
}

fn expired_tabs(
    relay: &PacedRelay,
    db: &Connection,
    pins: &MemoryPins,
    tabs: usize,
) -> (Workspace, u64) {
    relay.inner.restarts.set(1);
    let (mut ws, _) = archive_fixture();
    let mut ids = vec![];
    for i in 0..tabs {
        ws.create_tab("w", &format!("https://due{i}.test")).unwrap();
        ids.push(ws.selected("w").unwrap().to_owned());
    }
    start(db, pins, A);
    let c = archive_client(relay, A);
    let mut mac = Replica::open(db, pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    let before = ws.clone();
    for id in &ids {
        ws.archive_item(id).unwrap();
    }
    mac.queue_workspace(&before, &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    assert_eq!(mac.pending(), 0);
    let due = NOW + 366 * 86400;
    relay.inner.relay_time.set(due);
    (ws, due)
}

#[test]
fn archive_retention_near_the_daily_limit_shows_no_user_limit() {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (ws, due) = expired_tabs(&relay, &db, &pins, 1);
    let c = archive_client(&relay, A);
    relay.used.set(49_990);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.schedule(due, false).unwrap();
    let mut seen = vec![];
    for t in [due, due + 12, due + 60] {
        mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        let s = mac.send_status().unwrap();
        seen.push((s.pending.edits, s.pending.items, s.pending.sealed, s.limit));
    }
    assert_eq!(relay.inner.time_reads.get(), 1);
    assert!(seen.iter().all(|s| *s == (0, 0, 0, None)), "{seen:?}");
}

fn edit_wait(tabs: usize) -> Option<u64> {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (ws, due) = expired_tabs(&relay, &db, &pins, tabs.max(1));
    let c = archive_client(&relay, A);
    relay.used.set(46_500);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let due = if tabs == 0 { due - 10 * 86400 } else { due };
    mac.queue(vec![edit("first")], vec![]).unwrap();
    mac.schedule(due, false).unwrap();
    let mut asked = due;
    let mut queued = false;
    let mut t = due;
    while t < due + 86400 {
        relay.inner.relay_time.set(t);
        let p = mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        if !queued && mac.state().winners().contains_key(&edit("first").key) {
            mac.queue(vec![edit("second")], vec![]).unwrap();
            queued = true;
            asked = t;
            t = mac.schedule(t, false).unwrap().unwrap().max(t + 1);
            continue;
        }
        if queued && mac.state().winners().contains_key(&edit("second").key) {
            return Some(t - asked);
        }
        t = match p {
            Progress::Wait(at) => at.max(t + 1),
            _ => t + 60,
        };
    }
    None
}

#[test]
fn archive_retention_does_not_delay_a_small_edit() {
    let alone = edit_wait(0);
    let with = edit_wait(128);
    assert!(with.unwrap() <= alone.unwrap() + 60, "{alone:?} {with:?}");
}

#[test]
fn archive_retention_tab_edits_within_seconds_share_one_commit() {
    let relay = PacedRelay::default();
    relay.inner.restarts.set(1);
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (mut ws, _) = archive_fixture();
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    mac.schedule(NOW + 60, false).unwrap();
    let before_all = relay.commits.get();
    for i in 0..5u64 {
        let before = ws.clone();
        ws.create_tab("w", &format!("https://t{i}.test")).unwrap();
        mac.queue_workspace(&before, &ws).unwrap();
        mac.schedule(NOW + 60 + i, false).unwrap();
    }
    let tab = ws.selected("w").unwrap().to_owned();
    for i in 1..=2 {
        let before = ws.clone();
        ws.stamp_selection(&tab, (NOW + i * 60) * 1000);
        mac.queue_workspace(&before, &ws).unwrap();
    }
    let before = ws.clone();
    ws.archive_item(&tab).unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    let before = ws.clone();
    ws.rename_tab(&tab, "Archived").unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    let captured = NOW + 65;
    assert!(matches!(
        mac.sync(&c, &CONTENT, &CONTENT, captured, 128, &ws).unwrap(),
        Progress::Wait(_)
    ));
    drop(mac);
    let mut mac = Replica::open(&db, &pins).unwrap();
    for t in [NOW + 71, NOW + 72] {
        mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
    }
    assert_eq!(mac.pending(), 0);
    assert_eq!(relay.commits.get() - before_all, 1);
    assert_eq!(
        mac.archive_retention(&ws, (NOW + 72) * 1000)
            .unwrap()
            .deadlines
            .get(&tab),
        Some(&((captured + 365 * 86400) * 1000))
    );
}

#[test]
fn archive_retention_edits_across_sync_share_a_commit() {
    for archive in [true, false] {
        let relay = PacedRelay::default();
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let (mut ws, due) = expired_tabs(&relay, &db, &pins, 0);
        let c = archive_client(&relay, A);
        let mut mac = Replica::open(&db, &pins).unwrap();
        let commits = relay.commits.get();
        let before = ws.clone();
        ws.create_tab("w", "https://new.test").unwrap();
        let tab = ws.selected("w").unwrap().to_owned();
        mac.queue_workspace(&before, &ws).unwrap();
        mac.schedule(due, false).unwrap();
        assert!(matches!(
            mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap(),
            Progress::Wait(_)
        ));
        drop(mac);
        let mut mac = Replica::open(&db, &pins).unwrap();
        let before = ws.clone();
        if archive {
            ws.archive_item(&tab).unwrap();
        } else {
            ws.rename_tab(&tab, "Name").unwrap();
        }
        mac.queue_workspace(&before, &ws).unwrap();
        mac.schedule(due + 1, false).unwrap();
        for t in [due + 4, due + 11, due + 22] {
            mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
        }
        assert_eq!(mac.pending(), 0);
        assert_eq!(relay.commits.get() - commits, 1, "archive={archive}");
        let view = mac.workspace(&ws).unwrap();
        assert_eq!(view.is_archived(&tab), archive);
        assert_eq!(view.items[&tab].title, ws.items[&tab].title);
    }
}

#[test]
fn archive_retention_selection_keeps_up_with_minute_edits() {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (mut ws, _) = archive_fixture();
    let ids = ["a", "b"].map(|name| {
        ws.create_tab("w", &format!("https://{name}.test")).unwrap();
        ws.selected("w").unwrap().to_owned()
    });
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    let commits = relay.commits.get();
    relay.used.set(46_500);
    let base = NOW + 3600;
    let mut next = base;
    for elapsed in 0..=5 * 3600 {
        let t = base + elapsed;
        if elapsed < 4 * 3600 && elapsed % 60 == 0 {
            let before = ws.clone();
            ws.stamp_selection(&ids[(elapsed / 60 % 2) as usize], t * 1000);
            mac.queue_workspace(&before, &ws).unwrap();
            next = next.min(mac.schedule(t, false).unwrap().unwrap());
        }
        if t >= next {
            relay.inner.relay_time.set(t);
            next = match mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap() {
                Progress::Wait(at) => at.clamp(t + 1, t + 300),
                _ => t + 300,
            };
        }
    }
    assert_eq!(mac.pending(), 0);
    assert_eq!(relay.commits.get() - commits, 26);
}

#[test]
fn archive_retention_reserves_five_thousand_rows_until_midnight() {
    for (extra, expected) in [(0, 1), (1, 0)] {
        let relay = PacedRelay::default();
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let (ws, due) = expired_tabs(&relay, &db, &pins, 1);
        let c = archive_client(&relay, A);
        let reset = (due / 86400 + 1) * 86400;
        let reserve = (reset - due).div_ceil(300) * 4 + 9;
        relay.used.set(50_000 - reserve - 5000 - 8 + extra);
        let mut mac = Replica::open(&db, &pins).unwrap();
        mac.schedule(due, false).unwrap();
        mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
        assert_eq!(mac.archive_removals().unwrap(), expected, "extra={extra}");
        assert_eq!(mac.send_status().unwrap().limit, None);
        drop(mac);
        let mut mac = Replica::open(&db, &pins).unwrap();
        relay.used.set(0);
        for t in [reset - 1, reset, reset + 3] {
            relay.inner.relay_time.set(t);
            mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
            if t < reset {
                assert_eq!(mac.archive_removals().unwrap(), expected);
            }
        }
        assert_eq!(mac.archive_removals().unwrap(), 1);
    }
}

#[test]
fn archive_retention_missing_limits_only_skips_this_check() {
    for paced in [false, true] {
        let relay = PacedRelay::default();
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        let (ws, due) = expired_tabs(&relay, &db, &pins, 1);
        let c = archive_client(&relay, A);
        let mut mac = Replica::open(&db, &pins).unwrap();
        if paced {
            mac.schedule(due, false).unwrap();
        }
        relay.unavailable.set(true);
        assert_eq!(
            mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap(),
            Progress::Current
        );
        assert_eq!(mac.archive_removals().unwrap(), 0);
        relay.unavailable.set(false);
        mac.sync(&c, &CONTENT, &CONTENT, due + 300, 128, &ws)
            .unwrap();
        assert_eq!(mac.archive_removals().unwrap(), 1);
    }
}

#[test]
fn archive_retention_only_edits_start_the_send_interval() {
    for used in [0, 46_500, 48_000] {
        let wait = |tabs| {
            let relay = PacedRelay::default();
            let db = Connection::open_in_memory().unwrap();
            let pins = MemoryPins::default();
            let (ws, due) = expired_tabs(&relay, &db, &pins, tabs);
            let c = archive_client(&relay, A);
            relay.used.set(used);
            let mut mac = Replica::open(&db, &pins).unwrap();
            mac.schedule(due, false).unwrap();
            mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
            assert_eq!(
                mac.archive_removals().unwrap(),
                if used == 0 { tabs } else { 0 }
            );
            relay.used.set(48_000);
            mac.queue(vec![edit("after")], vec![]).unwrap();
            mac.schedule(due + 10, true).unwrap();
            let mut t = due + 10;
            while mac.pending() > 0 {
                assert!(t < due + 86400);
                match mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap() {
                    Progress::Wait(at) => t = at.max(t + 1),
                    _ => assert_eq!(mac.pending(), 0),
                }
            }
            t - due
        };
        assert_eq!(wait(1), wait(0));
    }
}

#[test]
fn archive_retention_survives_rebase_behind_an_oversized_edit() {
    expiry_behind_hold(Limit::Oversized);
}

#[test]
fn archive_retention_survives_rebase_behind_a_validation_failure() {
    expiry_behind_hold(Limit::Validation);
}

fn expiry_behind_hold(limit: Limit) {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (mut ws, old) = archive_fixture();
    ws.create_tab("w", "https://held.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    if limit == Limit::Validation {
        let mut bad = ws.clone();
        bad.items.get_mut(&old).unwrap().membership.parent = Some("unknown".into());
        mac.queue_workspace(&ws, &bad).unwrap();
    } else {
        mac.queue(
            vec![edit("held")],
            (0..2048)
                .map(|i| Key::v1("future", &i.to_string()))
                .collect(),
        )
        .unwrap();
    }
    let before = ws.clone();
    ws.archive_item(&tab).unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    let before = ws.clone();
    ws.rename_tab(&tab, "Archived").unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW + 60, 128, &ws)
        .unwrap();
    let mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(mac.pending(), 1);
    assert_eq!(
        mac.workspace(&ws).unwrap().items[&tab].title.as_deref(),
        Some("Archived")
    );
    assert_eq!(
        mac.archive_retention(&ws, NOW * 1000)
            .unwrap()
            .deadlines
            .get(&tab),
        Some(&((NOW + 60 + 365 * 86400) * 1000))
    );
    let due = NOW + 60 + 365 * 86400;
    relay.inner.relay_time.set(due);
    let mut mac = mac;
    mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
    assert_eq!(mac.pending(), 1);
    assert_eq!(mac.send_status().unwrap().limit, Some(limit));
    assert_eq!(mac.archive_removals().unwrap(), 1);
    assert!(!mac.workspace(&ws).unwrap().items.contains_key(&tab));
}

#[test]
fn archive_retention_clear_before_the_first_archive_send() {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (mut ws, _) = archive_fixture();
    ws.create_tab("w", "https://clear.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    start(&db, &pins, A);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&tab).unwrap();
    mac.queue_workspace(&before, &ws).unwrap();
    mac.clear_archive(std::slice::from_ref(&tab)).unwrap();
    drop(mac);
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.sync(&c, &CONTENT, &CONTENT, NOW + 60, 128, &ws).unwrap();
    assert_eq!(mac.pending(), 0);
    assert!(!mac.workspace(&ws).unwrap().items.contains_key(&tab));
}

#[test]
fn archive_retention_checks_fresh_relay_time() {
    use ararat_core::sync::{clock::Reading, transport::RelayClock};
    struct Sampled<'a>(&'a PacedRelay, Arc<RelayClock>, Cell<u64>);

    impl Transport for Sampled<'_> {
        fn relay_clock(&self) -> Option<(Arc<RelayClock>, Option<Reading>)> {
            Some((
                self.1.clone(),
                Some(Reading {
                    boot: "one".into(),
                    monotonic_millis: self.2.get(),
                }),
            ))
        }

        fn execute(&self, r: Request) -> Result<Response, StoreError> {
            self.0.execute(r)
        }
    }

    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (ws, _) = expired_tabs(&relay, &db, &pins, 1);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let due = NOW + 365 * 86400;
    let net = Sampled(&relay, Default::default(), Cell::new(0));
    let client = archive_client(&net, A);
    relay.inner.relay_time.set(due - 60);
    client.time().unwrap();
    let reads = relay.inner.time_reads.get();
    let slots = relay.slots.get();
    net.2.set(61_000);
    relay.inner.relay_time.set(due - 1);
    mac.sync_with_clock(&client, &CONTENT, &CONTENT, false, false, &ws, &mut None)
        .sync
        .unwrap();
    assert_eq!(relay.inner.time_reads.get(), reads + 1);
    assert_eq!(relay.slots.get(), slots);
    assert_eq!(mac.archive_removals().unwrap(), 0);
}

#[test]
fn archive_retention_sends_behind_a_hold_and_its_dependent_edit() {
    let relay = PacedRelay::default();
    let db = Connection::open_in_memory().unwrap();
    let pins = MemoryPins::default();
    let (ws, due) = expired_tabs(&relay, &db, &pins, 1);
    let c = archive_client(&relay, A);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let held = edit("blocked");
    mac.queue(
        vec![held.clone()],
        (0..2048)
            .map(|i| Key::v1("future", &i.to_string()))
            .collect(),
    )
    .unwrap();
    mac.queue(vec![edit("dependent")], vec![held.key]).unwrap();
    relay.inner.relay_time.set(NOW + 60);
    mac.sync(&c, &CONTENT, &CONTENT, NOW + 60, 128, &ws).unwrap();
    let before = relay.commits.get();
    relay.inner.relay_time.set(due);
    for now in [due, due + 1] {
        assert_eq!(mac.schedule(now, false).unwrap(), None);
        assert!(!mac.has_sendable_edits());
        assert_eq!(mac.sync(&c, &CONTENT, &CONTENT, now, 128, &ws).unwrap(), Progress::Current);
        assert_eq!(mac.send_status().unwrap().pending.edits, 2);
        assert_eq!(mac.send_status().unwrap().limit, Some(Limit::Oversized));
        assert_eq!(mac.archive_removals().unwrap(), 1);
        assert_eq!(relay.commits.get(), before + 1);
    }
    mac.queue(vec![edit("next")], vec![]).unwrap();
    assert_eq!(mac.schedule(due + 2, false).unwrap(), Some(due + 5));
}

#[path = "recovery.rs"]
mod recovery;
#[path = "rotation_switch.rs"]
mod rotation_switch;

#[test]
fn clear_without_time_estimate_never_locks_during_requests() {
    clear_clock(false, false);
}

#[test]
fn clear_with_later_ticket_never_locks_during_requests() {
    clear_clock(true, false);
}

#[test]
fn clear_renews_ticket_expired_during_time_check() {
    clear_clock(true, true);
}

fn clear_clock(ahead: bool, expire: bool) {
    use ararat_core::sync::{clock::Reading, transport::RelayClock};

    struct Clock<'a> {
        relay: &'a LocalState,
        clock: Arc<RelayClock>,
        editor: Connection,
        slots: Cell<usize>,
        reads: Cell<usize>,
        ahead: bool,
        expire: bool,
    }

    impl Transport for Clock<'_> {
        fn relay_clock(&self) -> Option<(Arc<RelayClock>, Option<Reading>)> {
            let reading = (self.slots.get() == 0 || self.ahead).then(|| Reading {
                boot: "one".into(),
                monotonic_millis: 0,
            });
            Some((self.clock.clone(), reading))
        }

        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            self.editor.execute_batch("BEGIN IMMEDIATE; ROLLBACK").expect(&request.url);
            if self.slots.get() > 0 && request.url.ends_with("/v1/time") {
                self.reads.set(self.reads.get() + 1);
            }
            let slot = request.url.ends_with("/slot");
            let mut response = self.relay.execute(request)?;
            if slot {
                self.slots.set(self.slots.get() + 1);
                if self.ahead && self.slots.get() == 1 {
                    let mut reply = decode(&response.body, LOG_LIMIT).unwrap();
                    let ticket = reply.as_array_mut().unwrap()[0].as_array_mut().unwrap();
                    ticket[2] = uint(NOW + 1);
                    ticket[3] = uint(NOW + 6);
                    self.relay.relay_time.set(if self.expire { NOW + 6 } else { NOW + 1 });
                    response.body = encode(&reply);
                }
            }
            Ok(response)
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replica");
    let db = Connection::open(&path).unwrap();
    let pins = MemoryPins::default();
    start(&db, &pins, A);
    let relay = LocalState::default();
    relay.restarts.set(1);
    relay.relay_time.set(NOW);
    let (ws, id) = archive_fixture();
    let mut mac = Replica::open(&db, &pins).unwrap();
    mac.queue_workspace(&Workspace::default(), &ws).unwrap();
    mac.sync(&archive_client(&relay, A), &CONTENT, &CONTENT, NOW, 128, &ws).unwrap();
    mac.clear_archive(std::slice::from_ref(&id)).unwrap();
    let editor = Connection::open(&path).unwrap();
    editor.busy_timeout(std::time::Duration::ZERO).unwrap();
    let net = Clock {
        relay: &relay, clock: Default::default(), editor,
        slots: Cell::new(0), reads: Cell::new(0), ahead, expire,
    };
    let client = archive_client(&net, A);
    assert_eq!(client.time().unwrap(), NOW);
    assert_eq!(mac.sync(&client, &CONTENT, &CONTENT, NOW, 128, &ws).unwrap(), Progress::Current);
    assert!(net.reads.get() > 0);
    assert_eq!(net.slots.get(), if expire { 2 } else { 1 });
    assert!(!mac.workspace(&ws).unwrap().items.contains_key(&id));
}

mod held_split {
    use super::*;
    use ararat_core::model::{ItemKind, Lifecycle, SplitSide};
    use ararat_core::sync::replica::Limit;

    fn too_large() -> String {
        format!("data:text/html,{}", "x".repeat(1_049_000))
    }

    fn split_workspace() -> (Workspace, String, String, String, String, String) {
        let mut ws = Workspace::default();
        ws.profile_bindings.insert("Default".into(), PROFILE);
        ws.profile_names.insert(
            "Default".into(),
            ProfileName { name: "Home".into(), user_renamed: true },
        );
        ws.create_space("w", "Home", "home").unwrap();
        ws.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
        ws.create_tab("w", "https://one.test").unwrap();
        let one = ws.selected("w").unwrap().to_owned();
        ws.create_tab("w", "https://two.test").unwrap();
        let two = ws.selected("w").unwrap().to_owned();
        let split = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
        ws.move_item(&split, "folder", 0, false).unwrap();
        ws.archive_item(&one).unwrap();
        ws.create_tab("w", "https://large.test").unwrap();
        let large = ws.selected("w").unwrap().to_owned();
        (ws, "folder".into(), split, one, two, large)
    }

    struct Pair {
        a: Connection,
        b: Connection,
        pa: MemoryPins,
        pb: MemoryPins,
        relay: LocalState,
    }

    impl Pair {
        fn new(shared: &Workspace) -> Self {
            let relay = LocalState::default();
            relay.restarts.set(1);
            relay.relay_time.set(NOW);
            let p = Pair {
                a: Connection::open_in_memory().unwrap(),
                b: Connection::open_in_memory().unwrap(),
                pa: MemoryPins::default(),
                pb: MemoryPins::default(),
                relay,
            };
            start(&p.a, &p.pa, A);
            start(&p.b, &p.pb, B);
            p.queue(true, &Workspace::default(), shared);
            assert_eq!(p.sync(true, NOW, shared).unwrap(), Progress::Current);
            assert_eq!(p.sync(false, NOW + 1, shared).unwrap(), Progress::Current);
            p
        }

        fn queue(&self, first: bool, before: &Workspace, after: &Workspace) {
            let (db, pins) = if first { (&self.a, &self.pa) } else { (&self.b, &self.pb) };
            Replica::open(db, pins).unwrap().queue_workspace(before, after).unwrap();
        }

        fn sync(&self, first: bool, at: u64, ws: &Workspace) -> Result<Progress, StoreError> {
            let (db, pins, key) = if first {
                (&self.a, &self.pa, A)
            } else {
                (&self.b, &self.pb, B)
            };
            let client = SyncClient::new(
                &self.relay, loopback(), GROUP, GENERATION, Zeroizing::new(key),
            ).unwrap();
            Replica::open(db, pins).unwrap().sync(&client, &CONTENT, &CONTENT, at, 128, ws)
        }

        fn winners(&self, first: bool) -> std::collections::BTreeMap<Key, ararat_core::sync::merge::Entry> {
            let (db, pins) = if first { (&self.a, &self.pa) } else { (&self.b, &self.pb) };
            Replica::open(db, pins).unwrap().state().winners()
        }

        fn view(&self, first: bool, ws: &Workspace) -> Workspace {
            let (db, pins) = if first { (&self.a, &self.pa) } else { (&self.b, &self.pb) };
            Replica::open(db, pins).unwrap().workspace(ws).unwrap()
        }

        fn pending(&self, first: bool) -> (usize, Option<Limit>) {
            let (db, pins) = if first { (&self.a, &self.pa) } else { (&self.b, &self.pb) };
            let mac = Replica::open(db, pins).unwrap();
            let status = mac.send_status().unwrap();
            (mac.pending(), status.limit)
        }
    }

    fn shared(rows: std::collections::BTreeMap<Key, ararat_core::sync::merge::Entry>) -> std::collections::BTreeMap<Key, ararat_core::sync::merge::Entry> {
        rows.into_iter()
            .filter(|(key, _)| !(key.schema == 1 && key.kind == "last_selected"))
            .collect()
    }

    fn item_map(view: &Workspace) -> std::collections::HashMap<String, ararat_core::model::Item> {
        let mut items = view.items.clone();
        for item in items.values_mut() {
            item.lifecycle_changed_at = 0;
        }
        items
    }

    fn apply(ws: &mut Workspace, one: &str, two: &str, action: &str) {
        match action {
            "rename_open" | "rename_plain" => ws.rename_tab(two, "Open renamed").unwrap(),
            "restore_archived" => ws.restore_item("w", one).unwrap(),
            "rename_archived" => ws.rename_tab(one, "Archived renamed").unwrap(),
            _ => unreachable!(),
        };
    }

    fn baseline(initial: &Workspace, one: &str, two: &str, action: &str) -> (Workspace, Workspace, std::collections::BTreeMap<Key, ararat_core::sync::merge::Entry>, std::collections::BTreeMap<Key, ararat_core::sync::merge::Entry>) {
        let p = Pair::new(initial);
        let mut next = initial.clone();
        apply(&mut next, one, two, action);
        p.queue(true, initial, &next);
        assert_eq!(p.sync(true, NOW + 3, &next).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 4, initial).unwrap(), Progress::Current);
        (p.view(true, &next), p.view(false, initial), p.winners(true), p.winners(false))
    }

    fn check(action: &str) {
        let (initial, _folder, split, one, two, large) = split_workspace();
        let (base_a, base_b, base_winners_a, base_winners_b) = baseline(&initial, &one, &two, action);
        let p = Pair::new(&initial);
        let mut huge = initial.clone();
        huge.set_tab_url(&large, &too_large()).unwrap();
        p.queue(true, &initial, &huge);
        assert_eq!(p.sync(true, NOW + 2, &huge).unwrap(), Progress::Current);
        assert_eq!(p.pending(true).1, Some(Limit::Oversized));
        let mut after = huge.clone();
        apply(&mut after, &one, &two, action);
        p.queue(true, &huge, &after);
        assert_eq!(p.sync(true, NOW + 3, &after).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 4, &initial).unwrap(), Progress::Current);
        assert_eq!(shared(p.winners(true)), shared(base_winners_a), "{action}");
        assert_eq!(shared(p.winners(false)), shared(base_winners_b), "{action}");
        let (held_a, held_b) = (p.view(true, &after), p.view(false, &initial));
        assert_eq!(item_map(&held_a), item_map(&base_a), "{action}");
        assert_eq!(item_map(&held_b), item_map(&base_b), "{action}");
        assert_eq!(held_a.spaces, base_a.spaces, "{action}");
        assert_eq!(held_b.spaces, base_b.spaces, "{action}");
        let rows = p.winners(true);
        let body: ararat_core::sync::records::ItemBody = serde_json::from_slice(
            rows[&Key::v1("item", &one)].operation.body.as_ref().unwrap()
        ).unwrap();
        assert_eq!(body.membership.parent.as_deref(), Some(split.as_str()), "{action}");
        let mut small = after.clone();
        small.set_tab_url(&large, "https://small.test").unwrap();
        p.queue(true, &after, &small);
        assert_eq!(p.sync(true, NOW + 5, &small).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 6, &initial).unwrap(), Progress::Current);
        assert_eq!(p.pending(true), (0, None), "{action}");
        assert_eq!(p.pending(false), (0, None), "{action}");
        assert_eq!(p.winners(true), p.winners(false), "{action}");
        for (first, view) in [(true, p.view(true, &small)), (false, p.view(false, &initial))] {
            let ItemKind::Tab { url, .. } = &view.items[&large].kind else { panic!() };
            assert_eq!(url, "https://small.test", "{action}");
            let rows = p.winners(first);
            let body: ararat_core::sync::records::ItemBody = serde_json::from_slice(
                rows[&Key::v1("item", &one)].operation.body.as_ref().unwrap()
            ).unwrap();
            match action {
                "rename_open" => {
                    assert_eq!(view.items[&two].title.as_deref(), Some("Open renamed"));
                    assert_eq!(view.items[&two].lifecycle, Lifecycle::Open);
                    let open: ararat_core::sync::records::ItemBody = serde_json::from_slice(
                        rows[&Key::v1("item", &two)].operation.body.as_ref().unwrap()
                    ).unwrap();
                    assert_eq!(open.state, ararat_core::sync::records::ItemState::Live);
                }
                "restore_archived" => {
                    assert!(!view.is_archived(&one));
                    if first {
                        assert_eq!(view.items[&one].lifecycle, Lifecycle::Open);
                    }
                    assert_eq!(body.state, ararat_core::sync::records::ItemState::Live);
                }
                "rename_archived" => {
                    assert_eq!(view.items[&one].title.as_deref(), Some("Archived renamed"));
                    assert_eq!(view.items[&one].lifecycle, Lifecycle::Archived);
                    assert_eq!(body.state, ararat_core::sync::records::ItemState::Archived);
                }
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn held_rename_of_the_open_pane_keeps_split_parent() {
        check("rename_open");
    }

    #[test]
    fn held_restore_of_the_archived_pane_keeps_split_parent() {
        check("restore_archived");
    }

    #[test]
    fn held_rename_of_the_archived_pane_keeps_split_parent() {
        check("rename_archived");
    }

    #[test]
    fn oversized_space_deletion_archives_a_peer_split_on_both_macs() {
        let mut initial = Workspace::default();
        initial.profile_bindings.insert("Default".into(), PROFILE);
        initial.profile_names.insert(
            "Default".into(),
            ProfileName { name: "Home".into(), user_renamed: true },
        );
        initial.create_space("w", "Home", "home").unwrap();
        initial.create_space("w", "Big", "big").unwrap();
        let mut make = |url: &str| {
            initial.create_tab("w", url).unwrap();
            initial.selected("w").unwrap().to_owned()
        };
        let one = make("https://split-one.test");
        let two = make("https://split-two.test");
        let fill1 = make("https://fill-one.test");
        let fill2 = make("https://fill-two.test");
        let p = Pair::new(&initial);
        let mut a = initial.clone();
        a.rename_tab(&fill1, &"a".repeat(600_000)).unwrap();
        p.queue(true, &initial, &a);
        assert_eq!(p.sync(true, NOW + 2, &a).unwrap(), Progress::Current);
        let mut a2 = a.clone();
        a2.rename_tab(&fill2, &"b".repeat(600_000)).unwrap();
        p.queue(true, &a, &a2);
        assert_eq!(p.sync(true, NOW + 3, &a2).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 4, &a2).unwrap(), Progress::Current);

        let mut peer = a2.clone();
        let split = peer.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
        peer.archive_item(&one).unwrap();
        p.queue(false, &a2, &peer);
        assert_eq!(p.sync(false, NOW + 5, &peer).unwrap(), Progress::Current);

        let mut deleted = a2.clone();
        deleted.delete_space("big").unwrap();
        p.queue(true, &a2, &deleted);
        let before = p.relay.commits.borrow().len();
        assert_eq!(p.sync(true, NOW + 6, &deleted).unwrap(), Progress::Current);
        let commits = p.relay.commits.borrow().len() - before;
        assert!(commits >= 2, "Space deletion must be split across commits");
        assert_eq!(p.sync(false, NOW + 7, &peer).unwrap(), Progress::Current);
        assert_eq!(p.pending(true), (0, None));
        assert_eq!(p.pending(false), (0, None));
        assert_eq!(p.winners(true), p.winners(false));
        for view in [p.view(true, &deleted), p.view(false, &peer)] {
            assert!(view.is_archived(&one), "the archived pane must stay in Archive");
            assert!(view.is_archived(&two), "the open pane must become archived");
            assert!(view.is_archived(&split) || view.archive().iter().any(|item| item.id == split));
            assert!(view.archive().iter().any(|item| item.id == split), "the split tab must appear in Archive");
        }
    }

    #[test]
    fn deleting_a_space_after_changing_its_profile_keeps_a_peer_split() {
        use ararat_core::model::{Op, Profile, ProfileId, Record};
        let mut initial = Workspace::default();
        initial.profile_bindings.insert("Default".into(), PROFILE);
        initial.profile_bindings.insert("Profile 1".into(), ProfileId([5; 16]));
        initial.profile_names.insert("Default".into(), ProfileName { name: "Home".into(), user_renamed: true });
        initial.profile_names.insert("Profile 1".into(), ProfileName { name: "Work".into(), user_renamed: true });
        initial.create_space("w", "Other", "other").unwrap();
        initial.create_space("w", "Big", "big").unwrap();
        let mut make = |url: &str| {
            initial.create_tab("w", url).unwrap();
            initial.selected("w").unwrap().to_owned()
        };
        let fills = [make("https://fill-one.test"), make("https://fill-two.test")];
        let p = Pair::new(&initial);

        let mut a = initial.clone();
        let mut space = a.spaces.iter().find(|s| s.id == "big").unwrap().clone();
        space.profile = Profile::from_directory("Profile 1");
        let roots: Vec<_> = [&space.today, &space.pinned].into_iter().chain(&space.favorites).cloned().collect();
        let mut ops: Vec<_> = a.items.values()
            .filter(|item| roots.contains(&item.id) || item.membership.parent.as_ref().is_some_and(|id| roots.contains(id)))
            .cloned().map(|mut item| {
                item.profile_id = Some(ProfileId([5; 16]));
                Op::Put(Record::Item(item))
            }).collect();
        ops.push(Op::Put(Record::Space(space)));
        for op in &ops { a.apply(op); }
        p.queue(true, &initial, &a);

        let mut peer = initial.clone();
        peer.create_tab("w", "https://split-one.test").unwrap();
        let one = peer.selected("w").unwrap().to_owned();
        peer.create_tab("w", "https://split-two.test").unwrap();
        let two = peer.selected("w").unwrap().to_owned();
        peer.make_split(&two, &one, SplitSide::Right).unwrap();
        peer.archive_item(&one).unwrap();
        p.queue(false, &initial, &peer);
        assert_eq!(p.sync(false, NOW + 5, &peer).unwrap(), Progress::Current);
        assert_eq!(p.sync(true, NOW + 6, &a).unwrap(), Progress::Current);
        for (id, at) in fills.iter().zip(NOW + 7..) {
            let before = a.clone();
            a.rename_tab(id, &"a".repeat(600_000)).unwrap();
            p.queue(true, &before, &a);
            assert_eq!(p.sync(true, at, &a).unwrap(), Progress::Current);
        }

        let mut deleted = a.clone();
        deleted.delete_space("big").unwrap();
        p.queue(true, &a, &deleted);
        let before = p.relay.commits.borrow().len();
        assert_eq!(p.sync(true, NOW + 11, &deleted).unwrap(), Progress::Current);
        assert!(p.relay.commits.borrow().len() - before >= 2);
        assert_eq!(p.sync(false, NOW + 13, &peer).unwrap(), Progress::Current);
        assert_eq!((p.pending(true), p.pending(false)), ((0, None), (0, None)));
        assert_eq!(p.winners(true), p.winners(false));
        for view in [p.view(true, &deleted), p.view(false, &peer)] {
            assert!(view.is_archived(&one) && !view.is_archived(&two));
            assert_eq!(view.items[&two].membership.parent.as_deref(), Some("other:today"));
        }
    }

    fn check_unchanged(initial: &Workspace, large: &str, one: &str, two: &str, action: &str) {
        let (base_a, base_b, base_winners_a, base_winners_b) = baseline(initial, one, two, action);
        let p = Pair::new(initial);
        let mut huge = initial.clone();
        huge.set_tab_url(large, &too_large()).unwrap();
        p.queue(true, initial, &huge);
        assert_eq!(p.sync(true, NOW + 2, &huge).unwrap(), Progress::Current);
        assert_eq!(p.pending(true).1, Some(Limit::Oversized));
        let mut after = huge.clone();
        apply(&mut after, one, two, action);
        p.queue(true, &huge, &after);
        assert_eq!(p.sync(true, NOW + 3, &after).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 4, initial).unwrap(), Progress::Current);
        assert_eq!(shared(p.winners(true)), shared(base_winners_a), "{action}");
        assert_eq!(shared(p.winners(false)), shared(base_winners_b), "{action}");
        let (held_a, held_b) = (p.view(true, &after), p.view(false, initial));
        assert_eq!(item_map(&held_a), item_map(&base_a), "{action}");
        assert_eq!(item_map(&held_b), item_map(&base_b), "{action}");
        assert_eq!(held_a.spaces, base_a.spaces, "{action}");
        assert_eq!(held_b.spaces, base_b.spaces, "{action}");
        let mut small = after.clone();
        small.set_tab_url(large, "https://small.test").unwrap();
        p.queue(true, &after, &small);
        assert_eq!(p.sync(true, NOW + 5, &small).unwrap(), Progress::Current);
        assert_eq!(p.sync(false, NOW + 6, initial).unwrap(), Progress::Current);
        assert_eq!(p.pending(true), (0, None), "{action}");
        assert_eq!(p.pending(false), (0, None), "{action}");
        assert_eq!(p.winners(true), p.winners(false), "{action}");
    }

    #[test]
    fn held_edits_with_a_two_pane_split_and_a_plain_tab_are_unchanged() {
        let mut open = Workspace::default();
        open.profile_bindings.insert("Default".into(), PROFILE);
        open.profile_names.insert(
            "Default".into(),
            ProfileName { name: "Home".into(), user_renamed: true },
        );
        open.create_space("w", "Home", "home").unwrap();
        open.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
        open.create_tab("w", "https://one.test").unwrap();
        let one = open.selected("w").unwrap().to_owned();
        open.create_tab("w", "https://two.test").unwrap();
        let two = open.selected("w").unwrap().to_owned();
        let split = open.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
        open.move_item(&split, "folder", 0, false).unwrap();
        open.create_tab("w", "https://large.test").unwrap();
        let large = open.selected("w").unwrap().to_owned();
        check_unchanged(&open, &large, &one, &two, "rename_open");

        let mut plain = Workspace::default();
        plain.profile_bindings.insert("Default".into(), PROFILE);
        plain.profile_names.insert(
            "Default".into(),
            ProfileName { name: "Home".into(), user_renamed: true },
        );
        plain.create_space("w", "Home", "home").unwrap();
        plain.create_tab("w", "https://plain.test").unwrap();
        let plain_tab = plain.selected("w").unwrap().to_owned();
        plain.create_tab("w", "https://large.test").unwrap();
        let large = plain.selected("w").unwrap().to_owned();
        check_unchanged(&plain, &large, &plain_tab, &plain_tab, "rename_plain");
    }
}
