use crate::sync;
#[path = "../../../tests/fixtures/rotation.rs"]
mod rotation_fixture;
use super::*;
use std::cell::Cell;
const DAY: u64 = 86400;

fn sample(day: u64) -> Contact {
    Contact {
        relay: NOW + day * DAY,
        wall: NOW + day * DAY,
        reading: Some(crate::sync::clock::Reading {
            boot: "one".into(),
            monotonic_millis: day * DAY * 1000,
        }),
    }
}
fn setup() -> Result<(Connection, Pins)> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    Ok((db, pins))
}
fn confirmed(mac: &mut Replica<'_>) -> Result<()> {
    let relay = Receipt {
        boundary: array([uint(1), initial().0.sign(&A)?]),
        highest: None,
        sent: Default::default(),
    };
    mac.image.contact.installed = Some(sample(0));
    relay.send(mac).unwrap();
    assert_eq!(mac.accepted_contact(), Some(NOW));
    Ok(())
}
#[test]
fn both_clocks_and_latest_unconfirmed_installation_limit_absence() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut bad = sample(30);
    bad.wall -= DAY;
    let mut reboot = sample(30);
    reboot.reading.as_mut().unwrap().boot = "two".into();
    for current in [bad, reboot, sample(29)] {
        assert!(!mac.image.contact.absent(&current));
    }
    assert!(mac.image.contact.absent(&sample(30)));
    for (seconds, expected) in [(30 * DAY - 600, false), (30 * DAY + 300, true)] {
        let mut current = sample(0);
        current.wall += seconds;
        current.relay += seconds;
        current.reading.as_mut().unwrap().monotonic_millis += seconds * 1000;
        assert_eq!(mac.image.contact.absent(&current), expected);
    }
    let mut now = sample(31);
    now.wall += 3;
    assert!(!mac.image.contact.absent(&now));
    now.wall -= 3;
    now.relay = sample(29).relay;
    assert!(!mac.image.contact.absent(&now));
    mac.image.contact.confirmed.as_mut().unwrap().0 = sample(2).relay;
    assert!(!mac.image.contact.absent(&sample(31)));
    mac.image.contact.confirmed.as_mut().unwrap().0 = NOW;
    mac.image.contact.installed.as_mut().unwrap().relay = sample(2).relay;
    assert!(!mac.image.contact.absent(&sample(31)));
    mac.image.contact.installed = Some(sample(28));
    mac.save()?;
    let mac = Replica::open(&db, &pins)?;
    assert!(!mac.image.contact.absent(&sample(31)));
    assert_eq!(mac.accepted_contact(), Some(NOW));
    Ok(())
}

struct PagesRelay {
    time: Cell<u64>,
    floor: u64,
    missing: Cell<bool>,
    head: Value,
    base: Digest,
}
fn pages(floor: u64, head: Value) -> PagesRelay {
    PagesRelay {
        time: Cell::new(NOW),
        floor,
        missing: Cell::new(false),
        head,
        base: [8; 32],
    }
}

impl Transport for PagesRelay {
    fn execute(&self, r: Request) -> Result<Response> {
        let body = if r.url.ends_with("/time") {
            if self.time.get() == 0 {
                return Err(crate::sync::Error::network());
            }
            array([uint(self.time.get()), bytes([43; 16])])
        } else if r.url.ends_with("/limits") {
            array([0, 0, 0, 0, 0, 0, 0, 0, (self.time.get() / DAY + 1) * DAY].map(uint))
        } else if r.url.ends_with("/ack") {
            let ack = decode(&r.body, LOG_LIMIT)?;
            let row = if ack.is_null() {
                Value::Null
            } else {
                array([ack.clone(), ack, uint(self.time.get())])
            };
            array([
                row,
                array([
                    uint(self.floor),
                    if self.floor == 1 {
                        initial().0.sign(&A)?
                    } else {
                        self.head.clone()
                    },
                ]),
            ])
        } else {
            if r.url.ends_with("/slot") {
                return Ok(Response {
                    status: 429,
                    body: encode(&array([uint(429), uint(60)])),
                });
            }
            assert!(r.url.ends_with("/page"));
            let req = decode(&r.body, LOG_LIMIT)?;
            if req == array([text("start")]) {
                let signed = if self.floor == 1 { initial().0.sign(&A)? } else { self.head.clone() };
                return Ok(Response { status: 200, body: encode(&array([
                    self.head.clone(), array([uint(self.floor), signed]), bytes(self.base), bytes([]),
                ])) });
            }
            let cursor = &tuple::<3>(&req)?[0];
            if *cursor == uint(1) && (self.floor > 1 || self.missing.replace(false)) {
                return Ok(Response {
                    status: 409,
                    body: encode(&array([uint(409), Value::Null])),
                });
            }
            let rev = tuple::<7>(&tuple::<2>(&self.head)?[0])?[1].clone();
            array([
                self.head.clone(),
                array([]),
                array([]),
                array([bytes(self.base), rev.clone(), rev, bytes([255; 32])]),
                Value::Bool(true),
                Value::Null,
            ])
        };
        Ok(Response {
            status: 200,
            body: encode(&body),
        })
    }
}
fn poll(mac: &mut Replica<'_>, relay: &PagesRelay, day: u64) -> Result<Progress> {
    relay.time.set(NOW + day * DAY);
    mac.local_time = Some((sample(day).wall, sample(day).reading.unwrap()));
    let client = Client::new(relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    mac.periodic_sync(
        &client,
        &READ,
        &READ,
        relay.time.get(),
        128,
        &Workspace::default(),
    )
    .sync
}
#[test]
fn only_confirmation_discards_the_reviewed_edits() -> Result<()> {
    for (floor, reason) in [
        (1, StopReason::MissingProofs),
        (2, StopReason::ClockConflict),
    ] {
        for n in 0..=2 {
            let (db, pins) = setup()?;
            let mut mac = Replica::open(&db, &pins)?;
            confirmed(&mut mac)?;
            mac.image.contact.installed = Some(sample(28));
            mac.save()?;
            mac.queue(vec![item("saved", Verb::Restore)], vec![])?;
            mac.discard_restores(BTreeSet::from([edit("saved").key]), RestoreLoss::RemoteDeletion)?;
            let lost = mac.notices().to_vec();
            assert!(matches!(lost.as_slice(), [Notice::RestoreDiscarded { reason: RestoreLoss::RemoteDeletion, .. }]));
            if n == 2 {
                queue_held_recreation(&mut mac, Plan::Validation)?;
            } else if n == 1 {
                mac.queue(vec![edit("one")], vec![])?;
            }
            let relay = pages(floor, successor()?.1);
            relay.missing.set(true);
            assert!(poll(&mut mac, &relay, 31).is_err());
            let review = mac.review().unwrap();
            assert_eq!((review.reason, review.edits), (reason, n));
            let send = mac.send_status()?;
            assert_eq!((send.pending.edits as usize, send.limit), (n, (n == 2).then_some(Limit::Validation)));
            let anchor = pins.read()?;
            mac.decide(review, false)?;
            assert_eq!(pins.read()?, anchor);
            let mut mac = Replica::open(&db, &pins)?;
            assert!(poll(&mut mac, &relay, 90).is_err());
            assert_eq!(mac.pending(), n);
            assert_eq!(mac.image.revision()?, 1);
            assert_eq!(mac.notices(), lost);
            mac.decide(review, true)?;
            relay.missing.set(false);
            relay.time.set(sample(90).relay);
            let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
            assert_eq!(mac.sync(&client, &READ, &READ, sample(90).relay, 128, &Workspace::default())?, Progress::Current);
            assert_eq!(Replica::open(&db, &pins)?.image.contact.installed.unwrap().relay, sample(90).relay);
            let mac = Replica::open(&db, &pins)?;
            assert_eq!((mac.image.revision()?, mac.pending()), (2, 0));
            assert_eq!(mac.send_status()?.limit, None);
            assert_eq!(mac.notices(), &[lost[0].clone(), Notice::Matched { discarded: n }]);
            let mut mac = Replica::open(&db, &pins)?;
            mac.dismiss_match()?;
            assert_eq!(Replica::open(&db, &pins)?.notices(), lost);
        }
    }
    Ok(())
}
#[test]
fn automatic_reset_rechecks_boot_after_interrupt() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(vec![edit("one")], vec![])?;
    mac.image.recovery = Recovery::Matching { floor: 2, edits: 1, confirmed: false };
    mac.save()?;
    let mut mac = Replica::open(&db, &pins)?;
    let relay = pages(2, successor()?.1);
    let now = NOW + 31 * DAY;
    relay.time.set(now);
    let mut clock = sample(31).reading.unwrap();
    clock.boot = "another boot".into();
    mac.local_time = Some((now, clock));
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert!(mac.sync(&client, &READ, &READ, now, 128, &Workspace::default()).is_err());
    assert_eq!(mac.review().unwrap().reason, StopReason::ClockConflict);
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn interrupted_return_retains_the_original_confirmed_time() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(vec![edit("one")], vec![])?;
    let relay = pages(2, successor()?.1);
    assert!(mac.accept_hint(2)?);
    let mut pace = pace::Pace::default();
    pace.refused(Limit::Ordinary(NOW + 31 * DAY));
    pace.save(&db)?;
    db.execute("UPDATE sync_pace SET retry=?1", [(NOW + 31 * DAY) as i64])?;
    assert_eq!(poll(&mut mac, &relay, 30)?, Progress::Wait(NOW + 31 * DAY));
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.accepted_contact(), Some(NOW));
    assert_eq!(poll(&mut mac, &relay, 31)?, Progress::Current);
    assert_eq!(mac.pending(), 0);
    assert_eq!(mac.send_status()?.limit, None);
    assert_eq!(mac.notices(), &[Notice::Matched { discarded: 1 }]);
    Ok(())
}
struct LoseResponse(Cell<bool>);
impl Transport for LoseResponse {
    fn execute(&self, r: Request) -> Result<Response> {
        let sending = r.url.ends_with("/ack") && r.body != encode(&Value::Null);
        let reply = Http.execute(r)?;
        if sending && self.0.replace(false) {
            return Err(crate::sync::Error::network());
        }
        Ok(reply)
    }
}
#[test]
#[ignore]
fn lost_response_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let (db, pins) = setup()?;
    let relay = LoseResponse(Cell::new(true));
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run = |mac: &mut Replica<'_>, now| {
        mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default())
    };
    let mut mac = Replica::open(&db, &pins)?;
    assert!(run(&mut mac, NOW).ack.unwrap().is_err());
    assert_eq!(mac.accepted_contact(), None);
    let mut mac = Replica::open(&db, &pins)?;
    relay.0.set(true);
    assert!(run(&mut mac, NOW + 1).ack.unwrap().is_err());
    assert_eq!(mac.accepted_contact(), Some(NOW));
    assert_eq!(mac.restore_deadline(), None);
    mac.queue(vec![edit("advance")], vec![])?;
    run(&mut mac, NOW + 2).sync?;
    run(&mut mac, NOW + 3).sync?;
    assert_eq!(mac.accepted_contact(), Some(NOW + 3));
    assert_eq!(Replica::open(&db, &pins)?.restore_deadline(), None);
    Ok(())
}

#[test]
fn reimport_deadline_only_reports_deleted_items() -> Result<()> {
    use crate::sync::{merge::Dot, wire::Clock};
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    let before = ws.clone();
    ws.create_tab("w", "https://gone.test/").unwrap();
    let gone = Key::v1("item", ws.selected("w").unwrap());
    ws.create_tab("w", "https://live.test/").unwrap();
    let live = Key::v1("item", ws.selected("w").unwrap());
    let create = Operation { key: live.clone(), verb: Verb::Create, body: Some(records::project(&ws)?[&live].clone()) };
    let mut ops = records::expand(&create, None)?;
    ops.push(Operation { key: gone.clone(), verb: Verb::Delete, body: None });
    let device = [3; 32];
    mac.image.state.merge_verified(
        Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 }, &[],
        Clock { millis: 11, counter: 0, device }, ops,
    )?;
    mac.queue_workspace(&before, &ws)?;
    let due = mac.blocked_restores();
    assert_eq!(due, std::slice::from_ref(&gone));
    mac.discard_due(due.into_iter().collect())?;
    let mac = Replica::open(&db, &pins)?;
    assert!(mac.image.queue.iter().flat_map(|i| &i.ops).any(|op| op.key == live));
    assert!(matches!(mac.notices(), [Notice::RestoreDiscarded {
        key, url: Some(url), reason: RestoreLoss::RetryDeadline, ..
    }] if *key == gone && url == "https://gone.test/"), "{:?}", mac.notices());
    Ok(())
}

#[test]
fn deadline_notice_keeps_the_local_tab_after_discard() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut ws = Workspace::default();
    ws.profile_bindings
        .insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://recover.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    ws.items.get_mut(&tab).unwrap().title = Some("Recovery".into());
    let key = Key::v1("item", &tab);
    let restore = Operation {
        body: Some(records::project(&ws)?[&key].clone()),
        key: key.clone(),
        verb: Verb::Restore,
    };
    mac.queue(vec![restore], vec![])?;
    ws.items.get_mut(&tab).unwrap().title = Some("Renamed".into());
    mac.queue(
        vec![Operation {
            body: Some(records::project(&ws)?[&key].clone()),
            key: key.clone(),
            verb: Verb::Put,
        }],
        vec![],
    )?;
    mac.discard_due(BTreeSet::from([key.clone()]))?;
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.pending(), 0);
    assert_eq!(
        mac.notices(),
        &[Notice::RestoreDiscarded {
            key,
            title: "Renamed".into(),
            url: Some("https://recover.test".into()),
            reason: RestoreLoss::RetryDeadline,
        }]
    );
    Ok(())
}

#[test]
fn daily_reports_do_not_extend_restore_deadline_across_rotation() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut restore = edit("recover");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore, edit("keep")], vec![])?;
    let original = mac.image.queue[0].id;
    let mut head = successor()?.1;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&head);
    mac.persist(Change::Evidence)?;
    for day in 1..=24 {
        let mut mac = Replica::open(&db, &pins)?;
        if day == 10 {
            let mut late = edit("later");
            late.verb = Verb::Restore;
            mac.queue(vec![late], vec![])?;
        }
        if day == 12 {
            let mut manifest = mac.image.pin.manifest()?;
            let mut scope = tuple::<6>(&manifest.scope)?.clone();
            scope[3] = uint(2);
            manifest.scope = array(scope);
            head = manifest.sign(&A)?;
            mac.image.pin.stored.signed = encode(&head);
            mac.image.state.rotate_verified(&manifest)?;
            mac.persist(Change::Rotate)?;
        }
        let relay = pages(1, head.clone());
        assert!(matches!(poll(&mut mac, &relay, day)?, Progress::Wait(_)));
        assert_eq!(mac.accepted_contact(), Some(NOW + day * DAY));
        if day < 24 {
            assert_eq!(mac.restore_deadline(), Some(NOW + 24 * DAY));
            assert!(mac.notices().is_empty());
            assert_eq!(mac.image.queue[0].id, original);
        }
    }
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.restore_deadline(), None);
    assert_eq!(
        mac.notices(),
        &[
            Notice::RestoreDiscarded {
                key: Key::v1("future", "later"),
                title: "later".into(),
                url: None,
                reason: RestoreLoss::RetryDeadline,
            },
            Notice::RestoreDiscarded {
                key: Key::v1("future", "recover"),
                title: "recover".into(),
                url: None,
                reason: RestoreLoss::RetryDeadline,
            }
        ]
    );
    assert_ne!(mac.image.queue[0].id, original);
    assert_eq!(mac.image.queue[0].ops, vec![edit("keep")]);
    Ok(())
}

#[test]
fn conflicting_signed_head_stops_even_after_restart() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut head = initial().0;
    head.transition = [0; 32];
    let mut relay = pages(1, head.sign(&A)?);
    mac.queue(vec![edit("keep")], vec![])?;
    assert!(poll(&mut mac, &relay, 31).is_err());
    let mut mac = Replica::open(&db, &pins)?;
    relay.head = initial().0.sign(&A)?;
    assert!(poll(&mut mac, &relay, 60).is_err());
    assert!(mac.forked());
    assert!(mac.review().is_none());
    assert_eq!(mac.pending(), 1);
    Ok(())
}
#[test]
#[ignore]
fn long_absence_without_hint_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let (db, pins) = setup()?;
    let client = Client::new(&Http, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let mut mac = Replica::open(&db, &pins)?;
    let run = |mac: &mut Replica<'_>, now| {
        mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default())
    };
    run(&mut mac, NOW).sync?;
    mac.queue(vec![edit("keep")], vec![])?;
    assert_eq!(run(&mut mac, NOW + 30 * DAY).sync?, Progress::Current);
    assert_eq!(mac.image.revision()?, 2);
    assert_eq!(run(&mut mac, NOW + 61 * DAY).sync?, Progress::Current);
    assert!(mac.state().winning().contains_key(&edit("keep").key));
    assert!(mac.notices().is_empty());
    Ok(())
}

struct TimedHttp(Cell<u64>);
impl Transport for TimedHttp {
    fn execute(&self, mut request: Request) -> Result<Response> {
        if request.url.ends_with("/time") {
            request
                .headers
                .push(("X-Test-Clock".into(), (self.0.get() * 1000).to_string()));
        }
        Http.execute(request)
    }
}
fn install_pair(seed: Digest) -> Result<(Connection, Pins)> {
    let (_, dir, pin) = initial();
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let trusted = StatePin::from_trusted(
        &pin.stored.signed,
        vec![(public_key(&A), [1; 16]), (public_key(&[46; 32]), [2; 16])],
        &dir,
        digest(&public_key(&seed)),
    )?;
    Replica::install(&db, &pins, trusted, dir, Map::default(), State::default())?;
    Ok((db, pins))
}
#[test]
#[ignore]
fn collected_reset_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let b = [46; 32];
    let (a, pa) = install_pair(A)?;
    let (other, pb) = install_pair(b)?;
    let start = NOW - 40 * DAY;
    let relay = TimedHttp(Cell::new(start));
    let client = |seed| Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(seed));
    let poll = |mac: &mut Replica<'_>, seed, day: u64| -> Result<()> {
        let now = start + day * DAY;
        relay.0.set(now);
        mac.local_time = Some((now, sample(day).reading.unwrap()));
        let result = mac.periodic_sync(
            &client(seed)?,
            &READ,
            &READ,
            now,
            128,
            &Workspace::default(),
        );
        assert_eq!(result.sync?, Progress::Current);
        assert_eq!(result.ack, Some(Ok(())));
        Ok(())
    };
    let mut mac = Replica::open(&a, &pa)?;
    poll(&mut mac, A, 0)?;
    mac.queue(vec![edit("unsent")], vec![])?;
    let mut peer = Replica::open(&other, &pb)?;
    peer.queue(vec![edit("remote")], vec![])?;
    poll(&mut peer, b, 31)?;
    poll(&mut peer, b, 31)?;
    wait_for_collection(&client(b)?, start + 31 * DAY, 2)?;
    poll(&mut mac, A, 31)?;
    let mut mac = Replica::open(&a, &pa)?;
    assert_eq!(mac.notices(), &[Notice::Matched { discarded: 1 }]);
    assert_eq!(mac.state(), peer.state());
    mac.queue(vec![edit("after")], vec![])?;
    poll(&mut mac, A, 32)?;
    poll(&mut peer, b, 32)?;
    assert_eq!(mac.state(), peer.state());
    Ok(())
}

#[test]
#[ignore]
fn renewal_after_collection_sends_a_pending_edit_http() -> Result<()> {
    return_after_collection(None)
}

#[test]
#[ignore]
fn renewal_after_collection_discards_only_the_restore_http() -> Result<()> {
    return_after_collection(Some(Verb::Restore))
}

#[test]
#[ignore]
fn renewal_after_collection_recreates_on_the_first_sync_http() -> Result<()> {
    return_after_collection(Some(Verb::Create))
}

fn return_after_collection(action: Option<Verb>) -> Result<()> {
    struct Relay(TimedHttp, Cell<bool>);
    impl Transport for Relay {
        fn execute(&self, request: Request) -> Result<Response> {
            if request.url.ends_with("/slot") && self.1.replace(false) {
                return Err(crate::sync::Error::network());
            }
            self.0.execute(request)
        }
    }
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let b = [46; 32];
    let (db, pins) = install_pair(A)?;
    let (other, pb) = install_pair(b)?;
    let start = NOW - 40 * DAY;
    let relay = Relay(TimedHttp(Cell::new(start)), Cell::new(false));
    let client = |seed| Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(seed));
    let run = |mac: &mut Replica<'_>, seed, seconds: u64, periodic| -> Result<Progress> {
        let now = start + seconds;
        relay.0.0.set(now);
        let mut reading = sample(0).reading.unwrap();
        reading.monotonic_millis = seconds * 1000;
        mac.local_time = Some((now, reading));
        let client = client(seed)?;
        if periodic {
            mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default()).sync
        } else {
            mac.sync(&client, &READ, &READ, now, 128, &Workspace::default())
        }
    };
    let mut mac = Replica::open(&db, &pins)?;
    let mut peer = Replica::open(&other, &pb)?;
    assert_eq!(run(&mut mac, A, 0, true)?, Progress::Current);
    peer.queue(vec![edit("remote")], vec![])?;
    assert_eq!(run(&mut peer, b, 0, true)?, Progress::Current);
    if action.is_some() {
        peer.queue(vec![item("remote", Verb::Delete)], vec![])?;
        assert_eq!(run(&mut peer, b, 70, true)?, Progress::Current);
    }
    if action == Some(Verb::Create) {
        assert_eq!(run(&mut mac, A, 140, true)?, Progress::Current);
    } else {
        mac.queue(vec![edit("unsent")], vec![])?;
        relay.1.set(true);
        assert_eq!(run(&mut mac, A, 140, true), Err(crate::sync::Error::network()));
        assert!(!relay.1.get());
        assert_eq!(mac.image.ack_limit, 1);
    }
    if let Some(verb) = action {
        mac.queue(vec![item("remote", verb)], vec![])?;
    }
    let head = peer.image.revision()?;
    assert_eq!(mac.image.revision()?, head);
    assert!(mac.image.pin.floor < head);
    drop(mac);
    assert_eq!(run(&mut peer, b, 31 * DAY, true)?, Progress::Current);
    wait_for_collection(&client(b)?, start + 31 * DAY, head)?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(run(&mut mac, A, 31 * DAY + 70, false)?, Progress::Current);
    assert_eq!(mac.pending(), 0);
    assert_eq!(run(&mut peer, b, 31 * DAY + 140, true)?, Progress::Current);
    if action == Some(Verb::Restore) {
        assert!(matches!(mac.notices(),
            [Notice::RestoreDiscarded { key, reason: RestoreLoss::RemoteDeletion, .. }] if key.id == "remote"
        ));
    } else {
        assert!(mac.notices().is_empty());
    }
    let expected = match action {
        Some(Verb::Restore) => vec!["unsent"],
        Some(Verb::Create) => vec!["remote"],
        _ => vec!["remote", "unsent"],
    };
    assert_eq!(live_keys(&peer), expected);
    Ok(())
}

fn wait_for_collection(client: &Client<'_>, now: u64, head: u64) -> Result<()> {
    let mut floor = 0;
    for _ in 0..40 {
        let response =
            client.state_request(1, &READ, now, "ack", encode(&Value::Null))?;
        let reply = decode(&response.body, LOG_LIMIT)?;
        floor = natural(&tuple::<2>(&tuple::<2>(&reply)?[1])?[0])?;
        if floor == head {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(floor, head);
    Ok(())
}

struct LoseCommit(TimedHttp, Cell<bool>);
impl Transport for LoseCommit {
    fn execute(&self, request: Request) -> Result<Response> {
        let commit = request.url.ends_with("/commit");
        let reply = self.0.execute(request)?;
        if commit && self.1.replace(false) {
            return Err(crate::sync::Error::network());
        }
        Ok(reply)
    }
}

#[test]
#[ignore]
fn lost_commit_reply_after_thirty_days_without_restart_keeps_both_edits_http() -> Result<()> {
    let (_, dir, pin) = initial();
    seed_group(&pin.stored.signed, dir.base)?;
    let b = [46; 32];
    let (db, pins) = install_pair(A)?;
    let (other, pb) = install_pair(b)?;
    let start = NOW - 40 * DAY;
    let relay = LoseCommit(TimedHttp(Cell::new(start)), Cell::new(false));
    let client = |seed| Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(seed));
    let mut mac = Replica::open(&db, &pins)?;
    let mut peer = Replica::open(&other, &pb)?;
    let run = |mac: &mut Replica<'_>, seed, day: u64, periodic| -> Result<Progress> {
        let client = client(seed)?;
        let now = start + day * DAY;
        relay.0.0.set(now);
        mac.local_time = Some((now, sample(day).reading.unwrap()));
        if periodic {
            mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default()).sync
        } else {
            mac.sync(&client, &READ, &READ, now, 128, &Workspace::default())
        }
    };
    assert_eq!(run(&mut mac, A, 0, true)?, Progress::Current);
    mac.queue(vec![edit("sent")], vec![])?;
    relay.1.set(true);
    assert!(run(&mut mac, A, 31, false).is_err());
    assert!(!relay.1.get());
    mac.queue(vec![edit("later")], vec![])?;
    assert_eq!(run(&mut peer, b, 31, true)?, Progress::Current);
    assert!(peer.state().winning().contains_key(&edit("sent").key));
    for _ in 0..40 {
        let response = client(b)?.state_request(1, &READ, start + 31 * DAY, "ack", encode(&Value::Null))?;
        let reply = decode(&response.body, LOG_LIMIT)?;
        assert_eq!(natural(&tuple::<2>(&tuple::<2>(&reply)?[1])?[0])?, 1);
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(run(&mut mac, A, 31, false)?, Progress::Current);
    assert!(mac.notices().is_empty());
    assert_eq!(mac.pending(), 0);
    assert!(mac.state().winning().contains_key(&edit("sent").key));
    assert!(mac.state().winning().contains_key(&edit("later").key));
    Ok(())
}

#[test]
fn remote_deletion_preserves_other_restores_and_edits() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut a = edit("one");
    a.verb = Verb::Restore;
    let mut b = edit("two");
    b.verb = Verb::Restore;
    mac.queue(vec![a.clone(), b.clone(), edit("keep")], vec![])?;
    mac.discard_restores(BTreeSet::from([a.key.clone()]), RestoreLoss::RemoteDeletion)?;
    let relay = pages(1, initial().0.sign(&A)?);
    assert!(matches!(poll(&mut mac, &relay, 1)?, Progress::Wait(_)));
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.image.queue[0].ops, vec![b, edit("keep")]);
    assert_eq!(
        mac.notices(),
        &[Notice::RestoreDiscarded {
            key: a.key,
            title: "one".into(),
            url: None,
            reason: RestoreLoss::RemoteDeletion,
        }]
    );
    Ok(())
}

