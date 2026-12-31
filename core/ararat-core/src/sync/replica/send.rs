use super::*;
use crate::sync::{Error, crypto::public_key};

fn item_size(kind: &str, key: &str, payload: Value) -> (Value, Option<usize>) {
    let plain = array([text(kind), text(key), payload]);
    let padded = (encode(&plain).len() + 4).next_multiple_of(1024);
    (plain, (padded < crypto::item::ITEM_LIMIT).then_some(padded))
}

type ItemFields<'a> = std::collections::HashMap<&'a str, Vec<(&'a Key, &'a [merge::Entry])>>;

#[cfg(test)]
thread_local! {
    pub(super) static FOLDER_ENTRY_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static FULL_SCAN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(in crate::sync) fn initial_folder_size<'a>(
    state: &'a State, clock: Clock, ops: Vec<Operation>, item_fields: &mut Option<ItemFields<'a>>,
) -> usize {
    let dot = merge::Dot { epoch: u64::MAX, device: clock.device, incarnation: [0; 16], seq: u64::MAX };
    let mut dependencies = state.positions.clone();
    dependencies.values_mut().for_each(|seq| *seq = u64::MAX);
    dependencies.insert((dot.device, dot.incarnation), dot.seq - 1);
    let mut rows = BTreeMap::<_, BTreeMap<_, Vec<_>>>::new();
    for operation in ops {
        rows.entry(operation.key.id.clone()).or_default().insert(operation.key.clone(), vec![entry_value(&merge::Entry {
            dot, clock, operation, generation: None, dependencies: dependencies.clone(),
        })]);
    }
    let index = item_fields.get_or_insert_with(|| {
        let mut index = ItemFields::new();
        for (key, entries) in &state.entries {
            #[cfg(test)]
            FOLDER_ENTRY_VISITS.set(FOLDER_ENTRY_VISITS.get() + 1);
            if family(key) == "item" {
                index.entry(&key.id).or_default().push((key, entries));
            }
        }
        index
    });
    for (id, row) in &mut rows {
        let fields = index.get(id.as_str()).into_iter().flatten().copied();
        #[cfg(test)]
        let fields = if FULL_SCAN.get() {
            state.entries.iter().filter(|(key, _)| family(key) == "item" && key.id == *id)
                .map(|(key, entries)| (key, entries.as_slice())).collect::<Vec<_>>()
        } else {
            fields.collect()
        };
        for (key, entries) in fields {
            row.entry(key.clone()).or_insert_with(|| entries.iter().map(entry_value).collect());
        }
    }
    let header = ItemHeader {
        author: dot.device, operation: [0; 16], id: [0; 32],
        generation: [0; 16], version: [0; 16], deleted: false,
    };
    let keys = ItemKeys::new(&[0; 32], [0; 16], dot.epoch);
    let desc = crypto::item::descriptor([0; 16], [0; 16], [0; 32], false);
    let ordinal = array([bytes([0; 32]), uint(99999), bytes([0; 32])]);
    let read = array([bytes(header.id), desc.clone(), ordinal]);
    let write = array([bytes(header.id), desc]);
    let overhead = encode(&read).len() + encode(&write).len();
    rows.into_iter().map(|(id, fields)| {
        let payload = array(fields.into_values().flatten());
        let Some(size) = item_size("item", &id, payload).1 else { return crypto::item::ITEM_LIMIT + 1 };
        overhead + encode(&header.sized_row(&keys, size)).len()
    }).sum()
}

enum BuildError {
    Validation(Error),
    Failure(Error),
}

impl From<Error> for BuildError {
    fn from(error: Error) -> Self {
        Self::Failure(error)
    }
}

impl From<BuildError> for Error {
    fn from(error: BuildError) -> Self {
        match error {
            BuildError::Validation(e) | BuildError::Failure(e) => e,
        }
    }
}

type BuildResult<T> = std::result::Result<T, BuildError>;

enum DestinationRepair {
    Archive,
    Reattach(String),
    Cycle(BTreeSet<String>),
}

