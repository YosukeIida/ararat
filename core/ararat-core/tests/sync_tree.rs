mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use std::time::{Duration, Instant};

use ararat_core::{
    edit::EditError,
    model::{Id, ItemKind, Op, SplitSide, Theme, Workspace},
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

fn nested_folders_without_a_space() -> World {
    let nest = |workspace: &mut Workspace| {
        let mut ops = folder(workspace, "outer", "trip:pinned", &[])?;
        ops.extend(folder(workspace, "middle", "outer", &[])?);
        Ok(ops)
    };
    let mut world = shared_start(&["trip"], &[]);
    sign_concurrently(&mut world, 0, [&delete_trip, &nest]);
    assert_eq!(shared_place(&world, 0, "outer")["parent"], "trip:pinned");
    world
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



fn forget_repairs(world: &World, mac: usize, moved: &str) {
    let shared = world.macs[mac].shared();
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
        body["membership"] = shared_place(world, mac, &key.id);
        database
            .execute(
                "UPDATE records SET body = ?1 WHERE kind = 'item' AND id = ?2",
                [&body.to_string(), &key.id],
            )
            .unwrap();
    }
}


fn write_lock(world: &World, mac: usize) -> rusqlite::Connection {
    let database = rusqlite::Connection::open(&world.macs[mac].path).unwrap();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    database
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



