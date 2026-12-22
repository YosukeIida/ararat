mod sync_support;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use ararat_core::{
    model::{Op, ProfileName, Record, Workspace},
    storage::Store,
    sync::{
        Error, InitialRole, Publication, PublicationStep,
        catchup::{CatchUp, Staged},
        crypto::{Epoch, Sealed, digest, epoch_key, public_key},
        initial::{self, Choice, Choices, Resolution},
        membership::{
            AdmissionTarget, DeviceKeys, EpochSecrets, Genesis, Proposal, RecoveryOffer,
            RecoveryRotation, RecoverySelection,
        },
        merge::LogState,
        pairing::{Joiner, PairingPin, Sponsor},
        roster::Roster,
        snapshot::{self, Purpose, Snapshot},
        transport::{Client, Lease, Request, Response, Transport, base64url},
        wire::*,
    },
};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use sync_support::{
    CAPSULE, GENERATION, OLD_CAPSULE, OLD_PAIR, PAIR, PROFILE, capsule, capsule_aad,
    opaque_peer::{OpaqueJoiner, OpaqueSponsor},
    recovery_key, reopen, temporary,
};

const ORIGIN: &str = "https://ararat-sync.iodine2.net";
const NOW: u64 = 1_796_000_000_000;
const PAIRING_FAILED: &str = "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation.";
const CAPSULE_UNREADABLE: &str = "This Mac could not open the group's recovery data. Update Ararat on all your Macs, then try again.";

struct Relay {
    epoch: Arc<Epoch>,
    checkpoint: Snapshot,
    state: LogState,
    logs: Vec<Sealed>,
}

struct LocalRelay(Mutex<Relay>);

impl LocalRelay {
    fn lock(&self) -> std::sync::MutexGuard<'_, Relay> {
        self.0.lock().unwrap()
    }
}

impl Relay {
    fn store(&mut self, raw: &[u8]) -> Result<Head, Error> {
        let header = Header::parse(&decode(raw, LOG_LIMIT + 512)?.as_array().unwrap()[0])?;
        let opened = self.epoch.open(raw, &header.name)?;
        if let Some(batch) = self.state.admit(&self.epoch, opened, NOW)? {
            self.logs.push(Sealed {
                header,
                chain: batch.head.digest,
                raw: raw.to_vec(),
            });
            return Ok(batch.head);
        }
        let Coordinate::Log(seq) = header.coordinate else {
            unreachable!();
        };
        let chain = self.logs.iter().find(|log| log.raw == raw).unwrap().chain;
        Ok(Head {
            dot: Dot {
                epoch: header.epoch,
                device: header.device,
                seq,
            },
            digest: chain,
        })
    }

    fn response(&mut self, request: Request) -> Result<Vec<u8>, Error> {
        if request.method.as_str() == "PUT" {
            return Ok(encode(&self.store(&request.body)?.value()));
        }
        let (_, tail) = request
            .url
            .split_once("/epochs/")
            .ok_or_else(|| Error::new("unexpected endpoint".into()))?;
        let (_, route) = tail.split_once('/').unwrap();
        let checkpoint = digest(&self.checkpoint.manifest);
        if route == "blobs" {
            return Ok(encode(&array([
                array(self.state.heads().iter().map(Head::value)),
                bytes(self.epoch.roster_tip()),
                bytes(self.epoch.base()),
                bytes(checkpoint),
                array([]),
            ])));
        }
        if route == format!("snapshots/{}", base64url(&checkpoint)) {
            return Ok(self.checkpoint.manifest.clone());
        }
        if let Some(name) = route.strip_prefix("blobs/") {
            if let Some(blob) = self
                .logs
                .iter()
                .find(|log| base64url(&log.header.name) == name)
            {
                return Ok(blob.raw.clone());
            }
            for chunk in &self.checkpoint.chunks {
                let raw = decode(chunk, CHUNK_LIMIT + 512)?;
                let header = Header::parse(&raw.as_array().unwrap()[0])?;
                if base64url(&header.name) == name {
                    return Ok(chunk.clone());
                }
            }
            return Err(Error::new("unknown blob".into()));
        }
        if let Some(page) = sync_support::bulk::history_range(route, &self.logs) { return Ok(page); }
        let query = route.strip_prefix("blobs?device=").unwrap();
        let (device, rest) = query.split_once("&after=").unwrap();
        let after: u64 = rest.split_once('&').unwrap().0.parse().unwrap();
        let matching: Vec<_> = self
            .logs
            .iter()
            .filter(|log| base64url(&log.header.device) == device)
            .map(|log| {
                let Coordinate::Log(seq) = log.header.coordinate else {
                    unreachable!();
                };
                (
                    seq,
                    array([uint(seq), bytes(log.header.name), bytes(log.chain)]),
                )
            })
            .collect();
        let head = matching.last().map_or_else(
            || array([uint(0), Value::Null, Value::Null]),
            |(_, row)| row.clone(),
        );
        Ok(encode(&array([
            head,
            array(
                matching
                    .into_iter()
                    .filter(|(seq, _)| *seq > after)
                    .take(32)
                    .map(|(_, row)| row),
            ),
        ])))
    }

    fn lease(&self, id: Group) -> Lease {
        Lease {
            id,
            expires: NOW / 1000 + 10,
            checkpoint: digest(&self.checkpoint.manifest),
            heads: self.state.heads(),
        }
    }
}

impl Transport for LocalRelay {
    fn execute(&self, request: Request) -> Result<Response, Error> {
        if let Some(reply) = crate::sync_support::bulk::execute(&request, |part| self.execute(part)) {
            return reply;
        }
        let mut relay = self.lock();
        Ok(Response {
            status: 200,
            body: relay.response(request)?,
        })
    }
}

fn stage(
    relay: &LocalRelay,
    store: &Store,
    epoch: &Epoch,
    seeds: &EpochSecrets,
    device: &DeviceKeys,
) -> Staged {
    let read = epoch_key(&seeds.content, epoch.group(), epoch.epoch(), "relay");
    let client = Client::new(
        relay,
        ORIGIN,
        epoch.group(),
        GENERATION,
        device.signing.clone(),
    )
    .unwrap();
    let catchup = CatchUp {
        epoch,
        previous: None,
        read_seed: &read,
        relay_millis: NOW,
        recovery_approval: None,
    };
    if let Some(pins) = store.independent_pins().unwrap() {
        catchup.fetch(&client, pins, true).unwrap()
    } else {
        catchup
            .fetch_initial(&client, device.candidate().unwrap().id)
            .unwrap()
    }
}

fn occupied(path: &std::path::Path, label: &str, url: &str) -> (Store, Workspace) {
    let (db, mut workspace) = reopen(path);
    let register = [
        Op::Put(Record::ProfileBinding {
            directory: "Default".into(),
            profile_id: PROFILE,
        }),
        Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName {
                name: "Home".into(),
                user_renamed: true,
            },
        }),
    ];
    db.write_confirmed(register.to_vec()).unwrap();
    for op in &register {
        workspace.apply(op);
    }
    db.write_confirmed(
        workspace
            .create_space("owner", label, "shared-space")
            .unwrap(),
    )
    .unwrap();
    db.write_confirmed(workspace.create_tab("owner", url).unwrap())
        .unwrap();
    (db, workspace)
}

