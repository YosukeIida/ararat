mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Id, ItemKind, Profile, SplitSide, Theme},
    routing::Destination,
    sync::{records, records::Body, wire::*},
};

use sync_world::*;

fn parent(mac: &Mac, id: &str) -> Option<Id> {
    mac.workspace.items[id].membership.parent.clone()
}

fn shared_parent(mac: &Mac, id: &str) -> Option<Id> {
    let key = Key::v1("item", id);
    match records::parse(&key, &mac.shared()[&key]).unwrap() {
        Some(Body::Item(item)) => item.membership.parent,
        _ => unreachable!(),
    }
}

fn assert_shown_at_the_shared_place(world: &World, ids: &[&str]) {
    for mac in &world.macs {
        for id in ids {
            assert_eq!(parent(mac, id), shared_parent(mac, id), "{id}");
            assert!(!mac.workspace.is_archived(id), "{id}");
            assert!(mac.workspace.space_of(id).is_some(), "{id}");
        }
    }
    for id in ids {
        assert_eq!(parent(&world.macs[0], id), parent(&world.macs[1], id));
    }
}

fn assert_archived_at_the_shared_place(world: &World, ids: &[&str]) {
    for mac in &world.macs {
        for id in ids {
            assert!(mac.workspace.is_archived(id), "{id}");
            assert!(mac.workspace.items.contains_key(*id), "{id}");
        }
    }
    for id in ids {
        assert_eq!(parent(&world.macs[0], id), parent(&world.macs[1], id));
        assert_eq!(
            shared_parent(&world.macs[0], id),
            shared_parent(&world.macs[1], id)
        );
    }
}

fn nested_folders_in_a_deleted_space() -> World {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[1].edit(|workspace| {
        let mut ops = workspace
            .create_folder("outer", "Outer", "trip:pinned", 0, &[])
            .unwrap();
        ops.extend(
            workspace
                .create_folder("middle", "Middle", "outer", 0, &[])
                .unwrap(),
        );
        ops
    });
    world.send(1);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world
}

#[test]
fn a_folder_made_under_a_grandparent_without_a_place_shares_where_it_is_shown() {
    let mut world = nested_folders_in_a_deleted_space();
    world.macs[1].edit(|workspace| {
        workspace
            .create_folder("inner", "Inner", "middle", 0, &[])
            .unwrap()
    });
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &["inner", "middle", "outer"]);
    assert_eq!(shared_parent(&world.macs[0], "inner"), None);
    assert_eq!(shared_parent(&world.macs[0], "middle").as_deref(), Some("outer"));
}

#[test]
fn a_tab_moved_under_a_grandparent_without_a_place_shares_where_it_is_shown() {
    let mut world = nested_folders_in_a_deleted_space();
    let tab = world.macs[1].open_tab("https://moved.test");
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "middle", 0, false).unwrap());
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &[&tab, "middle", "outer"]);
    assert_eq!(
        shared_parent(&world.macs[0], &tab).as_deref(),
        Some("home:today")
    );
}

#[test]
fn a_tab_moved_into_a_deleted_space_returns_to_the_space_it_came_from() {
    let mut world = World::with_shared_spaces(&["second", "trip"]);
    world.macs[1].edit(|workspace| workspace.show_space("w", "second").unwrap());
    let tab = world.macs[1].open_tab("https://moved.test");
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "trip:pinned", 0, false).unwrap());
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &[&tab]);
}

#[test]
fn both_macs_placing_under_the_same_folder_at_once_end_with_one_tree() {
    let mut world = World::new(3);
    world.macs[0].edit(|workspace| workspace.create_space("w", "Trip", "trip").unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|workspace| {
        let mut ops = workspace
            .create_folder("outer", "Outer", "trip:pinned", 0, &[])
            .unwrap();
        ops.extend(
            workspace
                .create_folder("middle", "Middle", "outer", 0, &[])
                .unwrap(),
        );
        ops
    });
    world.send(0);
    world.receive(1).unwrap();
    world.macs[2].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(2);
    for (index, id) in ["from-0", "from-1"].into_iter().enumerate() {
        world.macs[index]
            .edit(|workspace| workspace.create_folder(id, id, "middle", 0, &[]).unwrap());
    }
    world.receive(0).unwrap();
    world.receive(1).unwrap();
    world.upload(0, Delivery::Acknowledged).unwrap();
    world.upload(1, Delivery::Acknowledged).unwrap();
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &["from-0", "from-1", "middle", "outer"]);
}