#[test]
fn failed_reset_validation_keeps_queue_and_fences_old_writer() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(vec![edit("keep")], vec![])?;
    let mut stale = Replica::open(&db, &pins)?;
    let mut head = successor()?.0.manifest()?;
    head.root = [7; 32];
    let relay = pages(2, head.sign(&A)?);
    assert!(poll(&mut mac, &relay, 31).is_err());
    assert!(poll(&mut stale, &relay, 31).is_err());
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.image.revision()?, 1);
    assert_eq!(mac.pending(), 1);
    assert!(mac.notices().is_empty());
    assert!(poll(&mut mac, &relay, 32).is_err());
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn short_absence_and_clock_disagreement_stay_stopped() -> Result<()> {
    for day in [29, 31] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        confirmed(&mut mac)?;
        mac.queue(vec![edit("keep")], vec![])?;
        let relay = pages(2, successor()?.1);
        relay.time.set(NOW + day * DAY);
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        mac.local_time = Some((sample(day).wall, sample(29).reading.unwrap()));
        assert!(
            mac.periodic_sync(
                &client,
                &READ,
                &READ,
                relay.time.get(),
                128,
                &Workspace::default()
            )
            .sync
            .is_err()
        );
        let mut mac = Replica::open(&db, &pins)?;
        assert!(poll(&mut mac, &relay, 90).is_err());
        let review = mac.review().unwrap();
        assert_eq!(review.reason, StopReason::ClockConflict);
        mac.queue(vec![edit("new")], vec![])?;
        assert!(mac.decide(review, true).is_err());
        assert_eq!(mac.pending(), 2);
    }
    Ok(())
}

#[test]
fn verified_rotation_keeps_the_restore_deadline() -> Result<()> {
    verify_rotated_base(false)?;
    verify_rotated_base(true)
}

fn verify_rotated_base(interrupt: bool) -> Result<()> {
    use crate::sync::{
        crypto::Epoch,
        membership::{Genesis, RecoverySelection},

    };
    let genesis = Genesis::generate("https://example.com".into(), [43; 16])?;
    let epoch = genesis.epoch()?;
    let seed = *genesis.keys.signing;
    let local = digest(&public_key(&seed));
    let scope = |e: &Epoch| {
        array([
            uint(2),
            bytes(e.generation()),
            bytes(e.group()),
            uint(e.epoch()),
            uint(e.revision()),
            bytes(e.roster_tip()),
        ])
    };
    let root = |e: &Epoch| state_root(Tree::default().root(), e.base(), &[]);
    let old = Manifest {
        scope: scope(&epoch),
        revision: 1,
        positions: array([]),
        root: root(&epoch),
        transition: epoch.base(),
        parent: None,
        signer: local,
    }
    .sign(&seed)?;
    let dir = Directory {
        base: epoch.base(),
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &encode(&old),
        vec![(public_key(&seed), [1; 16])],
        &dir,
        local,
    )?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    Replica::install(&db, &pins, pin, dir, Map::default(), State::default())?;
    let mut mac = Replica::open(&db, &pins)?;
    let relay = Receipt {
        boundary: array([uint(1), old.clone()]),
        highest: None,
        sent: Default::default(),
    };
    let client = Client::new(
        &relay,
        loopback(),
        epoch.group(),
        epoch.generation(),
        Zeroizing::new(seed),
    )?;
    mac.acknowledge(&Session {
        client: &client,
        epoch: 1,
        keys: ItemKeys::new(&READ, epoch.group(), 1),
        read: &READ,
        seconds: NOW,
        size: 128,
    })
    .unwrap();
    let mut restore = edit("first");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    mac.image.ack_limit = 0;
    mac.image.contact.blocked_since = Some(NOW);
    mac.save()?;
    let (proposal, secrets) = rotation_fixture::rotate(&epoch, &genesis.keys, RecoverySelection {
            lost: &[],
            keep: &[],
        })?;
    let next = Epoch::verify_roster(
        &[genesis.roster, proposal.roster],
        epoch.group(),
        epoch.generation(),
        public_key(&seed),
        &secrets.content,
    )?;
    let hash = hash_value("manifest", &old);
    let signed = Manifest {
        scope: scope(&next),
        revision: 2,
        root: root(&next),
        transition: next.roster_tip(),
        parent: Some(hash),
        signer: local,
        positions: array([]),
    }
    .sign(&seed)?;
    let dir = Directory {
        base: next.base(),
        entries: vec![],
    };
    let link = crypto::item::statement(
        "rotation",
        &array([
            bytes(hash),
            bytes(hash_value("manifest", &signed)),
            bytes(root(&epoch)),
            bytes(root(&next)),
            bytes(next.roster_tip()),
            bytes(next.base()),
            bytes(dir.digest()?),
        ]),
    );
    mac.set_reset_roster(next.roster())?;
    assert!(mac.review().is_none());
    if interrupt {
        db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            BEGIN SELECT RAISE(ABORT, 'interrupted'); END")?;
    }
    let result = mac.change_roster(
        next.roster(),
        &encode(&signed),
        Some((dir, crypto::sign(&seed, &link))),
        &client,
        &genesis.secrets.content,
        &READ,
        NOW + DAY,
    );
    if interrupt {
        assert!(result.is_err());
        db.execute_batch("DROP TRIGGER interrupt")?;
    } else {
        result?;
    }
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.image.revision()?, 2);
    assert_eq!(mac.restore_deadline(), Some(NOW + 23 * DAY));
    assert_eq!(mac.image.directory.base, next.base());
    let mut prior = pages(1, signed);
    prior.base = epoch.base();
    let client = Client::new(&prior, loopback(), next.group(), next.generation(), Zeroizing::new(seed))?;
    let session = mac.image.session(&client, &genesis.secrets.content, &READ, NOW + DAY, 128)?;
    assert!(matches!(mac.receive(&session, &mut None)?, Some(Progress::NewBase)));
    Ok(())
}

#[test]
fn reset_replaces_shared_records_and_keeps_device_preferences() -> Result<()> {
    let (db, pins) = setup()?;
    db.execute_batch(
        "CREATE TABLE records(kind TEXT,id TEXT,body TEXT,PRIMARY KEY(kind,id));
        CREATE TABLE journal(kind TEXT,id TEXT,body TEXT);",
    )?;
    db.execute_batch(crate::sync::store::SCHEMA)?;
    let mut local = Workspace::default();
    local.settings.tooltips_shown = !local.settings.tooltips_shown;
    local.download_device.directory = "/local".into();
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    capture(&tx, &Workspace::default(), &local, None, None)?;
    tx.execute("INSERT INTO sync_removals VALUES(1,3)", [])?;
    tx.commit()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.image.expiry_retry = NOW + DAY;
    mac.save()?;
    let relay = pages(2, successor()?.1);
    assert!(poll(&mut mac, &relay, 1).is_err());
    let review = mac.review().unwrap();
    assert_eq!(review.edits, 1);
    mac.decide(review, false)?;
    assert_eq!(crate::storage::load(&db)?.settings, local.settings);
    mac.decide(review, true)?;
    poll(&mut mac, &relay, 1)?;
    let saved = crate::storage::load(&db)?;
    assert_eq!(saved.settings, Workspace::default().settings);
    assert_eq!(saved.download_device, local.download_device);
    let reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.pending(), 0);
    assert_eq!(reopened.archive_removals()?, 3);
    assert_eq!(reopened.image.expiry_retry, NOW + DAY);
    Ok(())
}

#[test]
fn review_restore_queued_after_quiet_weeks_is_not_discarded_at_once() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let quiet = pages(1, initial().0.sign(&A)?);
    for day in 1..=24 {
        assert_eq!(poll(&mut mac, &quiet, day)?, Progress::Current);
    }
    assert_eq!(mac.restore_deadline(), None);
    let mut restore = edit("recover");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    let head = successor()?.1;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&head);
    mac.persist(Change::Evidence)?;
    let result = poll(&mut mac, &pages(1, head), 24);
    assert!(matches!(result?, Progress::Wait(_)));
    assert_eq!(mac.restore_deadline(), Some(NOW + 47 * DAY));
    assert_eq!(mac.pending(), 1);
    assert!(mac.notices().is_empty());
    Ok(())
}

#[test]
fn review_single_conflict_without_missing_proofs_recovers() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let relay = pages(1, initial().0.sign(&A)?);
    relay.missing.set(true);
    assert_eq!(poll(&mut mac, &relay, 1)?, Progress::Current);
    let second = poll(&mut mac, &relay, 1);
    assert!(mac.review().is_none());
    assert_eq!(second?, Progress::Current);
    Ok(())
}

#[test]
fn confirmation_cannot_discard_a_later_edit() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("one")], vec![])?;
    let relay = pages(2, successor()?.1);
    assert!(poll(&mut mac, &relay, 1).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    mac.queue(vec![edit("two")], vec![])?;
    assert!(poll(&mut mac, &relay, 2).is_err());
    assert_eq!(Replica::open(&db, &pins)?.review().unwrap().edits, 2);
    Ok(())
}

#[test]
fn unavailable_time_does_not_persist_a_clock_conflict() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let relay = pages(2, successor()?.1);
    relay.time.set(0);
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    mac.local_time = Some((sample(31).wall, sample(31).reading.unwrap()));
    assert!(
        mac.sync(
            &client,
            &READ,
            &READ,
            sample(31).relay,
            128,
            &Workspace::default()
        )
        .is_err()
    );
    let mut mac = Replica::open(&db, &pins)?;
    assert!(mac.review().is_none());
    assert_eq!(poll(&mut mac, &relay, 31)?, Progress::Current);
    assert_eq!(mac.image.revision()?, 2);
    Ok(())
}

#[test]
fn a_gap_inside_a_successful_page_preserves_edits() -> Result<()> {
    struct Gap;
    impl Transport for Gap {
        fn execute(&self, r: Request) -> Result<Response> {
            assert!(r.url.ends_with("/page"));
            let mut head = successor()?.0.manifest()?;
            head.revision = 4;
            Ok(Response {
                status: 200,
                body: encode(&array([
                    head.sign(&A)?,
                    array([2, 4].map(|n| array([uint(n), bytes([0])]))),
                    array([]),
                    array([bytes([8; 32]), uint(4), uint(4), bytes([255; 32])]),
                    Value::Bool(false),
                    Value::Null,
                ])),
            })
        }
    }
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    let client = Client::new(&Gap, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert!(
        mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default())
            .is_err()
    );
    assert_eq!(mac.review().unwrap().reason, StopReason::MissingProofs);
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn restore_uses_relay_time_only_while_behind_and_restarts_after_catching_up() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut restore = edit("restore");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore.clone()], vec![])?;
    let mut relay = pages(1, initial().0.sign(&A)?);
    poll(&mut mac, &relay, 25)?;
    assert_eq!(mac.restore_deadline(), None);
    relay.head = successor()?.1;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&relay.head);
    mac.persist(Change::Evidence)?;
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run = |mac: &mut Replica<'_>, day: u64| {
        relay.time.set(if day == 0 { 0 } else { sample(day).relay });
        mac.local_time = Some((sample(100).wall, sample(100).reading.unwrap()));
        mac.periodic_sync(
            &client,
            &READ,
            &READ,
            sample(day.max(26)).relay,
            128,
            &Workspace::default(),
        )
        .sync
    };
    assert!(run(&mut mac, 0).is_err());
    assert_eq!(mac.restore_deadline(), None);
    relay.time.set(sample(27).relay);
    mac.sync(&client, &READ, &READ, sample(27).relay, 128, &Workspace::default())?;
    assert_eq!(Replica::open(&db, &pins)?.restore_deadline(), Some(sample(50).relay));
    relay.time.set(0);
    mac.sync(&client, &READ, &READ, sample(48).relay, 128, &Workspace::default())?;
    run(&mut mac, 49)?;
    assert_eq!(mac.pending(), 1);
    let deadline = sample(50).relay;
    relay.time.set(0);
    assert!(mac.sync(&client, &READ, &READ, deadline, 128, &Workspace::default()).is_err());
    relay.time.set(deadline - 1);
    mac.sync(&client, &READ, &READ, deadline, 128, &Workspace::default())?;
    assert_eq!(mac.pending(), 1);
    relay.time.set(deadline);
    mac.periodic_sync(&client, &READ, &READ, deadline + 60, 128, &Workspace::default()).sync?;
    assert_eq!(mac.pending(), 0);
    assert_eq!(mac.restore_deadline(), None);
    mac.queue(vec![restore], vec![])?;
    let mut next = mac.image.pin.manifest()?;
    next.revision = 3;
    next.parent = Some(mac.image.pin.hash());
    relay.head = next.sign(&A)?;
    mac.image.pin.ancestors.insert(2, mac.image.pin.hash());
    mac.image.pin.stored.signed = encode(&relay.head);
    mac.persist(Change::Evidence)?;
    poll(&mut mac, &relay, 51)?;
    assert_eq!(mac.restore_deadline(), Some(sample(74).relay));
    Ok(())
}

use crate::sync::{
    crypto::Epoch,
    membership::{AdmissionTarget, DeviceKeys, Genesis, Proposal},
    roster::Roster,
};

struct Admissions {
    genesis: Genesis,
    history: Vec<Vec<u8>>,
    peers: Vec<DeviceKeys>,
    heads: Vec<Value>,
    epoch: Epoch,
}
impl Admissions {
    fn new(n: usize) -> Result<Self> {
        let genesis = Genesis::generate("https://example.com".into(), [43; 16])?;
        let mut epoch = genesis.epoch()?;
        let mut history = vec![genesis.roster.clone()];
        let mut peers = vec![];
        let mut heads = vec![];
        for i in 0..=n {
            let signer = if i == 0 {
                &genesis.keys
            } else {
                let peer = DeviceKeys::generate()?;
                let add = Proposal::add(
                    &epoch,
                    &genesis.secrets,
                    peer.admit(&AdmissionTarget::current(&epoch), None)?,
                    None,
                )?;
                history.push(add.roster);
                epoch = Epoch::verify_roster(
                    &history,
                    epoch.group(),
                    epoch.generation(),
                    public_key(&genesis.keys.signing),
                    &genesis.secrets.content,
                )?;
                peers.push(peer);
                peers.last().unwrap()
            };
            heads.push(
                Manifest {
                    scope: array([
                        uint(2),
                        bytes(epoch.generation()),
                        bytes(epoch.group()),
                        uint(epoch.epoch()),
                        uint(epoch.revision()),
                        bytes(epoch.roster_tip()),
                    ]),
                    revision: epoch.revision(),
                    positions: array([]),
                    root: state_root(Tree::default().root(), epoch.base(), &[]),
                    transition: epoch.roster_tip(),
                    parent: heads.last().map(|h| hash_value("manifest", h)),
                    signer: digest(&public_key(&signer.signing)),
                }
                .sign(&signer.signing)?,
            );
        }
        Ok(Self {
            genesis,
            history,
            peers,
            heads,
            epoch,
        })
    }
    fn seed(&self, index: usize) -> Result<()> {
        fixture(
            "seed-state",
            array([
                bytes(encode(&self.heads[index])),
                bytes(public_key(&READ)),
                array(
                    std::iter::once(&self.genesis.keys)
                        .chain(self.peers.iter().take(index))
                        .map(|k| {
                            array([
                                bytes(digest(&public_key(&k.signing))),
                                bytes(public_key(&k.signing)),
                            ])
                        }),
                ),
                bytes(self.epoch.base()),
            ]),
        )
    }
    fn setup(&self) -> Result<(Connection, Pins)> {
        let db = Connection::open_in_memory()?;
        let pins = Pins::default();
        self.install(&db, &pins)?;
        Ok((db, pins))
    }
    fn install(&self, db: &Connection, pins: &Pins) -> Result<()> {
        let key = public_key(&self.genesis.keys.signing);
        let dir = Directory {
            base: self.epoch.base(),
            entries: vec![],
        };
        let pin = StatePin::from_trusted(
            &encode(&self.heads[0]),
            vec![(key, [1; 16])],
            &dir,
            digest(&key),
        )?;
        Replica::install(db, pins, pin, dir, Map::default(), State::default())?;
        let mut mac = Replica::open(db, pins)?;
        mac.image.contact.confirmed = Some((NOW, sample(0)));
        mac.image.contact.installed = Some(sample(0));
        mac.queue(vec![edit("keep")], vec![])?;
        Ok(())
    }
    fn run(&self, mac: &mut Replica<'_>, relay: &dyn Transport, day: u64) -> Result<Progress> {
        let client = Client::new(
            relay,
            loopback(),
            self.epoch.group(),
            self.epoch.generation(),
            Zeroizing::new(*self.genesis.keys.signing),
        )?;
        mac.local_time = Some((sample(day).wall, sample(day).reading.unwrap()));
        mac.sync(
            &client,
            &self.genesis.secrets.content,
            &READ,
            sample(day).relay,
            128,
            &Workspace::default(),
        )
    }
}

#[test]
fn review_roster_change_while_away_offers_reset_or_review() -> Result<()> {
    for (n, day) in [(1, 30), (1, 29), (3, 31)] {
        let a = Admissions::new(n)?;
        let (db, pins) = a.setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.set_reset_roster(a.epoch.roster())?;
        let mut relay = pages(a.epoch.revision(), a.heads[n].clone());
        relay.base = a.epoch.base();
        relay.time.set(sample(day).relay);
        if day < 30 {
            assert!(a.run(&mut mac, &relay, day).is_err());
            assert_eq!(mac.pending(), 1);
            let review = mac.review().unwrap();
            assert_eq!(review.reason, StopReason::ClockConflict);
            mac.decide(review, true)?;
            mac = Replica::open(&db, &pins)?;
            mac.set_reset_roster(a.epoch.roster())?;
        }
        assert_eq!(a.run(&mut mac, &relay, day)?, Progress::Current);
        let mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.pending(), 0);
        assert_eq!(mac.notices(), &[Notice::Matched { discarded: 1 }]);
        for (peer, entry) in a.peers.iter().zip(&a.history[1..]) {
            assert_eq!(
                mac.image.pin.member(digest(&public_key(&peer.signing)))?.1[..],
                digest(entry)[..16]
            );
        }
    }
    Ok(())
}

fn moved_pairing(keys_return: bool) -> Result<()> {
    for other_group in [false, true] {
        let file = tempfile::NamedTempFile::new()?;
        drop(crate::storage::Store::open(file.path()).unwrap());
        let db = Connection::open(file.path())?;
        let pins = std::sync::Arc::new(Pins::default());
        let original = Admissions::new(1)?;
        original.install(&db, &pins)?;
        let local = digest(&public_key(&original.genesis.keys.signing));
        let target = if other_group { Admissions::new(1)? } else { original };
        let candidate = digest(&public_key(&target.peers[0].signing));
        let old = pins.0.lock().unwrap().take().unwrap();
        let (store, _) = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap();
        db.execute("INSERT INTO sync_retirement VALUES (1, zeroblob(32), X'80')", [])?;
        assert!(!store.moved_pairing()?);
        db.execute("INSERT INTO sync_pair_anchor VALUES (X'01', ?1, X'02')", [candidate])?;
        if keys_return {
            pins.compare_and_set(None, &old)?;
            assert!(store.cancel_replica_pairing(local).is_err());
            store.cancel_replica_pairing(candidate)?;
            assert_eq!(pins.read()?.as_ref(), Some(&old));
            *pins.0.lock().unwrap() = None;
            db.execute("INSERT INTO sync_pair_anchor VALUES (X'02', ?1, X'02')", [candidate])?;
        }
        store.remember_missing_keys(target.epoch.roster(), &target.history)?;
        assert!(store.replica_retired()?);
        assert!(store.moved_pairing()?);
        if keys_return {
            let (hash, mut pin, state): (Digest, crate::sync::pins::StoredPin, Option<Value>) = unpack(&old)?;
            pin.local = candidate;
            let changed = pack(&(hash, pin, state))?;
            pins.compare_and_set(None, &changed)?;
            assert!(store.cancel_replica_pairing(candidate).is_err());
            assert!(store.cancel_replica_pairing(local).is_err());
            pins.compare_and_set(Some(&changed), &old)?;
            assert!(!store.replica_retired()?);
            assert!(creator::retired(&db, &*pins, None).is_err());
        }
        assert!(store.cancel_replica_pairing(local).is_err());
        store.cancel_replica_pairing(candidate)?;
        store.cancel_replica_pairing(candidate)?;
        assert_eq!(db.query_row("SELECT count(*) FROM sync_pair_anchor", [], |r| r.get::<_, i64>(0))?, 0);
        if !keys_return {
            assert!(!store.replica_removed()?);
            pins.compare_and_set(None, &old)?;
        }
        assert!(store.replica_installed(local)?);
        assert_eq!(Replica::open(&db, &*pins)?.pending(), 1);
    }
    Ok(())
}

#[test]
fn cancelling_a_moved_pairing_does_not_report_removal() -> Result<()> {
    moved_pairing(false)
}

#[test]
fn cancelling_a_moved_pairing_after_keys_return_keeps_unsent_edits() -> Result<()> {
    moved_pairing(true)
}

#[test]
fn cancelling_a_moved_pairing_preserves_a_newer_pin() -> Result<()> {
    let a = Admissions::new(2)?;
    let file = tempfile::NamedTempFile::new()?;
    drop(crate::storage::Store::open(file.path()).unwrap());
    let db = Connection::open(file.path())?;
    let pins = std::sync::Arc::new(Pins::default());
    a.install(&db, &pins)?;
    *pins.0.lock().unwrap() = None;
    let (store, _) = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap();
    let entries = &a.history[..2];
    let roster = Roster::verify(entries, a.epoch.group(), a.epoch.generation(), public_key(&a.genesis.keys.signing))?;
    store.remember_missing_keys(&roster, entries)?;
    let (later, latest) = a.setup()?;
    let mut mac = Replica::open(&later, &latest)?;
    mac.set_reset_roster(a.epoch.roster())?;
    let mut relay = pages(a.epoch.revision(), a.heads[2].clone());
    relay.base = a.epoch.base();
    relay.time.set(sample(31).relay);
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
    *pins.0.lock().unwrap() = latest.read()?;
    assert!(store.moved_pairing()?);
    assert!(creator::retired(&db, &*pins, None).is_err());
    store.cancel_replica_pairing(a.peers[0].candidate()?.id)?;
    assert_eq!(pins.read()?, latest.read()?);
    assert_eq!(Replica::load_writer(&db, &*pins, true, None)?.pending(), 1);
    Ok(())
}

#[test]
fn wrong_roster_or_unsigned_extension_cannot_reset() -> Result<()> {
    let mut a = Admissions::new(2)?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    assert!(
        mac.set_reset_roster(Admissions::new(1)?.epoch.roster())
            .is_err()
    );
    let mut forged = Manifest::from_signed(&public_key(&a.peers[1].signing), &encode(&a.heads[2]))?;
    forged.signer = digest(&public_key(&A));
    mac.set_reset_roster(a.epoch.roster())?;
    let mut relay = pages(3, forged.sign(&A)?);
    relay.base = a.epoch.base();
    relay.time.set(sample(31).relay);
    assert!(a.run(&mut mac, &relay, 31).is_err());
    assert!(mac.review().is_none());
    assert_eq!(mac.pending(), 1);
    let mut wrong = a.epoch.roster().clone();
    wrong.revisions[0].hash = [0; 32];
    assert!(mac.set_reset_roster(&wrong).is_err());
    let mut missing = a.epoch.roster().clone();
    missing
        .revisions
        .last_mut()
        .unwrap()
        .members
        .remove(&mac.image.pin.stored.local);
    assert!(mac.set_reset_roster(&missing).is_err());
    a.history[1][20] ^= 1;
    assert!(
        Roster::verify(
            &a.history,
            a.epoch.group(),
            a.epoch.generation(),
            public_key(&a.genesis.keys.signing)
        )
        .is_err()
    );
    mac.set_reset_roster(a.epoch.roster())?;
    let mut relay = pages(2, a.heads[1].clone());
    relay.base = a.epoch.base();
    relay.time.set(sample(31).relay);
    assert!(a.run(&mut mac, &relay, 31).is_err());
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}

#[test]
fn only_replacement_of_the_local_writer_fences_the_writer() -> Result<()> {
    use crate::sync::{
        membership::{RecoverySelection},

    };
    let a = Admissions::new(1)?;
    for change in [
        rotation_fixture::rotate(&a.epoch, &a.genesis.keys, RecoverySelection {
                lost: &[],
                keep: &[],
            })?.0,
        Proposal::replace(
            &a.epoch,
            &a.genesis.secrets,
            &a.peers[0],
            &DeviceKeys::generate()?,
            None,
        )?,
        Proposal::replace(
            &a.epoch,
            &a.genesis.secrets,
            &a.genesis.keys,
            &DeviceKeys::generate()?,
            None,
        )?,
    ] {
        let (db, pins) = a.setup()?;
        let mut history = a.history.clone();
        history.push(change.roster);
        let roster = Roster::verify(
            &history,
            a.epoch.group(),
            a.epoch.generation(),
            public_key(&a.genesis.keys.signing),
        )?;
        let mut mac = Replica::open(&db, &pins)?;
        let anchor = pins.read()?;
        mac.set_reset_roster(&roster)?;
        assert_eq!(pins.read()?, anchor);
        assert!(mac.review().is_none());
        struct Collected(PagesRelay, u64);
        impl Transport for Collected {
            fn execute(&self, r: Request) -> Result<Response> {
                assert!(
                    r.url.ends_with(&format!("/epochs/{}/ack", self.1))
                        || (self.1 == 1 && (r.url.ends_with("/epochs/1/page") || r.url.ends_with("/time")))
                );
                self.0.execute(r)
            }
        }
        let epoch = roster.tip().epoch;
        let retained = Collected(pages(1, a.heads[0].clone()), epoch);
        assert_eq!(a.run(&mut mac, &retained, 31)?, Progress::NewBase);
        let forged = array([tuple::<2>(&a.heads[1])?[0].clone(), bytes([0; 64])]);
        assert!(
            a.run(&mut mac, &Collected(pages(2, forged), epoch), 31)
                .is_err()
        );
        assert_eq!(pins.read()?, anchor);
        assert!(mac.review().is_none());
        let relay = Collected(pages(2, a.heads[1].clone()), epoch);
        if epoch > 1 {
            assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::NewBase);
            assert_eq!(pins.read()?, anchor);
            continue;
        }
        assert!(a.run(&mut mac, &relay, 31).is_err());
        let mut mac = Replica::open(&db, &pins)?;
        if roster.tip().members.contains_key(&mac.image.pin.stored.local) {
            let review = mac.review().unwrap();
            assert_eq!(review.reason, StopReason::ClockConflict);
            mac.decide(review, true)?;
            continue;
        }
        assert!(mac.review().is_none());
        assert!(mac.replaced_by().is_some());
        let anchor = pins.read()?;
        assert!(a.run(&mut mac, &pages(2, a.heads[1].clone()), 31).is_err());
        assert_eq!(pins.read()?, anchor);
        assert_eq!(mac.pending(), 1);
    }
    Ok(())
}

