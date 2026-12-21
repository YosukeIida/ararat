use super::*;
use records::ItemBodyKind;

pub(super) fn units(edits: &[Edit], view: &Workspace) -> Result<Vec<Vec<usize>>> {
    let mut links = vec![Vec::new(); edits.len()];
    let mut order = vec![(0, 0); edits.len()];
    let mut profiles = BTreeMap::new();
    let mut roots = BTreeMap::new();
    let mut spaces = BTreeMap::new();
    let mut owners = Vec::new();
    let mut targets = Vec::new();
    let mut items = BTreeMap::new();
    let mut splits = BTreeSet::new();
    let mut changing_spaces = BTreeSet::new();
    let mut changing = BTreeMap::new();
    let mut parents = BTreeMap::new();
    let mut former = BTreeMap::new();
    for (i, edit) in edits.iter().enumerate() {
        let id = &edit.key.id;
        let parse = |raw: &Vec<u8>| records::parse(&edit.key, raw);
        let before = edit.before.as_ref().map(parse).transpose()?.flatten();
        let after = edit.after.as_ref().map(parse).transpose()?.flatten();
        match &after {
            Some(Body::ProfileName(_) | Body::ProfileDeletion(_)) => {
                profiles.insert(id.clone(), i);
            }
            Some(Body::Space(space)) => {
                spaces.insert(id.clone(), i);
                for root in [&space.today, &space.pinned, &space.favorites] {
                    roots.insert(root.clone(), i);
                }
                owners.push((i, space.profile.clone()));
            }
            Some(Body::Item(item)) => owners.push((i, item.profile.clone())),
            Some(Body::RoutingRule(rule)) => {
                owners.push((i, rule.profile.clone()));
                targets.push((i, rule.destination.clone()));
            }
            Some(Body::RoutingDefault(target)) => targets.push((i, target.clone())),
            _ => {}
        }
        if edit.key.kind == "item" {
            items.insert(id.clone(), i);
        }
        for (body, map) in [(&before, &mut former), (&after, &mut parents)] {
            if let Some(Body::Item(item)) = body {
                if matches!(item.kind, ItemBodyKind::Split { .. }) {
                    splits.insert(id.clone());
                }
                if let Some(parent) = item
                    .membership
                    .parent
                    .as_ref()
                    .or(item.source_today.as_ref())
                {
                    map.insert(id.clone(), parent.clone());
                }
            }
        }
        match (&before, &after) {
            (Some(Body::Space(a)), Some(Body::Space(b))) if a.profile != b.profile => {
                changing_spaces.insert(id.clone());
                for root in [
                    &a.today,
                    &a.pinned,
                    &a.favorites,
                    &b.today,
                    &b.pinned,
                    &b.favorites,
                ] {
                    changing.insert(root.clone(), i);
                }
            }
            (Some(Body::Item(a)), Some(Body::Item(b))) if a.profile != b.profile => {
                changing.insert(id.clone(), i);
            }
            _ => {}
        }
    }
    let mut join = |i: usize, j: usize| {
        links[i].push(j);
        links[j].push(i);
    };
    let mut panes = BTreeMap::new();
    for (i, edit) in edits.iter().enumerate() {
        let id = &edit.key.id;
        let delete = edit.after.is_none();
        let rank = match edit.key.kind.as_str() {
            "profile_name" | "profile_deletion" => 0,
            "space" => 1,
            "item" => 2,
            _ => 3,
        };
        let mut depth = 0;
        if edit.key.kind == "last_selected"
            && let Some(&item) = items.get(id)
        {
            join(i, item);
        }
        if edit.key.kind == "item" || (edit.key.kind == "last_selected" && !items.contains_key(id))
        {
            for (old, map) in [(false, &parents), (true, &former)] {
                let mut cursor = id;
                let mut seen = BTreeSet::new();
                while let Some(parent) = map.get(cursor).or_else(|| {
                    (!items.contains_key(cursor))
                        .then(|| view.items.get(cursor)?.membership.parent.as_ref())
                        .flatten()
                }) {
                    if !seen.insert(parent) {
                        break;
                    }
                    if splits.contains(parent)
                        || matches!(
                            view.items.get(parent).map(|v| &v.kind),
                            Some(ItemKind::Split { .. })
                        )
                    {
                        if let Some(&j) = items.get(parent) {
                            join(i, j);
                        }
                        if let Some(j) = panes.insert(parent, i) {
                            join(i, j);
                        }
                    } else if cursor == id
                        && changing.contains_key(id)
                        && let Some(&j) = changing.get(parent)
                    {
                        join(i, j);
                    }
                    cursor = parent;
                }
                if old == delete {
                    depth = seen.len() as i64;
                }
            }
        }
        order[i] = if delete {
            (9 - rank, -depth)
        } else {
            (rank, depth)
        };
    }
    for (i, target) in targets {
        match target {
            records::Target::Space { id } => {
                links[i].extend(spaces.get(&id));
                if changing_spaces.contains(&id) && edits[i].key.kind == "routing_rule" {
                    links[spaces[&id]].push(i);
                }
            }
            records::Target::LittleWindow { profile } => owners.push((i, profile)),
            records::Target::MostRecent => {}
        }
    }
    for (i, owner) in owners {
        links[i].extend(profiles.get(&owner));
    }
    for (child, parent) in parents {
        let i = items[&child];
        let mut cursor = &parent;
        let mut seen = BTreeSet::new();
        while !items.contains_key(cursor)
            && !roots.contains_key(cursor)
            && seen.insert(cursor)
            && let Some(next) = view.items.get(cursor).and_then(|item| item.membership.parent.as_ref())
        {
            cursor = next;
        }
        links[i].extend(items.get(cursor).or_else(|| roots.get(cursor)));
    }
    let mut reverse = vec![Vec::new(); edits.len()];
    for (i, needs) in links.iter().enumerate() {
        for &j in needs {
            reverse[j].push(i);
        }
    }
    let mut starts: Vec<_> = (0..edits.len()).collect();
    starts.sort_by_key(|&i| order[i]);
    let mut seen = vec![false; edits.len()];
    let mut finished = Vec::new();
    for start in starts {
        let mut stack = vec![(start, false)];
        while let Some((i, done)) = stack.pop() {
            if done {
                finished.push(i);
            } else if !std::mem::replace(&mut seen[i], true) {
                stack.push((i, true));
                stack.extend(links[i].iter().map(|&j| (j, false)));
            }
        }
    }
    seen.fill(false);

    let mut units = Vec::new();
    for i in finished.into_iter().rev() {
        if seen[i] {
            continue;
        }
        let mut stack = vec![i];
        let mut unit = Vec::new();
        while let Some(j) = stack.pop() {
            if std::mem::replace(&mut seen[j], true) {
                continue;
            }
            stack.extend(&reverse[j]);
            unit.push(j);
        }
        unit.sort_by_key(|&j| order[j]);
        units.push(unit);
    }
    units.reverse();
    Ok(units)
}

