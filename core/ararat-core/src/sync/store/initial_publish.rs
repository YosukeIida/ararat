use super::*;
use crate::sync::initial::{self, Preview};

#[derive(Serialize, Deserialize)]
struct Publish {
    lease: Group,
    guard: Option<Group>,
    sealed: Option<Vec<u8>>,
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
}

pub(in crate::sync) fn read_backup(path: &std::path::Path) -> Result<Workspace> {
    let read = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    storage::load(&read)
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

    pub fn begin_sync_reset(&self, pins: Vec<u8>, manifest: Vec<u8>) -> Result<()> {
        self.begin_reset(Some(pins), manifest)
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
