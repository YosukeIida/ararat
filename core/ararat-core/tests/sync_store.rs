mod sync_support;

use std::sync::Arc;

use ararat_core::{
    model::{DownloadDevice, ItemKind, Lifecycle, Membership},
    storage::Store,
    sync::{
        records::{self, Body},
        snapshot::{self, Purpose},
        wire::{Key, Operation, hex, unhex},
    },
};
use rusqlite::Connection;
use zeroize::Zeroizing;

use sync_support::*;

fn sealed_membership(operation: &Operation) -> Membership {
    match records::parse(&operation.key, operation.body.as_deref().unwrap()).unwrap() {
        Some(Body::Item(item)) => item.membership,
        _ => panic!("expected an item in the restore batch"),
    }
}

fn drain(
    origin: &Store,
    other: &Store,
    epoch: &Arc<ararat_core::sync::crypto::Epoch>,
    millis: u64,
) {
    while let Some(sealed) = origin
        .seal_sync(epoch.clone(), Zeroizing::new(A), millis)
        .unwrap()
    {
        other
            .receive_sync(
                epoch.clone(),
                sealed.header.name,
                sealed.raw.clone(),
                millis,
            )
            .unwrap();
        origin
            .receive_sync(epoch.clone(), sealed.header.name, sealed.raw, millis)
            .unwrap();
    }
}

#[test]
fn confirmed_edits_and_ordered_intents_survive_restart_then_replicate_without_local_side_effects() {
    let (epoch, genesis, _, _) = fixture();
    let path_a = temporary("first");
    let path_b = temporary("second");
    let (origin, mut local) = store(&path_a, &A, &epoch, &genesis, "Default");
    let (peer, _) = store(
        &path_b,
        &B,
        &epoch,
        &genesis,
        "Independent Chromium Directory",
    );
    let now = now_millis();
    origin
        .write_confirmed(local.create_space("owner", "Personal", "space").unwrap())
        .unwrap();
    origin
        .write_confirmed(local.create_tab("owner", "https://example.test/a").unwrap())
        .unwrap();
    let a = local.selected("owner").unwrap().to_string();
    origin
        .write_confirmed(local.create_tab("owner", "https://example.test/b").unwrap())
        .unwrap();
    let b = local.selected("owner").unwrap().to_string();
    let (ops, split) = local
        .make_split(&a, &b, ararat_core::model::SplitSide::Right)
        .unwrap();
    origin.write_confirmed(ops).unwrap();
    origin
        .write_confirmed(local.close_item(&split.split).unwrap())
        .unwrap();
    origin
        .write_confirmed(local.set_download_device(DownloadDevice {
            directory: "/Users/private/downloads".into(),
            ask_where_to_save: true,
        }))
        .unwrap();
    assert_eq!(origin.sync_pending().unwrap().queued, 5);

    let sealed = origin
        .seal_sync(epoch.clone(), Zeroizing::new(A), now)
        .unwrap()
        .unwrap();
    drop(origin);
    let (origin, local_after_restart) = reopen(&path_a);
    assert_eq!(
        local_after_restart.items[&split.split].lifecycle,
        Lifecycle::Closed
    );
    assert_eq!(origin.sync_pending().unwrap().sealed, 1);
    assert_eq!(
        origin
            .seal_sync(epoch.clone(), Zeroizing::new(A), now)
            .unwrap()
            .unwrap()
            .raw,
        sealed.raw
    );

    let journal_count = |path: &std::path::Path| -> i64 {
        Connection::open(path)
            .unwrap()
            .query_row("SELECT count(*) FROM journal", [], |row| row.get(0))
            .unwrap()
    };
    let before = journal_count(&path_b);
    drain(&origin, &peer, &epoch, now);
    assert_eq!(journal_count(&path_b), before);
    assert_eq!(peer.sync_pending().unwrap().queued, 0);
    drop(peer);
    let (peer, replicated) = reopen(&path_b);
    assert_eq!(
        replicated.spaces[0].profile.directory(),
        "Independent Chromium Directory"
    );
    assert!(replicated.windows.is_empty());
    assert!(replicated.history_purges.is_empty());
    assert!(replicated.download_device.directory.is_empty());
    assert_eq!(replicated.items[&a].lifecycle, Lifecycle::Unloaded);
    assert!(replicated.is_archived(&a) && replicated.is_archived(&b));
    assert_eq!(replicated.archive()[0].id, split.split);
    assert_eq!(
        origin.sync_state().unwrap().frontiers(),
        peer.sync_state().unwrap().frontiers()
    );

    let mut latest = reopen(&path_a).1;
    origin
        .write_confirmed(latest.restore_item("owner", &split.split).unwrap())
        .unwrap();
    drain(&origin, &peer, &epoch, now);
    let state = peer.sync_state().unwrap();
    let dot = state.head(&device(&A)).unwrap().dot;
    let restore = &state.winners()[&Key::v1("item", &split.split)];
    assert_eq!(restore.dot, dot.into());
    assert_eq!(
        sealed_membership(&restore.operation),
        replicated.items[&split.split].membership
    );
    let stamps: Vec<_> = state
        .frontiers()
        .into_iter()
        .filter(|(key, _)| key.kind == "last_selected")
        .filter(|(_, entries)| entries.iter().any(|entry| entry.dot == dot.into()))
        .map(|(key, _)| key.id)
        .collect();
    assert_eq!(stamps, [split.split.clone()]);
    let checkpoint = snapshot::seal(&epoch, &state, Purpose::Periodic, [13; 16], &A).unwrap();
    let restored = snapshot::verify(&epoch, &checkpoint, now).unwrap();
    assert_eq!(restored.state().frontiers(), state.frontiers());
    assert_eq!(
        restored.state().workspace(&replicated).unwrap(),
        state.workspace(&replicated).unwrap()
    );
    assert!(state.workspace(&replicated).unwrap().archive().is_empty());
    assert!(matches!(
        state.workspace(&replicated).unwrap().items[&split.split].kind,
        ItemKind::Split { .. }
    ));
}

