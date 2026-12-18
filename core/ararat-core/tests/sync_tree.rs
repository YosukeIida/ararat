mod sync_support;
mod sync_world;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ararat_core::{
    edit::EditError,
    model::{Id, ItemKind, Lifecycle, Op, SplitSide, Theme, Workspace},
    storage::Store,
    sync::{
        InitialRole, Publication, PublicationStep,
        catchup::{CatchUp, Staged},
        crypto::{Epoch, Sealed, digest, epoch_key, public_key},
        initial::{Choice, Choices, Resolution},
        roster::Replacement,
        transport::{Client, Lease},
        wire::{Head, Key, Operation, Verb},
    },
};
use zeroize::Zeroizing;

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

fn seal_concurrently(world: &mut World, first: usize, changes: [Change; 2]) -> [Sealed; 2] {
    for (mac, change) in world.macs.iter_mut().zip(changes) {
        mac.edit(|workspace| change(workspace).unwrap());
    }
    [first, 1 - first].map(|index| {
        world.clock += 10;
        let mac = &world.macs[index];
        let log = mac
            .store()
            .seal_sync(
                world.relay.epoch.clone(),
                Zeroizing::new(mac.seed),
                world.clock,
            )
            .unwrap()
            .unwrap();
        mac.store().sync_mark_sent(log.header.name).unwrap();
        mac.store().sync_mark_acknowledged(log.header.name).unwrap();
        log
    })
}

fn sign_concurrently(world: &mut World, first: usize, changes: [Change; 2]) {
    for log in seal_concurrently(world, first, changes) {
        world.relay.append(log);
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
fn renaming_a_tab_left_by_a_deleted_folder_does_not_share_where_it_is_shown() {
    let enter = |workspace: &mut Workspace| {
        workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)
    };
    for first in [0, 1] {
        let mut world = shared_start(&[], &[&empty_folder]);
        sign_concurrently(&mut world, first, [&delete_folder, &enter]);
        let left = tab(&world.macs[0].workspace, SHARED);
        attempt(&mut world, 0, "rename", &|workspace| {
            workspace.rename_tab(&left, "Mine")
        })
        .unwrap();
        for mac in &world.macs {
            let body = &mac.shared()[&Key::v1("item", &left)];
            let body: serde_json::Value = serde_json::from_slice(body).unwrap();
            assert_eq!(body["title"], "Mine");
            assert_eq!(body["membership"]["parent"], "folder");
        }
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

#[test]
fn a_rename_made_between_receiving_and_sending_is_sent() {
    let enter = |workspace: &mut Workspace| {
        workspace.move_item(&tab(workspace, SHARED), "folder", 0, false)
    };
    let mut world = shared_start(&[], &[&empty_folder]);
    sign_concurrently(&mut world, 0, [&delete_folder, &enter]);
    world.receive(0).unwrap();
    world.macs[0].edit(|workspace| rename_the_tab(workspace).unwrap());
    let mac = &world.macs[0];
    let sealed = mac.store().seal_sync(
        world.relay.epoch.clone(),
        Zeroizing::new(mac.seed),
        world.clock,
    );
    assert!(sealed.unwrap().is_some());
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
fn filling_a_folder_shares_the_place_of_an_unusable_grandparent() {
    for mac in [0, 1] {
        let mut world = nested_folders_without_a_space();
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
        let mut world = nested_folders_without_a_space();
        let tabs = [0, 1].map(|mac| {
            let tab = open_inside(&mut world, mac, "middle");
            world.receive(mac).unwrap();
            tab
        });
        world.sign_without_seeing_each_other([first, 1 - first]);
        world.settle().unwrap();
        assert_same_and_shared(&world, &[&tabs[0], &tabs[1], "middle", "outer"]);
    }
}

#[test]
fn a_place_repaired_on_the_other_mac_first_is_not_shared_over_it() {
    let mut world = nested_folders_without_a_space();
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
            world.macs[0].workspace.check_tree().unwrap();
            world.macs[0].edit(|workspace| rename_the_tab(workspace).unwrap());
            world.settle().unwrap();
            assert_eq!(shared_places(&world), before, "{name}, pins {with_pins}");
            let id = tab(&world.macs[0].workspace, SHARED);
            attempt(&mut world, 0, name, &|workspace| {
                workspace.select_item("w", &id)
            })
            .unwrap();
        }
    }
}

fn write_lock(world: &World, mac: usize) -> rusqlite::Connection {
    let database = rusqlite::Connection::open(&world.macs[mac].path).unwrap();
    database.execute_batch("BEGIN IMMEDIATE").unwrap();
    database
}

#[test]
fn a_launch_waits_for_a_short_write_and_then_repairs() {
    for (name, mut world) in repaired_starts() {
        let id = tab(&world.macs[0].workspace, SHARED);
        forget_repairs(&world, 0, "");
        world.macs[0].store = None;
        let other = write_lock(&world, 0);
        other
            .execute(
                "UPDATE records SET body = json_set(body, '$.title', 'Meanwhile') WHERE kind = 'item' AND id = ?1",
                [&id],
            )
            .unwrap();
        let writing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            other.execute_batch("COMMIT").unwrap();
        });
        world.reopen(0);
        let mac = &world.macs[0];
        assert_eq!(stored_places(mac), places(&mac.workspace), "{name}");
        mac.workspace.check_tree().unwrap();
        let title = mac.workspace.items[&id].title.as_deref();
        assert_eq!(title, Some("Meanwhile"), "{name}");
        writing.join().unwrap();
    }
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
            let id = tab(&world.macs[0].workspace, SHARED);
            attempt(&mut world, 0, &label, &|workspace| {
                workspace.select_item("w", &id)
            })
            .unwrap();
        }
    }
}

