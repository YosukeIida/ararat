mod sync_support;
mod sync_world;

use ararat_core::{
    model::{Id, Op, SplitSide, Workspace},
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

fn both_share(world: &mut World, id: &str, wanted: &(Id, String)) -> Result<(), String> {
    world.converge().map_err(|stop| format!("{stop:?}"))?;
    for mac in &world.macs {
        let shared = shared_place(mac, id);
        if shared != *wanted {
            return Err(format!("wanted {wanted:?}, shared {shared:?}"));
        }
        if mac.workspace.is_archived(id) || mac.workspace.space_of(id).is_none() {
            return Err("not in the sidebar".into());
        }
    }
    Ok(())
}

fn both_show(world: &mut World, id: &str, wanted: &(Id, String)) -> Result<(), String> {
    both_share(world, id, wanted)?;
    for mac in &world.macs {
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
fn a_reorder_and_a_move_signed_apart_end_with_the_one_signed_last() {
    every_scene(|mut scene, first| {
        let Scene { world, moved, .. } = &mut scene;
        world.macs[0].edit(|workspace| reorder(workspace, moved));
        world.macs[1]
            .edit(|workspace| workspace.move_item(moved, "work:pinned", 0, false).unwrap());
        let places = [0, 1].map(|mac| place(&world.macs[mac].workspace, moved));
        world.sign_without_seeing_each_other([first, 1 - first]);
        both_share(world, moved, &places[1 - first])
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

fn shown_outside_its_deleted_folder() -> (World, Id) {
    let mut world = World::with_shared_spaces(&["work"]);
    let tab = world.macs[0].open_tab("https://a.test");
    world.macs[0].open_tab("https://b.test");
    world.macs[0].edit(|workspace| {
        workspace
            .create_folder("folder", "Folder", "home:pinned", 0, &[])
            .unwrap()
    });
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.delete_folder("folder").unwrap());
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "folder", 0, false).unwrap());
    world.sign_without_seeing_each_other([0, 1]);
    world.settle().unwrap();
    for mac in &world.macs {
        assert_eq!(shared_place(mac, &tab).0, "folder");
        assert_eq!(parent(&mac.workspace, &tab), "home:today");
    }
    (world, tab)
}

#[test]
fn a_tab_shown_outside_its_deleted_folder_can_be_reordered() {
    for mac in [0, 1] {
        let (mut world, tab) = shown_outside_its_deleted_folder();
        world.macs[mac].edit(|workspace| reorder(workspace, &tab));
        let wanted = place(&world.macs[mac].workspace, &tab);
        world.macs[1 - mac].edit(|workspace| workspace.rename_tab(&tab, "Theirs").unwrap());
        world.send(1 - mac);
        both_show(&mut world, &tab, &wanted).unwrap();
    }
}

#[test]
fn a_tab_shown_outside_its_deleted_folder_stays_where_the_other_mac_moved_it() {
    for mac in [0, 1] {
        let (mut world, tab) = shown_outside_its_deleted_folder();
        world.macs[mac].edit(|workspace| reorder(workspace, &tab));
        world.macs[1 - mac]
            .edit(|workspace| workspace.move_item(&tab, "work:pinned", 0, false).unwrap());
        let wanted = place(&world.macs[1 - mac].workspace, &tab);
        world.send(1 - mac);
        both_show(&mut world, &tab, &wanted).unwrap();
    }
}

#[test]
fn a_reorder_outside_a_deleted_folder_still_yields_to_a_move_after_sync_and_restart() {
    reorder_then_receive_move(shown_outside_its_deleted_folder);
}

#[test]
fn a_reorder_outside_a_dissolved_split_yields_to_a_move_after_sync_and_restart() {
    reorder_then_receive_move(|| {
        let mut world = World::with_shared_spaces(&["work"]);
        let a = world.macs[0].open_tab("https://a.test");
        let b = world.macs[0].open_tab("https://b.test");
        let tab = world.macs[0].open_tab("https://c.test");
        world.macs[0].edit(|x| x.make_split(&a, &b, SplitSide::Right).unwrap().0);
        world.settle().unwrap();
        let split = world.macs[0].workspace.outermost_split(&a).unwrap();
        world.macs[0].edit(|x| x.separate_pane(&a).unwrap());
        world.macs[1].edit(|x| x.make_split(&tab, &b, SplitSide::Right).unwrap().0);
        world.sign_without_seeing_each_other([0, 1]);
        world.converge().unwrap();
        for mac in &world.macs {
            assert_eq!(shared_place(mac, &tab).0, split);
            assert_eq!(parent(&mac.workspace, &tab), "home:today");
        }
        (world, tab)
    });
}

fn reorder_then_receive_move(setup: impl Fn() -> (World, Id)) {
    for first in [0, 1] {
        let (mut world, tab) = setup();
        world.macs[0].edit(|workspace| {
            let other = workspace
                .children("home:today")
                .into_iter()
                .find(|item| item.id != tab)
                .unwrap()
                .id
                .clone();
            workspace.rename_tab(&other, "Renamed").unwrap()
        });
        world.macs[0].edit(|workspace| reorder(workspace, &tab));
        assert!(world.sync(0).unwrap());
        assert_eq!(world.macs[0].store().sync_pending().unwrap().queued, 1);
        world.reopen(0);
        world.macs[1].edit(|workspace| workspace.move_item(&tab, "work:pinned", 0, false).unwrap());
        let wanted = place(&world.macs[1].workspace, &tab);
        send_in_turn(&mut world, first);
        both_show(&mut world, &tab, &wanted).unwrap();
    }
}

#[test]
fn restoring_and_reordering_a_tab_without_a_shared_place_does_not_stop_sync() {
    let mut world = World::new(3);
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
    let tab = world.macs[0].open_tab("https://a.test");
    world.macs[0].open_tab("https://b.test");
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.settle().unwrap();
    world.macs[1].edit(|workspace| workspace.delete_space("work").unwrap());
    world.macs[2].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
    world.send(1);
    world.send(2);
    let detached: serde_json::Value =
        serde_json::from_slice(&world.macs[2].shared()[&Key::v1("item", &tab)]).unwrap();
    assert!(detached["membership"]["parent"].is_null());
    world.reopen_without_pins(0);
    world.macs[0].edit(|workspace| workspace.restore_item("w", &tab).unwrap());
    world.macs[0].edit(|workspace| reorder(workspace, &tab));
    world.converge().unwrap();
    for mac in &world.macs {
        assert!(mac.workspace.is_archived(&tab));
    }
}

#[test]
fn visits_stay_separate_across_a_received_reorder_or_tree_repair() {
    for repair in [true, false] {
        let (mut world, tab) = if repair {
            shown_outside_its_deleted_folder()
        } else {
            let Scene { world, moved, .. } = scene(Container::Space, true);
            (world, moved)
        };
        world.macs[0].edit(|ws| ws.set_tab_url(&tab, "https://first.test").unwrap());
        if repair {
            world.macs[1].edit(|ws| ws.rename_tab(&tab, "Renamed").unwrap());
        } else {
            world.macs[1].edit(|ws| reorder(ws, &tab));
        }
        world.send(1);
        world.receive(0).unwrap();
        assert_eq!(world.macs[0].store().sync_pending().unwrap().queued, 1);
        world.reopen(0);
        world.macs[0].edit(|ws| ws.set_tab_url(&tab, "https://second.test").unwrap());
        assert_eq!(
            world.macs[0].store().sync_pending().unwrap().queued,
            2,
            "repair={repair}"
        );
        world.settle().unwrap();
        for mac in &world.macs {
            assert_eq!(
                shared_place(mac, &tab).0,
                if repair { "folder" } else { "start:pinned" }
            );
            assert!(
                matches!(&mac.workspace.items[&tab].kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://second.test")
            );
        }
    }
}
