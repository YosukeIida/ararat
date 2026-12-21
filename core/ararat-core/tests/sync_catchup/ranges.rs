use super::*;

struct Disk(rusqlite::Connection);

impl Transport for Disk {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if let Some(reply) = bulk::execute(&request, |part| self.execute(part)) {
            return reply;
        }
        if let Some((_, query)) = request.url.split_once("/log-range?") {
            let mut args = query.split('&').map(|p| p.split_once('=').unwrap().1);
            let writer = args.next().unwrap();
            let after: u64 = args.next().unwrap().parse().unwrap();
            let end: u64 = args.next().unwrap().parse().unwrap();
            let mut stmt = self
                .0
                .prepare("SELECT body FROM replies WHERE url=?1")
                .unwrap();
            let rows = (after + 1..=end).take(256).map(|seq| {
                let body: Vec<u8> = stmt
                    .query_row([format!("{writer}/{seq}")], |r| r.get(0))
                    .unwrap();
                array([uint(seq), bytes(body)])
            });
            return Ok(Response {
                status: 200,
                body: encode(&array([array(rows), Value::Null])),
            });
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
        for i in 1..=n {
            let log = seal_fields_at(&state, &epoch, &A, vec![], NOW + i as u64, base);
            apply(&mut state, &epoch, &log, NOW + i as u64);
            put(format!("{}/{i}", base64url(&device(&A))), log.raw);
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
    let path = temporary("measure-visits");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    db.write_confirmed(ws.create_space("w", "Home", "home").unwrap())
        .unwrap();
    db.write_confirmed(ws.create_tab("w", "https://example.test").unwrap())
        .unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute_batch(
        "CREATE TABLE writes(bytes INTEGER);
        CREATE TRIGGER measure AFTER INSERT ON sync_resume BEGIN
        INSERT INTO writes VALUES(length(new.body)+length(new.signature)); END;",
    )
    .unwrap();
    let measure = |db: &ararat_core::storage::Store, mode: &str| {
        let before = db.independent_pins().unwrap().unwrap().generation;
        let start = std::time::Instant::now();
        let verified = catch.resume_prefix(&client, &heads, false, db).unwrap();
        let elapsed = start.elapsed();
        assert_eq!(verified.state, result.state);
        let delta = db.independent_pins().unwrap().unwrap().generation - before;
        let (writes, bytes): (i64, i64) = sql
            .query_row("SELECT count(*), sum(bytes) FROM writes", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        eprintln!(
            "{mode} elapsed={elapsed:?} generation_delta={delta} writes={writes} bytes={bytes}"
        );
    };
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::channel();
        let store = &db;
        scope.spawn(move || {
            for i in 1.. {
                if rx.recv_timeout(std::time::Duration::from_secs(2))
                    != Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                {
                    break;
                }
                store
                    .write_confirmed(
                        ws.set_tab_url(&tab, &format!("https://example.test/{i}"))
                            .unwrap(),
                    )
                    .unwrap();
            }
        });
        measure(&db, "visiting");
        tx.send(()).unwrap();
    });
    measure(&db, "same");
    drop(db);
    measure(&reopen(&path).0, "reopen");
}

fn periodic(epoch: &Epoch, state: &mut LogState, id: u8) -> Snapshot {
    let snapshot = snapshot::seal(epoch, state, Purpose::Periodic, [id; 16], &B).unwrap();
    *state = snapshot::verify(epoch, &snapshot, NOW)
        .unwrap()
        .state()
        .clone();
    snapshot
}

fn append(state: &mut LogState, epoch: &Epoch, seed: &Device, base: Digest, i: u64) -> Sealed {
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
    let (epoch, genesis, initial, lineage) = fixture();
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
    let path = temporary("resume-cost");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let relay = Relay::fixture(
        &epoch,
        &state.heads(),
        &initial,
        &logs.iter().collect::<Vec<_>>(),
    );
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 5,
        recovery_approval: None,
    };
    let sql = rusqlite::Connection::open(&path).unwrap();
    for _ in 0..5 {
        db.finish_check().unwrap();
        let start = std::time::Instant::now();
        let result = catch
            .resume_prefix(&client, &state.heads(), false, &db)
            .unwrap();
        let elapsed = start.elapsed();
        assert_eq!(result.state, state);
        let bytes: i64 = sql
            .query_row(
                "SELECT length(body)+length(signature) FROM sync_resume",
                [],
                |r| r.get(0),
            )
            .unwrap();
        eprintln!("tabs=4000 bytes={bytes} replay_and_write={elapsed:?}");
    }
    db.finish_check().unwrap();
    assert_eq!(
        sql.query_row("SELECT count(*) FROM sync_resume", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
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

#[test]
fn resume_signed_pages_across_reopen_and_recheck_damaged_state() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("resume");
    let (db, ws) = store(&path, &A, &epoch, &genesis, "Default");
    let pins = db.independent_pins().unwrap();
    let mut state = genesis.state().clone();
    let logs: Vec<_> = (1..=2049)
        .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
        .collect();
    let heads = state.heads();
    let mut relay = Relay::fixture(&epoch, &heads, &snapshot, &[]);
    let route = |after| {
        format!(
            "{ORIGIN}/v1/groups/{}/epochs/1/log-range?device={}&after={after}&through=2049&chain={}",
            base64url(&GROUP),
            base64url(&device(&B)),
            base64url(&heads[0].digest)
        )
    };
    let page = |start: usize| {
        encode(&array([
            array(
                logs.iter()
                    .enumerate()
                    .skip(start)
                    .take(256)
                    .map(|(i, l)| array([uint(i as u64 + 1), bytes(&l.raw)])),
            ),
            Value::Null,
        ]))
    };
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW,
        recovery_approval: None,
    };
    let run = |relay: &Relay, db: &ararat_core::storage::Store, repair| {
        let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        catch.resume_prefix(&client, &heads, repair, db)
    };
    for after in (0..1024).step_by(256) {
        relay.responses.insert(route(after), page(after));
    }
    assert!(run(&relay, &db, true).is_err());
    assert_eq!(db.sync_check_progress().unwrap().checked, 1024);
    let backup = temporary("at-1024");
    db.sync_backup(backup.clone()).unwrap();
    drop(db);
    let (db, restored) = reopen(&path);
    assert_eq!(ws.items, restored.items);
    assert_eq!(db.independent_pins().unwrap(), pins);
    relay.responses.remove(&route(0));
    for after in (1024..2048).step_by(256) {
        relay.responses.insert(route(after), page(after));
    }
    let mut newer_state = state.clone();
    append(&mut newer_state, &epoch, &B, epoch.base(), 2050);
    relay
        .responses
        .extend(Relay::fixture(&epoch, &newer_state.heads(), &snapshot, &[]).responses);
    assert!(run(&relay, &db, true).is_err());
    assert_eq!(db.sync_check_progress().unwrap().checked, 2048);
    drop(db);
    let (db, _) = reopen(&path);
    relay.responses.remove(&route(1024));
    relay.responses.insert(route(2048), page(2048));
    let mut fork = state.clone();
    let forked = append(&mut fork, &epoch, &B, epoch.base(), 2050);
    let mut other = genesis.state().clone();
    for i in 1..=2048 {
        append(&mut other, &epoch, &B, epoch.base(), i + 1);
    }
    let divergent = append(&mut other, &epoch, &B, epoch.base(), 2050);
    let mut conflict = Relay::fixture(&epoch, &fork.heads(), &snapshot, &[]);
    let route_path = format!(
        "log-range?device={}&after=2048&through=2050&chain={}",
        base64url(&device(&B)),
        base64url(&end(&forked).digest)
    );
    conflict.insert(
        &format!("/v1/groups/{}/epochs/1/{route_path}", base64url(&GROUP)),
        bulk::history_range(&route_path, &[divergent, forked]).unwrap(),
    );
    let client = Client::new(&conflict, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let error = catch
        .resume_prefix(&client, &fork.heads(), true, &db)
        .err()
        .unwrap();
    assert_eq!(error.0, "Log predecessor or sequence mismatch");
    assert!(run(&relay, &db, true).is_err());
    assert_eq!(db.sync_check_progress().unwrap().checked, 0);
    relay.responses.insert(route(0), page(0));
    relay.responses.insert(route(1024), page(1024));
    let verified = run(&relay, &db, true).unwrap();
    relay.responses.remove(&route(0));
    relay.responses.remove(&route(1024));
    assert_eq!(verified.state, state);
    assert_eq!(verified.frozen, newer_state.heads());
    assert!(run(&relay, &db, false).is_err());
    let mut newer = pins.clone().unwrap();
    newer.generation += 1;
    let independent = sync_support::pins(&path);
    let original = independent
        .slot
        .lock()
        .unwrap()
        .replace(serde_json::to_vec(&newer).unwrap());
    assert!(run(&relay, &db, true).is_err());
    *independent.slot.lock().unwrap() = original;
    let sql = rusqlite::Connection::open(&path).unwrap();
    let mut body: Vec<u8> = sql
        .query_row("SELECT body FROM sync_resume", [], |r| r.get(0))
        .unwrap();
    body[0] ^= 1;
    sql.execute("UPDATE sync_resume SET body=?1", [body])
        .unwrap();
    for after in (0..1024).step_by(256) {
        relay.responses.insert(route(after), page(after));
    }
    for after in (1024..2048).step_by(256) {
        relay.responses.insert(route(after), page(after));
    }
    assert_eq!(run(&relay, &db, true).unwrap().state, verified.state);
    assert_eq!(db.independent_pins().unwrap(), pins);
    relay.responses.remove(&route(0));
    let mut ws = ws;
    db.write_confirmed(ws.create_space("w", "Home", "home").unwrap())
        .unwrap();
    assert_eq!(run(&relay, &db, true).unwrap().state, verified.state);
    drop(db);
    let (db, mut ws) = reopen(&path);
    assert_eq!(run(&relay, &db, true).unwrap().state, verified.state);
    let old = rusqlite::Connection::open(&backup).unwrap();
    let position: (Vec<u8>, Vec<u8>) = old
        .query_row("SELECT body,signature FROM sync_resume", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    sql.execute("UPDATE sync_resume SET body=?1, signature=?2", position)
        .unwrap();
    relay.responses.remove(&route(1024));
    assert!(run(&relay, &db, true).is_err());
    assert_eq!(db.sync_check_progress().unwrap().checked, 1024);
    for after in (1024..2048).step_by(256) {
        relay.responses.insert(route(after), page(after));
    }
    assert_eq!(run(&relay, &db, true).unwrap().state, verified.state);
    let (rolled_back, _) =
        ararat_core::storage::Store::open_pinned(&backup, None, independent.clone()).unwrap();
    assert!(run(&relay, &rolled_back, true).is_err());
    independent
        .fail_after_write
        .store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        db.write_confirmed(ws.create_tab("w", "https://example.test/crash").unwrap())
            .is_err()
    );
    drop(db);
    let (db, _) = reopen(&path);
    assert!(run(&relay, &db, true).is_err());
    assert!(matches!(
        db.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    ));
}

#[test]
fn rotation_reads_only_the_concurrent_append_and_checks_expiry_and_roster() {
    use ararat_core::sync::transport::Lease;
    let (epoch, genesis, snapshot, _) = fixture();
    let mut state = genesis.state().clone();
    let first = append(&mut state, &epoch, &B, epoch.base(), 1);
    let before = Relay::fixture(&epoch, &state.heads(), &snapshot, &[&first]);
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW,
        recovery_approval: None,
    };
    let stage = || {
        let client = Client::new(&before, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        catch.fetch_initial(&client, device(&A)).unwrap()
    };
    let staged = stage();
    let second = append(&mut state, &epoch, &B, epoch.base(), 2);
    let mut after = Relay::fixture(&epoch, &state.heads(), &snapshot, &[&second]);
    after.insert(
        "/v1/time",
        encode(&array([uint(NOW / 1000), bytes(GENERATION)])),
    );
    let mut lease = Lease {
        id: [1; 16],
        checkpoint: epoch.base(),
        heads: state.heads(),
        expires: NOW / 1000 + 1800,
    };
    let check = |relay: &Relay, staged, lease: &Lease| {
        let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        catch.rotation_state(&client, staged, lease)
    };
    assert_eq!(check(&after, staged, &lease).unwrap(), state);
    let heads = after
        .responses
        .get_mut(&format!(
            "{ORIGIN}/v1/groups/{}/epochs/1/blobs",
            base64url(&GROUP)
        ))
        .unwrap();
    let current = heads.clone();
    let mut target = decode(heads, 4096).unwrap();
    target.as_array_mut().unwrap()[1] = bytes([77; 32]);
    *heads = encode(&target);
    assert!(
        check(&after, stage(), &lease)
            .unwrap_err()
            .0
            .contains("roster")
    );
    after.insert(
        &format!("/v1/groups/{}/epochs/1/blobs", base64url(&GROUP)),
        current,
    );
    lease.expires = NOW / 1000;
    assert!(check(&after, stage(), &lease).is_err());
}

#[test]
fn resumed_proof_reaches_the_checkpoint_without_repeating_the_first_page() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("proof");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let mut state = genesis.state().clone();
    let one = append(&mut state, &epoch, &B, epoch.base(), 1);
    let first = Relay::fixture(&epoch, &state.heads(), &snapshot, &[&one]);
    let stage = first
        .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    db.install_sync(epoch.clone(), stage, NOW + 1).unwrap();
    let logs: Vec<_> = (2..=514)
        .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
        .collect();
    let checkpoint = periodic(&epoch, &mut state, 33);
    let heads = state.heads();
    let mut relay = Relay::fixture(&epoch, &heads, &checkpoint, &[]);
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 513,
        recovery_approval: None,
    };
    let route = |after| {
        format!(
            "{ORIGIN}/v1/groups/{}/epochs/1/proof-range?device={}&after={after}&through=514&chain={}",
            base64url(&GROUP),
            base64url(&device(&B)),
            base64url(&heads[0].digest)
        )
    };
    let page = |start: usize| {
        encode(&array([
            array(
                logs.iter()
                    .enumerate()
                    .skip(start)
                    .take(512)
                    .map(|(i, log)| {
                        let mut v = decode(&log.raw, LOG_LIMIT + 512).unwrap();
                        let fields = v.as_array_mut().unwrap();
                        fields[2] = bytes(digest(fields[2].as_bytes().unwrap()));
                        array([uint(i as u64 + 2), bytes(encode(&v))])
                    }),
            ),
            Value::Null,
        ]))
    };
    struct Limited<'a>(&'a Relay, String);
    impl Transport for Limited<'_> {
        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            if request.url == self.1 {
                return Ok(Response { status: 429, body: encode(&array([uint(429), text("range")])) });
            }
            self.0.execute(request)
        }
    }
    let run = |relay: &dyn Transport, db: &ararat_core::storage::Store, millis| {
        let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        CatchUp { relay_millis: millis, ..catch }.receive(
            &client,
            db.independent_pins().unwrap().unwrap(),
            true,
            Some(db),
        )
    };
    let reset = (NOW / 86_400_000 + 1) * 86_400_000;
    relay.responses.insert(route(1), page(0));
    let limit = ararat_core::storage::StoreFailure::HistoryLimit(reset / 1000);
    assert_eq!(run(&Limited(&relay, route(513)), &db, NOW + 513).err().unwrap().1, limit);
    assert_eq!(db.sync_check_progress().unwrap().checked, 512);
    drop(db);
    let (db, _) = reopen(&path);
    rusqlite::Connection::open(&path).unwrap().execute("DELETE FROM sync_download", []).unwrap();
    relay.responses.remove(&route(1));
    relay.responses.insert(route(513), page(512));
    assert_eq!(run(&relay, &db, reset - 1).err().unwrap().1, limit);
    let stage = run(&relay, &db, reset).unwrap();
    assert_eq!(stage.state(), &state);
    let sql = rusqlite::Connection::open(path).unwrap();
    assert_eq!(
        sql.query_row("SELECT count(*) FROM sync_resume", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    db.install_sync(epoch.clone(), stage, NOW + 514).unwrap();
    assert_eq!(
        sql.query_row("SELECT count(*) FROM sync_resume", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn preview_reports_a_short_read_even_with_a_journal() {
    let (epoch, genesis, snapshot, _) = fixture();
    let (db, _) = reopen(&temporary("short-preview"));
    let mut state = genesis.state().clone();
    let log = append(&mut state, &epoch, &B, epoch.base(), 1);
    let relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &[&log]);
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW,
        recovery_approval: None,
    }
    .preview(&client, None, device(&A), false, &db)
    .unwrap();
    assert_eq!(db.sync_check_progress().unwrap().step, "short");
}

#[test]
fn preview_before_lease_preserves_checked_entries_across_a_day_and_an_append() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("preview");
    let (db, _) = reopen(&path);
    let mut state = genesis.state().clone();
    let logs: Vec<_> = (1..=40)
        .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
        .collect();
    let mut relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &[]);
    let route = format!(
        "log-range?device={}&after=0&through=40&chain={}",
        base64url(&device(&B)),
        base64url(&state.heads()[0].digest)
    );
    relay.insert(
        &format!("/v1/groups/{}/epochs/1/{route}", base64url(&GROUP)),
        bulk::history_range(&route, &logs).unwrap(),
    );
    let key = epoch_key(&CONTENT, GROUP, 1, "relay");
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &key,
        relay_millis: NOW,
        recovery_approval: None,
    };
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let checked = catch
        .preview(&client, None, device(&A), false, &db)
        .unwrap();
    assert_eq!(checked.state(), &state);
    assert_eq!(db.sync_check_progress().unwrap().step, "logs");
    drop(db);
    let (db, _) = reopen(&path);
    let last = append(&mut state, &epoch, &B, epoch.base(), 41);
    let mut relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &[&last]);
    relay
        .responses
        .retain(|url, _| !url.contains("/snapshots/"));
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A))
        .unwrap()
        .under_lease();
    let next = CatchUp {
        relay_millis: NOW + 86_400_000,
        ..catch
    };
    let staged = next.preview(&client, None, device(&A), false, &db).unwrap();
    assert_eq!(staged.state(), &state);
    assert!(db.independent_pins().unwrap().is_none());
}

