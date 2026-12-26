mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use std::time::{Duration, Instant};

use ararat_core::{
    edit::EditError,
    model::{Id, ItemKind, Lifecycle, Op, SplitSide, Theme, Workspace},
    sync::wire::Key,
};

use sync_world::*;

type Change<'a> = &'a dyn Fn(&mut Workspace) -> Result<Vec<Op>, EditError>;

const SHARED: &str = "https://shared.test";

fn tab(workspace: &Workspace, wanted: &str) -> Id {
    let mut matching = workspace
        .items
        .values()
        .filter(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == wanted));
    let found = matching.next().unwrap().id.clone();
    assert!(matching.next().is_none());
    found
}

fn folder(
    workspace: &mut Workspace,
    id: &str,
    parent: &str,
    wrapped: &[&str],
) -> Result<Vec<Op>, EditError> {
    let wrapped: Vec<_> = wrapped.iter().map(|url| tab(workspace, url)).collect();
    workspace.create_folder(id, id, parent, 0, &wrapped)
}

fn shared_start(spaces: &[&str], setup: &[Change]) -> World {
    let mut world = World::with_shared_spaces(spaces);
    world.macs[0].open_tab(SHARED);
    for change in setup {
        world.macs[0].edit(|workspace| change(workspace).unwrap());
    }
    world.settle().unwrap();
    world
}


fn sign_concurrently(world: &mut World, first: usize, changes: [Change; 2]) {
    for (mac, change) in world.macs.iter_mut().zip(changes) {
        mac.edit(|workspace| change(workspace).unwrap());
    }
    for index in [first, 1 - first] {
        world.sync(index).unwrap();
    }
    world.settle().unwrap();
}

fn in_sidebar(workspace: &Workspace, id: &str) -> bool {
    let (rows, _) = shown(workspace);
    rows.iter().any(|row| row.ends_with(&format!(" {id}")))
}

fn in_archive(workspace: &Workspace, id: &str) -> bool {
    shown(workspace).1.iter().any(|shown| shown == id)
}

fn attempt(world: &mut World, mac: usize, label: &str, change: Change) -> Result<(), String> {
    let mut next = world.macs[mac].workspace.clone();
    let ops = change(&mut next).map_err(|error| format!("{label}: {}", error.0))?;
    world.macs[mac]
        .store()
        .write_confirmed(ops)
        .map_err(|error| format!("{label}: {}", error.0))?;
    world.macs[mac].workspace = next;
    world
        .settle()
        .map_err(|stop| format!("{label}: {stop:?}"))?;
    let [one, other] = [0, 1].map(|index| &world.macs[index]);
    if one.shared() != other.shared() {
        return Err(format!("{label}: the shared records differ"));
    }
    let views = [shown(&one.workspace), shown(&other.workspace)];
    if views[0] != views[1] {
        return Err(format!("{label}: the Macs show {views:?}"));
    }
    Ok(())
}

fn use_tabs(world: &mut World, mac: usize, url: &str) -> Result<(), String> {
    let other = 1 - mac;
    let left = tab(&world.macs[mac].workspace, url);
    attempt(world, mac, "new tab", &|workspace| {
        workspace.create_tab("w", "https://new.test")
    })?;
    let new = tab(&world.macs[mac].workspace, "https://new.test");
    if !in_sidebar(&world.macs[other].workspace, &new) {
        return Err("new tab: missing on the other Mac".into());
    }
    if in_archive(&world.macs[mac].workspace, &left) {
        attempt(world, mac, "restore", &|workspace| {
            workspace.restore_item("w", &left)
        })?;
    }
    attempt(world, mac, "select", &|workspace| {
        workspace.select_item("w", &left)
    })?;
    if !in_sidebar(&world.macs[other].workspace, &left) {
        return Err("select: the tab is missing on the other Mac".into());
    }
    attempt(world, mac, "archive", &|workspace| {
        workspace.archive_item(&left)
    })?;
    if !in_archive(&world.macs[other].workspace, &left) {
        return Err("archive: the tab is not in the other Mac's Archive".into());
    }
    attempt(world, mac, "restore", &|workspace| {
        workspace.restore_item("w", &left)
    })?;
    attempt(world, mac, "move", &|workspace| {
        let pinned = workspace.spaces[0].pinned.clone();
        let outermost = workspace.outermost_split(&left);
        workspace.move_item(outermost.as_ref().unwrap_or(&left), &pinned, 0, false)
    })?;
    if !in_sidebar(&world.macs[other].workspace, &left) {
        return Err("move: the tab is missing on the other Mac".into());
    }
    Ok(())
}

fn stays_usable(spaces: &[&str], setup: &[Change], changes: [Change; 2], url: &str) {
    let mut failures = Vec::new();
    for first in [0, 1] {
        for mac in [0, 1] {
            for relaunched in [false, true] {
                let mut world = shared_start(spaces, setup);
                sign_concurrently(&mut world, first, changes);
                if relaunched {
                    world.reopen(mac);
                }
                if let Err(error) = use_tabs(&mut world, mac, url) {
                    failures.push(format!(
                        "Mac {first} signed first, used on Mac {mac}, relaunched {relaunched}: {error}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn delete_folder(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.delete_folder("folder")
}

fn delete_trip(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.delete_space("trip")
}

fn empty_folder(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    folder(workspace, "folder", "home:pinned", &[])
}

fn folder_with_the_tab(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    folder(workspace, "folder", "home:pinned", &[SHARED])
}

fn moving_folder(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    folder(workspace, "moving", "home:pinned", &[SHARED])
}

fn archive_the_tab(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.archive_item(&tab(workspace, SHARED))
}

fn restore_the_tab(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.restore_item("w", &tab(workspace, SHARED))
}

fn rename_the_tab(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.rename_tab(&tab(workspace, SHARED), "Mine")
}

fn add_a_pane(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    let tab = tab(workspace, SHARED);
    Ok(workspace.add_split_pane(&tab, SplitSide::Right)?.0)
}

fn move_to_trip(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.move_item(&tab(workspace, SHARED), "trip:pinned", 0, false)
}

#[test]
fn a_tab_moved_into_a_folder_deleted_on_the_other_mac_stays_usable() {
    let enter = |workspace: &mut Workspace| {
        workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)
    };
    stays_usable(&[], &[&empty_folder], [&delete_folder, &enter], SHARED);
}

#[test]
fn a_tab_restored_into_a_folder_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &[],
        &[&folder_with_the_tab, &archive_the_tab],
        [&delete_folder, &restore_the_tab],
        SHARED,
    );
}

#[test]
fn a_tab_renamed_in_a_folder_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &[],
        &[&folder_with_the_tab],
        [&delete_folder, &rename_the_tab],
        SHARED,
    );
}

#[test]
fn a_page_that_navigates_in_a_folder_deleted_on_the_other_mac_leaves_new_tabs_working() {
    let navigate = |workspace: &mut Workspace| {
        workspace.set_tab_url(&tab(workspace, SHARED), "https://next.test")
    };
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&[], &[&folder_with_the_tab]);
            sign_concurrently(&mut world, first, [&delete_folder, &navigate]);
            let opened = attempt(&mut world, mac, "new tab", &|workspace| {
                workspace.create_tab("w", "https://new.test")
            });
            assert_eq!(
                opened,
                Ok(()),
                "Mac {first} signed first, used on Mac {mac}"
            );
        }
    }
}

