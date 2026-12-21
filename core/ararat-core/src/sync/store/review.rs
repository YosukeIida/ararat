use super::*;
use records::Review;

fn build() -> u64 {
    option_env!("ARARAT_BUILD_VERSION")
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

pub(crate) fn retry_after_update(
    conn: &mut Connection,
    platform: Option<&dyn PinStorage>,
) -> Result<()> {
    let Some(platform) = platform else {
        return Ok(());
    };
    let tx = conn.transaction()?;
    let mut query = tx.prepare_cached("SELECT intent FROM sync_outbox WHERE status='review'")?;
    let mut rows = query.query([])?;
    let mut retry = false;
    while let Some(row) = rows.next()? {
        let edits: Vec<Edit> = serde_json::from_slice(&row.get::<_, Vec<u8>>(0)?)?;
        let review = metadata(&edits)?;
        if !review.detached && review.build < build() {
            retry = true;
            break;
        }
    }
    drop(rows);
    drop(query);
    if retry
        && !is_fenced(&tx)?
        && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_configuration WHERE paused IS NULL)",
            [],
            |r| r.get::<_, bool>(0),
        )?
        && let Ok(pins) = Pins::check(&tx, Some(platform))
    {
        recover_edits(&tx, None)?;
        let state = load_state(&tx)?;
        let clock = load_clock(&tx)?;
        rebase_intents(&tx, &storage::load(&tx)?, &state, clock.millis, clock)?;
        repair_local(&tx, &state)?;
        pins.write(&tx, platform)?;
        tx.commit()?;
    }
    Ok(())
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

