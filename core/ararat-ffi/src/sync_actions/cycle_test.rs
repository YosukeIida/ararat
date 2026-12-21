#[path = "../../../ararat-core/tests/sync_support/http_origin.rs"]
mod http_origin;
use http_origin::loopback;
use super::*;
use crate::{SyncClockReading, SyncHttpRequest, SyncHttpResponse};
use ararat_core::model::{Op, ProfileId, ProfileName, Record};
use ararat_core::sync::{
    crypto::{Sealed, public_key},
    membership::DeviceKeys,
    merge::LogState,
    wire::*,
};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
pub fn advance_clock(ms: u64) -> bool {
    advance(ms);
    true
}
pub static NOW: AtomicU64 = AtomicU64::new(1_796_000_000_000);
pub static REQS: AtomicUsize = AtomicUsize::new(0);
pub fn advance(ms: u64) {
    NOW.fetch_add(ms, SeqCst);
}

const GENERATION: [u8; 16] = [43; 16];
const OPERATOR: [u8; 32] = [66; 32];
static SECOND_GROUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MEASURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn send(
    method: &str,
    url: &str,
    headers: Vec<(String, String)>,
    body: &[u8],
) -> (u16, Vec<u8>, Option<u64>) {
    use std::io::{Read, Write};
    REQS.fetch_add(1, SeqCst);
    advance(100);
    let host = loopback().strip_prefix("http://").unwrap();
    let mut s = std::net::TcpStream::connect(host).unwrap();
    let path = url.strip_prefix(loopback()).unwrap();
    let mut m = format!(
        "{method} {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\nX-Test-Clock: {}\r\n",
        NOW.load(SeqCst)
    );
    if SECOND_GROUP.load(SeqCst) {
        m.push_str("X-Test-Second-Group: 1\r\n");
    }
    for (k, v) in headers {
        m.push_str(&format!("{k}: {v}\r\n"));
    }
    m.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
    s.write_all(m.as_bytes()).unwrap();
    s.write_all(body).unwrap();
    let mut r = Vec::new();
    s.read_to_end(&mut r).unwrap();
    let b = r.split_off(r.windows(4).position(|p| p == b"\r\n\r\n").unwrap() + 4);
    let headers = std::str::from_utf8(&r).unwrap();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    if MEASURE.load(SeqCst) {
        let kind = if path.contains("/log-range?") {
            "logs"
        } else if path.contains("blobs?names=") {
            "chunks"
        } else if path.contains("blobs?device=") {
            "tail"
        } else if path.contains("/blobs/") {
            let raw = if method == "GET" { b.as_slice() } else { body };
            let header = decode(raw, LOG_LIMIT + 1024)
                .ok()
                .and_then(|v| Header::parse(v.as_array()?.first()?).ok());
            if matches!(header.map(|h| h.coordinate), Some(Coordinate::Chunk { .. })) {
                "chunk"
            } else {
                "log"
            }
        } else if path.contains("/snapshot-stage/") {
            "chunk"
        } else if path.contains("/snapshots/") {
            "manifest"
        } else if path.ends_with("/snapshots") {
            "checkpoint"
        } else if path.ends_with("/time") {
            "clock"
        } else {
            "other"
        };
        eprintln!(
            "cost {} {method} {kind} {status} {} {}",
            NOW.load(SeqCst),
            body.len(),
            b.len()
        );
    }
    let retry = headers
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("Retry-After"))
        .map(|(_, value)| value.trim().parse().unwrap());
    (status, b, retry)
}
type Hook = Box<dyn FnMut(&str, &str, &[u8], u16) + Send>;
#[derive(Default)]
pub struct Mac {
    on_read: Mutex<Option<Box<dyn Fn() + Send>>>,
    pins: Mutex<Option<Vec<u8>>>,
    lose_reply: Mutex<Option<String>>,
    forget: std::sync::atomic::AtomicBool,
    refusal: Mutex<Option<Value>>,
    quota: std::sync::atomic::AtomicBool,
    roster: Mutex<Option<Vec<u8>>>,
    replay: std::sync::atomic::AtomicBool,
    range_limit: AtomicUsize,
    busy: std::sync::atomic::AtomicBool,
    prepare_conflict: std::sync::atomic::AtomicBool,
    hook: Mutex<Option<Hook>>,
    before: Mutex<Option<Box<dyn FnMut(&str, &str) -> bool + Send>>>,
    log: Mutex<Vec<(u64, String, String, u16)>>,
}
impl SyncPlatform for Mac {
    fn allocate_profiles(
        &self,
        n: u64,
        _: Vec<String>,
        _: Vec<String>,
    ) -> Result<Vec<String>, CoreError> {
        Ok((0..n).map(|i| format!("Profile {}", i + 1)).collect())
    }
    fn remove_legacy_sync(&self, _: Option<String>) -> bool {
        true
    }
    fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> {
        if let Some(check) = self.on_read.lock().unwrap().as_ref() {
            check();
        }
        Ok(self.pins.lock().unwrap().clone())
    }
    fn pin_advance(&self, e: Option<Vec<u8>>, n: Vec<u8>) -> Result<(), CoreError> {
        let mut p = self.pins.lock().unwrap();
        assert_eq!(*p, e);
        *p = Some(n);
        Ok(())
    }
    fn clock(&self) -> Option<SyncClockReading> {
        Some(SyncClockReading {
            boot: "b".into(),
            monotonic_millis: NOW.load(SeqCst),
        })
    }
    fn request(&self, mut q: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> {
        if let Some(f) = self.before.lock().unwrap().as_mut()
            && f(&q.method, &q.url)
        {
            return Err(invalid("cut"));
        }
        if q.url.ends_with("/blobs") && self.forget.swap(false, SeqCst) {
            q.headers.insert("X-Test-Forget".into(), "1".into());
        }
        if q.url.ends_with("/prepare") && self.prepare_conflict.swap(false, SeqCst) {
            return Ok(SyncHttpResponse {
                status: 409,
                retry_after: None,
                body: vec![],
            });
        }
        if q.url.contains("-range?") && self.range_limit.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)) == Ok(1) {
            return Ok(SyncHttpResponse {
                status: 429,
                retry_after: Some(86400 - NOW.load(SeqCst) / 1000 % 86400),
                body: encode(&array([uint(429), text("range")])),
            });
        }
        if self.busy.swap(false, SeqCst) {
            return Ok(SyncHttpResponse {
                status: 429,
                retry_after: Some(137),
                body: vec![],
            });
        }
        if q.method == "PUT"
            && q.url.contains("/blobs/")
            && let Some(delay) = self.refusal.lock().unwrap().take()
        {
            return Ok(SyncHttpResponse {
                status: 507,
                retry_after: None,
                body: encode(&array([uint(507), delay])),
            });
        }
        if q.method == "PUT" && self.quota.swap(false, SeqCst) {
            q.headers.insert("X-Test-Quota".into(), "1".into());
        }
        let (status, body, retry_after) =
            send(&q.method, &q.url, q.headers.into_iter().collect(), &q.body);
        if q.url.contains("/bootstrap?after=") {
            let mut roster = self.roster.lock().unwrap();
            if self.replay.swap(false, SeqCst) {
                return Ok(SyncHttpResponse {
                    retry_after,
                    status,
                    body: roster.take().unwrap(),
                });
            }
            if roster.is_none() && status == 200 {
                *roster = Some(body.clone());
            }
        }
        self.log
            .lock()
            .unwrap()
            .push((NOW.load(SeqCst), q.method.clone(), q.url.clone(), status));
        let mut lost = self.lose_reply.lock().unwrap();
        if status == 200
            && q.method != "GET"
            && lost.as_ref().is_some_and(|part| q.url.contains(part))
        {
            lost.take();
            return Err(invalid("lost reply"));
        }
        drop(lost);
        let h = self.hook.lock().unwrap().take();
        if let Some(mut h) = h {
            h(&q.method, &q.url, &q.body, status);
            let mut s = self.hook.lock().unwrap();
            if s.is_none() {
                *s = Some(h);
            }
        }
        Ok(SyncHttpResponse {
            retry_after,
            status,
            body,
        })
    }
}
struct Raw;
impl ararat_core::sync::transport::Transport for Raw {
    fn execute(
        &self,
        r: ararat_core::sync::transport::Request,
    ) -> SyncResult<ararat_core::sync::transport::Response> {
        let (status, body, _) = send(
            r.method.as_str(),
            &r.url,
            r.headers.into_iter().collect(),
            &r.body,
        );
        Ok(ararat_core::sync::transport::Response { status, body })
    }
}
fn relay_clock() -> SyncResult<u64> {
    advance(1100);
    Ok(NOW.load(SeqCst) / 1000)
}
static CLOCK: fn() -> SyncResult<u64> = relay_clock;
pub struct Peer {
    keys: DeviceKeys,
    state: LogState,
    epoch: Arc<Epoch>,
    basis: Digest,
    read: [u8; 32],
    n: usize,
}
impl Peer {
    fn client(&self) -> Client<'static> {
        Client::new(
            &Raw,
            loopback(),
            self.epoch.group(),
            GENERATION,
            self.keys.signing.clone(),
        )
        .unwrap()
        .with_relay_clock(&CLOCK)
    }
    fn refresh(&mut self) {
        advance(61_000);
        let c = CatchUp {
            epoch: &self.epoch,
            previous: None,
            read_seed: &self.read,
            relay_millis: NOW.load(SeqCst),
            recovery_approval: None,
        };
        let s = c
            .fetch_initial(&self.client(), self.keys.candidate().unwrap().id)
            .unwrap();
        self.state = s.state().clone();
        self.basis = s.checkpoint();
    }
    fn seal(&self, operation: Operation) -> Sealed {
        let d = self.keys.candidate().unwrap().id;
        let prior = self.state.head(&d);
        let log = Log {
            base: self.basis,
            dependencies: self.state.heads(),
            clock: self
                .state
                .high_water()
                .advance(None, NOW.load(SeqCst) / 1000 * 1000, d)
                .unwrap(),
            operations: if operation.verb == Verb::Delete {
                let rows = self.state.winners();
                ararat_core::sync::records::expand(
                    &operation,
                    rows[&operation.key].operation.body.as_deref(),
                )
                .unwrap()
            } else {
                vec![operation]
            },
        };
        self.epoch
            .seal(
                Header {
                    group: self.epoch.group(),
                    epoch: self.epoch.epoch(),
                    device: d,
                    coordinate: Coordinate::Log(prior.map_or(1, |h| h.dot.seq + 1)),
                    previous: prior.map(|h| h.digest),
                    revision: self.epoch.revision(),
                    name: [0; 32],
                    checkpoint: Some(self.basis),
                    guard: None,
                },
                &encode(&log.value()),
                &self.keys.signing,
            )
            .unwrap()
    }
    fn post(&mut self, size: usize) -> SyncResult<()> {
        advance(1500);
        self.n += 1;
        let s = self.seal(Operation {
            key: Key {
                kind: "test".into(),
                schema: 2,
                id: format!("p{}", self.n % 7),
            },
            verb: Verb::Put,
            body: Some(format!("\"{}\"", "x".repeat(size)).into_bytes()),
        });
        self.client().append(&s, 0)?;
        self.state.admit(
            &self.epoch,
            self.epoch.open(&s.raw, &s.header.name)?,
            NOW.load(SeqCst),
        )?;
        Ok(())
    }
}

