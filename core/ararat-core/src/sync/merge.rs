use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Op, Workspace};

use super::{
    Result,
    crypto::{Epoch, Opened},
    invalid,
    records::{self, Body, ItemBodyKind, ItemState, Target, fields},
    wire::{
        self, Clock, Coordinate, Device, Digest, Group, Head, Key, Log, Operation, Value, Verb,
    },
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Batch {
    pub head: Head,
    pub log: Log,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct Dot {
    pub epoch: u64,
    pub device: Device,
    pub incarnation: Group,
    pub seq: u64,
}

impl From<wire::Dot> for Dot {
    fn from(dot: wire::Dot) -> Self {
        Self {
            epoch: dot.epoch,
            device: dot.device,
            incarnation: [0; 16],
            seq: dot.seq,
        }
    }
}

impl Dot {
    fn coordinate(self) -> wire::Dot {
        wire::Dot {
            epoch: self.epoch,
            device: self.device,
            seq: self.seq,
        }
    }
}

type Dependencies = BTreeMap<(Device, Group), u64>;
type Frontiers = BTreeMap<Key, Vec<Entry>>;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Entry {
    pub dot: Dot,
    pub(super) generation: Option<Dot>,
    pub clock: Clock,
    pub operation: Operation,
    pub dependencies: Dependencies,
}

impl Entry {
    fn observed_by(&self, other: &Self) -> bool {
        other.observes(self.dot)
    }

    fn observes(&self, dot: Dot) -> bool {
        dot.epoch == self.dot.epoch
            && self
                .dependencies
                .get(&(dot.device, dot.incarnation))
                .is_some_and(|seq| *seq >= dot.seq)
            || dot.epoch < self.dot.epoch
    }

    fn rank(&self) -> (u64, u32, Device, u64) {
        (
            self.clock.millis,
            self.clock.counter,
            self.dot.device,
            self.dot.seq,
        )
    }
}

#[derive(Debug, Default, Clone)]
pub struct State {
    rows: std::sync::OnceLock<std::sync::Arc<BTreeMap<Key, Entry>>>,
    pub(super) entries: Frontiers,
    epoch: u64,
    pub(super) high_water: Clock,
    pub(super) positions: Dependencies,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
            && self.epoch == other.epoch
            && self.positions == other.positions
            && self.high_water == other.high_water
    }
}

impl Eq for State {}

impl State {
    pub fn high_water(&self) -> Clock {
        self.high_water
    }

    pub fn frontiers(&self) -> Frontiers {
        self.entries.clone()
    }

    pub fn merge_verified(
        &mut self,
        dot: Dot,
        dependencies: &[Dot],
        clock: Clock,
        operations: Vec<Operation>,
    ) -> Result<()> {
        *self = self.merged_verified(dot, dependencies, clock, operations)?;
        Ok(())
    }

    pub(super) fn merged_verified(
        &self,
        dot: Dot,
        dependencies: &[Dot],
        clock: Clock,
        operations: Vec<Operation>,
    ) -> Result<Self> {
        let writer = (dot.device, dot.incarnation);
        let prior = self.positions.get(&writer).copied().unwrap_or(0);
        if dot.epoch == 0
            || dot.seq < prior
            || dot.seq > prior.saturating_add(1)
            || dot.seq == 0
            || self.epoch != 0 && self.epoch != dot.epoch
            || clock.device != dot.device
            || dependencies.iter().any(|dep| {
                let source = (dep.device, dep.incarnation);
                dep.epoch != dot.epoch
                    || dep.seq == 0
                    || source == writer && dep.seq >= dot.seq
                    || source != writer
                        && self.positions.get(&source).is_none_or(|seq| dep.seq > *seq)
            })
        {
            return Err(invalid("Invalid verified writer position"));
        }
        let mut keys = BTreeSet::new();
        for op in &operations {
            if !keys.insert(&op.key) || (op.verb == Verb::Delete) != op.body.is_none() {
                return Err(invalid("Invalid verified operation"));
            }
            validate_field(op)?;
        }
        let changed = operations.iter().map(|op| op.key.id.clone()).collect();
        let mut next = self.clone();
        next.epoch = dot.epoch;
        next.high_water = next.high_water.max(clock);
        let previous = (dot.seq > 1).then(|| Dot {
            seq: dot.seq - 1,
            ..dot
        });
        next.insert(
            dot,
            dependencies.iter().copied().chain(previous),
            clock,
            operations,
        )?;
        if dot.seq == prior && next != *self {
            return Err(invalid("Conflicting writer position"));
        }
        next.positions.insert(writer, dot.seq);
        next.finish_verified(self, &changed)?;
        Ok(next)
    }

    fn insert(
        &mut self,
        dot: Dot,
        deps: impl Iterator<Item = Dot>,
        clock: Clock,
        operations: Vec<Operation>,
    ) -> Result<()> {
        self.rows.take();
        let mut dependencies = Dependencies::new();
        for dep in deps {
            let seq = dependencies
                .entry((dep.device, dep.incarnation))
                .or_default();
            *seq = (*seq).max(dep.seq);
        }
        for operation in operations {
            let values = self.entries.entry(operation.key.clone()).or_default();
            let entry = Entry {
                dot,
                clock,
                operation,
                dependencies: dependencies.clone(),
                generation: None,
            };
            match values.binary_search_by_key(&dot, |entry| entry.dot) {
                Ok(i) if values[i] != entry => {
                    return Err(invalid("Contradictory operation at writer position"));
                }
                Ok(_) => (),
                Err(i) => values.insert(i, entry),
            }
        }
        Ok(())
    }

    fn compact(&mut self, mut discard: impl FnMut(Entry)) {
        fn reduce(key: &Key, values: &mut Vec<Entry>, discard: &mut impl FnMut(Entry)) {
            if values.len() < 2 {
                return;
            }
            let activity = (key.schema == 1 && key.kind == "last_selected")
                .then(|| max_activity(values))
                .flatten()
                .map(|e| e.dot);
            let removed: BTreeSet<_> = values
                .iter()
                .filter(|v| {
                    Some(v.dot) != activity && values.iter().any(|other| v.observed_by(other))
                })
                .map(|v| v.dot)
                .collect();
            for entry in values.extract_if(.., |v| removed.contains(&v.dot)) {
                discard(entry);
            }
        }
        let mut roots = BTreeMap::new();
        for (key, values) in &mut self.entries {
            if key.schema == 1 && records::entity(&key.kind) {
                reduce(key, values, &mut discard);
                if let Some(root) = winner(key, values).filter(|r| r.operation.verb != Verb::Delete)
                {
                    roots.insert(key.clone(), root.dot);
                }
            }
        }
        self.entries.retain(|key, values| {
            if let Some(kind) = dependent_owner(key) {
                let root = roots.get(&Key::v1(kind, &key.id));
                for entry in
                    values.extract_if(.., |v| !root.is_some_and(|r| v.dot == *r || v.observes(*r)))
                {
                    discard(entry);
                }
            }
            if key.schema != 1 || !records::entity(&key.kind) {
                reduce(key, values, &mut discard);
            }
            !values.is_empty()
        });
    }

    pub(super) fn opaque_keys(&self) -> BTreeSet<Key> {
        self.entries
            .keys()
            .filter(|k| k.schema != 1)
            .map(|k| Key::v1(fields::owner(&k.kind).unwrap_or(&k.kind), &k.id))
            .collect()
    }

    pub(super) fn opaque_key(&self, key: &Key) -> bool {
        self.entries.keys().any(|k| {
            k.schema != 1 && fields::owner(&k.kind).unwrap_or(&k.kind) == key.kind && k.id == key.id
        })
    }

    fn selected<'a>(
        frontiers: impl IntoIterator<Item = (&'a Key, &'a Vec<Entry>)>,
    ) -> Result<BTreeMap<Key, Entry>> {
        let chosen: BTreeMap<_, _> = frontiers
            .into_iter()
            .filter_map(|(k, v)| Some((k, winner(k, v)?)))
            .collect();
        let rows = fields::rows(
            chosen.values().map(|e| &e.operation),
            &BTreeMap::new(),
            true,
        )?;
        let mut result = BTreeMap::new();
        for op in rows {
            let key = &op.key;
            let entry = if key.schema == 1 && key.kind == "settings" {
                chosen.values().find(|e| {
                    e.operation.key.schema == 1
                        && fields::owner(&e.operation.key.kind) == Some("settings")
                })
            } else if key.schema == 1 && key.kind == "item" && op.body.is_some() {
                chosen.get(&Key::v1("item_place", &key.id))
            } else {
                chosen.get(key)
            }
            .ok_or_else(|| invalid("Missing row provenance"))?;
            let mut entry = (*entry).clone();
            if key.schema == 1 && records::entity(&key.kind) && op.body.is_some() {
                entry.generation = Some(chosen[key].dot);
            }
            if key.schema == 1 && key.kind == "item" && op.body.is_none() {
                let mut activity = entry.clone();
                activity.operation.key = Key::v1("last_selected", &key.id);
                result.insert(activity.operation.key.clone(), activity);
            }
            entry.operation = op;
            result.insert(entry.operation.key.clone(), entry);
        }
        Ok(result)
    }

    pub fn winners(&self) -> BTreeMap<Key, Entry> {
        self.winning().clone()
    }

    pub(super) fn winning(&self) -> &BTreeMap<Key, Entry> {
        self.rows.get_or_init(|| {
            Self::selected(&self.entries)
                .expect("validated field groups")
                .into()
        })
    }

    pub(super) fn workspace_before_collapse(&self, bindings_and_local_state: &Workspace) -> Result<Workspace> {
        let mut projected = bindings_and_local_state.clone();
        let ops = self.materialization_of(bindings_and_local_state, &projected, &BTreeSet::new(), None, true)?;
        for op in &ops {
            projected.apply(op);
        }
        self.repair_replica(&mut projected, &BTreeSet::new(), &BTreeMap::new())?;
        Ok(projected)
    }

    pub fn workspace(&self, bindings_and_local_state: &Workspace) -> Result<Workspace> {
        let mut projected = self.workspace_before_collapse(bindings_and_local_state)?;
        projected.collapse_splits();
        Ok(projected)
    }

    pub(super) fn repair_replica(&self, view: &mut Workspace, reattach: &BTreeSet<Key>, moves: &BTreeMap<String, usize>) -> Result<Vec<Op>> {
        use crate::model::{ArchiveInfo, ItemKind, Lifecycle, Record};
        let roots: BTreeSet<_> = view.spaces.iter().flat_map(|s| [&s.today, &s.pinned].into_iter().chain(&s.favorites)).collect();
        let mut ops = Vec::new();
        for item in view.items.values() {
            let Some(parent) = &item.membership.parent else { continue };
            if item.lifecycle == Lifecycle::Closed || roots.contains(parent) { continue; }
            if item.lifecycle == Lifecycle::Archived
                && item.archive.as_ref().and_then(|info| info.source_today.as_ref()).is_some_and(|today| !roots.contains(today))
            {
                continue;
            }
            match view.items.get(parent) {
                Some(container) if matches!(container.kind, ItemKind::Container) => {}
                None => {}
                _ => continue,
            }
            let mut archived = item.clone();
            if item.lifecycle != Lifecycle::Archived {
                let Some(profile) = view.placement_profile(item) else { continue };
                let key = Key::v1("item", &item.id);
                if reattach.contains(&key) { continue; }
                if let Some(entry) = self.winning().get(&key)
                    && let Some(raw) = &entry.operation.body
                {
                    let shared: records::ItemBody = serde_json::from_slice(raw)?;
                    archived.lifecycle_changed_at = shared.archived_at.unwrap_or(entry.clock.millis);
                }
                archived.lifecycle = Lifecycle::Archived;
                archived.archive = Some(ArchiveInfo { profile, source: "tabs".into(), group: None, source_today: None });
            }
            archived.membership.previous_parent = archived.membership.parent.take();
            ops.push(Op::Put(Record::Item(archived)));
        }
        for op in &ops { view.apply(op); }
        ops.extend(view.repair_tree_with_pending(moves));
        Ok(ops)
    }

    pub(super) fn materialization_of(
        &self,
        before: &Workspace,
        local: &Workspace,
        pending: &BTreeSet<Key>,
        changed: Option<&BTreeSet<Key>>,
        replica: bool,
    ) -> Result<Vec<Op>> {
        let winning = self.winning();
        let retired: BTreeSet<_> = winning
            .keys()
            .filter(|key| key.schema == 1 && key.kind == "profile_deletion")
            .map(|key| key.id.clone())
            .collect();
        let mut ops = Vec::new();
        for (key, entry) in winning {
            if pending.contains(key)
                || key.schema != 1
                || changed.is_some_and(|keys| !keys.contains(key))
                    && !(replica && key.kind == "routing_default" && !retired.is_empty())
                    && !displaced(key, entry.operation.body.as_deref(), local)?
            {
                continue;
            }
            if replica && key.kind == "routing_default"
                && let Some(raw) = entry.operation.body.as_deref()
                && let Some(Body::RoutingDefault(Target::LittleWindow { profile })) = records::parse(key, raw)?
                && retired.contains(&profile)
            {
                ops.extend(records::deletion(local, key));
                continue;
            }
            ops.extend(records::reflect(
                before,
                local,
                key,
                entry.operation.body.as_deref(),
                &retired,
                entry.clock.millis,
            )?);
        }
        for id in local.last_selected.keys() {
            let visit = Key::v1("last_selected", id);
            if changed.is_none_or(|keys| keys.contains(&Key::v1("item", id)))
                && !winning.contains_key(&visit)
                && !pending.contains(&visit)
                && winning
                    .get(&Key::v1("item", id))
                    .is_some_and(|e| e.generation.is_some())
            {
                ops.extend(records::deletion(local, &visit));
            }
        }
        Ok(ops)
    }
}