#[test]
#[ignore]
fn collected_admission_http() -> Result<()> {
    let a = Admissions::new(2)?;
    let (db, pins) = a.setup()?;
    a.seed(1)?;
    let key = public_key(&a.peers[1].signing);
    fixture(
        "admit-state",
        array([a.heads[2].clone(), bytes(key), bytes(digest(&key))]),
    )?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(a.epoch.roster())?;
    assert_eq!(
        a.run(&mut mac, &TimedHttp(Cell::new(sample(31).relay)), 31)?,
        Progress::Current
    );
    assert_eq!(mac.image.revision()?, 3);
    assert_eq!(mac.notices(), &[Notice::Matched { discarded: 1 }]);
    Ok(())
}

struct Attempt {
    pages: PagesRelay,
    released: Cell<bool>,
    times: Cell<usize>,
}
impl Transport for Attempt {
    fn execute(&self, r: Request) -> Result<Response> {
        if r.url.ends_with("/time") {
            self.times.set(self.times.get() + 1);
        }
        if r.url.ends_with("/slot") {
            let ticket = array([
                decode(&r.body, LOG_LIMIT)?,
                bytes([9; 16]),
                uint(NOW),
                uint(NOW + 5),
                bytes(hash_value("manifest", &self.pages.head)),
                uint(3),
            ]);
            return Ok(Response {
                status: 200,
                body: encode(&array([ticket, self.pages.head.clone(), uint(self.pages.floor)])),
            });
        }
        if r.url.ends_with("/release") {
            assert_eq!(tuple::<6>(&decode(&r.body, LOG_LIMIT)?)?[1], bytes([9; 16]));
            self.released.set(true);
            return Ok(Response {
                status: 200,
                body: encode(&Value::Null),
            });
        }
        if r.url.ends_with("/commit") {
            if self.pages.time.get() == NOW {
                return Err(crate::sync::Error::network());
            }
            assert!(self.released.get());
            return Ok(Response {
                status: 409,
                body: encode(&array([uint(409), Value::Null])),
            });
        }
        self.pages.execute(r)
    }
}

#[test]
fn receipt_matches_own_commit_with_or_without_saved_attempt() -> Result<()> {
    for keep in [true, false] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.image.pin.ancestors.insert(1, initial().2.hash());
        mac.image.pin.stored.signed = encode(&successor()?.1);
        mac.persist(Change::Evidence)?;
        mac.queue(vec![edit("sent")], vec![])?;
        let relay = Attempt {
            pages: pages(1, successor()?.1),
            released: Cell::new(false),
            times: Cell::new(0),
        };
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        assert!(mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default()).is_err());
        let raw = mac.image.attempt.clone().unwrap();
        let commit = decode(&raw, LOG_LIMIT)?;
        let [proof, _] = tuple(&commit)?;
        mac.record_receipt(&array([uint(3), bytes(request_digest(&raw)?)]))?;
        if !keep { mac.image.attempt = None; }
        mac.save()?;
        let mut resumed = Replica::open(&db, &pins)?;
        assert!(resumed.image.matches_commit(proof)?);
        resumed.inspect_copy_proof(proof)?;
        resumed.apply_receipt(&ItemKeys::new(&READ, [42; 16], 1), &commit)?;
        assert_eq!(Replica::open(&db, &pins)?.pending(), 0);
    }
    Ok(())
}

#[test]
fn expired_attempt_releases_its_ticket_before_reconciliation() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut restore = edit("recover");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&successor()?.1);
    mac.persist(Change::Evidence)?;
    let relay = Attempt {
        pages: pages(1, successor()?.1),
        released: Cell::new(false),
        times: Cell::new(0),
    };
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run = |mac: &mut Replica<'_>| {
        mac.periodic_sync(
            &client,
            &READ,
            &READ,
            relay.pages.time.get(),
            128,
            &Workspace::default(),
        )
        .sync
    };
    assert!(run(&mut mac).is_err());
    assert!(mac.image.attempt.is_some());
    assert_eq!(relay.times.replace(0), 1);
    relay.pages.time.set(sample(23).relay);
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(run(&mut mac)?, Progress::Current);
    assert!(relay.released.get());
    assert_eq!(relay.times.get(), 1);
    assert_eq!(mac.pending(), 0);
    Ok(())
}

struct MissingPages(PagesRelay);
impl Transport for MissingPages {
    fn execute(&self, r: Request) -> Result<Response> {
        self.0.missing.set(true);
        self.0.execute(r)
    }
}
#[test]
fn missing_proofs_at_the_floor_never_reset_automatically() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(vec![edit("keep")], vec![])?;
    let relay = MissingPages(pages(1, successor()?.1));
    relay.0.time.set(sample(31).relay);
    mac.local_time = Some((sample(31).wall, sample(31).reading.unwrap()));
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert!(
        mac.sync(
            &client,
            &READ,
            &READ,
            sample(31).relay,
            128,
            &Workspace::default()
        )
        .is_err()
    );
    assert_eq!(
        mac.review().map(|r| r.reason),
        Some(StopReason::MissingProofs)
    );
    assert_eq!(mac.pending(), 1);
    Ok(())
}
fn behind(mac: &mut Replica<'_>) -> Result<Value> {
    let head = successor()?.1;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&head);
    mac.persist(Change::Evidence)?;
    Ok(head)
}
#[test]
fn discarding_one_restore_keeps_the_limit_and_start() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut a = edit("one");
    a.verb = Verb::Restore;
    let mut b = edit("two");
    b.verb = Verb::Restore;
    mac.queue(vec![a.clone(), b], vec![])?;
    let relay = pages(1, behind(&mut mac)?);
    poll(&mut mac, &relay, 1)?;
    mac.discard_restores(BTreeSet::from([a.key]), RestoreLoss::RemoteDeletion)?;
    poll(&mut mac, &relay, 5)?;
    assert_eq!(mac.blocked_restores().len(), 1);
    assert_eq!(mac.image.ack_limit, 1);
    assert_eq!(mac.restore_deadline(), Some(sample(24).relay));
    Ok(())
}
#[test]
fn waiting_edit_does_not_start_the_deadline() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("waiting")], vec![])?;
    let relay = pages(1, behind(&mut mac)?);
    poll(&mut mac, &relay, 1)?;
    assert_eq!(mac.restore_deadline(), None);
    assert_eq!(mac.image.ack_limit, 1);
    let mut restore = edit("late");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    poll(&mut mac, &relay, 25)?;
    assert_eq!(mac.restore_deadline(), Some(sample(48).relay));
    assert_eq!(mac.pending(), 2);
    Ok(())
}
#[test]
fn head_with_another_roster_hash_is_rejected() -> Result<()> {
    let a = Admissions::new(1)?;
    let (db, pins) = a.setup()?;
    let mut head = Manifest::from_signed(&public_key(&a.peers[0].signing), &encode(&a.heads[1]))?;
    let mut scope = tuple::<6>(&head.scope)?.clone();
    scope[5] = bytes([9; 32]);
    head.scope = array(scope);
    let mut relay = pages(2, head.sign(&a.peers[0].signing)?);
    relay.base = a.epoch.base();
    relay.time.set(sample(31).relay);
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(a.epoch.roster())?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    assert_eq!(mac.pending(), 1);
    Ok(())
}
#[test]
fn boundary_and_head_rosters_differ() -> Result<()> {
    let a = Admissions::new(3)?;
    for (floor, forge) in [(2, false), (3, false), (2, true)] {
        let (db, pins) = a.setup()?;
        struct Split(PagesRelay, u64, Value);
        impl Transport for Split {
            fn execute(&self, r: Request) -> Result<Response> {
                if r.url.ends_with("/ack") {
                    return Ok(Response {
                        status: 200,
                        body: encode(&array([Value::Null, array([uint(self.1), self.2.clone()])])),
                    });
                }
                if r.url.ends_with("/page") && r.body == encode(&array([text("start")])) {
                    return Ok(Response { status: 200, body: encode(&array([
                        self.0.head.clone(), array([uint(self.1), self.2.clone()]), bytes(self.0.base), bytes([]),
                    ])) });
                }
                self.0.execute(r)
            }
        }
        let mut relay = pages(floor, a.heads[3].clone());
        relay.base = a.epoch.base();
        relay.time.set(sample(31).relay);
        let boundary = if forge {
            let mut m =
                Manifest::from_signed(&public_key(&a.peers[0].signing), &encode(&a.heads[1]))?;
            m.signer = digest(&public_key(&a.peers[2].signing));
            m.sign(&a.peers[2].signing)?
        } else {
            a.heads[floor as usize - 1].clone()
        };
        let relay = Split(relay, floor, boundary);
        let mut mac = Replica::open(&db, &pins)?;
        mac.set_reset_roster(a.epoch.roster())?;
        let result = a.run(&mut mac, &relay, 31);
        assert_eq!(result.is_ok(), !forge);
        assert_eq!(mac.pending(), usize::from(forge));
    }
    Ok(())
}
#[test]
fn restore_after_blocker_sent_while_edit_waits() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("waiting")], vec![])?;
    let head = successor()?.1;
    mac.image.pin.ancestors.insert(1, initial().2.hash());
    mac.image.pin.stored.signed = encode(&head);
    mac.image.contact.blocked_since = Some(NOW);
    mac.persist(Change::Evidence)?;
    let relay = pages(1, head);
    poll(&mut mac, &relay, 1)?;
    assert_eq!(mac.restore_deadline(), None);
    assert_eq!(mac.image.ack_limit, 1);
    let mut restore = edit("late");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    poll(&mut mac, &relay, 24)?;
    assert_eq!(mac.pending(), 2);
    assert_eq!(mac.restore_deadline(), Some(sample(47).relay));
    Ok(())
}

#[test]
fn replacement_follows_the_signed_chain_with_a_reset_roster() -> Result<()> {
    let a = Admissions::new(1)?;
    let replacement = DeviceKeys::generate()?;
    let mut history = a.history.clone();
    history.push(
        Proposal::replace(
            &a.epoch,
            &a.genesis.secrets,
            &a.peers[0],
            &replacement,
            None,
        )?
        .roster,
    );
    let seed = *a.genesis.keys.signing;
    let roster = Roster::verify(
        &history,
        a.epoch.group(),
        a.epoch.generation(),
        public_key(&seed),
    )?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let relay = pages(1, a.heads[0].clone());
    let client = Client::new(
        &relay,
        loopback(),
        a.epoch.group(),
        a.epoch.generation(),
        Zeroizing::new(seed),
    )?;
    let mut head = Manifest::from_signed(&public_key(&a.peers[0].signing), &encode(&a.heads[1]))?;
    let mut scope = tuple::<6>(&head.scope)?.clone();
    scope[4] = uint(3);
    scope[5] = bytes(roster.tip().hash);
    head.scope = array(scope);
    head.revision = 3;
    head.transition = roster.tip().hash;
    head.parent = Some(hash_value("manifest", &a.heads[1]));
    head.signer = digest(&public_key(&replacement.signing));
    mac.set_reset_roster(&roster)?;
    let mut bad = a.heads[1].clone();
    bad.as_array_mut().unwrap()[1] = bytes([0; 64]);
    assert_eq!(
        mac.change_roster(&roster, &encode(&bad), None, &client, &a.genesis.secrets.content, &READ, NOW),
        Err(invalid("Invalid sync signature"))
    );
    for signed in [&a.heads[1], &head.sign(&replacement.signing)?] {
        mac.change_roster(
            &roster,
            &encode(signed),
            None,
            &client,
            &a.genesis.secrets.content,
            &READ,
            NOW,
        )?;
    }
    let mac = Replica::open(&db, &pins)?;
    assert_eq!((mac.image.revision()?, mac.pending()), (3, 1));
    assert!(mac.review().is_none());
    Ok(())
}

#[test]
fn missing_reset_roster_leaves_the_pin_and_queue_unchanged() -> Result<()> {
    let a = Admissions::new(1)?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut relay = pages(2, a.heads[1].clone());
    relay.base = a.epoch.base();
    relay.time.set(sample(31).relay);
    let anchor = pins.read()?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::ResetRoster);
    assert_eq!(pins.read()?, anchor);
    assert!(mac.review().is_none());
    assert_eq!(mac.pending(), 1);
    mac.set_reset_roster(a.epoch.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
    Ok(())
}

#[test]
fn reopened_confirmed_reset_asks_for_the_roster() -> Result<()> {
    let a = Admissions::new(1)?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(a.epoch.roster())?;
    let mut relay = pages(2, a.heads[1].clone());
    relay.base = a.epoch.base();
    relay.time.set(sample(29).relay);
    assert!(a.run(&mut mac, &relay, 29).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    let mut mac = Replica::open(&db, &pins)?;
    let anchor = pins.read()?;
    assert_eq!(a.run(&mut mac, &relay, 29)?, Progress::ResetRoster);
    assert_eq!(pins.read()?, anchor);
    assert_eq!(mac.pending(), 1);
    mac.set_reset_roster(a.epoch.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 29)?, Progress::Current);
    Ok(())
}

fn rotated_admissions() -> Result<(Admissions, Epoch, Zeroizing<Digest>)> {
    rotate_group(Admissions::new(0)?)
}

fn rotate_group(a: Admissions) -> Result<(Admissions, Epoch, Zeroizing<Digest>)> {
    use crate::sync::{
        membership::{RecoverySelection},

    };
    let (proposal, secrets) = rotation_fixture::rotate(&a.epoch, &a.genesis.keys, RecoverySelection {
            lost: &[],
            keep: &[],
        })?;
    let mut history = a.history.clone();
    history.push(proposal.roster);
    let content = secrets.content;
    let next = Epoch::verify_roster(
        &history,
        a.epoch.group(),
        a.epoch.generation(),
        public_key(&a.genesis.keys.signing),
        &content,
    )?;
    Ok((a, next, content))
}

#[test]
fn late_rotation_by_this_mac_still_prompts_for_the_new_phrase() -> Result<()> {
    let (a, next, _) = rotated_admissions()?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(next.roster())?;
    mac.image.rotation_install = mac.resolve_rotation(next.roster())?;
    mac.persist(Change::Receive {
        rotated: true, state: &mac.image.state.clone(), map: &mac.image.map.clone(), released: BTreeSet::new(),
        local_deletions: BTreeMap::new(), foreign: BTreeSet::new(), removed: 0,
    })?;
    let reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.rotation_status(&a.genesis.keys)?, Some(RotationStatus::Unseen(next.roster_tip())));
    Ok(())
}

#[test]
fn staged_membership_pages_come_before_the_boundary() -> Result<()> {
    let (a, next, _) = rotated_admissions()?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let anchor = pins.read()?;
    db.execute("INSERT INTO sync_pages VALUES(-1,x'00')", [])?;
    mac.set_reset_roster(next.roster())?;
    let newer = Admissions::new(1)?;
    let relay = pages(2, newer.heads[1].clone());
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::NewBase);
    assert_eq!(pins.read()?, anchor);
    assert!(mac.review().is_none());
    Ok(())
}

#[test]
fn discard_counts_only_edits_with_surviving_operations() -> Result<()> {
    let (db, pins) = setup()?;
    db.execute(
        "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
        [],
    )?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut restore = edit("restore");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore.clone()], vec![])?;
    mac.enqueue(vec![edit("restore")], vec![restore.body.clone()], vec![])?;
    mac.enqueue(
        vec![edit("restore"), edit("keep")],
        vec![restore.body.clone(), None],
        vec![],
    )?;
    mac.enqueue(vec![edit("keep")], vec![edit("keep").body], vec![])?;
    mac.schedule(NOW, false)?;
    poll(&mut mac, &pages(1, initial().0.sign(&A)?), 1)?;
    assert_eq!(mac.image.queue.len(), 1);
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.pending(), 4);
    assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, 4);
    mac.discard_due(BTreeSet::from([restore.key]))?;
    poll(&mut mac, &pages(1, initial().0.sign(&A)?), 2)?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.image.queue[0].ops, vec![edit("keep")]);
    assert_eq!(mac.pending(), 2);
    assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, 2);
    assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
    assert_eq!(mac.review().unwrap().edits, 2);
    Ok(())
}

#[test]
fn pending_count_includes_captured_clear_once_across_import() -> Result<()> {
    let (db, pins) = setup()?;
    db.execute(
        "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
        [],
    )?;
    let mut mac = Replica::open(&db, &pins)?;
    let ids = (0..65)
        .chain([0])
        .map(|n| n.to_string())
        .collect::<Vec<_>>();
    mac.image.queue_clear(&ids, &Workspace::default())?;
    assert_eq!(mac.image.queue.len(), 2);
    assert_eq!(mac.image.queue[1].ops.len(), 1);
    for clear in mac.image.queue.drain(..) {
        enqueue_captured(&db, &clear)?;
    }
    assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, 1);
    mac.save_pending()?;
    assert_eq!(mac.pending(), 1);
    assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, 1);
    db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica BEGIN SELECT RAISE(ABORT,'interrupted'); END")?;
    assert!(mac.queue(vec![edit("later")], vec![]).is_err());
    db.execute_batch("DROP TRIGGER interrupt")?;
    assert_eq!(pending_count(&db.unchecked_transaction()?)?.edits, 2);
    assert_eq!(Replica::open(&db, &pins)?.pending(), 2);
    Ok(())
}

#[test]
fn confirmed_reset_checks_limits_for_an_edit_during_receive() -> Result<()> {
    struct Late<'a>(&'a Connection, PagesRelay, Cell<bool>, Cell<bool>);
    impl Transport for Late<'_> {
        fn execute(&self, r: Request) -> Result<Response> {
            if r.url.ends_with("/page") && r.body == encode(&array([text("start")])) {
                self.2.set(true);
            } else if r.url.ends_with("/page")
                && tuple::<3>(&decode(&r.body, LOG_LIMIT)?)?[0] == uint(2)
                && self.2.replace(false)
            {
                let (db, pins) = setup()?;
                let mut writer = Replica::open(&db, &pins)?;
                writer.queue(vec![edit("late")], vec![])?;
                self.0.execute(
                    "INSERT INTO sync_outbox(intent,status) VALUES(?1,'state')",
                    [pack(&writer.image.queue[0])?],
                )?;
            }
            if r.url.ends_with("/limits") {
                self.3.set(true);
                return Ok(Response {
                    status: 200,
                    body: encode(&array(
                        [
                            0,
                            0,
                            0,
                            0,
                            0,
                            0,
                            50000,
                            0,
                            pace::midnight(self.1.time.get()),
                        ]
                        .map(uint),
                    )),
                });
            }
            assert!(!r.url.ends_with("/slot"));
            self.1.execute(r)
        }
    }
    let (db, pins) = setup()?;
    db.execute_batch(
        "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
    )?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let now = sample(29).relay;
    mac.schedule(now, true)?;
    let relay = pages(2, successor()?.1);
    assert!(poll(&mut mac, &relay, 29).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    let late = Late(&db, relay, Cell::new(false), Cell::new(false));
    let client = Client::new(&late, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let result = mac
        .periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default())
        .sync?;
    assert!(late.3.get());
    assert_eq!(result, Progress::Wait((now / DAY + 1) * DAY));
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn rotation_cancels_confirmation_only_after_a_verified_boundary() -> Result<()> {
    let (a, next, _) = rotated_admissions()?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    let anchor = pins.read()?;
    mac.set_reset_roster(next.roster())?;
    struct Offline;
    impl Transport for Offline {
        fn execute(&self, _: Request) -> Result<Response> {
            Err(crate::sync::Error::network())
        }
    }
    assert!(a.run(&mut mac, &Offline, 31).is_err());
    assert_eq!(pins.read()?, anchor);
    let bad = Receipt {
        boundary: array([uint(1), Value::Null]),
        highest: None,
        sent: Default::default(),
    };
    assert!(a.run(&mut mac, &bad, 31).is_err());
    assert_eq!(pins.read()?, anchor);
    let mut mac = Replica::open(&db, &pins)?;
    assert!(matches!(mac.image.recovery, Recovery::Matching { .. }));
    mac.set_reset_roster(next.roster())?;
    let valid = Receipt {
        boundary: array([uint(1), a.heads[0].clone()]),
        highest: None,
        sent: Default::default(),
    };
    db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica BEGIN SELECT RAISE(ABORT,'interrupted'); END")?;
    assert!(a.run(&mut mac, &valid, 31).is_err());
    db.execute_batch("DROP TRIGGER interrupt")?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.ensure_running()?;
    assert_eq!(mac.pending(), 1);
    assert!(mac.notices().is_empty());
    mac.queue(vec![edit("later")], vec![])?;
    assert_eq!(a.run(&mut mac, &Missing, 31)?, Progress::NewBase);
    assert!(mac.review().is_none());
    assert_eq!(mac.pending(), 2);
    Ok(())
}

#[test]
fn rotation_retries_page_conflicts_before_reporting_missing_proofs() -> Result<()> {
    let mut download = RotationDownload::default();
    let mut requests = 0;
    let available = download.read(1, 2, |_| {
        requests += 1;
        Err(crate::sync::Error::http(409))
    })?;
    assert!(!available);
    assert_eq!(requests, 2);
    Ok(())
}

struct Missing;
impl Transport for Missing {
    fn execute(&self, r: Request) -> Result<Response> {
        assert!(r.url.ends_with("/page") || r.url.ends_with("/ack"));
        Ok(Response {
            status: 409,
            body: encode(&array([uint(409), Value::Null])),
        })
    }
}

struct BoundaryHttp(Cell<bool>);
impl Transport for BoundaryHttp {
    fn execute(&self, r: Request) -> Result<Response> {
        if r.url.ends_with("/ack") && decode(&r.body, LOG_LIMIT)?.is_null() {
            self.0.set(true);
        }
        Http.execute(r)
    }
}

#[test]
#[ignore]
fn replacement_reset_roster_http() -> Result<()> {
    let a = Admissions::new(1)?;
    a.seed(1)?;
    let local = *a.genesis.keys.signing;
    let peer = *a.peers[0].signing;
    let (db, pins) = install_peer(&a, &local)?;
    let (other, remote) = install_peer(&a, &peer)?;
    let relay = BoundaryHttp(Cell::new(false));
    let client = |seed| {
        Client::new(
            &relay,
            loopback(),
            a.epoch.group(),
            a.epoch.generation(),
            Zeroizing::new(seed),
        )
    };
    let content = &a.genesis.secrets.content;
    let mut writer = Replica::open(&other, &remote)?;
    writer.queue(vec![edit("remote")], vec![])?;
    assert_eq!(
        writer.sync(
            &client(peer)?,
            content,
            &READ,
            NOW,
            128,
            &Workspace::default()
        )?,
        Progress::Current
    );
    let (next, replacement) = replacement_epoch(&a)?;
    let roster = next.roster();
    let key = public_key(&replacement.signing);
    let signed = replacement_head(
        writer.image.pin.manifest()?,
        writer.image.pin.hash(),
        &next,
        &replacement.signing,
    )?;
    fixture(
        "replace-state",
        array([
            signed.clone(),
            bytes(key),
            bytes(digest(&key)),
            bytes(digest(&public_key(&peer))),
        ]),
    )?;
    let (away, prior) = a.setup()?;
    let mut returning = Replica::open(&away, &prior)?;
    returning.set_reset_roster(roster)?;
    assert!(a.run(&mut returning, &relay, 31).is_err());
    assert_eq!(returning.review().unwrap().reason, StopReason::ClockConflict);
    assert_eq!(returning.pending(), 1);
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    mac.set_reset_roster(roster)?;
    relay.0.set(false);
    assert_eq!(a.run(&mut mac, &relay, 0)?, Progress::NewBase);
    assert!(relay.0.get());
    mac.change_roster(
        roster,
        &encode(&signed),
        None,
        &client(local)?,
        content,
        &READ,
        NOW,
    )?;
    assert_eq!((mac.image.revision()?, mac.pending()), (4, 1));
    assert!(mac.state().winning().contains_key(&edit("remote").key));
    assert_eq!(a.run(&mut mac, &relay, 0)?, Progress::Current);
    assert_eq!(mac.pending(), 0);
    Ok(())
}

#[test]
#[ignore]
fn collected_rotation_stops_after_admission_http() -> Result<()> {
    let (a, next, content) = rotate_group(Admissions::new(1)?)?;
    a.seed(1)?;
    let (db, pins) = a.setup()?;
    let head = Manifest::from_signed(&public_key(&a.peers[0].signing), &encode(&a.heads[1]))?;
    let seed = &a.genesis.keys.signing;
    let signed = replacement_head(head, hash_value("manifest", &a.heads[1]), &next, seed)?;
    let read = crypto::epoch_key(&content, next.group(), next.epoch(), "relay");
    fixture("rotate-state", array([signed, bytes(next.base()), bytes(public_key(&read)), uint(0)]))?;
    let relay = BoundaryHttp(Cell::new(false));
    let client = Client::new(&relay, loopback(), next.group(), next.generation(), Zeroizing::new(**seed))?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(next.roster())?;
    assert_eq!(mac.sync(&client, &a.genesis.secrets.content, &read, NOW, 128, &Workspace::default())?, Progress::NewBase);
    assert!(relay.0.get());
    let reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.pending(), 1);
    assert!(reopened.review().is_none());
    assert_eq!(reopened.image.revision()?, 1);
    Ok(())
}

#[test]
#[ignore]
fn rotation_reset_roster_http() -> Result<()> {
    let (a, next, new_content) = rotated_admissions()?;
    a.seed(0)?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    let seed = *a.genesis.keys.signing;
    let mut head = mac.image.pin.manifest()?;
    let prior = head.root;
    let parent = mac.image.pin.hash();
    let mut scope = tuple::<6>(&head.scope)?.clone();
    scope[3] = uint(next.epoch());
    scope[4] = uint(next.revision());
    scope[5] = bytes(next.roster_tip());
    head.scope = array(scope);
    head.parent = Some(parent);
    head.revision += 1;
    head.root = state_root(Tree::default().root(), next.base(), &[]);
    head.transition = next.roster_tip();
    let signed = head.sign(&seed)?;
    let dir = Directory {
        base: next.base(),
        entries: vec![],
    };
    let link = crypto::item::statement(
        "rotation",
        &array([
            bytes(parent),
            bytes(hash_value("manifest", &signed)),
            bytes(prior),
            bytes(head.root),
            bytes(next.roster_tip()),
            bytes(next.base()),
            bytes(dir.digest()?),
        ]),
    );
    let read = crypto::epoch_key(&new_content, next.group(), next.epoch(), "relay");
    fixture(
        "rotate-state",
        array([
            signed.clone(),
            bytes(next.base()),
            bytes(public_key(&read)),
            uint(0),
        ]),
    )?;
    let relay = BoundaryHttp(Cell::new(false));
    let client = Client::new(
        &relay,
        loopback(),
        a.epoch.group(),
        a.epoch.generation(),
        Zeroizing::new(seed),
    )?;
    mac.set_reset_roster(next.roster())?;
    let content = &a.genesis.secrets.content;
    assert_eq!(
        mac.sync(&client, content, &read, NOW, 128, &Workspace::default())?,
        Progress::NewBase
    );
    assert!(relay.0.get());
    let mut mac = Replica::open(&db, &pins)?;
    mac.change_roster(
        next.roster(),
        &encode(&signed),
        Some((dir, crypto::sign(&seed, &link))),
        &client,
        content,
        &read,
        NOW,
    )?;
    assert_eq!((mac.image.revision()?, mac.pending()), (2, 1));
    assert_eq!(
        mac.sync(
            &client,
            &new_content,
            &read,
            NOW,
            128,
            &Workspace::default()
        )?,
        Progress::Current
    );
    assert_eq!(mac.pending(), 0);
    assert!(mac.state().winning().contains_key(&edit("keep").key));
    assert!(mac.notices().is_empty());
    Ok(())
}

