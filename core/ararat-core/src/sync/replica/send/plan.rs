use super::*;

impl Intent {
    fn grouping(&self, local: &Workspace, split_runs: bool) -> Result<records::Grouping> {
        let edits = self
            .ops
            .iter()
            .zip(&self.before)
            .map(|(op, before)| {
                let before = if self.plan == Plan::Archive { None } else { before.clone() };
                records::Edit::between(op.key.clone(), before, op.body.clone())
            })
            .collect::<Result<Vec<_>>>()?;
        records::ordered_units(&edits, local, split_runs)
    }

    fn create_keys(&self) -> BTreeSet<&Key> {
        self.ops.iter().filter(|op| op.verb == Verb::Create).map(|op| &op.key).collect()
    }

    pub(super) fn part(&self, indices: &[usize]) -> Result<Self> {
        let mut part = Self {
            id: crypto::random()?,
            plan: if self.plan == Plan::Archive { Plan::Archive } else { Plan::Packed },
            history: BTreeMap::new(),
            edits: BTreeMap::new(),
            references: self.references.clone(),
            action: self.action.clone(),
            local: BTreeMap::new(),
            expires: 0,
            ops: indices.iter().map(|&i| self.ops[i].clone()).collect(),
            before: indices.iter().map(|&i| self.before[i].clone()).collect(),
        };
        if !part.references.is_empty() {
            let mut omitted = self.create_keys();
            for op in &part.ops { omitted.remove(&op.key); }
            part.references.retain(|key| !omitted.contains(key));
        }
        for (new, &old) in indices.iter().enumerate() {
            part.inherit_edits(self, old, new);
        }
        Ok(part)
    }
}

