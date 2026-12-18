mod sync_support;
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
            assert!((1..RECORDS).contains(&moved));
        }
    });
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
            assert!((1..RECORDS).contains(&received));
        }
    });
    assert!(
        children
            .iter()
            .all(|id| world.macs[1].workspace.items.contains_key(id))
    );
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
            assert!((1..total).contains(&count(w)));
        }
    });
    assert_eq!(count(&world.macs[1].workspace), total);
    world.delete_second_profile(0).unwrap();
    rows(&mut world, |w, _| {
        assert!(count(w) == 0 || w.logical_profile_id(SECOND).is_some());
    });
    assert_eq!(count(&world.macs[1].workspace), 0);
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
    rows(&mut world, |w, i| {
        if i == 1 {
            assert!((2..n).contains(&w.last_selected.len()));
        }
        assert!(w.last_selected.keys().all(|id| w.items.contains_key(id)));
    });
    assert_eq!(world.macs[1].workspace.last_selected.len(), n);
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
            assert!((1..n).contains(&count));
        }
        assert_eq!(
            count,
            visible
                .keys()
                .filter(|key| key.kind == "last_selected")
                .count()
        );
    });
    assert!(
        world.macs[1]
            .local()
            .keys()
            .all(|key| key.kind != "item" && key.kind != "last_selected")
    );
}

#[test]
#[ignore = "cargo test --release -p ararat-core --test sync_batches -- --ignored"]
fn changing_the_profile_of_3000_ordinary_tabs() {
    for timing in [Move::BeforeChange, Move::AfterChange, Move::AfterRestart] {
        change_profile(3000, ordinary_id, true, timing);
    }
    change_profile(2800, ordinary_id, false, Move::AfterRestart);
}

#[test]
fn moving_tabs_after_a_profile_change_keeps_the_whole_change_pending() {
    change_profile(RECORDS, long_id, true, Move::AfterRestart);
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
    assert_eq!(
        world.macs[1].workspace.items["c"]
            .membership
            .parent
            .as_deref(),
        Some("y")
    );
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
            assert!(archived > previous);
            previous = archived;
        });
        assert_eq!(previous, expected);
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
        assert!(count < remaining);
        remaining = count;
    });
    assert_eq!(remaining, 0);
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

#[test]
fn retryable_fetch_does_not_pause_the_writer() {
    let world = World::new(2);
    let store = world.macs[0].store();
    use ararat_core::storage::StoreError;
    for error in [
        StoreError::http(429),
        StoreError::network(),
        StoreError::http(503),
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY), None).into(),
    ] {
        store.pause_sync(&error).unwrap();
        assert!(!store.sync_pending().unwrap().paused);
    }
    store
        .pause_sync(&StoreError::new("Unsupported sync envelope version".into()))
        .unwrap();
    assert!(store.sync_pending().unwrap().paused);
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

#[test]
fn edits_follow_their_creations_across_outbox_parts() {
    let mut world = World::new(2);
    populate_long_ids(&mut world);
    let id = long_id(RECORDS - 1);
    world.macs[0].edit(|w| w.rename_tab(&id, "last").unwrap());
    world.receive(0).unwrap();
    assert!(world.upload(0, Delivery::LostReceipt).unwrap());
    world.reopen(0);
    world.receive(1).unwrap();
    assert!(!world.macs[1].workspace.items.contains_key(&id));
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&id].title.as_deref(), Some("last"));
    }
}
