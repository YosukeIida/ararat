mod sync_support;
#[path = "sync_support/activity.rs"]
mod activity;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Op, Record, Workspace},
    storage::Store,
    sync::{clock::Reading, wire::{Key, Operation, Verb}},
};
use sync_world::*;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn local(world: &World, skew: i64) -> u64 {
    world.clock.checked_add_signed(skew).unwrap()
}

fn open(world: &mut World, mac: usize, url: &str, skew: i64) -> String {
    let now = local(world, skew);
    world.macs[mac].edit(|w| {
        let mut ops = w.create_tab("w", url).unwrap();
        for op in &mut ops {
            if let Op::Put(Record::LastSelected { at, .. }) = op {
                *at = now;
            }
            w.apply(op);
        }
        ops
    });
    world.macs[mac].workspace.selected("w").unwrap().to_owned()
}

fn select(world: &mut World, mac: usize, id: &str, skew: i64) {
    let now = local(world, skew);
    world.macs[mac].edit(|w| w.select_item_at("w", id, now).unwrap());
}

fn tick(world: &mut World, mac: usize, skew: i64) -> Option<u64> {
    let now = local(world, skew);
    let mac = &mut world.macs[mac];
    let now = mac.store.as_ref().unwrap().archive_time(&mut mac.workspace, now).unwrap()?;
    mac.edit(|w| {
        let mut ops = w.auto_archive(now).unwrap();
        ops.extend(w.refresh_selected_today(now));
        ops
    });
    Some(now)
}

fn pass(world: &mut World, millis: i64) {
    world.clock = local(world, millis);
    world.set_clocks();
}

fn shared(world: &World, mac: usize, id: &str) -> u64 {
    serde_json::from_slice(&world.macs[mac].shared()[&Key::v1("last_selected", id)]).unwrap()
}

fn archived(world: &World, id: &str) -> Vec<bool> {
    world.macs.iter().map(|mac| mac.workspace.is_archived(id)).collect()
}

fn send_uncorrected(world: &mut World, mac: usize, id: &str, minute: u64) {
    let op = Operation {
        key: Key::v1("last_selected", id),
        verb: Verb::Put,
        body: Some(serde_json::to_vec(&minute).unwrap()),
    };
    world.macs[mac].store().with_replica(|r| r.queue(vec![op], vec![])).unwrap();
    world.settle().unwrap();
}

fn stamp(world: &mut World, mac: usize, id: &str, skew: i64) {
    let op = Op::Put(Record::LastSelected { item: id.into(), at: local(world, skew) });
    world.macs[mac].edit(|w| {
        w.apply(&op);
        vec![op]
    });
}

fn import(world: &mut World, mac: usize, skew: i64, change: impl FnOnce(&mut Workspace) -> Vec<Op>) {
    let now = local(world, skew);
    let mac = &mut world.macs[mac];
    let ops = change(&mut mac.workspace);
    assert!(mac.store().write_import(ops, false, false, now).unwrap().is_none());
}

#[test]
fn a_fast_mac_keeps_the_tab_shown_on_another_mac() {
    let mut world = World::new(2);
    let shown = open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    open(&mut world, 1, "https://other.test", 2 * DAY);
    assert_eq!(tick(&mut world, 1, 2 * DAY), Some(world.clock));
    world.settle().unwrap();
    assert_eq!(archived(&world, &shown), [false, false]);
    assert_eq!(world.macs[0].workspace.selected("w"), Some(shown.as_str()));
}

