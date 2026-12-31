use crate::sync::http_origin::loopback;
use super::*;
use crate::sync::transport::{Request, Response, Transport};
use crate::sync::catchup::continuity;
use crypto::public_key;
use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Mutex,
};
use zeroize::Zeroizing;

const A: Digest = [45; 32];
const READ: Digest = [44; 32];
const NOW: u64 = 1796000000;

#[derive(Default)]
pub(super) struct Pins(Mutex<Option<Vec<u8>>>);
impl PinStorage for Pins {
    fn read(&self) -> Result<Option<Vec<u8>>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<()> {
        let mut value = self.0.lock().unwrap();
        assert_eq!(value.as_deref(), old);
        *value = Some(new.to_vec());
        Ok(())
    }
}
pub(super) fn initial() -> (Manifest, Directory, StatePin) {
    let dir = Directory {
        base: [8; 32],
        entries: vec![],
    };
    let signer = digest(&public_key(&A));
    let m = Manifest {
        scope: array([
            uint(2),
            bytes([43; 16]),
            bytes([42; 16]),
            uint(1),
            uint(1),
            bytes([9; 32]),
        ]),
        revision: 1,
        positions: array([]),
        root: state_root(Tree::default().root(), dir.base, &[]),
        transition: [7; 32],
        parent: None,
        signer,
    };
    let pin = StatePin::from_trusted(
        &encode(&m.sign(&A).unwrap()),
        vec![(public_key(&A), [1; 16])],
        &dir,
        signer,
    )
    .unwrap();
    (m, dir, pin)
}
#[test]
fn only_verified_boundary_collects_own_rows() -> Result<()> {
    let (mut m, _, mut pin) = initial();
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE sync_anchor(only_row INTEGER PRIMARY KEY,pins BLOB)")?;
    let pins = Pins::default();
    let mut head = m.clone();
    head.parent = Some(pin.hash());
    head.revision = 2;
    pin.stored.signed = encode(&head.sign(&A)?);
    pin.own.insert(([1; 16], 1), (1, [3; 32]));
    pin.own.insert(([1; 16], 2), (2, [4; 32]));
    let tx = db.unchecked_transaction()?;
    pin.install(&tx, &pins)?;
    tx.commit()?;
    let mut pin = StatePin::check(&db, &pins)?;
    let boundary = |v, m: &Manifest| array([uint(v), m.sign(&A).unwrap()]);
    assert!(pin.collect(&boundary(2, &m)).is_err());
    m.root = [0; 32];
    assert!(pin.collect(&boundary(1, &m)).is_err());
    assert_eq!(pin.own.len(), 2);
    pin.collect(&boundary(1, &initial().0))?;
    let tx = db.unchecked_transaction()?;
    pin.install(&tx, &pins)?;
    tx.commit()?;
    let saved = StatePin::check(&db, &pins)?;
    assert_eq!(saved.own, BTreeMap::from([(([1; 16], 2), (2, [4; 32]))]));
    Ok(())
}
struct Boundary(Value, std::cell::Cell<u8>);
impl Transport for Boundary {
    fn execute(&self, r: Request) -> Result<Response> {
        if !r.url.ends_with("/ack") {
            return Http.execute(r);
        }
        let ack = decode(&r.body, LOG_LIMIT)?;
        let n = self.1.get();
        assert!(n < 2);
        assert_eq!(ack.is_null(), n == 0);
        self.1.set(n + 1);
        let row = if ack.is_null() {
            Value::Null
        } else {
            array([ack.clone(), ack, uint(NOW + 3)])
        };
        Ok(Response {
            status: 200,
            body: encode(&array([row, self.0.clone()])),
        })
    }
}
struct Http;
impl Transport for Http {
    fn execute(&self, r: Request) -> Result<Response> {
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "-X",
            r.method.as_str(),
            "--noproxy",
            "*",
            "--max-time",
            "10",
            "-w",
            "%{http_code}",
            "-H",
            "Content-Type: application/cbor",
            &r.url,
        ]);
        cmd.args(["-X", r.method.as_str()]);
        if !r.body.is_empty() {
            cmd.args(["--data-binary", "@-"]);
        }
        for (k, v) in r.headers {
            cmd.args(["-H", &format!("{k}: {v}")]);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&r.body).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let mut body = output.stdout;
        let status = String::from_utf8(body.split_off(body.len() - 3))
            .unwrap()
            .parse()
            .unwrap();
        Ok(Response { status, body })
    }
}
#[test]
#[ignore]
fn periodic_ack_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let client = Client::new(&Http, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let mut mac = Replica::open(&db, &pins)?;
    let check = |m: &mut Replica<'_>, now| {
        let result = m.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default());
        assert_eq!(result.ack, Some(Ok(())));
        result.sync
    };
    let post = |value: &Value| client.state_request(1, &READ, NOW + 2, "ack", encode(value));
    let row = || -> Result<Value> {
        Ok(tuple::<2>(&decode(&post(&Value::Null)?.body, LOG_LIMIT)?)?[0].clone())
    };
    assert_eq!(
        mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default())?,
        Progress::Current
    );
    assert_eq!(row()?, Value::Null);
    assert_eq!(check(&mut mac, NOW)?, Progress::Current);
    let first = row()?;
    let [old, _, time] = tuple(&first)?;
    assert_eq!(natural(time)?, NOW);
    assert_eq!(post(old)?.status, 200);
    assert_eq!(row()?, first);
    mac.queue(
        vec![Operation {
            key: Key::v1("future", "one"),
            verb: Verb::Put,
            body: Some(b"true".to_vec()),
        }],
        vec![],
    )?;
    assert_eq!(check(&mut mac, NOW + 1)?, Progress::Current);
    let held = row()?;
    let [highest, _, time] = tuple(&held)?;
    assert_eq!(highest, old);
    assert_eq!(natural(time)?, NOW + 1);
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.image.pin.own.len(), 1);
    assert_eq!(check(&mut mac, NOW + 2)?, Progress::Current);
    let latest = row()?;
    let [ack, _, time] = tuple(&latest)?;
    assert_eq!(natural(time)?, NOW + 2);
    let mut fields = tuple::<5>(&tuple::<2>(ack)?[0])?.clone();
    assert_eq!(natural(&fields[2])?, 2);
    fields[3] = bytes([0; 32]);
    assert_eq!(post(&signed("ack", &A, array(fields)))?.status, 409);
    assert_eq!(post(old)?.status, 200);
    assert_eq!(row()?, latest);
    let head = decode(&mac.image.pin.stored.signed, LOG_LIMIT)?;
    let poll = |boundary: Value| {
        let relay = Boundary(boundary, Default::default());
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let result = Replica::open(&db, &pins)?.periodic_sync(
            &client,
            &READ,
            &READ,
            NOW + 3,
            128,
            &Workspace::default(),
        );
        assert_eq!(result.sync?, Progress::Current);
        let ack = result.ack.unwrap();
        assert_eq!(relay.1.get(), if ack.is_ok() { 2 } else { 1 });
        Ok::<_, crate::sync::Error>(ack)
    };
    let mut fork = initial().0;
    fork.root = [0; 32];
    assert!(poll(array([uint(1), fork.sign(&A)?]))?.is_err());
    assert_eq!(Replica::open(&db, &pins)?.image.pin.own.len(), 1);
    assert_eq!(poll(array([uint(2), head]))?, Ok(()));
    let saved = Replica::open(&db, &pins)?;
    assert!(saved.image.pin.own.is_empty());
    assert_eq!(saved.state(), mac.state());
    Ok(())
}

fn seed_group(head: &[u8], base: Digest) -> Result<()> {
    fixture(
        "seed-state",
        array([
            bytes(head),
            bytes(public_key(&READ)),
            array(
                [A, [46; 32]]
                    .map(|s| array([bytes(digest(&public_key(&s))), bytes(public_key(&s))])),
            ),
            bytes(base),
        ]),
    )
}

fn fixture(path: &str, body: Value) -> Result<()> {
    assert_eq!(
        Http.execute(Request {
            url: format!("{}/{path}", loopback()),
            method: crate::sync::transport::Method::Post,
            headers: vec![],
            body: encode(&body),
            response_limit: 128
        })?
        .status,
        200
    );
    Ok(())
}

#[test]
#[ignore]
fn removed_signer_http() -> Result<()> {
    let (mut m, dir, _) = initial();
    let removed = [50; 32];
    m.signer = digest(&public_key(&removed));
    let mut head = m.sign(&removed)?;
    let keys = [A, [46; 32], [47; 32], [48; 32]];
    fixture(
        "seed-state",
        array([
            bytes(encode(&head)),
            bytes(public_key(&READ)),
            array(
                keys[..2]
                    .iter()
                    .map(|s| array([bytes(digest(&public_key(s))), bytes(public_key(s))])),
            ),
            bytes(dir.base),
        ]),
    )?;
    let mut members = vec![];
    for (i, seed) in keys.iter().enumerate() {
        let key = public_key(seed);
        let n = i as u8 + 1;
        members.push((key, [n; 16]));
        if i < 2 {
            continue;
        }
        m.parent = Some(hash_value("manifest", &head));
        m.revision += 1;
        m.signer = digest(&key);
        m.transition = [n; 32];
        let mut scope = tuple::<6>(&m.scope)?.clone();
        scope[4] = uint(m.revision);
        scope[5] = bytes(m.transition);
        m.scope = array(scope);
        head = m.sign(seed)?;
        fixture(
            "admit-state",
            array([head.clone(), bytes(key), bytes(m.signer)]),
        )?;
    }
    let client = |seed| Client::new(&Http, loopback(), [42; 16], [43; 16], Zeroizing::new(seed));
    for (i, seed) in keys[..3].iter().enumerate() {
        let ack = signed(
            "ack",
            seed,
            array([
                m.scope.clone(),
                bytes([i as u8 + 1; 16]),
                uint(3),
                bytes(hash_value("manifest", &head)),
                uint(NOW),
            ]),
        );
        assert_eq!(
            client(*seed)?
                .state_request(1, &READ, NOW, "ack", encode(&ack))?
                .status,
            200
        );
    }
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let pin = StatePin::from_trusted(&encode(&head), members, &dir, m.signer)?;
    Replica::install(
        &db,
        &pins,
        pin,
        dir,
        Map {
            items: BTreeMap::new(),
            bitmap: vec![],
        },
        State::default(),
    )?;
    let client = client(keys[3])?;
    let floor = || -> Result<u64> {
        let response = client.state_request(1, &READ, NOW, "ack", encode(&Value::Null))?;
        let reply = decode(&response.body, LOG_LIMIT)?;
        natural(&tuple::<2>(&tuple::<2>(&reply)?[1])?[0])
    };
    assert_eq!(floor()?, 1);
    let mut mac = Replica::open(&db, &pins)?;
    let result = mac.periodic_sync(&client, &READ, &READ, NOW, 128, &Workspace::default());
    assert_eq!(result.sync?, Progress::Current);
    assert_eq!(result.ack, Some(Ok(())));
    for _ in 0..40 {
        if floor()? == 3 {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(floor()?, 3);
    Ok(())
}

fn successor() -> Result<(StatePin, Value)> {
    let (mut m, dir, pin) = initial();
    m.parent = Some(pin.hash());
    m.revision = 2;
    let head = m.sign(&A)?;
    Ok((
        StatePin::from_trusted(
            &encode(&head),
            vec![(public_key(&A), [1; 16])],
            &dir,
            m.signer,
        )?,
        head,
    ))
}
#[test]
fn lower_boundary_is_ignored() -> Result<()> {
    let (mut pin, head) = successor()?;
    pin.collect(&array([uint(2), head]))?;
    pin.collect(&array([uint(1), initial().0.sign(&A)?]))?;
    assert_eq!(pin.floor, 2);
    Ok(())
}
#[test]
fn boundary_cannot_pass_head() -> Result<()> {
    let (_, _, mut pin) = initial();
    let (_, head) = successor()?;
    let err = pin.collect(&array([uint(2), head])).unwrap_err();
    assert_eq!(err.0, "Collection boundary outside verified range");
    Ok(())
}
#[test]
fn older_than_install_keeps_own_rows() -> Result<()> {
    let (_, head) = successor()?;
    let (mut m, dir, _) = initial();
    m.parent = Some(hash_value("manifest", &head));
    m.revision = 3;
    let mut pin = StatePin::from_trusted(
        &encode(&m.sign(&A)?),
        vec![(public_key(&A), [1; 16])],
        &dir,
        m.signer,
    )?;
    pin.own.insert(([1; 16], 1), (1, [3; 32]));
    pin.collect(&array([uint(1), initial().0.sign(&A)?]))?;
    assert_eq!(pin.floor, 1);
    assert_eq!(pin.own.len(), 1);
    Ok(())
}

fn joined(deleted: continuity::Deletions) -> Result<(StatePin, Directory)> {
    let (mut m, dir, _) = initial();
    m.revision = 4;
    m.parent = Some([9; 32]);
    m.root = state_root(Tree::default().root(), dir.base, &[]);
    let mut pin = StatePin::from_trusted(
        &encode(&m.sign(&A)?),
        vec![(public_key(&A), [1; 16])],
        &dir,
        m.signer,
    )?;
    pin.stored.deletion_hash = continuity::deletion_digest(&deleted);
    Ok((pin.with_deletions(deleted)?, dir))
}

fn before_the_chain(revision: u64, edit: impl FnOnce(&mut Vec<Value>)) -> Result<Value> {
    let mut m = initial().0;
    m.revision = revision;
    m.parent = (revision > 1).then_some([8; 32]);
    let mut scope = list(&m.scope)?.to_vec();
    edit(&mut scope);
    m.scope = array(scope);
    m.sign(&A)
}

#[test]
fn boundary_before_the_chain_names_its_floor_and_group() -> Result<()> {
    let (mut pin, _) = joined(Default::default())?;
    for (case, boundary) in [
        ("revision", before_the_chain(1, |_| {})?),
        ("generation", before_the_chain(2, |s| s[1] = bytes([99; 16]))?),
        ("group", before_the_chain(2, |s| s[2] = bytes([99; 16]))?),
        ("revision number", Value::Null),
    ] {
        assert!(pin.collect(&array([uint(2), boundary])).is_err(), "{case}");
        assert_eq!(pin.floor, 0, "{case}");
    }
    pin.collect(&array([
        uint(2),
        before_the_chain(2, |s| {
            s[3] = uint(7);
            s[4] = uint(7);
        })?,
    ]))?;
    assert_eq!(pin.floor, 2);
    pin.collect(&array([uint(1), before_the_chain(1, |_| {})?]))?;
    assert_eq!(pin.floor, 2);
    let start = array([uint(3), before_the_chain(3, |_| {})?]);
    assert_eq!(
        pin.collect(&start).unwrap_err().0,
        "Collection boundary conflicts with pin"
    );
    assert_eq!(pin.floor, 2);
    Ok(())
}

#[test]
fn deletions_after_a_floor_before_the_chain_are_still_checked() -> Result<()> {
    let desc = |v: u8, deleted| crypto::item::descriptor([v; 16], [v; 16], [v; 32], deleted);
    let (gone, kept) = ([5; 32], [6; 32]);
    let marks = BTreeMap::from([(gone, (desc(1, true), 2)), (kept, (desc(1, true), 3))]);
    let (pin, dir) = joined(marks.clone())?;
    let base = dir.base;
    let map = || Map {
        items: BTreeMap::new(),
        bitmap: vec![],
    };
    let (db, pins) = (Connection::open_in_memory()?, Pins::default());
    Replica::install(&db, &pins, pin, dir, map(), State::default())?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.image
        .pin
        .collect(&array([uint(2), before_the_chain(2, |_| {})?]))?;
    let pin = &mac.image.pin;
    assert_eq!((pin.floor, pin.deletions()), (2, &marks));
    let read = |id: Digest, old: Value| array([bytes(id), old, Value::Null]);
    let reads = array([read(gone, Value::Null), read(kept, desc(1, true))]);
    assert_eq!(mac.image.read_set([gone, kept].into_iter())?, reads);

    let signer = pin.stored.local;
    let check = |reads: Value| -> Result<bool> {
        let slot = Slot {
            scope: pin.manifest()?.scope,
            author: signer,
            incarnation: [1; 16],
            sequence: 1,
            operation: [4; 16],
            expires: 102,
        };
        let batch = Batch {
            archive_start: None,
            ticket: slot.ticket(&slot.sign(&A)?, [2; 16], 100, pin.hash(), 5)?,
            clock: Clock {
                millis: 100000,
                counter: 1,
                device: signer,
            },
            floor: 2,
            dependencies: array([]),
            reads,
            writes: array([gone, kept].map(|id| array([bytes(id), desc(2, false)]))),
        };
        let signed = batch.sign(&A)?;
        let mut tree = Tree::default();
        for id in [gone, kept] {
            tree.set(id, Some(&desc(2, false)))?;
        }
        let transition = hash_value("batch", &signed);
        let next = Manifest {
            scope: slot.scope.clone(),
            revision: 5,
            positions: array([array([
                bytes(signer),
                bytes([1; 16]),
                uint(1),
                bytes(transition),
            ])]),
            root: state_root(tree.root(), base, &[]),
            transition,
            parent: Some(pin.hash()),
            signer,
        };
        let proof = next.proof(&A, &batch, signed)?;
        let target = continuity::HeadCut {
            revision: 5,
            hash: hash_value("manifest", &tuple::<2>(&proof)?[1]),
            floor: 2,
        };
        let source = continuity::Source::Pinned(map());
        let directory = &mac.image.directory;
        Ok(continuity::verify(pin, directory, source, &[encode(&proof)], target).is_ok())
    };
    assert!(check(reads)?);
    assert!(!check(array([
        read(gone, Value::Null),
        read(kept, Value::Null)
    ]))?);
    Ok(())
}

pub(super) fn install(db: &Connection, pins: &Pins) -> Result<()> {
    install_in_group(db, pins, [42; 16])
}

pub(super) fn install_in_group(db: &Connection, pins: &Pins, group: Group) -> Result<()> {
    let (mut manifest, dir, mut pin) = initial();
    if let Value::Array(scope) = &mut manifest.scope { scope[2] = bytes(group); }
    pin.stored.signed = encode(&manifest.sign(&A)?);
    Replica::install(
        db,
        pins,
        pin,
        dir,
        Map {
            items: BTreeMap::new(),
            bitmap: vec![],
        },
        State::default(),
    )
}
pub(super) fn edit(id: &str) -> Operation {
    Operation {
        key: Key::v1("future", id),
        verb: Verb::Put,
        body: Some(b"true".to_vec()),
    }
}
struct Receipt {
    boundary: Value,
    highest: Option<Value>,
    sent: std::cell::RefCell<Option<Value>>,
}
impl Transport for Receipt {
    fn execute(&self, r: Request) -> Result<Response> {
        assert!(r.url.ends_with("/ack"));
        let ack = decode(&r.body, LOG_LIMIT)?;
        let row = if ack.is_null() {
            Value::Null
        } else {
            self.sent.replace(Some(ack.clone()));
            let highest = self.highest.clone().unwrap_or_else(|| ack.clone());
            array([highest, ack, uint(NOW)])
        };
        Ok(Response {
            status: 200,
            body: encode(&array([row, self.boundary.clone()])),
        })
    }
}
impl Receipt {
    fn send(&self, mac: &mut Replica<'_>) -> AckResult {
        let client = Client::new(self, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        mac.acknowledge(&Session {
            client: &client,
            epoch: 1,
            keys: ItemKeys::new(&READ, [42; 16], 1),
            read: &READ,
            seconds: NOW,
            size: 128,
        })
    }
}
#[test]
fn renewal_with_pending_work_stops_at_the_verified_floor() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("pending")], vec![])?;
    let (_, head) = successor()?;
    mac.image.pin.ancestors.insert(1, mac.image.pin.hash());
    let mut latest = initial().0;
    latest.revision = 3;
    latest.parent = Some(hash_value("manifest", &head));
    mac.image.pin.ancestors.insert(2, latest.parent.unwrap());
    mac.image.pin.stored.signed = encode(&latest.sign(&A)?);
    mac.persist(Change::Evidence)?;
    let mut relay = Receipt {
        boundary: array([uint(2), initial().0.sign(&A)?]),
        highest: None,
        sent: Default::default(),
    };
    assert!(relay.send(&mut mac).is_err());
    assert_eq!(mac.image.ack_limit, 1);
    assert!(relay.sent.borrow().is_none());
    relay.boundary = array([uint(2), head]);
    relay.send(&mut mac).unwrap();
    let sent = relay.sent.into_inner().unwrap();
    assert_eq!(natural(&tuple::<5>(&tuple::<2>(&sent)?[0])?[2])?, 2);
    let saved = Replica::open(&db, &pins)?;
    assert_eq!((saved.pending(), saved.image.ack_limit), (1, 2));
    Ok(())
}
#[test]
fn queued_write_holds_ack_across_activation() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("pending")], vec![])?;
    let (_, head) = successor()?;
    let hash = mac.image.pin.hash();
    mac.image.pin.ancestors.insert(1, hash);
    mac.image.pin.stored.signed = encode(&head);
    mac.persist(Change::Evidence)?;
    let boundary = array([uint(2), head]);
    assert_eq!(mac.pairing_floor(&boundary), Err(invalid("Collection passed pending operations")));
    let relay = Receipt {
        boundary: array([uint(1), initial().0.sign(&A)?]),
        highest: None,
        sent: Default::default(),
    };
    relay.send(&mut Replica::open(&db, &pins)?).unwrap();
    let sent = relay.sent.into_inner().unwrap();
    let [_, _, revision, digest, time] = tuple(&tuple::<2>(&sent)?[0])?;
    assert_eq!(
        (natural(revision)?, fixed(digest)?, natural(time)?),
        (1, hash, NOW)
    );
    Ok(())
}

