mod recovery;
pub use recovery::*;
pub(super) mod rotation;
pub(crate) use rotation::*;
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

#[derive(uniffi::Record)]
pub struct SyncArchiveExpiry {
    pub within_week: u64,
    pub other_profiles: u64,
    pub next_warning_ms: Option<u64>,
    pub removed: u64,
}

#[derive(uniffi::Record, Clone)]
pub struct SyncDeployment {
    pub origin: String,
    pub generation: Vec<u8>,
    pub operator: Vec<u8>,
}

#[uniffi::export]
pub fn default_sync_deployment() -> SyncDeployment {
    SyncDeployment {
        origin: setup::DEFAULT_ORIGIN.into(),
        generation: setup::decode_text(setup::DEFAULT_GENERATION).unwrap(),
        operator: setup::decode_text(setup::DEFAULT_OPERATOR).unwrap(),
    }
}

#[uniffi::export]
pub fn sync_credential_deployment(bytes: Vec<u8>) -> Result<SyncDeployment, CoreError> {
    let saved = Credentials::read(bytes)?;
    Ok(SyncDeployment {
        origin: saved.origin.clone(),
        generation: saved.generation.to_vec(),
        operator: saved.operator.to_vec(),
    })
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
    PageAlreadyOpen,
    RetryDeadline,
    LocalClear,
    LocalExpiry,
    AutomaticReset,
}

#[derive(uniffi::Record)]
pub struct SyncProfileRemovals {
    pub through: i64,
    pub message: String,
}

#[derive(uniffi::Record)]
pub struct SyncNotices {
    pub restore: Option<SyncRestoreNotice>,
    pub not_removed: Vec<Vec<u8>>,
}

#[derive(uniffi::Record)]
pub struct SyncRestoreNotice {
    pub first: u64,
    pub count: u64,
    pub title: String,
    pub url: Option<String>,
    pub reason: SyncRestoreLoss,
}

fn restore_notice(first: u64, notices: &[Notice], workspace: &ararat_core::model::Workspace) -> Option<SyncRestoreNotice> {
    let mut losses = notices.iter().filter_map(|notice| match notice {
        Notice::RestoreDiscarded { title, url, reason, .. } => Some((title, url, reason)),
        Notice::Matched { .. } | Notice::NotRemoved { .. } => None,
    });
    let (title, url, reason) = losses.next()?;
    Some(SyncRestoreNotice {
        first,
        count: 1 + losses.count() as u64,
        title: title.clone(),
        url: url.clone(),
        reason: match reason {
            RestoreLoss::RemoteDeletion if url.as_ref().is_some_and(|url| workspace.items.values().any(|item|
                matches!(&item.kind, ararat_core::model::ItemKind::Tab { url: current, .. } if current == url)
                    && !workspace.is_archived(&item.id))) => SyncRestoreLoss::PageAlreadyOpen,
            RestoreLoss::RemoteDeletion => SyncRestoreLoss::RemoteDeletion,
            RestoreLoss::RetryDeadline => SyncRestoreLoss::RetryDeadline,
            RestoreLoss::LocalClear => SyncRestoreLoss::LocalClear,
            RestoreLoss::LocalExpiry => SyncRestoreLoss::LocalExpiry,
            RestoreLoss::AutomaticReset => SyncRestoreLoss::AutomaticReset,
        },
    })
}

