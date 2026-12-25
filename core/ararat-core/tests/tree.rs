use ararat_core::import::arc_sidebar;
use ararat_core::model::{Hlc, Item, ItemKind, Lifecycle, Membership, Op, Orientation, ProfileId, Record, SplitSide, Workspace};

const FIXTURE: &str = include_str!("fixtures/arc-sidebar-synthetic.json");

fn imported() -> Workspace {
    arc_sidebar(FIXTURE, None, None, None, None, None).unwrap().0
}

fn hlc(millis: u64) -> Hlc {
    Hlc { millis, ..Hlc::default() }
}

fn mv(ws: &mut Workspace, id: &str, parent: Option<&str>, millis: u64) {
    let m = &mut ws.items.get_mut(id).unwrap().membership;
    m.previous_parent = std::mem::replace(&mut m.parent, parent.map(str::to_string));
    m.hlc = hlc(millis);
}

fn parent(ws: &Workspace, id: &str) -> Option<String> {
    ws.items[id].membership.parent.clone()
}

// Every repair test ends here: the tree is valid, a second repair has nothing to do, and the
// returned ops alone turn the broken state into the repaired one.
fn repair_and_check(ws: &mut Workspace) {
    let before = ws.clone();
    let ops = ws.repair_tree();
    ws.check_tree().unwrap();
    assert!(ws.clone().repair_tree().is_empty());
    let mut replayed = before;
    for op in &ops {
        replayed.apply(op);
    }
    assert_eq!(&replayed, ws);
}

#[test]
fn the_imported_tree_is_valid() {
    imported().check_tree().unwrap();
    assert!(imported().repair_tree().is_empty());
}

#[test]
fn concurrent_moves_into_each_other_keep_the_later_move() {
    let mut ws = imported();
    mv(&mut ws, "split-1", Some("folder-docs"), 2);
    mv(&mut ws, "folder-docs", Some("split-1"), 1);
    assert!(ws.check_tree().is_err());

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("folder-docs"));
    assert_eq!(parent(&ws, "folder-docs").as_deref(), Some("pin-work"));
}

#[test]
fn a_three_item_cycle_reverts_the_oldest_move_and_checks_the_remaining_edges() {
    let mut ws = imported();
    mv(&mut ws, "folder-docs", Some("split-1"), 1);
    mv(&mut ws, "split-1", Some("tab-mail"), 3);
    mv(&mut ws, "tab-mail", Some("folder-docs"), 2);

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "folder-docs").as_deref(), Some("pin-work"));
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("today-work"));
    assert_eq!(parent(&ws, "tab-mail").as_deref(), Some("folder-docs"));
}

#[test]
fn a_cycle_with_nowhere_to_go_back_to_ends_in_today() {
    let mut ws = imported();
    for id in ["folder-docs", "split-1"] {
        ws.items.get_mut(id).unwrap().membership.previous_parent = None;
    }
    ws.items.get_mut("folder-docs").unwrap().membership.parent = Some("split-1".into());
    ws.items.get_mut("split-1").unwrap().membership.parent = Some("folder-docs".into());
    ws.items.get_mut("split-1").unwrap().membership.hlc = hlc(1);
    ws.items.get_mut("folder-docs").unwrap().membership.hlc = hlc(2);

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "folder-docs").as_deref(), Some("today-work"));
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("today-work"));
}

#[test]
fn orphans_go_to_the_today_of_the_space_they_came_from() {
    let mut ws = imported();
    ws.items.remove("folder-docs");
    let spec = &mut ws.items.get_mut("tab-spec").unwrap().membership;
    spec.previous_parent = Some("pin-home".into());

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "tab-spec").as_deref(), Some("today-home"));
}

#[test]
fn a_cut_off_subtree_moves_as_a_whole() {
    let mut ws = imported();
    mv(&mut ws, "split-1", Some("gone"), 1);

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("today-work"));
    assert_eq!(parent(&ws, "tab-a").as_deref(), Some("split-1"));
}

#[test]
fn a_container_given_a_parent_becomes_a_root_again() {
    let mut ws = imported();
    mv(&mut ws, "today-home", Some("folder-docs"), 1);

    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "today-home"), None);
}