pub(super) fn fits(overhead: usize, bytes: usize, count: usize) -> bool {
    let extra = match count {
        0..=23 => 0,
        24..=255 => 1,
        256..=65535 => 2,
        _ => 4,
    };
    overhead + bytes + extra <= wire::LOG_LIMIT - 4
}

pub(super) fn cut(
    tx: &Transaction<'_>,
    ordinal: i64,
    edits: &[Edit],
    lengths: &[usize],
    log: &mut Log,
    state: &LogState,
) -> Result<bool> {
    let operations = std::mem::take(&mut log.operations);
    let mut offset = 0;
    let groups: Vec<_> = lengths
        .iter()
        .map(|len| {
            let start = offset;
            offset += len;
            &operations[start..offset]
        })
        .collect();
    let overhead = wire::encode(&log.value()).len();
    let mut bytes = 0;
    let mut prefix = Vec::new();
    let mut rest = Vec::new();
    for unit in units(edits, &rebase::shared_view(&storage::load(tx)?, state)?)? {
        let size = unit
            .iter()
            .flat_map(|&i| groups[i])
            .map(|op| wire::encode(&op.value()).len())
            .sum::<usize>();
        let count = unit.iter().map(|&i| lengths[i]).sum();
        if !fits(overhead, size, count) {
            return Ok(false);
        }
        if rest.is_empty() && fits(overhead, bytes + size, log.operations.len() + count) {
            bytes += size;
            for i in unit {
                prefix.push(&edits[i]);
                log.operations.extend_from_slice(groups[i]);
            }
        } else {
            rest.extend(unit.into_iter().map(|i| &edits[i]));
        }
    }
    make_room(tx, ordinal, 1)?;
    tx.execute(
        "UPDATE sync_outbox SET intent = ?1 WHERE ordinal = ?2",
        params![serde_json::to_vec(&prefix)?, ordinal],
    )?;
    tx.execute(
        "INSERT INTO sync_outbox (ordinal,intent) VALUES (?1,?2)",
        params![ordinal + 1, serde_json::to_vec(&rest)?],
    )?;
    Ok(true)
}

pub(super) fn make_room(tx: &Transaction<'_>, ordinal: i64, count: i64) -> Result<()> {
    tx.execute(
        "UPDATE sync_outbox SET ordinal = -ordinal WHERE ordinal > ?1",
        [ordinal],
    )?;
    tx.execute(
        "UPDATE sync_outbox SET ordinal = ?1 - ordinal WHERE ordinal < 0",
        [count],
    )?;
    tx.execute(
        "UPDATE sync_visit_boundary SET ordinal = ordinal + ?2 WHERE ordinal >= ?1",
        [ordinal, count],
    )?;
    Ok(())
}