struct Prepared {
    placements: Vec<(Key, Vec<u8>, Vec<u8>, usize)>,
    cost: u64,
    slot: Slot,
    clock: Clock,
    dependencies: Value,
    reads: Value,
    writes: Value,
    rows: Value,
}
impl Image {
    pub(super) fn session<'s>(
        &self,
        client: &'s Client<'s>,
        content: &Digest,
        read: &'s Digest,
        seconds: u64,
        size: u64,
    ) -> Result<Session<'s>> {
        if self.replaced_by.is_some() { return Err(invalid("Writer replaced")); }
        if self.handoff.is_some() {
            return Err(invalid("Save the new epoch keys before syncing"));
        }
        let manifest = self.pin.manifest()?;
        let [_, generation, group, epoch, _, _] = tuple(&manifest.scope)?;
        let group = fixed(group)?;
        let epoch = natural(epoch)?;
        if !client.matches_state(group, fixed(generation)?) || !(1..=128).contains(&size) {
            return Err(invalid("Invalid replica session"));
        }
        if digest(&public_key(&client.signing)) != self.pin.stored.local {
            return Err(Error::unreadable_sync());
        }
        Ok(Session {
            client,
            epoch,
            keys: ItemKeys::new(content, group, epoch),
            read,
            seconds,
            size,
        })
    }

    fn deletion_revision(&self, id: &Digest) -> Option<u64> {
        self.pin.deletions().get(id).map(|(_, rev)| *rev).or_else(|| {
            self.directory.entries.iter().enumerate().find_map(|(i, (key, _, rev))| {
                (*key == *id && self.map.bitmap[i / 8] & (128 >> (i % 8)) == 0).then_some(*rev).flatten()
            })
        })
    }
    fn destination_repair(&self, local: &Workspace, id: &str, item: &records::ItemBody, inherited_restore_parent: bool) -> Result<Option<DestinationRepair>> {
        let mut visited = BTreeSet::from([id.to_owned()]);
        let mut top = item.clone();
        let mut child = id.to_owned();
        let rows = self.state.winning();
        while let Some(parent) = &top.membership.parent {
            if parent == id { return Ok(Some(DestinationRepair::Cycle(visited))); }
            if !visited.insert(parent.clone()) { break; }
            let entry = rows.get(&Key::v1("item", parent));
            if let Some(raw) = entry.and_then(|e| e.operation.body.as_deref()) {
                let Some(records::Body::Item(above)) = records::parse(&Key::v1("item", parent), raw)? else { break };
                if !above.accepts_child(&top) {
                    return Ok((child != id).then_some(DestinationRepair::Reattach(child)));
                }
                child = parent.clone();
                top = above;
                continue;
            }
            if let Some(root) = local.items.get(parent)
                && matches!(root.kind, crate::model::ItemKind::Container)
            {
                if entry.is_some() { break; }
                if root.profile_id.is_some_and(|p| hex(&p.0) != item.profile) {
                    return Ok((child != id).then_some(DestinationRepair::Reattach(child)));
                }
                if let Some(space) = local.spaces.iter().find(|s| s.owns_root(parent)) {
                    let key = Key::v1("space", &space.id);
                    if rows.get(&key).is_none_or(|entry| entry.operation.verb != Verb::Delete)
                        || self.queue.iter().flat_map(|intent| &intent.ops).any(|op|
                            op.key == key && matches!(op.verb, Verb::Create | Verb::Restore)) {
                        break;
                    }
                }
                return Ok(Some(DestinationRepair::Archive));
            }
            if inherited_restore_parent && entry.is_none() && !local.items.contains_key(parent) {
                for (key, row) in rows {
                    if key.kind == "space" && key.schema == 1
                        && let Some(raw) = &row.operation.body
                        && let Some(records::Body::Space(space)) = records::parse(key, raw)?
                        && [&space.today, &space.pinned, &space.favorites].contains(&parent)
                    {
                        return Ok(None);
                    }
                }
                return Ok(Some(DestinationRepair::Archive));
            }
            if child != id && top.state == records::ItemState::Archived {
                return Ok(Some(DestinationRepair::Archive));
            }
            if entry.is_some() || child != id && !local.items.contains_key(parent) {
                return Ok(Some(DestinationRepair::Reattach(child)));
            }
            break;
        }
        Ok(None)
    }

    pub(super) fn empty_splits(&self, local: &Workspace, deleted: &HashSet<String>, skip: Option<Group>) -> Result<Vec<String>> {
        if !local.items.values().any(|i| matches!(i.kind, crate::model::ItemKind::Split { .. })) {
            return Ok(Vec::new());
        }
        let mut shared = BTreeMap::new();
        for (key, entry) in self.state.winning() {
            if key.kind != "item" { continue; }
            let Some(raw) = &entry.operation.body else { continue };
            let item: records::ItemBody = serde_json::from_slice(raw)?;
            shared.insert(key.id.clone(), (matches!(item.kind, records::ItemBodyKind::Split { .. }), item.membership.parent));
        }
        let mut pending = HashSet::new();
        for intent in &self.queue {
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                if op.verb == Verb::Delete && Some(intent.id) == skip { continue; }
                if family(&op.key) != "item" { continue; }
                pending.insert(op.key.id.clone());
                if op.key.kind == "item" {
                    for raw in before.iter().chain(&op.body) {
                        pending.extend(serde_json::from_slice::<records::ItemBody>(raw)?.membership.parent);
                    }
                }
            }
        }
        Ok(local.empty_splits(deleted, Some(&shared), &pending))
    }

    fn parent_deleted(&self, parent: &str) -> bool {
        let key = Key::v1("item", parent);
        self.state
            .winning()
            .get(&key)
            .is_some_and(|row| row.operation.verb == Verb::Delete)
            || self
                .queue
                .iter()
                .flat_map(|intent| &intent.ops)
                .any(|op| op.key == key && op.verb == Verb::Delete)
    }

    fn fold_moves(&mut self, local: &Workspace) -> Result<Option<BTreeSet<Key>>> {
        let mut changes: BTreeMap<_, (_, Vec<_>)> = BTreeMap::new();
        let mut deleted = BTreeSet::new();
        let mut restored = false;
        for (i, intent) in self.queue.iter().enumerate() {
            if intent.action.clear() { continue; }
            if !intent.can_fold_moves(i) { break; }
            for (j, op) in intent.ops.iter().enumerate() {
                if op.key.kind != "item" { continue; }
                if op.verb == Verb::Delete { deleted.insert(op.key.clone()); } else { restored |= deleted.contains(&op.key); }
                if let Some((_, rows)) = changes.get_mut(&op.key) {
                    rows.push((i, j));
                } else if op.verb == Verb::Put
                    && let Some(old) = item_body(&op.key, intent.before[j].as_deref())?
                    && item_body(&op.key, op.body.as_deref())?.is_some_and(|new| new.membership.parent != old.membership.parent)
                {
                    changes.insert(op.key.clone(), (old.membership.parent, vec![(i, j)]));
                }
            }
        }
        if restored && changes.values().any(|(_, rows)| rows.len() > 1) {
            return Ok(Some(self.rebase_held(local)?.0));
        }
        let mut removed = BTreeSet::new();
        let mut satisfied = BTreeSet::new();
        for (key, (base, rows)) in changes {
            if rows.len() == 1 { continue; }
            let (start, index) = rows[0];
            let first = &self.queue[start];
            let mut current = &first.ops[index].body;
            let Some(previous) = item_body(&key, current.as_deref())? else { continue };
            let cycle = matches!(self.destination_repair(local, &key.id, &previous, false)?, Some(DestinationRepair::Cycle(_)));
            let mut end = None;
            for &(i, j) in &rows[1..] {
                let next = &self.queue[i];
                let op = &next.ops[j];
                if op.verb != Verb::Put || current != &next.before[j] { break; }
                current = &op.body;
                let Some(new) = item_body(&key, current.as_deref())? else { break };
                if new.membership.parent == base || cycle && previous.membership.parent != new.membership.parent {
                    end = Some((i, j));
                }
            }
            let Some((last, target)) = end else { continue };
            let final_op = &self.queue[last].ops[target];
            if let Some(shared) = self.state.winning().get(&key).and_then(|e| e.operation.body.as_deref())
                && item_body(&key, final_op.body.as_deref())?.is_some_and(|new| new.membership.parent == base)
                && self.rebased_edit(final_op, first.before[index].clone(), Some(shared))?
                    .reapply(Some(shared)).map_err(records::ApplyError::error)?.as_deref() == Some(shared)
                && !self.queue.iter().take(start).any(|i| i.ops.iter().any(|op| op.key == key))
            {
                satisfied.insert(key);
                removed.extend(rows.into_iter().take_while(|(i, _)| *i <= last));
                continue;
            }
            let mut merged = first.part(&[index])?;
            for &(i, j) in rows.iter().take_while(|(i, _)| *i < last) {
                if i != start {
                    merged.inherit_edits(&self.queue[i], j, 0);
                    merged.references.extend_from_slice(&self.queue[i].references);
                }
                removed.insert((i, j));
            }
            let next = &mut self.queue[last];
            merged.inherit_edits(next, target, 0);
            next.inherit_edits(&merged, 0, target);
            next.before[target] = merged.before.pop().unwrap();
            next.references.extend(merged.references);
            next.id = crypto::random()?;
        }
        if removed.is_empty() { return Ok(None); }
        for (i, j) in removed.into_iter().rev() {
            self.queue[i].remove_op(j);
            self.queue[i].id = crypto::random()?;
        }
        self.queue.retain(|i| !matches!(i.action, Action::Edit) || !i.ops.is_empty());
        Ok(Some(satisfied))
    }

    fn rebased_edit(&self, op: &Operation, before: Option<Vec<u8>>, shared: Option<&[u8]>) -> Result<records::Edit> {
        let mut after = op.body.clone();
        if let (Some(old), Some(mut new), Some(current)) = (
            item_body(&op.key, before.as_deref())?,
            item_body(&op.key, after.as_deref())?,
            item_body(&op.key, shared)?,
        )
            && old.membership.parent == new.membership.parent
            && current.membership.parent != old.membership.parent
            && current.membership.parent.as_ref().is_some_and(|parent| !self.parent_deleted(parent))
        {
            new.membership = old.membership;
            after = Some(serde_json::to_vec(&new)?);
        }
        records::Edit::between(op.key.clone(), before, after)
    }

    fn operations(
        &self,
        keys: &ItemKeys,
        intent: &Intent,
        now: u64,
        view: Option<(&Workspace, Option<&Workspace>)>,
    ) -> BuildResult<(Clock, Vec<Operation>)> {
        let mut ops = vec![];
        let clock = self.state.high_water().advance(
            None,
            now.saturating_mul(1000),
            self.pin.stored.local,
        )?;
        let removed = self.removed_roots(intent)?;
        let mut pending_parents = BTreeSet::new();
        if intent.plan == Plan::Archive {
            for deletion in self.queue.iter().filter(|i| i.plan != Plan::Archive) {
                pending_parents.extend(self.removed_roots(deletion)?.into_keys());
                pending_parents.extend(deletion.ops.iter()
                    .filter(|op| op.key.kind == "item" && op.verb == Verb::Delete)
                    .map(|op| op.key.id.clone()));
            }
        }
        for (op, before) in intent.ops.iter().zip(&intent.before) {
            let current = self.state.winning().get(&op.key);
            let raw = current.and_then(|e| e.operation.body.as_deref());
            let clear = view.and_then(|(_, clear)| clear);
            if intent.plan == Plan::Archive {
                let Some(parent) = Self::placement_parent(&op.key, before.as_deref(), raw)? else { continue };
                if !pending_parents.contains(&parent) || clear.is_some_and(|w| !w.is_archived(&parent)) { continue; }
            } else if clear.is_some_and(|w| !w.is_archived(&op.key.id) || raw.is_none()) {
                continue;
            }
            if op.verb == Verb::Delete && raw.is_none() {
                continue;
            }
            if op.key.kind == "profile_name" && op.verb == Verb::Put
                && self.state.winning().contains_key(&Key::v1("profile_deletion", &op.key.id))
            {
                continue;
            }
            if op.verb == Verb::Put && records::entity(&op.key.kind) && raw.is_none() {
                continue;
            }
            let verb = if op.verb == Verb::Create && raw.is_some() && intent.references.contains(&op.key) {
                Verb::Put
            } else if op.verb == Verb::Create && current.is_some() && raw.is_none()
                && self.deletion_revision(&keys.name(family(&op.key), &op.key.id)).is_some_and(|rev| rev > self.pin.floor) {
                Verb::Restore
            } else {
                op.verb
            };
            let edit = self.rebased_edit(op, before.clone(), raw)?;
            let mut updated = edit.operation(verb, clock, raw)?;
            if op.key.kind == "last_selected" && op.body == *before
                && let Some(current) = raw
                && serde_json::from_slice::<u64>(current).map_err(Error::from)? > now / 60
            {
                updated.body.clone_from(&op.body);
            }
            if op.key.kind == "item"
                && let Some(body) = &updated.body
                && let Some((item, _)) = Self::archived_with(&removed, &op.key, body, clock.millis)?
            {
                updated.body = Some(serde_json::to_vec(&item).map_err(Error::from)?);
            }
            ops.push(updated);
        }
        if let Some((local, _)) = view && intent.plan != Plan::Archive && !matches!(intent.action, Action::EmptySplits) && !ops.is_empty() {
            let deleted: HashSet<_> = ops.iter().filter(|op| op.key.kind == "item" && op.verb == Verb::Delete)
                .map(|op| op.key.id.clone()).collect();
            for id in self.empty_splits(local, &deleted, Some(intent.id))? {
                let key = Key::v1("item", &id);
                ops.push(Operation { key, verb: Verb::Delete, body: None });
            }
        }
        for (key, _, item, _) in self.unseen_items(intent, clock.millis)? {
            let updated = Operation { key, verb: Verb::Put, body: Some(serde_json::to_vec(&item).map_err(Error::from)?) };
            ops.push(updated);
        }
        self.place_children_after_deletion(&mut ops, clock)?;
        let mut fields = Vec::new();
        for op in ops {
            let raw = self.state.winning().get(&op.key).and_then(|row| row.operation.body.as_deref());
            fields.extend(records::expand(&op, raw).map_err(BuildError::Validation)?);
        }
        Ok((clock, fields))
    }

    pub(super) fn shared_tree(&self, edits: &[Operation]) -> Result<Workspace> {
        let mut tree = Workspace::default();
        for key in self.state.winning().keys().chain(edits.iter().map(|op| &op.key)) {
            if key.kind == "profile_name" && key.schema == 1 {
                tree.profile_bindings.insert(key.id.clone(), crate::model::ProfileId(unhex(&key.id)?));
            }
        }
        for action in self.state.materialization_of(&tree, &tree, &BTreeSet::new(), None, true)? {
            tree.apply(&action);
        }
        for op in edits {
            for action in records::reflect(&tree, &tree, &op.key, op.body.as_deref(), &BTreeSet::new(), 0)? {
                tree.apply(&action);
            }
        }
        Ok(tree)
    }

    fn place_children_after_deletion(&self, ops: &mut Vec<Operation>, clock: Clock) -> Result<()> {
        let rows = self.state.winning();
        let mut removed = HashSet::new();
        for op in ops.iter().filter(|op| op.key.kind == "item" && op.verb == Verb::Delete) {
            if let Some(raw) = rows.get(&op.key).and_then(|row| row.operation.body.as_deref())
                && let Some(records::Body::Item(parent)) = records::parse(&op.key, raw)?
                && matches!(parent.kind, records::ItemBodyKind::Folder | records::ItemBodyKind::Split { .. })
            {
                removed.insert(op.key.id.clone());
            }
        }
        if removed.is_empty() { return Ok(()); }
        let edited: BTreeMap<_, _> = ops.iter().enumerate().map(|(i, op)| (op.key.clone(), i)).collect();
        let mut children = Vec::new();
        for key in rows.keys().chain(edited.keys().filter(|key| !rows.contains_key(key))).filter(|key| key.kind == "item") {
            let index = edited.get(key).copied();
            let op = index.map(|i| &ops[i]).unwrap_or_else(|| &rows[key].operation);
            if let Some(raw) = &op.body
                && let Some(records::Body::Item(item)) = records::parse(key, raw)?
                && item.state == records::ItemState::Live
                && item.membership.parent.as_ref().is_some_and(|p| removed.contains(p))
            {
                children.push((key.clone(), index, item));
            }
        }
        if children.is_empty() { return Ok(()); }
        let mut view = self.shared_tree(ops)?;
        view.repair_tree();
        let projected = records::project(&view)?;
        for (key, index, mut item) in children {
            let fixed: records::ItemBody = serde_json::from_slice(projected.get(&key).ok_or_else(|| invalid("Missing repaired child"))?)?;
            item.membership = fixed.membership;
            item.membership.hlc = crate::model::Hlc { millis: clock.millis, counter: clock.counter, node: hex(&clock.device) };
            item.state = fixed.state;
            item.archived_at = fixed.archived_at.map(|_| item.archived_at.unwrap_or(clock.millis));
            item.retention = None;
            let body = Some(serde_json::to_vec(&item)?);
            if let Some(i) = index {
                ops[i].body = body;
            } else {
                ops.push(Operation { key, verb: Verb::Put, body });
            }
        }
        Ok(())
    }

    fn build(
        &self,
        keys: &ItemKeys,
        seed: Option<&Digest>,
        parent: &Manifest,
        intent: &Intent,
        now: u64,
        view: Option<(&Workspace, Option<&Workspace>)>,
    ) -> BuildResult<Option<Prepared>> {
        let (clock, ops) = self.operations(keys, intent, now, view)?;
        if ops.is_empty() {
            return Ok(None);
        }
        self.prepare(keys, seed, parent, intent, ops, clock)
            .map(Some)
    }

    pub(super) fn read_set(&self, ids: impl Iterator<Item = Digest>) -> Result<Value> {
        let mut reads = BTreeMap::new();
        for id in ids {
            let prior = self
                .map
                .items
                .get(&id)
                .or_else(|| self.pin.deletions().get(&id).filter(|(_, rev)| *rev > self.pin.floor).map(|p| &p.0))
                .cloned()
                .unwrap_or(Value::Null);
            reads.insert(id, array([bytes(id), prior, Value::Null]));
        }
        for (index, (id, desc, _)) in self.directory.entries.iter().enumerate() {
            if self.map.bitmap[index / 8] & (128 >> (index % 8)) == 0 && reads.contains_key(id) {
                reads.insert(
                    *id,
                    array([
                        bytes(id),
                        desc.clone(),
                        array([
                            bytes(self.directory.base),
                            uint(index as u64),
                            bytes(entry_hash(*id, desc)?),
                        ]),
                    ]),
                );
            }
        }
        Ok(array(reads.into_values()))
    }
    pub(super) fn oversized_row<'a>(&self, local: &Workspace, items: impl IntoIterator<Item = &'a crate::model::Item>) -> Result<bool> {
        let (dot, deps) = self.next_position(&self.pin.manifest()?)?;
        let dependencies: BTreeMap<_, _> = deps.iter().map(|d| ((d.device, d.incarnation), d.seq)).collect();
        for item in items {
            let id = &item.id;
            let clock = self.state.high_water().advance(None, item.lifecycle_changed_at, dot.device)?;
            let Some(body) = records::project_item(item.clone(), local) else { continue };
            let edit = records::Edit::between(Key::v1("item", id), None, Some(serde_json::to_vec(&body)?))?;
            let mut ops = records::expand(&edit.operation(Verb::Create, clock, None)?, None)?;
            if let Some(at) = local.last_selected.get(id) {
                ops.push(Operation { key: Key::v1("last_selected", id), verb: Verb::Put,
                    body: Some(serde_json::to_vec(&(at / 60_000))?) });
            }
            let payload = array(ops.into_iter().map(|operation| entry_value(&merge::Entry {
                dot, clock, operation, generation: None, dependencies: dependencies.clone(),
            })));
            if item_size("item", id, payload).1.is_none() { return Ok(true); }
        }
        Ok(false)
    }

    fn next_position(&self, parent: &Manifest) -> Result<(merge::Dot, Vec<merge::Dot>)> {
        let epoch = natural(&tuple::<6>(&parent.scope)?[3])?;
        let author = self.pin.stored.local;
        let (_, incarnation) = self.pin.member(author)?;
        let deps = dots(epoch, &parent.positions)?;
        let seq = deps
            .iter()
            .find(|d| d.device == author)
            .map_or(0, |d| d.seq)
            .checked_add(1)
            .ok_or_else(|| invalid("Writer sequence exhausted"))?;
        Ok((
            merge::Dot {
                device: author,
                incarnation,
                epoch,
                seq,
            },
            deps,
        ))
    }
    fn prepare(
        &self,
        keys: &ItemKeys,
        seed: Option<&Digest>,
        parent: &Manifest,
        intent: &Intent,
        ops: Vec<Operation>,
        clock: Clock,
    ) -> BuildResult<Prepared> {
        let (dot, deps) = self.next_position(parent)?;
        let author = dot.device;
        let slot = Slot {
            scope: parent.scope.clone(),
            author,
            incarnation: dot.incarnation,
            sequence: dot.seq,
            operation: intent.id,
            expires: intent.expires,
        };
        let mut targets = BTreeMap::new();
        for op in &ops {
            let f = family(&op.key);
            let name = keys.name(f, &op.key.id);
            targets.insert(name, (f.to_owned(), op.key.id.clone()));
        }
        let next = self.state.merged_verified(dot, &deps, clock, ops)?;
        let required = next
            .check_changes(&self.state, clock)
            .map_err(BuildError::Validation)?;
        let history = BTreeMap::from([(dot, (clock, deps))]);
        let target_ids = targets
            .values()
            .map(|(_, id)| id.as_str())
            .collect::<BTreeSet<_>>();
        let mut groups = BTreeMap::<Digest, Vec<_>>::new();
        for (key, entries) in &next.entries {
            if !target_ids.contains(key.id.as_str()) {
                continue;
            }
            let id = keys.name(family(key), &key.id);
            if targets.contains_key(&id) {
                groups
                    .entry(id)
                    .or_default()
                    .extend(entries.iter().cloned())
            }
        }
        let mut reads = self.read_set(
            targets
                .keys()
                .copied()
                .chain(required.iter().map(|k| keys.name(family(k), &k.id)))
                .chain(
                    intent
                        .references
                        .iter()
                        .map(|k| keys.name(family(k), &k.id)),
                ),
        )?;
        if seed.is_none() {
            for read in reads.as_array_mut().unwrap() {
                let row = read.as_array_mut().unwrap();
                row[1] = crypto::item::descriptor([0; 16], [0; 16], [0; 32], false);
                if !self.directory.entries.is_empty() {
                    row[2] = array([bytes([0; 32]), uint(99999), bytes([0; 32])]);
                }
            }
        }
        let mut cost = 6;
        let mut writes = vec![];
        let mut rows = vec![];
        for read in list(&reads)? {
            let [id, old, ordinal] = tuple(read)?;
            let name = fixed(id)?;
            let Some((kind, key)) = targets.get(&name) else {
                continue;
            };
            cost += if old.is_null() || !ordinal.is_null() {
                3
            } else {
                2
            };
            let entries = groups
                .get_mut(&name)
                .ok_or_else(|| invalid("Missing resulting item"))?;
            let deleted = row_deleted(kind, entries.iter());
            if deleted {
                entries.retain(|e| e.operation.verb == Verb::Delete);
            }
            receive::check_item_clock(entries, dot, &history).map_err(BuildError::Validation)?;
            let generation = if old.is_null() || fields(old)?.3 && !deleted {
                crypto::random()?
            } else {
                fields(old)?.0
            };
            let header = ItemHeader {
                author,
                operation: intent.id,
                id: name,
                generation,
                version: crypto::random()?,
                deleted,
            };
            let payload = if deleted {
                let frontier: BTreeSet<_> = entries
                    .iter()
                    .map(|e| (e.dot.epoch, e.dot.device, e.dot.seq))
                    .collect();
                array([
                    bytes(generation),
                    array(frontier.into_iter().map(|(epoch, device, seq)| {
                        array([uint(epoch), bytes(device), uint(seq)])
                    })),
                ])
            } else {
                array(entries.iter().map(entry_value))
            };
            let (plain, padded) = item_size(kind, key, payload);
            let row = match (padded, seed) {
                (None, _) => Value::Null,
                (Some(_), Some(seed)) => keys.seal(seed, &header, &plain)?,
                (Some(size), None) => header.sized_row(keys, size),
            };
            writes.push(array([id.clone(), header.descriptor(&row)]));
            rows.push(row);
        }
        let mut packet = Prepared {
            placements: Vec::new(),
            cost,
            slot,
            clock,
            dependencies: parent.positions.clone(),
            reads,
            writes: array(writes),
            rows: array(rows),
        };
        if intent.check_splits() {
            let parents: BTreeMap<_, _> = intent.ops.iter().enumerate()
                .filter(|(_, op)| op.key.kind == "item" && op.verb == Verb::Delete
                    && next.winning().get(&op.key).is_some_and(|entry| entry.dot == dot && entry.operation.verb == Verb::Delete))
                .map(|(i, op)| (&op.key.id, i)).collect();
            if !parents.is_empty() && !packet.fits(&self.pin, 0)? {
                let edits: BTreeSet<_> = intent.ops.iter().filter(|op| op.body.is_some()).map(|op| &op.key).collect();
                for (kind, id) in targets.values() {
                    if kind != "item" { continue; }
                    let key = Key::v1("item", id);
                    if edits.contains(&key) { continue; }
                    let Some(after) = next.winning().get(&key).and_then(|row| row.operation.body.as_ref()) else { continue };
                    let Some(before) = self.state.winning().get(&key).and_then(|row| row.operation.body.as_ref()) else { continue };
                    let old: records::ItemBody = serde_json::from_slice(before).map_err(Error::from)?;
                    let Some(&index) = old.membership.parent.as_ref().and_then(|p| parents.get(p)) else { continue };
                    let new: records::ItemBody = serde_json::from_slice(after).map_err(Error::from)?;
                    if old.state == records::ItemState::Live && old.membership.parent != new.membership.parent {
                        packet.placements.push((key, before.clone(), after.clone(), index));
                    }
                }
            }
        }
        Ok(packet)
    }
}