#[test]
fn tabs_used_on_a_slow_mac_stay_open_on_the_right_mac() {
    let mut world = World::new(2);
    let old = open(&mut world, 0, "https://old.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    pass(&mut world, 11 * HOUR);
    select(&mut world, 1, &old, -2 * DAY);
    let new = open(&mut world, 1, "https://new.test", -2 * DAY);
    let used = world.clock / 60_000;
    pass(&mut world, 2 * HOUR);
    world.settle().unwrap();
    for id in [&old, &new] {
        assert_eq!(shared(&world, 0, id), used);
        assert_eq!(world.macs[1].workspace.last_selected[id], used * 60_000);
    }
    tick(&mut world, 0, 0).unwrap();
    world.settle().unwrap();
    assert_eq!(archived(&world, &old), [false, false]);
    assert_eq!(archived(&world, &new), [false, false]);
}

#[test]
fn unsent_use_on_a_skewed_mac_expires_after_the_real_interval() {
    for skew in [-2 * DAY, 2 * DAY] {
        let mut world = World::new(1);
        let id = open(&mut world, 0, "https://first.test", skew);
        open(&mut world, 0, "https://second.test", skew);
        pass(&mut world, 11 * HOUR);
        tick(&mut world, 0, skew).unwrap();
        assert_eq!(archived(&world, &id), [false], "{skew}");
        pass(&mut world, 2 * HOUR);
        tick(&mut world, 0, skew).unwrap();
        assert_eq!(archived(&world, &id), [true], "{skew}");
    }
}

#[test]
fn a_visit_waits_until_five_minutes_after_the_last_send() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://a.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    pass(&mut world, 10 * MINUTE);
    open(&mut world, 0, "https://b.test", 0);
    world.macs[0].store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap();
    world.settle().unwrap();
    stamp(&mut world, 0, &id, 0);
    let used = world.clock / 60_000;
    world.settle().unwrap();
    let mac = &world.macs[0];
    assert_eq!(mac.store().replica_pending().unwrap().edits, 1);
    assert_eq!(mac.store().replica_pending().unwrap().replacement_edits, 0);
    let now = world.clock / 1000;
    let due = mac.store().with_replica(|r| r.schedule(now, false)).unwrap().unwrap();
    assert!(due > now && due <= now + 300);
    world.clock = (due - 2) * 1000;
    world.sync(0).unwrap();
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 1);
    world.sync(0).unwrap();
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 0);
    world.sync(1).unwrap();
    assert_eq!(shared(&world, 1, &id), used);
}

#[test]
fn repeated_unsampled_selections_share_one_pending_visit_per_tab() {
    let mut world = World::new(2);
    let a = open(&mut world, 0, "https://a.test", 0);
    let b = open(&mut world, 0, "https://b.test", 0);
    let c = open(&mut world, 0, "https://c.test", 0);
    world.settle().unwrap();
    let until = MINUTE - (world.clock % 60_000) as i64;
    pass(&mut world, 10 * MINUTE + until - 1000);
    *world.macs[0].pins.0.relay.lock().unwrap() = None;
    for i in 0..99 {
        if i == 96 {
            pass(&mut world, 2000);
            *world.macs[0].pins.0.relay.lock().unwrap() = None;
        }
        select(&mut world, 0, [&a, &b, &c][i % 3], 2000 + i as i64);
    }
    let db = rusqlite::Connection::open(&world.macs[0].path).unwrap();
    let count: i64 = db.query_row("SELECT COUNT(*) FROM sync_outbox", [], |r| r.get(0)).unwrap();
    assert_eq!(count, 2);
    let used = world.clock / 60_000;
    pass(&mut world, 6 * MINUTE);
    world.settle().unwrap();
    for id in [&a, &b, &c] { assert_eq!(shared(&world, 1, id), used); }
}

#[test]
fn selecting_again_after_the_clock_is_fixed_records_the_right_time() {
    for sent_between in [false, true] {
        let mut world = World::new(2);
        let id = open(&mut world, 0, "https://future.test", 30 * DAY);
        if sent_between {
            world.settle().unwrap();
            assert!(shared(&world, 1, &id) <= world.clock / 60_000);
        }
        pass(&mut world, HOUR);
        select(&mut world, 0, &id, 0);
        let used = world.clock / 60_000;
        world.settle().unwrap();
        for mac in 0..2 {
            assert_eq!(shared(&world, mac, &id), used);
            assert_eq!(world.macs[mac].workspace.last_selected[&id], used * 60_000);
        }
    }
}