#[test]
fn a_tab_opened_in_a_space_deleted_on_the_other_mac_stays_usable() {
    stays_usable(&["trip"], &[], [&delete_trip, &open_in_trip], OPENED);
}

#[test]
fn a_tab_renamed_in_a_space_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &["trip"],
        &[&move_to_trip],
        [&delete_trip, &rename_the_tab],
        SHARED,
    );
}

#[test]
fn a_tab_moved_into_a_space_deleted_on_the_other_mac_stays_usable() {
    stays_usable(&["trip"], &[], [&delete_trip, &move_to_trip], SHARED);
}

#[test]
fn a_tab_restored_into_a_space_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &["trip"],
        &[&move_to_trip, &archive_the_tab],
        [&delete_trip, &restore_the_tab],
        SHARED,
    );
}

#[test]
fn a_folder_moved_into_a_folder_deleted_on_the_other_mac_stays_usable() {
    let enter = |workspace: &mut Workspace| workspace.move_item("moving", "folder", 0, false);
    stays_usable(
        &[],
        &[&empty_folder, &moving_folder],
        [&delete_folder, &enter],
        SHARED,
    );
}

#[test]
fn a_folder_moved_into_a_space_deleted_on_the_other_mac_stays_usable() {
    let enter = |workspace: &mut Workspace| workspace.move_item("moving", "trip:pinned", 0, false);
    stays_usable(&["trip"], &[&moving_folder], [&delete_trip, &enter], SHARED);
}

#[test]
fn folders_moved_into_each_other_stay_usable() {
    let outward = |workspace: &mut Workspace| workspace.move_item("folder", "moving", 0, false);
    let inward = |workspace: &mut Workspace| workspace.move_item("moving", "folder", 0, false);
    stays_usable(
        &[],
        &[&empty_folder, &moving_folder],
        [&outward, &inward],
        SHARED,
    );
}

#[test]
fn a_tab_split_in_a_folder_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &[],
        &[&folder_with_the_tab],
        [&delete_folder, &add_a_pane],
        SHARED,
    );
}

#[test]
fn a_split_moved_into_a_space_deleted_on_the_other_mac_stays_usable() {
    stays_usable(
        &["trip"],
        &[&add_a_pane],
        [&delete_trip, &move_to_trip],
        SHARED,
    );
}

#[test]
fn a_pane_added_to_a_split_separated_on_the_other_mac_stays_usable() {
    let separate = |workspace: &mut Workspace| workspace.separate_pane(&tab(workspace, SHARED));
    stays_usable(&[], &[&add_a_pane], [&separate, &add_a_pane], SHARED);
}

#[test]
fn a_folder_left_by_a_deleted_folder_can_be_filled_and_deleted() {
    let make = |workspace: &mut Workspace| folder(workspace, "inner", "folder", &[]);
    let mut failures = Vec::new();
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&[], &[&empty_folder]);
            sign_concurrently(&mut world, first, [&delete_folder, &make]);
            let shared = tab(&world.macs[mac].workspace, SHARED);
            let filled = attempt(&mut world, mac, "fill", &|workspace| {
                workspace.move_item(&shared, "inner", 0, true)
            });
            let inside = world.macs.iter().all(|mac| {
                let parent = &mac.workspace.items[&shared].membership.parent;
                parent.as_deref() == Some("inner") && in_sidebar(&mac.workspace, &shared)
            });
            let deleted = attempt(&mut world, mac, "delete", &|workspace| {
                workspace.delete_folder("inner")
            });
            let archived = world
                .macs
                .iter()
                .all(|mac| in_archive(&mac.workspace, &shared));
            if filled.is_err() || !inside || deleted.is_err() || !archived {
                failures.push(format!(
                    "Mac {first} signed first, used on Mac {mac}: {filled:?}, inside {inside}, {deleted:?}, archived {archived}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn renaming_a_tab_left_by_a_deleted_folder_keeps_its_shared_place() {
    let enter = |workspace: &mut Workspace| {
        workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)
    };
    for first in [0, 1] {
        let mut world = shared_start(&[], &[&empty_folder]);
        sign_concurrently(&mut world, first, [&delete_folder, &enter]);
        let left = tab(&world.macs[0].workspace, SHARED);
        let before = shared_places(&world);
        attempt(&mut world, 0, "rename", &|workspace| {
            workspace.rename_tab(&left, "Mine")
        })
        .unwrap();
        for mac in &world.macs {
            let body = &mac.shared()[&Key::v1("item", &left)];
            let body: serde_json::Value = serde_json::from_slice(body).unwrap();
            assert_eq!(body["title"], "Mine");
            assert_eq!(body["membership"]["parent"], "home:today");
        }
        assert_eq!(shared_places(&world), before);
    }
}

#[test]
fn a_tab_opened_in_a_profile_deleted_on_the_other_mac_can_be_restored() {
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&[], &[]);
            world.macs[1].edit(|workspace| {
                let ops = workspace
                    .create_space_in_profile_ops("Work", "work", SECOND)
                    .unwrap();
                for op in &ops {
                    workspace.apply(op);
                }
                ops
            });
            world.settle().unwrap();
            let delete = |workspace: &mut Workspace| workspace.delete_space("work");
            let open = |workspace: &mut Workspace| {
                let mut ops = workspace.show_space("w", "work")?;
                ops.extend(workspace.create_tab("w", "https://left.test")?);
                Ok(ops)
            };
            sign_concurrently(&mut world, first, [&delete, &open]);
            world.delete_second_profile(0).unwrap();
            world.settle().unwrap();
            let left = tab(&world.macs[mac].workspace, "https://left.test");
            for mac in &world.macs {
                assert!(in_archive(&mac.workspace, &left));
            }
            attempt(&mut world, mac, "restore", &|workspace| {
                workspace.restore_item_in_profile("w", &left, Some("Default"))
            })
            .unwrap();
            attempt(&mut world, mac, "select", &|workspace| {
                workspace.select_item("w", &left)
            })
            .unwrap();
        }
    }
}

