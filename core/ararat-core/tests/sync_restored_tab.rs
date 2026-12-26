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

    fn lost(&self) -> Vec<Id> {
        let mut lost = self.world.macs[0].store().with_replica(|r| Ok(r.notices().iter().filter_map(|n| match n {
            Notice::RestoreDiscarded { key, reason: RestoreLoss::RemoteDeletion, .. } => Some(key.id.clone()),
            _ => None,
        }).collect::<Vec<_>>())).unwrap();
        lost.sort();
        lost
    }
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