fn check_highest(revision: u64, hash: Digest, seed: Digest) -> Result<AckResult> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let m = initial().0;
    let highest = signed(
        "ack",
        &seed,
        array([
            m.scope.clone(),
            bytes([1; 16]),
            uint(revision),
            bytes(hash),
            uint(NOW - 1),
        ]),
    );
    let relay = Receipt {
        boundary: array([uint(1), m.sign(&A)?]),
        highest: Some(highest),
        sent: Default::default(),
    };
    Ok(relay.send(&mut Replica::open(&db, &pins)?))
}
#[test]
fn highest_matches_both_revision_and_hash() -> Result<()> {
    let hash = initial().2.hash();
    assert_eq!(check_highest(1, hash, A)?, Ok(()));
    for (n, h) in [(2, hash), (1, [0; 32])] {
        assert_eq!(
            check_highest(n, h, A)?,
            Err(AckError::Failed(invalid("Unexpected ACK receipt")))
        );
    }
    Ok(())
}
#[test]
fn missing_ack_history_is_not_a_replacement_failure() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let (manifest, _, pin) = initial();
    let ack = signed("ack", &A, array([
        manifest.scope, bytes([1; 16]), uint(2), bytes([0; 32]), uint(NOW),
    ]));
    let row = array([ack.clone(), ack, uint(NOW)]);
    assert_eq!(mac.inherit_receipt(&pin, &row, false), Err(invalid("Missing verified manifest")));
    Ok(())
}

#[test]
fn highest_requires_local_signature() -> Result<()> {
    assert_eq!(
        check_highest(1, initial().2.hash(), [46; 32])?,
        Err(AckError::Failed(invalid("Invalid sync signature")))
    );
    Ok(())
}

struct RejectAck(u16);
impl Transport for RejectAck {
    fn execute(&self, r: Request) -> Result<Response> {
        if !r.url.ends_with("/ack") || r.body == encode(&Value::Null) {
            return Http.execute(r);
        }
        if self.0 == 0 {
            return Err(crate::sync::Error::network());
        }
        let delay = if self.0 == 429 { uint(10) } else { Value::Null };
        Ok(Response {
            status: self.0,
            body: encode(&array([uint(self.0.into()), delay])),
        })
    }
}
#[test]
#[ignore]
fn failing_ack_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let client = Client::new(&Http, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let first = Replica::open(&db, &pins)?.periodic_sync(&client, &READ, &READ, NOW, 128, &Workspace::default());
    first.sync?;
    assert_eq!(first.ack, Some(Ok(())));
    for (i, status) in [409, 409, 0, 0, 429, 429].into_iter().enumerate() {
        let relay = RejectAck(status);
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit(&i.to_string())], vec![])?;
        let now = NOW + i as u64;
        let result = mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default());
        assert_eq!(result.sync?, Progress::Current);
        assert_eq!(
            result.ack,
            Some(Err(match status {
                409 => AckError::Conflict,
                0 => AckError::Failed(crate::sync::Error::network()),
                _ => AckError::Wait(NOW + 14),
            }))
        );
        let saved = Replica::open(&db, &pins)?;
        assert_eq!(saved.pending(), 0);
        assert_eq!(saved.image.revision()?, i as u64 + 2);
    }
    Ok(())
}

struct Forged;
impl Transport for Forged {
    fn execute(&self, r: Request) -> Result<Response> {
        let ack = decode(&r.body, LOG_LIMIT)?;
        let row = if ack.is_null() {
            Value::Null
        } else {
            let [value, _] = tuple(&ack)?;
            array([signed("ack", &[46; 32], value.clone()), ack, uint(NOW)])
        };
        Ok(Response {
            status: 200,
            body: encode(&array([row, array([uint(1), initial().0.sign(&A)?])])),
        })
    }
}
#[test]
fn matching_report_still_requires_signature() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let client = Client::new(&Forged, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let result = Replica::open(&db, &pins)?.acknowledge(&Session {
        client: &client,
        epoch: 1,
        keys: ItemKeys::new(&READ, [42; 16], 1),
        read: &READ,
        seconds: NOW,
        size: 128,
    });
    assert_eq!(
        result,
        Err(AckError::Failed(invalid("Invalid sync signature")))
    );
    Ok(())
}

#[test]
fn forged_relay_report_leaves_pin_and_pending_edit() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let boundary = array([uint(1), initial().0.sign(&A)?]);
    mac.image.pin.collect(&boundary)?;
    mac.save()?;
    mac.queue(vec![edit("pending")], vec![])?;
    let anchor = pins.read()?;
    let client = Client::new(&Forged, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let result = mac.acknowledge(&Session {
        client: &client,
        epoch: 1,
        keys: ItemKeys::new(&READ, [42; 16], 1),
        read: &READ,
        seconds: NOW,
        size: 128,
    });
    assert_eq!(result, Err(AckError::Failed(invalid("Invalid sync signature"))));
    assert_eq!(pins.read()?, anchor);
    let saved = Replica::open(&db, &pins)?;
    assert_eq!(saved.pending(), 1);
    assert_eq!(saved.image.pin.floor, 1);
    Ok(())
}

#[test]
fn continuous_edits_wait_at_most_ten_seconds() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    for i in 0..=9 {
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit(&i.to_string())], vec![])?;
        assert_eq!(mac.schedule(NOW + i, false)?, Some(NOW + (i + 3).min(10)));
    }
    assert_eq!(Replica::open(&db, &pins)?.pending(), 10);
    Ok(())
}

#[test]
fn absent_writer_shares_budget_and_roster_changes_recompute_it() -> Result<()> {
    let mut pin = initial().2;
    assert_eq!(pin.allowance(35, 9)?, 3);
    pin.stored.members.push((public_key(&[46; 32]), [2; 16]));
    assert_eq!(pin.allowance(35, 9)?, 1);
    assert_eq!(pin.allowance(35, 8)?, 2);
    assert_eq!(pin.allowance(17, 9)?, 0);
    pin.stored.members.remove(0);
    assert!(pin.allowance(35, 9).is_err());
    Ok(())
}

#[test]
fn low_rows_extend_interval_only_below_five_thousand() -> Result<()> {
    let pin = initial().2;
    let plan = |rows, cost| pace::plan(&pin, rows, cost, 86400, 86400);
    assert_eq!(plan(5000, 9)?, None);
    assert_eq!(plan(4999, 9)?, Some(Limit::Interval(86400 + 156)));
    assert_eq!(plan(8, 9)?, Some(Limit::Ordinary(172800)));
    assert_eq!(plan(50000, 50001)?, Some(Limit::Oversized));
    assert_eq!(
        pace::plan(&pin, 0, 9, 172799, 0)?,
        Some(Limit::Ordinary(172800))
    );
    assert_eq!(pace::plan(&pin, 50000, 9, 172800, 0)?, None);
    Ok(())
}

#[test]
#[ignore]
fn paced_edits_http() -> Result<()> {
    #[derive(Default)]
    struct CountAcks(std::cell::Cell<usize>);
    impl Transport for CountAcks {
        fn execute(&self, request: Request) -> Result<Response> {
            if request.url.ends_with("/ack") {
                self.0.update(|n| n + 1);
            }
            Http.execute(request)
        }
    }
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let relay = CountAcks::default();
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("a")], vec![])?;
    mac.schedule(NOW, false)?;
    mac.queue(vec![edit("b")], vec![])?;
    mac.schedule(NOW + 1, false)?;
    let sync = |mac: &mut Replica<'_>, now| {
        mac.sync(&client, &READ, &READ, now, 128, &Workspace::default())
    };
    assert_eq!(sync(&mut mac, NOW + 3)?, Progress::Wait(NOW + 4));
    assert_eq!(relay.0.get(), 2);
    assert_eq!(sync(&mut mac, NOW + 4)?, Progress::Current);
    assert_eq!(mac.image.revision()?, 2);
    assert_eq!(mac.pending(), 0);
    let reply = client.state_request(1, &READ, NOW + 4, "limits", vec![])?;
    assert_eq!(number(&tuple::<9>(&decode(&reply.body, 256)?)?[6])?, 12 + 2);
    for name in ["first", "second", "third", "fourth"] {
        let references = (0..800).map(|i| Key::v1("future", &format!("{name}-{i}"))).collect();
        mac.queue(vec![edit(name)], references)?;
    }
    assert_eq!(mac.pending(), 4);
    mac.schedule(NOW + 10, false)?;
    assert_eq!(sync(&mut mac, NOW + 13)?, Progress::Current);
    assert_eq!(relay.0.get(), 2);
    assert_eq!(mac.image.revision()?, 4);
    assert_eq!(mac.pending(), 0);
    Ok(())
}

#[test]
fn reserve_only_future_acks_and_retry_rows() {
    assert_eq!(pace::remaining(100, 600, 2, 9), 83);
    assert_eq!(pace::remaining(1, 600, 2, 9), 0);
}

struct PageLimit;
impl Transport for PageLimit {
    fn execute(&self, r: Request) -> Result<Response> {
        assert!(r.url.ends_with("/page"));
        Ok(Response {
            status: 429,
            body: encode(&array([uint(429), uint(86400 - NOW % 86400)])),
        })
    }
}
#[test]
fn page_limit_survives_reopen() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Connection::open(file.path())?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let client = Client::new(&PageLimit, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("one")], vec![])?;
    let reset = NOW + 86400 - NOW % 86400;
    assert_eq!(
        mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default())?,
        Progress::Wait(reset)
    );
    drop(mac);
    drop(db);
    let db = Connection::open(file.path())?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.send_status()?.pending.edits, 1);
    assert_eq!(mac.send_status()?.limit, Some(Limit::Pages(reset)));
    assert_eq!(mac.sync(&client, &READ, &READ, reset - 1, 128, &Workspace::default())?, Progress::Wait(reset));
    assert_eq!(mac.send_status()?.limit, Some(Limit::Pages(reset)));
    assert_eq!(mac.sync(&client, &READ, &READ, NOW + 86400, 128, &Workspace::default())?, Progress::Wait(reset + 86400));
    assert_eq!(mac.send_status()?.limit, Some(Limit::Pages(reset + 86400)));
    Ok(())
}

#[derive(Default)]
struct Quota {
    capacity: std::cell::Cell<bool>,
    commits: std::cell::Cell<u32>,
    slots: std::cell::Cell<u32>,
    reads: std::cell::Cell<u32>,
    exhaust: std::cell::Cell<bool>,
    used: std::cell::Cell<Option<u64>>,
    pages: std::cell::Cell<u32>,
}
impl Transport for Quota {
    fn execute(&self, mut r: Request) -> Result<Response> {
        if r.url.ends_with("/limits") {
            self.reads.set(self.reads.get() + 1);
            if let Some(used) = self.used.get() {
                let mut reply = Http.execute(r)?;
                let mut fields = tuple::<9>(&decode(&reply.body, 256)?)?.clone();
                fields[6] = uint(used);
                reply.body = encode(&array(fields));
                return Ok(reply);
            }
        }
        if r.url.ends_with("/page") {
            self.pages.set(self.pages.get() + 1);
        }
        if r.url.ends_with("/slot") {
            self.slots.set(self.slots.get() + 1);
        }
        if r.url.ends_with("/commit") {
            self.commits.set(self.commits.get() + 1);
            if self.capacity.get() {
                return Ok(Response {
                    status: 507,
                    body: encode(&array([uint(507), Value::Null])),
                });
            }
        }
        if r.url.ends_with("/commit") && self.exhaust.replace(false) {
            r.headers.push(("X-Test-Quota".into(), "1".into()));
        }
        Http.execute(r)
    }
}

#[test]
#[ignore]
fn quota_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let relay = Quota::default();
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run =
        |t| Replica::open(&db, &pins)?.sync(&client, &READ, &READ, t, 128, &Workspace::default());
    let enqueue = |id, t| {
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit(id)], vec![])?;
        mac.schedule(t, false)
    };
    enqueue("first", NOW)?;
    assert_eq!(run(NOW + 3)?, Progress::Current);
    assert_eq!(run(NOW + 300)?, Progress::Current);
    assert_eq!(relay.reads.get(), 1);
    enqueue("second", NOW + 301)?;
    relay.exhaust.set(true);
    let reset = NOW + 86400 - NOW % 86400;
    assert_eq!(run(NOW + 304)?, Progress::Wait(reset));
    let status = Replica::open(&db, &pins)?.send_status()?;
    assert_eq!(status.pending.edits, 1);
    assert_eq!(status.limit, Some(Limit::Ordinary(reset)));
    let before = relay.pages.get();
    assert_eq!(run(NOW + 605)?, Progress::Wait(reset));
    assert!(relay.pages.get() > before);
    assert_eq!(relay.reads.get(), 2);
    assert_eq!(run(NOW + 905)?, Progress::Wait(reset));
    assert_eq!(relay.reads.get(), 2);
    let Progress::Wait(at) = run(reset)? else {
        panic!()
    };
    assert!((reset + 1..=reset + 2).contains(&at));
    assert_eq!(run(at)?, Progress::Current);
    assert_eq!(relay.reads.get(), 3);
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.pending(), 0);
    assert_eq!(mac.send_status()?.limit, None);
    Ok(())
}

#[test]
fn concurrent_writers_cannot_plan_more_than_the_shared_rows() -> Result<()> {
    let mut pin = initial().2;
    pin.stored.members.push((public_key(&[46; 32]), [2; 16]));
    for rows in [0, 17, 18, 35, 36, 4999, 50000] {
        let a = pin.allowance(rows, 9)?;
        pin.stored.local = digest(&public_key(&[46; 32]));
        let b = pin.allowance(rows, 12)?;
        assert!(a * 9 + b * 12 <= rows);
        pin.stored.local = digest(&public_key(&A));
    }
    Ok(())
}

#[test]
#[ignore]
fn low_balance_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let relay = Quota::default();
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run =
        |t| Replica::open(&db, &pins)?.sync(&client, &READ, &READ, t, 128, &Workspace::default());
    let mut mac = Replica::open(&db, &pins)?;
    mac.schedule(NOW, true)?;
    assert_eq!(run(NOW)?, Progress::Current);
    assert_eq!(run(NOW + 600)?, Progress::Current);
    assert_eq!(relay.reads.get(), 1);
    mac.queue(vec![edit("one")], vec![])?;
    mac.schedule(NOW + 601, false)?;
    relay.used.set(Some(47000));
    assert_eq!(run(NOW + 604)?, Progress::Current);
    assert_eq!(relay.reads.get(), 2);
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("two")], vec![])?;
    mac.schedule(NOW + 605, false)?;
    let Progress::Wait(at) = run(NOW + 608)? else {
        panic!()
    };
    assert!(at > NOW + 608);
    assert_eq!(relay.reads.get(), 3);
    assert_eq!(mac.send_status()?.limit, Some(Limit::Interval(at)));
    relay.used.set(Some(50000));
    let reset = NOW + 86400 - NOW % 86400;
    assert_eq!(run(at)?, Progress::Wait(reset));
    assert_eq!(relay.reads.get(), 4);
    assert_eq!(
        Replica::open(&db, &pins)?.send_status()?.limit,
        Some(Limit::Ordinary(reset))
    );
    relay.used.set(None);
    Replica::open(&db, &pins)?.schedule(at + 1, true)?;
    assert_eq!(run(at + 4)?, Progress::Current);
    assert_eq!(relay.reads.get(), 5);
    Ok(())
}

