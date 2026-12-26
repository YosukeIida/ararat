mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Op, Record},
    sync::wire::{Key, Operation, Verb},
};
use sync_world::*;

fn settle(world: &mut World) {
    world.settle().unwrap();
    for mac in &world.macs {
        let pending = mac.store().replica_pending().unwrap();
        assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
    }
    assert!(world.macs[0].shared() == world.macs[1].shared());
}

#[test]
fn an_ext_item_row_follows_its_parent_generation() {
    let mut world = World::with_members(3, 2);
    let tab = world.macs[0].open_tab("https://later.test");
    world.macs[0].edit(|workspace| {
        workspace
            .create_folder("folder", "Folder", "home:pinned", 0, &[])
            .unwrap()
    });
    settle(&mut world);
    let key = Key::v1("ext_item_note", &tab);
    let note = br#"{ "note" : "later", "order": 1.00 }"#.to_vec();
    world.publish_as(
        C,
        &[A, B, C],
        vec![Operation {
            key: key.clone(),
            verb: Verb::Put,
            body: Some(note.clone()),
        }],
    );
    settle(&mut world);
    let kept = |world: &World, archived: bool| {
        for mac in &world.macs {
            assert_eq!(mac.shared().get(&key), Some(&note));
            assert_eq!(mac.workspace.is_archived(&tab), archived);
        }
    };
    kept(&world, false);
    world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Renamed").unwrap());
    settle(&mut world);
    kept(&world, false);
    world.macs[0].edit(|workspace| workspace.move_item(&tab, "folder", 0, false).unwrap());
    settle(&mut world);
    kept(&world, false);
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tab].membership.parent.as_deref(), Some("folder"));
    }
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    settle(&mut world);
    kept(&world, true);
    world.macs[0].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
    settle(&mut world);
    kept(&world, false);
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Renamed"));
    }
    let original = world.macs[0].workspace.items[&tab].clone();
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.macs[0].edit(|workspace| workspace.delete_archive_item(&tab).unwrap());
    settle(&mut world);
    for mac in &world.macs {
        assert!(!mac.workspace.items.contains_key(&tab));
        assert!(!mac.shared().contains_key(&key));
    }
    world.macs[0].edit(|workspace| {
        let op = Op::Put(Record::Item(original.clone()));
        workspace.apply(&op);
        vec![op]
    });
    settle(&mut world);
    for mac in &world.macs {
        assert!(mac.workspace.items.contains_key(&tab));
        assert!(!mac.shared().contains_key(&key));
    }
}