#[test]
fn a_folder_made_inside_a_cycle_shares_where_it_is_shown() {
    let mut world = World::new(2);
    world.macs[0].edit(|workspace| {
        let mut ops = workspace
            .create_folder("a", "A", "home:pinned", 0, &[])
            .unwrap();
        ops.extend(
            workspace
                .create_folder("b", "B", "home:pinned", 1, &[])
                .unwrap(),
        );
        ops
    });
    world.settle().unwrap();
    for (index, (id, into)) in [("a", "b"), ("b", "a")].into_iter().enumerate() {
        let made = format!("from-{index}");
        world.macs[index].edit(|workspace| workspace.move_item(id, into, 0, false).unwrap());
        world.macs[index]
            .edit(|workspace| workspace.create_folder(&made, &made, "a", 0, &[]).unwrap());
    }
    world.sign_without_seeing_each_other([0, 1]);
    for index in [0, 1] {
        world.receive(index).unwrap();
        let mac = &world.macs[index];
        assert_eq!(shared_parent(mac, "a").as_deref(), Some("home:pinned"));
        assert_eq!(shared_parent(mac, "b").as_deref(), Some("a"));
    }
    for (index, id) in ["again-0", "again-1"].into_iter().enumerate() {
        world.macs[index].edit(|w| w.create_folder(id, id, "b", 0, &[]).unwrap());
    }
    world.sign_without_seeing_each_other([1, 0]);
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["from-0", "from-1", "again-0", "again-1", "a", "b"]);
}
#[test]
fn a_pane_added_to_a_split_without_a_place_shares_where_it_is_shown() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[1].edit(|workspace| workspace.show_space("w", "trip").unwrap());
    let [left, right, third] =
        ["l", "r", "t"].map(|name| world.macs[1].open_tab(&format!("https://{name}.test")));
    let mut split = Id::new();
    world.macs[1].edit(|workspace| {
        let (ops, change) = workspace
            .make_split(&left, &right, SplitSide::Right)
            .unwrap();
        split = change.split;
        ops
    });
    world.send(1);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| {
        workspace
            .make_split(&third, &left, SplitSide::Right)
            .unwrap()
            .0
    });
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &[&left, &right, &third, &split]);
    assert_eq!(
        shared_parent(&world.macs[0], &third).as_deref(),
        Some("trip:today")
    );
}

#[test]
fn a_new_split_in_a_folder_archived_on_the_other_mac_keeps_its_new_panes() {
    for pane_sorts_first in [false, true] {
        let (mut world, split, panes) = loop {
            let mut world = World::with_shared_spaces(&["trip"]);
            world.macs[1].edit(|workspace| workspace.show_space("w", "trip").unwrap());
            let tab = world.macs[1].open_tab("https://shared.test");
            world.macs[1].edit(|workspace| {
                workspace
                    .create_folder("f", "F", "trip:pinned", 0, &[tab.clone()])
                    .unwrap()
            });
            world.settle().unwrap();
            let before: Vec<_> = world.macs[1].workspace.items.keys().cloned().collect();
            for _ in 0..2 {
                world.macs[1]
                    .edit(|workspace| workspace.add_split_pane(&tab, SplitSide::Right).unwrap().0);
            }
            let split = parent(&world.macs[1], &tab).unwrap();
            let panes: Vec<_> = world.macs[1]
                .workspace
                .items
                .keys()
                .filter(|id| !before.contains(id) && **id != split)
                .cloned()
                .collect();
            assert_eq!(panes.len(), 2);
            if panes.iter().all(|pane| (*pane < split) == pane_sorts_first) {
                break (world, split, panes);
            }
        };
        world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
        world.send(0);
        world.assert_both_still_send();
        assert_archived_at_the_shared_place(&world, &[&split, &panes[0], &panes[1]]);
        for mac in &world.macs {
            for pane in &panes {
                assert_eq!(parent(mac, pane), Some(split.clone()), "{pane_sorts_first}");
            }
        }
    }
}

#[test]
fn a_new_pane_of_a_split_archived_on_the_other_mac_is_shown_in_today() {
    for archived_here_too in [false, true] {
        let mut world = World::new(2);
        let [left, right] =
            ["l", "r"].map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        let mut split = Id::new();
        world.macs[0].edit(|workspace| {
            let (ops, change) = workspace
                .make_split(&left, &right, SplitSide::Right)
                .unwrap();
            split = change.split;
            ops
        });
        world.settle().unwrap();
        world.macs[0].edit(|workspace| workspace.archive_item(&split).unwrap());
        world.send(0);
        let before: Vec<_> = world.macs[1].workspace.items.keys().cloned().collect();
        world.macs[1]
            .edit(|workspace| workspace.add_split_pane(&left, SplitSide::Right).unwrap().0);
        let added = world.macs[1]
            .workspace
            .items
            .keys()
            .find(|id| !before.contains(id))
            .unwrap()
            .clone();
        if archived_here_too {
            world.macs[1].edit(|workspace| workspace.archive_item(&split).unwrap());
        }
        world.assert_both_still_send();
        for mac in &world.macs {
            assert!(mac.workspace.is_archived(&split));
            assert_eq!(mac.workspace.is_archived(&added), archived_here_too);
        }
        if !archived_here_too {
            assert_shown_at_the_shared_place(&world, &[&added]);
        }
    }
}

