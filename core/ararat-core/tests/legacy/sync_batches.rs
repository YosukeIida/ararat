
use ararat_core::model::{ItemKind, Op, Record};
use crate::sync_world::*;

use crate::sync_support;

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

#[test]
fn clearing_today_survives_each_stop_and_undo() {
    let mut world = World::new(2);
    populate_long_ids(&mut world);
    world.converge().unwrap();
    let mut batch = None;
    world.macs[0].edit(|w| {
        let (ops, b) = w.clear_today("home").unwrap();
        batch = Some(b);
        ops
    });
    world.receive(0).unwrap();
    for i in 0..2 {
        assert!(world.upload(0, Delivery::LostReceipt).unwrap());
        world.reopen(0);
        world.receive(1).unwrap();
        let w = &world.macs[1].workspace;
        let count = w.items.keys().filter(|id| w.is_archived(id)).count();
        if i == 0 {
            assert!((1..RECORDS).contains(&count));
        } else {
            assert_eq!(count, RECORDS);
        }
        world.receive(0).unwrap();
        if i == 0 {
            world.macs[0].edit(|w| {
                w.undo_clear_today("w", batch.as_ref().unwrap(), None)
                    .unwrap()
            });
            assert_eq!(
                world.macs[0]
                    .workspace
                    .items
                    .keys()
                    .filter(|id| world.macs[0].workspace.is_archived(id))
                    .count(),
                0
            );
            world.receive(0).unwrap();
        }
    }
    rows(&mut world, |w, _| {
        assert!(
            w.items
                .values()
                .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
                .all(|item| w.is_archived(&item.id)
                    || item.membership.parent.as_deref() == Some("home:today"))
        );
    });
    assert!(
        world.macs[1]
            .workspace
            .items
            .keys()
            .all(|id| !world.macs[1].workspace.is_archived(id))
    );
}

fn rows(world: &mut World, mut check: impl FnMut(&ararat_core::model::Workspace, usize)) {
    let mut n = 0;
    while world.sync(0).unwrap() {
        world.receive(1).unwrap();
        world.reopen(0);
        n += 1;
        check(&world.macs[1].workspace, n);
        if world.relay.logs.len() % 5 == 0 {
            checkpoint(world);
        }
        assert!(n < 20);
    }
    assert!(n >= 2);
    world.converge().unwrap();
}

