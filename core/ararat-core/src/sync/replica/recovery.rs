use super::*;
use crate::sync::{
    initial::{Choices, Preview},
    membership::{DeviceKeys, RecoveryOffer},
};
use std::path::Path;

pub struct RecoveryCandidate<'a> {
    pub(in crate::sync::replica) current: Creator<'a>,
    pub(in crate::sync::replica) epoch: Epoch,
    pub(in crate::sync::replica) entries: Vec<Vec<u8>>,
}

impl<'a> RecoveryCandidate<'a> {
    pub fn read(
        client: &'a Client<'a>,
        offer: &RecoveryOffer,
        keys: &DeviceKeys,
        operator: &Device,
        download: &mut JoinDownload,
    ) -> Result<Self> {
        let (epoch, entries) =
            client.replica_recovery_roster(offer, keys.candidate()?, operator, client.time()?)?;
        for retry in 0..3 {
            match Creator::read_current(
                client,
                &epoch,
                &offer.secrets.content,
                download,
                AdmissionTarget::current(&epoch),
                None,
                false,
                None,
            ) {
                Ok(current) => {
                    download.restart_pages();
                    return Ok(Self { current, epoch, entries });
                }
                Err(error) if error == StoreError::http(409) && retry < 2 => {
                    download.restart_pages()
                }
                Err(error) if error == StoreError::join_changed() => {
                    download.restart_pages();
                    return Err(error);
                }
                Err(error) => {
                    if !matches!(
                        error.1,
                        StoreFailure::Http(429, _)
                            | StoreFailure::TemporaryNetwork
                            | StoreFailure::JoinPending
                    ) {
                        *download = JoinDownload::default();
                    }
                    return Err(error);
                }
            }
        }
        unreachable!()
    }

    pub fn head_hash(&self) -> Digest {
        self.current.pin.hash()
    }

    pub fn epoch(&self) -> &Epoch {
        &self.epoch
    }

    pub fn preview(&self, backup: &Path, choices: &Choices) -> Result<Preview> {
        self.current.preview(backup, choices)
    }
}

impl crate::sync::membership::RecoveryAuthorization {
    pub fn check_conflict(
        &self, client: &Client<'_>, generation: Group, operator: &Device, previous: Option<Digest>,
    ) -> Result<()> {
        let now = client.time()?;
        let offer = client.lookup_at("v2", zeroize::Zeroizing::new(self.entropy), now)?;
        let changed = offer.authorization().scope() != self.scope();
        let bootstrap = match client.replica_bootstrap(now, operator) {
            Ok(reply) => reply,
            Err(StoreError(_, StoreFailure::Http(401 | 403, _))) if changed => return Err(StoreError::join_changed()),
            Err(StoreError(_, StoreFailure::Http(401 | 403, _))) if previous.is_none() => return Ok(()),
            Err(error) => return Err(error),
        };
        let epoch = offer.verify_roster(generation, &bootstrap.revisions)?;
        if bootstrap.tip != epoch.roster_tip() || bootstrap.epoch != epoch.epoch() {
            return Err(invalid("Recovery lookup and signed bootstrap disagree"));
        }
        let read = crypto::epoch_key(&offer.secrets.content, offer.group, epoch.epoch(), "relay");
        let page = start_page(|body| fetch(client, epoch.epoch(), &read, "page", body))?;
        let (head, _, _) = start_fields(&page, &epoch)?;
        if changed || previous.is_some_and(|hash| hash_value("manifest", head) != hash) {
            return Err(StoreError::join_changed());
        }
        Ok(())
    }
}

pub(super) fn verify_boundary(epoch: &Epoch, boundary: &Value) -> Result<()> {
    let [floor, signed] = tuple(boundary)?;
    let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
    let [version, generation, group, number, revision, hash] = tuple(&fields[0])?;
    let roster = epoch.roster().revision(natural(revision)?)?;
    let signer = fixed::<32>(&fields[6])?;
    let member = roster
        .members
        .get(&signer)
        .ok_or_else(|| invalid("Unknown boundary signer"))?;
    let manifest = Manifest::from_signed(&member.sign, &encode(signed))?;
    if manifest.revision != natural(floor)?
        || number != &uint(roster.epoch)
        || version != &uint(2)
        || fixed::<16>(generation)? != epoch.generation()
        || fixed::<16>(group)? != epoch.group()
        || fixed::<32>(hash)? != roster.hash
    {
        return Err(invalid("Invalid recovery boundary"));
    }
    Ok(())
}
