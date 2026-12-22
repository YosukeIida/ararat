use super::super::{
    catchup::continuity::{Candidate, deletion_digest},
    crypto::Epoch,
    membership::Proposal,
    pairing::PairingPin,
    roster::Roster,
};
use super::receive::{Pages, parse_entry};
use super::*;
use crate::storage::Store;

fn scope(epoch: &Epoch) -> Value {
    array([
        uint(2),
        bytes(epoch.generation()),
        bytes(epoch.group()),
        uint(epoch.epoch()),
        uint(epoch.revision()),
        bytes(epoch.roster_tip()),
    ])
}

fn fetch(
    client: &Client<'_>,
    epoch: u64,
    read: &Digest,
    route: &str,
    body: Value,
) -> Result<Value> {
    let response = client.state_request(epoch, read, client.time()?, route, encode(&body))?;
    if response.status != 200 {
        return Err(super::super::Error::http(response.status));
    }
    decode(&response.body, 2 * LOG_LIMIT)
}

impl Replica<'_> {
    pub(super) fn pairing_floor(&self, boundary: &Value) -> Result<u64> {
        let floor = natural(&tuple::<2>(boundary)?[0])?;
        if floor > self.image.ack_limit {
            return Err(invalid("Collection passed pending operations"));
        }
        self.image.pin.clone().collect(boundary)?;
        Ok(floor)
    }

    pub fn pairing_pin(
        &self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
    ) -> Result<(PairingPin, std::ops::RangeInclusive<u64>)> {
        let device = digest(&crypto::public_key(&client.signing));
        self.check_sponsor(epoch, device)?;
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let ack = fetch(client, epoch.epoch(), &read, "ack", Value::Null)?;
        let floor = self.pairing_floor(&tuple::<2>(&ack)?[1])?;
        let pin = &self.image.pin;
        let revision = pin.manifest()?.revision;
        let mut through = revision;
        let mut deleted = BTreeMap::new();
        for (&id, (desc, rev)) in pin.deletions() {
            if *rev > floor {
                through = through.min(rev - 1);
                deleted.insert(id, (desc.clone(), *rev));
            }
        }
        let anchor = PairingPin {
            revision,
            manifest: pin.hash(),
            floor,
            deletions: deletion_digest(&deleted),
        };
        Ok((anchor, floor..=through))
    }

    pub(super) fn check_sponsor(&self, epoch: &Epoch, device: Device) -> Result<()> {
        let pin = &self.image.pin;
        let parent = pin.manifest()?;
        if self.anchor.is_none()
            || self.pins.read()? != self.anchor
            || parent.scope != scope(epoch)
            || pin.stored.local != device
        {
            return Err(invalid("Pairing requires the current verified roster"));
        }
        Ok(())
    }

    pub fn admit_device(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        operator: &Device,
        proposal: &Proposal,
        floors: std::ops::RangeInclusive<u64>,
        may_have_joined: &mut bool,
    ) -> Result<()> {
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let signer = digest(&crypto::public_key(&client.signing));
        let tip = digest(&proposal.roster);
        let mut rejected = None;
        for attempt in 0..2 {
            let seconds = client.time()?;
            if self.sync(
                client,
                content,
                &read,
                seconds,
                128,
                &self.local_workspace()?,
            )? != Progress::Current
            {
                return Err(invalid("Sync must finish before adding another Mac"));
            }
            self.check_sponsor(epoch, signer)?;
            let hash = self.image.pin.hash();
            if let Some((previous, error)) = rejected.take()
                && previous == hash
            {
                return Err(error);
            }
            let parent = self.image.pin.manifest()?;
            let signed = Manifest {
                scope: array([
                    uint(2),
                    bytes(epoch.generation()),
                    bytes(epoch.group()),
                    uint(epoch.epoch()),
                    uint(epoch.revision() + 1),
                    bytes(tip),
                ]),
                revision: parent.revision
                    .checked_add(1)
                    .ok_or_else(|| invalid("Revision exhausted"))?,
                positions: parent.positions,
                root: parent.root,
                transition: tip,
                parent: Some(hash),
                signer,
            }
            .sign(&client.signing)?;
            let ack = fetch(client, epoch.epoch(), &read, "ack", Value::Null)?;
            let boundary = &tuple::<2>(&ack)?[1];
            if !floors.contains(&natural(&tuple::<2>(boundary)?[0])?) || self.pairing_floor(boundary).is_err() {
                return Err(invalid("Sync changed while pairing. Create a new invitation and try again."));
            }
            let result = client.submit_admission(proposal, signed, client.time()?);
            *may_have_joined = !matches!(&result,
                Err(error) if matches!(error.1, crate::storage::StoreFailure::Http(400..=499 | 507, _))
            );
            let bootstrap = client.replica_bootstrap(client.time()?, operator)?;
            if bootstrap.revisions.get(epoch.revision() as usize) != Some(&proposal.roster) {
                if attempt == 0
                    && bootstrap.tip == epoch.roster_tip()
                    && let Err(error) = &result
                    && matches!(
                        error.0.as_str(),
                        "Relay returned HTTP 400" | "Relay returned HTTP 409"
                    )
                {
                    rejected = Some((hash, result.unwrap_err()));
                    continue;
                }
                result?;
                return Err(invalid("Admission differs from the verified roster"));
            }
            *may_have_joined = true;
            let roster = Roster::verify(
                &bootstrap.revisions,
                epoch.group(),
                epoch.generation(),
                epoch.roster().genesis_key,
            )?;
            if self.sync(
                client,
                content,
                &read,
                client.time()?,
                128,
                &self.local_workspace()?,
            )? != Progress::NewBase
                || !self.follow_admission(client, &roster, content, &read, seconds)?
            {
                return Err(invalid("Admission did not extend the current state"));
            }
            return Ok(());
        }
        Err(invalid("Membership changed during pairing"))
    }

    pub fn admission_pending(&self) -> bool {
        self.admission.is_some()
    }

    pub fn follow_admission(
        &mut self,
        client: &Client<'_>,
        roster: &Roster,
        content: &Digest,
        read: &Digest,
        seconds: u64,
    ) -> Result<bool> {
        let parent = self.image.pin.manifest()?;
        let [_, _, _, epoch, revision, _] = tuple(&parent.scope)?;
        let epoch = natural(epoch)?;
        if roster.revisions.len() as u64 <= natural(revision)? || roster.tip().epoch != epoch {
            return Ok(false);
        }
        let Some(signed) = self.admission.take() else {
            return Ok(false);
        };
        Ok(self
            .change_roster(roster, &signed, None, client, content, read, seconds)?
            .is_none())
    }
}

