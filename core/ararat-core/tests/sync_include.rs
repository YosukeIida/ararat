mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;
use ararat_core::{model::*, sync::wire::Key};
use serde_json::Value;
use std::collections::BTreeSet;
use sync_world::*;

fn hide(mac: &Mac, kind: &str, id: &str) {
    rusqlite::Connection::open(&mac.path)
        .unwrap()
        .execute("INSERT OR IGNORE INTO sync_local_key VALUES (?1,?2)", [kind, id])
        .unwrap();
}

fn rows(mac: &Mac) -> Vec<Value> {
    mac.store().local_sync_rows().unwrap().as_array().unwrap().clone()
}

fn all(mac: &Mac) -> BTreeSet<Key> {
    rows(mac)
        .iter()
        .map(|r| serde_json::from_value(r["key"].clone()).unwrap())
        .collect()
}

fn include(mac: &mut Mac, s: BTreeSet<Key>) -> Value {
    let review = mac.store().include_local(s.clone(), None).unwrap();
    mac
        .store()
        .include_local(s, Some(review["approval"].as_str().unwrap().into()))
        .unwrap()
}

fn private_space(world: &mut World) -> (Id, Id, Id, Id) {
    let mac = &mut world.macs[0];
    hide(mac, "space", "private");
    mac.edit(|w| w.create_space("w", "Private", "private").unwrap());
    mac.edit(|w| w.create_folder("pf", "PF", "private:pinned", 0, &[]).unwrap());
    let a = mac.open_tab("https://a.secret/");
    mac.edit(|w| w.move_item(&a, "pf", 0, false).unwrap());
    let b = mac.open_tab("https://b.secret/");
    let c = mac.open_tab("https://c.secret/");
    mac.edit(|w| w.make_split(&b, &c, SplitSide::Right).unwrap().0);
    let d = mac.open_tab("https://d.secret/");
    mac.edit(|w| w.archive_item(&d).unwrap());
    (a, b, c, d)
}

fn remove(world: &mut World, i: usize, tab: &str) {
    world.macs[i].edit(|w| w.archive_item(tab).unwrap());
    world.macs[i].edit(|w| w.delete_archive_item(tab).unwrap());
}

#[test]
fn sharing_again_survives_deletion_but_an_ordinary_rename_does_not() {
    for control in [false, true] {
        for unloaded in [false, true] {
            for order in ["received-first", "deleted-first", "included-first"] {
                let (mut world, tab) = World::with_shared_tab();
                let mac = &mut world.macs[0];
                if !control {
                    hide(mac, "item", "pf");
                    mac.edit(|w| w.create_folder("pf", "PF", "home:pinned", 0, &[]).unwrap());
                    mac.edit(|w| w.move_item(&tab, "pf", 0, false).unwrap());
                    mac.edit(|w| w.rename_tab(&tab, "Kept here").unwrap());
                }
                mac.open_tab("https://other.test/");
                world.settle().unwrap();
                if unloaded {
                    world.reopen(0);
                }
                if order != "included-first" {
                    remove(&mut world, 1, &tab);
                    world.send(1);
                }
                if order == "received-first" {
                    world.settle().unwrap();
                }
                if control {
                    if order != "received-first" {
                        world.macs[0].edit(|w| w.rename_tab(&tab, "Kept here").unwrap());
                    }
                } else {
                    let s = all(&world.macs[0]);
                    include(&mut world.macs[0], s);
                }
                if order == "included-first" {
                    remove(&mut world, 1, &tab);
                    world.send(1);
                }
                world.converge().unwrap();
                let (_, notices) = world.macs[0].store().replica_notices().unwrap();
                assert_eq!(notices.len(), usize::from(control && order != "received-first"));
                for mac in &world.macs {
                    assert_eq!(
                        mac.workspace.items.contains_key(&tab),
                        !control,
                        "{order} unloaded={unloaded}"
                    );
                    if !control {
                        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Kept here"));
                    }
                }
            }
        }
    }
}