impl Replica<'_> {
    fn sign(&self, s: &Session<'_>, p: Prepared, ticket: Value, floor: u64, now: u64) -> Result<Vec<u8>> {
        let parent = self.image.pin.manifest()?;
        let revision = parent
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Revision exhausted"))?;
        let seed = &s.client.signing;
        let key = public_key(seed);
        p.slot
            .check(&key, &ticket, &ticket, now, self.image.pin.hash(), revision)?;
        if floor < self.image.pin.floor || floor >= revision {
            return Err(invalid("Invalid collection floor"));
        }
        let mut tree = self.cache.tree.clone();
        let mut bitmap = self.image.map.bitmap.clone();
        let mut changed = BTreeSet::new();
        for write in list(&p.writes)? {
            let [id, desc] = tuple(write)?;
            let id = fixed(id)?;
            changed.insert(id);
            tree.set(id, (!fields(desc)?.3).then_some(desc))?;
        }
        for read in list(&p.reads)? {
            let [id, _, ordinal] = tuple(read)?;
            if !ordinal.is_null() && changed.contains(&fixed::<32>(id)?) {
                let n = number(&tuple::<3>(ordinal)?[1])? as usize;
                bitmap[n / 8] |= 128 >> (n % 8);
            }
        }
        let batch = Batch {
            archive_start: match self.image.queue[0].action {
                Action::Expire(start) => Some(start),
                _ => None,
            },
            ticket,
            clock: p.clock,
            floor,
            dependencies: p.dependencies,
            reads: p.reads,
            writes: p.writes,
        };
        let signed = batch.sign(seed)?;
        let transition = hash_value("batch", &signed);
        let mut positions = BTreeMap::new();
        for pos in list(&parent.positions)? {
            positions.insert(fixed::<32>(&tuple::<4>(pos)?[0])?, pos.clone());
        }
        let signer = p.slot.author;
        positions.insert(
            signer,
            array([
                bytes(signer),
                bytes(p.slot.incarnation),
                uint(p.slot.sequence),
                bytes(transition),
            ]),
        );
        let manifest = Manifest {
            scope: parent.scope,
            revision,
            positions: array(positions.into_values()),
            root: state_root(tree.root(), self.image.directory.base, &bitmap),
            transition,
            parent: Some(self.image.pin.hash()),
            signer,
        };
        let proof = manifest.proof(seed, &batch, signed)?;
        let raw = encode(&array([proof.clone(), p.rows]));
        manifest.verify_commit(&key, &batch, &raw)?;
        verify(
            &self.image.pin,
            &self.image.directory,
            Source::Cached(&self.cache),
            &[encode(&proof)],
            HeadCut {
                revision,
                hash: hash_value("manifest", &tuple::<2>(&proof)?[1]),
                floor,
            },
        )
        .map_err(|_| invalid("Invalid proposed transition"))?;
        Ok(raw)
    }
    pub(super) fn record_receipt(&mut self, value: &Value) -> Result<()> {
        let raw = self
            .image
            .attempt
            .as_ref()
            .ok_or_else(|| invalid("Missing saved commit"))?;
        let [revision, hash] = tuple(value)?;
        let proof = decode(raw, LOG_LIMIT)?;
        let [_, manifest] = tuple(&tuple::<2>(&proof)?[0])?;
        if fixed::<32>(hash)? != request_digest(raw)?
            || natural(revision)? != self.image.revision()? + 1
        {
            return Err(invalid("Wrong commit receipt"));
        }
        self.image.receipt = Some((natural(revision)?, hash_value("manifest", manifest)));
        Ok(())
    }
    fn expiry(&self, now: u64, scope: &Value, id: Group) -> Result<u64> {
        let limit = now
            .checked_add(30)
            .ok_or_else(|| invalid("Invalid relay time"))?;
        let saved: Option<Vec<u8>> =
            self.db
                .query_row("SELECT reservation FROM sync_pace", [], |row| row.get(0))?;
        if let Some(raw) = saved {
            let signed = decode(&raw, LOG_LIMIT)?;
            let [prior, _, _, _, operation, expires] = tuple(&tuple::<2>(&signed)?[0])?;
            let expires = natural(expires)?;
            if prior == scope && fixed::<16>(operation)? == id && now < expires && expires <= limit
            {
                return Ok(expires);
            }
        }
        Ok(limit)
    }
    pub fn sync(
        &mut self,
        client: &Client<'_>,
        content: &Digest,
        read: &Digest,
        seconds: u64,
        size: u64,
        local: &Workspace,
    ) -> Result<Progress> {
        self.run_sync(
            self.image.session(client, content, read, seconds, size)?,
            local,
            None,
            &mut None,
            false,
        )
    }
    pub fn periodic_sync(
        &mut self,
        client: &Client<'_>,
        content: &Digest,
        read: &Digest,
        seconds: u64,
        size: u64,
        local: &Workspace,
    ) -> Poll {
        let mut ack = None;
        let sync = self.image
            .session(client, content, read, seconds, size)
            .and_then(|s| self.run_sync(s, local, Some(&mut ack), &mut None, false));
        Poll { sync, ack }
    }
    pub fn next_send(&self) -> Option<u64> {
        self.next_send
    }
    pub fn sync_with_clock(
        &mut self,
        client: &Client<'_>,
        content: &Digest,
        read: &Digest,
        periodic: bool,
        flush: bool,
        local: &Workspace,
        sample: &mut Option<Contact>,
    ) -> Poll {
        let mut ack = None;
        self.plan_send = true;
        self.next_send = None;
        let sync = (|| {
            let seconds = match self.first_page.as_ref().map(|p| p.0).or_else(|| client.cached_time()) {
                Some(now) => now,
                None => {
                    let now = client.fresh_time()?;
                    *sample = Some(self.contact(now));
                    now
                }
            };
            let session = self.image.session(client, content, read, seconds, 128)?;
            self.run_sync(session, local, periodic.then_some(&mut ack), sample, flush)
        })();
        self.plan_send = false;
        Poll { sync, ack }
    }
    fn build(
        &self,
        s: &Session<'_>,
        intent: &Intent,
        local: &Workspace,
        now: u64,
    ) -> BuildResult<Option<Prepared>> {
        let view = if intent.action.clear() {
            let pending = self
                .image
                .queue
                .iter()
                .filter(|i| i.id != intent.id)
                .flat_map(|i| &i.ops)
                .filter(|op| family(&op.key) == "item")
                .map(|op| op.key.id.clone())
                .collect();
            Some(
                self.workspace(local)?
                    .derive_sync_archive(now.saturating_mul(1000), &pending)
                    .map_err(|e| invalid(&e.0))?,
            )
        } else {
            None
        };
        let parent = self.image.pin.manifest()?;
        let check = intent.check_splits();
        let stored = if check && self.db.table_exists(None, "records").map_err(Error::from)? { Some(self.local_workspace()?) } else { None };
        let build = |edit| self.image.build(&s.keys, Some(&s.client.signing), &parent, edit, now, check.then_some((stored.as_ref().unwrap_or(local), view.as_ref())));
        let result = build(intent);
        let accepted = matches!(result, Ok(Some(_)));
        if !matches!(intent.action, Action::Edit) || !matches!(result, Ok(Some(_)) | Err(BuildError::Validation(_))) {
            return result;
        }
        let removed = self.image.removed_roots(intent)?;
        let mut repaired = intent.clone();
        let mut changed = false;
        let mut ancestors = BTreeSet::new();
        let mut closing = Vec::new();
        let mut cycle_items = BTreeSet::new();
        for (op, before) in repaired.ops.iter_mut().zip(&mut repaired.before) {
            if op.key.kind != "item" { continue; }
            let Some(raw) = op.body.as_deref() else { continue };
            let Some(records::Body::Item(mut item)) = records::parse(&op.key, raw)? else { continue };
            let shared = self.image.state.winning().get(&op.key).and_then(|entry| entry.operation.body.as_deref());
            let former = shared.map(|raw| serde_json::from_slice::<records::ItemBody>(raw)).transpose().map_err(Error::from)?;
            let restoring = item.state == records::ItemState::Live
                && former.as_ref().is_some_and(|row| row.state == records::ItemState::Archived);
            if accepted && !restoring { continue; }
            let edit = self.image.rebased_edit(op, before.clone(), shared)?;
            let Some(merged) = edit.reapply(shared).map_err(records::ApplyError::error)? else { continue };
            let destination: records::ItemBody = serde_json::from_slice(&merged).map_err(Error::from)?;
            let inherited_restore_parent = restoring && former.as_ref().is_some_and(|row| row.membership.parent == destination.membership.parent);
            let removed_space = |row: &records::ItemBody| row.membership.parent.as_ref().and_then(|p| removed.get(p));
            let both_removed = item.state == records::ItemState::Archived
                && removed_space(&item).is_some_and(|(_, owner)| owner == &item.profile)
                && former.as_ref().and_then(removed_space).is_some_and(|(_, owner)| owner != &item.profile);
            let repair = if both_removed { Some(DestinationRepair::Archive) } else {
                self.image.destination_repair(local, &op.key.id, &destination, inherited_restore_parent)?
            };
            let Some(repair) = repair else { continue };
            if accepted && !matches!(repair, DestinationRepair::Archive) { continue; }
            if let DestinationRepair::Cycle(ids) = repair {
                cycle_items.extend(ids);
                closing.push(Operation { key: op.key.clone(), verb: op.verb, body: Some(merged) });
                continue;
            }
            if let DestinationRepair::Reattach(child) = repair {
                if child != op.key.id {
                    ancestors.insert(Key::v1("item", &child));
                } else {
                    let updated = Operation { key: op.key.clone(), verb: op.verb, body: Some(merged) };
                    let mut workspace = self.image.shared_tree(&[updated])?;
                    workspace.repair_tree();
                    if let Some(fixed) = records::project(&workspace)?.remove(&op.key) {
                        op.body = Some(fixed);
                        changed = true;
                    }
                }
                continue;
            }
            let Some(saved) = local.items.get(&op.key.id) else { continue };
            let mut keep = false;
            if let Some(former) = former {
                if item.profile != former.profile { continue; }
                let prior = before.as_deref().map(|bytes| records::parse(&op.key, bytes)).transpose()?.flatten();
                if former.state == records::ItemState::Archived
                    || !both_removed && matches!(&prior, Some(records::Body::Item(old)) if !old.same_placement(&former))
                {
                    if item.state == records::ItemState::Live && former.state == records::ItemState::Archived
                        && let Some(records::Body::Item(mut old)) = prior
                        && old.state == records::ItemState::Archived
                    {
                        old.retention = former.retention;
                        *before = Some(serde_json::to_vec(&old).map_err(Error::from)?);
                        item.retention = None;
                    } else {
                        item.retention = former.retention;
                    }
                    keep = true;
                    item.state = former.state;
                    item.source_today = former.source_today;
                    item.archived_at = former.archived_at;
                }
                item.membership = former.membership;
            } else {
                item.membership.previous_parent = item.membership.parent.take();
            }
            if !keep && item.state == records::ItemState::Live {
                item.state = records::ItemState::Archived;
                item.archived_at = Some(saved.lifecycle_changed_at);
            }
            op.body = Some(serde_json::to_vec(&item).map_err(Error::from)?);
            changed = true;
        }
        if !removed.is_empty() {
            for (op, before) in repaired.ops.iter().zip(&mut repaired.before) {
                if op.key.kind != "item" || op.verb != Verb::Put { continue; }
                let Some(raw) = self.image.state.winning().get(&op.key).and_then(|e| e.operation.body.as_deref()) else { continue };
                let Some((shared, _)) = Image::archived_with(&removed, &op.key, raw, 0)? else { continue };
                if shared.state != records::ItemState::Live { continue; }
                let Some(prior) = before.as_deref() else { continue };
                let Some(records::Body::Item(mut old)) = records::parse(&op.key, prior)? else { continue };
                old.membership = shared.membership;
                *before = Some(serde_json::to_vec(&old).map_err(Error::from)?);
                changed = true;
            }
            for (key, _, item, _) in self.image.unseen_items(intent, 0)? {
                if item.state == records::ItemState::Live { ancestors.insert(key); }
            }
        }
        if !ancestors.is_empty() || !closing.is_empty() {
            let mut workspace = self.image.shared_tree(&closing)?;
            let mut moves: BTreeMap<_, _> = closing.iter().enumerate().map(|(i, op)| (op.key.id.clone(), i)).collect();
            if !closing.is_empty() {
                for intent in &self.image.queue {
                    if !matches!(intent.action, Action::Edit) || intent.plan == Plan::Archive { continue; }
                    for (op, before) in intent.ops.iter().zip(&intent.before) {
                        if op.key.kind != "item" { continue; }
                        if let Some(next) = item_body(&op.key, op.body.as_deref())?
                            && item_body(&op.key, before.as_deref())?.and_then(|old| old.membership.parent) != next.membership.parent
                            && (!cycle_items.contains(&op.key.id) || next.membership.parent.as_ref().is_some_and(|p| cycle_items.contains(p)))
                            && let Some(item) = workspace.items.get_mut(&op.key.id)
                        {
                            item.membership = next.membership;
                            moves.insert(op.key.id.clone(), moves.len());
                        }
                    }
                }
            }
            for action in workspace.repair_tree_with_pending(&moves) {
                if let crate::model::Op::Put(crate::model::Record::Item(item)) = action
                    && cycle_items.contains(&item.id)
                {
                    ancestors.insert(Key::v1("item", &item.id));
                }
            }
            let projected = records::project(&workspace)?;
            for key in ancestors {
                if repaired.ops.iter().any(|op| op.key == key) { continue; }
                let Some(body) = projected.get(&key) else { continue };
                let Some(old) = self.image.state.winning().get(&key).and_then(|e| e.operation.body.as_ref()) else { continue };
                repaired.before.push(Some(old.clone()));
                repaired.ops.push(Operation { key, verb: Verb::Put, body: Some(body.clone()) });
                changed = true;
            }
        }
        if changed { build(&repaired) } else { result }
    }
    fn run_sync(
        &mut self,
        mut s: Session<'_>,
        local: &Workspace,
        mut ack: Option<&mut Option<AckResult>>,
        sample: &mut Option<Contact>,
        flush: bool,
    ) -> Result<Progress> {
        let client = s.client;
        let seconds = s.seconds;
        let mut retried_slot = false;
        let mut folded = None;
        loop {
            if self.anchor.is_none() || self.pins.read()? != self.anchor {
                return Err(invalid("Stale writer"));
            }
            self.import_pending()?;
            if matches!(
                self.image.recovery,
                Recovery::Normal | Recovery::Matching { .. }
            ) && let Some(progress) = self.changed_membership(&mut s)?
            {
                return Ok(progress);
            }
            if let Recovery::Matching { floor, edits, confirmed } = self.image.recovery {
                if self.pending() != edits || !confirmed && !self.image.contact.absent(&self.sample(&s, sample)?) {
                    self.stop(StopReason::ClockConflict, floor)?;
                }
                if let Some(progress) = self.match_current(&s, floor, sample)? {
                    return Ok(progress);
                }
            }
            self.ensure_running()?;
            if self.image.contact.pending.is_some() && !self.blocked_restores().is_empty() {
                match s.post(self.db, "ack", encode(&Value::Null))? {
                    Reply::Wait(t) => return Ok(Progress::Wait(t)),
                    Reply::Conflict => return Ok(Progress::NewBase),
                    Reply::Data(v) => self.receipt_time(&tuple::<2>(&v)?[0], false)?,
                }
            }
            if self.image.attempt.is_some()
                && self.image.receipt.is_none()
                && !self.due(&s, sample, false)?.is_empty()
                && let Some(progress) = self.release_attempt(&s)?
            {
                return Ok(progress);
            }
            let awaiting = self.image.receipt.is_none();
            if awaiting && let Some(raw) = &self.image.attempt {
                if let Some(mut schedule) = pace::Pace::load(self.db)?
                    && let Some(progress) =
                        schedule.check(self, &s, client.request_time(seconds)?, None, flush)?
                {
                    return Ok(progress);
                }
                match s.post_with_sender(self.db, "commit", raw.clone(), Some(self))? {
                    Reply::Wait(t) => return Ok(Progress::Wait(t)),
                    Reply::Conflict => {}
                    Reply::Data(value) => self.record_receipt(&value)?,
                }
            }
            if self.image.contact.installed.is_some()
                && self.image.contact.confirmed.is_none()
                && self.db.table_exists(None, "sync_pair_anchor")?
                && self.db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM sync_pair_anchor WHERE device=?1)",
                    [self.image.pin.stored.local], |r| r.get::<_, bool>(0),
                )?
            {
                match self.acknowledge(&s) {
                    Ok(()) => {
                        if let Some(outcome) = ack.take() { *outcome = Some(Ok(())); }
                    }
                    Err(AckError::Wait(t)) => return Ok(Progress::Wait(t)),
                    Err(AckError::Conflict) => return Ok(Progress::NewBase),
                    Err(AckError::Failed(e)) if e == crate::sync::Error::http(400) => {
                        return match self.receive(&s, sample)? {
                            Some(Progress::NewBase) if self.admission_pending() => Ok(Progress::NewBase),
                            Some(Progress::Wait(t)) => Ok(Progress::Wait(t)),
                            _ => Err(e),
                        };
                    }
                    Err(AckError::Failed(e)) => return Err(e),
                }
            }
            let received = self.receive(&s, sample);
            if awaiting && self.image.receipt.is_some() && self.anchor.is_some() {
                self.save()?;
            }
            if let Some(progress) = received? {
                return Ok(progress);
            }
            if self.image.attempt.take().is_some() {
                if let Some(first) = self.image.queue.front_mut() {
                    first.expires = 0;
                }
                self.save()?;
            }
            self.import_pending()?;
            let collected = self.image.queue.iter().flat_map(Intent::restored)
                .filter(|key| match self.image.deletion_revision(&s.keys.name(family(key), &key.id)) {
                    Some(revision) => revision <= self.image.pin.floor,
                    None => self.image.state.winning().get(key).is_some_and(|e| e.operation.verb == Verb::Delete),
                })
                .cloned().collect::<BTreeSet<_>>();
            if !collected.is_empty() {
                self.discard_restores(collected, RestoreLoss::RemoteDeletion)?;
            }
            let due = self.due(&s, sample, ack.is_some())?;
            self.discard_due(due)?;
            let floor = self.image.pin.floor;
            let mut renewal = None;
            let outcome = if let Some(outcome) = ack.take() {
                let report = self.acknowledge(&s);
                if let Err(AckError::Failed(error)) = &report
                    && matches!(error.1, crate::storage::StoreFailure::RestoredWriter | crate::storage::StoreFailure::Http(429, _))
                {
                    return Err(error.clone());
                }
                *outcome = Some(report);
                if self.anchor.is_none() || self.pins.read()? != self.anchor {
                    return Err(invalid("Stale writer"));
                }
                outcome
            } else {
                &mut renewal
            };
            if self
                .image
                .queue
                .front()
                .is_some_and(|i| matches!(i.action, Action::Expire(_) | Action::EmptySplits))
            {
                self.image.queue.pop_front();
                self.save()?;
            }
            let now = client.request_time(seconds)?;
            let mut pace = pace::Pace::load(self.db)?;
            if self.image.queue.is_empty() && !self.queue_expired(local, client, now)? {
                if let Some(schedule) = &mut pace
                    && let Some(progress) = schedule.check(self, &s, now, None, flush)?
                {
                    return Ok(progress);
                }
                return Ok(Progress::Current);
            };
            if self.accepted_contact().and_then(|at| now.checked_sub(at))
                .is_none_or(|age| age >= 28 * 86400)
            {
                match outcome.get_or_insert_with(|| {
                    self.image.contact.installed = Some(self.contact(now));
                    self.acknowledge(&s)
                }) {
                    Ok(()) => {}
                    Err(AckError::Wait(t)) => return Ok(Progress::Wait(*t)),
                    Err(AckError::Conflict) => return Ok(Progress::NewBase),
                    Err(AckError::Failed(e)) => return Err(e.clone()),
                }
            }
            if self.image.pin.floor != floor
                && self.image.queue.iter().flat_map(Intent::restored).next().is_some()
            {
                continue;
            }
            self.settle_captures(now)?;
            if let Some(schedule) = &mut pace
                && self
                    .image
                    .queue
                    .front()
                    .is_some_and(|i| !i.plan.sendable())
                && let Some(at) = schedule.observe(&self.image, now)
                && at > now && !flush
            {
                schedule.save(self.db)?;
                return Ok(schedule.wait_progress(now, at));
            }
            if folded != Some(self.image.imported)
                && self.image.queue.front().is_some_and(|i| i.can_fold_moves(0))
            {
                folded = Some(self.image.imported);
                if let Some(keys) = self.image.fold_moves(local)? {
                    self.persist(Change::Rebase(keys))?;
                }
            }
            let Some((count, mut batch, prepared)) = self.pack(&s, local, now, pace.is_some())?
            else {
                if let Some(schedule) = &mut pace {
                    schedule.observe(&self.image, now);
                    schedule.save(self.db)?;
                }
                return Ok(Progress::Current);
            };
            let Some(mut p) = prepared else {
                self.image.queue.pop_front();
                self.persist(Change::Rebase(
                    batch.ops.into_iter().map(|op| op.key).collect(),
                ))?;
                continue;
            };
            let expiry = matches!(batch.action, Action::Expire(_));
            if !p.fits(&self.image.pin, 0)? {
                if expiry {
                    self.image.queue.pop_front();
                    return Ok(Progress::Current);
                }
                self.partition(&s.keys, &p, local, now)?;
                continue;
            }
            let cost = p.cost;
            if expiry {
                let mut temporary = pace::Pace::default();
                let schedule = pace.as_mut().unwrap_or(&mut temporary);
                if let Some(progress) = schedule.check(self, &s, now, Some(cost), flush)? {
                    self.image.queue.pop_front();
                    if let Progress::Wait(at) = progress {
                        self.image.expiry_retry = at;
                        self.persist_checked(Change::Control, |tx| {
                            pace.as_ref().map_or(Ok(()), |schedule| schedule.save(tx))
                        })?;
                        continue;
                    }
                    return Ok(progress);
                }
            } else if let Some(schedule) = &mut pace
                && let Some(progress) = schedule.check(self, &s, now, Some(cost), flush)?
            {
                return Ok(progress);
            }
            if batch.expires <= now {
                batch.expires = self.expiry(now, &self.image.pin.manifest()?.scope, batch.id)?;
                p.slot.expires = batch.expires;
            }
            if count > 1 {
                batch.plan = Plan::Packed;
                self.image.queue.drain(..count);
                self.image.queue.push_front(batch);
                self.save()?;
            } else {
                self.image.queue[0].expires = batch.expires;
            }
            let signed = p.slot.sign(&client.signing)?;
            let reservation = s.post_with_sender(self.db, "slot", encode(&signed), Some(self));
            if matches!(&reservation, Err(e) if *e == crate::sync::Error::http(400)) {
                let prior = self.image.pin.hash();
                if let Some(progress) = self.receive(&s, sample)? {
                    return Ok(progress);
                }
                if self.image.pin.hash() != prior {
                    continue;
                }
            }
            let reply = match reservation? {
                Reply::Wait(t) => return Ok(Progress::Wait(t)),
                Reply::Conflict if !retried_slot => {
                    retried_slot = true;
                    continue;
                }
                Reply::Conflict => return Err(invalid("Writer sequence rejected")),
                Reply::Data(v) => v,
            };
            let [ticket, parent, floor] = tuple(&reply)?;
            if tuple::<6>(ticket)?[0] != signed {
                return Err(invalid("Mismatched reservation"));
            }
            if hash_value("manifest", parent) != self.image.pin.hash() {
                if let Some(progress) = self.receive(&s, sample)? {
                    return Ok(progress);
                }
                let ids = list(&p.reads)?
                    .iter()
                    .map(|v| fixed(&tuple::<3>(v)?[0]))
                    .collect::<Result<Vec<_>>>()?;
                if self.image.read_set(ids.into_iter())? != p.reads
                    || self
                        .image
                        .queue
                        .front()
                        .is_none_or(|i| i.id != p.slot.operation || !matches!(i.action, Action::Edit) || i.check_splits() || i.deletes_space() || i.plan == Plan::Archive)
                    || hash_value("manifest", parent) != self.image.pin.hash()
                {
                    if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
                        return Ok(Progress::Wait(t));
                    }
                    continue;
                }
            }
            let relay_floor = number(floor)?;
            let local_floor = self.image.pin.floor;
            if relay_floor != local_floor && list(&p.reads)?.iter().any(|read| {
                let Ok([id, old, _]) = tuple(read) else { return false };
                let Ok(id) = fixed(id) else { return false };
                if relay_floor < local_floor {
                    return old.is_null() && self.image.pin.deletions().get(&id)
                        .is_some_and(|(_, rev)| *rev > relay_floor);
                }
                !old.is_null() && self.image.deletion_revision(&id)
                    .is_some_and(|rev| rev > local_floor && rev <= relay_floor)
            }) {
                if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
                    return Ok(Progress::Wait(t));
                }
                if relay_floor < local_floor {
                    return Err(invalid("Waiting for deletion collection"));
                }
                let reply = match s.post(self.db, "ack", encode(&Value::Null))? {
                    Reply::Data(v) => v,
                    Reply::Wait(t) => return Ok(Progress::Wait(t)),
                    Reply::Conflict => return Err(invalid("Collection boundary unavailable")),
                };
                self.image.pin.collect(&tuple::<2>(&reply)?[1])?;
                if self.image.pin.floor < relay_floor {
                    return Err(invalid("Unverified collection floor"));
                }
                self.persist(Change::Evidence)?;
                continue;
            }
            if matches!(self.image.queue[0].action, Action::Expire(_)) {
                let queued = self.image.queue.len();
                self.import_pending()?;
                if self.image.queue.len() != queued {
                    if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
                        return Ok(Progress::Wait(t));
                    }
                    continue;
                }
            }
            let [_, _, issued, expires, _, _] = tuple::<6>(ticket)?;
            let expires = natural(expires)?;
            if expires <= client.request_time(seconds)? {
                continue;
            }
            let mut signing_time = client.request_time(seconds)?;
            if number(issued)? > signing_time {
                signing_time = client.fresh_time()?;
            }
            let guard = if self.image.queue[0].check_splits() {
                if expires <= signing_time {
                    continue;
                }
                let id = self.image.queue[0].id;
                let imported = self.image.imported;
                let old = self.anchor.take();
                let tx = Transaction::new_unchecked(self.db, TransactionBehavior::Immediate)?;
                self.image.import_pending(&tx)?;
                if self.image.imported != imported || self.image.queue.front().map(|intent| intent.id) != Some(id) {
                    tx.rollback()?;
                    self.anchor = old;
                    if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
                        return Ok(Progress::Wait(t));
                    }
                    continue;
                }
                Some((tx, old))
            } else { None };
            self.image.attempt = Some(self.sign(&s, p, ticket.clone(), relay_floor.max(local_floor), signing_time)?);
            if let Some(schedule) = &mut pace {
                schedule.sent(self.db, now, cost, expiry)?;
            }
            if let Some((tx, old)) = guard {
                self.persist_transaction(tx, old, Change::Control, None, |_| Ok(()), None, None)?;
            } else {
                self.save()?;
            }
        }
    }
}

