use super::*;
use ararat_core::model::Kind;
use ararat_core::sync::records::{ItemBody, ItemBodyKind};

pub(super) fn assert_populated(store: &WorkspaceStore) {
    let local = store.store.replica_local().unwrap();
    let rows = store.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    let shared = rows.iter().filter(|(key, _)| key.kind == "item")
        .filter_map(|(key, e)| Some((&key.id, serde_json::from_slice::<ItemBody>(e.operation.body.as_ref()?).unwrap())))
        .collect::<Vec<_>>();
    let parents = local.items.values().filter_map(|i| i.membership.parent.as_ref()).collect::<std::collections::HashSet<_>>();
    let shared_parents = shared.iter().filter_map(|(_, i)| i.membership.parent.as_ref()).collect::<std::collections::HashSet<_>>();
    let here: Vec<_> = local.items.values().filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Split { .. })
        && !parents.contains(&i.id)).map(|i| &i.id).collect();
    let there: Vec<_> = shared.iter().filter(|(id, i)| matches!(i.kind, ItemBodyKind::Split { .. })
        && !shared_parents.contains(*id)).map(|(id, _)| id).collect();
    assert!(here.is_empty() && there.is_empty(), "empty splits local={here:?} shared={there:?}");
}

fn gone(store: &WorkspaceStore, split: &str) {
    assert_populated(store);
    let local = store.store.replica_local().unwrap();
    let rows = store.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    assert!(!local.items.contains_key(split));
    assert!(rows.get(&Key::v1("item", split)).is_none_or(|e| e.operation.body.is_none()));
    assert!(!local.items.values().any(|i| i.title.as_deref() == Some("PRIVATE SPLIT NAME")));
    assert!(!rows.values().filter_map(|e| e.operation.body.as_deref()).any(|raw| raw.windows(b"PRIVATE SPLIT NAME".len()).any(|s| s == b"PRIVATE SPLIT NAME")));
}

fn new_split(w: &WorkspaceStore, name: &str) -> (String, String, String) {
    let x = gone_tab(w, &format!("{name}-x"));
    let y = gone_tab(w, &format!("{name}-y"));
    let split = w.make_split("w".into(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap().split;
    (split, x, y)
}

#[test]
#[ignore]
fn clear_after_peer_moves_the_split_a_pane_left() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    for space in ["west", "far"] {
        a.create_space_in_profile(w(), space.into(), space.into(), "Default".into()).unwrap();
    }
    a.show_space(w(), "west".into()).unwrap();
    let x = gone_tab(&a, "x");
    let tab = gone_tab(&a, "y");
    let split = a.make_split(w(), x.clone(), tab.clone(), crate::SplitSide::Right).unwrap().split.to_string();
    let outside = gone_tab(&a, "outside");
    a.archive_item(w(), x.clone()).unwrap();
    clear_archive_ids(&a);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let parent = |store: &WorkspaceStore, id: &str| store.store.replica_local().unwrap().items.get(id)
        .and_then(|i| i.membership.parent.as_ref().map(|p| p.to_string()));
    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    recorded(&mut losses, "A", &a, false, |a| { a.move_item(w(), tab.clone(), "west:pinned".into(), 0, false).unwrap(); });
    assert_eq!(parent(&a, &tab).as_ref(), Some(&split));
    assert_eq!(parent(&a, &split).as_deref(), Some("west:pinned"));
    advance(61_000);
    losses.drain("A", &a, &mac, &group);
    recorded(&mut losses, "B", b, false, |b| { b.move_item(w(), tab.clone(), "far:today".into(), 0, false).unwrap(); });
    assert_eq!(parent(b, &tab).as_deref(), Some("far:today"));
    assert!(!item_exists(b, &split));
    recorded(&mut losses, "B", b, false, |b| { b.archive_item(w(), tab.clone()).unwrap(); });
    recorded(&mut losses, "B", b, true, |_| {});
    let check = &losses.checks[&("B", tab.clone())];
    assert_eq!(check.path, [tab.clone()]);
    assert_eq!(check.shared_parents, [split.clone()]);
    advance(61_000);
    assert_eq!(losses.drain("B", b, &other, &peer.1), 0);
    assert_eq!(losses.kept.get(&Kept::SharedParentOnly), Some(&1));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, b] {
        assert!(store.store.replica_local().unwrap().is_archived(&tab));
        assert!(store.snapshot(w()).archive.iter().any(|row| row.id == tab));
        assert_live(store, &outside);
    }
    assert!(clear_archive_ids(b).contains(&tab));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, b] {
        assert!(!item_exists(store, &tab));
        assert_populated(store);
        assert_live(store, &outside);
    }
}

