use super::*;
use records::ApplyError;
use crate::{
    model::{Hlc, Lifecycle},
    sync::merge::References,
};

pub(super) struct Rebase<'a> {
    local: &'a Workspace,
    now: u64,
    settled: BTreeMap<Key, Option<Vec<u8>>>,
    pub(super) generations: BTreeMap<Key, crate::sync::merge::Dot>,
    refs: References,
    view: Workspace,
    moves: u32,
    pub(super) opaque: BTreeSet<Key>,
    held: BTreeMap<Key, Edit>,
    parked: BTreeMap<Key, Vec<u8>>,
    large: BTreeMap<Key, Key>,
    waiting: BTreeSet<Key>,
    envelope: Log,
}

pub(super) fn rebase_intents(
    tx: &Transaction<'_>,
    local: &Workspace,
    state: &LogState,
    now: u64,
    next: Clock,
) -> Result<()> {
    let mut refreshed = false;
    let mut replacements = BTreeMap::new();
    loop {
        let mut query =
            tx.prepare_cached("SELECT ordinal, intent, status FROM sync_outbox ORDER BY ordinal")?;
        let rows: Vec<(i64, Vec<u8>, String)> = query
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<std::result::Result<_, _>>()?;
        if rows.is_empty() {
            return Ok(());
        }
        if !refreshed && rows.iter().any(|(_, _, status)| status == "review") {
            replacements = review::refresh(tx, local, state)?;
            refreshed = true;
            continue;
        }
        let mut rebase = Rebase::new(local, state, now, next)?;
        let mut updates = Vec::new();
        let mut failed = None;
        let mut replaced = BTreeSet::new();
        let mut reviews = Vec::new();
        let mut touched = BTreeSet::new();
        for (ordinal, raw, status) in rows {
            let mut original: Vec<Edit> = serde_json::from_slice(&raw)?;
            if matches!(status.as_str(), "sealed" | "accepted" | "uncertain") {
                let items = original.iter().filter(|edit| edit.key.kind == "item");
                touched.extend(items.map(|edit| edit.key.clone()));
                rebase.settle(original)?;
                continue;
            }
            if status == "review" {
                reviews.push(original);
                continue;
            }
            if !matches!(
                status.as_str(),
                "queued" | "blocked" | "large" | "dependent"
            ) {
                return Err(invalid("Invalid durable writer state"));
            }
            touched.extend(original.iter().map(|edit| edit.key.clone()));
            if !replacements.is_empty() {
                original.retain_mut(|edit| {
                    let Some((start, latest)) = replacements.get(&edit.key) else {
                        return true;
                    };
                    if ordinal < *start {
                        return true;
                    }
                    if !replaced.insert(edit.key.clone()) {
                        return false;
                    }
                    *edit = latest.clone();
                    true
                });
            }
            let edits = match rebase.row(original) {
                Ok(edits) => edits,
                Err(ApplyError::Conflict(key, _)) => {
                    failed = Some((ordinal, key));
                    break;
                }
                Err(ApplyError::Invalid(error)) => return Err(error),
            };
            touched.extend(edits.iter().map(|edit| edit.key.clone()));
            updates.push((
                ordinal,
                (!edits.is_empty())
                    .then(|| serde_json::to_vec(&edits))
                    .transpose()?,
            ));
            rebase.note_creations(&edits);
            rebase
                .settled
                .extend(edits.into_iter().map(|edit| (edit.key, edit.after)));
        }
        if let Some((ordinal, key)) = failed {
            review::hold(tx, local, state, ordinal, key)?;
            refreshed = true;
            continue;
        }
        for (ordinal, raw) in updates {
            if let Some(raw) = raw {
                tx.execute(
                    "UPDATE sync_outbox SET intent = ?1, status = 'queued' WHERE ordinal = ?2",
                    params![raw, ordinal],
                )?;
            } else {
                tx.execute("DELETE FROM sync_outbox WHERE ordinal = ?1", [ordinal])?;
            }
        }
        for edits in reviews {
            touched.extend(edits.iter().map(|e| e.key.clone()));
            if !review::metadata(&edits)?.detached {
                rebase.settle(edits)?;
            }
        }
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for edit in rebase.held.values().filter(|edit| changes_something(edit)) {
            let unit = rebase.large.get(&edit.key);
            let status = if unit.is_some() {
                "large"
            } else if rebase.waiting.contains(&edit.key) {
                "dependent"
            } else {
                "blocked"
            };
            groups
                .entry((status == "dependent", status, unit))
                .or_default()
                .push(edit);
        }
        for ((_, status, unit), mut edits) in groups {
            edits.sort_by_key(|edit| Some(&edit.key) != unit);
            tx.execute(
                "INSERT INTO sync_outbox (intent, status) VALUES (?1, ?2)",
                params![serde_json::to_vec(&edits)?, status],
            )?;
        }
        let mut ops = Vec::new();
        for key in &touched {
            ops.extend(records::reflect(
                local,
                local,
                key,
                rebase.current(key),
                &rebase.refs.retired,
                now,
            )?);
        }
        return storage::write_ops(tx, &ops, false);
    }
}