mod plan;
pub(in crate::sync) use plan::import_conflict;
impl Prepared {
    fn fits(&self, pin: &StatePin, margin: usize) -> Result<bool> {
        Ok(list(&self.reads)?.len() <= 2048
            && !list(&self.rows)?.iter().any(Value::is_null)
            && pin.fits_day(self.cost)?
            && [&self.reads, &self.writes, &self.rows]
                .iter()
                .map(|v| encode(v).len())
                .sum::<usize>()
                + self.overhead()
                + margin
                <= LOG_LIMIT)
    }
    fn overhead(&self) -> usize {
        1024 + 2 * encode(&self.dependencies).len()
    }
}
impl Intent {
    fn deletes_space(&self) -> bool {
        self.ops.iter().any(|op| op.key.kind == "space" && op.verb == Verb::Delete)
    }

    fn can_fold_moves(&self, index: usize) -> bool {
        matches!(self.action, Action::Edit) && self.expires == 0
            && (self.plan == Plan::Open || index == 0 && self.plan == Plan::Packed)
    }

    pub(super) fn combine(&mut self, next: &Intent) -> bool {
        if !matches!(next.plan, Plan::Open)
            || !matches!(next.action, Action::Edit)
            || next.expires != 0
            || self.ops.len() + next.ops.len() > 2048
        {
            return false;
        }
        for (op, before) in next.ops.iter().zip(&next.before) {
            if let Some(prev) = self.ops.iter().find(|p| p.key == op.key)
                && (op.verb != Verb::Put || prev.verb == Verb::Delete || prev.body != *before && !restores_tab(op, before))
            {
                return false;
            }
        }
        for (old, (op, before)) in next.ops.iter().zip(&next.before).enumerate() {
            let new = if let Some(i) = self.ops.iter().position(|p| p.key == op.key) {
                self.ops[i].body = op.body.clone();
                if restores_tab(op, before) { self.before[i].clone_from(before); }
                i
            } else {
                self.ops.push(op.clone());
                self.before.push(before.clone());
                self.ops.len() - 1
            };
            self.inherit_edits(next, old, new);
        }
        self.references.extend_from_slice(&next.references);
        true
    }
}

