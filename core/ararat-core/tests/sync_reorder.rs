mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Id, ItemKind, Op, SplitSide, Workspace},
    sync::wire::Key,
};

use sync_world::*;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Container {
    Split,
    Folder,
    Space,
}

struct Scene {
    world: World,
    moved: Id,
    sibling: Id,
    container: Id,
}

const CONTAINERS: [Container; 3] = [Container::Split, Container::Folder, Container::Space];

fn try_scene(container: Container, moved_is_smaller: bool) -> Scene {
    let mut world = World::with_shared_spaces(&["start", "work", "trip"]);
    let mac = &mut world.macs[0];
    mac.edit(|workspace| workspace.show_space("w", "start").unwrap());
    let mut tabs = ["https://a.test", "https://b.test"].map(|url| mac.open_tab(url));
    tabs.sort();
    if !moved_is_smaller {
        tabs.reverse();
    }
    let [moved, sibling] = tabs;
    for tab in [&sibling, &moved] {
        mac.edit(|workspace| workspace.move_item(tab, "start:pinned", 0, false).unwrap());
    }
    let container = match container {
        Container::Space => "start:pinned".to_owned(),
        Container::Folder => {
            let both = [moved.clone(), sibling.clone()];
            mac.edit(|workspace| {
                workspace
                    .create_folder("folder", "Folder", "start:pinned", 0, &both)
                    .unwrap()
            });
            "folder".to_owned()
        }
        Container::Split => {
            mac.edit(|workspace| {
                workspace
                    .make_split(&moved, &sibling, SplitSide::Left)
                    .unwrap()
                    .0
            });
            parent(&mac.workspace, &moved)
        }
    };
    world.settle().unwrap();
    for mac in &world.macs {
        for tab in [&moved, &sibling] {
            assert_eq!(parent(&mac.workspace, tab), container);
        }
    }
    Scene {
        world,
        moved,
        sibling,
        container,
    }
}

fn scene(container: Container, moved_is_smaller: bool) -> Scene {
    loop {
        let scene = try_scene(container, moved_is_smaller);
        if container != Container::Split || (scene.moved < scene.container) == moved_is_smaller {
            return scene;
        }
    }
}

