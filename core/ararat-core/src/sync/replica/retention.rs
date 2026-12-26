use super::*;
use crate::model::{ItemKind, Lifecycle};
use crate::sync::clock::Sample;
use records::ItemBody;

const DAY: u64 = 86_400_000;
const YEAR: u64 = 365 * DAY;

#[derive(Default)]
pub struct ArchiveRetention {
    pub deadlines: BTreeMap<String, u64>,
    pub within_week: usize,
    pub overdue: usize,
}

impl Replica<'_> {
    pub(super) fn settle_captures(&mut self, now: u64) -> Result<()> {
        keep_folder_exemptions(&mut self.image.queue, &self.image.state)?;
        let mut corrections: BTreeMap<_, (_, Option<Vec<u8>>)> = BTreeMap::new();
        let mut latest = BTreeMap::new();
        for intent in &self.image.queue {
            if matches!(intent.action, Action::Capture { imported_at: Some(_), .. }) {
                for op in intent.ops.iter().filter(|op| op.key.kind == "last_selected") {
                    if let Some(raw) = self.image.state.winning().get(&op.key).and_then(|e| e.operation.body.as_ref())
                        && serde_json::from_slice::<u64>(raw)? > now / 60
                    {
                        latest.insert(op.key.id.clone(), self.image.state.past_activity(&op.key.id, now.saturating_mul(1000))?);
                    }
                }
            }
        }
        let mut changed = false;
        for intent in &mut self.image.queue {
            if matches!(intent.action, Action::Expire(_)) {
                corrections.clear();
                continue;
            }
            let mut modified = matches!(intent.action, Action::Capture { .. });
            let importing = matches!(intent.action, Action::Capture { imported_at: Some(_), .. });
            if latest.is_empty() && !modified && corrections.is_empty() && intent.local.is_empty() {
                continue;
            }
            let original = intent.ops.clone();
            intent.settle(now, self.pins.clock())?;
            for ((op, before), old) in intent.ops.iter_mut().zip(&mut intent.before).zip(original) {
                if let Some((local, settled)) = corrections.remove(&op.key)
                    && *before == local
                {
                    if op.body == old.body {
                        let edit = records::Edit::between(op.key.clone(), local, op.body.clone())?;
                        op.body = edit
                            .reapply(settled.as_deref())
                            .map_err(records::ApplyError::error)?;
                    }
                    *before = settled;
                    modified = true;
                }
                if op.key.kind == "last_selected" && let Some(previous) = latest.get_mut(&op.key.id) {
                    if let Some(raw) = &mut op.body {
                        let minute: u64 = serde_json::from_slice(raw)?;
                        *previous = (*previous).max(Some(minute).filter(|m| *m <= now / 60));
                        if importing && let Some(at) = previous {
                            *raw = serde_json::to_vec(at)?;
                        }
                    } else {
                        *previous = None;
                    }
                }
                if op.body != old.body {
                    intent.local.entry(op.key.clone()).or_insert(old.body);
                }
                if let Some(local) = intent.local.get(&op.key) {
                    corrections.insert(op.key.clone(), (local.clone(), op.body.clone()));
                }
            }
            if modified {
                intent.id = crypto::random()?;
                changed = true;
            }
        }
        if changed {
            self.save()?;
        }
        Ok(())
    }

    pub fn archive_removals(&self) -> Result<usize> {
        let count: i64 = self
            .db
            .query_row("SELECT count FROM sync_removals WHERE slot=1", [], |row| {
                row.get(0)
            })
            .optional()?
            .unwrap_or(0);
        usize::try_from(count).map_err(|_| invalid("Invalid removal count"))
    }

    pub fn dismiss_archive_removals(&mut self, shown: usize) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        let anchor: Vec<u8> = tx.query_row(
            "SELECT anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
            [],
            |row| row.get(0),
        )?;
        if self.anchor.as_ref() != Some(&anchor) || self.pins.read()? != self.anchor {
            return Err(invalid("Stale writer"));
        }
        tx.execute(
            "UPDATE sync_removals SET count=max(0,count-?1) WHERE slot=1",
            [i64::try_from(shown).map_err(|_| invalid("Invalid removal count"))?],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn archive_retention(&self, local: &Workspace, now: u64) -> Result<ArchiveRetention> {
        let view = self.workspace(local)?;
        self.deadlines(&view, now)
    }

    fn deadlines(&self, view: &Workspace, now: u64) -> Result<ArchiveRetention> {
        let mut result = ArchiveRetention::default();
        let protected = view.archive_selection_protection();
        let mut markers = BTreeMap::new();
        for (key, entry) in self.state().winning() {
            if key.kind == "item"
                && let Some(raw) = &entry.operation.body
            {
                let body: ItemBody = serde_json::from_slice(raw)?;
                if body.state == records::ItemState::Archived && let Some(marker) = body.retention {
                    markers.insert(key.id.as_str(), marker);
                }
            }
        }
        for op in self.image.queue.iter().flat_map(|i| &i.ops) {
            if op.key.kind == "item"
                && let Some(start) = markers.get(op.key.id.as_str())
                && let Some(raw) = &op.body
                && serde_json::from_slice::<ItemBody>(raw)?.retention != Some(*start)
            {
                markers.remove(op.key.id.as_str());
            }
        }
        for item in view.items.values() {
            let id = &item.id;
            if !matches!(item.kind, ItemKind::Tab { .. }) || protected.contains(id) {
                continue;
            }
            let Some(root) = view
                .ancestors(id)
                .find(|a| matches!(a.lifecycle, Lifecycle::Archived | Lifecycle::Closed))
            else {
                continue;
            };
            let Some(start) = markers.get(root.id.as_str()) else {
                continue;
            };
            let Some(deadline) = start.checked_add(YEAR) else {
                continue;
            };
            result.deadlines.insert(id.clone(), deadline);
            result.within_week += usize::from(deadline <= now.saturating_add(7 * DAY));
            result.overdue += usize::from(deadline <= now);
        }
        Ok(result)
    }

    pub(super) fn queue_expired(
        &mut self,
        local: &Workspace,
        client: &Client<'_>,
        now: u64,
    ) -> Result<bool> {
        if self.db.table_exists(None, "records")?
            && let empty = self.image.empty_splits(&self.local_workspace()?, &HashSet::new(), None)?
            && !empty.is_empty()
        {
            let ops = empty.into_iter().take(64).map(|id| Operation {
                key: Key::v1("item", &id), verb: Verb::Delete, body: None,
            }).collect();
            return self.queue_removal(ops, Vec::new(), Action::EmptySplits);
        }
        if now < self.image.expiry_retry {
            return Ok(false);
        }
        let view = self.workspace(local)?;
        let report = self.deadlines(&view, now.saturating_mul(1000))?;
        if report.overdue == 0 {
            return Ok(false);
        }
        let Ok(seconds) = client.fresh_time() else {
            return Ok(false);
        };
        let fresh = seconds.saturating_mul(1000);
        let mut ops = vec![];
        let mut references = BTreeSet::new();
        let mut latest = 0;
        for (id, deadline) in report.deadlines {
            if deadline > fresh {
                continue;
            }
            for ancestor in view.ancestors(&id) {
                references.insert(Key::v1("item", &ancestor.id));
            }
            if let Some(split) = view.outermost_split(&id) {
                references.extend(
                    view.outline_entries(&split)
                        .into_iter()
                        .map(|(_, pane, _)| Key::v1("item", &pane.id)),
                );
            }
            if let Some(space) = view.space_of(&id) {
                references.insert(Key::v1("space", &space.id));
            }
            latest = latest.max(deadline - YEAR);
            ops.push(Operation {
                key: Key::v1("item", &id),
                verb: Verb::Delete,
                body: None,
            });
            if ops.len() == 128 {
                break;
            }
        }
        if ops.is_empty() {
            return Ok(false);
        }
        self.queue_removal(ops, references.into_iter().collect(), Action::Expire(latest))
    }

    fn queue_removal(&mut self, ops: Vec<Operation>, references: Vec<Key>, action: Action) -> Result<bool> {
        self.image.queue.push_front(Intent {
            edits: BTreeMap::new(),
            history: BTreeMap::new(),
            plan: Plan::Open,
            id: crypto::random()?,
            before: vec![None; ops.len()],
            ops,
            references,
            action,
            local: BTreeMap::new(),
            expires: 0,
        });
        Ok(true)
    }
}