fn append(relay: &LocalRelay, epoch: &Epoch, device: &DeviceKeys, blob: &Sealed) {
    Client::new(
        relay,
        ORIGIN,
        epoch.group(),
        GENERATION,
        device.signing.clone(),
    )
    .unwrap()
    .append(blob, NOW / 1000)
    .unwrap();
}

#[test]
fn genesis_snapshot_has_no_heads() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    assert!(
        snapshot::verify(&epoch, &genesis.snapshot, NOW)
            .unwrap()
            .state()
            .heads()
            .is_empty()
    );
}

#[test]
fn pairing_binds_the_reservation_predecessor_and_durable_joiner_anchor() {
    durable_pairing(None)
}

#[test]
fn replica_pairing_keeps_the_confirmed_state_pin_after_reopening() {
    durable_pairing(Some(PairingPin {
        revision: 921,
        floor: 802,
        manifest: [37; 32],
        deletions: [38; 32],
    }))
}

fn durable_pairing(pin: Option<PairingPin>) {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let peer = DeviceKeys::generate().unwrap();
    let identity = peer.candidate().unwrap();
    let (mut sponsor, code) = Sponsor::create(50).unwrap();
    let rendezvous = sponsor.id();
    let (joiner, ke1) = Joiner::start(rendezvous, code, 350, 51).unwrap();
    let ke2 = sponsor.start(&ke1, identity.sign, 52).unwrap();
    let (mut joiner, ke3) = joiner.finish(&ke2, 53).unwrap();
    let mut sponsor = sponsor.finish(&ke3, 54).unwrap();
    assert_eq!(
        sponsor
            .receive_candidate(&joiner.send_candidate(identity, 54).unwrap(), 55)
            .unwrap(),
        identity
    );
    let anchor = AdmissionTarget::current(&epoch);
    let target = match pin {
        Some(point) => sponsor
            .confirm_replica(identity, anchor, point, 56)
            .unwrap(),
        None => sponsor.confirm(identity, anchor, 56).unwrap(),
    };
    assert!(target.len() <= 4096);
    assert_eq!(joiner.receive_target(&target, 57).unwrap(), anchor);
    let path = temporary("pairing");
    let (db, _) = reopen(&path);
    let admission = joiner.admit(&db, anchor, &peer, 58).unwrap();
    drop(db);
    let (db, _) = reopen(&path);
    assert_eq!(
        db.sync_paired_target(rendezvous, identity.id).unwrap(),
        anchor
    );
    if let Some(point) = pin {
        assert_eq!(
            db.sync_paired_pin(identity.id).unwrap(),
            (anchor, point)
        );
        assert!(db.sync_paired_pin([0; 32]).is_err());
        db.cancel_replica_pairing([0; 32]).unwrap();
        assert_eq!(db.sync_paired_pin(identity.id).unwrap(), (anchor, point));
        db.cancel_replica_pairing(identity.id).unwrap();
        db.cancel_replica_pairing(identity.id).unwrap();
        assert!(db.sync_paired_target(rendezvous, identity.id).is_err());
    } else {
        assert!(db.sync_paired_pin(identity.id).is_err());
    }
    let proposed = sponsor
        .admit(&admission, &epoch, &genesis.secrets, &genesis.keys, 59)
        .unwrap();
    let lineage = vec![genesis.roster, proposed.roster];
    let roster = Roster::verify(&lineage, epoch.group(), GENERATION, anchor.genesis).unwrap();
    let joined = anchor
        .open_handoff(&peer, &roster, &proposed.boxes[&identity.id])
        .unwrap();
    assert_eq!(*joined.content, *genesis.secrets.content);
    let mut stale = anchor;
    stale.hash[0] ^= 1;
    let proof = peer.admit(&anchor, Some(rendezvous)).unwrap();
    assert!(proof.check(stale).is_err());
    assert!(
        ararat_core::sync::membership::Admission {
            rendezvous: Some([22; 16]),
            ..proof
        }
        .check(anchor)
        .is_err()
    );
}

#[test]
fn repeated_ke1_consumes_the_invitation_even_before_mutual_confirmation() {
    let peer = DeviceKeys::generate().unwrap();
    let (mut sponsor, code) = Sponsor::create(0).unwrap();
    let (joiner, ke1) = Joiner::start(sponsor.id(), code, 300, 1).unwrap();
    let ke2 = sponsor
        .start(&ke1, peer.candidate().unwrap().sign, 2)
        .unwrap();
    assert!(
        sponsor
            .start(&ke1, peer.candidate().unwrap().sign, 3)
            .is_err()
    );
    let (_, ke3) = joiner.finish(&ke2, 4).unwrap();
    assert!(sponsor.finish(&ke3, 5).is_err());
}

#[test]
fn an_old_joiner_fails_against_a_new_sponsor_before_it_can_confirm() {
    let device = DeviceKeys::generate().unwrap().candidate().unwrap().sign;
    for (label, accepted) in [(OLD_PAIR, false), (PAIR, true)] {
        let (mut sponsor, code) = Sponsor::create(0).unwrap();
        let (joiner, ke1) = OpaqueJoiner::start(label, sponsor.id(), &code);
        let ke2 = sponsor.start(&ke1, device, 1).unwrap();
        let ke3 = joiner.finish(&ke2);
        assert_eq!(ke3.is_some(), accepted, "{label}");
        if let Some(ke3) = ke3 {
            assert!(sponsor.finish(&ke3, 2).is_ok());
        }
    }
}

#[test]
fn a_new_joiner_fails_against_an_old_sponsor_before_it_can_confirm() {
    for (label, accepted) in [(OLD_PAIR, false), (PAIR, true)] {
        let code = zeroize::Zeroizing::new("01234567".to_string());
        let (joiner, ke1) = Joiner::start([71; 16], code.clone(), 300, 0).unwrap();
        let (sponsor, ke2) = OpaqueSponsor::start(label, [71; 16], &code, &ke1);
        match joiner.finish(&ke2, 1) {
            Ok((_, ke3)) => assert!(accepted && sponsor.finish(&ke3), "{label}"),
            Err(error) => {
                assert!(!accepted, "{label}");
                assert_eq!(error.0, PAIRING_FAILED);
            }
        }
    }
}

#[test]
fn a_mistyped_code_asks_for_the_code_and_the_version() {
    let (mut sponsor, code) = Sponsor::create(0).unwrap();
    let typed = if *code == "00000000" {
        "00000001"
    } else {
        "00000000"
    };
    let (joiner, ke1) = Joiner::start(sponsor.id(), typed.to_string().into(), 300, 1).unwrap();
    let device = DeviceKeys::generate().unwrap().candidate().unwrap().sign;
    let ke2 = sponsor.start(&ke1, device, 2).unwrap();
    assert_eq!(joiner.finish(&ke2, 3).err().unwrap().0, PAIRING_FAILED);
}

#[test]
fn a_mistyped_phrase_fails_before_the_relay_is_asked() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let relay = RecoveryLookup {
        genesis: &genesis,
        revision: 1,
        tip: digest(&genesis.roster),
        requests: Mutex::default(),
    };
    let seed = DeviceKeys::generate().unwrap().signing;
    let client = Client::new(&relay, ORIGIN, [0; 16], GENERATION, seed).unwrap();
    for phrase in ["ararat ".repeat(24), "abandon ".repeat(24)] {
        let error = client
            .lookup_recovery(phrase.trim(), NOW / 1000)
            .err()
            .unwrap();
        assert_eq!(error.0, "Invalid English recovery phrase");
    }
    assert!(relay.requests.lock().unwrap().is_empty());
}

