mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;
use ararat_core::{
    model::{Op, Record, Workspace},
    routing::{Destination, SpaceTarget},
};
use sync_world::*;

fn put(w: &mut Workspace, ops: Vec<Op>) -> Vec<Op> {
    for op in &ops {
        w.apply(op);
    }
    ops
}

fn undo_before_send(what: usize, reopen: bool) -> Result<bool, String> {
    let mut w = World::new(2);
    let d = Destination::Space(SpaceTarget::MostRecent);
    w.macs[0].edit(|x| x.create_space("w", "Trip", "trip").unwrap());
    w.macs[0].edit(|x| x.show_space("w", "home").unwrap());
    w.macs[0].open_tab("https://other.test");
    let t = w.macs[0].open_tab("https://mine.test");
    w.macs[0].edit(|x| {
        let r = rule(x, "r".into(), &d);
        x.add_rule(r).unwrap()
    });
    w.macs[0].edit(|x| x.archive_item(&t).unwrap());
    w.converge().map_err(|e| format!("{e:?}"))?;
    let keep: Vec<Op> = w.macs[0]
        .workspace
        .to_ops()
        .into_iter()
        .filter(|o| match o {
            Op::Put(Record::Item(i)) => {
                what == 0 && i.id == t || what == 1 && i.id.starts_with("trip:")
            }
            Op::Put(Record::LastSelected { item, .. }) => what == 0 && *item == t,
            Op::Put(Record::Space(s)) => what == 1 && s.id == "trip",
            Op::Put(Record::RoutingRule { rule, .. }) => what == 2 && rule.id == "r",
            _ => false,
        })
        .collect();
    w.macs[0].edit(|x| match what {
        0 => x.delete_archive_item(&t).unwrap(),
        1 => x.delete_space("trip").unwrap(),
        _ => x.delete_rule("r").unwrap(),
    });
    w.macs[0].edit(|x| put(x, keep));
    if reopen {
        w.reopen(0);
    }
    w.converge().map_err(|e| format!("{e:?}"))?;
    let here = |m: &Mac| match what {
        0 => m.workspace.items.contains_key(&t),
        1 => m.workspace.spaces.iter().any(|s| s.id == "trip"),
        _ => m.workspace.routing_rules.contains_key("r"),
    };
    Ok(w.macs.iter().all(here))
}