#[test]
fn a_deferred_launch_repair_separates_unsigned_visits() {
    let mut world = shared_start(&[], &[&empty_folder]);
    sign_concurrently(&mut world, 0, [&delete_folder, &enter_folder]);
    let id = tab(&world.macs[0].workspace, SHARED);
    let before = shared_places(&world);
    world.macs[0].edit(|ws| ws.set_tab_url(&id, "https://before.test").unwrap());
    forget_repairs(&world, 0, "");
    world.macs[0].store = None;
    let db = rusqlite::Connection::open(&world.macs[0].path).unwrap();
    db.execute("INSERT INTO sync_download VALUES (zeroblob(32), 'pending', zeroblob(1))", []).unwrap();
    let saved = || db.query_row("SELECT count(*) FROM sync_download", [], |r| r.get::<_, i64>(0)).unwrap();
    let other = write_lock(&world, 0);
    world.reopen(0);
    world.macs[0].workspace.check_tree().unwrap();
    assert_ne!(stored_places(&world.macs[0]), places(&world.macs[0].workspace));
    other.execute_batch("ROLLBACK").unwrap();
    for url in ["https://after.test", "https://last.test"] {
        world.macs[0].edit(|ws| ws.set_tab_url(&id, url).unwrap());
    }
    assert_eq!(world.macs[0].store().sync_pending().unwrap().queued, 2);
    assert_eq!(saved(), 1);
    world.settle().unwrap();
    assert_eq!(saved(), 0);
    assert_eq!(shared_places(&world), before);
    assert_eq!(tab(&world.macs[1].workspace, "https://last.test"), id);
}

fn stage(world: &World, epoch: &Epoch, seed: [u8; 32], store: &Store) -> Staged {
    let client = Client::new(
        &world.relay,
        ORIGIN,
        GROUP,
        GENERATION,
        Zeroizing::new(seed),
    )
    .unwrap();
    let catchup = CatchUp {
        epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, epoch.epoch(), "relay"),
        relay_millis: world.clock,
        recovery_approval: None,
    };
    match store.independent_pins().unwrap() {
        Some(pins) => catchup.fetch(&client, pins, true).unwrap(),
        None => catchup.fetch_initial(&client, device(&seed)).unwrap(),
    }
}

