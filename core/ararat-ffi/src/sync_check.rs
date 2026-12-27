use std::path::Path;
use std::sync::{Arc, Mutex};

use ararat_core::model::{Op, ProfileId, ProfileName, Record};
use ararat_core::storage::Store;
use ararat_core::sync::{
    crypto::{Epoch, digest, public_key},
    snapshot::{self, Snapshot},
};

use crate::{CoreError, Platform, SyncPlatform, WorkspaceStore};

const FIXTURE: &str = include_str!("../../ararat-core/tests/fixtures/sync-v1/genesis-and-log.json");
const GROUP: [u8; 16] = [42; 16];
const GENERATION: [u8; 16] = [43; 16];
const CONTENT: [u8; 32] = [44; 32];
const DEVICE_SEED: [u8; 32] = [45; 32];

fn hex(value: &serde_json::Value) -> Result<Vec<u8>, CoreError> {
    let text = value.as_str().filter(|text| text.len() % 2 == 0)
        .ok_or_else(|| CoreError::Store { message: "Invalid sync fixture".into() })?;
    (0..text.len()).step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16)
            .map_err(|_| CoreError::Store { message: "Invalid sync fixture".into() }))
        .collect()
}

fn fixture_data() -> Result<serde_json::Value, CoreError> {
    serde_json::from_str(FIXTURE).map_err(|error| CoreError::Store { message: error.to_string() })
}

fn fixture_lineage(data: &serde_json::Value) -> Result<Vec<Vec<u8>>, CoreError> {
    data["roster"].as_array()
        .ok_or_else(|| CoreError::Store { message: "Invalid sync fixture".into() })?
        .iter().map(hex).collect()
}

fn fixture_genesis(data: &serde_json::Value) -> Result<Snapshot, CoreError> {
    Ok(Snapshot { manifest: hex(&data["genesis_manifest"])?, chunks: vec![hex(&data["genesis_chunk"])?] })
}

fn fixture_epoch() -> Result<(Epoch, snapshot::Verified), CoreError> {
    let data = fixture_data()?;
    let epoch = Epoch::verify_roster(&fixture_lineage(&data)?, GROUP, GENERATION, public_key(&DEVICE_SEED), &CONTENT)?;
    let verified = snapshot::verify(&epoch, &fixture_genesis(&data)?, 0)?;
    Ok((epoch, verified))
}

#[uniffi::export]
impl WorkspaceStore {
    #[uniffi::constructor]
    pub fn open_replica_fixture(path: String, platform: Arc<dyn SyncPlatform>) -> Result<Arc<Self>, CoreError> {
        use ararat_core::sync::{
            catchup::continuity::{Directory, Map}, merge::State, pins::StatePin, replica::Replica,
            snapshot::state::{Manifest, Tree, state_root}, wire::*,
        };
        let store = Self::open_pinned_browser(path.clone(), false, platform.clone())?;
        let key = public_key(&DEVICE_SEED);
        let id = digest(&key);
        let directory = Directory { base: [8; 32], entries: vec![] };
        let signed = Manifest {
            scope: array([uint(2), bytes(GENERATION), bytes(GROUP), uint(1), uint(1), bytes([9; 32])]),
            revision: 1, positions: array([]), root: state_root(Tree::default().root(), directory.base, &[]),
            transition: [7; 32], parent: None, signer: id,
        }.sign(&DEVICE_SEED)?;
        let pin = StatePin::from_trusted(&encode(&signed), vec![(key, [1; 16])], &directory, id)?;
        let db = rusqlite::Connection::open(&path).map_err(|e| CoreError::Store { message: e.to_string() })?;
        Replica::install(&db, &Platform(platform.clone()), pin, directory,
            Map { items: Default::default(), bitmap: vec![] }, State::default())?;
        drop(store);
        Self::open_pinned_browser(path, false, platform)
    }

    pub fn verify_replica_fixture(&self) -> Result<u64, CoreError> {
        Ok(self.store.with_replica(|replica| Ok(replica.pending() as u64))?)
    }

    pub fn save_replica_pending(&self) -> Result<(), CoreError> {
        Ok(self.store.with_replica(|replica| replica.save_pending())?)
    }

    #[uniffi::constructor]
    pub fn open_sync_pins_fixture(path: String, platform: Arc<dyn SyncPlatform>) -> Result<Arc<Self>, CoreError> {
        let (epoch, genesis) = fixture_epoch()?;
        let (store, mut workspace) = Store::open_pinned(Path::new(&path), None, Arc::new(Platform(platform)))?;
        let ops = vec![
            Op::Put(Record::ProfileName { directory: "Default".into(), value: ProfileName { name: "Personal".into(), user_renamed: true } }),
            Op::Put(Record::ProfileBinding { directory: "Default".into(), profile_id: ProfileId([4; 16]) }),
        ];
        store.write_confirmed(ops.clone())?;
        for op in &ops { workspace.apply(op); }
        store.enable_sync(&epoch, digest(&public_key(&DEVICE_SEED)), &genesis)?;
        Ok(Arc::new(Self { store, workspace: Mutex::new(workspace.into()), live: Mutex::new(ararat_core::live::Live::new()), private: false, sync_installs: Default::default(),
        archive_installs: Default::default(), join_download: Default::default(), sync_page_changes: Default::default() }))
    }

    pub fn begin_sync_reset_fixture(&self, pins: Vec<u8>, manifest: Vec<u8>) -> Result<(), CoreError> {
        Ok(self.store.begin_sync_reset(pins, manifest)?)
    }