#[test]
fn a_restored_tab_stays_in_the_space_whose_archive_showed_it() {
    let enter = |workspace: &mut Workspace| {
        let mut ops = folder(workspace, "folder", "trip:pinned", &[])?;
        ops.extend(workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)?);
        Ok(ops)
    };
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&["trip"], &[&enter, &archive_the_tab]);
            sign_concurrently(&mut world, first, [&delete_folder, &rename_the_tab]);
            let left = tab(&world.macs[mac].workspace, SHARED);
            assert!(in_archive(&world.macs[mac].workspace, &left));
            let restored = attempt(&mut world, mac, "restore", &restore_the_tab);
            assert_eq!(restored, Ok(()));
            for shown_on in &world.macs {
                let (rows, _) = shown(&shown_on.workspace);
                assert!(
                    rows.contains(&format!("trip:today 0 {left}")),
                    "Mac {first} signed first, restored on Mac {mac}: {rows:?}"
                );
            }
        }
    }
}


fn enter_folder(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)
}

fn new_first_space(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    let mut ops = workspace.create_space("w", "First", "first")?;
    ops.extend(workspace.move_space("first", 0)?);
    Ok(ops)
}

fn shared_place(world: &World, mac: usize, id: &str) -> serde_json::Value {
    let body = &world.macs[mac].shared()[&Key::v1("item", id)];
    let body: serde_json::Value = serde_json::from_slice(body).unwrap();
    body["membership"].clone()
}

fn shared_places(world: &World) -> Vec<(String, serde_json::Value)> {
    let shared = world.macs[0].shared();
    let items = shared.keys().filter(|key| key.kind == "item");
    items
        .map(|key| (key.id.clone(), shared_place(world, 0, &key.id)))
        .collect()
}

const OPENED: &str = "https://left.test";

fn open_in_trip(workspace: &mut Workspace) -> Result<Vec<Op>, EditError> {
    let mut ops = workspace.show_space("w", "trip")?;
    ops.extend(workspace.create_tab("w", OPENED)?);
    Ok(ops)
}

fn repaired_starts() -> Vec<(&'static str, World)> {
    let outward = |workspace: &mut Workspace| workspace.move_item("folder", "moving", 0, false);
    let inward = |workspace: &mut Workspace| workspace.move_item("moving", "folder", 0, false);
    let cases: [(&str, &[&str], Vec<Change>, [Change; 2]); 4] = [
        (
            "folder",
            &[],
            vec![&empty_folder],
            [&delete_folder, &enter_folder],
        ),
        ("space", &["trip"], vec![], [&delete_trip, &move_to_trip]),
        (
            "cycle",
            &[],
            vec![&empty_folder, &moving_folder],
            [&outward, &inward],
        ),
        ("opened", &["trip"], vec![], [&delete_trip, &open_in_trip]),
    ];
    cases
        .into_iter()
        .map(|(name, spaces, setup, changes)| {
            let mut world = shared_start(spaces, &setup);
            sign_concurrently(&mut world, 0, changes);
            (name, world)
        })
        .collect()
}

fn assert_same_and_shared(world: &World, ids: &[&str]) {
    let trees = [0, 1].map(|mac| shown(&world.macs[mac].workspace));
    assert_eq!(trees[0], trees[1]);
    for mac in [0, 1] {
        world.macs[mac].workspace.check_tree().unwrap();
        for id in ids {
            let parent = world.macs[mac].workspace.items[*id]
                .membership
                .parent
                .clone();
            assert_eq!(
                shared_place(world, mac, id)["parent"],
                *parent.unwrap(),
                "{id}"
            );
            assert!(in_sidebar(&world.macs[mac].workspace, id), "{id}");
        }
    }
}

fn nested_folders_without_their_folder() -> World {
    let nest = |workspace: &mut Workspace| {
        let mut ops = folder(workspace, "outer", "folder", &[])?;
        ops.extend(folder(workspace, "middle", "outer", &[])?);
        Ok(ops)
    };
    let mut world = shared_start(&[], &[&empty_folder]);
    sign_concurrently(&mut world, 0, [&delete_folder, &nest]);
    assert_eq!(shared_place(&world, 0, "outer")["parent"], "home:today");
    world
}

#[test]
fn folders_made_in_a_space_deleted_on_the_other_mac_keep_their_tab_in_the_archive() {
    let nest = |workspace: &mut Workspace| {
        let mut ops = open_in_trip(workspace)?;
        ops.extend(folder(workspace, "outer", "trip:pinned", &[])?);
        ops.extend(folder(workspace, "middle", "outer", &[OPENED])?);
        Ok(ops)
    };
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&["trip"], &[]);
            sign_concurrently(&mut world, first, [&delete_trip, &nest]);
            let inside = tab(&world.macs[mac].workspace, OPENED);
            world.reopen(mac);
            for mac in &world.macs {
                assert!(in_archive(&mac.workspace, &inside));
                assert!(!in_sidebar(&mac.workspace, &inside));
            }
            attempt(&mut world, mac, "restore", &|workspace| {
                workspace.restore_item("w", &inside)
            })
            .unwrap();
            for mac in &world.macs {
                let (rows, _) = shown(&mac.workspace);
                assert!(rows.contains(&format!("home:today 0 {inside}")), "{rows:?}");
            }
        }
    }
}

fn nested_folders_in_a_deleted_space() -> World {
    let mut world = shared_start(&["trip"], &[]);
    world.macs[1].edit(|workspace| {
        let mut ops = folder(workspace, "outer", "trip:pinned", &[]).unwrap();
        ops.extend(folder(workspace, "middle", "outer", &[]).unwrap());
        ops
    });
    world.send(1);
    world.macs[0].edit(|workspace| delete_trip(workspace).unwrap());
    world.send(0);
    world
}

fn assert_archived_alike(world: &mut World, ids: &[&str]) {
    world.assert_both_still_send();
    for relaunched in [false, true] {
        if relaunched {
            for mac in [0, 1] {
                world.reopen(mac);
            }
            world.converge().unwrap();
        }
        for mac in &world.macs {
            for id in ids {
                assert!(mac.workspace.is_archived(id), "{id}");
                assert!(!in_sidebar(&mac.workspace, id), "{id}");
            }
        }
    }
}