#[test]
#[ignore]
fn indivisible_unit_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let relay = Quota::default();
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(
        vec![edit("one")],
        (0..2048)
            .map(|i| Key::v1("future", &i.to_string()))
            .collect(),
    )?;
    mac.schedule(NOW, false)?;
    for t in [NOW + 3, NOW + 86400] {
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.sync(&client, &READ, &READ, t, 128, &Workspace::default())?, Progress::Current);
        let saved = Replica::open(&db, &pins)?;
        assert_eq!(saved.pending(), 1);
        assert_eq!(saved.send_status()?.limit, Some(Limit::Oversized));
        assert_eq!(saved.image.revision()?, 1);
    }
    Ok(())
}

#[test]
fn full_day_reserves_eight_writers_acks_before_sizing() -> Result<()> {
    let mut pin = initial().2;
    for i in 2..=8 {
        pin.stored.members.push((public_key(&[i; 32]), [i; 16]));
    }
    assert_eq!(
        pace::plan(&pin, 0, 5672, 86400, 0)?,
        Some(Limit::Ordinary(172800))
    );
    assert_eq!(pace::plan(&pin, 0, 5673, 86400, 0)?, Some(Limit::Oversized));
    Ok(())
}

#[test]
fn wake_delays_an_already_due_edit() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("one")], vec![])?;
    mac.schedule(NOW, false)?;
    assert!((NOW + 21..=NOW + 22).contains(&mac.schedule(NOW + 20, true)?.unwrap()));
    Ok(())
}

#[test]
#[ignore]
fn review_capacity_507_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let relay = Quota::default();
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run =
        |t| Replica::open(&db, &pins)?.sync(&client, &READ, &READ, t, 128, &Workspace::default());
    relay.capacity.set(true);
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("one")], vec![])?;
    mac.schedule(NOW, false)?;
    let reset = NOW + 86400 - NOW % 86400;
    for t in [3, 300, 600, 900] {
        assert_eq!(run(NOW + t)?, Progress::Wait(reset));
    }
    assert_eq!(relay.commits.get(), 1);
    assert_eq!(relay.slots.get(), 1);
    assert_eq!(relay.reads.get(), 1);
    assert!(relay.pages.get() >= 4);
    assert_eq!(mac.send_status()?.limit, Some(Limit::Capacity(reset)));
    relay.capacity.set(false);
    let Progress::Wait(at) = run(reset)? else {
        panic!()
    };
    assert!((reset + 1..=reset + 2).contains(&at));
    assert_eq!(run(at)?, Progress::Current);
    assert_eq!(relay.reads.get(), 2);
    Ok(())
}

#[path = "reset_test.rs"]
mod reset_test;

#[test]
fn one_clear_across_batches_survives_restart() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.clear_archive(&(0..65).map(|i| i.to_string()).collect::<Vec<_>>())?;
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    mac.image.queue.pop_front();
    mac.save()?;
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}

#[test]
fn reassigning_equal_space_keys_keeps_the_insert_in_the_same_unit() -> Result<()> {
    let edit = |id: &str, old: Option<&str>, new: &str| {
        let body = |order: &str| {
            serde_json::to_vec(&records::SpaceBody {
                title: id.into(),
                order: order.into(),
                profile: hex(&[1; 16]),
                icon: None,
                look: None,
                pinned: format!("{id}:pinned"),
                today: format!("{id}:today"),
                favorites: format!("{id}:favorites"),
            })
        };
        records::Edit::between(
            Key::v1("space", id),
            old.map(body).transpose()?,
            Some(body(new)?),
        )
    };
    let edits = [
        edit("a", Some("M"), "N")?,
        edit("b", Some("M"), "P")?,
        edit("c", None, "O")?,
    ];
    assert_eq!(records::units(&edits, &Workspace::default())?, [vec![0, 1, 2]]);
    assert_eq!(
        records::ordered_units(&edits, &Workspace::default(), true)?.units,
        [vec![0], vec![2], vec![1]]
    );
    Ok(())
}

#[test]
fn pinned_store_waits_200_ms_for_other_writers_on_both_connections() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = crate::storage::Store::open_pinned(file.path(), None, pins).unwrap();
    let timeout = |db: &Connection| {
        db.query_row("PRAGMA busy_timeout", [], |row| row.get::<_, i64>(0))
    };
    let writer = store.sync_transaction(move |tx| Ok(timeout(tx)?)).unwrap();
    let replica = store.replica_db.lock().unwrap();
    assert_eq!(writer, 200);
    assert_eq!(timeout(replica.as_ref().unwrap()).unwrap(), 200);
}

fn hold_write_lock(db: &mut Connection, file: &tempfile::NamedTempFile) -> Result<()> {
    let other = Connection::open(file.path())?;
    other.execute_batch("BEGIN IMMEDIATE")?;
    db.busy_handler(Some(move |_| other.execute_batch("COMMIT").is_ok()))?;
    Ok(())
}

#[test]
fn saving_pending_edits_waits_for_another_writer() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut db = Connection::open(file.path())?;
    db.execute_batch("PRAGMA journal_mode=WAL")?;
    let pins = Pins::default();
    install(&db, &pins)?;
    hold_write_lock(&mut db, &file)?;
    Replica::open(&db, &pins)?.queue(vec![edit("pending")], vec![])?;
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}

#[test]
fn reopening_an_interrupted_save_waits_for_another_writer() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut db = Connection::open(file.path())?;
    db.execute_batch("PRAGMA journal_mode=WAL")?;
    let pins = Pins::default();
    install(&db, &pins)?;
    db.execute_batch(
        "CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END",
    )?;
    assert!(Replica::open(&db, &pins)?
        .queue(vec![edit("pending")], vec![])
        .is_err());
    db.execute_batch("DROP TRIGGER interrupt")?;
    hold_write_lock(&mut db, &file)?;
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}

#[test]
fn recording_a_request_waits_for_another_writer() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut db = Connection::open(file.path())?;
    db.execute_batch("PRAGMA journal_mode=WAL")?;
    let pins = Pins::default();
    install(&db, &pins)?;
    hold_write_lock(&mut db, &file)?;
    let client = Client::new(&PageLimit, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let session = Session {
        client: &client,
        epoch: 1,
        keys: ItemKeys::new(&READ, [42; 16], 1),
        read: &READ,
        seconds: NOW,
        size: 128,
    };
    assert!(matches!(session.post(&db, "page", vec![])?, Reply::Wait(_)));
    Ok(())
}

#[test]
fn rejoin_checks_the_previous_group_and_device() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let writer = Replica::open(&db, &pins)?;
    let old = &writer.image;
    assert!(!writer.retired());
    assert!(creator::retired(&db, &pins, None).is_err());
    let scope = old.pin.manifest()?;
    let group = fixed::<16>(&tuple::<6>(&scope.scope)?[2])?;
    assert!(old.check_rejoin(group, scope.revision - 1, old.pin.hash(), [8;32]).is_err());
    assert!(old.check_rejoin(group, scope.revision, [0;32], [8;32]).is_err());
    assert!(old.check_rejoin(group, scope.revision, old.pin.hash(), old.pin.stored.local).is_err());
    old.check_rejoin(group, scope.revision, old.pin.hash(), [8;32])?;
    old.check_rejoin([91;16], 0, [0;32], [8;32])?;
    Ok(())
}

#[test]
fn restored_ack_must_be_local_current_and_strictly_ahead() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    db.execute("DROP TABLE sync_restored_copy", [])?;
    let mut replica = Replica::open(&db, &pins)?;
    assert!(db.table_exists(None, "sync_restored_copy")?);
    let (head, _, pin) = initial();
    let hash = successor()?.0.hash();
    let ack = |scope: Value, inc: Group, position, key: Digest| {
        signed("ack", &key, array([scope, bytes(inc), uint(position), bytes(hash), uint(NOW + 1)]))
    };
    let future = ack(head.scope.clone(), [1; 16], 2, A);
    let mut invalid_rows = vec![
        ack(head.scope.clone(), [1; 16], 1, A),
        ack(head.scope.clone(), [1; 16], 2, [88; 32]),
        ack(head.scope.clone(), [9; 16], 2, A),
        Value::Null,
    ];
    for i in 0..4 {
        let mut fields = tuple::<6>(&head.scope)?.clone();
        fields[i] = if i == 1 || i == 2 { bytes([0; 16]) } else { uint(3) };
        invalid_rows.push(ack(array(fields), [1; 16], 2, A));
    }
    for value in invalid_rows {
        replica.inspect_copy_proof(&value)?;
        db.execute("INSERT OR REPLACE INTO sync_restored_copy VALUES(1,?1,?2)", params![pin.stored.local, encode(&value)])?;
        Replica::open(&db, &pins)?;
    }
    replica.image.contact.pending = Some(([7; 32], Contact { relay: NOW, wall: NOW, reading: None }));
    assert_eq!(replica.inspect_copy_proof(&future), Err(crate::sync::Error::restored_writer()));
    replica.image.contact.pending = None;
    replica.image.attempt = Some(vec![0]);
    assert_eq!(replica.inspect_copy_proof(&future), Err(crate::sync::Error::restored_writer()));
    replica.image.attempt = None;
    assert_eq!(replica.inspect_copy_proof(&future), Err(crate::sync::Error::restored_writer()));
    assert!(matches!(Replica::open(&db, &pins), Err(e) if e == crate::sync::Error::restored_writer()));
    db.execute("UPDATE sync_restored_copy SET device=?1", [[7; 32]])?;
    Replica::open(&db, &pins)?;
    db.execute("UPDATE sync_restored_copy SET device=?1", [pin.stored.local])?;
    replica.image.pin = successor()?.0;
    replica.persist(Change::Evidence)?;
    Replica::open(&db, &pins)?;
    assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_restored_copy", [], |r| r.get::<_,i64>(0))?, 0);
    Ok(())
}

#[test]
fn replacement_checks_keep_a_changed_roster_apart_from_bad_data() {
    use super::transitions::{continuity_error, replacement_error};
    for (convert, bad) in [
        (continuity_error as fn(VerifyError) -> crate::sync::Error, "Replacement continuity check failed"),
        (replacement_error, "Invalid replacement rotation"),
    ] {
        for wrap in [VerifyError::InvalidProof, VerifyError::InvalidMembership] {
            let changed = crate::sync::Error::unknown_roster_revision();
            assert_eq!(convert(wrap(changed.clone())), changed);
            assert_eq!(convert(wrap(invalid("Unknown roster revision"))).0, bad);
            assert_eq!(convert(wrap(invalid("Invalid membership proof"))).0, bad);
        }
        assert_eq!(convert(VerifyError::Fork).0, bad);
    }
}

#[test]
fn old_staged_image_without_page_preservation_resumes() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    db.execute("UPDATE sync_replica SET slot=1", [])?;
    let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica WHERE slot=1", [], |r| r.get(0))?;
    assert!(!raw.windows(b"open_pages".len()).any(|w| w == b"open_pages"));
    let reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.pending(), 0);
    assert_eq!(db.query_row("SELECT slot FROM sync_replica", [], |r| r.get::<_, i64>(0))?, 0);
    Ok(())
}

#[test]
fn version_twelve_pending_edit_survives_schema_upgrade() -> Result<()> {
    use crate::storage::{SCHEMA_VERSION, Store};
    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path();
    let pins = std::sync::Arc::new(Pins::default());
    let open = || Store::open_pinned(path, Some(true), pins.clone()).unwrap();
    drop(open());
    let db = Connection::open(path)?;
    install(&db, &pins)?;
    let (store, mut ws) = open();
    store.write_confirmed(ws.create_space("w", "Pending", "pending").unwrap())?;
    drop(store);
    let pending = || {
        db.query_row("SELECT intent FROM sync_outbox WHERE status='state'", [], |r| r.get::<_, Vec<u8>>(0))
    };
    let intent = pending().expect("pending edit before upgrade");
    let anchor = pins.read()?;
    db.pragma_update(None, "user_version", 12)?;
    let (store, ws) = open();
    assert_eq!(db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))?, SCHEMA_VERSION);
    assert_eq!(pending().expect("pending edit after upgrade"), intent);
    assert!(store.replica_active());
    assert_eq!(store.replica_pending()?.edits, 1);
    assert_eq!(pins.read()?, anchor);
    assert!(!store.sync_update_notice()?);
    assert_eq!(ws.spaces[0].id, "pending");
    Ok(())
}

#[test]
fn warm_writer_checks_rows_and_pin_after_another_connection_writes() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Connection::open(file.path())?;
    let other = Connection::open(file.path())?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let runtime = ReplicaRuntime::default();
    let open = || Replica::load_writer(&db, &pins, false, Some(&runtime));
    assert_eq!(open()?.pending(), 0);
    other.execute_batch(
        "CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END",
    )?;
    assert!(Replica::open(&other, &pins)?.queue(vec![edit("pending")], vec![]).is_err());
    other.execute_batch("DROP TRIGGER interrupt")?;
    assert_eq!(open()?.pending(), 1);
    let anchor = pins.read()?.unwrap();
    pins.compare_and_set(Some(&anchor), &[1])?;
    assert!(open().is_err());
    pins.compare_and_set(Some(&[1]), &anchor)?;
    assert_eq!(open()?.pending(), 1);
    other.execute("DELETE FROM sync_rows", [])?;
    assert!(open().is_err());
    Ok(())
}

#[test]
fn warm_writer_rejects_a_changed_descriptor_under_the_same_signed_root() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let runtime = ReplicaRuntime::default();
    let (mut head, dir, _) = initial();
    let id = [7; 32];
    let desc = |hash| crypto::item::descriptor([1; 16], [2; 16], hash, false);
    let mut tree = Tree::default();
    tree.set(id, Some(&desc([3; 32])))?;
    head.root = state_root(tree.root(), dir.base, &[]);
    let pin = StatePin::from_trusted(
        &encode(&head.sign(&A)?), vec![(public_key(&A), [1; 16])], &dir, head.signer,
    )?;
    let map = Map { items: BTreeMap::from([(id, desc([3; 32]))]), bitmap: vec![] };
    Replica::install(&db, &pins, pin, dir, map, State::default())?;
    let open = || Replica::load_writer(&db, &pins, false, Some(&runtime));
    let mut writer = open()?;
    writer.image.map.items.insert(id, desc([4; 32]));
    writer.persist(Change::Reset)?;
    assert_eq!(open().err().unwrap(), invalid("Invalid verified cache"));
    Ok(())
}

fn tree_builds() -> usize {
    crate::sync::catchup::continuity::TREE_BUILDS.with(|count| count.get())
}

fn map_pin(map: &Map, dir: &Directory, parent: Option<Digest>, revision: u64) -> Result<StatePin> {
    let mut tree = Tree::default();
    for (&id, desc) in &map.items {
        tree.set(id, Some(desc))?;
    }
    let (mut manifest, _, _) = initial();
    manifest.revision = revision;
    manifest.parent = parent;
    manifest.root = state_root(tree.root(), dir.base, &map.bitmap);
    manifest.transition = [11; 32];
    StatePin::from_trusted(
        &encode(&manifest.sign(&A)?),
        vec![(public_key(&A), [1; 16])],
        dir,
        manifest.signer,
    )
}

fn receive_map(mac: &mut Replica<'_>, map: Map, pin: StatePin, dir: &Directory) -> Result<()> {
    let old_state = mac.image.state.clone();
    let old_map = mac.image.map.clone();
    let target = HeadCut {
        revision: pin.manifest()?.revision,
        hash: pin.hash(),
        floor: pin.floor,
    };
    let candidate = continuity::verify(&pin, dir, continuity::Source::Pinned(map), &[], target)
        .map_err(|_| invalid("Invalid verified cache"))?;
    mac.image.map = candidate.map().clone();
    mac.cache = candidate.cache;
    mac.image.pin = candidate.pin;
    mac.persist_anchored(
        Change::Receive {
            rotated: false,
            state: &old_state,
            map: &old_map,
            released: BTreeSet::new(),
            local_deletions: BTreeMap::new(),
            foreign: BTreeSet::new(),
            removed: 0,
        },
        None,
        |_| Ok(()),
    )
}

fn changed_receive(mac: &mut Replica<'_>) -> Result<(Map, StatePin, Directory)> {
    let (_, dir, _) = initial();
    let mut map = mac.image.map.clone();
    map.items.insert(
        [7; 32],
        crypto::item::descriptor([1; 16], [2; 16], [3; 32], false),
    );
    let pin = map_pin(
        &map,
        &dir,
        Some(mac.image.pin.hash()),
        mac.image.pin.manifest()?.revision + 1,
    )?;
    Ok((map, pin, dir))
}

#[test]
fn receive_updates_the_stored_verified_map_without_rebuilding_the_tree() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let runtime = ReplicaRuntime::default();
    let open = || Replica::load_writer(&db, &pins, false, Some(&runtime));
    let mut mac = open()?;
    let (map, pin, dir) = changed_receive(&mut mac)?;
    receive_map(&mut mac, map.clone(), pin, &dir)?;
    drop(mac);
    let before = tree_builds();
    let reopened = open()?;
    assert_eq!(reopened.image.map, map);
    assert_eq!(tree_builds(), before);
    Ok(())
}

#[test]
fn interrupted_receive_leaves_the_verified_map_alone() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let runtime = ReplicaRuntime::default();
    let mut mac = Replica::load_writer(&db, &pins, false, Some(&runtime))?;
    let old_map = mac.image.map.clone();
    let (map, pin, dir) = changed_receive(&mut mac)?;
    db.execute_batch(
        "CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END",
    )?;
    assert!(receive_map(&mut mac, map.clone(), pin, &dir).is_err());
    let cached = runtime.verified.lock().unwrap().clone().unwrap();
    assert!(cached.matches(&old_map));
    assert!(!cached.matches(&map));
    Ok(())
}

