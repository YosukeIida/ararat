use super::*;
use ararat_core::model::{ArchiveAfter, Item, Profile};
use std::collections::{BTreeMap, HashSet};

use crate::sync_support::local_state::Names;
struct Peer {
    db: Connection,
    pins: MemoryPins,
}
impl Peer {
    fn new(key: Digest) -> Self {
        let p = Peer {
            db: Connection::open_in_memory().unwrap(),
            pins: MemoryPins::default(),
        };
        start(&p.db, &p.pins, key);
        p
    }
    fn sync(
        &self,
        relay: &dyn Transport,
        key: Digest,
        at: u64,
        ws: &Workspace,
    ) -> Result<Workspace, StoreError> {
        let mut r = Replica::open(&self.db, &self.pins)?;
        r.sync(&archive_client(relay, key), &CONTENT, &CONTENT, at, 128, ws)?;
        r.workspace(ws)
    }
    fn hold_edit(&self) {
        Replica::open(&self.db, &self.pins)
            .unwrap()
            .queue(
                vec![edit("held")],
                (0..2048)
                    .map(|i| Key::v1("future", &i.to_string()))
                    .collect(),
            )
            .unwrap();
    }
    fn edit(&self, a: &Workspace, b: &Workspace) {
        Replica::open(&self.db, &self.pins)
            .unwrap()
            .queue_workspace(a, b)
            .unwrap();
    }
}
fn seed() -> Workspace {
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), PROFILE);
    ws.profile_names.insert(
        "Default".into(),
        ProfileName {
            name: "Home".into(),
            user_renamed: true,
        },
    );
    ws
}
fn seen(ws: &Workspace, id: &str) -> Option<(Option<String>, Option<String>, String, bool)> {
    let i: &Item = ws.items.get(id)?;
    Some((
        i.title.clone(),
        i.membership.parent.clone(),
        i.membership.order.clone(),
        ws.is_archived(id),
    ))
}
struct Rng(u64);
impl Rng {
    fn n(&mut self, m: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % m
    }
}

fn act(ws: &mut Workspace, rng: &mut Rng, tag: usize) -> (String, Vec<ararat_core::model::Op>) {
    let mut ids: Vec<_> = ws
        .items
        .iter()
        .filter(|(_, i)| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
        .map(|(k, _)| k.clone())
        .collect();
    ids.sort();
    if ids.len() < 3 {
        let ops = ws.create_tab("w", &format!("https://t{tag}.test")).unwrap();
        return ("create".into(), ops);
    }
    let id = ids[rng.n(ids.len())].clone();
    let short = &id[..4];
    let today = ws.spaces[0].today.clone();
    match rng.n(6) {
        0 | 1 if !ws.is_archived(&id) => {
            (format!("archive {short}"), ws.archive_item(&id).unwrap())
        }
        0..=2 if ws.is_archived(&id) => (
            format!("restore {short}"),
            ws.restore_item("w", &id).unwrap(),
        ),
        3 => {
            let mut i = ws.items[&id].clone();
            i.title = Some(format!("n{tag}"));
            let op = ararat_core::model::Op::Put(ararat_core::model::Record::Item(i));
            ws.apply(&op);
            (format!("rename {short}"), vec![op])
        }
        4 if !ws.is_archived(&id) => {
            let n = rng.n(3);
            match ws.move_item(&id, &today, n, false) {
                Ok(o) => (format!("move {short} {n}"), o),
                Err(_) => ("noop".into(), vec![]),
            }
        }
        _ => ("noop".into(), vec![]),
    }
}

struct Interleave<'a> {
    relay: &'a LocalState,
    on: &'static str,
    f: RefCell<Box<dyn FnMut() + 'a>>,
}
impl Transport for Interleave<'_> {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with(self.on) {
            (self.f.borrow_mut())();
        }
        self.relay.execute(r)
    }
}

fn fuzz(from: u64, to: u64) {
    let mut cleared = 0;
    for seed_no in from..to {
        let mut rng = Rng(seed_no * 7919 + 17);
        for _ in 0..5 {
            rng.n(2);
        }
        let relay = LocalState::default();
        relay.restarts.set(1);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let pins = Arc::new(Names::default());
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        start(&Connection::open(&path).unwrap(), &pins.0, A);
        drop(store);
        let peer = Peer::new(B);
        let mut first = seed();
        first.create_space("w", "Home", "home").unwrap();
        for i in 0..3 {
            first
                .create_tab("w", &format!("https://s{i}.test"))
                .unwrap();
        }
        peer.edit(&Workspace::default(), &first);
        let bws = RefCell::new(peer.sync(&relay, B, NOW, &first).unwrap());
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        let clock = Cell::new(NOW + 1);
        let plain = |store: &Store, t: &dyn Transport| {
            store.with_replica(|r| {
                let ws = r.local_workspace()?;
                clock.set(clock.get() + 61);
                r.sync(
                    &archive_client(t, A),
                    &CONTENT,
                    &CONTENT,
                    clock.get(),
                    128,
                    &ws,
                )
            })
        };
        plain(&store, &relay).unwrap();
        let log = RefCell::new(vec![]);
        let mut asked: BTreeMap<String, _> = BTreeMap::new();
        for round in 0..6 {
            for k in 0..1 + rng.n(3) {
                let mut ws = store.with_replica(|r| r.local_workspace()).unwrap();
                let (what, ops) = act(&mut ws, &mut rng, round * 10 + k);
                log.borrow_mut().push(format!("A {what}"));
                if !ops.is_empty() {
                    store.write_confirmed(ops).unwrap();
                }
            }
            if rng.n(2) == 0 {
                let ws = store.with_replica(|r| r.local_workspace()).unwrap();
                let ids: HashSet<String> = ws.archive().iter().map(|i| i.id.clone()).collect();
                store
                    .confirm_replica_clear("w".into(), ids.clone())
                    .unwrap();
                for id in ids {
                    asked
                        .entry(id.clone())
                        .or_insert_with(Vec::new)
                        .push(seen(&ws, &id));
                }
                log.borrow_mut().push("A clear".into());
            }
            let brng = RefCell::new(Rng(rng.n(1 << 30) as u64 + 1));
            let budget = Cell::new(rng.n(4));
            let bact = || {
                clock.set(clock.get() + 1);
                let old = peer.sync(&relay, B, clock.get(), &bws.borrow()).unwrap();
                let mut new = old.clone();
                if budget.get() > 0 {
                    budget.set(budget.get() - 1);
                    let (what, _) = act(
                        &mut new,
                        &mut brng.borrow_mut(),
                        100 + round * 10 + budget.get(),
                    );
                    log.borrow_mut().push(format!("  B {what}"));
                    peer.edit(&old, &new);
                    clock.set(clock.get() + 1);
                    new = peer.sync(&relay, B, clock.get(), &new).unwrap();
                }
                *bws.borrow_mut() = new;
            };
            if rng.n(2) == 0 {
                bact();
            }
            let checked = RefCell::new(vec![]);
            struct Watch<'a> {
                relay: &'a LocalState,
                slot: &'a dyn Fn(),
                commit: &'a dyn Fn(bool),
            }
            impl Transport for Watch<'_> {
                fn execute(&self, r: Request) -> Result<Response, StoreError> {
                    let commit = r.url.ends_with("/commit");
                    if r.url.ends_with("/slot") {
                        (self.slot)();
                    }
                    if commit {
                        (self.commit)(true);
                    }
                    let out = self.relay.execute(r);
                    if commit {
                        (self.commit)(false);
                    }
                    out
                }
            }
            let before = RefCell::new(Workspace::default());
            let watch = |pre: bool| {
                clock.set(clock.get() + 1);
                let now = peer.sync(&relay, B, clock.get(), &bws.borrow()).unwrap();
                if pre {
                    *before.borrow_mut() = now.clone();
                } else {
                    for id in before
                        .borrow()
                        .items
                        .keys()
                        .filter(|id| !now.items.contains_key(*id))
                    {
                        checked
                            .borrow_mut()
                            .push((id.clone(), seen(&before.borrow(), id)));
                    }
                }
                *bws.borrow_mut() = now;
            };
            if let Err(e) = plain(
                &store,
                &Watch {
                    relay: &relay,
                    slot: &bact,
                    commit: &watch,
                },
            ) {
                panic!("seed {seed_no}: {e:?} {:#?}", log.borrow());
            }
            for (id, shared) in checked.into_inner() {
                cleared += 1;
                let ok = asked.get(&id).is_some_and(|v| v.contains(&shared));
                assert!(
                    ok,
                    "seed {seed_no}: {id} deleted as {shared:?}, confirmed {:?}\n{:#?}",
                    asked.get(&id),
                    log.borrow()
                );
            }
        }
    }
    assert!(cleared > 0);
}
#[test]
fn fuzz_00() {
    fuzz(1, 17)
}
#[test]
fn fuzz_01() {
    fuzz(17, 33)
}
#[test]
fn fuzz_02() {
    fuzz(33, 49)
}
#[test]
fn fuzz_03() {
    fuzz(49, 65)
}
#[test]
fn fuzz_04() {
    fuzz(65, 81)
}
#[test]
fn fuzz_05() {
    fuzz(81, 97)
}
#[test]
fn fuzz_06() {
    fuzz(97, 113)
}
#[test]
fn fuzz_07() {
    fuzz(113, 129)
}
#[test]
fn fuzz_08() {
    fuzz(129, 145)
}
#[test]
fn fuzz_09() {
    fuzz(145, 161)
}