fn every_scene_of(containers: &[Container], check: impl Fn(Scene, usize) -> Result<(), String>) {
    let mut failures = Vec::new();
    for container in containers {
        for moved_is_smaller in [false, true] {
            for first in [0, 1] {
                if let Err(error) = check(scene(*container, moved_is_smaller), first) {
                    failures.push(format!(
                        "{container:?}, moved id smaller {moved_is_smaller}, Mac {first} sends first: {error}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn every_scene(check: impl Fn(Scene, usize) -> Result<(), String>) {
    every_scene_of(&CONTAINERS, check);
}

fn parent(workspace: &Workspace, id: &str) -> Id {
    workspace.items[id].membership.parent.clone().unwrap()
}

fn place(workspace: &Workspace, id: &str) -> (Id, String) {
    let order = workspace.items[id].membership.order.clone();
    (parent(workspace, id), order)
}

fn shared_place(mac: &Mac, id: &str) -> (Id, String) {
    let body: serde_json::Value =
        serde_json::from_slice(&mac.shared()[&Key::v1("item", id)]).unwrap();
    let text = |field: &str| body["membership"][field].as_str().unwrap().to_owned();
    (text("parent"), text("order"))
}

fn reorder(workspace: &mut Workspace, id: &str) -> Vec<Op> {
    let before = place(workspace, id);
    let siblings = workspace.children(&before.0);
    let last = siblings.last().unwrap().id == id;
    let index = if last { 0 } else { siblings.len() - 1 };
    let in_split = workspace.outermost_split(id).is_some();
    let ops = if in_split {
        workspace.move_pane(id, !last).unwrap()
    } else {
        workspace.move_item(id, &before.0, index, false).unwrap()
    };
    let after = place(workspace, id);
    assert_eq!(after.0, before.0);
    assert_ne!(after.1, before.1);
    ops
}

fn both_show(world: &mut World, id: &str, wanted: &(Id, String)) -> Result<(), String> {
    world.converge().map_err(|stop| format!("{stop:?}"))?;
    for mac in &world.macs {
        let shared = shared_place(mac, id);
        if shared != *wanted {
            return Err(format!("wanted {wanted:?}, shared {shared:?}"));
        }
        if mac.workspace.is_archived(id) || mac.workspace.space_of(id).is_none() {
            return Err("not in the sidebar".into());
        }
        let shown = place(&mac.workspace, id);
        if shown != *wanted {
            return Err(format!("wanted {wanted:?}, shown {shown:?}"));
        }
    }
    Ok(())
}

fn send_in_turn(world: &mut World, first: usize) {
    world.send(first);
    world.send(1 - first);
}

#[test]
fn a_tab_moved_to_another_space_stays_there_when_the_other_mac_reorders_it() {
    every_scene(|mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        world.macs[0].edit(|workspace| reorder(workspace, moved));
        world.macs[1]
            .edit(|workspace| workspace.move_item(moved, "work:pinned", 0, false).unwrap());
        let wanted = place(&world.macs[1].workspace, moved);
        assert_eq!(wanted.0, "work:pinned");
        send_in_turn(world, first);
        both_show(world, moved, &wanted)
    });
}

#[test]
fn a_pane_taken_out_of_a_split_stays_out_when_the_other_mac_reorders_it() {
    every_scene_of(&[Container::Split], |mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        world.macs[0].edit(|workspace| reorder(workspace, moved));
        world.macs[1].edit(|workspace| workspace.separate_pane(moved).unwrap());
        let wanted = place(&world.macs[1].workspace, moved);
        assert_eq!(wanted.0, "start:today");
        send_in_turn(world, first);
        both_show(world, moved, &wanted)
    });
}

#[test]
fn of_two_moves_to_other_spaces_the_one_sent_last_stays() {
    every_scene(|mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        let places = [(0, "trip:pinned"), (1, "work:pinned")].map(|(mac, to)| {
            world.macs[mac].edit(|workspace| workspace.move_item(moved, to, 0, false).unwrap());
            place(&world.macs[mac].workspace, moved)
        });
        send_in_turn(world, first);
        both_show(world, moved, &places[1 - first])
    });
}

#[test]
fn a_title_given_together_with_a_new_order_arrives_where_the_tab_was_moved() {
    every_scene(|mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        world.macs[0].edit(|workspace| {
            let mut ops = reorder(workspace, moved);
            ops.extend(workspace.rename_tab(moved, "Mine").unwrap());
            ops
        });
        world.macs[1]
            .edit(|workspace| workspace.move_item(moved, "work:pinned", 0, false).unwrap());
        let wanted = place(&world.macs[1].workspace, moved);
        send_in_turn(world, first);
        both_show(world, moved, &wanted)?;
        for mac in &world.macs {
            let title = mac.workspace.items[moved.as_str()].title.as_deref();
            if title != Some("Mine") {
                return Err(format!("the title is {title:?}"));
            }
        }
        Ok(())
    });
}

#[test]
fn a_reorder_arrives_when_the_other_mac_leaves_the_tab_in_its_place() {
    every_scene(|mut scene, first| {
        let Scene {
            world,
            moved,
            sibling,
            ..
        } = &mut scene;
        world.macs[0].edit(|workspace| reorder(workspace, moved));
        world.macs[1].edit(|workspace| workspace.rename_tab(moved, "Theirs").unwrap());
        world.macs[1].edit(|workspace| workspace.rename_tab(sibling, "Theirs").unwrap());
        let wanted = place(&world.macs[0].workspace, moved);
        send_in_turn(world, first);
        both_show(world, moved, &wanted)
    });
}

#[test]
fn a_reorder_after_a_move_of_the_same_mac_arrives_with_the_move() {
    every_scene(|mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        world.macs[0].edit(|workspace| {
            workspace.show_space("w", "trip").unwrap();
            workspace.create_tab("w", "https://c.test").unwrap()
        });
        world.macs[0].edit(|workspace| workspace.move_item(moved, "trip:today", 0, false).unwrap());
        world.macs[0].edit(|workspace| reorder(workspace, moved));
        world.macs[1]
            .edit(|workspace| workspace.move_item(moved, "work:pinned", 0, false).unwrap());
        let places = [0, 1].map(|mac| place(&world.macs[mac].workspace, moved));
        send_in_turn(world, first);
        both_show(world, moved, &places[1 - first])
    });
}

fn two_tabs(container: &str) -> (World, Id) {
    let mut world = World::with_shared_spaces(&["start", "work"]);
    let mac = &mut world.macs[0];
    mac.edit(|workspace| workspace.show_space("w", "start").unwrap());
    let [moved, other] = ["https://a.test", "https://b.test"].map(|url| mac.open_tab(url));
    match container {
        "folder" => mac.edit(|workspace| {
            let both = [moved.clone(), other.clone()];
            workspace.create_folder("folder", "Folder", "start:pinned", 0, &both).unwrap()
        }),
        "split" => mac.edit(|workspace| {
            workspace.make_split(&moved, &other, SplitSide::Left).unwrap().0
        }),
        _ => {}
    }
    world.settle().unwrap();
    (world, moved)
}

fn to_work(workspace: &mut Workspace, id: &str) -> Vec<Op> {
    workspace.move_item(id, "work:pinned", 0, false).unwrap()
}

fn moved_tab_stays(container: &str, rename: bool, leave: impl Fn(&mut Workspace, &str) -> Vec<Op>) {
    let (mut world, moved) = two_tabs(container);
    world.macs[0].edit(|workspace| {
        let mut ops = reorder(workspace, &moved);
        if rename {
            ops.extend(workspace.rename_tab(&moved, "Mine").unwrap());
        }
        ops
    });
    world.macs[1].edit(|workspace| leave(workspace, &moved));
    let place = &world.macs[1].workspace.items[moved.as_str()].membership;
    let wanted = (place.parent.clone().unwrap(), place.order.clone());
    world.send(1);
    world.send(0);
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(shared_place(mac, &moved), wanted);
        if rename {
            assert_eq!(mac.workspace.items[moved.as_str()].title.as_deref(), Some("Mine"));
        }
    }
}