pub(super) fn group(
    workspace: &Workspace,
    shared: &Workspace,
    state: &LogState,
    raw: &[u8],
    edits: &[Edit],
) -> Result<ReviewGroup> {
    let review = metadata(edits)?;
    let mut latest = BTreeMap::new();
    for edit in edits {
        if edit.key.kind != "last_selected" {
            latest.insert((edit.key != review.root, &edit.key), edit);
        }
    }
    let items: Vec<ReviewItem> = latest
        .values()
        .map(|edit| {
            let label = super::super::initial::review::pending_label(workspace, edit, "review")?;
            let raw = edit.after.as_deref().or(edit.before.as_deref());
            let address = match raw
                .map(|raw| records::parse(&edit.key, raw))
                .transpose()?
                .flatten()
            {
                Some(Body::Item(records::ItemBody {
                    kind: records::ItemBodyKind::Tab { url, .. },
                    ..
                })) => Some(url),
                _ => None,
            };
            let (shared_name, shared_place) = state
                .winning()
                .get(&edit.key)
                .and_then(|entry| entry.operation.body.as_ref())
                .map(|body| {
                    let current = Edit::between(edit.key.clone(), None, Some(body.clone()))?;
                    super::super::initial::review::review_details(shared, &current)
                })
                .transpose()?
                .map(|(name, place)| (Some(name), place))
                .unwrap_or_default();
            Ok(ReviewItem {
                shared_name,
                shared_place,
                deleted: edit.after.is_none(),
                key: edit.key.clone(),
                label,
                address,
            })
        })
        .collect::<Result<_>>()?;
    let labels: Vec<_> = items
        .iter()
        .map(|item| (&item.label, &item.shared_name, &item.shared_place))
        .collect();
    let token = serde_json::to_vec(&(crypto::digest(raw), input(state, edits)?, labels))?;
    Ok(ReviewGroup {
        id: wire::hex(&crypto::digest(&token)),
        detached: review.detached,
        reason: if review.detached && items.first().is_some_and(|item| item.address.is_some()) {
            "The original tab is gone from the group. Ararat won’t send this edit."
        } else if review.detached {
            "The original item is gone from the group. Ararat won’t send this edit."
        } else {
            "Ararat couldn’t combine your edit with changes from another Mac. Other edits can still sync."
        }.into(),
        items,
    })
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
            for unit in batches::units(&row.edits, local)? {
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

fn detach(tx: &Transaction<'_>, state: &LogState, row: &Row) -> Result<bool> {
    for edit in &row.edits {
        let entry = state.winning().get(&edit.entity_key());
        let retired = |profile: &str| {
            state
                .winning()
                .contains_key(&Key::v1("profile_deletion", profile))
        };
        let gone = edit.generation.is_some() && edit.generation != entry.and_then(|v| v.generation)
            || records::entity(&edit.key.kind)
                && edit.before.is_some()
                && entry.is_some_and(|v| v.operation.body.is_none())
            || edit.starts_generation() && entry.is_some_and(|v| v.operation.body.is_some());
        let owner_gone = match edit
            .after
            .as_deref()
            .map(|raw| records::parse(&edit.key, raw))
            .transpose()?
            .flatten()
        {
            Some(Body::Item(item)) => retired(&item.profile),
            Some(Body::Space(space)) => retired(&space.profile),
            Some(Body::RoutingRule(rule)) => retired(&rule.profile),
            Some(Body::ProfileName(_)) => retired(&edit.key.id),
            _ => false,
        };
        if gone || owner_gone {
            let mut edits = row.edits.clone();
            edits[0].review.as_mut().unwrap().detached = true;
            tx.execute(
                "UPDATE sync_outbox SET intent=?1 WHERE ordinal=?2",
                params![serde_json::to_vec(&edits)?, row.ordinal],
            )?;
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn keys(db: &Connection) -> Result<BTreeSet<Key>> {
    let mut query = db.prepare_cached("SELECT intent FROM sync_outbox WHERE status='review'")?;
    let mut keys = BTreeSet::new();
    for raw in query.query_map([], |row| row.get::<_, Vec<u8>>(0))? {
        keys.extend(
            serde_json::from_slice::<Vec<Edit>>(&raw?)?
                .into_iter()
                .map(|edit| edit.key),
        );
    }
    Ok(keys)
}

pub(super) fn detach_missing(
    tx: &Transaction<'_>,
    state: &LogState,
    excluded: &mut BTreeSet<Key>,
) -> Result<()> {
    for row in unsigned(tx)? {
        if let Some(review) = row.edits.first().and_then(|e| e.review.as_deref())
            && (review.detached || detach(tx, state, &row)?)
        {
            for edit in row.edits {
                excluded.remove(&edit.key);
            }
        }
    }
    Ok(())
}

pub(super) fn refresh(
    tx: &Transaction<'_>,
    local: &Workspace,
    state: &LogState,
) -> Result<BTreeMap<Key, (i64, Edit)>> {
    let mut replacements = BTreeMap::<Key, (i64, Edit)>::new();
    let rows = unsigned(tx)?;
    let last_ordinary = rows
        .iter()
        .rev()
        .find(|r| r.edits.first().is_some_and(|e| e.review.is_none()))
        .map(|r| r.ordinal);
    for row in rows.iter().rev() {
        let Some(review) = row.edits.first().and_then(|edit| edit.review.as_deref()) else {
            continue;
        };
        if review.detached {
            continue;
        }
        if detach(tx, state, row)? {
            continue;
        }
        if build() <= review.build
            && input(state, &row.edits)? == review.input
            && (last_ordinary.is_none_or(|n| n <= row.ordinal)
                || !related(&rows, local, row.ordinal, &review.root)?
                    .iter()
                    .any(|(n, _)| *n > row.ordinal))
        {
            continue;
        }
        let extra = review.lengths.len() as i64 - 1;
        if extra > 0 {
            for (ordinal, _) in replacements.values_mut() {
                *ordinal += extra;
            }
        }
        let mut changes = rows
            .iter()
            .filter(|r| r.ordinal >= row.ordinal)
            .flat_map(|r| &r.edits)
            .filter(|e| e.key == review.root);
        let first = changes
            .next()
            .ok_or_else(|| invalid("Missing review root"))?;
        if first.after.is_some() && !first.newer {
            let mut latest = None;
            for edit in changes {
                if edit.newer
                    || edit.starts_generation()
                    || edit.generation != first.generation
                    || edit
                        .fields
                        .iter()
                        .any(|f| matches!(f.as_str(), "membership" | "profile" | "destination"))
                {
                    latest = None;
                    break;
                }
                latest = Some(edit);
            }
            if let Some(last) = latest {
                let merged = first.clone().through(last.clone())?;
                replacements.insert(first.key.clone(), (row.ordinal, merged));
            }
        }
        tx.execute("DELETE FROM sync_outbox WHERE ordinal=?1", [row.ordinal])?;
        let mut edits = row.edits.clone();
        edits[0].review = None;
        let mut rest = edits.as_slice();
        if extra > 0 {
            batches::make_room(tx, row.ordinal, extra)?;
        }
        for (i, &len) in review.lengths.iter().enumerate() {
            let (part, tail) = rest.split_at(len);
            tx.execute(
                "INSERT INTO sync_outbox(ordinal,intent) VALUES (?1,?2)",
                params![row.ordinal + i as i64, serde_json::to_vec(part)?],
            )?;
            rest = tail;
        }
    }
    Ok(replacements)
}

impl Store {
    pub fn discard_sync_edit(&self, id: String) -> Result<(bool, Workspace)> {
        let platform = self
            .pins
            .clone()
            .ok_or_else(|| invalid("Independent sync pins are required"))?;
        self.sync_transaction(move |tx| {
            let pins = Pins::check(tx, Some(platform.as_ref()))?;
            let local = storage::load(tx)?;
            if is_fenced(tx)? || !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM sync_configuration WHERE paused IS NULL)
                 AND NOT EXISTS(SELECT 1 FROM sync_initial_publish)", [], |r| r.get::<_, bool>(0))?
            {
                return Ok((false, local));
            }
            let state = load_state(tx)?;
            let clock = load_clock(tx)?;
            if recover_edits(tx, None)? {
                rebase_intents(tx, &local, &state, clock.millis, clock)?;
                repair_local(tx, &state)?;
                pins.write(tx, platform.as_ref())?;
                return Ok((false, storage::load(tx)?));
            }
            let shared = rebase::shared_view(&local, &state)?;
            let mut query = tx.prepare_cached(
                "SELECT ordinal,intent FROM sync_outbox WHERE status='review' AND name IS NULL AND blob IS NULL")?;
            let mut rows = query.query([])?;
            let (ordinal, edits) = loop {
                let Some(row) = rows.next()? else { return Ok((false, local)) };
                let raw: Vec<u8> = row.get(1)?;
                let edits: Vec<Edit> = serde_json::from_slice(&raw)?;
                if group(&local, &shared, &state, &raw, &edits)?.id == id {
                    break (row.get::<_, i64>(0)?, edits);
                }
            };
            drop(rows);
            let review = metadata(&edits)?;
            if !review.detached && related(&unsigned(tx)?, &local, ordinal, &review.root)?
                .iter().any(|(n, _)| *n != ordinal) {
                return Ok((false, local));
            }
            if tx.execute("DELETE FROM sync_outbox WHERE ordinal=?1 AND status='review' AND blob IS NULL", [ordinal])? != 1 {
                return Ok((false, local));
            }
            if !review.detached {
                let visible = replay(tx, &local, &state)?.visible_records()?;
                let retired = state.winning().keys().filter(|k| k.kind == "profile_deletion").map(|k| k.id.clone()).collect();
                let mut ops = Vec::new();
                let keys: BTreeSet<_> = edits.iter().map(|e| &e.key).collect();
                for key in keys {
                    if key.kind == "item" {
                        tx.execute("DELETE FROM sync_selected WHERE former=?1", [&key.id])?;
                        tx.execute("DELETE FROM sync_clear WHERE item=?1", [&key.id])?;
                    }
                    ops.extend(records::reflect(&local, &local, key, visible.get(key).map(Vec::as_slice), &retired, clock.millis)?);
                }
                storage::write_ops(tx, &ops, false)?;
                repair_local(tx, &state)?;
                let current = storage::load(tx)?;
                let mut cleared = Vec::new();
                for window in current.windows.values() {
                    if window.selected.as_ref().is_some_and(|id| !current.items.contains_key(id) || current.is_archived(id)) {
                        let mut window = window.clone();
                        window.select(None);
                        cleared.push(Op::Put(Record::Window(window)));
                    }
                }
                storage::write_ops(tx, &cleared, false)?;
                record_journal_position(tx)?;
                separate_visits(tx)?;
            }
            let current = storage::load(tx)?;
            pins.write(tx, platform.as_ref())?;
            Ok((true, current))
        })
    }
}