#[test]
fn renaming_receiving_and_launching_never_share_a_repaired_place() {
    let mut world = nested_folders_in_a_deleted_space();
    world.settle().unwrap();
    world.macs[1].edit(|workspace| workspace.rename_folder("outer", "Renamed").unwrap());
    world.settle().unwrap();
    world.reopen(1);
    assert!(!world.sync(1).unwrap());
    for mac in &world.macs {
        assert_eq!(shared_parent(mac, "outer").as_deref(), Some("trip:pinned"));
        assert_eq!(
            mac.workspace.items["outer"].title.as_deref(),
            Some("Renamed")
        );
    }
}

#[test]
fn a_tab_put_in_a_deleted_folder_arrives_without_the_folder() {
    let mut world = World::new(2);
    world.macs[0].edit(|workspace| {
        workspace
            .create_folder("gone", "Gone", "home:pinned", 0, &[])
            .unwrap()
    });
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.delete_folder("gone").unwrap());
    world.send(0);
    let tab = world.macs[1].open_tab("https://kept.test");
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "gone", 0, false).unwrap());
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &[&tab]);
    for mac in &world.macs {
        assert_eq!(parent(mac, &tab).as_deref(), Some("home:today"));
        assert!(!mac.workspace.items.contains_key("gone"));
    }
}

#[test]
fn a_group_made_in_a_profile_deleted_before_the_send_reaches_the_archive() {
    for folder in [false, true] {
        let mut world = World::new(2);
        world.macs[0].edit(|workspace| {
            let ops = workspace
                .create_space_in_profile_ops("Work", "work", SECOND)
                .unwrap();
            for op in &ops {
                workspace.apply(op);
            }
            ops
        });
        world.macs[0].edit(|workspace| workspace.show_space("w", "work").unwrap());
        world.settle().unwrap();
        let [one, two] =
            ["1", "2"].map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        world.macs[0].edit(|workspace| {
            if folder {
                workspace
                    .create_folder("f", "F", "work:pinned", 0, &[one.clone(), two.clone()])
                    .unwrap()
            } else {
                workspace
                    .make_split(&one, &two, SplitSide::Right)
                    .unwrap()
                    .0
            }
        });
        world.delete_second_profile(0).unwrap();
        world.assert_both_still_send();
        for mac in &world.macs {
            for tab in [&one, &two] {
                assert!(mac.workspace.is_archived(tab));
                let key = Key::v1("item", tab);
                let Some(Body::Item(item)) = records::parse(&key, &mac.shared()[&key]).unwrap()
                else {
                    unreachable!()
                };
                assert_eq!(item.profile, hex(&SECOND_ID.0));
            }
        }
    }
}

#[test]
fn a_rule_for_a_profile_deleted_on_the_other_mac_is_dropped() {
    let mut world = World::new(2);
    world.delete_second_profile(0).unwrap();
    world.send(0);
    world.macs[1].edit(|workspace| {
        let little = Destination::LittleWindow(Profile::from_directory(SECOND));
        let added = rule(workspace, "mine".into(), &little);
        workspace.add_rule(added).unwrap()
    });
    world.assert_both_still_send();
    for mac in &world.macs {
        assert!(!mac.shared().contains_key(&Key::v1("routing_rule", "mine")));
        assert!(!mac.workspace.routing_rules.contains_key("mine"));
    }
}

#[test]
fn a_selected_page_deleted_on_the_other_mac_is_made_again_after_its_edit_is_dropped() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[1].edit(|workspace| workspace.select_item("w", &tab).unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.macs[0].edit(|workspace| workspace.delete_archive_item(&tab).unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
    world.settle().unwrap();
    for mac in &world.macs {
        assert!(!mac.workspace.items.contains_key(&tab));
        let again: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|item| {
                matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://shared.test")
            })
            .collect();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].title.as_deref(), Some("Mine"));
        assert!(!mac.workspace.is_archived(&again[0].id));
    }
    world.assert_both_still_send();
}

#[test]
fn edits_made_while_a_signed_move_is_unconfirmed_survive_it() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "home:pinned", 0, false).unwrap());
    world.sync_with(1, Delivery::LostReceipt).unwrap();
    world.macs[1].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
    world.macs[0].edit(|workspace| workspace.set_tab_url(&tab, "https://theirs.test").unwrap());
    world.settle().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&tab];
        assert_eq!(item.membership.parent.as_deref(), Some("home:pinned"));
        assert_eq!(item.title.as_deref(), Some("Mine"));
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://theirs.test"));
    }
    world.assert_both_still_send();
}