struct LatePins {
    pins: Pins,
    reads: std::sync::atomic::AtomicUsize,
    pass: std::sync::atomic::AtomicUsize,
}
impl PinStorage for LatePins {
    fn read(&self) -> Result<Option<Vec<u8>>> {
        let reads = self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if reads > self.pass.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(Some(vec![1]));
        }
        self.pins.read()
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<()> {
        self.pins.compare_and_set(old, new)
    }
}

#[test]
fn pin_mismatch_receive_leaves_the_verified_map_alone() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let late = LatePins {
        pins: Pins::default(),
        reads: Default::default(),
        pass: usize::MAX.into(),
    };
    let (_, dir, pin) = initial();
    Replica::install(&db, &late, pin, dir, Map::default(), State::default())?;
    let runtime = ReplicaRuntime::default();
    late.reads.store(0, std::sync::atomic::Ordering::SeqCst);
    late.pass.store(1, std::sync::atomic::Ordering::SeqCst);
    let mut mac = Replica::load_writer(&db, &late, false, Some(&runtime))?;
    let old_map = mac.image.map.clone();
    let (map, pin, dir) = changed_receive(&mut mac)?;
    late.pass.store(2, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(
        receive_map(&mut mac, map.clone(), pin, &dir).err(),
        Some(crate::sync::Error::restored_writer())
    );
    let cached = runtime.verified.lock().unwrap().clone().unwrap();
    assert!(cached.matches(&old_map));
    assert!(!cached.matches(&map));
    Ok(())
}

#[test]
fn warm_writer_rejects_a_changed_bitmap_even_with_a_reused_tree() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let (_, base_dir, _) = initial();
    let id = [7; 32];
    let desc = crypto::item::descriptor([1; 16], [1; 16], [1; 32], false);
    let dir = Directory {
        base: base_dir.base,
        entries: vec![(id, desc.clone(), None)],
    };
    let old_map = Map {
        items: BTreeMap::from([(id, desc)]),
        bitmap: vec![0],
    };
    let old_pin = map_pin(&old_map, &dir, None, 1)?;
    let mut changed = old_map.clone();
    changed.bitmap = vec![128];
    let changed_pin = map_pin(&changed, &dir, None, 1)?;
    let target = HeadCut {
        revision: changed_pin.manifest()?.revision,
        hash: changed_pin.hash(),
        floor: changed_pin.floor,
    };
    let candidate = continuity::verify(
        &changed_pin,
        &dir,
        continuity::Source::Pinned(changed),
        &[],
        target,
    )
    .map_err(|_| invalid("Invalid verified cache"))?;
    Replica::install(&db, &pins, old_pin, dir, old_map, State::default())?;
    let mut writer = Replica::open(&db, &pins)?;
    writer.image.map.bitmap = vec![128];
    writer.persist(Change::Reset)?;
    drop(writer);
    let runtime = ReplicaRuntime::default();
    *runtime.verified.lock().unwrap() = Some(std::sync::Arc::new(candidate.cache));
    let before = tree_builds();
    assert_eq!(
        Replica::load_writer(&db, &pins, false, Some(&runtime)).err(),
        Some(invalid("Invalid verified cache"))
    );
    assert_eq!(tree_builds(), before);
    assert_eq!(
        Replica::open(&db, &pins).err(),
        Some(invalid("Invalid verified cache"))
    );
    assert_eq!(tree_builds(), before + 1);
    Ok(())
}

#[test]
fn only_the_previous_group_can_match_an_archived_tab_from_the_backup() -> Result<()> {
    let backup = tempfile::NamedTempFile::new()?;
    drop(crate::storage::Store::open(backup.path()).unwrap());
    let db = Connection::open(backup.path())?;
    let (state, _, id) = crate::sync::initial::retired_tab();
    let (_, directory, pin) = initial();
    let map = Map { items: BTreeMap::new(), bitmap: vec![] };
    Replica::install(&db, &Pins::default(), pin, directory, map.clone(), state.clone())?;
    assert!(crate::storage::load(&db)?.is_archived(&id));
    let client = Client::new(&Http, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let mut creator = Creator {
        pairing: None, pin, directory, map, state, group: [42; 16], client: &client,
    };
    let review = creator.preview(backup.path(), &Default::default())?;
    assert_eq!(review.mapping.id(&id), id);
    creator.group = [99; 16];
    let review = creator.preview(backup.path(), &Default::default())?;
    assert_ne!(review.mapping.id(&id), id);
    Ok(())
}

pub(super) struct Clocked;
impl Transport for Clocked {
    fn execute(&self, _: Request) -> Result<Response> {
        Ok(Response { status: 200, body: encode(&array([uint(NOW), bytes([43; 16])])) })
    }
}

struct RelayAhead(u64);
impl Transport for RelayAhead {
    fn execute(&self, _: Request) -> Result<Response> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        Ok(Response { status: 200, body: encode(&array([uint(now + self.0), bytes([43; 16])])) })
    }
}

#[test]
fn first_join_on_a_slow_mac_installs_the_approved_profile_of_a_large_space() -> Result<()> {
    use crate::sync::initial::{Choice, Choices, Resolution};
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let hour = 3_600_000;
    let mut shared = Workspace::default();
    shared.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    shared.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    shared.create_space("w", "Home", "home").unwrap();
    for n in 0..260 { shared.create_tab("w", &format!("https://{n}.test/")).unwrap(); }
    let mut local = on_another_mac(&shared);
    for at in shared.last_selected.values_mut() { *at = now - hour; }
    for at in local.last_selected.values_mut() { *at = now - 2 * hour; }
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &shared, 1, None)?;
    let dir = tempfile::tempdir()?;
    let (store, _) = crate::storage::Store::open_pinned(&dir.path().join("a.sqlite"), None, std::sync::Arc::new(Pins::default())).unwrap();
    store.write_confirmed(local.to_ops())?;
    let backup = dir.path().join("backup.sqlite");
    store.sync_backup(backup.clone())?;
    let relay = RelayAhead(2 * 3600);
    let client = Client::new(&relay, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let creator = Creator { pairing: None, pin, directory, map: Map::default(), state, group: [42; 16], client: &client };
    let choices = Choices {
        directories: BTreeMap::from([(crate::sync::wire::hex(&[4; 16]), "Recovered Profile".into())]),
        values: vec![Resolution { key: Key::v1("space", "home"), field: "profile".into(), choice: Choice::Local }],
        ..Default::default()
    };
    let preview = creator.preview(&backup, &choices)?;
    assert!(preview.ready(), "{:?}", preview.review()?);
    creator.install(&store, &backup, &choices, preview.approved_content)?;
    let home = store.replica_local()?.spaces.into_iter().find(|space| space.id == "home").unwrap();
    assert_eq!(home.profile.directory(), "Default");
    Ok(())
}

fn rejoin_after_backup(change: impl FnOnce(&mut Replica) -> Result<()>) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    drop(crate::storage::Store::open(&path).unwrap());
    let (state, _, id) = crate::sync::initial::retired_tab();
    let map = Map { items: BTreeMap::new(), bitmap: vec![] };
    {
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, map.clone(), state.clone())?;
        let mut mac = Replica::open(&db, &*pins)?;
        mac.image.removed = true;
        mac.image.notices.push(Notice::RestoreDiscarded {
            key: Key::v1("item", "x"), title: "t".into(), url: None, reason: RestoreLoss::RemoteDeletion,
        });
        mac.save()?;
    }
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    assert!(store.replica_retired()?);
    let backup = dir.path().join("backup.sqlite");
    store.sync_backup(backup.clone())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (m, directory, _) = initial();
    let other = public_key(&[46; 32]);
    let pin = StatePin::from_trusted(
        &encode(&m.sign(&A)?), vec![(public_key(&A), [1; 16]), (other, [2; 16])], &directory, digest(&other),
    )?;
    let creator = Creator {
        pairing: None, pin, directory, map, state, group: [42; 16], client: &client,
    };
    let choices = Default::default();
    let approval = creator.preview(&backup, &choices)?.approved_content;
    store.with_replica(change)?;
    assert!(store.replica_backup_matches(&backup)?);
    let result = creator.install_as(&store, &backup, &choices, approval, Some(&[]));
    assert!(store.replica_local()?.is_archived(&id));
    result
}

#[test]
fn rejoin_after_dismissing_a_restore_notice_keeps_the_approval() -> Result<()> {
    rejoin_after_backup(|mac| mac.dismiss_restores(mac.restore_offset(), 1))
}

#[test]
fn rejoin_after_the_previous_state_changes_requires_new_approval() {
    let result = rejoin_after_backup(|mac| {
        mac.image.state.high_water.counter += 1;
        mac.save()
    });
    assert_eq!(result, Err(crate::storage::StoreError::join_changed()));
}

#[test]
fn installing_a_backup_with_a_previous_state_over_a_fresh_store_requires_new_approval() -> Result<()> {
    let backup_dir = tempfile::tempdir()?;
    let backup = backup_dir.path().join("backup.sqlite");
    drop(crate::storage::Store::open(&backup).unwrap());
    let (state, _, _) = crate::sync::initial::retired_tab();
    let (_, directory, pin) = initial();
    let map = Map { items: BTreeMap::new(), bitmap: vec![] };
    {
        let db = Connection::open(&backup)?;
        Replica::install(&db, &Pins::default(), pin, directory, map.clone(), state.clone())?;
    }
    let backup_workspace = crate::storage::load(&Connection::open(&backup)?)?;
    let target_dir = tempfile::tempdir()?;
    let target_path = target_dir.path().join("local.sqlite");
    let (store, _) = crate::storage::Store::open_pinned(&target_path, None, std::sync::Arc::new(Pins::default())).unwrap();
    store.write_confirmed(backup_workspace.to_ops())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let creator = Creator {
        pairing: None, pin, directory, map, state, group: [42; 16], client: &client,
    };
    let choices = Default::default();
    let approval = creator.preview(&backup, &choices)?.approved_content;
    let result = creator.install_as(&store, &backup, &choices, approval, Some(&[]));
    assert_eq!(result, Err(crate::storage::StoreError::join_changed()));
    Ok(())
}

fn rejoin_workspace() -> Workspace {
    let mut shared = Workspace::default();
    shared.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    shared.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    shared.create_space("w", "Home", "home").unwrap();
    shared.create_space("w", "Extra", "extra").unwrap();
    shared.create_tab("w", "https://rejoin.test/").unwrap();
    shared
}

fn publish_rejoin(state: &mut State, before: &Workspace, after: &Workspace, seq: u64, retained: Option<&str>) -> Result<()> {
    use crate::sync::initial::{publication_operations, remote_records};
    let device = [1; 32];
    let clock = Clock { millis: seq, counter: 0, device };
    let current = remote_records(state);
    let mut ops = changes(before, after, &BTreeSet::new(), None)?.unwrap().ops;
    if let Some(id) = retained {
        let tab = ops.iter_mut().find(|op| op.key == Key::v1("item", id)).unwrap();
        let mut body: records::ItemBody = serde_json::from_slice(tab.body.as_ref().unwrap())?;
        body.retention = Some(NOW * 1000 - 364 * 86_400_000);
        tab.body = Some(serde_json::to_vec(&body)?);
    }
    let mut fields = vec![];
    for op in publication_operations(ops, &current, clock)? {
        fields.extend(records::expand(&op, current.get(&op.key).map(Vec::as_slice))?);
    }
    state.merge_verified(Dot { epoch: 1, device, seq }.into(), &[], clock, fields)
}

fn install_rejoin(
    store: &crate::storage::Store,
    dir: &std::path::Path,
    map: Map,
    state: State,
    mut choices: crate::sync::initial::Choices,
) -> Result<crate::sync::initial::Preview> {
    let backup = dir.join("backup.sqlite");
    store.sync_backup(backup.clone())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (m, directory, _) = initial();
    let other = public_key(&[46; 32]);
    let pin = StatePin::from_trusted(
        &encode(&m.sign(&A)?), vec![(public_key(&A), [1; 16]), (other, [2; 16])], &directory, digest(&other),
    )?;
    let creator = Creator { pairing: None, pin, directory, map, state, group: [42; 16], client: &client };
    let answers = std::mem::take(&mut choices.values);
    if !answers.is_empty() {
        choices = creator.preview(&backup, &choices)?.choices;
        choices.values = answers;
    }
    let preview = creator.preview(&backup, &choices)?;
    assert!(preview.ready(), "{:?}", preview.review()?);
    creator.install_as(store, &backup, &choices, preview.approved_content, Some(&[]))?;
    Ok(preview)
}

#[test]
fn repair_keeps_private_rows_through_retry_and_rejoin() -> Result<()> {
    use crate::storage::Store;
    use crate::sync::store::local_keys;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(first_join_workspace().to_ops())?;
    let mut choices = crate::sync::initial::Choices::default();
    choices.keep_local.extend([Key::v1("space", "home"), Key::v1("item", "folder"), Key::v1("item", "one")]);
    let first = install_rejoin(&store, dir.path(), Map::default(), State::default(), choices)?;
    let tab = Key::v1("item", &first.mapping.id("one"));
    drop(store);
    let db = Connection::open(&path)?;
    db.execute_batch("UPDATE sync_replica SET image=x'ff';
        INSERT INTO sync_local_key VALUES ('item','gone');
        CREATE TRIGGER interrupt BEFORE DELETE ON sync_pair_anchor BEGIN SELECT RAISE(ABORT,'stop'); END;
        INSERT INTO sync_pair_anchor VALUES (x'01',x'02',x'03');")?;
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    assert_eq!(store.replica_damage(None)?, Some(LocalDamage::State));
    assert!(store.repair_replica(None, LocalDamage::State).is_err());
    assert!(local_keys(&db)?.contains(&tab));
    db.execute_batch("DROP TRIGGER interrupt")?;
    assert!(store.repair_replica(None, LocalDamage::State)?);
    drop(store);
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    assert_eq!(local_keys(&db)?, first.local_only);
    assert!(store.repair_replica(None, LocalDamage::State)?);
    *pins.0.lock().unwrap() = None;
    let preflight = store.creation_preflight(None, &Default::default())?;
    assert_eq!(preflight.choices.keep_local, first.local_only);
    let backup = dir.path().join("review.sqlite");
    store.sync_backup(backup.clone())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let creator = Creator { pairing: None, pin, directory, map: Map::default(), state: State::default(), group: [42; 16], client: &client };
    let review = creator.preview(&backup, &Default::default())?;
    assert_eq!(review.choices.keep_local, first.local_only);
    assert_eq!(review.review()?["saved_local"].as_array().unwrap().len(), 3);
    let info = review.review()?;
    let rows = info["local_rows"].as_array().unwrap();
    assert!(rows.iter().any(|r| r["url"] == "https://spec.test/" && r["kept"] == true));
    assert!(rows.iter().any(|r| r["url"] == "https://one.test/" && r["kept"] == true));
    assert_eq!(review.added.iter().filter(|key| key.kind == "item").count(), 1);
    let mut choices = review.choices;
    assert!(choices.keep_local.remove(&tab));
    let shared = creator.preview(&backup, &choices)?;
    assert!(shared.added.contains(&tab));
    let there = published_join(State::default(), &Workspace::default(), &shared)?;
    let sent = crate::sync::initial::remote_records(&there);
    assert!(sent.values().any(|raw| String::from_utf8_lossy(raw).contains("one.test")));
    assert!(sent.values().all(|raw| !String::from_utf8_lossy(raw).contains("spec.test")));
    creator.install(&store, &backup, &choices, shared.approved_content)?;
    assert_eq!(local_keys(&db)?, shared.local_only);
    Ok(())
}

#[test]
fn repair_keeps_the_private_tab_when_the_replica_survives() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(first_join_workspace().to_ops())?;
    let mut choices = crate::sync::initial::Choices::default();
    choices.keep_local.insert(Key::v1("item", "one"));
    let first = install_rejoin(&store, dir.path(), Map::default(), State::default(), choices)?;
    let writer = store.with_replica(|mac| Ok(mac.image.pin.stored.local))?;
    drop(store);
    let db = Connection::open(&path)?;
    db.execute("UPDATE sync_replica SET anchor=x'ff'", [])?;
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    db.execute("INSERT INTO sync_local_key VALUES ('item','gone')", [])?;
    for (damage, credential) in [(LocalDamage::Position, Some(writer)), (LocalDamage::Membership, None)] {
        assert_eq!(store.replica_damage(credential)?, Some(damage));
        store.repair_replica(credential, damage)?;
        assert!(store.replica_active());
        let mut expected = first.local_only.clone();
        if damage == LocalDamage::Position { expected.insert(Key::v1("item", "gone")); }
        assert_eq!(super::super::store::local_keys(&db)?, expected);
        assert_eq!(store.creation_preflight(None, &Default::default())?.choices.keep_local, first.local_only);
    }
    Ok(())
}

#[test]
fn repair_keeps_exclusions_when_an_interrupted_pairing_is_cancelled() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    store.write_confirmed(first_join_workspace().to_ops())?;
    let db = Connection::open(&path)?;
    db.execute_batch("INSERT INTO sync_local_key VALUES ('item','one');
        INSERT INTO legacy_sync_notice VALUES (1);
        CREATE TRIGGER interrupt BEFORE DELETE ON legacy_sync_notice BEGIN SELECT RAISE(ABORT,'stop'); END;")?;
    assert!(install_rejoin(&store, dir.path(), Map::default(), State::default(), Default::default()).is_err());
    let device = store.pending_replica_installation()?.unwrap();
    store.cancel_replica_pairing(device)?;
    store.cancel_replica_pairing(device)?;
    let review = store.creation_preflight(None, &Default::default())?;
    assert_eq!(review.choices.keep_local.len(), 1);
    assert_eq!(review.added.iter().filter(|key| key.kind == "item").count(), 3);
    Ok(())
}

