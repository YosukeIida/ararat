mod sync_support;
mod sync_world;

use ararat_core::{
    model::{Hlc, Lifecycle, Membership},
    sync::{
        merge::LogState,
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

fn initial(epoch: &ararat_core::sync::crypto::Epoch) -> LogState {
    let mut state = LogState::default();
    apply(&mut state, epoch, &initial_batch(epoch), 10);
    state
}

fn initial_batch(epoch: &ararat_core::sync::crypto::Epoch) -> ararat_core::sync::crypto::Sealed {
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
    seal(
        &LogState::default(),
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
    )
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
    let mut absent = LogState::default();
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
    independent.archived_at = Some(0);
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
    archived.archived_at = Some(0);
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

fn signed_snapshot(epoch: &ararat_core::sync::crypto::Epoch, log: &Log) -> snapshot::Snapshot {
    use ararat_core::sync::crypto::{digest, sign};
    let author = device(&A);
    let id = [76; 16];
    let heads = array([Head {
        dot: Dot {
            epoch: 1,
            device: author,
            seq: 1,
        },
        digest: [80; 32],
    }
    .value()]);
    let raw = encode(&array([
        bytes(epoch.base()),
        heads.clone(),
        log.clock.value(),
        array([array([
            uint(1),
            bytes(author),
            uint(1),
            bytes(encode(&log.value())),
        ])]),
    ]));
    let chunk = epoch
        .seal(
            Header {
                group: epoch.group(),
                epoch: 1,
                device: author,
                coordinate: Coordinate::Chunk {
                    snapshot: id,
                    index: 0,
                },
                revision: epoch.revision(),
                previous: None,
                name: [0; 32],
                checkpoint: None,
                guard: None,
            },
            &raw,
            &A,
        )
        .unwrap();
    let statement = array([
        uint(1),
        bytes(epoch.group()),
        uint(1),
        bytes(author),
        bytes(id),
        text("periodic"),
        bytes(epoch.roster_tip()),
        bytes(epoch.base()),
        heads,
        uint(raw.len() as u64),
        array([array([
            uint(0),
            bytes(chunk.header.name),
            bytes(digest(&chunk.raw)),
        ])]),
    ]);
    let signature = sign(
        &A,
        &array([text("ararat-sync/v1/snapshot"), statement.clone()]),
    );
    snapshot::Snapshot {
        manifest: encode(&array([statement, bytes(signature)])),
        chunks: vec![chunk.raw],
    }
}

#[test]
fn incomplete_groups_are_atomic() {
    let (epoch, _, _, _) = fixture();
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    let mut fields = vec![put(
        Key::v1("profile_name", &hex(&PROFILE.0)),
        Verb::Put,
        serde_json::json!({"name":"Personal","user_renamed":false}),
    )];
    for case in data.as_array().unwrap() {
        if !matches!(
            case["kind"].as_str().unwrap(),
            "space" | "item" | "routing_rule"
        ) {
            continue;
        }
        let id = case["id"].as_str().unwrap();
        for (k, v) in case["fields"].as_object().unwrap() {
            let mut val: serde_json::Value = serde_json::from_str(v.as_str().unwrap()).unwrap();
            if k == "item_place" {
                val["membership"]["hlc"]["node"] = hex(&device(&A)).into();
                val["membership"]["parent"] = "space:pinned".into();
            }
            fields.push(put(Key::v1(k, id), Verb::Create, val));
        }
    }
    let check = |ops: Vec<Operation>, ok: bool| {
        let mut state = LogState::default();
        let log = Log {
            base: epoch.base(),
            dependencies: vec![],
            clock: Clock {
                millis: 1000,
                counter: 0,
                device: device(&A),
            },
            operations: ops.clone(),
        };
        let sealed = seal_fields(&state, &epoch, &A, ops, 1000);
        let opened = epoch.open(&sealed.raw, &sealed.header.name).unwrap();
        let admission = state.admit(&epoch, opened, 1000);
        assert_eq!(admission.is_ok(), ok, "{admission:?}");
        if !ok {
            assert_eq!(state, LogState::default());
        }
        let result = snapshot::verify(&epoch, &signed_snapshot(&epoch, &log), 1000);
        assert_eq!(result.is_ok(), ok, "{:?}", result.err());
    };
    check(fields.clone(), true);
    for (kind, name) in [("item_page", "url"), ("item_place", "millis"), ("profile_name", "name")] {
        let mut malformed = fields.clone();
        let op = malformed.iter_mut().find(|op| op.key.kind == kind).unwrap();
        let raw = String::from_utf8(op.body.take().unwrap()).unwrap();
        let field = format!("\"{name}\":");
        let twice = raw.replacen(&field, &format!("{field}null,{field}"), 1);
        assert_ne!(twice, raw);
        op.body = Some(twice.into_bytes());
        check(malformed, false);
    }
    let tab = &fields.iter().find(|op| op.key.kind == "item_page").unwrap().key.id;
    for (body, valid) in [
        (r#"{ "a": [ {"x": 1.0, "y": 1e0} ] }"#, true),
        (r#"{"a":[{"x":1,"\u0078":2}]}"#, false),
        (r#"{"a":1,"a":2}"#, false),
        ("null true", false),
        (r#""\ud800""#, false),
    ] {
        let mut all = fields.clone();
        all.push(Operation { key: Key::v1("ext_item_note", tab), verb: Verb::Put, body: Some(body.as_bytes().to_vec()) });
        check(all, valid);
    }
    for i in 1..fields.len() {
        let mut missing = fields.clone();
        missing.remove(i);
        check(missing, false);
        let mut duplicate = fields.clone();
        duplicate.push(fields[i].clone());
        check(duplicate, false);
        let mut mixed = fields.clone();
        mixed[i].verb = Verb::Put;
        check(mixed, false);
        let mut wrong = fields.clone();
        wrong[i].key.schema = 2;
        check(wrong, false);
    }
}

#[test]
fn signed_setting_pairs_and_resets_are_independent() {
    let (epoch, _, _, _) = fixture();
    let data: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/sync-v1/records.json")).unwrap();
    let settings = data
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["kind"] == "settings")
        .unwrap();
    let fields: Vec<_> = settings["fields"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| Operation {
            key: Key::v1(k, "workspace"),
            verb: Verb::Put,
            body: Some(v.as_str().unwrap().as_bytes().to_vec()),
        })
        .collect();
    assert_eq!(fields.len(), 19);
    let base = LogState::default();
    let key = Key::v1("settings", "workspace");
    for (i, a) in fields.iter().enumerate() {
        for b in &fields[i + 1..] {
            let left = seal_fields(&base, &epoch, &A, vec![a.clone()], 10);
            let right = seal_fields(&base, &epoch, &B, vec![b.clone()], 11);
            for pair in [[&left, &right], [&right, &left]] {
                let mut state = base.clone();
                for sealed in pair {
                    apply(&mut state, &epoch, sealed, 20);
                }
                let current = state.winners()[&key].operation.body.clone().unwrap();
                let mut reset = ararat_core::sync::records::expand(
                    &Operation {
                        key: key.clone(),
                        verb: Verb::Delete,
                        body: None,
                    },
                    Some(&current),
                )
                .unwrap();
                reset.sort_by_key(|op| op.key.clone());
                assert_eq!(reset, [delete(&a.key), delete(&b.key)]);
                let sealed = seal_fields(&state, &epoch, &A, vec![delete(&a.key)], 12);
                apply(&mut state, &epoch, &sealed, 20);
                let op = &state.winners()[&key].operation;
                assert_eq!(
                    ararat_core::sync::records::expand(op, None).unwrap(),
                    [b.clone()]
                );
            }
        }
    }
}

#[test]
fn changing_the_space_profile_converges_with_old_owner_edits_and_deletions() {
    use ararat_core::model::{Op, ProfileId, Record};
    use serde_json::{Value, json};
    let (epoch, genesis, _, _) = fixture();
    let (_, mut bindings) = store(&temporary("owner"), &A, &epoch, &genesis, "Default");
    let mut base = initial(&epoch);
    let mut extra = Vec::new();
    for n in [5, 6] {
        let directory = format!("Profile {n}");
        bindings.apply(&Op::Put(Record::ProfileBinding {
            directory: directory.clone(),
            profile_id: ProfileId([n; 16]),
        }));
        extra.push(put(
            Key::v1("profile_name", &hex(&[n; 16])),
            Verb::Put,
            json!({"name":directory,"user_renamed":true}),
        ));
    }
    let rule = |id| {
        put(
            Key::v1("routing_rule", id),
            Verb::Create,
            json!({"profile":hex(&PROFILE.0),"order":"V","conditions":[{"style":"Contains","text":"example.test"}],"destination":{"type":"space","id":"place"}}),
        )
    };
    extra.push(rule("route"));
    extra.push(put(
        Key::v1("item", "descendant"),
        Verb::Create,
        item(&A, 20, "folder", tab()),
    ));
    let mut archived = item(&A, 20, "place:today", tab());
    archived.state = ItemState::Archived;
    archived.archived_at = Some(0);
    archived.source_today = Some("place:today".into());
    extra.push(put(Key::v1("item", "archived"), Verb::Create, archived));
    let seed = seal(&base, &epoch, &A, extra, 20);
    apply(&mut base, &epoch, &seed, 20);
    let space = Key::v1("space", "place");
    let rows = base.winners();
    let body = |key: &Key| {
        serde_json::from_slice::<Value>(rows[key].operation.body.as_ref().unwrap()).unwrap()
    };
    let change = |n| {
        rows.keys()
            .filter(|k| matches!(k.kind.as_str(), "space" | "item" | "routing_rule"))
            .map(|k| {
                let mut v = body(k);
                v["profile"] = hex(&[n; 16]).into();
                put(k.clone(), Verb::Put, v)
            })
            .collect::<Vec<_>>()
    };
    let left = seal(&base, &epoch, &A, change(5), 30);
    let mut edited = body(&space);
    edited["title"] = "Changed".into();
    edited["icon"] = "H".into();
    edited["order"] = "W".into();
    edited["look"] = json!({"colors":[{"red":0.0,"green":1.0,"blue":0.0,"x":0.0,"y":0.0}],"opacity":1.0,"grain":0.0,"glass":false,"appearance":"Auto"});
    let edits = vec![
        put(space.clone(), Verb::Put, &edited),
        rule("added"),
        put(
            Key::v1("item", "new"),
            Verb::Create,
            item(&B, 40, "place:pinned", tab()),
        ),
        put(
            Key::v1("item", "concurrent-child"),
            Verb::Create,
            item(&B, 40, "folder", tab()),
        ),
        put(
            Key::v1("item", "tab"),
            Verb::Put,
            item(&B, 40, "folder", tab()),
        ),
    ];
    let retired = vec![put(
        Key::v1("profile_deletion", &hex(&[5; 16])),
        Verb::Create,
        true,
    )];
    for (case, ops) in [edits, change(6), vec![delete(&space)], retired]
        .into_iter()
        .enumerate()
    {
        let right = seal(&base, &epoch, &B, ops, 40);
        let mut results = Vec::new();
        for pair in [[&left, &right], [&right, &left]] {
            let mut state = base.clone();
            for event in pair {
                apply(&mut state, &epoch, event, 100);
            }
            let view = state.workspace(&bindings).unwrap();
            let merged = state.winners();
            match case {
                0 => {
                    edited["profile"] = hex(&[5; 16]).into();
                    assert_eq!(
                        serde_json::from_slice::<Value>(
                            merged[&space].operation.body.as_ref().unwrap()
                        )
                        .unwrap(),
                        edited
                    );
                    assert!(merged.contains_key(&Key::v1("routing_rule", "added")));
                    for id in ["new", "tab", "archived", "folder"] {
                        assert!(view.items.contains_key(id), "{id}");
                    }
                    assert_eq!(view.spaces.len(), 1);
                    assert_eq!(view.items["descendant"].profile_id, Some(ProfileId([5; 16])));
                    assert_eq!(view.items["descendant"].membership.parent.as_deref(), Some("folder"));
                    for id in ["new", "concurrent-child"] {
                        assert_eq!(view.items[id].profile_id, Some(PROFILE));
                        assert!(view.is_archived(id));
                    }
                }
                1 => {
                    for op in change(6) {
                        assert_eq!(
                            serde_json::from_slice::<Value>(
                                merged[&op.key].operation.body.as_ref().unwrap()
                            )
                            .unwrap(),
                            serde_json::from_slice::<Value>(op.body.as_ref().unwrap()).unwrap()
                        );
                    }
                }
                2 => assert!(merged[&space].operation.body.is_none()),
                _ => assert!(view.spaces.is_empty()),
            }
            let cp = snapshot::seal(&epoch, &state, Purpose::Periodic, [45; 16], &A).unwrap();
            assert_eq!(
                snapshot::verify(&epoch, &cp, 100)
                    .unwrap()
                    .state()
                    .workspace(&bindings)
                    .unwrap(),
                view
            );
            results.push((state.frontiers(), view));
        }
        assert_eq!(results[0], results[1]);
        if case == 3 {
            let mut known = base.clone();
            apply(&mut known, &epoch, &right, 100);
            let invalid = seal(&known, &epoch, &A, change(5), 50);
            assert!(
                known
                    .admit(
                        &epoch,
                        epoch.open(&invalid.raw, &invalid.header.name).unwrap(),
                        100
                    )
                    .is_err()
            );
        }
    }
}

#[test]
fn every_field_is_required_for_deletion_and_restore() {
    let (epoch, _, _, _) = fixture();
    let mut state = initial(&epoch);
    let key = Key::v1("item", "tab");
    let restored = put(
        key.clone(),
        Verb::Restore,
        item(&B, 30, "place:today", tab()),
    );
    for (operation, clock) in [(delete(&key), 20), (restored, 30)] {
        let current = state.winners()[&key].operation.body.clone();
        let fields = ararat_core::sync::records::expand(&operation, current.as_deref()).unwrap();
        assert_eq!(fields.len(), if clock == 20 { 5 } else { 4 });
        let before = state.clone();
        for i in 0..fields.len() {
            let mut partial = fields.clone();
            partial.remove(i);
            let bad = seal_fields(&state, &epoch, &B, partial, clock);
            assert!(
                state
                    .admit(&epoch, epoch.open(&bad.raw, &bad.header.name).unwrap(), 100)
                    .is_err()
            );
            assert_eq!(state, before);
        }
        let valid = seal_fields(&state, &epoch, &B, fields, clock);
        apply(&mut state, &epoch, &valid, 100);
        if clock == 20 {
            assert!(
                !state
                    .frontiers()
                    .keys()
                    .any(|k| k.id == "tab" && k.kind != "item")
            );
        }
    }
}

#[test]
fn an_item_generation_does_not_mix_concurrent_creations() {
    let (_, _, snapshot, lineage) = fixture();
    let epoch = sync_world::three_member_epoch(lineage);
    let genesis = snapshot::verify(&epoch, &snapshot, 0).unwrap();
    let first = initial_batch(&epoch);
    let mut base = LogState::default();
    apply(&mut base, &epoch, &first, 10);
    let key = Key::v1("item", "shared");
    let make = |seed, time, kind| {
        seal(
            &base,
            &epoch,
            seed,
            vec![put(
                key.clone(),
                Verb::Create,
                item(seed, time, "place:pinned", kind),
            )],
            time,
        )
    };
    let a = make(&A, 20, tab());
    let b = make(&B, 21, ItemBodyKind::Folder);
    let mut old = base.clone();
    apply(&mut old, &epoch, &a, 100);
    let edit = seal_fields(
        &old,
        &epoch,
        &A,
        vec![put(Key::v1("item_title", "shared"), Verb::Put, "old")],
        30,
    );
    let path = temporary("compacted-page");
    let (db, _) = store(&path, &sync_world::C, &epoch, &genesis, "Default");
    for batch in [&first, &a, &edit, &b] {
        db.receive_sync(epoch.clone(), batch.header.name, batch.raw.clone(), 100).unwrap();
    }
    drop(db);
    let reopened = reopen(&path).0.sync_state().unwrap().frontiers();
    for events in [[&a, &edit, &b], [&b, &a, &edit]] {
        let mut merged = base.clone();
        for event in events {
            apply(&mut merged, &epoch, event, 100);
        }
        assert_eq!(reopened, merged.frontiers());
        let expected = item(&B, 21, "place:pinned", ItemBodyKind::Folder);
        assert_eq!(
            merged.winners()[&key].operation.body,
            Some(serde_json::to_vec(&expected).unwrap())
        );
        assert!(
            !merged
                .frontiers()
                .contains_key(&Key::v1("item_page", "shared"))
        );
        let cp = snapshot::seal(&epoch, &merged, Purpose::Periodic, [75; 16], &A).unwrap();
        assert_eq!(
            snapshot::verify(&epoch, &cp, 100)
                .unwrap()
                .state()
                .frontiers(),
            merged.frontiers()
        );
    }
}

#[test]
fn signed_group_matrix() {
    use ararat_core::model::Orientation;
    use serde_json::json;
    let (epoch, _, _, _) = fixture();
    let mut base = initial(&epoch);
    let split = ItemBodyKind::Split {
        orientation: Orientation::Horizontal,
        width_factors: vec![],
    };
    let start = seal(
        &base,
        &epoch,
        &A,
        vec![
            put(
                Key::v1("item", "split"),
                Verb::Create,
                item(&A, 20, "place:pinned", split.clone()),
            ),
            put(
                Key::v1("routing_rule", "route"),
                Verb::Create,
                json!({"profile":hex(&PROFILE.0),"order":"V","conditions":[{"style":"Contains","text":"example.test"}],"destination":{"type":"space","id":"place"}}),
            ),
        ],
        20,
    );
    apply(&mut base, &epoch, &start, 20);
    let field = |kind, id, value: serde_json::Value| put(Key::v1(kind, id), Verb::Put, value);
    let placement = |id, kind| {
        let mut moved = item(&B, 40, "place:pinned", kind);
        moved.membership.order = "W".into();
        field(
            "item_place",
            id,
            json!({"profile":moved.profile,"membership":moved.membership,"state":"live","source_today":null,"archived_at":null}),
        )
    };
    let groups = [
        vec![
            field("item_title", "folder", json!("Folder")),
            placement("folder", ItemBodyKind::Folder),
        ],
        vec![
            field("item_title", "split", json!("Pair")),
            field(
                "item_layout",
                "split",
                json!({"orientation":"Vertical","width_factors":[["tab",2.0]]}),
            ),
            placement("split", split),
        ],
        vec![
            field("space_title", "place", json!("Office")),
            field("space_icon", "place", json!("O")),
            field("space_order", "place", json!("W")),
            field(
                "space_look",
                "place",
                json!({"colors":[{"red":0.0,"green":1.0,"blue":0.0,"x":0.0,"y":0.0}],"opacity":1.0,"grain":0.0,"glass":true,"appearance":"Dark"}),
            ),
        ],
        vec![
            field(
                "rule_conditions",
                "route",
                json!([{"style":"Contains","text":"new.test"}]),
            ),
            field("rule_order", "route", json!("W")),
            field(
                "rule_target",
                "route",
                json!({"profile":hex(&PROFILE.0),"destination":{"type":"most_recent"}}),
            ),
        ],
    ];
    for group in groups {
        for (i, a) in group.iter().enumerate() {
            let left = seal_fields(&base, &epoch, &A, vec![a.clone()], 30);
            for b in &group[i + 1..] {
                let right = seal_fields(&base, &epoch, &B, vec![b.clone()], 40);
                let mut results = Vec::new();
                for pair in [[&left, &right], [&right, &left]] {
                    let mut merged = base.clone();
                    for event in pair {
                        apply(&mut merged, &epoch, event, 100);
                    }
                    let cp =
                        snapshot::seal(&epoch, &merged, Purpose::Periodic, [71; 16], &A).unwrap();
                    let verified = snapshot::verify(&epoch, &cp, 100).unwrap();
                    let fields = verified.state().frontiers();
                    for op in [a, b] {
                        assert_eq!(fields[&op.key].len(), 1);
                        assert_eq!(&fields[&op.key][0].operation, op);
                    }
                    results.push(verified.state().winners());
                }
                assert_eq!(results[0], results[1]);
            }
        }
    }
}

#[test]
fn unknown_bodies_allow_127_levels_of_arrays_and_objects() {
    let key = Key::v1("ext_item_future", "tab");
    for n in [126, 127] {
        let body = format!("{{\"a\":{}0{}}}", "[".repeat(n), "]".repeat(n));
        assert_eq!(ararat_core::sync::records::parse(&key, body.as_bytes()).is_ok(), n == 126);
    }
}

#[test]
fn cycles_and_equal_keys_repair_only_the_view_in_either_order() {
    let (epoch, genesis, _, _) = fixture();
    let (_, bindings) = store(&temporary("cycle"), &A, &epoch, &genesis, "Default");
    let mut base = initial(&epoch);
    let other = seal(
        &base,
        &epoch,
        &A,
        vec![put(
            Key::v1("item", "other"),
            Verb::Create,
            item(&A, 15, "place:pinned", ItemBodyKind::Folder),
        )],
        15,
    );
    apply(&mut base, &epoch, &other, 100);
    let movement = |seed, time, id, parent| {
        let mut body = item(seed, time, parent, ItemBodyKind::Folder);
        body.membership.previous_parent = Some("place:pinned".into());
        seal(
            &base,
            &epoch,
            seed,
            vec![
                put(Key::v1("item", id), Verb::Put, body),
                put(
                    Key::v1("item", &format!("{id}-tab")),
                    Verb::Create,
                    item(seed, time, "place:today", tab()),
                ),
            ],
            time,
        )
    };
    let left = movement(&A, 20, "folder", "other");
    let right = movement(&B, 30, "other", "folder");
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let raw = state.frontiers();
        let mut view = state.workspace(&bindings).unwrap();
        assert_eq!(
            view.items["folder"].membership.parent.as_deref(),
            Some("place:pinned")
        );
        assert_eq!(
            view.items["other"].membership.parent.as_deref(),
            Some("folder")
        );
        let order = |view: &ararat_core::model::Workspace| {
            view.children("place:today")
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(order(&view), ["folder-tab", "other-tab", "tab"]);
        let changes = view.move_item("tab", "place:today", 1, false).unwrap();
        assert!(changes.len() > 1);
        assert_eq!(order(&view), ["folder-tab", "tab", "other-tab"]);
        assert!(view.items["folder-tab"].membership.order < view.items["tab"].membership.order);
        assert!(view.items["tab"].membership.order < view.items["other-tab"].membership.order);
        let signed: ItemBody = serde_json::from_slice(
            state.winners()[&Key::v1("item", "folder")]
                .operation
                .body
                .as_ref()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(signed.membership.parent.as_deref(), Some("other"));
        results.push((raw, order(&view)));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn space_deletion_preserves_a_concurrent_tab_in_either_order() {
    let (epoch, genesis, _, _) = fixture();
    let (_, bindings) = store(&temporary("lost-space"), &A, &epoch, &genesis, "Default");
    let base = initial(&epoch);
    let left = seal(
        &base,
        &epoch,
        &A,
        vec![delete(&Key::v1("space", "place"))],
        20,
    );
    let right = seal(
        &base,
        &epoch,
        &B,
        vec![put(
            Key::v1("item", "new"),
            Verb::Create,
            item(&B, 21, "place:today", tab()),
        )],
        21,
    );
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let view = state.workspace(&bindings).unwrap();
        assert!(view.spaces.is_empty());
        assert!(view.items.contains_key("new") && view.is_archived("new"));
        results.push((state.frontiers(), view));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn space_deletion_archives_a_concurrent_tab_even_with_another_today_in_either_order() {
    let (epoch, genesis, _, _) = fixture();
    let (_, bindings) = store(&temporary("lost-space"), &A, &epoch, &genesis, "Default");
    let mut base = initial(&epoch);
    let other = SpaceBody {
        profile: hex(&PROFILE.0),
        title: "Other".into(),
        order: "W".into(),
        icon: None,
        look: None,
        pinned: "other:pinned".into(),
        today: "other:today".into(),
        favorites: "other:favorites".into(),
    };
    let seed = seal(
        &base,
        &epoch,
        &A,
        vec![put(Key::v1("space", "other"), Verb::Create, other)],
        15,
    );
    apply(&mut base, &epoch, &seed, 100);
    let before = base.workspace(&bindings).unwrap();
    let left = seal(
        &base,
        &epoch,
        &A,
        vec![delete(&Key::v1("space", "place"))],
        20,
    );
    let right = seal(
        &base,
        &epoch,
        &B,
        vec![put(
            Key::v1("item", "new"),
            Verb::Create,
            item(&B, 21, "place:today", tab()),
        )],
        21,
    );
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        let unknown = state.workspace(&bindings).unwrap();
        assert_eq!(unknown.items["new"].membership.parent.as_deref(), Some("other:today"));
        let view = state.workspace(&before).unwrap();
        assert_eq!(view.spaces.len(), 1);
        assert!(view.is_archived("new"));
        let archived = &view.items["new"];
        assert_eq!(archived.profile_id, Some(PROFILE));
        assert_eq!(archived.membership.parent, None);
        assert_eq!(archived.membership.previous_parent.as_deref(), Some("place:today"));
        assert_eq!(archived.lifecycle_changed_at, 21);
        results.push((state.frontiers(), view));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn frontier_uses_incarnation_and_sequence_and_keeps_the_verified_clock() {
    use ararat_core::sync::merge::{Dot, State};
    let key = Key {
        kind: "future".into(),
        id: "x".into(),
        schema: 2,
    };
    let dot = |incarnation, seq| Dot {
        epoch: 7,
        device: [1; 32],
        incarnation: [incarnation; 16],
        seq,
    };
    for (observed, count) in [(1, 2), (2, 1), (3, 1)] {
        let mut results = Vec::new();
        for early in [false, true] {
            let mut state = State::default();
            let write = |state: &mut State, writer: Dot, deps: &[Dot], ops| {
                state.merge_verified(
                    writer,
                    deps,
                    Clock {
                        millis: if writer == dot(2, 1) {
                            50
                        } else {
                            10 * writer.seq
                        },
                        counter: 0,
                        device: writer.device,
                    },
                    ops,
                )
            };
            let second = |state: &mut State| {
                write(
                    state,
                    dot(2, 1),
                    &[dot(1, observed)],
                    vec![put(key.clone(), Verb::Put, 2)],
                )
            };
            write(&mut state, dot(1, 1), &[], vec![]).unwrap();
            if early {
                let result = second(&mut state);
                assert_eq!(result.is_ok(), observed == 1);
            }
            write(
                &mut state,
                dot(1, 2),
                &[],
                vec![put(key.clone(), Verb::Put, 1)],
            )
            .unwrap();
            write(&mut state, dot(1, 3), &[], vec![]).unwrap();
            if !early || observed != 1 {
                second(&mut state).unwrap();
            }
            assert_eq!(state.frontiers()[&key].len(), count);
            let mut bytes = Vec::new();
            ciborium::into_writer(&state, &mut bytes).unwrap();
            let mut restored: State = ciborium::from_reader(bytes.as_slice()).unwrap();
            assert_eq!(restored.frontiers(), state.frontiers());
            assert_eq!(restored.high_water().millis, 50);
            assert_eq!(restored, state);
            let mut later = dot(1, 4);
            later.epoch += 1;
            assert!(
                restored
                    .merge_verified(
                        later,
                        &[],
                        Clock {
                            millis: 60,
                            counter: 0,
                            device: later.device
                        },
                        vec![delete(&key)]
                    )
                    .is_err()
            );
            assert_eq!(restored, state);
            results.push(state);
        }
        assert_eq!(results[0], results[1]);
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
fn concurrent_delete_discards_edits_and_old_activity_before_restore() {
    let (epoch, _, _, _) = fixture();
    let base = initial(&epoch);
    let key = Key::v1("item", "tab");
    let activity = Key::v1("last_selected", "tab");
    let left = seal(&base, &epoch, &A, vec![delete(&key)], 20);
    let right = seal(
        &base,
        &epoch,
        &B,
        vec![
            put(key.clone(), Verb::Put, item(&B, 30, "folder", tab())),
            put(activity.clone(), Verb::Put, 900),
        ],
        30,
    );
    let mut results = Vec::new();
    for pair in [[&left, &right], [&right, &left]] {
        let mut state = base.clone();
        for event in pair {
            apply(&mut state, &epoch, event, 100);
        }
        assert_eq!(state.winners()[&key].operation.verb, Verb::Delete);
        assert!(!state.frontiers().contains_key(&activity));
        assert_eq!(state.high_water().millis, 30);
        let deleted = state.frontiers();
        let restore = seal(
            &state,
            &epoch,
            &A,
            vec![
                put(
                    key.clone(),
                    Verb::Restore,
                    item(&A, 40, "place:today", tab()),
                ),
                put(activity.clone(), Verb::Put, 1),
            ],
            40,
        );
        apply(&mut state, &epoch, &restore, 100);
        assert_eq!(
            state.winners()[&activity].operation.body,
            Some(b"1".to_vec())
        );
        assert_eq!(state.frontiers()[&activity].len(), 1);
        results.push((deleted, state.frontiers(), state.winners()));
    }
    assert_eq!(results[0], results[1]);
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
