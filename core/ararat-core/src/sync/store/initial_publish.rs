use std::{path::PathBuf, sync::Arc};

use super::*;
use crate::sync::{
    initial::{self, Choices, Preview},
    transport::Lease,
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum InitialRole {
    Creator,
    Joiner,
}

pub struct Publication {
    pub role: InitialRole,
    pub lease: Lease,
    pub approval: Digest,
    pub choices: Choices,
    pub backup: PathBuf,
    pub device: Device,
}

pub enum PublicationStep {
    Append(Box<Sealed>),
    AwaitingRenewal,
    NeedsApproval(Box<Preview>),
    Installed(Box<Workspace>),
}

#[derive(Serialize, Deserialize)]
struct Publish {
    preview: Preview,
    role: InitialRole,
    lease: Group,
    cursor: usize,
    guard: Option<Group>,
    sealed: Option<Vec<u8>>,
    expected: Vec<(Key, Vec<u8>)>,
    backup: PathBuf,
}

impl Publish {
    fn read(tx: &Connection) -> Result<Option<Self>> {
        let body: Option<Vec<u8>> = tx
            .query_row("SELECT body FROM sync_initial_publish", [], |row| {
                row.get(0)
            })
            .optional()?;
        body.map(|bytes| serde_json::from_slice(&bytes).map_err(Into::into))
            .transpose()
    }

    fn save(&self, tx: &Transaction<'_>) -> Result<()> {
        tx.execute(
            "INSERT OR REPLACE INTO sync_initial_publish VALUES (1, ?1)",
            [serde_json::to_vec(self)?],
        )?;
        Ok(())
    }

    fn discard_review(&self) -> Result<()> {
        match std::fs::remove_file(self.backup.with_added_extension("review")) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(invalid("Could not remove saved answers. Check the backup folder permissions and try again.")),
        }
    }

    fn operations(&self) -> Vec<wire::Operation> {
        self.preview
            .batches
            .get(self.cursor)
            .cloned()
            .unwrap_or_else(|| {
                if self.role == InitialRole::Creator {
                    vec![wire::Operation {
                        key: Key::v1("initial_ready", "workspace"),
                        verb: Verb::Create,
                        body: Some(b"true".to_vec()),
                    }]
                } else {
                    Vec::new()
                }
            })
    }
}

fn held_edits(db: &Connection) -> Result<Vec<Edit>> {
    let mut query = db.prepare_cached("SELECT intent FROM sync_outbox WHERE status = 'blocked'")?;
    let mut held = Vec::new();
    for raw in query.query_map([], |row| row.get::<_, Vec<u8>>(0))? {
        held.extend(serde_json::from_slice::<Vec<Edit>>(&raw?)?);
    }
    Ok(held)
}

fn held_keys(db: &Connection) -> Result<initial::HeldKeys> {
    Ok(initial::HeldKeys {
        blocked: held_edits(db)?.into_iter().map(|edit| edit.key).collect(),
        review: review::keys(db)?,
    })
}

pub(in crate::sync) fn read_backup(path: &std::path::Path) -> Result<Workspace> {
    let read = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    storage::load(&read)
}

fn follows_lease(lease: &Lease, staged: &Staged) -> bool {
    lease.checkpoint == staged.checkpoint && staged.matches_lease(lease)
}

fn check_initial_stage(epoch: &Epoch, staged: &Staged, device: Device) -> Result<()> {
    if staged.pins.group != epoch.group()
        || staged.pins.epoch != epoch.epoch()
        || staged.pins.device != device
        || staged.roster != epoch.roster_tip()
        || staged.confirmed_recovery
    {
        return Err(invalid(
            "Initial publication requires a verified cut in the admitted incarnation",
        ));
    }
    epoch.latest_key(&device)?;
    Ok(())
}

