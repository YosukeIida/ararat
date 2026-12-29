mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use ararat_core::{
    key_bindings::KeyCombination,
    model::{ArchiveAfter, Id, ItemKind, Op, Profile, SplitSide, Theme, Workspace},
    routing::{Destination, SpaceTarget},
    sync::{
        records::{self, Projection},
        replica::Limit,
        wire::Key,
    },
};

use sync_world::*;

#[test]
fn private_tabs_survive_a_restart_and_shared_edits_still_arrive_on_both_macs() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    rusqlite::Connection::open(&mac.path).unwrap()
        .execute("INSERT INTO sync_local_key VALUES ('space', 'private')", []).unwrap();
    mac.edit(|w| w.create_space("w", "Private", "private").unwrap());
    let private = mac.open_tab("https://private.test/");
    mac.edit(|w| w.move_item(&shared, "private:today", 0, false).unwrap());
    world.reopen(0);
    let mac = &mut world.macs[0];
    mac.edit(|w| w.rename_tab(&shared, "Personal").unwrap());
    mac.edit(|w| w.move_item(&private, "home:today", 0, false).unwrap());
    mac.edit(|w| w.rename_space("home", "Changed").unwrap());
    world.settle().unwrap();
    let other = &world.macs[1].workspace;
    assert_eq!(other.spaces.len(), 1);
    assert_eq!(other.spaces[0].title, "Changed");
    assert_eq!(other.items[&shared].membership.parent.as_deref(), Some("home:today"));
    assert_eq!(other.items[&shared].title, None);
    assert!(!other.items.contains_key(&private));
    assert!(!world.macs[1].shared().contains_key(&Key::v1("last_selected", &private)));
    let incoming = world.macs[1].open_tab("https://incoming.test/");
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(local.items.contains_key(&incoming));
    assert_eq!(local.items[&shared].membership.parent.as_deref(), Some("private:today"));
    assert_eq!(local.items[&shared].title.as_deref(), Some("Personal"));
    assert_eq!(local.items[&private].membership.parent.as_deref(), Some("home:today"));
    for mac in &world.macs {
        assert_eq!(mac.store().replica_pending().unwrap().edits, 0);
    }
}

#[test]
fn removing_a_tab_from_a_private_folder_leaves_it_open_on_the_other_mac() {
    for clear in [false, true] {
        let (mut world, shared) = World::with_shared_tab();
        let mac = &mut world.macs[0];
        rusqlite::Connection::open(&mac.path).unwrap()
            .execute("INSERT INTO sync_local_key VALUES ('item', 'private')", []).unwrap();
        mac.edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap());
        mac.edit(|w| w.move_item(&shared, "folder", 0, false).unwrap());
        world.settle().unwrap();
        let mac = &mut world.macs[0];
        mac.edit(|w| w.create_folder("private", "Private", "home:pinned", 0, &[]).unwrap());
        mac.edit(|w| w.move_item(&shared, "private", 0, false).unwrap());
        mac.edit(|w| w.delete_folder("folder").unwrap());
        mac.edit(|w| w.archive_item(&shared).unwrap());
        if clear {
            let listed = mac.store().replica_clear_preview(mac.workspace.clone(), Some(&Profile::Default));
            assert!(listed.contains(&shared));
            mac.workspace = mac.store().confirm_clear(listed).unwrap().unwrap();
        } else {
            mac.edit(|w| w.delete_archive_item(&shared).unwrap());
        }
        world.settle().unwrap();
        assert!(!world.macs[0].workspace.items.contains_key(&shared));
        let other = &world.macs[1].workspace;
        assert!(!other.items.contains_key("folder") && !other.items.contains_key("private"));
        assert!(other.items.contains_key(&shared) && !other.is_archived(&shared));
        world.macs[0].edit(|w| w.rename_space("home", "Changed").unwrap());
        world.settle().unwrap();
        assert_eq!(world.macs[1].workspace.spaces[0].title, "Changed");
    }
}

#[test]
fn deleting_a_private_folder_leaves_a_newly_received_tab_open_on_the_other_mac() {
    let mut world = World::new(2);
    world.macs[0].edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap());
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    rusqlite::Connection::open(&mac.path).unwrap()
        .execute("INSERT INTO sync_local_key VALUES ('item', 'private')", []).unwrap();
    mac.edit(|w| w.create_folder("private", "Private", "home:pinned", 0, &[]).unwrap());
    mac.edit(|w| w.move_item("folder", "private", 0, false).unwrap());
    let tab = world.macs[1].open_tab("https://incoming.test/");
    world.macs[1].edit(|w| w.move_item(&tab, "folder", 0, false).unwrap());
    world.settle().unwrap();
    assert_eq!(world.macs[0].workspace.items[&tab].membership.parent.as_deref(), Some("folder"));
    world.macs[0].edit(|w| w.delete_folder("folder").unwrap());
    world.settle().unwrap();
    assert!(world.macs[0].workspace.is_archived(&tab));
    let other = &world.macs[1].workspace;
    assert!(!other.is_archived(&tab));
    assert_eq!(other.items[&tab].membership.parent.as_deref(), Some("folder"));
}

fn private_tab(mac: &mut Mac) -> Id {
    let ops = mac.workspace.create_tab("w", "https://private.test/").unwrap();
    let private = mac.workspace.selected("w").unwrap().to_owned();
    rusqlite::Connection::open(&mac.path).unwrap()
        .execute("INSERT INTO sync_local_key VALUES ('item', ?1)", [&private]).unwrap();
    mac.store().write_confirmed(ops).unwrap();
    private
}

#[test]
fn a_shared_tab_split_with_a_private_tab_keeps_syncing() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let private = private_tab(mac);
    let order = mac.workspace.items[&private].membership.order.clone();
    mac.edit(|w| w.make_split(&shared, &private, SplitSide::Right).unwrap().0);
    mac.edit(|w| w.rename_tab(&shared, "In the split").unwrap());
    world.settle().unwrap();
    let title = |world: &World, mac: usize| world.macs[mac].workspace.items[&shared].title.clone();
    assert!(!world.macs[1].workspace.items.contains_key(&private));
    assert_eq!(title(&world, 1).as_deref(), Some("In the split"));
    let mut view = world.macs[1].workspace.clone();
    view.collapse_splits();
    assert_eq!(view.items[&shared].membership.parent.as_deref(), Some("home:today"));
    assert_eq!(view.items[&shared].membership.order, order);
    world.macs[0].edit(|w| w.separate_pane(&shared).unwrap());
    world.macs[0].edit(|w| w.rename_tab(&shared, "Separated").unwrap());
    world.settle().unwrap();
    assert_eq!(title(&world, 1).as_deref(), Some("Separated"));
    world.macs[1].edit(|w| w.rename_tab(&shared, "From the other Mac").unwrap());
    world.settle().unwrap();
    assert_eq!(title(&world, 0).as_deref(), Some("From the other Mac"));
    assert!(!world.macs[1].workspace.items.contains_key(&private));
}

