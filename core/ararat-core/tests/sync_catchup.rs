mod sync_support;

use std::{collections::BTreeMap, sync::Arc};

use ararat_core::{
    storage::StoreError,
    sync::{
        catchup::{CatchUp, Staged},
        crypto::{Epoch, Sealed, digest, epoch_key, public_key, sign},
        merge::LogState,
        pins::Pins,
        records::{self, Body, ItemBodyKind},
        snapshot::{self, Purpose, Snapshot},
        transport::{Client, Request, Response, Transport, base64url},
        wire::*,
    },
};
use zeroize::Zeroizing;

use sync_support::*;

const ORIGIN: &str = "https://ararat-sync.iodine2.net";
const NOW: u64 = 1_796_000_000_000;
const RECOVERY_ADMIT: [u8; 32] = [47; 32];

#[derive(Default)]
struct Relay {
    responses: BTreeMap<String, Vec<u8>>,
}

impl Transport for Relay {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if let Some(reply) = crate::sync_support::bulk::execute(&request, |part| self.execute(part)) {
            return reply;
        }
        assert!(
            request.url == format!("{ORIGIN}/v1/time") || request
                .headers
                .iter()
                .any(|(key, _)| key == "Ararat-Auth-Device-Proof")
        );
        self.responses
            .get(&request.url)
            .cloned()
            .map(|body| Response { status: 200, body })
            .ok_or_else(|| StoreError::new(format!("Unexpected endpoint {}", request.url)))
    }
}

impl Relay {
    fn insert(&mut self, path: &str, response: Vec<u8>) {
        self.responses.insert(format!("{ORIGIN}{path}"), response);
    }

    fn fixture(epoch: &Epoch, target: &[Head], checkpoint: &Snapshot, logs: &[&Sealed]) -> Self {
        let mut result = Self::default();
        let prefix = format!(
            "/v1/groups/{}/epochs/{}",
            base64url(&epoch.group()),
            epoch.epoch()
        );
        let manifest = digest(&checkpoint.manifest);
        result.insert(
            &format!("{prefix}/blobs"),
            encode(&array([
                array(target.iter().map(Head::value)),
                bytes(epoch.roster_tip()),
                bytes(epoch.base()),
                bytes(manifest),
                array([]),
            ])),
        );
        result.insert(
            &format!("{prefix}/snapshots/{}", base64url(&manifest)),
            checkpoint.manifest.clone(),
        );
        for chunk in &checkpoint.chunks {
            let value = decode(chunk, CHUNK_LIMIT + 512).unwrap();
            let header = Header::parse(&value.as_array().unwrap()[0]).unwrap();
            result.insert(
                &format!("{prefix}/blobs/{}", base64url(&header.name)),
                chunk.clone(),
            );
        }
        for log in logs {
            result.insert(
                &format!("{prefix}/blobs/{}", base64url(&log.header.name)),
                log.raw.clone(),
            );
        }
        for head in target {
            let entries: Vec<_> = logs
                .iter()
                .filter(|log| log.header.device == head.dot.device)
                .collect();
            for (index, _) in entries.iter().enumerate() {
                let Coordinate::Log(start) = entries[index].header.coordinate else {
                    unreachable!()
                };
                let row = |log: &Sealed| {
                    let Coordinate::Log(seq) = log.header.coordinate else {
                        unreachable!()
                    };
                    array([uint(seq), bytes(log.header.name), bytes(log.chain)])
                };
                result.insert(
                    &format!(
                        "{prefix}/blobs?device={}&after={}&limit=32",
                        base64url(&head.dot.device),
                        start - 1
                    ),
                    encode(&array([
                        row(entries.last().unwrap()),
                        array(entries[index..].iter().map(|entry| row(entry))),
                    ])),
                );
            }
        }
        result
    }

    fn stage(&self, epoch: &Epoch, pins: Pins, pending: bool) -> Result<Staged, StoreError> {
        self.stage_confirmed(epoch, pins, pending, None, &CONTENT)
    }

    fn stage_confirmed(
        &self,
        epoch: &Epoch,
        pins: Pins,
        pending: bool,
        approval: Option<Digest>,
        content: &[u8; 32],
    ) -> Result<Staged, StoreError> {
        let client = Client::new(self, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        CatchUp {
            epoch,
            previous: None,
            read_seed: &epoch_key(content, GROUP, epoch.epoch(), "relay"),
            relay_millis: NOW,
            recovery_approval: approval,
        }
        .fetch(&client, pins, pending)
    }
}

fn signed_revision(statement: Vec<Value>, signer: Value, seed: &[u8; 32]) -> Vec<u8> {
    let statement = array(statement);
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

fn admit_candidate(statement: &mut [Value], candidate: &[u8; 32], rendezvous: Value) {
    let id = device(candidate);
    let key = public_key(candidate);
    let seal = [49; 32];
    let mut members = statement[7].as_array().unwrap().clone();
    members.push(array([bytes(id), bytes(key), bytes(seal)]));
    members.sort_by_key(|member| member.as_array().unwrap()[0].as_bytes().unwrap().clone());
    statement[7] = array(members);
    let proof = sign(
        candidate,
        &array([
            text("ararat-sync/v1/admit"),
            bytes(GROUP),
            statement[5].clone(),
            statement[4].clone(),
            rendezvous.clone(),
            bytes(id),
            bytes(key),
            bytes(seal),
        ]),
    );
    statement[15] = array([bytes(id), rendezvous, bytes(proof)]);
}

fn recovery_fixture() -> (Arc<Epoch>, snapshot::Verified, Vec<Vec<u8>>) {
    let (_, _, snapshot, mut lineage) = fixture();
    let original = decode(&lineage[0], 4096).unwrap();
    let mut genesis = original.as_array().unwrap()[0].as_array().unwrap().clone();
    genesis[11] = bytes(public_key(&RECOVERY_ADMIT));
    let signer = array([text("device"), bytes(device(&A))]);
    lineage[0] = signed_revision(genesis.clone(), signer.clone(), &A);
    genesis[4] = uint(2);
    genesis[5] = bytes(digest(&lineage[0]));
    genesis[6] = text("add");
    genesis[13] = array([array([bytes(device(&B)), bytes([63; 32])])]);
    admit_candidate(&mut genesis, &B, bytes([64; 16]));
    lineage[1] = signed_revision(genesis, signer, &A);
    let epoch = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    let verified = snapshot::verify(&epoch, &snapshot, NOW).unwrap();
    (epoch, verified, lineage)
}

fn end(log: &Sealed) -> Head {
    let Coordinate::Log(seq) = log.header.coordinate else {
        unreachable!()
    };
    Head {
        dot: Dot {
            epoch: log.header.epoch,
            device: log.header.device,
            seq,
        },
        digest: log.chain,
    }
}

fn seal_outbox(origin: &ararat_core::storage::Store, epoch: &Arc<Epoch>) -> Sealed {
    origin
        .seal_sync(epoch.clone(), Zeroizing::new(A), NOW)
        .unwrap()
        .unwrap()
}

#[test]
fn interruption_after_advancing_the_frozen_target_leaves_sqlite_behind_and_fences() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("install-fault");
    let (origin, _) = store(&path, &A, &epoch, &genesis, "Default");
    let remote = seal(&LogState::default(), &epoch, &B, Vec::new(), NOW);
    let relay = Relay::fixture(&epoch, &[end(&remote)], &snapshot, &[&remote]);
    let before = origin.independent_pins().unwrap().unwrap();
    let staged = relay.stage(&epoch, before.clone(), false).unwrap();
    pins(&path)
        .fail_after_write
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        origin
            .install_sync(epoch, staged, NOW)
            .unwrap_err()
            .0
            .contains("Interrupted")
    );
    drop(origin);
    let (reopened, _) = reopen(&path);
    assert!(reopened.sync_state().unwrap().heads().is_empty());
    assert_eq!(
        reopened.independent_pins().unwrap().unwrap().heads,
        vec![end(&remote)]
    );
    assert_eq!(
        reopened.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    );
}