#[test]
fn a_shared_future_time_yields_to_the_next_use_on_any_mac() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://future.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let future = local(&world, 30 * DAY) / 60_000;
    send_uncorrected(&mut world, 0, &id, future);
    for mac in &world.macs {
        assert_eq!(mac.workspace.last_selected[&id], future * 60_000);
    }
    pass(&mut world, HOUR);
    select(&mut world, 1, &id, 0);
    let used = world.clock / 60_000;
    open(&mut world, 1, "https://next.test", 0);
    world.settle().unwrap();
    for mac in 0..2 {
        assert_eq!(shared(&world, mac, &id), future);
        assert_eq!(world.macs[mac].workspace.last_selected[&id], used * 60_000);
    }
    pass(&mut world, 11 * HOUR);
    tick(&mut world, 0, 0).unwrap();
    assert!(!world.macs[0].workspace.is_archived(&id));
    pass(&mut world, 2 * HOUR);
    tick(&mut world, 0, 0).unwrap();
    assert!(world.macs[0].workspace.is_archived(&id));
}

#[test]
fn a_newer_use_on_another_mac_survives_an_older_unsent_one() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://both.test", 0);
    world.settle().unwrap();
    pass(&mut world, HOUR);
    open(&mut world, 1, "https://away.test", 0);
    select(&mut world, 1, &id, 2 * DAY);
    pass(&mut world, HOUR);
    select(&mut world, 0, &id, 0);
    let used = world.clock / 60_000;
    world.sync(0).unwrap();
    world.settle().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.last_selected[&id], used * 60_000);
    }
}

#[test]
fn the_timer_waits_for_the_relay_clock_after_a_restart() {
    let mut world = World::new(2);
    let shown = open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let unsent = open(&mut world, 1, "https://unsent.test", -2 * DAY);
    world.reopen(1);
    let pins = world.macs[1].pins.clone();
    *pins.0.relay.lock().unwrap() = None;
    *pins.0.reading.lock().unwrap() = Some(Reading { boot: "next".into(), monotonic_millis: 5 });
    assert_eq!(tick(&mut world, 1, 2 * DAY), None);
    assert_eq!(archived(&world, &shown), [false, false]);
    pass(&mut world, HOUR);
    pins.0.reading.lock().unwrap().as_mut().unwrap().boot = "next".into();
    let at = world.clock / 1000;
    let relay = &world.relay;
    let mac = &mut world.macs[1];
    let client = sync_support::local_state::archive_client(relay, mac.seed);
    mac.store.as_ref().unwrap().with_replica(|r| {
        let local = r.local_workspace()?;
        r.sync(&client, &CONTENT, &CONTENT, at, 128, &local)
    }).unwrap();
    assert_eq!(shared(&world, 1, &unsent), at / 60);
}

#[test]
fn a_use_without_a_continuous_clock_keeps_its_time_up_to_the_relay_time() {
    for (skew, minutes) in [(-HOUR, -60), (30 * DAY, 0)] {
        let mut world = World::new(2);
        *world.macs[0].pins.0.reading.lock().unwrap() = None;
        *world.macs[0].pins.0.relay.lock().unwrap() = None;
        let id = open(&mut world, 0, "https://untimed.test", skew);
        let start = local(&world, minutes * 60_000) / 60_000;
        let client = sync_support::local_state::archive_client(&world.relay, world.macs[0].seed);
        world.macs[0].store().with_replica(|r| {
            let local = r.local_workspace()?;
            r.sync(&client, &CONTENT, &CONTENT, world.clock / 1000, 128, &local)
        }).unwrap();
        assert_eq!(shared(&world, 0, &id), start, "{skew}");
    }
}

