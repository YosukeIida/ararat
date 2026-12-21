use super::*;
use ararat_core::{
    model::{Op, ProfileName, Record},
    sync::{
        InitialRole, Publication, PublicationStep,
        crypto::{Sealed, epoch_key},
        initial::Choices,
        membership::Genesis,
        merge::LogState,
    },
};
use std::cell::{Cell, RefCell};

struct Local;

impl Transport for Local {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        use std::{io::Read, net::TcpStream, time::Duration};
        let host = loopback().strip_prefix("http://").unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let path = request.url.strip_prefix(loopback()).unwrap();
        let mut message = format!(
            "{} {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n",
            request.method.as_str()
        );
        for (name, value) in request.headers {
            message.push_str(&format!("{name}: {value}\r\n"));
        }
        message.push_str(&format!("Content-Length: {}\r\n\r\n", request.body.len()));
        stream.write_all(message.as_bytes()).unwrap();
        stream.write_all(&request.body).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let body =
            response.split_off(response.windows(4).position(|p| p == b"\r\n\r\n").unwrap() + 4);
        let header = std::str::from_utf8(&response).unwrap();
        let status = header.split_whitespace().nth(1).unwrap().parse().unwrap();
        assert!(body.len() <= request.response_limit);
        Ok(Response { status, body })
    }
}

struct Sleeping(Cell<bool>);

impl Transport for Sleeping {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if request.url.contains("/snapshot-stage/") && request.url.ends_with("/2") {
            self.0.set(true);
            return Err(StoreError::new("Asleep".into()));
        }
        Local.execute(request)
    }
}

struct Network<'a> {
    lost: RefCell<std::collections::BTreeMap<String, Digest>>,
    committed: Cell<bool>,
    attempts: Cell<usize>,
    during: RefCell<Option<Box<dyn FnOnce() + 'a>>>,
}

impl Transport for Network<'_> {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        let url = request.url.clone();
        let checkpoint = url.contains("/snapshot-stage/")
            || url.ends_with("/snapshots")
            || (url.ends_with("/snapshot-stage") && request.body.len() > 32);
        if checkpoint {
            self.attempts.set(self.attempts.get() + 1);
            if self.attempts.get() == 1 {
                return Ok(Response {
                    status: 507,
                    body: vec![],
                });
            }
        }
        let hash = digest(&request.body);
        let reply = Local.execute(request)?;
        if reply.status == 200 {
            if url.ends_with("/snapshot-stage")
                && let Some(run) = self.during.take()
            {
                run();
            }
            if checkpoint && !self.committed.get() {
                if let Some(original) = self.lost.borrow_mut().insert(url.clone(), hash) {
                    assert_eq!(hash, original);
                } else {
                    self.committed.set(url.ends_with("/snapshots"));
                    return Err(StoreError::new("Lost answer".into()));
                }
            }
        }
        Ok(reply)
    }
}

fn edit(
    epoch: &Epoch,
    state: &LogState,
    basis: Digest,
    keys: &DeviceKeys,
    now: u64,
    size: usize,
) -> Sealed {
    signed_edit(epoch, state, basis, keys, now, Operation {
        key: Key { kind: "test".into(), schema: 2, id: "page".into() },
        verb: Verb::Put,
        body: Some(format!("\"{}\"", "x".repeat(size)).into_bytes()),
    })
}

fn signed_edit(
    epoch: &Epoch,
    state: &LogState,
    basis: Digest,
    keys: &DeviceKeys,
    now: u64,
    operation: Operation,
) -> Sealed {
    let device = keys.candidate().unwrap().id;
    let prior = state.head(&device);
    let log = Log {
        base: basis,
        dependencies: state.heads(),
        clock: state.high_water().advance(None, now, device).unwrap(),
        operations: vec![operation],
    };
    epoch
        .seal(
            Header {
                group: epoch.group(),
                epoch: 1,
                device,
                coordinate: Coordinate::Log(prior.map_or(1, |h| h.dot.seq + 1)),
                previous: prior.map(|h| h.digest),
                revision: epoch.revision(),
                name: [0; 32],
                checkpoint: Some(basis),
                guard: None,
            },
            &encode(&log.value()),
            &keys.signing,
        )
        .unwrap()
}

