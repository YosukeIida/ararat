mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{model::ItemKind, sync::replica::Limit};
use sync_world::*;

fn long_url() -> String {
    format!("https://big.test/{}", "x".repeat(1_049_000))
}

fn assert_final(world: &World) {
    for mac in &world.macs {
        let pending = mac.store().replica_pending().unwrap();
        assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
        assert_eq!(mac.store().with_replica(|r| Ok(r.pending())).unwrap(), 0);
    }
    assert!(world.macs[0].shared() == world.macs[1].shared());
}

#[test]
fn review_held_child_of_a_new_folder() {
    for held in ["first", "moved"] {
        let mut world = World::new(2);
        let first = world.macs[0].open_tab("https://first.test");
        let moved = world.macs[0].open_tab("https://moved.test");
        let sibling = world.macs[0].open_tab("https://sibling.test");
        world.converge().unwrap();
        let target = if held == "first" { &first } else { &moved };
        world.macs[0].edit(|w| w.set_tab_url(target, &long_url()).unwrap());
        world.macs[0].edit(|w| {
            w.create_folder("folder", "Folder", "home:pinned", 0, std::slice::from_ref(&first))
                .unwrap()
        });
        world.macs[0].edit(|w| w.move_item(&moved, "folder", 0, false).unwrap());
        world.macs[0].edit(|w| w.move_item(&sibling, "folder", 0, false).unwrap());
        world.settle().unwrap();
        let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.limit, Some(Limit::Oversized));
        assert_eq!(status.pending.sealed, 0);
        assert_eq!(status.pending.edits, 2);
        let peer = &world.macs[1].workspace;
        assert!(peer.items.contains_key("folder"));
        assert_eq!(peer.items["folder"].membership.parent.as_deref(), Some("home:pinned"));
        assert_eq!(peer.items[&sibling].membership.parent.as_deref(), Some("folder"));
        let other = if held == "first" { &moved } else { &first };
        assert_eq!(peer.items[other].membership.parent.as_deref(), Some("folder"));
        assert_eq!(peer.items[target].membership.parent.as_deref(), Some("home:today"));
        for (index, mac) in world.macs.iter().enumerate() {
            assert_eq!(mac.workspace.items["folder"].title.as_deref(), Some("Folder"));
            assert_eq!(
                mac.workspace.items[target].membership.parent.as_deref(),
                Some(if index == 0 { "folder" } else { "home:today" })
            );
            assert_eq!(mac.workspace.items[other].membership.parent.as_deref(), Some("folder"));
            assert_eq!(mac.workspace.items[&sibling].membership.parent.as_deref(), Some("folder"));
        }
        world.macs[0].edit(|w| w.set_tab_url(target, "https://short.test").unwrap());
        world.converge().unwrap();
        assert_final(&world);
        let (first_url, moved_url) = if held == "first" {
            ("https://short.test", "https://moved.test")
        } else {
            ("https://first.test", "https://short.test")
        };
        for mac in &world.macs {
            assert_eq!(mac.workspace.items["folder"].title.as_deref(), Some("Folder"));
            assert_eq!(mac.workspace.items["folder"].membership.parent.as_deref(), Some("home:pinned"));
            for id in [&first, &moved, &sibling] {
                let item = &mac.workspace.items[id];
                assert_eq!(item.membership.parent.as_deref(), Some("folder"));
            }
            assert!(matches!(&mac.workspace.items[&first].kind, ItemKind::Tab { url, .. } if url == first_url));
            assert!(matches!(&mac.workspace.items[&moved].kind, ItemKind::Tab { url, .. } if url == moved_url));
            assert!(matches!(&mac.workspace.items[&sibling].kind, ItemKind::Tab { url, .. } if url == "https://sibling.test"));
        }
    }
}

