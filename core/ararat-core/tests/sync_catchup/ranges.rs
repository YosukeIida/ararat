use super::*;

struct Disk(rusqlite::Connection);

impl Transport for Disk {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if let Some(reply) = bulk::execute(&request, |part| self.execute(part)) {
            return reply;
        }
        let body = self
            .0
            .query_row(
                "SELECT body FROM replies WHERE url=?1",
                [&request.url],
                |row| row.get(0),
            )
            .unwrap();
        Ok(Response { status: 200, body })
    }
}

#[test]
#[ignore]
fn measure_history() {
    let n: usize = std::env::var("ENTRIES").unwrap().parse().unwrap();
    assert!(matches!(n, 10000 | 50000));
    let (epoch, genesis, snapshot, _) = fixture();
    let disk = Disk(
        rusqlite::Connection::open(
            std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("history-{n}.sqlite")),
        )
        .unwrap(),
    );
    if std::env::var_os("PREPARE").is_some() {
        disk.0
            .execute_batch(
                "BEGIN; CREATE TABLE IF NOT EXISTS replies(url TEXT PRIMARY KEY,body BLOB)",
            )
            .unwrap();
        let put = |url: String, body: Vec<u8>| {
            disk.0
                .execute(
                    "INSERT OR REPLACE INTO replies VALUES (?1,?2)",
                    rusqlite::params![url, body],
                )
                .unwrap();
        };
        let prefix = format!("{ORIGIN}/v1/groups/{}/epochs/1", base64url(&GROUP));
        let mut state = genesis.state().clone();
        let mut base = epoch.base();
        let mut page = Vec::new();
        for i in 1..=n {
            let log = seal_fields_at(&state, &epoch, &A, vec![], NOW + i as u64, base);
            apply(&mut state, &epoch, &log, NOW + i as u64);
            page.push(array([
                uint(i as u64),
                bytes(log.header.name),
                bytes(log.chain),
            ]));
            put(
                format!("{prefix}/blobs/{}", base64url(&log.header.name)),
                log.raw,
            );
            if page.len() == 32 || i == n {
                put(
                    format!(
                        "{prefix}/blobs?device={}&after={}&limit=32",
                        base64url(&device(&A)),
                        i - page.len()
                    ),
                    encode(&array([
                        page.last().unwrap().clone(),
                        array(page.drain(..)),
                    ])),
                );
            }
            if i % 512 == 0 {
                let periodic = snapshot::seal(
                    &epoch,
                    &state,
                    Purpose::Periodic,
                    (i as u128).to_be_bytes(),
                    &A,
                )
                .unwrap();
                base = digest(&periodic.manifest);
                state = snapshot::verify(&epoch, &periodic, NOW + i as u64)
                    .unwrap()
                    .state()
                    .clone();
                put(
                    format!("{prefix}/snapshots/{}", base64url(&base)),
                    periodic.manifest,
                );
            }
        }
        for (url, body) in Relay::fixture(&epoch, &state.heads(), &snapshot, &[]).responses {
            put(url, body);
        }
        disk.0.execute_batch("COMMIT").unwrap();
        return;
    }
    let client = Client::new(&disk, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + n as u64,
        recovery_approval: None,
    };
    let heads = client.heads(1, NOW / 1000, catch.read_seed).unwrap().heads;
    let start = std::time::Instant::now();
    let result = catch.verified_prefix(&client, &heads, false).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(result.state.heads(), heads);
    assert_eq!(heads[0].dot.seq, n as u64);
    assert_eq!(result.state.high_water().millis, NOW + n as u64);
    eprintln!(
        "entries={n} elapsed={elapsed:?} digest={}",
        hex(&digest(&encode(&result.state.snapshot_value(None))))
    );
}

fn periodic(epoch: &Epoch, state: &mut State, id: u8) -> Snapshot {
    let snapshot = snapshot::seal(epoch, state, Purpose::Periodic, [id; 16], &B).unwrap();
    *state = snapshot::verify(epoch, &snapshot, NOW)
        .unwrap()
        .state()
        .clone();
    snapshot
}

fn append(state: &mut State, epoch: &Epoch, seed: &Device, base: Digest, i: u64) -> Sealed {
    let op = Operation {
        key: Key {
            schema: 2,
            kind: "future_item".into(),
            id: format!("item{}", i % 3),
        },
        verb: if i % 7 == 0 { Verb::Delete } else { Verb::Put },
        body: (i % 7 != 0).then(|| i.to_string().into_bytes()),
    };
    let log = seal_fields_at(state, epoch, seed, vec![op], NOW + i, base);
    apply(state, epoch, &log, NOW + i);
    log
}

