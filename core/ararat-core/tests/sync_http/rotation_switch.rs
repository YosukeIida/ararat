use super::*;

#[test]
#[ignore]
fn remove_before_first_ack() {
    rotate(true, false, false);
}

#[test]
#[ignore]
fn change_phrase() {
    rotate(false, false, false);
}

#[test]
#[ignore]
fn remove_and_change_phrase() {
    rotate(true, true, false);
}

#[test]
#[ignore]
fn lost_switch_followed_by_admission_and_rotation() {
    rotate(false, false, true);
}

fn rotate(remove: bool, race: bool, later: bool) {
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
    let prepare = |mac: &mut Replica<'_>, lost: &[Device], reviewed: &[Device], now| {
        mac.prepare_rotation(
            &a,
            &epoch,
            &g.secrets.content,
            RecoverySelection { lost, keep: &[] },
            reviewed,
            now,
        )
    };
    assert!(prepare(&mut mac, &[signer.id], &[], NOW).is_err());
    assert!(prepare(&mut mac, &[other.id], &[], NOW).is_err());
    let now = NOW + 61;
    relay.relay_time.set(now);
    if race {
        let stale = prepare(&mut mac, &ids, &ids, NOW).unwrap();
        stale.upload(&a, NOW).unwrap();
        a.abort_rotation(stale.lease().id, None, NOW).unwrap();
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
        let db = Connection::open_in_memory().unwrap();
        let pins = MemoryPins::default();
        Replica::install(&db, &pins, pin, directory, Map::default(), State::default()).unwrap();
        let mut writer = Replica::open(&db, &pins).unwrap();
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
            stale.switch(&a, &operator, now),
            Err(RotationError::Http(409))
        ));
    }
    let peer_path = path.with_extension("peer");
    Store::open(&peer_path).unwrap();
    let peer_db = Connection::open(peer_path).unwrap();
    let peer_pins = MemoryPins::default();
    if later {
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
    let stage = prepare(&mut mac, &ids, &ids, now).unwrap();
    if race {
        assert!(mac.state().frontiers().contains_key(&edit("changed").key));
        ack(&mut mac, now + 1);
    }
    assert!(stage.upload(&b, now).is_err());
    relay.uploaded.set(0);
    stage.upload(&a, now).unwrap();
    assert_eq!(stage.lease().reserved_bytes, relay.uploaded.get());
    relay.fault.set("switch");
    assert!(matches!(
        stage.switch(&a, &operator, now),
        Err(RotationError::Failed(_))
    ));
    assert!(relay.fault.get().is_empty());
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
    relay.fault.set("wrong_receipt");
    assert!(matches!(
        stage.switch(&a, &operator, now + 1),
        Err(RotationError::Failed(_))
    ));
    let secrets = stage.switch(&a, &operator, now + 1).unwrap();
    assert!(stage.switch(&a, &operator, now + 2).is_ok());
    assert!(secrets.content != g.secrets.content && secrets.recovery != g.secrets.recovery);
    assert!(
        matches!(a.lookup_replica_recovery(&phrase, now), Err(e) if e.0 == "Relay returned HTTP 401")
    );
    let offer = a
        .lookup_replica_recovery(&secrets.phrase().unwrap(), now)
        .unwrap();
    let bootstrap = a.replica_bootstrap(now, &operator).unwrap();
    let next = offer
        .verify_roster(GENERATION, &bootstrap.revisions)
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
        let selection = RecoverySelection {
            lost: &[],
            keep: &[],
        };
        let second = sponsor
            .prepare_rotation(&b, &next, &secrets.content, selection, &[], now)
            .unwrap();
        second.upload(&b, now).unwrap();
        second.switch(&b, &operator, now).unwrap();
        assert!(matches!(
            stage.switch(&a, &operator, now),
            Err(RotationError::Http(409))
        ));
        assert!(
            a.lookup_replica_recovery(&secrets.phrase().unwrap(), now)
                .is_err()
        );
    }
}