#[test]
#[ignore]
fn clear_1095614() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let send_a = || { advance(61_000); assert_eq!(drain(&a, &mac, &group), 0); };
    let send_b = || { advance(61_000); assert_eq!(drain(b, &other, &peer.1), 0); };
    a.show_space(w(), "home".into()).unwrap();
    b.show_space(w(), "home".into()).unwrap();
    let (split, x, y) = new_split(&a, "seed");
    let keep = gone_tab(&a, "keep");
    send_a();
    send_b();
    a.archive_item(w(), x.clone()).unwrap();
    send_a();
    send_b();
    assert!(clear_archive_ids(b).contains(&x));
    send_b();
    send_a();
    a.archive_item(w(), split.clone()).unwrap();
    send_a();
    assert!(clear_archive_ids(&a).contains(&split));
    a.restore_item(w(), split.clone(), None).unwrap();
    send_b();
    a.archive_item(w(), y.clone()).unwrap();
    send_a();
    assert!(clear_archive_ids(&a).contains(&y));
    send_b();
    assert!(clear_archive_ids(b).contains(&y));
    send_b();
    gone(b, &split);
    assert!(b.archive_item(w(), split.clone()).is_err());
    send_a();
    gone(&a, &split);
    assert_live(&a, &keep);
}

#[test]
#[ignore]
fn clear_imported_split() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let mut data = named(2, "pin-named", &[]);
    for container in data["sidebar"]["containers"].as_array_mut().unwrap() {
        let Some(items) = container["items"].as_array_mut() else { continue };
        for item in items.iter_mut() {
            if item["data"]["tab"].is_object() { item["parentID"] = serde_json::json!("arc-split"); }
            if item["id"] == "folder" { item["childrenIds"] = serde_json::json!(["arc-split"]); }
        }
        items.push(serde_json::json!("arc-split"));
        items.push(serde_json::json!({"id":"arc-split","parentID":"folder","title":"PRIVATE SPLIT NAME","childrenIds":["tab-00000","tab-00001"],
            "data":{"splitView":{"layoutOrientation":"horizontal","itemWidthFactors":["tab-00000",0.3,"tab-00001",0.7]}}}));
    }
    import_data(&a, data);
    sync();
    let split = "arc-split".to_string();
    a.show_space(w(), "named".into()).unwrap();
    b.show_space(w(), "named".into()).unwrap();
    for store in [&a, b] {
        assert_eq!(store.store.replica_local().unwrap().items[&split].title.as_deref(), Some("PRIVATE SPLIT NAME"));
    }
    for id in ["tab-00000", "tab-00001"] { a.archive_item(w(), id.into()).unwrap(); }
    assert!(clear_archive_ids(&a).contains(&"tab-00000".to_string()));
    sync();
    for store in [&a, b] { gone(store, &split); }
}

fn close_panes(a: &WorkspaceStore, name: &str) -> (String, String, String) {
    let (split, x, y) = new_split(a, name);
    gone_tab(a, "keep");
    for id in [&x, &y] { a.archive_item("w".into(), id.clone()).unwrap(); }
    (split, x, y)
}

#[test]
fn local_clear_nested() {
    let (a, _, _dir) = populated_workspace(1);
    let (split, x, y) = close_panes(&a, "nested");
    let mut inner = a.store.replica_local().unwrap().items[&split].clone();
    let mut outer = inner.clone();
    outer.id = "outer".into();
    inner.membership.parent = Some(outer.id.clone());
    let ops = vec![Op::Put(Record::Item(outer)), Op::Put(Record::Item(inner))];
    a.store.write_confirmed(ops.clone()).unwrap();
    for op in ops { a.workspace.lock().unwrap().apply(&op); }
    let ids = clear_archive_ids(&a);
    assert!(ids.contains(&x) && ids.contains(&y));
    for id in [&split, "outer", &x, &y] { assert!(!item_exists(&a, id)); }
}

#[test]
fn local_last_row() {
    let (a, _, _dir) = populated_workspace(1);
    let (split, x, y) = close_panes(&a, "local");
    a.delete_archive_row("w".into(), x).unwrap();
    assert!(item_exists(&a, &split));
    a.delete_archive_row("w".into(), y).unwrap();
    assert!(!item_exists(&a, &split));
}

#[test]
fn local_launch() {
    let (a, mac, dir) = populated_workspace(1);
    let (split, x, y) = close_panes(&a, "existing");
    a.store.write_confirmed(vec![Op::Delete(Kind::Item, x), Op::Delete(Kind::Item, y)]).unwrap();
    assert!(item_exists(&a, &split));
    let a = restart(a, &dir, &mac);
    assert!(!item_exists(&a, &split));
}