enum Origin {
    Own,
    Other,
    OwnWithHeldEdit,
}

fn clear_case(
    origin: Origin,
    prepare: &dyn Fn(&mut Workspace, &str),
    meddle: Option<&dyn Fn(&mut Workspace, &str)>,
) -> bool {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (a, b) = (Peer::new(A), Peer::new(B));
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://x.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://y.test").unwrap();
    let (maker, key) = if matches!(origin, Origin::Other) {
        (&b, B)
    } else {
        (&a, A)
    };
    maker.edit(&Workspace::default(), &ws);
    maker.sync(&relay, key, NOW, &ws).unwrap();
    let mut aw = a.sync(&relay, A, NOW + 1, &seed()).unwrap();
    let bw = RefCell::new(b.sync(&relay, B, NOW + 1, &seed()).unwrap());
    if matches!(origin, Origin::OwnWithHeldEdit) {
        aw = ws;
        a.hold_edit();
        a.sync(&relay, A, NOW + 2, &aw).unwrap();
    } else {
        aw.create_tab("w", "https://z.test").unwrap();
    }
    let base = aw.clone();
    prepare(&mut aw, &id);
    aw.archive_item(&id).unwrap();
    a.edit(&base, &aw);
    Replica::open(&a.db, &a.pins)
        .unwrap()
        .clear_archive(std::slice::from_ref(&id))
        .unwrap();
    let slots = Cell::new(0);
    let hook = Interleave {
        relay: &relay,
        on: "/slot",
        f: RefCell::new(Box::new(|| {
            slots.set(slots.get() + 1);
            if slots.get() == 2
                && let Some(m) = meddle
            {
                let old = b.sync(&relay, B, NOW + 70, &bw.borrow()).unwrap();
                assert!(old.is_archived(&id));
                let mut new = old.clone();
                m(&mut new, &id);
                b.edit(&old, &new);
                b.sync(&relay, B, NOW + 71, &new).unwrap();
            }
        })),
    };
    let after = a.sync(&hook, A, NOW + 80, &aw).unwrap();
    assert!(slots.get() >= 2);
    after.items.contains_key(&id)
}
const NONE: fn(&mut Workspace, &str) = |_, _| {};
const RENAME: fn(&mut Workspace, &str) =
    |w, id| w.items.get_mut(id).unwrap().title = Some("New".into());
const RESTORE: fn(&mut Workspace, &str) = |w, id| {
    w.restore_item("w", id).unwrap();
};
const AGAIN: fn(&mut Workspace, &str) = |w, id| {
    w.restore_item("w", id).unwrap();
    w.archive_item(id).unwrap();
};
const MOVE: fn(&mut Workspace, &str) = |w, id| {
    let t = w.spaces[0].today.clone();
    w.move_item(id, &t, 0, false).unwrap();
};
#[test]
fn k1_own_tab() {
    assert!(!clear_case(Origin::Own, &NONE, None));
}
#[test]
fn k2_other_mac_tab() {
    assert!(!clear_case(Origin::Other, &NONE, None));
}
#[test]
fn k3_moved_here_first() {
    assert!(!clear_case(Origin::Other, &MOVE, None));
}
#[test]
fn k4_remote_rename() {
    assert!(clear_case(Origin::Own, &NONE, Some(&RENAME)));
}
#[test]
fn k5_remote_restore() {
    assert!(clear_case(Origin::Own, &NONE, Some(&RESTORE)));
}
#[test]
fn k6_remote_rearchive() {
    assert!(clear_case(Origin::Own, &NONE, Some(&AGAIN)));
}
#[test]
fn k7_move_then_remote_restore() {
    assert!(clear_case(Origin::Other, &MOVE, Some(&RESTORE)));
}

#[test]
fn held_clear() {
    assert!(!clear_case(Origin::OwnWithHeldEdit, &NONE, None));
}
#[test]
fn held_clear_after_remote_change() {
    for change in [RENAME, RESTORE, AGAIN] {
        assert!(clear_case(Origin::OwnWithHeldEdit, &NONE, Some(&change)));
    }
}

