mod sync_support;

use ararat_core::{
    model::{Hlc, Membership},
    sync::{
        merge::{self, State},
        records::{ItemBody, ItemBodyKind, ItemState, SpaceBody, expand, parse},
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
        retention: None,
        archived_at: None,
    }
}

fn tab() -> ItemBodyKind {
    ItemBodyKind::Tab {
        url: "https://example.test".into(),
        saved_title: None,
    }
}

struct Commit {
    dot: merge::Dot,
    seen: Vec<merge::Dot>,
    clock: Clock,
    operations: Vec<Operation>,
}

fn commit(
    before: &State,
    writer: &[u8; 32],
    seq: u64,
    seen: &[merge::Dot],
    millis: u64,
    operations: Vec<Operation>,
) -> Commit {
    let device = device(writer);
    let rows = before.winners();
    let operations = operations
        .iter()
        .flat_map(|op| {
            let current = rows.get(&op.key).and_then(|e| e.operation.body.as_deref());
            expand(op, current).unwrap()
        })
        .collect();
    Commit {
        dot: merge::Dot {
            epoch: 1,
            device,
            incarnation: [1; 16],
            seq,
        },
        seen: seen.to_vec(),
        clock: Clock {
            millis,
            counter: 0,
            device,
        },
        operations,
    }
}

fn merged<'a>(base: &State, commits: impl IntoIterator<Item = &'a Commit>) -> State {
    let mut state = base.clone();
    for c in commits {
        state
            .merge_verified(c.dot, &c.seen, c.clock, c.operations.clone())
            .unwrap();
    }
    state
}

fn start() -> (State, merge::Dot) {
    let space = SpaceBody {
        profile: hex(&PROFILE.0),
        title: "Workspace".into(),
        order: "V".into(),
        icon: None,
        look: None,
        pinned: "place:pinned".into(),
        today: "place:today".into(),
        favorites: "place:favorites".into(),
    };
    let first = commit(
        &State::default(),
        &A,
        1,
        &[],
        10,
        vec![
            put(Key::v1("space", "place"), Verb::Create, space),
            put(
                Key::v1("item", "tab"),
                Verb::Create,
                item(&A, 10, "place:today", tab()),
            ),
        ],
    );
    (merged(&State::default(), [&first]), first.dot)
}

