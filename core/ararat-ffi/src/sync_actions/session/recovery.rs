use super::*;
use ararat_core::sync::{
    membership::{RecoveryOffer, RecoverySelection},
    replica::{
        JoinDownload, RecoveryCandidate as CandidateV2, RecoveryPlan, RecoveryStep, RotationStatus,
    },
};
use std::path::Path;

#[derive(serde::Serialize, serde::Deserialize)]
struct Pending {
    candidate: RecoveryCandidate,
    plan: RecoveryPlan,
    backup: String,
    choices: String,
    approval: Device,
    credentials: Option<Credentials>,
}

fn decode(bytes: &[u8]) -> Result<Pending, CoreError> {
    serde_json::from_slice(bytes).map_err(|_| invalid("Invalid recovery plan."))
}

fn encode(value: &impl serde::Serialize) -> Result<Vec<u8>, CoreError> {
    serde_json::to_vec(value).map_err(|_| invalid("Cannot save recovery."))
}

fn ids(values: Vec<Vec<u8>>) -> Result<Vec<Device>, CoreError> {
    values.into_iter().map(sync_fixed).collect()
}

#[derive(uniffi::Object)]
pub struct SyncReplicaRecovery {
    deployment: SyncDeployment,
    keys: DeviceKeys,
    offer: RecoveryOffer,
    download: Mutex<JoinDownload>,
    expected: Option<Zeroizing<Vec<u8>>>,
}

#[derive(uniffi::Record)]
pub struct SyncReplicaRecoveryReview {
    pub devices: Vec<SyncDeviceStatus>,
    pub removals: Vec<Vec<u8>>,
    pub initial: SyncInitialPreview,
}

#[derive(uniffi::Record)]
pub struct SyncReplicaRecoverySelection {
    pub lost: Vec<Vec<u8>>,
    pub keep: Vec<Vec<u8>>,
    pub reviewed: Vec<Vec<u8>>,
}

#[derive(uniffi::Enum)]
pub enum SyncReplicaRecoveryStep {
    Pending,
    Review,
    NeedsApproval { initial: SyncInitialPreview },
    Installed,
}

