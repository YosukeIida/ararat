mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{import, model::{Op, Workspace}};
use sync_world::*;

fn sidebar() -> Workspace {
    import::arc_sidebar(
        include_str!("fixtures/arc-sidebar-synthetic.json"), None, None, None, None, None,
    ).unwrap().0
}

fn bring(x: &mut Workspace) -> Vec<Op> {
    let mut imported = sidebar();
    imported.profile_names.clear();
    let mut ops = x.register_profile_bindings(vec!["Profile 1".into()], false).unwrap();
    ops.extend(import::bind_imported_items(x, &mut imported));
    let more = imported.to_ops();
    for op in &more { x.apply(op); }
    ops.extend(more);
    ops
}

#[test]
fn reimport_waits_for_the_server_to_collect_the_deletion_then_sends() {
    use ararat_core::{storage::StoreError, sync::{transport::{Request, Response, Transport}, wire::*}};
    use local_state::{LocalState, archive_client, commit_fields, retry, tuple};

    struct Relay<'a> {
        inner: &'a LocalState,
        deletion: Value,
        collected: bool,
        acks: std::cell::RefCell<Vec<Value>>,
    }
    impl Transport for Relay<'_> {
        fn execute(&self, request: Request) -> Result<Response, StoreError> {
            let head = &tuple::<2>(&tuple::<2>(&self.deletion)[0])[1];
            let revision = &tuple::<7>(&tuple::<2>(head)[0])[1];
            if request.url.ends_with("/ack") {
                let ack = decode(&request.body, LOG_LIMIT)?;
                let row = if ack.is_null() { Value::Null } else {
                    self.acks.borrow_mut().push(tuple::<5>(&tuple::<2>(&ack)[0])[2].clone());
                    let time = tuple::<5>(&tuple::<2>(&ack)[0])[4].clone();
                    array([ack.clone(), ack, time])
                };
                return Ok(Response { status: 200, body: encode(&array([row, array([revision.clone(), head.clone()])])) });
            }
            if request.url.ends_with("/commit") && !self.collected {
                let commit = decode(&request.body, LOG_LIMIT)?;
                for read in commit_fields(&commit)[4].as_array().unwrap() {
                    let [id, old, _] = tuple(read);
                    if old.is_null() && commit_fields(&self.deletion)[5].as_array().unwrap().iter().any(|w| {
                        let [key, desc] = tuple(w);
                        key == id && tuple::<4>(desc)[3] == Value::Bool(true)
                    }) {
                        return Ok(retry(400, Value::Null));
                    }
                }
            }
            let slot = request.url.ends_with("/slot");
            let mut response = self.inner.execute(request)?;
            if slot && self.collected {
                let mut reply = decode(&response.body, LOG_LIMIT)?;
                reply.as_array_mut().unwrap()[2] = revision.clone();
                response.body = encode(&reply);
            }
            Ok(response)
        }
    }
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    world.settle().unwrap();
    world.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
    world.send(0);
    let deletion = world.relay.commits.borrow().last().unwrap().clone();
    let mut relay = Relay { inner: &world.relay, deletion, collected: false, acks: Default::default() };
    let sync = |mac: &Mac, relay: &Relay| mac.store().with_replica(|r| {
        let client = archive_client(relay, mac.seed);
        r.periodic_sync(&client, &CONTENT, &CONTENT, world.clock / 1000, 128, &mac.workspace).sync
    });
    sync(&world.macs[0], &relay).unwrap();
    let tab = world.macs[0].open_tab("https://unrelated.test");
    sync(&world.macs[0], &relay).unwrap();
    world.macs[0].edit(bring);
    assert_eq!(sync(&world.macs[0], &relay).unwrap_err().0, "Waiting for deletion collection");
    assert_eq!(world.macs[0].store().replica_pending().unwrap().sealed, 0);
    let late = world.macs[0].open_tab("https://edited-while-waiting.test");
    relay.acks.borrow_mut().clear();
    for tick in 1..=8 {
        let result = world.macs[0].store().with_replica(|r| {
            let client = archive_client(&relay, world.macs[0].seed);
            r.periodic_sync(&client, &CONTENT, &CONTENT, world.clock / 1000 + tick * 15, 128, &world.macs[0].workspace).sync
        });
        assert!(match result { Err(e) => e.0 == "Waiting for deletion collection", Ok(p) => matches!(p, ararat_core::sync::replica::Progress::Wait(_)) });
    }
    let head = &tuple::<2>(&tuple::<2>(&relay.deletion)[0])[1];
    let deleted = tuple::<7>(&tuple::<2>(head)[0])[1].as_integer().unwrap();
    assert!(!relay.acks.borrow().is_empty());
    assert!(relay.acks.borrow().iter().all(|position| position.as_integer().unwrap() >= deleted));
    relay.collected = true;
    sync(&world.macs[0], &relay).unwrap();
    world.converge().unwrap();
    assert!(world.macs[1].workspace.items.contains_key(&tab) && world.macs[1].workspace.items.contains_key(&late));
    assert_eq!(world.macs[1].workspace.items["tab-spec"].membership.parent.as_deref(), Some("folder-docs"));
}

