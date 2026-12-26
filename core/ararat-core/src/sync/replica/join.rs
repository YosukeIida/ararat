#[path = "recovery.rs"]
mod recovery;
pub use recovery::RecoveryCandidate;
use super::super::{
    catchup::continuity::{Candidate, Deletions, deletion_digest},
    crypto::Epoch,
    membership::{AdmissionTarget, EpochSecrets, Proposal},
    pairing::PairingPin,
    roster::Roster,
};
use super::receive::{Pages, parse_entry};
use super::*;
use crate::storage::{Store, StoreError, StoreFailure};

pub(super) fn scope(epoch: &Epoch) -> Value {
    array([
        uint(2),
        bytes(epoch.generation()),
        bytes(epoch.group()),
        uint(epoch.epoch()),
        uint(epoch.revision()),
        bytes(epoch.roster_tip()),
    ])
}

pub(super) fn start_page(get: impl FnOnce(Value) -> Result<Value>) -> Result<Value> {
    get(array([text("start")])).map_err(|e| {
        if e == StoreError::http(400) { invalid("Invalid stored group state") } else { e }
    })
}

pub(super) fn start_fields<'a>(response: &'a Value, epoch: &Epoch) -> Result<(&'a Value, &'a Value, Vec<u8>)> {
    let [head, boundary, base, bitmap] = tuple(response)?;
    if fixed::<32>(base)? != epoch.base() {
        return Err(StoreError::http(409));
    }
    Ok((head, boundary, binary(bitmap)?.to_vec()))
}

pub(super) fn fetch(
    client: &Client<'_>,
    epoch: u64,
    read: &Digest,
    route: &str,
    body: Value,
) -> Result<Value> {
    let response = client.state_request(epoch, read, client.time()?, route, encode(&body))?;
    if response.status == 429 {
        return Err(StoreError::http_retry(429, response.busy_delay()));
    }
    if response.status != 200 {
        return Err(super::super::Error::http(response.status));
    }
    decode(&response.body, 2 * LOG_LIMIT)
}

