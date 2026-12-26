use super::*;
use crate::storage::StoreFailure;
use crate::sync::{
    catchup::continuity::{Candidate, verify_epoch_with_pin},
    crypto::Epoch,
};

pub struct VerifiedRotation {
    pub candidate: Candidate,
    pub directory: Directory,
    pub state: State,
}

impl VerifiedRotation {
    fn follow_replacement(
        &mut self,
        epoch: &Epoch,
        content: &Digest,
        floor: u64,
        successor: Option<Device>,
        get: impl FnMut(Value) -> Result<Value>,
    ) -> Result<()> {
        let floor = floor.max(self.candidate.pin.floor);
        let start = self.candidate.pin.manifest()?.revision;
        let mut pages = receive::Pages::default();
        let head = join::download_pages(&mut pages, epoch.base(), start, get)?;
        let (candidate, _) = verify_epoch_with_pin(
            &self.candidate.pin,
            &self.directory,
            Source::Cached(&self.candidate.cache),
            &pages.proofs,
            HeadCut { revision: pages.head, hash: hash_value("manifest", &head), floor },
            Some(epoch.roster()),
            successor,
            |_| Ok(()),
        ).map_err(continuity_error)?;
        if candidate.pin.manifest()?.scope != join::scope(epoch) {
            return Err(invalid("Replacement does not match the current roster"));
        }
        let map = candidate.map();
        let mut live: BTreeSet<_> = map.items.keys().copied().collect();
        for (i, (id, _, _)) in self.directory.entries.iter().enumerate() {
            if map.bitmap[i / 8] & (128 >> (i % 8)) == 0 {
                live.remove(id);
            }
        }
        if live.iter().any(|id| !pages.rows.contains_key(id)) {
            return Err(invalid("Missing replacement rows"));
        }
        self.state = join::joined_state(
            &candidate, epoch.roster(), &ItemKeys::new(content, epoch.group(), epoch.epoch()),
            &pages, floor, &self.directory, std::mem::take(&mut self.state),
        )?;
        self.candidate = candidate;
        Ok(())
    }
}

pub(super) fn replacement_error(error: VerifyError) -> crate::sync::Error {
    match error {
        VerifyError::InvalidProof(e) if !matches!(e.1, StoreFailure::Other) || e.0 == "Invalid prior content key" => e,
        VerifyError::InvalidProof(e) | VerifyError::InvalidMembership(e)
            if e.0 == "Unknown roster revision" => e,
        VerifyError::MissingDirectory => crate::sync::Error::http(404),
        _ => invalid("Invalid replacement rotation"),
    }
}

pub(super) fn continuity_error(error: VerifyError) -> crate::sync::Error {
    match error {
        VerifyError::InvalidProof(e) | VerifyError::InvalidMembership(e)
            if e.0 == "Unknown roster revision" => e,
        _ => invalid("Replacement continuity check failed"),
    }
}