#[test]
fn frozen_target_confirms_lost_ack_but_rejects_a_fork_and_a_stale_empty_head() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("frozen");
    let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(workspace.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let sealed = seal_outbox(&origin, &epoch);
    origin.sync_mark_sent(sealed.header.name).unwrap();
    let fake = Relay::fixture(&epoch, &[end(&sealed)], &snapshot, &[&sealed]);
    let staged = fake
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), true)
        .unwrap();
    origin.install_sync(epoch.clone(), staged, NOW).unwrap();
    assert_eq!(origin.sync_pending().unwrap().sealed, 0);
    assert_eq!(
        origin.independent_pins().unwrap().unwrap().heads,
        vec![end(&sealed)]
    );
    let stale = Relay::fixture(&epoch, &[], &snapshot, &[]);
    assert!(
        stale
            .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
            .is_err()
    );

    let (forked_writer, mut workspace) = store(&temporary("fork"), &A, &epoch, &genesis, "Default");
    forked_writer
        .write_confirmed(workspace.create_space("owner", "Two", "two").unwrap())
        .unwrap();
    let different = seal_outbox(&forked_writer, &epoch);
    assert_ne!(different.chain, sealed.chain);
    let stage = fake
        .stage(
            &epoch,
            forked_writer.independent_pins().unwrap().unwrap(),
            true,
        )
        .unwrap();
    assert!(
        forked_writer
            .install_sync(epoch.clone(), stage, NOW)
            .is_err()
    );
    assert_eq!(
        forked_writer.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    );
    let (untracked, _) = store(&temporary("untracked-own"), &A, &epoch, &genesis, "Default");
    let stage = fake
        .stage(
            &epoch,
            untracked.independent_pins().unwrap().unwrap(),
            false,
        )
        .unwrap();
    assert!(untracked.install_sync(epoch, stage, NOW).is_err());
    assert_eq!(
        untracked.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    );
}

#[test]
fn checkpoint_rebase_reseals_only_after_proven_absence_and_preserves_concurrent_fields() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("checkpoint");
    let (origin, mut local) = store(&path, &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(local.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw, NOW)
        .unwrap();
    origin
        .write_confirmed(
            local
                .create_tab("owner", "https://example.test/old")
                .unwrap(),
        )
        .unwrap();
    let id = local.selected("owner").unwrap().to_owned();
    let second = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), second.header.name, second.raw, NOW)
        .unwrap();
    origin
        .write_confirmed(local.set_tab_url(&id, "https://example.test/new").unwrap())
        .unwrap();
    let uncertain = seal_outbox(&origin, &epoch);
    origin.sync_mark_sent(uncertain.header.name).unwrap();

    let mut remote = origin.sync_state().unwrap();
    let key = Key::v1("item", &id);
    let raw = remote.winners()[&key].operation.body.clone().unwrap();
    let Some(Body::Item(mut item)) = records::parse(&key, &raw).unwrap() else {
        panic!("expected item");
    };
    let ItemBodyKind::Tab { saved_title, .. } = &mut item.kind else {
        panic!("expected tab");
    };
    *saved_title = Some("Remote saved title".into());
    let edit = Operation {
        key: key.clone(),
        verb: Verb::Put,
        body: Some(serde_json::to_vec(&item).unwrap()),
    };
    let update = seal(&remote, &epoch, &B, vec![edit], NOW + 1);
    apply(&mut remote, &epoch, &update, NOW + 1);
    let checkpoint = snapshot::seal(&epoch, &remote, Purpose::Periodic, [19; 16], &B).unwrap();
    let fake = Relay::fixture(&epoch, &remote.heads(), &checkpoint, &[]);
    let stage = fake
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), true)
        .unwrap();
    origin.install_sync(epoch.clone(), stage, NOW + 1).unwrap();
    let reissued = seal_outbox(&origin, &epoch);
    assert_ne!(reissued.header.name, uncertain.header.name);
    assert_eq!(reissued.header.coordinate, uncertain.header.coordinate);
    assert_eq!(
        reissued.header.checkpoint,
        Some(digest(&checkpoint.manifest))
    );
    let installed = origin
        .receive_sync(epoch, reissued.header.name, reissued.raw, NOW + 1)
        .unwrap();
    assert!(
        matches!(&installed.items[&id].kind, ararat_core::model::ItemKind::Tab { url, saved_title }
        if url == "https://example.test/new" && saved_title.as_deref() == Some("Remote saved title"))
    );
}

#[test]
fn verified_prefix_lifts_only_the_confirmed_historical_clock_bound() {
    let (epoch, _, snapshot, _) = fixture();
    let future = seal(&LogState::default(), &epoch, &B, Vec::new(), NOW + 300_001);
    let fake = Relay::fixture(&epoch, &[end(&future)], &snapshot, &[&future]);
    let client = Client::new(&fake, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catchup = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW,
        recovery_approval: None,
    };
    assert!(
        catchup
            .verified_prefix(&client, &[end(&future)], false)
            .is_err()
    );
    let prefix = catchup
        .verified_prefix(&client, &[end(&future)], true)
        .unwrap();
    assert_eq!(prefix.frozen, vec![end(&future)]);
    assert_eq!(prefix.state.high_water().millis, NOW + 300_001);
}

fn prepare(store: &ararat_core::storage::Store, staged: Staged, replacing: bool) -> Staged {
    store
        .prepare_sync_profiles(staged, replacing, |count, _, _| {
            Ok((0..count)
                .map(|_| {
                    let mut id = [0; 16];
                    getrandom::fill(&mut id).unwrap();
                    format!("Sync-{}", hex(&id))
                })
                .collect())
        })
        .unwrap()
}

fn added_profile() -> Operation {
    Operation {
        key: Key::v1("profile_name", &hex(&[77; 16])),
        verb: Verb::Create,
        body: Some(
            serde_json::to_vec(&ararat_core::model::ProfileName {
                name: "Shared".into(),
                user_renamed: true,
            })
            .unwrap(),
        ),
    }
}

fn insert_held_binding(path: &std::path::Path) -> Vec<u8> {
    let db = rusqlite::Connection::open(path).unwrap();
    let intent = format!("[{}]", include_str!("fixtures/sync-v1/held.json")).into_bytes();
    db.execute("INSERT INTO sync_outbox(intent,status) VALUES (?1,'blocked')", [&intent]).unwrap();
    db.execute("INSERT INTO records(kind,id,body) VALUES ('key_binding','new_tab','null')", []).unwrap();
    intent
}