#[test]
fn restore_to_today_and_concurrent_reorder_converge_on_the_later_placement() {
    let (epoch, genesis, _, _) = fixture();
    let now = now_millis();
    for (reorder_at, expected_index) in [(now + 1, 0), (now + 3, 1)] {
        let path_a = temporary("restore");
        let path_b = temporary("reorder");
        let (origin, mut local) = store(&path_a, &A, &epoch, &genesis, "Default");
        let (peer, _) = store(&path_b, &B, &epoch, &genesis, "Default");
        let mut ops = local.create_space("w", "Personal", "space").unwrap();
        ops.extend(local.create_tab("w", "https://example.test/other").unwrap());
        ops.extend(local.create_tab("w", "https://example.test/tab").unwrap());
        origin.write_confirmed(ops).unwrap();
        drain(&origin, &peer, &epoch, now);
        let id = local.selected("w").unwrap().to_owned();
        let today = local.spaces[0].today.clone();
        let pinned = local.spaces[0].pinned.clone();

        let mut remote = reopen(&path_b).1;
        peer.write_confirmed(remote.move_item(&id, &today, 1, false).unwrap())
            .unwrap();
        let reorder = peer
            .seal_sync(epoch.clone(), Zeroizing::new(B), reorder_at)
            .unwrap()
            .unwrap();
        let reordered = peer
            .receive_sync(
                epoch.clone(),
                reorder.header.name,
                reorder.raw.clone(),
                reorder_at,
            )
            .unwrap();
        assert_eq!(reordered.children(&today)[1].id, id);

        origin
            .write_confirmed(
                local
                    .create_folder("folder", "Folder", &pinned, 0, std::slice::from_ref(&id))
                    .unwrap(),
            )
            .unwrap();
        origin
            .write_confirmed(local.delete_folder("folder").unwrap())
            .unwrap();
        drain(&origin, &peer, &epoch, now);
        let mut archived = reopen(&path_a).1;
        assert!(archived.is_archived(&id));
        let key = Key::v1("item", &id);
        let before = sealed_membership(&origin.sync_state().unwrap().winners()[&key].operation);
        assert_eq!(archived.items[&id].membership, before);
        assert_eq!(before.parent, None);
        origin
            .write_confirmed(archived.restore_item("w", &id).unwrap())
            .unwrap();
        drain(&origin, &peer, &epoch, now + 2);
        let restored = reopen(&path_a).1;
        assert_eq!(restored.children(&today)[0].id, id);
        let restore = &origin.sync_state().unwrap().winners()[&key];
        let membership = sealed_membership(&restore.operation);
        assert_eq!(restored.items[&id].membership, membership);
        let clock = membership.hlc;
        assert!(clock > before.hlc);
        let batch = restore.clock;
        assert_eq!(
            (clock.millis, clock.counter, clock.node),
            (batch.millis, batch.counter, hex(&batch.device))
        );

        let merged = origin
            .receive_sync(epoch.clone(), reorder.header.name, reorder.raw, now + 3)
            .unwrap();
        assert_eq!(
            origin.sync_state().unwrap().frontiers()[&Key::v1("item_place", &id)].len(),
            2
        );
        let expected = if expected_index == 0 {
            &restored
        } else {
            &reordered
        };
        for workspace in [merged, reopen(&path_b).1] {
            assert!(!workspace.is_archived(&id));
            assert_eq!(workspace.children(&today)[expected_index].id, id);
            assert_eq!(
                workspace.items[&id].membership,
                expected.items[&id].membership
            );
        }
    }
}