#[test]
fn retired_checkpoint_reuses_verified_prefix_before_the_last_four() {
    use ararat_core::sync::roster::Replacement;
    let (epoch, genesis, _, mut lineage) = fixture();
    let (db, _) = store(&temporary("four"), &A, &epoch, &genesis, "Default");
    let mut state = genesis.state().clone();
    append(&mut state, &epoch, &B, epoch.base(), 1);
    let old = periodic(&epoch, &mut state, 11);
    let base = digest(&old.manifest);
    let second = append(&mut state, &epoch, &B, base, 2);
    let relay = Relay::fixture(&epoch, &state.heads(), &old, &[&second]);
    let stage = relay
        .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    db.install_sync(epoch.clone(), stage, NOW + 2).unwrap();
    let logs: Vec<_> = (3..=6)
        .map(|i| append(&mut state, &epoch, &B, base, i))
        .collect();
    let latest = periodic(&epoch, &mut state, 12);
    lineage.push(
        epoch
            .roster()
            .self_replacement(
                &B,
                &[70; 32],
                Replacement {
                    seal: [71; 32],
                    final_head: state.head(&device(&B)),
                    handoff_hash: [72; 32],
                },
            )
            .unwrap(),
    );
    let next = Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap();
    let mut relay = Relay::fixture(
        &next,
        &state.heads(),
        &latest,
        &logs.iter().collect::<Vec<_>>(),
    );
    relay.insert(
        &format!(
            "/v1/groups/{}/epochs/1/snapshots/{}",
            base64url(&GROUP),
            base64url(&base)
        ),
        old.manifest,
    );
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &next,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 7,
        recovery_approval: None,
    };
    let stage = catch
        .receive(
            &client,
            db.independent_pins().unwrap().unwrap(),
            false,
            Some(&db),
        )
        .unwrap();
    assert!(stage.needs_active_author());
    assert_eq!(
        encode(&stage.state().snapshot_value(None)),
        encode(&state.snapshot_value(None))
    );
}

#[test]
fn seeded_interleaved_writers_match_every_prefix_and_reject_each_damaged_object() {
    use rand::{Rng, SeedableRng, rngs::StdRng};
    let (epoch, genesis, snapshot, _) = fixture();
    let mut state = genesis.state().clone();
    let mut base = epoch.base();
    let mut manifests = Vec::new();
    let mut logs = Vec::new();
    let mut rng = StdRng::seed_from_u64(77);
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 50,
        recovery_approval: None,
    };
    for i in 0..=40 {
        if i > 0 {
            let seed = if rng.gen_bool(0.5) { &A } else { &B };
            logs.push(append(&mut state, &epoch, seed, base, i));
        }
        let heads = state.heads();
        let mut relay = Relay::fixture(&epoch, &heads, &snapshot, &logs.iter().collect::<Vec<_>>());
        let prefix = format!("/v1/groups/{}/epochs/1", base64url(&GROUP));
        for (hash, manifest) in &manifests {
            relay.insert(&format!("{prefix}/snapshots/{hash}"), Vec::clone(manifest));
        }
        let replay = |relay: &Relay| {
            let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            catch
                .verified_prefix(&client, &heads, false)
                .map(|v| encode(&v.state.snapshot_value(None)))
        };
        assert_eq!(
            replay(&relay).unwrap(),
            encode(&state.snapshot_value(None)),
            "cut {i}"
        );
        if let Some(last) = logs.last() {
            let stale = seal_fields_at(&state, &epoch, &A, vec![], NOW, base);
            let mut direct = state.clone();
            let reason = direct
                .admit(
                    &epoch,
                    epoch.open(&stale.raw, &stale.header.name).unwrap(),
                    NOW + 50,
                )
                .unwrap_err();
            let mut broken = heads.clone();
            broken.retain(|h| h.dot.device != device(&A));
            broken.push(end(&stale));
            broken.sort_by_key(|h| h.dot.device);
            let mut entries = logs.iter().collect::<Vec<_>>();
            entries.push(&stale);
            let mut failed = Relay::fixture(&epoch, &broken, &snapshot, &entries);
            for (hash, manifest) in &manifests {
                failed.insert(&format!("{prefix}/snapshots/{hash}"), Vec::clone(manifest));
            }
            let client =
                Client::new(&failed, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            assert_eq!(
                catch
                    .verified_prefix(&client, &broken, false)
                    .err()
                    .unwrap()
                    .0,
                reason.0,
                "clock at {i}"
            );

            let mut bad = last.raw.clone();
            *bad.last_mut().unwrap() ^= 1;
            let reason = epoch.open(&bad, &last.header.name).err().unwrap();
            relay.insert(
                &format!("{prefix}/blobs/{}", base64url(&last.header.name)),
                bad,
            );
            assert_eq!(replay(&relay).unwrap_err().0, reason.0, "cut {i}");
        }
        if i > 0 && rng.gen_bool(0.22) {
            let checkpoint = periodic(&epoch, &mut state, i as u8);
            base = digest(&checkpoint.manifest);
            manifests.push((base64url(&base), checkpoint.manifest));
        }
    }
}

