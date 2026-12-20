mod sync_support;
mod sync_world;

use ararat_core::{
    model::{Hlc, Id, ItemKind, Op, Profile, ProfileId, ProfileName, Record, SplitSide, Theme},
    routing::{Destination, SpaceTarget},
    sync::{WriterState, records, records::Body, wire::*},
};

use sync_support::{device, temporary};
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

fn outbox(mac: &Mac) -> Vec<(String, String)> {
    let database = rusqlite::Connection::open(&mac.path).unwrap();
    let mut query = database
        .prepare("SELECT status, CAST(intent AS TEXT) FROM sync_outbox ORDER BY ordinal")
        .unwrap();
    query
        .query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .map(|(status, intent): (String, String)| {
            let edits: Vec<serde_json::Value> = serde_json::from_str(&intent).unwrap();
            let bodies = edits.iter().map(|edit| {
                let after: Option<Vec<u8>> = serde_json::from_value(edit["after"].clone()).unwrap();
                format!(
                    "{} {}",
                    edit["key"],
                    String::from_utf8(after.unwrap_or_default()).unwrap()
                )
            });
            (status, bodies.collect())
        })
        .collect()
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
    assert_shown_at_the_shared_place(&world, &["inner", "middle", "outer"]);
    assert_eq!(parent(&world.macs[0], "inner").as_deref(), Some("middle"));
    assert_eq!(parent(&world.macs[0], "middle").as_deref(), Some("outer"));
}

#[test]
fn a_tab_moved_under_a_grandparent_without_a_place_shares_where_it_is_shown() {
    let mut world = nested_folders_in_a_deleted_space();
    let tab = world.macs[1].open_tab("https://moved.test");
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "middle", 0, false).unwrap());
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &[&tab, "middle", "outer"]);
    assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("middle"));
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
    assert_shown_at_the_shared_place(&world, &[&tab]);
    assert_eq!(
        parent(&world.macs[0], &tab).as_deref(),
        Some("second:today")
    );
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
    world.sign_without_seeing_each_other([0, 1]);
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["from-0", "from-1", "middle", "outer"]);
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
        assert_eq!(shared_parent(mac, "a").as_deref(), Some("b"));
        assert_eq!(shared_parent(mac, "b").as_deref(), Some("a"));
    }
    world.sign_without_seeing_each_other([1, 0]);
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["from-0", "from-1", "a", "b"]);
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
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["a", "b"]);
    for mac in &world.macs {
        assert_eq!(parent(mac, "b").as_deref(), Some("a"));
        assert_eq!(parent(mac, "a").as_deref(), Some("home:pinned"));
    }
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
    assert_shown_at_the_shared_place(&world, &[&left, &right, &third, &split]);
    assert_eq!(parent(&world.macs[0], &third), Some(split));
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
        assert_shown_at_the_shared_place(&world, &[&split, &panes[0], &panes[1]]);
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
fn an_edit_both_macs_made_alike_is_sent_once() {
    let (mut world, tab) = World::with_shared_tab();
    for mac in &mut world.macs {
        mac.edit(|workspace| workspace.rename_tab(&tab, "Same").unwrap());
        mac.edit(|workspace| workspace.move_item(&tab, "home:pinned", 0, false).unwrap());
    }
    world.send(0);
    let sent = world.relay.logs.len();
    world.send(1);
    assert_eq!(world.relay.logs.len(), sent);
    assert!(outbox(&world.macs[1]).is_empty());
    world.assert_both_still_send();
}

fn publish_from_a_newer_mac(world: &mut World, seen_by: usize, key: Key, body: Vec<u8>) {
    world.clock += 1;
    let newer = seal(
        &world.macs[seen_by].store().sync_state().unwrap(),
        &world.relay.epoch,
        &world.macs[2].seed,
        vec![Operation {
            key,
            verb: Verb::Put,
            body: Some(body),
        }],
        world.clock,
    );
    world.relay.append(newer);
}

fn publish_newer_schema(world: &mut World, kind: &str, id: &str) {
    let key = Key {
        kind: kind.into(),
        schema: 2,
        id: id.into(),
    };
    publish_from_a_newer_mac(world, 2, key, b"{\"future\":1}".to_vec());
}