#[test]
fn a_workspace_without_sync_uses_its_own_clock() {
    let dir = tempfile::tempdir().unwrap();
    let (store, mut workspace) = Store::open(&dir.path().join("db")).unwrap();
    for now in [1, u64::MAX] {
        assert_eq!(store.archive_time(&mut workspace, now).unwrap(), Some(now));
    }
}

#[test]
fn an_interrupted_archive_on_a_fast_mac_yields_to_a_use_elsewhere() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://idle.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    pass(&mut world, 13 * HOUR);
    tick(&mut world, 0, 2 * DAY).unwrap();
    assert!(world.macs[0].workspace.is_archived(&id));
    world.upload(0, Delivery::LostRequest).unwrap();
    select(&mut world, 1, &id, 0);
    world.sync(1).unwrap();
    world.relay.restarts.set(0);
    world.settle().unwrap();
    assert_eq!(archived(&world, &id), [false, false]);
}

#[test]
fn an_uncorrected_writer_and_a_corrected_one_stop_sending() {
    for skew in [-2 * DAY, 2 * DAY] {
        let mut world = World::new(2);
        let id = open(&mut world, 0, "https://mixed.test", 0);
        world.settle().unwrap();
        select(&mut world, 1, &id, skew);
        let old = local(&world, skew) / 60_000;
        send_uncorrected(&mut world, 0, &id, old);
        let sent = world.relay.commits.borrow().len();
        for _ in 0..5 {
            pass(&mut world, 60_000);
            world.settle().unwrap();
        }
        assert_eq!(world.relay.commits.borrow().len(), sent, "{skew}");
        assert_eq!(world.macs[0].shared(), world.macs[1].shared());
    }
}

#[test]
fn imported_tabs_keep_the_time_since_their_last_use() {
    let ages = [10 * DAY, 2 * HOUR, 0];
    for skew in [-2 * DAY, 0, 2 * DAY] {
        for restart in [false, true] {
            let mut world = World::new(2);
            let imported = world.clock;
            let mut ids = Vec::new();
            import(&mut world, 0, skew, |w| {
                let mut ops = Vec::new();
                for age in ages {
                    ops.extend(w.create_tab("w", &format!("https://{age}.test")).unwrap());
                    ids.push(w.selected("w").unwrap().to_owned());
                }
                for (id, age) in ids.iter().zip(ages) {
                    let at = imported.checked_add_signed(skew - age).unwrap();
                    ops.push(Op::Put(Record::LastSelected { item: id.clone(), at }));
                    w.apply(ops.last().unwrap());
                }
                ops
            });
            if restart { world.reopen(0); }
            pass(&mut world, 3 * HOUR);
            world.settle().unwrap();
            for (id, age) in ids.iter().zip(ages) {
                let used = imported.checked_add_signed(-age).unwrap() / 60_000;
                for mac in 0..2 {
                    assert_eq!(shared(&world, mac, id), used, "{skew} {age} {restart}");
                    assert_eq!(world.macs[mac].workspace.last_selected[id] / 60_000, used, "{skew} {age} {restart}");
                }
            }
        }
    }
}