#[test]
fn a_folder_made_under_a_folder_of_a_deleted_space_is_archived_on_both_macs() {
    let mut world = nested_folders_in_a_deleted_space();
    world.macs[1].edit(|workspace| folder(workspace, "inner", "middle", &[]).unwrap());
    assert_archived_alike(&mut world, &["inner", "middle", "outer"]);
    for mac in [0, 1] {
        assert!(shared_place(&world, mac, "inner")["parent"].is_null());
        assert_eq!(shared_place(&world, mac, "middle")["parent"], "outer");
    }
}

#[test]
fn a_tab_moved_under_a_folder_of_a_deleted_space_is_archived_on_both_macs() {
    let mut world = nested_folders_in_a_deleted_space();
    let moved = open_inside(&mut world, 1, "middle");
    assert_archived_alike(&mut world, &[&moved, "middle", "outer"]);
    assert!(world.macs.iter().all(|mac| in_archive(&mac.workspace, &moved)));
    attempt(&mut world, 0, "restore", &|workspace| {
        workspace.restore_item("w", &moved)
    })
    .unwrap();
    assert!(world.macs.iter().all(|mac| in_sidebar(&mac.workspace, &moved)));
}

#[test]
fn a_tab_moved_into_a_deleted_space_is_archived_and_returns_to_the_space_it_came_from() {
    let mut world = shared_start(&["second", "trip"], &[]);
    world.macs[1].edit(|workspace| workspace.show_space("w", "second").unwrap());
    let moved = world.macs[1].open_tab("https://moved.test");
    world.settle().unwrap();
    world.macs[0].edit(|workspace| delete_trip(workspace).unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| workspace.move_item(&moved, "trip:pinned", 0, false).unwrap());
    assert_archived_alike(&mut world, &[&moved]);
    assert!(world.macs.iter().all(|mac| in_archive(&mac.workspace, &moved)));
    attempt(&mut world, 0, "restore", &|workspace| {
        workspace.restore_item("w", &moved)
    })
    .unwrap();
    for mac in &world.macs {
        let (rows, _) = shown(&mac.workspace);
        assert!(rows.contains(&format!("second:today 0 {moved}")), "{rows:?}");
    }
}

#[test]
fn filling_a_folder_shares_the_place_of_an_unusable_grandparent() {
    for mac in [0, 1] {
        let mut world = nested_folders_without_their_folder();
        let shared = tab(&world.macs[mac].workspace, SHARED);
        world.macs[mac].edit(|workspace| workspace.move_item(&shared, "middle", 0, false).unwrap());
        world.settle().unwrap();
        assert_eq!(shared_place(&world, 1 - mac, &shared)["parent"], "middle");
        assert_eq!(shared_place(&world, 1 - mac, "middle")["parent"], "outer");
        assert_same_and_shared(&world, &[&shared, "middle", "outer"]);
    }
}

#[test]
fn filling_a_folder_of_a_cycle_shares_where_the_cycle_is_shown() {
    let outward = |workspace: &mut Workspace| workspace.move_item("folder", "moving", 0, false);
    let inward = |workspace: &mut Workspace| workspace.move_item("moving", "folder", 0, false);
    for mac in [0, 1] {
        for into in ["folder", "moving"] {
            let mut world = shared_start(&[], &[&empty_folder, &moving_folder]);
            sign_concurrently(&mut world, 0, [&outward, &inward]);
            world.macs[mac].edit(|workspace| folder(workspace, "new", into, &[]).unwrap());
            world.settle().unwrap();
            assert_eq!(shared_place(&world, 1 - mac, "new")["parent"], into);
            assert_same_and_shared(&world, &["new", "folder", "moving"]);
        }
    }
}

fn open_inside(world: &mut World, mac: usize, folder: &str) -> Id {
    let tab = world.macs[mac].open_tab(&format!("https://from-{mac}.test"));
    world.macs[mac].edit(|workspace| workspace.move_item(&tab, folder, 0, false).unwrap());
    tab
}

#[test]
fn both_macs_filling_a_repaired_folder_at_once_end_with_one_tree() {
    for first in [0, 1] {
        let mut world = nested_folders_without_their_folder();
        let tabs = [0, 1].map(|mac| open_inside(&mut world, mac, "middle"));
        world.sign_without_seeing_each_other([first, 1 - first]);
        world.settle().unwrap();
        assert_same_and_shared(&world, &[&tabs[0], &tabs[1], "middle", "outer"]);
    }
}

#[test]
fn a_place_repaired_on_the_other_mac_first_is_not_shared_over_it() {
    let mut world = nested_folders_without_their_folder();
    let inside = open_inside(&mut world, 0, "middle");
    world.macs[1].edit(|workspace| {
        let mut ops = folder(workspace, "chosen", "home:pinned", &[]).unwrap();
        ops.extend(workspace.move_item("outer", "chosen", 0, false).unwrap());
        ops
    });
    world.send(1);
    world.settle().unwrap();
    assert_eq!(shared_place(&world, 0, "outer")["parent"], "chosen");
    assert_same_and_shared(&world, &[&inside, "middle", "outer", "chosen"]);
}

fn forget_repairs(world: &World, mac: usize, moved: &str) {
    let shared = world.macs[1 - mac].shared();
    let database = rusqlite::Connection::open(&world.macs[mac].path).unwrap();
    for key in shared
        .keys()
        .filter(|key| key.kind == "item" && key.id != moved)
    {
        let raw: String = database
            .query_row(
                "SELECT body FROM records WHERE kind = 'item' AND id = ?1",
                [&key.id],
                |row| row.get(0),
            )
            .unwrap();
        let mut body: serde_json::Value = serde_json::from_str(&raw).unwrap();
        body["membership"] = shared_place(world, 1 - mac, &key.id);
        database
            .execute(
                "UPDATE records SET body = ?1 WHERE kind = 'item' AND id = ?2",
                [&body.to_string(), &key.id],
            )
            .unwrap();
    }
}

#[test]
fn a_workspace_that_is_already_broken_is_repaired_at_launch() {
    for with_pins in [true, false] {
        for (name, mut world) in repaired_starts() {
            let before = shared_places(&world);
            forget_repairs(&world, 0, "");
            if with_pins {
                world.reopen(0);
            } else {
                world.reopen_without_pins(0);
            }
            let shown_there = shown(&world.macs[1].workspace);
            assert_eq!(shown(&world.macs[0].workspace), shown_there, "{name}");
            let mac = &world.macs[0];
            assert_eq!(stored_places(mac), places(&mac.workspace), "{name}");
            mac.workspace.check_tree().unwrap();
            world.macs[0].edit(|workspace| rename_the_tab(workspace).unwrap());
            world.settle().unwrap();
            assert_eq!(shared_places(&world), before, "{name}, pins {with_pins}");
            select_or_restore(&mut world, name);
        }
    }
}

