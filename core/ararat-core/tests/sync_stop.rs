mod sync_support;
mod sync_world;

use ararat_core::model::*;
use sync_world::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Archive,
    Restore,
    Delete,
    Move,
    Space,
    Retire,
    Clear,
}
use Action::*;

const ACTIONS: [Action; 7] = [Archive, Restore, Delete, Move, Space, Retire, Clear];

#[derive(Clone, Copy, Debug)]
enum Shape {
    Tab,
    Folder,
    Pane,
}

fn start(shape: Shape) -> (World, Id) {
    let mut w = World::new(2);
    let m = &mut w.macs[0];
    for id in ["work", "next"] {
        m.edit(|x| {
            let ops = x.create_space_in_profile_ops(id, id, SECOND).unwrap();
            for op in &ops {
                x.apply(op);
            }
            ops
        });
    }
    m.edit(|x| x.show_space("w", "work").unwrap());
    let tab = m.open_tab("https://shared.test/");
    match shape {
        Shape::Tab => {}
        Shape::Folder => m.edit(|x| {
            x.create_folder("f", "F", "work:pinned", 0, std::slice::from_ref(&tab))
                .unwrap()
        }),
        Shape::Pane => {
            let other = m.open_tab("https://other.test/");
            m.edit(|x| x.make_split(&tab, &other, SplitSide::Right).unwrap().0);
        }
    }
    m.edit(|x| x.show_space("w", "home").unwrap());
    w.converge().unwrap();
    (w, tab)
}

fn act(w: &mut World, i: usize, tab: &str, action: Action) -> bool {
    let mac = &mut w.macs[i];
    let x = &mut mac.workspace;
    let root = x.outermost_split(tab).unwrap_or_else(|| tab.to_owned());
    let archived = x.is_archived(&root);
    let ops = match action {
        Archive if !archived && x.items.contains_key(tab) => x.archive_item(&root),
        Restore if archived => {
            let directory = x.item_profile_is_retired(&root).then_some("Default");
            x.restore_item_in_profile("w", &root, directory)
        }
        Delete if archived => x.delete_archive_item(&root),
        Move if !archived && x.items.contains_key(tab) => x.move_item(tab, "next:today", 0, false),
        Space if x.spaces.iter().any(|s| s.id == "work") => x.delete_space("work"),
        Retire if x.profile_bindings.contains_key(SECOND) => {
            w.delete_second_profile(i).unwrap();
            return true;
        }
        Clear if archived => {
            let profile = mac.workspace.archive_display_profile(&root);
            let ids = mac
                .store()
                .sync_clear_preview(mac.workspace.clone(), profile.as_ref())
                .unwrap();
            if !ids.contains(&root) {
                return false;
            }
            if let Some(next) = mac.store().confirm_clear(ids).unwrap() {
                mac.workspace = next;
            }
            return true;
        }
        _ => return false,
    };
    let Ok(ops) = ops else {
        return false;
    };
    mac.store().write_confirmed(ops).unwrap();
    true
}

#[derive(Clone, Copy, Debug)]
enum Timing {
    Pending,
    Unsent,
    Partial,
    Signed,
    Received,
    Together,
    Reverse,
    Serial,
}

fn needs_archive(a: Action) -> bool {
    matches!(a, Restore | Delete | Clear)
}

fn run(
    shape: Shape,
    a: Action,
    b: Action,
    timing: Timing,
    third: Option<(usize, Action)>,
) -> Result<bool, Stop> {
    let (mut w, tab) = start(shape);
    let initial = if matches!(timing, Timing::Serial) {
        a
    } else {
        b
    };
    if needs_archive(initial) {
        assert!(act(&mut w, 0, &tab, Archive));
        w.converge()?;
    }
    if needs_archive(a) != needs_archive(initial) {
        assert!(act(
            &mut w,
            0,
            &tab,
            if needs_archive(a) { Archive } else { Restore }
        ));
        w.send(0);
    }
    assert!(act(&mut w, 0, &tab, a));
    w.reopen(0);
    if matches!(timing, Timing::Serial) {
        w.send(0);
        w.reopen(0);
        w.receive(1)?;
        w.reopen(1);
    }
    if matches!(timing, Timing::Partial) {
        w.macs[1].open_tab("https://ahead.test/");
        w.reopen(1);
    }
    if !act(&mut w, 1, &tab, b) {
        assert!(matches!(timing, Timing::Serial));
        return Ok(false);
    }
    w.reopen(1);
    match timing {
        Timing::Pending | Timing::Serial => {}
        Timing::Unsent | Timing::Signed | Timing::Partial => {
            w.send(0);
            w.reopen(0);
            if matches!(timing, Timing::Partial) {
                w.sync(1)?;
            } else {
                w.receive(1)?;
            }
            w.reopen(1);
            if matches!(timing, Timing::Signed) {
                w.upload(1, Delivery::Acknowledged)?;
                w.reopen(1);
            }
        }
        Timing::Together | Timing::Reverse => {
            let order = if matches!(timing, Timing::Together) {
                [0, 1]
            } else {
                [1, 0]
            };
            for i in order {
                w.clock += 1000;
                w.upload(i, Delivery::Acknowledged)?;
                w.reopen(i);
            }
        }
        Timing::Received => {
            w.converge()?;
            for i in 0..2 {
                w.reopen(i);
            }
        }
    }
    if let Some((i, action)) = third {
        if !act(&mut w, i, &tab, action) {
            return Ok(false);
        }
        w.reopen(i);
    }
    w.converge()?;
    for i in 0..2 {
        w.reopen(i);
        if let Some(next) = w.macs[i]
            .store()
            .sync_advance_clear()
            .map_err(at("clear"))?
        {
            w.macs[i].workspace = next;
        }
    }
    w.converge()?;
    for mac in &w.macs {
        assert!(mac.store().sync_pending().unwrap().reviews.is_empty());
    }
    Ok(true)
}

