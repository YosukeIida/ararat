use super::*;
use records::Review;

fn build() -> u64 {
    option_env!("ARARAT_BUILD_VERSION")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

fn input(state: &LogState, edits: &[Edit]) -> Result<Digest> {
    let values: Vec<_> = edits
        .iter()
        .map(|edit| {
            let current = state.winning().get(&edit.key);
            (
                &edit.key,
                current.map(|entry| (&entry.operation.body, entry.generation)),
            )
        })
        .collect();
    Ok(crypto::digest(&serde_json::to_vec(&values)?))
}

pub(super) fn metadata(edits: &[Edit]) -> Result<&Review> {
    let review = edits
        .first()
        .and_then(|edit| edit.review.as_deref())
        .ok_or_else(|| invalid("Missing review data"))?;
    if review.lengths.contains(&0)
        || review
            .lengths
            .iter()
            .try_fold(0usize, |n, len| n.checked_add(*len))
            != Some(edits.len())
        || !edits.iter().any(|edit| edit.key == review.root)
    {
        return Err(invalid("Invalid review data"));
    }
    Ok(review)
}

struct Row {
    ordinal: i64,
    edits: Vec<Edit>,
}

fn unsigned(tx: &Transaction<'_>) -> Result<Vec<Row>> {
    let mut query = tx.prepare_cached(
        "SELECT ordinal,intent,status FROM sync_outbox WHERE blob IS NULL ORDER BY ordinal",
    )?;
    let mut rows = query.query([])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        let edits: Vec<Edit> = serde_json::from_slice(&row.get::<_, Vec<u8>>(1)?)?;
        match row.get::<_, String>(2)?.as_str() {
            "review" => {
                metadata(&edits)?;
            }
            "queued" | "large" | "dependent" | "blocked"
                if edits.iter().all(|e| e.review.is_none()) => {}
            _ => return Err(invalid("Invalid unsigned outbox row")),
        }
        result.push(Row {
            ordinal: row.get(0)?,
            edits,
        });
    }
    Ok(result)
}