impl Replica<'_> {
    pub(super) fn partition(
        &mut self,
        keys: &ItemKeys,
        p: &Prepared,
        local: &Workspace,
        now: u64,
    ) -> Result<()> {
        if let Some(archive) = self.archive_before_deletion(&self.image.queue[0], p, now, local)? {
            self.image.queue.push_front(archive);
            return self.save();
        }
        let parts = self.parts(&self.image.queue[0], keys, p, local)?;
        self.image.queue.pop_front();
        for part in parts.into_iter().rev() {
            self.image.queue.push_front(part);
        }
        self.save()
    }

    fn parts(
        &self,
        intent: &Intent,
        keys: &ItemKeys,
        p: &Prepared,
        local: &Workspace,
    ) -> Result<Vec<Intent>> {
        let mut units = intent.grouping(local, false)?.units;
        if units.len() == 1 {
            units = intent.grouping(local, true)?.units;
        }
        let mut parts = Vec::new();
        if units.len() == 1 {
            let mut held = intent.part(&units[0])?;
            held.plan = Plan::Oversized;
            parts.push(held);
        } else {
            let mut sizes = BTreeMap::new();
            for read in list(&p.reads)? {
                let [id, old, ordinal] = tuple(read)?;
                sizes.insert(
                    fixed::<32>(id)?,
                    (
                        encode(read).len(),
                        if old.is_null() || !ordinal.is_null() {
                            3
                        } else {
                            2
                        },
                    ),
                );
            }
            for (write, row) in list(&p.writes)?.iter().zip(list(&p.rows)?) {
                let name = fixed::<32>(&tuple::<2>(write)?[0])?;
                sizes.get_mut(&name).unwrap().0 += encode(write).len()
                    + if row.is_null() {
                        LOG_LIMIT
                    } else {
                        encode(row).len()
                    };
            }
            let mut indices = vec![];
            let mut bytes = 0;
            let mut cost = 6;
            let mut reads = 0;
            for unit in &units {
                let names = unit
                    .iter()
                    .map(|&i| {
                        let key = &intent.ops[i].key;
                        keys.name(family(key), &key.id)
                    })
                    .collect::<BTreeSet<_>>();
                let (size, rows) = names
                    .iter()
                    .filter_map(|name| sizes.get(name))
                    .fold((0, 0), |(a, b), (n, c)| (a + n, b + c));
                if !indices.is_empty()
                    && (bytes + size + p.overhead() + 1024 > LOG_LIMIT
                        || reads + names.len() > 2048
                        || !self.image.pin.fits_day(cost + rows)?)
                {
                    parts.push(intent.part(&indices)?);
                    indices.clear();
                    bytes = 0;
                    reads = 0;
                    cost = 6;
                }
                indices.extend_from_slice(unit);
                bytes += size;
                reads += names.len();
                cost += rows;
            }
            if parts.is_empty() {
                let middle = units[..units.len() / 2].iter().map(Vec::len).sum::<usize>();
                parts.push(intent.part(&indices[..middle])?);
                indices.drain(..middle);
            }
            parts.push(intent.part(&indices)?);
        }
        Ok(parts)
    }

    fn waits_for(&self, intent: &Intent, blocked: &BTreeSet<String>, local: &Workspace) -> Result<bool> {
        if blocked.is_empty() { return Ok(false); }
        if intent.depends_on(blocked, local)? { return Ok(true); }
        let mut removed: BTreeSet<_> = self.image.removed_roots(intent)?.into_keys().collect();
        removed.extend(intent.ops.iter().filter(|op| op.key.kind == "item" && op.verb == Verb::Delete).map(|op| op.key.id.clone()));
        if removed.is_empty() { return Ok(false); }
        let rows = self.image.state.winning();
        for id in blocked {
            let mut key = Key::v1("item", id);
            let mut seen = BTreeSet::new();
            while seen.insert(key.id.clone())
                && let Some(raw) = rows.get(&key).and_then(|e| e.operation.body.as_deref())
                && let Some(records::Body::Item(item)) = records::parse(&key, raw)?
                && item.state == records::ItemState::Live
                && let Some(parent) = item.membership.parent
            {
                if removed.contains(&parent) { return Ok(true); }
                key = Key::v1("item", &parent);
            }
        }
        Ok(false)
    }

    fn archive_before_deletion(&self, deletion: &Intent, packet: &Prepared, now: u64, local: &Workspace) -> Result<Option<Intent>> {
        let mut archive = deletion.part(&[])?;
        archive.plan = Plan::Archive;
        let mut visible = None;
        let mut placements = packet.placements.clone();
        for (key, before, item, index) in self.image.unseen_items(deletion, now.saturating_mul(1000))? {
            let body = if item.state == records::ItemState::Live {
                if visible.is_none() { visible = Some(records::project(&self.state().workspace_before_collapse(local)?)?); }
                visible.as_mut().unwrap().remove(&key).ok_or_else(|| invalid("Missing repaired item"))?
            } else { serde_json::to_vec(&item)? };
            placements.push((key, before, body, index));
        }
        for (key, before, body, index) in placements {
            for (&id, indices) in &deletion.edits {
                if indices.contains(&index) {
                    archive.edits.entry(id).or_default().insert(archive.ops.len());
                }
            }
            archive.before.push(Some(before));
            archive.ops.push(Operation { key, verb: Verb::Put, body: Some(body) });
        }
        Ok((!archive.ops.is_empty()).then_some(archive))
    }

    pub(super) fn pack(
        &mut self,
        s: &Session<'_>,
        local: &Workspace,
        now: u64,
        paced: bool,
    ) -> Result<Option<(usize, Intent, Option<Prepared>)>> {
        if self
            .image
            .queue
            .front()
            .is_some_and(|i| !i.plan.sendable())
            && !self.resume_held(s, local, now)?
        {
            if paced {
                self.schedule(now, false)?;
            }
            return Ok(None);
        }
        let q = &self.image.queue;
        let Some(first) = q.front() else {
            return Ok(None);
        };
        if paced
            && matches!(first.action, Action::Edit)
            && first.expires == 0
            && matches!(first.plan, Plan::Open)
        {
            let mut upper = q.len();
            let mut lower = 1;
            let mut best = None;
            let mut n = upper;
            while lower < upper {
                let mut batch = first.clone();
                for (i, next) in q.iter().enumerate().take(n).skip(1) {
                    if !batch.combine(next) {
                        n = i;
                        upper = i;
                        break;
                    }
                }
                if n == 1 {
                    break;
                }
                batch.id = crypto::random()?;
                match self.build(s, &batch, local, now) {
                    Ok(Some(p)) if p.fits(&self.image.pin, 0)? => {
                        lower = n;
                        best = Some((n, batch, Some(p)));
                    }
                    Err(BuildError::Failure(e)) => return Err(e),
                    _ => upper = n - 1,
                }
                n = (upper + lower).div_ceil(2);
            }
            if best.is_some() {
                return Ok(best);
            }
        }
        match self.build(s, first, local, now) {
            Ok(p) => Ok(Some((1, first.clone(), p))),
            Err(BuildError::Failure(e)) => Err(e),
            Err(BuildError::Validation(_)) => {
                let first = &mut self.image.queue[0];
                first.plan = Plan::Validation;
                first.id = crypto::random()?;
                if !self.resume_held(s, local, now)? {
                    return Ok(None);
                }
                let Some(first) = self.image.queue.front() else {
                    return Ok(None);
                };
                Ok(Some((1, first.clone(), self.build(s, first, local, now)?)))
            }
        }
    }
}

