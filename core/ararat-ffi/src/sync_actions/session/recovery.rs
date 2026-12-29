use super::*;
use ararat_core::sync::{
    membership::{RecoveryOffer, RecoverySelection},
    wire::Digest,
    replica::{
        Cancellation, JoinDownload, RecoveryCandidate as CandidateV2, RecoveryPlan, RecoveryStep, RotationStatus,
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
    removed: Option<Device>,
    #[serde(default)]
    cancelling: bool,
}

impl Pending {
    fn cancellation(&self, store: &WorkspaceStore) -> Result<Cancellation, CoreError> {
        if let Some(expected) = self.removed {
            return Ok(self.plan.check_removal(&store.store, &self.keys(), expected)?);
        }
        if self.credentials.is_none() && let Ok(status) = self.plan.check_cancel(&store.store, &self.keys()) {
            return Ok(status);
        }
        Err(invalid("Confirm recovery status before cancelling"))
    }

    fn keys(&self) -> DeviceKeys {
        DeviceKeys {
            signing: Zeroizing::new(self.candidate.signing),
            sealing: Zeroizing::new(self.candidate.sealing),
        }
    }
}

#[uniffi::export]
pub fn unreadable_sync_message() -> String {
    StoreError::unreadable_sync().0
}

fn decode(bytes: &[u8]) -> Result<Pending, StoreError> {
    serde_json::from_slice(bytes).map_err(|_| StoreError::unreadable_sync())
}

fn encode(value: &impl serde::Serialize) -> Result<Vec<u8>, CoreError> {
    serde_json::to_vec(value).map_err(|_| invalid("Cannot save recovery."))
}

fn update(
    bytes: &[u8], platform: &dyn SyncPlatform, edit: impl FnOnce(&mut Pending),
) -> Result<Zeroizing<Vec<u8>>, StoreError> {
    let mut saved = decode(bytes)?;
    edit(&mut saved);
    let next = Zeroizing::new(encode(&saved).map_err(|_| StoreError::new("Invalid recovery plan.".into()))?);
    platform.recovery_save(Some(bytes.to_vec()), next.to_vec())
        .map_err(|_| StoreError::new("Cannot save recovery plan.".into()))?;
    Ok(next)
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
    reviewed_head: Mutex<Option<Digest>>,
    expected: Mutex<Option<Zeroizing<Vec<u8>>>>,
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
    Retired,
    NeedsApproval { initial: SyncInitialPreview, not_removed: Vec<Vec<u8>> },
    Installed,
    Cancelled,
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
        .map_err(|error| match error.1 {
            StoreFailure::Http(401, _) => invalid("Recovery phrase rejected"),
            _ => CoreError::rotation(error),
        })?;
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
        reviewed_head: Mutex::default(),
        expected: Mutex::new(expected),
    }))
}

fn recovery_error(error: StoreError) -> CoreError {
    if let StoreFailure::Http(409, retry_after) = error.1 {
        return CoreError::Sync {
            message: error.0,
            kind: crate::SyncFailureKind::GroupBusy { retry_after },
        };
    }
    CoreError::rotation(error)
}

impl SyncReplicaRecovery {
    fn conflict(&self, client: &Client<'_>, candidate: &RecoveryCandidate, error: StoreError) -> CoreError {
        if matches!(error.1, StoreFailure::Http(409, None))
            && let Err(reason) = self.offer.authorization().check_conflict(
                client, candidate.generation, &candidate.operator, *self.reviewed_head.lock().unwrap(),
            )
        {
            return recovery_error(reason);
        }
        recovery_error(error)
    }

