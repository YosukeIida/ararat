use crate::sync_world::*;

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