fn select_or_restore(world: &mut World, label: &str) {
    let id = tab(&world.macs[0].workspace, SHARED);
    let archived = in_archive(&world.macs[1].workspace, &id);
    assert_eq!(in_archive(&world.macs[0].workspace, &id), archived, "{label}");
    assert_eq!(archived, label.starts_with("space"), "{label}");
    if archived {
        attempt(world, 0, label, &restore_the_tab).unwrap();
    }
    attempt(world, 0, label, &|workspace| {
        workspace.select_item("w", &id)
    })
    .unwrap();
    assert!(world.macs.iter().all(|mac| in_sidebar(&mac.workspace, &id)), "{label}");
}

fn restore_and_move(workspace: &mut Workspace, id: &str, parent: &str) -> Vec<Op> {
    let mut ops = Vec::new();
    if workspace.is_archived(id) {
        ops.extend(workspace.restore_item("w", id).unwrap());
    }
    ops.extend(workspace.move_item(id, parent, 0, false).unwrap());
    ops
}

fn write_lock(world: &World, mac: usize) -> rusqlite::Connection {
    let database = rusqlite::Connection::open(&world.macs[mac].path).unwrap();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    database
}

#[test]
fn a_launch_that_cannot_write_shows_the_repaired_tree_and_writes_it_later() {
    for next in ["nothing", "edit", "sync", "relaunch"] {
        for (name, mut world) in repaired_starts() {
            let label = format!("{name}, then {next}");
            let before = shared_places(&world);
            forget_repairs(&world, 0, "");
            world.macs[0].store = None;
            let broken = stored_places(&world.macs[0]);
            let other = write_lock(&world, 0);
            world.reopen(0);
            let there = shown(&world.macs[1].workspace);
            assert_eq!(shown(&world.macs[0].workspace), there, "{label}");
            world.macs[0].workspace.check_tree().unwrap();
            assert_eq!(stored_places(&world.macs[0]), broken, "{label}");
            if next == "relaunch" {
                world.reopen(0);
                world.macs[0].workspace.check_tree().unwrap();
            }
            other.execute_batch("ROLLBACK").unwrap();
            match next {
                "nothing" => {
                    let start = Instant::now();
                    let mac = &world.macs[0];
                    while stored_places(mac) != places(&mac.workspace) {
                        assert!(start.elapsed() < Duration::from_secs(20), "{label}");
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                "edit" => {
                    world.macs[0].edit(|workspace| rename_the_tab(workspace).unwrap());
                    assert_stored_as_shown(&world, &label);
                }
                "sync" => world.receive(0).unwrap(),
                _ => world.reopen(0),
            }
            world.settle().unwrap();
            assert_stored_as_shown(&world, &label);
            assert_eq!(shared_places(&world), before, "{label}");
            select_or_restore(&mut world, &label);
        }
    }
}





fn use_first_space(workspace: &mut Workspace) -> Vec<Op> {
    let mut ops = new_first_space(workspace).unwrap();
    ops.extend(rename_the_tab(workspace).unwrap());
    ops
}

#[test]
fn a_restart_after_receiving_shares_no_repaired_place() {
    let mut failures = Vec::new();
    for mac in [0, 1] {
        for edits in [
            "none",
            "queued",
            "queued before receiving",
            "outside the outbox",
        ] {
            for (name, mut world) in repaired_starts() {
                let before = shared_places(&world);
                if edits == "queued before receiving" {
                    world.macs[mac].edit(use_first_space);
                    world.receive(mac).unwrap();
                } else if edits == "queued" {
                    world.macs[mac].edit(use_first_space);
                } else if edits == "outside the outbox" {
                    world.reopen_without_pins(mac);
                    world.macs[mac].edit(|workspace| rename_the_tab(workspace).unwrap());
                }
                world.reopen(mac);
                let label = format!("{name}, edits {edits}, Mac {mac}");
                world.macs[mac].edit(|workspace| workspace.set_theme(Theme::Dark));
                world.settle().unwrap();
                if shared_places(&world) != before {
                    failures.push(format!("{label}: a repaired place was shared"));
                }
                let tab = tab(&world.macs[1 - mac].workspace, SHARED);
                let title = world.macs[1 - mac].workspace.items[&tab].title.as_deref();
                if (title == Some("Mine")) != (edits != "none") {
                    failures.push(format!("{label}: the title is {title:?}"));
                }
                for mac in &world.macs {
                    if let Err(error) = mac.workspace.check_tree() {
                        failures.push(format!("{label}: {error}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn moving_a_repaired_item_is_shared_across_a_restart() {
    for mac in [0, 1] {
        for outside_the_outbox in [false, true] {
            for (name, mut world) in repaired_starts() {
                let id = match name {
                    "opened" => tab(&world.macs[mac].workspace, OPENED),
                    "cycle" => "folder".to_owned(),
                    _ => tab(&world.macs[mac].workspace, SHARED),
                };
                if outside_the_outbox {
                    world.reopen_without_pins(mac);
                }
                world.macs[mac].edit(|workspace| {
                    let mut ops = folder(workspace, "other", "home:pinned", &[]).unwrap();
                    ops.extend(restore_and_move(workspace, &id, "other"));
                    ops
                });
                world.reopen(mac);
                world.settle().unwrap();
                for seen_on in [0, 1] {
                    assert_eq!(
                        shared_place(&world, seen_on, &id)["parent"],
                        "other",
                        "{name}, outside the outbox {outside_the_outbox}, moved on Mac {mac}"
                    );
                    assert!(in_sidebar(&world.macs[seen_on].workspace, &id));
                }
            }
        }
    }
}





#[test]
fn an_item_returns_to_its_shared_place_while_its_rename_is_in_flight() {
    let outward = |workspace: &mut Workspace| workspace.move_item("folder", "moving", 0, false);
    let inward = |workspace: &mut Workspace| workspace.move_item("moving", "folder", 0, false);
    let mut world = shared_start(&[], &[&empty_folder, &moving_folder]);
    sign_concurrently(&mut world, 0, [&outward, &inward]);
    let parent = |world: &World| {
        let folder = &world.macs[0].workspace.items["folder"];
        folder.membership.parent.clone().unwrap()
    };
    assert_eq!(parent(&world), "home:pinned");
    assert_same_and_shared(&world, &["folder", "moving"]);
    world.macs[0].edit(|workspace| workspace.rename_folder("folder", "Mine").unwrap());
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.macs[1].edit(|workspace| {
        workspace
            .move_item("moving", "home:pinned", 0, false)
            .unwrap()
    });
    world.send(1);
    world.receive(0).unwrap();
    assert_eq!(parent(&world), "home:pinned");
    world.settle().unwrap();
    assert_same_and_shared(&world, &["folder", "moving"]);
    assert_stored_as_shown(&world, "settled");
}

#[test]
fn a_launch_repair_keeps_a_move_made_outside_the_outbox() {
    let both = |workspace: &mut Workspace| {
        let mut ops = move_to_trip(workspace)?;
        ops.extend(open_in_trip(workspace)?);
        Ok(ops)
    };
    let mut world = shared_start(&["trip"], &[]);
    sign_concurrently(&mut world, 0, [&delete_trip, &both]);
    let moved = tab(&world.macs[0].workspace, SHARED);
    world.reopen_without_pins(0);
    world.macs[0].edit(|workspace| restore_and_move(workspace, &moved, "home:pinned"));
    forget_repairs(&world, 0, &moved);
    world.reopen(0);
    world.macs[0].workspace.check_tree().unwrap();
    world.settle().unwrap();
    assert_eq!(shared_place(&world, 1, &moved)["parent"], "home:pinned");
}

#[test]
fn a_little_window_closed_without_a_space_reaches_the_other_macs_archive() {
    let mut world = World::new(2);
    let profile = ararat_core::model::Profile::from_directory(SECOND);
    world.macs[0].edit(|workspace| {
        workspace.archive_little_window("w", &profile, OPENED, "Little").unwrap()
    });
    let id = tab(&world.macs[0].workspace, OPENED);
    world.settle().unwrap();
    world.reopen(1);
    let remote = &world.macs[1].workspace;
    assert_eq!(tab(remote, OPENED), id);
    assert!(in_archive(remote, &id));
    assert!(remote.archive_visible_in(&id, Some(&profile)));
    assert!(!remote.archive_visible_in(&id, Some(&Default::default())));
}



#[test]
fn the_space_a_mac_still_remembers_does_not_change_the_repair() {
    let nest = |workspace: &mut Workspace| {
        let mut ops = folder(workspace, "x", "second:pinned", &[])?;
        ops.extend(folder(workspace, "a", "x", &[])?);
        ops.extend(folder(workspace, "m", "x", &[])?);
        Ok(ops)
    };
    let leave = |workspace: &mut Workspace| {
        let mut ops = workspace.move_item("m", "trip:pinned", 0, false)?;
        ops.extend(workspace.move_item("x", "trip:pinned", 0, false)?);
        Ok(ops)
    };
    let mut world = shared_start(&["second", "trip"], &[&nest]);
    sign_concurrently(&mut world, 0, [&delete_trip, &leave]);
    let before = shared_places(&world);
    for mac in &world.macs {
        let parent = mac.workspace.items["m"].membership.parent.as_deref();
        assert_eq!(parent, Some("x"));
        assert!(mac.workspace.is_archived("m"));
    }
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    world.settle().unwrap();
    assert_eq!(shared_places(&world), before);
}

fn too_large() -> String {
    format!("data:text/html,{}", "x".repeat(1_049_000))
}


fn assert_stored_as_shown(world: &World, label: &str) {
    for (index, mac) in world.macs.iter().enumerate() {
        mac.workspace.check_tree().unwrap();
        assert_eq!(
            stored_places(mac),
            places(&mac.workspace),
            "{label}, Mac {index}"
        );
    }
}


#[test]
fn a_repaired_tab_that_becomes_too_large_to_send_keeps_its_place() {
    for mac in [0, 1] {
        let mut world = shared_start(&[], &[&empty_folder]);
        sign_concurrently(&mut world, 0, [&delete_folder, &enter_folder]);
        let left = tab(&world.macs[mac].workspace, SHARED);
        for title in [too_large(), "Fits".into()] {
            world.macs[mac].edit(|workspace| workspace.rename_tab(&left, &title).unwrap());
            world.upload(mac, Delivery::Acknowledged).unwrap();
            assert_stored_as_shown(&world, &title[..4]);
        }
        world.converge().unwrap();
        assert_eq!(shared_place(&world, 1 - mac, &left)["parent"], "home:today");
    }
}

#[test]
fn a_tab_moved_under_a_held_and_repaired_folder_is_sent_once_the_folder_fits() {
    for mac in [0, 1] {
        for first in [0, 1] {
            let around =
                |workspace: &mut Workspace| folder(workspace, "around", "home:pinned", &[]);
            let delete_around = |workspace: &mut Workspace| workspace.delete_folder("around");
            let into_around =
                |workspace: &mut Workspace| workspace.move_item("folder", "around", 0, false);
            let mut world = shared_start(&[], &[&empty_folder, &around]);
            sign_concurrently(&mut world, first, [&delete_around, &into_around]);
            world.macs[mac]
                .edit(|workspace| workspace.rename_folder("folder", &too_large()).unwrap());
            world.settle().unwrap();
            world.macs[mac].edit(|workspace| enter_folder(workspace).unwrap());
            world.settle().unwrap();
            let inside = tab(&world.macs[mac].workspace, SHARED);
            assert_stored_as_shown(&world, "held");
            assert!(
                world
                    .macs
                    .iter()
                    .all(|mac| in_sidebar(&mac.workspace, &inside))
            );
            assert_eq!(shared_place(&world, 0, &inside)["parent"], "home:today");
            assert_eq!(shared_place(&world, 0, "folder")["parent"], "home:today");
            world.reopen(mac);
            assert_stored_as_shown(&world, "restarted");
            world.macs[mac].edit(|workspace| workspace.rename_folder("folder", "Fits").unwrap());
            world.converge().unwrap();
            assert_same_and_shared(&world, &[&inside, "folder"]);
            assert_eq!(shared_place(&world, 0, &inside)["parent"], "folder");
        }
    }
}

#[test]
fn a_split_can_end_on_either_mac_while_a_pane_is_held() {
    let separate = |workspace: &mut Workspace| workspace.separate_pane(&tab(workspace, SHARED));
    let delete_around = |workspace: &mut Workspace| workspace.delete_folder("folder");
    let endings: [(&str, Change); 2] =
        [("separated", &separate), ("folder deleted", &delete_around)];
    for holder in [0, 1] {
        for ending in [0, 1] {
            for (name, end) in endings {
                let mut world = shared_start(&[], &[&folder_with_the_tab, &add_a_pane]);
                let pane = tab(&world.macs[0].workspace, SHARED);
                world.macs[holder]
                    .edit(|workspace| workspace.set_tab_url(&pane, &too_large()).unwrap());
                world.settle().unwrap();
                let label = format!("{name}, held on Mac {holder}, ended on Mac {ending}");
                world.macs[ending].edit(|workspace| {
                    if holder == ending && name == "separated" {
                        workspace.separate_pane(&pane).unwrap()
                    } else {
                        end(workspace).unwrap()
                    }
                });
                world.settle().unwrap();
                assert_stored_as_shown(&world, &label);
                for mac in &world.macs {
                    let row = mac.workspace.outermost_split(&pane);
                    assert!(
                        in_sidebar(&mac.workspace, &pane)
                            || in_archive(&mac.workspace, row.as_ref().unwrap_or(&pane)),
                        "{label}"
                    );
                }
                world.reopen(holder);
                assert_stored_as_shown(&world, &label);
                if world.macs[holder].workspace.is_archived(&pane) {
                    world.macs[holder].edit(|workspace| {
                        let row = workspace.outermost_split(&pane);
                        workspace
                            .restore_item("w", row.as_ref().unwrap_or(&pane))
                            .unwrap()
                    });
                }
                world.macs[holder].edit(|workspace| workspace.set_tab_url(&pane, SHARED).unwrap());
                world
                    .converge()
                    .unwrap_or_else(|stop| panic!("{label}: {stop:?}"));
                use_tabs(&mut world, holder, SHARED)
                    .unwrap_or_else(|error| panic!("{label}: {error}"));
            }
        }
    }
}



#[test]
fn a_favorite_split_lands_last_in_pinned_on_both_macs_and_survives_relaunch_without_pending() {
    for folder in [false, true] {
        for origin in [0, 1] {
            let mut world = World::with_shared_spaces(&[]);
            let first = world.macs[0].open_tab("https://favorite-first.test");
            let second = world.macs[0].open_tab("https://favorite-second.test");
            world.macs[0].edit(|workspace| {
                let favorites = workspace
                    .spaces
                    .iter()
                    .find(|space| space.id == "home")
                    .unwrap()
                    .favorites
                    .clone()
                    .unwrap();
                let mut ops = workspace.move_item(&first, &favorites, 0, false).unwrap();
                ops.extend(workspace.move_item(&second, &favorites, 1, false).unwrap());
                ops
            });
            if folder {
                world.macs[0].edit(|workspace| {
                    workspace.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap()
                });
            }
            world.settle().unwrap();
            world.macs[origin].edit(|workspace| {
                workspace.make_split(&first, &second, SplitSide::Right).unwrap().0
            });
            world.settle().unwrap();
            let split = world.macs[0]
                .workspace
                .children("home:pinned")
                .into_iter()
                .find(|item| matches!(item.kind, ItemKind::Split { .. }))
                .unwrap()
                .id
                .clone();
            for mac in &world.macs {
                let workspace = &mac.workspace;
                workspace.check_tree().unwrap();
                let space = workspace.spaces.iter().find(|space| space.id == "home").unwrap();
                let pinned = workspace.children(&space.pinned);
                assert_eq!(pinned.last().unwrap().id, split);
                if folder {
                    assert_eq!(pinned.first().unwrap().id, "folder");
                }
                assert!(workspace.children(space.favorites.as_ref().unwrap()).is_empty());
                assert_eq!(
                    workspace
                        .children(&split)
                        .into_iter()
                        .map(|item| item.id.clone())
                        .collect::<Vec<_>>(),
                    [second.clone(), first.clone()]
                );
                let pending = mac.store().replica_pending().unwrap();
                assert_eq!(
                    (pending.edits, pending.sealed, pending.items),
                    (0, 0, 0)
                );
                assert_eq!(
                    mac.store().with_replica(|replica| Ok(replica.pending())).unwrap(),
                    0
                );
            }
            let mut ids = vec![split.as_str(), first.as_str(), second.as_str()];
            if folder {
                ids.push("folder");
            }
            assert_same_and_shared(&world, &ids);
            for mac in [0, 1] {
                world.reopen(mac);
                let pending = world.macs[mac].store().replica_pending().unwrap();
                assert_eq!(
                    (pending.edits, pending.sealed, pending.items),
                    (0, 0, 0)
                );
                assert_eq!(
                    world.macs[mac].store().with_replica(|replica| Ok(replica.pending())).unwrap(),
                    0
                );
                world.macs[mac].workspace.check_tree().unwrap();
            }
            world.converge().unwrap();
            assert_same_and_shared(&world, &ids);
        }
    }
}

#[test]
fn a_favorite_and_today_or_pinned_split_lands_last_in_pinned_on_both_macs_and_survives_relaunch_without_pending() {
    for (in_folder, favorite_dragged, origin) in [
        (false, true, 0),
        (false, false, 1),
        (true, true, 0),
        (true, false, 1),
    ] {
        let mut world = World::with_shared_spaces(&[]);
        let favorite = world.macs[0].open_tab("https://favorite-mixed.test");
        let other = world.macs[0].open_tab("https://other-mixed.test");
        world.macs[0].edit(|workspace| {
            let favorites = workspace
                .spaces
                .iter()
                .find(|space| space.id == "home")
                .unwrap()
                .favorites
                .clone()
                .unwrap();
            let mut ops = workspace.move_item(&favorite, &favorites, 0, false).unwrap();
            if in_folder {
                ops.extend(
                    workspace
                        .create_folder("folder", "Folder", "home:pinned", 0, std::slice::from_ref(&other))
                        .unwrap(),
                );
            }
            ops
        });
        world.settle().unwrap();
        let (dragged, target) = if favorite_dragged {
            (&favorite, &other)
        } else {
            (&other, &favorite)
        };
        let expected = vec![dragged.to_string(), target.to_string()];
        world.macs[origin].edit(|workspace| {
            workspace.make_split(dragged, target, SplitSide::Left).unwrap().0
        });
        world.settle().unwrap();
        let split = world.macs[0]
            .workspace
            .children("home:pinned")
            .into_iter()
            .find(|item| matches!(item.kind, ItemKind::Split { .. }))
            .unwrap()
            .id
            .clone();
        for mac in &world.macs {
            let workspace = &mac.workspace;
            workspace.check_tree().unwrap();
            let space = workspace.spaces.iter().find(|space| space.id == "home").unwrap();
            let pinned = workspace.children(&space.pinned);
            assert_eq!(pinned.last().unwrap().id, split);
            if in_folder {
                assert_eq!(pinned.first().unwrap().id, "folder");
                assert!(workspace.children("folder").is_empty());
            }
            assert!(workspace.children(space.favorites.as_ref().unwrap()).is_empty());
            assert_eq!(
                workspace
                    .children(&split)
                    .into_iter()
                    .map(|item| item.id.clone())
                    .collect::<Vec<_>>(),
                expected
            );
            let pending = mac.store().replica_pending().unwrap();
            assert_eq!(
                (pending.edits, pending.sealed, pending.items),
                (0, 0, 0)
            );
            assert_eq!(
                mac.store().with_replica(|replica| Ok(replica.pending())).unwrap(),
                0
            );
        }
        let mut ids = vec![split.as_str(), favorite.as_str(), other.as_str()];
        if in_folder {
            ids.push("folder");
        }
        assert_same_and_shared(&world, &ids);
        for mac in [0, 1] {
            world.reopen(mac);
            let pending = world.macs[mac].store().replica_pending().unwrap();
            assert_eq!(
                (pending.edits, pending.sealed, pending.items),
                (0, 0, 0)
            );
            assert_eq!(
                world.macs[mac].store().with_replica(|replica| Ok(replica.pending())).unwrap(),
                0
            );
            world.macs[mac].workspace.check_tree().unwrap();
        }
        world.converge().unwrap();
        assert_same_and_shared(&world, &ids);
    }
}

#[test]
fn panes_taken_out_of_a_split_on_both_macs_leave_the_last_one_in_its_place() {
    for first in [0, 1] {
        let mut world = World::with_shared_spaces(&[]);
        let [left, right, last] = ["left", "right", "last"]
            .map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        world.macs[0].edit(|workspace| {
            workspace.make_split(&left, &last, SplitSide::Right).unwrap().0
        });
        world.macs[0].edit(|workspace| {
            workspace.make_split(&right, &last, SplitSide::Right).unwrap().0
        });
        let split = world.macs[0].workspace.outermost_split(&last).unwrap();
        world.macs[0].edit(|workspace| workspace.move_item(&split, "home:pinned", 0, false).unwrap());
        world.settle().unwrap();
        assert_eq!(world.macs[1].workspace.children(&split).len(), 3);
        world.macs[0].edit(|workspace| workspace.separate_pane(&left).unwrap());
        world.macs[1].edit(|workspace| workspace.separate_pane(&right).unwrap());
        world.sign_without_seeing_each_other([first, 1 - first]);
        world.converge().unwrap();
        for index in [0, 1] {
            world.reopen(index);
            let workspace = &world.macs[index].workspace;
            assert_eq!(workspace.items[&last].membership.parent.as_ref(), Some(&split));
            let (rows, _) = shown(workspace);
            assert!(rows.contains(&format!("home:pinned 0 {last}")), "{rows:?}");
            for tab in [&left, &right] {
                assert!(in_sidebar(workspace, tab), "Mac {first} first");
            }
            assert!(!in_sidebar(workspace, &split), "Mac {first} first");
        }
        world.assert_both_still_send();
    }
}

#[test]
fn a_split_archived_on_both_macs_and_restored_keeps_the_pane_archived_on_its_own() {
    for first in [0, 1] {
        let mut world = World::with_shared_spaces(&[]);
        let [alone, left, right] = ["alone", "left", "right"]
            .map(|name| world.macs[0].open_tab(&format!("https://{name}.test")));
        for pane in [&alone, &left] {
            world.macs[0].edit(|workspace| {
                workspace.make_split(pane, &right, SplitSide::Right).unwrap().0
            });
        }
        let split = world.macs[0].workspace.outermost_split(&right).unwrap();
        world.macs[0].edit(|workspace| workspace.archive_item(&alone).unwrap());
        world.settle().unwrap();
        for mac in &mut world.macs {
            mac.edit(|workspace| workspace.archive_item(&split).unwrap());
        }
        world.send(first);
        world.settle().unwrap();
        for mac in &world.macs {
            assert!(in_archive(&mac.workspace, &split));
            assert!(!in_archive(&mac.workspace, &alone));
        }
        world.macs[1 - first].edit(|workspace| workspace.restore_item("w", &split).unwrap());
        world.converge().unwrap();
        for mac in &world.macs {
            assert!(mac.workspace.is_archived(&alone));
            assert!(in_archive(&mac.workspace, &alone));
            for pane in [&left, &right] {
                assert!(in_sidebar(&mac.workspace, pane));
            }
        }
        world.assert_both_still_send();
    }
}

#[test]
fn a_tab_can_be_moved_between_two_that_both_macs_put_at_the_same_place() {
    for first in [0, 1] {
        let mut world = shared_start(&[], &[]);
        let moved = tab(&world.macs[0].workspace, SHARED);
        let [one, two] = [0, 1].map(|index| {
            let id = world.macs[index].open_tab(&format!("https://from-{index}.test"));
            world.macs[index]
                .edit(|workspace| workspace.move_item(&id, "home:pinned", 0, false).unwrap());
            id
        });
        world.sign_without_seeing_each_other([first, 1 - first]);
        world.converge().unwrap();
        let order = |id: &str| world.macs[0].workspace.items[id].membership.order.clone();
        assert_eq!(order(&one), order(&two));
        world.macs[1]
            .edit(|workspace| workspace.move_item(&moved, "home:pinned", 1, false).unwrap());
        world.converge().unwrap();
        let mut wanted = [one, two];
        wanted.sort();
        let [low, high] = wanted;
        for mac in &world.macs {
            let ids: Vec<_> = mac
                .workspace
                .children("home:pinned")
                .into_iter()
                .map(|item| item.id.clone())
                .collect();
            assert_eq!(ids, [low.clone(), moved.clone(), high.clone()]);
        }
        world.assert_both_still_send();
    }
}

#[test]
fn an_open_page_stays_open_when_its_folder_is_deleted_on_the_other_mac() {
    for first in [0, 1] {
        for viewer in [0, 1] {
            let mut world = shared_start(&[], &[&empty_folder]);
            let shared = tab(&world.macs[0].workspace, SHARED);
            world.macs[viewer].edit(|workspace| workspace.select_item("w", &shared).unwrap());
            world.settle().unwrap();
            let before = world.macs[viewer].workspace.items[&shared].clone();
            assert_eq!(before.lifecycle, Lifecycle::Open);
            sign_concurrently(&mut world, first, [&delete_folder, &enter_folder]);
            let workspace = &world.macs[viewer].workspace;
            let after = &workspace.items[&shared];
            assert_eq!(after.membership.parent.as_deref(), Some("home:today"));
            assert_eq!(after.lifecycle, Lifecycle::Open, "Mac {first} first");
            assert_eq!(after.profile_id, before.profile_id);
            assert_eq!(workspace.selected("w"), Some(shared.as_str()));
        }
    }
}
