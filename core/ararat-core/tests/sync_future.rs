mod sync_support;
mod sync_world;

use ararat_core::{
    model::{ArchiveAfter, Kind, Op, Profile, Record, Theme},
    sync::{WriterState, wire::*},
};
use sync_world::*;

fn future(w: &mut World, key: &Key, value: &[u8]) {
    w.receive(0).unwrap();
    let state = w.macs[0].store().sync_state().unwrap();
    w.clock += 10;
    let op = Operation {
        key: key.clone(),
        verb: Verb::Put,
        body: Some(value.to_vec()),
    };
    w.relay.append(seal_fields_at(
        &state,
        &w.relay.epoch,
        &C,
        vec![op],
        w.clock,
        ararat_core::sync::crypto::digest(&w.relay.snapshot.manifest),
    ));
    w.receive(0).unwrap();
    w.receive(1).unwrap();
}

fn holds(mac: &Mac) -> Vec<serde_json::Value> {
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    let mut stmt = db
        .prepare("SELECT intent FROM sync_outbox WHERE status='blocked'")
        .unwrap();
    stmt.query_map([], |row| row.get::<_, Vec<u8>>(0))
        .unwrap()
        .flat_map(|raw| serde_json::from_slice::<Vec<serde_json::Value>>(&raw.unwrap()).unwrap())
        .collect()
}