#[test]
fn a_private_pane_between_shared_panes_preserves_their_order_and_relative_widths() {
    let (mut world, first) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &first, SplitSide::Right).unwrap().0);
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    let split = mac.workspace.outermost_split(&first).unwrap();
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &first, SplitSide::Right).unwrap().0);
    mac.edit(|w| w.set_split_factors(&split, vec![
        (first.clone(), 1.0), (private.clone(), 4.0), (second.clone(), 3.0),
    ]).unwrap());
    world.settle().unwrap();
    let other = &world.macs[1];
    assert!(!other.workspace.items.contains_key(&private));
    let raw = &other.shared()[&Key::v1("item", &split)];
    assert!(!std::str::from_utf8(raw).unwrap().contains(&private));
    assert_eq!(other.workspace.split_factors(&split).unwrap(), [(first.clone(), 0.25), (second.clone(), 0.75)]);
    world.macs[1].edit(|w| w.set_split_factors(&split, vec![
        (first.clone(), 0.75), (second.clone(), 0.25),
    ]).unwrap());
    world.settle().unwrap();
    let widths = world.macs[0].workspace.split_factors(&split).unwrap();
    assert_eq!(widths.len(), 3);
    for ((id, width), (pane, expected)) in widths.iter().zip([(first, 0.375), (private, 0.5), (second, 0.125)]) {
        assert_eq!(id, &pane);
        assert!((width - expected).abs() < 1e-12);
    }
}

#[test]
fn a_private_tab_moves_to_another_today_when_the_other_mac_deletes_its_space() {
    let mut world = World::new(2);
    let mac = &mut world.macs[0];
    mac.edit(|w| w.create_space("w", "Trip", "trip").unwrap());
    let private = private_tab(mac);
    assert_eq!(mac.workspace.items[&private].membership.parent.as_deref(), Some("trip:today"));
    world.settle().unwrap();
    world.macs[1].edit(|w| w.delete_space("trip").unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert_eq!(local.items[&private].membership.parent.as_deref(), Some("home:today"));
    assert!(!local.is_archived(&private));
    assert!(!world.macs[1].workspace.items.contains_key(&private));
}

#[test]
fn a_private_tab_stays_in_today_when_the_other_mac_deletes_its_folder() {
    let mut world = World::new(2);
    let mac = &mut world.macs[0];
    mac.edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap());
    let private = private_tab(mac);
    mac.edit(|w| w.move_item(&private, "folder", 0, false).unwrap());
    world.settle().unwrap();
    world.macs[1].edit(|w| w.delete_folder("folder").unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(!local.is_archived(&private) && local.is_in_today(&private));
}

#[test]
fn a_private_pane_stays_in_today_when_the_other_mac_dissolves_the_split() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &shared, SplitSide::Right).unwrap().0);
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &shared, SplitSide::Right).unwrap().0);
    world.settle().unwrap();
    world.macs[1].edit(|w| w.separate_pane(&second).unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(!local.is_archived(&private) && local.is_in_today(&private));
}

#[test]
fn a_private_pane_stays_in_today_when_the_other_mac_deletes_the_only_shared_pane() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &shared, SplitSide::Right).unwrap().0);
    world.settle().unwrap();
    let other = &mut world.macs[1];
    other.edit(|w| w.archive_item(&shared).unwrap());
    other.edit(|w| w.delete_archive_item(&shared).unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(!local.items.contains_key(&shared));
    assert!(!local.is_archived(&private) && local.is_in_today(&private));
}

#[test]
fn archiving_the_whole_split_on_another_mac_includes_its_private_pane() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &shared, SplitSide::Right).unwrap().0);
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &shared, SplitSide::Right).unwrap().0);
    let split = mac.workspace.outermost_split(&shared).unwrap();
    world.settle().unwrap();
    world.macs[1].edit(|w| w.archive_item(&split).unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(local.is_archived(&private));
    assert_eq!(local.items[&private].membership.parent.as_ref(), Some(&split));
}

#[test]
fn a_private_pane_archived_with_its_split_stays_archived_when_the_other_mac_deletes_the_split() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &shared, SplitSide::Right).unwrap().0);
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &shared, SplitSide::Right).unwrap().0);
    let split = mac.workspace.outermost_split(&shared).unwrap();
    world.settle().unwrap();
    world.macs[0].edit(|w| w.archive_item(&split).unwrap());
    world.settle().unwrap();
    assert!(world.macs[0].workspace.is_archived(&private));
    world.macs[1].edit(|w| w.delete_archive_item(&split).unwrap());
    world.settle().unwrap();
    let local = &world.macs[0].workspace;
    assert!(!local.items.contains_key(&split));
    assert!(local.is_archived(&private));
}

#[test]
fn repeated_width_changes_on_the_other_mac_do_not_shift_a_private_pane() {
    let (mut world, first) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &first, SplitSide::Right).unwrap().0);
    let split = mac.workspace.outermost_split(&first).unwrap();
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &first, SplitSide::Right).unwrap().0);
    mac.edit(|w| w.set_split_factors(&split, vec![
        (first.clone(), 0.13), (private.clone(), 0.61), (second.clone(), 0.26),
    ]).unwrap());
    world.settle().unwrap();
    for step in 1..20 {
        let share = f64::from(step) / 20.0;
        world.macs[1].edit(|w| w.set_split_factors(&split, vec![
            (first.clone(), share), (second.clone(), 1.0 - share),
        ]).unwrap());
        world.settle().unwrap();
        let widths = world.macs[0].workspace.split_factors(&split).unwrap();
        assert_eq!(widths.iter().map(|(id, _)| id).collect::<Vec<_>>(), [&first, &private, &second]);
        assert!((widths[1].1 - 0.61).abs() < 1e-9);
        assert!((widths[0].1 / (widths[0].1 + widths[2].1) - share).abs() < 1e-9);
        assert_eq!(world.macs[0].store().replica_pending().unwrap().edits, 0);
    }
}

#[test]
fn syncing_a_split_keeps_the_width_of_its_private_pane() {
    let (mut world, shared) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &shared, SplitSide::Right).unwrap().0);
    let split = mac.workspace.outermost_split(&shared).unwrap();
    world.settle().unwrap();
    let widths = vec![(shared, 0.25), (private, 0.75)];
    world.macs[0].edit(|w| w.set_split_factors(&split, widths.clone()).unwrap());
    world.settle().unwrap();
    assert_eq!(world.macs[0].workspace.split_factors(&split).unwrap(), widths);
}

#[test]
fn moving_a_private_pane_inside_a_shared_split_sends_nothing() {
    let (mut world, first) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    let second = mac.open_tab("https://second.test/");
    mac.edit(|w| w.make_split(&second, &first, SplitSide::Right).unwrap().0);
    let private = private_tab(mac);
    mac.edit(|w| w.make_split(&private, &first, SplitSide::Right).unwrap().0);
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    mac.edit(|w| w.make_split(&private, &first, SplitSide::Left).unwrap().0);
    mac.edit(|w| w.rename_tab(&private, "Private").unwrap());
    mac.edit(|w| w.make_split(&private, &second, SplitSide::Right).unwrap().0);
    let pending = mac.store().replica_pending().unwrap();
    assert_eq!((pending.edits, pending.items), (0, 0));
}