#[test]
fn confirmed_recovery_uses_the_signed_floor_and_preserves_the_excluded_local_copy() {
    use ararat_core::sync::roster::RecoveryApproval;
    let (epoch, genesis, mut lineage) = recovery_fixture();
    let admit = RECOVERY_ADMIT;
    let path = temporary("recovery-floor");
    let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    let mut ops = workspace.create_space("owner", "Kept", "kept").unwrap();
    ops.extend(
        workspace
            .create_tab("owner", "https://example.test/kept")
            .unwrap(),
    );
    let gone = workspace.selected("owner").unwrap().to_owned();
    ops.extend(workspace.create_tab("owner", "https://example.test/kept").unwrap());
    let deletion = Operation { key: Key::v1("item", &gone), verb: Verb::Delete, body: None };
    let kept = workspace.selected("owner").unwrap().to_owned();
    origin.write_confirmed(ops).unwrap();
    let shared = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), shared.header.name, shared.raw.clone(), NOW)
        .unwrap();
    let mut ops = workspace
        .set_tab_url(&kept, "https://example.test/local")
        .unwrap();
    ops.extend(
        workspace
            .create_space("owner", "Before recovery", "first")
            .unwrap(),
    );
    origin.write_confirmed(ops).unwrap();
    let excluded = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(
            epoch.clone(),
            excluded.header.name,
            excluded.raw.clone(),
            NOW,
        )
        .unwrap();
    origin
        .write_confirmed(
            workspace
                .create_tab("owner", "https://example.test/pending")
                .unwrap(),
        )
        .unwrap();
    let uncertain = seal_outbox(&origin, &epoch);
    origin.sync_mark_sent(uncertain.header.name).unwrap();

    let mut cut = LogState::default();
    apply(&mut cut, &epoch, &shared, NOW);
    let pending: Vec<u8> = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT intent FROM sync_outbox", [], |row| row.get(0))
        .unwrap();
    let held = insert_held_binding(&path);
    let future = seal(
        &cut,
        &epoch,
        &B,
        vec![added_profile(), deletion, note(&kept)],
        NOW + 300_001,
    );
    apply(&mut cut, &epoch, &future, NOW + 300_001);
    let candidate = [73; 32];
    let floor = Clock {
        millis: NOW,
        counter: 0,
        device: device(&candidate),
    };
    let secret = [74; 32];
    let snapshot =
        snapshot::seal_rotation(&epoch, &cut, &secret, [75; 16], &candidate, Some(floor)).unwrap();
    let manifest = digest(&snapshot.manifest);
    let mut frozen = vec![end(&future), end(&excluded)];
    frozen.sort_by_key(|head| head.dot.device);
    let old = decode(lineage.last().unwrap(), 4096).unwrap();
    let mut statement = old.as_array().unwrap()[0].as_array().unwrap().clone();
    statement[3] = uint(2);
    statement[4] = uint(3);
    statement[5] = bytes(epoch.roster_tip());
    statement[6] = text("recover-rotate");
    statement[7] = array(
        statement[7]
            .as_array()
            .unwrap()
            .iter()
            .filter(|member| member.as_array().unwrap()[0] != bytes(device(&B)))
            .cloned(),
    );
    admit_candidate(&mut statement, &candidate, Value::Null);
    statement[8] = bytes([55; 32]);
    statement[9] = bytes(public_key(&epoch_key(&secret, GROUP, 2, "relay")));
    statement[10] = bytes([56; 32]);
    statement[11] = bytes([57; 32]);
    statement[12] = bytes([58; 32]);
    statement[13] = array(
        statement[7]
            .as_array()
            .unwrap()
            .iter()
            .map(|member| array([member.as_array().unwrap()[0].clone(), bytes([59; 32])])),
    );
    statement[14] = array([bytes(manifest), array(cut.heads().iter().map(Head::value))]);
    statement[16] = epoch
        .roster()
        .sign_recovery(
            &RecoveryApproval {
                frozen,
                cutoff: cut.heads(),
                manifest,
                floor: Some(floor),
            },
            &admit,
        )
        .unwrap();
    let signer = array([text("recovery"), bytes(public_key(&admit))]);
    let mut altered = statement.clone();
    let mut approval = altered[16].as_array().unwrap().clone();
    approval[1] = Clock {
        millis: NOW - 1,
        ..floor
    }
    .value();
    altered[16] = array(approval);
    lineage.push(signed_revision(altered, signer.clone(), &admit));
    assert!(Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &secret).is_err());
    lineage.pop();
    lineage.push(signed_revision(statement, signer, &admit));
    let recovered = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &secret).unwrap(),
    );
    assert_eq!(
        snapshot::verify(&recovered, &snapshot, NOW)
            .unwrap()
            .state()
            .high_water(),
        floor
    );
    let relay = Relay::fixture(&recovered, &[], &snapshot, &[]);
    let pins = origin.independent_pins().unwrap().unwrap();
    assert!(
        relay
            .stage_confirmed(&recovered, pins.clone(), true, None, &secret)
            .is_err()
    );
    let staged = relay
        .stage_confirmed(
            &recovered,
            pins,
            true,
            Some(recovered.roster_tip()),
            &secret,
        )
        .unwrap();
    let installed = origin
        .install_sync(recovered.clone(), prepare(&origin, staged, false), NOW)
        .unwrap();
    assert_eq!(
        installed.profile_display_name(
            installed
                .bound_directory(ararat_core::model::ProfileId([77; 16]))
                .unwrap()
        ),
        "Shared"
    );
    assert_eq!(
        origin.sync_state().unwrap().winners()[&note(&kept).key]
            .operation
            .body
            .as_deref(),
        Some(NOTE)
    );
    assert_eq!(installed.spaces.len(), 1);
    assert_eq!(installed.spaces[0].id, "kept");
    assert_eq!(installed.history_purges.len(), 1);
    assert_eq!(installed.history_purges.values().next().unwrap().1, gone);
    assert_ne!(installed.items[&kept].kind, workspace.items[&kept].kind);
    assert_eq!(
        installed.items[&kept].lifecycle,
        ararat_core::model::Lifecycle::Open
    );
    assert_eq!(installed.profile_directories().len(), 2);
    assert_eq!(origin.sync_pending().unwrap().queued, 0);
    assert_eq!(origin.sync_pending().unwrap().sealed, 0);
    let backup: (Vec<u8>, Vec<u8>) = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row(
            "SELECT records, intents FROM sync_previous_local WHERE revision = ?1",
            [recovered.roster_tip()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(
        String::from_utf8(backup.0)
            .unwrap()
            .contains("Before recovery")
    );
    let intents: Vec<Vec<u8>> = serde_json::from_slice(&backup.1).unwrap();
    assert_eq!(intents, vec![pending, held]);
    assert_eq!(installed.key_binding_overrides["new_tab"], None);
    assert_eq!(origin.sync_pending().unwrap().blocked, 1);
}

#[test]
fn signed_replacement_caps_old_stream_and_traverses_the_retired_sponsor() {
    use ararat_core::sync::{crypto::public_key, roster::Replacement};
    let (epoch, genesis, snapshot, mut lineage) = fixture();
    let path = temporary("replacement");
    let (local, mut workspace) = store(&path, &B, &epoch, &genesis, "Default");
    let mut ops = workspace
        .create_space("owner", "Shared first", "first")
        .unwrap();
    ops.extend(
        workspace
            .create_tab("owner", "https://example.test/kept")
            .unwrap(),
    );
    let gone = workspace.selected("owner").unwrap().to_owned();
    ops.extend(workspace.create_tab("owner", "https://example.test/kept").unwrap());
    let deletion = Operation { key: Key::v1("item", &gone), verb: Verb::Delete, body: None };
    let kept = workspace.selected("owner").unwrap().to_owned();
    local.write_confirmed(ops).unwrap();
    let final_log = local
        .seal_sync(epoch.clone(), Zeroizing::new(B), NOW)
        .unwrap()
        .unwrap();
    local
        .receive_sync(
            epoch.clone(),
            final_log.header.name,
            final_log.raw.clone(),
            NOW,
        )
        .unwrap();
    let state = local.sync_state().unwrap();
    insert_held_binding(&path);
    let suffix = seal(&state, &epoch, &B, Vec::new(), NOW);
    let replacement = [70; 32];
    let proposed = epoch
        .roster()
        .self_replacement(
            &B,
            &replacement,
            Replacement {
                seal: [71; 32],
                final_head: Some(end(&final_log)),
                handoff_hash: [72; 32],
            },
        )
        .unwrap();
    lineage.push(proposed);
    let next = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    assert_eq!(
        next.roster()
            .removal_candidates(&[device(&B)], device(&A))
            .unwrap(),
        vec![device(&replacement)]
    );
    assert!(next.open(&final_log.raw, &final_log.header.name).is_ok());
    assert!(next.open(&suffix.raw, &suffix.header.name).is_err());
    local
        .write_confirmed(
            workspace
                .set_tab_url(&kept, "https://example.test/local")
                .unwrap(),
        )
        .unwrap();
    local
        .write_confirmed(
            workspace
                .create_space("owner", "Local to preview", "pending")
                .unwrap(),
        )
        .unwrap();
    let remote = seal(
        &state,
        &epoch,
        &A,
        vec![added_profile(), deletion, note(&kept)],
        NOW + 1,
    );
    let mut heads = [end(&remote), end(&final_log)];
    heads.sort_by_key(|head| head.dot.device);
    let relay = Relay::fixture(&next, &heads, &snapshot, &[&final_log, &remote]);
    let staged = || {
        relay
            .stage(&next, local.independent_pins().unwrap().unwrap(), false)
            .unwrap()
    };
    assert!(
        local
            .install_reenrollment(
                next.clone(),
                staged(),
                device(&replacement),
                next.roster_tip()
            )
            .is_err()
    );
    assert!(
        local
            .fence_removed_sync(next.roster(), next.roster_tip(), 1)
            .unwrap()
    );
    assert!(
        local
            .install_reenrollment(next.clone(), staged(), device(&replacement), [0; 32])
            .is_err()
    );
    let installed = local
        .install_reenrollment(
            next.clone(),
            prepare(&local, staged(), true),
            device(&replacement),
            next.roster_tip(),
        )
        .unwrap();
    assert_eq!(
        local.sync_state().unwrap().winners()[&note(&kept).key]
            .operation
            .body
            .as_deref(),
        Some(NOTE)
    );
    assert_eq!(installed.spaces.len(), 1);
    assert_eq!(installed.spaces[0].title, "Shared first");
    assert_eq!(installed.key_binding_overrides["new_tab"], None);
    assert_eq!(local.sync_pending().unwrap().blocked, 1);
    assert_eq!(installed.history_purges.len(), 1);
    assert_eq!(installed.history_purges.values().next().unwrap().1, gone);
    assert_ne!(installed.items[&kept].kind, workspace.items[&kept].kind);
    assert_eq!(
        installed.items[&kept].lifecycle,
        ararat_core::model::Lifecycle::Open
    );
    assert_eq!(
        installed.profile_display_name(
            installed
                .bound_directory(ararat_core::model::ProfileId([77; 16]))
                .unwrap()
        ),
        "Shared"
    );
    assert_eq!(
        local.independent_pins().unwrap().unwrap().device,
        device(&replacement)
    );
    assert!(
        local
            .seal_sync(next.clone(), Zeroizing::new(B), NOW)
            .is_err()
    );
    assert!(
        local
            .seal_sync(next, Zeroizing::new(replacement), NOW)
            .unwrap()
            .is_none()
    );
}

fn replacement_checkpoint(author: &[u8; 32], include_suffix: bool) -> (Epoch, Snapshot) {
    use ararat_core::sync::roster::Replacement;
    let (epoch, _, _, mut lineage) = fixture();
    let mut state = LogState::default();
    let first_key = Key::v1("future_item", "before-replacement");
    let first = seal(
        &state,
        &epoch,
        &B,
        vec![Operation {
            key: first_key,
            verb: Verb::Put,
            body: Some(b"true".to_vec()),
        }],
        NOW,
    );
    apply(&mut state, &epoch, &first, NOW);
    if include_suffix {
        let suffix = seal(
            &state,
            &epoch,
            &B,
            vec![Operation {
                key: Key::v1("future_item", "after-replacement"),
                verb: Verb::Put,
                body: Some(b"true".to_vec()),
            }],
            NOW + 1,
        );
        apply(&mut state, &epoch, &suffix, NOW + 1);
    }
    let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [99; 16], author).unwrap();
    lineage.push(
        epoch
            .roster()
            .self_replacement(
                &B,
                &[70; 32],
                Replacement {
                    seal: [71; 32],
                    final_head: Some(end(&first)),
                    handoff_hash: [72; 32],
                },
            )
            .unwrap(),
    );
    (
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
        checkpoint,
    )
}

