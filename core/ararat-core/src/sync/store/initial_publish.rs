use super::*;
use crate::sync::initial::{Preview, normalize_widths};

pub(in crate::sync) fn read_backup(path: &std::path::Path) -> Result<(Workspace, BTreeSet<Key>)> {
    let read = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok((storage::load(&read)?, local_keys(&read)?))
}

pub(in crate::sync) fn local_keys(tx: &Connection) -> rusqlite::Result<BTreeSet<Key>> {
    let mut rows = tx.prepare_cached("SELECT kind, id FROM sync_local_key")?;
    rows.query_map([], |row| {
        Ok(Key { kind: row.get(0)?, schema: 1, id: row.get(1)? })
    })?.collect()
}

pub(in crate::sync) fn repair_local_keys(tx: &Transaction<'_>) -> Result<()> {
    use rusqlite::Error::{InvalidColumnType, Utf8Error};
    let exists = tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='sync_local_key')", [], |r| r.get(0))?;
    let saved = if exists {
        match local_keys(tx) {
            Ok(keys) if keys.is_empty() => return Ok(()),
            Ok(keys) if keys.iter().all(|k| records::known(&k.kind) && records::validate_key(k).is_ok()) => Some(keys),
            Ok(_) | Err(InvalidColumnType(..) | Utf8Error(..)) => None,
            Err(e) => return Err(e.into()),
        }
    } else {
        tx.execute_batch(SCHEMA)?;
        None
    };
    let local = records::project(&storage::load(tx)?)?;
    let keys = match saved {
        Some(mut keys) => {
            let count = keys.len();
            keys.retain(|key| local.contains_key(key));
            if keys.len() == count { return Ok(()); }
            keys
        }
        None => local.into_keys().filter(|key| records::entity(&key.kind)
            || matches!(key.kind.as_str(), "last_selected" | "routing_default" | "settings" | "archive_after")).collect(),
    };
    replace_local_keys(tx, &keys)
}

fn replace_local_keys(tx: &Transaction<'_>, keys: &BTreeSet<Key>) -> Result<()> {
    tx.execute("DELETE FROM sync_local_key", [])?;
    let mut insert = tx.prepare_cached("INSERT INTO sync_local_key VALUES (?1, ?2)")?;
    for key in keys {
        insert.execute(params![key.kind, key.id])?;
    }
    Ok(())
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
    replace_local_keys(tx, &preview.local_only)?;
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
            if preview.choices.kept.contains_key(&wire::hex(&old.0)) {
                ops.push(Op::Put(Record::RetiredProfile(*old)));
            }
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
    let mut collected = Vec::new();
    for (key, body) in &projected {
        let (placed, owned) = mapping.record(key, body)?;
        let owned = reviewed.get(&placed).unwrap_or(&owned);
        let removed = (key != &placed
            || records::entity(&key.kind)
                && !winners.contains_key(&placed)
                && !pending.contains(&placed))
            && key.kind != "profile_name";
        if removed {
            if key == &placed && key.kind == "item" && preview.rejoin.removed.contains(key) {
                collected.push(key.id.clone());
            }
            ops.extend(records::deletion(local, key));
        }
        let private = |id: &str| preview.original_exclusions.contains(&Key::v1("item", id));
        let mixed = match local.items.get(&key.id).map(|item| &item.kind) {
            Some(ItemKind::Split { width_factors, .. }) if key.kind == "item"
                && width_factors.iter().any(|(id, _)| private(id)) => Some(width_factors),
            _ => None,
        };
        if (pending.contains(&placed) || !removed && mixed.is_some()
            || !preview.choices.kept.is_empty() && reviewed.contains_key(&placed))
            && (key != &placed || body != owned || preview.local_only.contains(&placed))
            && let Some(mut body) = records::parse(&placed, owned)?
        {
            if let Some(original) = mixed && reviewed.contains_key(&placed)
                && let records::Body::Item(item) = &mut body
                && let records::ItemBodyKind::Split { width_factors, .. } = &mut item.kind
            {
                let mut local = original.clone();
                normalize_widths(&mut local);
                let shared: f64 = local.iter().filter(|(id, _)| !private(id)).map(|(_, w)| w).sum();
                normalize_widths(width_factors);
                for (_, w) in &mut *width_factors { *w = (*w * shared).max(f64::MIN_POSITIVE); }
                width_factors.extend(local.into_iter().filter(|(id, _)| private(id)).map(|(id, w)| (mapping.id(&id), w)));
            }
            ops.extend(records::materialize(local, &bindings, &placed, body, now)?);
        }
    }
    ops.extend(local.archive_delete_ops(&collected).into_iter()
        .filter(|op| matches!(op, Op::Put(Record::HistoryPurge { .. }))));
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
