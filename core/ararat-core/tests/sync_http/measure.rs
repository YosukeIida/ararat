use super::*;
use ararat_core::sync::{
    crypto::item::{ItemHeader, ItemKeys, hash_value},
    snapshot::state::{Batch, Manifest, Slot, Tree, request_digest, state_root},
};
use std::{
    collections::BTreeMap,
    env, thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn random<const N: usize>() -> [u8; N] {
    let mut raw = [0; N];
    getrandom::fill(&mut raw).unwrap();
    raw
}
fn number(value: &Value) -> u64 {
    value.as_integer().unwrap().try_into().unwrap()
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

const LOOPBACK_MEASURE: &str = "http://127.0.0.1:18760";

struct Run {
    origin: String,
    id: String,
    scope: Value,
    read: Digest,
}

impl Run {
    fn call(&self, path: &str, body: &Value) -> Value {
        let result = http_at(
            LOOPBACK_MEASURE,
            path,
            if path == "/v1/time" { "GET" } else { "POST" },
            &[("X-Measure-Run", self.id.clone())],
            &encode(body),
        );
        decode(&successful(result), LOG_LIMIT).unwrap()
    }

    fn post(&self, seed: &Digest, action: &str, value: Value) -> (u16, Value) {
        let target = format!("/v2/groups/{}/epochs/1/{action}", base64url(&GROUP));
        let body = encode(&value);
        let nonce = random::<16>();
        let timestamp = now();
        let author = device(seed);
        let proof = |key, role| {
            base64url(&sign(
                key,
                &array([
                    text("ararat-sync/v2/request"),
                    text(role),
                    text("POST"),
                    text(&self.origin),
                    text(&target),
                    bytes(author),
                    uint(1),
                    uint(timestamp),
                    bytes(nonce),
                    bytes(digest(&body)),
                ]),
            ))
        };
        let headers = [
            ("X-Measure-Run", self.id.clone()),
            ("Ararat-Auth-Device", base64url(&author)),
            ("Ararat-Auth-Time", timestamp.to_string()),
            ("Ararat-Auth-Nonce", base64url(&nonce)),
            ("Ararat-Auth-Device-Proof", proof(seed, "device")),
            ("Ararat-Auth-Epoch-Proof", proof(&self.read, "epoch-read")),
        ];
        let (status, raw) = http_at(LOOPBACK_MEASURE, &target, "POST", &headers, &body);
        assert!(
            status == 200 || (matches!(action, "slot" | "commit") && status == 409),
            "{action} HTTP {status}"
        );
        (status, decode(&raw, LOG_LIMIT * 2).unwrap())
    }
}

struct State {
    tree: Tree,
    items: BTreeMap<Digest, Value>,
    proofs: Vec<Vec<u8>>,
    head: Value,
    commit_retries: usize,
}

impl State {
    fn commit(&mut self, run: &Run, seed: &Digest, slot: &Slot, reserved: Value) {
        let [ticket, parent, floor] = tuple(&reserved);
        assert_eq!(parent, &self.head);
        let revision = self.proofs.len() as u64 + 2;
        let author = slot.author;
        let keys = ItemKeys::new(&run.read, GROUP, 1);
        let mut entries = BTreeMap::new();
        let n = revision - 2;
        for j in 0..if n % 10 == 9 { 1 } else { 2 } {
            let size = 2 + n * 198 / 1919;
            let name = (size - 1 - j).to_string();
            entries.insert(keys.name("tab", &name), name);
        }
        let mut reads = Vec::new();
        let mut writes = Vec::new();
        let mut rows = Vec::new();
        for (id, name) in entries {
            let header = ItemHeader {
                author,
                operation: slot.operation,
                id,
                generation: [1; 16],
                version: slot.operation,
                deleted: false,
            };
            let row = keys
                .seal(
                    seed,
                    &header,
                    &array([text("tab"), text(&name), uint(revision)]),
                )
                .unwrap();
            let desc = header.descriptor(&row);
            self.tree.set(id, Some(&desc)).unwrap();
            let old = self.items.insert(id, desc.clone()).unwrap_or(Value::Null);
            reads.push(array([bytes(id), old, Value::Null]));
            writes.push(array([bytes(id), desc]));
            rows.push(row);
        }
        let positions = tuple::<7>(&tuple::<2>(parent)[0])[2]
            .as_array()
            .unwrap()
            .clone();
        let mut batch = Batch {
            ticket: ticket.clone(),
            clock: Clock {
                millis: now() * 1000,
                counter: 0,
                device: author,
            },
            floor: number(floor),
            dependencies: array(positions.clone()),
            reads: array(reads),
            writes: array(writes),
        };
        loop {
            let mut positions = positions.clone();
            let signed = batch.sign(seed).unwrap();
            let transition = hash_value("batch", &signed);
            positions.retain(|p| tuple::<4>(p)[0] != bytes(author));
            positions.push(array([
                bytes(author),
                bytes(slot.incarnation),
                uint(slot.sequence),
                bytes(transition),
            ]));
            positions.sort_by_key(|p| encode(&tuple::<4>(p)[0]));
            let manifest = Manifest {
                scope: run.scope.clone(),
                revision,
                positions: array(positions),
                root: state_root(self.tree.root(), [0; 32], &[]),
                transition,
                parent: Some(hash_value("manifest", parent)),
                signer: author,
            };
            let proof = manifest.proof(seed, &batch, signed).unwrap();
            let body = array([proof.clone(), array(rows.clone())]);
            let expected = request_digest(&encode(&body)).unwrap();
            let (status, response) = run.post(seed, "commit", body);
            if status == 409 {
                assert_eq!(response, array([uint(409), Value::Null]));
                let (status, refreshed) = run.post(seed, "slot", slot.sign(seed).unwrap());
                assert_eq!(status, 200);
                let [reserved, head, current] = tuple(&refreshed);
                assert_eq!(reserved, ticket);
                assert_eq!(head, parent);
                assert!(
                    number(current) > batch.floor,
                    "commit HTTP 409 at unchanged floor"
                );
                eprintln!(
                    "revision {revision}: floor {} -> {}, retrying commit",
                    batch.floor,
                    number(current)
                );
                self.commit_retries += 1;
                batch.floor = number(current);
                continue;
            }
            assert_eq!(response, array([uint(revision), bytes(expected)]));
            self.head = tuple::<2>(&proof)[1].clone();
            self.proofs.push(encode(&proof));
            break;
        }
    }

    fn receive(&self, run: &Run, seed: &Digest, after: usize) -> usize {
        let mut cursor = uint(after as u64 + 1);
        let mut seen = after;
        loop {
            let page = run
                .post(
                    seed,
                    "page",
                    array([cursor.clone(), uint(128), Value::Bool(false)]),
                )
                .1;
            let [head, proofs, _, next, done, _] = tuple(&page);
            assert_eq!(head, &self.head);
            for entry in proofs.as_array().unwrap() {
                let [revision, raw] = tuple(entry);
                assert_eq!(number(revision), seen as u64 + 2);
                assert_eq!(raw, &bytes(&self.proofs[seen]));
                seen += 1;
            }
            if *done == Value::Bool(true) {
                break;
            }
            assert_ne!(next, &cursor);
            cursor = next.clone();
        }
        assert_eq!(seen, self.proofs.len());
        seen
    }

    fn ack(&self, run: &Run, seed: &Digest) {
        let ack = array([
            run.scope.clone(),
            bytes([1; 16]),
            uint(self.proofs.len() as u64 + 1),
            bytes(hash_value("manifest", &self.head)),
            uint(now()),
        ]);
        let signature = sign(seed, &array([text("ararat-sync/v2/ack"), ack.clone()]));
        let report = array([ack, bytes(signature)]);
        let reply = run.post(seed, "ack", report.clone()).1;
        assert_eq!(tuple::<3>(&tuple::<2>(&reply)[0])[0], report);
    }
}

fn check_limits(devices: usize, count: usize, speed: f64) {
    assert!(
        count <= 6400 / devices,
        "Reduce --count: at most 6400 proof deletions per UTC day."
    );
    let pages = devices * ((devices - 1) * count + count.div_ceil(10));
    assert!(
        pages <= 8000,
        "Reduce --count: {pages}/8000 page requests per UTC day."
    );
    let checks_and_acks = 2.0 * (speed / 5.0).ceil();
    let per_device = (devices + 1) as f64 * (2.0 * speed).ceil() + checks_and_acks;
    let group = devices as f64 * per_device;
    assert!(
        per_device <= 60.0 && group <= 240.0,
        "Reduce --speed: {per_device}/60 requests per minute per device, {group}/240 per group (including checks and ACKs)."
    );
}

#[test]
#[should_panic(expected = "304/240 per group")]
fn group_limit_rejects_eight_devices_at_double_speed() {
    check_limits(8, 10, 2.0);
}

#[test]
#[should_panic(expected = "64/60 requests per minute per device")]
fn checks_and_acks_push_four_devices_over_the_limit_at_sixfold_speed() {
    check_limits(4, 20, 6.0);
}

#[test]
#[should_panic(expected = "64/60 requests per minute per device")]
fn fractional_rounds_count_toward_the_minute_limit() {
    check_limits(4, 20, 5.6);
}

#[test]
#[should_panic(expected = "8012/8000 page requests")]
fn page_budget_includes_checks() {
    check_limits(4, 646, 5.5);
}

#[test]
#[should_panic(expected = "6400 proof deletions")]
fn proof_deletion_limit_rejects_excess_commits() {
    check_limits(2, 3201, 1.0);
}

#[test]
fn allowed_loads() {
    check_limits(2, 3200, 1.0);
    check_limits(4, 645, 5.5);
    check_limits(3, 20, 6.0);
    check_limits(8, 10, 1.5);
}

#[test]
#[ignore]
fn load() {
    let arg = |name| env::var(name).unwrap();
    let count: usize = arg("MEASURE_COUNT").parse().unwrap();
    let devices: usize = arg("MEASURE_DEVICES").parse().unwrap();
    let speed: f64 = arg("MEASURE_SPEED").parse().unwrap();
    assert!(count > 0 && (1..=MAX_MEMBERS).contains(&devices) && speed.is_finite() && speed > 0.);
    check_limits(devices, count, speed);
    let origin = arg("MEASURE_ORIGIN");
    assert!(origin == LOOPBACK_MEASURE || origin.starts_with("https://"));
    let mut run = Run {
        origin,
        id: hex(&random::<16>()),
        scope: Value::Null,
        read: random(),
    };
    let time = run.call("/v1/time", &Value::Null);
    run.scope = array([
        uint(2),
        tuple::<2>(&time)[1].clone(),
        bytes(GROUP),
        uint(1),
        uint(1),
        bytes([3; 32]),
    ]);
    let seeds: Vec<Digest> = (0..devices).map(|_| random()).collect();
    let head = Manifest {
        scope: run.scope.clone(),
        revision: 1,
        positions: array([]),
        root: state_root(Tree::default().root(), [0; 32], &[]),
        transition: [0; 32],
        parent: None,
        signer: device(&seeds[0]),
    }
    .sign(&seeds[0])
    .unwrap();
    let writers = array(
        seeds
            .iter()
            .map(|key| array([bytes(device(key)), bytes(public_key(key)), bytes([1; 16])])),
    );
    run.call(
        "/start",
        &array([head.clone(), bytes(public_key(&run.read)), writers]),
    );
    let mut state = State {
        head,
        commit_retries: 0,
        tree: Tree::default(),
        items: BTreeMap::new(),
        proofs: vec![],
    };
    let mut first = vec![0; devices];
    let mut retries = vec![];
    let mut slot_conflicts = 0;
    let stagger: bool = arg("MEASURE_STAGGER").parse().unwrap();
    let mut seen = vec![0; devices];
    let mut checks = 0;
    let mut peer_fetches = 0;
    let mut max_retries = vec![0; devices];
    let mut max_wait = vec![0; devices];
    let mut max_ttl = 0;
    let period = Duration::from_secs_f64(30. / speed);
    let start = Instant::now();
    for round in 1..=count {
        let base = start + period.mul_f64((round - 1) as f64);
        let mut pending: Vec<_> = (0..devices)
            .map(|i| {
                let phase = if stagger {
                    period.mul_f64(i as f64 / devices as f64)
                } else {
                    Duration::ZERO
                };
                (i, base + phase, None)
            })
            .collect();
        let mut conflicts = vec![0; devices];
        while !pending.is_empty() {
            let next = pending.iter().map(|p| p.1).min().unwrap();
            thread::sleep(next.saturating_duration_since(Instant::now()));
            let ready = Instant::now();
            let mut attempts = vec![];
            pending.retain(|&(i, at, since)| {
                if at > ready {
                    return true;
                }
                let slot = Slot {
                    scope: run.scope.clone(),
                    author: device(&seeds[i]),
                    incarnation: [1; 16],
                    sequence: round as u64,
                    operation: random::<16>(),
                    expires: now() + 30,
                };
                attempts.push((i, slot, since));
                false
            });
            let gate = std::sync::Barrier::new(attempts.len());
            let results = thread::scope(|s| {
                let handles: Vec<_> = attempts
                    .iter()
                    .map(|(i, slot, _)| {
                        s.spawn(|| {
                            let signed = slot.sign(&seeds[*i]).unwrap();
                            gate.wait();
                            let sent = Instant::now();
                            let response = run.post(&seeds[*i], "slot", signed);
                            (response, sent, Instant::now())
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap())
                    .collect::<Vec<_>>()
            });
            for ((i, slot, since), ((status, response), sent, at)) in
                attempts.into_iter().zip(results)
            {
                if status == 409 {
                    slot_conflicts += 1;
                    conflicts[i] += 1;
                    let delay = number(&tuple::<2>(&response)[1]) * 1000
                        + getrandom::u32().unwrap() as u64 % 251;
                    pending.push((
                        i,
                        at + Duration::from_millis(delay),
                        Some(since.unwrap_or((sent, at))),
                    ));
                } else {
                    let ticket = tuple::<6>(&tuple::<3>(&response)[0]);
                    max_ttl = max_ttl.max(number(&ticket[3]) - number(&ticket[2]));
                    let (initial, _) = since.unwrap_or((sent, at));
                    max_wait[i] = max_wait[i].max(at.duration_since(initial).as_millis());
                    max_retries[i] = max_retries[i].max(conflicts[i]);
                    if let Some((_, busy)) = since {
                        retries.push(at.duration_since(busy).as_millis());
                    } else if !stagger {
                        first[i] += 1;
                    }
                    state.commit(&run, &seeds[i], &slot, response);
                    seen[i] = state.proofs.len();
                    for (peer, key) in seeds.iter().enumerate() {
                        if peer != i {
                            seen[peer] = state.receive(&run, key, seen[peer]);
                            peer_fetches += 1;
                        }
                    }
                }
            }
        }
        thread::sleep(
            Duration::from_secs_f64(round as f64 * 30. / speed).saturating_sub(start.elapsed()),
        );
        if round % 10 == 0 || round == count {
            for (i, key) in seeds.iter().enumerate() {
                seen[i] = state.receive(&run, key, seen[i]);
                state.ack(&run, key);
                checks += 1;
            }
        }
    }
    let result = run.call("/finish", &Value::Null);
    let [
        rows,
        deleted,
        proof_deletes,
        page_rows,
        alarms,
        requests,
        wakes,
        drains,
    ] = tuple(&result).each_ref().map(number);
    println!("events {requests} {wakes}");
    assert_eq!(proof_deletes, (devices * count) as u64);
    assert_eq!(peer_fetches, devices * count * (devices - 1));
    assert_eq!(checks, count.div_ceil(10) * devices);
    assert_eq!(page_rows, (peer_fetches + checks) as u64);
    let winners = if stagger {
        "staggered".to_string()
    } else {
        assert_eq!(first.iter().sum::<usize>(), count);
        format!("{first:?}")
    };
    let lengths: Vec<_> = state.proofs.iter().map(Vec::len).collect();
    retries.sort();
    let percentile = |p| {
        if retries.is_empty() {
            String::from("n/a")
        } else {
            retries[(retries.len() * p as usize).div_ceil(100) - 1].to_string()
        }
    };
    let header = "| commits | peer fetches | checks + ACKs | inserts | page_budget rows | rowsWritten incl. DELETE | DELETE | real setAlarm | real wakes | forced drains | total | proof mean/max B | first slots | commit 409 retries | slot 409 responses | retried slots | real retry p50/p95 ms | max retries/device | real max wait/device ms | real max slot TTL s | elapsed s |";
    println!("{header}");
    println!("|{}", "---|".repeat(header.matches('|').count() - 1));
    println!(
        "| {} | {peer_fetches} | {checks} | {} | {page_rows} | {rows} | {deleted} | {alarms} | {wakes} | {drains} | {} | {:.1}/{} | {winners} | {} | {slot_conflicts} | {} | {}/{} | {max_retries:?} | {max_wait:?} | {max_ttl} | {:.2} |",
        lengths.len(),
        state.items.len(),
        rows + alarms,
        lengths.iter().sum::<usize>() as f64 / lengths.len() as f64,
        lengths.iter().max().unwrap(),
        state.commit_retries,
        retries.len(),
        percentile(50),
        percentile(95),
        start.elapsed().as_secs_f64()
    );
}