#[cfg(any(test, feature = "test-counts"))]
thread_local! {
    pub static RELEASED_ROTATION_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

type Version = (Group, Group, Option<u64>);

fn versions(
    pin: &StatePin,
    directory: &Directory,
    map: &Map,
    floor: u64,
) -> Result<BTreeMap<Digest, Version>> {
    let mut result = BTreeMap::new();
    let mut insert = |id, desc: &Value, rev: Option<u64>| -> Result<()> {
        let (g, v, _, _) = fields(desc)?;
        if rev.is_none_or(|r| r > floor) {
            result.insert(id, (g, v, rev));
        }
        Ok(())
    };
    for (&id, desc) in &map.items {
        insert(id, desc, None)?;
    }
    for (&id, (desc, rev)) in pin.deletions() {
        insert(id, desc, Some(*rev))?;
    }
    for (i, (id, desc, rev)) in directory.entries.iter().enumerate() {
        if rev.is_some() && map.bitmap[i / 8] & (128 >> (i % 8)) == 0 {
            insert(*id, desc, *rev)?;
        }
    }
    Ok(result)
}

fn kept_after_cut(mut before: Vec<Version>, after: &[Version]) -> bool {
    before.sort_unstable();
    #[cfg(any(test, feature = "test-counts"))]
    if RELEASED_ROTATION_CHECK.get() {
        return before == after;
    }
    let cut = before.iter().filter(|v| after.binary_search(v).is_err()).filter_map(|v| v.2).max();
    before.retain(|v| v.2.is_none() || v.2 > cut);
    before == after
}

#[cfg(test)]
#[test]
fn rotation_drops_only_a_prefix_of_deletions() {
    let v = |n: u8, rev| ([n; 16], [n; 16], rev);
    let before = vec![v(1, None), v(2, None), v(3, Some(6)), v(4, Some(7)), v(5, Some(9))];
    let check = |after: &[Version]| {
        let mut after = after.to_vec();
        after.sort_unstable();
        kept_after_cut(before.clone(), &after)
    };
    assert!(check(&before));
    assert!(check(&[v(1, None), v(2, None), v(4, Some(7)), v(5, Some(9))]));
    assert!(check(&[v(1, None), v(2, None), v(5, Some(9))]));
    assert!(check(&[v(1, None), v(2, None)]));
    assert!(!check(&[v(1, None), v(2, None), v(3, Some(6)), v(5, Some(9))]));
    assert!(!check(&[v(1, None), v(3, Some(6)), v(4, Some(7)), v(5, Some(9))]));
    assert!(!check(&[v(1, None), v(5, Some(9))]));
    assert!(!check(&[v(1, None), v(2, None), v(3, None), v(4, Some(7)), v(5, Some(9))]));
    assert!(!check(&[v(1, None), v(2, None), v(5, Some(9)), v(6, Some(8))]));
    assert!(!check(&[v(1, None), v(2, None), v(5, Some(8))]));
}

fn unknown(e: &merge::Entry) -> Result<bool> {
    if e.operation.verb != Verb::Delete {
        return Ok(false);
    }
    let zero = e.clock.millis == 0 && e.clock.counter == 0;
    if zero != e.dependencies.is_empty() {
        return Err(invalid("Incomplete deletion history"));
    }
    Ok(zero)
}

fn compare(
    before: &State,
    after: &State,
    unchanged: &BTreeSet<Digest>,
    keys: &ItemKeys,
) -> Result<()> {
    for (k, old) in &before.entries {
        if !unchanged.contains(&keys.name(family(k), &k.id)) {
            continue;
        }
        let next = after
            .entries
            .get(k)
            .ok_or_else(|| invalid("Missing rotated field"))?;
        if old.len() != next.len() {
            return Err(invalid("Changed rotation frontier"));
        }
        for (a, b) in old.iter().zip(next) {
            let absent = unknown(a)? || unknown(b)?;
            if a.dot != b.dot
                || a.operation != b.operation
                || !absent && (a.clock != b.clock || a.dependencies != b.dependencies)
            {
                return Err(invalid("Changed rotation plaintext"));
            }
        }
    }
    for k in after.entries.keys() {
        if unchanged.contains(&keys.name(family(k), &k.id)) && !before.entries.contains_key(k) {
            return Err(invalid("Unexpected rotated field"));
        }
    }
    Ok(())
}

impl Replica<'_> {
    pub(super) fn check_replaceable(&self) -> Result<()> {
        if !matches!(self.image.recovery, Recovery::Normal) {
            return Err(invalid("Finish pending sync recovery first"));
        }
        if self.image.handoff.is_some() {
            return Err(invalid("The copy has a pending rotation handoff"));
        }
        Ok(())
    }

    pub(super) fn rotated_replacement_pin(
        &mut self, client: &Client<'_>, epoch: &Epoch, old: &Digest, content: &Digest, successor: Option<Device>,
    ) -> Result<StatePin> {
        self.check_replaceable()?;
        self.set_reset_roster(epoch.roster())?;
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let get = |route, body| join::fetch(client, epoch.epoch(), &read, route, body);
        let ack = get("ack", Value::Null)?;
        let [row, boundary] = tuple(&ack)?;
        let floor = natural(&tuple::<2>(boundary)?[0])?;
        let mut download = RotationDownload::default();
        if !download.read(self.image.revision()?, epoch.epoch(), |body| get("page", body))? {
            return Err(crate::sync::Error::join_changed());
        }
        let mut checked = Self::check_rotations(
            &self.image.pin, &self.image.directory, Some((&self.image, old)), successor, epoch, content, floor,
            &download.pages.proofs, &mut BTreeMap::new(), |body| get("base", body),
        ).map_err(replacement_error)?;
        checked.follow_replacement(epoch, content, floor, successor, |body| get("page", body))?;
        let mut pin = checked.candidate.pin;
        if pin.stored.local != digest(&crypto::public_key(&client.signing)) {
            return Err(invalid("Replacement does not match the current writer"));
        }
        self.replacement_anchor(&mut pin)?;
        self.inherit_receipt(&pin, row, successor.is_some())?;
        pin.collect(boundary)?;
        if pin.floor > self.image.ack_limit {
            return Err(invalid("Collection passed pending work"));
        }
        Ok(pin)
    }

    pub fn verify_rotations(
        &self,
        epoch: &Epoch,
        old: &Digest,
        content: &Digest,
        floor: u64,
        proofs: &[Vec<u8>],
        fetch: impl FnMut(Value) -> Result<Value>,
    ) -> std::result::Result<VerifiedRotation, VerifyError> {
        Self::check_rotations(
            &self.image.pin,
            &self.image.directory,
            Some((&self.image, old)),
            None,
            epoch,
            content,
            floor,
            proofs,
            &mut BTreeMap::new(),
            fetch,
        )
    }

    pub(super) fn check_rotations(
        anchor: &StatePin,
        original: &Directory,
        installed: Option<(&Image, &Digest)>,
        successor: Option<Device>,
        epoch: &Epoch,
        content: &Digest,
        floor: u64,
        proofs: &[Vec<u8>],
        downloads: &mut BTreeMap<Digest, base::Download>,
        mut fetch: impl FnMut(Value) -> Result<Value>,
    ) -> std::result::Result<VerifiedRotation, VerifyError> {
        let pinned = anchor.manifest()?;
        let scope = tuple::<6>(&pinned.scope)?;
        let initial = natural(&scope[3])?;
        let floor = floor.max(anchor.floor);
        if floor > pinned.revision {
            return Err(VerifyError::BelowFloor);
        }
        let roster = epoch.roster();
        let start = roster.revision(natural(&scope[4])?)?;
        if let Some((_, old)) = installed
            && crypto::public_key(&crypto::epoch_key(old, epoch.group(), initial, "relay"))
                != roster.read_key(start)
        {
            return Err(invalid("Invalid prior content key").into());
        }
        let mut known = BTreeMap::new();
        let mut from = 0;
        let mut pin = anchor.clone();
        let mut prior = None;
        for (i, raw) in proofs.iter().enumerate() {
            let proof = decode(raw, LOG_LIMIT)?;
            let [event, signed] = tuple(&proof)?;
            if list(event)?.first().and_then(Value::as_text) != Some("rotation") {
                continue;
            }
            let [_, link, signature, index, bitmap] = tuple(event)?;
            let scope = &tuple::<7>(&tuple::<2>(signed)?[0])?[0];
            let revision = roster.revision(natural(&tuple::<6>(scope)?[4])?)?;
            if revision.base != hash_value("index", index) {
                return Err(invalid("Unverified rotation index").into());
            }
            let current = revision.epoch == epoch.epoch();
            let download = downloads.entry(revision.base).or_default();
            let map = download
                .rotation(index, current, &mut fetch)
                .map_err(|e| match e.1 {
                    StoreFailure::Http(404, _) => VerifyError::MissingDirectory,
                    StoreFailure::Http(409, _) if !current => VerifyError::MissingDirectory,
                    _ => VerifyError::InvalidProof(e),
                })?;
            if map.bitmap != binary(bitmap)? {
                return Err(invalid("Invalid rotation bitmap").into());
            }
            let hash = if from == i {
                pin.hash()
            } else {
                hash_value(
                    "manifest",
                    &tuple::<2>(&decode(&proofs[i - 1], LOG_LIMIT)?)?[1],
                )
            };
            let directory = prior.as_ref().unwrap_or(original);
            let cut = HeadCut {
                revision: pinned
                    .revision
                    .checked_add(i as u64)
                    .ok_or_else(|| invalid("Revision overflow"))?,
                hash,
                floor,
            };
            let end = if installed.is_none() && from == 0 {
                crate::sync::catchup::continuity::verify_pairing_prefix(
                    &pin,
                    start.base,
                    map,
                    &proofs[..i],
                    cut,
                    roster,
                    successor,
                )?
            } else {
                verify_epoch_with_pin(
                    &pin,
                    directory,
                    Source::Current(map),
                    &proofs[from..i],
                    cut,
                    Some(roster),
                    successor,
                    |map| {
                        if from == 0 {
                            known = versions(&pin, directory, map, floor)?;
                        }
                        Ok(())
                    },
                )?
                .0
            };
            let parent = end.pin.manifest()?;
            let (next, state) = if current {
                let (d, s) = download.open(epoch.base(), epoch.group(), epoch.epoch(), content)?;
                (d, Some(s))
            } else {
                (download.directory(revision.base)?, None)
            };
            let candidate =
                end.change_roster(roster, &encode(signed), Some((&next, fixed(signature)?)))?;
            candidate.pin.member(end.pin.stored.local)?;
            let [_, _, digest, _, _, deps, _] = tuple(index)?;
            let root = &tuple::<7>(&tuple::<2>(signed)?[0])?[3];
            if *deps != parent.positions
                || *link
                    != array([
                        bytes(hash),
                        bytes(hash_value("manifest", signed)),
                        bytes(parent.root),
                        root.clone(),
                        bytes(revision.hash),
                        bytes(revision.base),
                        digest.clone(),
                    ])
            {
                return Err(invalid("Invalid rotation evidence").into());
            }
            let before = versions(&end.pin, directory, end.map(), floor)?;
            let after = versions(&candidate.pin, &next, candidate.map(), floor)?;
            let mut values: Vec<_> = after.values().copied().collect();
            values.sort_unstable();
            if !kept_after_cut(before.into_values().collect(), &values) {
                return Err(VerifyError::Fork);
            }
            if let Some(state) = state {
                if i + 1 != proofs.len() {
                    return Err(invalid("Unexpected rotation suffix").into());
                }
                let names = ItemKeys::new(content, epoch.group(), epoch.epoch());
                for entry in state.entries.values().flatten() {
                    unknown(entry).map_err(|_| VerifyError::Fork)?;
                }
                let Some((image, old)) = installed else {
                    return Ok(VerifiedRotation {
                        candidate,
                        directory: next,
                        state,
                    });
                };
                let mut state = join::joined_state(
                    &candidate,
                    roster,
                    &names,
                    &receive::Pages::default(),
                    floor,
                    &next,
                    state,
                )?;
                let old_names = ItemKeys::new(old, epoch.group(), initial);
                let mut unchanged = BTreeSet::new();
                for k in image.state.entries.keys() {
                    let id = old_names.name(family(k), &k.id);
                    if let Some(version) = known.get(&id)
                        && values.binary_search(version).is_ok()
                    {
                        if after.get(&names.name(family(k), &k.id)) != Some(version) {
                            return Err(VerifyError::Fork);
                        }
                        unchanged.insert(id);
                    }
                }
                compare(&image.state, &state, &unchanged, &old_names)
                    .map_err(|_| VerifyError::Fork)?;
                state.high_water = state.high_water.max(image.state.high_water());
                return Ok(VerifiedRotation {
                    candidate,
                    directory: next,
                    state,
                });
            }
            prior = Some(next);
            pin = candidate.pin;
            from = i + 1;
        }
        Err(VerifyError::MissingProofs)
    }
}

