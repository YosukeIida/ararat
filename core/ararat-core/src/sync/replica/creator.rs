use super::*;
use crate::{
    storage::{self, Store},
    sync::{
        crypto::Epoch,
        initial::{self, Choices, Preview},
        store::read_backup,
    },
};
use std::{path::Path, sync::atomic::Ordering};

pub(in crate::sync) fn creator_head(epoch: &Epoch, seed: &Digest) -> Result<Value> {
    let signer = digest(&crypto::public_key(seed));
    if epoch.epoch() != 1 || epoch.revision() != 1 || !epoch.can_mark_initial_ready(signer) {
        return Err(invalid("Expected the creator of an unchanged group"));
    }
    Manifest {
        scope: array([
            uint(2),
            bytes(epoch.generation()),
            bytes(epoch.group()),
            uint(1),
            uint(1),
            bytes(epoch.roster_tip()),
        ]),
        revision: 1,
        positions: array([]),
        root: state_root(Tree::default().root(), epoch.base(), &[]),
        transition: epoch.roster_tip(),
        parent: None,
        signer,
    }
    .sign(seed)
}

pub struct Creator<'a> {
    pub(super) pairing: Option<(Digest, Option<&'a Roster>)>,
    pub(super) pin: StatePin,
    pub(super) directory: Directory,
    pub(super) map: Map,
    pub(super) state: State,
    pub(super) group: Group,
    pub(super) client: &'a Client<'a>,
}

fn version(local: &Workspace) -> Result<Digest> {
    let bindings: BTreeMap<_, _> = local.profile_bindings.iter().collect();
    Ok(digest(&pack(&(records::project(local)?, bindings))?))
}

fn clock_skew(relay_seconds: u64) -> i64 {
    let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let skew = relay_seconds as i64 * 1000 - wall.as_millis() as i64;
    if skew.abs() < 60_000 { 0 } else { skew }
}

fn shift_activity(local: &mut Workspace, skew: i64) -> Vec<crate::model::Op> {
    if skew == 0 { return vec![]; }
    local.last_selected.iter_mut().map(|(item, at)| {
        *at = at.saturating_add_signed(skew);
        crate::model::Op::Put(crate::model::Record::LastSelected { item: item.clone(), at: *at })
    }).collect()
}

impl<'a> Creator<'a> {
    pub fn verify(client: &'a Client<'a>, epoch: &Epoch, content: &Digest) -> Result<Self> {
        if !client.matches_state(epoch.group(), epoch.generation()) {
            return Err(invalid("Invalid creator session"));
        }
        let head = creator_head(epoch, &client.signing)?;
        let read = crypto::epoch_key(content, epoch.group(), 1, "relay");
        let seconds = client.time()?;
        let reply = client.state_request(
            1,
            &read,
            seconds,
            "page",
            encode(&array([uint(1), uint(1), Value::Bool(false)])),
        )?;
        if reply.status != 200 {
            return Err(super::super::Error::http(reply.status));
        }
        let cursor = array([bytes(epoch.base()), uint(1), uint(1), bytes([255; 32])]);
        if reply.body
            != encode(&array([
                head.clone(),
                array([]),
                array([]),
                cursor,
                Value::Bool(true),
                Value::Null,
            ]))
        {
            return Err(invalid(
                "The initial group changed. Review the workspace again.",
            ));
        }
        let directory = Directory {
            base: epoch.base(),
            entries: vec![],
        };
        let key = crypto::public_key(&client.signing);
        let incarnation = epoch.roster_tip()[..16].try_into().unwrap();
        let pin = StatePin::from_trusted(
            &encode(&head),
            vec![(key, incarnation)],
            &directory,
            digest(&key),
        )?;
        Ok(Self {
            pairing: None,
            pin,
            directory,
            map: Map {
                items: Default::default(),
                bitmap: vec![],
            },
            state: State::default(),
            group: epoch.group(),
            client,
        })
    }