impl Store {
    pub fn sync_restored_device(&self) -> Result<Option<Device>> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            let Some(scope) = Scope::read(tx)? else { return Ok(None); };
            let platform = platform.as_deref().ok_or_else(|| invalid("Independent sync pins are unavailable"))?;
            let independent = platform.read()?;
            let restored = is_fenced(tx)? || independent.is_none() || independent != Pins::mirror(tx)?;
            if !restored { return Ok(None); }
            let pinned = independent.as_deref().map(Pins::decode).transpose()?;
            if pinned.as_ref().is_some_and(|pins| pins.group != scope.group) {
                return Err(invalid("The restored copy belongs to a different independently pinned group"));
            }
            Ok(Some(pinned.map_or(scope.device, |pins| pins.device)))
        })
    }

    fn removed(tx: &Connection) -> Result<bool> {
        Ok(is_fenced(tx)? && tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_removed)", [], |r| r.get(0))?)
    }

    pub fn sync_removed(&self) -> Result<bool> {
        self.sync_transaction(|tx| Self::removed(tx))
    }

    fn can_reset(tx: &Connection, pins: Option<&[u8]>, scope: Option<Scope>) -> Result<bool> {
        let mirror = Pins::mirror(tx)?;
        let eligible = match scope {
            None => mirror.is_none() && !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_outbox) OR EXISTS(SELECT 1 FROM sync_checkpoint_release)",
                [], |r| r.get::<_, bool>(0))?,
            Some(scope) => {
                let Some(pins) = pins else { return Ok(false) };
                let anchor = Pins::decode(pins)?;
                Self::removed(tx)? && mirror.as_deref() == Some(pins)
                    && scope.group == anchor.group && scope.device == anchor.device
            }
        };
        Ok(eligible && Publish::read(tx)?.is_none()
            && !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_initial_edit) OR EXISTS(SELECT 1 FROM sync_reset)",
                [], |r| r.get::<_, bool>(0))?)
    }

    pub fn sync_reset_allowed(
        &self, roster: &Roster, tip: Digest, epoch: u64, old: Device, replacement: Option<(Device, &Staged)>,
    ) -> Result<bool> {
        let Some(raw) = self.pins.as_ref().ok_or_else(|| invalid("Missing independent pins"))?.read()? else { return Ok(false); };
        let pins = Pins::decode(&raw)?;
        let removal = replacement.is_none();
        let generation = roster.generation;
        let genesis = roster.revisions[0].hash;
        if !self.sync_transaction(move |tx| {
            let scope = Scope::read(tx)?;
            if let Some(scope) = &scope {
                if !removal || scope.generation != generation || scope.genesis != genesis { return Ok(false); }
            }
            Self::can_reset(tx, Some(&raw), scope)
        })? { return Ok(false); }
        let pinned = roster.revision(pins.roster_revision)?;
        let latest = roster.tip();
        if pins.group != roster.group || pins.device != old || pinned.hash != pins.roster_hash
            || pinned.epoch != pins.epoch || pinned.base != pins.base || !pinned.members.contains_key(&old)
            || latest.hash != tip || latest.epoch != epoch || latest.members.contains_key(&old)
        {
            return Ok(false);
        }
        let Some((new, staged)) = replacement else {
            return Ok(roster.revisions.windows(2).rev()
                .find(|r| r[0].members.contains_key(&old))
                .is_some_and(|r| r[1].replacement.is_none()));
        };
        Ok(old == crypto::digest(&roster.genesis_key)
            && roster.permits_reenrollment(old, new, tip)
            && latest.replacement == Some((old, staged.state.head(&old)))
            && !roster.revisions.iter().any(|r| r.recovery.is_some())
            && staged.roster == tip && staged.pins == pins
            && !staged.state.winners().contains_key(&Key::v1("initial_ready", "workspace")))
    }

    pub fn begin_sync_reset(&self, pins: Vec<u8>, manifest: Vec<u8>) -> Result<()> {
        self.begin_reset(Some(pins), manifest)
    }

    pub fn begin_candidate_reset(&self, manifest: Vec<u8>) -> Result<()> {
        self.begin_reset(None, manifest)
    }

    fn begin_reset(&self, pins: Option<Vec<u8>>, manifest: Vec<u8>) -> Result<()> {
        let platform = self.pins.clone().ok_or_else(|| invalid("Missing independent pins"))?;
        self.sync_transaction(move |tx| {
            if !Self::can_reset(tx, pins.as_deref(), Scope::read(tx)?)? || platform.read()? != pins || manifest.is_empty() {
                return Err(invalid("The restored workspace changed."));
            }
            tx.execute("INSERT INTO sync_reset VALUES (1, ?1)", [manifest])?;
            tx.execute_batch(storage::CLEAR_SYNC)?;
            tx.execute("DELETE FROM legacy_sync_cleanup", [])?;
            Ok(())
        })?;
        self.sync_active.store(false, Ordering::Release);
        Ok(())
    }

    pub fn pending_sync_reset(&self) -> Result<Option<Vec<u8>>> {
        self.sync_transaction(|tx| Ok(tx.query_row("SELECT manifest FROM sync_reset", [], |r| r.get(0)).optional()?))
    }

    pub fn finish_sync_reset(&self, manifest: Vec<u8>) -> Result<()> {
        self.sync_transaction(move |tx| {
            if tx.execute("DELETE FROM sync_reset WHERE manifest = ?1", [manifest])? != 1 {
                return Err(invalid("The pending sync reset changed."));
            }
            Ok(())
        })
    }

    fn pins_without_installation(&self) -> Result<Option<Pins>> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            if Scope::read(tx)?.is_some() || Publish::read(tx)?.is_some() || Pins::mirror(tx)?.is_some() {
                return Ok(None);
            }
            let Some(platform) = platform else { return Ok(None); };
            platform.read()?.as_deref().map(Pins::decode).transpose()
        })
    }

    pub fn sync_replacement_device(&self) -> Result<Option<Device>> {
        if self.sync_enabled() {
            return self.sync_restored_device();
        }
        Ok(self.pins_without_installation()?.map(|pins| pins.device))
    }

    pub fn sync_check_restored_group(&self, epoch: &Epoch) -> Result<Device> {
        let group = epoch.group();
        let generation = epoch.generation();
        let genesis = epoch.genesis_hash();
        if !self.sync_enabled() {
            let pins = self.pins_without_installation()?.ok_or_else(|| invalid("Missing restored writer"))?;
            if pins.group != group || epoch.roster_revision(&pins.roster_hash) != Some(pins.roster_revision) {
                return Err(invalid("Recovery belongs to a different restored workspace"));
            }
            return Ok(pins.device);
        }
        let device = self.sync_restored_device()?.ok_or_else(|| invalid("Re-enrollment requires a fenced writer"))?;
        self.sync_transaction(move |tx| {
            let old = Scope::read(tx)?.ok_or_else(|| invalid("Missing restored writer"))?;
            if old.group != group || old.generation != generation || old.genesis != genesis {
                return Err(invalid("Recovery belongs to a different restored workspace"));
            }
            Ok(device)
        })
    }

    pub fn sync_reenrollment_cut(
        &self, epoch: &Epoch, mut staged: Staged, device: Device, approval: Digest,
    ) -> Result<Staged> {
        let old = self.sync_check_restored_group(epoch)?;
        if !epoch.roster().permits_reenrollment(old, device, approval) {
            return Err(invalid("Signed membership does not replace the confirmed writer"));
        }
        staged.pins = Pins {
            group: epoch.group(), epoch: epoch.epoch(), roster_revision: epoch.revision(),
            roster_hash: epoch.roster_tip(), base: epoch.base(), heads: staged.state.heads(),
            device, generation: staged.pins.generation,
        };
        staged.confirmed_recovery = false;
        Ok(staged)
    }

    pub(super) fn sync_initial_needs_cut(&self, lease: Group, staged: &Staged) -> Result<bool> {
        let prior = self.sync_transaction(move |tx| {
            let Some(mut progress) = Publish::read(tx)? else { return Ok(None); };
            if progress.lease != lease {
                progress.lease = lease;
                progress.save(tx)?;
            }
            Ok(progress.sealed.filter(|_| progress.guard.is_some_and(|id| id != lease)))
        })?;
        let Some(raw) = prior else { return Ok(false); };
        let attempt = Sealed::stored(raw)?;
        let Coordinate::Log(seq) = attempt.header.coordinate else {
            return Err(invalid("Invalid initial publication coordinate"));
        };
        Ok(attempt.header.checkpoint == Some(staged.checkpoint)
            && staged.state.head(&attempt.header.device).is_none_or(|head| head.dot.seq < seq))
    }

    pub(in crate::sync) fn unconfirmed_digest(tx: &Connection) -> Result<Option<Digest>> {
        let sealed = tx.query_row(
            "SELECT blob FROM sync_outbox WHERE blob IS NOT NULL ORDER BY ordinal LIMIT 1",
            [], |r| r.get::<_, Vec<u8>>(0),
        ).optional()?;
        if let Some(blob) = sealed {
            return Ok(Some(crypto::digest(&blob)));
        }
        Ok(Publish::read(tx)?.and_then(|p| p.sealed).map(|raw| crypto::digest(&raw)))
    }

    pub fn sync_initial_lease(&self) -> Result<Option<Group>> {
        self.sync_transaction(|tx| Ok(Publish::read(tx)?.map(|pending| pending.lease)))
    }

    pub fn sync_initial_preview(
        &self,
        epoch: &Epoch,
        staged: &Staged,
        backup: &std::path::Path,
        choices: &Choices,
    ) -> Result<Preview> {
        if self.is_private() {
            return Err(invalid("Private workspaces cannot contribute to sync"));
        }
        check_initial_stage(epoch, staged, staged.pins.device)?;
        let (pending, held) = self.sync_transaction(|tx| Ok((Publish::read(tx)?, held_keys(tx)?)))?;
        initial::preview_with_mapping(
            epoch.group(),
            &read_backup(backup)?,
            &staged.state,
            choices,
            pending.as_ref().map(|p| &p.preview),
            &held,
        )
    }

    pub fn sync_initial_backup_matches(&self, backup: PathBuf) -> Result<bool> {
        let baseline = initial::review_version(&records::project(&read_backup(&backup)?)?, None)?;
        self.sync_transaction(move |tx| {
            Ok(initial::review_version(&records::project(&storage::load(tx)?)?, None)? == baseline)
        })
    }

    pub fn sync_begin_initial(
        &self,
        epoch: Arc<Epoch>,
        staged: Staged,
        request: Publication,
        now: u64,
    ) -> Result<()> {
        self.begin_publication(epoch, staged, request, None, now)
    }

    pub fn sync_begin_reenrollment(
        &self, epoch: Arc<Epoch>, staged: Staged, request: Publication, proof: Digest, now: u64,
    ) -> Result<()> {
        let prior = self.independent_pins()?;
        if prior.as_ref().is_some_and(|pins| pins != &staged.pins) {
            return Err(invalid("Independent pins changed during re-enrollment"));
        }
        let staged = self.sync_reenrollment_cut(&epoch, staged, request.device, proof)?;
        self.begin_publication(epoch, staged, request, Some((proof, prior)), now)
    }

    fn begin_publication(
        &self, epoch: Arc<Epoch>, staged: Staged, request: Publication,
        reenrollment: Option<(Digest, Option<Pins>)>, now: u64,
    ) -> Result<()> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        let replacing = reenrollment.is_some();
        self.sync_transaction(move |tx| {
            let Publication {
                role,
                lease,
                approval,
                choices,
                backup,
                device,
            } = request;
            let existing = Scope::read(tx)?;
            if (existing.is_some() && !replacing) || Publish::read(tx)?.is_some() {
                return Err(invalid(
                    "The workspace already has a sync installation or publication",
                ));
            }
            check_initial_stage(&epoch, &staged, device)?;
            if lease.expires <= now / 1000 || !follows_lease(&lease, &staged) {
                return Err(invalid("The frozen lease differs from the verified target"));
            }
            let original = read_backup(&backup)?;
            let local = storage::load(tx)?;
            let changed = || invalid("The local or remote inputs need a new preview approval");
            if initial::review_version(&records::project(&original)?, Some(&original))?
                != initial::review_version(&records::project(&local)?, Some(&local))?
            {
                return Err(changed());
            }
            let preview = initial::preview_with_mapping(epoch.group(), &local, &staged.state, &choices, None, &held_keys(tx)?)?;
            if !preview.ready() || preview.approved_content != approval {
                return Err(changed());
            }
            let ready = staged
                .state
                .winners()
                .get(&Key::v1("initial_ready", "workspace"))
                .is_some_and(|entry| entry.operation.body.as_deref() == Some(b"true"));
            if (role == InitialRole::Joiner && !ready)
                || (role == InitialRole::Creator
                    && (ready || !epoch.can_mark_initial_ready(device)))
            {
                return Err(invalid(
                    "The verified group is not ready for this initial publication role",
                ));
            }
            let prior = platform.read()?;
            let mut pins = if let Some((proof, expected)) = reenrollment {
                let pinned = prior.as_deref().map(Pins::decode).transpose()?;
                let mirror = Pins::mirror(tx)?;
                let replaced = match &existing {
                    Some(old) if old.group == epoch.group() && old.generation == epoch.generation()
                        && old.genesis == epoch.genesis_hash() => pinned.as_ref().map_or(old.device, |pins| pins.device),
                    None if mirror.is_none() => pinned.as_ref().ok_or_else(|| invalid("Missing restored writer"))?.device,
                    _ => return Err(invalid("Restored workspace changed")),
                };
                if pinned != expected
                    || pinned.as_ref().is_some_and(|pins| pins.group != epoch.group())
                    || (!is_fenced(tx)? && prior.is_some() && prior == mirror)
                    || !epoch.roster().permits_reenrollment(replaced, device, proof)
                {
                    return Err(invalid("Restored writer or independent anchor changed"));
                }
                tx.execute_batch(
                    "DELETE FROM sync_configuration; DELETE FROM sync_outbox WHERE status NOT IN ('blocked','review'); DELETE FROM sync_log; DELETE FROM sync_retired_checkpoint; DELETE FROM sync_download; DELETE FROM sync_resume;
                     DELETE FROM sync_checkpoint_release; DELETE FROM sync_checkpoint_retry; DELETE FROM sync_checkpoint_progress; DELETE FROM sync_checkpoint_upload; DELETE FROM sync_frontier; DELETE FROM sync_log_context; DELETE FROM sync_log_validation; DELETE FROM sync_fence; DELETE FROM sync_time;
                     DELETE FROM sync_clear; DELETE FROM sync_clear_cursor; DELETE FROM sync_selected;
                     DELETE FROM sync_local_key;",
                )?;
                staged.pins
            } else if prior.is_some() {
                let reserved = Pins::check(tx, Some(platform.as_ref()))?;
                if staged.pins != reserved || reserved.device != device {
                    return Err(invalid(
                        "This workspace already has independent pins for a different writer",
                    ));
                }
                reserved
            } else {
                staged.pins
            };
            pins.heads = staged.state.heads();
            let progress = Publish {
                expected: preview.remote.clone(),
                preview,
                role,
                lease: lease.id,
                cursor: 0,
                guard: None,
                sealed: None,
                backup,
            };
            progress.save(tx)?;
            pins.replace(tx, platform.as_ref(), prior.as_deref())?;
            Ok(())
        })?;
        if replacing { self.sync_active.store(false, Ordering::Release); }
        Ok(())
    }

    pub fn sync_initial_step(
        &self,
        epoch: Arc<Epoch>,
        staged: Staged,
        lease: Lease,
        signing: zeroize::Zeroizing<[u8; 32]>,
        now: u64,
    ) -> Result<PublicationStep> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        let result = self.sync_transaction(move |tx| {
            let mut progress =
                Publish::read(tx)?.ok_or_else(|| invalid("Initial publication has not begun"))?;
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            let device = crypto::digest(&crypto::public_key(&signing));
            check_initial_stage(&epoch, &staged, device)?;
            if Scope::read(tx)?.is_some() || pins != staged.pins {
                return Err(invalid(
                    "Initial publication writer no longer matches its pins",
                ));
            }
            let mut reconciled = false;
            if let Some(raw) = progress.sealed.as_ref() {
                let attempt = Sealed::stored(raw.clone())?;
                let Coordinate::Log(seq) = attempt.header.coordinate else {
                    return Err(invalid("Invalid initial publication coordinate"));
                };
                let dot = Dot {
                    epoch: attempt.header.epoch,
                    device,
                    seq,
                };
                let head = staged.state.head(&device);
                if let Some(chain) = staged
                    .links
                    .get(&dot)
                    .copied()
                    .or_else(|| head.filter(|head| head.dot == dot).map(|head| head.digest))
                {
                    if chain != attempt.chain || head.is_none_or(|head| head.dot != dot) {
                        return Err(invalid(
                            "Verified stream conflicts with guarded publication",
                        ));
                    }
                    let operations = progress.operations();
                    let mut expected: records::Projection =
                        std::mem::take(&mut progress.expected).into_iter().collect();
                    for op in operations {
                        if let Some(body) = op.body {
                            expected.insert(op.key, body);
                        }
                    }
                    progress.expected = expected.into_iter().collect();
                    progress.cursor += 1;
                    progress.sealed = None;
                    progress.guard = None;
                    reconciled = true;
                } else if head.is_some_and(|head| head.dot.seq >= seq) {
                    return Err(invalid("Guarded append is missing verified ancestry"));
                } else if progress.guard != Some(lease.id)
                    || attempt.header.checkpoint != Some(staged.checkpoint)
                {
                    let prior = staged
                        .checkpoint_cutoff
                        .iter()
                        .find(|head| head.dot.device == device);
                    if attempt.header.checkpoint == Some(staged.checkpoint)
                        || prior.map_or(0, |head| head.dot.seq) != seq - 1
                        || prior.map(|head| head.digest) != attempt.header.previous
                    {
                        return Ok(PublicationStep::AwaitingRenewal);
                    }
                    progress.sealed = None;
                    progress.guard = None;
                    reconciled = true;
                }
            }
            let mut pins = pins;
            pins.heads = staged.state.heads();
            if reconciled {
                progress.save(tx)?;
            }
            let current = initial::remote_records(&staged.state);
            let expected = progress.expected.iter().cloned().collect();
            if initial::review_version(&current, None)? != initial::review_version(&expected, None)? {
                let preview = initial::preview_with_mapping(
                    epoch.group(),
                    &read_backup(&progress.backup)?,
                    &staged.state,
                    &progress.preview.choices,
                    Some(&progress.preview),
                    &held_keys(tx)?,
                )?;
                if reconciled {
                    pins.write(tx, platform.as_ref())?;
                }
                return Ok(PublicationStep::NeedsApproval(Box::new(preview)));
            }
            if lease.expires <= now / 1000 {
                if reconciled {
                    pins.write(tx, platform.as_ref())?;
                }
                return Ok(PublicationStep::AwaitingRenewal);
            }
            if progress.lease != lease.id && !follows_lease(&lease, &staged) {
                return Err(invalid("Renewed lease differs from the verified cut"));
            }
            if progress.cursor > progress.preview.batches.len() {
                let workspace = install_initial(tx, &epoch, &staged, &progress, device, now)?;
                progress.discard_review()?;
                pins.write(tx, platform.as_ref())?;
                return Ok(PublicationStep::Installed(Box::new(workspace)));
            }
            if let Some(raw) = &progress.sealed {
                return Ok(PublicationStep::Append(Box::new(Sealed::stored(
                    raw.clone(),
                )?)));
            }
            let state = &staged.state;
            let prior = state.head(&device);
            let sequence = prior
                .map_or(Some(1), |head| head.dot.seq.checked_add(1))
                .ok_or_else(|| invalid("Initial stream sequence exhausted"))?;
            let clock = state.high_water().advance(None, now, device)?;
            let mut operations = Vec::new();
            for row in initial::publication_operations(progress.operations(), &current, clock)? {
                operations.extend(records::expand(
                    &row,
                    current.get(&row.key).map(Vec::as_slice),
                )?);
            }
            let log = Log {
                base: staged.checkpoint,
                dependencies: state.heads(),
                clock,
                operations,
            };
            if log.operations.iter().any(|op| op.verb == Verb::Delete) {
                return Err(invalid("Guarded initial log contains a delete"));
            }
            let payload = wire::encode(&log.value());
            state.validate(
                &epoch,
                &Batch {
                    head: Head {
                        dot: Dot {
                            epoch: epoch.epoch(),
                            device,
                            seq: sequence,
                        },
                        digest: [0; 32],
                    },
                    log,
                },
            )?;
            let attempt = epoch.seal(
                Header {
                    group: epoch.group(),
                    epoch: epoch.epoch(),
                    device,
                    coordinate: Coordinate::Log(sequence),
                    previous: prior.map(|head| head.digest),
                    revision: epoch.revision(),
                    name: [0; 32],
                    checkpoint: Some(staged.checkpoint),
                    guard: Some(lease.id),
                },
                &payload,
                &signing,
            )?;

            progress.lease = lease.id;
            progress.guard = Some(lease.id);
            progress.sealed = Some(attempt.raw.clone());
            progress.save(tx)?;
            pins.write(tx, platform.as_ref())?;
            Ok(PublicationStep::Append(Box::new(attempt)))
        })?;
        if matches!(result, PublicationStep::Installed(_)) {
            self.sync_active.store(true, Ordering::Release);
        }
        Ok(result)
    }

    pub fn sync_reapprove_initial(
        &self,
        epoch: Arc<Epoch>,
        staged: Staged,
        lease: Lease,
        approval: Digest,
        choices: Choices,
        now: u64,
    ) -> Result<()> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let mut progress =
                Publish::read(tx)?.ok_or_else(|| invalid("No publication awaits approval"))?;
            let mut pins = Pins::check(tx, Some(platform.as_ref()))?;
            check_initial_stage(&epoch, &staged, pins.device)?;
            if staged.pins != pins
                || progress.sealed.is_some()
                || !follows_lease(&lease, &staged)
                || lease.expires <= now / 1000
            {
                return Err(invalid(
                    "Reconcile the previous append and freeze the new preview before approving",
                ));
            }
            let preview = initial::preview_with_mapping(
                epoch.group(),
                &read_backup(&progress.backup)?,
                &staged.state,
                &choices,
                Some(&progress.preview),
                &held_keys(tx)?,
            )?;
            if !preview.ready() || preview.approved_content != approval {
                return Err(invalid("Owner approval is for a different preview"));
            }
            progress.expected = preview.remote.clone();
            progress.preview = preview;
            progress.lease = lease.id;
            progress.cursor = 0;
            progress.save(tx)?;
            pins.heads = staged.state.heads();
            pins.write(tx, platform.as_ref())
        })
    }

    pub fn sync_cancel_initial(&self) -> Result<()> {
        let platform = self.pins.clone();
        self.sync_transaction(move |tx| {
            let Some(progress) = Publish::read(tx)? else {
                return Ok(());
            };
            if progress.cursor != 0 || progress.sealed.is_some() {
                return Err(invalid(
                    "A guarded append must be reconciled before cancelling publication",
                ));
            }
            let platform = platform
                .as_deref()
                .ok_or_else(|| invalid("Independent sync pins are required"))?;
            let pins = Pins::check(tx, Some(platform))?;
            tx.execute_batch("DELETE FROM sync_initial_publish; DELETE FROM sync_initial_edit; DELETE FROM sync_download; DELETE FROM sync_resume; DELETE FROM sync_checkpoint_release; DELETE FROM sync_checkpoint_retry; DELETE FROM sync_checkpoint_progress; DELETE FROM sync_checkpoint_upload;")?;
            progress.discard_review()?;
            pins.write(tx, platform)
        })
    }
}