#[test]
fn a_split_recovered_archived_and_restored_before_the_send_keeps_its_panes() {
    for shared_before in [false, true] {
        let mut world = World::new(2);
        let [left, right] =
            ["l", "r"].map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        let mut split = Id::new();
        let mut make = |world: &mut World| {
            world.macs[0].edit(|workspace| {
                let (ops, change) = workspace
                    .make_split(&left, &right, SplitSide::Right)
                    .unwrap();
                split = change.split;
                ops
            });
        };
        if shared_before {
            make(&mut world);
            world.settle().unwrap();
            world.reopen_without_pins(0);
        } else {
            world.settle().unwrap();
            world.reopen_without_pins(0);
            make(&mut world);
        }
        let before: Vec<_> = world.macs[0].workspace.items.keys().cloned().collect();
        world.macs[0]
            .edit(|workspace| workspace.add_split_pane(&left, SplitSide::Right).unwrap().0);
        let added = world.macs[0]
            .workspace
            .items
            .keys()
            .find(|id| !before.contains(id))
            .unwrap()
            .clone();
        world.macs[0].edit(|workspace| workspace.archive_item(&split).unwrap());
        world.reopen(0);
        world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
        world.macs[0].edit(|workspace| workspace.restore_item("w", &split).unwrap());
        world.assert_both_still_send();
        assert_shown_at_the_shared_place(&world, &[&left, &right, &added, &split]);
        for mac in &world.macs {
            for pane in [&left, &right, &added] {
                assert_eq!(parent(mac, pane), Some(split.clone()), "{shared_before}");
            }
        }
    }
}

fn made_in_the_only_space_deleted_on_the_other_mac() -> (World, Id) {
    let mut world = World::new(2);
    world.macs[0].edit(|workspace| {
        let ops = workspace
            .create_space_in_profile_ops("Work", "work", SECOND)
            .unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        ops
    });
    world.settle().unwrap();
    world.macs[1].edit(|workspace| workspace.show_space("w", "work").unwrap());
    let tab = world.macs[1].open_tab("https://inside.test");
    world.macs[1].edit(|workspace| {
        workspace
            .create_folder("f", "F", "work:pinned", 0, &[tab.clone()])
            .unwrap()
    });
    world.macs[1].edit(|workspace| workspace.rename_folder("f", "Named").unwrap());
    world.macs[0].edit(|workspace| workspace.delete_space("work").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| {
        let ops = workspace
            .create_space_in_profile_ops("Next", "next", SECOND)
            .unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        ops
    });
    (world, tab)
}

#[test]
fn a_folder_moved_to_a_space_made_after_it_arrives_there_with_its_content() {
    let (mut world, tab) = made_in_the_only_space_deleted_on_the_other_mac();
    world.macs[1].edit(|workspace| workspace.move_item("f", "next:pinned", 0, false).unwrap());
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &["f", &tab]);
    for mac in &world.macs {
        assert_eq!(mac.workspace.items["f"].title.as_deref(), Some("Named"));
    }
}

#[test]
fn a_space_made_after_a_tab_takes_it_when_its_own_space_is_deleted() {
    let (mut world, tab) = made_in_the_only_space_deleted_on_the_other_mac();
    world.assert_both_still_send();
    assert_archived_at_the_shared_place(&world, &["f", &tab]);
    for mac in &world.macs {
        assert_eq!(parent(mac, &tab).as_deref(), Some("f"));
    }
}

#[test]
fn a_tab_archived_after_its_space_was_deleted_stays_archived() {
    let (mut world, tab) = made_in_the_only_space_deleted_on_the_other_mac();
    world.macs[1].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.assert_both_still_send();
    for mac in &world.macs {
        assert!(mac.workspace.is_archived(&tab));
        assert!(mac.workspace.is_archived("f"));
    }
}

#[test]
fn an_unsent_move_that_closes_a_cycle_wins_over_the_older_move() {
    let mut world = World::new(2);
    world.macs[0].edit(|workspace| {
        let mut ops = Vec::new();
        for id in ["a", "b"] {
            ops.extend(
                workspace
                    .create_folder(id, id, "home:pinned", 0, &[])
                    .unwrap(),
            );
        }
        ops
    });
    world.settle().unwrap();
    for (index, (id, into)) in [("a", "b"), ("b", "a")].into_iter().enumerate() {
        world.macs[index].edit(|workspace| workspace.move_item(id, into, 0, false).unwrap());
    }
    world.send(0);
    let commits = world.relay.commits.borrow().len();
    world.send(1);
    assert_eq!(world.relay.commits.borrow().len(), commits + 1);
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["a", "b"]);
    for mac in &world.macs {
        assert_eq!(parent(mac, "b").as_deref(), Some("a"));
        assert_eq!(parent(mac, "a").as_deref(), Some("home:pinned"));
    }
}