pub(super) fn relay_millis(pins: &dyn PinStorage) -> u64 {
    pins.relay_sample().map_or_else(
        || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
        |sample| sample.relay_millis,
    )
}

fn pending_activity(db: &Connection, now: &Sample) -> Result<BTreeMap<String, (u64, u64)>> {
    let mut pending: BTreeMap<String, (u64, Vec<u64>)> = BTreeMap::new();
    let mut image = pending_image(db)?;
    for mut intent in std::mem::take(&mut image.queue) {
        let recorded = intent.ops.clone();
        intent.settle(now.relay_millis / 1000, Some(now.reading.clone()))?;
        for (old, op) in recorded.iter().zip(&intent.ops) {
            if op.key.kind != "last_selected" { continue; }
            let local = intent.local.get(&op.key).unwrap_or(&old.body);
            if let (Some(local), Some(settled)) = (local, &op.body) {
                let (recorded, minutes) = pending.entry(op.key.id.clone()).or_default();
                *recorded = serde_json::from_slice(local)?;
                minutes.push(serde_json::from_slice(settled)?);
            }
        }
    }
    pending.into_iter().map(|(id, (recorded, mut minutes))| {
        journal::load_frontier(db, &mut image.state, &Key::v1("last_selected", &id))?;
        minutes.extend(image.state.past_activity(&id, now.relay_millis)?);
        let latest = minutes.into_iter().max_by_key(|minute| (*minute <= now.relay_millis / 60_000, *minute));
        Ok((id, (recorded, latest.unwrap_or(recorded))))
    }).collect()
}