struct RejectedEnd {
    initial: Relay,
    updated: Option<Relay>,
    reads: std::cell::Cell<usize>,
    reason: Value,
}

impl Transport for RejectedEnd {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if request.url.ends_with("/blobs") {
            self.reads.set(self.reads.get() + 1);
        }
        if request.url.contains("-range?") {
            return Ok(Response {
                status: 409,
                body: encode(&array([uint(409), self.reason.clone()])),
            });
        }
        if self.reads.get() > 1
            && let Some(updated) = &self.updated
        {
            return updated.execute(request);
        }
        self.initial.execute(request)
    }
}

#[test]
fn a_rejected_range_end_refreshes_once_only_for_head_conflicts() {
    let (epoch, genesis, snapshot, _) = fixture();
    let mut state = genesis.state().clone();
    for i in 1..=33 {
        append(&mut state, &epoch, &B, epoch.base(), i);
    }
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 33,
        recovery_approval: None,
    };
    let run = |reason, updated, reads| {
        let relay = RejectedEnd {
            initial: Relay::fixture(&epoch, &state.heads(), &snapshot, &[]),
            updated,
            reads: Default::default(),
            reason,
        };
        let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        let result = catch.fetch_initial(&client, device(&A));
        assert_eq!(relay.reads.get(), reads);
        result
    };
    assert_eq!(
        run(Value::Null, None, 1).err().unwrap().0,
        "Relay returned HTTP 409"
    );
    assert!(
        run(text("missing"), None, 1)
            .err()
            .unwrap()
            .0
            .starts_with("Some sync data is missing")
    );
    assert_eq!(
        run(text("head"), None, 2).err().unwrap().0,
        "Log index contradicts the signed object"
    );
    let mut newer = state.clone();
    append(&mut newer, &epoch, &B, epoch.base(), 34);
    let checkpoint = periodic(&epoch, &mut newer, 35);
    let updated = Relay::fixture(&epoch, &newer.heads(), &checkpoint, &[]);
    assert_eq!(run(text("head"), Some(updated), 2).unwrap().state(), &newer);
}

