mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::model::ItemKind;
use sync_world::*;

#[test]
fn prolonged_outage_keeps_edits_across_quit_and_recovers_on_the_same_connection() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| w.set_tab_url(&tab, "https://first.test").unwrap());
    let created = world.macs[0].open_tab("https://created.test");
    world.macs[1].edit(|w| w.rename_tab(&tab, "Other").unwrap());
    world.send(1);
    world.clock += 40 * 24 * 60 * 60 * 1000;
    world.set_clocks();
    world.receive(0).unwrap();
    world.converge().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Other"));
        assert!(
            matches!(&mac.workspace.items[&tab].kind, ItemKind::Tab { url, .. } if url == "https://first.test")
        );
        assert!(mac.workspace.items.contains_key(&created));
    }
    let before = world.macs[0].local();
    world.reopen(0);
    world.converge().unwrap();
    assert_eq!(world.macs[0].local(), before);
}
