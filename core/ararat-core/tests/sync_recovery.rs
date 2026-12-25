mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;
use ararat_core::{model::*, routing::*, sync::wire::*};
use sync_world::flat::*;

fn rule(id: &str, destination: Destination) -> Rule {
    Rule {
        id: id.into(),
        conditions: vec![UrlCondition {
            style: MatchStyle::Contains,
            text: "x.test".into(),
        }],
        destination,
        profile: Profile::Default,
    }
}

fn second_profile(mac: &mut Mac) -> Profile {
    let ops = mac
        .ws
        .register_profile_bindings(vec!["Profile 1".into()], false)
        .unwrap();
    mac.write(ops);
    Profile::from_directory("Profile 1")
}

fn bind(mac: &mut Mac, author: &Mac) {
    let ops = vec![Op::Put(Record::ProfileBinding {
        directory: "Profile 7".into(),
        profile_id: author.ws.logical_profile_id("Profile 1").unwrap(),
    })];
    mac.write(ops);
}

fn quiet(world: &World, mac: &mut Mac) -> Vec<String> {
    mac.reopen(true);
    let before = mac.pending().unwrap();
    world.install(mac).unwrap();
    let after = mac.pending().unwrap();
    if after.queued > before.queued {
        vec![format!("{before:?} -> {after:?}")]
    } else {
        vec![]
    }
}

fn home(world: &mut World, macs: &mut Vec<Mac>) -> String {
    let mut ops = macs[0].ws.create_space("w", "Home", "home").unwrap();
    ops.extend(macs[0].ws.create_tab("w", "https://one.test").unwrap());
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    ops.extend(macs[0].ws.create_tab("w", "https://two.test").unwrap());
    macs[0].write(ops);
    world.settle(macs).unwrap();
    tab
}

fn profile_deleted(pinned: bool) -> (Vec<String>, Vec<String>) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let p = second_profile(&mut macs[0]);
    let mut r = rule("cross", Destination::LittleWindow(p.clone()));
    let mut ops = macs[0].ws.add_rule(r.clone()).unwrap();
    r.id = "own".into();
    r.profile = p.clone();
    r.destination = Destination::Space(SpaceTarget::MostRecent);
    ops.extend(macs[0].ws.add_rule(r).unwrap());
    ops.extend(macs[0].ws.set_archive_after(p.clone(), ArchiveAfter::Days7));
    macs[0].write(ops);
    let (one, two) = macs.split_at_mut(1);
    bind(&mut two[0], &one[0]);
    world.settle(&mut macs).unwrap();
    macs[0].reopen(pinned);
    use ararat_core::storage::ProfileDeletionStep::*;
    macs[0]
        .store()
        .delete_profile(
            "Profile 1".into(),
            Begin {
                fallback: "Default".into(),
                rule_count: 2,
            },
        )
        .unwrap();
    macs[0]
        .store()
        .delete_profile("Profile 1".into(), Finish)
        .unwrap();
    macs[0].reopen(true);
    world.settle(&mut macs).unwrap();
    let keys = |m: &Mac| {
        m.winners()
            .into_iter()
            .filter(|(_, e)| e.operation.body.is_some())
            .map(|(k, _)| format!("{}/{}", k.kind, if k.id.len() == 32 { "P" } else { &k.id }))
            .collect::<Vec<_>>()
    };
    let shared = keys(&macs[1]);
    let found: Vec<_> = (0..2).flat_map(|i| quiet(&world, &mut macs[i])).collect();
    (shared, found)
}

fn item_body(m: &Mac, id: &str) -> serde_json::Value {
    let state = m;
    serde_json::from_slice(
        state.winners()[&Key::v1("item", id)]
            .operation
            .body
            .as_ref()
            .unwrap(),
    )
    .unwrap()
}

fn work_space(m: &mut Mac) {
    let mut ops =
        m.ws.create_space_in_profile_ops("Work", "work", "Profile 1")
            .unwrap();
    for op in &ops {
        m.ws.apply(op);
    }
    ops.extend(m.ws.show_space("w", "work").unwrap());
    m.write(ops);
}

fn remove_profile(m: &mut Mac) {
    use ararat_core::storage::ProfileDeletionStep::*;
    let ops = m.ws.delete_space("work").unwrap();
    m.write(ops);
    m.store()
        .delete_profile(
            "Profile 1".into(),
            Begin {
                fallback: "Default".into(),
                rule_count: 0,
            },
        )
        .unwrap();
    m.store()
        .delete_profile("Profile 1".into(), Finish)
        .unwrap();
}