#[test]
fn repair_shows_private_choices_when_exclusions_are_unreadable() -> Result<()> {
    for corruption in [
        "INSERT INTO sync_local_key VALUES ('item',x'ff')",
        "INSERT INTO sync_local_key VALUES (CAST(x'ff' AS TEXT),'one')",
        "INSERT INTO sync_local_key VALUES ('unknown','one')",
        "INSERT INTO sync_local_key VALUES ('item','')",
        "DROP TABLE sync_local_key",
    ] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.sqlite");
        let pins = std::sync::Arc::new(Pins::default());
        let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
        store.write_confirmed(first_join_workspace().to_ops())?;
        *pins.0.lock().unwrap() = Some(vec![1]);
        Connection::open(&path)?.execute(corruption, [])?;
        assert!(store.repair_replica(None, LocalDamage::State)?);
        assert!(store.repair_replica(None, LocalDamage::State)?);
        *pins.0.lock().unwrap() = None;
        let review = store.creation_preflight(None, &Default::default())?;
        assert!(!review.added.iter().any(|key| matches!(key.kind.as_str(), "item" | "space")));
        assert!(review.review()?["saved_local"].as_array().unwrap().iter().any(|row| row["key"]["id"] == "extra"));
        let mut choices = review.choices;
        assert!(choices.keep_local.remove(&Key::v1("space", "extra")));
        let next = store.creation_preflight(None, &choices)?;
        assert!(next.review()?["saved_local"].as_array().unwrap().iter().any(|row| row["key"]["id"] == "one"));
        assert!(!next.added.iter().any(|key| key.kind == "item"));
    }
    Ok(())
}

#[test]
fn rejoin_keeps_private_rows_until_included_again() -> Result<()> {
    use crate::sync::store::local_keys;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(first_join_workspace().to_ops())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let make = |group| {
        let (_, directory, pin) = initial();
        Creator { pairing: None, pin, directory, map: Map::default(), state: State::default(), group, client: &client }
    };
    let mut choices = crate::sync::initial::Choices::default();
    choices.keep_local.extend([Key::v1("space", "home"), Key::v1("item", "folder"), Key::v1("item", "one")]);
    let first = dir.path().join("first.sqlite");
    store.sync_backup(first.clone())?;
    let preview = make([42; 16]).preview(&first, &choices)?;
    make([42; 16]).install(&store, &first, &choices, preview.approved_content)?;
    drop(store);
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    store.with_replica(|mac| {
        mac.image.removed = true;
        mac.save()
    })?;
    let db = Connection::open(&path)?;
    db.execute("INSERT INTO sync_local_key VALUES ('item','gone')", [])?;
    let backup = dir.path().join("review.sqlite");
    store.sync_backup(backup.clone())?;
    let tab = Key::v1("item", &preview.mapping.id("one"));
    for group in [[42; 16], [99; 16]] {
        let creator = make(group);
        let review = creator.preview(&backup, &Default::default())?;
        assert!(review.ready());
        assert_eq!(review.choices.keep_local, preview.local_only);
        let info = review.review()?;
        assert!(info["summary"].to_string().contains("Keep on This Mac"));
        assert_eq!(info["saved_local"].as_array().unwrap().len(), 3);
        assert!(info["saved_local"].as_array().unwrap().iter().any(|r| r["key"]["id"] == tab.id));
        assert!(review.added.contains(&Key::v1("item", "two")));
        assert_eq!(review.added.iter().filter(|k| k.kind == "item").count(), 1);
        assert!(!review.added.contains(&tab));
        assert_eq!(creator.preview(&backup, &review.choices)?.approved_content, review.approved_content);
    }
    let mut choices = make([42; 16]).preview(&backup, &Default::default())?.choices;
    let mut folder = choices.clone();
    assert!(folder.keep_local.remove(&Key::v1("item", &preview.mapping.id("folder"))));
    let review = make([42; 16]).preview(&backup, &folder)?;
    assert!(review.added.contains(&Key::v1("item", &preview.mapping.id("folder"))));
    assert!(!review.added.contains(&Key::v1("item", &preview.mapping.id("spec"))));
    assert_eq!(review.review()?["saved_local"].as_array().unwrap().len(), 4);
    assert!(choices.keep_local.remove(&tab));
    let shared = make([42; 16]).preview(&backup, &choices)?;
    assert!(shared.added.contains(&tab));
    assert!(!make([99; 16]).preview(&backup, &choices)?.added.contains(&tab));
    store.cancel_replica_pairing([8; 32])?;
    assert!(local_keys(&db)?.contains(&tab));
    assert!(store.replica_backup_matches(&backup)?);
    db.execute("INSERT INTO sync_local_key VALUES ('item','two')", [])?;
    assert!(!store.replica_backup_matches(&backup)?);
    let refreshed = dir.path().join("refreshed.sqlite");
    store.sync_backup(refreshed.clone())?;
    let mut retry = make([42; 16]).preview(&refreshed, &choices)?;
    assert!(!retry.added.iter().any(|k| k.kind == "item"));
    assert!(retry.choices.keep_local.remove(&tab));
    let installed = install_rejoin(&store, dir.path(), Map::default(), State::default(), retry.choices)?;
    assert!(installed.added.contains(&tab));
    assert_eq!(local_keys(&db)?, installed.local_only);
    assert_eq!(installed.local_only.len(), 4);
    Ok(())
}

#[test]
fn a_tab_included_again_stays_included_after_another_tab_changes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let (store, _) = crate::storage::Store::open_pinned(&path, None, std::sync::Arc::new(Pins::default())).unwrap();
    store.write_confirmed(first_join_workspace().to_ops())?;
    Connection::open(&path)?.execute("INSERT INTO sync_local_key VALUES ('item','one')", [])?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let creator = Creator { pairing: None, pin, directory, map: Map::default(), state: State::default(), group: [42; 16], client: &client };
    let backup = dir.path().join("before.sqlite");
    store.sync_backup(backup.clone())?;
    let mut choices = creator.preview(&backup, &Default::default())?.choices;
    let one = Key::v1("item", "one");
    assert!(choices.keep_local.remove(&one));
    let shared = creator.preview(&backup, &choices)?;
    assert!(shared.added.contains(&one));
    let mut local = store.replica_local()?;
    store.write_confirmed(local.set_tab_url("two", "https://two.test/next").unwrap())?;
    assert!(!store.replica_backup_matches(&backup)?);
    let refreshed = dir.path().join("after.sqlite");
    store.sync_backup(refreshed.clone())?;
    assert!(creator.preview(&refreshed, &shared.choices)?.added.contains(&one));
    store.write_confirmed(local.create_tab("w", "https://new.test/").unwrap())?;
    let more = dir.path().join("more.sqlite");
    store.sync_backup(more.clone())?;
    let next = creator.preview(&more, &shared.choices)?;
    assert!(next.added.contains(&one));
    assert_ne!(next.approved_content, shared.approved_content);
    store.write_confirmed(local.archive_item("one").unwrap())?;
    store.write_confirmed(local.delete_archive_item("one").unwrap())?;
    let gone = dir.path().join("gone.sqlite");
    store.sync_backup(gone.clone())?;
    let next = creator.preview(&gone, &next.choices)?;
    assert!(!next.added.contains(&one));
    assert!(next.review()?["saved_local"].as_array().unwrap().is_empty());
    assert!(creator.preview(&more, &next.choices)?.choices.keep_local.contains(&one));
    Ok(())
}

#[test]
fn rejoin_offers_saved_rules_and_settings_under_their_review_names() -> Result<()> {
    use crate::model::{ArchiveAfter, Profile, Theme};
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    use crate::sync::initial::review_workspace;
    let mut local = first_join_workspace();
    let destination = Destination::Space(SpaceTarget::Space("home".into()));
    local.add_rule(Rule {
        id: "rule".into(), profile: Profile::Default, destination: destination.clone(),
        conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "probe.test".into() }],
    }).unwrap();
    local.set_default_destination(destination).unwrap();
    local.settings.theme = Theme::Dark;
    local.set_archive_after(Profile::Default, ArchiveAfter::Days7);
    let rows = [
        (Key::v1("routing_rule", "rule"), "link rule probe.test"),
        (Key::v1("routing_default", "workspace"), "Default link destination"),
        (Key::v1("settings", "workspace"), "Settings"),
        (Key::v1("archive_after", &"04".repeat(16)), "Archive Today tabs in Home"),
    ];
    let saved = rows.iter().map(|(key, _)| key.clone()).collect::<BTreeSet<_>>();
    let review = |choices: &_| review_workspace([42; 16], &local, choices, &State::default(), None, saved.clone());
    let preview = review(&Default::default())?;
    let info = preview.review()?;
    let mut choices = preview.choices;
    for (key, name) in rows {
        assert!(info["saved_local"].as_array().unwrap().contains(&serde_json::json!({"key": key, "name": name})), "{info}");
        assert!(choices.keep_local.remove(&key));
        assert!(review(&choices)?.added.contains(&key));
    }
    Ok(())
}

#[test]
fn changing_the_profile_match_requires_including_a_tab_again() -> Result<()> {
    use crate::sync::initial::review_workspace;
    let local = first_join_workspace();
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &on_another_mac(&rejoin_workspace()), 1, None)?;
    let tab = Key::v1("item", "one");
    let review = |choices: &_| review_workspace([42; 16], &local, choices, &state, None, BTreeSet::from([tab.clone()]));
    let mut choices = review(&Default::default())?.choices;
    assert!(choices.keep_local.remove(&tab));
    assert!(review(&choices)?.added.contains(&tab));
    choices.profiles.insert("04".repeat(16), "05".repeat(16));
    assert!(review(&choices)?.choices.keep_local.contains(&tab));
    Ok(())
}

#[test]
fn rejoining_keeps_the_shared_pane_beside_a_private_pane_in_sync() -> Result<()> {
    let mut local = first_join_workspace();
    with_split(&mut local);
    let mut shared = local.clone();
    shared.items.remove("one");
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &shared, 1, None)?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    for state in [state, State::default()] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.sqlite");
        let (store, _) = crate::storage::Store::open_pinned(&path, None, std::sync::Arc::new(Pins::default())).unwrap();
        store.write_confirmed(local.to_ops())?;
        let db = Connection::open(&path)?;
        db.execute("INSERT INTO sync_local_key VALUES ('item','one')", [])?;
        let backup = dir.path().join("before.sqlite");
        store.sync_backup(backup.clone())?;
        let (_, directory, pin) = initial();
        let creator = Creator { pairing: None, pin, directory, map: Map::default(), state, group: [42; 16], client: &client };
        let preview = creator.preview(&backup, &Default::default())?;
        assert!(preview.ready());
        let private = preview.mapping.id("one");
        assert_eq!(preview.local_only, BTreeSet::from([Key::v1("item", &private)]), "{}", preview.review()?["summary"]);
        assert!(preview.batches.iter().flatten().all(|op| !op.key.id.contains(&private)
            && !op.body.as_ref().is_some_and(|raw| String::from_utf8_lossy(raw).contains(&private))));
        let approval = preview.approved_content;
        creator.install(&store, &backup, &Default::default(), approval)?;
        let after = store.replica_local()?;
        assert_eq!(after.children("split").iter().map(|item| &item.id).collect::<BTreeSet<_>>(), BTreeSet::from([&private, &"two".to_owned()]));
        assert!(!super::super::store::local_keys(&db)?.contains(&Key::v1("item", "two")));
    }
    Ok(())
}

#[test]
fn rejoin_keeps_pane_order_and_relative_widths_on_both_macs() -> Result<()> {
    for resize in [false, true] {
        rejoin_private_pane(resize)?;
    }
    Ok(())
}

fn rejoin_private_pane(resize: bool) -> Result<()> {
    use crate::sync::initial::{Choice, Choices, Resolution};
    let mut shared = first_join_workspace();
    with_split(&mut shared);
    let mut choices = Choices::default();
    if resize {
        choices.values.push(Resolution { key: Key::v1("item", "split"), field: "kind".into(), choice: Choice::Local });
    } else {
        shared.set_split_factors("split", vec![("one".into(), 1.0), ("two".into(), 3.0)]).unwrap();
    }
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &shared, 1, None)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(shared.to_ops())?;
    let db = Connection::open(&path)?;
    let (_, directory, pin) = initial();
    Replica::install(&db, &*pins, pin, directory, Map::default(), state.clone())?;
    let (store, mut local) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    let (ops, added) = local.add_split_pane("one", crate::model::SplitSide::Right).unwrap();
    db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&added.pane])?;
    store.write_confirmed(ops)?;
    store.write_confirmed(local.set_split_factors("split", vec![
        ("one".into(), 1.0), (added.pane.clone(), 4.0), ("two".into(), 3.0),
    ]).unwrap())?;
    store.with_replica(|mac| {
        mac.image.removed = true;
        mac.save()
    })?;
    let preview = install_rejoin(&store, dir.path(), Map::default(), state.clone(), choices)?;
    let here = store.replica_local()?;
    let private = preview.mapping.id(&added.pane);
    assert!(preview.batches.iter().flatten().filter_map(|op| op.body.as_ref()).all(|raw| {
        let body = String::from_utf8_lossy(raw);
        !body.contains(&private) && !body.contains(&added.pane)
    }));
    assert_eq!(here.split_factors("split").unwrap(), [("one".into(), 0.125), (private, 0.5), ("two".into(), 0.375)]);
    let there = published_join(state, &shared, &preview)?.workspace(&shared)?;
    assert_eq!(there.split_factors("split").unwrap(), [("one".into(), 0.25), ("two".into(), 0.75)]);
    assert_eq!(pages(&there, false), pages(&shared, false));
    Ok(())
}

#[test]
fn rejoin_purges_a_deleted_tab_before_collection() -> Result<()> {
    rejoin_deleted_tab(false, false)
}

#[test]
fn rejoin_purges_a_deleted_tab_after_collection() -> Result<()> {
    rejoin_deleted_tab(true, false)
}

#[test]
fn interrupted_rejoin_keeps_the_purge_after_collection() -> Result<()> {
    rejoin_deleted_tab(true, true)
}

fn rejoin_deleted_tab(collected: bool, interrupt: bool) -> Result<()> {
    let mut base = rejoin_workspace();
    let gone = base.selected("w").unwrap().to_owned();
    base.create_tab("w", "https://edited.test/").unwrap();
    let edited = base.selected("w").unwrap().to_owned();
    base.create_tab("w", "https://archived.test/").unwrap();
    let archived = base.selected("w").unwrap().to_owned();
    base.create_tab("w", "https://recreated.test/").unwrap();
    let recreated = base.selected("w").unwrap().to_owned();
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &base, 1, None)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(base.to_ops())?;
    let db = Connection::open(&path)?;
    let (_, directory, pin) = initial();
    Replica::install(&db, &*pins, pin, directory, Map::default(), state.clone())?;
    let (store, mut local) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(local.rename_tab(&edited, "Unsent").unwrap())?;
    store.write_confirmed(local.create_tab("w", "https://local.test/").unwrap())?;
    let excluded = local.selected("w").unwrap().to_owned();
    let mut choices = crate::sync::initial::Choices::default();
    if interrupt {
        db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&excluded])?;
    } else {
        choices.keep_local.insert(Key::v1("item", &excluded));
    }
    store.with_replica(|mac| {
        mac.image.removed = true;
        mac.save()
    })?;
    let mut shared = base.clone();
    for id in [&gone, &edited, &archived, &recreated] {
        shared.archive_item(id).unwrap();
    }
    shared.delete_archive_item(&gone).unwrap();
    shared.delete_archive_item(&edited).unwrap();
    shared.delete_archive_item(&recreated).unwrap();
    publish_rejoin(&mut state, &base, &shared, 2, None)?;
    state.replace_verified(vec![], "item", &recreated)?;
    let before = shared.clone();
    shared.items.insert(recreated.clone(), base.items[&recreated].clone());
    publish_rejoin(&mut state, &before, &shared, 3, None)?;
    if collected {
        for id in [&gone, &edited] { state.replace_verified(vec![], "item", id)?; }
    }
    if interrupt {
        db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            BEGIN SELECT RAISE(ABORT, 'interrupted'); END")?;
    }
    let result = install_rejoin(&store, dir.path(), Map::default(), state, choices);
    if interrupt {
        assert!(result.err().unwrap().0.contains("interrupted"));
        db.execute_batch("DROP TRIGGER interrupt")?;
    } else {
        result?;
    }
    drop(store);
    let view = Replica::open(&db, &*pins)?.local_workspace()?;
    assert!(!view.items.contains_key(&gone));
    assert!(view.items.values().any(|item| item.title.as_deref() == Some("Unsent")));
    assert!(view.is_archived(&archived));
    assert!(view.items.contains_key(&recreated));
    let local_only = view.selected("w").unwrap();
    assert_ne!(local_only, excluded);
    assert!(super::super::store::local_keys(&db)?.contains(&Key::v1("item", local_only)));
    assert_eq!(view.history_purges.len(), 2);
    for expected in [&gone, &archived] {
        assert!(view.history_purges.values().any(|(profile, id, cutoff)|
            *profile == crate::model::Profile::Default && id == expected
                && *cutoff > base.items[expected].lifecycle_changed_at));
    }
    Ok(())
}

#[test]
fn rejoin_keeps_the_history_of_a_deleted_tab_that_stays_on_this_mac() -> Result<()> {
    for (collected, saved) in [(false, false), (true, false), (false, true), (true, true)] {
        let base = rejoin_workspace();
        let tab = base.selected("w").unwrap();
        let mut state = State::default();
        publish_rejoin(&mut state, &Workspace::default(), &base, 1, None)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.sqlite");
        let pins = std::sync::Arc::new(Pins::default());
        crate::storage::Store::open(&path).unwrap().0.write_confirmed(base.to_ops())?;
        let (_, directory, pin) = initial();
        Replica::install(&Connection::open(&path)?, &*pins, pin, directory, Map::default(), state.clone())?;
        let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
        store.with_replica(|mac| {
            mac.image.removed = true;
            mac.save()
        })?;
        let mut shared = base.clone();
        shared.archive_item(tab).unwrap();
        shared.delete_archive_item(tab).unwrap();
        publish_rejoin(&mut state, &base, &shared, 2, None)?;
        if collected { state.replace_verified(vec![], "item", tab)?; }
        let mut choices = crate::sync::initial::Choices::default();
        if saved {
            Connection::open(&path)?.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [tab])?;
        } else {
            choices.keep_local.insert(Key::v1("item", tab));
        }
        let preview = install_rejoin(&store, dir.path(), Map::default(), state, choices)?;
        let view = store.replica_local()?;
        let kept = preview.mapping.id(tab);
        assert_ne!(kept, tab);
        assert!(view.items.contains_key(&kept));
        assert!(view.history_purges.is_empty());
    }
    Ok(())
}