struct ResetPages {
    head: Value,
    missing: u64,
    boundary: Value,
    base: Digest,
    partial: bool,
    rows: Value,
}
impl Transport for ResetPages {
    fn execute(&self, r: Request) -> Result<Response> {
        let action = r.url.rsplit('/').next().unwrap().to_owned();
        let conflict = || Response {
            status: 409,
            body: encode(&array([uint(409), Value::Null])),
        };
        let value = match action.as_str() {
            "ack" => array([Value::Null, array([uint(1), self.boundary.clone()])]),
            "time" => array([uint(sample(31).relay), bytes([43; 16])]),
            "limits" => array([0, 0, 0, 0, 0, 0, 0, 0, sample(32).relay].map(uint)),
            "page" => {
                let q = decode(&r.body, LOG_LIMIT)?;
                if q == array([text("start")]) {
                    return Ok(Response { status: 200, body: encode(&array([
                        self.head.clone(), array([uint(1), self.boundary.clone()]), bytes(self.base), bytes([]),
                    ])) });
                }
                let cursor = &tuple::<3>(&q)?[0];
                let rev = tuple::<7>(&tuple::<2>(&self.head)?[0])?[1].clone();
                let first = matches!(cursor, Value::Integer(_));
                if *cursor == uint(self.missing) {
                    return Ok(conflict());
                }
                if !first && self.partial {
                    let at = &tuple::<4>(cursor)?[3];
                    if *at != bytes([255; 32]) {
                        return Err(crate::sync::Error::network());
                    }
                    return Ok(Response {
                        status: 200,
                        body: encode(&array([
                            self.head.clone(),
                            array([]),
                            array([array([uint(1), bytes([1; 32]), bytes([])])]),
                            array([bytes(self.base), rev, uint(1), bytes([1; 32])]),
                            Value::Bool(false),
                            Value::Null,
                        ])),
                    });
                }
                array([
                    self.head.clone(),
                    array([]),
                    if first { array([]) } else { self.rows.clone() },
                    array([bytes(self.base), rev.clone(), rev, bytes([255; 32])]),
                    Value::Bool(true),
                    Value::Null,
                ])
            }
            _ => return Err(crate::sync::Error::network()),
        };
        Ok(Response {
            status: 200,
            body: encode(&value),
        })
    }
}
fn install_peer(a: &Admissions, seed: &Digest) -> Result<(Connection, Pins)> {
    let mut members = vec![(public_key(&a.genesis.keys.signing), [1; 16])];
    for (index, peer) in a.peers.iter().enumerate() {
        members.push((public_key(&peer.signing), [index as u8 + 2; 16]));
    }
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let dir = Directory {
        base: a.epoch.base(),
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &encode(a.heads.last().unwrap()),
        members,
        &dir,
        digest(&public_key(seed)),
    )?;
    Replica::install(&db, &pins, pin, dir, Map::default(), State::default())?;
    Ok((db, pins))
}
fn replacement_epoch(a: &Admissions) -> Result<(Epoch, DeviceKeys)> {
    let newer = DeviceKeys::generate()?;
    let mut history = a.history.clone();
    history
        .push(Proposal::replace(&a.epoch, &a.genesis.secrets, &a.peers[0], &newer, None)?.roster);
    let next = Epoch::verify_roster(
        &history,
        a.epoch.group(),
        a.epoch.generation(),
        public_key(&a.genesis.keys.signing),
        &a.genesis.secrets.content,
    )?;
    Ok((next, newer))
}
fn replacement_head(
    mut head: Manifest,
    parent: Digest,
    next: &Epoch,
    signer: &Digest,
) -> Result<Value> {
    let mut scope = tuple::<6>(&head.scope)?.clone();
    scope[3] = uint(next.epoch());
    scope[4] = uint(next.revision());
    scope[5] = bytes(next.roster_tip());
    head.scope = array(scope);
    head.revision += 1;
    head.parent = Some(parent);
    head.transition = next.roster_tip();
    head.signer = digest(&public_key(signer));
    head.sign(signer)
}

#[test]
fn reset_across_a_replacement_accepts_the_next_roster() -> Result<()> {
    for size in [2, MAX_MEMBERS] {
        let a = Admissions::new(size - 1)?;
        let local = *a.genesis.keys.signing;
        let peer = &a.peers[0];
        let (db, pins) = install_peer(&a, &local)?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit("keep")], vec![])?;
        let (next, newer) = replacement_epoch(&a)?;
        let relay = ResetPages {
            head: replacement_head(
                mac.image.pin.manifest()?,
                mac.image.pin.hash(),
                &next,
                &newer.signing,
            )?,
            missing: size as u64,
            boundary: a.heads[0].clone(),
            base: a.epoch.base(),
            partial: false,
            rows: array([]),
        };
        assert!(a.run(&mut mac, &relay, 31).is_err());
        let review = mac.review().unwrap();
        assert_eq!(
            (review.reason, review.edits),
            (StopReason::MissingProofs, 1)
        );
        mac.decide(review, true)?;
        assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::ResetRoster);
        let mut mac = Replica::open(&db, &pins)?;
        mac.set_reset_roster(next.roster())?;
        assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!((mac.image.revision()?, mac.pending()), (next.revision(), 0));
        assert!(
            mac.image
                .pin
                .member(digest(&public_key(&peer.signing)))
                .is_err()
        );
        mac.set_reset_roster(next.roster())?;
    }
    Ok(())
}

#[test]
fn cancel_drops_partial_reset_pages() -> Result<()> {
    let (a, next, _) = rotated_admissions()?;
    let (db, pins) = a.setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut head = mac.image.pin.manifest()?;
    head.revision = 2;
    head.parent = Some(mac.image.pin.hash());
    let relay = ResetPages {
        head: head.sign(&a.genesis.keys.signing)?,
        missing: 1,
        boundary: a.heads[0].clone(),
        base: a.epoch.base(),
        partial: true,
        rows: array([]),
    };
    assert!(a.run(&mut mac, &relay, 31).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    let count = || -> Result<i64> {
        Ok(db.query_row("SELECT count(*) FROM sync_pages", [], |r| r.get(0))?)
    };
    assert_eq!(count()?, 1);
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(next.roster())?;
    db.execute_batch("CREATE TRIGGER interrupt BEFORE INSERT ON sync_replica BEGIN SELECT RAISE(ABORT,'interrupted'); END")?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    db.execute_batch("DROP TRIGGER interrupt")?;
    assert_eq!(count()?, 0);
    let mut mac = Replica::open(&db, &pins)?;
    assert!(matches!(mac.image.recovery, Recovery::Matching { .. }));
    assert!(a.run(&mut mac, &relay, 31).is_err());
    assert_eq!(count()?, 1);
    let mut mac = Replica::open(&db, &pins)?;
    mac.set_reset_roster(next.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::NewBase);
    assert_eq!(count()?, 0);
    let mut mac = Replica::open(&db, &pins)?;
    mac.ensure_running()?;
    assert_eq!(a.run(&mut mac, &Missing, 31)?, Progress::NewBase);
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn unverified_boundaries_keep_the_confirmation() -> Result<()> {
    let (a, next, _) = rotated_admissions()?;
    let seed = *a.genesis.keys.signing;
    let pinned = Manifest::from_signed(&public_key(&seed), &encode(&a.heads[0]))?;
    let changed = |edit: &dyn Fn(&mut Manifest)| -> Result<Value> {
        let mut m = Manifest::from_signed(&public_key(&seed), &encode(&a.heads[0]))?;
        edit(&mut m);
        m.sign(&seed)
    };
    let scoped = |index: usize, value: Value| {
        let mut scope = tuple::<6>(&pinned.scope).unwrap().clone();
        scope[index] = value;
        array(scope)
    };
    let mut forged = tuple::<2>(&a.heads[0])?.clone();
    forged[1] = bytes([7; 64]);
    let stranger = {
        let mut m = Manifest::from_signed(&public_key(&seed), &encode(&a.heads[0]))?;
        m.signer = digest(&public_key(&A));
        m.sign(&A)?
    };
    let newer = {
        let mut scope = tuple::<6>(&pinned.scope)?.clone();
        scope[3] = uint(next.epoch());
        scope[4] = uint(next.revision());
        scope[5] = bytes(next.roster_tip());
        array(scope)
    };
    for (name, boundary) in [
        ("signature", array(forged)),
        ("signer", stranger),
        (
            "roster hash",
            changed(&|m| m.scope = scoped(5, bytes([9; 32])))?,
        ),
        ("epoch", changed(&|m| m.scope = scoped(3, uint(2)))?),
        ("newer roster", changed(&|m| m.scope = newer.clone())?),
        (
            "revision",
            changed(&|m| (m.revision, m.parent) = (2, Some([1; 32])))?,
        ),
        ("content", changed(&|m| m.transition = [9; 32])?),
    ] {
        let (db, pins) = a.setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
        mac.decide(mac.review().unwrap(), true)?;
        let anchor = pins.read()?;
        mac.set_reset_roster(next.roster())?;
        let relay = Receipt {
            boundary: array([uint(1), boundary]),
            highest: None,
            sent: Default::default(),
        };
        let result = a.run(&mut mac, &relay, 31);
        assert!(result.is_err(), "{name}");
        assert_eq!(pins.read()?, anchor, "{name}");
        let mac = Replica::open(&db, &pins)?;
        assert!(
            matches!(mac.image.recovery, Recovery::Matching { .. }),
            "{name}"
        );
        assert_eq!(mac.pending(), 1);
    }
    Ok(())
}
#[test]
fn second_discard_uses_the_shifted_operations() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let restore = |id| {
        let mut op = edit(id);
        op.verb = Verb::Restore;
        op
    };
    for op in [restore("a"), restore("b"), edit("keep")] {
        mac.queue(vec![op], vec![])?;
    }
    mac.schedule(NOW, false)?;
    let relay = pages(1, initial().0.sign(&A)?);
    poll(&mut mac, &relay, 1)?;
    assert_eq!(mac.image.queue.len(), 1);
    for (id, left, day) in [("a", 2, 2), ("b", 1, 3)] {
        mac.discard_restores(BTreeSet::from([edit(id).key]), RestoreLoss::RemoteDeletion)?;
        poll(&mut mac, &relay, day)?;
        mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.pending(), left);
    }
    assert_eq!(mac.image.queue[0].ops, vec![edit("keep")]);
    Ok(())
}
#[test]
fn reset_clears_the_saved_limit_and_adds_no_schedule() -> Result<()> {
    for scheduled in [true, false] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit("one")], vec![])?;
        if scheduled {
            let mut pace = pace::Pace::default();
            pace.refused(Limit::Capacity(NOW + 60 * DAY));
            pace.save(&db)?;
        } else {
            db.execute(
                "INSERT INTO sync_pace(slot,retry,times) VALUES(1,0,x'80')",
                [],
            )?;
        }
        mac.image.queue.clear();
        mac.persist(Change::Reset)?;
        assert_eq!(mac.send_status()?.limit, None);
        assert_eq!(pace::Pace::load(&db)?.is_some(), scheduled);
    }
    Ok(())
}

fn replacement_after_commit(a: &Admissions) -> Result<(Epoch, Value, Value, Value)> {
    let peer = &a.peers[0].signing;
    let (other, remote) = install_peer(a, peer)?;
    let mut writer = Replica::open(&other, &remote)?;
    writer.image.contact.confirmed = Some((NOW, sample(0)));
    writer.queue(vec![edit("remote")], vec![])?;
    let mut initial = pages(1, a.heads[1].clone());
    initial.base = a.epoch.base();
    let attempt = Attempt {
        pages: initial,
        released: Cell::new(false),
        times: Cell::new(0),
    };
    let client = Client::new(
        &attempt,
        loopback(),
        a.epoch.group(),
        a.epoch.generation(),
        Zeroizing::new(**peer),
    )?;
    assert!(
        writer
            .sync(
                &client,
                &a.genesis.secrets.content,
                &READ,
                NOW,
                128,
                &Workspace::default()
            )
            .is_err()
    );
    let commit = decode(writer.image.attempt.as_ref().unwrap(), LOG_LIMIT)?;
    let [proof, rows] = tuple(&commit)?;
    let [batch, head] = tuple(proof)?;
    let write = &list(&tuple::<6>(&tuple::<2>(batch)?[0])?[5])?[0];
    let [id, desc] = tuple(write)?;
    let row = array([desc.clone(), list(rows)?[0].clone()]);

    let (next, newer) = replacement_epoch(a)?;

    let link = replacement_head(
        Manifest::from_signed(&public_key(peer), &encode(head))?,
        hash_value("manifest", head),
        &next,
        &newer.signing,
    )?;
    Ok((
        next,
        link,
        proof.clone(),
        array([array([uint(3), id.clone(), bytes(encode(&row))])]),
    ))
}

#[test]
fn reset_reads_rows_written_by_the_replaced_device() -> Result<()> {
    let a = Admissions::new(1)?;
    let (next, head, _, rows) = replacement_after_commit(&a)?;
    let relay = ResetPages {
        head,
        rows,
        missing: 2,
        boundary: a.heads[0].clone(),
        base: a.epoch.base(),
        partial: false,
    };
    let (db, pins) = install_peer(&a, &a.genesis.keys.signing)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    mac.set_reset_roster(next.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
    let mut mac = Replica::open(&db, &pins)?;
    assert!(mac.state().winning().contains_key(&edit("remote").key));
    mac.set_reset_roster(next.roster())
}

#[test]
fn replacement_stops_before_submission_when_history_ends_before_the_pin() -> Result<()> {
    struct ReadOnly(ResetPages, Value);
    impl Transport for ReadOnly {
        fn execute(&self, request: Request) -> Result<Response> {
            assert!(matches!(request.url.rsplit('/').next(), Some("time" | "ack" | "page")), "{}", request.url);
            if request.url.ends_with("/ack") {
                assert_eq!(request.body, encode(&Value::Null));
            }
            if request.url.ends_with("/page") && request.body == encode(&array([text("start")])) {
                return Ok(Response { status: 200, body: encode(&self.1) });
            }
            self.0.execute(request)
        }
    }
    let a = Admissions::new(0)?;
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let store = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap().0;
    let db = Connection::open(file.path())?;
    a.install(&db, &pins)?;
    let mac = Replica::open(&db, pins.as_ref())?;
    let mut future = mac.image.pin.manifest()?;
    future.parent = Some(mac.image.pin.hash());
    future.revision += 1;
    let collected = future.sign(&a.genesis.keys.signing)?;
    future.parent = Some(hash_value("manifest", &collected));
    future.revision += 1;
    let mut saved = mac.image.pin.stored.clone();
    saved.signed = encode(&future.sign(&a.genesis.keys.signing)?);
    let prior = pack(&([0u8; 32], saved, None::<Value>))?;
    *pins.0.lock().unwrap() = Some(prior.clone());
    let snapshot = || db.query_row("SELECT image,anchor FROM sync_replica", [], |row| {
        Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?))
    });
    let before = snapshot()?;
    let new = DeviceKeys::generate()?;
    let proposal = Proposal::replace(&a.epoch, &a.genesis.secrets, &a.genesis.keys, &new, None)?;
    let content = &a.genesis.secrets.content;
    for (floor, head) in [(1, &a.heads[0]), (2, &collected)] {
        let start = array([head.clone(), array([uint(floor), head.clone()]), bytes(a.epoch.base()), bytes([])]);
        let relay = ReadOnly(ResetPages {
            head: head.clone(), boundary: head.clone(), base: a.epoch.base(),
            missing: 0, partial: false, rows: array([]),
        }, start);
        let client = Client::new(&relay, loopback(), a.epoch.group(), a.epoch.generation(),
            Zeroizing::new(*a.genesis.keys.signing))?;
        let error = store.submit_replica_replacement(&client, &a.epoch, content, content, &proposal, &new.signing, None).unwrap_err();
        assert_eq!(error.1, crate::storage::StoreFailure::ReplacementHistoryNotCovered, "{error:?}");
        assert_eq!(snapshot()?, before);
        assert_eq!(pins.read()?.as_ref(), Some(&prior));
        assert_eq!(Replica::load_writer(&db, pins.as_ref(), true, None)?.pending(), 1);
    }
    Ok(())
}

#[test]
fn replacement_at_the_pin_reaches_the_page() -> Result<()> {
    let a = Admissions::new(1)?;
    let (next, link, proof, rows) = replacement_after_commit(&a)?;
    let local = &a.genesis.keys.signing;
    let roster = next.roster();
    let member = array([
        array([text("membership"), bytes(roster.tip().hash)]),
        link.clone(),
    ]);
    let pages = array([
        link.clone(),
        array([
            array([uint(3), bytes(encode(&proof))]),
            array([uint(4), bytes(encode(&member))]),
        ]),
        rows,
        array([bytes(a.epoch.base()), uint(4), uint(4), bytes([255; 32])]),
        Value::Bool(true),
        Value::Null,
    ]);

    struct CatchUpPage(Value, Value);
    impl Transport for CatchUpPage {
        fn execute(&self, r: Request) -> Result<Response> {
            let value = if r.url.ends_with("/ack") {
                array([Value::Null, array([uint(1), self.0.clone()])])
            } else {
                assert!(r.url.ends_with("/page"));
                self.1.clone()
            };
            Ok(Response {
                status: 200,
                body: encode(&value),
            })
        }
    }
    let relay = CatchUpPage(a.heads[0].clone(), pages);
    let (db, pins) = install_peer(&a, local)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    mac.set_reset_roster(roster)?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::NewBase);
    let client = Client::new(
        &relay,
        loopback(),
        a.epoch.group(),
        a.epoch.generation(),
        Zeroizing::new(**local),
    )?;
    mac.change_roster(
        roster,
        &encode(&link),
        None,
        &client,
        &a.genesis.secrets.content,
        &READ,
        sample(31).relay,
    )?;
    assert_eq!((mac.image.revision()?, mac.pending()), (4, 1));
    assert!(mac.state().winning().contains_key(&edit("remote").key));
    Ok(())
}

#[test]
fn oversized_edit_allows_collection_unless_a_restore_depends_on_it() -> Result<()> {
    for restore in [false, true] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        confirmed(&mut mac)?;
        mac.queue(
            vec![edit("held")],
            (0..2048)
                .map(|i| Key::v1("future", &i.to_string()))
                .collect(),
        )?;
        if restore {
            let mut later = edit("restore");
            later.verb = Verb::Restore;
            mac.queue(vec![later], vec![Key::v1("future", "held")])?;
        }
        let head = successor()?.1;
        mac.image.pin.ancestors.insert(1, initial().2.hash());
        mac.image.pin.stored.signed = encode(&head);
        mac.persist(Change::Evidence)?;
        let relay = pages(1, head);
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.image.ack_limit, 1);
        assert_eq!(poll(&mut mac, &relay, 1)?, Progress::Current);
        let mut saved = Replica::open(&db, &pins)?;
        assert_eq!(saved.send_status()?.limit, Some(Limit::Oversized));
        assert_eq!(saved.image.ack_limit, if restore { 1 } else { 2 });
        if restore {
            assert_eq!(saved.restore_deadline(), Some(NOW + 24 * DAY));
            assert_eq!(poll(&mut saved, &relay, 24)?, Progress::Current);
            let saved = Replica::open(&db, &pins)?;
            assert_eq!(saved.image.ack_limit, 2);
            assert_eq!(saved.pending(), 1);
            assert_eq!(
                saved.notices(),
                &[Notice::RestoreDiscarded {
                    key: Key::v1("future", "restore"),
                    title: "restore".into(),
                    url: None,
                    reason: RestoreLoss::RetryDeadline
                }]
            );
        }
    }
    Ok(())
}

#[test]
fn a_refused_slot_keeps_the_same_parts_and_one_pending_edit() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let ops = (0..800)
        .map(|n| edit(&format!("row{n}")))
        .collect::<Vec<_>>();
    mac.queue(ops.clone(), vec![])?;
    let relay = pages(1, initial().0.sign(&A)?);
    let mut ids = Vec::new();
    for day in 1..=2 {
        let mut mac = Replica::open(&db, &pins)?;
        assert!(matches!(poll(&mut mac, &relay, day)?, Progress::Wait(_)));
        let saved = Replica::open(&db, &pins)?;
        assert_eq!(saved.pending(), 1);
        assert_eq!(saved.image.queue.len(), 2);
        assert_eq!(
            saved
                .image
                .queue
                .iter()
                .flat_map(|i| &i.ops)
                .collect::<Vec<_>>(),
            ops.iter().collect::<Vec<_>>()
        );
        let current = saved.image.queue.iter().map(|i| i.id).collect::<Vec<_>>();
        assert_ne!(current[0], current[1]);
        if day == 1 {
            ids = current;
        } else {
            assert_eq!(ids, current);
        }
    }
    Ok(())
}

#[test]
fn pending_count_after_combining_splitting_and_discarding() -> Result<()> {
    use rand::{SeedableRng, rngs::StdRng, seq::SliceRandom};

    let (db, pins) = setup()?;
    let relay = pages(1, initial().0.sign(&A)?);
    db.execute_batch(
        "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
    )?;
    let reopen = |expected: usize| -> Result<_> {
        let count = pending_count(&db.unchecked_transaction()?)?.edits;
        let mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.pending(), expected);
        assert_eq!(count, mac.pending() as u64);
        Ok(mac)
    };
    let mut mac = reopen(0)?;
    let mut rng = StdRng::seed_from_u64(122);
    let mut ops = (0..800)
        .map(|i| {
            let mut op = edit(&format!("row{i}"));
            op.verb = Verb::Restore;
            op
        })
        .collect::<Vec<_>>();
    for op in &ops[..3] {
        mac.queue(vec![op.clone()], vec![])?;
    }
    mac.schedule(NOW, false)?;
    poll(&mut mac, &relay, 1)?;
    mac = reopen(3)?;
    assert_eq!(mac.image.queue.len(), 1);
    mac.discard_due(ops[..3].iter().map(|op| op.key.clone()).collect())?;
    mac = reopen(0)?;
    mac.queue(ops.clone(), vec![])?;
    poll(&mut mac, &relay, 2)?;
    mac = reopen(1)?;
    assert!(mac.image.queue.len() > 1);
    ops.shuffle(&mut rng);
    while !ops.is_empty() {
        mac.discard_due(ops.drain(..100).map(|op| op.key).collect())?;
        let expected = usize::from(!ops.is_empty());
        assert_eq!(mac.pending(), expected);
        mac = reopen(expected)?;
    }
    Ok(())
}

#[test]
fn held_rebase_waits_for_reservation_and_commits_queue_with_ack() -> Result<()> {
    for (trigger, committed) in [("INSERT", false), ("UPDATE OF slot", true)] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        confirmed(&mut mac)?;
        mac.queue(
            vec![edit("held")],
            (0..2048)
                .map(|i| Key::v1("future", &i.to_string()))
                .collect(),
        )?;
        mac.image.queue[0].plan = Plan::Oversized;
        mac.image.queue[0].id = crypto::random()?;
        let mut gone = edit("gone");
        gone.verb = Verb::Delete;
        gone.body = None;
        mac.queue(vec![gone], vec![])?;
        let head = successor()?.1;
        mac.image.pin.ancestors.insert(1, initial().2.hash());
        mac.image.pin.stored.signed = encode(&head);
        mac.persist(Change::Evidence)?;
        let relay = pages(1, head);
        let slot = Slot {
            scope: initial().0.scope,
            author: initial().0.signer,
            incarnation: [1; 16],
            sequence: 1,
            operation: mac.image.queue[0].id,
            expires: NOW + DAY + 25,
        }
        .sign(&A)?;
        db.execute("UPDATE sync_pace SET reservation=?1", [encode(&slot)])?;
        assert_eq!(poll(&mut mac, &relay, 1)?, Progress::Current);
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!((mac.pending(), mac.image.ack_limit), (2, 1));
        db.execute("UPDATE sync_pace SET reservation=NULL", [])?;
        db.execute_batch(&format!("CREATE TEMP TRIGGER interrupt BEFORE {trigger} ON sync_replica BEGIN SELECT RAISE(ABORT,'stop'); END;"))?;
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let session = Session {
            client: &client,
            epoch: 1,
            keys: ItemKeys::new(&READ, [42; 16], 1),
            read: &READ,
            seconds: NOW + DAY,
            size: 128,
        };
        assert!(
            mac.resume_held(&session, &Workspace::default(), NOW + DAY + 30)
                .is_err()
        );
        drop(mac);
        db.execute_batch("DROP TRIGGER interrupt")?;
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(
            (mac.pending(), mac.image.ack_limit),
            if committed { (1, 2) } else { (2, 1) }
        );
        assert_eq!(poll(&mut mac, &relay, 2)?, Progress::Current);
        let mac = Replica::open(&db, &pins)?;
        assert_eq!((mac.pending(), mac.image.ack_limit), (1, 2));
    }
    Ok(())
}

#[test]
fn joined_state_reads_rows_of_a_replaced_device() -> Result<()> {
    let a = Admissions::new(1)?;
    let (next, head, _, rows) = replacement_after_commit(&a)?;
    check_join(&a, next, head, rows, false)
}

#[test]
fn joined_state_reads_deletions_of_a_replaced_device() -> Result<()> {
    let a = Admissions::new(1)?;
    let writer = digest(&public_key(&a.peers[0].signing));
    let incarnation = a.epoch.roster().admission_hash(&writer).unwrap()[..16]
        .try_into()
        .unwrap();
    let (written, rows) = write_remote(&a, &a.heads[1], &a.peers[0], incarnation, true)?;
    let (_, next, c) = replace_peer(&a, &a.history, &a.epoch, &a.peers[0])?;
    let head = signed_replacement(&written, &a.peers[0], &next, &c)?;
    check_join(&a, next, head, rows, true)
}