fn same_value(local: &Workspace, key: &Key, old: &[u8], new: &[u8]) -> Result<bool> {
    if old == new {
        return Ok(true);
    }
    if key.kind != "item" {
        return Ok(false);
    }
    let (Some(records::Body::Item(mut a)), Some(records::Body::Item(b))) =
        (records::parse(key, old)?, records::parse(key, new)?)
    else {
        return Ok(false);
    };
    if a.membership.parent != b.membership.parent {
        return Ok(false);
    }
    if let Some(parent) = &b.membership.parent {
        let children = local.children(parent);
        let rank = |order: &String| {
            children
                .iter()
                .filter(|i| i.id != key.id && (&i.membership.order, &i.id) < (order, &key.id))
                .count()
        };
        if rank(&a.membership.order) != rank(&b.membership.order) {
            return Ok(false);
        }
    }
    a.membership = b.membership.clone();
    Ok(a == b)
}

impl Image {
    pub(super) fn removed_roots(&self, intent: &Intent) -> Result<BTreeMap<String, (usize, String)>> {
        let rows = self.state.winning();
        let mut removed = BTreeMap::new();
        for (i, op) in intent.ops.iter().enumerate() {
            if op.key.kind != "space" || op.verb != Verb::Delete { continue; }
            let Some(raw) = rows.get(&op.key).and_then(|e| e.operation.body.as_deref()) else { continue };
            if let Some(records::Body::Space(space)) = records::parse(&op.key, raw)? {
                removed.extend([space.pinned, space.today, space.favorites].map(|root| (root, (i, space.profile.clone()))));
            }
        }
        Ok(removed)
    }

    pub(super) fn archived_with(removed: &BTreeMap<String, (usize, String)>, key: &Key, raw: &[u8], millis: u64) -> Result<Option<(records::ItemBody, usize)>> {
        if removed.is_empty() { return Ok(None); }
        let Some(records::Body::Item(mut item)) = records::parse(key, raw)? else { return Ok(None) };
        if item.state != records::ItemState::Live { return Ok(None); }
        let Some(&(index, ref profile)) = item.membership.parent.as_ref().and_then(|p| removed.get(p)) else { return Ok(None) };
        if item.profile != *profile { return Ok(Some((item, index))); }
        item.state = records::ItemState::Archived;
        item.archived_at = Some(millis);
        Ok(Some((item, index)))
    }