#[test]
fn cycle_repair_survives_restart_and_retry_with_the_split_intact() {
    for (count, owners, first, delivery, held) in [
        (2, [0, 1, 0], 1, Delivery::LostReceipt, false),
        (3, [0, 1, 1], 0, Delivery::LostRequest, false),
        (3, [0, 1, 2], 2, Delivery::LostReceipt, false),
        (3, [0, 1, 2], 0, Delivery::LostRequest, true),
    ] {
        let mut world = World::new(owners.iter().max().unwrap() + 1);
        let ids = &["a", "b", "c"][..count];
        for id in ids {
            world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
        }
        let [left, right] = ["left", "right"].map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        let mut split = Id::new();
        world.macs[0].edit(|w| {
            let (ops, change) = w.make_split(&left, &right, SplitSide::Right).unwrap();
            split = change.split;
            ops
        });
        world.macs[0].edit(|w| w.move_item(&split, "a", 0, false).unwrap());
        world.converge().unwrap();
        let last = (first + count - 1) % count;
        let sender = owners[last];
        if held {
            world.macs[sender].edit(|w| w.rename_folder(ids[last], &"x".repeat(1_049_000)).unwrap());
            world.sync(sender).unwrap();
        }
        for (i, id) in ids.iter().enumerate() {
            world.macs[owners[i]].edit(|w| w.move_item(id, ids[(i + 1) % count], 0, false).unwrap());
        }
        for step in 0..count - 1 {
            let mac = owners[(first + step) % count];
            if mac != sender {
                world.send(mac);
            }
        }
        if held {
            world.receive(sender).unwrap();
            world.reopen(sender);
            assert!(world.macs[sender].store().replica_pending().unwrap().edits > 0);
            assert_eq!(parent(&world.macs[sender], ids[last]).as_deref(), Some(ids[first]));
            world.macs[sender].edit(|w| w.rename_folder(ids[last], "Fits").unwrap());
        }
        world.sync_with(sender, delivery).unwrap();
        world.reopen(sender);
        world.macs[sender].workspace.check_tree().unwrap();
        assert_eq!(parent(&world.macs[sender], ids[first]).as_deref(), Some("home:pinned"));
        world.converge().unwrap();
        assert_shown_at_the_shared_place(&world, ids);
        assert_shown_at_the_shared_place(&world, &[&split, &left, &right]);
        for mac in &world.macs {
            for (i, id) in ids.iter().enumerate() {
                let expected = if i == first { "home:pinned" } else { ids[(i + 1) % count] };
                assert_eq!(parent(mac, id).as_deref(), Some(expected));
            }
            assert_eq!(parent(mac, &split).as_deref(), Some("a"));
            for pane in [&left, &right] {
                assert_eq!(parent(mac, pane).as_ref(), Some(&split));
            }
        }
    }
}

#[test]
fn two_unsent_moves_keep_the_places_shown_before_sending() {
    for [first, middle, last] in [["c", "d", "e"], ["e", "d", "c"]] {
        for (count, delivery, paced) in [
            (2, Delivery::Acknowledged, false),
            (3, Delivery::LostRequest, false),
            (3, Delivery::LostReceipt, true),
        ] {
            let mut world = World::new(count);
            for id in [first, middle, last] {
                world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
            }
            world.settle().unwrap();
            world.macs[0].edit(|w| w.move_item(first, last, 0, false).unwrap());
            world.macs[0].edit(|w| w.move_item(middle, first, 0, false).unwrap());
            world.macs[1].edit(|w| w.move_item(last, middle, 0, false).unwrap());
            world.macs[1].edit(|w| w.move_item(last, first, 0, false).unwrap());
            world.send(1);
            if paced {
                world.macs[0].store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap();
            }
            world.sync_with(0, delivery).unwrap();
            world.reopen(0);
            let before = places(&world.macs[0].workspace);
            world.converge().unwrap();
            assert_eq!(places(&world.macs[0].workspace), before);
            for mac in &world.macs {
                assert_eq!(parent(mac, first).as_deref(), Some(last));
                assert_eq!(parent(mac, middle).as_deref(), Some(first));
            }
        }
    }
}

#[test]
fn a_live_child_of_a_folder_pending_deletion_is_shown_in_today_before_signing() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab("https://tab.test");
    world.macs[0].edit(|w| w.create_folder("f", "F", "home:pinned", 0, &[]).unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|w| w.delete_folder("f").unwrap());
    world.macs[1].edit(|w| w.move_item(&tab, "f", 0, false).unwrap());
    world.send(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("home:today"));
    assert!(!world.macs[0].workspace.is_archived(&tab));
    world.converge().unwrap();
    assert_shown_at_the_shared_place(&world, &[&tab]);
}