impl crate::storage::Store {
    fn uses_mac_clock(&self, pins: std::sync::Arc<dyn PinStorage>) -> Result<bool> {
        if self.relay_unknown.load(std::sync::atomic::Ordering::Acquire) { return Ok(true); }
        self.sync_transaction(move |tx| Ok(creator::retired(tx, pins.as_ref()).is_ok_and(|image| image.is_some())))
    }

    pub fn read_archive_clock(&self, transport: &dyn crate::sync::transport::Transport, origin: Option<&str>) -> Result<()> {
        let Some(pins) = self.pins.clone().filter(|_| self.replica_active()) else { return Ok(()) };
        let origin = origin.filter(|origin| crate::sync::transport::validate_origin(origin).is_ok());
        self.relay_unknown.store(origin.is_none(), std::sync::atomic::Ordering::Release);
        let Some(origin) = origin else { return Ok(()) };
        if pins.relay_sample().is_some() || self.uses_mac_clock(pins)? { return Ok(()); }
        crate::sync::transport::read_clock(transport, origin)
    }

    pub fn keep_later_activity(&self, local: &mut Workspace, imported: &mut std::collections::HashMap<String, u64>, now: u64) -> Result<()> {
        let relay_now = self.archive_time(local, now)?.unwrap_or(now);
        imported.retain(|id, at| local.last_selected.get(id)
            .is_none_or(|used| relay_now.saturating_sub(now.saturating_sub(*at)) > *used));
        Ok(())
    }

    pub fn archive_time(&self, local: &mut Workspace, now: u64) -> Result<Option<u64>> {
        let Some(pins) = self.pins.clone().filter(|_| self.replica_active()) else { return Ok(Some(now)) };
        let Some(sample) = pins.relay_sample() else { return Ok(self.uses_mac_clock(pins)?.then_some(now)) };
        let relay_now = sample.relay_millis;
        let Some((stored, pending)) = self.sync_transaction(move |tx| {
            if retired_clock(tx, pins.as_ref()) { return Ok(None); }
            let mut stored = tx.prepare("SELECT id, CAST(body AS INTEGER) FROM records WHERE kind='last_selected'")?
                .query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))?
                .collect::<rusqlite::Result<Vec<(String, u64)>>>()?;
            let pending = pending_activity(tx, &sample).ok();
            if let Some(pending) = &pending {
                for (id, at) in &mut stored {
                    if pending.contains_key(id) { continue; }
                    let mut state = State::default();
                    journal::load_frontier(tx, &mut state, &Key::v1("last_selected", id))?;
                    if let Some(minute) = state.past_activity(id, relay_now)?
                        && minute > *at / 60_000
                    {
                        *at = minute * 60_000;
                    }
                }
            }
            Ok(Some((stored, pending)))
        })? else { return Ok(Some(now)) };
        for (id, at) in stored {
            if let Some(shown) = local.last_selected.get_mut(&id) { *shown = at; }
        }
        let Some(pending) = pending else { return Ok(Some(relay_now.min(now))) };
        for (id, (recorded, settled)) in pending {
            if let Some(at) = local.last_selected.get_mut(&id).filter(|at| **at / 60_000 == recorded) {
                *at = settled * 60_000;
            }
        }
        Ok(Some(relay_now))
    }
}