fn sweep(timing: Timing) {
    let start = std::time::Instant::now();
    let (mut pairs, mut triples, mut skipped, mut failed) = (0, 0, 0, 0);
    for shape in [Shape::Tab, Shape::Folder, Shape::Pane] {
        for a in ACTIONS {
            for b in ACTIONS {
                let follow = (0..2).flat_map(|i| ACTIONS.map(|c| Some((i, c))));
                for third in std::iter::once(None).chain(follow) {
                    let result = std::panic::catch_unwind(|| run(shape, a, b, timing, third));
                    match result {
                        Ok(Ok(false)) => skipped += 1,
                        Ok(Ok(true)) if third.is_some() => triples += 1,
                        Ok(Ok(true)) => pairs += 1,
                        _ => {
                            eprintln!("FAIL {timing:?} {shape:?} {a:?} {b:?} {third:?} {result:?}");
                            failed += 1;
                            if third.is_none() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        eprintln!(
            "{timing:?} through {shape:?}: {pairs} pairs, {triples} triples, {skipped} unavailable, {failed} failed in {:?}",
            start.elapsed()
        );
    }
    assert_eq!(failed, 0);
    if !matches!(timing, Timing::Serial) {
        assert_eq!(pairs, 147);
    }
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn unsent() {
    sweep(Timing::Unsent);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn signed() {
    sweep(Timing::Signed);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn received() {
    sweep(Timing::Received);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn together() {
    sweep(Timing::Together);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn pending() {
    sweep(Timing::Pending);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn serial() {
    sweep(Timing::Serial);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn partial() {
    sweep(Timing::Partial);
}

#[test]
#[ignore = "exhaustive two-Mac restart sweep"]
fn reverse() {
    sweep(Timing::Reverse);
}

#[test]
fn restore_arriving_while_an_archive_is_queued_or_signed() {
    for action in [Archive, Space] {
        for signed in [None, Some((0, 0)), Some((0, 1)), Some((1, 0)), Some((1, 1))] {
            for restart in [false, true] {
                let (mut w, tab) = start(Shape::Tab);
                let other = w.macs[0].open_tab("https://other.test/");
                w.converge().unwrap();
                assert!(act(&mut w, 0, &tab, action));
                w.send(0);
                if signed.is_none() {
                    w.macs[1].edit(|x| x.rename_tab(&other, "Renamed").unwrap());
                }
                assert!(act(&mut w, 1, &tab, action));
                if signed.is_none() {
                    w.sync(1).unwrap();
                    assert!(w.macs[1].store().sync_pending().unwrap().queued > 0);
                } else {
                    w.receive(1).unwrap();
                }
                assert!(act(&mut w, 0, &tab, Restore));
                if let Some((first, arrival)) = signed {
                    for i in [first, 1 - first] {
                        w.clock += 1_000;
                        let m = &w.macs[i];
                        let log = m.store().seal_sync(
                            w.relay.epoch.clone(),
                            zeroize::Zeroizing::new(m.seed),
                            w.clock,
                        );
                        assert!(log.unwrap().is_some());
                    }
                    assert!(w.upload(arrival, Delivery::Acknowledged).unwrap());
                    w.receive(arrival).unwrap();
                    if restart {
                        w.reopen(1 - arrival);
                    }
                    assert!(w.upload(1 - arrival, Delivery::Acknowledged).unwrap());
                } else {
                    w.send(0);
                }
                if restart {
                    w.reopen(1);
                }
                w.sync(1).unwrap();
                w.converge().unwrap();
                for i in 0..2 {
                    w.reopen(i);
                    assert!(w.macs[i].store().sync_pending().unwrap().reviews.is_empty());
                    assert_eq!(
                        w.macs[i].workspace.is_archived(&tab),
                        signed.is_none_or(|(first, _)| first == 0)
                    );
                }
                w.assert_both_still_send();
            }
        }
    }
}

#[test]
fn changing_space_identity_is_refused_before_it_can_block_sync() {
    let mut w = World::new(2);
    let mut changed = w.macs[0]
        .workspace
        .spaces
        .iter()
        .find(|s| s.id == "home")
        .unwrap()
        .clone();
    std::mem::swap(&mut changed.today, &mut changed.pinned);
    let result = w.macs[0]
        .store()
        .write_confirmed(vec![Op::Put(Record::Space(changed))]);
    assert_eq!(result.unwrap_err().0, "Cannot change entity identity");
    w.reopen(0);
    w.assert_both_still_send();
}
