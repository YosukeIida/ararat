mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{ItemKind, Op, Record},
    sync::replica::Limit,
};
use sync_world::*;


const RECORDS: usize = 100;
const ORDINARY: &str = "https://example.test/ordinary-address-for-a-page-in-the-workspace";

fn address() -> String {
    format!("https://example.test/{}", "山".repeat(850))
}

fn long_id(i: usize) -> String {
    format!("{}{i:08}", "🌏".repeat(680))
}

fn populate(world: &mut World, n: usize, url: &str, id: fn(usize) -> String) {
    let sample = world.macs[0].open_tab(url);
    world.settle().unwrap();
    world.macs[0].edit(|w| {
        let mut item = w.items[&sample].clone();
        let mut ops = Vec::new();
        for i in 1..n {
            item.id = id(i);
            item.membership.order = format!("V{i:08}z");
            ops.push(Op::Put(Record::Item(item.clone())));
        }
        for op in &ops {
            w.apply(op);
        }
        ops
    });
}

fn populate_long_ids(world: &mut World) {
    populate_activity(world, RECORDS, ORDINARY, long_id);
}

fn populate_activity(world: &mut World, n: usize, url: &str, id: fn(usize) -> String) {
    world.macs[0].edit(|w| {
        let mut ops = w.create_tab("w", url).unwrap();
        let mut item = w.items[w.selected("w").unwrap()].clone();
        for i in 1..n {
            item.id = id(i);
            item.membership.order = format!("V{i:08}z");
            ops.push(Op::Put(Record::Item(item.clone())));
            ops.push(Op::Put(Record::LastSelected {
                item: item.id.clone(),
                at: START,
            }));
        }
        for op in &ops {
            w.apply(op);
        }
        ops
    });
}

#[test]
fn confirming_an_archive_preserves_undo_on_the_author() {
    let (mut world, tab) = World::with_shared_tab();
    let (ops, batch) = world.macs[0].workspace.clear_today("home").unwrap();
    world.macs[0].store().write_confirmed(ops).unwrap();
    world.converge().unwrap();
    world.macs[0].edit(|w| w.undo_clear_today("w", &batch, None).unwrap());
    world.converge().unwrap();
    assert!(!world.macs[1].workspace.is_archived(&tab));
}

#[test]
fn retirement_precedes_archived_tabs() {
    let mut world = World::new(2);
    retire_unshared(&mut world, 0, RECORDS);
    world.converge().unwrap();
}

#[test]
fn new_parent_precedes_former_split_panes() {
    let mut world = World::new(2);
    end_split(&mut world, 0, RECORDS);
    world.converge().unwrap();
}

#[test]
fn deleting_a_space_that_holds_a_tab_too_large_to_send() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|w| w.show_space("w", "trip").unwrap());
    let tab = world.macs[0].open_tab("https://small.test");
    world.converge().unwrap();
    world.macs[0].edit(|w| {
        w.set_tab_url(&tab, &format!("data:text/html,{}", "x".repeat(1_049_000)))
            .unwrap()
    });
    world.settle().unwrap();
    world.macs[0].edit(|w| w.delete_space("trip").unwrap());
    world.settle().unwrap();
    assert_eq!(world.macs[1].workspace.space_of(&tab).unwrap().id, "trip");
    world.macs[0].edit(|w| w.restore_item("w", &tab).unwrap());
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    world.macs[0].edit(|w| w.archive_item(&tab).unwrap());
    world.converge().unwrap();
    assert!(world.macs[1].workspace.is_archived(&tab));
}