#[test]
fn a_rejected_frozen_end_checks_current_heads_once_and_reports_the_contradiction() {
    let (epoch, genesis, _, lineage) = fixture();
    let mut cut = genesis.state().clone();
    for i in 1..=33 {
        append(&mut cut, &epoch, &B, epoch.base(), i);
    }
    let secret = [76; 32];
    let (current, snapshot) = rotate_cut(&epoch, &cut, lineage, secret);
    let relay = RejectedEnd {
        initial: Relay::fixture(&current, &[], &snapshot, &[]),
        updated: None,
        reads: Default::default(),
        reason: text("head"),
    };
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(B)).unwrap();
    let (db, _) = store(&temporary("frozen-end"), &B, &epoch, &genesis, "Default");
    let catch = CatchUp {
        epoch: &current,
        previous: Some(&epoch),
        read_seed: &epoch_key(&secret, GROUP, 2, "relay"),
        relay_millis: NOW + 33,
        recovery_approval: None,
    };
    let result = catch.fetch(&client, db.independent_pins().unwrap().unwrap(), true);
    assert_eq!(
        result.err().unwrap().0,
        "Log index contradicts the signed object"
    );
    assert_eq!(relay.reads.get(), 2);
}

#[test]
fn only_local_commits_on_the_same_connection_keep_a_long_receive_valid() {
    if let Some(path) = std::env::var_os("SYNC_CHILD_DB") {
        rusqlite::Connection::open(path)
            .unwrap()
            .execute_batch("CREATE TABLE other_writer(id INTEGER)")
            .unwrap();
        return;
    }
    let (epoch, genesis, snapshot, _) = fixture();
    let mut state = genesis.state().clone();
    let logs: Vec<_> = (1..=33)
        .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
        .collect();
    let heads = state.heads();
    let mut relay = Relay::fixture(&epoch, &heads, &snapshot, &[]);
    relay.insert(
        &format!(
            "/v1/groups/{}/epochs/1/log-range?device={}&after=0&through=33&chain={}",
            base64url(&GROUP),
            base64url(&device(&B)),
            base64url(&heads[0].digest)
        ),
        encode(&array([
            array(
                logs.iter()
                    .enumerate()
                    .map(|(i, log)| array([uint(i as u64 + 1), bytes(&log.raw)])),
            ),
            Value::Null,
        ])),
    );
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 33,
        recovery_approval: None,
    };
    for case in ["same", "reopen", "copy", "other", "process", "restored"] {
        let path = temporary(case);
        let backup = temporary("before-visits");
        let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
        db.write_confirmed(ws.create_space("w", "Home", "home").unwrap())
            .unwrap();
        db.write_confirmed(ws.create_tab("w", "https://example.test").unwrap())
            .unwrap();
        let tab = ws.selected("w").unwrap().to_owned();
        let before = db.independent_pins().unwrap().unwrap();
        let staged = catch
            .receive(&client, before.clone(), false, Some(&db))
            .unwrap();
        if case == "restored" {
            db.sync_backup(backup.clone()).unwrap();
        }
        let other = (case == "other").then(|| reopen(&path).0);
        if case == "process" {
            assert!(std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ranges::only_local_commits_on_the_same_connection_keep_a_long_receive_valid"])
                .env("SYNC_CHILD_DB", &path).status().unwrap().success());
        }
        for i in 1..=3 {
            let ops = ws
                .set_tab_url(&tab, &format!("https://example.test/{i}"))
                .unwrap();
            other.as_ref().unwrap_or(&db).write_confirmed(ops).unwrap();
        }
        let current = db.independent_pins().unwrap().unwrap();
        assert_eq!(current.generation, before.generation + 3);
        let target = match case {
            "reopen" => {
                drop(db);
                reopen(&path).0
            }
            "copy" => {
                db.sync_backup(backup.clone()).unwrap();
                ararat_core::storage::Store::open_pinned(&backup, None, pins(&path))
                    .unwrap()
                    .0
            }
            "restored" => {
                drop(db);
                std::fs::copy(&backup, &path).unwrap();
                reopen(&path).0
            }
            _ => db,
        };
        let result = target.install_sync(epoch.clone(), staged, NOW + 33);
        assert_eq!(result.is_ok(), case == "same", "{case}: {:?}", result.err());
        if case == "same" {
            assert_eq!(target.sync_state().unwrap().heads(), heads);
            assert!(target.sync_pending().unwrap().queued > 0);
        } else {
            assert_eq!(target.independent_pins().unwrap().unwrap(), current);
        }
    }
}