#[test]
fn reordering_in_a_space_keeps_the_other_macs_move() {
    moved_tab_stays("space", false, to_work);
}

#[test]
fn reordering_in_a_folder_keeps_the_other_macs_move() {
    moved_tab_stays("folder", false, to_work);
}

#[test]
fn reordering_in_a_split_keeps_the_other_macs_move() {
    moved_tab_stays("split", false, to_work);
}

#[test]
fn reordering_and_renaming_keeps_the_other_macs_move_and_the_title() {
    moved_tab_stays("folder", true, to_work);
}

#[test]
fn reordering_a_pane_keeps_the_place_where_the_other_mac_took_it_out() {
    moved_tab_stays("split", false, |workspace, id| workspace.separate_pane(id).unwrap());
}

#[test]
fn reordering_while_the_title_is_held_keeps_the_other_macs_move() {
    let (mut world, moved) = two_tabs("space");
    let huge = format!("data:text/html,{}", "x".repeat(1_049_000));
    world.macs[0].edit(|workspace| workspace.rename_tab(&moved, &huge).unwrap());
    world.macs[0].edit(|workspace| reorder(workspace, &moved));
    world.sync(0).unwrap();
    world.macs[1].edit(|workspace| to_work(workspace, &moved));
    let wanted = place(&world.macs[1].workspace, &moved);
    world.send(1);
    world.receive(0).unwrap();
    world.sync(0).unwrap();
    world.macs[0].edit(|workspace| workspace.rename_tab(&moved, "Fits").unwrap());
    both_show(&mut world, &moved, &wanted).unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[moved.as_str()].title.as_deref(), Some("Fits"));
    }
}

#[test]
fn reordering_after_a_lost_reply_keeps_the_other_macs_move() {
    for delivery in [Delivery::LostReceipt, Delivery::LostRequest] {
        let (mut world, moved) = two_tabs("space");
        world.macs[0].edit(|workspace| reorder(workspace, &moved));
        world.sync_with(0, delivery).unwrap();
        world.macs[1].edit(|workspace| to_work(workspace, &moved));
        let wanted = place(&world.macs[1].workspace, &moved);
        world.send(1);
        world.send(0);
        both_show(&mut world, &moved, &wanted).unwrap_or_else(|error| panic!("{delivery:?}: {error}"));
    }
}

