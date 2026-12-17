mod sync_support;
mod sync_world;
use ararat_core::model::{ItemKind, Lifecycle};
use sync_world::*;
fn edit(m: &mut Mac, t: &str, k: u64) {
    m.edit(|w| {
        match k {
            0 => w.rename_tab(t, "mine"),
            1 => w.set_tab_url(t, "https://new.test"),
            2 => w.move_item(t, "home:pinned", 0, false),
            _ => w.archive_item(t),
        }
        .unwrap()
    });
}
fn kept(m: &Mac, t: &str, k: u64) -> bool {
    let i = &m.workspace.items[t];
    match k {
        0 => i.title.as_deref() == Some("mine"),
        1 => matches!(&i.kind,ItemKind::Tab{url,..} if url=="https://new.test"),
        2 => i.membership.parent.as_deref() == Some("home:pinned"),
        _ => matches!(i.lifecycle, Lifecycle::Archived),
    }
}
fn run(a: u64, k: u64, step: u64) -> bool {
    let (mut w, t) = World::with_shared_tab();
    let a = a as usize;
    let b = 1 - a;
    edit(&mut w.macs[a], &t, k);
    match step {
        0 => {}
        1 => assert!(w.sync_with(a, Delivery::LostRequest).unwrap()),
        2 => assert!(w.sync_with(a, Delivery::LostReceipt).unwrap()),
        3 => assert!(w.sync(a).unwrap()),
        _ => w.receive(a).unwrap(),
    }
    let at = w.clock;
    w.wait_past_the_activity_interval();
    let other = if k == 1 { 2 } else { 1 };
    edit(&mut w.macs[b], &t, other);
    w.send(b);
    if step == 4 {
        let m = &w.macs[a];
        assert!(
            m.store()
                .seal_sync(w.relay.epoch.clone(), zeroize::Zeroizing::new(m.seed), at)
                .unwrap()
                .is_some()
        );
        w.reopen(a);
    }
    w.converge().unwrap();
    for m in &w.macs {
        assert!(
            kept(m, &t, other),
            "{a} {k} {step} {:?}",
            m.workspace.items[&t]
        );
    }
    assert_eq!(kept(&w.macs[a], &t, k), kept(&w.macs[b], &t, k));
    kept(&w.macs[a], &t, k)
}
#[test]
fn signed_edits_survive_a_lost_request() {
    for k in 0..4 {
        let ok = run(0, k, 1);
        eprintln!("{k} kept {ok}");
        assert!(ok);
    }
}
#[test]
fn both_edits_survive_120_runs() {
    for seed in [57u64, 58, 59] {
        let mut s = seed;
        let mut draw = |n| {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
            (s >> 32) % n
        };
        let mut count = [0; 5];
        let mut loss = [0; 5];
        for _ in 0..40 {
            let (a, k, step) = (draw(2), draw(4), draw(5));
            count[step as usize] += 1;
            if !run(a, k, step) {
                loss[step as usize] += 1;
            }
        }
        eprintln!("{seed} {count:?} {loss:?}");
        assert_eq!(loss, [0; 5]);
    }
}
#[test]
fn late_signature_keeps_the_peer_url() {
    let (mut w, t) = World::with_shared_tab();
    edit(&mut w.macs[0], &t, 0);
    w.receive(0).unwrap();
    edit(&mut w.macs[1], &t, 1);
    w.sync_with(1, Delivery::LostRequest).unwrap();
    w.upload(0, Delivery::Acknowledged).unwrap();
    w.send(0);
    assert!(kept(&w.macs[0], &t, 0));
    w.converge().unwrap();
    check(&w, &t, &[0, 1]);
}
#[test]
fn undo_rename_keeps_the_peer_url() {
    let (mut w, t) = World::with_shared_tab();
    edit(&mut w.macs[0], &t, 0);
    w.sync_with(0, Delivery::LostRequest).unwrap();
    w.macs[0].edit(|ws| ws.rename_tab(&t, "").unwrap());
    edit(&mut w.macs[1], &t, 1);
    w.send(1);
    w.reopen(0);
    w.converge().unwrap();
    assert!(w.macs[0].workspace.items[&t].title.is_none());
    assert!(kept(&w.macs[0], &t, 1));
}
#[test]
fn deletion_beats_a_concurrent_edit() {
    for selected in [true, false] {
        let (mut w, t) = World::with_shared_tab();
        if !selected {
            w.macs[0].open_tab("https://other.test");
            w.settle().unwrap();
        }
        edit(&mut w.macs[0], &t, 0);
        w.sync_with(0, Delivery::LostRequest).unwrap();
        edit(&mut w.macs[1], &t, 3);
        w.macs[1].edit(|ws| ws.delete_archive_item(&t).unwrap());
        w.send(1);
        w.converge().unwrap();
        assert!(!w.macs[0].workspace.items.contains_key(&t));
        for m in &w.macs {
            assert!(!m.workspace.items.contains_key(&t));
            let s = m.store().sync_state().unwrap();
            let bytes = ararat_core::sync::wire::encode(&s.snapshot_value(None));
            let mut needle = t.as_bytes().to_vec();
            needle.extend_from_slice(b"cputF\"mine\"");
            assert!(!bytes.windows(needle.len()).any(|b| b == needle));
            assert_eq!(bytes.windows(6).any(|b| b == b"\"mine\""), selected);
        }
    }
}
#[test]
fn three_macs_keep_independent_changes() {
    let mut w = World::new(3);
    let t = w.macs[0].open_tab("https://shared.test");
    w.settle().unwrap();
    for i in 0..3 {
        edit(&mut w.macs[i], &t, i as u64);
        w.sync_with(i, Delivery::LostRequest).unwrap();
    }
    let n = w.relay.logs.len();
    w.converge().unwrap();
    let kept: Vec<_> = (0..3).map(|k| kept(&w.macs[0], &t, k)).collect();
    eprintln!("three {kept:?}, logs {}", w.relay.logs.len() - n);
    check(&w, &t, &[0, 1, 2]);
    let n = w.relay.logs.len();
    w.converge().unwrap();
    assert_eq!(w.relay.logs.len(), n);
}
fn check(w: &World, t: &str, ks: &[u64]) {
    for m in &w.macs {
        for k in ks {
            assert!(kept(m, t, *k))
        }
    }
}
#[test]
fn both_arrival_orders_keep_both_changes() {
    for first in 0..2 {
        let (mut w, t) = World::with_shared_tab();
        for i in 0..2 {
            edit(&mut w.macs[i], &t, i as u64);
            assert!(w.sync_with(i, Delivery::LostRequest).unwrap());
        }
        w.send(first);
        assert!(kept(&w.macs[first], &t, first as u64));
        w.reopen(1 - first);
        w.converge().unwrap();
        check(&w, &t, &[0, 1]);
    }
}
#[test]
fn page_visits_keep_concurrent_edits() {
    use ararat_core::model::{Op, Record};
    for first in 0..3 {
        let mut w = World::new(3);
        let t = w.macs[0].open_tab("https://shared.test");
        w.settle().unwrap();
        for i in 0..3 {
            if i != 1 {
                edit(&mut w.macs[i], &t, i as u64)
            } else {
                w.macs[i].edit(|ws| {
                    let mut ops = vec![];
                    for (url, title) in [
                        ("https://mid.test", "M"),
                        ("https://new.test", "N"),
                        ("https://new.test", "final"),
                    ] {
                        let mut item = ws.items[&t].clone();
                        item.kind = ItemKind::Tab {
                            url: url.into(),
                            saved_title: Some(title.into()),
                        };
                        let op = Op::Put(Record::Item(item));
                        ws.apply(&op);
                        ops.push(op);
                    }
                    assert_eq!(ops.len(), 3);
                    ops
                });
            }
            assert!(w.sync_with(i, Delivery::LostRequest).unwrap());
        }
        w.send(first);
        w.converge().unwrap();
        check(&w, &t, &[0, 1, 2]);
        for m in &w.macs {
            assert!(
                matches!(&m.workspace.items[&t].kind,ItemKind::Tab{saved_title:Some(s),..} if s=="final")
            )
        }
    }
}
#[test]
fn p7_signed_url_survives_a_concurrent_move() {
    assert!(run(0, 1, 1));
}