#[test]
fn deleting_a_folder_waits_for_the_move_out_but_not_the_reverse() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| {
        w.create_folder("folder", "Folder", "home:pinned", 0, &[tab.clone()])
            .unwrap()
    });
    world.converge().unwrap();
    world.macs[0].edit(|w| w.set_tab_url(&tab, &long_url()).unwrap());
    world.macs[0].edit(|w| w.move_item(&tab, "home:pinned", 0, false).unwrap());
    world.macs[0].edit(|w| w.delete_folder("folder").unwrap());
    world.settle().unwrap();
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!(status.pending.sealed, 0);
    assert_eq!(status.pending.edits, 3);
    let peer = &world.macs[1].workspace;
    assert!(peer.items.contains_key("folder"));
    assert_eq!(peer.items[&tab].membership.parent.as_deref(), Some("folder"));
    assert!(matches!(&peer.items[&tab].kind, ItemKind::Tab { url, .. } if url == "https://shared.test"));
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    world.converge().unwrap();
    assert_final(&world);
    for mac in &world.macs {
        assert!(!mac.workspace.items.contains_key("folder"));
        let item = &mac.workspace.items[&tab];
        assert_eq!(item.membership.parent.as_deref(), Some("home:pinned"));
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://short.test"));
    }

    let mut world = World::new(2);
    let moved = world.macs[0].open_tab("https://moved.test");
    let extra = world.macs[0].open_tab("https://extra.test");
    world.macs[0].edit(|w| w.move_item(&moved, "home:pinned", 0, false).unwrap());
    world.macs[0].edit(|w| w.move_item(&extra, "home:pinned", 1, false).unwrap());
    world.macs[0].edit(|w| {
        w.create_folder("folder", "Folder", "home:pinned", 0, &[moved.clone(), extra.clone()])
            .unwrap()
    });
    world.converge().unwrap();
    world.macs[0].edit(|w| w.set_tab_url(&extra, &long_url()).unwrap());
    world.macs[0].edit(|w| w.move_item(&moved, "home:pinned", 0, false).unwrap());
    world.macs[0].edit(|w| w.delete_folder("folder").unwrap());
    world.settle().unwrap();
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!(status.pending.sealed, 0);
    assert_eq!(status.pending.edits, 2);
    let peer = &world.macs[1].workspace;
    assert!(peer.items.contains_key("folder"));
    assert_eq!(peer.items[&moved].membership.parent.as_deref(), Some("home:pinned"));
    assert_eq!(peer.items[&extra].membership.parent.as_deref(), Some("folder"));
    assert!(matches!(&peer.items[&moved].kind, ItemKind::Tab { url, .. } if url == "https://moved.test"));
    assert!(matches!(&peer.items[&extra].kind, ItemKind::Tab { url, .. } if url == "https://extra.test"));
    assert!(world.macs[0].workspace.is_archived(&extra));
    assert_eq!(world.macs[0].workspace.items[&moved].membership.parent.as_deref(), Some("home:pinned"));
    assert!(world.macs[0].workspace.items.contains_key(&extra));
}

#[test]
fn deleted_tab_with_a_held_title() {
    check_deleted_tab(Deletion::Title);
}

#[test]
fn deleted_tab_with_a_held_url() {
    check_deleted_tab(Deletion::Url);
}

#[test]
fn deleted_and_restored_tab_with_a_held_title() {
    check_deleted_tab(Deletion::RestoreTitle);
}

#[test]
fn deleted_and_restored_tab_with_a_held_url() {
    check_deleted_tab(Deletion::RestoreUrl);
}

#[test]
fn deleted_split_pane_with_a_held_title() {
    check_deleted_tab(Deletion::Split);
}

#[test]
fn deleted_folder_with_a_held_title() {
    check_deleted_tab(Deletion::Folder);
}

#[test]
fn deleted_tab_leaves_the_other_hold_alone() {
    check_deleted_tab(Deletion::TwoHolds);
}

#[derive(PartialEq)]
enum Deletion {
    Title,
    Url,
    RestoreTitle,
    RestoreUrl,
    Split,
    Folder,
    TwoHolds,
}

