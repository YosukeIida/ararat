mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use std::collections::HashSet;

use ararat_core::{
    model::{Id, Op, Record, SplitSide, Workspace},
    sync::replica::{Notice, RestoreLoss},
};
use sync_world::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row { Tab, InFolder, Split, Renamed, MovedAndBack }

const ROWS: [Row; 5] = [Row::Tab, Row::InFolder, Row::Split, Row::Renamed, Row::MovedAndBack];

struct Scene { world: World, row: Id, tabs: Vec<Id>, minute: u64 }

fn in_the_same_minute(ops: Vec<Op>, workspace: &mut Workspace, minute: u64) -> Vec<Op> {
    let ops: Vec<_> = ops.into_iter().map(|op| match op {
        Op::Put(Record::LastSelected { item, .. }) => Op::Put(Record::LastSelected { item, at: minute * 60_000 + 1 }),
        op => op,
    }).collect();
    for op in &ops { workspace.apply(op); }
    ops
}

fn pace(world: &World, index: usize) {
    assert!(world.macs[index].store().schedule_replica(false, || Ok(world.clock / 1_000)).unwrap().is_some());
}

fn lost(world: &World) -> Vec<Id> {
    let mut lost = world.macs[0].store().with_replica(|r| Ok(r.notices().iter().filter_map(|n| match n {
        Notice::RestoreDiscarded { key, reason: RestoreLoss::RemoteDeletion, .. } => Some(key.id.clone()),
        _ => None,
    }).collect::<Vec<_>>())).unwrap();
    lost.sort();
    lost
}

impl Scene {
    fn new(kind: Row, held: bool) -> Self {
        let mut world = World::new(2);
        let first = world.macs[0].open_tab("https://first.test");
        let mut tabs = vec![first.clone()];
        let mut row = first.clone();
        if kind == Row::Split {
            let second = world.macs[0].open_tab("https://second.test");
            world.macs[0].edit(|w| w.make_split(&first, &second, SplitSide::Right).unwrap().0);
            row = world.macs[0].workspace.items[&first].membership.parent.clone().unwrap();
            tabs.push(second);
        }
        let inside = if kind == Row::InFolder { vec![first.clone()] } else { vec![] };
        world.macs[0].edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, &inside).unwrap());
        let other = world.macs[0].open_tab("https://other.test");
        world.macs[0].edit(|w| {
            let op = Op::Put(Record::LastSelected { item: row.clone(), at: w.last_selected[&other] });
            w.apply(&op);
            vec![op]
        });
        world.converge().unwrap();
        if held {
            world.macs[0].edit(|w| w.set_tab_url(&other, &format!("https://big.test/{}", "x".repeat(1_049_000))).unwrap());
            world.settle().unwrap();
        }
        let minute = world.macs[0].workspace.last_selected[&row] / 60_000;
        Self { world, row, tabs, minute }
    }

    fn archive_and_restore(&mut self, kind: Row) {
        let Self { world, row, minute, .. } = self;
        if kind == Row::Renamed { world.macs[0].edit(|w| w.rename_tab(row, "Renamed").unwrap()); }
        if kind == Row::MovedAndBack {
            world.macs[1].edit(|w| w.move_item(row, "home:pinned", 0, false).unwrap());
            world.send(1);
            world.macs[0].edit(|w| w.move_item(row, "folder", 0, false).unwrap());
        }
        world.macs[0].edit(|w| w.archive_item(row).unwrap());
        world.macs[0].edit(|w| {
            let ops = w.restore_item("w", row).unwrap();
            in_the_same_minute(ops, w, *minute)
        });
        if kind == Row::MovedAndBack { world.macs[0].edit(|w| w.move_item(row, "home:today", 0, false).unwrap()); }
        world.macs[0].open_tab("https://later.test");
        pace(world, 0);
    }

    fn clear(&mut self, single: bool) {
        let ids: HashSet<Id> = self.tabs.iter().chain([&self.row]).cloned().collect();
        assert!(self.world.macs[1].store().queue_replica_clear("w".into(), ids, single).unwrap());
        pace(&self.world, 1);
    }

    fn kept(&self) -> [usize; 2] {
        [0, 1].map(|index| self.tabs.iter().filter(|tab| self.world.macs[index].workspace.items.contains_key(*tab)).count())
    }

    fn lost(&self) -> Vec<Id> { lost(&self.world) }
}

#[test]
fn a_restore_in_the_same_minute_survives_a_clear_that_has_not_seen_it() {
    for kind in ROWS {
        for held in [false, true] {
            for single in [false, true] {
                let mut s = Scene::new(kind, held);
                s.archive_and_restore(kind);
                let row = s.row.clone();
                s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
                s.clear(single);
                s.world.settle().unwrap();
                assert_eq!(s.kept(), [s.tabs.len(); 2], "{kind:?} held={held} single={single}");
                for mac in &s.world.macs {
                    assert!(mac.workspace.is_archived(&row));
                    if kind == Row::MovedAndBack {
                        assert_eq!(mac.workspace.items[&row].membership.parent.as_deref(), Some("home:pinned"));
                    }
                }
                s.clear(single);
                s.world.settle().unwrap();
                assert_eq!(s.kept(), [0; 2], "{kind:?} held={held} single={single}");
                assert!(s.lost().is_empty());
            }
        }
    }
}

