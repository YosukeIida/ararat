use super::*;
use crate::sync::clock::Reading;

const DAY: u64 = 86400;
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub(super) relay: u64,
    pub(super) wall: u64,
    pub(super) reading: Option<Reading>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Contacts {
    pub(super) installed: Option<Contact>,
    pub(super) pending: Option<(Digest, Contact)>,
    pub(super) confirmed: Option<(u64, Contact)>,
    pub(super) blocked_since: Option<u64>,
}
impl Contacts {
    pub(super) fn absent(&self, now: &Contact) -> bool {
        let (Some((accepted, confirmed)), Some(installed)) = (&self.confirmed, &self.installed)
        else {
            return false;
        };
        let duration = 30 * DAY;
        if now.relay.saturating_sub(*accepted) < duration {
            return false;
        }
        [confirmed, installed].into_iter().all(|then| {
            let (Some(a), Some(b)) = (&then.reading, &now.reading) else {
                return false;
            };
            let wall = now.wall.saturating_sub(then.wall);
            let elapsed = b.monotonic_millis.saturating_sub(a.monotonic_millis);
            a.boot == b.boot
                && !a.boot.is_empty()
                && wall >= duration
                && elapsed >= duration * 1000
                && elapsed.abs_diff(wall.saturating_mul(1000)) <= 2000
                && now.relay.saturating_sub(then.relay) >= duration
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopReason {
    ClockConflict,
    #[serde(alias = "MembershipChanged")]
    MissingProofs,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    pub reason: StopReason,
    pub edits: usize,
    pub generation: u64,
}
#[derive(Serialize, Deserialize)]
pub(super) enum Recovery {
    Normal,
    Stopped(StopReason, u64),
    Matching { floor: u64, edits: usize, #[serde(default)] confirmed: bool },
    Fork(Vec<Vec<u8>>),
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    NotRemoved { devices: Vec<Device> },
    Matched {
        discarded: usize,
    },
    RestoreDiscarded {
        key: Key,
        title: String,
        url: Option<String>,
        reason: RestoreLoss,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RestoreLoss {
    RemoteDeletion,
    RetryDeadline,
    LocalClear,
    LocalExpiry,
    AutomaticReset,
}

impl Notice {
    pub(super) fn restore(key: Key, item: Option<records::ItemBody>, reason: RestoreLoss) -> Self {
        let (title, url) = match item {
            Some(records::ItemBody {
                title,
                kind: records::ItemBodyKind::Tab { url, saved_title },
                ..
            }) => (
                title.into_iter().chain(saved_title)
                    .find(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| url.clone()),
                Some(url),
            ),
            other => (
                other
                    .and_then(|item| item.title)
                    .filter(|title| !title.trim().is_empty())
                    .unwrap_or_else(|| key.id.clone()),
                None,
            ),
        };
        Self::RestoreDiscarded {
            key,
            title,
            url,
            reason,
        }
    }
}

impl Image {
    pub(super) fn pending_tab_changes(&self, reset: bool) -> Result<BTreeSet<String>> {
        let mut changed = BTreeSet::new();
        for intent in &self.queue {
            if !matches!(intent.action, Action::Edit | Action::Capture { .. }) { continue; }
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                if reset && restores_tab(op, before) { changed.insert(op.key.id.clone()); }
                if op.key.kind != "item" { continue; }
                let include = match op.verb {
                    Verb::Create | Verb::Restore => reset,
                    Verb::Put => {
                        let Some(prior) = item_body(&op.key, before.as_deref())? else { continue };
                        let Some(next) = item_body(&op.key, op.body.as_deref())? else { continue };
                        prior.membership.parent != next.membership.parent
                            || reset && prior.state == records::ItemState::Archived && next.state == records::ItemState::Live
                    }
                    _ => false,
                };
                if include { changed.insert(op.key.id.clone()); }
            }
        }
        Ok(changed)
    }

    pub(super) fn notify_deleted_tabs(&mut self, old: &State, db: &Connection, local_deletions: &BTreeMap<Key, RestoreLoss>) -> Result<BTreeSet<Key>> {
        let mut obsolete = BTreeSet::new();
        let mut created = BTreeSet::new();
        for intent in &self.queue {
            for op in &intent.ops {
                if op.key.kind != "item" { continue; }
                if matches!(op.verb, Verb::Create | Verb::Restore) {
                    obsolete.remove(&op.key);
                    created.insert(&op.key);
                } else if op.verb == Verb::Put
                    && !created.contains(&op.key)
                    && let Some(previous) = old.winning().get(&op.key)
                    && previous.operation.body.is_some()
                    && match self.state.winning().get(&op.key) {
                        Some(e) if e.operation.body.is_some() => e.generation != previous.generation && e.operation.verb == Verb::Restore,
                        _ => intent.plan == Plan::Oversized,
                    }
                {
                    obsolete.insert(op.key.clone());
                }
            }
        }
        let mut deleted = old.winning().iter().filter(|(key, entry)| {
            key.kind == "item"
                && entry.operation.body.is_some()
                && (obsolete.contains(*key) || self.state.winning().get(*key).is_some_and(|e| e.operation.verb == Verb::Delete))
        }).peekable();
        if self.queue.is_empty() || deleted.peek().is_none() {
            return Ok(obsolete);
        }
        let mut edits = BTreeMap::new();
        let mut reopened = BTreeSet::new();
        let moved = self.pending_tab_changes(false)?;
        for intent in &self.queue {
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                if restores_tab(op, before) { reopened.insert(op.key.id.as_str()); }
                if op.key.kind == "item" {
                    edits.entry(op.key.id.as_str()).or_insert_with(Vec::new).push((op, before));
                }
            }
        }
        let local = if (!moved.is_empty() || local_deletions.values().any(|r| *r == RestoreLoss::LocalClear))
            && db.table_exists(None, "records")?
        {
            Some(crate::storage::load(db)?)
        } else {
            None
        };
        'deleted: for (key, _) in deleted {
            let reason = local_deletions.get(key).copied().unwrap_or(RestoreLoss::RemoteDeletion);
            if obsolete.contains(key)
                && self.queue.iter().any(|i| i.plan == Plan::Oversized && i.ops.iter().any(|op| &op.key == key))
                && let Some((op, _)) = edits[&key.id.as_str()].last()
                && let Some(item) = item_body(key, op.body.as_deref())?
                && !matches!(item.kind, records::ItemBodyKind::Split { .. })
            {
                self.notices.push(Notice::restore(key.clone(), Some(item), reason));
                continue;
            }
            if reason == RestoreLoss::LocalClear
                && self.queue.iter().any(|intent| matches!(&intent.action,
                    Action::Capture { restored, .. } if restored.contains(&key.id)))
                && let Some(workspace) = &local
                && let Some(item) = workspace.items.get(&key.id)
                && matches!(item.kind, crate::model::ItemKind::Tab { .. })
            {
                self.notices.push(Notice::restore(key.clone(), records::project_item(item.clone(), workspace), RestoreLoss::LocalClear));
                continue;
            }
            let mut current = key.clone();
            let mut seen = BTreeSet::new();
            let mut tab = None;
            while seen.insert(current.id.clone()) {
                let mut restored = false;
                let item = match edits.get(current.id.as_str()) {
                    Some(ops) => {
                        let mut latest = None;
                        for (op, before) in ops {
                            latest = item_body(&op.key, op.body.as_deref())?;
                            restored = op.verb == Verb::Put
                                && latest.as_ref().is_some_and(|i| i.state == records::ItemState::Live)
                                && (restored || item_body(&op.key, before.as_deref())?
                                    .is_some_and(|i| i.state == records::ItemState::Archived));
                        }
                        latest
                    }
                    None => item_body(
                        &current,
                        old.winning()
                            .get(&current)
                            .and_then(|e| e.operation.body.as_deref()),
                    )?,
                };
                let Some(item) = item else { break };
                if item.state != records::ItemState::Live {
                    break;
                }
                let parent = item.membership.parent.clone();
                if current == *key {
                    let records::ItemBodyKind::Tab { url, .. } = &item.kind else { break };
                    if reason == RestoreLoss::RemoteDeletion && self.deleted_elsewhere(key)
                        && let Some((_, before)) = edits.get(key.id.as_str()).and_then(|ops| ops.first())
                        && let Some(prior) = item_body(key, before.as_deref())?
                        && let records::ItemBodyKind::Tab { url: old_url, .. } = &prior.kind
                        && (prior.title != item.title || old_url != url)
                    {
                        self.notices.push(Notice::restore(key.clone(), Some(item), reason));
                        continue 'deleted;
                    }
                    tab = Some(item);
                }
                if restored || reopened.contains(current.id.as_str()) {
                    self.notices.push(Notice::restore(
                        key.clone(),
                        tab,
                        reason,
                    ));
                    continue 'deleted;
                }
                let Some(id) = parent else { break };
                current = Key::v1("item", &id);
            }
            if let Some(local) = &local
                && let Some(item) = local.items.get(&key.id)
                && matches!(item.kind, crate::model::ItemKind::Tab { .. })
                && !local.is_archived(&key.id)
                && local.ancestors(&key.id).any(|ancestor| moved.contains(ancestor.id.as_str()))
                && let Some(space) = local.space_of(&key.id)
                && self.state.winning().get(&Key::v1("space", &space.id))
                    .is_none_or(|entry| entry.operation.verb != Verb::Delete)
                && let Some(body) = records::project_item(item.clone(), local)
            {
                self.notices.push(Notice::restore(key.clone(), Some(body), reason));
            }
        }
        Ok(obsolete)
    }

    pub(super) fn discard_ops(&mut self, due: &BTreeSet<Key>) -> Result<BTreeSet<Key>> {
        let mut removed = BTreeSet::new();
        let mut created = BTreeSet::new();
        for intent in &mut self.queue {
            for op in &intent.ops {
                if op.key.kind == "item" && matches!(op.verb, Verb::Create | Verb::Restore) {
                    created.insert(op.key.id.clone());
                }
            }
            let mut changed = false;
            for i in (0..intent.ops.len()).rev() {
                let op = &intent.ops[i];
                let owner = Key::v1(family(&op.key), &op.key.id);
                let orphan = owner.kind == "item"
                    && !created.contains(&owner.id)
                    && self
                        .state
                        .winning()
                        .get(&owner)
                        .is_none_or(|e| e.operation.body.is_none());
                if orphan || due.contains(&op.key) || due.contains(&owner) {
                    removed.insert(op.key.clone());
                    intent.remove_op(i);
                    changed = true;
                }
            }
            if changed {
                intent.id = crypto::random()?;
                intent.expires = 0;
            }
        }
        self.queue.retain(|i| !i.ops.is_empty());
        if !removed.is_empty() {
            let held = self.queue.iter().any(|i| i.plan.held().is_some());
            for intent in &mut self.queue {
                let count = intent.references.len();
                intent.references.retain(|key| !removed.contains(key));
                let release = !held && intent.plan == Plan::Dependent;
                if release {
                    intent.plan = Plan::Packed;
                }
                if release || count != intent.references.len() {
                    intent.id = crypto::random()?;
                    intent.expires = 0;
                }
            }
        }
        Ok(removed)
    }
}

impl Replica<'_> {
    pub fn notices(&self) -> &[Notice] {
        &self.image.notices
    }
    pub fn restore_offset(&self) -> u64 {
        self.image.restore_offset
    }

    pub fn dismiss_restores(&mut self, first: u64, count: u64) -> Result<()> {
        let end = first.checked_add(count).ok_or_else(|| invalid("Invalid restore count"))?;
        if first > self.image.restore_offset || end <= self.image.restore_offset {
            return Ok(());
        }
        let mut left = end - self.image.restore_offset;
        if left > self.image.notices.iter().filter(|n| matches!(n, Notice::RestoreDiscarded { .. })).count() as u64 {
            return Err(invalid("Invalid restore count"));
        }
        self.image.notices.retain(|n| {
            if left == 0 || !matches!(n, Notice::RestoreDiscarded { .. }) {
                return true;
            }
            left -= 1;
            false
        });
        self.image.restore_offset = end;
        self.persist(Change::Dismiss)
    }

    pub fn dismiss_not_removed(&mut self, devices: &[Device]) -> Result<()> {
        if let Some(i) = self.image.notices.iter().position(|n| matches!(n, Notice::NotRemoved { devices: ids } if ids == devices)) {
            self.image.notices.remove(i);
            self.persist(Change::Dismiss)?;
        }
        Ok(())
    }

    pub fn dismiss_match(&mut self) -> Result<()> {
        if let Some(i) = self.image.notices.iter().position(|n| matches!(n, Notice::Matched { .. })) {
            self.image.notices.remove(i);
            self.persist(Change::Dismiss)?;
        }
        Ok(())
    }
    pub fn accepted_contact(&self) -> Option<u64> {
        self.image.contact.confirmed.as_ref().map(|c| c.0)
    }
    pub fn forked(&self) -> bool {
        matches!(self.image.recovery, Recovery::Fork(_))
    }
    #[cfg(feature = "test-counts")]
    pub fn swap_fork_evidence(&mut self) -> Result<()> {
        let Recovery::Fork(proofs) = &mut self.image.recovery else { return Err(invalid("Not forked")) };
        let last = proofs.len() - 1;
        assert!(last > 0);
        proofs[0] = proofs[last].clone();
        self.save()
    }
    pub fn rotation_conflict(&self) -> bool {
        let Recovery::Fork(proofs) = &self.image.recovery else { return false };
        proofs.last().and_then(|raw| decode(raw, LOG_LIMIT).ok()).is_some_and(|proof| {
            tuple::<2>(&proof).ok().and_then(|[event, _]| list(event).ok()?.first()?.as_text()) == Some("rotation")
        })
    }
    pub fn review(&self) -> Option<Review> {
        match self.image.recovery {
            Recovery::Stopped(reason, _) => Some(Review {
                reason,
                edits: self.pending(),
                generation: self.image.review_generation.unwrap_or_else(|| self.image.pin.generation()),
            }),
            _ => None,
        }
    }
    pub fn decide(&mut self, review: Review, confirm: bool) -> Result<()> {
        if !confirm {
            return Ok(());
        }
        self.import_pending()?;
        if self.review() != Some(review) {
            return Err(crate::storage::StoreError::stale_reset());
        }
        let Recovery::Stopped(_, floor) = self.image.recovery else {
            return Err(invalid("No pending reset"));
        };
        self.image.recovery = Recovery::Matching {
            floor,
            edits: review.edits,
            confirmed: true,
        };
        self.save()
    }
    pub fn replaced_by(&self) -> Option<Device> {
        self.image.replaced_by
    }

    pub fn retired(&self) -> bool {
        self.image.removed || self.replaced_by().is_some()
            || self.runtime.and_then(|r| *r.retirement.lock().unwrap())
                .is_some_and(|scope| self.image.retirement_scope() == Ok(scope))
    }

    pub fn confirm_removal(&mut self, roster: &Roster) -> Result<bool> {
        if !self.confirms_removal(roster)? { return Ok(false); }
        if !self.image.removed {
            self.image.removed = true;
            self.save()?;
        }
        Ok(true)
    }

    pub fn confirm_replacement(&mut self, roster: &Roster) -> Result<bool> {
        let Some(new) = roster.replacement_for(self.image.pin.stored.local) else {
            return Ok(false);
        };
        self.set_reset_roster(roster)?;
        self.image.replaced_by = Some(new);
        self.save()?;
        Ok(true)
    }

    pub(super) fn ensure_running(&self) -> Result<()> {
        if self.image.removed { return Err(invalid("Signed roster no longer admits this device")); }
        if self.replaced_by().is_some() { return Err(invalid("Writer replaced")); }
        match self.image.recovery {
            Recovery::Normal => Ok(()),
            Recovery::Fork(_) => Err(invalid("Conflicting sync history")),
            _ => Err(invalid("Sync stopped pending reset")),
        }
    }
    pub(super) fn contact(&self, relay: u64) -> Contact {
        #[cfg(test)]
        if let Some((wall, reading)) = &self.local_time {
            return Contact {
                relay,
                wall: *wall,
                reading: Some(reading.clone()),
            };
        }
        Contact {
            relay,
            wall: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |v| v.as_secs()),
            reading: self.pins.clock(),
        }
    }
    pub(super) fn conflict(&mut self, evidence: Vec<Vec<u8>>) -> Result<()> {
        self.image.recovery = Recovery::Fork(evidence);
        self.save()
    }
    pub(super) fn stop(&mut self, reason: StopReason, floor: u64) -> Result<()> {
        self.db.execute("DELETE FROM sync_pages WHERE slot < -1", [])?;
        let epoch = natural(&tuple::<6>(&self.image.pin.manifest()?.scope)?[3])?;
        self.image.rotation_review = self.reset_roster.as_ref()
            .filter(|roster| roster.tip().epoch != epoch)
            .map(|roster| roster.tip().hash);
        self.image.recovery = Recovery::Stopped(reason, floor);
        self.save()?;
        self.ensure_running()
    }
}

impl Replica<'_> {
    fn restores(&self, op: &Operation) -> bool {
        op.verb == Verb::Restore
            || op.verb == Verb::Create
                && self
                    .state()
                    .winning()
                    .get(&op.key)
                    .is_some_and(|e| e.operation.verb == Verb::Delete)
    }
    pub fn blocked_restores(&self) -> Vec<Key> {
        self.image
            .queue
            .iter()
            .flat_map(|intent| &intent.ops)
            .filter(|op| self.restores(op))
            .map(|op| op.key.clone())
            .collect()
    }
    pub fn restore_deadline(&self) -> Option<u64> {
        self.image.contact.blocked_since?.checked_add(23 * DAY)
    }
    pub(super) fn sample(&self, s: &Session<'_>, sample: &mut Option<Contact>) -> Result<Contact> {
        if let Some(now) = sample {
            return Ok(now.clone());
        }
        let now = self.contact(s.client.fresh_time()?);
        *sample = Some(now.clone());
        Ok(now)
    }
    pub(super) fn due(
        &mut self,
        s: &Session<'_>,
        sample: &mut Option<Contact>,
        install: bool,
    ) -> Result<BTreeSet<Key>> {
        let restores = self.blocked_restores();
        let behind = !restores.is_empty() && self.image.ack_limit < self.image.revision()?;
        let mut expired = false;
        let check = behind && match self.restore_deadline() {
            None => true,
            Some(deadline) => s.client.request_time(s.seconds)? >= deadline,
        };
        if check || install {
            let now = self.sample(s, sample)?;
            let start = behind && self.image.contact.blocked_since.is_none();
            if start {
                self.image.contact.blocked_since = Some(now.relay);
            }
            expired = behind
                && self
                    .restore_deadline()
                    .is_some_and(|deadline| now.relay >= deadline);
            let update = install && self.image.contact.installed.as_ref() != Some(&now);
            if update {
                self.image.contact.installed = Some(now);
            }
            if start || update {
                self.save()?;
            }
        }
        Ok(if expired { restores.into_iter().collect() } else { BTreeSet::new() })
    }
    pub(super) fn release_attempt(&self, s: &Session<'_>) -> Result<Option<Progress>> {
        let Some(raw) = &self.image.attempt else {
            return Ok(None);
        };
        let commit = decode(raw, LOG_LIMIT)?;
        let signed = &tuple::<2>(&tuple::<2>(&commit)?[0])?[0];
        let ticket = &tuple::<6>(&tuple::<2>(signed)?[0])?[0];
        if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
            return Ok(Some(Progress::Wait(t)));
        }
        Ok(None)
    }
    pub(super) fn discard_due(&mut self, due: BTreeSet<Key>) -> Result<()> {
        self.discard_restores(due, RestoreLoss::RetryDeadline)
    }
    pub(super) fn discard_restores(&mut self, due: BTreeSet<Key>, reason: RestoreLoss) -> Result<()> {
        let mut removed = BTreeMap::new();
        for op in self.image.queue.iter().flat_map(|intent| &intent.ops) {
            if due.contains(&op.key)
                && op.body.is_some()
                && (op.verb == Verb::Restore
                    || op.key.kind == "item" && self.restores(op)
                    || removed.contains_key(&op.key))
            {
                removed.insert(op.key.clone(), item_body(&op.key, op.body.as_deref())?);
            }
        }
        let dropped = self.image.discard_ops(&due)?;
        if dropped.is_empty() {
            return Ok(());
        }
        for (key, item) in removed {
            self.image.notices.push(Notice::restore(key, item, reason));
        }
        self.persist(Change::Rebase(dropped))
    }
}