    pub(super) fn unseen_items(&self, intent: &Intent, millis: u64) -> Result<Vec<(Key, Vec<u8>, records::ItemBody, usize)>> {
        let removed = self.removed_roots(intent)?;
        if removed.is_empty() { return Ok(Vec::new()); }
        let edited: BTreeSet<_> = intent.ops.iter().map(|op| &op.key).collect();
        let mut found = Vec::new();
        for (key, entry) in self.state.winning() {
            if key.kind != "item" || edited.contains(key) { continue; }
            let Some(raw) = &entry.operation.body else { continue };
            if let Some((item, index)) = Self::archived_with(&removed, key, raw, millis)? {
                found.push((key.clone(), raw.clone(), item, index));
            }
        }
        Ok(found)
    }

    pub(super) fn placement_parent(key: &Key, before: Option<&[u8]>, current: Option<&[u8]>) -> Result<Option<String>> {
        let (Some(before), Some(current)) = (before, current) else { return Ok(None) };
        let (Some(records::Body::Item(before)), Some(records::Body::Item(current))) =
            (records::parse(key, before)?, records::parse(key, current)?) else { return Ok(None) };
        if current.state != records::ItemState::Live || current.profile != before.profile || current.membership != before.membership {
            return Ok(None);
        }
        Ok(current.membership.parent)
    }