fn check_join(a: &Admissions, next: Epoch, head: Value, rows: Value, deleted: bool) -> Result<()> {
    let directory = Directory {
        base: next.base(),
        entries: vec![],
    };
    let members = next
        .roster()
        .tip()
        .members
        .iter()
        .map(|(id, m)| {
            (
                m.sign,
                next.roster().admission_hash(id).unwrap()[..16]
                    .try_into()
                    .unwrap(),
            )
        })
        .collect();
    let mut pin = StatePin::from_trusted(
        &encode(&head),
        members,
        &directory,
        digest(&public_key(&a.genesis.keys.signing)),
    )?;
    let [row] = tuple(&rows)?;
    let [rev, id, raw] = tuple(row)?;
    let mut pages = receive::Pages::default();
    pages
        .rows
        .insert(fixed(id)?, (natural(rev)?, binary(raw)?.to_vec()));
    let mut map = Map::default();
    let desc = tuple::<2>(&decode(binary(raw)?, LOG_LIMIT)?)?[0].clone();
    if deleted {
        pin.deletions.insert(fixed(id)?, (desc, natural(rev)?));
        pin.stored.deletion_hash =
            crate::sync::catchup::continuity::deletion_digest(&pin.deletions);
    } else {
        map.items.insert(fixed(id)?, desc);
    }
    if !deleted {
        let cut = HeadCut { revision: pin.manifest()?.revision, hash: pin.hash(), floor: 1 };
        assert!(verify(&pin, &directory, Source::Pinned(Map::default()), &[], cut).is_err());
    }
    let candidate = verify(
        &pin,
        &directory,
        Source::Pinned(map),
        &[],
        HeadCut {
            revision: pin.manifest()?.revision,
            hash: pin.hash(),
            floor: 1,
        },
    )
    .unwrap();
    let keys = ItemKeys::new(&a.genesis.secrets.content, next.group(), next.epoch());
    let state = join::joined_state(&candidate, next.roster(), &keys, &pages, 1, &Directory::default(),State::default())?;
    let entry = &state.winning()[&edit("remote").key];
    assert_eq!(entry.operation.verb == Verb::Delete, deleted);
    if deleted {
        let writer = digest(&public_key(&a.peers[0].signing));
        assert_eq!(
            entry.dot.incarnation,
            a.epoch.roster().admission_hash(&writer).unwrap()[..16]
        );
    }
    Ok(())
}

fn replace_peer(
    a: &Admissions,
    history: &[Vec<u8>],
    epoch: &Epoch,
    old: &DeviceKeys,
) -> Result<(Vec<Vec<u8>>, Epoch, DeviceKeys)> {
    let newer = DeviceKeys::generate()?;
    let mut history = history.to_vec();
    history.push(Proposal::replace(epoch, &a.genesis.secrets, old, &newer, None)?.roster);
    let next = Epoch::verify_roster(
        &history,
        epoch.group(),
        epoch.generation(),
        public_key(&a.genesis.keys.signing),
        &a.genesis.secrets.content,
    )?;
    Ok((history, next, newer))
}

struct NextSlot(Attempt, u64);
impl Transport for NextSlot {
    fn execute(&self, r: Request) -> Result<Response> {
        let slot = r.url.ends_with("/slot");
        let mut reply = self.0.execute(r)?;
        if slot {
            let mut value = tuple::<3>(&decode(&reply.body, LOG_LIMIT)?)?.clone();
            let mut ticket = tuple::<6>(&value[0])?.clone();
            ticket[5] = uint(self.1);
            value[0] = array(ticket);
            reply.body = encode(&array(value));
        }
        Ok(reply)
    }
}

fn write_remote(
    a: &Admissions,
    head: &Value,
    writer: &DeviceKeys,
    incarnation: [u8; 16],
    delete: bool,
) -> Result<(Value, Value)> {
    let local = digest(&public_key(&writer.signing));
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let dir = Directory {
        base: a.epoch.base(),
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &encode(head),
        vec![
            (public_key(&a.genesis.keys.signing), [1; 16]),
            (public_key(&writer.signing), incarnation),
        ],
        &dir,
        local,
    )?;
    Replica::install(&db, &pins, pin, dir, Map::default(), State::default())?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.image.contact.confirmed = Some((NOW, sample(0)));
    let keys = ItemKeys::new(&a.genesis.secrets.content, a.epoch.group(), a.epoch.epoch());
    let mut parent = head.clone();
    let mut removal = edit("remote");
    (removal.verb, removal.body) = (Verb::Delete, None);
    let mut rows = array([]);
    for op in std::iter::once(edit("remote")).chain(delete.then_some(removal)) {
        mac.queue(vec![op], vec![])?;
        let rev = natural(&tuple::<7>(&tuple::<2>(&parent)?[0])?[1])? + 1;
        let mut initial = pages(1, parent.clone());
        initial.base = a.epoch.base();
        let relay = NextSlot(
            Attempt {
                pages: initial,
                released: Cell::new(false),
                times: Cell::new(0),
            },
            rev,
        );
        let client = Client::new(
            &relay,
            loopback(),
            a.epoch.group(),
            a.epoch.generation(),
            Zeroizing::new(*writer.signing),
        )?;
        let sent = mac
            .sync(
                &client,
                &a.genesis.secrets.content,
                &READ,
                NOW,
                128,
                &Workspace::default(),
            )
            .map_err(|e| e.0);
        assert!(mac.image.attempt.is_some(), "{sent:?}");
        let commit = decode(mac.image.attempt.as_ref().unwrap(), LOG_LIMIT)?;
        let [proof, bodies] = tuple(&commit)?;
        let [batch, next] = tuple(proof)?;
        let write = &list(&tuple::<6>(&tuple::<2>(batch)?[0])?[5])?[0];
        let [id, desc] = tuple(write)?;
        let row = array([desc.clone(), list(bodies)?[0].clone()]);
        rows = array([array([uint(rev), id.clone(), bytes(encode(&row))])]);
        parent = next.clone();
        mac.image.receipt = Some((rev, hash_value("manifest", next)));
        mac.apply_receipt(&keys, &commit)?;
    }
    Ok((parent, rows))
}

fn run_replacement_reset(a: &Admissions, next: &Epoch, head: Value, rows: Value) -> Result<Verb> {
    let relay = ResetPages {
        head,
        rows,
        missing: 2,
        boundary: a.heads[0].clone(),
        base: a.epoch.base(),
        partial: false,
    };
    let (db, pins) = install_peer(a, &a.genesis.keys.signing)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    mac.decide(mac.review().unwrap(), true)?;
    mac.set_reset_roster(next.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.pending(), 0);
    Ok(mac.state().winning()[&edit("remote").key].operation.verb)
}

fn signed_replacement(
    parent: &Value,
    signer: &DeviceKeys,
    next: &Epoch,
    by: &DeviceKeys,
) -> Result<Value> {
    replacement_head(
        Manifest::from_signed(&public_key(&signer.signing), &encode(parent))?,
        hash_value("manifest", parent),
        next,
        &by.signing,
    )
}

#[test]
fn reset_reads_rows_of_a_device_replaced_while_away() -> Result<()> {
    let a = Admissions::new(1)?;
    let (history, one, b) = replace_peer(&a, &a.history, &a.epoch, &a.peers[0])?;
    let first = signed_replacement(&a.heads[1], &a.peers[0], &one, &b)?;
    let (written, rows) = write_remote(
        &a,
        &first,
        &b,
        one.roster_tip()[..16].try_into().unwrap(),
        false,
    )?;
    let (_, two, c) = replace_peer(&a, &history, &one, &b)?;
    let head = signed_replacement(&written, &b, &two, &c)?;
    assert_eq!(run_replacement_reset(&a, &two, head, rows)?, Verb::Put);
    Ok(())
}

#[test]
fn reset_reads_deletions_of_the_replaced_device() -> Result<()> {
    let a = Admissions::new(1)?;
    let (written, rows) = write_remote(&a, &a.heads[1], &a.peers[0], [2; 16], true)?;
    let (_, next, c) = replace_peer(&a, &a.history, &a.epoch, &a.peers[0])?;
    let head = signed_replacement(&written, &a.peers[0], &next, &c)?;
    assert_eq!(run_replacement_reset(&a, &next, head, rows)?, Verb::Delete);
    Ok(())
}

#[test]
fn reset_reads_rows_of_the_new_device() -> Result<()> {
    let a = Admissions::new(1)?;
    let (_, next, c) = replace_peer(&a, &a.history, &a.epoch, &a.peers[0])?;
    let link = signed_replacement(&a.heads[1], &a.peers[0], &next, &c)?;
    let (head, rows) = write_remote(
        &a,
        &link,
        &c,
        next.roster_tip()[..16].try_into().unwrap(),
        false,
    )?;
    assert_eq!(run_replacement_reset(&a, &next, head, rows)?, Verb::Put);
    Ok(())
}

#[test]
fn discard_consumes_only_the_requested_keys_and_keeps_the_ack() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut a = edit("a");
    let mut b = edit("b");
    a.verb = Verb::Restore;
    b.verb = Verb::Restore;
    mac.queue(vec![a.clone(), b.clone(), edit("waiting")], vec![])?;
    behind(&mut mac)?;
    mac.discard_restores(BTreeSet::from([a.key]), RestoreLoss::RemoteDeletion)?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.blocked_restores(), vec![b.key.clone()]);
    mac.discard_due(BTreeSet::from([b.key]))?;
    let mac = Replica::open(&db, &pins)?;
    assert!(mac.blocked_restores().is_empty());
    assert_eq!(mac.image.ack_limit, 1);
    Ok(())
}

#[test]
fn held_rebase_can_remove_the_last_operation() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut op = edit("missing");
    op.verb = Verb::Delete;
    op.body = None;
    mac.queue(vec![op], vec![])?;
    mac.image.queue[0].plan = Plan::Oversized;
    mac.image.queue[0].id = crypto::random()?;
    mac.save()?;
    assert_eq!(
        poll(&mut mac, &pages(1, initial().0.sign(&A)?), 1)?,
        Progress::Current
    );
    assert_eq!(Replica::open(&db, &pins)?.pending(), 0);
    Ok(())
}

#[test]
fn old_notice_database_keeps_recovery_notice_until_dismissed() -> Result<()> {
    #[derive(Serialize)]
    enum OldNotice {
        Matched { discarded: usize },
    }

    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let matched = Notice::Matched { discarded: 4 };
    mac.image.notices.push(matched.clone());
    mac.save()?;
    let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica WHERE slot=0", [], |row| row.get(0))?;
    let old = pack(&[OldNotice::Matched { discarded: 4 }])?;
    assert!(raw.windows(old.len()).any(|bytes| bytes == old));
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.notices(), &[matched]);
    let notice = Notice::NotRemoved { devices: vec![[7; 32]] };
    mac.image.notices.push(notice.clone());
    mac.image.notices.push(Notice::RestoreDiscarded {
        key: edit("tab").key, title: "Tab".into(), url: None, reason: RestoreLoss::RemoteDeletion,
    });
    mac.save()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.dismiss_restores(0, 1)?;
    mac.dismiss_match()?;
    mac.dismiss_not_removed(&[[8; 32]])?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.notices(), &[notice]);
    mac.dismiss_not_removed(&[[7; 32]])?;
    assert!(Replica::open(&db, &pins)?.notices().is_empty());
    Ok(())
}

#[test]
fn restore_dismissal_only_consumes_the_displayed_range() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let loss = Notice::RestoreDiscarded {
        key: edit("same").key,
        title: "Same title".into(),
        url: Some("https://same.test/".into()),
        reason: RestoreLoss::RemoteDeletion,
    };
    let matched = Notice::Matched { discarded: 4 };
    mac.image.notices = vec![loss.clone(); 500];
    mac.image.notices.insert(1, matched.clone());
    mac.save()?;
    let mut mac = Replica::open(&db, &pins)?;
    let first = mac.restore_offset();
    assert_eq!(mac.notices().len(), 501);
    mac.image.notices.push(loss.clone());
    mac.save()?;
    mac.dismiss_restores(first, 1)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.dismiss_restores(first, 1)?;
    assert_eq!(mac.notices().len(), 501);
    mac.dismiss_restores(first, 500)?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.notices(), &[matched.clone(), loss.clone()]);
    mac.dismiss_restores(first, 1)?;
    assert_eq!(mac.restore_offset(), first + 500);
    mac.dismiss_restores(first, 500)?;
    assert_eq!(mac.notices(), &[matched.clone(), loss]);
    mac.dismiss_restores(mac.restore_offset(), 1)?;
    assert_eq!(Replica::open(&db, &pins)?.notices(), &[matched]);
    Ok(())
}

struct RotatedGroup {
    a: Admissions,
    relay: TimedHttp,
    epoch: Epoch,
    history: Vec<Vec<u8>>,
    content: Zeroizing<Digest>,
    read: Digest,
}

fn item(id: &str, verb: Verb) -> Operation {
    Operation {
        body: (verb != Verb::Delete).then(|| b"true".to_vec()),
        verb,
        ..edit(id)
    }
}

impl RotatedGroup {
    fn new() -> Result<(Self, [(Connection, Pins); 2])> {
        let a = Admissions::new(1)?;
        a.seed(1)?;
        let macs = [
            install_peer(&a, &a.genesis.keys.signing)?,
            install_peer(&a, &a.peers[0].signing)?,
        ];
        let epoch = Epoch::verify_roster(
            &a.history,
            a.epoch.group(),
            a.epoch.generation(),
            public_key(&a.genesis.keys.signing),
            &a.genesis.secrets.content,
        )?;
        Ok((
            Self {
                history: a.history.clone(),
                content: Zeroizing::new(*a.genesis.secrets.content),
                epoch,
                relay: TimedHttp(Cell::new(NOW)),
                read: READ,
                a,
            },
            macs,
        ))
    }
    fn client(&self, n: usize) -> Result<Client<'_>> {
        let keys = [&self.a.genesis.keys, &self.a.peers[0]];
        Client::new(
            &self.relay,
            loopback(),
            self.epoch.group(),
            self.epoch.generation(),
            Zeroizing::new(*keys[n].signing),
        )
    }
    fn sync(&self, mac: &mut Replica<'_>, n: usize, ack: bool) -> Result<Progress> {
        self.relay.0.set(self.relay.0.get() + 61);
        let now = self.relay.0.get();
        let client = self.client(n)?;
        let view = Workspace::default();
        if !ack {
            return mac.sync(&client, &self.content, &self.read, now, 128, &view);
        }
        let result = mac.periodic_sync(&client, &self.content, &self.read, now, 128, &view);
        assert!(!matches!(result.ack, Some(Err(_))), "{:?}", result.ack);
        result.sync
    }
    fn settle(&self, macs: &mut [Replica<'_>; 2]) -> Result<()> {
        for _ in 0..3 {
            for (n, mac) in macs.iter_mut().enumerate() {
                assert_eq!(self.sync(mac, n, true)?, Progress::Current);
            }
        }
        let [a, b] = macs;
        assert_eq!((a.pending(), b.pending()), (0, 0));
        assert_eq!(a.image.map, b.image.map);
        assert_eq!(live_keys(a), live_keys(b));
        Ok(())
    }
    fn collect(&self, macs: &mut [Replica<'_>; 2]) -> Result<()> {
        for _ in 0..40 {
            self.settle(macs)?;
            if macs
                .iter()
                .all(|m| m.image.pin.floor == m.image.revision().unwrap())
            {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("not collected")
    }
    fn edit(&self, macs: &mut [Replica<'_>; 2], op: Operation) -> Result<()> {
        macs[0].queue(vec![op], vec![])?;
        assert_eq!(self.sync(&mut macs[0], 0, false)?, Progress::Current);
        assert_eq!(self.sync(&mut macs[1], 1, false)?, Progress::Current);
        assert_eq!(macs[0].pending(), 0);
        Ok(())
    }
    fn rotate(&mut self, macs: &mut [Replica<'_>; 2], names: &[&str]) -> Result<Vec<String>> {
        use crate::sync::{
            membership::{RecoverySelection},

        };
        let seed = *self.a.genesis.keys.signing;
        let (proposal, secrets) = rotation_fixture::rotate(&self.epoch, &self.a.genesis.keys, RecoverySelection {
                lost: &[],
                keep: &[digest(&public_key(&self.a.peers[0].signing))],
            })?;
        self.history.push(proposal.roster);
        let content = secrets.content;
        let next = Epoch::verify_roster(
            &self.history,
            self.epoch.group(),
            self.epoch.generation(),
            public_key(&seed),
            &content,
        )?;
        let keys = |epoch: &Epoch, content| ItemKeys::new(content, epoch.group(), epoch.epoch());
        let (old, new) = (keys(&self.epoch, &self.content), keys(&next, &content));
        let image = &macs[0].image;
        let mut entries = vec![];
        let mut carried = vec![];
        let mut tree = Tree::default();
        for name in names {
            let key = edit(name).key;
            let family = family(&key);
            let id = old.name(family, name);
            let saved = image.map.items.get(&id).map(|d| (d.clone(), None));
            let deleted = image
                .pin
                .deletions()
                .get(&id)
                .filter(|(_, rev)| *rev > image.pin.floor)
                .map(|(d, rev)| (d.clone(), Some(*rev)));
            let Some((desc, rev)) = saved.or(deleted) else {
                continue;
            };
            let id = new.name(family, name);
            if rev.is_none() {
                tree.set(id, Some(&desc))?;
            }
            carried.push(format!("{name}{}", if rev.is_some() { " deleted" } else { "" }));
            entries.push((id, desc, rev));
        }
        let count = entries.len();
        let dir = Directory {
            base: next.base(),
            entries,
        };
        let mut head = image.pin.manifest()?;
        let prior = head.root;
        let parent = image.pin.hash();
        let mut scope = tuple::<6>(&head.scope)?.clone();
        scope[3] = uint(next.epoch());
        scope[4] = uint(next.revision());
        scope[5] = bytes(next.roster_tip());
        head.scope = array(scope);
        head.parent = Some(parent);
        head.revision += 1;
        head.root = state_root(tree.root(), next.base(), &vec![0; count.div_ceil(8)]);
        head.transition = next.roster_tip();
        head.signer = digest(&public_key(&seed));
        let signed = head.sign(&seed)?;
        let link = crypto::item::statement(
            "rotation",
            &array([
                bytes(parent),
                bytes(hash_value("manifest", &signed)),
                bytes(prior),
                bytes(head.root),
                bytes(next.roster_tip()),
                bytes(next.base()),
                bytes(dir.digest()?),
            ]),
        );
        let read = *crypto::epoch_key(&content, next.group(), next.epoch(), "relay");
        fixture(
            "rotate-state",
            array([
                signed.clone(),
                bytes(next.base()),
                bytes(public_key(&read)),
                uint(count as u64),
            ]),
        )?;
        for (n, mac) in macs.iter_mut().enumerate() {
            let dir = Directory {
                base: dir.base,
                entries: dir.entries.clone(),
            };
            mac.change_roster(
                next.roster(),
                &encode(&signed),
                Some((dir, crypto::sign(&seed, &link))),
                &self.client(n)?,
                &self.content,
                &read,
                self.relay.0.get(),
            )?;
        }
        self.epoch = next;
        self.content = content;
        self.read = read;
        Ok(carried)
    }
}

fn live_keys(mac: &Replica<'_>) -> Vec<String> {
    mac.state()
        .winning()
        .iter()
        .filter(|(_, e)| e.operation.body.is_some())
        .map(|(k, _)| k.id.clone())
        .collect()
}

#[test]
#[ignore]
fn collected_base_reset_http() -> Result<()> { collected_during_reset(false) }

#[test]
#[ignore]
fn collection_advances_during_reset_http() -> Result<()> { collected_during_reset(true) }

fn collected_during_reset(collect: bool) -> Result<()> {
    let (mut group, [a, b]) = RotatedGroup::new()?;
    let mut macs = [Replica::open(&a.0, &a.1)?, Replica::open(&b.0, &b.1)?];
    for name in ["keep", "gone"] {
        group.edit(&mut macs, item(name, Verb::Create))?;
    }
    group.rotate(&mut macs, &["keep", "gone"])?;
    macs[1].local_time = Some((NOW, sample(0).reading.unwrap()));
    group.collect(&mut macs)?;
    let [mut writer, mut away] = macs;
    assert_eq!(away.image.map.bitmap, vec![0]);
    away.queue(vec![edit("discard")], vec![])?;
    group.relay.0.set(NOW + 32 * DAY);
    writer.queue(vec![item("gone", Verb::Delete)], vec![])?;
    for _ in 0..30 {
        assert_eq!(group.sync(&mut writer, 0, true)?, Progress::Current);
        if writer.image.pin.floor == writer.image.revision()? { break; }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(writer.image.pin.floor > away.image.revision()?);
    away.local_time = Some((NOW + 32 * DAY, sample(32).reading.unwrap()));
    let high = Clock { millis: (NOW + 33 * DAY) * 1000, ..Default::default() };
    away.image.state.high_water = high;
    struct DuringStart<'a>(&'a TimedHttp, Cell<Option<&'a mut dyn FnMut() -> Result<()>>>);
    impl Transport for DuringStart<'_> {
        fn execute(&self, request: Request) -> Result<Response> {
            let start = request.url.ends_with("/page") && request.body == encode(&array([text("start")]));
            let reply = self.0.execute(request)?;
            if start && let Some(run) = self.1.take() { run()?; }
            Ok(reply)
        }
    }
    let mut change = || {
        writer.queue(vec![item("new", Verb::Create)], vec![])?;
        assert_eq!(group.sync(&mut writer, 0, false)?, Progress::Current);
        if collect {
            for _ in 0..30 {
                assert_eq!(group.sync(&mut writer, 0, true)?, Progress::Current);
                if writer.image.pin.floor == writer.image.revision()? { break; }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            assert_eq!(writer.image.pin.floor, writer.image.revision()?);
        }
        Ok(())
    };
    let relay = DuringStart(&group.relay, Cell::new(Some(&mut change)));
    let client = Client::new(&relay, loopback(), group.epoch.group(), group.epoch.generation(), group.a.peers[0].signing.clone())?;
    assert_eq!(away.sync(&client, &group.content, &group.read, group.relay.0.get(), 128, &Workspace::default())?, Progress::Current);
    assert!(relay.1.take().is_none());
    let away = Replica::open(&b.0, &b.1)?;
    assert_eq!(live_keys(&away), ["keep", "new"]);
    assert_eq!(away.state().high_water(), high);
    assert_eq!(away.image.map, writer.image.map);
    assert_eq!(away.notices(), &[Notice::Matched { discarded: 1 }]);
    Ok(())
}

#[test]
#[ignore]
fn recreation_after_rotation_http() -> Result<()> {
    let (mut group, [a, b]) = RotatedGroup::new()?;
    let mut macs = [Replica::open(&a.0, &a.1)?, Replica::open(&b.0, &b.1)?];
    let names = ["keep", "one", "two", "three", "four"];
    for name in names {
        group.edit(&mut macs, item(name, Verb::Create))?;
    }
    for name in &names[1..] {
        group.edit(&mut macs, item(name, Verb::Delete))?;
    }
    let carried = group.rotate(&mut macs, &names)?;
    assert_eq!(
        carried,
        ["keep", "one deleted", "two deleted", "three deleted", "four deleted"]
    );
    group.collect(&mut macs)?;

    let next_rows = |mac: &Replica<'_>| -> Result<Vec<Group>> {
        let new = [19; 32];
        let payload = mac.rotation_base(&group.content, &new)?;
        let reserved_bytes = payload.size();
        let base = payload.bind(&crate::sync::transport::RotationLease {
            id: [17; 16], expires: 1800, reserved_bytes,
        })?;
        let id = ItemKeys::new(&new, group.epoch.group(), 3).name("future", "one");
        base.directory.entries.iter().filter(|row| row.0 == id).map(|(_, desc, rev)| {
            assert_eq!(*rev, None);
            Ok(fields(desc)?.0)
        }).collect()
    };
    let id = ItemKeys::new(&group.content, group.epoch.group(), 2).name("future", "one");
    let index = macs[0].image.directory.entries.iter().position(|row| row.0 == id).unwrap();
    let mut generation = fields(&macs[0].image.directory.entries[index].1)?.0;
    assert_eq!(macs[0].image.map.bitmap[0] & (128 >> index), 0);
    assert!(next_rows(&macs[0])?.is_empty());
    let mut restore = item("two", Verb::Restore);
    restore.body = Some(b"false".to_vec());
    macs[0].queue(vec![restore, item("four", Verb::Create)], vec![])?;
    for before in &mut macs[0].image.queue[0].before {
        *before = Some(b"true".to_vec());
    }
    let revision = macs[0].image.revision()?;
    group.settle(&mut macs)?;
    assert_eq!(macs[0].image.revision()?, revision);
    assert!(matches!(
        macs[0].notices(),
        [Notice::RestoreDiscarded { key, reason: RestoreLoss::RemoteDeletion, .. }] if key.id == "two"
    ));

    group.edit(&mut macs, item("one", Verb::Create))?;
    group.settle(&mut macs)?;
    assert_eq!(live_keys(&macs[0]), ["keep", "one"]);

    for plan in [Plan::Oversized, Plan::Validation] {
        let current = fields(&macs[0].image.map.items[&id])?.0;
        assert_ne!(generation, current);
        generation = current;
        assert_ne!(macs[0].image.map.bitmap[0] & (128 >> index), 0);
        assert_eq!(next_rows(&macs[0])?, [generation]);
        group.edit(&mut macs, item("one", Verb::Delete))?;
        group.collect(&mut macs)?;
        assert!(next_rows(&macs[0])?.is_empty());
        let mac = &mut macs[0];
        queue_held_recreation(mac, plan)?;
        group.settle(&mut macs)?;
        assert_eq!(live_keys(&macs[1]), ["keep", "one"]);
        assert_eq!(macs[0].send_status()?.limit, None);
    }

    for mac in &mut macs {
        mac.queue(vec![item("three", Verb::Create)], vec![])?;
    }
    group.settle(&mut macs)?;
    assert_eq!(live_keys(&macs[0]), ["keep", "one", "three"]);

    group.collect(&mut macs)?;
    assert_eq!(group.rotate(&mut macs, &names)?, ["keep", "one", "three"]);
    group.collect(&mut macs)?;
    group.edit(&mut macs, item("two", Verb::Create))?;
    group.settle(&mut macs)?;
    assert_eq!(live_keys(&macs[0]), ["keep", "one", "three", "two"]);
    assert_eq!(macs[0].image.map.items.len(), 4);
    Ok(())
}

#[test]
#[ignore]
fn recreation_by_a_mac_that_joined_after_collection_http() -> Result<()> {
    recreation_by_a_joined_mac(false)
}

#[test]
#[ignore]
fn recreation_by_a_mac_that_joined_before_collection_http() -> Result<()> {
    recreation_by_a_joined_mac(true)
}

fn recreation_by_a_joined_mac(early: bool) -> Result<()> {
    let (mut group, [a, b]) = RotatedGroup::new()?;
    let mut macs = [Replica::open(&a.0, &a.1)?, Replica::open(&b.0, &b.1)?];
    let names = ["keep", "one", "two"];
    for name in names {
        group.edit(&mut macs, item(name, Verb::Create))?;
    }
    for name in &names[1..] {
        group.edit(&mut macs, item(name, Verb::Delete))?;
    }
    group.rotate(&mut macs, &names)?;
    group.collect(&mut macs)?;
    group.edit(&mut macs, item("later", Verb::Create))?;
    group.edit(&mut macs, item("latest", Verb::Create))?;
    assert_eq!(group.sync(&mut macs[1], 1, true)?, Progress::Current);

    let [first, second] = macs;
    let image = &second.image;
    let mut pin = StatePin::from_trusted(
        &image.pin.stored.signed,
        image.pin.stored.members.clone(),
        &image.directory,
        image.pin.stored.local,
    )?;
    pin.floor = if early { 1 } else { image.pin.floor };
    let mut state = State::default();
    state.rotate_verified(&image.pin.manifest()?)?;
    state.high_water = second.state().high_water();
    for name in ["keep", "later", "latest"] {
        let key = edit(name).key;
        state.replace_verified(second.state().entries[&key].clone(), &key.kind, &key.id)?;
    }
    state.finish_verified(&State::default(), &Default::default())?;
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    let dir = Directory {
        base: image.directory.base,
        entries: image.directory.entries.clone(),
    };
    Replica::install(&db, &pins, pin, dir, image.map.clone(), state)?;
    drop(second);
    let mut macs = [first, Replica::open(&db, &pins)?];
    assert!(!macs[1].state().winning().contains_key(&edit("one").key));

    group.edit(&mut macs, item("one", Verb::Create))?;
    macs[1].queue(vec![item("two", Verb::Create)], vec![])?;
    assert_eq!(group.sync(&mut macs[1], 1, false)?, Progress::Current);
    group.settle(&mut macs)?;
    assert_eq!(live_keys(&macs[1]), ["keep", "later", "latest", "one", "two"]);
    Ok(())
}

#[test]
fn edits_wait_for_an_expired_or_missing_ack_but_reuse_a_recent_one() -> Result<()> {
    struct Relay(PagesRelay, Cell<usize>, Cell<usize>);
    impl Transport for Relay {
        fn execute(&self, r: Request) -> Result<Response> {
            if r.url.ends_with("/ack") && r.body != encode(&Value::Null) {
                self.1.update(|n| n + 1);
                return Err(crate::sync::Error::network());
            }
            if r.url.ends_with("/slot") { self.2.update(|n| n + 1); }
            self.0.execute(r)
        }
    }
    for (day, periodic) in [(None, false), (Some(28), false), (Some(31), true), (Some(1), false)] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        if day.is_some() { confirmed(&mut mac)?; }
        mac.queue(vec![edit("keep")], vec![])?;
        let relay = Relay(pages(1, initial().0.sign(&A)?), Cell::new(0), Cell::new(0));
        let now = NOW + day.unwrap_or(0) * DAY;
        relay.0.time.set(now);
        mac.local_time = Some((NOW, sample(0).reading.unwrap()));
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let result = if periodic {
            mac.periodic_sync(&client, &READ, &READ, now, 128, &Workspace::default()).sync
        } else {
            mac.sync(&client, &READ, &READ, now, 128, &Workspace::default())
        };
        if day == Some(1) {
            assert!(matches!(result, Ok(Progress::Wait(_))));
            assert_eq!((relay.1.get(), relay.2.get()), (0, 1));
        } else {
            assert_eq!((relay.1.get(), relay.2.get()), (1, 0));
            assert_eq!(result, Err(crate::sync::Error::network()));
        }
        assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    }
    Ok(())
}

fn collected_write(verb: Verb) -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    for (rev, op) in [(2, Verb::Put), (3, Verb::Delete), (4, verb)] {
        let floor = if rev == 4 {
            mac.image.contact.confirmed = Some((NOW - 31 * DAY, sample(0)));
            3
        } else { 1 };
        mac.queue(vec![item("gone", op)], vec![])?;
        let relay = NextSlot(Attempt {
            pages: pages(floor, decode(&mac.image.pin.stored.signed, LOG_LIMIT)?),
            released: Cell::new(false),
            times: Cell::new(0),
        }, rev);
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let result = mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default());
        if op == Verb::Restore {
            assert_eq!(result?, Progress::Current);
            break;
        }
        assert_eq!(result, Err(crate::sync::Error::network()));
        let raw = mac.image.attempt.clone().unwrap();
        mac.record_receipt(&array([uint(rev), bytes(request_digest(&raw)?)]))?;
        mac.apply_receipt(&ItemKeys::new(&READ, [42; 16], 1), &decode(&raw, LOG_LIMIT)?)?;
    }
    let saved = Replica::open(&db, &pins)?;
    assert_eq!(saved.pending(), 0);
    if verb == Verb::Restore {
        assert!(matches!(saved.notices(),
            [Notice::RestoreDiscarded { key, reason: RestoreLoss::RemoteDeletion, .. }] if key.id == "gone"
        ));
    } else {
        assert_eq!(live_keys(&saved), ["gone"]);
        assert!(saved.notices().is_empty());
    }
    Ok(())
}

#[test]
fn renewal_discards_a_collected_restore_before_reserving_a_slot() -> Result<()> {
    collected_write(Verb::Restore)
}

#[test]
fn renewal_recreates_a_collected_item_on_the_first_sync() -> Result<()> {
    collected_write(Verb::Create)
}

#[test]
fn renewal_at_the_restore_limit_allows_a_slot() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut restore = edit("recover");
    restore.verb = Verb::Restore;
    mac.queue(vec![restore], vec![])?;
    let relay = pages(1, behind(&mut mac)?);
    let now = sample(31).relay;
    relay.time.set(now);
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert_eq!(mac.sync(&client, &READ, &READ, now, 128, &Workspace::default())?, Progress::Wait(now + 60));
    assert_eq!(mac.image.ack_limit, 1);
    assert_eq!(mac.blocked_restores().len(), 1);
    assert_eq!(Replica::open(&db, &pins)?.accepted_contact(), Some(now));
    assert!(mac.restore_deadline().is_some());
    let caught_up = pages(2, relay.head);
    assert_eq!(poll(&mut mac, &caught_up, 32)?, Progress::Wait(sample(32).relay + 60));
    let saved = Replica::open(&db, &pins)?;
    assert_eq!(saved.pending(), 1);
    assert_eq!(saved.restore_deadline(), None);
    Ok(())
}

#[test]
fn only_periodic_contact_is_saved_even_when_ack_is_limited() -> Result<()> {
    struct Limited(PagesRelay, Cell<usize>);
    impl Transport for Limited {
        fn execute(&self, request: Request) -> Result<Response> {
            if request.url.ends_with("/time") {
                self.1.update(|n| n + 1);
            }
            if request.url.ends_with("/ack") && request.body != encode(&Value::Null) {
                return Ok(Response { status: 429, body: encode(&array([uint(429), uint(60)])) });
            }
            self.0.execute(request)
        }
    }
    let (db, pins) = setup()?;
    let relay = Limited(pages(1, initial().0.sign(&A)?), Cell::new(0));
    for tick in 0..=40 {
        let mut mac = Replica::open(&db, &pins)?;
        let seconds = NOW + tick * 15;
        relay.0.time.set(seconds);
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        if tick % 20 == 0 {
            let poll = mac.periodic_sync(&client, &READ, &READ, seconds, 128, &Workspace::default());
            poll.sync?;
            assert!(matches!(poll.ack, Some(Err(AckError::Wait(_)))));
        } else {
            mac.sync(&client, &READ, &READ, seconds, 128, &Workspace::default())?;
        }
        let saved = Replica::open(&db, &pins)?;
        assert_eq!(saved.image.contact.installed.as_ref().unwrap().relay, NOW + tick / 20 * 300);
        assert_eq!(relay.1.get() as u64, 1 + tick / 20);
    }
    Ok(())
}

#[test]
fn creator_persists_fresh_contact_at_installation() -> Result<()> {
    use std::sync::Arc;
    use crate::sync::{clock::Reading, transport::RelayClock};
    struct Clock(Arc<RelayClock>, PagesRelay);
    impl Transport for Clock {
        fn relay_clock(&self) -> Option<(Arc<RelayClock>, Option<Reading>)> {
            Some((self.0.clone(), sample(0).reading))
        }
        fn execute(&self, r: Request) -> Result<Response> { self.1.execute(r) }
    }
    let root = tempfile::tempdir().unwrap();
    let (store, _) = crate::storage::Store::open_pinned(
        &root.path().join("workspace"), None, Arc::new(Pins::default()),
    ).unwrap();
    let backup = root.path().join("backup");
    store.sync_backup(backup.clone())?;
    let (head, directory, pin) = initial();
    let relay = Clock(Default::default(), pages(1, head.sign(&A)?));
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert_eq!(client.time()?, NOW);
    relay.1.time.set(NOW + 10);
    let creator = Creator {
        pairing: None,
        pin, directory, map: Map { items: Default::default(), bitmap: vec![] },
        state: State::default(), group: [42; 16], client: &client,
    };
    let choices = Default::default();
    let approval = creator.preview(&backup, &choices)?.approved_content;
    creator.install(&store, &backup, &choices, approval)?;
    store.with_replica(|mac| {
        assert_eq!(mac.image.contact.installed.as_ref().unwrap().relay, NOW + 10);
        Ok(())
    })
}

#[test]
fn bad_slot_with_unchanged_head_preserves_page_wait_or_original_error() -> Result<()> {
    struct BadSlot(PagesRelay, Cell<usize>, bool);
    impl Transport for BadSlot {
        fn execute(&self, request: Request) -> Result<Response> {
            if request.url.ends_with("/slot") {
                return Ok(Response { status: 400, body: encode(&array([uint(400), Value::Null])) });
            }
            if request.url.ends_with("/page") {
                self.1.update(|n| n + 1);
                if self.2 && self.1.get() == 2 {
                    return Ok(Response { status: 429, body: encode(&array([uint(429), uint(60)])) });
                }
            }
            self.0.execute(request)
        }
    }
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("local")], vec![])?;
    let relay = BadSlot(pages(1, initial().0.sign(&A)?), Cell::new(0), false);
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let error = mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default()).unwrap_err();
    assert_eq!(error, crate::sync::Error::http(400));
    assert_eq!(relay.1.get(), 2);
    let relay = BadSlot(relay.0, Cell::new(0), true);
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert_eq!(mac.sync(&client, &READ, &READ, NOW, 128, &Workspace::default())?, Progress::Wait(NOW + 60));
    assert_eq!(mac.pending(), 1);
    Ok(())
}

