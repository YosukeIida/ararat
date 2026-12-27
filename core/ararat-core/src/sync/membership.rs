use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use bip39::{Language, Mnemonic};
use zeroize::Zeroizing;

use super::{
    Result,
    crypto::{self, Epoch, HandoffScope, digest, public_key, sign, verify},
    invalid,
    merge::LogState,
    roster::{Member, RecoveryApproval, Roster},
    snapshot::{self, Snapshot},
    wire::*,
};

pub struct DeviceKeys {
    pub signing: Zeroizing<[u8; 32]>,
    pub sealing: Zeroizing<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub id: Device,
    pub sign: Device,
    pub seal: Device,
}

impl Candidate {
    pub fn admitted(&self, roster: &Roster) -> Result<bool> {
        let Some(member) = roster.tip().members.get(&self.id) else { return Ok(false); };
        if member.sign != self.sign || member.seal != self.seal {
            return Err(invalid("Recovery candidate keys disagree with the signed roster"));
        }
        Ok(true)
    }

    pub fn value(self) -> Value {
        array([bytes(self.id), bytes(self.sign), bytes(self.seal)])
    }

    pub fn parse(value: &Value) -> Result<Self> {
        let [id, key, seal] = tuple(value)?;
        let candidate = Self {
            id: fixed(id)?,
            sign: fixed(key)?,
            seal: fixed(seal)?,
        };
        if digest(&candidate.sign) != candidate.id {
            return Err(invalid("Candidate key does not match its device ID"));
        }
        Ok(candidate)
    }
}

impl DeviceKeys {
    pub fn generate() -> Result<Self> {
        Ok(Self {
            signing: Zeroizing::new(crypto::random()?),
            sealing: Zeroizing::new(crypto::random()?),
        })
    }

    pub fn candidate(&self) -> Result<Candidate> {
        let sign = public_key(&self.signing);
        Ok(Candidate {
            id: digest(&sign),
            sign,
            seal: crypto::sealing_public(&self.sealing)?,
        })
    }