#[test]
fn importing_again_does_not_renew_a_shared_tab() {
    let mut world = World::new(2);
    let old = open(&mut world, 0, "https://old.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let used = shared(&world, 1, &old);
    let at = local(&world, -DAY);
    pass(&mut world, 10 * DAY);
    import(&mut world, 0, 0, |w| {
        let op = Op::Put(Record::LastSelected { item: old.clone(), at });
        w.apply(&op);
        vec![op]
    });
    world.settle().unwrap();
    assert_eq!(shared(&world, 1, &old), used);
}

fn import_again(world: &mut World, mac: usize, skew: i64, id: &str, age: i64) {
    let now = local(world, skew);
    let mac = &mut world.macs[mac];
    let mut dates = [(id.to_owned(), now.checked_add_signed(-age).unwrap())].into();
    mac.store.as_ref().unwrap().keep_later_activity(&mut mac.workspace, &mut dates, now).unwrap();
    let ops: Vec<_> = dates.into_iter().map(|(item, at)| Op::Put(Record::LastSelected { item, at })).collect();
    for op in &ops { mac.workspace.apply(op); }
    assert!(mac.store().write_import(ops, false, false, now).unwrap().is_none());
}

#[test]
fn importing_again_keeps_a_recently_used_tab_in_today() {
    for skew in [-2 * DAY, 0, 2 * DAY] {
        for (sent, timer_first) in [(true, true), (false, true), (true, false), (false, false)] {
            for restart in [false, true] {
                let case = format!("{skew} {sent} {timer_first} {restart}");
                let mut world = World::new(2);
                let used = open(&mut world, 0, "https://used.test", skew);
                let shown = open(&mut world, 0, "https://shown.test", skew);
                world.settle().unwrap();
                pass(&mut world, DAY);
                select(&mut world, 0, &used, skew);
                let minute = world.clock / 60_000;
                select(&mut world, 0, &shown, skew);
                if sent { world.settle().unwrap(); }
                import_again(&mut world, 0, skew, &used, 10 * DAY);
                if restart { world.reopen(0); }
                pass(&mut world, HOUR);
                if !timer_first { world.settle().unwrap(); }
                tick(&mut world, 0, skew).unwrap();
                assert!(!world.macs[0].workspace.is_archived(&used), "{case}");
                world.settle().unwrap();
                tick(&mut world, 1, 0).unwrap();
                world.settle().unwrap();
                assert_eq!(archived(&world, &used), [false, false], "{case}");
                assert_eq!(shared(&world, 1, &used), minute, "{case}");
            }
        }
    }
}

#[test]
fn importing_a_later_use_moves_the_tab_to_that_time() {
    for skew in [-2 * DAY, 0, 2 * DAY] {
        for sent in [false, true] {
            let mut world = World::new(2);
            let id = open(&mut world, 0, "https://used.test", skew);
            open(&mut world, 0, "https://shown.test", skew);
            if sent { world.settle().unwrap(); }
            pass(&mut world, 10 * HOUR);
            import_again(&mut world, 0, skew, &id, 2 * HOUR);
            let used = local(&world, -2 * HOUR) / 60_000;
            pass(&mut world, 5 * HOUR);
            tick(&mut world, 0, skew).unwrap();
            world.settle().unwrap();
            assert_eq!(archived(&world, &id), [false, false], "{skew} {sent}");
            assert_eq!(shared(&world, 1, &id), used, "{skew} {sent}");
        }
    }
}

#[test]
fn an_import_before_the_relay_answers_does_not_archive_a_recently_used_tab() {
    for (sent, before, after) in [(true, 2 * DAY, 2 * DAY), (false, -2 * DAY, 0)] {
        let mut world = World::new(2);
        let id = open(&mut world, 0, "https://used.test", before);
        let shown = open(&mut world, 0, "https://shown.test", before);
        world.settle().unwrap();
        pass(&mut world, 3 * DAY);
        select(&mut world, 0, &id, before);
        select(&mut world, 0, &shown, before);
        if sent { world.settle().unwrap(); }
        *world.macs[0].pins.0.relay.lock().unwrap() = None;
        import_again(&mut world, 0, after, &id, DAY);
        pass(&mut world, HOUR);
        tick(&mut world, 0, after).unwrap();
        world.settle().unwrap();
        assert_eq!(archived(&world, &id), [false, false], "{sent}");
    }
}

#[test]
fn the_timer_reads_activity_that_was_sent_before_the_workspace_reloads() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://used.test", -2 * DAY);
    open(&mut world, 0, "https://shown.test", -2 * DAY);
    let stale = world.macs[0].workspace.clone();
    world.settle().unwrap();
    world.macs[0].workspace = stale;
    tick(&mut world, 0, -2 * DAY).unwrap();
    assert!(!world.macs[0].workspace.is_archived(&id));
}