    pub fn pending_sync_reset_fixture(&self) -> Result<Option<Vec<u8>>, CoreError> {
        Ok(self.store.pending_sync_reset()?)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{SyncClockReading, SyncHttpRequest, SyncHttpResponse};

    fn fixture(path: String, slot: Arc<Slot>) -> Result<Arc<WorkspaceStore>, CoreError> {
        let store = WorkspaceStore::open_replica_fixture(path, slot)?;
        store.register_regular_profiles(vec!["Default".into()])?;
        Ok(store)
    }

    #[derive(Default)]
    struct Slot(Mutex<Option<Vec<u8>>>, std::sync::atomic::AtomicBool, Mutex<Vec<SyncHttpResponse>>, Mutex<std::sync::Weak<WorkspaceStore>>, Arc<crate::SyncRelayClock>, std::sync::atomic::AtomicU64);

    impl SyncPlatform for Slot {
        fn recovery_read(&self) -> Result<Option<Vec<u8>>, CoreError> { unreachable!() }
        fn recovery_save(&self, _: Option<Vec<u8>>, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
        fn recovery_install(&self, _: Vec<u8>, _: Vec<u8>, _: String) -> Result<(), CoreError> { unreachable!() }
        fn recovery_clear(&self, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
        fn relay_clock(&self) -> Arc<crate::SyncRelayClock> { self.4.clone() }
        fn allocate_profiles(&self, _: u64, _: Vec<String>, _: Vec<String>) -> Result<Vec<String>, CoreError> { unreachable!() }
        fn remove_legacy_sync(&self, _: Option<String>) -> bool { true }
        fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> {
            if self.1.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(CoreError::Store { message: "unreadable".into() });
            }
            Ok(self.0.lock().unwrap().clone())
        }
        fn pin_advance(&self, expected: Option<Vec<u8>>, next: Vec<u8>) -> Result<(), CoreError> {
            let mut slot = self.0.lock().unwrap();
            if *slot != expected { return Err(CoreError::Store { message: "changed".into() }); }
            *slot = Some(next);
            Ok(())
        }
        fn clock(&self) -> Option<SyncClockReading> { Some(SyncClockReading { boot: "test".into(), monotonic_millis: self.5.load(std::sync::atomic::Ordering::SeqCst) }) }
        fn request(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> {
            if request.url.ends_with("/page") {
                assert!(request.url.contains("/v2/"));
                if let Some(store) = self.3.lock().unwrap().upgrade() {
                    assert!(store.workspace.try_lock().is_ok());
                    store.rename_profile("main".into(), "Default".into(), "During HTTP".into())?;
                    assert_eq!(store.replica_pending()?.edits, 1);
                    self.5.fetch_add(1000, std::sync::atomic::Ordering::SeqCst);
                }
            }
            Ok(self.2.lock().unwrap().pop().unwrap())
        }
    }

    #[test]
    fn repair_after_restoring_a_pre_sync_database_allows_setup_and_keeps_edits() {
        use crate::sync_actions::{SyncDeployment, SyncLocalDamage};
        for version in [8, 12] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("workspace.sqlite");
            let slot = Arc::new(Slot::default());
            let open = || WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
            let store = open();
            store.create_space_in_profile("w".into(), "Kept".into(), "kept".into(), "Default".into()).unwrap();
            drop(store);
            rusqlite::Connection::open(&path).unwrap().pragma_update(None, "user_version", version).unwrap();
            drop(fixture(temp.path().join("live.sqlite").display().to_string(), slot.clone()).unwrap());
            let store = open();
            assert!(!store.replica_active());
            assert_eq!(store.replica_damage(None).unwrap(), Some(SyncLocalDamage::State));
            assert!(slot.pin_read().unwrap().is_some());
            assert!(store.repair_replica(None, SyncLocalDamage::State).unwrap());
            *slot.0.lock().unwrap() = None;
            let deployment = SyncDeployment { origin: "https://relay.test".into(), generation: GENERATION.to_vec(), operator: public_key(&DEVICE_SEED).to_vec() };
            store.prepare_creation(deployment, temp.path().join("backup.sqlite").display().to_string(), "{}".into(), None, None).unwrap();
            assert!(store.store.replica_local().unwrap().spaces.iter().any(|space| space.id == "kept"));
        }
    }

    #[test]
    fn clear_archive_does_not_wait_for_a_running_replica_sync() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_replica_fixture(path.display().to_string(), slot.clone()).unwrap();
        store.register_regular_profiles(vec!["Default".into()]).unwrap();
        store.create_space("main".into(), "Home".into(), "home".into()).unwrap();
        store.create_tab("main".into(), "https://archive.test".into()).unwrap();
        let id = store.workspace.lock().unwrap().selected("main").unwrap().to_owned();
        store.archive_item("main".into(), id.clone()).unwrap();
        let listed = store.replica_clear_archive_preview("main".into()).unwrap();
        assert_eq!(listed.len(), 1);
        let count = store.replica_pending().unwrap().edits;
        let (held, release) = std::sync::mpsc::channel();
        let (started, running) = std::sync::mpsc::channel();
        let syncing = store.clone();
        let sync = std::thread::spawn(move || syncing.store.with_replica(|_| {
            started.send(()).unwrap();
            release.recv().unwrap();
            Ok(())
        }).unwrap());
        running.recv().unwrap();
        let (done, finished) = std::sync::mpsc::channel();
        let clearing = store.clone();
        let edit = std::thread::spawn(move || {
            clearing.confirm_replica_clear_archive("main".into(), listed).unwrap();
            assert_eq!(clearing.replica_pending().unwrap().edits, count + 1);
            assert!(clearing.replica_clear_archive_preview("main".into()).unwrap().is_empty());
            clearing.create_tab("main".into(), "https://later.test".into()).unwrap();
            done.send(()).unwrap();
        });
        let waited = finished.recv_timeout(std::time::Duration::from_millis(500)).is_err();
        held.send(()).unwrap();
        sync.join().unwrap();
        edit.join().unwrap();
        assert!(!waited, "Clear Archive waited for the replica sync");
        assert!(store.store.waiting_clear().contains(&id));
        let pending = store.replica_pending().unwrap().edits;
        drop(store);
        for _ in 0..2 {
            let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
            assert!(store.replica_clear_archive_preview("main".into()).unwrap().is_empty());
            let duplicate = crate::ClearArchiveItem { id: id.clone(), label: String::new() };
            store.confirm_replica_clear_archive("main".into(), vec![duplicate]).unwrap();
            assert_eq!(store.replica_pending().unwrap().edits, pending);
            store.save_replica_pending().unwrap();
        }
    }

    #[test]
    fn replica_wait_survives_restart_and_keeps_edits_during_http() {
        use ararat_core::sync::{
            catchup::continuity::{Directory, Map}, merge::State, pins::StatePin,
            replica::Replica, snapshot::state::{Manifest, Tree, state_root}, wire::*,
        };
        use crate::sync_actions::SyncReplicaProgress;
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let open = || WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
        let store = open();
        let key = public_key(&DEVICE_SEED);
        let id = digest(&key);
        let directory = Directory { base: [8; 32], entries: vec![] };
        let signed = Manifest {
            scope: array([uint(2), bytes(GENERATION), bytes(GROUP), uint(1), uint(1), bytes([9; 32])]),
            revision: 1, positions: array([]), root: state_root(Tree::default().root(), directory.base, &[]),
            transition: [7; 32], parent: None, signer: id,
        }.sign(&DEVICE_SEED).unwrap();
        let pin = StatePin::from_trusted(&encode(&signed), vec![(key, [1; 16])], &directory, id).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        Replica::install(&db, &Platform(slot.clone()), pin, directory,
            Map { items: Default::default(), bitmap: vec![] }, State::default()).unwrap();
        let credentials = serde_json::to_vec(&serde_json::json!({
            "origin": "https://relay.test", "generation": GENERATION, "group": GROUP,
            "genesis": key, "operator": key, "signing": DEVICE_SEED, "sealing": DEVICE_SEED,
            "content": CONTENT, "recovery": CONTENT, "epoch": 1
        })).unwrap();
        for (retry_after, body, expected) in [
            (None, vec![], None),
            (Some(u64::MAX), encode(&array([uint(429), uint(u64::MAX)])), None),
            (None, encode(&array([uint(429), uint(60)])), Some(60)),
        ] {
            slot.2.lock().unwrap().push(SyncHttpResponse { status: 429, retry_after, body });
            let result = store.schedule_replica(credentials.clone(), slot.clone(), true);
            assert!(matches!(result, Err(CoreError::Sync {
                kind: crate::SyncFailureKind::RelayBusy { retry_after }, ..
            }) if retry_after == expected));
        }
        let time = || SyncHttpResponse { status: 200, retry_after: None, body: encode(&array([uint(1000), bytes(GENERATION)])) };
        let run = |store: &WorkspaceStore| store.run_replica_sync(credentials.clone(), slot.clone(), false, false);
        slot.2.lock().unwrap().extend([SyncHttpResponse {
            status: 200, retry_after: None, body: encode(&array([
                signed.clone(), array([]), array([]), array([bytes([8; 32]), uint(1), uint(1), bytes([255; 32])]),
                Value::Bool(true), Value::Null,
            ])),
        }, time()]);
        assert!(matches!(run(&store).unwrap().progress, SyncReplicaProgress::Current));
        let conflict = || SyncHttpResponse {
            status: 409, retry_after: None, body: encode(&array([uint(409), Value::Null])),
        };
        slot.2.lock().unwrap().extend([SyncHttpResponse {
            status: 503, retry_after: None, body: encode(&array([uint(503), Value::Null])),
        }, conflict(), conflict(), conflict()]);
        assert!(matches!(run(&store), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
        *slot.3.lock().unwrap() = Arc::downgrade(&store);
        slot.2.lock().unwrap().extend([SyncHttpResponse {
            status: 429, retry_after: Some(99), body: encode(&array([uint(429), uint(30)])),
        }]);
        let first = run(&store).unwrap();
        assert_eq!(first.group, GROUP);
        assert_eq!(first.devices, vec![id.to_vec()]);
        assert_eq!(first.pending, 1);
        assert!(!first.installed);
        assert!(matches!(first.progress, SyncReplicaProgress::Wait { retry_at_seconds: 1099, relay_now_seconds } if relay_now_seconds > 1000));
        drop(store);
        let restarted = open();
        assert_eq!(run(&restarted).unwrap().pending, 1);
        assert_eq!(restarted.workspace.lock().unwrap().profile_names["Default"].name, "During HTTP");
        assert!(slot.2.lock().unwrap().is_empty());
        let change = |name: &str| restarted.store.write_confirmed(vec![Op::Put(Record::ProfileName {
            directory: "Default".into(), value: ProfileName { name: name.into(), user_renamed: true },
        })]).unwrap();
        change("Before wait");

        assert!(run(&restarted).unwrap().installed);
        assert_eq!(restarted.sync_install_count(), 1);
        change("Before error");
        slot.5.store(301_000, std::sync::atomic::Ordering::SeqCst);
        slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
        assert!(matches!(run(&restarted), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
        assert_eq!(restarted.sync_install_count(), 2);
        assert_eq!(restarted.workspace.lock().unwrap().profile_names["Default"].name, "Before error");
        let stopped = |needs_roster| {
            let result = restarted.run_replica_sync(credentials.clone(), slot.clone(), true, false);
            if needs_roster {
                assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
            } else {
                let SyncReplicaProgress::Review { review } = result.unwrap().progress else { panic!("expected review") };
                assert!(review.reason == crate::sync_actions::SyncResetReason::MissingProofs);
                assert_eq!(review.edits, 3);
            }
            assert_eq!(restarted.replica_pending().unwrap().edits, 3);
            assert_eq!(restarted.workspace.lock().unwrap().profile_names["Default"].name, "Before error");
            assert!(slot.2.lock().unwrap().is_empty());
        };
        let mut changed = signed.clone();
        changed.as_array_mut().unwrap()[0].as_array_mut().unwrap()[0].as_array_mut().unwrap()[4] = uint(2);
        for (floor, head) in [(2, changed), (1, signed)] {
            slot.5.fetch_add(301_000, std::sync::atomic::Ordering::SeqCst);
            if floor == 2 {
                slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
            }
            let boundary = array([uint(floor), head]);
            slot.2.lock().unwrap().extend([
                SyncHttpResponse { status: 200, retry_after: None, body: encode(&array([Value::Null, boundary])) },
                conflict(), conflict(),
                SyncHttpResponse { status: 200, retry_after: None, body: encode(&array([uint(1100), bytes(GENERATION)])) },
            ]);
            stopped(floor == 2);
            restarted.store.with_replica(|r| {
                assert_eq!(r.review().is_some(), floor == 1);
                Ok(())
            }).unwrap();
        }
        stopped(false);
        *slot.0.lock().unwrap() = None;
        assert!(matches!(run(&restarted), Err(CoreError::Sync { kind: crate::SyncFailureKind::Other, .. })));
        drop(restarted);
        drop(db);
    }

    #[test]
    fn sync_lock_is_temporary_during_a_sync_transaction() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let store = fixture(path.to_string_lossy().into(), slot).unwrap();
        let blocker = rusqlite::Connection::open(&path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(matches!(store.replica_pending(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryDatabase, .. })));
        blocker.execute_batch("ROLLBACK").unwrap();
        assert!(store.replica_pending().is_ok());
        drop(blocker);
        drop(store);
    }

    #[test]
    fn worker_error_pages_leave_the_edit_queued_across_restart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let mut store = fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        store.create_space_in_profile("w".into(), "One".into(), "one".into(), "Default".into()).unwrap();
        for (status, text) in [(429, "<html>Error 1027</html>"), (503, "error code: 1027"), (403, "error code: 1027")] {
            slot.2.lock().unwrap().push(SyncHttpResponse { status, retry_after: None, body: text.as_bytes().to_vec() });
            let key = public_key(&DEVICE_SEED);
            let credentials = serde_json::to_vec(&serde_json::json!({
                "origin": "https://relay.test", "generation": GENERATION, "group": GROUP,
                "genesis": key, "operator": key, "signing": DEVICE_SEED, "sealing": DEVICE_SEED,
                "content": CONTENT, "recovery": CONTENT, "epoch": 1
            })).unwrap();
            let error = store.schedule_replica(credentials, slot.clone(), true).err().unwrap();
            use crate::SyncFailureKind;
            let message = match (status, error) {
                (429, CoreError::Sync { message, kind: SyncFailureKind::RelayBusy { retry_after: None } })
                | (503, CoreError::Sync { message, kind: SyncFailureKind::TemporaryNetwork })
                | (403, CoreError::Store { message }) => message,
                (_, error) => panic!("{error:?}"),
            };
            assert_eq!(message, format!("Relay returned HTTP {status}"));
            assert_eq!(store.replica_pending().unwrap().edits, 1);
            drop(store);
            store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, slot.clone()).unwrap();
            assert_eq!(store.replica_pending().unwrap().edits, 1);
            assert_eq!(store.replica_pending().unwrap().sealed, 0);
        }
        drop(store);
    }

    fn receive_change(name: &str, items: &[&str], edit: impl FnOnce(&mut ararat_core::model::Workspace)) {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join(format!("{name}.sqlite"));
        let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        let mut pages = Vec::new();
        for &item in items {
            pages.push(store.live_open("w".into(), item.into(), "https://example.test".into()).unwrap().id);
        }
        store.select_item("w".into(), items[0].into()).unwrap();
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        edit(&mut received);
        store.install_received(&mut local, received.clone());
        assert_eq!(**local, received);
        drop(local);
        assert!(store.pending_history_purges().unwrap().is_empty());
        let mut closed = store.take_sync_page_changes().closed;
        assert_eq!(store.pending_history_purges().unwrap().len(), received.history_purges.len());
        closed.sort();
        pages.sort();
        assert_eq!(closed, pages);
        assert!(items.iter().all(|&id| store.live_tab(id.into()).is_none()));
        assert_ne!(store.snapshot("w".into()).selected_id.as_deref(), Some(items[0]));
        drop(store);
    }

    #[test]
    fn receive_only_requests_new_open_selections_once() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
        store.create_space("w".into(), "Home".into(), "home".into()).unwrap();
        let mut local = store.workspace.lock().unwrap();
        local.create_tab("w", "https://one.test/").unwrap();
        let first = local.selected("w").unwrap().to_owned();
        let mut received = local.clone();
        received.create_tab("w", "https://two.test/").unwrap();
        let second = received.selected("w").unwrap().to_owned();
        store.install_received(&mut local, received.clone());
        received.rename_tab(&first, "Unrelated").unwrap();
        store.install_received(&mut local, received.clone());
        let changes = store.take_sync_page_changes();
        assert!(changes.closed.is_empty());
        assert_eq!(changes.selections, [("w".into(), second.clone())].into());
        store.install_received(&mut local, received.clone());
        assert!(store.take_sync_page_changes().selections.is_empty());
        received.select_item("w", &first).unwrap();
        store.install_received(&mut local, received.clone());
        received.items.get_mut(&first).unwrap().lifecycle = ararat_core::model::Lifecycle::Unloaded;
        store.install_received(&mut local, received);
        assert!(store.take_sync_page_changes().selections.is_empty());
        drop(local);
        drop(store);
    }

    #[test]
    fn receive_deleted_tab() {
        receive_change("tab", &["tab-spec"], |w| {
            w.archive_item("tab-spec").unwrap();
            w.delete_archive_item("tab-spec").unwrap();
        });
    }

    #[test]
    fn receive_archived_split() {
        receive_change("split", &["tab-a", "tab-b"], |w| { w.archive_item("split-1").unwrap(); });
    }

    #[test]
    fn receive_deleted_folder() {
        receive_change("folder", &["tab-spec"], |w| { w.delete_folder("folder-docs").unwrap(); });
    }

    #[test]
    fn receive_deleted_space() {
        receive_change("space", &["tab-spec", "tab-a", "tab-b"], |w| { w.delete_space("space-work").unwrap(); });
    }

    #[test]
    fn receive_archive_of_last_page_in_two_windows_and_restore() {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction};
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        let id = store.create_tab("w".into(), "https://music.test/".into()).unwrap().selected_id.unwrap();
        let open = || store.live_open("w".into(), id.clone(), "https://music.test/".into()).unwrap().id;
        let page = open();
        let tab = LiveTab {
            off_the_record: false, profile: crate::Profile::Default, live_id: page.clone(),
            item: Some(id.clone()), opener: None, navigated: false, url: None, title: None,
        };
        assert!(store.live_apply(LiveTransaction {
            off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine,
            strips: vec![LiveStrip { window: "w".into(), tabs: vec![tab], active: Some(page.clone()) }],
        }).unwrap().applied);
        store.show_space("second".into(), "one".into()).unwrap();
        store.select_item("second".into(), id.clone()).unwrap();
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        received.set_tab_url(&id, "https://other.test/").unwrap();
        store.install_received(&mut local, received.clone());
        let changes = store.take_sync_page_changes();
        assert!(changes.closed.is_empty() && changes.selections.is_empty());
        assert_eq!(store.live_tab(id.clone()), Some(page.clone()));
        received.archive_item(&id).unwrap();
        received.restore_item("w", &id).unwrap();
        store.install_received(&mut local, received.clone());
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert_eq!(store.live_tab(id.clone()), Some(page.clone()));
        received.archive_item(&id).unwrap();
        store.install_received(&mut local, received.clone());
        assert_eq!(store.take_sync_page_changes().closed, [page.clone()]);
        for window in ["w", "second"] {
            assert!(local.windows.contains_key(window));
            assert_eq!(local.selected(window), None);
        }
        received.restore_item("w", &id).unwrap();
        store.install_received(&mut local, received);
        drop(local);
        assert_ne!(open(), page);
        drop(store);
    }

