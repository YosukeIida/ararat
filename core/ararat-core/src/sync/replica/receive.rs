use super::*;

#[cfg(test)]
thread_local! {
    pub(super) static REPLACEMENT_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Default)]
pub(super) struct Pages {
    pub(super) proofs: Vec<Vec<u8>>,
    pub(super) rows: BTreeMap<Digest, (u64, Vec<u8>)>,
    pub(super) cursor: Option<Value>,
    pub(super) head: u64,
    pub(super) moved: u32,
    pub(super) frozen: bool,
}
pub(super) fn position(cursor: &Value) -> Result<(Digest, u64, u64, Digest)> {
    let [base, after, rev, key] = tuple(cursor)?;
    Ok((fixed(base)?, number(after)?, number(rev)?, fixed(key)?))
}
impl Pages {
    fn last_admission(&self) -> Result<Vec<u8>> {
        for raw in self.proofs.iter().rev() {
            let proof = decode(raw, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            if tuple::<2>(event)?[0].as_text() == Some("membership") {
                return Ok(encode(signed));
            }
        }
        Err(invalid("Missing staged admission"))
    }

    pub(super) fn staged(db: &Connection, start: u64) -> Result<(Self, Option<Value>)> {
        let mut pages = Self::default();
        let mut base = start;
        let mut q = db.prepare("SELECT slot,data FROM sync_pages ORDER BY slot=-1,slot")?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            let n = row.get::<_, i64>(0)?;
            if n == 0 {
                pages.frozen = true;
                continue;
            }
            let saved = decode(&row.get::<_, Vec<u8>>(1)?, 2 * LOG_LIMIT)?;
            if pages.cursor.is_none()
                && let Some(first) = list(&tuple::<6>(&saved)?[1])?.first()
            {
                base = start.min(natural(&tuple::<2>(first)?[0])? - 1);
            }
            let done = pages.append(base, &saved, 128)?;
            if done != (n == -1) {
                return Err(invalid("Invalid staged completion"));
            }
            if done {
                if base < start {
                    if pages.head <= start { return Err(invalid("Stale staged membership")); }
                    pages.proofs.drain(..(start - base) as usize);
                    pages.rows.retain(|_, (revision, _)| *revision > start);
                }
                return Ok((pages, Some(tuple::<6>(&saved)?[0].clone())));
            }
        }
        Ok((pages, None))
    }
    pub(super) fn boundary(
        &self,
        scope: &Value,
        from: usize,
    ) -> Result<(usize, Option<Value>)> {
        let mut parent = None;
        for (i, raw) in self.proofs.iter().enumerate().skip(from) {
            let proof = decode(raw, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
            if fields[0] != *scope {
                let [tag, tip] = tuple(event)?;
                if string(tag)? != "membership"
                    || tip != &fields[4]
                    || tip != &tuple::<6>(&fields[0])?[5]
                {
                    return Err(invalid("Invalid membership proof"));
                }
                return Ok((i, parent));
            }
            parent = Some(signed.clone());
        }
        Err(invalid("Missing membership proof"))
    }

    fn before_membership(mut self, scope: &Value, start: u64) -> Result<Option<(Self, Value)>> {
        let (count, Some(parent)) = self.boundary(scope, 0)? else { return Ok(None) };
        self.head = start + count as u64;
        self.proofs.truncate(count);
        for raw in &self.proofs {
            let proof = decode(raw, LOG_LIMIT)?;
            let [batch, _] = tuple(&tuple::<2>(&proof)?[0])?;
            for write in list(&tuple::<6>(batch)?[5])? {
                let id = fixed::<32>(&tuple::<2>(write)?[0])?;
                if self.rows.get(&id).is_some_and(|(revision, _)| *revision > self.head) {
                    return Ok(None);
                }
            }
        }
        self.rows.retain(|_, (revision, _)| *revision <= self.head);
        Ok(Some((self, parent)))
    }

    pub(super) fn missing_proofs(&self, start: u64, reply: &Value) -> Result<bool> {
        let [head, proofs, _, _, done, _] = tuple(reply)?;
        let through = natural(&tuple::<7>(&tuple::<2>(head)?[0])?[1])?;
        let proofs = list(proofs)?;
        let mut expected = start.checked_add(self.proofs.len() as u64)
            .ok_or_else(|| invalid("Invalid proof index"))?;
        for proof in proofs {
            expected = expected.checked_add(1).ok_or_else(|| invalid("Invalid proof index"))?;
            if natural(&tuple::<2>(proof)?[0])? != expected {
                return Ok(true);
            }
        }
        Ok(expected < through && (proofs.is_empty() || *done == Value::Bool(true)))
    }

    pub(super) fn append(&mut self, start: u64, reply: &Value, size: u64) -> Result<bool> {
        let [head, proofs, items, cursor, done, _] = tuple(reply)?;
        let through = natural(&tuple::<7>(&tuple::<2>(head)?[0])?[1])?;
        let done = done
            .as_bool()
            .ok_or_else(|| invalid("Invalid page completion"))?;
        let (base, after, v, k) = position(cursor)?;
        let (old, mut n, mut rev, mut key) = self
            .cursor
            .as_ref()
            .map(position)
            .transpose()?
            .unwrap_or((base, start, start, [255; 32]));
        if old != base
            || through < self.head
            || through < start
            || list(proofs)?.len() + list(items)?.len() > size as usize
        {
            return Err(invalid("Discontinuous page"));
        }
        for proof in list(proofs)? {
            let [index, raw] = tuple(proof)?;
            n = n
                .checked_add(1)
                .ok_or_else(|| invalid("Invalid proof index"))?;
            if natural(index)? != n {
                return Err(invalid("Proof gap"));
            }
            self.proofs.push(binary(raw)?.to_vec());
        }
        for item in list(items)? {
            let [index, id, raw] = tuple(item)?;
            let pair = (natural(index)?, fixed(id)?);
            if n != through || pair <= (rev, key) || pair.0 > through {
                return Err(invalid("Invalid item order"));
            }
            (rev, key) = pair;
            self.rows.insert(key, (rev, binary(raw)?.to_vec()));
        }
        if done {
            (rev, key) = (through, [255; 32])
        }
        if n != after
            || n > through
            || done && n != through
            || (v, k) != (rev, key)
            || !done && list(proofs)?.is_empty() && list(items)?.is_empty()
        {
            return Err(invalid("Invalid page cursor"));
        }
        if self.head != 0 && through > self.head {
            self.moved += 1
        }
        self.head = through;
        self.cursor = Some(cursor.clone());
        Ok(done)
    }
}
pub(super) fn check_item_clock(
    entries: &[merge::Entry],
    dot: merge::Dot,
    history: &BTreeMap<merge::Dot, (Clock, Vec<merge::Dot>)>,
) -> Result<()> {
    if !entries.iter().any(|e| e.dot == dot)
        || entries.iter().any(|e| {
            e.dot.epoch == dot.epoch
                && e.dot.device == dot.device
                && e.dot.incarnation == dot.incarnation
                && e.dot.seq > dot.seq
        })
        || entries
            .iter()
            .any(|e| history.get(&e.dot).is_some_and(|(c, _)| e.clock != *c))
    {
        return Err(invalid("Invalid item clock"));
    }
    Ok(())
}

pub(super) fn parse_entry(value: &Value) -> Result<merge::Entry> {
    let [dot, clock, deps, op] = tuple(value)?;
    let [epoch, id, inc, seq] = tuple(dot)?;
    let dot = merge::Dot {
        epoch: natural(epoch)?,
        device: fixed(id)?,
        incarnation: fixed(inc)?,
        seq: natural(seq)?,
    };
    let mut dependencies = BTreeMap::new();
    for dep in list(deps)? {
        let [device, inc, seq] = tuple(dep)?;
        let writer = (fixed(device)?, fixed(inc)?);
        if dependencies
            .last_key_value()
            .is_some_and(|(k, _)| *k >= writer)
            || writer == (dot.device, dot.incarnation) && natural(seq)? >= dot.seq
        {
            return Err(invalid("Invalid frontier dependency"));
        }
        dependencies.insert(writer, natural(seq)?);
    }
    Ok(merge::Entry {
        dot,
        dependencies,
        generation: None,
        clock: Clock::parse(clock)?,
        operation: Operation::parse(op)?,
    })
}
impl StatePin {
    pub(super) fn verify_page_head(&self, head: &Value) -> Result<()> {
        let signer = fixed(&tuple::<7>(&tuple::<2>(head)?[0])?[6])?;
        let (key, _) = self.member(signer)?;
        Manifest::from_signed(&key, &encode(head)).map_err(|_| crate::storage::StoreError::network())?;
        Ok(())
    }
}

impl Replica<'_> {
    pub(super) fn receive(
        &mut self,
        s: &Session<'_>,
        sample: &mut Option<Contact>,
    ) -> Result<Option<Progress>> {
        let start = self.image.revision()?;
        let (mut pages, completed) = Pages::staged(self.db, start)?;
        self.admission = None;
        if completed.is_some() {
            self.admission = Some(pages.last_admission()?);
            return Ok(Some(Progress::NewBase));
        }
        let mut retried = false;
        loop {
            let freeze = pages.moved >= 2 && !pages.frozen;
            let request = array([
                pages.cursor.clone().unwrap_or(uint(start)),
                uint(s.size),
                Value::Bool(freeze),
            ]);
            let reply = match self.first_page.take().map_or_else(
                || s.post_with_sender(self.db, "page", encode(&request), Some(self)),
                |(_, reply)| reply,
            )? {
                Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
                Reply::Conflict => {
                    self.db.execute("DELETE FROM sync_pages WHERE slot>0", [])?;
                    if pages.cursor.is_none() {
                        if !retried {
                            retried = true;
                            continue;
                        }
                        return self.rejected_page(s, sample);
                    }
                    pages = Pages {
                        frozen: pages.frozen,
                        ..Pages::default()
                    };
                    continue;
                }
                Reply::Data(v) => v,
            };
            if freeze {
                pages.frozen = true;
                self.db
                    .execute("INSERT OR IGNORE INTO sync_pages VALUES(0,x'')", [])?;
            }
            let [head, _, _, cursor, _, _] = tuple(&reply)?;
            if position(cursor)?.0 != self.image.directory.base {
                self.db.execute("DELETE FROM sync_pages", [])?;
                return Ok(Some(Progress::NewBase));
            }
            let fields = tuple::<7>(&tuple::<2>(head)?[0])?;
            let revision = natural(&fields[1])?;
            let pinned = self.image.pin.manifest()?;
            if fields[0] == pinned.scope {
                if revision < start
                    || revision == start && hash_value("manifest", head) != self.image.pin.hash()
                    || pages.missing_proofs(start, &reply)?
                {
                    self.check_head(head, false)?;
                    self.stop(StopReason::MissingProofs, self.image.pin.floor)?;
                }
            }
            if revision > start && pages.cursor.is_none() && self.plan_send && !self.checked_copy {
                match s.post(self.db, "ack", encode(&Value::Null))? {
                    Reply::Data(value) => {
                        self.inspect_copy_ack(&tuple::<2>(&value)?[0])?;
                        self.checked_copy = true;
                    }
                    Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
                    Reply::Conflict => return Ok(Some(Progress::NewBase)),
                }
            }
            if pages.append(start, &reply, s.size)? {
                let scope = &tuple::<7>(&tuple::<2>(head)?[0])?[0];
                let pinned = self.image.pin.manifest()?.scope;
                if *scope != pinned {
                    let last = pages.last_admission()?;
                    let manifest = decode(&last, LOG_LIMIT)?;
                    let consistent = *scope == tuple::<7>(&tuple::<2>(&manifest)?[0])?[0];
                    self.admission = Some(last);
                    self.db.execute("INSERT INTO sync_pages VALUES(-1,?1)", [encode(&reply)])?;
                    if consistent {
                        let apply = || -> Result<()> {
                            if let Some((prefix, parent)) = pages.before_membership(&pinned, start)? {
                                self.complete(&s.keys, prefix, &parent)?;
                            }
                            Ok(())
                        };
                        if let Err(error) = apply() {
                            self.db.execute("DELETE FROM sync_pages WHERE slot >= -1", [])?;
                            return Err(error);
                        }
                    }
                    return Ok(Some(Progress::NewBase));
                }
                self.db.execute("DELETE FROM sync_pages", [])?;
                self.complete(&s.keys, pages, head)?;
                return Ok(None);
            }
            self.db
                .execute("INSERT INTO sync_pages(data) VALUES(?1)", [encode(&reply)])?;
        }
    }
    pub(super) fn apply_receipt(&mut self, keys: &ItemKeys, commit: &Value) -> Result<()> {
        let [proof, bodies] = tuple(commit)?;
        let [signed, head] = tuple(proof)?;
        let [batch, _] = tuple(signed)?;
        let writes = list(&tuple::<6>(batch)?[5])?;
        let bodies = list(bodies)?;
        let revision = self.image.revision()? + 1;
        let mut pages = Pages {
            head: revision,
            proofs: vec![encode(proof)],
            ..Pages::default()
        };
        if writes.len() != bodies.len() {
            return Err(invalid("Incomplete saved commit"));
        }
        for (write, row) in writes.iter().zip(bodies) {
            let [id, desc] = tuple(write)?;
            pages.rows.insert(
                fixed(id)?,
                (revision, encode(&array([desc.clone(), row.clone()]))),
            );
        }
        self.complete(keys, pages, head)
    }
    pub(super) fn resume_membership(
        &mut self,
        keys: &ItemKeys,
        roster: &crate::sync::roster::Roster,
        signed: &[u8],
    ) -> Result<()> {
        let start = self.image.revision()?;
        let (mut pages, head) = Pages::staged(self.db, start)?;
        let head = head.ok_or_else(|| invalid("Missing staged head"))?;
        let pin = &self.image.pin;
        let requested = decode(signed, LOG_LIMIT)?;
        let fields = tuple::<7>(&tuple::<2>(&requested)?[0])?;
        let revision = natural(&fields[1])?;
        let count = revision
            .checked_sub(start)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|&n| n > 0 && n <= pages.proofs.len())
            .ok_or_else(|| invalid("Invalid membership revision"))?;
        let complete = fields[0] == tuple::<7>(&tuple::<2>(&head)?[0])?[0];
        if complete || signed == pages.last_admission()? {
            self.db.execute("DELETE FROM sync_pages WHERE slot >= -1", [])?;
        }
        if complete && natural(&tuple::<6>(&fields[0])?[4])? > roster.revisions.len() as u64 {
            return Err(crate::storage::StoreError::network());
        }
        let (proofs, target) = if complete {
            (&pages.proofs[..], &head)
        } else {
            (&pages.proofs[..count], &requested)
        };
        let (candidate, authorities) = crate::sync::catchup::continuity::verify_epoch(
            pin,
            &self.image.directory,
            Source::Cached(&self.cache),
            proofs,
            HeadCut {
                revision: if complete { pages.head } else { revision },
                hash: hash_value("manifest", target),
                floor: pin.floor,
            },
            Some(roster),
        )
        .map_err(|error| match error {
            VerifyError::InvalidMembership(cause) => {
                roster_transition_error(VerifyError::InvalidProof(cause))
            }
            VerifyError::InvalidProof(cause) => cause,
            _ => invalid("Invalid membership chain"),
        })?;
        if authorities.last_key_value().map(|(&r, _)| r) != Some(revision)
            || tuple::<2>(&decode(&proofs[count - 1], LOG_LIMIT)?)?[1] != requested
        {
            return Err(invalid("Conflicting membership manifest"));
        }
        if !complete {
            if signed == pages.last_admission()? {
                return Err(invalid("Conflicting membership manifest"));
            }
            return Ok(());
        }
        let mut revision = start;
        pages.proofs.retain(|_| {
            revision += 1;
            !authorities.contains_key(&revision)
        });
        self.merge_pages(keys, pages, candidate, authorities, None)
    }
    fn complete(&mut self, keys: &ItemKeys, pages: Pages, head: &Value) -> Result<()> {
        let pin = &self.image.pin;
        if pages.proofs.is_empty()
            && pages.rows.is_empty()
            && self.image.receipt.is_none()
            && pages.head == self.image.revision()?
            && hash_value("manifest", head) == pin.hash()
        {
            return Ok(());
        }
        let target = HeadCut {
            revision: pages.head,
            hash: hash_value("manifest", head),
            floor: pin.floor,
        };
        let candidate = verify(
            pin,
            &self.image.directory,
            Source::Cached(&self.cache),
            &pages.proofs,
            target,
        );
        let candidate = match candidate {
            Ok(c) => c,
            Err(
                crate::sync::catchup::continuity::VerifyError::Fork
                | crate::sync::catchup::continuity::VerifyError::Rollback,
            ) => {
                pin.verify_page_head(head)?;
                self.conflict(pages.proofs.into_iter().chain([encode(head)]).collect())?;
                return Err(invalid("State continuity check failed"));
            }
            Err(_) => return Err(invalid("State continuity check failed")),
        };
        self.merge_pages(keys, pages, candidate, BTreeMap::new(), None)
    }
    pub(super) fn merge_pages(
        &mut self,
        keys: &ItemKeys,
        pages: Pages,
        candidate: crate::sync::catchup::continuity::Candidate,
        authorities: crate::sync::catchup::continuity::Authorities,
        replacement: Option<Option<Vec<u8>>>,
    ) -> Result<()> {
        let pin = &self.image.pin;
        let pinned = pin.manifest()?;
        let epoch = natural(&tuple::<6>(&pinned.scope)?[3])?;
        if let Some((revision, hash)) = self.image.receipt {
            let raw = pages
                .proofs
                .first()
                .ok_or_else(|| invalid("Missing committed proof"))?;
            let proof = decode(raw, LOG_LIMIT)?;
            if revision != pinned.revision + 1
                || hash_value("manifest", &tuple::<2>(&proof)?[1]) != hash
            {
                self.conflict(pages.proofs.clone())?;
                return Err(invalid("Receipt fork"));
            }
        }
        let member = |revision, writer| match authorities.range(revision..).next() {
            Some((_, members)) => members
                .get(&writer)
                .copied()
                .ok_or_else(|| invalid("Unauthorized state writer")),
            None => candidate.pin.member(writer),
        };
        let mut committed = self.image.receipt.is_some();
        let mut local_dot = None;
        let mut removed = 0;
        let mut written = BTreeSet::new();
        let mut foreign = BTreeSet::new();
        let mut latest = BTreeMap::new();
        let mut state = self.state().clone();
        let mut history = BTreeMap::new();
        for raw in &pages.proofs {
            let proof = decode(raw, LOG_LIMIT)?;
            let [signed, manifest] = tuple(&proof)?;
            let values = tuple::<7>(&tuple::<2>(manifest)?[0])?;
            let rev = natural(&values[1])?;
            let key = member(rev, fixed(&values[6])?)?.0;
            let batch = Batch::from_signed(&key, &encode(signed))?;
            if batch.archive_start.is_some() {
                removed += list(&batch.writes)?.len();
            }
            let slot = batch.slot(&key)?;
            if slot.author == candidate.pin.stored.local && self.image.receipt.is_none_or(|r| r.0 != rev) {
                if rev != pinned.revision + 1 || !self.image.matches_commit(&proof)? {
                    self.inspect_copy_proof(&proof)?;
                    return Err(invalid("Unrecognized local commit"));
                }
                committed = true;
            }
            let dot = merge::Dot {
                epoch,
                device: slot.author,
                incarnation: slot.incarnation,
                seq: slot.sequence,
            };
            if slot.author == candidate.pin.stored.local { local_dot = Some(dot); }
            let deps = dots(epoch, &batch.dependencies)?;
            state.advance_verified(dot, &deps, batch.clock)?;
            history.insert(dot, (batch.clock, deps));
            let own = committed && rev == pinned.revision + 1;
            for write in list(&batch.writes)? {
                let [id, desc] = tuple(write)?;
                if !own {
                    written.insert(fixed::<32>(id)?);
                }
                latest.insert(
                    fixed::<32>(id)?,
                    (rev, desc.clone(), key, dot, slot.operation),
                );
            }
        }
        if latest.len() != pages.rows.len() {
            return Err(invalid("Missing or extra state rows"));
        }
        if pages.proofs.is_empty() && authorities.is_empty() {
            return Ok(());
        }

        #[cfg(test)]
        let mut sequential = state.clone();
        let mut prior_entries = std::mem::take(&mut state.entries);
        let mut replaced = BTreeMap::<String, BTreeSet<String>>::new();
        let items = pages.rows.keys().copied().collect();
        for (id, (rev, raw)) in pages.rows {
            let (expected, desc, key, dot, operation) = latest
                .remove(&id)
                .ok_or_else(|| invalid("Unexpected state item"))?;
            let value = decode(&raw, LOG_LIMIT)?;
            let [actual, row] = tuple(&value)?;
            let (generation, version, _, deleted) = fields(&desc)?;
            let header = ItemHeader {
                author: dot.device,
                operation,
                id,
                generation,
                version,
                deleted,
            };
            if expected != rev || *actual != desc || header.descriptor(row) != desc {
                return Err(invalid("Row differs from signed transition"));
            }
            let plain = keys.open(&key, &header, row)?;
            let [kind, name, payload] = tuple(&plain)?;
            let (kind, name) = (string(kind)?, string(name)?);
            let mut entries = vec![];
            if deleted {
                for d in list(&tuple::<2>(payload)?[1])? {
                    let [epoch, writer, seq] = tuple(d)?;
                    let writer = fixed(writer)?;
                    let deletion = merge::Dot {
                        epoch: natural(epoch)?,
                        device: writer,
                        incarnation: member(rev, writer)?.1,
                        seq: natural(seq)?,
                    };
                    let entry = if let Some((clock, deps)) = history.get(&deletion) {
                        let mut dependencies: BTreeMap<_, _> = deps
                            .iter()
                            .map(|d| ((d.device, d.incarnation), d.seq))
                            .collect();
                        if deletion.seq > 1 {
                            dependencies
                                .insert((deletion.device, deletion.incarnation), deletion.seq - 1);
                        }
                        merge::Entry {
                            dot: deletion,
                            clock: *clock,
                            generation: None,
                            dependencies,
                            operation: Operation {
                                key: Key::v1(kind, name),
                                verb: Verb::Delete,
                                body: None,
                            },
                        }
                    } else {
                        self.state()
                            .frontiers()
                            .remove(&Key::v1(kind, name))
                            .unwrap_or_default()
                            .into_iter()
                            .find(|e| e.dot == deletion && e.operation.verb == Verb::Delete)
                            .ok_or_else(|| invalid("Unknown deletion"))?
                    };
                    entries.push(entry);
                }
            } else {
                for v in list(payload)? {
                    entries.push(parse_entry(v)?);
                }
            }
            check_item_clock(&entries, dot, &history)?;
            if kind == "item" && written.contains(&id) {
                foreign.insert(name.to_owned());
            }
            #[cfg(test)]
            sequential.replace_verified(entries.clone(), kind, name)?;
            if replaced.entry(name.to_owned()).or_default().insert(kind.to_owned()) {
                state.insert_verified(entries, kind, name)?;
            } else {
                state.replace_verified(entries, kind, name)?;
            }
        }
        let mut frontiers: BTreeSet<_> = state.entries.keys().cloned().collect();
        prior_entries.retain(|key, _| {
            #[cfg(test)]
            REPLACEMENT_VISITS.set(REPLACEMENT_VISITS.get() + 1);
            let remove = replaced.get(&key.id).is_some_and(|kinds| kinds.contains(family(key)));
            if remove { frontiers.insert(key.clone()); }
            !remove
        });
        state.entries.append(&mut prior_entries);
        #[cfg(test)]
        assert_eq!(state.entries, sequential.entries);
        let changed = replaced.into_keys().collect();
        state.finish_verified(self.state(), &changed)?;
        state.check_received_changes(
            &self.image.state,
            &history.values().map(|(clock, _)| *clock).collect(),
            &changed,
            &mut self.received_references,
        )?;
        let old_state = std::mem::replace(&mut self.image.state, state);
        let old_map = std::mem::replace(&mut self.image.map, candidate.map().clone());
        self.cache = candidate.cache;
        self.image.pin = candidate.pin;
        let mut released = BTreeSet::new();
        let mut local_deletions = BTreeMap::new();
        if committed {
            self.image.receipt = None;
            self.image.attempt = None;
            if let Some(sent) = self.image.queue.pop_front() {
                local_deletions = self.image.committed_deletions(&sent, local_dot);
                released.extend(sent.ops.into_iter().map(|op| op.key));
            }
        }
        if !authorities.is_empty() {
            self.image.attempt = None;
            for intent in &mut self.image.queue {
                intent.expires = 0;
            }
        } else if self.image.attempt.is_some()
            && let Some(first) = self.image.queue.front_mut()
            && first.check_splits()
        {
            self.image.attempt = None;
            first.expires = 0;
        }
        self.persist_rows(Change::Receive {
            rotated: false,
            foreign,
            local_deletions,
            removed,
            state: &old_state,
            map: &old_map,
            released,
        }, replacement, |_| Ok(()), Some(journal::ReceivedRows { frontiers, items }))
    }
}