fn timer_state(m: &Workspace, r: &Replica<'_>, id: &str, now: u64) -> (bool, Option<u64>) {
    (
        m.is_archived(id),
        r.archive_retention(m, now)
            .unwrap()
            .deadlines
            .get(id)
            .copied(),
    )
}
#[test]
fn t1_old_activity_then_tick() {
    for policy in [false, true] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let a = Peer::new(A);
        let mut ws = seed();
        ws.create_space("w", "Home", "home").unwrap();
        ws.create_tab("w", "https://old.test").unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        ws.create_tab("w", "https://sel.test").unwrap();
        let days = if policy { 2 } else { 200 };
        ws.set_archive_after(Profile::Default, ArchiveAfter::Days30);
        ws.last_selected
            .insert(id.clone(), (NOW - days * 86400) * 1000);
        a.edit(&Workspace::default(), &ws);
        a.sync(&relay, A, NOW, &ws).unwrap();
        let mut r = Replica::open(&a.db, &a.pins).unwrap();
        assert_eq!(timer_state(&ws, &r, &id, NOW * 1000), (false, None));
        let before = ws.clone();
        if policy {
            ws.set_archive_after(Profile::Default, ArchiveAfter::Hours12);
        }
        ws.auto_archive(NOW * 1000).unwrap();
        r.queue_workspace(&before, &ws).unwrap();
        r.sync(
            &archive_client(&relay, A),
            &CONTENT,
            &CONTENT,
            NOW + 60,
            128,
            &ws,
        )
        .unwrap();
        let (archived, deadline) = timer_state(&ws, &r, &id, NOW * 1000);
        assert_eq!(
            (archived, deadline),
            (true, Some((NOW + 60 + 365 * 86400) * 1000))
        );
    }
}
#[test]
fn t2_long_absence_sync_before_or_after_the_tick() {
    for tick_first in [false, true] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let a = Peer::new(A);
        let mut ws = seed();
        ws.create_space("w", "Home", "home").unwrap();
        a.edit(&Workspace::default(), &ws);
        let old = ws.clone();
        ws.create_tab("w", "https://old.test").unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        a.edit(&old, &ws);
        let old = ws.clone();
        ws.windows.clear();
        ws.stamp_selection(&id, NOW * 1000);
        a.edit(&old, &ws);
        a.sync(&relay, A, NOW, &ws).unwrap();
        let late = NOW + 400 * 86400;
        relay.relay_time.set(late);
        if tick_first {
            let b = ws.clone();
            ws.auto_archive(late * 1000).unwrap();
            a.edit(&b, &ws);
        }
        if !tick_first {
            let after = a.sync(&relay, A, late, &ws).unwrap();
            assert!(after.items.contains_key(&id));
            let r = Replica::open(&a.db, &a.pins).unwrap();
            let n = r.archive_retention(&ws, late * 1000).unwrap();
            assert_eq!((n.within_week, n.overdue), (0, 0));
            assert!(!n.deadlines.contains_key(&id));
            let before = ws.clone();
            ws.auto_archive(late * 1000).unwrap();
            a.edit(&before, &ws);
        }
        let due = late + 365 * 86400;
        for (i, policy) in [
            ArchiveAfter::Days30,
            ArchiveAfter::Hours12,
            ArchiveAfter::Days30,
        ]
        .into_iter()
        .enumerate()
        {
            let before = ws.clone();
            ws.set_archive_after(Profile::Default, policy);
            a.edit(&before, &ws);
            let after = a.sync(&relay, A, late + i as u64 * 60, &ws).unwrap();
            assert!(after.is_archived(&id));
            let r = Replica::open(&a.db, &a.pins).unwrap();
            assert_eq!(
                timer_state(&ws, &r, &id, late * 1000),
                (true, Some(due * 1000))
            );
            assert_eq!(r.archive_retention(&ws, due * 1000 - 1).unwrap().overdue, 0);
            assert_eq!(r.archive_retention(&ws, due * 1000).unwrap().overdue, 1);
        }
        relay.relay_time.set(due);
        assert!(!a.sync(&relay, A, due, &ws).unwrap().items.contains_key(&id));
    }
}
#[test]
fn t5_twelve_hour_timer_starts_at_the_tick() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://old.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.set_archive_after(Profile::Default, ArchiveAfter::Hours12);
    a.edit(&Workspace::default(), &ws);
    let old = ws.clone();
    ws.windows.clear();
    ws.stamp_selection(&id, NOW * 1000);
    a.edit(&old, &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let late = NOW + 13 * 3600;
    for tick in [false, true] {
        if tick {
            let old = ws.clone();
            ws.auto_archive(late * 1000).unwrap();
            a.edit(&old, &ws);
            a.sync(&relay, A, late, &ws).unwrap();
        }
        let r = Replica::open(&a.db, &a.pins).unwrap();
        assert_eq!(
            timer_state(&ws, &r, &id, late * 1000),
            (tick, tick.then_some((late + 365 * 86400) * 1000))
        );
    }
}
#[test]
fn t6_arc_import() {
    let json = include_str!("../fixtures/arc-sidebar-synthetic.json");
    let (mut ws, _) = ararat_core::import::arc_sidebar(json, None, None, None, None, None).unwrap();
    let tab = |i: &Item| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. });
    let tabs: Vec<_> = ws
        .items
        .values()
        .filter(|i| tab(i))
        .map(|i| i.id.clone())
        .collect();
    ws.windows.clear();
    for id in tabs.iter().take(2) {
        let m = &mut ws.items.get_mut(id).unwrap().membership;
        m.parent = Some("today-work".into());
        m.previous_parent = None;
    }
    ws.repair_tree();
    for id in &tabs {
        ws.last_selected
            .insert(id.clone(), (NOW - 90 * 86400) * 1000);
    }
    let archived = |w: &Workspace| tabs.iter().filter(|id| w.is_archived(id)).count();
    let before = archived(&ws);
    ws.auto_archive(NOW * 1000).unwrap();
    assert_eq!((before, archived(&ws)), (0, 2));
}
#[test]
fn t3_received_before_the_other_mac_archives() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (a, b) = (Peer::new(A), Peer::new(B));
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://old.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://sel.test").unwrap();
    ws.last_selected
        .insert(id.clone(), (NOW - 90 * 86400) * 1000);
    a.edit(&Workspace::default(), &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let mut bw = b.sync(&relay, B, NOW + 1, &seed()).unwrap();
    let old = bw.clone();
    bw.auto_archive(NOW * 1000).unwrap();
    b.edit(&old, &bw);
    b.sync(&relay, B, NOW + 2, &bw).unwrap();
    let aw = a.sync(&relay, A, NOW + 3, &ws).unwrap();
    assert!(aw.is_archived(&id));
}
#[test]
fn t4_old_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let pins = Arc::new(Names::default());
    let (store, mut ws) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://old.test").unwrap());
    let id = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://sel.test").unwrap());
    ops.push(ararat_core::model::Op::Put(
        ararat_core::model::Record::LastSelected {
            item: id.clone(),
            at: (NOW - 90 * 86400) * 1000,
        },
    ));
    store.write_confirmed(ops).unwrap();
    drop(store);
    let db = Connection::open(&path).unwrap();
    db.execute(
        "INSERT INTO sync_configuration(only_row,scope,clock) VALUES(1,'{}','{}')",
        [],
    )
    .unwrap();
    db.execute_batch("PRAGMA user_version=11").unwrap();
    drop(db);
    let (store, mut ws) = Store::open_pinned(&path, None, pins).unwrap();
    assert!(!store.replica_active());
    ws.auto_archive(NOW * 1000).unwrap();
    assert!(ws.is_archived(&id));
}