#[test]
fn an_intermediate_move_does_not_break_a_different_cycle() {
    let mut world = World::new(2);
    for id in ["b", "n", "c"] {
        world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
    }
    world.macs[0].edit(|w| w.move_item("c", "n", 0, false).unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|w| w.move_item("b", "n", 0, false).unwrap());
    world.macs[0].edit(|w| w.move_item("b", "c", 0, false).unwrap());
    world.macs[1].edit(|w| w.move_item("n", "b", 0, false).unwrap());
    world.send(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    let before = places(&world.macs[0].workspace);
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(places(&mac.workspace), before);
        assert_eq!(parent(mac, "b").as_deref(), Some("c"));
        assert_eq!(parent(mac, "n").as_deref(), Some("b"));
    }
}

#[test]
fn an_intermediate_cycle_does_not_move_the_parent_of_a_new_folder() {
    let mut world = World::new(2);
    for id in ["b", "e"] {
        world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
    }
    world.settle().unwrap();
    world.macs[0].edit(|w| w.move_item("e", "b", 0, false).unwrap());
    world.macs[0].edit(|w| w.create_folder("n", "n", "home:pinned", 0, &["e".into()]).unwrap());
    world.macs[1].edit(|w| w.move_item("b", "e", 0, false).unwrap());
    world.send(1);
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(parent(mac, "e").as_deref(), Some("n"));
        assert_eq!(parent(mac, "b").as_deref(), Some("e"));
    }
}

#[test]
fn a_second_move_shortening_a_cycle_keeps_the_bypassed_folder_in_place() {
    let mut world = World::new(2);
    for id in ["a", "b", "d", "e"] {
        world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
    }
    for (id, parent) in [("a", "d"), ("b", "a")] {
        world.macs[0].edit(|w| w.move_item(id, parent, 0, false).unwrap());
    }
    world.settle().unwrap();
    world.macs[0].edit(|w| w.move_item("e", "b", 0, false).unwrap());
    world.macs[0].edit(|w| w.move_item("b", "d", 0, false).unwrap());
    world.macs[1].edit(|w| w.move_item("d", "e", 0, false).unwrap());
    world.send(1);
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(parent(mac, "a").as_deref(), Some("d"));
    }
}

#[test]
fn retry_just_before_reservation_expiry_uses_a_short_ticket() {
    let mut world = World::new(2);
    world.macs[0].edit(|w| w.create_folder("a", "a", "home:pinned", 0, &[]).unwrap());
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.macs[1].edit(|w| w.create_folder("b", "b", "home:pinned", 0, &[]).unwrap());
    world.sync(1).unwrap();
    world.clock += 27_000;
    world.sync(0).unwrap();
    world.converge().unwrap();
    assert_shown_at_the_shared_place(&world, &["a", "b"]);
}

#[test]
fn wrapping_a_folder_retries_after_a_conflicting_move_and_a_lost_request() {
    let mut world = World::new(2);
    for id in ["a", "d"] {
        world.macs[0].edit(|w| w.create_folder(id, id, "home:pinned", 0, &[]).unwrap());
    }
    world.settle().unwrap();
    world.macs[1].edit(|w| w.create_folder("n", "n", "d", 0, &["a".into()]).unwrap());
    world.sync_with(1, Delivery::LostRequest).unwrap();
    world.macs[0].edit(|w| w.move_item("d", "a", 0, false).unwrap());
    world.settle().unwrap();
    assert_eq!(world.macs[1].store().replica_pending().unwrap().edits, 1);
    world.converge().unwrap();
    assert_shown_at_the_shared_place(&world, &["a", "d", "n"]);
    assert_eq!(parent(&world.macs[0], "a").as_deref(), Some("n"));
    assert_eq!(parent(&world.macs[0], "n").as_deref(), Some("d"));
}

#[test]
fn an_edit_both_macs_made_alike_is_sent_once() {
    let (mut world, tab) = World::with_shared_tab();
    for mac in &mut world.macs {
        mac.edit(|workspace| workspace.rename_tab(&tab, "Same").unwrap());
        mac.edit(|workspace| workspace.move_item(&tab, "home:pinned", 0, false).unwrap());
    }
    world.send(0);
    let sent = world.relay.commits.borrow().len();
    world.send(1);
    assert_eq!(world.relay.commits.borrow().len(), sent);
    assert_eq!(world.macs[1].store().replica_pending().unwrap().edits, 0);
    world.assert_both_still_send();
}

#[test]
fn a_pending_rename_stays_local_when_the_profile_is_deleted_elsewhere() {
    let mut world = World::new(2);
    world.macs[1].edit(|w| vec![w.rename_profile(SECOND.into(), "Private").unwrap()]);
    world.delete_second_profile(0).unwrap();
    world.send(0);
    let key = Key::v1("profile_name", &hex(&SECOND_ID.0));
    let shared = world.macs[0].shared();
    world.converge().unwrap();
    assert_eq!(world.macs[1].workspace.profile_display_name(SECOND), "Private");
    assert_eq!(world.macs[0].shared().get(&key), shared.get(&key));
}

