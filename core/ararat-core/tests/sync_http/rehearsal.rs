use super::*;
use std::time::{Duration, Instant};

pub(super) fn exercise<'db>(
    relay: &Relay,
    mac: &mut Replica<'db>,
    peer: &mut Replica<'db>,
    a: &SyncClient<'_>,
    b: &SyncClient<'_>,
    g: &Genesis,
    epoch: &Epoch,
    removed: Device,
) {
    let content = &g.secrets.content;
    let read = ararat_core::sync::crypto::epoch_key(content, epoch.group(), 1, "relay");
    let sync = |writer: &mut Replica<'_>, client: &SyncClient<'_>, id: &str| {
        let before = relay.request_errors.get();
        for attempt in 1..=4 {
            let previous = relay.request_errors.get();
            let result = client.time().and_then(|now|
                writer.sync(client, content, &read, now, 128, &Workspace::default()));
            if relay.request_errors.get() == previous {
                assert_eq!(result.unwrap(), Progress::Current);
                assert_eq!(writer.pending(), 0);
                if previous != before {
                    eprintln!("step={id} attempts={attempt} outcome=recovered");
                }
                return;
            }
            assert!(attempt < 4, "step={id} outcome=unrecovered");
            std::thread::sleep(Duration::from_secs(2));
        }
    };
    let short = std::env::var("REHEARSAL_SHORT").is_ok();
    let rounds = if short { 2 } else { 120 };
    let revision = |mac: &mut Replica<'_>| mac.pairing_pin(a, epoch, content).unwrap().0.revision;
    let before = revision(mac);
    let start = Instant::now();
    for i in 0..rounds {
        let scheduled = start + Duration::from_secs(i * 15);
        std::thread::sleep(scheduled.saturating_duration_since(Instant::now()));
        for (name, writer, client) in [("a", &mut *mac, a), ("b", &mut *peer, b)] {
            let id = format!("{name}-{i}");
            writer.queue(vec![edit(&id)], vec![]).unwrap();
            sync(writer, client, &id);
            assert!(writer.state().frontiers().contains_key(&edit(&id).key));
            eprintln!("commit={id} elapsed_ms={}", start.elapsed().as_millis());
        }
    }
    std::thread::sleep(
        (start + Duration::from_secs(rounds * 15)).saturating_duration_since(Instant::now()),
    );
    sync(mac, a, "convergence");
    assert_eq!(mac.state(), peer.state());
    assert_eq!(mac.state().frontiers().len(), (2 * rounds) as usize);
    assert_eq!(revision(mac), before + 2 * rounds);
    eprintln!(
        "converged commits={} request_errors={}",
        rounds * 2,
        relay.request_errors.get()
    );

    if short {
        std::thread::sleep(Duration::from_secs(31));
    }
    let operator = public_key(&OPERATOR);
    mac.prepare_rotation(
        a,
        epoch,
        content,
        RecoverySelection {
            lost: &[removed],
            keep: &[],
        },
        &[removed],
    )
    .unwrap();
    for _ in 0..32 {
        let now = a.time().unwrap();
        match mac
            .advance_rotation(a, &g.keys, epoch, content, &operator, now, false)
            .unwrap()
        {
            RotationStep::Staged(_) | RotationStep::Pending | RotationStep::Ready => continue,
            RotationStep::Committed(secrets) => {
                let old = g.secrets.phrase().unwrap();
                assert!(
                    matches!(a.lookup_replica_recovery(&old, now), Err(e) if e.0 == "Relay returned HTTP 401")
                );
                let bootstrap = a.replica_bootstrap(now, &operator).unwrap();
                let offer = a
                    .lookup_replica_recovery(&secrets.phrase().unwrap(), now)
                    .unwrap();
                let current = offer
                    .verify_roster(epoch.generation(), &bootstrap.revisions)
                    .unwrap();
                assert_eq!(current.epoch(), 2);
                assert_eq!(current.roster().active_devices().len(), 1);
                assert!(offer.secrets.content == secrets.content);
                let key = ararat_core::sync::crypto::epoch_key(
                    &offer.secrets.content,
                    epoch.group(),
                    2,
                    "relay",
                );
                assert_eq!(
                    a.state_request(2, &key, now, "ack", encode(&Value::Null))
                        .unwrap()
                        .status,
                    200
                );
                assert_eq!(
                    b.state_request(2, &key, now, "ack", encode(&Value::Null))
                        .unwrap()
                        .status,
                    403
                );
                let Some(RotationStatus::Committed(hash)) = mac.rotation_status(&g.keys).unwrap() else {
                    panic!("rotation was not committed")
                };
                eprintln!("rotation, removal and phrase recovery verified");
                let body = decode(&relay.rotation.borrow().last().unwrap().1, LOG_LIMIT).unwrap();
                pair_after_collection(relay, a, g, &current, &secrets, mac, &body, a.time().unwrap());
                mac.rotation_phrase_seen(hash).unwrap();
                return;
            }
            _ => panic!("unexpected rotation state"),
        }
    }
    panic!("rotation did not finish");
}