pub(super) fn write_local(
    tx: &Transaction<'_>,
    ops: &[Op],
    platform: Option<&dyn PinStorage>,
) -> Result<()> {
    let publishing: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sync_initial_publish)",
        [],
        |row| row.get(0),
    )?;
    if !publishing {
        return storage::write_ops(tx, ops, true);
    }
    let before = initial::project_archive(&storage::load(tx)?, None, &BTreeSet::new())?;
    storage::write_ops(tx, ops, true)?;
    let after = initial::project_archive(&storage::load(tx)?, Some(&before), &BTreeSet::new())?;
    let changed: BTreeSet<_> = before
        .keys()
        .chain(after.keys())
        .filter(|key| before.get(*key) != after.get(*key))
        .filter(|key| key.kind != "key_binding" || crate::key_bindings::known_command(&key.id))
        .cloned()
        .collect();
    let edits = changed
        .into_iter()
        .map(|key| {
            let mut edit = Edit::between(
                key.clone(),
                before.get(&key).cloned(),
                after.get(&key).cloned(),
            )?;
            if key.kind == "last_selected"
                && let Some(raw) = &edit.after
            {
                edit.stamp = Some(Stamp::capture(platform.and_then(PinStorage::clock), raw)?);
            }
            note_owner_edit(&mut edit);
            Ok(edit)
        })
        .collect::<Result<Vec<_>>>()?;
    if !edits.is_empty() {
        tx.execute(
            "INSERT INTO sync_initial_edit (body) VALUES (?1)",
            [serde_json::to_vec(&edits)?],
        )?;
    }
    Ok(())
}