fn pairing_deletions(
    directory: &Directory,
    bitmap: &[u8],
    overlay: &Deletions,
    floor: u64,
    revision: u64,
) -> Result<(Digest, u64)> {
    let mut deleted = Deletions::new();
    for (&id, (desc, rev)) in overlay {
        if *rev > floor {
            deleted.insert(id, (desc.clone(), *rev));
        }
    }
    for (i, (id, desc, rev)) in directory.entries.iter().enumerate() {
        let Some(rev) = rev else { continue };
        if *rev > floor && bitmap[i / 8] & (128 >> (i % 8)) == 0 {
            if deleted.insert(*id, (desc.clone(), *rev)).is_some() {
                return Err(invalid("Duplicate pinned deletion"));
            }
        }
    }
    let through = deleted
        .values()
        .fold(revision, |end, (_, rev)| end.min(rev - 1));
    Ok((deletion_digest(&deleted), through))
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
        let (deletions, through) = pairing_deletions(
            &self.image.directory,
            &self.image.map.bitmap,
            pin.deletions(),
            floor,
            revision,
        )?;
        let anchor = PairingPin {
            revision,
            manifest: pin.hash(),
            floor,
            deletions,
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
            let signed = membership_head(parent, hash, epoch, tip, &client.signing)?;
            let ack = fetch(client, epoch.epoch(), &read, "ack", Value::Null)?;
            let boundary = &tuple::<2>(&ack)?[1];
            if !floors.contains(&natural(&tuple::<2>(boundary)?[0])?)
                || self.pairing_floor(boundary).is_err()
            {
                return Err(invalid(
                    "Sync changed while pairing. Create a new invitation and try again.",
                ));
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
        if roster.revisions.len() as u64 <= natural(revision)? && self.membership_staged()? {
            return Err(StoreError::network());
        }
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

#[derive(Default)]
pub struct JoinDownload {
    identity: Option<(Group, u64, Digest, Device, Option<PairingPin>)>,
    roster: Option<Digest>,
    base: base::Download,
    rotations: BTreeMap<Digest, base::Download>,
    pages: Pages,
    head: Option<Value>,
    tail: Vec<Vec<u8>>,
    start: Option<Value>,
    signed: Option<Value>,
    restored: DeletionRead,
}

impl JoinDownload {
    pub fn restart_pages(&mut self) {
        self.pages = Pages::default();
        self.head = None;
        self.tail.clear();
        self.start = None;
        self.signed = None;
        self.restored = DeletionRead::default();
    }
}

impl<'a> Creator<'a> {
    pub fn join(
        store: &Store,
        client: &'a Client<'a>,
        epoch: &Epoch,
        content: &Digest,
        download: &mut JoinDownload,
    ) -> Result<Self> {
        download.tail.clear();
        Self::load_join(store, client, epoch, content, download, false)
    }

    pub fn approved_join(
        store: &Store,
        client: &'a Client<'a>,
        epoch: &'a Epoch,
        content: &Digest,
        download: &mut JoinDownload,
    ) -> Result<Self> {
        let mut joined = Self::load_join(store, client, epoch, content, download, true)?;
        let (_, roster) = joined.pairing.as_mut().ok_or_else(StoreError::join_changed)?;
        *roster = Some(epoch.roster());
        Ok(joined)
    }

    fn load_join(
        store: &Store,
        client: &'a Client<'a>,
        epoch: &Epoch,
        content: &Digest,
        download: &mut JoinDownload,
        installing: bool,
    ) -> Result<Self> {
        for retry in 0..3 {
            match Self::read_join(store, client, epoch, content, download, installing) {
                Ok(joined) => return Ok(joined),
                Err(e) if e.1 == StoreFailure::JoinChanged || installing && e == StoreError::http(409) => {
                    download.restart_pages();
                    return Err(StoreError::join_changed());
                }
                Err(e) if e == StoreError::http(409) && retry < 2 => download.restart_pages(),
                Err(e)
                    if matches!(
                        e.1,
                        StoreFailure::Http(429, _)
                            | StoreFailure::TemporaryNetwork
                            | StoreFailure::JoinPending
                    ) =>
                {
                    if !installing && download.head.is_none() && e.1 != StoreFailure::JoinPending {
                        download.start = None;
                        download.signed = None;
                    }
                    return Err(e);
                }
                Err(e) => {
                    *download = JoinDownload::default();
                    if e == StoreError::http(401) {
                        return Err(StoreError("The group key may have changed during pairing. Keep this Mac’s credentials.".into(), StoreFailure::GroupKeyChanged));
                    }
                    return Err(e);
                }
            }
        }
        unreachable!()
    }

    fn read_join(
        store: &Store,
        client: &'a Client<'a>,
        epoch: &Epoch,
        content: &Digest,
        download: &mut JoinDownload,
        installing: bool,
    ) -> Result<Self> {
        let local = digest(&crypto::public_key(&client.signing));
        let (target, anchor) = store.sync_paired_pin(local)?;
        if store.replica_active() {
            store.with_replica_connection(|db, pins| {
                let prior = creator::retired(db, pins)?.ok_or_else(|| invalid("Missing retired writer"))?;
                if pins.read()?.is_none() { prior.check_previous_group(epoch.roster())?; }
                prior.check_rejoin(target.group, anchor.revision, anchor.manifest, local)
            })?;
        }
        let roster = epoch.roster();
        let old = roster.revision(target.revision)?;
        if target.group != epoch.group()
            || target.genesis != roster.genesis_key
            || target.epoch > epoch.epoch()
            || old.hash != target.hash
            || old.epoch != target.epoch
            || target.revision.checked_add(1) != roster.admission_revision(&local)
            || !roster.tip().members.contains_key(&local)
            || !client.matches_state(epoch.group(), epoch.generation())
        {
            return Err(invalid("Pairing anchor does not match the admitted device"));
        }
        Self::read_current(client, epoch, content, download, target, Some(anchor), installing, None)
    }

    pub(super) fn read_current(
        client: &'a Client<'a>,
        epoch: &Epoch,
        content: &Digest,
        download: &mut JoinDownload,
        target: AdmissionTarget,
        anchor: Option<PairingPin>,
        installing: bool,
        admitted: Option<&Value>,
    ) -> Result<Self> {
        let local = digest(&crypto::public_key(&client.signing));
        let roster = epoch.roster();
        let old = roster.revision(target.revision)?;
        let initial_pair = epoch.epoch() == 1 && anchor.is_some();
        let rotated = epoch.epoch() != target.epoch;
        let read = crypto::epoch_key(content, target.group, epoch.epoch(), "relay");
        let get = |route: &str, body| fetch(client, epoch.epoch(), &read, route, body);
        let identity = (
            target.group,
            epoch.epoch(),
            epoch.base(),
            local,
            anchor,
        );
        if download.identity != Some(identity) {
            *download = JoinDownload {
                identity: Some(identity),
                ..Default::default()
            };
        }
        if download.roster != Some(epoch.roster_tip()) {
            download.restart_pages();
            download.roster = Some(epoch.roster_tip());
        }
        if installing && download.head.is_none() {
            return Err(StoreError::join_changed());
        }
        if download.start.is_none() {
            download.start = Some(if initial_pair {
                get("ack", Value::Null)?
            } else {
                start_page(|body| get("page", body))?
            });
        }
        let response = download.start.as_ref().unwrap();
        let (boundary, snapshot, bitmap) = if initial_pair {
            (tuple::<2>(response)?[1].clone(), None, vec![])
        } else {
            let (head, boundary, bitmap) = start_fields(response, epoch).inspect_err(|_| {
                download.base = base::Download::default();
            })?;
            (boundary.clone(), Some(head.clone()), bitmap)
        };
        let [floor, boundary] = tuple(&boundary)?;
        let floor = natural(floor)?;
        let (start, pinned_floor) = if let Some(pin) = anchor {
            (pin.revision, pin.floor)
        } else {
            let signed = snapshot.as_ref().ok_or_else(|| invalid("Missing recovery head"))?;
            let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
            if fields[0] != scope(epoch) {
                return Err(StoreError::join_changed());
            }
            let start = if let Some(entry) = admitted {
                let admission = tuple::<7>(&tuple::<2>(entry)?[0])?;
                let revision = natural(&admission[1])?;
                if fields[1] == admission[1] && entry != signed {
                    return Err(invalid("Conflicting recovery admission"));
                }
                if admission[0] == fields[0] && revision >= floor { entry } else { signed }
            } else { signed };
            download.signed = Some(start.clone());
            (natural(&tuple::<7>(&tuple::<2>(start)?[0])?[1])?, floor)
        };
        if floor < pinned_floor {
            return Err(invalid("Collection floor below pairing anchor"));
        }
        if start < floor {
            return Err(invalid("Pairing anchor below collection floor"));
        }
        let signed = if let Some(value) = &download.signed {
            value.clone()
        } else if start == floor {
            boundary.clone()
        } else {
            let reply = get(
                "page",
                array([uint(start - 1), uint(1), Value::Bool(false)]),
            )?;
            let [proof] = tuple(&tuple::<6>(&reply)?[1]).map_err(|_| StoreError::http(409))?;
            let [index, raw] = tuple(proof)?;
            if natural(index)? != start {
                return Err(StoreError::http(409));
            }
            tuple::<2>(&decode(binary(raw)?, LOG_LIMIT)?)?[1].clone()
        };
        download.signed = Some(signed.clone());
        if !rotated && target.epoch != 1 {
            if let Err(error) = download
                .base
                .fetch(epoch.base(), &bitmap, |body| get("base", body))
            {
                if error == StoreError::http(409) {
                    download.base = base::Download::default();
                }
                return Err(error);
            }
        }
        if download.head.is_none() {
            download.head = Some(download_pages(
                &mut download.pages,
                epoch.base(),
                start,
                |body| get("page", body),
            )?);
        }
        let pages = &download.pages;
        let head = download.head.as_ref().unwrap();
        let head_scope = &tuple::<7>(&tuple::<2>(head)?[0])?[0];
        if !installing && natural(&tuple::<6>(head_scope)?[4])? > epoch.revision() {
            for raw in &pages.proofs {
                let proof = decode(raw, LOG_LIMIT)?;
                let [event, signed] = tuple(&proof)?;
                let [tag, tip] = tuple(event)?;
                if tag.as_text() != Some("membership") { continue; }
                let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
                let next = tuple::<6>(&fields[0])?;
                if epoch.revision().checked_add(1) != Some(natural(&next[4])?) { continue; }
                let signer = fixed::<32>(&fields[6])?;
                let member = roster.tip().members.get(&signer).ok_or_else(|| invalid("Unknown admission signer"))?;
                let manifest = Manifest::from_signed(&member.sign, &encode(signed))?;
                if next[..4] == tuple::<6>(&scope(epoch))?[..4] && next[5] == *tip && manifest.transition == fixed(tip)? {
                    return Err(StoreError::join_changed());
                }
                return Err(invalid("Invalid pairing admission"));
            }
        }
        let latest = if installing {
            Some(check_tail(pages.head, &mut download.tail, |body| {
                get("page", body)
            })?)
        } else {
            None
        };
        let (directory, state) = if rotated || target.epoch == 1 {
            (
                Directory {
                    base: old.base,
                    entries: vec![],
                },
                State::default(),
            )
        } else {
            download
                .base
                .open(epoch.base(), target.group, target.epoch, content)?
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
        let sponsor = if anchor.is_some() {
            roster.revision(target.revision + 1)?.author
        } else {
            fixed(&tuple::<7>(&tuple::<2>(&signed)?[0])?[6])?
        };
        let mut pin = StatePin::from_trusted(&encode(&signed), members, &directory, sponsor)?;
        let manifest = pin.manifest()?;
        if anchor.is_some_and(|pinning| pin.hash() != pinning.manifest)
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
        if anchor.is_none() {
            let boundary = &tuple::<4>(response)?[1];
            recovery::verify_boundary(epoch, boundary)?;
            pin.collect(boundary)?;
        }
        pin.stored.local = local;
        pin.own.clear();
        pin.floor = floor;
        let first_revision = start;
        let (directory, state, start, skip, through) = if rotated {
            let anchor = anchor.ok_or_else(|| invalid("Missing pairing pin"))?;
            let mut through = start;
            if anchor.deletions != deletion_digest(&Deletions::new()) {
                let read = &mut download.restored;
                read.after = read.after.max(floor);
                pairing_history(
                    &get,
                    roster,
                    target.epoch,
                    start,
                    read,
                    None,
                    Some((floor, old.base, &mut download.base)),
                )?;
                pin.stored.deletion_hash = anchor.deletions;
                pin = pin.with_deletions(read.entries.clone())?;
                for (_, revision) in pin.deletions().values() {
                    through = through.min(revision - 1);
                }
            }
            let mut end = None;
            for (i, raw) in pages.proofs.iter().enumerate() {
                let proof = decode(raw, LOG_LIMIT)?;
                let [event, signed] = tuple(&proof)?;
                if list(event)?.first().and_then(Value::as_text) == Some("rotation")
                    && natural(&tuple::<6>(&tuple::<7>(&tuple::<2>(signed)?[0])?[0])?[3])?
                        == epoch.epoch()
                {
                    end = Some(i + 1);
                    break;
                }
            }
            let end = end.ok_or_else(|| invalid("Missing pairing rotation"))?;
            let checked = Replica::check_rotations(
                &pin,
                &directory,
                None,
                None,
                epoch,
                content,
                floor,
                &pages.proofs[..end],
                &mut download.rotations,
                |body| get("base", body),
            )
            .map_err(|e| match e {
                VerifyError::InvalidProof(e) | VerifyError::InvalidMembership(e) => e,
                _ => invalid("Invalid pairing rotation"),
            })?;
            pin = checked.candidate.pin;
            (
                checked.directory,
                checked.state,
                pin.manifest()?.revision,
                end,
                through,
            )
        } else {
            (directory, state, start, 0, start)
        };
        let proofs = &pages.proofs[skip..];
        let at = if let Some(snapshot) = snapshot {
            let revision = natural(&tuple::<7>(&tuple::<2>(&snapshot)?[0])?[1])?;
            let offset = revision
                .checked_sub(start)
                .ok_or_else(|| invalid("Start before pairing pin"))?
                as usize;
            let signed = if offset == 0 {
                decode(&pin.stored.signed, LOG_LIMIT)?
            } else {
                let raw = proofs
                    .get(offset - 1)
                    .ok_or_else(|| StoreError::http(409))?;
                tuple::<2>(&decode(raw, LOG_LIMIT)?)?[1].clone()
            };
            if signed != snapshot {
                return Err(invalid("Start head does not match verified chain"));
            }
            offset
        } else {
            0
        };
        if bitmap.len() != directory.entries.len().div_ceil(8) {
            return Err(invalid("Invalid pairing bitmap"));
        }
        let mut map = Map {
            items: BTreeMap::new(),
            bitmap: bitmap.clone(),
        };
        for (i, (id, desc, rev)) in directory.entries.iter().enumerate() {
            let bit = 128 >> (i % 8);
            if let Some((written, _)) = pages.rows.get(id) {
                if *written > start + at as u64 {
                    map.bitmap[i / 8] |= bit;
                } else if map.bitmap[i / 8] & bit == 0 {
                    return Err(invalid("Override without base bitmap bit"));
                }
            } else if map.bitmap[i / 8] & bit == 0 {
                if rev.is_none() {
                    map.items.insert(*id, desc.clone());
                }
            }
        }
        let mut deleted = BTreeMap::new();
        for (&id, (rev, raw)) in &pages.rows {
            let value = decode(raw, LOG_LIMIT)?;
            let [descriptor, _] = tuple(&value)?;
            if fields(descriptor)?.3 {
                if *rev > pinned_floor && *rev <= start {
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
        for (i, raw) in proofs.iter().enumerate().rev() {
            if i + 1 == at && map.bitmap != bitmap {
                return Err(invalid("Invalid start bitmap"));
            }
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
        if at == 0 && map.bitmap != bitmap {
            return Err(invalid("Invalid start bitmap"));
        }
        let through = if rotated {
            if !deleted.is_empty() || !overwritten.is_empty() || map.bitmap.iter().any(|b| *b != 0) {
                return Err(invalid("Unexpected overlay at rotation"));
            }
            through
        } else if let Some(anchor) = anchor {
            let evidence_at_pin = |deleted: &Deletions| {
                pairing_deletions(&directory, &map.bitmap, deleted, anchor.floor, start)
            };
            let (mut evidence, mut through) = evidence_at_pin(&deleted)?;
            if !overwritten.is_empty() && evidence != anchor.deletions {
                let read = &mut download.restored;
                read.after = read.after.max(floor);
                overwritten.retain(|id, _| !read.entries.contains_key(id));
                pairing_history(&get, roster, target.epoch, start, read, Some(overwritten), None)?;
                deleted.extend(read.entries.clone());
                (evidence, through) = evidence_at_pin(&deleted)?;
            }
            if evidence != anchor.deletions || floor > through {
                return Err(invalid("Invalid pinned deletion evidence"));
            }
            through
        } else {
            if !overwritten.is_empty() {
                return Err(StoreError::http(409));
            }
            start
        };
        pin.stored.deletion_hash = deletion_digest(&deleted);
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
        let mut from = skip;
        while current.pin.manifest()?.scope != scope(epoch) {
            let (i, parent) = pages.boundary(&current.pin.manifest()?.scope, from)?;
            let prefix = verify(
                &current.pin,
                &directory,
                Source::Cached(&current.cache),
                &pages.proofs[from..i],
                HeadCut {
                    revision: first_revision + i as u64,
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
                hash: hash_value("manifest", head),
                floor,
            },
        )
        .map_err(|_| invalid("Invalid pairing suffix"))?;
        if let Some(latest) = latest {
            let response = get("ack", Value::Null)?;
            let [receipt, boundary] = tuple(&response)?;
            let now = natural(&tuple::<2>(boundary)?[0])?;
            if !receipt.is_null()
                || now > through
                || candidate.pin.clone().collect(boundary).is_err()
                || candidate
                    .pin
                    .deletions()
                    .values()
                    .any(|(_, rev)| *rev > floor && *rev <= now)
            {
                return Err(StoreError::join_changed());
            }
            if download.tail.is_empty() {
                if latest != candidate.pin.hash() {
                    return Err(StoreError::join_changed());
                }
            } else {
                verify(
                    &candidate.pin,
                    &directory,
                    Source::Cached(&candidate.cache),
                    &download.tail,
                    HeadCut {
                        revision: pages.head + download.tail.len() as u64,
                        hash: latest,
                        floor,
                    },
                )
                .map_err(|_| StoreError::join_changed())?;
            }
        }
        let keys = ItemKeys::new(content, target.group, epoch.epoch());
        let state = joined_state(
            &candidate,
            roster,
            &keys,
            pages,
            pinned_floor,
            &directory,
            state,
        )?;
        Ok(Self {
            pairing: anchor.map(|pin| (digest(&encode(&pin.value(target))), None)),
            map: candidate.map().clone(),
            pin: candidate.pin,
            directory,
            state,
            group: target.group,
            client,
        })
    }
}

#[derive(Default)]
struct DeletionRead {
    after: u64,
    entries: Deletions,
}

fn pairing_history(
    get: &impl Fn(&str, Value) -> Result<Value>,
    roster: &Roster,
    epoch: u64,
    start: u64,
    read: &mut DeletionRead,
    mut missing: Option<BTreeMap<Digest, Value>>,
    mut prior: Option<(u64, Digest, &mut base::Download)>,
) -> Result<()> {
    while read.after < start && missing.as_ref().is_none_or(|ids| !ids.is_empty()) {
        let page = get(
            "page",
            array([
                uint(read.after),
                uint((start - read.after).min(128)),
                Value::Bool(false),
            ]),
        )?;
        let proofs = list(&tuple::<6>(&page)?[1])?;
        if proofs.is_empty() {
            return Err(invalid("Missing deletion proof"));
        }
        for proof in proofs {
            let [index, raw] = tuple(proof)?;
            if read.after >= start || natural(index)? != read.after + 1 {
                return Err(invalid("Invalid deletion revision"));
            }
            let proof = decode(binary(raw)?, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            let header = tuple::<7>(&tuple::<2>(signed)?[0])?;
            let source = natural(&tuple::<6>(&header[0])?[3])?;
            if source == epoch
                && list(event)?.first().and_then(Value::as_text) == Some("rotation")
                && let Some((floor, base, download)) = &mut prior
            {
                let index = &tuple::<5>(event)?[3];
                let directory = download.prior_directory(*base, index, |body| get("base", body))?;
                read.entries = directory
                    .entries
                    .into_iter()
                    .filter_map(|(id, desc, rev)| {
                        rev.filter(|r| *r > *floor).map(|r| (id, (desc, r)))
                    })
                    .collect();
            }
            read.after += 1;
            if source < epoch
                || matches!(
                    list(event)?.first().and_then(Value::as_text),
                    Some("membership" | "rotation")
                )
            {
                continue;
            }
            let key = roster.row_member(epoch, fixed(&header[6])?)?.0;
            let batch = Batch::from_signed(&key, &encode(event))?;
            let manifest = Manifest::from_signed(&key, &encode(signed))?;
            manifest.verify_proof(&key, &batch, &proof)?;
            if source != epoch || manifest.revision != read.after {
                return Err(invalid("Invalid deletion revision"));
            }
            for write in list(&batch.writes)? {
                let [id, desc] = tuple(write)?;
                let id = fixed(id)?;
                if let Some(ids) = &mut missing {
                    if ids.get(&id) != Some(desc) {
                        continue;
                    }
                    ids.remove(&id);
                }
                if fields(desc)?.3 {
                    read.entries.insert(id, (desc.clone(), read.after));
                } else {
                    read.entries.remove(&id);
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
    pages: &Pages,
    floor: u64,
    directory: &Directory,
    mut state: State,
) -> Result<State> {
    let pin = &candidate.pin;
    let manifest = pin.manifest()?;
    let epoch = natural(&tuple::<6>(&manifest.scope)?[3])?;
    let row_member = |id| pin.member(id).or_else(|_| roster.row_member(epoch, id));
    state.rotate_verified(&manifest)?;
    let mut clocks = BTreeSet::new();
    let keep = directory
        .entries
        .iter()
        .enumerate()
        .filter(|(i, (_, _, revision))| {
            candidate.map().bitmap[i / 8] & (128 >> (i % 8)) == 0
                && revision.is_none_or(|r| r > pin.floor)
        })
        .map(|(_, e)| e.0)
        .collect::<BTreeSet<_>>();
    state.entries.retain(|key, entries| {
        if !keep.contains(&keys.name(family(key), &key.id)) {
            return false;
        }
        clocks.extend(entries.iter().map(|e| e.clock));
        true
    });
    let mut remaining = pin.deletions().clone();
    for (&id, &(rev, ref raw)) in &pages.rows {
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
        state.insert_verified(entries, kind, name)?;
    }
    if !remaining.is_empty() {
        return Err(invalid("Missing admitted deletions"));
    }
    state.finish_verified(&State::default(), &BTreeSet::new())?;
    state.check_current(&State::default(), &clocks)?;
    Ok(state)
}

pub(super) fn check_tail(
    from: u64,
    proofs: &mut Vec<Vec<u8>>,
    mut get: impl FnMut(Value) -> Result<Value>,
) -> Result<Digest> {
    loop {
        let mut after = from
            .checked_add(proofs.len() as u64)
            .ok_or_else(StoreError::join_changed)?;
        let reply = get(array([uint(after), uint(128), Value::Bool(false)]))?;
        let [head, entries, ..] = tuple::<6>(&reply)?;
        let revision = natural(&tuple::<7>(&tuple::<2>(head)?[0])?[1])?;
        let entries = list(entries)?;
        if entries.len() > 128 || entries.is_empty() && revision != after {
            return Err(StoreError::join_changed());
        }
        for entry in entries {
            let [n, raw] = tuple(entry)?;
            after = after.checked_add(1).ok_or_else(StoreError::join_changed)?;
            if natural(n)? != after || after > revision {
                return Err(StoreError::join_changed());
            }
            proofs.push(binary(raw)?.to_vec());
        }
        if after == revision {
            return Ok(hash_value("manifest", head));
        }
    }
}

pub(super) fn download_pages(
    pages: &mut Pages,
    base: Digest,
    start: u64,
    mut get: impl FnMut(Value) -> Result<Value>,
) -> Result<Value> {
    pages
        .cursor
        .get_or_insert_with(|| array([bytes(base), uint(start), uint(0), bytes([0; 32])]));
    let head = loop {
        let page = get(array([
            pages.cursor.clone().unwrap(),
            uint(128),
            Value::Bool(false),
        ]))?;
        if pages
            .append(start, &page, 128)
            .map_err(|_| StoreError::http(409))?
        {
            break tuple::<6>(&page)?[0].clone();
        }
    };
    Ok(head)
}

fn membership_head(
    parent: Manifest,
    hash: Digest,
    epoch: &Epoch,
    tip: Digest,
    signing: &Digest,
) -> Result<Value> {
    Manifest {
        scope: array([
            uint(2),
            bytes(epoch.generation()),
            bytes(epoch.group()),
            uint(epoch.epoch()),
            uint(epoch.revision() + 1),
            bytes(tip),
        ]),
        revision: parent
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Revision exhausted"))?,
        positions: parent.positions,
        root: parent.root,
        transition: tip,
        parent: Some(hash),
        signer: digest(&crypto::public_key(signing)),
    }
    .sign(signing)
}

struct ReplacementCut {
    pages: Pages,
    candidate: Candidate,
    authorities: crate::sync::catchup::continuity::Authorities,
    prior: Option<Vec<u8>>,
}

impl Replica<'_> {
    pub(super) fn inherit_writer(&mut self, successor: Device) -> Result<()> {
        let roster = self.reset_roster.as_ref().ok_or_else(|| invalid("Verify membership before reset"))?;
        let chain = roster.lineage(self.image.pin.stored.local, successor)
            .ok_or_else(|| invalid("Missing signed replacement"))?;
        for &id in &chain[..chain.len() - 1] {
            let admitted = roster.revision(roster.admission_revision(&id).ok_or_else(|| invalid("Unknown state writer"))?)?;
            self.image.inherited_ack.push(roster.row_member(admitted.epoch, id)?);
        }
        self.image.contact.pending = None;
        Ok(())
    }

    pub(super) fn inherit_receipt(&mut self, pin: &StatePin, row: &Value, replaced: bool) -> Result<()> {
        if replaced {
            self.inherit_writer(pin.stored.local)?;
        }
        if !row.is_null() {
            let highest = &tuple::<3>(row)?[0];
            let position = natural(&tuple::<5>(&tuple::<2>(highest)?[0])?[2])?;
            self.image.ack_limit = self.image.ack_limit.max(position);
            self.check_receipt(pin, row, false)?;
        }
        Ok(())
    }

    pub(super) fn replacement_anchor(&self, pin: &mut StatePin) -> Result<Option<Vec<u8>>> {
        let prior = self.pins.read()?;
        if let Some(raw) = &prior {
            let (_, saved, _): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(raw)?;
            let signed = decode(&saved.signed, LOG_LIMIT)?;
            let revision = natural(&tuple::<7>(&tuple::<2>(&signed)?[0])?[1])?;
            let roster = self.reset_roster.as_ref().ok_or_else(|| invalid("Verify membership before reset"))?;
            if !roster.lineage(self.image.pin.stored.local, pin.stored.local)
                .is_some_and(|chain| chain.contains(&saved.local))
            {
                return Err(invalid("Replacement conflicts with independent pin"));
            }
            if pin.verified_manifest_hash(revision)? != Some(hash_value("manifest", &signed)) {
                return Err(StoreError::replacement_history_not_covered());
            }
            pin.stored.generation = pin.stored.generation.max(saved.generation);
        }
        Ok(prior)
    }

    fn later_writer(&self, roster: &Roster, device: Device) -> Option<Device> {
        let local = self.image.pin.stored.local;
        (local != device && roster.lineage(local, device).is_some()).then_some(device)
    }

    fn replaceable_pin(
        &mut self, client: &Client<'_>, epoch: &Epoch, content: &Digest, old_content: &Digest,
    ) -> Result<(Option<old_copy::CopyReset>, StatePin)> {
        let successor = self.later_writer(epoch.roster(), digest(&crypto::public_key(&client.signing)));
        if let Some(cut) = self.copy_cut(client, epoch, content, successor)? {
            return Ok((Some(cut.review), cut.pin));
        }
        let pin = if epoch.epoch() != natural(&tuple::<6>(&self.image.pin.manifest()?.scope)?[3])? {
            self.rotated_replacement_pin(client, epoch, old_content, content, successor)?
        } else {
            self.replacement_cut(client, epoch, content, successor)?.candidate.pin
        };
        Ok((None, pin))
    }

    fn replacement_cut(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        successor: Option<Device>,
    ) -> Result<ReplacementCut> {
        self.set_reset_roster(epoch.roster())?;
        self.check_replaceable()?;
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let ack = fetch(client, epoch.epoch(), &read, "ack", Value::Null)?;
        let [row, boundary] = tuple(&ack)?;
        let start = self.image.revision()?;
        let mut pages = Pages::default();
        let head = loop {
            let body = array([
                pages.cursor.clone().unwrap_or(uint(start)),
                uint(128),
                Value::Bool(false),
            ]);
            let page = fetch(client, epoch.epoch(), &read, "page", body)?;
            let [head, _, _, cursor, _, _] = tuple(&page)?;
            if super::receive::position(cursor)?.0 != self.image.directory.base {
                return Err(invalid("Replacement requires the current base"));
            }
            if pages.append(start, &page, 128)? {
                break head.clone();
            }
        };
        let (mut candidate, authorities) = crate::sync::catchup::continuity::verify_epoch_with_pin(
            &self.image.pin,
            &self.image.directory,
            Source::Cached(&self.cache),
            &pages.proofs,
            HeadCut {
                revision: pages.head,
                hash: hash_value("manifest", &head),
                floor: self.image.pin.floor,
            },
            Some(epoch.roster()),
            successor,
            |_| Ok(()),
        )
        .map_err(super::transitions::continuity_error)?;
        let pin = &mut candidate.pin;
        if pin.manifest()?.scope != scope(epoch)
            || pin.stored.local != digest(&crypto::public_key(&client.signing))
        {
            return Err(invalid("Replacement does not match the current writer"));
        }
        let prior = self.replacement_anchor(pin)?;
        self.inherit_receipt(pin, row, successor.is_some())?;
        pin.collect(boundary)?;
        if pin.floor > self.image.ack_limit {
            return Err(invalid("Collection passed pending work"));
        }
        Ok(ReplacementCut {
            pages,
            candidate,
            authorities,
            prior,
        })
    }
}

impl Store {
    pub fn replica_pin_present(&self) -> Result<bool> {
        self.with_replica_connection(|db, pins| {
            schema(db)?;
            Ok(pins.read()?.is_some() && !saved_image(db)?.0.restored_copy(db, pins)?)
        })
    }

    pub fn check_replica_writer(
        &self, client: &Client<'_>, epoch: &Epoch, content: &Digest, old_content: &Digest,
    ) -> Result<(Device, Option<CopyReset>)> {
        self.with_replica_connection(|db, pins| {
            let mut replica = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            replica.set_reset_roster(epoch.roster())?;
            replica.ensure_running()?;
            let device = digest(&crypto::public_key(&client.signing));
            if replica.later_writer(epoch.roster(), device).is_some() {
                let (review, _) = replica.replaceable_pin(client, epoch, content, old_content)?;
                if review.is_some_and(|r| r.edits > 0) {
                    return Err(invalid("The copy has unsent edits below the collection boundary"));
                }
                return Ok((device, review));
            }
            let cut = replica.copy_cut(client, epoch, content, None)?;
            Ok((replica.image.pin.stored.local, cut.map(|c| c.review)))
        })
    }

    pub fn follows_copy(&self, roster: &Roster, device: Device) -> Result<bool> {
        self.with_replica_connection(|db, pins| {
            let writer = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            let Some(raw) = pins.read()? else { return Ok(false) };
            let (_, saved, _): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(&raw)?;
            Ok(saved.local == device && roster.tip().members.contains_key(&device)
                && writer.later_writer(roster, device).is_some())
        })
    }

    pub fn submit_replica_replacement(
        &self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        old_content: &Digest,
        proposal: &Proposal,
        signing: &Digest,
        approved: Option<CopyReset>,
    ) -> Result<()> {
        self.with_replica_connection(|db, pins| {
            let mut replica = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            replica.ensure_running()?;
            let (review, pin) = replica.replaceable_pin(client, epoch, content, old_content)?;
            if review != approved {
                return Err(StoreError::stale_reset());
            }
            let head = membership_head(
                pin.manifest()?,
                pin.hash(),
                epoch,
                digest(&proposal.roster),
                signing,
            )?;
            client.submit_admission(proposal, head, client.time()?)
        })
    }

    pub fn install_replica_replacement(
        &self,
        client: &Client<'_>,
        epoch: &Epoch,
        secrets: &EpochSecrets,
        old: Device,
        old_content: &Digest,
        handoff: Vec<u8>,
        approved: Option<CopyReset>,
    ) -> Result<()> {
        self.with_replica_connection(|db, pins| {
            let mut replica = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            let new = digest(&crypto::public_key(&client.signing));
            if epoch.roster().replacement_for(old) != Some(new) {
                return Err(invalid("Missing signed replacement"));
            }
            let local = replica.image.pin.stored.local;
            if local == new && pins.read()? == replica.anchor {
                return replica.set_reset_roster(epoch.roster());
            }
            if epoch.roster().lineage(local, old).is_none() {
                return Err(invalid("Restored writer changed"));
            }
            replica.carry_rotation_notice(epoch, new)?;
            let content = &secrets.content;
            let cut = replica.copy_cut(client, epoch, content, Some(new))?;
            if let Some(cut) = cut {
                let &(scope, hash) = epoch.roster().handoffs.get(&(epoch.epoch(), new))
                    .ok_or_else(|| invalid("Missing replacement handoff"))?;
                if digest(&handoff) != hash {
                    return Err(invalid("Unexpected replacement handoff"));
                }
                replica.image.handoff = Some((scope, hash, handoff));
                return replica.match_copy(client, epoch, content, cut, approved);
            }
            if approved.is_some() {
                return Err(invalid("Replacement boundary changed"));
            }
            if epoch.epoch() != natural(&tuple::<6>(&replica.image.pin.manifest()?.scope)?[3])? {
                let mut last = self.last_receive.lock().unwrap();
                replica.rotation_download = std::mem::take(&mut last.rotation);
                let result = replica.rotate_writer(client, epoch, old_content, secrets, handoff, Some(new));
                last.rotation = replica.rotation_download;
                if !result? { return Err(invalid("Missing replacement rotation proofs")); }
                return Ok(());
            }
            let ReplacementCut {
                mut pages,
                candidate,
                authorities,
                prior,
            } = replica.replacement_cut(client, epoch, content, Some(new))?;
            let mut revision = replica.image.revision()?;
            if let (Some(attempt), Some(first)) = (&replica.image.attempt, pages.proofs.first()) {
                let request = decode(attempt, LOG_LIMIT)?;
                let proof = &tuple::<2>(&request)?[0];
                if encode(proof) == *first {
                    replica.image.receipt =
                        Some((revision + 1, hash_value("manifest", &tuple::<2>(proof)?[1])));
                }
            }
            pages.proofs.retain(|_| {
                revision += 1;
                !authorities.contains_key(&revision)
            });
            replica.image.replaced_by = None;
            replica.image.contact.pending = None;
            let keys = ItemKeys::new(content, epoch.group(), epoch.epoch());
            replica.merge_pages(&keys, pages, candidate, authorities, Some(prior))
        })
    }
}

#[cfg(test)]
#[path = "join_test.rs"]
mod tests;