#[test]
fn a_clear_accepted_before_a_packed_restore_leaves_a_notice() {
    for kind in ROWS {
        for held in [false, true] {
            for restart in [false, true] {
                let mut s = Scene::new(kind, held);
                s.archive_and_restore(kind);
                s.world.sync_with(0, Delivery::LostRequest).unwrap();
                let row = s.row.clone();
                s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
                s.clear(false);
                s.world.send(1);
                if restart { s.world.reopen(0); }
                s.world.settle().unwrap();
                assert_eq!(s.kept(), [0; 2]);
                let mut expected = s.tabs.clone();
                expected.sort();
                assert_eq!(s.lost(), expected, "{kind:?} held={held} restart={restart}");
            }
        }
    }
}

#[test]
fn a_restore_whose_receipt_was_lost_survives_a_clear() {
    for kind in ROWS {
        let mut s = Scene::new(kind, false);
        s.archive_and_restore(kind);
        s.world.sync_with(0, Delivery::LostReceipt).unwrap();
        let row = s.row.clone();
        s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
        s.clear(false);
        s.world.reopen(0);
        s.world.send(1);
        s.world.settle().unwrap();
        assert_eq!(s.kept(), [s.tabs.len(); 2], "{kind:?}");
        assert!(s.lost().is_empty());
    }
}

#[test]
fn a_clear_removes_a_tab_that_nobody_restored() {
    for kind in [Row::Tab, Row::InFolder, Row::Split] {
        let mut s = Scene::new(kind, false);
        s.world.macs[0].open_tab("https://later.test");
        pace(&s.world, 0);
        let row = s.row.clone();
        s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
        s.clear(false);
        s.world.settle().unwrap();
        assert_eq!(s.kept(), [0; 2], "{kind:?}");
        assert!(s.lost().is_empty());
        let urls = ["https://first.test", "https://second.test"];
        for mac in &s.world.macs {
            assert!(!mac.workspace.items.values().any(|item| matches!(&item.kind,
                ararat_core::model::ItemKind::Tab { url, .. } if urls.contains(&url.as_str()))));
        }
    }
}

#[test]
fn a_rename_taken_back_does_not_stop_a_deletion() {
    let mut stopped = Vec::new();
    for shared_archived in [false, true] {
        for single in [false, true] {
            let mut s = Scene::new(Row::Tab, true);
            let row = s.row.clone();
            if shared_archived {
                s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
                s.world.settle().unwrap();
            }
            for title in ["Renamed", ""] { s.world.macs[0].edit(|w| w.rename_tab(&row, title).unwrap()); }
            if !shared_archived {
                s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
                s.world.send(1);
            }
            s.clear(single);
            s.world.send(0);
            s.world.settle().unwrap();
            assert!(s.lost().is_empty());
            if s.kept() != [0; 2] { stopped.push((shared_archived, single, s.kept())); }
        }
    }
    assert!(stopped.is_empty(), "(shared_archived, single, kept): {stopped:?}");
}

#[test]
fn a_rename_taken_back_keeps_the_restore_before_it() {
    let mut s = Scene::new(Row::Tab, true);
    let (row, minute) = (s.row.clone(), s.minute);
    for title in ["A", "", "B"] { s.world.macs[0].edit(|w| w.rename_tab(&row, title).unwrap()); }
    s.world.macs[0].edit(|w| w.archive_item(&row).unwrap());
    s.world.macs[0].edit(|w| {
        let ops = w.restore_item("w", &row).unwrap();
        in_the_same_minute(ops, w, minute)
    });
    s.world.macs[0].open_tab("https://later.test");
    s.world.macs[0].edit(|w| w.rename_tab(&row, "").unwrap());
    s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
    s.clear(false);
    s.world.send(0);
    s.world.settle().unwrap();
    assert_eq!(s.kept(), [1; 2]);
    assert!(s.lost().is_empty());
}

#[derive(Clone, Copy, Debug)]
struct Order { held: bool, shared_archived: bool, single: bool, clear_first: bool, lost_request: Option<usize> }