#[test]
fn an_edit_moved_away_from_a_held_record_is_sent() {
    let mut world = World::new(3);
    publish_newer_schema(&mut world, "item", "newer");
    for (id, container) in [("newer", "home:pinned"), ("inside", "newer")] {
        world.macs[0].edit(|workspace| workspace.create_folder(id, id, container, 0, &[]).unwrap());
    }
    world.send(0);
    world.macs[0].edit(|workspace| {
        workspace
            .move_item("inside", "home:pinned", 0, false)
            .unwrap()
    });
    world.send(0);
    world.receive(1).unwrap();
    assert_eq!(
        parent(&world.macs[1], "inside").as_deref(),
        Some("home:pinned")
    );
    let held = outbox(&world.macs[0]);
    assert_eq!(held.len(), 1);
    assert!(held[0].1.contains("newer") && !held[0].1.contains("inside"));
}

#[test]
fn a_held_space_or_profile_holds_what_is_made_in_it() {
    const THIRD: ProfileId = ProfileId([6; 16]);
    for kind in ["space", "profile_name"] {
        let mut world = World::new(3);
        let profile = kind == "profile_name";
        let id = if profile { hex(&THIRD.0) } else { "new".into() };
        publish_newer_schema(&mut world, kind, &id);
        let mac = &mut world.macs[0];
        if profile {
            mac.edit(|workspace| {
                let directory = "Profile 2".to_owned();
                let ops = vec![
                    Op::Put(Record::ProfileName {
                        directory: directory.clone(),
                        value: ProfileName {
                            name: "Third".into(),
                            user_renamed: true,
                        },
                    }),
                    Op::Put(Record::ProfileBinding {
                        directory,
                        profile_id: THIRD,
                    }),
                ];
                for op in &ops {
                    workspace.apply(op);
                }
                ops
            });
        }
        mac.edit(|workspace| {
            let directory = if profile { "Profile 2" } else { "Default" };
            let ops = workspace
                .create_space_in_profile_ops("New", "new", directory)
                .unwrap();
            for op in &ops {
                workspace.apply(op);
            }
            ops
        });
        mac.edit(|workspace| workspace.show_space("w", "new").unwrap());
        let inside = mac.open_tab("https://inside.test");
        mac.edit(|workspace| workspace.set_theme(Theme::Dark));
        world.send(0);
        world.receive(1).unwrap();
        assert_eq!(world.macs[1].workspace.settings.theme, Theme::Dark);
        let held = outbox(&world.macs[0]);
        assert_eq!(held.len(), 1, "{kind} {held:?}");
        assert_eq!(held[0].0, "blocked");
        assert!(held[0].1.contains(&inside), "{kind}");
        let mac = &world.macs[0];
        assert_eq!(parent(mac, &inside).as_deref(), Some("new:today"));
    }
}