fn check(name: &str, paced: bool, children: &[(&str, &str)], change: impl Fn(&mut World)) -> Vec<String> {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    world.settle().unwrap();
    change(&mut world);
    world.macs[0].edit(bring);
    for (id, parent) in children {
        assert_eq!(world.macs[0].workspace.items[*id].membership.parent.as_deref(), Some(*parent), "{name}");
    }
    if paced { world.macs[0].store().with_replica(|r| r.schedule(world.clock / 1000, false)).unwrap(); }
    let end = world.converge();
    let mut lost = Vec::new();
    if let Err(stop) = end { lost.push(format!("{name} paced={paced}: {stop:?}")); }
    for (n, mac) in world.macs.iter().enumerate() {
        for (id, parent) in children {
            let got = mac.workspace.items.get(*id).and_then(|i| i.membership.parent.as_deref());
            if got != Some(*parent) { lost.push(format!("{name} paced={paced} mac{n}: {id} is in {got:?}, not {parent}")); }
        }
    }
    lost
}

#[test]
fn importing_arc_again_after_removing_a_folder_or_split_keeps_its_children() {
    let folder = [("folder-docs", "pin-work"), ("tab-spec", "folder-docs")];
    let split = [("split-1", "pin-work"), ("tab-a", "split-1"), ("tab-b", "split-1")];
    let mut lost = Vec::new();
    for paced in [false, true] {
        lost.extend(check("delete folder", paced, &folder, |w| w.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap())));
        lost.extend(check("move out, delete folder", paced, &folder, |w| {
            w.macs[0].edit(|x| x.move_item("tab-spec", "today-work", 0, false).unwrap());
            w.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
        }));
        lost.extend(check("separate pane", paced, &split, |w| w.macs[0].edit(|x| x.separate_pane("tab-a").unwrap())));
        lost.extend(check("delete space", paced, &[folder.as_slice(), &split].concat(), |w| w.macs[0].edit(|x| x.delete_space("space-work").unwrap())));
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

#[test]
fn a_peer_tab_in_a_folder_deleted_and_imported_again_is_shown_where_it_is_shared() {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    let tab = world.macs[0].open_tab("https://tab.test");
    world.settle().unwrap();
    world.macs[0].edit(|x| x.delete_folder("folder-docs").unwrap());
    world.macs[0].edit(bring);
    world.macs[1].edit(|x| x.move_item(&tab, "folder-docs", 0, false).unwrap());
    world.send(1);
    world.sync_with(0, Delivery::LostRequest).unwrap();
    world.reopen(0);
    let before = places(&world.macs[0].workspace)[&tab].clone();
    world.converge().unwrap();
    let after: Vec<_> = world.macs.iter().map(|m| places(&m.workspace)[&tab].clone()).collect();

    assert_eq!(after, [before.clone(), before]);
}

#[test]
fn receiving_before_import_detects_the_first_macs_renamed_and_moved_tab() {
    let mut world = World::new(2);
    world.macs[0].edit(bring);
    world.send(0);
    world.macs[0].edit(|x| x.rename_tab("tab-spec", "Edited").unwrap());
    world.macs[0].edit(|x| x.move_item("tab-spec", "pin-work", 0, false).unwrap());
    world.send(0);
    let arc = sidebar();
    assert!(!import::overlaps(&world.macs[1].workspace, &arc));
    world.send(1);
    assert!(import::overlaps(&world.macs[1].workspace, &arc));
    world.converge().unwrap();
    for mac in &world.macs {
        let tab = &mac.workspace.items["tab-spec"];
        assert_eq!((tab.display_title(), tab.membership.parent.as_deref()), ("Edited", Some("pin-work")));
    }
}
