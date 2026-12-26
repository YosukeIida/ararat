use std::collections::{BTreeMap, BTreeSet};

use ed25519_dalek::VerifyingKey;
use zeroize::Zeroizing;

use super::{
    Result,
    crypto::{HandoffScope, digest, open_handoff, public_key, sign, verify},
    invalid,
    wire::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Member {
    pub sign: Device,
    pub(super) seal: Device,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    pub frozen: Vec<Head>,
    pub floor: Option<Clock>,
}

#[derive(Debug, Clone)]
pub(super) struct Revision {
    pub epoch: u64,
    pub hash: Digest,
    pub base: Digest,
    pub cutoff: Vec<Head>,
    pub members: BTreeMap<Device, Member>,
    pub(super) verifiers: [Digest; 5],
    pub predecessor: Option<Digest>,
    pub author: Device,
    pub replacement: Option<(Device, Option<Head>)>,
    pub recovery: Option<Recovery>,
}

#[derive(Debug, Clone)]
pub struct Roster {
    pub(super) group: Group,
    pub(super) generation: Group,
    pub(super) genesis_key: Device,
    pub(super) revisions: Vec<Revision>,
    pub(super) handoffs: BTreeMap<(u64, Device), (HandoffScope, Digest)>,
    admissions: BTreeMap<Device, (u64, Option<Device>)>,
}

pub struct Replacement {
    pub seal: Device,
    pub final_head: Option<Head>,
    pub handoff_hash: Digest,
}

pub struct RecoveryApproval {
    pub frozen: Vec<Head>,
    pub cutoff: Vec<Head>,
    pub manifest: Digest,
    pub floor: Option<Clock>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Create,
    Add,
    Replace,
    Rotate,
    Recover,
}

impl Action {
    fn parse(value: &Value) -> Result<Self> {
        match string(value)? {
            "create" => Ok(Self::Create),
            "add" => Ok(Self::Add),
            "replace" => Ok(Self::Replace),
            "rotate" => Ok(Self::Rotate),
            "recover-rotate" => Ok(Self::Recover),
            _ => Err(invalid("Unknown roster action")),
        }
    }

    fn rotation(self) -> bool {
        matches!(self, Self::Rotate | Self::Recover)
    }
}

fn members(value: &Value) -> Result<BTreeMap<Device, Member>> {
    let entries = list(value)?;
    if entries.is_empty() || entries.len() > MAX_MEMBERS {
        return Err(invalid("Invalid roster member count"));
    }
    let mut result = BTreeMap::new();
    for entry in entries {
        let [id, sign, seal] = tuple(entry)?;
        let (id, sign, seal) = (fixed(id)?, fixed(sign)?, fixed(seal)?);
        if id != digest(&sign)
            || result
                .last_key_value()
                .is_some_and(|(previous, _)| previous >= &id)
        {
            return Err(invalid("Invalid roster member order or identity"));
        }
        VerifyingKey::from_bytes(&sign)
            .ok()
            .filter(|key| !key.is_weak())
            .ok_or_else(|| invalid("Invalid member signing key"))?;
        result.insert(id, Member { sign, seal });
    }
    Ok(result)
}

impl Roster {
    pub fn sign_recovery(&self, approval: &RecoveryApproval, seed: &[u8; 32]) -> Result<Value> {
        let current = self.tip();
        if public_key(seed) != current.verifiers[3] {
            return Err(invalid(
                "Recovery approval must use the current admission key",
            ));
        }
        let frozen = array(approval.frozen.iter().map(Head::value));
        let cutoff = array(approval.cutoff.iter().map(Head::value));
        if heads(&frozen)?.iter().any(|h| h.dot.epoch != current.epoch)
            || !heads(&cutoff)?.iter().all(|h| {
                approval.frozen.iter().any(|f| {
                    f.dot.device == h.dot.device
                        && f.dot.epoch == h.dot.epoch
                        && (h.dot.seq < f.dot.seq || h == f)
                })
            })
            || approval.floor.is_some_and(|floor| floor.counter != 0)
        {
            return Err(invalid("Recovery approval exceeds the frozen cut"));
        }
        let floor = approval.floor.as_ref().map_or(Value::Null, Clock::value);
        let proof = sign(
            seed,
            &array([
                text("ararat-sync/v1/recovery"),
                bytes(self.group),
                bytes(current.hash),
                uint(current.epoch + 1),
                frozen.clone(),
                cutoff,
                bytes(approval.manifest),
                floor.clone(),
            ]),
        );
        Ok(array([frozen, floor, bytes(proof)]))
    }
    pub fn self_replacement(
        &self,
        old_seed: &[u8; 32],
        new_seed: &[u8; 32],
        change: Replacement,
    ) -> Result<Vec<u8>> {
        let current = self.tip();
        let old_key = public_key(old_seed);
        let old_id = digest(&old_key);
        let new_key = public_key(new_seed);
        let new_id = digest(&new_key);
        if !current.members.contains_key(&old_id)
            || self.admission_revision(&new_id).is_some()
            || change
                .final_head
                .is_some_and(|head| head.dot.device != old_id || head.dot.epoch != current.epoch)
        {
            return Err(invalid(
                "Replacement identities or final head do not match the current roster",
            ));
        }
        let mut members = current.members.clone();
        members.remove(&old_id);
        members.insert(
            new_id,
            Member {
                sign: new_key,
                seal: change.seal,
            },
        );
        let revision = self.revisions.len() as u64 + 1;
        let proof = sign(
            new_seed,
            &array([
                text("ararat-sync/v1/admit"),
                bytes(self.group),
                bytes(current.hash),
                uint(revision),
                Value::Null,
                bytes(new_id),
                bytes(new_key),
                bytes(change.seal),
            ]),
        );
        let [locator, read, recovery_read, recovery_admit, capsule] = current.verifiers;
        let statement =
            array([
                uint(1),
                bytes(self.group),
                bytes(self.generation),
                uint(current.epoch),
                uint(revision),
                bytes(current.hash),
                text("replace"),
                array(members.iter().map(|(id, member)| {
                    array([bytes(id), bytes(member.sign), bytes(member.seal)])
                })),
                bytes(locator),
                bytes(read),
                bytes(recovery_read),
                bytes(recovery_admit),
                bytes(capsule),
                array([array([bytes(new_id), bytes(change.handoff_hash)])]),
                array([
                    bytes(current.base),
                    array(current.cutoff.iter().map(Head::value)),
                ]),
                array([
                    bytes(new_id),
                    Value::Null,
                    bytes(proof),
                    change.final_head.map_or(Value::Null, |h| h.value()),
                ]),
                Value::Null,
            ]);
        let signer = array([text("device"), bytes(old_id)]);
        let signature = sign(
            old_seed,
            &array([
                text("ararat-sync/v1/roster"),
                statement.clone(),
                signer.clone(),
            ]),
        );
        Ok(encode(&array([statement, signer, bytes(signature)])))
    }

    pub(super) fn replacement_for(&self, old: Device) -> Option<Device> {
        self.admissions.iter().find_map(|(&id, &(revision, sponsor))| {
            (sponsor == Some(old)
                && self.revision(revision).ok()?.replacement.is_some_and(|(writer, _)| writer == old))
                .then_some(id)
        })
    }

    pub(super) fn lineage(&self, old: Device, new: Device) -> Option<Vec<Device>> {
        let mut chain = vec![old];
        while *chain.last()? != new {
            chain.push(self.replacement_for(*chain.last()?)?);
        }
        Some(chain)
    }

    pub(super) fn succeeds(&self, new: Device, old: Device) -> bool {
        self.admission_revision(&new).is_some_and(|at| self.admission_revision(&old).is_some_and(|prior| prior < at)
            && self.revision(at).is_ok_and(|entry| !entry.members.contains_key(&old)))
    }

    pub(super) fn permits_reenrollment(&self, old: Device, new: Device, approval: Digest) -> bool {
        if old == new
            || self.tip().members.contains_key(&old)
            || !self.tip().members.contains_key(&new)
        {
            return false;
        }
        let Some((revision, sponsor)) = self.admissions.get(&new) else {
            return false;
        };
        let Ok(enrollment) = self.revision(*revision) else {
            return false;
        };
        enrollment.hash == approval
            && (enrollment
                .replacement
                .is_some_and(|(device, _)| device == old)
                && *sponsor == Some(old)
                || sponsor.is_none()
                    && enrollment.author == new
                    && self.revision(revision - 1).is_ok_and(|prior| {
                        prior.epoch < enrollment.epoch
                            && prior.members.contains_key(&old)
                            && !enrollment.members.contains_key(&old)
                    }))
    }

    pub fn verify(
        entries: &[Vec<u8>],
        group: Group,
        generation: Group,
        genesis_key: Device,
    ) -> Result<Self> {
        if entries.is_empty() || entries.len() > 512 {
            return Err(invalid("Invalid roster revision count"));
        }
        let roster = Self {
            group,
            generation,
            genesis_key,
            revisions: Vec::new(),
            handoffs: BTreeMap::new(),
            admissions: BTreeMap::new(),
        };
        roster.extend(entries)
    }

    pub(super) fn with_proposal(&self, revision: u64, entry: &[u8]) -> Result<Self> {
        self.revision(revision)?;
        if revision >= 512 { return Err(invalid("Invalid roster revision count")); }
        let mut prefix = self.clone();
        prefix.revisions.truncate(revision as usize);
        prefix.admissions.retain(|_, (at, _)| *at <= revision);
        prefix.handoffs.retain(|_, (scope, _)| scope.revision <= revision);
        prefix.extend(&[entry.to_vec()])
    }

    fn extend(self, entries: &[Vec<u8>]) -> Result<Self> {
        let (group, generation, genesis_key) = (self.group, self.generation, self.genesis_key);
        let mut roster = self;
        let genesis_device = digest(&genesis_key);
        for encoded in entries {
            let index = roster.revisions.len();
            let value = decode(encoded, CHUNK_LIMIT)?;
            let [statement, signer, signature] = tuple(&value)?;
            let [
                v,
                g,
                deployment,
                epoch,
                revision,
                prior,
                action,
                rows,
                locator,
                read,
                recover_read,
                recover_admit,
                capsule,
                boxes,
                base,
                admission,
                confirmed,
            ] = tuple(statement)?;
            version(v)?;
            let epoch = natural(epoch)?;
            let revision = natural(revision)?;
            let predecessor = maybe_fixed(prior)?;
            let action = Action::parse(action)?;
            let prior = roster.revisions.last();
            if fixed::<16>(g)? != group
                || fixed::<16>(deployment)? != generation
                || revision != index as u64 + 1
                || predecessor != prior.map(|p| p.hash)
                || epoch != prior.map_or(1, |p| p.epoch + u64::from(action.rotation()))
                || (prior.is_none() != (action == Action::Create))
            {
                return Err(invalid("Roster scope or predecessor mismatch"));
            }
            let verifiers = [
                fixed(locator)?,
                fixed(read)?,
                fixed(recover_read)?,
                fixed(recover_admit)?,
                fixed(capsule)?,
            ];
            let [manifest, cutoff] = tuple(base)?;
            let base = fixed(manifest)?;
            let cutoff = heads(cutoff)?;
            for head in &cutoff {
                roster.verify_replacement_head(*head)?;
            }
            if prior.is_none() && !cutoff.is_empty()
                || prior.is_some_and(|p| {
                    if action.rotation() {
                        p.base == base || p.verifiers == verifiers
                    } else {
                        p.base != base || p.cutoff != cutoff || p.verifiers != verifiers
                    }
                })
            {
                return Err(invalid("Unexpected epoch-base or recovery change"));
            }
            let next = members(rows)?;
            let [role, signer_id] = tuple(signer)?;
            let role = string(role)?;
            let signer_id = fixed(signer_id)?;
            let signer_key = match (prior, role) {
                (None, "device")
                    if signer_id == genesis_device
                        && next.len() == 1
                        && next
                            .get(&genesis_device)
                            .is_some_and(|m| m.sign == genesis_key) =>
                {
                    genesis_key
                }
                (Some(p), "device") if action != Action::Recover => {
                    p.members
                        .get(&signer_id)
                        .ok_or_else(|| invalid("Roster signer is not active"))?
                        .sign
                }
                (Some(p), "recovery")
                    if matches!(action, Action::Add | Action::Recover)
                        && signer_id == p.verifiers[3] =>
                {
                    signer_id
                }
                _ => return Err(invalid("Invalid roster signer")),
            };
            verify(
                &signer_key,
                &array([
                    text("ararat-sync/v1/roster"),
                    statement.clone(),
                    signer.clone(),
                ]),
                &fixed(signature)?,
            )?;
            let mut replacement = None;
            let mut candidate = None;
            let mut author = signer_id;
            if let Some(old) = prior {
                if next
                    .iter()
                    .any(|(id, member)| old.members.get(id).is_some_and(|known| known != member))
                {
                    return Err(invalid("An established device changed its keys"));
                }
                let adding = matches!(action, Action::Add | Action::Replace | Action::Recover);
                if adding {
                    let values = list(admission)?;
                    if values.len() != if action == Action::Replace { 4 } else { 3 } {
                        return Err(invalid("Invalid admission fields"));
                    }
                    let id = fixed(&values[0])?;
                    let rendezvous = maybe_fixed::<16>(&values[1])?;
                    let m = next
                        .get(&id)
                        .filter(|_| {
                            !old.members.contains_key(&id)
                                && id != genesis_device
                                && !roster.admissions.contains_key(&id)
                        })
                        .ok_or_else(|| {
                            invalid("Candidate is absent or has already been registered")
                        })?;
                    if (role == "device" && action == Action::Add) != rendezvous.is_some() {
                        return Err(invalid("Admission reservation does not match the action"));
                    }
                    verify(
                        &m.sign,
                        &array([
                            text("ararat-sync/v1/admit"),
                            bytes(group),
                            optional(predecessor),
                            uint(revision),
                            optional(rendezvous),
                            bytes(id),
                            bytes(m.sign),
                            bytes(m.seal),
                        ]),
                        &fixed(&values[2])?,
                    )?;
                    let sponsor = (role == "device").then_some(signer_id);
                    roster.admissions.insert(id, (revision, sponsor));
                    candidate = Some(id);
                    if action == Action::Replace {
                        let final_head = (!values[3].is_null())
                            .then(|| Head::parse(&values[3]))
                            .transpose()?;
                        if final_head.is_some_and(|head| {
                            head.dot.epoch != epoch || head.dot.device != signer_id
                        }) {
                            return Err(invalid(
                                "Replacement final head does not name the old stream",
                            ));
                        }
                        replacement = Some((signer_id, final_head));
                    }
                    if action == Action::Recover {
                        author = id;
                    }
                } else if !admission.is_null() {
                    return Err(invalid("Unexpected admission"));
                }
                let additions = next
                    .keys()
                    .filter(|id| !old.members.contains_key(*id))
                    .copied()
                    .collect::<Vec<_>>();
                let removed = old
                    .members
                    .keys()
                    .filter(|id| !next.contains_key(*id))
                    .copied()
                    .collect::<Vec<_>>();
                if additions != candidate.into_iter().collect::<Vec<_>>()
                    || (action == Action::Add && !removed.is_empty())
                    || (action == Action::Replace && removed != [signer_id])
                    || (action.rotation() && !next.contains_key(&author))
                {
                    return Err(invalid("Invalid signed membership change"));
                }
                if action.rotation()
                    && (cutoff.iter().any(|head| head.dot.epoch != old.epoch)
                        || verifiers[..4]
                            .iter()
                            .zip(&old.verifiers[..4])
                            .any(|(new, old)| new == old))
                {
                    return Err(invalid("Invalid rotation keys or cutoff"));
                }
            } else if !admission.is_null() {
                return Err(invalid("Genesis contains an admission"));
            }
            let expected_boxes = if action.rotation() {
                next.keys().copied().collect::<Vec<_>>()
            } else {
                candidate.into_iter().collect()
            };
            let commitments = list(boxes)?;
            if commitments.len() != expected_boxes.len() {
                return Err(invalid("Handoff list does not match the roster"));
            }
            for (encoded_box, id) in commitments.iter().zip(expected_boxes) {
                let [address, hash] = tuple(encoded_box)?;
                if fixed::<32>(address)? != id {
                    return Err(invalid("Handoff address mismatch"));
                }
                let prior_roster =
                    predecessor.ok_or_else(|| invalid("Missing handoff predecessor"))?;
                roster.handoffs.insert(
                    (epoch, id),
                    (
                        HandoffScope {
                            group,
                            epoch,
                            revision,
                            device: id,
                            prior_roster,
                            recipient: next[&id].seal,
                        },
                        fixed(hash)?,
                    ),
                );
            }
            let recovery = if confirmed.is_null() {
                None
            } else {
                let old = prior
                    .filter(|_| action == Action::Recover)
                    .ok_or_else(|| invalid("Recovery confirmation outside a recovery rotation"))?;
                let [frozen_value, floor_value, approval] = tuple(confirmed)?;
                let frozen = heads(frozen_value)?;
                for head in &frozen {
                    roster.verify_replacement_head(*head)?;
                }
                let floor = (!floor_value.is_null())
                    .then(|| Clock::parse(floor_value))
                    .transpose()?;
                if floor.is_some_and(|clock| clock.device != author || clock.counter != 0)
                    || frozen.iter().any(|head| head.dot.epoch != old.epoch)
                    || !cutoff.iter().all(|head| {
                        frozen.iter().any(|limit| {
                            head.dot.device == limit.dot.device
                                && (head.dot.seq < limit.dot.seq || head == limit)
                        })
                    })
                {
                    return Err(invalid(
                        "Recovery cutoff or clock floor exceeds signed scope",
                    ));
                }
                verify(
                    &old.verifiers[3],
                    &array([
                        text("ararat-sync/v1/recovery"),
                        bytes(group),
                        bytes(old.hash),
                        uint(epoch),
                        frozen_value.clone(),
                        array(cutoff.iter().map(Head::value)),
                        bytes(base),
                        floor_value.clone(),
                    ]),
                    &fixed(approval)?,
                )?;
                Some(Recovery { frozen, floor })
            };
            roster.revisions.push(Revision {
                epoch,
                hash: digest(encoded),
                base,
                cutoff,
                members: next,
                verifiers,
                predecessor,
                author,
                replacement,
                recovery,
            });
        }
        Ok(roster)
    }

    pub fn removal_candidates(&self, named: &[Device], initiator: Device) -> Result<Vec<Device>> {
        if named.contains(&initiator) {
            return Err(invalid("Removal must preserve the initiator"));
        }
        let mut reached: BTreeSet<_> = named
            .iter()
            .copied()
            .chain(
                self.admissions
                    .iter()
                    .filter(|(_, (_, sponsor))| sponsor.is_none())
                    .map(|(id, _)| *id),
            )
            .collect();
        let mut ordered: Vec<_> = self.admissions.iter().collect();
        ordered.sort_by_key(|(_, (revision, _))| *revision);
        for (id, (_, parent)) in ordered {
            if parent.is_some_and(|parent| reached.contains(&parent)) {
                reached.insert(*id);
            }
        }
        Ok(self
            .tip()
            .members
            .keys()
            .filter(|id| **id != initiator && reached.contains(*id))
            .copied()
            .collect())
    }

    pub fn admission_revision(&self, device: &Device) -> Option<u64> {
        if *device == digest(&self.genesis_key) {
            Some(1)
        } else {
            self.admissions.get(device).map(|p| p.0)
        }
    }

    pub fn admission_hash(&self, device: &Device) -> Option<Digest> {
        self.admission_revision(device).and_then(|revision| self.revision(revision).ok()).map(|entry| entry.hash)
    }

    pub fn active_devices(&self) -> Vec<(Device, u64)> {
        self.tip().members.keys()
            .filter_map(|id| self.admission_revision(id).map(|revision| (*id, revision)))
            .collect()
    }

    pub fn admitted_by_recovery(&self, id: &Device) -> bool {
        self.admissions.get(id).is_some_and(|(_, sponsor)| sponsor.is_none())
    }

    pub fn open_handoff(
        &self,
        epoch: u64,
        device: &Device,
        secret: &[u8; 32],
        raw: &[u8],
    ) -> Result<Zeroizing<[[u8; 32]; 3]>> {
        let (scope, hash) = self
            .handoffs
            .get(&(epoch, *device))
            .ok_or_else(|| invalid("No signed handoff for this recipient"))?;
        let payload = open_handoff(*scope, secret, raw, hash)?;
        if payload[2] != self.genesis_key {
            return Err(invalid("Handoff does not name the pinned genesis key"));
        }
        Ok(payload)
    }

    pub(super) fn tip(&self) -> &Revision {
        self.revisions.last().expect("verified roster")
    }

    pub(super) fn revision(&self, revision: u64) -> Result<&Revision> {
        revision
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.revisions.get(index))
            .ok_or_else(|| invalid("Unknown roster revision"))
    }

    pub(super) fn read_key(&self, revision: &Revision) -> Device {
        revision.verifiers[1]
    }

    pub(super) fn epoch_cutoff(&self, epoch: u64) -> &[Head] {
        self.revisions
            .iter()
            .find(|revision| revision.epoch == epoch.saturating_add(1))
            .map_or(&[], |revision| &revision.cutoff)
    }

    pub(super) fn verify_replacement_head(&self, head: Head) -> Result<()> {
        let final_head = self
            .revisions
            .iter()
            .filter(|revision| revision.epoch == head.dot.epoch)
            .find_map(|revision| {
                revision
                    .replacement
                    .filter(|(device, _)| *device == head.dot.device)
                    .map(|(_, final_head)| final_head)
            });
        if final_head.is_some_and(|limit| {
            limit.is_none_or(|limit| {
                head.dot.seq > limit.dot.seq || head.dot.seq == limit.dot.seq && head != limit
            })
        }) {
            return Err(invalid(
                "Stream exceeds or contradicts the signed replacement final head",
            ));
        }
        Ok(())
    }

    pub(super) fn row_member(&self, epoch: u64, id: Device) -> Result<(Device, Group)> {
        let member = self.revisions.iter()
            .filter(|r| r.epoch == epoch)
            .find_map(|r| r.members.get(&id))
            .ok_or_else(|| invalid("Unauthorized state writer"))?;
        let hash = self.admission_hash(&id).ok_or_else(|| invalid("Unknown state writer"))?;
        Ok((member.sign, hash[..16].try_into().unwrap()))
    }

    pub(super) fn author_in_epoch(&self, epoch: u64, device: &Device) -> bool {
        self.revisions
            .iter()
            .any(|revision| revision.epoch == epoch && revision.members.contains_key(device))
    }

    pub(super) fn historical_clock_allowed(&self, epoch: u64, through: u64) -> bool {
        self.revisions.iter().any(|revision| {
            revision.epoch > epoch
                && revision.epoch <= through
                && revision
                    .recovery
                    .as_ref()
                    .is_some_and(|r| r.floor.is_some())
        })
    }
}