fn make_pair(m: &mut Mac, side: SplitSide) -> (String, String, String) {
    let mut ops = m.ws.create_tab("w", "https://left.test").unwrap();
    let left = m.ws.selected("w").unwrap().to_owned();
    ops.extend(m.ws.create_tab("w", "https://right.test").unwrap());
    let right = m.ws.selected("w").unwrap().to_owned();
    let (split, change) = m.ws.make_split(&right, &left, side).unwrap();
    ops.extend(split);
    m.write(ops);
    (left, right, change.split)
}

fn shared_work_tab(world: &mut World, macs: &mut Vec<Mac>) -> String {
    home(world, macs);
    second_profile(&mut macs[0]);
    work_space(&mut macs[0]);
    let ops = macs[0].ws.create_tab("w", "https://work.test").unwrap();
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    let (a, b) = macs.split_at_mut(1);
    bind(&mut b[0], &a[0]);
    world.settle(macs).unwrap();
    tab
}

fn disconnected_split(m: &mut Mac, delete_space: bool) -> (String, String, String) {
    m.reopen(false);
    if delete_space {
        let ops = m.ws.create_space("w", "Trip", "trip").unwrap();
        m.write(ops);
    }
    let pair = make_pair(m, SplitSide::Right);
    let ops = if delete_space {
        m.ws.delete_space("trip").unwrap()
    } else {
        let pinned = m.ws.spaces[0].pinned.clone();
        let mut ops =
            m.ws.create_folder("f", "Folder", &pinned, 0, std::slice::from_ref(&pair.2))
                .unwrap();
        ops.extend(m.ws.archive_item(&pair.2).unwrap());
        ops.extend(m.ws.delete_folder("f").unwrap());
        ops
    };
    m.write(ops);
    m.reopen(true);
    pair
}

fn trip() -> Destination {
    Destination::Space(SpaceTarget::Space("trip".into()))
}

fn archive_content(m: &mut Mac, split: bool) -> String {
    if split {
        return make_pair(m, SplitSide::Right).0;
    }
    let pinned =
        m.ws.spaces
            .iter()
            .find(|s| s.id == "work")
            .unwrap()
            .pinned
            .clone();
    let mut ops = m.ws.create_tab("w", "https://folder.test").unwrap();
    let tab = m.ws.selected("w").unwrap().to_owned();
    ops.extend(
        m.ws.create_folder("folder", "Folder", &pinned, 0, std::slice::from_ref(&tab))
            .unwrap(),
    );
    m.write(ops);
    tab
}

fn assert_archive(macs: &[Mac], tab: &str) {
    let archive = |m: &Mac| {
        m.ws.archive()
            .into_iter()
            .map(|i| (i.id.clone(), i.lifecycle_changed_at))
            .collect::<Vec<_>>()
    };
    assert_eq!(archive(&macs[0]), archive(&macs[1]));
    for m in macs {
        assert!(m.ws.is_archived(tab));
    }
}

fn assert_settled(macs: &[Mac]) {
    for m in macs {
        let pending = m.pending().unwrap();
        assert_eq!((pending.queued, pending.sealed), (0, 0));
    }
}

fn archive_pair(split: bool) -> (World, Vec<Mac>, String) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    second_profile(&mut macs[0]);
    let (a, b) = macs.split_at_mut(1);
    bind(&mut b[0], &a[0]);
    world.settle(&mut macs).unwrap();
    work_space(&mut macs[0]);
    let tab = archive_content(&mut macs[0], split);
    world.settle(&mut macs).unwrap();
    (world, macs, tab)
}

fn other_space(m: &mut Mac) {
    let ops =
        m.ws.create_space_in_profile_ops("Other", "other", "Profile 7")
            .unwrap();
    for op in &ops {
        m.ws.apply(op);
    }
    m.write(ops);
}

#[test]
fn concurrent_space_deletions_keep_sending() {
    for split in [false, true] {
        for first in [1, 0] {
            for restart in [false, true] {
                let (mut world, mut macs, tab) = archive_pair(split);
                other_space(&mut macs[1]);
                world.settle(&mut macs).unwrap();
                for (m, id) in macs.iter_mut().zip(["work", "other"]) {
                    let ops = m.ws.delete_space(id).unwrap();
                    m.write(ops);
                }
                assert!(world.push(&mut macs[first]).unwrap());
                if restart {
                    macs[1 - first].reopen(true);
                }
                world.settle(&mut macs).unwrap();
                assert_archive(&macs, &tab);
                assert_settled(&macs);
            }
        }
    }
}