#[test]
fn combine_requires_the_previous_value_as_the_next_precondition() {
    let mut first = Intent {
        id: [1; 16],
        history: BTreeMap::new(),
        edits: BTreeMap::from([([1; 16], BTreeSet::from([0]))]),
        plan: Plan::Open,
        action: Action::Edit,
        local: BTreeMap::new(),
        expires: 0,
        references: vec![],
        ops: vec![Operation {
            key: Key::v1("future", "one"),
            verb: Verb::Put,
            body: Some(b"true".to_vec()),
        }],
        before: vec![None],
    };
    let mut next = first.clone();
    next.id = [2; 16];
    next.before[0] = Some(b"false".to_vec());
    assert!(!first.combine(&next));
    next.before[0] = first.ops[0].body.clone();
    assert!(first.combine(&next));
}

#[test]
fn clear_packet_includes_the_last_pane_and_parent_at_the_limit() -> Result<()> {
    use crate::sync::transport::{Request, Response, Transport};
    struct Offline;
    impl Transport for Offline {
        fn execute(&self, _: Request) -> Result<Response> { unreachable!() }
    }
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://left.test").unwrap();
    let x = ws.selected("w").unwrap().to_owned();
    let (_, pair) = ws.add_split_pane(&x, crate::model::SplitSide::Right).unwrap();
    ws.archive_item(&x).unwrap();
    ws.archive_item(&pair.pane).unwrap();
    let seed = [45; 32];
    let client = Client::new(&Offline, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new(seed))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let mut parent = mac.image.pin.manifest()?;
    mac.queue_workspace(&Workspace::default(), &ws)?;
    mac.settle_captures(now)?;
    let publish = mac.image.queue.pop_front().unwrap();
    let (dot, deps) = mac.image.next_position(&parent)?;
    let (clock, ops) = mac.image.operations(&session.keys, &publish, now, None)?;
    mac.image.state.merge_verified(dot, &deps, clock, ops)?;
    parent.positions = array([array([bytes(dot.device), bytes(dot.incarnation), uint(dot.seq), bytes([0; 32])])]);
    mac.image.pin.stored.signed = encode(&parent.sign(&seed)?);
    mac.image.queue_clear(&[x, pair.pane], &ws)?;
    let packet = mac.build(&session, &mac.image.queue[0], &ws, now + 1)?.unwrap();
    assert_eq!(list(&packet.writes)?.len(), 3);
    let used = packet.overhead() + encode(&packet.reads).len() + encode(&packet.writes).len() + encode(&packet.rows).len();
    let remaining = LOG_LIMIT.checked_sub(used).unwrap();
    assert!(packet.fits(&mac.image.pin, remaining)?);
    assert!(!packet.fits(&mac.image.pin, remaining + 1)?);
    Ok(())
}