#[test]
fn undo_of_a_deletion_that_has_not_been_sent() {
    let mut lost = vec![];
    for (what, name) in ["item", "space", "rule"].into_iter().enumerate() {
        for reopen in [false, true] {
            let r = undo_before_send(what, reopen);
            eprintln!("{name}, restart {reopen}: kept {r:?}");
            if r != Ok(true) {
                lost.push(name);
            }
        }
    }
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn importing_arc_again_after_deleting_a_space() {
    use ararat_core::import;
    for sent_first in [true, false] {
        let mut w = World::new(2);
        let (source, _) = import::arc_sidebar(
            include_str!("fixtures/arc-sidebar-synthetic.json"),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let bring = |x: &mut Workspace| {
            let mut imported = source.clone();
            imported.profile_names.clear();
            let mut ops = x
                .register_profile_bindings(vec!["Profile 1".into()], false)
                .unwrap();
            ops.extend(import::bind_imported_items(x, &mut imported));
            let more = imported.to_ops();
            for op in &more {
                x.apply(op);
            }
            ops.extend(more);
            ops
        };
        w.macs[0].edit(bring);
        w.settle().unwrap();
        let count = |m: &Mac| {
            (
                m.workspace
                    .spaces
                    .iter()
                    .filter(|s| s.id == "space-work")
                    .count(),
                m.workspace.items.contains_key("pin-work"),
                m.workspace.items.len(),
            )
        };
        let before = count(&w.macs[0]);
        w.macs[0].edit(|x| x.delete_space("space-work").unwrap());
        let deleted = count(&w.macs[0]);
        if sent_first {
            w.settle().unwrap();
        }
        w.macs[0].edit(bring);
        let again = count(&w.macs[0]);
        let end = w.settle();
        eprintln!(
            "deletion sent before the second import {sent_first}: imported {before:?}, deleted {deleted:?}, imported again {again:?}, after sync {:?} {:?} {end:?}",
            count(&w.macs[0]),
            count(&w.macs[1])
        );
        end.unwrap();
        assert_eq!(again.0, 1);
        for mac in &w.macs {
            assert_eq!(count(mac).0, 1);
        }
    }
}

#[test]
fn edits_after_the_undo_are_sent() {
    let (mut w, t) = World::with_shared_tab();
    w.macs[0].open_tab("https://other.test");
    w.macs[0].edit(|x| x.archive_item(&t).unwrap());
    w.converge().unwrap();
    let item = w.macs[0].workspace.items[&t].clone();
    w.macs[0].edit(|x| x.delete_archive_item(&t).unwrap());
    w.macs[0].edit(|x| put(x, vec![Op::Put(Record::Item(item))]));
    w.macs[0].edit(|x| x.rename_tab(&t, "after the undo").unwrap());
    w.converge().unwrap();
    let title = w.macs[1].workspace.items.get(&t).map(|i| i.title.clone());
    eprintln!("title after the undo {title:?}");
    assert_eq!(title, Some(Some("after the undo".into())));
}

#[test]
fn restoring_twice_survives_restarts_rebase_and_a_lost_receipt() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].open_tab("https://other.test");
    world.converge().unwrap();
    let original = world.macs[0].workspace.items[&tab].clone();
    for title in ["first", "second"] {
        if !world.macs[0].workspace.is_archived(&tab) {
            world.macs[0].edit(|w| w.archive_item(&tab).unwrap());
            world.reopen(0);
        }
        world.macs[0].edit(|w| w.delete_archive_item(&tab).unwrap());
        world.reopen(0);
        world.macs[0].edit(|w| put(w, vec![Op::Put(Record::Item(original.clone()))]));
        world.reopen(0);
        world.macs[0].edit(|w| w.rename_tab(&tab, title).unwrap());
        world.reopen(0);
        world.macs[0].edit(|w| w.move_item(&tab, "home:pinned", 0, false).unwrap());
        world.reopen(0);
        world.macs[0].edit(|w| w.archive_item(&tab).unwrap());
        world.reopen(0);
    }
    world.macs[1].edit(|w| w.rename_tab(&tab, "old").unwrap());
    world.send(1);
    world.receive(0).unwrap();
    for _ in 0..3 {
    world.sync_with(0, Delivery::LostReceipt).unwrap();
        world.reopen(0);
        world.receive(0).unwrap();
    }
    world.converge().unwrap();
    for mac in &world.macs {
        let item = &mac.workspace.items[&tab];
        assert_eq!(item.title.as_deref(), Some("second"));
        assert_eq!(item.membership.parent.as_deref(), Some("home:pinned"));
        assert!(mac.workspace.is_archived(&tab));
    }
    world.macs[0].edit(|w| w.delete_archive_item(&tab).unwrap());
    world.converge().unwrap();
    for mac in &world.macs {
        assert!(!mac.workspace.items.contains_key(&tab));
    }
}

fn delete_and_make_again(together: bool, rename: bool) {
    let mut w = World::new(2);
    let t = w.macs[0].open_tab("https://mine.test");
    w.macs[0].open_tab("https://other.test");
    w.settle().unwrap();
    if rename {
        w.macs[0].edit(|x| x.rename_tab(&t, "old generation").unwrap());
    }
    let again: Vec<Op> = w.macs[1]
        .workspace
        .to_ops()
        .into_iter()
        .filter(|op| matches!(op, Op::Put(Record::Item(i)) if i.id == t))
        .collect();
    w.macs[1].edit(|x| x.archive_item(&t).unwrap());
    w.macs[1].edit(|x| x.delete_archive_item(&t).unwrap());
    w.send(1);
    if !together {
        w.receive(0).unwrap();
        assert!(!w.macs[0].workspace.items.contains_key(&t));
    }
    w.macs[1].edit(|x| put(x, again));
    w.send(1);
    w.receive(0).unwrap();
    let purges = w.macs[0].workspace.history_purges.values();
    assert_eq!(purges.filter(|(_, id, _)| *id == t).count(), usize::from(!together));
    let (_, notices) = w.macs[0].store().replica_notices().unwrap();
    assert_eq!(notices.len(), usize::from(rename && !together));
    w.converge().unwrap();
    for m in &w.macs {
        assert_eq!(m.workspace.items[&t].title, None);
    }
}

#[test]
fn a_rename_dropped_by_a_deletion_does_not_return_with_the_tab_made_again() {
    delete_and_make_again(false, true);
}

#[test]
fn a_tab_deleted_and_made_again_in_one_receive_keeps_its_history() {
    delete_and_make_again(true, false);
}

#[test]
fn a_rename_does_not_reach_a_tab_deleted_and_made_again_in_one_receive() {
    delete_and_make_again(true, true);
}