#[test]
fn e1_boundary() {
    for (tabs, extra) in [(1, 0), (1, 1), (128, 0), (128, 1)] {
        let relay = PacedRelay::default();
        let (db, pins) = (Connection::open_in_memory().unwrap(), MemoryPins::default());
        let (ws, due) = expired_tabs(&relay, &db, &pins, tabs);
        let c = archive_client(&relay, A);
        let reset = (due / 86400 + 1) * 86400;
        let commits = relay.commits.get();
        relay.used.set(
            50_000 - ((reset - due).div_ceil(300) * 4 + 9) - 5000 - (6 + 2 * tabs as u64) + extra,
        );
        let mut mac = Replica::open(&db, &pins).unwrap();
        mac.schedule(due, false).unwrap();
        mac.sync(&c, &CONTENT, &CONTENT, due, 128, &ws).unwrap();
        assert_eq!(
            mac.archive_removals().unwrap(),
            if extra == 0 { tabs } else { 0 }
        );
        assert_eq!(relay.commits.get() - commits, u32::from(extra == 0));
    }
}
#[test]
fn e2_batches_stop_at_the_reserve_and_resume_next_day() {
    for scheduled in [true, false] {
        let relay = PacedRelay::default();
        let (db, pins) = (Connection::open_in_memory().unwrap(), MemoryPins::default());
        let (ws, due) = expired_tabs(&relay, &db, &pins, 120);
        let c = archive_client(&relay, A);
        let reset = (due / 86400 + 1) * 86400;
        relay.used.set(48_000);
        let mut mac = Replica::open(&db, &pins).unwrap();
        if scheduled {
            mac.schedule(due, false).unwrap();
        }
        let mut t = due;
        let mut first = None;
        while t < reset + 7200 {
            relay.inner.relay_time.set(t);
            relay.used.set(if t < reset { 48_000 } else { 0 });
            mac.sync(&c, &CONTENT, &CONTENT, t, 128, &ws).unwrap();
            assert_eq!(mac.send_status().unwrap().limit, None);
            if first.is_none() && mac.archive_removals().unwrap() > 0 {
                first = Some(t - reset);
            }
            t += 300;
        }
        assert!(first.is_some());
        assert_eq!(mac.archive_removals().unwrap(), 120);
    }
}

#[test]
fn expiry_of_128_long_tabs_fits_one_commit() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    let mut ids = vec![];
    for i in 0..128 {
        ws.create_tab("w", &format!("https://long.test/{i}/{}", "x".repeat(8192)))
            .unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        ws.items.get_mut(&id).unwrap().title = Some("T".repeat(4096));
        ids.push(id);
    }
    a.edit(&Workspace::default(), &ws);
    let before = ws.clone();
    for id in &ids {
        ws.archive_item(id).unwrap();
    }
    a.edit(&before, &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let commits = relay.commits.borrow().len();
    let due = NOW + 365 * 86400;
    relay.relay_time.set(due);
    let after = a.sync(&relay, A, due, &ws).unwrap();
    assert!(ids.iter().all(|id| !after.items.contains_key(id)));
    assert_eq!(relay.commits.borrow().len() - commits, 1);
    assert_eq!(
        Replica::open(&a.db, &a.pins)
            .unwrap()
            .archive_removals()
            .unwrap(),
        128
    );
}

const WORK: ararat_core::model::ProfileId = ararat_core::model::ProfileId([5; 16]);

fn folder_workspace() -> (LocalState, Peer, Workspace, String) {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    ws.profile_bindings.insert("Work".into(), WORK);
    ws.profile_names.insert(
        "Work".into(),
        ProfileName {
            name: "Work".into(),
            user_renamed: true,
        },
    );
    for op in ws
        .create_space_in_profile_ops("Work", "work", "Work")
        .unwrap()
    {
        ws.apply(&op);
    }
    ws.create_tab("w", "https://tab.test").unwrap();
    let id = ws.selected("w").unwrap().to_owned();
    ws.create_folder(
        "folder",
        "Folder",
        "home:pinned",
        0,
        std::slice::from_ref(&id),
    )
    .unwrap();
    (relay, a, ws, id)
}
enum FollowUp {
    None,
    Tab,
    Folder,
    Move,
    Clear,
}