#[test]
fn a_sqlite_failure_rolls_back_the_edit_and_intent_together() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("writer-failure");
    let (store, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TRIGGER fail_sync BEFORE INSERT ON sync_outbox BEGIN SELECT RAISE(ABORT, 'fixture failure'); END;").unwrap();
    let ops = workspace
        .create_space("owner", "Personal", "space")
        .unwrap();
    assert!(store.write_confirmed(ops.clone()).is_err());
    assert_eq!(store.sync_pending().unwrap().queued, 0);
    assert!(reopen(&path).1.spaces.is_empty());
    db.execute_batch("DROP TRIGGER fail_sync;").unwrap();
    store.write_confirmed(ops).unwrap();
    assert_eq!(store.sync_pending().unwrap().queued, 1);
}

#[test]
fn an_aggregate_split_larger_than_the_log_cap_remains_pending_and_local() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("oversized");
    let (store, mut workspace) = store(&path, &A, &epoch, &genesis, "Default");
    store
        .write_confirmed(workspace.create_space("w", "Personal", "space").unwrap())
        .unwrap();
    let now = now_millis();
    let sealed = store
        .seal_sync(epoch.clone(), Zeroizing::new(A), now)
        .unwrap()
        .unwrap();
    store
        .receive_sync(epoch.clone(), sealed.header.name, sealed.raw, now)
        .unwrap();
    let mut ops = workspace
        .create_tab(
            "w",
            &format!("https://example.test/{}", "a".repeat(550_000)),
        )
        .unwrap();
    let a = workspace.selected("w").unwrap().to_string();
    ops.extend(
        workspace
            .create_tab(
                "w",
                &format!("https://example.test/{}", "b".repeat(550_000)),
            )
            .unwrap(),
    );
    let b = workspace.selected("w").unwrap().to_string();
    let (split_ops, split) = workspace
        .make_split(&a, &b, ararat_core::model::SplitSide::Right)
        .unwrap();
    ops.extend(split_ops);
    store.write_confirmed(ops).unwrap();
    assert!(
        store
            .seal_sync(epoch.clone(), Zeroizing::new(A), now)
            .unwrap()
            .is_none()
    );
    assert_eq!(store.sync_pending().unwrap().oversized, 1);
    assert_eq!(store.sync_state().unwrap().heads()[0].dot.seq, 1);
    assert!(
        Store::open(&path)
            .unwrap()
            .1
            .items
            .contains_key(&split.split)
    );
}

