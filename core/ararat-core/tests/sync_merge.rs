mod sync_support;

use ararat_core::{
    model::{Hlc, Lifecycle, Membership},
    sync::{
        merge::State,
        records::{ItemBody, ItemBodyKind, ItemState, SpaceBody},
        snapshot::{self, Purpose},
        wire::*,
    },
};
use serde::Serialize;
use sync_support::*;

fn put(key: Key, verb: Verb, body: impl Serialize) -> Operation {
    Operation {
        key,
        verb,
        body: Some(serde_json::to_vec(&body).unwrap()),
    }
}

fn delete(key: &Key) -> Operation {
    Operation {
        key: key.clone(),
        verb: Verb::Delete,
        body: None,
    }
}

fn item(seed: &[u8; 32], time: u64, parent: &str, kind: ItemBodyKind) -> ItemBody {
    ItemBody {
        profile: hex(&PROFILE.0),
        title: None,
        kind,
        membership: Membership {
            parent: Some(parent.into()),
            order: "V".into(),
            previous_parent: None,
            hlc: Hlc {
                millis: time,
                counter: 0,
                node: hex(&device(seed)),
            },
        },
        state: ItemState::Live,
        source_today: None,
    }
}

fn tab() -> ItemBodyKind {
    ItemBodyKind::Tab {
        url: "https://example.test".into(),
        saved_title: None,
    }
}

fn initial(epoch: &ararat_core::sync::crypto::Epoch) -> State {
    let mut state = State::default();
    let millis = 10;
    let profile = hex(&PROFILE.0);
    let space = SpaceBody {
        profile: profile.clone(),
        title: "Workspace".into(),
        order: "V".into(),
        icon: None,
        look: None,
        pinned: "place:pinned".into(),
        today: "place:today".into(),
        favorites: "place:favorites".into(),
    };
    let first = seal(
        &state,
        epoch,
        &A,
        vec![
            put(Key::v1("space", "place"), Verb::Create, space),
            put(
                Key::v1("profile_name", &profile),
                Verb::Put,
                serde_json::json!({"name":"Personal","user_renamed":false}),
            ),
            put(
                Key::v1("item", "folder"),
                Verb::Create,
                item(&A, millis, "place:pinned", ItemBodyKind::Folder),
            ),
            put(
                Key::v1("item", "tab"),
                Verb::Create,
                item(&A, millis, "place:today", tab()),
            ),
        ],
        millis,
    );
    apply(&mut state, epoch, &first, millis);
    state
}