impl State {
    pub(super) fn activity_changed(&self, old: &Self, key: &Key) -> bool {
        key.kind == "last_selected" && self.entries.get(key) != old.entries.get(key)
    }

    pub(super) fn skip_future_activity(&self, ops: &mut [Op], now: u64) -> Result<()> {
        for op in ops {
            let Op::Put(crate::model::Record::LastSelected { item, at }) = op else { continue };
            if *at <= now { continue; }
            if let Some(minute) = self.past_activity(item, now)? { *at = minute * 60_000; }
        }
        Ok(())
    }

    pub(super) fn past_activity(&self, item: &str, now: u64) -> Result<Option<u64>> {
        let mut past = None;
        for entry in self.entries.get(&Key::v1("last_selected", item)).into_iter().flatten() {
            if let Some(raw) = &entry.operation.body {
                let minute: u64 = serde_json::from_slice(raw)?;
                past = past.max(Some(minute).filter(|minute| *minute <= now / 60_000));
            }
        }
        Ok(past)
    }
}

fn displaced(key: &Key, raw: Option<&[u8]>, local: &Workspace) -> Result<bool> {
    let (Some(raw), Some(item)) = (raw, local.items.get(&key.id)) else {
        return Ok(false);
    };
    if key.kind != "item" {
        return Ok(false);
    }
    Ok(match records::parse(key, raw)? {
        Some(records::Body::Item(shared)) => {
            shared.membership.parent != item.membership.parent
                || shared.membership.previous_parent != item.membership.previous_parent
        }
        _ => false,
    })
}

