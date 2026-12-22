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
        let mut corrections: BTreeMap<_, (_, Option<Vec<u8>>)> = BTreeMap::new();
        let mut changed = false;
        for intent in &mut self.image.queue {
            if matches!(intent.action, Action::Expire(_)) {
                corrections.clear();
                continue;
            }
            let mut modified = matches!(intent.action, Action::Capture { .. });
            if !modified && corrections.is_empty() && intent.local.is_empty() {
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
                if let Some(marker) = body.retention {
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
        self.image.queue.push_front(Intent {
            edits: BTreeMap::new(),
            history: BTreeMap::new(),
            plan: Plan::Open,
            id: crypto::random()?,
            before: vec![None; ops.len()],
            ops,
            references: references.into_iter().collect(),
            action: Action::Expire(latest),
            local: BTreeMap::new(),
            expires: 0,
        });
        Ok(true)
    }
}

impl Intent {
    fn settle(&mut self, now: u64, current: Option<crate::sync::clock::Reading>) -> Result<()> {
        let Action::Capture { reading, archived } = &mut self.action else {
            return Ok(());
        };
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
        }
        self.action = Action::Edit;
        Ok(())
    }
}