#[test]
fn a_tab_moved_into_a_space_deleted_on_the_other_mac_still_arrives() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    let tab = world.macs[1].open_tab("https://moved.test");
    world.macs[1].edit(|workspace| workspace.move_item(&tab, "trip:pinned", 0, false).unwrap());
    world.assert_both_still_send();
    let url = |mac: &Mac| match &mac.workspace.items[&tab].kind {
        ItemKind::Tab { url, .. } => url.clone(),
        _ => unreachable!(),
    };
    assert_eq!(
        [0, 1].map(|index| url(&world.macs[index])),
        ["https://moved.test"; 2]
    );
}

#[test]
fn a_folder_made_inside_one_whose_space_was_deleted_on_the_other_mac_still_arrives() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[1].edit(|workspace| {
        workspace
            .create_folder("outer", "Outer", "trip:pinned", 0, &[])
            .unwrap()
    });
    world.send(1);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| {
        workspace
            .create_folder("inner", "Inner", "outer", 0, &[])
            .unwrap()
    });
    world.assert_both_still_send();
    for mac in &world.macs {
        assert!(mac.workspace.items.contains_key("inner"));
    }
}

#[test]
fn a_rule_for_a_space_deleted_on_the_other_mac_still_arrives() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| {
        let trip = Destination::Space(SpaceTarget::Space("trip".into()));
        let added = rule(workspace, "mine".into(), &trip);
        workspace.add_rule(added).unwrap()
    });
    world.assert_both_still_send();
    for mac in &world.macs {
        assert!(mac.workspace.routing_rules.contains_key("mine"));
    }
}

#[test]
fn a_default_route_to_a_space_deleted_on_the_other_mac_does_not_stop_sending() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| {
        let trip = Destination::Space(SpaceTarget::Space("trip".into()));
        workspace.set_default_destination(trip).unwrap()
    });
    world.assert_both_still_send();
}

#[test]
fn reordering_a_rule_whose_space_was_deleted_does_not_stop_sending() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|workspace| {
        let first = rule(
            workspace,
            "first".into(),
            &Destination::Space(SpaceTarget::MostRecent),
        );
        workspace.add_rule(first).unwrap()
    });
    world.macs[0].edit(|workspace| {
        let trip = Destination::Space(SpaceTarget::Space("trip".into()));
        let second = rule(workspace, "second".into(), &trip);
        workspace.add_rule(second).unwrap()
    });
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.settle().unwrap();
    world.macs[0].edit(|workspace| workspace.move_rule("second", 0).unwrap());
    world.assert_both_still_send();
    for mac in &world.macs {
        let rules = mac.workspace.routing().rules;
        assert_eq!(
            rules.iter().map(|rule| &*rule.id).collect::<Vec<_>>(),
            ["second", "first"]
        );
    }
}

#[test]
fn using_a_tab_deleted_on_the_other_mac_does_not_stop_sending() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.macs[0].edit(|workspace| workspace.delete_archive_item(&tab).unwrap());
    world.send(0);
    world.wait_past_the_activity_interval();
    world.macs[1].edit(|workspace| workspace.select_item("w", &tab).unwrap());
    world.assert_both_still_send();
}

#[test]
fn renaming_a_space_deleted_on_the_other_mac_does_not_stop_later_edits() {
    let mut world = World::with_shared_spaces(&["trip"]);
    world.macs[0].edit(|workspace| workspace.delete_space("trip").unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| workspace.rename_space("trip", "Holiday").unwrap());
    world.assert_both_still_send();
}

#[test]
fn renaming_a_tab_deleted_on_the_other_mac_does_not_stop_later_edits() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|workspace| workspace.archive_item(&tab).unwrap());
    world.macs[0].edit(|workspace| workspace.delete_archive_item(&tab).unwrap());
    world.send(0);
    world.macs[1].edit(|workspace| workspace.rename_tab(&tab, "Mine").unwrap());
    world.assert_both_still_send();
}

fn create_work_space(workspace: &mut Workspace) -> Vec<Op> {
    let ops = workspace
        .create_space_in_profile_ops("Work", "work", SECOND)
        .unwrap();
    for op in &ops {
        workspace.apply(op);
    }
    ops
}


fn variable(name: &str, default: u64) -> u64 {
    std::env::var(name).map_or(default, |value| value.parse().unwrap())
}

#[derive(Debug, Clone)]
enum Place {
    Pinned(Id),
    Today(Id),
    Favorites(Id),
    Folder(Id),
}

#[derive(Debug, Clone)]
enum Act {
    Icon(Id),
    Look(Id),
    RuleText(Id),
    Tooltips,
    Warn,
    Factors(String),
    Batch,
    EndSplit,
    RetireUnshared,
    Tab,
    Navigate(String),
    Rename(String),
    Folder(Place, Option<String>),
    Move(String, Place),
    Archive(String),
    Close(String),
    Restore(String),
    Purge(String),
    Space,
    ShowSpace(Id),
    RenameSpace(Id),
    MoveSpace(Id),
    DeleteSpace(Id),
    ClearToday(Id),
    Bind(Option<KeyCombination>),
    ResetBinding,
    Theme(Theme),
    ArchiveAfter(ArchiveAfter),
    AddRule(Destination),
    EditRule(Id, Destination),
    DeleteRule(Id),
    MoveRule(Id),
    DefaultDestination(Destination),
    Select(String),
    Split(String, String),
    AddPane(String),
    TurnSplit(String),
    Separate(String),
    DeleteFolder(String),
    Duplicate(String),
    RenameProfile,
    SpaceInSecondProfile,
    DeleteProfile,
    Receive,
    Checkpoint,
    Sync(Delivery),
    Reopen,
    Wait,
    Settle,
    LosePins,
}

#[derive(Debug, Clone)]
struct Step {
    number: usize,
    mac: usize,
    act: Act,
}

#[derive(Default)]
struct Ledger {
    authors: BTreeMap<(Key, String), BTreeSet<usize>>,
    key_authors: BTreeMap<Key, BTreeSet<usize>>,
    removed: BTreeSet<Key>,
    wanted: BTreeMap<Key, Option<serde_json::Map<String, serde_json::Value>>>,
}

static CHECKED: AtomicU64 = AtomicU64::new(0);
static SHARED_ROWS: AtomicU64 = AtomicU64::new(0);
static SAME_FIELD: AtomicU64 = AtomicU64::new(0);

fn group(kind: &str, field: &str) -> String {
    match (kind, field) {
        ("item", "title") => "title",
        ("item", "kind") => "kind",
        ("item", _) => "place",
        ("routing_rule", "profile" | "destination") => "target",
        (_, f) => f,
    }.to_owned()
}

fn fields(key: &Key, raw: &[u8]) -> serde_json::Map<String, serde_json::Value> {
    let separate = matches!(
        key.kind.as_str(),
        "item" | "space" | "routing_rule" | "settings"
    );
    match serde_json::from_slice(raw).unwrap() {
        serde_json::Value::Object(fields) if separate => fields,
        value => [("value".to_owned(), value)].into_iter().collect(),
    }
}

