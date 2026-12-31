use super::*;

fn pending(store: &Store, monitor: &Connection) -> (u64, u64, u64) {
    if !store.replica_active() {
        let queued: i64 = monitor.query_row("SELECT count(*) FROM sync_outbox", [], |r| r.get(0)).unwrap();
        assert_eq!(queued, 0);
        return (0, 0, 0);
    }
    let counts = store.replica_pending().unwrap();
    (counts.sealed, counts.edits, counts.items)
}

#[test]
fn local_edits_only_queue_after_joining() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("joining");
    let pins = Arc::new(MemoryPins::default());
    let (store, mut local) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    local.profile_bindings.insert("Default".into(), ararat_core::model::ProfileId([4; 16]));
    local.create_space("w", "Home", "home").unwrap();
    store.write_confirmed(local.to_ops()).unwrap();
    let monitor = Connection::open(&path).unwrap();
    assert_eq!(pending(&store, &monitor), (0, 0, 0));
    drop(store);
    start(&monitor, &pins, A);
    let (store, mut local) = Store::open_pinned(&path, None, pins).unwrap();
    store.write_confirmed(local.create_tab("w", "https://example.test/").unwrap()).unwrap();
    assert_eq!(pending(&store, &monitor), (0, 1, 1));
}

#[test]
#[ignore]
fn remove_before_first_ack() {
    rotate(true, false, None);
}

#[test]
#[ignore]
fn change_phrase() {
    rotate(false, false, None);
}

#[test]
#[ignore]
fn remove_and_change_phrase() {
    rotate(true, true, None);
}

#[test]
#[ignore]
fn lost_switch_followed_by_admission_and_rotation() {
    rotate(false, false, Some(Followup::Rotate));
}

#[test]
#[ignore]
fn lost_switch_followed_by_removal() {
    rotate(false, false, Some(Followup::Remove));
}

#[test]
#[ignore]
fn late_renew() {
    rotate(false, false, Some(Followup::Interrupt("late_renew")));
}

#[test]
#[ignore]
fn late_abort() {
    rotate(false, false, Some(Followup::Interrupt("late_abort")));
}

#[test]
#[ignore]
fn missing_pin() {
    rotate(false, false, Some(Followup::Interrupt("missing_pin")));
}

#[test]
#[ignore]
fn writing() {
    rotate(false, false, Some(Followup::Interrupt("writing")));
}

#[test]
#[ignore]
fn refused_freeze() {
    rotate(false, false, Some(Followup::Interrupt("refused_freeze")));
}

#[test]
#[ignore]
fn random_interruptions() {
    rotate(
        false,
        false,
        Some(Followup::Interrupt("random_interruptions")),
    );
}