fn related(
    rows: &[Row],
    local: &Workspace,
    ordinal: i64,
    root: &Key,
) -> Result<BTreeSet<(i64, usize)>> {
    let mut links = BTreeMap::<_, Vec<_>>::new();
    let mut by_key = BTreeMap::<Key, Vec<_>>::new();
    let mut parents = BTreeMap::<(Key, bool), Vec<_>>::new();
    let mut references = Vec::new();
    let mut start = None;
    let mut splits = BTreeSet::new();
    for row in rows {
        if row
            .edits
            .first()
            .and_then(|e| e.review.as_deref())
            .is_some_and(|r| r.detached)
        {
            continue;
        }
        let pos = |i| (row.ordinal, i);
        if row.edits.first().is_some_and(|e| e.review.is_some()) {
            for i in 1..row.edits.len() {
                links.entry(pos(0)).or_default().push(pos(i));
                links.entry(pos(i)).or_default().push(pos(0));
            }
        } else {
            for unit in records::units(&row.edits, local)? {
                for &i in &unit[1..] {
                    links.entry(pos(unit[0])).or_default().push(pos(i));
                    links.entry(pos(i)).or_default().push(pos(unit[0]));
                }
            }
        }
        for (i, edit) in row.edits.iter().enumerate() {
            let at = pos(i);
            if row.ordinal == ordinal && edit.key == *root {
                start.get_or_insert(at);
            }
            let previous = by_key.entry(edit.entity_key()).or_default();
            if let Some(&last) = previous.last() {
                links.entry(last).or_default().push(at);
            }
            previous.push(at);
            let structural = edit.before.is_none()
                || edit.after.is_none()
                || edit.fields.iter().any(|f| f == "profile");
            for (old, raw) in [(true, &edit.before), (false, &edit.after)] {
                let Some(raw) = raw else { continue };
                if structural {
                    parents.entry((edit.key.clone(), old)).or_default().push(at);
                }
                let mut refer =
                    |kind: &str, id: &str| references.push((at, Key::v1(kind, id), old));
                let target = match records::parse(&edit.key, raw)? {
                    Some(Body::Space(space)) => {
                        refer("profile_name", &space.profile);
                        if structural {
                            for id in [space.pinned, space.today, space.favorites] {
                                parents
                                    .entry((Key::v1("item", &id), old))
                                    .or_default()
                                    .push(at);
                            }
                        }
                        None
                    }
                    Some(Body::Item(item)) => {
                        if matches!(item.kind, records::ItemBodyKind::Split { .. }) {
                            splits.insert(edit.key.clone());
                        }
                        refer("profile_name", &item.profile);
                        for id in item
                            .membership
                            .parent
                            .iter()
                            .chain(item.source_today.iter())
                        {
                            refer("item", id);
                        }
                        None
                    }
                    Some(Body::RoutingRule(rule)) => {
                        refer("profile_name", &rule.profile);
                        Some(rule.destination)
                    }
                    Some(Body::RoutingDefault(target)) => Some(target),
                    _ => None,
                };
                match target {
                    Some(records::Target::Space { id }) => refer("space", &id),
                    Some(records::Target::LittleWindow { profile }) => {
                        refer("profile_name", &profile)
                    }
                    _ => {}
                }
            }
        }
    }
    let mut panes = BTreeMap::new();
    for (at, key, old) in references {
        let split = key.kind == "item"
            && (splits.contains(&key)
                || matches!(
                    local.items.get(&key.id).map(|i| &i.kind),
                    Some(ItemKind::Split { .. })
                ));
        if split {
            for other in panes
                .insert(key.clone(), at)
                .iter()
                .chain(by_key.get(&key).into_iter().flatten())
            {
                links.entry(at).or_default().push(*other);
                links.entry(*other).or_default().push(at);
            }
        } else if let Some(changes) = parents.get(&(key, old)) {
            for &parent in changes {
                let (required, dependent) = if old { (at, parent) } else { (parent, at) };
                links.entry(required).or_default().push(dependent);
            }
        }
    }
    let mut stack = vec![start.ok_or_else(|| invalid("Missing failed edit"))?];
    let mut found = BTreeSet::new();
    while let Some(at) = stack.pop() {
        if found.insert(at) {
            stack.extend(links.remove(&at).unwrap_or_default());
        }
    }
    Ok(found)
}

pub(super) fn hold(
    tx: &Transaction<'_>,
    local: &Workspace,
    state: &LogState,
    ordinal: i64,
    root: Key,
) -> Result<()> {
    let rows = unsigned(tx)?;
    let members = related(&rows, local, ordinal, &root)?;
    let mut edits = Vec::new();
    let mut lengths = Vec::new();
    for row in rows {
        let mut remaining = Vec::new();
        let begin = edits.len();
        let mut prior = None;
        for (i, mut edit) in row.edits.into_iter().enumerate() {
            if members.contains(&(row.ordinal, i)) {
                if let Some(review) = edit.review.take() {
                    prior = Some(review.lengths);
                }
                edits.push(edit);
            } else {
                remaining.push(edit);
            }
        }
        if edits.len() == begin {
            continue;
        }
        lengths.extend(prior.unwrap_or_else(|| vec![edits.len() - begin]));
        if remaining.is_empty() {
            tx.execute("DELETE FROM sync_outbox WHERE ordinal=?1", [row.ordinal])?;
        } else {
            tx.execute(
                "UPDATE sync_outbox SET intent=?1 WHERE ordinal=?2",
                params![serde_json::to_vec(&remaining)?, row.ordinal],
            )?;
        }
    }
    for edit in &mut edits {
        if !edit.starts_generation() && edit.generation.is_none() {
            edit.generation = state
                .winning()
                .get(&edit.entity_key())
                .and_then(|entry| entry.generation);
        }
    }
    let input = input(state, &edits)?;
    edits[0].review = Some(Box::new(Review {
        root,
        input,
        lengths,
        build: build(),
        detached: false,
    }));
    tx.execute(
        "INSERT INTO sync_outbox(intent,status) VALUES (?1,'review')",
        [serde_json::to_vec(&edits)?],
    )?;
    Ok(())
}