#[test]
fn profile_registration_projects_a_logical_id_and_does_not_serialize_local_directory() {
    let (epoch, genesis, _, _) = fixture();
    let (store, workspace) = store(
        &temporary("profile"),
        &A,
        &epoch,
        &genesis,
        "A directory with a private name",
    );
    let projection = records::project(&workspace).unwrap();
    let (key, body) = projection.first_key_value().unwrap();
    assert_eq!(key.kind, "profile_name");
    assert_eq!(unhex::<16>(&key.id).unwrap(), PROFILE.0);
    assert!(matches!(
        records::parse(&Key::v1("profile_name", &key.id), body).unwrap(),
        Some(Body::ProfileName(_))
    ));
    assert!(!std::str::from_utf8(body).unwrap().contains("private"));
    assert_eq!(store.sync_pending().unwrap(), Default::default());
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[test]
fn an_unfamiliar_version_holds_the_logical_keys_local_edit_after_restart() {
    use ararat_core::sync::wire::{Operation, Verb};
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("opaque-write");
    let (store, _) = store(&path, &A, &epoch, &genesis, "Default");
    let key = Key {
        kind: "key_binding".into(),
        schema: 2,
        id: "new_tab".into(),
    };
    let sealed = seal(
        &store.sync_state().unwrap(),
        &epoch,
        &B,
        vec![Operation {
            key: key.clone(),
            verb: Verb::Delete,
            body: None,
        }],
        30,
    );
    store
        .receive_sync(epoch.clone(), sealed.header.name, sealed.raw, 30)
        .unwrap();
    drop(store);
    let (store, mut workspace) = reopen(&path);
    let ops = workspace.set_key_binding("new_tab", None).unwrap();
    store.write_confirmed(ops).unwrap();
    assert_eq!(Store::open(&path).unwrap().1.key_binding_overrides["new_tab"], None);
    assert_eq!(
        store.sync_state().unwrap().winners()[&key].operation.verb,
        Verb::Delete
    );
    assert_eq!(store.sync_pending().unwrap().blocked, 1);
}

#[test]
fn private_edits_never_project_and_have_no_sync_store() {
    let mut private = ararat_core::model::Workspace::private(Default::default());
    private
        .create_tab("private", "https://example.test/private")
        .unwrap();
    assert!(records::project(&private).unwrap().is_empty());
    let (epoch, genesis, _, _) = fixture();
    let private_store = Store::private();
    assert!(
        private_store
            .enable_sync(&epoch, device(&A), &genesis)
            .is_err()
    );
    assert_eq!(private_store.sync_pending().unwrap(), Default::default());
}

#[test]
fn only_an_authenticated_unknown_envelope_pauses_the_store() {
    use ararat_core::sync::{
        crypto::{digest, sign},
        wire::{LOG_LIMIT, array, bytes, decode, encode, text, uint},
    };
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("unknown-version");
    let (store, _) = store(&path, &A, &epoch, &genesis, "Default");
    let sealed = seal(&store.sync_state().unwrap(), &epoch, &B, Vec::new(), 30);
    let decoded = decode(&sealed.raw, LOG_LIMIT).unwrap();
    let parts = decoded.as_array().unwrap();
    let mut header = parts[0].as_array().unwrap().clone();
    header[0] = uint(2);
    let header = array(header);
    let unsigned = encode(&array([
        header.clone(),
        parts[1].clone(),
        parts[2].clone(),
        parts[3].clone(),
    ]));
    assert!(
        store
            .receive_sync(epoch.clone(), sealed.header.name, unsigned, 30)
            .is_err()
    );
    assert!(!store.sync_pending().unwrap().paused);

    let signature = sign(
        &B,
        &array([
            text("ararat-sync/v1/blob"),
            header.clone(),
            parts[1].clone(),
            bytes(digest(parts[2].as_bytes().unwrap())),
        ]),
    );
    let signed = encode(&array([
        header,
        parts[1].clone(),
        parts[2].clone(),
        bytes(signature),
    ]));
    assert!(
        store
            .receive_sync(epoch.clone(), sealed.header.name, signed, 30)
            .unwrap_err()
            .0
            .contains("Unsupported")
    );
    drop(store);
    let (store, _) = reopen(&path);
    assert!(store.sync_pending().unwrap().paused);
    assert!(store.sync_state().unwrap().heads().is_empty());
}

#[test]
fn member_sends_split_archived_in_a_deleted_folder() {
    let (epoch, genesis, _, _) = fixture();
    let (origin, mut ws) = store(&temporary("split-origin"), &A, &epoch, &genesis, "Default");
    let path = temporary("split-peer");
    let (peer, _) = store(&path, &B, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Personal", "space").unwrap();
    ops.extend(ws.create_tab("w", "https://example.test/a").unwrap());
    let a = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://example.test/b").unwrap());
    let b = ws.selected("w").unwrap().to_owned();
    let (changes, change) = ws
        .make_split(&a, &b, ararat_core::model::SplitSide::Right)
        .unwrap();
    ops.extend(changes);
    let split = change.split;
    let pinned = ws.spaces[0].pinned.clone();
    ops.extend(
        ws.create_folder("folder", "Folder", &pinned, 0, &[])
            .unwrap(),
    );
    ops.extend(ws.move_item(&split, "folder", 0, false).unwrap());
    ops.extend(ws.delete_folder("folder").unwrap());
    origin.write_confirmed(ops).unwrap();
    drain(&origin, &peer, &epoch, now_millis());
    let mut remote = reopen(&path).1;
    assert!(remote.is_archived(&split));
    remote.restore_item("w", &split).unwrap();
    for pane in [a, b] {
        assert!(!remote.is_archived(&pane));
        assert_eq!(remote.items[&pane].membership.parent.as_ref(), Some(&split));
    }
}

#[test]
fn member_creates_and_deletes_space_with_a_plain_tab_in_one_write() {
    let (epoch, genesis, _, _) = fixture();
    let (origin, mut ws) = store(&temporary("plain-origin"), &A, &epoch, &genesis, "Default");
    let path = temporary("plain-peer");
    let (peer, _) = store(&path, &B, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Personal", "home").unwrap();
    ops.extend(ws.create_space("w", "Other", "other").unwrap());
    ops.extend(ws.create_tab("w", "https://example.test/a").unwrap());
    let tab = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.delete_space("other").unwrap());
    origin.write_confirmed(ops).unwrap();
    drain(&origin, &peer, &epoch, now_millis());
    assert!(reopen(&path).1.is_archived(&tab));
}

#[test]
fn receipt_rewrites_only_the_changed_wire_key() {
    let (epoch, genesis, _, _) = fixture();
    let path = temporary("frontier-rows");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let (peer, _) = store(&temporary("frontier-peer"), &B, &epoch, &genesis, "Default");
    db.write_confirmed(ws.create_space("w", "One", "one").unwrap())
        .unwrap();
    drain(&db, &peer, &epoch, now_millis());
    let sql = Connection::open(&path).unwrap();
    sql.execute_batch("CREATE TABLE changed(kind TEXT);
        CREATE TRIGGER inserted AFTER INSERT ON sync_frontier BEGIN INSERT INTO changed VALUES (new.kind); END;
        CREATE TRIGGER updated AFTER UPDATE ON sync_frontier BEGIN INSERT INTO changed VALUES (new.kind); END;
        CREATE TRIGGER removed AFTER DELETE ON sync_frontier BEGIN INSERT INTO changed VALUES (old.kind); END;").unwrap();
    db.write_confirmed(ws.rename_space("one", "Two").unwrap())
        .unwrap();
    drain(&db, &peer, &epoch, now_millis());
    let keys = sql
        .prepare("SELECT kind FROM changed")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(keys, ["space_title"]);
    drop(db);
    let (db, view) = reopen(&path);
    assert_eq!(view.spaces[0].title, "Two");
    assert_eq!(
        db.sync_state().unwrap().frontiers(),
        peer.sync_state().unwrap().frontiers()
    );
}