fn open_capsule(genesis: &Genesis, label: &str) -> Option<Vec<u8>> {
    let capsule = decode(&genesis.capsule, 1200).unwrap();
    let [nonce, sealed] = capsule.as_array().unwrap().as_slice() else {
        panic!("expected a nonce and a ciphertext");
    };
    let aad = capsule_aad(
        label,
        EpochSecrets::locator(&genesis.secrets.recovery),
        genesis.request.group,
    );
    XChaCha20Poly1305::new((&*recovery_key(&genesis.secrets.recovery, "seal")).into())
        .decrypt(
            XNonce::from_slice(nonce.as_bytes().unwrap()),
            Payload {
                msg: sealed.as_bytes().unwrap(),
                aad: &aad,
            },
        )
        .ok()
}

#[test]
fn an_old_build_cannot_open_a_new_recovery_capsule() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    assert!(open_capsule(&genesis, OLD_CAPSULE).is_none());
    assert!(open_capsule(&genesis, CAPSULE).is_some());
}

#[test]
fn a_new_build_rejects_an_old_recovery_capsule_before_it_registers() {
    for (label, accepted) in [(OLD_CAPSULE, false), (CAPSULE, true)] {
        let mut genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
        genesis.capsule = capsule(
            label,
            &genesis.secrets.recovery,
            &genesis.secrets.content,
            genesis.request.group,
            public_key(&genesis.keys.signing),
        );
        let relay = RecoveryLookup {
            genesis: &genesis,
            revision: 1,
            tip: digest(&genesis.roster),
            requests: Mutex::default(),
        };
        let device = DeviceKeys::generate().unwrap();
        let client = Client::new(&relay, ORIGIN, [0; 16], GENERATION, device.signing).unwrap();
        let offer = client.lookup_recovery(&genesis.secrets.phrase().unwrap(), NOW / 1000);
        assert_eq!(offer.is_ok(), accepted, "{label}");
        if let Err(error) = offer {
            assert_eq!(error.0, CAPSULE_UNREADABLE);
        }
        let requests = relay.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].contains("/v1/recovery/") && !requests[0].ends_with("/prepare"));
    }
}

#[test]
fn phrase_recovery_can_admit_or_rotate_a_full_roster_without_online_peers() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let mut epoch = genesis.epoch().unwrap();
    let expected = Authority::from(&epoch);
    let mut lineage = vec![genesis.roster.clone()];
    for _ in 1..MAX_MEMBERS {
        let peer = DeviceKeys::generate().unwrap();
        let offer = RecoveryOffer::open(
            EpochSecrets::entropy(&genesis.secrets.phrase().unwrap()).unwrap(),
            &encode(&array([
                bytes(expected.group),
                uint(1),
                bytes(epoch.roster_tip()),
                bytes(&genesis.capsule),
                uint(epoch.revision()),
            ])),
        )
        .unwrap();
        let recovered = offer.verify_roster(GENERATION, &lineage).unwrap();
        let candidate = peer
            .admit(&AdmissionTarget::current(&recovered), None)
            .unwrap();
        let grant = Proposal::add(&recovered, &offer.secrets, candidate, None).unwrap();
        lineage.push(grant.roster);
        epoch = Epoch::verify_roster(
            &lineage,
            expected.group,
            GENERATION,
            expected.genesis,
            &offer.secrets.content,
        )
        .unwrap();
    }
    let incoming = DeviceKeys::generate().unwrap();
    let admission = incoming
        .admit(&AdmissionTarget::current(&epoch), None)
        .unwrap();
    let error = Proposal::add(&epoch, &genesis.secrets, admission, None).err().unwrap();
    assert_eq!(error.0, "Candidate cannot be admitted into this roster");
    let removed = genesis.keys.candidate().unwrap().id;
    let rotation = Proposal::recover_rotate(RecoveryRotation {
        epoch: &epoch,
        secrets: &genesis.secrets,
        candidate: &incoming,
        lease: [65; 16],
        snapshot_id: [66; 16],
        selection: RecoverySelection {
            lost: &[removed],
            keep: &[],
        },
        cut: &LogState::default(),
        frozen: &[],
        floor: None,
    })
    .unwrap();
    let state = rotation.rotation.unwrap();
    lineage.push(rotation.roster);
    let new = Epoch::verify_roster(
        &lineage,
        expected.group,
        GENERATION,
        expected.genesis,
        &state.secrets.content,
    )
    .unwrap();
    assert_eq!(new.epoch(), 2);
    assert_eq!(
        rotation.boxes.keys().copied().collect::<Vec<_>>(),
        [admission.candidate.id]
    );
    assert!(
        snapshot::verify(&new, &state.snapshot, NOW)
            .unwrap()
            .state()
            .heads()
            .is_empty()
    );
}

struct Authority {
    group: Group,
    genesis: Device,
}
impl Authority {
    fn from(epoch: &Epoch) -> Self {
        let at = AdmissionTarget::current(epoch);
        Self {
            group: at.group,
            genesis: at.genesis,
        }
    }
}