#[test]
fn selections_keep_their_order_through_loss_and_restart() {
    for delivery in [Delivery::Acknowledged, Delivery::LostReceipt, Delivery::LostRequest] {
        for skew in [-2 * DAY, 0, 2 * DAY] {
            let mut world = World::new(2);
            let first = open(&mut world, 0, "https://first.test", skew);
            let second = open(&mut world, 0, "https://second.test", skew);
            open(&mut world, 0, "https://shown.test", skew);
            world.settle().unwrap();
            pass(&mut world, 3 * HOUR);
            stamp(&mut world, 0, &first, skew);
            world.upload(0, delivery).unwrap();
            pass(&mut world, 2 * HOUR);
            stamp(&mut world, 0, &second, skew);
            let second_used = world.clock / 60_000;
            pass(&mut world, 2 * HOUR);
            stamp(&mut world, 0, &first, skew);
            let first_used = world.clock / 60_000;
            world.reopen(0);
            pass(&mut world, 90 * MINUTE);
            world.relay.restarts.set(0);
            world.settle().unwrap();
            for mac in 0..2 {
                assert_eq!((shared(&world, mac, &first), shared(&world, mac, &second)), (first_used, second_used), "{delivery:?} {skew}");
                assert_eq!(world.macs[mac].workspace.last_selected[&second] / 60_000, second_used);
            }
        }
    }
}

#[test]
fn a_hidden_future_time_sends_nothing() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://future.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let future = local(&world, 30 * DAY) / 60_000;
    send_uncorrected(&mut world, 0, &id, future);
    pass(&mut world, HOUR);
    stamp(&mut world, 1, &id, 0);
    let used = world.clock / 60_000;
    world.settle().unwrap();
    let sent = world.relay.commits.borrow().len();
    for round in 0..6 {
        world.reopen(round % 2);
        pass(&mut world, 6 * MINUTE);
        world.settle().unwrap();
        for mac in &world.macs {
            assert_eq!(mac.store().with_replica(|r| Ok(r.pending())).unwrap(), 0);
            assert_eq!(mac.workspace.last_selected[&id] / 60_000, used);
        }
    }
    assert_eq!(world.relay.commits.borrow().len(), sent);
    world.macs[0].edit(|w| w.rename_tab(&id, "renamed").unwrap());
    world.settle().unwrap();
    assert_eq!(world.relay.commits.borrow().len(), sent + 1);
    for mac in 0..2 {
        assert_eq!(shared(&world, mac, &id), future);
        assert_eq!(world.macs[mac].workspace.last_selected[&id] / 60_000, used);
    }
}

#[test]
fn an_old_import_before_sampling_preserves_the_use_below_a_future_minute() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://used.test", 0);
    let shown = open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let future = local(&world, 2 * DAY) / 60_000;
    send_uncorrected(&mut world, 0, &id, future);
    pass(&mut world, DAY);
    select(&mut world, 0, &id, 2 * DAY);
    select(&mut world, 0, &shown, 2 * DAY);
    world.settle().unwrap();
    let used = world.clock / 60_000;
    let key = Key::v1("last_selected", &id);
    let before = world.macs[0].store().with_replica(|r| Ok(r.state().frontiers())).unwrap();
    assert_eq!(world.macs[0].workspace.last_selected[&id] / 60_000, used);
    world.reopen(0);
    *world.macs[0].pins.0.relay.lock().unwrap() = None;
    import_again(&mut world, 0, 2 * DAY, &id, DAY);
    pass(&mut world, HOUR);
    tick(&mut world, 0, 2 * DAY).unwrap();
    assert_eq!(archived(&world, &id), [false, false]);
    world.settle().unwrap();
    assert_eq!(shared(&world, 1, &id), future);
    for mac in &world.macs {
        let shown = mac.workspace.last_selected[&id] / 60_000;
        let after = mac.store().with_replica(|r| Ok(r.state().frontiers())).unwrap();
        for entries in [&before[&key], &after[&key]] {
            activity::assert_activity(&key, shown, future, entries, world.clock / 60_000);
        }
        assert_eq!(shown, used);
    }
    tick(&mut world, 1, 0).unwrap();
    world.settle().unwrap();
    assert_eq!(archived(&world, &id), [false, false]);
}