pub(super) fn recover(
    relay: &Relay, epoch: &Epoch, secrets: &EpochSecrets, expected: &Replica<'_>,
) {
    use ararat_core::sync::initial::Choices;
    let operator = public_key(&OPERATOR);
    let phrase = secrets.phrase().unwrap();
    std::thread::sleep(Duration::from_secs(61));
    let mut lost = vec![];
    for mode in ["add", "recover-rotate"] {
        let keys = DeviceKeys::generate().unwrap();
        let client = SyncClient::new(relay, rehearsal_origin(), epoch.group(), epoch.generation(), keys.signing.clone()).unwrap();
        let offer = client.lookup_replica_recovery(&phrase, client.time().unwrap()).unwrap();
        let mut download = JoinDownload::default();
        let current = RecoveryCandidate::read(&client, &offer, &keys, &operator, &mut download).unwrap();
        let roster = current.epoch().roster();
        let reviewed = if lost.is_empty() { vec![] } else {
            roster.removal_candidates(&lost, keys.candidate().unwrap().id).unwrap()
        };
        assert_eq!(reviewed, lost);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recovery");
        let backup = dir.path().join("before");
        let pins = Arc::new(MemoryPins::default());
        let store = Store::open_pinned(&path, None, pins.clone()).unwrap().0;
        store.sync_backup(backup.clone()).unwrap();
        let choices = Choices::default();
        let preview = current.preview(&backup, &choices).unwrap();
        assert!(preview.ready());
        let plan = current.plan(&offer, &keys, RecoverySelection { lost: &lost, keep: &[] }, &reviewed, preview.approved_content).unwrap();
        current.stage(&plan, &store, &keys, &offer, &backup, &choices).unwrap();
        let mut steps = 0;
        let done = loop {
            steps += 1;
            assert!(steps <= 64, "recovery did not finish");
            match plan.advance(&store, &client, &keys, &operator, &backup).unwrap() {
                RecoveryStep::Pending => continue,
                RecoveryStep::Review => panic!("unexpected recovery review"),
                RecoveryStep::Joined(done) => break done,
            }
        };
        let active = done.epoch.roster().active_devices();
        let added = keys.candidate().unwrap().id;
        assert_eq!(active.len(), 3);
        assert!(active.iter().any(|(id, _)| *id == added));
        assert!(active.iter().all(|(id, _)| !lost.contains(id)));
        let number = done.epoch.epoch();
        assert_eq!(number, if lost.is_empty() { 2 } else { 3 });
        done.install(&store, &client, &mut download, &backup, &choices, preview.approved_content).unwrap();
        plan.finish(&store, &keys).unwrap();
        assert!(pins.read().unwrap().is_some());
        let read = ararat_core::sync::crypto::epoch_key(&done.secrets.content, epoch.group(), number, "relay");
        let local = store.replica_local().unwrap();
        store.with_replica(|r| {
            assert_eq!(r.sync(&client, &done.secrets.content, &read, client.time()?, 128, &local)?, Progress::Current);
            assert_eq!(r.pending(), 0);
            assert_eq!(r.state().frontiers(), expected.state().frontiers());
            Ok(())
        }).unwrap();
        eprintln!("recovery={mode} epoch={number} members=3 first_sync=ok");
        lost.push(added);
    }
}