pub(super) fn replay<'a>(
    tx: &Transaction<'_>,
    local: &'a Workspace,
    state: &LogState,
) -> Result<Rebase<'a>> {
    'retry: loop {
        let mut replay = Rebase::new(local, state, 0, Clock::default())?;
        let mut query =
            tx.prepare_cached("SELECT intent, status, ordinal FROM sync_outbox ORDER BY ordinal")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (raw, status): (Vec<u8>, String) = (row.get(0)?, row.get(1)?);
            let mut removed = false;
            let edits = serde_json::from_slice::<Vec<Edit>>(&raw)?;
            if status == "review" && review::metadata(&edits)?.detached {
                continue;
            }
            for mut edit in edits {
                if edit.newer {
                    replay.opaque.insert(edit.key.clone());
                } else if status == "queued" {
                    edit.after = match edit.reapply(replay.shared(&edit.key)) {
                        Ok(after) => after,
                        Err(ApplyError::Invalid(error)) => return Err(error),
                        Err(ApplyError::Conflict(key, error)) => {
                            if edit.generation.is_some()
                                && edit.generation
                                    != replay.generations.get(&edit.entity_key()).copied()
                            {
                                return Err(error);
                            }
                            let ordinal = row.get(2)?;
                            drop(rows);
                            review::hold(tx, local, state, ordinal, key)?;
                            continue 'retry;
                        }
                    };
                }
                removed |= match edit.key.kind.as_str() {
                    "profile_deletion" => true,
                    "space" => edit.after.is_none(),
                    "item" => {
                        edit.after.is_none()
                            && replay
                                .view
                                .items
                                .get(&edit.key.id)
                                .is_some_and(|item| !matches!(item.kind, ItemKind::Tab { .. }))
                    }
                    _ => false,
                };
                replay.settle(vec![edit])?;
            }
            if removed {
                replay.view.repair_tree();
            }
        }
        replay.view.repair_tree();
        return Ok(replay);
    }
}

pub(super) fn repair_local(tx: &Transaction<'_>, state: &LogState) -> Result<()> {
    let mut local = storage::load(tx)?;
    if local.clone().repair_tree().is_empty() {
        return Ok(());
    }
    if !pending_keys(tx)?.is_empty() {
        separate_visits(tx)?;
        return storage::write_ops(tx, &repair_from(tx, &local, state)?, false);
    }
    let spaces = &local.spaces;
    local.items.retain(|id, item| {
        !matches!(item.kind, ItemKind::Container) || spaces.iter().any(|space| space.owns_root(id))
    });
    storage::write_ops(tx, &local.repair_tree(), false)
}

fn repair_from(tx: &Transaction<'_>, local: &Workspace, state: &LogState) -> Result<Vec<Op>> {
    let mut repaired = local.clone();
    let replay = replay(tx, local, state)?;
    let mut changed = BTreeSet::new();
    for id in replay.derived() {
        let (shown, shared) = (&replay.view.items[id], &replay.refs.items[id]);
        let Some(item) = repaired.items.get_mut(id) else {
            continue;
        };
        if item.membership.parent != shared.membership.parent
            || item.membership.previous_parent != shared.membership.previous_parent
        {
            continue;
        }
        item.membership.parent = shown.membership.parent.clone();
        item.membership.previous_parent = shown.membership.previous_parent.clone();
        if shown.membership.parent.is_none() && shared.state == ItemState::Live {
            item.lifecycle = shown.lifecycle;
            item.lifecycle_changed_at = shown.lifecycle_changed_at;
            item.archive = shown.archive.clone();
        }
        changed.insert(id.clone());
    }
    let mut ops: Vec<_> = changed
        .iter()
        .map(|id| Op::Put(Record::Item(repaired.items[id].clone())))
        .collect();
    ops.extend(repaired.repair_tree());
    Ok(ops)
}

