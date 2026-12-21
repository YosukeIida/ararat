use super::*;
use ararat_core::{
    model::{ItemKind, Kind, Op},
    storage::{ProfileDeletionStep, Store},
    sync::{clock::Reading, pins::PinStorage},
};
use std::sync::atomic::{AtomicBool, Ordering};

struct Interrupt {
    pins: Arc<MemoryPins>,
    fail: AtomicBool,
}

impl PinStorage for Interrupt {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(StoreError::new("Keychain unavailable".into()));
        }
        self.pins.read()
    }

    fn compare_and_set(&self, expected: Option<&[u8]>, next: &[u8]) -> Result<(), StoreError> {
        self.pins.compare_and_set(expected, next)
    }

    fn clock(&self) -> Option<Reading> {
        self.pins.clock()
    }
}

#[test]
fn plain_relaunch() {
    resume(true, false)
}

#[test]
fn interrupted_read() {
    resume(false, false)
}

#[test]
fn plain_profile_deletion() {
    resume(true, true)
}

#[test]
fn interrupted_profile_deletion() {
    resume(false, true)
}

fn resume(plain: bool, profile: bool) {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("resume");
    let (origin, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let (peer, _) = store(&temporary("peer"), &B, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://old.test").unwrap());
    let changed = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://delete.test").unwrap());
    let deleted = ws.selected("w").unwrap().to_owned();
    ops.extend(
        ws.register_profile_bindings(vec!["Profile 1".into()], false)
            .unwrap(),
    );
    ops.extend(
        ws.create_space_in_profile_ops("Work", "work", "Profile 1")
            .unwrap(),
    );
    origin.write_confirmed(ops).unwrap();
    let publish = |writer: &Store| {
        let log = seal_outbox(writer, &epoch);
        writer
            .receive_sync(epoch.clone(), log.header.name, log.raw.clone(), NOW)
            .unwrap();
        let other = peer
            .receive_sync(epoch.clone(), log.header.name, log.raw.clone(), NOW)
            .unwrap();
        (log, other)
    };
    let (first, mut other) = publish(&origin);
    drop(origin);
    let platform = Arc::new(Interrupt {
        pins: pins(&path),
        fail: AtomicBool::new(false),
    });
    let (writer, mut ws) = if plain {
        Store::open(&path).unwrap()
    } else {
        Store::open_pinned(&path, None, platform.clone()).unwrap()
    };
    let retired = ws.logical_profile_id("Profile 1").unwrap();
    let mut created = String::new();
    let mut nested = String::new();
    if profile {
        writer
            .write_confirmed(ws.delete_space("work").unwrap())
            .unwrap();
        writer
            .delete_profile(
                "Profile 1".into(),
                ProfileDeletionStep::Begin {
                    fallback: "Default".into(),
                    rule_count: 0,
                },
            )
            .unwrap();
        platform.fail.store(!plain, Ordering::SeqCst);
        writer
            .delete_profile("Profile 1".into(), ProfileDeletionStep::Finish)
            .unwrap();
    } else {
        let mut ops = ws.set_tab_url(&changed, "https://changed.test").unwrap();
        let remove = Op::Delete(Kind::Item, deleted.clone());
        ws.apply(&remove);
        ops.push(remove);
        ops.extend(ws.create_tab("w", "https://new.test").unwrap());
        created = ws.selected("w").unwrap().to_owned();
        ops.extend(ws.create_space("w", "Other", "other").unwrap());
        ops.extend(ws.create_tab("w", "https://nested.test").unwrap());
        nested = ws.selected("w").unwrap().to_owned();
        platform.fail.store(!plain, Ordering::SeqCst);
        writer.write_confirmed(ops).unwrap();
    }
    assert!(!platform.fail.load(Ordering::SeqCst));
    assert_eq!(
        writer.sync_pending().unwrap().queued,
        u64::from(!plain && profile)
    );
    drop(writer);
    let (writer, _) = reopen(&path);
    let relay = Relay::fixture(&epoch, &[end(&first)], &snapshot, &[&first]);
    let staged = relay
        .stage(&epoch, writer.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let mut local = writer.install_sync(epoch.clone(), staged, NOW).unwrap();
    if !profile {
        assert!(
            matches!(&local.items[&changed].kind, ItemKind::Tab { url, .. } if url == "https://changed.test")
        );
        assert!(!local.items.contains_key(&deleted));
        writer
            .write_confirmed(local.set_tab_url(&nested, "https://later.test").unwrap())
            .unwrap();
    }
    while writer.sync_pending().unwrap().queued > 0 {
        other = publish(&writer).1;
    }
    if profile {
        assert!(other.retired_profiles.contains(&retired));
    } else {
        let url = |id: &str| match &other.items[id].kind {
            ItemKind::Tab { url, .. } => url.clone(),
            _ => unreachable!(),
        };
        assert_eq!(url(&changed), "https://changed.test");
        assert!(!other.items.contains_key(&deleted));
        assert_eq!(url(&created), "https://new.test");
        assert!(other.spaces.iter().any(|space| space.id == "other"));
        assert_eq!(url(&nested), "https://later.test");
    }
}

#[test]
fn interrupted_recovery_preserves_records_and_fences_the_writer() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("interruption");
    let (writer, _) = store(&path, &A, &epoch, &genesis, "Default");
    drop(writer);
    let (plain, mut local) = Store::open(&path).unwrap();
    plain
        .write_confirmed(local.create_space("w", "Unsent", "one").unwrap())
        .unwrap();
    drop(plain);
    let (writer, _) = reopen(&path);
    let relay = Relay::fixture(&epoch, &[], &snapshot, &[]);
    let staged = relay
        .stage(&epoch, writer.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    pins(&path).fail_after_write.store(true, Ordering::SeqCst);
    assert!(writer.install_sync(epoch.clone(), staged, NOW).is_err());
    drop(writer);
    let (writer, local) = reopen(&path);
    assert_eq!(local.spaces[0].title, "Unsent");
    assert_eq!(writer.sync_pending().unwrap().queued, 0);
    assert_eq!(
        writer.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    );
    assert!(writer.seal_sync(epoch, Zeroizing::new(A), NOW).is_err());
}

#[test]
fn a_late_profile_binding_and_repeated_install_do_not_publish_missing_rows_as_deletes() {
    let (epoch, genesis, snapshot, _) = fixture();
    let (writer, mut ws) = store(&temporary("author"), &B, &epoch, &genesis, "Default");
    let mut ops = ws
        .register_profile_bindings(vec!["Profile 1".into()], false)
        .unwrap();
    let profile = ws.logical_profile_id("Profile 1").unwrap();
    ops.extend(
        ws.create_space_in_profile_ops("Work", "work", "Profile 1")
            .unwrap(),
    );
    writer.write_confirmed(ops).unwrap();
    let first = writer
        .seal_sync(epoch.clone(), Zeroizing::new(B), NOW)
        .unwrap()
        .unwrap();
    let path = temporary("observer");
    let (reader, _) = store(&path, &A, &epoch, &genesis, "Default");
    let received = reader
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    assert!(received.spaces.is_empty());
    reader
        .write_confirmed(vec![Op::Put(ararat_core::model::Record::ProfileBinding {
            directory: "Profile 2".into(),
            profile_id: profile,
        })])
        .unwrap();
    drop(reader);
    let relay = Relay::fixture(&epoch, &[end(&first)], &snapshot, &[&first]);
    for _ in 0..2 {
        let (reader, _) = reopen(&path);
        let staged = relay
            .stage(&epoch, reader.independent_pins().unwrap().unwrap(), false)
            .unwrap();
        let installed = reader.install_sync(epoch.clone(), staged, NOW).unwrap();
        assert_eq!(installed.spaces[0].title, "Work");
        assert_eq!(reader.sync_pending().unwrap(), Default::default());
    }
}

#[test]
fn unqueued_url_rebases_over_a_newer_remote_url_and_keeps_the_remote_title() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("rebase");
    let (writer, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://old.test").unwrap());
    let id = ws.selected("w").unwrap().to_owned();
    writer.write_confirmed(ops).unwrap();
    let first = seal_outbox(&writer, &epoch);
    writer
        .receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    let mut remote = writer.sync_state().unwrap();
    drop(writer);
    let (plain, mut local) = Store::open(&path).unwrap();
    plain
        .write_confirmed(local.set_tab_url(&id, "https://local.test").unwrap())
        .unwrap();
    drop(plain);
    let key = Key::v1("item", &id);
    let body = remote.winners()[&key].operation.body.clone().unwrap();
    let Some(Body::Item(mut item)) = records::parse(&key, &body).unwrap() else {
        unreachable!()
    };
    item.kind = ItemBodyKind::Tab {
        url: "https://remote.test".into(),
        saved_title: Some("Remote".into()),
    };
    let update = seal(
        &remote,
        &epoch,
        &B,
        vec![Operation {
            key,
            verb: Verb::Put,
            body: Some(serde_json::to_vec(&item).unwrap()),
        }],
        NOW + 1,
    );
    apply(&mut remote, &epoch, &update, NOW + 1);
    let relay = Relay::fixture(&epoch, &remote.heads(), &snapshot, &[&first, &update]);
    for _ in 0..2 {
        let (writer, _) = reopen(&path);
        let staged = relay
            .stage(&epoch, writer.independent_pins().unwrap().unwrap(), false)
            .unwrap();
        let installed = writer.install_sync(epoch.clone(), staged, NOW + 1).unwrap();
        assert!(
            matches!(&installed.items[&id].kind, ItemKind::Tab { url, saved_title }
            if url == "https://local.test" && saved_title.as_deref() == Some("Remote"))
        );
        assert_eq!(writer.sync_pending().unwrap().queued, 1);
    }
    let (writer, _) = reopen(&path);
    apply(&mut remote, &epoch, &seal_outbox(&writer, &epoch), NOW + 1);
    assert!(
        matches!(&remote.workspace(&local).unwrap().items[&id].kind, ItemKind::Tab { url, saved_title }
        if url == "https://local.test" && saved_title.as_deref() == Some("Remote"))
    );
}

#[test]
fn keep_local_stays_private_and_an_offline_edit_to_a_newer_schema_is_held() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("excluded");
    let (reader, _) = store(&path, &A, &epoch, &genesis, "Default");
    let update = seal(
        &LogState::default(),
        &epoch,
        &B,
        vec![Operation {
            key: Key {
                kind: "key_binding".into(),
                schema: 2,
                id: "new_tab".into(),
            },
            verb: Verb::Delete,
            body: None,
        }],
        NOW,
    );
    reader
        .receive_sync(epoch.clone(), update.header.name, update.raw.clone(), NOW)
        .unwrap();
    drop(reader);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("INSERT INTO sync_local_key VALUES ('space', 'local')", [])
        .unwrap();
    let (plain, mut ws) = Store::open(&path).unwrap();
    let mut ops = ws.create_space("w", "Private", "local").unwrap();
    ops.extend(ws.set_key_binding("new_tab", None).unwrap());
    plain.write_confirmed(ops).unwrap();
    drop(plain);
    let (reader, _) = reopen(&path);
    let relay = Relay::fixture(&epoch, &[end(&update)], &snapshot, &[&update]);
    let staged = relay
        .stage(&epoch, reader.independent_pins().unwrap().unwrap(), false)
        .unwrap();
    let installed = reader.install_sync(epoch, staged, NOW).unwrap();
    assert_eq!(installed.spaces[0].title, "Private");
    assert!(installed.key_binding_overrides.contains_key("new_tab"));
    let pending = reader.sync_pending().unwrap();
    assert_eq!((pending.queued, pending.blocked), (0, 1));
}