#[test]
fn periodic_checkpoint_requires_an_author_still_in_the_verified_roster() {
    let (next, previous_author) = replacement_checkpoint(&B, false);
    assert!(snapshot::verify(&next, &previous_author, NOW + 1).is_err());
}

#[test]
fn an_active_checkpoint_author_may_retain_a_retired_dot_only_through_its_final_head() {
    let (next, past_final) = replacement_checkpoint(&A, true);
    assert!(snapshot::verify(&next, &past_final, NOW + 1).is_err());
    let (next, at_final) = replacement_checkpoint(&A, false);
    let verified = snapshot::verify(&next, &at_final, NOW + 1).unwrap();
    assert!(
        verified
            .state()
            .winners()
            .contains_key(&Key::v1("future_item", "before-replacement"))
    );
}

#[test]
fn recovery_candidates_cross_retired_admissions_and_the_initiating_device() {
    use ararat_core::sync::roster::Replacement;
    let (_, _, mut lineage) = recovery_fixture();
    let admit = RECOVERY_ADMIT;
    let recovered = [50; 32];
    let first_pair = [51; 32];
    let replacement = [52; 32];
    let second_pair = [53; 32];
    for (signer, seed, candidate, rendezvous) in [
        (
            array([text("recovery"), bytes(public_key(&admit))]),
            admit,
            recovered,
            Value::Null,
        ),
        (
            array([text("device"), bytes(device(&recovered))]),
            recovered,
            first_pair,
            bytes([7; 16]),
        ),
    ] {
        let predecessor = lineage.last().unwrap();
        let original = decode(predecessor, 4096).unwrap();
        let mut statement = original.as_array().unwrap()[0].as_array().unwrap().clone();
        statement[4] = uint(lineage.len() as u64 + 1);
        statement[5] = bytes(digest(predecessor));
        statement[6] = text("add");
        statement[13] = array([array([bytes(device(&candidate)), bytes([61; 32])])]);
        admit_candidate(&mut statement, &candidate, rendezvous);
        lineage.push(signed_revision(statement, signer, &seed));
    }
    let roster =
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap();
    let change = roster
        .roster()
        .self_replacement(
            &first_pair,
            &replacement,
            Replacement {
                seal: [62; 32],
                final_head: None,
                handoff_hash: [63; 32],
            },
        )
        .unwrap();
    let original = decode(&change, 4096).unwrap();
    let mut statement = original.as_array().unwrap()[0].as_array().unwrap().clone();
    lineage.push(change);
    statement[4] = uint(lineage.len() as u64 + 1);
    statement[5] = bytes(digest(lineage.last().unwrap()));
    statement[6] = text("add");
    statement[13] = array([array([bytes(device(&second_pair)), bytes([64; 32])])]);
    admit_candidate(&mut statement, &second_pair, bytes([8; 16]));
    let signer = array([text("device"), bytes(device(&replacement))]);
    lineage.push(signed_revision(statement, signer, &replacement));
    let roster =
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap();
    let mut expected = vec![device(&recovered), device(&second_pair)];
    expected.sort();
    assert_eq!(
        roster
            .roster()
            .removal_candidates(&[], device(&replacement))
            .unwrap(),
        expected
    );
    assert!(
        roster
            .roster()
            .removal_candidates(&[device(&replacement)], device(&replacement))
            .is_err()
    );
}

fn rotate_cut(epoch: &Epoch, cut: &LogState, mut lineage: Vec<Vec<u8>>, next_secret: [u8; 32]) -> (Arc<Epoch>, Snapshot) {
    let replacement =
        snapshot::seal_rotation(epoch, cut, &next_secret, [77; 16], &A, None).unwrap();
    let old = decode(lineage.last().unwrap(), 4096).unwrap();
    let old = old.as_array().unwrap();
    let mut next = old[0].as_array().unwrap().clone();
    next[3] = uint(2);
    next[4] = uint(3);
    next[5] = bytes(epoch.roster_tip());
    next[6] = text("rotate");
    next[8] = bytes([85; 32]);
    next[9] = bytes(public_key(&epoch_key(&next_secret, GROUP, 2, "relay")));
    next[10] = bytes([86; 32]);
    next[11] = bytes([87; 32]);
    next[12] = bytes([88; 32]);
    let mut recipients = [device(&A), device(&B)];
    recipients.sort();
    next[13] = array(recipients.map(|id| array([bytes(id), bytes([89; 32])])));
    next[14] = array([
        bytes(digest(&replacement.manifest)),
        array(cut.heads().iter().map(Head::value)),
    ]);
    next[15] = Value::Null;
    let statement = array(next);
    let signer = array([text("device"), bytes(device(&A))]);
    let signature = sign(
        &A,
        &array([
            text("ararat-sync/v1/roster"),
            statement.clone(),
            signer.clone(),
        ]),
    );
    lineage.push(encode(&array([statement, signer, bytes(signature)])));
    let rotated = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &next_secret).unwrap(),
    );
    (rotated, replacement)
}