#[test]
fn an_archive_repeated_on_the_other_mac_replaces_the_old_stamp() {
    let (mut world, tab) = World::with_shared_tab();
    let mut batch = None;
    world.macs[0].edit(|w| {
        let (ops, b) = w.clear_today("home").unwrap();
        batch = Some(b);
        ops
    });
    world.converge().unwrap();
    let before = world.macs[0].workspace.items[&tab].clone();
    world.clock += 3_600_000;
    world.macs[1].edit(|w| w.restore_item("w", &tab).unwrap());
    world.send(1);
    world.clock += 3_600_000;
    world.macs[1].edit(|w| w.archive_item(&tab).unwrap());
    world.send(1);
    world.converge().unwrap();
    let after = world.macs[0].workspace.items[&tab].clone();
    assert_ne!(before.lifecycle_changed_at, after.lifecycle_changed_at);
    assert_eq!(
        after.lifecycle_changed_at,
        world.macs[1].workspace.items[&tab].lifecycle_changed_at
    );
    assert!(
        world.macs[0]
            .workspace
            .undo_clear_today("w", &batch.unwrap(), None)
            .unwrap()
            .is_empty()
    );
}


fn invert_folders(outage: bool, change_profile: bool) {
    use ararat_core::model::{SplitSide, Theme};
    let mut world = World::new(2);
    if outage {
        populate(&mut world, RECORDS, &address(), |i| format!("m{i:032x}"));
    }
    let mac = &mut world.macs[0];
    for (folder, parent) in [("zi", "home:pinned"), ("zz", "zi"), ("zf", "zz")] {
        mac.edit(|w| w.create_folder(folder, folder, parent, 0, &[]).unwrap());
    }
    if change_profile {
        mac.edit(|w| {
            let ops = w
                .create_space_in_profile_ops("Work", "work", SECOND)
                .unwrap();
            for op in &ops {
                w.apply(op);
            }
            ops
        });
        mac.edit(|w| w.show_space("w", "work").unwrap());
    }
    let a = mac.open_tab("https://a.test");
    let b = mac.open_tab("https://b.test");
    mac.edit(|w| w.make_split(&a, &b, SplitSide::Right).unwrap().0);
    let split = mac.workspace.items[&a].membership.parent.clone().unwrap();
    let root = if change_profile {
        "work:pinned"
    } else {
        "home:pinned"
    };
    mac.edit(|w| w.move_item(&split, root, 0, false).unwrap());
    world.converge().unwrap();
    if outage {
        world.reopen_without_pins(0);
    }
    world.macs[0].edit(|w| {
        let mut ops = w.move_item("zz", "home:pinned", 0, false).unwrap();
        ops.extend(w.move_item("zi", "zf", 0, true).unwrap());
        ops.extend(w.separate_pane(&a).unwrap());
        if change_profile {
            let mut item = w.items[&a].clone();
            item.profile_id = w.items["zi"].profile_id;
            item.membership.parent = Some("zi".into());
            let op = Op::Put(Record::Item(item));
            w.apply(&op);
            ops.push(op);
        } else {
            ops.extend(w.move_item(&a, "zi", 0, true).unwrap());
        }
        if outage {
            ops.extend(w.clear_today("home").unwrap().0);
        } else {
            let mut item = w.items[&b].clone();
            item.kind = ItemKind::Tab {
                url: address(),
                saved_title: None,
            };
            for i in 0..RECORDS {
                item.id = format!("m{i:032x}");
                item.membership.order = format!("V{i:08}z");
                let op = Op::Put(Record::Item(item.clone()));
                w.apply(&op);
                ops.push(op);
            }
        }
        ops
    });
    if outage {
        world.reopen(0);
    }
    world.macs[0].edit(|w| w.set_theme(Theme::Dark));
    world.converge().unwrap();
    let peer = &world.macs[1].workspace;
    assert_eq!(peer.settings.theme, Theme::Dark);
    for (id, parent) in [
        ("zz", "home:pinned"),
        ("zf", "zz"),
        ("zi", "zf"),
        (a.as_str(), "zi"),
    ] {
        assert_eq!(peer.items[id].membership.parent.as_deref(), Some(parent));
    }
    assert_eq!(peer.items[&a].profile_id, peer.items["zi"].profile_id);
}

