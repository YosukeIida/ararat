use super::*;
use ararat_core::sync::{initial::Choices, membership::RecoveryOffer};

#[test]
fn recovery_five_minutes_before_midnight_is_not_a_checkpoint() {
    let relay = RotationReply(507, array([uint(507), uint(300)]));
    let client = rotation_client(&relay);
    let raw = array([
        bytes(GROUP),
        uint(1),
        bytes([9; 32]),
        bytes(capsule(CAPSULE, &RECOVERY, &CONTENT, GROUP, device(&B))),
        uint(1),
    ]);
    let offer = RecoveryOffer::open(Zeroizing::new(RECOVERY), &encode(&raw)).unwrap();
    let keys = DeviceKeys {
        signing: Zeroizing::new(A),
        sealing: Zeroizing::new(B),
    };
    let error = client
        .begin_replica_recovery(&offer, keys.candidate().unwrap(), &OPERATOR, 86100)
        .err()
        .unwrap();
    assert_eq!(error, StoreError::http_retry(507, Some(300)));
}

#[test]
#[ignore]
fn phrase_without_other_macs() {
    let (relay, genesis) = create_group();
    let group = genesis.epoch().unwrap().group();
    let operator = public_key(&OPERATOR);
    let keys = DeviceKeys::generate().unwrap();
    let client =
        SyncClient::new(&relay, loopback(), group, GENERATION, keys.signing.clone()).unwrap();
    let offer = client
        .lookup_replica_recovery(&genesis.secrets.phrase().unwrap(), NOW)
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let pins = Arc::new(MemoryPins::default());
    let (store, _) = Store::open_pinned(&dir.path().join("store"), None, pins.clone()).unwrap();
    let backup = dir.path().join("backup");
    store.sync_backup(backup.clone()).unwrap();
    let mut download = JoinDownload::default();
    let read = |d: &mut JoinDownload| RecoveryCandidate::read(&client, &offer, &keys, &operator, d);
    relay.trip.set(Some(("page", "429")));
    assert_eq!(read(&mut download).err().unwrap(), StoreError::http(429));
    let current = read(&mut download).unwrap();
    assert_eq!(current.epoch().roster_tip(), offer.tip);
    current.preview(&backup, &Choices::default()).unwrap();
    assert!(pins.read().unwrap().is_none());
    relay.relay_time.set(NOW + 601);
    client.time().unwrap();
    assert_eq!(
        client
            .replica_bootstrap(NOW + 601, &operator)
            .err()
            .unwrap(),
        StoreError::http(401)
    );
    read(&mut download).unwrap();
    assert!(pins.read().unwrap().is_none());
}

#[test]
#[ignore]
fn lost_add_and_install() {
    recover(false)
}

#[test]
#[ignore]
fn lost_recovery_switch_and_install() {
    recover(true)
}

