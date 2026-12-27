mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{import, model::{Op, Workspace}};
use sync_world::*;

fn sidebar() -> Workspace {
    import::arc_sidebar(
        include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None,
    ).unwrap().0
}

fn bring(x: &mut Workspace) -> Vec<Op> {
    let mut imported = sidebar();
    imported.profile_names.clear();
    let mut ops = x.register_profile_bindings(vec!["Profile 1".into()], false).unwrap();
    ops.extend(import::bind_imported_items(x, &mut imported));
    let more = imported.to_ops();
    for op in &more { x.apply(op); }
    ops.extend(more);
    ops
}

fn check(name: &str, paced: bool, children: &[(&str, &str)], change: impl Fn(&mut World)) -> Vec<String> {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    world.settle().unwrap();
    change(&mut world);
    world.macs[0].edit(bring);
    for (id, parent) in children {
        assert_eq!(world.macs[0].workspace.items[*id].membership.parent.as_deref(), Some(*parent), "{name}");
    }
    if paced { world.macs[0].store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap(); }
    let end = world.converge();
    let mut lost = Vec::new();
    if let Err(stop) = end { lost.push(format!("{name} paced={paced}: {stop:?}")); }
    for (n, mac) in world.macs.iter().enumerate() {
        for (id, parent) in children {
            let got = mac.workspace.items.get(*id).and_then(|i| i.membership.parent.as_deref());
            if got != Some(*parent) { lost.push(format!("{name} paced={paced} mac{n}: {id} is in {got:?}, not {parent}")); }
        }
    }
    lost
}

#[test]
fn importing_arc_again_after_removing_a_folder_or_split_keeps_its_children() {
    let folder = [("folder-docs", "pin-work"), ("tab-spec", "folder-docs")];
    let split = [("split-1", "pin-work"), ("tab-a", "split-1"), ("tab-b", "split-1")];
    let mut lost = Vec::new();
    for paced in [false, true] {
        lost.extend(check("delete folder", paced, &folder, |w| w.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap())));
        lost.extend(check("move out, delete folder", paced, &folder, |w| {
            w.macs[0].edit(|x| x.move_item("tab-spec", "today-work", 0, false).unwrap());
            w.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
        }));
        lost.extend(check("separate pane", paced, &split, |w| w.macs[0].edit(|x| x.separate_pane("tab-a").unwrap())));
        lost.extend(check("delete space", paced, &[folder.as_slice(), &split].concat(), |w| w.macs[0].edit(|x| x.delete_space("space-work").unwrap())));
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

#[test]
fn a_peer_tab_in_a_folder_deleted_and_imported_again_is_shown_where_it_is_shared() {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    let tab = world.macs[0].open_tab("https://tab.test");
    world.settle().unwrap();
    world.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
    world.macs[0].edit(bring);
    world.macs[1].edit(|x| x.move_item(&tab, "folder-docs", 0, false).unwrap());
    world.send(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    let before = places(&world.macs[0].workspace)[&tab].clone();
    world.converge().unwrap();
    let after: Vec<_> = world.macs.iter().map(|m| places(&m.workspace)[&tab].clone()).collect();

    assert_eq!(after, [before.clone(), before]);
}

#[test]
fn receiving_before_import_detects_the_first_macs_renamed_and_moved_tab() {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    world.send(0);
    world.macs[0].edit(|x| x.rename_tab("tab-spec", "Edited").unwrap());
    world.macs[0].edit(|x| x.move_item("tab-spec", "pin-work", 0, false).unwrap());
    world.send(0);
    let arc = sidebar();
    assert!(!import::overlaps(&world.macs[1].workspace, &arc));
    world.send(1);
    assert!(import::overlaps(&world.macs[1].workspace, &arc));
    world.converge().unwrap();
    for mac in &world.macs {
        let tab = &mac.workspace.items["tab-spec"];
        assert_eq!((tab.display_title(), tab.membership.parent.as_deref()), ("Edited", Some("pin-work")));
    }
}