#[test]
fn moved_folders_across_an_unchanged_folder() {
    invert_folders(false, false);
}

#[test]
fn former_split_pane_across_an_unchanged_folder_after_pin_loss() {
    invert_folders(true, false);
}

#[test]
fn changed_profile_across_an_unchanged_folder() {
    invert_folders(false, true);
}

#[test]
fn local_section_and_history_changes_do_not_hide_a_shared_title() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab(ORDINARY);
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    let pins = pins(&mac.path);
    let reads = || pins.reads.load(std::sync::atomic::Ordering::SeqCst);
    let before = reads();
    let original = mac.local();
    mac.edit(|w| {
        let ops = vec![
            Op::Put(Record::SectionState { space: "home".into(), collapsed: true }),
            Op::Put(Record::HistoryProfile { item: tab.clone(), profile: ararat_core::model::Profile::Default }),
        ];
        for op in &ops { w.apply(op); }
        ops
    });
    assert_eq!(mac.local(), original);
    assert_eq!(reads(), before);
    mac.edit(|w| {
        let mut ops = w.rename_tab(&tab, "Shared").unwrap();
        let op = Op::Delete(ararat_core::model::Kind::HistoryProfile, tab.clone());
        w.apply(&op);
        ops.push(op);
        ops
    });
    world.settle().unwrap();
    let peer = &world.macs[1].workspace;
    assert_eq!(peer.items[&tab].title.as_deref(), Some("Shared"));
    assert!(!peer.section_collapsed.contains_key("home"));
    assert!(!peer.history_profiles.contains_key(&tab));
}

#[test]
fn folder_and_today_archive_in_action_order_and_undo_only_today() {
    let mut world = World::new(2);
    let mac = &mut world.macs[0];
    let a = mac.open_tab(ORDINARY);
    let b = mac.open_tab(ORDINARY);
    mac.edit(|w| w.create_folder("f", "Folder", "home:pinned", 0, &[a.clone(), b.clone()]).unwrap());
    let today = mac.open_tab(ORDINARY);
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    mac.edit(|w| w.delete_folder("f").unwrap());
    let (ops, batch) = mac.workspace.clear_today("home").unwrap();
    mac.store().write_confirmed(ops).unwrap();
    let stamp = mac.workspace.items[&a].lifecycle_changed_at;
    assert!(batch.changed_at > stamp);
    for id in [&a, &b, &today] {
        assert!(mac.workspace.history_purges.values().any(|(_, item, at)|
            item == id && *at == mac.workspace.items[id].lifecycle_changed_at));
    }
    world.settle().unwrap();
    let mut folder = vec![a, b];
    folder.sort();
    let archive = |w: &ararat_core::model::Workspace| w.archive().iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    for mac in &world.macs {
        assert_eq!(archive(&mac.workspace), [vec![today.clone()], folder.clone()].concat());
        for id in &folder { assert_eq!(mac.workspace.items[id].lifecycle_changed_at, stamp); }
    }
    world.macs[0].edit(|w| w.undo_clear_today("w", &batch, None).unwrap());
    world.settle().unwrap();
    for mac in &world.macs { assert_eq!(archive(&mac.workspace), folder); }
}

fn rows(world: &mut World, mut check: impl FnMut(&ararat_core::model::Workspace, usize)) {
    let mut n = 0;
    while world.macs[0].store().with_replica(|r| Ok(r.pending())).unwrap() != 0 || n == 0 {
        world.sync_with(0, Delivery::LostReceipt).unwrap();
        world.reopen(0);
        world.receive(1).unwrap();
        n += 1;
        check(&world.macs[1].workspace, n);
        assert!(n < 40);
    }
    world.converge().unwrap();
}

fn assert_converged(world: &World) {
    for mac in &world.macs {
        let pending = mac.store().replica_pending().unwrap();
        assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
        assert_eq!(mac.store().with_replica(|r| Ok(r.pending())).unwrap(), 0);
    }
    assert!(world.macs[0].shared() == world.macs[1].shared());
}