#[test]
fn rejoin_keeps_the_active_pane_when_its_neighbor_closes() -> Result<()> {
    rejoin_selection(true)
}

#[test]
fn rejoin_follows_the_active_tab_out_of_a_deleted_space() -> Result<()> {
    rejoin_selection(false)
}

fn rejoin_selection(split: bool) -> Result<()> {
    let mut base = rejoin_workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let active = if split {
        base.add_split_pane(&tab, crate::model::SplitSide::Right).unwrap().1.pane
    } else {
        tab.clone()
    };
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &base, 1, None)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(base.to_ops())?;
    {
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), state.clone())?;
    }
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    let at = 1_999_999_980_000;
    store.write_confirmed(store.replica_local()?.select_item_at("w", &active, at).unwrap())?;
    store.with_replica(|mac| {
        mac.image.removed = true;
        mac.save()
    })?;
    let mut shared = base.clone();
    if split {
        shared.archive_item(&tab).unwrap();
    } else {
        shared.move_item(&tab, "home:today", 0, false).unwrap();
        shared.delete_space("extra").unwrap();
    }
    publish_rejoin(&mut state, &base, &shared, 2, None)?;
    install_rejoin(&store, dir.path(), Map::default(), state, Default::default())?;
    let view = store.replica_local()?;
    assert_eq!(view.selected("w"), Some(active.as_str()));
    assert!(view.history_purges.is_empty());
    assert_eq!(view.last_selected.get(&active), Some(&at));
    assert_eq!(view.windows["w"].shown_space.as_deref(), Some(if split { "extra" } else { "home" }));
    Ok(())
}

#[test]
fn rejoin_reordering_a_folder_does_not_restore_a_deleted_pane() -> Result<()> {
    use crate::sync::initial::{Choice, Resolution, replica_preview};
    let mut base = rejoin_workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, crate::model::SplitSide::Right).unwrap().1;
    base.create_folder("folder", "Folder", "extra:pinned", 0, &[split.split]).unwrap();
    base.create_tab("w", "https://other.test/").unwrap();
    let other = base.selected("w").unwrap().to_owned();
    base.move_item(&other, "extra:pinned", 1, false).unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    let mut shared = base.clone();
    shared.archive_item(&tab).unwrap();
    shared.delete_archive_item(&tab).unwrap();
    let mut remote = prior.clone();
    publish_rejoin(&mut remote, &base, &shared, 2, None)?;
    base.move_item("folder", "extra:pinned", 1, false).unwrap();
    let preview = |choices: &_| replica_preview([1; 16], &base, choices, &remote, Some(&prior));
    let mut choices = preview(&Default::default())?.choices;
    choices.values.push(Resolution {
        key: Key::v1("item", "folder"), field: "membership".into(), choice: Choice::Local,
    });
    let review = preview(&choices)?;
    assert!(review.ready());
    assert!(!review.added.contains(&Key::v1("item", &review.mapping.id(&tab))));
    Ok(())
}

fn rejoin_tab(delete: bool, restore: bool) -> Result<()> {
    let mut shared = rejoin_workspace();
    let id = shared.selected("w").unwrap().to_owned();
    if restore { shared.archive_item(&id).unwrap(); }
    let folder_child = (!delete).then(|| {
        shared.create_tab("w", "https://folder.test/").unwrap();
        let child = shared.selected("w").unwrap().to_owned();
        shared.create_folder("folder", "Folder", "extra:pinned", 0, std::slice::from_ref(&child)).unwrap();
        child
    });
    let nested = (delete && restore).then(|| {
        shared.create_tab("w", "https://already-archived.test/").unwrap();
        let archived = shared.selected("w").unwrap().to_owned();
        shared.archive_item(&archived).unwrap();
        shared.create_tab("w", "https://inside.test/").unwrap();
        let inside = shared.selected("w").unwrap().to_owned();
        shared.create_folder("folder", "Folder", "extra:pinned", 0, std::slice::from_ref(&inside)).unwrap();
        shared.create_tab("w", "https://pane.test/").unwrap();
        let pane = shared.selected("w").unwrap().to_owned();
        let (_, split) = shared.add_split_pane(&pane, crate::model::SplitSide::Right).unwrap();
        shared.create_tab("w", "https://renamed.test/").unwrap();
        (inside, pane, split, shared.selected("w").unwrap().to_owned(), archived)
    });
    let mut state = State::default();
    publish_rejoin(&mut state, &Workspace::default(), &shared, 1, restore.then_some(&id))?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(shared.to_ops())?;
    let map = Map::default();
    {
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, map.clone(), state.clone())?;
    }
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    let mut local = store.replica_local()?;
    let before = shared.clone();
    if delete {
        shared.delete_space("extra").unwrap();
    } else {
        shared.delete_folder("folder").unwrap();
    }
    publish_rejoin(&mut state, &before, &shared, 2, None)?;
    if restore {
        store.write_confirmed(local.restore_item("w", &id).unwrap())?;
    }
    let extra = if let Some((_, _, _, renamed, _)) = &nested {
        store.write_confirmed(local.rename_tab(renamed, "Edited").unwrap())?;
        store.write_confirmed(local.create_tab("w", "https://new.test/").unwrap())?;
        Some(local.selected("w").unwrap().to_owned())
    } else { None };
    store.with_replica(|mac| {
        if restore { assert!(!mac.image.queue.is_empty()); }
        mac.image.removed = true;
        mac.save()
    })?;
    drop(store);
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    assert!(store.replica_retired()?);
    let preview = install_rejoin(&store, dir.path(), map, state, Default::default())?;
    let view = store.replica_local()?;
    view.check_tree().unwrap();
    if restore {
        let after = NOW * 1000 + 2 * 86_400_000;
        let retention = store.with_replica(|mac| mac.archive_retention(&view, after))?;
        assert_eq!(retention.deadlines.get(&id), None);
        let projected = records::project(&view)?;
        for op in preview.batches.iter().flatten().filter(|op| op.key.kind == "item") {
            let mut expected: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            let actual: records::ItemBody = serde_json::from_slice(&projected[&op.key])?;
            expected.membership.hlc = actual.membership.hlc.clone();
            expected.retention = None;
            assert_eq!(actual, expected);
        }
    }
    assert_eq!(view.spaces.len(), shared.spaces.len());
    assert!(view.items.contains_key(&id));
    assert_eq!(view.is_archived(&id), delete);
    if delete {
        assert_eq!(view.selected("w"), None);
        assert_ne!(view.windows["w"].shown_space.as_deref(), Some("extra"));
    }
    if let Some(child) = folder_child {
        assert!(!view.items.contains_key("folder"));
        assert!(view.is_archived(&child));
    }
    let count = if nested.is_some() { 9 } else { 2 };
    let review = preview.review()?;
    let expected = format!("Remove or archive on this Mac · {count}");
    assert!(review["summary"].as_array().unwrap().iter().any(|row| row == &expected));
    if let Some((inside, pane, split, renamed, archived)) = nested {
        for item in [archived, inside, pane, split.split, split.pane, renamed.clone(), extra.unwrap()] {
            assert!(view.items.contains_key(&item) && view.is_archived(&item), "{item}");
        }
        assert_eq!(view.items[&renamed].title.as_deref(), Some("Edited"));
    }
    assert_eq!(view.items.values().filter(|i| matches!(i.kind, crate::model::ItemKind::Tab { .. })).count(), if delete && restore { 7 } else if delete { 1 } else { 2 });
    Ok(())
}

#[test]
fn rejoin_skips_a_deleted_space_and_its_unchanged_tab() -> Result<()> {
    rejoin_tab(true, false)
}

#[test]
fn rejoin_keeps_an_unsent_restore_in_a_surviving_space() -> Result<()> {
    rejoin_tab(false, true)
}

#[test]
fn rejoin_archives_unsent_edits_in_a_deleted_space() -> Result<()> {
    rejoin_tab(true, true)
}

#[test]
fn rejoin_restored_tabs_after_space_deletion() -> Result<()> {
    use crate::sync::initial::{Choice, Choices, Resolution, replica_preview};
    for split in [false, true] {
        let mut base = rejoin_workspace();
        let tab = base.selected("w").unwrap().to_owned();
        let root = if split {
            base.add_split_pane(&tab, crate::model::SplitSide::Right).unwrap().1.split
        } else {
            tab.clone()
        };
        base.archive_item(&root).unwrap();
        let mut prior = State::default();
        publish_rejoin(&mut prior, &Workspace::default(), &base, 1, Some(&root))?;
        for edit in ["restore", "rename", "new space", "move home", "move new"] {
            let moved = edit.starts_with("move");
            if moved && !split { continue; }
            let mut local = base.clone();
            if matches!(edit, "new space" | "move new") {
                local.create_space("w", "Fresh", "fresh").unwrap();
            }
            local.restore_item("w", &root).unwrap();
            match edit {
                "rename" => { local.rename_tab(&tab, "Edited").unwrap(); }
                "move home" => { local.move_item(&tab, "home:pinned", 0, false).unwrap(); }
                "move new" => { local.move_item(&tab, "fresh:pinned", 0, false).unwrap(); }
                _ => {}
            }
            for change in ["restore", "delete", "rename", "add"] {
                if !moved && change != "restore" { continue; }
                let mut shared = base.clone();
                match change {
                    "rename" => { shared.rename_tab(&tab, "Shared").unwrap(); }
                    "add" => { shared.create_tab("w", "https://new.test/").unwrap(); }
                    _ => {}
                }
                shared.delete_space("extra").unwrap();
                let mut remote = prior.clone();
                publish_rejoin(&mut remote, &base, &shared, 2, None)?;
                if change == "restore" {
                    let before = shared.clone();
                    shared.restore_item("w", &root).unwrap();
                    publish_rejoin(&mut remote, &before, &shared, 3, None)?;
                }
                let preview = |choices: &Choices| {
                    replica_preview([1; 16], &local, choices, &remote, Some(&prior))
                };
                let review = preview(&Default::default())?;
                if !review.ready() {
                    assert_eq!(review.conflicts.len(), 1);
                    let question = &review.conflicts[0];
                    assert_eq!(question.field, "membership");
                    for choice in [Choice::Local, Choice::Remote] {
                        let mut answers = review.choices.clone();
                        answers.values.push(Resolution {
                            key: question.key.clone(), field: question.field.clone(), choice,
                        });
                        assert!(preview(&answers)?.ready(), "{split} {edit} {change}");
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn rejoin_keeps_both_copies_when_only_the_shared_split_was_archived() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let mut local = rejoin_workspace();
    let tab = local.selected("w").unwrap().to_owned();
    let standalone = local.clone();
    let split = local.add_split_pane(&tab, crate::model::SplitSide::Right).unwrap().1;
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &local, 1, None)?;
    let mut shared = local.clone();
    shared.archive_item(&split.split).unwrap();
    let mut remote = prior.clone();
    publish_rejoin(&mut remote, &local, &shared, 2, None)?;
    let review = replica_preview([1; 16], &local, &Default::default(), &remote, Some(&prior))?;
    assert!(review.ready());
    for id in [&tab, &split.pane, &split.split] {
        assert!(review.added.contains(&Key::v1("item", &review.mapping.id(id))));
    }
    let mut before_split = State::default();
    publish_rejoin(&mut before_split, &Workspace::default(), &standalone, 1, None)?;
    let joined = replica_preview([1; 16], &standalone, &Default::default(), &remote, Some(&before_split))?;
    assert!(joined.ready());
    assert!(joined.added.contains(&Key::v1("item", &joined.mapping.id(&tab))));
    local.move_item(&tab, "extra:pinned", 0, false).unwrap();
    let moved = replica_preview([1; 16], &local, &Default::default(), &remote, Some(&prior))?;
    assert!(moved.ready());
    for id in [&tab, &split.pane, &split.split] {
        assert!(moved.added.contains(&Key::v1("item", &moved.mapping.id(id))));
    }
    Ok(())
}

#[test]
fn rejoin_ignores_only_automatic_archive_without_edits() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let mut base = rejoin_workspace();
    let id = base.selected("w").unwrap().to_owned();
    base.create_tab("w", "https://selected.test/").unwrap();
    base.last_selected.insert(id.clone(), 1);
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    let mut shared = base.clone();
    shared.archive_item(&id).unwrap();
    shared.delete_archive_item(&id).unwrap();
    let mut deleted = prior.clone();
    publish_rejoin(&mut deleted, &base, &shared, 2, None)?;
    let mut collected = deleted.clone();
    collected.replace_verified(vec![], "item", &id)?;
    for edit in ["none", "rename", "manual"] {
        let mut local = base.clone();
        if edit == "manual" {
            local.archive_item(&id).unwrap();
        } else {
            if edit == "rename" { local.rename_tab(&id, "Edited").unwrap(); }
            local.auto_archive(u64::MAX).unwrap();
        }
        assert!(local.is_archived(&id));
        for remote in [&prior, &deleted, &collected] {
            let review = replica_preview([1; 16], &local, &Default::default(), remote, Some(&prior))?;
            assert!(review.ready());
            assert_eq!(review.added.iter().any(|k| k.kind == "item"), edit != "none", "{edit}");
        }
    }
    Ok(())
}

#[test]
fn rejoin_restores_into_a_new_space_without_the_old_deadline() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let mut local = rejoin_workspace();
    let id = local.selected("w").unwrap().to_owned();
    local.archive_item(&id).unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &local, 1, Some(&id))?;
    local.create_space("w", "Fresh", "fresh").unwrap();
    local.restore_item("w", &id).unwrap();
    local.move_item(&id, "fresh:pinned", 0, false).unwrap();
    let review = replica_preview([1; 16], &local, &Default::default(), &prior, Some(&prior))?;
    assert!(review.ready());
    assert_eq!(review.mapping.id(&id), id);
    let op = review.batches.iter().flatten().find(|op| op.key == Key::v1("item", &id)).unwrap();
    let tab: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
    assert_eq!(tab.membership.parent.as_deref(), Some("fresh:pinned"));
    assert_eq!(tab.retention, None);
    Ok(())
}

#[test]
fn rejoin_follows_shared_moves_and_archive_only_for_matching_items() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let local = rejoin_workspace();
    let id = local.selected("w").unwrap();
    for (previous, delete, archive, keep) in [
        ("same", true, true, false),
        ("same", true, false, false),
        ("same", false, true, false),
        ("missing", true, true, true),
        ("other roots", true, true, true),
        ("other profile", true, true, true),
        ("other kind", true, true, true),
    ] {
        let mut old = local.clone();
        match previous {
            "missing" => { old.items.remove(id); }
            "other roots" => { old.spaces.iter_mut().find(|s| s.id == "extra").unwrap().pinned = "old".into(); }
            "other profile" | "other kind" => {
                old.archive_item(id).unwrap();
                let item = old.items.get_mut(id).unwrap();
                if previous == "other profile" {
                    item.profile_id = Some(crate::model::ProfileId([5; 16]));
                } else {
                    item.kind = crate::model::ItemKind::Folder;
                }
            }
            _ => {}
        }
        let mut prior = State::default();
        publish_rejoin(&mut prior, &Workspace::default(), &old, 1, None)?;
        let mut shared = local.clone();
        if !archive {
            shared.move_item(id, "home:pinned", 0, false).unwrap();
        }
        if delete {
            shared.delete_space("extra").unwrap();
        } else {
            shared.archive_item(id).unwrap();
        }
        let mut remote = State::default();
        publish_rejoin(&mut remote, &Workspace::default(), &local, 1, None)?;
        publish_rejoin(&mut remote, &local, &shared, 2, None)?;
        let review = replica_preview([1; 16], &local, &Default::default(), &remote, Some(&prior))?;
        assert!(review.ready());
        assert_eq!(review.added.contains(&Key::v1("item", &review.mapping.id(id))), keep,
            "previous={previous}, delete={delete}, archive={archive}");
    }
    Ok(())
}

#[test]
fn rejoin_infers_deletions_only_from_a_current_manifest_of_the_same_group() -> Result<()> {
    let local = rejoin_workspace();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &local, 1, None)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("backup.sqlite");
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(local.to_ops())?;
    let (mut m, directory, mut pin) = initial();
    m.parent = Some(pin.hash());
    m.revision = 2;
    pin.stored.signed = encode(&m.sign(&A)?);
    Replica::install(&Connection::open(&path)?, &Pins::default(), pin.clone(), directory, Map::default(), prior)?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    for (group, revision, epoch, expected) in [
        (42, 1, 1, 2), (42, 2, 1, 0), (42, 2, 2, 2), (42, 3, 2, 0), (43, 3, 1, 2),
    ] {
        let mut head = m.clone();
        head.revision = revision;
        if revision == 1 { head.parent = None; }
        head.scope = array([uint(2), bytes([43; 16]), bytes([group; 16]), uint(epoch), uint(1), bytes([9; 32])]);
        pin.stored.signed = encode(&head.sign(&A)?);
        let creator = Creator {
            pairing: None, pin: pin.clone(), directory: initial().1, map: Map::default(),
            state: State::default(), group: [group; 16], client: &client,
        };
        let preview = creator.preview(&path, &Default::default())?;
        assert_eq!(preview.added.iter().filter(|k| k.kind == "space").count(), expected,
            "group={group}, revision={revision}, epoch={epoch}");
    }
    Ok(())
}