#[test]
#[ignore]
fn checkpoint_continuity() {
    assert_eq!(std::env::var("ARARAT_SYNC_SCENARIO").unwrap(), "checkpoint");
    let seconds = Cell::new(1_796_000_000_u64);
    let tick = || {
        seconds.set(seconds.get() + 2);
        Ok(seconds.get())
    };
    let now = || seconds.get() * 1000;
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let epoch = Arc::new(genesis.epoch().unwrap());
    let group = epoch.group();
    let read = epoch_key(&genesis.secrets.content, group, 1, "relay");
    let a = &genesis.keys;
    let author = a.candidate().unwrap().id;
    let b = DeviceKeys::generate().unwrap();
    let peer = b.candidate().unwrap().id;
    let plain = Local;
    let other = SyncClient::new(&plain, loopback(), group, GENERATION, b.signing.clone())
        .unwrap()
        .with_relay_clock(&tick);
    let peer_db = reopen(&temporary("checkpoint-peer")).0;
    let net = Network {
        lost: RefCell::default(),
        committed: Cell::new(false),
        attempts: Cell::new(0),
        during: RefCell::new(None),
    };
    let client = SyncClient::new(&net, loopback(), group, GENERATION, a.signing.clone())
        .unwrap()
        .with_relay_clock(&tick);
    client
        .create(
            &genesis,
            &public_key(&OPERATOR),
            &genesis.request.sign(&OPERATOR),
            0,
        )
        .unwrap();
    let path = temporary("continuity");
    let (mut db, mut w) = reopen(&path);
    let register = vec![
        Op::Put(Record::ProfileBinding {
            directory: "Default".into(),
            profile_id: PROFILE,
        }),
        Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName {
                name: "Home".into(),
                user_renamed: true,
            },
        }),
    ];
    db.write_confirmed(register.clone()).unwrap();
    for op in register {
        w.apply(&op);
    }
    db.write_confirmed(w.create_space("owner", "Home", "home").unwrap())
        .unwrap();
    for i in 0..32 {
        db.write_confirmed(
            w.create_tab(
                "owner",
                &format!("https://example.test/{i}{}", "a".repeat(300000)),
            )
            .unwrap(),
        )
        .unwrap();
    }
    let backup = temporary("backup");
    db.sync_backup(backup.clone()).unwrap();
    let mut lease = client
        .acquire_initial(epoch.roster_tip(), seconds.get())
        .unwrap();
    let mut initial = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &read,
        relay_millis: now(),
        recovery_approval: None,
    };
    let staged = initial.fetch_initial(&client, author).unwrap();
    let choices = Choices::default();
    let preview = db
        .sync_initial_preview(&epoch, &staged, &backup, &choices)
        .unwrap();
    db.sync_begin_initial(
        epoch.clone(),
        staged,
        Publication {
            role: InitialRole::Creator,
            lease: lease.clone(),
            approval: preview.approved_content,
            choices,
            backup,
            device: author,
        },
        now(),
    )
    .unwrap();
    let mut total = 0;
    let mut resets = 0;
    let mut installed = loop {
        if lease.expires < seconds.get() + 600 {
            lease = client.renew_initial(lease.id, seconds.get()).unwrap();
        }
        initial.relay_millis = now();
        let stage = initial
            .fetch(&client, db.independent_pins().unwrap().unwrap(), true)
            .unwrap();
        let stage = db
            .maintain_checkpoint(&initial, &client, stage, Some(lease.id))
            .unwrap();
        if net.lost.borrow().len() > resets {
            drop(db);
            db = reopen(&path).0;
            seconds.set(seconds.get() + 300);
            lease = client.renew_initial(lease.id, seconds.get()).unwrap();
            resets += 1;
            continue;
        }
        lease.heads = stage.state().heads();
        lease.checkpoint = stage.checkpoint();
        match db
            .sync_initial_step(
                epoch.clone(),
                stage,
                lease.clone(),
                a.signing.clone(),
                now(),
            )
            .unwrap()
        {
            PublicationStep::Append(blob) => {
                client.append(&blob, 0).unwrap();
                if total == 0 {
                    seconds.set(seconds.get() + 1801);
                    lease = client
                        .acquire_initial(epoch.roster_tip(), seconds.get())
                        .unwrap();
                }
                total += blob.raw.len();
                if net.attempts.get() == 1 {
                    seconds.set(seconds.get() + 300);
                }
            }
            PublicationStep::Installed(w) => break *w,
            _ => panic!("publication stopped"),
        }
    };
    assert!(total > 8 * LOG_LIMIT);
    assert!(net.committed.get());
    assert!(resets > 4);
    assert_eq!(resets, net.lost.borrow().len());
    client.release_initial(lease.id, 0).unwrap();
    let operator = public_key(&OPERATOR);
    let offer = other
        .lookup_recovery(&genesis.secrets.phrase().unwrap(), 0)
        .unwrap();
    let prepared = other
        .begin_recovery(&offer, b.candidate().unwrap(), &operator, 0)
        .unwrap();
    let admission = b.admit(&AdmissionTarget::current(&prepared), None).unwrap();
    let add = Proposal::add(&prepared, &genesis.secrets, admission, None).unwrap();
    other.submit_recovery(&offer, &add, 0).unwrap();
    let roster = || {
        Epoch::verify_roster(
            &client.bootstrap(0, &operator).unwrap().revisions,
            group,
            GENERATION,
            public_key(&a.signing),
            &genesis.secrets.content,
        )
        .unwrap()
    };
    let joined = Arc::new(roster());
    let mut catchup = CatchUp {
        epoch: &joined,
        previous: None,
        read_seed: &read,
        relay_millis: now(),
        recovery_approval: None,
    };
    let mut staged = catchup.fetch_initial(&other, peer).unwrap();
    eprintln!("initial publication {total} bytes, {resets} restarts");
    let mut previous = staged.checkpoint();
    let lid = Sleeping(Cell::new(false));
    let sleeping = SyncClient::new(&lid, loopback(), group, GENERATION, b.signing.clone())
        .unwrap()
        .with_relay_clock(&tick);
    let mut state = staged.state().clone();
    let preference = Operation {
        key: Key { schema: 2, ..Key::v1("setting_theme", "workspace") },
        verb: Verb::Put,
        body: Some(br#"{"theme":"future"}"#.to_vec()),
    };
    let update = signed_edit(&joined, &state, previous, &b, now(), preference.clone());
    other.append(&update, 0).unwrap();
    apply(&mut state, &joined, &update, now());
    for _ in 0..5 {
        let sealed = edit(&joined, &state, previous, &b, now(), 900000);
        other.append(&sealed, 0).unwrap();
        apply(&mut state, &joined, &sealed, now());
    }
    catchup.relay_millis = now();
    staged = catchup.fetch_initial(&other, peer).unwrap();
    peer_db
        .maintain_checkpoint(&catchup, &sleeping, staged, None)
        .unwrap();
    assert!(lid.0.get());
    let received = catchup
        .fetch_for_publication(&client, db.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let received = db
        .maintain_checkpoint(&catchup, &client, received, None)
        .unwrap();
    assert_eq!(received.state().heads(), state.heads());
    assert_eq!(received.state().winners()[&preference.key].operation, preference);
    db.install_sync(joined.clone(), received, now()).unwrap();
    db.write_confirmed(installed.rename_space("home", "During sleep").unwrap())
        .unwrap();
    let outgoing = db
        .seal_sync(joined.clone(), a.signing.clone(), now())
        .unwrap()
        .unwrap();
    db.sync_mark_sent(outgoing.header.name).unwrap();
    client.append(&outgoing, 0).unwrap();
    db.sync_mark_acknowledged(outgoing.header.name).unwrap();
    let attempts = net.attempts.get();
    drop(db);
    db = reopen(&path).0;
    catchup.relay_millis = now();
    let retry = catchup
        .fetch_for_publication(&client, db.independent_pins().unwrap().unwrap(), true)
        .unwrap();
    db.maintain_checkpoint(&catchup, &client, retry, None)
        .unwrap();
    assert_eq!(net.attempts.get(), attempts);
    seconds.set(seconds.get() + 1801);
    catchup.relay_millis = now();
    let target = catchup
        .fetch_for_publication(&client, db.independent_pins().unwrap().unwrap(), true)
        .unwrap();
    assert_eq!(target.state().head(&author).unwrap().digest, outgoing.chain);
    let cut = db
        .maintain_checkpoint(&catchup, &client, target, None)
        .unwrap();
    assert_ne!(cut.checkpoint(), previous);
    installed = db.install_sync(joined.clone(), cut, now()).unwrap();
    catchup.relay_millis = now();
    staged = catchup.fetch_initial(&other, peer).unwrap();
    previous = staged.checkpoint();
    for (count, size) in [(512, 8), (1024, 8), (5, 900000), (5, 900000)] {
        eprintln!("tail {count} x {size}");
        let mut state = staged.state().clone();
        for _ in 0..count {
            let sealed = edit(&joined, &state, previous, &b, now(), size);
            other.append(&sealed, 0).unwrap();
            apply(&mut state, &joined, &sealed, now());
        }
        catchup.relay_millis = now();
        staged = catchup.fetch_initial(&other, peer).unwrap();
        assert!(staged.needs_checkpoint());
        if count == 1024 {
            loop {
                match client.acquire_initial(joined.roster_tip(), seconds.get()) {
                    Err(e) if e.0 == ararat_core::sync::transport::SNAPSHOT_CLEANUP => continue,
                    result => { result.unwrap(); break; },
                }
            }
            staged = peer_db
                .maintain_checkpoint(&catchup, &other, staged, None)
                .unwrap();
            assert_eq!(staged.state().heads(), state.heads());
            let pending = edit(&joined, &state, previous, &b, now(), 8);
            assert!(
                other
                    .append(&pending, 0)
                    .unwrap_err()
                    .0
                    .contains("exclusive sync lease")
            );
            seconds.set(seconds.get() + 1801);
            assert!(other.append(&pending, 0).unwrap_err().0.contains("1,024"));
            catchup.relay_millis = now();
        }
        if count == 512 {
            let sender = &other;
            let competitor = &peer_db;
            let writer = &b;
            let scope = joined.clone();
            let seed = &read;
            let basis = previous;
            net.during.replace(Some(Box::new(move || {
                let view = CatchUp {
                    epoch: &scope,
                    previous: None,
                    read_seed: seed,
                    relay_millis: now(),
                    recovery_approval: None,
                };
                let lost = competitor.maintain_checkpoint(&view, sender, staged, None);
                assert_eq!(lost.unwrap().state().heads(), state.heads());
                let race = edit(&scope, &state, basis, writer, now(), 8);
                sender.append(&race, 0).unwrap();
            })));
            let target = catchup
                .fetch(&client, db.independent_pins().unwrap().unwrap(), false)
                .unwrap();
            staged = db
                .maintain_checkpoint(&catchup, &client, target, None)
                .unwrap();
            db.install_sync(joined.clone(), staged, now()).unwrap();
            db.write_confirmed(installed.rename_space("home", "While away").unwrap())
                .unwrap();
            let pending = db
                .seal_sync(joined.clone(), a.signing.clone(), now())
                .unwrap()
                .unwrap();
            db.sync_mark_sent(pending.header.name).unwrap();
            seconds.set(seconds.get() + 21 * 86400);
            catchup.relay_millis = now();
            staged = catchup.fetch_initial(&other, peer).unwrap();
        } else {
            staged = peer_db
                .maintain_checkpoint(&catchup, &other, staged, None)
                .unwrap();
        }
        assert_ne!(previous, staged.checkpoint());
        previous = staged.checkpoint();
    }
    let replacement = DeviceKeys::generate().unwrap();
    let replace = Proposal::replace(
        &joined,
        &genesis.secrets,
        &b,
        &replacement,
        staged.state().head(&peer),
    )
    .unwrap();
    other.submit_membership(&replace, 0).unwrap();
    let current = Arc::new(roster());
    let mut catchup = CatchUp {
        epoch: &current,
        previous: None,
        read_seed: &read,
        relay_millis: now(),
        recovery_approval: None,
    };
    let heads = staged.state().heads();
    eprintln!("replaying after replacement");
    let replay = catchup.verified_prefix(&client, &heads, false).unwrap();
    assert_eq!(replay.state.winners(), staged.state().winners());
    let new = SyncClient::new(
        &plain,
        loopback(),
        group,
        GENERATION,
        replacement.signing.clone(),
    )
    .unwrap()
    .with_relay_clock(&tick);
    let restored = catchup
        .fetch_reenrollment(&new, None, replacement.candidate().unwrap().id)
        .unwrap();
    assert_eq!(restored.state().heads(), heads);
    let staged = catchup
        .fetch_for_publication(&client, db.independent_pins().unwrap().unwrap(), true)
        .unwrap();
    let staged = db
        .maintain_checkpoint(&catchup, &client, staged, None)
        .unwrap();
    let w = db.install_sync(current.clone(), staged, now()).unwrap();
    assert!(w.spaces.iter().any(|s| s.title == "While away"));
    let sealed = db
        .seal_sync(current.clone(), a.signing.clone(), now())
        .unwrap()
        .unwrap();
    client.append(&sealed, 0).unwrap();
    catchup.relay_millis = now();
    let final_state = catchup
        .fetch_initial(&new, replacement.candidate().unwrap().id)
        .unwrap();
    assert_eq!(
        final_state.state().head(&author).unwrap().digest,
        sealed.chain
    );

    let recoverer = DeviceKeys::generate().unwrap();
    let rescue = SyncClient::new(&plain, loopback(), group, GENERATION, recoverer.signing.clone())
        .unwrap()
        .with_relay_clock(&tick);
    let phrase = genesis.secrets.phrase().unwrap();
    let offer = rescue.lookup_recovery(&phrase, 0).unwrap();
    let candidate = recoverer.candidate().unwrap();
    let prepared = rescue
        .begin_recovery(&offer, candidate, &operator, 0)
        .unwrap();
    let snapshot_id = [90; 16];
    let frozen = rescue
        .acquire_recovery_rotation(&offer, snapshot_id, 0)
        .unwrap();
    let frozen_cut = catchup
        .fetch_reenrollment(&rescue, None, candidate.id)
        .unwrap();
    assert!(frozen_cut.matches_lease(&frozen));
    let rotation = Proposal::recover_rotate(RecoveryRotation {
        epoch: &prepared,
        secrets: &offer.secrets,
        candidate: &recoverer,
        selection: RecoverySelection {
            lost: &[author],
            keep: &[],
        },
        lease: frozen.id,
        snapshot_id,
        cut: frozen_cut.state(),
        frozen: &frozen.heads,
        floor: None,
    })
    .unwrap();
    let auth = offer.authorization();
    let next = rotation.rotation.as_ref().unwrap();
    for (i, chunk) in next.snapshot.chunks.iter().enumerate() {
        loop {
            match rescue.put_rotation_chunk(frozen.id, i, chunk.clone(), Some(&auth), 0) {
                Err(e) if e.0 == ararat_core::sync::transport::SNAPSHOT_CLEANUP => continue,
                result => {
                    result.unwrap();
                    break;
                }
            }
        }
    }
    rescue
        .commit_rotation(
            encode(&rotation.value()),
            digest(&rotation.roster),
            prepared.revision() + 1,
            Some(&auth),
            0,
        )
        .unwrap();
    let bootstrap = rescue.bootstrap(0, &operator).unwrap();
    assert_eq!(bootstrap.epoch, 2);
    let recovered = Epoch::verify_roster(
        &bootstrap.revisions,
        group,
        GENERATION,
        public_key(&a.signing),
        &next.secrets.content,
    )
    .unwrap();
    let read = epoch_key(&next.secrets.content, group, 2, "relay");
    let result = CatchUp {
        epoch: &recovered,
        previous: None,
        read_seed: &read,
        relay_millis: now(),
        recovery_approval: None,
    }
    .fetch_initial(&rescue, candidate.id)
    .unwrap();
    assert_eq!(result.state().winners(), final_state.state().winners());
}

#[test]
#[ignore]
fn checkpoint_continuity_recovers_lost_lease_after_restart() {
    struct Lost(RefCell<Vec<Vec<u8>>>);
    impl Transport for Lost {
        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            let response = Local.execute(request)?;
            assert_eq!(response.status, 200);
            self.0.borrow_mut().push(response.body);
            Err(StoreError::network())
        }
    }
    let genesis = Genesis::generate(loopback().into(), GENERATION).unwrap();
    let epoch = genesis.epoch().unwrap();
    let make = |transport| {
        SyncClient::new(
            transport,
            loopback(),
            epoch.group(),
            GENERATION,
            genesis.keys.signing.clone(),
        )
        .unwrap()
    };
    let lost = Lost(RefCell::default());
    let time = 1_796_000_000;
    make(&Local)
        .create(
            &genesis,
            &public_key(&OPERATOR),
            &genesis.request.sign(&OPERATOR),
            time,
        )
        .unwrap();
    assert!(
        make(&lost)
            .acquire_initial(epoch.roster_tip(), time)
            .is_err()
    );
    let replies = lost.0.borrow();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0], replies[1]);
    let lease = make(&Local)
        .acquire_initial(epoch.roster_tip(), time + 30)
        .unwrap();
    assert_eq!(lease.expires, time + 1800);
    assert_eq!(
        decode(&replies[0], 1024).unwrap().as_array().unwrap()[0],
        bytes(lease.id)
    );
    for elapsed in [300, 600] {
        assert_eq!(
            make(&Local).acquire_initial(epoch.roster_tip(), time + elapsed).unwrap(),
            lease
        );
    }
    let busy = make(&Local).acquire_initial(epoch.roster_tip(), time + 601).unwrap_err();
    assert!(busy.0.contains("exclusive sync lease"));
    let resumed = make(&Local).renew_initial(lease.id, time + 602).unwrap();
    assert_eq!(resumed.id, lease.id);
    assert_eq!(resumed.expires, time + 2402);
    make(&Local).release_initial(lease.id, time + 603).unwrap();
}