impl Ledger {
    fn record(&mut self, mac: usize, before: &Projection, after: &Projection) {
        for key in before
            .keys()
            .chain(after.keys().filter(|key| !before.contains_key(key)))
        {
            let (old, new) = (before.get(key), after.get(key));
            if old == new || key.kind == "last_selected" {
                continue;
            }
            self.key_authors.entry(key.clone()).or_default().insert(mac);
            let Some(new) = new else {
                self.removed.insert(key.clone());
                self.wanted.insert(key.clone(), None);
                continue;
            };
            let created = old.is_none();
            if created && self.wanted.contains_key(key) {
                self.removed.insert(key.clone());
            }
            let old = old.map(|old| fields(key, old)).unwrap_or_default();
            let wanted = self.wanted.entry(key.clone()).or_default();
            for (field, value) in fields(key, new) {
                if old.get(&field) == Some(&value) {
                    continue;
                }
                if !created || !matches!(key.kind.as_str(), "item" | "space" | "routing_rule") {
                    self.authors.entry((key.clone(), group(&key.kind, &field))).or_default().insert(mac);
                }
                wanted.get_or_insert_default().insert(field, value);
            }
        }
    }

    fn lost(&self, world: &World) -> Vec<String> {
        let shared = &world.macs[0].shared();
        let retired = |profile: &str| shared.contains_key(&Key::v1("profile_deletion", profile));
        let spaces: Vec<_> = shared
            .iter()
            .filter(|(key, _)| key.kind == "space")
            .map(|(key, raw)| fields(key, raw))
            .collect();
        let usable = |parent: &str, tab: bool| {
            let (mut parent, mut tab) = (parent.to_owned(), tab);
            for _ in 0..shared.len() {
                let key = Key::v1("item", &parent);
                let Some(item) = shared.get(&key) else {
                    return spaces.iter().any(|space| {
                        space["pinned"] == *parent
                            || space["today"] == *parent
                            || space["favorites"] == *parent && tab
                    });
                };
                let item = fields(&key, item);
                tab = false;
                match item["membership"]["parent"].as_str() {
                    Some(next) if item["state"] == "live" => parent = next.to_owned(),
                    _ => return false,
                }
            }
            false
        };
        let mut lost = Vec::new();
        for (key, wanted) in &self.wanted {
            let several = self.key_authors[key].len() > 1;
            if several {
                SHARED_ROWS.fetch_add(1, Ordering::Relaxed);
            }
            if several && self.removed.contains(key) {
                continue;
            }
            let found = shared.get(key).map(|raw| fields(key, raw));
            let (Some(wanted), Some(found)) = (wanted, &found) else {
                let gone_with_profile = |body: &serde_json::Map<_, serde_json::Value>| {
                    key.kind == "profile_name" && retired(&key.id)
                        || matches!(key.kind.as_str(), "space" | "routing_rule")
                            && body
                                .get("profile")
                                .and_then(|profile| profile.as_str())
                                .is_some_and(retired)
                };
                if wanted.is_some() != found.is_some()
                    && !wanted.as_ref().is_some_and(gone_with_profile)
                {
                    lost.push(format!("{key:?}: wanted {wanted:?}, shared {found:?}"));
                }
                continue;
            };
            let owner = found.get("profile").and_then(|profile| profile.as_str());
            let owner_retired = owner.is_some_and(retired);
            let detached = found.get("state").is_some_and(|state| state == "archived")
                && found["membership"]["parent"].is_null();
            let homeless = owner_retired || detached;
            for (field, value) in wanted {
                if self.authors.get(&(key.clone(), group(&key.kind, field))).is_some_and(|a| a.len() > 1) {
                    SAME_FIELD.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                if several {
                    CHECKED.fetch_add(1, Ordering::Relaxed);
                }
                let kept = match field.as_str() {
                    "membership" => {
                        value["parent"] == found[field]["parent"]
                            || homeless
                            || !value["parent"].as_str().is_some_and(|parent| {
                                usable(parent, found["kind"]["type"] == "tab")
                            })
                    }
                    "state" | "source_today" | "archived_at" => found.get(field) == Some(value) || homeless,
                    _ => {
                        found.get(field) == Some(value)
                            || matches!(key.kind.as_str(), "space" | "routing_rule")
                                && owner_retired
                    }
                };
                if !kept {
                    lost.push(format!("{key:?} {field}: wanted {value}, shared {found:?}"));
                }
            }
        }
        lost
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % limit.max(1)
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> Option<T> {
        from.get(self.below(from.len())).cloned()
    }
}

impl World {
    fn id(&self, label: &str) -> Id {
        self.labels.get(label).cloned().unwrap_or_default()
    }

    fn place(&self, mac: usize, place: &Place) -> Id {
        let (space, root) = match place {
            Place::Folder(label) => return self.id(label),
            Place::Pinned(space) => (space, 0),
            Place::Today(space) => (space, 1),
            Place::Favorites(space) => (space, 2),
        };
        let spaces = &self.macs[mac].workspace.spaces;
        let Some(space) = spaces.iter().find(|candidate| candidate.id == *space) else {
            return Id::new();
        };
        [
            space.pinned.clone(),
            space.today.clone(),
            space.favorites.clone().unwrap(),
        ][root]
            .clone()
    }

    fn label_new_items(&mut self, number: usize, mac: usize) {
        let known: BTreeSet<_> = self.labels.values().collect();
        let mut fresh: Vec<_> = self.macs[mac]
            .workspace
            .items
            .values()
            .filter(|item| !matches!(item.kind, ItemKind::Container) && !known.contains(&item.id))
            .map(|item| {
                let shape = match &item.kind {
                    ItemKind::Tab { url, .. } => format!("tab {url}"),
                    ItemKind::Split { .. } => "split".into(),
                    _ => format!("other {:?}", item.title),
                };
                (shape, item.membership.order.clone(), item.id.clone())
            })
            .collect();
        fresh.sort();
        for (_, _, id) in fresh {
            let ordinal = (0..)
                .map(|ordinal| format!("{number}.{ordinal}"))
                .find(|label| !self.labels.contains_key(label))
                .unwrap();
            self.labels.insert(ordinal, id);
        }
    }

    fn perform(&mut self, ledger: &mut Ledger, step: &Step) -> Result<(), Stop> {
        let Step { number, mac, act } = step;
        let (number, mac) = (*number, *mac);
        self.clock += 1_000;
        let result = match act {
            Act::Receive => self.receive(mac),
            Act::Checkpoint => self.receive(mac),
            Act::Sync(delivery) => {
                let result = self.sync_with(mac, *delivery).map(drop);
                if result.is_ok() && *delivery != Delivery::Acknowledged {
                    self.reopen(mac);
                }
                result
            }
            Act::Settle => {
                self.converge()?;
                let lost = ledger.lost(self);
                if !lost.is_empty() {
                    return Err(Stop { stage: "lost", error: lost.join("\n") });
                }
                *ledger = Ledger::default();
                Ok(())
            }
            Act::Wait => {
                self.wait_past_the_activity_interval();
                Ok(())
            }
            Act::Reopen => {
                self.reopen(mac);
                Ok(())
            }
            Act::LosePins => {
                self.reopen_without_pins(mac);
                Ok(())
            }
            Act::EndSplit | Act::RetireUnshared => {
                let before = self.macs[mac].local();
                let count = ararat_core::sync::wire::LOG_LIMIT.div_ceil(2550);
                if matches!(act, Act::EndSplit) {
                    let shared = end_split(self, mac, count);
                    ledger.record(mac, &before, &shared);
                    ledger.record(mac, &shared, &self.macs[mac].local());
                    return Ok(());
                } else {
                    retire_unshared(self, mac, count);
                }
                ledger.record(mac, &before, &self.macs[mac].local());
                Ok(())
            }
            Act::DeleteProfile => {
                let before = self.macs[mac].local();
                let result = self.delete_second_profile(mac);
                ledger.record(mac, &before, &self.macs[mac].local());
                result
            }
            act => {
                let mut next = self.macs[mac].workspace.clone();
                let ops = self.change(&mut next, mac, number, act);
                if let Some(ops) = ops {
                    let before = self.macs[mac].local();
                    self.macs[mac].workspace = next;
                    ledger.record(mac, &before, &self.macs[mac].local());
                    self.macs[mac]
                        .store()
                        .write_confirmed(ops)
                        .map_err(at("write"))
                } else {
                    Ok(())
                }
            }
        };
        for mac in 0..self.macs.len() {
            self.label_new_items(number, mac);
        }
        result
    }

    fn change(
        &self,
        next: &mut Workspace,
        mac: usize,
        number: usize,
        act: &Act,
    ) -> Option<Vec<Op>> {
        let name = format!("n{number}");
        let place = |place: &Place| self.place(mac, place);
        let id = |label: &String| self.id(label);
        match act {
            Act::Batch => {
                let mut ops = Vec::new();
                for i in 0..8 {
                    let url = format!(
                        "https://{name}-{i}.test/{}",
                        "x".repeat(ararat_core::sync::wire::LOG_LIMIT / 8 + 1)
                    );
                    ops.extend(next.create_tab("w", &url).ok()?);
                }
                return Some(ops);
            }
            Act::Icon(space) => next.set_space_icon(space, Some(format!("i{number}"))),
            Act::Look(space) => {
                let mut s = next.spaces.iter().find(|s| s.id == *space)?.clone();
                s.look = Some(serde_json::from_value(serde_json::json!({"colors":[{"red":0.1,"green":0.123456789012345 / (number + 1) as f64,"blue":0.3,"x":0.5,"y":0.5}],"opacity":0.7,"grain":0.0,"glass":false,"appearance":"Auto"})).unwrap());
                let op = Op::Put(ararat_core::model::Record::Space(s));
                next.apply(&op);
                Ok(vec![op])
            }
            Act::RuleText(id) => {
                let mut r = next.routing_rules.get(id)?.rule.clone();
                r.conditions[0].text = format!("{name}.test");
                next.edit_rule(r)
            }
            Act::Tooltips => Ok(next.set_tooltips_shown(!next.settings.tooltips_shown)),
            Act::Warn => Ok(next.set_warn_before_quitting(!next.settings.warn_before_quitting)),
            Act::Factors(split) => {
                let split = id(split);
                let panes = next.split_factors(&split)?;
                next.set_split_factors(&split, panes.into_iter().enumerate().map(|(i, (p, _))| (p, 1.0 / (number + 3 * i + 1) as f64)).collect())
            }
            Act::Tab => next.create_tab("w", &format!("https://{name}.test")),
            Act::Navigate(tab) => next.set_tab_url(&id(tab), &format!("https://{name}.test")),
            Act::Rename(tab) => next.rename_tab(&id(tab), &name),
            Act::Folder(at, wrapped) => {
                let wrapped: Vec<_> = wrapped.iter().map(id).collect();
                next.create_folder(&format!("folder{number}"), &name, &place(at), 0, &wrapped)
            }
            Act::Move(item, to) => {
                next.move_item(&id(item), &place(to), 0, matches!(to, Place::Folder(_)))
            }
            Act::Archive(item) => next.archive_item(&id(item)),
            Act::Close(item) => next.close_item(&id(item)),
            Act::Restore(item) => next.restore_item("w", &id(item)),
            Act::Purge(item) => next.delete_archive_item(&id(item)),
            Act::Space => next.create_space("w", "S", &format!("space{number}")),
            Act::SpaceInSecondProfile => next
                .create_space_in_profile_ops("S", &format!("space{number}"), SECOND)
                .inspect(|ops| {
                    for op in ops {
                        next.apply(op);
                    }
                }),
            Act::ShowSpace(space) => next.show_space("w", space),
            Act::RenameSpace(space) => next.rename_space(space, &name),
            Act::MoveSpace(space) => next.move_space(space, 0),
            Act::DeleteSpace(space) => next.delete_space(space),
            Act::ClearToday(space) => next.clear_today(space).map(|(ops, _)| ops),
            Act::Bind(key) => next.set_key_binding("new_tab", key.clone()),
            Act::ResetBinding => next.reset_key_binding("new_tab"),
            Act::Theme(theme) => Ok(next.set_theme(*theme)),
            Act::ArchiveAfter(after) => Ok(next.set_archive_after(Profile::Default, *after)),
            Act::AddRule(to) => next.add_rule(rule(next, format!("rule{number}"), to)),
            Act::EditRule(rule_id, to) => {
                let mut r = rule(next, rule_id.clone(), to);
                if let Some(old) = next.routing_rules.get(rule_id) { r.conditions = old.rule.conditions.clone(); }
                next.edit_rule(r)
            }
            Act::DeleteRule(rule_id) => next.delete_rule(rule_id),
            Act::MoveRule(rule_id) => next.move_rule(rule_id, 0),
            Act::DefaultDestination(to) => next.set_default_destination(to.clone()),
            Act::Select(tab) => next.select_item("w", &id(tab)),
            Act::Split(dragged, target) => next
                .make_split(&id(dragged), &id(target), SplitSide::Right)
                .map(|(ops, _)| ops),
            Act::AddPane(row) => next
                .add_split_pane(&id(row), SplitSide::Right)
                .map(|(ops, _)| ops),
            Act::TurnSplit(split) => next.convert_split(&id(split)),
            Act::Separate(pane) => next.separate_pane(&id(pane)),
            Act::DeleteFolder(folder) => next.delete_folder(&id(folder)),
            Act::Duplicate(item) => next.duplicate_item(&id(item)).map(|(ops, _)| ops),
            Act::RenameProfile => next
                .rename_profile("Default".into(), &name)
                .map(|op| vec![op]),
            Act::Receive
            | Act::Checkpoint
            | Act::Sync(_)
            | Act::Reopen
            | Act::Wait
            | Act::Settle
            | Act::LosePins
            | Act::EndSplit
            | Act::RetireUnshared
            | Act::DeleteProfile => unreachable!(),
        }
        .ok()
        .filter(|ops| !ops.is_empty())
    }

    fn choose(&self, mac: usize, rng: &mut Rng) -> Act {
        let workspace = &self.macs[mac].workspace;
        let labelled = |wanted: fn(&ItemKind) -> bool| -> Vec<String> {
            self.labels
                .iter()
                .filter(|(_, id)| {
                    workspace
                        .items
                        .get(*id)
                        .is_some_and(|item| wanted(&item.kind))
                })
                .map(|(label, _)| label.clone())
                .collect()
        };
        let items = labelled(|_| true);
        let tabs = labelled(|kind| matches!(kind, ItemKind::Tab { .. }));
        let folders = labelled(|kind| matches!(kind, ItemKind::Folder));
        let splits = labelled(|kind| matches!(kind, ItemKind::Split { .. }));
        let spaces: Vec<_> = workspace.spaces.iter().map(|s| s.id.clone()).collect();
        let mut rules: Vec<_> = workspace.routing_rules.keys().cloned().collect();
        rules.sort();
        let item = rng.pick(&items).unwrap_or_default();
        let tab = rng.pick(&tabs).unwrap_or_default();
        let space = rng.pick(&spaces).unwrap_or_default();
        let place = match (rng.below(4), rng.pick(&folders)) {
            (0, Some(folder)) => Place::Folder(folder),
            (1, _) => Place::Today(space.clone()),
            (2, _) => Place::Favorites(space.clone()),
            _ => Place::Pinned(space.clone()),
        };
        let to = match rng.below(4) {
            0 => Destination::Space(SpaceTarget::MostRecent),
            1 => Destination::LittleWindow(Profile::from_directory(
                rng.pick(&["Default", SECOND]).unwrap(),
            )),
            _ => Destination::Space(SpaceTarget::Space(space.clone())),
        };
        let edited_rule = rng.pick(&rules).unwrap_or_default();
        let focus = variable("FOCUS", 1) == 1 && rng.below(5) < 3;
        if focus {
            return match rng.below(14) {
                0 | 1 => Act::Rename(tab),
                2 | 3 => Act::Navigate(tab),
                4 => Act::Move(item, place),
                5 => Act::RenameSpace(space),
                6 => Act::Icon(space),
                7 => Act::Look(space),
                8 => Act::MoveSpace(space),
                9 => Act::RuleText(edited_rule),
                10 => Act::MoveRule(edited_rule),
                11 => Act::EditRule(edited_rule, to),
                12 => [Act::Tooltips, Act::Warn, Act::Theme(Theme::Dark)][rng.below(3)].clone(),
                _ => Act::Factors(rng.pick(&splits).unwrap_or_default()),
            };
        }
        match rng.below(45) {
            0..=4 => Act::Tab,
            5 => Act::Navigate(tab),
            6 => Act::Rename(tab),
            7 => Act::Folder(place, None),
            8 | 9 => Act::Folder(place, Some(item)),
            10..=13 => Act::Move(item, place),
            14 => Act::Archive(item),
            15 => Act::Close(item),
            16 => Act::Restore(item),
            17 => Act::Purge(item),
            18 | 19 => Act::Space,
            20 => Act::ShowSpace(space),
            21 => Act::RenameSpace(space),
            22 => Act::MoveSpace(space),
            23 | 24 => Act::DeleteSpace(space),
            25 => Act::ClearToday(space),
            26 | 42 => Act::Bind(
                rng.pick(&[
                    None,
                    Some(shortcut("j", true, true)),
                    Some(shortcut("j", true, false)),
                    Some(shortcut("j", false, true)),
                    Some(shortcut("y", true, true)),
                ])
                .unwrap(),
            ),
            27 => match rng.below(3) {
                0 => Act::ResetBinding,
                1 => Act::Theme(rng.pick(&[Theme::Dark, Theme::Light]).unwrap()),
                _ => Act::RenameProfile,
            },
            39 => Act::SpaceInSecondProfile,
            40 if rng.below(2) == 0 => Act::DeleteProfile,
            28 => Act::ArchiveAfter(
                rng.pick(&[ArchiveAfter::Days7, ArchiveAfter::Hours12])
                    .unwrap(),
            ),
            29 => Act::AddRule(to),
            30 | 43 => Act::EditRule(edited_rule, to),
            31 if rng.below(2) == 0 => Act::DeleteRule(edited_rule),
            31 => Act::MoveRule(edited_rule),
            32 | 44 => Act::DefaultDestination(to),
            33 => Act::Select(tab),
            34 | 35 => Act::Split(tab, rng.pick(&tabs).unwrap_or_default()),
            36 if rng.below(2) == 0 => Act::AddPane(item),
            36 => Act::TurnSplit(rng.pick(&splits).unwrap_or_default()),
            37 => Act::Separate(tab),
            38 => Act::DeleteFolder(rng.pick(&folders).unwrap_or_default()),
            _ => Act::Duplicate(item),
        }
    }
}

fn finish(world: &mut World, ledger: &Ledger) -> Result<(), Stop> {
    world.converge()?;
    let lost = ledger.lost(world);
    if lost.is_empty() {
        Ok(())
    } else {
        Err(Stop {
            stage: "lost",
            error: lost.join("\n"),
        })
    }
}

fn replay(count: usize, steps: &[Step]) -> Result<(), Stop> {
    let mut world = World::new(count);
    let mut ledger = Ledger::default();
    for step in steps {
        world.perform(&mut ledger, step)?;
        world.check_every_mac(step)?;
    }
    finish(&mut world, &ledger)?;
    world.use_every_visible_item()
}

fn visible_items(workspace: &Workspace) -> BTreeSet<Id> {
    let mut view = workspace.clone();
    view.repair_tree();
    view.collapse_splits();
    let roots = view.spaces.iter().flat_map(|space| {
        [
            Some(&space.pinned),
            Some(&space.today),
            space.favorites.as_ref(),
        ]
    });
    roots
        .flatten()
        .flat_map(|root| view.outline(root))
        .map(|(_, item)| item.id.clone())
        .collect()
}

impl World {
    fn check_every_mac(&mut self, step: &Step) -> Result<(), Stop> {
        let failed = |error: String| Stop {
            stage: "use",
            error,
        };
        for mac in self.macs.iter().filter(|mac| mac.online) {
            mac.workspace.check_tree().map_err(failed)?;
            if stored_places(mac) != places(&mac.workspace) {
                return Err(failed("the stored places differ from the shown ones".into()));
            }
        }
        match step.act {
            Act::LosePins => {
                self.recovered.remove(&step.mac);
            }
            Act::Settle => self.recovered.extend(0..self.macs.len()),
            Act::Receive | Act::Sync(_) => {
                self.recovered.insert(step.mac);
            }
            _ => {}
        }
        Ok(())
    }

    fn use_item(&mut self, mac: usize, label: &str, id: &str, act: Use) -> Result<(), Stop> {
        let mut next = self.macs[mac].workspace.clone();
        let ops = act(&mut next).map_err(|error| Stop {
            stage: "use",
            error: format!("{label} {id} on Mac {mac}: {}", error.0),
        })?;
        let mac = &mut self.macs[mac];
        mac.store().write_confirmed(ops).map_err(at("write"))?;
        mac.workspace = next;
        Ok(())
    }

    fn use_every_visible_item(&mut self) -> Result<(), Stop> {
        for mac in 0..self.macs.len() {
            if self.macs[mac].workspace.spaces.is_empty() {
                return Ok(());
            }
            let items_before = self.shared_items(mac);
            self.reopen(mac);
            self.use_item(mac, "theme", "", &|next| Ok(next.set_theme(Theme::System)))?;
            self.converge()?;
            if self.shared_items(mac) != items_before {
                return Err(Stop {
                    stage: "use",
                    error: "a restart changed a shared item".into(),
                });
            }
            self.use_item(mac, "new tab", "", &|next| {
                next.create_tab("w", "https://used.test")
            })?;
            let visible = visible_items(&self.macs[mac].workspace);
            let repeated = |id: &&Id| id.starts_with("t0") && !id.ends_with("01");
            for id in visible.iter().filter(|id| !repeated(id)) {
                let workspace = &self.macs[mac].workspace;
                if !visible_items(workspace).contains(id) {
                    continue;
                }
                let tab = matches!(workspace.items[id].kind, ItemKind::Tab { .. });
                let folder = matches!(workspace.items[id].kind, ItemKind::Folder);
                let space = workspace.space_of(id).unwrap();
                let (pinned, favorites) = (space.pinned.clone(), space.favorites.clone());
                let row = workspace.outermost_split(id).unwrap_or_else(|| id.clone());
                let favorite_split =
                    row != *id && workspace.items[&row].membership.parent == favorites;
                if tab {
                    self.use_item(mac, "select", id, &|next| next.select_item("w", id))?;
                    self.use_item(mac, "rename", id, &|next| next.rename_tab(id, "Used"))?;
                }
                if tab && !favorite_split {
                    self.use_item(mac, "archive", id, &|next| next.archive_item(id))?;
                    self.use_item(mac, "restore", id, &|next| next.restore_item("w", id))?;
                }
                let row = self.macs[mac]
                    .workspace
                    .outermost_split(id)
                    .unwrap_or_else(|| id.clone());
                if tab || folder {
                    self.use_item(mac, "move", &row, &|next| {
                        next.move_item(&row, &pinned, 0, false)
                    })?;
                }
                if !visible_items(&self.macs[mac].workspace).contains(id) {
                    return Err(Stop {
                        stage: "use",
                        error: format!("{id} disappeared on Mac {mac}"),
                    });
                }
                let ItemKind::Tab { url, .. } = &self.macs[mac].workspace.items[id].kind else {
                    continue;
                };
                if url.len() > ararat_core::sync::wire::LOG_LIMIT / 8 {
                    self.converge()?;
                }
            }
            let used = visible_items(&self.macs[mac].workspace);
            self.converge()?;
            for (other, seen_on) in self.macs.iter().enumerate() {
                if visible_items(&seen_on.workspace) != used {
                    return Err(Stop {
                        stage: "use",
                        error: format!("Mac {other} differs after use on Mac {mac}"),
                    });
                }
            }
        }
        Ok(())
    }

    fn shared_items(&self, mac: usize) -> records::Projection {
        let mut shared = self.macs[mac].shared();
        shared.retain(|key, _| key.kind == "item");
        shared
    }
}

type Use<'a> = &'a dyn Fn(&mut Workspace) -> Result<Vec<Op>, ararat_core::edit::EditError>;

#[derive(Clone, Copy)]
struct Search {
    macs: usize,
    length: usize,
    outages: bool,
    minimize: bool,
    use_every: u64,
}

fn explore(search: Search, seed: u64) -> Result<(), (Stop, Vec<Step>, PathBuf)> {
    let checkpoints = variable("CHECKPOINTS", 0) == 1;
    let mut world = World::new(search.macs);
    let mut ledger = Ledger::default();
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut steps = Vec::new();
    let mut result = Ok(());
    for number in 0..search.length {
        let mac = rng.below(search.macs);
        let act = match rng.below(if search.outages { 23 } else { 20 }) {
            _ if number == 0 && seed.is_multiple_of(40) => Act::Batch,
            _ if number == 0 && seed % 40 == 10 => Act::EndSplit,
            _ if number == 0 && seed % 40 == 20 => Act::RetireUnshared,
            0 | 1 => Act::Receive,
            2..=4 => Act::Sync(Delivery::Acknowledged),
            5 => Act::Sync(Delivery::LostReceipt),
            6 => Act::Sync(Delivery::LostRequest),
            7 => Act::Reopen,
            8 => Act::Wait,
            9 => Act::Settle,
            20.. => Act::LosePins,
            _ => world.choose(mac, &mut rng),
        };
        if checkpoints && number % 10 == 9 {
            steps.push(Step { number, mac, act: Act::Checkpoint });
            result = world.perform(&mut ledger, steps.last().unwrap());
            if result.is_err() {
                break;
            }
        }
        steps.push(Step { number, mac, act });
        let step = steps.last().unwrap();
        result = world
            .perform(&mut ledger, step)
            .and_then(|()| world.check_every_mac(step));
        if result.is_err() {
            break;
        }
    }
    result
        .and_then(|()| finish(&mut world, &ledger))
        .and_then(|()| {
            if seed % search.use_every == 0 {
                world.use_every_visible_item()
            } else {
                Ok(())
            }
        })
        .map_err(|stop| {
            let name = temporary(&format!("stop-{}-{seed}", search.macs));
            let directory = std::env::var_os("KEEP")
                .map_or_else(
                    || name.clone(),
                    |keep| PathBuf::from(keep).join(name.file_name().unwrap()),
                )
                .with_extension("");
            let _ = std::fs::create_dir_all(&directory);
            std::fs::write(directory.join("steps"), format!("{steps:#?}")).unwrap();
            (stop, steps, directory)
        })
}

fn shrink(count: usize, mut steps: Vec<Step>, stop: &Stop) -> Vec<Step> {
    let mut size = steps.len().div_ceil(2);
    loop {
        let before = steps.len();
        let mut start = 0;
        while start < steps.len() {
            let mut shorter = steps.clone();
            shorter.drain(start..(start + size).min(steps.len()));
            if replay(count, &shorter).is_err_and(|found| found.stage == stop.stage) {
                steps = shorter;
            } else {
                start += size;
            }
        }
        if size > 1 {
            size = size.div_ceil(2);
        } else if steps.len() == before {
            return steps;
        }
    }
}

fn failures(search: Search, seeds: std::ops::Range<u64>) -> Vec<String> {
    let next = AtomicU64::new(seeds.start);
    let found = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::SeqCst);
                    if seed >= seeds.end {
                        break;
                    }
                    if let Err((stop, steps, saved)) = explore(search, seed) {
                        let mut report = format!(
                            "seed {seed}: {} / {}\n    saved in {}",
                            stop.stops(),
                            stop.error,
                            saved.display()
                        );
                        if search.minimize {
                            for step in shrink(search.macs, steps, &stop) {
                                report += &format!(
                                    "\n    {:>3} mac {} {:?}",
                                    step.number, step.mac, step.act
                                );
                            }
                        }
                        found.lock().unwrap().insert(seed, report);
                    }
                }
            });
        }
    });
    found.into_inner().unwrap().into_values().collect()
}