#[test]
fn deleted_elsewhere_keeps_the_local_name() {
    for keep in [false, true] {
        resolve_deleted_elsewhere(keep);
    }
}

fn resolve_deleted_elsewhere(keep: bool) {
    use ararat_core::storage::ProfileDeletionStep;
    let mut world = World::new(2);
    world.macs[0].edit(|w| vec![w.rename_profile(SECOND.into(), "Research").unwrap()]);
    world.macs[1].edit(|w| w.archive_little_window("w", &Profile::from_directory(SECOND), "https://keep.test/", "Kept").unwrap());
    let tab = world.macs[1].workspace.items.values().find(|i| i.profile_id == Some(SECOND_ID) && i.archive.is_some()).unwrap().id.clone();
    world.converge().unwrap();
    world.delete_second_profile(0).unwrap();
    world.converge().unwrap();
    let b = &world.macs[1].workspace;
    assert_eq!(b.logical_profile_id(SECOND), Some(SECOND_ID));
    assert!(b.retired_profiles.contains(&SECOND_ID));
    assert_eq!(b.profile_display_name(SECOND), "Research");
    assert!(b.deleted_elsewhere(SECOND));
    let fallback = b.deletion_fallback(SECOND, &[]).unwrap();
    let store = world.macs[1].store();
    let new = if keep {
        store.delete_profile(SECOND.into(), ProfileDeletionStep::KeepAsNew).unwrap();
        let new = store.replica_local().unwrap().logical_profile_id(SECOND).unwrap();
        assert_ne!(new, SECOND_ID);
        Some(new)
    } else {
        store.delete_profile(SECOND.into(), ProfileDeletionStep::Begin { fallback, rule_count: 0 }).unwrap();
        store.delete_profile(SECOND.into(), ProfileDeletionStep::Finish).unwrap();
        assert_eq!(store.replica_pending().unwrap().edits, 0);
        None
    };
    world.reopen(1);
    world.converge().unwrap();
    assert_eq!(world.macs[1].workspace.logical_profile_id(SECOND), new);
    for mac in &world.macs {
        assert!(mac.workspace.retired_profiles.contains(&SECOND_ID));
        assert!(!mac.workspace.deleted_elsewhere(SECOND));
        assert!(mac.workspace.item_profile_is_retired(&tab));
        assert!(mac.workspace.is_archived(&tab));
        assert!(mac.workspace.archive_display_profile(&tab).is_some());
        if let Some(id) = new {
            let directory = mac.workspace.bound_directory(id).unwrap();
            assert!(mac.workspace.is_regular_profile(directory));
            assert_eq!(mac.workspace.profile_display_name(directory), "Research");
            assert!(mac.workspace.spaces.iter().all(|s| s.profile.directory() != directory));
        }
    }
}

fn tab_archived_by_a_profile_deletion() -> (World, Id) {
    let mut world = World::new(2);
    world.macs[1].edit(|workspace| {
        let ops = workspace
            .create_space_in_profile_ops("Work", "work", SECOND)
            .unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        ops
    });
    world.macs[1].edit(|workspace| workspace.show_space("w", "work").unwrap());
    let tab = world.macs[1].open_tab("https://private.test/");
    world.converge().unwrap();
    world.delete_second_profile(0).unwrap();
    world.converge().unwrap();
    let received = &world.macs[1].workspace;
    assert!(received.deleted_elsewhere(SECOND));
    assert!(received.is_archived(&tab) && received.item_profile_is_retired(&tab));
    (world, tab)
}

fn keep_second_profile(world: &mut World, index: usize) {
    use ararat_core::storage::ProfileDeletionStep;
    world.macs[index]
        .store()
        .delete_profile(SECOND.into(), ProfileDeletionStep::KeepAsNew)
        .unwrap();
    world.reopen(index);
}

#[test]
fn deleting_an_archived_tab_of_a_profile_deleted_elsewhere_erases_its_history_file() {
    for kept in [false, true] {
        for deleted_on in [1, 0] {
            let (mut world, tab) = tab_archived_by_a_profile_deletion();
            if kept {
                keep_second_profile(&mut world, 1);
                world.converge().unwrap();
            }
            world.macs[deleted_on].edit(|workspace| workspace.delete_archive_item(&tab).unwrap());
            world.converge().unwrap();
            let workspace = &world.macs[1].workspace;
            assert!(!workspace.items.contains_key(&tab));
            assert!(
                workspace.history_purges.values().any(|(profile, item, _)| {
                    profile.directory() == SECOND && *item == tab
                }),
                "kept {kept}, deleted on Mac {deleted_on}"
            );
        }
    }
}