#[test]
fn remote_deletion_notice_tracks_whether_the_address_is_still_open() {
    let mut workspace = ararat_core::model::Workspace::default();
    workspace.create_space("w", "Home", "home").unwrap();
    let url = "https://page.test/";
    workspace.create_tab("w", url).unwrap();
    let id = workspace.selected("w").unwrap().to_owned();
    let notices = [Notice::RestoreDiscarded {
        key: wire::Key::v1("item", "deleted"), title: "Draft".into(),
        url: Some(url.into()), reason: RestoreLoss::RemoteDeletion,
    }];
    let reason = |workspace: &ararat_core::model::Workspace| restore_notice(0, &notices, workspace).unwrap().reason;
    assert!(matches!(reason(&workspace), SyncRestoreLoss::PageAlreadyOpen));
    workspace.set_tab_url(&id, "https://next.test/").unwrap();
    assert!(matches!(reason(&workspace), SyncRestoreLoss::RemoteDeletion));
    workspace.set_tab_url(&id, url).unwrap();
    workspace.archive_item(&id).unwrap();
    assert!(matches!(reason(&workspace), SyncRestoreLoss::RemoteDeletion));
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
    pub replacement_edits: u64,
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

    fn handoff(&self, roster: &Roster, epoch: u64, handoff: Option<Vec<u8>>) -> SyncResult<(Vec<u8>, EpochSecrets)> {
        let device = ararat_core::sync::crypto::digest(&ararat_core::sync::crypto::public_key(&self.signing));
        let handoff = handoff.ok_or_else(|| StoreError::new("Missing epoch handoff".into()))?;
        let keys = roster.open_handoff(epoch, &device, &self.sealing, &handoff)?;
        Ok((handoff, EpochSecrets { content: Zeroizing::new(keys[1]), recovery: Zeroizing::new(keys[0]) }))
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
        if replica.forked() {
            let bootstrap = client.replica_bootstrap(client.time()?, &self.operator)?;
            let roster = Roster::verify(&bootstrap.revisions, self.group, self.generation, self.genesis)?;
            if replica.confirm_replacement(&roster)? {
                return Err(StoreError("Writer replaced".into(), StoreFailure::SyncReview));
            }
            if replica.confirm_removal(&roster)? {
                return Err(StoreError("Signed roster no longer admits this device".into(), StoreFailure::SyncReview));
            }
            if replica.rotation_conflict() && bootstrap.epoch > self.epoch {
                let (handoff, keys) = self.handoff(&roster, bootstrap.epoch, bootstrap.handoff)?;
                let epoch = Epoch::from_roster(Arc::new(roster), bootstrap.epoch, &keys.content)?;
                if epoch.roster_tip() != bootstrap.tip {
                    return Err(StoreError::new("Bootstrap does not match the signed roster.".into()));
                }
                return if replica.follow_rotation(client, &epoch, &self.content, &keys, handoff)? {
                    self.rotated(replica, epoch.epoch(), &keys)
                } else {
                    Err(StoreError::http(409))
                };
            }
        }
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
                    let (handoff, keys) = self.handoff(&roster, bootstrap.epoch, bootstrap.handoff)?;
                    *content = *keys.content;
                    read = epoch_key(&content, self.group, bootstrap.epoch, "relay");
                    rotation = Some((handoff, keys));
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

#[uniffi::export]
impl WorkspaceStore {
    pub fn restore_replica_join(&self, bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<Arc<SyncGroupAction>, CoreError> {
        if self.replica_active() && !self.store.replica_retired()? {
            return Err(invalid("The workspace already joined."));
        }
        restore_replica(bytes, platform, Some(self), None, false)
    }

    pub fn schedule_replica(
        &self,
        bytes: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
        resumed: bool,
    ) -> Result<Option<u64>, CoreError> {
        let credentials = Credentials::read(bytes)?;
        let transport = ReplicaTransport(Platform(platform));
        let next = self.store.schedule_replica(resumed, || {
            Client::new(&transport, &credentials.origin, credentials.group,
                credentials.generation, Zeroizing::new(credentials.signing))?.time()
        });
        Ok(next?)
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
            Notice::RestoreDiscarded { .. } | Notice::NotRemoved { .. } => None,
        });
        let before = self.sync_install_count();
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
            self.with_workspace_install(|publish| {
                publish(replica.local_workspace()?);
                Ok(())
            })?;
            if replica.forked() && !replica.retired() && replica.replaced_by().is_none() {
                if replica.rotation_conflict() && matches!(result, Err(StoreError(_, StoreFailure::TemporaryNetwork | StoreFailure::Http(429, _)))) {
                    result?;
                }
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
                installed: self.sync_install_count() != before,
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

    pub fn read_archive_clock(&self, credentials: Option<Vec<u8>>, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        let credentials = credentials.and_then(|bytes| Credentials::read(bytes).ok());
        let origin = credentials.as_ref().map(|saved| saved.origin.as_str());
        Ok(self.store.read_archive_clock(&ReplicaTransport(Platform(platform)), origin)?)
    }

    pub fn confirm_replica_reset(&self, review: SyncResetReview) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| {
            replica.refresh_pending()?;
            let current = replica.review().filter(|r| SyncResetReview::from(*r) == review)
                .ok_or_else(StoreError::stale_reset)?;
            replica.decide(current, true)
        })?)
    }

    pub fn replica_archive_expiry(&self, window_id: String, now_ms: u64) -> Result<Option<SyncArchiveExpiry>, CoreError> {
        if !self.replica_active() { return Ok(None) }
        Ok(self.store.with_replica(|replica| {
            if replica.retired() || replica.replaced_by().is_some() { return Ok(None) }
            let mut view = replica.local_workspace()?;
            let retention = replica.archive_retention(&view, now_ms)?;
            let clearing = self.store.waiting_clear();
            view.repair_tree();
            let profile = view.shown_space(&window_id)
                .and_then(|id| view.spaces.iter().find(|space| space.id == id)).map(|space| &space.profile);
            let mut within_week = 0;
            let mut other_profiles = 0;
            let mut next_warning_ms = None;
            let mut tree = None;
            for row in view.archive_except(&clearing) {
                let count = if view.archive_visible_in(&row.id, profile) { &mut within_week } else { &mut other_profiles };
                let mut add = |item: &crate::Item| {
                    if clearing.contains(&item.id) { return }
                    let Some(deadline) = retention.deadlines.get(&item.id) else { return };
                    let warning = deadline.saturating_sub(7 * 86_400_000);
                    if warning <= now_ms {
                        *count += 1;
                    } else {
                        next_warning_ms = Some(next_warning_ms.map_or(warning, |next: u64| next.min(warning)));
                    }
                };
                if matches!(row.kind, crate::ItemKind::Split { .. }) {
                    for member in tree.get_or_insert_with(|| crate::SidebarTree::new(&view)).archived_members(&row.id) {
                        add(member);
                    }
                } else {
                    add(row);
                }
            }
            Ok(Some(SyncArchiveExpiry {
                within_week,
                other_profiles,
                next_warning_ms,
                removed: replica.archive_removals()? as u64,
            }))
        })?)
    }

    pub fn dismiss_archive_removals(&self, shown: u64) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| replica.dismiss_archive_removals(shown as usize))?)
    }

    pub fn sync_profile_removals(&self) -> Result<Option<SyncProfileRemovals>, CoreError> {
        let rows = self.store.profile_removals()?;
        let Some(&(through, _)) = rows.last() else { return Ok(None) };
        Ok(Some(SyncProfileRemovals {
            through,
            message: rows.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join("\n"),
        }))
    }

    pub fn dismiss_sync_profile_removals(&self, through: i64) -> Result<(), CoreError> {
        Ok(self.store.dismiss_profile_removals(through)?)
    }

    pub fn replica_notices(&self) -> Result<SyncNotices, CoreError> {
        let (first, notices) = self.store.replica_notices()?;
        let not_removed = notices.iter().find_map(|notice| match notice {
            Notice::NotRemoved { devices } => Some(devices.iter().map(|id| id.to_vec()).collect()),
            _ => None,
        }).unwrap_or_default();
        Ok(SyncNotices { restore: restore_notice(first, &notices, &self.workspace.lock().unwrap()), not_removed })
    }

    pub fn dismiss_replica_not_removed(&self, devices: Vec<Vec<u8>>) -> Result<(), CoreError> {
        let devices = device_ids(devices)?;
        Ok(self.store.with_replica(|replica| replica.dismiss_not_removed(&devices))?)
    }

    pub fn dismiss_replica_restores(&self, first: u64, count: u64) -> Result<Option<SyncRestoreNotice>, CoreError> {
        let (first, notices) = self.store.with_replica(|replica| {
            replica.dismiss_restores(first, count)?;
            Ok((replica.restore_offset(), replica.notices().to_vec()))
        })?;
        Ok(restore_notice(first, &notices, &self.workspace.lock().unwrap()))
    }

    pub fn dismiss_replica_match(&self) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| replica.dismiss_match())?)
    }

    pub fn archive_install_count(&self) -> u64 {
        self.archive_installs.load(std::sync::atomic::Ordering::Acquire)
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
        Ok(SyncReplicaPending { replacement_edits: counts.replacement_edits, sealed: counts.sealed, edits: counts.edits, items: counts.items })
    }

    pub fn saved_epoch(&self) -> Result<u64, CoreError> {
        Ok(self.store.saved_epoch()?)
    }

    pub fn saved_group_id(&self) -> Result<Vec<u8>, CoreError> {
        Ok(self.store.saved_group_id()?.to_vec())
    }

    pub fn missing_key_writer(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.store.missing_key_writer()?.map(|id| id.to_vec()))
    }

    pub fn pending_replica_installation(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.store.pending_replica_installation()?.map(|device| device.to_vec()))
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
        match self.store.replica_installed(sync_fixed(sync_credential_device(bytes)?)?) {
            Err(StoreError(_, StoreFailure::RestoredWriter)) if self.store.moved_pairing()? =>
                Err(invalid(ararat_core::sync::replica::RecoveryPlan::KEY_MISMATCH)),
            result => Ok(result?),
        }
    }

    pub fn active_replica_replacement(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.store.active_replacement()?.map(|id| id.to_vec()))
    }

    pub fn replica_retired(&self) -> Result<bool, CoreError> {
        Ok(self.store.replica_retired()?)
    }

    pub fn moved_pairing(&self) -> Result<bool, CoreError> {
        Ok(self.store.moved_pairing()?)
    }

    pub fn replica_active(&self) -> bool {
        self.store.replica_active()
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
pub fn restore_replica_group(bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<Arc<SyncGroupAction>, CoreError> {
    restore_replica(bytes, platform, None, None, false)
}

fn restore_replica(bytes: Vec<u8>, platform: Arc<dyn SyncPlatform>, joining: Option<&WorkspaceStore>, replacing: Option<&WorkspaceStore>, following: bool) -> Result<Arc<SyncGroupAction>, CoreError> {
    let credentials = Credentials::read(bytes)?;
    let adapter = ReplicaTransport(Platform(platform));
    let client = Client::new(&adapter, &credentials.origin, credentials.group,
        credentials.generation, Zeroizing::new(credentials.signing))?;
    let bootstrap = client.replica_bootstrap(client.time()?, &credentials.operator)?;
    let checked = |e: StoreError| if replacing.is_some() { reenrollment::unverified(e) } else { e.into() };
    let roster = Roster::verify(&bootstrap.revisions, credentials.group, credentials.generation, credentials.genesis).map_err(checked)?;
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
    } else if let Some(workspace) = replacing
        && !(following && workspace.store.follows_copy(&roster, local)?)
        && workspace.store.remember_copy_removal(&roster, &bootstrap.revisions, local, None)?
    {
        return Err(reenrollment::retirement(workspace)?);
    } else if replacing.is_some() && bootstrap.epoch > credentials.epoch {
        let handoff = bootstrap.handoff.as_deref().ok_or_else(|| invalid("Missing replacement handoff"))?;
        let keys = roster.open_handoff(bootstrap.epoch, &local, &credentials.sealing, handoff).map_err(checked)?;
        EpochSecrets { content: Zeroizing::new(keys[1]), recovery: Zeroizing::new(keys[0]) }
    } else {
        if bootstrap.epoch != credentials.epoch || !roster.active_devices().iter().any(|(id,_)| *id == local) {
            return Err(invalid("The initial group changed. Review the workspace again."));
        }
        EpochSecrets {
            content: Zeroizing::new(credentials.content), recovery: Zeroizing::new(credentials.recovery),
        }
    };
    let epoch = Epoch::from_roster(Arc::new(roster), bootstrap.epoch, &secrets.content).map_err(checked)?;
    if epoch.roster_tip() != bootstrap.tip || epoch.revision() != revisions {
        return Err(invalid(if replacing.is_some() { "Invalid replacement history" } else { "Bootstrap does not match the signed roster." }));
    }
    Ok(Arc::new(SyncGroupAction {
        download: Mutex::new(Some(joining.and_then(|w| w.join_download.lock().unwrap().take()).unwrap_or_default())),
        origin: credentials.origin.clone(), operator: credentials.operator, epoch: Arc::new(epoch),
        secrets, device: Arc::new(SyncDeviceAction { keys }),
    }))
}


#[derive(uniffi::Record)]
pub struct SyncDailyLimit {
    pub reset: Option<u64>,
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

pub(super) fn previous_writer(
    credentials: Option<Vec<u8>>, deployment: &SyncDeployment,
) -> Result<Option<(Device, u64)>, CoreError> {
    let Some(bytes) = credentials else { return Ok(None) };
    let old = Credentials::read(bytes)?;
    if old.origin != deployment.origin || old.operator.as_slice() != deployment.operator.as_slice() {
        return Err(invalid("Check the sync server origin and operator public key against the previous deployment."));
    }
    Ok(Some((old.device_keys().candidate()?.id, old.epoch)))
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn verify_group_retirement(&self, credentials: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        let keys = Credentials::read(credentials)?;
        let transport = ReplicaTransport(Platform(platform));
        let client = Client::new(&transport, &keys.origin, keys.group, keys.generation, Zeroizing::new(keys.signing))?;
        Ok(self.store.verify_group_retirement(&client, &keys.operator)?)
    }

    pub fn prepare_new_group(
        &self, deployment: SyncDeployment, credentials: Option<Vec<u8>>, backup: String,
        staged: Option<Vec<u8>>, creation: Option<Vec<u8>>,
    ) -> Result<Arc<SyncGenesisAction>, CoreError> {
        self.admit(true)?;
        let generation = sync_fixed(deployment.generation.clone())?;
        self.store.check_new_group(generation, previous_writer(credentials, &deployment)?)?;
        self.prepare_creation(deployment, backup, "{}".into(), staged, creation)
    }

    pub fn prepare_creation(
        &self, deployment: SyncDeployment, backup: String, choices: String,
        staged: Option<Vec<u8>>, creation: Option<Vec<u8>>,
    ) -> Result<Arc<SyncGenesisAction>, CoreError> {
        let operator = sync_fixed(deployment.operator.clone())?;
        if let Some(bytes) = staged {
            self.admit(true)?;
            let generation = sync_fixed(deployment.generation.clone())?;
            let keys = Credentials::read(bytes)?;
            if keys.generation == generation {
                if keys.operator != operator {
                    return Err(invalid("Use the operator public key from the approved request."));
                }
                let genesis = Genesis::resume_creation(
                    &creation.ok_or_else(|| invalid("Missing approved creation request."))?,
                    &operator, keys.device_keys(), EpochSecrets {
                        content: Zeroizing::new(keys.content), recovery: Zeroizing::new(keys.recovery),
                    }, deployment.origin,
                )?;
                if genesis.request.group != keys.group || genesis.request.generation != generation {
                    return Err(invalid("The approved request does not match this Mac."));
                }
                let backup = self.creator_backup(backup, &parse_json(&choices)?)?;
                return Ok(Arc::new(SyncGenesisAction { genesis, backup }));
            }
        }
        self.prepare_replica_genesis(deployment.origin, deployment.generation, backup, choices)
    }

    pub fn finish_new_group(&self, credentials: Vec<u8>) -> Result<bool, CoreError> {
        Ok(self.store.finish_new_group(sync_fixed(sync_credential_device(credentials)?)?)?)
    }
}

#[derive(uniffi::Record)]
pub struct SyncApprovedCreation {
    pub credentials: Vec<u8>,
    pub creation: Vec<u8>,
}

#[uniffi::export]
impl SyncGenesisAction {
    pub fn approve_new_group(
        &self, deployment: SyncDeployment, proof: Vec<u8>,
    ) -> Result<SyncApprovedCreation, CoreError> {
        let request = &self.genesis.request;
        if request.origin != deployment.origin || request.generation.as_slice() != deployment.generation.as_slice() {
            return Err(invalid("The deployment changed. Go back and request approval again."));
        }
        let operator = sync_fixed(deployment.operator)?;
        let signature = request.import_signature(&operator, &proof)
            .map_err(|_| invalid("Proof rejected. Check the server and paste the proof for this request."))?;
        Ok(SyncApprovedCreation {
            credentials: self.provisioned(operator)?.credential_bytes()?,
            creation: self.genesis.create_body(&operator, &signature)?,
        })
    }

    pub fn start_new_group(
        &self, workspace: Arc<WorkspaceStore>, credentials: Option<Vec<u8>>, deployment: SyncDeployment,
        proof: Vec<u8>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        workspace.admit(true)?;
        if platform.recovery_read()?.is_some() { return Err(invalid("Finish the pending recovery first")); }
        let previous = previous_writer(credentials, &deployment)?;
        workspace.store.check_new_group(self.genesis.request.generation, previous)?;
        if !workspace.store.replica_backup_matches(&self.backup)? {
            return Err(invalid("Your workspace changed. Go back and request approval again to include your edits."));
        }
        let group = self.confirm_replica_provision(deployment.operator, proof, platform.clone())?;
        group.with_join(&workspace, &Platform(platform), true, |creator| {
            creator.start_new_group(&workspace.store, &self.backup, previous)?;
            Ok(())
        })
    }
}
