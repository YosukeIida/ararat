mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{
        ArchiveAfter, DownloadDevice, Id, ItemKind, Lifecycle, Look, Op, Profile, Record, Settings,
        SplitSide, Theme,
    },
    routing::{Destination, SpaceTarget},
    sync::wire::Key,
};

use sync_world::*;

fn shared_body(mac: &Mac, kind: &str, id: &str) -> serde_json::Value {
    serde_json::from_slice(&mac.shared()[&Key::v1(kind, id)]).unwrap()
}

#[test]
fn concurrent_destinations_merge() {
    let most_recent = Destination::Space(SpaceTarget::MostRecent);
    let home = Destination::Space(SpaceTarget::Space("home".into()));
    let trip = Destination::Space(SpaceTarget::Space("trip".into()));
    let little = Destination::LittleWindow(Profile::Default);
    for (before, first, second) in [
        (&most_recent, &home, &little),
        (&home, &trip, &little),
        (&home, &most_recent, &trip),
    ] {
        for sends_first in [0, 1] {
            let mut world = World::with_shared_spaces(&["trip"]);
            world.macs[0].edit(|workspace| {
                let shared = rule(workspace, "shared".into(), before);
                workspace.add_rule(shared).unwrap()
            });
            world.settle().unwrap();
            for (index, to) in [(0, first), (1, second)] {
                world.macs[index].edit(|workspace| {
                    let edited = rule(workspace, "shared".into(), to);
                    workspace.edit_rule(edited).unwrap()
                });
            }
            world.send(sends_first);
            world.assert_both_still_send();
            let chosen = [0, 1].map(|index| {
                let rules = &world.macs[index].workspace.routing_rules;
                rules["shared"].rule.destination.clone()
            });
            assert_eq!(chosen[0], chosen[1]);
            assert!([first, second].contains(&&chosen[0]));
        }
    }
}

#[test]
fn concurrent_default_destinations_merge() {
    for sends_first in [0, 1] {
        let mut world = World::new(2);
        world.macs[0].edit(|workspace| {
            let most_recent = Destination::Space(SpaceTarget::MostRecent);
            workspace.set_default_destination(most_recent).unwrap()
        });
        world.settle().unwrap();
        world.macs[0].edit(|workspace| {
            let home = Destination::Space(SpaceTarget::Space("home".into()));
            workspace.set_default_destination(home).unwrap()
        });
        world.macs[1].edit(|workspace| {
            let little = Destination::LittleWindow(Profile::from_directory(SECOND));
            workspace.set_default_destination(little).unwrap()
        });
        world.send(sends_first);
        world.assert_both_still_send();
        let chosen = [0, 1].map(|index| world.macs[index].workspace.routing_default.clone());
        assert_eq!(chosen[0], chosen[1]);
    }
}

#[test]
fn concurrent_shortcuts_merge() {
    for sends_first in [0, 1] {
        let mut world = World::new(2);
        let chosen = [shortcut("j", true, false), shortcut("j", false, true)];
        world.macs[0].edit(|workspace| {
            let both = shortcut("j", true, true);
            workspace.set_key_binding("new_tab", Some(both)).unwrap()
        });
        world.settle().unwrap();
        for (index, key) in chosen.iter().enumerate() {
            world.macs[index].edit(|workspace| {
                workspace
                    .set_key_binding("new_tab", Some(key.clone()))
                    .unwrap()
            });
        }
        world.send(sends_first);
        world.assert_both_still_send();
        let [first, second] =
            [0, 1].map(|index| shared_body(&world.macs[index], "key_binding", "new_tab"));
        assert_eq!(first, second);
        assert!(chosen.contains(&serde_json::from_value(first).unwrap()));
    }
}

fn archived_tab_in_a_folder() -> (World, Id) {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|workspace| {
        workspace
            .create_folder(
                "folder",
                "Folder",
                "home:pinned",
                0,
                std::slice::from_ref(&tab),
            )
            .unwrap()
    });
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.settle().unwrap();
    (world, tab)
}

#[test]
fn restoring_a_tab_while_its_folder_is_deleted_does_not_stop_sync() {
    for sends_first in [0, 1] {
        let (mut world, tab) = archived_tab_in_a_folder();
        world.macs[0].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
        world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
        world.macs[1].edit(|workspace| workspace.delete_folder("folder").unwrap());
        world.send(sends_first);
        world.assert_both_still_send();
        for mac in &world.macs {
            assert!(mac.workspace.is_archived(&tab));
            let item = &mac.workspace.items[&tab];
            assert_eq!(item.title.as_deref(), Some("Mine"));
            let archive = item.archive.as_ref().unwrap();
            assert_eq!(archive.source_today.as_deref(), Some("home:today"));
        }
    }
}

