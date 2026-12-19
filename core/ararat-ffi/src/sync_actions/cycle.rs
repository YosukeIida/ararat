use super::*;
use ararat_core::{
    storage::StoreError,
    sync::{
        clock::Sample,
        pins::PinStorage,
        transport::{Method, Request, Response, Transport},
    },
};
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(crate) struct Receive {
    pub revisions: Vec<Vec<u8>>,
    pub next_limits: Option<((wire::Group, wire::Group, Device), u64)>,
    minute: Cell<u64>,
    requests: Cell<u32>,
}

pub(crate) struct Received {
    pub epoch: Arc<Epoch>,
    pub content: Zeroizing<Device>,
    pub recovery: Option<Zeroizing<Device>>,
    pub acknowledgments: Vec<Device>,
    pub notice: Option<String>,
    pub wait: Option<u64>,
    pub waiting_for_lease: bool,
    pub heads_changed: bool,
    pub history_resume: Option<u64>,
    pub daily_limit: Option<SyncDailyLimit>,
    pub capacity: Option<SyncCapacity>,
    pub storage_full: Option<bool>,
}

pub(crate) struct CycleTransport<'a> {
    pub adapter: &'a Platform,
    pub sample: RefCell<Sample>,
    pub receive: &'a Receive,
    pub quota: Cell<Option<u64>>,
    pub delay: Cell<Option<u64>>,
    pub waiting_for_lease: Cell<bool>,
    pub failure: RefCell<Option<StoreError>>,
}

impl CycleTransport<'_> {
    pub fn now(&self, client: &Client<'_>) -> SyncResult<u64> {
        let reading = self
            .adapter
            .clock()
            .ok_or_else(|| StoreError::new("Continuous clock unavailable".into()))?;
        if let Some(ms) = self.sample.borrow().now(&reading) {
            return Ok(ms);
        }
        let relay_millis = client
            .time()?
            .checked_mul(1000)
            .ok_or_else(|| StoreError::new("Relay time overflow".into()))?;
        self.sample.replace(Sample {
            reading,
            relay_millis,
        });
        Ok(relay_millis)
    }

    pub fn seconds(&self, client: &Client<'_>) -> SyncResult<u64> {
        let mut now = self.now(client)?;
        let budget = self.receive;
        if budget.minute.get() == now / 60_000 && budget.requests.get() >= 48 {
            let delay = 61_000 - now % 60_000;
            #[cfg(test)]
            if super::cycle_test::advance_clock(delay) {
                return self.seconds(client);
            }
            std::thread::sleep(std::time::Duration::from_millis(delay));
            now = self.now(client)?;
        }
        if budget.minute.replace(now / 60_000) != now / 60_000 {
            budget.requests.set(0);
        }
        Ok(now / 1000)
    }
}

impl Transport for CycleTransport<'_> {
    fn execute(&self, request: Request) -> SyncResult<Response> {
        if let Some(reason) = self.failure.borrow().as_ref() {
            return Err(reason.clone());
        }
        let charge = if request.method == Method::Get {
            0
        } else if request.url.ends_with("/snapshot-stage")
            || request.url.ends_with("/exclusive-lease")
        {
            70
        } else if request.url.ends_with("/snapshots") || request.url.contains("/blobs/") {
            10
        } else if request.url.contains("/snapshot-stage/") {
            8
        } else {
            9
        };
        let range = request.method == Method::Get
            && (request.url.contains("/log-range?") || request.url.contains("/proof-range?"));
        self.receive.requests.update(|n| n + 1);
        let reply = self.adapter.send(request).inspect_err(|e| {
            self.failure.replace(Some(e.clone()));
        })?;
        let response = Response { status: reply.status, body: reply.body };
        if range && response.range_limit() {
            return Ok(response);
        }
        if reply.status == 429 || (!matches!(reply.status, 409 | 507) && reply.status >= 400 && reply.retry_after.is_some()) {
            let delay = reply.retry_after.unwrap_or(60);
            let reason = StoreError::new(format!("Sync is busy. Retry in {delay} seconds."));
            self.failure.replace(Some(reason.clone()));
            return Err(reason);
        }
        if reply.status == 507 && charge > 0 {
            if let Some(delay) = reply.retry_after {
                self.delay.set(Some(delay));
            } else if response.body == wire::encode(&wire::array([wire::uint(507), wire::uint(300)])) {
                self.delay.set(Some(300));
            } else if response.body == wire::encode(&wire::array([wire::uint(507), wire::Value::Null]))
            {
                self.quota.set(Some(charge));
            }
        }
        if let Some(seconds) = response.lease_wait() {
            self.delay.set(Some(seconds));
            self.waiting_for_lease.set(true);
        }
        Ok(response)
    }
}

#[derive(uniffi::Record)]
pub struct SyncCheckProgress {
    pub step: String,
    pub checked: u64,
    pub target: u64,
    pub waiting: Option<String>,
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn sync_check_progress(&self) -> Option<SyncCheckProgress> {
        self.store.sync_check_progress().map(|progress| SyncCheckProgress {
            step: progress.step.into(),
            checked: progress.checked,
            target: progress.target,
            waiting: progress.waiting,
        })
    }
}