fn populate_without_sync(world: &mut World, n: usize) {
    populate_activity(world, n, &address(), |i| format!("{i:032x}"));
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
fn a_checkpoint_and_a_remote_rename_between_rows_survive_a_lost_request() {
    let mut world = World::new(2);
    populate_without_sync(&mut world, RECORDS);
    assert!(world.sync_with(0, Delivery::LostRequest).unwrap());
    let db = rusqlite::Connection::open(&world.macs[0].path).unwrap();
    let (frozen, prefix, tail): (Vec<u8>, Vec<u8>, Vec<u8>) = db
        .query_row(
            "SELECT a.blob, a.intent, b.intent FROM sync_outbox a JOIN sync_outbox b
         ON b.ordinal = a.ordinal + 1 WHERE a.blob IS NOT NULL AND b.status = 'queued'",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    drop(db);
    let mut keys = std::collections::BTreeSet::new();
    for raw in [prefix, tail] {
        let edits: Vec<ararat_core::sync::records::Edit> = serde_json::from_slice(&raw).unwrap();
        let ids: std::collections::BTreeSet<_> = edits
            .iter()
            .filter(|e| e.key.kind == "item")
            .map(|e| &e.key.id)
            .collect();
        assert!(!ids.is_empty());
        for edit in &edits {
            if edit.key.kind == "last_selected" {
                assert!(ids.contains(&edit.key.id));
            }
            assert!(keys.insert(edit.key.clone()));
        }
    }
    assert_eq!(
        keys.iter().filter(|key| key.kind == "item").count(),
        RECORDS
    );
    world.reopen(0);
    assert!(world.sync(0).unwrap());
    assert!(world.relay.logs.last().unwrap().raw == frozen);
    world.receive(1).unwrap();
    let peer = &mut world.macs[1];
    let id = peer
        .workspace
        .items
        .values()
        .find(|t| matches!(t.kind, ItemKind::Tab { .. }))
        .unwrap()
        .id
        .clone();
    peer.edit(|w| w.rename_tab(&id, "From second Mac").unwrap());
    world.send(1);
    checkpoint(&mut world);
    world.converge().unwrap();
    for m in &world.macs {
        assert_eq!(
            m.workspace.items[&id].title.as_deref(),
            Some("From second Mac")
        );
        assert_eq!(
            m.workspace
                .items
                .values()
                .filter(|t| matches!(t.kind, ItemKind::Tab { .. }))
                .count(),
            RECORDS
        );
    }
}

#[test]
#[ignore = "cargo test --release -p ararat-core --test sync_batches -- --ignored"]
fn changing_the_profile_of_3000_ordinary_tabs() {
    for timing in [Move::BeforeChange, Move::AfterChange, Move::AfterRestart] {
        change_profile(3000, ordinary_id, true, timing);
    }
    change_profile(2800, ordinary_id, false, Move::AfterRestart);
}

enum Move {
    BeforeChange,
    AfterChange,
    AfterRestart,
}

fn ordinary_id(i: usize) -> String { format!("{i:032x}") }

fn change_profile(n: usize, tab_id: fn(usize) -> String, oversized: bool, timing: Move) {
    use ararat_core::{
        import::bind_imported_items,
        model::{Profile, Theme, Workspace},
    };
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
    if matches!(timing, Move::BeforeChange) {
        move_half(&mut world, "old:today");
        world.converge().unwrap();
    }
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
    if matches!(timing, Move::BeforeChange) {
        world.converge().unwrap();
        for mac in &world.macs {
            let w = &mac.workspace;
            assert_eq!(w.children("old:today").len(), n / 2);
            assert_eq!(w.children("home:today").len(), n / 2);
            assert_eq!(
                w.space_of("home:today").unwrap().profile.directory(),
                SECOND
            );
        }
        return;
    }
    let child = world.macs[0].open_tab("https://example.test/needs-the-new-profile");
    world.macs[0].edit(|w| w.set_theme(Theme::Dark));
    world.settle().unwrap();
    let pending = world.macs[0].store().sync_pending().unwrap();
    if oversized {
        assert_eq!(pending.oversized, 1);
        assert_eq!(
            pending.examples[0],
            "Home · Space too large to change profiles."
        );
        assert!(!world.macs[1].workspace.items.contains_key(&child));
    } else {
        use ararat_core::sync::wire::Key;
        assert_eq!((pending.oversized, pending.dependent), (0, 0));
        let peer = &world.macs[1];
        let fields = peer.store().sync_state().unwrap().frontiers();
        let owner = fields[&Key::v1("space_profile", "home")][0].dot;
        assert_eq!(
            fields
                .iter()
                .filter(|(key, entries)| key.kind == "item_place" && entries[0].dot == owner)
                .count(),
            n
        );
        assert_eq!(
            peer.workspace.space_of(&child).unwrap().profile.directory(),
            SECOND
        );
    }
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
    if matches!(timing, Move::AfterRestart) {
        world.reopen(0);
    }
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
    let pending = owner.store().sync_pending().unwrap();
    assert_eq!(
        (pending.oversized, pending.dependent),
        if oversized { (1, 2) } else { (0, 0) }
    );
    assert_eq!(owner.workspace.children("new:today").len(), n / 2);
    assert_eq!(owner.workspace.children("home:today").len(), n + 1 - n / 2);
    if oversized {
        assert_eq!(peer.workspace.children("home:today").len(), n);
        assert!(peer.workspace.children("new:today").is_empty());
        assert!(!peer.workspace.items.contains_key(&child));
    } else {
        assert_eq!(peer.workspace.children("home:today").len(), n + 1 - n / 2);
        assert_eq!(peer.workspace.children("new:today").len(), n / 2);
        assert!(peer.workspace.items.contains_key(&child));
    }
    assert!(owner.shared() == peer.shared());
}

#[test]
fn requeues_status_written_by_the_previous_version() {
    let mut world = World::new(2);
    world.macs[0].open_tab("https://a.test");
    let db = rusqlite::Connection::open(&world.macs[0].path).unwrap();
    db.execute("UPDATE sync_outbox SET status = 'oversized'", [])
        .unwrap();
    drop(db);
    world.reopen(0);
    assert_eq!(world.macs[0].store().sync_pending().unwrap().queued, 1);
    world.converge().unwrap();
}

#[test]
fn a_folder_changing_profiles_is_not_a_split() {
    let mut world = World::new(2);
    world.macs[0].edit(|w| {
        let mut ops = w
            .create_space_in_profile_ops("Work", "work", SECOND)
            .unwrap();
        for op in &ops {
            w.apply(op);
        }
        ops.extend(
            w.create_folder("papers", "Papers", "home:pinned", 0, &[])
                .unwrap(),
        );
        ops
    });
    let mut tabs = Vec::new();
    for _ in 0..2 {
        let tab = world.macs[0].open_tab(&format!("https://example.test/{}", "x".repeat(530_000)));
        world.macs[0].edit(|w| w.move_item(&tab, "papers", 0, true).unwrap());
        tabs.push(tab);
    }
    world.converge().unwrap();
    world.macs[0].edit(|w| {
        let mut ops = Vec::new();
        tabs.push("papers".into());
        for id in tabs {
            let mut item = w.items[&id].clone();
            item.profile_id = Some(SECOND_ID);
            if let ItemKind::Tab { url, .. } = &mut item.kind {
                url.push_str("/updated");
            }
            if id == "papers" {
                item.membership.parent = Some("work:pinned".into());
            }
            let op = Op::Put(Record::Item(item));
            w.apply(&op);
            ops.push(op);
        }
        ops
    });
    world.settle().unwrap();
    let pending = world.macs[0].store().sync_pending().unwrap();
    assert_eq!(
        pending.examples[0],
        "Work › Papers · Folder too large to change profiles."
    );
}

#[test]
fn later_field_survives_a_change_split_between_logs() {
    let mut world = World::with_members(3, 2);
    let tab = world.macs[0].open_tab("https://later.test");
    world.settle().unwrap();
    let note = sync_support::note(&tab);
    world.clock += 1;
    world.relay.append(sync_support::seal_fields(
        &world.macs[0].store().sync_state().unwrap(),
        &world.relay.epoch,
        &C,
        vec![note.clone()],
        world.clock,
    ));
    world.settle().unwrap();
    let start = world.relay.logs.len();
    populate(&mut world, RECORDS, &address(), long_id);
    let before = world.relay.logs.len();
    world.settle().unwrap();
    assert!(world.relay.logs.len() > before + 1 && before > start);
    for mac in &world.macs {
        assert_eq!(mac.shared()[&note.key], sync_support::NOTE);
    }
}