fn scene(kind: &str, delete: bool) {
    let mut w = World::with_members(3, 2);
    let tab = w.macs[0].open_tab("https://old.test");
    w.macs[0].open_tab("https://keep.test");
    w.macs[0].edit(|x| {
        let mut ops = x.set_theme(Theme::Light);
        ops.extend(x.set_archive_after(Profile::Default, ArchiveAfter::Hours12));
        ops.extend(
            x.set_key_binding("new_tab", Some(shortcut("y", true, true)))
                .unwrap(),
        );
        ops
    });
    w.converge().unwrap();
    let (logical, id) = match kind {
        "setting_theme" => ("settings", "workspace".to_string()),
        "key_binding" => (kind, "new_tab".into()),
        "archive_after" => (kind, hex(&PROFILE.0)),
        _ => ("item", tab.clone()),
    };
    let row = Key::v1(logical, &id);
    let key = Key {
        schema: 2,
        ..Key::v1(kind, &id)
    };
    let before = w.macs[0].local()[&row].clone();
    future(&mut w, &key, br#"{"future":1}"#);
    let x = &mut w.macs[0];
    x.edit(|ws| {
        let mut ops = match (kind, delete) {
            ("item_page", false) => ws.set_tab_url(&tab, "https://mine.test").unwrap(),
            ("item_title", false) => ws.rename_tab(&tab, "Mine").unwrap(),
            ("setting_theme", false) => ws.set_theme(Theme::Dark),
            ("setting_theme", true) => ws.set_theme(Theme::System),
            ("key_binding", false) => ws.set_key_binding("new_tab", None).unwrap(),
            ("key_binding", true) => ws.reset_key_binding("new_tab").unwrap(),
            ("archive_after", false) => ws.set_archive_after(Profile::Default, ArchiveAfter::Days7),
            ("archive_after", true) => {
                let op = Op::Delete(
                    Kind::ArchiveAfter,
                    Record::ArchiveAfter {
                        profile: Profile::Default,
                        value: ArchiveAfter::Hours12,
                    }
                    .id(),
                );
                ws.apply(&op);
                vec![op]
            }
            _ => {
                let op = Op::Delete(Kind::Item, tab.clone());
                ws.apply(&op);
                vec![op]
            }
        };
        ops.extend(ws.create_tab("w", "https://same.test").unwrap());
        ops
    });
    let same = x.workspace.selected("w").unwrap().to_owned();
    let mine = x.local().get(&row).cloned();
    assert_eq!(mine.is_none(), delete);
    assert_ne!(mine.as_ref(), Some(&before));
    w.reopen(0);
    let later = w.macs[0].open_tab("https://later.test");
    w.send(0);
    w.receive(1).unwrap();
    let other = w.macs[1].open_tab("https://other.test");
    w.send(1);
    w.receive(0).unwrap();
    let raw = br#"{ "future":2 }"#;
    future(&mut w, &key, raw);
    checkpoint(&mut w);
    w.reopen(0);
    w.send(0);
    for m in &w.macs {
        for id in [&same, &later, &other] {
            assert!(m.workspace.items.contains_key(id));
        }
        assert_eq!(m.shared()[&key], raw);
    }
    let m = &w.macs[0];
    assert_eq!(m.local().get(&row), mine.as_ref());
    assert_eq!(w.macs[1].local().get(&row), Some(&before));
    let held = holds(m);
    let intent = held
        .iter()
        .find(|v| v["key"] == serde_json::to_value(&row).unwrap())
        .unwrap();
    assert_eq!(intent["before"], serde_json::json!(before));
    assert_eq!(intent["after"], serde_json::json!(mine));
    let visible = delete || kind != "item_page";
    assert_eq!(
        m.store().sync_pending().unwrap().blocked,
        u64::from(visible)
    );
    assert_eq!(
        m.store().writer_state().unwrap(),
        visible.then_some(WriterState::Oversized)
    );
}

macro_rules! cases {
    ($edit:ident,$delete:ident,$kind:literal) => {
        #[test]
        fn $edit() {
            scene($kind, false)
        }
        #[test]
        fn $delete() {
            scene($kind, true)
        }
    };
}
cases!(page, delete_page, "item_page");
cases!(title, delete_title, "item_title");
cases!(theme, delete_theme, "setting_theme");
cases!(policy, delete_policy, "archive_after");
cases!(binding, delete_binding, "key_binding");

fn future_tab() -> (World, String, Key) {
    future_page(false)
}
fn future_page(pane: bool) -> (World, String, Key) {
    let mut w = World::with_members(3, 2);
    let id = w.macs[0].open_tab("https://shared.test");
    if pane {
        let b = w.macs[0].open_tab("https://other.test");
        w.macs[0].edit(|x| {
            x.make_split(&b, &id, ararat_core::model::SplitSide::Right)
                .unwrap()
                .0
        });
    }
    w.macs[0].open_tab("https://keep.test");
    w.converge().unwrap();
    let key = Key {
        schema: 2,
        ..Key::v1("item_title", &id)
    };
    future(&mut w, &key, br#"{"title":"Later","color":3}"#);
    (w, id, key)
}

#[test]
fn page_visits_do_not_hide_an_owner_edit_or_change_its_time() {
    let (mut w, id, _) = future_tab();
    w.macs[0].edit(|x| x.set_tab_url(&id, "https://first.test").unwrap());
    assert_eq!(w.macs[0].store().sync_pending().unwrap().blocked, 0);
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    let initial = holds(&w.macs[0]).pop().unwrap();
    assert!(initial["owner_millis"][0].as_u64().unwrap() > 0);
    let mut seed = 91u64;
    for i in 0..24 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        let mac = (seed >> 63) as usize;
        let url = format!("https://page{i}.test");
        w.macs[mac].edit(|x| x.set_tab_url(&id, &url).unwrap());
        if seed % 3 == 0 {
            w.reopen(mac);
        }
        w.send(mac);
        let p = w.macs[mac].store().sync_pending().unwrap();
        assert_eq!(p.blocked, u64::from(mac == 0));
        assert_eq!(p.examples.len(), p.blocked as usize);
        assert_eq!(holds(&w.macs[mac]).len(), 1);
    }
    let saved = holds(&w.macs[0]).pop().unwrap();
    for name in ["before", "owner_millis", "generation"] {
        assert_eq!(initial[name], saved[name]);
    }
    assert_eq!(saved["fields"], serde_json::json!(["kind", "title"]));
    w.macs[0].edit(|x| x.rename_tab(&id, "Again").unwrap());
    let last = holds(&w.macs[0]).pop().unwrap();
    assert_eq!(last["owner_millis"][0], initial["owner_millis"][0]);
    assert!(
        last["owner_millis"][1].as_u64().unwrap() > initial["owner_millis"][1].as_u64().unwrap()
    );
    w.macs[0].edit(|x| x.rename_tab(&id, "").unwrap());
    w.macs[0].edit(|x| x.set_tab_url(&id, "https://shared.test").unwrap());
    assert!(holds(&w.macs[0]).is_empty());
}

#[test]
fn a_new_generation_cannot_discard_the_held_edit() {
    let (mut w, id, _) = future_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    let saved = holds(&w.macs[0]);
    recreate_from_peer(&mut w, &id, |w| {
        w.reopen(0);
        assert_eq!(holds(&w.macs[0]), saved);
        assert_eq!(
            w.macs[0].workspace.items[&id].title.as_deref(),
            Some("Mine")
        );
    });
}

fn recreate_from_peer(w: &mut World, id: &str, mut received: impl FnMut(&mut World)) {
    let body = w.macs[0].shared()[&Key::v1("item", id)].clone();
    for (verb, body) in [(Verb::Delete, None), (Verb::Restore, Some(body))] {
        let state = w.macs[0].store().sync_state().unwrap();
        w.clock += 10;
        let body = body.map(|raw| {
            let mut item: ararat_core::sync::records::ItemBody =
                serde_json::from_slice(&raw).unwrap();
            item.membership.hlc = ararat_core::model::Hlc {
                millis: w.clock,
                counter: 0,
                node: hex(&device(&C)),
            };
            serde_json::to_vec(&item).unwrap()
        });
        let op = Operation {
            key: Key::v1("item", id),
            verb,
            body,
        };
        w.relay
            .append(seal(&state, &w.relay.epoch, &C, vec![op], w.clock));
        w.receive(0).unwrap();
        received(w);
    }
}

#[test]
fn a_later_reader_can_apply_or_discard_the_held_title() {
    for send in [true, false] {
        let (mut w, id, key) = future_tab();
        w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
        w.reopen(0);
        let m = &w.macs[0];
        let saved = holds(m).pop().unwrap();
        let mut latest: serde_json::Value = serde_json::from_slice(&m.shared()[&key]).unwrap();
        if send {
            let bytes: Vec<u8> = serde_json::from_value(saved["after"].clone()).unwrap();
            let edit: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(saved["fields"], serde_json::json!(["title"]));
            latest["title"] = edit["title"].clone();
            future(&mut w, &key, &serde_json::to_vec(&latest).unwrap());
        }
        let db = rusqlite::Connection::open(&w.macs[0].path).unwrap();
        assert_eq!(
            db.execute("DELETE FROM sync_outbox WHERE status='blocked'", [])
                .unwrap(),
            1
        );
        let shared: serde_json::Value = serde_json::from_slice(&w.macs[1].shared()[&key]).unwrap();
        assert_eq!(shared["color"], 3);
        assert_eq!(shared["title"], if send { "Mine" } else { "Later" });
        assert!(holds(&w.macs[0]).is_empty());
    }
}

#[test]
fn one_size_example_and_one_version_example_are_visible_together() {
    let (mut w, id, _) = future_tab();
    w.macs[0].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    w.macs[0].open_tab(&format!("https://big.test/{}", "a".repeat(LOG_LIMIT)));
    w.send(0);
    let p = w.macs[0].store().sync_pending().unwrap();
    assert_eq!((p.blocked, p.oversized), (1, 1));
    assert!(p.examples.iter().any(|s| s.contains("Update Ararat")));
    assert!(p.examples.iter().any(|s| s.contains("too large")));
}

#[test]
fn a_later_hold_field_survives_restart_receipt_and_another_edit() {
    let mut w = World::with_members(3, 2);
    let key = Key {
        schema: 2,
        ..Key::v1("key_binding", "new_tab")
    };
    future(&mut w, &key, b"null");
    w.macs[0].edit(|x| x.set_key_binding("new_tab", None).unwrap());
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sync-v1/held.json")).unwrap();
    let mut stored = holds(&w.macs[0]).pop().unwrap();
    stored["owner_millis"] = fixture["owner_millis"].clone();
    stored["extension"] = fixture["extension"].clone();
    assert_eq!(stored, fixture);
    rusqlite::Connection::open(&w.macs[0].path)
        .unwrap()
        .execute(
            "UPDATE sync_outbox SET intent=?1 WHERE status='blocked'",
            [serde_json::to_vec(&[&fixture]).unwrap()],
        )
        .unwrap();
    w.reopen(0);
    future(&mut w, &key, b"true");
    assert_eq!(holds(&w.macs[0]), vec![fixture.clone()]);
    w.macs[0].edit(|x| {
        x.set_key_binding("new_tab", Some(shortcut("y", true, true)))
            .unwrap()
    });
    let later = holds(&w.macs[0]).pop().unwrap();
    assert_eq!(later["extension"], fixture["extension"]);
    assert_eq!(later["owner_millis"][0], fixture["owner_millis"][0]);
}

#[test]
fn a_shared_parent_with_a_held_name_still_takes_new_children() {
    let mut w = World::with_members(3, 2);
    w.macs[0].edit(|x| {
        x.create_folder("folder", "Old", "home:pinned", 0, &[])
            .unwrap()
    });
    w.converge().unwrap();
    let key = Key {
        schema: 2,
        ..Key::v1("item_title", "folder")
    };
    future(&mut w, &key, b"true");
    w.macs[0].edit(|x| x.rename_folder("folder", "Mine").unwrap());
    w.macs[0].edit(|x| x.create_folder("child", "Child", "folder", 0, &[]).unwrap());
    w.send(0);
    w.receive(1).unwrap();
    assert_eq!(
        w.macs[1].workspace.items["child"]
            .membership
            .parent
            .as_deref(),
        Some("folder")
    );
    assert_eq!(
        w.macs[1].workspace.items["folder"].title.as_deref(),
        Some("Old")
    );
    assert_eq!(holds(&w.macs[0]).len(), 1);
}

#[test]
fn a_held_archive_deletion_does_not_stop_the_next_page_of_clear() {
    let (mut w, id, _) = future_tab();
    w.macs[0].edit(|x| x.archive_item(&id).unwrap());
    let mut ids = vec![id.clone()];
    let template = w.macs[0].open_tab("https://clear.test");
    w.macs[0].edit(|x| {
        let mut ops = Vec::new();
        for i in 0..64 {
            let mut tab = x.items[&template].clone();
            tab.id = format!("row-{i:03}");
            tab.membership.order = format!("V{i:08}z");
            ids.push(tab.id.clone());
            let op = Op::Put(Record::Item(tab));
            x.apply(&op);
            ops.push(op);
            ops.extend(x.archive_item(&ids[i + 1]).unwrap());
        }
        ops
    });
    w.send(0);
    w.receive(1).unwrap();
    w.macs[0].workspace = w.macs[0]
        .store()
        .confirm_clear(ids.clone())
        .unwrap()
        .unwrap();
    w.reopen(0);
    w.send(0);
    w.macs[0].workspace = w.macs[0].store().sync_advance_clear().unwrap().unwrap();
    w.send(0);
    w.receive(1).unwrap();
    assert!(w.macs[0].store().sync_advance_clear().unwrap().is_none());
    assert!(
        ids.iter()
            .all(|i| !w.macs[0].workspace.items.contains_key(i))
    );
    assert!(
        ids[1..]
            .iter()
            .all(|i| !w.macs[1].workspace.items.contains_key(i))
    );
    assert!(w.macs[1].workspace.items.contains_key(&id));
    assert_eq!(w.macs[0].store().sync_pending().unwrap().blocked, 1);
}

#[test]
fn random_edits_with_a_newer_writer_keep_each_macs_title_and_share_other_tabs() {
    let mut seed = 0x190dd271u64;
    let mut pick = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % n
    };
    let mut w = World::with_members(3, 2);
    let ids: Vec<_> = (0..6)
        .map(|i| w.macs[0].open_tab(&format!("https://seed{i}.test")))
        .collect();
    w.converge().unwrap();
    let mut expected = std::collections::BTreeMap::new();
    let mut shared = Vec::new();
    for round in 0..48 {
        let mac = pick(2);
        let id = ids[pick(ids.len())].clone();
        let key = Key {
            schema: 2,
            ..Key::v1("item_title", &id)
        };
        future(&mut w, &key, format!("{{\"round\":{round}}}").as_bytes());
        let title = format!("mine-{mac}-{round}");
        w.macs[mac].edit(|x| x.rename_tab(&id, &title).unwrap());
        expected.insert((mac, id), title);
        shared.push(w.macs[mac].open_tab(&format!("https://sent{round}.test")));
        if pick(2) == 0 {
            w.reopen(mac);
        }
        w.send(mac);
        if pick(5) == 0 {
            w.receive(1).unwrap();
            checkpoint(&mut w);
        }
    }
    w.settle().unwrap();
    for mac in 0..2 {
        w.reopen(mac);
        assert!(
            shared
                .iter()
                .all(|id| w.macs[mac].workspace.items.contains_key(id))
        );
        for ((author, id), value) in &expected {
            if mac == *author {
                assert_eq!(w.macs[mac].workspace.items[id].title.as_ref(), Some(value));
            }
        }
        assert_eq!(
            holds(&w.macs[mac]).len(),
            expected.keys().filter(|(author, _)| *author == mac).count()
        );
    }
}