#[test]
#[ignore]
fn four_thousand_tabs_keep_no_raw_bodies_after_ten_and_twenty_logs() {
    use ararat_core::sync::roster::Replacement;
    let (epoch, genesis, _, lineage) = fixture();
    let (_, mut local) = store(&temporary("tabs"), &A, &epoch, &genesis, "Default");
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://example.test/").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    local.items.get_mut(&id).unwrap().membership.hlc = ararat_core::model::Hlc {
        millis: NOW + 1,
        counter: 0,
        node: hex(&device(&B)),
    };
    let mut projected = records::project(&local).unwrap();
    let tab = projected.remove(&Key::v1("item", &id)).unwrap();
    let foundation = projected
        .into_iter()
        .filter(|(k, _)| k.kind != "last_selected")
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
    let mut state = genesis.state().clone();
    let mut logs = Vec::new();
    let mut base = epoch.base();
    let mut manifests = Vec::new();
    let mut batches = vec![foundation];
    for group in 0..4 {
        let mut body: records::ItemBody = serde_json::from_slice(&tab).unwrap();
        body.membership.hlc.millis += group;
        let body = serde_json::to_vec(&body).unwrap();
        batches.push(
            (group * 1000..(group + 1) * 1000)
                .map(|i| Operation {
                    key: Key::v1("item", &format!("tab-{i}")),
                    verb: Verb::Create,
                    body: Some(body.clone()),
                })
                .collect(),
        );
    }
    for (i, ops) in batches.into_iter().enumerate() {
        let log = seal(&state, &epoch, &B, ops, NOW + i as u64);
        apply(&mut state, &epoch, &log, NOW + i as u64);
        logs.push(log);
    }
    for i in 6..=20 {
        logs.push(append(&mut state, &epoch, &B, base, i));
        if i % 5 != 0 {
            continue;
        }
        let latest = periodic(&epoch, &mut state, i as u8);
        base = digest(&latest.manifest);
        if i == 10 || i == 20 {
            let mut roster = lineage.clone();
            roster.push(
                epoch
                    .roster()
                    .self_replacement(
                        &B,
                        &[70; 32],
                        Replacement {
                            seal: [71; 32],
                            final_head: state.head(&device(&B)),
                            handoff_hash: [72; 32],
                        },
                    )
                    .unwrap(),
            );
            let next = Arc::new(
                Epoch::verify_roster(&roster, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
            );
            let path = temporary("retained");
            let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
            let mut relay = Relay::fixture(
                &next,
                &state.heads(),
                &latest,
                &logs.iter().collect::<Vec<_>>(),
            );
            for (hash, manifest) in &manifests {
                relay.insert(
                    &format!("/v1/groups/{}/epochs/1/snapshots/{hash}", base64url(&GROUP)),
                    Vec::clone(manifest),
                );
            }
            let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            let catch = CatchUp {
                epoch: &next,
                previous: None,
                read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
                relay_millis: NOW + i,
                recovery_approval: None,
            };
            let stage = catch
                .receive(
                    &client,
                    db.independent_pins().unwrap().unwrap(),
                    false,
                    Some(&db),
                )
                .unwrap();
            assert_eq!(
                encode(&stage.state().snapshot_value(None)),
                encode(&state.snapshot_value(None))
            );
            let installed = db.install_sync(next, stage, NOW + i).unwrap();
            assert_eq!(
                installed
                    .items
                    .keys()
                    .filter(|id| id.starts_with("tab-"))
                    .count(),
                4000
            );
            let db = rusqlite::Connection::open(&path).unwrap();
            let (raw, rows): (i64, i64) = db
                .query_row("SELECT sum(length(raw)),count(*) FROM sync_log", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .unwrap();
            eprintln!("tabs=4000 entries={i} raw={raw} retained={rows}");
            assert_eq!((raw, rows), (0, 8));
        }
        manifests.push((base64url(&base), latest.manifest));
    }
}