    pub fn admit(&self, anchor: &AdmissionTarget, rendezvous: Option<Group>) -> Result<Admission> {
        let candidate = self.candidate()?;
        Ok(Admission {
            candidate,
            rendezvous,
            proof: sign(&self.signing, &anchor.message(candidate, rendezvous)?),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperatorStatement {
    pub kind: OperatorAction,
    pub origin: String,
    pub generation: Group,
    pub group: Group,
    pub roster: Option<Digest>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperatorAction {
    Provision,
    Retire,
}

impl OperatorStatement {
    pub fn parse(raw: &[u8]) -> Result<Self> {
        let value = decode(raw, 4096)?;
        let [tag, origin, generation, group, roster] = tuple(&value)?;
        let kind = match string(tag)? {
            "ararat-sync/v1/provision" => OperatorAction::Provision,
            "ararat-sync/v1/retire" => OperatorAction::Retire,
            _ => return Err(invalid("Unknown operator action")),
        };
        let origin = string(origin)?.to_owned();
        super::transport::validate_origin(&origin)?;
        let roster = maybe_fixed(roster)?;
        if kind == OperatorAction::Provision && roster.is_none() {
            return Err(invalid("Provisioning needs a genesis hash"));
        }
        Ok(Self {
            kind,
            origin,
            generation: fixed(generation)?,
            group: fixed(group)?,
            roster,
        })
    }

    pub fn value(&self) -> Value {
        let tag = match self.kind {
            OperatorAction::Provision => "ararat-sync/v1/provision",
            OperatorAction::Retire => "ararat-sync/v1/retire",
        };
        array([
            text(tag),
            text(&self.origin),
            bytes(self.generation),
            bytes(self.group),
            optional(self.roster),
        ])
    }

    pub fn sign(&self, seed: &[u8; 32]) -> [u8; 64] {
        sign(seed, &self.value())
    }

    pub fn verify(&self, operator: &Device, signature: &[u8; 64]) -> Result<()> {
        verify(operator, &self.value(), signature)
    }

    pub fn import_signature(&self, operator: &Device, raw: &[u8]) -> Result<[u8; 64]> {
        let proof = decode(raw, 4096)?;
        let [statement, signature] = tuple(&proof)?;
        if *statement != self.value() {
            return Err(invalid("Operator signature is for a different request"));
        }
        let signature = fixed(signature)?;
        self.verify(operator, &signature)?;
        Ok(signature)
    }

    pub(super) fn provision_tuple(&self, signature: &[u8; 64]) -> Value {
        array([
            text(&self.origin),
            bytes(self.generation),
            bytes(self.group),
            optional(self.roster),
            bytes(signature),
        ])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdmissionTarget {
    pub group: Group,
    pub genesis: Device,
    pub epoch: u64,
    pub revision: u64,
    pub hash: Digest,
}

impl AdmissionTarget {
    pub fn current(epoch: &Epoch) -> Self {
        Self {
            group: epoch.group(),
            genesis: epoch.roster().genesis_key,
            epoch: epoch.epoch(),
            revision: epoch.revision(),
            hash: epoch.roster_tip(),
        }
    }

    pub fn value(self) -> Value {
        array([
            bytes(self.group),
            bytes(self.genesis),
            uint(self.epoch),
            uint(self.revision),
            bytes(self.hash),
        ])
    }

    pub fn parse(value: &Value) -> Result<Self> {
        let [group, genesis, epoch, revision, hash] = tuple(value)?;
        Ok(Self {
            group: fixed(group)?,
            genesis: fixed(genesis)?,
            epoch: natural(epoch)?,
            revision: natural(revision)?,
            hash: fixed(hash)?,
        })
    }

    pub fn still_admitted(&self, keys: &DeviceKeys, roster: &Roster) -> Result<bool> {
        let pinned = roster.revision(self.revision)?;
        let tip = roster.tip();
        if self.group != roster.group
            || self.genesis != roster.genesis_key
            || pinned.hash != self.hash
            || pinned.epoch != self.epoch
        {
            return Err(invalid(
                "Admission handoff is outside the confirmed lineage",
            ));
        }
        let candidate = keys.candidate()?;
        let joined = roster
            .admission_revision(&candidate.id)
            .ok_or_else(|| invalid("Candidate is missing from roster"))?;
        if self.revision.checked_add(1) != Some(joined) {
            return Err(invalid(
                "Candidate was not admitted at the confirmed revision",
            ));
        }
        Ok(tip.members.contains_key(&candidate.id))
    }

    pub fn open_handoff(
        &self,
        keys: &DeviceKeys,
        roster: &Roster,
        encoded: &[u8],
    ) -> Result<EpochSecrets> {
        if !self.still_admitted(keys, roster)? {
            return Err(invalid("Signed roster no longer admits this device"));
        }
        let candidate = keys.candidate()?;
        let tip = roster.tip();
        let opened = roster.open_handoff(tip.epoch, &candidate.id, &keys.sealing, encoded)?;
        if opened[2] != self.genesis {
            return Err(invalid("Handoff supplies a different genesis key"));
        }
        let secrets = EpochSecrets {
            content: Zeroizing::new(opened[1]),
            recovery: Zeroizing::new(opened[0]),
        };
        if secrets.verifiers(self.group, tip.epoch) != tip.verifiers[..4] {
            return Err(invalid("Handoff keys do not match the signed verifiers"));
        }
        Ok(secrets)
    }

    fn message(self, candidate: Candidate, rendezvous: Option<Group>) -> Result<Value> {
        let next = self
            .revision
            .checked_add(1)
            .ok_or_else(|| invalid("Roster revision exhausted"))?;
        Ok(array([
            text("ararat-sync/v1/admit"),
            bytes(self.group),
            bytes(self.hash),
            uint(next),
            optional(rendezvous),
            bytes(candidate.id),
            bytes(candidate.sign),
            bytes(candidate.seal),
        ]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admission {
    pub candidate: Candidate,
    pub rendezvous: Option<Group>,
    pub proof: [u8; 64],
}

impl Admission {
    pub fn value(self) -> Value {
        array([
            bytes(self.candidate.id),
            optional(self.rendezvous),
            bytes(self.proof),
        ])
    }

    pub fn check(self, at: AdmissionTarget) -> Result<()> {
        Candidate::parse(&self.candidate.value())?;
        verify(
            &self.candidate.sign,
            &at.message(self.candidate, self.rendezvous)?,
            &self.proof,
        )
    }
}

pub struct EpochSecrets {
    pub content: Zeroizing<[u8; 32]>,
    pub recovery: Zeroizing<[u8; 32]>,
}

impl EpochSecrets {
    pub fn generate() -> Result<Self> {
        Ok(Self {
            content: Zeroizing::new(crypto::random()?),
            recovery: Zeroizing::new(crypto::random()?),
        })
    }

    pub fn phrase(&self) -> Result<Zeroizing<String>> {
        let phrase = Mnemonic::from_entropy_in(Language::English, self.recovery.as_ref())
            .map_err(|_| invalid("Invalid recovery entropy"))?;
        Ok(Zeroizing::new(phrase.to_string()))
    }

    pub fn entropy(phrase: &str) -> Result<Zeroizing<[u8; 32]>> {
        let mnemonic = Mnemonic::parse_in(Language::English, phrase)
            .map_err(|_| invalid("Invalid English recovery phrase"))?;
        let (entropy, len) = mnemonic.to_entropy_array();
        let entropy = Zeroizing::new(entropy);
        if len != 32 {
            return Err(invalid("Recovery requires 24 words"));
        }
        Ok(Zeroizing::new(entropy[..len].try_into().unwrap()))
    }

    pub(super) fn recovery_key(recovery: &[u8; 32], purpose: &str) -> Zeroizing<[u8; 32]> {
        crypto::derive(recovery, b"ararat-sync/v1/recovery", array([text(purpose)]))
    }

    pub fn locator(recovery: &[u8; 32]) -> Digest {
        *Self::recovery_key(recovery, "locator")
    }

    pub(super) fn verifiers(&self, group: Group, epoch: u64) -> [Digest; 4] {
        [
            Self::locator(&self.recovery),
            public_key(&crypto::epoch_key(&self.content, group, epoch, "relay")),
            public_key(&Self::recovery_key(&self.recovery, "read")),
            public_key(&Self::recovery_key(&self.recovery, "admit")),
        ]
    }

    fn capsule_aad(recovery: &[u8; 32], group: Group, epoch: u64) -> Vec<u8> {
        encode(&array([
            text("ararat-sync/v1/capsule-3"),
            bytes(Self::locator(recovery)),
            bytes(group),
            uint(epoch),
        ]))
    }

    fn capsule(&self, group: Group, epoch: u64, genesis: Device) -> Result<Vec<u8>> {
        let nonce = crypto::random()?;
        let mut plain = Zeroizing::new(vec![0x82, 0x58, 0x20]);
        plain.extend_from_slice(self.content.as_ref());
        plain.extend_from_slice(&[0x58, 0x20]);
        plain.extend_from_slice(&genesis);
        let sealed = crypto::encrypt(
            &Self::recovery_key(&self.recovery, "seal"),
            &nonce,
            &crypto::pad(&plain, 1024)?,
            &Self::capsule_aad(&self.recovery, group, epoch),
        )?;
        Ok(encode(&array([bytes(nonce), bytes(sealed)])))
    }
}

pub struct Genesis {
    pub request: OperatorStatement,
    pub roster: Vec<u8>,
    pub snapshot: Snapshot,
    pub capsule: Vec<u8>,
    pub keys: DeviceKeys,
    pub secrets: EpochSecrets,
}

fn signed_roster(statement: Value, role: &str, id: Device, seed: &[u8; 32]) -> Vec<u8> {
    let signer = array([text(role), bytes(id)]);
    let signature = sign(
        seed,
        &array([
            text("ararat-sync/v1/roster"),
            statement.clone(),
            signer.clone(),
        ]),
    );
    encode(&array([statement, signer, bytes(signature)]))
}

struct RevisionDraft<'a> {
    group: Group,
    generation: Group,
    epoch: u64,
    revision: u64,
    prior: Option<Digest>,
    action: &'static str,
    members: &'a BTreeMap<Device, Member>,
    verifiers: [Digest; 5],
    boxes: &'a BTreeMap<Device, Vec<u8>>,
    base: Digest,
    cutoff: &'a [Head],
    admission: Value,
    recovery: Value,
}

impl RevisionDraft<'_> {
    fn value(self) -> Value {
        let [locator, read, recovery_read, admit, cap] = self.verifiers;
        array([
            uint(1),
            bytes(self.group),
            bytes(self.generation),
            uint(self.epoch),
            uint(self.revision),
            optional(self.prior),
            text(self.action),
            array(
                self.members
                    .iter()
                    .map(|(id, member)| array([bytes(id), bytes(member.sign), bytes(member.seal)])),
            ),
            bytes(locator),
            bytes(read),
            bytes(recovery_read),
            bytes(admit),
            bytes(cap),
            array(
                self.boxes
                    .iter()
                    .map(|(id, value)| array([bytes(id), bytes(digest(value))])),
            ),
            array([bytes(self.base), array(self.cutoff.iter().map(Head::value))]),
            self.admission,
            self.recovery,
        ])
    }
}

impl Genesis {
    pub fn generate(origin: String, generation: Group) -> Result<Self> {
        super::transport::validate_origin(&origin)?;
        let group = crypto::random()?;
        let keys = DeviceKeys::generate()?;
        let secrets = EpochSecrets::generate()?;
        let device = keys.candidate()?;
        let snapshot =
            snapshot::seal_genesis(group, &secrets.content, crypto::random()?, &keys.signing)?;
        let capsule = secrets.capsule(group, 1, device.sign)?;
        let [locator, read, recovery_read, admit] = secrets.verifiers(group, 1);
        let roster = signed_roster(
            RevisionDraft {
                group,
                generation,
                epoch: 1,
                revision: 1,
                prior: None,
                action: "create",
                members: &BTreeMap::from([(
                    device.id,
                    Member {
                        sign: device.sign,
                        seal: device.seal,
                    },
                )]),
                verifiers: [locator, read, recovery_read, admit, digest(&capsule)],
                boxes: &BTreeMap::new(),
                base: digest(&snapshot.manifest),
                cutoff: &[],
                admission: Value::Null,
                recovery: Value::Null,
            }
            .value(),
            "device",
            device.id,
            &keys.signing,
        );
        let request = OperatorStatement {
            kind: OperatorAction::Provision,
            origin,
            generation,
            group,
            roster: Some(digest(&roster)),
        };
        Ok(Self {
            request,
            roster,
            snapshot,
            capsule,
            keys,
            secrets,
        })
    }

    pub fn epoch(&self) -> Result<Epoch> {
        Epoch::verify_roster(
            std::slice::from_ref(&self.roster),
            self.request.group,
            self.request.generation,
            self.keys.candidate()?.sign,
            &self.secrets.content,
        )
    }

    pub fn resume_creation(
        body: &[u8], operator: &Device, keys: DeviceKeys, secrets: EpochSecrets, target_origin: String,
    ) -> Result<Self> {
        let value = decode(body, LOG_LIMIT)?;
        let [roster, proof, manifest, chunk, capsule] = tuple(&value)?;
        let [origin, generation, group, hash, signature] = tuple(proof)?;
        let mut request = OperatorStatement {
            kind: OperatorAction::Provision,
            origin: string(origin)?.to_owned(),
            generation: fixed(generation)?,
            group: fixed(group)?,
            roster: Some(fixed(hash)?),
        };
        request.verify(operator, &fixed(signature)?)?;
        super::transport::validate_origin(&target_origin)?;
        request.origin = target_origin;
        let roster = binary(roster)?.to_vec();
        if request.roster != Some(digest(&roster)) {
            return Err(invalid("The approved group changed."));
        }
        let snapshot = Snapshot {
            manifest: binary(manifest)?.to_vec(),
            chunks: vec![binary(chunk)?.to_vec()],
        };
        let genesis = Self { request, roster, snapshot, capsule: binary(capsule)?.to_vec(), keys, secrets };
        let epoch = genesis.epoch()?;
        if !epoch.can_mark_initial_ready(genesis.keys.candidate()?.id) {
            return Err(invalid("The creator changed."));
        }
        Ok(genesis)
    }

    pub fn create_body(&self, operator: &Device, signature: &[u8; 64]) -> Result<Vec<u8>> {
        self.request.verify(operator, signature)?;
        let [chunk] = self.snapshot.chunks.as_slice() else {
            return Err(invalid("Genesis snapshot must have one chunk"));
        };
        Ok(encode(&array([
            bytes(&self.roster),
            self.request.provision_tuple(signature),
            bytes(&self.snapshot.manifest),
            bytes(chunk),
            bytes(&self.capsule),
        ])))
    }
}

pub struct RecoveryOffer {
    pub group: Group,
    pub epoch: u64,
    pub tip: Digest,
    pub claimed_revision: u64,
    pub genesis: Device,
    pub secrets: EpochSecrets,
    capsule_hash: Digest,
}

#[derive(serde::Serialize, serde::Deserialize, zeroize::ZeroizeOnDrop)]
pub struct RecoveryAuthorization {
    group: Group,
    epoch: u64,
    revision: u64,
    tip: Digest,
    pub(super) entropy: [u8; 32],
}

impl RecoveryOffer {
    pub fn authorization(&self) -> RecoveryAuthorization {
        RecoveryAuthorization {
            group: self.group, epoch: self.epoch, revision: self.claimed_revision,
            tip: self.tip, entropy: *self.secrets.recovery,
        }
    }

    pub fn open(recovery: Zeroizing<[u8; 32]>, raw: &[u8]) -> Result<Self> {
        let value = decode(raw, 2048)?;
        let [group, epoch, tip, capsule, revision] = tuple(&value)?;
        let group = fixed(group)?;
        let epoch = natural(epoch)?;
        let capsule = binary(capsule)?;
        let encoded = decode(capsule, 1200)?;
        let [nonce, sealed] = tuple(&encoded)?;
        let sealed = binary(sealed)?;
        if sealed.len() != 1040 {
            return Err(invalid("Invalid capsule length"));
        }
        let plain = crypto::decrypt(
            &EpochSecrets::recovery_key(&recovery, "seal"),
            &fixed(nonce)?,
            sealed,
            &EpochSecrets::capsule_aad(&recovery, group, epoch),
        )
        .map_err(|_| {
            invalid("This Mac could not open the group's recovery data. Update Ararat on all your Macs, then try again.")
        })?;
        let plain = crypto::unpad(&plain)?;
        if plain.len() != 69 || plain[..3] != [0x82, 0x58, 0x20] || plain[35..37] != [0x58, 0x20] {
            return Err(invalid("Invalid capsule plaintext"));
        }
        Ok(Self {
            group,
            epoch,
            tip: fixed(tip)?,
            claimed_revision: natural(revision)?,
            genesis: plain[37..].try_into().unwrap(),
            secrets: EpochSecrets {
                content: Zeroizing::new(plain[3..35].try_into().unwrap()),
                recovery,
            },
            capsule_hash: digest(capsule),
        })
    }

    pub fn verify_roster(&self, generation: Group, entries: &[Vec<u8>]) -> Result<Epoch> {
        let roster = Arc::new(Roster::verify(
            entries,
            self.group,
            generation,
            self.genesis,
        )?);
        let tip = roster.tip();
        if roster.revisions.len() as u64 != self.claimed_revision
            || tip.hash != self.tip
            || tip.epoch != self.epoch
            || tip.verifiers[4] != self.capsule_hash
            || tip.verifiers[..4] != self.secrets.verifiers(self.group, self.epoch)
        {
            return Err(invalid("Recovery capsule and verified roster disagree"));
        }
        Epoch::from_roster(roster, self.epoch, &self.secrets.content)
    }
}

impl RecoveryAuthorization {
    pub(super) fn locator(&self) -> Digest { EpochSecrets::locator(&self.entropy) }
    pub(super) fn admit_seed(&self) -> Zeroizing<[u8; 32]> { EpochSecrets::recovery_key(&self.entropy, "admit") }
    pub(super) fn scope(&self) -> (Group, u64, u64, Digest) { (self.group, self.epoch, self.revision, self.tip) }
}

pub struct Proposal {
    pub roster: Vec<u8>,
    pub boxes: BTreeMap<Device, Vec<u8>>,
    pub rotation: Option<Rotation>,
}

pub struct Rotation {
    pub lease: Group,
    pub snapshot: Snapshot,
    pub capsule: Vec<u8>,
    pub secrets: EpochSecrets,
}

impl Proposal {
    pub fn replace(
        epoch: &Epoch, secrets: &EpochSecrets, old: &DeviceKeys, new: &DeviceKeys,
        final_head: Option<Head>,
    ) -> Result<Self> {
        let target = AdmissionTarget::current(epoch);
        let candidate = new.candidate()?;
        let boxed = handoff(target, target.epoch, target.revision + 1, candidate.id, candidate.seal, secrets)?;
        let roster = epoch.roster().self_replacement(&old.signing, &new.signing, super::roster::Replacement {
            seal: candidate.seal, final_head, handoff_hash: digest(&boxed),
        })?;
        Ok(Self { roster, boxes: BTreeMap::from([(candidate.id, boxed)]), rotation: None })
    }

    pub fn rotate(request: DeviceRotation<'_>) -> Result<Self> {
        let DeviceRotation { epoch, author, selection, lease, snapshot_id, cut } = request;
        let initiator = author.candidate()?.id;
        let (members, _) = Self::survivors(epoch, initiator, selection)?;
        let secrets = EpochSecrets::generate()?;
        let snapshot = snapshot::seal_rotation(epoch, cut, &secrets.content, snapshot_id, &author.signing, None)?;
        let (mut proposal, capsule) = Self::rotation_roster(epoch, &author.signing, &members,
            &secrets, digest(&snapshot.manifest), &cut.heads())?;
        proposal.rotation = Some(Rotation { lease, snapshot, capsule, secrets });
        Ok(proposal)
    }

    pub(super) fn survivors(
        epoch: &Epoch, initiator: Device, selection: RecoverySelection<'_>,
    ) -> Result<(BTreeMap<Device, Member>, Vec<Device>)> {
        epoch.latest_key(&initiator)?;
        let mut members = epoch.roster().tip().members.clone();
        if selection.lost.iter().any(|id| !members.contains_key(id)) {
            return Err(invalid("Removal must name an active device"));
        }
        let removals = epoch.roster().removal_candidates(selection.lost, initiator)?;
        if selection.keep.iter().any(|id| !removals.contains(id) || selection.lost.contains(id)) {
            return Err(invalid("Kept device is outside the confirmed removal choices"));
        }
        members.retain(|id, _| !removals.contains(id) || selection.keep.contains(id));
        Ok((members, removals))
    }

    pub(super) fn rotation_roster(
        epoch: &Epoch, seed: &Digest, members: &BTreeMap<Device, Member>,
        secrets: &EpochSecrets, base: Digest, cutoff: &[Head],
    ) -> Result<(Self, Vec<u8>)> {
        let initiator = digest(&public_key(seed));
        if !members.contains_key(&initiator) {
            return Err(invalid("Rotation must preserve its sponsor"));
        }
        Self::rotation_entry(epoch, members, secrets, base, cutoff, ("rotate", "device", initiator), seed, Value::Null)
    }

    pub(super) fn recovery_members(
        epoch: &Epoch, candidate: Candidate, selection: RecoverySelection<'_>,
    ) -> Result<(BTreeMap<Device, Member>, Vec<Device>)> {
        let mut members = epoch.roster().tip().members.clone();
        if selection.lost.is_empty() || selection.lost.iter().any(|id| !members.contains_key(id))
            || epoch.roster().admission_revision(&candidate.id).is_some()
        {
            return Err(invalid("Recovery requires an active lost device and a new candidate"));
        }
        let removals = epoch.roster().removal_candidates(selection.lost, candidate.id)?;
        if selection.keep.iter().any(|id| !removals.contains(id) || selection.lost.contains(id)) {
            return Err(invalid("Invalid recovery selection"));
        }
        members.retain(|id, _| !removals.contains(id) || selection.keep.contains(id));
        members.insert(candidate.id, Member { sign: candidate.sign, seal: candidate.seal });
        if members.len() > MAX_MEMBERS {
            return Err(invalid("Recovery requires a free device slot"));
        }
        Ok((members, removals))
    }

    pub(super) fn recovery_entry(
        epoch: &Epoch, members: &BTreeMap<Device, Member>, secrets: &EpochSecrets,
        base: Digest, keys: &DeviceKeys, auth: &RecoveryAuthorization,
    ) -> Result<(Self, Vec<u8>)> {
        let admission = keys.admit(&AdmissionTarget::current(epoch), None)?;
        let seed = auth.admit_seed();
        Self::rotation_entry(epoch, members, secrets, base, &[], ("recover-rotate", "recovery", public_key(&seed)), &seed, admission.value())
    }

    fn rotation_entry(
        epoch: &Epoch, members: &BTreeMap<Device, Member>, secrets: &EpochSecrets,
        base: Digest, cutoff: &[Head], (action, role, signer): (&'static str, &'static str, Device), seed: &Digest, admission: Value,
    ) -> Result<(Self, Vec<u8>)> {
        let target = AdmissionTarget::current(epoch);
        let next_epoch = target.epoch.checked_add(1).ok_or_else(|| invalid("Epoch exhausted"))?;
        let next_revision = target.revision + 1;
        let capsule = secrets.capsule(target.group, next_epoch, target.genesis)?;
        let boxes = members.iter().map(|(id, member)| Ok((
            *id, handoff(target, next_epoch, next_revision, *id, member.seal, secrets)?,
        ))).collect::<Result<BTreeMap<_, _>>>()?;
        let [locator, read, recovery_read, admit] = secrets.verifiers(target.group, next_epoch);
        let roster = signed_roster(
            RevisionDraft {
                group: target.group, generation: epoch.generation(), epoch: next_epoch, revision: next_revision,
                prior: Some(target.hash), action, members,
                verifiers: [locator, read, recovery_read, admit, digest(&capsule)], boxes: &boxes,
                base, cutoff, admission, recovery: Value::Null,
            }.value(),
            role, signer, seed,
        );
        Ok((Self { roster, boxes, rotation: None }, capsule))
    }

    pub(super) fn handoffs(&self) -> Value {
        array(self.boxes.iter().map(|(id, data)| array([bytes(id), bytes(data)])))
    }

    pub fn value(&self) -> Value {
        let (lease, manifest, capsule) =
            self.rotation
                .as_ref()
                .map_or((Value::Null, Value::Null, Value::Null), |rotation| {
                    (
                        bytes(rotation.lease),
                        bytes(&rotation.snapshot.manifest),
                        bytes(&rotation.capsule),
                    )
                });
        array([
            bytes(&self.roster),
            self.handoffs(),
            lease,
            manifest,
            capsule,
        ])
    }

    pub fn add(
        epoch: &Epoch,
        secrets: &EpochSecrets,
        admission: Admission,
        pair_sponsor: Option<&DeviceKeys>,
    ) -> Result<Self> {
        let target = AdmissionTarget::current(epoch);
        admission.check(target)?;
        let old = epoch.roster().revision(epoch.revision())?;
        if old.verifiers[..4] != secrets.verifiers(target.group, target.epoch)
            || old.members.len() >= MAX_MEMBERS
            || epoch
                .roster()
                .admission_revision(&admission.candidate.id)
                .is_some()
        {
            return Err(invalid("Candidate cannot be admitted into this roster"));
        }
        let recovery_seed = EpochSecrets::recovery_key(&secrets.recovery, "admit");
        let (role, signer, seed) = match pair_sponsor {
            Some(keys) if admission.rendezvous.is_some() => {
                let sponsor = keys.candidate()?;
                epoch.latest_key(&sponsor.id)?;
                ("device", sponsor.id, &*keys.signing)
            }
            None if admission.rendezvous.is_none() => {
                ("recovery", public_key(&recovery_seed), &*recovery_seed)
            }
            _ => return Err(invalid("Admission method does not match its reservation")),
        };
        let mut members = old.members.clone();
        let candidate = admission.candidate;
        members.insert(
            candidate.id,
            Member {
                sign: candidate.sign,
                seal: candidate.seal,
            },
        );
        let next = target.revision + 1;
        let boxed = handoff(
            target,
            target.epoch,
            next,
            candidate.id,
            candidate.seal,
            secrets,
        )?;
        let boxes = BTreeMap::from([(candidate.id, boxed)]);
        let roster = signed_roster(
            RevisionDraft {
                group: target.group,
                generation: epoch.generation(),
                epoch: target.epoch,
                revision: next,
                prior: Some(target.hash),
                action: "add",
                members: &members,
                verifiers: old.verifiers,
                boxes: &boxes,
                base: epoch.base(),
                cutoff: epoch.cutoff(),
                admission: admission.value(),
                recovery: Value::Null,
            }
            .value(),
            role,
            signer,
            seed,
        );
        Ok(Self {
            roster,
            boxes,
            rotation: None,
        })
    }

    pub fn recover_rotate(request: RecoveryRotation<'_>) -> Result<Self> {
        let RecoveryRotation {
            epoch,
            secrets,
            candidate,
            selection,
            lease,
            snapshot_id,
            cut,
            frozen,
            floor,
        } = request;
        let target = AdmissionTarget::current(epoch);
        let old = epoch.roster().revision(epoch.revision())?;
        let admitted = candidate.admit(&target, None)?;
        if epoch
            .roster()
            .admission_revision(&admitted.candidate.id)
            .is_some()
            || old.verifiers[..4] != secrets.verifiers(target.group, target.epoch)
        {
            return Err(invalid(
                "Recovery candidate or phrase is outside the verified roster",
            ));
        }
        let named: BTreeSet<_> = selection.lost.iter().copied().collect();
        if named.is_empty() || named.iter().any(|id| !old.members.contains_key(id)) {
            return Err(invalid("Recovery must name an active lost device"));
        }
        let removals: BTreeSet<_> = epoch
            .roster()
            .removal_candidates(selection.lost, admitted.candidate.id)?
            .into_iter()
            .collect();
        if selection
            .keep
            .iter()
            .any(|id| !removals.contains(id) || named.contains(id))
        {
            return Err(invalid(
                "Kept device is outside the confirmed recovery choices",
            ));
        }
        if floor.is_some_and(|value| value.device != admitted.candidate.id || value.counter != 0) {
            return Err(invalid("Invalid recovery clock floor"));
        }
        let new_secrets = EpochSecrets::generate()?;
        let next_epoch = target
            .epoch
            .checked_add(1)
            .ok_or_else(|| invalid("Epoch exhausted"))?;
        let next_revision = target.revision + 1;
        let snapshot = snapshot::seal_rotation(
            epoch,
            cut,
            &new_secrets.content,
            snapshot_id,
            &candidate.signing,
            floor,
        )?;
        let base = digest(&snapshot.manifest);
        let capsule = new_secrets.capsule(target.group, next_epoch, target.genesis)?;
        let mut members = old.members.clone();
        members.retain(|id, _| !removals.contains(id) || selection.keep.contains(id));
        let newcomer = admitted.candidate;
        members.insert(
            newcomer.id,
            Member {
                sign: newcomer.sign,
                seal: newcomer.seal,
            },
        );
        let boxes = members
            .iter()
            .map(|(id, member)| {
                Ok((
                    *id,
                    handoff(
                        target,
                        next_epoch,
                        next_revision,
                        *id,
                        member.seal,
                        &new_secrets,
                    )?,
                ))
            })
            .collect::<Result<BTreeMap<_, _>>>()?;
        let [locator, read, recovery_read, admit] = new_secrets.verifiers(target.group, next_epoch);
        let seed = EpochSecrets::recovery_key(&secrets.recovery, "admit");
        let cutoff = cut.heads();
        let approval = epoch.roster().sign_recovery(
            &RecoveryApproval {
                frozen: frozen.to_vec(),
                cutoff: cutoff.clone(),
                manifest: base,
                floor,
            },
            &seed,
        )?;
        let roster = signed_roster(
            RevisionDraft {
                group: target.group,
                generation: epoch.generation(),
                epoch: next_epoch,
                revision: next_revision,
                prior: Some(target.hash),
                action: "recover-rotate",
                members: &members,
                verifiers: [locator, read, recovery_read, admit, digest(&capsule)],
                boxes: &boxes,
                base,
                cutoff: &cutoff,
                admission: admitted.value(),
                recovery: approval,
            }
            .value(),
            "recovery",
            public_key(&seed),
            &seed,
        );
        Ok(Self {
            roster,
            boxes,
            rotation: Some(Rotation {
                lease,
                snapshot,
                capsule,
                secrets: new_secrets,
            }),
        })
    }
}

pub struct RecoverySelection<'a> {
    pub lost: &'a [Device],
    pub keep: &'a [Device],
}

pub struct RecoveryRotation<'a> {
    pub epoch: &'a Epoch,
    pub secrets: &'a EpochSecrets,
    pub candidate: &'a DeviceKeys,
    pub selection: RecoverySelection<'a>,
    pub lease: Group,
    pub snapshot_id: Group,
    pub cut: &'a LogState,
    pub frozen: &'a [Head],
    pub floor: Option<Clock>,
}

pub struct DeviceRotation<'a> {
    pub epoch: &'a Epoch,
    pub author: &'a DeviceKeys,
    pub selection: RecoverySelection<'a>,
    pub lease: Group,
    pub snapshot_id: Group,
    pub cut: &'a LogState,
}

fn handoff(
    target: AdmissionTarget,
    epoch: u64,
    revision: u64,
    device: Device,
    recipient: Device,
    secrets: &EpochSecrets,
) -> Result<Vec<u8>> {
    let payload = Zeroizing::new([*secrets.recovery, *secrets.content, target.genesis]);
    crypto::seal_handoff(
        HandoffScope {
            group: target.group,
            epoch,
            revision,
            device,
            prior_roster: target.hash,
            recipient,
        },
        &payload,
    )
}