#[cfg(test)]
fn removed_space_workspace() -> (Workspace, Key) {
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://wanted.test").unwrap();
    let key = Key::v1("item", ws.selected("w").unwrap());
    (ws, key)
}

#[test]
fn preview_live_row_under_removed_arc_root_has_one_archive_time() -> Result<()> {
    let (ws, key) = removed_space_workspace();
    let (imported, _) = crate::import::arc_sidebar(
        include_str!("../../../tests/fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None,
    ).unwrap();
    let gone = imported.spaces.iter().find(|s| s.id == "space-work").unwrap();
    let mut ops = vec![];
    for (k, mut body) in records::project(&ws)? {
        if k == key {
            let mut item: records::ItemBody = serde_json::from_slice(&body)?;
            item.membership.parent = Some(gone.today.clone());
            body = serde_json::to_vec(&item)?;
            item.retention = Some(1);
            ops.extend(records::expand(&Operation {
                key: Key::v1("item", "stale-retention"), verb: Verb::Create, body: Some(serde_json::to_vec(&item)?),
            }, None)?);
        }
        ops.extend(records::expand(&Operation { key: k, verb: Verb::Create, body: Some(body) }, None)?);
    }
    let mut state = State::default();
    let dot = merge::Dot { epoch: 1, device: [3; 32], incarnation: [4; 16], seq: 1 };
    let clock = Clock { millis: 12345, counter: 0, device: dot.device };
    state.merge_verified(dot, &[], clock, ops)?;
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.image.state = state;
    for (n, received) in [11, 99999, 500000].into_iter().enumerate() {
        let mut local = ws.clone();
        if n == 0 {
            let container = imported.items[&gone.today].clone();
            local.items.insert(container.id.clone(), container);
        } else if n == 2 {
            local.items.remove(&key.id);
        }
        if let Some(tab) = local.items.get_mut(&key.id) { tab.lifecycle_changed_at = received; }
        let view = mac.workspace(&local)?;
        assert!(view.is_archived(&key.id), "Mac {n}");
        assert_eq!(view.items[&key.id].lifecycle_changed_at, clock.millis);
        assert_eq!(view.items[&key.id].membership.parent, None);
        assert_eq!(mac.workspace(&view)?.items[&key.id], view.items[&key.id]);
        assert!(view.is_archived("stale-retention"));
        assert!(mac.archive_retention(&view, received)?.deadlines.is_empty());
    }
    let view = mac.workspace(&ws)?;
    let mut restored = view.clone();
    restored.restore_item("w", &key.id).unwrap();
    let restore = changes(&view, &restored, &BTreeSet::new(), None)?.unwrap();
    let keys = ItemKeys::new(&[2; 32], [42; 16], 1);
    let (clock, ops) = mac.image.operations(&keys, &restore, 100, None)?;
    let (next, _) = mac.image.next_position(&mac.image.pin.manifest()?)?;
    mac.image.state.merge_verified(next, &[dot], clock, ops)?;
    for local in [&view, &restored, &ws] {
        let after = mac.workspace(local)?;
        assert!(!after.is_archived(&key.id));
        assert_eq!(after.items[&key.id].membership.parent.as_deref(), Some("home:today"));
    }
    Ok(())
}

#[test]
fn restore_rebased_onto_removed_space_preserves_the_shared_archive() -> Result<()> {
    use crate::sync::transport::{Request, Response, Transport};
    struct Offline;
    impl Transport for Offline {
        fn execute(&self, _: Request) -> Result<Response> { unreachable!() }
    }
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let (local, key) = removed_space_workspace();
    let mut before = local.clone();
    before.archive_item(&key.id).unwrap();
    let mut shared = before.clone();
    let tab = shared.items.get_mut(&key.id).unwrap();
    tab.membership.parent = Some("arc-list-42".into());
    tab.lifecycle_changed_at = 12345;
    let seed = [45; 32];
    let client = Client::new(&Offline, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new(seed))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let mut parent = mac.image.pin.manifest()?;
    mac.queue_workspace(&Workspace::default(), &shared)?;
    mac.settle_captures(now)?;
    let mut publish = mac.image.queue.pop_front().unwrap();
    let op = publish.ops.iter_mut().find(|op| op.key == key).unwrap();
    let mut archived: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
    archived.retention = Some(12345);
    op.body = Some(serde_json::to_vec(&archived)?);
    let (dot, deps) = mac.image.next_position(&parent)?;
    let (clock, ops) = mac.image.operations(&session.keys, &publish, now, None)?;
    mac.image.state.merge_verified(dot, &deps, clock, ops)?;
    parent.positions = array([array([bytes(dot.device), bytes(dot.incarnation), uint(dot.seq), bytes([0; 32])])]);
    mac.image.pin.stored.signed = encode(&parent.sign(&seed)?);
    let mut restore = changes(&before, &local, &BTreeSet::new(), None)?.unwrap();
    for i in (0..restore.ops.len()).rev() { if restore.ops[i].key != key { restore.remove_op(i); } }
    assert_eq!(restore.ops.len(), 1);
    restore.action = Action::Edit;
    let packet = mac.build(&session, &restore, &local, now + 1)?.unwrap();
    let [id, descriptor] = tuple(&list(&packet.writes)?[0])?;
    let (generation, version, _, deleted) = fields(descriptor)?;
    let header = ItemHeader { author: dot.device, operation: restore.id, id: fixed(id)?, generation, version, deleted };
    let row = session.keys.open(&public_key(&seed), &header, &list(&packet.rows)?[0])?;
    let [_, _, entries] = tuple(&row)?;
    let (next, deps) = mac.image.next_position(&parent)?;
    let entries = list(entries)?.iter().map(receive::parse_entry).collect::<Result<Vec<_>>>()?;
    let ops = entries.into_iter().filter(|e| e.dot == next).map(|e| e.operation).collect();
    mac.image.state.merge_verified(next, &deps, packet.clock, ops)?;
    let item: records::ItemBody = serde_json::from_slice(mac.image.state.winning()[&key].operation.body.as_ref().unwrap())?;
    assert_eq!((item.state, item.archived_at, item.retention), (records::ItemState::Archived, Some(12345), None));
    Ok(())
}

#[test]
fn deleting_folder_places_its_new_shared_child_in_today() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let (mut local, tab) = removed_space_workspace();
    let pinned = local.spaces[0].pinned.clone();
    let today = local.spaces[0].today.clone();
    local.create_folder("folder", "Folder", &pinned, 0, &[]).unwrap();
    let mut shared = local.clone();
    shared.items.get_mut(&tab.id).unwrap().membership.parent = Some("folder".into());
    let mut deleted = local.clone();
    deleted.delete_folder("folder").unwrap();
    let keys = ItemKeys::new(&[1; 32], [42; 16], 1);
    let now = 1_800_000_000;
    let publish = changes(&Workspace::default(), &shared, &BTreeSet::new(), None)?.unwrap();
    let (clock, ops) = mac.image.operations(&keys, &publish, now, None)?;
    let (mut dot, deps) = mac.image.next_position(&mac.image.pin.manifest()?)?;
    mac.image.state.merge_verified(dot, &deps, clock, ops)?;
    let remove = changes(&local, &deleted, &BTreeSet::new(), None)?.unwrap();
    let mut clear = remove.clone();
    clear.action = Action::ConfirmedClear;
    let (_, skipped) = mac.image.operations(&keys, &clear, now + 1, Some((&deleted, Some(&shared))))?;
    assert!(skipped.is_empty());
    let (clock, ops) = mac.image.operations(&keys, &remove, now + 1, Some((&Workspace::default(), None)))?;
    let prior = dot;
    dot.seq += 1;
    let next = mac.image.state.merged_verified(dot, &[prior], clock, ops)?;
    next.check_changes(&mac.image.state, clock)?;
    let view = next.workspace(&deleted)?;
    assert!(!view.items.contains_key("folder"));
    assert_eq!(view.items[&tab.id].membership.parent.as_ref(), Some(&today));
    assert!(!view.is_archived(&tab.id));
    Ok(())
}