#[test]
fn restoring_a_tab_while_it_is_archived_again_does_not_stop_sync() {
    for sends_first in [0, 1] {
        let (mut world, tab) = World::with_shared_tab();
        world.macs[0].edit(|workspace| {
            workspace.archive_item(&tab).unwrap();
            let mut item = workspace.items[&tab].clone();
            item.archive.as_mut().unwrap().source_today = None;
            let op = Op::Put(Record::Item(item));
            workspace.apply(&op);
            vec![op]
        });
        world.settle().unwrap();
        for mac in &mut world.macs {
            mac.edit(|workspace| workspace.restore_item("w", &tab).unwrap());
        }
        world.macs[1].edit(|workspace| workspace.archive_item(&tab).unwrap());
        world.send(sends_first);
        world.assert_both_still_send();
        for mac in &world.macs {
            assert!(mac.workspace.is_archived(&tab));
        }
    }
}

#[test]
fn a_restore_that_lost_to_a_folder_deletion_keeps_a_later_rename() {
    let (mut world, tab) = archived_tab_in_a_folder();
    world.macs[1].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
    world.macs[0].edit(|workspace| workspace.delete_folder("folder").unwrap());
    world.send(0);
    world.receive(1).unwrap();
    world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Later").unwrap());
    world.send(0);
    world.assert_both_still_send();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Later"));
    }
}

#[test]
fn concurrent_changes_to_different_fields_are_all_kept() {
    for sends_first in [0, 1] {
        let (mut world, tab) = World::with_shared_tab();
        let most_recent = Destination::Space(SpaceTarget::MostRecent);
        world.macs[0].edit(|workspace| {
            let shared = rule(workspace, "shared".into(), &most_recent);
            workspace.add_rule(shared).unwrap()
        });
        world.macs[0].edit(|workspace| workspace.set_theme(Theme::Light));
        world.settle().unwrap();

        let little = Destination::LittleWindow(Profile::Default);
        world.macs[0].edit(|workspace| {
            let edited = rule(workspace, "shared".into(), &little);
            workspace.edit_rule(edited).unwrap()
        });
        world.macs[0].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
        world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
        world.macs[0].edit(|workspace| workspace.rename_space("home", "House").unwrap());
        world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));

        world.macs[1].edit(|workspace| {
            let mut edited = rule(workspace, "shared".into(), &most_recent);
            edited.conditions[0].text = "y.test".into();
            workspace.edit_rule(edited).unwrap()
        });
        world.macs[1].edit(|workspace| workspace.set_tab_url(&tab, "https://new.test").unwrap());
        world.macs[1].edit(|workspace| workspace.move_item(&tab, "home:pinned", 0, false).unwrap());
        world.macs[1].edit(|workspace| workspace.set_space_icon("home", Some("H".into())).unwrap());
        world.macs[1].edit(|workspace| workspace.set_tooltips_shown(false));

        world.send(sends_first);
        world.assert_both_still_send();
        for mac in &world.macs {
            let shared = &mac.workspace.routing_rules["shared"].rule;
            assert_eq!(shared.destination, little);
            assert_eq!(shared.conditions[0].text, "y.test");
            let item = &mac.workspace.items[&tab];
            assert_eq!(item.title.as_deref(), Some("Mine"));
            assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://new.test"));
            assert!(mac.workspace.is_archived(&tab));
            assert_eq!(item.membership.parent.as_deref(), Some("home:pinned"));
            let home = &mac.workspace.spaces[0];
            assert_eq!(
                (home.title.as_str(), home.icon.as_deref()),
                ("House", Some("H"))
            );
            assert_eq!(mac.workspace.settings.theme, Theme::Dark);
            assert!(!mac.workspace.settings.tooltips_shown);
        }
    }
}

