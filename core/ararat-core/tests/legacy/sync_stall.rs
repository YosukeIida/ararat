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