    #[test]
    fn receive_sync_expiry_only_discards_idle_pages() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let store = fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        let start = 60_000_000;
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        let tab = || {
            let id = store.create_tab("w".into(), "https://example.test/".into()).unwrap().selected_id.unwrap();
            let page = store.live_open("w".into(), id.clone(), "https://example.test/".into()).unwrap().id;
            (id, page)
        };
        let (a, pa) = tab();
        let (b, pb) = tab();
        store.make_split("w".into(), a.clone(), b.clone(), crate::SplitSide::Right).unwrap();
        let (idle, page) = tab();
        let (renewed, pr) = tab();
        let (selected, ps) = tab();
        store.show_space("second".into(), "one".into()).unwrap();
        store.select_item("second".into(), a.clone()).unwrap();
        read_relay_time(&slot, start).unwrap();
        let mut workspace = store.workspace.lock().unwrap();
        let ops: Vec<_> = workspace.items.keys().map(|item| Op::Put(Record::LastSelected {
            item: item.clone(), at: start,
        })).collect();
        for op in &ops { workspace.apply(op); }
        store.store.write_confirmed(ops).unwrap();
        pass(&slot, 12 * 3_600_000);
        store.store.write_confirmed(workspace.stamp_selection(&renewed, start + 12 * 3_600_000)).unwrap();
        drop(workspace);
        pass(&slot, 60_000);
        let batch = store.live_auto_archive("w".into(), 0, vec![]).unwrap().unwrap();
        assert!(batch.snapshot.archive.iter().any(|entry| entry.id == idle));
        assert_eq!(batch.targets.len(), 1);
        assert_eq!(batch.targets[0].live_id, page);
        finish_expiry(&store, &batch.targets[0]);
        assert!(store.live_auto_archive("second".into(), 0, vec![]).unwrap().is_none());
        for (id, live) in [(a, pa), (b, pb), (selected, ps), (renewed, pr)] {
            assert_eq!(store.live_tab(id), Some(live));
        }
        let restored = store.restore_item("w".into(), idle.clone(), None).unwrap();
        assert!(!restored.archive.iter().any(|entry| entry.id == idle));
        assert_ne!(store.live_open("w".into(), idle, "https://example.test/".into()).unwrap().id, page);
        drop(store);
    }

    #[test]
    fn approval_keeps_paired_pages_and_closes_only_the_changed_directory() {
        approve_profile_change(false);
    }

    #[test]
    fn approval_reopens_the_selected_tab_in_its_new_space() {
        approve_profile_change(true);
    }

    fn approve_profile_change(moved_space: bool) {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction};
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        let mut tabs: Vec<_> = ["tab-spec", "tab-a", "tab-mail"].into_iter().map(|item| LiveTab {
            off_the_record: false, profile: store.item_profile(item.into()).unwrap(),
            live_id: store.live_open("w".into(), item.into(), "https://example.test".into()).unwrap().id,
            item: Some(item.into()), opener: None, navigated: false, url: None, title: None,
        }).collect();
        let apply = |rev, tabs| store.live_apply(LiveTransaction {
            off_the_record: false, epoch: 1, rev, cause: LiveCause::Engine,
            strips: vec![LiveStrip { window: "w".into(), tabs, active: None }],
        }).unwrap().applied;
        assert!(apply(0, tabs.clone()));
        let mail = tabs.pop().unwrap();
        store.select_item("w".into(), "tab-mail".into()).unwrap();
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        let shared = ProfileId([42; 16]);
        let paired = received.profile_bindings.insert("Default".into(), shared).unwrap();
        for item in received.items.values_mut() {
            if item.profile_id == Some(paired) { item.profile_id = Some(shared); }
        }
        let home = received.logical_profile_id("Profile 1").unwrap();
        let moved = received.items.get_mut("tab-mail").unwrap();
        moved.membership.parent = Some("pin-home".into());
        moved.profile_id = Some(home);
        if moved_space {
            moved.lifecycle = ararat_core::model::Lifecycle::Unloaded;
            received.windows.get_mut("w").unwrap().shown_space = Some("space-home".into());
        }
        store.install_received(&mut local, received.clone());
        store.install_received(&mut local, received);
        drop(local);
        let changes = store.take_sync_page_changes();
        assert_eq!(changes.closed, [mail.live_id]);
        assert_eq!(changes.selections, [("w".into(), "tab-mail".into())].into());
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert!(store.live_tab("tab-mail".into()).is_none());
        assert_eq!(store.item_profile("tab-mail".into()), Some(crate::Profile::Named("Profile 1".into())));
        if moved_space {
            let candidate = store.restoration_candidate("w".into()).unwrap();
            assert_eq!(candidate.space, "space-home");
            assert_eq!(candidate.id, changes.selections["w"]);
            store.live_open("w".into(), candidate.id, candidate.url).unwrap();
            let view = store.snapshot("w".into());
            assert_eq!(view.shown_space_id.as_deref(), Some("space-home"));
            assert_eq!(view.selected_id.as_deref(), Some("tab-mail"));
            return;
        }
        for tab in &tabs {
            assert_eq!(store.live_tab(tab.item.clone().unwrap()), Some(tab.live_id.clone()));
        }
        tabs.push(LiveTab {
            off_the_record: false, profile: tabs[0].profile.clone(), live_id: "new".into(),
            item: None, opener: None, navigated: false, url: Some("https://new.test".into()), title: None,
        });
        assert!(apply(1, tabs));
        assert!(store.item_for_live("new".into()).is_some());
        drop(store);
    }

    #[test]
    fn a_tab_that_a_receipt_repairs_keeps_its_page() {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction};
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        let page = store.live_open("w".into(), "tab-spec".into(), "https://example.test".into()).unwrap().id;
        let tabs = vec![LiveTab {
            off_the_record: false, profile: store.item_profile("tab-spec".into()).unwrap(), live_id: page.clone(),
            item: Some("tab-spec".into()), opener: None, navigated: false, url: None, title: None,
        }];
        let apply = |rev| store.live_apply(LiveTransaction {
            off_the_record: false, epoch: 1, rev, cause: LiveCause::Engine,
            strips: vec![LiveStrip { window: "w".into(), tabs: tabs.clone(), active: None }],
        }).unwrap();
        assert!(apply(0).applied);
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        let folder = received.items["tab-spec"].membership.parent.clone().unwrap();
        assert!(received.items.remove(&folder).is_some());
        assert!(!received.repair_tree().is_empty());
        assert_eq!(received.items["tab-spec"].membership.parent.as_ref(), Some(&received.spaces[0].today));
        store.install_received(&mut local, received);
        drop(local);
        assert!(store.take_sync_page_changes().closed.is_empty());
        let outcome = apply(1);
        assert!(outcome.applied && outcome.commands.is_empty());
        assert_eq!(store.live_tab("tab-spec".into()), Some(page));
        drop(store);
    }

    #[test]
    fn a_page_closes_if_either_profile_binding_is_missing() {
        for (before, after) in [(true, false), (false, true), (false, false)] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("workspace.sqlite");
            let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
            store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
            let page = store.live_open("w".into(), "tab-mail".into(), "https://example.test".into()).unwrap();
            let mut local = store.workspace.lock().unwrap();
            let mut received = local.clone();
            if !before { local.profile_bindings.remove("Default"); }
            if !after { received.profile_bindings.remove("Default"); }
            store.install_received(&mut local, received);
            drop(local);
            assert_eq!(store.take_sync_page_changes().closed, [page.id]);
            drop(store);
        }
    }

    #[test]
    fn profile_change_during_single_close() {
        change_during_close(&["tab-mail"]);
    }

    #[test]
    fn profile_change_during_bulk_close() {
        change_during_close(&["tab-a", "tab-b"]);
    }

    fn change_during_close(items: &[&str]) {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction, Profile};
        for answer in ["stay", "leave", "none"] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("workspace.sqlite");
            let store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, Arc::new(Slot::default())).unwrap();
            store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
            let tabs: Vec<_> = items.iter().chain([&"tab-spec"]).map(|&item| LiveTab {
                off_the_record: false, profile: store.item_profile(item.into()).unwrap(),
                live_id: store.live_open("w".into(), item.into(), "https://example.test".into()).unwrap().id,
                item: Some(item.into()), opener: None, navigated: false, url: None, title: None,
            }).collect();
            let apply = |rev, tabs| store.live_apply(LiveTransaction {
                off_the_record: false, epoch: 1, rev, cause: LiveCause::Engine,
                strips: vec![LiveStrip { window: "w".into(), tabs, active: None }],
            }).unwrap().applied;
            let mut expected: Vec<_> = tabs.iter().map(|t| t.live_id.clone()).collect();
            assert!(apply(0, tabs.clone()));
            let commands = if items.len() == 1 {
                vec![store.live_close(items[0].into()).unwrap()]
            } else {
                store.live_close_split("split-1".into()).unwrap().into_iter().map(|t| t.command).collect()
            };
            assert_eq!(commands.len(), items.len());
            assert!(apply(1, tabs));
            let mut local = store.workspace.lock().unwrap();
            let mut received = local.clone();
            let profile = received.logical_profile_id("Profile 1");
            received.spaces.iter_mut().find(|s| s.id == "space-work").unwrap().profile = ararat_core::model::Profile::from_directory("Profile 1");
            for row in received.items.values_mut() {
                if local.space_of(&row.id).is_some_and(|space| space.id == "space-work") { row.profile_id = profile; }
            }
            store.install_received(&mut local, received);
            drop(local);
            let mut discard = store.take_sync_page_changes().closed;
            discard.sort();
            expected.sort();
            assert_eq!(discard, expected);
            for command in commands {
                match answer {
                    "stay" => assert!(!store.live_cancel_close(command.id).unwrap()),
                    "leave" => assert!(!store.live_settle_close(command.id)),
                    _ => (),
                }
            }
            assert!(apply(2, vec![LiveTab {
                off_the_record: false, profile: Profile::Named("Profile 1".into()), live_id: "new".into(),
                item: None, opener: None, navigated: false, url: Some("https://new.test".into()), title: None,
            }]));
            assert!(store.item_for_live("new".into()).is_some());
            drop(store);
        }
    }

    const ARC: &str = include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");

    fn arc(store: &WorkspaceStore, sidebar: &str) -> crate::ImportResult {
        store.import_arc_sidebar("w".into(), sidebar.into(), None, None, None, None, None).unwrap()
    }

    #[test]
    fn importing_arc_again_requires_confirmation_before_replacing_a_synced_name_and_move() {
        use crate::ArcImportMode::*;
        let temp = tempfile::tempdir().unwrap();
        let store = fixture(temp.path().join("workspace.sqlite").display().to_string(), Arc::default()).unwrap();
        let attempt = |mode| store.import_arc_workspace("w".into(), ARC.into(), None, None, None, None, None, mode).unwrap();
        assert!(attempt(Local).is_none());
        assert!(attempt(Received).is_some());
        store.rename_tab("w".into(), "tab-spec".into(), "Edited".into()).unwrap();
        store.move_item("w".into(), "tab-spec".into(), "pin-work".into(), 0, false).unwrap();
        assert!(attempt(Received).is_none());
        let workspace = store.store.replica_local().unwrap();
        let tab = &workspace.items["tab-spec"];
        assert_eq!((tab.display_title(), tab.membership.parent.as_deref()), ("Edited", Some("pin-work")));
        assert!(attempt(Confirmed).is_some());
        assert_eq!(store.store.replica_local().unwrap().items["tab-spec"].display_title(), "Spec (renamed)");
    }

    #[test]
    fn arc_profile_change_respects_membership_and_preserves_queued_edits() {
        for mode in ["offline", "unreadable", "publishing", "off"] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("workspace.sqlite");
            let slot = Arc::new(Slot::default());
            let store = if mode == "off" {
                WorkspaceStore::open(path.display().to_string()).unwrap()
            } else {
                fixture(path.display().to_string(), slot.clone()).unwrap()
            };
            arc(&store, ARC);
            arc(&store, &ARC.replace("tab-mail", "new-mail"));
            assert!(store.workspace.lock().unwrap().items.contains_key("new-mail"));
            let db = rusqlite::Connection::open(&path).unwrap();
            match mode {
                "unreadable" => slot.1.store(true, std::sync::atomic::Ordering::SeqCst),
                "publishing" => { db.execute("UPDATE sync_replica SET slot=1 WHERE slot=0", []).unwrap(); }
                _ => {}
            }
            if mode == "offline" {
                let ops = store.workspace.lock().unwrap().rename_space("space-work", "Queued").unwrap();
                store.store.write(ops);
            }
            let before = store.workspace.lock().unwrap().clone();
            let sidebar = ARC.replace("Profile 1", "Profile 8").replace("tab-mail", "forbidden");
            let result = store.import_arc_sidebar("w".into(), sidebar,
                Some(include_str!("../../ararat-core/tests/fixtures/StorableWindows.json").into()),
                Some(r#"{"version":1,"userOverrides":[{"opaque":true}]}"#.into()),
                Some(r#"{"version":1,"rules":[{"id":"meet","sourceComponents":[{"id":"m","componentType":{"urlMatch":{"_0":{"contains":{}},"_1":"meet.google.com"}}}],"destination":{"space":{"_0":{"mostRecent":{}}}}}]}"#.into()),
                None, None).unwrap();
            if mode == "off" {
                assert!(result.workspace_refusal.is_none());
                assert!(store.is_regular_profile_registered("Profile 8".into()));
                assert!(store.workspace.lock().unwrap().items.contains_key("forbidden"));
                store.live_open("w".into(), "tab-spec".into(), "https://example.test".into()).unwrap();
                let loaded = store.workspace.lock().unwrap().clone();
                let both = ARC.replace(r#""default": true"#, r#""custom": { "_0": { "directoryBasename": "Profile 8" } }"#);
                assert!(matches!(store.import_arc_sidebar("w".into(), both, None, None, None, None, None), Err(CoreError::Import { .. })));
                assert_eq!(Store::open(&path).unwrap().1, loaded);
            } else {
                assert_eq!(**store.workspace.lock().unwrap(), before, "{mode}");
                assert!(result.workspace_refusal.unwrap().contains("profile of Home,"));
                assert!(result.favicon_profiles.is_empty());
                assert_eq!(store.last_error(), None);
                store.store.flush().unwrap();
                assert_eq!(Store::open(&path).unwrap().1, before, "{mode}");
                if mode == "offline" {
                    let both = ARC.replace("Profile 1", "Profile 8").replace(r#""default": true"#,
                        r#""custom": { "_0": { "directoryBasename": "Profile 8" } }"#);
                    assert!(arc(&store, &both).workspace_refusal.unwrap().contains("Queued and 1 other space,"));
                    assert_eq!(**store.workspace.lock().unwrap(), before);
                    store.live_open("w".into(), "tab-spec".into(), "https://example.test".into()).unwrap();
                    assert!(arc(&store, &both).workspace_refusal.is_some());
                }
            }
            drop(db);
            drop(store);
        }
    }

    pub(crate) fn folder_sidebar(count: usize, moved: bool) -> String {
        let mut data: serde_json::Value = serde_json::from_str(ARC).unwrap();
        let items = data["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
        let index = |id| items.iter().position(|v| v["id"] == id).unwrap();
        let folder = index("folder-docs");
        let spec = index("tab-spec");
        let work = index("pin-work");
        let home = index("pin-home");
        for i in 1..count {
            let id = format!("spec-{i}");
            let mut tab = items[spec].clone();
            tab["id"] = id.clone().into();
            items[folder]["childrenIds"].as_array_mut().unwrap().push(id.clone().into());
            items.extend([id.into(), tab]);
        }
        if moved {
            items[folder]["parentID"] = "pin-home".into();
            items[work]["childrenIds"] = serde_json::json!(["split-1"]);
            items[home]["childrenIds"] = serde_json::json!(["folder-docs"]);
        }
        data.to_string()
    }

    #[test]
    fn arc_large_folder_move_refuses_the_whole_workspace() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = fixture(path.display().to_string(), Arc::new(Slot::default())).unwrap();
        let same = folder_sidebar(3000, false);
        assert!(arc(&store, &same).workspace_refusal.is_none());
        assert!(arc(&store, &same.replace("Docs", "Manual")).workspace_refusal.is_none());
        let moved = folder_sidebar(3000, true).replace("Mail", "Inbox");
        store.store.flush().unwrap();
        let before = Store::open(&path).unwrap().1;
        let pending = store.replica_pending().unwrap().edits;
        let both = moved.replace("Profile 1", "Profile 8");
        assert!(arc(&store, &both).workspace_refusal.unwrap().contains("profile of Home,"));
        let result = arc(&store, &moved);
        assert_eq!(result.workspace_refusal.as_deref(), Some("Workspace was not imported. It would move the folder Docs to another profile, and Docs is too large to move while sync is on. If you already imported it on another Mac, you don't need to import it here. Otherwise, move the folder back in Arc and import again."));
        assert!(result.favicon_profiles.is_empty());
        assert_eq!(store.replica_pending().unwrap().edits, pending);
        assert_eq!(Store::open(&path).unwrap().1, before);
        assert_eq!(store.workspace.lock().unwrap().items["folder-docs"].display_title(), "Manual");
        drop(store);
    }

    #[test]
    fn arc_large_split_and_folder_are_named_once_each() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = fixture(path.display().to_string(), Arc::new(Slot::default())).unwrap();
        arc(&store, ARC);
        let split = ARC.replace(r#"["folder-docs", "split-1"]"#, r#"["folder-docs"]"#)
            .replace(r#""id": "split-1", "parentID": "pin-work""#, r#""id": "split-1", "parentID": "pin-home""#)
            .replace(r#""id": "pin-home", "parentID": null, "childrenIds": []"#, r#""id": "pin-home", "parentID": null, "childrenIds": ["split-1"]"#)
            .replace(".example.com\"", &format!(".example.com/{}\"", "a".repeat(530_000)));
        let reason = arc(&store, &split).workspace_refusal.unwrap();
        assert!(reason.contains("move the split view A, B to another profile, and it is too large"));
        let both = split.replace(r#"["folder-docs"]"#, "[]").replace(r#"["split-1"]"#, r#"["folder-docs", "split-1"]"#)
            .replace(r#""id": "folder-docs", "parentID": "pin-work""#, r#""id": "folder-docs", "parentID": "pin-home""#)
            .replace("docs.example.com/spec", &format!("docs.example.com/{}", "b".repeat(1_050_000)));
        let reason = arc(&store, &both).workspace_refusal.unwrap();
        assert!(reason.contains("the folder Docs and 1 other item to another profile, and they are too large"), "{reason}");
        assert!(reason.contains("move them back in Arc"));
        let same = ARC.replace("docs.example.com/spec", &format!("docs.example.com/{}", "b".repeat(1_050_000)));
        assert!(arc(&store, &same).workspace_refusal.is_none());
        let small_move = folder_sidebar(2, true).replace("mail.example.com/", &format!("mail.example.com/{}", "x".repeat(1_050_000)));
        assert!(arc(&store, &small_move).workspace_refusal.is_none());
        drop(store);
    }

    #[test]
    fn only_an_empty_unpaired_workspace_can_seed_a_space() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_pinned_browser(path.to_str().unwrap().into(), false, slot.clone()).unwrap();
        assert_eq!(store.initial_space_profile().as_deref(), Some("Default"));
        *slot.0.lock().unwrap() = Some(vec![1]);
        assert_eq!(store.initial_space_profile().as_deref(), Some("Default"));
        *slot.0.lock().unwrap() = None;
        slot.1.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(store.initial_space_profile().as_deref(), Some("Default"));
        store.register_regular_profiles(vec!["Work".into()]).unwrap();
        store.create_space_in_profile("w".into(), "One".into(), "one".into(), "Work".into()).unwrap();
        assert!(store.create_external_tab("w".into(), "one".into(), "Default".into(), "https://wrong.test".into()).is_err());
        let tab = store.create_external_tab("w".into(), "one".into(), "Work".into(), "https://work.test".into()).unwrap();
        store.archive_item("w".into(), tab.selected_id.unwrap()).unwrap();
        store.workspace.lock().unwrap().spaces.clear();
        let snapshot = store.snapshot("w".into());
        assert!(snapshot.archive.is_empty());
        assert!(snapshot.has_archived_items);
        assert_eq!(snapshot.suggested_profile.as_deref(), Some("Work"));
        assert_eq!(store.initial_space_profile(), None);
        drop(store);
    }

    fn review_store(name: &str) -> (Arc<WorkspaceStore>, Arc<Slot>) {
        let path = crate::temp_db::fresh_db(name);
        let slot = Arc::new(Slot::default());
        let store = fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        (store, slot)
    }

    fn read_relay_time(slot: &Arc<Slot>, millis: u64) -> Result<u64, ararat_core::storage::StoreError> {
        use ararat_core::sync::{transport::Client, wire::{array, bytes, encode, uint}};
        slot.2.lock().unwrap().push(SyncHttpResponse {
            status: 200, retry_after: None, body: encode(&array([uint(millis.div_ceil(1000)), bytes(GENERATION)])),
        });
        let platform = Platform(slot.clone());
        Client::new(&platform, "https://clock.test", GROUP, GENERATION, zeroize::Zeroizing::new(DEVICE_SEED))?.fresh_time()
    }

    fn pass(slot: &Slot, millis: u64) { slot.5.fetch_add(millis, std::sync::atomic::Ordering::SeqCst); }

    fn queued_clear(name: &str, count: usize) -> (Arc<WorkspaceStore>, std::path::PathBuf, Arc<Slot>) {
        let path = crate::temp_db::fresh_db(name);
        let slot = Arc::new(Slot::default());
        let store = fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        let id = store.create_tab("w".into(), "https://example.test/".into()).unwrap().selected_id.unwrap();
        let open = store.workspace.lock().unwrap().items[&id].clone();
        store.archive_item("w".into(), id.clone()).unwrap();
        let mut workspace = store.workspace.lock().unwrap();
        let archived = workspace.items[&id].clone();
        let mut ops = Vec::new();
        for i in 1..count {
            let mut tab = if i < 3064 { archived.clone() } else { open.clone() };
            tab.id = format!("!queued-{i:05}");
            tab.membership.order = format!("V{i:08}z");
            let op = Op::Put(Record::Item(tab));
            workspace.apply(&op);
            ops.push(op);
        }
        store.store.write_confirmed(ops).unwrap();
        drop(workspace);
        (store, path, slot)
    }

    #[test]
    fn a_pane_shown_alone_can_be_restored_and_deleted() {
        for delete in [false, true] {
            let (store, _, _) = queued_clear(if delete { "delete-pane" } else { "restore-pane" },70);
            let a = store.create_tab("w".into(), "https://a.test".into()).unwrap().selected_id.unwrap();
            let b = store.create_tab("w".into(), "https://b.test".into()).unwrap().selected_id.unwrap();
            let split = store.make_split("w".into(), a.clone(), b.clone(), crate::SplitSide::Left).unwrap().split;
            store.archive_item("w".into(), split.clone()).unwrap();
            let listed = store.replica_clear_archive_preview("w".into()).unwrap();
            let first = listed.into_iter().filter(|i| i.id != b).collect();
            let shown = store.confirm_replica_clear_archive("w".into(), first).unwrap();
            let waiting = store.store.waiting_clear();
            assert!(waiting.contains(&split) && waiting.contains(&a));
            assert_eq!(shown.archive.len(),1);
            assert_eq!(shown.archive[0].id,b);
            if delete {
                store.delete_archive_item("w".into(), b.clone()).unwrap();
                assert!(!store.workspace.lock().unwrap().items.contains_key(&b));
            } else {
                let restored = store.restore_item("w".into(), b.clone(), None).unwrap();
                assert_eq!(restored.selected_id.as_ref(),Some(&b));
                assert!(!store.workspace.lock().unwrap().is_archived(&b));
            }
            drop(store);
        }
    }

    #[test]
    fn only_waiting_members_disappear_from_folders_and_splits() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        for id in ["tab-spec", "split-1"] {
            store.archive_item("w".into(), id.into()).unwrap();
        }
        let mut view = store.workspace.lock().unwrap().clone();
        let mut other = view.items["tab-spec"].clone();
        other.id = "another".into();
        other.membership.order = "Z".into();
        view.items.insert(other.id.clone(), other);
        let waiting = ["tab-spec".to_string(), "tab-a".to_string()].into_iter().collect();
        let shown = crate::snapshot_with_clear(view.clone(), "w", &waiting);
        assert_eq!(shown.archive.len(), 2);
        assert!(shown.archive.iter().any(|row| row.id == "another"));
        let split = shown.archive.iter().find(|row| row.id == "split-1").unwrap();
        assert_eq!(split.tab_count, 1);
        assert_eq!(split.title, view.items["tab-b"].display_title());
        let mut waiting = waiting;
        waiting.insert("split-1".into());
        let shown = crate::snapshot_with_clear(view, "w", &waiting);
        assert!(shown.archive.iter().any(|row| row.id == "tab-b"));
        drop(store);
    }

    #[test]
    fn waiting_archive_retries_after_an_unreadable_pin() {
        let (store, _, slot) = queued_clear("retry", 70);
        let listed = store.replica_clear_archive_preview("w".into()).unwrap();
        slot.1.store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(store.confirm_replica_clear_archive("w".into(), listed).is_err());
        let listed = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 70);
        slot.1.store(false, std::sync::atomic::Ordering::SeqCst);
        store.confirm_replica_clear_archive("w".into(), listed).unwrap();
        store.store.flush().unwrap();
        assert!(store.snapshot("w".into()).archive.is_empty());
        drop(store);
    }

    #[test]
    fn confirmed_archive_is_hidden_across_restart() {
        let (store, path, slot) = queued_clear("restart", 70);
        let listed = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 70);
        let after = store.confirm_replica_clear_archive("w".into(), listed).unwrap();
        assert!(after.archive.is_empty() && !after.has_archived_items);
        assert!(store.replica_clear_archive_preview("w".into()).unwrap().is_empty());
        let edited = store.create_tab("w".into(), "https://example.test/new".into()).unwrap();
        assert!(edited.archive.is_empty());
        drop(store);
        let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot).unwrap();
        assert!(store.snapshot("w".into()).archive.is_empty());
        drop(store);
    }

    #[test]
    #[ignore]
    fn snapshot_with_three_thousand_waiting() {
        let (store, _, _) = queued_clear("cost", 4064);
        let listed = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 3064);
        store.confirm_replica_clear_archive("w".into(), listed).unwrap();
        let current = store.workspace.lock().unwrap().clone();
        assert_eq!(current.items.values().filter(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. })).count(), 4064);
        assert_eq!(current.archive().len(), 3064);
        for _ in 0..12 {
            let start = std::time::Instant::now();
            let snap = store.snapshot("w".into());
            assert!(snap.archive.is_empty());
            eprintln!("clear snapshot rows={} us={}", snap.archive.len(), start.elapsed().as_micros());
        }
        drop(store);
    }


    fn finish_expiry(store: &WorkspaceStore, target: &crate::LiveCloseTarget) {
        assert!(store.live_settle_close(target.command.id.clone()));
        store.live.lock().unwrap().forget_items(&[target.command.item.clone()].into_iter().collect());
    }

    fn expire(store: &WorkspaceStore, slot: &Arc<Slot>) -> Vec<String> {
        let now = store.workspace.lock().unwrap().last_selected.values().max().copied().unwrap();
        read_relay_time(slot, now).unwrap();
        pass(slot, 12 * 3_600_000 + 60_000);
        store.live_auto_archive("w".into(), 0, vec![]).unwrap().unwrap()
            .targets.into_iter().map(|target| {
                finish_expiry(store, &target);
                target.live_id
            }).collect()
    }

    fn review_tab(store: &WorkspaceStore) -> (String, String) {
        let id = store.create_tab("w".into(), "https://example.test/".into()).unwrap().selected_id.unwrap();
        let page = store.live_open("w".into(), id.clone(), "https://example.test/".into()).unwrap().id;
        (id, page)
    }

    #[test]
    fn background_audio_survives_wake_and_clock_changes_until_the_relay_counts_twelve_idle_hours() {
        let (store, slot) = review_store("playing");
        let (music, page) = review_tab(&store);
        review_tab(&store);
        let tick = |wall, playing| {
            let media = if playing { vec![music.clone()] } else { vec![] };
            store.live_auto_archive("w".into(), wall, media).unwrap();
            store.live_tab(music.clone())
        };
        assert_eq!(tick(u64::MAX, true), Some(page.clone()));
        read_relay_time(&slot, 1_796_000_000_000).unwrap();
        pass(&slot, 13 * 3_600_000);
        assert_eq!(tick(0, true), Some(page.clone()));
        pass(&slot, 30 * 60_000);
        assert_eq!(tick(u64::MAX, false), Some(page.clone()));
        pass(&slot, 11 * 3_600_000 + 45 * 60_000);
        assert_eq!(tick(0, false), Some(page));
        pass(&slot, 16 * 60_000);
        assert_eq!(tick(u64::MAX, false), None);
    }

    #[test]
    fn the_archive_timer_ignores_the_mac_clock_while_syncing() {
        let (store, slot) = review_store("timer");
        let (idle, _) = review_tab(&store);
        review_tab(&store);
        let archived = || store.workspace.lock().unwrap().is_archived(&idle);
        let tick = |now| store.live_auto_archive("w".into(), now, vec![]).unwrap();
        assert!(tick(u64::MAX).is_none() && !archived());
        read_relay_time(&slot, 1_796_000_000_000).unwrap();
        for now in [u64::MAX, 0] {
            tick(now);
            assert!(!archived());
        }
        pass(&slot, 11 * 3_600_000);
        slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
        let platform = Platform(slot.clone());
        let client = ararat_core::sync::transport::Client::new(
            &platform, "https://clock.test", GROUP, GENERATION, zeroize::Zeroizing::new(DEVICE_SEED)).unwrap();
        assert!(client.fresh_time().is_err());
        tick(u64::MAX);
        assert!(!archived());
        pass(&slot, 2 * 3_600_000);
        assert!(tick(0).is_some() && archived());
    }

    #[test]
    fn importing_from_arc_again_only_moves_activity_forward() {
        const HOUR: u64 = 3_600_000;
        let sidebar = include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json")
            .replace("\"unpinned\"", "\"swap\"").replace("\"pinned\"", "\"unpinned\"").replace("\"swap\"", "\"pinned\"");
        let tab = "tab-spec";
        for skew in [None, Some(-48 * HOUR as i64), Some(0), Some(48 * HOUR as i64)] {
            let (store, slot) = match skew {
                Some(_) => review_store(&format!("import-again-{skew:?}")),
                None => (WorkspaceStore::open(crate::temp_db::fresh_db("import-alone").display().to_string()).unwrap(), Arc::new(Slot::default())),
            };
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
            let relay = now.checked_add_signed(-skew.unwrap_or(0)).unwrap();
            if skew.is_some() { read_relay_time(&slot, relay).unwrap(); }
            let import = |age: u64| {
                let date = (now - age) as f64 / 1000.0 - 978_307_200.0;
                let windows = serde_json::json!({"windows": [{"expandedItems": [], "itemLastActiveDates": [tab, date]}]}).to_string();
                store.import_arc_sidebar("w".into(), sidebar.clone(), Some(windows), None, None, None, None).unwrap();
            };
            for (age, latest) in [(5 * HOUR, 5 * HOUR), (240 * HOUR, 5 * HOUR), (2 * HOUR, 2 * HOUR)] {
                import(age);
                store.live_auto_archive("w".into(), now, vec![]).unwrap();
                let workspace = store.workspace.lock().unwrap();
                assert!(!workspace.is_archived(tab), "{skew:?} {age}");
                assert!(workspace.last_selected[tab].abs_diff(relay - latest) < 120_000, "{skew:?} {age}");
            }
        }
    }

    #[test]
    fn tabs_imported_from_arc_expire_by_their_last_use() {
        let (store, slot) = review_store("import");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let used = now - 10 * 86_400_000;
        let sidebar = include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json")
            .replace("\"unpinned\"", "\"swap\"").replace("\"pinned\"", "\"unpinned\"").replace("\"swap\"", "\"pinned\"");
        let parsed = ararat_core::import::arc_sidebar(&sidebar, None, None, None, None, None).unwrap().0;
        let tabs: Vec<_> = parsed.items.values()
            .filter(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. })).map(|item| item.id.clone()).collect();
        let dates: Vec<_> = tabs.iter()
            .flat_map(|id| [serde_json::json!(id), serde_json::json!(used as f64 / 1000.0 - 978_307_200.0)]).collect();
        let windows = serde_json::json!({"windows": [{"expandedItems": [], "itemLastActiveDates": dates}]}).to_string();
        read_relay_time(&slot, now).unwrap();
        store.import_arc_sidebar("w".into(), sidebar, Some(windows), None, None, None, None).unwrap();
        let today = || store.snapshot("w".into()).spaces.iter()
            .flat_map(|space| space.today.iter().map(|row| row.id.clone())).filter(|id| tabs.contains(id)).count();
        assert!(today() > 0);
        store.live_auto_archive("w".into(), 0, vec![]).unwrap();
        assert_eq!(today(), 0);
        let workspace = store.workspace.lock().unwrap();
        for id in &tabs { assert!(workspace.last_selected[id].abs_diff(used) < 120_000); }
    }

    fn clock_credentials(origin: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({
            "origin": origin, "generation": GENERATION, "group": GROUP, "genesis": DEVICE_SEED, "operator": DEVICE_SEED,
            "signing": DEVICE_SEED, "sealing": DEVICE_SEED, "content": DEVICE_SEED, "recovery": DEVICE_SEED, "epoch": 1,
        })).unwrap()
    }

    #[test]
    fn without_a_relay_origin_the_timer_uses_the_mac_clock_until_a_relay_answers() {
        for (name, credentials) in [("missing", None), ("broken", Some(b"{".to_vec())), ("origin", Some(clock_credentials("relay")))] {
            let (store, slot) = review_store(&format!("no-origin-{name}"));
            let (first, _) = review_tab(&store);
            let (second, _) = review_tab(&store);
            let archived = |id: &str| store.workspace.lock().unwrap().is_archived(id);
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
            let later = now + 13 * 3_600_000;
            assert!(store.live_auto_archive("w".into(), later, vec![]).unwrap().is_none() && !archived(&first), "{name}");
            slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
            store.read_archive_clock(credentials, slot.clone()).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(slot.2.lock().unwrap().len(), 1, "{name}");
            store.live_auto_archive("w".into(), now, vec![]).unwrap();
            assert!(!archived(&first), "{name}");
            store.live_auto_archive("w".into(), later, vec![]).unwrap();
            assert!(archived(&first) && !archived(&second), "{name}");
            review_tab(&store);
            slot.2.lock().unwrap().clear();
            read_relay_time(&slot, now).unwrap();
            store.live_auto_archive("w".into(), u64::MAX, vec![]).unwrap();
            assert!(!archived(&second), "{name}");
            pass(&slot, 13 * 3_600_000);
            store.live_auto_archive("w".into(), 0, vec![]).unwrap();
            assert!(archived(&second), "{name}");
        }
    }

    #[test]
    fn the_archive_timer_gets_the_relay_time_while_sync_is_stopped() {
        use ararat_core::sync::wire::{array, bytes, encode, uint};
        for stop in ["keys", "pin", "anchor", "outbox", "image"] {
            let path = crate::temp_db::fresh_db(&format!("stopped-{stop}"));
            let slot = Arc::new(Slot::default());
            let store = fixture(path.display().to_string(), slot.clone()).unwrap();
            store.create_space("w".into(), "One".into(), "one".into()).unwrap();
            let (idle, _) = review_tab(&store);
            review_tab(&store);
            drop(store);
            let sql = match stop {
                "keys" => { slot.0.lock().unwrap().take(); None }
                "pin" => { slot.0.lock().unwrap().as_mut().unwrap()[0] ^= 1; None }
                "anchor" => Some("UPDATE sync_replica SET anchor=X'00'"),
                "outbox" => Some("UPDATE sync_outbox SET intent=X'00' WHERE status='state'"),
                _ => Some("UPDATE sync_replica SET image=X'00'"),
            };
            if let Some(sql) = sql { rusqlite::Connection::open(&path).unwrap().execute(sql, []).unwrap(); }
            let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
            let read = || store.read_archive_clock(Some(clock_credentials("https://clock.test")), slot.clone());
            slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
            assert!(matches!(read(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })), "{stop}");
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
            slot.2.lock().unwrap().push(SyncHttpResponse { status: 200, retry_after: None, body: encode(&array([uint(now), bytes([7; 16])])) });
            read().unwrap();
            read().unwrap();
            assert!(slot.2.lock().unwrap().is_empty(), "{stop}");
            store.live_auto_archive("w".into(), now * 1000, vec![]).unwrap_or_else(|error| panic!("{stop}: {error}"));
            assert!(!store.workspace.lock().unwrap().is_archived(&idle), "{stop}");
            pass(&slot, 13 * 3_600_000);
            if matches!(stop, "outbox" | "image") {
                store.live_auto_archive("w".into(), now * 1000, vec![]).unwrap();
                assert!(!store.workspace.lock().unwrap().is_archived(&idle), "{stop}");
            }
            store.live_auto_archive("w".into(), now * 1000 + 13 * 3_600_000, vec![]).unwrap_or_else(|error| panic!("{stop}: {error}"));
            assert!(store.workspace.lock().unwrap().is_archived(&idle), "{stop}");
            drop(store);
            let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
            assert!(store.workspace.lock().unwrap().is_archived(&idle), "{stop}");
        }
    }

    #[test]
    fn a_removed_mac_archives_by_its_own_clock() {
        use ararat_core::sync::wire::{array, encode, uint};
        let path = crate::temp_db::fresh_db("removed");
        let slot = Arc::new(Slot::default());
        let store = fixture(path.display().to_string(), slot.clone()).unwrap();
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        let (idle, _) = review_tab(&store);
        review_tab(&store);
        store.save_replica_pending().unwrap();
        slot.0.lock().unwrap().take();
        let proof = encode(&array([array([0; 32].map(uint)), array([])]));
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute("INSERT INTO sync_retirement VALUES(1,?1,?2)", rusqlite::params![digest(&public_key(&DEVICE_SEED)), proof]).unwrap();
        assert!(store.live_auto_archive("w".into(), u64::MAX, vec![]).unwrap().is_some());
        assert!(store.workspace.lock().unwrap().is_archived(&idle));
    }

    #[test]
    fn deleting_one_expired_row_purges_only_that_tab_and_closes_its_page() {
        let (store, slot) = review_store("expired-row");
        let (idle, page) = review_tab(&store);
        let (other, _) = review_tab(&store);
        review_tab(&store);
        let closed = expire(&store, &slot);
        let prior = store.pending_history_purges().unwrap();
        store.acknowledge_history_purges(prior.into_iter().map(|p| p.id).collect()).unwrap();
        let after = store.delete_archive_item("w".into(), idle.clone()).unwrap();
        assert_eq!(after.archive.len(), 1);
        assert_eq!(after.archive[0].id, other);
        assert!(store.workspace.lock().unwrap().is_archived(&other));
        assert!(closed.contains(&page));
        let purges = store.pending_history_purges().unwrap();
        assert_eq!(purges.len(), 1);
        assert_eq!(purges[0].item, idle);
    }

    #[test]
    fn review_clear_archive_between_expiry_and_the_tick() {
        let (store, slot) = review_store("clear");
        let (idle, page) = review_tab(&store);
        let (_selected, _) = review_tab(&store);
        let closed = expire(&store, &slot);
        assert!(store.snapshot("w".into()).archive.iter().any(|entry| entry.id == idle));
        let items = store.replica_clear_archive_preview("w".into()).unwrap();
        assert!(items.iter().any(|item| item.id == idle));
        store.confirm_replica_clear_archive("w".into(), items).unwrap();
        assert!(store.snapshot("w".into()).archive.is_empty());
        assert!(closed.contains(&page));
    }

    #[test]
    fn review_clear_archive_of_a_row_opened_while_the_sheet_waits() {
        let (store, slot) = review_store("sheet");
        let (idle, old) = review_tab(&store);
        review_tab(&store);
        let closed = expire(&store, &slot);
        assert_eq!(closed, [old]);
        let items = store.replica_clear_archive_preview("w".into()).unwrap();
        store.show_space("second".into(), "one".into()).unwrap();
        store.restore_item("second".into(), idle.clone(), None).unwrap();
        store.select_item("second".into(), idle.clone()).unwrap();
        let page = store.live_open("second".into(), idle.clone(), "https://example.test/".into()).unwrap().id;
        store.confirm_replica_clear_archive("w".into(), items).unwrap();
        assert!(store.workspace.lock().unwrap().items.contains_key(&idle));
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert_eq!(store.live_tab(idle).unwrap(), page);
    }

    #[test]
    fn review_orphan_of_a_deleted_space() {
        let (store, _) = review_store("orphan");
        let (tab, page) = review_tab(&store);
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        received.spaces.clear();
        received.items.retain(|id, _| *id == tab);
        for window in received.windows.values_mut() { window.selected = None; }
        store.install_received(&mut local, received);
        drop(local);
        assert_eq!(store.take_sync_page_changes().closed, [page]);
    }

    #[test]
    fn clear_skips_renewed_tabs_and_new_arrivals() {
        let (store, slot) = review_store("renewed");
        let (renewed, page) = review_tab(&store);
        let (expired, expired_page) = review_tab(&store);
        review_tab(&store);
        let closed = expire(&store, &slot);
        assert!(closed.contains(&page) && closed.contains(&expired_page));
        let items = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(items.len(), 2);
        store.restore_item("w".into(), renewed.clone(), None).unwrap();
        let page = store.live_open("w".into(), renewed.clone(), "https://example.test/".into()).unwrap().id;
        let (added, _) = review_tab(&store);
        store.archive_item("w".into(), added.clone()).unwrap();
        let after = store.confirm_replica_clear_archive("w".into(), items).unwrap();
        assert!(after.archive.iter().any(|row| row.id == added));
        assert!(!after.archive.iter().any(|row| row.id == expired));
        assert_eq!(store.live_tab(renewed), Some(page));
    }

    #[test]
    fn clear_without_sync_keeps_a_restored_folder_tab_and_a_detached_split_pane() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        for id in ["tab-spec", "split-1"] {
            store.archive_item("w".into(), id.into()).unwrap();
        }
        let items = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(items.len(), 4);
        store.restore_item("w".into(), "tab-spec".into(), None).unwrap();
        let page = store.live_open("w".into(), "tab-spec".into(), "https://example.test/".into()).unwrap().id;
        {
            let mut local = store.workspace.lock().unwrap();
            let mut received = local.clone();
            let tab = received.items.get_mut("tab-a").unwrap();
            tab.membership.parent = Some("today-work".into());
            tab.lifecycle = ararat_core::model::Lifecycle::Open;
            store.store.write_confirmed(vec![Op::Put(Record::Item(tab.clone()))]).unwrap();
            store.install_received(&mut local, received);
        }
        store.archive_little_window("w".into(), "Default".into(), "https://later.test/".into(), "Later".into()).unwrap();
        let after = store.confirm_replica_clear_archive("w".into(), items).unwrap();
        assert_eq!(after.archive.len(), 1);
        assert_eq!(after.archive[0].title, "Later");
        assert_eq!(store.live_tab("tab-spec".into()), Some(page));
        assert!(store.take_sync_page_changes().closed.is_empty());
        let local = store.workspace.lock().unwrap();
        assert!(local.items.contains_key("tab-a") && !local.is_archived("tab-a"));
        assert!(!local.items.contains_key("tab-b") && !local.items.contains_key("split-1"));
    }

    #[test]
    fn restoring_an_expired_tab_renews_even_at_the_cached_millisecond() {
        let (store, slot) = review_store("same-time");
        let (id, _) = review_tab(&store);
        review_tab(&store);
        expire(&store, &slot);
        let listed = store.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 1);
        store.restore_item("w".into(), id.clone(), None).unwrap();
        let mut local = store.workspace.lock().unwrap();
        let cached = local.last_selected[&id];
        store.store.write_confirmed(local.renew_expired(&id, cached)).unwrap();
        drop(local);
        let after = store.confirm_replica_clear_archive("w".into(), listed).unwrap();
        assert!(after.archive.is_empty());
        assert!(store.workspace.lock().unwrap().items.contains_key(&id));
    }

    #[test]
    fn the_fixture_writes_through_independent_pins_and_reports_a_fenced_mismatch() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        let path = dir.join("db.sqlite").to_str().unwrap().to_owned();
        let slot = Arc::new(Slot::default());
        let store = fixture(path.clone(), slot.clone()).unwrap();
        assert_eq!(store.verify_replica_fixture().unwrap(), 0);
        store.create_space_in_profile("w".into(), "One".into(), "one".into(), "Default".into()).unwrap();
        store.save_replica_pending().unwrap();
        drop(store);
        let reopened = WorkspaceStore::open_pinned_browser(path, false, slot.clone()).unwrap();
        assert_eq!(reopened.verify_replica_fixture().unwrap(), 1);
        assert!(slot.0.lock().unwrap().take().is_some());
        assert!(reopened.verify_replica_fixture().is_err());
        reopened.create_space_in_profile("w".into(), "Two".into(), "two".into(), "Default".into()).unwrap();
        assert!(slot.0.lock().unwrap().is_none());
    }

    #[test]
    fn a_rule_without_a_space_opens_in_its_own_profile() {
        use crate::{Destination, MatchStyle, Profile, Rule, SpaceTarget, UrlCondition};
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("workspace.sqlite");
        let store = WorkspaceStore::open(path.to_str().unwrap().into()).unwrap();
        store.register_regular_profiles(vec!["Work".into()]).unwrap();
        let work = Profile::Named("Work".into());
        store.add_rule("w".into(), Rule {
            id: "work".into(),
            conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "work.test".into() }],
            destination: Destination::Space(SpaceTarget::MostRecent),
            profile: work.clone(),
        }).unwrap();
        assert_eq!(store.route("https://work.test".into()).destination, Destination::LittleWindow(work));
        assert_eq!(store.route("https://home.test".into()).destination, Destination::LittleWindow(Profile::Default));
        drop(store);
    }
}