pub(crate) fn stored_repair(tx: &Transaction<'_>, local: &Workspace) -> Result<Vec<Op>> {
    if local.clone().repair_tree().is_empty() {
        return Ok(Vec::new());
    }
    repair_from(tx, local, &load_state(tx)?)
}

fn changes_something(edit: &Edit) -> bool {
    edit.before != edit.after || edit.stamp.is_some()
}

fn moves(edit: &Edit) -> Result<bool> {
    let before = item_body(&edit.key, edit.before.as_deref())?;
    let after = item_body(&edit.key, edit.after.as_deref())?;
    Ok(match (before, after) {
        (Some(before), Some(after)) => !before.same_placement(&after),
        (before, after) => before.is_some() != after.is_some(),
    })
}

fn item_body(key: &Key, raw: Option<&[u8]>) -> Result<Option<records::ItemBody>> {
    Ok(
        match raw
            .map(|raw| records::parse(key, raw))
            .transpose()?
            .flatten()
        {
            Some(Body::Item(item)) => Some(item),
            _ => None,
        },
    )
}

pub(super) fn shared_view(local: &Workspace, state: &LogState) -> Result<Workspace> {
    let mut view = local.clone();
    view.spaces.clear();
    view.items.clear();
    for op in state.materialization(local, local, &BTreeSet::new())? {
        view.apply(&op);
    }
    view.repair_tree();
    Ok(view)
}

impl<'a> Rebase<'a> {
    fn new(local: &'a Workspace, state: &LogState, now: u64, next: Clock) -> Result<Self> {
        let winners = state.winners();
        let generations = winners
            .iter()
            .filter_map(|(key, e)| Some((key.clone(), e.generation?)))
            .collect();
        let settled: BTreeMap<_, _> = winners
            .into_iter()
            .map(|(key, entry)| (key, entry.operation.body))
            .collect();
        let mut refs = References::default();
        for (key, raw) in &settled {
            refs.set(key, raw.as_deref())?;
        }

        Ok(Self {
            local,
            now,
            settled,
            generations,
            refs,
            view: shared_view(local, state)?,
            moves: 0,
            opaque: state.opaque_keys(),
            held: BTreeMap::new(),
            parked: BTreeMap::new(),
            large: BTreeMap::new(),
            waiting: BTreeSet::new(),
            envelope: Log {
                base: [0; 32],
                dependencies: state.heads(),
                clock: next,
                operations: Vec::new(),
            },
        })
    }

    fn shared(&self, key: &Key) -> Option<&[u8]> {
        self.settled.get(key).and_then(Option::as_deref)
    }

    fn current(&self, key: &Key) -> Option<&[u8]> {
        self.held
            .get(key)
            .map_or_else(|| self.shared(key), |edit| edit.after.as_deref())
    }

    fn derived(&self) -> impl Iterator<Item = &String> {
        self.refs.items.iter().filter_map(|(id, shared)| {
            let shown = &self.view.items.get(id)?.membership;
            (shown.parent != shared.membership.parent
                || shown.previous_parent != shared.membership.previous_parent)
                .then_some(id)
        })
    }

    pub(super) fn visible_records(&self) -> Result<records::Projection> {
        let mut visible: records::Projection = self
            .settled
            .iter()
            .filter_map(|(key, raw)| Some((key.clone(), raw.clone()?)))
            .collect();
        for id in self.derived() {
            let mut body = self.refs.items[id].clone();
            if self.local.items.get(id).is_some_and(|item| {
                item.membership.parent == body.membership.parent
                    && item.membership.previous_parent == body.membership.previous_parent
            }) {
                continue;
            }
            let shown = &self.view.items[id].membership;
            body.membership.parent = shown.parent.clone();
            body.membership.previous_parent = shown.previous_parent.clone();
            if shown.parent.is_none() {
                body.state = ItemState::Archived;
                body.archived_at
                    .get_or_insert(self.view.items[id].lifecycle_changed_at);
            }
            visible.insert(Key::v1("item", id), serde_json::to_vec(&body)?);
        }
        Ok(visible)
    }