#[test]
fn signed_space_rule_and_settings_survive_a_checkpoint() {
    use ararat_core::{
        model::{Profile, Theme},
        routing::{Destination, SpaceTarget},
    };
    for first in 0..3 {
        let mut world = World::new(3);
        let recent = Destination::Space(SpaceTarget::MostRecent);
        let little = Destination::LittleWindow(Profile::Default);
        world.macs[0].edit(|ws| ws.create_space("w", "trip", "Trip").unwrap());
        for id in ["shared", "second"] {
            world.macs[0].edit(|ws| {
                let mut r = rule(ws, id.into(), &recent);
                r.conditions[0].text = format!("{id}.test");
                ws.add_rule(r).unwrap()
            });
        }
        world.settle().unwrap();
        world.macs[0].edit(|ws| {
            let mut ops = ws.rename_space("home", "House").unwrap();
            let mut r = ws.routing_rules["shared"].rule.clone();
            r.destination = little.clone();
            ops.extend(ws.edit_rule(r).unwrap());
            ops.extend(ws.set_theme(Theme::Dark));
            ops
        });
        world.macs[1].edit(|ws| {
            let mut ops = ws.set_space_icon("home", Some("H".into())).unwrap();
            let mut r = ws.routing_rules["shared"].rule.clone();
            r.conditions[0].text = "new.test".into();
            ops.extend(ws.edit_rule(r).unwrap());
            ops.extend(ws.set_tooltips_shown(false));
            ops
        });
        world.macs[2].edit(|ws| {
            let mut ops = ws.move_space("home", 1).unwrap();
            ops.extend(ws.move_rule("shared", 1).unwrap());
            ops.extend(ws.set_warn_before_quitting(false));
            ops
        });
        let order = world.macs[2].workspace.routing_rules["shared"]
            .order
            .clone();
        for i in 0..3 {
            assert!(world.sync_with(i, Delivery::LostRequest).unwrap());
        }
        world.send(first);
        world
            .checkpoint(first, &world.macs[first].store().sync_state().unwrap())
            .unwrap();
        world.converge().unwrap();
        for mac in &world.macs {
            let ws = &mac.workspace;
            let r = &ws.routing_rules["shared"];
            assert_eq!(r.order, order);
            assert_eq!(r.rule.conditions[0].text, "new.test");
            assert_eq!(r.rule.destination, little);
            assert_eq!(ws.spaces[1].id, "home");
            assert_eq!(ws.spaces[1].title, "House");
            assert_eq!(ws.spaces[1].icon.as_deref(), Some("H"));
            assert_eq!(ws.settings.theme, Theme::Dark);
            assert!(!ws.settings.tooltips_shown);
            assert!(!ws.settings.warn_before_quitting);
        }
    }
}

#[test]
fn old_edit_after_restore() {
    for mode in 0..3 {
        use ararat_core::model::{Op, Record};
        let (mut world, t) = World::with_shared_tab();
        world.macs[0].open_tab("https://other.test");
        world.settle().unwrap();
        edit(&mut world.macs[0], &t, 0);
        world.clock += 120_000;
        if mode != 1 {
            assert!(world.sync_with(0, Delivery::LostRequest).unwrap());
        }
        world.clock -= 120_000;
        let item = world.macs[1].workspace.items[&t].clone();
        edit(&mut world.macs[1], &t, 3);
        world.macs[1].edit(|ws| ws.delete_archive_item(&t).unwrap());
        world.send(1);
        world.macs[1].edit(|ws| {
            let ops = vec![
                Op::Put(Record::Item(item)),
                Op::Put(Record::LastSelected {
                    item: t.clone(),
                    at: START,
                }),
            ];
            for op in &ops {
                ws.apply(op);
            }
            ops
        });
        world.send(1);
        if mode == 2 {
            checkpoint(&mut world);
        }
        world.reopen(0);
        world.clock += 120_000;
        world.converge().unwrap();
        for mac in &world.macs {
            assert!(mac.workspace.items[&t].title.is_none());
        }
    }
}
