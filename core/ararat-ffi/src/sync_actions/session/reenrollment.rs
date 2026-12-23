use super::*;
use ararat_core::sync::{
    crypto::{digest, public_key},
    membership::Proposal,
    replica::CopyReset,
    wire::Digest,
};

#[derive(uniffi::Record)]
pub struct SyncRestoredWriter {
    pub device: Vec<u8>,
    pub pins_survived: bool,
    pub removed: bool,
}

#[derive(Clone, uniffi::Record)]
pub struct SyncCopyReset {
    pub revision: u64,
    pub edits: u64,
    pub pin_present: bool,
}

impl From<CopyReset> for SyncCopyReset {
    fn from(r: CopyReset) -> Self {
        Self { revision: r.revision, edits: r.edits, pin_present: r.pin_present }
    }
}

#[derive(Clone, uniffi::Record)]
pub struct SyncReplacementReview {
    pub old_device: Vec<u8>,
    pub new_device: Vec<u8>,
    pub candidate: Vec<u8>,
    pub predecessor: Vec<u8>,
    pub reset: Option<SyncCopyReset>,
}

#[derive(uniffi::Record)]
pub struct SyncEnrollmentPreview {
    pub backup: String,
    pub choices: String,
    pub prior_credentials: Option<Vec<u8>>,
}