#[test]
fn rotation_installs_old_frontiers_and_rebases_a_pending_edit_to_sequence_one() {
    let (epoch, genesis, _, lineage) = fixture();
    let path = temporary("rotation");
    let (origin, mut local) = store(&path, &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(local.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw, NOW)
        .unwrap();
    origin
        .write_confirmed(
            local
                .create_tab("owner", "https://example.test/pending")
                .unwrap(),
        )
        .unwrap();
    let cut = origin.sync_state().unwrap();
    let (rotated, replacement) = rotate_cut(&epoch, &cut, lineage, [76; 32]);
    let fake = Relay::fixture(&rotated, &[], &replacement, &[]);
    let stage = fake
        .stage(&rotated, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let workspace = origin.install_sync_if_changed(rotated.clone(), stage, NOW).unwrap().unwrap();
    assert_eq!(workspace.spaces[0].title, "One");
    let rebased = seal_outbox(&origin, &rotated);
    assert_eq!(rebased.header.coordinate, Coordinate::Log(1));
    assert_eq!(rebased.header.epoch, 2);
    assert!(rebased.header.previous.is_none());
    assert_eq!(rebased.header.checkpoint, Some(rotated.base()));
}

#[test]
fn a_selected_tombstone_creates_one_local_replacement_across_replay_and_restart() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("selected");
    let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(workspace.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    origin
        .write_confirmed(
            workspace
                .create_tab("owner", "https://example.test/selected")
                .unwrap(),
        )
        .unwrap();
    let id = workspace.selected("owner").unwrap().to_owned();
    let tab = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), tab.header.name, tab.raw.clone(), NOW)
        .unwrap();
    let mut remote = origin.sync_state().unwrap();
    let delete = seal(
        &remote,
        &epoch,
        &B,
        vec![Operation {
            key: Key::v1("item", &id),
            verb: Verb::Delete,
            body: None,
        }],
        NOW + 1,
    );
    apply(&mut remote, &epoch, &delete, NOW + 1);
    let relay = Relay::fixture(&epoch, &remote.heads(), &snapshot, &[&first, &tab, &delete]);
    let prior = Relay::fixture(&epoch, &[end(&tab)], &snapshot, &[&first, &tab]);
    assert!(ordinary(&origin, &prior, &epoch, NOW).is_some());
    assert!(ordinary(&origin, &prior, &epoch, NOW).is_none());
    let installed = ordinary(&origin, &relay, &epoch, NOW + 1).unwrap();
    let replacement = installed.selected("owner").unwrap().to_owned();
    let purges = installed.history_purges.clone();
    assert_eq!(purges.len(), 1);
    let (profile, item, time) = purges.values().next().unwrap();
    assert_eq!(*profile, ararat_core::model::Profile::Default);
    assert_eq!(item, &id);
    assert!(*time > workspace.items[&id].lifecycle_changed_at);
    assert_ne!(replacement, id);
    assert!(!installed.items.contains_key(&id));
    assert_eq!(origin.sync_pending().unwrap().queued, 1);
    drop(origin);
    let (origin, _) = reopen(&path);
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let installed = origin.install_sync(epoch, staged, NOW + 2).unwrap();
    assert_eq!(installed.selected("owner"), Some(replacement.as_str()));
    assert_eq!(installed.history_purges, purges);
    assert_eq!(origin.sync_pending().unwrap().queued, 1);
}

#[test]
fn a_selected_page_without_a_space_stays_pending_until_a_compatible_space_arrives() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("selected-waits");
    let (origin, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(workspace.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    origin
        .write_confirmed(
            workspace
                .create_tab("owner", "https://example.test/waits")
                .unwrap(),
        )
        .unwrap();
    let tab_id = workspace.selected("owner").unwrap().to_owned();
    let tab = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), tab.header.name, tab.raw.clone(), NOW)
        .unwrap();
    let mut remote = origin.sync_state().unwrap();
    let delete = seal(
        &remote,
        &epoch,
        &B,
        vec![
            Operation {
                key: Key::v1("item", &tab_id),
                verb: Verb::Delete,
                body: None,
            },
            Operation {
                key: Key::v1("space", &workspace.spaces[0].id),
                verb: Verb::Delete,
                body: None,
            },
        ],
        NOW + 1,
    );
    apply(&mut remote, &epoch, &delete, NOW + 1);
    let relay = Relay::fixture(&epoch, &remote.heads(), &snapshot, &[&first, &tab, &delete]);
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let mut installed = origin.install_sync(epoch.clone(), staged, NOW + 1).unwrap();
    assert!(installed.spaces.is_empty());
    for _ in 0..3 { assert!(ordinary(&origin, &relay, &epoch, NOW + 1).is_some()); }
    assert_eq!(origin.sync_pending().unwrap().queued, 0);
    drop(origin);
    installed.create_space("owner", "Two", "two").unwrap();
    let key = Key::v1("space", &installed.spaces[0].id);
    let body = records::project(&installed).unwrap()[&key].clone();
    let create = seal(
        &remote,
        &epoch,
        &B,
        vec![Operation {
            key,
            verb: Verb::Create,
            body: Some(body),
        }],
        NOW + 2,
    );
    apply(&mut remote, &epoch, &create, NOW + 2);
    let (origin, _) = reopen(&path);
    let relay = Relay::fixture(
        &epoch,
        &remote.heads(),
        &snapshot,
        &[&first, &tab, &delete, &create],
    );
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let installed = origin.install_sync(epoch, staged, NOW + 2).unwrap();
    let selected = installed.selected("owner").unwrap();
    assert_ne!(selected, tab_id);
    assert_eq!(
        installed.items[selected].membership.parent.as_deref(),
        Some(installed.spaces[0].today.as_str())
    );
    assert_eq!(origin.sync_pending().unwrap().queued, 1);
}

#[test]
fn edits_of_a_deleted_page_are_complete_and_the_selected_page_is_made_again() {
    let (epoch, genesis, snapshot, _) = fixture();
    let (origin, mut local) = store(&temporary("dependent"), &A, &epoch, &genesis, "Default");
    origin
        .write_confirmed(local.create_space("owner", "One", "one").unwrap())
        .unwrap();
    let space = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), space.header.name, space.raw.clone(), NOW)
        .unwrap();
    origin
        .write_confirmed(
            local
                .create_tab("owner", "https://example.test/original")
                .unwrap(),
        )
        .unwrap();
    let id = local.selected("owner").unwrap().to_string();
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    origin
        .write_confirmed(
            local
                .set_tab_url(&id, "https://example.test/local")
                .unwrap(),
        )
        .unwrap();
    origin
        .write_confirmed(local.rename_tab(&id, "Local title").unwrap())
        .unwrap();
    let mut remote = origin.sync_state().unwrap();
    let deletion = seal(
        &remote,
        &epoch,
        &B,
        vec![Operation {
            key: Key::v1("item", &id),
            verb: Verb::Delete,
            body: None,
        }],
        NOW + 1,
    );
    apply(&mut remote, &epoch, &deletion, NOW + 1);
    let relay = Relay::fixture(
        &epoch,
        &remote.heads(),
        &snapshot,
        &[&space, &first, &deletion],
    );
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let workspace = origin.install_sync(epoch.clone(), staged, NOW + 1).unwrap();
    assert!(!workspace.items.contains_key(&id));
    let again = &workspace.items[workspace.selected("owner").unwrap()];
    assert_eq!(again.title.as_deref(), Some("Local title"));
    let pending = origin.sync_pending().unwrap();
    assert_eq!((pending.queued, pending.paused), (1, false));
    assert!(
        origin
            .seal_sync(epoch, Zeroizing::new(A), NOW + 1)
            .unwrap()
            .is_some()
    );
}