#[test]
fn recovery_folder_move_and_space_deletion_preserve_parents() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|w| w.show_space("w", "trip").unwrap());
    world.reopen_without_pins(0);
    populate_long_ids(&mut world);
    world.reopen(0);
    rows(&mut world, |w, _| {
        for item in w
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
        {
            assert_eq!(item.membership.parent.as_deref(), Some("trip:today"));
            assert!(w.last_selected.contains_key(&item.id));
        }
    });
    for mac in &world.macs {
        let tabs: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
            .collect();
        assert_eq!(tabs.len(), RECORDS);
        assert!(tabs.iter().all(|t| t.membership.parent.as_deref() == Some("trip:today")));
        assert!(tabs.iter().all(|t| mac.workspace.last_selected.contains_key(&t.id)));
    }
    assert_converged(&world);
    world.macs[0].edit(|w| {
        let tabs: Vec<_> = w
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
            .map(|t| t.id.clone())
            .collect();
        w.create_folder("zz-folder", "Docs", "trip:pinned", 0, &tabs)
            .unwrap()
    });
    rows(&mut world, |w, n| {
        assert!(w.items.contains_key("zz-folder"));
        let mut moved = 0;
        for item in w
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
        {
            match item.membership.parent.as_deref() {
                Some("zz-folder") => moved += 1,
                Some("trip:today") => {}
                other => panic!("{other:?}"),
            }
            assert_eq!(w.space_of(&item.id).unwrap().id, "trip");
        }
        if n == 1 {
            assert!(moved <= RECORDS);
        }
    });
    for mac in &world.macs {
        let folder = &mac.workspace.items["zz-folder"];
        assert_eq!(folder.title.as_deref(), Some("Docs"));
        assert_eq!(folder.membership.parent.as_deref(), Some("trip:pinned"));
        let tabs: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
            .collect();
        assert_eq!(tabs.len(), RECORDS);
        assert!(tabs.iter().all(|t| t.membership.parent.as_deref() == Some("zz-folder")));
    }
    assert_converged(&world);
    world.macs[0].edit(|w| w.delete_space("trip").unwrap());
    rows(&mut world, |w, n| {
        if n == 1 {
            assert!(w.spaces.iter().any(|s| s.id == "trip"));
        }
        for item in w
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
        {
            assert!(w.is_archived(&item.id) || w.space_of(&item.id).unwrap().id == "trip");
        }
    });
    for mac in &world.macs {
        assert!(!mac.workspace.spaces.iter().any(|s| s.id == "trip"));
        let tabs: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
            .collect();
        assert_eq!(tabs.len(), RECORDS);
        assert!(tabs.iter().all(|t| mac.workspace.is_archived(&t.id)));
    }
    assert_converged(&world);
}