#[test]
fn the_timer_rechecks_a_shared_minute_once_the_relay_reaches_it() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://used.test", 0);
    open(&mut world, 0, "https://shown.test", 0);
    world.settle().unwrap();
    let future = local(&world, 10 * HOUR) / 60_000;
    send_uncorrected(&mut world, 0, &id, future);
    pass(&mut world, HOUR);
    stamp(&mut world, 1, &id, 0);
    world.settle().unwrap();
    let sent = world.relay.commits.borrow().len();
    pass(&mut world, 13 * HOUR);
    world.settle().unwrap();
    for mac in 0..2 {
        let mut view = world.macs[mac].workspace.clone();
        world.macs[mac].store().archive_time(&mut view, world.clock).unwrap();
        assert_eq!(view.last_selected[&id] / 60_000, future);
        view.auto_archive(world.clock).unwrap();
        assert!(!view.is_archived(&id));
    }
    assert_eq!(world.relay.commits.borrow().len(), sent);
    pass(&mut world, 9 * HOUR);
    tick(&mut world, 0, 0).unwrap();
    world.settle().unwrap();
    assert_eq!(archived(&world, &id), [true, true]);
}

#[test]
fn pending_tabs_use_the_relay_minute_before_the_first_upload() {
    for skew in [-2 * DAY, 2 * DAY] {
        let mut world = World::new(2);
        let id = open(&mut world, 0, "https://used.test", skew);
        let used = world.clock / 60_000;
        let saved = world.macs[0].store().replica_local().unwrap();
        assert_eq!(saved.last_selected[&id] / 60_000, used);
        pass(&mut world, 11 * HOUR);
        world.settle().unwrap();
        assert_eq!(shared(&world, 1, &id), used);
        tick(&mut world, 1, 0).unwrap();
        assert!(!world.macs[1].workspace.is_archived(&id));
        pass(&mut world, 2 * HOUR);
        tick(&mut world, 1, 0).unwrap();
        assert!(world.macs[1].workspace.is_archived(&id));
    }
}

#[test]
fn two_uses_in_one_mac_minute_can_cross_a_relay_minute() {
    for skew in [-2 * DAY, 2 * DAY] {
        for sampled in [true, false] {
            let mut world = World::new(2);
            let until = MINUTE - (world.clock % 60_000) as i64;
            pass(&mut world, until - 1_000);
            if !sampled { *world.macs[0].pins.0.relay.lock().unwrap() = None; }
            let id = open(&mut world, 0, "https://used.test", skew + 2_000);
            pass(&mut world, 2_000);
            if !sampled { *world.macs[0].pins.0.relay.lock().unwrap() = None; }
            stamp(&mut world, 0, &id, skew + 2_000);
            let used = world.clock / 60_000;
            pass(&mut world, HOUR);
            world.settle().unwrap();
            assert_eq!(shared(&world, 1, &id), used, "{skew} {sampled}");
        }
    }
}

#[test]
fn a_slow_mac_reuses_the_previous_shared_minute() {
    let mut world = World::new(2);
    let id = open(&mut world, 0, "https://used.test", 0);
    world.settle().unwrap();
    pass(&mut world, 2 * DAY);
    stamp(&mut world, 0, &id, -2 * DAY);
    let used = world.clock / 60_000;
    world.settle().unwrap();
    assert_eq!(shared(&world, 1, &id), used);
}