#[test]
fn publication_checks_long_additions_and_retired_authors_outside_the_lease() {
    use ararat_core::sync::roster::Replacement;
    for mode in ["tail", "proof", "retired"] {
        let (epoch, genesis, snapshot, mut lineage) = fixture();
        let (db, _) = store(&temporary(mode), &A, &epoch, &genesis, "Default");
        let mut state = genesis.state().clone();
        let logs: Vec<_> = (1..=34)
            .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
            .collect();
        let first = Relay::fixture(
            &epoch,
            &[Head {
                dot: Dot {
                    device: device(&B),
                    epoch: 1,
                    seq: 1,
                },
                digest: logs[0].chain,
            }],
            &snapshot,
            &[&logs[0]],
        );
        let stage = first
            .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
            .unwrap();
        db.install_sync(epoch.clone(), stage, NOW + 1).unwrap();
        let mut relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &[]);
        if mode != "tail" {
            let checkpoint = periodic(&epoch, &mut state, 12);
            if mode == "retired" {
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
            }
            let current =
                Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT)
                    .unwrap();
            relay
                .responses
                .extend(Relay::fixture(&current, &state.heads(), &checkpoint, &[]).responses);
        }
        let current =
            Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap();
        let check = CatchUp {
            epoch: &current,
            previous: None,
            read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
            relay_millis: NOW + 34,
            recovery_approval: None,
        };
        let run = |relay: &Relay, leased| {
            let client = Client::new(relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            let client = if leased { client.under_lease() } else { client };
            check.preview(
                &client,
                db.independent_pins().unwrap(),
                device(&A),
                true,
                &db,
            )
        };
        let reason = run(&relay, true).err().unwrap().0;
        assert!(reason.starts_with("Review the updated"), "{mode}: {reason}");
        let (kind, after) = if mode == "proof" {
            ("proof-range", 1)
        } else {
            ("log-range", 0)
        };
        let route = format!(
            "{kind}?device={}&after={after}&through=34&chain={}",
            base64url(&device(&B)),
            base64url(&logs[33].chain)
        );
        relay.insert(
            &format!("/v1/groups/{}/epochs/1/{route}", base64url(&GROUP)),
            bulk::history_range(&route, &logs).unwrap(),
        );
        assert_eq!(run(&relay, false).unwrap().state().heads(), state.heads());
        relay.responses.retain(|url, _| !url.contains("-range?"));
        let ready = run(&relay, true).unwrap();
        assert_eq!(ready.needs_active_author(), mode == "retired");
        assert_eq!(ready.state().heads(), state.heads());
    }
}