#[test]
fn edits_of_a_live_tab_survive_an_import_or_an_archive_and_restore_elsewhere() {
    for made_again_before in [false, true] {
        for import in [false, true] {
            for what in 0..3 {
                for delivery in [Delivery::Acknowledged, Delivery::LostRequest] {
                    let mut w = World::new(2);
                    let t = w.macs[0].open_tab("https://mine.test");
                    w.macs[0].open_tab("https://other.test");
                    w.settle().unwrap();
                    let item = w.macs[1].workspace.items[&t].clone();
                    if made_again_before {
                        w.macs[1].edit(|x| x.archive_item(&t).unwrap());
                        w.macs[1].edit(|x| x.delete_archive_item(&t).unwrap());
                        w.settle().unwrap();
                        w.macs[1].edit(|x| put(x, vec![Op::Put(Record::Item(item.clone()))]));
                        w.settle().unwrap();
                    }
                    w.macs[0].edit(|x| match what {
                        0 => x.rename_tab(&t, "kept").unwrap(),
                        1 => x.set_tab_url(&t, "https://kept.test").unwrap(),
                        _ => x.move_item(&t, "home:pinned", 0, false).unwrap(),
                    });
                    if delivery != Delivery::Acknowledged {
                        w.sync_with(0, delivery).unwrap();
                        w.reopen(0);
                    }
                    if import {
                        w.macs[1].edit(|x| put(x, vec![Op::Put(Record::Item(item.clone()))]));
                    } else {
                        w.macs[1].edit(|x| x.archive_item(&t).unwrap());
                        w.send(1);
                        w.macs[1].edit(|x| x.restore_item("w", &t).unwrap());
                    }
                    w.send(1);
                    w.converge().unwrap();
                    for m in &w.macs {
                        let i = &m.workspace.items[&t];
                        let kept = match what {
                            0 => i.title.as_deref() == Some("kept"),
                            1 => matches!(&i.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://kept.test"),
                            _ => i.membership.parent.as_deref() == Some("home:pinned"),
                        };
                        assert!(kept, "made again {made_again_before}, import {import}, edit {what}, {delivery:?}: {i:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_move_dropped_with_its_generation_leaves_the_place_of_the_tab_made_again() {
    let mut w = World::new(2);
    let t = w.macs[0].open_tab("https://mine.test");
    w.macs[0].open_tab("https://other.test");
    w.settle().unwrap();
    let item = w.macs[1].workspace.items[&t].clone();
    w.macs[0].edit(|x| x.move_item(&t, "home:pinned", 0, false).unwrap());
    w.sync_with(0, Delivery::LostRequest).unwrap();
    w.macs[1].edit(|x| x.archive_item(&t).unwrap());
    w.macs[1].edit(|x| x.delete_archive_item(&t).unwrap());
    w.send(1);
    w.macs[1].edit(|x| put(x, vec![Op::Put(Record::Item(item))]));
    w.send(1);
    w.receive(0).unwrap();
    w.converge().unwrap();
    for m in &w.macs {
        assert_eq!(m.workspace.items[&t].membership.parent.as_deref(), Some("home:today"));
    }
    w.assert_both_still_send();
}

#[test]
fn edits_after_an_unsent_undo_survive_the_tab_being_made_again_elsewhere() {
    for reopen in [false, true] {
        let mut w = World::new(2);
        let t = w.macs[0].open_tab("https://mine.test");
        w.macs[0].open_tab("https://other.test");
        w.settle().unwrap();
        let again = |m: &Mac| vec![Op::Put(Record::Item(m.workspace.items[&t].clone()))];
        let (mine, theirs) = (again(&w.macs[0]), again(&w.macs[1]));
        w.macs[0].edit(|x| x.archive_item(&t).unwrap());
        w.macs[0].edit(|x| x.delete_archive_item(&t).unwrap());
        w.macs[0].edit(|x| put(x, mine));
        w.macs[0].edit(|x| x.rename_tab(&t, "after the undo").unwrap());
        if reopen {
            w.reopen(0);
        }
        w.macs[1].edit(|x| x.archive_item(&t).unwrap());
        w.macs[1].edit(|x| x.delete_archive_item(&t).unwrap());
        w.send(1);
        w.macs[1].edit(|x| put(x, theirs));
        w.send(1);
        w.converge().unwrap();
        for m in &w.macs {
            assert_eq!(m.workspace.items[&t].title.as_deref(), Some("after the undo"), "restart {reopen}");
        }
    }
}
