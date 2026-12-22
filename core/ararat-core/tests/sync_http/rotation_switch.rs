use super::*;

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
    let later = followup.is_some();
    let relay = Relay::default();
    relay.relay_time.set(NOW);
    let g = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let first = g.epoch().unwrap();
    let operator = public_key(&OPERATOR);
    let peer = DeviceKeys::generate().unwrap();
    let other = peer.candidate().unwrap();
    let client = |keys: &DeviceKeys| {
        SyncClient::new(
            &relay,
            loopback(),
            first.group(),
            GENERATION,
            keys.signing.clone(),
        )
        .unwrap()
        .for_replica_pair()
    };
    let a = client(&g.keys);
    let b = client(&peer);
    a.create_replica(&g, &operator, &g.request.sign(&OPERATOR), NOW)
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
    a.create_pair(invitation, NOW).unwrap();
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
        GENERATION,
        signer.sign,
        &g.secrets.content,
    )
    .unwrap();
    let read = |secret: &Digest, n| {
        ararat_core::sync::crypto::epoch_key(secret, first.group(), n, "relay")
    };
    let old = read(&g.secrets.content, 1);
    let phrase = g.secrets.phrase().unwrap();
    a.lookup_replica_recovery(&phrase, NOW).unwrap();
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
    ack(&mut mac, NOW);
    let status = || {
        let (code, bytes) = http("/rotation-status", "GET", &[], &[]);
        assert_eq!(code, 200);
        decode(&bytes, 256).unwrap()
    };
    assert_eq!(status(), array([uint(2), uint(1), uint(1)]));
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
    let now = NOW + 61;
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
        mac.queue(vec![edit("lost")], vec![]).unwrap();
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
        writer.queue(vec![edit("changed")], vec![]).unwrap();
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
        assert_eq!(status(), array([uint(2), uint(1), uint(1)]));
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
        assert!(matches!(reopen().unwrap(), RotationStep::Pending));
        assert_eq!(relay.rotation.borrow().last().unwrap().0, "renew");
        let RotationStep::Staged(rebuilt) = reopen().unwrap() else {
            panic!()
        };
        assert_ne!(rebuilt.id, stage.id);
        assert_eq!(rebuilt.reserved_bytes, stage.reserved_bytes);
    }
    relay.fault.set("full");
    assert!(matches!(reopen().unwrap(), RotationStep::Pending));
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
            Err(RotationError::Http(409))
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
    assert!(matches!(reopen(), Err(RotationError::Failed(_))));
    assert!(relay.fault.get().is_empty());
    same_request("switch");
    let now = if later { now + 61 } else { now };
    relay.relay_time.set(now);
    if later {
        let boot = b.replica_bootstrap(now, &operator).unwrap();
        let roster = ararat_core::sync::roster::Roster::verify(
            &boot.revisions,
            first.group(),
            GENERATION,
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
            GENERATION,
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
        Some(RotationStatus::Pending)
    );
    assert!(prepare(&mut mac, &ids, &ids).is_err());
    assert!(mac.rotation_installed(&g.keys, [0; 32]).is_err());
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
    assert!(mac.rotation_installed(&g.keys, [0; 32]).is_err());
    drop(mac);
    drop(db);
    let RotationStep::Committed(secrets) = reopen().unwrap() else {
        panic!()
    };
    assert_eq!(relay.rotation.borrow().len(), sent);
    assert!(secrets.content == first_result.content && secrets.recovery == first_result.recovery);
    let db = Connection::open(&path).unwrap();
    let mac = Replica::open(&db, &pins).unwrap();
    mac.rotation_installed(&g.keys, hash).unwrap();
    empty(&db);
    drop(mac);
    drop(db);
    let db = Connection::open(&path).unwrap();
    let mac = Replica::open(&db, &pins).unwrap();
    assert_eq!(
        mac.rotation_status(&g.keys).unwrap(),
        Some(RotationStatus::Unseen(hash))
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
        GENERATION,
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
        .verify_roster(GENERATION, &bootstrap.revisions)
        .unwrap();
    assert_eq!(next.epoch(), 2);
    mac.rotation_phrase_seen(hash).unwrap();
    assert_eq!(
        Replica::open(&db, &pins)
            .unwrap()
            .rotation_status(&g.keys)
            .unwrap(),
        None
    );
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
    if later {
        let now = now + 61;
        relay.relay_time.set(now);
        let mut sponsor = Replica::open(&peer_db, &peer_pins).unwrap();
        let removed = matches!(followup, Some(Followup::Remove));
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
        assert!(matches!(step(), RotationStep::Committed(_)));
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
            restored.rotation_installed(&g.keys, hash).unwrap();
            empty(&db);
            assert_eq!(restored.rotation_status(&g.keys).unwrap(), None);
        }
        assert_eq!(relay.switch_status.get(), if removed { 403 } else { 409 });
    }
}