    fn read<'a>(&self, client: &'a Client<'a>, candidate: &RecoveryCandidate) -> Result<CandidateV2<'a>, CoreError> {
        let result = CandidateV2::read(
            client, &self.offer, &self.keys, &candidate.operator, &mut self.download.lock().unwrap(),
        );
        if self.expected.lock().unwrap().is_some() {
            let bootstrap;
            let epoch = match &result {
                Ok(current) => current.epoch(),
                Err(StoreError(_, StoreFailure::Http(403, _))) => {
                    let reply = client.replica_bootstrap(client.time()?, &candidate.operator)?;
                    bootstrap = self.offer.verify_roster(candidate.generation, &reply.revisions)?;
                    if reply.tip != bootstrap.roster_tip() || reply.epoch != bootstrap.epoch() {
                        return Err(invalid("Recovery lookup and signed bootstrap disagree"));
                    }
                    &bootstrap
                }
                Err(_) => return result.map_err(|e| self.conflict(client, candidate, e)),
            };
            let device = self.keys.candidate()?;
            if device.admitted(epoch.roster())? {
                return Err(invalid("Finish the pending recovery first"));
            }
            if epoch.roster().admission_revision(&device.id).is_some() {
                return Err(invalid("Signed roster no longer admits this device"));
            }
        }
        result.map_err(|e| self.conflict(client, candidate, e))
    }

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
        let current = self.read(&client, &candidate)?;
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
        *self.reviewed_head.lock().unwrap() = Some(current.head_hash());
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
        let current = self.read(&client, &candidate)?;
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
            removed: None,
            cancelling: false,
        };
        let next = Zeroizing::new(encode(&saved)?);
        let missing_plan = self.expected.lock().unwrap().is_none();
        current
            .stage_with(
                &saved.plan,
                &workspace.store,
                &self.keys,
                &self.offer,
                Path::new(&saved.backup),
                &parse_json(&saved.choices)?,
                missing_plan,
                |_| {
                    let mut expected = self.expected.lock().unwrap();
                    let prior = match expected.as_ref() {
                        Some(value) if platform.recovery_read()
                            .map_err(|_| StoreError::new("Cannot read recovery plan.".into()))?.is_some() => Some(value.to_vec()),
                        _ => None,
                    };
                    platform
                        .recovery_save(prior, next.to_vec())
                        .map_err(|_| StoreError::new("Cannot save recovery plan.".into()))?;
                    *expected = Some(next);
                    Ok(())
                },
            )
            .map_err(|e| self.conflict(&client, &saved.candidate, e))
    }
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn newer_recovery_writer(&self, platform: Arc<dyn SyncPlatform>) -> Result<Option<Vec<u8>>, CoreError> {
        self.admit(true)?;
        let Some(bytes) = platform.recovery_read()?.map(Zeroizing::new) else { return Ok(None) };
        let Ok(p) = decode(&bytes) else { return Ok(None) };
        match p.cancellation(self) {
            Ok(Cancellation::Newer(id)) => Ok(Some(id.to_vec())),
            Err(e) if p.removed.is_some() => Err(e),
            _ => Ok(None),
        }
    }

    pub fn can_cancel_replica_recovery(&self, platform: Arc<dyn SyncPlatform>) -> Result<bool, CoreError> {
        self.admit(true)?;
        let Some(bytes) = platform.recovery_read()?.map(Zeroizing::new) else { return Ok(false) };
        let p = decode(&bytes)?;
        Ok(matches!(p.cancellation(self), Ok(Cancellation::Active | Cancellation::Refreshable | Cancellation::Newer(_) | Cancellation::Restored)))
    }

    pub fn retry_replica_recovery(&self, platform: Arc<dyn SyncPlatform>) -> Result<SyncReplicaRecoveryStep, CoreError> {
        self.resume_recovery(None, None, true, false, None, platform)
    }

    pub fn preview_recovered_merge(&self, backup: String, choices: String, platform: Arc<dyn SyncPlatform>) -> Result<Option<SyncInitialPreview>, CoreError> {
        match self.resume_recovery(None, Some((backup, choices)), false, false, None, platform)? {
            SyncReplicaRecoveryStep::NeedsApproval { initial, .. } => Ok(Some(initial)),
            SyncReplicaRecoveryStep::Retired => Ok(None),
            _ => Err(invalid("Recovery changed.")),
        }
    }

    pub fn cancel_replica_recovery(&self, previous: Option<Vec<u8>>, platform: Arc<dyn SyncPlatform>) -> Result<SyncReplicaRecoveryStep, CoreError> {
        self.resume_recovery(None, None, false, true, previous, platform)
    }

    pub fn advance_replica_recovery(
        &self,
        approval: Option<SyncInitialApproval>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRecoveryStep, CoreError> {
        self.resume_recovery(approval, None, false, false, None, platform)
    }
}

