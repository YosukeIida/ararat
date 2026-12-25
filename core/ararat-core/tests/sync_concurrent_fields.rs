mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Id, ItemKind, Op, Profile, Record, Theme},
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
