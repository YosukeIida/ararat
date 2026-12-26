mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::Workspace,
    sync::{initial, merge::LogState, records, wire::*},
};
use sync_world::*;

#[test]
fn schema_one_checks_the_shape_even_when_the_command_is_unknown() {
    let binding = |id: &str| Key::v1("key_binding", id);
    for id in ["", "_x", "2x", "New", "a-b", "読", &"a".repeat(65)] {
        assert!(records::validate_key(&binding(id)).is_err(), "{id}");
    }
    for id in ["a", "show_space_1", &"a".repeat(64)] {
        assert!(records::parse(&binding(id), b"null").is_ok());
    }
    let key = binding("toggle_reader");
    for name in ["", "F5", "R", "\0", "\n", "\u{85}"] {
        assert!(
            records::parse(
                &key,
                &serde_json::to_vec(&shortcut(name, true, false)).unwrap()
            )
            .is_err()
        );
    }
    for name in ["q", "\t", "\r", "\u{1b}", "\u{7f}", "\u{f708}", "あ"] {
        assert!(
            records::parse(
                &key,
                &serde_json::to_vec(&shortcut(name, true, false)).unwrap()
            )
            .is_ok()
        );
    }
    assert!(
        records::parse(
            &key,
            &serde_json::to_vec(&shortcut("x", false, false)).unwrap()
        )
        .is_err()
    );
}

#[test]
fn a_later_command_with_an_explicit_binding_beats_an_earlier_default() {
    let mut ws = Workspace::default();
    let key = shortcut("w", true, false);
    ws.key_binding_overrides
        .insert("toggle_sidebar".into(), Some(key.clone()));
    assert_eq!(ws.key_binding("toggle_sidebar").unwrap(), Some(key));
    assert_eq!(ws.key_binding("close_tab").unwrap(), None);
    assert_eq!(ws.key_binding_overrides.len(), 1);
}

#[test]
fn unknown_commands_survive_reset_restart_and_a_later_send() {
    let mut world = World::with_members(3, 2);
    world.macs[0].open_tab("https://shared.test");
    world.settle().unwrap();
    let ops = [
        ("a_reader", shortcut("y", true, true)),
        ("zz_reader", shortcut("u", true, true)),
        ("copy_link", shortcut("t", true, false)),
    ]
    .map(|(id, value)| Operation {
        key: Key::v1("key_binding", id),
        verb: Verb::Put,
        body: Some(serde_json::to_vec(&value).unwrap()),
    });
    world.publish_as(C, &[A, B, C], ops.to_vec());
    world.receive(0).unwrap();
    world.reopen(0);
    let mac = &mut world.macs[0];
    assert!(mac.workspace.key_binding("a_reader").is_err());
    assert_eq!(
        mac.workspace.key_binding("copy_link").unwrap(),
        Some(shortcut("t", true, false))
    );
    mac.edit(|w| w.reset_all_key_bindings());
    mac.open_tab("https://later.test");
    world.converge().unwrap();
    for index in [0, 1] {
        world.reopen(index);
        let mac = &world.macs[index];
        let shared = mac.shared();
        for op in &ops[..2] {
            assert_eq!(shared[&op.key], op.body.clone().unwrap());
            assert!(mac.workspace.key_binding_overrides.contains_key(&op.key.id));
        }
        assert!(!shared.contains_key(&ops[2].key));
        assert_eq!(mac.workspace.key_binding_overrides.len(), 2);
        assert_eq!(mac.store().replica_pending().unwrap().edits, 0);
    }
}

#[test]
fn a_removed_command_is_not_offered_for_publication() {
    let mut ws = Workspace::default();
    for command in ["removed_command", "copy_link"] {
        ws.key_binding_overrides
            .insert(command.into(), Some(shortcut("y", true, true)));
    }
    let preview = initial::preview(
        [0; 16],
        &ws,
        &LogState::default(),
        &initial::Choices::default(),
    )
    .unwrap();
    let offered: Vec<_> = preview
        .added
        .iter()
        .filter(|key| key.kind == "key_binding")
        .map(|key| key.id.as_str())
        .collect();
    assert_eq!(offered, ["copy_link"]);
    let review = preview.review().unwrap().to_string();
    assert!(!review.contains("removed_command"));
}