#[test]
fn reordering_when_the_shared_parent_is_deleted_uses_the_current_rules() {
    let (mut folder_world, folder_tab) = two_tabs("folder");
    folder_world.macs[0].edit(|workspace| reorder(workspace, &folder_tab));
    folder_world.macs[1].edit(|workspace| workspace.delete_folder("folder").unwrap());
    folder_world.send(1);
    folder_world.receive(0).unwrap();
    folder_world.send(0);
    folder_world.converge().unwrap();
    for mac in &folder_world.macs {
        assert_eq!(parent(&mac.workspace, &folder_tab), "start:today");
        assert_eq!(shared_place(mac, &folder_tab).0, "start:today");
    }

    let (mut space_world, space_tab) = two_tabs("space");
    space_world.macs[0].edit(|workspace| reorder(workspace, &space_tab));
    space_world.macs[1].edit(|workspace| workspace.delete_space("start").unwrap());
    space_world.send(1);
    space_world.receive(0).unwrap();
    space_world.send(0);
    space_world.converge().unwrap();
    for mac in &space_world.macs {
        assert!(mac.workspace.is_archived(&space_tab));
    }
}

#[test]
fn changing_space_identity_is_refused_before_it_can_block_sync() {
    let mut world = World::new(2);
    let home = world.macs[0].workspace.spaces.iter().find(|space| space.id == "home");
    let mut changed = home.unwrap().clone();
    std::mem::swap(&mut changed.today, &mut changed.pinned);
    let written = world.macs[0]
        .store()
        .write_confirmed(vec![Op::Put(ararat_core::model::Record::Space(changed))]);
    assert_eq!(written.unwrap_err().0, "Cannot change entity identity");
    world.reopen(0);
    let synced = world.sync(0);
    assert!(synced.is_ok(), "{synced:?}");
    world.assert_both_still_send();
}

#[test]
fn reordering_while_deleting_the_folder_the_other_mac_moved_the_tab_into_keeps_the_order() {
    for one_write in [false, true] {
        let (mut world, moved) = two_tabs("space");
        world.macs[0]
            .edit(|workspace| workspace.create_folder("f2", "F2", "start:pinned", 0, &[]).unwrap());
        world.settle().unwrap();
        world.macs[1].edit(|workspace| workspace.move_item(&moved, "f2", 0, false).unwrap());
        world.send(1);
        world.macs[0].edit(|workspace| {
            let mut ops = reorder(workspace, &moved);
            if one_write {
                ops.extend(workspace.delete_folder("f2").unwrap());
            }
            ops
        });
        if !one_write {
            world.macs[0].edit(|workspace| workspace.delete_folder("f2").unwrap());
        }
        let wanted = place(&world.macs[0].workspace, &moved);
        assert_eq!(wanted.0, "start:today");
        world.send(0);
        both_show(&mut world, &moved, &wanted)
            .unwrap_or_else(|error| panic!("one write {one_write}: {error}"));
    }
}

#[test]
fn reordering_while_dissolving_the_split_the_other_mac_moved_the_tab_into_keeps_the_order() {
    for one_write in [false, true] {
        let (mut world, moved, left) = {
            let mut world = World::with_shared_spaces(&["start", "work"]);
            let mac = &mut world.macs[0];
            mac.edit(|workspace| workspace.show_space("w", "start").unwrap());
            mac.open_tab("https://b.test");
            let moved = mac.open_tab("https://a.test");
            let left = mac.open_tab("https://l.test");
            let right = mac.open_tab("https://r.test");
            mac.edit(|workspace| {
                workspace.make_split(&left, &right, SplitSide::Left).unwrap().0
            });
            world.settle().unwrap();
            (world, moved, left)
        };
        world.macs[1]
            .edit(|workspace| workspace.make_split(&moved, &left, SplitSide::Left).unwrap().0);
        world.send(1);
        world.macs[0].edit(|workspace| {
            let mut ops = reorder(workspace, &moved);
            if one_write {
                ops.extend(workspace.separate_pane(&left).unwrap());
            }
            ops
        });
        if !one_write {
            world.macs[0].edit(|workspace| workspace.separate_pane(&left).unwrap());
        }
        let wanted = place(&world.macs[0].workspace, &moved);
        assert_eq!(wanted.0, "start:today");
        world.send(0);
        both_show(&mut world, &moved, &wanted)
            .unwrap_or_else(|error| panic!("one write {one_write}: {error}"));
    }
}