    fn note_creations(&mut self, edits: &[Edit]) {
        for edit in edits.iter().filter(|e| e.starts_generation()) {
            self.generations.remove(&edit.key);
        }
    }

    fn settle(&mut self, edits: Vec<Edit>) -> Result<()> {
        self.note_creations(&edits);
        for edit in edits {
            self.refs.set(&edit.key, edit.after.as_deref())?;
            self.show(&edit)?;
            self.settled.insert(edit.key, edit.after);
        }
        Ok(())
    }

    fn show(&mut self, edit: &Edit) -> Result<()> {
        let after = item_body(&edit.key, edit.after.as_deref())?;
        let before = item_body(&edit.key, self.shared(&edit.key))?;
        let stays = matches!((&before, &after), (Some(before), Some(after)) if before.same_placement(after));
        let shown = self.view.items.get(&edit.key.id).filter(|_| stays).cloned();
        for op in records::reflect(
            &self.view,
            &self.view,
            &edit.key,
            edit.after.as_deref(),
            &self.refs.retired,
            self.now,
        )? {
            self.view.apply(&op);
        }
        let Some(item) = self.view.items.get_mut(&edit.key.id) else {
            return Ok(());
        };
        if let Some(shown) = shown {
            item.membership = shown.membership;
            if item.membership.parent.is_none()
                && !matches!(shown.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
            {
                item.lifecycle = shown.lifecycle;
                item.lifecycle_changed_at = shown.lifecycle_changed_at;
                item.archive = shown.archive;
            }
        } else if after.is_some() {
            self.moves += 1;
            item.membership.hlc = Hlc {
                millis: u64::MAX,
                counter: self.moves,
                node: String::new(),
            };
        }
        Ok(())
    }

    fn row(&mut self, original: Vec<Edit>) -> std::result::Result<Vec<Edit>, ApplyError> {
        let affected: BTreeSet<_> = original
            .iter()
            .filter_map(|edit| self.large.get(&edit.key))
            .collect();
        let mut edits = Vec::new();
        let makes_space = original.iter().any(|edit| edit.key.kind == "space");
        if !affected.is_empty() {
            let changed: BTreeSet<_> = original.iter().map(|e| &e.key).collect();
            for (key, unit) in &self.large {
                if affected.contains(unit) && !changed.contains(key) {
                    edits.push(self.held[key].clone());
                }
            }
            for edit in &edits {
                self.large.remove(&edit.key);
                self.held.remove(&edit.key);
            }
        }
        self.note_creations(&original);
        for mut edit in original {
            if edit.newer || self.opaque.contains(&edit.key)
                || self.held.get(&edit.key).is_some_and(|previous| previous.newer)
            {
                if let Some(previous) = self.held.remove(&edit.key) {
                    edit = previous.through(edit)?;
                }
                edit.newer = true;
                let superseded = !visible_hold(&edit) && edit.before.as_deref() != self.shared(&edit.key);
                if changes_something(&edit) && !superseded {
                    self.held.insert(edit.key.clone(), edit);
                }
                continue;
            }
            let generation = self.generations.get(&edit.entity_key()).copied();
            if edit.generation.is_some() && edit.generation != generation {
                continue;
            }
            let parked = self.parked.remove(&edit.key);
            let current = parked.as_deref().or_else(|| self.current(&edit.key));
            if records::entity(&edit.key.kind)
                && edit.before.is_some()
                && edit.after.is_some()
                && current.is_none()
            {
                continue;
            }
            let mut after = edit.reapply(current)?;
            let mut reorder_only = false;
            if (edit.before.is_none() || edit.fields.iter().any(|field| field == "membership"))
                && let (Some(mut item), Some(former)) = (
                    item_body(&edit.key, after.as_deref())?,
                    item_body(&edit.key, current)?,
                )
            {
                let place = &item.membership.parent;
                let different_parent =
                    former.membership.parent.is_some() && former.membership.parent != *place;
                let reordered = different_parent
                    && (edit.reorder_only
                        || item_body(&edit.key, edit.before.as_deref())?
                            .is_some_and(|before| before.membership.parent == *place));
                let shown = self.view.items.get(&edit.key.id);
                if item.same_placement(&former)
                    || reordered && shown.is_none_or(|item| item.membership.parent != *place)
                {
                    item.membership = former.membership;
                    after = Some(serde_json::to_vec(&item)?);
                } else {
                    reorder_only = reordered;
                }
            }
            let shared = self.shared(&edit.key).map(<[u8]>::to_vec);
            let mut rebased = Edit::between(edit.key, shared, after)?;
            rebased.reorder_only = reorder_only;
            rebased.stamp = edit.stamp;
            rebased.owner_millis = edit.owner_millis;
            rebased.extra = edit.extra;
            rebased.generation = generation;
            self.held.remove(&rebased.key);
            self.large.remove(&rebased.key);
            self.waiting.remove(&rebased.key);
            edits.push(rebased);
        }
        if makes_space {
            for (key, wanted) in std::mem::take(&mut self.parked) {
                self.refs.set(&key, Some(&wanted))?;
                let shared = self.shared(&key).map(<[u8]>::to_vec);
                edits.push(Edit::between(key, shared, Some(wanted))?);
            }
        }
        self.hold_large(&mut edits)?;
        for edit in &edits {
            self.refs.set(&edit.key, edit.after.as_deref())?;
        }
        self.hold_dependents(&mut edits)?;
        self.drop_orphans(&mut edits)?;
        self.place(&mut edits)?;
        edits.retain(changes_something);
        Ok(edits)
    }

    fn hold_large(&mut self, edits: &mut Vec<Edit>) -> Result<()> {
        let estimate =
            |edit: &Edit| edit.after.as_ref().map_or(0, Vec::len) + edit.key.id.len() + 512;
        if edits.iter().map(estimate).sum::<usize>() < wire::LOG_LIMIT / 2 {
            return Ok(());
        }
        let overhead = wire::encode(&self.envelope.value()).len();
        for unit in batches::units(edits, &self.view)? {
            if unit.iter().map(|&i| estimate(&edits[i])).sum::<usize>() < wire::LOG_LIMIT / 2 {
                continue;
            }
            let mut bytes = 0;
            let mut count = 0;
            for &i in &unit {
                let edit = &edits[i];
                let verb = if edit.after.is_none() {
                    Verb::Delete
                } else if edit.before.is_none() && records::entity(&edit.key.kind) {
                    if self.settled.contains_key(&edit.key) {
                        Verb::Restore
                    } else {
                        Verb::Create
                    }
                } else {
                    Verb::Put
                };
                let op = edit.operation(verb, self.envelope.clock, edit.before.as_deref())?;
                for field in records::expand(&op, edit.before.as_deref())? {
                    count += 1;
                    bytes += wire::encode(&field.value()).len();
                }
            }
            if !batches::fits(overhead, bytes, count) {
                let key = edits[unit[0]].key.clone();
                for i in unit {
                    self.large.insert(edits[i].key.clone(), key.clone());
                }
            }
        }
        let mut kept = Vec::new();
        for edit in std::mem::take(edits) {
            if self.large.contains_key(&edit.key) {
                self.held.insert(edit.key.clone(), edit);
            } else {
                kept.push(edit);
            }
        }
        *edits = kept;
        Ok(())
    }

    fn hold_dependents(&mut self, edits: &mut Vec<Edit>) -> Result<()> {
        while !self.held.is_empty() && !edits.is_empty() {
            let mut waiting = BTreeMap::new();
            let mut retained = BTreeMap::new();
            for edit in self.held.values() {
                let large = self.large.contains_key(&edit.key) || self.waiting.contains(&edit.key);
                if let Some(before) = item_body(&edit.key, edit.before.as_deref())?
                    && let Some(parent) = before.membership.parent
                {
                    retained.insert(parent, large);
                }
                waiting.insert((edit.key.kind.clone(), edit.key.id.clone()), large);
                if edit.key.kind == "space"
                    && let Some(raw) = edit.after.as_deref()
                    && let Some(Body::Space(space)) = records::parse(&edit.key, raw)?
                {
                    for root in [space.pinned, space.today, space.favorites] {
                        waiting.insert(("item".into(), root), large);
                    }
                }
            }
            let waits = |kind: &str, id: &str| waiting.get(&(kind.into(), id.into())).copied();
            let mut kept = Vec::new();
            let count = edits.len();
            for edit in std::mem::take(edits) {
                let body = edit
                    .after
                    .as_deref()
                    .map(|raw| records::parse(&edit.key, raw))
                    .transpose()?
                    .flatten();
                let owner = match &body {
                    Some(Body::Space(space)) => Some(&space.profile),
                    Some(Body::Item(item)) => Some(&item.profile),
                    Some(Body::RoutingRule(rule)) => Some(&rule.profile),
                    _ => None,
                };
                let parent = match &body {
                    Some(Body::Item(item)) => item.membership.parent.as_ref(),
                    Some(Body::LastSelected(_)) => Some(&edit.key.id),
                    _ => None,
                };
                let profile = match &body {
                    Some(Body::RoutingDefault(records::Target::LittleWindow { profile }))
                    | Some(Body::RoutingRule(records::RuleBody {
                        destination: records::Target::LittleWindow { profile },
                        ..
                    })) => Some(profile),
                    _ => None,
                };
                let missing = owner
                    .into_iter()
                    .chain(profile)
                    .filter(|id| {
                        !self.refs.profiles.contains(*id) && !self.refs.retired.contains(*id)
                    })
                    .find_map(|id| waits("profile_name", id))
                    .or_else(|| {
                        parent.and_then(|id| {
                            waits("item", id).filter(|large| {
                                !self.refs.has_parent(id)
                                    || *large && body.as_ref().is_some_and(|value| {
                                        !self.refs.accepts(&edit.key.id, value, None)
                                    })
                            })
                        })
                    });
                let missing = if edit.after.is_none() {
                    match edit
                        .before
                        .as_deref()
                        .map(|raw| records::parse(&edit.key, raw))
                        .transpose()?
                        .flatten()
                    {
                        Some(Body::Space(space)) => [space.today, space.pinned, space.favorites]
                            .iter()
                            .find_map(|root| retained.get(root).copied()),
                        Some(Body::Item(_)) => retained.get(&edit.key.id).copied(),
                        _ => None,
                    }
                } else {
                    missing
                };
                let Some(large) = missing else {
                    kept.push(edit);
                    continue;
                };
                if large {
                    self.waiting.insert(edit.key.clone());
                }
                let shared = self.shared(&edit.key).map(<[u8]>::to_vec);
                self.refs.set(&edit.key, shared.as_deref())?;
                self.held.insert(edit.key.clone(), edit);
            }
            *edits = kept;
            if edits.len() == count {
                break;
            }
        }
        Ok(())
    }

    fn drop_orphans(&mut self, edits: &mut Vec<Edit>) -> Result<()> {
        let mut kept = Vec::new();
        for mut edit in std::mem::take(edits) {
            let body = edit
                .after
                .as_deref()
                .map(|raw| records::parse(&edit.key, raw))
                .transpose()?
                .flatten();
            let orphan = match body {
                Some(Body::Space(space)) => self.refs.retired.contains(&space.profile),
                Some(Body::LastSelected(_)) => !self.refs.items.contains_key(&edit.key.id),
                Some(Body::RoutingRule(rule)) if self.refs.retired.contains(&rule.profile) => true,
                Some(Body::RoutingRule(mut rule))
                    if !self.refs.target(&rule.destination, Some(&rule.profile)) =>
                {
                    let shared = self.shared(&edit.key)
                        .map(|raw| records::parse(&edit.key, raw))
                        .transpose()?.flatten();
                    if !rule.keeps_space(shared.as_ref()) {
                        rule.destination = records::Target::MostRecent;
                        edit.after = Some(serde_json::to_vec(&rule)?);
                    }
                    false
                }
                _ => false,
            };
            if orphan {
                let shared = self.shared(&edit.key).map(<[u8]>::to_vec);
                self.refs.set(&edit.key, shared.as_deref())?;
            } else {
                kept.push(edit);
            }
        }
        *edits = kept;
        Ok(())
    }

    fn place(&mut self, edits: &mut Vec<Edit>) -> Result<()> {
        let mut archived = BTreeSet::new();
        for edit in edits.iter() {
            if let Some(item) = item_body(&edit.key, edit.after.as_deref())?
                && let Some(parent) = item.membership.parent
                && self.view.is_archived(&parent)
            {
                archived.insert(parent);
            }
        }
        loop {
            let mut shown: BTreeMap<_, _> = edits
                .iter()
                .filter(|edit| !self.opaque.is_empty() && edit.key.kind == "item")
                .map(|edit| &edit.key.id)
                .map(|id| (id.clone(), self.view.items.get(id).cloned()))
                .collect();
            for edit in edits.iter() {
                self.show(edit)?;
            }
            let waiting = self.repair_places(edits, &archived, &mut shown)?;
            if waiting.is_empty() {
                return Ok(());
            }
            for (id, item) in shown {
                if let Some(item) = item {
                    self.view.items.insert(id, item);
                } else {
                    self.view.items.remove(&id);
                }
            }
            for index in waiting {
                self.hold_placement(&mut edits[index])?;
            }
            self.hold_dependents(edits)?;
            self.drop_orphans(edits)?;
        }
    }

    fn hold_placement(&mut self, edit: &mut Edit) -> Result<()> {
        let shared = self.shared(&edit.key).map(<[u8]>::to_vec);
        let wanted = edit.after.take();
        let mut sent = shared.clone();
        if let Some(mut item) = item_body(&edit.key, wanted.as_deref())?
            && let Some(former) = item_body(&edit.key, shared.as_deref())?
        {
            item.profile = former.profile;
            item.membership = former.membership;
            if item.state == ItemState::Live {
                item.state = former.state;
                item.source_today = former.source_today;
                item.archived_at = former.archived_at;
            }
            sent = Some(serde_json::to_vec(&item)?);
        }
        self.refs.set(&edit.key, sent.as_deref())?;
        let mut held = Edit::between(edit.key.clone(), sent.clone(), wanted)?;
        held.generation = edit.generation;
        self.held.insert(edit.key.clone(), held);
        let generation = edit.generation;
        *edit = Edit::between(edit.key.clone(), shared, sent)?;
        edit.generation = generation;
        Ok(())
    }

    fn repair_places(
        &mut self,
        edits: &mut Vec<Edit>,
        archived: &BTreeSet<String>,
        shown: &mut BTreeMap<String, Option<Item>>,
    ) -> Result<BTreeSet<usize>> {
        let mut waiting = BTreeSet::new();
        let mut parents_first: Vec<_> = (0..edits.len()).collect();
        parents_first
            .sort_by_cached_key(|index| self.view.ancestors(&edits[*index].key.id).count());
        for index in parents_first {
            let edit = &edits[index];
            let Some(item) = item_body(&edit.key, edit.after.as_deref())? else {
                continue;
            };
            let id = edit.key.id.clone();
            let former = item_body(&edit.key, edit.before.as_deref())?;
            let newly_archived = former.is_none()
                && item.state == ItemState::Live
                && !self.local.is_archived(&id)
                && item
                    .membership
                    .parent
                    .as_ref()
                    .is_some_and(|parent| archived.contains(parent));
            let restored = item.state == ItemState::Live
                && former
                    .as_ref()
                    .is_some_and(|former| former.state == ItemState::Archived)
                && !self.refs.placement(&id, &item);
            if !newly_archived
                && !restored
                && self
                    .refs
                    .accepts(&id, &Body::Item(item), former.map(Body::Item).as_ref())
            {
                continue;
            }
            if !self.opaque.is_empty() {
                for item in self.view.ancestors(&id) {
                    shown
                        .entry(item.id.clone())
                        .or_insert_with(|| Some(item.clone()));
                }
            }
            let placed = self.view.place_visibly(&id);
            let mut path = vec![id.clone()];
            path.extend(
                self.view
                    .ancestors(&id)
                    .skip(1)
                    .filter(|_| placed)
                    .filter(|item| !matches!(item.kind, ItemKind::Container))
                    .map(|item| item.id.clone()),
            );
            if let Some(newer) = path.iter().position(|step| {
                self.opaque.contains(&Key::v1("item", step))
                    && self.visible_body(step) != self.refs.items[step]
            }) {
                let mut mover = index;
                for step in &path[..newer] {
                    let key = Key::v1("item", step);
                    if let Some(index) = edits.iter().position(|edit| edit.key == key)
                        && moves(&edits[index])?
                    {
                        mover = index;
                    }
                }
                waiting.insert(mover);
                continue;
            }
            for step in path {
                let mut body = self.visible_body(&step);
                if step == id && !placed {
                    if let Some(wanted) = &edits[index].after {
                        self.parked.insert(Key::v1("item", &id), wanted.clone());
                    }
                    body.state = ItemState::Archived;
                    body.archived_at
                        .get_or_insert(self.view.items[&step].lifecycle_changed_at);
                }
                if body == self.refs.items[&step] {
                    continue;
                }
                let key = Key::v1("item", &step);
                let raw = serde_json::to_vec(&body)?;
                self.refs.set(&key, Some(&raw))?;
                if let Some(edit) = edits.iter_mut().find(|edit| edit.key == key) {
                    edit.after = Some(raw);
                } else {
                    let shared = self.shared(&key).map(<[u8]>::to_vec);
                    edits.push(Edit::between(key, shared, Some(raw))?);
                }
            }
        }
        Ok(waiting)
    }

    fn visible_body(&self, id: &str) -> records::ItemBody {
        let mut body = self.refs.items[id].clone();
        let shown = &self.view.items[id].membership;
        body.membership.parent = shown.parent.clone();
        body.membership.previous_parent = shown.previous_parent.clone();
        body.membership.order = shown.order.clone();
        body
    }
}

impl Workspace {
    fn place_visibly(&mut self, id: &str) -> bool {
        loop {
            let item = &self.items[id];
            let parent = item.membership.parent.as_deref();
            let gone = parent.is_none_or(|id| !self.items.contains_key(id) || self.is_archived(id));
            let (at, cycle) = if gone {
                (id.to_owned(), false)
            } else {
                let mut path: Vec<&Item> = Vec::new();
                let mut cycle = None;
                for item in self.ancestors(id) {
                    if matches!(item.kind, ItemKind::Container) {
                        break;
                    }
                    path.push(item);
                    let parent = item.membership.parent.as_deref();
                    cycle = path.iter().position(|seen| parent == Some(&seen.id));
                    if cycle.is_some() {
                        break;
                    }
                }
                let broken = if let Some(start) = cycle {
                    path[start..]
                        .iter()
                        .min_by(|a, b| (&a.membership.hlc, &a.id).cmp(&(&b.membership.hlc, &b.id)))
                } else {
                    path.iter().rev().find(|item| !self.fits(item))
                };
                let Some(broken) = broken else { return true };
                (broken.id.clone(), cycle.is_some())
            };
            let item = &self.items[&at];
            let previous = item.membership.previous_parent.as_deref();
            let source = item
                .archive
                .as_ref()
                .and_then(|archive| archive.source_today.as_deref())
                .or_else(|| {
                    previous
                        .and_then(|id| self.space_of(id))
                        .map(|space| space.today.as_str())
                })
                .or_else(|| self.space_of(&at).map(|space| space.today.as_str()));
            let profile = self.placement_profile(item);
            let target = previous
                .filter(|parent| {
                    cycle
                        && self
                            .destination_space(
                                item,
                                parent,
                                item.profile_id,
                                profile.as_ref(),
                                true,
                            )
                            .is_some()
                })
                .or_else(|| {
                    self.fallback_today(item, item.profile_id, profile.as_ref(), source)
                        .map(|space| space.today.as_str())
                })
                .map(str::to_owned);
            let placed = target.is_some();
            let moved = if placed { at.as_str() } else { id };
            let membership = &mut self.items.get_mut(moved).unwrap().membership;
            if let Some(parent) = std::mem::replace(&mut membership.parent, target) {
                membership.previous_parent = Some(parent);
            }
            if !placed {
                return false;
            }
        }
    }

    fn fits(&self, item: &Item) -> bool {
        let profile = self.placement_profile(item);
        item.membership.parent.as_deref().is_some_and(|parent| {
            self.destination_space(item, parent, item.profile_id, profile.as_ref(), false)
                .is_some()
        })
    }
}