    pub(super) fn rebase_held(
        &mut self,
        local: &Workspace,
    ) -> Result<(BTreeSet<Key>, BTreeMap<String, Vec<String>>)> {
        self.queue.retain(|intent| intent.plan != Plan::Archive);
        let mut view = self.state.workspace_before_collapse(local)?;
        let mut removed = BTreeSet::new();
        let Some(head) = self.queue.front() else {
            return Ok((removed, BTreeMap::new()));
        };
        let mut all = head.part(&[])?;
        all.references.clear();
        all.action = Action::Edit;
        let mut keys = Vec::new();
        let mut changes = BTreeMap::new();
        let mut included = BTreeSet::new();
        let mut dependencies = BTreeMap::new();
        for (i, intent) in self
            .queue
            .iter()
            .enumerate()
            .filter(|(_, intent)| matches!(intent.action, Action::Edit))
        {
            let creates = intent.create_keys();
            for key in &intent.references {
                if creates.contains(key) {
                    included.insert(key);
                } else {
                    dependencies.entry(i).or_insert_with(Vec::new).push(key.clone());
                }
            }
            for (j, (op, before)) in intent.ops.iter().zip(&intent.before).enumerate() {
                changes
                    .entry(&op.key)
                    .or_insert_with(|| {
                        keys.push(&op.key);
                        Vec::new()
                    })
                    .push((i, intent, j, op, before));
            }
        }
        let mut sources = Vec::new();
        for key in keys {
            let (&(i, first, j, original, base), rest) = changes
                .get(key)
                .and_then(|v| v.split_first())
                .ok_or_else(|| invalid("Missing sync edit"))?;
            let mut op = original.clone();
            let include = included.contains(key);
            let current = self
                .state
                .winning()
                .get(key)
                .and_then(|e| e.operation.body.clone());
            if current.is_none() && !include
                && (op.verb == Verb::Delete || op.verb == Verb::Put && records::entity(&key.kind))
            {
                removed.insert(key.clone());
                continue;
            }
            let edit = self.rebased_edit(&op, base.clone(), current.as_deref())?;
            op.body = edit
                .reapply(current.as_deref())
                .map_err(records::ApplyError::error)?;
            let base_parent = item_body(key, base.as_deref())?.map(|item| item.membership.parent);
            let mut moved_away = base_parent.is_some()
                && item_body(key, original.body.as_deref())?.is_some_and(|item| Some(item.membership.parent) != base_parent);
            let index = all.ops.len();
            all.inherit_edits(first, j, index);
            let mut origins = BTreeMap::from([(i, first)]);
            for &(source, intent, old, next, previous) in rest {
                origins.insert(source, intent);
                let (before, prior) = if matches!(next.verb, Verb::Create | Verb::Restore) {
                    (base, &current)
                } else {
                    (previous, &op.body)
                };
                let edit = self.rebased_edit(next, before.clone(), prior.as_deref())?;
                let body = edit
                    .reapply(prior.as_deref())
                    .map_err(records::ApplyError::error)?;
                all.track_edit(intent, old, &op, body.as_deref(), local)?;
                op.body = body;
                moved_away |= base_parent.is_some()
                    && item_body(key, next.body.as_deref())?.is_some_and(|item| Some(item.membership.parent) != base_parent);
            }
            if current.is_some() && moved_away
                && let Some(after) = item_body(key, op.body.as_deref())?
                && Some(after.membership.parent) == base_parent
            {
                let edit = self.rebased_edit(&op, base.clone(), current.as_deref())?;
                op.body = edit.reapply(current.as_deref()).map_err(records::ApplyError::error)?;
            }
            if op.body.is_none() {
                op.verb = Verb::Delete;
            } else if include {
                op.verb = Verb::Create;
            } else if current.is_some() {
                op.verb = Verb::Put;
            }
            if matches!(key.kind.as_str(), "space" | "routing_rule")
                && let Some(raw) = &op.body
                && let Some(
                    records::Body::Space(records::SpaceBody { profile, .. })
                    | records::Body::RoutingRule(records::RuleBody { profile, .. }),
                ) = records::parse(key, raw)?
                && self.state.winning().contains_key(&Key::v1("profile_deletion", &profile))
            {
                removed.insert(key.clone());
                op.body = None;
                op.verb = Verb::Delete;
            }
            sources.push(origins);
            for action in
                records::reflect(local, &view, key, op.body.as_deref(), &BTreeSet::new(), 0)?
            {
                view.apply(&action);
            }
            if include && op.verb == Verb::Create {
                all.references.push(key.clone());
                all.before.push(None);
            } else {
                let restored = changes[key].iter().find(|(_, _, _, op, before)| restores_tab(op, before));
                all.before.push(restored.map_or(current, |(.., before)| (*before).clone()));
            }
            all.ops.push(op);
        }
        let unresolved = view
            .items
            .values()
            .filter_map(|item| {
                let parent = item.membership.parent.as_ref()?;
                if view.items.contains_key(parent) { return None; }
                let row = self.state.winning().get(&Key::v1("item", parent));
                let deleted_parent = row.is_some_and(|e| e.operation.verb == Verb::Delete)
                    && !view.is_archived(&item.id);
                (deleted_parent || row.is_none() && !local.items.contains_key(parent)).then_some(item.id.clone())
            })
            .collect::<BTreeSet<_>>();
        self.repair_pending(&mut view, &[], BTreeSet::new())?;
        let repaired = records::project(&view)?;
        for i in (0..all.ops.len()).rev() {
            let op = &mut all.ops[i];
            if op.key.kind == "item"
                && let Some(body) = &op.body
                && !unresolved.contains(&op.key.id)
                && let Some(raw) = repaired.get(&op.key)
            {
                let current: records::ItemBody = serde_json::from_slice(body)?;
                let mut item: records::ItemBody = serde_json::from_slice(raw)?;
                item.retention = current.retention;
                op.body = Some(serde_json::to_vec(&item)?);
            }
            if removed.contains(&op.key) || op.body == all.before[i] {
                removed.insert(op.key.clone());
                all.remove_op(i);
                sources.remove(i);
            }
        }
        let mut ordered = VecDeque::new();
        let mut free = Vec::new();
        let groups = all.grouping(&view, false)?;
        let parents = groups.departures.values().flatten().collect::<BTreeSet<_>>();
        for unit in groups.units {
            let origins = unit
                .iter()
                .flat_map(|&j| &sources[j])
                .collect::<BTreeMap<_, _>>();
            let validation = origins
                .values()
                .any(|source| source.plan == Plan::Validation);
            let held = origins.values().any(|source| {
                matches!(source.plan, Plan::Oversized) && source.ops.len() <= unit.len()
            }) || unit.iter().any(|&j| parents.contains(&all.ops[j].key.id));
            if !held && !validation && origins.keys().all(|i| !dependencies.contains_key(*i)) {
                free.extend(unit);
                continue;
            }
            if !free.is_empty() {
                ordered.push_back(all.part(&free)?);
                free.clear();
            }
            let mut part = all.part(&unit)?;
            if held {
                part.plan = Plan::Oversized;
            } else if validation {
                part.plan = Plan::Validation;
            }
            for i in origins.keys() {
                if let Some(keys) = dependencies.get(*i) {
                    part.references.extend_from_slice(keys);
                }
            }
            ordered.push_back(part);
        }
        if !free.is_empty() {
            ordered.push_back(all.part(&free)?);
        }
        for clear in self
            .queue
            .iter()
            .filter(|i| i.action.clear() && !i.ops.is_empty())
        {
            ordered.push_back(clear.clone());
        }
        for (old, new) in self.queue.iter().zip(&mut ordered) {
            if old.ops == new.ops
                && old.local == new.local
                && old.before == new.before
                && old.edits == new.edits
                && old.references == new.references
                && old.history == new.history
                && old.action == new.action
                && (old.plan == new.plan || matches!(old.plan, Plan::Dependent))
            {
                new.plan = old.plan.clone();
                new.id = old.id;
            }
        }
        self.queue = ordered;
        Ok((removed, groups.departures))
    }
}

