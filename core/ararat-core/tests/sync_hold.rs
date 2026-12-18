mod sync_support;
mod sync_world;

#[cfg(feature = "test-counts")]
use ararat_core::model::*;
use rusqlite::Connection;
use sync_world::*;

#[test]
fn invalid_signature_and_missing_cause_leave_the_cut_and_outbox_alone() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("review-invalid");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let mut state = db.sync_state().unwrap();
    let first = seal(&state, &epoch, &B, vec![note("first")], START);
    apply(&mut state, &epoch, &first, START);
    let next = seal(&state, &epoch, &B, vec![note("next")], START + 1);
    let mut broken = first.raw;
    *broken.last_mut().unwrap() ^= 1;
    let pins = db.independent_pins().unwrap();
    for (name, raw) in [(first.header.name, broken), (next.header.name, next.raw)] {
        assert!(
            db.receive_sync(epoch.clone(), name, raw, START + 1)
                .is_err()
        );
        assert_eq!(db.independent_pins().unwrap(), pins);
        assert!(db.sync_pending().unwrap().reviews.is_empty());
    }
}

#[test]
fn damaged_intent_stops_install() {
    let (mut world, tab) = World::with_shared_tab();
    world.macs[0].edit(|w| w.rename_tab(&tab, "mine").unwrap());
    let db = Connection::open(&world.macs[0].path).unwrap();
    db.execute("UPDATE sync_outbox SET intent = x'00'", [])
        .unwrap();
    let pins = world.macs[0].store().independent_pins().unwrap();
    assert!(world.receive(0).is_err());
    assert_eq!(world.macs[0].store().independent_pins().unwrap(), pins);
    assert_eq!(
        db.query_row("SELECT status FROM sync_outbox", [], |r| r
            .get::<_, String>(0))
            .unwrap(),
        "queued"
    );
}

#[cfg(feature = "test-counts")]
fn force(mac: &Mac, id: &str) {
    force_at(mac, id, true.into());
}

#[cfg(feature = "test-counts")]
fn force_at(mac: &Mac, id: &str, at: serde_json::Value) {
    let db = Connection::open(&mac.path).unwrap();
    let mut rows = db
        .prepare("SELECT ordinal,intent FROM sync_outbox ORDER BY ordinal")
        .unwrap();
    let mut rows = rows.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let raw: Vec<u8> = row.get(1).unwrap();
        let mut edits: Vec<serde_json::Value> = serde_json::from_slice(&raw).unwrap();
        if let Some(edit) = edits
            .iter_mut()
            .find(|e| e["key"]["id"] == id && e["key"]["kind"] == "item")
        {
            edit["force_invalid_overlay"] = at;
            db.execute(
                "UPDATE sync_outbox SET intent=? WHERE ordinal=?",
                rusqlite::params![
                    serde_json::to_vec(&edits).unwrap(),
                    row.get::<_, i64>(0).unwrap()
                ],
            )
            .unwrap();
            return;
        }
    }
    panic!("no edit for {id}");
}