impl WorkspaceStore {
    fn resume_recovery(
        &self, approval: Option<SyncInitialApproval>, preview: Option<(String, String)>,
        retry: bool, cancel: bool, previous: Option<Vec<u8>>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRecoveryStep, CoreError> {
        self.admit(true)?;
        let mut bytes = Zeroizing::new(
            platform
                .recovery_read()?
                .ok_or_else(|| invalid("Missing recovery plan."))?,
        );
        let mut p = decode(&bytes)?;
        if cancel || p.removed.is_some() {
            match p.cancellation(self)? {
                Cancellation::Review => return Ok(SyncReplicaRecoveryStep::Review),
                Cancellation::Restored => (),
                Cancellation::Newer(writer) => {
                    if let Some(raw) = &previous && sync_credential_device(raw.clone())? != writer {
                        return Err(invalid("Sync credentials changed."));
                    }
                }
                Cancellation::Active | Cancellation::Refreshable => {
                    if !p.cancelling {
                        bytes = update(&bytes, platform.as_ref(), |saved| saved.cancelling = true)?;
                        p.cancelling = true;
                    }
                }
            }
        }
        let c = &p.candidate;
        let keys = p.keys();
        let installed = self.store.replica_active() && !self.store.moved_pairing()?
            && self.store.missing_key_writer()?.is_none() && !self.store.replica_retired()?;
        if preview.is_some() && (p.credentials.is_none() || installed) {
            return Err(invalid("Recovery changed."));
        }
        if !installed {
            if let Some(saved) = &p.credentials {
                c.check_group(&saved.origin, saved.generation, saved.operator, saved.group, saved.genesis)?;
                if saved.signing != c.signing || saved.sealing != c.sealing {
                    return Err(invalid("Recovery credentials changed."));
                }
            }
            let adapter = ReplicaTransport(Platform(platform.clone()));
            let client = Client::new(
                &adapter,
                &c.origin,
                c.group,
                c.generation,
                keys.signing.clone(),
            )?;
            if let Some(expected) = p.removed {
                let newer = p.plan.finish_removal(&self.store, &client, &keys, expected)?;
                platform.recovery_clear(bytes.to_vec())?;
                return Ok(if newer { SyncReplicaRecoveryStep::Cancelled } else { SyncReplicaRecoveryStep::Review });
            }
            let cancelling = p.credentials.is_none() && (cancel || p.cancelling);
            let mut discard = cancelling;
            let retry_error = |mut error: StoreError| {
                if matches!(error.1, StoreFailure::Http(409, None))
                    && let Err(reason) = p.plan.check_conflict(&client, &c.operator)
                {
                    error = reason;
                }
                if matches!(error.1, StoreFailure::RelayGenerationChanged | StoreFailure::Http(403, _)) {
                    p.plan.review_retirement(&self.store, &client, &keys, &c.operator).map_err(recovery_error)?;
                    return Ok(SyncReplicaRecoveryStep::Retired);
                }
                Err(recovery_error(error))
            };
            if retry && !cancelling && p.credentials.is_none() && p.plan.can_cancel(&self.store, &keys) {
                match p.plan.retry(&self.store, &client, &keys, &c.operator, Path::new(&p.backup), &parse_json(&p.choices)?) {
                    Ok(()) => return Ok(SyncReplicaRecoveryStep::Pending),
                    Err(StoreError(_, StoreFailure::JoinChanged | StoreFailure::Http(401 | 404, _))) => {
                        discard = true;
                    }
                    Err(error) => return retry_error(error),
                }
            }
            let mut removed = None;
            let mut retired = false;
            let previous = previous.map(Credentials::read).transpose()?
                .filter(|old| c.check_group(&old.origin, old.generation, old.operator, old.group, old.genesis).is_ok())
                .map(|old| Client::new(&adapter, &c.origin, c.group, c.generation, Zeroizing::new(old.signing)))
                .transpose()?;
            let done = match p
                .plan
                .advance_with(
                    &self.store,
                    &client,
                    &keys,
                    &c.operator,
                    Path::new(&p.backup),
                    discard,
                    p.credentials.as_ref().map(|saved| saved.epoch),
                    previous.as_ref(),
                    &mut retired,
                    |fingerprint| {
                        removed = Some(update(&bytes, platform.as_ref(), |saved| saved.removed = Some(fingerprint))?);
                        Ok(())
                    },
                )
                .map_err(recovery_error)?
            {
                RecoveryStep::Pending => return Ok(SyncReplicaRecoveryStep::Pending),
                RecoveryStep::Review => {
                    if let Some(saved) = removed {
                        platform.recovery_clear(saved.to_vec())?;
                    } else if cancelling {
                        platform.recovery_clear(bytes.to_vec())?;
                        return Ok(SyncReplicaRecoveryStep::Cancelled);
                    } else if retired {
                        if p.credentials.is_some() {
                            update(&bytes, platform.as_ref(), |saved| saved.credentials = None)?;
                        }
                        return Ok(SyncReplicaRecoveryStep::Retired);
                    } else if p.credentials.is_some() {
                        return Err(invalid("Ararat can’t verify the old sync group. Your edits stay on this Mac. Resume recovery to check again."));
                    } else if p.plan.can_cancel(&self.store, &keys) {
                        let result = p.plan.refresh(
                            &self.store, &client, &keys, &c.operator, Path::new(&p.backup),
                            &parse_json(&p.choices)?, |plan, approval| {
                                update(&bytes, platform.as_ref(), |saved| {
                                    saved.plan = plan;
                                    saved.approval = approval;
                                }).map(|_| ())
                            },
                        );
                        match result {
                            Ok(true) => return Ok(SyncReplicaRecoveryStep::Pending),
                            Ok(false) | Err(StoreError(_, StoreFailure::JoinChanged | StoreFailure::Http(401 | 404, _))) => (),
                            Err(error) => return retry_error(error),
                        }
                    }
                    return Ok(SyncReplicaRecoveryStep::Review);
                }
                RecoveryStep::Joined(done) => done,
            };
            let not_removed = done.not_removed.iter().map(|id| id.to_vec()).collect();
            if let Some((backup, choices)) = preview {
                let preview = done.preview(&client, &mut JoinDownload::default(), Path::new(&backup), &parse_json(&choices)?)
                    .map_err(CoreError::rotation)?;
                return Ok(SyncReplicaRecoveryStep::NeedsApproval { initial: summary(&preview)?, not_removed });
            }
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
            let result = done.install(
                &self.store,
                &client,
                &mut download,
                path,
                &choices,
                p.approval,
            );
            if matches!(result, Err(StoreError(_, StoreFailure::JoinChanged))) {
                return Ok(SyncReplicaRecoveryStep::NeedsApproval {
                    not_removed,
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

}

#[uniffi::export]
impl WorkspaceStore {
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