#[test]
fn deleted_profile_keeps_the_space_local() {
    let mut world = World::new(2);
    let mac = &mut world.macs[0];
    hide(mac, "space", "private");
    mac.edit(|w| w.create_space_in_profile_ops("Private", "private", SECOND).unwrap());
    mac.reload();
    mac.edit(|w| w.show_space("w", "private").unwrap());
    let t = mac.open_tab("https://t.secret/");
    world.settle().unwrap();
    world.delete_second_profile(1).unwrap();
    world.settle().unwrap();
    let s = all(&world.macs[0]);
    let review = include(&mut world.macs[0], s);
    let space = review["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "Space")
        .unwrap();
    assert_eq!(space["kept"], true);
    assert!(space["reason"].as_str().unwrap().contains("profile"));
    world.settle().unwrap();
    assert!(world.macs[0].workspace.spaces.iter().any(|s| s.id == "private"));
    assert!(world.macs[0].workspace.items.contains_key(&t));
}

#[test]
fn unrelated_receive_preserves_approval() {
    let (mut world, _) = World::with_shared_tab();
    private_space(&mut world);
    world.settle().unwrap();
    let s = all(&world.macs[0]);
    let a = world.macs[0].store().include_local(s.clone(), None).unwrap();
    world.macs[1].open_tab("https://unrelated.test/");
    world.settle().unwrap();
    world.macs[0]
        .store()
        .include_local(s, Some(a["approval"].as_str().unwrap().into()))
        .unwrap();
    world.converge().unwrap();
}

#[test]
fn include_all_reaches_nested_panes() {
    let mut world = World::new(2);
    hide(&world.macs[0], "space", "private");
    let mac = &mut world.macs[0];
    mac.edit(|w| w.create_space("w", "Private", "private").unwrap());
    let a = mac.open_tab("https://a.secret/");
    let b = mac.open_tab("https://b.secret/");
    let c = mac.open_tab("https://c.secret/");
    mac.edit(|w| w.make_split(&a, &b, SplitSide::Right).unwrap().0);
    let inner = mac.workspace.items[&a].membership.parent.clone().unwrap();
    let d = mac.open_tab("https://d.secret/");
    mac.edit(|w| w.make_split(&c, &d, SplitSide::Right).unwrap().0);
    let outer = mac.workspace.items[&c].membership.parent.clone().unwrap();
    mac.edit(|w| {
        let mut i = w.items[&inner].clone();
        i.membership.parent = Some(outer.clone());
        let op = Op::Put(Record::Item(i));
        w.apply(&op);
        vec![op]
    });
    let s = all(&world.macs[0]);
    include(&mut world.macs[0], s);
    world.converge().unwrap();
    for id in [a, b, c, d] {
        assert!(world.macs[1].workspace.items.contains_key(&id));
    }
}

#[test]
fn settings_and_routes_require_separate_selection_after_sharing_a_space() {
    use ararat_core::routing::{Destination, MatchStyle, SpaceTarget, UrlCondition};
    let (mut world, _) = World::with_shared_tab();
    private_space(&mut world);
    let mac = &mut world.macs[0];
    let to = Destination::Space(SpaceTarget::Space("private".into()));
    let mut ru = rule(&mac.workspace, "secret-rule".into(), &to);
    ru.conditions.push(UrlCondition { style: MatchStyle::Equals, text: "second.test".into() });
    mac.edit(|w| w.add_rule(ru).unwrap());
    mac.edit(|w| w.set_default_destination(to).unwrap());
    mac.edit(|w| w.set_little_window_open_in(LittleWindowOpenIn::Space("private".into())));
    world.settle().unwrap();
    let s = BTreeSet::from([Key::v1("space", "private")]);
    include(&mut world.macs[0], s);
    world.settle().unwrap();
    let s: BTreeSet<_> = all(&world.macs[0])
        .into_iter()
        .filter(|k| matches!(k.kind.as_str(), "settings" | "routing_rule" | "routing_default"))
        .collect();
    assert_eq!(s.len(), 3);
    for key in &s {
        assert_ne!(world.macs[0].local().get(key), world.macs[1].shared().get(key));
    }
    let list = rows(&world.macs[0]);
    let review = include(&mut world.macs[0], s.clone());
    for entries in [&list, review["rows"].as_array().unwrap()] {
        let rule = entries.iter().find(|row| row["kind"] == "Link rule").unwrap();
        assert!(rule["name"].as_str().unwrap().starts_with("Contains x.test, Equals second.test → "));
    }
    world.settle().unwrap();
    for key in &s {
        assert_eq!(world.macs[0].local().get(key), world.macs[1].shared().get(key));
    }
    assert!(all(&world.macs[0]).is_disjoint(&s));
}

#[test]
fn sharing_again_replaces_the_live_copy_even_after_a_restart() {
    let (mut world, tab) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    hide(mac, "item", &tab);
    mac.edit(|w| w.rename_tab(&tab, "Kept here").unwrap());
    world.macs[1].edit(|w| w.rename_tab(&tab, "Remote").unwrap());
    world.send(1);
    let selected = all(&world.macs[0]);
    include(&mut world.macs[0], selected);
    world.reopen(0);
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Kept here"));
    }
}