fn row_fields() -> Vec<Operation> {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    data.as_array()
        .unwrap()
        .iter()
        .filter(|case| {
            matches!(
                case["kind"].as_str().unwrap(),
                "space" | "item" | "routing_rule" | "settings"
            )
        })
        .flat_map(|case| {
            let id = case["id"].as_str().unwrap();
            case["fields"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(kind, body)| Operation {
                    key: Key::v1(kind, id),
                    verb: if case["kind"] == "settings" {
                        Verb::Put
                    } else {
                        Verb::Create
                    },
                    body: Some(body.as_str().unwrap().as_bytes().to_vec()),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn restore_cannot_beat_an_unseen_delete_but_can_observe_both_deletes() {
    let (base, first) = start();
    let key = Key::v1("item", "tab");
    let restore = |seed, time| {
        let row = item(seed, time, "place:today", tab());
        vec![put(key.clone(), Verb::Restore, row)]
    };
    let a_delete = commit(&base, &A, 2, &[first], 20, vec![delete(&key)]);
    let b_delete = commit(&base, &B, 1, &[first], 21, vec![delete(&key)]);
    let early = commit(&base, &A, 3, &[a_delete.dot], 22, restore(&A, 22));
    let mut results = Vec::new();
    for order in [
        [&a_delete, &early, &b_delete],
        [&b_delete, &a_delete, &early],
    ] {
        let state = merged(&base, order);
        assert_eq!(state.winners()[&key].operation.verb, Verb::Delete);
        let later = commit(&state, &B, 2, &[early.dot], 23, restore(&B, 23));
        let state = merged(&state, [&later]);
        assert_eq!(state.winners()[&key].operation.verb, Verb::Restore);
        results.push(state);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn concurrent_delete_discards_edits_and_old_activity_before_restore() {
    let (base, first) = start();
    let key = Key::v1("item", "tab");
    let activity = Key::v1("last_selected", "tab");
    let left = commit(&base, &A, 2, &[first], 20, vec![delete(&key)]);
    let right = commit(
        &base,
        &B,
        1,
        &[first],
        30,
        vec![
            put(
                key.clone(),
                Verb::Put,
                item(&B, 30, "place:pinned", tab()),
            ),
            put(activity.clone(), Verb::Put, 900),
        ],
    );
    let mut results = Vec::new();
    for order in [[&left, &right], [&right, &left]] {
        let state = merged(&base, order);
        assert_eq!(state.winners()[&key].operation.verb, Verb::Delete);
        assert!(!state.frontiers().contains_key(&activity));
        let restore = commit(
            &state,
            &A,
            3,
            &[right.dot],
            40,
            vec![
                put(
                    key.clone(),
                    Verb::Restore,
                    item(&A, 40, "place:today", tab()),
                ),
                put(activity.clone(), Verb::Put, 1),
            ],
        );
        let state = merged(&state, [&restore]);
        assert_eq!(
            state.winners()[&activity].operation.body.as_deref(),
            Some(&b"1"[..])
        );
        assert_eq!(state.frontiers()[&activity].len(), 1);
        results.push(state);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn reset_assign_selection_max_and_unknown_tombstones_survive_in_either_order() {
    let (base, first) = start();
    let activity = Key::v1("last_selected", "tab");
    let binding = Key::v1("key_binding", "new_tab");
    let unknown = Key {
        schema: 2,
        ..binding.clone()
    };
    let opaque = Key {
        kind: "opaque-vendor-kind".into(),
        schema: 3,
        id: "not/a/path".into(),
    };
    let future = b"{ \"future\": 1 }".to_vec();
    let used = commit(
        &base,
        &A,
        2,
        &[first],
        11,
        vec![put(activity.clone(), Verb::Put, 200)],
    );
    let base = merged(&base, [&used]);
    let reset = commit(
        &base,
        &A,
        3,
        &[used.dot],
        12,
        vec![delete(&binding), put(activity.clone(), Verb::Put, 100)],
    );
    let assign = commit(
        &base,
        &B,
        1,
        &[used.dot],
        13,
        vec![
            put(binding.clone(), Verb::Put, serde_json::Value::Null),
            delete(&unknown),
            Operation {
                key: opaque.clone(),
                verb: Verb::Put,
                body: Some(future.clone()),
            },
        ],
    );
    let mut results = Vec::new();
    for order in [[&reset, &assign], [&assign, &reset]] {
        let state = merged(&base, order);
        let rows = state.winners();
        assert_eq!(rows[&binding].operation.verb, Verb::Put);
        assert_eq!(
            rows[&activity].operation.body.as_deref(),
            Some(&b"200"[..])
        );
        assert_eq!(rows[&unknown].operation.body, None);
        assert_eq!(rows[&opaque].operation.body.as_ref(), Some(&future));
        results.push(state);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn incomplete_groups_are_atomic() {
    let fields = row_fields();
    let clock = Clock {
        millis: 1000,
        counter: 0,
        device: device(&A),
    };
    let dot = merge::Dot {
        epoch: 1,
        device: device(&A),
        incarnation: [1; 16],
        seq: 1,
    };
    let check = |operations: Vec<Operation>, accepted: bool, case: &str| {
        let mut state = State::default();
        let result = state.merge_verified(dot, &[], clock, operations);
        assert_eq!(result.is_ok(), accepted, "{case}: {result:?}");
        if !accepted {
            assert_eq!(state, State::default(), "{case}");
        }
    };
    check(fields.clone(), true, "complete");
    for (i, field) in fields.iter().enumerate() {
        let mut duplicate = fields.clone();
        duplicate.push(field.clone());
        check(duplicate, false, &format!("{} twice", field.key.kind));
        if field.verb != Verb::Create {
            continue;
        }
        let mut missing = fields.clone();
        missing.remove(i);
        check(missing, false, &format!("{} missing", field.key.kind));
        let mut mixed = fields.clone();
        mixed[i].verb = Verb::Put;
        check(mixed, false, &format!("{} mixed verb", field.key.kind));
        let mut newer = fields.clone();
        newer[i].key.schema = 2;
        check(newer, false, &format!("{} in schema 2", field.key.kind));
    }
}

#[test]
fn a_field_alone_cannot_rename_a_missing_tab() {
    let mut state = State::default();
    let mut rename = commit(&state, &A, 1, &[], 10, vec![]);
    rename.operations.push(put(Key::v1("item_title", "missing"), Verb::Put, "New name"));
    assert!(state.merge_verified(rename.dot, &[], rename.clock, rename.operations).is_err());
    assert_eq!(state, State::default());
}

#[test]
fn every_field_is_required_for_restore() {
    let (base, first) = start();
    let key = Key::v1("item", "tab");
    let gone = commit(&base, &B, 1, &[first], 20, vec![delete(&key)]);
    let state = merged(&base, [&gone]);
    let row = item(&B, 30, "place:today", tab());
    let restore = commit(
        &state,
        &B,
        2,
        &[],
        30,
        vec![put(key, Verb::Restore, row)],
    );
    for i in 1..restore.operations.len() {
        let mut partial = restore.operations.clone();
        partial.remove(i);
        let mut target = state.clone();
        assert!(
            target
                .merge_verified(restore.dot, &[], restore.clock, partial)
                .is_err()
        );
        assert_eq!(target, state);
    }
    merged(&state, [&restore]);
}

#[test]
fn an_item_generation_does_not_mix_concurrent_creations() {
    let (base, first) = start();
    let key = Key::v1("item", "shared");
    let title = Key::v1("item_title", "shared");
    let folder = item(&B, 21, "place:pinned", ItemBodyKind::Folder);
    let page = item(&A, 20, "place:pinned", tab());
    let a = commit(
        &base,
        &A,
        2,
        &[first],
        20,
        vec![put(key.clone(), Verb::Create, page)],
    );
    let mut edit = commit(&base, &A, 3, &[a.dot], 30, vec![]);
    edit.operations = vec![put(title, Verb::Put, "old")];
    let b = commit(
        &base,
        &B,
        1,
        &[first],
        21,
        vec![put(key.clone(), Verb::Create, &folder)],
    );
    let mut results = Vec::new();
    for order in [[&a, &edit, &b], [&b, &a, &edit]] {
        let state = merged(&base, order);
        assert_eq!(
            state.winners()[&key].operation.body,
            Some(serde_json::to_vec(&folder).unwrap())
        );
        assert!(
            !state
                .frontiers()
                .contains_key(&Key::v1("item_page", "shared"))
        );
        results.push(state);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn concurrent_edits_to_two_fields_of_a_row_are_both_kept() {
    let fields = row_fields();
    let mut create = commit(&State::default(), &A, 1, &[], 10, vec![]);
    create.operations = fields.clone();
    let base = merged(&State::default(), [&create]);
    let edits: Vec<_> = fields
        .iter()
        .filter(|op| {
            !matches!(op.key.kind.as_str(), "item" | "space" | "routing_rule")
        })
        .map(|op| Operation {
            verb: Verb::Put,
            ..op.clone()
        })
        .collect();
    for (i, a) in edits.iter().enumerate() {
        for b in edits[i + 1..].iter().filter(|b| b.key.id == a.key.id) {
            let write = |seed, seq, millis, op: &Operation| {
                let mut c = commit(&base, seed, seq, &[create.dot], millis, vec![]);
                c.operations = vec![op.clone()];
                c
            };
            let left = write(&A, 2, 20, a);
            let right = write(&B, 1, 30, b);
            let one = merged(&base, [&left, &right]);
            assert_eq!(one, merged(&base, [&right, &left]));
            for c in [&left, &right] {
                let kept = &one.frontiers()[&c.operations[0].key];
                assert_eq!((kept.len(), kept[0].dot), (1, c.dot));
            }
        }
    }
}

#[test]
fn signed_setting_pairs_and_resets_are_independent() {
    let settings: Vec<_> = row_fields()
        .into_iter()
        .filter(|op| op.key.id == "workspace")
        .collect();
    let key = Key::v1("settings", "workspace");
    let write = |seed, seq, seen: &[merge::Dot], op: Operation| {
        let mut c = commit(&State::default(), seed, seq, seen, 10 + seq, vec![]);
        c.operations = vec![op];
        c
    };
    for (i, a) in settings.iter().enumerate() {
        for b in &settings[i + 1..] {
            let left = write(&A, 1, &[], a.clone());
            let right = write(&B, 1, &[], b.clone());
            let reset = write(&A, 2, &[right.dot], delete(&a.key));
            for order in [[&left, &right, &reset], [&right, &left, &reset]] {
                let state = merged(&State::default(), order);
                let row = &state.winners()[&key].operation;
                assert_eq!(expand(row, None).unwrap(), [b.clone()]);
            }
        }
    }
}

#[test]
fn unknown_bodies_allow_127_levels_of_arrays_and_objects() {
    let key = Key::v1("ext_item_future", "tab");
    for n in [126, 127] {
        let body = format!("{{\"a\":{}0{}}}", "[".repeat(n), "]".repeat(n));
        assert_eq!(parse(&key, body.as_bytes()).is_ok(), n == 126);
    }
}

#[test]
fn concurrent_values_compare_millis_counter_device_then_sequence() {
    use ararat_core::sync::merge::Dot;
    let key = Key {
        kind: "future".into(),
        id: "x".into(),
        schema: 2,
    };
    let edit = |millis, counter, device, seq, n| {
        let device = [device; 32];
        (
            Dot {
                epoch: 1,
                device,
                incarnation: [n; 16],
                seq,
            },
            Clock {
                millis,
                counter,
                device,
            },
        )
    };
    for (a, b) in [
        (edit(1, 9, 9, 9, 1), edit(2, 0, 1, 1, 2)),
        (edit(2, 0, 9, 9, 1), edit(2, 1, 1, 1, 2)),
        (edit(2, 1, 1, 9, 1), edit(2, 1, 2, 1, 2)),
        (edit(2, 1, 2, 1, 2), edit(2, 1, 2, 2, 1)),
    ] {
        let mut results = Vec::new();
        for pair in [[a, b], [b, a]] {
            let mut state = State::default();
            for (dot, clock) in pair {
                for seq in 1..dot.seq {
                    state
                        .merge_verified(
                            Dot { seq, ..dot },
                            &[],
                            Clock {
                                millis: 0,
                                counter: seq as u32,
                                device: dot.device,
                            },
                            vec![],
                        )
                        .unwrap();
                }
                state
                    .merge_verified(
                        dot,
                        &[],
                        clock,
                        vec![put(key.clone(), Verb::Put, dot.incarnation[0])],
                    )
                    .unwrap();
            }
            assert_eq!(state.winners()[&key].dot, b.0);
            assert_eq!(state.frontiers()[&key].len(), 2);
            results.push(state);
        }
        assert_eq!(results[0], results[1]);
    }
}

#[test]
fn review_merge_verified_dependent_before_root() {
    use ararat_core::sync::merge::Dot;
    let a = Dot {
        epoch: 1,
        device: [1; 32],
        incarnation: [1; 16],
        seq: 1,
    };
    let b = Dot {
        epoch: 1,
        device: [2; 32],
        incarnation: [2; 16],
        seq: 1,
    };
    let clock = |d: Dot, m| Clock {
        millis: m,
        counter: 0,
        device: d.device,
    };
    let body = item(&A, 20, "place:today", tab());
    let create = expand(&put(Key::v1("item", "x"), Verb::Create, body.clone()), None).unwrap();
    let raw = serde_json::to_vec(&body).unwrap();
    let mut changed = body.clone();
    changed.membership.order = "zz".into();
    let edit: Vec<_> = expand(&put(Key::v1("item", "x"), Verb::Put, changed), Some(&raw)).unwrap();
    let mut results = Vec::new();
    for early in [false, true] {
        let mut state = State::default();
        if early {
            assert!(
                state
                    .merge_verified(b, &[a], clock(b, 30), edit.clone())
                    .is_err()
            );
            assert_eq!(state, State::default());
        }
        state
            .merge_verified(a, &[], clock(a, 20), create.clone())
            .unwrap();
        state
            .merge_verified(b, &[a], clock(b, 30), edit.clone())
            .unwrap();
        assert_eq!(state.frontiers()[&Key::v1("item_place", "x")][0].dot, b);
        results.push(state);
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn same_writer_restore_observes_delete_and_rejects_invalid_positions() {
    use ararat_core::sync::merge::Dot;
    let key = Key::v1("item", "x");
    let a = Dot {
        epoch: 1,
        device: [1; 32],
        incarnation: [3; 16],
        seq: 1,
    };
    let b = Dot { seq: 2, ..a };
    let clock = |millis| Clock {
        millis,
        counter: 0,
        device: a.device,
    };
    let mut state = State::default();
    assert!(state.merge_verified(b, &[], clock(2), vec![]).is_err());
    state
        .merge_verified(a, &[], clock(1), vec![delete(&key)])
        .unwrap();
    let before = state.clone();
    assert!(
        state
            .merge_verified(a, &[], clock(1), vec![delete(&Key::v1("item", "other"))])
            .is_err()
    );
    assert!(state.merge_verified(b, &[b], clock(2), vec![]).is_err());
    assert!(
        state
            .merge_verified(
                a,
                &[],
                clock(1),
                vec![put(key.clone(), Verb::Create, "folder")]
            )
            .is_err()
    );
    assert_eq!(state, before);
    let restore = ararat_core::sync::records::expand(
        &put(
            key.clone(),
            Verb::Restore,
            item(&A, 2, "place:today", tab()),
        ),
        None,
    )
    .unwrap();
    state.merge_verified(b, &[], clock(2), restore).unwrap();
    assert_eq!(state.winners()[&key].operation.verb, Verb::Restore);
    assert_eq!(state.frontiers()[&key].len(), 1);
}