fn check_deleted_tab(case: Deletion) {
    use ararat_core::model::{Hlc, SplitSide};
    use ararat_core::sync::records::ItemBody;
    use ararat_core::sync::replica::{Notice, RestoreLoss};
    use ararat_core::sync::wire::{Key, Operation, Verb, hex};

    let restored = matches!(case, Deletion::RestoreTitle | Deletion::RestoreUrl);
    let edit_url = matches!(case, Deletion::Url | Deletion::RestoreUrl);
    let two = case == Deletion::TwoHolds;
    let mut world = World::with_members(3, 2);
    let mac = &mut world.macs[0];
    let id = mac.open_tab("https://deleted.test");
    if case == Deletion::Split {
        let sibling = mac.open_tab("https://pane.test");
        mac.edit(|w| w.make_split(&id, &sibling, SplitSide::Left).unwrap().0);
    }
    if case == Deletion::Folder {
        mac.edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, std::slice::from_ref(&id)).unwrap());
    }
    let other = mac.open_tab("https://other.test");
    world.converge().unwrap();
    let key = Key::v1("item", &id);
    let mut original: ItemBody = serde_json::from_slice(&world.macs[0].shared()[&key]).unwrap();
    let long = long_url();
    if edit_url {
        world.macs[0].edit(|w| w.set_tab_url(&id, &long).unwrap());
    } else {
        world.macs[0].edit(|w| w.rename_tab(&id, &long).unwrap());
    }
    if two {
        world.macs[0].edit(|w| w.rename_tab(&other, &long).unwrap());
    }
    world.settle().unwrap();
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, if two { 2 } else { 1 });
    world.reopen(0);
    let mut deletes = vec![Operation { key: key.clone(), verb: Verb::Delete, body: None }];
    if case == Deletion::Folder {
        deletes.push(Operation { key: Key::v1("item", "folder"), verb: Verb::Delete, body: None });
    }
    world.publish_as(C, &[A, B, C], deletes);
    if restored {
        world.clock += 10;
        original.membership.hlc = Hlc { millis: world.clock, counter: 0, node: hex(&device(&C)) };
        let body = Some(serde_json::to_vec(&original).unwrap());
        world.publish_as(C, &[A, B, C], vec![Operation { key: key.clone(), verb: Verb::Restore, body }]);
    }
    world.receive(0).unwrap();
    world.reopen(0);
    world.settle().unwrap();
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, u64::from(two));
    for mac in &world.macs {
        assert_eq!(mac.workspace.items.contains_key(&id), restored);
        if restored {
            let item = &mac.workspace.items[&id];
            assert!(item.title.is_none());
            assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://deleted.test"));
        }
    }
    assert!(world.macs[0].store().with_replica(|r| Ok(matches!(r.notices(),
        [Notice::RestoreDiscarded { key: k, title, url: Some(url), reason: RestoreLoss::RemoteDeletion }]
            if k == &key && (if edit_url { url } else { title }) == &long
    ))).unwrap());
    if two {
        assert!(world.macs[0].workspace.items[&other].title.as_ref() == Some(&long));
    }
    let target = if restored { &id } else { &other };
    if restored || two {
        world.macs[0].edit(|w| w.rename_tab(target, "Fits").unwrap());
    }
    world.converge().unwrap();
    if restored || two {
        assert_eq!(world.macs[1].workspace.items[target].title.as_deref(), Some("Fits"));
    }
}

mod generations {
    use super::sync_world::*;
    use ararat_core::model::{ItemKind, Op, Record, Workspace};

    fn long() -> String {
        "x".repeat(1_049_000)
    }

    fn put(item: &ararat_core::model::Item) -> impl FnOnce(&mut Workspace) -> Vec<Op> + use<> {
        let op = Op::Put(Record::Item(item.clone()));
        move |w| {
            w.apply(&op);
            vec![op]
        }
    }

