use super::*;
use ararat_core::sync::records::ItemBody;
use serde_json::json;

const SPLIT: &str = "zz-split";
const PANES: [&str; 2] = ["tab-00000", "tab-01000"];

fn import_split(store: &WorkspaceStore) {
    import_split_into(store, 1001, "pin-default", PANES);
    local_split(store, true);
}

fn import_split_into(store: &WorkspaceStore, tabs: usize, pinned: &str, panes: [&str; 2]) {
    let mut data = named(tabs, pinned, &[]);
    let items = data["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
    for item in items.iter_mut().skip(1).step_by(2) {
        if item["id"] == "folder" {
            let children = item["childrenIds"].as_array_mut().unwrap();
            children.retain(|id| !panes.iter().any(|pane| id == pane));
            children.push(json!(SPLIT));
        } else if panes.iter().any(|pane| item["id"] == *pane) {
            item["parentID"] = json!(SPLIT);
        }
    }
    items.extend([json!(SPLIT), json!({"id":SPLIT,"parentID":"folder","title":"Parts",
        "childrenIds":panes,"data":{"splitView":{"layoutOrientation":"horizontal",
        "itemWidthFactors":[panes[0],0.3,panes[1],0.7]}}})]);
    import_data(store, data);
}

fn local_split(store: &WorkspaceStore, present: bool) {
    let local = store.store.replica_local().unwrap();
    assert_eq!(local.items.contains_key(SPLIT), present);
    for id in PANES {
        assert_eq!(local.items.get(id).map(|i| i.membership.parent.as_deref()), present.then_some(Some(SPLIT)));
    }
    if present { assert_eq!(local.items[SPLIT].title.as_deref(), Some("Parts")); }
}

fn shared_split(store: &WorkspaceStore) -> bool {
    let rows = store.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    let item = |id: &str| rows.get(&Key::v1("item", id)).and_then(|e| e.operation.body.as_ref())
        .map(|raw| serde_json::from_slice::<ItemBody>(raw).unwrap());
    let present = item(SPLIT).is_some();
    for id in PANES {
        assert_eq!(item(id).map(|i| i.membership.parent), present.then(|| Some(SPLIT.to_owned())));
    }
    present
}

fn scan(path: &std::path::Path, mac: &Arc<Mac>, group: &SyncGroupAction, present: bool) {
    let store = open(path, mac.clone());
    advance(61_000);
    assert_eq!(drain(&store, mac, group), 0);
    assert_eq!(shared_split(&store), present);
    local_split(&store, present);
}

fn send_one(store: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction) -> bool {
    let m = mac.clone();
    *mac.commit_bodies.lock().unwrap() = Some(vec![]);
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if status == 200 && url.ends_with("/commit") { *m.old_relay.lock().unwrap() = Some(("slot", 503)); }
    }));
    let result = store.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false);
    mac.hook.lock().unwrap().take();
    assert_eq!(mac.old_relay.lock().unwrap().take(), Some(("slot", 503)));
    assert_eq!(mac.commit_bodies.lock().unwrap().take().unwrap().len(), 1);
    match result {
        Ok(cycle) => {
            assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
            assert_eq!(cycle.pending, 0);
            true
        }
        Err(error) => {
            assert!(mac.log.lock().unwrap().last().is_some_and(|(_, _, url, status)| url.ends_with("/slot") && *status == 503), "{error}");
            false
        }
    }
}

fn publish(store: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction, mut check: impl FnMut(bool)) {
    let mut commits = 0;
    let mut seen = false;
    loop {
        advance(61_000);
        let done = send_one(store, mac, group);
        commits += 1;
        let present = shared_split(store);
        eprintln!("commit {commits} split and panes present={present}");
        assert!(!seen || present);
        seen = present;
        check(present);
        if done { break; }
    }
    assert!(commits >= 2 && seen);
    assert_eq!(drain(store, mac, group), 0);
    local_split(store, true);
    assert!(shared_split(store));
}