#[test]
fn a_re_enrolled_mac_gets_a_repaired_tree() {
    let mut world = shared_start(&[], &[&empty_folder]);
    sign_concurrently(&mut world, 0, [&delete_folder, &enter_folder]);
    let (epoch, _, _, mut lineage) = fixture();
    let replacement = [70; 32];
    let heads = world.relay.heads();
    let own: Option<Head> = heads.into_iter().find(|head| head.dot.device == device(&B));
    let change = Replacement {
        seal: [71; 32],
        final_head: own,
        handoff_hash: [72; 32],
    };
    lineage.push(
        epoch
            .roster()
            .self_replacement(&B, &replacement, change)
            .unwrap(),
    );
    let next = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    world.relay.epoch = next.clone();
    let store = world.macs[1].store();
    store
        .fence_removed_sync(next.roster(), next.roster_tip(), 1)
        .unwrap();
    let staged = stage(&world, &next, B, store);
    let approval = next.roster_tip();
    let resume = rusqlite::Connection::open(&world.macs[1].path).unwrap();
    resume.execute("INSERT INTO sync_resume VALUES (1, x'01', x'02')", []).unwrap();
    let workspace = store
        .install_reenrollment(next.clone(), staged, device(&replacement), approval)
        .unwrap();

    assert_eq!(resume.query_row("SELECT count(*) FROM sync_resume", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
    workspace.check_tree().unwrap();
    assert_eq!(shown(&workspace), shown(&world.macs[0].workspace));
    let shared = tab(&workspace, SHARED);
    workspace.clone().select_item("w", &shared).unwrap();
}

#[test]
fn a_mac_that_joins_later_gets_a_repaired_tree() {
    let mut world = World::with_members(3, 2);
    world.macs[0].open_tab(SHARED);
    world.macs[0].edit(|workspace| empty_folder(workspace).unwrap());
    world.settle().unwrap();
    sign_concurrently(&mut world, 0, [&delete_folder, &enter_folder]);
    let epoch = world.relay.epoch.clone();
    let marker = Operation {
        key: Key::v1("initial_ready", "workspace"),
        verb: Verb::Create,
        body: Some(b"true".to_vec()),
    };
    let state = world.macs[0].store().sync_state().unwrap();
    world.clock += 10;
    let marker = seal(&state, &epoch, &A, vec![marker], world.clock);
    world.relay.append(marker);

    let (path, backup) = (temporary("joiner"), temporary("joiner-backup"));
    let (store, _) = reopen(&path);
    store.sync_backup(backup.clone()).unwrap();
    let mut choices = Choices::default();
    for (id, directory) in [(PROFILE.0, "Default"), (SECOND_ID.0, SECOND)] {
        let id = ararat_core::sync::wire::hex(&id);
        choices.directories.insert(id, directory.into());
    }
    let staged = stage(&world, &epoch, C, &store);
    let unresolved = store
        .sync_initial_preview(&epoch, &staged, &backup, &choices)
        .unwrap();
    choices.values = unresolved
        .conflicts
        .into_iter()
        .map(|conflict| Resolution {
            key: conflict.key,
            field: conflict.field,
            choice: Choice::Remote,
        })
        .collect();
    let preview = store
        .sync_initial_preview(&epoch, &staged, &backup, &choices)
        .unwrap();
    let lease = Lease {
        id: [8; 16],
        expires: world.clock / 1000 + 10,
        checkpoint: digest(&world.relay.snapshot.manifest),
        heads: world.relay.heads(),
    };
    let publication = Publication {
        role: InitialRole::Joiner,
        lease: lease.clone(),
        approval: preview.approved_content,
        choices,
        backup,
        device: device(&C),
    };
    store
        .sync_begin_initial(epoch.clone(), staged, publication, world.clock)
        .unwrap();
    let workspace = loop {
        let step = store
            .sync_initial_step(
                epoch.clone(),
                stage(&world, &epoch, C, &store),
                lease.clone(),
                Zeroizing::new(C),
                world.clock,
            )
            .unwrap();
        match step {
            PublicationStep::Append(blob) => world.relay.append(*blob),
            PublicationStep::Installed(workspace) => break workspace,
            _ => panic!("unexpected publication transition"),
        }
    };
    workspace.check_tree().unwrap();
    assert_eq!(shown(&workspace), shown(&world.macs[0].workspace));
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
                    ops.extend(workspace.move_item(&id, "other", 0, false).unwrap());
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
fn clearing_an_archived_split_leaves_the_pane_added_on_the_other_mac_usable() {
    let archive = |workspace: &mut Workspace| {
        let pane = tab(workspace, SHARED);
        let split = workspace.outermost_split(&pane).unwrap();
        workspace.archive_item(&split)
    };
    let mut world = shared_start(&[], &[&add_a_pane]);
    let known: Vec<_> = world.macs[0].workspace.items.keys().cloned().collect();
    sign_concurrently(&mut world, 0, [&archive, &add_a_pane]);
    let split = world.macs[0]
        .workspace
        .outermost_split(&tab(&world.macs[0].workspace, SHARED))
        .unwrap();
    let items = world.macs[0].workspace.items.values();
    let mut added = items.filter(|item| !known.contains(&item.id));
    let added = added.next().unwrap().id.clone();
    let mut frozen: Vec<_> = world.macs[0].workspace.children(&split);
    frozen.retain(|item| item.id != added);
    let mut frozen: Vec<_> = frozen.iter().map(|item| item.id.clone()).collect();
    frozen.push(split);
    let cleared = world.macs[0].store().confirm_clear(frozen).unwrap().unwrap();
    cleared.check_tree().unwrap();
    world.macs[0].workspace = cleared;
    world.settle().unwrap();
    for mac in [0, 1] {
        attempt(&mut world, mac, "select", &|workspace| {
            workspace.select_item("w", &added)
        })
        .unwrap();
    }
}

#[test]
fn a_tree_is_repaired_after_single_logs_are_received() {
    for first in [0, 1] {
        for mac in [0, 1] {
            let mut world = shared_start(&[], &[&empty_folder]);
            let logs = seal_concurrently(&mut world, first, [&delete_folder, &enter_folder]);
            let epoch = world.relay.epoch.clone();
            for log in logs {
                let store = world.macs[mac].store();
                world.macs[mac].workspace = store
                    .receive_sync(epoch.clone(), log.header.name, log.raw, world.clock)
                    .unwrap();
            }
            let workspace = &mut world.macs[mac].workspace;
            workspace.check_tree().unwrap();
            let shared = tab(workspace, SHARED);
            workspace.select_item("w", &shared).unwrap();
        }
    }
}

fn unsent_edits(world: &World, id: &str) -> i64 {
    let database = rusqlite::Connection::open(&world.macs[0].path).unwrap();
    database
        .query_row(
            "SELECT COUNT(*) FROM sync_outbox WHERE CAST(intent AS TEXT) LIKE '%\"kind\":\"item\"%'
                AND CAST(intent AS TEXT) LIKE '%' || ?1 || '%'",
            [id],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn a_restart_after_an_unsent_folder_deletion_makes_no_edit() {
    let mut world = shared_start(&[], &[&empty_folder]);
    world.macs[1].edit(|workspace| folder(workspace, "inner", "folder", &[]).unwrap());
    world.send(1);
    world.macs[0].edit(|workspace| delete_folder(workspace).unwrap());
    world.receive(0).unwrap();
    assert!(in_sidebar(&world.macs[0].workspace, "inner"));
    world.macs[0].edit(|workspace| new_first_space(workspace).unwrap());
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    assert_eq!(unsent_edits(&world, "inner"), 0);
    world.settle().unwrap();
    assert_eq!(shared_place(&world, 1, "inner")["parent"], "folder");
}

#[test]
fn a_repaired_place_does_not_depend_on_unsent_spaces() {
    let mut world = shared_start(&["trip"], &[]);
    for log in seal_concurrently(&mut world, 0, [&delete_trip, &open_in_trip]) {
        world.relay.append(log);
    }
    world.macs[0].edit(|workspace| new_first_space(workspace).unwrap());
    world.receive(0).unwrap();
    world.receive(1).unwrap();
    for mac in &world.macs {
        let opened = tab(&mac.workspace, OPENED);
        let parent = mac.workspace.items[&opened].membership.parent.as_deref();
        assert_eq!(parent, Some("home:today"));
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
    world.macs[0].edit(|workspace| workspace.rename_folder("folder", "Mine").unwrap());
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.macs[1].edit(|workspace| {
        workspace
            .move_item("moving", "home:pinned", 0, false)
            .unwrap()
    });
    world.send(1);
    world.receive(0).unwrap();
    assert_eq!(parent(&world), "moving");
    world.macs[0].workspace.check_tree().unwrap();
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
    world.macs[0].edit(|workspace| {
        workspace
            .move_item(&moved, "home:pinned", 0, false)
            .unwrap()
    });
    forget_repairs(&world, 0, &moved);
    world.reopen(0);
    world.macs[0].workspace.check_tree().unwrap();
    world.settle().unwrap();
    assert_eq!(shared_place(&world, 1, &moved)["parent"], "home:pinned");
}

#[test]
fn a_tab_of_a_profile_without_spaces_stays_in_the_archive() {
    let mut world = shared_start(&[], &[]);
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
    let delete = |workspace: &mut Workspace| workspace.delete_space("work");
    let open = |workspace: &mut Workspace| {
        let mut ops = workspace.show_space("w", "work")?;
        ops.extend(workspace.create_tab("w", OPENED)?);
        Ok(ops)
    };
    sign_concurrently(&mut world, 0, [&delete, &open]);
    let left = tab(&world.macs[0].workspace, OPENED);
    for mac in &world.macs {
        assert!(mac.workspace.is_archived(&left));
    }
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    assert_eq!(unsent_edits(&world, &left), 0);
    world.macs[0].edit(|workspace| workspace.rename_tab(&left, "Mine").unwrap());
    world.receive(0).unwrap();
    assert!(world.macs[0].workspace.is_archived(&left));
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Light));
    assert_eq!(unsent_edits(&world, &left), 1);
    world.settle().unwrap();
    for mac in &world.macs {
        assert!(in_archive(&mac.workspace, &left));
        assert_eq!(mac.workspace.items[&left].title.as_deref(), Some("Mine"));
    }
    assert_eq!(shared_place(&world, 1, &left)["parent"], "work:today");
}

#[test]
fn a_restart_after_splitting_a_favorite_makes_no_edit() {
    let favorite = |workspace: &mut Workspace| {
        let favorites = workspace.spaces[0].favorites.clone().unwrap();
        workspace.move_item(&tab(workspace, SHARED), &favorites, 0, false)
    };
    let mut world = shared_start(&[], &[&favorite]);
    let shared = tab(&world.macs[0].workspace, SHARED);
    world.macs[0].edit(|workspace| add_a_pane(workspace).unwrap());
    assert_eq!(unsent_edits(&world, &shared), 1);
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    assert_eq!(unsent_edits(&world, &shared), 1);
    let split = world.macs[0].workspace.outermost_split(&shared).unwrap();
    assert_eq!(unsent_edits(&world, &split), 1);
    world.settle().unwrap();
    assert_same_and_shared(&world, &[&split]);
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
        assert_eq!(parent, Some("second:today"));
    }
    world.reopen(0);
    world.macs[0].edit(|workspace| workspace.set_theme(Theme::Dark));
    world.settle().unwrap();
    assert_eq!(shared_places(&world), before);
}

fn too_large() -> String {
    format!("data:text/html,{}", "x".repeat(1_049_000))
}

fn hold_a_large_tab(world: &mut World, mac: usize) -> Id {
    let large = world.macs[mac].open_tab("https://large.test");
    world.settle().unwrap();
    world.macs[mac].edit(|workspace| workspace.set_tab_url(&large, &too_large()).unwrap());
    world.settle().unwrap();
    let pending = world.macs[mac].store().sync_pending().unwrap();
    assert_eq!((pending.queued, pending.oversized), (0, 1));
    large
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
fn renaming_a_repaired_item_beside_a_held_edit_shares_no_place() {
    for mac in [0, 1] {
        for (name, mut world) in repaired_starts() {
            let large = hold_a_large_tab(&mut world, mac);
            let mut before = shared_places(&world);
            world.receive(mac).unwrap();
            for title in ["One", "Two"] {
                world.macs[mac].edit(|workspace| match name {
                    "cycle" => workspace.rename_folder("folder", title).unwrap(),
                    "opened" => workspace
                        .rename_tab(&tab(workspace, OPENED), title)
                        .unwrap(),
                    _ => workspace
                        .rename_tab(&tab(workspace, SHARED), title)
                        .unwrap(),
                });
                world.upload(mac, Delivery::LostRequest).unwrap();
                assert_stored_as_shown(&world, name);
            }
            world.settle().unwrap();
            let mut after = shared_places(&world);
            before.retain(|(id, _)| *id != large);
            after.retain(|(id, _)| *id != large);
            assert_eq!(after, before, "{name}, Mac {mac}");
            world.macs[mac]
                .edit(|workspace| workspace.set_tab_url(&large, "https://short.test").unwrap());
            world.converge().unwrap();
        }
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
        assert_eq!(shared_place(&world, 1 - mac, &left)["parent"], "folder");
    }
}

#[test]
fn a_tab_moved_under_a_held_and_repaired_folder_is_sent_once_the_folder_fits() {
    for mac in [0, 1] {
        for first in [0, 1] {
            let mut world = shared_start(&["trip"], &[&empty_folder]);
            let to_trip =
                |workspace: &mut Workspace| workspace.move_item("folder", "trip:pinned", 0, false);
            sign_concurrently(&mut world, first, [&delete_trip, &to_trip]);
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
            assert_eq!(shared_place(&world, 0, "folder")["parent"], "trip:pinned");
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
fn a_tab_repaired_without_any_space_waits_in_the_archive_for_a_new_space() {
    let delete_home = |workspace: &mut Workspace| workspace.delete_space("home");
    let delete_trip_and_open = |workspace: &mut Workspace| {
        let mut ops = workspace.delete_space("trip")?;
        ops.extend(workspace.create_tab("w", OPENED)?);
        Ok(ops)
    };
    for (held, relaunched) in [(false, false), (false, true), (true, false), (true, true)] {
        for mac in [0, 1] {
            let mut world = shared_start(&["trip"], &[]);
            for other in &mut world.macs {
                other.edit(|workspace| workspace.show_space("w", "home").unwrap());
            }
            let large = held.then(|| hold_a_large_tab(&mut world, mac));
            let mut changes: [Change; 2] = [&delete_home, &delete_home];
            changes[mac] = &delete_trip_and_open;
            sign_concurrently(&mut world, 0, changes);
            let left = tab(&world.macs[mac].workspace, OPENED);
            let label = format!("held {held}, relaunched {relaunched}, Mac {mac}");
            assert_stored_as_shown(&world, &label);
            if relaunched {
                world.reopen(mac);
            }
            for other in &world.macs {
                assert!(other.workspace.spaces.is_empty(), "{label}");
                assert!(in_archive(&other.workspace, &left), "{label}");
                if let Some(id) = &large {
                    assert!(in_archive(&other.workspace, id), "{label}");
                }
            }
            let mut without_space = world.macs[mac].workspace.clone();
            assert!(without_space.create_tab("w", "https://none.test").is_err());
            world.macs[mac].edit(|workspace| workspace.create_space("w", "Next", "next").unwrap());
            world.settle().unwrap();
            assert_stored_as_shown(&world, &label);
            assert_eq!(
                in_archive(&world.macs[0].workspace, &left),
                in_archive(&world.macs[1].workspace, &left),
                "{label}"
            );
            if let Some(id) = &large {
                if in_archive(&world.macs[mac].workspace, id) {
                    world.macs[mac].edit(|workspace| workspace.restore_item("w", id).unwrap());
                }
                world.macs[mac]
                    .edit(|workspace| workspace.set_tab_url(id, "https://short.test").unwrap());
            }
            world
                .converge()
                .unwrap_or_else(|stop| panic!("{label}: {stop:?}"));
            use_tabs(&mut world, mac, OPENED).unwrap_or_else(|error| panic!("{label}: {error}"));
        }
    }
}

#[test]
fn an_open_tab_keeps_its_page_when_a_receipt_repairs_it() {
    for first in [0, 1] {
        for (held, mac) in [(false, 0), (false, 1), (true, 0), (true, 1)] {
            let mut world = shared_start(&[], &[&empty_folder]);
            let shared = tab(&world.macs[0].workspace, SHARED);
            world.macs[mac].edit(|workspace| workspace.select_item("w", &shared).unwrap());
            world.settle().unwrap();
            if held {
                hold_a_large_tab(&mut world, mac);
            }
            let before = world.macs[mac].workspace.items[&shared].clone();
            assert_eq!(before.lifecycle, Lifecycle::Open);
            sign_concurrently(&mut world, first, [&delete_folder, &enter_folder]);
            let after = &world.macs[mac].workspace.items[&shared];
            assert_eq!(after.membership.parent.as_deref(), Some("home:today"));
            assert_eq!(after.lifecycle, Lifecycle::Open, "held {held}, Mac {mac}");
            assert_eq!(after.profile_id, before.profile_id);
        }
    }
}