#[test]
fn a_record_of_a_newer_schema_holds_only_the_edits_that_need_it() {
    let mut world = World::new(3);
    let kept = world.macs[0].open_tab("https://kept.test");
    world.settle().unwrap();
    publish_newer_schema(&mut world, "item", "newer");
    let mac = &mut world.macs[0];
    mac.edit(|workspace| {
        workspace
            .create_folder("newer", "Held", "home:pinned", 0, &[])
            .unwrap()
    });
    mac.edit(|workspace| {
        workspace
            .create_folder("inside", "Held too", "newer", 0, &[])
            .unwrap()
    });
    mac.edit(|workspace| workspace.rename_tab(&kept, "Sent").unwrap());
    world.send(0);
    world.receive(1).unwrap();
    let other = &world.macs[1];
    assert_eq!(other.workspace.items[&kept].title.as_deref(), Some("Sent"));
    assert!(!other.shared().contains_key(&Key::v1("item", "inside")));

    let mac = &world.macs[0];
    let held = outbox(mac);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].0, "blocked");
    assert!(held[0].1.contains("newer") && held[0].1.contains("inside"));
    let pending = mac.store().sync_pending().unwrap();
    assert!(!pending.paused);
    assert_eq!(pending.blocked, 2);
    assert!(
        pending
            .examples
            .iter()
            .any(|label| label.contains("Held too") && label.contains("Update Ararat"))
    );
    assert_eq!(
        mac.store().writer_state().unwrap(),
        Some(WriterState::Oversized)
    );
    assert!(mac.workspace.items.contains_key("inside"));

    world.reopen(0);
    assert!(!world.sync(0).unwrap());
    assert_eq!(outbox(&world.macs[0]), held);
    world.macs[0].edit(|workspace| workspace.rename_folder("inside", "Later").unwrap());
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    world.send(0);
    world.receive(1).unwrap();
    assert_eq!(world.macs[1].workspace.settings.theme, Theme::Dark);
    let held = outbox(&world.macs[0]);
    assert_eq!(held.len(), 1);
    assert!(held[0].1.contains("Later"));
    world.reopen(0);
    assert_eq!(
        world.macs[0].workspace.items["inside"].title.as_deref(),
        Some("Later")
    );

    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Light));
    assert_eq!(
        world.macs[0].store().writer_state().unwrap(),
        Some(WriterState::Unsealed)
    );
    assert!(world.upload(0, Delivery::Acknowledged).unwrap());
    world.receive(1).unwrap();
    assert_eq!(world.macs[1].workspace.settings.theme, Theme::Light);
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
fn a_rule_whose_missing_space_appears_in_another_profile_can_still_be_edited() {
    let mut world = World::new(2);
    let trip = Destination::Space(SpaceTarget::Space("trip".into()));
    let mine = rule(&world.macs[0].workspace, "mine".into(), &trip);
    world.macs[0].edit(|workspace| {
        let mut ops = workspace.create_space("w", "Trip", "trip").unwrap();
        ops.extend(workspace.add_rule(mine.clone()).unwrap());
        ops.extend(workspace.delete_space("trip").unwrap());
        ops
    });
    world.macs[1].edit(|workspace| {
        let ops = workspace
            .create_space_in_profile_ops("Trip", "trip", SECOND)
            .unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        ops
    });
    for index in [0, 1] {
        while world.upload(index, Delivery::Acknowledged).unwrap() {
            let log = world.relay.logs.last().unwrap();
            let (name, raw) = (log.header.name, log.raw.clone());
            let epoch = world.relay.epoch.clone();
            let mac = &mut world.macs[index];
            let clock = world.clock;
            mac.workspace = mac.store().receive_sync(epoch, name, raw, clock).unwrap();
        }
    }
    world.settle().unwrap();
    world.macs[0].edit(|workspace| {
        let mut later = mine.clone();
        later.conditions[0].text = "later.test".into();
        workspace.edit_rule(later).unwrap()
    });
    world.assert_both_still_send();
    for mac in &world.macs {
        let rule = &mac.workspace.routing_rules["mine"].rule;
        assert_eq!(rule.conditions[0].text, "later.test");
        assert_eq!(
            rule.destination,
            Destination::Space(SpaceTarget::MostRecent)
        );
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
    assert!(world.sync_with(1, Delivery::LostReceipt).unwrap());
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

fn newer_folder_in_a_deleted_space(profile: &str, offline: impl FnOnce(&mut World)) -> World {
    let mut world = World::new(3);
    world.macs[0].edit(|workspace| {
        let ops = workspace
            .create_space_in_profile_ops("Trip", "trip", profile)
            .unwrap();
        for op in &ops {
            workspace.apply(op);
        }
        ops
    });
    world.settle().unwrap();
    world.macs[1].edit(|workspace| {
        workspace
            .create_folder("outer", "Outer", "trip:pinned", 0, &[])
            .unwrap()
    });
    world.send(1);
    offline(&mut world);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.receive(2).unwrap();
    publish_newer_schema(&mut world, "item", "outer");
    world
}

#[test]
fn a_move_under_a_newer_folder_without_a_place_waits_alone() {
    let mut world = newer_folder_in_a_deleted_space("Default", |_| ());
    let tab = world.macs[1].open_tab("https://moved.test");
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "outer", 0, false).unwrap());
    world.macs[1].edit(|workspace| workspace.set_theme(Theme::Dark));
    world.send(1);
    world.receive(0).unwrap();
    let other = &world.macs[0].workspace;
    assert_eq!(other.settings.theme, Theme::Dark);
    assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("home:today"));
    let held = outbox(&world.macs[1]);
    assert_eq!(held.len(), 1, "{held:?}");
    assert_eq!(held[0].0, "blocked");
    assert_eq!(parent(&world.macs[1], &tab).as_deref(), Some("outer"));

    world.reopen(1);
    assert!(!world.sync(1).unwrap());
    assert_eq!(outbox(&world.macs[1]), held);
    assert_eq!(parent(&world.macs[1], &tab).as_deref(), Some("outer"));

    world.macs[1].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
    world.send(1);
    let pending = world.macs[1].store().sync_pending().unwrap();
    assert_eq!(pending.blocked, 1);
    assert!(pending.examples.iter().any(|label| {
        label.contains("Mine") && label.contains("Update Ararat on this Mac to choose whether to send it.")
    }));
    world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Theirs").unwrap());
    world.send(0);
    world.receive(0).unwrap();
    world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Last").unwrap());
    world.send(0);
    world.send(1);
    for mac in &world.macs[..2] {
        let title = mac.workspace.items[&tab].title.as_deref();
        assert_eq!(title, Some("Last"));
    }
    assert_eq!(parent(&world.macs[1], &tab).as_deref(), Some("outer"));

    let key = Key::v1("item", "outer");
    let Some(Body::Item(mut outer)) = records::parse(&key, &world.macs[1].shared()[&key]).unwrap()
    else {
        unreachable!()
    };
    outer.membership.parent = Some("home:pinned".into());
    outer.membership.hlc = Hlc {
        millis: world.clock + 1,
        counter: 0,
        node: hex(&device(&C)),
    };
    let body = serde_json::to_vec(&outer).unwrap();
    publish_from_a_newer_mac(&mut world, 1, key, body);
    world.send(0);
    world.send(1);
    assert!(outbox(&world.macs[1]).is_empty());
    world.receive(0).unwrap();
    assert_eq!(
        shared_parent(&world.macs[0], &tab).as_deref(),
        Some("outer")
    );
}

