mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::model::{ItemKind, Op, Record};
use sync_world::*;


const RECORDS: usize = 400;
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
