use std::collections::{BTreeMap, BTreeSet};

use crate::model::{Op, Workspace};

use super::{
    Result,
    crypto::{Epoch, Opened},
    invalid,
    records::{self, Body, ItemBodyKind, ItemState, Target, fields},
    wire::{self, Clock, Coordinate, Device, Digest, Dot, Head, Key, Log, Operation, Value, Verb},
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Batch {
    pub head: Head,
    pub log: Log,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub dot: Dot,
    pub(super) generation: Option<Dot>,
    pub clock: Clock,
    pub operation: Operation,
    pub dependencies: Vec<Head>,
}

impl Entry {
    fn observed_by(&self, other: &Self) -> bool {
        self.dot.epoch < other.dot.epoch
            || self.dot.epoch == other.dot.epoch
                && other
                    .dependencies
                    .iter()
                    .any(|head| head.dot.device == self.dot.device && head.dot.seq >= self.dot.seq)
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

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct State {
    #[serde(skip)]
    rows: std::sync::OnceLock<std::sync::Arc<BTreeMap<Key, Entry>>>,
    pub(super) batches: BTreeMap<Dot, Batch>,
    heads: BTreeMap<Device, Head>,
    pub(super) epoch: u64,
    pub(super) checkpoint: Option<Digest>,
    pub(super) checkpoint_clock: Clock,
    pub(super) checkpoint_heads: Vec<Head>,
}

pub(super) struct SnapshotCut<'a> {
    pub base: Option<Digest>,
    pub heads: &'a [Head],
    pub epoch: &'a Epoch,
    pub rotation: bool,
    pub hash: Digest,
    pub relay_millis: u64,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.batches == other.batches && self.heads == other.heads && self.epoch == other.epoch
            && self.checkpoint == other.checkpoint && self.checkpoint_clock == other.checkpoint_clock
            && self.checkpoint_heads == other.checkpoint_heads
    }
}

impl Eq for State {}

impl State {
    pub fn head(&self, device: &Device) -> Option<Head> {
        self.heads.get(device).copied()
    }
    pub fn heads(&self) -> Vec<Head> {
        self.heads.values().copied().collect()
    }
    pub fn high_water(&self) -> Clock {
        self.batches
            .values()
            .filter(|batch| batch.head.dot.epoch == self.epoch)
            .map(|batch| batch.log.clock)
            .max()
            .unwrap_or_default()
            .max(self.checkpoint_clock)
    }

    pub(super) fn load_batch(&mut self, batch: Batch) {
        self.rows.take();
        let head = batch.head;
        self.epoch = self.epoch.max(head.dot.epoch);
        if head.dot.epoch == self.epoch
            && self
                .head(&head.dot.device)
                .is_none_or(|prior| head.dot.seq > prior.dot.seq)
        {
            self.heads.insert(head.dot.device, head);
        }
        self.batches.insert(head.dot, batch);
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
        self.rows.take();
        self.epoch = epoch;
        self.checkpoint = Some(hash);
        self.checkpoint_clock = clock;
        self.heads = heads.iter().map(|head| (head.dot.device, *head)).collect();
        self.checkpoint_heads = heads;
    }

    fn at(&self, heads: &[Head]) -> BTreeMap<Key, Vec<Entry>> {
        self.filtered_history(heads, |_| true)
    }

    pub(super) fn affected_rows(&self, keys: &BTreeSet<Key>) -> Result<BTreeMap<Key, Entry>> {
        let ids: BTreeSet<_> = keys.iter().map(|k| k.id.as_str()).collect();
        Self::selected(&self.filtered_history(&self.heads(), |key| {
            key.kind == "profile_name" || ids.contains(key.id.as_str())
        }))
    }

    fn filtered_history(&self, heads: &[Head], include: impl Fn(&Key) -> bool) -> BTreeMap<Key, Vec<Entry>> {
        let mut entries: BTreeMap<_, Vec<Entry>> = BTreeMap::new();
        let limits: BTreeMap<_, _> = heads
            .iter()
            .map(|head| ((head.dot.epoch, head.dot.device), head.dot.seq))
            .collect();
        for (dot, batch) in &self.batches {
            if dot.epoch >= self.epoch
                && limits
                    .get(&(dot.epoch, dot.device))
                    .is_none_or(|seq| dot.seq > *seq)
            {
                continue;
            }
            for op in &batch.log.operations {
                if !include(&op.key) { continue; }
                entries.entry(op.key.clone()).or_default().push(Entry {
                    dot: *dot,
                    generation: None,
                    clock: batch.log.clock,
                    operation: op.clone(),
                    dependencies: batch.log.dependencies.clone(),
                });
            }
        }
        let roots: BTreeMap<_, _> = entries
            .iter()
            .filter(|(k, _)| k.schema == 1 && records::entity(&k.kind))
            .filter_map(|(k, v)| Some((k.clone(), winner(k, v)?.clone())))
            .collect();
        entries.retain(|key, values| {
            let kind = if key.kind.starts_with("ext_item_") {
                "item"
            } else if key.kind.starts_with("ext_space_") {
                "space"
            } else if key.kind.starts_with("ext_rule_") {
                "routing_rule"
            } else if key.schema != 1 {
                return true;
            } else if key.kind == "last_selected" {
                "item"
            } else if let Some(owner) = fields::owner(&key.kind) {
                owner
            } else {
                return true;
            };
            if kind == key.kind || kind == "settings" {
                return true;
            }
            let Some(root) = roots.get(&Key::v1(kind, &key.id)) else {
                return false;
            };
            if root.operation.verb == Verb::Delete {
                return false;
            }
            values.retain(|v| v.dot == root.dot || root.observed_by(v));
            !values.is_empty()
        });
        entries
    }

    pub fn frontiers(&self) -> BTreeMap<Key, Vec<Entry>> {
        self.at(&self.heads())
            .into_iter()
            .map(|(key, entries)| {
                let max_activity = (key.schema == 1 && key.kind == "last_selected")
                    .then(|| max_activity(&entries))
                    .flatten()
                    .map(|e| e.dot);
                let frontier = entries
                    .iter()
                    .filter(|entry| {
                        Some(entry.dot) == max_activity
                            || !entries.iter().any(|other| entry.observed_by(other))
                    })
                    .cloned()
                    .collect();
                (key, frontier)
            })
            .collect()
    }

    pub(super) fn opaque_keys(&self) -> BTreeSet<Key> {
        self.batches
            .values()
            .flat_map(|batch| &batch.log.operations)
            .filter(|op| op.key.schema != 1)
            .map(|op| {
                Key::v1(
                    fields::owner(&op.key.kind).unwrap_or(&op.key.kind),
                    &op.key.id,
                )
            })
            .collect()
    }

    pub(super) fn opaque_key(&self, key: &Key) -> bool {
        self.batches
            .values()
            .flat_map(|batch| &batch.log.operations)
            .any(|op| {
                op.key.schema != 1
                    && fields::owner(&op.key.kind).unwrap_or(&op.key.kind) == key.kind
                    && op.key.id == key.id
            })
    }

    fn selected(history: &BTreeMap<Key, Vec<Entry>>) -> Result<BTreeMap<Key, Entry>> {
        let chosen: BTreeMap<_, _> = history
            .iter()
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
            Self::selected(&self.at(&self.heads())).expect("validated field groups").into()
        })
    }

    pub fn admit(
        &mut self,
        scope: &Epoch,
        opened: Opened,
        relay_millis: u64,
    ) -> Result<Option<Batch>> {
        self.admit_with_bound(scope, opened, Some(relay_millis))
    }

    pub(super) fn admit_with_bound(
        &mut self,
        scope: &Epoch,
        opened: Opened,
        relay_millis: Option<u64>,
    ) -> Result<Option<Batch>> {
        let header = &opened.header;
        if header.group != scope.group() || header.epoch != scope.epoch() {
            return Err(invalid("Verified blob belongs to another sync scope"));
        }
        let Coordinate::Log(seq) = header.coordinate else {
            return Err(invalid("Expected log blob"));
        };
        let dot = Dot {
            epoch: header.epoch,
            device: header.device,
            seq,
        };
        if let Some(accepted) = self.batches.get(&dot) {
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
        self.load_batch(batch.clone());
        Ok(Some(batch))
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
                .batches
                .get(&head.dot)
                .filter(|known| known.head == *head)
                .ok_or_else(|| invalid("Missing or contradictory dependency"))?;
            if (dependency.log.clock.millis, dependency.log.clock.counter)
                >= (log.clock.millis, log.clock.counter)
                || dependency.log.dependencies.iter().any(|prior| {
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
        let history = self.at(&log.dependencies);
        let computed;
        let selected = if let Some(rows) = self.rows.get().filter(|_| log.dependencies == self.heads()) {
            rows.as_ref()
        } else {
            computed = Self::selected(&history)?;
            &computed
        };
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
            let seen = history.contains_key(&op.key);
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
                return Err(invalid("Initial-ready requires the genesis author or its confirmed recovery replacement"));
            }
            match &op.body {
                Some(body) => {
                    records::parse(&op.key, body)?;
                    resulting.insert(&op.key, body);
                }
                None => {
                    resulting.remove(&op.key);
                }
            }
        }
        References::new(&resulting)?.validate(&operations, &old, log.clock)
    }

    pub fn workspace(&self, bindings_and_local_state: &Workspace) -> Result<Workspace> {
        let mut projected = bindings_and_local_state.clone();
        let ops = self.materialization(bindings_and_local_state, &projected, &BTreeSet::new())?;
        for op in &ops {
            projected.apply(op);
        }
        projected.repair_tree();
        projected.collapse_splits();
        Ok(projected)
    }

    pub(super) fn materialization(
        &self,
        before: &Workspace,
        local: &Workspace,
        pending: &BTreeSet<Key>,
    ) -> Result<Vec<Op>> {
        let winning = self.winning();
        let retired: BTreeSet<_> = winning
            .keys()
            .filter(|key| key.schema == 1 && key.kind == "profile_deletion")
            .map(|key| key.id.clone())
            .collect();
        let mut ops = Vec::new();
        for (key, entry) in winning {
            if pending.contains(key) || key.schema != 1 {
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
            if !winning.contains_key(&visit)
                && !pending.contains(&visit)
                && winning.get(&Key::v1("item", id)).is_some_and(|e| e.generation.is_some())
            {
                ops.extend(records::deletion(local, &visit));
            }
        }
        Ok(ops)
    }

    pub fn snapshot_value(&self, base: Option<Digest>) -> Value {
        self.snapshot_value_at(base, self.high_water())
    }

    pub(super) fn frontier_digest(&self) -> Digest {
        let value = self.snapshot_value(None);
        super::crypto::digest(&wire::encode(&value.as_array().expect("snapshot tuple")[3]))
    }

    pub(super) fn snapshot_value_at(&self, base: Option<Digest>, floor: Clock) -> Value {
        wire::array([
            wire::optional(base),
            wire::array(self.heads.values().map(Head::value)),
            floor.value(),
            wire::array(self.retained().into_iter().map(|(dot, keys)| {
                let mut log = self.batches[&dot].log.clone();
                log.operations.retain(|op| keys.contains(&op.key));
                wire::array([
                    wire::uint(dot.epoch),
                    wire::bytes(dot.device),
                    wire::uint(dot.seq),
                    wire::bytes(wire::encode(&log.value())),
                ])
            })),
        ])
    }

    fn retained(&self) -> BTreeMap<Dot, BTreeSet<Key>> {
        let mut retained = BTreeMap::<Dot, BTreeSet<Key>>::new();
        for (key, entries) in self.frontiers() {
            for entry in entries {
                retained.entry(entry.dot).or_default().insert(key.clone());
            }
        }
        retained
    }

    pub(super) fn advance_checkpoint(&mut self, hash: Digest) {
        let retained = self.retained();
        self.set_checkpoint(self.epoch, hash, self.high_water(), self.heads());
        self.batches.retain(|dot, batch| {
            let Some(keys) = retained.get(dot) else { return false };
            batch.log.operations.retain(|op| keys.contains(&op.key));
            batch.log.operations.shrink_to_fit();
            true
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
        let bound = |dot: Dot| {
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
            let dot = Dot {
                epoch: wire::natural(group_epoch)?,
                device: wire::fixed(author)?,
                seq: wire::natural(seq)?,
            };
            let head = bound(dot).ok_or_else(|| invalid("Retained dot outside snapshot cutoff"))?;
            if dot.epoch > cut_epoch
                || state
                    .batches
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
                records::validate_key(&op.key)?;
                if let Some(body) = &op.body {
                    if op.key.schema == 1 && fields::owner(&op.key.kind).is_some() {
                        records::json::value(body)?;
                    } else {
                        records::parse(&op.key, body)?;
                    }
                }
            }
            state.batches.insert(
                dot,
                Batch {
                    head: Head {
                        dot,
                        digest: if head.dot == dot {
                            head.digest
                        } else {
                            [0; 32]
                        },
                    },
                    log,
                },
            );
        }
        let history = state.at(scope.heads);
        let selected = Self::selected(&history)?;
        for (key, values) in &history {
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
        state.rows.set(selected.into()).unwrap();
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
    entries
        .iter()
        .filter(|entry| !entries.iter().any(|other| entry.observed_by(other)))
        .max_by_key(|entry| {
            (
                records::entity(&key.kind) && entry.operation.verb == Verb::Delete,
                entry.rank(),
            )
        })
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

impl References {
    pub(super) fn new(resulting: &BTreeMap<&Key, &[u8]>) -> Result<Self> {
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

    pub(super) fn has_parent(&self, id: &str) -> bool {
        self.items.contains_key(id)
            || self
                .roots
                .get(id)
                .is_some_and(|space| self.spaces.contains_key(space))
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

    pub(super) fn placement(&self, id: &str, item: &records::ItemBody) -> bool {
        self.valid_path(id, item, true)
    }

    fn valid_path(&self, id: &str, item: &records::ItemBody, allow_space: bool) -> bool {
        let mut top = item;
        let mut visited = BTreeSet::from([id]);
        let mut parent = item.membership.parent.as_deref();
        while let Some(id) = parent {
            if !visited.insert(id) {
                return false;
            }
            if let Some(space) = self.roots.get(id).and_then(|root| self.spaces.get(root)) {
                return allow_space
                    && space.profile == item.profile
                    && (space.favorites != id || matches!(top.kind, ItemBodyKind::Tab { .. }));
            }
            let Some(ancestor) = self
                .items
                .get(id)
                .filter(|ancestor| ancestor.profile == item.profile)
            else {
                return false;
            };
            if !matches!(
                (&ancestor.kind, &top.kind),
                (ItemBodyKind::Folder, _)
                    | (
                        ItemBodyKind::Split { .. },
                        ItemBodyKind::Split { .. } | ItemBodyKind::Tab { .. }
                    )
            ) {
                return false;
            }
            top = ancestor;
            parent = ancestor.membership.parent.as_deref();
        }
        top.state == ItemState::Archived
            && (self.profiles.contains(&item.profile) || self.retired.contains(&item.profile))
    }

    pub(super) fn accepts(&self, id: &str, body: &Body, former: Option<&Body>) -> bool {
        match body {
            Body::Space(space) => {
                self.profiles.contains(&space.profile) && !self.retired.contains(&space.profile)
            }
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
                        !ownership_changed
                            || self.profiles.contains(&item.profile)
                                && !self.retired.contains(&item.profile),
                    )
            }
            Body::RoutingRule(rule) => {
                self.profiles.contains(&rule.profile)
                    && self.target(&rule.destination, Some(&rule.profile))
            }
            Body::RoutingDefault(target) => self.target(target, None),
            Body::LastSelected(_) => self.items.contains_key(id),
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