use crate::sync::membership::EpochSecrets;
use zeroize::Zeroizing;

impl Replica<'_> {
    pub fn pending_handoff(
        &self,
        sealing: &Digest,
        genesis: Device,
    ) -> Result<Option<(u64, EpochSecrets)>> {
        let Some((scope, hash, raw)) = &self.image.handoff else {
            return Ok(None);
        };
        let payload = crypto::open_handoff(*scope, sealing, raw, hash)?;
        if payload[2] != genesis || scope.device != self.image.pin.stored.local {
            return Err(invalid("Unexpected saved handoff"));
        }
        self.devices(scope.epoch)?;
        Ok(Some((
            scope.epoch,
            EpochSecrets {
                content: Zeroizing::new(payload[1]),
                recovery: Zeroizing::new(payload[0]),
            },
        )))
    }

    pub fn confirm_handoff(&mut self) -> Result<()> {
        self.image
            .handoff
            .take()
            .ok_or_else(|| invalid("No pending handoff"))?;
        let expected = self.image.rotation_install.take();
        let local = self.image.pin.stored.local;
        self.persist_checked(Change::Control, |tx| {
            Self::rotation_installed(tx, local, expected)
        })
    }

    pub fn follow_rotation(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        old: &Digest,
        secrets: &EpochSecrets,
        handoff: Vec<u8>,
    ) -> Result<bool> {
        self.rotate_writer(client, epoch, old, secrets, handoff, None)
    }

    pub(super) fn rotate_writer(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        old: &Digest,
        secrets: &EpochSecrets,
        handoff: Vec<u8>,
        successor: Option<Device>,
    ) -> Result<bool> {
        let resuming = successor.is_some() && self.replaced_by() == successor
            && matches!(self.image.recovery, Recovery::Normal)
            && epoch.roster().replacement_for(self.image.pin.stored.local) == successor;
        if !resuming && !matches!(self.image.recovery, Recovery::Matching { .. }) && !self.rotation_conflict() {
            self.ensure_running()?;
        }
        let roster = epoch.roster();
        self.set_reset_roster(roster)?;
        let local = successor.unwrap_or(self.image.pin.stored.local);
        let &(scope, hash) = roster
            .handoffs
            .get(&(epoch.epoch(), local))
            .ok_or_else(|| invalid("Missing signed handoff"))?;
        if self.image.handoff.is_some()
            || digest(&handoff) != hash
            || digest(&crypto::public_key(&client.signing)) != local
            || !client.matches_state(epoch.group(), epoch.generation())
            || secrets.verifiers(epoch.group(), epoch.epoch()) != roster.tip().verifiers[..4]
        {
            return Err(invalid("Unexpected rotation credentials"));
        }
        let read = crypto::epoch_key(&secrets.content, epoch.group(), epoch.epoch(), "relay");
        let get = |route, body| join::fetch(client, epoch.epoch(), &read, route, body);
        let ack = get("ack", Value::Null)?;
        let boundary = &tuple::<2>(&ack)?[1];
        let floor = natural(&tuple::<2>(boundary)?[0])?;
        let start = self.image.revision()?;
        let mut download = std::mem::take(&mut self.rotation_download);
        download.bind(self.image.pin.hash(), local, epoch.roster_tip(), epoch.base());
        let result = if floor > start {
            Err(VerifyError::BelowFloor)
        } else {
            (|| {
                if download.reset.is_some()
                    || !download.read(start, epoch.epoch(), |body| get("page", body))?
                {
                    return Err(VerifyError::MissingProofs);
                }
                if let Recovery::Fork(saved) = &self.image.recovery && !download.pages.proofs.starts_with(saved) {
                    return Err(VerifyError::Fork);
                }
                Self::check_rotations(
                    &self.image.pin,
                    &self.image.directory,
                    Some((&self.image, old)),
                    successor,
                    epoch,
                    &secrets.content,
                    floor,
                    &download.pages.proofs,
                    &mut download.bases,
                    |body| get("base", body),
                )
            })()
        };
        let mut checked = match result {
            Ok(c) => c,
            Err(VerifyError::InvalidProof(e))
                if matches!(
                    e.1,
                    StoreFailure::TemporaryNetwork | StoreFailure::Http(429, _)
                ) =>
            {
                self.rotation_download = download;
                return Err(e);
            }
            Err(VerifyError::Fork | VerifyError::Rollback) => {
                if !self.forked() { self.conflict(download.pages.proofs)?; }
                return Err(invalid("Conflicting rotation history"));
            }
            Err(e @ (VerifyError::InvalidProof(_) | VerifyError::InvalidMembership(_))) if successor.is_some() => {
                return Err(replacement_error(e));
            }
            Err(VerifyError::InvalidProof(e) | VerifyError::InvalidMembership(e)) => {
                return Err(e);
            }
            Err(
                VerifyError::MissingProofs
                | VerifyError::MissingDirectory
                | VerifyError::BelowFloor,
            ) => {
                let collected = floor > start;
                if !collected && successor.is_some() {
                    return Ok(false);
                }
                if collected {
                    let signed = &tuple::<2>(boundary)?[1];
                    if self.check_head(signed, false)?.0.revision != floor {
                        return Err(invalid("Invalid rotation boundary"));
                    }
                } else {
                    self.image.pin.clone().collect(boundary)?;
                    if &tuple::<2>(&get("ack", Value::Null)?)?[1] != boundary {
                        return Err(crate::sync::Error::http(409));
                    }
                }
                let contact = self.contact(client.fresh_time()?);
                match self.image.recovery {
                    Recovery::Matching {
                        edits,
                        confirmed,
                        floor: approved,
                    } if self.pending() == edits
                        && approved <= floor && (approved > start) == collected
                        && self.image.rotation_review == Some(epoch.roster_tip())
                        && (confirmed || collected && self.image.contact.absent(&contact)) =>
                    {
                        ()
                    }
                    Recovery::Normal if collected && self.image.contact.absent(&contact) => {
                        self.image.rotation_review = Some(epoch.roster_tip());
                        self.image.recovery = Recovery::Matching {
                            floor,
                            edits: self.pending(),
                            confirmed: false,
                        };
                        self.save()?;
                    }
                    _ => {
                        let reason = if collected {
                            StopReason::ClockConflict
                        } else {
                            StopReason::MissingProofs
                        };
                        return self.stop(reason, floor).map(|_| false);
                    }
                }
                let result = (|| {
                    if let Some(reset) = &download.reset
                        && &tuple::<4>(reset)?[1] != boundary
                    {
                        download.reset = None;
                    }
                    if download.reset.is_none() {
                        download.reset = Some(get("page", array([text("start")]))?);
                        download.pages = Default::default();
                    }
                    let [head, cut, base, bits] = tuple(download.reset.as_ref().unwrap())?;
                    let [through, signed] = tuple(cut)?;
                    let through = natural(through)?;
                    if fixed::<32>(base)? != epoch.base() || cut != boundary {
                        return Err(crate::sync::Error::http(409));
                    }
                    if collected {
                        self.check_reset_cut(signed, head, through)?;
                    }
                    let (manifest, pin) = self.check_head(head, true)?;
                    let bitmap = binary(bits)?.to_vec();
                    let base = download.bases.entry(epoch.base()).or_default();
                    base.fetch(epoch.base(), &bitmap, |body| get("base", body))?;
                    let latest = join::download_pages(
                        &mut download.pages,
                        epoch.base(),
                        manifest.revision,
                        |body| get("page", body),
                    )?;
                    let (directory, state) =
                        base.open(epoch.base(), epoch.group(), epoch.epoch(), &secrets.content)?;
                    let keys = ItemKeys::new(&secrets.content, epoch.group(), epoch.epoch());
                    self.install_current(
                        &keys,
                        through,
                        pin,
                        bitmap,
                        std::mem::take(&mut download.pages),
                        latest,
                        contact,
                        Some((directory, state)),
                        Some(reset::ResetOrigin::Rotation((scope, hash, handoff))),
                    )?;
                    Ok(true)
                })();
                if matches!(&result, Err(e) if matches!(e.1, StoreFailure::TemporaryNetwork | StoreFailure::Http(429, _)))
                {
                    self.rotation_download = download;
                }
                return result;
            }
        };
        let proofs = download.pages.proofs;
        if successor.is_some() && checked.candidate.pin.stored.local != local {
            checked.follow_replacement(epoch, &secrets.content, floor, successor, |body| get("page", body))?;
        }
        if checked.candidate.pin.stored.local != local {
            return Err(invalid("Replacement does not match rotation"));
        }
        let replacement = if successor.is_some() {
            let prior = self.replacement_anchor(&mut checked.candidate.pin)?;
            self.inherit_receipt(&checked.candidate.pin, &tuple::<2>(&ack)?[0], true)?;
            Some(prior)
        } else {
            None
        };
        checked.candidate.pin.collect(boundary)?;
        let mut local_dot = None;
        let committed = if self.image.attempt.is_some() || self.image.receipt.is_some() {
            let proof = decode(&proofs[0], LOG_LIMIT)?;
            let matches = self.image.matches_commit(&proof)?;
            if matches && self.image.queue.front().is_some_and(|i| i.action.clear()) {
                let (key, _) = self.image.pin.member(self.image.pin.stored.local)?;
                let slot = Batch::from_signed(&key, &encode(&tuple::<2>(&proof)?[0]))?.slot(&key)?;
                local_dot = Some(merge::Dot {
                    epoch: self.installed_epoch()?, device: slot.author,
                    incarnation: slot.incarnation, seq: slot.sequence,
                });
            }
            if let Some(receipt) = self.image.receipt
                && (!matches
                    || receipt != (start + 1, hash_value("manifest", &tuple::<2>(&proof)?[1])))
            {
                self.conflict(proofs)?;
                return Err(invalid("Receipt fork"));
            }
            matches
        } else {
            false
        };
        if checked
            .candidate
            .pin
            .own
            .values()
            .any(|(rev, _)| *rev > start && (!committed || *rev != start + 1))
        {
            for raw in proofs.iter().skip(usize::from(committed)) {
                self.inspect_copy_proof(&decode(raw, LOG_LIMIT)?)?;
            }
            self.conflict(proofs)?;
            return Err(invalid("Unrecognized local commit"));
        }
        let foreign = {
            let mut foreign = BTreeSet::new();
            let mut written = BTreeSet::new();
            let mut prior_names = BTreeSet::new();
            let mut initial = true;
            for raw in proofs.iter().skip(usize::from(committed)) {
                let proof = decode(raw, LOG_LIMIT)?;
                let [event, _] = tuple(&proof)?;
                match list(event)?.first().and_then(Value::as_text) {
                    Some("rotation") => { initial = false; continue; }
                    Some("membership") => continue,
                    _ => {}
                }
                let batch = tuple::<6>(&tuple::<2>(event)?[0])?;
                for write in list(&batch[5])? {
                    let [id, desc] = tuple(write)?;
                    if initial { prior_names.insert(fixed::<32>(id)?); }
                    let (generation, version, _, _) = fields(desc)?;
                    written.insert((generation, version));
                }
            }
            let prior = ItemKeys::new(old, epoch.group(), self.installed_epoch()?);
            let names = ItemKeys::new(&secrets.content, epoch.group(), epoch.epoch());
            let end = versions(&checked.candidate.pin, &checked.directory, checked.candidate.map(), floor)?;
            for key in self.image.state.winning().keys().chain(checked.state.winning().keys()) {
                if key.kind == "item" && (prior_names.contains(&prior.name("item", &key.id))
                    || end.get(&names.name("item", &key.id)).is_some_and(|&(g, v, _)| written.contains(&(g, v))))
                {
                    foreign.insert(key.id.clone());
                }
            }
            foreign
        };
        self.image.carry_deletions(&proofs, old, &mut checked.state)?;
        let installation = if successor.is_some() { None } else { self.resolve_rotation(roster)? };
        self.image.rotation_install = installation;
        let state = std::mem::replace(&mut self.image.state, checked.state);
        let map = std::mem::replace(&mut self.image.map, checked.candidate.map().clone());
        self.image.pin = checked.candidate.pin;
        self.image.replaced_by = None;
        self.cache = checked.candidate.cache;
        self.image.directory = checked.directory;
        self.image.handoff = Some((scope, hash, handoff));
        self.image.attempt = None;
        self.image.receipt = None;
        let mut local_deletions = BTreeMap::new();
        if committed {
            let sent = self
                .image
                .queue
                .pop_front()
                .ok_or_else(|| invalid("Missing committed intent"))?;
            local_deletions = self.image.committed_deletions(&sent, local_dot);
        }
        for intent in &mut self.image.queue {
            intent.expires = 0;
        }
        self.import_pending()?;
        if self.image.contact.blocked_since.is_none()
            && self.image.ack_limit < self.image.revision()?
            && !self.blocked_restores().is_empty()
        {
            self.image.contact.blocked_since = Some(client.fresh_time()?);
        }
        self.image.recovery = Recovery::Normal;
        self.image.rotation_review = None;
        self.reset_roster = None;
        self.admission = None;
        self.persist_anchored(Change::Receive {
            state: &state, map: &map, released: BTreeSet::new(), local_deletions, foreign, removed: 0, rotated: true,
        }, replacement, |tx| {
            if successor.is_none() { Self::check_rotation(tx, installation.map(|v| v.0))?; }
            tx.execute("UPDATE sync_pace SET reservation=NULL, schedule=CASE WHEN schedule IS NOT NULL THEN ?1 END", [pack(&pace::Pace::default())?])?;
            Ok(())
        })?;
        Ok(true)
    }
}