#[test]
fn nested_archive_keeps_splits_and_panes_even_after_an_outage() {
    for outage in [false, true] {
        for retired in [false, true] {
            let (mut world, mut macs) = World::new(2);
            home(&mut world, &mut macs);
            second_profile(&mut macs[0]);
            let (a, b) = macs.split_at_mut(1);
            bind(&mut b[0], &a[0]);
            world.settle(&mut macs).unwrap();
            let m = &mut macs[0];
            if outage {
                m.reopen(false);
            }
            work_space(m);
            let pinned =
                m.ws.spaces
                    .iter()
                    .find(|s| s.id == "work")
                    .unwrap()
                    .pinned
                    .clone();
            let ops =
                m.ws.create_folder("parent", "Parent", &pinned, 0, &[])
                    .unwrap();
            m.write(ops);
            let (left, right, outer) = make_pair(m, SplitSide::Right);
            let (first, last, inner) = make_pair(m, SplitSide::Left);
            let mut nested = m.ws.items[&inner].clone();
            nested.membership.parent = Some(outer.clone());
            let op = Op::Put(Record::Item(nested));
            m.ws.apply(&op);
            let mut ops = vec![op];
            ops.extend(m.ws.rename_tab(&first, "Custom").unwrap());
            ops.extend(m.ws.move_item(&outer, "parent", 0, false).unwrap());
            ops.extend(m.ws.archive_item(&outer).unwrap());
            m.write(ops);
            if retired {
                remove_profile(m);
            } else {
                let ops = m.ws.delete_space("work").unwrap();
                m.write(ops);
            }
            m.reopen(true);
            let original = m.ws.clone();
            assert_eq!(
                original.items[&first].membership.parent.as_ref(),
                Some(&inner)
            );
            world.settle(&mut macs).unwrap();
            let archive = |ws: &Workspace| {
                ws.archive()
                    .into_iter()
                    .map(|i| (i.id.clone(), i.lifecycle_changed_at))
                    .collect::<Vec<_>>()
            };
            assert_eq!(archive(&macs[0].ws), archive(&macs[1].ws));
            {
                for mac in &macs {
                    assert!(mac.ws.archive().iter().any(|row| row.id == outer));
                    for id in [&first, &last, &left, &right, &inner] {
                        let item = &mac.ws.items[id];
                        assert!(mac.ws.is_archived(id));
                        assert_eq!(item.membership.parent, original.items[id].membership.parent);
                        assert_eq!(item.membership.order, original.items[id].membership.order);
                        assert_eq!(item.title, original.items[id].title);
                        assert_eq!(item.kind, original.items[id].kind);
                    }
                }
            }
            if !retired {
                let ops = macs[0]
                    .ws
                    .create_space_in_profile_ops("Return", "return", "Profile 1")
                    .unwrap();
                for op in &ops {
                    macs[0].ws.apply(op);
                }
                macs[0].write(ops);
                world.settle(&mut macs).unwrap();
            }
            let ops = macs[0]
                .ws
                .restore_item_in_profile("w", &outer, retired.then_some("Default"))
                .unwrap();
            macs[0].write(ops);
            world.settle(&mut macs).unwrap();
            for mac in &macs {
                for id in [&first, &last, &left, &right, &inner] {
                    assert!(!mac.ws.is_archived(id));
                    assert_eq!(mac.ws.items[id].profile_id, mac.ws.items[&outer].profile_id);
                    assert_eq!(
                        mac.ws.items[id].membership.parent,
                        original.items[id].membership.parent
                    );
                }
            }
            assert_settled(&macs);
        }
    }
}

#[test]
fn restoring_before_first_install_brings_back_both_panes() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    second_profile(m);
    work_space(m);
    let (left, right, split) = make_pair(m, SplitSide::Right);
    remove_profile(m);
    m.reopen(true);
    let ops =
        m.ws.restore_item_in_profile("w", &split, Some("Default"))
            .unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        for id in [&left, &right] {
            assert!(!mac.ws.is_archived(id));
            assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&split));
        }
    }
    assert_settled(&macs);
}

#[test]
fn profile_deleted_both_ways() {
    let (plain, a) = profile_deleted(false);
    let (pinned, b) = profile_deleted(true);
    let sorted = |mut values: Vec<String>| {
        values.sort();
        values
    };
    assert_eq!(sorted(plain), sorted(pinned));
    assert!(a.is_empty() && b.is_empty(), "{a:#?} {b:#?}");
}