#[test]
fn two_occupied_stores_publish_with_exact_replay_and_rebase_edits_made_during_the_lease() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = Arc::new(genesis.epoch().unwrap());
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: epoch.clone(),
        checkpoint: Snapshot {
            manifest: genesis.snapshot.manifest.clone(),
            chunks: genesis.snapshot.chunks.clone(),
        },
        state: LogState::default(),
        logs: Vec::new(),
    }));
    let a_path = temporary("initial-a");
    let b_path = temporary("initial-b");
    let a_backup = temporary("initial-a-backup");
    let b_backup = temporary("initial-b-backup");
    let (a, mut local_a) = occupied(&a_path, "Shared", "https://example.test/a");
    let kept = local_a.selected("owner").unwrap().to_owned();
    a.write_confirmed(
        local_a
            .create_tab("owner", "https://example.test/deleted-before-lease")
            .unwrap(),
    )
    .unwrap();
    let removed = local_a.selected("owner").unwrap().to_owned();
    let (b, mut local_b) = occupied(&b_path, "Shared", "https://example.test/b");
    let mut private_tab = local_b.items[local_b.selected("owner").unwrap()].clone();
    private_tab.id = kept.clone();
    private_tab.kind = ararat_core::model::ItemKind::Tab {
        url: "https://example.test/keep-local".into(),
        saved_title: None,
    };
    let op = Op::Put(Record::Item(private_tab));
    local_b.apply(&op);
    b.write_confirmed(vec![op]).unwrap();
    a.sync_backup(a_backup.clone()).unwrap();
    b.sync_backup(b_backup.clone()).unwrap();
    let keys = &genesis.keys;
    let lease = relay.lock().lease([7; 16]);
    let staged = stage(&relay, &a, &epoch, &genesis.secrets, keys);
    let preview = a
        .sync_initial_preview(&epoch, &staged, &a_backup, &Choices::default())
        .unwrap();
    a.sync_begin_initial(
        epoch.clone(),
        staged,
        Publication {
            role: InitialRole::Creator,
            lease: lease.clone(),
            approval: preview.approved_content,
            choices: Choices::default(),
            backup: a_backup,
            device: keys.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    let first = take_append(
        a.sync_initial_step(
            epoch.clone(),
            stage(&relay, &a, &epoch, &genesis.secrets, keys),
            lease.clone(),
            keys.signing.clone(),
            NOW,
        )
        .unwrap(),
    );
    drop(a);
    let (a, _) = reopen(&a_path);
    let retry = take_append(
        a.sync_initial_step(
            epoch.clone(),
            stage(&relay, &a, &epoch, &genesis.secrets, keys),
            lease.clone(),
            keys.signing.clone(),
            NOW,
        )
        .unwrap(),
    );
    assert_eq!(first.raw, retry.raw);
    append(&relay, &epoch, keys, &retry);
    let marker = take_append(
        a.sync_initial_step(
            epoch.clone(),
            stage(&relay, &a, &epoch, &genesis.secrets, keys),
            lease.clone(),
            keys.signing.clone(),
            NOW,
        )
        .unwrap(),
    );
    append(&relay, &epoch, keys, &marker);
    assert!(matches!(
        a.sync_initial_step(
            epoch.clone(),
            stage(&relay, &a, &epoch, &genesis.secrets, keys),
            lease,
            keys.signing.clone(),
            NOW
        )
        .unwrap(),
        PublicationStep::Installed(_)
    ));

    let peer = DeviceKeys::generate().unwrap();
    let target = AdmissionTarget::current(&epoch);
    let proposal = Proposal::add(
        &epoch,
        &genesis.secrets,
        peer.admit(&target, None).unwrap(),
        None,
    )
    .unwrap();
    let joined = Arc::new(
        Epoch::verify_roster(
            &[genesis.roster, proposal.roster],
            target.group,
            GENERATION,
            target.genesis,
            &genesis.secrets.content,
        )
        .unwrap(),
    );
    relay.lock().epoch = joined.clone();
    let stage_b = stage(&relay, &b, &joined, &genesis.secrets, &peer);
    let unresolved = b
        .sync_initial_preview(&joined, &stage_b, &b_backup, &Choices::default())
        .unwrap();
    let choices = Choices {
        values: unresolved
            .conflicts
            .into_iter()
            .map(|conflict| Resolution {
                key: conflict.key,
                field: conflict.field,
                choice: Choice::Remote,
            })
            .collect(),
        keep_local: BTreeSet::from([Key::v1("item", &kept)]),
        ..Default::default()
    };
    let preview = b
        .sync_initial_preview(&joined, &stage_b, &b_backup, &choices)
        .unwrap();
    let heartbeat = sync_support::seal(
        &relay.lock().state,
        &joined,
        &keys.signing,
        vec![Operation {
            key: Key::v1("last_selected", &kept),
            verb: Verb::Put,
            body: Some(serde_json::to_vec(&(NOW / 60_000 + 15)).unwrap()),
        }],
        NOW + 1,
    );
    append(&relay, &joined, keys, &heartbeat);
    let lease = relay.lock().lease([8; 16]);
    let approval = |lease: Lease, value: Digest| Publication {
        role: InitialRole::Joiner,
        lease,
        approval: value,
        choices: choices.clone(),
        backup: b_backup.clone(),
        device: peer.candidate().unwrap().id,
    };
    b.sync_begin_initial(
        joined.clone(),
        stage(&relay, &b, &joined, &genesis.secrets, &peer),
        approval(lease, preview.approved_content),
        NOW,
    )
    .unwrap();
    let review = b_backup.with_added_extension("review");
    std::fs::write(&review, b"answers").unwrap();
    b.sync_cancel_initial().unwrap();
    assert!(!review.exists() && b_backup.exists());
    std::fs::write(&review, b"answers").unwrap();
    assert!(!b.sync_enabled());
    let deleted = sync_support::seal(
        &relay.lock().state,
        &joined,
        &keys.signing,
        vec![Operation {
            key: Key::v1("item", &removed),
            verb: Verb::Delete,
            body: None,
        }],
        NOW + 2,
    );
    append(&relay, &joined, keys, &deleted);
    let lease = relay.lock().lease([9; 16]);
    assert!(
        b.sync_begin_initial(
            joined.clone(),
            stage(&relay, &b, &joined, &genesis.secrets, &peer),
            approval(lease.clone(), preview.approved_content),
            NOW
        )
        .is_err()
    );
    let staged = stage(&relay, &b, &joined, &genesis.secrets, &peer);
    let changed = b
        .sync_initial_preview(&joined, &staged, &b_backup, &choices)
        .unwrap();
    assert_ne!(changed.approved_content, preview.approved_content);
    let local_id = changed.mapping.id(&kept);
    assert_ne!(local_id, kept);
    b.sync_begin_initial(
        joined.clone(),
        staged,
        approval(lease.clone(), changed.approved_content),
        NOW,
    )
    .unwrap();
    let mut ops = local_b
        .create_tab("owner", "https://example.test/during")
        .unwrap();
    let during = local_b.selected("owner").unwrap().to_owned();
    ops.push(Op::Put(Record::LastSelected {
        item: during.clone(),
        at: NOW + 86_400_000,
    }));
    b.write_confirmed(ops).unwrap();
    loop {
        let step = b
            .sync_initial_step(
                joined.clone(),
                stage(&relay, &b, &joined, &genesis.secrets, &peer),
                lease.clone(),
                peer.signing.clone(),
                NOW,
            )
            .unwrap();
        match step {
            PublicationStep::Append(blob) => append(&relay, &joined, &peer, &blob),
            PublicationStep::Installed(workspace) => {
                assert!(!review.exists() && b_backup.exists());
                assert_eq!(workspace.spaces.len(), 1);
                assert!(!workspace.items.contains_key(&removed));
                assert!(workspace.items.contains_key(&kept));
                assert!(workspace.items.contains_key(&local_id));
                assert!(
                    workspace
                        .items
                        .values()
                        .filter(|item| matches!(
                            item.kind,
                            ararat_core::model::ItemKind::Tab { .. }
                        ))
                        .count()
                        >= 4
                );
                assert_eq!(b.sync_pending().unwrap().queued, 1);
                break;
            }
            _ => panic!("unexpected publication transition"),
        }
    }
    let (_, preserved) = Store::open(&b_backup).unwrap();
    assert_eq!(
        preserved
            .items
            .values()
            .filter(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. }))
            .count(),
        2
    );
    let installed = b
        .install_sync(
            joined.clone(),
            stage(&relay, &b, &joined, &genesis.secrets, &peer),
            NOW,
        )
        .unwrap();
    assert!(installed.items.contains_key(&local_id));
    let log = b
        .seal_sync(joined.clone(), peer.signing.clone(), NOW)
        .unwrap()
        .unwrap();
    let opened = joined.open(&log.raw, &log.header.name).unwrap();
    let mut state = relay.lock().state.clone();
    state.admit(&joined, opened, NOW).unwrap().unwrap();
    let winners = state.winners();
    let minute = winners[&Key::v1("last_selected", &during)]
        .operation
        .body
        .as_ref()
        .unwrap();
    assert_eq!(serde_json::from_slice::<u64>(minute).unwrap(), NOW / 60_000);
    assert!(
        !relay
            .lock()
            .state
            .winners()
            .contains_key(&Key::v1("item", &local_id))
    );
}