#[test]
fn a_move_held_for_a_newer_folder_is_sent_once_the_schema_is_read() {
    let mut tab = Id::new();
    let mut world = newer_folder_in_a_deleted_space("Default", |world| {
        tab = world.macs[1].open_tab("https://moved.test");
        world.send(1);
    });
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "outer", 0, false).unwrap());
    let saved = temporary("before-the-newer-schema");
    let stop = Stop {
        stage: "none",
        error: String::new(),
    };
    world.save(&saved, &stop);
    world.reopen(1);
    world.send(1);
    assert_eq!(outbox(&world.macs[1]).len(), 1);
    let held: Vec<u8> = rusqlite::Connection::open(&world.macs[1].path)
        .unwrap()
        .query_row("SELECT intent FROM sync_outbox", [], |row| row.get(0))
        .unwrap();

    let mut world = World::restore(&saved);
    std::fs::remove_dir_all(&saved).unwrap();
    world.relay.logs.pop();
    rusqlite::Connection::open(&world.macs[1].path)
        .unwrap()
        .execute_batch("DELETE FROM sync_outbox")
        .unwrap();
    rusqlite::Connection::open(&world.macs[1].path)
        .unwrap()
        .execute(
            "INSERT INTO sync_outbox (intent, status) VALUES (?1, 'blocked')",
            [held],
        )
        .unwrap();
    world.reopen(1);
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &[&tab, "outer"]);
    assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("outer"));
}

#[test]
fn a_folder_moved_under_a_newer_one_holds_no_tab_put_in_it() {
    for outage in [false, true] {
        let mut tab = Id::new();
        let mut world = newer_folder_in_a_deleted_space("Default", |world| {
            world.macs[1].edit(|workspace| {
                workspace
                    .create_folder("mine", "Mine", "home:pinned", 0, &[])
                    .unwrap()
            });
            tab = world.macs[1].open_tab("https://inside.test");
            world.send(1);
            if outage {
                world.reopen_without_pins(1);
            }
            world.macs[1].edit(|workspace| workspace.move_item("mine", "outer", 0, false).unwrap());
            world.macs[1].edit(|workspace| workspace.move_item(&tab, "mine", 0, false).unwrap());
        });
        world.reopen(1);
        world.macs[1].edit(|workspace| workspace.set_theme(Theme::Dark));
        world.send(1);
        world.receive(0).unwrap();
        assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("mine"));
        assert_eq!(
            parent(&world.macs[0], "mine").as_deref(),
            Some("home:pinned")
        );
        let held = outbox(&world.macs[1]);
        assert_eq!(held.len(), 1);
        assert!(held[0].1.contains("mine") && !held[0].1.contains(&tab));
    }
}