#[test]
fn rejoin_does_not_drop_local_items_after_conflicting_history() -> Result<()> {
    let local = rejoin_workspace();
    let id = local.selected("w").unwrap().to_owned();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &local, 1, None)?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (mut m, _, mut pin) = initial();
    m.parent = Some(pin.hash());
    m.revision = 2;
    pin.stored.signed = encode(&m.sign(&A)?);
    let mut head = m.clone();
    head.parent = Some(pin.hash());
    head.revision = 3;
    let mut remote_pin = pin.clone();
    remote_pin.stored.signed = encode(&head.sign(&A)?);
    for forked in [false, true] {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("backup.sqlite");
        crate::storage::Store::open(&path).unwrap().0.write_confirmed(local.to_ops())?;
        let pins = Pins::default();
        {
            let db = Connection::open(&path)?;
            let (_, directory, _) = initial();
            Replica::install(&db, &pins, pin.clone(), directory, Map::default(), prior.clone())?;
            if forked {
                let mut mac = Replica::open(&db, &pins)?;
                mac.conflict(vec![])?;
            }
        }
        let creator = Creator {
            pairing: None, pin: remote_pin.clone(), directory: initial().1, map: Map::default(),
            state: State::default(), group: [42; 16], client: &client,
        };
        let preview = creator.preview(&path, &Default::default())?;
        assert!(preview.ready());
        let space = Key::v1("space", &preview.mapping.id("home"));
        let tab = Key::v1("item", &preview.mapping.id(&id));
        assert_eq!(preview.added.contains(&space), forked, "forked={forked}");
        assert_eq!(preview.added.contains(&tab), forked, "forked={forked}");
        if forked {
            assert!(!preview.rejoin.removed.contains(&space), "forked={forked}");
            assert!(!preview.rejoin.removed.contains(&tab), "forked={forked}");
        }
    }
    Ok(())
}

#[test]
fn rejoin_keeps_local_changes_after_collection() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let mut base = rejoin_workspace();
    let id = base.selected("w").unwrap().to_owned();
    base.create_tab("w", "https://second.test/").unwrap();
    let mut previous = State::default();
    publish_rejoin(&mut previous, &Workspace::default(), &base, 1, None)?;
    let mut remote = previous.clone();
    remote.replace_verified(vec![], "item", &id)?;
    for change in ["none", "title", "url", "order", "parent", "archive"] {
        let mut local = base.clone();
        match change {
            "none" => {}
            "title" => { local.rename_tab(&id, "Edited").unwrap(); }
            "url" => { local.set_tab_url(&id, "https://edited.test/").unwrap(); }
            "order" => { local.move_item(&id, "extra:today", 0, false).unwrap(); }
            "parent" => { local.move_item(&id, "home:today", 0, false).unwrap(); }
            "archive" => { local.archive_item(&id).unwrap(); }
            _ => unreachable!(),
        }
        let preview = replica_preview([42; 16], &local, &Default::default(), &remote, Some(&previous))?;
        assert!(preview.ready());
        assert_eq!(preview.added.contains(&Key::v1("item", &preview.mapping.id(&id))), change != "none", "{change}");
    }
    let mut opaque = Key::v1("item", &id);
    opaque.schema = 2;
    let device = [1; 32];
    remote.merge_verified(Dot { epoch: 1, device, seq: 2 }.into(), &[],
        Clock { millis: 2, counter: 0, device },
        vec![Operation { key: opaque, verb: Verb::Create, body: Some(b"{}".to_vec()) }])?;
    let preview = replica_preview([42; 16], &base, &Default::default(), &remote, Some(&previous))?;
    assert!(preview.conflicts.iter().any(|c| c.key.id == id && c.field == "schema"));
    Ok(())
}

#[test]
fn rejoin_keeps_unsent_children_in_today_unless_the_space_is_deleted() -> Result<()> {
    let mut local = rejoin_workspace();
    let id = local.selected("w").unwrap().to_owned();
    local.create_folder("folder", "Folder", "extra:pinned", 0, std::slice::from_ref(&id)).unwrap();
    let mut previous = State::default();
    publish_rejoin(&mut previous, &Workspace::default(), &local, 1, None)?;
    let mut shared = local.clone();
    shared.delete_folder("folder").unwrap();
    let mut retained = previous.clone();
    publish_rejoin(&mut retained, &local, &shared, 2, None)?;
    let mut collected = retained.clone();
    collected.replace_verified(vec![], "item", "folder")?;
    local.rename_tab(&id, "Edited").unwrap();
    local.create_tab("w", "https://new.test/").unwrap();
    let new = local.selected("w").unwrap().to_owned();
    local.move_item(&new, "folder", 0, false).unwrap();
    for (remote, expected) in [
        (&retained, records::ItemState::Live),
        (&collected, records::ItemState::Live),
        (&State::default(), records::ItemState::Archived),
    ] {
        let preview = crate::sync::initial::replica_preview(
            [42; 16], &local, &Default::default(), remote, Some(&previous),
        )?;
        assert!(preview.ready());
        for child in [&id, &new] {
            let key = Key::v1("item", &preview.mapping.id(child));
            let op = preview.batches.iter().flatten().find(|op| op.key == key).unwrap();
            let body: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            assert_eq!(body.state, expected);
            if expected == records::ItemState::Live {
                assert_eq!(body.membership.parent.as_deref(), Some("extra:today"));
            }
        }
    }
    Ok(())
}

#[test]
fn rejoin_after_reordering_a_folder_keeps_its_deleted_tabs_deleted() -> Result<()> {
    let mut local = rejoin_workspace();
    let id = local.selected("w").unwrap().to_owned();
    local.create_folder("folder", "Folder", "extra:pinned", 0, std::slice::from_ref(&id)).unwrap();
    local.create_folder("other", "Other", "extra:pinned", 1, &[]).unwrap();
    let mut previous = State::default();
    publish_rejoin(&mut previous, &Workspace::default(), &local, 1, None)?;
    let mut shared = local.clone();
    shared.delete_folder("folder").unwrap();
    assert!(shared.is_archived(&id));
    let mut retained = previous.clone();
    publish_rejoin(&mut retained, &local, &shared, 2, None)?;
    let mut collected = retained.clone();
    collected.replace_verified(vec![], "item", "folder")?;
    local.move_item("folder", "extra:pinned", 1, false).unwrap();
    for remote in [&retained, &collected] {
        let preview = crate::sync::initial::replica_preview(
            [42; 16], &local, &Default::default(), remote, Some(&previous),
        )?;
        assert!(preview.ready());
        assert!(preview.rejoin.removed.contains(&Key::v1("item", &id)));
        assert_eq!(preview.mapping.id(&id), id);
        assert!(!preview.added.iter().any(|key| key.id == id));
    }
    Ok(())
}

#[test]
fn rejoin_keeps_a_manually_closed_pane_when_the_split_expires() -> Result<()> {
    use crate::sync::initial::replica_preview;
    let mut base = rejoin_workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, crate::model::SplitSide::Right).unwrap().1;
    base.create_tab("w", "https://selected.test/").unwrap();
    base.set_tab_url(&split.pane, "https://second.test/").unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    for manual in [false, true] {
        let mut local = base.clone();
        if manual { local.archive_item(&tab).unwrap(); }
        for id in [&tab, &split.pane, &split.split] { local.last_selected.insert(id.clone(), 1); }
        local.auto_archive(u64::MAX).unwrap();
        assert!(local.is_archived(&split.split));
        let review = replica_preview([1; 16], &local, &Default::default(), &prior, Some(&prior))?;
        assert!(review.ready());
        for id in [&tab, &split.pane, &split.split] {
            assert!(review.added.contains(&Key::v1("item", &review.mapping.id(id))));
        }
    }
    Ok(())
}

#[test]
fn rejoin_keeps_resized_splits_with_their_panes() -> Result<()> {
    rejoin_edited_split("width")
}

#[test]
fn rejoin_keeps_added_panes_in_their_split() -> Result<()> {
    rejoin_edited_split("add")
}

fn rejoin_edited_split(edit: &str) -> Result<()> {
    use crate::model::SplitSide;
    use crate::sync::initial::replica_preview;
    let mut base = rejoin_workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    base.set_tab_url(&split.pane, "https://second.test/").unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    let mut local = base.clone();
    let mut ids = vec![tab.clone(), split.pane.clone()];
    if edit == "width" {
        local.set_split_factors(&split.split, vec![(tab, 0.3), (split.pane, 0.7)]).unwrap();
    } else {
        let pane = local.add_split_pane(&tab, SplitSide::Right).unwrap().1.pane;
        local.set_tab_url(&pane, "https://third.test/").unwrap();
        ids.push(pane);
    }
    let mut shared = base.clone();
    shared.archive_item(&split.split).unwrap();
    let mut remote = prior.clone();
    publish_rejoin(&mut remote, &base, &shared, 2, None)?;
    let review = replica_preview([1; 16], &local, &Default::default(), &remote, Some(&prior))?;
    assert!(review.ready());
    let root = review.mapping.id(&split.split);
    let op = review.batches.iter().flatten().find(|op| op.key == Key::v1("item", &root)).unwrap();
    let body: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
    assert_eq!(body.membership.parent.as_deref(), Some("extra:today"));
    if edit == "width" {
        let records::ItemBodyKind::Split { width_factors, .. } = body.kind else { panic!() };
        assert_eq!(width_factors, vec![(review.mapping.id(&ids[0]), 0.3), (review.mapping.id(&ids[1]), 0.7)]);
    }
    for id in ids {
        let key = Key::v1("item", &review.mapping.id(&id));
        let op = review.batches.iter().flatten().find(|op| op.key == key).unwrap();
        let pane: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
        assert_eq!(pane.membership.parent.as_ref(), Some(&root));
    }
    Ok(())
}

#[test]
fn rejoin_keeps_a_restored_tab_that_expired_again() -> Result<()> {
    let mut base = rejoin_workspace();
    let tab = base.selected("w").unwrap().to_owned();
    base.archive_item(&tab).unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    let mut local = base.clone();
    local.restore_item("w", &tab).unwrap();
    local.create_tab("w", "https://selected.test/").unwrap();
    local.last_selected.insert(tab.clone(), 1);
    local.auto_archive(u64::MAX).unwrap();
    assert!(local.is_archived(&tab));
    let mut remote = prior.clone();
    remote.replace_verified(vec![], "item", &tab)?;
    let review = crate::sync::initial::replica_preview([1; 16], &local, &Default::default(), &remote, Some(&prior))?;
    assert!(review.added.contains(&Key::v1("item", &review.mapping.id(&tab))));
    Ok(())
}


fn first_join_workspace() -> Workspace {
    let mut ws = rejoin_workspace();
    let tab = ws.selected("w").unwrap().to_owned();
    let mut item = ws.items.remove(&tab).unwrap();
    item.id = "spec".into();
    ws.items.insert("spec".into(), item);
    ws.windows.get_mut("w").unwrap().selected = Some("spec".into());
    ws.last_selected.clear();
    ws.set_tab_url("spec", "https://spec.test/").unwrap();
    for (id, url) in [("one", "https://one.test/"), ("two", "https://two.test/")] {
        let mut item = ws.items["spec"].clone();
        item.id = id.into();
        item.membership.order = format!("{}{id}", item.membership.order);
        let crate::model::ItemKind::Tab { url: page, .. } = &mut item.kind else { unreachable!() };
        *page = url.into();
        ws.items.insert(id.into(), item);
    }
    ws.create_folder("folder", "Folder", "extra:pinned", 0, &["spec".into()]).unwrap();
    ws
}

fn with_split(ws: &mut Workspace) {
    let split = ws.make_split("two", "one", crate::model::SplitSide::Right).unwrap().1.split;
    let mut row = ws.items.remove(&split).unwrap();
    row.id = "split".into();
    ws.items.insert("split".into(), row);
    for id in ["one", "two"] {
        ws.items.get_mut(id).unwrap().membership.parent = Some("split".into());
    }
    ws.move_item("split", "folder", 0, false).unwrap();
}

fn on_another_mac(ws: &Workspace) -> Workspace {
    let mut other = ws.clone();
    let id = crate::model::ProfileId([5; 16]);
    other.profile_bindings.insert("Default".into(), id);
    for item in other.items.values_mut() {
        if item.profile_id.is_some() { item.profile_id = Some(id); }
    }
    other
}

struct FirstJoin {
    store: crate::storage::Store,
    here: Workspace,
    there: Workspace,
    path: std::path::PathBuf,
    pins: std::sync::Arc<Pins>,
    _dir: tempfile::TempDir,
}