// Deterministic pseudo-random parents, timestamps and move origins over a bigger tree.
#[test]
fn random_damage_always_repairs_to_a_valid_tree() {
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut base = imported();
    for i in 0..40 {
        let id = format!("t{i}");
        let tab = Item {
            profile_id: None,
            id: id.clone(),
            membership: Membership {
                parent: Some("today-work".into()),
                order: "V".into(),
                hlc: Hlc::default(),
                previous_parent: None,
            },
            title: None,
            lifecycle: ararat_core::model::Lifecycle::Open, lifecycle_changed_at: 0, archive: None,
            kind: if i % 4 == 0 { ItemKind::Folder } else { ItemKind::Tab { url: id.clone(), saved_title: None } },
        };
        base.apply(&Op::Put(Record::Item(tab)));
    }
    let mut ids: Vec<String> = base.items.keys().cloned().collect();
    ids.sort();
    let mut targets: Vec<Option<String>> = ids.iter().cloned().map(Some).collect();
    targets.extend([None, Some("missing".into())]);

    let mut broken = 0;
    for _ in 0..300 {
        let mut ws = base.clone();
        for _ in 0..next(12) + 1 {
            let id = &ids[next(ids.len())];
            let m = &mut ws.items.get_mut(id).unwrap().membership;
            m.parent = targets[next(targets.len())].clone();
            m.previous_parent = targets[next(targets.len())].clone();
            m.hlc = hlc(next(5) as u64);
        }
        broken += ws.check_tree().is_err() as usize;
        repair_and_check(&mut ws);
    }
    assert!(broken > 150, "only {broken} of 300 damaged trees were invalid");
}

#[test]
fn an_invalid_cycle_origin_cannot_move_an_item_to_another_profile() {
    let mut ws = imported();
    ws.register_profile_bindings(vec!["Default".into(), "Profile 1".into()], false).unwrap();
    let owner = ws.logical_profile_id("Default").unwrap();
    for id in ["folder-docs", "split-1", "tab-spec", "tab-a", "tab-b"] {
        ws.items.get_mut(id).unwrap().profile_id = Some(owner);
    }
    mv(&mut ws, "split-1", Some("folder-docs"), 2);
    ws.items.get_mut("folder-docs").unwrap().membership.parent = Some("pin-home".into());
    mv(&mut ws, "folder-docs", Some("split-1"), 1);
    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "folder-docs").as_deref(), Some("today-work"));
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("folder-docs"));

    ws.spaces.retain(|space| space.id != "space-work");
    repair_and_check(&mut ws);
    assert_eq!(parent(&ws, "folder-docs"), None);
    assert_eq!(parent(&ws, "split-1").as_deref(), Some("folder-docs"));
    assert!(ws.is_archived("tab-a"));
    assert_eq!(ws.items["tab-a"].profile_id, Some(owner));
}

#[test]
fn an_item_below_a_moved_one_is_repaired_too() {
    let mut ws = imported();
    let (first, second) = (ProfileId([1; 16]), ProfileId([2; 16]));
    let today = ws.spaces[0].today.clone();
    let directory = ws.spaces[0].profile.directory().to_owned();
    ws.profile_bindings.insert(directory, first);
    let folder = |id: &str, owner, parent: &str| Item {
        id: id.into(), profile_id: Some(owner), kind: ItemKind::Folder, title: None,
        membership: Membership { parent: Some(parent.into()), previous_parent: None, order: "V".into(), hlc: hlc(1) },
        lifecycle: Lifecycle::Unloaded, lifecycle_changed_at: 0, archive: None,
    };
    let split = ItemKind::Split { orientation: Orientation::Horizontal, width_factors: Vec::new() };
    for item in [
        folder("outer", first, "pin-work"),
        Item { kind: split, ..folder("split", second, "outer") },
        Item { profile_id: Some(first), ..folder("below", first, "split") },
        folder("inside", first, "below"),
    ] {
        ws.apply(&Op::Put(Record::Item(item)));
    }

    repair_and_check(&mut ws);
    assert!(ws.is_archived("split"));
    assert_eq!(parent(&ws, "below"), Some(today));
    assert_eq!(parent(&ws, "inside").as_deref(), Some("below"));
}