#[test]
fn a_restore_received_before_confirm_keeps_the_tab() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("clear-restored");
    let (origin, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    origin.write_confirmed(ws.create_space("owner", "One", "one").unwrap()).unwrap();
    origin.write_confirmed(ws.create_tab("owner", "https://example.test/").unwrap()).unwrap();
    let id = ws.selected("owner").unwrap().to_owned();
    origin.write_confirmed(ws.archive_item(&id).unwrap()).unwrap();
    while let Some(batch) = origin.seal_sync(epoch.clone(), Zeroizing::new(A), NOW).unwrap() {
        ws = origin.receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW).unwrap();
    }
    let listed = origin.sync_clear_preview(ws.clone(), Some(&ararat_core::model::Profile::Default)).unwrap();
    assert_eq!(listed, [id.clone()]);
    ws.restore_item("owner", &id).unwrap();
    let key = Key::v1("item", &id);
    let body = records::project(&ws).unwrap().remove(&key).unwrap();
    let batch = seal(&origin.sync_state().unwrap(), &epoch, &B, vec![Operation {
        key, verb: Verb::Put, body: Some(body),
    }], NOW + 1);
    let restored = origin.receive_sync(epoch, batch.header.name, batch.raw, NOW + 1).unwrap();
    assert!(!restored.is_archived(&id));
    assert!(origin.confirm_clear(listed).unwrap().is_none());
    assert!(origin.sync_advance_clear().unwrap().is_none());
    assert!(reopen(&path).1.items.contains_key(&id));
}

#[test]
fn clear_keeps_twenty_thousand_frozen_ids_across_restart_and_checkpoint_replacement() {
    use ararat_core::{model::Membership, sync::records::ItemBody};
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("clear-large");
    let (origin, mut fixture_workspace) = store(&path, &A, &epoch, &genesis, "Default");
    fixture_workspace
        .create_space("owner", "Archive", "one")
        .unwrap();
    let root = fixture_workspace.spaces[0].today.clone();
    let mut remote = LogState::default();
    let foundation = records::project(&fixture_workspace)
        .unwrap()
        .into_iter()
        .map(|(key, body)| Operation {
            verb: if key.kind == "space" {
                Verb::Create
            } else {
                Verb::Put
            },
            key,
            body: Some(body),
        })
        .collect();
    let initial = seal(&remote, &epoch, &B, foundation, NOW);
    apply(&mut remote, &epoch, &initial, NOW);
    for group in 0..16 {
        let tabs = (group * 1250..(group + 1) * 1250)
            .map(|number| {
                let body = ItemBody {
                    profile: hex(&PROFILE.0),
                    title: None,
                    kind: ItemBodyKind::Tab {
                        url: "https://example.test/archive".into(),
                        saved_title: None,
                    },
                    membership: Membership {
                        parent: Some(root.clone()),
                        order: "a".into(),
                        hlc: ararat_core::model::Hlc {
                            millis: NOW + group + 1,
                            counter: 0,
                            node: hex(&device(&B)),
                        },
                        previous_parent: None,
                    },
                    state: records::ItemState::Archived,
                    source_today: Some(root.clone()),
                    retention: None,
                    archived_at: Some(number / 2),
                };
                Operation {
                    key: Key::v1("item", &format!("archived-{number:05}")),
                    verb: Verb::Create,
                    body: Some(serde_json::to_vec(&body).unwrap()),
                }
            })
            .collect();
        let batch = seal(&remote, &epoch, &B, tabs, NOW + group + 1);
        apply(&mut remote, &epoch, &batch, NOW + group + 1);
    }
    let checkpoint = snapshot::seal(&epoch, &remote, Purpose::Periodic, [91; 16], &B).unwrap();
    let relay = Relay::fixture(&epoch, &remote.heads(), &checkpoint, &[]);
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let workspace = origin
        .install_sync(epoch.clone(), staged, NOW + 17)
        .unwrap();
    let mut frozen = origin
        .sync_clear_preview(workspace, Some(&ararat_core::model::Profile::Default))
        .unwrap();
    assert_eq!(frozen.len(), 20_000);
    let first_page = origin.confirm_clear(frozen.clone()).unwrap().unwrap();
    let remaining = first_page.archive();
    assert_eq!(remaining.len(), 19_936);
    assert_eq!(remaining[0].id, "archived-19998");
    assert_eq!(remaining[1].id, "archived-19999");
    assert_eq!(remaining.last().unwrap().lifecycle_changed_at, 32);
    assert_eq!(first_page.history_purges.len(), 64);
    drop(origin);

    let (origin, _) = reopen(&path);
    assert!(origin.sync_advance_clear().unwrap().is_none());
    let first = seal_outbox(&origin, &epoch);
    origin
        .receive_sync(epoch.clone(), first.header.name, first.raw, NOW + 17)
        .unwrap();
    let after_first = origin.sync_state().unwrap();
    let replacement =
        snapshot::seal(&epoch, &after_first, Purpose::Periodic, [92; 16], &B).unwrap();
    let relay = Relay::fixture(&epoch, &after_first.heads(), &replacement, &[]);
    let staged = relay
        .stage(&epoch, origin.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    origin
        .install_sync(epoch.clone(), staged, NOW + 18)
        .unwrap();
    let second_page = origin.sync_advance_clear().unwrap().unwrap();
    let remaining = second_page.archive();
    assert_eq!(remaining.len(), 19_872);
    assert_eq!(remaining[0].id, "archived-19998");
    assert_eq!(remaining[1].id, "archived-19999");
    assert_eq!(remaining.last().unwrap().lifecycle_changed_at, 64);
    assert_eq!(second_page.history_purges.len(), 128);
    let state = origin.sync_state().unwrap();
    frozen.sort_unstable();
    let mut remaining: Vec<_> = frozen
        .iter()
        .skip(64)
        .map(|id| Operation {
            key: Key::v1("item", id),
            verb: Verb::Delete,
            body: None,
        })
        .collect();
    let unlisted = ItemBody {
        profile: hex(&PROFILE.0),
        title: None,
        kind: ItemBodyKind::Tab {
            url: "https://example.test/unlisted".into(),
            saved_title: None,
        },
        membership: Membership {
            parent: Some(root.clone()),
            order: "b".into(),
            hlc: ararat_core::model::Hlc {
                millis: NOW + 100,
                counter: (remaining.len() / 3500) as u32,
                node: hex(&device(&B)),
            },
            previous_parent: None,
        },
        state: records::ItemState::Archived,
        source_today: Some(root),
        retention: None,
        archived_at: Some(0),
    };
    remaining.push(Operation {
        key: Key::v1("item", "unlisted"),
        verb: Verb::Create,
        body: Some(serde_json::to_vec(&unlisted).unwrap()),
    });
    let rows = state.winners();
    for (i, chunk) in remaining.chunks(3500).enumerate() {
        let state = origin.sync_state().unwrap();
        let operations = chunk
            .iter()
            .flat_map(|op| {
                records::expand(
                    op,
                    rows.get(&op.key)
                        .and_then(|entry| entry.operation.body.as_deref()),
                )
                .unwrap()
            })
            .collect();
        let head = state.head(&device(&B)).unwrap();
        let batch = epoch
            .seal(
                Header {
                    group: GROUP,
                    epoch: 1,
                    device: device(&B),
                    coordinate: Coordinate::Log(head.dot.seq + 1),
                    previous: Some(head.digest),
                    revision: epoch.revision(),
                    name: [0; 32],
                    checkpoint: Some(digest(&replacement.manifest)),
                    guard: None,
                },
                &encode(
                    &Log {
                        base: digest(&replacement.manifest),
                        dependencies: state.heads(),
                        clock: Clock {
                            millis: NOW + 100,
                            counter: i as u32,
                            device: device(&B),
                        },
                        operations,
                    }
                    .value(),
                ),
                &B,
            )
            .unwrap();
        origin
            .receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW + 100)
            .unwrap();
    }
    let installed = reopen(&path).1;
    assert_eq!(
        installed
            .archive()
            .into_iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["unlisted"]
    );
    assert!(origin.sync_advance_clear().unwrap().is_none());
    let db = rusqlite::Connection::open(path).unwrap();
    assert!(
        !db.query_row("SELECT EXISTS(SELECT 1 FROM sync_clear_cursor)", [], |r| {
            r.get::<_, bool>(0)
        })
        .unwrap()
    );
}

fn ordinary(
    db: &ararat_core::storage::Store,
    relay: &Relay,
    epoch: &Arc<Epoch>,
    now: u64,
) -> Option<ararat_core::model::Workspace> {
    let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let staged = CatchUp {
        epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, epoch.epoch(), "relay"),
        relay_millis: now,
        recovery_approval: None,
    }
    .receive(&client, db.independent_pins().unwrap().unwrap(), false, Some(db))
    .unwrap();
    db.install_sync_if_changed(epoch.clone(), prepare(db, staged, false), now)
        .unwrap()
}