fn held_expiry(action: FollowUp) {
    let (relay, a, mut ws, id) = folder_workspace();
    let mut old = Vec::new();
    for name in ["first", "second"] {
        ws.create_tab("w", &format!("https://{name}.test")).unwrap();
        old.push(ws.selected("w").unwrap().to_owned());
    }
    ws.create_tab("w", "https://selected.test").unwrap();
    a.edit(&Workspace::default(), &ws);
    let before = ws.clone();
    for tab in &old {
        ws.archive_item(tab).unwrap();
    }
    if matches!(action, FollowUp::Clear) {
        ws.archive_item(&id).unwrap();
    }
    a.edit(&before, &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let before = ws.clone();
    let folder = ws.items.get_mut("folder").unwrap();
    folder.profile_id = Some(WORK);
    folder.membership.parent = Some("work:pinned".into());
    folder.title = Some("y".repeat(LOG_LIMIT / 2));
    let tab = ws.items.get_mut(&id).unwrap();
    tab.profile_id = Some(WORK);
    tab.title = Some("x".repeat(LOG_LIMIT / 2));
    a.edit(&before, &ws);
    a.sync(&relay, A, NOW + 60, &ws).unwrap();
    let before = ws.clone();
    match action {
        FollowUp::None => {}
        FollowUp::Tab => {
            let mut t = ws.items[&id].clone();
            t.id = "added".into();
            t.title = Some("Added".into());
            t.membership.order = "Z".into();
            ws.apply(&ararat_core::model::Op::Put(
                ararat_core::model::Record::Item(t),
            ));
        }
        FollowUp::Move => {
            let id = ws.selected("w").unwrap().to_owned();
            let t = ws.items.get_mut(&id).unwrap();
            t.profile_id = Some(WORK);
            t.membership.parent = Some("folder".into());
        }
        FollowUp::Folder => {
            ws.create_folder("sub", "Sub", "folder", 0, &[]).unwrap();
        }
        FollowUp::Clear => {
            Replica::open(&a.db, &a.pins)
                .unwrap()
                .clear_archive(std::slice::from_ref(&id))
                .unwrap();
        }
    }
    if matches!(action, FollowUp::Tab | FollowUp::Folder | FollowUp::Move) {
        a.edit(&before, &ws);
    }
    a.sync(&relay, A, NOW + 120, &ws).unwrap();
    assert_eq!(
        Replica::open(&a.db, &a.pins)
            .unwrap()
            .send_status()
            .unwrap()
            .limit,
        Some(Limit::Oversized)
    );
    let due = NOW + 366 * 86400;
    relay.relay_time.set(due);
    let after = a.sync(&relay, A, due, &ws).unwrap();
    assert!(old.iter().all(|key| !after.items.contains_key(key)));
}
#[test]
fn held_expiry_none() {
    held_expiry(FollowUp::None);
}
#[test]
fn held_expiry_tab() {
    held_expiry(FollowUp::Tab);
}
#[test]
fn held_expiry_folder() {
    held_expiry(FollowUp::Folder);
}
#[test]
fn held_expiry_move() {
    held_expiry(FollowUp::Move);
}
#[test]
fn held_expiry_clear() {
    held_expiry(FollowUp::Clear);
}

#[test]
fn expiry_unblocks_a_folder_changing_profiles() {
    for departing in [false, true] {
        let (relay, a, mut ws, id) = folder_workspace();
        let work = WORK;
        a.edit(&Workspace::default(), &ws);
        let before = ws.clone();
        ws.archive_item(&id).unwrap();
        a.edit(&before, &ws);
        a.sync(&relay, A, NOW, &ws).unwrap();
        let before = ws.clone();
        let folder = ws.items.get_mut("folder").unwrap();
        folder.profile_id = Some(work);
        folder.membership.parent = Some("work:pinned".into());
        let tab = ws.items.get_mut(&id).unwrap();
        tab.profile_id = Some(work);
        tab.archive.as_mut().unwrap().source_today = Some("work:today".into());
        tab.archive.as_mut().unwrap().profile = Profile::from_directory("Work");
        if departing {
            tab.membership.parent = Some("work:pinned".into());
            tab.title = Some("x".repeat(LOG_LIMIT));
        } else {
            tab.title = Some("x".repeat(LOG_LIMIT / 2));
            ws.items.get_mut("folder").unwrap().title = Some("y".repeat(LOG_LIMIT / 2));
        }
        a.edit(&before, &ws);
        let held = a.sync(&relay, A, NOW + 60, &ws).unwrap();
        assert_eq!(held.items["folder"].profile_id, Some(PROFILE));
        assert!(held.is_archived(&id));
        assert_eq!(
            Replica::open(&a.db, &a.pins)
                .unwrap()
                .send_status()
                .unwrap()
                .limit,
            Some(Limit::Oversized)
        );
        let due = NOW + 365 * 86400;
        relay.relay_time.set(due);
        let after = a.sync(&relay, A, due, &ws).unwrap();
        assert!(!after.items.contains_key(&id), "departing={departing}");
        assert_eq!(after.items["folder"].profile_id, Some(work));
        let r = Replica::open(&a.db, &a.pins).unwrap();
        assert_eq!(r.pending(), 0);
        assert_eq!(r.archive_removals().unwrap(), 1);
    }
}

#[test]
fn expiry_skips_an_unsent_restore_even_if_it_is_oversized() {
    let relay = PacedRelay::default();
    let (db, pins) = (Connection::open_in_memory().unwrap(), MemoryPins::default());
    let (mut ws, due) = expired_tabs(&relay, &db, &pins, 1);
    let mut mac = Replica::open(&db, &pins).unwrap();
    let id = mac
        .archive_retention(&ws, due * 1000)
        .unwrap()
        .deadlines
        .into_keys()
        .next()
        .unwrap();
    let before = ws.clone();
    ws.restore_item("w", &id).unwrap();
    ws.windows.clear();
    ws.items.get_mut(&id).unwrap().title = Some("x".repeat(LOG_LIMIT));
    mac.queue_workspace(&before, &ws).unwrap();
    mac.sync(
        &archive_client(&relay, A),
        &CONTENT,
        &CONTENT,
        due,
        128,
        &ws,
    )
    .unwrap();
    assert_eq!(mac.archive_removals().unwrap(), 0);
    assert_eq!(mac.send_status().unwrap().limit, Some(Limit::Oversized));
}

#[test]
fn expiry_follows_every_range_of_an_order_key_reassignment() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://expired.test").unwrap();
    let expired = ws.selected("w").unwrap().to_owned();
    let ids = ["a", "b"].map(|name| {
        ws.create_tab("w", &format!("https://{name}.test")).unwrap();
        let id = ws.selected("w").unwrap().to_owned();
        ws.items.get_mut(&id).unwrap().membership.order = "M".into();
        id
    });
    a.edit(&Workspace::default(), &ws);
    let before = ws.clone();
    ws.archive_item(&expired).unwrap();
    a.edit(&before, &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let before = ws.clone();
    for (id, order) in ids.iter().zip(["A", "Z"]) {
        let item = ws.items.get_mut(id).unwrap();
        item.membership.order = order.into();
        item.title = Some("x".repeat(LOG_LIMIT / 2));
    }
    a.edit(&before, &ws);
    let commits = relay.commits.borrow().len();
    let due = NOW + 365 * 86400;
    relay.relay_time.set(due);
    let after = a.sync(&relay, A, due, &ws).unwrap();
    assert!(!after.items.contains_key(&expired));
    let batches: Vec<_> = relay.commits.borrow()[commits..]
        .iter()
        .map(|c| commit_fields(c)[2].is_array())
        .collect();
    assert_eq!(batches, [false, false, true]);
}

#[test]
fn held_archive_and_later_rename_share_one_commit() {
    let (relay, a, mut ws, id) = folder_workspace();
    ws.create_tab("w", "https://selected.test").unwrap();
    a.edit(&Workspace::default(), &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&id).unwrap();
    ws.items.get_mut(&id).unwrap().title = Some("x".repeat(LOG_LIMIT));
    a.edit(&before, &ws);
    let commits = relay.commits.borrow().len();
    a.sync(&relay, A, NOW + 60, &ws).unwrap();
    a.sync(&relay, A, NOW + 120, &ws).unwrap();
    assert_eq!(relay.commits.borrow().len(), commits);
    let before = ws.clone();
    ws.rename_tab(&id, "Short").unwrap();
    a.edit(&before, &ws);
    let after = a.sync(&relay, A, NOW + 180, &ws).unwrap();
    assert_eq!(relay.commits.borrow().len(), commits + 1);
    assert_eq!(after.items[&id].title.as_deref(), Some("Short"));
    let mac = Replica::open(&a.db, &a.pins).unwrap();
    assert_eq!(
        mac.archive_retention(&after, NOW + 180).unwrap().deadlines[&id],
        (NOW + 60 + 365 * 86400) * 1000
    );
}

#[test]
fn held_clear_preserves_a_rename_received_before_archive_is_sent() {
    let (relay, a, mut ws, id) = folder_workspace();
    ws.create_tab("w", "https://selected.test").unwrap();
    a.edit(&Workspace::default(), &ws);
    a.sync(&relay, A, NOW, &ws).unwrap();
    let b = Peer::new(B);
    let mut bw = b.sync(&relay, B, NOW + 1, &ws).unwrap();
    a.hold_edit();
    a.sync(&relay, A, NOW + 2, &ws).unwrap();
    let before = ws.clone();
    ws.archive_item(&id).unwrap();
    a.edit(&before, &ws);
    Replica::open(&a.db, &a.pins)
        .unwrap()
        .clear_archive(std::slice::from_ref(&id))
        .unwrap();
    let before = bw.clone();
    bw.rename_tab(&id, "New").unwrap();
    b.edit(&before, &bw);
    b.sync(&relay, B, NOW + 3, &bw).unwrap();
    let after = a.sync(&relay, A, NOW + 4, &ws).unwrap();
    assert_eq!(after.items[&id].title.as_deref(), Some("New"));
}

enum Delay {
    RefusedSlot,
    Split,
    HeldEdit,
    HeldTab,
}

fn delayed_clear(delay: Delay) {
    let relay = PacedRelay::default();
    relay.inner.restarts.set(1);
    let a = Peer::new(A);
    let open = || Replica::open(&a.db, &a.pins).unwrap();
    let sync = |t, ws: &Workspace| {
        relay.inner.relay_time.set(t);
        *a.pins.reading.lock().unwrap() = Some(ararat_core::sync::clock::Reading {
            boot: "boot".into(),
            monotonic_millis: (t - NOW) * 1000,
        });
        a.sync(&relay, A, t, ws).unwrap()
    };
    let mut ws = seed();
    ws.create_space("w", "Home", "home").unwrap();
    let mut ids = vec![];
    let count = if matches!(delay, Delay::Split) {
        1500
    } else {
        1
    };
    for i in 0..count {
        ws.create_tab("w", &format!("https://t{i}.test")).unwrap();
        ids.push(ws.selected("w").unwrap().to_owned());
    }
    let id = ids.last().unwrap();
    ws.create_tab("w", "https://selected.test").unwrap();
    a.edit(&Workspace::default(), &ws);
    sync(NOW, &ws);
    assert_eq!(open().pending(), 0);
    if matches!(delay, Delay::RefusedSlot | Delay::HeldEdit) {
        a.hold_edit();
        sync(NOW + 2, &ws);
    }
    let before = ws.clone();
    for tab in &ids {
        ws.archive_item(tab).unwrap();
    }
    if matches!(delay, Delay::HeldTab) {
        ws.items.get_mut(id).unwrap().title = Some("x".repeat(LOG_LIMIT));
    }
    a.edit(&before, &ws);
    if matches!(delay, Delay::RefusedSlot) {
        relay.throttle.set(true);
    } else {
        open().schedule(NOW + 60, false).unwrap();
        sync(NOW + 61, &ws);
        if matches!(delay, Delay::HeldTab) {
            sync(NOW + 62, &ws);
        }
        let before = ws.clone();
        ws.rename_tab(id, "Short").unwrap();
        a.edit(&before, &ws);
        open().schedule(NOW + 63, false).unwrap();
    }
    open().clear_archive(std::slice::from_ref(id)).unwrap();
    if matches!(delay, Delay::RefusedSlot) {
        let slots = relay.slots.get();
        sync(NOW + 60, &ws);
        assert_eq!(relay.slots.get(), slots + 1);
    }
    for i in 1..=8 {
        sync(NOW + 63 + i * 61, &ws);
    }
    assert!(!open().workspace(&ws).unwrap().items.contains_key(id));
}

#[test]
fn delayed_clear_reopens_after_refused_slot() {
    delayed_clear(Delay::RefusedSlot)
}

#[test]
fn delayed_clear_renamed_after_split() {
    delayed_clear(Delay::Split)
}

#[test]
fn delayed_clear_renamed_behind_held_edit() {
    delayed_clear(Delay::HeldEdit)
}

#[test]
fn delayed_clear_renamed_held_tab() {
    delayed_clear(Delay::HeldTab)
}

fn viewing(split: bool) -> (Workspace, String) {
    let mut w = seed();
    w.create_space("w", "Home", "home").unwrap();
    w.set_archive_after(Profile::Default, ArchiveAfter::Hours12);
    w.create_tab("w", "https://left.test").unwrap();
    let id = w.selected("w").unwrap().to_owned();
    if split {
        w.create_tab("w", "https://right.test").unwrap();
        let right = w.selected("w").unwrap().to_owned();
        w.make_split(&id, &right, ararat_core::model::SplitSide::Right).unwrap();
    }
    w.select_item_at("w", &id, NOW * 1000).unwrap();
    (w, id)
}

fn update_rows(relay: &LocalState, start: usize) -> usize {
    relay.commits.borrow()[start..].iter().map(|commit| {
        let writes = commit_fields(commit)[5].as_array().unwrap();
        assert!(!writes.is_empty());
        6 + 2 * writes.len()
    }).sum()
}

#[test]
#[ignore = "24 hours of commits across four groups"]
fn activity_viewing_day() {
    for split in [false, true] {
        for n in [2, 5] {
            let relay = LocalState::default();
            relay.restarts.set(1);
            let keys = &[A, B, [50; 32], [51; 32], [52; 32]][..n];
            let mut peers = Vec::new();
            for &key in keys {
                let p = Peer { db: Connection::open_in_memory().unwrap(), pins: MemoryPins::default() };
                install_members(&p.db, &p.pins, key, 0, keys);
                let (w, id) = viewing(split);
                p.edit(&Workspace::default(), &w);
                p.sync(&relay, key, NOW, &w).unwrap();
                peers.push((p, key, w, id));
            }
            let start = relay.commits.borrow().len();
            for hour in 1..=24 {
                let t = NOW + hour * 3600;
                relay.relay_time.set(t);
                for (p, key, w, id) in &mut peers {
                    let before = w.clone();
                    assert!(w.refresh_selected_today((t - 1) * 1000).is_empty());
                    assert_eq!(w.refresh_selected_today(t * 1000).len(), if split { 2 } else { 1 });
                    p.edit(&before, w);
                    let mut r = Replica::open(&p.db, &p.pins).unwrap();
                    let due = r.schedule(t, false).unwrap().unwrap();
                    assert!(due <= t + 3);
                    let client = archive_client(&relay, *key);
                    if let Progress::Wait(at) = r.sync(&client, &CONTENT, &CONTENT, due, 128, w).unwrap() {
                        assert!(at <= t + 5, "{at} at {t}");
                        r.sync(&client, &CONTENT, &CONTENT, at, 128, w).unwrap();
                    }
                    assert_eq!(r.pending(), 0);
                    let mut remote = r.workspace(w).unwrap();
                    remote.windows.clear();
                    remote.auto_archive(t * 1000).unwrap();
                    assert!(remote.items.contains_key(id));
                    assert!(remote.archive().is_empty());
                }
            }
            let rows = update_rows(&relay, start);
            eprintln!("writers={n} split={split} rows={rows}");
            assert_eq!(rows, n * 24 * if split { 10 } else { 8 });
            let (p, key, _, _) = &peers[0];
            let mut remote = p.sync(&relay, *key, NOW + 86460, &seed()).unwrap();
            remote.windows.clear();
            let last = (NOW + 86400) / 60 * 60_000;
            remote.auto_archive(last + 43_200_000).unwrap();
            for (_, _, _, id) in &peers { assert!(!remote.is_archived(id)); }
            remote.auto_archive(last + 43_200_001).unwrap();
            for (_, _, _, id) in &peers { assert!(remote.is_archived(id)); }
        }
    }
}

fn page_title(w: &mut Workspace, id: &str, t: u64) {
    let ararat_core::model::ItemKind::Tab { saved_title, .. } = &mut w.items.get_mut(id).unwrap().kind else { panic!() };
    *saved_title = Some(t.to_string());
}

#[test]
fn activity_titles_survive_reopen_and_share_owner_edits() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (a, b) = (Peer::new(A), Peer::new(B));
    let (mut w, id) = viewing(false);
    a.edit(&Workspace::default(), &w);
    a.sync(&relay, A, NOW, &w).unwrap();
    let start = relay.commits.borrow().len();
    let open = || Replica::open(&a.db, &a.pins).unwrap();
    let mut r = open();
    for elapsed in (5..=615).step_by(5) {
        let before = w.clone();
        page_title(&mut w, &id, elapsed);
        r.queue_workspace(&before, &w).unwrap();
        let t = NOW + elapsed;
        let due = r.schedule(t, false).unwrap().unwrap();
        if due <= t {
            r.sync(&archive_client(&relay, A), &CONTENT, &CONTENT, t, 128, &w).unwrap();
        }
    }
    assert_eq!(update_rows(&relay, start), 24);
    drop(r);
    let due = open().schedule(NOW + 620, true).unwrap().unwrap();
    assert_eq!(due, NOW + 905);
    a.sync(&relay, A, due, &w).unwrap();
    let seen = b.sync(&relay, B, due + 1, &seed()).unwrap();
    assert_eq!(seen.items[&id].kind, w.items[&id].kind);
    for i in 1..=3 {
        let t = due + 10 * i;
        let before = w.clone();
        page_title(&mut w, &id, t);
        a.edit(&before, &w);
        assert!(open().schedule(t, false).unwrap().unwrap() > t + 3);
        let before = w.clone();
        match i {
            1 => w.rename_tab(&id, "owner").unwrap(),
            2 => w.set_tab_url(&id, "https://new.test").unwrap(),
            _ => w.archive_item(&id).unwrap(),
        };
        a.edit(&before, &w);
        assert_eq!(open().schedule(t, false).unwrap(), Some(t + 3));
        a.sync(&relay, A, t + 3, &w).unwrap();
        let seen = b.sync(&relay, B, t + 4, &seed()).unwrap();
        assert_eq!(seen.items[&id].kind, w.items[&id].kind);
        assert_eq!(seen.items[&id].title, w.items[&id].title);
        assert_eq!(seen.is_archived(&id), i == 3);
    }
}