#[test]
#[ignore]
fn initial_publication() {
    FIXED_TIME.store(true, SeqCst);
    let (a, mac, dir) = populated_workspace(3);
    import_split(&a);
    let backup = dir.join("before").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    publish(&a, &mac, &group, |_| {});
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&peer, &other).unwrap();
    drop((peer.0, b));
    scan(&dir.join("b.sqlite"), &other, &peer.1, true);
}

#[test]
#[ignore]
fn joining_publication() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    import_split(&b);
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&peer, &other).unwrap();
    drop(a);
    publish(&b, &other, &peer.1, |present| scan(&dir.join("a.sqlite"), &mac, &group, present));
}

#[test]
#[ignore]
fn after_arc_import() {
    let (a, mac, dir, group, peer, other) = pair();
    drop(peer.0);
    import_split(&a);
    publish(&a, &mac, &group, |present| scan(&dir.join("b.sqlite"), &other, &peer.1, present));
}

#[test]
#[ignore]
fn pane_added_before_empty_split_cleanup() {
    let (a, mac, _, group, peer, other) = pair();
    let x = gone_tab(&a, "first");
    let pair = a.add_split_pane("w".into(), x.clone(), crate::SplitSide::Right).unwrap();
    gone_tab(&a, "outside");
    for id in [x, pair.pane] { a.archive_item("w".into(), id).unwrap(); }
    converge(&a, &mac, &group, &peer, &other);
    advance_364_days(&a, &mac, &group, &peer, &other);
    advance(2 * 86_400_000);
    assert!(!send_one(&a, &mac, &group));
    let view = a.store.replica_local().unwrap();
    assert!(view.items.contains_key(&pair.split));
    assert!(!view.items.values().any(|i| i.membership.parent.as_ref() == Some(&pair.split)));
    let pane = a.add_split_pane("w".into(), pair.split.clone(), crate::SplitSide::Right).unwrap().pane;
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    assert!(!item_exists(&peer.0, &pair.split));
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&pair.split));
        assert_eq!(view.items[&pane].membership.parent.as_ref(), Some(&view.space_of(&pane).unwrap().today));
        assert_eq!(view.items[&pane].membership.previous_parent.as_ref(), Some(&pair.split));
        assert!(!view.is_archived(&pane));
    }
}

#[test]
#[ignore]
fn split_check_sees_a_pane_only_in_the_shared_rows() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let panes = ["tab-00000", "tab-00001"];
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let shared_parent = |store: &WorkspaceStore, id: &str| {
        let rows = store.store.with_replica(|r| Ok(r.state().winners())).unwrap();
        rows.get(&Key::v1("item", id)).and_then(|e| e.operation.body.as_ref())
            .and_then(|raw| serde_json::from_slice::<ItemBody>(raw).unwrap().membership.parent)
    };
    let only_shared = |store: &WorkspaceStore, id: &str| {
        let view = store.store.replica_local().unwrap();
        assert_ne!(view.items[id].membership.parent.as_deref(), Some(SPLIT));
        assert_eq!(shared_parent(store, id).as_deref(), Some(SPLIT));
        assert!(!view.is_archived(id));
    };
    import_split_into(&a, 3, "pin-named", panes);
    sync();
    let late = b.add_split_pane(w(), SPLIT.into(), crate::SplitSide::Right).unwrap().pane;
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    import_split_into(&a, 3, "pin-default", panes);
    sync();
    for store in [&a, b] { only_shared(store, &late); }
    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    a.show_space(w(), "default".into()).unwrap();
    for id in panes.iter().chain([&SPLIT]) { a.archive_item(w(), (*id).into()).unwrap(); }
    recorded(&mut losses, "A", &a, true, |_| {});
    recorded(&mut losses, "A", &a, false, |a| { a.restore_item(w(), SPLIT.into(), None).unwrap(); });
    for _ in 0..3 {
        advance(61_000);
        assert_eq!(losses.drain("A", &a, &mac, &group), 0);
    }
    sync();
    for store in [&a, b] {
        only_shared(store, &late);
        assert!(!panes.iter().any(|id| item_exists(store, id)));
        assert!(shared_parent(store, SPLIT).is_some());
    }
}
