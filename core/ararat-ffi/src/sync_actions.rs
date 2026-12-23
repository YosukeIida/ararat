mod cycle;
#[cfg(test)]
mod cycle_test;
pub(crate) use cycle::{Receive, CycleTransport, Received};
mod session;
pub use session::*;
pub(crate) use session::rotation::paced_clock;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ararat_core::sync::{
    InitialRole, Publication, PublicationStep, Result as SyncResult,
    catchup::{CatchUp, Staged},
    crypto::{Epoch, epoch_key},
    initial::{Choices, Preview},
    membership::{AdmissionTarget, Candidate, DeviceKeys, EpochSecrets, Genesis},
    pairing::{Joiner, JoinerChannel, Sponsor, SponsorChannel},
    roster::Roster,
    snapshot::{self, Purpose},
    transport::{Client, Lease},
    wire::{self, Device},
};
use zeroize::Zeroizing;

use crate::{CoreError, Platform, SyncPlatform, WorkspaceSnapshot, WorkspaceStore, sync_fixed};

fn invalid(message: &str) -> CoreError {
    CoreError::Store {
        message: message.into(),
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(data: &str) -> Result<T, CoreError> {
    serde_json::from_str(data).map_err(|err| invalid(&err.to_string()))
}

fn to_json<T: serde::Serialize>(value: &T) -> Result<String, CoreError> {
    serde_json::to_string(value).map_err(|err| invalid(&err.to_string()))
}

#[derive(uniffi::Object)]
pub struct SyncGenesisAction {
    genesis: Genesis,
    backup: PathBuf,
}

#[derive(uniffi::Object)]
pub struct SyncGroupAction {
    download: Mutex<Option<ararat_core::sync::replica::JoinDownload>>,
    epoch: Arc<Epoch>,
    secrets: EpochSecrets,
    device: Arc<SyncDeviceAction>,
    origin: String,
    operator: Device,
}

#[derive(uniffi::Object)]
pub struct SyncDeviceAction {
    keys: DeviceKeys,
}

#[derive(uniffi::Object)]
pub struct SyncLeaseAction {
    lease: Mutex<Lease>,
    started: std::sync::atomic::AtomicBool,
}

#[uniffi::export]
impl SyncLeaseAction {
    pub fn lease_id(&self) -> Vec<u8> {
        self.lease.lock().unwrap().id.to_vec()
    }
}

#[derive(uniffi::Record)]
pub struct SyncInitialPreview {
    pub approval: Vec<u8>,
    pub readiness: bool,
    pub preview_json: String,
}

#[derive(uniffi::Record)]
pub struct SyncInitialApproval {
    pub backup: String,
    pub approval: Vec<u8>,
    pub choices: String,
    pub creator: bool,
}

#[derive(uniffi::Enum)]
pub enum SyncPublicationStep {
    Sent,
    NeedsLease,
    NeedsApproval { preview: SyncInitialPreview },
    Installed { snapshot: WorkspaceSnapshot },
}

fn summary(preview: &Preview) -> Result<SyncInitialPreview, CoreError> {
    Ok(SyncInitialPreview {
        approval: preview.approved_content.to_vec(),
        readiness: preview.ready(),
        preview_json: to_json(&preview.review()?)?,
    })
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn initial_sync_preflight(&self) -> Result<String, CoreError> {
        let preview = ararat_core::sync::initial::creator_preview(
            [0; 16], &self.workspace.lock().unwrap(), &Choices::default(),
        )?;
        to_json(&preview.review()?["oversized"])
    }

    pub fn initial_sync_backup(&self, path: String) -> Result<(), CoreError> {
        self.admit(true)?;
        self.store.sync_backup(path.into())?;
        Ok(())
    }

    pub fn initial_backup_matches(&self, path: String) -> Result<bool, CoreError> {
        self.admit(true)?;
        Ok(self.store.sync_initial_backup_matches(path.into())?)
    }

    pub fn prepare_replica_genesis(
        &self,
        origin: String,
        generation: Vec<u8>,
        backup: String,
        choices: String,
    ) -> Result<Arc<SyncGenesisAction>, CoreError> {
        self.admit(true)?;
        let generation = sync_fixed(generation)?;
        let choices: Choices = parse_json(&choices)?;
        let backup = PathBuf::from(backup);
        let local = self.store.sync_backup(backup.clone())?;
        let preview =
            ararat_core::sync::initial::creator_preview([0; 16], &local, &choices)?;
        if !preview.ready() {
            return Err(invalid(
                "Resolve preflight exclusions before creating a group.",
            ));
        }
        Ok(Arc::new(SyncGenesisAction {
            genesis: Genesis::generate(origin, generation)?,
            backup,
        }))
    }

    pub fn pinned_pairing_target(
        &self,
        rendezvous: Vec<u8>,
        candidate_id: Vec<u8>,
    ) -> Result<Vec<u8>, CoreError> {
        let target = self
            .store
            .sync_paired_target(sync_fixed(rendezvous)?, sync_fixed(candidate_id)?)?;
        Ok(wire::encode(&target.value()))
    }
}

#[uniffi::export]
impl SyncGenesisAction {
    pub fn provision_request(&self) -> Vec<u8> {
        wire::encode(&self.genesis.request.value())
    }

    pub fn backup_path(&self) -> String {
        self.backup.to_string_lossy().into_owned()
    }

    pub fn confirm_replica_provision(
        &self,
        operator_key: Vec<u8>,
        proof: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Arc<SyncGroupAction>, CoreError> {
        let operator = sync_fixed(operator_key)?;
        let genesis = &self.genesis;
        let signature = genesis.request.import_signature(&operator, &proof)?;
        let platform = Platform(platform);
        let client = Client::new(
            &platform,
            &genesis.request.origin,
            genesis.request.group,
            genesis.request.generation,
            genesis.keys.signing.clone(),
        )?;
        let seconds = client.time()?;
        if let Err(error) = client.create_replica(genesis, &operator, &signature, seconds) {
            let existing = client.replica_bootstrap(seconds, &operator).map_err(|_| error)?;
            if existing.revisions.as_slice() != std::slice::from_ref(&genesis.roster) {
                return Err(invalid("The relay already hosts a different genesis."));
            }
        }
        self.provisioned(operator)
    }

    pub fn confirm_provision(
        &self,
        operator_key: Vec<u8>,
        proof: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Arc<SyncGroupAction>, CoreError> {
        let operator = sync_fixed(operator_key)?;
        let genesis = &self.genesis;
        let signature = genesis.request.import_signature(&operator, &proof)?;
        let platform = Platform(platform);
        let client = Client::new(
            &platform,
            &genesis.request.origin,
            genesis.request.group,
            genesis.request.generation,
            genesis.keys.signing.clone(),
        )?;
        let seconds = client.time()?;
        if let Err(error) = client.create(genesis, &operator, &signature, seconds) {
            let existing = client.bootstrap(seconds, &operator).map_err(|_| error)?;
            if existing.revisions.first() != Some(&genesis.roster) {
                return Err(invalid("The relay already hosts a different genesis."));
            }
        }
        self.provisioned(operator)
    }
}

impl SyncGenesisAction {
    fn provisioned(&self, operator: Device) -> Result<Arc<SyncGroupAction>, CoreError> {
        let genesis = &self.genesis;
        Ok(Arc::new(SyncGroupAction {
            download: Mutex::new(Some(Default::default())),
            epoch: Arc::new(genesis.epoch()?),
            secrets: EpochSecrets {
                content: genesis.secrets.content.clone(),
                recovery: genesis.secrets.recovery.clone(),
            },
            device: Arc::new(SyncDeviceAction {
                keys: DeviceKeys {
                    signing: genesis.keys.signing.clone(),
                    sealing: genesis.keys.sealing.clone(),
                },
            }),
            origin: genesis.request.origin.clone(),
            operator,
        }))
    }
}

#[uniffi::export]
impl SyncDeviceAction {
    #[uniffi::constructor]
    pub fn generate() -> Result<Arc<Self>, CoreError> {
        Ok(Arc::new(Self {
            keys: DeviceKeys::generate()?,
        }))
    }

    pub fn candidate(&self) -> Result<Vec<u8>, CoreError> {
        Ok(wire::encode(&self.keys.candidate()?.value()))
    }

    pub fn finish_pairing(
        &self,
        workspace: Arc<WorkspaceStore>,
        origin: String,
        generation: Vec<u8>,
        operator: Vec<u8>,
        rendezvous: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Arc<SyncGroupAction>, CoreError> {
        let target = workspace
            .store
            .sync_paired_target(sync_fixed(rendezvous)?, self.keys.candidate()?.id)?;
        let generation = sync_fixed(generation)?;
        let operator = sync_fixed(operator)?;
        let platform = Platform(platform);
        let client = Client::new(
            &platform,
            &origin,
            target.group,
            generation,
            self.keys.signing.clone(),
        )?;
        let bootstrap = client.replica_bootstrap(client.time()?, &operator)?;
        let roster = Arc::new(Roster::verify(
            &bootstrap.revisions,
            target.group,
            generation,
            target.genesis,
        )?);
        let handoff = bootstrap
            .handoff
            .ok_or_else(|| invalid("The approved admission handoff is unavailable."))?;
        let secrets = target.open_handoff(&self.keys, &roster, &handoff)?;
        let epoch = Epoch::from_roster(roster, bootstrap.epoch, &secrets.content)?;
        if epoch.roster_tip() != bootstrap.tip {
            return Err(invalid("Bootstrap does not end at the verified roster."));
        }
        Ok(Arc::new(SyncGroupAction {
            download: Mutex::new(Some(Default::default())),
            epoch: Arc::new(epoch),
            secrets,
            origin,
            operator,
            device: Arc::new(SyncDeviceAction {
                keys: DeviceKeys {
                    signing: self.keys.signing.clone(),
                    sealing: self.keys.sealing.clone(),
                },
            }),
        }))
    }
}

impl SyncGroupAction {
    fn with_join<T>(
        &self, workspace: &WorkspaceStore, platform: &Platform, installing: bool,
        run: impl FnOnce(ararat_core::sync::replica::Creator<'_>) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        use ararat_core::{storage::{StoreError, StoreFailure}, sync::replica::Creator};
        use crate::SyncFailureKind;
        let mut cache = self.download.lock().unwrap().take().ok_or_else(|| invalid("Join already running"))?;
        let result = (|| {
            let client = self.client(platform)?;
            if installing && self.epoch.revision() == 1 {
                return run(Creator::verify(&client, &self.epoch, &self.secrets.content)?);
            }
            let requests = std::cell::Cell::new(0);
            let clock = || {
                if requests.get() >= session::rotation::INITIAL_BURST {
                    return Err(StoreError("Reading group data".into(), StoreFailure::JoinPending));
                }
                requests.set(requests.get() + 1);
                client.time()
            };
            let paced = self.client(platform)?.with_relay_clock(&clock);
            let join = if installing { Creator::approved_join } else { Creator::join };
            match join(&workspace.store, &paced, &self.epoch, &self.secrets.content, &mut cache) {
                Err(e) if e.1 == StoreFailure::GroupKeyChanged => {
                    let next = workspace.restore_replica_join(self.credential_bytes()?, platform.0.clone())?;
                    if next.epoch.epoch() > self.epoch.epoch() {
                        return Err(StoreError::join_changed().into());
                    }
                    Err(e.into())
                }
                result => run(result?),
            }
        })();
        if matches!(result, Err(CoreError::Sync { kind: SyncFailureKind::JoinChanged, .. })) {
            cache.restart_pages();
            workspace.receive.lock().unwrap().join = Some(std::mem::take(&mut cache));
        }
        let keep = match &result {
            Ok(_) => !installing,
            Err(CoreError::Sync {kind: SyncFailureKind::RelayBusy {..} | SyncFailureKind::TemporaryNetwork | SyncFailureKind::JoinPending, ..}) => true,
            _ => false,
        };
        *self.download.lock().unwrap() = Some(if keep { cache } else { Default::default() });
        result
    }

    fn client<'a>(&self, platform: &'a dyn ararat_core::sync::transport::Transport) -> SyncResult<Client<'a>> {
        Client::new(
            platform,
            &self.origin,
            self.epoch.group(),
            self.epoch.generation(),
            self.device.keys.signing.clone(),
        )
    }

    fn stage(
        &self,
        client: &Client<'_>,
        store: &WorkspaceStore,
        publication: Option<&mut Lease>,
    ) -> Result<(Staged, u64), CoreError> {
        let seconds = client.time()?;
        let millis = seconds
            .checked_mul(1000)
            .ok_or_else(|| invalid("Relay time overflow."))?;
        let read_seed = epoch_key(
            &self.secrets.content,
            self.epoch.group(),
            self.epoch.epoch(),
            "relay",
        );
        let catchup = CatchUp {
            epoch: &self.epoch,
            previous: None,
            read_seed: &read_seed,
            relay_millis: millis,
            recovery_approval: None,
        };
        let pins = store.store.independent_pins()?;
        let stage = catchup.preview(client, pins.clone(), self.device.keys.candidate()?.id, pins.is_some(), &store.store)?;
        if let Some(lease) = publication {
            if store.store.sync_initial_lease()? != Some(lease.id) && !stage.matches_lease(lease) {
                return Err(invalid("Renewed lease differs from the verified cut"));
            }
            let stage = store.store.maintain_checkpoint(&catchup, client, stage, Some(lease.id))?;
            lease.heads = stage.state().heads();
            lease.checkpoint = stage.checkpoint();
            let now = client.time()?.checked_mul(1000).ok_or_else(|| invalid("Relay time overflow."))?;
            return Ok((stage, now));
        }
        Ok((stage, millis))
    }
}

#[uniffi::export]
impl SyncGroupAction {
    pub fn recovery_phrase(&self) -> Result<String, CoreError> {
        Ok(self.secrets.phrase()?.to_string())
    }

    pub fn replica_preview(
        &self,
        backup: String,
        choices: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncInitialPreview, CoreError> {
        let adapter = Platform(platform);
        let client = self.client(&adapter)?;
        let creator = ararat_core::sync::replica::Creator::verify(
            &client, &self.epoch, &self.secrets.content,
        )?;
        summary(&creator.preview(std::path::Path::new(&backup), &parse_json(&choices)?)?)
    }

    pub fn join_replica_preview(
        &self, workspace: Arc<WorkspaceStore>, backup: String, choices: String, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncInitialPreview, CoreError> {
        self.with_join(&workspace, &Platform(platform), false, |joined| {
            summary(&joined.preview(std::path::Path::new(&backup), &parse_json(&choices)?)?)
        })
    }

    pub fn install_replica(
        &self,
        workspace: Arc<WorkspaceStore>,
        backup: String,
        approval: Vec<u8>,
        choices: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        self.with_join(&workspace, &Platform(platform), true, |creator| {
            let mut local = workspace.workspace.lock().unwrap();
            let result = creator.install(&workspace.store, std::path::Path::new(&backup),
                &parse_json(&choices)?, sync_fixed(approval)?);
            if workspace.store.replica_active() {
                let current = workspace.store.replica_local()?;
                if **local != current {
                    workspace.install_received(&mut local, current);
                }
            }
            Ok(result?)
        })
    }

    pub fn initial_preview(
        &self,
        workspace: Arc<WorkspaceStore>,
        backup: String,
        choices: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncInitialPreview, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let clock = paced_clock(&client, u64::MAX, |_| Ok(()));
        let client = self.client(&platform)?.with_relay_clock(&clock);
        let (staged, _) = self.stage(&client, &workspace, None)?;
        summary(&workspace.store.sync_initial_preview(
            &self.epoch,
            &staged,
            &PathBuf::from(backup),
            &parse_json(&choices)?,
        )?)
    }

    pub fn initial_acquire(
        &self,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Arc<SyncLeaseAction>, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let lease = self.acquire_initial_lease(&platform, &client)?;
        Ok(Arc::new(SyncLeaseAction {
            lease: Mutex::new(lease),
            started: Default::default(),
        }))
    }

    pub fn initial_renew(
        &self,
        lease: Arc<SyncLeaseAction>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let mut lease = lease.lease.lock().unwrap();
        *lease = client.renew_initial(lease.id, client.time()?)?;
        Ok(())
    }

    pub fn initial_release(
        &self,
        lease: Arc<SyncLeaseAction>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        self.release_initial_id(lease.lease_id(), platform)
    }

    pub fn release_initial_id(&self, id: Vec<u8>, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        let adapter = Platform(platform);
        let client = self.client(&adapter)?;
        match client.release_initial(sync_fixed(id)?, client.time()?) {
            Ok(()) => Ok(()),
            Err(error) if error.0 == "Relay returned HTTP 409" => Ok(()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn initial_cancel(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        workspace.store.sync_cancel_initial()?;
        self.initial_release(lease, platform)
    }

    pub fn initial_begin(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        approved: SyncInitialApproval,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let lease = lease.lease.lock().unwrap().clone();
        let clock = paced_clock(&client, 1200, |now| client.renew_initial(lease.id, now).map(|_| ()));
        let client = self.client(&platform)?.with_relay_clock(&clock).under_lease();
        let (staged, now) = self.stage(&client, &workspace, None).inspect_err(|_| {
            if let Ok(now) = client.time() {
                let _ = client.release_initial(lease.id, now);
            }
        })?;
        let request = Publication {
            role: if approved.creator {
                InitialRole::Creator
            } else {
                InitialRole::Joiner
            },
            lease: lease.clone(),
            approval: sync_fixed(approved.approval)?,
            choices: parse_json(&approved.choices)?,
            backup: PathBuf::from(approved.backup),
            device: self.device.keys.candidate()?.id,
        };
        let result = workspace
            .store
            .sync_begin_initial(self.epoch.clone(), staged, request, now);
        if result.is_err() && workspace.store.sync_initial_lease()? != Some(lease.id) {
            let _ = client.release_initial(lease.id, now / 1000);
        }
        Ok(result?)
    }

    pub fn initial_checkpoint(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?.under_lease();
        let (staged, now) = self.stage(&client, &workspace, None)?;
        let mut lease = lease.lease.lock().unwrap();
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|_| invalid("OS randomness unavailable."))?;
        let snapshot = snapshot::seal(
            &self.epoch,
            staged.state(),
            Purpose::Periodic,
            id,
            &self.device.keys.signing,
        )?;
        let hash =
            client.publish_checkpoint(&snapshot, self.epoch.roster_tip(), Some(lease.id), now / 1000, None)?;
        lease.checkpoint = hash;
        lease.heads = staged.state().heads();
        Ok(())
    }

    pub fn initial_step(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        window: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncPublicationStep, CoreError> {
        let platform = Platform(platform);
        let client = self.client(&platform)?;
        let mut guard = lease.lease.lock().unwrap();
        let id = guard.id;
        let burst = if lease
            .started
            .swap(true, std::sync::atomic::Ordering::Relaxed)
        {
            0
        } else {
            12
        };
        let clock = session::rotation::paced_clock_with_burst(
            &client,
            1200,
            |now| client.renew_initial(id, now).map(|_| ()),
            burst,
        );
        let client = self.client(&platform)?.with_relay_clock(&clock).under_lease();
        if guard.expires <= client.fresh_time()?.saturating_add(1200) {
            match client.renew_initial(id, client.time()?) {
                Ok(renewed) => *guard = renewed,
                Err(e) if e.0 == "Relay returned HTTP 409" => return Ok(SyncPublicationStep::NeedsLease),
                Err(e) => return Err(e.into()),
            }
        }
        let (staged, now) = match self.stage(&client, &workspace, Some(&mut guard)) {
            Err(CoreError::Store { message }) if message == ararat_core::sync::catchup::RECHECK_BEFORE_LEASE => {
                match client.release_initial(id, client.time()?) {
                    Err(error) if error.0 == "Relay returned HTTP 409" => {}
                    result => result?,
                }
                return Ok(SyncPublicationStep::NeedsLease);
            }
            result => result?,
        };
        let lease = guard.clone();
        drop(guard);
        let mut local = workspace.workspace.lock().unwrap();
        Ok(
            match workspace.store.sync_initial_step(
                self.epoch.clone(),
                staged,
                lease.clone(),
                self.device.keys.signing.clone(),
                now,
            )? {
                PublicationStep::Append(blob) => {
                    drop(local);
                    client.append(&blob, now / 1000)?;
                    SyncPublicationStep::Sent
                }
                PublicationStep::NeedsApproval(preview) => {
                    drop(local);
                    client.release_initial(lease.id, now / 1000)?;
                    SyncPublicationStep::NeedsApproval {
                        preview: summary(&preview)?,
                    }
                }
                PublicationStep::AwaitingRenewal => SyncPublicationStep::NeedsLease,
                PublicationStep::Installed(installed) => {
                    workspace.install_received(&mut local, *installed);
                    drop(local);
                    let _ = client.release_initial(lease.id, now / 1000);
                    SyncPublicationStep::Installed {
                        snapshot: workspace.snapshot(window),
                    }
                }
            },
        )
    }

    pub fn initial_reapprove(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        approval: Vec<u8>,
        choices: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let lease = lease.lease.lock().unwrap().clone();
        let client = self.client(&platform)?;
        let id = lease.id;
        let clock = paced_clock(&client, 1200, |now| client.renew_initial(id, now).map(|_| ()));
        let client = self.client(&platform)?.with_relay_clock(&clock).under_lease();
        let (staged, now) = self.stage(&client, &workspace, None)?;
        Ok(workspace.store.sync_reapprove_initial(
            self.epoch.clone(),
            staged,
            lease,
            sync_fixed(approval)?,
            parse_json(&choices)?,
            now,
        )?)
    }

    pub fn deployment(&self) -> SyncDeployment {
        SyncDeployment {
            origin: self.origin.clone(),
            generation: self.epoch.generation().to_vec(),
            operator: self.operator.to_vec(),
        }
    }
}

#[derive(uniffi::Object)]
pub struct SyncPairingSponsor {
    state: Mutex<Sponsor>,
}

#[derive(uniffi::Record)]
pub struct SyncPairingInvitation {
    pub sponsor: Arc<SyncPairingSponsor>,
    pub rendezvous: Vec<u8>,
    pub code: String,
    pub expires: u64,
}

#[derive(uniffi::Object)]
pub struct SyncPairingJoiner {
    state: Mutex<Option<Joiner>>,
}

#[derive(uniffi::Record)]
pub struct SyncPairingStarted {
    pub joiner: Arc<SyncPairingJoiner>,
    pub ke1: Vec<u8>,
}

#[derive(uniffi::Record)]
pub struct SyncPairingFinished {
    pub joiner: Arc<SyncJoinerChannel>,
    pub ke3: Vec<u8>,
}

#[derive(uniffi::Object)]
pub struct SyncSponsorChannel {
    state: Mutex<SponsorChannel>,
    floors: Mutex<Option<std::ops::RangeInclusive<u64>>>,
}

#[derive(uniffi::Object)]
pub struct SyncJoinerChannel {
    state: Mutex<JoinerChannel>,
}

#[uniffi::export]
pub fn create_sync_pairing(now: u64) -> Result<SyncPairingInvitation, CoreError> {
    let (sponsor, code) = Sponsor::create(now)?;
    Ok(SyncPairingInvitation {
        rendezvous: sponsor.id().to_vec(),
        code: code.to_string(),
        expires: now.saturating_add(300),
        sponsor: Arc::new(SyncPairingSponsor {
            state: Mutex::new(sponsor),
        }),
    })
}

#[uniffi::export]
pub fn start_sync_pairing(
    rendezvous: Vec<u8>,
    code: String,
    expires: u64,
    now: u64,
) -> Result<SyncPairingStarted, CoreError> {
    let (joiner, ke1) = Joiner::start(sync_fixed(rendezvous)?, Zeroizing::new(code), expires, now)?;
    Ok(SyncPairingStarted {
        joiner: Arc::new(SyncPairingJoiner {
            state: Mutex::new(Some(joiner)),
        }),
        ke1,
    })
}

#[uniffi::export]
impl SyncPairingSponsor {
    pub fn start(
        &self,
        ke1: Vec<u8>,
        reserved_key: Vec<u8>,
        now: u64,
    ) -> Result<Vec<u8>, CoreError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .start(&ke1, sync_fixed(reserved_key)?, now)?)
    }

    pub fn finish(&self, ke3: Vec<u8>, now: u64) -> Result<Arc<SyncSponsorChannel>, CoreError> {
        Ok(Arc::new(SyncSponsorChannel {
            floors: Mutex::new(None),
            state: Mutex::new(self.state.lock().unwrap().finish(&ke3, now)?),
        }))
    }
}

#[uniffi::export]
impl SyncPairingJoiner {
    pub fn finish(&self, ke2: Vec<u8>, now: u64) -> Result<SyncPairingFinished, CoreError> {
        let joiner = self
            .state
            .lock()
            .unwrap()
            .take()
            .ok_or_else(|| invalid("Pairing already completed."))?;
        let (channel, ke3) = joiner.finish(&ke2, now)?;
        Ok(SyncPairingFinished {
            ke3,
            joiner: Arc::new(SyncJoinerChannel {
                state: Mutex::new(channel),
            }),
        })
    }
}

fn admission_error(error: ararat_core::storage::StoreError, may_have_joined: bool) -> CoreError {
    use ararat_core::storage::StoreFailure;
    use crate::SyncFailureKind;
    let kind = match error.1 {
        StoreFailure::DatabaseBusy | StoreFailure::SyncDatabaseBusy => SyncFailureKind::TemporaryDatabase,
        StoreFailure::TemporaryNetwork => SyncFailureKind::TemporaryNetwork,
        _ if may_have_joined => SyncFailureKind::InterruptedAdmission,
        _ => return error.into(),
    };
    CoreError::Sync { message: error.0, kind }
}

#[uniffi::export]
impl SyncSponsorChannel {
    pub fn candidate(&self, payload: Vec<u8>, now: u64) -> Result<Vec<u8>, CoreError> {
        let candidate = self
            .state
            .lock()
            .unwrap()
            .receive_candidate(&payload, now)?;
        Ok(wire::encode(&candidate.value()))
    }

    pub fn confirm(
        &self,
        candidate: Vec<u8>,
        group: Arc<SyncGroupAction>,
        now: u64,
    ) -> Result<Vec<u8>, CoreError> {
        let candidate = Candidate::parse(&wire::decode(&candidate, 256)?)?;
        Ok(self.state.lock().unwrap().confirm(
            candidate,
            AdmissionTarget::current(&group.epoch),
            now,
        )?)
    }

    pub fn confirm_replica(&self, workspace: Arc<WorkspaceStore>, candidate: Vec<u8>, group: Arc<SyncGroupAction>, platform: Arc<dyn SyncPlatform>) -> Result<Vec<u8>, CoreError> {
        let candidate = Candidate::parse(&wire::decode(&candidate, 256)?)?;
        let platform = Platform(platform);
        let client = group.client(&platform)?;
        let (pin, floors) = workspace.store.with_replica(|replica| replica.pairing_pin(&client, &group.epoch, &group.secrets.content))
            .map_err(|error| admission_error(error, false))?;
        let mut channel = self.state.lock().unwrap();
        let message = channel.confirm_replica(candidate, AdmissionTarget::current(&group.epoch), pin, client.time()?)?;
        *self.floors.lock().unwrap() = Some(floors);
        Ok(message)
    }

    pub fn admit_replica(&self, workspace: Arc<WorkspaceStore>, payload: Vec<u8>, group: Arc<SyncGroupAction>, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        let platform = Platform(platform);
        let client = group.client(&platform)?;
        let proposal = self.state.lock().unwrap().admit(&payload, &group.epoch, &group.secrets, &group.device.keys, client.time()?)?;
        let floors = self.floors.lock().unwrap().take().ok_or_else(|| invalid("Missing pairing offer"))?;
        let mut may_have_joined = false;
        workspace.store.with_replica(|replica| {
            let result = replica.admit_device(&client, &group.epoch, &group.secrets.content, &group.operator, &proposal, floors, &mut may_have_joined);
            let mut local = workspace.workspace.lock().unwrap();
            workspace.store.flush()?;
            let current = replica.local_workspace()?;
            if **local != current {
                workspace.install_received(&mut local, current);
            }
            result
        }).map_err(|error| admission_error(error, may_have_joined))
    }

    pub fn admit(
        &self,
        payload: Vec<u8>,
        group: Arc<SyncGroupAction>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<u8>, CoreError> {
        let platform = Platform(platform);
        let client = group.client(&platform)?;
        let now = client.time()?;
        let proposal = self.state.lock().unwrap().admit(
            &payload,
            &group.epoch,
            &group.secrets,
            &group.device.keys,
            now,
        )?;
        let (_, hash) = client.submit_membership(&proposal, now)?;
        Ok(hash.to_vec())
    }
}

#[uniffi::export]
impl SyncJoinerChannel {
    pub fn candidate(&self, device: Arc<SyncDeviceAction>, now: u64) -> Result<Vec<u8>, CoreError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .send_candidate(device.keys.candidate()?, now)?)
    }

    pub fn target(&self, payload: Vec<u8>, now: u64) -> Result<Vec<u8>, CoreError> {
        Ok(wire::encode(
            &self
                .state
                .lock()
                .unwrap()
                .receive_target(&payload, now)?
                .value(),
        ))
    }

    pub fn confirm(
        &self,
        workspace: Arc<WorkspaceStore>,
        device: Arc<SyncDeviceAction>,
        target: Vec<u8>,
        now: u64,
    ) -> Result<Vec<u8>, CoreError> {
        let target = AdmissionTarget::parse(&wire::decode(&target, 256)?)?;
        Ok(self
            .state
            .lock()
            .unwrap()
            .admit(&workspace.store, target, &device.keys, now)?)
    }
}

#[derive(uniffi::Object)]
pub struct SyncRecoveryAction {
    group: Arc<SyncGroupAction>,
    joined: bool,
    offer: ararat_core::sync::membership::RecoveryOffer,
}

#[derive(uniffi::Record)]
pub struct SyncRecoverySelection {
    pub lost: Vec<Vec<u8>>,
    pub keep: Vec<Vec<u8>>,
    pub cutoff_cbor: Option<Vec<u8>>,
    pub reset_millis: Option<u64>,
    pub frozen_cbor: Option<Vec<u8>>,
}

#[derive(serde::Serialize, serde::Deserialize, zeroize::ZeroizeOnDrop)]
struct RecoveryCandidate {
    origin: String,
    generation: wire::Group,
    operator: Device,
    group: wire::Group,
    genesis: Device,
    signing: Device,
    sealing: Device,
}

impl RecoveryCandidate {
    fn check_group(&self, origin: &str, generation: wire::Group, operator: Device,
                   group: wire::Group, genesis: Device) -> Result<(), CoreError> {
        if self.origin != origin || self.generation != generation || self.operator != operator
            || self.group != group || self.genesis != genesis
        {
            return Err(invalid("This Mac is still joining another sync group. Enter that group’s recovery phrase to finish, or reset sync on this Mac to start over."));
        }
        Ok(())
    }
}

#[uniffi::export]
pub fn check_recovery_candidate(saved: Vec<u8>, next: Vec<u8>) -> Result<(), CoreError> {
    let Ok(old) = serde_json::from_slice::<RecoveryCandidate>(&Zeroizing::new(saved)) else {
        return Ok(());
    };
    let new = serde_json::from_slice::<RecoveryCandidate>(&Zeroizing::new(next))
        .map_err(|_| invalid("Invalid recovery candidate."))?;
    old.check_group(&new.origin, new.generation, new.operator, new.group, new.genesis)
}

#[uniffi::export]
pub fn start_sync_recovery(
    saved: Option<Vec<u8>>,
    phrase: String,
    origin: String,
    generation: Vec<u8>,
    operator: Vec<u8>,
    platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncRecoveryAction>, CoreError> {
    let phrase = Zeroizing::new(phrase);
    let generation = sync_fixed(generation)?;
    let operator = sync_fixed(operator)?;
    let platform = Platform(platform);
    let mut device = SyncDeviceAction::generate()?;
    let discovery = Client::new(
        &platform,
        &origin,
        [0; 16],
        generation,
        device.keys.signing.clone(),
    )?;
    let seconds = discovery.time()?;
    let offer = discovery.lookup_recovery(&phrase, seconds)?;
    if let Some(bytes) = saved.map(Zeroizing::new)
        && let Ok(old) = serde_json::from_slice::<RecoveryCandidate>(&bytes)
    {
        old.check_group(&origin, generation, operator, offer.group, offer.genesis)?;
        device = Arc::new(SyncDeviceAction {
            keys: DeviceKeys {
                signing: Zeroizing::new(old.signing),
                sealing: Zeroizing::new(old.sealing),
            },
        });
    }
    let register = |device: &SyncDeviceAction| -> SyncResult<Epoch> {
        let client = Client::new(
            &platform,
            &origin,
            offer.group,
            generation,
            device.keys.signing.clone(),
        )?;
        match client.prepare_recovery(&offer, device.keys.candidate()?, None, seconds) {
            Err(e) if matches!(e.0.as_str(), "Relay returned HTTP 403" | "Relay returned HTTP 409") => {}
            result => {
                result?;
            }
        }
        client.recovery_epoch(&offer, &operator, seconds)
    };
    let mut epoch = register(&device)?;
    let candidate = device.keys.candidate()?;
    let joined = candidate.admitted(epoch.roster())?;
    if !joined && epoch.roster().admission_revision(&candidate.id).is_some() {
        device = SyncDeviceAction::generate()?;
        epoch = register(&device)?;
    }
    let group = Arc::new(SyncGroupAction {
        download: Mutex::new(Some(Default::default())),
        epoch: Arc::new(epoch),
        secrets: EpochSecrets {
            content: offer.secrets.content.clone(),
            recovery: offer.secrets.recovery.clone(),
        },
        device,
        origin,
        operator,
    });
    Ok(Arc::new(SyncRecoveryAction {
        group,
        offer,
        joined,
    }))
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn joined_group(&self) -> Option<Arc<SyncGroupAction>> {
        self.joined.then(|| self.group.clone())
    }

    pub fn candidate_credential(&self) -> Result<Vec<u8>, CoreError> {
        let group = &self.group;
        serde_json::to_vec(&RecoveryCandidate {
            origin: group.origin.clone(),
            generation: group.epoch.generation(),
            operator: group.operator,
            group: self.offer.group,
            genesis: self.offer.genesis,
            signing: *group.device.keys.signing,
            sealing: *group.device.keys.sealing,
        })
        .map_err(|_| invalid("Cannot encode sync credentials."))
    }
}

impl SyncRecoveryAction {
    fn finish(
        &self,
        client: &Client<'_>,
        proposal: ararat_core::sync::membership::Proposal,
        seconds: u64,
    ) -> Result<Arc<SyncGroupAction>, CoreError> {
        let submitted = client.submit_recovery(&self.offer, &proposal, seconds);
        let expected = ararat_core::sync::crypto::digest(&proposal.roster);
        let bootstrap = client.bootstrap(seconds, &self.group.operator)?;
        if bootstrap.tip != expected {
            submitted?;
            return Err(invalid("Recovery commit could not be verified."));
        }
        let target = AdmissionTarget::current(&self.group.epoch);
        let roster = Arc::new(Roster::verify(
            &bootstrap.revisions,
            target.group,
            self.group.epoch.generation(),
            target.genesis,
        )?);
        let handoff = bootstrap
            .handoff
            .ok_or_else(|| invalid("Recovery handoff is unavailable."))?;
        let secrets = target.open_handoff(&self.group.device.keys, &roster, &handoff)?;
        let epoch = Epoch::from_roster(roster, bootstrap.epoch, &secrets.content)?;
        if epoch.roster_tip() != expected {
            return Err(invalid(
                "Recovery bootstrap is outside the committed epoch.",
            ));
        }
        Ok(Arc::new(SyncGroupAction {
            download: Mutex::new(Some(Default::default())),
            epoch: Arc::new(epoch),
            secrets,
            device: self.group.device.clone(),
            origin: self.group.origin.clone(),
            operator: self.group.operator,
        }))
    }
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn recovery_candidates(&self, named_lost: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, CoreError> {
        let lost = named_lost
            .into_iter()
            .map(sync_fixed)
            .collect::<Result<Vec<_>, _>>()?;
        let id = self.group.device.keys.candidate()?.id;
        Ok(self
            .group
            .epoch
            .roster()
            .removal_candidates(&lost, id)?
            .into_iter()
            .map(|id| id.to_vec())
            .collect())
    }

    pub fn add(&self, platform: Arc<dyn SyncPlatform>) -> Result<Arc<SyncGroupAction>, CoreError> {
        if let Some(group) = self.joined_group() {
            return Ok(group);
        }
        let platform = Platform(platform);
        let client = self.group.client(&platform)?;
        let keys = &self.group.device.keys;
        let admission = keys.admit(&AdmissionTarget::current(&self.group.epoch), None)?;
        let proposal = ararat_core::sync::membership::Proposal::add(
            &self.group.epoch,
            &self.offer.secrets,
            admission,
            None,
        )?;
        self.finish(&client, proposal, client.time()?)
    }

}

impl SyncRecoveryAction {
    fn prepare_rotation(
        &self, workspace: &WorkspaceStore, selection: SyncRecoverySelection, client: &Client<'_>, adapter: &Platform,
    ) -> Result<(Lease, ararat_core::sync::membership::Proposal), CoreError> {
        use ararat_core::sync::membership::{Proposal, RecoveryRotation, RecoverySelection};
        let seconds = client.time()?;
        client.prepare_recovery(&self.offer, self.group.device.keys.candidate()?, None, seconds)?;
        let mut snapshot_id = [0; 16];
        getrandom::fill(&mut snapshot_id).map_err(|_| invalid("OS randomness unavailable."))?;
        let now = seconds
            .checked_mul(1000)
            .ok_or_else(|| invalid("Relay time overflow."))?;
        let epoch = &self.group.epoch;
        let read_seed = epoch_key(
            &self.offer.secrets.content,
            self.offer.group,
            self.offer.epoch,
            "relay",
        );
        let catchup = CatchUp {
            epoch,
            previous: None,
            read_seed: &read_seed,
            relay_millis: now,
            recovery_approval: None,
        };
        let keys = &self.group.device.keys;
        let candidate = keys.candidate()?;
        let id = candidate.id;
        let clock = session::rotation::paced_clock(client, 480, |now| {
            client.prepare_recovery(&self.offer, candidate, None, now).map(|_| ())
        });
        let paced = self.group.client(adapter)?.with_relay_clock(&clock);
        let lost = selection
            .lost
            .into_iter()
            .map(sync_fixed)
            .collect::<Result<Vec<_>, _>>()?;
        let keep = selection
            .keep
            .into_iter()
            .map(sync_fixed)
            .collect::<Result<Vec<_>, _>>()?;
        let floor = selection.reset_millis.map(|millis| wire::Clock {
            millis,
            counter: 0,
            device: id,
        });
        if floor.is_some_and(|floor| floor.millis > now.saturating_add(300_000)) {
            return Err(invalid("The confirmed clock floor is ahead of relay time."));
        }
        enum Cut {
            Reviewed(ararat_core::sync::catchup::VerifiedPrefix),
            Current(Staged),
        }
        let cut = match (selection.cutoff_cbor, selection.frozen_cbor) {
            (Some(cutoff), Some(frozen)) => {
                let cut = catchup.resume_prefix(&paced, &wire::decode_heads(&cutoff)?, floor.is_some(), &workspace.store)?;
                if cut.frozen != wire::decode_heads(&frozen)? {
                    return Err(invalid("The frozen heads changed. Review the recovery cut again."));
                }
                Cut::Reviewed(cut)
            }
            (None, None) if floor.is_none() => Cut::Current(catchup.preview(&paced, None, id, false, &workspace.store)?),
            _ => return Err(invalid("Review the recovery cut before rotating.")),
        };
        let lease = client.acquire_recovery_rotation(&self.offer, snapshot_id, client.time()?)?;
        let author = self.offer.authorization();
        let lease_id = lease.id;
        let clock = paced_clock(client, 480, |now| {
            client.renew_rotation(lease_id, candidate, Some(&author), now)
        });
        let paced = self.group.client(adapter)?.with_relay_clock(&clock);
        let staged = (|| {
            let state = match cut {
                Cut::Reviewed(cut) if cut.frozen == lease.heads => {
                    catchup.check_frozen(&paced, &lease, client.time()?)?;
                    cut.state
                }
                Cut::Reviewed(_) => return Err(invalid("The frozen heads changed. Review the recovery cut again.")),
                Cut::Current(stage) => catchup.rotation_state(&paced, stage, &lease)?,
            };
            let now = client.time()?;
            if now >= lease.expires || floor.is_some_and(|v| v.millis > now.saturating_mul(1000).saturating_add(300_000)) {
                return Err(invalid("Review recovery again. The lease or clock changed."));
            }
            let proposal = Proposal::recover_rotate(RecoveryRotation {
                epoch,
                secrets: &self.offer.secrets,
                candidate: keys,
                selection: RecoverySelection {
                    lost: &lost,
                    keep: &keep,
                },
                lease: lease.id,
                snapshot_id,
                cut: &state,
                frozen: &lease.heads,
                floor,
            })?;
            workspace.store.finish_check()?;
            Ok(proposal)
        })();
        match staged {
            Ok(proposal) => Ok((lease, proposal)),
            Err(error) => {
                if let Ok(now) = client.time() {
                    let _ = client.release_rotation(lease.id, Some(&self.offer.authorization()), now);
                }
                Err(error)
            }
        }
    }
}
