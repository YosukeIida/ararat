mod recovery;
pub use recovery::*;
pub(super) mod rotation;
pub use rotation::*;
mod replica_rotation;
pub use replica_rotation::*;
mod reenrollment;
pub use reenrollment::*;
use super::*;
use ararat_core::{
    storage::{StoreError, StoreFailure},
    sync::{
        replica::{AckError, Limit, Notice, Progress, Receive, Replica, RestoreLoss, Review, StopReason},
        transport::{Request, Response, Transport},
        wire::Group,
    },
};
use zeroize::Zeroize;

#[derive(uniffi::Record, Clone)]
pub struct SyncDeployment {
    pub origin: String,
    pub generation: Vec<u8>,
    pub operator: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct SyncDeviceStatus {
    pub id: Vec<u8>,
    pub revision: u64,
    pub own: bool,
    pub joined_with_phrase: bool,
}

#[derive(serde::Serialize, serde::Deserialize, zeroize::Zeroize)]
#[zeroize(drop)]
struct Credentials {
    origin: String,
    generation: Group,
    group: Group,
    genesis: Device,
    operator: Device,
    signing: Device,
    sealing: Device,
    content: Device,
    recovery: Device,
    epoch: u64,
}

#[derive(uniffi::Enum)]
pub enum SyncRestoreLoss {
    RemoteDeletion,
    RetryDeadline,
}

#[derive(uniffi::Record)]
pub struct SyncRestoreNotice {
    pub first: u64,
    pub count: u64,
    pub title: String,
    pub url: Option<String>,
    pub reason: SyncRestoreLoss,
}

fn restore_notice(first: u64, notices: &[Notice]) -> Option<SyncRestoreNotice> {
    let mut losses = notices.iter().filter_map(|notice| match notice {
        Notice::RestoreDiscarded { title, url, reason, .. } => Some((title, url, reason)),
        Notice::Matched { .. } => None,
    });
    let (title, url, reason) = losses.next()?;
    Some(SyncRestoreNotice {
        first,
        count: 1 + losses.count() as u64,
        title: title.clone(),
        url: url.clone(),
        reason: match reason {
            RestoreLoss::RemoteDeletion => SyncRestoreLoss::RemoteDeletion,
            RestoreLoss::RetryDeadline => SyncRestoreLoss::RetryDeadline,
        },
    })
}

#[derive(uniffi::Enum, Clone, PartialEq)]
pub enum SyncResetReason {
    ClockConflict,
    MissingProofs,
}

#[derive(uniffi::Record, Clone, PartialEq)]
pub struct SyncResetReview {
    pub reason: SyncResetReason,
    pub edits: u64,
    pub generation: u64,
}

impl From<Review> for SyncResetReview {
    fn from(review: Review) -> Self {
        Self {
            reason: match review.reason {
                StopReason::ClockConflict => SyncResetReason::ClockConflict,
                StopReason::MissingProofs => SyncResetReason::MissingProofs,
            },
            edits: review.edits as u64,
            generation: review.generation,
        }
    }
}

#[derive(uniffi::Enum)]
pub enum SyncReplicaProgress {
    Current,
    Rotated { credentials: Vec<u8> },
    Wait { retry_at_seconds: u64, relay_now_seconds: u64 },
    Review { review: SyncResetReview },
}

#[derive(uniffi::Enum)]
pub enum SyncSendLimit {
    Interval { reset: u64 },
    Ordinary { reset: u64 },
    Capacity { reset: u64 },
    Pages { reset: u64 },
    Oversized,
    Validation,
}

#[derive(uniffi::Record)]
pub struct SyncReplicaPending {
    pub sealed: u64,
    pub edits: u64,
    pub items: u64,
}

#[derive(uniffi::Record)]
pub struct SyncReplicaCycle {
    pub group: Vec<u8>,
    pub devices: Vec<Vec<u8>>,
    pub pending: u64,
    pub pending_items: u64,
    pub sealed: u64,
    pub limit: Option<SyncSendLimit>,
    pub installed: bool,
    pub matched: Option<u64>,
    pub next_send_seconds: Option<u64>,
    pub progress: SyncReplicaProgress,
}

struct ReplicaTransport(Platform);

impl Transport for ReplicaTransport {
    fn relay_clock(&self) -> Option<(Arc<ararat_core::sync::transport::RelayClock>, Option<ararat_core::sync::clock::Reading>)> { self.0.relay_clock() }
    fn execute(&self, request: Request) -> SyncResult<Response> {
        let action = request.url.rsplit('/').next().unwrap_or_default();
        let state = matches!(action, "page" | "commit" | "slot" | "release" | "limits");
        let reply = self.0.request_raw(request)?;
        let mut response = Response { status: reply.status, body: reply.body };
        if response.status == 429 {
            let delay = response.busy_delay();
            if state && response.body == wire::encode(&wire::array([wire::uint(429), wire::Value::Null])) {
                return Ok(response);
            }
            if state && let Some(seconds) = delay {
                let wait = reply.retry_after.unwrap_or(seconds);
                response.body = wire::encode(&wire::array([wire::uint(429), wire::uint(wait)]));
            } else {
                return Err(StoreError::http_retry(429, reply.retry_after.or(delay)));
            }
        }
        Ok(response)
    }
}

impl Credentials {
    fn rotated(&self, replica: &Replica<'_>, epoch: u64, keys: &EpochSecrets) -> SyncResult<(Vec<Device>, SyncReplicaProgress)> {
        let next = Self {
            origin: self.origin.clone(), generation: self.generation, group: self.group,
            genesis: self.genesis, operator: self.operator, signing: self.signing, sealing: self.sealing,
            content: *keys.content, recovery: *keys.recovery, epoch,
        };
        let credentials = serde_json::to_vec(&next).map_err(|_| StoreError::new("Cannot encode sync credentials.".into()))?;
        Ok((replica.devices(epoch)?, SyncReplicaProgress::Rotated { credentials }))
    }