#[test]
fn sync_retry_uses_the_failure_source() {
    use crate::{CoreError, SyncFailureKind};
    use ararat_core::storage::StoreError;
    for status in [408, 500, 502, 503, 504] {
        let mut error = StoreError::http(status);
        error.0 = "changed wording".into();
        assert!(matches!(CoreError::from(error), CoreError::Sync { kind: SyncFailureKind::TemporaryNetwork, .. }));
    }
    assert!(matches!(CoreError::from(StoreError::http(429)), CoreError::Sync { kind: SyncFailureKind::RelayBusy { retry_after: None }, .. }));
    for delay in [None, Some(1), Some(300), Some(86400)] {
        let error = StoreError::http_retry(507, delay);
        assert!(matches!(CoreError::rotation(error), CoreError::Sync {
            kind: SyncFailureKind::RelayLimit { retry_after }, ..
        } if retry_after == delay));
    }
    assert!(matches!(CoreError::from(StoreError::http(507)), CoreError::Store { message } if message == "Relay returned HTTP 507"));
    for status in [401, 403, 409, 426, 507, 524] {
        assert!(matches!(CoreError::from(StoreError::http(status)), CoreError::Store { .. }));
    }
    for code in [rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_LOCKED] {
        let db = rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(code), Some("different".into()));
        let error = StoreError::from(db);
        assert_eq!(error.1, ararat_core::storage::StoreFailure::DatabaseBusy);
        assert!(matches!(CoreError::from(error), CoreError::Store { .. }));
    }
    assert!(matches!(CoreError::from(StoreError::new("database is locked".into())), CoreError::Store { .. }));
}
