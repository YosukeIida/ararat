
use std::sync::Arc;

use ararat_core::{
    edit::EditError,
    model::{Id, ItemKind, Lifecycle, Op, SplitSide, Theme, Workspace},
    storage::Store,
    sync::{
        catchup::{CatchUp, Staged},
        crypto::{Epoch, Sealed, epoch_key, public_key},
        roster::Replacement,
        transport::Client,
        wire::{Head, Key},
    },
};
use zeroize::Zeroizing;

use crate::sync_world::*;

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


fn use_first_space(workspace: &mut Workspace) -> Vec<Op> {
    let mut ops = new_first_space(workspace).unwrap();
    ops.extend(rename_the_tab(workspace).unwrap());
    ops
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

#[test]
fn archiving_one_pane_queues_nothing_after_reopen_and_restores_into_the_split() {
    let mut world = World::new(2);
    let one = world.macs[0].open_tab("https://one.test/");
    let two = world.macs[0].open_tab("https://two.test/");
    let mut split = Id::new();
    world.macs[0].edit(|workspace| {
        let mut ops = workspace
            .create_folder("folder", "Folder", "home:pinned", 0, &[])
            .unwrap();
        let (split_ops, change) = workspace.make_split(&two, &one, SplitSide::Right).unwrap();
        split = change.split;
        ops.extend(split_ops);
        ops.extend(workspace.move_item(&split, "folder", 0, false).unwrap());
        ops
    });
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.archive_item(&one).unwrap());
    world.settle().unwrap();
    for mac in 0..2 {
        world.reopen(mac);
    }
    world.settle().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.store().sync_pending().unwrap(), Default::default());
        assert!(mac.workspace.is_archived(&one));
        assert_eq!(mac.workspace.items[&one].membership.parent.as_deref(), Some(split.as_str()));
        assert_eq!(mac.workspace.items[&two].membership.parent.as_deref(), Some(split.as_str()));
        mac.workspace.check_tree().unwrap();
        let state = mac.store().sync_state().unwrap();
        let view = state.workspace(&mac.workspace).unwrap();
        view.check_tree().unwrap();
        assert_eq!(view.items[&one].membership.parent.as_deref(), Some("home:today"));
        assert_eq!(view.items[&two].membership.parent.as_deref(), Some("folder"));
    }
    for mac in 0..2 {
        world.macs[mac].edit(|workspace| workspace.restore_item("w", &one).unwrap());
        let workspace = &world.macs[mac].workspace;
        assert_eq!(workspace.items[&one].membership.parent.as_deref(), Some(split.as_str()));
        assert!(workspace.items.contains_key(&split));
        workspace.check_tree().unwrap();
    }
}