#[test]
fn a_tab_restored_into_a_newer_folder_stays_archived_elsewhere_until_it_is_sent() {
    let mut tab = Id::new();
    let mut world = newer_folder_in_a_deleted_space("Default", |world| {
        tab = world.macs[1].open_tab("https://archived.test");
        world.macs[1].edit(|workspace| workspace.archive_item(&tab).unwrap());
        world.send(1);
        world.reopen_without_pins(1);
        world.macs[1].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
        world.macs[1].edit(|workspace| workspace.move_item(&tab, "outer", 0, false).unwrap());
    });
    world.reopen(1);
    world.macs[1].edit(|workspace| workspace.set_theme(Theme::Dark));
    world.send(1);
    world.receive(0).unwrap();
    assert_eq!(world.macs[0].workspace.settings.theme, Theme::Dark);
    assert!(world.macs[0].workspace.is_archived(&tab));
    assert_eq!(outbox(&world.macs[1]).len(), 1);
    assert_eq!(parent(&world.macs[1], &tab).as_deref(), Some("outer"));
}

#[test]
fn a_tab_put_in_a_folder_whose_move_waits_shares_the_place_the_folder_still_has() {
    let mut tab = Id::new();
    let mut world = newer_folder_in_a_deleted_space("Default", |world| {
        world.macs[1].edit(|workspace| {
            let mut ops = workspace
                .create_folder("around", "Around", "trip:pinned", 0, &[])
                .unwrap();
            ops.extend(
                workspace
                    .create_folder("mine", "Mine", "around", 0, &[])
                    .unwrap(),
            );
            ops
        });
        tab = world.macs[1].open_tab("https://inside.test");
        world.send(1);
        world.macs[1].edit(|workspace| workspace.move_item("mine", "outer", 0, false).unwrap());
        world.macs[1].edit(|workspace| workspace.move_item(&tab, "mine", 0, false).unwrap());
    });
    world.send(1);
    world.receive(0).unwrap();
    let other = &world.macs[0];
    assert_eq!(parent(other, &tab).as_deref(), Some("mine"));
    assert_eq!(parent(other, "mine").as_deref(), Some("around"));
    assert_eq!(
        shared_parent(other, "around").as_deref(),
        Some("home:today")
    );
    let held = outbox(&world.macs[1]);
    assert_eq!(held.len(), 1);
    assert!(held[0].1.contains("mine") && !held[0].1.contains(&tab));
}

#[test]
fn a_new_folder_under_a_newer_one_waits_with_its_content() {
    let mut tab = Id::new();
    let mut world = newer_folder_in_a_deleted_space("Default", |world| {
        tab = world.macs[1].open_tab("https://inside.test");
        world.macs[1].edit(|workspace| {
            let mut ops = workspace
                .create_folder("mine", "Mine", "outer", 0, &[])
                .unwrap();
            ops.extend(workspace.move_item(&tab, "mine", 0, false).unwrap());
            ops
        });
        world.macs[1].edit(|workspace| workspace.set_theme(Theme::Dark));
    });
    world.send(1);
    world.receive(0).unwrap();
    assert_eq!(world.macs[0].workspace.settings.theme, Theme::Dark);
    assert_eq!(parent(&world.macs[0], &tab).as_deref(), Some("home:today"));
    let held = outbox(&world.macs[1]);
    assert_eq!(held.len(), 1);
    assert!(held[0].1.contains("mine") && held[0].1.contains(&tab));
    assert_eq!(parent(&world.macs[1], &tab).as_deref(), Some("mine"));
    assert_eq!(parent(&world.macs[1], "mine").as_deref(), Some("outer"));
}

#[test]
fn a_tab_under_a_newer_folder_of_a_deleted_profile_is_archived_without_waiting() {
    let mut tab = Id::new();
    let mut world = newer_folder_in_a_deleted_space(SECOND, |world| {
        world.macs[1].edit(|workspace| workspace.show_space("w", "trip").unwrap());
        tab = world.macs[1].open_tab("https://work.test");
        world.macs[1].edit(|workspace| workspace.move_item(&tab, "outer", 0, false).unwrap());
    });
    world.delete_second_profile(0).unwrap();
    world.send(0);
    world.send(1);
    assert!(outbox(&world.macs[1]).is_empty());
    world.receive(0).unwrap();
    assert!(world.macs[0].workspace.is_archived(&tab));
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
    assert_shown_at_the_shared_place(&world, &["f", &tab]);
    for mac in &world.macs {
        assert_eq!(parent(mac, "f").as_deref(), Some("next:pinned"));
        assert_eq!(parent(mac, &tab).as_deref(), Some("f"));
        assert_eq!(mac.workspace.items["f"].title.as_deref(), Some("Named"));
    }
}