#[test]
fn records_of_an_unknown_kind_or_version_stay_whole() {
    let mut world = World::with_members(3, 2);
    let tab = world.macs[0].open_tab("https://shared.test");
    world.settle().unwrap();
    let body = b"{ \"future\": 1.0 }".to_vec();
    let newer = Key {
        schema: 2,
        ..Key::v1("later_kind", "not/a/path")
    };
    let kept = [newer, Key::v1("ext_item_note", &tab)];
    let ops = kept.iter().map(|key| Operation {
        key: key.clone(),
        verb: Verb::Put,
        body: Some(body.clone()),
    });
    world.publish_as(C, &[A, B, C], ops.collect());
    world.settle().unwrap();
    world.reopen(0);
    world.macs[0].edit(|w| w.rename_tab(&tab, "Mine").unwrap());
    world.settle().unwrap();
    for index in [0, 1] {
        world.reopen(index);
        let mac = &world.macs[index];
        for key in &kept {
            assert_eq!(mac.shared()[key], body, "{key:?}");
        }
        assert_eq!(mac.workspace.items[&tab].title.as_deref(), Some("Mine"));
    }
}

#[test]
fn an_edit_is_sent_beside_a_newer_version_of_the_same_row() {
    let mut world = World::with_members(3, 2);
    let current = Key::v1("key_binding", "new_tab");
    let newer = Key { schema: 2, ..current.clone() };
    let body = b"{ \"future\": 1.0 }".to_vec();
    let row = Operation { key: newer.clone(), verb: Verb::Put, body: Some(body.clone()) };
    world.publish_as(C, &[A, B, C], vec![row]);
    world.settle().unwrap();
    world.reopen(0);
    assert!(world.macs[0].workspace.key_binding_overrides.is_empty());
    world.macs[0].edit(|w| w.set_key_binding("new_tab", None).unwrap());
    world.reopen(0);
    assert_eq!(world.macs[0].workspace.key_binding_overrides["new_tab"], None);
    world.settle().unwrap();
    for index in [0, 1] {
        world.reopen(index);
        let mac = &world.macs[index];
        assert_eq!(mac.workspace.key_binding_overrides["new_tab"], None);
        assert_eq!(mac.shared()[&current], b"null");
        assert_eq!(mac.shared()[&newer], body);
        assert_eq!(mac.store().replica_pending().unwrap().edits, 0);
    }
    world.macs[0].edit(|w| w.reset_key_binding("new_tab").unwrap());
    world.settle().unwrap();
    for index in [0, 1] {
        world.reopen(index);
        let mac = &world.macs[index];
        assert!(!mac.workspace.key_binding_overrides.contains_key("new_tab"));
        let shared = mac.shared();
        assert!(!shared.contains_key(&current));
        assert_eq!(shared.get(&newer), Some(&body));
    }
    world.macs[1].edit(|w| w.set_key_binding("new_tab", None).unwrap());
    world.settle().unwrap();
    for mac in &world.macs {
        assert_eq!(mac.shared()[&current], b"null");
        assert_eq!(mac.shared()[&newer], body);
        assert_eq!(mac.workspace.key_binding_overrides["new_tab"], None);
    }
}

#[test]
fn the_group_can_rotate_after_a_reset_beside_a_newer_version() {
    let mut world = World::with_members(3, 2);
    let newer = Key { schema: 2, ..Key::v1("key_binding", "new_tab") };
    let row = Operation { key: newer, verb: Verb::Put, body: Some(b"{}".to_vec()) };
    world.publish_as(C, &[A, B, C], vec![row]);
    world.settle().unwrap();
    let rotate = |world: &World| world.macs[0].store()
        .with_replica(|r| Ok(r.rotation_base(&CONTENT, &[9; 32])?))
        .map(|_| ());
    world.macs[0].edit(|w| w.set_key_binding("new_tab", None).unwrap());
    world.settle().unwrap();
    rotate(&world).unwrap();
    world.macs[0].edit(|w| w.reset_key_binding("new_tab").unwrap());
    world.settle().unwrap();
    rotate(&world).unwrap();
}