#[test]
fn deleting_a_profile_without_pins_clears_the_route_to_its_space() {
    let mut world = World::new(2);
    world.macs[0].edit(create_work_space);
    let target = Destination::Space(SpaceTarget::Space("work".into()));
    world.macs[0].edit(|w| w.set_default_destination(target).unwrap());
    world.converge().unwrap();
    world.reopen_without_pins(0);
    world.delete_second_profile(0).unwrap();
    world.reopen(0);
    world.converge().unwrap();
    for mac in &world.macs {
        assert!(!mac.shared().contains_key(&Key::v1("routing_default", "workspace")));
        assert_eq!(mac.workspace.routing_default, Destination::default());
    }
}

#[test]
fn a_long_title_does_not_block_other_edits_and_shortening_sends_it() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| w.rename_tab(&tab, &"x".repeat(1_049_000)).unwrap());
    world.macs[0].edit(|w| w.set_theme(Theme::Dark));
    world.settle().unwrap();
    assert_eq!(world.macs[1].workspace.settings.theme, Theme::Dark);
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!((status.pending.sealed, status.pending.edits), (0, 1));
    assert_eq!(world.macs[0].workspace.items[&tab].title.as_deref().map(str::len), Some(1_049_000));
    assert_eq!(world.macs[1].workspace.items[&tab].title, None);
    world.reopen(0);
    world.macs[0].edit(|w| w.rename_tab(&tab, "short").unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&tab];
        assert_eq!(item.title.as_deref(), Some("short"));
        assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://shared.test"));
    }
    let pending = world.macs[0].store().replica_pending().unwrap();
    assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
}