impl Replica<'_> {
    pub(in crate::sync::replica) fn resume_held(
        &mut self,
        s: &Session<'_>,
        local: &Workspace,
        now: u64,
    ) -> Result<bool> {
        let saved: Option<Vec<u8>> =
            self.db
                .query_row("SELECT reservation FROM sync_pace", [], |r| r.get(0))?;
        if let Some(raw) = saved {
            let signed = decode(&raw, LOG_LIMIT)?;
            let [_, _, _, seq, _, expires] = tuple(&tuple::<2>(&signed)?[0])?;
            let seq = natural(seq)?;
            if natural(expires)? > now
                && !dots(s.epoch, &self.image.pin.manifest()?.positions)?
                    .iter()
                    .any(|d| d.device == self.image.pin.stored.local && d.seq >= seq)
            {
                return Ok(false);
            }
        }
        let (mut removed, departures) = self.image.rebase_held(local)?;
        let mut blocked = BTreeSet::new();
        let mut index = 0;
        while let Some(intent) = self.image.queue.get(index) {
            if self.waits_for(intent, &blocked, local)? {
                let mut waiting = Vec::new();
                let mut free = Vec::new();
                for unit in intent.grouping(local, false)?.units {
                    let part = intent.part(&unit)?;
                    if self.waits_for(&part, &blocked, local)? {
                        part.block(&mut blocked, &departures)?;
                        waiting.extend(unit);
                    } else {
                        free.extend(unit);
                    }
                }
                if free.is_empty() {
                    if !matches!(intent.plan, Plan::Dependent) {
                        let waiting = &mut self.image.queue[index];
                        waiting.plan = Plan::Dependent;
                        waiting.id = crypto::random()?;
                    }
                    index += 1;
                    continue;
                }
                let next = intent.part(&free)?;
                let mut held = intent.part(&waiting)?;
                held.plan = Plan::Dependent;
                self.image.queue[index] = held;
                index += 1;
                self.image.queue.insert(index, next);
                continue;
            }
            let retry = match self.build(s, intent, local, now) {
                Err(BuildError::Failure(e)) => return Err(e),
                Ok(None) => {
                    removed.extend(intent.ops.iter().map(|o| o.key.clone()));
                    self.image.queue.remove(index);
                    continue;
                }
                Err(BuildError::Validation(e)) => {
                    let units = intent.grouping(local, false)?.units;
                    let parts = units
                        .iter()
                        .map(|unit| intent.part(unit))
                        .collect::<Result<Vec<_>>>()?;
                    if parts.len() == 1 {
                        eprintln!("Sync validation failed: {}", e.0);
                    }
                    Some((Plan::Validation, parts))
                }
                Ok(Some(p)) if !p.fits(&self.image.pin, 0)? => {
                    if let Some(archive) = self.archive_before_deletion(intent, &p, now, local)? {
                        self.image.queue.insert(index, archive);
                        continue;
                    }
                    Some((Plan::Oversized, self.parts(intent, &s.keys, &p, local)?))
                }
                _ => None,
            };
            if let Some((reason, parts)) = retry {
                if parts.len() > 1 {
                    self.image.queue.remove(index);
                    for part in parts.into_iter().rev() {
                        self.image.queue.insert(index, part);
                    }
                    continue;
                }
                intent.block(&mut blocked, &departures)?;
                if intent.plan != reason {
                    let held = &mut self.image.queue[index];
                    held.plan = reason;
                    held.id = crypto::random()?;
                }
                index += 1;
                continue;
            }
            for (i, pending) in self.image.queue.iter_mut().enumerate() {
                if matches!(pending.plan, Plan::Dependent)
                    || i == index && pending.plan.held().is_some()
                {
                    pending.id = crypto::random()?;
                    pending.plan = Plan::Packed;
                }
            }
            let next = self.image.queue.remove(index).unwrap();
            self.image.queue.push_front(next);
            self.persist(Change::Rebase(removed))?;
            return Ok(true);
        }
        if self.blocked_restores().is_empty()
            && self.image.attempt.is_none()
            && self.image.queue.iter().all(|i| i.expires <= now)
        {
            self.image.ack_limit = self.image.revision()?;
        }
        self.persist(Change::Rebase(removed))?;
        self.queue_expired(local, s.client, now)
    }
}