    fn sync_replica(
        &self,
        replica: &mut Replica<'_>,
        client: &Client<'_>,
        mut read: Zeroizing<[u8; 32]>,
        mut periodic: bool,
        flush: bool,
    ) -> SyncResult<(Vec<Device>, SyncReplicaProgress)> {
        if replica.replaced_by().is_some() { return Err(StoreError("Writer replaced".into(), StoreFailure::SyncReview)); }
        if replica.retired() { return Err(StoreError("Signed roster no longer admits this device".into(), StoreFailure::SyncReview)); }
        if replica.review().is_some() || replica.forked() {
            return Err(StoreError::new("Sync stopped pending review".into()));
        }
        if let Some((epoch, keys)) = replica.pending_handoff(&self.sealing, self.genesis)? {
            if self.epoch < epoch {
                return self.rotated(replica, epoch, &keys);
            }
            if self.epoch != epoch || self.content != *keys.content || self.recovery != *keys.recovery {
                return Err(StoreError::new("Saved rotation credentials do not match.".into()));
            }
            replica.confirm_handoff()?;
        }
        replica.devices(self.epoch)?;
        let now = || client.time();
        let mut verified: Option<Epoch> = None;
        let mut rotation: Option<(Vec<u8>, EpochSecrets)> = None;
        let mut restarts = 0;
        let mut sample = None;
        let progress = loop {
            let local = replica.local_workspace()?;
            let poll = replica.sync_with_clock(client, &self.content, &read, periodic, flush, &local, &mut sample);
            if let Some(Err(error)) = &poll.ack {
                match error {
                    AckError::Conflict => eprintln!("Sync ACK failed: conflict"),
                    AckError::Wait(_) => eprintln!("Sync ACK failed: wait"),
                    AckError::Failed(error) => eprintln!("Sync ACK failed: {:?}", error.1),
                }
            }
            periodic &= poll.ack.is_none();
            let mut sync = poll.sync;
            let following = verified.is_some();
            if matches!(sync, Ok(Progress::NewBase)) && let Some((handoff, keys)) = rotation.take() {
                let epoch = verified.as_ref().unwrap();
                sync = match replica.follow_rotation(client, epoch, &self.content, &keys, handoff) {
                    Ok(true) => return self.rotated(replica, epoch.epoch(), &keys),
                    Ok(false) => Err(StoreError::http(409)),
                    Err(error) => Err(error),
                };
            }
            let refused = matches!(&sync, Err(StoreError(_, StoreFailure::Http(401 | 403, _))));
            let retry = following && matches!(&sync, Err(StoreError(_, StoreFailure::Http(401 | 409, _))));
            if retry || verified.is_none() && (refused || matches!(sync, Ok(Progress::ResetRoster | Progress::NewBase))) {
                let bootstrap = client.replica_bootstrap(now()?, &self.operator)?;
                let roster = Roster::verify(&bootstrap.revisions, self.group, self.generation, self.genesis)?;
                if replica.confirm_replacement(&roster)? {
                    return Err(StoreError("Writer replaced".into(), StoreFailure::SyncReview));
                }
                if replica.confirm_removal(&roster)? {
                    return Err(StoreError("Signed roster no longer admits this device".into(), StoreFailure::SyncReview));
                }
                if retry {
                    let prior = verified.as_ref().unwrap();
                    let revision = prior.revision() as usize;
                    if bootstrap.epoch < prior.epoch() || bootstrap.revisions.len() <= revision
                        || ararat_core::sync::crypto::digest(&bootstrap.revisions[revision - 1]) != prior.roster_tip()
                    {
                        return Err(sync.unwrap_err());
                    }
                    if restarts >= 2 { return Err(StoreError::network()); }
                    restarts += 1;
                }
                if refused && bootstrap.epoch == self.epoch { return Err(sync.unwrap_err()) }
                let mut content = Zeroizing::new(self.content);
                if bootstrap.epoch != self.epoch {
                    let device = ararat_core::sync::crypto::digest(&ararat_core::sync::crypto::public_key(&self.signing));
                    let handoff = bootstrap.handoff.ok_or_else(|| StoreError::new("Missing epoch handoff".into()))?;
                    let keys = roster.open_handoff(bootstrap.epoch, &device, &self.sealing, &handoff)?;
                    *content = keys[1];
                    read = epoch_key(&content, self.group, bootstrap.epoch, "relay");
                    rotation = Some((handoff, EpochSecrets {
                        content: Zeroizing::new(keys[1]), recovery: Zeroizing::new(keys[0]),
                    }));
                }
                let epoch = Epoch::from_roster(Arc::new(roster), bootstrap.epoch, &content)?;
                if bootstrap.epoch < self.epoch || epoch.roster_tip() != bootstrap.tip {
                    return Err(StoreError::new("Bootstrap does not match the signed roster.".into()));
                }
                replica.set_reset_roster(epoch.roster())?;
                verified = Some(epoch);
                continue;
            }
            match sync? {
                Progress::Current => break SyncReplicaProgress::Current,
                Progress::Wait(retry_at_seconds) => break SyncReplicaProgress::Wait {
                    retry_at_seconds, relay_now_seconds: now()?,
                },
                Progress::ResetRoster => return Err(StoreError::new("Roster changed during reset".into())),
                Progress::NewBase => {
                    let Some(epoch) = &verified else { unreachable!() };
                    if !replica.admission_pending()
                        || !replica.follow_admission(client, epoch.roster(), &self.content, &read, now()?)?
                    {
                        return Err(StoreError::http(409));
                    }
                    verified = None;
                }
            }
        };
        Ok((replica.devices(self.epoch)?, progress))
    }