#[test]
fn an_edit_while_pins_are_unavailable_survives_the_first_verified_receive() {
    let (mut w, id, _) = future_tab();
    w.reopen_without_pins(0);
    w.macs[0].edit(|ws| ws.rename_tab(&id, "Offline").unwrap());
    w.reopen(0);
    w.receive(0).unwrap();
    assert_eq!(
        w.macs[0].workspace.items[&id].title.as_deref(),
        Some("Offline")
    );
    assert_eq!(w.macs[0].store().sync_pending().unwrap().blocked, 1);
}

fn assert_no_visit(w: &World, id: &str) {
    for (index, mac) in w.macs.iter().enumerate() {
        assert!(mac.workspace.items.contains_key(id));
        assert!(!mac.shared().contains_key(&Key::v1("last_selected", id)));
        assert!(
            !mac.workspace.last_selected.contains_key(id),
            "Mac {index} memory"
        );
        let db = rusqlite::Connection::open(&mac.path).unwrap();
        let found: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE kind='last_selected' AND id=?1)",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!found, "Mac {index} database");
    }
}

fn recreate_without_visit(split: bool, separately: bool) {
    let mut w = World::new(2);
    let a = w.macs[0].open_tab("https://old.test");
    let mut ids = vec![a.clone()];
    if split {
        let b = w.macs[0].open_tab("https://other.test");
        w.macs[0].edit(|x| {
            x.make_split(&b, &a, ararat_core::model::SplitSide::Right)
                .unwrap()
                .0
        });
        let root = w.macs[0].workspace.outermost_split(&a).unwrap();
        w.macs[0].open_tab("https://keep.test");
        w.macs[0].edit(|x| x.archive_item(&root).unwrap());
        w.macs[0].edit(|x| x.restore_item("w", &root).unwrap());
        ids = vec![root, a, b];
    }
    let id = &ids[0];
    w.macs[0].open_tab("https://keep2.test");
    w.converge().unwrap();
    let saved: Vec<_> = ids
        .iter()
        .map(|i| Op::Put(Record::Item(w.macs[0].workspace.items[i].clone())))
        .collect();
    for m in &w.macs {
        assert!(m.workspace.last_selected.contains_key(id));
        assert!(m.shared().contains_key(&Key::v1("last_selected", id)));
    }
    w.macs[0].edit(|x| x.archive_item(id).unwrap());
    w.macs[0].edit(|x| x.delete_archive_item(id).unwrap());
    w.send(0);
    if separately {
        w.receive(1).unwrap();
        assert!(!w.macs[1].workspace.items.contains_key(id));
    }
    w.macs[0].edit(|x| {
        for op in &saved {
            x.apply(op);
        }
        saved
    });
    w.send(0);
    w.receive(1).unwrap();
    assert_no_visit(&w, id);
    w.reopen(1);
    w.reopen(0);
    assert_no_visit(&w, id);
    assert!(!w.sync(1).unwrap());
    w.converge().unwrap();
    assert_no_visit(&w, id);
}