fn take_append(step: PublicationStep) -> Sealed {
    let PublicationStep::Append(blob) = step else {
        panic!("expected a guarded append");
    };
    *blob
}

struct RecoveryLookup<'a> {
    genesis: &'a Genesis,
    revision: u64,
    tip: Digest,
    requests: Mutex<Vec<String>>,
}

impl Transport for RecoveryLookup<'_> {
    fn execute(&self, request: Request) -> Result<Response, Error> {
        self.requests.lock().unwrap().push(request.url.clone());
        let genesis = self.genesis;
        let value = if request.url.contains("/bootstrap?") {
            let signature = genesis.request.sign(&[44; 32]);
            let proof = array([
                text(ORIGIN),
                bytes(GENERATION),
                bytes(genesis.request.group),
                bytes(digest(&genesis.roster)),
                bytes(signature),
            ]);
            array([
                uint(1),
                bytes(digest(&genesis.roster)),
                array([bytes(&genesis.roster)]),
                Value::Null,
                proof,
            ])
        } else if request.url.ends_with("/prepare") {
            let envelope = decode(&request.body, 512)?;
            assert_eq!(envelope.as_array().unwrap()[2], uint(self.revision));
            array([uint(NOW / 1000 + 60)])
        } else {
            assert!(
                request
                    .headers
                    .iter()
                    .any(|(name, _)| name == "Ararat-Auth-Recovery-Read-Proof")
            );
            array([
                bytes(genesis.request.group),
                uint(1),
                bytes(self.tip),
                bytes(&genesis.capsule),
                uint(self.revision),
            ])
        };
        Ok(Response {
            status: 200,
            body: encode(&value),
        })
    }
}

#[test]
fn recovery_aborts_after_a_lookup_revision_or_hash_disagrees_with_the_signed_bootstrap() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let phrase = genesis.secrets.phrase().unwrap();
    let device = DeviceKeys::generate().unwrap();
    for (revision, tip) in [(2, digest(&genesis.roster)), (1, [99; 32])] {
        let relay = RecoveryLookup {
            genesis: &genesis,
            revision,
            tip,
            requests: Mutex::default(),
        };
        let client = Client::new(
            &relay,
            ORIGIN,
            genesis.request.group,
            GENERATION,
            device.signing.clone(),
        )
        .unwrap();
        let offer = client.lookup_recovery(&phrase, NOW / 1000).unwrap();
        assert!(
            client
                .begin_recovery(
                    &offer,
                    device.candidate().unwrap(),
                    &public_key(&[44; 32]),
                    NOW / 1000
                )
                .is_err()
        );
        let requests = relay.requests.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[1].ends_with("/prepare"));
        assert!(requests[2].ends_with("/bootstrap?after=0"));
    }
}