#[uniffi::export]
pub fn start_replica_recovery(
    phrase: String,
    deployment: SyncDeployment,
    platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncReplicaRecovery>, CoreError> {
    let phrase = Zeroizing::new(phrase);
    let generation = sync_fixed(deployment.generation.clone())?;
    let operator = sync_fixed(deployment.operator.clone())?;
    let expected = platform.recovery_read()?.map(Zeroizing::new);
    let old = expected.as_ref().map(|b| decode(b)).transpose()?;
    let keys = match &old {
        Some(p) => DeviceKeys {
            signing: Zeroizing::new(p.candidate.signing),
            sealing: Zeroizing::new(p.candidate.sealing),
        },
        None => DeviceKeys::generate()?,
    };
    let adapter = ReplicaTransport(Platform(platform));
    let client = Client::new(
        &adapter,
        &deployment.origin,
        [0; 16],
        generation,
        keys.signing.clone(),
    )?;
    let offer = client
        .lookup_replica_recovery(&phrase, client.time()?)
        .map_err(CoreError::rotation)?;
    if let Some(p) = old {
        p.candidate.check_group(
            &deployment.origin,
            generation,
            operator,
            offer.group,
            offer.genesis,
        )?;
    }
    Ok(Arc::new(SyncReplicaRecovery {
        deployment,
        keys,
        offer,
        download: Mutex::default(),
        expected,
    }))
}

impl SyncReplicaRecovery {
    fn candidate(&self) -> Result<RecoveryCandidate, CoreError> {
        Ok(RecoveryCandidate {
            origin: self.deployment.origin.clone(),
            generation: sync_fixed(self.deployment.generation.clone())?,
            operator: sync_fixed(self.deployment.operator.clone())?,
            group: self.offer.group,
            genesis: self.offer.genesis,
            signing: *self.keys.signing,
            sealing: *self.keys.sealing,
        })
    }
}

#[uniffi::export]
impl SyncReplicaRecovery {
    pub fn preview(
        &self,
        backup: String,
        choices: String,
        lost: Vec<Vec<u8>>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRecoveryReview, CoreError> {
        let candidate = self.candidate()?;
        let adapter = ReplicaTransport(Platform(platform));
        let client = Client::new(
            &adapter,
            &candidate.origin,
            candidate.group,
            candidate.generation,
            self.keys.signing.clone(),
        )?;
        let current = CandidateV2::read(
            &client,
            &self.offer,
            &self.keys,
            &candidate.operator,
            &mut self.download.lock().unwrap(),
        )
        .map_err(CoreError::rotation)?;
        let roster = current.epoch().roster();
        let devices = roster
            .active_devices()
            .into_iter()
            .map(|(id, revision)| SyncDeviceStatus {
                id: id.to_vec(),
                revision,
                own: false,
                joined_with_phrase: roster.admitted_by_recovery(&id),
            })
            .collect();
        let removals = if lost.is_empty() {
            vec![]
        } else {
            roster
                .removal_candidates(&ids(lost)?, self.keys.candidate()?.id)?
                .into_iter()
                .map(|d| d.to_vec())
                .collect()
        };
        Ok(SyncReplicaRecoveryReview {
            devices,
            removals,
            initial: summary(&current.preview(Path::new(&backup), &parse_json(&choices)?)?)?,
        })
    }

    pub fn confirm(
        &self,
        workspace: Arc<WorkspaceStore>,
        approval: SyncInitialApproval,
        selection: SyncReplicaRecoverySelection,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        workspace.admit(true)?;
        if approval.creator {
            return Err(invalid("Invalid recovery approval."));
        }
        let candidate = self.candidate()?;
        let adapter = ReplicaTransport(Platform(platform.clone()));
        let client = Client::new(
            &adapter,
            &candidate.origin,
            candidate.group,
            candidate.generation,
            self.keys.signing.clone(),
        )?;
        let current = CandidateV2::read(
            &client,
            &self.offer,
            &self.keys,
            &candidate.operator,
            &mut self.download.lock().unwrap(),
        )
        .map_err(CoreError::rotation)?;
        let approval_hash = sync_fixed(approval.approval)?;
        let plan = current.plan(
            &self.offer,
            &self.keys,
            RecoverySelection {
                lost: &ids(selection.lost)?,
                keep: &ids(selection.keep)?,
            },
            &ids(selection.reviewed)?,
            approval_hash,
        )?;
        let saved = Pending {
            candidate,
            plan,
            backup: approval.backup,
            choices: approval.choices,
            approval: approval_hash,
            credentials: None,
        };
        let next = Zeroizing::new(encode(&saved)?);
        current
            .stage_with(
                &saved.plan,
                &workspace.store,
                &self.keys,
                &self.offer,
                Path::new(&saved.backup),
                &parse_json(&saved.choices)?,
                || {
                    platform
                        .recovery_save(self.expected.as_deref().cloned(), next.to_vec())
                        .map_err(|_| StoreError::new("Cannot save recovery plan.".into()))
                },
            )
            .map_err(CoreError::rotation)
    }
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn cancel_replica_recovery(&self, platform: Arc<dyn SyncPlatform>) -> Result<(), CoreError> {
        self.admit(true)?;
        let Some(bytes) = platform.recovery_read()?.map(Zeroizing::new) else { return Ok(()) };
        let pending = decode(&bytes)?;
        if pending.credentials.is_some() { return Err(invalid("Recovery already confirmed.")); }
        let keys = DeviceKeys {
            signing: Zeroizing::new(pending.candidate.signing),
            sealing: Zeroizing::new(pending.candidate.sealing),
        };
        pending.plan.cancel(&self.store, &keys)?;
        platform.recovery_clear(bytes.to_vec())
    }

    pub fn advance_replica_recovery(
        &self,
        approval: Option<SyncInitialApproval>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRecoveryStep, CoreError> {
        self.admit(true)?;
        let mut bytes = Zeroizing::new(
            platform
                .recovery_read()?
                .ok_or_else(|| invalid("Missing recovery plan."))?,
        );
        let mut p = decode(&bytes)?;
        let c = &p.candidate;
        let keys = DeviceKeys {
            signing: Zeroizing::new(c.signing),
            sealing: Zeroizing::new(c.sealing),
        };
        if !self.store.replica_active() || self.store.replica_retired()? {
            let adapter = ReplicaTransport(Platform(platform.clone()));
            let client = Client::new(
                &adapter,
                &c.origin,
                c.group,
                c.generation,
                keys.signing.clone(),
            )?;
            let done = match p
                .plan
                .advance(
                    &self.store,
                    &client,
                    &keys,
                    &c.operator,
                    Path::new(&p.backup),
                )
                .map_err(CoreError::rotation)?
            {
                RecoveryStep::Pending => return Ok(SyncReplicaRecoveryStep::Pending),
                RecoveryStep::Review => return Ok(SyncReplicaRecoveryStep::Review),
                RecoveryStep::Joined(done) => done,
            };
            if let Some(a) = approval {
                if a.creator {
                    return Err(invalid("Invalid recovery approval."));
                }
                p.approval = sync_fixed(a.approval)?;
                p.backup = a.backup;
                p.choices = a.choices;
            }
            let choices = parse_json(&p.choices)?;
            p.credentials = Some(Credentials {
                origin: c.origin.clone(),
                generation: c.generation,
                operator: c.operator,
                group: c.group,
                genesis: c.genesis,
                signing: c.signing,
                sealing: c.sealing,
                content: *done.secrets.content,
                recovery: *done.secrets.recovery,
                epoch: done.epoch.epoch(),
            });
            let next = Zeroizing::new(encode(&p)?);
            platform.recovery_save(Some(bytes.to_vec()), next.to_vec())?;
            bytes = next;
            let mut download = JoinDownload::default();
            let path = Path::new(&p.backup);
            let mut local = self.workspace.lock().unwrap();
            let result = done.install(
                &self.store,
                &client,
                &mut download,
                path,
                &choices,
                p.approval,
            );
            if self.store.replica_active() {
                let current = self.store.replica_local()?;
                if **local != current {
                    self.install_received(&mut local, current);
                }
            }
            drop(local);
            if matches!(result, Err(StoreError(_, StoreFailure::JoinChanged))) {
                return Ok(SyncReplicaRecoveryStep::NeedsApproval {
                    initial: summary(
                        &done
                            .preview(&client, &mut download, path, &choices)
                            .map_err(CoreError::rotation)?,
                    )?,
                });
            }
            result.map_err(CoreError::rotation)?;
        }
        let credentials = p
            .credentials
            .as_ref()
            .ok_or_else(|| invalid("Missing recovered credentials."))?;
        p.plan.finish(&self.store, &keys)?;
        platform.recovery_install(bytes.to_vec(), encode(credentials)?, p.backup)?;
        platform.recovery_clear(bytes.to_vec())?;
        Ok(SyncReplicaRecoveryStep::Installed)
    }

    pub fn unseen_recovery_phrase(
        &self,
        bytes: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Option<SyncRecoveredPhrase>, CoreError> {
        self.admit(true)?;
        if !self.store.replica_active() || platform.recovery_read()?.is_some() {
            return Ok(None);
        }
        let group = restore_replica_group(bytes, platform)?;
        let status = self
            .store
            .with_replica(|r| r.rotation_status(&group.device.keys))?;
        if let Some(RotationStatus::Unseen(hash)) = status
            && hash == group.epoch.rotation_hash()
        {
            return Ok(Some(SyncRecoveredPhrase {
                hash: hash.to_vec(),
                phrase: group.recovery_phrase()?,
            }));
        }
        Ok(None)
    }

    pub fn mark_recovery_phrase_seen(&self, hash: Vec<u8>) -> Result<(), CoreError> {
        self.admit(true)?;
        let hash = sync_fixed(hash)?;
        Ok(self.store.with_replica(|r| r.rotation_phrase_seen(hash))?)
    }
}

#[derive(uniffi::Record)]
pub struct SyncRecoveredPhrase {
    pub hash: Vec<u8>,
    pub phrase: String,
}