fn begin(
    tabs: usize,
) -> (
    Arc<WorkspaceStore>,
    Arc<Mac>,
    Arc<SyncGroupAction>,
    Arc<SyncLeaseAction>,
    std::path::PathBuf,
    SyncInitialApproval,
) {
    advance(61_000);
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.scratch")
        .join(format!(
            "review-{}-{}",
            std::process::id(),
            NOW.load(SeqCst)
        ));
    std::fs::create_dir_all(&dir).unwrap();
    let mac = Arc::new(Mac::default());
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    {
        let ops = vec![
            Op::Put(Record::ProfileName {
                directory: "Default".into(),
                value: ProfileName {
                    name: "P".into(),
                    user_renamed: true,
                },
            }),
            Op::Put(Record::ProfileBinding {
                directory: "Default".into(),
                profile_id: ProfileId([4; 16]),
            }),
        ];
        ws.store.write_confirmed(ops.clone()).unwrap();
        let mut w = ws.workspace.lock().unwrap();
        for o in &ops {
            w.apply(o);
        }
        let ops = w.create_space("w", "Home", "home").unwrap();
        ws.store.write_confirmed(ops).unwrap();
        for i in 0..tabs.min(3) {
            let ops = w
                .create_tab("w", &format!("https://example.test/{i}"))
                .unwrap();
            ws.store.write(ops);
        }
        if tabs > 3 {
            let mut item = w.items[w.selected("w").unwrap()].clone();
            let mut ops = Vec::new();
            for i in 3..tabs {
                item.id = format!("{i:032x}");
                item.membership.order = format!("V{i:08}z");
                ops.push(Op::Put(Record::Item(item.clone())));
                ops.push(Op::Put(Record::LastSelected {
                    item: item.id.clone(),
                    at: NOW.load(SeqCst),
                }));
            }
            for op in &ops {
                w.apply(op);
            }
            ws.store.write(ops);
        }
        ws.store.flush().unwrap();
    }
    let backup = dir.join("backup").to_string_lossy().into_owned();
    let g = ws
        .prepare_sync_genesis(
            loopback().into(),
            GENERATION.to_vec(),
            backup.clone(),
            "{}".into(),
        )
        .unwrap();
    let group = g.confirm_signature(mac.clone());
    let p = group
        .initial_preview(ws.clone(), backup.clone(), "{}".into(), mac.clone())
        .unwrap();
    assert!(p.readiness);
    let lease = group.initial_acquire(mac.clone()).unwrap();
    group
        .initial_begin(
            ws.clone(),
            lease.clone(),
            SyncInitialApproval {
                backup: backup.clone(),
                approval: p.approval.clone(),
                choices: "{}".into(),
                creator: true,
            },
            mac.clone(),
        )
        .unwrap();
    (
        ws,
        mac,
        group,
        lease,
        dir,
        SyncInitialApproval {
            backup,
            approval: p.approval,
            choices: "{}".into(),
            creator: true,
        },
    )
}

#[test]
#[ignore]
fn publication_duplicate_approval_keeps_the_live_lease() {
    let (ws, mac, group, lease, _, approval) = begin(1);
    let duplicate = group.initial_acquire(mac.clone()).unwrap();
    assert_eq!(duplicate.lease_id(), lease.lease_id());
    assert!(
        group
            .initial_begin(ws, duplicate, approval, mac.clone())
            .is_err()
    );
    group.initial_renew(lease, mac).unwrap();
}

#[test]
#[ignore]
fn publication_missing_append() {
    resume_append(false);
}

#[test]
#[ignore]
fn publication_lost_receipt() {
    resume_append(true);
}