impl Image {
    fn carry_deletions(&self, proofs: &[Vec<u8>], old: &Digest, next: &mut State) -> Result<()> {
        let present: BTreeSet<_> = next.entries.keys().map(|k| (family(k), k.id.as_str())).collect();
        let restored: BTreeSet<_> = self.queue.iter().flat_map(Intent::restored).collect();
        let missing: Vec<_> = self.state.winning().iter().filter(|(key, entry)| {
            key.kind == family(key) && !present.contains(&(family(key), key.id.as_str()))
                && (entry.operation.verb != Verb::Delete || restored.contains(key))
        }).collect();
        if missing.is_empty() {
            return Ok(());
        }
        let manifest = self.pin.manifest()?;
        let [_, _, group, epoch, _, _] = tuple(&manifest.scope)?;
        let names = ItemKeys::new(old, fixed(group)?, natural(epoch)?);
        let mut authors = BTreeMap::new();
        let mut later = None;
        let mut rotated = false;
        for raw in proofs {
            let proof = decode(raw, LOG_LIMIT)?;
            let [event, _] = tuple(&proof)?;
            match list(event)?.first().and_then(Value::as_text) {
                Some("rotation") => { rotated = true; continue; }
                Some("membership") => continue,
                _ => {}
            }
            let batch = tuple::<6>(&tuple::<2>(event)?[0])?;
            let slot = &tuple::<6>(&batch[0])?[0];
            let [scope, author, incarnation, seq, _, _] = tuple(&tuple::<2>(slot)?[0])?;
            let dot = merge::Dot {
                epoch: natural(&tuple::<6>(scope)?[3])?, device: fixed(author)?,
                incarnation: fixed(incarnation)?, seq: natural(seq)?,
            };
            for write in list(&batch[5])? {
                let [id, desc] = tuple(write)?;
                if !fields(desc)?.3 { continue; }
                if rotated { later = Some(dot); } else { authors.insert(fixed::<32>(id)?, dot); }
            }
        }
        for (key, entry) in missing {
            let deleted = entry.operation.verb == Verb::Delete;
            let author = authors.get(&names.name(&key.kind, &key.id)).copied();
            let deletion = match author.or(later.filter(|_| !deleted)) {
                Some(dot) => merge::Entry {
                    dot, clock: Clock { device: dot.device, ..Default::default() }, dependencies: BTreeMap::new(), generation: None,
                    operation: Operation { key: key.clone(), verb: Verb::Delete, body: None },
                },
                None if deleted => entry.clone(),
                None => continue,
            };
            next.replace_verified(vec![deletion], &key.kind, &key.id)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct RotationDownload {
    identity: Option<(Digest, Device, Digest, Digest)>,
    pages: receive::Pages,
    complete: bool,
    reset: Option<Value>,
    bases: BTreeMap<Digest, base::Download>,
}

impl RotationDownload {
    pub(super) fn bind(&mut self, pin: Digest, local: Device, tip: Digest, base: Digest) {
        let identity = Some((pin, local, tip, base));
        if self.identity != identity {
            let bases = if matches!(self.identity, Some((p, d, _, b)) if (p, d, b) == (pin, local, base)) {
                std::mem::take(&mut self.bases)
            } else {
                BTreeMap::new()
            };
            *self = Self {
                identity,
                bases,
                ..Default::default()
            };
        }
    }

    pub(super) fn read(
        &mut self,
        start: u64,
        epoch: u64,
        mut get: impl FnMut(Value) -> Result<Value>,
    ) -> Result<bool> {
        if self.complete {
            return Ok(true);
        }
        let pages = &mut self.pages;
        let mut retried = false;
        loop {
            let cursor = pages.cursor.clone().unwrap_or(uint(start));
            let page = match get(array([cursor, uint(128), Value::Bool(false)])) {
                Err(e) if e == crate::sync::Error::http(409) => {
                    if retried {
                        return Ok(false);
                    }
                    retried = true;
                    *pages = Default::default();
                    continue;
                }
                result => result?,
            };
            let offset = pages.proofs.len();
            if pages.missing_proofs(start, &page)? {
                return Ok(false);
            }
            let done = pages.append(start, &page, 128)?;
            for (i, raw) in pages.proofs.iter().enumerate().skip(offset) {
                let proof = decode(raw, LOG_LIMIT)?;
                let [event, signed] = tuple(&proof)?;
                if list(event)?.first().and_then(Value::as_text) == Some("rotation")
                    && natural(&tuple::<6>(&tuple::<7>(&tuple::<2>(signed)?[0])?[0])?[3])? == epoch
                {
                    pages.proofs.truncate(i + 1);
                    self.complete = true;
                    return Ok(true);
                }
            }
            if done {
                return Ok(false);
            }
        }
    }
}
