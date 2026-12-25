mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{model::Workspace, sync::{records, wire::*}};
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