#[test]
fn tab_recreated_in_one_receive() {
    recreate_without_visit(false, false);
}
#[test]
fn tab_recreated_in_two_receives() {
    recreate_without_visit(false, true);
}
#[test]
fn split_recreated_in_one_receive() {
    recreate_without_visit(true, false);
}
#[test]
fn split_recreated_in_two_receives() {
    recreate_without_visit(true, true);
}

#[test]
fn recreation_discards_a_held_page_without_reviving_the_old_visit() {
    for pane in [false, true] {
        let (mut w, id, _) = future_page(pane);
        w.macs[1].edit(|x| x.set_tab_url(&id, "https://held.test").unwrap());
        assert_eq!(holds(&w.macs[1]).len(), 1);
        w.send(1);
        recreate_from_peer(&mut w, &id, |_| {});
        for _ in 0..2 {
            w.receive(1).unwrap();
            assert!(holds(&w.macs[1]).is_empty());
            assert!(
                matches!(&w.macs[1].workspace.items[&id].kind, ararat_core::model::ItemKind::Tab {url,..} if url == "https://shared.test")
            );
            assert_no_visit(&w, &id);
            w.reopen(1);
            w.send(1);
            w.receive(0).unwrap();
        }
    }
}

fn change_from_peer(w: &mut World, id: &str, change: &str) {
    use ararat_core::sync::records::{ItemBody, ItemBodyKind, ItemState};
    let key = Key::v1("item", id);
    let state = w.macs[0].store().sync_state().unwrap();
    let mut item: ItemBody = serde_json::from_slice(&w.macs[0].shared()[&key]).unwrap();
    w.clock += 10;
    let verb = match change {
        "delete" => Verb::Delete,
        "address" => {
            item.kind = ItemBodyKind::Tab {
                url: "https://theirs.test".into(),
                saved_title: None,
            };
            Verb::Put
        }
        "move" | "archive" => {
            if change == "move" {
                item.membership.hlc = ararat_core::model::Hlc {
                    millis: w.clock,
                    counter: 0,
                    node: hex(&device(&C)),
                };
                item.membership.parent = Some("home:pinned".into());
            } else {
                item.state = ItemState::Archived;
                item.archived_at = Some(w.clock);
            }
            Verb::Put
        }
        _ => unreachable!(),
    };
    let body = (verb != Verb::Delete).then(|| serde_json::to_vec(&item).unwrap());
    w.relay.append(seal(
        &state,
        &w.relay.epoch,
        &C,
        vec![Operation { key, verb, body }],
        w.clock,
    ));
    w.receive(0).unwrap();
    w.receive(1).unwrap();
}

