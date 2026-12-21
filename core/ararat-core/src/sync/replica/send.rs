use super::*;
use crate::sync::crypto::public_key;

struct Prepared {
    slot: Slot,
    clock: Clock,
    dependencies: Value,
    reads: Value,
    writes: Value,
    rows: Value,
}
impl Replica<'_> {
    fn read_set(&self, ids: impl Iterator<Item = Digest>) -> Result<Value> {
        let mut reads = BTreeMap::new();
        for id in ids {
            let prior = self
                .image
                .map
                .items
                .get(&id)
                .or_else(|| self.image.pin.deletions().get(&id).map(|p| &p.0))
                .cloned()
                .unwrap_or(Value::Null);
            reads.insert(id, array([bytes(id), prior, Value::Null]));
        }
        for (index, (id, desc, _)) in self.image.directory.entries.iter().enumerate() {
            if self.image.map.bitmap[index / 8] & (128 >> (index % 8)) == 0
                && reads.contains_key(id)
            {
                reads.insert(
                    *id,
                    array([
                        bytes(id),
                        desc.clone(),
                        array([
                            bytes(self.image.directory.base),
                            uint(index as u64),
                            bytes(entry_hash(*id, desc)?),
                        ]),
                    ]),
                );
            }
        }
        Ok(array(reads.into_values()))
    }
    fn prepare(&self, s: &Session<'_>, ops: Vec<Operation>, clock: Clock) -> Result<Prepared> {
        let intent = &self.image.queue[0];
        let parent = self.image.pin.manifest()?;
        let author = self.image.pin.stored.local;
        let (_, incarnation) = self.image.pin.member(author)?;
        let deps = dots(s.epoch, &parent.positions)?;
        let sequence = deps
            .iter()
            .find(|d| d.device == author)
            .map_or(0, |d| d.seq)
            .checked_add(1)
            .ok_or_else(|| invalid("Writer sequence exhausted"))?;
        let slot = Slot {
            scope: parent.scope,
            author,
            incarnation,
            sequence,
            operation: intent.id,
            expires: intent.expires,
        };
        let dot = merge::Dot {
            device: author,
            incarnation,
            epoch: s.epoch,
            seq: sequence,
        };
        let mut targets = BTreeMap::new();
        for op in &ops {
            let f = family(&op.key);
            let name = s.keys.name(f, &op.key.id);
            targets.insert(name, (f.to_owned(), op.key.id.clone()));
        }
        let next = self.state().merged_verified(dot, &deps, clock, ops)?;
        let required = next.check_changes(self.state(), clock)?;
        let target_ids = targets
            .values()
            .map(|(_, id)| id.as_str())
            .collect::<BTreeSet<_>>();
        let mut groups = BTreeMap::<Digest, Vec<_>>::new();
        for (key, entries) in &next.entries {
            if !target_ids.contains(key.id.as_str()) {
                continue;
            }
            let id = s.keys.name(family(key), &key.id);
            if targets.contains_key(&id) {
                groups
                    .entry(id)
                    .or_default()
                    .extend(entries.iter().cloned())
            }
        }
        let reads = self.read_set(
            targets
                .keys()
                .copied()
                .chain(required.iter().map(|k| s.keys.name(family(k), &k.id)))
                .chain(
                    intent
                        .references
                        .iter()
                        .map(|k| s.keys.name(family(k), &k.id)),
                ),
        )?;
        let mut writes = vec![];
        let mut rows = vec![];
        for read in list(&reads)? {
            let [id, old, _] = tuple(read)?;
            let name = fixed(id)?;
            let Some((kind, key)) = targets.get(&name) else {
                continue;
            };
            let entries = groups
                .get(&name)
                .ok_or_else(|| invalid("Missing resulting item"))?;
            let deleted = entries
                .iter()
                .any(|e| e.operation.key.kind == *kind && e.operation.verb == Verb::Delete);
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
                    .filter(|e| e.operation.verb == Verb::Delete)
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
            let row = s.keys.seal(
                &s.client.signing,
                &header,
                &array([text(kind), text(key), payload]),
            )?;
            writes.push(array([id.clone(), header.descriptor(&row)]));
            rows.push(row);
        }
        Ok(Prepared {
            slot,
            clock,
            dependencies: parent.positions,
            reads,
            writes: array(writes),
            rows: array(rows),
        })
    }
    fn sign(&self, s: &Session<'_>, p: Prepared, ticket: Value, floor: u64) -> Result<Vec<u8>> {
        let parent = self.image.pin.manifest()?;
        let revision = parent
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Revision exhausted"))?;
        let seed = &s.client.signing;
        let key = public_key(seed);
        p.slot.check(
            &key,
            &ticket,
            &ticket,
            s.client.request_time(s.seconds)?,
            self.image.pin.hash(),
            revision,
        )?;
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
            self.session(client, content, read, seconds, size)?,
            local,
            None,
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
        let sync = self
            .session(client, content, read, seconds, size)
            .and_then(|s| self.run_sync(s, local, Some(&mut ack)));
        Poll { sync, ack }
    }
    fn session<'s>(
        &self,
        client: &'s Client<'s>,
        content: &Digest,
        read: &'s Digest,
        seconds: u64,
        size: u64,
    ) -> Result<Session<'s>> {
        let manifest = self.image.pin.manifest()?;
        let [_, generation, group, epoch, _, _] = tuple(&manifest.scope)?;
        let group = fixed(group)?;
        let epoch = natural(epoch)?;
        if !client.matches_state(group, fixed(generation)?)
            || digest(&public_key(&client.signing)) != self.image.pin.stored.local
            || !(1..=128).contains(&size)
        {
            return Err(invalid("Invalid replica session"));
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
    fn run_sync(
        &mut self,
        s: Session<'_>,
        local: &Workspace,
        mut ack: Option<&mut Option<AckResult>>,
    ) -> Result<Progress> {
        let client = s.client;
        let seconds = s.seconds;
        loop {
            if self.anchor.is_none() || self.pins.read()? != self.anchor {
                return Err(invalid("Stale writer"));
            }
            self.import_pending()?;
            let awaiting = self.image.receipt.is_none();
            if awaiting && let Some(raw) = &self.image.attempt {
                match s.post(self.db, "commit", raw.clone())? {
                    Reply::Wait(t) => return Ok(Progress::Wait(t)),
                    Reply::Conflict => {}
                    Reply::Data(value) => self.record_receipt(&value)?,
                }
            }
            let received = self.receive(&s);
            if awaiting && self.image.receipt.is_some() && self.anchor.is_some() {
                self.save()?;
            }
            if let Some(progress) = received? {
                return Ok(progress);
            }
            if self.image.attempt.take().is_some() {
                self.image.queue[0].expires = 0;
                self.save()?;
            }
            self.import_pending()?;
            if let Some(outcome) = ack.take() {
                *outcome = Some(self.acknowledge(&s));
                if self.anchor.is_none() || self.pins.read()? != self.anchor {
                    return Err(invalid("Stale writer"));
                }
            }
            let Some(intent) = self.image.queue.front() else {
                return Ok(Progress::Current);
            };
            let mut ops = vec![];
            let now = client.request_time(seconds)?;
            let view = if intent.clear {
                let pending = self
                    .image
                    .queue
                    .iter()
                    .skip(1)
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
            let clock = self.state().high_water().advance(
                None,
                now.saturating_mul(1000),
                self.image.pin.stored.local,
            )?;
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                let current = self.state().winning().get(&op.key);
                let raw = current.and_then(|e| e.operation.body.as_deref());
                if let Some(view) = &view {
                    if !view.is_archived(&op.key.id) || raw.is_none() || before.as_deref() != raw {
                        continue;
                    }
                }
                if op.verb == Verb::Delete && raw.is_none() {
                    continue;
                }
                if op.verb == Verb::Put && records::entity(&op.key.kind) && raw.is_none() {
                    continue;
                }
                let verb = if op.verb == Verb::Create && current.is_some() && raw.is_none() {
                    Verb::Restore
                } else {
                    op.verb
                };
                let edit = records::Edit::between(op.key.clone(), before.clone(), op.body.clone())?;
                let updated = edit.operation(verb, clock, raw)?;
                ops.extend(records::expand(&updated, raw)?);
            }
            if ops.is_empty() {
                self.image.queue.pop_front();
                self.save()?;
                continue;
            }
            if intent.expires <= now {
                self.image.queue[0].expires =
                    self.expiry(now, &self.image.pin.manifest()?.scope, intent.id)?;
            }
            let p = self.prepare(&s, ops, clock)?;
            let signed = p.slot.sign(&client.signing)?;
            let reply = match s.post(self.db, "slot", encode(&signed))? {
                Reply::Wait(t) => return Ok(Progress::Wait(t)),
                Reply::Conflict => return Err(invalid("Writer sequence rejected")),
                Reply::Data(v) => v,
            };
            let [ticket, parent, floor] = tuple(&reply)?;
            if tuple::<6>(ticket)?[0] != signed {
                return Err(invalid("Mismatched reservation"));
            }
            if hash_value("manifest", parent) != self.image.pin.hash() {
                if let Some(progress) = self.receive(&s)? {
                    return Ok(progress);
                }
                let ids = list(&p.reads)?
                    .iter()
                    .map(|v| fixed(&tuple::<3>(v)?[0]))
                    .collect::<Result<Vec<_>>>()?;
                if self.read_set(ids.into_iter())? != p.reads
                    || self.image.queue[0].clear
                    || hash_value("manifest", parent) != self.image.pin.hash()
                {
                    if let Reply::Wait(t) = s.post(self.db, "release", encode(ticket))? {
                        return Ok(Progress::Wait(t));
                    }
                    continue;
                }
            }
            if natural(&tuple::<6>(ticket)?[3])? <= client.request_time(seconds)? {
                continue;
            }
            self.image.attempt = Some(self.sign(&s, p, ticket.clone(), number(floor)?)?);
            self.save()?;
        }
    }
}