impl<'a> Creator<'a> {
    pub fn join(
        store: &Store,
        client: &'a Client<'a>,
        epoch: &Epoch,
        content: &Digest,
    ) -> Result<Self> {
        let local = digest(&crypto::public_key(&client.signing));
        let (target, anchor) = store.sync_paired_pin(local)?;
        let start = anchor.revision;
        let roster = epoch.roster();
        let old = roster.revision(target.revision)?;
        if target.group != epoch.group()
            || target.genesis != roster.genesis_key
            || target.epoch != epoch.epoch()
            || old.hash != target.hash
            || old.epoch != target.epoch
            || target.revision.checked_add(1) != roster.admission_revision(&local)
            || !roster.tip().members.contains_key(&local)
            || !client.matches_state(epoch.group(), epoch.generation())
        {
            return Err(invalid("Pairing anchor does not match the admitted device"));
        }
        let read = crypto::epoch_key(content, target.group, target.epoch, "relay");
        let get = |route: &str, body| fetch(client, target.epoch, &read, route, body);
        let ack = get("ack", Value::Null)?;
        let [floor, boundary] = tuple(&tuple::<2>(&ack)?[1])?;
        let floor = natural(floor)?;
        if floor < anchor.floor {
            return Err(invalid("Collection floor below pairing anchor"));
        }
        if start < floor {
            return Err(invalid("Pairing anchor below collection floor"));
        }
        let signed = if start == floor {
            boundary.clone()
        } else {
            let reply = get(
                "page",
                array([uint(start - 1), uint(1), Value::Bool(false)]),
            )?;
            let [proof] = tuple(&tuple::<6>(&reply)?[1])?;
            let [index, raw] = tuple(proof)?;
            if natural(index)? != start {
                return Err(invalid("Missing pairing proof"));
            }
            tuple::<2>(&decode(binary(raw)?, LOG_LIMIT)?)?[1].clone()
        };
        let directory = Directory {
            base: epoch.base(),
            entries: vec![],
        };
        let members = old
            .members
            .iter()
            .map(|(id, m)| {
                let admission = roster
                    .admission_hash(id)
                    .ok_or_else(|| invalid("Unknown state writer"))?;
                Ok((m.sign, admission[..16].try_into().unwrap()))
            })
            .collect::<Result<Vec<_>>>()?;
        let sponsor = roster.revision(target.revision + 1)?.author;
        let mut pin = StatePin::from_trusted(&encode(&signed), members, &directory, sponsor)?;
        let manifest = pin.manifest()?;
        if pin.hash() != anchor.manifest
            || manifest.revision != start
            || manifest.scope
                != array([
                    uint(2),
                    bytes(epoch.generation()),
                    bytes(target.group),
                    uint(target.epoch),
                    uint(target.revision),
                    bytes(target.hash),
                ])
        {
            return Err(invalid("Sponsor pin mismatch"));
        }
        pin.stored.local = local;
        pin.own.clear();
        pin.floor = floor;
        let mut pages = Pages {
            cursor: Some(array([
                bytes(directory.base),
                uint(start),
                uint(0),
                bytes([0; 32]),
            ])),
            ..Default::default()
        };
        let head = loop {
            let page = get(
                "page",
                array([pages.cursor.clone().unwrap(), uint(128), Value::Bool(false)]),
            )?;
            if pages.append(start, &page, 128)? {
                break tuple::<6>(&page)?[0].clone();
            }
        };
        let mut map = Map {
            items: BTreeMap::new(),
            bitmap: vec![],
        };
        let mut deleted = BTreeMap::new();
        for (&id, (rev, raw)) in &pages.rows {
            let value = decode(raw, LOG_LIMIT)?;
            let [descriptor, _] = tuple(&value)?;
            if fields(descriptor)?.3 {
                if *rev > anchor.floor && *rev <= start {
                    if *rev <= floor {
                        return Err(invalid("Invalid pinned deletion evidence"));
                    }
                    deleted.insert(id, (descriptor.clone(), *rev));
                }
            } else {
                map.items.insert(id, descriptor.clone());
            }
        }
        let mut overwritten = BTreeMap::new();
        for raw in pages.proofs.iter().rev() {
            let proof = decode(raw, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            if tuple::<2>(event)?[0].as_text() == Some("membership") {
                continue;
            }
            let author = fixed(&tuple::<7>(&tuple::<2>(signed)?[0])?[6])?;
            let key = roster
                .tip()
                .members
                .get(&author)
                .ok_or_else(|| invalid("Unknown author"))?
                .sign;
            let batch = Batch::from_signed(&key, &encode(event))?;
            super::super::catchup::continuity::restore_batch(
                &mut map,
                &batch,
                Some(&mut overwritten),
            )?;
        }
        if !overwritten.is_empty() && deletion_digest(&deleted) != anchor.deletions {
            restore_deletions(
                &get,
                roster,
                target.epoch,
                floor,
                start,
                overwritten,
                &mut deleted,
            )?;
        }
        pin.stored.deletion_hash = anchor.deletions;
        let pin = pin.with_deletions(deleted)?;
        let mut current = verify(
            &pin,
            &directory,
            Source::Pinned(map),
            &[],
            HeadCut {
                revision: start,
                hash: pin.hash(),
                floor,
            },
        )
        .map_err(|_| invalid("Sponsor root mismatch"))?;
        let mut from = 0;
        while current.pin.manifest()?.scope != scope(epoch) {
            let (i, parent, _) = pages.boundary(&current.pin.manifest()?.scope, start, from)?;
            let prefix = verify(
                &current.pin,
                &directory,
                Source::Cached(&current.cache),
                &pages.proofs[from..i],
                HeadCut {
                    revision: start + i as u64,
                    hash: parent.map_or_else(|| current.pin.hash(), |p| hash_value("manifest", &p)),
                    floor,
                },
            )
            .map_err(|_| invalid("Invalid pairing prefix"))?;
            let proof = decode(&pages.proofs[i], LOG_LIMIT)?;
            current = prefix
                .change_roster(roster, &encode(&tuple::<2>(&proof)?[1]), None)
                .map_err(|_| invalid("Invalid pairing admission"))?;
            from = i + 1;
        }
        let candidate = verify(
            &current.pin,
            &directory,
            Source::Cached(&current.cache),
            &pages.proofs[from..],
            HeadCut {
                revision: pages.head,
                hash: hash_value("manifest", &head),
                floor,
            },
        )
        .map_err(|_| invalid("Invalid pairing suffix"))?;
        let keys = ItemKeys::new(content, target.group, target.epoch);
        let state = joined_state(&candidate, roster, &keys, pages, anchor.floor)?;
        Ok(Self {
            map: candidate.map().clone(),
            pin: candidate.pin,
            directory,
            state,
            group: target.group,
            client,
        })
    }
}

fn restore_deletions(
    get: &impl Fn(&str, Value) -> Result<Value>,
    roster: &Roster,
    epoch: u64,
    mut after: u64,
    start: u64,
    mut missing: BTreeMap<Digest, Value>,
    deleted: &mut super::super::catchup::continuity::Deletions,
) -> Result<()> {
    while after < start && !missing.is_empty() {
        let page = get(
            "page",
            array([
                uint(after),
                uint((start - after).min(128)),
                Value::Bool(false),
            ]),
        )?;
        let proofs = list(&tuple::<6>(&page)?[1])?;
        if proofs.is_empty() {
            return Err(invalid("Missing deletion proof"));
        }
        for proof in proofs {
            let [index, raw] = tuple(proof)?;
            if after >= start || natural(index)? != after + 1 {
                return Err(invalid("Invalid deletion revision"));
            }
            after += 1;
            let proof = decode(binary(raw)?, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            if tuple::<2>(event)?[0].as_text() == Some("membership") {
                continue;
            }
            let author = fixed(&tuple::<7>(&tuple::<2>(signed)?[0])?[6])?;
            let key = roster.row_member(epoch, author)?.0;
            let batch = Batch::from_signed(&key, &encode(event))?;
            let manifest = Manifest::from_signed(&key, &encode(signed))?;
            manifest.verify_proof(&key, &batch, &proof)?;
            if manifest.revision != after {
                return Err(invalid("Invalid deletion revision"));
            }
            for write in list(&batch.writes)? {
                let [id, desc] = tuple(write)?;
                let id = fixed(id)?;
                if missing.get(&id) == Some(desc) {
                    deleted.insert(id, (desc.clone(), after));
                    missing.remove(&id);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn joined_state(
    candidate: &Candidate,
    roster: &Roster,
    keys: &ItemKeys,
    pages: Pages,
    floor: u64,
) -> Result<State> {
    let pin = &candidate.pin;
    let manifest = pin.manifest()?;
    let epoch = natural(&tuple::<6>(&manifest.scope)?[3])?;
    let row_member = |id| pin.member(id).or_else(|_| roster.row_member(epoch, id));
    let mut state = State::default();
    state.rotate_verified(&manifest)?;
    let mut clocks = BTreeSet::new();
    let mut remaining = pin.deletions().clone();
    for (id, (rev, raw)) in pages.rows {
        let value = decode(&raw, LOG_LIMIT)?;
        let [desc, row] = tuple(&value)?;
        let (generation, version, _, deleted) = fields(desc)?;
        if deleted && rev <= floor {
            continue;
        }
        let aad = &tuple::<3>(&tuple::<2>(row)?[0])?[0];
        let [_, _, _, author, operation, ..] = tuple::<9>(aad)?;
        let author = fixed(author)?;
        let header = ItemHeader {
            author,
            operation: fixed(operation)?,
            id,
            generation,
            version,
            deleted,
        };
        if header.descriptor(row) != *desc
            || if deleted {
                remaining.remove(&id) != Some((desc.clone(), rev))
            } else {
                candidate.map().items.get(&id) != Some(desc)
            }
        {
            return Err(invalid("Invalid admitted row"));
        }
        let plain = keys.open(&row_member(author)?.0, &header, row)?;
        let [kind, name, body] = tuple(&plain)?;
        let (kind, name) = (string(kind)?, string(name)?);
        let mut entries = vec![];
        if deleted {
            for dot in list(&tuple::<2>(body)?[1])? {
                let [epoch, device, seq] = tuple(dot)?;
                let device = fixed(device)?;
                entries.push(merge::Entry {
                    dot: merge::Dot {
                        epoch: natural(epoch)?,
                        device,
                        incarnation: row_member(device)?.1,
                        seq: natural(seq)?,
                    },
                    clock: Clock {
                        device,
                        ..Clock::default()
                    },
                    generation: None,
                    dependencies: BTreeMap::new(),
                    operation: Operation {
                        key: Key::v1(kind, name),
                        verb: Verb::Delete,
                        body: None,
                    },
                });
            }
        } else {
            for entry in list(body)? {
                entries.push(parse_entry(entry)?);
            }
        }
        if entries.is_empty() {
            return Err(invalid("Empty admitted item"));
        }
        for e in &entries {
            state.high_water = state.high_water.max(e.clock);
            clocks.insert(e.clock);
        }
        state.replace_verified(entries, kind, name)?;
    }
    if !remaining.is_empty() {
        return Err(invalid("Missing admitted deletions"));
    }
    state.finish_verified(&State::default(), &BTreeSet::new())?;
    state.check_current(&State::default(), &clocks)?;
    Ok(state)
}