#[cfg(test)]
mod keep_local_test;

#[cfg(test)]
struct OfflineSend;

#[cfg(test)]
impl crate::sync::transport::Transport for OfflineSend {
    fn execute(&self, _: crate::sync::transport::Request) -> Result<crate::sync::transport::Response> {
        unreachable!()
    }
}

#[cfg(test)]
fn apply_shared_edit(mac: &mut Replica<'_>, keys: &ItemKeys, edit: &Intent, now: u64) -> Result<()> {
    let mut manifest = mac.image.pin.manifest()?;
    let (dot, deps) = mac.image.next_position(&manifest)?;
    let (clock, ops) = mac.image.operations(keys, edit, now, None)?;
    mac.image.state.merge_verified(dot, &deps, clock, ops)?;
    manifest.positions = array([array([bytes(dot.device), bytes(dot.incarnation), uint(dot.seq), bytes([0; 32])])]);
    mac.image.pin.stored.signed = encode(&manifest.sign(&[45; 32])?);
    Ok(())
}

#[cfg(test)]
fn sent_entries(packet: &Prepared, keys: &ItemKeys, name: Digest) -> Result<Vec<merge::Entry>> {
    for (write, row) in list(&packet.writes)?.iter().zip(list(&packet.rows)?) {
        let [id, descriptor] = tuple(write)?;
        if fixed::<32>(id)? != name { continue; }
        let (generation, version, _, deleted) = fields(descriptor)?;
        let header = ItemHeader { author: packet.slot.author, operation: packet.slot.operation, id: fixed(id)?, generation, version, deleted };
        let opened = keys.open(&public_key(&[45; 32]), &header, row)?;
        let [_, _, values] = tuple(&opened)?;
        return list(values)?.iter().map(receive::parse_entry).collect();
    }
    Err(invalid("Missing sent item"))
}

#[cfg(test)]
fn sent_item(packet: &Prepared, keys: &ItemKeys, id: &str) -> Result<records::ItemBody> {
    let mut state = State::default();
    for entry in sent_entries(packet, keys, keys.name("item", id))? {
        state.entries.entry(entry.operation.key.clone()).or_default().push(entry);
    }
    Ok(serde_json::from_slice(state.winning()[&Key::v1("item", id)].operation.body.as_ref().unwrap())?)
}

#[test]
fn shortcut_reset_sends_the_newer_value_unchanged() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let keys = ItemKeys::new(&[1; 32], [42; 16], 1);
    let mut local = Workspace::default();
    local.set_key_binding("new_tab", None).unwrap();
    let mut publish = changes(&Workspace::default(), &local, &BTreeSet::new(), None)?.unwrap();
    let key = Key::v1("key_binding", "new_tab");
    let newer = Key { schema: 2, ..key.clone() };
    publish.ops.push(Operation {
        key: newer.clone(), verb: Verb::Put, body: Some(br#"{ "key": "F5" }"#.to_vec()),
    });
    publish.before.push(None);
    apply_shared_edit(&mut mac, &keys, &publish, 100)?;
    let mut reset = local.clone();
    reset.reset_all_key_bindings();
    let edit = changes(&local, &reset, &BTreeSet::new(), None)?.unwrap();
    let packet = mac.image.build(&keys, Some(&[45; 32]), &mac.image.pin.manifest()?, &edit, 101, None)?.unwrap();
    assert!(!fields(&tuple::<2>(&list(&packet.writes)?[0])?[1])?.3);
    let entries = sent_entries(&packet, &keys, keys.name(&key.kind, &key.id))?;
    assert!(entries.contains(&mac.image.state.entries[&newer][0]));
    assert!(entries.iter().any(|e| e.operation.key == key && e.operation.verb == Verb::Delete));
    Ok(())
}

#[test]
fn staged_pane_placement_skips_a_split_spared_by_clear() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (mut shared, tab) = removed_space_workspace();
    let (_, pair) = shared.add_split_pane(&tab.id, crate::model::SplitSide::Right).unwrap();
    let concurrent_pane = shared.items[&pair.pane].clone();
    shared.archive_item(&pair.split).unwrap();
    for n in 0..200 {
        let mut pane = concurrent_pane.clone();
        pane.id = format!("late-pane-{n}");
        pane.title = Some("a".repeat(8192));
        shared.items.insert(pane.id.clone(), pane);
    }
    let initial = changes(&Workspace::default(), &shared, &BTreeSet::new(), None)?.unwrap();
    apply_shared_edit(&mut mac, &session.keys, &initial, now)?;
    mac.image.queue_clear(std::slice::from_ref(&pair.split), &shared)?;
    let deletion = mac.image.queue[0].clone();
    let packet = mac.build(&session, &deletion, &shared, now + 1)?.unwrap();
    mac.partition(&session.keys, &packet, &shared, now + 1)?;
    let placement = mac.image.queue[0].clone();
    assert!(placement.plan == Plan::Archive);
    assert!(mac.build(&session, &placement, &shared, now + 1)?.is_some());
    let mut restored = shared.clone();
    restored.restore_item("w", &pair.split).unwrap();
    let restore = changes(&shared, &restored, &BTreeSet::new(), None)?.unwrap();
    apply_shared_edit(&mut mac, &session.keys, &restore, now + 2)?;
    assert!(mac.build(&session, &placement, &restored, now + 2)?.is_none());
    mac.image.exclude_clear(&BTreeSet::from([pair.split]))?;
    apply_shared_edit(&mut mac, &session.keys, &changes(&restored, &shared, &BTreeSet::new(), None)?.unwrap(), now + 3)?;
    assert!(mac.build(&session, &placement, &shared, now + 3)?.is_none());
    Ok(())
}

#[test]
fn pending_move_keeps_the_open_selected_tab_after_folder_deletion() -> Result<()> {
    use crate::model::Lifecycle;
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    db.execute_batch("CREATE TABLE records(kind TEXT,id TEXT,body TEXT,PRIMARY KEY(kind,id));
        CREATE TABLE journal(kind TEXT,id TEXT,body TEXT);")?;
    db.execute_batch(crate::sync::store::SCHEMA)?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (mut original, tab) = removed_space_workspace();
    original.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
    original.items.get_mut(&tab.id).unwrap().lifecycle = Lifecycle::Open;
    let initial = changes(&Workspace::default(), &original, &BTreeSet::new(), None)?.unwrap();
    apply_shared_edit(&mut mac, &session.keys, &initial, now)?;
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &original.to_ops(), false)?;
    tx.commit()?;
    mac.persist(Change::Install)?;
    let mut moved = original.clone();
    moved.move_item(&tab.id, "folder", 0, false).unwrap();
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &moved.to_ops(), false)?;
    tx.commit()?;
    mac.queue_workspace(&original, &moved)?;
    let mut deleted = original.clone();
    deleted.delete_folder("folder").unwrap();
    let removal = changes(&original, &deleted, &BTreeSet::new(), None)?.unwrap();
    let old = mac.image.state.clone();
    apply_shared_edit(&mut mac, &session.keys, &removal, now + 1)?;
    let receive = |mac: &mut Replica<'_>, old: &State, released| {
        mac.persist(Change::Receive { rotated: false, state: old, map: &mac.image.map.clone(),
            released, local_deletions: BTreeMap::new(), foreign: BTreeSet::new(), removed: 0 })
    };
    receive(&mut mac, &old, BTreeSet::new())?;
    let check = |ws: &Workspace| {
        assert_eq!(ws.items[&tab.id].membership.parent.as_deref(), Some("home:today"));
        assert_eq!(ws.items[&tab.id].lifecycle, Lifecycle::Open);
        assert_eq!(ws.selected("w"), Some(tab.id.as_str()));
    };
    let local = crate::storage::load(&db)?;
    check(&local);
    let edit = mac.image.queue.pop_front().unwrap();
    let packet = mac.build(&session, &edit, &local, now + 2)?.unwrap();
    let old = mac.image.state.clone();
    let mut manifest = mac.image.pin.manifest()?;
    let (dot, deps) = mac.image.next_position(&manifest)?;
    let entries = sent_entries(&packet, &session.keys, session.keys.name("item", &tab.id))?;
    let ops = entries.into_iter().filter(|entry| entry.dot == dot).map(|entry| entry.operation).collect();
    mac.image.state.merge_verified(dot, &deps, packet.clock, ops)?;
    manifest.positions = array([array([bytes(dot.device), bytes(dot.incarnation), uint(dot.seq), bytes([0; 32])])]);
    mac.image.pin.stored.signed = encode(&manifest.sign(&[45; 32])?);
    receive(&mut mac, &old, BTreeSet::from([tab.clone()]))?;
    check(&crate::storage::load(&db)?);
    let reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.pending(), 0);
    check(&reopened.local_workspace()?);
    Ok(())
}

#[test]
fn moving_a_tab_after_its_destination_folder_was_deleted_sends_today() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (mut original, tab) = removed_space_workspace();
    original.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
    let mut deleted = original.clone();
    deleted.delete_folder("folder").unwrap();
    let mut moved = original.clone();
    moved.move_item(&tab.id, "folder", 0, false).unwrap();
    for (i, (before, after)) in [(&Workspace::default(), &original), (&original, &deleted)].into_iter().enumerate() {
        apply_shared_edit(&mut mac, &session.keys, &changes(before, after, &BTreeSet::new(), None)?.unwrap(), now + i as u64)?;
    }
    let edit = changes(&original, &moved, &BTreeSet::new(), None)?.unwrap();
    let packet = mac.build(&session, &edit, &moved, now + 2)?.unwrap();
    let item = sent_item(&packet, &session.keys, &tab.id)?;
    assert_eq!(item.state, records::ItemState::Live);
    assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
    db.execute("INSERT INTO sync_pace(slot,retry,times) VALUES(1,0,x'80')", [])?;
    let mut held = edit;
    held.plan = Plan::Validation;
    mac.image.queue.push_back(held);
    let (_, _, packet) = mac.pack(&session, &moved, now + 3, false)?.unwrap();
    let item = sent_item(&packet.unwrap(), &session.keys, &tab.id)?;
    assert_eq!(item.state, records::ItemState::Live);
    assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
    Ok(())
}