#[test]
fn keeping_a_profile_does_not_share_a_rule_its_deletion_hid() {
    let mut world = World::new(2);
    world.delete_second_profile(0).unwrap();
    world.macs[1].edit(|workspace| {
        let little = Destination::LittleWindow(Profile::from_directory(SECOND));
        let added = rule(workspace, "mine".into(), &little);
        workspace.add_rule(added).unwrap()
    });
    world.sync(1).unwrap();
    world.converge().unwrap();
    assert!(world.macs[1].workspace.routing().rules.is_empty());
    assert!(world.macs[1].shared().contains_key(&Key::v1("routing_rule", "mine")));
    let notices = world.macs[1].store().profile_removals().unwrap();
    assert_eq!(notices.iter().filter(|(_, text)| text == "Route removed: Contains “x.test”.").count(), 1);
    keep_second_profile(&mut world, 1);
    world.converge().unwrap();
    assert_eq!(world.macs[1].store().profile_removals().unwrap(), notices);
    for mac in &world.macs {
        assert!(mac.workspace.routing().rules.is_empty());
        assert!(!mac.shared().contains_key(&Key::v1("routing_rule", "mine")));
    }
}

#[test]
fn deleting_the_data_removes_a_shared_rule_the_deletion_hid() {
    use ararat_core::storage::ProfileDeletionStep;
    let mut world = World::new(2);
    world.delete_second_profile(0).unwrap();
    world.macs[1].edit(|workspace| {
        let little = Destination::LittleWindow(Profile::from_directory(SECOND));
        let added = rule(workspace, "mine".into(), &little);
        workspace.add_rule(added).unwrap()
    });
    world.sync(1).unwrap();
    world.converge().unwrap();
    let workspace = &world.macs[1].workspace;
    assert!(workspace.deleted_elsewhere(SECOND));
    let fallback = workspace.deletion_fallback(SECOND, &[]).unwrap();
    let rule_count = workspace.profile_deletion_rule_count(SECOND);
    assert_eq!(rule_count, 1);
    let store = world.macs[1].store();
    store
        .delete_profile(SECOND.into(), ProfileDeletionStep::Begin { fallback, rule_count })
        .unwrap();
    store
        .delete_profile(SECOND.into(), ProfileDeletionStep::Finish)
        .unwrap();
    world.reopen(1);
    world.converge().unwrap();
    for mac in &world.macs {
        assert!(!mac.shared().contains_key(&Key::v1("routing_rule", "mine")));
        assert!(!mac.workspace.routing_rules.contains_key("mine"));
    }
}

#[test]
fn a_pending_rename_names_the_profile_kept_as_new() {
    for lost in [false, true] {
        let mut world = World::new(2);
        world.macs[1].edit(|w| vec![w.rename_profile(SECOND.into(), "Private").unwrap()]);
        if lost {
            world.sync_with(1, Delivery::LostRequest).unwrap();
            world.reopen(1);
        }
        world.delete_second_profile(0).unwrap();
        world.send(0);
        world.receive(1).unwrap();
        let old = Key::v1("profile_name", &hex(&SECOND_ID.0));
        world.converge().unwrap();
        assert_eq!(world.macs[1].store().replica_pending().unwrap().edits, 0);
        let shared = String::from_utf8(world.macs[0].shared().remove(&old).unwrap_or_default()).unwrap();
        assert!(!shared.contains("Private"), "lost {lost}: {shared}");
        keep_second_profile(&mut world, 1);
        world.converge().unwrap();
        let new = world.macs[1].workspace.logical_profile_id(SECOND).unwrap();
        for mac in &world.macs {
            assert_eq!(mac.workspace.profile_display_name(mac.workspace.bound_directory(new).unwrap()), "Private");
        }
        world.assert_both_still_send();
    }
}

#[test]
fn a_hidden_rule_is_reported_once_and_only_where_the_deletion_arrived() {
    let mut world = World::new(2);
    world.delete_second_profile(0).unwrap();
    world.macs[1].edit(|workspace| {
        let little = Destination::LittleWindow(Profile::from_directory(SECOND));
        let added = rule(workspace, "mine".into(), &little);
        workspace.add_rule(added).unwrap()
    });
    world.sync(1).unwrap();
    world.converge().unwrap();
    for turn in 0..3 {
        for index in 0..2 {
            let store = world.macs[index].store();
            let notices = store.profile_removals().unwrap();
            let expected = usize::from(turn == 0 && index == 1);
            assert_eq!(notices.iter().filter(|(_, text)| text.starts_with("Route removed")).count(), expected,
                "turn {turn}, Mac {index}: {notices:?}");
            if let Some((through, _)) = notices.last() {
                store.dismiss_profile_removals(*through).unwrap();
            }
        }
        world.assert_both_still_send();
        world.reopen(0);
        world.reopen(1);
    }
}