fn three_spaces_tab() -> (World, Id, Id) {
    let mut world = World::with_shared_spaces(&["start", "work", "trip"]);
    let mac = &mut world.macs[0];
    mac.edit(|workspace| workspace.show_space("w", "start").unwrap());
    let sibling = mac.open_tab("https://b.test");
    let moved = mac.open_tab("https://a.test");
    world.settle().unwrap();
    (world, moved, sibling)
}

fn move_away_and_back(world: &mut World, moved: &str, one_write: bool) {
    if one_write {
        world.macs[0].edit(|workspace| {
            let mut ops = workspace.move_item(moved, "work:pinned", 0, false).unwrap();
            let index = workspace.children("start:today").len();
            ops.extend(workspace.move_item(moved, "start:today", index, false).unwrap());
            ops
        });
    } else {
        world.macs[0].edit(|workspace| workspace.move_item(moved, "work:pinned", 0, false).unwrap());
        world.macs[0].edit(|workspace| {
            let index = workspace.children("start:today").len();
            workspace.move_item(moved, "start:today", index, false).unwrap()
        });
    }
}

#[test]
fn moving_a_tab_away_and_back_before_sending_keeps_the_other_macs_move() {
    for one_write in [false, true] {
        let (mut world, moved, _) = three_spaces_tab();
        move_away_and_back(&mut world, &moved, one_write);
        world.macs[1].edit(|workspace| workspace.move_item(&moved, "trip:pinned", 0, false).unwrap());
        let wanted = place(&world.macs[1].workspace, &moved);
        assert_eq!(wanted.0, "trip:pinned");
        world.send(1);
        world.send(0);
        both_show(&mut world, &moved, &wanted)
            .unwrap_or_else(|error| panic!("one write {one_write}: {error}"));
    }
}

#[test]
fn moving_a_tab_away_and_back_while_held_keeps_the_other_macs_move_with_or_without_a_receive() {
    for one_write in [false, true] {
        for intervening_receive in [false, true] {
            let (mut world, moved, sibling) = three_spaces_tab();
            let huge = format!("data:text/html,{}", "x".repeat(1_049_000));
            world.macs[0].edit(|workspace| workspace.rename_tab(&moved, &huge).unwrap());
            world.sync(0).unwrap();
            move_away_and_back(&mut world, &moved, one_write);
            if intervening_receive {
                world.macs[1].edit(|workspace| workspace.rename_tab(&sibling, "Other").unwrap());
                world.send(1);
                world.sync(0).unwrap();
            }
            world.macs[1].edit(|workspace| workspace.move_item(&moved, "trip:pinned", 0, false).unwrap());
            let wanted = place(&world.macs[1].workspace, &moved);
            assert_eq!(wanted.0, "trip:pinned");
            world.send(1);
            world.send(0);
            world.macs[0].edit(|workspace| workspace.rename_tab(&moved, "Fits").unwrap());
            both_show(&mut world, &moved, &wanted).unwrap_or_else(|error| {
                panic!("one write {one_write}, intervening receive {intervening_receive}: {error}")
            });
        }
    }
}

#[test]
fn a_recreated_restore_reports_the_oversized_title_and_syncs_the_page() {
    let (mut world, moved) = two_tabs("space");
    world.macs[0].edit(|workspace| workspace.archive_item(&moved).unwrap());
    world.settle().unwrap();
    let huge = format!("data:text/html,{}", "x".repeat(1_049_000));
    world.macs[0].edit(|workspace| workspace.rename_tab(&moved, &huge).unwrap());
    world.sync(0).unwrap();
    world.macs[0].edit(|workspace| workspace.restore_item("w", &moved).unwrap());
    world.macs[1].edit(|workspace| workspace.delete_archive_item(&moved).unwrap());
    world.send(1);
    world.send(0);
    assert!(!world.macs[0].workspace.items.contains_key(&moved));
    let again: Vec<_> = world.macs[0]
        .workspace
        .items
        .values()
        .filter(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://a.test"))
        .map(|item| item.id.clone())
        .collect();
    assert_eq!(again.len(), 1);
    let recreated = again[0].clone();
    assert!(world.macs[0].workspace.items[&recreated].title.is_none());
    assert!(world.macs[0].store().with_replica(|r| Ok(matches!(r.notices(),
        [ararat_core::sync::replica::Notice::RestoreDiscarded { key, title, .. }]
            if key.id == moved && title == &huge
    ))).unwrap());
    assert_eq!(world.macs[0].workspace.selected("w"), Some(recreated.as_str()));
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 0);
    let other = world.macs[0]
        .workspace
        .items
        .values()
        .find(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://b.test"))
        .unwrap()
        .id
        .clone();
    world.macs[0].edit(|workspace| workspace.rename_tab(&other, "Other").unwrap());
    world.send(0);
    world.receive(1).unwrap();
    assert_eq!(world.macs[1].workspace.items[&other].title.as_deref(), Some("Other"));
    assert!(world.macs[1].workspace.items[&recreated].title.is_none());
    world.macs[0].edit(|workspace| workspace.rename_tab(&recreated, "Fits").unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&recreated].title.as_deref(), Some("Fits"));
    }
}