    fn read(bytes: Vec<u8>) -> Result<Self, CoreError> {
        serde_json::from_slice(&Zeroizing::new(bytes))
            .map_err(|_| invalid("Invalid sync credentials."))
    }
}

impl WorkspaceStore {
    fn refresh_replica_workspace(&self, replica: &Replica<'_>) -> SyncResult<bool> {
        let mut workspace = self.workspace.lock().unwrap();
        self.store.flush()?;
        let current = replica.local_workspace()?;
        let installed = **workspace != current;
        if installed {
            self.install_received(&mut workspace, current);
        }
        Ok(installed)
    }
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn restore_replica_join(&self, bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<Arc<SyncGroupAction>, CoreError> {
        if self.replica_active() && !self.store.replica_retired()? {
            return Err(invalid("The workspace already joined."));
        }
        restore_replica(bytes, platform, Some(self), false)
    }

    pub fn schedule_replica(
        &self,
        bytes: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
        resumed: bool,
    ) -> Result<Option<u64>, CoreError> {
        let credentials = Credentials::read(bytes)?;
        let transport = ReplicaTransport(Platform(platform));
        Ok(self.store.with_replica(|replica| {
            if replica.retired() || replica.review().is_some() || replica.forked() { return Ok(None) }
            if !resumed && !replica.has_sendable_edits() { return Ok(None) }
            let client = Client::new(&transport, &credentials.origin, credentials.group,
                credentials.generation, Zeroizing::new(credentials.signing))?;
            let now = client.time()?;
            Ok(replica.schedule(now, resumed)?.map(|at| at.saturating_sub(now)))
        })?)
    }

    pub fn run_replica_sync(
        &self,
        bytes: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
        periodic: bool,
        flush: bool,
    ) -> Result<SyncReplicaCycle, CoreError> {
        use crate::SyncFailureKind;

        let credentials = Credentials::read(bytes).map_err(|error| CoreError::Sync {
            message: error.to_string(), kind: SyncFailureKind::Other,
        })?;
        let transport = ReplicaTransport(Platform(platform));
        let client = Client::new(&transport, &credentials.origin, credentials.group,
            credentials.generation, Zeroizing::new(credentials.signing))?;
        let read = epoch_key(&credentials.content, credentials.group, credentials.epoch, "relay");
        let send_limit = |reason| match reason {
            Limit::Interval(reset) => SyncSendLimit::Interval { reset },
            Limit::Ordinary(reset) => SyncSendLimit::Ordinary { reset },
            Limit::Capacity(reset) => SyncSendLimit::Capacity { reset },
            Limit::Pages(reset) => SyncSendLimit::Pages { reset },
            Limit::Oversized => SyncSendLimit::Oversized,
            Limit::Validation => SyncSendLimit::Validation,
        };
        let matched = |notices: &[Notice]| notices.iter().find_map(|notice| match notice {
            Notice::Matched { discarded } => Some(*discarded as u64),
            Notice::RestoreDiscarded { .. } => None,
        });
        self.store.poll_replica(&client, &credentials.content, &read, credentials.epoch, periodic, |receive| {
            let replica = match receive {
                Receive::Quiet(devices, notices, wait) => return Ok(SyncReplicaCycle {
                    group: credentials.group.to_vec(),
                    devices: devices.into_iter().map(|id| id.to_vec()).collect(),
                    pending: 0, pending_items: 0, sealed: 0,
                    limit: wait.and_then(|(_, limit)| limit).map(send_limit),
                    installed: false, matched: matched(&notices),
                    next_send_seconds: None,
                    progress: match wait {
                        Some((retry_at_seconds, _)) => SyncReplicaProgress::Wait {
                            retry_at_seconds, relay_now_seconds: client.time()?,
                        },
                        None => SyncReplicaProgress::Current,
                    },
                }),
                Receive::Full(replica) => replica,
            };
            let result = credentials.sync_replica(replica, &client, read.clone(), periodic, flush);
            let installed = self.refresh_replica_workspace(replica)?;
            if replica.forked() {
                return Err(StoreError("Sync stopped because the history conflicts with this Mac. Edits are saved here.".into(), StoreFailure::SyncReview));
            }
            replica.refresh_pending()?;
            let (devices, progress) = match replica.review() {
                Some(stop) => (replica.devices(credentials.epoch)?, SyncReplicaProgress::Review { review: stop.into() }),
                None => result?,
            };
            let send = replica.send_status()?;
            Ok(SyncReplicaCycle {
                group: credentials.group.to_vec(),
                devices: devices.into_iter().map(|id| id.to_vec()).collect(),
                pending: send.pending.edits,
                pending_items: send.pending.items,
                sealed: send.pending.sealed,
                limit: send.limit.map(send_limit),
                installed,
                matched: matched(replica.notices()),
                next_send_seconds: replica.next_send(),
                progress,
            })
        }).map_err(|error| CoreError::Sync {
            message: error.0,
            kind: match error.1 {
                StoreFailure::SyncReview => SyncFailureKind::ReviewRequired,
                StoreFailure::DatabaseBusy | StoreFailure::SyncDatabaseBusy => SyncFailureKind::TemporaryDatabase,
                StoreFailure::TemporaryNetwork => SyncFailureKind::TemporaryNetwork,
                StoreFailure::Http(429, retry_after) => SyncFailureKind::RelayBusy { retry_after },
                _ => SyncFailureKind::Other,
            },
        })
    }

    pub fn confirm_replica_reset(&self, review: SyncResetReview) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| {
            replica.refresh_pending()?;
            let current = replica.review().filter(|r| SyncResetReview::from(*r) == review)
                .ok_or_else(StoreError::stale_reset)?;
            replica.decide(current, true)
        })?)
    }

    pub fn replica_restore_notice(&self) -> Result<Option<SyncRestoreNotice>, CoreError> {
        let (first, notices) = self.store.replica_notices()?;
        Ok(restore_notice(first, &notices))
    }

    pub fn dismiss_replica_restores(&self, first: u64, count: u64) -> Result<Option<SyncRestoreNotice>, CoreError> {
        Ok(self.store.with_replica(|replica| {
            replica.dismiss_restores(first, count)?;
            Ok(restore_notice(replica.restore_offset(), replica.notices()))
        })?)
    }

    pub fn dismiss_replica_match(&self) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| replica.dismiss_match())?)
    }

    pub fn sync_install_count(&self) -> u64 {
        self.sync_installs
            .load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn sync_update_notice(&self) -> Result<bool, CoreError> {
        Ok(self.store.sync_update_notice()?)
    }

    pub fn dismiss_sync_update_notice(&self) -> Result<(), CoreError> {
        Ok(self.store.dismiss_sync_update_notice()?)
    }

    pub fn replica_backup_matches(&self, path: String) -> Result<bool, CoreError> {
        Ok(self.store.replica_backup_matches(std::path::Path::new(&path))?)
    }

    pub fn replica_pending(&self) -> Result<SyncReplicaPending, CoreError> {
        let counts = self.store.replica_pending()?;
        Ok(SyncReplicaPending { sealed: counts.sealed, edits: counts.edits, items: counts.items })
    }

    pub fn cancel_replica_pairing(&self, pairing: Option<Vec<u8>>, group: Option<Vec<u8>>) -> Result<(), CoreError> {
        let device = if let Some(bytes) = pairing {
            SyncDeviceAction::restore_pairing_credential(bytes)?.keys.candidate()?.id
        } else {
            let credentials = Credentials::read(group.ok_or_else(|| invalid("Missing pairing credentials"))?)?;
            ararat_core::sync::crypto::digest(&ararat_core::sync::crypto::public_key(&credentials.signing))
        };
        let _workspace = self.workspace.lock().unwrap();
        Ok(self.store.cancel_replica_pairing(device)?)
    }

    pub fn replica_installed(&self, bytes: Vec<u8>) -> Result<bool, CoreError> {
        Ok(self.store.replica_installed(sync_fixed(sync_credential_device(bytes)?)?)?)
    }

    pub fn replica_retired(&self) -> Result<bool, CoreError> {
        Ok(self.store.replica_retired()?)
    }

    pub fn replica_active(&self) -> bool {
        self.store.replica_active()
    }

    pub fn sync_active(&self) -> bool {
        self.store.sync_enabled()
    }

    pub fn sync_writer_progress(&self) -> Result<String, CoreError> {
        use ararat_core::sync::WriterState::*;
        Ok(match self.store.writer_state()? {
            Some(Sealed | Uncertain) => "Waiting for confirmation",
            Some(Accepted) => "Sent",
            Some(Fenced) => "Writer fenced",
            Some(Paused) => "Sync paused",
            Some(Unsealed) => "Waiting to send",
            Some(Oversized) => "Review unsent edits",
            None => "Up to date",
        }
        .into())
    }

    pub fn sync_can_change_membership(&self) -> Result<bool, CoreError> {
        use ararat_core::sync::WriterState::{Fenced, Paused};
        Ok(self.store.sync_enabled()
            && !matches!(self.store.writer_state()?, Some(Fenced | Paused)))
    }

    pub fn sync_pins_available(&self) -> Result<bool, CoreError> {
        Ok(self.store.independent_pins()?.is_some())
    }

    pub fn sync_initial_lease(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.store.sync_initial_lease()?.map(|id| id.to_vec()))
    }
}