fn resume_append(accepted: bool) {
    let (ws, mac, group, lease, dir, _) = begin(1);
    if accepted {
        mac.lose_reply.lock().unwrap().replace("/blobs/".into());
    } else {
        *mac.before.lock().unwrap() = Some(Box::new(|method, url| {
            method == "PUT" && url.contains("/blobs/")
        }));
    }
    assert!(
        group
            .initial_step(ws.clone(), lease.clone(), "w".into(), mac.clone())
            .is_err()
    );
    mac.before.lock().unwrap().take();
    drop(ws);
    advance(2_400_000);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    let renewed = group
        .resume_initial(
            ws.clone(),
            ws.sync_initial_lease().unwrap().unwrap(),
            mac.clone(),
        )
        .unwrap();
    assert_ne!(renewed.lease_id(), lease.lease_id());
    if accepted {
        assert!(matches!(
            group
                .initial_step(ws.clone(), renewed.clone(), "w".into(), mac.clone())
                .unwrap(),
            SyncPublicationStep::Sent
        ));
    } else {
        mac.lose_reply.lock().unwrap().replace("/snapshots".into());
        assert!(
            group
                .initial_step(ws.clone(), renewed.clone(), "w".into(), mac.clone())
                .is_err()
        );
        assert!(mac.lose_reply.lock().unwrap().is_none());
        assert_eq!(
            ws.sync_initial_lease().unwrap().unwrap(),
            renewed.lease_id()
        );
    }
    drop(ws);
    advance(301_000);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    let id = ws.sync_initial_lease().unwrap().unwrap();
    mac.lose_reply
        .lock()
        .unwrap()
        .replace("/exclusive-lease".into());
    assert!(
        group
            .resume_initial(ws.clone(), id.clone(), mac.clone())
            .is_err()
    );
    advance(601_000);
    assert!(
        matches!(group.initial_acquire(mac.clone()), Err(CoreError::Store { message }) if message.starts_with("Waiting for the exclusive sync lease."))
    );
    let current = group.resume_initial(ws.clone(), id, mac.clone()).unwrap();
    assert_eq!(current.lease_id(), renewed.lease_id());
    for _ in 0..3 {
        match group
            .initial_step(ws.clone(), current.clone(), "w".into(), mac.clone())
            .unwrap()
        {
            SyncPublicationStep::Installed { .. } => break,
            SyncPublicationStep::Sent => advance(5000),
            _ => panic!("publication stopped"),
        }
    }
    assert!(ws.sync_active());
    assert_eq!(
        mac.log
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.1 == "PUT" && r.2.contains("/blobs/") && r.3 == 200)
            .count(),
        2
    );
    use ararat_core::sync::records::{self, Body, ItemBodyKind};
    let state = ws.store.sync_state().unwrap();
    assert_eq!(state.heads()[0].dot.seq, 2);
    let tabs: Vec<_> = state
        .winners()
        .into_iter()
        .filter_map(|(key, value)| {
            let Body::Item(item) =
                records::parse(&key, value.operation.body.as_deref()?).unwrap()?
            else {
                return None;
            };
            let ItemBodyKind::Tab { url, .. } = item.kind else {
                return None;
            };
            Some(url)
        })
        .collect();
    assert_eq!(tabs, ["https://example.test/0"]);
}

fn setup(
    tabs: usize,
) -> (
    Arc<WorkspaceStore>,
    Arc<Mac>,
    Arc<SyncGroupAction>,
    Peer,
    std::path::PathBuf,
) {
    let (ws, mac, group, lease, dir, _) = begin(tabs);
    loop {
        match group
            .initial_step(ws.clone(), lease.clone(), "w".into(), mac.clone())
            .unwrap()
        {
            SyncPublicationStep::Installed { .. } => break,
            SyncPublicationStep::Sent => advance(5000),
            _ => panic!(),
        }
    }
    if MEASURE.load(SeqCst) {
        eprintln!("published");
    }
    let op = public_key(&OPERATOR);
    let keys = DeviceKeys::generate().unwrap();
    let c = Client::new(
        &Raw,
        loopback(),
        group.epoch.group(),
        GENERATION,
        keys.signing.clone(),
    )
    .unwrap()
    .with_relay_clock(&CLOCK);
    let offer = c
        .lookup_recovery(&group.secrets.phrase().unwrap(), 0)
        .unwrap();
    let prepared = c
        .begin_recovery(&offer, keys.candidate().unwrap(), &op, 0)
        .unwrap();
    let adm = keys
        .admit(
            &ararat_core::sync::membership::AdmissionTarget::current(&prepared),
            None,
        )
        .unwrap();
    let add =
        ararat_core::sync::membership::Proposal::add(&prepared, &group.secrets, adm, None).unwrap();
    c.submit_recovery(&offer, &add, 0).unwrap();
    let now = restore_sync_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let mut peer = Peer {
        keys,
        state: LogState::default(),
        epoch: now.epoch.clone(),
        basis: [0; 32],
        read: *read,
        n: 0,
    };
    peer.refresh();
    (ws, mac, now, peer, dir)
}
impl SyncGenesisAction {
    fn confirm_signature(&self, p: Arc<Mac>) -> Arc<SyncGroupAction> {
        let g = &self.genesis;
        let sig = g.request.sign(&OPERATOR);
        let op = public_key(&OPERATOR);
        let p = Platform(p);
        let c = Client::new(
            &p,
            loopback(),
            g.request.group,
            GENERATION,
            g.keys.signing.clone(),
        )
        .unwrap();
        c.create(g, &op, &sig, c.time().unwrap()).unwrap();
        Arc::new(SyncGroupAction {
            epoch: Arc::new(g.epoch().unwrap()),
            secrets: EpochSecrets {
                content: g.secrets.content.clone(),
                recovery: g.secrets.recovery.clone(),
            },
            device: Arc::new(SyncDeviceAction {
                keys: DeviceKeys {
                    signing: g.keys.signing.clone(),
                    sealing: g.keys.sealing.clone(),
                },
            }),
            origin: loopback().into(),
            operator: op,
        })
    }
}
pub fn open(path: &std::path::Path, mac: Arc<Mac>) -> Arc<WorkspaceStore> {
    let (store, workspace) =
        ararat_core::storage::Store::open_pinned(path, None, Arc::new(Platform(mac))).unwrap();
    Arc::new(WorkspaceStore {
        store,
        workspace: Mutex::new(workspace.into()),
        live: Mutex::new(ararat_core::live::Live::new()),
        private: false,
        sync_attempts: Default::default(),
        sync_installs: Default::default(),
        sync_page_changes: Default::default(),
        receive: Default::default(),
    })
}