impl Image {
    pub(super) fn committed_deletions(&self, sent: &Intent, dot: Option<merge::Dot>) -> BTreeMap<Key, RestoreLoss> {
        let reason = match sent.action {
            Action::Expire(_) => RestoreLoss::LocalExpiry,
            Action::Clear | Action::ConfirmedClear => RestoreLoss::LocalClear,
            _ => return BTreeMap::new(),
        };
        sent.ops.iter().filter(|op| self.state.winning().get(&op.key).is_some_and(|entry|
            entry.operation.verb == Verb::Delete && Some(entry.dot) == dot
        )).map(|op| (op.key.clone(), reason)).collect()
    }

    pub(super) fn cancel_stale_archives(&mut self, local: &Workspace, foreign: &BTreeSet<String>, released: &mut BTreeSet<Key>, now: u64) -> Result<()> {
        let automatic = |row: &&crate::model::Item| row.archive.as_ref().is_some_and(|a| a.source == "automatic");
        let changed: BTreeSet<_> = foreign.iter().flat_map(|id| local.ancestors(id))
            .filter(automatic).map(|row| &row.id).collect();
        let mut stale = BTreeSet::new();
        if self.attempt.is_some() && let Some(first) = self.queue.front() {
            stale.extend(first.ops.iter()
                .filter(|op| op.key.kind == "item" && op.verb == Verb::Put)
                .filter_map(|op| local.items.get(&op.key.id))
                .filter(automatic).map(|row| &row.id));
            if !stale.is_empty() {
                let mut received = self.state.workspace_before_collapse(local)?;
                received.repair_tree();
                for op in received.auto_archive(now).map_err(|e| invalid(&e.0))? {
                    if let crate::model::Op::Put(crate::model::Record::Item(row)) = op {
                        stale.remove(&row.id);
                    }
                }
            }
        }
        if changed.is_empty() && stale.is_empty() { return Ok(()); }
        for (index, intent) in self.queue.iter_mut().enumerate() {
            let signed = index == 0 && self.attempt.is_some();
            let roots = if signed { &stale } else { &changed };
            for i in (0..intent.ops.len()).rev() {
                let op = &intent.ops[i];
                if op.verb != Verb::Put || !roots.contains(&op.key.id) { continue; }
                let Some(before) = item_body(&op.key, intent.before[i].as_deref())? else { continue };
                let Some(mut after) = item_body(&op.key, op.body.as_deref())? else { continue };
                if before.state != records::ItemState::Live || after.state != records::ItemState::Archived { continue; }
                if after.archived_at != Some(local.items[&op.key.id].lifecycle_changed_at) { continue; }
                if signed { self.attempt = None; }
                if let Action::Capture { archived, .. } = &mut intent.action {
                    archived.remove(&op.key.id);
                }
                after.state = before.state.clone();
                after.source_today.clone_from(&before.source_today);
                after.archived_at = before.archived_at;
                after.retention = before.retention;
                released.insert(op.key.clone());
                intent.local.remove(&op.key);
                if after == before {
                    intent.remove_op(i);
                } else {
                    intent.ops[i].body = Some(serde_json::to_vec(&after)?);
                }
                intent.id = crypto::random()?;
                intent.expires = 0;
            }
        }
        self.queue.retain(|i| !i.ops.is_empty());
        Ok(())
    }

