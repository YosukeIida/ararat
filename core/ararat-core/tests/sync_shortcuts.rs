mod sync_support;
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
fn unknown_commands_survive_reset_restart_and_a_later_send() {
    let (mut w, _) = World::with_shared_tab();
    let state = w.macs[1].store().sync_state().unwrap();
    let chord = shortcut("y", true, true);
    let reserved = shortcut("q", true, false);
    let default = shortcut("t", true, false);
    let ops = [
        ("a_reader", Some(&chord)),
        ("pin_tab", Some(&chord)),
        ("zz_reader", Some(&chord)),
        ("removed_command", None),
        ("new_tab", Some(&reserved)),
        ("copy_link", Some(&default)),
    ]
    .map(|(id, value)| Operation {
        key: Key::v1("key_binding", id),
        verb: Verb::Put,
        body: Some(serde_json::to_vec(&value).unwrap()),
    });
    w.clock += 1;
    w.relay.append(seal_fields(
        &state,
        &w.relay.epoch,
        &B,
        ops.to_vec(),
        w.clock,
    ));
    w.receive(0).unwrap();
    w.reopen(0);
    let ws = &w.macs[0].workspace;
    assert!(ws.key_binding("a_reader").is_err());
    let mut known = ws.clone();
    let saved = known.key_binding_overrides.remove("a_reader").unwrap();
    known
        .key_binding_overrides
        .insert("close_tab".into(), saved);
    assert_eq!(known.key_binding("close_tab").unwrap(), Some(chord.clone()));
    assert_eq!(known.key_binding("pin_tab").unwrap(), None);
    known.key_binding_overrides.remove("close_tab");
    assert_eq!(known.key_binding("pin_tab").unwrap(), Some(chord));
    assert!(
        ws.key_bindings()
            .iter()
            .any(|b| b.command.id == "pin_tab" && !b.conflicting && b.key.is_some())
    );
    assert_eq!(ws.key_binding("copy_link").unwrap(), Some(default));
    assert_eq!(ws.key_binding("new_tab").unwrap(), None);
    assert_eq!(ws.key_binding_overrides["new_tab"], Some(reserved));
    let mac = &mut w.macs[0];
    mac.edit(|x| x.reset_key_binding("copy_link").unwrap());
    assert_eq!(
        mac.workspace.key_binding("new_tab").unwrap(),
        Some(shortcut("t", true, false))
    );
    mac.edit(|x| x.reset_all_key_bindings());
    mac.open_tab("https://later.test");
    w.send(0);
    w.reopen(0);
    let m = &w.macs[0];
    for i in [0, 2, 3] {
        assert_eq!(m.shared()[&ops[i].key], ops[i].body.clone().unwrap());
        assert!(
            m.workspace
                .key_binding_overrides
                .contains_key(&ops[i].key.id)
        );
    }
    assert_eq!(m.workspace.key_binding_overrides.len(), 3);
    assert_eq!(m.store().sync_pending().unwrap().queued, 0);
}

#[test]
fn a_removed_command_is_not_offered_for_publication() {
    let mut ws = Workspace::default();
    ws.key_binding_overrides
        .insert("removed_command".into(), Some(shortcut("q", true, false)));
    let preview = initial::preview(
        [0; 16],
        &ws,
        &LogState::default(),
        &initial::Choices::default(),
    )
    .unwrap();
    assert!(preview.added.iter().all(|key| key.kind != "key_binding"));
    assert!(
        !preview
            .review()
            .unwrap()
            .to_string()
            .contains("removed_command")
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