#[test]
#[ignore]
fn receive_cost_and_interruption() {
    let (ws, mac, group, mut peer, dir) = setup(3);
    let cycle = |ws: &Arc<WorkspaceStore>, send| {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            send,
        )
    };
    let measure = |ws: &Arc<WorkspaceStore>, count, send| {
        let start = NOW.load(SeqCst);
        let n = mac.log.lock().unwrap().len();
        let result = cycle(ws, send).unwrap();
        let elapsed = NOW.load(SeqCst) - start;
        let requests = mac.log.lock().unwrap().len() - n;
        eprintln!(
            "tail {count}, send {send}, {elapsed} ms, {requests} requests, {}",
            result.progress
        );
        (elapsed, requests)
    };
    advance(61_000);
    let first = cycle(&ws, false).unwrap().capacity.unwrap();
    assert!(first.logs > 0 && first.available > 0);
    assert!(cycle(&ws, false).unwrap().capacity.is_none());
    let mut tail = peer.state.heads().iter().map(|h| h.dot.seq).sum::<u64>();
    for count in [10, 50, 200, 500] {
        for _ in tail..count {
            peer.post(8).unwrap();
        }
        tail = count;
        advance(61_000);
        let start = mac.log.lock().unwrap().len();
        measure(&ws, count, false);
        assert_eq!(
            mac.log.lock().unwrap()[start..]
                .iter()
                .any(|r| r.2.contains("/log-range?")),
            count > 10
        );
        assert_eq!(measure(&ws, count, true), (300, 3));
    }
    for _ in 0..500 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    let before = mac.log.lock().unwrap().len();
    let mut first_page = true;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        url.contains("/log-range?") && !std::mem::take(&mut first_page)
    }));
    assert!(cycle(&ws, false).is_err());
    *mac.before.lock().unwrap() = None;
    let progress = ws.sync_check_progress().unwrap();
    assert_eq!(progress.step, "logs");
    assert!(progress.checked < progress.target && progress.waiting.is_some());
    let first = mac.log.lock().unwrap()[before..]
        .iter()
        .find(|r| r.2.contains("/log-range?"))
        .unwrap()
        .2
        .clone();
    drop(ws);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    advance(61_000);
    let resumed = measure(&ws, 1000, false);
    assert!(resumed.0 < 120_000 && resumed.1 < 81);
    assert_eq!(
        mac.log.lock().unwrap()[before..]
            .iter()
            .filter(|r| r.2 == first)
            .count(),
        1
    );
    advance(61_000);
    let peer = Arc::new(Mutex::new(peer));
    let racer = peer.clone();
    let mut raced = false;
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if url.ends_with("/snapshot-stage") && status == 200 && !raced {
            raced = true;
            racer.lock().unwrap().post(8).unwrap();
        }
    }));
    ws.rename_space("w".into(), "home".into(), "While away".into())
        .unwrap();
    ws.store.flush().unwrap();
    assert!(measure(&ws, 1000, true).0 < 60_000);
    let log = mac.log.lock().unwrap();
    let leases: Vec<_> = log[before..]
        .iter()
        .filter(|r| r.2.ends_with("/exclusive-lease") && r.3 == 200)
        .collect();
    assert_eq!(leases.len(), 2);
    let held = leases[1].0 - leases[0].0;
    eprintln!("lease held {held} ms");
    assert!(held < 60_000);
    assert!(log.last().unwrap().2.contains("/blobs/"));
    drop(log);
    assert_eq!(ws.sync_pending().unwrap().queued, 0);
    mac.hook.lock().unwrap().take();
    let mut peer = peer.lock().unwrap();
    peer.refresh();
    let sync = || {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            true,
        )
        .unwrap()
    };
    sync();
    for _ in 0..500 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    let start = NOW.load(SeqCst);
    sync();
    let elapsed = NOW.load(SeqCst) - start;
    eprintln!("all 500 new {elapsed} ms");
    assert!(elapsed <= 120_000);
    let saved = ws.store.sync_state().unwrap();
    let author = group.device.keys.candidate().unwrap().id;
    let fresh = || {
        let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
        let catchup = CatchUp {
            epoch: &group.epoch,
            previous: None,
            read_seed: &read,
            relay_millis: NOW.load(SeqCst),
            recovery_approval: None,
        };
        let joining = open(&dir.join("joining.sqlite"), Arc::new(Mac::default()));
        catchup.restart(
            &group
                .client(&Platform(mac.clone()))
                .unwrap()
                .with_relay_clock(&CLOCK),
            None,
            author,
            false,
            &joining.store,
        )
    };
    advance(61_000);
    let before = mac.log.lock().unwrap().len();
    let mut first_page = true;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        url.contains("/log-range?") && !std::mem::take(&mut first_page)
    }));
    assert_eq!(fresh().err().unwrap().0, "Relay request failed");
    *mac.before.lock().unwrap() = None;
    advance(61_000);
    assert_eq!(fresh().unwrap().state().winners(), saved.winners());
    let log = mac.log.lock().unwrap();
    let first = log[before..]
        .iter()
        .find(|r| r.2.contains("/log-range?"))
        .unwrap();
    assert_eq!(log[before..].iter().filter(|r| r.2 == first.2).count(), 1);
    drop(log);
    mac.forget.store(true, SeqCst);
    advance(61_000);
    sync();
    advance(61_000);
    let failure = fresh().err().unwrap();
    assert_eq!(
        failure.0,
        "Some sync data is missing, so this Mac can’t finish yet. Try again later."
    );
    assert_eq!(saved, ws.store.sync_state().unwrap());
    advance(61_000);
    ws.rename_space("w".into(), "home".into(), "After loss".into())
        .unwrap();
    ws.store.flush().unwrap();
    sync();
    assert_eq!(ws.sync_pending().unwrap().queued, 0);
    for _ in 0..12 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    sync();
    advance(61_000);
    let recovered = fresh().unwrap();
    assert_ne!(recovered.checkpoint(), peer.basis);
    assert_eq!(
        recovered.state().winners(),
        ws.store.sync_state().unwrap().winners()
    );
    peer.refresh();
    let start = NOW.load(SeqCst);
    let mut longest = 0;
    for i in 0..120 {
        let due = start + i * 30_000;
        advance(due.checked_sub(NOW.load(SeqCst)).unwrap());
        peer.post(8).unwrap();
        ws.rename_space("w".into(), "home".into(), format!("Change {i}"))
            .unwrap();
        ws.store.flush().unwrap();
        sync();
        assert_eq!(ws.sync_pending().unwrap().queued, 0);
        let id = peer.keys.candidate().unwrap().id;
        assert_eq!(
            ws.store.sync_state().unwrap().head(&id),
            peer.state.head(&id)
        );
        longest = longest.max(NOW.load(SeqCst) - due);
        assert!(longest < 15_000);
    }
    eprintln!("120 pairs, longest {longest} ms");
    peer.refresh();
    let draft = snapshot::seal(
        &peer.epoch,
        &peer.state,
        Purpose::Periodic,
        [77; 16],
        &peer.keys.signing,
    )
    .unwrap();
    let checkpoint = peer
        .client()
        .publish_checkpoint(&draft, peer.epoch.roster_tip(), None, 0, None)
        .unwrap();
    advance(61_000);
    sync();
    let new = DeviceKeys::generate().unwrap();
    let id = peer.keys.candidate().unwrap().id;
    let replacement = ararat_core::sync::membership::Proposal::replace(
        &peer.epoch,
        &group.secrets,
        &peer.keys,
        &new,
        peer.state.head(&id),
    )
    .unwrap();
    peer.client().submit_membership(&replacement, 0).unwrap();
    advance(61_000);
    let before = mac.log.lock().unwrap().len();
    let active = sync();
    assert!(
        !mac.log.lock().unwrap()[before..]
            .iter()
            .any(|r| r.2.contains("?device="))
    );
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let target = group
        .client(&Platform(mac.clone()))
        .unwrap()
        .heads(1, NOW.load(SeqCst) / 1000, &read)
        .unwrap();
    assert_ne!(target.checkpoint, checkpoint);
    assert_eq!(target.roster, active.group.epoch.roster_tip());
    let pins = mac.pin_read().unwrap();
    mac.replay.store(true, SeqCst);
    assert!(cycle(&ws, false).is_err());
    assert_eq!(mac.pin_read().unwrap(), pins);
    mac.busy.store(true, SeqCst);
    let error = run_credential_sync(
        ws.clone(),
        group.credential_bytes().unwrap(),
        mac.clone(),
        true,
    )
    .err()
    .unwrap();
    assert!(error.to_string().contains("137 seconds"));
    advance(138_000);
    ws.rename_space("w".into(), "home".into(), "Capacity".into())
        .unwrap();
    ws.store.flush().unwrap();
    *mac.refusal.lock().unwrap() = Some(uint(300));
    let tail = cycle(&ws, true).unwrap();
    assert_eq!(tail.wait, Some(300));
    assert_eq!(tail.storage_full, None);
    advance(301_000);
    *mac.refusal.lock().unwrap() = Some(Value::Null);
    let stopped = cycle(&ws, true).unwrap();
    assert_eq!(stopped.storage_full, Some(true));
    assert!(stopped.daily_limit.is_none());
    assert_eq!(cycle(&ws, false).unwrap().storage_full, None);
    assert_eq!(cycle(&ws, true).unwrap().storage_full, Some(false));
    advance(61_000);
    let probes = mac
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.2.ends_with("/limits"))
        .count();
    mac.quota.store(true, SeqCst);
    ws.rename_space("w".into(), "home".into(), "Quota".into())
        .unwrap();
    ws.store.flush().unwrap();
    for suffix in ["/blobs", "/limits"] {
        *mac.before.lock().unwrap() = Some(Box::new(move |_, url| url.ends_with(suffix)));
        let error = cycle(&ws, true).err().unwrap();
        assert!(matches!(error, CoreError::Sync { message, kind: crate::SyncFailureKind::TemporaryNetwork } if message == "Relay request failed"));
        assert!(!ws.sync_pending().unwrap().paused);
    }
    *mac.before.lock().unwrap() = None;
    assert_eq!(ws.sync_pending().unwrap().sealed, 1);
    let pending = sync();
    assert_eq!(pending.storage_full, None);
    assert!(pending.wait.is_some_and(|s| s <= 86400 && s > 0));
    assert_eq!(pending.daily_limit.unwrap().reset.unwrap() % 86400, 0);
    ws.rename_space("w".into(), "home".into(), "Waiting".into())
        .unwrap();
    ws.store.flush().unwrap();
    let before = mac.log.lock().unwrap().len();
    for _ in 0..2 {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            false,
        )
        .unwrap();
    }
    assert_eq!(mac.log.lock().unwrap().len() - before, 6);
    assert_eq!(
        mac.log
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.2.ends_with("/limits"))
            .count(),
        probes + 1
    );
    assert_eq!(ws.sync_pending().unwrap().queued, 1);
    assert_eq!(ws.sync_pending().unwrap().sealed, 1);
}

