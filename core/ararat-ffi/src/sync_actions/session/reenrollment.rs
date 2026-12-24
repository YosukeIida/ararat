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
            removed: self.store.replica_removed().unwrap_or(false),
        })
    }

    pub fn review_replica_replacement(
        &self, credentials: Vec<u8>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplacementReview, CoreError> {
        if !self.replica_active() { return Err(invalid("No installed replica.")); }
        replacement_review(self, credentials, platform)
    }

    pub fn refresh_replica_replacement(
        &self, credentials: Vec<u8>, mut review: SyncReplacementReview, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplacementReview, CoreError> {
        let old = Credentials::read(credentials.clone())?;
        let local = digest(&public_key(&old.signing));
        let keys = SyncDeviceAction::restore_pairing_credential(review.candidate.clone())?;
        let new = keys.keys.candidate()?.id;
        if review.old_device != local || review.new_device != new { return Err(invalid("Restored writer identities changed.")); }
        let transport = ReplicaTransport(Platform(platform.clone()));
        let client = Client::new(&transport, &old.origin, old.group, old.generation, keys.keys.signing.clone())?;
        match client.replica_bootstrap(client.time()?, &old.operator) {
            Ok(bootstrap) => {
                let roster = Roster::verify(&bootstrap.revisions, old.group, old.generation, old.genesis)?;
                check_replacement(self, &roster, &bootstrap.revisions, local, new, sync_fixed(review.predecessor.clone())?)?;
                review.reset = Some(self.store.copy_reset_inputs(local)?.into());
            }
            Err(StoreError(_, StoreFailure::Http(401 | 403, _))) => {
                let current = self.review_replica_replacement(credentials, platform)?;
                if current.predecessor != review.predecessor { return Ok(current); }
                review.reset = current.reset;
            }
            Err(error) => return Err(error.into()),
        }
        Ok(review)
    }

    pub fn replace_replica_writer(
        &self, credentials: Vec<u8>, review: SyncReplacementReview, platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<u8>, CoreError> {
        if !self.replica_active() { return Err(invalid("No installed replica.")); }
        replace_writer(self, credentials, review, platform)?.credential_bytes()
    }

}

pub(super) fn unverified(_: StoreError) -> CoreError {
    invalid("Invalid replacement history")
}

fn replacement_review(
    workspace: &WorkspaceStore, credentials: Vec<u8>, platform: Arc<dyn SyncPlatform>,
) -> Result<SyncReplacementReview, CoreError> {
    let adapter = ReplicaTransport(Platform(platform.clone()));
    let group = restore_replica(credentials, platform, None, Some(workspace))?;
    let (old, reset) = workspace.store.check_replica_writer(&group.client(&adapter)?, &group.epoch, &group.secrets.content)?;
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

fn check_replacement(
    workspace: &WorkspaceStore, roster: &Roster, entries: &[Vec<u8>], old_device: Digest, new: Digest, expected: Digest,
) -> Result<(), CoreError> {
    let admission = roster
        .admission_revision(&new)
        .ok_or_else(|| invalid("The replacement was not admitted."))?;
    if admission < 2
        || entries
            .get((admission - 2) as usize)
            .map(|entry| digest(entry))
            != Some(expected)
    {
        return Err(invalid("Replacement does not follow the approved roster."));
    }
    if workspace.replica_active() && workspace.store.remember_copy_removal(roster, entries, old_device, Some(new))? {
        return Err(retirement(workspace)?);
    }
    Ok(())
}

pub(super) fn retirement(workspace: &WorkspaceStore) -> Result<CoreError, CoreError> {
    let reason = if workspace.store.replica_removed()? { "Signed roster no longer admits this device" } else { "Writer replaced" };
    Ok(StoreError(reason.into(), StoreFailure::SyncReview).into())
}

fn replace_writer(
    workspace: &WorkspaceStore, credentials: Vec<u8>, review: SyncReplacementReview, platform: Arc<dyn SyncPlatform>,
) -> Result<Arc<SyncGroupAction>, CoreError> {
    let old = Credentials::read(credentials.clone())?;
    let replacement = SyncDeviceAction::restore_pairing_credential(review.candidate)?;
    let new = replacement.keys.candidate()?.id;
    let old_device = digest(&public_key(&old.signing));
    if review.old_device != old_device || review.new_device != new {
        return Err(invalid("Restored writer identities changed."));
    }
    let expected: Digest = sync_fixed(review.predecessor)?;
    let reset = review.reset.map(|r| CopyReset { revision: r.revision, edits: r.edits, pin_present: r.pin_present });
    let transport = ReplicaTransport(Platform(platform.clone()));
    let adapter = &transport;
    let client = Client::new(
        adapter,
        &old.origin,
        old.group,
        old.generation,
        replacement.keys.signing.clone(),
    )?;
    let now = client.time()?;
    let bootstrap_candidate = |now| client.replica_bootstrap(now, &old.operator);
    let already_committed = match bootstrap_candidate(now) {
        Ok(bootstrap) => Some(bootstrap),
        Err(StoreError(_, StoreFailure::Http(401 | 403, _))) => None,
        Err(error) => return Err(error.into()),
    };
    let bootstrap = if let Some(bootstrap) = already_committed {
        bootstrap
    } else {
        let current = restore_replica(credentials, platform, None, Some(workspace))?;
        if current.epoch.roster_tip() != expected {
            return Err(StoreError::stale_reset().into());
        }
        let proposal = Proposal::replace(&current.epoch, &current.secrets, &current.device.keys, &replacement.keys, None)?;
        let sent = workspace.store.submit_replica_replacement(&current.client(adapter)?, &current.epoch,
            &current.secrets.content, &old.content, &proposal, &replacement.keys.signing, reset);
        if sent == Err(StoreError::stale_reset()) {
            return Err(StoreError::stale_reset().into());
        }
        bootstrap_candidate(client.time()?).map_err(|error| sent.err().unwrap_or(error))?
    };
    let roster = Arc::new(Roster::verify(
        &bootstrap.revisions,
        old.group,
        old.generation,
        old.genesis,
    ).map_err(unverified)?);
    check_replacement(workspace, &roster, &bootstrap.revisions, old_device, new, expected)?;
    let handoff = bootstrap
        .handoff
        .ok_or_else(|| invalid("Replacement handoff is unavailable."))?;
    let payload =
        roster.open_handoff(bootstrap.epoch, &new, &replacement.keys.sealing, &handoff).map_err(unverified)?;
    let secrets = EpochSecrets {
        content: Zeroizing::new(payload[1]),
        recovery: Zeroizing::new(payload[0]),
    };
    let epoch = Arc::new(Epoch::from_roster(
        roster.clone(),
        bootstrap.epoch,
        &secrets.content,
    ).map_err(unverified)?);
    if epoch.roster_tip() != bootstrap.tip {
        return Err(invalid(
            "Invalid replacement history",
        ));
    }
    epoch
        .roster()
        .admission_hash(&new)
        .ok_or_else(|| invalid("Missing replacement revision."))?;
    let mut result = SyncGroupAction {
        download: Mutex::new(Some(Default::default())),
        epoch,
        secrets,
        device: replacement,
        origin: old.origin.clone(),
        operator: old.operator,
    };
    let clock = paced_clock(&client, u64::MAX, |_| Ok(()));
    let client = result.client(adapter)?.with_relay_clock(&clock);
    if reset.is_none() {
        workspace.store.remember_replacement(&result.epoch, &bootstrap.revisions, old_device, new)?;
    }
    workspace.store.install_replica_replacement(&client, &result.epoch, &result.secrets, old_device, &old.content, handoff, reset)?;
    workspace.store.with_replica(|r| {
        let installed = r.installed_epoch()?;
        if installed != result.epoch.epoch() {
            if installed > result.epoch.epoch() {
                return Err(StoreError::join_changed());
            }
            result.secrets = match r.pending_handoff(&result.device.keys.sealing, old.genesis)? {
                Some((epoch, keys)) if epoch == installed => keys,
                None if old.epoch == installed => EpochSecrets {
                    content: Zeroizing::new(old.content), recovery: Zeroizing::new(old.recovery),
                },
                _ => return Err(StoreError::join_changed()),
            };
            result.epoch = Arc::new(Epoch::from_roster(roster, installed, &result.secrets.content)?);
        }
        workspace.refresh_replica_workspace(r)
    })?;
    Ok(Arc::new(result))
}
