use super::*;
use ararat_core::sync::{
    membership::RecoverySelection,
    replica::{RotationStatus, RotationStep},
};

#[derive(uniffi::Record)]
pub struct SyncReplicaRotationReview {
    pub predecessor: Vec<u8>,
    pub lost: Vec<Vec<u8>>,
    pub candidates: Vec<Vec<u8>>,
}

#[derive(uniffi::Enum)]
pub enum SyncReplicaRotation {
    Idle,
    Pending { lost: Vec<Vec<u8>> },
    Installing,
    Unseen { hash: Vec<u8> },
    Review,
}

fn status(replica: &Replica<'_>, keys: &DeviceKeys) -> SyncResult<SyncReplicaRotation> {
    Ok(match replica.rotation_status(keys)? {
        None => SyncReplicaRotation::Idle,
        Some(RotationStatus::Pending(ids)) => SyncReplicaRotation::Pending {
            lost: ids.into_iter().map(|id| id.to_vec()).collect(),
        },
        Some(RotationStatus::Committed(_) | RotationStatus::Superseded(_)) => SyncReplicaRotation::Installing,
        Some(RotationStatus::Unseen(hash)) => SyncReplicaRotation::Unseen { hash: hash.to_vec() },
    })
}

impl Credentials {
    pub(super) fn device_keys(&self) -> DeviceKeys {
        DeviceKeys { signing: Zeroizing::new(self.signing), sealing: Zeroizing::new(self.sealing) }
    }
}

#[uniffi::export]
pub fn sync_saved_phrase(bytes: Vec<u8>) -> Result<String, CoreError> {
    let saved = Credentials::read(bytes)?;
    let secrets = EpochSecrets { content: Zeroizing::new(saved.content), recovery: Zeroizing::new(saved.recovery) };
    Ok(secrets.phrase()?.to_string())
}

#[uniffi::export]
impl WorkspaceStore {
    pub fn review_replica_rotation(
        &self, bytes: Vec<u8>, lost: Vec<Vec<u8>>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRotationReview, CoreError> {
        let group = restore_replica_group(bytes, platform)?;
        let candidates = group.removal_candidates(lost.clone())?;
        Ok(SyncReplicaRotationReview {
            predecessor: group.epoch.roster_tip().to_vec(), lost, candidates,
        })
    }

    pub fn prepare_replica_rotation(
        &self, bytes: Vec<u8>, review: SyncReplicaRotationReview, keep: Vec<Vec<u8>>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<(), CoreError> {
        let group = restore_replica_group(bytes, platform.clone())?;
        if group.epoch.roster_tip().as_slice() != review.predecessor {
            return Err(invalid("The roster changed. Review the devices again."));
        }
        let lost = device_ids(review.lost)?;
        let keep = device_ids(keep)?;
        let candidates = device_ids(review.candidates)?;
        let adapter = ReplicaTransport(Platform(platform));
        let client = group.client(&adapter)?;
        Ok(self.store.with_replica(|r| r.prepare_rotation(&client, &group.epoch, &group.secrets.content,
            RecoverySelection { lost: &lost, keep: &keep }, &candidates))?)
    }

    pub fn can_cancel_replica_rotation(&self, bytes: Vec<u8>) -> Result<bool, CoreError> {
        let keys = Credentials::read(bytes)?.device_keys();
        Ok(self.store.with_replica(|r| r.can_cancel_rotation(&keys))?)
    }

    pub fn replica_rotation_status(&self, bytes: Vec<u8>) -> Result<SyncReplicaRotation, CoreError> {
        let keys = Credentials::read(bytes)?.device_keys();
        Ok(self.store.with_replica(|r| status(r, &keys))?)
    }

    pub fn advance_replica_rotation(
        &self, bytes: Vec<u8>, cancel: bool, platform: Arc<dyn SyncPlatform>,
    ) -> Result<SyncReplicaRotation, CoreError> {
        let saved = Credentials::read(bytes)?;
        let keys = saved.device_keys();
        let adapter = ReplicaTransport(Platform(platform));
        let client = Client::new(&adapter, &saved.origin, saved.group, saved.generation, keys.signing.clone())?;
        let bootstrap = client.replica_bootstrap(client.time()?, &saved.operator)?;
        let roster = Roster::verify(&bootstrap.revisions, saved.group, saved.generation, saved.genesis)?;
        let reload = |install: &mut dyn FnMut() -> SyncResult<()>| self.reload_after(install);
        self.store.with_reloading_replica(&reload, |r| {
            if r.confirm_replacement(&roster)? {
                return Err(StoreError("Writer replaced".into(), StoreFailure::SyncReview));
            }
            if r.confirm_removal(&roster)? {
                return Err(StoreError("Signed roster no longer admits this device".into(), StoreFailure::SyncReview));
            }
            let epoch = Epoch::from_roster(Arc::new(roster), saved.epoch, &saved.content)?;
            if bootstrap.epoch > saved.epoch {
                return Ok(SyncReplicaRotation::Installing);
            }
            if bootstrap.epoch != saved.epoch || epoch.roster_tip() != bootstrap.tip
                || epoch.revision() != bootstrap.revisions.len() as u64
            {
                return Err(StoreError::new("Bootstrap does not match the signed roster.".into()));
            }
            if !matches!(r.rotation_status(&keys)?, Some(RotationStatus::Pending(_))) {
                return status(r, &keys);
            }
            let step = r.advance_rotation(&client, &keys, &epoch, &saved.content, &saved.operator, client.time()?, cancel);
            self.reload_after(&mut || Ok(()))?;
            Ok(match step? {
                RotationStep::Review => SyncReplicaRotation::Review,
                _ => status(r, &keys)?,
            })
        }).map_err(CoreError::rotation)
    }

    pub fn replica_phrase(
        &self, bytes: Vec<u8>, notice: Option<Vec<u8>>, platform: Arc<dyn SyncPlatform>,
    ) -> Result<String, CoreError> {
        let group = restore_replica_group(bytes, platform)?;
        let hash = notice.map(sync_fixed).transpose()?;
        self.store.with_replica(|r| r.check_rotation_phrase(&group.device.keys, &group.epoch, &group.secrets, hash))?;
        group.recovery_phrase()
    }

    pub fn replica_phrase_seen(&self, hash: Vec<u8>) -> Result<(), CoreError> {
        let hash = sync_fixed(hash)?;
        Ok(self.store.with_replica(|r| r.rotation_phrase_seen(hash))?)
    }
}