#[test]
fn shortening_a_new_folder_releases_its_children_without_another_edit() {
    let mut world = World::new(2);
    world.macs[0].edit(|w| {
        let mut ops = w
            .create_folder("big", &"x".repeat(1_049_000), "home:pinned", 0, &[])
            .unwrap();
        for id in ["child", "second", "third", "fourth"] {
            ops.extend(w.create_folder(id, id, "big", 0, &[]).unwrap());
        }
        ops.extend(w.set_theme(Theme::Dark));
        ops
    });
    world.settle().unwrap();
    assert_eq!(world.macs[1].workspace.settings.theme, Theme::Dark);
    assert!(!world.macs[1].workspace.items.contains_key("big"));
    assert!(!world.macs[1].workspace.items.contains_key("child"));
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert!(status.pending.edits > 0);
    assert_eq!(status.pending.sealed, 0);
    for id in ["big", "child", "second", "third", "fourth"] {
        assert!(world.macs[0].workspace.items.contains_key(id));
    }
    world.macs[0].edit(|w| w.rename_folder("big", "Small").unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        let folder = &mac.workspace.items["big"];
        assert_eq!(folder.title.as_deref(), Some("Small"));
        assert_eq!(folder.membership.parent.as_deref(), Some("home:pinned"));
        for id in ["child", "second", "third", "fourth"] {
            let item = &mac.workspace.items[id];
            assert_eq!(item.membership.parent.as_deref(), Some("big"));
            assert_eq!(item.title.as_deref(), Some(id));
            assert!(matches!(item.kind, ItemKind::Folder));
        }
        assert_eq!(mac.workspace.settings.theme, Theme::Dark);
    }
    let pending = world.macs[0].store().replica_pending().unwrap();
    assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
}