#[test]
fn oversized_and_dependent_edits_have_no_deadline_until_an_independent_edit() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(
        vec![edit("held")],
        (0..2048).map(|i| Key::v1("future", &i.to_string())).collect(),
    )?;
    mac.queue(vec![edit("dependent")], vec![Key::v1("future", "held")])?;
    let relay = pages(1, initial().0.sign(&A)?);
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert_eq!(mac.schedule(NOW, false)?, Some(NOW + 3));
    assert_eq!(mac.sync(&client, &READ, &READ, NOW + 3, 128, &Workspace::default())?, Progress::Current);
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.pending(), 2);
    assert_eq!(mac.send_status()?.limit, Some(Limit::Oversized));
    assert_eq!(mac.schedule(NOW + 15, false)?, None);
    mac.queue(vec![edit("free")], vec![])?;
    assert_eq!(mac.schedule(NOW + 16, false)?, Some(NOW + 19));
    Ok(())
}

#[test]
fn discarded_restore_clears_interval_and_leaves_one_notice() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    mac.queue(vec![item("retry", Verb::Restore)], vec![])?;
    mac.schedule(NOW, false)?;
    let mut pace = pace::Pace::load(&db)?.unwrap();
    let interval = Limit::Interval(NOW + 300);
    pace.refused(interval);
    pace.save(&db)?;
    assert_eq!(mac.send_status()?.limit, Some(interval));
    mac.discard_due(BTreeSet::from([edit("retry").key]))?;
    let relay = pages(1, initial().0.sign(&A)?);
    for _ in 0..2 {
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(poll(&mut mac, &relay, 0)?, Progress::Current);
        assert_eq!(mac.pending(), 0);
        assert_eq!(mac.send_status()?.limit, None);
        assert!(matches!(
            mac.notices(),
            [Notice::RestoreDiscarded { key, reason: RestoreLoss::RetryDeadline, .. }] if key.id == "retry"
        ));
    }
    Ok(())
}

fn queue_held_recreation(mac: &mut Replica<'_>, plan: Plan) -> Result<()> {
    mac.queue(vec![item("four", Verb::Restore)], vec![])?;
    mac.queue(vec![item("one", Verb::Create)], vec![edit("four").key])?;
    mac.image.queue[0].plan = plan;
    mac.image.queue[1].plan = Plan::Dependent;
    for intent in &mut mac.image.queue {
        intent.id = crypto::random()?;
    }
    mac.save()
}

#[test]
fn collected_restore_releases_dependent_edits() -> Result<()> {
    for (plan, limit) in [(Plan::Validation, Limit::Validation), (Plan::Oversized, Limit::Oversized)] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        queue_held_recreation(&mut mac, plan)?;
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.send_status()?.limit, Some(limit));
        assert!(!mac.has_sendable_edits());
        assert_eq!(mac.schedule(NOW, false)?, None);
        mac.discard_restores(BTreeSet::from([edit("four").key]), RestoreLoss::RemoteDeletion)?;
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.pending(), 1);
        assert_eq!(mac.send_status()?.limit, None);
        assert_eq!(mac.schedule(NOW + 1, false)?, Some(NOW + 4));
    }
    Ok(())
}

#[test]
fn resumed_membership_reports_a_bad_signature() -> Result<()> {
    let a = Admissions::new(1)?;
    let mut bad = a.heads[1].clone();
    bad.as_array_mut().unwrap()[1] = bytes([0; 64]);
    let mut moved = Manifest::from_signed(&public_key(&a.peers[0].signing), &encode(&a.heads[1]))?;
    moved.root = [9; 32];
    for (link, message) in [(bad, "Invalid sync signature"), (moved.sign(&a.peers[0].signing)?, "Invalid roster transition")] {
        let (db, pins) = a.setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        let proof = encode(&array([array([text("membership"), bytes(a.epoch.roster_tip())]), link.clone()]));
        let page = array([
            link.clone(),
            array([array([uint(2), bytes(proof)])]),
            array([]),
            array([bytes(a.epoch.base()), uint(2), uint(2), bytes([255; 32])]),
            Value::Bool(true),
            Value::Null,
        ]);
        db.execute("INSERT INTO sync_pages VALUES(-1,?1)", [encode(&page)])?;
        let client = Client::new(&Missing, loopback(), a.epoch.group(), a.epoch.generation(), Zeroizing::new(*a.genesis.keys.signing))?;
        let anchor = pins.read()?;
        assert_eq!(
            mac.change_roster(a.epoch.roster(), &encode(&link), None, &client, &a.genesis.secrets.content, &READ, NOW),
            Err(invalid(message))
        );
        assert_eq!((pins.read()?, mac.pending()), (anchor, 1));
    }
    Ok(())
}
struct TwoPages<'a> {
    db: &'a Connection,
    head: std::cell::RefCell<Value>,
    boundary: Value,
    base: Digest,
    rows: Value,
    late: Cell<bool>,
}
impl Transport for TwoPages<'_> {
    fn execute(&self, r: Request) -> Result<Response> {
        let head = self.head.borrow().clone();
        let value = match r.url.rsplit('/').next().unwrap() {
            "ack" => array([Value::Null, array([uint(1), self.boundary.clone()])]),
            "time" => array([uint(sample(31).relay), bytes([43; 16])]),
            "limits" => array([0, 0, 0, 0, 0, 0, 0, 0, sample(32).relay].map(uint)),
            "page" => {
                let q = decode(&r.body, LOG_LIMIT)?;
                if q == array([text("start")]) {
                    return Ok(Response { status: 200, body: encode(&array([
                        head, array([uint(1), self.boundary.clone()]), bytes(self.base), bytes([]),
                    ])) });
                }
                let cursor = &tuple::<3>(&q)?[0];
                let rev = tuple::<7>(&tuple::<2>(&head)?[0])?[1].clone();
                let end = array([bytes(self.base), rev.clone(), rev.clone(), bytes([255; 32])]);
                if *cursor == uint(2) {
                    return Ok(Response {
                        status: 409,
                        body: encode(&array([uint(409), Value::Null])),
                    });
                }
                if matches!(cursor, Value::Integer(_)) {
                    array([
                        head,
                        array([]),
                        array([]),
                        end,
                        Value::Bool(true),
                        Value::Null,
                    ])
                } else if tuple::<4>(cursor)?[2] == uint(0) {
                    let row = tuple::<3>(&list(&self.rows)?[0])?.clone();
                    let next = array([bytes(self.base), rev, row[0].clone(), row[1].clone()]);
                    array([
                        head,
                        array([]),
                        self.rows.clone(),
                        next,
                        Value::Bool(false),
                        Value::Null,
                    ])
                } else {
                    if self.late.replace(false) {
                        let (db, pins) = setup()?;
                        let mut writer = Replica::open(&db, &pins)?;
                        writer.queue(vec![edit("late")], vec![])?;
                        self.db.execute(
                            "INSERT INTO sync_outbox(intent,status) VALUES(?1,'state')",
                            [pack(&writer.image.queue[0])?],
                        )?;
                    }
                    array([
                        head,
                        array([]),
                        array([]),
                        end,
                        Value::Bool(true),
                        Value::Null,
                    ])
                }
            }
            _ => return Err(crate::sync::Error::network()),
        };
        Ok(Response {
            status: 200,
            body: encode(&value),
        })
    }
}

#[test]
fn reconfirm_after_late_edit_and_new_head() -> Result<()> {
    let a = Admissions::new(1)?;
    let (next, head, _, rows) = replacement_after_commit(&a)?;
    let (db, pins) = install_peer(&a, &a.genesis.keys.signing)?;
    db.execute_batch(
        "CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT)",
    )?;
    let relay = TwoPages {
        db: &db,
        head: head.clone().into(),
        boundary: a.heads[0].clone(),
        base: a.epoch.base(),
        rows,
        late: Cell::new(false),
    };
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("keep")], vec![])?;
    assert!(a.run(&mut mac, &relay, 31).is_err());
    let first = mac.review().unwrap();
    assert_eq!((first.reason, first.edits), (StopReason::MissingProofs, 1));
    mac.decide(first, true)?;
    mac.set_reset_roster(next.roster())?;
    let snapshot = |m: &Replica<'_>| {
        (
            m.image.pin.stored.signed.clone(),
            m.image.pin.floor,
            m.image.revision().unwrap(),
            m.image.attempt.clone(),
            m.image.receipt,
            m.image.contact.installed.is_some(),
        )
    };
    let before = snapshot(&mac);
    relay.late.set(true);
    assert!(a.run(&mut mac, &relay, 31).is_err());
    let live = mac.review();
    let mut mac = Replica::open(&db, &pins)?;
    let review = mac.review().unwrap();
    assert_eq!(live, Some(review));
    assert_eq!(
        (review.reason, review.edits),
        (StopReason::ClockConflict, 2)
    );
    assert!(matches!(mac.image.recovery, Recovery::Stopped(_, 1)));
    assert_eq!(snapshot(&mac), before);
    assert!(mac.notices().is_empty() && !mac.state().winning().contains_key(&edit("remote").key));
    assert_eq!(
        mac.image
            .queue
            .iter()
            .flat_map(|i| &i.ops)
            .cloned()
            .collect::<Vec<_>>(),
        vec![edit("keep"), edit("late")]
    );
    {
        let mut m = Manifest::from_signed(
            &{
                let id = tuple::<7>(&tuple::<2>(&head)?[0])?[6].clone();
                next.roster().tip().members[&fixed::<32>(&id)?].sign
            },
            &encode(&head),
        )?;
        m.revision += 1;
        m.parent = Some(hash_value("manifest", &head));
        m.signer = digest(&public_key(&a.genesis.keys.signing));
        *relay.head.borrow_mut() = m.sign(&a.genesis.keys.signing)?;
    }
    mac.decide(review, true)?;
    mac.set_reset_roster(next.roster())?;
    assert_eq!(a.run(&mut mac, &relay, 31)?, Progress::Current);
    let mac = Replica::open(&db, &pins)?;
    assert_eq!(
        (mac.pending(), mac.notices()),
        (0, &[Notice::Matched { discarded: 2 }][..])
    );
    assert!(mac.state().winning().contains_key(&edit("remote").key));
    Ok(())
}

#[test]
#[ignore]
fn collection_before_the_slot_allows_recreation_but_discards_restore_http() -> Result<()> {
    let (group, [a, b]) = RotatedGroup::new()?;
    let mut macs = [Replica::open(&a.0, &a.1)?, Replica::open(&b.0, &b.1)?];
    for name in ["keep", "one", "two"] {
        group.edit(&mut macs, item(name, Verb::Create))?;
    }
    group.collect(&mut macs)?;
    for (name, verb) in [("one", Verb::Create), ("two", Verb::Restore)] {
        group.edit(&mut macs, item(name, Verb::Delete))?;
        let deleted = macs[0].image.revision()?;
        assert_eq!(group.sync(&mut macs[0], 0, true)?, Progress::Current);
        for _ in 0..40 {
            assert_eq!(group.sync(&mut macs[1], 1, true)?, Progress::Current);
            if macs[1].image.pin.floor >= deleted {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(macs[0].image.pin.floor < deleted);
        assert!(macs[1].image.pin.floor >= deleted);

        macs[0].queue(vec![item(name, verb)], vec![])?;
        assert_eq!(group.sync(&mut macs[0], 0, false)?, Progress::Current);
        assert_eq!(macs[0].pending(), 0);
        assert!(macs[0].image.pin.floor >= deleted);
        group.settle(&mut macs)?;
        assert_eq!(live_keys(&macs[1]).contains(&name.to_owned()), verb == Verb::Create);
        assert_eq!(macs[0].notices().len(), usize::from(verb == Verb::Restore));
    }
    Ok(())
}

#[test]
#[ignore]
fn archive_expiry_waits_for_recovery_http() -> Result<()> {
    use crate::model::{ProfileId, ProfileName};

    struct Relay {
        clock: TimedHttp,
        changing: Cell<bool>,
        slots: Cell<usize>,
    }
    impl Transport for Relay {
        fn execute(&self, request: Request) -> Result<Response> {
            if self.changing.get() && (request.url.ends_with("/page") || request.url.ends_with("/ack")) {
                return Ok(Response { status: 409, body: encode(&array([uint(409), Value::Null])) });
            }
            if request.url.ends_with("/slot") {
                self.slots.set(self.slots.get() + 1);
            }
            self.clock.execute(request)
        }
    }

    let admission = Admissions::new(1)?;
    admission.seed(0)?;
    let (db, pins) = admission.setup()?;
    let content = &admission.genesis.secrets.content;
    let relay = Relay {
        clock: TimedHttp(Cell::new(NOW)),
        changing: Cell::new(false),
        slots: Cell::new(0),
    };
    let client = Client::new(
        &relay,
        loopback(),
        admission.epoch.group(),
        admission.epoch.generation(),
        Zeroizing::new(*admission.genesis.keys.signing),
    )?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://expires.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue_workspace(&Workspace::default(), &ws)?;
    let live = ws.clone();
    ws.archive_item(&tab).unwrap();
    mac.queue_workspace(&live, &ws)?;
    let run = |mac: &mut Replica<'_>| mac.sync(&client, content, &READ, relay.clock.0.get(), 128, &ws);
    assert_eq!(run(&mut mac)?, Progress::Current);
    let due = NOW + 365 * DAY;
    relay.clock.0.set(due);
    relay.slots.set(0);
    for recovery in [
        Recovery::Stopped(StopReason::ClockConflict, 1),
        Recovery::Fork(vec![]),
    ] {
        let mut stopped = Replica::open(&db, &pins)?;
        stopped.image.recovery = recovery;
        assert!(run(&mut stopped).is_err());
    }
    relay.changing.set(true);
    assert_eq!(run(&mut mac)?, Progress::NewBase);
    mac.admission = Some(encode(&admission.heads[1]));
    let paused = mac.follow_admission(&client, admission.epoch.roster(), content, &READ, due);
    assert_eq!(paused.unwrap_err().0, "Invalid roster transition");
    relay.changing.set(false);
    assert_eq!(relay.slots.get(), 0);
    assert_eq!(mac.archive_removals()?, 0);
    assert!(mac.queue_expired(&ws, &client, due)?);
    assert!(!mac.has_sendable_edits());
    let pending = mac.send_status()?.pending;
    assert_eq!((pending.edits, pending.items, pending.sealed), (0, 0, 0));
    assert_eq!(mac.schedule(due, false)?, None);
    for _ in 0..2 {
        assert_eq!(run(&mut mac)?, Progress::Current);
        assert_eq!(mac.archive_removals()?, 1);
        assert_eq!(relay.slots.get(), 1);
    }
    Ok(())
}

#[test]
fn closing_notices_preserves_only_the_current_reset_review() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![edit("one")], vec![])?;
    mac.image.notices = vec![
        Notice::Matched { discarded: 4 },
        Notice::RestoreDiscarded {
            key: edit("same").key,
            title: "Same title".into(),
            url: None,
            reason: RestoreLoss::RemoteDeletion,
        },
    ];
    assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
    let review = mac.review().unwrap();
    mac.dismiss_match()?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.review(), Some(review));
    mac.dismiss_restores(0, 1)?;
    let mut mac = Replica::open(&db, &pins)?;
    assert_eq!(mac.review(), Some(review));
    mac.queue(vec![edit("two")], vec![])?;
    assert!(mac.decide(review, true).is_err());
    mac.decide(mac.review().unwrap(), true)
}

#[test]
fn a_second_stop_or_replaced_edit_invalidates_the_review_after_dismissal() -> Result<()> {
    for replace in [false, true] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit("one")], vec![])?;
        mac.image.notices.push(Notice::Matched { discarded: 1 });
        assert!(mac.stop(StopReason::MissingProofs, 1).is_err());
        let old = mac.review().unwrap();
        mac.dismiss_match()?;
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!(mac.review(), Some(old));
        if replace {
            mac.image.queue.clear();
            mac.queue(vec![edit("other")], vec![])?;
        } else {
            assert!(mac.stop(StopReason::MissingProofs, 2).is_err());
        }
        let mut mac = Replica::open(&db, &pins)?;
        let current = mac.review().unwrap();
        assert_eq!((current.reason, current.edits), (old.reason, old.edits));
        assert!(mac.decide(old, true).is_err(), "replace={replace}");
        mac.decide(current, true)?;
    }
    Ok(())
}

#[test]
fn remaining_items_exclude_held_and_signed_intents_and_count_each_id_once() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let item = |id: &str| Operation { key: Key::v1("item", id), ..edit(id) };
    mac.queue(vec![item("signed")], vec![])?;
    for id in ["large", "blocked", "child"] {
        mac.queue(vec![item(id)], vec![])?;
    }
    mac.queue(vec![item("one"), item("two"), edit("other")], vec![])?;
    mac.queue(vec![item("one")], vec![])?;
    let plans = [Plan::Oversized, Plan::Validation, Plan::Dependent, Plan::Packed];
    for (intent, plan) in mac.image.queue.iter_mut().skip(1).zip(plans) {
        intent.plan = plan;
        intent.id = crypto::random()?;
    }
    assert_eq!(mac.send_status()?.pending.items, 3);
    mac.save()?;
    let reread = pending_count(&db.unchecked_transaction()?)?;
    assert_eq!((reread.edits, reread.items, reread.sealed), (6, 3, 0));
    mac.image.attempt = Some(vec![1]);
    let status = mac.send_status()?.pending;
    assert_eq!((status.edits, status.items, status.sealed), (6, 2, 1));
    let signed = mac.image.queue[0].edits.clone();
    mac.image.queue[1].edits = signed;
    assert_eq!(mac.send_status()?.pending.sealed, 0);
    Ok(())
}

