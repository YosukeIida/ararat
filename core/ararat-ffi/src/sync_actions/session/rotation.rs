use super::*;
use ararat_core::sync::{
    crypto::digest,
    membership::{Proposal, RecoveryAuthorization},
    pins::PinStorage,
    wire::{CHUNK_LIMIT, Digest},
};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
};

pub(crate) fn paced_clock<'a>(
    platform: &'a Platform,
    client: &'a Client<'_>,
    renew_after: u64,
    renew: impl Fn(u64) -> SyncResult<()> + 'a,
) -> impl Fn() -> SyncResult<u64> + 'a {
    paced_clock_with_burst(platform, client, renew_after, renew, 12)
}

pub(crate) fn paced_clock_with_burst<'a>(
    platform: &'a Platform,
    client: &'a Client<'_>,
    renew_after: u64,
    renew: impl Fn(u64) -> SyncResult<()> + 'a,
    burst: u64,
) -> impl Fn() -> SyncResult<u64> + 'a {
    use ararat_core::{storage::StoreError, sync::clock::Sample};
    use std::{
        cell::{Cell, RefCell},
        time::Instant,
    };
    let sample = RefCell::new(None::<Sample>);
    let requests = Cell::new(0_u64);
    let last = Cell::new(Instant::now());
    let renewal = Cell::new(None::<u64>);
    move || {
        if requests.get() >= burst {
            #[cfg(test)]
            crate::sync_actions::cycle_test::advance(3000);
            #[cfg(not(test))]
            std::thread::sleep(
                std::time::Duration::from_secs(3).saturating_sub(last.get().elapsed()),
            );
        }
        let reading = platform
            .clock()
            .ok_or_else(|| StoreError::new("Continuous clock unavailable.".into()))?;
        let known = sample
            .borrow()
            .as_ref()
            .and_then(|sample| sample.now(&reading));
        let millis = match known {
            Some(millis) => millis,
            None => {
                let millis = client
                    .time()?
                    .checked_mul(1000)
                    .ok_or_else(|| StoreError::new("Relay time overflow.".into()))?;
                sample.replace(Some(Sample {
                    reading,
                    relay_millis: millis,
                }));
                millis
            }
        };
        let seconds = millis / 1000;
        if renewal.get().is_some_and(|due| seconds >= due) {
            renew(seconds)?;
            renewal.set(Some(seconds.saturating_add(renew_after)));
        } else if renewal.get().is_none() {
            renewal.set(Some(seconds.saturating_add(renew_after)));
        }
        requests.set(requests.get().saturating_add(1));
        last.set(Instant::now());
        Ok(seconds)
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct RotationJob {
    writer: Vec<u8>,
    recovery: Option<RecoveryAuthorization>,
    lease: Lease,
    renew_after: u64,
    body_hash: Digest,
    predecessor: Digest,
    expected: Digest,
    revision: u64,
    cursor: usize,
    chunks: usize,
}

impl Drop for RotationJob {
    fn drop(&mut self) {
        self.writer.zeroize();
    }
}

#[derive(uniffi::Enum)]
pub enum SyncRotationStep {
    Progress { job: Vec<u8>, sent: u32, total: u32 },
    Finished { credentials: Vec<u8> },
    Expired,
}

fn write_once(directory: &std::path::Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(directory.join(name))?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn read_bounded(
    directory: &std::path::Path,
    name: &str,
    limit: usize,
) -> Result<Vec<u8>, CoreError> {
    let file = fs::File::open(directory.join(name)).map_err(|err| invalid(&err.to_string()))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| invalid(&err.to_string()))?;
    if bytes.len() > limit {
        return Err(invalid("Saved rotation object exceeds its limit."));
    }
    Ok(bytes)
}

impl SyncGroupAction {
    fn save_rotation(
        &self,
        client: &Client<'_>,
        lease: Lease,
        proposal: Proposal,
        recovery: Option<RecoveryAuthorization>,
        directory: &std::path::Path,
    ) -> Result<Vec<u8>, CoreError> {
        let rotation = proposal
            .rotation
            .as_ref()
            .ok_or_else(|| invalid("Missing rotation snapshot."))?;
        let body = wire::encode(&proposal.value());
        let now = client.time()?;
        let job = RotationJob {
            writer: self.credential_bytes()?,
            recovery,
            lease,
            renew_after: now,
            body_hash: digest(&body),
            predecessor: self.epoch.roster_tip(),
            expected: digest(&proposal.roster),
            revision: self.epoch.revision() + 1,
            cursor: 0,
            chunks: rotation.snapshot.chunks.len(),
        };
        let saved = (|| {
            fs::DirBuilder::new().mode(0o700).create(directory)?;
            for (index, chunk) in rotation.snapshot.chunks.iter().enumerate() {
                write_once(directory, &index.to_string(), chunk)?;
            }
            write_once(directory, "commit", &body)?;
            fs::File::open(directory)?.sync_all()?;
            fs::File::open(directory.parent().ok_or(std::io::ErrorKind::InvalidInput)?)?.sync_all()
        })();
        if let Err(error) = saved {
            let _ = client.release_rotation(job.lease.id, job.recovery.as_ref(), now);
            return Err(invalid(&error.to_string()));
        }
        serde_json::to_vec(&job).map_err(|_| invalid("Could not save rotation credentials."))
    }
}

#[uniffi::export]
impl SyncGroupAction {
    pub fn begin_rotation_upload(
        &self,
        workspace: Arc<WorkspaceStore>,
        lost: Vec<Vec<u8>>,
        keep: Vec<Vec<u8>>,
        directory: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<u8>, CoreError> {
        let adapter = Platform(platform);
        let (lease, proposal) = self.prepare_device_rotation(&workspace, lost, keep, &adapter)?;
        self.save_rotation(
            &self.client(&adapter)?,
            lease,
            proposal,
            None,
            &PathBuf::from(directory),
        )
    }
}

#[uniffi::export]
impl SyncRecoveryAction {
    pub fn begin_recovery_upload(
        &self,
        workspace: Arc<WorkspaceStore>,
        selection: super::super::SyncRecoverySelection,
        directory: String,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Vec<u8>, CoreError> {
        let adapter = Platform(platform);
        let client = self.group.client(&adapter)?;
        let (lease, proposal) = self.prepare_rotation(&workspace, selection, &client, &adapter)?;
        self.group.save_rotation(
            &client,
            lease,
            proposal,
            Some(self.offer.authorization()),
            &PathBuf::from(directory),
        )
    }
}

impl RotationJob {
    fn committed(
        &self,
        client: &Client<'_>,
        credentials: &Credentials,
        seconds: u64,
        platform: Arc<dyn SyncPlatform>,
    ) -> Result<Option<SyncRotationStep>, CoreError> {
        let result = client.bootstrap(seconds, &credentials.operator);
        let bootstrap = match result {
            Ok(bootstrap) => bootstrap,
            Err(error) if self.recovery.is_some() && error.0 == "Relay returned HTTP 401" => {
                return Ok(None);
            }
            Err(error) => return Err(error.into()),
        };
        Roster::verify(
            &bootstrap.revisions,
            credentials.group,
            credentials.generation,
            credentials.genesis,
        )?;
        if bootstrap
            .revisions
            .get(self.revision as usize - 1)
            .is_some_and(|entry| digest(entry) == self.expected)
            && bootstrap
                .revisions
                .get(self.revision as usize - 2)
                .is_some_and(|entry| digest(entry) == self.predecessor)
        {
            let group = restore_sync_group(self.writer.clone(), platform)?;
            return Ok(Some(SyncRotationStep::Finished {
                credentials: group.credential_bytes()?,
            }));
        }
        if bootstrap.tip != self.predecessor {
            return Ok(Some(SyncRotationStep::Expired));
        }
        Ok(None)
    }
}

#[uniffi::export]
pub fn advance_sync_rotation(
    bytes: Vec<u8>,
    directory: String,
    platform: Arc<dyn SyncPlatform>,
) -> Result<SyncRotationStep, CoreError> {
    let mut job: RotationJob = serde_json::from_slice(&Zeroizing::new(bytes))
        .map_err(|_| invalid("Invalid saved rotation."))?;
    if !(1..=900).contains(&job.chunks) || job.cursor > job.chunks || job.revision < 2 {
        return Err(invalid("Invalid saved rotation position."));
    }
    let writer = Credentials::read(job.writer.clone())?;
    let device = DeviceKeys {
        signing: Zeroizing::new(writer.signing),
        sealing: Zeroizing::new(writer.sealing),
    };
    let adapter = Platform(platform.clone());
    let client = Client::new(
        &adapter,
        &writer.origin,
        writer.group,
        writer.generation,
        device.signing.clone(),
    )?;
    let now = client.time()?;
    if (job.cursor == job.chunks || now >= job.renew_after)
        && let Some(done) = job.committed(&client, &writer, now, platform.clone())?
    {
        return Ok(done);
    }
    if now >= job.renew_after {
        let renewal = client.renew_rotation(
            job.lease.id,
            device.candidate()?,
            job.recovery.as_ref(),
            now,
        );
        if let Err(error) = renewal {
            if now >= job.lease.expires
                && matches!(
                    error.0.as_str(),
                    "Relay returned HTTP 401" | "Relay returned HTTP 409"
                )
            {
                if job.cursor < job.chunks || job.recovery.is_none() {
                    return Ok(SyncRotationStep::Expired);
                }
                let phrase = EpochSecrets {
                    content: Zeroizing::new(writer.content),
                    recovery: Zeroizing::new(writer.recovery),
                }
                .phrase()?;
                let old = client.lookup_recovery(&phrase, now)?;
                if old.tip == job.predecessor {
                    client.begin_recovery(&old, device.candidate()?, &writer.operator, now)?;
                    return Ok(SyncRotationStep::Expired);
                }
            }
            return Err(error.into());
        }
        job.renew_after = now.saturating_add(180);
        job.lease.expires = now.saturating_add(1800);
    }
    let directory = PathBuf::from(directory);
    if job.cursor < job.chunks {
        let chunk = read_bounded(&directory, &job.cursor.to_string(), CHUNK_LIMIT + 512)?;
        client.put_rotation_chunk(job.lease.id, job.cursor, chunk, job.recovery.as_ref(), now)?;
        job.cursor += 1;
    } else {
        let body = read_bounded(&directory, "commit", 256 * 1024)?;
        if digest(&body) != job.body_hash {
            return Err(invalid("Saved rotation commit changed."));
        }
        let sent =
            client.commit_rotation(body, job.expected, job.revision, job.recovery.as_ref(), now);
        if let Some(done) = job.committed(&client, &writer, client.time()?, platform)? {
            return Ok(done);
        }
        sent?;
        return Err(invalid(
            "Rotation storage receipt is awaiting independent verification.",
        ));
    }
    Ok(SyncRotationStep::Progress {
        job: serde_json::to_vec(&job).map_err(|_| invalid("Could not save rotation cursor."))?,
        sent: job.cursor as u32,
        total: job.chunks as u32,
    })
}
