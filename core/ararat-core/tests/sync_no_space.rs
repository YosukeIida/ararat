mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::model::SplitSide;
use sync_world::World;

#[test]
fn concurrent_last_deletions_keep_every_archive_row_through_restart_and_concurrent_creation() {
    let mut world = World::with_shared_spaces(&["other"]);
    let mac = &mut world.macs[0];
    let tab = mac.open_tab("https://tab.test");
    let pin = mac.open_tab("https://pin.test");
    mac.edit(|w| w.move_item(&pin, "home:pinned", 0, false).unwrap());
    let favorite = mac.open_tab("https://favorite.test");
    mac.edit(|w| w.move_item(&favorite, "home:favorites", 0, false).unwrap());
    let left = mac.open_tab("https://left.test");
    let right = mac.open_tab("https://right.test");
    let mut split = String::new();
    mac.edit(|w| {
        let (ops, change) = w.make_split(&left, &right, SplitSide::Right).unwrap();
        split = change.split;
        ops
    });
    world.converge().unwrap();
    world.macs[0].edit(|w| w.delete_space("home").unwrap());
    world.macs[1].edit(|w| w.delete_space("other").unwrap());
    world.sign_without_seeing_each_other([1, 0]);
    world.converge().unwrap();
    let rows = [&tab, &pin, &favorite, &split];
    for index in 0..2 {
        world.reopen(index);
        let w = &world.macs[index].workspace;
        assert!(w.spaces.is_empty());
        assert_eq!(w.archive().len(), rows.len());
        assert!(rows.iter().all(|id| w.is_archived(id)));
    }
    for (mac, id) in world.macs.iter_mut().zip(["a", "b"]) {
        mac.edit(|w| w.create_space("w", "Next", id).unwrap());
    }
    world.sign_without_seeing_each_other([0, 1]);
    world.converge().unwrap();
    for id in rows {
        world.macs[0].edit(|w| w.restore_item("w", id).unwrap());
    }
    world.converge().unwrap();
    for (mac, id) in world.macs.iter().zip(["a", "b"]) {
        let w = &mac.workspace;
        assert_eq!(w.spaces.len(), 2);
        assert_eq!(w.shown_space("w"), Some(id));
        assert!(w.archive().is_empty());
        assert_eq!(w.children(&split).len(), 2);
        for row in rows {
            assert!(matches!(w.items[row].membership.parent.as_deref(), Some("a:today" | "b:today")));
        }
    }
}

#[test]
fn a_tab_opened_while_the_other_mac_deletes_its_space_waits_in_the_archive() {
    for last in [false, true] {
        for deletion_first in [false, true] {
            let mut world = World::with_shared_spaces(&["other"]);
            world.macs[0].edit(|w| w.delete_space("home").unwrap());
            if last {
                world.macs[1].edit(|w| w.delete_space("other").unwrap());
            }
            let tab = world.macs[1].open_tab("https://new.test");
            let order = if deletion_first { [0, 1] } else { [1, 0] };
            world.sign_without_seeing_each_other(order);
            world.converge().unwrap();
            for index in [0, 1] {
                world.reopen(index);
                let w = &world.macs[index].workspace;
                assert_eq!(w.spaces.len(), usize::from(!last));
                assert!(w.is_archived(&tab), "last {last}, deletion first {deletion_first}");
                assert_eq!(w.archive().len(), 1);
            }
            let wanted = if last { "next" } else { "other" };
            if last {
                world.macs[0].edit(|w| w.create_space("w", "Next", wanted).unwrap());
                world.converge().unwrap();
            }
            world.macs[1].edit(|w| w.restore_item("w", &tab).unwrap());
            world.converge().unwrap();
            for mac in &world.macs {
                assert!(!mac.workspace.is_archived(&tab));
                assert_eq!(mac.workspace.space_of(&tab).unwrap().id, wanted);
            }
        }
    }
}
