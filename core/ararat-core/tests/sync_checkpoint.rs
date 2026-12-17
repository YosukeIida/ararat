mod sync_support;
mod sync_world;
use ararat_core::sync::{
    catchup::CatchUp,
    crypto::{digest, epoch_key},
    snapshot::{self, Purpose},
    transport::{Client, base64url},
};
use sync_world::*;
use zeroize::Zeroizing;
#[test]
fn recovery_replays_multiple_checkpoint_cuts() {
    let (mut w, _) = World::with_shared_tab();
    let epoch = w.relay.epoch.clone();
    let mut key = String::new();
    for i in 0..3 {
        let state = w.macs[0].store().sync_state().unwrap();
        let periodic = snapshot::seal(&epoch, &state, Purpose::Periodic, [36 + i; 16], &A).unwrap();
        if i == 0 {
            let chunk = w.relay.snapshot.chunks[0].clone();
            let v = ararat_core::sync::wire::decode(&chunk, 4096).unwrap();
            let name = ararat_core::sync::wire::Header::parse(&v.as_array().unwrap()[0])
                .unwrap()
                .name;
            w.relay.history.insert(base64url(&name), chunk);
        }
        let old = std::mem::replace(&mut w.relay.snapshot, periodic);
        key = base64url(&digest(&old.manifest));
        w.relay.history.insert(key.clone(), old.manifest);
        w.receive(0).unwrap();
        w.macs[0].open_tab("https://post.test");
        assert!(w.upload(0, Delivery::Acknowledged).unwrap());
        w.receive(0).unwrap();
    }
    let client = Client::new(&w.relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let catch = CatchUp {
        epoch: &epoch,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, epoch.epoch(), "relay"),
        relay_millis: w.clock,
        recovery_approval: None,
    };
    let replay = catch
        .verified_prefix(&client, &w.relay.heads(), false)
        .unwrap();
    assert_eq!(
        replay.state.winners(),
        w.macs[0].store().sync_state().unwrap().winners()
    );
    let raw = w.relay.history.get_mut(&key).unwrap();
    *raw.last_mut().unwrap() ^= 1;
    let client = Client::new(&w.relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    assert!(
        catch
            .verified_prefix(&client, &w.relay.heads(), false)
            .is_err()
    );
}

#[test]
fn pinned_reader_ignores_unneeded_bodies_but_rejects_a_fork_rollback_and_missing_suffix() {
    let (mut w, _) = World::with_shared_tab();
    let first = w.relay.logs.len() - 1;
    let original = w.relay.logs[first].raw.clone();
    w.relay.logs[first].raw.clear();
    w.receive(1).unwrap();
    let digest = w.relay.logs[first].chain;
    w.relay.logs[first].chain = [9; 32];
    assert!(w.receive(1).is_err());
    w.relay.logs[first].chain = digest;
    let head = w.relay.logs.pop().unwrap();
    assert!(w.receive(1).is_err());
    w.relay.logs.push(head);
    w.relay.logs[first].raw = original;
    w.macs[0].open_tab("https://suffix.test");
    assert!(w.upload(0, Delivery::Acknowledged).unwrap());
    w.relay.logs.last_mut().unwrap().raw.clear();
    assert!(w.receive(1).is_err());
}

#[test]
fn failed_checkpoint_upgrade_preserves_version_seven_and_pending_edits_for_retry() {
    let mut world = World::with_shared_spaces(&[]);
    let mac = &mut world.macs[0];
    let tabs = ["https://first.test", "https://second.test"].map(|url| mac.open_tab(url));
    mac.store = None;
    let path = mac.path.clone();
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(
        "DROP TRIGGER sync_clear_removal;
         DROP TABLE sync_removed;
         DROP TABLE sync_download;
         DROP TABLE sync_retired_checkpoint;
         DROP TABLE sync_checkpoint_release;
         DROP TABLE sync_checkpoint_retry;
         DROP TABLE sync_checkpoint_upload;
         DROP TABLE sync_checkpoint_progress;
         PRAGMA user_version = 7;
         CREATE INDEX sync_checkpoint_upload ON sync_outbox(status);",
    )
    .unwrap();
    drop(db);

    let before = std::fs::read(&path).unwrap();
    let error = ararat_core::storage::Store::open(&path).err().unwrap();
    assert!(error.0.contains("sync_checkpoint_upload"), "{error:?}");
    assert_eq!(std::fs::read(&path).unwrap(), before);

    let db = rusqlite::Connection::open(&path).unwrap();
    let version = || {
        db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))
            .unwrap()
    };
    assert_eq!(version(), 7);
    let queued: i64 = db
        .query_row(
            "SELECT count(*) FROM sync_outbox WHERE status = 'queued'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(queued > 0);
    db.execute_batch("DROP INDEX sync_checkpoint_upload")
        .unwrap();
    world.reopen(0);
    assert_eq!(version(), 8);
    world.converge().unwrap();
    for mac in &world.macs {
        for tab in &tabs {
            assert!(mac.workspace.items.contains_key(tab));
        }
    }
}

#[test]
fn newer_database_version_is_refused_without_changing_a_byte() {
    let mut world = World::with_shared_spaces(&["trip"]);
    let mac = &mut world.macs[0];
    mac.store = None;
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    db.execute_batch("PRAGMA journal_mode = DELETE; PRAGMA user_version = 9;")
        .unwrap();
    drop(db);
    let before = std::fs::read(&mac.path).unwrap();
    let error = ararat_core::storage::Store::open(&mac.path).err().unwrap();
    assert!(
        error.0.contains("unsupported database version"),
        "{error:?}"
    );
    assert_eq!(std::fs::read(&mac.path).unwrap(), before);
}