#[test]
fn outage_rule_destination_and_remote_condition_both_arrive() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let current = Destination::Space(SpaceTarget::MostRecent);
    let ops = macs[0].ws.add_rule(rule("r", current.clone())).unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    m.reopen(false);
    let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(m.ws.edit_rule(rule("r", trip())).unwrap());
    ops.extend(m.ws.delete_space("trip").unwrap());
    m.write(ops);
    m.reopen(true);
    let mut remote = rule("r", current);
    remote.conditions[0].text = "theirs.test".into();
    let ops = macs[1].ws.edit_rule(remote.clone()).unwrap();
    macs[1].write(ops);
    assert!(world.push(&mut macs[1]).unwrap());
    world.settle(&mut macs).unwrap();
    remote.destination = trip();
    for m in &macs {
        assert_eq!(m.ws.routing_rules["r"].rule, remote);
    }
    assert_settled(&macs);
}

#[test]
fn missed_profiles_use_latest_names_and_keep_the_selected_tab() {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let (a, b) = macs.split_at_mut(1);
    let (a, b) = (&mut a[0], &mut b[0]);
    let ops = b.ws.select_item("w", &tab).unwrap();
    b.write(ops);
    second_profile(b);
    let local = b.ws.logical_profile_id("Profile 1").unwrap();
    let ops =
        a.ws.register_profile_bindings(vec!["Profile 1".into(), "Profile 2".into()], false)
            .unwrap();
    a.write(ops);
    world.settle(std::slice::from_mut(a)).unwrap();
    let rename = a.ws.rename_profile("Profile 2".into(), "Renamed").unwrap();
    a.write(vec![rename]);
    world.settle(std::slice::from_mut(a)).unwrap();
    world.install(b).unwrap();
    let (a, b) = (&macs[0].ws, &macs[1].ws);
    assert_eq!(b.logical_profile_id("Profile 1"), Some(local));
    assert_eq!(b.profile_directories().len(), 4);
    for (name, display) in [("Profile 1", "Profile 1"), ("Profile 2", "Renamed")] {
        let directory = b
            .bound_directory(a.logical_profile_id(name).unwrap())
            .unwrap();
        assert_ne!(directory, "Profile 1");
        assert_eq!(b.profile_display_name(directory), display);
    }
    assert_eq!(b.selected("w"), Some(tab.as_str()));
    assert_eq!(b.windows["w"].shown_space.as_deref(), Some("home"));
}

#[test]
fn archived_rename_preserves_the_other_devices_restore() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let mut ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(macs[0].ws.create_tab("w", "https://trip.test").unwrap());
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let ops = macs[0].ws.delete_space("trip").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    macs[1].reopen(false);
    let ops = macs[1].ws.rename_tab(&tab, "Mine").unwrap();
    macs[1].write(ops);
    let ops = macs[0].ws.restore_item("w", &tab).unwrap();
    macs[0].write(ops);
    world.push(&mut macs[0]).unwrap();
    macs[1].reopen(true);
    world.settle(&mut macs).unwrap();
    for m in &macs {
        assert_eq!(item_body(m, &tab)["title"], "Mine");
        assert_eq!(item_body(m, &tab)["membership"]["parent"], "home:today");
    }
    assert_settled(&macs);
}

#[test]
fn a_new_space_shows_its_profiles_archive_again_on_both_macs() {
    let (mut world, mut macs, tab) = archive_pair(false);
    let ops = macs[0].ws.archive_item(&tab).unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let ops = macs[0].ws.delete_space("work").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    for (m, directory) in macs.iter().zip(["Profile 1", "Profile 7"]) {
        let view = m.ws.clone();
        assert_eq!(view.archive_display_profile(&tab), Some(Profile::from_directory(directory)));
        assert!(view.is_regular_profile(directory));
        assert!(!view.spaces.iter().any(|space| space.profile.directory() == directory));
    }
    other_space(&mut macs[1]);
    world.settle(&mut macs).unwrap();
    assert_settled(&macs);
    for (m, directory) in macs.iter_mut().zip(["Profile 1", "Profile 7"]) {
        let mut view = m.ws.clone();
        view.repair_tree();
        let profile = Profile::from_directory(directory);
        assert!(view.archive().iter().any(|row| row.id == tab));
        assert!(view.archive_visible_in(&tab, Some(&profile)));
        assert!(!view.archive_visible_in(&tab, Some(&Profile::Default)));
        view.restore_item("w", &tab).unwrap();
        assert_eq!(view.shown_space("w"), Some("other"));
        assert_eq!(view.selected("w"), Some(tab.as_str()));
    }
}