#[cfg(feature = "test-counts")]
#[test]
fn other_edits_in_the_row_and_later_rows_and_incoming_tabs_still_sync() {
    for seal_first in [false, true] {
        let mut world = World::new(3);
        let tab = world.macs[0].open_tab("https://held.test");
        let other = world.macs[0].open_tab("https://other.test");
        world.converge().unwrap();
        world.macs[0].edit(|w| {
            let mut ops = w.rename_tab(&tab, "mine").unwrap();
            ops.extend(w.rename_tab(&other, "sent").unwrap());
            ops
        });
        world.macs[0].edit(|w| w.rename_tab(&tab, "later").unwrap());
        let next = world.macs[0].open_tab("https://next.test");
        force(&world.macs[0], &tab);
        if seal_first {
            assert!(world.upload(0, Delivery::Acknowledged).unwrap());
        } else {
            world.reopen(0);
        }
        world.settle().unwrap();
        world.reopen(0);
        let incoming = world.macs[2].open_tab("https://incoming.test");
        world.settle().unwrap();
        let mac = &world.macs[0];
        let pending = mac.store().sync_pending().unwrap();
        assert_eq!(pending.reviews.len(), 1);
        assert!(
            pending.reviews[0]
                .items
                .iter()
                .any(|s| s.label.contains("later"))
        );
        assert_eq!(pending.queued + pending.sealed, 0);
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("later"));
        assert!(mac.workspace.items.contains_key(&incoming));
        let peer = &world.macs[1].workspace;
        assert!(peer.items.contains_key(&next));
        assert_eq!(peer.items[&other].title.as_deref(), Some("sent"));
        assert_ne!(peer.items[&tab].title.as_deref(), Some("later"));
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn split_and_new_folder_stay_with_their_children() {
    for split in [false, true] {
        let (mut world, tab) = World::with_shared_tab();
        let other = world.macs[0].open_tab("https://other.test");
        world.converge().unwrap();
        world.macs[0].edit(|w| {
            if split {
                w.make_split(&tab, &other, SplitSide::Right).unwrap().0
            } else {
                w.create_folder(
                    "folder",
                    "Folder",
                    "home:pinned",
                    0,
                    &[tab.clone(), other.clone()],
                )
                .unwrap()
            }
        });
        force(&world.macs[0], if split { &tab } else { "folder" });
        world.settle().unwrap();
        let pending = world.macs[0].store().sync_pending().unwrap();
        assert_eq!(pending.reviews.len(), 1);
        assert_eq!(pending.reviews[0].items.len(), 3);
        assert_eq!(pending.queued, 0);
    }
}

#[cfg(feature = "test-counts")]
fn allow_overlay(mac: &Mac, update: bool) {
    let db = Connection::open(&mac.path).unwrap();
    let raw: Vec<u8> = db
        .query_row(
            "SELECT intent FROM sync_outbox WHERE status='review'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let mut edits: Vec<serde_json::Value> = serde_json::from_slice(&raw).unwrap();
    if update {
        edits[0]["review"]["build"] = 0.into();
    }
    for edit in &mut edits {
        edit.as_object_mut()
            .unwrap()
            .remove("force_invalid_overlay");
    }
    db.execute(
        "UPDATE sync_outbox SET intent=? WHERE status='review'",
        [serde_json::to_vec(&edits).unwrap()],
    )
    .unwrap();
}

#[cfg(feature = "test-counts")]
#[test]
fn unchanged_inputs_wait_and_only_related_edits_release_the_group() {
    for local in [false, true] {
        let (mut w, id) = World::with_shared_tab();
        w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
        force(&w.macs[0], &id);
        w.settle().unwrap();
        allow_overlay(&w.macs[0], false);
        w.reopen(0);
        w.macs[1].open_tab("https://unrelated.test");
        w.settle().unwrap();
        assert_eq!(w.macs[0].store().sync_pending().unwrap().reviews.len(), 1);
        assert!(w.macs[0].store().writer_state().unwrap().is_none());
        if local {
            w.macs[0].edit(|x| x.rename_tab(&id, "Updated").unwrap());
        } else {
            w.macs[1].edit(|x| x.rename_tab(&id, "Peer").unwrap());
            w.send(1);
        }
        w.converge().unwrap();
        assert!(w.macs[0].store().sync_pending().unwrap().reviews.is_empty());
        assert_eq!(
            w.macs[1].workspace.items[&id].title.as_deref(),
            Some(if local { "Updated" } else { "Mine" })
        );
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn deletion_and_recreation_never_receive_the_saved_edit() {
    use ararat_core::sync::{
        records::ItemBody,
        wire::{Key, Operation, Verb, hex},
    };
    let mut w = World::new(3);
    let id = w.macs[0].open_tab("https://deleted.test");
    w.converge().unwrap();
    let key = Key::v1("item", &id);
    let mut original: ItemBody = serde_json::from_slice(&w.macs[0].shared()[&key]).unwrap();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    force(&w.macs[0], &id);
    w.settle().unwrap();
    allow_overlay(&w.macs[0], false);
    for verb in [Verb::Delete, Verb::Restore] {
        w.clock += 10;
        original.membership.hlc = Hlc {
            millis: w.clock,
            counter: 0,
            node: hex(&device(&C)),
        };
        let body = (verb == Verb::Restore).then(|| serde_json::to_vec(&original).unwrap());
        let op = Operation {
            key: key.clone(),
            verb,
            body,
        };
        let state = w.macs[0].store().sync_state().unwrap();
        w.relay
            .append(seal(&state, &w.relay.epoch, &C, vec![op], w.clock));
        w.receive(0).unwrap();
        w.reopen(0);
        w.receive(0).unwrap();
        let pending = w.macs[0].store().sync_pending().unwrap();
        assert_eq!(pending.queued, 0);
        assert!(pending.reviews[0].detached);
        assert!(pending.reviews[0].items[0].label.contains("Mine"));
        assert_eq!(
            pending.reviews[0].items[0].address.as_deref(),
            Some("https://deleted.test")
        );
        assert_ne!(
            w.macs[0]
                .workspace
                .items
                .get(&id)
                .and_then(|i| i.title.as_deref()),
            Some("Mine")
        );
    }
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    let before = w.macs[0].workspace.clone();
    let (discarded, after) = store.discard_sync_edit(group.id).unwrap();
    assert!(discarded);
    assert_eq!(after, before);
    w.reopen(0);
    assert!(w.macs[0].store().sync_pending().unwrap().reviews.is_empty());
}

#[cfg(feature = "test-counts")]
#[test]
fn review_write_failure_rolls_back_the_entire_attempt() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    force(&w.macs[0], &id);
    let db = Connection::open(&w.macs[0].path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_review BEFORE INSERT ON sync_outbox WHEN NEW.status = 'review' BEGIN SELECT RAISE(ABORT, 'failed review'); END;").unwrap();
    let pins = w.macs[0].store().independent_pins().unwrap();
    assert!(w.receive(0).is_err());
    let pending = w.macs[0].store().sync_pending().unwrap();
    assert_eq!(pending.queued, 1);
    assert!(pending.reviews.is_empty());
    assert_eq!(w.macs[0].store().independent_pins().unwrap(), pins);
}

#[cfg(feature = "test-counts")]
#[test]
fn newer_build_retries_on_open_before_the_first_receive() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    force(&w.macs[0], &id);
    w.settle().unwrap();
    allow_overlay(&w.macs[0], true);
    w.reopen(0);
    let pending = w.macs[0].store().sync_pending().unwrap();
    assert!(pending.reviews.is_empty());
    assert_eq!(pending.queued, 1);
    w.converge().unwrap();
    assert_eq!(
        w.macs[1].workspace.items[&id].title.as_deref(),
        Some("Mine")
    );
}

#[cfg(feature = "test-counts")]
#[test]
fn review_keeps_all_groups_and_does_not_reclassify_an_oversized_tab() {
    let mut w = World::new(2);
    let tabs: Vec<_> = (0..6)
        .map(|n| w.macs[0].open_tab(&format!("https://tab-{n}.test")))
        .collect();
    w.converge().unwrap();
    w.macs[0].edit(|x| {
        let mut ops = x.rename_tab(&tabs[0], &"x".repeat(1_049_000)).unwrap();
        for tab in &tabs[1..] {
            ops.extend(x.rename_tab(tab, "unsent").unwrap());
        }
        ops
    });
    for tab in &tabs[1..] {
        force(&w.macs[0], tab);
    }
    w.settle().unwrap();
    w.reopen(0);
    let pending = w.macs[0].store().sync_pending().unwrap();
    assert_eq!(pending.reviews.len(), 5);
    assert_eq!(pending.oversized, 1);
    assert_eq!(pending.queued, 0);
    w.macs[0].edit(|x| x.rename_tab(&tabs[0], "short").unwrap());
    w.settle().unwrap();
    assert_eq!(
        w.macs[1].workspace.items[&tabs[0]].title.as_deref(),
        Some("short")
    );
    assert_eq!(w.macs[0].store().sync_pending().unwrap().reviews.len(), 5);
}

#[cfg(feature = "test-counts")]
#[test]
fn only_a_bad_combination_during_install_is_held() {
    for receiver in 0..2 {
        let (mut w, id) = World::with_shared_tab();
        let sender = 1 - receiver;
        let other = w.macs[receiver].open_tab("https://first.test");
        w.macs[receiver].edit(|x| x.rename_tab(&id, "Local").unwrap());
        force_at(&w.macs[receiver], &id, "merged".into());
        w.macs[sender].edit(|x| x.rename_tab(&id, "Peer").unwrap());
        w.send(sender);
        w.reopen(receiver);
        w.receive(receiver).unwrap();
        let pending = w.macs[receiver].store().sync_pending().unwrap();
        assert_eq!(pending.reviews.len(), 1);
        assert!(pending.queued > 0);
        w.settle().unwrap();
        assert!(w.macs[sender].workspace.items.contains_key(&other));
        assert_eq!(
            w.macs[sender].workspace.items[&id].title.as_deref(),
            Some("Peer")
        );
        assert_eq!(
            w.macs[receiver].workspace.items[&id].title.as_deref(),
            Some("Local")
        );
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn undoing_the_local_change_recomputes_the_combination_with_the_latest_value() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Original").unwrap());
    w.converge().unwrap();
    w.macs[0].edit(|x| x.rename_tab(&id, "Local").unwrap());
    force_at(&w.macs[0], &id, "merged".into());
    w.macs[1].edit(|x| x.rename_tab(&id, "Peer").unwrap());
    w.send(1);
    w.receive(0).unwrap();
    assert_eq!(w.macs[0].store().sync_pending().unwrap().reviews.len(), 1);
    w.macs[0].edit(|x| x.rename_tab(&id, "Original").unwrap());
    w.reopen(0);
    w.converge().unwrap();
    assert!(w.macs[0].store().sync_pending().unwrap().reviews.is_empty());
    assert_eq!(
        w.macs[0].workspace.items[&id].title.as_deref(),
        Some("Peer")
    );
}

#[cfg(feature = "test-counts")]
#[test]
fn damaged_local_body_never_becomes_an_overlay_conflict() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    force(&w.macs[0], &id);
    let db = Connection::open(&w.macs[0].path).unwrap();
    let raw: Vec<u8> = db
        .query_row("SELECT intent FROM sync_outbox", [], |r| r.get(0))
        .unwrap();
    let mut edits: Vec<serde_json::Value> = serde_json::from_slice(&raw).unwrap();
    edits[0]["before"] = serde_json::json!([123, 125]);
    db.execute(
        "UPDATE sync_outbox SET intent=?1",
        [serde_json::to_vec(&edits).unwrap()],
    )
    .unwrap();
    let pins = w.macs[0].store().independent_pins().unwrap();
    assert!(w.receive(0).is_err());
    assert!(w.macs[0].store().sync_pending().unwrap().reviews.is_empty());
    assert_eq!(w.macs[0].store().independent_pins().unwrap(), pins);
}

#[cfg(feature = "test-counts")]
#[test]
fn review_held_child_of_a_new_folder() {
    for fail in ["first", "moved"] {
        let mut world = World::new(2);
        let first = world.macs[0].open_tab("https://first.test");
        let moved = world.macs[0].open_tab("https://moved.test");
        let sibling = world.macs[0].open_tab("https://sibling.test");
        world.converge().unwrap();
        world.macs[0].edit(|w| {
            w.create_folder("folder", "Folder", "home:pinned", 0, &[first.clone()])
                .unwrap()
        });
        world.macs[0].edit(|w| w.move_item(&moved, "folder", 0, false).unwrap());
        world.macs[0].edit(|w| w.move_item(&sibling, "folder", 0, false).unwrap());
        force(
            &world.macs[0],
            if fail == "first" { &first } else { &moved },
        );
        world.settle().unwrap();
        let pending = world.macs[0].store().sync_pending().unwrap();
        assert_eq!(pending.reviews.len(), 1);
        let group = &pending.reviews[0];
        assert!(!group.detached);
        assert_eq!(group.items.len(), 1);
        assert_eq!(
            group.items[0].key.id,
            if fail == "first" { &first } else { &moved }.as_str()
        );
        let peer = &world.macs[1].workspace;
        assert!(peer.items.contains_key("folder"));
        assert_eq!(
            peer.items[&sibling].membership.parent.as_deref(),
            Some("folder")
        );
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn deleting_a_folder_waits_for_the_move_out_but_not_the_reverse() {
    for fail_move in [true, false] {
        let (mut world, tab) = World::with_shared_tab();
        world.macs[0].edit(|w| {
            w.create_folder("folder", "Folder", "home:pinned", 0, &[tab.clone()])
                .unwrap()
        });
        world.converge().unwrap();
        world.macs[0].edit(|w| w.move_item(&tab, "home:pinned", 0, false).unwrap());
        world.macs[0].edit(|w| w.delete_folder("folder").unwrap());
        force(&world.macs[0], if fail_move { &tab } else { "folder" });
        world.settle().unwrap();
        let pending = world.macs[0].store().sync_pending().unwrap();
        assert_eq!(pending.reviews.len(), 1);
        assert_eq!(
            pending.reviews[0].items.len(),
            if fail_move { 2 } else { 1 }
        );
        let peer = &world.macs[1].workspace;
        assert!(peer.items.contains_key("folder"));
        assert_eq!(
            peer.items[&tab].membership.parent.as_deref(),
            Some(if fail_move { "folder" } else { "home:pinned" })
        );
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn discard_restores_the_verified_value_without_sending_an_undo() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Local").unwrap());
    force(&w.macs[0], &id);
    w.macs[1].edit(|x| x.rename_tab(&id, "Peer").unwrap());
    w.send(1);
    w.receive(0).unwrap();
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    assert_eq!(group.items[0].shared_name.as_deref(), Some("Peer"));
    assert_eq!(group.items[0].shared_place.as_deref(), Some("Home"));
    let frontier = store.sync_state().unwrap().heads();
    let (discarded, view) = store.discard_sync_edit(group.id.clone()).unwrap();
    assert!(discarded);
    assert_eq!(view.items[&id].title.as_deref(), Some("Peer"));
    assert!(!store.discard_sync_edit(group.id).unwrap().0);
    w.reopen(0);
    w.converge().unwrap();
    assert_eq!(w.macs[0].store().sync_state().unwrap().heads(), frontier);
    assert!(w.macs[0].store().sync_pending().unwrap().reviews.is_empty());
}

#[cfg(feature = "test-counts")]
#[test]
fn stale_confirmation_after_either_side_changes_cannot_discard() {
    for writer in 0..2 {
        let (mut w, id) = World::with_shared_tab();
        w.macs[0].edit(|x| x.rename_tab(&id, "Local").unwrap());
        force(&w.macs[0], &id);
        w.settle().unwrap();
        let old = w.macs[0].store().sync_pending().unwrap().reviews.remove(0);
        w.macs[writer].edit(|x| x.rename_tab(&id, "Changed").unwrap());
        w.settle().unwrap();
        let store = w.macs[0].store();
        assert!(!store.discard_sync_edit(old.id.clone()).unwrap().0);
        let new = store.sync_pending().unwrap().reviews.remove(0);
        assert_ne!(old.id, new.id);
        assert!(store.discard_sync_edit(new.id).unwrap().0);
    }
}

#[cfg(feature = "test-counts")]
#[test]
fn discarding_a_new_tab_keeps_a_second_review_and_a_queued_sibling() {
    let (mut w, id) = World::with_shared_tab();
    let new = w.macs[0].open_tab("https://only-local.test");
    w.macs[0].edit(|x| x.rename_tab(&id, "Held").unwrap());
    for tab in [&id, &new] {
        force(&w.macs[0], tab);
    }
    w.settle().unwrap();
    let other = w.macs[0].open_tab("https://sent.test");
    let store = w.macs[0].store();
    let pending = store.sync_pending().unwrap();
    assert_eq!(pending.reviews.len(), 2);
    let group = pending
        .reviews
        .iter()
        .find(|g| g.items[0].key.id == new)
        .unwrap();
    assert_eq!(
        group.items[0].address.as_deref(),
        Some("https://only-local.test")
    );
    assert!(group.items[0].shared_name.is_none());
    assert!(group.items[0].shared_place.is_none());
    let (discarded, view) = store.discard_sync_edit(group.id.clone()).unwrap();
    assert!(discarded);
    assert!(!view.items.contains_key(&new));
    assert!(view.items.contains_key(&other));
    assert_eq!(view.items[&id].title.as_deref(), Some("Held"));
    w.reopen(0);
    w.settle().unwrap();
    assert_eq!(w.macs[0].store().sync_pending().unwrap().reviews.len(), 1);
    assert!(!w.macs[1].workspace.items.contains_key(&new));
    assert!(w.macs[1].workspace.items.contains_key(&other));
}

#[cfg(feature = "test-counts")]
#[test]
fn discarded_local_deletion_reappears_and_survives_restart() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.archive_item(&id).unwrap());
    w.converge().unwrap();
    w.macs[0].edit(|x| x.delete_archive_item(&id).unwrap());
    force(&w.macs[0], &id);
    w.settle().unwrap();
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    assert!(group.items[0].deleted);
    assert!(
        store
            .discard_sync_edit(group.id)
            .unwrap()
            .1
            .is_archived(&id)
    );
    w.reopen(0);
    w.converge().unwrap();
    assert!(w.macs[0].workspace.is_archived(&id));
}

#[cfg(feature = "test-counts")]
#[test]
fn discard_keeps_peer_name_separate_from_the_folder_path() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Research").unwrap());
    force(&w.macs[0], &id);
    w.macs[1].edit(|x| {
        x.create_folder("folder", "Work", "home:pinned", 0, &[id.clone()])
            .unwrap()
    });
    w.macs[1].edit(|x| x.rename_tab(&id, "Research › 2").unwrap());
    w.settle().unwrap();
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    let item = &group.items[0];
    assert_eq!(item.shared_name.as_deref(), Some("Research › 2"));
    assert_eq!(item.shared_place.as_deref(), Some("Home › Work"));
    let (discarded, view) = store.discard_sync_edit(group.id).unwrap();
    assert!(discarded);
    assert_eq!(view.items[&id].title, item.shared_name);
    assert_eq!(view.items[&id].membership.parent.as_deref(), Some("folder"));
}

#[cfg(feature = "test-counts")]
#[test]
fn discard_of_a_failed_move_preserves_the_folder_and_siblings() {
    let (mut w, id) = World::with_shared_tab();
    let other = w.macs[0].open_tab("https://other.test");
    w.converge().unwrap();
    w.macs[0].edit(|x| {
        x.create_folder(
            "folder",
            "Reading",
            "home:pinned",
            0,
            &[id.clone(), other.clone()],
        )
        .unwrap()
    });
    force(&w.macs[0], &id);
    w.settle().unwrap();
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    assert!(group.items[0].label.contains("Reading ›"));
    assert_eq!(group.items[0].shared_place.as_deref(), Some("Home"));
    let (discarded, view) = store.discard_sync_edit(group.id).unwrap();
    assert!(discarded);
    assert_eq!(
        view.items[&id].membership.parent.as_deref(),
        Some("home:today")
    );
    assert_eq!(
        view.items[&other].membership.parent.as_deref(),
        Some("folder")
    );
    w.reopen(0);
    w.converge().unwrap();
}

#[cfg(feature = "test-counts")]
#[test]
fn discard_split_is_atomic_across_an_interrupted_write() {
    let (mut w, id) = World::with_shared_tab();
    let other = w.macs[0].open_tab("https://other.test");
    w.converge().unwrap();
    w.macs[0].edit(|x| x.make_split(&id, &other, SplitSide::Right).unwrap().0);
    force(&w.macs[0], &id);
    w.settle().unwrap();
    let store = w.macs[0].store();
    let group = store.sync_pending().unwrap().reviews.remove(0);
    let pins = store.independent_pins().unwrap();
    let db = Connection::open(&w.macs[0].path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_discard AFTER DELETE ON sync_outbox WHEN OLD.status='review' BEGIN SELECT RAISE(ABORT, 'interrupted'); END;").unwrap();
    assert!(store.discard_sync_edit(group.id.clone()).is_err());
    assert_eq!(store.independent_pins().unwrap(), pins);
    assert_eq!(store.sync_pending().unwrap().reviews, vec![group.clone()]);
    db.execute_batch("DROP TRIGGER fail_discard").unwrap();
    let (discarded, view) = store.discard_sync_edit(group.id).unwrap();
    assert!(discarded);
    for key in [&id, &other] {
        assert_eq!(
            view.items[key].membership.parent,
            w.macs[1].workspace.items[key].membership.parent
        );
    }
    w.reopen(0);
    w.converge().unwrap();
}

#[cfg(feature = "test-counts")]
#[test]
fn discard_rechecks_shared_content_even_with_identical_intent_and_label() {
    let (mut w, id) = World::with_shared_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Local").unwrap());
    force(&w.macs[0], &id);
    w.settle().unwrap();
    let store = w.macs[0].store();
    let old = store.sync_pending().unwrap().reviews.remove(0);
    let db = Connection::open(&w.macs[0].path).unwrap();
    let raw: Vec<u8> = db
        .query_row(
            "SELECT intent FROM sync_outbox WHERE status='review'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    w.macs[1].edit(|x| x.move_item(&id, "home:pinned", 0, false).unwrap());
    w.settle().unwrap();
    assert_eq!(
        db.execute(
            "UPDATE sync_outbox SET intent=? WHERE status='review'",
            [raw]
        )
        .unwrap(),
        1
    );
    let store = w.macs[0].store();
    let updated = store.sync_pending().unwrap().reviews.remove(0);
    assert_eq!(old.items, updated.items);
    assert_ne!(old.id, updated.id);
    assert!(!store.discard_sync_edit(old.id).unwrap().0);
    assert_eq!(store.sync_pending().unwrap().reviews, vec![updated]);
}