    #[test]
    fn importing_the_same_live_item_elsewhere_keeps_the_held_title() {
        for folder in [false, true] {
            let mut world = World::with_members(3, 2);
            world.edit_as(C, &[A, B, C], |w| w.show_space("w", "home").unwrap());
            let seed = world.macs[0].open_tab("https://seed.test");
            let mut item = world.macs[0].workspace.items[&seed].clone();
            item.id = "imported".into();
            if folder {
                item.kind = ItemKind::Folder;
                item.membership.parent = Some("home:pinned".into());
            }
            world.macs[0].edit(put(&item));
            world.converge().unwrap();
            world.macs[0].edit(|w| if folder { w.rename_folder("imported", &long()) } else { w.rename_tab("imported", &long()) }.unwrap());
            world.settle().unwrap();
            world.edit_as(C, &[A, B, C], put(&item));
            world.settle().unwrap();
            assert!(world.macs[0].workspace.items["imported"].title.as_ref() == Some(&long()), "folder={folder}: live item lost its held title");
            assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 1);
            assert!(world.macs[0].store().with_replica(|r| Ok(r.notices().is_empty())).unwrap());
            world.macs[0].edit(|w| if folder { w.rename_folder("imported", "Fits") } else { w.rename_tab("imported", "Fits") }.unwrap());
            world.converge().unwrap();
            assert_eq!(world.macs[1].workspace.items["imported"].title.as_deref(), Some("Fits"));
        }
    }

    #[test]
    fn a_discarded_folder_name_is_reported() {
        for recreate in [false, true] {
            let mut world = World::with_members(3, 2);
            world.macs[0].edit(|w| w.create_folder("little", "Little", "home:pinned", 0, &[]).unwrap());
            world.macs[0].open_tab("https://other.test");
            world.converge().unwrap();
            world.macs[0].edit(|w| w.rename_folder("little", &long()).unwrap());
            world.settle().unwrap();
            let item = world.macs[1].workspace.items["little"].clone();
            world.edit_as(C, &[A, B, C], |w| w.show_space("w", "home").unwrap());
            world.edit_as(C, &[A, B, C], |w| w.delete_folder("little").unwrap());
            if recreate {
                world.edit_as(C, &[A, B, C], put(&item));
            }
            world.converge().unwrap();
            assert_eq!(world.macs[0].workspace.items.contains_key("little"), recreate);
            assert_eq!(world.macs[0].store().with_replica(|r| Ok(r.notices().len())).unwrap(), 1, "recreate={recreate}");
        }
    }
}

#[test]
fn held_open_title_after_restart() {
    check_open_title(true);
}

#[test]
fn held_open_title_while_running() {
    check_open_title(false);
}

fn check_open_title(restart: bool) {
    use ararat_core::sync::replica::{Notice, RestoreLoss};

    let (mut world, tab) = World::with_shared_tab();
    let title = "あ".repeat(350_000);
    world.macs[0].edit(|w| w.rename_tab(&tab, &title).unwrap());
    world.settle().unwrap();
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 1);
    if restart { world.macs[0].store = None; }
    world.macs[1].edit(|w| w.archive_item(&tab).unwrap());
    world.send(1);
    assert!(world.macs[1].store().queue_replica_clear("w".into(), [tab.clone()].into(), true).unwrap());
    world.send(1);
    if restart {
        world.reopen(0);
        world.macs[0].edit(|w| w.select_item("w", &tab).unwrap());
    }
    world.receive(0).unwrap();
    world.settle().unwrap();
    let mac = &world.macs[0];
    let copies: Vec<_> = mac.workspace.items.values().filter(|item|
        matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://shared.test")).collect();
    assert_eq!(copies.len(), 1);
    assert_ne!(copies[0].id, tab);
    assert_eq!(mac.workspace.selected("w"), Some(copies[0].id.as_str()));
    assert!(copies[0].title.is_none());
    assert!(mac.store().with_replica(|r| Ok(matches!(r.notices(),
        [Notice::RestoreDiscarded { key, title: lost, reason: RestoreLoss::RemoteDeletion, .. }]
            if key.id == tab && lost == &title
    ))).unwrap());
    assert_final(&world);
}