fn recover(rotate: bool) {
    let (relay, genesis) = create_group();
    let group = genesis.epoch().unwrap().group();
    let operator = public_key(&OPERATOR);
    let keys = DeviceKeys::generate().unwrap();
    let client =
        SyncClient::new(&relay, loopback(), group, GENERATION, keys.signing.clone()).unwrap();
    let old = genesis.secrets.phrase().unwrap();
    let offer = client.lookup_replica_recovery(&old, NOW).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let pins = Arc::new(Crash::default());
    let reopen = || Store::open_pinned(&path, None, pins.clone()).unwrap().0;
    let store = reopen();
    let backup = dir.path().join("backup");
    store.sync_backup(backup.clone()).unwrap();
    let choices = Choices::default();
    let mut download = JoinDownload::default();
    let read = || {
        RecoveryCandidate::read(
            &client,
            &offer,
            &keys,
            &operator,
            &mut JoinDownload::default(),
        )
        .unwrap()
    };
    let current = read();
    let preview = current.preview(&backup, &choices).unwrap();
    let lost = if rotate {
        vec![genesis.keys.candidate().unwrap().id]
    } else {
        vec![]
    };
    let plan = |approval| {
        current
            .plan(
                &offer,
                &keys,
                RecoverySelection {
                    lost: &lost,
                    keep: &[],
                },
                &lost,
                approval,
            )
            .unwrap()
    };
    let err = read()
        .stage(&plan([0; 32]), &store, &keys, &offer, &backup, &choices)
        .unwrap_err();
    assert_eq!(err, StoreError::join_changed());
    let plan = plan(preview.approved_content);
    let saved = serde_json::to_vec(&plan).unwrap();
    assert!(matches!(
        plan.advance(&store, &client, &keys, &operator, &backup)
            .unwrap(),
        RecoveryStep::Review
    ));
    if rotate {
        relay.trip.set(Some(("freeze", "lose")));
        assert_eq!(
            read()
                .stage(&plan, &store, &keys, &offer, &backup, &choices)
                .unwrap_err()
                .0,
            "reply lost"
        );
        assert!(matches!(
            plan.advance(&store, &client, &keys, &operator, &backup)
                .unwrap(),
            RecoveryStep::Review
        ));
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TRIGGER interrupt BEFORE INSERT ON sync_rotation WHEN NEW.slot=0 BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
        assert!(
            read()
                .stage(&plan, &store, &keys, &offer, &backup, &choices)
                .unwrap_err()
                .0
                .contains("interrupted")
        );
        db.execute_batch("DROP TRIGGER interrupt").unwrap();
        assert!(matches!(
            plan.advance(&store, &client, &keys, &operator, &backup)
                .unwrap(),
            RecoveryStep::Review
        ));
    }
    current
        .stage(&plan, &store, &keys, &offer, &backup, &choices)
        .unwrap();
    drop(store);
    let advance = || {
        let plan: RecoveryPlan = serde_json::from_slice(&saved).unwrap();
        plan.advance(&reopen(), &client, &keys, &operator, &backup)
    };
    if rotate {
        relay.trip.set(Some(("upload", "lose")));
        assert!(advance().is_err());
    }
    let action = if rotate { "switch" } else { "devices" };
    relay.trip.set(Some((action, "daily")));
    for _ in 0..16 {
        match advance() {
            Ok(RecoveryStep::Pending) => continue,
            Err(e) => {
                assert_eq!(e, StoreError::http_retry(507, Some(300)));
                break;
            }
            _ => panic!("daily limit must stop submission"),
        }
    }
    assert!(relay.trip.get().is_none());
    assert!(plan.can_cancel(&reopen(), &keys));
    relay.trip.set(Some((action, "429")));
    assert_eq!(advance().err().unwrap(), StoreError::http(429));
    assert!(plan.can_cancel(&reopen(), &keys));
    relay.trip.set(Some((action, "lose")));
    for _ in 0..16 {
        match advance() {
            Ok(RecoveryStep::Pending) => continue,
            Err(e) if e.0 == "reply lost" => break,
            Err(e) => panic!("{e:?}"),
            _ => panic!("expected a lost receipt"),
        }
    }
    assert!(relay.trip.get().is_none());
    relay.trip.set(Some(("bootstrap?after=0", "401_twice")));
    let message = advance().err().unwrap().0;
    assert!(message.starts_with(if rotate {
        "Ararat couldn’t confirm whether this Mac joined."
    } else {
        "Ararat can’t verify the old sync group."
    }), "{message}");
    assert!(!plan.can_cancel(&reopen(), &keys));
    let joined = || match advance().unwrap() {
        RecoveryStep::Joined(done) => done,
        _ => panic!("missing confirmed admission"),
    };
    let done = joined();
    assert_eq!(done.epoch.revision(), 2);
    assert_eq!(done.epoch.epoch(), if rotate { 2 } else { 1 });
    assert_eq!(
        done.epoch.roster().active_devices().len(),
        if rotate { 1 } else { 2 }
    );
    assert_eq!(client.lookup_replica_recovery(&old, NOW).is_err(), rotate);
    assert_eq!(joined().epoch.roster_tip(), done.epoch.roster_tip());
    assert_eq!(
        relay
            .rotation
            .borrow()
            .iter()
            .filter(|r| r.0 == "switch")
            .count(),
        3 * usize::from(rotate)
    );
    assert_eq!(
        done.install(
            &reopen(),
            &client,
            &mut download,
            &backup,
            &choices,
            [0; 32]
        )
        .unwrap_err(),
        StoreError::join_changed()
    );
    assert!(pins.read().unwrap().is_none());
    pins.before.store(rotate, Ordering::SeqCst);
    pins.pins.fail_after_write.store(!rotate, Ordering::SeqCst);
    let error = done
        .install(
            &reopen(),
            &client,
            &mut download,
            &backup,
            &choices,
            preview.approved_content,
        )
        .unwrap_err();
    assert!(
        error.0.contains("Keychain") || error.0.contains("independent pins"),
        "{error:?}"
    );
    let store = reopen();
    plan.finish(&store, &keys).unwrap();
    plan.finish(&store, &keys).unwrap();
    let status = store.with_replica(|r| r.rotation_status(&keys)).unwrap();
    if rotate {
        assert!(matches!(status, Some(RotationStatus::Unseen(_))));
    } else {
        assert_eq!(status, None);
    }
    assert!(pins.read().unwrap().is_some());
    assert_eq!(
        store
            .with_replica(|r| r.devices(done.epoch.epoch()))
            .unwrap()
            .len(),
        if rotate { 1 } else { 2 }
    );
    assert_eq!(
        client
            .replica_bootstrap(NOW, &operator)
            .unwrap()
            .revisions
            .len(),
        2
    );
}