#[test]
fn parent_delete_and_concurrent_child_create_converge_in_both_orders() {
    let (epoch, genesis, _, _) = fixture();
    let base = initial(&epoch);
    let left = seal(
        &base,
        &epoch,
        &A,
        vec![delete(&Key::v1("item", "folder"))],
        20,
    );
    let right = seal(
        &base,
        &epoch,
        &B,
        vec![put(
            Key::v1("item", "child"),
            Verb::Create,
            item(&B, 30, "folder", tab()),
        )],
        30,
    );
    let (_, bindings) = store(&temporary("merge-parent"), &A, &epoch, &genesis, "Default");
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let view = state.workspace(&bindings).unwrap();
        assert_eq!(view.items["child"].lifecycle, Lifecycle::Unloaded);
        assert_eq!(
            view.items["child"].membership.parent.as_deref(),
            Some("place:today")
        );
        assert_eq!(
            state.winners()[&Key::v1("item", "child")]
                .operation
                .body
                .as_ref()
                .unwrap(),
            &serde_json::to_vec(&item(&B, 30, "folder", tab())).unwrap()
        );
        results.push((state.frontiers(), view));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn restore_cannot_beat_an_unseen_delete_but_can_observe_both_deletes() {
    let (epoch, _, _, _) = fixture();
    let base = initial(&epoch);
    let key = Key::v1("item", "tab");
    let a_delete = seal(&base, &epoch, &A, vec![delete(&key)], 20);
    let b_delete = seal(&base, &epoch, &B, vec![delete(&key)], 21);
    let mut a = base.clone();
    apply(&mut a, &epoch, &a_delete, 100);
    let early_restore = seal(
        &a,
        &epoch,
        &A,
        vec![put(
            key.clone(),
            Verb::Restore,
            item(&A, 22, "place:today", tab()),
        )],
        22,
    );
    let mut results = Vec::new();
    for pair in [
        [&a_delete, &early_restore, &b_delete],
        [&b_delete, &a_delete, &early_restore],
    ] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        assert_eq!(state.winners()[&key].operation.verb, Verb::Delete);
        let correct = seal(
            &state,
            &epoch,
            &B,
            vec![put(
                key.clone(),
                Verb::Restore,
                item(&B, 23, "place:today", tab()),
            )],
            23,
        );
        apply(&mut state, &epoch, &correct, 100);
        assert_eq!(state.winners()[&key].operation.verb, Verb::Restore);
        let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [7; 16], &A).unwrap();
        assert_eq!(
            snapshot::verify(&epoch, &checkpoint, 100)
                .unwrap()
                .state()
                .frontiers(),
            state.frontiers()
        );
        results.push(state.frontiers());
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn reset_assign_selection_max_and_unknown_tombstones_survive_checkpoint_replay() {
    let (epoch, _, _, _) = fixture();
    let mut base = initial(&epoch);
    let activity = Key::v1("last_selected", "tab");
    let binding = Key::v1("key_binding", "new_tab");
    let original = seal(
        &base,
        &epoch,
        &A,
        vec![put(activity.clone(), Verb::Put, 200)],
        11,
    );
    apply(&mut base, &epoch, &original, 100);
    let unknown = Key {
        kind: "key_binding".into(),
        schema: 2,
        id: "new_tab".into(),
    };
    let opaque = Key {
        kind: "opaque-vendor-kind".into(),
        schema: 3,
        id: "not/a/path".into(),
    };
    let reset = seal(
        &base,
        &epoch,
        &A,
        vec![delete(&binding), put(activity.clone(), Verb::Put, 100)],
        12,
    );
    let assign = seal(
        &base,
        &epoch,
        &B,
        vec![
            put(binding.clone(), Verb::Put, serde_json::Value::Null),
            delete(&unknown),
            Operation {
                key: opaque.clone(),
                verb: Verb::Put,
                body: Some(b"{ \"future\": 1 }".to_vec()),
            },
        ],
        13,
    );
    let mut results = Vec::new();
    for pair in [[&reset, &assign], [&assign, &reset]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let winning = state.winners();
        assert_eq!(winning[&binding].operation.verb, Verb::Put);
        assert_eq!(
            winning[&activity].operation.body.as_deref(),
            Some(&b"200"[..])
        );
        assert_eq!(winning[&unknown].operation.body, None);
        assert_eq!(
            winning[&opaque].operation.body.as_deref(),
            Some(&b"{ \"future\": 1 }"[..])
        );
        let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [8; 16], &A).unwrap();
        assert_eq!(
            snapshot::verify(&epoch, &checkpoint, 100)
                .unwrap()
                .state()
                .frontiers(),
            state.frontiers()
        );
        results.push(state.frontiers());
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn malformed_supported_bodies_causal_gaps_and_future_clocks_cannot_advance_state() {
    let (epoch, _, _, _) = fixture();
    let state = initial(&epoch);
    for (clock, operation) in [
        (
            11,
            Operation {
                key: Key::v1("settings", "workspace"),
                verb: Verb::Put,
                body: Some(b"{}".to_vec()),
            },
        ),
        (
            20,
            put(
                Key::v1("item", "stray"),
                Verb::Create,
                item(&B, 20, "missing", tab()),
            ),
        ),
        (
            1_000_000,
            put(Key::v1("last_selected", "tab"), Verb::Put, 200),
        ),
    ] {
        let sealed = seal(&state, &epoch, &B, vec![operation], clock);
        let mut target = state.clone();
        assert!(
            target
                .admit(
                    &epoch,
                    epoch.open(&sealed.raw, &sealed.header.name).unwrap(),
                    100
                )
                .is_err()
        );
        assert_eq!(target, state);
    }
    let child = seal(
        &state,
        &epoch,
        &B,
        vec![put(
            Key::v1("item", "child"),
            Verb::Create,
            item(&B, 30, "folder", tab()),
        )],
        30,
    );
    let mut absent = State::default();
    assert!(
        absent
            .admit(
                &epoch,
                epoch.open(&child.raw, &child.header.name).unwrap(),
                100
            )
            .is_err()
    );
    assert!(absent.heads().is_empty());
}

#[test]
fn concurrent_pane_detaches_collapse_only_the_materialized_view() {
    use ararat_core::model::Orientation;
    let (epoch, genesis, _, _) = fixture();
    let mut base = initial(&epoch);
    let split_kind = ItemBodyKind::Split {
        orientation: Orientation::Horizontal,
        width_factors: vec![],
    };
    let split = item(&A, 11, "place:today", split_kind);
    let create = seal(
        &base,
        &epoch,
        &A,
        vec![
            put(Key::v1("item", "split"), Verb::Create, &split),
            put(
                Key::v1("item", "left"),
                Verb::Create,
                item(&A, 11, "split", tab()),
            ),
            put(
                Key::v1("item", "right"),
                Verb::Create,
                item(&A, 11, "split", tab()),
            ),
            put(
                Key::v1("item", "remaining"),
                Verb::Create,
                item(&A, 11, "split", tab()),
            ),
        ],
        11,
    );
    apply(&mut base, &epoch, &create, 100);
    let detach = |id, seed: &[u8; 32], time| {
        let mut detached = item(seed, time, "place:today", tab());
        detached.membership.previous_parent = Some("split".into());
        seal(
            &base,
            &epoch,
            seed,
            vec![put(Key::v1("item", id), Verb::Put, detached)],
            time,
        )
    };
    let left = detach("left", &A, 20);
    let right = detach("right", &B, 21);
    let (_, bindings) = store(&temporary("merge-split"), &A, &epoch, &genesis, "Default");
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let view = state.workspace(&bindings).unwrap();
        assert!(!view.items.contains_key("split"));
        assert_eq!(
            view.items["remaining"].membership.parent,
            split.membership.parent
        );
        assert_eq!(
            view.items["remaining"].membership.order,
            split.membership.order
        );
        let raw = &state.winners()[&Key::v1("item", "remaining")]
            .operation
            .body;
        assert_eq!(
            raw.as_ref().unwrap(),
            &serde_json::to_vec(&item(&A, 11, "split", tab())).unwrap()
        );
        let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [8; 16], &A).unwrap();
        let verified = snapshot::verify(&epoch, &checkpoint, 100).unwrap();
        assert_eq!(verified.state().frontiers(), state.frontiers());
        assert_eq!(verified.state().workspace(&bindings).unwrap(), view);
        results.push((state.frontiers(), view));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn concurrent_root_archive_and_restore_keep_independently_archived_nested_panes() {
    use ararat_core::model::Orientation;
    let (epoch, genesis, _, _) = fixture();
    let (_, bindings) = store(
        &temporary("nested-archive"),
        &A,
        &epoch,
        &genesis,
        "Default",
    );
    let mut base = initial(&epoch);
    let split = || ItemBodyKind::Split {
        orientation: Orientation::Horizontal,
        width_factors: vec![],
    };
    let root = item(&A, 11, "place:today", split());
    let mut independent = item(&A, 11, "inner", tab());
    independent.state = ItemState::Archived;
    independent.source_today = Some("place:today".into());
    let initial = seal(
        &base,
        &epoch,
        &A,
        vec![
            put(Key::v1("item", "outer"), Verb::Create, &root),
            put(
                Key::v1("item", "inner"),
                Verb::Create,
                item(&A, 11, "outer", split()),
            ),
            put(Key::v1("item", "independent"), Verb::Create, independent),
            put(
                Key::v1("item", "visible"),
                Verb::Create,
                item(&A, 11, "inner", tab()),
            ),
            put(
                Key::v1("item", "sibling"),
                Verb::Create,
                item(&A, 11, "outer", tab()),
            ),
        ],
        11,
    );
    apply(&mut base, &epoch, &initial, 100);
    let mut archived = root.clone();
    archived.state = ItemState::Archived;
    archived.source_today = Some("place:today".into());
    let root_key = Key::v1("item", "outer");
    let left = seal(
        &base,
        &epoch,
        &A,
        vec![put(root_key.clone(), Verb::Put, &archived)],
        20,
    );
    let right = seal(
        &base,
        &epoch,
        &B,
        vec![put(root_key.clone(), Verb::Put, archived)],
        21,
    );
    let mut right_state = base.clone();
    apply(&mut right_state, &epoch, &right, 100);
    assert_eq!(
        right_state
            .workspace(&bindings)
            .unwrap()
            .archive()
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>(),
        ["outer"]
    );
    let restore = seal(
        &right_state,
        &epoch,
        &B,
        vec![
            put(root_key, Verb::Put, root),
            put(Key::v1("last_selected", "outer"), Verb::Put, 20),
        ],
        22,
    );
    let mut results = Vec::new();
    for events in [[&left, &right, &restore], [&right, &restore, &left]] {
        let mut state = base.clone();
        for event in events {
            apply(&mut state, &epoch, event, 100);
        }
        let view = state.workspace(&bindings).unwrap();
        assert_eq!(
            view.archive()
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["independent"]
        );
        assert_eq!(
            view.items["visible"].membership.parent.as_deref(),
            Some("outer")
        );
        assert_eq!(
            view.outline("place:today")
                .iter()
                .filter(|(_, row)| row.id == "visible")
                .count(),
            1
        );
        let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [9; 16], &A).unwrap();
        let reopened = snapshot::verify(&epoch, &checkpoint, 100).unwrap();
        assert_eq!(reopened.state().frontiers(), state.frontiers());
        assert_eq!(reopened.state().workspace(&bindings).unwrap(), view);
        results.push((state.frontiers(), view));
    }
    assert_eq!(results[0], results[1]);
}