#[test]
#[ignore]
fn publication_lost_checkpoint_release() {
    let (ws, mac, group, mut peer, dir) = setup(1);
    for _ in 0..5 {
        peer.post(900_000).unwrap();
    }
    let mut raced = false;
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if url.ends_with("/snapshot-stage") && status == 200 && !raced {
            raced = true;
            peer.post(8).unwrap();
        }
    }));
    let mut leases = 0;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/exclusive-lease") {
            leases += 1;
            return leases == 2;
        }
        false
    }));
    let cycle = |ws| run_credential_sync(ws, group.credential_bytes().unwrap(), mac.clone(), true);
    assert!(cycle(ws).is_err());
    assert!(
        mac.log
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.2.ends_with("/snapshots") && r.3 == 200)
    );
    mac.before.lock().unwrap().take();
    advance(601_000);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    ws.rename_space("w".into(), "home".into(), "After restart".into())
        .unwrap();
    ws.store.flush().unwrap();
    cycle(ws.clone()).unwrap();
    assert_eq!(ws.sync_pending().unwrap().sealed, 1);
    assert_eq!(
        ws.store.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Accepted)
    );
}

#[test]
#[ignore]
fn receiving_a_folder_deletion_excludes_tab_moves_until_signing() {
    let (ws, mac, group, mut peer, dir) = setup(1);
    let cycle = || {
        advance(61_000);
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            true,
        )
        .unwrap();
    };
    let tab = ws
        .workspace
        .lock()
        .unwrap()
        .items
        .values()
        .find(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. }))
        .unwrap()
        .id
        .clone();
    ws.create_folder(
        "w".into(),
        "gone".into(),
        "Gone".into(),
        "home:pinned".into(),
        0,
        vec![],
    )
    .unwrap();
    cycle();
    cycle();
    peer.refresh();
    let deletion = peer.seal(Operation {
        key: Key::v1("item", "gone"),
        verb: Verb::Delete,
        body: None,
    });
    peer.client().append(&deletion, 0).unwrap();
    ws.rename_space("w".into(), "home".into(), "Local".into())
        .unwrap();
    let mut before = ws.workspace.lock().unwrap().clone();
    before.move_item(&tab, "gone", 0, false).unwrap();
    let installs = ws.sync_install_count();
    let attempts = ws.sync_attempts();
    let observed = Arc::new(Mutex::new(Vec::new()));
    let checks = observed.clone();
    let weak = Arc::downgrade(&ws);
    *mac.on_read.lock().unwrap() = Some(Box::new(move || {
        let ws = weak.upgrade().unwrap();
        if ws.sync_install_count() > installs && ws.sync_attempts() == attempts {
            checks
                .lock()
                .unwrap()
                .push(ws.workspace.try_lock().is_err());
        }
    }));
    cycle();
    *mac.on_read.lock().unwrap() = None;
    assert_eq!(ws.sync_attempts(), attempts + 1);
    assert!(!ws.workspace.lock().unwrap().items.contains_key("gone"));
    assert!(
        ws.move_item("w".into(), tab, "gone".into(), 0, false)
            .is_err()
    );
    let checks = observed.lock().unwrap();
    assert!(
        !checks.is_empty() && checks.iter().all(|locked| *locked),
        "{checks:?}"
    );
    drop(ws);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore]
fn browsing_during_receive() {
    let (ws, mac, group, mut peer, _) = setup(3);
    let cycle = || {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            true,
        )
    };
    advance(61_000);
    cycle().unwrap();
    let tab = ws
        .workspace
        .lock()
        .unwrap()
        .items
        .values()
        .find(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
        .unwrap()
        .id
        .clone();
    for _ in 0..500 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    advance(60_000 - NOW.load(SeqCst) % 60_000);
    let start = NOW.load(SeqCst);
    let before = mac.log.lock().unwrap().len();
    let editor = ws.clone();
    let mut list = true;
    let visits = Arc::new(AtomicUsize::new(0));
    let count = visits.clone();
    let mut next = start + 7500;
    *mac.hook.lock().unwrap() = Some(Box::new(move |method, url, _, _| {
        if list && method == "GET" && url.ends_with("/blobs") {
            list = false;
            editor
                .rename_space("w".into(), "home".into(), "Reading".into())
                .unwrap();
            editor.store.flush().unwrap();
        }
        if url.contains("/log-range?") {
            advance(15_000);
        }
        while NOW.load(SeqCst) >= next {
            next += 15_000;
            let n = count.fetch_add(1, SeqCst);
            let ops = editor
                .workspace
                .lock()
                .unwrap()
                .set_tab_url(&tab, &format!("https://visit.test/{n}"))
                .unwrap();
            editor.store.write_confirmed(ops).unwrap();
        }
    }));
    for _ in 0..8 {
        let result = cycle();
        assert!(!ws.sync_pending().unwrap().paused, "{:?}", result.err());
        match result {
            Ok(_) => break,
            Err(CoreError::Store { message })
                if message == "Local edits changed during sync. Try again." =>
            {
                advance(1000)
            }
            Err(error) => panic!("{error:?}"),
        }
    }
    mac.hook.lock().unwrap().take();
    let log = mac.log.lock().unwrap();
    let requests = &log[before..];
    let first = &requests
        .iter()
        .find(|r| r.2.contains("/log-range?"))
        .unwrap()
        .2;
    assert_eq!(requests.iter().filter(|r| &r.2 == first).count(), 1);
    let elapsed = NOW.load(SeqCst) - start;
    eprintln!(
        "500 logs in {elapsed} ms, {} visits, {} requests",
        visits.load(SeqCst),
        requests.len()
    );
    assert!(visits.load(SeqCst) >= 2);
    assert!(elapsed < 180_000);
    assert_eq!(ws.store.sync_state().unwrap().heads(), peer.state.heads());
}