fn create_group() -> (Relay, Genesis) {
    let relay = Relay::default();
    relay.relay_time.set(NOW);
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let group = genesis.epoch().unwrap().group();
    let operator = public_key(&OPERATOR);
    SyncClient::new(
        &relay,
        loopback(),
        group,
        GENERATION,
        genesis.keys.signing.clone(),
    )
    .unwrap()
    .create_replica(&genesis, &operator, &genesis.request.sign(&OPERATOR), NOW)
    .unwrap();
    (relay, genesis)
}

#[test]
#[ignore]
fn full_roster_requires_removal() {
    let (relay, genesis) = create_group();
    let group = genesis.epoch().unwrap().group();
    let operator = public_key(&OPERATOR);
    let phrase = genesis.secrets.phrase().unwrap();
    let choices = Choices::default();
    let owner = genesis.keys.candidate().unwrap().id;
    for count in 1..=8 {
        relay.relay_time.set(NOW + 61 * count);
        let keys = DeviceKeys::generate().unwrap();
        let client =
            SyncClient::new(&relay, loopback(), group, GENERATION, keys.signing.clone()).unwrap();
        let offer = client
            .lookup_replica_recovery(&phrase, client.time().unwrap())
            .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (store, _) =
            Store::open_pinned(&dir.path().join("db"), None, Arc::new(Crash::default())).unwrap();
        let backup = dir.path().join("backup");
        store.sync_backup(backup.clone()).unwrap();
        let candidate = RecoveryCandidate::read(
            &client,
            &offer,
            &keys,
            &operator,
            &mut JoinDownload::default(),
        )
        .unwrap();
        let approval = candidate
            .preview(&backup, &choices)
            .unwrap()
            .approved_content;
        let add = candidate.plan(
            &offer,
            &keys,
            RecoverySelection {
                lost: &[],
                keep: &[],
            },
            &[],
            approval,
        );
        let plan = if count == 8 {
            assert!(add.is_err());
            let reviewed = candidate
                .epoch()
                .roster()
                .removal_candidates(&[owner], keys.candidate().unwrap().id)
                .unwrap();
            let keep: Vec<_> = reviewed.iter().copied().filter(|id| *id != owner).collect();
            assert!(
                candidate
                    .plan(
                        &offer,
                        &keys,
                        RecoverySelection {
                            lost: &[owner],
                            keep: &keep
                        },
                        &[],
                        approval
                    )
                    .is_err()
            );
            candidate
                .plan(
                    &offer,
                    &keys,
                    RecoverySelection {
                        lost: &[owner],
                        keep: &keep,
                    },
                    &reviewed,
                    approval,
                )
                .unwrap()
        } else {
            add.unwrap()
        };
        candidate
            .stage(&plan, &store, &keys, &offer, &backup, &choices)
            .unwrap();
        let mut done = None;
        for _ in 0..12 {
            match plan
                .advance(&store, &client, &keys, &operator, &backup)
                .unwrap()
            {
                RecoveryStep::Pending => (),
                RecoveryStep::Review => panic!("unexpected review at {count}"),
                RecoveryStep::Joined(joined) => {
                    done = Some(joined);
                    break;
                }
            }
        }
        let done = done.unwrap();
        assert_eq!(done.epoch.revision(), count + 1);
        assert_eq!(
            done.epoch.roster().active_devices().len(),
            (count as usize + 1).min(8)
        );
        assert_eq!(
            done.epoch
                .roster()
                .active_devices()
                .iter()
                .any(|(id, _)| *id == owner),
            count != 8
        );
    }
}