#[test]
fn lost_restore_skips_blank_titles() -> Result<()> {
    for (title, saved, expected) in [("", "Saved", "Saved"), (" \t", "  ", "https://lost.test/")] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        let mut ws = Workspace::default();
        ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
        ws.create_space("w", "Home", "home").unwrap();
        ws.create_tab("w", "https://lost.test/").unwrap();
        let tab = ws.selected("w").unwrap().to_owned();
        let item = ws.items.get_mut(&tab).unwrap();
        item.title = Some(title.into());
        let crate::model::ItemKind::Tab { saved_title, .. } = &mut item.kind else { panic!() };
        *saved_title = Some(saved.into());
        let key = Key::v1("item", &tab);
        let body = Some(records::project(&ws)?[&key].clone());
        mac.queue(vec![Operation { key: key.clone(), verb: Verb::Restore, body }], vec![])?;
        mac.discard_due(BTreeSet::from([key]))?;
        assert!(matches!(mac.notices(), [Notice::RestoreDiscarded { title, .. }] if title == expected));
    }
    Ok(())
}

#[test]
fn expiry_does_not_count_as_waiting_or_sealed_beside_an_edit() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let deletes = (0..128).map(|i| Operation {
        key: Key::v1("item", &format!("expired-{i}")),
        verb: Verb::Delete,
        body: None,
    }).collect();
    mac.queue(deletes, vec![])?;
    let intent = &mut mac.image.queue[0];
    intent.action = Action::Expire(1);
    intent.edits.clear();
    intent.id = crypto::random()?;
    let expiry = mac.send_status()?.pending;
    assert_eq!((expiry.edits, expiry.items, expiry.sealed), (0, 0, 0));
    assert_eq!(mac.schedule(NOW, false)?, None);
    mac.queue(vec![Operation { key: Key::v1("item", "live"), ..edit("live") }], vec![])?;
    let reread = pending_count(&db.unchecked_transaction()?)?;
    assert_eq!((reread.edits, reread.items, reread.sealed), (1, 1, 0));
    let before = mac.send_status()?.pending;
    assert_eq!((before.edits, before.items, before.sealed), (1, 1, 0));
    mac.image.attempt = Some(vec![1]);
    let signed = mac.send_status()?.pending;
    assert_eq!((signed.edits, signed.items, signed.sealed), (1, 1, 0));
    Ok(())
}

#[test]
fn receiving_a_space_deletion_releases_its_roots() -> Result<()> {
    receive_space_change(Verb::Delete)
}

#[test]
fn receiving_a_replacement_space_releases_its_old_root() -> Result<()> {
    receive_space_change(Verb::Create)
}

fn receive_space_change(verb: Verb) -> Result<()> {
    use crate::sync::{merge::{Dot, State}, wire::Clock};
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    let first = Dot { epoch: 1, device: [3; 32], incarnation: [4; 16], seq: 1 };
    let clock = Clock { millis: 1, counter: 0, device: first.device };
    let key = Key::v1("space", "home");
    let original = records::project(&ws)?;
    let mut ops = Vec::new();
    for (key, body) in original.clone() {
        ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
    }
    let empty = State::default();
    let prior = empty.merged_verified(first, &[], clock, ops)?;
    let mut cache = None;
    let ids = original.keys().map(|key| key.id.clone()).collect();
    prior.check_received_changes(&empty, &BTreeSet::from([clock]), &ids, &mut cache)?;

    let body = if verb == Verb::Delete {
        None
    } else {
        ws.spaces[0].pinned = "new-pinned".into();
        Some(records::project(&ws)?.remove(&key).unwrap())
    };
    let change = Operation { key: key.clone(), verb, body };
    let fields = records::expand(&change, Some(&original[&key]))?;
    let next = Clock { millis: 2, ..clock };
    let received = prior.merged_verified(Dot { seq: 2, ..first }, &[], next, fields)?;
    let changed = BTreeSet::from([key.id.clone()]);
    received.check_received_changes(&prior, &BTreeSet::from([next]), &changed, &mut cache)?;
    assert_eq!(received.winning()[&key].operation.body, change.body);
    Ok(())
}

#[test]
fn a_profile_in_another_state_cannot_authorize_a_received_space() -> Result<()> {
    use crate::sync::{merge::{Dot, State}, wire::Clock};
    let device = [3; 32];
    let dot = Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 };
    let clock = Clock { millis: 1, counter: 0, device };
    let clocks = BTreeSet::from([clock]);
    let empty = State::default();
    let mut rows = records::project(&rejoin_workspace())?;
    let profile = rows.keys().find(|key| key.kind == "profile_name").unwrap().clone();
    let name = Operation { body: rows.remove(&profile), key: profile.clone(), verb: Verb::Create };
    let other = empty.merged_verified(dot, &[], clock, vec![name])?;
    let mut cache = None;
    other.check_received_changes(&empty, &clocks, &BTreeSet::from([profile.id]), &mut cache)?;

    let key = Key::v1("space", "home");
    let space = Operation { body: rows.remove(&key), key, verb: Verb::Create };
    let received = empty.merged_verified(dot, &[], clock, records::expand(&space, None)?)?;
    let changed = BTreeSet::from([space.key.id]);
    let error = received.check_received_changes(&empty, &clocks, &changed, &mut cache).unwrap_err();
    assert_eq!(error.0, "Unverified item reference");
    Ok(())
}

#[test]
fn movement_clock_needs_history_on_send_and_receive() -> Result<()> {
    use crate::sync::{merge::{Dot, State}, wire::{Clock, hex}};
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://movement.test/").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    let device = [3; 32];
    let dot = Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 };
    let clock = Clock { millis: 11, counter: 0, device };
    let prior = State::default();
    let receive = |state: &State, clocks: &BTreeSet<Clock>| {
        let changed = state.winning().keys().map(|key| key.id.clone()).collect();
        state.check_received_changes(&prior, clocks, &changed, &mut None)
    };
    for millis in [10, 11, 12] {
        let movement = Clock { millis, ..clock };
        ws.items.get_mut(&tab).unwrap().membership.hlc =
            crate::model::Hlc { millis, counter: 0, node: hex(&device) };
        let mut ops = Vec::new();
        for (key, body) in records::project(&ws)? {
            ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
        }
        let mut state = State::default();
        let clocks = BTreeSet::from([clock]);
        if millis == 11 {
            let mut orphan = State::default();
            let partial = ops.iter().filter(|op| !op.key.kind.starts_with("space")).cloned().collect();
            orphan.merge_verified(dot, &[], clock, partial)?;
            assert_eq!(receive(&orphan, &clocks).unwrap_err().0, "Unverified item reference");
            orphan.check_current(&prior, &clocks)?;
            assert!(orphan.check_sent(&prior, clock).is_err());
            let mut other = ws.clone();
            other.profile_bindings.insert("Profile 1".into(), crate::model::ProfileId([9; 16]));
            other.profile_names.insert("Profile 1".into(), crate::model::ProfileName { name: "Other".into(), user_renamed: true });
            other.create_space("w", "Other", "other").unwrap();
            other.spaces.iter_mut().find(|s| s.id == "other").unwrap().profile = crate::model::Profile::from_directory("Profile 1");
            let root = other.spaces.iter().find(|s| s.id == "home").unwrap().pinned.clone();
            other.create_folder("parent", "Parent", &root, 0, &[]).unwrap();
            other.items.get_mut("parent").unwrap().membership.hlc = ws.items[&tab].membership.hlc.clone();
            other.create_tab("w", "https://leaf.test/").unwrap();
            let leaf = other.selected("w").unwrap().to_owned();
            other.items.get_mut(&leaf).unwrap().membership.hlc = ws.items[&tab].membership.hlc.clone();
            for target in ["parent", &root, &leaf] {
                let child = other.items.get_mut(&tab).unwrap();
                child.profile_id = Some(crate::model::ProfileId([9; 16]));
                child.membership.parent = Some(target.into());
                let mut edits = Vec::new();
                for (key, body) in records::project(&other)? {
                    edits.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
                }
                let mut merged = State::default();
                assert!(merged.merge_verified(dot, &[dot], clock, edits.clone()).is_err());
                merged.merge_verified(dot, &[], clock, edits)?;
                assert!(merged.check_changes(&prior, clock).is_err());
                assert!(merged.check_sent(&prior, clock).is_err());
                if target == leaf {
                    assert!(receive(&merged, &clocks).is_err());
                    assert!(merged.check_current(&prior, &clocks).is_err());
                } else {
                    receive(&merged, &clocks)?;
                    merged.check_current(&prior, &clocks)?;
                    let view = merged.workspace(&other)?;
                    assert_eq!(view.space_of(&tab).unwrap().id, "other");
                }
            }
            for cycle in [false, true] {
                let mut broken = ws.clone();
                if cycle {
                    let root = broken.spaces[0].pinned.clone();
                    broken.create_folder("outer", "Outer", &root, 0, &[]).unwrap();
                    broken.create_folder("inner", "Inner", "outer", 0, &[]).unwrap();
                    for (id, parent) in [("outer", "inner"), ("inner", "outer")] {
                        let item = broken.items.get_mut(id).unwrap();
                        item.membership.parent = Some(parent.into());
                        item.membership.hlc = ws.items[&tab].membership.hlc.clone();
                    }
                } else {
                    broken.items.get_mut(&tab).unwrap().profile_id = Some(crate::model::ProfileId([9; 16]));
                }
                let mut invalid = State::default();
                let mut edits = Vec::new();
                for (key, body) in records::project(&broken)? {
                    edits.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
                }
                invalid.merge_verified(dot, &[], clock, edits)?;
                assert!(invalid.check_changes(&prior, clock).is_err());
                assert!(invalid.check_sent(&prior, clock).is_err());
                if cycle {
                    receive(&invalid, &clocks)?;
                    invalid.check_current(&prior, &clocks)?;
                    let view = invalid.workspace(&ws)?;
                    view.check_tree().unwrap();
                    for id in ["inner", "outer"] {
                        assert_eq!(view.space_of(id).map(|s| s.id.as_str()), Some("home"), "{:?}", view.items.get(id));
                    }
                } else {
                    assert!(receive(&invalid, &clocks).is_err());
                    assert!(invalid.check_current(&prior, &clocks).is_err());
                }
            }
        }
        state.merge_verified(dot, &[], clock, ops)?;
        let received = receive(&state, &clocks);
        if millis == 11 {
            received?;
        } else {
            assert_eq!(received.unwrap_err().0, "Unverified membership clock");
        }
        assert_eq!(receive(&state, &BTreeSet::from([clock, movement])).is_ok(), millis <= 11);
        assert_eq!(state.check_current(&prior, &clocks).is_ok(), millis <= 11);
    }
    Ok(())
}

#[test]
#[ignore]
fn reset_writer_rotates_then_recreates_below_known_deletion_http() -> Result<()> {
    use crate::sync::{membership::EpochSecrets, transport::RotationLease};
    let (mut group, [a, j]) = RotatedGroup::new()?;
    let mut reader = Replica::open(&a.0, &a.1)?;
    let mut writer = Replica::open(&j.0, &j.1)?;
    let key = edit("again").key;
    reader.queue(vec![edit("keep"), item("again", Verb::Create)], vec![])?;
    assert_eq!(group.sync(&mut reader, 0, false)?, Progress::Current);
    group.relay.0.set(NOW + 240);
    reader.queue(vec![item("again", Verb::Delete)], vec![])?;
    assert_eq!(group.sync(&mut reader, 0, false)?, Progress::Current);
    let known = reader.state().winning()[&key].clone();
    assert!(!known.dependencies.is_empty());
    let client = group.client(1)?;
    let session = writer.image.session(
        &client,
        &group.content,
        &group.read,
        group.relay.0.get(),
        128,
    )?;
    assert_eq!(writer.match_current(&session, 1, &mut None)?, None);
    let reset = &writer.state().winning()[&key];
    assert_eq!(reset.clock.millis, 0);
    assert!(reset.dependencies.is_empty());
    assert_eq!(reset.dot, known.dot);
    reader.image.map = Map::default();
    let secrets = EpochSecrets::generate()?;
    let seed = &group.a.peers[0].signing;
    let build = |writer: &Replica<'_>| -> Result<_> {
        let payload = writer.rotation_base(&group.content, &secrets.content)?;
        let reserved_bytes = payload.size();
        let base = payload.bind(&RotationLease {
            id: [7; 16],
            expires: NOW + 600,
            reserved_bytes,
        })?;
        let dir = &base.directory;
        let (proposal, _) = Proposal::rotation_roster(
            &group.epoch,
            seed,
            &group.epoch.roster().tip().members,
            &secrets,
            dir.base,
            &[],
        )?;
        let mut history = group.history.clone();
        history.push(proposal.roster);
        let epoch = Epoch::verify_roster(
            &history,
            group.epoch.group(),
            group.epoch.generation(),
            public_key(&group.a.genesis.keys.signing),
            &secrets.content,
        )?;
        let mut tree = Tree::default();
        for (id, desc, rev) in &dir.entries {
            if rev.is_none() {
                tree.set(*id, Some(desc))?;
            }
        }
        let pin = &writer.image.pin;
        let mut head = pin.manifest()?;
        let old = head.root;
        head.scope = array([
            uint(2),
            bytes(epoch.generation()),
            bytes(epoch.group()),
            uint(2),
            uint(epoch.revision()),
            bytes(epoch.roster_tip()),
        ]);
        head.revision += 1;
        head.parent = Some(pin.hash());
        head.root = state_root(tree.root(), dir.base, &[0]);
        head.transition = epoch.roster_tip();
        head.signer = digest(&public_key(seed));
        let signed = head.sign(seed)?;
        let link = array([
            bytes(pin.hash()),
            bytes(hash_value("manifest", &signed)),
            bytes(old),
            bytes(head.root),
            bytes(epoch.roster_tip()),
            bytes(dir.base),
            bytes(dir.digest()?),
        ]);
        let sig = crypto::sign(seed, &crypto::item::statement("rotation", &link));
        let event = array([
            text("rotation"),
            link,
            bytes(sig),
            base.index.clone(),
            bytes([]),
        ]);
        let proof = encode(&array([event, signed.clone()]));
        let result =
            reader.verify_rotations(&epoch, &group.content, &secrets.content, 1, &[proof], |q| {
                base.part(q)
            });
        Ok((epoch, base, signed, sig, result))
    };
    let keep = edit("keep").key;
    writer.image.state.entries.get_mut(&keep).unwrap()[0]
        .operation
        .body = Some(b"false".to_vec());
    assert!(matches!(build(&writer)?.4, Err(VerifyError::Fork)));
    writer.image.state.entries.get_mut(&keep).unwrap()[0]
        .operation
        .body = Some(b"true".to_vec());
    let (epoch, base, signed, sig, checked) = build(&writer)?;
    let checked = checked.unwrap();
    assert_eq!(checked.state.high_water(), known.clock);
    let read = *crypto::epoch_key(&secrets.content, epoch.group(), 2, "relay");
    fixture(
        "rotate-state",
        array([
            signed.clone(),
            bytes(epoch.base()),
            bytes(public_key(&read)),
            uint(2),
        ]),
    )?;
    writer.change_roster(
        epoch.roster(),
        &encode(&signed),
        Some((base.directory, sig)),
        &client,
        &group.content,
        &read,
        group.relay.0.get(),
    )?;
    reader.image.map = checked.candidate.map().clone();
    reader.image.pin = checked.candidate.pin;
    reader.cache = checked.candidate.cache;
    reader.image.directory = checked.directory;
    reader.image.state = checked.state;
    reader.persist(Change::Reset)?;
    group.epoch = epoch;
    group.content = secrets.content;
    group.read = read;
    group.relay.0.set(NOW + 61);
    let mut macs = [Replica::open(&a.0, &a.1)?, writer];
    macs[1].queue(vec![edit("later")], vec![])?;
    assert_eq!(group.sync(&mut macs[1], 1, false)?, Progress::Current);
    assert!(macs[1].state().winning()[&edit("later").key].clock < known.clock);
    assert_eq!(group.sync(&mut macs[0], 0, false)?, Progress::Current);
    assert_eq!(macs[0].state().frontiers(), macs[1].state().frontiers());
    group.collect(&mut macs)?;
    macs[1].queue(vec![item("again", Verb::Create)], vec![])?;
    group.settle(&mut macs)?;
    assert_eq!(live_keys(&macs[0]), ["again", "keep", "later"]);
    assert_eq!(macs[0].state().frontiers(), macs[1].state().frontiers());
    Ok(())
}

#[test]
fn today_protection_does_not_change_publication_or_join_review() -> Result<()> {
    use crate::sync::initial::{Choices, creator_preview, review_version};
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.profile_names.insert("Default".into(), crate::model::ProfileName { name: "Home".into(), user_renamed: true });
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://protection.test/").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    let preview = |w: &Workspace| creator_preview([5; 16], w, &Choices::default());
    let before = preview(&ws)?;
    let rows = records::project(&ws)?;
    let review = review_version(&rows, Some(&ws))?;
    ws.repaired_today.insert(tab.clone(), 555);
    assert_eq!(rows, records::project(&ws)?);
    assert_eq!(review, review_version(&rows, Some(&ws))?);
    let after = preview(&ws)?;
    assert_eq!(before.approved_content, after.approved_content);
    assert_eq!(before.added, after.added);
    ws.apply(&crate::model::Op::Delete(crate::model::Kind::Item, tab.clone()));
    assert!(!ws.repaired_today.contains_key(&tab));
    Ok(())
}

#[test]
fn reset_keeps_signed_fork_and_rollback_evidence() -> Result<()> {
    for rollback in [false, true] {
        let (db, pins) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        let mut head = initial().0;
        if rollback {
            mac.image.pin = successor()?.0;
            mac.image.pin.floor = 1;
            mac.persist(Change::Reset)?;
        } else {
            head.transition = [0; 32];
        }
        let relay = pages(1, head.sign(&A)?);
        let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
        let session = Session {
            client: &client,
            epoch: 1,
            keys: ItemKeys::new(&READ, [42; 16], 1),
            read: &READ,
            seconds: NOW,
            size: 128,
        };
        mac.image.recovery = Recovery::Matching { floor: 1, edits: 0, confirmed: true };
        mac.save()?;
        assert_eq!(mac.match_current(&session, 1, &mut None).unwrap_err(), invalid("Conflicting sync history"));
        let mac = Replica::open(&db, &pins)?;
        assert!(mac.ensure_running().is_err());
        assert!(matches!(mac.image.recovery, Recovery::Fork(e) if e == vec![encode(&relay.head)]));
    }
    Ok(())
}

#[test]
#[ignore]
fn clear_capture_cost() -> Result<()> {
    let (db, _) = setup()?;
    db.execute_batch("CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT); CREATE TABLE sync_local_key(kind TEXT,id TEXT)")?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://recover.test").unwrap();
    let tab = ws.selected("w").unwrap().to_owned();
    let mut item = ws.items[&tab].clone();
    for i in 1..20_000 {
        item.id = format!("tab-{i}");
        item.membership.order = format!("V{i:08}z");
        ws.items.insert(item.id.clone(), item.clone());
    }
    let mut after = ws.clone();
    after.items.get_mut(&tab).unwrap().title = Some("Changed".into());
    for _ in 0..5 {
        let t = std::time::Instant::now();
        capture(&db, &ws, &after, None, None)?;
        eprintln!("capture us {}", t.elapsed().as_micros());
    }
    Ok(())
}

#[test]
fn clear_reads_existing_notices_and_capture() -> Result<()> {
    for (raw, reason) in [
        (b"\xa1pRestoreDiscarded\xa4ckey\xa3dkindditemfschema\x01bidatetitleaAcurl\xf6freasonnRemoteDeletion".as_slice(), RestoreLoss::RemoteDeletion),
        (b"\xa1pRestoreDiscarded\xa4ckey\xa3dkindditemfschema\x01bidatetitleaAcurl\xf6freasonmRetryDeadline".as_slice(), RestoreLoss::RetryDeadline),
        (b"\xa1pRestoreDiscarded\xa4ckey\xa3dkindditemfschema\x01bidatetitleaAcurl\xf6freasonjLocalClear".as_slice(), RestoreLoss::LocalClear),
    ] {
        let notice: Notice = unpack(raw)?;
        assert_eq!(notice, Notice::RestoreDiscarded {
            key: Key::v1("item", "t"), title: "A".into(), url: None, reason,
        });
        assert_eq!(pack(&notice)?, raw);
    }
    let raw = b"\xa9eedits\xa0ghistory\xa0dplandOpenbid\x90\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01\x01cops\x81\xa3ckey\xa3dkindditemfschema\x01bidaadverbfDeletedbody\xf6fbefore\x81\xf6jreferences\x80elocal\xa0faction\xa1gCapture\xa2greading\xf6harchived\x81aa";
    let intent: Intent = unpack(raw)?;
    assert!(matches!(&intent.action, Action::Capture { restored, .. } if restored.is_empty()));
    assert_eq!(pack(&intent)?, raw.as_slice());
    Ok(())
}