#[test]
fn a_space_made_after_a_tab_takes_it_when_its_own_space_is_deleted() {
    let (mut world, tab) = made_in_the_only_space_deleted_on_the_other_mac();
    world.assert_both_still_send();
    assert_shown_at_the_shared_place(&world, &["f", &tab]);
    for mac in &world.macs {
        assert_eq!(parent(mac, "f").as_deref(), Some("next:today"));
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
        assert!(!mac.workspace.is_archived("f"));
    }
}

#[test]
fn replacing_the_only_space_sends_all_unsent_tabs_across_rows() {
    for total in [2500, 3000] {
        let mut world = World::new(2);
        let create = |w: &mut ararat_core::model::Workspace, id: &str| {
            let ops = w.create_space_in_profile_ops(id, id, SECOND).unwrap();
            for op in &ops {
                w.apply(op);
            }
            ops
        };
        world.macs[0].edit(|w| create(w, "work"));
        world.settle().unwrap();
        world.macs[1].edit(|w| w.show_space("w", "work").unwrap());
        let seed = world.macs[1].open_tab("https://seed.test");
        for start in (0..total).step_by(500) {
            world.macs[1].edit(|w| {
                let mut item = w.items[&seed].clone();
                let mut ops = Vec::new();
                for n in start..start + 500 {
                    item.id = format!("{n:032x}");
                    item.title = Some(format!("Tab {n}"));
                    item.membership.order = format!("V{n:08}z");
                    ops.push(Op::Put(Record::Item(item.clone())));
                }
                for op in &ops {
                    w.apply(op);
                }
                ops
            });
        }
        world.macs[0].edit(|w| w.delete_space("work").unwrap());
        world.send(0);
        world.macs[1].edit(|w| create(w, "next"));
        world.macs[1].edit(|w| w.set_theme(Theme::Dark));
        world.converge().unwrap();
        for mac in &world.macs {
            assert_eq!(mac.workspace.settings.theme, Theme::Dark);
            assert!(mac.workspace.spaces.iter().any(|space| space.id == "next"));
            assert_eq!(parent(mac, &seed).as_deref(), Some("next:today"));
            for n in 0..total {
                let id = format!("{n:032x}");
                assert_eq!(parent(mac, &id).as_deref(), Some("next:today"));
                assert_eq!(mac.workspace.items[&id].title, Some(format!("Tab {n}")));
            }
        }
    }
}

#[test]
fn unsigned_visits_send_the_last_page_without_changing_a_signed_visit() {
    let (mut world, tab) = World::with_shared_tab();
    for url in ["https://first.test", "https://second.test"] {
        world.macs[0].edit(|ws| ws.set_tab_url(&tab, url).unwrap());
    }
    assert_eq!(outbox(&world.macs[0]).len(), 1);
    assert!(world.macs[0].store().sync_pending().unwrap().visits_only);
    assert!(world.sync_with(0, Delivery::LostReceipt).unwrap());
    let signed = outbox(&world.macs[0]);
    for url in ["https://third.test", "https://last.test"] {
        world.macs[0].edit(|ws| ws.set_tab_url(&tab, url).unwrap());
    }
    let pending = outbox(&world.macs[0]);
    assert_eq!(pending.len(), 2);
    assert_eq!(pending[0], signed[0]);
    world.macs[0].edit(|ws| ws.rename_tab(&tab, "Mine").unwrap());
    assert!(!world.macs[0].store().sync_pending().unwrap().visits_only);
    assert!(world.macs[0].store().sync_pending().unwrap().visits_first);
    world.settle().unwrap();
    let item = &world.macs[1].workspace.items[&tab];
    assert_eq!(item.title.as_deref(), Some("Mine"));
    assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://last.test"));
}

