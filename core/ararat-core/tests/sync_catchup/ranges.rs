use super::*;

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