#[test]
fn sharing_requires_another_review_when_a_staying_row_changes() {
    let mut world = World::new(2);
    let (tab, _, _, _) = private_space(&mut world);
    let mac = &mut world.macs[0];
    let selected = BTreeSet::from([Key::v1("space", "private")]);
    let review = mac.store().include_local(selected.clone(), None).unwrap();
    mac.edit(|w| w.rename_tab(&tab, "Different").unwrap());
    assert!(
        mac.store()
            .include_local(selected, Some(review["approval"].as_str().unwrap().into()))
            .is_err()
    );
    assert!(mac.store().sync_kept_here("space".into(), "private".into()).unwrap());
}

#[test]
fn finishing_an_earlier_upload_preserves_approval() {
    let (mut world, _) = World::with_shared_tab();
    let (_, _, _, d) = private_space(&mut world);
    world.settle().unwrap();
    include(&mut world.macs[0], BTreeSet::from([Key::v1("space", "private")]));
    let s = BTreeSet::from([Key::v1("item", &d)]);
    let r = world.macs[0].store().include_local(s.clone(), None).unwrap();
    world.settle().unwrap();
    world.macs[0]
        .store()
        .include_local(s, Some(r["approval"].as_str().unwrap().into()))
        .unwrap();
    world.settle().unwrap();
    assert!(world.macs[1].workspace.items.contains_key(&d));
}

#[test]
fn a_profile_deleted_before_delivery_keeps_the_space_local() {
    let mut world = World::new(2);
    let mac = &mut world.macs[0];
    hide(mac, "space", "private");
    mac.edit(|w| w.create_space_in_profile_ops("Private", "private", SECOND).unwrap());
    mac.reload();
    mac.edit(|w| w.show_space("w", "private").unwrap());
    let archived = mac.open_tab("https://archived.test/");
    mac.edit(|w| w.archive_item(&archived).unwrap());
    let tab = mac.open_tab("https://private.test/");
    world.settle().unwrap();
    let selected = all(&world.macs[0]);
    include(&mut world.macs[0], selected);
    world.delete_second_profile(1).unwrap();
    world.send(1);
    world.settle().unwrap();
    world.reopen(0);
    assert!(world.macs[0].workspace.spaces.iter().any(|s| s.id == "private"));
    assert!(world.macs[0].workspace.items.contains_key(&tab));
    assert!(all(&world.macs[0]).contains(&Key::v1("space", "private")));
    assert!(!world.macs[1].workspace.items.contains_key(&tab));
    assert!(world.macs[0].workspace.archive().iter().any(|item| item.id == tab));
    world.receive(0).unwrap();
    let notices = world.macs[0].store().profile_removals().unwrap();
    let moved: Vec<_> = notices.iter().filter(|(_, text)| text.contains("“Private”")).collect();
    assert_eq!(moved.len(), 1, "{notices:?}");
    assert!(moved[0].1.contains("1 tab") && moved[0].1.contains("Archive"));
    assert!(world.macs[1].store().profile_removals().unwrap().is_empty());
    world.macs[0].store().dismiss_profile_removals(notices.last().unwrap().0).unwrap();
    world.reopen(0);
    world.receive(0).unwrap();
    assert!(world.macs[0].store().profile_removals().unwrap().is_empty());
    world.assert_both_still_send();
}

fn with_held_edit(count: usize) -> (World, Vec<Id>) {
    let mut world = World::new(2);
    let tabs: Vec<_> = (0..count)
        .map(|i| world.macs[0].open_tab(&format!("https://t{i}.test/")))
        .collect();
    let big = world.macs[0].open_tab("https://big.test/");
    world.settle().unwrap();
    let mac = &mut world.macs[0];
    for tab in &tabs {
        hide(mac, "item", tab);
        mac.edit(|w| w.rename_tab(tab, "Kept here").unwrap());
    }
    world.settle().unwrap();
    world.macs[0].edit(|w| w.set_tab_url(&big, &oversized_url()).unwrap());
    world.settle().unwrap();
    world.clock += 3_600_000;
    world.set_clocks();
    let keys = all(&world.macs[0]);
    include(&mut world.macs[0], keys);
    (world, tabs)
}