fn validate_field(op: &Operation) -> Result<()> {
    records::validate_key(&op.key)?;
    if let Some(body) = &op.body {
        if op.key.schema == 1 && fields::owner(&op.key.kind).is_some() {
            records::json::value(body)?;
        } else {
            records::parse(&op.key, body)?;
        }
    }
    Ok(())
}

pub(super) fn dependent_owner(key: &Key) -> Option<&str> {
    if key.kind.starts_with("ext_item_") {
        Some("item")
    } else if key.kind.starts_with("ext_space_") {
        Some("space")
    } else if key.kind.starts_with("ext_rule_") {
        Some("routing_rule")
    } else if key.schema != 1 {
        None
    } else if key.kind == "last_selected" {
        Some("item")
    } else {
        fields::owner(&key.kind).filter(|kind| *kind != key.kind && *kind != "settings")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Proof {
    head: Head,
    base: Digest,
    clock: Clock,
    dependencies: Vec<Head>,
    order: Vec<Key>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct LogState {
    state: State,
    proofs: BTreeMap<wire::Dot, Proof>,
    validation_versions: Frontiers,
    heads: BTreeMap<Device, Head>,
    pub(super) checkpoint: Option<Digest>,
    checkpoint_clock: Clock,
    pub(super) checkpoint_heads: Vec<Head>,
}

impl std::ops::Deref for LogState {
    type Target = State;
    fn deref(&self) -> &State {
        &self.state
    }
}

pub(super) struct SnapshotCut<'a> {
    pub base: Option<Digest>,
    pub heads: &'a [Head],
    pub epoch: &'a Epoch,
    pub rotation: bool,
    pub hash: Digest,
    pub relay_millis: u64,
}

pub(super) mod persistence;

impl LogState {
    pub fn head(&self, device: &Device) -> Option<Head> {
        self.heads.get(device).copied()
    }
    pub fn heads(&self) -> Vec<Head> {
        self.heads.values().copied().collect()
    }

    fn stage(&mut self, head: Head, log: Log) -> Result<()> {
        let order = log.operations.iter().map(|op| op.key.clone()).collect();
        self.state.insert(
            head.dot.into(),
            log.dependencies.iter().map(|h| h.dot.into()),
            log.clock,
            log.operations,
        )?;
        self.proofs.insert(
            head.dot,
            Proof {
                head,
                base: log.base,
                clock: log.clock,
                dependencies: log.dependencies,
                order,
            },
        );
        Ok(())
    }

    pub(super) fn load_batch(&mut self, batch: Batch) -> BTreeSet<Key> {
        let mut changed = BTreeSet::new();
        let head = batch.head;
        self.state.epoch = head.dot.epoch;
        self.state.high_water = self.high_water().max(batch.log.clock);
        self.heads.insert(head.dot.device, head);
        self.stage(head, batch.log).expect("fresh verified log");
        self.state.compact(|entry| {
            let key = &entry.operation.key;
            changed.insert(key.clone());
            if key.schema == 1 && (key.kind == "profile_name" || fields::owner(&key.kind).is_some())
            {
                self.validation_versions
                    .entry(key.clone())
                    .or_default()
                    .push(entry);
            }
        });
        changed.extend(self.proofs[&head.dot].order.iter().cloned());
        changed
    }

    fn author_view(
        &self,
        dependencies: &[Head],
    ) -> Result<std::borrow::Cow<'_, BTreeMap<Key, Entry>>> {
        if dependencies == self.heads() {
            return Ok(std::borrow::Cow::Borrowed(self.winning()));
        }
        let mut view = State {
            epoch: self.epoch,
            ..State::default()
        };
        for (key, entries) in self.entries.iter().chain(&self.validation_versions) {
            for entry in entries {
                if entry.dot.epoch < self.epoch
                    || dependencies
                        .iter()
                        .any(|h| h.dot.device == entry.dot.device && h.dot.seq >= entry.dot.seq)
                {
                    view.entries
                        .entry(key.clone())
                        .or_default()
                        .push(entry.clone());
                }
            }
        }
        view.compact(|_| {});
        State::selected(&view.entries).map(std::borrow::Cow::Owned)
    }

    pub(super) fn basis(&self, scope: &Epoch) -> Digest {
        self.checkpoint.unwrap_or_else(|| scope.base())
    }

    pub(super) fn set_checkpoint(
        &mut self,
        epoch: u64,
        hash: Digest,
        clock: Clock,
        heads: Vec<Head>,
    ) {
        self.state.rows.take();
        self.state.high_water = clock;
        self.state.epoch = epoch;
        self.checkpoint = Some(hash);
        self.checkpoint_clock = clock;
        self.heads = heads.iter().map(|head| (head.dot.device, *head)).collect();
        self.checkpoint_heads = heads;
    }

    pub fn admit(
        &mut self,
        scope: &Epoch,
        opened: Opened,
        relay_millis: u64,
    ) -> Result<Option<Batch>> {
        self.admit_with_bound(scope, opened, Some(relay_millis))
            .map(|result| result.map(|(batch, _)| batch))
    }

    pub(super) fn admit_with_bound(
        &mut self,
        scope: &Epoch,
        opened: Opened,
        relay_millis: Option<u64>,
    ) -> Result<Option<(Batch, BTreeSet<Key>)>> {
        let header = &opened.header;
        if header.group != scope.group()
            || header.epoch != scope.epoch()
            || self.epoch != 0 && self.epoch != header.epoch
        {
            return Err(invalid("Verified blob belongs to another sync scope"));
        }
        let Coordinate::Log(seq) = header.coordinate else {
            return Err(invalid("Expected log blob"));
        };
        let dot = wire::Dot {
            epoch: header.epoch,
            device: header.device,
            seq,
        };
        if let Some(accepted) = self.proofs.get(&dot) {
            if accepted.head.digest == opened.chain {
                return Ok(None);
            }
            return Err(invalid("Conflicting bytes for an admitted dot"));
        }
        let previous = self.head(&header.device);
        if previous.map_or(Some(1), |head| head.dot.seq.checked_add(1)) != Some(seq)
            || previous.map(|head| head.digest) != header.previous
        {
            return Err(invalid("Log predecessor or sequence mismatch"));
        }
        if header.checkpoint != Some(self.basis(scope)) {
            return Err(invalid("Log checkpoint scope mismatch"));
        }
        let log = Log::parse(&wire::decode(&opened.payload, wire::LOG_LIMIT - 4)?)?;
        if log.base != self.basis(scope)
            || log.clock.device != header.device
            || relay_millis.is_some_and(|now| log.clock.millis > now.saturating_add(5 * 60_000))
            || log
                .dependencies
                .iter()
                .find(|head| head.dot.device == header.device)
                .copied()
                != previous
        {
            return Err(invalid("Invalid log base, clock or author dependency"));
        }
        if header.guard.is_some() && log.operations.iter().any(|op| op.verb == Verb::Delete) {
            return Err(invalid("Guarded initial log contains a delete"));
        }
        let batch = Batch {
            head: Head {
                dot,
                digest: opened.chain,
            },
            log,
        };
        self.validate(scope, &batch)?;
        let cached = self.state.rows.take();
        let changed = self.load_batch(batch.clone());
        if let Some(mut cache) = cached {
            let ids: BTreeSet<_> = changed.iter().map(|key| key.id.as_str()).collect();
            let current = std::sync::Arc::make_mut(&mut cache);
            current.retain(|key, _| !ids.contains(key.id.as_str()));
            current.extend(State::selected(
                self.entries
                    .iter()
                    .filter(|(key, _)| ids.contains(key.id.as_str())),
            )?);
            self.state.rows.set(cache).unwrap();
        }
        Ok(Some((batch, changed)))
    }

    pub(super) fn validate(&self, scope: &Epoch, batch: &Batch) -> Result<()> {
        let log = &batch.log;
        if log.clock <= self.checkpoint_clock {
            return Err(invalid("Log clock precedes its epoch base"));
        }
        if self.checkpoint_heads.iter().any(|floor| {
            !log.dependencies.iter().any(|head| {
                head.dot.device == floor.dot.device
                    && (head.dot.seq > floor.dot.seq || head == floor)
            })
        }) {
            return Err(invalid("Log dependencies precede the installed checkpoint"));
        }
        for head in &log.dependencies {
            if head.dot.epoch != batch.head.dot.epoch {
                return Err(invalid("Dependency outside log epoch"));
            }
            if self.checkpoint_heads.contains(head) {
                continue;
            }
            let dependency = self
                .proofs
                .get(&head.dot)
                .filter(|known| known.head == *head)
                .ok_or_else(|| invalid("Missing or contradictory dependency"))?;
            if (dependency.clock.millis, dependency.clock.counter)
                >= (log.clock.millis, log.clock.counter)
                || dependency.dependencies.iter().any(|prior| {
                    !log.dependencies.iter().any(|carried| {
                        carried.dot.device == prior.dot.device && carried.dot.seq >= prior.dot.seq
                    })
                })
            {
                return Err(invalid(
                    "Log clock or causal cut does not include its dependencies",
                ));
            }
        }
        let selected = self.author_view(&log.dependencies)?;
        let old: BTreeMap<_, _> = selected
            .iter()
            .filter_map(|(k, e)| Some((k, e.operation.body.as_deref()?)))
            .collect();
        let operations = fields::rows(&log.operations, &old, false)?;
        let deletes: BTreeSet<_> = operations
            .iter()
            .filter(|op| op.key.schema == 1 && op.key.kind == "item" && op.verb == Verb::Delete)
            .map(|op| &op.key.id)
            .collect();
        let mut activity = BTreeSet::new();
        for op in &operations {
            if op.key.schema == 1 && op.key.kind == "last_selected" {
                if op.verb == Verb::Delete {
                    activity.insert(&op.key.id);
                } else if op.verb != Verb::Put {
                    return Err(invalid("Invalid activity operation"));
                }
            }
        }
        if activity != deletes {
            return Err(invalid("Incomplete activity deletion"));
        }
        let mut resulting = old.clone();
        for op in &operations {
            records::validate_key(&op.key)?;
            let before = old.contains_key(&op.key);
            let seen = selected.contains_key(&op.key);
            if op.key.schema == 1 && records::entity(&op.key.kind) {
                match op.verb {
                    Verb::Create if !seen => {}
                    Verb::Put | Verb::Delete if before => {}
                    Verb::Restore if seen && !before => {}
                    _ => return Err(invalid("Invalid entity verb at the author's causal cut")),
                }
            }
            if op.key.schema == 1
                && matches!(op.key.kind.as_str(), "profile_deletion" | "initial_ready")
                && (op.verb != Verb::Create || seen)
            {
                return Err(invalid("Permanent marker may only be created once"));
            }
            if op.key.schema == 1
                && op.key.kind == "device_label"
                && wire::unhex::<32>(&op.key.id)? != batch.head.dot.device
            {
                return Err(invalid("Device labels must be written by their device"));
            }
            if op.key.schema == 1
                && op.key.kind == "initial_ready"
                && !scope.can_mark_initial_ready(batch.head.dot.device)
            {
                return Err(invalid(
                    "Initial-ready requires the genesis author or its confirmed recovery replacement",
                ));
            }
            match &op.body {
                Some(body) => {
                    resulting.insert(&op.key, body);
                }
                None => {
                    resulting.remove(&op.key);
                }
            }
        }
        References::new(&resulting)?.validate(&operations, &old, log.clock)
    }

    pub fn snapshot_value(&self, base: Option<Digest>) -> Value {
        self.snapshot_value_at(base, self.high_water())
    }

    pub(super) fn snapshot_value_at(&self, base: Option<Digest>, floor: Clock) -> Value {
        wire::array([
            wire::optional(base),
            wire::array(self.heads.values().map(Head::value)),
            floor.value(),
            wire::array(self.retained().into_iter().map(|(dot, entries)| {
                let proof = &self.proofs[&dot];
                let log = Log {
                    base: proof.base,
                    clock: proof.clock,
                    dependencies: proof.dependencies.clone(),
                    operations: proof
                        .order
                        .iter()
                        .filter_map(|key| entries.get(key).map(|e| e.operation.clone()))
                        .collect(),
                };
                wire::array([
                    wire::uint(dot.epoch),
                    wire::bytes(dot.device),
                    wire::uint(dot.seq),
                    wire::bytes(wire::encode(&log.value())),
                ])
            })),
        ])
    }

    fn retained(&self) -> BTreeMap<wire::Dot, BTreeMap<&Key, &Entry>> {
        let mut retained = BTreeMap::<_, BTreeMap<_, _>>::new();
        for (key, entries) in &self.entries {
            for entry in entries {
                retained
                    .entry(entry.dot.coordinate())
                    .or_default()
                    .insert(key, entry);
            }
        }
        retained
    }

    pub(super) fn advance_checkpoint(&mut self, hash: Digest) {
        self.set_checkpoint(self.epoch, hash, self.high_water(), self.heads());
        self.validation_versions.clear();
        let entries = &self.state.entries;
        self.proofs.retain(|dot, proof| {
            proof.order.retain(|k| {
                entries
                    .get(k)
                    .is_some_and(|v| v.iter().any(|e| e.dot.coordinate() == *dot))
            });
            !proof.order.is_empty()
        });
    }

    pub(super) fn from_snapshot(value: &Value, scope: SnapshotCut<'_>) -> Result<Self> {
        let [base, heads, high_water, groups] = wire::tuple(value)?;
        if wire::maybe_fixed(base)? != scope.base || wire::heads(heads)? != scope.heads {
            return Err(invalid("Snapshot cutoff or source base mismatch"));
        }
        let high_water = Clock::parse(high_water)?;
        let limit = scope.relay_millis.saturating_add(5 * 60_000);
        if high_water.millis > limit {
            return Err(invalid("Snapshot clock is ahead of relay time"));
        }
        let cut_epoch = scope.epoch.epoch() - u64::from(scope.rotation);
        if scope.heads.iter().any(|head| head.dot.epoch != cut_epoch) {
            return Err(invalid("Snapshot heads belong to another epoch"));
        }
        for head in scope.heads {
            scope.epoch.roster().verify_replacement_head(*head)?;
        }
        let mut state = Self::default();
        state.set_checkpoint(cut_epoch, scope.hash, high_water, scope.heads.to_vec());
        let bound = |dot: wire::Dot| {
            let heads = if dot.epoch == cut_epoch {
                scope.heads
            } else {
                scope.epoch.roster().epoch_cutoff(dot.epoch)
            };
            heads
                .iter()
                .find(|head| head.dot.device == dot.device && head.dot.epoch == dot.epoch)
                .filter(|head| dot.seq <= head.dot.seq)
        };
        for group in wire::list(groups)? {
            let [group_epoch, author, seq, raw] = wire::tuple(group)?;
            let dot = wire::Dot {
                epoch: wire::natural(group_epoch)?,
                device: wire::fixed(author)?,
                seq: wire::natural(seq)?,
            };
            let head = bound(dot).ok_or_else(|| invalid("Retained dot outside snapshot cutoff"))?;
            if dot.epoch > cut_epoch
                || state
                    .proofs
                    .last_key_value()
                    .is_some_and(|(prior, _)| prior >= &dot)
                || !scope.epoch.roster().author_in_epoch(dot.epoch, &dot.device)
            {
                return Err(invalid("Unordered or unauthorized retained dot"));
            }
            let log = Log::parse(&wire::decode(wire::binary(raw)?, wire::LOG_LIMIT - 4)?)?;
            let lifted = scope
                .epoch
                .roster()
                .historical_clock_allowed(dot.epoch, scope.epoch.epoch());
            if log.clock.device != dot.device
                || (!lifted && (log.clock > high_water || log.clock.millis > limit))
                || log.operations.is_empty()
                || log.dependencies.iter().any(|dep| {
                    dep.dot.epoch != dot.epoch
                        || bound(dep.dot).is_none_or(|head| dep.dot == head.dot && dep != head)
                        || (dep.dot.device == dot.device && dep.dot.seq >= dot.seq)
                })
            {
                return Err(invalid("Retained batch is outside the attested causal cut"));
            }
            for op in &log.operations {
                validate_field(op)?;
            }

            state.stage(
                Head {
                    dot,
                    digest: if head.dot == dot {
                        head.digest
                    } else {
                        [0; 32]
                    },
                },
                log,
            )?;
        }
        state.state.compact(|_| {});
        let selected = State::selected(&state.entries)?;
        for (key, values) in &state.entries {
            if key.schema != 1 {
                continue;
            }
            let Some(kind) = fields::owner(&key.kind) else {
                if key.kind == "last_selected"
                    && values.iter().any(|e| e.operation.verb != Verb::Put)
                {
                    return Err(invalid("Invalid retained activity"));
                }
                continue;
            };
            let root = Key::v1(kind, &key.id);
            let row = &selected[&root];
            for entry in values {
                let op = &entry.operation;
                if key == &root {
                    if op.verb == Verb::Put {
                        return Err(invalid("Invalid retained existence operation"));
                    }
                    continue;
                }
                if kind != "settings" {
                    let expected = if row.generation == Some(entry.dot) {
                        row.operation.verb
                    } else {
                        Verb::Put
                    };
                    if op.verb != expected {
                        return Err(invalid("Invalid retained field verb"));
                    }
                }
                if values.len() > 1 {
                    let old = row
                        .operation
                        .body
                        .as_deref()
                        .map(|b| BTreeMap::from([(&root, b)]))
                        .unwrap_or_default();
                    let mut field = op.clone();
                    if kind != "settings" {
                        field.verb = Verb::Put;
                    }
                    fields::rows([&field], &old, false)?;
                }
            }
        }
        if wire::encode(&state.snapshot_value_at(scope.base, high_water)) != wire::encode(value) {
            return Err(invalid("Snapshot contains non-frontier operations"));
        }
        if scope.rotation {
            state.set_checkpoint(scope.epoch.epoch(), scope.hash, high_water, Vec::new());
        }
        state.state.rows.set(selected.into()).unwrap();
        Ok(state)
    }
}

fn max_activity(entries: &[Entry]) -> Option<&Entry> {
    entries
        .iter()
        .filter_map(|entry| {
            Some((
                serde_json::from_slice::<u64>(entry.operation.body.as_deref()?).ok()?,
                entry,
            ))
        })
        .max_by_key(|(at, entry)| (*at, entry.rank()))
        .map(|(_, entry)| entry)
}

fn winner<'a>(key: &Key, entries: &'a [Entry]) -> Option<&'a Entry> {
    if key.kind == "last_selected"
        && key.schema == 1
        && let Some(entry) = max_activity(entries)
    {
        return Some(entry);
    }
    entries.iter().max_by_key(|entry| {
        (
            key.schema == 1 && records::entity(&key.kind) && entry.operation.verb == Verb::Delete,
            entry.rank(),
        )
    })
}