#[test]
fn a_split_created_inside_a_folder_can_be_sent_after_retirement() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    second_profile(m);
    work_space(m);
    let pinned =
        m.ws.spaces
            .iter()
            .find(|s| s.id == "work")
            .unwrap()
            .pinned
            .clone();
    let ops =
        m.ws.create_folder("parent", "Parent", &pinned, 0, &[])
            .unwrap();
    m.write(ops);
    let mut tabs = Vec::new();
    for url in ["https://one.test", "https://two.test"] {
        let mut ops = m.ws.create_tab("w", url).unwrap();
        let id = m.ws.selected("w").unwrap().to_owned();
        ops.extend(m.ws.move_item(&id, "parent", 0, false).unwrap());
        m.write(ops);
        tabs.push(id);
    }
    let (ops, change) =
        m.ws.make_split(&tabs[0], &tabs[1], SplitSide::Right)
            .unwrap();
    m.write(ops);
    remove_profile(m);
    m.reopen(true);
    world.settle(&mut macs).unwrap();
    assert_archive(&macs, &tabs[0]);
    for mac in &macs {
        for id in &tabs {
            assert!(mac.ws.is_archived(id));
            assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&change.split));
        }
    }
    assert_settled(&macs);
}

#[test]
fn deleting_a_detached_split_before_install_deletes_both_tabs() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    let (left, right, split) = disconnected_split(m, true);
    let today = m.ws.spaces[0].today.clone();
    assert!(m.ws.move_item(&left, &today, 0, false).is_err());
    assert!(m.ws.make_split(&left, &right, SplitSide::Right).is_err());
    let ops = m.ws.delete_archive_item(&split).unwrap();
    m.write(ops);
    let ops = m.ws.set_theme(Theme::Light);
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        for id in [&left, &right, &split] {
            assert!(!mac.ws.items.contains_key(id));
        }
        assert_eq!(mac.ws.settings.theme, Theme::Light);
    }
    assert_settled(&macs);
}

#[test]
fn moving_a_visible_rule_skips_retired_destinations() {
    let (mut world, mut macs) = World::new(2);
    shared_work_tab(&mut world, &mut macs);
    let m = &mut macs[1];
    let mut ops =
        m.ws.add_rule(rule(
            "hidden",
            Destination::LittleWindow(Profile::from_directory("Profile 7")),
        ))
        .unwrap();
    for id in ["first", "second"] {
        ops.extend(
            m.ws.add_rule(rule(id, Destination::Space(SpaceTarget::MostRecent)))
                .unwrap(),
        );
    }
    m.write(ops);
    world.push(m).unwrap();
    remove_profile(&mut macs[0]);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[1];
    assert!(m.ws.routing_rules.contains_key("hidden"));
    let ops = m.ws.move_rule("first", 1).unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for m in &macs {
        let ids: Vec<_> = m.ws.routing().rules.into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["second", "first"]);
    }
    assert_settled(&macs);
}

#[test]
fn relaunch_before_receiving_the_other_spaces_deletion_adds_no_edit() {
    for split in [false, true] {
        let (mut world, mut macs, tab) = archive_pair(split);
        let ops = macs[0].ws.delete_space("work").unwrap();
        macs[0].write(ops);
        other_space(&mut macs[1]);
        world.settle(&mut macs).unwrap();
        let ops = macs[0].ws.delete_space("other").unwrap();
        macs[0].write(ops);
        assert!(world.push(&mut macs[0]).unwrap());
        macs[1].reopen(true);
        assert_eq!(macs[1].pending().unwrap().queued, 0);
        world.settle(&mut macs).unwrap();
        assert_archive(&macs, &tab);
        assert_settled(&macs);
    }
}

#[test]
fn repeated_writes_do_not_duplicate_a_detached_archive_before_send() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(m.ws.create_tab("w", "https://archive.test").unwrap());
    let tab = m.ws.selected("w").unwrap().to_owned();
    ops.extend(m.ws.add_rule(rule("r", trip())).unwrap());
    ops.extend(m.ws.delete_space("trip").unwrap());
    m.write(ops);
    for i in 0..5 {
        m.reopen(true);
        let ops = m.ws.set_section_collapsed("home", i % 2 == 0).unwrap();
        m.write(ops);
        assert_eq!(m.pending().unwrap().queued, 1);
    }
    assert!(world.push(m).unwrap());
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        assert!(mac.ws.is_archived(&tab));
        assert_eq!(
            item_body(mac, &tab)["membership"]["previous_parent"],
            "trip:today"
        );
    }
    assert_settled(&macs);
}