#[path = "sync_catchup/idle.rs"]
mod idle;

#[path = "sync_catchup/unqueued.rs"]
mod unqueued;

#[path = "sync_catchup/recovery.rs"]
mod recovery;

#[test]
fn profile_added_after_pairing_appears_with_its_space_and_tabs() {
    use ararat_core::model::{ArchiveAfter, Profile};

    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("observer");
    let (reader, _) = store(&path, &B, &epoch, &genesis, "Default");
    let (writer, mut ws) = store(&temporary("author"), &A, &epoch, &genesis, "Default");
    writer
        .write_confirmed(ws.create_space("w", "Home", "home").unwrap())
        .unwrap();
    let first = seal_outbox(&writer, &epoch);
    writer
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    let install = |reader: &ararat_core::storage::Store, logs: &[&Sealed]| {
        let relay = Relay::fixture(&epoch, &[end(logs.last().unwrap())], &snapshot, logs);
        ordinary(reader, &relay, &epoch, NOW).unwrap()
    };
    assert_eq!(install(&reader, &[&first]).spaces[0].id, "home");
    let idle = Relay::fixture(&epoch, &[end(&first)], &snapshot, &[&first]);
    assert!(ordinary(&reader, &idle, &epoch, NOW).is_some());
    assert!(ordinary(&reader, &idle, &epoch, NOW).is_none());

    let mut ops = ws
        .register_profile_bindings(vec!["Profile 1".into()], false)
        .unwrap();
    let profile = ws.logical_profile_id("Profile 1").unwrap();
    let space = ws
        .create_space_in_profile_ops("Late", "late", "Profile 1")
        .unwrap();
    for op in &space {
        ws.apply(op);
    }
    ops.extend(space);
    ops.extend(ws.show_space("w", "late").unwrap());
    let mut tabs = Vec::new();
    for url in ["https://one.test", "https://two.test"] {
        ops.extend(ws.create_tab("w", url).unwrap());
        tabs.push(ws.selected("w").unwrap().to_owned());
    }
    ops.extend(ws.set_archive_after(Profile::from_directory("Profile 1"), ArchiveAfter::Days7));
    writer.write_confirmed(ops).unwrap();
    let second = seal_outbox(&writer, &epoch);
    let logs = [&first, &second];
    let received = install(&reader, &logs);
    assert!(received.bound_directory(profile).is_some());
    let state = reader.sync_state().unwrap();
    assert_eq!(state.head(&device(&A)).unwrap(), end(&second));
    let winners = state.winners();
    assert!(winners.contains_key(&Key::v1("profile_name", &hex(&profile.0))));
    assert!(winners.contains_key(&Key::v1("space", "late")));
    for tab in &tabs {
        assert!(winners.contains_key(&Key::v1("item", tab)));
        assert_eq!(received.items[tab].profile_id, Some(profile));
    }
    drop(reader);
    let (reader, _) = reopen(&path);
    let records = install(&reader, &logs);
    assert_eq!(reader.sync_pending().unwrap(), Default::default());
    let mut view = records;
    view.repair_tree();
    view.collapse_splits();
    let directory = view
        .bound_directory(profile)
        .expect("B must assign a local profile");
    assert_ne!(directory, "Default");
    assert_eq!(received.bound_directory(profile), Some(directory));
    assert_eq!(view.profile_display_name(directory), "Profile 1");
    assert_eq!(
        view.spaces
            .iter()
            .find(|space| space.id == "late")
            .unwrap()
            .profile
            .directory(),
        directory
    );
    assert_eq!(
        view.archive_after[&Profile::from_directory(directory)],
        ArchiveAfter::Days7
    );
    for tab in tabs {
        assert_eq!(view.space_of(&tab).unwrap().id, "late");
        assert!(!view.is_archived(&tab));
    }
}

#[test]
fn a_second_clear_waits_for_the_first_partial_page() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("clear-again");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("owner", "One", "one").unwrap();
    let mut ids = Vec::new();
    for n in 0..2 {
        ops.extend(ws.create_tab("owner", &format!("https://example.test/{n}")).unwrap());
        let id = ws.selected("owner").unwrap().to_owned();
        ops.extend(ws.archive_item(&id).unwrap());
        ids.push(id);
    }
    db.write_confirmed(ops).unwrap();
    while let Some(batch) = db.seal_sync(epoch.clone(), Zeroizing::new(A), NOW).unwrap() {
        db.receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW).unwrap();
    }
    db.confirm_clear(vec![ids[0].clone()]).unwrap().unwrap();
    assert!(db.confirm_clear(ids.clone()).unwrap().is_none());
    let first = seal_outbox(&db, &epoch);
    db.receive_sync(epoch, first.header.name, first.raw, NOW).unwrap();
    let second = db.sync_advance_clear().unwrap().unwrap();
    assert!(ids.iter().all(|id| !second.items.contains_key(id)));
}

#[test]
fn checkpoint_deletions_survive_restart_and_one_acknowledgement_stops_replay() {
    use ararat_core::model::{Kind, Op, Profile};
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("checkpoint-purges");
    let (db, mut local) = store(&path, &A, &epoch, &genesis, "Default");
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://example.test/").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    local.items.get_mut(&id).unwrap().membership.hlc = ararat_core::model::Hlc {
        millis: NOW + 1, counter: 0, node: hex(&device(&B)),
    };
    let mut projected = records::project(&local).unwrap();
    let tab = projected.remove(&Key::v1("item", &id)).unwrap();
    projected.retain(|key, _| key.kind != "last_selected");
    let mut state = LogState::default();
    let (peer, _) = store(&temporary("direct-purges"), &A, &epoch, &genesis, "Default");
    let mut append = |ops, now| {
        let batch = seal(&state, &epoch, &B, ops, now);
        apply(&mut state, &epoch, &batch, now);
        peer.receive_sync(epoch.clone(), batch.header.name, batch.raw, now).unwrap();
    };
    append(projected.into_iter().map(|(key, body)| Operation {
        verb: if key.kind == "space" { Verb::Create } else { Verb::Put },
        key, body: Some(body),
    }).collect(), NOW);
    let keys = || (0..3000).map(|i| Key::v1("item", &format!("tab-{i}")));
    for (n, chunk) in keys().collect::<Vec<_>>().chunks(1500).enumerate() {
        let mut body: records::ItemBody = serde_json::from_slice(&tab).unwrap();
        body.membership.hlc.millis += n as u64;
        let tab = serde_json::to_vec(&body).unwrap();
        append(chunk.iter().map(|key| Operation {
            key: key.clone(), verb: Verb::Create, body: Some(tab.clone()),
        }).collect(), NOW + 1 + n as u64);
    }
    let install = |db: &ararat_core::storage::Store, state: &LogState, nonce, proof: Option<&Sealed>| {
        let checkpoint = snapshot::seal(&epoch, state, Purpose::Periodic, [nonce; 16], &B).unwrap();
        let mut relay = Relay::fixture(&epoch, &state.heads(), &checkpoint, &[]);
        if let Some(log) = proof {
            let mut link = decode(&log.raw, LOG_LIMIT + 1024).unwrap();
            let fields = link.as_array_mut().unwrap();
            fields[2] = bytes(digest(fields[2].as_bytes().unwrap()));
            relay.insert(&format!("/v1/groups/{}/epochs/{}/proofs?device={}&after=3&limit=32",
                base64url(&epoch.group()), epoch.epoch(), base64url(&device(&B))),
                encode(&array([array([link]), Value::Null])));
        }
        let staged = relay.stage(&epoch, db.independent_pins().unwrap().unwrap(), false).unwrap();
        db.install_sync(epoch.clone(), staged, NOW + 5).unwrap()
    };
    let before = install(&db, &state, 80, None);
    assert!(before.history_purges.is_empty());
    let deletes = keys().map(|key| Operation { key, verb: Verb::Delete, body: None }).collect();
    let batch = seal(&state, &epoch, &B, deletes, NOW + 3);
    apply(&mut state, &epoch, &batch, NOW + 3);
    let direct = peer.receive_sync(epoch.clone(), batch.header.name, batch.raw.clone(), NOW + 4).unwrap();
    assert_eq!(direct.history_purges.len(), 3000);
    drop(peer);
    let after = install(&db, &state, 81, Some(&batch));
    assert_eq!(after.history_purges.len(), 3000);
    assert!(after.history_purges.values().all(|(profile, item, stamp)| {
        *profile == Profile::Default && !after.items.contains_key(item)
            && *stamp > before.items[item].lifecycle_changed_at
    }));
    drop(db);
    let (db, durable) = reopen(&path);
    assert_eq!(durable.history_purges, after.history_purges);
    db.write_confirmed(durable.history_purges.into_keys().map(|id| Op::Delete(Kind::HistoryPurge, id)).collect()).unwrap();
    assert!(install(&db, &state, 82, None).history_purges.is_empty());
}