#[test]
fn visits_follow_the_shared_row_and_a_later_title_uses_the_new_baseline() {
    for pane in [false, true] {
        for change in ["move", "archive", "delete", "address"] {
            let (mut w, id, _) = future_page(pane);
            let key = Key::v1("item", &id);
            w.macs[1].edit(|x| x.set_tab_url(&id, "https://held.test").unwrap());
            assert_eq!(holds(&w.macs[1]).len(), 1);
            w.send(1);
            change_from_peer(&mut w, &id, change);
            for _ in 0..2 {
                assert!(holds(&w.macs[1]).is_empty(), "{pane} {change}");
                assert_eq!(
                    w.macs[1].local().get(&key),
                    w.macs[0].local().get(&key),
                    "{pane} {change}"
                );
                w.reopen(1);
                w.receive(1).unwrap();
            }
            if change == "address" {
                let latest = w.macs[1].shared()[&key].clone();
                w.macs[1].edit(|x| x.rename_tab(&id, "Mine").unwrap());
                assert_eq!(holds(&w.macs[1])[0]["before"], serde_json::json!(latest));
            }
        }
    }
}

#[test]
fn an_owner_edit_and_visits_keep_the_local_row_while_the_shared_row_changes() {
    let (mut w, id, _) = future_tab();
    let key = Key::v1("item", &id);
    w.macs[1].edit(|x| x.set_tab_url(&id, "https://held.test").unwrap());
    w.macs[1].edit(|x| x.rename_tab(&id, "Mine").unwrap());
    w.send(1);
    let saved = w.macs[1].local()[&key].clone();
    for change in ["move", "archive", "delete"] {
        let previous = w.macs[1].shared();
        change_from_peer(&mut w, &id, change);
        w.reopen(1);
        w.receive(1).unwrap();
        let m = &w.macs[1];
        assert_ne!(m.shared().get(&key), previous.get(&key));
        assert_eq!(m.shared().get(&key), w.macs[0].shared().get(&key));
        assert_eq!(m.local()[&key], saved);
        let p = m.store().sync_pending().unwrap();
        assert_eq!((p.blocked, p.examples.len()), (1, 1));
    }
}

#[test]
fn held_activity_yields_to_a_new_shared_time() {
    let mut w = World::with_members(3, 2);
    let id = w.macs[0].open_tab("https://first.test");
    let keep = w.macs[0].open_tab("https://keep.test");
    w.converge().unwrap();
    let key = Key::v1("last_selected", &id);
    future(
        &mut w,
        &Key {
            schema: 2,
            ..key.clone()
        },
        br#"{"at":1}"#,
    );
    w.clock += 3_600_000;
    w.receive(0).unwrap();
    w.macs[0].edit(|x| x.select_item("w", &id).unwrap());
    assert_eq!(holds(&w.macs[0]).len(), 1);
    assert_eq!(w.macs[0].store().sync_pending().unwrap().blocked, 0);
    w.macs[0].edit(|x| x.select_item("w", &keep).unwrap());
    let at = w.clock / 60_000 - 5;
    future(&mut w, &key, &serde_json::to_vec(&at).unwrap());
    w.reopen(0);
    w.receive(0).unwrap();
    assert!(holds(&w.macs[0]).is_empty());
    assert_eq!(w.macs[0].workspace.last_selected[&id], at * 60_000);
}