fn home_workspace() -> Workspace {
    let mut ws = Workspace::default();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
    ws
}

fn tab_in_home(ws: &mut Workspace, url: &str) -> String {
    ws.create_tab("w", url).unwrap();
    ws.selected("w").unwrap().to_owned()
}

fn visible_without(ws: &Workspace, root: &str, hidden: &[&str]) -> Vec<String> {
    ws.outline(root).into_iter()
        .map(|(_, item)| item.id.clone())
        .filter(|id| !hidden.contains(&id.as_str()))
        .collect()
}

#[test]
fn collapse_splits_reparents_an_archived_pane_to_the_split_source_today() {
    let mut ws = home_workspace();
    let one = tab_in_home(&mut ws, "https://one.test/");
    let two = tab_in_home(&mut ws, "https://two.test/");
    let split = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
    ws.move_item(&split, "folder", 0, false).unwrap();
    ws.archive_item(&one).unwrap();
    let archived_at = ws.items[&one].lifecycle_changed_at;
    let order = ws.items[&one].membership.order.clone();
    let before_archive: Vec<_> = ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect();
    let before = visible_without(&ws, "home:pinned", &[&split]);
    let mut restored = ws.clone();
    restored.restore_item("w", &one).unwrap();
    assert_eq!(parent(&restored, &one).as_deref(), Some(split.as_str()));
    ws.collapse_splits();
    ws.check_tree().unwrap();
    assert!(!ws.items.contains_key(&split));
    assert_eq!(parent(&ws, &two).as_deref(), Some("folder"));
    assert_eq!(parent(&ws, &one).as_deref(), Some("home:today"));
    assert_eq!(ws.items[&one].membership.previous_parent.as_deref(), Some(split.as_str()));
    assert_eq!(ws.items[&one].membership.order, order);
    assert_eq!(ws.items[&one].lifecycle_changed_at, archived_at);
    assert_eq!(visible_without(&ws, "home:pinned", &[&split]), before);
    assert_eq!(ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect::<Vec<_>>(), before_archive);
    assert!(ws.clone().repair_tree().is_empty());
    let mut restored = ws.clone();
    restored.restore_item("w", &one).unwrap();
    assert_eq!(parent(&restored, &one).as_deref(), Some("home:today"));
}

#[test]
fn collapse_splits_reparents_both_archived_panes_when_no_pane_is_open() {
    let mut ws = home_workspace();
    let one = tab_in_home(&mut ws, "https://one.test/");
    let two = tab_in_home(&mut ws, "https://two.test/");
    let split = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
    ws.move_item(&split, "folder", 0, false).unwrap();
    ws.archive_item(&one).unwrap();
    ws.archive_item(&two).unwrap();
    let orders: Vec<_> = [&one, &two].iter().map(|id| ws.items[*id].membership.order.clone()).collect();
    let before_archive: Vec<_> = ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect();
    let before = visible_without(&ws, "home:pinned", &[&split]);
    ws.collapse_splits();
    ws.check_tree().unwrap();
    assert!(!ws.items.contains_key(&split));
    for (id, order) in [&one, &two].into_iter().zip(orders) {
        assert_eq!(parent(&ws, id).as_deref(), Some("home:today"));
        assert_eq!(ws.items[id].membership.previous_parent.as_deref(), Some(split.as_str()));
        assert_eq!(ws.items[id].membership.order, order);
        assert!(ws.is_archived(id));
    }
    assert_eq!(visible_without(&ws, "home:pinned", &[&split]), before);
    assert_eq!(ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect::<Vec<_>>(), before_archive);
    assert!(ws.clone().repair_tree().is_empty());
}

#[test]
fn collapse_splits_leaves_an_archived_split_whole() {
    let mut ws = home_workspace();
    let one = tab_in_home(&mut ws, "https://one.test/");
    let two = tab_in_home(&mut ws, "https://two.test/");
    let split = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
    ws.move_item(&split, "folder", 0, false).unwrap();
    ws.archive_item(&split).unwrap();
    let before = ws.clone();
    let visible = visible_without(&ws, "home:pinned", &[]);
    ws.collapse_splits();
    ws.check_tree().unwrap();
    assert_eq!(ws, before);
    assert_eq!(visible_without(&ws, "home:pinned", &[]), visible);
    assert!(ws.is_archived(&split));
}