#[test]
fn clear_prunes_inherited_tabs_but_keeps_explicit_archives() -> Result<()> {
    let (db, pins) = setup()?;
    db.execute_batch("CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,intent BLOB,status TEXT);
        CREATE TABLE sync_local_key(kind TEXT,id TEXT)")?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_folder("folder", "Docs", "home:pinned", 0, &[]).unwrap();
    let mut add = |url: &str| {
        ws.create_tab("w", url).unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        ws.move_item(&id, "folder", 0, false).unwrap();
        id
    };
    let live = add("https://live.test/");
    let archived = add("https://archived.test/");
    ws.archive_item(&archived).unwrap();
    let mut before = ws.clone();
    before.items.get_mut("folder").unwrap().lifecycle = crate::model::Lifecycle::Archived;
    assert!(before.is_archived(&live) && !ws.is_archived(&live));
    assert!(before.is_archived(&archived) && ws.is_archived(&archived));
    let mut mac = Replica::open(&db, &pins)?;
    mac.clear_archive(&["folder".into(), live, archived.clone()])?;
    let old = mac.image.queue[0].id;
    capture(&db, &before, &ws, None, None)?;
    assert_eq!(waiting_clear(&db)?, HashSet::from([archived.clone()]));
    mac.save_pending()?;
    let new = mac.image.queue[0].id;
    assert_ne!(old, new);
    let mac = Replica::open(&db, &pins)?;
    let first = &mac.image.queue[0];
    assert_eq!(first.id, new);
    assert_eq!(first.ops.len(), 1);
    assert_eq!(first.ops[0].key.id, archived);
    assert_eq!(first.before.len(), 1);
    assert_eq!(first.edits.values().next(), Some(&BTreeSet::from([0])));
    Ok(())
}

#[test]
fn remote_tab_purge_replays_with_the_interrupted_install() -> Result<()> {
    remote_tab_purge(crate::model::Lifecycle::Open, false)
}

#[test]
fn startup_receive_deletion_keeps_the_selected_page() -> Result<()> {
    remote_tab_purge(crate::model::Lifecycle::Unloaded, false)
}

#[test]
fn startup_receive_archive_and_deletion_keeps_the_selected_page() -> Result<()> {
    remote_tab_purge(crate::model::Lifecycle::Unloaded, true)
}

fn remote_tab_purge(lifecycle: crate::model::Lifecycle, archive_first: bool) -> Result<()> {
    let (db, pins) = setup()?;
    db.execute_batch("CREATE TABLE records(kind TEXT,id TEXT,body TEXT,PRIMARY KEY(kind,id));
        CREATE TABLE journal(kind TEXT,id TEXT,body TEXT);
        CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
        BEGIN SELECT RAISE(ABORT, 'interrupted'); END")?;
    db.execute_batch(crate::sync::store::SCHEMA)?;
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://gone.test").unwrap();
    let gone = local.selected("w").unwrap().to_owned();
    local.create_tab("w", "https://keep.test").unwrap();
    local.select_item("other", &gone).unwrap();
    local.items.get_mut(&gone).unwrap().lifecycle = lifecycle;
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    let mut mac = Replica::open(&db, &pins)?;
    let device = [3; 32];
    let old = mac.image.state.clone();
    let first = merge::Dot { epoch: 1, device, incarnation: [4; 16], seq: 1 };
    let mut deps = vec![];
    if archive_first {
        let mut peer = local.clone();
        peer.archive_item(&gone).unwrap();
        let key = Key::v1("item", &gone);
        let body = records::project(&peer)?[&key].clone();
        let archive = Operation { key, verb: Verb::Create, body: Some(body) };
        mac.image.state.merge_verified(first, &[], Clock { millis: 10, counter: 0, device }, records::expand(&archive, None)?)?;
        deps.push(first);
    }
    mac.image.state.merge_verified(
        merge::Dot { seq: first.seq + deps.len() as u64, ..first }, &deps,
        Clock { millis: 11, counter: 0, device },
        vec![Operation { key: Key::v1("item", &gone), verb: Verb::Delete, body: None }],
    )?;
    assert!(mac.persist(Change::Receive {
        rotated: false, state: &old, map: &mac.image.map.clone(), released: BTreeSet::new(),
        local_deletions: BTreeMap::new(), foreign: BTreeSet::new(), removed: 0,
    }).is_err());
    let interrupted = mac.local_workspace()?;
    assert!(interrupted.items.contains_key(&gone));
    assert!(interrupted.history_purges.is_empty());
    db.execute_batch("DROP TRIGGER interrupt")?;
    let saved = Replica::open(&db, &pins)?.local_workspace()?;
    assert!(!saved.items.contains_key(&gone));
    assert_eq!(saved.selected("w"), local.selected("w"));
    let replacement = saved.selected("other").expect("the replacement must be selected");
    assert_ne!(replacement, gone);
    assert_eq!(saved.items[replacement].kind, local.items[&gone].kind);
    assert_eq!(saved.items.values().filter(|i| i.kind == local.items[&gone].kind).count(), 1);
    assert_eq!(saved.history_purges.len(), 1);
    let (profile, id, stamp) = saved.history_purges.values().next().unwrap();
    assert_eq!(profile, &crate::model::Profile::Default);
    assert_eq!(id, &gone);
    assert!(*stamp > local.items[&gone].lifecycle_changed_at);
    let mut reopened = Replica::open(&db, &pins)?;
    assert_eq!(reopened.local_workspace()?.history_purges, saved.history_purges);
    reopened.persist(Change::Rebase(BTreeSet::from([Key::v1("item", &gone)])))?;
    assert_eq!(reopened.local_workspace()?.history_purges, saved.history_purges);
    Ok(())
}

#[test]
fn profile_removal_notices_commit_with_the_workspace_and_survive_replay() -> Result<()> {
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    use crate::storage::Store;

    let file = tempfile::NamedTempFile::new().unwrap();
    let path = file.path();
    let pins = std::sync::Arc::new(Pins::default());
    let open = || Store::open_pinned(path, None, pins.clone()).unwrap().0;
    drop(open());
    let db = Connection::open(path)?;
    install(&db, &pins)?;
    db.execute("DROP TABLE sync_profile_removals", [])?;
    let store = open();
    assert!(store.profile_removals()?.is_empty());

    let mut local = Workspace::default();
    local.register_profile_bindings(vec!["Default".into()], false).unwrap();
    local.create_space("w", "旅行", "travel").unwrap();
    local.create_tab("w", "https://maps.test/").unwrap();
    let tab = local.selected("w").unwrap().to_owned();
    local.add_rule(Rule {
        id: "map".into(),
        profile: crate::model::Profile::Default,
        destination: Destination::Space(SpaceTarget::Space("travel".into())),
        conditions: vec![
            UrlCondition { style: MatchStyle::Contains, text: "maps.test".into() },
            UrlCondition { style: MatchStyle::Equals, text: "https://trip.test/".into() },
        ],
    }).unwrap();
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    let mut mac = Replica::open(&db, pins.as_ref())?;
    let dot = merge::Dot { epoch: 1, device: [1; 32], incarnation: [2; 16], seq: 1 };
    let clock = Clock { millis: 1_800_000_000_000, counter: 0, device: dot.device };
    mac.image.state.merge_verified(dot, &[], clock, vec![Operation {
        key: Key::v1("profile_deletion", &hex(&local.profile_bindings["Default"].0)),
        verb: Verb::Put,
        body: Some(b"true".to_vec()),
    }])?;
    mac.persist(Change::Recover)?;
    let hidden = store.profile_removals()?;
    assert_eq!(hidden.len(), 1);
    assert!(hidden[0].1.contains("maps.test") && hidden[0].1.contains("https://trip.test/"));
    let release = || Change::Rebase(BTreeSet::from([Key::v1("space", "travel"), Key::v1("routing_rule", "map")]));
    db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;")?;
    assert!(mac.persist(release()).is_err());
    assert_eq!(crate::storage::load(&db)?.spaces.len(), 1);
    assert_eq!(store.profile_removals()?, hidden);
    db.execute("DROP TRIGGER interrupt", [])?;
    drop(store);
    let mut resumed = Replica::open(&db, pins.as_ref())?;
    let after = resumed.local_workspace()?;
    assert!(after.spaces.is_empty() && after.routing_rules.is_empty());
    assert!(after.is_archived(&tab));
    resumed.persist(release())?;
    let notices = open().profile_removals()?;
    assert_eq!(notices.len(), 2);
    assert!(notices.iter().any(|(_, text)| text.contains("旅行") && text.contains("Archive")));
    assert!(notices.iter().any(|(_, text)| text.contains("maps.test") && text.contains("https://trip.test/")));
    open().dismiss_profile_removals(notices[0].0)?;
    assert_eq!(open().profile_removals()?, notices[1..]);
    open().dismiss_profile_removals(notices[1].0)?;
    resumed.persist(release())?;
    assert!(open().profile_removals()?.is_empty());
    Ok(())
}

#[test]
fn reset_limits_invalid_pages_across_restarts() -> Result<()> {
    struct Broken {
        inner: PagesRelay,
        requests: Cell<usize>,
        corrupt: Cell<bool>,
    }
    impl Transport for Broken {
        fn execute(&self, r: Request) -> Result<Response> {
            if !r.url.ends_with("/page") { return self.inner.execute(r); }
            self.requests.set(self.requests.get() + 1);
            let req = decode(&r.body, LOG_LIMIT)?;
            if !self.corrupt.get() || req == array([text("start")]) {
                return self.inner.execute(r);
            }
            let cursor = &tuple::<3>(&req)?[0];
            let last = fixed::<32>(&tuple::<4>(cursor)?[3])?[0];
            let next = last.wrapping_add(1);
            let done = next == 50;
            let key = bytes([if done { 255 } else { next }; 32]);
            let rows = if done {
                array([])
            } else {
                array([array([uint(2), key.clone(), bytes([])])])
            };
            Ok(Response { status: 200, body: encode(&array([
                self.inner.head.clone(), array([]), rows,
                array([bytes(self.inner.base), uint(2), uint(2), key]),
                Value::Bool(done), Value::Null,
            ])) })
        }
    }

    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = Pins::default();
    {
        let db = Connection::open(file.path())?;
        install(&db, &pins)?;
        let mut mac = Replica::open(&db, &pins)?;
        mac.queue(vec![edit("offline")], vec![])?;
        mac.image.recovery = Recovery::Matching { floor: 2, edits: 1, confirmed: true };
        mac.save()?;
    }
    let relay = Broken {
        inner: pages(2, successor()?.1),
        requests: Cell::new(0),
        corrupt: Cell::new(true),
    };
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    let run = |elapsed| -> Result<Progress> {
        let db = Connection::open(file.path())?;
        let mut mac = Replica::open(&db, &pins)?;
        assert_eq!((mac.pending(), mac.image.revision()?), (1, 1));
        relay.inner.time.set(sample(31).relay + elapsed);
        mac.sync(&client, &READ, &READ, relay.inner.time.get(), 128, &Workspace::default())
    };
    assert!(matches!(run(0)?, Progress::Wait(_)));
    assert_eq!(relay.requests.get(), 48);
    assert!(matches!(run(61)?, Progress::Wait(_)));
    assert_eq!(relay.requests.get(), 96);
    let failed = invalid("Reset verification failed");
    assert_eq!(run(122), Err(failed.clone()));
    assert_eq!(relay.requests.get(), 106);
    assert_eq!(run(421), Err(failed.clone()));
    assert_eq!(relay.requests.get(), 106);
    assert!(matches!(run(422)?, Progress::Wait(_)));
    assert_eq!(run(483), Err(failed.clone()));
    assert_eq!(relay.requests.get(), 159);
    relay.corrupt.set(false);
    assert_eq!(run(1082), Err(failed));
    assert_eq!(relay.requests.get(), 159);
    assert_eq!(run(1083)?, Progress::Current);
    assert_eq!(relay.requests.get(), 162);
    let db = Connection::open(file.path())?;
    assert_eq!(Replica::open(&db, &pins)?.image.revision()?, 2);
    Ok(())
}

#[test]
fn edited_tab_remains_recoverable_after_reset_and_sync() -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let store = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap().0;
    let db = Connection::open(file.path())?;
    install(&db, &pins)?;
    let mut before = Workspace::default();
    before.register_profile_bindings(vec!["Default".into()], false).unwrap();
    before.create_space("w", "Home", "home").unwrap();
    let mut ops = Vec::new();
    for (key, body) in records::project(&before)? {
        ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
    }
    before.create_tab("w", "https://lost.test/").unwrap();
    let id = before.selected("w").unwrap().to_owned();
    before.rename_tab(&id, "Original").unwrap();
    let key = Key::v1("item", &id);
    ops.push(Operation { key: key.clone(), verb: Verb::Delete, body: None });
    let mut local = before.clone();
    local.move_item(&id, "home:pinned", 0, false).unwrap();
    local.create_tab("w", "https://selected.test/").unwrap();
    let save = |from: &Workspace, to: &Workspace| -> Result<()> {
        let tx = db.unchecked_transaction()?;
        capture(&tx, from, to, None, None)?;
        crate::storage::write_ops(&tx, &to.to_ops(), false)?;
        tx.commit()?;
        Ok(())
    };
    save(&before, &local)?;
    let mut mac = Replica::open(&db, pins.as_ref())?;
    mac.save_pending()?;
    mac.image.recovery = Recovery::Matching { floor: 1, edits: mac.pending(), confirmed: false };
    mac.save()?;
    let dot = merge::Dot { epoch: 1, device: [1; 32], incarnation: [2; 16], seq: 1 };
    mac.image.state.merge_verified(dot, &[], Clock { millis: 1, counter: 0, device: dot.device }, ops)?;
    db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
        BEGIN SELECT RAISE(ABORT,'interrupted'); END;")?;
    assert!(mac.persist(Change::Reset).is_err());
    db.execute("DROP TRIGGER interrupt", [])?;
    let mut edited = local.clone();
    edited.rename_tab(&id, "Edited later").unwrap();
    save(&local, &edited)?;

    let mut mac = Replica::open(&db, pins.as_ref())?;
    let reopened = mac.local_workspace()?;
    assert_eq!(reopened.items[&id].title.as_deref(), Some("Edited later"));
    let relay = pages(1, initial().0.sign(&A)?);
    relay.time.set(NOW);
    mac.local_time = Some((sample(0).wall, sample(0).reading.unwrap()));
    let client = Client::new(&relay, loopback(), [42; 16], [43; 16], Zeroizing::new(A))?;
    assert_eq!(mac.sync(&client, &READ, &READ, NOW, 128, &reopened)?, Progress::Current);
    let notice = Notice::RestoreDiscarded {
        key, title: "Original".into(), url: Some("https://lost.test/".into()), reason: RestoreLoss::AutomaticReset,
    };
    assert!(mac.local_workspace()?.items.contains_key(&id) || store.replica_notices()?.1.contains(&notice));
    Ok(())
}

fn reset_moved_tabs(confirmed: bool, count: usize, interrupt: bool) -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let store = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap().0;
    let db = Connection::open(file.path())?;
    install(&db, &pins)?;
    let mut before = Workspace::default();
    before.register_profile_bindings(vec!["Default".into()], false).unwrap();
    before.create_space("w", "Home", "home").unwrap();
    before.create_tab("w", "https://kept.test/").unwrap();
    let kept = before.selected("w").unwrap().to_owned();
    let mut ops = Vec::new();
    for (key, body) in records::project(&before)? {
        ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
    }
    before.create_folder("folder", "Docs", "home:pinned", 0, &[]).unwrap();
    let mut ids = BTreeSet::new();
    for i in 0..count {
        before.create_tab("w", &format!("https://lost.test/{i}")).unwrap();
        let id = before.selected("w").unwrap().to_owned();
        before.move_item(&id, "folder", 0, false).unwrap();
        ids.insert(id);
    }
    before.create_tab("w", "https://rename.test/").unwrap();
    let renamed = before.selected("w").unwrap().to_owned();
    before.create_tab("w", "https://own.test/").unwrap();
    let own = before.selected("w").unwrap().to_owned();
    let mut local = before.clone();
    local.create_folder("target", "Target", "home:pinned", 0, &[]).unwrap();
    for id in ["folder", &kept, &own] { local.move_item(id, "target", 0, false).unwrap(); }
    local.rename_tab(&renamed, "Rename only").unwrap();
    let lost = ids.first().unwrap().clone();
    local.rename_tab(&lost, "Latest").unwrap();
    let tx = db.unchecked_transaction()?;
    capture(&tx, &before, &local, None, None)?;
    let moved = local.clone();
    local.archive_item(&own).unwrap();
    local.delete_archive_item(&own).unwrap();
    capture(&tx, &moved, &local, None, None)?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    let mut mac = Replica::open(&db, pins.as_ref())?;
    mac.save_pending()?;
    let edits = mac.pending();
    assert!(edits > 0);
    mac.image.recovery = Recovery::Matching { floor: 1, edits, confirmed };
    let dot = merge::Dot { epoch: 1, device: [1; 32], incarnation: [2; 16], seq: 1 };
    mac.image.state.merge_verified(dot, &[], Clock { millis: 1, counter: 0, device: dot.device }, ops)?;
    if interrupt {
        db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            BEGIN SELECT RAISE(ABORT,'interrupted'); END;")?;
        assert!(mac.persist(Change::Reset).is_err());
        assert!(crate::storage::load(&db)?.items.contains_key(&lost));
        assert!(store.replica_notices()?.1.is_empty());
        let survivor = ids.last().unwrap();
        let mut edited = local.clone();
        edited.rename_tab(survivor, "Edited later").unwrap();
        let tx = db.unchecked_transaction()?;
        capture(&tx, &local, &edited, None, None)?;
        crate::storage::write_ops(&tx, &edited.to_ops(), false)?;
        tx.commit()?;
        assert!(Replica::open(&db, pins.as_ref()).is_err());
        assert!(store.replica_notices()?.1.is_empty());
        db.execute("DROP TRIGGER interrupt", [])?;
        let reopened = Replica::open(&db, pins.as_ref())?;
        assert_eq!(reopened.local_workspace()?.items[survivor].title.as_deref(), Some("Edited later"));
        assert_eq!(reopened.notices(), store.replica_notices()?.1);
    } else {
        let start = std::time::Instant::now();
        mac.persist(Change::Reset)?;
        eprintln!("{count} tabs reset and saved in {:?}", start.elapsed());
    }
    for _ in 0..2 {
        let mac = Replica::open(&db, pins.as_ref())?;
        let after = mac.local_workspace()?;
        assert!(after.items.contains_key(&kept));
        for id in &ids {
            assert_eq!(after.items.contains_key(id), interrupt && Some(id) == ids.last());
        }
        let start = std::time::Instant::now();
        let (_, notices) = store.replica_notices()?;
        eprintln!("read {} notices in {:?}", notices.len(), start.elapsed());
        assert_eq!(notices.len(), 1 + if confirmed { 0 } else { ids.len() });
        assert!(notices.contains(&Notice::Matched { discarded: edits }));
        let mut expected = if confirmed { BTreeSet::new() } else { ids.clone() };
        for notice in notices {
            if let Notice::RestoreDiscarded { key, title, url, reason } = notice {
                assert_eq!(reason, RestoreLoss::AutomaticReset);
                assert!(expected.remove(&key.id));
                let crate::model::ItemKind::Tab { url: original, .. } = &local.items[&key.id].kind else { panic!() };
                assert_eq!(url.as_ref(), Some(original));
                if key.id == lost { assert_eq!(title, "Latest"); }
            }
        }
        assert!(expected.is_empty());
    }
    Ok(())
}

#[test]
fn lost_moves_survive_reset_interruption_only_for_automatic_matching() -> Result<()> {
    reset_moved_tabs(false, 2, true)?;
    reset_moved_tabs(true, 2, false)
}

#[test]
#[ignore]
fn lost_move_notice_cost() -> Result<()> {
    for _ in 0..5 {
        for count in [1, 500] { reset_moved_tabs(false, count, false)?; }
    }
    Ok(())
}

fn reset_unsent_tabs(count: usize) -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let store = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap().0;
    let db = Connection::open(file.path())?;
    install(&db, &pins)?;
    let mut before = Workspace::default();
    before.register_profile_bindings(vec!["Default".into()], false).unwrap();
    before.create_space("w", "Home", "home").unwrap();
    let tab = |ws: &mut Workspace, url: &str| {
        ws.create_tab("w", url).unwrap();
        ws.selected("w").unwrap().to_owned()
    };
    let restored = tab(&mut before, "https://restored.test/");
    before.archive_item(&restored).unwrap();
    let mut local = before.clone();
    local.restore_item("w", &restored).unwrap();
    local.rename_tab(&restored, "Restored").unwrap();
    let fresh = tab(&mut local, "https://fresh.test/");
    let nested = tab(&mut local, "https://nested.test/");
    local.create_folder("new", "New", "home:pinned", 0, &[]).unwrap();
    local.move_item(&nested, "new", 0, false).unwrap();
    let left = tab(&mut local, "https://left.test/");
    let right = tab(&mut local, "https://right.test/");
    local.make_split(&right, &left, crate::model::SplitSide::Right).unwrap();
    let mut expected = BTreeSet::from([restored.clone(), fresh, nested, left, right]);
    for i in expected.len()..count {
        expected.insert(tab(&mut local, &format!("https://new.test/{i}")));
    }
    let archived = tab(&mut local, "https://archived.test/");
    local.archive_item(&archived).unwrap();
    for url in ["", "about:blank", "chrome://newtab/"] { tab(&mut local, url); }
    let tx = db.unchecked_transaction()?;
    capture(&tx, &before, &local, None, None)?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    let mut mac = Replica::open(&db, pins.as_ref())?;
    mac.save_pending()?;
    let edits = mac.pending();
    mac.image.recovery = Recovery::Matching { floor: 1, edits, confirmed: false };
    let dot = merge::Dot { epoch: 1, device: [1; 32], incarnation: [2; 16], seq: 1 };
    let blank = Key::v1("item", local.selected("w").unwrap());
    mac.image.state.merge_verified(dot, &[], Clock { millis: 1, counter: 0, device: dot.device },
        vec![Operation { key: blank, verb: Verb::Delete, body: None }])?;
    let start = std::time::Instant::now();
    mac.persist(Change::Reset)?;
    let elapsed = start.elapsed();
    let start = std::time::Instant::now();
    let (_, notices) = store.replica_notices()?;
    eprintln!("{count} tabs reset and saved in {elapsed:?}, read in {:?}", start.elapsed());
    assert_eq!(notices.len(), count + 1);
    assert!(notices.contains(&Notice::Matched { discarded: edits }));
    let after = Replica::open(&db, pins.as_ref())?.local_workspace()?;
    assert!(!after.items.values().any(|item| after.is_archived(&item.id)
        && matches!(&item.kind, crate::model::ItemKind::Tab { url, .. } if url == crate::edit::NEW_TAB_PAGE)));
    for notice in notices {
        if let Notice::RestoreDiscarded { key, title, url, reason } = notice {
            assert_eq!(reason, RestoreLoss::AutomaticReset);
            assert!(expected.remove(&key.id));
            assert!(!after.items.contains_key(&key.id));
            let crate::model::ItemKind::Tab { url: original, .. } = &local.items[&key.id].kind else { panic!() };
            assert_eq!(url.as_ref(), Some(original));
            assert_eq!(title, if key.id == restored { "Restored" } else { original });
        }
    }
    assert!(expected.is_empty());
    Ok(())
}

#[test]
fn automatic_reset_reports_unsent_restores_and_new_tabs() -> Result<()> {
    reset_unsent_tabs(5)
}

#[test]
#[ignore]
fn unsent_tab_notice_cost() -> Result<()> {
    for _ in 0..5 { reset_unsent_tabs(500)?; }
    Ok(())
}

#[test]
fn thirty_days_away_purges_deleted_and_repair_archived_tabs_after_collection() -> Result<()> {
    collected_tab_history(false, false)
}

#[test]
fn matching_other_macs_purges_deleted_and_repair_archived_tabs_after_collection() -> Result<()> {
    collected_tab_history(true, false)
}

#[test]
fn replacing_an_old_copy_replays_the_collected_tab_purge_after_interruption() -> Result<()> {
    collected_tab_history(false, true)
}

fn collected_tab_history(review: bool, replace: bool) -> Result<()> {
    let (db, pins) = setup()?;
    db.execute_batch("CREATE TABLE records(kind TEXT,id TEXT,body TEXT,PRIMARY KEY(kind,id));
        CREATE TABLE journal(kind TEXT,id TEXT,body TEXT);")?;
    db.execute_batch(crate::sync::store::SCHEMA)?;
    let mut mac = Replica::open(&db, &pins)?;
    confirmed(&mut mac)?;
    let mut local = Workspace::default();
    local.register_profile_bindings(vec!["Default".into()], false).unwrap();
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://gone.test/").unwrap();
    let gone = local.selected("w").unwrap().to_owned();
    local.create_tab("w", "https://moved.test/").unwrap();
    let moved = local.selected("w").unwrap().to_owned();
    local.create_tab("w", "https://restored.test/").unwrap();
    let restored = local.selected("w").unwrap().to_owned();
    local.archive_item(&restored).unwrap();
    local.history_purges.clear();
    local.create_tab("w", "https://late.test/").unwrap();
    let late = local.selected("w").unwrap().to_owned();
    let mut ops = Vec::new();
    for (key, body) in records::project(&local)? {
        ops.extend(records::expand(&Operation { key, verb: Verb::Create, body: Some(body) }, None)?);
    }
    local.create_tab("w", "https://local.test/").unwrap();
    local.create_tab("w", "https://private.test/").unwrap();
    let private = Key::v1("item", local.selected("w").unwrap());
    db.execute("INSERT INTO sync_local_key VALUES ('item',?1)", [&private.id])?;
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    let old = mac.image.state.clone();
    let dot = merge::Dot { epoch: 1, device: [3; 32], incarnation: [4; 16], seq: 1 };
    mac.image.state.merge_verified(dot, &[], Clock { millis: 1, counter: 0, device: dot.device }, ops)?;
    mac.persist(Change::Receive {
        rotated: false, state: &old, map: &mac.image.map.clone(), released: BTreeSet::new(),
        local_deletions: BTreeMap::new(), foreign: BTreeSet::new(), removed: 0,
    })?;
    let mut edited = mac.local_workspace()?;
    let before = edited.clone();
    edited.restore_item("w", &restored).unwrap();
    edited.move_item(&moved, "home:pinned", 0, false).unwrap();
    mac.queue_workspace(&before, &edited)?;
    let tx = db.unchecked_transaction()?;
    crate::storage::write_ops(&tx, &edited.to_ops(), false)?;
    tx.commit()?;
    let (pin, head) = successor()?;
    if replace {
        db.execute_batch("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            BEGIN SELECT RAISE(ABORT, 'interrupted'); END")?;
        let keys = ItemKeys::new(&READ, [42; 16], 1);
        let pages = receive::Pages { head: 2, ..Default::default() };
        assert!(mac.install_current(&keys, 2, pin, vec![], pages, head, sample(1), None,
            Some(reset::ResetOrigin::Replacement(pins.read()?))).is_err());
        let before = mac.local_workspace()?;
        assert!(before.items.contains_key(&gone) && before.history_purges.is_empty());
        db.execute_batch("DROP TRIGGER interrupt")?;
        assert_eq!(mac.save().unwrap_err().0, "Reopen interrupted sync writer");
        edited.rename_tab(&late, "Edited after staging").unwrap();
        let tx = db.unchecked_transaction()?;
        capture(&tx, &before, &edited, None, None)?;
        crate::storage::write_ops(&tx, &edited.to_ops(), false)?;
        tx.commit()?;
    } else {
        let relay = pages(2, head);
        if review {
            assert!(poll(&mut mac, &relay, 1).is_err());
            mac.decide(mac.review().unwrap(), true)?;
        }
        assert_eq!(poll(&mut mac, &relay, if review { 1 } else { 30 })?, Progress::Current);
    }
    let saved = Replica::open(&db, &pins)?.local_workspace()?;
    assert!(saved.items.contains_key(&private.id));
    assert!(crate::sync::store::local_keys(&db)?.contains(&private));
    assert!(!saved.items.contains_key(&gone));
    assert_eq!(saved.items.contains_key(&late), replace);
    assert!(saved.is_archived(&private.id));
    if replace { assert!(saved.is_archived(&late)); }
    let expected = BTreeSet::from([&gone, &late, &private.id]);
    assert_eq!(saved.history_purges.values().map(|(_, id, _)| id).collect::<BTreeSet<_>>(), expected);
    assert_eq!(saved.history_purges.len(), expected.len());
    assert_eq!(Replica::open(&db, &pins)?.local_workspace()?.history_purges, saved.history_purges);
    Ok(())
}

fn thirty_days_away(packed_restore: bool) -> Result<()> {
    let file = tempfile::NamedTempFile::new().unwrap();
    let pins = std::sync::Arc::new(Pins::default());
    let store = crate::storage::Store::open_pinned(file.path(), None, pins.clone()).unwrap().0;
    let db = Connection::open(file.path())?;
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, pins.as_ref())?;
    confirmed(&mut mac)?;
    let mut local = Workspace::default();
    local.register_profile_bindings(vec!["Default".into()], false).unwrap();
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://moved.test/").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    let mut before = local.clone();
    let tx = db.unchecked_transaction()?;
    if packed_restore {
        local.archive_item(&id).unwrap();
        capture(&tx, &before, &local, None, None)?;
        before = local.clone();
        local.restore_item("w", &id).unwrap();
    } else {
        local.move_item(&id, "home:pinned", 0, false).unwrap();
    }
    capture(&tx, &before, &local, None, None)?;
    crate::storage::write_ops(&tx, &local.to_ops(), false)?;
    tx.commit()?;
    if packed_restore {
        let mut mac = Replica::open(&db, pins.as_ref())?;
        mac.save_pending()?;
        for intent in &mut mac.image.queue { intent.action = Action::Edit; }
        let undo = mac.image.queue.pop_back().unwrap();
        assert!(mac.image.queue[0].combine(&undo));
        mac.image.queue[0].id = crypto::random()?;
        mac.save()?;
    }
    let relay = pages(2, successor()?.1);
    for day in [30, 31] {
        let mut mac = Replica::open(&db, pins.as_ref())?;
        assert_eq!(poll(&mut mac, &relay, day)?, Progress::Current);
        assert!(!mac.local_workspace()?.items.contains_key(&id));
        assert!(matches!(store.replica_notices()?.1.as_slice(), [
            Notice::Matched { discarded },
            Notice::RestoreDiscarded { key, url: Some(url), reason: RestoreLoss::AutomaticReset, .. }
        ] if *discarded == 1 + usize::from(packed_restore) && key.id == id && url == "https://moved.test/"));
    }
    Ok(())
}

#[test]
fn thirty_days_away_reports_a_move_even_after_collection() -> Result<()> { thirty_days_away(false) }

#[test]
fn thirty_days_away_reports_a_restore_packed_with_its_archive() -> Result<()> { thirty_days_away(true) }

#[test]
fn only_the_winning_local_expiry_is_attributed_to_this_mac() -> Result<()> {
    let (db, pins) = setup()?;
    let mut mac = Replica::open(&db, &pins)?;
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://expired.test/").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    let key = Key::v1("item", &id);
    ws.archive_item(&id).unwrap();
    let first = merge::Dot { epoch: 1, device: [1; 32], incarnation: [2; 16], seq: 1 };
    let clock = Clock { millis: 1, counter: 0, device: first.device };
    let create = Operation { key: key.clone(), verb: Verb::Create, body: Some(records::project(&ws)?[&key].clone()) };
    mac.image.state.merge_verified(first, &[], clock, records::expand(&create, None)?)?;
    let old = mac.image.state.clone();
    let archived = ws.clone();
    ws.restore_item("w", &id).unwrap();
    mac.queue_workspace(&archived, &ws)?;
    mac.image.queue_clear(&[id], &ws)?;
    let mut sent = mac.image.queue.pop_back().unwrap();
    sent.action = Action::Expire(1);
    let dot = merge::Dot { seq: 2, ..first };
    mac.image.state.merge_verified(dot, &[first], Clock { millis: 2, ..clock }, records::expand(&sent.ops[0], create.body.as_deref())?)?;
    for (receipt, expected) in [(first, RestoreLoss::RemoteDeletion), (dot, RestoreLoss::LocalExpiry)] {
        let local = mac.image.committed_deletions(&sent, Some(receipt));
        mac.image.notify_deleted_tabs(&old, &db, &local)?;
        assert!(matches!(mac.image.notices.pop(), Some(Notice::RestoreDiscarded { reason, url: Some(url), .. })
            if reason == expected && url == "https://expired.test/"));
    }
    Ok(())
}

#[path = "reset_test/reimport.rs"]
mod reimport;