#[test]
fn each_interrupted_receive_with_local_edits_keeps_more_verified_history() {
    let (epoch, genesis, snapshot, _) = fixture();
    let mut state = genesis.state().clone();
    let logs: Vec<_> = (1..=2050)
        .map(|i| append(&mut state, &epoch, &B, epoch.base(), i))
        .collect();
    let check = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, 1, "relay"),
        relay_millis: NOW + 2100,
        recovery_approval: None,
    };
    let serve = |n: usize, after: usize| {
        let target = end(&logs[n - 1]);
        let mut relay = Relay::fixture(&epoch, &[target], &snapshot, &[]);
        for after in (after..(after + 1024).min(n)).step_by(256) {
            let route = format!(
                "log-range?device={}&after={after}&through={n}&chain={}",
                base64url(&device(&B)),
                base64url(&target.digest)
            );
            relay.insert(
                &format!("/v1/groups/{}/epochs/1/{route}", base64url(&GROUP)),
                bulk::history_range(&route, &logs).unwrap(),
            );
        }
        relay
    };
    for prefix in [false, true] {
        let path = temporary("edits");
        let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
        drop(db);
        for (round, after) in [0, 1024, 2048].into_iter().enumerate() {
            let (db, _) = reopen(&path);
            let n = if !prefix {
                1024
            } else if after == 2048 {
                2050
            } else {
                2049
            };
            let relay = serve(n, after);
            let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            let staged = if prefix {
                check
                    .resume_prefix(&client, &[end(&logs[n - 1])], false, &db)
                    .map(|v| {
                        assert_eq!(v.state, state);
                        None
                    })
            } else {
                check
                    .receive(
                        &client,
                        db.independent_pins().unwrap().unwrap(),
                        round > 0,
                        Some(&db),
                    )
                    .map(Some)
            };
            db.write_confirmed(
                ws.create_space("w", "Home", &format!("home{round}"))
                    .unwrap(),
            )
            .unwrap();
            if !prefix && round < 2 {
                assert!(staged.is_ok());
                assert_eq!(db.sync_check_progress().unwrap().checked, 1024);
            } else if round < 2 {
                assert!(staged.is_err());
                assert_eq!(
                    db.sync_check_progress().unwrap().checked,
                    (after + 1024) as u64
                );
            } else if let Some(stage) = staged.unwrap() {
                db.install_sync(epoch.clone(), stage, NOW + 2100).unwrap();
                assert_eq!(db.sync_state().unwrap().heads(), vec![end(&logs[1023])]);
                assert!(db.sync_pending().unwrap().queued > 0);
            }
        }
        if prefix {
            let (db, _) = reopen(&path);
            for mut bad in [end(&logs[2048]), end(&logs[2049])] {
                if bad.dot.seq == 2050 {
                    bad.digest[0] ^= 1;
                }
                let relay = Relay::fixture(&epoch, &[bad], &snapshot, &[]);
                let client =
                    Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
                assert!(check.resume_prefix(&client, &[bad], false, &db).is_err());
                assert_eq!(db.sync_check_progress().unwrap().checked, 0);
            }
            let relay = Relay::fixture(&epoch, &state.heads(), &snapshot, &[]);
            let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
            assert_eq!(
                check
                    .resume_prefix(&client, &state.heads(), false, &db)
                    .unwrap()
                    .state,
                state
            );
            seal_outbox(&db, &epoch);
            assert!(
                check
                    .resume_prefix(&client, &state.heads(), false, &db)
                    .is_err()
            );
        }
    }
}

#[test]
fn edits_on_a_restored_mac_do_not_change_either_anchor() {
    let (epoch, genesis, _, _) = fixture();
    for fenced in [true, false] {
        let path = temporary("restored-edits");
        let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
        if fenced {
            db.fence_restored_sync().unwrap();
        } else {
            let mut pin = db.independent_pins().unwrap().unwrap();
            pin.generation += 1;
            *pins(&path).slot.lock().unwrap() = Some(serde_json::to_vec(&pin).unwrap());
        }
        let sql = rusqlite::Connection::open(&path).unwrap();
        let anchors = || {
            (
                sql.query_row("SELECT pins FROM sync_anchor", [], |r| {
                    r.get::<_, Vec<u8>>(0)
                })
                .unwrap(),
                pins(&path).slot.lock().unwrap().clone(),
            )
        };
        let before = anchors();
        for i in 1..=3 {
            db.write_confirmed(ws.create_space("w", "Home", &format!("home{i}")).unwrap())
                .unwrap();
            assert_eq!(anchors(), before);
        }
    }
}
