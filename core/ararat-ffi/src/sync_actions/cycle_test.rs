use ararat_core::sync;
#[path = "../../../ararat-core/tests/fixtures/rotation.rs"]
mod rotation_fixture;
#[path = "../../../ararat-core/tests/fixtures/test_folder.rs"]
mod test_folder;
#[path = "../../../ararat-core/tests/sync_support/http_origin.rs"]
mod http_origin;
use http_origin::loopback;
use super::*;
use crate::{SyncClockReading, SyncHttpRequest, SyncHttpResponse};
use ararat_core::model::{Op, ProfileId, ProfileName, Record};
use ararat_core::sync::{
    crypto::public_key,
    membership::DeviceKeys,

    wire::*,
};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
pub static NOW: std::sync::LazyLock<AtomicU64> = std::sync::LazyLock::new(|| {
    const START: u64 = 1_796_000_000_000;
    const DAY: u64 = 86_400_000;
    let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    AtomicU64::new(START + (real.saturating_sub(START) / DAY).saturating_sub(1) * DAY)
});
pub static REQS: AtomicUsize = AtomicUsize::new(0);
pub fn advance(ms: u64) {
    NOW.fetch_add(ms, SeqCst);
}

const GENERATION: [u8; 16] = [43; 16];
const OPERATOR: [u8; 32] = [66; 32];
static NEW_GENERATION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SECOND_GROUP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn send(
    method: &str,
    url: &str,
    headers: Vec<(String, String)>,
    body: &[u8],
) -> (u16, Vec<u8>, Option<u64>) {
    use std::io::{Read, Write};
    REQS.fetch_add(1, SeqCst);
    if !FIXED_TIME.load(SeqCst) { advance(100); }
    let host = loopback().strip_prefix("http://").unwrap();
    let mut s = std::net::TcpStream::connect(host).unwrap();
    let path = url.strip_prefix(loopback()).unwrap();
    let mut m = format!(
        "{method} {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\nX-Test-Clock: {}\r\n",
        NOW.load(SeqCst)
    );
    if NEW_GENERATION.load(SeqCst) {
        m.push_str("X-Test-New-Generation: 1\r\n");
    }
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
    recovery: Mutex<Option<Vec<u8>>>,
    installed: Mutex<Option<Vec<u8>>>,
    refuse_credentials: std::sync::atomic::AtomicBool,
    refuse_clear: std::sync::atomic::AtomicBool,
    delay_membership: std::sync::atomic::AtomicBool,
    delayed: Mutex<Option<SyncHttpRequest>>,
    head_revision: Mutex<Option<u64>>,
    future_admission: std::sync::atomic::AtomicBool,
    lag: AtomicU64,
    ahead: AtomicU64,
    time_delay: AtomicU64,
    relay: Mutex<Arc<crate::SyncRelayClock>>,
    page_limit: Mutex<Option<u64>>,
    on_read: Mutex<Option<Box<dyn Fn() + Send>>>,
    pins: Mutex<Option<Vec<u8>>>,
    lock_pin: std::sync::atomic::AtomicBool,
    fail_pin_read: AtomicUsize,
    forge: Mutex<Option<&'static str>>,
    lose_reply: Mutex<Option<String>>,
    commit_bodies: Mutex<Option<Vec<Vec<u8>>>>,
    admission_timeout: std::sync::atomic::AtomicBool,
    interrupt_pin: std::sync::atomic::AtomicBool,
    refusal: Mutex<Option<Value>>,
    quota: std::sync::atomic::AtomicBool,
    roster: Mutex<Option<Vec<u8>>>,
    mask_commit: std::sync::atomic::AtomicBool,
    deny_bootstrap: AtomicUsize,
    held_status: std::sync::atomic::AtomicUsize,
    stop_after_plan: std::sync::atomic::AtomicBool,
    deny_abort: std::sync::atomic::AtomicBool,
    hold_switch: std::sync::atomic::AtomicBool,
    held_switch: Mutex<Option<SyncHttpRequest>>,
    limit_receipt: AtomicUsize,
    refuse_install: std::sync::atomic::AtomicBool,
    refuse_pin: std::sync::atomic::AtomicBool,
    hide_deletions: AtomicU64,
    hide_deletions_persistent: AtomicU64,
    hidden_deletions: AtomicUsize,
    boundary: Mutex<Option<Value>>,
    stale_boundary: Mutex<Option<Value>>,
    reported_floor: Mutex<Option<(u64, Value)>>,
    ack_posts: AtomicUsize,
    lose_ack: std::sync::atomic::AtomicBool,
    backup_before_write: Mutex<Option<Box<dyn FnMut(&Mac, &str) + Send>>>,
    bad_slot: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    omit_rotation: std::sync::atomic::AtomicBool,
    omit_item: Mutex<Option<[u8; 32]>>,
    bad_page_head: std::sync::atomic::AtomicBool,
    old_page: Mutex<Option<Vec<u8>>>,
    reject_ack: Mutex<Option<u16>>,
    replay: std::sync::atomic::AtomicBool,
    range_limit: AtomicUsize,
    slot_limit: AtomicUsize,
    old_relay: Mutex<Option<(&'static str, u16)>>,
    throttle: Mutex<Option<(&'static str, SyncHttpResponse)>>,
    busy: std::sync::atomic::AtomicBool,
    prepare_conflict: std::sync::atomic::AtomicBool,
    hook: Mutex<Option<Hook>>,
    reply: Mutex<Option<RosterReply>>,
    before: Mutex<Option<Box<dyn FnMut(&str, &str) -> bool + Send>>>,
    log: Mutex<Vec<(u64, String, String, u16)>>,
}
impl SyncPlatform for Mac {
    fn recovery_read(&self) -> Result<Option<Vec<u8>>, CoreError> { Ok(self.recovery.lock().unwrap().clone()) }
    fn recovery_save(&self, expected: Option<Vec<u8>>, next: Vec<u8>) -> Result<(), CoreError> {
        let mut slot = self.recovery.lock().unwrap();
        if *slot != expected || self.refuse_credentials.swap(false, SeqCst) { return Err(invalid("Save refused")); }
        *slot = Some(next);
        if self.stop_after_plan.swap(false, SeqCst) { return Err(invalid("Interrupted after plan save")); }
        Ok(())
    }
    fn recovery_install(&self, expected: Vec<u8>, credentials: Vec<u8>, _: String) -> Result<(), CoreError> {
        assert!(self.pins.lock().unwrap().is_some());
        assert!(self.recovery.lock().unwrap().as_ref() == Some(&expected));
        if self.refuse_install.swap(false, SeqCst) { return Err(invalid("Install refused")); }
        *self.installed.lock().unwrap() = Some(credentials);
        Ok(())
    }
    fn recovery_clear(&self, expected: Vec<u8>) -> Result<(), CoreError> {
        if self.refuse_clear.swap(false, SeqCst) { return Err(invalid("Clear interrupted")); }
        assert!(self.recovery.lock().unwrap().take() == Some(expected));
        Ok(())
    }
    fn relay_clock(&self) -> Arc<crate::SyncRelayClock> { self.relay.lock().unwrap().clone() }
    fn allocate_profiles(
        &self,
        n: u64,
        registered: Vec<String>,
        existing: Vec<String>,
    ) -> Result<Vec<String>, CoreError> {
        Ok((1..).map(|i| format!("Sync-{i}"))
            .filter(|name| !registered.contains(name) && !existing.contains(name))
            .take(n as usize).collect())
    }
    fn remove_legacy_sync(&self, _: Option<String>) -> bool {
        true
    }
    fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> {
        if self.lock_pin.load(SeqCst) || self.fail_pin_read.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)) == Ok(1) {
            return Err(invalid("Keychain is locked"));
        }
        if let Some(check) = self.on_read.lock().unwrap().as_ref() {
            check();
        }
        Ok(self.pins.lock().unwrap().clone())
    }
    fn pin_advance(&self, e: Option<Vec<u8>>, n: Vec<u8>) -> Result<(), CoreError> {
        if self.refuse_pin.load(SeqCst) { return Err(invalid("Interrupted before Keychain write")); }
        let mut p = self.pins.lock().unwrap();
        assert_eq!(*p, e);
        *p = Some(n);
        if self.interrupt_pin.swap(false, SeqCst) {
            return Err(invalid("Interrupted after Keychain write"));
        }
        Ok(())
    }
    fn clock(&self) -> Option<SyncClockReading> {
        Some(SyncClockReading {
            boot: "b".into(),
            monotonic_millis: NOW.load(SeqCst) - self.lag.load(SeqCst) + self.ahead.load(SeqCst),
        })
    }
    fn request(&self, mut q: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> {
        if q.url.ends_with("/commit") && let Some(bodies) = self.commit_bodies.lock().unwrap().as_mut() {
            bodies.push(q.body.clone());
        }
        if let Some((route, status)) = *self.old_relay.lock().unwrap()
            && q.url.contains("/v2/") && q.url.ends_with(&format!("/{route}"))
        {
            self.log.lock().unwrap().push((NOW.load(SeqCst), q.method, q.url, status));
            return Ok(SyncHttpResponse { status, retry_after: None, body: encode(&array([uint(status.into()), Value::Null])) });
        }
        if q.url.ends_with("/abort") && self.deny_abort.load(SeqCst) {
            return Ok(SyncHttpResponse { status: 401, retry_after: None, body: encode(&array([uint(401), Value::Null])) });
        }
        if q.url.ends_with("/membership") && self.delay_membership.swap(false, SeqCst) {
            self.delayed.lock().unwrap().replace(q);
            return Err(invalid("Delayed membership"));
        }
        if (q.url.ends_with("/switch") || q.url.ends_with("/devices")) && self.hold_switch.swap(false, SeqCst) {
            self.held_switch.lock().unwrap().replace(q);
            let status = self.held_status.load(SeqCst) as u16;
            if status != 0 {
                return Ok(SyncHttpResponse { status, retry_after: None, body: encode(&array([uint(status as u64), Value::Null])) });
            }
            return Ok(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
        }
        let denied = self.deny_bootstrap.load(SeqCst);
        if denied != 0 && q.url.contains("/bootstrap?") {
            return Ok(SyncHttpResponse { status: denied as u16, retry_after: None, body: encode(&array([uint(denied as u64), Value::Null])) });
        }
        {
            let mut throttle = self.throttle.lock().unwrap();
            if let Some((route, _)) = throttle.as_ref() {
                if matches!(*route, "bootstrap" | "deny-page") && q.url.ends_with("/page")
                    || *route == "bootstrap" && (q.url.ends_with("/devices") || q.url.ends_with("/switch")) {
                    return Ok(SyncHttpResponse { status: 401, retry_after: None, body: encode(&array([uint(401), Value::Null])) });
                }
                let hit = match *route {
                    "bootstrap" => q.url.contains("/bootstrap?"),
                    "inspect" => q.url.ends_with("/ack") && q.body == encode(&Value::Null),
                    "ack" => q.url.ends_with("/ack") && q.body != encode(&Value::Null),
                    name => q.url.ends_with(&format!("/{name}")),
                };
                if hit {
                    let reply = throttle.take().unwrap().1;
                    if q.url.ends_with("/page") { advance(self.page_limit.lock().unwrap().take().unwrap_or(0)); }
                    self.log.lock().unwrap().push((NOW.load(SeqCst), q.method, q.url, reply.status));
                    return Ok(reply);
                }
            }
        }
        if let Some(reply) = self.reply.lock().unwrap().as_ref() {
            let (status, body) = reply(&q);
            let body = if status == 200 { body } else { array([uint(status.into()), Value::Null]) };
            return Ok(SyncHttpResponse { status, retry_after: None, body: encode(&body) });
        }
        if let Some(f) = self.before.lock().unwrap().as_mut()
            && f(&q.method, &q.url)
        {
            return Err(invalid("cut"));
        }
        if (q.url.ends_with("/commit") || q.url.ends_with("/ack") && q.body != encode(&Value::Null))
            && let Some(save) = self.backup_before_write.lock().unwrap().as_mut()
        {
            save(self, &q.url);
        }
        if q.url.ends_with("/ack") && q.body != encode(&Value::Null) { self.ack_posts.fetch_add(1, SeqCst); }
        if q.url.ends_with("/ack") && q.body != encode(&Value::Null)
            && let Some(status) = self.reject_ack.lock().unwrap().take()
        {
            return Ok(SyncHttpResponse {
                status,
                retry_after: Some(60),
                body: encode(&array([uint(status.into()), uint(60)])),
            });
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
        if q.url.ends_with("/slot") && self.slot_limit.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)) == Ok(1) {
            return Ok(SyncHttpResponse { status: 429, retry_after: None, body: encode(&array([uint(429), uint(60)])) });
        }
        if q.url.ends_with("/slot") && let Some(run) = self.bad_slot.lock().unwrap().take() {
            run();
            return Ok(SyncHttpResponse { status: 400, retry_after: None, body: encode(&array([uint(400), Value::Null])) });
        }
        if self.busy.swap(false, SeqCst) {
            return Ok(SyncHttpResponse {
                status: 429,
                retry_after: Some(137),
                body: vec![],
            });
        }
        if (q.method == "PUT" && q.url.contains("/blobs/") || q.url.ends_with("/commit"))
            && let Some(delay) = self.refusal.lock().unwrap().take()
        {
            return Ok(SyncHttpResponse {
                status: 507,
                retry_after: None,
                body: encode(&array([uint(507), delay])),
            });
        }
        if q.url.ends_with("/page") && let Some(lag) = self.page_limit.lock().unwrap().take() {
            advance(lag);
            q.headers.insert("X-Test-Pages".into(), "1".into());
        }
        if q.method == "PUT" && self.quota.swap(false, SeqCst) {
            q.headers.insert("X-Test-Quota".into(), "1".into());
        }
        let (status, body, retry_after) =
            send(&q.method, &q.url, q.headers.into_iter().collect(), &q.body);
        let forge = self.forge.lock().unwrap().take();
        if status == 200 && let Some(kind) = forge {
            let tampered = match kind {
                "roster" if q.url.contains("/bootstrap?") => {
                    let mut reply = decode(&body, 2 * LOG_LIMIT).unwrap();
                    let Value::Bytes(raw) = &mut reply.as_array_mut().unwrap()[2].as_array_mut().unwrap()[0] else { panic!() };
                    *raw.last_mut().unwrap() ^= 1;
                    Some(encode(&reply))
                }
                "batch" if q.url.ends_with("/page") => {
                    let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
                    let proofs = page.as_array_mut().unwrap()[1].as_array_mut().unwrap();
                    let Value::Bytes(raw) = &mut proofs[0].as_array_mut().unwrap()[1] else { panic!() };
                    let mut proof = decode(raw, LOG_LIMIT).unwrap();
                    let Value::Bytes(signature) = &mut proof.as_array_mut().unwrap()[0].as_array_mut().unwrap()[1] else { panic!() };
                    signature[0] ^= 1;
                    *raw = encode(&proof);
                    Some(encode(&page))
                }
                "ack" if q.url.ends_with("/ack") => {
                    let mut reply = decode(&body, 2 * LOG_LIMIT).unwrap();
                    let row = &mut reply.as_array_mut().unwrap()[0];
                    if row.is_null() {
                        None
                    } else {
                        let Value::Bytes(signature) = &mut row.as_array_mut().unwrap()[0].as_array_mut().unwrap()[1] else { panic!() };
                        signature[0] ^= 1;
                        Some(encode(&reply))
                    }
                }
                _ => None,
            };
            if let Some(tampered) = tampered {
                return Ok(SyncHttpResponse { status, retry_after, body: tampered });
            }
            *self.forge.lock().unwrap() = Some(kind);
        }
        if q.url.ends_with("/time") { advance(self.time_delay.load(SeqCst)); }
        if q.url.ends_with("/page") && status == 429 {
            eprintln!("page HTTP 429 Retry-After={retry_after:?}");
            assert_eq!(body, encode(&array([uint(429), uint(retry_after.unwrap())])));
        }
        if status == 200 && q.url.ends_with("/page")
            && let Some((floor, signed)) = self.reported_floor.lock().unwrap().as_ref()
            && let Ok(mut reply) = decode(&body, 2 * LOG_LIMIT)
            && let Some(fields) = reply.as_array_mut() && fields.len() == 4 {
            fields[1] = array([uint(*floor), signed.clone()]);
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&reply) });
        }
        if status == 200 && (q.url.ends_with("/ack") || q.url.ends_with("/slot"))
            && let Some((floor, signed)) = self.reported_floor.lock().unwrap().as_ref() {
            let mut reply = decode(&body, 2 * LOG_LIMIT).unwrap();
            let fields = reply.as_array_mut().unwrap();
            let ack = q.url.ends_with("/ack");
            let actual = if ack { &fields[1].as_array().unwrap()[0] } else { &fields[2] };
            if u64::try_from(actual.as_integer().unwrap()).unwrap() < *floor {
                if ack { fields[1] = array([uint(*floor), signed.clone()]); } else { fields[2] = uint(*floor); }
            }
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&reply) });
        }
        if q.url.ends_with("/ack") && let Some(boundary) = self.boundary.lock().unwrap().take().or_else(|| self.stale_boundary.lock().unwrap().clone()) {
            assert_eq!(status, 200);
            let mut ack = decode(&body, LOG_LIMIT).unwrap();
            ack.as_array_mut().unwrap()[1] = boundary;
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&ack) });
        }
        if q.url.ends_with("/page") && status == 200 && self.omit_rotation.load(SeqCst) {
            let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
            if let Some(fields) = page.as_array_mut() && fields.len() == 6
                && let Some(proofs) = fields[1].as_array_mut() && !proofs.is_empty() {
                self.omit_rotation.store(false, SeqCst);
                proofs.clear();
                return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
            }
        }
        if q.url.ends_with("/page") && status == 200
            && self.omit_item.lock().unwrap().is_some()
            && let Ok(mut page) = decode(&body, 2 * LOG_LIMIT)
            && let Some(fields) = page.as_array_mut() && fields.len() == 6
            && let Some(name) = self.omit_item.lock().unwrap().take()
        {
            let rows = fields[2].as_array_mut().unwrap();
            let n = rows.len();
            rows.retain(|row| row.as_array().unwrap()[1] != bytes(name));
            assert_eq!(rows.len()+1, n);
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
        }
        if q.url.ends_with("/page") && status == 200 && self.bad_page_head.swap(false, SeqCst) {
            let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
            let fields = page.as_array_mut().unwrap();
            assert_eq!(fields.len(), 6);
            assert!(!fields[1].as_array().unwrap().is_empty());
            let Value::Bytes(signature) = &mut fields[0].as_array_mut().unwrap()[1] else { panic!() };
            signature[0] ^= 1;
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
        }
        if q.url.ends_with("/page") && let Some(body) = self.old_page.lock().unwrap().take() {
            return Ok(SyncHttpResponse { status, retry_after, body });
        }
        if q.url.ends_with("/page") && status == 200 && self.future_admission.swap(false, SeqCst) {
            let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
            let fields = page.as_array_mut().unwrap();
            let raise = |signed: &mut Value| {
                signed.as_array_mut().unwrap()[0].as_array_mut().unwrap()[0].as_array_mut().unwrap()[4] = uint(99);
            };
            raise(&mut fields[0]);
            let last = fields[1].as_array_mut().unwrap().last_mut().unwrap();
            let raw = &mut last.as_array_mut().unwrap()[1];
            let mut proof = decode(raw.as_bytes().unwrap(), LOG_LIMIT).unwrap();
            raise(&mut proof.as_array_mut().unwrap()[1]);
            *raw = bytes(encode(&proof));
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
        }
        if q.url.ends_with("/page") && status == 200 && let Some(revision) = self.head_revision.lock().unwrap().take() {
            let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
            page.as_array_mut().unwrap()[0].as_array_mut().unwrap()[0].as_array_mut().unwrap()[0].as_array_mut().unwrap()[4] = uint(revision);
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
        }
        let hidden_once = self.hide_deletions.load(SeqCst);
        let hidden = hidden_once.max(self.hide_deletions_persistent.load(SeqCst));
        if hidden > 0 && status == 200 && q.url.ends_with("/page") {
            let mut page = decode(&body, 2 * LOG_LIMIT).unwrap();
            if let Some(fields) = page.as_array_mut() && fields.len() == 6 {
                let rows = fields[2].as_array_mut().unwrap();
                let count = rows.len();
                rows.retain(|row| {
                    let row = row.as_array().unwrap();
                    let value = decode(row[2].as_bytes().unwrap(), LOG_LIMIT).unwrap();
                    let deleted = value.as_array().unwrap()[0].as_array().unwrap()[3].as_bool().unwrap();
                    !deleted || u64::try_from(row[0].as_integer().unwrap()).unwrap() > hidden
                });
                let removed = count - rows.len();
                if removed > 0 {
                    self.hidden_deletions.fetch_add(removed, SeqCst);
                    if hidden_once > 0 { self.hide_deletions.store(0, SeqCst); }
                }
            }
            return Ok(SyncHttpResponse { status, retry_after, body: encode(&page) });
        }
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
        if status == 200 && (q.url.ends_with("/switch") || q.url.ends_with("/devices")) {
            let limit = self.limit_receipt.swap(0, SeqCst);
            if limit != 0 {
                return Ok(SyncHttpResponse { status: limit as u16, retry_after: Some(300), body: encode(&array([uint(limit as u64), uint(300)])) });
            }
        }
        if q.url.ends_with("/membership") && self.admission_timeout.swap(false, SeqCst) {
            assert_eq!(status, 200);
            self.throttle.lock().unwrap().replace(("bootstrap", SyncHttpResponse {
                status: 403, retry_after: None, body: encode(&array([uint(403), Value::Null])),
            }));
            return Ok(SyncHttpResponse { status: 524, retry_after: None, body: vec![] });
        }
        if status == 200 && (q.url.ends_with("/devices") || q.url.ends_with("/switch")) && self.mask_commit.swap(false, SeqCst) {
            let denied = || SyncHttpResponse { status: 401, retry_after: None, body: encode(&array([uint(401), Value::Null])) };
            self.throttle.lock().unwrap().replace(("bootstrap", denied()));
            return Ok(denied());
        }
        if status == 200 && q.url.ends_with("/ack") && q.body != encode(&Value::Null) && self.lose_ack.swap(false, SeqCst) {
            return Err(invalid("lost ACK reply"));
        }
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
#[test]
fn workspace_folders_follow_the_test_thread() {
    for fail in [false, true] {
        let (send, receive) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let first = test_folder::create();
            let second = test_folder::create();
            let path = first.join("a.sqlite");
            let db = rusqlite::Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE sample(value)").unwrap();
            drop(db);
            send.send([first, second]).unwrap();
            let reopened = rusqlite::Connection::open(path).unwrap();
            reopened.execute_batch("INSERT INTO sample VALUES (1)").unwrap();
            assert!(!fail, "intentional failure");
        });
        let dirs = receive.recv().unwrap();
        assert_eq!(worker.join().is_err(), fail);
        for dir in dirs {
            assert_eq!(dir.exists(), fail, "{}", dir.display());
            if fail { std::fs::remove_dir_all(dir).unwrap(); }
        }
    }
}

fn populated_workspace(tabs: usize) -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf) {
    advance(61_000);
    let dir = test_folder::create();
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
                profile_id: DEFAULT_PROFILE,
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
    (ws, mac, dir)
}

#[test]
#[ignore]
fn replica_creator_resumes_initial_publication() {
    let (ws, mac, dir) = populated_workspace(400);
    let backup = dir.join("backup").display().to_string();
    let genesis = ws
        .prepare_replica_genesis(
            loopback().into(),
            GENERATION.to_vec(),
            backup.clone(),
            "{}".into(),
        )
        .unwrap();
    let request = &genesis.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let operator = public_key(&OPERATOR).to_vec();
    assert!(genesis
        .confirm_replica_provision(operator.clone(), vec![], mac.clone())
        .is_err());
    assert!(mac.log.lock().unwrap().is_empty());
    mac.lose_reply.lock().unwrap().replace("/v2/groups".into());
    let group = genesis
        .confirm_replica_provision(operator, proof, mac.clone())
        .unwrap();
    assert!(mac.lose_reply.lock().unwrap().is_none());
    let credentials = group.credential_bytes().unwrap();
    let restored = restore_replica_group(credentials.clone(), mac.clone()).unwrap();
    assert_eq!(
        group.recovery_phrase().unwrap(),
        restored.recovery_phrase().unwrap()
    );
    let preview = restored
        .replica_preview(backup.clone(), "{}".into(), mac.clone())
        .unwrap();
    assert!(preview.readiness);
    assert!(!ws.replica_active());
    assert!(mac.pins.lock().unwrap().is_none());
    assert!(!mac
        .log
        .lock()
        .unwrap()
        .iter()
        .any(|(_, _, url, _)| url.ends_with("/slot")));
    let approve = |path: String, approval: Vec<u8>| {
        restored.install_replica(ws.clone(), path, approval, "{}".into(), mac.clone())
    };
    ws.rename_profile("w".into(), "Default".into(), "Edited".into())
        .unwrap();
    assert!(approve(backup, preview.approval).is_err());
    assert!(!ws.replica_active());
    let fresh = dir.join("fresh").display().to_string();
    ws.initial_sync_backup(fresh.clone()).unwrap();
    let approved = restored
        .replica_preview(fresh.clone(), "{}".into(), mac.clone())
        .unwrap();
    assert!(approve(fresh.clone(), vec![0; 32]).is_err());
    mac.interrupt_pin.store(true, SeqCst);
    assert!(approve(fresh, approved.approval).is_err());
    assert!(ws.replica_active());
    drop(ws);
    let restart = || open(&dir.join("a.sqlite"), mac.clone());
    let ws = restart();
    assert!(ws.replica_active());
    ws.rename_profile("w".into(), "Default".into(), "After restart".into())
        .unwrap();
    let run = |ws: &WorkspaceStore| ws.run_replica_sync(credentials.clone(), mac.clone(), false, false);
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| {
        if url.ends_with("/slot") { advance(1000); }
        false
    }));
    mac.lose_reply.lock().unwrap().replace("/commit".into());
    assert!(run(&ws).is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    *mac.before.lock().unwrap() = None;
    drop(ws);
    let ws = restart();
    let mut attempts = 0;
    loop {
        attempts += 1;
        assert!(attempts <= 30, "initial publication did not finish");
        let cycle = run(&ws).unwrap();
        match cycle.progress {
            SyncReplicaProgress::Wait {
                retry_at_seconds, ..
            } => NOW.store((retry_at_seconds + 1) * 1000, SeqCst),
            SyncReplicaProgress::Current => {
                assert_eq!(cycle.pending, 0);
                break;
            }
            _ => panic!("unexpected base change"),
        }
    }
    ws.store
        .with_replica(|replica| {
            let projected = replica.workspace(&replica.local_workspace()?)?;
            assert_eq!(
                projected
                    .items
                    .values()
                    .filter(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. }))
                    .count(),
                400
            );
            assert_eq!(projected.profile_names["Default"].name, "After restart");
            assert_eq!(
                replica
                    .state()
                    .winners()
                    .keys()
                    .filter(|k| k.kind == "item")
                    .count(),
                400
            );
            Ok(())
        })
        .unwrap();
    let log = mac.log.lock().unwrap();
    assert!(log
        .iter()
        .all(|(_, _, url, _)| url.ends_with("/v1/time") || url.contains("/v2/")));
    assert!(
        log.iter()
            .filter(|(_, _, url, _)| url.ends_with("/commit"))
            .count()
            >= 4
    );
}

pub fn open(path: &std::path::Path, mac: Arc<Mac>) -> Arc<WorkspaceStore> {
    let (store, workspace) =
        ararat_core::storage::Store::open_pinned(path, None, Arc::new(Platform(mac))).unwrap();
    WorkspaceStore::pinned(store, workspace)
}

#[test]
#[ignore]
fn replica_pairing_after_collection() {
    pair_replicas(Collection::BeforeOffer);
}

#[test]
#[ignore]
fn sponsor_recovers_after_membership_lock() {
    pair_replicas(Collection::Lock);
}

#[test]
#[ignore]
fn sponsor_recovers_after_membership_timeout() {
    pair_replicas(Collection::Timeout);
}

#[test]
#[ignore]
fn sponsor_recovers_after_membership_wait() {
    pair_replicas(Collection::Pace);
}

#[test]
#[ignore]
fn sponsor_recovers_after_membership_disconnect() {
    pair_replicas(Collection::Disconnect);
}

#[test]
#[ignore]
fn replica_pairing_from_recent_proof() {
    pair_replicas(Collection::None);
}

static FIXED_TIME: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[test]
#[ignore]
fn replica_pairing_below_collection_floor() {
    pair_replicas(Collection::AfterOffer);
}

#[test]
#[ignore]
fn replica_pairing_collects_deletion_during_offer() {
    pair_replicas(Collection::Deleted);
}

#[test]
#[ignore]
fn replica_pairing_collects_without_deletion_during_offer() {
    pair_replicas(Collection::Unchanged);
}

#[test]
#[ignore]
fn periodic_replica_ack_advances_collection() {
    pair_replicas(Collection::Periodic);
}

#[derive(Clone, Copy)]
enum Collection { Lock, Pace, Timeout, Disconnect, Periodic, None, BeforeOffer, AfterOffer, Deleted, Unchanged }

fn pair_replicas(collection: Collection) {
    FIXED_TIME.store(true, SeqCst);
    use ararat_core::sync::crypto::{item::hash_value, sign};
    fn tuple<const N: usize>(v: &Value) -> Result<&[Value; N], ()> {
        v.as_array().unwrap().as_slice().try_into().map_err(|_| ())
    }
    let (a, mac, dir) = populated_workspace(3);
    let backup = dir.join("before").display().to_string();
    let g = a
        .prepare_replica_genesis(
            loopback().into(),
            GENERATION.to_vec(),
            backup.clone(),
            "{}".into(),
        )
        .unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g
        .confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone())
        .unwrap();
    let preview = group
        .replica_preview(backup.clone(), "{}".into(), mac.clone())
        .unwrap();
    group
        .install_replica(
            a.clone(),
            backup,
            preview.approval,
            "{}".into(),
            mac.clone(),
        )
        .unwrap();
    let sync = || {
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false)
            .unwrap()
    };
    assert_eq!(sync().pending, 0);
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let post = |route, payload| {
        let response = client
            .state_request(1, &read, client.time().unwrap(), route, encode(&payload))
            .unwrap();
        assert_eq!(response.status, 200);
        decode(&response.body, 2 * LOG_LIMIT).unwrap()
    };
    let collect = || {
        let page = post("page", array([uint(1), uint(1), Value::Bool(false)]));
        let head = &tuple::<6>(&page).unwrap()[0];
        let [scope, rev, ..] = tuple::<7>(&tuple::<2>(head).unwrap()[0]).unwrap();
        let ack = array([
            scope.clone(),
            bytes(&group.epoch.roster_tip()[..16]),
            rev.clone(),
            bytes(hash_value("manifest", head)),
            uint(client.time().unwrap()),
        ]);
        let sig = sign(
            &group.device.keys.signing,
            &array([text("ararat-sync/v2/ack"), ack.clone()]),
        );
        post("ack", array([ack, bytes(sig)]));
        let target = rev.as_integer().unwrap().try_into().unwrap();
        wait_for_floor(target, || collection_floor(&mac, &group));
        let info = post("ack", Value::Null);
        let floor = u64::try_from(
            tuple::<2>(&tuple::<2>(&info).unwrap()[1]).unwrap()[0]
                .as_integer()
                .unwrap(),
        )
        .unwrap();
        assert!(floor > 1);
        assert_eq!(uint(floor), *rev);
    };
    if matches!(collection, Collection::BeforeOffer | Collection::Deleted) {
        let tabs = |w: &WorkspaceStore| -> Vec<String> { w.store.replica_local().unwrap().items.values()
            .filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab{..})).map(|i| i.id.clone()).collect() };
        let before = tabs(&a);
        a.create_tab("w".into(), "https://review.test/collected".into()).unwrap();
        let made = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
        a.archive_item("w".into(), made.clone()).unwrap();
        assert_eq!(sync().pending, 0);
        let listed = a.replica_clear_archive_preview("w".into()).unwrap();
        let confirmed: Vec<_> = listed.into_iter().filter(|i| i.id == made).collect();
        assert_eq!(confirmed.len(), 1);
        a.confirm_replica_clear_archive("w".into(), confirmed).unwrap();
        assert_eq!(a.replica_pending().unwrap().edits, 1);
        let reopened = open(&dir.join("a.sqlite"), mac.clone());
        assert_eq!(reopened.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap().pending, 0);
        assert!(!reopened.store.replica_local().unwrap().items.contains_key(&made));
        drop(reopened);
    }
    if matches!(collection, Collection::BeforeOffer) {
        collect();
        advance(31 * 86400 * 1000);
    }
    let other = Arc::new(Mac::default());
    let path = dir.join("b.sqlite");
    let b = open(&path, other.clone());
    b.register_regular_profiles(vec!["Default".into()]).unwrap();
    b.create_space("w".into(), "Local on second".into(), "second".into())
        .unwrap();
    let backup = dir.join("before-b").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let (channel, proof, device, link) = pair_offer(&a, &mac, &group, &b, &other);
    drop(b);
    if matches!(collection, Collection::Deleted | Collection::Unchanged) {
        collect();
    }
    let deleted = a
        .store
        .replica_local()
        .unwrap()
        .items
        .values()
        .find(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
        .unwrap()
        .id
        .clone();
    a.archive_item("w".into(), deleted.clone()).unwrap();
    a.delete_archive_item("w".into(), deleted.clone()).unwrap();
    a.rename_profile("w".into(), "Default".into(), "While pairing".into())
        .unwrap();
    assert_eq!(sync().pending, 0);
    if matches!(collection, Collection::AfterOffer) {
        collect();
    }
    if matches!(collection, Collection::Deleted | Collection::AfterOffer) {
        let error = channel.admit_replica(a.clone(), proof, group.clone(), mac.clone()).unwrap_err();
        assert!(matches!(&error, CoreError::Store { message } if message == "Sync changed while pairing. Create a new invitation and try again."), "{error:?}");
        assert_eq!(sync().devices.len(), 1);
        let b = open(&path, other.clone());
        let joined = admit(&a, &mac, &group, &b, &other, backup);
        install(&joined, &other).unwrap();
        assert!(b.store.replica_active());
        assert!(!b.store.replica_local().unwrap().items.contains_key(&deleted));
        return;
    }
    if matches!(collection, Collection::Disconnect | Collection::Lock | Collection::Pace | Collection::Timeout) {
        if matches!(collection, Collection::Timeout) {
            mac.admission_timeout.store(true, SeqCst);
        } else if matches!(collection, Collection::Disconnect) {
            let mut disconnected = false;
            *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
                let cut = disconnected;
                disconnected |= url.ends_with("/membership");
                cut
            }));
        } else {
            let path = dir.join("a.sqlite");
            let mut held = None;
            *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
                if url.ends_with("/membership") && status == 200 {
                    let db = rusqlite::Connection::open(&path).unwrap();
                    if matches!(collection, Collection::Lock) {
                        db.execute_batch("BEGIN IMMEDIATE").unwrap();
                        assert!(held.replace(db).is_none());
                    } else {
                        assert_eq!(db.execute("UPDATE sync_pace SET retry=?1", [(NOW.load(SeqCst) / 1000 + 60) as i64]).unwrap(), 1);
                    }
                }
            }));
        }
        let error = channel.admit_replica(a.clone(), proof, group.clone(), mac.clone()).unwrap_err();
        mac.hook.lock().unwrap().take();
        assert!(mac.log.lock().unwrap().iter().any(|(_, _, url, status)| url.ends_with("/membership") && *status == 200));
        use crate::SyncFailureKind;
        assert!(matches!((collection, &error),
            (Collection::Timeout, CoreError::Sync { message, kind: SyncFailureKind::InterruptedAdmission }) if message == "Relay returned HTTP 403"
        ) || matches!((collection, &error),
            (Collection::Pace, CoreError::Sync { kind: SyncFailureKind::InterruptedAdmission, .. }) |
            (Collection::Lock, CoreError::Sync { kind: SyncFailureKind::TemporaryDatabase, .. }) |
            (Collection::Disconnect, CoreError::Sync { kind: SyncFailureKind::TemporaryNetwork, .. })
        ), "{error:?}");
        if matches!(collection, Collection::Pace) { advance(61_000); }
        a.rename_profile("w".into(), "Default".into(), "Offline".into()).unwrap();
        assert!(a.replica_pending().unwrap().edits > 0);
        mac.before.lock().unwrap().take();
        let recovered = sync();
        assert_eq!(recovered.devices.len(), 2);
        assert!(recovered.devices.contains(&device.keys.candidate().unwrap().id.to_vec()));
        assert!(matches!(recovered.progress, SyncReplicaProgress::Current));
        assert_eq!(recovered.pending, 0);
        return;
    }
    mac.lose_reply.lock().unwrap().replace("/membership".into());
    channel
        .admit_replica(a.clone(), proof, group.clone(), mac.clone())
        .unwrap();
    assert!(mac.lose_reply.lock().unwrap().is_none());
    assert!(sync().devices.contains(&device.keys.candidate().unwrap().id.to_vec()));
    let b = open(&path, other.clone());
    let paired = device
        .finish_pairing(
            b.clone(),
            link.deployment.origin,
            link.deployment.generation,
            link.deployment.operator,
            link.rendezvous,
            other.clone(),
        )
        .unwrap();
    let devices = paired.replica_devices().unwrap();
    assert_eq!(devices.iter().find(|d| d.own).unwrap().revision, 2);
    let credentials = paired.credential_bytes().unwrap();
    let restored = restore_replica_group(credentials.clone(), other.clone()).unwrap();
    let reject = |floor, reason| {
        other.boundary.lock().unwrap().replace(array([uint(floor), Value::Null]));
        let error = restored.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone()).err().unwrap();
        assert!(matches!(&error, CoreError::Store { message } if message == reason), "{error:?}");
        assert!(!b.replica_active());
        assert!(other.pins.lock().unwrap().is_none());
    };
    reject(999999, "Pairing anchor below collection floor");
    let preview = |answers| {
        restored
            .join_replica_preview(b.clone(), backup.clone(), answers, other.clone())
            .unwrap()
    };
    let db = rusqlite::Connection::open(&path).unwrap();
    let anchor: Vec<u8> = db
        .query_row("SELECT target FROM sync_pair_anchor", [], |row| row.get(0))
        .unwrap();
    let mut wrong = decode(&anchor, 256).unwrap();
    wrong.as_array_mut().unwrap()[2] = bytes([0; 32]);
    db.execute("UPDATE sync_pair_anchor SET target=?1", [encode(&wrong)])
        .unwrap();
    assert!(
        restored
            .join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone())
            .is_err()
    );
    assert!(!b.replica_active());
    db.execute("UPDATE sync_pair_anchor SET target=?1", [&anchor])
        .unwrap();
    let first = preview("{}".into());
    if matches!(collection, Collection::BeforeOffer) {
        restored.download.lock().unwrap().replace(Default::default());
        reject(0, "Expected positive integer");
        restored.download.lock().unwrap().replace(Default::default());
        other.boundary.lock().unwrap().replace(array([uint(1), Value::Null]));
        preview("{}".into());
        assert!(other.boundary.lock().unwrap().is_none());
    }
    let choices = map_profile(&first);
    let sent = other.log.lock().unwrap().len();
    let approved = preview(choices.clone());
    assert_eq!(other.log.lock().unwrap().len(), sent);
    assert!(approved.readiness, "{}", approved.preview_json);
    a.rename_profile("w".into(), "Default".into(), "After admission".into()).unwrap();
    assert_eq!(sync().pending, 0);
    restored.install_replica(b.clone(), backup.clone(), approved.approval, choices, other.clone()).unwrap();
    assert!(!b.store.replica_local().unwrap().profile_names.values().any(|p| p.name == "After admission"));
    b.run_replica_sync(credentials.clone(), other.clone(), false, false).unwrap();
    let local = b.store.replica_local().unwrap();
    assert!(!local.items.contains_key(&deleted));
    assert!(local.spaces.iter().any(|s| s.title == "Local on second"));
    assert_eq!(
        local
            .items
            .values()
            .filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
            .count(),
        2
    );
    let profile = local
        .profile_names
        .iter()
        .find(|(_, p)| p.name == "After admission")
        .unwrap()
        .0;
    b.rename_profile("w".into(), profile.clone(), "On second Mac".into())
        .unwrap();
    assert_eq!(
        b.run_replica_sync(credentials.clone(), other.clone(), false, false)
            .unwrap()
            .pending,
        0
    );
    sync();
    assert_eq!(
        a.store.replica_local().unwrap().profile_names["Default"].name,
        "On second Mac"
    );
    if matches!(collection, Collection::Periodic) {
        let floor = || {
            let info = post("ack", Value::Null);
            tuple::<2>(&tuple::<2>(&info).unwrap()[1]).unwrap()[0].clone()
        };
        let poll = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
        let receive = || b.run_replica_sync(credentials.clone(), other.clone(), false, false).unwrap();
        let ack_count = |peer: &Mac| peer.log.lock().unwrap().iter()
            .filter(|(_, _, url, _)| url.ends_with("/ack")).count();
        advance(300_000);
        assert_eq!(floor(), uint(1));
        for peer in [&mac, &other] {
            peer.log.lock().unwrap().clear();
        }
        assert_eq!(sync().pending, 0);
        assert_eq!(receive().pending, 0);
        assert_eq!((ack_count(&mac), ack_count(&other)), (0, 0));
        for status in [429, 507] {
            let title = format!("Sending during ACK {status}");
            a.rename_profile("w".into(), "Default".into(), title.clone()).unwrap();
            mac.reject_ack.lock().unwrap().replace(status);
            if status == 429 {
                let refused = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false);
                assert!(matches!(refused, Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(60) }, .. })));
                assert_eq!(a.replica_pending().unwrap().edits, 1);
                advance(60_000);
            }
            let cycle = poll();
            assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
            assert_eq!(cycle.pending, 0);
            assert_eq!(*mac.reject_ack.lock().unwrap(), None);
            assert!(matches!(receive().progress, SyncReplicaProgress::Current));
            assert_eq!(b.store.replica_local().unwrap().profile_names[profile].name, title);
            assert!(matches!(sync().progress, SyncReplicaProgress::Current));
            advance(300_000);
        }
        let first_ack = {
            let platform = Platform(other.clone());
            let client = restored.client(&platform).unwrap();
            let reply = client.state_request(1, &read, client.time().unwrap(), "ack", encode(&Value::Null)).unwrap();
            let value = decode(&reply.body, LOG_LIMIT).unwrap();
            let row = &tuple::<2>(&value).unwrap()[0];
            tuple::<5>(&tuple::<2>(&tuple::<3>(row).unwrap()[0]).unwrap()[0]).unwrap()[2].clone()
        };
        other.log.lock().unwrap().clear();
        let page = post("page", array([first_ack.clone(), uint(1), Value::Bool(false)]));
        let head = &tuple::<6>(&page).unwrap()[0];
        let [_, revision, ..] = tuple::<7>(&tuple::<2>(head).unwrap()[0]).unwrap();
        assert_ne!(*revision, uint(1));
        assert!(floor().as_integer().unwrap() <= first_ack.as_integer().unwrap());
        mac.log.lock().unwrap().clear();
        assert!(matches!(poll().progress, SyncReplicaProgress::Current));
        assert_eq!(ack_count(&mac), 2);
        assert!(floor().as_integer().unwrap() <= first_ack.as_integer().unwrap());
        assert_eq!(ack_count(&other), 0);
        let peer = b.run_replica_sync(credentials.clone(), other.clone(), true, false).unwrap();
        assert!(matches!(peer.progress, SyncReplicaProgress::Current));
        assert_eq!(ack_count(&other), 2);
        let target = revision.as_integer().unwrap().try_into().unwrap();
        wait_for_floor(target, || floor().as_integer().unwrap().try_into().unwrap());
        assert_eq!(floor(), *revision);
    }
    if matches!(collection, Collection::BeforeOffer) {
        let tabs:Vec<_> = a.store.replica_local().unwrap().items.values()
            .filter(|i| matches!(i.kind,ararat_core::model::ItemKind::Tab{..})).map(|i|i.id.clone()).collect();
        for id in &tabs { a.archive_item("w".into(),id.clone()).unwrap(); }
        assert_eq!(a.replica_pending().unwrap().edits,2);
        assert_eq!(a.replica_pending().unwrap().edits,2);
        let listed=a.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(),2);
        let keep=listed[1].id.clone();
        let remove=listed[0].id.clone();
        let confirmed=listed.into_iter().take(1).collect();
        a.confirm_replica_clear_archive("w".into(),confirmed).unwrap();
        assert_eq!(a.replica_pending().unwrap().edits,3);
        let reopened=open(&dir.join("a.sqlite"),mac.clone());
        assert_eq!(reopened.replica_pending().unwrap().edits,3);
        let after=reopened.run_replica_sync(group.credential_bytes().unwrap(),mac.clone(), false, false).unwrap();
        assert_eq!(after.pending,0);
        let local=reopened.store.replica_local().unwrap();
        assert!(!local.items.contains_key(&remove));
        assert!(local.items.contains_key(&keep));
        b.run_replica_sync(credentials.clone(),other.clone(), false, false).unwrap();
        assert!(!b.store.replica_local().unwrap().items.contains_key(&remove));
    }
    if matches!(collection, Collection::None) {
        advance(61000);
        let third = Arc::new(Mac::default());
        let c = open(&dir.join("c.sqlite"), third.clone());
        c.register_regular_profiles(vec!["Default".into()]).unwrap();
        let backup = dir.join("before-c").display().to_string();
        c.initial_sync_backup(backup.clone()).unwrap();
        let sponsor =
            restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
        let (channel, proof, device, link) = pair_offer(&a, &mac, &sponsor, &c, &third);
        let page = post("page", array([uint(1), uint(1), Value::Bool(false)]));
        let head = &tuple::<6>(&page).unwrap()[0];
        let revision = &tuple::<7>(&tuple::<2>(head).unwrap()[0]).unwrap()[1];
        let peer = other.clone();
        let writer = b.clone();
        let mut pending = Some(credentials.clone());
        let profile = profile.clone();
        *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
            if url.ends_with("/membership")
                && let Some(keys) = pending.take()
            {
                writer.rename_profile("w".into(), profile.clone(), "Concurrent".into())
                    .unwrap();
                assert_eq!(writer.run_replica_sync(keys, peer.clone(), false, false).unwrap().pending, 0);
            }
            false
        }));
        channel
            .admit_replica(a.clone(), proof, sponsor, mac.clone())
            .unwrap();
        assert_eq!(sync().devices.len(), 3);
        assert!(
            mac.log
                .lock()
                .unwrap()
                .iter()
                .any(|(_, _, url, status)| url.ends_with("/membership") && *status == 400)
        );
        let joined = device
            .finish_pairing(
                c.clone(),
                link.deployment.origin,
                link.deployment.generation,
                link.deployment.operator,
                link.rendezvous,
                third.clone(),
            )
            .unwrap();
        let db = rusqlite::Connection::open(dir.join("c.sqlite")).unwrap();
        let own: Vec<u8> = db.query_row("SELECT target FROM sync_pair_anchor", [], |r| r.get(0)).unwrap();
        let reject = |reason: &str| {
            let error = joined
                .join_replica_preview(c.clone(), backup.clone(), "{}".into(), third.clone())
                .err()
                .expect(reason);
            assert!(matches!(&error, CoreError::Store { message } if message == reason), "{error:?}");
            assert!(!c.replica_active());
            assert!(third.pins.lock().unwrap().is_none());
        };
        db.execute("UPDATE sync_pair_anchor SET target=?1", [anchor]).unwrap();
        reject("Pairing anchor does not match the admitted device");
        db.execute("UPDATE sync_pair_anchor SET target=?1", [own]).unwrap();
        let boundary = array([revision.clone(), head.clone()]);
        third.boundary.lock().unwrap().replace(boundary.clone());
        reject("Invalid pinned deletion evidence");
        let review = joined
            .join_replica_preview(c.clone(), backup.clone(), "{}".into(), third.clone())
            .unwrap();
        assert!(review.preview_json.contains("Concurrent"));
        let answers = map_profile(&review);
        let approved = joined
            .join_replica_preview(c.clone(), backup.clone(), answers.clone(), third.clone())
            .unwrap();
        third.boundary.lock().unwrap().replace(boundary);
        let error = joined
            .install_replica(c.clone(), backup.clone(), approved.approval.clone(), answers.clone(), third.clone())
            .unwrap_err();
        assert!(matches!(&error, CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. }), "{error:?}");
        assert!(!c.replica_active());
        assert!(third.pins.lock().unwrap().is_none());
        let approved = joined.join_replica_preview(c.clone(), backup.clone(), answers.clone(), third.clone()).unwrap();
        joined
            .install_replica(c.clone(), backup, approved.approval, answers, third)
            .unwrap();
        assert!(
            c.store
                .replica_local()
                .unwrap()
                .profile_names
                .values()
                .any(|p| p.name == "Concurrent")
        );
        let followed = b.run_replica_sync(credentials, other.clone(), false, false).unwrap();
        assert!(matches!(followed.progress, SyncReplicaProgress::Current));
        assert_eq!(followed.devices.len(), 3);
    }
    for platform in [mac, other] {
        assert!(
            platform
                .log
                .lock()
                .unwrap()
                .iter()
                .all(|(_, _, url, _)| url.ends_with("/v1/time") || url.contains("/v2/"))
        );
    }
}

fn pair_offer(
    a: &Arc<WorkspaceStore>,
    mac: &Arc<Mac>,
    group: &Arc<SyncGroupAction>,
    b: &Arc<WorkspaceStore>,
    other: &Arc<Mac>,
) -> (
    Arc<SyncSponsorChannel>,
    Vec<u8>,
    Arc<SyncDeviceAction>,
    SyncPairingLink,
) {
    let invite = group.create_invitation(mac.clone()).unwrap();
    let link = sync_pairing_link(group.deployment(), invite.rendezvous).unwrap();
    let SyncPairingLink { deployment, rendezvous: id } = parse_sync_pairing_link(link).unwrap();
    let device = SyncDeviceAction::generate().unwrap();
    let r = device
        .reserve_invitation(deployment.clone(), id.clone(), other.clone())
        .unwrap();
    let now = r.now;
    let start = start_sync_pairing(id.clone(), invite.code, r.expires, now).unwrap();
    device
        .send_pairing_start(
            deployment.clone(),
            id.clone(),
            r.slot.clone(),
            start.ke1,
            other.clone(),
        )
        .unwrap();
    let incoming = |n| {
        group
            .pairing_inbox(id.clone(), n, mac.clone())
            .unwrap()
            .unwrap()
    };
    let reply = |n, data| {
        group
            .pairing_send(id.clone(), n, data, mac.clone())
            .unwrap();
        device
            .pairing_inbox(
                deployment.clone(),
                id.clone(),
                r.slot.clone(),
                n,
                other.clone(),
            )
            .unwrap()
            .unwrap()
    };
    let send = |n, data| {
        device
            .pairing_send(
                deployment.clone(),
                id.clone(),
                r.slot.clone(),
                n,
                data,
                other.clone(),
            )
            .unwrap()
    };
    let ke2 = invite.sponsor.start_reserved(incoming(1), now).unwrap();
    let joined = start.joiner.finish(reply(1, ke2), now).unwrap();
    send(2, joined.ke3);
    let channel = invite.sponsor.finish(incoming(2), now).unwrap();
    send(3, joined.joiner.candidate(device.clone(), now).unwrap());
    let candidate = channel.candidate(incoming(3), now).unwrap();
    let offered = channel
        .confirm_replica(a.clone(), candidate, group.clone(), mac.clone())
        .unwrap();
    assert!(offered.len() <= 4096);
    let target = joined.joiner.target(reply(2, offered), now).unwrap();
    send(
        4,
        joined
            .joiner
            .confirm(b.clone(), device.clone(), target, now)
            .unwrap(),
    );
    (channel, incoming(4), device, SyncPairingLink { deployment, rendezvous: id })
}

const DEFAULT_PROFILE: ProfileId = ProfileId([4; 16]);

fn map_profile(first: &SyncInitialPreview) -> String {
    map_profile_to(first, DEFAULT_PROFILE)
}

fn map_profile_to(first: &SyncInitialPreview, target: ProfileId) -> String {
    let info: serde_json::Value = serde_json::from_str(&first.preview_json).unwrap();
    let options = &info["mapping_options"];
    let key = options["local"]["profiles"][0]["id"]
        .as_str()
        .expect(&first.preview_json);

    let shared = options["shared"]["profiles"].as_array().unwrap();
    let selected = match shared.as_slice() {
        [only] => only,
        _ => shared.iter().find(|p| p["id"] == hex(&target.0)).expect(&first.preview_json),
    };
    let mut choices = serde_json::json!({"profiles": {key: selected["id"]}, "directories": {}});
    for (i, profile) in shared.iter().filter(|p| *p != selected).enumerate() {
        let i = i + 1;
        choices["directories"][profile["id"].as_str().unwrap()] = serde_json::json!(format!("Profile {i}"));
    }
    choices.to_string()
}

fn prepare_creator() -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, String) {
    prepare_creator_with_tabs(3)
}

#[test]
fn pasted_proof_must_match_the_current_request_before_contacting_the_relay() {
    let (a, mac, dir) = populated_workspace(1);
    let deployment = default_sync_deployment();
    let g = a.prepare_replica_genesis(deployment.origin, deployment.generation,
        dir.join("backup").display().to_string(), "{}".into()).unwrap();
    let approval = g.provision_approval();
    assert_eq!(approval.command.split_whitespace().count(), 3);
    let old = Genesis::generate(loopback().into(), GENERATION).unwrap().request;
    let proof = ararat_core::sync::transport::base64url(&encode(&array([old.value(), bytes(old.sign(&OPERATOR))])));
    assert!(decode_sync_proof("not a proof".into()).is_err());
    assert!(g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), decode_sync_proof(proof).unwrap(), mac.clone()).is_err());
    assert!(mac.log.lock().unwrap().is_empty());
}

#[test]
#[ignore]
fn create_with_pasted_proof_then_pair_by_link_and_code() {
    use ararat_core::sync::{membership::OperatorStatement, transport::base64url};
    FIXED_TIME.store(true, SeqCst);
    let (a, mac, dir) = populated_workspace(3);
    let backup = dir.join("before").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let approval = g.provision_approval();
    let command = approval.command.strip_prefix("sync-operator approve ").unwrap();
    let (text, server) = command.split_once(' ').unwrap();
    assert_eq!(server, format!("'{}' {}", loopback(), base64url(&GENERATION)));
    let request = OperatorStatement::provision_request(text, loopback(), GENERATION).unwrap();
    assert_eq!(approval.number, request.approval_number());
    let proof = base64url(&encode(&array([request.value(), bytes(request.sign(&OPERATOR))])));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(),
        decode_sync_proof(format!("{proof}\n")).unwrap(), mac.clone()).unwrap();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    assert_eq!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap().pending, 0);
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    assert!(!b.replica_active());
    install(&peer, &other).unwrap();
    assert!(b.replica_active());
    let received = tabs(&b);
    assert!(tabs(&a).iter().all(|id| received.contains(id)));
}

#[test]
fn copied_approval_command_reaches_the_tool_unchanged_in_every_shell() {
    let (a, _, dir) = populated_workspace(1);
    for (index, origin) in ["https://a'b.example", "https://a'$(id)'.example", "https://a`id`;$home&b.example",
        "https://a!b*\"().example", "https://other.example.test:8443"].into_iter().enumerate() {
        let action = a.prepare_replica_genesis(origin.into(), GENERATION.to_vec(),
            dir.join(format!("backup-{index}")).display().to_string(), "{}".into()).unwrap();
        let command = action.provision_approval().command;
        let request = ararat_core::sync::transport::base64url(&action.provision_request());
        let generation = ararat_core::sync::transport::base64url(&GENERATION);
        for shell in ["/bin/sh", "/bin/bash", "/bin/zsh"] {
            let script = command.replacen("sync-operator", "printf '%s\\n'", 1);
            let output = std::process::Command::new(shell).args(["-c", &script]).output().unwrap();
            assert_eq!(String::from_utf8(output.stdout).unwrap(), format!("approve\n{request}\n{origin}\n{generation}\n"));
        }
    }
}

#[test]
#[ignore]
fn creation_with_lost_replies_finishes_only_with_the_same_request() {
    FIXED_TIME.store(true, SeqCst);
    let (a, mac, dir) = populated_workspace(1);
    let request = |name: &str| a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(),
        dir.join(name).display().to_string(), "{}".into()).unwrap();
    let approve = |g: &SyncGenesisAction| {
        let request = &g.genesis.request;
        encode(&array([request.value(), bytes(request.sign(&OPERATOR))]))
    };
    let confirm = |g: &SyncGenesisAction, proof: Vec<u8>|
        g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone());
    let unused = request("unused");
    let first = request("first");
    assert!(confirm(&first, approve(&unused)).is_err());
    assert!(mac.log.lock().unwrap().is_empty());
    let deployment = SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    };
    let proof = approve(&first);
    let staged = first.approve_new_group(deployment.clone(), proof.clone()).unwrap();
    mac.lose_reply.lock().unwrap().replace("/v2/groups".into());
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.contains("/bootstrap?")));
    assert!(confirm(&first, approve(&first)).is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    *mac.before.lock().unwrap() = None;
    let second = request("second");
    let refused = confirm(&second, approve(&second)).err().unwrap().to_string();
    assert!(refused.contains("HTTP 409"), "{refused}");
    advance(61_000);
    drop(first);
    let resumed = a.prepare_creation(deployment, dir.join("retry").display().to_string(), "{}".into(),
        Some(staged.credentials.clone()), Some(staged.creation)).unwrap();
    let group = confirm(&resumed, proof).unwrap();
    assert!(group.credential_bytes().unwrap() == staged.credentials);
}

fn prepare_creator_with_tabs(tabs: usize) -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, String) {
    FIXED_TIME.store(true, SeqCst);
    let (a, mac, dir) = populated_workspace(tabs);
    let backup = dir.join("before").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    (a, mac, dir, group, backup)
}

#[test]
#[ignore]
fn update_notice_clears_only_on_replica_activation() {
    let (a, mac, dir, group, backup) = prepare_creator();
    let mark = |name: &str| {
        let path = dir.join(format!("{name}.sqlite"));
        rusqlite::Connection::open(&path).unwrap().execute("INSERT INTO legacy_sync_notice VALUES (1)", []).unwrap();
        path
    };
    let first = mark("a");
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    mac.refuse_pin.store(true, SeqCst);
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap_err();
    assert!(a.sync_update_notice().unwrap());
    mac.refuse_pin.store(false, SeqCst);
    a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    let (b, other) = second(&dir, "b");
    let next = mark("b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    other.refuse_pin.store(true, SeqCst);
    install(&joiner, &other).unwrap_err();
    assert!(b.sync_update_notice().unwrap());
    other.refuse_pin.store(false, SeqCst);
    b.run_replica_sync(joiner.1.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
    drop(joiner);
    drop((a, b, group));
    for path in [first, next] {
        let db = rusqlite::Connection::open(&path).unwrap();
        assert_eq!(db.execute("DELETE FROM sync_replica WHERE slot=0", []).unwrap(), 1);
        let stopped = open(&path, Arc::new(Mac::default()));
        assert!(!stopped.replica_active());
        assert!(!stopped.sync_update_notice().unwrap());
    }
}

fn creator() -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>) {
    let (a, mac, dir, group, backup) = prepare_creator();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    assert_eq!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap().pending, 0);
    split_test::no_live_item_under_a_removed_space(&a);
    (a, mac, dir, group)
}

fn tabs(w: &WorkspaceStore) -> Vec<String> {
    w.store.replica_local().unwrap().items.values()
        .filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. })).map(|i| i.id.clone()).collect()
}

fn archived(w: &WorkspaceStore, url: &str) -> String {
    let before = tabs(w);
    w.create_tab("w".into(), url.into()).unwrap();
    let made = tabs(w).into_iter().find(|id| !before.contains(id)).unwrap();
    w.archive_item("w".into(), made.clone()).unwrap();
    made
}

#[track_caller]
fn poll(w: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction) -> bool {
    let start = mac.log.lock().unwrap().len();
    let cycle = w.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    mac.log.lock().unwrap()[start..].iter().filter(|r| r.2.ends_with("/ack") && r.3 == 200).count() >= 2
}

#[track_caller]
fn wait_for_relay<T: std::fmt::Debug>(
    expected: &str,
    mut sample: impl FnMut() -> T,
    mut ready: impl FnMut(&T) -> bool,
) -> T {
    use std::time::{Duration, Instant};
    let deadline = Instant::now() + Duration::from_secs(80);
    let mut delay = Duration::from_millis(100);
    loop {
        let value = sample();
        if Instant::now() < deadline && ready(&value) { return value; }
        std::thread::sleep(delay.min(deadline.saturating_duration_since(Instant::now())));
        assert!(Instant::now() < deadline, "timed out waiting for {expected}, last value {value:?}");
        delay = (delay * 2).min(Duration::from_secs(2));
    }
}

#[track_caller]
fn wait_for_floor(target: u64, sample: impl FnMut() -> u64) -> u64 {
    wait_for_relay(&format!("collection floor >= {target}"), sample, |&floor| floor >= target)
}

#[track_caller]
fn collect_through_head(mac: &Arc<Mac>, group: &Arc<SyncGroupAction>, mut sync: impl FnMut()) {
    sync();
    let head = split_test::relay_head(mac, group).0;
    wait_for_floor(head, || {
        sync();
        collection_floor(mac, group)
    });
}

fn relay_status() -> Value {
    let (code, body, _) = send("GET", &format!("{}/rotation-status", loopback()), vec![], &[]);
    assert_eq!(code, 200);
    decode(&body, 256).unwrap()
}

fn collection_floor(mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) -> u64 {
    u64::try_from(collection_boundary(mac, group).as_array().unwrap()[0].as_integer().unwrap()).unwrap()
}

fn collection_boundary(mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) -> Value {
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let epoch = group.epoch_number();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), epoch, "relay");
    let response = client.state_request(epoch, &read, client.time().unwrap(), "ack", encode(&Value::Null)).unwrap();
    assert_eq!(response.status, 200);
    let value = decode(&response.body, 2 * LOG_LIMIT).unwrap();
    value.as_array().unwrap()[1].clone()
}

type AdmittedPeer = (Arc<WorkspaceStore>, Arc<SyncGroupAction>, String);
fn admit(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &Arc<SyncGroupAction>, b: &Arc<WorkspaceStore>, other: &Arc<Mac>, backup: String) -> AdmittedPeer {
    advance(61_000);
    if !std::path::Path::new(&backup).exists() { b.initial_sync_backup(backup.clone()).unwrap(); }
    let sponsor = restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    let (channel, proof, device, link) = pair_offer(a, mac, &sponsor, b, other);
    channel.admit_replica(a.clone(), proof, sponsor, mac.clone()).unwrap();
    let server = link.deployment;
    let paired = device.finish_pairing(b.clone(), server.origin, server.generation, server.operator, link.rendezvous, other.clone()).unwrap();
    (b.clone(), paired, backup)
}

fn install(j: &AdmittedPeer, other: &Arc<Mac>) -> Result<(), CoreError> {
    install_with_profile(j, other, DEFAULT_PROFILE)
}

fn install_with_profile(j: &AdmittedPeer, other: &Arc<Mac>, target: ProfileId) -> Result<(), CoreError> {
    advance(61_000);
    let (b, paired, backup) = j;
    let first = paired.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone())?;
    let (approved, answers) = approve_profiles(&first, target, |answers| {
        paired.join_replica_preview(b.clone(), backup.clone(), answers.clone(), other.clone())
    })?;
    paired.install_replica(b.clone(), backup.clone(), approved.approval, answers, other.clone())
}

fn approve_profiles(
    first: &SyncInitialPreview, target: ProfileId,
    preview: impl Fn(&String) -> Result<SyncInitialPreview, CoreError>,
) -> Result<(SyncInitialPreview, String), CoreError> {
    let mut answers = if first.readiness { "{}".into() } else { map_profile_to(first, target) };
    let mut approved = preview(&answers)?;
    if !approved.readiness {
        answers = answer_profile_names(&approved);
        approved = preview(&answers)?;
    }
    assert!(approved.readiness, "{}", approved.preview_json);
    Ok((approved, answers))
}

fn answer_profile_names(approved: &SyncInitialPreview) -> String {
    let info: serde_json::Value = serde_json::from_str(&approved.preview_json).unwrap();
    let mut choices = info["choices"].clone();
    for question in info["questions"].as_array().unwrap() {
        assert_eq!(question["key"]["kind"], "profile_name", "{}", approved.preview_json);
        assert_eq!(question["field"], "name", "{}", approved.preview_json);
        choices["values"].as_array_mut().unwrap().push(serde_json::json!({
            "key": question["key"], "field": "name", "choice": "Remote"
        }));
    }
    choices.to_string()
}

fn second(dir: &std::path::Path, name: &str) -> (Arc<WorkspaceStore>, Arc<Mac>) {
    let other = Arc::new(Mac::default());
    let b = open(&dir.join(format!("{name}.sqlite")), other.clone());
    b.register_regular_profiles(vec!["Default".into()]).unwrap();
    b.create_space("w".into(), format!("Local on {name}"), format!("space-{name}")).unwrap();
    b.create_tab("w".into(), format!("https://{name}.test")).unwrap();
    (b, other)
}

fn recovery_approval(origin: &str, group: [u8; 16]) -> serde_json::Value {
    use serde_json::json;
    let keys = DeviceKeys::generate().unwrap();
    let hash = [1u8; 32];
    let candidate = json!({
        "origin": origin, "generation": GENERATION, "group": group, "operator": public_key(&OPERATOR),
        "genesis": hash, "signing": *keys.signing, "sealing": *keys.sealing,
    });
    let mut credentials = candidate.clone();
    credentials["epoch"] = json!(1);
    credentials["content"] = json!(hash);
    credentials["recovery"] = json!(hash);
    json!({
        "candidate": candidate, "credentials": credentials, "backup": "backup", "choices": "{}", "approval": hash,
        "plan": {
            "auth": {"group": group, "epoch": 1, "revision": 1, "tip": hash, "entropy": hash},
            "generation": GENERATION, "genesis": hash, "device": keys.candidate().unwrap().id,
            "approval": hash, "parent": hash, "lost": [], "keep": [], "reviewed": [],
        },
    })
}

#[test]
fn cancel_recovery_after_verified_removal_and_database_rollback() {
    restored_recovery("cancel");
}

#[test]
fn resume_recovery_after_verified_removal_and_database_rollback() {
    restored_recovery("resume");
}

#[test]
fn resume_recovery_reports_unavailable_pins_after_removal() {
    restored_recovery("unavailable");
}

#[test]
fn cancel_recovery_reports_unavailable_anchor_after_removal() {
    restored_recovery("anchor");
}

#[test]
fn resume_recovery_explains_a_newer_pin_before_retirement_after_removal() {
    restored_recovery("before_retirement");
}

#[test]
fn cancel_recovery_after_verified_removal_keeps_the_newer_writer_and_unsent_edits() {
    restored_recovery("newer");
}

#[test]
fn cancel_recovery_after_database_rollback_without_removal_requires_verified_retirement() {
    restored_recovery("unverified");
}

fn restored_recovery(case: &str) {
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("before.sqlite");
    let (store, mac) = second(dir.path(), "before");
    let edits = tabs(&store);
    store.store.flush().unwrap();
    drop(store);
    WorkspaceStore::open_replica_fixture(path.display().to_string(), mac.clone()).unwrap();
    let pin = mac.pins.lock().unwrap().take().unwrap();
    let group = [7; 16];
    let mut plan = recovery_approval(loopback(), group);
    plan["credentials"] = json!(null);
    plan["cancelling"] = json!(true);
    if case != "unverified" {
        plan["removed"] = json!(vec![2u8; 32]);
    }
    let saved = serde_json::to_vec(&plan).unwrap();
    mac.stop_after_plan.store(true, SeqCst);
    assert!(mac.recovery_save(None, saved.clone()).is_err());
    let reopen = || open(&path, mac.clone());
    let cancel = || reopen().cancel_replica_recovery(None, mac.clone());
    assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    *mac.reply.lock().unwrap() = Some(Box::new(|_| (404, Value::Null)));
    let resume = || reopen().advance_replica_recovery(None, mac.clone());
    if matches!(case, "unavailable" | "anchor") {
        let restored = reopen();
        for read in 1..=2 {
            mac.fail_pin_read.store(read, SeqCst);
            let result = if case == "anchor" {
                restored.cancel_replica_recovery(None, mac.clone())
            } else {
                restored.advance_replica_recovery(None, mac.clone())
            };
            assert!(matches!(&result, Err(CoreError::Store { message }) if message == "Independent pins unavailable"), "{:?}", result.err());
            assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
        }
        assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::Review));
        return;
    }
    if matches!(case, "newer" | "before_retirement") {
        let mut newer = damage_pin_value(&pin);
        let generation = damage_pin_field(&mut newer, "generation");
        *generation = uint(u64::try_from(generation.as_integer().unwrap()).unwrap() + 1);
        let newer = Some(damage_pin_bytes(&newer));
        if case == "before_retirement" {
            *mac.pins.lock().unwrap() = newer.clone();
            assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
            let result = resume();
            assert!(matches!(&result, Err(CoreError::Store { message })
                if message == ararat_core::sync::replica::RecoveryPlan::KEY_MISMATCH), "{:?}", result.err());
            assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
            assert_eq!(*mac.pins.lock().unwrap(), newer);
            assert_eq!(tabs(&reopen()), edits);
            return;
        }
        let g = ararat_core::sync::membership::Genesis::generate(loopback().into(), GENERATION).unwrap();
        let writer = reopen().missing_key_writer().unwrap();
        reopen().store.remember_missing_keys(g.epoch().unwrap().roster(), &[g.roster]).unwrap();
        *mac.pins.lock().unwrap() = newer.clone();
        assert!(writer.is_some());
        assert_eq!(reopen().newer_recovery_writer(mac.clone()).unwrap(), writer);
        assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        for finish in [&cancel as &dyn Fn() -> _, &resume] {
            *mac.recovery.lock().unwrap() = Some(saved.clone());
            mac.refuse_clear.store(true, SeqCst);
            assert!(matches!(finish(), Err(CoreError::Store { message }) if message == "Clear interrupted"));
            assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
            assert!(matches!(finish().unwrap(), SyncReplicaRecoveryStep::Cancelled));
            assert!(mac.recovery_read().unwrap().is_none());
            assert_eq!(*mac.pins.lock().unwrap(), newer);
            assert_eq!(tabs(&reopen()), edits);
        }
        return;
    }
    if case != "unverified" {
        let finish = || if case == "cancel" { cancel() } else { resume() };
        for field in ["group", "signing"] {
            let mut changed = plan.clone();
            changed["candidate"][field][0] = json!(plan["candidate"][field][0].as_u64().unwrap() ^ 1);
            let raw = serde_json::to_vec(&changed).unwrap();
            *mac.recovery.lock().unwrap() = Some(raw.clone());
            assert!(finish().is_err());
            assert!(mac.recovery_read().unwrap().as_ref() == Some(&raw));
        }
        *mac.recovery.lock().unwrap() = Some(saved.clone());
        *mac.pins.lock().unwrap() = Some(vec![1]);
        assert!(finish().is_err());
        assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
        mac.pins.lock().unwrap().take();
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute("INSERT INTO sync_rotation VALUES(-2, x'01')", []).unwrap();
        assert!(matches!(finish(), Err(CoreError::Store { message })
            if message.contains("can’t match the saved recovery record") && message.contains("Keep a backup")));
        assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
        assert_eq!(db.execute("DELETE FROM sync_rotation WHERE slot=-2", []).unwrap(), 1);
        drop(db);
        mac.refuse_clear.store(true, SeqCst);
        assert!(matches!(finish(), Err(CoreError::Store { message }) if message == "Clear interrupted"));
        assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
        assert!(matches!(finish().unwrap(), SyncReplicaRecoveryStep::Review));
        assert!(mac.recovery_read().unwrap().is_none());
        assert_eq!(tabs(&reopen()), edits);
        return;
    }
    let result = cancel();
    assert!(matches!(&result, Err(CoreError::Store { message })
        if message.starts_with("Ararat can’t verify the old sync group. Your edits stay on this Mac.")), "{:?}", result.err());
    assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
    reply_retired(&mac, group);
    mac.refuse_clear.store(true, SeqCst);
    assert!(matches!(cancel(), Err(CoreError::Store { message }) if message == "Clear interrupted"));
    assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
    reply_retired(&mac, [8; 16]);
    assert!(matches!(cancel(), Err(CoreError::Store { message })
        if message == "The retirement notice is for a different sync group."));
    assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
    reply_retired(&mac, group);
    assert!(matches!(cancel().unwrap(), SyncReplicaRecoveryStep::Cancelled));
    assert!(mac.recovery_read().unwrap().is_none());
    assert_eq!(tabs(&reopen()), edits);
}

#[test]
fn retired_approval_resumes_after_the_journal_is_cleared() {
    use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let (b, mac) = second(dir.path(), "recover");
    let edits = tabs(&b);
    b.store.flush().unwrap();
    drop(b);
    let reopen = || open(&dir.path().join("recover.sqlite"), mac.clone());
    let origin = "https://example.com";
    let group = [7u8; 16];
    let plan = recovery_approval(origin, group);
    let hash = [1u8; 32];
    let resume = || reopen().advance_replica_recovery(None, mac.clone());
    for case in ["forged", "group", "old", "origin", "foreign_group", "foreign_keys", "cancelling", "retired"] {
        let notice = OperatorStatement {
            kind: OperatorAction::Retire, origin: if case == "origin" { "https://other.example" } else { origin }.into(),
            generation: if case == "old" { [42; 16] } else { GENERATION },
            group: if case == "group" { [8; 16] } else { group }, roster: None,
        };
        let signature = notice.sign(if case == "forged" { &[0; 32] } else { &OPERATOR });
        *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
            if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_002_000), bytes([44; 16])])); }
            assert!(q.url.contains("/retired/"));
            (200, array([notice.value(), bytes(signature)]))
        }));
        let mut saved = plan.clone();
        if case == "foreign_group" { saved["credentials"]["group"] = json!(vec![8u8; 16]); }
        if case == "foreign_keys" { saved["credentials"]["sealing"] = json!(hash); }
        if case == "cancelling" { saved["cancelling"] = json!(true); }
        let raw = serde_json::to_vec(&saved).unwrap();
        *mac.recovery.lock().unwrap() = Some(raw.clone());
        if matches!(case, "cancelling" | "retired") { mac.refuse_credentials.store(true, SeqCst); }
        assert!(resume().is_err(), "{case}");
        assert_eq!(mac.recovery_read().unwrap(), Some(raw));
        assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    }
    mac.stop_after_plan.store(true, SeqCst);
    assert!(resume().is_err());
    assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::Retired));
    assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    mac.stop_after_plan.store(true, SeqCst);
    assert!(reopen().cancel_replica_recovery(None, mac.clone()).is_err());
    mac.refuse_clear.store(true, SeqCst);
    assert!(resume().is_err());
    assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::Cancelled));
    assert!(mac.recovery_read().unwrap().is_none());
    assert!(mac.pins.lock().unwrap().is_none() && mac.installed.lock().unwrap().is_none());
    assert_eq!(tabs(&reopen()), edits);
}

#[test]
fn interrupted_install_is_visible_offline_before_the_first_edit() {
    offline_install(true, false);
    offline_install(false, false);
}

#[test]
fn a_keychain_failure_during_an_interrupted_install_still_opens_the_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let (source, _) = second(dir.path(), "source");
    let path = dir.path().join("target.sqlite");
    let mac = Arc::new(Mac::default());
    let target = open(&path, mac.clone());
    target.register_regular_profiles(vec!["Default".into()]).unwrap();
    mac.refuse_pin.store(true, SeqCst);
    ararat_core::sync::replica::install_archive_fixture(&target.store, &source.workspace.lock().unwrap()).unwrap_err();
    drop(target);
    let path = path.display().to_string();
    let target = WorkspaceStore::open_pinned_browser(path.clone(), false, mac.clone()).unwrap();
    assert!(target.snapshot("w".into()).spaces.is_empty());
    drop(target);
    mac.refuse_pin.store(false, SeqCst);
    let target = WorkspaceStore::open_pinned_browser(path, false, mac).unwrap();
    assert_eq!(target.snapshot("w".into()).spaces.len(), 1);
}

#[test]
fn interrupted_pairing_without_a_pin_stays_cancellable() {
    offline_install(false, true);
}

#[test]
fn retry_without_the_relay_loads_the_interrupted_pairing() {
    let (_dir, path, mac, _) = interrupted_install(false, true);
    let target = open(&path, mac.clone());
    assert!(target.snapshot("w".into()).spaces.is_empty());
    *mac.before.lock().unwrap() = Some(Box::new(|_, _| true));
    target.schedule_replica(fixture_credentials(), mac, true).unwrap_err();
    assert!(target.pending_replica_installation().unwrap().is_none());
    assert_eq!(target.sync_install_count(), 1);
    let view = target.snapshot("w".into());
    assert_eq!(view.spaces.len(), 1);
    assert_eq!(view.spaces[0].today.len(), 1);
}

fn fixture_credentials() -> Vec<u8> {
    let key = ararat_core::sync::crypto::public_key(&[45; 32]);
    serde_json::to_vec(&serde_json::json!({
        "origin": "https://relay.test", "generation": ([43; 16]), "group": ([42; 16]),
        "genesis": key, "operator": key, "signing": ([45; 32]), "sealing": ([45; 32]),
        "content": ([44; 32]), "recovery": ([44; 32]), "epoch": 1
    })).unwrap()
}

fn expect_sync_guidance(error: CoreError) {
    let message = error.to_string();
    assert!(message.contains("sync data") && message.contains("spaces and tabs")
        && message.contains("backup of this Mac") && message.contains("github.com/YosukeIida/ararat/issues")
        && message.contains("Don’t include your recovery phrase."), "{message}");
}

#[test]
fn interrupted_save_with_unreadable_edits_keeps_the_pending_save() {
    let (_dir, path, mac, _) = interrupted_install(false, true);
    let store = open(&path, mac.clone());
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute("INSERT INTO sync_outbox(intent,status) VALUES (x'ff','state')", []).unwrap();
    let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = version();
    assert_eq!(store.replica_damage(Some(fixture_credentials())).unwrap(), None);
    expect_sync_guidance(store.replica_rotation_status(fixture_credentials()).err().unwrap());
    assert!(mac.pins.lock().unwrap().is_none());
    assert_eq!(version(), before);
}

fn mismatched_signing_key(bytes: Vec<u8>) -> Vec<u8> {
    let mut credentials: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let first = &mut credentials["signing"][0];
    *first = (first.as_u64().unwrap() ^ 1).into();
    serde_json::to_vec(&credentials).unwrap()
}

#[test]
#[ignore]
fn mismatched_signing_key_during_sync_shows_backup_instructions() {
    let (store, mac, _, group) = creator();
    let bytes = mismatched_signing_key(group.credential_bytes().unwrap());
    let pin = mac.pins.lock().unwrap().clone();
    expect_sync_guidance(store.run_replica_sync(bytes, mac.clone(), true, false).err().unwrap());
    assert_eq!(*mac.pins.lock().unwrap(), pin);
}

#[test]
fn only_sqlite_corruption_during_sync_recommends_a_backup_without_promising_tabs_are_safe() {
    use rusqlite::ffi::{Error, SQLITE_BUSY, SQLITE_CORRUPT, SQLITE_IOERR, SQLITE_LOCKED, SQLITE_NOTADB};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.sqlite");
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path.display().to_string(), mac.clone()).unwrap();
    let pin = mac.pins.lock().unwrap().clone();
    for code in [SQLITE_CORRUPT, SQLITE_NOTADB, SQLITE_BUSY, SQLITE_LOCKED, SQLITE_IOERR] {
        let error = store.store.with_replica::<()>(|_| Err(rusqlite::Error::SqliteFailure(Error::new(code), None).into())).unwrap_err();
        let message = CoreError::from(error).to_string();
        let corrupt = matches!(code, SQLITE_CORRUPT | SQLITE_NOTADB);
        assert_eq!(message.contains("backup of this Mac"), corrupt, "{message}");
        assert_eq!(message.contains("github.com/YosukeIida/ararat/issues"), corrupt);
        assert_eq!(message.contains("Don’t include your recovery phrase."), corrupt);
        assert!(!message.contains("tabs"));
    }
    assert_eq!(*mac.pins.lock().unwrap(), pin);
}

#[test]
fn unreadable_plan_and_mismatched_signing_key_keep_local_data() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace.sqlite");
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path.display().to_string(), mac.clone()).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    let version = || db.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)).unwrap();
    let before = version();
    let pin = mac.pins.lock().unwrap().clone();
    let bytes = mismatched_signing_key(fixture_credentials());
    assert_eq!(store.replica_damage(Some(bytes.clone())).unwrap(), None);
    expect_sync_guidance(store.replica_rotation_status(bytes).err().unwrap());
    *mac.recovery.lock().unwrap() = Some(vec![9]);
    expect_sync_guidance(store.retry_replica_recovery(mac.clone()).err().unwrap());
    assert_eq!(*mac.recovery.lock().unwrap(), Some(vec![9]));
    assert_eq!(*mac.pins.lock().unwrap(), pin);
    assert_eq!(version(), before);
}

fn interrupted_install(pinned: bool, pairing: bool) -> (tempfile::TempDir, PathBuf, Arc<Mac>, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let (source, _) = second(dir.path(), "source");
    let path = dir.path().join("target.sqlite");
    let mac = Arc::new(Mac::default());
    let target = open(&path, mac.clone());
    target.register_regular_profiles(vec!["Default".into()]).unwrap();
    mac.refuse_pin.store(!pinned, SeqCst);
    mac.interrupt_pin.store(pinned, SeqCst);
    ararat_core::sync::replica::install_archive_fixture(&target.store, &source.workspace.lock().unwrap()).unwrap_err();
    assert!(!mac.interrupt_pin.load(SeqCst));
    assert_eq!(mac.pins.lock().unwrap().is_some(), pinned);
    mac.refuse_pin.store(false, SeqCst);
    let device = target.pending_replica_installation().unwrap().unwrap();
    drop(target);

    if pairing {
        rusqlite::Connection::open(&path).unwrap().execute(
            "INSERT INTO sync_pair_anchor VALUES (zeroblob(16), ?1, zeroblob(1))", [&device],
        ).unwrap();
    }
    (dir, path, mac, device)
}

fn offline_install(pinned: bool, pairing: bool) {
    let (_dir, path, mac, device) = interrupted_install(pinned, pairing);
    let target = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, mac.clone()).unwrap();
    let view = target.snapshot("w".into());
    if pairing {
        assert!(view.spaces.is_empty());
        assert!(mac.pins.lock().unwrap().is_none());
        target.store.cancel_replica_pairing(device.try_into().unwrap()).unwrap();
        assert!(!target.replica_active());
        return;
    }
    assert_eq!(view.spaces.len(), 1);
    assert_eq!(view.spaces[0].id, "space-source");
    assert_eq!(view.spaces[0].today.len(), 1);
    target.create_tab("w".into(), "https://offline.test".into()).unwrap();
    drop(target);
    assert_eq!(open(&path, mac.clone()).snapshot("w".into()).spaces[0].today.len(), 2);
    assert!(mac.log.lock().unwrap().is_empty());
}

#[test]
#[ignore]
fn offline_creator_and_pairing_restart() {
    let (a, owner, dir, group, backup) = prepare_creator();
    let approval = group.replica_preview(backup.clone(), "{}".into(), owner.clone()).unwrap().approval;
    owner.interrupt_pin.store(true, SeqCst);
    group.install_replica(a.clone(), backup, approval, "{}".into(), owner.clone()).unwrap_err();
    drop(a);
    let (a, edit) = edit_after_restart(&dir.join("a.sqlite"), &owner, "https://example.test/0");
    let mut ka = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut ka);
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    other.interrupt_pin.store(true, SeqCst);
    install(&joined, &other).unwrap_err();
    let mut kb = joined.1.credential_bytes().unwrap();
    drop(joined);
    drop(b);
    let (b, next) = edit_after_restart(&dir.join("b.sqlite"), &other, "https://offline.test");
    assert!(tabs(&b).contains(&edit));
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    assert!(tabs(&a).contains(&next));
    split_test::same_contents(&a, &b);
}

fn edit_after_restart(path: &std::path::Path, mac: &Arc<Mac>, expected: &str) -> (Arc<WorkspaceStore>, String) {
    assert!(!mac.interrupt_pin.load(SeqCst));
    let requests = mac.log.lock().unwrap().len();
    let store = open(path, mac.clone());
    let view = store.snapshot("w".into());
    let home = view.spaces.iter().find(|s| s.title == "Home").unwrap();
    assert!(home.today.iter().any(|row| row.url.as_deref() == Some(expected)));
    store.show_space("w".into(), home.id.clone()).unwrap();
    let edit = store.create_tab("w".into(), "https://offline.test".into()).unwrap().selected_id.unwrap();
    assert_eq!(mac.log.lock().unwrap().len(), requests);
    (store, edit)
}

#[test]
#[ignore]
fn offline_phrase_restart() {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "b");
    stage_recovery(&b, &mac, &group, dir.join("backup-b").display().to_string(), vec![]).unwrap();
    mac.interrupt_pin.store(true, SeqCst);
    for _ in 0..20 {
        match b.advance_replica_recovery(None, mac.clone()) {
            Ok(SyncReplicaRecoveryStep::Pending) => (),
            Err(_) => break,
            _ => panic!("expected interrupted recovery"),
        }
    }
    drop(b);
    let (b, edit) = edit_after_restart(&dir.join("b.sqlite"), &mac, "https://example.test/0");
    let requests = mac.log.lock().unwrap().len();
    let mut kb = finish_phrase_install(&b, &mac);
    assert_eq!(mac.log.lock().unwrap().len(), requests);
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut group.credential_bytes().unwrap());
    assert!(tabs(&a).contains(&edit));
    split_test::same_contents(&a, &b);
}

#[test]
#[ignore]
fn offline_replacement_restart() {
    let (a, owner, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&joined, &other).unwrap();
    let mut kb = joined.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    drop(joined);
    drop(b);
    a.create_tab("w".into(), "https://new.test".into()).unwrap();
    let mut ka = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut ka);
    let path = dir.join("b.sqlite");
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    let review = copy.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    mac.interrupt_pin.store(true, SeqCst);
    copy.replace_replica_writer(kb.clone(), review.clone(), mac.clone()).unwrap_err();
    drop(copy);
    let (copy, edit) = edit_after_restart(&path, &mac, "https://new.test");
    let mut new = copy.replace_replica_writer(kb, review, mac.clone()).unwrap();
    settle_copy(&copy, &mac, &mut new);
    settle_copy(&a, &owner, &mut ka);
    assert!(tabs(&a).contains(&edit));
    split_test::same_contents(&a, &copy);
}

#[test]
#[ignore]
fn cancel_interrupted_install_then_pair_again() {
    let (a, mac, dir, group) = creator();
    for reopen in [false, true] {
        let name = if reopen { "reopened" } else { "live" };
        let (b, other) = second(&dir, name);
        let original = b.store.replica_local().unwrap();
        let joiner = admit(&a, &mac, &group, &b, &other, dir.join(format!("before-{name}")).display().to_string());
        other.refuse_pin.store(true, SeqCst);
        install(&joiner, &other).unwrap_err();
        other.refuse_pin.store(false, SeqCst);
        assert!(b.replica_active() && other.pins.lock().unwrap().is_none());
        let credentials = joiner.1.credential_bytes().unwrap();
        drop(joiner);
        let path = dir.join(format!("{name}.sqlite"));
        let b = if reopen { drop(b); open(&path, other.clone()) } else { b };
        assert!(b.replica_active());
        assert!(b.replica_notices().unwrap().restore.is_none());
        assert_eq!(b.pending_replica_installation().unwrap().unwrap(), sync_credential_device(credentials.clone()).unwrap());
        assert!(other.pins.lock().unwrap().is_none());
        b.create_tab("w".into(), format!("https://{name}.test/later")).unwrap();
        let before = b.store.replica_local().unwrap();
        b.cancel_replica_pairing(None, Some(credentials.clone())).unwrap();
        b.cancel_replica_pairing(None, Some(credentials)).unwrap();
        assert!(!b.replica_active());
        assert!(b.store.replica_local().unwrap() == before);
        {
            let db = rusqlite::Connection::open(&path).unwrap();
            for table in ["sync_replica", "sync_rows", "sync_pages", "sync_pace", "sync_local_key",
                "sync_outbox WHERE status='state'", "sync_pair_anchor"] {
                let count: i64 = db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap();
                assert_eq!(count, 0, "{table}");
            }
        }
        let b = if reopen { drop(b); open(&path, other.clone()) } else { b };
        assert!(!b.replica_active());
        for item in original.items.keys() { assert!(before.items.contains_key(item)); }
        let again = dir.join(format!("before-{name}-2")).display().to_string();
        let joiner = admit(&a, &mac, &group, &b, &other, again);
        install(&joiner, &other).unwrap();
        let keys = joiner.1.credential_bytes().unwrap();
        assert_eq!(b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap().pending, 0);
        let own = group.credential_bytes().unwrap();
        a.run_replica_sync(own, mac.clone(), false, false).unwrap();
        let (mut x, mut y) = (tabs(&a), tabs(&b));
        x.sort();
        y.sort();
        assert_eq!(x, y);
        assert!(other.pins.lock().unwrap().is_some());
        assert!(b.pending_replica_installation().unwrap().is_none());
        assert!(b.cancel_replica_pairing(None, Some(keys)).is_err());
        assert!(b.replica_active());
    }
}

#[test]
#[ignore]
fn joined_mac_acks_and_sponsors_after_collection() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    b.store.with_replica(|r| {
        assert!(r.review().is_none() && r.notices().is_empty() && r.accepted_contact().is_none());
        Ok(())
    }).unwrap();
    let paired = joiner.1.clone();
    b.run_replica_sync(paired.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
    let gone = archived(&a, "https://review.test/gone");
    a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    a.confirm_replica_clear_archive("w".into(), vec![crate::ClearArchiveItem { id: gone.clone(), label: String::new() }]).unwrap();
    a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    let floor = collection_floor(&mac, &group);
    assert!(poll(&a, &mac, &group));
    assert!(poll(&b, &other, &paired));
    assert!(!tabs(&b).contains(&gone));
    let now = wait_for_floor(floor + 1, || collection_floor(&mac, &group));
    advance(300_000);
    assert!(poll(&b, &other, &paired));
    let (c, third) = second(&dir, "c");
    let joiner = admit(&b, &other, &paired, &c, &third, dir.join("before-c").display().to_string());
    install(&joiner, &third).unwrap();
    let last = joiner.1.clone();
    c.run_replica_sync(last.credential_bytes().unwrap(), third.clone(), false, false).unwrap();
    for _ in 0..2 {
        advance(300_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
        b.run_replica_sync(paired.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
        assert!(poll(&a, &mac, &restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap()));
        assert!(poll(&b, &other, &paired));
        assert!(poll(&c, &third, &last));
    }
    let all = [&a, &b, &c].map(|w| { let mut t = tabs(w); t.sort(); t });
    assert_eq!(all[0], all[1]);
    assert_eq!(all[1], all[2]);
    wait_for_floor(now + 1, || collection_floor(&mac, &group));
}

#[test]
#[ignore]
fn joined_mac_sponsors_with_a_floor_before_its_chain() {
    let (a, mac, dir, group) = creator();
    let sync = |w: &WorkspaceStore, m: &Arc<Mac>, g: &SyncGroupAction| {
        advance(61_000);
        assert_eq!(
            w.run_replica_sync(g.credential_bytes().unwrap(), m.clone(), false, false)
                .unwrap()
                .pending,
            0
        );
    };
    let delete = |url: &str| {
        let id = archived(&a, url);
        sync(&a, &mac, &group);
        let item = crate::ClearArchiveItem { id: id.clone(), label: String::new() };
        a.confirm_replica_clear_archive("w".into(), vec![item]).unwrap();
        sync(&a, &mac, &group);
        id
    };
    let mut gone = vec![delete("https://review.test/before")];
    assert!(poll(&a, &mac, &group));
    gone.push(delete("https://review.test/after"));
    a.create_tab("w".into(), "https://review.test/kept".into()).unwrap();
    sync(&a, &mac, &group);

    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let pinned = |w: &WorkspaceStore, m: &Arc<Mac>, g: &Arc<SyncGroupAction>| {
        let platform = Platform(m.clone());
        let g = restore_replica_group(g.credential_bytes().unwrap(), m.clone()).unwrap();
        let client = g.client(&platform).unwrap();
        w.store
            .with_replica(|r| r.pairing_pin(&client, &g.epoch, &g.secrets.content))
            .unwrap()
            .0
    };
    install(&joiner, &other).unwrap();
    let paired = joiner.1.clone();
    let start = pinned(&b, &other, &paired).revision;
    assert!(poll(&b, &other, &paired));
    let mut previous = 0;
    let floor = wait_for_relay("two matching collection floors above 1", || {
        advance(61_000);
        assert!(matches!(
            b.run_replica_sync(paired.credential_bytes().unwrap(), other.clone(), true, false)
                .unwrap()
                .progress,
            SyncReplicaProgress::Current
        ));
        collection_floor(&other, &paired)
    }, |&now| {
        let stable = now > 1 && now == previous;
        previous = now;
        stable
    });
    assert!(floor > 1 && floor + 2 < start, "floor {floor}, start {start}");
    assert_eq!(pinned(&b, &other, &paired).floor, floor);

    let (c, third) = second(&dir, "c");
    let joiner = admit(&b, &other, &paired, &c, &third, dir.join("before-c").display().to_string());
    install(&joiner, &third).unwrap();
    let last = joiner.1.clone();
    a.create_tab("w".into(), "https://review.test/later".into()).unwrap();
    for _ in 0..3 {
        for (w, m, g) in [(&a, &mac, &group), (&b, &other, &paired), (&c, &third, &last)] {
            sync(w, m, g);
        }
    }
    let all = [&a, &b, &c].map(|w| {
        let mut ids = tabs(w);
        ids.sort();
        ids
    });
    assert_eq!(all[0], all[1]);
    assert_eq!(all[1], all[2]);
    assert!(gone.iter().all(|id| !all[2].contains(id)));
    wait_for_floor(start + 1, || {
        advance(61_000);
        let group = restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
        poll(&a, &mac, &group);
        poll(&b, &other, &paired);
        poll(&c, &third, &last);
        collection_floor(&third, &last)
    });
}


#[test]
#[ignore]
fn another_mac_joins_during_download() {
    let (a, mac, dir, group) = creator();
    for i in 0..200 {
        a.create_tab("w".into(), format!("https://many.test/{i}")).unwrap();
    }
    let sync = || {
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap()
    };
    for _ in 0..30 {
        let step = sync();
        if step.pending == 0 && matches!(step.progress, SyncReplicaProgress::Current) { break; }
    }
    let (b, other) = second(&dir, "b");
    let (_, joined, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    advance(61_000);
    let preview = || joined.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone());
    let mut pages = 0;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/page") { pages += 1; }
        pages == 3
    }));
    assert!(matches!(preview(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
    other.before.lock().unwrap().take();
    let (c, third) = second(&dir, "c");
    sync();
    let peer = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    advance(61_000);
    let error = preview().err().unwrap();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. }), "{error:?}");
    assert!(!b.replica_active());
    let offset = other.log.lock().unwrap().len();
    let refreshed = b.restore_replica_join(joined.credential_bytes().unwrap(), other.clone()).unwrap();
    install(&(b.clone(), refreshed.clone(), backup), &other).unwrap();
    assert!(other.log.lock().unwrap()[offset..].iter().all(|r| !r.2.ends_with("/base")));
    install(&peer, &third).unwrap();
    for _ in 0..3 {
        sync();
        for (w, m, g) in [(&b, &other, &refreshed), (&c, &third, &peer.1)] {
            advance(61_000);
            w.run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true, false).unwrap();
        }
    }
    let sorted = |w: &WorkspaceStore| { let mut ids = tabs(w); ids.sort(); ids };
    assert_eq!(sorted(&a), sorted(&b));
    assert_eq!(sorted(&a), sorted(&c));
}

#[test]
#[ignore]
fn roster_change_reuses_join_base() {
    let (a, mac, dir, group) = creator();
    switch_epoch(&a, &mac, &group);
    let sync = |keys| a.run_replica_sync(keys, mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = sync(group.credential_bytes().unwrap()).progress else { panic!() };
    sync(credentials.clone());
    let group = restore_replica_group(credentials, mac.clone()).unwrap();
    let (b, other) = second(&dir, "b");
    let (_, joined, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let preview = || joined.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone());
    let choices = map_profile(&preview().unwrap());
    let approved = joined.join_replica_preview(b.clone(), backup.clone(), choices.clone(), other.clone()).unwrap();
    let (c, third) = second(&dir, "c");
    advance(61_000);
    let _peer = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    let result = joined.install_replica(b.clone(), backup.clone(), approved.approval, choices, other.clone());
    assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. })));
    let bases = || other.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/base")).count();
    let before = bases();
    assert!(before > 0);
    let refreshed = b.restore_replica_join(joined.credential_bytes().unwrap(), other.clone()).unwrap();
    refreshed.join_replica_preview(b.clone(), backup, "{}".into(), other.clone()).unwrap();
    assert_eq!(bases(), before);
}

#[test]
#[ignore]
fn join_rejects_stale_approval() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let (_, joined, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let preview = |answers| joined.join_replica_preview(b.clone(), backup.clone(), answers, other.clone()).unwrap();
    let choices = map_profile(&preview("{}".into()));
    for scenario in ["restart", "floor", "proof", "local"] {
        advance(61_000);
        let approved = preview(choices.clone());
        assert!(approved.readiness);
        let mut action = joined.clone();
        match scenario {
            "restart" => action = restore_replica_group(joined.credential_bytes().unwrap(), other.clone()).unwrap(),
            "floor" => { other.boundary.lock().unwrap().replace(array([uint(999999), Value::Null])); }
            "proof" => {
                a.rename_profile("w".into(), "Default".into(), "New".into()).unwrap();
                assert_eq!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap().pending, 0);
                let platform = Platform(mac.clone());
                let client = group.client(&platform).unwrap();
                let key = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
                let request = encode(&array([uint(1), uint(1), Value::Bool(false)]));
                let response = client.state_request(1, &key, client.time().unwrap(), "page", request).unwrap();
                let mut page = decode(&response.body, 2 * LOG_LIMIT).unwrap();
                page.as_array_mut().unwrap()[1] = array([]);
                other.old_page.lock().unwrap().replace(encode(&page));
            }
            _ => { b.create_tab("w".into(), "https://local.test/new".into()).unwrap(); }
        }
        let before = b.store.replica_local().unwrap();
        let result = action.install_replica(b.clone(), backup.clone(), approved.approval, choices.clone(), other.clone());
        assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. })), "{scenario}: {result:?}");
        assert!(b.store.replica_local().unwrap() == before);
        assert!(!b.replica_active() && other.pins.lock().unwrap().is_none());
    }
}

#[test]
#[ignore]
fn approved_join_survives_continuous_edits() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let (_, joined, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let owner = group.credential_bytes().unwrap();
    let peer = joined.credential_bytes().unwrap();
    let floor = collection_floor(&mac, &group);
    let preview = |choices| joined.join_replica_preview(b.clone(), backup.clone(), choices, other.clone()).unwrap();
    let first = preview("{}".into());
    let choices = map_profile(&first);
    let initial = tabs(&a);
    let gone = initial[0].clone();
    let log = other.log.lock().unwrap().len();
    advance(61_000);
    for second in 1..=180 {
        advance(1000);
        if second == 2 {
            a.archive_item("w".into(), gone.clone()).unwrap();
            a.delete_archive_item("w".into(), gone.clone()).unwrap();
        }
        a.rename_profile("w".into(), "Default".into(), format!("Edit {second}")).unwrap();
        if second % 15 == 0 {
            match a.run_replica_sync(owner.clone(), mac.clone(), true, true) {
                Ok(cycle) => eprintln!("second={second} pending={}", cycle.pending),
                Err(CoreError::Sync {kind: crate::SyncFailureKind::RelayBusy {..}, ..}) => continue,
                Err(e) => panic!("{e:?}"),
            }
        }
    }
    let approved = preview(choices.clone());
    assert!(approved.readiness);
    assert_eq!(other.log.lock().unwrap().len(), log);
    other.throttle.lock().unwrap().replace(("page", SyncHttpResponse {
        status: 429, retry_after: Some(60), body: encode(&array([uint(429),uint(60)])),
    }));
    let install = || joined.install_replica(b.clone(), backup.clone(), approved.approval.clone(), choices.clone(), other.clone());
    assert!(matches!(install(), Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { .. }, .. })));
    assert!(!b.replica_active());
    for second in 181..=241 {
        advance(1000);
        a.rename_profile("w".into(), "Default".into(), format!("Edit {second}")).unwrap();
    }
    assert_eq!(collection_floor(&mac, &group), floor);
    install().unwrap();
    assert!(tabs(&b).contains(&gone));
    for _ in 0..24 {
        advance(61_000);
        assert_eq!(collection_floor(&mac, &group), floor);
        match a.run_replica_sync(owner.clone(), mac.clone(), true, true) {
            Ok(cycle) if cycle.pending == 0 => break,
            Ok(_) | Err(CoreError::Sync {kind: crate::SyncFailureKind::RelayBusy {..}, ..}) => {}
            Err(e) => panic!("{e:?}"),
        }
    }
    assert_eq!(a.replica_pending().unwrap().edits, 0);
    advance(61_000);
    let platform = Platform(other.clone());
    let client = joined.client(&platform).unwrap();
    let pin = b.store.with_replica(|r| r.pairing_pin(&client, &joined.epoch, &joined.secrets.content)).unwrap().0;
    let ack = Arc::new(AtomicU64::new(0));
    let posted = ack.clone();
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if url.ends_with("/ack") && status == 200 && body != encode(&Value::Null) {
            let raw = decode(body, LOG_LIMIT).unwrap();
            let revision = raw.as_array().unwrap()[0].as_array().unwrap()[2].as_integer().unwrap();
            posted.store(u64::try_from(revision).unwrap(), SeqCst);
        }
    }));
    drop(b);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let offset = other.log.lock().unwrap().len();
    b.run_replica_sync(peer.clone(), other.clone(), false, false).unwrap();
    assert_eq!(ack.load(SeqCst), pin.revision);
    let trail = other.log.lock().unwrap()[offset..].to_vec();
    let read = trail.iter().position(|r| r.2.ends_with("/page")).unwrap();
    assert!(trail[..read].iter().all(|r| !r.2.ends_with("/commit") && !r.2.ends_with("/slot")));
    a.run_replica_sync(owner, mac.clone(), false, false).unwrap();
    assert!(!tabs(&b).contains(&gone));
    assert!(b.store.replica_local().unwrap().profile_names.values().any(|p| p.name == "Edit 241"));
    let mut left = tabs(&a);
    let mut right = tabs(&b);
    left.sort();
    right.sort();
    assert_eq!(left, right);
}

#[test]
#[ignore]
fn phrase_join_keeps_syncing_after_a_hidden_tombstone() {
    let (a, mac, dir, group) = creator();
    let owner = group.credential_bytes().unwrap();
    let gone = archived(&a, "https://review.test/hidden-join");
    a.run_replica_sync(owner.clone(), mac.clone(), false, false).unwrap();
    a.confirm_replica_clear_archive("w".into(), vec![crate::ClearArchiveItem { id: gone.clone(), label: String::new() }]).unwrap();
    assert_eq!(a.run_replica_sync(owner.clone(), mac.clone(), false, false).unwrap().pending, 0);
    assert!(!tabs(&a).contains(&gone));

    let (b, other) = second(&dir, "b");
    let backup = dir.join("before-b").display().to_string();
    other.hide_deletions_persistent.store(u64::MAX, SeqCst);
    stage_recovery(&b, &other, &group, backup, vec![]).unwrap();
    let hidden_before_install = other.hidden_deletions.load(SeqCst);
    let keys = finish_phrase_install(&b, &other);
    assert!(hidden_before_install > 0);
    assert!(other.hidden_deletions.load(SeqCst) > hidden_before_install);
    assert!(b.replica_active());
    assert!(!tabs(&b).contains(&gone));

    advance(61_000);
    let before_a = tabs(&a);
    a.create_tab("w".into(), "https://review.test/after-join".into()).unwrap();
    let a_added = tabs(&a).into_iter().find(|id| !before_a.contains(id)).unwrap();
    let cycle = a.run_replica_sync(owner.clone(), mac.clone(), false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));

    advance(61_000);
    let cycle = b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    assert!(cycle.installed);
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(tabs(&b).contains(&a_added));

    advance(61_000);
    let before_b = tabs(&b);
    b.create_tab("w".into(), "https://review.test/from-b".into()).unwrap();
    let b_added = tabs(&b).into_iter().find(|id| !before_b.contains(id)).unwrap();
    let cycle = b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));

    other.hide_deletions_persistent.store(0, SeqCst);
    advance(61_000);
    let before_a = tabs(&a);
    a.create_tab("w".into(), "https://review.test/after-hiding".into()).unwrap();
    let later_a = tabs(&a).into_iter().find(|id| !before_a.contains(id)).unwrap();
    let cycle = a.run_replica_sync(owner.clone(), mac.clone(), false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(tabs(&a).contains(&b_added));

    advance(61_000);
    let cycle = b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    assert!(cycle.installed);
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(tabs(&b).contains(&later_a));

    advance(61_000);
    let before_b = tabs(&b);
    b.create_tab("w".into(), "https://review.test/from-b-after".into()).unwrap();
    let later_b = tabs(&b).into_iter().find(|id| !before_b.contains(id)).unwrap();
    let cycle = b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));

    advance(61_000);
    let cycle = a.run_replica_sync(owner, mac, false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(tabs(&a).contains(&later_b));
    let mut left = tabs(&a);
    let mut right = tabs(&b);
    left.sort();
    right.sort();
    assert_eq!(left, right);
    assert!(!left.contains(&gone));
}

#[test]
#[ignore]
fn relay_hides_a_deletion_behind_a_false_boundary() {
    let (a, mac, dir, group) = creator();
    let gone = archived(&a, "https://review.test/hidden");
    let keys = group.credential_bytes().unwrap();
    a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    a.confirm_replica_clear_archive("w".into(), vec![crate::ClearArchiveItem { id: gone, label: String::new() }]).unwrap();
    assert_eq!(a.run_replica_sync(keys, mac.clone(), false, false).unwrap().pending, 0);
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let response = client.state_request(1, &read, client.time().unwrap(), "page", encode(&array([uint(1), uint(1), Value::Bool(false)]))).unwrap();
    let page = decode(&response.body, 2 * LOG_LIMIT).unwrap();
    let head = page.as_array().unwrap()[0].clone();
    let revision = head.as_array().unwrap()[0].as_array().unwrap()[1].clone();
    let (b, other) = second(&dir, "b");
    let (b, paired, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    advance(61_000);
    other.boundary.lock().unwrap().replace(array([revision.clone(), head]));
    other.hide_deletions.store(u64::try_from(revision.as_integer().unwrap()).unwrap(), SeqCst);
    let error = paired.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone()).err().expect("hidden deletion was accepted");
    assert!(matches!(&error, CoreError::Store { message } if message == "Invalid pinned deletion evidence"), "{error:?}");
    assert_eq!(other.hide_deletions.load(SeqCst), 0);
    paired.join_replica_preview(b, backup, "{}".into(), other).unwrap();
}

#[test]
#[ignore]
fn large_arc_import() {
    let n = std::env::var("ARARAT_IMPORT_TABS").map_or(700, |s| s.parse::<usize>().unwrap());
    let parent = n == 500 && std::env::var_os("ARARAT_PARENT").is_some();
    large_import(n, parent);
}

#[test]
#[ignore]
fn held_parent_deleted() {
    large_import(500, true);
}

fn large_import(n: usize, parent: bool) {
    use serde_json::json;
    let drain = |w: &WorkspaceStore, m: &Arc<Mac>, g: &SyncGroupAction| {
        for _ in 0..50 {
            let cycle = w
                .run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true, false)
                .unwrap();
            match cycle.progress {
                SyncReplicaProgress::Current => return,
                SyncReplicaProgress::Wait {
                    retry_at_seconds, ..
                } => NOW.store((retry_at_seconds + 1) * 1000, SeqCst),
                _ => panic!("unexpected base change"),
            }
        }
        panic!("queue did not drain");
    };
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/matrix-seed.json")).unwrap();
    let items = data["sidebar"]["containers"][1]["items"]
        .as_array_mut()
        .unwrap();
    items[5]["childrenIds"] = json!(["folder", "split"]);
    let extra = "x".repeat(std::env::var("ARARAT_EXTRA").map_or(0, |s| s.parse().unwrap()));
    let ids = (0..n).map(|i| format!("tab-{i:05}")).collect::<Vec<_>>();
    items.extend([json!("folder"),json!({"id":"folder","parentID":"pin-named","childrenIds":ids[2..],"title":"Docs","data":{"list":{}}}),
                  json!("split"),json!({"id":"split","parentID":"pin-named","childrenIds":ids[..2],"data":{"splitView":{"layoutOrientation":"horizontal","itemWidthFactors":[ids[0],0.3,ids[1],0.7]}}})]);
    for (i, id) in ids.iter().enumerate() {
        items.extend([json!(id), json!({"id":id,"parentID":if i<2 {"split"} else {"folder"},"childrenIds":[],
            "data":{"tab":{"savedURL":format!("https://example.com/articles/{id}{extra}"),"savedTitle":format!("Article number {id}{extra}")}}})]);
    }
    if parent {
        items[9]["childrenIds"][118] = json!("nested");
        items[13 + 2 * 120]["parentID"] = json!("nested");
        items.extend([json!("nested"),json!({"id":"nested","parentID":"folder","childrenIds":[ids[120]],"title":"Nested","data":{"list":{}}})]);
    }
    let joining = std::env::var_os("ARARAT_JOIN").is_some();
    if joining {
        let mut single = data.clone();
        single["sidebar"]["containers"][1]["spaces"][3]["profile"] = json!({"default":true});
        b.import_arc_sidebar("w".into(), single.to_string(), None, None, None, None, None)
            .unwrap();
    }
    let peer = admit(
        &a,
        &mac,
        &group,
        &b,
        &other,
        dir.join("before-b").display().to_string(),
    );
    install(&peer, &other).unwrap();
    if joining {
        assert_eq!(b.store.with_replica(|r| Ok(r.pending())).unwrap(), 1);
    }
    drain(&b, &other, &peer.1);
    drain(&a, &mac, &group);
    if joining {
        let received = a.store.replica_local().unwrap();
        assert_eq!(received.children("folder").len(), n - 2);
        assert_eq!(received.children("split").len(), 2);
        received.check_tree().unwrap();
        return;
    }
    let sizes = Arc::new(Mutex::new(Vec::new()));
    let log = sizes.clone();
    let sender = Arc::downgrade(&mac);
    mac.hook
        .lock()
        .unwrap()
        .replace(Box::new(move |_, url, body, status| {
            if url.ends_with("/commit") && status == 200 {
                if n == 500 && log.lock().unwrap().is_empty() {
                    sender
                        .upgrade()
                        .unwrap()
                        .refusal
                        .lock()
                        .unwrap()
                        .replace(uint(60));
                }
                let request = decode(body, LOG_LIMIT).unwrap();
                log.lock().unwrap().push((
                    body.len(),
                    request.as_array().unwrap()[1].as_array().unwrap().len(),
                ));
            }
        }));
    a.import_arc_sidebar("w".into(), data.to_string(), None, None, None, None, None)
        .unwrap();
    a.store.flush().unwrap();
    let source = a.store.replica_local().unwrap();
    assert!(ids.iter().all(|id| source.items.contains_key(id)));
    advance(61_000);
    let a = if n == 700 {
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false)
                .is_err()
        );
        assert!(mac.lose_reply.lock().unwrap().is_none());
        drop(a);
        drain(&b, &other, &peer.1);
        let partial = b.store.replica_local().unwrap();
        partial.check_tree().unwrap();
        assert!(partial.children("folder").len() < n - 2);
        assert_eq!(
            partial.children("split").len(),
            if partial.items.contains_key("split") {
                2
            } else {
                0
            }
        );
        b.rename_space("w".into(), "space-b".into(), "Concurrent".into())
            .unwrap();
        drain(&b, &other, &peer.1);
        let a = open(&dir.join("a.sqlite"), mac.clone());
        assert_eq!(a.store.with_replica(|r| Ok(r.pending())).unwrap(), 1);
        a
    } else if n == 500 {
        let result = a
            .run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false)
            .unwrap();
        let SyncReplicaProgress::Wait {
            retry_at_seconds, ..
        } = result.progress
        else {
            panic!("expected 507")
        };
        assert_eq!(result.pending, 1);
        assert!(mac.refusal.lock().unwrap().is_none());
        drop(a);
        NOW.store((retry_at_seconds + 1) * 1000, SeqCst);
        open(&dir.join("a.sqlite"), mac.clone())
    } else {
        a
    };
    drain(&a, &mac, &group);
    eprintln!("tabs={n} commits={:?}", sizes.lock().unwrap());
    drain(&b, &other, &peer.1);
    let left = a.store.replica_local().unwrap();
    let right = b.store.replica_local().unwrap();
    for parent in ["pin-named", "folder", "split"] {
        let children = |w: &ararat_core::model::Workspace| {
            w.children(parent)
                .iter()
                .map(|v| v.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(children(&left), children(&right));
    }
    assert_eq!(right.children("folder").len(), n - 2);
    assert_eq!(right.children("split").len(), 2);
    assert_eq!(
        right
            .spaces
            .iter()
            .find(|s| s.id == "named")
            .unwrap()
            .pinned,
        "pin-named"
    );
    if n == 500 {
        assert_eq!(sizes.lock().unwrap().len(), 2);
    }
    if n == 700 {
        assert!(left.spaces.iter().any(|s| s.title == "Concurrent"));
        assert_eq!(sizes.lock().unwrap().len(), 2);
    }
    if std::env::var_os("ARARAT_MOVE_FOLDER").is_some() || n > 700 {
        let items = data["sidebar"]["containers"][1]["items"]
            .as_array_mut()
            .unwrap();
        items[1]["childrenIds"] = json!(["folder"]);
        items[5]["childrenIds"] = json!(["split"]);
        items[9]["parentID"] = json!("pin-default");
        let result = a
            .import_arc_sidebar("w".into(), data.to_string(), None, None, None, None, None)
            .unwrap();
        eprintln!("folder {n} {:?}", result.workspace_refusal);
        if let Some(reason) = result.workspace_refusal {
            assert!(reason.contains("too large"));
            assert!(n >= 393 || !extra.is_empty());
        } else {
            sizes.lock().unwrap().clear();
            advance(61_000);
            drain(&a, &mac, &group);
            assert_eq!(a.store.with_replica(|r| Ok(r.pending())).unwrap(), 0);
            drain(&b, &other, &peer.1);
            assert_eq!(
                b.store.replica_local().unwrap().items["folder"]
                    .membership
                    .parent
                    .as_deref(),
                Some("pin-default")
            );
            eprintln!("folder commits={:?}", sizes.lock().unwrap());
        }
        return;
    }
    let mut moved = left.clone();
    moved
        .spaces
        .iter_mut()
        .find(|s| s.id == "named")
        .unwrap()
        .profile = ararat_core::model::Profile::Default;
    for id in ids.iter().map(String::as_str).chain(["folder", "split"]) {
        moved.items.get_mut(id).unwrap().profile_id = left.logical_profile_id("Default");
    }
    if parent {
        moved.items.get_mut("nested").unwrap().profile_id = left.logical_profile_id("Default");
    }
    a.store
        .with_replica(|r| r.queue_workspace(&left, &moved))
        .unwrap();
    sizes.lock().unwrap().clear();
    advance(61_000);
    drain(&a, &mac, &group);
    eprintln!("move tabs={n} commits={:?}", sizes.lock().unwrap());
    if n >= 500 {
        use ararat_core::sync::replica::Limit;
        let status = || a.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status().limit, Some(Limit::Oversized));
        assert!(sizes.lock().unwrap().is_empty());
        a.rename_folder("w".into(), "folder".into(), "Waiting".into())
            .unwrap();
        a.rename_space("w".into(), "default".into(), "Ready".into())
            .unwrap();
        b.rename_space("w".into(), "space-b".into(), "Remote".into())
            .unwrap();
        drain(&b, &other, &peer.1);
        drain(&a, &mac, &group);
        drain(&b, &other, &peer.1);
        assert_eq!(status().limit, Some(Limit::Oversized));
        let remote = b.store.replica_local().unwrap();
        assert_eq!(remote.items["folder"].title, left.items["folder"].title);
        assert!(remote.spaces.iter().any(|s| s.title == "Ready"));
        assert!(
            a.store
                .replica_local()
                .unwrap()
                .spaces
                .iter()
                .any(|s| s.title == "Remote")
        );
        if n == 500 {
            let revision = Arc::new(AtomicU64::new(0));
            let seen = revision.clone();
            other
                .hook
                .lock()
                .unwrap()
                .replace(Box::new(move |_, url, body, status| {
                    if url.ends_with("/commit") && status == 200 {
                        let request = decode(body, LOG_LIMIT).unwrap();
                        let mut ticket = &request;
                        for _ in 0..4 {
                            ticket = &ticket.as_array().unwrap()[0];
                        }
                        seen.store(
                            u64::try_from(ticket.as_array().unwrap()[5].as_integer().unwrap())
                                .unwrap(),
                            SeqCst,
                        );
                    }
                }));
            let mut reduced = remote.clone();
            reduced.items.remove(&ids[2]);
            if parent {
                reduced.items.remove("nested");
            }
            b.store
                .with_replica(|r| r.queue_workspace(&remote, &reduced))
                .unwrap();
            advance(61_000);
            drain(&b, &other, &peer.1);
            let deletion = revision.load(SeqCst);
            assert!(deletion > 0);
            drop(a);
            let a = open(&dir.join("a.sqlite"), mac.clone());
            drain(&a, &mac, &group);
            assert_eq!(
                a.store.with_replica(|r| r.send_status()).unwrap().limit,
                Some(Limit::Oversized)
            );
            drop(a);
            let a = open(&dir.join("a.sqlite"), mac.clone());
            advance(61_000);
            drain(&a, &mac, &group);
            drain(&b, &other, &peer.1);
            wait_for_floor(deletion, || {
                advance(5000);
                collection_floor(&mac, &group)
            });
            assert!(collection_floor(&mac, &group) >= deletion);
            let mut smaller = moved.clone();
            for id in &ids[2..120] {
                smaller.items.remove(id);
            }
            a.store
                .with_replica(|r| r.queue_workspace(&moved, &smaller))
                .unwrap();
            advance(61_000);
            drain(&a, &mac, &group);
            drain(&b, &other, &peer.1);
            assert_eq!(a.store.with_replica(|r| Ok(r.pending())).unwrap(), 0);
            for w in [a, b] {
                let view = w.store.replica_local().unwrap();
                assert!(!view.items.contains_key(&ids[2]));
                if parent {
                    assert!(!view.items.contains_key("nested"));
                    assert!(view.items.contains_key(&ids[120]));
                    assert_ne!(
                        view.items[&ids[120]].membership.parent.as_deref(),
                        Some("nested")
                    );
                } else {
                    assert_eq!(view.children("folder").len(), n - 120);
                }
                assert_eq!(view.items["folder"].title.as_deref(), Some("Waiting"));
            }
            return;
        }
        a.store
            .with_replica(|r| r.queue_workspace(&moved, &left))
            .unwrap();
        drain(&a, &mac, &group);
        assert_eq!(status().pending.edits, 0);
        assert_eq!(status().limit, None);
        drain(&b, &other, &peer.1);
        assert_eq!(
            b.store.replica_local().unwrap().items["folder"]
                .title
                .as_deref(),
            Some("Waiting")
        );
    }
}

#[path = "first_upload_test.rs"]
mod first_upload_test;

#[path = "split_test.rs"]
mod split_test;

#[path = "kept_profile_test.rs"]
mod kept_profile_test;

#[path = "second_restore_test.rs"]
mod second_restore_test;

#[test]
#[ignore]
fn one_report_per_poll_across_admissions() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    let keys = joiner.1.credential_bytes().unwrap();
    let own = group.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    for (index, at) in ["", "/page", "/ack", "/slot", "/commit"].into_iter().enumerate() {
        advance(300_000);
        let (c, third) = second(&dir, &format!("p{index}"));
        c.initial_sync_backup(dir.join(format!("before-p{index}")).display().to_string()).unwrap();
        let sponsor = restore_replica_group(keys.clone(), other.clone()).unwrap();
        let (channel, proof, _device, _id) = pair_offer(&b, &other, &sponsor, &c, &third);
        a.create_tab("w".into(), format!("https://poll.test/{index}")).unwrap();
        let mut job = Some((channel, proof, sponsor, b.clone(), other.clone()));
        if at.is_empty() {
            let (channel, proof, sponsor, b, other) = job.take().unwrap();
            channel.admit_replica(b, proof, sponsor, other).unwrap();
        } else {
            let mut remaining = if at == "/ack" { 2 } else { 1 };
            *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
                if url.ends_with(at) && remaining > 0 { remaining -= 1; }
                if remaining == 0 && let Some((channel, proof, sponsor, b, other)) = job.take() {
                    channel.admit_replica(b, proof, sponsor, other).unwrap();
                }
            }));
        }
        let (posts, start) = (mac.ack_posts.load(SeqCst), mac.log.lock().unwrap().len());
        let cycle = a.run_replica_sync(own.clone(), mac.clone(), true, false).unwrap();
        mac.hook.lock().unwrap().take();
        let trail: Vec<_> = mac.log.lock().unwrap()[start..].iter().map(|r| format!("{} {}", r.2.rsplit('/').next().unwrap(), r.3)).collect();
        assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
        assert_eq!((cycle.pending, cycle.devices.len()), (0, index + 3));
        assert!(trail.iter().any(|t| t.starts_with("bootstrap")));
        assert_eq!(mac.ack_posts.load(SeqCst) - posts, 1, "{at}");
        b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    }
}

#[derive(Default)]
struct ClockMac {
    relay: Arc<crate::SyncRelayClock>,
    reading: Mutex<Option<SyncClockReading>>,
    requests: Mutex<Vec<SyncHttpRequest>>,
    status: AtomicU64,
    text: std::sync::atomic::AtomicBool,
    fail_time: std::sync::atomic::AtomicBool,
}

impl SyncPlatform for ClockMac {
    fn recovery_read(&self) -> Result<Option<Vec<u8>>, CoreError> { unreachable!() }
    fn recovery_save(&self, _: Option<Vec<u8>>, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
    fn recovery_install(&self, _: Vec<u8>, _: Vec<u8>, _: String) -> Result<(), CoreError> { unreachable!() }
    fn recovery_clear(&self, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
    fn relay_clock(&self) -> Arc<crate::SyncRelayClock> { self.relay.clone() }
    fn allocate_profiles(&self, _: u64, _: Vec<String>, _: Vec<String>) -> Result<Vec<String>, CoreError> { unreachable!() }
    fn remove_legacy_sync(&self, _: Option<String>) -> bool { unreachable!() }
    fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> { unreachable!() }
    fn pin_advance(&self, _: Option<Vec<u8>>, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
    fn clock(&self) -> Option<SyncClockReading> {
        self.reading.lock().unwrap().as_ref().map(|r| SyncClockReading {
            boot: r.boot.clone(), monotonic_millis: r.monotonic_millis,
        })
    }
    fn request(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> {
        let time = request.url.ends_with("/time");
        let mut requests = self.requests.lock().unwrap();
        requests.push(request);
        if time && self.fail_time.load(SeqCst) {
            return Ok(SyncHttpResponse { status: 401, body: vec![], retry_after: None });
        }
        if self.text.load(SeqCst) {
            return Ok(SyncHttpResponse { status: 401, body: b"Unauthorized".to_vec(), retry_after: None });
        }
        Ok(SyncHttpResponse {
            retry_after: None,
            status: if time { 200 } else { self.status.load(SeqCst) as u16 },
            body: if time { encode(&array([uint(1000 + requests.len() as u64), bytes(GENERATION)])) } else { vec![] },
        })
    }
}

#[test]
fn relay_sample_across_clients() {
    let mac = Arc::new(ClockMac::default());
    let platform = Platform(mac.clone());
    let client = |origin, generation| Client::new(&platform, origin, [1; 16], generation, Zeroizing::new([2; 32])).unwrap();
    let origin = "https://clock.test";
    let time = || client(origin, GENERATION).time().unwrap();
    let set = |boot: &str, monotonic_millis| {
        *mac.reading.lock().unwrap() = Some(SyncClockReading { boot: boot.into(), monotonic_millis });
    };
    set("a", 1000);
    assert_eq!(time(), 1001);
    set("a", 301000);
    assert_eq!(time(), 1301);
    set("a", 301001);
    assert_eq!(time(), 1002);
    set("b", 301002);
    assert_eq!(time(), 1003);
    set("b", 301001);
    assert_eq!(time(), 1004);
    assert!(client(origin, [9; 16]).time().is_err());
    assert_eq!(client("https://other.test", GENERATION).time().unwrap(), 1006);
    assert_eq!(time(), 1004);
    mac.reading.lock().unwrap().take();
    assert_eq!(time(), 1007);
    assert_eq!(time(), 1008);
}

#[test]
fn relay_sample_retries_unauthorized_commit_once() {
    let mac = Arc::new(ClockMac::default());
    *mac.reading.lock().unwrap() = Some(SyncClockReading { boot: "a".into(), monotonic_millis: 1 });
    let platform = Platform(mac.clone());
    let client = Client::new(&platform, "https://retry.test", [1; 16], GENERATION, Zeroizing::new([2; 32])).unwrap();
    let seconds = client.time().unwrap();
    mac.status.store(401, SeqCst);
    let reply = client.state_request(1, &[3; 32], seconds, "commit", vec![4, 5]).unwrap();
    assert_eq!(reply.status, 401);
    let log = mac.requests.lock().unwrap();
    assert_eq!(log.len(), 4);
    assert!(log[2].url.ends_with("/time"));
    assert_eq!(log[1].url, log[3].url);
    assert_eq!(log[1].body, log[3].body);
    assert_eq!(log[1].headers["Ararat-Auth-Time"], "1001");
    assert_eq!(log[3].headers["Ararat-Auth-Time"], "1003");
    for name in ["Ararat-Auth-Nonce", "Ararat-Auth-Device-Proof", "Ararat-Auth-Epoch-Proof"] {
        assert_ne!(log[1].headers[name], log[3].headers[name]);
    }
}

#[test]
#[ignore]
fn busy_relay_resumes_each_request() {
    let mut failures = Vec::new();
    let (store, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    for route in ["time", "bootstrap", "page", "inspect", "ack", "slot", "commit", "limits"] {
        if route == "time" { advance(301_000); }
        if route == "limits" { store.schedule_replica(keys.clone(), mac.clone(), true).unwrap(); }
        if matches!(route, "slot" | "commit") {
            store.create_tab("w".into(), "https://busy.test/".into()).unwrap();
        }
        let sync = || store.run_replica_sync(keys.clone(), mac.clone(), matches!(route, "ack" | "inspect"), false);
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse {
            status: 429, retry_after: Some(60), body: b"<html>busy</html>".to_vec(),
        }));
        let first = sync();
        assert!(mac.throttle.lock().unwrap().is_none(), "{route}");
        let result = match &first {
            Ok(cycle) if matches!(cycle.progress, SyncReplicaProgress::Wait { .. }) => "wait".to_owned(),
            Ok(_) => "continued".to_owned(),
            Err(error) => format!("{error:?}"),
        };
        let count = || mac.log.lock().unwrap().len();
        let before = count();
        advance(59_999);
        assert!(group.create_invitation(mac.clone()).is_err());
        assert!(restore_replica_group(keys.clone(), mac.clone()).is_err());
        let _ = sync();
        let early = count() - before;
        advance(1);
        let recovered = sync();
        let current = recovered.as_ref().is_ok_and(|cycle| matches!(cycle.progress, SyncReplicaProgress::Current) && cycle.pending == 0);
        eprintln!("{route} {result}, early={early}, current={current}");
        if early != 0 || !current || !matches!(first, Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(60) }, .. })) {
            failures.push(route);
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
#[ignore]
fn foreground_clock_requests() {
    let (store, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    mac.log.lock().unwrap().clear();
    for tick in 0..20 {
        advance(15_000);
        store.run_replica_sync(keys.clone(), mac.clone(), tick == 0, false).unwrap();
    }
    let log = mac.log.lock().unwrap();
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/page")).count(), 20);
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/ack")).count(), 2);
    assert_eq!(log.len(), 23);
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/time")).count(), 1);
    drop(log);
    mac.log.lock().unwrap().clear();
    advance(15_001);
    store.run_replica_sync(keys, mac.clone(), true, false).unwrap();
    let log = mac.log.lock().unwrap();
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/time")).count(), 1);
}

#[test]
#[ignore]
fn invitation_crosses_a_relay_second() {
    let (_, mac, _, group) = creator();
    let other = Arc::new(Mac::default());
    let device = SyncDeviceAction::generate().unwrap();
    advance(999 - NOW.load(SeqCst) % 1000);
    let now = device.pairing_seconds(group.deployment(), other.clone()).unwrap();
    advance(1);
    let invite = group.create_invitation(mac.clone()).unwrap();
    let id = invite.rendezvous;
    let r = device.reserve_invitation(group.deployment(), id.clone(), other.clone()).unwrap();
    assert_eq!(r.now, now + 1);
    assert_eq!(r.expires, r.now + 300);
    start_sync_pairing(id.clone(), invite.code.clone(), r.expires, r.now).unwrap();
    for expiry in [now - 1, now, now + 302] {
        assert!(start_sync_pairing(id.clone(), invite.code.clone(), expiry, now).is_err());
    }
    let expired = group.create_invitation(mac.clone()).unwrap();
    advance(300_000);
    let error = device.reserve_invitation(group.deployment(), expired.rendezvous, other)
        .err().expect("relay accepted an expired invitation");
    assert!(matches!(error, CoreError::Store { message } if message == "Relay returned HTTP 404"));
}

#[test]
fn unauthorized_refresh_is_scoped_to_one_valid_sample() {
    let mac = Arc::new(ClockMac::default());
    let platform = Platform(mac.clone());
    let client = Client::new(&platform, "https://clock.test", [1; 16], GENERATION, Zeroizing::new([2; 32])).unwrap();
    let set = |ms| *mac.reading.lock().unwrap() = Some(SyncClockReading { boot: "a".into(), monotonic_millis: ms });
    let count = || mac.requests.lock().unwrap().iter().filter(|r| r.url.ends_with("/time")).count();
    let send = || client.state_request(1, &[3; 32], 1000, "page", vec![]);
    set(0);
    mac.status.store(401, SeqCst);
    assert_eq!(send().unwrap().status, 401);
    set(299_999);
    assert_eq!(send().unwrap().status, 401);
    assert_eq!(count(), 2);
    set(300_001);
    assert_eq!(send().unwrap().status, 401);
    assert_eq!(count(), 4);
    client.fresh_time().unwrap();
    mac.fail_time.store(true, SeqCst);
    assert_eq!(send().err().unwrap(), ararat_core::storage::StoreError::network());
    mac.fail_time.store(false, SeqCst);
    assert_eq!(send().unwrap().status, 401);
    assert_eq!(count(), 8);
}

#[test]
fn text_unauthorized_is_a_network_failure() {
    let mac = Arc::new(ClockMac::default());
    mac.text.store(true, SeqCst);
    let platform = Platform(mac);
    let client = Client::new(&platform, "https://clock.test", [1; 16], GENERATION, Zeroizing::new([2; 32])).unwrap();
    assert_eq!(client.time().unwrap_err(), ararat_core::storage::StoreError::network());
}

fn waiting_for_sponsor(rounds: usize) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let backup = dir.join("before-b").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let (channel, proof, device, link) = pair_offer(&a, &mac, &group, &b, &other);
    let server = link.deployment;
    let finish = || device.finish_pairing(b.clone(), server.origin.clone(), server.generation.clone(),
        server.operator.clone(), link.rendezvous.clone(), other.clone());
    let start = other.log.lock().unwrap().len();
    for _ in 0..rounds {
        advance(5_000);
        assert!(finish().err().unwrap().to_string().ends_with("Relay returned HTTP 401"));
    }
    {
        let log = other.log.lock().unwrap();
        assert_eq!(log[start..].iter().filter(|r| r.2.contains("/bootstrap?")).count(), rounds + 1);
        assert_eq!(log[start..].iter().filter(|r| r.2.ends_with("/time")).count(), 1);
    }
    channel.admit_replica(a, proof, group, mac).unwrap();
    install(&(b.clone(), finish().unwrap(), backup), &other).unwrap();
    assert_eq!(other.log.lock().unwrap()[start..].iter().filter(|r| r.2.ends_with("/time")).count(), 2);
}

#[test]
#[ignore]
fn one_wait_for_sponsor() { waiting_for_sponsor(1); }

#[test]
#[ignore]
fn six_waits_for_sponsor() { waiting_for_sponsor(6); }

#[test]
#[ignore]
fn invitation_and_ticket_ahead_of_sample() {
    let (store, mac, _, group) = creator();
    let other = Arc::new(Mac::default());
    let device = SyncDeviceAction::generate().unwrap();
    device.pairing_seconds(group.deployment(), other.clone()).unwrap();
    advance(10_000);
    other.lag.store(2_500, SeqCst);
    let invite = group.create_invitation(mac.clone()).unwrap();
    let r = device.reserve_invitation(group.deployment(), invite.rendezvous.clone(), other).unwrap();
    assert_eq!(r.expires, r.now + 300);
    start_sync_pairing(invite.rendezvous, invite.code, r.expires, r.now).unwrap();
    mac.lag.store(2_500, SeqCst);
    store.create_tab("w".into(), "https://ticket.test".into()).unwrap();
    let start = mac.log.lock().unwrap().len();
    let cycle = store.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    assert_eq!(cycle.pending, 0);
    let log = mac.log.lock().unwrap();
    assert!(log[start..].windows(3).any(|w| w[0].2.ends_with("/slot") && w[1].2.ends_with("/time") && w[2].2.ends_with("/commit")));
}
#[test]
#[ignore]
fn scheduled_replica_receives_during_capacity_wait() {
    let (store, mac, _, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let schedule = |resumed| store.schedule_replica(keys.clone(), mac.clone(), resumed).unwrap();
    let sync = |periodic| store.run_replica_sync(keys.clone(), mac.clone(), periodic, false).unwrap();
    mac.log.lock().unwrap().clear();
    assert_eq!(schedule(true), None);
    assert_eq!(sync(false).pending, 0);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/limits")).count(), 1);
    store.create_tab("w".into(), "https://scheduled.test/".into()).unwrap();
    assert_eq!(schedule(false), Some(3));
    advance(3_000);
    assert!(matches!(schedule(true), Some(1 | 2)));
    advance(3_000);
    mac.refusal.lock().unwrap().replace(Value::Null);
    let cycle = sync(false);
    assert_eq!(cycle.pending, 1);
    assert!(matches!(cycle.limit, Some(SyncSendLimit::Capacity { .. })));
    advance(300_000);
    mac.log.lock().unwrap().clear();
    assert_eq!(store.run_replica_sync(keys.clone(), mac.clone(), false, true).unwrap().pending, 1);
    mac.log.lock().unwrap().clear();
    let waiting = sync(true);
    assert_eq!(waiting.pending, store.replica_pending().unwrap().edits);
    assert!(matches!(waiting.limit, Some(SyncSendLimit::Capacity { .. })));
    let log = mac.log.lock().unwrap();
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/page")).count(), 1);
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/ack")).count(), 2);
    assert!(!log.iter().any(|r| r.2.ends_with("/slot") || r.2.ends_with("/commit")));
}


#[test]
#[ignore]
fn bad_slot_after_an_ordinary_commit() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    let keys = joiner.1.credential_bytes().unwrap();
    let own = group.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    a.create_tab("w".into(), "https://a.test/".into()).unwrap();
    let (peer, theirs) = (b.clone(), other.clone());
    *mac.bad_slot.lock().unwrap() = Some(Box::new(move || {
        peer.create_tab("w".into(), "https://b.test/".into()).unwrap();
        peer.run_replica_sync(keys, theirs, false, false).unwrap();
    }));
    let cycle = a.run_replica_sync(own, mac, false, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.pending, 0);
}

fn bad_slot_with_admission(prior_admission: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    let keys = joiner.1.credential_bytes().unwrap();
    let own = group.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    advance(300_000);
    let offer = |name: &str| {
        let (c, third) = second(&dir, name);
        c.initial_sync_backup(dir.join(format!("before-{name}")).display().to_string()).unwrap();
        let sponsor = restore_replica_group(keys.clone(), other.clone()).unwrap();
        let (channel, proof, _, _) = pair_offer(&b, &other, &sponsor, &c, &third);
        (channel, proof, sponsor)
    };
    if prior_admission {
        let first = offer("c");
        first.0.admit_replica(b.clone(), first.1, first.2, other.clone()).unwrap();
        b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    }
    let next = offer("d");
    a.create_tab("w".into(), "https://a.test/".into()).unwrap();
    let (peer, theirs) = (b.clone(), other.clone());
    *mac.bad_slot.lock().unwrap() = Some(Box::new(move || {
        next.0.admit_replica(peer, next.1, next.2, theirs).unwrap();
    }));
    let cycle = a.run_replica_sync(own, mac.clone(), false, false).unwrap();
    assert!(mac.bad_slot.lock().unwrap().is_none());
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!((cycle.pending, cycle.devices.len()), (0, if prior_admission { 4 } else { 3 }));
}

#[test]
#[ignore]
fn bad_slot_during_admission() {
    bad_slot_with_admission(false)
}

#[test]
#[ignore]
fn bad_slot_during_second_admission() {
    bad_slot_with_admission(true)
}

#[test]
#[ignore]
fn scheduled_send_window() {
    let (store, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let run = || store.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    store.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    run();
    advance(61_000);
    let start = NOW.load(SeqCst) / 1000;
    for count in [1, 1, 3, 43] {
        for _ in 0..count {
            assert!(matches!(run().progress, SyncReplicaProgress::Current));
        }
        if count != 43 { advance(16_000); }
    }
    for i in 0..31 {
        store.create_tab("w".into(), format!("https://window.test/{i}")).unwrap();
    }
    assert_eq!(store.schedule_replica(keys.clone(), mac.clone(), false).unwrap(), Some(3));
    advance(3_000);
    let mut waits = Vec::new();
    for at in [51, 60, 76, 91, 92] {
        NOW.store((start + at) * 1000, SeqCst);
        mac.log.lock().unwrap().clear();
        let cycle = run();
        let log = mac.log.lock().unwrap();
        let actions: Vec<_> = log.iter().map(|r| r.2.rsplit('/').next().unwrap()).collect();
        if let SyncReplicaProgress::Wait { retry_at_seconds, relay_now_seconds } = cycle.progress {
            eprintln!("now={} retry={} pending={} {actions:?}", relay_now_seconds - start, retry_at_seconds - start, cycle.pending);
            waits.push(retry_at_seconds - start);
        } else {
            eprintln!("now={at} current pending={} {actions:?}", cycle.pending);
        }
        assert_eq!(actions.contains(&"commit"), at == 92);
    }
    assert_eq!(waits, [92, 92, 92, 92]);
}

#[test]
#[ignore]
fn scheduled_flush_before_sleep() {
    let (store, mac, _, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let schedule = |resumed| store.schedule_replica(keys.clone(), mac.clone(), resumed).unwrap();
    let run = || store.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    schedule(true);
    run();
    advance(5_000);
    store.create_tab("w".into(), "https://sleep.test/".into()).unwrap();
    assert_eq!(schedule(false), Some(3));
    advance(1_000);
    assert_eq!(run().pending, 1);
    assert_eq!(store.run_replica_sync(keys, mac, false, true).unwrap().pending, 0);
}

#[test]
#[ignore]
fn bad_page_signature_retries_without_review() {
    let (a, first, _, owner, peer, mac) = split_test::pair();
    let (store, group, _) = &peer;
    let cycle = || store.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true);
    let send = || a.run_replica_sync(owner.credential_bytes().unwrap(), first.clone(), true, true).unwrap();
    advance(61_000);
    send();
    cycle().unwrap();
    let before = tabs(&a);
    a.create_tab("w".into(), "https://ahead.test".into()).unwrap();
    let added = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    advance(61_000);
    assert_eq!(send().pending, 0);
    store.create_tab("w".into(), "https://pending.test".into()).unwrap();
    mac.bad_page_head.store(true, SeqCst);
    let error = cycle().err().unwrap();
    assert!(matches!(&error, CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. }), "{error}");
    assert!(!mac.bad_page_head.load(SeqCst));
    assert!(!tabs(store).contains(&added));
    assert_eq!(store.replica_pending().unwrap().edits, 1);
    advance(61_000);
    let next = cycle().unwrap();
    assert!(matches!(next.progress, SyncReplicaProgress::Current));
    assert_eq!(next.pending, 0);
    assert!(tabs(store).contains(&added));
}

#[test]
#[ignore]
fn fork_stops_scheduling_and_reports_conflicting_history() {
    let (a, first, _dir, owner, peer, mac) = split_test::pair();
    let (store, group, _) = &peer;
    let keys = group.credential_bytes().unwrap();
    let run = || store.run_replica_sync(keys.clone(), mac.clone(), false, false);
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let floor = collection_floor(&mac, group);
    let page = client.state_request(1, &read, client.time().unwrap(), "page",
        encode(&array([uint(floor), uint(128), Value::Bool(false)]))).unwrap();
    assert_eq!(page.status, 200);
    split_test::lose_restore(&a, &first, &owner, &peer, &mac);
    store.create_tab("w".into(), "https://first.test/".into()).unwrap();
    assert_eq!(run().unwrap().pending, 0);
    store.create_tab("w".into(), "https://pending.test/".into()).unwrap();
    let copy_path = _dir.join("copy.sqlite");
    rusqlite::Connection::open(_dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [copy_path.to_str().unwrap()]).unwrap();
    mac.old_page.lock().unwrap().replace(page.body);
    let error = run().err().unwrap();
    assert!(error.to_string().contains("history conflicts"), "{error}");
    assert_eq!(store.replica_pending().unwrap().edits, 1);
    store.store.with_replica(|r| {
        assert!(r.forked() && r.review().is_none());
        assert_eq!(r.notices().len(), 1);
        Ok(())
    }).unwrap();
    use ararat_core::sync::{crypto::digest, membership::{AdmissionTarget, Proposal}};
    let db = rusqlite::Connection::open(_dir.join("b.sqlite")).unwrap();
    let snapshot = || {
        let row: (Vec<u8>, Vec<u8>) = db.query_row("SELECT image,anchor FROM sync_replica WHERE slot=0",
            [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        (row, mac.pin_read().unwrap())
    };
    let held = snapshot();
    let unchanged = || {
        assert!(run().err().unwrap().to_string().contains("history conflicts"));
        assert!(held == snapshot());
        assert!(!store.replica_retired().unwrap());
        assert!(store.store.with_replica(|r| Ok(r.forked())).unwrap());
        assert_eq!(store.replica_pending().unwrap().edits, 1);
    };
    mac.roster.lock().unwrap().take();
    let boot = client.replica_bootstrap(client.time().unwrap(), &group.operator).unwrap();
    let raw = mac.roster.lock().unwrap().take().unwrap();
    let proof = decode(&raw, LOG_LIMIT).unwrap().as_array().unwrap()[4].clone();
    let candidate = DeviceKeys::generate().unwrap().admit(&AdmissionTarget::current(&owner.epoch), None).unwrap();
    let add = Proposal::add(&owner.epoch, &owner.secrets, candidate, None).unwrap();
    let branch = vec![boot.revisions[0].clone(), add.roster];
    let next = Epoch::verify_roster(&branch, owner.epoch.group(), GENERATION,
        public_key(&owner.device.keys.signing), &owner.secrets.content).unwrap();
    let foreign = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let first = foreign.epoch().unwrap();
    let foreign_proof = array([text(loopback()), bytes(GENERATION), bytes(first.group()),
        bytes(digest(&foreign.roster)), bytes(foreign.request.sign(&OPERATOR))]);
    let reply = |e: &Epoch, rows: &[Vec<u8>], proof| array([uint(1), bytes(e.roster_tip()),
        array(rows.iter().map(bytes)), Value::Null, proof]);
    for (status, body) in [
        (200, reply(&owner.epoch, &boot.revisions[..1], proof.clone())),
        (200, reply(&next, &branch, proof)),
        (200, reply(&first, &[foreign.roster], foreign_proof)),
        (404, Value::Null),
    ] {
        let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let called = seen.clone();
        *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
            if q.url.ends_with("/v1/time") { return (200, array([uint(NOW.load(SeqCst)/1000), bytes(GENERATION)])); }
            assert!(q.url.contains("/bootstrap?"));
            called.store(true, SeqCst);
            (status, body.clone())
        }));
        unchanged();
        assert!(seen.load(SeqCst));
    }
    mac.reply.lock().unwrap().take();
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.contains("/bootstrap?")));
    unchanged();
    mac.before.lock().unwrap().take();
    unchanged();
    assert_eq!(store.schedule_replica(keys.clone(), mac.clone(), false).unwrap(), None);
    let copy = Arc::new(Mac::default());
    let restored = open(&copy_path, copy.clone());
    let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    restored.replace_replica_writer(keys.clone(), review, copy).unwrap();
    assert!(run().err().unwrap().to_string().contains("Writer replaced"));
    assert!(store.store.with_replica(|r| Ok(r.replaced_by().is_some())).unwrap());

}

#[test]
#[ignore]
fn reset_after_absent_admission() {
    NOW.store(1_780_000_000_000, SeqCst);
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joined, &other).unwrap();
    let keys = joined.1.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    advance(300_000);
    assert!(poll(&b, &other, &joined.1));
    let (c, third) = second(&dir, "c");
    let latest = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    install(&latest, &third).unwrap();
    c.run_replica_sync(latest.1.credential_bytes().unwrap(), third.clone(), false, false).unwrap();
    let current = restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    advance(300_000);
    assert!(poll(&c, &third, &latest.1));
    assert!(poll(&a, &mac, &current));
    let floor = collection_floor(&mac, &current);
    advance(31 * 86400 * 1000);
    assert!(poll(&a, &mac, &current));
    assert!(poll(&c, &third, &latest.1));
    wait_for_floor(floor + 1, || {
        advance(2000);
        collection_floor(&mac, &current)
    });
    assert!(collection_floor(&mac, &current) > floor);
    b.create_tab("w".into(), "https://local.test/one".into()).unwrap();
    let start = other.log.lock().unwrap().len();
    let sync = || b.run_replica_sync(keys.clone(), other.clone(), true, false).unwrap();
    let stopped = sync();
    assert_eq!(stopped.pending, 1);
    let trail = other.log.lock().unwrap()[start..].to_vec();
    assert_eq!(trail.iter().filter(|r| r.2.ends_with("/v1/time")).count(), 1);
    assert!(trail.iter().any(|r| r.2.contains("/bootstrap?after=")));
    let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected review") };
    assert_eq!(review.edits, 1);
    assert!(matches!(review.reason, SyncResetReason::ClockConflict));
    let mut stale = review.clone();
    stale.reason = SyncResetReason::MissingProofs;
    assert!(b.confirm_replica_reset(stale).is_err());
    let mut stale = review.clone();
    stale.generation += 1;
    assert!(b.confirm_replica_reset(stale).is_err());
    b.create_tab("w".into(), "https://local.test/two".into()).unwrap();
    assert!(matches!(b.confirm_replica_reset(review), Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
    let requests = other.log.lock().unwrap().len();
    assert_eq!(b.schedule_replica(keys.clone(), other.clone(), false).unwrap(), None);
    let flushed = b.run_replica_sync(keys.clone(), other.clone(), false, true).unwrap();
    assert_eq!(other.log.lock().unwrap().len(), requests);
    let SyncReplicaProgress::Review { review } = flushed.progress else { panic!("lost review") };
    assert_eq!(review.edits, 2);
    b.confirm_replica_reset(review).unwrap();
    let editor = b.clone();
    let mut pages = 0;
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/page") {
            pages += 1;
            if pages == 2 {
                editor.create_tab("w".into(), "https://local.test/during".into()).unwrap();
                editor.store.flush().unwrap();
            }
        }
    }));
    let refreshed = sync();
    other.hook.lock().unwrap().take();
    assert_eq!((refreshed.pending, refreshed.matched), (3, None));
    let SyncReplicaProgress::Review { review } = refreshed.progress else { panic!("lost review") };
    assert_eq!(review.edits, 3);
    b.confirm_replica_reset(review).unwrap();
    let cycle = sync();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!((cycle.pending, cycle.devices.len(), cycle.matched), (0, 3, Some(3)));
    assert_eq!(sync().matched, Some(3));
    b.dismiss_replica_match().unwrap();
    assert_eq!(sync().matched, None);
}

#[test]
#[ignore]
fn rotation_while_admission_is_staged() {
    let (a, mac, dir, group, peer, other) = split_test::pair();
    let (b, joined, _) = peer;
    let keys = joined.credential_bytes().unwrap();
    let (c, third) = second(&dir, "c");
    let admitted = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    let prior = tabs(&b);
    b.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let local = tabs(&b).into_iter().find(|id| !prior.contains(id)).unwrap();
    advance(61_000);
    let pin = other.pin_read().unwrap();
    *other.before.lock().unwrap() = Some(Box::new(|_, url| url.contains("/bootstrap?")));
    assert!(b.run_replica_sync(keys.clone(), other.clone(), true, true).is_err());
    other.before.lock().unwrap().take();
    assert_eq!(other.pin_read().unwrap(), pin);
    drop(b);
    remove_and_switch(&a, &mac, &group, &[admitted.1.device.keys.candidate().unwrap().id]);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let step = b.run_replica_sync(keys, other.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = step.progress else { panic!() };
    let next = b.run_replica_sync(credentials, other.clone(), true, true).unwrap();
    assert_eq!((next.pending, next.devices.len()), (0, 2));
    assert!(tabs(&b).contains(&local));
}

#[test]
#[ignore]
fn interrupted_membership_pages() { membership_pages(false); }

#[test]
#[ignore]
fn busy_membership_pages() { membership_pages(true); }

fn membership_pages(busy: bool) {
    let (a, mac, dir, group, peer, other) = split_test::pair();
    let (mut b, joined, _) = peer;
    let keys = joined.credential_bytes().unwrap();
    let enroll = |name| {
        let (c, third) = second(&dir, name);
        admit(&a, &mac, &group, &c, &third, dir.join(format!("before-{name}")).display().to_string())
    };
    let send = || {
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().pending
    };
    a.create_tab("w".into(), "https://before-admission.test".into()).unwrap();
    assert_eq!(send(), 0);
    let _c = enroll("c");
    split_test::import(&a, 265, "pin-named");
    for _ in 0..30 {
        if send() == 0 { break }
    }
    assert_eq!(send(), 0);
    let prior = tabs(&b);
    b.create_tab("w".into(), "https://local.test".into()).unwrap();
    let local = tabs(&b).into_iter().find(|id| !prior.contains(id)).unwrap();
    let mut extra = None;
    let mut completed = false;
    let mut breaks = 0;
    for turn in 0..14 {
        advance(301_000);
        let used = Arc::new(AtomicUsize::new(0));
        let counter = used.clone();
        let channel = Arc::downgrade(&other);
        *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
            if !url.ends_with("/page") || counter.fetch_add(1, SeqCst) < usize::from(turn != 0) {
                return false;
            }
            if busy {
                channel.upgrade().unwrap().busy.store(true, SeqCst);
            }
            !busy
        }));
        let result = b.run_replica_sync(keys.clone(), other.clone(), true, true);
        other.before.lock().unwrap().take();
        let requests = used.load(SeqCst);
        assert!(requests <= 2, "page count {requests}");
        assert!(tabs(&b).contains(&local));
        if let Ok(step) = &result && matches!(step.progress, SyncReplicaProgress::Current) && step.pending == 0 {
            completed = true;
            break;
        }
        breaks += 1;
        if turn == 1 {
            extra = Some(enroll("d"));
        }
        drop(b);
        b = open(&dir.join("b.sqlite"), other.clone());
    }
    assert!(completed && breaks >= 3 && extra.is_some(), "stalled after {breaks} interruptions");
    assert_eq!(send(), 0);
    assert_eq!(tabs(&a).into_iter().collect::<std::collections::BTreeSet<_>>(), tabs(&b).into_iter().collect());
}

#[test]
#[ignore]
fn second_admission_after_the_roster_is_fetched() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    let keys = joiner.1.credential_bytes().unwrap();
    let own = group.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    advance(300_000);
    let offer = |name: &str| {
        let (c, third) = second(&dir, name);
        c.initial_sync_backup(dir.join(format!("before-{name}")).display().to_string()).unwrap();
        let sponsor = restore_replica_group(keys.clone(), other.clone()).unwrap();
        let (channel, proof, device, _) = pair_offer(&b, &other, &sponsor, &c, &third);
        (channel, proof, sponsor, device, c, third)
    };
    let first = offer("c");
    first.0.admit_replica(b.clone(), first.1.clone(), first.2.clone(), other.clone()).unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, false).unwrap();
    let next = offer("d");
    let mut job = Some((next.0, next.1, next.2, b.clone(), other.clone()));
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.contains("/bootstrap") && let Some((channel, proof, sponsor, b, other)) = job.take() {
            channel.admit_replica(b, proof, sponsor, other).unwrap();
        }
    }));
    let cycle = a.run_replica_sync(own, mac.clone(), true, false).unwrap();
    mac.hook.lock().unwrap().take();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.devices.len(), 4);
}

fn rotate_preview_group(group: &SyncGroupAction, joined: &SyncGroupAction, remove: bool) {
    use ararat_core::sync::{
        crypto::digest,
        membership::RecoverySelection,
    };
    let author = &group.device.keys;
    let device = author.candidate().unwrap().id;
    let removed = joined.device.keys.candidate().unwrap().id;
    let (proposal, secrets) = rotation_fixture::rotate(&joined.epoch, author, RecoverySelection { lost: if remove { std::slice::from_ref(&removed) } else { &[] }, keep: &[] }).unwrap();
    let content = &secrets.content;
    let read = public_key(&epoch_key(content, group.epoch.group(), 2, "relay"));
    let body = array([
        bytes(&proposal.roster), bytes(digest(&proposal.roster)), bytes(read),
        bytes(device), bytes(&proposal.boxes[&device]), bytes(if remove { removed } else { [0;32] }),
    ]);
    assert_eq!(send("POST", &format!("{}/rotate-roster", loopback()), vec![], &encode(&body)).0, 200);
}

#[test]
#[ignore]
fn preview_before_rotation() { change_during_preview(false, false); }

#[test]
#[ignore]
fn preview_before_removal() { change_during_preview(true, false); }

#[test]
#[ignore]
fn removal_after_preview_check() { change_during_preview(true, true); }

fn change_during_preview(remove: bool, after_check: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let (_, joined, backup) = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let preview = || joined.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone()).unwrap();
    let choices = map_profile(&preview());
    let approved = joined.join_replica_preview(b.clone(), backup.clone(), choices.clone(), other.clone()).unwrap();
    let credentials = joined.credential_bytes().unwrap();
    let before = b.store.replica_local().unwrap();
    if after_check {
        let peer = joined.clone();
        let mut ready = true;
        *other.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
            if ready && status == 200 && url.ends_with("/ack") {
                ready = false;
                rotate_preview_group(&group, &peer, remove);
            }
        }));
    } else {
        rotate_preview_group(&group, &joined, remove);
    }
    let result = joined.install_replica(b.clone(), backup.clone(), approved.approval, choices, other.clone());
    other.hook.lock().unwrap().take();
    if !after_check {
        if remove {
            assert!(matches!(&result, Err(CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired })
                if message == "Signed roster no longer admits this device"), "{:?}", result.err());
        }
        assert!(result.is_err());
        assert!(b.store.replica_local().unwrap() == before);
        assert!(!b.replica_active() && other.pins.lock().unwrap().is_none());
        assert_eq!(joined.credential_bytes().unwrap(), credentials);
        return;
    }
    result.unwrap();
    drop(b);
    let b = open(&dir.join("b.sqlite"), other.clone());
    b.create_tab("w".into(), "https://local.test/pending".into()).unwrap();
    let offset = other.log.lock().unwrap().len();
    let result = b.run_replica_sync(credentials, other.clone(), true, false);
    assert!(!matches!(result, Ok(c) if matches!(c.progress, SyncReplicaProgress::Current)));
    assert!(other.log.lock().unwrap()[offset..].iter().all(|r| !r.2.ends_with("/commit") && !r.2.ends_with("/slot")));
    assert!(b.replica_pending().unwrap().edits > 0);
}

#[test]
#[ignore]
fn rotated_roster_after_unauthorized_page() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joined, &other).unwrap();
    let own = group.credential_bytes().unwrap();
    let peer = joined.1.credential_bytes().unwrap();
    b.run_replica_sync(peer.clone(), other.clone(), false, false).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    rotate_preview_group(&group, &joined.1, true);
    for (store, platform, keys, active) in [(a, mac, own, true), (b, other, peer, false)] {
        store.create_tab("w".into(), "https://local.test/one".into()).unwrap();
        let start = platform.log.lock().unwrap().len();
        let result = store.run_replica_sync(keys, platform.clone(), true, false);
        let log = platform.log.lock().unwrap();
        let trail = &log[start..];
        let refused = trail.iter().position(|r| r.2.ends_with("/epochs/1/page") && r.3 == 401).unwrap();
        assert!(trail[refused + 1..].iter().any(|r| r.2.contains("/bootstrap?after=") && r.3 == 200));
        if active {
            assert!(matches!(result.unwrap().progress, SyncReplicaProgress::Review {
                review: SyncResetReview { reason: SyncResetReason::MissingProofs, edits: 1, .. }
            }));
            assert!(trail.iter().any(|r| r.2.ends_with("/epochs/2/ack") && r.3 == 200));
        } else {
            assert!(matches!(result, Err(CoreError::Sync { message, .. }) if message == "Signed roster no longer admits this device"));
        }
        assert_eq!(store.replica_pending().unwrap().edits, 1);
    }
}

#[test]
#[ignore]
fn discarded_restore_does_not_report_a_workspace_match() {
    let (a, first, _dir, owner, peer, mac) = split_test::pair();
    split_test::lose_restore(&a, &first, &owner, &peer, &mac);
    let (store, group, _) = &peer;
    let cycle = store.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
    assert_eq!((cycle.pending, cycle.matched), (0, None));
    let shown = store.replica_notices().unwrap().restore.unwrap();
    assert_eq!(shown.count, 1);
    assert!(matches!(shown.reason, SyncRestoreLoss::RemoteDeletion));
    assert_eq!(shown.url.as_deref(), Some("https://restore.test"));
    assert_eq!(shown.title, "https://restore.test");
    split_test::lose_restore(&a, &first, &owner, &peer, &mac);
    assert_eq!(store.replica_notices().unwrap().restore.unwrap().count, 2);
    let next = store.dismiss_replica_restores(shown.first, shown.count).unwrap().unwrap();
    assert_eq!(next.count, 1);
    assert_ne!(shown.first, next.first);
    assert_eq!(store.dismiss_replica_restores(shown.first, 1).unwrap().unwrap().first, next.first);
    assert!(store.dismiss_replica_restores(next.first, 1).unwrap().is_none());
    assert!(store.replica_notices().unwrap().restore.is_none());
}

type RosterReply = Box<dyn Fn(&SyncHttpRequest) -> (u16, Value) + Send + Sync>;

fn roster_store(
    mac: &Arc<Mac>, genesis: &Genesis, epoch: &Epoch, keys: &DeviceKeys,
    pinned: &Value, members: Vec<(Device, [u8; 16])>,
) -> (Arc<WorkspaceStore>, Vec<u8>) {
    use ararat_core::sync::{
        catchup::continuity::{Directory, Map}, crypto::digest, merge::State, pins::StatePin, replica::Replica,
    };
    let path = test_folder::create().join("roster.sqlite");
    let store = open(&path, mac.clone());
    store.register_regular_profiles(vec!["Default".into()]).unwrap();
    drop(store);
    let dir = Directory { base: epoch.base(), entries: vec![] };
    let pin = StatePin::from_trusted(&encode(pinned), members, &dir, digest(&public_key(&keys.signing))).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    Replica::install(&db, &Platform(mac.clone()), pin, dir, Map { items: Default::default(), bitmap: vec![] }, State::default()).unwrap();
    let store = open(&path, mac.clone());
    store.create_space("main".into(), "Home".into(), "home".into()).unwrap();
    let credentials = serde_json::to_vec(&serde_json::json!({
        "origin": genesis.request.origin, "generation": GENERATION, "group": epoch.group(),
        "genesis": public_key(&genesis.keys.signing), "operator": public_key(&OPERATOR),
        "signing": *keys.signing, "sealing": *keys.sealing, "content": *genesis.secrets.content,
        "recovery": *genesis.secrets.content, "epoch": epoch.epoch()
    })).unwrap();
    (store, credentials)
}

#[test]
fn rotation_and_removal_while_away() {
    use ararat_core::sync::crypto::digest;
    use ararat_core::sync::{
        membership::{AdmissionTarget, Proposal, RecoverySelection},
        snapshot::state::{Manifest, Tree, state_root},
    };
    let origin = "https://relay.test";
    let genesis = Genesis::generate(origin.into(), GENERATION).unwrap();
    let first = genesis.epoch().unwrap();
    let peer = DeviceKeys::generate().unwrap();
    let add = Proposal::add(&first, &genesis.secrets, peer.admit(&AdmissionTarget::current(&first), None).unwrap(), None).unwrap();
    let founder = public_key(&genesis.keys.signing);
    let verify = |h: &[Vec<u8>], secret: &[u8; 32]| Epoch::verify_roster(h, first.group(), GENERATION, founder, secret).unwrap();
    let mut history = vec![genesis.roster.clone(), add.roster];
    let epoch = verify(&history, &genesis.secrets.content);
    let head = |revision: u64, signer: &DeviceKeys, parent| Manifest {
        scope: array([uint(2), bytes(GENERATION), bytes(epoch.group()), uint(epoch.epoch()), uint(epoch.revision()), bytes(epoch.roster_tip())]),
        revision, positions: array([]), root: state_root(Tree::default().root(), epoch.base(), &[]), transition: epoch.roster_tip(), parent,
        signer: digest(&public_key(&signer.signing)),
    }.sign(&signer.signing).unwrap();
    let pinned = head(2, &peer, Some([3; 32]));
    let later = head(3, &genesis.keys, Some(ararat_core::sync::crypto::item::hash_value("manifest", &pinned)));
    let peer_id = digest(&public_key(&peer.signing));
    let lost = [peer_id];
    let (rotated, secrets) = rotation_fixture::rotate(&epoch, &genesis.keys, RecoverySelection { lost: &lost, keep: &[] }).unwrap();
    let old = history.clone();
    history.push(rotated.roster);
    let content = &secrets.content;
    let next = verify(&history, content);
    let proof = {
        let id = digest(&history[0]);
        let signature = genesis.request.sign(&OPERATOR);
        array([text(origin), bytes(GENERATION), bytes(first.group()), bytes(id), bytes(signature)])
    };
    let own = digest(&founder);
    let handoff = rotated.boxes[&own].clone();
    let reply = |e: u64, tip, rows: &[Vec<u8>], boxed: Value| array([uint(e), bytes(tip), array(rows.iter().map(bytes)), boxed, proof.clone()]);
    let good = reply(next.epoch(), next.roster_tip(), &history, bytes(&handoff));
    let mut broken = handoff.clone();
    *broken.last_mut().unwrap() ^= 1;
    let cases = [
        ("rotated, boundary at the pin", true, 200, good.clone(), array([uint(2), pinned.clone()]), 200),
        ("rotated, boundary past the pin", true, 200, good.clone(), array([uint(3), later.clone()]), 200),
        ("rotated, new epoch unreachable", true, 200, good.clone(), Value::Null, 503),
        ("removed", false, 200, reply(next.epoch(), next.roster_tip(), &history, Value::Null), Value::Null, 401),
        ("same epoch 401", true, 200, reply(1, epoch.roster_tip(), &old, Value::Null), Value::Null, 401),
        ("bootstrap 503", true, 503, Value::Null, Value::Null, 401),
        ("bootstrap 401", true, 401, Value::Null, Value::Null, 401),
        ("broken handoff", true, 200, reply(next.epoch(), next.roster_tip(), &history, bytes(&broken)), Value::Null, 200),
        ("wrong operator proof", true, 200, { let mut v = good.clone(); v.as_array_mut().unwrap()[4].as_array_mut().unwrap()[4] = bytes([1; 64]); v }, Value::Null, 200),
        ("new epoch with the old roster", true, 200, reply(next.epoch(), epoch.roster_tip(), &old, bytes(&handoff)), Value::Null, 200),
        ("old epoch number with the new roster", true, 200, reply(0, next.roster_tip(), &history, Value::Null), Value::Null, 200),
    ];
    for (name, founder_away, status, bootstrap, boundary, ack) in cases {
        let keys = if founder_away { &genesis.keys } else { &peer };
        let mac = Arc::new(Mac::default());
        *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
            if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_000_000), bytes(GENERATION)])) }
            if q.url.contains("/bootstrap?") { return (status, bootstrap.clone()) }
            if q.url.contains("/epochs/2/ack") {
                return (ack, array([Value::Null, boundary.clone()]))
            }
            (401, Value::Null)
        }));
        let members = vec![(founder, [1; 16]), (public_key(&peer.signing), [2; 16])];
        let (store, credentials) = roster_store(&mac, &genesis, &epoch, keys, &pinned, members);
        let before = store.replica_pending().unwrap().edits;
        let cycle = store.run_replica_sync(credentials, mac.clone(), true, false);
        assert_eq!((before, store.replica_pending().unwrap().edits), (1, 1));
        assert_eq!(store.replica_retired().unwrap(), name == "removed", "{name}");
        match name {
            "rotated, boundary at the pin" => assert!(matches!(cycle, Err(CoreError::Sync { message, .. }) if message == "Relay returned HTTP 401")),
            "rotated, boundary past the pin" => assert!(matches!(cycle.unwrap().progress, SyncReplicaProgress::Review {
                review: SyncResetReview { reason: SyncResetReason::ClockConflict, edits: 1, .. }
            })),
            "rotated, new epoch unreachable" | "bootstrap 503" => {
                assert!(matches!(cycle, Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
            }
            _ => {
                let Err(CoreError::Sync { message, .. }) = cycle else { panic!("{name}") };
                assert_eq!(message, match name {
                    "removed" => "Signed roster no longer admits this device",
                    "same epoch 401" | "bootstrap 401" => "Relay returned HTTP 401",
                    "broken handoff" => "Handoff does not match its signed digest",
                    "wrong operator proof" => "Invalid sync signature",
                    "new epoch with the old roster" => "No signed handoff for this recipient",
                    "old epoch number with the new roster" => "Expected positive integer",
                    _ => unreachable!(),
                });
            }
        }
    }
}

#[test]
fn roster_transition_failure_keeps_the_pin_and_edits() {
    use ararat_core::sync::{
        crypto::{digest, item::hash_value}, membership::{AdmissionTarget, Proposal},
        snapshot::state::{Manifest, Tree, state_root},
    };
    let origin = "https://relay.test";
    let genesis = Genesis::generate(origin.into(), GENERATION).unwrap();
    let first = genesis.epoch().unwrap();
    let peer = DeviceKeys::generate().unwrap();
    let add = Proposal::add(&first, &genesis.secrets, peer.admit(&AdmissionTarget::current(&first), None).unwrap(), None).unwrap();
    let founder = public_key(&genesis.keys.signing);
    let history = vec![genesis.roster.clone(), add.roster];
    let second = Epoch::verify_roster(&history, first.group(), GENERATION, founder, &genesis.secrets.content).unwrap();
    let head = |epoch: &Epoch, revision: u64, signer: &DeviceKeys, parent, root| Manifest {
        scope: array([uint(2), bytes(GENERATION), bytes(epoch.group()), uint(1), uint(epoch.revision()), bytes(epoch.roster_tip())]),
        revision, positions: array([]), root, transition: epoch.roster_tip(), parent, signer: digest(&public_key(&signer.signing)),
    }.sign(&signer.signing).unwrap();
    let root = state_root(Tree::default().root(), first.base(), &[]);
    let pinned = head(&first, 1, &genesis.keys, None, root);
    let parent = Some(hash_value("manifest", &pinned));
    let good = head(&second, 2, &peer, parent, root);
    let wrong = head(&second, 2, &peer, parent, [9; 32]);
    let mut unsigned = good.clone();
    unsigned.as_array_mut().unwrap()[1] = bytes([0; 64]);
    let id = digest(&history[0]);
    let signature = genesis.request.sign(&OPERATOR);
    let bootstrap = array([uint(1), bytes(second.roster_tip()), array(history.iter().map(bytes)), Value::Null,
        array([text(origin), bytes(GENERATION), bytes(first.group()), bytes(id), bytes(signature)])]);
    let (base, tip) = (first.base(), second.roster_tip());
    let relay = |link: Value, status: u16| -> RosterReply {
        let bootstrap = bootstrap.clone();
        let boundary = array([uint(1), pinned.clone()]);
        Box::new(move |q| {
            if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_000_000), bytes(GENERATION)])) }
            if q.url.contains("/bootstrap?") { return (status, bootstrap.clone()) }
            if q.url.ends_with("/ack") {
                let ack = decode(&q.body, 4096).unwrap();
                let row = if ack.is_null() { Value::Null } else { array([ack.clone(), ack, uint(1_796_000_000)]) };
                return (200, array([row, boundary.clone()]))
            }
            if q.url.ends_with("/page") {
                let start = decode(&q.body, 4096).unwrap().as_array().unwrap()[0].as_integer().and_then(|i| u64::try_from(i).ok()).unwrap();
                let proofs = if start == 1 { vec![array([uint(2), bytes(encode(&array([array([text("membership"), bytes(tip)]), link.clone()])))])] } else { vec![] };
                return (200, array([link.clone(), array(proofs), array([]), array([bytes(base), uint(2), uint(2), bytes([255; 32])]), Value::Bool(true), Value::Null]))
            }
            (503, Value::Null)
        })
    };
    let mac = Arc::new(Mac::default());
    *mac.reply.lock().unwrap() = Some(relay(unsigned, 200));
    let (store, credentials) = roster_store(&mac, &genesis, &first, &genesis.keys, &pinned, vec![(founder, [1; 16])]);
    let anchor = mac.pin_read().unwrap();
    let run = || store.run_replica_sync(credentials.clone(), mac.clone(), false, false);
    assert!(matches!(run(), Err(CoreError::Sync { message, .. }) if message == "Invalid sync signature"));
    *mac.reply.lock().unwrap() = Some(relay(wrong.clone(), 503));
    assert!(matches!(run(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
    *mac.reply.lock().unwrap() = Some(relay(wrong, 200));
    assert!(matches!(run(), Err(CoreError::Sync { message, .. }) if message == "Invalid roster transition"));
    assert_eq!((mac.pin_read().unwrap(), store.replica_pending().unwrap().edits), (anchor.clone(), 1));
    *mac.reply.lock().unwrap() = Some(relay(good, 200));
    assert!(matches!(run(), Ok(_) | Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
    assert_ne!(mac.pin_read().unwrap(), anchor);
    assert_eq!(store.replica_pending().unwrap().edits, 1);
}

#[test]
#[ignore]
fn page_limit_stays_in_the_group() {
    let (a, mac, _dir, group) = creator();
    SECOND_GROUP.store(true, SeqCst);
    let (b, other, _dir2, second) = creator();
    SECOND_GROUP.store(false, SeqCst);
    *other.relay.lock().unwrap() = mac.relay_clock();
    let keys = group.credential_bytes().unwrap();
    let run = || a.run_replica_sync(keys.clone(), mac.clone(), false, false);
    let peer = || {
        SECOND_GROUP.store(true, SeqCst);
        let cycle = b.run_replica_sync(second.credential_bytes().unwrap(), other.clone(), false, false);
        SECOND_GROUP.store(false, SeqCst);
        matches!(cycle, Ok(c) if matches!(c.progress, SyncReplicaProgress::Current))
    };
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let now = NOW.load(SeqCst) / 1000;
    let delay = 86400 - now % 86400;
    assert!(delay > 60);
    let busy = |route, seconds| {
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse {
            status: 429, retry_after: Some(seconds), body: encode(&array([uint(429), uint(seconds)])),
        }));
    };
    busy("base", delay);
    let err = client.state_request(1, &[0;32], now, "base", encode(&Value::Null)).err().unwrap();
    assert_eq!(err.1, ararat_core::storage::StoreFailure::Http(429, Some(delay)));
    assert!(peer());
    busy("freeze", 60);
    let err = client.freeze_rotation([0;32], [0;32], 1, None, now).unwrap_err();
    assert_eq!(err.1, ararat_core::storage::StoreFailure::Http(429, Some(60)));
    assert!(!peer());
    advance(61_000);
    for (lag, short) in [(0, false), (2_001, false), (0, true)] {
        let midnight = (NOW.load(SeqCst) / 86_400_000 + 1) * 86400;
        if short { NOW.store((midnight - 60) * 1000, SeqCst); }
        mac.page_limit.lock().unwrap().replace(lag);
        let check = |stage: &str| {
            let cycle = run().unwrap();
            eprintln!("{stage} lag={lag} short={short} pending={} pages={}", cycle.pending,
                matches!(cycle.limit, Some(SyncSendLimit::Pages { .. })));
            assert!(matches!(cycle.limit, Some(SyncSendLimit::Pages { reset }) if reset == midnight));
            assert!(matches!(cycle.progress, SyncReplicaProgress::Wait { retry_at_seconds, .. } if retry_at_seconds == midnight));
        };
        check("first");
        a.create_tab("w".into(), format!("https://daily.test/{midnight}")).unwrap();
        let other_current = peer();
        eprintln!("second group current={other_current}");
        if !short {
            advance(316_000);
            let restored = restore_replica_group(keys.clone(), mac.clone()).is_ok();
            eprintln!("after 316s restored={restored}");
            check("after 316s");
            assert!(other_current && restored && peer());
        } else {
            assert!(!other_current);
            advance(59_999);
            assert!(!peer());
        }
        assert_eq!(a.replica_pending().unwrap().edits, 1);
        NOW.store(midnight * 1000, SeqCst);
        let cycle = run().unwrap();
        eprintln!("midnight pending={} limit={}", cycle.pending, cycle.limit.is_some());
        assert!(matches!(cycle.progress, SyncReplicaProgress::Current) && cycle.limit.is_none());
        assert_eq!(cycle.pending, 0);
        assert!(peer());
        advance(100_000);
    }
}

#[test]
#[ignore]
fn page_busy_still_blocks_the_origin() {
    let (a, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    for (route, seconds, html, lag, daily) in [
        ("bootstrap", 300, false, 0, false),
        ("page", 60, false, 0, false), ("page", 300, true, 0, false),
        ("page", 179, false, 0, false), ("page", 421, false, 0, false),
        ("page", 178, false, 2000, true), ("page", 422, false, 2000, true),
    ] {
        let midnight = (NOW.load(SeqCst) / 86_400_000 + 1) * 86_400_000;
        NOW.store(midnight - 300_000, SeqCst);
        let body = if html { b"<html>busy</html>".to_vec() } else { encode(&array([uint(429), uint(seconds)])) };
        mac.page_limit.lock().unwrap().replace(lag);
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse { status: 429, retry_after: Some(seconds), body }));
        let result = a.run_replica_sync(keys.clone(), mac.clone(), false, false);
        if daily {
            assert!(matches!(result.unwrap().limit, Some(SyncSendLimit::Pages { reset }) if reset == midnight / 1000));
            restore_replica_group(keys.clone(), mac.clone()).unwrap();
            NOW.store(midnight + 1000, SeqCst);
            continue;
        }
        assert!(mac.throttle.lock().unwrap().is_none());
        let sent = mac.log.lock().unwrap().len();
        advance(seconds * 1000 - 1);
        assert!(restore_replica_group(keys.clone(), mac.clone()).is_err());
        assert_eq!(mac.log.lock().unwrap().len(), sent);
        advance(1);
        restore_replica_group(keys.clone(), mac.clone()).unwrap();
        NOW.store(midnight + 1000, SeqCst);
    }
}

#[test]
#[ignore]
fn release_retries_after_busy() {
    let (a, mac, _dir, group, peer, other) = split_test::pair();
    advance(61_000);
    let tab = tabs(&a)[0].clone();
    a.rename_tab("w".into(), tab.clone(), "From A".into()).unwrap();
    advance(20_000);
    let (b, bg, o, t) = (peer.0.clone(), peer.1.clone(), other.clone(), tab.clone());
    let mut once = true;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/slot") && std::mem::take(&mut once) {
            b.rename_tab("w".into(), t.clone(), "From B".into()).unwrap();
            let cycle = b.run_replica_sync(bg.credential_bytes().unwrap(), o.clone(), false, true).unwrap();
            assert_eq!(cycle.pending, 0);
        }
        false
    }));
    mac.throttle.lock().unwrap().replace(("release", SyncHttpResponse {
        status: 429, retry_after: Some(60), body: b"<html>busy</html>".to_vec(),
    }));
    let run = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false);
    assert!(matches!(run(), Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(60) }, .. })));
    assert!(mac.throttle.lock().unwrap().is_none());
    let sent = mac.log.lock().unwrap().len();
    advance(59_999);
    assert!(run().is_err());
    assert_eq!(mac.log.lock().unwrap().len(), sent);
    advance(1);
    assert_eq!(run().unwrap().pending, 0);
    let received = peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(), other, false, false).unwrap();
    assert!(matches!(received.progress, SyncReplicaProgress::Current));
    let title = |w: &WorkspaceStore| w.store.replica_local().unwrap().items[&tab].title.clone();
    assert_eq!(title(&a), title(&peer.0));
}

#[test]
#[ignore]
fn page_limit_with_clock_error() {
    let (a, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let run = || a.run_replica_sync(keys.clone(), mac.clone(), false, false);
    let one = |frac: u64, delay, gap: u64, uplink, ahead| {
        mac.ahead.store(0, SeqCst);
        mac.time_delay.store(0, SeqCst);
        NOW.store((NOW.load(SeqCst) / 86_400_000 + 1) * 86_400_000 + 60_000, SeqCst);
        assert!(matches!(run().unwrap().progress, SyncReplicaProgress::Current));
        advance(400_000 + frac);
        mac.time_delay.store(delay, SeqCst);
        assert!(matches!(run().unwrap().progress, SyncReplicaProgress::Current));
        advance(10_000 + gap);
        mac.ahead.store(ahead, SeqCst);
        mac.page_limit.lock().unwrap().replace(uplink);
        let cycle = run().unwrap();
        assert!(mac.page_limit.lock().unwrap().is_none());
        assert!(matches!(cycle.limit, Some(SyncSendLimit::Pages { .. })));
        restore_replica_group(keys.clone(), mac.clone()).is_ok()
    };
    for sample in [
        (950, 0, 950, 100, 0), (950, 50, 950, 200, 0),
        (500, 3000, 0, 50, 0), (500, 10_000, 0, 50, 0),
        (0, 0, 999, 0, 1), (0, 0, 0, 0, 1000), (0, 0, 0, 0, 60_000),
    ] {
        let (frac, delay, gap, uplink, ahead) = sample;
        assert!(one(frac, delay, gap, uplink, ahead), "{sample:?}");
    }
}

#[test]
#[ignore]
fn page_busy_near_midnight_expires_within_minutes() {
    let (a, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let run = || a.run_replica_sync(keys.clone(), mac.clone(), false, false);
    for offset in [-120, -61, -1, 0, 1, 120] {
        for seconds in [61, 120, 300] {
            for html in [false, true] {
                let midnight = (NOW.load(SeqCst) / 86_400_000 + 2) * 86400;
                let start = midnight.checked_add_signed(offset).unwrap();
                NOW.store(start * 1000, SeqCst);
                let body = if html { b"<html>busy</html>".to_vec() } else { encode(&array([uint(429), uint(seconds)])) };
                mac.throttle.lock().unwrap().replace(("page", SyncHttpResponse { status: 429, retry_after: Some(seconds), body }));
                let daily = !html && start < midnight && seconds <= 120;
                let at = match run() {
                    Ok(cycle) => {
                        let SyncReplicaProgress::Wait { retry_at_seconds, .. } = cycle.progress else { panic!() };
                        if daily {
                            assert!(matches!(cycle.limit, Some(SyncSendLimit::Pages { reset }) if reset == midnight));
                            assert_eq!(retry_at_seconds, midnight);
                        } else {
                            assert_eq!(retry_at_seconds, start + seconds);
                            if start < midnight && midnight < retry_at_seconds {
                                NOW.store(midnight * 1000, SeqCst);
                                assert!(run().unwrap().limit.is_none());
                            }
                            assert!(cycle.limit.is_none());
                        }
                        retry_at_seconds
                    }
                    Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(delay) }, .. }) => {
                        assert!(!daily);
                        assert_eq!(delay, seconds);
                        start + delay
                    }
                    _ => panic!(),
                };
                assert!(mac.throttle.lock().unwrap().is_none());
                eprintln!("offset={offset} seconds={seconds} html={html} wait={} pages={}", at - start, daily);
                assert!((1..=300).contains(&(at - start)));
                NOW.store(at * 1000, SeqCst);
                let resumed = run().unwrap();
                assert!(matches!(resumed.progress, SyncReplicaProgress::Current) && resumed.limit.is_none());
            }
        }
    }
}

fn tight_window(confirm: bool) {
    let (a, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let run = || a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    let edit = |url: &str| {
        a.create_tab("w".into(), url.into()).unwrap();
        a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
        advance(3000);
    };
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    advance(700_000);
    edit("https://warm.test/");
    assert!(matches!(run().progress, SyncReplicaProgress::Current));
    advance(if confirm { 61_000 } else { 660_000 });
    for count in [3, 1, 1, 43] {
        for _ in 0..count {
            assert!(matches!(run().progress, SyncReplicaProgress::Current));
        }
        if count != 43 { advance(16_000); }
    }
    edit("https://one.test/");
    if confirm {
        advance(9_000);
        assert_eq!(run().sealed, 1);
        edit("https://two.test/");
    }
    let start = NOW.load(SeqCst) / 1000;
    let first = run();
    let SyncReplicaProgress::Wait { retry_at_seconds, .. } = first.progress else { panic!() };
    let send = first.next_send_seconds.unwrap_or(retry_at_seconds);
    eprintln!("confirm={confirm} retry={} send={}", retry_at_seconds - start, send - start);
    assert_eq!(retry_at_seconds - start, if confirm { 13 } else { 25 });
    assert_eq!(send - start, if confirm { 45 } else { 25 });
    if confirm {
        advance(13_000);
        let next = run();
        assert_eq!(next.sealed, 0);
        assert!(matches!(next.progress, SyncReplicaProgress::Wait { retry_at_seconds, .. } if retry_at_seconds == send));
    }
    NOW.store(send * 1000, SeqCst);
    mac.log.lock().unwrap().clear();
    run();
    assert!(mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/commit")));
}

#[test]
#[ignore]
fn limits_before_sending() {
    tight_window(false);
}

#[test]
#[ignore]
fn edit_while_confirming() {
    tight_window(true);
}

#[test]
#[ignore]
fn periodic_ack_during_continuous_edits() {
    let (a, mac, _dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    advance(700_000);
    let start = NOW.load(SeqCst);
    let (mut poll, mut at, mut polls, mut acked, mut sent, mut worst, mut since) = (start, 0, 0, 0, 0, 0, start);
    for i in 0.. {
        let now = NOW.load(SeqCst);
        if now - start > 950_000 { break }
        a.create_tab("w".into(), format!("https://busy.test/{i}")).unwrap();
        a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
        advance(3000);
        NOW.store(NOW.load(SeqCst).max(at), SeqCst);
        let periodic = NOW.load(SeqCst) >= poll;
        if periodic { polls += 1; poll = NOW.load(SeqCst) + 300_000; }
        let before = mac.ack_posts.load(SeqCst);
        mac.log.lock().unwrap().clear();
        let c = a.run_replica_sync(keys.clone(), mac.clone(), periodic, false).unwrap();
        let commits = mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit")).count();
        if commits > 0 { sent += commits; worst = worst.max(NOW.load(SeqCst) - since); since = NOW.load(SeqCst); }
        if mac.ack_posts.load(SeqCst) > before { acked += 1; }
        at = if let SyncReplicaProgress::Wait { retry_at_seconds, .. } = c.progress { retry_at_seconds * 1000 } else { 0 };
    }
    eprintln!("16 min of edits every 3 s: ACK {acked}/{polls} polls, commits={sent}, longest gap={}s", worst / 1000);
    assert_eq!((acked, polls), (4, 4));
}

#[test]
#[ignore]
fn edit_during_admission() {
    admission_with_edit(3)
}

#[test]
#[ignore]
fn edit_during_admission_with_two_slots_left() {
    admission_with_edit(4)
}

fn admission_with_edit(free: usize) {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    advance(61_000);
    let backup = dir.join("before-b").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let sponsor = restore_replica_group(keys.clone(), mac.clone()).unwrap();
    let (channel, proof, _device, _id) = pair_offer(&a, &mac, &sponsor, &b, &other);
    advance(61_000);
    for _ in 0..48 - free { a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap(); }
    let store = a.clone();
    let mut done = false;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/membership") && !done {
            done = true;
            store.create_tab("w".into(), "https://admission.test/".into()).unwrap();
        }
        false
    }));
    let result = channel.admit_replica(a.clone(), proof, sponsor, mac.clone());
    *mac.before.lock().unwrap() = None;
    result.unwrap();
}

#[test]
#[ignore]
fn retained_pages_after_a_delayed_roster() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&peer, &other).unwrap();
    let keys = peer.1.credential_bytes().unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), true, true).unwrap();
    for name in ["c", "d"] {
        advance(301_000);
        let (c, third) = second(&dir, name);
        admit(&a, &mac, &group, &c, &third, dir.join(format!("before-{name}")).display().to_string());
        if name == "c" {
            other.roster.lock().unwrap().take();
            restore_replica_group(keys.clone(), other.clone()).unwrap();
        }
    }
    other.replay.store(true, SeqCst);
    let result = b.run_replica_sync(keys.clone(), other.clone(), true, false);
    assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })), "{:?}", result.err());
    assert!(!other.replay.load(SeqCst));
    drop(b);
    advance(301_000);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let start = other.log.lock().unwrap().len();
    let cycle = b.run_replica_sync(keys, other.clone(), true, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.devices.len(), 4);
    let log = other.log.lock().unwrap();
    let next = &log[start..];
    let bootstrap = next.iter().position(|r| r.2.contains("/bootstrap")).unwrap();
    assert!(next[..bootstrap].iter().any(|r| r.2.ends_with("/page")));
}

#[test]
#[ignore]
fn retry_admission_after_unverified_revision() {
    let (a, mac, dir, group, peer, other) = split_test::pair();
    let b = peer.0;
    let keys = peer.1.credential_bytes().unwrap();
    let sync = || b.run_replica_sync(keys.clone(), other.clone(), true, true);
    sync().unwrap();
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let local = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    advance(301_000);
    let (c, third) = second(&dir, "c");
    admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    other.future_admission.store(true, SeqCst);
    assert!(matches!(sync(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
    assert!(tabs(&b).contains(&local));
    advance(61_000);
    assert_eq!(sync().unwrap().pending, 0);
    a.run_replica_sync(group.credential_bytes().unwrap(), mac, true, true).unwrap();
    assert!(tabs(&a).contains(&local));
}

fn head_with_another_roster(revision: u64) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joiner = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&joiner, &other).unwrap();
    let keys = joiner.1.credential_bytes().unwrap();
    let own = group.credential_bytes().unwrap();
    let old = tabs(&b);
    b.create_tab("w".into(), "https://roster.test/".into()).unwrap();
    let tab = tabs(&b).into_iter().find(|id| !old.contains(id)).unwrap();
    b.run_replica_sync(keys.clone(), other.clone(), false, true).unwrap();
    a.run_replica_sync(own.clone(), mac.clone(), false, false).unwrap();
    for name in ["c", "d"] {
        advance(300_000);
        b.rename_tab("w".into(), tab.clone(), format!("Before {name}")).unwrap();
        b.run_replica_sync(keys.clone(), other.clone(), false, true).unwrap();
        let (c, third) = second(&dir, name);
        c.initial_sync_backup(dir.join(format!("before-{name}")).display().to_string()).unwrap();
        let sponsor = restore_replica_group(keys.clone(), other.clone()).unwrap();
        let (channel, proof, _, _) = pair_offer(&b, &other, &sponsor, &c, &third);
        channel.admit_replica(b.clone(), proof, sponsor, other.clone()).unwrap();
    }
    *mac.head_revision.lock().unwrap() = Some(revision);
    let start = mac.log.lock().unwrap().len();
    let anchor = mac.pin_read().unwrap();
    let error = a.run_replica_sync(own.clone(), mac.clone(), false, false).err().unwrap();
    assert!(matches!(error, CoreError::Sync { message, .. } if message == "Conflicting membership manifest"));
    assert!(mac.head_revision.lock().unwrap().is_none());
    let log = mac.log.lock().unwrap();
    assert_eq!(log[start..].iter().filter(|r| r.2.contains("/bootstrap")).count(), 1);
    drop(log);
    assert_eq!(mac.pin_read().unwrap(), anchor);
    advance(300_000);
    let cycle = a.run_replica_sync(own, mac.clone(), true, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.devices.len(), 4);
    assert_ne!(mac.pin_read().unwrap(), anchor);
}

#[test]
#[ignore]
fn head_with_an_earlier_roster_stops_after_one_request() {
    head_with_another_roster(3);
}

#[test]
#[ignore]
fn head_with_an_unknown_roster_stops_after_one_request() {
    head_with_another_roster(99);
}

fn early_ack(extra: usize, edit: bool) {
    let (a, mac, dir, group) = creator();
    let (c, third) = second(&dir, "c");
    let first = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    install(&first, &third).unwrap();
    if edit { c.create_tab("w".into(), "https://local.test".into()).unwrap(); }
    for i in 0..extra {
        let (b, other) = second(&dir, &format!("b{i}"));
        let peer = admit(&a, &mac, &group, &b, &other, dir.join(format!("before-b{i}")).display().to_string());
        install(&peer, &other).unwrap();
        if extra == 1 {
            let floor = collection_floor(&mac, &group);
            assert!(poll(&a, &mac, &group));
            assert!(poll(&b, &other, &peer.1));
            let expected = array([uint(3), uint(2), uint(floor)]);
            let start = std::time::Instant::now();
            let before = wait_for_relay(&format!("unchanged floor with two ACKs: {expected:?}"), relay_status, |value| {
                *value == expected && start.elapsed() >= std::time::Duration::from_secs(2)
            });
            eprintln!("before first ACK {before:?}");
            assert_eq!(before, expected);
        }
    }
    if edit {
        a.create_tab("w".into(), "https://remote.test".into()).unwrap();
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    }
    advance(61_000);
    let from = third.log.lock().unwrap().len();
    for _ in 0..6 {
        let cycle = c.run_replica_sync(first.1.credential_bytes().unwrap(), third.clone(), true, true).unwrap();
        if matches!(cycle.progress, SyncReplicaProgress::Current) && cycle.pending == 0 { break; }
        advance(61_000);
    }
    if edit {
        assert!(tabs(&a).iter().all(|id| tabs(&c).contains(id)));
    }
    let log = third.log.lock().unwrap();
    let requests = &log[from..];
    let failed = requests.iter().position(|r|r.2.ends_with("/ack") && r.3 == 400).unwrap();
    assert!(requests[failed+1..].iter().any(|r|r.2.contains("/bootstrap")));
    assert!(requests[failed+1..].iter().filter(|r|r.2.ends_with("/ack") && r.3 == 200).count() >= 2);
    assert_eq!(c.replica_pending().unwrap().edits,0);
}
#[test]
#[ignore]
fn first_ack_after_admission() { early_ack(1,false); }
#[test]
#[ignore]
fn first_ack_after_two_admissions_and_edits() { early_ack(2,true); }

#[test]
#[ignore]
fn first_ack_refused_without_admission() {
    let (a, mac, dir, group) = creator();
    let (c, third) = second(&dir, "c");
    let first = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    install(&first, &third).unwrap();
    for status in [400,403] {
        advance(61_000);
        third.reject_ack.lock().unwrap().replace(status);
        let error = c.run_replica_sync(first.1.credential_bytes().unwrap(), third.clone(), false, true).err().unwrap();
        assert!(error.to_string().contains(&format!("HTTP {status}")));
    }
}

#[test]
#[ignore]
fn first_ack_after_key_rotation() {
    use ararat_core::sync::{membership::RecoverySelection, replica::RotationStep};
    let (a, mac, dir, group) = creator();
    let (c, third) = second(&dir, "c");
    let first = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    install(&first, &third).unwrap();
    advance(61_000);
    let adapter = Platform(mac.clone());
    let client = group.client(&adapter).unwrap();
    a.store.with_replica(|r| {
        r.prepare_rotation(&client, &first.1.epoch, &group.secrets.content, RecoverySelection { lost: &[], keep: &[] }, &[])?;
        for _ in 0..30 {
            match r.advance_rotation(&client, &group.device.keys, &first.1.epoch, &group.secrets.content, &public_key(&OPERATOR), client.time()?, false)? {
                RotationStep::Committed(_) => return Ok(()),
                RotationStep::Staged(_) | RotationStep::Pending | RotationStep::Ready => (),
                _ => panic!("unexpected rotation outcome"),
            }
        }
        panic!("rotation did not finish");
    }).unwrap();
    let cycle = c.run_replica_sync(first.1.credential_bytes().unwrap(), third.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = cycle.progress else { panic!("rotation was not followed") };
    advance(61_000);
    let cycle = c.run_replica_sync(credentials, third.clone(), true, true).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.pending, 0);
}

#[test]
#[ignore]
fn admission_during_install_needs_approval() {
    let (a, mac, dir, group) = creator();
    let (c, third) = second(&dir, "c");
    let (_, joined, backup) = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    let preview = |answers| joined.join_replica_preview(c.clone(), backup.clone(), answers, third.clone()).unwrap();
    let answers = map_profile(&preview("{}".into()));
    let approved = preview(answers.clone());
    assert!(approved.readiness);
    let (b, other) = second(&dir, "b");
    admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let result = joined.install_replica(c.clone(), backup, approved.approval, answers, third.clone());
    assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. })), "{result:?}");
    assert!(!c.replica_active());
}

fn switch_epoch(store: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction) {
    remove_and_switch(store, mac, group, &[]);
}

fn remove_and_switch(store: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction, lost: &[Device]) {
    use ararat_core::sync::{membership::RecoverySelection, replica::RotationStep};
    advance(61_000);
    let current = restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    let transport = Platform(mac.clone());
    let client = current.client(&transport).unwrap().for_replica_pair();
    let keys = &current.device.keys;
    let epoch = &current.epoch;
    let content = &current.secrets.content;
    store.store.with_replica(|replica| {
        let now = client.time()?;
        let reviewed = epoch.roster().removal_candidates(lost, keys.candidate()?.id)?;
        let keep: Vec<_> = reviewed.iter().copied().filter(|id| !lost.contains(id)).collect();
        replica.prepare_rotation(&client, epoch, content, RecoverySelection {
            lost, keep: &keep,
        }, &reviewed)?;
        for _ in 0..1004 {
            let losing = mac.lose_reply.lock().unwrap().is_some();
            let step = replica.advance_rotation(&client, keys, epoch, content, &current.operator, now, false);
            if losing && mac.lose_reply.lock().unwrap().is_none() {
                assert!(step.is_err());
                return Ok(());
            }
            match step? {
                RotationStep::Committed(_) => return Ok(()),
                RotationStep::Pending | RotationStep::Staged(_) | RotationStep::Ready => (),
                _ => panic!("rotation did not commit"),
            }
        }
        panic!("rotation did not finish")
    }).unwrap();
    advance(61_000);
}

#[test]
#[ignore]
fn rotation_after_lost_commit() {
    install_after_rotation("lost");
}

#[test]
#[ignore]
fn rotation_after_unsent_commit() {
    install_after_rotation("unsent");
}

#[test]
#[ignore]
fn rotation_after_saved_receipt() {
    install_after_rotation("receipt");
}

fn install_after_rotation(interruption: &'static str) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let prior = peer.1.credential_bytes().unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true);
    assert_eq!(sync(prior.clone()).unwrap().pending, 0);
    advance(61_000);
    let before = tabs(&b);
    b.create_tab("w".into(), "https://before.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    let accepted = interruption != "unsent";
    if interruption == "lost" {
        *other.lose_reply.lock().unwrap() = Some("/commit".into());
    } else {
        let mut sent = false;
        *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
            sent |= url.ends_with("/commit");
            sent && url.ends_with(if accepted { "/page" } else { "/commit" })
        }));
    }
    assert!(sync(prior.clone()).is_err());
    other.before.lock().unwrap().take();
    assert_eq!(b.replica_pending().unwrap().sealed, 1);
    switch_epoch(&a, &mac, &group);
    let acks = other.ack_posts.load(SeqCst);
    let start = other.log.lock().unwrap().len();
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    if interruption == "receipt" {
        db.execute_batch("CREATE TRIGGER interrupt_install BEFORE INSERT ON sync_replica
            BEGIN SELECT RAISE(ABORT, 'interrupted'); END;").unwrap();
    }
    other.refuse_pin.store(!accepted, SeqCst);
    other.interrupt_pin.store(interruption == "lost", SeqCst);
    assert!(sync(prior.clone()).is_err());
    if interruption == "receipt" {
        db.execute_batch("DROP TRIGGER interrupt_install").unwrap();
    }
    other.refuse_pin.store(false, SeqCst);
    let reopened = open(&dir.join("b.sqlite"), other.clone());
    let sync = |keys| reopened.run_replica_sync(keys, other.clone(), true, true);
    let updated = || {
        let cycle = sync(prior.clone()).unwrap();
        let SyncReplicaProgress::Rotated { credentials } = cycle.progress else { panic!() };
        assert_eq!(cycle.pending, u64::from(!accepted));
        credentials
    };
    let new = updated();
    assert_eq!(updated(), new);
    assert_eq!(other.ack_posts.load(SeqCst), acks);
    assert_eq!(sync(new.clone()).unwrap().pending, 0);
    assert_eq!(sync(new).unwrap().pending, 0);
    assert_eq!(other.log.lock().unwrap()[start..].iter()
        .filter(|r| r.2.ends_with("/epochs/2/commit") && r.3 == 200).count(), usize::from(!accepted));
    assert!(tabs(&b).contains(&created));
}

#[test]
#[ignore]
fn sponsor_installs_before_clearing_rotation() {
    use ararat_core::sync::replica::RotationStatus;
    let (a, mac, _, group) = creator();
    let prior = group.credential_bytes().unwrap();
    switch_epoch(&a, &mac, &group);
    let status = || a.store.with_replica(|r| r.rotation_status(&group.device.keys)).unwrap();
    let Some(RotationStatus::Committed(hash)) = status() else { panic!() };
    let sync = |keys| a.run_replica_sync(keys, mac.clone(), true, true);
    mac.interrupt_pin.store(true, SeqCst);
    assert!(sync(prior.clone()).is_err());
    assert_eq!(status(), Some(RotationStatus::Committed(hash)));
    let SyncReplicaProgress::Rotated { credentials } = sync(prior.clone()).unwrap().progress else { panic!() };
    assert_eq!(status(), Some(RotationStatus::Committed(hash)));
    let SyncReplicaProgress::Rotated { credentials: again } = sync(prior).unwrap().progress else { panic!() };
    assert_eq!(credentials, again);
    assert_eq!(status(), Some(RotationStatus::Committed(hash)));
    assert_eq!(sync(credentials.clone()).unwrap().pending, 0);
    assert_eq!(status(), Some(RotationStatus::Unseen(hash)));
    assert_eq!(sync(credentials).unwrap().pending, 0);
    assert_eq!(status(), Some(RotationStatus::Unseen(hash)));
    a.store.with_replica(|r| r.rotation_phrase_seen(hash)).unwrap();
    assert_eq!(status(), None);
}

#[test]
#[ignore]
fn sponsor_installs_after_lost_switch() {
    use ararat_core::sync::replica::RotationStatus;
    let (a, mac, _, group) = creator();
    *mac.lose_reply.lock().unwrap() = Some("/switch".into());
    switch_epoch(&a, &mac, &group);
    let status = || a.store.with_replica(|r| r.rotation_status(&group.device.keys)).unwrap();
    assert_eq!(status(), Some(RotationStatus::Pending(Some(vec![]))));
    let sync = |keys| a.run_replica_sync(keys, mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = sync(group.credential_bytes().unwrap()).progress else { panic!() };
    assert_eq!(status(), Some(RotationStatus::Pending(Some(vec![]))));
    assert_eq!(sync(credentials).pending, 0);
    assert!(matches!(status(), Some(RotationStatus::Unseen(_))));
}

#[test]
#[ignore]
fn rotation_during_pairing() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let backup = dir.join("backup-b").display().to_string();
    let (_, joined, _) = admit(&a, &mac, &group, &b, &other, backup.clone());
    let id = joined.device.keys.candidate().unwrap().id;
    let credentials = joined.credential_bytes().unwrap();
    switch_epoch(&a, &mac, &group);
    let error = joined.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone()).err().unwrap();
    assert!(matches!(error, CoreError::Sync {kind: crate::SyncFailureKind::JoinChanged, ..}), "{error:?}");
    drop(b);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let current = b.restore_replica_join(credentials, other.clone()).unwrap();
    assert_eq!(current.epoch_number(), 2);
    assert_eq!(current.device.keys.candidate().unwrap().id, id);
    assert_eq!(current.epoch.roster().active_devices().len(), 2);
    assert_eq!(other.ack_posts.load(SeqCst), 0);
    let updated = current.credential_bytes().unwrap();
    install(&(b.clone(), current, backup), &other).unwrap();
    assert_eq!(b.run_replica_sync(updated, other, true, true).unwrap().pending, 0);
}

#[test]
#[ignore]
fn pairing_after_two_rotations_with_deletion() {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let before = tabs(&a);
    a.create_tab("w".into(), "https://deleted.test".into()).unwrap();
    let made = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    a.archive_item("w".into(), made.clone()).unwrap();
    let sync = |bytes| a.run_replica_sync(bytes, mac.clone(), true, true).unwrap();
    advance(61_000);
    assert_eq!(sync(keys.clone()).pending, 0);
    let confirmed: Vec<_> = a.replica_clear_archive_preview("w".into()).unwrap().into_iter().filter(|i| i.id == made).collect();
    assert_eq!(confirmed.len(), 1);
    a.confirm_replica_clear_archive("w".into(), confirmed).unwrap();
    assert_eq!(sync(keys.clone()).pending, 0);
    let (b, other) = second(&dir, "b");
    let backup = dir.join("backup-b").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    advance(61_000);
    let (channel, proof, device, link) = pair_offer(&a, &mac, &group, &b, &other);
    channel.admit_replica(a.clone(), proof, group.clone(), mac.clone()).unwrap();
    switch_epoch(&a, &mac, &group);
    let SyncReplicaProgress::Rotated { credentials } = sync(keys).progress else { panic!() };
    assert_eq!(sync(credentials.clone()).pending, 0);
    let next = restore_replica_group(credentials.clone(), mac.clone()).unwrap();
    switch_epoch(&a, &mac, &next);
    let SyncReplicaProgress::Rotated { credentials } = sync(credentials).progress else { panic!() };
    a.create_tab("w".into(), "https://later.test".into()).unwrap();
    assert_eq!(sync(credentials).pending, 0);
    let server = link.deployment;
    let paired = device.finish_pairing(b.clone(), server.origin, server.generation, server.operator, link.rendezvous, other.clone()).unwrap();
    assert_eq!(paired.epoch_number(), 3);
    assert_eq!(paired.epoch.roster().active_devices().len(), 2);
    install(&(b.clone(), paired, backup), &other).unwrap();
    assert!(!tabs(&b).contains(&made));
    assert!(tabs(&a).iter().all(|id| tabs(&b).contains(id)));
}

#[test]
#[ignore]
fn rotation_resumes_after_disconnect_and_daily_limit() {
    let (a, mac, _, group) = creator();
    let keys = group.credential_bytes().unwrap();
    switch_epoch(&a, &mac, &group);
    let sync = || a.run_replica_sync(keys.clone(), mac.clone(), true, true);
    let acks = mac.ack_posts.load(SeqCst);
    let mut sent = 0;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/base") { sent += 1; }
        sent == 2
    }));
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let received = chunks.clone();
    let platform = Arc::downgrade(&mac);
    let delay = 86400 - NOW.load(SeqCst) / 1000 % 86400;
    assert!(delay > 60);
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if url.ends_with("/base") && status == 200 {
            let request = decode(body, 256).unwrap();
            let index = u64::try_from(request.as_array().unwrap()[1].as_integer().unwrap()).unwrap();
            let mut seen = received.lock().unwrap();
            seen.push(index);
            if seen.len() == 2 {
                platform.upgrade().unwrap().throttle.lock().unwrap().replace(("base", SyncHttpResponse {
                    status: 429, retry_after: Some(delay), body: encode(&array([uint(429), uint(delay)])),
                }));
            }
        }
    }));
    let error = sync().err().unwrap();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. }), "{error:?}");
    mac.before.lock().unwrap().take();
    assert_eq!(*chunks.lock().unwrap(), [0]);
    a.create_tab("w".into(), "https://during.test".into()).unwrap();
    let error = sync().err().unwrap();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(s) }, .. } if s == delay), "{error:?}");
    assert_eq!(*chunks.lock().unwrap(), [0, 1]);
    advance((delay + 1) * 1000);
    let SyncReplicaProgress::Rotated { credentials } = sync().unwrap().progress else { panic!() };
    assert_eq!(*chunks.lock().unwrap(), [0, 1, 2]);
    assert_eq!(mac.ack_posts.load(SeqCst), acks);
    assert_eq!(a.run_replica_sync(credentials, mac.clone(), true, true).unwrap().pending, 0);
}

#[test]
#[ignore]
fn rotation_restarts_after_second_switch() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let prior = peer.1.credential_bytes().unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true);
    assert_eq!(sync(prior.clone()).unwrap().pending, 0);
    switch_epoch(&a, &mac, &group);
    let mut sent = 0;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/base") { sent += 1; }
        sent == 2
    }));
    let error = sync(prior.clone()).err().unwrap();
    assert!(matches!(error, CoreError::Sync {kind: crate::SyncFailureKind::TemporaryNetwork, ..}));
    other.before.lock().unwrap().take();
    let run = |keys| a.run_replica_sync(keys, mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = run(group.credential_bytes().unwrap()).progress else { panic!() };
    let before = tabs(&a);
    a.create_tab("w".into(), "https://between.test".into()).unwrap();
    let id = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    assert_eq!(run(credentials.clone()).pending, 0);
    let next = restore_replica_group(credentials, mac.clone()).unwrap();
    switch_epoch(&a, &mac, &next);
    let SyncReplicaProgress::Rotated { credentials } = sync(prior).unwrap().progress else { panic!() };
    assert_eq!(restore_replica_group(credentials.clone(), other.clone()).unwrap().epoch_number(), 3);
    assert_eq!(sync(credentials).unwrap().pending, 0);
    assert!(tabs(&b).contains(&id));
}

#[test]
#[ignore]
fn rotation_page_budget_resumes_at_midnight() {
    let (a, mac, _, group) = creator();
    switch_epoch(&a, &mac, &group);
    let platform = Arc::downgrade(&mac);
    let mut once = true;
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if once && status == 200 && url.ends_with("/epochs/2/ack") {
            once = false;
            platform.upgrade().unwrap().page_limit.lock().unwrap().replace(0);
        }
    }));
    let run = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true);
    let error = run().err().unwrap();
    let delay = 86400 - NOW.load(SeqCst) / 1000 % 86400;
    assert!(matches!(error, CoreError::Sync {kind: crate::SyncFailureKind::RelayBusy {retry_after: Some(s)}, ..} if s == delay), "{error:?}");
    advance((delay + 1) * 1000);
    assert!(matches!(run().unwrap().progress, SyncReplicaProgress::Rotated { .. }));
}

#[test]
#[ignore]
fn restore_after_removal() { pending_restore(true, false); }

#[test]
#[ignore]
fn restore_expires_after_removal() { pending_restore(true, true); }

#[test]
#[ignore]
fn restore_first_blocked_by_rotation() { pending_restore(false, true); }

fn pending_restore(receive: bool, expire: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let (c, third) = second(&dir, "c");
    let removed = admit(&a, &mac, &group, &c, &third, dir.join("backup-c").display().to_string());
    install(&removed, &third).unwrap();
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let prior = peer.1.credential_bytes().unwrap();
    let key = Key::v1("future", "undo");
    let edit = |store: &WorkspaceStore, verb| store.store.with_replica(|r| r.queue(vec![Operation {
        key: key.clone(), verb, body: (verb != Verb::Delete).then(|| b"true".to_vec()),
    }], vec![])).unwrap();
    let send = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    advance(61_000);
    edit(&a, Verb::Create);
    assert_eq!(send().pending, 0);
    let reports = Arc::new(Mutex::new(Vec::new()));
    let observed = reports.clone();
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, raw, status| {
        if status == 200 && (url.ends_with("/commit") || url.ends_with("/ack") && raw != encode(&Value::Null)) {
            observed.lock().unwrap().push((url.ends_with("/commit"), decode(raw, 2 * LOG_LIMIT).unwrap()));
        }
    }));
    assert_eq!(b.run_replica_sync(prior.clone(), other.clone(), true, true).unwrap().pending, 0);
    assert_eq!(b.run_replica_sync(prior.clone(), other.clone(), true, true).unwrap().pending, 0);
    let prior_ack = array(&array(&reports.lock().unwrap().iter().rev().find(|(commit, _)| !*commit).unwrap().1)[0])[2].clone();
    reports.lock().unwrap().clear();
    edit(&a, Verb::Delete);
    assert_eq!(send().pending, 0);
    edit(&b, Verb::Restore);
    let deadline = |store: &WorkspaceStore| store.store.with_replica(|r| Ok(r.restore_deadline())).unwrap();
    let day = 86_400_000;
    let mut start = NOW.load(SeqCst) / 1000;
    if receive {
        *other.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
        assert!(b.run_replica_sync(prior.clone(), other.clone(), true, true).is_err());
        other.before.lock().unwrap().take();
        assert_eq!(deadline(&b), Some(start + 23 * day / 1000));
        advance(2 * day);
    }
    let gone = removed.1.device.keys.candidate().unwrap().id;
    remove_and_switch(&a, &mac, &group, &[gone]);
    let acks = other.ack_posts.load(SeqCst);
    let cycle = b.run_replica_sync(prior, other.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = cycle.progress else { panic!() };
    if !receive { start = NOW.load(SeqCst) / 1000; }
    let end = start + 23 * day / 1000;
    assert_eq!(deadline(&b), Some(end));
    assert_eq!(other.ack_posts.load(SeqCst), acks);
    let current = restore_replica_group(credentials.clone(), other.clone()).unwrap();
    assert_eq!(current.epoch.roster().active_devices().len(), 2);
    assert!(!current.epoch.roster().active_devices().iter().any(|(id, _)| *id == gone));
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(deadline(&b), Some(end));
    let run = || b.run_replica_sync(credentials.clone(), other.clone(), true, true).unwrap();
    let before = tabs(&b);
    b.create_tab("w".into(), "https://retained.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    if expire { advance(end * 1000 - NOW.load(SeqCst)); }
    assert_eq!(run().pending, 0);
    assert_eq!(run().pending, 0);
    assert_eq!(deadline(&b), None);
    assert_eq!(b.replica_notices().unwrap().restore.is_some(), expire);
    let name = ararat_core::sync::crypto::item::ItemKeys::new(&current.secrets.content, current.epoch.group(), 2).name("future", "undo");
    let reports = reports.lock().unwrap();
    fn array(v: &Value) -> &[Value] { v.as_array().unwrap() }
    let mut restores = 0;
    for (commit, value) in reports.iter() {
        if *commit {
            let batch = array(&array(&array(value)[0])[0])[0].clone();
            for read in array(&array(&batch)[4]) {
                if array(&read)[0] == bytes(name) {
                    assert_eq!(array(&array(&read)[2])[0], bytes(current.epoch.base()));
                    restores += 1;
                }
            }
        } else if !expire && restores == 0 {
            assert_eq!(array(&array(value)[0])[2], prior_ack);
        }
    }
    assert_eq!(restores, usize::from(!expire));
    drop(reports);
    let SyncReplicaProgress::Rotated { credentials: own } = send().progress else { panic!() };
    a.run_replica_sync(own, mac.clone(), true, true).unwrap();
    assert!(tabs(&a).contains(&created));
    for store in [&a, &b] {
        let rows = store.store.with_replica(|r| Ok(r.state().frontiers())).unwrap();
        assert_eq!(rows[&key].len(), 1);
        assert_eq!(rows[&key][0].operation.body.is_some(), !expire);
        if !expire { assert_eq!(rows[&key][0].dot.epoch, 2); }
    }
}

#[test]
#[ignore]
fn replica_replacement_after_lost_reply() { replace_copy(true, false); }

#[test]
#[ignore]
fn own_replacement_bootstrap() { interrupted_replacement(0, false); }

#[test]
#[ignore]
fn own_replacement_first_page() { interrupted_replacement(1, false); }

#[test]
#[ignore]
fn own_replacement_ack() { interrupted_replacement(2, false); }

#[test]
#[ignore]
fn own_replacement_last_page() { interrupted_replacement(3, false); }

#[test]
#[ignore]
fn own_replacement_lost_membership() { interrupted_replacement(1, true); }

fn interrupted_replacement(cut: usize, lost: bool) {
    let (a, mac, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut keys);
    drop(b);
    let other = Arc::new(Mac::default());
    let b = open(&dir.join("b.sqlite"), other.clone());
    let first = b.review_replica_replacement(kb.clone(), other.clone()).unwrap();
    kb = b.replace_replica_writer(kb, first, other.clone()).unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut keys);
    drop(a);
    let path = dir.join("a.sqlite");
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let created = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    assert!(review.reset.is_none());
    if lost { *copy.lose_reply.lock().unwrap() = Some("/membership".into()); }
    let mut submitted = false;
    let mut calls = 0;
    *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/membership") { submitted = true; return false; }
        if !submitted { return false; }
        if calls == cut {
            assert!(url.split('?').next().unwrap().ends_with(["/bootstrap", "/page", "/ack", "/page"][cut]), "{url}");
        }
        calls += 1;
        calls > cut
    }));
    assert!(restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).is_err());
    assert!(copy.lose_reply.lock().unwrap().is_none());
    copy.before.lock().unwrap().take();
    drop(restored);
    let restored = open(&path, copy.clone());
    assert_eq!(restored.replica_retired().unwrap(), cut > 0);
    if cut > 0 {
        assert_eq!(restored.active_replica_replacement().unwrap(), Some(review.new_device.clone()));
    }
    assert!(!tabs(&b).contains(&created));
    let mut new = restored.replace_replica_writer(keys, review.clone(), copy.clone()).unwrap();
    assert_eq!(sync_credential_device(new.clone()).unwrap(), review.new_device);
    assert_eq!(restored.replica_pending().unwrap().edits, 1);
    for _ in 0..2 {
        settle_copy(&restored, &copy, &mut new);
        settle_copy(&b, &other, &mut kb);
    }
    assert!(tabs(&b).contains(&created));
    split_test::same_contents(&restored, &b);
    let log = copy.log.lock().unwrap();
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/membership")).count(), 1);
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn phrase_after_quit() { reopened_phrase(false); }

#[test]
#[ignore]
fn phrase_after_page_limit() { reopened_phrase(true); }

fn reopened_phrase(limited: bool) {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let review = a.review_replica_rotation(keys.clone(), vec![], mac.clone()).unwrap();
    a.prepare_replica_rotation(keys.clone(), review, vec![], mac.clone()).unwrap();
    *mac.lose_reply.lock().unwrap() = Some("/switch".into());
    drop(a);
    let reopen = || open(&dir.join("a.sqlite"), mac.clone());
    for _ in 0..20 {
        let w = reopen();
        let step = w.advance_replica_rotation(keys.clone(), false, mac.clone());
        if mac.lose_reply.lock().unwrap().is_none() { break; }
        step.unwrap();
        advance(2000);
    }
    assert!(mac.lose_reply.lock().unwrap().is_none());
    let sync = |k| reopen().run_replica_sync(k, mac.clone(), true, true).unwrap().progress;
    let SyncReplicaProgress::Rotated { credentials } = sync(keys) else { panic!() };
    let status = || reopen().replica_rotation_status(credentials.clone()).unwrap();
    assert!(matches!(status(), SyncReplicaRotation::Pending { .. }));
    if limited {
        mac.page_limit.lock().unwrap().replace(0);
        assert!(matches!(sync(credentials.clone()), SyncReplicaProgress::Wait { .. }));
        assert!(matches!(status(), SyncReplicaRotation::Unseen { .. }));
        NOW.store((NOW.load(SeqCst) / 86_400_000 + 1) * 86_400_000, SeqCst);
    }
    assert!(matches!(sync(credentials.clone()), SyncReplicaProgress::Current));
    let SyncReplicaRotation::Unseen { hash } = status() else { panic!() };
    let phrase = reopen().replica_phrase(credentials.clone(), Some(hash.clone()), mac.clone()).unwrap();
    assert!(phrase != group.recovery_phrase().unwrap());
    reopen().replica_phrase_seen(hash).unwrap();
    assert!(matches!(status(), SyncReplicaRotation::Idle));
}

#[test]
#[ignore]
fn daily_replacement_rejoin() { replacement_limit(true); }

#[test]
#[ignore]
fn daily_replacement_sync() { replacement_limit(false); }

fn replacement_limit(rejoin: bool) {
    let (a, mac, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut keys);
    let mut source = dir.join("a.sqlite");
    let mut live = (a, mac);
    for n in 1..=3 {
        let path = dir.join(format!("restored{n}.sqlite"));
        rusqlite::Connection::open(&source).unwrap().execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
        let copy = Arc::new(Mac::default());
        *copy.relay.lock().unwrap() = live.1.relay_clock();
        let restored = open(&path, copy.clone());
        let before = tabs(&restored);
        restored.create_tab("w".into(), format!("https://pending-{n}.test")).unwrap();
        let item = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
        let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
        assert!(review.reset.is_none());
        if n < 3 {
            keys = restored.replace_replica_writer(keys, review, copy.clone()).unwrap();
            settle_copy(&restored, &copy, &mut keys);
            settle_copy(&b, &other, &mut kb);
            live = (restored, copy);
            source = path;
            continue;
        }
        let day = || NOW.load(SeqCst) / 86_400_000;
        let today = day();
        let retry = || restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).unwrap_err();
        let busy = |error| matches!(error, CoreError::Sync {
            kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(61..=86400) }, ..
        });
        assert!(busy(retry()));
        assert!(!tabs(&b).contains(&item));
        advance(61_000);
        if rejoin {
            let start = copy.log.lock().unwrap().len();
            let check = restored.review_replica_replacement(keys.clone(), copy.clone());
            eprintln!("review after one minute: {:?}, requests {}", check.as_ref().map(|_| ()), copy.log.lock().unwrap().len() - start);
            let current = restore_replica_group(kb.clone(), other.clone()).unwrap();
            remove_and_switch(&b, &other, &current, &[sync_fixed(review.old_device.clone()).unwrap()]);
            settle_copy(&b, &other, &mut kb);
            let error = retry();
            eprintln!("resume after removal: {error}");
            assert!(restored.replica_retired().unwrap(), "{error}");
            assert!(error.to_string().contains("Signed roster no longer admits this device"));
            let current = restore_replica_group(kb.clone(), other.clone()).unwrap();
            let peer = admit(&b, &other, &current, &restored, &copy, dir.join("again").display().to_string());
            install(&peer, &copy).unwrap();
            let mut new = peer.1.credential_bytes().unwrap();
            settle_copy(&restored, &copy, &mut new);
            settle_copy(&b, &other, &mut kb);
            assert!(tabs(&b).contains(&item));
            check.unwrap();
        } else {
            assert!(busy(retry()));
            live.0.create_tab("w".into(), "https://sent.test".into()).unwrap();
            b.create_tab("w".into(), "https://received.test".into()).unwrap();
            for _ in 0..2 {
                settle_copy(&live.0, &live.1, &mut keys);
                settle_copy(&b, &other, &mut kb);
            }
            assert_eq!(tabs(&b).len(), before.len() + 2);
            split_test::same_contents(&b, &live.0);
            assert_eq!(restored.replica_pending().unwrap().edits, 1);
        }
        assert_eq!(day(), today);
        return;
    }
}

#[test]
#[ignore]
fn replica_replacement_without_pins() { replace_copy(false, false); }

#[test]
#[ignore]
fn replica_replacement_before_rotation() { replace_copy(true, true); }

#[test]
#[ignore]
fn replica_replacement_sync_before_rotation() { replace_copy_after_sync(true, true, true); }

#[test]
#[ignore]
fn copy_after_phrase() { rotated_copy("phrase"); }

#[test]
#[ignore]
fn copy_after_remove() { rotated_copy("remove"); }

#[test]
#[ignore]
fn copy_after_twice() { rotated_copy("twice"); }

#[test]
#[ignore]
fn copy_after_edit() { rotated_copy("edit"); }

#[test]
#[ignore]
fn copy_after_delete() { rotated_copy("delete"); }

#[test]
#[ignore]
fn copy_after_old_lost() { rotated_copy("old_lost"); }

#[test]
#[ignore]
fn copy_after_rotated_lost() { rotated_copy("rotated_lost"); }

#[test]
#[ignore]
fn copy_resume_accepted_none() { resume_copy("accepted", "none"); }

#[test]
#[ignore]
fn copy_resume_accepted_same() { resume_copy("accepted", "same"); }

#[test]
#[ignore]
fn copy_resume_accepted_live() { resume_copy("accepted", "live"); }

#[test]
#[ignore]
fn copy_resume_installed_rotated() { resume_copy("installed", "rotated"); }

#[test]
#[ignore]
fn copy_resume_installed_none() { resume_copy("installed", "none"); }

#[test]
#[ignore]
fn copy_resume_installed_same() { resume_copy("installed", "same"); }

#[test]
#[ignore]
fn copy_resume_installed_live() { resume_copy("installed", "live"); }

#[test]
#[ignore]
fn copy_resume_replaced_none() { resume_copy("replaced", "none"); }

#[test]
#[ignore]
fn copy_resume_replaced_same() { resume_copy("replaced", "same"); }

#[test]
#[ignore]
fn copy_resume_replaced_live() { resume_copy("replaced", "live"); }

#[test]
#[ignore]
fn copy_resume_again_none() { resume_copy("again", "none"); }

#[test]
#[ignore]
fn copy_resume_again_same() { resume_copy("again", "same"); }

#[test]
#[ignore]
fn copy_resume_again_newpin() { resume_copy("again", "newpin"); }

#[test]
#[ignore]
fn copy_resume_again_removed() { resume_copy("again", "removed"); }

#[test]
#[ignore]
fn copy_chain_twice() { resume_copy("chain", "twice"); }

#[test]
#[ignore]
fn copy_chain_third() { resume_copy("chain", "third"); }

#[test]
#[ignore]
fn copy_chain_removed() { resume_copy("chain", "removed"); }

fn resume_copy(stage: &str, pin: &str) {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut ka);
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let keys = kb.clone();
    let copy = Arc::new(Mac::default());
    if pin == "live" {
        b.create_tab("w".into(), "https://newer.test".into()).unwrap();
        settle_copy(&b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
    }
    if matches!(pin, "same" | "live") { *copy.pins.lock().unwrap() = other.pins.lock().unwrap().clone(); }
    let restored = open(&path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let created = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    if pin == "rotated" {
        switch_epoch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap());
        settle_copy(&a, &mac, &mut ka);
    }
    if stage == "chain" {
        let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
        copy.roster.lock().unwrap().take();
        let mut sent = false;
        *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
            sent |= url.ends_with("/membership");
            sent && url.ends_with("/page")
        }));
        assert!(restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).is_err());
        copy.before.lock().unwrap().take();
        assert_eq!(restored.active_replica_replacement().unwrap(), Some(review.new_device.clone()));
        copy.roster.lock().unwrap().take();
        drop(restored);
        let winner = Arc::new(Mac::default());
        let writer = open(&dir.join("b.sqlite"), winner.clone());
        let mut current = writer.replace_replica_writer(keys.clone(), review.clone(), winner.clone()).unwrap();
        let candidate = restore_replica_group(current.clone(), winner.clone()).unwrap();
        let branch = ararat_core::sync::membership::Proposal::replace(&candidate.epoch, &candidate.secrets,
            &candidate.device.keys, &DeviceKeys::generate().unwrap(), None).unwrap();
        settle_copy(&writer, &winner, &mut current);
        settle_copy(&a, &mac, &mut ka);
        if pin == "removed" {
            remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(),
                &[sync_fixed(review.new_device.clone()).unwrap()]);
            settle_copy(&a, &mac, &mut ka);
        } else {
            drop(writer);
            for _ in 0..if pin == "third" { 2 } else { 1 } {
                advance(86_400_000);
                let fresh = Arc::new(Mac::default());
                let w = open(&dir.join("b.sqlite"), fresh.clone());
                let next = w.review_replica_replacement(current.clone(), fresh.clone()).unwrap();
                current = w.replace_replica_writer(current, next, fresh.clone()).unwrap();
                settle_copy(&w, &fresh, &mut current);
                settle_copy(&a, &mac, &mut ka);
            }
        }
        let restored = open(&path, copy.clone());
        let retry = || restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).unwrap_err();
        let saved_pin = copy.pins.lock().unwrap().clone();
        let error = retry();
        assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. }), "{error}");
        assert!(error.to_string().contains(if pin == "removed" { "Signed roster no longer" } else { "Writer replaced" }));
        assert_eq!(restored.active_replica_replacement().unwrap(), None);
        assert_eq!(*copy.pins.lock().unwrap(), saved_pin);
        assert_eq!(restored.replica_pending().unwrap().edits, 1);
        drop(restored);
        let restored = open(&path, copy.clone());
        assert!(restored.replica_retired().unwrap());
        assert_eq!(restored.active_replica_replacement().unwrap(), None);
        assert_eq!(restored.replica_writer_identity(keys.clone()).unwrap().removed, pin == "removed");
        assert!(tabs(&restored).contains(&created));
        assert!(!tabs(&a).contains(&created));
        let proof = || -> Vec<u8> {
            rusqlite::Connection::open(&path).unwrap().query_row("SELECT proof FROM sync_retirement WHERE slot=1", [], |r| r.get(0)).unwrap()
        };
        let saved = proof();
        let stale = winner.roster.lock().unwrap().take().unwrap();
        let mut fork = decode(&stale, LOG_LIMIT).unwrap();
        let fields = fork.as_array_mut().unwrap();
        fields[1] = bytes(ararat_core::sync::crypto::digest(&branch.roster));
        fields[2].as_array_mut().unwrap().push(bytes(branch.roster));
        fields[3] = Value::Null;
        let latest = copy.roster.lock().unwrap().take().unwrap();
        let mut missing = decode(&latest, LOG_LIMIT).unwrap();
        missing.as_array_mut().unwrap()[2].as_array_mut().unwrap().remove(1);
        let mut invalid = decode(&latest, LOG_LIMIT).unwrap();
        let entries = invalid.as_array_mut().unwrap()[2].as_array_mut().unwrap();
        let mut entry = entries[1].as_bytes().unwrap().clone();
        *entry.last_mut().unwrap() ^= 1;
        entries[1] = bytes(entry);
        for body in [stale, encode(&fork), encode(&missing), encode(&invalid)] {
            *copy.roster.lock().unwrap() = Some(body);
            copy.replay.store(true, SeqCst);
            let error = restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).unwrap_err();
            assert!(error.to_string().contains("Roster does not extend saved retirement") ||
                error.to_string().contains("Invalid replacement history"), "{error}");
            assert!(!copy.replay.load(SeqCst));
            assert_eq!(proof(), saved);
            assert_eq!(*copy.pins.lock().unwrap(), saved_pin);
            assert_eq!(restored.active_replica_replacement().unwrap(), None);
            assert_eq!(restored.replica_pending().unwrap().edits, 1);
        }
        let current = restore_replica_group(ka.clone(), mac.clone()).unwrap();
        let peer = admit(&a, &mac, &current, &restored, &copy, dir.join("rejoin").display().to_string());
        install(&peer, &copy).unwrap();
        let mut new = peer.1.credential_bytes().unwrap();
        for _ in 0..2 {
            settle_copy(&restored, &copy, &mut new);
            settle_copy(&a, &mac, &mut ka);
        }
        assert!(tabs(&a).contains(&created));
        assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
        return;
    }
    let mut first = None;
    let mut new = if matches!(stage, "accepted" | "installed") {
        let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
        copy.refuse_pin.store(stage == "accepted", SeqCst);
        let submitted = restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone());
        assert_eq!(submitted.is_err(), stage == "accepted");
        copy.refuse_pin.store(false, SeqCst);
        drop(restored);
        settle_copy(&a, &mac, &mut ka);
        switch_epoch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap());
        settle_copy(&a, &mac, &mut ka);
        let restored = open(&path, copy.clone());
        let resumed = restored.replace_replica_writer(keys, review.clone(), copy.clone()).unwrap();
        assert_eq!(sync_credential_device(resumed.clone()).unwrap(), review.new_device);
        let installed = restored.store.with_replica(|r| r.installed_epoch()).unwrap();
        assert_eq!(serde_json::from_slice::<serde_json::Value>(&resumed).unwrap()["epoch"].as_u64().unwrap(), installed);
        assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/membership") && r.3 == 200).count(), 1);
        resumed
    } else {
        let m = Arc::new(Mac::default());
        let winner = open(&dir.join("b.sqlite"), m.clone());
        let review = winner.review_replica_replacement(keys.clone(), m.clone()).unwrap();
        let mut replaced = winner.replace_replica_writer(keys.clone(), review.clone(), m.clone()).unwrap();
        settle_copy(&winner, &m, &mut replaced);
        settle_copy(&a, &mac, &mut ka);
        if matches!(pin, "newpin" | "removed") { *copy.pins.lock().unwrap() = m.pins.lock().unwrap().clone(); }
        if pin == "removed" {
            remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(),
                &[sync_fixed(review.new_device).unwrap()]);
            settle_copy(&a, &mac, &mut ka);
        }
        let saved = if stage == "again" { replaced.clone() } else { keys };
        copy.deny_bootstrap.store(403, SeqCst);
        assert!(restored.review_replica_replacement(saved.clone(), copy.clone()).is_err());
        assert!(!restored.replica_retired().unwrap_or(false));
        copy.deny_bootstrap.store(0, SeqCst);
        let prior = copy.pins.lock().unwrap().replace(mac.pins.lock().unwrap().clone().unwrap());
        assert!(restored.review_replica_replacement(saved.clone(), copy.clone()).is_err());
        *copy.pins.lock().unwrap() = prior;
        assert!(!restored.replica_retired().unwrap_or(false));
        if (stage, pin) == ("again", "newpin") {
            let review = restored.review_replica_replacement(saved.clone(), copy.clone()).unwrap();
            assert_eq!(review.reset.as_ref().unwrap().edits, 1);
            assert!(tabs(&restored).contains(&created));
            let mut new = restored.replace_replica_writer(saved, review, copy.clone()).unwrap();
            for _ in 0..2 {
                settle_copy(&restored, &copy, &mut new);
                settle_copy(&a, &mac, &mut ka);
            }
            assert!(!tabs(&restored).contains(&created) && !tabs(&a).contains(&created));
            split_test::same_contents(&a, &restored);
            return;
        }
        assert!(matches!(restored.review_replica_replacement(saved, copy.clone()),
            Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
        drop(restored);
        let restored = open(&path, copy.clone());
        assert!(restored.replica_retired().unwrap());
        assert!(tabs(&restored).contains(&created));
        let current = restore_replica_group(ka.clone(), mac.clone()).unwrap();
        let peer = admit(&a, &mac, &current, &restored, &copy, dir.join("rejoin").display().to_string());
        copy.interrupt_pin.store(true, SeqCst);
        assert!(install(&peer, &copy).is_err());
        assert!(!copy.interrupt_pin.load(SeqCst));
        if pin != "removed" { first = Some((winner, m, replaced)); }
        peer.1.credential_bytes().unwrap()
    };
    let restored = open(&path, copy.clone());
    assert!(!restored.replica_retired().unwrap());
    for _ in 0..2 {
        settle_copy(&restored, &copy, &mut new);
        settle_copy(&a, &mac, &mut ka);
        if let Some((w, m, k)) = &mut first { settle_copy(w, m, k); }
    }
    assert!(tabs(&a).contains(&created));
    split_test::same_contents(&a, &restored);
    if let Some((w, _, _)) = first { split_test::same_contents(&a, &w); }
    assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn third_database_restore() { restore_ancestor("third"); }

#[test]
#[ignore]
fn restore_after_rejoining() { restore_ancestor("removed"); }

#[test]
#[ignore]
fn restore_after_two_replacements() { restore_ancestor("twice"); }

fn restore_ancestor(stage: &str) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let current = |keys: &Vec<u8>| restore_replica_group(keys.clone(), owner.clone()).unwrap();
    let (b, mac) = second(&dir, "b");
    let enroll = |w: &Arc<WorkspaceStore>, m: &Arc<Mac>, keys: &mut Vec<u8>, name: &str| {
        let peer = admit(&a, &owner, &current(keys), w, m, dir.join(name).display().to_string());
        install(&peer, m).unwrap();
        let mut saved = peer.1.credential_bytes().unwrap();
        settle_copy(w, m, &mut saved);
        settle_copy(&a, &owner, keys);
        saved
    };
    let mut kb = enroll(&b, &mac, &mut ka, "before-b");
    let (other, third) = second(&dir, "other");
    let mut kc = enroll(&other, &third, &mut ka, "before-other");
    let third_pin = third.pins.lock().unwrap().clone();
    settle_copy(&b, &mac, &mut kb);
    restore_replica_group(kb.clone(), mac.clone()).unwrap();
    let path = dir.join("b.sqlite");
    let restore = |name: &str, m: &Arc<Mac>| {
        let dest = dir.join(name);
        rusqlite::Connection::open(&path).unwrap().execute("VACUUM INTO ?1", [dest.to_str().unwrap()]).unwrap();
        open(&dest, m.clone())
    };
    let replace = |w: &WorkspaceStore, m: &Arc<Mac>, keys: &mut Vec<u8>| {
        let review = w.review_replica_replacement(keys.clone(), m.clone()).unwrap();
        *keys = w.replace_replica_writer(keys.clone(), review, m.clone()).unwrap();
        settle_copy(w, m, keys);
    };
    let reports = |w: &WorkspaceStore, keys: &Vec<u8>, m: &Arc<Mac>, expected: &str| {
        let error = w.review_replica_replacement(keys.clone(), m.clone()).err().unwrap();
        assert!(matches!(&error, CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired } if message == expected), "{error}");
        assert!(w.replica_retired().unwrap());
    };
    let copy = Arc::new(Mac::default());
    let first = restore("first.sqlite", &copy);
    if stage == "removed" {
        remove_and_switch(&a, &owner, &current(&ka), &[sync_fixed(sync_credential_device(kb.clone()).unwrap()).unwrap()]);
        settle_copy(&a, &owner, &mut ka);
        reports(&first, &kb, &copy, "Signed roster no longer admits this device");
        kb = enroll(&first, &copy, &mut ka, "rejoin");
    } else {
        replace(&first, &copy, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        if stage == "twice" {
            let fresh = Arc::new(Mac::default());
            let next = open(&dir.join("first.sqlite"), fresh.clone());
            replace(&next, &fresh, &mut kb);
            settle_copy(&a, &owner, &mut ka);
            *copy.pins.lock().unwrap() = fresh.pins.lock().unwrap().clone();
        } else {
            replace(&restore("second.sqlite", &copy), &copy, &mut kb);
            settle_copy(&a, &owner, &mut ka);
            remove_and_switch(&a, &owner, &current(&ka), &[sync_fixed(sync_credential_device(kb.clone()).unwrap()).unwrap()]);
            settle_copy(&a, &owner, &mut ka);
            let removed = restore("removed.sqlite", &copy);
            reports(&removed, &kb, &copy, "Signed roster no longer admits this device");
            kb = enroll(&removed, &copy, &mut ka, "rejoin");
            settle_copy(&other, &third, &mut kc);
            advance(86_400_000);
        }
    }
    let writer = restore("restored.sqlite", &copy);
    let saved = copy.pins.lock().unwrap().clone();
    let refused = |keys: Vec<u8>| {
        assert!(writer.review_replica_replacement(keys, copy.clone()).is_err());
        assert!(!writer.replica_retired().unwrap_or(false));
    };
    copy.deny_bootstrap.store(403, SeqCst);
    refused(kb.clone());
    copy.deny_bootstrap.store(0, SeqCst);
    *copy.roster.lock().unwrap() = mac.roster.lock().unwrap().clone();
    copy.replay.store(true, SeqCst);
    refused(kb.clone());
    assert!(!copy.replay.load(SeqCst));
    if stage == "third" {
        let next = Arc::new(Mac::default());
        replace(&open(&dir.join("other.sqlite"), next.clone()), &next, &mut kc);
        settle_copy(&a, &owner, &mut ka);
        let wrong_pins = [owner.pins.lock().unwrap().clone(), third_pin, next.pins.lock().unwrap().clone(),
                    mac.pins.lock().unwrap().clone(), Some(vec![0])];
        for pin in wrong_pins {
            *copy.pins.lock().unwrap() = Some(pin.unwrap());
            refused(kb.clone());
        }
        *copy.pins.lock().unwrap() = saved;
        for field in ["group", "generation"] {
            let mut wrong: serde_json::Value = serde_json::from_slice(&kb).unwrap();
            wrong[field][0] = (wrong[field][0].as_u64().unwrap() ^ 1).into();
            refused(serde_json::to_vec(&wrong).unwrap());
        }
        let missing = Arc::new(Mac::default());
        let no_pin = restore("no-pin.sqlite", &missing);
        assert!(no_pin.review_replica_replacement(kb.clone(), missing).is_err());
        assert!(no_pin.replica_retired().unwrap());
    }
    let before = tabs(&writer);
    writer.create_tab("w".into(), "https://restored.test".into()).unwrap();
    let local = tabs(&writer).into_iter().find(|id| !before.contains(id)).unwrap();
    assert!(writer.run_replica_sync(kb.clone(), copy.clone(), true, true).is_err());
    if stage == "twice" {
        advance(86_400_000);
        replace(&writer, &copy, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        assert!(tabs(&writer).contains(&local) && tabs(&a).contains(&local));
        return;
    }
    reports(&writer, &kb, &copy, "Writer replaced");
    drop(writer);
    let writer = open(&dir.join("restored.sqlite"), copy.clone());
    assert!(writer.replica_retired().unwrap());
    assert!(tabs(&writer).contains(&local));
    enroll(&writer, &copy, &mut ka, "final");
    assert!(tabs(&a).contains(&local));
}

fn settle_copy(store: &WorkspaceStore, mac: &Arc<Mac>, keys: &mut Vec<u8>) {
    for _ in 0..20 {
        advance(61_000);
        let step = store.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap();
        match step.progress {
            SyncReplicaProgress::Rotated { credentials } => *keys = credentials,
            SyncReplicaProgress::Current if step.pending == 0 => return,
            _ => (),
        }
    }
    panic!("sync did not converge");
}

#[test]
#[ignore]
fn copy_before_own_rotation() { own_rotation_copy(true, false); }

#[test]
#[ignore]
fn copy_after_own_rotation_keeps_the_notice() {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    settle_copy(&a, &mac, &mut ka);
    remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(), &[]);
    settle_copy(&a, &mac, &mut ka);
    let unseen = |c: &WorkspaceStore, k: &Vec<u8>| match c.replica_rotation_status(k.clone()).unwrap() {
        SyncReplicaRotation::Unseen { hash } => Some(hash),
        _ => None,
    };
    let hash = unseen(&a, &ka).unwrap();
    a.store.flush().unwrap();
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    let approved = restored.review_replica_replacement(ka.clone(), copy.clone()).unwrap();
    let new = restored.replace_replica_writer(ka, approved, copy.clone()).unwrap();
    assert_eq!(unseen(&restored, &new), Some(hash));
}

#[test]
#[ignore]
fn copy_after_own_rotation_drops_an_old_notice() {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&joined, &other).unwrap();
    let mut kb = joined.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut ka);
    let switch = |w: &Arc<WorkspaceStore>, m: &Arc<Mac>, k: &Vec<u8>| {
        remove_and_switch(w, m, &restore_replica_group(k.clone(), m.clone()).unwrap(), &[]);
    };
    switch(&a, &mac, &ka);
    settle_copy(&a, &mac, &mut ka);
    settle_copy(&b, &other, &mut kb);
    a.store.flush().unwrap();
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    let approved = restored.review_replica_replacement(ka.clone(), copy.clone()).unwrap();
    let mut admitted = false;
    *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
        admitted |= url.ends_with("/membership");
        admitted && url.ends_with("/page")
    }));
    assert!(restored.replace_replica_writer(ka.clone(), approved.clone(), copy.clone()).is_err());
    copy.before.lock().unwrap().take();
    settle_copy(&b, &other, &mut kb);
    switch(&b, &other, &kb);
    settle_copy(&b, &other, &mut kb);
    let mut new = restored.replace_replica_writer(ka, approved, copy.clone()).unwrap();
    settle_copy(&restored, &copy, &mut new);
    assert!(matches!(restored.replica_rotation_status(new.clone()).unwrap(), SyncReplicaRotation::Idle));
    restored.replica_phrase(new, None, copy).unwrap();
}

type Moment = Box<dyn FnMut() + Send>;
struct ChangedPage { copy: Arc<Mac>, starts: Arc<AtomicUsize>, tails: Arc<Mutex<Vec<u64>>> }
impl ChangedPage {
    fn arm(&self, passed: usize, refusals: usize, after_admission: bool, change: Moment) {
        self.starts.store(0, SeqCst);
        self.tails.lock().unwrap().clear();
        let (starts, tails, left, admitted, change) = (self.starts.clone(), self.tails.clone(), AtomicUsize::new(refusals),
            std::sync::atomic::AtomicBool::new(!after_admission), Mutex::new(change));
        *self.copy.reply.lock().unwrap() = Some(Box::new(move |q| {
            let ask = decode(&q.body, LOG_LIMIT).ok();
            let after = ask.as_ref().and_then(|v| v.as_array()?.first()?.as_integer()).map(|n| u64::try_from(n).unwrap());
            if q.url.ends_with("/page") && admitted.load(SeqCst) {
                if ask == Some(array([text("start")])) { starts.fetch_add(1, SeqCst); }
                if let Some(after) = after {
                    let mut tails = tails.lock().unwrap();
                    tails.push(after);
                    let refusing = tails.len() > passed;
                    drop(tails);
                    if refusing && left.fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1)).is_ok() {
                        change.lock().unwrap()();
                        return (409, Value::Null);
                    }
                }
            }
            let (status, body, _) = send(&q.method, &q.url, q.headers.clone().into_iter().collect(), &q.body);
            if q.url.ends_with("/membership") && status == 200 { admitted.store(true, SeqCst); }
            (status, decode(&body, 8 * LOG_LIMIT).unwrap())
        }));
    }
    fn count(&self) -> (usize, usize) { (self.starts.load(SeqCst), self.tails.lock().unwrap().len()) }
}

type Synced = Arc<Mutex<(Arc<WorkspaceStore>, Arc<Mac>, Vec<u8>)>>;
fn settle_all(macs: &[Synced]) {
    for _ in 0..2 {
        for mac in macs {
            let mut mac = mac.lock().unwrap();
            let (store, platform, mut keys) = mac.clone();
            settle_copy(&store, &platform, &mut keys);
            mac.2 = keys;
        }
    }
}

#[test]
#[ignore]
fn copy_reads_a_changed_boundary_once() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&joined, &other).unwrap();
    let (c, idle) = second(&dir, "c");
    let third = admit(&a, &mac, &group, &c, &idle, dir.join("backup-c").display().to_string());
    install(&third, &idle).unwrap();
    let macs: [Synced; 3] = [(a.clone(), mac.clone(), group.credential_bytes().unwrap()), (b.clone(), other.clone(), joined.1.credential_bytes().unwrap()),
        (c, idle, third.1.credential_bytes().unwrap())]
        .map(|m| Arc::new(Mutex::new(m)));
    settle_all(&macs);
    let keys = macs[1].lock().unwrap().2.clone();
    b.store.flush().unwrap();
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    let restored = open(&path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let unsent = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    let review = || restored.review_replica_replacement(keys.clone(), copy.clone());
    let submit = |r| restored.replace_replica_writer(keys.clone(), r, copy.clone());
    let keep = review().unwrap();
    assert!(keep.reset.is_none());

    let advance_boundary = {
        let (a, mac, macs) = (a.clone(), mac.clone(), macs.clone());
        move |url: &str| {
            a.create_tab("w".into(), url.into()).unwrap();
            collect_through_head(&mac, &at_group(&macs[0]), || settle_all(&macs));
        }
    };
    advance_boundary("https://collected.test");
    let edit_after_boundary = |url: &str| {
        a.create_tab("w".into(), url.into()).unwrap();
        let (store, platform, mut keys) = macs[0].lock().unwrap().clone();
        settle_copy(&store, &platform, &mut keys);
    };
    edit_after_boundary("https://later.test");
    let floor = collection_floor(&mac, &group);
    let page = ChangedPage { copy: copy.clone(), starts: Default::default(), tails: Default::default() };

    page.arm(0, 2, false, Box::new(|| ()));
    assert!(review().err().unwrap().to_string().ends_with("Relay returned HTTP 409"));
    assert_eq!(page.count(), (2, 2));

    page.arm(0, 1, false, Box::new({
        let advance_boundary = advance_boundary.clone();
        move || advance_boundary("https://moved.test")
    }));
    edit_after_boundary("https://newest.test");
    let moved = review();
    let tails = page.tails.lock().unwrap().clone();
    copy.reply.lock().unwrap().take();
    edit_after_boundary("https://last.test");
    let current = collection_floor(&mac, &group);
    assert!(floor < current);
    assert_eq!(page.starts.load(SeqCst), 2);
    assert!(tails[0] == floor && tails[1..].iter().all(|&after| after >= current), "{tails:?} {current}");
    assert_eq!(moved.unwrap().reset.unwrap().edits, 1);

    settle_all(&macs[..2]);
    edit_after_boundary("https://after-pin.test");
    *copy.pins.lock().unwrap() = other.pins.lock().unwrap().clone();
    let refused = |approved, message: &str| {
        let error = submit(approved);
        assert!(matches!(&error, Err(CoreError::Sync { message: m, kind: crate::SyncFailureKind::ReviewRequired }) if m == message), "{error:?}");
        assert_eq!(page.starts.load(SeqCst), 2);
        assert!(tabs(&restored).contains(&unsent));
        copy.reply.lock().unwrap().take();
    };
    let lose_pin = || -> Moment { let copy = copy.clone(); Box::new(move || { copy.pins.lock().unwrap().take(); }) };
    page.arm(1, 1, false, Box::new(|| ()));
    refused(keep, "Stale reset confirmation");
    let mut older = review().unwrap();
    older.reset.as_mut().unwrap().revision -= 1;
    page.arm(1, 1, false, Box::new(|| ()));
    refused(older, "Stale reset confirmation");
    let fewer = review().unwrap();
    restored.create_tab("w".into(), "https://another.test".into()).unwrap();
    page.arm(1, 1, false, Box::new(|| ()));
    refused(fewer, "Stale reset confirmation");
    let approved = review().unwrap();
    assert!(approved.reset.as_ref().unwrap().pin_present);
    page.arm(1, 1, false, lose_pin());
    refused(approved.clone(), "Stale reset confirmation");
    *copy.pins.lock().unwrap() = other.pins.lock().unwrap().clone();
    assert!(at_group(&macs[0]).replica_devices().unwrap().iter().any(|d| d.id == approved.old_device));
    page.arm(1, 1, true, lose_pin());
    refused(approved.clone(), "Review the edits on the replaced Mac again.");

    *copy.pins.lock().unwrap() = other.pins.lock().unwrap().clone();
    let approved = restored.refresh_replica_replacement(keys.clone(), approved, copy.clone()).unwrap();
    page.arm(1, 1, false, Box::new(|| ()));
    let mut new = submit(approved).unwrap();
    assert_eq!(page.starts.load(SeqCst), 2);
    copy.reply.lock().unwrap().take();
    settle_copy(&restored, &copy, &mut new);
    settle_all(&macs[..1]);
    assert!(!tabs(&restored).contains(&unsent));
    split_test::same_contents(&a, &restored);
}

fn at_group(mac: &Synced) -> Arc<SyncGroupAction> {
    let mac = mac.lock().unwrap();
    restore_replica_group(mac.2.clone(), mac.1.clone()).unwrap()
}

#[test]
#[ignore]
fn copy_during_own_rotation() { own_rotation_copy(false, false); }

#[test]
#[ignore]
fn copy_during_own_rotation_collected() { own_rotation_copy(false, true); }

fn own_rotation_copy(before: bool, collected: bool) {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let joined = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&joined, &other).unwrap();
    let mut kb = joined.1.credential_bytes().unwrap();
    for _ in 0..2 {
        settle_copy(&b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
    }
    let path = dir.join("copy.sqlite");
    let snapshot = || {
        a.store.flush().unwrap();
        rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
            .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    };
    if before { snapshot(); }
    remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(), &[]);
    advance(61_000);
    let step = a.run_replica_sync(ka.clone(), mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = step.progress else { panic!("rotation was not installed") };
    ka = credentials;
    if !before { snapshot(); }
    a.create_tab("w".into(), "https://live.test".into()).unwrap();
    settle_copy(&a, &mac, &mut ka);
    if collected {
        let current = restore_replica_group(ka.clone(), mac.clone()).unwrap();
        collect_through_head(&mac, &current, || {
            settle_copy(&b, &other, &mut kb);
            settle_copy(&a, &mac, &mut ka);
        });
    }
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    restored.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let old = sync_credential_device(ka.clone()).unwrap();
    let approved = (!collected).then(|| restored.review_replica_replacement(ka.clone(), copy.clone()).unwrap());
    let replace = || match &approved {
        Some(approved) => restored.replace_replica_writer(ka.clone(), approved.clone(), copy.clone()).map(|_| ()),
        None => restored.review_replica_replacement(ka.clone(), copy.clone()).map(|_| ()),
    };
    let error = if before { "store failed: Invalid prior content key" } else { "store failed: The copy has a pending rotation handoff" };
    for _ in 0..2 {
        assert_eq!(replace().err().unwrap().to_string(), error);
        assert_eq!(restored.replica_pending().unwrap().edits, 1);
    }
    assert!(copy.log.lock().unwrap().iter().all(|r| !r.2.ends_with("/membership")));
    settle_copy(&b, &other, &mut kb);
    remove_and_switch(&b, &other, &restore_replica_group(kb.clone(), other.clone()).unwrap(),
        &[old.try_into().unwrap()]);
    settle_copy(&b, &other, &mut kb);
    assert!(replace().is_err());
    assert!(restored.replica_retired().unwrap());
    let group = restore_replica_group(kb.clone(), other.clone()).unwrap();
    let joined = admit(&b, &other, &group, &restored, &copy, dir.join("backup-again").display().to_string());
    install(&joined, &copy).unwrap();
    ka = joined.1.credential_bytes().unwrap();
    drop(restored);
    let restored = open(&path, copy.clone());
    for _ in 0..2 {
        settle_copy(&restored, &copy, &mut ka);
        settle_copy(&b, &other, &mut kb);
    }
    for url in ["https://unsent.test", "https://live.test"] {
        let found = b.store.replica_local().unwrap().items.values()
            .filter(|i| matches!(&i.kind, ararat_core::model::ItemKind::Tab { url: u, .. } if u.trim_end_matches('/') == url)).count();
        assert_eq!(found, 1, "{url}");
    }
    split_test::same_contents(&restored, &b);
}

fn rotated_copy(case: &str) {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let before = tabs(&a);
    a.create_tab("w".into(), "https://shared.test".into()).unwrap();
    let item = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    settle_copy(&a, &mac, &mut ka);
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    let mut lost = vec![];
    if case == "remove" {
        let (d, third) = second(&dir, "d");
        let extra = admit(&a, &mac, &group, &d, &third, dir.join("backup-d").display().to_string());
        install(&extra, &third).unwrap();
        lost.push(extra.1.device.keys.candidate().unwrap().id);
    }
    for _ in 0..2 {
        settle_copy(&b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
    }
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let keys = kb.clone();
    let copy = Arc::new(Mac::default());
    let rotate = |ka: &mut Vec<u8>| {
        remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(), &lost);
        settle_copy(&a, &mac, ka);
    };
    if case != "old_lost" { rotate(&mut ka); }
    if case.ends_with("lost") {
        settle_copy(&b, &other, &mut kb);
        if case == "old_lost" {
            a.archive_item("w".into(), item.clone()).unwrap();
            a.delete_archive_item("w".into(), item.clone()).unwrap();
            collect_through_head(&mac, &group, || {
                settle_copy(&a, &mac, &mut ka);
                settle_copy(&b, &other, &mut kb);
            });
        }
        b.create_tab("w".into(), "https://live.test".into()).unwrap();
        let current = restore_replica_group(ka.clone(), mac.clone()).unwrap();
        let mut sync = || {
            settle_copy(&b, &other, &mut kb);
            settle_copy(&a, &mac, &mut ka);
        };
        if case == "rotated_lost" {
            collect_through_head(&mac, &current, sync);
        } else {
            sync();
        }
    }
    if case != "phrase" { *copy.pins.lock().unwrap() = other.pins.lock().unwrap().clone(); }
    let restored = open(&path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let created = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    if matches!(case, "edit" | "delete") {
        restored.rename_tab("w".into(), item.clone(), "Local".into()).unwrap();
        if case == "delete" {
            a.archive_item("w".into(), item.clone()).unwrap();
            a.delete_archive_item("w".into(), item.clone()).unwrap();
        } else {
            a.rename_tab("w".into(), item.clone(), "Remote".into()).unwrap();
        }
        settle_copy(&a, &mac, &mut ka);
    }
    if case == "old_lost" {
        copy.omit_rotation.store(true, SeqCst);
        assert!(restored.review_replica_replacement(keys.clone(), copy.clone()).is_err());
        assert!(!copy.omit_rotation.load(SeqCst));
        assert!(tabs(&restored).contains(&created));
    }
    let review = || restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    let mut approved = review();
    if case == "twice" {
        rotate(&mut ka);
        assert!(matches!(restored.replace_replica_writer(keys.clone(), approved, copy.clone()),
            Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
        assert!(copy.log.lock().unwrap().iter().all(|r| !r.2.ends_with("/membership")));
        approved = review();
    }
    if case == "phrase" {
        copy.omit_rotation.store(true, SeqCst);
        assert!(restored.replace_replica_writer(keys.clone(), approved.clone(), copy.clone()).is_err());
        assert!(!copy.omit_rotation.load(SeqCst));
        assert!(copy.log.lock().unwrap().iter().all(|r| !r.2.ends_with("/membership")));
        assert!(tabs(&restored).contains(&created));
    }
    if case == "remove" {
        let prior = copy.pins.lock().unwrap().replace(mac.pins.lock().unwrap().clone().unwrap());
        assert!(restored.replace_replica_writer(keys.clone(), approved.clone(), copy.clone()).is_err());
        assert!(copy.log.lock().unwrap().iter().all(|r| !r.2.ends_with("/membership")));
        *copy.pins.lock().unwrap() = prior;
    }
    let reset = approved.reset.is_some();
    assert_eq!(reset, case.ends_with("lost"));
    if case.ends_with("lost") {
        let mut sent = false;
        *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
            let cut = sent;
            sent |= url.ends_with("/membership");
            cut
        }));
        assert!(restored.replace_replica_writer(keys.clone(), approved.clone(), copy.clone()).is_err());
        copy.before.lock().unwrap().take();
        settle_copy(&a, &mac, &mut ka);
        rotate(&mut ka);
    }
    drop(restored);
    let restored = open(&path, copy.clone());
    let epoch = restored.saved_epoch().unwrap();
    let mut new = restored.replace_replica_writer(keys, approved.clone(), copy.clone()).unwrap();
    assert!(restored.saved_epoch().unwrap() > epoch);
    assert_eq!(sync_credential_device(new.clone()).unwrap(), approved.new_device);
    for _ in 0..2 {
        settle_copy(&restored, &copy, &mut new);
        settle_copy(&a, &mac, &mut ka);
    }
    assert_eq!(tabs(&restored).contains(&created), !reset);
    assert_eq!(tabs(&a).contains(&created), !reset);
    split_test::same_contents(&a, &restored);
    let log = copy.log.lock().unwrap();
    let sent = |route: &str| log.iter().filter(|r| r.2.ends_with(route) && r.3 == 200).count();
    assert_eq!(sent("/membership"), 1);
    assert_eq!(sent("/commit"), usize::from(!reset) + usize::from(case == "edit"));
}

fn replace_copy(lost: bool, rotate: bool) { replace_copy_after_sync(lost, rotate, false); }

fn replace_copy_after_sync(lost: bool, rotate: bool, synced: bool) {
    fn fields(value: &Value) -> &[Value] { value.as_array().unwrap() }
    fn ack(mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) -> Value {
        let platform = Platform(mac.clone());
        let client = group.client(&platform).unwrap();
        let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
        let reply = client.state_request(1, &read, client.time().unwrap(), "ack", encode(&Value::Null)).unwrap();
        assert_eq!(reply.status, 200);
        fields(&decode(&reply.body, LOG_LIMIT).unwrap())[0].clone()
    }
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let keys = group.credential_bytes().unwrap();
    let third = |keys| b.run_replica_sync(keys, other.clone(), true, true).unwrap();
    let mut peer_keys = peer.1.credential_bytes().unwrap();
    advance(61_000);
    assert_eq!(third(peer_keys.clone()).pending, 0);
    let original = || a.run_replica_sync(keys.clone(), mac.clone(), true, true);
    let before = tabs(&a);
    a.create_tab("w".into(), "https://prior.test".into()).unwrap();
    let prior = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    assert_eq!(original().unwrap().pending, 0);
    assert_eq!(original().unwrap().pending, 0);
    if !lost {
        a.create_tab("w".into(), "https://committed.test".into()).unwrap();
        *mac.lose_reply.lock().unwrap() = Some("/commit".into());
        assert!(original().is_err());
        assert_eq!(a.replica_pending().unwrap().sealed, 1);
    }
    let change = a.review_replica_rotation(keys.clone(), vec![], mac.clone()).unwrap();
    a.prepare_replica_rotation(keys.clone(), change, vec![], mac.clone()).unwrap();
    let copy_path = dir.join("restored.sqlite");
    let db = rusqlite::Connection::open(dir.join("a.sqlite")).unwrap();
    db.execute("VACUUM INTO ?1", [copy_path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    let restored = open(&copy_path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let created = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    if synced {
        *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    } else if lost {
        a.create_tab("w".into(), "https://after-backup.test".into()).unwrap();
        assert_eq!(original().unwrap().pending, 0);
        *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    }
    let before = tabs(&a);
    a.create_tab("w".into(), "https://local-only.test".into()).unwrap();
    let local = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    advance(61_000);
    let inherited = ack(&mac, &group);
    assert!(!inherited.is_null());
    let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    let candidate = review.new_device.clone();
    assert!(review.reset.is_none());
    let saved = || review.clone();
    if lost {
        *copy.lose_reply.lock().unwrap() = Some("/membership".into());
        if rotate {
            let mut submitted = false;
            *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
                submitted |= url.ends_with("/membership");
                submitted && url.ends_with("/ack")
            }));
        } else {
            copy.refuse_pin.store(true, SeqCst);
        }
        assert!(restored.replace_replica_writer(keys.clone(), saved(), copy.clone()).is_err());
        assert!(copy.lose_reply.lock().unwrap().is_none());
        if rotate { assert!(restored.replica_retired().unwrap()); }
        copy.refuse_pin.store(false, SeqCst);
        if rotate {
            copy.before.lock().unwrap().take();
            if synced {
                assert!(restored.run_replica_sync(keys.clone(), copy.clone(), true, true).is_err());
                assert_eq!(restored.store.with_replica(|r| Ok(r.replaced_by())).unwrap().unwrap().as_slice(), candidate);
            }
            assert_eq!(third(peer_keys.clone()).pending, 0);
            switch_epoch(&b, &other, &peer.1);
            let SyncReplicaProgress::Rotated { credentials } = third(peer_keys).progress else { panic!() };
            peer_keys = credentials;
        }
    }
    drop(restored);
    let restored = open(&copy_path, copy.clone());
    let new = restored.replace_replica_writer(keys.clone(), saved(), copy.clone()).unwrap();
    let new = restore_replica_group(new, copy.clone()).unwrap();
    assert_eq!(new.device.keys.candidate().unwrap().id.as_slice(), candidate);
    let resumed = restored.replace_replica_writer(keys.clone(), saved(), copy.clone()).unwrap();
    assert_eq!(resumed, new.credential_bytes().unwrap());
    assert!(matches!(restored.replica_rotation_status(new.credential_bytes().unwrap()).unwrap(), SyncReplicaRotation::Idle));
    assert_eq!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/membership") && row.3 == 200).count(), 1);
    assert!(tabs(&restored).contains(&created));
    if rotate { assert_eq!(new.epoch.epoch(), 2); }
    else { assert_eq!(ack(&copy, &new), inherited); }
    assert_eq!(restored.store.with_replica(|r| Ok(r.replaced_by())).unwrap(), None);
    assert_eq!(restored.replica_pending().unwrap().edits, 1);
    assert_eq!(restored.replica_pending().unwrap().sealed, 0);
    let device = candidate.clone();
    *copy.hook.lock().unwrap() = Some(Box::new(move |_, url, raw, status| {
        if status == 200 && url.ends_with("/commit") {
            let commit = decode(raw, LOG_LIMIT).unwrap();
            let batch = &fields(&fields(&fields(&commit)[0])[0])[0];
            let slot = fields(&fields(&fields(&fields(batch)[0])[0])[0]);
            assert_eq!(slot[1], bytes(&device));
            assert_eq!(slot[3], uint(1));
        }
    }));
    let run = || restored.run_replica_sync(new.credential_bytes().unwrap(), copy.clone(), true, true).unwrap();
    assert_eq!(run().pending, 0);
    assert_eq!(run().pending, 0);
    assert_eq!(third(peer_keys).pending, 0);
    split_test::no_live_item_under_a_removed_space(&restored);
    assert!(tabs(&b).contains(&created) && tabs(&b).contains(&prior));
    assert!(!tabs(&b).contains(&local));
    assert!(matches!(original(), Err(CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired })
        if message == "Writer replaced"));
    assert_eq!(a.store.with_replica(|r| Ok(r.replaced_by())).unwrap().unwrap().as_slice(), candidate);
    assert_eq!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/commit") && row.3 == 200).count(), 1);
    let sent = mac.log.lock().unwrap().len();
    let reopened = open(&dir.join("a.sqlite"), mac.clone());
    reopened.create_tab("w".into(), "https://after-stop.test".into()).unwrap();
    assert!(reopened.run_replica_sync(keys.clone(), mac.clone(), true, true).is_err());
    assert!(original().is_err());
    assert_eq!(mac.log.lock().unwrap().len(), sent);
    assert!(tabs(&a).contains(&local));
    assert!(a.replica_pending().unwrap().edits > 0);
    if !lost {
        assert!(reopened.replica_retired().unwrap());
        let again = admit(&b, &other, &peer.1, &reopened, &mac, dir.join("backup-rejoin").display().to_string());
        install(&again, &mac).unwrap();
        assert!(tabs(&reopened).contains(&local));
        assert!(!reopened.replica_retired().unwrap());
        assert_eq!(again.1.replica_devices().unwrap().len(), 3);
    }
}

#[test]
#[ignore]
fn reset_after_collected_rotation() { rotation_review(1, true); }

#[test]
#[ignore]
fn collected_rotation_without_edits() { rotation_review(0, true); }

#[test]
#[ignore]
fn collected_rotation_replaces_old_confirmation() { rotation_review(2, true); }

#[test]
#[ignore]
fn ordinary_commit_before_rotation_preserves_edits() { rotation_review(2, false); }

fn rotation_review(edits: u64, collect: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let prior = peer.1.credential_bytes().unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true);
    assert_eq!(sync(prior.clone()).unwrap().pending, 0);
    let original = tabs(&b);
    let initial = if collect { edits.min(1) } else { edits };
    for n in 0..initial {
        b.create_tab("w".into(), format!("https://away.test/{n}")).unwrap();
    }
    let mut local: Vec<_> = tabs(&b).into_iter().filter(|id| !original.contains(id)).collect();
    a.create_tab("w".into(), "https://ordinary.test".into()).unwrap();
    advance(61_000);
    assert_eq!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().pending, 0);
    let mut previous = None;
    if collect && edits == 2 {
        advance(32 * 86400 * 1000);
        collect_through_head(&mac, &group, || {
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
            advance(61_000);
        });
        let SyncReplicaProgress::Review { review } = sync(prior.clone()).unwrap().progress else { panic!("prior review") };
        b.confirm_replica_reset(review.clone()).unwrap();
        previous = Some(review);
    }
    switch_epoch(&a, &mac, &group);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    if !collect {
        let cycle = b.run_replica_sync(prior, other.clone(), true, false).unwrap();
        let SyncReplicaProgress::Rotated { credentials } = cycle.progress else { panic!("expected rotation") };
        assert_eq!(cycle.matched, None);
        assert_eq!(sync(credentials).unwrap().pending, 0);
        assert!(local.iter().all(|id| tabs(&b).contains(id)));
        return;
    }
    let before = tabs(&a);
    a.create_tab("w".into(), "https://new.test".into()).unwrap();
    let created = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    advance(32 * 86400 * 1000);
    let current = restore_replica_group(credentials.clone(), mac.clone()).unwrap();
    collect_through_head(&mac, &current, || {
        assert_eq!(a.run_replica_sync(credentials.clone(), mac.clone(), true, true).unwrap().pending, 0);
        advance(61_000);
    });
    let posts = other.ack_posts.load(SeqCst);
    let cycle = sync(prior.clone()).unwrap();
    let SyncReplicaProgress::Review { review } = cycle.progress else { panic!("expected reset review") };
    assert_eq!((cycle.pending, review.edits), (initial, initial));
    assert!(matches!(review.reason, SyncResetReason::ClockConflict));
    let review = if let Some(previous) = previous {
        assert_ne!(previous.generation, review.generation);
        assert!(b.confirm_replica_reset(previous).is_err());
        b.create_tab("w".into(), "https://late.test".into()).unwrap();
        local = tabs(&b).into_iter().filter(|id| !original.contains(id)).collect();
        assert!(b.confirm_replica_reset(review).is_err());
        let SyncReplicaProgress::Review { review } = sync(prior.clone()).unwrap().progress else { panic!("late edit") };
        review
    } else { review };
    assert_eq!(review.edits, edits);
    assert!(matches!(review.reason, SyncResetReason::ClockConflict));
    b.store.with_replica(|replica| replica.decide(replica.review().unwrap(), false)).unwrap();
    advance(300_000);
    let again = b.run_replica_sync(prior.clone(), other.clone(), true, false).unwrap();
    assert!(matches!(again.progress, SyncReplicaProgress::Review { review: current } if current == review));
    assert!(local.iter().all(|id| tabs(&b).contains(id)));
    b.confirm_replica_reset(review).unwrap();
    if edits == 1 {
        let prior_floor = collection_floor(&mac, &current);
        a.create_tab("w".into(), "https://after-confirmation.test/".into()).unwrap();
        collect_through_head(&mac, &current, || {
            advance(61_000);
            a.run_replica_sync(credentials.clone(), mac.clone(), true, true).unwrap();
        });
        assert!(collection_floor(&mac, &current) > prior_floor);
    }
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let seen = chunks.clone();
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if status == 200 && url.ends_with("/base") {
            let req = decode(body, 256).unwrap();
            seen.lock().unwrap().push(req.as_array().unwrap()[1].clone());
        }
    }));
    let mut requests = 0;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/base") { requests += 1; }
        requests == 2
    }));
    assert!(sync(prior.clone()).is_err());
    other.before.lock().unwrap().take();
    assert_eq!(*chunks.lock().unwrap(), [uint(0)]);
    other.throttle.lock().unwrap().replace(("base", SyncHttpResponse {
        status: 429, retry_after: Some(60), body: encode(&array([uint(429), uint(60)])),
    }));
    assert!(matches!(sync(prior.clone()), Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { .. }, .. })));
    advance(61_000);
    let SyncReplicaProgress::Rotated { credentials } = sync(prior).unwrap().progress else { panic!() };
    assert_eq!(*chunks.lock().unwrap(), [uint(0), uint(2)]);
    assert_eq!(other.ack_posts.load(SeqCst), posts);
    assert!(tabs(&b).contains(&created));
    let current = sync(credentials).unwrap();
    assert_eq!((current.pending, current.matched), (0, Some(edits)));
    assert!(local.iter().all(|id| !tabs(&b).contains(id)));
}

#[test]
#[ignore]
fn reset_after_floor_moves() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let cycle = || b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).unwrap();
    cycle();
    let original = tabs(&b);
    b.create_tab("w".into(), "https://offline.test/".into()).unwrap();
    let send = || {
        advance(61_000);
        assert_eq!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().pending, 0);
    };
    a.create_tab("w".into(), "https://before.test/".into()).unwrap();
    send();
    advance(32 * 86400 * 1000);
    collect_through_head(&mac, &group, send);
    let SyncReplicaProgress::Review { review } = cycle().progress else { panic!("expected review") };
    assert_eq!(review.edits, 1);
    b.confirm_replica_reset(review).unwrap();
    let floor = collection_floor(&mac, &group);
    a.create_tab("w".into(), "https://after.test/".into()).unwrap();
    collect_through_head(&mac, &group, send);
    assert!(collection_floor(&mac, &group) > floor);
    let result = cycle();
    assert!(matches!(result.progress, SyncReplicaProgress::Current));
    assert_eq!(result.matched, Some(1));
    assert_eq!(tabs(&a).len(), original.len() + 2);
    let mut left = tabs(&a);
    let mut right = tabs(&b);
    left.sort();
    right.sort();
    assert_eq!(left, right);
}

#[test]
#[ignore]
fn rotation_during_admission_follow() { admission_follow(true); }

#[test]
#[ignore]
fn unchanged_admission_refusal() { admission_follow(false); }

fn admission_follow(rotate: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true).unwrap();
    sync(peer.1.credential_bytes().unwrap());
    advance(61_000);
    let (c, third) = second(&dir, "c");
    let _new = admit(&a, &mac, &group, &c, &third, dir.join("backup-c").display().to_string());
    advance(61_000);
    let before = tabs(&b);
    b.create_tab("w".into(), "https://during.test/".into()).unwrap();
    let id = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    let mut boot = false;
    let mut done = false;
    let channel = other.clone();
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        boot |= url.contains("/bootstrap?");
        if boot && !done && (rotate && url.ends_with("/page") || !rotate) {
            done = true;
            if rotate {
                switch_epoch(&a, &mac, &group);
            } else {
                channel.throttle.lock().unwrap().replace(("deny-page", SyncHttpResponse {
                    status: 401, retry_after: None, body: encode(&array([uint(401), Value::Null])),
                }));
            }
        }
        false
    }));
    let offset = other.log.lock().unwrap().len();
    let result = b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true);
    other.before.lock().unwrap().take();
    if !rotate {
        assert!(matches!(&result, Err(CoreError::Sync { message, .. }) if message == "Relay returned HTTP 401"), "{:?}", result.err());
        assert_eq!(other.log.lock().unwrap()[offset..].iter().filter(|r| r.2.contains("bootstrap?")).count(), 2);
        assert!(tabs(&b).contains(&id));
        return;
    }
    let SyncReplicaProgress::Rotated { credentials } = result.unwrap().progress else { panic!() };
    assert!(other.log.lock().unwrap().len() - offset <= 24);
    assert_eq!(sync(credentials).pending, 0);
    assert!(tabs(&b).contains(&id));
}

#[test]
#[ignore]
fn authorization_after_removal() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let old = peer.1.credential_bytes().unwrap();
    b.run_replica_sync(old.clone(), other.clone(), true, true).unwrap();
    b.create_tab("w".into(), "https://local.test".into()).unwrap();
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    for (active, writer, transport) in [(true, &group, &mac), (false, &peer.1, &other)] {
        let adapter = Platform(transport.clone());
        let client = writer.client(&adapter).unwrap().for_replica_pair();
        let read = epoch_key(&writer.secrets.content, writer.epoch.group(), 1, "relay");
        let now = client.time().unwrap();
        let page = client.state_request(1, &read, now, "page", encode(&array([uint(1), uint(128), Value::Bool(false)]))).unwrap();
        let ack = client.state_request(1, &read, now, "ack", encode(&Value::Null)).unwrap();
        let boot = client.replica_bootstrap(now, &writer.operator).unwrap();
        let invitation = client.create_pair([if active { 51 } else { 52 }; 16], now);
        let pair = transport.log.lock().unwrap().last().unwrap().3;
        eprintln!("active={active} old_page={} old_ack={} bootstrap=200 epoch={} pair={pair}", page.status, ack.status, boot.epoch);
        assert_eq!((page.status, ack.status), (401, 401));
        assert_eq!(pair, if active { 200 } else { 403 });
        assert_eq!(invitation.is_ok(), active);
    }
    let result = b.run_replica_sync(old, other.clone(), true, true);
    assert!(matches!(result, Err(CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired })
        if message == "Signed roster no longer admits this device"));
    assert_eq!(b.replica_pending().unwrap().edits, 1);
    let cycle = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Rotated { .. }));
}

fn rotate_during_follow(route: &'static str, at: usize, repeat: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let old = peer.1.credential_bytes().unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true);
    assert_eq!(sync(old.clone()).unwrap().pending, 0);
    switch_epoch(&a, &mac, &group);
    let mut keys = group.credential_bytes().unwrap();
    let mut install = move || {
        let run = |bytes| a.run_replica_sync(bytes, mac.clone(), true, true).unwrap();
        let SyncReplicaProgress::Rotated { credentials } = run(keys.clone()).progress else { panic!() };
        keys = credentials;
        run(keys.clone());
        let current = restore_replica_group(keys.clone(), mac.clone()).unwrap();
        (a.clone(), mac.clone(), current)
    };
    let mut owner = install();
    let before = tabs(&b);
    b.create_tab("w".into(), "https://during.test/".into()).unwrap();
    let id = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    let mut n = 0;
    let mut epoch = 2;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with(&format!("/epochs/{epoch}/{route}")) {
            n += 1;
            if n == at {
                switch_epoch(&owner.0, &owner.1, &owner.2);
                if repeat {
                    owner = install();
                    epoch += 1;
                    n = 0;
                }
            }
        }
        false
    }));
    let offset = other.log.lock().unwrap().len();
    let result = sync(old.clone());
    other.before.lock().unwrap().take();
    let log = other.log.lock().unwrap();
    let requests = &log[offset..];
    assert!(requests.len() <= 32, "{requests:?}");
    assert!(requests.iter().filter(|r| r.2.contains("/bootstrap")).count() <= 4);
    drop(log);
    let cycle = if repeat {
        assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
        advance(300_000);
        sync(old).unwrap()
    } else { result.unwrap() };
    let SyncReplicaProgress::Rotated { credentials } = cycle.progress else { panic!() };
    assert_eq!(restore_replica_group(credentials.clone(), other.clone()).unwrap().epoch_number(), if repeat { 5 } else { 3 });
    assert_eq!(sync(credentials).unwrap().pending, 0);
    assert!(tabs(&b).contains(&id));
}

#[test]
#[ignore]
fn rotation_during_follow_retries_are_bounded() { rotate_during_follow("ack", 1, true); }

#[test]
#[ignore]
fn rotation_during_follow_ack_1() { rotate_during_follow("ack", 1, false); }

#[test]
#[ignore]
fn rotation_during_follow_ack_2() { rotate_during_follow("ack", 2, false); }

#[test]
#[ignore]
fn rotation_during_follow_page_1() { rotate_during_follow("page", 1, false); }

#[test]
#[ignore]
fn rotation_during_follow_base_1() { rotate_during_follow("base", 1, false); }

#[test]
#[ignore]
fn rotation_during_follow_base_2() { rotate_during_follow("base", 2, false); }

#[test]
#[ignore]
fn rotation_during_follow_base_3() { rotate_during_follow("base", 3, false); }

#[test]
#[ignore]
fn rotation_follow_keeps_base_on_admission() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let prior = peer.1.credential_bytes().unwrap();
    let sync = |keys| b.run_replica_sync(keys, other.clone(), true, true);
    sync(prior.clone()).unwrap();
    switch_epoch(&a, &mac, &group);
    let mut sent = 0;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/base") { sent += 1; }
        sent == 2
    }));
    let bases = || other.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/base") && r.3 == 200).count();
    let before = bases();
    assert!(matches!(sync(prior.clone()), Err(CoreError::Sync {kind: crate::SyncFailureKind::TemporaryNetwork, ..})));
    other.before.lock().unwrap().take();
    assert_eq!(bases(), before + 1);
    let run = |keys| a.run_replica_sync(keys, mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = run(group.credential_bytes().unwrap()).progress else { panic!() };
    run(credentials.clone());
    let next = restore_replica_group(credentials, mac.clone()).unwrap();
    let (c, third) = second(&dir, "c");
    let _peer = admit(&a, &mac, &next, &c, &third, dir.join("backup-c").display().to_string());
    let SyncReplicaProgress::Rotated { credentials } = sync(prior).unwrap().progress else { panic!() };
    assert_eq!(bases(), before + 3);
    assert_eq!(sync(credentials).unwrap().devices.len(), 3);
}

#[test]
#[ignore]
fn rotation_during_title_changes() {
    let (a, mac, _, group) = creator();
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    let sync = |flush| a.run_replica_sync(keys.clone(), mac.clone(), false, flush).unwrap();
    for n in 0..=4 {
        advance(5000);
        update_page_title(&a, &format!("Reading {n}"));
        let cycle = sync(n >= 3);
        assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
        assert_eq!(cycle.pending > 0, n != 0);
    }
    let review = a.review_replica_rotation(keys.clone(), vec![], mac.clone()).unwrap();
    a.prepare_replica_rotation(keys.clone(), review, vec![], mac.clone()).unwrap();
    for n in 5..15 {
        advance(5000);
        update_page_title(&a, &format!("Reading {n}"));
        if matches!(a.advance_replica_rotation(keys.clone(), false, mac.clone()).unwrap(),
            SyncReplicaRotation::Installing) { break; }
    }
    let SyncReplicaProgress::Rotated { credentials } = sync(true).progress else { panic!() };
    let installed = a.run_replica_sync(credentials, mac, false, true).unwrap();
    assert!(matches!(installed.progress, SyncReplicaProgress::Current));
    assert_eq!(installed.pending, 0);
}

#[test]
#[ignore]
fn replica_rotation_actions() {
    let (a, mac, dir, group) = creator();
    let old = group.credential_bytes().unwrap();
    let review = || a.review_replica_rotation(old.clone(), vec![], mac.clone()).unwrap();
    let step = |cancel| a.advance_replica_rotation(old.clone(), cancel, mac.clone()).unwrap();
    let pending = || a.replica_rotation_status(old.clone()).unwrap();
    let stale = review();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    advance(61_000);
    a.run_replica_sync(old.clone(), mac.clone(), true, true).unwrap();
    assert!(a.prepare_replica_rotation(old.clone(), stale, vec![], mac.clone()).is_err());
    a.prepare_replica_rotation(old.clone(), review(), vec![], mac.clone()).unwrap();
    assert!(matches!(step(false), SyncReplicaRotation::Pending { .. }));
    assert!(matches!(step(true), SyncReplicaRotation::Idle));
    assert!(matches!(pending(), SyncReplicaRotation::Idle));
    let lost = vec![peer.1.device.keys.candidate().unwrap().id.to_vec()];
    let removal = a.review_replica_rotation(old.clone(), lost.clone(), mac.clone()).unwrap();
    assert_eq!(removal.candidates, lost);
    a.prepare_replica_rotation(old.clone(), removal, vec![], mac.clone()).unwrap();
    assert!(matches!(pending(), SyncReplicaRotation::Pending { lost: Some(ids) } if ids == lost));
    for _ in 0..10 {
        let start = mac.log.lock().unwrap().len();
        let result = step(false);
        assert!(mac.log.lock().unwrap()[start..].iter().any(|r| r.2.contains("/bootstrap")));
        if matches!(result, SyncReplicaRotation::Installing) { break; }
    }
    assert!(matches!(pending(), SyncReplicaRotation::Installing));
    assert!(a.replica_phrase(old.clone(), None, mac.clone()).is_err());
    mac.interrupt_pin.store(true, SeqCst);
    let sync = |keys| a.run_replica_sync(keys, mac.clone(), true, true);
    assert!(sync(old.clone()).is_err());
    let SyncReplicaProgress::Rotated { credentials } = sync(old).unwrap().progress else { panic!() };
    assert!(a.replica_phrase(credentials.clone(), None, mac.clone()).is_err());
    sync(credentials.clone()).unwrap();
    let status = || a.replica_rotation_status(credentials.clone()).unwrap();
    let SyncReplicaRotation::Unseen { hash } = status() else { panic!() };
    assert!(a.replica_phrase(credentials.clone(), Some(vec![0;32]), mac.clone()).is_err());
    let phrase = a.replica_phrase(credentials.clone(), Some(hash.clone()), mac.clone()).unwrap();
    assert!(phrase != group.recovery_phrase().unwrap());
    assert!(matches!(status(), SyncReplicaRotation::Unseen { .. }));
    a.replica_phrase_seen(hash).unwrap();
    assert!(matches!(status(), SyncReplicaRotation::Idle));
}

#[test]
#[ignore]
fn recovery_add_after_two_unauthorized_replies() {
    recover_through_ffi(false, false);
}

#[test]
#[ignore]
fn rotation_notice_and_removal_priority() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    switch_epoch(&a, &mac, &group);
    let follow = |workspace: &WorkspaceStore, platform: &Arc<Mac>, old| {
        let run = |keys| workspace.run_replica_sync(keys, platform.clone(), true, true).unwrap();
        let SyncReplicaProgress::Rotated { credentials } = run(old).progress else { panic!() };
        run(credentials.clone());
        credentials
    };
    let keys = follow(&a, &mac, group.credential_bytes().unwrap());
    let peer_keys = follow(&b, &other, peer.1.credential_bytes().unwrap());
    let SyncReplicaRotation::Unseen { hash } = a.replica_rotation_status(keys.clone()).unwrap() else { panic!() };
    switch_epoch(&b, &other, &restore_replica_group(peer_keys.clone(), other.clone()).unwrap());
    assert!(a.replica_phrase(keys.clone(), Some(hash.clone()), mac.clone()).is_err());
    let next = follow(&a, &mac, keys);
    assert!(matches!(a.replica_rotation_status(next.clone()).unwrap(), SyncReplicaRotation::Idle));
    assert!(a.replica_phrase(next.clone(), Some(hash), mac.clone()).is_err());
    let current = follow(&b, &other, peer_keys);
    let review = a.review_replica_rotation(next.clone(), vec![], mac.clone()).unwrap();
    a.prepare_replica_rotation(next.clone(), review, vec![], mac.clone()).unwrap();
    remove_and_switch(&b, &other, &restore_replica_group(current, other.clone()).unwrap(),
        &[group.device.keys.candidate().unwrap().id]);
    for cancel in [false, true] {
        assert!(matches!(a.advance_replica_rotation(next.clone(), cancel, mac.clone()),
            Err(CoreError::Sync { message, .. }) if message == "Signed roster no longer admits this device"));
        assert!(a.replica_retired().unwrap());
    }
}

#[test]
#[ignore]
fn recovery_rotation_after_two_unauthorized_replies() {
    recover_through_ffi(true, false);
}

#[test]
#[ignore]
fn recovery_changed_after_admission() {
    recover_through_ffi(false, true);
}

fn recover_through_ffi(rotate: bool, changed: bool) {
    let (_a, _mac, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let backup = dir.join("before-recovery").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone()).unwrap();
    let lost = if rotate { vec![group.device.keys.candidate().unwrap().id.to_vec()] } else { vec![] };
    let preview = |choices| action.preview(backup.clone(), choices, lost.clone(), mac.clone()).unwrap();
    let first = preview("{}".into());
    assert_eq!(first.devices.len(), 1);
    let choices = if first.initial.readiness { "{}".into() } else { map_profile(&first.initial) };
    let review = preview(choices.clone());
    assert!(review.initial.readiness);
    assert_eq!(review.removals, lost);
    let confirm = || action.confirm(b.clone(), SyncInitialApproval {
        backup: backup.clone(), choices: choices.clone(), approval: review.initial.approval.clone(), creator: false,
    }, SyncReplicaRecoverySelection { lost: lost.clone(), keep: vec![], reviewed: review.removals.clone() }, mac.clone());
    mac.refuse_credentials.store(true, SeqCst);
    assert!(confirm().is_err());
    assert!(mac.recovery_read().unwrap().is_none());
    if rotate {
        mac.throttle.lock().unwrap().replace(("freeze", SyncHttpResponse {
            status: 409, retry_after: None, body: encode(&array([uint(409), Value::Null])),
        }));
        assert!(matches!(confirm(), Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after: None }, .. })));
        assert!(mac.recovery_read().unwrap().is_some());
        assert_eq!(preview(choices.clone()).initial.approval, review.initial.approval);
        let saved = mac.recovery.lock().unwrap().replace(vec![7]);
        assert!(confirm().is_err());
        assert_eq!(mac.recovery_read().unwrap(), Some(vec![7]));
        *mac.recovery.lock().unwrap() = saved;
        mac.throttle.lock().unwrap().replace(("freeze", SyncHttpResponse {
            status: 507, retry_after: None, body: encode(&array([uint(507), Value::Null])),
        }));
        assert!(matches!(confirm(), Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayLimit { .. }, .. })));
        for (delay, expected) in [(uint(70), Some(70)), (Value::Null, None)] {
            mac.throttle.lock().unwrap().replace(("prepare", SyncHttpResponse {
                status: 409, retry_after: None, body: encode(&array([uint(409), delay])),
            }));
            assert!(matches!(b.retry_replica_recovery(mac.clone()),
                Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after }, .. }) if retry_after == expected));
            assert!(mac.recovery_read().unwrap().is_some());
        }
        assert!(matches!(b.retry_replica_recovery(mac.clone()).unwrap(), SyncReplicaRecoveryStep::Pending));
    } else {
        confirm().unwrap();
    }
    drop(action);
    drop(b);
    let route = if rotate { "switch" } else { "devices" };
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    if changed {
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
        let b = open(&path, mac.clone());
        b.create_tab("w".into(), "https://after-admission.test/".into()).unwrap();
        assert!(matches!(b.advance_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::NeedsApproval { .. }));
        assert!(!b.can_cancel_replica_recovery(mac.clone()).unwrap());
        let backup = dir.join("updated").display().to_string();
        b.initial_sync_backup(backup.clone()).unwrap();
        let updated = b.preview_recovered_merge(backup.clone(), choices.clone(), mac.clone()).unwrap().unwrap();
        assert_ne!(updated.approval, review.initial.approval);
        let approval = SyncInitialApproval { backup, choices, approval: updated.approval, creator: false };
        assert!(matches!(b.advance_replica_recovery(Some(approval), mac.clone()).unwrap(), SyncReplicaRecoveryStep::Installed));
        let bytes = mac.installed.lock().unwrap().clone().unwrap();
        assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), 2);
        return;
    }
    for delay in [Some(300), None] {
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse {
            status: 507, retry_after: delay, body: encode(&array([uint(507), delay.map(uint).unwrap_or(Value::Null)])),
        }));
        for _ in 0..20 {
            match next() {
                Ok(SyncReplicaRecoveryStep::Pending) => continue,
                Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayLimit { retry_after }, .. }) => { assert_eq!(retry_after, delay); break; }
                Err(e) => panic!("{e:?}"),
                _ => panic!("expected relay limit"),
            }
        }
        assert!(mac.throttle.lock().unwrap().is_none());
        let reopened = open(&path, mac.clone());
        assert!(reopened.can_cancel_replica_recovery(mac.clone()).unwrap());
        assert!(matches!(reopened.retry_replica_recovery(mac.clone()).unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    mac.mask_commit.store(true, SeqCst);
    for _ in 0..20 {
        match next() {
            Ok(SyncReplicaRecoveryStep::Pending) => continue,
            Err(CoreError::Store { message }) if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check." => break,
            _ => panic!("expected uncertain recovery"),
        }
    }
    assert!(!mac.mask_commit.load(SeqCst));
    assert!(mac.recovery_read().unwrap().is_some());
    assert!(mac.installed.lock().unwrap().is_none());
    assert!(!open(&path, mac.clone()).can_cancel_replica_recovery(mac.clone()).unwrap());
    assert!(open(&path, mac.clone()).cancel_replica_recovery(None, mac.clone()).is_err());
    mac.refuse_pin.store(!rotate, SeqCst);
    mac.interrupt_pin.store(rotate, SeqCst);
    assert!(next().is_err());
    assert_eq!(mac.pins.lock().unwrap().is_some(), rotate);
    assert!(mac.installed.lock().unwrap().is_none());
    mac.refuse_pin.store(false, SeqCst);
    mac.refuse_install.store(true, SeqCst);
    assert!(next().is_err());
    assert!(mac.recovery_read().unwrap().is_some());
    assert!(mac.installed.lock().unwrap().is_none());
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Installed));
    assert!(mac.recovery_read().unwrap().is_none());
    let bytes = mac.installed.lock().unwrap().clone().unwrap();
    let b = open(&path, mac.clone());
    split_test::no_live_item_under_a_removed_space(&b);
    let notice = || b.unseen_recovery_phrase(bytes.clone(), mac.clone()).unwrap();
    assert_eq!(notice().is_some(), rotate);
    if let Some(n) = notice() {
        assert!(n.phrase != group.recovery_phrase().unwrap());
        b.mark_recovery_phrase_seen(n.hash).unwrap();
        assert!(notice().is_none());
    }
    let restored = restore_replica_group(bytes, mac.clone()).unwrap();
    assert_eq!(restored.replica_devices().unwrap().len(), if rotate { 1 } else { 2 });
    assert_eq!(mac.log.lock().unwrap().iter().filter(|(_, _, url, status)| *status == 200 && url.ends_with(&format!("/{route}"))).count(), 1);
}

#[test]
#[ignore]
fn replica_rotation_refusals() {
    let (a, mac, _, group) = creator();
    let old = group.credential_bytes().unwrap();
    let step = |cancel| a.advance_replica_rotation(old.clone(), cancel, mac.clone());
    for (route, delay) in [("freeze", Some(300)), ("upload", None), ("switch", Some(86400))] {
        advance(61_000);
        let review = a.review_replica_rotation(old.clone(), vec![], mac.clone()).unwrap();
        a.prepare_replica_rotation(old.clone(), review, vec![], mac.clone()).unwrap();
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse {
            status: 507, retry_after: None, body: encode(&array([uint(507), delay.map(uint).unwrap_or(Value::Null)])),
        }));
        for _ in 0..10 {
            let result = step(false);
            if mac.throttle.lock().unwrap().is_none() {
                assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayLimit { retry_after }, .. })
                    if retry_after == delay));
                break;
            }
            assert!(matches!(result, Ok(SyncReplicaRotation::Pending { .. })));
        }
        assert!(mac.throttle.lock().unwrap().is_none());
        assert!(matches!(a.replica_rotation_status(old.clone()).unwrap(), SyncReplicaRotation::Pending { .. }));
        assert!(a.can_cancel_replica_rotation(old.clone()).unwrap());
        assert!(matches!(step(true).unwrap(), SyncReplicaRotation::Idle));
        let current = restore_replica_group(old.clone(), mac.clone()).unwrap();
        assert_eq!(current.recovery_phrase().unwrap(), group.recovery_phrase().unwrap());
        assert_eq!(current.epoch.roster_tip(), group.epoch.roster_tip());
    }
}

#[test]
#[ignore]
fn removed_rejoins_same_group() { rejoin_removed(false, false); }

#[test]
#[ignore]
fn removed_rejoins_another_group() { rejoin_removed(true, false); }

#[test]
#[ignore]
fn removed_recovers_by_phrase() { rejoin_removed(false, true); }

fn rejoin_removed(another: bool, phrase: bool) {
    rejoin(another, phrase, None);
}

#[test]
#[ignore]
fn rejoin_copy_before_review_phrase() { rejoin(false, true, Some(RemovedCopy::BeforeReview)); }

#[test]
#[ignore]
fn rejoin_copy_before_review_pair() { rejoin(false, false, Some(RemovedCopy::BeforeReview)); }

#[test]
#[ignore]
fn rejoin_copy_before_send_phrase() { rejoin(false, true, Some(RemovedCopy::BeforeSend)); }

#[test]
#[ignore]
fn rejoin_copy_before_send_pair() { rejoin(false, false, Some(RemovedCopy::BeforeSend)); }

#[test]
#[ignore]
fn rejoin_copy_after_send_phrase() { rejoin(false, true, Some(RemovedCopy::AfterSend)); }

#[test]
#[ignore]
fn rejoin_copy_after_send_pair() { rejoin(false, false, Some(RemovedCopy::AfterSend)); }

#[derive(Clone, Copy)]
enum RemovedCopy { BeforeReview, BeforeSend, AfterSend }

fn rejoin(another: bool, phrase: bool, copy: Option<RemovedCopy>) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let old = peer.1.device.keys.candidate().unwrap().id;
    let keys = peer.1.credential_bytes().unwrap();
    drop(peer);
    advance(61_000);
    let run = || b.run_replica_sync(keys.clone(), other.clone(), true, true);
    run().unwrap();
    let sync = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    sync();
    assert!(!b.replica_retired().unwrap());
    let before = tabs(&a);
    a.create_tab("w".into(), "https://returning.test".into()).unwrap();
    let returning = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    sync();
    run().unwrap();
    assert!(tabs(&b).contains(&returning));
    let mut target = old;
    let path = dir.join(if copy.is_some() { "copy.sqlite" } else { "b.sqlite" });
    let mut review = None;
    let mut unsent = None;
    let (b, other) = if let Some(stage) = copy {
        b.initial_sync_backup(path.display().to_string()).unwrap();
        let m = Arc::new(Mac::default());
        let c = open(&path, m.clone());
        assert!(c.pending_replica_installation().unwrap().is_none());
        let before = tabs(&c);
        c.create_tab("w".into(), "https://copy.test".into()).unwrap();
        unsent = Some(tabs(&c).into_iter().find(|id| !before.contains(id)).unwrap());
        if !matches!(stage, RemovedCopy::BeforeReview) {
            let approved = c.review_replica_replacement(keys.clone(), m.clone()).unwrap();
            if matches!(stage, RemovedCopy::AfterSend) {
                target = sync_fixed(approved.new_device.clone()).unwrap();
                m.refuse_pin.store(true, SeqCst);
                assert!(c.replace_replica_writer(keys.clone(), approved.clone(), m.clone()).is_err());
                m.refuse_pin.store(false, SeqCst);
                advance(61_000);
                sync();
            }
            review = Some(approved);
        }
        (c, m)
    } else { (b, other) };
    advance(61_000);
    let latest = restore_replica_group(group.credential_bytes().unwrap(), mac.clone()).unwrap();
    remove_and_switch(&a, &mac, &latest, &[target]);
    let SyncReplicaProgress::Rotated { credentials } = sync().progress else { panic!() };
    if let Some(approved) = review {
        assert!(b.replace_replica_writer(keys.clone(), approved, other.clone()).is_err());
    } else if copy.is_some() {
        for status in [401, 403, 503] {
            other.deny_bootstrap.store(status, SeqCst);
            assert!(b.review_replica_replacement(keys.clone(), other.clone()).is_err());
            assert!(!b.replica_retired().unwrap_or(false));
        }
        other.deny_bootstrap.store(0, SeqCst);
        assert!(b.review_replica_replacement(keys.clone(), other.clone()).is_err());
    } else {
        assert!(b.run_replica_sync(keys.clone(), other.clone(), true, true).is_err());
    }
    assert!(b.replica_retired().unwrap());
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    a.run_replica_sync(current.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    a.archive_item("w".into(), returning.clone()).unwrap();
    a.delete_archive_item("w".into(), returning.clone()).unwrap();
    let check_restart = !another && !phrase && copy.is_none();
    if check_restart {
        a.show_space("w".into(), "home".into()).unwrap();
        a.create_tab("w".into(), "https://rejoin.test".into()).unwrap();
    }
    let sync = || { a.run_replica_sync(current.credential_bytes().unwrap(), mac.clone(), true, true).unwrap(); };
    sync();
    if !another && copy.is_none() {
        collect_through_head(&mac, &current, || { advance(61_000); sync(); });
    }
    assert!(!tabs(&a).contains(&returning));
    let (a, mac, current) = if another {
        SECOND_GROUP.store(true, SeqCst);
        let (c, third, _, next) = creator();
        (c, third, next)
    } else { (a, mac, current) };
    let b = open(&path, other.clone());
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let local = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    let backup = dir.join("rejoin").display().to_string();
    let prior = other.pins.lock().unwrap().clone();
    let joined = if phrase {
        if copy.is_none() && !another {
            let refused = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
                origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
            }, other.clone());
            assert!(matches!(refused, Err(CoreError::Store { message }) if message == "Recovery phrase rejected"));
            assert!(tabs(&b).contains(&local));
            assert!(*other.pins.lock().unwrap() == prior);
            assert!(other.recovery_read().unwrap().is_none());
        }
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(current.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
        }, other.clone()).unwrap();
        let preview = |choices| action.preview(backup.clone(), choices, vec![], other.clone()).unwrap().initial;
        let first = preview("{}".into());
        let choices = if first.readiness { "{}".into() } else { map_profile(&first) };
        let ready = preview(choices.clone());
        assert!(ready.readiness, "{}", ready.preview_json);
        let review: serde_json::Value = serde_json::from_str(&ready.preview_json).unwrap();
        assert_eq!(review["summary"].to_string().contains("returning.test"), another, "{}", review["summary"]);
        let confirm = || action.confirm(b.clone(), SyncInitialApproval { backup:backup.clone(), approval:ready.approval.clone(), choices:choices.clone(), creator:false },
            SyncReplicaRecoverySelection { lost:vec![], keep:vec![], reviewed:vec![] },other.clone()).unwrap();
        confirm();
        b.cancel_replica_recovery(None, other.clone()).unwrap();
        assert!(other.recovery_read().unwrap().is_none());
        assert!(other.pins.lock().unwrap().as_ref() == prior.as_ref());
        let check = restore_replica_group(current.credential_bytes().unwrap(), mac.clone()).unwrap();
        assert_eq!(check.recovery_phrase().unwrap(), current.recovery_phrase().unwrap());
        assert_eq!(check.epoch.roster_tip(), current.epoch.roster_tip());
        confirm();
        for _ in 0..10 {
            match b.advance_replica_recovery(None, other.clone()).unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => break,
                _ => panic!("unexpected recovery review"),
            }
        }
        let saved = other.installed.lock().unwrap().clone().unwrap();
        restore_replica_group(saved, other.clone()).unwrap()
    } else {
        let rejoin = admit(&a, &mac, &current, &b, &other, backup);
        assert!(other.pins.lock().unwrap().as_ref() == prior.as_ref());
        other.interrupt_pin.store(true, SeqCst);
        let error = install(&rejoin, &other).unwrap_err();
        assert!(!other.interrupt_pin.load(SeqCst), "{error:?}");
        rejoin.1
    };
    drop(b);
    let (b, edit) = if check_restart {
        let (b, id) = edit_after_restart(&path, &other, "https://rejoin.test");
        (b, Some(id))
    } else { (open(&path, other.clone()), None) };
    assert!(!b.replica_retired().unwrap());
    assert_eq!(b.store.replica_local().unwrap().history_purges.values().map(|(_, id, _)| id).collect::<Vec<_>>(),
        if another { vec![] } else { vec![&returning] });
    let new = joined.device.keys.candidate().unwrap().id;
    assert_ne!(old, new);
    assert_eq!(joined.replica_devices().unwrap().len(), 2);
    assert!(tabs(&b).contains(&local));
    advance(61_000);
    let run = || b.run_replica_sync(joined.credential_bytes().unwrap(), other.clone(), true, true);
    assert_eq!(run().unwrap().pending, 0);
    a.run_replica_sync(current.credential_bytes().unwrap(), mac.clone(), true, true).unwrap();
    assert!(tabs(&a).contains(&local));
    if let Some(id) = edit {
        assert!(tabs(&a).contains(&id));
        split_test::same_contents(&a, &b);
    }
    split_test::no_live_item_under_a_removed_space(&a);
    split_test::no_live_item_under_a_removed_space(&b);
    if let Some(id) = unsent { assert!(tabs(&b).contains(&id) && tabs(&a).contains(&id)); }
    for store in [&a.store, &b.store] {
        let state = store.replica_local().unwrap();
        assert_eq!(state.items.values().filter(|i| matches!(&i.kind,
            ararat_core::model::ItemKind::Tab { url, .. } if url.contains("returning.test"))).count(), usize::from(another));
    }
    remove_and_switch(&a, &mac, &current, &[new]);
    assert!(run().is_err());
    assert!(b.replica_retired().unwrap());
}

#[test]
fn replacement_history_failure_reaches_settings() {
    let error = CoreError::from(ararat_core::storage::StoreError::replacement_history_not_covered());
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::ReplacementHistoryNotCovered, .. }));
}

#[test]
#[ignore]
fn replica_replacement_collected() { replace_collected(false, false); }

#[test]
#[ignore]
fn replica_replacement_at_pinned_floor() { replace_collected(false, true); }

#[test]
#[ignore]
fn replica_replacement_changed_epoch() { replace_collected(true, false); }

#[test]
#[ignore]
fn replica_replacement_pinned_epoch() { replace_collected(true, true); }

#[test]
#[ignore]
fn replica_replacement_late_approval() { collected_copy(false, true, true); }

#[test]
#[ignore]
fn replacement_keep_becomes_discard() {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let path = dir.join("old.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    let restored = open(&path, copy.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let unsent = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    let keep = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    assert!(keep.reset.is_none());
    a.create_tab("w".into(), "https://later.test".into()).unwrap();
    collect_through_head(&mac, &group, || {
        advance(61_000);
        assert_eq!(a.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap().pending, 0);
    });
    let result = restored.replace_replica_writer(keys.clone(), keep.clone(), copy.clone());
    assert!(matches!(result, Err(CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired })
        if message == "Stale reset confirmation"));
    assert!(copy.log.lock().unwrap().iter().all(|r| !r.2.ends_with("/membership")));
    assert!(tabs(&restored).contains(&unsent));
    let fresh = restored.refresh_replica_replacement(keys.clone(), keep, copy.clone()).unwrap();
    assert_eq!(fresh.reset.as_ref().unwrap().edits, 1);
    assert!(tabs(&restored).contains(&unsent));
    let new = restored.replace_replica_writer(keys, fresh, copy.clone()).unwrap();
    assert_eq!(restored.run_replica_sync(new, copy, true, true).unwrap().matched, Some(1));
    assert!(!tabs(&restored).contains(&unsent));
}

#[test]
#[ignore]
fn slot_race_detects_copy() {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let b = open(&path, copy.clone());
    a.create_tab("w".into(), "https://first.test".into()).unwrap();
    b.create_tab("w".into(), "https://second.test".into()).unwrap();
    let pending = tabs(&b);
    let original = keys.clone();
    let mut sent = false;
    *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/slot") && !sent {
            sent = true;
            assert_eq!(a.run_replica_sync(original.clone(), mac.clone(), false, true).unwrap().pending, 0);
        }
        false
    }));
    advance(61_000);
    let result = b.run_replica_sync(keys.clone(), copy.clone(), false, true);
    assert!(matches!(result, Err(CoreError::Store { message } | CoreError::Sync { message, .. })
        if message == "Restored sync writer"));
    assert!(!b.replica_writer_identity(keys).unwrap().pins_survived);
    assert!(pending.iter().all(|id| tabs(&b).contains(id)));
    let log = copy.log.lock().unwrap();
    assert_eq!(log.iter().filter(|r| r.2.ends_with("/slot") && r.3 == 409).count(), 1);
    assert!(!log.iter().any(|r| r.2.ends_with("/commit")));
}

#[test]
#[ignore]
fn lost_slot_reply_sends_once() {
    let (a, mac, _, group) = creator();
    let keys = group.credential_bytes().unwrap();
    a.create_tab("w".into(), "https://once.test".into()).unwrap();
    let sync = || a.run_replica_sync(keys.clone(), mac.clone(), false, true);
    let start = mac.log.lock().unwrap().len();
    mac.lose_reply.lock().unwrap().replace("/slot".into());
    assert!(sync().is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    advance(1_000);
    let retry = sync().unwrap();
    if retry.pending != 0 {
        advance(61_000);
        assert_eq!(sync().unwrap().pending, 0);
    }
    assert!(a.replica_writer_identity(keys.clone()).unwrap().pins_survived);
    let log = mac.log.lock().unwrap();
    assert_eq!(log[start..].iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

fn replace_collected(rotate: bool, pinned: bool) { collected_copy(rotate, pinned, false); }

fn collected_copy(rotate: bool, pinned: bool, delayed: bool) {
    let (a, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let sync = || a.run_replica_sync(keys.clone(), mac.clone(), true, true);
    let before = tabs(&a);
    a.create_tab("w".into(), "https://gone.test".into()).unwrap();
    assert_eq!(sync().unwrap().pending, 0);
    let gone = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    let path = dir.join("old.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let copy = Arc::new(Mac::default());
    let restored = open(&path, copy.clone());
    let review = || restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    *copy.throttle.lock().unwrap() = Some(("page", SyncHttpResponse {
        status: 409, retry_after: None, body: encode(&array([uint(409), Value::Null])),
    }));
    assert!(restored.review_replica_replacement(keys.clone(), copy.clone()).is_err());
    let earlier = review();
    assert!(earlier.reset.is_none());
    a.archive_item("w".into(), gone.clone()).unwrap();
    a.delete_archive_item("w".into(), gone.clone()).unwrap();
    let collect = || collect_through_head(&mac, &group, || {
        advance(61_000);
        assert_eq!(sync().unwrap().pending, 0);
    });
    collect();
    let submit = |r| restored.replace_replica_writer(keys.clone(), r, copy.clone());
    assert!(matches!(submit(earlier), Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
    let zero = review();
    let reset = zero.reset.as_ref().unwrap();
    assert!(reset.revision < collection_floor(&mac, &group));
    assert_eq!(reset.edits, 0);
    assert!(!reset.pin_present);
    restored.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    assert!(matches!(submit(zero), Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
    assert!(copy.log.lock().unwrap().iter().all(|row| !row.2.ends_with("/membership") && !row.2.ends_with("/commit")));
    if rotate {
        if pinned {
            *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
        }
        let approved = review();
        switch_epoch(&a, &mac, &group);
        assert!(matches!(submit(approved), Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
        assert!(tabs(&restored).contains(&gone));
        assert!(copy.log.lock().unwrap().iter().all(|row| !row.2.ends_with("/membership")));
        let updated = review();
        assert!(updated.reset.is_some());
        let new = submit(updated).unwrap();
        assert_eq!(restored.run_replica_sync(new, copy.clone(), true, true).unwrap().matched, Some(1));
        assert!(!tabs(&restored).contains(&gone));
        assert!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/ack") && row.3 == 200).count() >= 2);
        return;
    }
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let saved = review();
    assert!(saved.reset.as_ref().unwrap().pin_present);
    assert_eq!(saved.reset.as_ref().unwrap().edits, 1);
    if delayed {
        copy.delay_membership.store(true, SeqCst);
        assert!(submit(saved.clone()).is_err());
        let request = copy.delayed.lock().unwrap().take().unwrap();
        restored.create_tab("w".into(), "https://late.test".into()).unwrap();
        assert!(matches!(submit(saved.clone()), Err(CoreError::Sync { message, .. }) if message == "Stale reset confirmation"));
        let refreshed = restored.refresh_replica_replacement(keys.clone(), saved.clone(), copy.clone()).unwrap();
        assert_eq!(refreshed.reset.as_ref().unwrap().edits, 2);
        assert_eq!(refreshed.new_device, saved.new_device);
        assert_eq!(refreshed.candidate, saved.candidate);
        assert_eq!(copy.request(request).unwrap().status, 200);
        let new = submit(refreshed).unwrap();
        assert_eq!(sync_credential_device(new.clone()).unwrap(), saved.new_device);
        assert_eq!(restored.run_replica_sync(new, copy.clone(), true, true).unwrap().matched, Some(2));
        return;
    }
    if pinned {
        let mut sent = false;
        *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
            sent |= url.ends_with("/membership");
            sent && url.ends_with("/page")
        }));
        let mut approved = saved;
        assert!(submit(approved.clone()).is_err());
        copy.before.lock().unwrap().take();
        restored.create_tab("w".into(), "https://late.test".into()).unwrap();
        assert!(matches!(submit(approved.clone()), Err(CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. })));
        approved = restored.refresh_replica_replacement(keys.clone(), approved, copy.clone()).unwrap();
        assert_eq!(approved.reset.as_ref().unwrap().edits, 2);
        let new = submit(approved).unwrap();
        assert_eq!(restored.run_replica_sync(new, copy.clone(), true, true).unwrap().matched, Some(2));
        assert_eq!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/membership") && row.3 == 200).count(), 1);
        return;
    }
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let earlier = client.state_request(1, &read, client.time().unwrap(), "page", encode(&array([text("start")]))).unwrap();
    assert_eq!(earlier.status, 200);
    a.create_tab("w".into(), "https://current.test".into()).unwrap();
    collect();
    let prior = copy.pins.lock().unwrap().replace(mac.pin_read().unwrap().unwrap());
    *copy.old_page.lock().unwrap() = Some(earlier.body);
    let error = restored.review_replica_replacement(keys.clone(), copy.clone()).err().unwrap();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::ReplacementHistoryNotCovered, .. }), "{error}");
    *copy.pins.lock().unwrap() = prior;
    let local = tabs(&restored);
    *copy.lose_reply.lock().unwrap() = Some("/membership".into());
    copy.refuse_pin.store(true, SeqCst);
    let error = submit(saved.clone()).unwrap_err();
    assert!(error.to_string().contains("Independent writer advance failed"), "{error}");
    assert!(copy.lose_reply.lock().unwrap().is_none());
    assert_eq!(tabs(&restored).into_iter().collect::<std::collections::BTreeSet<_>>(),
               local.into_iter().collect());
    drop(restored);
    copy.refuse_pin.store(false, SeqCst);
    let restored = open(&path, copy.clone());
    let new = restored.replace_replica_writer(keys.clone(), saved.clone(), copy.clone()).unwrap();
    assert_eq!(restored.replace_replica_writer(keys.clone(), saved, copy.clone()).unwrap(), new);
    let result = restored.run_replica_sync(new, copy.clone(), true, true).unwrap();
    assert_eq!(result.matched, Some(1));
    assert_eq!(result.pending, 0);
    assert!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/ack") && row.3 == 200).count() >= 2);
    assert!(!tabs(&restored).contains(&gone));
    assert_eq!(restored.store.replica_local().unwrap().history_purges.values()
        .filter(|(_, id, _)| id == &gone).count(), 1);
    assert_eq!(tabs(&restored).into_iter().collect::<std::collections::BTreeSet<_>>(),
               tabs(&a).into_iter().collect());
    assert_eq!(copy.log.lock().unwrap().iter().filter(|row| row.2.ends_with("/membership") && row.3 == 200).count(), 1);
    assert!(matches!(sync(), Err(CoreError::Sync { message, .. }) if message == "Writer replaced"));
}

#[test]
#[ignore]
fn replacement_keeps_history_of_a_tab_made_again_under_its_id() { replaced_copy_history(false); }

#[test]
#[ignore]
fn replacement_after_rotation_keeps_history_of_a_tab_made_again_under_its_id() { replaced_copy_history(true); }

fn replaced_copy_history(rotate: bool) {
    use ararat_core::model::{Op, Record};
    let (a, mac, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    let open_tab = |url: &str| {
        let before = tabs(&a);
        a.create_tab("w".into(), url.into()).unwrap();
        tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap()
    };
    let [gone, remade, stored] = ["https://gone.test", "https://remade.test", "https://stored.test"].map(open_tab);
    assert_eq!(a.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap().pending, 0);
    let path = dir.join("old.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let row = a.workspace.lock().unwrap().items[&remade].clone();
    for id in [&gone, &remade, &stored] { a.archive_item("w".into(), id.clone()).unwrap(); }
    for id in [&gone, &remade] { a.delete_archive_item("w".into(), id.clone()).unwrap(); }
    let collect = || collect_through_head(&mac, &group, || {
        advance(61_000);
        assert_eq!(a.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap().pending, 0);
    });
    collect();
    let op = Op::Put(Record::Item(row));
    a.store.write_confirmed(vec![op.clone()]).unwrap();
    a.workspace.lock().unwrap().apply(&op);
    collect();
    if rotate {
        switch_epoch(&a, &mac, &group);
    }
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    let approved = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    assert!(approved.reset.is_some());
    keys = restored.replace_replica_writer(keys.clone(), approved, copy.clone()).unwrap();
    assert_eq!(restored.run_replica_sync(keys, copy, true, true).unwrap().matched, Some(0));
    let saved = restored.store.replica_local().unwrap();
    assert!(!saved.items.contains_key(&gone));
    assert!(saved.items.contains_key(&remade) && saved.is_archived(&stored));
    assert_eq!(saved.history_purges.values().map(|(_, id, _)| id).collect::<std::collections::BTreeSet<_>>(),
               [&gone, &stored].into());
}

fn stage_recovery(workspace: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &SyncGroupAction, backup: String, lost: Vec<Vec<u8>>) -> Result<(), CoreError> {
    stage_with_keep(workspace, mac, group, backup, lost, vec![], DEFAULT_PROFILE)
}

#[test]
#[ignore]
fn recovery_keeps_selected_mac() {
    let (a, owner, dir, group) = creator();
    let (b, peer) = second(&dir, "kept");
    let joined = admit(&a, &owner, &group, &b, &peer, dir.join("before-kept").display().to_string());
    install(&joined, &peer).unwrap();
    let lost = group.device.keys.candidate().unwrap().id.to_vec();
    let keep = joined.1.device.keys.candidate().unwrap().id.to_vec();
    let (copy, mac) = second(&dir, "recover");
    advance(61_000);
    stage_with_keep(&copy, &mac, &group, dir.join("before-recovery").display().to_string(),
        vec![lost.clone()], vec![keep.clone()], DEFAULT_PROFILE).unwrap();
    for _ in 0..30 {
        match copy.advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => break,
            _ => panic!("unexpected recovery step"),
        }
    }
    let credentials = mac.installed.lock().unwrap().clone().unwrap();
    let current = restore_replica_group(credentials, mac).unwrap();
    let devices = current.replica_devices().unwrap();
    assert_eq!(devices.len(), 2);
    assert!(devices.iter().any(|d| d.id == keep));
    assert!(!devices.iter().any(|d| d.id == lost));
    let mut keys = joined.1.credential_bytes().unwrap();
    settle_copy(&b, &peer, &mut keys);
    assert_eq!(restore_replica_group(keys, peer).unwrap().epoch_number(), 2);
}

fn stage_with_keep(workspace: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &SyncGroupAction,
                   backup: String, lost: Vec<Vec<u8>>, keep: Vec<Vec<u8>>, target: ProfileId) -> Result<(), CoreError> {
    workspace.initial_sync_backup(backup.clone()).unwrap();
    let action = start_replica_recovery(group.recovery_phrase().unwrap(), group.deployment(), mac.clone()).unwrap();
    let preview = |choices| action.preview(backup.clone(), choices, lost.clone(), mac.clone()).unwrap();
    let first = preview("{}".into());
    let mut choices = if first.initial.readiness { "{}".into() } else { map_profile_to(&first.initial, target) };
    let mut review = preview(choices.clone());
    if !review.initial.readiness {
        choices = answer_profile_names(&review.initial);
        review = preview(choices.clone());
    }
    assert!(review.initial.readiness, "{}", review.initial.preview_json);
    action.confirm(workspace.clone(), SyncInitialApproval {
        backup, choices, approval: review.initial.approval, creator: false,
    }, SyncReplicaRecoverySelection { lost, keep, reviewed: review.removals }, mac.clone())
}

#[test]
#[ignore]
fn recovery_preview_superseded() { recovery_preview_conflict(false); }

#[test]
#[ignore]
fn recovery_preview_expired() { recovery_preview_conflict(true); }

fn recovery_preview_conflict(expired: bool) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let backup = dir.join("review-backup").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone()).unwrap();
    let preview = |choices| action.preview(backup.clone(), choices, vec![], mac.clone()).unwrap();
    let first = preview("{}".into());
    let choices = if first.initial.readiness { "{}".into() } else { map_profile(&first.initial) };
    let review = preview(choices.clone());
    assert!(review.initial.readiness);
    advance(61_000);
    let held = if expired {
        let keys = group.credential_bytes().unwrap();
        let change = a.review_replica_rotation(keys.clone(), vec![], owner.clone()).unwrap();
        a.prepare_replica_rotation(keys.clone(), change, vec![], owner.clone()).unwrap();
        a.advance_replica_rotation(keys, false, owner.clone()).unwrap();
        advance(11 * 60_000);
        owner
    } else {
        let (c, other) = second(&dir, "other");
        let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
        stage_recovery(&c, &other, &group, dir.join("other-backup").display().to_string(), lost).unwrap();
        assert!(other.log.lock().unwrap().iter().any(|r| r.2.ends_with("/prepare") && r.3 == 200));
        other
    };
    assert!(held.log.lock().unwrap().iter().any(|r| r.2.ends_with("/freeze") && r.3 == 200));
    let start = mac.log.lock().unwrap().len();
    let result = action.confirm(b, SyncInitialApproval {
        backup, choices, approval: review.initial.approval, creator: false,
    }, SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: review.removals }, mac.clone());
    let log = mac.log.lock().unwrap();
    assert!(log[start..].iter().any(|r| r.2.ends_with("/prepare") && r.3 == 409));
    assert!(log[start..].iter().any(|r| r.2.contains("/bootstrap?") && matches!(r.3, 401 | 403)));
    assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after: None }, .. })), "{result:?}");
    assert!(mac.recovery_read().unwrap().is_none());
}

#[test]
#[ignore]
fn recovery_conflict_during_review() {
    use crate::SyncFailureKind::{GroupBusy, JoinChanged};
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let backup = dir.join("before-conflict").display().to_string();
    b.initial_sync_backup(backup.clone()).unwrap();
    let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone()).unwrap();
    let preview = || action.preview(backup.clone(), "{}".into(), vec![], mac.clone());
    let conflict = |delay| {
        mac.throttle.lock().unwrap().replace(("prepare", SyncHttpResponse {
            status: 409, retry_after: None, body: encode(&array([uint(409), delay])),
        }));
        preview().err().unwrap()
    };
    assert!(matches!(conflict(uint(123)), CoreError::Sync { kind: GroupBusy { retry_after: Some(123) }, .. }));
    assert!(matches!(conflict(Value::Null), CoreError::Sync { kind: GroupBusy { retry_after: None }, .. }));
    preview().unwrap();
    let before = mac.log.lock().unwrap().len();
    assert!(matches!(conflict(Value::Null), CoreError::Sync { kind: GroupBusy { retry_after: None }, .. }));
    for route in ["/bootstrap?", "/page"] {
        assert!(mac.log.lock().unwrap()[before..].iter().any(|r| r.2.contains(route) && r.3 == 200));
    }
    advance(61_000);
    a.create_tab("w".into(), "https://changed.test/".into()).unwrap();
    settle_copy(&a, &owner, &mut group.credential_bytes().unwrap());
    assert!(matches!(conflict(Value::Null), CoreError::Sync { kind: JoinChanged, .. }));
    assert!(mac.recovery_read().unwrap().is_none());
}

#[test]
#[ignore]
fn recovery_new_head() { recovery_edit(false, false, false); }

#[test]
#[ignore]
fn recovery_new_head_lost_reply() { recovery_edit(false, true, false); }

#[test]
#[ignore]
fn recovery_new_content() { recovery_edit(true, false, false); }

#[test]
#[ignore]
fn recovery_rotation_new_head() { recovery_edit(false, false, true); }

#[test]
#[ignore]
fn recovery_rotation_new_head_lost_reply() { recovery_edit(false, true, true); }

#[test]
#[ignore]
fn recovery_rotation_new_content() { recovery_edit(true, false, true); }

fn update_page_title(a: &WorkspaceStore, title: &str) {
    let mut w = a.workspace.lock().unwrap();
    let mut item = w.items.values().find(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. })).unwrap().clone();
    let ararat_core::model::ItemKind::Tab { saved_title, .. } = &mut item.kind else { unreachable!() };
    *saved_title = Some(title.into());
    let op = Op::Put(Record::Item(item));
    w.apply(&op);
    a.store.write_confirmed(vec![op]).unwrap();
}

#[test]
#[ignore]
fn recovery_restart_late_add() { restart_late_add(false); }

#[test]
#[ignore]
fn recovery_restart_late_add_before_freeze() { restart_late_add(true); }

fn restart_late_add(freeze: bool) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let reopen = || open(&dir.join("recover.sqlite"), mac.clone());
    let resume = || reopen().advance_replica_recovery(None, mac.clone());
    let backup = |name| dir.join(name).display().to_string();
    stage_recovery(&b, &mac, &group, backup("first"), vec![]).unwrap();
    drop(b);
    mac.hold_switch.store(true, SeqCst);
    assert!(resume().is_err());
    let held = mac.held_switch.lock().unwrap().take().unwrap();
    let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
    if freeze {
        *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/freeze")));
    } else {
        mac.stop_after_plan.store(true, SeqCst);
    }
    assert!(stage_recovery(&reopen(), &mac, &group, backup("stop"), lost.clone()).is_err());
    mac.before.lock().unwrap().take();
    assert!(!mac.stop_after_plan.load(SeqCst));
    let saved = mac.recovery_read().unwrap().unwrap();
    if freeze {
        assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    } else {
        assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::Review));
        assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
    }
    assert_eq!(mac.request(held).unwrap().status, 200);

    for stop in [&mac.refuse_credentials, &mac.stop_after_plan] {
        stop.store(true, SeqCst);
        assert!(resume().is_err());
        assert!(!stop.load(SeqCst));
    }
    assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::NeedsApproval { not_removed, .. } if not_removed == lost));
    let backup = backup("updated");
    reopen().initial_sync_backup(backup.clone()).unwrap();
    let choices = serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["choices"].as_str().unwrap().to_owned();
    let initial = reopen().preview_recovered_merge(backup.clone(), choices.clone(), mac.clone()).unwrap().unwrap();
    let approval = SyncInitialApproval { backup, choices, approval: initial.approval, creator: false };
    mac.interrupt_pin.store(true, SeqCst);
    assert!(reopen().advance_replica_recovery(Some(approval), mac.clone()).is_err());
    assert!(!mac.interrupt_pin.load(SeqCst));
    for stop in [&mac.refuse_install, &mac.refuse_clear] {
        stop.store(true, SeqCst);
        assert!(resume().is_err());
        assert!(!stop.load(SeqCst));
    }
    assert!(matches!(resume().unwrap(), SyncReplicaRecoveryStep::Installed));
    assert!(mac.recovery_read().unwrap().is_none());
    let mut keys = mac.installed.lock().unwrap().clone().unwrap();
    assert_eq!(restore_replica_group(keys.clone(), mac.clone()).unwrap().replica_devices().unwrap().len(), 2);
    assert_eq!(reopen().replica_notices().unwrap().not_removed, lost);
    assert!(reopen().unseen_recovery_phrase(keys.clone(), mac.clone()).unwrap().is_none());
    reopen().dismiss_replica_not_removed(lost).unwrap();
    assert!(reopen().replica_notices().unwrap().not_removed.is_empty());
    settle_copy(&reopen(), &mac, &mut keys);
    settle_copy(&reopen(), &mac, &mut keys);
    settle_copy(&a, &owner, &mut group.credential_bytes().unwrap());
    assert_eq!(a.store.replica_local().unwrap().items.values().filter(|item| matches!(&item.kind,
        ararat_core::model::ItemKind::Tab { url, .. } if url.trim_end_matches('/') == "https://recover.test")).count(), 1);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn recovery_restart_check_add() { interrupted_plan("check_add"); }

#[test]
#[ignore]
fn recovery_restart_check_rotate() { interrupted_plan("check_rotate"); }

#[test]
#[ignore]
fn recovery_restart_abort_add() { interrupted_plan("abort_add"); }

#[test]
#[ignore]
fn recovery_restart_abort_rotate() { interrupted_plan("abort_rotate"); }

#[test]
#[ignore]
fn recovery_restart_refresh() { interrupted_plan("refresh"); }

#[test]
#[ignore]
fn recovery_restart_upload() { interrupted_plan("upload"); }

#[test]
#[ignore]
fn recovery_restart_same_abort() { interrupted_plan("same_abort"); }

fn interrupted_plan(case: &str) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let reopen = || open(&path, mac.clone());
    let next = || reopen().advance_replica_recovery(None, mac.clone());
    let cancel = || reopen().cancel_replica_recovery(None, mac.clone());
    let backup = |name| dir.join(name).display().to_string();
    let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
    let abort = case.contains("abort");
    stage_recovery(&b, &mac, &group, backup("first"), if abort { lost.clone() } else { vec![] }).unwrap();
    drop(b);
    let db = rusqlite::Connection::open(&path).unwrap();
    let record = || db.query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    if case == "upload" {
        let mut plan: serde_json::Value = serde_json::from_slice(&mac.recovery_read().unwrap().unwrap()).unwrap();
        plan["plan"]["approval"][0] = (plan["plan"]["approval"][0].as_u64().unwrap() ^ 1).into();
        *mac.recovery.lock().unwrap() = Some(serde_json::to_vec(&plan).unwrap());
        assert!(matches!(next(), Err(CoreError::Store { message }) if message == "Recovery confirmation changed"));
        assert!(cancel().is_err());
        return;
    }
    if case == "same_abort" {
        mac.deny_abort.store(true, SeqCst);
        mac.deny_bootstrap.store(503, SeqCst);
        assert!(cancel().is_err());
        mac.deny_bootstrap.store(0, SeqCst);
        advance(1_900_000);
        let saved = record();
        let plan = mac.recovery_read().unwrap().unwrap();
        assert!(matches!(stage_recovery(&reopen(), &mac, &group, backup("same"), vec![]),
            Err(CoreError::Store { message }) if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."));
        assert!(saved == record() && mac.recovery_read().unwrap().as_ref() == Some(&plan));
        mac.deny_abort.store(false, SeqCst);
        assert!(matches!(cancel().unwrap(), SyncReplicaRecoveryStep::Cancelled));
        return;
    }
    let current = if case == "refresh" {
        advance(61_000);
        update_page_title(&a, "Updated");
        a.run_replica_sync(group.credential_bytes().unwrap(), owner, true, true).unwrap();
        mac.stop_after_plan.store(true, SeqCst);
        assert!(next().is_err());
        group
    } else {
        if !abort {
            mac.hold_switch.store(true, SeqCst);
            assert!(next().is_err() && mac.held_switch.lock().unwrap().is_some());
        }
        advance(1_900_000);
        remove_and_switch(&a, &owner, &group, &[]);
        let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap().progress else { panic!() };
        let current = restore_replica_group(credentials, owner).unwrap();
        if abort { assert!(cancel().is_err()); }
        let prior = record();
        mac.stop_after_plan.store(true, SeqCst);
        let selection = if case.ends_with("rotate") { lost.clone() } else { vec![] };
        assert!(stage_recovery(&reopen(), &mac, &current, backup("stop"), selection).is_err());
        assert!(prior == record());
        current
    };
    assert!(!mac.stop_after_plan.load(SeqCst));
    let saved = record();
    let plan = mac.recovery_read().unwrap().unwrap();
    assert!(matches!(cancel().unwrap(), SyncReplicaRecoveryStep::Review));
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Review));
    assert!(saved == record() && mac.recovery_read().unwrap().as_ref() == Some(&plan));
    let selection = if case.ends_with("rotate") { lost } else { vec![] };
    stage_recovery(&reopen(), &mac, &current, backup("again"), selection).unwrap();
    for _ in 0..20 {
        match next().unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => return,
            _ => panic!("unexpected review"),
        }
    }
    panic!("recovery stalled");
}

fn recovery_edit(changed: bool, lose: bool, rotate: bool) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let backup = dir.join("backup").display().to_string();
    if rotate {
        mac.throttle.lock().unwrap().replace(("freeze", SyncHttpResponse {
            status: 409, retry_after: None, body: encode(&array([uint(409), Value::Null])),
        }));
        let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
        assert!(matches!(stage_recovery(&b, &mac, &group, backup, lost),
            Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after: None }, .. })));
    } else {
        stage_recovery(&b, &mac, &group, backup, vec![]).unwrap();
    }
    drop(b);
    advance(61_000);
    if changed {
        a.create_tab("w".into(), "https://changed.test/".into()).unwrap();
    } else {
        update_page_title(&a, "Updated");
    }
    a.run_replica_sync(group.credential_bytes().unwrap(), owner, true, true).unwrap();
    let route = if rotate { "/switch" } else { "/devices" };
    if lose { mac.lose_reply.lock().unwrap().replace(route.into()); }
    let next = || open(&dir.join("recover.sqlite"), mac.clone()).advance_replica_recovery(None, mac.clone());

    let mut interrupted = false;
    for _ in 0..20 {
        let result = next();
        if lose && !interrupted && result.is_err() && mac.lose_reply.lock().unwrap().is_none() {
            interrupted = true;
            continue;
        }
        match result.unwrap() {
            SyncReplicaRecoveryStep::Pending => continue,
            SyncReplicaRecoveryStep::Review if changed => break,
            SyncReplicaRecoveryStep::Installed if !changed => break,
            _ => panic!("wrong recovery decision"),
        }
    }
    let log = mac.log.lock().unwrap();
    assert_eq!(interrupted, lose);
    let posts = log.iter().filter(|r| r.2.ends_with(route)).map(|r| r.3).collect::<Vec<_>>();
    if !rotate { assert!(posts.contains(&400), "{posts:?}"); }
    assert_eq!(posts.iter().filter(|s| **s == 200).count(), usize::from(!changed));
    assert_eq!(mac.installed.lock().unwrap().is_some(), !changed);
    assert_eq!(mac.recovery_read().unwrap().is_some(), changed);
}

#[test]
#[ignore]
fn recovery_removed_add() { recovery_removed(false, false); }

#[test]
#[ignore]
fn recovery_removed_add_lost_reply() { recovery_removed(false, true); }

#[test]
#[ignore]
fn recovery_removed_rotate() { recovery_removed(true, false); }

#[test]
#[ignore]
fn recovery_removed_rotate_lost_reply() { recovery_removed(true, true); }

fn recovery_removed(rotate: bool, lose: bool) {
    let (a, owner, dir, group) = creator();
    let lost = if rotate {
        let (old, other) = second(&dir, "old");
        let peer = admit(&a, &owner, &group, &old, &other, dir.join("before-old").display().to_string());
        install(&peer, &other).unwrap();
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap();
        vec![peer.1.device.keys.candidate().unwrap().id.to_vec()]
    } else { vec![] };
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let open_b = || open(&path, mac.clone());
    let next = || open_b().advance_replica_recovery(None, mac.clone());
    advance(61_000);
    stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost).unwrap();
    drop(b);
    let route = if rotate { "/switch" } else { "/devices" };
    if lose { mac.lose_reply.lock().unwrap().replace(route.into()); }
    for _ in 0..20 {
        let result = next();
        if mac.log.lock().unwrap().iter().any(|r| r.2.ends_with(route) && r.3 == 200) {
            assert_eq!(result.is_err(), lose);
            break;
        }
        assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    let b = open_b();
    b.create_tab("w".into(), "https://unsent.test/".into()).unwrap();
    let local = b.store.replica_local().unwrap();
    drop(b);
    if !lose { assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::NeedsApproval { .. })); }
    advance(61_000);
    let sync = |g: &SyncGroupAction| a.run_replica_sync(g.credential_bytes().unwrap(), owner.clone(), true, true).unwrap();
    let current = match sync(&group).progress {
        SyncReplicaProgress::Rotated { credentials } => restore_replica_group(credentials, owner.clone()).unwrap(),
        _ => restore_replica_group(group.credential_bytes().unwrap(), owner.clone()).unwrap(),
    };
    sync(&current);
    let members = current.replica_devices().unwrap();
    assert_eq!(members.len(), 2);
    let id = members.into_iter().find(|d| !d.own).unwrap().id;
    remove_and_switch(&a, &owner, &current, &[id.try_into().unwrap()]);
    let SyncReplicaProgress::Rotated { credentials } = sync(&current).progress else { panic!() };
    let after = restore_replica_group(credentials, owner.clone()).unwrap();
    sync(&after);
    let retry = start_replica_recovery(after.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone()).unwrap();
    assert!(matches!(retry.preview(dir.join("removed").display().to_string(), "{}".into(), vec![], mac.clone()),
        Err(CoreError::Store { message }) if message == "Signed roster no longer admits this device"));
    assert!(mac.recovery_read().unwrap().is_some());
    for status in [401, 403, 503] {
        mac.deny_bootstrap.store(status, SeqCst);
        assert!(next().is_err(), "bootstrap {status}");
        mac.deny_bootstrap.store(0, SeqCst);
        assert!(mac.recovery_read().unwrap().is_some());
    }
    let db = rusqlite::Connection::open(&path).unwrap();
    let pending = || db.query_row("SELECT EXISTS(SELECT 1 FROM sync_rotation)", [], |r| r.get::<_, bool>(0)).unwrap();
    assert!(pending());
    if lose {
        db.execute_batch("CREATE TRIGGER stop_cleanup BEFORE DELETE ON sync_rotation BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        assert!(next().is_err());
        db.execute_batch("DROP TRIGGER stop_cleanup").unwrap();
        let saved = mac.recovery_read().unwrap().unwrap();
        assert!(serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["removed"].is_array());
        mac.recovery_clear(saved).unwrap();
        assert!(pending());
    } else {
        mac.refuse_clear.store(true, SeqCst);
        assert!(next().is_err());
        assert!(!pending());
        assert!(mac.recovery_read().unwrap().is_some());
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Review));
    }
    assert!(mac.recovery_read().unwrap().is_none());
    let b = open_b();
    assert!(local == b.store.replica_local().unwrap());
    assert!(!b.replica_active());
    assert!(mac.pins.lock().unwrap().is_none());
    advance(61_000);
    if rotate {
        let peer = admit(&a, &owner, &after, &b, &mac, dir.join("again").display().to_string());
        if lose {
            db.execute_batch("CREATE TRIGGER stop_join BEFORE INSERT ON sync_replica WHEN NEW.slot=1 BEGIN SELECT RAISE(ABORT,'join interrupted'); END;").unwrap();
            assert!(matches!(install(&peer, &mac), Err(CoreError::Store { message }) if message.contains("join interrupted")));
            assert!(pending());
            assert!(!b.replica_active());
            db.execute_batch("DROP TRIGGER stop_join").unwrap();
        }
        install(&peer, &mac).unwrap();
        assert!(!pending());
        assert_eq!(peer.1.replica_devices().unwrap().len(), 2);
        return;
    }
    stage_recovery(&b, &mac, &after, dir.join("again").display().to_string(), vec![]).unwrap();
    drop(b);
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Installed));
    let bytes = mac.installed.lock().unwrap().clone().unwrap();
    assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), 2);
}

#[test]
#[ignore]
fn recovery_cancel_add() { cancel_recovery_case(false, "offline"); }

#[test]
#[ignore]
fn recovery_cancel_rotation_after_restart() { cancel_recovery_case(true, "offline"); }

#[test]
#[ignore]
fn recovery_cancel_delayed_switch() { cancel_recovery_case(true, "delayed"); }

#[test]
#[ignore]
fn recovery_cancel_after_switch_wins() { cancel_recovery_case(true, "won"); }

#[test]
#[ignore]
fn recovery_cancel_lost_abort() { cancel_recovery_case(true, "lost"); }

#[test]
#[ignore]
fn recovery_cancel_lost_freeze() { cancel_recovery_case(true, "freeze"); }

#[test]
#[ignore]
fn recovery_review_releases_lease() { cancel_recovery_case(true, "review"); }

#[test]
#[ignore]
fn recovery_review_add() { cancel_recovery_case(false, "review"); }

#[test]
#[ignore]
fn recovery_late_add_unauthorized() { delayed_recovery(false, "unauthorized"); }

#[test]
#[ignore]
fn recovery_late_add_before() { delayed_recovery(false, "before"); }

#[test]
#[ignore]
fn recovery_late_add_after() { delayed_recovery(false, "after"); }

#[test]
#[ignore]
fn recovery_late_rotate_before() { delayed_recovery(true, "before"); }

#[test]
#[ignore]
fn recovery_late_rotate_after() { delayed_recovery(true, "after"); }

#[test]
#[ignore]
fn recovery_phrase_other_group() {
    let (_, _, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    stage_recovery(&b, &mac, &group, dir.join("before-recovery").display().to_string(), vec![]).unwrap();
    let saved = mac.recovery_read().unwrap().unwrap();
    SECOND_GROUP.store(true, SeqCst);
    let (_, _, _, other) = creator();
    let result = start_replica_recovery(other.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone());
    SECOND_GROUP.store(false, SeqCst);
    assert!(matches!(result, Err(CoreError::Store { message })
        if message == "This Mac is still joining another sync group. Enter that group’s recovery phrase to finish."));
    assert!(mac.recovery_read().unwrap().unwrap() == saved);
    assert!(matches!(b.cancel_replica_recovery(None, mac).unwrap(), SyncReplicaRecoveryStep::Cancelled));
}

#[test]
#[ignore]
fn recovery_phrase_add() { delayed_recovery(false, "add"); }

#[test]
#[ignore]
fn recovery_phrase_rotate() { delayed_recovery(true, "rotate"); }

#[test]
#[ignore]
fn recovery_changed_phrase_freeze() { changed_phrase_recovery("freeze"); }

#[test]
#[ignore]
fn recovery_changed_phrase_upload() { changed_phrase_recovery("upload"); }

fn changed_phrase_recovery(case: &str) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let reopen = || open(&path, mac.clone());
    let backup = |name| dir.join(name).display().to_string();
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    let lost = if case == "freeze" {
        vec![group.device.keys.candidate().unwrap().id.to_vec()]
    } else {
        vec![]
    };
    if case == "freeze" {
        mac.lose_reply.lock().unwrap().replace("/freeze".into());
        assert!(stage_recovery(&b, &mac, &group, backup("first"), lost).is_err());
    } else {
        stage_recovery(&b, &mac, &group, backup("first"), lost).unwrap();
        assert!(matches!(stage_recovery(&b, &mac, &group, backup("same"), vec![]),
            Err(CoreError::Store { message }) if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."));
    }
    drop(b);
    advance(1_900_000);
    remove_and_switch(&a, &owner, &group, &[]);
    let SyncReplicaProgress::Rotated { credentials } =
        a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap().progress
    else { panic!() };
    let after = restore_replica_group(credentials, owner.clone()).unwrap();
    let before_count = after.replica_devices().unwrap().len();
    let deployment = || SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    };
    assert!(start_replica_recovery(group.recovery_phrase().unwrap(), deployment(), mac.clone()).is_err());
    drop(start_replica_recovery(after.recovery_phrase().unwrap(), deployment(), mac.clone()).unwrap());
    mac.stop_after_plan.store(true, SeqCst);
    assert!(stage_recovery(&reopen(), &mac, &after, backup("stop"), vec![]).is_err());
    assert!(!mac.stop_after_plan.load(SeqCst));
    assert!(matches!(reopen().cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Review));
    assert!(matches!(reopen().advance_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Review));
    stage_recovery(&reopen(), &mac, &after, backup("again"), vec![]).unwrap();
    drop(reopen());
    let mut installed = None;
    for _ in 0..30 {
        match reopen().advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let mut kb = installed.unwrap();
    let b = reopen();
    let current = restore_replica_group(kb.clone(), mac.clone()).unwrap();
    assert_eq!(current.replica_devices().unwrap().len(), before_count + 1);
    let mut ka = after.credential_bytes().unwrap();
    for _ in 0..2 {
        settle_copy(&a, &owner, &mut ka);
        settle_copy(&b, &mac, &mut kb);
    }
    assert!(tabs(&b).contains(&created));
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn recovery_changed_cancel_0() { changed_during_upload(0, true); }

#[test]
#[ignore]
fn recovery_changed_resume_0() { changed_during_upload(0, false); }

#[test]
#[ignore]
fn recovery_changed_cancel_1() { changed_during_upload(1, true); }

#[test]
#[ignore]
fn recovery_changed_resume_1() { changed_during_upload(1, false); }

#[test]
#[ignore]
fn recovery_changed_cancel_3() { changed_during_upload(3, true); }

#[test]
#[ignore]
fn recovery_changed_resume_3() { changed_during_upload(3, false); }

#[test]
#[ignore]
fn recovery_abort_retry() { cancel_recovery_case(true, "retry"); }

#[test]
#[ignore]
fn recovery_abort_expires() { cancel_recovery_case(true, "expires"); }

#[test]
#[ignore]
fn recovery_abort_late() { cancel_recovery_case(true, "late"); }

fn changed_during_upload(steps: usize, cancel: bool) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let reopen = || open(&path, mac.clone());
    let next = || reopen().advance_replica_recovery(None, mac.clone());
    let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
    stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost).unwrap();
    drop(b);
    if steps == 3 {
        mac.throttle.lock().unwrap().replace(("upload", SyncHttpResponse {
            status: 409, retry_after: None, body: encode(&array([uint(409), Value::Null])),
        }));
    }
    for _ in 0..steps {
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    assert!(!mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/switch")));
    advance(1_900_000);
    remove_and_switch(&a, &owner, &group, &[]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap().progress else { panic!() };
    let after = restore_replica_group(credentials, owner.clone()).unwrap();
    let saved = mac.recovery_read().unwrap().unwrap();
    if cancel && steps == 0 && std::env::var_os("ARARAT_SWIFT_RECOVERY").is_some() {
        let result = std::process::Command::new("swift")
            .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../macos"))
            .args(["test", "--skip-build", "--filter", "cancelRecoveryWithChangedPhrase"])
            .env("ARARAT_RECOVERY_FIXTURE", serde_json::json!({
                "path":path,"plan":saved,"phrase":after.recovery_phrase().unwrap(),
                "origin":loopback(),"now":NOW.load(SeqCst),"operator":public_key(&OPERATOR)
            }).to_string()).status().unwrap();
        assert!(result.success());
        return;
    }
    for attempt in 0..2 {
        let result = if cancel && attempt == 0 { reopen().cancel_replica_recovery(None, mac.clone()) } else { next() };
        assert!(matches!(result, Err(CoreError::Store { message }) if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."));
        assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    }
    let saved = mac.recovery_read().unwrap().unwrap();
    let deployment = || SyncDeployment { origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec() };
    assert!(start_replica_recovery(group.recovery_phrase().unwrap(), deployment(), mac.clone()).is_err());
    drop(start_replica_recovery(after.recovery_phrase().unwrap(), deployment(), mac.clone()).unwrap());
    assert!(mac.recovery_read().unwrap().as_ref() == Some(&saved));
    stage_recovery(&reopen(), &mac, &after, dir.join("again").display().to_string(), vec![]).unwrap();
    for _ in 0..20 {
        match next().unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                let bytes = mac.installed.lock().unwrap().clone().unwrap();
                assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), 2);
                return;
            }
            _ => panic!("unexpected review"),
        }
    }
    panic!("recovery stalled");
}

fn delayed_recovery(rotate: bool, when: &str) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let reopen = || open(&dir.join("recover.sqlite"), mac.clone());
    let next = || reopen().advance_replica_recovery(None, mac.clone());
    let lost = if rotate { vec![group.device.keys.candidate().unwrap().id.to_vec()] } else { vec![] };
    stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost.clone()).unwrap();
    drop(b);
    let phrase = matches!(when, "add" | "rotate");
    if !phrase { mac.held_status.store(match when { "before" => 400, "unauthorized" => 401, _ => 409 }, SeqCst); }
    mac.hold_switch.store(true, SeqCst);
    for _ in 0..20 {
        let result = next();
        if mac.held_switch.lock().unwrap().is_some() {
            if phrase { assert!(result.is_err()); }
            else if when == "after" {
                assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after: None }, .. })));
            }
            else if when == "unauthorized" { assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Pending)); }
            else { assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Review)); }
            break;
        }
        assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    let held = mac.held_switch.lock().unwrap().take().unwrap();
    let again = dir.join("again").display().to_string();
    if phrase {
        advance(1_900_000);
        remove_and_switch(&a, &owner, &group, &[]);
        let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap().progress else { panic!() };
        let after = restore_replica_group(credentials, owner.clone()).unwrap();
        let saved = mac.recovery_read().unwrap();
        assert!(next().is_err());
        let deployment = || SyncDeployment { origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec() };
        assert!(start_replica_recovery(group.recovery_phrase().unwrap(), deployment(), mac.clone()).is_err());
        drop(start_replica_recovery(after.recovery_phrase().unwrap(), deployment(), mac.clone()).unwrap());
        assert!(saved.is_some() && saved == mac.recovery_read().unwrap());
        assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        stage_recovery(&reopen(), &mac, &after, again, vec![]).unwrap();
    } else {
        let review = || stage_recovery(&reopen(), &mac, &group, again.clone(), lost.clone()).unwrap();
        if when == "after" { review(); }
        let status = mac.request(held).unwrap().status;
        if when == "unauthorized" {
            assert!(mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/devices") && r.3 == 200));
        } else {
            assert_eq!(status == 200, !rotate);
        }
        if when == "before" && rotate { review(); }
        if !rotate {
            let saved = mac.recovery_read().unwrap();
            let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
                origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
            }, mac.clone()).unwrap();
            assert!(matches!(action.preview(again, "{}".into(), vec![], mac.clone()),
                Err(CoreError::Store { message }) if message == "Finish the pending recovery first"));
            assert!(saved.is_some() && saved == mac.recovery_read().unwrap());
            if when == "after" {
                let b = reopen();
                b.create_tab("w".into(), "https://local-edit.test/".into()).unwrap();
                assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::NeedsApproval { .. }));
                assert!(!b.can_cancel_replica_recovery(mac.clone()).unwrap());
                let backup = dir.join("updated").display().to_string();
                b.initial_sync_backup(backup.clone()).unwrap();
                let plan = serde_json::from_slice::<serde_json::Value>(&saved.unwrap()).unwrap();
                let choices = plan["choices"].as_str().unwrap().to_owned();
                let updated = b.preview_recovered_merge(backup.clone(), choices.clone(), mac.clone()).unwrap().unwrap();
                let approval = SyncInitialApproval { backup, choices, approval: updated.approval, creator: false };
                assert!(matches!(b.advance_replica_recovery(Some(approval), mac.clone()).unwrap(), SyncReplicaRecoveryStep::Installed));
                let bytes = mac.installed.lock().unwrap().clone().unwrap();
                assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), 2);
                return;
            }
        }
    }
    for _ in 0..30 {
        match next().unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                let bytes = mac.installed.lock().unwrap().clone().unwrap();
                assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), if rotate && !phrase { 1 } else { 2 });
                return;
            }
            _ => panic!("unexpected review"),
        }
    }
    panic!("recovery stalled");
}

#[test]
#[ignore]
fn orphan_recovery_expired() { orphan_recovery("expired"); }

#[test]
#[ignore]
fn orphan_recovery_interrupt() { orphan_recovery("interrupt"); }

#[test]
#[ignore]
fn orphan_recovery_same() { orphan_recovery("same"); }

#[test]
#[ignore]
fn orphan_recovery_add() { orphan_recovery("add"); }

#[test]
#[ignore]
fn orphan_recovery_rotate() { orphan_recovery("rotate"); }

#[test]
#[ignore]
fn orphan_recovery_joined() { orphan_recovery("joined"); }

#[test]
#[ignore]
fn orphan_recovery_broken() { orphan_recovery("broken"); }

#[test]
#[ignore]
fn orphan_recovery_freeze() { orphan_recovery("freeze"); }

#[test]
#[ignore]
fn orphan_recovery_abort() { orphan_recovery("abort"); }

#[test]
#[ignore]
fn orphan_pair_freeze() { orphan_recovery("freeze_pair"); }

#[test]
#[ignore]
fn orphan_pair_abort() { orphan_recovery("abort_pair"); }

fn orphan_recovery(case: &str) {
    let pair = case.ends_with("_pair");
    let case = case.trim_end_matches("_pair");
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let open_b = || open(&path, mac.clone());
    let next = || open_b().advance_replica_recovery(None, mac.clone());
    let before = tabs(&b);
    b.create_tab("w".into(), "https://orphan.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    let lost = if matches!(case, "rotate" | "freeze" | "abort" | "expired") {
        vec![group.device.keys.candidate().unwrap().id.to_vec()]
    } else { vec![] };
    let unsent = matches!(case, "freeze" | "abort");
    if unsent { mac.lose_reply.lock().unwrap().replace("/freeze".into()); }
    let staged = stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), lost);
    assert_eq!(staged.is_err(), unsent);
    drop(b);
    if case == "abort" {
        mac.lose_reply.lock().unwrap().replace("/abort".into());
        assert!(next().is_err() && mac.lose_reply.lock().unwrap().is_none());
    }
    if case == "joined" { assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending)); }
    advance(1_900_000);
    let plan = mac.recovery_read().unwrap().unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    let record = || db.query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    if case == "broken" {
        let mut bytes = record();
        bytes[0] ^= 1;
        db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [bytes]).unwrap();
    }
    let saved = record();
    mac.recovery_clear(plan).unwrap();
    if unsent {
        assert!(matches!(stage_recovery(&open_b(), &mac, &group, dir.join("early").display().to_string(), vec![]),
            Err(CoreError::Store { message }) if message == "Finish the pending recovery first"));
        assert!(mac.recovery_read().unwrap().is_none() && saved == record());
    }
    let mut ka = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut ka);
    let mut current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    if case == "joined" {
        assert!(stage_recovery(&open_b(), &mac, &current, dir.join("denied").display().to_string(), vec![]).is_err());
        assert!(mac.recovery_read().unwrap().is_none());
        assert!(saved == record());
        assert!(tabs(&open_b()).contains(&created));
        let removed = current.replica_devices().unwrap().into_iter().find(|d| !d.own).unwrap().id;
        remove_and_switch(&a, &owner, &current, &[sync_fixed(removed).unwrap()]);
    } else if case == "broken" {
        stage_recovery(&open_b(), &mac, &current, dir.join("denied").display().to_string(), vec![]).unwrap();
        assert!(mac.recovery_read().unwrap().is_some());
        assert!(record() != saved);
        assert!(tabs(&open_b()).contains(&created));
    } else if !matches!(case, "same" | "expired" | "freeze" | "abort") {
        switch_epoch(&a, &owner, &current);
    }
    settle_copy(&a, &owner, &mut ka);
    current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    if case == "broken" {
        assert!(record() != saved);
    } else {
        assert!(record() == saved);
    }
    if case == "interrupt" {
        db.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON sync_rotation BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        assert!(stage_recovery(&open_b(), &mac, &current, dir.join("interrupted").display().to_string(), vec![]).is_err());
        assert!(mac.recovery_read().unwrap().is_some());
        db.execute_batch("DROP TRIGGER stop").unwrap();
        assert!(matches!(open_b().cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
    }
    let again = dir.join("again").display().to_string();
    let mut kb = if pair {
        let peer = admit(&a, &owner, &current, &open_b(), &mac, again);
        install(&peer, &mac).unwrap();
        peer.1.credential_bytes().unwrap()
    } else {
        if case != "broken" {
            stage_recovery(&open_b(), &mac, &current, again, vec![]).unwrap();
        }
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Installed));
        mac.installed.lock().unwrap().clone().unwrap()
    };
    let b = open_b();
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert!(tabs(&a).contains(&created));
    split_test::same_contents(&a, &b);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn orphan_pair_new() { orphan_route("new", true); }

#[test]
#[ignore]
fn orphan_phrase_new() { orphan_route("new", false); }

#[test]
#[ignore]
fn orphan_pair_early() { orphan_route("early", true); }

#[test]
#[ignore]
fn orphan_phrase_early() { orphan_route("early", false); }

#[test]
#[ignore]
fn orphan_pair_new_rotated() { orphan_route("new_rotated", true); }

#[test]
#[ignore]
fn orphan_phrase_new_rotated() { orphan_route("new_rotated", false); }

#[test]
#[ignore]
fn orphan_pair_joined() { orphan_route("joined", true); }

#[test]
#[ignore]
fn orphan_phrase_joined() { orphan_route("joined", false); }

#[test]
#[ignore]
fn orphan_pair_joined_rotated() { orphan_route("joined_rotated", true); }

#[test]
#[ignore]
fn orphan_phrase_joined_rotated() { orphan_route("joined_rotated", false); }

#[test]
#[ignore]
fn orphan_pair_removed() { orphan_route("removed", true); }

#[test]
#[ignore]
fn orphan_phrase_removed() { orphan_route("removed", false); }

#[test]
#[ignore]
fn orphan_pair_removed_rotated() { orphan_route("removed_rotated", true); }

#[test]
#[ignore]
fn orphan_phrase_removed_rotated() { orphan_route("removed_rotated", false); }

#[test]
#[ignore]
fn orphan_phrase_lost() { orphan_route("lost", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_plan() { orphan_route("lost_plan", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_insert() { orphan_route("lost_insert", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_freeze() { orphan_route("lost_freeze", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_cancel() { orphan_route("lost_cancel", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_expired() { orphan_route("lost_expired", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_save() { orphan_route("lost_save", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_rotated() { orphan_route("lost_rotated", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_switch() { orphan_route("lost_switch", false); }

#[test]
#[ignore]
fn orphan_phrase_wrong() { orphan_route("wrong", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_freeze_keep() { orphan_route("lost_freeze_keep", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_cancel_remove() { orphan_route("lost_cancel_remove", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_expired_remove() { orphan_route("lost_expired_remove", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_alone() { orphan_route("lost_alone", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_alone_rotated() { orphan_route("lost_alone_rotated", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_plan_remove() { orphan_route("lost_plan_remove", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_insert_remove() { orphan_route("lost_insert_remove", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_plan_change() { orphan_route("lost_plan_change", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_insert_change() { orphan_route("lost_insert_change", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_plan_before_remove() { orphan_route("lost_plan_before_remove", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_insert_before_change() { orphan_route("lost_insert_before_change", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_plan_conflict() { orphan_route("lost_plan_conflict", false); }

#[test]
#[ignore]
fn orphan_phrase_lost_insert_corrupt() { orphan_route("lost_insert_corrupt", false); }

fn orphan_route(state: &str, pair: bool) {
    let (state, interruption) = if let Some(suffix) = state.strip_prefix("lost_plan_") {
        ("lost_plan", suffix)
    } else if let Some(suffix) = state.strip_prefix("lost_insert_") {
        ("lost_insert", suffix)
    } else { (state, "") };
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    let read_record = || rusqlite::Connection::open(&path).unwrap()
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    let before_send = interruption.starts_with("before").then(read_record);
    if state != "early" {
        mac.hold_switch.store(true, SeqCst);
        assert!(b.advance_replica_recovery(None, mac.clone()).is_err());
        let held = mac.held_switch.lock().unwrap().take().unwrap();
        if !state.starts_with("new") { assert_eq!(mac.request(held).unwrap().status, 200); }
    }
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    drop(b);
    advance(1_900_000);
    settle_copy(&a, &owner, &mut ka);
    let current = |keys: &Vec<u8>| restore_replica_group(keys.clone(), owner.clone()).unwrap();
    if state.starts_with("removed") {
        let prior = current(&ka);
        let lost = prior.replica_devices().unwrap().into_iter().find(|d| !d.own).unwrap().id;
        remove_and_switch(&a, &owner, &prior, &[sync_fixed(lost).unwrap()]);
        settle_copy(&a, &owner, &mut ka);
    }
    if state.ends_with("rotated") {
        switch_epoch(&a, &owner, &current(&ka));
        settle_copy(&a, &owner, &mut ka);
    }
    let copy = Arc::new(Mac::default());
    let mut b = open(&path, copy.clone());
    let db = rusqlite::Connection::open(&path).unwrap();
    let record = || db.query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    if let Some(data) = before_send {
        assert_ne!(data, record());
        db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [data]).unwrap();
    }
    let saved = record();
    let backup = dir.join("again").display().to_string();
    let mut kb = vec![];
    if state.starts_with("removed") {
        assert!(start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
        }, copy.clone()).is_err());
        assert!(saved == record());
    }
    let previous = current(&ka).replica_devices().unwrap().into_iter().find(|d| !d.own).map(|d| d.id);
    let result = if pair {
        let peer = admit(&a, &owner, &current(&ka), &b, &copy, backup);
        kb = peer.1.credential_bytes().unwrap();
        if state == "early" {
            let plan = mac.recovery_read().unwrap().unwrap();
            copy.recovery_save(None, plan.clone()).unwrap();
            assert!(install(&peer, &copy).is_err());
            assert!(record() == saved);
            copy.recovery_clear(plan).unwrap();
            db.execute_batch("CREATE TRIGGER interrupted BEFORE DELETE ON sync_rotation BEGIN SELECT RAISE(ABORT,'stop'); END;").unwrap();
            assert!(install(&peer, &copy).is_err());
            assert!(record() == saved);
            db.execute_batch("DROP TRIGGER interrupted").unwrap();
        }
        install(&peer, &copy)
    } else {
        let lost = if state.starts_with("lost_alone") {
            current(&ka).replica_devices().unwrap().into_iter().map(|d| d.id).collect()
        } else if state.starts_with("lost") {
            vec![previous.clone().unwrap()]
        } else if state == "wrong" {
            vec![group.device.keys.candidate().unwrap().id.to_vec()]
        } else { vec![] };
        let freeze = state.starts_with("lost_freeze") || state.starts_with("lost_expired");
        if state == "lost_save" { copy.refuse_credentials.store(true, SeqCst); }
        if state == "lost_plan" { copy.stop_after_plan.store(true, SeqCst); }
        if freeze { copy.lose_reply.lock().unwrap().replace("/freeze".into()); }
        if state == "lost_insert" {
            db.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON sync_rotation BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        }
        let attempt = stage_recovery(&b, &copy, &current(&ka), backup, lost.clone());
        if matches!(state, "lost_save" | "lost_plan" | "lost_insert") {
            assert!(attempt.is_err() && saved == record());
            assert_eq!(copy.recovery_read().unwrap().is_none(), state == "lost_save");
            assert!(!copy.log.lock().unwrap().iter().any(|r| r.2.ends_with("/freeze")));
            if state == "lost_insert" { db.execute_batch("DROP TRIGGER stop").unwrap(); }
            drop(b);
            b = open(&path, copy.clone());
            let mut lost = lost;
            if interruption == "conflict" {
                for delay in [Some(123), None] {
                    copy.throttle.lock().unwrap().replace(("prepare", SyncHttpResponse {
                        status: 409, retry_after: None, body: encode(&array([uint(409), delay.map(uint).unwrap_or(Value::Null)])),
                    }));
                    assert!(matches!(b.advance_replica_recovery(None, copy.clone()),
                        Err(CoreError::Sync { kind: crate::SyncFailureKind::GroupBusy { retry_after }, .. }) if retry_after == delay));
                    assert!(saved == record() && copy.recovery_read().unwrap().is_some());
                }
                for code in [401, 403, 404] {
                    copy.deny_bootstrap.store(code, SeqCst);
                    let result = b.advance_replica_recovery(None, copy.clone());
                    copy.deny_bootstrap.store(0, SeqCst);
                    let expected = if code == 403 {
                        "Ararat can’t verify the old sync group. Your edits stay on this Mac. Resume recovery to check again. If this continues, ask your sync server operator whether the group was retired. For the Ararat sync server, open an issue at github.com/YosukeIida/ararat/issues."
                    } else {
                        "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."
                    };
                    assert!(matches!(&result, Err(CoreError::Store { message }) if message == expected), "{code}: {:?}", result.err());
                }
            }
            if interruption.ends_with("remove") || interruption == "corrupt" {
                remove_and_switch(&a, &owner, &current(&ka), &[sync_fixed(previous.clone().unwrap()).unwrap()]);
                lost.clear();
            } else if interruption.ends_with("change") {
                switch_epoch(&a, &owner, &current(&ka));
            }
            if !interruption.is_empty() && interruption != "conflict" {
                settle_copy(&a, &owner, &mut ka);
                let plan = copy.recovery_read().unwrap().unwrap();
                if interruption == "corrupt" {
                    let mut broken = saved.clone();
                    broken[0] ^= 1;
                    db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [&broken]).unwrap();
                    stage_recovery(&b, &copy, &current(&ka), dir.join("broken").display().to_string(), lost).unwrap();
                    assert!(broken != record() && tabs(&b).contains(&created));
                    let mut installed = None;
                    for _ in 0..20 {
                        match b.advance_replica_recovery(None, copy.clone()).unwrap() {
                            SyncReplicaRecoveryStep::Pending => (),
                            SyncReplicaRecoveryStep::Installed => {
                                installed = copy.installed.lock().unwrap().clone();
                                break;
                            }
                            _ => panic!("unexpected recovery step"),
                        }
                    }
                    let mut kb = installed.unwrap();
                    drop(b);
                    let b = open(&path, copy.clone());
                    for _ in 0..2 {
                        settle_copy(&b, &copy, &mut kb);
                        settle_copy(&a, &owner, &mut ka);
                    }
                    assert!(tabs(&b).contains(&created));
                    assert!(tabs(&a).contains(&created));
                    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
                    split_test::same_contents(&a, &b);
                    assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
                    return;
                }
                let resumed = b.advance_replica_recovery(None, copy.clone());
                assert!(matches!(&resumed, Err(CoreError::Store { message })
                    if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."), "{:?}", resumed.err());
                assert_eq!(copy.recovery_read().unwrap(), Some(plan));
            } else if state != "lost_save" {
                assert!(matches!(b.advance_replica_recovery(None, copy.clone()).unwrap(), SyncReplicaRecoveryStep::Review));
            }
            assert!(saved == record() && tabs(&b).contains(&created));
            stage_recovery(&b, &copy, &current(&ka), dir.join("retry").display().to_string(), lost)
        } else if freeze || state.starts_with("lost_cancel") {
            assert_eq!(attempt.is_ok(), !freeze);
            assert!(copy.lose_reply.lock().unwrap().is_none());
            assert!(saved != record() && copy.recovery_read().unwrap().is_some());
            assert!(copy.log.lock().unwrap().iter().any(|r| r.2.ends_with("/freeze") && r.3 == 200));
            drop(b);
            if state.starts_with("lost_expired") { advance(1_900_000); }
            b = open(&path, copy.clone());
            assert!(matches!(b.cancel_replica_recovery(None, copy.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
            assert!(copy.recovery_read().unwrap().is_none() && tabs(&b).contains(&created));
            let selection = if state == "lost_freeze" || state.ends_with("_remove") { lost } else { vec![] };
            stage_recovery(&b, &copy, &current(&ka), dir.join("retry").display().to_string(), selection)
        } else { attempt }
    };
    assert!(tabs(&b).contains(&created));
    if state.starts_with("joined") || state == "wrong" {
        let id = previous.unwrap();
        let Err(CoreError::Store { message }) = result else { panic!() };
        assert_eq!(message, format!("Earlier recovery joined {}", ararat_core::sync::transport::base64url(&id)));
        assert!(record() == saved && copy.recovery_read().unwrap().is_none());
        return;
    }
    result.unwrap();
    drop(b);
    if !pair && !state.starts_with("lost") {
        let next = || open(&path, copy.clone()).advance_replica_recovery(None, copy.clone()).unwrap();
        assert!(matches!(next(), SyncReplicaRecoveryStep::Pending));
        assert!(matches!(next(), SyncReplicaRecoveryStep::Installed));
        kb = copy.installed.lock().unwrap().clone().unwrap();
    } else if !pair {
        if state == "lost_switch" { copy.lose_reply.lock().unwrap().replace("/switch".into()); }
        let mut lost_reply = false;
        for _ in 0..20 {
            let next = open(&path, copy.clone()).advance_replica_recovery(None, copy.clone());
            if state == "lost_switch" && next.is_err() && !lost_reply && copy.lose_reply.lock().unwrap().is_none() {
                lost_reply = true;
                continue;
            }
            match next.unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => break,
                _ => panic!("unexpected recovery step"),
            }
        }
        assert_eq!(lost_reply, state == "lost_switch");
        kb = copy.installed.lock().unwrap().clone().unwrap();
    }
    let b = open(&path, copy.clone());
    if state.starts_with("lost_alone") {
        settle_copy(&b, &copy, &mut kb);
        let devices = restore_replica_group(kb, copy.clone()).unwrap().replica_devices().unwrap();
        assert!(devices.len() == 1 && devices[0].own && tabs(&b).contains(&created));
        assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
        return;
    }
    for _ in 0..2 {
        settle_copy(&b, &copy, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    if state.starts_with("lost") {
        let id = previous.unwrap();
        let devices = current(&ka).replica_devices().unwrap();
        assert_eq!(devices.iter().any(|d| d.id == id), matches!(state, "lost_cancel" | "lost_expired" | "lost_freeze_keep"));
    }
    assert!(tabs(&a).contains(&created));
    split_test::same_contents(&a, &b);
    assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn orphan_phrase_other_group_hash() { orphan_joins_other_group(false, true); }

#[test]
#[ignore]
fn orphan_pair_other_group_hash() { orphan_joins_other_group(false, false); }

#[test]
#[ignore]
fn orphan_phrase_other_group_revision() { orphan_joins_other_group(true, true); }

#[test]
#[ignore]
fn orphan_pair_other_group_revision() { orphan_joins_other_group(true, false); }

fn orphan_joins_other_group(higher: bool, phrase: bool) {
    let (source_store, source_mac, dir, source_group) = creator();
    let mut source_keys = source_group.credential_bytes().unwrap();
    if higher {
        settle_copy(&source_store, &source_mac, &mut source_keys);
        for _ in 0..2 {
            let current = restore_replica_group(source_keys.clone(), source_mac.clone()).unwrap();
            switch_epoch(&source_store, &source_mac, &current);
            settle_copy(&source_store, &source_mac, &mut source_keys);
        }
    }
    let source = restore_replica_group(source_keys, source_mac.clone()).unwrap();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    stage_recovery(&b, &mac, &source, dir.join("first").display().to_string(), vec![]).unwrap();
    let plan = mac.recovery_read().unwrap().unwrap();
    mac.recovery_clear(plan).unwrap();
    let db = rusqlite::Connection::open(&path).unwrap();
    let pending = || db.query_row("SELECT EXISTS(SELECT 1 FROM sync_rotation)", [], |r| r.get::<_, bool>(0)).unwrap();
    assert!(pending());
    let local = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !local.contains(id)).unwrap();
    b.store.flush().unwrap();
    let backup = dir.join("join").display().to_string();
    SECOND_GROUP.store(true, SeqCst);
    let (target, target_mac, _target_dir, target_group) = creator();
    let mut kb = if phrase {
        stage_recovery(&b, &mac, &target_group, backup, vec![]).unwrap();
        drop(b);
        let mut installed = None;
        for _ in 0..20 {
            match open(&path, mac.clone()).advance_replica_recovery(None, mac.clone()).unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => {
                    installed = mac.installed.lock().unwrap().clone();
                    break;
                }
                _ => panic!("unexpected recovery step"),
            }
        }
        installed.unwrap()
    } else {
        let joined = admit(&target, &target_mac, &target_group, &b, &mac, backup);
        let keys = joined.1.credential_bytes().unwrap();
        install(&joined, &mac).unwrap();
        assert!(!pending());
        drop(joined);
        drop(b);
        keys
    };
    let b = open(&path, mac.clone());
    assert!(!pending());
    assert!(local.iter().all(|id| tabs(&b).contains(id)));
    assert!(tabs(&b).contains(&created));
    let mut kt = target_group.credential_bytes().unwrap();
    for _ in 0..2 {
        settle_copy(&target, &target_mac, &mut kt);
        settle_copy(&b, &mac, &mut kb);
    }
    SECOND_GROUP.store(false, SeqCst);
    assert!(local.iter().all(|id| tabs(&target).contains(id)));
    assert!(tabs(&target).contains(&created));
    assert!(tabs(&b).contains(&created));
    assert_eq!(tabs(&target).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn recovery_old_record_new_phrase() {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    drop(b);
    let old_path = dir.join("old.sqlite");
    rusqlite::Connection::open(&path).unwrap()
        .execute("VACUUM INTO ?1", [old_path.to_str().unwrap()]).unwrap();
    let old = rusqlite::Connection::open(&old_path).unwrap()
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    let saved = mac.recovery_read().unwrap().unwrap();
    mac.recovery_clear(saved).unwrap();
    let b = open(&path, mac.clone());
    stage_recovery(&b, &mac, &group, dir.join("second").display().to_string(), vec![]).unwrap();
    let newer = rusqlite::Connection::open(&path).unwrap()
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get::<_, Vec<u8>>(0)).unwrap();
    assert_ne!(old, newer);
    drop(b);
    rusqlite::Connection::open(&path).unwrap()
        .execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [&old]).unwrap();
    let b = open(&path, mac.clone());
    let resumed = b.advance_replica_recovery(None, mac.clone());
    assert!(matches!(&resumed, Ok(SyncReplicaRecoveryStep::Review)), "{:?}", resumed.err());
    drop(b);
    let b = open(&path, mac.clone());
    stage_recovery(&b, &mac, &group, dir.join("again").display().to_string(), vec![]).unwrap();
    drop(b);
    let mut installed = None;
    for _ in 0..20 {
        match open(&path, mac.clone()).advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let mut kb = installed.unwrap();
    let b = open(&path, mac.clone());
    let mut ka = group.credential_bytes().unwrap();
    for _ in 0..2 {
        settle_copy(&a, &owner, &mut ka);
        settle_copy(&b, &mac, &mut kb);
    }
    assert!(tabs(&b).contains(&created));
    assert!(tabs(&a).contains(&created));
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

fn cancel_recovery_case(rotate: bool, fault: &str) {
    let (_a, _owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let reopen = || open(&path, mac.clone());
    let next = || reopen().advance_replica_recovery(None, mac.clone());
    let cancel = || reopen().cancel_replica_recovery(None, mac.clone());
    let lost = if rotate { vec![group.device.keys.candidate().unwrap().id.to_vec()] } else { vec![] };
    if fault == "freeze" { mac.lose_reply.lock().unwrap().replace("/freeze".into()); }
    let staged = stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost.clone());
    if fault == "freeze" { assert!(staged.is_err()); } else { staged.unwrap(); }
    drop(b);
    let refuse = |route, status| {
        mac.throttle.lock().unwrap().replace((route, SyncHttpResponse {
            status, retry_after: None, body: encode(&array([uint(status as u64), Value::Null])),
        }));
    };
    let pending = || rusqlite::Connection::open(&path).unwrap()
        .query_row("SELECT EXISTS(SELECT 1 FROM sync_rotation)", [], |r| r.get::<_, bool>(0)).unwrap();
    assert!(pending());
    match fault {
        "delayed" | "won" | "retry" | "expires" | "late" => {
            mac.hold_switch.store(true, SeqCst);
            for _ in 0..20 {
                let result = next();
                if mac.held_switch.lock().unwrap().is_some() {
                    assert!(result.is_err());
                    break;
                }
                assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Pending));
            }
            let held = mac.held_switch.lock().unwrap().take().unwrap();
            assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
            assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
            assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
            if matches!(fault, "retry" | "expires" | "late") {
                mac.deny_abort.store(true, SeqCst);
                assert!(cancel().is_err());
                assert!(pending() && reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
                assert!(mac.recovery_read().unwrap().is_some());
                if fault == "retry" { mac.deny_abort.store(false, SeqCst); }
                if fault == "expires" { advance(1_900_000); }
            }
            if matches!(fault, "won" | "late") {
                assert_eq!(mac.request(held).unwrap().status, 200);
                assert!(matches!(cancel().unwrap(), SyncReplicaRecoveryStep::Pending));
                assert!(pending() && mac.recovery_read().unwrap().is_some());
                assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Installed));
                let bytes = mac.installed.lock().unwrap().clone().unwrap();
                assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().epoch_number(), 2);
                return;
            }
            cancel().unwrap();
            assert_ne!(mac.request(held).unwrap().status, 200);
        }
        "review" => {
            refuse(if rotate { "switch" } else { "devices" }, 400);
            for _ in 0..20 {
                if matches!(next().unwrap(), SyncReplicaRecoveryStep::Review) { break; }
            }
            assert_eq!(pending(), !rotate);
            assert!(mac.recovery_read().unwrap().is_some());
            cancel().unwrap();
        }
        "offline" if rotate => {
            refuse("abort", 503);
            assert!(cancel().is_err());
            assert!(pending() && mac.recovery_read().unwrap().is_some());
            assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Cancelled));
        }
        "lost" => {
            mac.lose_reply.lock().unwrap().replace("/abort".into());
            assert!(cancel().is_err());
            assert!(pending() && mac.recovery_read().unwrap().is_some());
            mac.deny_bootstrap.store(503, SeqCst);
            assert!(next().is_err());
            assert!(pending() && mac.recovery_read().unwrap().is_some());
            mac.deny_bootstrap.store(0, SeqCst);
            assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Cancelled));
        }
        _ => {
            mac.refuse_clear.store(true, SeqCst);
            assert!(cancel().is_err());
            assert!(!pending() && mac.recovery_read().unwrap().is_some());
            assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Cancelled));
        }
    }
    assert!(!pending() && mac.recovery_read().unwrap().is_none());
    assert_eq!(mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/abort") && r.3 == 200), rotate && fault != "expires");
    mac.deny_abort.store(false, SeqCst);
    stage_recovery(&reopen(), &mac, &group, dir.join("again").display().to_string(), lost).unwrap();
    cancel().unwrap();
    assert!(!pending() && mac.recovery_read().unwrap().is_none());
}

#[test]
#[ignore]
fn recovery_add_limit_after_commit() { recovery_limit_case(false, 429, false); }

#[test]
#[ignore]
fn recovery_switch_limit_after_commit() { recovery_limit_case(true, 507, false); }

#[test]
#[ignore]
fn recovery_add_limit_unknown() { recovery_limit_case(false, 507, true); }

#[test]
#[ignore]
fn recovery_switch_limit_unknown() { recovery_limit_case(true, 429, true); }

fn recovery_limit_case(rotate: bool, status: usize, unknown: bool) {
    let (_a, _owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let lost = if rotate { vec![group.device.keys.candidate().unwrap().id.to_vec()] } else { vec![] };
    stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost).unwrap();
    drop(b);
    let reopen = || open(&dir.join("recover.sqlite"), mac.clone());
    let next = || reopen().advance_replica_recovery(None, mac.clone());
    mac.limit_receipt.store(status, SeqCst);
    if unknown { mac.deny_bootstrap.store(503, SeqCst); }
    for _ in 0..20 {
        let result = next();
        if mac.limit_receipt.load(SeqCst) == 0 {
            if status == 429 {
                assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(300) }, .. })));
            } else {
                assert_eq!(result.is_err(), unknown);
            }
            break;
        }
        assert!(matches!(result.unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    assert_eq!(mac.limit_receipt.load(SeqCst), 0);
    assert!(mac.recovery_read().unwrap().is_some());
    assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    assert!(reopen().cancel_replica_recovery(None, mac.clone()).is_err());
    if status == 429 {
        advance(301_000);
        if unknown {
            assert!(next().is_err());
            assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        }
    }
    mac.deny_bootstrap.store(0, SeqCst);
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Installed));
    let bytes = mac.installed.lock().unwrap().clone().unwrap();
    assert_eq!(restore_replica_group(bytes, mac.clone()).unwrap().replica_devices().unwrap().len(), if rotate { 1 } else { 2 });
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with(if rotate { "/switch" } else { "/devices" }) && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn whole_backup_before_ack() { whole_backup("before_ack"); }
#[test]
#[ignore]
fn whole_backup_after_ack() { whole_backup("after_ack"); }
#[test]
#[ignore]
fn whole_backup_before_commit() { whole_backup("before_commit"); }
#[test]
#[ignore]
fn whole_backup_after_commit() { whole_backup("after_commit"); }
#[test]
#[ignore]
fn whole_backup_before_rotation() { whole_backup("before_rotation"); }
#[test]
#[ignore]
fn whole_backup_after_rotation() { whole_backup("after_rotation"); }
#[test]
#[ignore]
fn whole_backup_collected() { whole_backup("collected"); }

#[test]
#[ignore]
fn whole_backup_pending_ack_then_edit() { whole_backup("early_pre"); }
#[test]
#[ignore]
fn whole_backup_received_then_edit() { whole_backup("rx_pre"); }
#[test]
#[ignore]
fn whole_backup_pending_commit_then_edit() { whole_backup("commit_pre"); }
#[test]
#[ignore]
fn whole_backup_pending_ack_then_rotation() { whole_backup("early_rotation"); }

fn whole_backup(cut: &str) {
    fn sync(w: &WorkspaceStore, mac: &Arc<Mac>, keys: &mut Vec<u8>) {
        for _ in 0..16 {
            advance(61_000);
            let result = w.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap();
            match result.progress {
                SyncReplicaProgress::Rotated { credentials } => *keys = credentials,
                SyncReplicaProgress::Current if result.pending == 0 => return,
                _ => (),
            }
        }
        panic!("sync did not settle");
    }
    fn add(w: &WorkspaceStore, url: &str) -> String {
        let before = tabs(w);
        w.create_tab("w".into(), url.into()).unwrap();
        tabs(w).into_iter().find(|id| !before.contains(id)).unwrap()
    }
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let gone = add(&a, "https://gone.test");
    sync(&a, &owner, &mut ka);
    let (b, mac) = second(&dir, "b");
    let peer = admit(&a, &owner, &group, &b, &mac, dir.join("before-b").display().to_string());
    install(&peer, &mac).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    for _ in 0..2 { sync(&b, &mac, &mut kb); sync(&a, &owner, &mut ka); }
    let third = (cut != "collected").then(|| {
        let (c, other) = second(&dir, "c");
        let joined = admit(&a, &owner, &group, &c, &other, dir.join("before-c").display().to_string());
        install(&joined, &other).unwrap();
        sync(&a, &owner, &mut ka);
        sync(&b, &mac, &mut kb);
        (c, other, joined.1.credential_bytes().unwrap())
    });
    if cut == "after_rotation" {
        switch_epoch(&a, &owner, &restore_replica_group(ka.clone(), owner.clone()).unwrap());
        sync(&a, &owner, &mut ka);
        sync(&b, &mac, &mut kb);
    }
    if cut == "after_commit" {
        add(&b, "https://sent.test");
        sync(&b, &mac, &mut kb);
    }
    if matches!(cut, "before_ack" | "after_ack") {
        add(&a, "https://before-ack.test");
        sync(&a, &owner, &mut ka);
        advance(61_000);
        b.run_replica_sync(kb.clone(), mac.clone(), cut == "after_ack", true).unwrap();
    }
    let path = dir.join("restored.sqlite");
    let copy = Arc::new(Mac::default());
    let credentials = kb.clone();
    let mut before = None;
    let source = dir.join("b.sqlite");
    let target = path.clone();
    let backup = copy.clone();
    let save = move |m: &Mac| {
        rusqlite::Connection::open(&source).unwrap()
            .execute("VACUUM INTO ?1", [target.to_str().unwrap()]).unwrap();
        *backup.pins.lock().unwrap() = m.pins.lock().unwrap().clone();
    };
    if matches!(cut, "early_pre" | "rx_pre" | "commit_pre" | "early_rotation") {
        if cut == "rx_pre" {
            add(&a, "https://received.test");
            sync(&a, &owner, &mut ka);
        } else {
            before = Some(add(&b, "https://before.test"));
        }
        let route = if cut == "commit_pre" { "/commit" } else { "/ack" };
        let mut shot = Some(save);
        *mac.backup_before_write.lock().unwrap() = Some(Box::new(move |m, url| {
            if url.ends_with(route) && let Some(save) = shot.take() { save(m); }
        }));
        sync(&b, &mac, &mut kb);
        mac.backup_before_write.lock().unwrap().take();
        assert!(path.exists());
    } else {
        save(&mac);
    }
    if cut == "early_rotation" {
        sync(&a, &owner, &mut ka);
        switch_epoch(&a, &owner, &restore_replica_group(ka.clone(), owner.clone()).unwrap());
        sync(&a, &owner, &mut ka);
        sync(&b, &mac, &mut kb);
    } else if cut == "collected" {
        a.archive_item("w".into(), gone.clone()).unwrap();
        a.delete_archive_item("w".into(), gone.clone()).unwrap();
        collect_through_head(&owner, &group, || {
            sync(&a, &owner, &mut ka);
            sync(&b, &mac, &mut kb);
        });
    } else if matches!(cut, "before_ack" | "after_ack") {
        add(&a, "https://incoming.test");
        sync(&a, &owner, &mut ka);
        sync(&b, &mac, &mut kb);
    } else {
        add(&b, "https://moved.test");
        sync(&b, &mac, &mut kb);
        sync(&a, &owner, &mut ka);
        if cut != "before_commit" { sync(&b, &mac, &mut kb); }
    }
    if cut == "before_rotation" {
        switch_epoch(&a, &owner, &restore_replica_group(ka.clone(), owner.clone()).unwrap());
        sync(&a, &owner, &mut ka);
    }
    let mut restored = open(&path, copy.clone());
    let unsent = add(&restored, "https://unsent.test");
    for restart in 0..2 {
        advance(61_000);
        let result = restored.run_replica_sync(credentials.clone(), copy.clone(), true, true);
        assert!(matches!(&result, Err(CoreError::Store { message } | CoreError::Sync { message, .. }) if message == "Restored sync writer"),
            "cut {cut} retry {restart}, {:?}", result.err());
        assert!(!restored.replica_writer_identity(credentials.clone()).unwrap().pins_survived);
        drop(restored);
        restored = open(&path, copy.clone());
    }
    assert_eq!(copy.ack_posts.load(SeqCst), 0);
    let retries = copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit")).count();
    assert!(retries == 0 || cut == "commit_pre" && retries == 1);
    if cut == "after_ack" {
        let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
        db.execute("ATTACH DATABASE ?1 AS backup", [path.to_str().unwrap()]).unwrap();
        assert_eq!(db.execute("INSERT INTO sync_restored_copy SELECT * FROM backup.sync_restored_copy", []).unwrap(), 1);
        drop(db);
        let current = open(&dir.join("b.sqlite"), mac.clone());
        let resumed = add(&current, "https://resumed.test");
        sync(&current, &mac, &mut kb);
        let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
        assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_restored_copy", [], |r| r.get::<_,i64>(0)).unwrap(), 0);
        sync(&a, &owner, &mut ka);
        assert!(tabs(&a).contains(&resumed));
    }
    let another = add(&restored, "https://while-stopped.test");
    let review = restored.review_replica_replacement(credentials.clone(), copy.clone()).unwrap();
    assert_eq!(review.reset.is_some(), cut == "collected");
    if let Some(reset) = &review.reset {
        assert!(!reset.pin_present && reset.edits > 0);
        assert!(tabs(&restored).contains(&unsent));
    }
    let mut updated = restored.replace_replica_writer(credentials, review, copy.clone()).unwrap();
    for _ in 0..2 { sync(&restored, &copy, &mut updated); sync(&a, &owner, &mut ka); }
    if let Some((c, other, mut kc)) = third {
        sync(&c, &other, &mut kc);
        sync(&a, &owner, &mut ka);
        sync(&restored, &copy, &mut updated);
        sync(&c, &other, &mut kc);
        let sorted = |w: &WorkspaceStore| { let mut ids = tabs(w); ids.sort(); ids };
        assert_eq!(sorted(&c), sorted(&a));
        assert_eq!(sorted(&restored), sorted(&a));
    }
    for id in [unsent, another].into_iter().chain(before) {
        for w in [&restored, &a] {
            assert_eq!(tabs(w).iter().filter(|v| **v == id).count(), usize::from(cut != "collected"));
        }
    }
    assert!(restored.replica_writer_identity(updated).unwrap().pins_survived);
    let db = rusqlite::Connection::open(&path).unwrap();
    assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_restored_copy", [], |r| r.get::<_,i64>(0)).unwrap(), 0);
}

#[test]
#[ignore]
fn whole_backup_random() {
    let (mut w, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let count = std::env::var("ARARAT_COPY_COUNT").map(|n| n.parse::<u64>().unwrap()).unwrap_or(3);
    let mut seed = 239u64;
    for i in 0..count {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        advance(61_000 + seed % 180_000);
        if seed & 1 != 0 { w = open(&dir.join("a.sqlite"), mac.clone()); }
        if seed & 2 != 0 { w.create_tab("w".into(), format!("https://restore.test/{i}")).unwrap(); }
        mac.lag.store((seed >> 3) % 30_000, SeqCst);
        mac.ahead.store((seed >> 16) % 30_000, SeqCst);
        mac.lose_ack.store(seed & 4 != 0, SeqCst);
        w.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap();
        drop(w);
        w = open(&dir.join("a.sqlite"), mac.clone());
        advance(61_000);
        mac.lose_ack.store(false, SeqCst);
        w.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap();
        assert!(w.replica_writer_identity(keys.clone()).unwrap().pins_survived, "case {i}");
    }
    eprintln!("normal recovery cases {count}");
}

#[test]
#[ignore]
fn moved_pair() { moved_workspace("pair"); }

#[test]
#[ignore]
fn moved_phrase() { moved_workspace("phrase"); }

#[test]
#[ignore]
fn moved_newer_pin_phrase() { moved_workspace("newer_pin_phrase"); }

#[test]
#[ignore]
fn moved_newer_pin_interrupted_cancel() { moved_workspace("interrupted_pin_phrase"); }

#[test]
#[ignore]
fn moved_resume_phrase() { moved_workspace("resume_phrase"); }

#[test]
#[ignore]
fn moved_cancel_phrase() { moved_workspace("cancel_phrase"); }

#[test]
#[ignore]
fn moved_cancel_changed_phrase() { moved_workspace("changed_phrase"); }

#[test]
#[ignore]
fn moved_cancel_retired_phrase() { moved_workspace("retired_phrase"); }

#[test]
#[ignore]
fn moved_resume_retired_phrase() { moved_workspace("resume_retired_phrase"); }

#[test]
#[ignore]
fn moved_cancel() { moved_workspace("cancel"); }

#[test]
#[ignore]
fn moved_other_pair() { moved_workspace("other_pair"); }

#[test]
#[ignore]
fn moved_other_phrase() { moved_workspace("other_phrase"); }

#[test]
#[ignore]
fn moved_other_pin_returns() { moved_workspace("other_pin_returns"); }

#[test]
#[ignore]
fn moved_pin_returns() { moved_workspace("pin_returns"); }

#[test]
#[ignore]
fn moved_full() { moved_workspace("full"); }

#[test]
#[ignore]
fn moved_removed() { moved_workspace("removed"); }

fn moved_workspace(case: &str) {
    use rusqlite::OptionalExtension;
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let current = |keys: &Vec<u8>, mac: &Arc<Mac>| restore_replica_group(keys.clone(), mac.clone()).unwrap();
    let backup = |name: &str| dir.join(format!("before-{name}")).display().to_string();
    if case == "full" {
        for index in 0..6 {
            advance(1_300_000);
            let name = format!("mac-{index}");
            let (p, m) = second(&dir, &name);
            let peer = admit(&a, &owner, &current(&ka, &owner), &p, &m, backup(&name));
            install(&peer, &m).unwrap();
        }
        advance(1_300_000);
    }
    let (b, old) = second(&dir, "original");
    let original = admit(&a, &owner, &current(&ka, &owner), &b, &old, backup("original"));
    install(&original, &old).unwrap();
    let mut kb = original.1.credential_bytes().unwrap();
    let prior = sync_credential_device(kb.clone()).unwrap();
    settle_copy(&b, &old, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let edit = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    let path = dir.join("moved.sqlite");
    rusqlite::Connection::open(dir.join("original.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    if case == "removed" {
        remove_and_switch(&a, &owner, &current(&ka, &owner), &[sync_fixed(prior.clone()).unwrap()]);
        settle_copy(&a, &owner, &mut ka);
    }
    assert_eq!(copy.missing_key_writer().unwrap(), Some(prior.clone()));
    let proof = |file: &std::path::Path| rusqlite::Connection::open(file).unwrap()
        .query_row("SELECT proof FROM sync_retirement", [], |r| r.get::<_, Vec<u8>>(0)).optional().unwrap();
    let other = case.starts_with("other");
    let mut stale = Vec::new();
    if other {
        let adapter = Platform(owner.clone());
        let client = group.client(&adapter).unwrap().for_replica_pair();
        stale = client.replica_bootstrap(client.time().unwrap(), &group.operator).unwrap().revisions;
        stale.truncate(1);
        assert!(b.missing_key_writer().unwrap().is_none());
        b.store.remember_missing_keys(group.epoch.roster(), &[]).unwrap();
        assert!(proof(&dir.join("original.sqlite")).is_none());
        assert!(copy.store.remember_missing_keys(group.epoch.roster(), &stale).is_err());
        assert!(proof(&path).is_none());
    }
    let (target, sponsor, mut kt) = if other {
        SECOND_GROUP.store(true, SeqCst);
        let (x, y, _, g) = creator();
        (x, y, g.credential_bytes().unwrap())
    } else { (a.clone(), owner.clone(), ka.clone()) };
    let now = current(&kt, &sponsor);
    if case == "cancel" {
        copy.initial_sync_backup(backup("cancel")).unwrap();
        let (_, _, device, _) = pair_offer(&target, &sponsor, &now, &copy, &mac);
        copy.cancel_replica_pairing(Some(device.pairing_credential()), None).unwrap();
        assert!(copy.replica_active() && tabs(&copy).contains(&edit));
        advance(700_000);
    }
    if case == "full" {
        advance(3_700_000);
        let (channel, proof, _, _) = pair_offer(&target, &sponsor, &now, &copy, &mac);
        assert!(matches!(channel.admit_replica(target.clone(), proof, now.clone(), sponsor.clone()),
            Err(CoreError::Store { message }) if message == "Sync group is full"));
        advance(700_000);
        let result = stage_recovery(&copy, &mac, &now, backup("full"), vec![]);
        assert!(matches!(result, Err(CoreError::Store { message }) if message == "Recovery needs a free slot or an explicit removal"));
        assert!(mac.recovery_read().unwrap().is_none() && tabs(&copy).contains(&edit));
    }
    let mut kc;
    if case.ends_with("phrase") || case == "full" {
        let lost = if matches!(case, "full" | "resume_retired_phrase") { vec![prior.clone()] } else { vec![] };
        stage_recovery(&copy, &mac, &now, backup("new"), lost).unwrap();
        drop(copy);
        if matches!(case, "newer_pin_phrase" | "interrupted_pin_phrase") {
            let pending = mac.recovery_read().unwrap().unwrap();
            b.create_tab("w".into(), "https://later.test".into()).unwrap();
            settle_copy(&b, &old, &mut kb);
            let pin = old.pins.lock().unwrap().clone();
            *mac.pins.lock().unwrap() = pin.clone();
            {
                let reopened = open(&path, mac.clone());
                assert!(matches!(reopened.replica_installed(kb.clone()),
                    Err(CoreError::Store { message }) if message == ararat_core::sync::replica::RecoveryPlan::KEY_MISMATCH));
                assert_eq!(reopened.newer_recovery_writer(mac.clone()).unwrap(), Some(prior.clone()));
                assert!(reopened.can_cancel_replica_recovery(mac.clone()).unwrap());
            }
            let cancel = || open(&path, mac.clone()).cancel_replica_recovery(Some(kb.clone()), mac.clone());
            if case == "interrupted_pin_phrase" {
                mac.refuse_clear.store(true, SeqCst);
                assert!(cancel().is_err());
                assert!(!mac.refuse_clear.load(SeqCst));
                assert!(matches!(cancel(), Err(CoreError::Store { message }) if message.contains("another Mac")));
                assert_eq!(mac.recovery_read().unwrap().as_ref(), Some(&pending));
                assert_eq!(*mac.pins.lock().unwrap(), pin);
                assert!(tabs(&open(&path, mac.clone())).contains(&edit));
                advance(1_900_000);
                let (extra, other) = second(&dir, "extra");
                let _peer = admit(&a, &owner, &now, &extra, &other, backup("extra"));
            }
            assert!(matches!(cancel().unwrap(), SyncReplicaRecoveryStep::Cancelled));
            assert!(mac.recovery_read().unwrap().is_none());
            assert_eq!(*mac.pins.lock().unwrap(), pin);
            let reopened = open(&path, mac.clone());
            assert!(tabs(&reopened).contains(&edit));
            reopened.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
            return;
        }
        if matches!(case, "changed_phrase" | "retired_phrase" | "resume_retired_phrase") {
            advance(1_900_000);
            if case == "changed_phrase" {
                remove_and_switch(&a, &owner, &now, &[]);
            } else {
                NEW_GENERATION.store(true, SeqCst);
            }
            let reopened = open(&path, mac.clone());
            if case == "resume_retired_phrase" {
                assert!(reopened.advance_replica_recovery(None, mac.clone()).is_err());
            } else {
                assert!(reopened.cancel_replica_recovery(None, mac.clone()).is_err());
            }
            assert!(mac.recovery_read().unwrap().is_some());
            drop(reopened);
            let previous = if case == "changed_phrase" {
                *mac.pins.lock().unwrap() = old.pins.lock().unwrap().clone();
                Some(kb)
            } else {
                use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
                let notice = OperatorStatement {
                    kind: OperatorAction::Retire, origin: loopback().into(), generation: GENERATION,
                    group: now.epoch.group(), roster: None,
                };
                let body = array([notice.value(), bytes(notice.sign(&OPERATOR))]);
                *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
                    if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_002_000), bytes([44; 16])])); }
                    assert!(q.url.contains("/retired/"));
                    (200, body.clone())
                }));
                None
            };
            if case == "resume_retired_phrase" {
                let pending = mac.recovery_read().unwrap();
                for _ in 0..2 {
                    let reopened = open(&path, mac.clone());
                    assert!(matches!(reopened.advance_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Retired));
                    assert!(reopened.can_cancel_replica_recovery(mac.clone()).unwrap());
                    assert_eq!(mac.recovery_read().unwrap(), pending);
                    assert!(tabs(&reopened).contains(&edit));
                }
            }
            let reopened = open(&path, mac.clone());
            assert!(matches!(reopened.cancel_replica_recovery(previous, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
            assert!(mac.recovery_read().unwrap().is_none());
            assert!(tabs(&reopened).contains(&edit));
            NEW_GENERATION.store(false, SeqCst);
            return;
        }
        if matches!(case, "resume_phrase" | "cancel_phrase") {
            let pin = old.pins.lock().unwrap().clone();
            *mac.pins.lock().unwrap() = pin.clone();
            if case == "cancel_phrase" {
                let reopened = open(&path, mac.clone());
                assert!(reopened.can_cancel_replica_recovery(mac.clone()).unwrap());
                assert!(matches!(reopened.cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
                assert!(mac.recovery_read().unwrap().is_none());
                assert_eq!(*mac.pins.lock().unwrap(), pin);
                settle_copy(&reopened, &mac, &mut kb);
                assert!(tabs(&reopened).contains(&edit));
                return;
            }
        }
        for _ in 0..20 {
            match open(&path, mac.clone()).advance_replica_recovery(None, mac.clone()).unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => break,
                _ => panic!("unexpected recovery step"),
            }
        }
        kc = mac.installed.lock().unwrap().clone().unwrap();
    } else {
        let joined = admit(&target, &sponsor, &now, &copy, &mac, backup("new"));
        kc = joined.1.credential_bytes().unwrap();
        assert!(copy.replica_retired().unwrap());
        assert_eq!(copy.store.replica_removed().unwrap(), case == "removed");
        assert_eq!(copy.moved_pairing().unwrap(), case != "removed");
        if other {
            let record = proof(&path).unwrap();
            assert_eq!(record.last(), Some(&0x80));
            assert!(copy.store.remember_missing_keys(group.epoch.roster(), &stale).is_err());
            assert_eq!(proof(&path).unwrap(), record);
        }
        if case.ends_with("pin_returns") {
            SECOND_GROUP.store(false, SeqCst);
            *mac.pins.lock().unwrap() = old.pins.lock().unwrap().clone();
            assert!(!copy.replica_retired().unwrap_or(false));
            assert!(install(&joined, &mac).is_err());
            copy.cancel_replica_pairing(None, Some(kc)).unwrap();
            settle_copy(&copy, &mac, &mut kb);
            assert!(tabs(&copy).contains(&edit));
            return;
        }
        let saved = joined.2.clone();
        drop(joined);
        drop(copy);
        let reopened = open(&path, mac.clone());
        let action = reopened.restore_replica_join(kc.clone(), mac.clone()).unwrap();
        install(&(reopened, action, saved), &mac).unwrap();
    }
    let copy = open(&path, mac.clone());
    assert_ne!(sync_credential_device(kc.clone()).unwrap(), prior);
    for _ in 0..2 {
        settle_copy(&copy, &mac, &mut kc);
        settle_copy(&target, &sponsor, &mut kt);
    }
    split_test::same_contents(&target, &copy);
    assert_eq!(tabs(&target).iter().filter(|id| **id == edit).count(), 1);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    let devices = current(&kt, &sponsor).replica_devices().unwrap();
    assert_eq!(devices.iter().any(|d| d.id == prior), !other && !matches!(case, "removed" | "full"));
    if case == "full" { assert_eq!(devices.len(), 8); }
    SECOND_GROUP.store(false, SeqCst);
    if !other { ka = kt; }
    if !matches!(case, "removed" | "full") {
        settle_copy(&b, &old, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        settle_copy(&b, &old, &mut kb);
        assert_eq!(sync_credential_device(kb).unwrap(), prior);
        split_test::same_contents(&a, &b);
        assert_eq!(tabs(&a).iter().filter(|id| **id == edit).count(), 1);
    }
}

#[test]
#[ignore]
fn moved_check_works_after_a_replacement() {
    let (a, owner, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut keys.clone());
    let path = dir.join("replaced.sqlite");
    rusqlite::Connection::open(dir.join("a.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    advance(61_000);
    let review = copy.review_replica_replacement(keys.clone(), mac.clone()).unwrap();
    let mut keys = copy.replace_replica_writer(keys, review, mac.clone()).unwrap();
    settle_copy(&copy, &mac, &mut keys);
    drop(copy);
    let copy = open(&path, mac.clone());
    assert!(!copy.replica_retired().unwrap());
    let rows: i64 = rusqlite::Connection::open(&path).unwrap()
        .query_row("SELECT count(*) FROM sync_retirement", [], |r| r.get(0)).unwrap();
    assert_eq!(rows, 1);
    assert!(!copy.moved_pairing().unwrap());
}

#[test]
#[ignore]
fn moved_cancel_after_approval_leaves_a_removable_mac() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, old) = second(&dir, "original");
    let original = admit(&a, &owner, &group, &b, &old, dir.join("before-original").display().to_string());
    install(&original, &old).unwrap();
    let mut kb = original.1.credential_bytes().unwrap();
    settle_copy(&b, &old, &mut kb);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    let path = dir.join("moved.sqlite");
    rusqlite::Connection::open(dir.join("original.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    settle_copy(&a, &owner, &mut ka);
    let now = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let joined = admit(&a, &owner, &now, &copy, &mac, dir.join("before-new").display().to_string());
    let kc = joined.1.credential_bytes().unwrap();
    let extra = sync_credential_device(kc.clone()).unwrap();
    drop(b);
    *mac.pins.lock().unwrap() = old.pins.lock().unwrap().clone();
    copy.cancel_replica_pairing(None, Some(kc)).unwrap();
    settle_copy(&copy, &mac, &mut kb);
    let devices = |keys: &Vec<u8>| restore_replica_group(keys.clone(), mac.clone()).unwrap().replica_devices().unwrap();
    assert!(devices(&kb).iter().any(|d| d.id == extra));
    let current = restore_replica_group(kb.clone(), mac.clone()).unwrap();
    remove_and_switch(&copy, &mac, &current, &[sync_fixed(extra.clone()).unwrap()]);
    settle_copy(&copy, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    assert!(!devices(&kb).iter().any(|d| d.id == extra));
    split_test::same_contents(&a, &copy);
}

#[test]
#[ignore]
fn moved_install_interrupted_before_keys_return() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, old) = second(&dir, "original");
    let original = admit(&a, &owner, &group, &b, &old, dir.join("before-original").display().to_string());
    install(&original, &old).unwrap();
    let mut kb = original.1.credential_bytes().unwrap();
    settle_copy(&b, &old, &mut kb);
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    let path = dir.join("moved.sqlite");
    rusqlite::Connection::open(dir.join("original.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    settle_copy(&a, &owner, &mut ka);
    let now = restore_replica_group(ka, owner.clone()).unwrap();
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    let before = tabs(&copy);
    let joined = admit(&a, &owner, &now, &copy, &mac, dir.join("before-new").display().to_string());
    let kc = joined.1.credential_bytes().unwrap();
    mac.refuse_pin.store(true, SeqCst);
    assert!(install(&joined, &mac).is_err());
    mac.refuse_pin.store(false, SeqCst);
    drop(joined);
    drop(copy);
    *mac.pins.lock().unwrap() = old.pins.lock().unwrap().clone();
    let reopen = || WorkspaceStore::open_pinned_browser(path.display().to_string(), false, mac.clone()).unwrap();
    let copy = reopen();
    assert_eq!(copy.replica_damage(Some(kc.clone())).unwrap(), Some(SyncLocalDamage::State));
    assert!(copy.cancel_replica_pairing(None, Some(kc.clone())).is_err());
    assert!(before.iter().all(|id| tabs(&copy).contains(id)));
    drop(copy);
    mac.pins.lock().unwrap().take();
    let copy = reopen();
    assert!(copy.replica_installed(kc).unwrap() && !copy.replica_retired().unwrap());
    assert!(before.iter().all(|id| tabs(&copy).contains(id)));
}

#[test]
#[ignore]
fn moved_removed_after_both_keys_return() { moved_removed_after_cancelling("both"); }

#[test]
#[ignore]
fn moved_removed_after_group_returns() { moved_removed_after_cancelling("group"); }

fn moved_removed_after_cancelling(returned: &str) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, old) = second(&dir, "original");
    let original = admit(&a, &owner, &group, &b, &old, dir.join("before-original").display().to_string());
    install(&original, &old).unwrap();
    let mut kb = original.1.credential_bytes().unwrap();
    settle_copy(&b, &old, &mut kb);
    let prior = sync_credential_device(kb.clone()).unwrap();
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    let path = dir.join("moved.sqlite");
    rusqlite::Connection::open(dir.join("original.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    settle_copy(&a, &owner, &mut ka);
    let now = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let joined = admit(&a, &owner, &now, &copy, &mac, dir.join("before-new").display().to_string());
    let kc = joined.1.credential_bytes().unwrap();
    if returned == "both" { *mac.pins.lock().unwrap() = old.pins.lock().unwrap().clone(); }
    copy.cancel_replica_pairing(None, Some(kc)).unwrap();
    assert!(copy.moved_pairing().unwrap());
    remove_and_switch(&a, &owner, &restore_replica_group(ka.clone(), owner.clone()).unwrap(), &[sync_fixed(prior).unwrap()]);
    settle_copy(&a, &owner, &mut ka);
    advance(61_000);
    let commits = || mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit")).count();
    let error = if returned == "both" { copy.run_replica_sync(kb.clone(), mac.clone(), true, true).err() }
        else { copy.review_replica_replacement(kb.clone(), mac.clone()).err() };
    assert!(error.unwrap().to_string().ends_with("Signed roster no longer admits this device"));
    assert!(copy.replica_retired().unwrap() && copy.store.replica_removed().unwrap() && !copy.moved_pairing().unwrap());
    assert_eq!(commits(), 0);
}

#[test]
#[ignore]
fn recovery_after_base_collection() { recovery_after_collection(false); }

#[test]
#[ignore]
fn removal_after_base_collection() { recovery_after_collection(true); }

#[test]
#[ignore]
fn old_relay_sync_400() { old_relay("page", 400); }

#[test]
#[ignore]
fn old_relay_sync_404() { old_relay("page", 404); }

#[test]
#[ignore]
fn old_relay_reset_400() { old_relay("base", 400); }

#[test]
#[ignore]
fn old_relay_reset_404() { old_relay("base", 404); }

#[test]
#[ignore]
fn old_relay_rotation_400() { old_relay("freeze", 400); }

#[test]
#[ignore]
fn old_relay_rotation_404() { old_relay("freeze", 404); }

#[test]
#[ignore]
fn old_relay_recovery_400() { old_relay("devices", 400); }

#[test]
#[ignore]
fn old_relay_recovery_404() { old_relay("devices", 404); }

fn finish_phrase_install(store: &Arc<WorkspaceStore>, mac: &Arc<Mac>) -> Vec<u8> {
    for _ in 0..20 {
        match store.advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => return mac.installed.lock().unwrap().clone().unwrap(),
            _ => panic!("unexpected recovery step"),
        }
    }
    panic!("recovery did not finish");
}

fn recovery_after_collection(remove: bool) {
    let (a, owner, dir, group) = creator();
    let (b, peer) = second(&dir, "away");
    let joined = admit(&a, &owner, &group, &b, &peer, dir.join("before-away").display().to_string());
    install(&joined, &peer).unwrap();
    let mut keys = group.credential_bytes().unwrap();
    let deleted = archived(&a, "https://base-deleted.test/");
    settle_copy(&a, &owner, &mut keys);
    switch_epoch(&a, &owner, &restore_replica_group(keys.clone(), owner.clone()).unwrap());
    settle_copy(&a, &owner, &mut keys);
    let current = restore_replica_group(keys.clone(), owner.clone()).unwrap();
    assert_eq!(current.epoch_number(), 2);
    assert!(tabs(&a).contains(&deleted));
    a.delete_archive_item("w".into(), deleted.clone()).unwrap();
    a.create_tab("w".into(), "https://retained.test".into()).unwrap();
    settle_copy(&a, &owner, &mut keys);
    let (deletion, _) = split_test::relay_head(&owner, &current);
    let mut peer_keys = joined.1.credential_bytes().unwrap();
    assert!(!tabs(&a).contains(&deleted));
    wait_for_floor(deletion, || {
        settle_copy(&b, &peer, &mut peer_keys);
        settle_copy(&a, &owner, &mut keys);
        collection_floor(&owner, &current)
    });
    let floor = collection_floor(&owner, &current);
    assert!(floor >= deletion, "floor {floor} deletion {deletion}");
    let (copy, mac) = second(&dir, "recover");
    let id = joined.1.device.keys.candidate().unwrap().id.to_vec();
    let lost = if remove { vec![id.clone()] } else { vec![] };
    stage_recovery(&copy, &mac, &current, dir.join("before-recovery").display().to_string(), lost).unwrap();
    let mut next = finish_phrase_install(&copy, &mac);
    assert!(!tabs(&copy).contains(&deleted));
    settle_copy(&copy, &mac, &mut next);
    settle_copy(&a, &owner, &mut keys);
    settle_copy(&copy, &mac, &mut next);
    assert!(!tabs(&copy).contains(&deleted));
    split_test::same_contents(&a, &copy);
    let installed = restore_replica_group(next, mac).unwrap();
    assert_eq!(installed.replica_devices().unwrap().iter().any(|d| d.id == id), !remove);
}

fn old_relay(route: &'static str, code: u16) {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "peer");
    let mut keys = group.credential_bytes().unwrap();
    let mut peer_keys = vec![];
    if route == "base" {
        let joined = admit(&a, &owner, &group, &b, &mac, dir.join("before-peer").display().to_string());
        install(&joined, &mac).unwrap();
        peer_keys = joined.1.credential_bytes().unwrap();
        settle_copy(&b, &mac, &mut peer_keys);
        a.create_tab("w".into(), "https://online.test".into()).unwrap();
        settle_copy(&a, &owner, &mut keys);
        switch_epoch(&a, &owner, &restore_replica_group(keys.clone(), owner.clone()).unwrap());
        settle_copy(&a, &owner, &mut keys);
        a.create_tab("w".into(), "https://later.test".into()).unwrap();
        advance(32 * 86_400_000);
        let current = restore_replica_group(keys.clone(), owner.clone()).unwrap();
        collect_through_head(&owner, &current, || settle_copy(&a, &owner, &mut keys));
    }
    let (store, platform) = if matches!(route, "base" | "devices") { (&b, &mac) } else { (&a, &owner) };
    let before = tabs(store);
    store.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    let edit = tabs(store).into_iter().find(|id| !before.contains(id)).unwrap();
    store.store.flush().unwrap();
    if route == "base" {
        let cycle = b.run_replica_sync(peer_keys.clone(), mac.clone(), true, true).unwrap();
        let SyncReplicaProgress::Review { review } = cycle.progress else { panic!("missing reset review") };
        assert_eq!(review.edits, 1);
        b.confirm_replica_reset(review).unwrap();
    } else if route == "freeze" {
        let review = a.review_replica_rotation(keys.clone(), vec![], owner.clone()).unwrap();
        a.prepare_replica_rotation(keys.clone(), review, vec![], owner.clone()).unwrap();
    } else if route == "devices" {
        stage_recovery(&b, &mac, &group, dir.join("before-recovery").display().to_string(), vec![]).unwrap();
    }
    let pin = platform.pins.lock().unwrap().clone();
    let saved = platform.recovery_read().unwrap();
    let local = || store.store.replica_local().unwrap().items.into_iter()
        .filter(|(_, i)| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
        .map(|(id, i)| (id, i.kind)).collect::<std::collections::BTreeMap<_, _>>();
    let old = local();
    let pending = || if store.replica_active() { store.replica_pending().unwrap().edits } else { 0 };
    let count = pending();
    if route == "devices" {
        assert!(saved.is_some());
    } else {
        assert_eq!(count, 1);
        assert!(pin.is_some());
    }
    if route == "freeze" {
        let start = platform.log.lock().unwrap().len();
        *platform.old_relay.lock().unwrap() = Some(("page", code));
        assert!(matches!(a.advance_replica_rotation(keys.clone(), false, owner.clone()),
            Err(CoreError::Store { message }) if message == format!("Relay returned HTTP {code}")));
        assert_eq!(platform.log.lock().unwrap()[start..].iter().filter(|r| r.3 == code).count(), 1);
        assert!(local() == old);
        assert_eq!(pending(), 1);
        assert!(*platform.pins.lock().unwrap() == pin);
        advance(61_000);
    }
    let start = platform.log.lock().unwrap().len();
    *platform.old_relay.lock().unwrap() = Some((route, code));
    advance(61_000);
    let result = match route {
        "base" => b.run_replica_sync(peer_keys.clone(), mac.clone(), true, true).map(|_| ()),
        "freeze" => a.advance_replica_rotation(keys.clone(), false, owner.clone()).map(|_| ()),
        "devices" if code == 400 => {
            assert!(matches!(b.advance_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Review));
            Ok(())
        }
        "devices" => b.advance_replica_recovery(None, mac.clone()).map(|_| ()),
        _ => a.run_replica_sync(keys.clone(), owner.clone(), true, true).map(|_| ()),
    };
    platform.old_relay.lock().unwrap().take();
    assert_eq!(platform.log.lock().unwrap()[start..].iter().filter(|r| r.3 == code).count(), 1);
    assert!(local() == old);
    if route == "freeze" {
        let log = platform.log.lock().unwrap();
        assert_eq!(log[start..].iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
        assert_eq!(pending(), 0);
        assert!(platform.pins.lock().unwrap().is_some());
    } else {
        assert_eq!(pending(), count);
        assert!(*platform.pins.lock().unwrap() == pin);
    }
    assert!(platform.recovery_read().unwrap() == saved);
    assert!(platform.installed.lock().unwrap().is_none());
    if route != "devices" {
        let prior = if route == "base" { &peer_keys } else { &keys };
        assert!(store.replica_writer_identity(prior.clone()).unwrap().pins_survived);
    }
    if route != "devices" || code != 400 {
        let message = match result.unwrap_err() {
            CoreError::Sync { message, .. } | CoreError::Store { message } => message,
            error => panic!("{error:?}"),
        };
        if route == "devices" && code == 404 {
            assert!(message.starts_with("Ararat can’t verify the old sync group."), "{message}");
        } else {
            assert_eq!(message, format!("Relay returned HTTP {code}"));
        }
    }
    advance(61_000);
    match route {
        "base" => {
            settle_copy(&b, &mac, &mut peer_keys);
            split_test::same_contents(&a, &b);
        }
        "freeze" => {
            for _ in 0..15 {
                if matches!(a.advance_replica_rotation(keys.clone(), false, owner.clone()).unwrap(), SyncReplicaRotation::Installing) { break; }
            }
            settle_copy(&a, &owner, &mut keys);
            assert_eq!(restore_replica_group(keys, owner).unwrap().epoch_number(), 2);
            assert!(tabs(&a).contains(&edit));
        }
        "devices" => {
            if code == 400 {
                stage_recovery(&b, &mac, &group, dir.join("retry").display().to_string(), vec![]).unwrap();
            }
            let mut installed = finish_phrase_install(&b, &mac);
            settle_copy(&b, &mac, &mut installed);
            settle_copy(&a, &owner, &mut keys);
            assert!(tabs(&a).contains(&edit));
        }
        _ => {
            settle_copy(&a, &owner, &mut keys);
            assert!(tabs(&a).contains(&edit));
        }
    }
}

#[test]
#[ignore]
fn stopped_a_working_pair() { stopped(0, false, false); }

#[test]
#[ignore]
fn stopped_a_working_phrase() { stopped(0, false, true); }

#[test]
#[ignore]
fn stopped_a_fresh_pair() { stopped(0, true, false); }

#[test]
#[ignore]
fn stopped_a_fresh_phrase() { stopped(0, true, true); }

#[test]
#[ignore]
fn stopped_c_working_pair() { stopped(2, false, false); }

#[test]
#[ignore]
fn stopped_c_working_phrase() { stopped(2, false, true); }

#[test]
#[ignore]
fn stopped_c_fresh_pair() { stopped(2, true, false); }

#[test]
#[ignore]
fn stopped_c_fresh_phrase() { stopped(2, true, true); }

fn released<T>(run: impl FnOnce() -> T) -> T {
    use ararat_core::sync::replica::RELEASED_ROTATION_CHECK;
    RELEASED_ROTATION_CHECK.set(true);
    let result = run();
    RELEASED_ROTATION_CHECK.set(false);
    result
}

fn stopped(r: usize, fresh: bool, phrase: bool) {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    let make = |w: &WorkspaceStore, url: &str| { w.create_tab("w".into(), url.into()).unwrap(); };
    let before = tabs(&a); make(&a, "https://gone.test");
    let gone = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    for _ in 0..2 { settle_copy(&b, &other, &mut kb); settle_copy(&a, &mac, &mut ka); }
    settle_copy(&b, &other, &mut kb);
    let heads = Arc::new(Mutex::new(Vec::new()));
    let sink = heads.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if url.ends_with("/commit") && status == 200 { let raw = decode(body, 2 * LOG_LIMIT).unwrap(); sink.lock().unwrap().push(raw.as_array().unwrap()[0].as_array().unwrap()[1].clone()); }
    }));
    a.archive_item("w".into(), gone.clone()).unwrap();
    a.delete_archive_item("w".into(), gone.clone()).unwrap();
    settle_copy(&a, &mac, &mut ka);
    let genuine = heads.lock().unwrap().last().unwrap().clone();
    let revision = u64::try_from(genuine.as_array().unwrap()[0].as_array().unwrap()[1].as_integer().unwrap()).unwrap();
    for url in ["https://later.test", "https://later2.test"] { make(&a, url); settle_copy(&a, &mac, &mut ka); }
    let (c, third) = second(&dir, "c");
    let latest = restore_replica_group(ka.clone(), mac.clone()).unwrap();
    let joined = admit(&a, &mac, &latest, &c, &third, dir.join("before-c").display().to_string());
    install(&joined, &third).unwrap();
    let mut kc = joined.1.credential_bytes().unwrap();
    if r == 0 { settle_copy(&c, &third, &mut kc); }
    let mut seats = [(a,mac,ka),(b,other,kb),(c,third,kc)];
    let (w,m,k) = &mut seats[r];
    *m.reported_floor.lock().unwrap() = Some((revision, genuine));
    make(w, "https://from-r.test");
    settle_copy(w,m,k);
    if r == 2 {
        let (w,m,k) = &mut seats[0];
        settle_copy(w,m,k);
    }
    let honest = seats[1].1.clone();
    let (w,m,k) = &mut seats[r];
    let group = restore_replica_group(k.clone(),m.clone()).unwrap();
    assert!(collection_floor(&honest, &group) < revision);
    switch_epoch(w,m,&group);
    settle_copy(w,m,k);
    m.reported_floor.lock().unwrap().take();
    let mut urls = vec![];
    for (i,(w,m,k)) in seats.iter_mut().enumerate() {
        if i == r && !fresh { continue; }
        let url = format!("https://stopped-{i}.test/");
        make(w, &url);
        urls.push(url);
        if i != r {
            advance(61_000);
            let error = released(|| w.run_replica_sync(k.clone(),m.clone(),true,true)).err().unwrap();
            assert!(error.to_string().contains("history conflicts"), "{error}");
            assert!(w.store.with_replica(|r| Ok(r.forked())).unwrap());
        }
        assert_eq!(w.replica_pending().unwrap().edits, 1);
    }
    let mut lost = vec![];
    for (i,(_,_,k)) in seats.iter().enumerate() {
        if i != r || fresh { lost.push(sync_fixed(sync_credential_device(k.clone()).unwrap()).unwrap()); }
    }
    let (w,m,k) = &mut seats[r];
    let group = restore_replica_group(k.clone(),m.clone()).unwrap();
    if fresh {
        let (d,platform) = second(&dir,"d");
        stage_recovery(&d,&platform,&group,dir.join("before-d").display().to_string(),
            lost.iter().map(|id: &Device| id.to_vec()).collect()).unwrap();
        let keys = finish_phrase_install(&d,&platform);
        let mut all = seats.to_vec();
        all.push((d,platform,keys));
        rejoin_stopped(&dir, all, 3, phrase, &urls);
    } else {
        remove_and_switch(w,m,&group,&lost);
        wait_for_floor(revision, || relay_status().as_array().unwrap()[2].as_integer().unwrap().try_into().unwrap());
        rejoin_stopped(&dir,seats.to_vec(),r,phrase,&urls);
    }
}

fn rejoin_stopped(dir: &std::path::Path, mut seats: Vec<(Arc<WorkspaceStore>,Arc<Mac>,Vec<u8>)>,
                  owner: usize, phrase: bool, urls: &[String]) {
    let (w,m,k) = seats.remove(owner);
    let mut keys = k;
    settle_copy(&w,&m,&mut keys);
    for (i,(db,platform,token)) in seats.iter_mut().enumerate() {
        advance(61_000);
        let error = db.run_replica_sync(token.clone(),platform.clone(),true,true).err().unwrap();
        assert!(error.to_string().contains("Signed roster no longer admits this device"), "{error}");
        assert!(db.replica_retired().unwrap());
        let group = restore_replica_group(keys.clone(),m.clone()).unwrap();
        let backup = dir.join(format!("again-{i}")).display().to_string();
        *token = if phrase {
            stage_recovery(db,platform,&group,backup,vec![]).unwrap();
            finish_phrase_install(db,platform)
        } else {
            let joined = admit(&w,&m,&group,db,platform,backup);
            install(&joined,platform).unwrap();
            joined.1.credential_bytes().unwrap()
        };
        settle_copy(db,platform,token);
        settle_copy(&w,&m,&mut keys);
    }
    seats.push((w,m,keys));
    for _ in 0..2 { for (db,platform,token) in &mut seats { settle_copy(db,platform,token); } }
    for (db,_,_) in &seats {
        split_test::same_contents(&seats[0].0,db);
        let local = db.store.replica_local().unwrap();
        for expected in urls {
            assert_eq!(local.items.values().filter(|i| matches!(&i.kind,
                ararat_core::model::ItemKind::Tab {url,..} if url == expected)).count(),1);
        }
    }
}

#[test]
#[ignore]
fn old_boundary_before_rotation() { old_boundary(false); }

#[test]
#[ignore]
fn old_boundary_after_rotation() { old_boundary(true); }

fn old_boundary(follower: bool) {
    let (a, mac, _, group, (b, peer, _), other) = split_test::pair();
    let mut ka = group.credential_bytes().unwrap();
    let mut kb = peer.credential_bytes().unwrap();
    let ids: Vec<_> = (0..4).map(|n| {
        let before = tabs(&a);
        a.create_tab("w".into(), format!("https://x{n}.test")).unwrap();
        tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap()
    }).collect();
    for _ in 0..2 {
        settle_copy(&a, &mac, &mut ka);
        settle_copy(&b, &other, &mut kb);
    }
    settle_copy(&a, &mac, &mut ka);
    let old = collection_boundary(&mac, &group);
    for (i, id) in ids.into_iter().take(3).enumerate() {
        let (w,m,k) = if i < 2 { (&a,&mac,&mut ka) } else { (&b,&other,&mut kb) };
        w.archive_item("w".into(), id.clone()).unwrap();
        w.delete_archive_item("w".into(), id).unwrap();
        settle_copy(w,m,k);
        if i < 2 { settle_copy(&b,&other,&mut kb); }
        if i != 1 { settle_copy(&a,&mac,&mut ka); }
        if i == 0 { settle_copy(&b,&other,&mut kb); }
    }
    let prior: u64 = old.as_array().unwrap()[0].as_integer().unwrap().try_into().unwrap();
    wait_for_floor(prior + 1, || collection_floor(&mac, &group));
    settle_copy(&a, &mac, &mut ka);
    settle_copy(&b, &other, &mut kb);
    assert_ne!(old, collection_boundary(&mac, &group));
    if !follower {
        mac.boundary.lock().unwrap().replace(old.clone());
        settle_copy(&a,&mac,&mut ka);
        assert!(mac.boundary.lock().unwrap().is_none());
    }
    switch_epoch(&a,&mac,&restore_replica_group(ka.clone(),mac.clone()).unwrap());
    settle_copy(&a,&mac,&mut ka);
    b.create_tab("w".into(), "https://edit-b.test".into()).unwrap();
    if follower { other.stale_boundary.lock().unwrap().replace(old); }
    settle_copy(&b,&other,&mut kb);
    other.stale_boundary.lock().unwrap().take();
    settle_copy(&a,&mac,&mut ka);
    split_test::same_contents(&a,&b);
}

#[test]
#[ignore]
fn pin_missing_replacement_keeps_unsent_edit() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent-pin.test".into()).unwrap();
    b.store.flush().unwrap();
    let unsent = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    *other.pins.lock().unwrap() = None;
    drop(b);
    let mac = Arc::new(Mac::default());
    let b = open(&dir.join("b.sqlite"), mac.clone());
    let error = b.run_replica_sync(kb.clone(), mac.clone(), true, true).err().unwrap();
    assert!(matches!(&error, CoreError::Store { message } | CoreError::Sync { message, .. } if message == "Restored sync writer"), "{error:?}");
    assert!(!b.replica_writer_identity(kb.clone()).unwrap().pins_survived);
    let review = b.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    assert!(review.reset.is_none());
    let replaced = b.replace_replica_writer(kb.clone(), review, mac.clone()).unwrap();
    assert!(mac.pins.lock().unwrap().is_some());
    assert_eq!(b.run_replica_sync(replaced, mac.clone(), true, true).unwrap().pending, 0);
    settle_copy(&a, &owner, &mut ka);
    assert!(tabs(&b).contains(&unsent));
    assert!(tabs(&a).contains(&unsent));
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn old_db_replacement_keeps_unsent_edit_above_floor() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    let backup = dir.join("old.sqlite");
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [backup.to_str().unwrap()]).unwrap();
    let old_pin = other.pins.lock().unwrap().clone().unwrap();
    a.create_tab("w".into(), "https://after-backup.test".into()).unwrap();
    settle_copy(&a, &owner, &mut ka);
    advance(61_000);
    b.run_replica_sync(kb.clone(), other.clone(), false, true).unwrap();
    let current_pin = other.pins.lock().unwrap().clone().unwrap();
    assert_ne!(old_pin, current_pin);
    drop(b);
    let mac = Arc::new(Mac::default());
    *mac.pins.lock().unwrap() = Some(current_pin);
    let restored = open(&backup, mac.clone());
    let before = tabs(&restored);
    restored.create_tab("w".into(), "https://unsent-old.test".into()).unwrap();
    restored.store.flush().unwrap();
    let unsent = tabs(&restored).into_iter().find(|id| !before.contains(id)).unwrap();
    let error = restored.run_replica_sync(kb.clone(), mac.clone(), true, true).err().unwrap();
    assert!(matches!(&error, CoreError::Store { message } | CoreError::Sync { message, .. } if message == "Restored sync writer"), "{error:?}");
    let review = restored.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    assert!(review.reset.is_none(), "the backup must remain at or above the collection floor");
    let replaced = restored.replace_replica_writer(kb.clone(), review, mac.clone()).unwrap();
    assert_eq!(restored.run_replica_sync(replaced, mac.clone(), true, true).unwrap().pending, 0);
    settle_copy(&a, &owner, &mut ka);
    assert!(tabs(&restored).contains(&unsent));
    assert!(tabs(&a).contains(&unsent));
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

#[test]
#[ignore]
fn recovery_without_rotation_record_can_cancel_and_restart() {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let before = tabs(&b);
    b.create_tab("w".into(), "https://recover-record.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    drop(b);
    rusqlite::Connection::open(&path).unwrap()
        .execute("DELETE FROM sync_rotation WHERE slot=-1", []).unwrap();
    let reopen = || open(&path, mac.clone());
    assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
    assert!(matches!(reopen().cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
    assert!(mac.recovery_read().unwrap().is_none());
    assert!(tabs(&reopen()).contains(&created));
    stage_recovery(&reopen(), &mac, &group, dir.join("again").display().to_string(), vec![]).unwrap();
    let mut installed = None;
    for _ in 0..20 {
        match reopen().advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let mut kb = installed.unwrap();
    let mut ka = group.credential_bytes().unwrap();
    let b = reopen();
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    assert!(tabs(&a).contains(&created));
    assert!(tabs(&b).contains(&created));
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

fn corrupt_sync_rotation(path: &std::path::Path) {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut record: Vec<u8> = db
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get(0))
        .unwrap();
    record[0] ^= 1;
    db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [record]).unwrap();
}

#[test]
#[ignore]
fn corrupt_recovery_record_can_resume_and_restart() {
    let (a, owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let before = tabs(&b);
    b.create_tab("w".into(), "https://corrupt-recovery.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    drop(b);
    corrupt_sync_rotation(&path);
    let next = open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    assert!(matches!(&next, Ok(SyncReplicaRecoveryStep::Review)), "{:?}", next.err());
    let reopened = open(&path, mac.clone());
    assert!(tabs(&reopened).contains(&created));
    stage_recovery(&reopened, &mac, &group, dir.join("again").display().to_string(), vec![]).unwrap();
    let mut installed = None;
    for _ in 0..20 {
        match open(&path, mac.clone()).advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let mut kb = installed.unwrap();
    let mut ka = group.credential_bytes().unwrap();
    let b = open(&path, mac.clone());
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    let devices = restore_replica_group(ka, owner).unwrap().replica_devices().unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices.iter().map(|d| &d.id).collect::<std::collections::BTreeSet<_>>().len(), 2);
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert!(tabs(&b).contains(&created));
    split_test::same_contents(&a, &b);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}

fn recovery_record_corrupt_after_commit(rotate: bool) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let lost = if rotate {
        let (old, other) = second(&dir, "old");
        let peer = admit(&a, &owner, &group, &old, &other, dir.join("backup-old").display().to_string());
        install(&peer, &other).unwrap();
        let lost = peer.1.device.keys.candidate().unwrap().id.to_vec();
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), owner.clone(), true, true).unwrap();
        vec![lost]
    } else {
        vec![]
    };
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent-recovery.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    if rotate { advance(61_000); }
    stage_recovery(&b, &mac, &group, dir.join("backup").display().to_string(), lost.clone()).unwrap();
    drop(b);
    let route = if rotate { "/switch" } else { "/devices" };
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    let mut committed = false;
    for _ in 0..40 {
        let result = next();
        match result {
            Ok(SyncReplicaRecoveryStep::Pending) => (),
            other => panic!("unexpected recovery step: {:?}", other.err()),
        }
        if mac.log.lock().unwrap().iter().any(|r| r.2.ends_with(route) && r.3 == 200) {
            committed = true;
            break;
        }
    }
    assert!(committed, "relay did not accept the recovery");
    corrupt_sync_rotation(&path);
    let done = next();
    assert!(matches!(&done, Ok(SyncReplicaRecoveryStep::Installed)), "{:?}", done.err());
    let mut kb = mac.installed.lock().unwrap().clone().unwrap();
    let b = open(&path, mac.clone());
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let devices = current.replica_devices().unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices.iter().map(|d| &d.id).collect::<std::collections::BTreeSet<_>>().len(), 2);
    if rotate {
        assert!(!devices.iter().any(|d| lost.contains(&d.id)));
        assert_eq!(current.epoch_number(), 2);
    } else {
        assert_eq!(current.epoch_number(), 1);
    }
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(tabs(&b).iter().filter(|id| **id == created).count(), 1);
    split_test::same_contents(&a, &b);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    let notice = b.unseen_recovery_phrase(kb, mac.clone()).unwrap();
    assert_eq!(notice.is_some(), rotate);
}

#[test]
#[ignore]
fn recovery_record_corrupt_after_commit_installs_once() { recovery_record_corrupt_after_commit(false); }

#[test]
#[ignore]
fn recovery_record_corrupt_after_removal_shows_new_phrase() { recovery_record_corrupt_after_commit(true); }

fn corrupt_rotation_prepared(cancel: bool) {
    let (a, owner, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut keys);
    let review = a.review_replica_rotation(keys.clone(), vec![], owner.clone()).unwrap();
    a.prepare_replica_rotation(keys.clone(), review, vec![], owner.clone()).unwrap();
    let commits = owner.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count();
    let before = tabs(&a);
    a.create_tab("w".into(), "https://unsent-corrupt-rotation.test".into()).unwrap();
    let created = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    a.store.flush().unwrap();
    drop(a);
    let path = dir.join("a.sqlite");
    corrupt_sync_rotation(&path);
    let reopened = open(&path, owner.clone());
    assert!(matches!(reopened.replica_rotation_status(keys.clone()).unwrap(), SyncReplicaRotation::Pending { lost: None }));
    assert!(reopened.can_cancel_replica_rotation(keys.clone()).unwrap());
    let step = reopened.advance_replica_rotation(keys.clone(), cancel, owner.clone()).unwrap();
    assert!(matches!(step, SyncReplicaRotation::Review));
    drop(reopened);
    let reopened = open(&path, owner.clone());
    settle_copy(&reopened, &owner, &mut keys);
    let current = restore_replica_group(keys.clone(), owner.clone()).unwrap();
    assert_eq!(current.epoch_number(), 1);
    assert!(matches!(reopened.replica_rotation_status(keys.clone()).unwrap(), SyncReplicaRotation::Idle));
    assert_eq!(tabs(&reopened).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(owner.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), commits + 1);
}

#[test]
#[ignore]
fn corrupt_rotation_record_can_resume_and_sync() { corrupt_rotation_prepared(false); }

#[test]
#[ignore]
fn corrupt_rotation_record_can_cancel_and_sync() { corrupt_rotation_prepared(true); }

#[test]
#[ignore]
fn corrupt_rotation_record_after_switch_moves_to_new_key() { corrupt_switch(false); }

#[test]
#[ignore]
fn switch_after_resume_still_announces_the_new_phrase() { corrupt_switch(true); }

fn corrupt_switch(late: bool) {
    let (a, owner, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut keys);
    let review = a.review_replica_rotation(keys.clone(), vec![], owner.clone()).unwrap();
    a.prepare_replica_rotation(keys.clone(), review, vec![], owner.clone()).unwrap();
    if late { owner.hold_switch.store(true, SeqCst); }
    else { *owner.lose_reply.lock().unwrap() = Some("/switch".into()); }
    for _ in 0..40 {
        if a.advance_replica_rotation(keys.clone(), false, owner.clone()).is_err() { break; }
    }
    assert!(owner.lose_reply.lock().unwrap().is_none());
    let commits = owner.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count();
    let before = tabs(&a);
    a.create_tab("w".into(), "https://unsent-new-key.test".into()).unwrap();
    let created = tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap();
    a.store.flush().unwrap();
    drop(a);
    let path = dir.join("a.sqlite");
    corrupt_sync_rotation(&path);
    let reopened = open(&path, owner.clone());
    assert!(matches!(reopened.replica_rotation_status(keys.clone()).unwrap(), SyncReplicaRotation::Pending { .. }));
    let step = reopened.advance_replica_rotation(keys.clone(), false, owner.clone()).unwrap();
    if late {
        assert!(matches!(step, SyncReplicaRotation::Review));
        let held = owner.held_switch.lock().unwrap().take().unwrap();
        assert_eq!(owner.request(held).unwrap().status, 200);
    } else {
        assert!(matches!(step, SyncReplicaRotation::Installing));
    }
    drop(reopened);
    let reopened = open(&path, owner.clone());
    settle_copy(&reopened, &owner, &mut keys);
    let current = restore_replica_group(keys.clone(), owner.clone()).unwrap();
    assert_eq!(current.epoch_number(), 2);
    assert!(matches!(reopened.replica_rotation_status(keys.clone()).unwrap(), SyncReplicaRotation::Unseen { .. }));
    assert_eq!(tabs(&reopened).iter().filter(|id| **id == created).count(), 1);
    assert_eq!(owner.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), commits + 1);
}

fn late_switch(second: bool) {
    let (a, owner, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut keys);
    let prepare = |w: &Arc<WorkspaceStore>, keys: &Vec<u8>| {
        let review = w.review_replica_rotation(keys.clone(), vec![], owner.clone()).unwrap();
        w.prepare_replica_rotation(keys.clone(), review, vec![], owner.clone()).unwrap();
    };
    prepare(&a, &keys);
    owner.hold_switch.store(true, SeqCst);
    for _ in 0..40 {
        if a.advance_replica_rotation(keys.clone(), false, owner.clone()).is_err() { break; }
    }
    a.store.flush().unwrap();
    drop(a);
    let path = dir.join("a.sqlite");
    corrupt_sync_rotation(&path);
    let a = open(&path, owner.clone());
    assert!(matches!(a.advance_replica_rotation(keys.clone(), false, owner.clone()).unwrap(), SyncReplicaRotation::Review));
    if second {
        prepare(&a, &keys);
        assert!(matches!(a.replica_rotation_status(keys.clone()).unwrap(), SyncReplicaRotation::Pending { lost: Some(_) }));
    }
    let held = owner.held_switch.lock().unwrap().take().unwrap();
    assert_eq!(owner.request(held).unwrap().status, 200);
    if second {
        assert!(matches!(a.advance_replica_rotation(keys.clone(), false, owner.clone()).unwrap(), SyncReplicaRotation::Installing));
    }
    settle_copy(&a, &owner, &mut keys);
    assert_eq!(restore_replica_group(keys.clone(), owner.clone()).unwrap().epoch_number(), 2);
    let status = |w: &Arc<WorkspaceStore>, keys: &Vec<u8>| w.replica_rotation_status(keys.clone()).unwrap();
    let SyncReplicaRotation::Unseen { hash } = status(&a, &keys) else { panic!("The new phrase was not announced") };
    a.replica_phrase(keys.clone(), Some(hash.clone()), owner.clone()).unwrap();
    a.replica_phrase_seen(hash).unwrap();
    a.create_tab("w".into(), "https://after-phrase.test".into()).unwrap();
    settle_copy(&a, &owner, &mut keys);
    a.store.flush().unwrap();
    drop(a);
    let a = open(&path, owner.clone());
    settle_copy(&a, &owner, &mut keys);
    assert!(matches!(status(&a, &keys), SyncReplicaRotation::Idle));
}

#[test]
#[ignore]
fn late_switch_phrase_is_not_announced_again_once_seen() { late_switch(false); }

#[test]
#[ignore]
fn late_switch_during_a_second_change_announces_the_new_phrase() { late_switch(true); }

fn flip_rotation_record(path: &std::path::Path, at: usize) {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut record: Vec<u8> = db
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get(0))
        .unwrap();
    record[at] ^= 0x80;
    db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [record]).unwrap();
}

fn preview_new_phrase(
    workspace: &Arc<WorkspaceStore>,
    mac: &Arc<Mac>,
    group: &SyncGroupAction,
    backup: &str,
) -> Result<(), CoreError> {
    workspace.initial_sync_backup(backup.into()).unwrap();
    let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
        origin: loopback().into(),
        generation: GENERATION.to_vec(),
        operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone())?;
    action.preview(backup.into(), "{}".into(), vec![], mac.clone()).map(|_| ())
}

fn reply_retired(mac: &Mac, group: [u8; 16]) {
    use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
    let notice = OperatorStatement {
        kind: OperatorAction::Retire, origin: loopback().into(), generation: GENERATION,
        group, roster: None,
    };
    let body = array([notice.value(), bytes(notice.sign(&OPERATOR))]);
    *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
        if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_002_000), bytes(GENERATION)])); }
        if q.url.contains("/retired/") { return (200, body.clone()); }
        (403, Value::Null)
    }));
}

fn finish_after_corrupt(rotate: bool, retire: bool) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let lost = if rotate {
        let (old, other) = second(&dir, "old");
        let peer = admit(&a, &owner, &group, &old, &other, dir.join("bo").display().to_string());
        install(&peer, &other).unwrap();
        let lost = peer.1.device.keys.candidate().unwrap().id.to_vec();
        settle_copy(&a, &owner, &mut ka);
        vec![lost]
    } else {
        vec![]
    };
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let before = tabs(&b);
    b.create_tab("w".into(), "https://unsent-recovery.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    advance(61_000);
    stage_recovery(&b, &mac, &current, dir.join("first").display().to_string(), lost.clone()).unwrap();
    drop(b);
    let route = if rotate { "/switch" } else { "/devices" };
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    for _ in 0..40 {
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
        if mac.log.lock().unwrap().iter().any(|r| r.2.ends_with(route) && r.3 == 200) {
            break;
        }
    }
    let before_other = tabs(&a);
    a.create_tab("w".into(), "https://other-mac.test".into()).unwrap();
    let other = tabs(&a).into_iter().find(|id| !before_other.contains(id)).unwrap();
    settle_copy(&a, &owner, &mut ka);
    flip_rotation_record(&path, 0);
    let first = {
        let w = open(&path, mac.clone());
        let result = w.advance_replica_recovery(None, mac.clone());
        drop(w);
        result
    };
    assert!(matches!(&first, Ok(SyncReplicaRecoveryStep::NeedsApproval { not_removed, .. }) if not_removed.is_empty()), "{:?}", first.err());
    assert!(mac.recovery_read().unwrap().is_some());
    if retire {
        reply_retired(&mac, current.epoch.group());
        let saved = mac.recovery_read().unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        let count = || db.query_row("SELECT count(*) FROM sync_rotation", [], |r| r.get::<_, i64>(0)).unwrap();
        db.execute_batch("CREATE TRIGGER stop BEFORE DELETE ON sync_rotation BEGIN SELECT RAISE(ABORT,'stop'); END;").unwrap();
        assert!(next().is_err());
        assert!(count() > 0 && mac.recovery_read().unwrap() == saved);
        db.execute_batch("DROP TRIGGER stop").unwrap();
        mac.refuse_credentials.store(true, SeqCst);
        assert!(next().is_err());
        assert!(count() == 0 && mac.recovery_read().unwrap() == saved);
        let reopened = open(&path, mac.clone());
        assert!(reopened.preview_recovered_merge("backup".into(), "{}".into(), mac.clone()).unwrap().is_none());
        assert!(reopened.can_cancel_replica_recovery(mac.clone()).unwrap());
        drop(reopened);
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Retired));
        let reopened = open(&path, mac.clone());
        assert!(matches!(reopened.cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
        assert!(tabs(&reopened).contains(&created) && dir.join("first").exists());
        assert!(mac.recovery_read().unwrap().is_none() && mac.pins.lock().unwrap().is_none());
        return;
    }
    let reopened = open(&path, mac.clone());
    let backup = dir.join("updated").display().to_string();
    reopened.initial_sync_backup(backup.clone()).unwrap();
    let saved = mac.recovery_read().unwrap().unwrap();
    let choices = serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["choices"].as_str().unwrap().to_owned();
    let initial = reopened.preview_recovered_merge(backup.clone(), choices.clone(), mac.clone()).unwrap().unwrap();
    let installed = reopened.advance_replica_recovery(Some(SyncInitialApproval {
        backup,
        choices,
        approval: initial.approval,
        creator: false,
    }), mac.clone());
    assert!(matches!(&installed, Ok(SyncReplicaRecoveryStep::Installed)), "{:?}", installed.err());
    assert!(mac.recovery_read().unwrap().is_none());
    let mut kb = mac.installed.lock().unwrap().clone().unwrap();
    let b = open(&path, mac.clone());
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let devices = current.replica_devices().unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices.iter().map(|d| &d.id).collect::<std::collections::BTreeSet<_>>().len(), 2);
    if rotate {
        assert!(!devices.iter().any(|d| lost.contains(&d.id)));
        assert_eq!(current.epoch_number(), 2);
    } else {
        assert_eq!(current.epoch_number(), 1);
    }
    assert!(tabs(&a).contains(&other));
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert!(tabs(&b).contains(&created));
    assert!(tabs(&b).contains(&other));
    split_test::same_contents(&a, &b);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    let notice = b.unseen_recovery_phrase(kb, mac.clone()).unwrap();
    assert_eq!(notice.is_some(), rotate);
}

#[test]
#[ignore]
fn finish_add() { finish_after_corrupt(false, false); }

#[test]
#[ignore]
fn finish_rotate() { finish_after_corrupt(true, false); }

#[test]
#[ignore]
fn retired_approval_after_add() { finish_after_corrupt(false, true); }

#[test]
#[ignore]
fn retired_approval_after_rotation() { finish_after_corrupt(true, true); }

enum ApprovalDb { Corrupt, Restored, PreviousMember, RetiredMember, RemovedMember, RemovedUpload }

fn finish_reopen_after_rewrite_case(rotate: bool, db: ApprovalDb) {
    let restore = !matches!(db, ApprovalDb::Corrupt);
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let lost = if rotate {
        let (old, other) = second(&dir, "old");
        let peer = admit(&a, &owner, &group, &old, &other, dir.join("bo").display().to_string());
        install(&peer, &other).unwrap();
        let lost = peer.1.device.keys.candidate().unwrap().id.to_vec();
        settle_copy(&a, &owner, &mut ka);
        vec![lost]
    } else {
        vec![]
    };
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let (b, mac) = if matches!(db, ApprovalDb::PreviousMember | ApprovalDb::RetiredMember | ApprovalDb::RemovedMember | ApprovalDb::RemovedUpload) {
        let peer = admit(&a, &owner, &group, &b, &mac, dir.join("original").display().to_string());
        install(&peer, &mac).unwrap();
        settle_copy(&b, &mac, &mut peer.1.credential_bytes().unwrap());
        settle_copy(&a, &owner, &mut ka);
        drop(b);
        let empty = Arc::new(Mac::default());
        (open(&path, empty.clone()), empty)
    } else { (b, mac) };
    let before = tabs(&b);
    b.create_tab("w".into(), "https://reopen-unsent.test".into()).unwrap();
    let created = tabs(&b).into_iter().find(|id| !before.contains(id)).unwrap();
    b.store.flush().unwrap();
    let backup_db = dir.join("before-recovery.sqlite");
    let backup = || rusqlite::Connection::open(&path).unwrap()
        .execute("VACUUM INTO ?1", [backup_db.to_str().unwrap()]).unwrap();
    if restore && !matches!(db, ApprovalDb::RemovedUpload) { backup(); }
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    advance(61_000);
    stage_recovery(&b, &mac, &current, dir.join("first").display().to_string(), lost).unwrap();
    drop(b);
    if matches!(db, ApprovalDb::RemovedUpload) { backup(); }
    let route = if rotate { "/switch" } else { "/devices" };
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    for _ in 0..40 {
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
        if mac.log.lock().unwrap().iter().any(|r| r.2.ends_with(route) && r.3 == 200) {
            break;
        }
    }
    let before_other = tabs(&a);
    a.create_tab("w".into(), "https://reopen-other.test".into()).unwrap();
    let other = tabs(&a).into_iter().find(|id| !before_other.contains(id)).unwrap();
    settle_copy(&a, &owner, &mut ka);
    if matches!(db, ApprovalDb::RemovedMember | ApprovalDb::RemovedUpload) {
        let plan = || serde_json::from_slice::<serde_json::Value>(&mac.recovery_read().unwrap().unwrap()).unwrap();
        let candidate: Device = serde_json::from_value(plan()["plan"]["device"].clone()).unwrap();
        let current = restore_replica_group(ka, owner.clone()).unwrap();
        remove_and_switch(&a, &owner, &current, &[candidate]);
        mac.stop_after_plan.store(true, SeqCst);
        assert!(next().is_err());
        assert!(plan()["removed"].is_array());
        let restored = open(&backup_db, mac.clone());
        assert!(restored.can_cancel_replica_recovery(mac.clone()).unwrap());
        assert!(matches!(restored.cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Review));
        assert!(mac.recovery_read().unwrap().is_none());
        assert!(tabs(&restored).contains(&created));
        return;
    }
    let path = if restore {
        if matches!(db, ApprovalDb::RetiredMember) {
            let saved = mac.recovery_read().unwrap();
            let restored = open(&backup_db, mac.clone());
            assert!(restored.can_cancel_replica_recovery(mac.clone()).unwrap());
            assert!(restored.cancel_replica_recovery(None, mac.clone()).is_err());
            assert!(mac.recovery_read().unwrap() == saved);
            assert!(tabs(&restored).contains(&created));
        }
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::NeedsApproval { .. }));
        backup_db
    } else {
        flip_rotation_record(&path, 0);
        path
    };
    if matches!(db, ApprovalDb::RetiredMember) {
        reply_retired(&mac, current.epoch.group());
        let reopen = || open(&path, mac.clone());
        let saved = mac.recovery_read().unwrap();
        mac.refuse_credentials.store(true, SeqCst);
        assert!(reopen().advance_replica_recovery(None, mac.clone()).is_err());
        assert_eq!(mac.recovery_read().unwrap(), saved);
        assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        assert!(matches!(reopen().advance_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Retired));
        assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        mac.refuse_clear.store(true, SeqCst);
        assert!(reopen().cancel_replica_recovery(None, mac.clone()).is_err());
        assert!(reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        assert!(matches!(reopen().cancel_replica_recovery(None, mac.clone()).unwrap(), SyncReplicaRecoveryStep::Cancelled));
        assert!(mac.recovery_read().unwrap().is_none() && mac.pins.lock().unwrap().is_none());
        assert!(tabs(&reopen()).contains(&created) && dir.join("first").exists());
        return;
    }
    mac.refuse_credentials.store(true, SeqCst);
    let attempt = {
        let w = open(&path, mac.clone());
        let result = w.advance_replica_recovery(None, mac.clone());
        drop(w);
        result
    };
    assert!(attempt.is_err(), "{:?}", attempt.err());
    assert!(!mac.refuse_credentials.load(SeqCst));
    assert!(mac.installed.lock().unwrap().is_none());
    assert!(mac.recovery_read().unwrap().is_some());
    let reopened = open(&path, mac.clone());
    let reopened_step = reopened.advance_replica_recovery(None, mac.clone());
    assert!(matches!(&reopened_step, Ok(SyncReplicaRecoveryStep::NeedsApproval { .. })), "{:?}", reopened_step.err());
    let backup = dir.join("updated").display().to_string();
    reopened.initial_sync_backup(backup.clone()).unwrap();
    let saved = mac.recovery_read().unwrap().unwrap();
    let choices = serde_json::from_slice::<serde_json::Value>(&saved).unwrap()["choices"].as_str().unwrap().to_owned();
    let initial = reopened.preview_recovered_merge(backup.clone(), choices.clone(), mac.clone()).unwrap().unwrap();
    let installed = reopened.advance_replica_recovery(Some(SyncInitialApproval {
        backup,
        choices,
        approval: initial.approval,
        creator: false,
    }), mac.clone());
    assert!(matches!(&installed, Ok(SyncReplicaRecoveryStep::Installed)), "{:?}", installed.err());
    let mut kb = mac.installed.lock().unwrap().clone().unwrap();
    let b = open(&path, mac.clone());
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    assert!(tabs(&a).contains(&other));
    assert_eq!(tabs(&a).iter().filter(|id| **id == created).count(), 1);
    assert!(tabs(&b).contains(&created));
    split_test::same_contents(&a, &b);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    assert_eq!(b.unseen_recovery_phrase(kb, mac.clone()).unwrap().is_some(), rotate);
}

#[test]
#[ignore]
fn finish_reopen_after_rewrite() { finish_reopen_after_rewrite_case(false, ApprovalDb::Corrupt); }

#[test]
#[ignore]
fn finish_rotate_reopen_after_rewrite() { finish_reopen_after_rewrite_case(true, ApprovalDb::Corrupt); }

#[test]
#[ignore]
fn restored_approval_on_previous_member() { finish_reopen_after_rewrite_case(false, ApprovalDb::PreviousMember); }

#[test]
#[ignore]
fn retired_approval_on_restored_member() { finish_reopen_after_rewrite_case(false, ApprovalDb::RetiredMember); }

#[test]
#[ignore]
fn cancel_removed_recovery_on_restored_member() { finish_reopen_after_rewrite_case(false, ApprovalDb::RemovedMember); }

#[test]
#[ignore]
fn cancel_removed_recovery_after_restoring_upload() { finish_reopen_after_rewrite_case(false, ApprovalDb::RemovedUpload); }

#[test]
#[ignore]
fn restored_approval_after_add() { finish_reopen_after_rewrite_case(false, ApprovalDb::Restored); }

#[test]
#[ignore]
fn restored_approval_after_rotation() { finish_reopen_after_rewrite_case(true, ApprovalDb::Restored); }

fn removed_after_corrupt(rotate: bool) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let lost = if rotate {
        let (old, other) = second(&dir, "old");
        let peer = admit(&a, &owner, &group, &old, &other, dir.join("bo").display().to_string());
        install(&peer, &other).unwrap();
        let lost = peer.1.device.keys.candidate().unwrap().id.to_vec();
        settle_copy(&a, &owner, &mut ka);
        vec![lost]
    } else {
        vec![]
    };
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    stage_recovery(&b, &mac, &current, dir.join("first").display().to_string(), lost).unwrap();
    drop(b);
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    if rotate {
        for _ in 0..40 {
            next().unwrap();
            if mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/switch") && r.3 == 200) {
                break;
            }
        }
    } else {
        assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
    }
    settle_copy(&a, &owner, &mut ka);
    let now = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let id = now.replica_devices().unwrap().into_iter().find(|d| !d.own).unwrap().id;
    remove_and_switch(&a, &owner, &now, &[sync_fixed(id).unwrap()]);
    settle_copy(&a, &owner, &mut ka);
    flip_rotation_record(&path, 0);
    let resumed = next();
    assert!(matches!(&resumed, Ok(SyncReplicaRecoveryStep::Review)), "{:?}", resumed.err());
    assert!(mac.recovery_read().unwrap().is_none());
    let w = open(&path, mac.clone());
    assert!(!w.can_cancel_replica_recovery(mac.clone()).unwrap());
    let phrase = preview_new_phrase(&w, &mac, &restore_replica_group(ka, owner).unwrap(), &dir.join("np").display().to_string());
    assert!(phrase.is_ok(), "{:?}", phrase.err());
    assert!(matches!(next(), Err(CoreError::Store { message, .. }) if message == "Missing recovery plan."));
}

#[test]
#[ignore]
fn removed_corrupt() { removed_after_corrupt(false); }

#[test]
#[ignore]
fn removed_rotate_corrupt() { removed_after_corrupt(true); }

#[test]
#[ignore]
fn lost_plan_corrupt() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    drop(b);
    let next = || open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    assert!(matches!(next().unwrap(), SyncReplicaRecoveryStep::Pending));
    let plan = mac.recovery_read().unwrap().unwrap();
    mac.recovery_clear(plan).unwrap();
    flip_rotation_record(&path, 0);
    settle_copy(&a, &owner, &mut ka);
    let now = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let id = now.replica_devices().unwrap().into_iter().find(|d| !d.own).unwrap().id;
    let stopped = stage_recovery(&open(&path, mac.clone()), &mac, &now, dir.join("again").display().to_string(), vec![]);
    assert!(matches!(&stopped, Err(CoreError::Store { message })
        if *message == format!("Earlier recovery joined {}", ararat_core::sync::transport::base64url(&id))), "{:?}", stopped.err());
    assert_eq!(restore_replica_group(ka.clone(), owner.clone()).unwrap().replica_devices().unwrap().len(), 2);
    stage_recovery(&open(&path, mac.clone()), &mac, &now, dir.join("remove").display().to_string(), vec![id.clone()]).unwrap();
    let mut installed = None;
    for _ in 0..40 {
        match next().unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let mut kb = installed.unwrap();
    let b = open(&path, mac.clone());
    for _ in 0..2 {
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
    }
    let current = restore_replica_group(ka, owner).unwrap();
    let devices = current.replica_devices().unwrap();
    assert_eq!(devices.len(), 2);
    assert!(!devices.iter().any(|d| d.id == id));
    assert_eq!(current.epoch_number(), 2);
}

#[test]
#[ignore]
fn late_corrupt() {
    let (_a, _owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let reopen = || open(&path, mac.clone());
    let resume = || reopen().advance_replica_recovery(None, mac.clone());
    stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), vec![]).unwrap();
    drop(b);
    mac.hold_switch.store(true, SeqCst);
    assert!(resume().is_err());
    let held = mac.held_switch.lock().unwrap().take().unwrap();
    let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/freeze")));
    assert!(stage_recovery(&reopen(), &mac, &group, dir.join("stop").display().to_string(), lost.clone()).is_err());
    mac.before.lock().unwrap().take();
    assert_eq!(mac.request(held).unwrap().status, 200);
    flip_rotation_record(&path, 0);
    let result = resume();
    assert!(matches!(&result, Ok(SyncReplicaRecoveryStep::NeedsApproval { not_removed, .. }) if *not_removed == lost), "{:?}", result.err());
    assert!(mac.installed.lock().unwrap().is_none());
    assert!(mac.recovery_read().unwrap().is_some());
}

#[test]
#[ignore]
fn expiry_flip() {
    let (_a, _owner, dir, group) = creator();
    let (b, mac) = second(&dir, "recover");
    let path = dir.join("recover.sqlite");
    let lost = vec![group.device.keys.candidate().unwrap().id.to_vec()];
    mac.lose_reply.lock().unwrap().replace("/freeze".into());
    assert!(stage_recovery(&b, &mac, &group, dir.join("first").display().to_string(), lost.clone()).is_err());
    drop(b);
    let record: Vec<u8> = rusqlite::Connection::open(&path).unwrap()
        .query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get(0))
        .unwrap();
    flip_rotation_record(&path, record.len() - 4);
    advance(1_900_000);
    advance(1_900_000);
    let resumed = open(&path, mac.clone()).advance_replica_recovery(None, mac.clone());
    assert!(matches!(&resumed, Ok(SyncReplicaRecoveryStep::Review)), "{:?}", resumed.err());
    stage_recovery(&open(&path, mac.clone()), &mac, &group, dir.join("again").display().to_string(), lost).unwrap();
    let mut installed = None;
    for _ in 0..40 {
        match open(&path, mac.clone()).advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                installed = mac.installed.lock().unwrap().clone();
                break;
            }
            _ => panic!("unexpected recovery step"),
        }
    }
    let kb = installed.unwrap();
    let devices = restore_replica_group(kb, mac).unwrap().replica_devices().unwrap();
    assert_eq!(devices.len(), 1);
}

fn damage_pin_value(pin: &[u8]) -> Value { ciborium::from_reader(pin).unwrap() }
fn damage_pin_bytes(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    ciborium::into_writer(value, &mut out).unwrap();
    out
}
fn damage_pin_field<'a>(value: &'a mut Value, name: &str) -> &'a mut Value {
    let Value::Array(items) = value else { panic!("pin not array") };
    let Value::Map(fields) = &mut items[1] else { panic!("pin not map") };
    &mut fields.iter_mut().find(|(k, _)| k.as_text() == Some(name)).unwrap().1
}
fn damage_pin_field_value(value: &Value, name: &str) -> Value {
    let mut copy = value.clone();
    damage_pin_field(&mut copy, name).clone()
}
fn damage_flip_byte(value: &mut Value, index: usize) {
    if let Value::Array(items) = value {
        let n = u64::try_from(items[index].as_integer().unwrap()).unwrap();
        items[index] = Value::Integer((n ^ 1).into());
    } else if let Value::Bytes(bytes) = value {
        bytes[index] ^= 1;
    } else {
        panic!("not mutable pin value");
    }
}

fn damage_urls(store: &WorkspaceStore, part: &str) -> (usize, usize) {
    let state = store.store.replica_local().unwrap();
    let ids: Vec<_> = state.items.iter().filter(|(_, i)| matches!(&i.kind,
        ararat_core::model::ItemKind::Tab { url, .. } if url.contains(part))).map(|(id, _)| id.clone()).collect();
    let live = ids.iter().filter(|id| !state.is_archived(id)).count();
    (live, ids.len() - live)
}

fn damage_join(b: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &SyncGroupAction, backup: String) -> Vec<u8> {
    damage_join_phrase(b, mac, group.recovery_phrase().unwrap(), backup)
}

fn damage_join_phrase(b: &Arc<WorkspaceStore>, mac: &Arc<Mac>, phrase: String, backup: String) -> Vec<u8> {
    b.initial_sync_backup(backup.clone()).unwrap();
    let action = start_replica_recovery(phrase, SyncDeployment {
        origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    }, mac.clone()).unwrap();
    let preview = |choices| action.preview(backup.clone(), choices, vec![], mac.clone()).unwrap().initial;
    let first = preview("{}".into());
    let choices = if first.readiness { "{}".into() } else { map_profile(&first) };
    let ready = preview(choices.clone());
    assert!(ready.readiness, "{}", ready.preview_json);
    action.confirm(b.clone(), SyncInitialApproval { backup, approval: ready.approval, choices, creator: false },
        SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: vec![] }, mac.clone()).unwrap();
    for _ in 0..10 {
        match b.advance_replica_recovery(None, mac.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => break,
            _ => panic!("unexpected recovery review"),
        }
    }
    mac.installed.lock().unwrap().clone().unwrap()
}

type DamagePeer = (Arc<WorkspaceStore>, Arc<Mac>, Arc<SyncGroupAction>, PathBuf, Vec<u8>, Vec<u8>, Vec<u8>);
fn damage_peer() -> DamagePeer {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    for url in ["https://peerdel.test", "https://owndel.test", "https://shared.test"] {
        a.create_tab("w".into(), url.into()).unwrap();
    }
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    let find = |s: &WorkspaceStore, part: &str| s.store.replica_local().unwrap().items.iter().find(|(_, i)| matches!(&i.kind,
        ararat_core::model::ItemKind::Tab { url, .. } if url.contains(part))).map(|(id, _)| id.clone()).unwrap();
    let id = find(&b, "owndel");
    b.archive_item("w".into(), id.clone()).unwrap();
    b.delete_archive_item("w".into(), id).unwrap();
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    let id = find(&a, "peerdel");
    a.archive_item("w".into(), id.clone()).unwrap();
    a.delete_archive_item("w".into(), id).unwrap();
    settle_copy(&a, &owner, &mut ka);
    assert_eq!(damage_urls(&b, "owndel"), (0, 0));
    let pin = other.pins.lock().unwrap().clone().unwrap();
    drop(b);
    (a, owner, group, dir, kb, ka, pin)
}

fn damage_open(dir: &std::path::Path, pin: Option<Vec<u8>>) -> (Arc<WorkspaceStore>, Arc<Mac>) {
    let mac = Arc::new(Mac::default());
    *mac.pins.lock().unwrap() = pin;
    (open(&dir.join("b.sqlite"), mac.clone()), mac)
}

fn damage_edit(dir: &std::path::Path, sql: &str, column: &str, flip: Option<usize>) {
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    if let Some(i) = flip {
        let mut raw: Vec<u8> = db.query_row(&format!("SELECT {column} FROM sync_replica WHERE slot=0"), [], |r| r.get(0)).unwrap();
        let at = i % raw.len();
        raw[at] ^= 1;
        db.execute(sql, [raw]).unwrap();
    } else {
        db.execute(sql, []).unwrap();
    }
}

fn damage_report(name: &str, a: &WorkspaceStore, b: &WorkspaceStore) {
    for part in ["unsent", "shared"] {
        assert_eq!(damage_urls(a, part), (1, 0), "{name}: a {part}");
        assert_eq!(damage_urls(b, part), (1, 0), "{name}: b {part}");
    }
}

fn damage_position(name: &str, damage: impl FnOnce(&std::path::Path, Vec<u8>) -> Vec<u8>, replace: bool) {
    let (a, owner, _, dir, mut kb, mut ka, pin) = damage_peer();
    let pin = damage(&dir, pin);
    let (b, mac) = damage_open(&dir, Some(pin));
    assert!(b.run_replica_sync(kb.clone(), mac.clone(), true, true).is_err(), "{name}");
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position), "{name}");
    let drop = b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).unwrap();
    assert_eq!(drop, replace, "{name}");
    if drop {
        *mac.pins.lock().unwrap() = None;
        assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None, "{name}");
        let review = b.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
        assert!(review.reset.is_none(), "{name}");
        kb = b.replace_replica_writer(kb, review, mac.clone()).unwrap();
    } else {
        assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None, "{name}");
    }
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert_eq!(restore_replica_group(ka, owner).unwrap().replica_devices().unwrap().len(), 2, "{name}");
    damage_report(name, &a, &b);
    assert_eq!(damage_urls(&a, "owndel"), (0, 0), "{name}");
    assert_eq!(damage_urls(&b, "peerdel"), (0, 0), "{name}");
}

fn damage_rejoin(name: &str, expected: SyncLocalDamage, keys: bool, damage: impl FnOnce(&std::path::Path, Vec<u8>) -> Vec<u8>, pair: bool) {
    let (a, owner, _, dir, kb, mut ka, pin) = damage_peer();
    let pin = damage(&dir, pin);
    let (b, mac) = damage_open(&dir, Some(pin));
    let credential = keys.then(|| kb.clone());
    assert_eq!(b.replica_damage(credential.clone()).unwrap(), Some(expected), "{name}");
    assert_eq!(b.replica_damage(None).unwrap(), Some(expected), "{name}");
    if expected != SyncLocalDamage::Position && credential.is_some() {
        assert!(b.repair_replica(credential, expected).is_err(), "{name} key first");
        assert!(mac.pins.lock().unwrap().is_some(), "{name}");
    }
    drop(b);
    let (b, mac) = damage_open(&dir, mac.pins.lock().unwrap().clone());
    assert_eq!(b.replica_damage(None).unwrap(), Some(expected), "{name} after key");
    assert!(b.repair_replica(None, expected).unwrap(), "{name}");
    assert!(mac.pins.lock().unwrap().is_some(), "{name}");
    drop(b);
    let (b, mac) = damage_open(&dir, mac.pins.lock().unwrap().clone());
    assert_eq!(b.replica_damage(None).unwrap(), Some(expected), "{name} after db");
    assert!(b.repair_replica(None, expected).unwrap(), "{name} retry");
    *mac.pins.lock().unwrap() = None;
    assert_eq!(b.replica_damage(None).unwrap(), None, "{name}");
    assert_eq!(b.replica_active(), expected == SyncLocalDamage::Membership, "{name}");
    assert_eq!(b.missing_key_writer().unwrap().is_some(), expected == SyncLocalDamage::Membership, "{name}");
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let mut kb = if pair {
        let joined = admit(&a, &owner, &current, &b, &mac, dir.join("again").display().to_string());
        install(&joined, &mac).unwrap();
        joined.1.credential_bytes().unwrap()
    } else {
        damage_join(&b, &mac, &current, dir.join("again").display().to_string())
    };
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert_eq!(restore_replica_group(ka, owner).unwrap().replica_devices().unwrap().len(), 3, "{name}");
    damage_report(name, &a, &b);
}

#[test]
#[ignore]
fn damage_position_pin_header() {
    damage_position("pin header", |_, mut p| { p[0] ^= 1; p }, true);
}

#[test]
#[ignore]
fn damage_position_pin_members() {
    damage_position("pin members", |_, p| {
        let mut value = damage_pin_value(&p);
        let Value::Array(members) = damage_pin_field(&mut value, "members") else { panic!() };
        let Value::Array(member) = &mut members[0] else { panic!() };
        damage_flip_byte(&mut member[0], 0);
        damage_pin_bytes(&value)
    }, true);
}

#[test]
#[ignore]
fn damage_position_anchor_column() {
    damage_position("anchor", |d, p| { damage_edit(d, "UPDATE sync_replica SET anchor=?1", "anchor", Some(9)); p }, false);
}

#[test]
#[ignore]
fn damage_position_members_after_removal_uses_phrase() {
    let (a, owner, _, dir, kb, mut ka, pin) = damage_peer();
    let mut value = damage_pin_value(&pin);
    let Value::Array(members) = damage_pin_field(&mut value, "members") else { panic!() };
    let Value::Array(member) = &mut members[0] else { panic!() };
    damage_flip_byte(&mut member[0], 0);
    let device = sync_fixed(sync_credential_device(kb.clone()).unwrap()).unwrap();
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    remove_and_switch(&a, &owner, &current, &[device]);
    settle_copy(&a, &owner, &mut ka);
    let (b, mac) = damage_open(&dir, Some(damage_pin_bytes(&value)));
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position));
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).unwrap());
    *mac.pins.lock().unwrap() = None;
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    assert!(b.review_replica_replacement(kb.clone(), mac.clone()).is_err());
    assert!(b.replica_retired().unwrap());
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let mut kb = damage_join(&b, &mac, &current, dir.join("again").display().to_string());
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert_eq!(restore_replica_group(ka, owner).unwrap().replica_devices().unwrap().len(), 2);
    damage_report("removed", &a, &b);
}

#[test]
#[ignore]
fn damage_old_pin_below_floor() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &owner, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    let old = other.pins.lock().unwrap().clone().unwrap();
    a.create_tab("w".into(), "https://later.test".into()).unwrap();
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &other, &mut kb);
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    collect_through_head(&owner, &current, || {
        settle_copy(&a, &owner, &mut ka);
        settle_copy(&b, &other, &mut kb);
    });
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    drop(b);
    let (b, mac) = damage_open(&dir, Some(old));
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position));
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).unwrap());
    *mac.pins.lock().unwrap() = None;
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    let review = b.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    assert!(review.reset.is_none());
    let mut kb = b.replace_replica_writer(kb, review, mac.clone()).unwrap();
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    assert_eq!(damage_urls(&a, "unsent"), (1, 0));
    assert_eq!(damage_urls(&b, "unsent"), (1, 0));
}

#[test]
#[ignore]
fn damage_membership_keys_missing_phrase() {
    damage_rejoin("keys phrase", SyncLocalDamage::Membership, false, |_, p| p, false);
}

#[test]
#[ignore]
fn damage_membership_keys_missing_pair() {
    damage_rejoin("keys pair", SyncLocalDamage::Membership, false, |_, p| p, true);
}

#[test]
#[ignore]
fn damage_membership_outbox_corrupt() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    damage_edit(&dir, "UPDATE sync_outbox SET intent=X'00' WHERE ordinal=(SELECT max(ordinal) FROM sync_outbox WHERE status='state')", "", None);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Membership).is_err());
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).unwrap());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
    *mac.pins.lock().unwrap() = None;
    assert_eq!(b.replica_damage(None).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).unwrap());
    assert!(b.missing_key_writer().unwrap().is_some());
}

#[test]
#[ignore]
fn damage_state_image_phrase() {
    damage_rejoin("image phrase", SyncLocalDamage::State, true,
        |d, p| { damage_edit(d, "UPDATE sync_replica SET image=?1", "image", Some(0)); p }, false);
}

#[test]
#[ignore]
fn damage_state_image_pair() {
    damage_rejoin("image pair", SyncLocalDamage::State, true,
        |d, p| { damage_edit(d, "UPDATE sync_replica SET image=?1", "image", Some(0)); p }, true);
}

#[test]
#[ignore]
fn damage_state_row_missing() {
    damage_rejoin("row missing", SyncLocalDamage::State, true,
        |d, p| {
            let db = rusqlite::Connection::open(d.join("b.sqlite")).unwrap();
            let rows: i64 = db.query_row("SELECT count(*) FROM sync_rows", [], |r| r.get(0)).unwrap();
            assert!(rows > 0);
            db.execute("DELETE FROM sync_replica", []).unwrap();
            p
        }, false);
}

#[test]
#[ignore]
fn damage_state_journal_row() {
    damage_rejoin("journal row", SyncLocalDamage::State, true,
        |d, p| { damage_edit(d, "DELETE FROM sync_rows WHERE k=(SELECT max(k) FROM sync_rows)", "", None); p }, false);
}

fn damage_unexamined_field(field: &str) {
    let (a, owner, _, dir, mut kb, mut ka, pin) = damage_peer();
    let broken = if field == "attempt" {
        let mut broken = pin.clone();
        *broken.last_mut().unwrap() ^= 1;
        broken
    } else {
        let mut value = damage_pin_value(&pin);
        match field {
            "digest" => {
                let Value::Array(items) = &mut value else { panic!() };
                damage_flip_byte(&mut items[0], 0);
            }
            "generation" => {
                let value = damage_pin_field(&mut value, "generation");
                let n = u64::try_from(value.as_integer().unwrap()).unwrap();
                *value = Value::Integer((n ^ 1).into());
            }
            name => damage_flip_byte(damage_pin_field(&mut value, name), 0),
        }
        damage_pin_bytes(&value)
    };
    let (b, mac) = damage_open(&dir, Some(broken));
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None, "{field}");
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).is_err(), "{field}");
    let review = b.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    assert!(review.reset.is_none(), "{field}");
    kb = b.replace_replica_writer(kb, review, mac.clone()).unwrap();
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert_eq!(restore_replica_group(ka, owner).unwrap().replica_devices().unwrap().len(), 2, "{field}");
    damage_report(field, &a, &b);
}

#[test]
#[ignore]
fn damage_pin_attempt_replaces() { damage_unexamined_field("attempt"); }

#[test]
#[ignore]
fn damage_pin_digest_replaces() { damage_unexamined_field("digest"); }

#[test]
#[ignore]
fn damage_pin_generation_replaces() { damage_unexamined_field("generation"); }

#[test]
#[ignore]
fn damage_pin_directory_replaces() { damage_unexamined_field("directory"); }

#[test]
#[ignore]
fn damage_pin_deletion_hash_replaces() { damage_unexamined_field("deletion_hash"); }

#[test]
#[ignore]
fn damage_healthy_and_old_db() {
    let (_a, _owner, _, dir, mut kb, _ka, pin) = damage_peer();
    let (b, _) = damage_open(&dir, None);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::State).is_err());
    drop(b);
    let mac = Arc::new(Mac::default());
    *mac.pins.lock().unwrap() = Some(pin.clone());
    let b = open(&dir.join("b.sqlite"), mac.clone());
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    let backup = dir.join("damage-old.sqlite");
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [backup.to_str().unwrap()]).unwrap();
    settle_copy(&b, &mac, &mut kb);
    let current = mac.pins.lock().unwrap().clone().unwrap();
    assert_ne!(current, pin);
    drop(b);
    let restored = open(&backup, mac.clone());
    assert_eq!(restored.replica_damage(Some(kb.clone())).unwrap(), None);
    assert!(restored.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).is_err());
}

#[test]
#[ignore]
fn damage_repair_refuses_when_healthy() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    for approved in [SyncLocalDamage::Position, SyncLocalDamage::Membership, SyncLocalDamage::State] {
        assert!(b.repair_replica(Some(kb.clone()), approved).is_err());
    }
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
    drop(b);
    let mut broken = pin.clone();
    broken[0] ^= 1;
    let (b, mac) = damage_open(&dir, Some(broken));
    assert_eq!(b.replica_damage(None).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(None, SyncLocalDamage::Position).is_err());
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position));
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Membership).is_err());
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position));
    *mac.pins.lock().unwrap() = Some(pin.clone());
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).is_err());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
}

#[test]
#[ignore]
fn damage_interrupted_save_is_healthy() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin));
    mac.refuse_pin.store(true, SeqCst);
    assert!(b.run_replica_sync(kb.clone(), mac.clone(), true, true).is_err());
    drop(b);
    let (b, mac) = damage_open(&dir, mac.pins.lock().unwrap().clone());
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    let slot: i64 = db.query_row("SELECT max(slot) FROM sync_replica", [], |r| r.get(0)).unwrap();
    assert_eq!(slot, 1);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
    drop(db);
    mac.refuse_pin.store(false, SeqCst);
    b.run_replica_sync(kb.clone(), mac.clone(), true, true).unwrap();
    b.create_tab("w".into(), "https://second.test".into()).unwrap();
    b.store.flush().unwrap();
    advance(61_000);
    mac.interrupt_pin.store(true, SeqCst);
    assert!(b.run_replica_sync(kb.clone(), mac.clone(), true, true).is_err());
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    let slot: i64 = db.query_row("SELECT max(slot) FROM sync_replica", [], |r| r.get(0)).unwrap();
    assert_eq!(slot, 1);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
}

#[test]
#[ignore]
fn damage_fuzz_pin_bytes() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    let mut silent = 0;
    for i in 0..pin.len() {
        let mut bad = pin.clone();
        bad[i] ^= 1;
        *mac.pins.lock().unwrap() = Some(bad);
        match b.replica_damage(Some(kb.clone())).unwrap() {
            Some(SyncLocalDamage::Position) => (),
            None => silent += 1,
            other => panic!("pin byte {i}: {other:?}"),
        }
    }
    assert!(silent > 0);
    *mac.pins.lock().unwrap() = Some(pin);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
}

#[test]
#[ignore]
fn damage_locked_keychain_is_error() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    mac.lock_pin.store(true, SeqCst);
    assert!(b.replica_damage(Some(kb.clone())).is_err());
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).is_err());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
    mac.lock_pin.store(false, SeqCst);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None);
}

fn damage_forged(kind: &'static str) {
    let (a, owner, _, dir, mut kb, mut ka, pin) = damage_peer();
    let mac = Arc::new(Mac::default());
    *mac.pins.lock().unwrap() = Some(pin);
    let b = open(&dir.join("b.sqlite"), mac.clone());
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    b.create_tab("w".into(), "https://forged-unsent.test".into()).unwrap();
    b.store.flush().unwrap();
    let edits = b.replica_pending().unwrap().edits;
    assert!(edits > 0, "{kind}");
    let pinned = mac.pins.lock().unwrap().clone();
    match kind {
        "roster" => {
            let _ = b.schedule_replica(kb.clone(), mac.clone(), false).unwrap();
            *mac.old_relay.lock().unwrap() = Some(("page", 401));
            *mac.forge.lock().unwrap() = Some("roster");
            let result = b.run_replica_sync(kb.clone(), mac.clone(), true, false);
            mac.old_relay.lock().unwrap().take();
            assert!(result.is_err(), "{kind}: {:?}", result.err());
        }
        "batch" => {
            a.create_tab("w".into(), "https://forged-remote.test".into()).unwrap();
            settle_copy(&a, &owner, &mut ka);
            *mac.forge.lock().unwrap() = Some("batch");
            let result = b.run_replica_sync(kb.clone(), mac.clone(), true, true);
            assert!(result.is_err(), "{kind}: {:?}", result.err());
        }
        _ => {
            let _ = b.schedule_replica(kb.clone(), mac.clone(), false).unwrap();
            *mac.forge.lock().unwrap() = Some("ack");
            let _ = b.run_replica_sync(kb.clone(), mac.clone(), true, false);
        }
    }
    assert!(mac.forge.lock().unwrap().is_none(), "{kind}");
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), None, "{kind}");
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).is_err(), "{kind}");
    if kind != "ack" {
        assert!(mac.pins.lock().unwrap().as_ref() == pinned.as_ref(), "{kind}");
    } else {
        let now = mac.pins.lock().unwrap().clone();
        let (Some(old), Some(new)) = (pinned.as_ref(), now.as_ref()) else { panic!("{kind}") };
        let (mut old, mut new) = (damage_pin_value(old), damage_pin_value(new));
        for name in ["local", "signed", "members", "directory", "deletion_hash"] {
            assert_eq!(
                damage_pin_field_value(&old, name), damage_pin_field_value(&new, name), "{kind} {name}"
            );
        }
        let (Value::Array(old_items), Value::Array(new_items)) = (&mut old, &mut new) else { panic!() };
        assert_eq!(old_items[2], new_items[2], "{kind} attempt");
    }
    assert_eq!(b.replica_pending().unwrap().edits, edits, "{kind}");
}

#[test]
#[ignore]
fn damage_forged_roster() { damage_forged("roster"); }

#[test]
#[ignore]
fn damage_forged_batch() { damage_forged("batch"); }

#[test]
#[ignore]
fn damage_forged_ack() { damage_forged("ack"); }

fn damage_outbox(pair: bool) {
    let (a, owner, _, dir, kb, mut ka, pin) = damage_peer();
    damage_edit(&dir, "UPDATE sync_outbox SET intent=X'00' WHERE ordinal=(SELECT max(ordinal) FROM sync_outbox WHERE status='state')", "", None);
    let (b, mac) = damage_open(&dir, Some(pin));
    assert!(b.run_replica_sync(kb.clone(), mac.clone(), true, true).is_err());
    assert_eq!(b.replica_damage(Some(kb)).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).unwrap());
    *mac.pins.lock().unwrap() = None;
    assert!(b.missing_key_writer().unwrap().is_some());
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let mut kb = if pair {
        let joined = admit(&a, &owner, &current, &b, &mac, dir.join("again").display().to_string());
        assert!(b.replica_retired().unwrap());
        install(&joined, &mac).unwrap();
        joined.1.credential_bytes().unwrap()
    } else {
        damage_join(&b, &mac, &current, dir.join("again").display().to_string())
    };
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    assert_eq!(b.replica_damage(Some(kb)).unwrap(), None);
    damage_report("outbox", &a, &b);
}

#[test]
#[ignore]
fn damage_outbox_resumes_with_phrase() { damage_outbox(false); }

#[test]
#[ignore]
fn damage_outbox_resumes_with_pairing() { damage_outbox(true); }

#[test]
#[ignore]
fn damage_unreadable_credentials_count_as_missing() {
    let (_a, _owner, _, dir, _kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    let garbage = Some(vec![0]);
    assert_eq!(b.replica_damage(garbage.clone()).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(garbage.clone(), SyncLocalDamage::Membership).is_err());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
    let mut broken = pin;
    broken[0] ^= 1;
    *mac.pins.lock().unwrap() = Some(broken);
    assert_eq!(b.replica_damage(garbage).unwrap(), Some(SyncLocalDamage::Membership));
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).unwrap());
}

#[test]
#[ignore]
fn damage_position_other_members_key() {
    let (a, owner, _, dir, mut kb, mut ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin));
    settle_copy(&b, &mac, &mut kb);
    let pin = mac.pins.lock().unwrap().clone().unwrap();
    let local = sync_credential_device(kb.clone()).unwrap();
    let mut value = damage_pin_value(&pin);
    let Value::Array(members) = damage_pin_field(&mut value, "members") else { panic!() };
    let other = members.iter_mut().find_map(|member| {
        let Value::Array(member) = member else { panic!() };
        let key: Vec<u8> = member[0].as_array().unwrap().iter()
            .map(|n| u8::try_from(n.as_integer().unwrap()).unwrap()).collect();
        (ararat_core::sync::crypto::digest(&key).to_vec() != local).then_some(member)
    }).unwrap();
    damage_flip_byte(&mut other[0], 0);
    *mac.pins.lock().unwrap() = Some(damage_pin_bytes(&value));
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Position));
    assert!(b.repair_replica(Some(kb.clone()), SyncLocalDamage::Position).unwrap());
    *mac.pins.lock().unwrap() = None;
    let review = b.review_replica_replacement(kb.clone(), mac.clone()).unwrap();
    assert!(review.reset.is_none());
    let mut kb = b.replace_replica_writer(kb, review, mac.clone()).unwrap();
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    damage_report("other member", &a, &b);
}

#[test]
#[ignore]
fn damage_position_foreign_group_pin() {
    damage_position("foreign group", |d, _| {
        let mac = Arc::new(Mac::default());
        WorkspaceStore::open_replica_fixture(d.join("foreign.sqlite").display().to_string(), mac.clone()).unwrap();
        mac.pins.lock().unwrap().clone().unwrap()
    }, true);
}

#[test]
#[ignore]
fn damage_pin_with_another_devices_keys_is_membership() {
    let (_a, _owner, _, dir, kb, ka, mut pin) = damage_peer();
    pin[0] ^= 1;
    let (b, _mac) = damage_open(&dir, Some(pin));
    assert_eq!(b.replica_damage(Some(ka)).unwrap(), Some(SyncLocalDamage::Membership));
    assert_eq!(b.replica_damage(Some(kb)).unwrap(), Some(SyncLocalDamage::Position));
}

#[test]
#[ignore]
fn damage_anchor_without_pin_is_membership() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    damage_edit(&dir, "UPDATE sync_replica SET anchor=?1", "anchor", Some(9));
    let (b, mac) = damage_open(&dir, None);
    assert_eq!(b.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::Membership));
    *mac.pins.lock().unwrap() = Some(pin);
    assert_eq!(b.replica_damage(Some(kb)).unwrap(), Some(SyncLocalDamage::Position));
}

#[test]
#[ignore]
fn damage_rows_read_failure_is_error() {
    use std::io::{Seek, SeekFrom, Write};
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    let root: i64 = db.query_row("SELECT rootpage FROM sqlite_master WHERE name='sync_rows'", [], |r| r.get(0)).unwrap();
    let size: i64 = db.query_row("PRAGMA page_size", [], |r| r.get(0)).unwrap();
    drop(db);
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    let mut file = std::fs::OpenOptions::new().write(true).open(dir.join("b.sqlite")).unwrap();
    file.seek(SeekFrom::Start(((root - 1) * size) as u64)).unwrap();
    file.write_all(&vec![0xff; size as usize]).unwrap();
    drop(file);
    assert!(b.replica_damage(Some(kb)).is_err());
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).is_err());
    assert!(b.repair_replica(None, SyncLocalDamage::State).is_err());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
}

#[test]
#[ignore]
fn damage_outbox_read_failure_is_error() {
    let (_a, _owner, _, dir, kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin.clone()));
    damage_edit(&dir, "ALTER TABLE sync_outbox RENAME COLUMN intent TO unreadable", "", None);
    assert!(b.replica_damage(Some(kb)).is_err());
    assert!(b.repair_replica(None, SyncLocalDamage::Membership).is_err());
    assert_eq!(mac.pins.lock().unwrap().as_ref(), Some(&pin));
}

#[test]
#[ignore]
fn damage_copy_of_interrupted_save_is_state() {
    let (_a, _owner, _, dir, mut kb, _ka, pin) = damage_peer();
    let (b, mac) = damage_open(&dir, Some(pin));
    mac.refuse_pin.store(true, SeqCst);
    assert!(b.run_replica_sync(kb.clone(), mac.clone(), true, true).is_err());
    let old = dir.join("old");
    std::fs::create_dir(&old).unwrap();
    rusqlite::Connection::open(dir.join("b.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [old.join("b.sqlite").to_str().unwrap()]).unwrap();
    mac.refuse_pin.store(false, SeqCst);
    settle_copy(&b, &mac, &mut kb);
    drop(b);
    for pin in [mac.pins.lock().unwrap().clone(), None] {
        let (copy, _) = damage_open(&old, pin);
        assert_eq!(copy.replica_damage(Some(kb.clone())).unwrap(), Some(SyncLocalDamage::State));
    }
}

#[test]
#[ignore]
fn damage_only_mac_returns_with_its_saved_phrase() {
    let (a, owner, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    a.create_tab("w".into(), "https://shared.test".into()).unwrap();
    settle_copy(&a, &owner, &mut keys);
    let id = group.epoch.group();
    let pin = owner.pins.lock().unwrap().clone();
    drop((a, group));
    let lost = dir.join("lost");
    std::fs::create_dir(&lost).unwrap();
    let (b, mac) = damage_open(&lost, pin);
    b.register_regular_profiles(vec!["Default".into()]).unwrap();
    b.create_space("w".into(), "Fresh".into(), "fresh".into()).unwrap();
    b.create_tab("w".into(), "https://unsent.test".into()).unwrap();
    assert_eq!(b.replica_damage(Some(keys.clone())).unwrap(), Some(SyncLocalDamage::State));
    assert!(sync_saved_phrase(keys[1..].to_vec()).is_err());
    let phrase = sync_saved_phrase(keys).unwrap();
    assert!(b.repair_replica(None, SyncLocalDamage::State).unwrap());
    *mac.pins.lock().unwrap() = None;
    let mut keys = damage_join_phrase(&b, &mac, phrase, dir.join("again").display().to_string());
    settle_copy(&b, &mac, &mut keys);
    let joined = restore_replica_group(keys.clone(), mac.clone()).unwrap();
    assert!(joined.epoch.group() == id);
    assert_eq!(joined.replica_devices().unwrap().len(), 2);
    assert_eq!(b.replica_damage(Some(keys)).unwrap(), None);
    assert_eq!(damage_urls(&b, "shared"), (1, 0));
    assert_eq!(damage_urls(&b, "unsent"), (1, 0));
}

#[path = "replacement_test.rs"]
mod replacement_test;

#[path = "floor_test.rs"]
mod floor_test;

#[path = "long_absence_test.rs"]
mod long_absence_test;

#[test]
#[ignore]
fn archive_open_cost() {
    let stores = [2000, 10000].map(|n| {
        let (a, mac, dir) = populated_workspace(n);
        a.clear_today("w".into(), "home".into()).unwrap();
        let local = a.store.replica_local().unwrap();
        ararat_core::sync::replica::install_archive_fixture(&a.store, &local).unwrap();
        let ids = a.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(ids.len(), n);
        (a, mac, dir, ids)
    });
    for i in 0..5 {
        for (a, _, _, ids) in &stores {
            let id = ids[i].id.clone();
            let t = std::time::Instant::now();
            a.store.with_replica(|_| Ok(())).unwrap();
            let open = t.elapsed();
            let t = std::time::Instant::now();
            a.delete_archive_row("w".into(), id.clone()).unwrap();
            let delete = t.elapsed();
            assert!(a.store.waiting_clear().contains(&id));
            eprintln!("sample {} {} {}", ids.len(), open.as_micros(), delete.as_micros());
        }
    }
}

#[test]
#[ignore]
fn new_group_without_keys() { restart_group("missing"); }

#[test]
#[ignore]
fn new_group_before_phrase_change() { restart_group("before"); }

#[test]
#[ignore]
fn new_group_during_phrase_change() { restart_group("during"); }

#[test]
#[ignore]
fn new_group_after_removal() { restart_group("removed"); }

#[test]
#[ignore]
fn new_group_after_replacement() { restart_group("replaced"); }

fn restart_group(case: &str) {
    let (owner, first, dir, old) = creator();
    let mut keys = old.credential_bytes().unwrap();
    let mut deployment = old.deployment();
    deployment.generation = vec![44; 16];
    let backup = |name: &str| dir.join(name).display().to_string();
    assert!(owner.prepare_new_group(deployment.clone(), Some(keys.clone()), backup("active"), None, None).is_err());
    let path = dir.join("copy.sqlite");
    let (a, mac, previous, path) = if case == "replaced" {
        owner.initial_sync_backup(path.display().to_string()).unwrap();
        let copy = Arc::new(Mac::default());
        let restored = open(&path, copy.clone());
        let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
        restored.replace_replica_writer(keys.clone(), review, copy).unwrap();
        advance(61_000);
        assert!(owner.run_replica_sync(keys.clone(), first.clone(), true, true).is_err());
        assert!(owner.replica_retired().unwrap());
        (owner, first, Some(keys), dir.join("a.sqlite"))
    } else if case == "removed" {
        let (b, other) = second(&dir, "b");
        let peer = admit(&owner, &first, &old, &b, &other, backup("before-b"));
        install(&peer, &other).unwrap();
        split_test::drain(&b, &other, &peer.1);
        split_test::drain(&owner, &first, &old);
        remove_and_switch(&owner, &first, &old, &[peer.1.device.keys.candidate().unwrap().id]);
        let credentials = peer.1.credential_bytes().unwrap();
        assert!(peer.0.run_replica_sync(credentials.clone(), other.clone(), true, true).is_err());
        assert!(peer.0.replica_retired().unwrap());
        (peer.0, other, Some(credentials), dir.join("b.sqlite"))
    } else {
        if case != "during" { owner.initial_sync_backup(path.display().to_string()).unwrap(); }
        let mac = Arc::new(Mac::default());
        if case != "missing" {
            remove_and_switch(&owner, &first, &old, &[]);
            advance(61_000);
            let step = owner.run_replica_sync(keys.clone(), first.clone(), true, true).unwrap();
            let SyncReplicaProgress::Rotated { credentials } = step.progress else { panic!() };
            keys = credentials;
            if case == "during" { owner.initial_sync_backup(path.display().to_string()).unwrap(); }
            owner.create_tab("w".into(), "https://later.test".into()).unwrap();
            settle_copy(&owner, &first, &mut keys);
            *mac.pins.lock().unwrap() = first.pins.lock().unwrap().clone();
        }
        (open(&path, mac.clone()), mac, (case != "missing").then_some(keys), path)
    };
    a.create_folder("w".into(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.create_tab("w".into(), "https://unsent.test/".into()).unwrap();
    if matches!(case, "before" | "during") {
        let (device, epoch) = session::previous_writer(previous.clone(), &deployment).unwrap().unwrap();
        assert!(a.store.is_phrase_copy(device, epoch).unwrap());
    }
    let archived_id = archived(&a, "https://archived.test/");
    a.set_new_tab_row_shown("w".into(), false).unwrap();
    let shortcut = a.key_bindings().into_iter().find(|k| k.key.is_some()).unwrap();
    a.set_key_binding(shortcut.command, None).unwrap();
    a.add_rule("w".into(), crate::Rule {
        id: "probe".into(),
        conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: "probe.test".into() }],
        destination: crate::Destination::Space(crate::SpaceTarget::Space("home".into())),
        profile: crate::Profile::Default,
    }).unwrap();
    let before = a.store.replica_local().unwrap();
    let pending = a.replica_pending().unwrap().edits;
    assert!(pending > 0);
    assert!(a.prepare_new_group(old.deployment(), previous.clone(), backup("stale"), None, None).is_err());
    let g = a.prepare_new_group(deployment.clone(), previous.clone(), backup("new"), None, None).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    assert!(g.approve_new_group(deployment.clone(), vec![]).is_err());
    let staged = g.approve_new_group(deployment.clone(), proof.clone()).unwrap();
    assert!(g.start_new_group(a.clone(), previous.clone(), deployment.clone(), proof.clone(), mac.clone()).is_err());
    assert_eq!(a.replica_pending().unwrap().edits, pending);
    NEW_GENERATION.store(true, SeqCst);
    advance(61_000);
    mac.lose_reply.lock().unwrap().replace("/v2/groups".into());
    mac.deny_bootstrap.store(403, SeqCst);
    assert!(g.start_new_group(a.clone(), previous.clone(), deployment.clone(), proof.clone(), mac.clone()).is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    assert!(!a.finish_new_group(staged.credentials.clone()).unwrap());
    assert_eq!(a.replica_pending().unwrap().edits, pending);
    mac.deny_bootstrap.store(0, SeqCst);
    drop((a, g));
    let a = open(&path, mac.clone());
    a.create_tab("w".into(), "https://retry.test/".into()).unwrap();
    let current = a.store.replica_local().unwrap();
    let retry = a.prepare_new_group(deployment.clone(), previous.clone(), backup("retry"),
        Some(staged.credentials.clone()), Some(staged.creation)).unwrap();
    assert_ne!(retry.genesis.request.group, old.epoch.group());
    assert!(retry.genesis.secrets.recovery.as_ref() != old.secrets.recovery.as_ref());
    assert!(retry.genesis.secrets.content.as_ref() != old.secrets.content.as_ref());
    assert_ne!(retry.genesis.keys.candidate().unwrap().id, old.device.keys.candidate().unwrap().id);
    mac.refuse_pin.store(case == "missing", SeqCst);
    mac.interrupt_pin.store(case == "removed", SeqCst);
    let result = retry.start_new_group(a.clone(), previous, deployment, proof, mac.clone());
    if matches!(case, "missing" | "removed") { assert!(result.is_err()); } else { result.unwrap(); }
    mac.refuse_pin.store(false, SeqCst);
    drop(a);
    let a = open(&path, mac.clone());
    let mut credentials = staged.credentials;
    assert!(a.finish_new_group(credentials.clone()).unwrap());
    let project = ararat_core::sync::records::project;
    assert!(project(&current).unwrap() == project(&a.store.replica_local().unwrap()).unwrap());
    assert!(before.is_archived(&archived_id));
    settle_copy(&a, &mac, &mut credentials);
    let group = restore_replica_group(credentials.clone(), mac.clone()).unwrap();
    let (b, second_mac) = second(&dir, "fresh");
    let admitted = admit(&a, &mac, &group, &b, &second_mac, backup("pair-new"));
    install(&admitted, &second_mac).unwrap();
    let mut paired = admitted.1.credential_bytes().unwrap();
    settle_copy(&b, &second_mac, &mut paired);
    settle_copy(&a, &mac, &mut credentials);
    assert!(b.store.replica_local().unwrap().is_archived(&archived_id));
    assert!(current.items.keys().all(|id| b.store.replica_local().unwrap().items.contains_key(id)));
    split_test::same_contents(&a, &b);
    NEW_GENERATION.store(false, SeqCst);
}

#[test]
fn approved_new_group_survives_an_interrupted_install() {
    use ararat_core::sync::crypto::digest;
    let dir = test_folder::create();
    let path = |name: &str| dir.join(name).display().to_string();
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path("local"), mac.clone()).unwrap();
    store.register_regular_profiles(vec!["Default".into()]).unwrap();
    store.create_space("main".into(), "Home".into(), "home".into()).unwrap();
    store.create_tab("main".into(), "https://offline.test/".into()).unwrap();
    let generation = [44; 16];
    let deployment = SyncDeployment {
        origin: "https://relay.test".into(), generation: generation.to_vec(), operator: public_key(&OPERATOR).to_vec(),
    };
    assert!(store.prepare_new_group(deployment.clone(), None, path("repair"), None, None).is_err());
    mac.pins.lock().unwrap().take();
    let g = store.prepare_new_group(deployment.clone(), None, path("before"), None, None).unwrap();
    let proof = encode(&array([g.genesis.request.value(), bytes(g.genesis.request.sign(&OPERATOR))]));
    assert!(g.approve_new_group(deployment.clone(), vec![]).is_err());
    let staged = g.approve_new_group(deployment.clone(), proof.clone()).unwrap();
    let pending = store.replica_pending().unwrap().edits;
    assert!(pending > 0);
    *mac.reply.lock().unwrap() = Some(Box::new(|_| (503, Value::Null)));
    assert!(g.start_new_group(store.clone(), None, deployment.clone(), proof.clone(), mac.clone()).is_err());
    assert_eq!(store.replica_pending().unwrap().edits, pending);
    assert!(!store.finish_new_group(staged.credentials.clone()).unwrap());
    let retry = store.prepare_new_group(deployment.clone(), None, path("after"),
        Some(staged.credentials.clone()), Some(staged.creation)).unwrap();
    assert!(retry.provision_request() == g.provision_request());
    let base = g.genesis.epoch().unwrap().base();
    let ack = array([bytes(g.genesis.request.group), bytes(digest(&g.genesis.roster))]);
    let head = Arc::new(Mutex::new(Value::Null));
    *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
        if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_000_000), bytes(generation)])) }
        if q.url.ends_with("/v2/groups") {
            *head.lock().unwrap() = decode(&q.body, LOG_LIMIT).unwrap().as_array().unwrap()[1].clone();
            return (200, ack.clone());
        }
        assert!(q.url.ends_with("/page"));
        let cursor = array([bytes(base), uint(1), uint(1), bytes([255; 32])]);
        (200, array([head.lock().unwrap().clone(), array([]), array([]), cursor, Value::Bool(true), Value::Null]))
    }));
    mac.refuse_pin.store(true, SeqCst);
    assert!(retry.start_new_group(store.clone(), None, deployment, proof, mac.clone()).is_err());
    let before = tabs(&store);
    drop(store);
    mac.refuse_pin.store(false, SeqCst);
    let store = open(&dir.join("local"), mac);
    assert!(store.finish_new_group(staged.credentials).unwrap());
    assert_eq!(tabs(&store), before);
    assert!(store.replica_pending().unwrap().edits > 0);
}

#[test]
#[ignore]
fn a_copy_that_can_match_the_group_cannot_start_a_new_one() {
    let (a, mac, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    let path = dir.join("copy.sqlite");
    a.initial_sync_backup(path.display().to_string()).unwrap();
    remove_and_switch(&a, &mac, &group, &[]);
    advance(61_000);
    let step = a.run_replica_sync(keys.clone(), mac.clone(), true, true).unwrap();
    let SyncReplicaProgress::Rotated { credentials } = step.progress else { panic!("rotation was not installed") };
    keys = credentials;
    a.create_tab("w".into(), "https://later.test".into()).unwrap();
    settle_copy(&a, &mac, &mut keys);
    let current = restore_replica_group(keys.clone(), mac.clone()).unwrap();
    collect_through_head(&mac, &current, || settle_copy(&a, &mac, &mut keys));
    let copy = Arc::new(Mac::default());
    *copy.pins.lock().unwrap() = mac.pins.lock().unwrap().clone();
    let restored = open(&path, copy.clone());
    let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    assert!(review.reset.is_some());
    assert!(restored.store.is_phrase_copy(current.device.keys.candidate().unwrap().id, current.epoch_number()).unwrap());
    let mut new = restored.replace_replica_writer(keys, review, copy.clone()).unwrap();
    settle_copy(&restored, &copy, &mut new);
    split_test::same_contents(&restored, &a);
}

#[test]
fn first_group_reopens_the_approved_request_before_the_first_sync_review() {
    let (store, _, dir) = populated_workspace(1);
    let path = |name: &str| dir.join(name).display().to_string();
    let deployment = SyncDeployment {
        origin: "https://relay.test".into(), generation: vec![44; 16], operator: public_key(&OPERATOR).to_vec(),
    };
    let first = store.prepare_replica_genesis(deployment.origin.clone(), deployment.generation.clone(),
        path("first"), "{}".into()).unwrap();
    let request = &first.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let staged = first.approve_new_group(deployment.clone(), proof.clone()).unwrap();
    let approval = first.provision_approval();
    drop(first);
    let retry = store.prepare_creation(deployment.clone(), path("retry"), "{}".into(),
        Some(staged.credentials.clone()), Some(staged.creation.clone())).unwrap();
    assert_eq!(retry.provision_approval().command, approval.command);
    assert_eq!(retry.provision_approval().number, approval.number);
    let approved = retry.approve_new_group(deployment, proof).unwrap();
    assert!(approved.credentials == staged.credentials && approved.creation == staged.creation);
    assert!(!store.replica_active());
}

#[test]
fn new_group_rechecks_large_items_before_resuming() {
    let dir = test_folder::create();
    let path = |name: &str| dir.join(name).display().to_string();
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path("local"), mac.clone()).unwrap();
    store.register_regular_profiles(vec!["Default".into()]).unwrap();
    store.create_space("main".into(), "Home".into(), "home".into()).unwrap();
    mac.pins.lock().unwrap().take();
    let deployment = SyncDeployment {
        origin: "https://relay.test".into(), generation: vec![44; 16], operator: public_key(&OPERATOR).to_vec(),
    };
    let g = store.prepare_new_group(deployment.clone(), None, path("before"), None, None).unwrap();
    let proof = encode(&array([g.genesis.request.value(), bytes(g.genesis.request.sign(&OPERATOR))]));
    let staged = g.approve_new_group(deployment.clone(), proof).unwrap();
    let huge = format!("data:text/html,{}", "x".repeat(1_100_000));
    let tab = store.create_tab("main".into(), huge).unwrap().selected_id.unwrap();
    store.rename_tab("main".into(), tab.clone(), "Large report".into()).unwrap();
    assert!(store.initial_sync_preflight().unwrap().contains("Large report"));
    assert!(store.prepare_new_group(deployment.clone(), None, path("first"), None, None).is_err());
    let retry = |name| store.prepare_new_group(deployment.clone(), None, path(name),
        Some(staged.credentials.clone()), Some(staged.creation.clone()));
    assert!(retry("blocked").is_err());
    let db = rusqlite::Connection::open(path("local")).unwrap();
    db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&tab]).unwrap();
    assert!(!store.initial_sync_preflight().unwrap().contains("Large report"));
    assert_eq!(retry("kept").unwrap().provision_request(), g.provision_request());
    db.execute("DELETE FROM sync_local_key WHERE id=?1", [&tab]).unwrap();
    store.set_tab_url("main".into(), tab, "https://report.test".into()).unwrap();
    assert!(retry("fixed").unwrap().provision_request() == g.provision_request());
}

#[test]
fn new_group_correcting_the_origin_keeps_the_approved_genesis() {
    let dir = test_folder::create();
    let path = |name: &str| dir.join(name).display().to_string();
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path("local"), mac.clone()).unwrap();
    mac.pins.lock().unwrap().take();
    let mut deployment = SyncDeployment {
        origin: "https://typo.test".into(), generation: vec![44; 16], operator: public_key(&OPERATOR).to_vec(),
    };
    let g = store.prepare_new_group(deployment.clone(), None, path("before"), None, None).unwrap();
    let sign = |g: &SyncGenesisAction| encode(&array([g.genesis.request.value(), bytes(g.genesis.request.sign(&OPERATOR))]));
    let staged = g.approve_new_group(deployment.clone(), sign(&g)).unwrap();
    deployment.origin = "https://relay.test".into();
    let corrected = store.prepare_new_group(deployment.clone(), None, path("corrected"),
        Some(staged.credentials.clone()), Some(staged.creation)).unwrap();
    assert_eq!(corrected.genesis.request.origin, deployment.origin);
    assert_eq!(corrected.genesis.request.group, g.genesis.request.group);
    assert!(corrected.genesis.roster == g.genesis.roster);
    assert!(corrected.approve_new_group(deployment.clone(), sign(&g)).is_err());
    let approved = corrected.approve_new_group(deployment.clone(), sign(&corrected)).unwrap();
    let resumed = store.prepare_new_group(deployment, None, path("resumed"),
        Some(staged.credentials), Some(approved.creation)).unwrap();
    assert!(resumed.provision_request() == corrected.provision_request());
}

#[test]
fn new_group_after_a_relaunch_requires_the_old_groups_signed_retirement() {
    check_retirement(2, true);
}

#[test]
fn a_restored_copy_can_start_a_new_group_after_retirement_without_a_phrase_change() {
    check_retirement(1, true);
}

#[test]
fn an_existing_member_can_rejoin_after_signed_retirement() {
    check_retirement(1, false);
}

#[test]
#[ignore]
fn new_group_pairs_an_existing_member_with_unsent_edits() {
    use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
    let (a, first, dir, old) = creator();
    let path = |name: &str| dir.join(name).display().to_string();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &first, &old, &b, &other, path("before-b"));
    install(&peer, &other).unwrap();
    let old_keys = peer.1.credential_bytes().unwrap();
    let notice = OperatorStatement {
        kind: OperatorAction::Retire, origin: loopback().into(),
        generation: GENERATION, group: old.epoch.group(), roster: None,
    };
    let verify = |store: &WorkspaceStore, mac: &Arc<Mac>, credentials| {
        let body = array([notice.value(), bytes(notice.sign(&OPERATOR))]);
        *mac.reply.lock().unwrap() = Some(Box::new(move |_| (200, body.clone())));
        store.verify_group_retirement(credentials, mac.clone()).unwrap();
        mac.reply.lock().unwrap().take();
        assert!(store.replica_retired().unwrap());
    };
    let keys = old.credential_bytes().unwrap();
    verify(&a, &first, keys.clone());
    let mut deployment = old.deployment();
    deployment.generation = vec![44; 16];
    NEW_GENERATION.store(true, SeqCst);
    advance(61_000);
    let g = a.prepare_new_group(deployment.clone(), Some(keys.clone()), path("before-a"), None, None).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let mut next = g.approve_new_group(deployment.clone(), proof.clone()).unwrap().credentials;
    g.start_new_group(a.clone(), Some(keys), deployment, proof, first.clone()).unwrap();
    assert!(!a.replica_retired().unwrap());
    settle_copy(&a, &first, &mut next);
    let new = restore_replica_group(next.clone(), first.clone()).unwrap();
    b.create_tab("w".into(), "https://unsent.test/".into()).unwrap();
    let prior = other.pins.lock().unwrap().clone();
    verify(&b, &other, old_keys);
    let joined = admit(&a, &first, &new, &b, &other, path("rejoin"));
    assert!(*other.pins.lock().unwrap() == prior);
    assert!(std::path::Path::new(&joined.2).exists());
    install(&joined, &other).unwrap();
    assert!(!b.replica_retired().unwrap());
    settle_copy(&b, &other, &mut joined.1.credential_bytes().unwrap());
    settle_copy(&a, &first, &mut next);
    split_test::same_contents(&a, &b);
    assert!(a.store.replica_local().unwrap().items.values().any(|item| matches!(
        &item.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://unsent.test/"
    )));
    NEW_GENERATION.store(false, SeqCst);
}

fn check_retired(store: &WorkspaceStore, mac: &Arc<Mac>, group: [u8; 16], keys: Vec<u8>) -> Result<(), CoreError> {
    use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
    let notice = OperatorStatement {
        kind: OperatorAction::Retire, origin: loopback().into(), generation: GENERATION, group, roster: None,
    };
    let body = array([notice.value(), bytes(notice.sign(&OPERATOR))]);
    *mac.reply.lock().unwrap() = Some(Box::new(move |_| (200, body.clone())));
    let checked = store.verify_group_retirement(keys, mac.clone());
    mac.reply.lock().unwrap().take();
    checked
}

#[test]
#[ignore]
fn new_group_pairing_resumes_after_a_relaunch_forgets_the_retirement() { rejoin_after_relaunch(false, false, false); }

#[test]
#[ignore]
fn new_group_recovery_resumes_after_a_relaunch_forgets_the_retirement() { rejoin_after_relaunch(true, false, false); }

#[test]
#[ignore]
fn new_group_pairing_of_a_restored_copy_resumes_after_a_relaunch() { rejoin_after_relaunch(false, true, false); }

#[test]
#[ignore]
fn new_group_recovery_of_a_restored_copy_resumes_after_a_relaunch() { rejoin_after_relaunch(true, true, false); }

#[test]
#[ignore]
fn new_group_pairing_after_a_cancelled_rejoin_resumes_after_a_relaunch() { rejoin_after_relaunch(false, false, true); }

#[test]
#[ignore]
fn new_group_recovery_after_a_cancelled_rejoin_resumes_after_a_relaunch() { rejoin_after_relaunch(true, false, true); }

fn rejoin_after_relaunch(phrase: bool, restored: bool, cancelled: bool) {
    let (a, first, dir, old) = creator();
    let path = |name: &str| dir.join(name).display().to_string();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &first, &old, &b, &other, path("before-b"));
    install(&peer, &other).unwrap();
    let mut old_keys = peer.1.credential_bytes().unwrap();
    drop(peer);
    settle_copy(&b, &other, &mut old_keys);
    let file = dir.join(if restored { "copy.sqlite" } else { "b.sqlite" });
    let b = if restored {
        b.initial_sync_backup(file.display().to_string()).unwrap();
        b.create_tab("w".into(), "https://after-backup.test/".into()).unwrap();
        settle_copy(&b, &other, &mut old_keys);
        drop(b);
        open(&file, other.clone())
    } else { b };
    if cancelled {
        let mut keys = old.credential_bytes().unwrap();
        settle_copy(&a, &first, &mut keys);
        let current = restore_replica_group(keys, first.clone()).unwrap();
        let pin = other.pins.lock().unwrap().take();
        let extra = admit(&a, &first, &current, &b, &other, path("cancelled")).1.credential_bytes().unwrap();
        *other.pins.lock().unwrap() = pin;
        b.cancel_replica_pairing(None, Some(extra)).unwrap();
        assert!(b.moved_pairing().unwrap() && !b.replica_retired().unwrap());
        settle_copy(&b, &other, &mut old_keys);
    }
    let kept = archived(&b, "https://archived.test/");
    b.create_tab("w".into(), "https://unsent.test/".into()).unwrap();

    let group = old.epoch.group();
    let keys = old.credential_bytes().unwrap();
    check_retired(&a, &first, group, keys.clone()).unwrap();
    let mut deployment = old.deployment();
    deployment.generation = vec![44; 16];
    NEW_GENERATION.store(true, SeqCst);
    advance(61_000);
    let g = a.prepare_new_group(deployment.clone(), Some(keys.clone()), path("before-a"), None, None).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let mut next = g.approve_new_group(deployment.clone(), proof.clone()).unwrap().credentials;
    g.start_new_group(a.clone(), Some(keys), deployment, proof, first.clone()).unwrap();
    settle_copy(&a, &first, &mut next);
    let new = restore_replica_group(next.clone(), first.clone()).unwrap();

    check_retired(&b, &other, group, old_keys.clone()).unwrap();
    let prior = other.pins.lock().unwrap().clone();
    let joining = if phrase {
        advance(61_000);
        stage_recovery(&b, &other, &new, path("rejoin"), vec![]).unwrap();
        None
    } else {
        Some(admit(&a, &first, &new, &b, &other, path("rejoin")).1.credential_bytes().unwrap())
    };
    drop(b);
    let b = open(&file, other.clone());
    assert!(!b.replica_retired().unwrap_or(false));
    assert_eq!(b.moved_pairing().unwrap(), cancelled);
    if let Some(keys) = &joining {
        assert!(b.restore_replica_join(keys.clone(), other.clone()).is_err());
    } else {
        let plan = other.recovery_read().unwrap().unwrap();
        let step = b.advance_replica_recovery(None, other.clone());
        if cancelled {
            assert!(matches!(step, Ok(SyncReplicaRecoveryStep::Pending)));
        } else {
            assert!(step.is_err());
        }
        assert!(b.cancel_replica_recovery(None, other.clone()).is_err());
        assert!(other.recovery_read().unwrap().unwrap() == plan);
    }
    assert!(*other.pins.lock().unwrap() == prior);
    assert!(b.store.replica_local().unwrap().is_archived(&kept));

    check_retired(&b, &other, group, old_keys.clone()).unwrap();
    assert!(!b.moved_pairing().unwrap());
    let mut joined = if let Some(keys) = joining {
        let action = b.restore_replica_join(keys, other.clone()).unwrap();
        other.interrupt_pin.store(true, SeqCst);
        assert!(install(&(b.clone(), action.clone(), path("rejoin")), &other).is_err());
        action.credential_bytes().unwrap()
    } else { finish_phrase_install(&b, &other) };
    drop(b);
    let b = open(&file, other.clone());
    assert!(!b.replica_retired().unwrap());
    assert!(check_retired(&b, &other, group, old_keys).is_err());
    assert!(!b.replica_retired().unwrap());
    assert!(!b.moved_pairing().unwrap());
    for _ in 0..2 {
        settle_copy(&b, &other, &mut joined);
        settle_copy(&a, &first, &mut next);
    }
    split_test::same_contents(&a, &b);
    let shared = a.store.replica_local().unwrap();
    assert!(shared.is_archived(&kept));
    assert_eq!(shared.items.values().filter(|item| matches!(
        &item.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://unsent.test/"
    )).count(), 1);
    NEW_GENERATION.store(false, SeqCst);
}

fn check_retirement(epoch: u64, restored: bool) {
    use ararat_core::sync::membership::{OperatorAction, OperatorStatement};
    let dir = test_folder::create();
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(dir.join("copy").display().to_string(), mac.clone()).unwrap();
    if restored { mac.pins.lock().unwrap().take(); }
    let mut keys: serde_json::Value = serde_json::from_slice(&fixture_credentials()).unwrap();
    keys["epoch"] = epoch.into();
    let keys = serde_json::to_vec(&keys).unwrap();
    let mut notice = OperatorStatement {
        kind: OperatorAction::Retire, origin: "https://relay.test".into(),
        generation: GENERATION, group: [42; 16], roster: None,
    };
    let check = |notice: &OperatorStatement, signer| {
        let body = array([notice.value(), bytes(notice.sign(&signer))]);
        *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
            assert!(q.url.contains("/v1/retired/"));
            (200, body.clone())
        }));
        store.verify_group_retirement(keys.clone(), mac.clone()).is_ok()
    };
    *mac.before.lock().unwrap() = Some(Box::new(|_, _| true));
    assert!(store.verify_group_retirement(keys.clone(), mac.clone()).is_err());
    mac.before.lock().unwrap().take();
    *mac.reply.lock().unwrap() = Some(Box::new(|_| (404, Value::Null)));
    assert!(store.verify_group_retirement(keys.clone(), mac.clone()).is_err());
    assert!(!check(&notice, [46; 32]));
    notice.group = [41; 16];
    assert!(!check(&notice, [45; 32]));
    notice.group = [42; 16];
    notice.origin = "https://other.test".into();
    assert!(!check(&notice, [45; 32]));
    notice.origin = "https://relay.test".into();
    notice.generation = [44; 16];
    assert!(!check(&notice, [45; 32]));
    let deployment = SyncDeployment {
        origin: notice.origin.clone(), generation: vec![44; 16], operator: public_key(&[45; 32]).to_vec(),
    };
    let prepare = || store.prepare_new_group(deployment.clone(), Some(keys.clone()), dir.join("new").display().to_string(), None, None);
    assert!(!store.replica_retired().unwrap_or(false));
    if epoch == 1 { assert!(prepare().is_err()); }
    notice.generation = GENERATION;
    assert!(check(&notice, [45; 32]));
    assert!(store.replica_retired().unwrap());
    prepare().unwrap();
    notice.generation = [44; 16];
    assert!(!check(&notice, [45; 32]));
    drop(store);
    let reopened = open(&dir.join("copy"), mac.clone());
    assert!(!reopened.replica_retired().unwrap_or(false));
}

#[test]
fn new_group_sends_the_same_request_after_the_origin_is_mistyped_and_restored() {
    let dir = test_folder::create();
    let path = |name: &str| dir.join(name).display().to_string();
    let mac = Arc::new(Mac::default());
    let store = WorkspaceStore::open_replica_fixture(path("local"), mac.clone()).unwrap();
    mac.pins.lock().unwrap().take();
    let deployment = |origin: &str| SyncDeployment {
        origin: origin.into(), generation: vec![44; 16], operator: public_key(&OPERATOR).to_vec(),
    };
    let (right, typo) = (deployment("https://relay.test"), deployment("https://typo.test"));
    let sign = |g: &SyncGenesisAction| encode(&array([g.genesis.request.value(), bytes(g.genesis.request.sign(&OPERATOR))]));
    let first = store.prepare_new_group(right.clone(), None, path("first"), None, None).unwrap();
    let sent = first.approve_new_group(right.clone(), sign(&first)).unwrap();
    let wrong = store.prepare_new_group(typo.clone(), None, path("wrong"),
        Some(sent.credentials.clone()), Some(sent.creation.clone())).unwrap();
    let mistyped = wrong.approve_new_group(typo, sign(&wrong)).unwrap();
    for credentials in [&sent.credentials, &mistyped.credentials] {
        let again = store.prepare_new_group(right.clone(), None, path("again"),
            Some(credentials.clone()), Some(mistyped.creation.clone())).unwrap();
        let retried = again.approve_new_group(right.clone(), sign(&first)).unwrap();
        assert!(retried.creation == sent.creation && retried.credentials == sent.credentials);
        std::fs::remove_file(path("again")).unwrap();
    }
}

#[test]
fn restored_database_resumes_joined_recovery_without_losing_credentials() {
    use ararat_core::sync::{crypto::digest, membership::{AdmissionTarget, Genesis, Proposal}};
    use serde_json::json;
    let dir = tempfile::tempdir().unwrap();
    let (b, mac) = second(dir.path(), "recover");
    let edits = tabs(&b);
    b.store.flush().unwrap();
    drop(b);
    let reopen = || open(&dir.path().join("recover.sqlite"), mac.clone());
    let origin = "https://example.com";
    let g = Genesis::generate(origin.into(), GENERATION).unwrap();
    let epoch = g.epoch().unwrap();
    let keys = DeviceKeys::generate().unwrap();
    let device = keys.candidate().unwrap().id;
    let admission = keys.admit(&AdmissionTarget::current(&epoch), None).unwrap();
    let add = Proposal::add(&epoch, &g.secrets, admission, None).unwrap();
    let candidate = json!({
        "origin": origin, "generation": GENERATION, "group": epoch.group(), "operator": public_key(&OPERATOR),
        "genesis": g.keys.candidate().unwrap().sign, "signing": *keys.signing, "sealing": *keys.sealing,
    });
    let mut credentials = candidate.clone();
    credentials["epoch"] = json!(1);
    credentials["content"] = json!(*g.secrets.content);
    credentials["recovery"] = json!(*g.secrets.recovery);
    let hash = [1u8; 32];
    let plan = json!({
        "candidate": candidate, "credentials": credentials, "backup": "backup", "choices": "{}", "approval": hash,
        "plan": {
            "auth": {"group": epoch.group(), "epoch": 1, "revision": 1, "tip": epoch.roster_tip(), "entropy": *g.secrets.recovery},
            "generation": GENERATION, "genesis": g.keys.candidate().unwrap().sign, "device": device,
            "approval": hash, "parent": hash, "lost": [], "keep": [], "reviewed": [],
        },
    });
    let reply = array([
        uint(1), bytes(digest(&add.roster)), array([bytes(&g.roster), bytes(&add.roster)]),
        bytes(&add.boxes[&device]), array([text(origin), bytes(GENERATION), bytes(epoch.group()),
            optional(g.request.roster), bytes(g.request.sign(&OPERATOR))]),
    ]);
    *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
        if q.url.ends_with("/v1/time") { return (200, array([uint(1_796_002_000), bytes(GENERATION)])); }
        if q.url.contains("/retired/") { return (404, Value::Null); }
        assert!(q.url.contains("/bootstrap?"));
        (200, reply.clone())
    }));
    let before = dir.path().join("before.sqlite");
    WorkspaceStore::open_replica_fixture(before.display().to_string(), mac.clone()).unwrap();
    mac.pins.lock().unwrap().take();
    let mut pending = plan.clone();
    pending["credentials"] = json!(null);
    let raw = serde_json::to_vec(&pending).unwrap();
    *mac.recovery.lock().unwrap() = Some(raw.clone());
    let online = mac.reply.lock().unwrap().take();
    *mac.before.lock().unwrap() = Some(Box::new(|_, _| true));
    for reply in [None, online] {
        *mac.reply.lock().unwrap() = reply;
        assert!(open(&before, mac.clone()).can_cancel_replica_recovery(mac.clone()).unwrap());
        assert!(open(&before, mac.clone()).cancel_replica_recovery(None, mac.clone()).is_err());
        assert!(open(&before, mac.clone()).advance_replica_recovery(None, mac.clone()).is_err());
        assert!(mac.recovery_read().unwrap().as_ref() == Some(&raw));
    }
    mac.before.lock().unwrap().take();
    let mut newer = plan.clone();
    newer["credentials"]["epoch"] = json!(2);
    let raw = serde_json::to_vec(&newer).unwrap();
    *mac.recovery.lock().unwrap() = Some(raw.clone());
    assert!(reopen().advance_replica_recovery(None, mac.clone()).is_err());
    assert_eq!(mac.recovery_read().unwrap(), Some(raw));
    *mac.recovery.lock().unwrap() = Some(serde_json::to_vec(&plan).unwrap());
    for _ in 0..2 {
        mac.stop_after_plan.store(true, SeqCst);
        let error = reopen().advance_replica_recovery(None, mac.clone()).err().unwrap();
        assert!(!mac.stop_after_plan.load(SeqCst), "{error:?}");
        let saved: serde_json::Value = serde_json::from_slice(&mac.recovery_read().unwrap().unwrap()).unwrap();
        assert_eq!(saved["credentials"], credentials);
        assert!(!reopen().can_cancel_replica_recovery(mac.clone()).unwrap());
        assert_eq!(tabs(&reopen()), edits);
    }
}