#[test]
fn collapse_splits_keeps_the_visible_order_when_only_one_of_three_panes_is_open() {
    let mut ws = home_workspace();
    let one = tab_in_home(&mut ws, "https://one.test/");
    let two = tab_in_home(&mut ws, "https://two.test/");
    let split = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
    let three = ws.add_split_pane(&one, SplitSide::Right).unwrap().1.pane;
    ws.move_item(&split, "folder", 0, false).unwrap();
    ws.archive_item(&two).unwrap();
    ws.archive_item(&three).unwrap();
    let orders: Vec<_> = [&two, &three].iter().map(|id| ws.items[*id].membership.order.clone()).collect();
    let before_archive: Vec<_> = ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect();
    let before = visible_without(&ws, "home:pinned", &[&split]);
    assert_eq!(ws.split_factors(&split).unwrap().len(), 1);
    ws.collapse_splits();
    ws.check_tree().unwrap();
    assert!(!ws.items.contains_key(&split));
    assert_eq!(parent(&ws, &one).as_deref(), Some("folder"));
    for (id, order) in [&two, &three].into_iter().zip(orders) {
        assert_eq!(parent(&ws, id).as_deref(), Some("home:today"));
        assert_eq!(ws.items[id].membership.previous_parent.as_deref(), Some(split.as_str()));
        assert_eq!(ws.items[id].membership.order, order);
    }
    assert_eq!(visible_without(&ws, "home:pinned", &[&split]), before);
    assert_eq!(ws.archive().iter().map(|item| (item.id.clone(), item.lifecycle_changed_at)).collect::<Vec<_>>(), before_archive);
    assert!(ws.clone().repair_tree().is_empty());
}

#[test]
fn collapse_splits_reparents_archived_panes_through_nested_splits() {
    let mut ws = home_workspace();
    let one = tab_in_home(&mut ws, "https://one.test/");
    let two = tab_in_home(&mut ws, "https://two.test/");
    let three = tab_in_home(&mut ws, "https://three.test/");
    let four = tab_in_home(&mut ws, "https://four.test/");
    let outer = ws.make_split(&two, &one, SplitSide::Right).unwrap().1.split;
    ws.move_item(&outer, "folder", 0, false).unwrap();
    ws.items.remove(&two);
    let mut inner = ws.items[&outer].clone();
    inner.id = "inner".into();
    inner.membership.parent = Some(outer.clone());
    inner.membership.order = ws.items[&one].membership.order.clone();
    if let ItemKind::Split { width_factors, .. } = &mut inner.kind { *width_factors = Vec::new(); }
    ws.items.insert("inner".into(), inner);
    ws.items.get_mut(&one).unwrap().membership.parent = Some("inner".into());
    ws.items.get_mut(&three).unwrap().membership.parent = Some("inner".into());
    ws.items.get_mut(&four).unwrap().membership.parent = Some(outer.clone());
    ws.archive_item(&three).unwrap();
    ws.archive_item(&four).unwrap();
    let three_order = ws.items[&three].membership.order.clone();
    let four_order = ws.items[&four].membership.order.clone();
    let before = visible_without(&ws, "home:pinned", &[&outer, "inner"]);
    ws.collapse_splits();
    ws.check_tree().unwrap();
    assert!(!ws.items.contains_key(&outer) && !ws.items.contains_key("inner"));
    assert_eq!(parent(&ws, &one).as_deref(), Some("folder"));
    assert_eq!(parent(&ws, &three).as_deref(), Some("home:today"));
    assert_eq!(ws.items[&three].membership.previous_parent.as_deref(), Some("inner"));
    assert_eq!(ws.items[&three].membership.order, three_order);
    assert_eq!(parent(&ws, &four).as_deref(), Some("home:today"));
    assert_eq!(ws.items[&four].membership.previous_parent.as_deref(), Some(outer.as_str()));
    assert_eq!(ws.items[&four].membership.order, four_order);
    assert_eq!(visible_without(&ws, "home:pinned", &[&outer, "inner"]), before);
    assert!(ws.clone().repair_tree().is_empty());
}
