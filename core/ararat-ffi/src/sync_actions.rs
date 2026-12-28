mod cycle;
#[cfg(test)]
mod cycle_test;
mod session;
pub use session::*;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use ararat_core::sync::{
    Result as SyncResult,
    crypto::{Epoch, epoch_key},
    initial::{Choices, Preview},
    membership::{AdmissionTarget, Candidate, DeviceKeys, EpochSecrets, Genesis},
    pairing::{Joiner, JoinerChannel, Sponsor, SponsorChannel},
    roster::Roster,
    setup,
    transport::Client,
    wire::{self, Device},
};
use zeroize::Zeroizing;

use crate::{CoreError, Platform, SyncPlatform, WorkspaceStore, sync_fixed};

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

#[derive(uniffi::Record)]
pub struct SyncProvision {
    pub command: String,
    pub number: String,
}

#[uniffi::export]
pub fn decode_sync_proof(proof: String) -> Result<Vec<u8>, CoreError> {
    setup::decode_text(proof.trim()).map_err(|_| invalid("Copy the proof from sync-operator and paste it again."))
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

fn summary(preview: &Preview) -> Result<SyncInitialPreview, CoreError> {
    Ok(SyncInitialPreview {
        approval: preview.approved_content.to_vec(),
        readiness: preview.ready(),
        preview_json: to_json(&preview.review()?)?,
    })
}

impl WorkspaceStore {
    fn creator_backup(&self, path: String, choices: &Choices) -> Result<PathBuf, CoreError> {
        let backup = PathBuf::from(path);
        self.store.sync_backup(backup.clone())?;
        let preview = self.store.creation_preflight(Some(&backup), choices)?;
        if !preview.ready() {
            return Err(invalid("Resolve preflight exclusions before creating a group."));
        }
        Ok(backup)
    }
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn sync_kept_here(&self, kind: String, id: String) -> Result<bool, CoreError> {
        self.admit(true)?;
        Ok(self.store.replica_active() && self.store.sync_kept_here(kind, id)?)
    }

    pub fn local_sync_rows(&self) -> Result<String, CoreError> {
        self.admit(true)?;
        to_json(&self.store.local_sync_rows()?)
    }

    pub fn include_local(&self, selected: String, approval: Option<String>) -> Result<String, CoreError> {
        self.admit(true)?;
        to_json(&self.store.include_local(parse_json(&selected)?, approval)?)
    }

    pub fn initial_sync_preflight(&self) -> Result<String, CoreError> {
        let preview = self.store.creation_preflight(None, &Choices::default())?;
        to_json(&preview.review()?["oversized"])
    }

    pub fn initial_sync_backup(&self, path: String) -> Result<(), CoreError> {
        self.admit(true)?;
        self.store.sync_backup(path.into())?;
        Ok(())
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
        let backup = self.creator_backup(backup, &parse_json(&choices)?)?;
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

    pub fn provision_approval(&self) -> SyncProvision {
        use ararat_core::sync::transport::base64url;
        let request = &self.genesis.request;
        let mut command = format!("sync-operator approve {}", base64url(&self.provision_request()));
        let generation = base64url(&request.generation);
        if request.origin != setup::DEFAULT_ORIGIN || generation != setup::DEFAULT_GENERATION {
            let origin = request.origin.replace('\'', "'\\''");
            command.push_str(&format!(" '{origin}' {generation}"));
        }
        SyncProvision { command, number: request.approval_number() }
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
        let signature = genesis.request.import_signature(&operator, &proof)
            .map_err(|_| invalid("Proof rejected. Check the server and paste the proof for this request."))?;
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
        workspace.store.remember_missing_keys(epoch.roster(), &bootstrap.revisions)?;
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
            *workspace.join_download.lock().unwrap() = Some(std::mem::take(&mut cache));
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
        if self.epoch.revision() != 1 && platform.recovery_read()?.is_some() {
            return Err(invalid("Finish the pending recovery first"));
        }
        self.with_join(&workspace, &Platform(platform), true, |creator| {
            creator.install(&workspace.store, std::path::Path::new(&backup),
                &parse_json(&choices)?, sync_fixed(approval)?)?;
            Ok(())
        })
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

#[derive(uniffi::Record)]
pub struct SyncPairingLink {
    pub deployment: SyncDeployment,
    pub rendezvous: Vec<u8>,
}

#[uniffi::export]
pub fn sync_pairing_link(deployment: SyncDeployment, rendezvous: Vec<u8>) -> Result<String, CoreError> {
    Ok(setup::PairingLink {
        origin: deployment.origin,
        generation: sync_fixed(deployment.generation)?,
        operator: sync_fixed(deployment.operator)?,
        rendezvous: sync_fixed(rendezvous)?,
    }.link())
}

#[uniffi::export]
pub fn parse_sync_pairing_link(link: String) -> Result<SyncPairingLink, CoreError> {
    let link = setup::PairingLink::parse(link.trim())
        .map_err(|_| invalid("Update Ararat on both Macs and paste a new pairing link."))?;
    Ok(SyncPairingLink {
        deployment: SyncDeployment {
            origin: link.origin,
            generation: link.generation.to_vec(),
            operator: link.operator.to_vec(),
        },
        rendezvous: link.rendezvous.to_vec(),
    })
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
        if group.replica_devices()?.len() >= ararat_core::sync::wire::MAX_MEMBERS {
            return Err(invalid("Sync group is full"));
        }
        let proposal = self.state.lock().unwrap().admit(&payload, &group.epoch, &group.secrets, &group.device.keys, client.time()?)?;
        let floors = self.floors.lock().unwrap().take().ok_or_else(|| invalid("Missing pairing offer"))?;
        let mut may_have_joined = false;
        workspace.store.with_replica(|replica| {
            replica.admit_device(&client, &group.epoch, &group.secrets.content, &group.operator, &proposal, floors, &mut may_have_joined)
        }).map_err(|error| admission_error(error, may_have_joined))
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
            return Err(invalid("This Mac is still joining another sync group. Enter that group’s recovery phrase to finish."));
        }
        Ok(())
    }
}