#[test]
fn shortening_an_address_releases_the_tab_and_its_activity() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab(&format!("https://big.test/{}", "x".repeat(1_049_000)));
    let other = world.macs[0].open_tab("https://small.test");
    world.settle().unwrap();
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert!(status.pending.edits > 0);
    assert_eq!(status.pending.sealed, 0);
    assert!(world.macs[1].workspace.items.contains_key(&other));
    assert!(!world.macs[1].workspace.items.contains_key(&tab));
    assert!(world.macs[0].workspace.last_selected.contains_key(&tab));
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&tab];
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://short.test"));
        assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        assert!(mac.workspace.last_selected.contains_key(&tab));
        assert!(matches!(&mac.workspace.items[&other].kind, ItemKind::Tab { url, .. } if url == "https://small.test"));
    }
    let pending = world.macs[0].store().replica_pending().unwrap();
    assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
}

#[test]
fn a_split_whose_panes_fit_only_apart_is_held_whole_until_it_fits() {
    let mut world = World::new(2);
    let address = |name: &str| format!("https://{name}.test/{}", "x".repeat(550_000));
    let commits = world.relay.commits.borrow().len();
    let (mut left, mut right, mut split) = (Id::new(), Id::new(), Id::new());
    world.macs[0].edit(|w| {
        let mut ops = w.create_tab("w", &address("left")).unwrap();
        left = w.selected("w").unwrap().to_owned();
        ops.extend(w.create_tab("w", &address("right")).unwrap());
        right = w.selected("w").unwrap().to_owned();
        let (made, change) = w.make_split(&left, &right, SplitSide::Right).unwrap();
        split = change.split;
        ops.extend(made);
        ops
    });
    world.settle().unwrap();
    world.reopen(0);
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!((status.pending.sealed, status.pending.edits), (0, 1));
    assert_eq!(world.relay.commits.borrow().len(), commits);
    for id in [&left, &right, &split] {
        assert!(world.macs[0].workspace.items.contains_key(id));
        assert!(!world.macs[1].workspace.items.contains_key(id));
    }
    world.macs[0].edit(|w| w.set_tab_url(&left, "https://short.test").unwrap());
    world.converge().unwrap();
    for pane in [&left, &right] {
        assert_eq!(world.macs[1].workspace.items[pane].membership.parent.as_ref(), Some(&split));
    }
}

#[test]
fn retrying_a_held_address_does_not_advance_the_writer() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab(&format!("https://big.test/{}", "a".repeat(1_049_000)));
    world.macs[0].reload();
    assert!(!world.upload(0, Delivery::Acknowledged).unwrap());
    let before = world.macs[0].local();
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!(status.pending.sealed, 0);
    let pending = status.pending.edits;
    assert!(!world.upload(0, Delivery::Acknowledged).unwrap());
    assert_eq!(world.macs[0].local(), before);
    let status = world.macs[0].store().with_replica(|r| r.send_status()).unwrap();
    assert_eq!(status.limit, Some(Limit::Oversized));
    assert_eq!((status.pending.sealed, status.pending.edits), (0, pending));
    assert!(!world.macs[1].workspace.items.contains_key(&tab));
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    assert!(world.upload(0, Delivery::Acknowledged).unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&tab];
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://short.test"));
        assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        assert!(mac.workspace.last_selected.contains_key(&tab));
    }
    let pending = world.macs[0].store().replica_pending().unwrap();
    assert_eq!((pending.sealed, pending.edits, pending.items), (0, 0, 0));
}