#[cfg(test)]
thread_local! {
    pub(super) static REFERENCE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Default)]
pub(super) struct References {
    spaces: BTreeMap<String, records::SpaceBody>,
    pub(super) items: BTreeMap<String, records::ItemBody>,
    roots: BTreeMap<String, String>,
    pub(super) profiles: BTreeSet<String>,
    pub(super) retired: BTreeSet<String>,
}

pub(super) fn validate_initial(
    rows: &records::Projection,
    batches: &[Vec<Operation>],
) -> Result<()> {
    let clock = Clock {
        millis: 1,
        counter: 0,
        device: [0; 32],
    };
    let mut current = rows.clone();
    for batch in batches {
        let old = current
            .iter()
            .map(|(k, v)| (k, v.as_slice()))
            .collect::<BTreeMap<_, _>>();
        let mut resulting = old.clone();
        let edits = super::initial::publication_operations(batch.clone(), &current, clock)?;
        for op in &edits {
            if let Some(body) = &op.body {
                resulting.insert(&op.key, body);
            }
        }
        References::new(&resulting)?.validate(&edits, &old, clock)?;
        for op in edits {
            if let Some(body) = op.body {
                current.insert(op.key, body);
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum ReferenceCheck {
    Author,
    Received,
    Current,
}

impl records::ItemBody {
    pub(super) fn accepts_child(&self, child: &Self) -> bool {
        self.profile == child.profile && self.accepts_kind(child)
    }

    fn accepts_kind(&self, child: &Self) -> bool {
        matches!(
            (&self.kind, &child.kind),
            (ItemBodyKind::Folder, _)
                | (ItemBodyKind::Split { .. }, ItemBodyKind::Split { .. } | ItemBodyKind::Tab { .. })
        )
    }
}

#[test]
fn rule_destination_checks_depend_on_the_edit_and_the_target_kind() {
    let mut refs = References::default();
    refs.profiles.extend(["mine".into(), "other".into()]);
    refs.spaces.insert("work".into(), records::SpaceBody {
        order: "V".into(), title: "Work".into(), profile: "other".into(),
        icon: None, look: None, pinned: "p".into(), today: "t".into(), favorites: "f".into(),
    });
    let rule = |profile: &str, destination| Body::RoutingRule(records::RuleBody {
        profile: profile.into(), order: "V".into(), conditions: vec![], destination,
    });
    let space = |id: &str| Target::Space { id: id.into() };
    let current = rule("mine", space("work"));
    let different = rule("mine", Target::MostRecent);
    let rebound = rule("other", space("work"));
    assert!(!refs.accepts("r", &current, None));
    assert!(!refs.accepts("r", &current, Some(&different)));
    assert!(!refs.accepts("r", &current, Some(&rebound)));
    assert!(refs.accepts("r", &current, Some(&current)));
    for check in [ReferenceCheck::Author, ReferenceCheck::Received, ReferenceCheck::Current] {
        let accepts = |body: &Body| refs.check_reference("r", body, None, check);
        assert_eq!(accepts(&current), check != ReferenceCheck::Author);
        assert!(accepts(&rule("mine", space("missing"))));
        assert!(!accepts(&rule("missing", space("work"))));
        assert!(!accepts(&rule("mine", Target::LittleWindow { profile: "work".into() })));
        assert!(accepts(&rule("mine", Target::LittleWindow { profile: "other".into() })));
    }
}

impl records::RuleBody {
    pub(super) fn keeps_space(&self, former: Option<&Body>) -> bool {
        matches!(self.destination, Target::Space { .. })
            && matches!(former, Some(Body::RoutingRule(old))
                if old.profile == self.profile && old.destination == self.destination)
    }
}

impl References {
    pub(super) fn new(resulting: &BTreeMap<&Key, &[u8]>) -> Result<Self> {
        #[cfg(test)]
        REFERENCE_BUILDS.set(REFERENCE_BUILDS.get() + 1);
        let mut refs = Self::default();
        for (key, raw) in resulting {
            refs.set(key, Some(raw))?;
        }
        if refs.roots.len() != refs.spaces.len() * 3 {
            return Err(invalid("Two spaces claim the same root"));
        }
        if refs.roots.keys().any(|root| refs.items.contains_key(root)) {
            return Err(invalid("Item ID collides with a space root"));
        }
        Ok(refs)
    }

    pub(super) fn set(&mut self, key: &Key, raw: Option<&[u8]>) -> Result<()> {
        if key.schema != 1 {
            return Ok(());
        }
        match key.kind.as_str() {
            "space" => {
                self.spaces.remove(&key.id);
            }
            "item" => {
                self.items.remove(&key.id);
            }
            "profile_name" => {
                self.profiles.remove(&key.id);
            }
            _ => {}
        }
        match raw
            .map(|raw| records::parse(key, raw))
            .transpose()?
            .flatten()
        {
            Some(Body::Space(space)) => {
                for root in [&space.pinned, &space.today, &space.favorites] {
                    self.roots.insert(root.clone(), key.id.clone());
                }
                self.spaces.insert(key.id.clone(), space);
            }
            Some(Body::Item(item)) => {
                self.items.insert(key.id.clone(), item);
            }
            Some(Body::ProfileName(_)) => {
                self.profiles.insert(key.id.clone());
            }
            Some(Body::ProfileDeletion(_)) => {
                self.retired.insert(key.id.clone());
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn target(&self, target: &Target, profile: Option<&str>) -> bool {
        match target {
            Target::MostRecent => true,
            Target::Space { id } => self
                .spaces
                .get(id)
                .is_none_or(|space| profile.is_none_or(|p| p == space.profile)),
            Target::LittleWindow { profile } => {
                self.profiles.contains(profile) || self.retired.contains(profile)
            }
        }
    }

    fn valid_path(
        &self,
        id: &str,
        item: &records::ItemBody,
        allow_space: bool,
        check: ReferenceCheck,
    ) -> bool {
        let repair = check != ReferenceCheck::Author && allow_space;
        let mut top = item;
        let mut visited = BTreeSet::from([id]);
        let mut parent = item.membership.parent.as_deref();
        while let Some(id) = parent {
            if !visited.insert(id) {
                return repair && self.items.get(id).is_some_and(|above| above.accepts_kind(top));
            }
            if let Some(space) = self.roots.get(id).and_then(|root| self.spaces.get(root)) {
                return allow_space
                    && (repair || space.profile == item.profile)
                    && (space.favorites != id || matches!(top.kind, ItemBodyKind::Tab { .. }));
            }
            let Some(ancestor) = self.items.get(id) else {
                return check == ReferenceCheck::Current;
            };
            if !(ancestor.accepts_child(top) || repair && ancestor.accepts_kind(top)) {
                return false;
            }
            top = ancestor;
            parent = ancestor.membership.parent.as_deref();
        }
        top.state == ItemState::Archived
            && (self.profiles.contains(&item.profile) || self.retired.contains(&item.profile))
    }

    pub(super) fn accepts(&self, id: &str, body: &Body, former: Option<&Body>) -> bool {
        self.check_reference(id, body, former, ReferenceCheck::Author)
    }

    fn check_reference(
        &self,
        id: &str,
        body: &Body,
        former: Option<&Body>,
        check: ReferenceCheck,
    ) -> bool {
        let allow_missing = check == ReferenceCheck::Current;
        let available = |profile: &str| {
            if self.retired.contains(profile) {
                allow_missing
            } else {
                self.profiles.contains(profile)
            }
        };
        match body {
            Body::Space(space) => available(&space.profile),
            Body::Item(item) => {
                let former = match former {
                    Some(Body::Item(former)) => Some(former),
                    _ => None,
                };
                let ownership_changed = former.is_none_or(|before| before.profile != item.profile);
                let placement_changed =
                    ownership_changed || former.is_none_or(|before| !item.same_placement(before));
                if !ownership_changed && item.membership.parent.is_none() {
                    return item.state == ItemState::Archived;
                }
                !placement_changed
                    || self.valid_path(
                        id,
                        item,
                        !ownership_changed || available(&item.profile),
                        check,
                    )
            }
            Body::RoutingRule(rule) => {
                let selecting = check == ReferenceCheck::Author && !rule.keeps_space(former);
                (self.profiles.contains(&rule.profile)
                    || allow_missing && self.retired.contains(&rule.profile))
                    && self.target(&rule.destination, selecting.then_some(&rule.profile))
            }
            Body::RoutingDefault(target) => self.target(target, None),
            Body::LastSelected(_) => allow_missing || self.items.contains_key(id),
            _ => true,
        }
    }

    fn validate(
        &self,
        edits: &[Operation],
        old: &BTreeMap<&Key, &[u8]>,
        clock: Clock,
    ) -> Result<()> {
        for op in edits {
            let Some(raw) = &op.body else { continue };
            let Some(body) = records::parse(&op.key, raw)? else {
                continue;
            };
            let former = old
                .get(&op.key)
                .map(|body| records::parse(&op.key, body))
                .transpose()?
                .flatten();
            let clock_ok = match (&body, &former) {
                (Body::Item(item), Some(Body::Item(before))) if item.same_placement(before) => {
                    before.membership.hlc == item.membership.hlc
                }
                (Body::Item(item), _) => {
                    item.membership.hlc.millis == clock.millis
                        && item.membership.hlc.counter == clock.counter
                        && item.membership.hlc.node == wire::hex(&clock.device)
                }
                _ => true,
            };
            if !clock_ok || !self.accepts(&op.key.id, &body, former.as_ref()) {
                return Err(invalid(
                    "Invalid record reference or membership clock at author's cut",
                ));
            }
        }
        Ok(())
    }
}

impl State {
    pub(super) fn replace_verified(
        &mut self,
        entries: Vec<Entry>,
        family: &str,
        id: &str,
    ) -> Result<()> {
        self.rows.take();
        self.entries
            .retain(|key, _| key.id != id || super::replica::family(key) != family);
        self.insert_verified(entries, family, id)
    }
    pub(super) fn from_base(epoch: u64, high_water: Clock) -> Self {
        Self { epoch, high_water, ..Self::default() }
    }
    pub(super) fn insert_verified(&mut self, entries: Vec<Entry>, family: &str, id: &str) -> Result<()> {
        for entry in entries {
            let key = &entry.operation.key;
            validate_field(&entry.operation)?;
            if key.id != id
                || super::replica::family(key) != family
                || entry.dot.epoch > self.epoch
                || entry.dot.epoch == self.epoch
                    && self
                        .positions
                        .get(&(entry.dot.device, entry.dot.incarnation))
                        .is_none_or(|seq| *seq < entry.dot.seq)
                || entry.clock.device != entry.dot.device
                || entry.clock > self.high_water
                || entry.dependencies.iter().any(|(writer, seq)| {
                    entry.dot.epoch == self.epoch
                        && self.positions.get(writer).is_none_or(|s| s < seq)
                })
            {
                return Err(invalid("Invalid item frontier"));
            }
            let values = self.entries.entry(key.clone()).or_insert_with(|| Vec::with_capacity(1));
            if values.last().is_some_and(|prior| prior.dot >= entry.dot) {
                return Err(invalid("Unordered frontier"));
            }
            values.push(entry);
        }
        Ok(())
    }
    pub(super) fn advance_verified(&mut self, dot: Dot, deps: &[Dot], clock: Clock) -> Result<()> {
        let mut context = Self {
            epoch: self.epoch,
            high_water: self.high_water,
            positions: self.positions.clone(),
            ..Self::default()
        };
        context.merge_verified(dot, deps, clock, vec![])?;
        self.epoch = context.epoch;
        self.high_water = context.high_water;
        self.positions = context.positions;
        Ok(())
    }
    pub(super) fn finish_verified(
        &mut self,
        prior: &Self,
        changed: &BTreeSet<String>,
    ) -> Result<()> {
        for (key, entries) in &self.entries {
            if key.schema != 1 || prior.rows.get().is_some() && !changed.contains(&key.id) {
                continue;
            }
            let Some(kind) = fields::owner(&key.kind) else { continue };
            if kind == key.kind || kind == "settings" {
                continue;
            }
            let roots = self.entries.get(&Key::v1(kind, &key.id))
                .ok_or_else(|| invalid("Missing sync field owner"))?;
            for entry in entries {
                let expected = roots.iter().find(|r| r.dot == entry.dot)
                    .map_or(Verb::Put, |r| r.operation.verb);
                if entry.operation.verb != expected {
                    return Err(invalid("Mixed field verbs"));
                }
            }
        }
        self.compact(|_| {});
        let rows = if let Some(old) = prior.rows.get() {
            let mut rows = (**old).clone();
            rows.retain(|key, _| !changed.contains(&key.id));
            rows.extend(Self::selected(
                self.entries.iter().filter(|(k, _)| changed.contains(&k.id)),
            )?);
            rows
        } else {
            Self::selected(&self.entries)?
        };
        self.rows.take();
        self.rows.set(rows.into()).unwrap();
        Ok(())
    }
    pub(super) fn rotate_verified(
        &mut self,
        manifest: &super::snapshot::state::Manifest,
    ) -> Result<()> {
        self.epoch = wire::natural(&wire::tuple::<6>(&manifest.scope)?[3])?;
        self.positions.clear();
        for pos in wire::list(&manifest.positions)? {
            let [device, inc, seq, _] = wire::tuple(pos)?;
            self.positions.insert(
                (wire::fixed(device)?, wire::fixed(inc)?),
                wire::natural(seq)?,
            );
        }
        Ok(())
    }
    pub(super) fn check_changes(&self, prior: &State, clock: Clock) -> Result<BTreeSet<Key>> {
        let old = prior
            .winning()
            .iter()
            .filter_map(|(k, e)| Some((k, e.operation.body.as_deref()?)))
            .collect();
        let resulting = self
            .winning()
            .iter()
            .filter_map(|(k, e)| Some((k, e.operation.body.as_deref()?)))
            .collect();
        let changed = self
            .winning()
            .iter()
            .filter(|(k, e)| prior.winning().get(k) != Some(e))
            .map(|(_, e)| e.operation.clone())
            .collect::<Vec<_>>();
        let refs = References::new(&resulting)?;
        refs.validate(&changed, &old, clock)?;
        let required = self.required_keys(prior, &refs)?;
        self.check_rows_with(prior, &BTreeSet::from([clock]), ReferenceCheck::Author, &refs)?;
        Ok(required)
    }
    #[cfg(test)]
    pub(super) fn check_sent(&self, prior: &State, clock: Clock) -> Result<()> {
        self.check_rows(prior, &BTreeSet::from([clock]), ReferenceCheck::Author)
    }

    #[cfg(test)]
    pub(super) fn check_received(&self, prior: &State, clocks: &BTreeSet<Clock>) -> Result<()> {
        self.check_rows(prior, clocks, ReferenceCheck::Received)
    }

    pub(super) fn check_received_changes(
        &self, prior: &State, clocks: &BTreeSet<Clock>, changed: &BTreeSet<String>,
        cache: &mut super::replica::ReceivedReferences,
    ) -> Result<()> {
        let rows = self.winning();
        let old = prior.winning();
        #[cfg(any(test, feature = "test-counts"))]
        for key in old.keys().chain(rows.keys()) {
            assert!(changed.contains(&key.id) || old.get(key) == rows.get(key));
        }
        let cached = cache.take().filter(|(source, _)| {
            std::ptr::eq(source.as_ptr(), old)
        });
        let refs = if let Some((_, mut refs)) = cached {
            for key in old.keys().filter(|key| changed.contains(&key.id)) {
                if key.schema == 1 && key.kind == "space" {
                    refs.roots.retain(|_, space| space != &key.id);
                }
                if key.schema == 1 && key.kind == "profile_deletion" {
                    refs.retired.remove(&key.id);
                }
                refs.set(key, None)?;
            }
            for (key, entry) in rows.iter().filter(|(key, _)| changed.contains(&key.id)) {
                refs.set(key, entry.operation.body.as_deref())?;
            }
            if refs.roots.len() != refs.spaces.len() * 3 {
                return Err(invalid("Two spaces claim the same root"));
            }
            if refs.roots.keys().any(|root| refs.items.contains_key(root)) {
                return Err(invalid("Item ID collides with a space root"));
            }
            refs
        } else {
            References::new(&rows.iter().filter_map(|(k, e)| Some((k, e.operation.body.as_deref()?))).collect())?
        };
        self.check_rows_with(prior, clocks, ReferenceCheck::Received, &refs)?;
        *cache = Some((std::sync::Arc::downgrade(self.rows.get().unwrap()), refs));
        Ok(())
    }

    pub(super) fn check_current(&self, prior: &State, clocks: &BTreeSet<Clock>) -> Result<()> {
        self.check_rows(prior, clocks, ReferenceCheck::Current)
    }

    fn check_rows(&self, prior: &State, clocks: &BTreeSet<Clock>, check: ReferenceCheck) -> Result<()> {
        let resulting = self
            .winning()
            .iter()
            .filter_map(|(k, e)| Some((k, e.operation.body.as_deref()?)))
            .collect();
        let refs = References::new(&resulting)?;
        self.check_rows_with(prior, clocks, check, &refs)
    }

    fn check_rows_with(&self, prior: &State, clocks: &BTreeSet<Clock>, check: ReferenceCheck, refs: &References) -> Result<()> {
        for (key, entry) in self.winning() {
            if prior.winning().get(key) == Some(entry) {
                continue;
            }
            let Some(raw) = entry.operation.body.as_deref() else {
                continue;
            };
            let Some(body) = records::parse(key, raw)? else {
                continue;
            };
            let former = prior
                .winning()
                .get(key)
                .and_then(|e| e.operation.body.as_deref())
                .map(|b| records::parse(key, b))
                .transpose()?
                .flatten();
            if let Body::Item(item) = &body {
                let hlc = &item.membership.hlc;
                let movement = Clock {
                    millis: hlc.millis,
                    counter: hlc.counter,
                    device: wire::unhex(&hlc.node)?,
                };
                let retained = matches!(&former,Some(Body::Item(old)) if old.same_placement(item) && old.membership.hlc==*hlc);
                let invalid_clock = if check != ReferenceCheck::Current {
                    !retained && (movement > entry.clock || !clocks.contains(&movement))
                } else {
                    movement > entry.clock
                };
                if invalid_clock {
                    return Err(invalid("Unverified membership clock"));
                }
            }
            if !refs.check_reference(&key.id, &body, former.as_ref(), check)
                && !(check == ReferenceCheck::Received && clocks.len() > 1
                    && refs.check_reference(&key.id, &body, former.as_ref(), ReferenceCheck::Current)
                    && self.winning().iter().any(|(key, entry)| {
                        entry.operation.verb == Verb::Delete
                            && prior.winning().get(key) != Some(entry)
                    }))
            {
                return Err(invalid("Unverified item reference"));
            }
        }
        Ok(())
    }
    fn required_keys(&self, prior: &State, refs: &References) -> Result<BTreeSet<Key>> {
        let mut keys = BTreeSet::new();
        let require_profile = |keys: &mut BTreeSet<Key>, profile: &str| {
            let deletion = Key::v1("profile_deletion", profile);
            if !prior.winning().contains_key(&deletion) {
                keys.insert(Key::v1("profile_name", profile));
            }
            keys.insert(deletion);
        };
        for (key, entry) in self.winning() {
            if prior.winning().get(key) == Some(entry) {
                continue;
            }
            let Some(raw) = entry.operation.body.as_deref() else {
                continue;
            };
            let Some(body) = records::parse(key, raw)? else {
                continue;
            };
            let profile = match &body {
                Body::Space(space) => Some(&space.profile),
                Body::Item(item) => {
                    let mut parent = item.membership.parent.as_ref();
                    while let Some(id) = parent {
                        if let Some(space) = refs.roots.get(id) {
                            keys.insert(Key::v1("space", space));
                            break;
                        }
                        if !keys.insert(Key::v1("item", id)) {
                            break;
                        }
                        parent = refs
                            .items
                            .get(id)
                            .and_then(|p| p.membership.parent.as_ref());
                    }
                    Some(&item.profile)
                }
                Body::RoutingRule(rule) => Some(&rule.profile),
                _ => None,
            };
            if let Some(profile) = profile {
                require_profile(&mut keys, profile);
            }
            let dest = match &body {
                Body::RoutingRule(rule) => Some(&rule.destination),
                Body::RoutingDefault(target) => Some(target),
                _ => None,
            };
            match dest {
                Some(Target::Space { id }) => {
                    keys.insert(Key::v1("space", id));
                }
                Some(Target::LittleWindow { profile }) => require_profile(&mut keys, profile),
                _ => {}
            }
        }
        Ok(keys)
    }
}