#[test]
fn expired_guard_needs_a_checkpoint_before_resealing_the_exact_predecessor() {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = Arc::new(genesis.epoch().unwrap());
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: epoch.clone(),
        checkpoint: genesis.snapshot,
        state: LogState::default(),
        logs: Vec::new(),
    }));
    let path = temporary("guard");
    let backup = temporary("guard-backup");
    let (db, _) = occupied(&path, "One", "https://example.test/guard");
    db.sync_backup(backup.clone()).unwrap();
    let lease = relay.lock().lease([81; 16]);
    let stage_for = || stage(&relay, &db, &epoch, &genesis.secrets, &genesis.keys);
    let staged = stage_for();
    let preview = db
        .sync_initial_preview(&epoch, &staged, &backup, &Choices::default())
        .unwrap();
    db.sync_begin_initial(
        epoch.clone(),
        staged,
        Publication {
            role: InitialRole::Creator,
            lease: lease.clone(),
            approval: preview.approved_content,
            choices: Choices::default(),
            backup,
            device: genesis.keys.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    let first = take_append(
        db.sync_initial_step(
            epoch.clone(),
            stage_for(),
            lease,
            genesis.keys.signing.clone(),
            NOW,
        )
        .unwrap(),
    );
    let lease = relay.lock().lease([82; 16]);
    assert!(matches!(
        db.sync_initial_step(
            epoch.clone(),
            stage_for(),
            lease,
            genesis.keys.signing.clone(),
            NOW
        )
        .unwrap(),
        PublicationStep::AwaitingRenewal
    ));
    relay.lock().checkpoint = snapshot::seal(
        &epoch,
        &LogState::default(),
        Purpose::Periodic,
        [83; 16],
        &genesis.keys.signing,
    )
    .unwrap();
    let lease = relay.lock().lease([82; 16]);
    let revised = take_append(
        db.sync_initial_step(
            epoch.clone(),
            stage_for(),
            lease.clone(),
            genesis.keys.signing.clone(),
            NOW,
        )
        .unwrap(),
    );
    assert_ne!(revised.raw, first.raw);
    assert_ne!(revised.header.name, first.header.name);
    assert_eq!(revised.header.guard, Some(lease.id));
    assert_eq!(revised.header.coordinate, first.header.coordinate);
    assert_eq!(revised.header.previous, first.header.previous);
}

#[test]
fn preview_preserves_distinct_ids_and_requires_explicit_url_binding_and_setting_choices() {
    use ararat_core::{
        key_bindings::KeyCombination,
        model::{ArchiveInfo, ItemKind, Lifecycle, Theme},
    };
    use sync_support::{A, apply, fixture, seal, store};
    let (epoch, genesis, _, _) = fixture();
    let (db, mut remote) = store(
        &temporary("preview-remote"),
        &A,
        &epoch,
        &genesis,
        "Default",
    );
    db.write_confirmed(
        remote
            .create_space("owner", "Same Space", "arc-space")
            .unwrap(),
    )
    .unwrap();
    db.write_confirmed(
        remote
            .create_tab("owner", "https://example.test/one")
            .unwrap(),
    )
    .unwrap();
    let selected = remote.selected("owner").unwrap().to_owned();
    db.write_confirmed(remote.set_theme(Theme::Dark)).unwrap();
    db.write_confirmed(remote.set_little_window_open_in(
        ararat_core::model::LittleWindowOpenIn::Space("arc-space".into()),
    ))
    .unwrap();
    let binding = Record::KeyBinding {
        command: "force_reload".into(),
        key: Some(KeyCombination {
            key: "e".into(),
            command: true,
            control: false,
            option: false,
            shift: true,
        }),
    };
    remote.apply(&Op::Put(binding.clone()));
    db.write_confirmed(vec![Op::Put(binding)]).unwrap();
    while let Some(blob) = db
        .seal_sync(epoch.clone(), zeroize::Zeroizing::new(A), NOW)
        .unwrap()
    {
        db.receive_sync(epoch.clone(), blob.header.name, blob.raw, NOW)
            .unwrap();
    }
    let state = db.sync_state().unwrap();
    let mut local = remote.clone();
    local.set_theme(Theme::Light);
    local.apply(&Op::Put(Record::KeyBinding {
        command: "force_reload".into(),
        key: None,
    }));
    local
        .set_tab_url(&selected, "https://example.test/two")
        .unwrap();
    let mut duplicate_url = remote.items[&selected].clone();
    duplicate_url.id = "distinct-arc-id".into();
    local.items.insert(duplicate_url.id.clone(), duplicate_url);
    local
        .create_space("owner", "Same Space", "another-space")
        .unwrap();

    let initial = initial::preview(epoch.group(), &local, &state, &Choices::default()).unwrap();
    assert!(initial.added.contains(&Key::v1("space", "another-space")));
    assert!(initial.added.contains(&Key::v1("item", "distinct-arc-id")));
    assert!(
        initial
            .conflicts
            .iter()
            .any(|choice| choice.key.id == selected && choice.keep_both)
    );
    assert!(
        initial
            .conflicts
            .iter()
            .any(|choice| choice.key.kind == "key_binding")
    );
    assert!(
        initial
            .conflicts
            .iter()
            .any(|choice| choice.key.kind == "settings")
    );
    let keep_both = Choices {
        values: initial
            .conflicts
            .into_iter()
            .map(|conflict| Resolution {
                key: conflict.key,
                field: conflict.field,
                choice: if conflict.keep_both {
                    Choice::KeepBoth
                } else {
                    Choice::Remote
                },
            })
            .collect(),
        ..Default::default()
    };
    let accepted = initial::preview(epoch.group(), &local, &state, &keep_both).unwrap();
    assert!(accepted.ready());
    assert_ne!(accepted.mapping.id(&selected), selected);
    assert!(
        accepted
            .added
            .contains(&Key::v1("item", &accepted.mapping.id(&selected)))
    );

    let mut archived = remote.clone();
    let page = archived.items.get_mut(&selected).unwrap();
    page.lifecycle = Lifecycle::Archived;
    page.archive = Some(ArchiveInfo {
        profile: ararat_core::model::Profile::Default,
        source: "tabs".into(),
        group: None,
        source_today: page.membership.parent.clone(),
    });
    assert!(matches!(page.kind, ItemKind::Tab { .. }));
    let split_lifecycle =
        initial::preview(epoch.group(), &archived, &state, &Choices::default()).unwrap();
    assert_ne!(split_lifecycle.mapping.id(&selected), selected);
    let excluded = Choices {
        keep_local: BTreeSet::from([Key::v1("item", &selected)]),
        ..Default::default()
    };
    let private_copy = initial::preview(epoch.group(), &remote, &state, &excluded).unwrap();
    assert_ne!(private_copy.mapping.id(&selected), selected);
    assert!(
        private_copy
            .local_only
            .contains(&Key::v1("item", &private_copy.mapping.id(&selected)))
    );
    assert!(
        !private_copy
            .added
            .contains(&Key::v1("item", &private_copy.mapping.id(&selected)))
    );

    let mut distinct = remote.clone();
    let mut space = distinct.spaces.remove(0);
    space.id = "distinct-space-id".into();
    distinct.spaces.push(space);
    distinct.set_little_window_open_in(ararat_core::model::LittleWindowOpenIn::Space(
        "distinct-space-id".into(),
    ));
    let choices = Choices {
        spaces: BTreeMap::from([("distinct-space-id".into(), "arc-space".into())]),
        ..Default::default()
    };
    let matched = initial::preview(epoch.group(), &distinct, &state, &choices).unwrap();
    assert_eq!(
        matched.matched_spaces,
        [("distinct-space-id".into(), "arc-space".into())]
    );
    assert!(
        !matched
            .conflicts
            .iter()
            .any(|conflict| conflict.field == "little_window_open_in")
    );

    let mut renamed_profile = remote.clone();
    let local_profile = ararat_core::model::ProfileId([81; 16]);
    renamed_profile
        .profile_bindings
        .insert("Default".into(), local_profile);
    for item in renamed_profile.items.values_mut() {
        item.profile_id = Some(local_profile);
    }
    let choices = Choices {
        directories: BTreeMap::from([(hex(&PROFILE.0), "Recovered Profile".into())]),
        values: vec![Resolution {
            key: Key::v1("space", "arc-space"),
            field: "profile".into(),
            choice: Choice::Local,
        }],
        ..Default::default()
    };
    let rebound = initial::preview(epoch.group(), &renamed_profile, &state, &choices).unwrap();
    assert!(rebound.ready());
    assert!(rebound.rebound.contains(&Key::v1("space", "arc-space")));
    assert!(rebound.rebound.contains(&Key::v1("item", &selected)));

    let mut changed = state.clone();
    let deletion = seal(
        &changed,
        &epoch,
        &A,
        vec![Operation {
            key: Key::v1("item", &selected),
            verb: Verb::Delete,
            body: None,
        }],
        NOW + 1,
    );
    apply(&mut changed, &epoch, &deletion, NOW + 1);
    let requires_approval =
        initial::preview(epoch.group(), &remote, &changed, &Choices::default()).unwrap();
    assert_ne!(
        requires_approval.approved_content,
        private_copy.approved_content
    );
    assert_ne!(requires_approval.mapping.id(&selected), selected);
}

#[test]
fn preflight_excludes_an_entire_split_when_individually_small_panes_cannot_fit_together() {
    use ararat_core::model::{ItemKind, SplitSide};
    let (db, mut workspace) =
        occupied(&temporary("preflight"), "One", "https://example.test/first");
    let first = workspace.selected("owner").unwrap().to_owned();
    db.write_confirmed(
        workspace
            .create_tab("owner", "https://example.test/second")
            .unwrap(),
    )
    .unwrap();
    let second = workspace.selected("owner").unwrap().to_owned();
    let (ops, split) = workspace
        .make_split(&first, &second, SplitSide::Right)
        .unwrap();
    db.write_confirmed(ops).unwrap();
    let updates = [&first, &second]
        .into_iter()
        .map(|id| {
            let mut item = workspace.items[id].clone();
            let ItemKind::Tab { saved_title, .. } = &mut item.kind else {
                unreachable!()
            };
            *saved_title = Some("x".repeat(LOG_LIMIT / 2 + 100));
            Op::Put(Record::Item(item))
        })
        .collect();
    for op in &updates { workspace.apply(op); }
    db.write_confirmed(updates).unwrap();
    let oversized = initial::preview([0; 16], &workspace, &LogState::default(), &Choices::default())
        .unwrap().too_large;
    assert_eq!(oversized, BTreeSet::from([
        Key::v1("item", &first),
        Key::v1("item", &second),
        Key::v1("item", &split.split),
    ]));
    let excluded = initial::preview([0; 16], &workspace, &LogState::default(), &Choices {
        keep_local: oversized, ..Default::default()
    }).unwrap();
    for id in [&first, &second] {
        assert!(excluded.local_only.contains(&Key::v1("last_selected", &excluded.mapping.id(id))));
    }
}

#[test]
fn joining_windows_and_routes_follow_the_shared_space_on_three_macs() {
    use ararat_core::routing::{Destination, SpaceTarget};
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let mut epoch = Arc::new(genesis.epoch().unwrap());
    let mut roster = vec![genesis.roster];
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: epoch.clone(),
        checkpoint: genesis.snapshot,
        state: LogState::default(),
        logs: vec![],
    }));
    let mut keys = genesis.keys;
    for (index, id) in ["shared", "second", "third"].into_iter().enumerate() {
        let path = temporary(id);
        let (db, mut w) =
            Store::open_pinned(&path, Some(false), sync_support::pins(&path)).unwrap();
        db.write_confirmed(w.create_space("owner", "Space", id).unwrap())
            .unwrap();
        let mut choices = Choices::default();
        if index > 0 {
            keys = DeviceKeys::generate().unwrap();
            let target = AdmissionTarget::current(&epoch);
            let proposal = Proposal::add(
                &epoch,
                &genesis.secrets,
                keys.admit(&target, None).unwrap(),
                None,
            )
            .unwrap();
            roster.push(proposal.roster);
            epoch = Arc::new(
                Epoch::verify_roster(
                    &roster,
                    target.group,
                    GENERATION,
                    target.genesis,
                    &genesis.secrets.content,
                )
                .unwrap(),
            );
            relay.lock().epoch = epoch.clone();
        }
        let route = |id: &str| Destination::Space(SpaceTarget::Space(id.into()));
        if index == 2 {
            let mut rule = w.routing_rules.values().next().unwrap().rule.clone();
            rule.id = "local-rule".into();
            rule.destination = route(id);
            db.write_confirmed(w.add_rule(rule).unwrap()).unwrap();
            db.write_confirmed(w.set_default_destination(route(id)).unwrap())
                .unwrap();
            let first = initial::preview(epoch.group(), &w, &relay.lock().state, &choices).unwrap();
            assert!(!first.ready());
            let shared = first.review().unwrap()["missing"][0]
                .as_str()
                .unwrap()
                .to_owned();
            choices
                .profiles
                .insert(hex(&w.profile_bindings["Default"].0), shared);
        }
        let backup = temporary("backup");
        db.sync_backup(backup.clone()).unwrap();
        let staged = || stage(&relay, &db, &epoch, &genesis.secrets, &keys);
        let preview = db
            .sync_initial_preview(&epoch, &staged(), &backup, &choices)
            .unwrap();
        assert!(preview.ready(), "{:?}", preview.conflicts);
        let lease = relay.lock().lease([index as u8 + 1; 16]);
        db.sync_begin_initial(
            epoch.clone(),
            staged(),
            Publication {
                role: if index == 0 {
                    InitialRole::Creator
                } else {
                    InitialRole::Joiner
                },
                lease: lease.clone(),
                approval: preview.approved_content,
                choices,
                backup,
                device: keys.candidate().unwrap().id,
            },
            NOW,
        )
        .unwrap();
        loop {
            match db
                .sync_initial_step(
                    epoch.clone(),
                    staged(),
                    lease.clone(),
                    keys.signing.clone(),
                    NOW,
                )
                .unwrap()
            {
                PublicationStep::Append(blob) => append(&relay, &epoch, &keys, &blob),
                PublicationStep::Installed(installed) => {
                    assert_eq!(installed.spaces.len(), 1);
                    assert_eq!(installed.shown_space("owner"), Some("shared"));
                    assert_eq!(
                        installed.windows["owner"].shown_space.as_deref(),
                        Some("shared")
                    );
                    if index == 2 {
                        assert_eq!(installed.routing_default, route("shared"));
                        assert_eq!(
                            installed.routing_rules["local-rule"].rule.destination,
                            route("shared")
                        );
                    }
                    break;
                }
                _ => panic!("initial publication stopped"),
            }
        }
        assert_eq!(
            relay
                .lock()
                .state
                .winners()
                .keys()
                .filter(|k| k.kind == "space")
                .count(),
            1
        );
    }
}