#[test]
fn activity_edits_while_a_commit_is_unconfirmed_get_a_fresh_window() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let client = archive_client(&relay, A);
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    let w = seed();
    r.queue(vec![edit("first")], vec![]).unwrap();
    r.schedule(NOW, false).unwrap();
    relay.interrupt_commit.set(true);
    assert!(r.sync(&client, &CONTENT, &CONTENT, NOW + 10, 128, &w).is_err());
    assert_eq!(r.send_status().unwrap().pending.sealed, 1);
    r.queue(vec![edit("second")], vec![]).unwrap();
    assert_eq!(r.schedule(NOW + 11, false).unwrap(), Some(NOW + 14));
    assert_eq!(r.sync(&client, &CONTENT, &CONTENT, NOW + 11, 128, &w).unwrap(), Progress::Wait(NOW + 14));
    r.queue(vec![edit("third")], vec![]).unwrap();
    assert_eq!(r.schedule(NOW + 12, false).unwrap(), Some(NOW + 15));
    r.sync(&client, &CONTENT, &CONTENT, NOW + 15, 128, &w).unwrap();
    assert_eq!(r.pending(), 0);
    assert_eq!(relay.commits.borrow().len(), 2);
}

#[test]
#[ignore = "17,280 page title changes"]
fn activity_title_day() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let (mut w, id) = viewing(false);
    a.edit(&Workspace::default(), &w);
    a.sync(&relay, A, NOW, &w).unwrap();
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    let start = relay.commits.borrow().len();
    let mut sent = 0;
    let b = Peer::new(B);
    for elapsed in (5..=86400).step_by(5) {
        let before = w.clone();
        page_title(&mut w, &id, elapsed);
        r.queue_workspace(&before, &w).unwrap();
        let t = NOW + elapsed;
        if r.schedule(t, false).unwrap().unwrap() <= t {
            relay.relay_time.set(t);
            r.sync(&archive_client(&relay, A), &CONTENT, &CONTENT, t, 128, &w).unwrap();
            if r.pending() == 0 {
                assert!(sent == 0 || elapsed - sent >= 300);
                sent = elapsed;
            }
        }
        if elapsed % 21600 == 0 {
            b.sync(&relay, B, t, &seed()).unwrap();
        }
    }
    let rows = update_rows(&relay, start);
    eprintln!("title rows={rows}");
    assert!((1..=5000).contains(&rows));
    a.sync(&relay, A, NOW + 86700, &w).unwrap();
    let seen = b.sync(&relay, B, NOW + 86701, &seed()).unwrap();
    assert_eq!(seen.items[&id].kind, w.items[&id].kind);
}