#[test]
fn arc_import_orders_space_folder_and_children_with_activity() {
    use ararat_core::import::{arc_sidebar, bind_imported_items};
    use serde_json::json;
    let mut world = World::new(2);
    let mut source: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/arc-sidebar-synthetic.json")).unwrap();
    let container = &mut source["sidebar"]["containers"][1];
    container["spaces"].as_array_mut().unwrap().truncate(2);
    let children: Vec<_> = (0..RECORDS).map(|n| format!("{n:032x}")).collect();
    container["items"] = json!(["pin-work",{"id":"pin-work","parentID":null,"childrenIds":["zz-docs"],"data":{"itemContainer":{"containerType":{"spaceItems":{"_0":"space-work"}}}}},
        "zz-docs",{"id":"zz-docs","title":"Docs","parentID":"pin-work","childrenIds":children,"data":{"list":{}}},
        "today-work",{"id":"today-work","parentID":null,"childrenIds":[],"data":{"itemContainer":{"containerType":{"spaceItems":{"_0":"space-work"}}}}}]);
    container["topAppsContainerIDs"] = json!([]);
    let items = container["items"].as_array_mut().unwrap();
    let url = address();
    for id in &children {
        items.extend([json!(id),json!({"id":id,"parentID":"zz-docs","childrenIds":[],"data":{"tab":{"savedURL":url,"savedTitle":"Spec"}}})]);
    }
    let (mut imported, _) = arc_sidebar(&source.to_string(), None, None, None, None, None).unwrap();
    world.macs[0].edit(|w| {
        assert!(bind_imported_items(w, &mut imported).is_empty());
        for id in &children {
            imported.last_selected.insert(id.clone(), START);
        }
        let ops = imported.to_ops();
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    rows(&mut world, |w, n| {
        let mut received = 0;
        for id in &children {
            assert_eq!(w.items.contains_key(id), w.last_selected.contains_key(id));
            if let Some(item) = w.items.get(id) {
                received += 1;
                assert_eq!(item.membership.parent.as_deref(), Some("zz-docs"));
                let space = w.space_of(id).unwrap();
                assert_eq!(space.id, "space-work");
                assert_eq!(
                    item.profile_id,
                    w.logical_profile_id(space.profile.directory())
                );
            }
        }
        if n == 1 {
            assert!(received <= RECORDS);
        }
    });
    for mac in &world.macs {
        for id in &children {
            let item = &mac.workspace.items[id];
            assert_eq!(item.membership.parent.as_deref(), Some("zz-docs"));
            let space = mac.workspace.space_of(id).unwrap();
            assert_eq!(space.id, "space-work");
            assert_eq!(
                item.profile_id,
                mac.workspace.logical_profile_id(space.profile.directory())
            );
            assert!(matches!(&item.kind, ItemKind::Tab { url: u, .. } if *u == url));
            assert_eq!(item.title, None);
            assert!(mac.workspace.last_selected.contains_key(id));
        }
    }
    assert_converged(&world);
}

#[test]
fn rule_creation_and_profile_deletion_are_resumable() {
    use ararat_core::{
        model::Profile,
        routing::{Destination, SpaceTarget},
    };
    let mut world = World::new(2);
    let total = RECORDS;
    world.macs[0].edit(|w| {
        let mut ops = Vec::new();
        for i in 0..total {
            let mut rule = rule(w, long_id(i), &Destination::Space(SpaceTarget::MostRecent));
            rule.profile = Profile::from_directory(SECOND);
            let op = Op::Put(Record::RoutingRule {
                order: format!("V{i:08}z"),
                rule,
            });
            w.apply(&op);
            ops.push(op);
        }
        ops
    });
    let count = |w: &ararat_core::model::Workspace| {
        w.routing_rules
            .values()
            .filter(|r| r.rule.profile.directory() == SECOND)
            .count()
    };
    rows(&mut world, |w, n| {
        if n == 1 {
            assert!(count(w) <= total);
        }
    });
    for mac in &world.macs {
        assert_eq!(count(&mac.workspace), total);
    }
    assert_converged(&world);
    world.delete_second_profile(0).unwrap();
    rows(&mut world, |w, _| {
        assert!(count(w) == 0 || w.logical_profile_id(SECOND).is_some());
    });
    for mac in &world.macs {
        assert_eq!(count(&mac.workspace), 0);
        assert!(mac.workspace.routing_rules.is_empty());
    }
    assert_converged(&world);
}

#[test]
fn moving_tabs_after_a_profile_change_keeps_the_whole_change_pending() {
    use ararat_core::{
        import::bind_imported_items,
        model::{Profile, Theme, Workspace},
    };
    let n = RECORDS;
    let tab_id = long_id;
    let mut world = World::new(2);
    world.macs[0].edit(|w| {
        let mut ops = w.create_space("w", "Old", "old").unwrap();
        ops.extend(w.create_space_in_profile_ops("New", "new", SECOND).unwrap());
        for op in &ops {
            w.apply(op);
        }
        ops.extend(w.show_space("w", "home").unwrap());
        ops
    });
    populate(&mut world, n, ORDINARY, tab_id);
    world.converge().unwrap();
    let move_half = |world: &mut World, destination: &str| {
        world.macs[0].edit(|w| {
            let mut ops = Vec::new();
            for i in 1..=n / 2 {
                ops.extend(w.move_item(&tab_id(i), destination, i - 1, false).unwrap());
            }
            ops
        });
    };
    world.macs[0].edit(|w| {
        let mut imported = Workspace::default();
        let mut space = w.spaces.iter().find(|s| s.id == "home").unwrap().clone();
        space.profile = Profile::from_directory(SECOND);
        imported.spaces.push(space.clone());
        let mut ops = bind_imported_items(w, &mut imported);
        ops.push(Op::Put(Record::Space(space)));
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    let child = world.macs[0].open_tab("https://example.test/needs-the-new-profile");
    world.macs[0].edit(|w| w.set_theme(Theme::Dark));
    world.settle().unwrap();
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert!(status.pending.edits > 0);
    assert_eq!(status.pending.sealed, 0);
    assert!(!world.macs[1].workspace.items.contains_key(&child));
    assert_eq!(world.macs[1].workspace.children("home:today").len(), n);
    assert!(world.macs[1].workspace.children("new:today").is_empty());
    for mac in &world.macs {
        assert_eq!(mac.workspace.settings.theme, Theme::Dark);
        let w = &mac.workspace;
        for item in w
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
        {
            let space = w.space_of(&item.id).unwrap();
            assert_eq!(
                item.profile_id,
                w.logical_profile_id(space.profile.directory())
            );
        }
    }
    world.reopen(0);
    assert_eq!(
        world.macs[0]
            .workspace
            .move_item(&tab_id(1), "old:today", 0, false)
            .unwrap_err()
            .0,
        "cannot move across profiles"
    );
    move_half(&mut world, "new:today");
    world.settle().unwrap();
    let owner = &world.macs[0];
    let peer = &world.macs[1];
    let status = owner.store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!((status.pending.sealed, status.pending.edits), (0, 3));
    assert_eq!(owner.workspace.children("new:today").len(), n / 2);
    assert_eq!(owner.workspace.children("home:today").len(), n + 1 - n / 2);
    assert_eq!(peer.workspace.children("home:today").len(), n);
    assert!(peer.workspace.children("new:today").is_empty());
    assert!(!peer.workspace.items.contains_key(&child));
    for mac in &world.macs {
        assert_eq!(mac.workspace.settings.theme, Theme::Dark);
        let tabs: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
            .collect();
        assert!(tabs.iter().all(|t| t.title.is_none()));
        for item in tabs {
            let space = mac.workspace.space_of(&item.id).unwrap();
            assert_eq!(
                item.profile_id,
                mac.workspace.logical_profile_id(space.profile.directory())
            );
        }
    }
    assert!(owner.shared() == peer.shared());
}

#[test]
fn nested_split_arrives_with_all_panes_in_one_row() {
    use ararat_core::model::Orientation;
    let mut world = World::new(2);
    world.macs[0].edit(|w| {
        let mut ops = w.create_tab("w", "https://example.test").unwrap();
        let mut item = w.items[w.selected("w").unwrap()].clone();
        let tab = item.kind.clone();
        for (id, parent, size) in [
            ("a", "home:today", 620000),
            ("b", "z", 0),
            ("c", "y", 250000),
            ("d", "y", 250000),
            ("y", "z", 0),
            ("z", "home:today", 0),
        ] {
            item.id = id.into();
            item.title = Some("x".repeat(size));
            item.membership.parent = Some(parent.into());
            item.kind = if id == "y" || id == "z" {
                ItemKind::Split {
                    orientation: Orientation::Horizontal,
                    width_factors: vec![],
                }
            } else {
                tab.clone()
            };
            ops.push(Op::Put(Record::Item(item.clone())));
        }
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    rows(&mut world, |w, _| {
        for id in ["b", "c", "d", "y"] {
            assert_eq!(w.items.contains_key(id), w.items.contains_key("z"));
        }
    });
    for mac in &world.macs {
        for (id, parent) in [("a", "home:today"), ("b", "z"), ("c", "y"), ("d", "y"), ("y", "z"), ("z", "home:today")] {
            assert_eq!(mac.workspace.items[id].membership.parent.as_deref(), Some(parent));
        }
        assert_eq!(mac.workspace.items["a"].title.as_deref(), Some("x".repeat(620000).as_str()));
        assert_eq!(mac.workspace.items["c"].title.as_deref(), Some("x".repeat(250000).as_str()));
        assert_eq!(mac.workspace.items["b"].title.as_deref(), Some(""));
        assert!(matches!(mac.workspace.items["y"].kind, ItemKind::Split { .. }));
        assert!(matches!(mac.workspace.items["z"].kind, ItemKind::Split { .. }));
    }
    assert_converged(&world);
}

#[test]
fn edits_follow_their_creations_across_outbox_parts() {
    let mut world = World::new(2);
    populate_long_ids(&mut world);
    let id = long_id(RECORDS - 1);
    world.macs[0].edit(|w| w.rename_tab(&id, "last").unwrap());
    world.receive(0).unwrap();
    world.upload(0, Delivery::LostReceipt).unwrap();
    world.reopen(0);
    world.receive(1).unwrap();
    world.converge().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&id];
        assert_eq!(item.title.as_deref(), Some("last"));
        assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == ORDINARY));
    }
    assert_converged(&world);
}

#[test]
fn activity_backfill_and_bulk_purge_keep_visible_activity_with_its_tab() {
    use ararat_core::model::Kind;
    let mut world = World::new(2);
    let n = RECORDS;
    populate(&mut world, n, ORDINARY, long_id);
    rows(&mut world, |w, _| {
        for item in w
            .items
            .values()
            .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
        {
            assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        }
    });
    world.macs[0].edit(|w| w.auto_archive(START).unwrap());
    rows(&mut world, |w, _| {
        assert!(w.last_selected.keys().all(|id| w.items.contains_key(id)));
    });
    for mac in &world.macs {
        assert_eq!(mac.workspace.last_selected.len(), n);
        let tabs: Vec<_> = mac
            .workspace
            .items
            .values()
            .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
            .collect();
        assert_eq!(tabs.len(), n);
        assert!(tabs.iter().all(|item| item.membership.parent.as_deref() == Some("home:today")));
        assert!(tabs.iter().all(|item| item.title.is_none()));
        assert!(tabs.iter().all(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == ORDINARY)));
    }
    assert_converged(&world);
    world.macs[0].edit(|w| {
        let ops: Vec<_> = w
            .last_selected
            .keys()
            .flat_map(|id| {
                [
                    Op::Delete(Kind::LastSelected, id.clone()),
                    Op::Delete(Kind::Item, id.clone()),
                ]
            })
            .collect();
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    rows(&mut world, |w, i| {
        let visible = ararat_core::sync::records::project(w).unwrap();
        let count = visible.keys().filter(|key| key.kind == "item").count();
        if i == 1 {
            assert!(count <= n);
        }
        assert_eq!(
            count,
            visible
                .keys()
                .filter(|key| key.kind == "last_selected")
                .count()
        );
    });
    for mac in &world.macs {
        assert!(
            mac.local()
                .keys()
                .all(|key| key.kind != "item" && key.kind != "last_selected")
        );
    }
    assert_converged(&world);
}

#[test]
fn archiving_below_a_row_and_expiry_leave_the_remaining_tabs_in_today() {
    for expiry in [false, true] {
        let mut world = World::new(2);
        populate_long_ids(&mut world);
        world.converge().unwrap();
        let root = world.macs[0].workspace.spaces[0].today.clone();
        let anchor = world.macs[0].workspace.outline(&root)[0].1.id.clone();
        let now = world.clock + 90 * 24 * 60 * 60 * 1000;
        world.macs[0].edit(|w| {
            if expiry {
                w.auto_archive(now).unwrap()
            } else {
                w.archive_today("home", Some(&anchor)).unwrap().0
            }
        });
        let expected = world.macs[0]
            .workspace
            .items
            .keys()
            .filter(|id| world.macs[0].workspace.is_archived(id))
            .count();
        assert!(expected >= RECORDS - 1);
        let mut previous = 0;
        rows(&mut world, |w, _| {
            let mut archived = 0;
            for item in w
                .items
                .values()
                .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
            {
                if w.is_archived(&item.id) {
                    archived += 1;
                } else {
                    assert_eq!(item.membership.parent.as_ref(), Some(&root));
                }
            }
            assert!(archived >= previous);
            previous = archived;
        });
        assert_eq!(previous, expected);
        for mac in &world.macs {
            let tabs: Vec<_> = mac
                .workspace
                .items
                .values()
                .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
                .collect();
            assert_eq!(tabs.len(), RECORDS);
            let archived = tabs.iter().filter(|item| mac.workspace.is_archived(&item.id)).count();
            assert_eq!(archived, expected);
            for item in tabs {
                assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == ORDINARY));
                assert!(item.title.is_none());
                if !mac.workspace.is_archived(&item.id) {
                    assert_eq!(item.membership.parent.as_ref(), Some(&root));
                }
            }
        }
        assert_converged(&world);
    }
}

#[test]
fn recovery_reorders_and_removes_tabs_without_activity() {
    use ararat_core::model::Kind;
    let mut world = World::new(2);
    let n = RECORDS;
    populate(&mut world, n + 1, ORDINARY, long_id);
    rows(&mut world, |_, _| {});
    world.reopen_without_pins(0);
    world.macs[0].edit(|w| {
        let ops: Vec<_> = (1..=n)
            .map(|i| {
                let mut item = w.items[&long_id(i)].clone();
                item.title = Some(format!("Page {i}"));
                item.membership.order = format!("W{:08}z", n - i);
                Op::Put(Record::Item(item))
            })
            .collect();
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    world.reopen(0);
    rows(&mut world, |w, _| {
        for i in 1..=n {
            let item = &w.items[&long_id(i)];
            if item.title.is_some() {
                assert_eq!(item.membership.order, format!("W{:08}z", n - i));
            } else {
                assert_eq!(item.membership.order, format!("V{i:08}z"));
            }
            assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        }
    });
    for mac in &world.macs {
        for i in 1..=n {
            let item = &mac.workspace.items[&long_id(i)];
            assert_eq!(item.title.as_deref(), Some(format!("Page {i}").as_str()));
            assert_eq!(item.membership.order, format!("W{:08}z", n - i));
            assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        }
    }
    assert_converged(&world);
    world.reopen_without_pins(0);
    world.macs[0].edit(|w| {
        let ops: Vec<_> = (1..=n)
            .map(|i| Op::Delete(Kind::Item, long_id(i)))
            .collect();
        for op in &ops {
            w.apply(op);
        }
        ops
    });
    world.reopen(0);
    let mut remaining = n;
    rows(&mut world, |w, _| {
        let count = (1..=n)
            .filter(|i| w.items.contains_key(&long_id(*i)))
            .count();
        assert!(count <= remaining);
        remaining = count;
    });
    assert_eq!(remaining, 0);
    for mac in &world.macs {
        assert!((1..=n).all(|i| !mac.workspace.items.contains_key(&long_id(i))));
    }
    assert_converged(&world);
}