#[test]
#[ignore]
fn clear_last_panes() {
    let (a, mac, _, group) = creator();
    let (split, x, y) = close_panes(&a, "last");
    assert_eq!(drain(&a, &mac, &group), 0);
    let ids = clear_archive_ids(&a);
    assert!(ids.contains(&x) && ids.contains(&y) && !ids.contains(&split));
    *mac.commit_bodies.lock().unwrap() = Some(vec![]);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(mac.commit_bodies.lock().unwrap().as_ref().unwrap().len(), 1);
    gone(&a, &split);
}

#[test]
#[ignore]
fn delete_last_row() {
    let (a, mac, _, group, peer, other) = pair();
    let (split, x, y) = close_panes(&a, "delete");
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    a.delete_archive_row("w".into(), x).unwrap();
    sync();
    assert!(item_exists(&a, &split));
    a.delete_archive_row("w".into(), y).unwrap();
    *mac.commit_bodies.lock().unwrap() = Some(vec![]);
    sync();
    assert_eq!(mac.commit_bodies.lock().unwrap().as_ref().unwrap().len(), 1);
    for store in [&a, &peer.0] { gone(store, &split); }
}

#[test]
#[ignore]
fn separate_deletes() {
    let (a, mac, _, group, peer, other) = pair();
    let (split, x, y) = close_panes(&a, "separate");
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    a.delete_archive_row("w".into(), x).unwrap();
    peer.0.delete_archive_row("w".into(), y).unwrap();
    sync();
    for store in [&a, &peer.0] { gone(store, &split); }
    for m in [&mac, &other] { *m.commit_bodies.lock().unwrap() = Some(vec![]); }
    sync();
    for m in [&mac, &other] { assert!(m.commit_bodies.lock().unwrap().as_ref().unwrap().is_empty()); }
}

#[test]
#[ignore]
fn peer_added_pane() {
    let (a, mac, _, group, peer, other) = pair();
    let (split, x, y) = new_split(&a, "more");
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    let extra = peer.0.add_split_pane("w".into(), y.clone(), crate::SplitSide::Right).unwrap().pane;
    for id in [x, y] { a.archive_item("w".into(), id).unwrap(); }
    clear_archive_ids(&a);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    sync();
    for store in [&a, &peer.0] {
        let view = store.store.replica_local().unwrap();
        assert!(view.items.contains_key(&split));
        assert_eq!(view.items[&extra].membership.parent.as_ref(), Some(&split));
        assert_live(store, &extra);
        assert_populated(store);
    }
}

#[test]
#[ignore]
fn expiry_restart() {
    let (a, mac, dir, group, peer, other) = pair();
    let (split, _, _) = close_panes(&a, "one");
    let (whole, _, _) = new_split(&a, "whole");
    a.archive_item("w".into(), whole.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    advance_364_days(&a, &mac, &group, &peer, &other);
    advance(2 * 86_400_000);
    let m = mac.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if status == 200 && url.ends_with("/commit") { *m.old_relay.lock().unwrap() = Some(("slot", 401)); }
    }));
    let _ = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false);
    mac.hook.lock().unwrap().take();
    mac.old_relay.lock().unwrap().take();
    assert_eq!(a.store.with_replica(|r| r.archive_removals()).unwrap(), 4);
    let a = restart(a, &dir, &mac);
    assert!(item_exists(&a, &split) && item_exists(&a, &whole));
    assert!(a.snapshot("w".into()).archive.is_empty());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        assert_eq!(store.store.with_replica(|r| r.archive_removals()).unwrap(), 4);
        gone(store, &split);
        gone(store, &whole);
    }
}

#[test]
#[ignore]
fn one_protected_pane() {
    let (a, mac, _, group, peer, other) = pair();
    let (split, x, y) = close_panes(&a, "protected");
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    assert!(clear_archive_ids(&a).contains(&x));
    peer.0.rename_tab("w".into(), x.clone(), "Other".into()).unwrap();
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    sync();
    for store in [&a, &peer.0] {
        let view = store.store.replica_local().unwrap();
        assert!(view.items.contains_key(&split) && !view.items.contains_key(&y));
        assert_eq!(view.items[&x].membership.parent.as_ref(), Some(&split));
        assert!(view.is_archived(&x));
        assert_populated(store);
    }
}