#[path = "sync_initial/publication.rs"]
mod publication;

#[derive(Clone, Copy, PartialEq)]
enum Deletion {
    Folder,
    Space,
    LastSpace,
    Profile,
    OlderCopy,
}

fn publish_archive(join: bool, deletion: Deletion) {
    use Deletion::*;
    use ararat_core::model::SplitSide;
    use ararat_core::storage::ProfileDeletionStep;
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let first = Arc::new(genesis.epoch().unwrap());
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: first.clone(),
        checkpoint: Snapshot {
            manifest: genesis.snapshot.manifest.clone(),
            chunks: genesis.snapshot.chunks.clone(),
        },
        state: LogState::default(),
        logs: Vec::new(),
    }));
    let peer = DeviceKeys::generate().unwrap();
    let target = AdmissionTarget::current(&first);
    let proposal = Proposal::add(
        &first,
        &genesis.secrets,
        peer.admit(&target, None).unwrap(),
        None,
    )
    .unwrap();
    let joined = Arc::new(
        Epoch::verify_roster(
            &[genesis.roster.clone(), proposal.roster],
            target.group,
            GENERATION,
            target.genesis,
            &genesis.secrets.content,
        )
        .unwrap(),
    );
    let publish = |db: &Store, epoch: &Arc<Epoch>, keys: &DeviceKeys, role, nonce| {
        relay.lock().epoch = epoch.clone();
        let backup = temporary("split-backup");
        db.sync_backup(backup.clone()).unwrap();
        let fetch = || stage(&relay, db, epoch, &genesis.secrets, keys);
        let staged = fetch();
        let choices = Choices::default();
        let preview = db
            .sync_initial_preview(epoch, &staged, &backup, &choices)
            .unwrap();
        assert!(preview.ready(), "{:?}", preview.conflicts);
        let lease = relay.lock().lease([nonce; 16]);
        db.sync_begin_initial(
            epoch.clone(),
            staged,
            Publication {
                role,
                lease: lease.clone(),
                approval: preview.approved_content,
                choices,
                backup,
                device: keys.candidate().unwrap().id,
            },
            NOW,
        )
        .unwrap();
        loop {
            match db
                .sync_initial_step(
                    epoch.clone(),
                    fetch(),
                    lease.clone(),
                    keys.signing.clone(),
                    NOW,
                )
                .unwrap()
            {
                PublicationStep::Append(blob) => append(&relay, epoch, keys, &blob),
                PublicationStep::Installed(ws) => break *ws,
                _ => panic!("unexpected transition"),
            }
        }
    };
    let path = temporary("archived-split");
    let (db, mut ws) = occupied(&path, "Home", "https://example.test/a");
    if deletion == OlderCopy {
        let backup = temporary("older-copy");
        db.sync_backup(backup.clone()).unwrap();
        publish(&db, &first, &genesis.keys, InitialRole::Creator, 7);
        let (copy, mut old) = reopen(&backup);
        copy.write_confirmed(old.create_space("owner", "New", "new").unwrap())
            .unwrap();
        copy.write_confirmed(old.create_tab("owner", "https://copy.test").unwrap())
            .unwrap();
        let id = old.selected("owner").unwrap().to_owned();
        copy.write_confirmed(old.delete_space("new").unwrap())
            .unwrap();
        let installed = publish(&copy, &joined, &peer, InitialRole::Joiner, 8);
        assert!(installed.is_archived(&id));
        assert_eq!(installed.items[&id].kind, old.items[&id].kind);
        return;
    }
    let a = ws.selected("owner").unwrap().to_owned();
    db.write_confirmed(ws.rename_tab(&a, "Custom").unwrap())
        .unwrap();
    db.write_confirmed(ws.create_tab("owner", "https://example.test/b").unwrap())
        .unwrap();
    let b = ws.selected("owner").unwrap().to_owned();
    let (ops, change) = ws.make_split(&a, &b, SplitSide::Right).unwrap();
    db.write_confirmed(ops).unwrap();
    let split = change.split;
    let pinned = ws.spaces[0].pinned.clone();
    db.write_confirmed(
        ws.create_folder("folder", "Folder", &pinned, 0, &[])
            .unwrap(),
    )
    .unwrap();
    db.write_confirmed(ws.move_item(&split, "folder", 0, false).unwrap())
        .unwrap();
    db.write_confirmed(ws.create_tab("owner", "https://example.test/c").unwrap())
        .unwrap();
    let c = ws.selected("owner").unwrap().to_owned();
    db.write_confirmed(ws.move_item(&c, "folder", 0, false).unwrap())
        .unwrap();
    db.write_confirmed(
        ws.create_tab("owner", "https://example.test/plain")
            .unwrap(),
    )
    .unwrap();
    let plain = ws.selected("owner").unwrap().to_owned();
    let restored = if deletion == Profile {
        db.write_confirmed(ws.create_tab("owner", "https://restored.test").unwrap())
            .unwrap();
        Some(ws.selected("owner").unwrap().to_owned())
    } else {
        None
    };
    if deletion == Folder {
        db.write_confirmed(ws.delete_folder("folder").unwrap())
            .unwrap();
        assert_eq!(ws.items[&split].membership.parent, None);
    } else {
        if deletion == Space {
            db.write_confirmed(ws.create_space("owner", "Other", "other").unwrap())
                .unwrap();
        } else {
            db.write_confirmed(
                ws.register_profile_bindings(vec!["Profile 1".into()], false)
                    .unwrap(),
            )
            .unwrap();
            let ops = ws
                .create_space_in_profile_ops("Other", "other", "Profile 1")
                .unwrap();
            for op in &ops {
                ws.apply(op);
            }
            db.write_confirmed(ops).unwrap();
        }
        db.write_confirmed(ws.delete_space("shared-space").unwrap())
            .unwrap();
        if deletion == Profile {
            db.delete_profile(
                "Default".into(),
                ProfileDeletionStep::Begin {
                    fallback: "Profile 1".into(),
                    rule_count: 0,
                },
            )
            .unwrap();
            db.delete_profile("Default".into(), ProfileDeletionStep::Finish)
                .unwrap();
        }
    }
    drop(db);
    let (db, mut local) = reopen(&path);
    if let Some(id) = &restored {
        db.write_confirmed(
            local
                .restore_item_in_profile("owner", id, Some("Profile 1"))
                .unwrap(),
        )
        .unwrap();
    }
    assert_eq!(local.items[&a].membership.parent.as_ref(), Some(&split));
    let mut installed = if join {
        let (creator, _) = reopen(&temporary("empty-creator"));
        publish(&creator, &first, &genesis.keys, InitialRole::Creator, 7);
        publish(&db, &joined, &peer, InitialRole::Joiner, 8)
    } else {
        publish(&db, &first, &genesis.keys, InitialRole::Creator, 7)
    };
    if let Some(id) = restored {
        assert!(!installed.is_archived(&id));
        assert_eq!(installed.items[&id].kind, local.items[&id].kind);
    }
    assert!(installed.is_archived(&split));
    assert!(installed.is_archived(&c));
    assert_eq!(installed.is_archived(&plain), deletion != Folder);
    if deletion != Folder {
        assert!(installed.is_archived("folder"));
        assert_eq!(installed.items[&plain].kind, local.items[&plain].kind);
    }
    if matches!(deletion, LastSpace | Profile) {
        for id in [&a, &b, &c, &plain] {
            let row = &installed.items[id];
            assert!(installed.is_archived(id));
            assert_eq!(row.membership.order, local.items[id].membership.order);
            assert_eq!(row.kind, local.items[id].kind);
            assert_eq!(row.title, local.items[id].title);
        }
        assert!(installed.archive().iter().any(|item| item.id == split));
        for id in [&a, &b] {
            assert_eq!(installed.items[id].membership.parent.as_ref(), Some(&split));
        }
        return;
    }
    installed.restore_item("owner", &split).unwrap();
    for pane in [a, b] {
        assert!(!installed.is_archived(&pane));
        assert_eq!(
            installed.items[&pane].membership.parent.as_ref(),
            Some(&split)
        );
    }
}