    fn review(&self, backup: &Path, choices: &Choices) -> Result<(Preview, Digest, Option<State>)> {
        self.review_at(backup, choices, self.pin.hash())
    }

    pub(super) fn review_at(&self, backup: &Path, choices: &Choices, head: Digest) -> Result<(Preview, Digest, Option<State>)> {
        self.review_shifted(backup, choices, head, 0)
    }

    fn review_shifted(&self, backup: &Path, choices: &Choices, head: Digest, skew: i64) -> Result<(Preview, Digest, Option<State>)> {
        let db = Connection::open_with_flags(backup, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut local = storage::load(&db)?;
        let previous = if installed(&db)? {
            let image = installed_image(&db)?.0;
            if matches!(image.recovery, Recovery::Fork(_))
                || image.older_or_conflicting(self.group, self.pin.manifest()?.revision, self.pin.hash())?
            {
                None
            } else {
                image.state_for_group(self.group)?
            }
        } else {
            None
        };
        let baseline = version(&local)?;
        shift_activity(&mut local, skew);
        let mut preview = initial::replica_preview(self.group, &local, choices, &self.state, previous.as_ref())?;
        preview.approved_content = digest(&pack(&(
            head,
            self.pairing.map(|(anchor, _)| anchor),
            backup,
            baseline,
            preview.approved_content,
        ))?);
        Ok((preview, baseline, previous))
    }

    pub fn preview(&self, backup: &Path, choices: &Choices) -> Result<Preview> {
        Ok(self.review(backup, choices)?.0)
    }

    pub fn install(
        self,
        store: &Store,
        backup: &Path,
        choices: &Choices,
        approval: Digest,
    ) -> Result<()> {
        self.install_as(store, backup, choices, approval, None)
    }

    pub(super) fn install_as(
        self, store: &Store, backup: &Path, choices: &Choices, approval: Digest, recovery: Option<&[Device]>,
    ) -> Result<()> {
        let (mut preview, baseline, previous) = self.review(backup, choices)?;
        let recovering = recovery.is_some();
        let change = if recovering { Change::Recover } else { Change::Install };
        let changed = || if self.pairing.is_some() || recovering {
            storage::StoreError::join_changed()
        } else {
            invalid("The local or remote inputs need a new preview approval")
        };
        if matches!(self.pairing, Some((_, None))) {
            return Err(changed());
        }
        if !preview.ready() || preview.approved_content != approval {
            return Err(changed());
        }
        let seconds = self.client.fresh_time()?;
        let skew = if store.replica_active() { 0 } else { clock_skew(seconds) };
        if skew != 0 {
            preview = self.review_shifted(backup, choices, self.pin.hash(), skew)?.0;
            if preview.approved_content != approval { return Err(changed()); }
        }
        let connection = store
            .replica_db
            .try_lock()
            .map_err(|_| invalid("A sync operation is already in progress"))?;
        let (Some(db), Some(pins)) = (connection.as_ref(), store.pins.as_deref()) else {
            return Err(invalid("Independent sync pins are required"));
        };
        store.flush()?;
        let mut replica =
            Replica::new_install(db, pins, self.pin, self.directory, self.map, self.state)?;
        if let Some(devices) = recovery.filter(|ids| !ids.is_empty()) {
            replica.image.notices.push(Notice::NotRemoved { devices: devices.to_vec() });
        }
        let mut independent = None;
        let prior = if installed(db)? {
            let old = retired(db, pins)?.ok_or_else(changed)?;
            if self.pairing.is_none() && !recovering { return Err(changed()); }
            old.check_rejoin(self.group, replica.image.revision()?, replica.image.pin.hash(), replica.image.pin.stored.local)?;
            replica.anchor = Some(db.query_row("SELECT anchor FROM sync_replica WHERE slot=0", [], |r| r.get(0))?);
            independent = Some(pins.read()?);
            if previous.is_some() && previous != old.state_for_group(self.group)? { return Err(changed()); }
            true
        } else {
            if previous.is_some() { return Err(changed()); }
            false
        };
        replica.image.contact.installed = Some(replica.contact(seconds));
        let mut pending = preview.local_only.clone();
        let edit = crypto::random()?;
        for ops in std::mem::take(&mut preview.batches) {
            pending.extend(ops.iter().map(|op| op.key.clone()));
            replica.image.queue.push_back(Intent {
                history: BTreeMap::new(),
                edits: BTreeMap::from([(edit, (0..ops.len()).collect())]),
                plan: Plan::Open,
                id: crypto::random()?,
                before: ops
                    .iter()
                    .map(|op| {
                        replica
                            .state()
                            .winning()
                            .get(&op.key)
                            .and_then(|e| e.operation.body.clone())
                    })
                    .collect(),
                ops,
                references: vec![],
                action: Action::Edit,
                local: BTreeMap::new(),
                expires: 0,
            });
        }
        let mut reviewed: records::Projection = preview.source.iter()
            .filter(|(key, _)| key.kind == "routing_rule")
            .map(|(key, body)| preview.mapping.record(key, body)).collect::<Result<_>>()?;
        if previous.is_some() {
            for op in replica.image.queue.iter().flat_map(|intent| &intent.ops) {
                if op.key.kind == "item" && let Some(body) = &op.body {
                    reviewed.insert(op.key.clone(), body.clone());
                }
            }
        }
        let state = replica.state().clone();
        let result = replica.persist_anchored(change, independent.clone(), |tx| {
            let mut local = storage::load(tx)?;
            if installed(tx)? != prior || store.sync_enabled() || version(&local)? != baseline {
                return Err(changed());
            }
            if let Some((_, Some(roster))) = self.pairing {
                Replica::release_orphan_recovery(tx, prior, roster, seconds)?;
            }
            if prior {
                retired(tx, pins)?;
                if independent != Some(pins.read()?) { return Err(changed()); }
                tx.execute("DELETE FROM sync_retirement", [])?;
                tx.execute_batch("DELETE FROM sync_rows; DELETE FROM sync_removals; DELETE FROM sync_pages;
                    DELETE FROM sync_pace; DELETE FROM sync_local_key; DELETE FROM sync_outbox WHERE status='state';
                    DELETE FROM sync_rotation_notice; DELETE FROM sync_pair_anchor;")?;
                if recovering {
                    tx.execute_batch("DELETE FROM sync_rotation WHERE slot>=-1; UPDATE sync_rotation SET slot=-3-slot;")?;
                }
            }
            storage::write_ops(tx, &shift_activity(&mut local, skew), false)?;
            super::super::store::apply_mapping(tx, &local, &preview, reviewed, &pending, &state, seconds.saturating_mul(1000))
        });
        store
            .replica_active
            .store(installed(db)?, Ordering::Release);
        result
    }
}

fn pending_installation(db: &Connection) -> Result<Option<Device>> {
    if !installed(db)? { return Ok(None); }
    let raw: Option<Vec<u8>> = db.query_row(
        "SELECT image FROM sync_replica WHERE slot=1 AND prior IS NULL AND NOT EXISTS (SELECT 1 FROM sync_replica WHERE slot=0)",
        [], |row| row.get(0),
    ).optional()?;
    raw.map(|raw| Ok(Rows::load(db, &raw)?.0.pin.stored.local)).transpose()
}

fn save_retirement(db: &Connection, local: Device, roster: &Roster, entries: &[Vec<u8>]) -> Result<()> {
    let previous: Option<Vec<u8>> = db.query_row(
        "SELECT proof FROM sync_retirement WHERE slot=1 AND device=?1", [local], |r| r.get(0),
    ).optional()?;
    if let Some(raw) = previous {
        let (genesis, prior): (Device, Vec<Vec<u8>>) = unpack(&raw)?;
        if !prior.is_empty() && (genesis != roster.genesis_key || !entries.starts_with(&prior)) {
            return Err(invalid("Roster does not extend saved retirement"));
        }
        if entries.len() == prior.len() { return Ok(()); }
    }
    let proof = pack(&(roster.genesis_key, entries))?;
    db.execute("INSERT OR REPLACE INTO sync_retirement VALUES(1,?1,?2)", params![local, proof])?;
    Ok(())
}

pub(super) fn retired(db: &Connection, pins: &dyn PinStorage) -> Result<Option<Image>> {
    Ok(retired_for(db, pins, None)?.map(|(image, _)| image))
}

fn installed_image(db: &Connection) -> Result<(Image, Vec<u8>)> {
    let (raw, anchor): (Vec<u8>, Vec<u8>) = db.query_row(
        "SELECT image, anchor FROM sync_replica WHERE slot=0 AND NOT EXISTS (SELECT 1 FROM sync_replica WHERE slot=1)",
        [], |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let (image, ..) = Image::load(db, &raw, &anchor, None)?;
    Ok((image, anchor))
}

fn retired_for(db: &Connection, pins: &dyn PinStorage, credential: Option<Device>) -> Result<Option<(Image, Option<Device>)>> {
    if !installed(db)? {
        if pins.read()?.is_some() { return Err(invalid("Missing replica for independent pin")); }
        return Ok(None);
    }
    let (mut image, anchor) = installed_image(db)?;
    let saved = pins.read()?;
    if saved.as_ref() == Some(&anchor) && (image.removed || image.replaced_by.is_some()) {
        return Ok(Some((image, None)));
    }
    let proof: Option<Vec<u8>> = db.query_row("SELECT proof FROM sync_retirement WHERE slot=1 AND device=?1", [image.pin.stored.local], |r| r.get(0)).optional()?;
    let Some(proof) = proof else { return Err(invalid("Recovery already installed")); };
    let (genesis, entries): (Device, Vec<Vec<u8>>) = unpack(&proof)?;
    if entries.is_empty() {
        if saved.is_some() || credential.is_some() { return Err(invalid("Missing signed retirement")); }
        image.removed = true;
        return Ok(Some((image, None)));
    }
    let manifest = image.pin.manifest()?;
    let scope = tuple::<6>(&manifest.scope)?;
    let roster = Roster::verify(&entries, fixed(&scope[2])?, fixed(&scope[1])?, genesis)?;
    image.check_authority(&roster)?;
    let local = image.pin.stored.local;
    let pinned = saved.is_some();
    let mut last = local;
    if let Some(raw) = saved {
        let (_, pin, _): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(&raw)?;
        if pin.local != local && !roster.succeeds(pin.local, local) {
            return Err(invalid("Different independent writer"));
        }
        if let Some(id) = credential && pin.local != id
            && !((id == local && roster.replacement_for(local) == Some(pin.local))
                || (pin.local == local && roster.replacement_for(local) == Some(id)))
        {
            return Err(invalid("Different independent writer"));
        }
        last = pin.local;
        let previous = std::mem::replace(&mut image.pin.stored, pin);
        image.pin.member(image.pin.stored.local)?;
        image.check_authority(&roster)?;
        if manifest.revision > image.revision()? { image.pin.stored = previous; }
    }
    if (pinned || credential.is_some()) && roster.tip().members.contains_key(&local) { return Err(invalid("Missing signed retirement")); }
    image.replaced_by = roster.replacement_for(local);
    while let Some(next) = roster.replacement_for(last) { last = next; }
    image.removed = !roster.tip().members.contains_key(&last) || !pinned && image.replaced_by.is_none();
    let active = image.replaced_by.filter(|id| roster.tip().members.contains_key(id));
    Ok(Some((image, active)))
}

impl Image {
    fn state_for_group(self, group: Group) -> Result<Option<State>> {
        let prior = fixed::<16>(&tuple::<6>(&self.pin.manifest()?.scope)?[2])?;
        Ok((prior == group).then_some(self.state))
    }

    pub(super) fn check_previous_group(&self, roster: &Roster) -> Result<bool> {
        let prior = self.pin.manifest()?;
        let same = fixed::<16>(&tuple::<6>(&prior.scope)?[2])? == roster.group;
        if same { self.check_authority(roster)?; }
        Ok(same)
    }

    fn older_or_conflicting(&self, group: Group, revision: u64, hash: Digest) -> Result<bool> {
        let prior = self.pin.manifest()?;
        Ok(fixed::<16>(&tuple::<6>(&prior.scope)?[2])? == group
            && (revision < prior.revision || revision == prior.revision && hash != self.pin.hash()))
    }

    pub(super) fn check_rejoin(&self, group: Group, revision: u64, hash: Digest, local: Device) -> Result<()> {
        if self.pin.stored.local == local || self.older_or_conflicting(group, revision, hash)? {
            return Err(invalid("New admission conflicts with the previous pin"));
        }
        Ok(())
    }
}

impl Store {
    pub fn saved_epoch(&self) -> Result<u64> {
        self.with_replica_connection(|db, _| natural(&tuple::<6>(&saved_image(db)?.0.pin.manifest()?.scope)?[3]))
    }

    pub fn missing_key_writer(&self) -> Result<Option<Device>> {
        if !self.replica_active() { return Ok(None); }
        self.with_replica_connection(|db, pins| {
            if pins.read()?.is_some() || !db.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_replica WHERE slot=0) AND NOT EXISTS(SELECT 1 FROM sync_replica WHERE slot=1)",
                [], |r| r.get::<_, bool>(0),
            )? { return Ok(None); }
            Ok(Some(saved_image(db)?.0.pin.stored.local))
        })
    }

    pub fn remember_missing_keys(&self, roster: &Roster, entries: &[Vec<u8>]) -> Result<()> {
        let Some(local) = self.missing_key_writer()? else { return Ok(()) };
        self.with_replica_connection(|db, pins| {
            let tx = db.unchecked_transaction()?;
            let image = saved_image(&tx)?.0;
            if image.pin.stored.local != local || pins.read()?.is_some() { return Err(storage::StoreError::join_changed()); }
            let same = image.check_previous_group(roster)?;
            if same && entries.is_empty() { return Err(invalid("Missing signed roster")); }
            let proof = pack(&(roster.genesis_key, if same { entries } else { &[] }))?;
            tx.execute("INSERT OR REPLACE INTO sync_retirement VALUES(1,?1,?2)", params![local, proof])?;
            retired(&tx, pins)?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn remember_copy_removal(&self, roster: &Roster, entries: &[Vec<u8>], old: Device, candidate: Option<Device>) -> Result<bool> {
        let removed = candidate.unwrap_or(old);
        if roster.admission_revision(&removed).is_none()
            || candidate.is_some() && (roster.tip().members.contains_key(&removed)
                || roster.replacement_for(old) != candidate)
        {
            return Ok(false);
        }
        self.with_replica_connection(|db, pins| {
            let writer = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            let local = writer.image.pin.stored.local;
            let restored = candidate.is_none() && roster.succeeds(old, local);
            if !restored && roster.tip().members.contains_key(&removed) { return Ok(false); }
            if !restored && local != old && local != removed { return Err(invalid("Restored writer changed")); }
            writer.check_pinned_roster(roster)?;
            let tx = db.unchecked_transaction()?;
            save_retirement(&tx, local, roster, entries)?;
            retired_for(&tx, pins, Some(removed))?.ok_or_else(crate::storage::StoreError::join_changed)?;
            tx.commit()?;
            Ok(true)
        })
    }

    pub fn remember_replacement(&self, epoch: &Epoch, entries: &[Vec<u8>], old: Device, new: Device) -> Result<()> {
        self.with_replica_connection(|db, pins| {
            let writer = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            if writer.image.pin.stored.local == new { return Ok(()); }
            if writer.image.pin.stored.local != old || epoch.roster().replacement_for(old) != Some(new) {
                return Err(invalid("Missing signed replacement"));
            }
            writer.check_pinned_roster(epoch.roster())?;
            let tx = db.unchecked_transaction()?;
            save_retirement(&tx, old, epoch.roster(), entries)?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn replica_installed(&self, device: Device) -> Result<bool> {
        self.with_replica(|r| Ok(!r.retired() && r.image.pin.stored.local == device))
    }

    pub fn active_replacement(&self) -> Result<Option<Device>> {
        self.with_replica_connection(|db, pins| Ok(retired_for(db, pins, None)?.and_then(|(_, active)| active)))
    }

    pub fn replica_removed(&self) -> Result<bool> {
        self.with_replica_connection(|db, pins| Ok(retired(db, pins)?.is_some_and(|image| image.removed)))
    }

    pub fn replica_retired(&self) -> Result<bool> {
        if !self.replica_active() { return Ok(false); }
        self.with_replica_connection(|db, pins| {
            if let Ok(r) = Replica::open(db, pins) {
                if r.retired() { return Ok(true); }
                if !db.query_row("SELECT EXISTS(SELECT 1 FROM sync_retirement WHERE device=?1)", [r.image.pin.stored.local], |r| r.get::<_,bool>(0))? { return Ok(false); }
            }
            Ok(retired(db, pins)?.is_some())
        })
    }

    pub fn pending_replica_installation(&self) -> Result<Option<Device>> {
        self.with_replica_connection(|db, _| pending_installation(db))
    }

    pub fn cancel_replica_pairing(&self, device: Device) -> Result<()> {
        let _connection = self.replica_db.try_lock().map_err(|_| invalid("A sync operation is already in progress"))?;
        let pins = self.pins.clone().ok_or_else(|| invalid("Independent sync pins are required"))?;
        let retired = self.replica_active() && _connection.as_ref()
            .is_some_and(|db| retired(db, pins.as_ref()).is_ok_and(|old| old.is_some()));
        if retired {
            return self.sync_transaction(move |tx| {
                let prior = self::retired(tx, pins.as_ref())?.ok_or_else(|| invalid("Missing retired writer"))?;
                if prior.pin.stored.local == device { return Err(invalid("Cannot cancel installed device")); }
                tx.execute("DELETE FROM sync_pair_anchor WHERE device=?1", [device])?;
                Ok(())
            });
        }
        let active = self.sync_transaction(move |tx| {
            if pins.read()?.is_some() {
                return Err(invalid("This Mac has already installed sync."));
            }
            if let Some(pending) = pending_installation(tx)? {
                if pending != device {
                    return Err(invalid("Pending installation belongs to another device"));
                }
                tx.execute_batch("DELETE FROM sync_replica; DELETE FROM sync_rows;
                    DELETE FROM sync_pages; DELETE FROM sync_pace;
                    DELETE FROM sync_local_key; DELETE FROM sync_outbox WHERE status='state';")?;
            } else if installed(tx)? && (saved_image(tx)?.0.pin.stored.local == device
                || tx.query_row("SELECT EXISTS(SELECT 1 FROM sync_replica WHERE slot=1)", [], |r| r.get::<_, bool>(0))?) {
                return Err(invalid("Cannot cancel installed device"));
            }
            tx.execute("DELETE FROM sync_pair_anchor WHERE device=?1", [device])?;
            installed(tx)
        })?;
        self.replica_active.store(active, Ordering::Release);
        Ok(())
    }

    pub fn replica_backup_matches(&self, path: &Path) -> Result<bool> {
        Ok(version(&read_backup(path)?)? == version(&self.replica_local()?)?)
    }

    pub fn replica_local(&self) -> Result<Workspace> {
        self.sync_transaction(|tx| storage::load(tx))
    }

    pub fn replica_active(&self) -> bool {
        self.replica_active.load(Ordering::Acquire)
    }
}