#[test]
#[ignore]
fn lease_blocks_writes_but_not_receive() {
    let (ws, mac, group, mut peer, _) = setup(1);
    let cycle = |send| {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            send,
        )
    };
    advance(61_000);
    cycle(true).unwrap();
    advance(61_000);
    cycle(true).unwrap();
    peer.refresh();
    peer.post(8).unwrap();
    let lease = peer
        .client()
        .acquire_initial(peer.epoch.roster_tip(), 0)
        .unwrap();
    ws.rename_space("w".into(), "home".into(), "Local".into())
        .unwrap();
    ws.store.flush().unwrap();
    {
        let mut receive = ws.receive.lock().unwrap();
        let (mut scope, until) = receive.next_limits.unwrap();
        scope.1[0] ^= 1;
        receive.next_limits = Some((scope, until));
    }
    let blocked = cycle(true).unwrap();
    assert!(blocked.capacity.is_some());
    assert_eq!(blocked.storage_full, None);
    assert!(blocked.daily_limit.is_none());
    assert!(blocked.waiting_for_lease && blocked.heads_changed);
    assert!(matches!(blocked.wait, Some(1..=1800)));
    assert_eq!(ws.store.sync_state().unwrap().heads(), peer.state.heads());
    let received = cycle(false).unwrap();
    assert!(!received.heads_changed);
    assert_eq!(received.wait, None);
    let before = mac.log.lock().unwrap().len();
    assert!(cycle(true).unwrap().waiting_for_lease);
    assert_eq!(mac.log.lock().unwrap().len() - before, 4);
    peer.client().release_initial(lease.id, 0).unwrap();
    assert_eq!(cycle(true).unwrap().wait, None);
    cycle(false).unwrap();
    assert_eq!(ws.sync_pending().unwrap().sealed, 0);
    peer.refresh();
    for _ in 0..520 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    assert!(cycle(false).unwrap().heads_changed);
    let lease = peer
        .client()
        .acquire_initial(peer.epoch.roster_tip(), 0)
        .unwrap();
    ws.rename_space("w".into(), "home".into(), "Second".into())
        .unwrap();
    ws.store.flush().unwrap();
    let checkpoint = cycle(true).unwrap();
    assert!(checkpoint.waiting_for_lease);
    assert!(matches!(checkpoint.wait, Some(1..=1800)));
    peer.client().release_initial(lease.id, 0).unwrap();
    assert_eq!(cycle(true).unwrap().wait, None);
    cycle(false).unwrap();
    assert_eq!(ws.sync_pending().unwrap().sealed, 0);
}

#[test]
#[ignore]
fn title_changes_on_every_request_allow_receive() {
    let (ws, mac, group, mut peer, _) = setup(1);
    let cycle = || {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            false,
        )
    };
    advance(61_000);
    cycle().unwrap();
    peer.refresh();
    peer.post(8).unwrap();
    advance(61_000);
    let editor = ws.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, _, _, _| {
        advance(900);
        let mut w = editor.workspace.lock().unwrap();
        let mut item = w
            .items
            .values()
            .find(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
            .unwrap()
            .clone();
        let ararat_core::model::ItemKind::Tab { saved_title, .. } = &mut item.kind else {
            unreachable!()
        };
        *saved_title = Some(NOW.load(SeqCst).to_string());
        let op = Op::Put(Record::Item(item));
        w.apply(&op);
        editor.store.write_confirmed(vec![op]).unwrap();
    }));
    assert!(
        matches!(cycle(), Err(CoreError::Store { message }) if message == "Local edits changed during sync. Try again.")
    );
    advance(1000);
    assert!(cycle().unwrap().heads_changed);
    mac.hook.lock().unwrap().take();
    assert_eq!(ws.store.sync_state().unwrap().heads(), peer.state.heads());
    assert!(ws.sync_pending().unwrap().visits_only);
    let writer = mac.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/blobs") {
            let mut pins =
                ararat_core::sync::pins::Pins::decode(&writer.pin_read().unwrap().unwrap())
                    .unwrap();
            pins.generation += 1;
            *writer.pins.lock().unwrap() = Some(serde_json::to_vec(&pins).unwrap());
        }
    }));
    assert!(
        matches!(cycle(), Err(CoreError::Store { message }) if message == "Independent sync pins fence this incarnation")
    );
    mac.hook.lock().unwrap().take();
}

#[test]
#[ignore]
fn twenty_thousand_unnamed_tabs() {
    MEASURE.store(true, SeqCst);
    let start = std::time::Instant::now();
    let (ws, mac, group, mut peer, _) = setup(20_000);
    eprintln!("recovered {:?}", start.elapsed());
    let state = ws.store.sync_state().unwrap();
    let fields = state.frontiers();
    let titles: Vec<_> = fields
        .iter()
        .filter(|(k, _)| k.kind == "item_title")
        .collect();
    assert_eq!(titles.len(), 20_000);
    let mut title_size = 0;
    for (_, entries) in titles {
        assert_eq!(
            entries[0].operation.body.as_deref(),
            Some(b"null".as_slice())
        );
        title_size += encode(&entries[0].operation.value()).len();
    }
    assert!(peer.state.winners() == state.winners());
    let draft = snapshot::seal(
        &group.epoch,
        &state,
        Purpose::Periodic,
        [73; 16],
        &group.device.keys.signing,
    )
    .unwrap();
    let size = draft.manifest.len() + draft.chunks.iter().map(Vec::len).sum::<usize>();
    let log = mac.log.lock().unwrap();
    let snapshots = log
        .iter()
        .filter(|r| r.2.ends_with("/snapshots") && r.3 == 200)
        .count();
    assert!(snapshots > 0);
    assert!(log.iter().all(|r| r.3 != 429 && r.3 != 507));
    eprintln!(
        "first publication and recovery {:?}, {} fields, null titles {title_size} bytes, {} logs, {snapshots} checkpoints, {} chunks, {size} bytes, {} platform requests",
        start.elapsed(),
        fields.len(),
        state
            .head(&group.device.keys.candidate().unwrap().id)
            .unwrap()
            .dot
            .seq,
        draft.chunks.len(),
        log.len()
    );
    drop(log);
    let cycle = |send| {
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            send,
        )
        .unwrap()
    };
    for n in 1..=3 {
        advance(61_000);
        eprintln!("phase send-{n}");
        ws.rename_space("w".into(), "home".into(), format!("After {n}"))
            .unwrap();
        ws.store.flush().unwrap();
        cycle(true);
        assert_eq!(ws.sync_pending().unwrap().queued, 0);
        eprintln!("phase fresh-peer-{n}");
        peer.refresh();
        eprintln!("phase confirm-{n}");
        cycle(false);
        let current = ws.store.sync_state().unwrap();
        assert_eq!(current.heads(), peer.state.heads());
        assert!(peer.state.winners() == current.winners());
    }
    for n in 1..=3 {
        advance(61_000);
        eprintln!("phase post-{n}");
        peer.post(8).unwrap();
        eprintln!("phase receive-{n}");
        let before = mac.log.lock().unwrap().len();
        cycle(false);
        assert_eq!(ws.store.sync_state().unwrap().heads(), peer.state.heads());
        assert!(
            !mac.log.lock().unwrap()[before..]
                .iter()
                .any(|r| r.2.contains("blobs?names="))
        );
    }
    eprintln!("phase unchanged");
    advance(61_000);
    let previous = mac.log.lock().unwrap().len();
    run_credential_sync(
        ws.clone(),
        group.credential_bytes().unwrap(),
        mac.clone(),
        true,
    )
    .unwrap();
    let log = mac.log.lock().unwrap();
    assert!(log[previous..].iter().all(|r| !r.2.contains("/blobs/")
        && !r.2.contains("blobs?names=")
        && !r.2.contains("blobs?device=")));
    MEASURE.store(false, SeqCst);
}