fn oversized_url() -> String {
    format!("https://big.test/{}", "x".repeat(1_049_000))
}

#[test]
fn held_edit_then_remote_deletion() {
    let (mut world, tabs) = with_held_edit(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    remove(&mut world, 1, &tabs[0]);
    world.send(1);
    world.settle().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tabs[0]].title.as_deref(), Some("Kept here"));
    }
}

#[test]
fn held_edit_allows_forty_tabs_to_return_in_one_round() {
    let (mut world, tabs) = with_held_edit(40);
    let start = world.clock;
    world.sync(0).unwrap();
    world.sync(1).unwrap();
    assert_eq!(world.clock - start, 2_000);
    for tab in tabs {
        assert_eq!(world.macs[1].workspace.items[&tab].title.as_deref(), Some("Kept here"));
    }
}

#[test]
fn held_edit_allows_the_other_tabs_to_return_when_one_grows_too_large() {
    let (mut world, tabs) = with_held_edit(4);
    world.macs[0].edit(|w| w.set_tab_url(&tabs[0], &oversized_url()).unwrap());
    world.settle().unwrap();
    for tab in &tabs[1..] {
        assert_eq!(world.macs[1].workspace.items[tab].title.as_deref(), Some("Kept here"));
    }
}

#[test]
fn deleting_a_returned_tab_before_sending_still_removes_it_on_both_macs() {
    let (mut world, tabs) = with_held_edit(1);
    remove(&mut world, 0, &tabs[0]);
    world.settle().unwrap();
    assert!(world.macs.iter().all(|mac| !mac.workspace.items.contains_key(&tabs[0])));
    assert!(world.macs[0].store().replica_notices().unwrap().1.is_empty());
}

#[test]
fn default_little_window_destination_can_be_shared_again() {
    let (mut world, _) = World::with_shared_tab();
    let mac = &mut world.macs[0];
    hide(mac, "space", "private");
    mac.edit(|w| w.create_space("w", "Private", "private").unwrap());
    mac.edit(|w| w.set_little_window_open_in(LittleWindowOpenIn::Space("private".into())));
    mac.edit(|w| w.set_little_window_open_in(LittleWindowOpenIn::MostRecent));
    let key = Key::v1("settings", "workspace");
    assert!(all(mac).contains(&key));
    include(mac, BTreeSet::from([key.clone()]));
    assert!(!mac.store().sync_kept_here(key.kind, key.id).unwrap());
    mac.edit(|w| w.set_little_window_open_in(LittleWindowOpenIn::Space("home".into())));
    world.settle().unwrap();
    assert_eq!(world.macs[1].workspace.settings.little_window_open_in, LittleWindowOpenIn::Space("home".into()));
}

#[test]
fn sharing_again_reviews_the_name_and_url_it_will_replace() {
    let (mut world, tab) = World::with_shared_tab();
    hide(&world.macs[0], "item", &tab);
    world.macs[0].edit(|w| w.rename_tab(&tab, "Kept here").unwrap());
    let selected = all(&world.macs[0]);
    let first = world.macs[0].store().include_local(selected.clone(), None).unwrap();
    world.macs[1].edit(|w| w.rename_tab(&tab, "Remote").unwrap());
    world.macs[1].edit(|w| w.set_tab_url(&tab, "https://remote.test/").unwrap());
    world.settle().unwrap();
    let store = world.macs[0].store();
    let review = store.include_local(selected.clone(), None).unwrap();
    let row = &review["rows"][0];
    assert_eq!(row["name"], "Kept here");
    assert_eq!(row["replaces_name"], "Remote");
    assert_eq!(row["replaces_url"], "https://remote.test/");
    assert!(store.include_local(selected, Some(first["approval"].as_str().unwrap().into())).is_err());
}

#[test]
fn sidebar_can_offer_sharing_during_a_save() {
    let (world, tab) = World::with_shared_tab();
    let mac = &world.macs[0];
    hide(mac, "item", &tab);
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    assert!(mac.store().sync_kept_here("item".into(), tab).unwrap());
}