#[uniffi::export]
pub fn sync_credential_device(bytes: Vec<u8>) -> Result<Vec<u8>, CoreError> {
    Ok(digest(&public_key(&Credentials::read(bytes)?.signing)).to_vec())
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn sync_reset_proof(
        &self, credentials: Vec<u8>, prior: Option<Vec<u8>>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let adapter = Platform(platform.clone());
        let Some(prior) = prior else {
            let saved = Credentials::read(credentials)?;
            let old = digest(&public_key(&saved.signing));
            let (bootstrap, roster) = saved.verified_bootstrap(&adapter)?;
            let allowed = self.store.sync_reset_allowed(&roster, bootstrap.tip, bootstrap.epoch, old, None)?;
            return Ok(allowed.then(|| bootstrap.tip.to_vec()));
        };
        let prior = Credentials::read(prior)?;
        let old = digest(&public_key(&prior.signing));
        let group = restore_sync_group(credentials, platform)?;
        let epoch = &group.epoch;
        if prior.group != epoch.group() || prior.generation != epoch.generation()
            || prior.epoch != epoch.epoch() || old != digest(&prior.genesis)
        {
            return Ok(None);
        }
        let client = group.client(&adapter)?;
        let clock = paced_clock(&client, u64::MAX, |_| Ok(()));
        let client = group.client(&adapter)?.with_relay_clock(&clock);
        let new = group.device.keys.candidate()?.id;
        let seed = epoch_key(&group.secrets.content, epoch.group(), epoch.epoch(), "relay");
        let staged = CatchUp {
            epoch, previous: None, read_seed: &seed,
            relay_millis: client.time()?.checked_mul(1000).ok_or_else(|| invalid("Relay time overflow."))?,
            recovery_approval: Some(epoch.roster_tip()),
        }.restart(&client, self.store.independent_pins()?, new, false, &self.store)?;
        let allowed = self.store.sync_reset_allowed(
            epoch.roster(), epoch.roster_tip(), epoch.epoch(), old, Some((new, &staged)),
        )?;
        Ok(allowed.then(|| epoch.roster_tip().to_vec()))
    }

    pub fn begin_sync_reset(&self, pins: Vec<u8>, manifest: Vec<u8>) -> Result<(), CoreError> {
        Ok(self.store.begin_sync_reset(pins, manifest)?)
    }

    pub fn begin_candidate_reset(&self, manifest: Vec<u8>) -> Result<(), CoreError> {
        Ok(self.store.begin_candidate_reset(manifest)?)
    }

    pub fn pending_sync_reset(&self) -> Result<Option<Vec<u8>>, CoreError> {
        self.store.pending_sync_reset().map_err(CoreError::interrupted_reset)
    }

    pub fn finish_sync_reset(&self, manifest: Vec<u8>) -> Result<(), CoreError> {
        self.store.finish_sync_reset(manifest).map_err(CoreError::interrupted_reset)
    }

    pub fn replica_writer_identity(&self, bytes: Vec<u8>) -> Result<SyncRestoredWriter, CoreError> {
        if !self.replica_active() { return Err(invalid("No installed replica.")); }
        Ok(SyncRestoredWriter {
            device: sync_credential_device(bytes)?,
            pins_survived: self.store.replica_pin_present()?,
            removed: false,
        })
    }

    pub fn review_replica_replacement(
        &self, credentials: Vec<u8>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplacementReview, CoreError> {
        if !self.replica_active() { return Err(invalid("No installed replica.")); }
        replacement_review(self, credentials, platform)
    }

    pub fn review_admitted_copy(&self, old_device: Vec<u8>) -> Result<SyncCopyReset, CoreError> {
        Ok(self.store.copy_reset_inputs(sync_fixed(old_device)?)?.into())
    }

    pub fn replace_replica_writer(
        &self, credentials: Vec<u8>, review: SyncReplacementReview, platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<u8>, CoreError> {
        if !self.replica_active() { return Err(invalid("No installed replica.")); }
        replace_writer(self, credentials, review, platform)?.credential_bytes()
    }

    pub fn sync_restored_writer(&self) -> Result<Option<SyncRestoredWriter>, CoreError> {
        let Some(device) = self.store.sync_replacement_device()? else {
            return Ok(None);
        };
        Ok(Some(SyncRestoredWriter {
            device: device.to_vec(),
            pins_survived: self.store.independent_pins()?.is_some(),
            removed: self.store.sync_removed()?,
        }))
    }

    pub fn fence_sync_restore(&self) -> Result<(), CoreError> {
        Ok(self.store.fence_restored_sync()?)
    }
}

#[uniffi::export]
pub fn prepare_sync_replacement(
    workspace: Arc<WorkspaceStore>,
    credentials: Vec<u8>,
    platform: Arc<dyn SyncPlatform>,
) -> Result<SyncReplacementReview, CoreError> {
    replacement_review(&workspace, credentials, platform)
}

fn replacement_review(
    workspace: &WorkspaceStore, credentials: Vec<u8>, platform: Arc<dyn SyncPlatform>,
) -> Result<SyncReplacementReview, CoreError> {
    let (group, old, reset) = if workspace.replica_active() {
        let adapter = ReplicaTransport(Platform(platform.clone()));
        let group = restore_replica(credentials, platform, None, true)?;
        let (old, reset) = workspace.store.check_replica_writer(&group.client(&adapter)?, &group.epoch, &group.secrets.content)?;
        (group, old, reset)
    } else {
        let group = restore_group(credentials, platform, Some(workspace))?;
        let old = workspace.store.sync_check_restored_group(&group.epoch)?;
        (group, old, None)
    };
    if group.device.keys.candidate()?.id != old {
        return Err(invalid("The restored writer's signing key is unavailable."));
    }
    let fresh = SyncDeviceAction::generate()?;
    Ok(SyncReplacementReview {
        old_device: old.to_vec(),
        new_device: fresh.keys.candidate()?.id.to_vec(),
        candidate: fresh.pairing_credential(),
        predecessor: group.epoch.roster_tip().to_vec(),
        reset: reset.map(Into::into),
    })
}

#[uniffi::export]
pub fn replace_sync_writer(
    workspace: Arc<WorkspaceStore>,
    credentials: Vec<u8>,
    review: SyncReplacementReview,
    platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncGroupAction>, CoreError> {
    replace_writer(&workspace, credentials, review, platform)
}

fn replace_writer(
    workspace: &WorkspaceStore, credentials: Vec<u8>, review: SyncReplacementReview, platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncGroupAction>, CoreError> {
    let old = Credentials::read(credentials.clone())?;
    let replacement = SyncDeviceAction::restore_pairing_credential(review.candidate)?;
    let new = replacement.keys.candidate()?.id;
    let old_device = digest(&public_key(&old.signing));
    let replica = workspace.replica_active();
    if (!replica && Some(old_device) != workspace.store.sync_replacement_device()?)
        || review.old_device != old_device
        || review.new_device != new
    {
        return Err(invalid("Restored writer identities changed."));
    }
    let expected: Digest = sync_fixed(review.predecessor)?;
    let reset = review.reset.map(|r| CopyReset { revision: r.revision, edits: r.edits, pin_present: r.pin_present });
    let transport = ReplicaTransport(Platform(platform.clone()));
    let adapter: &dyn Transport = if replica { &transport } else { &transport.0 };
    let client = Client::new(
        adapter,
        &old.origin,
        old.group,
        old.generation,
        replacement.keys.signing.clone(),
    )?;
    let now = client.time()?;
    let bootstrap_candidate = |now| if replica {
        client.replica_bootstrap(now, &old.operator)
    } else {
        client.bootstrap(now, &old.operator)
    };
    let already_committed = match bootstrap_candidate(now) {
        Ok(bootstrap) => Some(bootstrap),
        Err(StoreError(_, StoreFailure::Http(401 | 403, _))) => None,
        Err(error) if replica => return Err(error.into()),
        Err(_) => None,
    };
    let bootstrap = if let Some(bootstrap) = already_committed {
        bootstrap
    } else if replica {
        let current = restore_replica(credentials, platform, None, true)?;
        if current.epoch.roster_tip() != expected {
            return Err(StoreError::stale_reset().into());
        }
        let proposal = Proposal::replace(&current.epoch, &current.secrets, &current.device.keys, &replacement.keys, None)?;
        let sent = workspace.store.submit_replica_replacement(&current.client(adapter)?, &current.epoch,
            &current.secrets.content, &proposal, &replacement.keys.signing, reset);
        if sent == Err(StoreError::stale_reset()) {
            return Err(StoreError::stale_reset().into());
        }
        bootstrap_candidate(client.time()?).map_err(|error| sent.err().unwrap_or(error))?
    } else {
        let current = restore_sync_group(credentials, platform)?;
        workspace.store.sync_check_restored_group(&current.epoch)?;
        if current.epoch.roster_tip() != expected {
            return Err(invalid(
                "The roster changed. Review the restored writer again.",
            ));
        }
        let current_client = current.client(adapter)?;
        let clock = paced_clock(&current_client, u64::MAX, |_| Ok(()));
        let current_client = current.client(adapter)?.with_relay_clock(&clock);
        let (staged, _) =
            current.enrollment_stage(&current_client, workspace, Some(&old), None)?;
        let final_head = staged.state().head(&old_device);
        let proposal = Proposal::replace(
            &current.epoch,
            &current.secrets,
            &current.device.keys,
            &replacement.keys,
            final_head,
        )?;
        let sent = current_client.submit_membership(&proposal, current_client.time()?);
        client
            .bootstrap(client.time()?, &old.operator)
            .map_err(|error| sent.err().unwrap_or(error))?
    };
    let roster = Arc::new(Roster::verify(
        &bootstrap.revisions,
        old.group,
        old.generation,
        old.genesis,
    )?);
    let admission = roster
        .admission_revision(&new)
        .ok_or_else(|| invalid("The replacement was not admitted."))?;
    if admission < 2
        || bootstrap
            .revisions
            .get((admission - 2) as usize)
            .map(|entry| digest(entry))
            != Some(expected)
    {
        return Err(invalid("Replacement does not follow the approved roster."));
    }
    let handoff = bootstrap
        .handoff
        .ok_or_else(|| invalid("Replacement handoff is unavailable."))?;
    let payload =
        roster.open_handoff(bootstrap.epoch, &new, &replacement.keys.sealing, &handoff)?;
    let secrets = EpochSecrets {
        content: Zeroizing::new(payload[1]),
        recovery: Zeroizing::new(payload[0]),
    };
    let epoch = Arc::new(Epoch::from_roster(
        roster,
        bootstrap.epoch,
        &secrets.content,
    )?);
    if epoch.roster_tip() != bootstrap.tip {
        return Err(invalid(
            "Replacement bootstrap does not match the verified roster.",
        ));
    }
    let proof = epoch
        .roster()
        .admission_hash(&new)
        .ok_or_else(|| invalid("Missing replacement revision."))?;
    let result = Arc::new(SyncGroupAction {
        download: Mutex::new(Some(Default::default())),
        epoch,
        secrets,
        device: replacement,
        origin: old.origin.clone(),
        operator: old.operator,
    });
    let clock = paced_clock(&client, u64::MAX, |_| Ok(()));
    let client = result.client(adapter)?.with_relay_clock(&clock);
    if replica {
        workspace.store.remember_replacement(&result.epoch, &bootstrap.revisions, old_device, new)?;
        workspace.store.install_replica_replacement(&client, &result.epoch, &result.secrets, old_device, &old.content, handoff, reset)?;
        workspace.store.with_replica(|r| workspace.refresh_replica_workspace(r))?;
        return Ok(result);
    }
    let (staged, _) = result.enrollment_stage(&client, workspace, Some(&old), Some(proof))?;
    workspace
        .store
        .sync_reenrollment_cut(&result.epoch, staged, new, proof)?;
    Ok(result)
}

impl SyncGroupAction {
    fn enrollment_stage(
        &self,
        client: &Client<'_>,
        workspace: &WorkspaceStore,
        prior: Option<&Credentials>,
        recovery: Option<Digest>,
    ) -> Result<(Staged, u64), CoreError> {
        let seconds = client.time()?;
        let now = seconds
            .checked_mul(1000)
            .ok_or_else(|| invalid("Relay time overflow."))?;
        let pins = workspace.store.independent_pins()?;
        let previous = pins
            .as_ref()
            .filter(|pins| pins.epoch != self.epoch.epoch())
            .map(|pins| {
                let prior = prior
                    .filter(|prior| prior.epoch == pins.epoch && prior.group == self.epoch.group())
                    .ok_or_else(|| invalid("The independently pinned epoch key is unavailable."))?;
                let roster = Arc::new(self.epoch.roster().clone());
                Ok::<_, CoreError>(Epoch::from_roster(roster, pins.epoch, &prior.content)?)
            })
            .transpose()?;
        let seed = epoch_key(
            &self.secrets.content,
            self.epoch.group(),
            self.epoch.epoch(),
            "relay",
        );
        let catchup = CatchUp {
            epoch: &self.epoch,
            previous: previous.as_ref(),
            read_seed: &seed,
            relay_millis: now,
            recovery_approval: recovery,
        };
        let device = self.device.keys.candidate()?.id;
        let staged = if recovery.is_none() {
            catchup.fetch_reenrollment(client, pins, device)?
        } else {
            catchup.preview(client, pins, device, false, &workspace.store)?
        };
        Ok((staged, now))
    }
}

#[uniffi::export]
impl SyncGroupAction {
    pub fn reenrollment_preview(
        &self,
        workspace: Arc<WorkspaceStore>,
        review: SyncEnrollmentPreview,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncInitialPreview, CoreError> {
        let adapter = Platform(platform);
        let client = self.client(&adapter)?;
        let device = self.device.keys.candidate()?.id;
        let proof = self
            .epoch
            .roster()
            .admission_hash(&device)
            .ok_or_else(|| invalid("Missing re-enrollment revision."))?;
        let prior = review
            .prior_credentials
            .map(Credentials::read)
            .transpose()?;
        let clock = paced_clock(&client, u64::MAX, |_| Ok(()));
        let client = self.client(&adapter)?.with_relay_clock(&clock);
        let (staged, _) =
            self.enrollment_stage(&client, &workspace, prior.as_ref(), Some(proof))?;
        let staged = workspace
            .store
            .sync_reenrollment_cut(&self.epoch, staged, device, proof)?;
        summary(&workspace.store.sync_initial_preview(
            &self.epoch,
            &staged,
            &PathBuf::from(review.backup),
            &parse_json(&review.choices)?,
        )?)
    }

    pub fn begin_reenrollment(
        &self,
        workspace: Arc<WorkspaceStore>,
        lease: Arc<SyncLeaseAction>,
        review: SyncEnrollmentPreview,
        approval: Vec<u8>,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let adapter = Platform(platform);
        let client = self.client(&adapter)?;
        let device = self.device.keys.candidate()?.id;
        let proof = self
            .epoch
            .roster()
            .admission_hash(&device)
            .ok_or_else(|| invalid("Missing re-enrollment revision."))?;
        let prior = review
            .prior_credentials
            .map(Credentials::read)
            .transpose()?;
        let mut lease = lease.lease.lock().unwrap();
        let result = (|| {
            let lease_id = lease.id;
            let candidate = self.device.keys.candidate()?;
            let clock = super::rotation::paced_clock(&client, 1500, |now| {
                client.renew_rotation(lease_id, candidate, None, now)
            });
            let paced = self.client(&adapter)?.with_relay_clock(&clock).under_lease();
            let (mut staged, mut now) =
                self.enrollment_stage(&paced, &workspace, prior.as_ref(), Some(proof))?;
            if staged.state().heads() != lease.heads {
                return Err(invalid("The restored preview heads changed."));
            }
            if staged.checkpoint() != lease.checkpoint {
                let mut id = [0; 16];
                getrandom::fill(&mut id).map_err(|_| invalid("OS randomness unavailable."))?;
                let checkpoint = snapshot::seal(
                    &self.epoch,
                    staged.state(),
                    Purpose::Periodic,
                    id,
                    &self.device.keys.signing,
                )?;
                lease.checkpoint = paced.publish_checkpoint(
                    &checkpoint,
                    self.epoch.roster_tip(),
                    Some(lease.id),
                    now / 1000,
                    None,
                )?;
                (staged, now) =
                    self.enrollment_stage(&paced, &workspace, prior.as_ref(), Some(proof))?;
            }
            *lease = Lease {
                checkpoint: lease.checkpoint,
                ..paced.renew_initial(lease.id, now / 1000)?
            };
            let request = Publication {
                role: InitialRole::Joiner,
                lease: lease.clone(),
                approval: sync_fixed(approval)?,
                choices: parse_json(&review.choices)?,
                backup: PathBuf::from(review.backup),
                device,
            };
            Ok(workspace.store.sync_begin_reenrollment(
                self.epoch.clone(),
                staged,
                request,
                proof,
                now,
            )?)
        })();
        if result.is_err() && workspace.store.sync_initial_lease()? != Some(lease.id)
        {
            let released = client.time().and_then(|now| client.release_initial(lease.id, now));
            if matches!(&result, Err(CoreError::Store { message })
                if message == "The verified group is not ready for this initial publication role")
            {
                released?;
            }
        }
        result
    }
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn restored_id(&self, workspace: Arc<WorkspaceStore>) -> Result<Vec<u8>, CoreError> {
        Ok(workspace
            .store
            .sync_check_restored_group(&self.group.epoch)?
            .to_vec())
    }

    pub fn replacement_id(&self) -> Result<Vec<u8>, CoreError> {
        Ok(self.group.device.keys.candidate()?.id.to_vec())
    }
}

#[derive(uniffi::Record)]
pub struct SyncRecoveryStream {
    pub device: Vec<u8>,
    pub head: u64,
    pub keep_through: u64,
}

#[derive(uniffi::Record)]
pub struct SyncRecoveryCut {
    pub streams: Vec<SyncRecoveryStream>,
    pub frozen: Vec<u8>,
    pub cutoff: Vec<u8>,
    pub reset_millis: Option<u64>,
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn prior_credentials(&self) -> Result<Vec<u8>, CoreError> {
        self.group.credential_bytes()
    }

    pub fn recovery_streams(
        &self,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<SyncRecoveryStream>, CoreError> {
        let adapter = Platform(platform);
        let client = self.group.client(&adapter)?;
        let epoch = &self.group.epoch;
        let key = epoch_key(
            &self.group.secrets.content,
            epoch.group(),
            epoch.epoch(),
            "relay",
        );
        let target = client.heads(epoch.epoch(), client.time()?, &key)?;
        if target.roster != epoch.roster_tip() || target.base != epoch.base() {
            return Err(invalid("The signed recovery roster changed."));
        }
        Ok(target
            .heads
            .iter()
            .map(|entry| SyncRecoveryStream {
                device: entry.dot.device.to_vec(),
                head: entry.dot.seq,
                keep_through: entry.dot.seq,
            })
            .collect())
    }

    pub fn verify_recovery_cut(
        &self,
        workspace: Arc<WorkspaceStore>,
        streams: Vec<SyncRecoveryStream>,
        reset_clock: bool,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncRecoveryCut, CoreError> {
        let adapter = Platform(platform);
        let client = self.group.client(&adapter)?;
        let epoch = &self.group.epoch;
        let key = epoch_key(
            &self.group.secrets.content,
            epoch.group(),
            epoch.epoch(),
            "relay",
        );
        let now = client.time()?;
        let target = client.heads(epoch.epoch(), now, &key)?;
        if streams.len() != target.heads.len()
            || target.roster != epoch.roster_tip()
            || target.base != epoch.base()
        {
            return Err(invalid(
                "The recovery heads changed. Review the streams again.",
            ));
        }
        let mut cutoff = Vec::new();
        for (input, head) in streams.iter().zip(&target.heads) {
            if input.device != head.dot.device
                || input.head != head.dot.seq
                || input.keep_through > input.head
            {
                return Err(invalid(
                    "The recovery cutoff is outside the reviewed heads.",
                ));
            }
            match input.keep_through {
                0 => {}
                seq if seq == head.dot.seq => cutoff.push(*head),
                seq => {
                    let page = client.stream(epoch.epoch(), head.dot.device, seq - 1, now, &key)?;
                    let (entry, _) = page
                        .first()
                        .filter(|(entry, _)| entry.dot.seq == seq)
                        .ok_or_else(|| invalid("The chosen recovery entry is unavailable."))?;
                    cutoff.push(*entry);
                }
            }
        }
        let millis = now
            .checked_mul(1000)
            .ok_or_else(|| invalid("Relay time overflow."))?;
        let catchup = CatchUp {
            epoch,
            previous: None,
            read_seed: &key,
            relay_millis: millis,
            recovery_approval: None,
        };
        let candidate = self.group.device.keys.candidate()?;
        let clock = super::rotation::paced_clock(&client, 480, |seconds| {
            client
                .prepare_recovery(&self.offer, candidate, None, seconds)
                .map(|_| ())
        });
        let paced = self.group.client(&adapter)?.with_relay_clock(&clock);
        let verified = catchup.resume_prefix(&paced, &cutoff, reset_clock, &workspace.store)?;
        if target.heads != verified.frozen || verified.state.heads() != cutoff {
            return Err(invalid("The recovery cut changed during verification."));
        }
        let encoded = |heads: Vec<wire::Head>| {
            wire::encode(&wire::array(heads.iter().map(wire::Head::value)))
        };
        Ok(SyncRecoveryCut {
            streams,
            frozen: encoded(verified.frozen),
            cutoff: encoded(cutoff),
            reset_millis: reset_clock.then_some(millis),
        })
    }
}