#[test]
fn activity_edit_during_commit_waits_for_the_next_batch() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let pins = Arc::new(Names::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    start(&Connection::open(&path).unwrap(), &pins.0, A);
    drop(store);
    let (store, mut w) = Store::open_pinned(&path, None, pins).unwrap();
    let binding = w.bind_profile("Default", PROFILE).unwrap();
    w.apply(&binding);
    let mut ops = vec![binding];
    ops.extend(w.create_space("w", "Home", "home").unwrap());
    store.write_confirmed(ops).unwrap();
    let mut next = Some(w.create_tab("w", "https://next.test").unwrap());
    let relay = LocalState::default();
    relay.restarts.set(1);
    let hook = Interleave {
        relay: &relay,
        on: "/commit",
        f: RefCell::new(Box::new(|| {
            if let Some(ops) = next.take() { store.write_confirmed(ops).unwrap(); }
        })),
    };
    store.with_replica(|r| {
        r.schedule(NOW, false)?;
        let client = archive_client(&hook, A);
        let result = r.sync(&client, &CONTENT, &CONTENT, NOW + 10, 128, &w)?;
        assert_eq!(result, Progress::Wait(NOW + 13), "commits={} pending={}", relay.commits.borrow().len(), r.pending());
        assert_eq!(relay.commits.borrow().len(), 1);
        r.sync(&client, &CONTENT, &CONTENT, NOW + 13, 128, &w)?;
        assert_eq!(r.pending(), 0);
        assert_eq!(relay.commits.borrow().len(), 2);
        Ok(())
    }).unwrap();
}

#[test]
fn activity_titles_leave_the_verified_group_current() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let client = archive_client(&relay, A);
    let (mut w, id) = viewing(false);
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    r.queue_workspace(&Workspace::default(), &w).unwrap();
    r.schedule(NOW, false).unwrap();
    r.sync(&client, &CONTENT, &CONTENT, NOW + 3, 128, &w).unwrap();
    for elapsed in (5..=30).step_by(5) {
        let before = w.clone();
        page_title(&mut w, &id, elapsed);
        r.queue_workspace(&before, &w).unwrap();
        relay.relay_time.set(NOW + elapsed);
        assert_eq!(r.schedule(NOW + elapsed, false).unwrap(), Some(NOW + 303));
        let flush = elapsed >= 20;
        let cycle = r.sync_with_clock(&client, &CONTENT, &CONTENT, false, flush, &w, &mut None);
        assert_eq!(cycle.sync.unwrap(), Progress::Current);
        assert!(r.pending() > 0);
    }
    assert_eq!(relay.commits.borrow().len(), 1);
}