fn every_short_sequence(order: Order) {
    const STEPS: usize = 6;
    let mut world = World::new(2);
    let rows: Vec<(Id, Vec<bool>)> = [0, 1, 2, 3, STEPS].into_iter().flat_map(|n| (0..1_usize << n).map(move |bits| (n, bits)))
        .map(|(n, bits)| (world.macs[0].open_tab("https://row.test"), (0..n).map(|i| bits >> i & 1 == 1).collect()))
        .collect();
    let other = world.macs[0].open_tab("https://other.test");
    if order.shared_archived {
        world.macs[0].edit(|w| rows.iter().flat_map(|(id, _)| w.archive_item(id).unwrap()).collect());
    }
    world.converge().unwrap();
    if order.held {
        world.macs[0].edit(|w| w.set_tab_url(&other, &format!("https://big.test/{}", "x".repeat(1_049_000))).unwrap());
        world.settle().unwrap();
    }
    if order.clear_first {
        world.macs[0].edit(|w| {
            let ops: Vec<_> = rows.iter().map(|(id, _)| Op::Put(Record::LastSelected { item: id.clone(), at: w.last_selected[id] + 60_000 })).collect();
            for op in &ops { w.apply(op); }
            ops
        });
    }
    let minutes = world.macs[0].workspace.last_selected.clone();
    for step in 0..STEPS {
        world.macs[0].edit(|w| rows.iter().filter_map(|(id, steps)| Some((id, steps.get(step)?))).flat_map(|(id, archive)| {
            if !archive {
                let title = if w.items[id].title.is_some() { "" } else { "Renamed" };
                w.rename_tab(id, title).unwrap()
            } else if w.is_archived(id) {
                let ops = w.restore_item("w", id).unwrap();
                in_the_same_minute(ops, w, minutes[id] / 60_000)
            } else {
                w.archive_item(id).unwrap()
            }
        }).collect());
        if order.lost_request == Some(step) {
            pace(&world, 0);
            world.sync_with(0, Delivery::LostRequest).unwrap();
        }
    }
    world.macs[0].open_tab("https://later.test");
    pace(&world, 0);
    if !order.shared_archived {
        world.macs[1].edit(|w| rows.iter().flat_map(|(id, _)| w.archive_item(id).unwrap()).collect());
    }
    let clear = |world: &World| {
        assert!(world.macs[1].store().queue_replica_clear("w".into(), rows.iter().map(|(id, _)| id.clone()).collect(), order.single).unwrap());
        pace(world, 1);
    };
    clear(&world);
    world.send(if order.clear_first { 1 } else { 0 });
    world.settle().unwrap();
    let told = lost(&world);
    for (id, steps) in &rows {
        let toggles = steps.iter().filter(|archive| **archive).count();
        let restored = toggles > 0 && (toggles % 2 == 0) != order.shared_archived;
        let unchanged = toggles == 0 && steps.len() % 2 == 0;
        let kept = world.macs.iter().filter(|mac| mac.workspace.items.contains_key(id)).count();
        let notices = told.iter().filter(|key| *key == id).count();
        if restored {
            assert!((kept, notices) == (2, 0) || (kept, notices) == (0, 1), "{order:?} {steps:?} kept={kept} notices={notices}");
        } else {
            let lost_name = order.clear_first && !order.shared_archived && toggles == 0 && !unchanged;
            assert_eq!(notices, usize::from(lost_name), "{order:?} {steps:?}");
            if unchanged || order.clear_first { assert_eq!(kept, 0, "{order:?} {steps:?}"); }
        }
    }
}

#[test]
fn only_a_restore_outlasts_a_clear_in_every_short_sequence() {
    std::thread::scope(|scope| for bits in 0..8 {
        let [held, shared_archived, clear_first] = [1, 2, 4].map(|bit| bits & bit != 0);
        let lost_request = (held ^ shared_archived ^ clear_first).then_some(3);
        scope.spawn(move || every_short_sequence(Order { held, shared_archived, clear_first, single: shared_archived ^ clear_first, lost_request }));
    });
}

#[test]
fn a_remote_clear_keeps_the_unsent_name_or_url_until_dismissed() {
    for rename in [true, false] {
        let mut s = Scene::new(Row::Tab, false);
        let row = s.row.clone();
        s.world.macs[1].edit(|w| w.archive_item(&row).unwrap());
        s.clear(false);
        s.world.send(1);
        let url = if rename { "https://first.test" } else { "https://edited.test/" };
        s.world.macs[0].edit(|w| if rename {
            w.rename_tab(&row, "Edited").unwrap()
        } else {
            w.set_tab_url(&row, url).unwrap()
        });
        s.world.reopen(0);
        s.world.settle().unwrap();
        assert_eq!(s.kept(), [0; 2]);
        s.world.reopen(0);
        s.world.receive(0).unwrap();
        s.world.macs[0].store().with_replica(|r| {
            assert!(matches!(r.notices(), [Notice::RestoreDiscarded {
                key, title, url: Some(saved), reason: RestoreLoss::RemoteDeletion,
            }] if key.id == row && saved == url && (!rename || title == "Edited")), "{:?}", r.notices());
            r.dismiss_restores(r.restore_offset(), 1)
        }).unwrap();
        s.world.reopen(0);
        s.world.receive(0).unwrap();
        assert!(s.lost().is_empty());
        assert!(s.world.macs[1].store().with_replica(|r| Ok(r.notices().is_empty())).unwrap());
    }
}