enum Followup {
    Interrupt(&'static str),
    Rotate,
    Remove,
}

fn rotate(remove: bool, race: bool, followup: Option<Followup>) {
    run(remove, race, followup, loopback(), GENERATION, None, false);
}

#[test]
#[ignore]
fn rehearsal() {
    let generation = rehearsal_generation();
    let origin = rehearsal_origin();
    let clock = CurlTransport(origin);
    let time = SyncClient::new(&clock, origin, GROUP, generation, Zeroizing::new(A))
        .unwrap().time().unwrap();
    run(true, true, None, origin, generation, Some(time), false);
}

#[test]
#[ignore]
fn signed_edit_reaches_peer_once() {
    let (origin, generation) = match std::env::var("ARARAT_SYNC_SCENARIO").as_deref() {
        Ok("checkpoint") => (loopback(), GENERATION),
        Ok("staging") => (STAGING_ORIGIN, [44; 16]),
        _ => panic!("Run scripts/rust-http.mjs"),
    };
    let clock = CurlTransport(origin);
    let now = SyncClient::new(&clock, origin, GROUP, generation, Zeroizing::new(A))
        .unwrap().time().unwrap();
    run(false, true, None, origin, generation, Some(now), true);
}

fn run(remove: bool, race: bool, followup: Option<Followup>, origin: &'static str,
    generation: Group, time: Option<u64>, delivery: bool) {
    let live = time.is_some();
    let start = time.unwrap_or(NOW);
    let later = followup.is_some();
    let relay = Relay { live: time.map(|_| origin), ..Relay::default() };
    relay.relay_time.set(start);
    let g = Genesis::generate(origin.into(), generation).unwrap();
    let first = g.epoch().unwrap();
    let seed = if origin == STAGING_ORIGIN { [67; 32] } else { OPERATOR };
    let operator = public_key(&seed);
    let peer = DeviceKeys::generate().unwrap();
    let other = peer.candidate().unwrap();
    let client = |keys: &DeviceKeys| {
        SyncClient::new(
            &relay,
            origin,
            first.group(),
            generation,
            keys.signing.clone(),
        )
        .unwrap()
        .for_replica_pair()
    };
    let a = client(&g.keys);
    let b = client(&peer);
    a.create_replica(&g, &operator, &g.request.sign(&seed), start)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("store");
    Store::open(&path).unwrap();
    let db = Connection::open(&path).unwrap();
    let pins = MemoryPins::default();
    let dir = Directory {
        base: first.base(),
        entries: vec![],
    };
    let signer = g.keys.candidate().unwrap();
    let pin = StatePin::from_trusted(
        &encode(&joined_head(&first, &g.keys.signing)),
        vec![(signer.sign, first.roster_tip()[..16].try_into().unwrap())],
        &dir,
        signer.id,
    )
    .unwrap();
    Replica::install(&db, &pins, pin, dir, Map::default(), State::default()).unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    let invitation = [5; 16];
    a.create_pair(invitation, start).unwrap();
    b.reserve_pair(invitation, other.sign).unwrap();
    let proposal = Proposal::add(
        &first,
        &g.secrets,
        peer.admit(&AdmissionTarget::current(&first), Some(invitation))
            .unwrap(),
        Some(&g.keys),
    )
    .unwrap();
    mac.admit_device(
        &a,
        &first,
        &g.secrets.content,
        &operator,
        &proposal,
        1..=1,
        &mut false,
    )
    .unwrap();
    let epoch = Epoch::verify_roster(
        &[g.roster.clone(), proposal.roster],
        first.group(),
        generation,
        signer.sign,
        &g.secrets.content,
    )
    .unwrap();
    let read = |secret: &Digest, n| {
        ararat_core::sync::crypto::epoch_key(secret, first.group(), n, "relay")
    };
    let old = read(&g.secrets.content, 1);
    let phrase = g.secrets.phrase().unwrap();
    a.lookup_replica_recovery(&phrase, start).unwrap();
    let ack = |mac: &mut Replica<'_>, now| {
        let poll = mac.periodic_sync(
            &a,
            &g.secrets.content,
            &old,
            now,
            128,
            &Workspace::default(),
        );
        assert_eq!(poll.sync.unwrap(), Progress::Current);
        assert_eq!(poll.ack, Some(Ok(())));
    };
    ack(&mut mac, start);
    let status = || {
        let (code, bytes) = http("/rotation-status", "GET", &[], &[]);
        assert_eq!(code, 200);
        decode(&bytes, 256).unwrap()
    };
    if !live { assert_eq!(status(), array([uint(2), uint(1), uint(1)])); }
    let ids = if remove { vec![other.id] } else { vec![] };
    let prepare = |mac: &mut Replica<'_>, lost: &[Device], reviewed: &[Device]| {
        mac.prepare_rotation(
            &a,
            &epoch,
            &g.secrets.content,
            RecoverySelection { lost, keep: &[] },
            reviewed,
        )
    };
    assert!(prepare(&mut mac, &[signer.id], &[]).is_err());
    assert!(prepare(&mut mac, &[other.id], &[]).is_err());
    let now = if live { a.time().unwrap() } else { start + 61 };
    relay.relay_time.set(now);
    let advance = |mac: &mut Replica<'_>, cancel| {
        mac.advance_rotation(
            &a,
            &g.keys,
            &epoch,
            &g.secrets.content,
            &operator,
            relay.relay_time.get(),
            cancel,
        )
    };
    let upload = |step: &mut dyn FnMut() -> RotationStep| {
        for _ in 0..998 {
            match step() {
                RotationStep::Pending => (),
                RotationStep::Ready => return,
                _ => panic!("unexpected rotation step during upload"),
            }
        }
        panic!("rotation did not reach switch");
    };
    let empty = |db: &Connection| {
        assert_eq!(
            db.query_row("SELECT count(*) FROM sync_rotation", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    };
    let peer_path = path.with_extension("peer");
    Store::open(&peer_path).unwrap();
    let peer_db = Connection::open(peer_path).unwrap();
    let peer_pins = MemoryPins::default();
    if race || later {
        let page = b
            .state_request(1, &old, now, "page", encode(&array([text("start")])))
            .unwrap();
        let head = tuple::<4>(&decode(&page.body, LOG_LIMIT).unwrap())[0].clone();
        let directory = Directory {
            base: first.base(),
            entries: vec![],
        };
        let writers = vec![
            (signer.sign, first.roster_tip()[..16].try_into().unwrap()),
            (other.sign, epoch.roster_tip()[..16].try_into().unwrap()),
        ];
        let pin = StatePin::from_trusted(&encode(&head), writers, &directory, other.id).unwrap();
        Replica::install(
            &peer_db,
            &peer_pins,
            pin,
            directory,
            Map::default(),
            State::default(),
        )
        .unwrap();
    }
    if live {
        let mut peer = Replica::open(&peer_db, &peer_pins).unwrap();
        if delivery {
            let content = &g.secrets.content;
            let before = mac.pairing_pin(&a, &epoch, content).unwrap().0.revision;
            let sync = |r: &mut Replica<'_>, client: &SyncClient<'_>| {
                r.sync(client, content, &old, client.time().unwrap(), 128, &Workspace::default())
            };
            let op = edit("delivery");
            mac.queue(vec![op.clone()], vec![]).unwrap();
            relay.drop_commit.set(true);
            assert!(sync(&mut mac, &a).is_err());
            assert!(!relay.drop_commit.get());
            drop(mac);
            let mut resumed = Replica::open(&db, &pins).unwrap();
            assert_eq!(sync(&mut resumed, &a).unwrap(), Progress::Current);
            assert_eq!(resumed.pending(), 0);
            for _ in 0..2 {
                assert_eq!(sync(&mut peer, &b).unwrap(), Progress::Current);
                assert_eq!(peer.pairing_pin(&b, &epoch, content).unwrap().0.revision, before + 1);
                assert_eq!(peer.state().frontiers().len(), 1);
                assert!(peer.state().frontiers().contains_key(&op.key));
            }
            return;
        }
        rehearsal::exercise(&relay, &mut mac, &mut peer, &a, &b, &g, &epoch, other.id);
        return;
    }
    if let Some(Followup::Interrupt(case)) = followup {
        let begin = |mac: &mut Replica<'_>| prepare(mac, &[], &[]).unwrap();
        if case == "refused_freeze" {
            for status in ["507", "403"] {
                begin(&mut mac);
                for (fault, cancel) in [("drop", false), ("429", true), ("drop", true)] {
                    relay.trip.set(Some(("freeze", fault)));
                    assert!(advance(&mut mac, cancel).is_err());
                    assert!(mac.rotation_status(&g.keys).unwrap().is_some());
                }
                relay.trip.set(Some(("freeze", status)));
                assert!(matches!(
                    advance(&mut mac, true),
                    Ok(RotationStep::Cancelled)
                ));
                empty(&db);
            }
            return;
        }
        if case == "writing" {
            let mut writer = Replica::open(&peer_db, &peer_pins).unwrap();
            for pending in [false, true] {
                begin(&mut mac);
                db.execute_batch("CREATE TEMP TRIGGER stop BEFORE INSERT ON sync_rotation WHEN new.slot=1 BEGIN SELECT RAISE(ABORT,'stopped'); END").unwrap();
                assert!(advance(&mut mac, false).is_err());
                db.execute_batch("DROP TRIGGER stop").unwrap();
                mac = Replica::open(&db, &pins).unwrap();
                if pending {
                    mac.queue(vec![edit("typed-later")], vec![]).unwrap();
                    assert!(matches!(
                        advance(&mut mac, false),
                        Ok(RotationStep::Staged(_))
                    ));
                    assert_eq!(mac.pending(), 0);
                } else {
                    relay.trip.set(Some(("page", "drop")));
                    assert!(advance(&mut mac, false).is_err());
                }
                assert!(matches!(
                    advance(&mut mac, true),
                    Ok(RotationStep::Cancelled)
                ));
                writer
                    .queue(vec![edit(if pending { "b2" } else { "b1" })], vec![])
                    .unwrap();
                assert_eq!(
                    writer
                        .sync(
                            &b,
                            &g.secrets.content,
                            &old,
                            relay.relay_time.get(),
                            128,
                            &Workspace::default()
                        )
                        .unwrap(),
                    Progress::Current
                );
                assert_eq!(writer.pending(), 0);
                relay.relay_time.set(now + 61);
            }
            return;
        }
        if case == "random_interruptions" {
            let mut seed = 0x9e3779b97f4a7c15u64;
            let mut next = |n| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed as usize % n
            };
            let mut faults = ["drop", "lose", "429", "507", "hold", "expire"];
            for i in (1..faults.len()).rev() {
                faults.swap(i, next(i + 1));
            }
            for fault in faults {
                relay.relay_time.set(relay.relay_time.get() + 86400);
                begin(&mut mac);
                assert!(matches!(
                    advance(&mut mac, false),
                    Ok(RotationStep::Staged(_))
                ));
                if fault == "expire" {
                    relay.relay_time.set(relay.relay_time.get() + 1900);
                } else {
                    relay.trip.set(Some(("upload", fault)));
                    relay.release.set("abort");
                }
                for _ in 0..=next(3) {
                    let _ = advance(&mut mac, false);
                    if next(2) == 0 {
                        mac = Replica::open(&db, &pins).unwrap();
                    }
                }
                assert!(relay.trip.get().is_none());
                assert!(matches!(
                    advance(&mut mac, true),
                    Ok(RotationStep::Cancelled)
                ));
                empty(&db);
                let boot = a
                    .replica_bootstrap(relay.relay_time.get(), &operator)
                    .unwrap();
                assert_eq!(boot.epoch, 1);
                let page = b
                    .state_request(
                        1,
                        &old,
                        relay.relay_time.get(),
                        "page",
                        encode(&array([text("start")])),
                    )
                    .unwrap();
                let head = tuple::<4>(&decode(&page.body, LOG_LIMIT).unwrap())[0].clone();
                let lease = b
                    .freeze_rotation(
                        epoch.roster_tip(),
                        hash_value("manifest", &head),
                        1000,
                        None,
                        relay.relay_time.get(),
                    )
                    .unwrap();
                b.abort_rotation(lease.id, None, relay.relay_time.get())
                    .unwrap();
            }
            relay.relay_time.set(relay.relay_time.get() + 86400);
        }
        begin(&mut mac);
        assert!(matches!(
            advance(&mut mac, false),
            Ok(RotationStep::Staged(_))
        ));
        upload(&mut || advance(&mut mac, false).unwrap());
        let cancel = case == "late_abort";
        if case != "missing_pin" {
            relay.release.set(if cancel { "abort" } else { "renew" });
            relay.trip.set(Some(("switch", "hold")));
            assert!(advance(&mut mac, false).is_err());
            mac = Replica::open(&db, &pins).unwrap();
        }
        let result = advance(&mut mac, cancel);
        if case != "missing_pin" {
            assert_eq!(relay.deliver.get(), 200);
        }
        assert!(matches!(result, Ok(RotationStep::Committed(_))));
        let status = mac.rotation_status(&g.keys).unwrap();
        assert!(matches!(status, Some(RotationStatus::Committed(_))));
        assert!(Replica::open(&db, &MemoryPins::default()).is_err());
        assert_eq!(
            Replica::open(&db, &pins)
                .unwrap()
                .rotation_status(&g.keys)
                .unwrap(),
            status
        );
        return;
    }
    if !remove && !later {
        mac.queue(vec![edit("tombstone")], vec![]).unwrap();
        mac.sync(&a, &g.secrets.content, &old, now, 128, &Workspace::default()).unwrap();
        mac.queue(vec![edit("lost"), Operation {
            key: edit("tombstone").key, verb: Verb::Delete, body: None,
        }], vec![]).unwrap();
        relay.fault.set("commit");
        assert!(
            mac.sync(
                &a,
                &g.secrets.content,
                &old,
                now,
                128,
                &Workspace::default()
            )
            .is_err()
        );
        assert!(relay.fault.get().is_empty());
    }
    if race {
        prepare(&mut mac, &ids, &ids).unwrap();
        let RotationStep::Staged(stale) = advance(&mut mac, false).unwrap() else {
            panic!()
        };
        upload(&mut || advance(&mut mac, false).unwrap());
        a.abort_rotation(stale.id, None, now).unwrap();
        let mut writer = Replica::open(&peer_db, &peer_pins).unwrap();
        writer
            .queue(
                vec![edit("changed"), edit("survivor"), edit("overwrite")],
                vec![],
            )
            .unwrap();
        assert_eq!(
            writer
                .sync(
                    &b,
                    &g.secrets.content,
                    &old,
                    now,
                    128,
                    &Workspace::default()
                )
                .unwrap(),
            Progress::Current
        );
        assert_eq!(writer.pending(), 0);
        let both = array([uint(2), uint(2), uint(2)]);
        for _ in 0..60 {
            if status() == both { break; }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert_eq!(status(), both);
        assert!(matches!(
            advance(&mut mac, false).unwrap(),
            RotationStep::Pending
        ));
        assert_eq!(relay.rotation.borrow().last().unwrap().0, "renew");
    } else {
        prepare(&mut mac, &ids, &ids).unwrap();
        assert!(matches!(
            advance(&mut mac, false).unwrap(),
            RotationStep::Staged(_)
        ));
        db.execute(
            "VACUUM INTO ?1",
            [path.with_extension("copy").to_str().unwrap()],
        )
        .unwrap();
        let copy = Connection::open(path.with_extension("copy")).unwrap();
        assert!(Replica::open(&copy, &MemoryPins::default()).is_err());
        assert!(
            Replica::open(&copy, &pins)
                .unwrap()
                .rotation_status(&g.keys)
                .unwrap()
                .is_some()
        );
        db.execute(
            "VACUUM INTO ?1",
            [path.with_extension("changed").to_str().unwrap()],
        )
        .unwrap();
        let changed = Connection::open(path.with_extension("changed")).unwrap();
        let mut restored = Replica::open(&changed, &pins).unwrap();
        let keys = DeviceKeys {
            signing: g.keys.signing.clone(),
            sealing: peer.sealing.clone(),
        };
        assert!(matches!(
            restored
                .advance_rotation(&a, &keys, &epoch, &g.secrets.content, &operator, now, false)
                .unwrap(),
            RotationStep::Review
        ));
        empty(&changed);
        if !remove && !later {
            assert_eq!(mac.pending(), 0);
            assert!(mac.state().frontiers().contains_key(&edit("lost").key));
            assert!(matches!(
                advance(&mut mac, false).unwrap(),
                RotationStep::Pending
            ));
            db.execute("DELETE FROM sync_rotation", []).unwrap();
            prepare(&mut mac, &ids, &ids).unwrap();
            assert!(matches!(
                advance(&mut mac, false).unwrap(),
                RotationStep::Pending
            ));
            assert_eq!(relay.rotation.borrow().last().unwrap().0, "abort");
            assert!(matches!(
                advance(&mut mac, false).unwrap(),
                RotationStep::Staged(_)
            ));
        }
        relay.fault.set("abort");
        assert!(advance(&mut mac, true).is_err());
        assert!(matches!(
            advance(&mut Replica::open(&db, &pins).unwrap(), false).unwrap(),
            RotationStep::Cancelled
        ));
        empty(&db);
        prepare(&mut mac, &ids, &ids).unwrap();
        relay.fault.set("freeze");
        assert!(advance(&mut mac, false).is_err());
        if !remove {
            assert!(matches!(
                advance(&mut mac, true).unwrap(),
                RotationStep::Cancelled
            ));
            empty(&db);
            prepare(&mut mac, &ids, &ids).unwrap();
        }
    }
    drop(mac);
    drop(db);
    let db = Connection::open(&path).unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    let RotationStep::Staged(stage) = advance(&mut mac, false).unwrap() else {
        panic!()
    };
    if race {
        assert!(mac.state().frontiers().contains_key(&edit("changed").key));
        ack(&mut mac, now + 1);
    }
    assert!(prepare(&mut mac, &ids, &ids).is_err());
    assert!(
        mac.advance_rotation(
            &b,
            &g.keys,
            &epoch,
            &g.secrets.content,
            &operator,
            now,
            false
        )
        .is_err()
    );
    drop(mac);
    drop(db);
    let reopen = || {
        let db = Connection::open(&path).unwrap();
        let mut mac = Replica::open(&db, &pins).unwrap();
        advance(&mut mac, false)
    };
    if !remove {
        a.abort_rotation(stage.id, None, now).unwrap();
        relay.fault.set("full");
        assert!(matches!(reopen(), Err(StoreError(_, ararat_core::storage::StoreFailure::Http(507, None)))));
        assert_eq!(relay.rotation.borrow().last().unwrap().0, "renew");
        let RotationStep::Staged(rebuilt) = reopen().unwrap() else {
            panic!()
        };
        assert_ne!(rebuilt.id, stage.id);
        assert_eq!(rebuilt.reserved_bytes, stage.reserved_bytes);
    }
    relay.fault.set("full");
    assert!(matches!(reopen(), Err(StoreError(_, ararat_core::storage::StoreFailure::Http(507, None)))));
    assert_eq!(relay.rotation.borrow().last().unwrap().0, "renew");
    relay.fault.set("upload");
    assert!(reopen().is_err());
    relay.uploaded.set(0);
    assert!(matches!(reopen().unwrap(), RotationStep::Pending));
    let same_request = |action: &str| {
        let requests = relay.rotation.borrow();
        let mut attempts = requests.iter().rev().filter(|r| r.0 == action);
        let one = attempts.next().unwrap();
        let two = attempts.next().unwrap();
        assert!(one.1 == two.1 && one.2 != two.2);
    };
    same_request("upload");
    if remove && !race {
        same_request("freeze");
    }
    upload(&mut || reopen().unwrap());
    assert_eq!(stage.reserved_bytes, relay.uploaded.get());
    relay.fault.set("before_switch");
    assert!(reopen().is_err());
    assert!(matches!(reopen().unwrap(), RotationStep::Pending));
    relay.fault.set("conflict");
    if race {
        assert!(matches!(reopen().unwrap(), RotationStep::Pending));
        relay.fault.set("conflict");
        assert!(matches!(reopen().unwrap(), RotationStep::Review));
        assert_eq!(relay.rotation.borrow().last().unwrap().0, "abort");
        assert!(matches!(
            a.renew_rotation_stage(stage.id, None, now),
            Err(StoreError(_, ararat_core::storage::StoreFailure::Http(409, _)))
        ));
        let db = Connection::open(&path).unwrap();
        empty(&db);
        prepare(&mut Replica::open(&db, &pins).unwrap(), &ids, &ids).unwrap();
        assert!(matches!(reopen().unwrap(), RotationStep::Staged(_)));
        upload(&mut || reopen().unwrap());
        relay.fault.set("before_switch");
        assert!(reopen().is_err());
        assert!(matches!(reopen().unwrap(), RotationStep::Pending));
    } else {
        assert!(matches!(reopen().unwrap(), RotationStep::Pending));
        assert_eq!(relay.rotation.borrow().last().unwrap().0, "renew");
    }
    let snapshot = |name: &str| {
        Connection::open(&path)
            .unwrap()
            .execute(
                "VACUUM INTO ?1",
                [path.with_extension(name).to_str().unwrap()],
            )
            .unwrap();
    };
    if later {
        snapshot("ready");
    }
    relay.fault.set(if remove || later {
        "switch"
    } else {
        "wrong_receipt"
    });
    assert!(matches!(reopen(), Err(StoreError(_, ararat_core::storage::StoreFailure::Other))));
    assert!(relay.fault.get().is_empty());
    same_request("switch");
    let now = if later { now + 61 } else { now };
    relay.relay_time.set(now);
    if later {
        let boot = b.replica_bootstrap(now, &operator).unwrap();
        let roster = ararat_core::sync::roster::Roster::verify(
            &boot.revisions,
            first.group(),
            generation,
            signer.sign,
        )
        .unwrap();
        let opened = roster
            .open_handoff(2, &other.id, &peer.sealing, boot.handoff.as_ref().unwrap())
            .unwrap();
        let keys = EpochSecrets {
            content: Zeroizing::new(opened[1]),
            recovery: Zeroizing::new(opened[0]),
        };
        let current = Epoch::verify_roster(
            &boot.revisions,
            first.group(),
            generation,
            signer.sign,
            &keys.content,
        )
        .unwrap();
        let key = read(&keys.content, 2);
        let page = b
            .state_request(
                2,
                &key,
                now,
                "page",
                encode(&array([uint(2), uint(128), Value::Bool(false)])),
            )
            .unwrap();
        let response = decode(&page.body, 2 * LOG_LIMIT).unwrap();
        let proof = &tuple::<6>(&response)[1].as_array().unwrap()[0];
        let raw = decode(tuple::<2>(proof)[1].as_bytes().unwrap(), LOG_LIMIT).unwrap();
        let [event, head] = tuple::<2>(&raw);
        let link = tuple::<5>(event)[2]
            .as_bytes()
            .unwrap()
            .as_slice()
            .try_into()
            .unwrap();
        let directory = Directory {
            base: current.base(),
            entries: vec![],
        };
        let mut sponsor = Replica::open(&peer_db, &peer_pins).unwrap();
        assert!(
            sponsor
                .change_roster(
                    &roster,
                    &encode(head),
                    Some((directory, link)),
                    &b,
                    &g.secrets.content,
                    &key,
                    now
                )
                .unwrap()
                .is_none()
        );
        let third = DeviceKeys::generate().unwrap();
        let invitation = [6; 16];
        b.create_pair(invitation, now).unwrap();
        client(&third)
            .reserve_pair(invitation, third.candidate().unwrap().sign)
            .unwrap();
        let admission = third
            .admit(&AdmissionTarget::current(&current), Some(invitation))
            .unwrap();
        let proposal = Proposal::add(&current, &keys, admission, Some(&peer)).unwrap();
        sponsor
            .admit_device(
                &b,
                &current,
                &keys.content,
                &operator,
                &proposal,
                1..=3,
                &mut false,
            )
            .unwrap();
    }
    if later {
        snapshot("checking");
    }
    let sent = relay.rotation.borrow().len();
    let db = Connection::open(&path).unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    assert!(
        mac.advance_rotation(
            &a,
            &g.keys,
            &epoch,
            &g.secrets.content,
            &other.sign,
            now,
            false
        )
        .is_err()
    );
    assert_eq!(
        mac.rotation_status(&g.keys).unwrap(),
        Some(RotationStatus::Pending(Some(ids.clone())))
    );
    assert!(prepare(&mut mac, &ids, &ids).is_err());
    drop(mac);
    drop(db);
    let RotationStep::Committed(first_result) = reopen().unwrap() else {
        panic!()
    };
    let db = Connection::open(&path).unwrap();
    let mut mac = Replica::open(&db, &pins).unwrap();
    let Some(RotationStatus::Committed(hash)) = mac.rotation_status(&g.keys).unwrap() else {
        panic!()
    };
    assert!(prepare(&mut mac, &ids, &ids).is_err());
    drop(mac);
    drop(db);
    let RotationStep::Committed(secrets) = reopen().unwrap() else {
        panic!()
    };
    assert_eq!(relay.rotation.borrow().len(), sent);
    assert!(secrets.content == first_result.content && secrets.recovery == first_result.recovery);
    let db = Connection::open(&path).unwrap();
    let mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(
        mac.rotation_status(&g.keys).unwrap(),
        Some(RotationStatus::Committed(hash))
    );
    let body = decode(&relay.rotation.borrow().last().unwrap().1, LOG_LIMIT).unwrap();
    let recipients: Vec<_> = tuple::<7>(&body)[1]
        .as_array()
        .unwrap()
        .iter()
        .map(|delivery| tuple::<2>(delivery)[0].clone())
        .collect();
    assert_eq!(recipients.contains(&bytes(other.id)), !remove);
    assert!(recipients.contains(&bytes(signer.id)));
    assert!(secrets.content != g.secrets.content && secrets.recovery != g.secrets.recovery);
    assert!(
        matches!(a.lookup_replica_recovery(&phrase, now), Err(e) if e.0 == "Relay returned HTTP 401")
    );
    let bootstrap = a.replica_bootstrap(now, &operator).unwrap();
    let roster = ararat_core::sync::roster::Roster::verify(
        &bootstrap.revisions,
        first.group(),
        generation,
        signer.sign,
    )
    .unwrap();
    let installed = roster
        .open_handoff(
            bootstrap.epoch,
            &signer.id,
            &g.keys.sealing,
            bootstrap.handoff.as_ref().unwrap(),
        )
        .unwrap();
    let restored = EpochSecrets {
        content: Zeroizing::new(installed[1]),
        recovery: Zeroizing::new(installed[0]),
    };
    assert!(restored.phrase().unwrap() == secrets.phrase().unwrap());
    let offer = a
        .lookup_replica_recovery(&restored.phrase().unwrap(), now)
        .unwrap();
    let next = offer
        .verify_roster(generation, &bootstrap.revisions)
        .unwrap();
    assert_eq!(next.epoch(), 2);
    assert_eq!(
        next.roster().active_devices().len(),
        if remove {
            1
        } else if later {
            3
        } else {
            2
        }
    );
    let key = read(&secrets.content, 2);
    assert_eq!(
        a.state_request(2, &old, now, "ack", encode(&Value::Null))
            .unwrap()
            .status,
        401
    );
    if remove {
        assert_eq!(
            b.state_request(2, &key, now, "ack", encode(&Value::Null))
                .unwrap()
                .status,
            403
        );
        for _ in 0..60 {
            if status() == array([uint(1), uint(1), uint(if race { 3 } else { 2 })]) {
                if race {
                    let mut owner = Replica::open(&db, &pins).unwrap();
                    pair_after_collection(
                        &relay,
                        &a,
                        &g,
                        &next,
                        &secrets,
                        &mut owner,
                        &body,
                        now + 61,
                    );
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("writer not released or collection stalled: {:?}", status());
    }
    let box_bytes = b
        .replica_bootstrap(now, &operator)
        .unwrap()
        .handoff
        .unwrap();
    let opened = next
        .open_roster_handoff(&other.id, &peer.sealing, &box_bytes)
        .unwrap();
    assert!(opened[0] == *secrets.recovery && opened[1] == *secrets.content);
    if !later {
        pair_after_collection(&relay, &a, &g, &next, &secrets, &mut Replica::open(&db, &pins).unwrap(), &body, now + 61);
    }
    if later {
        let now = now + 61;
        relay.relay_time.set(now);
        let mut sponsor = Replica::open(&peer_db, &peer_pins).unwrap();
        let removed = matches!(followup, Some(Followup::Remove));
        if !removed {
            sponsor.queue(vec![edit("between")], vec![]).unwrap();
            assert_eq!(
                sponsor
                    .sync(&b, &secrets.content, &key, now, 128, &Workspace::default())
                    .unwrap(),
                Progress::Current
            );
        }
        let lost = if removed { vec![signer.id] } else { vec![] };
        let reviewed = next.roster().removal_candidates(&lost, other.id).unwrap();
        let selection = RecoverySelection {
            lost: &lost,
            keep: &[],
        };
        sponsor
            .prepare_rotation(&b, &next, &secrets.content, selection, &reviewed)
            .unwrap();
        let mut step = || {
            sponsor
                .advance_rotation(&b, &peer, &next, &secrets.content, &operator, now, false)
                .unwrap()
        };
        assert!(matches!(step(), RotationStep::Staged(_)));
        upload(&mut step);
        let RotationStep::Committed(latest) = step() else {
            panic!()
        };
        let key = read(&latest.content, 3);
        if !removed {
            use ararat_core::sync::catchup::continuity::VerifyError;
            let boot = a.replica_bootstrap(now, &operator).unwrap();
            let current = Epoch::verify_roster(
                &boot.revisions,
                first.group(),
                GENERATION,
                signer.sign,
                &latest.content,
            )
            .unwrap();
            let get = |route, request| {
                let r = a.state_request(3, &key, now, route, encode(&request))?;
                if r.status != 200 {
                    return Err(StoreError::http(r.status));
                }
                decode(&r.body, 2 * LOG_LIMIT)
            };
            let page = get("page", array([uint(2), uint(128), Value::Bool(false)])).unwrap();
            let [head, changes, ..] = tuple::<6>(&page);
            let proofs: Vec<_> = changes
                .as_array()
                .unwrap()
                .iter()
                .map(|p| tuple::<2>(p)[1].as_bytes().unwrap().clone())
                .collect();
            assert_eq!(proofs.len(), 4);
            let stage = &tuple::<7>(&body)[2];
            assert!(matches!(
                get("base", array([stage.clone(), uint(0)])).unwrap_err().1,
                ararat_core::storage::StoreFailure::Http(404 | 409, _)
            ));
            let before = pins.read().unwrap();
            let run = |missing: Option<u16>| {
                mac.verify_rotations(
                    &current,
                    &g.secrets.content,
                    &latest.content,
                    1,
                    &proofs,
                    |request| {
                        let [id, n] = tuple(&request);
                        if id == stage {
                            assert_ne!(n, &uint(0));
                            if let Some(code) = missing {
                                return Err(StoreError::http(code));
                            }
                        }
                        get("base", request)
                    },
                )
            };
            for code in [404, 409] {
                assert!(matches!(
                    run(Some(code)),
                    Err(VerifyError::MissingDirectory)
                ));
            }
            let result = run(None).unwrap();
            assert_eq!(result.candidate.pin.hash(), hash_value("manifest", head));
            let mut tree = Tree::default();
            for (&id, desc) in &result.candidate.map().items {
                tree.set(id, Some(desc)).unwrap();
            }
            assert_eq!(
                bytes(state_root(
                    tree.root(),
                    current.base(),
                    &result.candidate.map().bitmap,
                )),
                tuple::<7>(&tuple::<2>(head)[0])[3]
            );
            assert!(result.state.frontiers().contains_key(&edit("between").key));
            assert_eq!(pins.read().unwrap(), before);
            assert!(mac.state().frontiers().is_empty());
        }
        for stage in [tuple::<7>(&body)[2].clone(), Value::Null] {
            let response = b
                .state_request(3, &key, now, "base", encode(&array([stage, uint(2)])))
                .unwrap();
            assert_eq!(response.status, 200);
        }
        assert!(
            a.lookup_replica_recovery(&secrets.phrase().unwrap(), now)
                .is_err()
        );
        for name in ["checking", "ready"] {
            let db = Connection::open(path.with_extension(name)).unwrap();
            let mut restored = Replica::open(&db, &pins).unwrap();
            let count = relay.rotation.borrow().len();
            assert!(matches!(
                advance(&mut restored, false).unwrap(),
                RotationStep::Superseded
            ));
            assert_eq!(
                relay.rotation.borrow().len(),
                count + usize::from(name == "ready")
            );
            assert_eq!(
                restored.rotation_status(&g.keys).unwrap(),
                Some(RotationStatus::Superseded(hash))
            );
        }
        assert_eq!(relay.switch_status.get(), if removed { 403 } else { 409 });
    }
}

fn pair_after_collection(
    relay: &Relay,
    a: &SyncClient<'_>,
    g: &Genesis,
    next: &Epoch,
    secrets: &EpochSecrets,
    owner: &mut Replica<'_>,
    body: &Value,
    now: u64,
) {
    let operator = public_key(&OPERATOR);
    relay.relay_time.set(now);
    let read = ararat_core::sync::crypto::epoch_key(&secrets.content, next.group(), 2, "relay");
    let raw = relay
        .rotation
        .borrow()
        .iter()
        .rev()
        .find(|r| r.0 == "upload")
        .unwrap()
        .1
        .clone();
    let upload = decode(&raw, LOG_LIMIT).unwrap();
    let directory = decode(tuple::<3>(&upload)[2].as_bytes().unwrap(), LOG_LIMIT).unwrap();
    let entries = directory
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            let [id, desc, rev] = tuple(item);
            let revision = rev.as_integer().map(|r| u64::try_from(r).unwrap());
            (
                id.as_bytes().unwrap().as_slice().try_into().unwrap(),
                desc.clone(),
                revision,
            )
        })
        .collect();
    let directory = Directory {
        base: next.base(),
        entries,
    };
    let [_, _, _, _, _, head, link] = tuple(body);
    assert!(
        owner
            .change_roster(
                next.roster(),
                &encode(head),
                Some((
                    directory,
                    link.as_bytes().unwrap().as_slice().try_into().unwrap()
                )),
                a,
                &g.secrets.content,
                &read,
                now
            )
            .unwrap()
            .is_none()
    );
    let key = edit(if relay.live.is_some() { "a-0" } else { "changed" }).key;
    let collected = next.roster().active_devices().len() == 1;
    let keys = DeviceKeys::generate().unwrap();
    let origin = relay.live.unwrap_or_else(loopback);
    let c = SyncClient::new(
        relay,
        origin,
        next.group(),
        next.generation(),
        keys.signing.clone(),
    )
    .unwrap()
    .for_replica_pair();
    let mut interrupted = JoinDownload::default();
    if collected && relay.live.is_none() {
        let offer = c.lookup_replica_recovery(&secrets.phrase().unwrap(), now).unwrap();
        relay.trip.set(Some(("base", "429")));
        let error = RecoveryCandidate::read(&c, &offer, &keys, &operator, &mut interrupted).err().unwrap();
        assert_eq!(error, StoreError::http(429));
    }
    if collected {
        owner
            .queue(
                vec![Operation {
                    key: key.clone(),
                    verb: Verb::Delete,
                    body: None,
                }],
                vec![],
            )
            .unwrap();
        for _ in 0..2 {
            let poll = owner.periodic_sync(a, &secrets.content, &read, now, 128, &Workspace::default());
            assert_eq!(poll.sync.unwrap(), Progress::Current);
            assert_eq!(poll.ack, Some(Ok(())));
        }
    }
    let send = |owner: &mut Replica<'_>, operation: Operation| {
        owner.queue(vec![operation], vec![]).unwrap();
        assert_eq!(
            owner.sync(a, &secrets.content, &read, now, 128, &Workspace::default()).unwrap(),
            Progress::Current
        );
    };
    let (pin, floors) = if relay.live.is_some() {
        let start = std::time::Instant::now();
        loop {
            let (pin, floors) = owner.pairing_pin(a, next, &secrets.content).unwrap();
            if pin.floor == pin.revision {
                eprintln!("collection floor={} waited_ms={}", pin.floor, start.elapsed().as_millis());
                break (pin, floors);
            }
            assert!(start.elapsed().as_secs() < 120, "collection did not reach {}", pin.revision);
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    } else {
        if collected {
            for _ in 0..120 {
                let (_, answer) = http("/rotation-status", "GET", &[], &[]);
                if decode(&answer, 256).unwrap() == array([uint(1), uint(1), uint(5)]) {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }
        if !collected {
            send(owner, edit("overlay"));
            send(owner, Operation { key: edit("overlay").key, verb: Verb::Delete, body: None });
        }
        let result = owner.pairing_pin(a, next, &secrets.content).unwrap();
        assert_eq!(result.0.floor, if collected { 5 } else { 1 });
        result
    };
    let now = if relay.live.is_some() { a.time().unwrap() } else { now };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("third");
    let backup = dir.path().join("backup");
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    if collected && relay.live.is_none() {
        let offer = c.lookup_replica_recovery(&secrets.phrase().unwrap(), now).unwrap();
        let monitor = Connection::open(&path).unwrap();
        let version = || monitor.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0)).unwrap();
        let before = version();
        for fault in ["bitmap", "chunk", "floor"] {
            let transport = During {
                relay, starts: Cell::new(0), fetched: Default::default(), fault,
                boundary: None, commit: RefCell::new(None),
            };
            let bad = SyncClient::new(&transport, loopback(), next.group(), GENERATION, keys.signing.clone()).unwrap();
            assert!(RecoveryCandidate::read(&bad, &offer, &keys, &operator, &mut JoinDownload::default()).is_err());
        }
        let recovered = RecoveryCandidate::read(&c, &offer, &keys, &operator, &mut interrupted).unwrap();
        assert_eq!(version(), before);
        assert_eq!(recovered.epoch().roster_tip(), next.roster_tip());
        assert!(pins.read().unwrap().is_none());
    }
    let (mut sponsor, code) = Sponsor::create(now).unwrap();
    let id = sponsor.id();
    a.create_pair(id, now).unwrap();
    let candidate = keys.candidate().unwrap();
    c.reserve_pair(id, candidate.sign).unwrap();
    let (joiner, ke1) = Joiner::start(id, code, now + 300, now).unwrap();
    let ke2 = sponsor.start(&ke1, candidate.sign, now).unwrap();
    let (mut joiner, ke3) = joiner.finish(&ke2, now).unwrap();
    let mut sponsor = sponsor.finish(&ke3, now).unwrap();
    let incoming = sponsor
        .receive_candidate(&joiner.send_candidate(candidate, now).unwrap(), now)
        .unwrap();
    let offer = sponsor
        .confirm_replica(incoming, AdmissionTarget::current(next), pin, now)
        .unwrap();
    let target = joiner.receive_target(&offer, now).unwrap();
    let proof = joiner.admit(&store, target, &keys, now).unwrap();
    let proposal = sponsor.admit(&proof, next, secrets, &g.keys, now).unwrap();
    owner
        .admit_device(
            a,
            next,
            &secrets.content,
            &operator,
            &proposal,
            floors.clone(),
            &mut false,
        )
        .unwrap();
    let boot = c.replica_bootstrap(now, &operator).unwrap();
    let roster = ararat_core::sync::roster::Roster::verify(
        &boot.revisions,
        next.group(),
        next.generation(),
        g.keys.candidate().unwrap().sign,
    )
    .unwrap();
    let opened = target
        .open_handoff(&keys, &roster, boot.handoff.as_ref().unwrap())
        .unwrap();
    let epoch = Epoch::verify_roster(
        &boot.revisions,
        next.group(),
        next.generation(),
        g.keys.candidate().unwrap().sign,
        &opened.content,
    )
    .unwrap();
    store.sync_backup(backup.clone()).unwrap();
    if relay.live.is_some() {
        let choices = ararat_core::sync::initial::Choices::default();
        let mut download = JoinDownload::default();
        let joined = Creator::join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
        let preview = joined.preview(&backup, &choices).unwrap();
        drop(joined);
        let joined = Creator::approved_join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
        joined.install(&store, &backup, &choices, preview.approved_content).unwrap();
        let db = Connection::open(&path).unwrap();
        let third = Replica::open(&db, &*pins).unwrap();
        assert!(!third.state().frontiers().contains_key(&key));
        let mut expected = owner.state().frontiers();
        if let Some(deleted) = expected.remove(&key) {
            assert!(deleted.iter().all(|entry| entry.operation.body.is_none()));
        }
        assert_eq!(third.state().frontiers(), expected);
        eprintln!("new Mac joined after collection");
        rehearsal::recover(relay, &epoch, &opened, &third);
        return;
    }
    struct During<'a> {
        relay: &'a Relay,
        starts: Cell<u8>,
        fetched: RefCell<std::collections::BTreeSet<Vec<u8>>>,
        fault: &'static str,
        boundary: Option<Value>,
        commit: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
    }
    impl Transport for During<'_> {
        fn execute(&self, r: Request) -> Result<Response, StoreError> {
            if r.url.ends_with("/ack") && let Some(boundary) = &self.boundary {
                let mut reply = self.relay.execute(r)?;
                reply.body = encode(&array([Value::Null, boundary.clone()]));
                return Ok(reply);
            }
            let start = r.url.ends_with("/page") && r.body == encode(&array([text("start")]));
            let base = r.url.ends_with("/base");
            let page = r.url.ends_with("/page") && !start;
            if start {
                self.starts.set(self.starts.get() + 1);
            }
            let status = match self.fault {
                "old start" if start => 400,
                "old base" if base => 404,
                "rotated" if base && !self.fetched.borrow().is_empty() => 401,
                "race" if base && self.starts.get() == 1 => 409,
                "race" if base && self.starts.get() == 2 && !self.fetched.borrow().is_empty() => {
                    return Err(StoreError::network());
                }
                "race" if page && self.starts.get() == 4 => 409,
                "race" if page && self.starts.get() == 5 => 429,
                _ => 0,
            };
            if status != 0 {
                return Ok(Response {
                    status,
                    body: vec![],
                });
            }
            if base {
                assert!(self.fetched.borrow_mut().insert(r.body.clone()));
            }
            let mut reply = self.relay.execute(r)?;
            if start && self.starts.get() == 6 {
                self.commit.borrow_mut().take().unwrap()();
            }
            if start && self.fault == "floor" {
                let decoded = decode(&reply.body, LOG_LIMIT)?;
                let [head, boundary, base, bits] = tuple(&decoded);
                let forged = array([uint(4), tuple::<2>(boundary)[1].clone()]);
                reply.body = encode(&array([head.clone(), forged, base.clone(), bits.clone()]));
            }
            if start && self.fault == "bitmap" {
                let decoded = decode(&reply.body, LOG_LIMIT)?;
                let [head, boundary, base, _] = tuple(&decoded);
                reply.body = encode(&array([
                    head.clone(),
                    boundary.clone(),
                    base.clone(),
                    bytes([0]),
                ]));
            }
            if base && self.fault == "chunk" {
                *reply.body.last_mut().unwrap() ^= 1;
            }
            if page && self.fault == "race" && self.starts.get() == 3 {
                let decoded = decode(&reply.body, LOG_LIMIT)?;
                let [head, _, rows, cursor, done, limit] = tuple(&decoded);
                reply.body = encode(&array([
                    head.clone(),
                    array([]),
                    rows.clone(),
                    cursor.clone(),
                    done.clone(),
                    limit.clone(),
                ]));
            }
            Ok(reply)
        }
    }
    let client = |t| {
        SyncClient::new(
            t,
            origin,
            next.group(),
            next.generation(),
            keys.signing.clone(),
        )
        .unwrap()
        .for_replica_pair()
    };
    let saved = store.sync_paired_pin(candidate.id).unwrap();
    let monitor = Connection::open(&path).unwrap();
    let unsent = pending(&store, &monitor);
    let version = || {
        monitor
            .query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
            .unwrap()
    };
    let before = version();
    let faults: &[_] = if collected {
        &["old start", "old base", "rotated", "bitmap", "chunk"]
    } else {
        &["floor"]
    };
    for &fault in faults {
        let transport = During {
            relay,
            starts: Cell::new(0),
            fetched: Default::default(),
            fault,
            boundary: None,
            commit: RefCell::new(None),
        };
        let failed = SyncClient::new(
            &transport,
            origin,
            next.group(),
            next.generation(),
            keys.signing.clone(),
        )
        .unwrap()
        .for_replica_pair();
        let err = Creator::join(
            &store,
            &failed,
            &epoch,
            &opened.content,
            &mut JoinDownload::default(),
        )
        .err()
        .unwrap();
        if fault == "rotated" {
            assert_eq!(err.1, ararat_core::storage::StoreFailure::GroupKeyChanged);
        }
        assert_eq!(version(), before);
        assert!(pins.read().unwrap().is_none() && !store.replica_active());
        assert_eq!(store.sync_paired_pin(candidate.id).unwrap(), saved);
        assert_eq!(pending(&store, &monitor), unsent);
    }
    let choices = ararat_core::sync::initial::Choices::default();
    if !collected {
        assert_eq!(*floors.end(), 3);
        let transport = During {
            relay,
            starts: Cell::new(0),
            fetched: Default::default(),
            fault: "ack",
            boundary: Some(array([uint(pin.revision), head.clone()])),
            commit: RefCell::new(None),
        };
        let mut saved = JoinDownload::default();
        Creator::join(&store, &c, &epoch, &opened.content, &mut saved).unwrap();
        let failed = client(&transport);
        let err = Creator::approved_join(&store, &failed, &epoch, &opened.content, &mut saved)
            .err().unwrap();
        assert_eq!(err, StoreError::join_changed());
        assert_eq!(version(), before);
        let forged = During {
            relay,
            starts: Cell::new(0),
            fetched: Default::default(),
            fault: "floor",
            boundary: None,
            commit: RefCell::new(None),
        };
        let failed = client(&forged);
        for name in ["overlay", "tombstone"] {
            send(owner, edit(name));
            let fresh = |c: &SyncClient<'_>| -> Result<(), StoreError> {
                Creator::join(&store, c, &epoch, &opened.content, &mut JoinDownload::default()).map(|_| ())
            };
            fresh(&c).unwrap();
            forged.fetched.borrow_mut().clear();
            assert_eq!(fresh(&failed).err().unwrap().0, "Invalid pinned deletion evidence");
            assert_eq!(version(), before);
        }
        let mut download = JoinDownload::default();
        let joined = Creator::join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
        let preview = joined.preview(&backup, &choices).unwrap();
        drop(joined);
        let joined = Creator::approved_join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
        joined.install(&store, &backup, &choices, preview.approved_content).unwrap();
        let third = Replica::open(&monitor, &*pins).unwrap();
        for name in ["overlay", "tombstone"] {
            assert_eq!(third.state().frontiers()[&edit(name).key][0].operation.body.as_deref(), Some(b"true".as_slice()));
        }
        return;
    }
    let original = Creator::join(
        &store,
        &c,
        &epoch,
        &opened.content,
        &mut JoinDownload::default(),
    )
    .unwrap()
    .preview(&backup, &choices)
    .unwrap();
    relay.relay_time.set(now + 61);
    let transport = During {
        relay,
        starts: Cell::new(0),
        fetched: Default::default(),
        fault: "race",
        boundary: None,
        commit: RefCell::new(Some(Box::new(|| {
            let mut change = edit("overwrite");
            change.body = Some(b"false".to_vec());
            owner.queue(vec![change], vec![]).unwrap();
            assert_eq!(
                owner
                    .sync(
                        a,
                        &secrets.content,
                        &read,
                        now + 61,
                        128,
                        &Workspace::default()
                    )
                    .unwrap(),
                Progress::Current
            );
        }))),
    };
    let c = client(&transport);
    let mut download = JoinDownload::default();
    let clock = || {
        if transport.starts.get() == 2 && transport.fetched.borrow().len() == 1 {
            return Err(StoreError(
                "Reading group data".into(),
                ararat_core::storage::StoreFailure::JoinPending,
            ));
        }
        c.time()
    };
    let paced = client(&transport).with_relay_clock(&clock);
    let paused = Creator::join(&store, &paced, &epoch, &opened.content, &mut download)
        .err()
        .unwrap();
    assert_eq!(paused.1, ararat_core::storage::StoreFailure::JoinPending);
    assert_eq!(version(), before);
    let offline = Creator::join(&store, &c, &epoch, &opened.content, &mut download)
        .err()
        .unwrap();
    assert_eq!(offline, StoreError::network());
    assert_eq!(version(), before);
    let busy = Creator::join(&store, &c, &epoch, &opened.content, &mut download)
        .err()
        .unwrap();
    assert_eq!(busy.1, ararat_core::storage::StoreFailure::Http(429, None));
    assert_eq!(transport.starts.get(), 5);
    assert_eq!(version(), before);
    let changed = Creator::join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
    drop(changed);
    let changed = Creator::approved_join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
    assert!(
        changed
            .install(&store, &backup, &choices, original.approved_content)
            .is_err()
    );
    assert!(!store.replica_active());
    assert_eq!(version(), before);
    let joined = Creator::join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
    let preview = joined.preview(&backup, &choices).unwrap();
    drop(joined);
    let joined = Creator::approved_join(&store, &c, &epoch, &opened.content, &mut download).unwrap();
    assert_eq!(transport.fetched.borrow().len(), 2);
    joined
        .install(&store, &backup, &choices, preview.approved_content)
        .unwrap();
    let db = Connection::open(&path).unwrap();
    let third = Replica::open(&db, &*pins).unwrap();
    assert!(!third.state().frontiers().contains_key(&key));
    assert!(
        third
            .state()
            .frontiers()
            .contains_key(&edit("survivor").key)
    );
    assert_eq!(
        third.state().frontiers()[&edit("overwrite").key][0]
            .operation
            .body
            .as_deref(),
        Some(b"false".as_slice())
    );
}

#[path = "rehearsal.rs"]
mod rehearsal;
