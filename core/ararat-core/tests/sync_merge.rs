mod sync_support;

use ararat_core::{
    model::{Hlc, Membership},
    sync::{
        records::{ItemBody, ItemBodyKind, ItemState},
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

#[test]
fn concurrent_values_compare_millis_counter_device_then_sequence() {
    use ararat_core::sync::merge::{Dot, State};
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
    use ararat_core::sync::merge::{Dot, State};
    use ararat_core::sync::records::expand;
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
    use ararat_core::sync::merge::{Dot, State};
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