#[uniffi::export]
impl SyncGroupAction {
    pub fn credential_bytes(&self) -> Result<Vec<u8>, CoreError> {
        let target = AdmissionTarget::current(&self.epoch);
        let credentials = Credentials {
            origin: self.origin.clone(),
            generation: self.epoch.generation(),
            group: target.group,
            genesis: target.genesis,
            operator: self.operator,
            signing: *self.device.keys.signing,
            sealing: *self.device.keys.sealing,
            content: *self.secrets.content,
            recovery: *self.secrets.recovery,
            epoch: target.epoch,
        };
        serde_json::to_vec(&credentials).map_err(|_| invalid("Cannot encode sync credentials."))
    }

    pub fn epoch_number(&self) -> u64 {
        self.epoch.epoch()
    }

    pub fn replica_devices(&self) -> Result<Vec<SyncDeviceStatus>, CoreError> {
        Ok(self.devices(self.device.keys.candidate()?.id))
    }

    pub fn ack_epoch(&self, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        if self.epoch.epoch() == 1 {
            return Ok(());
        }
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        Ok(client.acknowledge(&self.epoch, client.time()?)?)
    }

    pub fn resume_initial(
        &self,
        workspace: Arc<WorkspaceStore>,
        id: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Arc<SyncLeaseAction>, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let seconds = client.time()?;
        let lease = match client.renew_initial(sync_fixed(id)?, seconds) {
            Err(error) if error.0 == "Relay returned HTTP 409" => {
                let clock = rotation::paced_clock(&client, u64::MAX, |_| Ok(()));
                let reader = self.client(&platform)?.with_relay_clock(&clock);
                self.stage(&reader, &workspace, None)?;
                self.acquire_initial_lease(&platform, &client)?
            }
            result => result?,
        };
        Ok(Arc::new(SyncLeaseAction {
            lease: Mutex::new(lease),
            started: Default::default(),
        }))
    }