#[test]
#[ignore]
fn changed_merge_or_roster_requires_review() {
    let (relay, genesis) = create_group();
    let group = genesis.epoch().unwrap().group();
    let operator = public_key(&OPERATOR);
    let phrase = genesis.secrets.phrase().unwrap();
    let keys = DeviceKeys::generate().unwrap();
    let client =
        SyncClient::new(&relay, loopback(), group, GENERATION, keys.signing.clone()).unwrap();
    let pins = Arc::new(MemoryPins::default());
    let dir = tempfile::tempdir().unwrap();
    let (store, local) = Store::open_pinned(&dir.path().join("store"), None, pins.clone()).unwrap();
    let choices = Choices::default();
    let stage =
        |client: &SyncClient<'_>, keys: &DeviceKeys, store: &Store, backup: &std::path::Path| {
            store.sync_backup(backup.to_owned()).unwrap();
            let offer = client
                .lookup_replica_recovery(&phrase, client.time().unwrap())
                .unwrap();
            let current = RecoveryCandidate::read(
                client,
                &offer,
                keys,
                &operator,
                &mut JoinDownload::default(),
            )
            .unwrap();
            let approval = current.preview(backup, &choices).unwrap().approved_content;
            let plan = current
                .plan(
                    &offer,
                    keys,
                    RecoverySelection {
                        lost: &[],
                        keep: &[],
                    },
                    &[],
                    approval,
                )
                .unwrap();
            current
                .stage(&plan, store, keys, &offer, backup, &choices)
                .unwrap();
            plan
        };
    let backup = dir.path().join("first");
    let plan = stage(&client, &keys, &store, &backup);
    store
        .write_confirmed(vec![local.bind_profile("Default", PROFILE).unwrap()])
        .unwrap();
    assert!(matches!(
        plan.advance(&store, &client, &keys, &operator, &backup)
            .unwrap(),
        RecoveryStep::Review
    ));
    let backup = dir.path().join("second");
    let plan = stage(&client, &keys, &store, &backup);
    let other = DeviceKeys::generate().unwrap();
    let peer =
        SyncClient::new(&relay, loopback(), group, GENERATION, other.signing.clone()).unwrap();
    let (other_store, _) = Store::open_pinned(
        &dir.path().join("peer"),
        None,
        Arc::new(MemoryPins::default()),
    )
    .unwrap();
    let path = dir.path().join("peer-backup");
    let admitted = stage(&peer, &other, &other_store, &path);
    assert!(matches!(
        admitted
            .advance(&other_store, &peer, &other, &operator, &path)
            .unwrap(),
        RecoveryStep::Pending
    ));
    assert!(matches!(
        plan.advance(&store, &client, &keys, &operator, &backup),
        Err(StoreError(message, _)) if message == "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."
    ));
    assert!(!plan.can_cancel(&store, &keys));
    assert!(matches!(
        plan.advance(&store, &client, &keys, &operator, &backup)
            .unwrap(),
        RecoveryStep::Review
    ));
    assert!(pins.read().unwrap().is_none());
    assert_eq!(
        peer.replica_bootstrap(NOW, &operator)
            .unwrap()
            .revisions
            .len(),
        2
    );
}