impl Intent {
    fn track_edit(
        &mut self,
        source: &Intent,
        old: usize,
        op: &Operation,
        body: Option<&[u8]>,
        local: &Workspace,
    ) -> Result<()> {
        let j = self.ops.len();
        if let Some(raw) = &op.body
            && let Some(after) = body
        {
            let history = self.history.entry(op.key.clone()).or_default();
            for (n, (earlier, _)) in history.iter().enumerate() {
                if same_value(local, &op.key, earlier, after)? {
                    for (_, ids) in history.drain(n..) {
                        for id in ids {
                            if let Some(indices) = self.edits.get_mut(&id) {
                                indices.remove(&j);
                                if indices.is_empty() {
                                    self.edits.remove(&id);
                                }
                            }
                        }
                    }
                    self.copy_local(source, &source.ops[old].key);
                    return Ok(());
                }
            }
            let added = source
                .edits
                .iter()
                .filter_map(|(id, indices)| {
                    (indices.contains(&old)
                        && !self.edits.get(id).is_some_and(|prior| prior.contains(&j)))
                    .then_some(*id)
                })
                .collect();
            history.push((raw.clone(), added));
        }
        self.inherit_edits(source, old, j);
        Ok(())
    }

    fn block(
        &self,
        blocked: &mut BTreeSet<String>,
        departures: &BTreeMap<String, Vec<String>>,
    ) -> Result<()> {
        for op in &self.ops {
            blocked.insert(op.key.id.clone());
            if let Some(parents) = departures.get(&op.key.id) {
                blocked.extend(parents.iter().cloned());
            }
            if let Some(raw) = &op.body
                && let Some(records::Body::Space(space)) = records::parse(&op.key, raw)?
            {
                blocked.extend([space.today, space.pinned, space.favorites]);
            }
        }
        Ok(())
    }