#[test]
#[ignore]
fn arc_reimport_before_sending_deletions() {
    let (ws, mac, group, mut peer, dir) = setup(1);
    let import = |ws: &WorkspaceStore| {
        ws.import_arc_sidebar(
            "w".into(),
            include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(),
            None,
            None,
            Some(
                include_str!("../../../ararat-core/tests/fixtures/link-routing-synthetic.json")
                    .into(),
            ),
            None,
            None,
        )
        .unwrap();
        ws.store.flush().unwrap();
    };
    let send = |ws: &Arc<WorkspaceStore>| {
        advance(5000);
        run_credential_sync(
            ws.clone(),
            group.credential_bytes().unwrap(),
            mac.clone(),
            true,
        )
        .unwrap();
    };
    let drain = |ws: &Arc<WorkspaceStore>| {
        for _ in 0..30 {
            let pending = ws.sync_pending().unwrap();
            if pending.queued + pending.sealed == 0 {
                return;
            }
            send(ws);
        }
        panic!("did not drain");
    };
    import(&ws);
    drain(&ws);
    peer.refresh();
    ws.delete_rule("w".into(), "meet".into()).unwrap();
    ws.delete_folder("w".into(), "folder-docs".into()).unwrap();
    ws.live_delete_space("w".into(), "space-work".into())
        .unwrap();
    import(&ws);
    ws.rename_space("w".into(), "space-work".into(), "Again".into())
        .unwrap();
    ws.rename_folder("w".into(), "folder-docs".into(), "Restored folder".into())
        .unwrap();
    ws.move_rule("w".into(), "meet".into(), 1).unwrap();
    let order = ws.workspace.lock().unwrap().routing_rules["meet"]
        .order
        .clone();
    for (kind, id, value) in [
        ("space_title", "space-work", "Old space"),
        ("item_title", "folder-docs", "Old folder"),
        ("rule_order", "meet", "K"),
    ] {
        advance(5000);
        let sealed = peer.seal(Operation {
            key: Key::v1(kind, id),
            verb: Verb::Put,
            body: Some(serde_json::to_vec(value).unwrap()),
        });
        peer.client().append(&sealed, 0).unwrap();
        peer.refresh();
    }
    send(&ws);
    drop(ws);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    drain(&ws);
    peer.refresh();
    let rows = peer.state.winners();
    assert!(rows == ws.store.sync_state().unwrap().winners());
    for (kind, id, field, expected) in [
        ("space", "space-work", "title", "Again"),
        ("item", "folder-docs", "title", "Restored folder"),
        ("routing_rule", "meet", "order", order.as_str()),
    ] {
        let raw = rows[&Key::v1(kind, id)].operation.body.as_ref().unwrap();
        let value: serde_json::Value = serde_json::from_slice(raw).unwrap();
        assert_eq!(value[field], expected);
    }
}

#[test]
#[ignore]
fn recovery_resumes_admission_without_adding_a_second_device() {
    let (workspace, mac, group, _, dir) = setup(1);
    let phrase = group.recovery_phrase().unwrap();
    let recover = |phrase: &str, saved: Option<Vec<u8>>| {
        advance(61_000);
        start_sync_recovery(
            saved,
            phrase.into(),
            loopback().into(),
            GENERATION.to_vec(),
            public_key(&OPERATOR).to_vec(),
            mac.clone(),
        )
    };
    let count = || {
        restore_sync_group(group.credential_bytes().unwrap(), mac.clone())
            .unwrap()
            .epoch
            .roster()
            .active_devices()
            .len()
    };
    let fresh = recover(&phrase, None).unwrap();
    let key = fresh.candidate_credential().unwrap();
    assert_eq!(count(), 2);
    *mac.before.lock().unwrap() = Some(Box::new(|_, _| true));
    assert!(recover(&phrase, Some(key.clone())).is_err());
    mac.before.lock().unwrap().take();
    assert!(recover("wrong phrase", Some(key.clone())).is_err());
    let pending = recover(&phrase, Some(key.clone())).unwrap();
    assert_eq!(pending.candidate_credential().unwrap(), key);
    assert!(pending.joined_group().is_none());
    assert_eq!(count(), 2);
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.contains("/bootstrap?")));
    assert!(pending.add(mac.clone()).is_err());
    drop(pending);
    mac.before.lock().unwrap().take();
    assert_eq!(count(), 3);
    let resumed = recover(&phrase, Some(key.clone())).unwrap();
    assert_eq!(resumed.candidate_credential().unwrap(), key);
    mac.prepare_conflict.store(true, SeqCst);
    let conflict = recover(&phrase, Some(key.clone())).unwrap();
    assert!(!mac.prepare_conflict.load(SeqCst));
    assert!(conflict.joined_group().is_some());
    assert_eq!(conflict.candidate_credential().unwrap(), key);
    let joined = resumed.joined_group().unwrap();
    assert_eq!(count(), 3);
    let adapter = Platform(mac.clone());
    let client = joined.client(&adapter).unwrap();
    let replacement = DeviceKeys::generate().unwrap();
    let change = ararat_core::sync::membership::Proposal::replace(
        &joined.epoch,
        &joined.secrets,
        &joined.device.keys,
        &replacement,
        None,
    )
    .unwrap();
    client
        .submit_membership(&change, client.time().unwrap())
        .unwrap();
    let new = recover(&phrase, Some(key.clone())).unwrap();
    let new_key = new.candidate_credential().unwrap();
    assert_ne!(new_key, key);
    assert!(new.joined_group().is_none());
    assert_eq!(count(), 3);
    mac.lose_reply.lock().unwrap().replace("/devices".into());
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.contains("/bootstrap?")));
    assert!(new.add(mac.clone()).is_err());
    mac.before.lock().unwrap().take();
    assert!(mac.lose_reply.lock().unwrap().is_none());
    assert_eq!(count(), 4);
    SECOND_GROUP.store(true, SeqCst);
    let (_, _, other, _, _) = setup(1);
    let b = other.recovery_phrase().unwrap();
    let refused = recover(&b, Some(new_key.clone())).err().unwrap();
    assert!(matches!(refused, CoreError::Store { message } if message ==
        "This Mac is still joining another sync group. Enter that group’s recovery phrase to finish, or reset sync on this Mac to start over."));
    SECOND_GROUP.store(false, SeqCst);
    let again = recover(&phrase, Some(new_key.clone())).unwrap();
    assert_eq!(again.candidate_credential().unwrap(), new_key);
    let orphan = again
        .joined_group()
        .unwrap()
        .device
        .keys
        .candidate()
        .unwrap()
        .id;
    assert_eq!(count(), 4);
    drop(again);
    SECOND_GROUP.store(true, SeqCst);
    let different = recover(&b, None).unwrap();
    assert_ne!(different.candidate_credential().unwrap(), new_key);
    assert_eq!(different.recovery_devices().len(), 2);
    let joined_b = different.add(mac.clone()).unwrap();
    assert_eq!(joined_b.epoch.roster().active_devices().len(), 3);
    SECOND_GROUP.store(false, SeqCst);
    assert_eq!(count(), 4);

    advance(61_000);
    let owner = restore_sync_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    let lost = vec![orphan.to_vec()];
    let keep = owner
        .removal_candidates(lost.clone())
        .unwrap()
        .into_iter()
        .filter(|id| id != &lost[0])
        .collect();
    let directory = dir.join("remove").to_string_lossy().into_owned();
    let mut job = owner
        .begin_rotation_upload(
            workspace.clone(),
            lost,
            keep,
            directory.clone(),
            mac.clone(),
        )
        .unwrap();
    let credentials = loop {
        match advance_sync_rotation(job, directory.clone(), mac.clone()).unwrap() {
            SyncRotationStep::Progress { job: next, .. } => job = next,
            SyncRotationStep::Finished { credentials } => break credentials,
            SyncRotationStep::Expired => panic!("removal expired"),
        }
    };
    advance(61_000);
    let active = restore_sync_group(credentials.clone(), mac.clone()).unwrap();
    assert_eq!(active.epoch.roster().active_devices().len(), 3);
    assert!(
        !active
            .epoch
            .roster()
            .active_devices()
            .iter()
            .any(|(id, _)| *id == orphan)
    );
    let receipt = run_credential_sync(
        workspace.clone(),
        owner.credential_bytes().unwrap(),
        mac.clone(),
        true,
    )
    .unwrap();
    assert_eq!(receipt.group.epoch.roster_tip(), active.epoch.roster_tip());
    assert_eq!(
        workspace.store.independent_pins().unwrap().unwrap().epoch,
        active.epoch.epoch()
    );
    assert!(!workspace.sync_pending().unwrap().paused);
}

