use ararat_core::model::Theme;

use crate::sync_world::*;

#[test]
#[ignore = "set KEEP to the folder of saved stops"]
fn saved_stops_recover() {
    let keep = std::env::var_os("KEEP").unwrap();
    let (mut recovered, mut stuck) = (0, Vec::new());
    for entry in std::fs::read_dir(keep).unwrap() {
        let directory = entry.unwrap().path();
        match World::restore(&directory).converge() {
            Ok(()) => recovered += 1,
            Err(stop) => stuck.push(format!("{}: {stop:?}", directory.display())),
        }
    }
    eprintln!("{recovered} recovered, {} did not", stuck.len());
    assert!(stuck.is_empty(), "{}", stuck.join("\n"));
}
#[test]
fn a_long_title_does_not_block_other_edits_and_shortening_sends_it() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| w.rename_tab(&tab, &"x".repeat(1_049_000)).unwrap());
    world.macs[0].edit(|w| w.set_theme(Theme::Dark));
    world.settle().unwrap();
    assert_eq!(world.macs[1].workspace.settings.theme, Theme::Dark);
    assert_eq!(world.macs[0].store().sync_pending().unwrap().oversized, 1);
    world.reopen(0);
    world.macs[0].edit(|w| w.rename_tab(&tab, "short").unwrap());
    world.converge().unwrap();
    assert_eq!(
        world.macs[1].workspace.items[&tab].title.as_deref(),
        Some("short")
    );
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
    assert!(!world.macs[1].workspace.items.contains_key("child"));
    let pending = world.macs[0].store().sync_pending().unwrap();
    assert_eq!((pending.oversized, pending.dependent), (1, 4));
    assert_eq!(pending.examples.len(), 4);
    assert!(pending.examples[0].contains("Home › "));
    assert!(pending.examples[1].contains("Waiting for an item"));
    world.macs[0].edit(|w| w.rename_folder("big", "Small").unwrap());
    world.converge().unwrap();
    assert_eq!(
        world.macs[1].workspace.items["child"]
            .membership
            .parent
            .as_deref(),
        Some("big")
    );
}

#[test]
fn shortening_an_address_releases_the_tab_and_its_activity() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab(&format!("https://big.test/{}", "x".repeat(1_049_000)));
    let other = world.macs[0].open_tab("https://small.test");
    world.settle().unwrap();
    let pending = world.macs[0].store().sync_pending().unwrap();
    assert_eq!((pending.oversized, pending.dependent), (1, 1));
    assert!(pending.examples[0].contains("https://big.test/"));
    assert!(pending.examples[0].len() < 256);
    assert!(pending.examples[1].contains("Activity for https://big.test/"));
    assert!(world.macs[1].workspace.items.contains_key(&other));
    assert!(!world.macs[1].workspace.items.contains_key(&tab));
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    world.converge().unwrap();
    assert!(world.macs[1].workspace.last_selected.contains_key(&tab));
}

#[test]
fn retrying_a_held_address_does_not_advance_the_writer() {
    let mut world = World::new(2);
    let tab = world.macs[0].open_tab(&format!("https://big.test/{}", "a".repeat(1_049_000)));
    assert!(!world.upload(0, Delivery::Acknowledged).unwrap());
    let pins = world.macs[0].store().independent_pins().unwrap();
    assert!(!world.upload(0, Delivery::Acknowledged).unwrap());
    assert_eq!(world.macs[0].store().independent_pins().unwrap(), pins);
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://short.test").unwrap());
    assert!(world.upload(0, Delivery::Acknowledged).unwrap());
    world.converge().unwrap();
    assert!(world.macs[1].workspace.items.contains_key(&tab));
}