#[test]
fn newer_required_field_holds_the_logical_row_across_restart() {
    for kind in ["item_title", "item_page", "item_place"] {
        let mut world = World::new(3);
        let tab = world.macs[0].open_tab("https://old.test");
        world.settle().unwrap();
        world.macs[0].edit(|ws| ws.rename_tab(&tab, "Waiting").unwrap());
        publish_newer_schema(&mut world, kind, &tab);
        world.send(0);
        world.reopen(0);
        world.send(0);
        world.receive(1).unwrap();
        assert_eq!(
            world.macs[0].workspace.items[&tab].title.as_deref(),
            Some("Waiting")
        );
        assert!(
            world.macs[1].workspace.items[&tab].title.is_none(),
            "{kind}"
        );
        assert_eq!(world.macs[0].store().sync_pending().unwrap().blocked, 1);
        let original = world.macs[0].store().sync_state().unwrap();
        let key = Key {
            kind: kind.into(),
            schema: 2,
            id: tab.clone(),
        };
        let snapshot = ararat_core::sync::snapshot::seal(
            &world.relay.epoch,
            &original,
            ararat_core::sync::snapshot::Purpose::Periodic,
            [77; 16],
            &A,
        )
        .unwrap();
        let verified =
            ararat_core::sync::snapshot::verify(&world.relay.epoch, &snapshot, world.clock)
                .unwrap();
        assert_eq!(
            verified.state().winners()[&key].operation.body.as_deref(),
            Some(br#"{"future":1}"#.as_slice())
        );
    }
}

#[test]
fn later_fields_follow_the_generation_through_a_checkpoint() {
    let mut world = World::new(3);
    let id = world.macs[0].open_tab("https://later.test");
    world.macs[0].open_tab("https://selected.test");
    world.macs[0].edit(|w| {
        w.add_rule(rule(
            w,
            "r".into(),
            &Destination::Space(SpaceTarget::MostRecent),
        ))
        .unwrap()
    });
    world.settle().unwrap();
    let keys = [
        Key::v1("ext_item_note", &id),
        Key {
            schema: 2,
            ..Key::v1("ext_space_note", "home")
        },
        Key::v1("ext_rule_note", "r"),
        Key::v1("ext_item_note", "absent"),
    ];
    let bytes = br#"{ "note" : "later", "order": 1.00 }"#;
    world.clock += 1;
    world.relay.append(sync_support::seal_fields(
        &world.macs[2].store().sync_state().unwrap(),
        &world.relay.epoch,
        &world.macs[2].seed,
        keys.iter()
            .map(|key| Operation {
                key: key.clone(),
                verb: Verb::Put,
                body: Some(bytes.to_vec()),
            })
            .collect(),
        world.clock,
    ));
    world.macs.pop();
    world.settle().unwrap();
    world.macs[0].edit(|w| {
        let ops = w
            .create_space_in_profile_ops("Other", "other", SECOND)
            .unwrap();
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    let transfer = |mac: &mut Mac, profile: &str, root: &str| {
        mac.edit(|w| {
            let mut item = w.items[&id].clone();
            item.profile_id = Some(w.profile_bindings[profile]);
            item.membership.previous_parent = item.membership.parent.replace(root.into());
            let op = Op::Put(Record::Item(item));
            w.apply(&op);
            vec![op]
        });
    };
    transfer(&mut world.macs[0], SECOND, "other:today");
    world.settle().unwrap();
    assert_eq!(
        world.macs[1].workspace.items[&id].profile_id,
        Some(SECOND_ID)
    );
    assert_eq!(world.macs[1].shared()[&keys[0]], bytes);
    transfer(&mut world.macs[0], "Default", "home:today");
    world.settle().unwrap();
    let original = world.macs[0].workspace.items[&id].clone();
    for step in 0..5 {
        world.macs[0].edit(|w| {
            match step {
                0 => w.rename_tab(&id, "after"),
                1 => w.move_item(&id, "home:pinned", 0, false),
                2 | 4 => w.archive_item(&id),
                _ => w.restore_item("w", &id),
            }
            .unwrap()
        });
        world.settle().unwrap();
        checkpoint(&mut world);
        world.reopen(1);
        world.settle().unwrap();
        for mac in &world.macs {
            let shared = mac.shared();
            for key in &keys[..3] {
                assert_eq!(shared[key], bytes);
            }
            assert!(!shared.contains_key(&keys[3]));
        }
    }
    world.macs[0].edit(|w| w.delete_archive_item(&id).unwrap());
    world.settle().unwrap();
    checkpoint(&mut world);
    for mac in &world.macs {
        assert!(!mac.shared().contains_key(&keys[0]));
        assert!(!mac.workspace.items.contains_key(&id));
    }
    world.macs[0].edit(|w| {
        let ops = vec![
            Op::Put(Record::Item(original)),
            Op::Put(Record::LastSelected {
                item: id.clone(),
                at: START,
            }),
        ];
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    world.settle().unwrap();
    for mac in &world.macs {
        assert!(mac.workspace.items.contains_key(&id));
        assert!(!mac.shared().contains_key(&keys[0]));
    }
}