impl Replica<'_> {
    pub(super) fn check_pinned_roster(&self, roster: &Roster) -> Result<()> {
        self.image.check_authority(roster)
    }
}

impl Image {
    pub(super) fn check_authority(&self, roster: &Roster) -> Result<()> {
        self.pin.check_authority(roster)
    }
}

impl StatePin {
    pub(super) fn check_authority(&self, roster: &Roster) -> Result<()> {
        let pin = self;
        let prior = pin.manifest()?;
        let [_, generation, group, epoch, number, hash] = tuple(&prior.scope)?;
        let number = natural(number)?;
        let pinned = roster.revision(number)?;
        if roster.group != fixed::<16>(group)?
            || roster.generation != fixed::<16>(generation)?
            || pinned.hash != fixed::<32>(hash)?
            || pinned.epoch != natural(epoch)?
            || pinned.members.len() != pin.stored.members.len()
            || !pin
                .stored
                .members
                .iter()
                .all(|(key, _)| pinned.members.contains_key(&digest(key)))
        {
            return Err(invalid("Roster does not extend pinned authority"));
        }
        Ok(())
    }

}

impl Replica<'_> {
    pub fn confirms_removal(&self, roster: &Roster) -> Result<bool> {
        self.check_pinned_roster(roster)?;
        let local = self.image.pin.stored.local;
        Ok(!roster.tip().members.contains_key(&local) && roster.replacement_for(local).is_none())
    }

    pub fn set_reset_roster(&mut self, roster: &Roster) -> Result<()> {
        self.reset_roster = None;
        if self.confirms_removal(roster)?
        {
            return Err(invalid("Unauthorized state writer"));
        }
        self.reset_roster = Some(roster.clone());
        Ok(())
    }
    pub(super) fn changed_membership(&mut self, s: &mut Session<'_>) -> Result<Option<Progress>> {
        let Some(roster) = &self.reset_roster else {
            return Ok(None);
        };
        let prior = self.image.pin.manifest()?;
        let old = tuple::<6>(&prior.scope)?;
        let number = natural(&old[4])?;
        let epoch = roster.tip().epoch;
        let rotated = epoch != s.epoch;
        if !rotated
            && !roster
                .revisions
                .iter()
                .skip(number as usize)
                .any(|r| r.replacement.is_some())
        {
            return Ok(None);
        }
        if self.membership_staged()? {
            return Ok(Some(Progress::NewBase));
        }
        s.epoch = epoch;
        let reply = match s.post(self.db, "ack", encode(&Value::Null))? {
            Reply::Data(v) => v,
            Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
            Reply::Conflict => return Ok(Some(Progress::NewBase)),
        };
        let [row, boundary] = tuple(&reply)?;
        self.inspect_copy_ack(row)?;
        let [floor, signed] = tuple(boundary)?;
        let floor = natural(floor)?;
        let retained = floor <= prior.revision;
        if retained && !rotated {
            return Ok(None);
        }
        if retained && !matches!(self.image.recovery, Recovery::Matching { .. }) {
            return Ok(Some(Progress::NewBase));
        }
        let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
        let scope = tuple::<6>(&fields[0])?;
        let n = natural(&scope[4])?;
        let revision = roster.revision(n)?;
        let signer = revision
            .members
            .get(&fixed::<32>(&fields[6])?)
            .ok_or_else(|| invalid("Unauthorized state writer"))?;
        if scope[..3] != old[..3]
            || (!retained && n < number)
            || (retained && n > number)
            || natural(&scope[3])? != revision.epoch
            || fixed::<32>(&scope[5])? != revision.hash
            || Manifest::from_signed(&signer.sign, &encode(signed))?.revision != floor
        {
            return Err(invalid("Wrong signed boundary"));
        }
        if retained {
            self.image.pin.collect(boundary)?;
            self.db
                .execute("DELETE FROM sync_pages WHERE slot < -1", [])?;
            if self.image.rotation_review != Some(roster.tip().hash) {
                self.image.recovery = Recovery::Normal;
                self.image.rotation_review = None;
            }
            self.persist(Change::Evidence)?;
            return Ok(Some(Progress::NewBase));
        }
        if !roster.tip().members.contains_key(&self.image.pin.stored.local) {
            self.image.replaced_by = Some(roster.replacement_for(self.image.pin.stored.local)
                .ok_or_else(|| invalid("Unauthorized state writer"))?);
            self.save()?;
            return Err(invalid("Writer replaced"));
        }
        if rotated {
            return Ok(Some(Progress::NewBase));
        }
        Ok(None)
    }
    fn needs_roster(&self, signed: &Value) -> Result<bool> {
        Ok(self.reset_roster.is_none()
            && tuple::<7>(&tuple::<2>(signed)?[0])?[0] != self.image.pin.manifest()?.scope)
    }
    pub(super) fn check_head(
        &mut self,
        head: &Value,
        latest: bool,
    ) -> Result<(Manifest, StatePin)> {
        let candidate = self.reset_head(head, latest, None)?;
        if self.head_conflicts(&self.image.pin, &candidate)? {
            self.conflict(vec![encode(head)])?;
            return Err(invalid("Conflicting sync history"));
        }
        Ok((candidate.manifest()?, candidate))
    }

    pub(super) fn reset_head(&self, head: &Value, latest: bool, successor: Option<Device>) -> Result<StatePin> {
        let pin = &self.image.pin;
        let prior = pin.manifest()?;
        let scope = &tuple::<7>(&tuple::<2>(head)?[0])?[0];
        let members = if let Some(roster) = &self.reset_roster {
            let fields = tuple::<6>(scope)?;
            let number = natural(&fields[4])?;
            let revision = roster.revision(number)?;
            let old = tuple::<6>(&prior.scope)?;
            if fields[..3] != old[..3]
                || natural(&fields[3])? != revision.epoch
                || number < natural(&old[4])?
                || revision.hash != fixed::<32>(&fields[5])?
                || latest && number != roster.revisions.len() as u64
            {
                return Err(invalid("Verify membership before reset"));
            }
            let mut members = pin.stored.members.clone();
            members.retain(|(key, _)| revision.members.contains_key(&digest(key)));
            for (id, member) in &revision.members {
                if pin.member(*id).is_err() {
                    let hash = roster
                        .admission_hash(id)
                        .ok_or_else(|| invalid("Unauthorized state writer"))?;
                    members.push((member.sign, hash[..16].try_into().unwrap()));
                }
            }
            members
        } else {
            if scope != &prior.scope {
                return Err(invalid("Verify membership before reset"));
            }
            pin.stored.members.clone()
        };
        let local = self.reset_roster.as_ref().zip(successor)
            .and_then(|(roster, id)| roster.lineage(pin.stored.local, id))
            .and_then(|chain| chain.into_iter().find(|id| members.iter().any(|(key, _)| digest(key) == *id)))
            .unwrap_or(pin.stored.local);
        StatePin::from_trusted(
            &encode(head),
            members,
            &self.image.directory,
            local,
        )
    }

    pub(super) fn head_conflicts(&self, pin: &StatePin, candidate: &StatePin) -> Result<bool> {
        let prior = pin.manifest()?;
        let manifest = candidate.manifest()?;
        let hash = candidate.hash();
        let mut conflict = manifest.revision < prior.revision
            || manifest.revision == prior.revision && hash != pin.hash()
            || prior.revision.checked_add(1) == Some(manifest.revision)
                && manifest.parent != Some(pin.hash());
        for old in list(&prior.positions)? {
            let [id, inc, seq, _] = tuple(old)?;
            let mut found = false;
            for pos in list(&manifest.positions)? {
                let [writer, instance, next, _] = tuple(pos)?;
                if writer == id && instance == inc {
                    found = natural(next)? > natural(seq)? || pos == old;
                }
            }
            if tuple::<6>(&manifest.scope)?[3] == tuple::<6>(&prior.scope)?[3]
                || candidate.member(fixed(id)?).is_ok()
            {
                conflict |= !found;
            }
        }
        if let Some((n, h)) = self.image.receipt {
            conflict |= manifest.revision < n || manifest.revision == n && hash != h;
        }
        Ok(conflict)
    }

    pub(super) fn check_reset_cut(&mut self, signed: &Value, head: &Value, floor: u64) -> Result<()> {
        let (boundary, _) = self.check_head(signed, false)?;
        let (current, _) = self.check_head(head, true)?;
        if !Self::consistent_cut(&boundary, &current, signed, head, floor)? {
            self.conflict(vec![encode(signed), encode(head)])?;
            return Err(invalid("Conflicting reset history"));
        }
        Ok(())
    }

    pub(super) fn consistent_cut(boundary: &Manifest, current: &Manifest, signed: &Value, head: &Value, floor: u64) -> Result<bool> {
        if boundary.revision != floor {
            return Err(invalid("Invalid reset boundary"));
        }
        Ok(current.revision >= floor
            && (current.revision != floor || head == signed)
            && (floor.checked_add(1) != Some(current.revision) || current.parent == Some(hash_value("manifest", signed))))
    }

    pub(super) fn rejected_page(
        &mut self,
        s: &Session<'_>,
        sample: &mut Option<Contact>,
    ) -> Result<Option<Progress>> {
        let reply = match s.post(self.db, "ack", encode(&Value::Null))? {
            Reply::Data(v) => v,
            Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
            Reply::Conflict => return Ok(Some(Progress::NewBase)),
        };
        let [row, boundary] = tuple(&reply)?;
        let [floor, signed] = tuple(boundary)?;
        let floor = natural(floor)?;
        if floor > self.image.revision()? && self.needs_roster(signed)? {
            return Ok(Some(Progress::ResetRoster));
        }
        self.receipt_time(row, false)?;
        if floor <= self.image.revision()? {
            let mut pin = self.image.pin.clone();
            pin.collect(boundary)?;
            return self.stop(StopReason::MissingProofs, floor).map(|_| None);
        }
        if self.check_head(signed, false)?.0.revision != floor {
            return Err(invalid("Wrong signed boundary"));
        }
        let absent = self.image.contact.absent(&self.sample(s, sample)?);
        if !absent {
            return self.stop(StopReason::ClockConflict, floor).map(|_| None);
        }
        self.match_current(s, floor, sample)
    }
    pub(super) fn match_current(
        &mut self,
        s: &Session<'_>,
        floor: u64,
        sample: &mut Option<Contact>,
    ) -> Result<Option<Progress>> {
        const RETRY_SLOT: i64 = i64::MIN;
        let saved: Option<Vec<u8>> = self.db.query_row(
            "SELECT data FROM sync_pages WHERE slot=?1", [RETRY_SLOT], |r| r.get(0),
        ).optional()?;
        let mut retry = saved.as_deref().map(unpack::<(u64, u64)>).transpose()?;
        if let Some((_, until)) = retry && until != 0 && until > s.client.request_time(s.seconds)? {
            return Err(invalid("Reset verification failed"));
        }
        if let Some(progress) = self.release_attempt(s)? {
            return Ok(Some(progress));
        }
        let mut restarted = false;
        loop {
            let mut rejected = false;
            let result = self.read_current(s, floor, sample, retry.is_some(), &mut rejected);
            if !rejected {
                if !restarted && result == Err(crate::sync::Error::http(409)) {
                    self.db.execute("DELETE FROM sync_pages WHERE slot < -1 AND slot != ?1", [RETRY_SLOT])?;
                    restarted = true;
                    continue;
                }
                return result;
            }
            let (delay, until) = match retry {
                None => (0, 0),
                Some((previous, _)) => {
                    let delay = previous.saturating_mul(2).clamp(300, 6 * 3600);
                    (delay, s.client.request_time(s.seconds)?.saturating_add(delay))
                }
            };
            let tx = self.db.unchecked_transaction()?;
            tx.execute("DELETE FROM sync_pages WHERE slot < -1", [])?;
            tx.execute("INSERT INTO sync_pages VALUES(?1,?2)", params![RETRY_SLOT, pack(&(delay, until))?])?;
            tx.commit()?;
            if delay > 0 {
                return Err(invalid("Reset verification failed"));
            }
            retry = Some((delay, until));
            restarted = true;
        }
    }

    fn read_current(
        &mut self, s: &Session<'_>, floor: u64, sample: &mut Option<Contact>,
        mut retry_on_invalid: bool, rejected: &mut bool,
    ) -> Result<Option<Progress>> {
        let base = self.image.directory.base;
        let request = array([text("start")]);
        let reply = match s.post(self.db, "page", encode(&request))? {
            Reply::Data(v) => v,
            Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
            Reply::Conflict => return Ok(Some(Progress::NewBase)),
        };
        let [head, boundary, identity, bitmap] = tuple(&reply)?;
        if fixed::<32>(identity)? != base {
            return Ok(Some(Progress::NewBase));
        }
        let [through, signed] = tuple(boundary)?;
        let through = natural(through)?;
        if through < floor {
            return Err(invalid("Invalid reset boundary"));
        }
        if self.needs_roster(head)? {
            return Ok(Some(Progress::ResetRoster));
        }
        if through <= self.image.revision()? {
            self.image.pin.clone().collect(boundary)?;
        } else {
            if self.needs_roster(signed)? {
                return Ok(Some(Progress::ResetRoster));
            }
            self.check_reset_cut(signed, head, through)?;
        }
        let floor = through;
        let bitmap = binary(bitmap)?.to_vec();
        let (manifest, pin) = self.check_head(head, true)?;
        if manifest.revision < floor {
            return Err(invalid("Reset below collection boundary"));
        }
        if matches!(self.image.recovery, Recovery::Normal) {
            self.image.recovery = Recovery::Matching {
                floor,
                edits: self.pending(),
                confirmed: false,
            };
            self.save()?;
        }
        let mut pages = receive::Pages::default();
        pages.cursor = Some(array([bytes(base), uint(manifest.revision), uint(0), bytes([255; 32])]));
        let mut page = 0;
        let latest = loop {
            let cursor = pages.cursor.clone().unwrap();
            page += 1;
            let saved: Option<Vec<u8>> = self
                .db
                .query_row(
                    "SELECT data FROM sync_pages WHERE slot=?1",
                    [-1 - page],
                    |r| r.get(0),
                )
                .optional()?;
            let reply = if let Some(raw) = &saved {
                decode(raw, 2 * LOG_LIMIT)?
            } else {
                match s.post(
                    self.db,
                    "page",
                    encode(&array([cursor, uint(128), Value::Bool(false)])),
                )? {
                    Reply::Data(v) => v,
                    Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
                    Reply::Conflict => return Err(crate::sync::Error::http(409)),
                }
            };
            let current = &tuple::<6>(&reply)?[0];
            if saved.is_some() && current != head {
                return Err(crate::sync::Error::http(409));
            }
            retry_on_invalid |= saved.is_some();
            if pages.append(manifest.revision, &reply, 128).inspect_err(|_| *rejected = retry_on_invalid)? {
                break current.clone();
            }
            if saved.is_none() && current == head {
                self.db.execute(
                    "INSERT INTO sync_pages VALUES(?1,?2)",
                    params![-1 - page, encode(&reply)],
                )?;
            }
        };
        let contact = self.sample(s, sample)?;
        self.install_current(&s.keys, floor, pin, bitmap, pages, latest, contact, None, None)
            .inspect_err(|_| *rejected = retry_on_invalid && matches!(self.image.recovery, Recovery::Matching { .. }))?;
        Ok(None)
    }
    pub(super) fn install_current(
        &mut self,
        keys: &ItemKeys,
        floor: u64,
        mut pin: StatePin,
        bitmap: Vec<u8>,
        pages: receive::Pages,
        latest: Value,
        contact: Contact,
        downloaded: Option<(Directory, State)>,
        origin: Option<ResetOrigin>,
    ) -> Result<()> {
        let manifest = pin.manifest()?;
        pin.floor = floor;
        pin.stored.generation = pin.generation().max(self.image.pin.generation());
        let directory = downloaded.as_ref().map_or(&self.image.directory, |r| &r.0);
        pin.stored.directory = directory.digest()?;
        let count = directory.entries.len();
        if bitmap.len() != count.div_ceil(8) || count % 8 != 0 && bitmap[count / 8] << (count % 8) != 0 {
            return Err(invalid("Invalid reset bitmap"));
        }
        let mut map = Map { bitmap: bitmap.clone(), items: BTreeMap::new() };
        let mut state = downloaded.as_ref().map_or(&self.image.state, |r| &r.1).clone();
        state.high_water = state.high_water.max(self.image.state.high_water());
        let mut base = BTreeSet::new();
        for (index, (id, desc, deleted)) in directory.entries.iter().enumerate() {
            let mask = 128 >> (index % 8);
            if let Some((revision, _)) = pages.rows.get(id) {
                if *revision > manifest.revision {
                    map.bitmap[index / 8] |= mask;
                } else if map.bitmap[index / 8] & mask == 0 {
                    return Err(invalid("Override without reset bitmap bit"));
                }
            } else if map.bitmap[index / 8] & mask == 0 {
                if deleted.is_none() {
                    map.items.insert(*id, desc.clone());
                }
                if deleted.is_none_or(|rev| rev > floor) {
                    base.insert(*id);
                }
            }
        }
        state
            .entries
            .retain(|key, _| base.contains(&keys.name(family(key), &key.id)));
        let mut changed = BTreeSet::new();
        let mut updates = vec![];
        let mut clocks = BTreeSet::new();
        let epoch = natural(&tuple::<6>(&manifest.scope)?[3])?;
        let row_member = |pin: &StatePin, id| {
            pin.member(id)
                .or_else(|_| self.image.pin.member(id))
                .or_else(|err| self.reset_roster.as_ref().ok_or(err)?.row_member(epoch, id))
        };
        for (id, (revision, raw)) in pages.rows {
            let value = decode(&raw, LOG_LIMIT)?;
            let [desc, row] = tuple(&value)?;
            let (generation, version, _, deleted) = fields(desc)?;
            let aad = &tuple::<3>(&tuple::<2>(row)?[0])?[0];
            let fields = tuple::<9>(aad)?;
            let author = fixed(&fields[3])?;
            let header = ItemHeader {
                author,
                operation: fixed(&fields[4])?,
                id,
                generation,
                version,
                deleted,
            };
            if header.descriptor(row) != *desc {
                return Err(invalid("Invalid reset descriptor"));
            }
            let plain = keys.open(&row_member(&pin, author)?.0, &header, row)?;
            let [kind, name, body] = tuple(&plain)?;
            let kind = string(kind)?.to_owned();
            let name = string(name)?.to_owned();
            let mut entries = vec![];
            if header.deleted {
                map.items.remove(&id);
                if revision > floor {
                    if revision <= manifest.revision { pin.deletions.insert(id, (desc.clone(), revision)); }
                    for dot in list(&tuple::<2>(body)?[1])? {
                        let [e, device, seq] = tuple(dot)?;
                        let device = fixed(device)?;
                        let dot = merge::Dot {
                            epoch: natural(e)?,
                            device,
                            incarnation: row_member(&pin, device)?.1,
                            seq: natural(seq)?,
                        };
                        entries.push(merge::Entry {
                            dot,
                            clock: Clock {
                                device,
                                ..Default::default()
                            },
                            dependencies: BTreeMap::new(),
                            generation: None,
                            operation: Operation {
                                key: Key::v1(&kind, &name),
                                verb: Verb::Delete,
                                body: None,
                            },
                        });
                    }
                }
            } else {
                map.items.insert(id, desc.clone());
                for entry in list(body)? {
                    entries.push(receive::parse_entry(entry)?);
                }
                if entries.is_empty() {
                    return Err(invalid("Empty reset item"));
                }
            }
            clocks.extend(entries.iter().map(|e| e.clock));
            changed.insert(name.clone());
            updates.push((kind, name, entries));
        }
        pin.stored.deletion_hash =
            crate::sync::catchup::continuity::deletion_digest(&pin.deletions);
        let result = crate::sync::catchup::continuity::verify_epoch_with_pin(
            &pin, directory, Source::Current(map), &pages.proofs,
            HeadCut { revision: pages.head, hash: hash_value("manifest", &latest), floor },
            self.reset_roster.as_ref(), None, |start| {
                if start.bitmap != bitmap { return Err(invalid("Invalid start bitmap")); }
                Ok(())
            },
        );
        let candidate = match result {
            Ok((candidate, _)) => candidate,
            Err(VerifyError::Fork | VerifyError::Rollback) => {
                pin.verify_page_head(&latest)?;
                self.conflict(pages.proofs)?;
                return Err(invalid("Conflicting reset history"));
            }
            Err(_) => return Err(invalid("Invalid reset root")),
        };
        if let Some(&clock) = clocks.last() {
            state.high_water = state.high_water.max(clock);
        }
        state.rotate_verified(&candidate.pin.manifest()?)?;
        for (kind, name, entries) in updates {
            state.replace_verified(entries, &kind, &name)?;
        }
        state.finish_verified(&State::default(), &changed)?;
        state.check_current(self.state(), &clocks)?;
        let mut collected = BTreeMap::new();
        if floor > self.image.revision()? {
            let opaque = self.state().opaque_keys();
            let current_opaque = state.opaque_keys();
            let edited = self.image.pending_tab_changes(true)?;
            for (key, entry) in self.state().winning() {
                if key.schema == 1 && key.kind == "item"
                    && !opaque.contains(key) && !current_opaque.contains(key)
                    && !edited.contains(&key.id) && !state.winning().contains_key(key)
                    && !candidate.map().items.contains_key(&keys.name("item", &key.id))
                    && let Some(tab) = item_body(key, entry.operation.body.as_deref())?
                    && matches!(tab.kind, records::ItemBodyKind::Tab { .. })
                {
                    collected.insert(key.id.clone(), Vec::new());
                }
            }
        }
        if let Some((directory, _)) = downloaded {
            self.image.directory = directory;
        }
        let replacement = match origin {
            Some(ResetOrigin::Rotation(handoff)) => {
                self.image.rotation_install = self.resolve_rotation(self.reset_roster.as_ref().unwrap())?;
                self.image.handoff = Some(handoff);
                None
            }
            Some(ResetOrigin::Replacement(prior)) => {
                self.image.replaced_by = None;
                Some(prior)
            }
            None => None,
        };
        self.image.removed_pages = (!collected.is_empty()).then_some(collected);
        self.image.state = state;
        self.image.map = candidate.map().clone();
        self.cache = candidate.cache;
        self.image.pin = candidate.pin;
        self.image.rotation_review = None;
        self.image.contact.installed = Some(contact);
        self.image.contact.pending = None;
        let result = self.persist_anchored(Change::Reset, replacement, |_| Ok(()));
        self.reset_roster = None;
        result
    }
}

pub(super) enum ResetOrigin {
    Rotation((crypto::HandoffScope, Digest, Vec<u8>)),
    Replacement(Option<Vec<u8>>),
}