#[test]
fn unreadable_deletion_does_not_purge_a_local_tab() {
    let (epoch, genesis, _, _) = fixture();
    let (db, mut workspace) = store(&temporary("opaque-delete"), &A, &epoch, &genesis, "Default");
    let mut ops = workspace.create_space("w", "Home", "home").unwrap();
    ops.extend(workspace.create_tab("w", "https://example.test/").unwrap());
    db.write_confirmed(ops).unwrap();
    let id = workspace.selected("w").unwrap();
    let batch = seal_outbox(&db, &epoch);
    db.receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW).unwrap();
    let key = Key { schema: 2, ..Key::v1("item", id) };
    let deletion = Operation { key, verb: Verb::Delete, body: None };
    let log = seal(&db.sync_state().unwrap(), &epoch, &B, vec![deletion], NOW + 1);
    let received = db.receive_sync(epoch, log.header.name, log.raw, NOW + 1).unwrap();
    assert!(received.items.contains_key(id));
    assert!(received.history_purges.is_empty());
}

#[test]
fn only_the_final_generation_of_a_receipt_can_request_history_removal() {
    let (epoch, genesis, snapshot, _) = fixture();
    let (db, mut ws) = store(&temporary("restore-generation"), &A, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://example.test/").unwrap());
    let id = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://example.test/selected").unwrap());
    db.write_confirmed(ops).unwrap();
    let first = seal_outbox(&db, &epoch);
    db.receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW).unwrap();
    let mut state = db.sync_state().unwrap();
    let key = Key::v1("item", &id);
    let mut item: records::ItemBody = serde_json::from_slice(state.winners()[&key].operation.body.as_ref().unwrap()).unwrap();
    let delete = Operation { key: key.clone(), verb: Verb::Delete, body: None };
    item.membership.hlc = ararat_core::model::Hlc { millis: NOW + 2, counter: 0, node: hex(&device(&B)) };
    let restore = Operation { key: key.clone(), verb: Verb::Restore, body: Some(serde_json::to_vec(&item).unwrap()) };
    let mut logs = vec![first];
    for (n, ops) in [vec![note(&id), delete.clone()], vec![restore], vec![delete]].into_iter().enumerate() {
        let now = NOW + n as u64 + 1;
        let log = seal(&state, &epoch, &B, ops, now);
        apply(&mut state, &epoch, &log, now);
        logs.push(log);
        if n == 0 { continue; }
        let relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &logs.iter().collect::<Vec<_>>());
        let staged = relay.stage(&epoch, db.independent_pins().unwrap().unwrap(), false).unwrap();
        let installed = db.install_sync(epoch.clone(), staged, now).unwrap();
        assert_eq!(installed.items.contains_key(&id), n == 1);
        assert_eq!(installed.history_purges.values().filter(|(_, tab, _)| tab == &id).count(), n - 1);
    }
}

#[path = "sync_catchup/ranges.rs"]
mod ranges;

#[path = "sync_catchup/upgrade.rs"]
mod upgrade;

#[test]
fn clear_resumes_after_concurrent_restore_and_first_page_in_either_order() {
    let mut results = Vec::new();
    for remote_first in [true, false] {
        let (epoch, genesis, _, _) = fixture();
        let path = temporary("clear-resume");
        let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
        let mut ops = ws.create_space("owner", "One", "one").unwrap();
        let mut ids = Vec::new();
        for n in 0..3 {
            ops.extend(
                ws.create_tab("owner", &format!("https://example.test/{n}"))
                    .unwrap(),
            );
            let id = ws.selected("owner").unwrap().to_owned();
            ops.extend(ws.archive_item(&id).unwrap());
            ids.push(id);
        }
        db.write_confirmed(ops).unwrap();
        while let Some(batch) = db.seal_sync(epoch.clone(), Zeroizing::new(A), NOW).unwrap() {
            ws = db
                .receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW)
                .unwrap();
        }
        ws.restore_item("owner", &ids[1]).unwrap();
        let key = Key::v1("item", &ids[1]);
        let body = records::project(&ws).unwrap().remove(&key).unwrap();
        let restore = seal(
            &db.sync_state().unwrap(),
            &epoch,
            &B,
            vec![Operation {
                key,
                verb: Verb::Put,
                body: Some(body),
            }],
            NOW + 1,
        );
        db.confirm_clear(vec![ids[0].clone()]).unwrap().unwrap();
        assert!(db.confirm_clear(ids[..2].to_vec()).unwrap().is_none());
        let first = seal_outbox(&db, &epoch);
        let pair = if remote_first {
            [restore, first]
        } else {
            [first, restore]
        };
        for batch in pair {
            db.receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW + 1)
                .unwrap();
        }
        drop(db);
        let (db, ws) = reopen(&path);
        assert!(db.sync_advance_clear().unwrap().is_none());
        assert!(!ws.items.contains_key(&ids[0]));
        assert!(ws.items.contains_key(&ids[1]) && !ws.is_archived(&ids[1]));
        assert!(ws.is_archived(&ids[2]));
        results.push(
            ids.iter()
                .map(|id| {
                    ws.items
                        .get(id)
                        .map(|item| (item.lifecycle.clone(), ws.is_archived(id)))
                })
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(results[0], results[1]);
}

#[test]
#[ignore]
fn review_receive_cost_with_many_tabs() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("review-cost");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("owner", "One", "one").unwrap();
    for n in 0..4000 {
        ops.extend(
            ws.create_tab("owner", &format!("https://example.test/{n}"))
                .unwrap(),
        );
    }
    db.write_confirmed(ops).unwrap();
    let mut batches = 0;
    let start = std::time::Instant::now();
    while let Some(batch) = db.seal_sync(epoch.clone(), Zeroizing::new(A), NOW).unwrap() {
        ws = db
            .receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW)
            .unwrap();
        batches += 1;
    }
    eprintln!(
        "REVIEW initial batches={batches} items={} elapsed={:?}",
        ws.items.len(),
        start.elapsed()
    );
    for round in 0..5 {
        let id = ws.selected("owner").unwrap().to_owned();
        let edit = ws.archive_item(&id).unwrap();
        db.write_confirmed(edit).unwrap();
        let t = std::time::Instant::now();
        let batch = db
            .seal_sync(epoch.clone(), Zeroizing::new(A), NOW)
            .unwrap()
            .unwrap();
        let sealed = t.elapsed();
        let t = std::time::Instant::now();
        ws = db
            .receive_sync(epoch.clone(), batch.header.name, batch.raw, NOW)
            .unwrap();
        eprintln!(
            "REVIEW round={round} seal={sealed:?} receive={:?}",
            t.elapsed()
        );
    }
    let sql = rusqlite::Connection::open(&path).unwrap();
    let frontier: i64 = sql
        .query_row("SELECT sum(length(state)) FROM sync_frontier", [], |r| {
            r.get(0)
        })
        .unwrap();
    let log: i64 = sql
        .query_row(
            "SELECT coalesce(sum(length(raw)),0) FROM sync_log",
            [],
            |r| r.get(0),
        )
        .unwrap();
    eprintln!("REVIEW frontier_bytes={frontier:?} sync_log_raw_bytes={log}");
}