    pub fn create_invitation(
        &self,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncPairingInvitation, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?.for_replica_pair();
        let seconds = client.time()?;
        let mut invite = super::create_sync_pairing(seconds)?;
        invite.expires = invite
            .expires
            .min(client.create_pair(sync_fixed(invite.rendezvous.clone())?, seconds)?);
        Ok(invite)
    }

    pub fn pairing_inbox(
        &self,
        rendezvous: Vec<u8>,
        ordinal: u64,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?.for_replica_pair();
        Ok(client.poll_pair(sync_fixed(rendezvous)?, None, ordinal, client.time()?)?)
    }

    pub fn pairing_send(
        &self,
        rendezvous: Vec<u8>,
        ordinal: u64,
        payload: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?.for_replica_pair();
        Ok(client.send_pair(
            sync_fixed(rendezvous)?,
            None,
            ordinal,
            &payload,
            client.time()?,
        )?)
    }

    pub fn relay_seconds(&self, platform: Arc<dyn SyncPlatform>) -> Result<u64, CoreError> {
        Ok(self.client(&Platform(platform))?.time()?)
    }

    pub fn removal_candidates(&self, lost: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, CoreError> {
        let ids = device_ids(lost)?;
        Ok(self
            .epoch
            .roster()
            .removal_candidates(&ids, self.device.keys.candidate()?.id)?
            .into_iter()
            .map(|id| id.to_vec())
            .collect())
    }


}

impl SyncGroupAction {
    fn devices(&self, id: Device) -> Vec<SyncDeviceStatus> {
        let epoch = &self.epoch;
        epoch
            .roster()
            .active_devices()
            .into_iter()
            .map(|(member, revision)| SyncDeviceStatus {
                id: member.to_vec(),
                revision,
                own: member == id,
                joined_with_phrase: epoch.roster().admitted_by_recovery(&member),
            })
            .collect()
    }

    pub(super) fn acquire_initial_lease(&self, platform: &Platform, client: &Client<'_>) -> SyncResult<Lease> {
        use ararat_core::sync::transport::SNAPSHOT_CLEANUP;
        let clock = rotation::paced_clock(client, u64::MAX, |_| Ok(()));
        let paced = self.client(platform)?.with_relay_clock(&clock);
        let seconds = client.time()?;
        for _ in 0..88 {
            match paced.acquire_initial(self.epoch.roster_tip(), seconds) {
                Err(error) if error.0 == SNAPSHOT_CLEANUP => {}
                result => return result,
            }
        }
        paced.acquire_initial(self.epoch.roster_tip(), seconds)
    }