fn first_join(
    shared: &Workspace, local: &Workspace,
    mut answer: impl FnMut(&crate::sync::initial::Conflict) -> crate::sync::initial::Choice,
) -> Result<(FirstJoin, Vec<(String, String)>)> {
    use crate::sync::initial::{Choices, Resolution};
    let mut state = State::default();
    if !shared.spaces.is_empty() { publish_rejoin(&mut state, &Workspace::default(), shared, 1, None)?; }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("joining.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(local.to_ops())?;
    let backup = dir.path().join("backup.sqlite");
    store.sync_backup(backup.clone())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (_, directory, pin) = initial();
    let creator = Creator {
        pairing: None, pin, directory, map: Map::default(), state: state.clone(), group: [42; 16], client: &client,
    };
    let mut choices = Choices::default();
    for (name, id) in &local.profile_bindings {
        if let Some(to) = shared.profile_bindings.get(name) && to != id {
            choices.profiles.insert(crate::sync::wire::hex(&id.0), crate::sync::wire::hex(&to.0));
        }
    }
    let mut asked = vec![];
    let preview = loop {
        let preview = creator.preview(&backup, &choices)?;
        if preview.ready() { break preview; }
        assert!(asked.len() < 40, "{:?}", preview.conflicts);
        assert!(!preview.conflicts.is_empty(), "{:?}", preview.too_large);
        choices = preview.choices.clone();
        let q = &preview.conflicts[0];
        asked.push((q.key.id.clone(), q.field.clone()));
        let choice = answer(q);
        if q.field == "directory" {
            choices.directories.insert(q.key.id.clone(), "Profile 2".into());
        } else {
            choices.values.push(Resolution { key: q.key.clone(), field: q.field.clone(), choice });
        }
    };
    let after = published_join(state, shared, &preview)?;
    let there = after.workspace(shared)?;
    creator.install(&store, &backup, &choices, preview.approved_content)?;
    let installed = store.replica_local()?;
    installed.check_tree().unwrap();
    let here = after.workspace(&installed)?;
    here.check_tree().unwrap();
    Ok((FirstJoin { store, here, there, path, pins, _dir: dir }, asked))
}

fn published_join(mut after: State, shared: &Workspace, preview: &crate::sync::initial::Preview) -> Result<State> {
    use crate::sync::initial::{publication_operations, remote_records};
    let seen: Vec<_> = (!shared.spaces.is_empty()).then(|| Dot { epoch: 1, device: [1; 32], seq: 1 }.into()).into_iter().collect();
    for (n, ops) in preview.batches.iter().enumerate() {
        let device = [2; 32];
        let seq = n as u64 + 1;
        let clock = Clock { millis: seq + 1, counter: 0, device };
        let current = remote_records(&after);
        let mut fields = vec![];
        for op in publication_operations(ops.clone(), &current, clock)? {
            fields.extend(records::expand(&op, current.get(&op.key).map(Vec::as_slice))?);
        }
        after.merge_verified(Dot { epoch: 1, device, seq }.into(), &seen, clock, fields)?;
    }
    Ok(after)
}

fn same_on_both_macs(join: &FirstJoin, case: &str) -> Result<()> {
    let rows = |ws: &Workspace| -> Result<BTreeMap<Key, serde_json::Value>> {
        let mut rows = BTreeMap::new();
        for (key, raw) in records::project(ws)? {
            if !matches!(key.kind.as_str(), "last_selected" | "profile_name") { rows.insert(key, serde_json::from_slice(&raw)?); }
        }
        Ok(rows)
    };
    let (here, there) = (rows(&join.here)?, rows(&join.there)?);
    for key in here.keys().chain(there.keys()) {
        assert_eq!(here.get(key), there.get(key), "{case} {key:?}");
    }
    Ok(())
}

fn pages(ws: &Workspace, archived: bool) -> Vec<String> {
    let mut urls: Vec<_> = ws.items.values().filter(|item| ws.is_archived(&item.id) == archived)
        .filter_map(|item| match &item.kind {
            crate::model::ItemKind::Tab { url, .. } => Some(url.clone()),
            _ => None,
        }).collect();
    urls.sort();
    urls
}

#[test]
fn first_join_asks_once_about_a_url_when_both_macs_deleted_the_space() -> Result<()> {
    use crate::sync::initial::Choice;
    for split in [false, true] {
        for changed in ["one", "spec"] {
            let mut base = first_join_workspace();
            if split { with_split(&mut base); }
            let mut shared = base.clone();
            let mut local = on_another_mac(&base);
            local.set_tab_url(changed, "https://local.test/").unwrap();
            shared.delete_space("extra").unwrap();
            local.delete_space("extra").unwrap();
            for choice in [Choice::Local, Choice::Remote, Choice::KeepBoth] {
                let case = format!("{split} {changed} {choice:?}");
                let (join, asked) = first_join(&shared, &local, |_| choice)?;
                assert_eq!(asked, [(changed.to_owned(), "kind.url".to_owned())], "{case}");
                let mut expected = pages(if choice == Choice::Local { &local } else { &shared }, true);
                if choice == Choice::KeepBoth {
                    expected.push("https://local.test/".into());
                    expected.sort();
                }
                assert_eq!(pages(&join.here, true), expected, "{case}");
                assert!(pages(&join.here, false).is_empty(), "{case}");
                same_on_both_macs(&join, &case)?;
            }
        }
    }
    Ok(())
}

#[test]
fn first_join_keeps_one_archived_row_when_one_mac_moved_it_before_deleting_the_space() -> Result<()> {
    for row in ["split", "spec"] {
        for here in [false, true] {
            let mut base = first_join_workspace();
            with_split(&mut base);
            let mut shared = base.clone();
            let mut local = on_another_mac(&base);
            let moved = if here { &mut local } else { &mut shared };
            let order = moved.items[row].membership.order.clone();
            moved.move_item(row, "extra:pinned", 0, false).unwrap();
            let at = if row == "split" { 1 } else { 0 };
            moved.move_item(row, "folder", at, false).unwrap();
            assert_ne!(moved.items[row].membership.order, order);
            shared.delete_space("extra").unwrap();
            local.delete_space("extra").unwrap();
            let case = format!("{row} {here}");
            let (join, asked) = first_join(&shared, &local, |q| panic!("{q:?}"))?;
            assert!(asked.is_empty());
            assert_eq!(pages(&join.here, true), pages(&shared, true), "{case}");
            assert_eq!(join.here.items[row].membership.parent, shared.items[row].membership.parent, "{case}");
            assert_eq!(join.here.items[row].membership.order, shared.items[row].membership.order, "{case}");
            same_on_both_macs(&join, &case)?;
        }
    }
    Ok(())
}

#[test]
fn first_join_uses_the_latest_archive_time_of_rows_both_macs_archived() -> Result<()> {
    for newer_here in [false, true] {
        let mut base = first_join_workspace();
        with_split(&mut base);
        let mut shared = base.clone();
        let mut local = on_another_mac(&base);
        shared.delete_space("extra").unwrap();
        local.delete_space("extra").unwrap();
        let at = NOW * 1000;
        shared.items.get_mut("folder").unwrap().lifecycle_changed_at = at - u64::from(newer_here) * 1000;
        local.items.get_mut("folder").unwrap().lifecycle_changed_at = at - u64::from(!newer_here) * 1000;
        let (join, _) = first_join(&shared, &local, |q| panic!("{q:?}"))?;
        assert_eq!(join.here.items["folder"].lifecycle_changed_at, at, "{newer_here}");
        assert_eq!(join.here.archive().len(), shared.archive().len());
        for id in ["folder", "split", "one", "two", "spec"] {
            assert!(join.here.is_archived(id));
            assert_eq!(join.here.items[id].membership.parent, shared.items[id].membership.parent);
        }
    }
    Ok(())
}

#[test]
fn first_join_keeps_a_split_made_here_before_both_macs_deleted_its_space() -> Result<()> {
    for parent in ["extra:today", "folder"] {
        let base = first_join_workspace();
        let mut shared = base.clone();
        let mut local = on_another_mac(&base);
        let split = local.make_split("one", "two", crate::model::SplitSide::Right).unwrap().1.split;
        local.move_item(&split, parent, 0, false).unwrap();
        let wanted: Vec<_> = local.children(&split).iter().map(|i| i.kind.clone()).collect();
        shared.delete_space("extra").unwrap();
        local.delete_space("extra").unwrap();
        let (join, _) = first_join(&shared, &local, |q| panic!("{q:?}"))?;
        let mut here = join.here.clone();
        let splits: Vec<_> = here.items.values().filter(|i| matches!(i.kind, crate::model::ItemKind::Split { .. })).map(|i| i.id.clone()).collect();
        assert_eq!(splits.len(), 1, "{parent}");
        assert!(here.is_archived(&splits[0]));
        here.restore_item("w", &splits[0]).unwrap();
        let found: Vec<_> = here.children(&splits[0]).iter().map(|i| i.kind.clone()).collect();
        assert_eq!(found, wanted, "{parent}");
        same_on_both_macs(&join, parent)?;
    }
    Ok(())
}

#[test]
fn first_upload_and_first_join_keep_rows_archived_by_a_deletion() -> Result<()> {
    for join in [false, true] {
        for deletion in ["folder", "space", "last space", "profile"] {
            let mut local = on_another_mac(&first_join_workspace());
            with_split(&mut local);
            local.rename_tab("one", "Custom").unwrap();
            match deletion {
                "folder" => { local.delete_folder("folder").unwrap(); }
                _ => { local.delete_space("extra").unwrap(); }
            }
            if matches!(deletion, "last space" | "profile") {
                local.register_profile_bindings(vec!["Profile 1".into()], false).unwrap();
                for op in local.create_space_in_profile_ops("Other", "other", "Profile 1").unwrap() { local.apply(&op); }
                local.delete_space("home").unwrap();
            }
            if deletion == "profile" {
                use crate::storage::{ProfileDeletionStep, Store};
                let dir = tempfile::tempdir()?;
                let store = Store::open(&dir.path().join("profile.sqlite")).unwrap().0;
                store.write_confirmed(local.to_ops())?;
                store.delete_profile("Default".into(), ProfileDeletionStep::Begin { fallback: "Profile 1".into(), rule_count: 0 })?;
                store.delete_profile("Default".into(), ProfileDeletionStep::Finish)?;
                local = store.replica_local()?;
            }
            let mut shared = Workspace::default();
            if join {
                shared.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
                shared.profile_names.insert("Default".into(), first_join_workspace().profile_names["Default"].clone());
                shared.create_space("w", "Shared", "shared").unwrap();
            }
            let case = format!("{join} {deletion}");
            let (mut joined, _) = first_join(&shared, &local, |q| {
                assert!(deletion == "profile" && q.field == "directory", "{q:?}");
                crate::sync::initial::Choice::Remote
            })?;
            if join && matches!(deletion, "folder" | "space") { same_on_both_macs(&joined, &case)?; }
            for id in ["split", "one", "two", "spec"] {
                let (row, before) = (&joined.here.items[id], &local.items[id]);
                assert!(joined.here.is_archived(id), "{case} {id}");
                assert_eq!((&row.kind, &row.title), (&before.kind, &before.title), "{case} {id}");
            }
            assert_eq!(joined.here.items["one"].membership.parent.as_deref(), Some("split"), "{case}");
            assert!(joined.here.archive().iter().any(|i| i.id == "split"), "{case}");
            if matches!(deletion, "folder" | "space") || join && deletion == "last space" {
                joined.here.restore_item("w", "split").unwrap();
                for id in ["one", "two"] { assert!(!joined.here.is_archived(id), "{case}"); }
            }
        }
    }
    Ok(())
}

#[test]
fn first_join_from_an_older_copy_keeps_rows_of_a_space_deleted_there() -> Result<()> {
    let shared = first_join_workspace();
    let mut local = shared.clone();
    local.create_space("w", "New", "new").unwrap();
    local.create_tab("w", "https://copy.test/").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    local.delete_space("new").unwrap();
    let (join, _) = first_join(&shared, &local, |q| panic!("{q:?}"))?;
    assert!(join.here.is_archived(&id));
    assert_eq!(join.here.items[&id].kind, local.items[&id].kind);
    same_on_both_macs(&join, "older copy")
}

#[test]
fn first_join_moves_the_window_rule_and_default_to_the_matched_space() -> Result<()> {
    use crate::model::{Profile, ProfileId, ProfileName};
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    let make = |profile: u8, id: &str| {
        let mut ws = Workspace::default();
        ws.profile_bindings.insert("Default".into(), ProfileId([profile; 16]));
        ws.profile_names.insert("Default".into(), ProfileName { name: "Home".into(), user_renamed: true });
        ws.create_space("w", "Space", id).unwrap();
        ws
    };
    let shared = make(4, "shared");
    let mut local = make(5, "mine");
    let route = |id: &str| Destination::Space(SpaceTarget::Space(id.into()));
    local.add_rule(Rule {
        id: "local-rule".into(),
        conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "probe.test".into() }],
        destination: route("mine"),
        profile: Profile::Default,
    }).unwrap();
    local.set_default_destination(route("mine")).unwrap();
    let (join, _) = first_join(&shared, &local, |q| panic!("{q:?}"))?;
    assert_eq!(join.here.spaces.len(), 1);
    assert_eq!(join.here.windows["w"].shown_space.as_deref(), Some("shared"));
    assert_eq!(join.here.routing_default, route("shared"));
    assert_eq!(join.here.routing_rules["local-rule"].rule.destination, route("shared"));
    same_on_both_macs(&join, "matched space")
}

#[test]
fn tab_recreated_before_the_first_upload_keeps_its_new_title() -> Result<()> {
    let mut local = first_join_workspace();
    let (join, _) = first_join(&Workspace::default(), &local, |q| panic!("{q:?}"))?;
    local = join.here.clone();
    let tab = local.items["one"].clone();
    join.store.write_confirmed(local.archive_item("one").unwrap())?;
    join.store.write_confirmed(local.delete_archive_item("one").unwrap())?;
    let op = crate::model::Op::Put(crate::model::Record::Item(tab));
    local.apply(&op);
    join.store.write_confirmed(vec![op])?;
    join.store.write_confirmed(local.rename_tab("one", "Restored").unwrap())?;
    let FirstJoin { store, path, pins, _dir, .. } = join;
    drop(store);
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    assert_eq!(store.replica_local()?.items["one"].title.as_deref(), Some("Restored"));
    let sent = store.with_replica(|mac| Ok(mac.image.queue.iter().flat_map(|i| &i.ops)
        .rfind(|op| op.key == Key::v1("item", "one")).cloned()))?.unwrap();
    let body: records::ItemBody = serde_json::from_slice(sent.body.as_ref().unwrap())?;
    assert_eq!(body.title.as_deref(), Some("Restored"));
    Ok(())
}

#[test]
fn first_join_after_random_edits_and_answers_match_on_both_macs() -> Result<()> {
    use crate::{model::Theme, sync::initial::Choice};
    for seed in 1u64..=40 {
        let mut dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut pick = |n: usize| {
            dice ^= dice << 13;
            dice ^= dice >> 7;
            dice ^= dice << 17;
            (dice >> 11) as usize % n
        };
        let mut base = first_join_workspace();
        if pick(2) == 0 { with_split(&mut base); }
        let mut macs = [base.clone(), on_another_mac(&base)];
        let delete = pick(2) == 0;
        for ws in &mut macs {
            for _ in 0..1 + pick(5) {
                let id = ["spec", "one", "two"][pick(3)];
                let tag = pick(100_000);
                match pick(4) {
                    0 => { ws.set_tab_url(id, &format!("https://example.test/{tag}")).unwrap(); }
                    1 => { ws.rename_tab(id, &format!("Tab {tag}")).unwrap(); }
                    2 => { ws.rename_space("home", &format!("Home {tag}")).unwrap(); }
                    _ => { ws.set_theme([Theme::Dark, Theme::Light][pick(2)]); }
                }
            }
            if delete { ws.delete_space("extra").unwrap(); }
        }
        let [shared, local] = macs;
        let (join, _) = first_join(&shared, &local, |q| {
            [Choice::Local, Choice::Remote, Choice::KeepBoth][pick(if q.keep_both { 3 } else { 2 })]
        }).unwrap_or_else(|error| panic!("seed {seed}: {error:?}"));
        same_on_both_macs(&join, &format!("seed {seed}"))?;
    }
    Ok(())
}

#[test]
fn first_join_keeps_the_tree_when_one_split_pane_is_archived() -> Result<()> {
    use crate::sync::initial::Choice;
    let mut base = first_join_workspace();
    with_split(&mut base);
    let mut shared = base.clone();
    shared.archive_item("one").unwrap();
    let mut local = on_another_mac(&base);
    local.move_item("one", "home:pinned", 0, false).unwrap();
    let (join, _) = first_join(&shared, &local, |q| {
        if q.field == "membership" { Choice::Remote } else { Choice::Local }
    })?;
    same_on_both_macs(&join, "archived pane")
}

mod kept_profile;
mod rejoin_splits;
mod repair;

#[test]
fn rejoin_restored_split_after_one_pane_moved_and_space_disappeared() -> Result<()> {
    let mut base = rejoin_workspace();
    let a = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&a, crate::model::SplitSide::Right).unwrap().1;
    base.set_tab_url(&split.pane, "https://second.test/").unwrap();
    base.archive_item(&split.split).unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &base, 1, None)?;
    let mut local = base.clone();
    local.restore_item("w", &split.split).unwrap();
    use crate::sync::initial::{Choice, Resolution, publication_operations, remote_records, replica_preview};
    for rebuild in [false, true] {
        let mut shared = local.clone();
        if rebuild {
            shared.separate_pane(&a).unwrap();
            shared.make_split(&a, &split.pane, crate::model::SplitSide::Right).unwrap();
        } else {
            shared.add_split_pane(&a, crate::model::SplitSide::Right).unwrap();
        }
        let mut remote = prior.clone();
        publish_rejoin(&mut remote, &base, &shared, 2, None)?;
        let before = shared.clone();
        shared.move_item(&a, "home:pinned", 0, false).unwrap();
        publish_rejoin(&mut remote, &before, &shared, 3, None)?;
        let before = shared.clone();
        shared.delete_space("extra").unwrap();
        publish_rejoin(&mut remote, &before, &shared, 4, None)?;
        let preview = |answers: &crate::sync::initial::Choices| replica_preview([1; 16], &local, answers, &remote, Some(&prior));
        let review = preview(&Default::default())?;
        for choice in [Choice::Local, Choice::Remote] {
            let mut answers = review.choices.clone();
            for q in &review.conflicts {
                answers.values.push(Resolution { key: q.key.clone(), field: q.field.clone(), choice });
            }
            let ready = preview(&answers)?;
            assert!(ready.ready());
            let mut after = remote.clone();
            for (seq, batch) in (5..).zip(ready.batches) {
                let device = [1; 32];
                let clock = Clock { millis: seq, counter: 0, device };
                let current = remote_records(&after);
                let mut fields = vec![];
                for op in publication_operations(batch, &current, clock)? {
                    fields.extend(records::expand(&op, current.get(&op.key).map(Vec::as_slice))?);
                }
                after.merge_verified(Dot { epoch: 1, device, seq }.into(), &[], clock, fields)?;
            }
            let joined = after.workspace(&shared)?;
            joined.check_tree().unwrap();
            for tab in shared.items.values().filter(|i| matches!(i.kind, crate::model::ItemKind::Tab { .. })) {
                assert_eq!(joined.items[&tab.id].kind, tab.kind);
            }
            for id in [&a, &split.pane] {
                assert_eq!(joined.items[&ready.mapping.id(id)].kind, local.items[id].kind);
            }
        }
    }
    Ok(())
}

#[test]
fn applying_a_tab_edit_reads_the_workspace_once() -> Result<()> {
    let file = tempfile::NamedTempFile::new()?;
    drop(crate::storage::Store::open(file.path()).unwrap());
    let db = Connection::open(file.path())?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut local = Workspace::default();
    local.register_profile_bindings(vec!["Default".into()], false).unwrap();
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://first.test").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    publish_rejoin(&mut mac.image.state, &Workspace::default(), &local, 1, None)?;
    let mut edited = local.clone();
    edited.set_tab_url(&id, "https://changed.test").unwrap();
    publish_rejoin(&mut mac.image.state, &local, &edited, 2, None)?;
    crate::storage::WORKSPACE_LOADS.set(0);
    mac.persist(Change::Rebase(BTreeSet::from([Key::v1("item", &id)])))?;
    assert_eq!(crate::storage::WORKSPACE_LOADS.get(), 1);
    assert_eq!(mac.local_workspace()?.items[&id].kind, edited.items[&id].kind);
    Ok(())
}

#[test]
fn new_group_includes_unsent_edits_after_keys_are_lost() -> Result<()> {
    new_group_after_key_loss(false)
}

#[test]
fn new_group_keeps_private_tabs_after_an_interrupted_restart() -> Result<()> {
    new_group_after_key_loss(true)
}

fn new_group_after_key_loss(private: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    let (store, mut local) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    let (mut head, directory, _) = initial();
    head.scope = array([uint(2), bytes([2; 16]), bytes([3; 16]), uint(1), uint(1), bytes([9; 32])]);
    let old = [4; 32];
    head.signer = digest(&public_key(&old));
    let pin = StatePin::from_trusted(&encode(&head.sign(&old)?), vec![(public_key(&old), [1; 16])], &directory, head.signer)?;
    Replica::install(&Connection::open(&path)?, &*pins, pin, directory, Map::default(), State::default())?;
    drop(store);
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap();
    local.profile_bindings.insert("Default".into(), crate::model::ProfileId([8; 16]));
    local.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Personal".into(), user_renamed: true });
    local.retired_profiles.insert(crate::model::ProfileId([5; 16]));
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://unsent.test/").unwrap();
    let db = Connection::open(&path)?;
    if private {
        local.create_tab("w", "https://private.test/").unwrap();
        db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [local.selected("w").unwrap()])?;
    }
    store.write_confirmed(local.to_ops())?;
    let backup = dir.path().join("backup.sqlite");
    let before = store.sync_backup(backup.clone())?;
    assert!(store.check_new_group([43; 16], Some((head.signer, 1))).is_err());
    assert!(store.check_new_group([43; 16], None).is_err());
    *pins.0.lock().unwrap() = None;
    assert_eq!(store.saved_group_id()?, [3; 16]);
    assert!(store.check_new_group([2; 16], None).is_err());
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let make = || {
        let (_, directory, pin) = initial();
        Creator { pairing: None, pin, directory, map: Map::default(), state: State::default(), group: [42; 16], client: &client }
    };
    let creator = make();
    let choices = Default::default();
    let preview = creator.preview(&backup, &choices)?;
    assert!(creator.install(&store, &backup, &choices, preview.approved_content).is_err());
    db.execute("INSERT INTO sync_profile_removals(message) VALUES('old group')", [])?;
    db.execute_batch("CREATE TRIGGER interrupt BEFORE INSERT ON sync_replica BEGIN SELECT RAISE(ABORT, 'interrupted'); END;")?;
    assert!(make().start_new_group(&store, &backup, None).is_err());
    assert_eq!(store.missing_key_writer()?, Some(head.signer));
    assert_eq!(store.profile_removals()?.len(), 1);
    assert!(records::project(&before)? == records::project(&store.replica_local()?)?);
    if private {
        assert!(super::super::store::local_keys(&db)?.contains(&Key::v1("item", before.selected("w").unwrap())));
    }
    db.execute_batch("DROP TRIGGER interrupt")?;
    make().start_new_group(&store, &backup, None)?;
    assert_eq!(store.saved_group_id()?, [42; 16]);
    assert!(store.profile_removals()?.is_empty());
    let after = store.replica_local()?;
    if private {
        let id = after.selected("w").unwrap();
        assert_eq!(after.items[id].kind, before.items[before.selected("w").unwrap()].kind);
        assert!(super::super::store::local_keys(&db)?.contains(&Key::v1("item", id)));
    } else {
        assert!(records::project(&before)? == records::project(&after)?);
    }
    store.with_replica(|r| {
        assert_eq!(r.image.pin.stored.local, digest(&public_key(&A)));
        assert!(r.image.notices.is_empty() && r.image.receipt.is_none() && r.image.handoff.is_none());
        let queued: BTreeSet<_> = r.image.queue.iter().flat_map(|i| i.ops.iter().map(|op| op.key.clone())).collect();
        assert!(queued.iter().any(|k| k.kind == "profile_deletion"));
        assert_eq!(queued.iter().filter(|k| k.kind == "item").count(), 1);
        if private { assert!(!queued.contains(&Key::v1("item", after.selected("w").unwrap()))); }
        Ok(())
    })
}