#[test]
fn activity_titles_with_a_held_edit_leave_the_group_current() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let client = archive_client(&relay, A);
    let (mut w, id) = viewing(false);
    w.create_tab("w", "https://large.test").unwrap();
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    r.queue_workspace(&Workspace::default(), &w).unwrap();
    r.schedule(NOW, false).unwrap();
    r.sync(&client, &CONTENT, &CONTENT, NOW + 3, 128, &w).unwrap();
    let before = w.clone();
    let large = w.selected("w").unwrap().to_owned();
    w.items.get_mut(&large).unwrap().title = Some("x".repeat(LOG_LIMIT + 1));
    r.queue_workspace(&before, &w).unwrap();
    r.schedule(NOW + 3, false).unwrap();
    r.sync(&client, &CONTENT, &CONTENT, NOW + 6, 128, &w).unwrap();
    assert_eq!(r.send_status().unwrap().limit, Some(Limit::Oversized));
    let start = relay.commits.borrow().len();
    for elapsed in (5..=1200).step_by(5) {
        let before = w.clone();
        page_title(&mut w, &id, elapsed);
        r.queue_workspace(&before, &w).unwrap();
        let t = NOW + 3 + elapsed;
        r.schedule(t, false).unwrap();
        if elapsed % 15 == 0 {
            relay.relay_time.set(t);
            assert_eq!(r.sync(&client, &CONTENT, &CONTENT, t, 128, &w).unwrap(), Progress::Current);
            assert_eq!(relay.commits.borrow().len() - start, elapsed as usize / 300);
        }
    }
    assert_eq!(r.send_status().unwrap().limit, Some(Limit::Oversized));
}

#[test]
fn activity_title_does_not_delay_a_signed_rename() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let client = archive_client(&relay, A);
    let (mut w, id) = viewing(false);
    a.edit(&Workspace::default(), &w);
    a.sync(&relay, A, NOW, &w).unwrap();
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    let before = w.clone();
    w.rename_tab(&id, "owner").unwrap();
    r.queue_workspace(&before, &w).unwrap();
    r.schedule(NOW + 100, false).unwrap();
    relay.interrupt_commit.set(true);
    assert!(r.sync(&client, &CONTENT, &CONTENT, NOW + 103, 128, &w).is_err());
    let retry = NOW + 110;
    assert_eq!(r.schedule(retry, false).unwrap(), Some(retry));
    let before = w.clone();
    page_title(&mut w, &id, retry);
    r.queue_workspace(&before, &w).unwrap();
    assert_eq!(r.schedule(retry, false).unwrap(), Some(retry));
    r.sync(&client, &CONTENT, &CONTENT, retry, 128, &w).unwrap();
    assert_eq!(r.send_status().unwrap().pending.sealed, 0);
    assert!(r.pending() > 0);
}

#[test]
fn activity_selection_at_one_hour_starts_an_edit_window() {
    for minutes in [59, 60] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let a = Peer::new(A);
        let (mut w, id) = viewing(false);
        let mut r = Replica::open(&a.db, &a.pins).unwrap();
        r.queue_workspace(&Workspace::default(), &w).unwrap();
        r.schedule(NOW, false).unwrap();
        r.sync(&archive_client(&relay, A), &CONTENT, &CONTENT, NOW + 3, 128, &w).unwrap();
        let before = w.clone();
        w.select_item_at("w", &id, NOW * 1000 + minutes * 60_000).unwrap();
        r.queue_workspace(&before, &w).unwrap();
        let expected = if minutes == 60 { NOW + 13 } else { NOW + 303 };
        assert_eq!(r.schedule(NOW + 10, false).unwrap(), Some(expected));
    }
}

#[test]
fn activity_rapid_selection_of_old_tabs() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let a = Peer::new(A);
    let client = archive_client(&relay, A);
    let (mut w, _) = viewing(false);
    let mut ids = Vec::new();
    for n in 0..60 {
        w.create_tab("w", &format!("https://tab.test/{n}")).unwrap();
        ids.push(w.selected("w").unwrap().to_owned());
    }
    w.last_selected.values_mut().for_each(|at| *at = (NOW - 7200) * 1000);
    let mut r = Replica::open(&a.db, &a.pins).unwrap();
    r.queue_workspace(&Workspace::default(), &w).unwrap();
    r.schedule(NOW, false).unwrap();
    r.sync(&client, &CONTENT, &CONTENT, NOW + 3, 128, &w).unwrap();
    let start = relay.commits.borrow().len();
    for (i, id) in ids.iter().enumerate() {
        let t = NOW + 10 + i as u64;
        let before = w.clone();
        w.select_item_at("w", id, t * 1000).unwrap();
        r.queue_workspace(&before, &w).unwrap();
        let due = r.schedule(t, false).unwrap().unwrap();
        assert!(due <= t + 3);
        if due <= t || i + 1 == ids.len() {
            r.sync(&client, &CONTENT, &CONTENT, due, 128, &w).unwrap();
            assert_eq!(r.pending(), 0);
        }
    }
    let rows = update_rows(&relay, start);
    eprintln!("60 selections commits={} rows={rows}", relay.commits.borrow().len() - start);
    assert!(rows < 60 * 8);
}

#[test]
fn activity_background_playback_day() {
    for split in [false, true] {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let a = Peer::new(A);
        let b = Peer::new(B);
        let (mut w, id) = viewing(split);
        w.windows.clear();
        for at in w.last_selected.values_mut() { *at = NOW * 1000; }
        let mut live = ararat_core::live::Live::new();
        a.edit(&Workspace::default(), &w);
        a.sync(&relay, A, NOW, &w).unwrap();
        let start = relay.commits.borrow().len();
        for hour in 1..=24 {
            let t = NOW + hour * 3600;
            relay.relay_time.set(t);
            let before = w.clone();
            let media = vec![id.clone()];
            live.auto_archive(&mut w, t * 1000, media).unwrap();
            a.edit(&before, &w);
            a.sync(&relay, A, t, &w).unwrap();
            let mut other = b.sync(&relay, B, t, &seed()).unwrap();
            other.auto_archive(t * 1000).unwrap();
            assert!(other.items.contains_key(&id) && other.archive().is_empty());
        }
        let rows = update_rows(&relay, start);
        let stop = NOW + 86400 + 600;
        relay.relay_time.set(stop);
        let before = w.clone();
        live.auto_archive(&mut w, stop * 1000, vec![]).unwrap();
        a.edit(&before, &w);
        a.sync(&relay, A, stop, &w).unwrap();
        let final_rows = update_rows(&relay, start) - rows;
        eprintln!("background split={split} rows={rows} stop={final_rows}");
        assert_eq!((rows, final_rows), if split { (240, 10) } else { (192, 8) });
        let mut other = b.sync(&relay, B, stop, &seed()).unwrap();
        let expiry = stop / 60 * 60_000 + 43_200_000;
        other.auto_archive(expiry).unwrap();
        assert!(!other.is_archived(&id));
        other.auto_archive(expiry + 1).unwrap();
        assert!(other.is_archived(&id));
    }
}