#[test]
#[ignore]
fn restored_copy_replacement() {
    let (ws, mac, group, mut peer, dir) = setup(1);
    let credentials = group.credential_bytes().unwrap();
    let path = dir.join("a.sqlite");
    let copy = dir.join("older.sqlite");
    drop(ws);
    std::fs::copy(&path, &copy).unwrap();
    let before = mac.pin_read().unwrap().unwrap();
    let ws = open(&path, mac.clone());
    advance(61_000);
    peer.post(8).unwrap();
    advance(61_000);
    run_credential_sync(ws.clone(), credentials.clone(), mac.clone(), false).unwrap();
    assert_ne!(before, mac.pin_read().unwrap().unwrap());
    assert!(ws.sync_restored_writer().unwrap().is_none());
    drop(ws);
    std::fs::copy(copy, &path).unwrap();
    let ws = open(&path, mac.clone());
    let restored = ws.sync_restored_writer().unwrap().unwrap();
    assert!(restored.pins_survived && !restored.removed);
    let pins = mac.pin_read().unwrap();
    advance(61_000);
    assert!(run_credential_sync(ws.clone(), credentials.clone(), mac.clone(), true).is_err());
    let backup = dir.join("review").to_string_lossy().into_owned();
    ws.initial_sync_backup(backup.clone()).unwrap();
    advance(61_000);
    let saved = prepare_sync_replacement(ws.clone(), credentials.clone(), mac.clone()).unwrap();
    assert_eq!(saved.old_device, restored.device);
    assert_ne!(saved.new_device, saved.old_device);
    let resume = |workspace| {
        advance(61_000);
        replace_sync_writer(
            workspace,
            credentials.clone(),
            SyncReplacementReview {
                old_device: saved.old_device.clone(),
                new_device: saved.new_device.clone(),
                candidate: saved.candidate.clone(),
                predecessor: saved.predecessor.clone(),
            },
            mac.clone(),
        )
    };
    mac.log.lock().unwrap().clear();
    let requests = || {
        mac.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, _, url, _)| url.ends_with("/membership"))
            .count()
    };
    for _ in 0..40 {
        peer.post(8).unwrap();
    }
    mac.range_limit.store(1, SeqCst);
    assert_history_limit(resume(ws.clone()));
    assert_eq!(requests(), 0);
    let mut submitted = false;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        let cut = submitted;
        submitted |= url.ends_with("/membership");
        cut
    }));
    assert!(resume(ws).is_err());
    assert_eq!(requests(), 1);
    *mac.before.lock().unwrap() = None;
    let ws = open(&path, mac.clone());
    let joined = resume(ws.clone()).unwrap();
    assert_eq!(requests(), 1);
    assert_eq!(
        sync_credential_device(joined.credential_bytes().unwrap()).unwrap(),
        saved.new_device
    );
    advance(61_000);
    mac.range_limit.store(1, SeqCst);
    peer.epoch = joined.epoch.clone();
    for _ in 0..40 {
        peer.post(8).unwrap();
    }
    assert_history_limit(ws.sync_reset_proof(
        joined.credential_bytes().unwrap(), Some(credentials.clone()), mac.clone(),
    ));
    drop(ws);
    let ws = open(&path, mac.clone());
    assert_history_limit(joined.reenrollment_preview(
        ws.clone(),
        SyncEnrollmentPreview {
            backup: backup.clone(),
            choices: "{}".into(),
            prior_credentials: Some(credentials.clone()),
        },
        mac.clone(),
    ));
    advance(86_400_000);
    let preview = joined
        .reenrollment_preview(
            ws.clone(),
            SyncEnrollmentPreview {
                backup,
                choices: "{}".into(),
                prior_credentials: Some(credentials),
            },
            mac.clone(),
        )
        .unwrap();
    assert!(!preview.preview_json.is_empty());
    assert_eq!(mac.pin_read().unwrap(), pins);
    assert_eq!(
        ws.sync_restored_writer().unwrap().unwrap().device,
        restored.device
    );
}

#[test]
#[ignore]
fn daily_history_resumes_after_restart() {
    let (ws, mac, group, mut peer, dir) = setup(3);
    let cycle = |ws: &Arc<WorkspaceStore>, send| {
        run_credential_sync(ws.clone(), group.credential_bytes().unwrap(), mac.clone(), send).unwrap()
    };
    advance(61_000);
    cycle(&ws, false);
    for _ in 0..500 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    let reset = (NOW.load(SeqCst) / 86_400_000 + 1) * 86400;
    mac.range_limit.store(2, SeqCst);
    let paused = cycle(&ws, false);
    assert_eq!(paused.history_resume, Some(reset));
    assert_eq!(paused.wait, None);
    let ranges = || mac.log.lock().unwrap().iter().filter(|r| r.2.contains("-range?"))
        .map(|r| r.2.clone()).collect::<Vec<_>>();
    let first = ranges();
    drop(ws);
    let ws = open(&dir.join("a.sqlite"), mac.clone());
    ws.rename_space("w".into(), "home".into(), "Daily".into()).unwrap();
    ws.store.flush().unwrap();
    let sent = cycle(&ws, true);
    assert_eq!(sent.history_resume, Some(reset));
    assert_eq!(sent.storage_full, Some(false));
    assert_eq!(ranges(), first);
    advance(reset * 1000 - NOW.load(SeqCst));
    let done = cycle(&ws, false);
    assert_eq!(done.history_resume, None);
    assert!(done.heads_changed);
    let pages = ranges();
    assert_eq!(pages.len(), first.len() + 1);
    assert_ne!(pages.last(), first.last());
    let pins = ws.store.independent_pins().unwrap().unwrap();
    assert!(peer.state.heads().iter().all(|head| pins.heads.contains(head) || head.dot.device == pins.device));
    assert!(!cycle(&ws, false).heads_changed);
}

#[track_caller]
fn assert_history_limit<T>(result: Result<T, CoreError>) {
    let expected = (NOW.load(SeqCst) / 86_400_000 + 1) * 86400;
    let error = result.err().expect("expected a daily limit");
    assert!(matches!(error, CoreError::Sync {
        kind: crate::SyncFailureKind::HistoryLimit { reset }, ..
    } if reset == expected), "{error:?}");
}

#[test]
#[ignore]
fn daily_history_during_join_and_recovery() {
    let (_, mac, group, mut peer, dir) = setup(1);
    for _ in 0..40 {
        peer.post(8).unwrap();
    }
    advance(61_000);
    let owner = restore_sync_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    let fresh = Arc::new(Mac::default());
    let ws = open(&dir.join("join.sqlite"), fresh.clone());
    let backup = dir.join("backup").to_string_lossy().into_owned();
    fresh.range_limit.store(1, SeqCst);
    assert_history_limit(owner.initial_preview(ws, backup.clone(), "{}".into(), fresh.clone()));

    advance(61_000);
    let ws = open(&dir.join("recover.sqlite"), fresh.clone());
    let recovery = start_sync_recovery(
        None, group.recovery_phrase().unwrap(), loopback().into(), GENERATION.to_vec(),
        public_key(&OPERATOR).to_vec(), fresh.clone(),
    ).unwrap();
    let streams = recovery.recovery_streams(fresh.clone()).unwrap();
    fresh.range_limit.store(1, SeqCst);
    assert_history_limit(recovery.verify_recovery_cut(ws.clone(), streams, false, fresh.clone()));
    assert_history_limit(recovery.begin_recovery_upload(
        ws,
        SyncRecoverySelection {
            lost: vec![], keep: vec![], cutoff_cbor: None, reset_millis: None, frozen_cbor: None,
        },
        backup,
        fresh,
    ));
}
