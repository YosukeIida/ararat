use super::*;
use ararat_core::sync::roster::Replacement;

#[test]
#[ignore]
fn retired_checkpoint_from_version_nine() {
    let dir = std::path::PathBuf::from(std::env::var_os("UPGRADE_DIR").unwrap());
    for total in [300u64, 1500, 301] {
        let path = dir.join(format!("{total}.sqlite"));
        let side = dir.join(format!("{total}.cbor"));
        if ararat_core::storage::SCHEMA_VERSION == 9 {
            assert!(!path.exists());
            let (epoch, genesis, snapshot, mut lineage) = fixture();
            let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
            let mut state = genesis.state().clone();
            let n = if total == 301 { 300 } else { total };
            let mut base = epoch.base();
            let mut relay = Relay::fixture(&epoch, &[], &snapshot, &[]);
            let prefix = format!("/v1/groups/{}/epochs/1", base64url(&GROUP));
            let mut logs = Vec::new();
            let mut checkpoint = snapshot;
            for i in 1..=n {
                let log = seal_fields_at(&state, &epoch, &B, vec![note("tab")], NOW + i, base);
                apply(&mut state, &epoch, &log, NOW + i);
                relay.insert(
                    &format!("{prefix}/blobs/{}", base64url(&log.header.name)),
                    log.raw.clone(),
                );
                logs.push(log);
                if i % 400 == 0 || i == n {
                    checkpoint = snapshot::seal(
                        &epoch,
                        &state,
                        Purpose::Periodic,
                        (i as u128).to_be_bytes(),
                        &B,
                    )
                    .unwrap();
                    base = digest(&checkpoint.manifest);
                    relay.insert(
                        &format!("{prefix}/snapshots/{}", base64url(&base)),
                        checkpoint.manifest.clone(),
                    );
                    state = snapshot::verify(&epoch, &checkpoint, NOW + i)
                        .unwrap()
                        .state()
                        .clone();
                }
            }
            let row = |log: &Sealed| {
                let Coordinate::Log(seq) = log.header.coordinate else {
                    unreachable!()
                };
                array([uint(seq), bytes(log.header.name), bytes(log.chain)])
            };
            for (page, chunk) in logs.chunks(32).enumerate() {
                relay.insert(
                    &format!(
                        "{prefix}/blobs?device={}&after={}&limit=32",
                        base64url(&device(&B)),
                        page * 32
                    ),
                    encode(&array([
                        row(logs.last().unwrap()),
                        array(chunk.iter().map(row)),
                    ])),
                );
            }
            let next = [70; 32];
            lineage.push(
                epoch
                    .roster()
                    .self_replacement(
                        &B,
                        &next,
                        Replacement {
                            seal: [71; 32],
                            final_head: state.head(&device(&B)),
                            handoff_hash: [72; 32],
                        },
                    )
                    .unwrap(),
            );
            let epoch = Arc::new(
                Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT)
                    .unwrap(),
            );
            relay
                .responses
                .extend(Relay::fixture(&epoch, &state.heads(), &checkpoint, &[]).responses);
            let staged = receive(&epoch, &relay, &db);
            assert!(staged.needs_active_author());
            db.install_sync(epoch.clone(), staged, NOW + n).unwrap();
            drop(db);
            if total > n {
                let last = seal_fields_at(
                    &state,
                    &epoch,
                    &next,
                    vec![note("after")],
                    NOW + total,
                    base,
                );
                apply(&mut state, &epoch, &last, NOW + total);
                relay.responses.extend(
                    Relay::fixture(&epoch, &state.heads(), &checkpoint, &[&last]).responses,
                );
            }
            let saved = pins(&path).slot.lock().unwrap().clone().unwrap();
            ciborium::into_writer(
                &(lineage, relay.responses, saved, state.heads(), base),
                std::fs::File::create(side).unwrap(),
            )
            .unwrap();
            eprintln!("version 9 stored {n}, target {total}");
        } else {
            let (lineage, responses, saved, heads, base): (
                Vec<Vec<u8>>,
                BTreeMap<String, Vec<u8>>,
                Vec<u8>,
                Vec<Head>,
                Digest,
            ) = ciborium::from_reader(std::fs::File::open(side).unwrap()).unwrap();
            let copy = temporary("upgrade");
            std::fs::copy(path, &copy).unwrap();
            *pins(&copy).slot.lock().unwrap() = Some(saved);
            let epoch = Arc::new(
                Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT)
                    .unwrap(),
            );
            let relay = Relay { responses };
            for round in 1..=2 {
                let (db, _) = reopen(&copy);
                let staged = receive(&epoch, &relay, &db);
                assert!(staged.needs_active_author());
                assert_eq!(staged.state().heads(), heads);
                assert_eq!(staged.checkpoint(), base);
                db.install_sync(epoch.clone(), staged, NOW + total).unwrap();
                assert_eq!(db.sync_state().unwrap().heads(), heads);
                eprintln!(
                    "version {} target {total} round {round} installed",
                    ararat_core::storage::SCHEMA_VERSION
                );
            }
        }
    }
}

fn receive(epoch: &Epoch, relay: &Relay, db: &ararat_core::storage::Store) -> Staged {
    let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    CatchUp {
        epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 2000,
        recovery_approval: None,
    }
    .receive(
        &client,
        db.independent_pins().unwrap().unwrap(),
        false,
        Some(db),
    )
    .unwrap()
}