#[test]
fn deleting_the_visible_space_before_the_foreign_space_keeps_archive_retention() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (mut shared, tab) = removed_space_workspace();
    shared.profile_bindings.insert("Profile 1".into(), crate::model::ProfileId([5; 16]));
    shared.profile_names.insert("Profile 1".into(), crate::model::ProfileName { name: "Work".into(), user_renamed: true });
    for (space, directory) in [("moving", "Profile 1"), ("else", "Default")] {
        for op in shared.create_space_in_profile_ops(space, space, directory).unwrap() { shared.apply(&op); }
    }
    shared.create_folder("other-folder", "Other", "home:pinned", 0, &[]).unwrap();
    shared.items.get_mut("other-folder").unwrap().membership.parent = Some("moving:pinned".into());
    shared.items.get_mut(&tab.id).unwrap().membership.parent = Some("moving:today".into());
    let initial = changes(&Workspace::default(), &shared, &BTreeSet::new(), None)?.unwrap();
    apply_shared_edit(&mut mac, &session.keys, &initial, now)?;
    let mut local = mac.workspace(&shared)?;
    assert_eq!(local.items[&tab.id].membership.parent.as_deref(), Some("home:today"));
    let before = local.clone();
    local.move_item(&tab.id, "home:pinned", 0, false).unwrap();
    mac.queue_workspace(&before, &local)?;
    for space in ["home", "moving"] {
        let before = local.clone();
        local.delete_space(space).unwrap();
        mac.queue_workspace(&before, &local)?;
    }
    mac.settle_captures(now + 1)?;
    let (_, batch, packet) = mac.pack(&session, &local, now + 1, true)?.unwrap();
    assert!(batch.ops.iter().any(|op| op.key == Key::v1("space", "home") && op.verb == Verb::Delete));
    let item = sent_item(&packet.unwrap(), &session.keys, &tab.id)?;
    assert_eq!(item.state, records::ItemState::Archived);
    assert_eq!(item.retention, Some((now + 1) * 1000));
    Ok(())
}

#[cfg(test)]
fn interrupted_container_deletion(split: bool) -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (mut local, tab) = removed_space_workspace();
    local.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
    if split {
        local.items.get_mut("folder").unwrap().kind = crate::model::ItemKind::Split {
            orientation: crate::model::Orientation::Horizontal, width_factors: vec![],
        };
    }
    let mut shared = local.clone();
    for i in 0..200 {
        let mut child = local.items[&tab.id].clone();
        child.id = format!("child-{i}");
        child.title = Some("a".repeat(8192));
        child.membership.parent = Some("folder".into());
        shared.items.insert(child.id.clone(), child);
    }
    apply_shared_edit(&mut mac, &session.keys, &changes(&Workspace::default(), &shared, &BTreeSet::new(), None)?.unwrap(), now)?;
    let mut deleted = local.clone();
    deleted.items.remove("folder");
    mac.queue_workspace(&local, &deleted)?;
    let mut partial = false;
    while let Some(intent) = mac.image.queue.front().cloned() {
        assert!(intent.plan.sendable(), "deletion is held");
        let packet = mac.build(&session, &intent, &local, now + 1)?.unwrap();
        if !packet.fits(&mac.image.pin, 0)? {
            mac.partition(&session.keys, &packet, &local, now + 1)?;
            continue;
        }
        let manifest = mac.image.pin.manifest()?;
        let (dot, deps) = mac.image.next_position(&manifest)?;
        let (clock, ops) = mac.image.operations(&session.keys, &intent, now + 1, Some((&deleted, None)))?;
        mac.image.state.merge_verified(dot, &deps, clock, ops)?;
        let mut manifest = manifest;
        manifest.positions = array([array([bytes(dot.device), bytes(dot.incarnation), uint(dot.seq), bytes([0; 32])])]);
        mac.image.pin.stored.signed = encode(&manifest.sign(&[45; 32])?);
        mac.image.queue.pop_front();
        let view = mac.workspace(&deleted)?;
        let remaining = view.children("folder").len();
        if remaining > 0 {
            assert!(view.items.contains_key("folder"));
            assert_eq!(remaining + view.children("home:today").len(), 201);
            if !partial && remaining < 200 {
                mac.persist(Change::Install)?;
                mac = Replica::open(&db, &pins)?;
                partial = true;
            }
        } else if !view.items.contains_key("folder") {
            assert_eq!(view.children("home:today").len(), 201);
        }
    }
    assert!(partial);
    assert!(!mac.workspace(&deleted)?.items.contains_key("folder"));
    Ok(())
}

#[test]
fn oversized_folder_deletion_sends_children_before_removing_the_folder() -> Result<()> {
    interrupted_container_deletion(false)
}

#[test]
fn oversized_split_deletion_sends_panes_before_removing_the_split() -> Result<()> {
    interrupted_container_deletion(true)
}

#[test]
fn a_move_waits_for_its_oversized_new_folder() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    db.execute("INSERT INTO sync_pace(slot,retry,times) VALUES(1,0,x'80')", [])?;
    let mut mac = Replica::open(&db, &pins)?;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let now = 1_800_000_000;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let (original, tab) = removed_space_workspace();
    apply_shared_edit(&mut mac, &session.keys, &changes(&Workspace::default(), &original, &BTreeSet::new(), None)?.unwrap(), now)?;
    let mut moved = original.clone();
    moved.create_folder("large", &"x".repeat(LOG_LIMIT), "home:pinned", 0, &[]).unwrap();
    moved.move_item(&tab.id, "large", 0, false).unwrap();
    mac.queue_workspace(&original, &moved)?;
    let mut held = false;
    for _ in 0..6 {
        let Some((_, _, packet)) = mac.pack(&session, &moved, now + 1, false)? else {
            held = true;
            break;
        };
        let packet = packet.unwrap();
        assert!(!packet.fits(&mac.image.pin, 0)?, "published a move before its folder");
        mac.partition(&session.keys, &packet, &moved, now + 1)?;
    }
    assert!(held && mac.pending() > 0);
    let view = mac.workspace(&original)?;
    assert_eq!(view.items[&tab.id].membership.parent.as_deref(), Some("home:today"));
    assert!(!view.is_archived(&tab.id));
    Ok(())
}

#[test]
fn publishing_tabs_builds_one_reference_index_per_batch() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mac = Replica::open(&db, &pins)?;
    let (mut local, tab) = removed_space_workspace();
    local.create_tab("w", "https://other.test").unwrap();
    let edit = changes(&Workspace::default(), &local, &BTreeSet::new(), None)?.unwrap();
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], 1_800_000_000, 128)?;
    merge::REFERENCE_BUILDS.set(0);
    let packet = mac.build(&session, &edit, &local, session.seconds)?.unwrap();
    sent_item(&packet, &session.keys, &tab.id)?;
    sent_item(&packet, &session.keys, local.selected("w").unwrap())?;
    assert_eq!(merge::REFERENCE_BUILDS.get(), 1);
    Ok(())
}

#[cfg(test)]
fn tab_receipt(mac: &mut Replica<'_>, before: &Workspace, local: &Workspace) -> Result<(ItemKeys, Value)> {
    let now = 1_800_000_000;
    let client = Client::new(&OfflineSend, "https://example.com", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
    let mut edit = changes(before, local, &BTreeSet::new(), None)?.unwrap();
    edit.expires = now + 30;
    mac.image.queue.push_back(edit);
    let packet = mac.build(&session, &mac.image.queue[0], local, now)?.unwrap();
    let revision = mac.image.revision()? + 1;
    let ticket = packet.slot.ticket(&packet.slot.sign(&client.signing)?, [3; 16], now, mac.image.pin.hash(), revision)?;
    let raw = mac.sign(&session, packet, ticket, mac.image.pin.floor, now)?;
    let receipt = array([uint(revision), bytes(request_digest(&raw)?)]);
    let commit = decode(&raw, LOG_LIMIT)?;
    mac.image.attempt = Some(raw);
    mac.save()?;
    mac.record_receipt(&receipt)?;
    Ok((session.keys, commit))
}

#[test]
fn receiving_successive_tab_edits_reuses_verified_references() -> Result<()> {
    use rand::{Rng, SeedableRng};
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let (mut local, tab) = removed_space_workspace();
    let mut prior = Workspace::default();
    let mut rng = rand::rngs::StdRng::seed_from_u64(76);
    let mut builds = 0;
    let mut compared = 0;
    let mut total = 0;
    for step in 0..32 {
        match rng.gen_range(0..4) {
            0 => local.create_tab("w", &format!("https://new.test/{step}")).unwrap(),
            1 => local.rename_tab(&tab.id, &format!("Page {step}")).unwrap(),
            2 if local.selected("w") != Some(tab.id.as_str()) => {
                let id = local.selected("w").unwrap().to_owned();
                local.archive_item(&id).unwrap();
                local.delete_archive_item(&id).unwrap()
            }
            _ => local.set_tab_url(&tab.id, &format!("https://edited.test/{step}")).unwrap(),
        };
        let (keys, commit) = tab_receipt(&mut mac, &prior, &local)?;
        journal::FRONTIERS_COMPARED.set(0);
        let previous = mac.state().entries.len();
        receive::REPLACEMENT_VISITS.set(0);
        merge::REFERENCE_BUILDS.set(0);
        mac.apply_receipt(&keys, &commit)?;
        builds += merge::REFERENCE_BUILDS.get();
        compared += journal::FRONTIERS_COMPARED.get();
        total += mac.state().entries.len();
        assert!(receive::REPLACEMENT_VISITS.get() <= previous);
        let reopened = Replica::open(&db, &pins)?;
        assert_eq!(reopened.state().frontiers(), mac.state().frontiers());
        assert_eq!(reopened.image.map.items, mac.image.map.items);
        prior = local.clone();
    }
    assert!(compared * 2 < total, "compared {compared} of {total} frontiers");
    assert_eq!(builds, 1);
    Ok(())
}

#[test]
fn interrupted_tab_receipt_reopens_the_whole_old_or_new_batch() -> Result<()> {
    for (point, applied) in [
        ("BEFORE INSERT ON sync_rows", false),
        ("AFTER INSERT ON sync_rows", false),
        ("BEFORE UPDATE ON sync_replica", true),
    ] {
        let db = Connection::open_in_memory()?;
        let pins = ack_test::Pins::default();
        ack_test::install(&db, &pins)?;
        let mut mac = Replica::open(&db, &pins)?;
        let (local, tab) = removed_space_workspace();
        let (keys, commit) = tab_receipt(&mut mac, &Workspace::default(), &local)?;
        db.execute_batch(&format!("CREATE TEMP TRIGGER stop {point} BEGIN SELECT RAISE(ABORT,'interrupted'); END;"))?;
        assert!(mac.apply_receipt(&keys, &commit).is_err());
        db.execute_batch("DROP TRIGGER stop")?;
        let reopened = Replica::open(&db, &pins)?;
        assert_eq!(reopened.state().winning().contains_key(&tab), applied);
        assert_eq!(reopened.pending(), usize::from(!applied));
    }
    Ok(())
}