pub(super) fn keep_folder_exemptions(queue: &mut VecDeque<Intent>, state: &State) -> Result<()> {
    let Some(last) = queue.iter().rposition(|intent| {
        matches!(intent.action, Action::Capture { .. })
            && intent.ops.iter().any(|op| op.verb == Verb::Delete && op.key.kind == "item")
    }) else { return Ok(()) };
    let mut pending = BTreeMap::new();
    for (index, intent) in queue.iter_mut().enumerate().take(last + 1) {
        if let Action::Capture { archived, .. } = &mut intent.action {
            let current = |id: &str| -> Result<Option<(ItemBody, bool)>> {
                let key = Key::v1("item", id);
                let (raw, captured) = pending.get(id).copied().unwrap_or_else(|| {
                    (state.winning().get(&key).and_then(|e| e.operation.body.as_deref()), false)
                });
                let Some(raw) = raw else { return Ok(None) };
                let item: ItemBody = serde_json::from_slice(raw)?;
                let started = captured || item.retention.is_some();
                Ok(Some((item, started)))
            };
            if filter_exempt_folders(&intent.ops, &intent.before, archived, current)? {
                intent.id = crypto::random()?;
            }
        }
        if index == last { break; }
        for op in &intent.ops {
            let captured = matches!(&intent.action, Action::Capture { archived, .. } if archived.contains(&op.key.id));
            if op.key.kind == "item" && (captured || intent.local.contains_key(&op.key)) {
                pending.insert(op.key.id.as_str(), (op.body.as_deref(), captured));
            }
        }
    }
    Ok(())
}

fn filter_exempt_folders(
    ops: &[Operation],
    before: &[Option<Vec<u8>>],
    archived: &mut BTreeSet<String>,
    current: impl Fn(&str) -> Result<Option<(ItemBody, bool)>>,
) -> Result<bool> {
    let mut folders = BTreeMap::new();
    for (op, prior) in ops.iter().zip(before) {
        if op.key.kind == "item" && op.verb == Verb::Delete && let Some(raw) = prior {
            let item: ItemBody = serde_json::from_slice(raw)?;
            if matches!(item.kind, records::ItemBodyKind::Folder) {
                folders.insert(op.key.id.as_str(), item);
            }
        }
    }
    let mut exempt = BTreeSet::new();
    for (&id, folder) in &folders {
        let mut ancestor = id.to_owned();
        let mut seen = BTreeSet::new();
        while seen.insert(ancestor.clone()) {
            let (item, started) = match folders.get(ancestor.as_str()) {
                Some(item) => (item.clone(), item.state == records::ItemState::Archived
                    && current(&ancestor)?.is_some_and(|(_, started)| started)),
                None => match current(&ancestor)? {
                    Some(found) => found,
                    None => break,
                },
            };
            if item.profile != folder.profile { break; }
            if item.state == records::ItemState::Archived {
                if !started { exempt.insert(id); }
                break;
            }
            let Some(parent) = item.membership.parent else { break };
            ancestor = parent;
        }
    }
    if exempt.is_empty() { return Ok(false); }
    let count = archived.len();
    for (op, prior) in ops.iter().zip(before) {
        if op.key.kind == "item" && archived.contains(&op.key.id) && let Some(raw) = prior {
            let item: ItemBody = serde_json::from_slice(raw)?;
            if let Some(parent) = item.membership.parent.as_deref()
                && exempt.contains(parent) && folders[parent].profile == item.profile
            {
                archived.remove(&op.key.id);
            }
        }
    }
    Ok(archived.len() != count)
}

impl Intent {
    fn settle(&mut self, now: u64, current: Option<crate::sync::clock::Reading>) -> Result<()> {
        let Action::Capture { reading, archived, imported_at, .. } = &mut self.action else {
            return Ok(());
        };
        let untimed = reading.is_none();
        let millis = now.saturating_mul(1000);
        let at = current.map_or(millis, |current| {
            Sample {
                reading: current,
                relay_millis: millis,
            }
            .captured_millis(reading.as_ref())
        });
        for op in &mut self.ops {
            if op.key.kind == "item"
                && archived.contains(&op.key.id)
                && let Some(raw) = &mut op.body
            {
                let mut item: ItemBody = serde_json::from_slice(raw)?;
                item.retention = Some(at);
                *raw = serde_json::to_vec(&item)?;
            }
            if op.key.kind == "last_selected" && let Some(raw) = &mut op.body {
                let local: u64 = serde_json::from_slice(raw)?;
                let age = imported_at.map_or(0, |wall| (wall / 60_000).saturating_sub(local));
                let minute = if untimed { local.min(at / 60_000) } else { (at / 60_000).saturating_sub(age) };
                *raw = serde_json::to_vec(&minute)?;
            }
        }
        self.action = Action::Edit;
        Ok(())
    }
}