pub(in crate::sync) fn local_keys(tx: &Connection) -> Result<BTreeSet<Key>> {
    let mut rows = tx.prepare_cached("SELECT kind, id FROM sync_local_key")?;
    let keys = rows
        .query_map([], |row| {
            let (kind, id): (String, String) = (row.get(0)?, row.get(1)?);
            Ok(Key::v1(&kind, &id))
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(keys)
}

pub(in crate::sync) fn apply_mapping(
    tx: &Transaction<'_>,
    local: &Workspace,
    preview: &Preview,
    reviewed: records::Projection,
    pending: &BTreeSet<Key>,
    state: &crate::sync::merge::State,
    now: u64,
) -> Result<()> {
    use crate::model::{Kind, ProfileId};
    let mapping = &preview.mapping;
    for key in &preview.local_only {
        tx.execute(
            "INSERT OR IGNORE INTO sync_local_key VALUES (?1, ?2)",
            params![key.kind, key.id],
        )?;
    }
    let mut ops = Vec::new();
    for directory in local
        .profile_bindings
        .iter()
        .filter_map(|(directory, old)| {
            mapping
                .profiles
                .contains_key(&wire::hex(&old.0))
                .then_some(directory)
        })
    {
        ops.push(Op::Delete(Kind::ProfileBinding, directory.clone()));
    }
    for (directory, old) in &local.profile_bindings {
        if let Some(new) = mapping.profiles.get(&wire::hex(&old.0)) {
            ops.push(Op::Put(Record::ProfileBinding {
                directory: directory.clone(),
                profile_id: ProfileId(wire::unhex(new)?),
            }));
        }
    }
    for (id, directory) in &preview.choices.directories {
        if local.profile_bindings.contains_key(directory) {
            return Err(invalid(
                "A confirmed empty profile became occupied during publication",
            ));
        }
        ops.push(Op::Put(Record::ProfileBinding {
            directory: directory.clone(),
            profile_id: ProfileId(wire::unhex(id)?),
        }));
    }
    let winners = state.winning();
    let remote_profiles = winners.keys().filter(|key| {
        key.kind == "profile_name" && !winners.contains_key(&Key::v1("profile_deletion", &key.id))
    });
    let mut bindings = local.clone();
    for op in &ops {
        bindings.apply(op);
    }
    for key in remote_profiles {
        let profile_id = ProfileId(wire::unhex(&key.id)?);
        if !bindings
            .profile_bindings
            .values()
            .any(|existing| *existing == profile_id)
        {
            return Err(invalid(
                "Every remote profile needs an explicit existing or empty local binding",
            ));
        }
    }
    let projected = records::project(&local)?;
    for (key, body) in &projected {
        let (placed, owned) = mapping.record(key, body)?;
        let owned = reviewed.get(&placed).unwrap_or(&owned);
        let removed = (key != &placed
            || records::entity(&key.kind)
                && !winners.contains_key(&placed)
                && !pending.contains(&placed))
            && key.kind != "profile_name";
        if removed {
            ops.extend(records::deletion(local, key));
        }
        if pending.contains(&placed)
            && (key != &placed || body != owned || preview.local_only.contains(&placed))
            && let Some(body) = records::parse(&placed, owned)?
        {
            ops.extend(records::materialize(local, &bindings, &placed, body, now)?);
        }
    }
    for op in local.to_ops() {
        let Op::Put(record) = op else {
            continue;
        };
        match record {
            Record::Window(_)
            | Record::FolderState { .. }
            | Record::SectionState { .. }
            | Record::HistoryProfile { .. } => {
                let kind = record.kind();
                let prior = record.id();
                let mut record = record;
                if let Record::Window(window) = &mut record {
                    let rejoin = &preview.rejoin;
                    if let Some(space) = window.selected.as_ref().and_then(|id| rejoin.open_spaces.get(id)) {
                        window.shown_space = Some(space.clone());
                    } else if window.selected.as_ref().is_some_and(|id| rejoin.removed.contains(&Key::v1("item", id))
                        || rejoin.stranded.contains(id)) {
                        window.select(None);
                    }
                    if window.shown_space.as_ref().is_some_and(|id| rejoin.removed.contains(&Key::v1("space", id))) {
                        window.shown_space = None;
                    }
                }
                let remapped = mapping.local_record(record);
                if remapped.id() != prior {
                    ops.push(Op::Delete(kind, prior));
                }
                ops.push(Op::Put(remapped));
            }
            Record::Item(mut item)
                if !matches!(item.kind, ItemKind::Container)
                    && (preview
                        .original_exclusions
                        .contains(&Key::v1("item", &item.id))
                        || item.archive.is_some()) =>
            {
                let old_id = item.id.clone();
                mapping.remap_item(&mut item)?;
                if preview
                    .local_only
                    .contains(&Key::v1("item", &item.id))
                {
                    if old_id != item.id {
                        ops.push(Op::Delete(Kind::Item, old_id));
                    }
                    ops.push(Op::Put(Record::Item(item)));
                }
            }
            _ => {}
        }
    }
    storage::write_ops(tx, &ops, false)?;
    Ok(())
}

fn install_initial(
    tx: &Transaction<'_>,
    epoch: &Epoch,
    staged: &Staged,
    progress: &Publish,
    device: Device,
    now: u64,
) -> Result<Workspace> {
    let local = storage::load(tx)?;
    let mapping = &progress.preview.mapping;
    let held = held_edits(tx)?;
    if !held.is_empty() {
        tx.execute("DELETE FROM sync_outbox WHERE status = 'blocked'", [])?;
        let retained = held.into_iter().filter(|edit| progress.preview.held.contains(&edit.key))
            .map(|edit| remap_edit(mapping, edit)).collect::<Result<Vec<_>>>()?;
        if !retained.is_empty() {
            tx.execute("INSERT INTO sync_outbox(intent,status) VALUES (?1,'blocked')",
                [serde_json::to_vec(&retained)?])?;
        }
    }
    let mut pending = progress.preview.local_only.clone();
    pending.extend(pending_keys(tx)?);
    let mut ordinary = tx.prepare_cached("SELECT body FROM sync_initial_edit ORDER BY ordinal")?;
    let intents: Vec<Vec<u8>> = ordinary
        .query_map([], |row| row.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    for raw in intents {
        let mut mapped = Vec::new();
        for mut intent in serde_json::from_slice::<Vec<Edit>>(&raw)? {
            if intent.key.kind == "space" && progress.preview.empty_spaces.contains(&intent.key.id) {
                let Some(after) = &mut intent.after else { continue };
                if intent.fields == ["title"] {
                    continue;
                }
                if let Some(before) = &intent.before {
                    let mut body: records::SpaceBody = serde_json::from_slice(after)?;
                    body.title = serde_json::from_slice::<records::SpaceBody>(before)?.title;
                    *after = serde_json::to_vec(&body)?;
                }
            }
            let intent = remap_edit(mapping, intent)?;
            if !progress.preview.local_only.contains(&intent.key) {
                pending.insert(intent.key.clone());
                let mut edit = Edit::between(intent.key, intent.before, intent.after)?;
                edit.extra = intent.extra;
                edit.stamp = intent.stamp;
                edit.owner_millis = intent.owner_millis;
                mapped.push(edit);
            }
        }
        enqueue_local(tx, &mapped)?;
    }
    apply_mapping(tx, &local, &progress.preview, BTreeMap::new(), &pending, &staged.state, now)?;
    let base = storage::load(tx)?;
    storage::write_ops(
        tx,
        &staged.state.materialization(&local, &base, &pending)?,
        false,
    )?;
    let view = storage::load(tx)?;
    let next = staged.state.high_water().advance(None, now, device)?;
    rebase_intents(tx, &view, &staged.state, now, next)?;
    tx.execute(
        "INSERT INTO sync_configuration VALUES (1, ?1, ?2, NULL)",
        params![
            serde_json::to_string(&Scope::new(epoch, device))?,
            serde_json::to_string(&staged.state.high_water())?
        ],
    )?;
    super::repair_local(tx, &staged.state)?;
    install_cut(tx, staged, epoch, device)?;
    tx.execute_batch("DELETE FROM sync_initial_publish; DELETE FROM sync_initial_edit;")?;
    super::installed_workspace(tx, &base, &staged.state, storage::load(tx)?)
}

fn remap_edit(mapping: &initial::Mapping, mut edit: Edit) -> Result<Edit> {
    let before = edit
        .before
        .as_deref()
        .map(|body| mapping.record(&edit.key, body))
        .transpose()?;
    let after = edit
        .after
        .as_deref()
        .map(|body| mapping.record(&edit.key, body))
        .transpose()?;
    edit.key = after
        .as_ref()
        .or(before.as_ref())
        .map_or(edit.key, |(key, _)| key.clone());
    edit.before = before.map(|(_, body)| body);
    edit.after = after.map(|(_, body)| body);
    Ok(edit)
}