    pub(super) fn protect_clear(&mut self, old: &State, foreign: &BTreeSet<String>) -> Result<()> {
        if foreign.is_empty() || !self.queue.iter().any(|i| i.action.clear()) {
            return Ok(());
        }
        let pending: BTreeMap<_, _> = self.queue.iter().filter(|i| !i.action.clear())
            .flat_map(|i| &i.ops).filter(|op| op.key.kind == "item")
            .map(|op| (&op.key, op.body.as_deref())).collect();
        let mut protected = BTreeSet::new();
        for id in self.waiting_clear() {
            for (state, prefer_pending) in [(old, false), (&self.state, false), (old, true), (&self.state, true)] {
                let mut at = id.clone();
                let mut seen = BTreeSet::new();
                while seen.insert(at.clone()) {
                    if foreign.contains(&at) {
                        protected.insert(id.clone());
                        break;
                    }
                    let key = Key::v1("item", &at);
                    let shared = state.winning().get(&key).map(|e| e.operation.body.as_deref());
                    let queued = pending.get(&key).copied();
                    let raw = if prefer_pending { queued.or(shared) } else { shared.or(queued) }.flatten();
                    let Some(raw) = raw else { break };
                    let item: records::ItemBody = serde_json::from_slice(raw)?;
                    let Some(parent) = item.membership.parent else { break };
                    at = parent;
                }
            }
        }
        self.exclude_clear(&protected)
    }
}