#[test]
fn returning_to_the_original_parent_does_not_pack_unrelated_edits() {
    let (mut world, moved, _) = three_spaces_tab();
    move_away_and_back(&mut world, &moved, false);
    for i in 0..12 {
        world.macs[0].edit(|w| w.create_folder(&format!("f{i}"), "F", "start:pinned", 0, &[]).unwrap());
    }
    world.sync_with(0, Delivery::LostRequest).unwrap();
    let pending = world.macs[0].store().with_replica(|r| Ok(r.send_status()?.pending)).unwrap();
    assert_eq!(pending.items, 12);
    assert_eq!(pending.sealed, 2);
}

#[test]
fn returning_across_a_clear_keeps_the_other_macs_move() {
    let (mut world, moved, sibling) = three_spaces_tab();
    let gone = world.macs[0].open_tab("https://gone.test");
    world.macs[0].edit(|w| w.archive_item(&gone).unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|w| w.move_item(&moved, "work:pinned", 0, false).unwrap());
    world.macs[0].store().with_replica(|r| r.clear_archive(std::slice::from_ref(&gone))).unwrap();
    world.reopen(0);
    world.macs[0].edit(|w| w.move_item(&moved, "start:today", 1, false).unwrap());
    world.macs[1].edit(|w| w.move_item(&moved, "trip:pinned", 0, false).unwrap());
    let wanted = place(&world.macs[1].workspace, &moved);
    world.send(1);
    both_show(&mut world, &moved, &wanted).unwrap();
    assert!(!world.macs[1].workspace.items.contains_key(&gone));
    assert!(world.macs[1].workspace.items.contains_key(&sibling));
}

#[test]
fn returning_across_a_large_import_keeps_the_other_macs_move() {
    let (mut world, moved, sibling) = three_spaces_tab();
    world.macs[0].edit(|w| w.rename_tab(&sibling, "Other").unwrap());
    world.macs[0].edit(|w| w.move_item(&moved, "work:pinned", 0, false).unwrap());
    world.macs[0].edit(|w| {
        let mut tab = w.items[&sibling].clone();
        (0..2100).map(|i| {
            tab.id = format!("import{i}");
            tab.membership.order = format!("V{i:08}z");
            let op = Op::Put(ararat_core::model::Record::Item(tab.clone()));
            w.apply(&op);
            op
        }).collect()
    });
    world.macs[0].edit(|w| w.move_item(&moved, "start:today", 1, false).unwrap());
    world.macs[0].store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap();
    world.macs[1].edit(|w| w.move_item(&moved, "trip:pinned", 0, false).unwrap());
    let wanted = place(&world.macs[1].workspace, &moved);
    world.send(1);
    world.sync_with(0, Delivery::LostReceipt).unwrap();
    world.sync(1).unwrap();
    assert_eq!(shared_place(&world.macs[1], &moved), wanted);
}