#[test]
fn archived_split_from_deleted_folder() {
    for join in [false, true] {
        publish_archive(join, Deletion::Folder);
    }
}

#[test]
fn archived_rows_from_deleted_space() {
    for join in [false, true] {
        publish_archive(join, Deletion::Space);
    }
}

#[test]
fn archived_rows_from_last_space() {
    for join in [false, true] {
        publish_archive(join, Deletion::LastSpace);
    }
}

#[test]
fn archived_rows_from_deleted_profile() {
    for join in [false, true] {
        publish_archive(join, Deletion::Profile);
    }
}

#[test]
fn archived_rows_on_an_older_copy() {
    publish_archive(true, Deletion::OlderCopy);
}

#[test]
fn matching_arc_order_needs_no_question_or_edit() {
    use ararat_core::import::{arc_sidebar, bind_imported_items};
    use sync_support::{A, fixture, store};
    let (epoch, genesis, _, _) = fixture();
    let (db, mut local) = store(&temporary("order-preview"), &A, &epoch, &genesis, "Default");
    let mut source: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/arc-sidebar-synthetic.json")).unwrap();
    let c = &mut source["sidebar"]["containers"][1];
    c["spaces"].as_array_mut().unwrap().truncate(2);
    c["topAppsContainerIDs"] = serde_json::json!([]);
    c["items"].as_array_mut().unwrap().retain(|v| {
        matches!(
            v.as_str().or_else(|| v["id"].as_str()),
            Some("pin-work" | "folder-docs" | "tab-spec" | "split-1" | "tab-a" | "tab-b" | "today-work")
        )
    });
    let (mut imported, _) = arc_sidebar(&source.to_string(), None, None, None, None, None).unwrap();
    bind_imported_items(&local, &mut imported);
    for op in imported.to_ops() {
        local.apply(&op);
    }
    let mut frozen = local.clone();
    for (id, key) in [("folder-docs", "V"), ("split-1", "l"), ("tab-a", "V"), ("tab-b", "l")] {
        frozen.items.get_mut(id).unwrap().membership.order = key.into();
    }
    db.write_confirmed(frozen.to_ops()).unwrap();
    while let Some(blob) = db.seal_sync(epoch.clone(), zeroize::Zeroizing::new(A), NOW).unwrap() {
        db.receive_sync(epoch.clone(), blob.header.name, blob.raw, NOW).unwrap();
    }
    let state = db.sync_state().unwrap();
    for ws in [&frozen, &local] {
        let p = initial::preview(epoch.group(), ws, &state, &Choices::default()).unwrap();
        eprintln!(
            "questions {} batches {} added {:?}",
            p.conflicts.len(),
            p.remaining(),
            p.added
        );
        assert!(p.ready() && p.remaining() == 0, "{:?}", p.conflicts);
    }
}

#[test]
fn simultaneous_tabs_at_the_same_end_keep_id_order() {
    use ararat_core::model::Workspace;
    let mut left = Workspace::default();
    left.create_space("w", "Home", "s").unwrap();
    left.create_tab("w", "https://example.test/").unwrap();
    let mut right = left.clone();
    let a = left.create_tab("w", "https://a.test/").unwrap();
    let b = right.create_tab("w", "https://b.test/").unwrap();
    for op in &a {
        right.apply(op);
    }
    for op in &b {
        left.apply(op);
    }
    for ws in [&left, &right] {
        let rows = ws.children(&ws.spaces[0].today);
        assert_eq!(rows[0].membership.order, rows[1].membership.order);
        assert!(rows[0].id < rows[1].id);
    }
}
