use super::*;

#[cfg(test)]
pub(in crate::sync) fn units(edits: &[Edit], view: &Workspace) -> Result<Vec<Vec<usize>>> {
    Ok(ordered_units(edits, view, false)?.units)
}

pub(in crate::sync) struct Grouping {
    pub units: Vec<Vec<usize>>,
    pub departures: BTreeMap<String, Vec<String>>,
}

pub(in crate::sync) fn ordered_units(
    edits: &[Edit],
    view: &Workspace,
    split_runs: bool,
) -> Result<Grouping> {
    let mut links = vec![Vec::new(); edits.len()];
    let mut order = vec![(0, 0); edits.len()];
    let mut profiles = BTreeMap::new();
    let mut roots = BTreeMap::new();
    let mut spaces = BTreeMap::new();
    let mut owners = Vec::new();
    let mut targets = Vec::new();
    let mut items = BTreeMap::new();
    let mut splits = BTreeSet::new();
    let mut archiving = BTreeMap::new();
    let mut changing_spaces = BTreeSet::new();
    let mut changing = BTreeMap::new();
    let mut old_positions = BTreeSet::new();
    let mut reordered = BTreeSet::new();
    let mut placements = Vec::new();
    let mut parents = BTreeMap::new();
    let mut former = BTreeMap::new();
    for (i, edit) in edits.iter().enumerate() {
        let id = &edit.key.id;
        let parse = |raw: &Vec<u8>| parse(&edit.key, raw);
        let before = edit.before.as_ref().map(parse).transpose()?.flatten();
        let after = edit.after.as_ref().map(parse).transpose()?.flatten();
        let position = |body: &Body| match body {
            Body::Item(item) => Some((
                ("item", item.membership.parent.clone()),
                item.membership.order.clone(),
            )),
            Body::Space(space) => Some((("space", None), space.order.clone())),
            Body::RoutingRule(rule) => Some((("rule", None), rule.order.clone())),
            _ => None,
        };
        if let Some((list, order)) = after.as_ref().and_then(position) {
            let old = before.as_ref().and_then(position);
            if let Some((prior, key)) = &old
                && *prior == list
                && *key != order
                && !old_positions.insert((list.clone(), key.clone()))
            {
                reordered.insert(list.clone());
            }
            if old != Some((list.clone(), order.clone())) {
                placements.push((list, order, id, i));
            }
        }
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
            Some(Body::Item(item)) => {
                if item.kind == ItemBodyKind::Folder && item.state == ItemState::Archived
                    && matches!(&before, Some(Body::Item(old)) if old.state == ItemState::Live)
                {
                    archiving.insert(id, i);
                }
                owners.push((i, item.profile.clone()));
            }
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
    let mut check = |list: (&'static str, Option<String>), key: &String| {
        if old_positions.contains(&(list.clone(), key.clone())) {
            reordered.insert(list);
        }
    };
    if !old_positions.is_empty() {
        for item in view
            .items
            .values()
            .filter(|item| !items.contains_key(&item.id))
        {
            check(
                ("item", item.membership.parent.clone()),
                &item.membership.order,
            );
        }
        for space in view
            .spaces
            .iter()
            .filter(|space| !spaces.contains_key(&space.id))
        {
            check(("space", None), &space.order);
        }
        for rule in view.routing_rules.values() {
            check(("rule", None), &rule.order);
        }
    }
    let mut outgoing = Vec::new();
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
            let mut stays_archived = false;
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
                    stays_archived |= !old && archiving.contains_key(parent);
                    if old && !delete && !stays_archived && edit.key.kind == "item"
                        && former.get(id) != parents.get(id)
                        && let Some(&j) = archiving.get(parent)
                    {
                        outgoing.push((i, j));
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
                        && let Some(&j) = changing.get(parent)
                    {
                        if old
                            && edit.key.kind == "item"
                            && items.contains_key(parent)
                            && !delete
                            && parents.get(id) != Some(parent)
                        {
                            outgoing.push((i, j));
                        } else if changing.contains_key(id) {
                            join(i, j);
                        }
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
    let mut departures = BTreeMap::new();
    for (child, parent) in outgoing {
        links[parent].push(child);
        departures.entry(edits[child].key.id.clone()).or_insert_with(Vec::new)
            .push(edits[parent].key.id.clone());
    }
    placements.sort_unstable();
    let mut starts = Vec::new();
    let mut runs = BTreeMap::new();
    for (list, _, _, i) in placements {
        if !reordered.contains(&list) {
            continue;
        }
        if split_runs {
            starts.push(i);
        } else if let Some(j) = runs.insert(list, i) {
            links[i].push(j);
            links[j].push(i);
        }
    }
    for (i, target) in targets {
        match target {
            Target::Space { id } => {
                links[i].extend(spaces.get(&id));
                if changing_spaces.contains(&id) && edits[i].key.kind == "routing_rule" {
                    links[spaces[&id]].push(i);
                }
            }
            Target::LittleWindow { profile } => owners.push((i, profile)),
            Target::MostRecent => {}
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
            && let Some(next) = view
                .items
                .get(cursor)
                .and_then(|item| item.membership.parent.as_ref())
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
    let mut rest: Vec<_> = (0..edits.len()).collect();
    rest.sort_by_key(|&i| order[i]);
    starts.extend(rest);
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
        unit.sort_unstable_by_key(|&j| (order[j], j));
        units.push(unit);
    }
    units.reverse();
    Ok(Grouping { units, departures })
}