#[test]
fn an_earlier_send_does_not_hide_a_peer_move_after_a_return() {
    let (mut world, moved, sibling) = three_spaces_tab();
    world.macs[0].edit(|w| w.rename_tab(&sibling, "Other").unwrap());
    move_away_and_back(&mut world, &moved, false);
    world.macs[1].edit(|w| w.move_item(&moved, "trip:pinned", 0, false).unwrap());
    world.send(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    assert_eq!(place(&world.macs[0].workspace, &moved), place(&world.macs[1].workspace, &moved));
}

#[test]
fn returning_after_an_interrupted_move_depends_on_acceptance() {
    for paced in [false, true] {
        for delivery in [Delivery::LostReceipt, Delivery::LostRequest] {
            let (mut world, moved, sibling) = three_spaces_tab();
            let mac = &mut world.macs[0];
            if paced {
                mac.edit(|w| w.rename_tab(&sibling, "Other").unwrap());
                mac.store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap();
            }
            mac.edit(|w| w.move_item(&moved, "work:pinned", 0, false).unwrap());
            world.sync_with(0, delivery).unwrap();
            world.macs[0].edit(|w| w.move_item(&moved, "start:today", 1, false).unwrap());
            world.macs[1].edit(|w| w.move_item(&moved, "trip:pinned", 0, false).unwrap());
            world.send(1);
            world.settle().unwrap();
            world.clock += 5 * 60_000;
            world.converge().unwrap();
            for mac in &world.macs {
                let expected = match delivery {
                    Delivery::LostRequest => "trip:pinned",
                    _ => "start:today",
                };
                assert_eq!(parent(&mac.workspace, &moved), expected, "{paced} {delivery:?}");
                if paced {
                    assert_eq!(mac.workspace.items[&sibling].title.as_deref(), Some("Other"));
                }
            }
        }
    }
}

#[test]
fn remote_deletion_after_offline_rename() { remote_deletion("offline"); }

#[test]
fn remote_deletion_during_rename() { remote_deletion("rename"); }

#[test]
fn remote_deletion_during_navigation() { remote_deletion("navigate"); }

#[test]
fn remote_deletion_respects_local_archive_and_delete() {
    remote_deletion("archive");
    remote_deletion("delete");
}

fn remote_deletion(edit: &str) {
    use ararat_core::sync::replica::Notice;
    let huge = "あ".repeat(350_000);
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| w.rename_tab(&tab, &huge).unwrap());
    if edit != "offline" { world.settle().unwrap(); }
    world.macs[1].edit(|w| w.archive_item(&tab).unwrap());
    world.send(1);
    assert!(world.macs[1].store().queue_replica_clear("w".into(), [tab.clone()].into(), true).unwrap());
    world.send(1);
    if edit != "offline" {
        let db = rusqlite::Connection::open(&world.macs[0].path).unwrap();
        db.execute_batch(&format!("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            WHEN NOT EXISTS(SELECT 1 FROM records WHERE kind='item' AND id='{tab}')
            BEGIN SELECT RAISE(ABORT,'interrupted'); END")).unwrap();
        assert!(world.receive(0).is_err());
        db.execute_batch("DROP TRIGGER interrupt").unwrap();
        match edit {
            "rename" => world.macs[0].edit(|w| w.rename_tab(&tab, "Fits").unwrap()),
            "navigate" => world.macs[0].edit(|w| w.set_tab_url(&tab, "https://shared.test/next").unwrap()),
            _ => {
                world.macs[0].edit(|w| w.archive_item(&tab).unwrap());
                if edit == "delete" { world.macs[0].edit(|w| w.delete_archive_item(&tab).unwrap()); }
            }
        }
        world.reopen(0);
    }
    world.receive(0).unwrap();
    world.settle().unwrap();
    let view = &world.macs[0].workspace;
    let pages: Vec<_> = view.items.values().filter(|i| matches!(&i.kind,
        ItemKind::Tab { url, .. } if url.starts_with("https://shared.test"))).collect();
    if matches!(edit, "archive" | "delete") {
        assert!(pages.iter().all(|i| view.is_archived(&i.id)));
        return;
    }
    assert_eq!(pages.len(), 1);
    let page = pages[0];
    assert_eq!(view.selected("w"), Some(page.id.as_str()), "{edit}");
    assert!(!view.is_archived(&page.id));
    assert!(page.title.as_deref() == (edit == "rename").then_some("Fits"));
    let expected = if edit == "navigate" { "https://shared.test/next" } else { "https://shared.test" };
    assert!(matches!(&page.kind, ItemKind::Tab { url, .. } if url == expected));
    assert!(matches!(world.macs[0].store().replica_notices().unwrap().1.as_slice(),
        [Notice::RestoreDiscarded { title, url: Some(url), .. }] if title == &huge && url == "https://shared.test"));
    assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 0);
}