    fn depends_on(&self, blocked: &BTreeSet<String>, local: &Workspace) -> Result<bool> {
        if blocked.is_empty() {
            return Ok(false);
        }
        if self.references.iter().any(|key| blocked.contains(&key.id)) {
            return Ok(true);
        }
        for op in &self.ops {
            if blocked.contains(&op.key.id) {
                return Ok(true);
            }
            let Some(raw) = &op.body else {
                continue;
            };
            let target = match records::parse(&op.key, raw)? {
                Some(records::Body::Item(item)) => {
                    if blocked.contains(&item.profile) {
                        return Ok(true);
                    }
                    if let Some(parent) = item.membership.parent.or(item.source_today)
                        && (blocked.contains(&parent)
                            || local.ancestors(&parent).any(|a| blocked.contains(&a.id)))
                    {
                        return Ok(true);
                    }
                    continue;
                }
                Some(records::Body::Space(space)) => {
                    if blocked.contains(&space.profile) {
                        return Ok(true);
                    }
                    continue;
                }
                Some(records::Body::RoutingRule(rule)) => {
                    if blocked.contains(&rule.profile) {
                        return Ok(true);
                    }
                    rule.destination
                }
                Some(records::Body::RoutingDefault(target)) => target,
                _ => continue,
            };
            match target {
                records::Target::Space { id } | records::Target::LittleWindow { profile: id }
                    if blocked.contains(&id) =>
                {
                    return Ok(true);
                }
                _ => {}
            }
        }
        Ok(false)
    }
}

pub(in crate::sync) fn import_conflict(
    db: &Connection,
    before: &Workspace,
    after: &Workspace,
    millis: u64,
) -> Result<Option<crate::storage::ImportConflict>> {
    let moved = |id: &str| {
        before
            .items
            .get(id)
            .zip(after.items.get(id))
            .is_some_and(|(a, b)| a.profile_id != b.profile_id)
    };
    if !before.items.keys().any(|id| moved(id)) {
        return Ok(None);
    }
    let Some(intent) = changes(before, after, &BTreeSet::new(), None)? else {
        return Ok(None);
    };
    let (raw, anchor): (Vec<u8>, Vec<u8>) = db.query_row(
        "SELECT image,anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let (mut image, _, _, _) = Image::load(db, &raw, &anchor, None)?;
    let mut manifest = image.pin.manifest()?;
    let [_, _, group, epoch, _, _] = tuple(&manifest.scope)?;
    let epoch = natural(epoch)?;
    let keys = ItemKeys::new(&[0; 32], fixed(group)?, epoch);
    image.import_pending(db)?;
    for pending in &image.queue {
        let (clock, ops) = image.operations(
            &keys,
            pending,
            millis / 1000,
            pending.check_splits().then_some((before, pending.action.clear().then_some(before))),
        )?;
        if ops.is_empty() {
            continue;
        }
        let (dot, deps) = image.next_position(&manifest)?;
        image.state.merge_verified(dot, &deps, clock, ops)?;
        let positions = manifest.positions.as_array_mut().unwrap();
        let position = array([
            bytes(dot.device),
            bytes(dot.incarnation),
            uint(dot.seq),
            bytes([0; 32]),
        ]);
        if let Some(row) = positions
            .iter_mut()
            .find(|v| v.as_array().unwrap()[0] == bytes(dot.device))
        {
            *row = position;
        } else {
            positions.push(position);
        }
    }
    let mut large = Vec::new();
    for unit in intent.grouping(before, false)?.units {
        let Some(root) = unit
            .iter()
            .map(|&i| &intent.ops[i].key)
            .find(|k| k.kind == "item" && moved(&k.id))
        else {
            continue;
        };
        let part = intent.part(&unit)?;
        let fits = |part: &Intent| -> Result<bool> {
            let built = image.build(&keys, None, &manifest, part, millis / 1000, None)?;
            built.map_or(Ok(true), |p| p.fits(&image.pin, 64 * 1024))
        };
        if fits(&part)? {
            continue;
        }
        let runs = part.grouping(before, true)?.units;
        let mut sendable = runs.len() > 1;
        for run in runs {
            sendable = sendable && fits(&part.part(&run)?)?;
        }
        if !sendable {
            large.push(root.id.clone());
        }
    }
    Ok((!large.is_empty()).then_some(crate::storage::ImportConflict::Items(large)))
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod plan_test;