    fn prepare_device_rotation(
        &self, workspace: &WorkspaceStore, lost: Vec<Vec<u8>>, keep: Vec<Vec<u8>>,
        adapter: &Platform,
    ) -> Result<(Lease, ararat_core::sync::membership::Proposal), CoreError> {
        use ararat_core::sync::membership::{DeviceRotation, Proposal, RecoverySelection};
        if !workspace.sync_can_change_membership()? {
            return Err(invalid(
                "Membership changes require an active verified writer.",
            ));
        }
        let lost = device_ids(lost)?;
        let keep = device_ids(keep)?;
        let client = self.client(adapter)?;
        let mut snapshot_id = [0; 16];
        getrandom::fill(&mut snapshot_id).map_err(|_| invalid("OS randomness unavailable."))?;
        let clock = rotation::paced_clock(&client, u64::MAX, |_| Ok(()));
        let reader = self.client(adapter)?.with_relay_clock(&clock);
        let (staged, _) = self.stage(&reader, workspace, None)?;
        let seconds = client.time()?;
        let lease = client.acquire_rotation(self.epoch.roster_tip(), snapshot_id, seconds)?;
        let proposal = (|| {
            let lease_id = lease.id;
            let candidate = self.device.keys.candidate()?;
            let clock = rotation::paced_clock(&client, 1500, |now| client.renew_rotation(lease_id, candidate, None, now));
            let paced = self.client(adapter)?.with_relay_clock(&clock);
            let seed = epoch_key(&self.secrets.content, self.epoch.group(), self.epoch.epoch(), "relay");
            let state = CatchUp {
                epoch: &self.epoch, previous: None, read_seed: &seed,
                relay_millis: seconds.saturating_mul(1000), recovery_approval: None,
            }.rotation_state(&paced, staged, &lease)?;
            let proposal = Proposal::rotate(DeviceRotation {
                epoch: &self.epoch,
                author: &self.device.keys,
                selection: RecoverySelection {
                    lost: &lost,
                    keep: &keep,
                },
                lease: lease.id,
                snapshot_id,
                cut: &state,
            })?;
            workspace.store.finish_check()?;
            Ok(proposal)
        })();
        let proposal = match proposal {
            Ok(proposal) => proposal,
            Err(error) => {
                if let Ok(now) = client.time() { let _ = client.release_initial(lease.id, now); }
                return Err(error);
            }
        };
        Ok((lease, proposal))
    }

}

#[uniffi::export]
pub fn sync_candidate_code(candidate: Vec<u8>) -> Result<String, CoreError> {
    let candidate = Candidate::parse(&wire::decode(&candidate, 256)?)?;
    Ok(wire::hex(&candidate.id))
}

fn device_ids(ids: Vec<Vec<u8>>) -> Result<Vec<Device>, CoreError> {
    ids.into_iter().map(sync_fixed).collect()
}

#[uniffi::export]
pub fn restore_sync_group(
    bytes: Vec<u8>,
    platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncGroupAction>, CoreError> {
    restore_group(bytes, platform, None)
}

impl Credentials {
    fn verified_bootstrap(&self, adapter: &Platform) -> Result<(ararat_core::sync::transport::Bootstrap, Arc<Roster>), CoreError> {
        let client = Client::new(adapter, &self.origin, self.group, self.generation, Zeroizing::new(self.signing))?;
        let bootstrap = client.bootstrap(client.time()?, &self.operator)?;
        let roster = Roster::verify(&bootstrap.revisions, self.group, self.generation, self.genesis)?;
        if bootstrap.epoch < self.epoch {
            return Err(invalid("The relay returned an older epoch."));
        }
        Ok((bootstrap, Arc::new(roster)))
    }
}

#[uniffi::export]
pub fn restore_replica_group(bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<Arc<SyncGroupAction>, CoreError> {
    restore_replica(bytes, platform, None, false)
}

fn restore_replica(bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>, joining: Option<&WorkspaceStore>, replacing: bool) -> Result<Arc<SyncGroupAction>, CoreError> {
    let credentials = Credentials::read(bytes)?;
    let adapter = ReplicaTransport(Platform(platform));
    let client = Client::new(&adapter, &credentials.origin, credentials.group,
        credentials.generation, Zeroizing::new(credentials.signing))?;
    let bootstrap = client.replica_bootstrap(client.time()?, &credentials.operator)?;
    let roster = Roster::verify(&bootstrap.revisions, credentials.group, credentials.generation, credentials.genesis)?;
    let keys = credentials.device_keys();
    let local = keys.candidate()?.id;
    let revisions = bootstrap.revisions.len() as u64;
    let secrets = if let Some(workspace) = joining {
        if bootstrap.epoch < credentials.epoch {
            return Err(invalid("The relay returned an older epoch."));
        }
        let (target, _) = workspace.store.sync_paired_pin(local)?;
        if !target.still_admitted(&keys, &roster)? {
            return Err(StoreError("Signed roster no longer admits this device".into(), StoreFailure::SyncReview).into());
        }
        target.open_handoff(&keys, &roster, bootstrap.handoff.as_deref().ok_or_else(|| invalid("Missing admission handoff"))?)?
    } else if replacing && bootstrap.epoch > credentials.epoch {
        let handoff = bootstrap.handoff.as_deref().ok_or_else(|| invalid("Missing replacement handoff"))?;
        let keys = roster.open_handoff(bootstrap.epoch, &local, &credentials.sealing, handoff)?;
        EpochSecrets { content: Zeroizing::new(keys[1]), recovery: Zeroizing::new(keys[0]) }
    } else {
        if bootstrap.epoch != credentials.epoch || !roster.active_devices().iter().any(|(id,_)| *id == local) {
            return Err(invalid("The initial group changed. Review the workspace again."));
        }
        EpochSecrets {
            content: Zeroizing::new(credentials.content), recovery: Zeroizing::new(credentials.recovery),
        }
    };
    let epoch = Epoch::from_roster(Arc::new(roster), bootstrap.epoch, &secrets.content)?;
    if epoch.roster_tip() != bootstrap.tip || epoch.revision() != revisions {
        return Err(invalid("Bootstrap does not match the signed roster."));
    }
    Ok(Arc::new(SyncGroupAction {
        download: Mutex::new(Some(joining.and_then(|w| w.receive.lock().unwrap().join.take()).unwrap_or_default())),
        origin: credentials.origin.clone(), operator: credentials.operator, epoch: Arc::new(epoch),
        secrets, device: Arc::new(SyncDeviceAction { keys }),
    }))
}

fn restore_group(
    bytes: Vec<u8>,
    platform: Arc<dyn SyncPlatform>,
    restored: Option<&WorkspaceStore>,
) -> Result<Arc<SyncGroupAction>, CoreError> {
    let credentials = Credentials::read(bytes)?;
    let adapter = Platform(platform);
    let (bootstrap, roster) = credentials.verified_bootstrap(&adapter)?;
    let device = ararat_core::sync::crypto::digest(&ararat_core::sync::crypto::public_key(
        &credentials.signing,
    ));
    if !roster.active_devices().iter().any(|(id, _)| *id == device) {
        if let Some(workspace) = restored
            && workspace.store.sync_restored_device()? == Some(device)
        {
            workspace.store.fence_removed_sync(&roster, bootstrap.tip, bootstrap.epoch)?;
        }
        return Err(invalid("Signed roster no longer admits this device"));
    }
    let secrets = if bootstrap.epoch == credentials.epoch {
        EpochSecrets {
            content: Zeroizing::new(credentials.content),
            recovery: Zeroizing::new(credentials.recovery),
        }
    } else {
        let handoff = bootstrap
            .handoff
            .ok_or_else(|| invalid("The verified epoch handoff is unavailable."))?;
        let keys = roster.open_handoff(bootstrap.epoch, &device, &credentials.sealing, &handoff)?;
        EpochSecrets {
            content: Zeroizing::new(keys[1]),
            recovery: Zeroizing::new(keys[0]),
        }
    };
    let epoch = Epoch::from_roster(roster, bootstrap.epoch, &secrets.content)?;
    if epoch.roster_tip() != bootstrap.tip {
        return Err(invalid("Bootstrap does not match the signed roster."));
    }
    Ok(Arc::new(SyncGroupAction {
        download: Mutex::new(Some(Default::default())),
        origin: credentials.origin.clone(),
        operator: credentials.operator,
        epoch: Arc::new(epoch),
        secrets,
        device: Arc::new(SyncDeviceAction {
            keys: DeviceKeys {
                signing: Zeroizing::new(credentials.signing),
                sealing: Zeroizing::new(credentials.sealing),
            },
        }),
    }))
}

#[derive(uniffi::Record)]
pub struct SyncDailyLimit {
    pub reset: Option<u64>,
}

#[derive(uniffi::Record)]
pub struct SyncReceipt {
    pub group: Arc<SyncGroupAction>,
    pub devices: Vec<SyncDeviceStatus>,
    pub progress: String,
    pub wait: Option<u64>,
    pub waiting_for_lease: bool,
    pub heads_changed: bool,
    pub history_resume: Option<u64>,
    pub daily_limit: Option<SyncDailyLimit>,
    pub storage_full: Option<bool>,
}

#[uniffi::export]
pub fn run_credential_sync(
    workspace: Arc<WorkspaceStore>,
    bytes: Vec<u8>,
    platform: Arc<dyn SyncPlatform>,
    send: bool,
) -> Result<SyncReceipt, CoreError> {
    let credentials = Credentials::read(bytes)?;
    let result = workspace.receive_cycle(
        crate::SyncCycle {
            origin: credentials.origin.clone(),
            group: credentials.group.to_vec(),
            generation: credentials.generation.to_vec(),
            genesis_key: credentials.genesis.to_vec(),
            operator: credentials.operator.to_vec(),
            device_seed: credentials.signing.to_vec(),
            epoch_secret: credentials.content.to_vec(),
            sealing_secret: Some(credentials.sealing.to_vec()),
            prior_secret: None,
            recovery_approval: None,
            reenrollment_approval: None,
        },
        platform, send,
    )?;
    let group = Arc::new(SyncGroupAction {
        download: Mutex::new(Some(Default::default())),
        epoch: result.epoch,
        origin: credentials.origin.clone(),
        operator: credentials.operator,
        secrets: EpochSecrets {
            content: result.content,
            recovery: result.recovery.unwrap_or_else(|| Zeroizing::new(credentials.recovery)),
        },
        device: Arc::new(SyncDeviceAction { keys: DeviceKeys {
            signing: Zeroizing::new(credentials.signing),
            sealing: Zeroizing::new(credentials.sealing),
        }}),
    });
    let devices = group.devices(group.device.keys.candidate()?.id);
    Ok(SyncReceipt {
        group, devices, history_resume: result.history_resume, wait: result.wait, daily_limit: result.daily_limit,
        waiting_for_lease: result.waiting_for_lease, heads_changed: result.heads_changed,
        storage_full: result.storage_full,
        progress: result.notice.unwrap_or(workspace.sync_writer_progress()?),
    })
}

#[derive(uniffi::Record)]
pub struct SyncReservedPairing {
    pub slot: Vec<u8>,
    pub expires: u64,
    pub now: u64,
}

#[uniffi::export]
impl SyncDeviceAction {
    pub fn pairing_credential(&self) -> Vec<u8> {
        [self.keys.signing.as_slice(), self.keys.sealing.as_slice()].concat()
    }

    #[uniffi::constructor]
    pub fn restore_pairing_credential(bytes: Vec<u8>) -> Result<Arc<Self>, CoreError> {
        let bytes = Zeroizing::new(bytes);
        let key: &[u8; 64] = bytes.as_slice().try_into()
            .map_err(|_| invalid("Invalid pending pairing credential."))?;
        let (signing, sealing) = key.split_at(32);
        Ok(Arc::new(Self {
            keys: DeviceKeys {
                signing: Zeroizing::new(signing.try_into().unwrap()),
                sealing: Zeroizing::new(sealing.try_into().unwrap()),
            },
        }))
    }

    pub fn reserve_invitation(
        &self,
        deployment: SyncDeployment,
        rendezvous: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReservedPairing, CoreError> {
        let adapter = Platform(platform);
        let client = self.pair_client(&adapter, &deployment)?;
        let now = client.time()?;
        let (slot, expires) =
            client.reserve_pair(sync_fixed(rendezvous)?, self.keys.candidate()?.sign)?;
        let now = if expires > now.saturating_add(300) { client.fresh_time()? } else { now };
        Ok(SyncReservedPairing {
            slot: slot.to_vec(),
            now,
            expires,
        })
    }

    pub fn send_pairing_start(
        &self,
        deployment: SyncDeployment,
        rendezvous: Vec<u8>,
        slot: Vec<u8>,
        ke1: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let payload = wire::encode(&wire::array([
            wire::bytes(self.keys.candidate()?.sign),
            wire::bytes(ke1),
        ]));
        self.pairing_send(deployment, rendezvous, slot, 1, payload, platform)
    }

    pub fn pairing_send(
        &self,
        deployment: SyncDeployment,
        rendezvous: Vec<u8>,
        slot: Vec<u8>,
        ordinal: u64,
        payload: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let adapter = Platform(platform);
        let client = self.pair_client(&adapter, &deployment)?;
        Ok(client.send_pair(
            sync_fixed(rendezvous)?,
            Some(sync_fixed(slot)?),
            ordinal,
            &payload,
            0,
        )?)
    }

    pub fn pairing_inbox(
        &self,
        deployment: SyncDeployment,
        rendezvous: Vec<u8>,
        slot: Vec<u8>,
        ordinal: u64,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let adapter = Platform(platform);
        let client = self.pair_client(&adapter, &deployment)?;
        Ok(client.poll_pair(sync_fixed(rendezvous)?, Some(sync_fixed(slot)?), ordinal, 0)?)
    }

    pub fn pairing_seconds(
        &self,
        deployment: SyncDeployment,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<u64, CoreError> {
        Ok(self.pair_client(&Platform(platform), &deployment)?.time()?)
    }
}

impl SyncDeviceAction {
    fn pair_client<'a>(
        &self,
        adapter: &'a Platform,
        deployment: &SyncDeployment,
    ) -> SyncResult<Client<'a>> {
        let generation = deployment.generation.as_slice().try_into().map_err(|_| {
            ararat_core::storage::StoreError::new("Invalid deployment generation".into())
        })?;
        Client::new(
            adapter,
            &deployment.origin,
            [0; 16],
            generation,
            self.keys.signing.clone(),
        ).map(Client::for_replica_pair)
    }
}

#[uniffi::export]
impl SyncPairingSponsor {
    pub fn start_reserved(&self, payload: Vec<u8>, now: u64) -> Result<Vec<u8>, CoreError> {
        let value = wire::decode(&payload, 4096)?;
        let [key, ke1] = value
            .as_array()
            .map(Vec::as_slice)
            .ok_or_else(|| invalid("Invalid pairing message."))?
        else {
            return Err(invalid("Invalid pairing message."));
        };
        let key = key
            .as_bytes()
            .ok_or_else(|| invalid("Invalid pairing signing key."))?;
        let ke1 = ke1
            .as_bytes()
            .ok_or_else(|| invalid("Invalid pairing message."))?;
        self.start(ke1.clone(), key.clone(), now)
    }
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn recovery_devices(&self) -> Vec<SyncDeviceStatus> {
        self.group
            .epoch
            .roster()
            .active_devices()
            .into_iter()
            .map(|(id, revision)| SyncDeviceStatus {
                id: id.to_vec(),
                revision,
                own: false,
                joined_with_phrase: self.group.epoch.roster().admitted_by_recovery(&id),
            })
            .collect()
    }
}