#[test]
fn every_shared_field_reaches_the_other_mac_and_survives_a_restart() {
    let mut world = World::with_shared_spaces(&["trip"]);
    let mac = &mut world.macs[0];
    let archived = mac.open_tab("https://archived.test");
    let left = mac.open_tab("https://left.test");
    let right = mac.open_tab("https://right.test");
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    let case = cases.as_array().unwrap().iter().find(|c| c["kind"] == "settings");
    let settings: Settings =
        serde_json::from_str(case.unwrap()["changed"].as_str().unwrap()).unwrap();
    let look: Look = serde_json::from_value(serde_json::json!({
        "colors": [{"red": 0.1, "green": 0.2, "blue": 0.3, "x": 0.4, "y": 0.5}],
        "opacity": 0.8, "grain": 0.1, "glass": true, "appearance": "Dark"
    }))
    .unwrap();
    let little = Destination::LittleWindow(Profile::Default);
    let mut split = Id::new();
    mac.edit(|w| {
        let mut ops = w.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
        let (made, change) = w.make_split(&left, &right, SplitSide::Right).unwrap();
        split = change.split;
        ops.extend(made);
        ops.extend(w.convert_split(&split).unwrap());
        ops.extend(w.convert_split(&split).unwrap());
        let factors = vec![(left.clone(), 1.5), (right.clone(), 0.5)];
        ops.extend(w.set_split_factors(&split, factors).unwrap());
        ops.extend(w.rename_tab(&left, "Pane").unwrap());
        ops.extend(w.archive_item(&archived).unwrap());
        ops.extend(w.set_space_icon("trip", Some("star".into())).unwrap());
        ops.extend(w.set_space_look("trip", Some(look)).unwrap());
        ops.extend(w.move_space("trip", 0).unwrap());
        let route = rule(w, "route".into(), &little);
        ops.extend(w.add_rule(route).unwrap());
        ops.extend(w.set_default_destination(little.clone()).unwrap());
        ops.extend(w.set_archive_after(Profile::Default, ArchiveAfter::Days7));
        let chord = Some(shortcut("u", true, true));
        ops.extend(w.set_key_binding("force_reload", chord).unwrap());
        let op = Op::Put(Record::Settings(settings));
        w.apply(&op);
        ops.push(op);
        let mut saved = w.items[&right].clone();
        if let ItemKind::Tab { saved_title, .. } = &mut saved.kind {
            *saved_title = Some("Saved".into());
        }
        let op = Op::Put(Record::Item(saved));
        w.apply(&op);
        ops.push(op);
        ops
    });
    world.converge().unwrap();
    world.reopen(1);
    let [sent, received] = [0, 1].map(|index| &world.macs[index].workspace);
    assert_ne!(received.settings, Settings::default());
    assert_eq!(received.settings, sent.settings);
    assert_eq!(received.spaces, sent.spaces);
    assert!(received.spaces[0].icon.is_some() && received.spaces[0].look.is_some());
    assert_eq!(received.routing_default, little);
    assert_eq!(received.routing_rules, sent.routing_rules);
    assert_eq!(received.key_binding_overrides, sent.key_binding_overrides);
    assert_eq!(received.archive_after, sent.archive_after);
    assert_eq!(received.archive_after[&Profile::Default], ArchiveAfter::Days7);
    assert!(received.is_archived(&archived));
    assert_eq!(received.items.len(), sent.items.len());
    for (id, item) in &sent.items {
        let other = &received.items[id];
        assert_eq!(other.kind, item.kind);
        assert_eq!(other.title, item.title);
        assert_eq!(other.profile_id, item.profile_id);
        assert_eq!(other.membership, item.membership);
        assert_eq!(other.archive, item.archive);
    }
    assert_eq!(
        received.items[&archived].lifecycle_changed_at,
        sent.items[&archived].lifecycle_changed_at
    );
}

#[test]
fn receiving_a_tab_leaves_it_unloaded_and_changes_no_device_state() {
    let mut world = World::new(2);
    let journal = |mac: &Mac| -> i64 {
        rusqlite::Connection::open(&mac.path)
            .unwrap()
            .query_row("SELECT count(*) FROM journal", [], |row| row.get(0))
            .unwrap()
    };
    let before = world.macs[1].workspace.clone();
    let written = journal(&world.macs[1]);
    let tab = world.macs[0].open_tab("https://sent.test");
    world.macs[0].edit(|w| {
        w.set_download_device(DownloadDevice {
            directory: "/Users/private/downloads".into(),
            ask_where_to_save: true,
        })
    });
    world.converge().unwrap();
    world.reopen(1);
    let received = &world.macs[1].workspace;
    assert_eq!(world.macs[0].workspace.items[&tab].lifecycle, Lifecycle::Open);
    assert_eq!(received.items[&tab].lifecycle, Lifecycle::Unloaded);
    assert_eq!(received.windows, before.windows);
    assert_eq!(received.download_device, before.download_device);
    assert_eq!(journal(&world.macs[1]), written);
}

#[test]
fn a_restored_tab_reordered_on_the_other_mac_stays_restored_in_one_place() {
    for first in [0, 1] {
        let mut world = World::new(2);
        let other = world.macs[0].open_tab("https://other.test");
        let tab = world.macs[0].open_tab("https://tab.test");
        world.settle().unwrap();
        assert_eq!(world.macs[1].workspace.children("home:today")[0].id, tab);
        world.macs[1].edit(|w| w.move_item(&tab, "home:today", 1, false).unwrap());
        world.macs[0].edit(|w| w.archive_item(&tab).unwrap());
        world.send(0);
        world.macs[0].edit(|w| w.restore_item("w", &tab).unwrap());
        for index in [first, 1 - first] {
            world.send(index);
        }
        world.converge().unwrap();
        let today = |mac: usize| -> Vec<Id> {
            world.macs[mac].workspace.children("home:today").iter().map(|i| i.id.clone()).collect()
        };
        assert_eq!(today(0), [other.clone(), tab.clone()], "Mac {first} first");
        assert_eq!(today(1), today(0), "Mac {first} first");
    }
}