#[test]
#[ignore]
fn undo_before_signature() {
    let (a, mac, _, group, peer, other) = pair();
    let (split, x, y) = new_split(&a, "undo");
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    let batch = a.live_archive_today("w".into(), "home".into(), None).unwrap().batch.unwrap();
    assert!(clear_archive_ids(&a).contains(&split));
    a.undo_clear_today("w".into(), batch).unwrap();
    sync();
    for store in [&a, &peer.0] {
        for id in [&split, &x, &y] { assert_live(store, id); }
        assert_populated(store);
    }
}

#[test]
#[ignore]
fn clear_across_chunks() {
    let (a, mac, _, group) = creator();
    let (split, x, y) = close_panes(&a, "chunk");
    for i in 0..63 {
        let id = gone_tab(&a, &format!("more-{i}"));
        a.archive_item("w".into(), id).unwrap();
    }
    assert_eq!(drain(&a, &mac, &group), 0);
    let ids = clear_archive_ids(&a);
    assert_eq!(ids.len(), 65);
    assert!(ids.contains(&x) && ids.contains(&y));
    *mac.commit_bodies.lock().unwrap() = Some(vec![]);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(mac.commit_bodies.lock().unwrap().as_ref().unwrap().len(), 2);
    gone(&a, &split);
}

#[test]
#[ignore]
fn delete_containers_of_empty_splits() {
    let (a, mac, _, group, peer, other) = pair();
    let w = || "w".to_string();
    a.create_space_in_profile(w(), "brief".into(), "brief".into(), "Default".into()).unwrap();
    a.show_space(w(), "brief".into()).unwrap();
    let first = new_split(&a, "space");
    gone_tab(&a, "outside");
    a.show_space(w(), "home".into()).unwrap();
    a.create_folder(w(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    let second = new_split(&a, "folder");
    a.move_item(w(), second.0.clone(), "docs".into(), 0, false).unwrap();
    let keep = gone_tab(&a, "keep");
    converge(&a, &mac, &group, &peer, &other);
    let ops = [first.1, first.2, second.1, second.2].map(|id| Op::Delete(Kind::Item, id));
    a.store.write_confirmed(ops.to_vec()).unwrap();
    for op in ops { a.workspace.lock().unwrap().apply(&op); }
    a.live_delete_space(w(), "brief".into()).unwrap();
    a.delete_folder(w(), "docs".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        gone(store, &first.0);
        gone(store, &second.0);
        assert_live(store, &keep);
    }
}

#[test]
#[ignore]
fn oversized_restart() {
    let (a, mac, dir, group, peer, other) = pair();
    let (split, x, y) = new_split(&a, "large");
    gone_tab(&a, "outside");
    converge(&a, &mac, &group, &peer, &other);
    a.archive_item("w".into(), x.clone()).unwrap();
    a.delete_archive_row("w".into(), x).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    a.rename_tab("w".into(), y.clone(), "x".repeat(LOG_LIMIT)).unwrap();
    a.archive_item("w".into(), y.clone()).unwrap();
    advance(61_000);
    drain(&a, &mac, &group);
    assert_eq!(a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap(), Some(ararat_core::sync::replica::Limit::Oversized));
    a.delete_archive_row("w".into(), y.clone()).unwrap();
    assert!(!item_exists(&a, &y) && item_exists(&a, &split));
    assert!(!a.store.waiting_clear().contains(&y));
    let a = restart(a, &dir, &mac);
    assert!(item_exists(&a, &split));
    *mac.commit_bodies.lock().unwrap() = Some(vec![]);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(mac.commit_bodies.lock().unwrap().as_ref().unwrap().len(), 1);
    for store in [&a, &peer.0] {
        gone(store, &split);
        assert!(!item_exists(store, &y));
    }
}

#[test]
#[ignore]
fn pending_install_waits_for_cancel() {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "pending");
    let (split, x, y) = new_split(&b, "pending");
    gone_tab(&b, "outside");
    let ops = [x, y].map(|id| Op::Delete(Kind::Item, id));
    b.store.write_confirmed(ops.to_vec()).unwrap();
    for op in ops { b.workspace.lock().unwrap().apply(&op); }
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-pending").display().to_string());
    other.refuse_pin.store(true, SeqCst);
    install(&peer, &other).unwrap_err();
    other.refuse_pin.store(false, SeqCst);
    let keys = peer.1.credential_bytes().unwrap();
    drop((peer, b));
    let path = dir.join("pending.sqlite");
    let b = open(&path, other.clone());
    assert!(b.pending_replica_installation().unwrap().is_some());
    assert!(item_exists(&b, &split));
    b.cancel_replica_pairing(None, Some(keys)).unwrap();
    assert!(b.pending_replica_installation().unwrap().is_none());
    assert!(item_exists(&b, &split));
    drop(b);
    let b = open(&path, other);
    assert!(!item_exists(&b, &split));
}
