use std::path::Path;
use std::sync::{Arc, Mutex};

use ararat_core::model::{Op, ProfileId, ProfileName, Record};
use ararat_core::storage::Store;
use ararat_core::sync::{
    WriterState,
    crypto::{Epoch, digest, public_key},
    snapshot::{self, Snapshot},
};

use crate::{CoreError, Platform, SyncPlatform, WorkspaceStore};

const FIXTURE: &str = include_str!("../../ararat-core/tests/fixtures/sync-v1/genesis-and-log.json");
const GROUP: [u8; 16] = [42; 16];
const GENERATION: [u8; 16] = [43; 16];
const CONTENT: [u8; 32] = [44; 32];
const DEVICE_SEED: [u8; 32] = [45; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SyncWriterState { Unsealed, Sealed, Uncertain, Accepted, Oversized, Paused, Fenced }

impl From<WriterState> for SyncWriterState {
    fn from(state: WriterState) -> Self {
        match state {
            WriterState::Unsealed => Self::Unsealed,
            WriterState::Sealed => Self::Sealed,
            WriterState::Uncertain => Self::Uncertain,
            WriterState::Accepted => Self::Accepted,
            WriterState::Oversized => Self::Oversized,
            WriterState::Paused => Self::Paused,
            WriterState::Fenced => Self::Fenced,
        }
    }
}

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
        Ok(Arc::new(Self { store, workspace: Mutex::new(workspace.into()), live: Mutex::new(ararat_core::live::Live::new()), private: false, sync_installs: Default::default(), sync_attempts: Default::default(), receive: Default::default(), sync_page_changes: Default::default() }))
    }

    pub fn sync_writer_state(&self) -> Result<Option<SyncWriterState>, CoreError> {
        Ok(self.store.writer_state()?.map(Into::into))
    }
}

#[cfg(test)]
#[path = "../../ararat-core/tests/sync_support/bulk.rs"]
mod bulk;

#[cfg(test)]
#[path = "../../ararat-core/tests/sync_world/relay.rs"]
mod relay;

#[cfg(test)]
mod tests {
    use super::{relay::Relay, *};
    use crate::{SyncClockReading, SyncHttpRequest, SyncHttpResponse};
    use ararat_core::model::Workspace;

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
    fn clear_archive_does_not_wait_for_a_running_replica_sync() {
        let path = std::env::temp_dir().join(format!("ararat-clear-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn replica_wait_survives_restart_and_keeps_edits_during_http() {
        use ararat_core::sync::{
            catchup::continuity::{Directory, Map}, merge::State, pins::StatePin,
            replica::Replica, snapshot::state::{Manifest, Tree, state_root}, wire::*,
        };
        use crate::sync_actions::SyncReplicaProgress;
        let path = std::env::temp_dir().join(format!("ararat-replica-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn relay_waits_include_the_lease_and_the_tail_limit_without_a_header() {
        use ararat_core::sync::{transport::{Method, Request, Transport}, wire::*};
        use crate::sync_actions::{CycleTransport, Receive};
        for (status, seconds, expected) in [(409, 123, Some(123)), (409, 0, None), (409, 1801, None), (507, 300, Some(300))] {
            let slot = Arc::new(Slot::default());
            slot.2.lock().unwrap().push(SyncHttpResponse {
                status, retry_after: None, body: encode(&array([uint(status.into()), uint(seconds)])),
            });
            let network = CycleTransport {
                adapter: &Platform(slot),
                receive: &Receive::default(), delay: Default::default(), waiting_for_lease: Default::default(), quota: Default::default(), failure: Default::default(),
            };
            network.execute(Request {
                method: Method::Put, url: "https://relay.test/blobs/a".into(),
                headers: vec![], body: vec![], response_limit: 128,
            }).unwrap();
            assert_eq!(network.delay.get(), expected);
        }
    }

    #[test]
    fn sync_lock_is_temporary_during_a_sync_transaction() {
        let path = std::env::temp_dir().join(format!("ararat-sync-lock-{}.sqlite", std::process::id()));
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_sync_pins_fixture(path.to_string_lossy().into(), slot).unwrap();
        let blocker = rusqlite::Connection::open(&path).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        assert!(matches!(store.sync_pending(), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryDatabase, .. })));
        blocker.execute_batch("ROLLBACK").unwrap();
        assert!(store.sync_pending().is_ok());
        drop(blocker);
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn worker_error_pages_leave_the_edit_queued_across_restart() {
        let path = std::env::temp_dir().join(format!("ararat-worker-{}.sqlite", std::process::id()));
        let slot = Arc::new(Slot::default());
        let mut store = WorkspaceStore::open_sync_pins_fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        store.create_space_in_profile("w".into(), "One".into(), "one".into(), "Default".into()).unwrap();
        for (status, text) in [(429, "<html>Error 1027</html>"), (503, "error code: 1027"), (403, "error code: 1027")] {
            slot.2.lock().unwrap().push(SyncHttpResponse { status, retry_after: None, body: text.as_bytes().to_vec() });
            let cycle = crate::SyncCycle {
                origin: "https://relay.test".into(), group: GROUP.into(), generation: GENERATION.into(),
                genesis_key: public_key(&DEVICE_SEED).into(), operator: vec![66; 32],
                device_seed: DEVICE_SEED.into(), epoch_secret: CONTENT.into(), sealing_secret: None,
                prior_secret: None, recovery_approval: None, reenrollment_approval: None,
            };
            let error = store.run_sync_cycle("w".into(), cycle, slot.clone()).err().unwrap();
            let CoreError::Sync { message, kind: crate::SyncFailureKind::TemporaryNetwork } = error else { panic!() };
            assert_eq!(message, "Relay request failed");
            assert_eq!(store.sync_pending().unwrap().queued, 1);
            drop(store);
            store = WorkspaceStore::open_pinned_browser(path.to_string_lossy().into(), false, slot.clone()).unwrap();
            assert_eq!(store.sync_pending().unwrap().queued, 1);
            assert_eq!(store.sync_writer_state().unwrap(), Some(SyncWriterState::Unsealed));
        }
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    fn receive_change(name: &str, items: &[&str], edit: impl FnOnce(&mut ararat_core::model::Workspace)) {
        let path = std::env::temp_dir().join(format!("ararat-receive-{name}-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn receive_only_requests_new_open_selections_once() {
        let path = std::env::temp_dir().join(format!("ararat-selection-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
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
        let path = std::env::temp_dir().join(format!("ararat-last-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn receive_sync_expiry_only_discards_idle_pages() {
        use ararat_core::sync::clock::{Reading, Sample};
        let path = std::env::temp_dir().join(format!("ararat-expiry-{}.sqlite", std::process::id()));
        let store = WorkspaceStore::open_sync_pins_fixture(path.to_string_lossy().into(), Arc::new(Slot::default())).unwrap();
        let sample = |relay_millis| store.store.sync_record_sample(Sample {
            reading: Reading { boot: "test".into(), monotonic_millis: 0 }, relay_millis,
        }).unwrap();
        let start = 60_000_000;
        sample(start);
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
        let limit = start + 12 * 3_600_000;
        sample(limit);
        store.store.write_confirmed(vec![Op::Put(Record::LastSelected { item: renewed.clone(), at: limit })]).unwrap();
        store.live_auto_archive("w".into(), 0).unwrap();
        assert!(store.take_sync_page_changes().closed.is_empty());
        sample(limit + 60_000);
        let pending = store.store.sync_pending().unwrap();
        let pins = store.store.independent_pins().unwrap();
        let before = store.workspace.lock().unwrap().clone();
        let batch = store.live_auto_archive("w".into(), 0).unwrap().unwrap();
        assert!(batch.snapshot.archive.iter().any(|entry| entry.id == idle));
        assert_eq!(store.take_sync_page_changes().closed, [page.clone()]);
        store.live_auto_archive("second".into(), 0).unwrap();
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert_eq!(**store.workspace.lock().unwrap(), before);
        assert_eq!(store.store.sync_pending().unwrap(), pending);
        assert_eq!(store.store.independent_pins().unwrap(), pins);
        for (id, live) in [(a, pa), (b, pb), (selected, ps), (renewed, pr)] {
            assert_eq!(store.live_tab(id), Some(live));
        }
        let restored = store.restore_item("w".into(), idle.clone(), None).unwrap();
        assert!(!restored.archive.iter().any(|entry| entry.id == idle));
        assert_ne!(store.live_open("w".into(), idle, "https://example.test/".into()).unwrap().id, page);
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn approval_keeps_paired_pages_and_closes_only_the_changed_directory() {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction};
        let path = std::env::temp_dir().join(format!("ararat-owners-{}.sqlite", std::process::id()));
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
        store.install_received(&mut local, received);
        drop(local);
        let changes = store.take_sync_page_changes();
        assert_eq!(changes.closed, [mail.live_id]);
        assert_eq!(changes.selections, [("w".into(), "tab-mail".into())].into());
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert!(store.live_tab("tab-mail".into()).is_none());
        assert_eq!(store.item_profile("tab-mail".into()), Some(crate::Profile::Named("Profile 1".into())));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_tab_that_a_receipt_repairs_keeps_its_page() {
        use crate::{LiveCause, LiveStrip, LiveTab, LiveTransaction};
        let path = std::env::temp_dir().join(format!("ararat-repaired-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    type Change = fn(&mut Workspace) -> Vec<Op>;

    struct Cycling {
        pins: Slot,
        relay: Mutex<Relay>,
        lineage: Vec<Vec<u8>>,
        proof: ararat_core::sync::wire::Value,
        seconds: u64,
        waiting: Mutex<Option<(std::sync::Weak<WorkspaceStore>, u64, Change)>>,
    }

    impl Cycling {
        fn edit_once_received(&self) {
            let mut waiting = self.waiting.lock().unwrap();
            let Some((store, installs, change)) = waiting.as_ref() else { return };
            let store = store.upgrade().unwrap();
            if store.sync_installs.load(std::sync::atomic::Ordering::Acquire) == *installs { return; }
            let Ok(mut workspace) = store.workspace.try_lock() else { return };
            store.store.write(change(&mut workspace));
            drop(workspace);
            *waiting = None;
        }
    }

    impl SyncPlatform for Cycling {
        fn recovery_read(&self) -> Result<Option<Vec<u8>>, CoreError> { unreachable!() }
        fn recovery_save(&self, _: Option<Vec<u8>>, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
        fn recovery_install(&self, _: Vec<u8>, _: Vec<u8>, _: String) -> Result<(), CoreError> { unreachable!() }
        fn recovery_clear(&self, _: Vec<u8>) -> Result<(), CoreError> { unreachable!() }
        fn relay_clock(&self) -> Arc<crate::SyncRelayClock> { self.pins.relay_clock() }
        fn allocate_profiles(&self, _: u64, _: Vec<String>, _: Vec<String>) -> Result<Vec<String>, CoreError> { unreachable!() }
        fn remove_legacy_sync(&self, _: Option<String>) -> bool { true }
        fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> {
            self.edit_once_received();
            self.pins.pin_read()
        }
        fn pin_advance(&self, expected: Option<Vec<u8>>, next: Vec<u8>) -> Result<(), CoreError> { self.pins.pin_advance(expected, next) }
        fn clock(&self) -> Option<SyncClockReading> { Some(SyncClockReading { boot: "fixture".into(), monotonic_millis: 0 }) }
        fn request(&self, request: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> {
            use ararat_core::sync::{crypto::Sealed, transport::{Method, Request, Transport}, wire::*};
            let mut relay = self.relay.lock().unwrap();
            let body = if request.url.ends_with("/v1/time") {
                encode(&array([uint(self.seconds), bytes(GENERATION)]))
            } else if request.url.ends_with("/limits") {
                encode(&array([0, 0, 0, 0, 0, 0].map(uint)))
            } else if let Some((_, after)) = request.url.split_once("/bootstrap?after=") {
                let entries = &self.lineage[after.parse::<usize>().unwrap()..];
                encode(&array([uint(relay.epoch.epoch()), bytes(relay.epoch.roster_tip()), array(entries.iter().map(bytes)), Value::Null, self.proof.clone()]))
            } else if request.method == "PUT" {
                let mut link = decode(&request.body, LOG_LIMIT + 512).unwrap().as_array().unwrap().clone();
                link[2] = bytes(digest(link[2].as_bytes().unwrap()));
                let header = Header::parse(&link[0]).unwrap();
                let Coordinate::Log(seq) = header.coordinate else { unreachable!() };
                let chain = digest(&encode(&array(link)));
                let receipt = encode(&array([uint(header.epoch), bytes(header.device), uint(seq), bytes(chain)]));
                relay.append(Sealed { header, chain, raw: request.body });
                receipt
            } else {
                relay.execute(Request {
                    method: Method::Get, url: request.url, headers: Default::default(), body: Vec::new(), response_limit: LOG_LIMIT,
                })?.body
            };
            Ok(SyncHttpResponse { status: 200, retry_after: None, body })
        }
    }

    const EDITED: &str = "tab";

    fn edited_while_receiving(prepare: Change, here: Change, there: Change, next: Change) -> [Option<String>; 2] {
        use ararat_core::sync::{membership::{OperatorAction, OperatorStatement}, wire::*};
        let data = fixture_data().unwrap();
        let (epoch, genesis) = fixture_epoch().unwrap();
        let epoch = Arc::new(epoch);
        let lineage = fixture_lineage(&data).unwrap();
        let (origin, operator, seconds) = ("https://relay.test", [66; 32], 1_796_000_000);
        let root = digest(&lineage[0]);
        let signature = OperatorStatement {
            kind: OperatorAction::Provision, origin: origin.into(), generation: GENERATION, group: GROUP, roster: Some(root),
        }.sign(&operator);
        let proof = array([text(origin), bytes(GENERATION), bytes(GROUP), bytes(root), bytes(signature)]);
        let platform = Arc::new(Cycling {
            pins: Slot::default(),
            relay: Mutex::new(Relay {
                history: Default::default(),
                epoch: epoch.clone(),
                snapshot: fixture_genesis(&data).unwrap(),
                logs: Vec::new(),
            }),
            lineage, proof,
            seconds,
            waiting: Mutex::new(None),
        });
        static COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = |label: &str| std::env::temp_dir().join(format!("ararat-cycle-{label}-{count}-{}.sqlite", std::process::id()));
        let store = WorkspaceStore::open_sync_pins_fixture(path("here").display().to_string(), platform.clone()).unwrap();
        let (peer, mut workspace) = Store::open_pinned(&path("there"), None, Arc::new(Platform(Arc::new(Slot::default())))).unwrap();
        let names = vec![
            Op::Put(Record::ProfileName { directory: "Default".into(), value: ProfileName { name: "Personal".into(), user_renamed: true } }),
            Op::Put(Record::ProfileBinding { directory: "Default".into(), profile_id: ProfileId([4; 16]) }),
        ];
        for op in &names { workspace.apply(op); }
        peer.write_confirmed(names).unwrap();
        peer.enable_sync(&epoch, digest(&public_key(&[46; 32])), &genesis).unwrap();
        let edit = |change: Change| {
            let ops = change(&mut store.workspace.lock().unwrap());
            store.store.write_confirmed(ops).unwrap();
        };
        let cycle = || store.run_sync_cycle("w".into(), crate::SyncCycle {
            origin: origin.into(), group: GROUP.into(), generation: GENERATION.into(), genesis_key: public_key(&DEVICE_SEED).into(),
            operator: public_key(&operator).into(), device_seed: DEVICE_SEED.into(), epoch_secret: CONTENT.into(),
            sealing_secret: None, prior_secret: None, recovery_approval: None, reenrollment_approval: None,
        }, platform.clone()).map(|_| ()).unwrap();
        let send = || while store.store.writer_state().unwrap().is_some() { cycle(); };
        let received = std::cell::Cell::new(0);
        let receive = || {
            let mut current = None;
            for log in platform.relay.lock().unwrap().logs.iter().skip(received.get()) {
                current = Some(peer.receive_sync(epoch.clone(), log.header.name, log.raw.clone(), seconds * 1000).unwrap());
                received.set(received.get() + 1);
            }
            current.unwrap()
        };
        edit(prepare);
        send();
        let mut workspace = receive();
        edit(here);
        send();
        peer.write_confirmed(there(&mut workspace)).unwrap();
        let log = peer.seal_sync(epoch.clone(), zeroize::Zeroizing::new([46; 32]), seconds * 1000).unwrap().unwrap();
        platform.relay.lock().unwrap().append(log);
        let installs = store.sync_installs.load(std::sync::atomic::Ordering::Acquire);
        *platform.waiting.lock().unwrap() = Some((Arc::downgrade(&store), installs, next));
        cycle();
        platform.edit_once_received();
        assert!(platform.waiting.lock().unwrap().is_none());
        store.store.flush().unwrap();
        send();
        let place = |workspace: &Workspace| workspace.items[EDITED].membership.parent.clone();
        let places = [place(&store.workspace.lock().unwrap()), place(&receive())];
        drop((store, peer));
        for label in ["here", "there"] { std::fs::remove_file(path(label)).unwrap(); }
        places
    }

    fn two_spaces_and_a_tab(workspace: &mut Workspace) -> Vec<Op> {
        let mut ops = workspace.create_space("w", "Home", "home").unwrap();
        ops.extend(workspace.create_space("w", "Trip", "trip").unwrap());
        ops.extend(workspace.show_space("w", "home").unwrap());
        let mut draft = workspace.clone();
        let Some(Op::Put(Record::Item(mut tab))) = draft.create_tab("w", "https://shared.test").unwrap().into_iter()
            .find(|op| matches!(op, Op::Put(Record::Item(_)))) else { unreachable!() };
        tab.id = EDITED.into();
        let op = Op::Put(Record::Item(tab));
        workspace.apply(&op);
        ops.push(op);
        ops
    }

    #[test]
    fn a_tab_moved_into_a_folder_whose_space_the_cycle_removed_is_sent() {
        let places = edited_while_receiving(
            two_spaces_and_a_tab,
            |workspace| workspace.create_folder("outer", "Outer", "trip:pinned", 0, &[]).unwrap(),
            |workspace| workspace.delete_space("trip").unwrap(),
            |workspace| workspace.move_item(EDITED, "outer", 0, false).unwrap(),
        );
        assert_eq!(places, [Some("outer".into()), Some("outer".into())]);
    }

    #[test]
    fn a_tab_restored_while_its_folder_is_removed_stays_where_it_was_restored() {
        let places = edited_while_receiving(
            |workspace| {
                let mut ops = two_spaces_and_a_tab(workspace);
                ops.extend(workspace.create_folder("folder", "Folder", "trip:pinned", 0, &[]).unwrap());
                ops.extend(workspace.move_item(EDITED, "folder", 0, false).unwrap());
                ops.extend(workspace.archive_item(EDITED).unwrap());
                ops
            },
            |workspace| workspace.rename_tab(EDITED, "Mine").unwrap(),
            |workspace| workspace.delete_folder("folder").unwrap(),
            |workspace| workspace.restore_item("w", EDITED).unwrap(),
        );
        assert_eq!(places, [Some("trip:today".into()), Some("trip:today".into())]);
    }

    #[test]
    fn a_page_closes_if_either_profile_binding_is_missing() {
        for (before, after) in [(true, false), (false, true), (false, false)] {
            let path = std::env::temp_dir().join(format!("ararat-unbound-{before}-{after}-{}.sqlite", std::process::id()));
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
            std::fs::remove_file(path).unwrap();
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
            let path = std::env::temp_dir().join(format!("ararat-close-{}-{answer}-{}.sqlite", items.len(), std::process::id()));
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
            std::fs::remove_file(path).unwrap();
        }
    }

    const ARC: &str = include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");

    fn relay_sample(store: &WorkspaceStore) -> u64 {
        use ararat_core::sync::clock::{Reading, Sample};
        let relay_millis = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        store.store.sync_record_sample(Sample {
            reading: Reading { boot: "test".into(), monotonic_millis: 0 }, relay_millis,
        }).unwrap();
        relay_millis
    }

    fn arc(store: &WorkspaceStore, sidebar: &str) -> crate::ImportResult {
        store.import_arc_sidebar("w".into(), sidebar.into(), None, None, None, None, None).unwrap()
    }

    #[test]
    fn arc_profile_change_respects_membership_and_preserves_queued_edits() {
        for mode in ["offline", "paused", "unreadable", "publishing", "off"] {
            let path = std::env::temp_dir().join(format!("arc-{mode}-{}.sqlite", std::process::id()));
            let slot = Arc::new(Slot::default());
            let store = if matches!(mode, "publishing" | "off") {
                WorkspaceStore::open(path.display().to_string()).unwrap()
            } else {
                WorkspaceStore::open_sync_pins_fixture(path.display().to_string(), slot.clone()).unwrap()
            };
            arc(&store, ARC);
            arc(&store, &ARC.replace("tab-mail", "new-mail"));
            assert!(store.workspace.lock().unwrap().items.contains_key("new-mail"));
            let db = rusqlite::Connection::open(&path).unwrap();
            match mode {
                "paused" => store.store.pause_sync(&ararat_core::storage::StoreError::new("stopped".into())).unwrap(),
                "unreadable" => slot.1.store(true, std::sync::atomic::Ordering::SeqCst),
                "publishing" => { db.execute("INSERT INTO sync_initial_publish VALUES (1, X'00')", []).unwrap(); }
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
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn arc_second_mac_import_before_and_after_receiving_shared_spaces() {
        let (epoch, genesis) = fixture_epoch().unwrap();
        let epoch = Arc::new(epoch);
        let path = |label: &str| std::env::temp_dir().join(format!("arc-{label}-{}.sqlite", std::process::id()));
        let first = WorkspaceStore::open_sync_pins_fixture(path("first").display().to_string(), Arc::new(Slot::default())).unwrap();
        arc(&first, ARC);
        let now = relay_sample(&first);
        let id = first.workspace.lock().unwrap().logical_profile_id("Profile 1").unwrap();
        let sealed = first.store.seal_sync(epoch.clone(), zeroize::Zeroizing::new(DEVICE_SEED), now).unwrap().unwrap();
        for label in ["before", "after"] {
            let (store, workspace) = Store::open_pinned(&path(label), None, Arc::new(Platform(Arc::new(Slot::default())))).unwrap();
            let second = WorkspaceStore { store, workspace: Mutex::new(workspace.into()), live: Mutex::new(ararat_core::live::Live::new()), private: false, sync_installs: Default::default(), sync_attempts: Default::default(), receive: Default::default(), sync_page_changes: Default::default() };
            let ops = ["Default", "Profile 9"].into_iter().zip([ProfileId([4; 16]), id]).flat_map(|(directory, profile_id)| [
                Op::Put(Record::ProfileName { directory: directory.into(), value: ProfileName { name: directory.into(), user_renamed: true } }),
                Op::Put(Record::ProfileBinding { directory: directory.into(), profile_id }),
            ]).collect::<Vec<_>>();
            second.store.write_confirmed(ops.clone()).unwrap();
            for op in ops { second.workspace.lock().unwrap().apply(&op); }
            second.store.enable_sync(&epoch, digest(&public_key(&[46; 32])), &genesis).unwrap();
            if label == "before" {
                assert_eq!(arc(&second, ARC).snapshot.spaces.len(), 2);
            }
            let received = second.store.receive_sync(epoch.clone(), sealed.header.name, sealed.raw.clone(), now + 1000).unwrap();
            **second.workspace.lock().unwrap() = received.clone();
            if label == "after" {
                assert_eq!(received.spaces.iter().find(|s| s.id == "space-home").unwrap().profile.directory(), "Profile 9");
                arc(&second, ARC);
                assert_eq!(**second.workspace.lock().unwrap(), received);
                let local = ARC.replace("Profile 1", "Profile 9").replace("tab-mail", "accepted");
                arc(&second, &local);
                assert!(second.workspace.lock().unwrap().items.contains_key("accepted"));
            }
            drop(second);
            std::fs::remove_file(path(label)).unwrap();
        }
        drop(first);
        std::fs::remove_file(path("first")).unwrap();
    }

    fn folder_sidebar(count: usize, moved: bool) -> String {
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
        let path = std::env::temp_dir().join(format!("arc-large-{}.sqlite", std::process::id()));
        let store = WorkspaceStore::open_sync_pins_fixture(path.display().to_string(), Arc::new(Slot::default())).unwrap();
        let same = folder_sidebar(3000, false);
        assert!(arc(&store, &same).workspace_refusal.is_none());
        assert!(arc(&store, &same.replace("Docs", "Manual")).workspace_refusal.is_none());
        let moved = folder_sidebar(3000, true).replace("Mail", "Inbox");
        let epoch = Arc::new(fixture_epoch().unwrap().0);
        let now = relay_sample(&store);
        while let Some(log) = store.store.seal_sync(epoch.clone(), zeroize::Zeroizing::new(DEVICE_SEED), now).unwrap() {
            store.store.receive_sync(epoch.clone(), log.header.name, log.raw, now + 1000).unwrap();
        }
        let before = Store::open(&path).unwrap().1;
        let pending = store.store.sync_pending().unwrap();
        assert_eq!(pending.queued + pending.oversized + pending.dependent, 0);
        let both = moved.replace("Profile 1", "Profile 8");
        assert!(arc(&store, &both).workspace_refusal.unwrap().contains("profile of Home,"));
        let result = arc(&store, &moved);
        assert_eq!(result.workspace_refusal.as_deref(), Some("Workspace was not imported. It would move the folder Docs to another profile, and Docs is too large to move while sync is on. If you already imported it on another Mac, you don't need to import it here. Otherwise, move the folder back in Arc and import again."));
        assert!(result.favicon_profiles.is_empty());
        assert_eq!(store.store.sync_pending().unwrap(), pending);
        assert_eq!(Store::open(&path).unwrap().1, before);
        assert_eq!(store.workspace.lock().unwrap().items["folder-docs"].display_title(), "Manual");
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn arc_small_folder_move_reaches_peer() {
        let (epoch, genesis) = fixture_epoch().unwrap();
        let epoch = Arc::new(epoch);
        let path = |label: &str| std::env::temp_dir().join(format!("arc-small-{label}-{}.sqlite", std::process::id()));
        let first = WorkspaceStore::open_sync_pins_fixture(path("a").display().to_string(), Arc::new(Slot::default())).unwrap();
        let (peer, _) = Store::open_pinned(&path("b"), None, Arc::new(Platform(Arc::new(Slot::default())))).unwrap();
        arc(&first, &folder_sidebar(20, false));
        let id = first.workspace.lock().unwrap().logical_profile_id("Profile 1").unwrap();
        peer.write_confirmed(["Default", "Profile 9"].into_iter().zip([ProfileId([4; 16]), id]).flat_map(|(directory, profile_id)| [
            Op::Put(Record::ProfileName { directory: directory.into(), value: ProfileName { name: directory.into(), user_renamed: true } }),
            Op::Put(Record::ProfileBinding { directory: directory.into(), profile_id }),
        ]).collect()).unwrap();
        peer.enable_sync(&epoch, digest(&public_key(&[46; 32])), &genesis).unwrap();
        let now = relay_sample(&first);
        for moved in [false, true] {
            if moved { assert!(arc(&first, &folder_sidebar(20, true)).workspace_refusal.is_none()); }
            let sealed = first.store.seal_sync(epoch.clone(), zeroize::Zeroizing::new(DEVICE_SEED), now).unwrap().unwrap();
            let received = peer.receive_sync(epoch.clone(), sealed.header.name, sealed.raw.clone(), now + 1000).unwrap();
            first.store.receive_sync(epoch.clone(), sealed.header.name, sealed.raw, now + 1000).unwrap();
            assert_eq!(received.children("folder-docs").len(), 20);
            assert_eq!(received.space_of("spec-19").unwrap().id, if moved { "space-home" } else { "space-work" });
        }
        drop((first, peer));
        for label in ["a", "b"] { std::fs::remove_file(path(label)).unwrap(); }
    }

    #[test]
    fn re_enrollment_confirms_removal_before_importing_into_a_restored_copy() {
        for survived in [true, false] {
            restored_import_after_removal(survived);
        }
    }

    fn bootstrap_for_restore(slot: &Slot, removed: bool) -> Vec<u8> {
        use ararat_core::sync::{membership::{OperatorAction, OperatorStatement}, wire::*};
        let (epoch, _) = fixture_epoch().unwrap();
        let mut lineage = fixture_lineage(&fixture_data().unwrap()).unwrap();
        if removed { lineage.push(epoch.roster().self_replacement(&DEVICE_SEED, &[70; 32], ararat_core::sync::roster::Replacement {
            seal: [71; 32], final_head: None, handoff_hash: [72; 32],
        }).unwrap()); }
        let next = Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&DEVICE_SEED), &CONTENT).unwrap();
        let origin = "https://relay.test";
        let operator = [66; 32];
        let genesis = digest(&lineage[0]);
        let signature = OperatorStatement {
            kind: OperatorAction::Provision, origin: origin.into(), generation: GENERATION, group: GROUP, roster: Some(genesis),
        }.sign(&operator);
        let proof = array([text(origin), bytes(GENERATION), bytes(GROUP), bytes(genesis), bytes(signature)]);
        slot.5.fetch_add(301_000, std::sync::atomic::Ordering::SeqCst);
        *slot.2.lock().unwrap() = vec![
            encode(&array([uint(next.epoch()), bytes(next.roster_tip()), array(lineage.iter().map(bytes)), Value::Null, proof])),
            encode(&array([uint(1_796_000_000), bytes(GENERATION)])),
        ].into_iter().map(|body| SyncHttpResponse { status: 200, retry_after: None, body }).collect();
        serde_json::to_vec(&serde_json::json!({
            "origin": origin, "generation": GENERATION, "group": GROUP, "genesis": public_key(&DEVICE_SEED),
            "operator": public_key(&operator), "signing": DEVICE_SEED, "sealing": CONTENT,
            "content": CONTENT, "recovery": CONTENT, "epoch": epoch.epoch(),
        })).unwrap()
    }

    #[test]
    fn restore_before_setup_reviews_the_current_key_without_reactivating_it() {
        let dir = std::env::temp_dir().join(format!("before-setup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let slot = Arc::new(Slot::default());
        drop(WorkspaceStore::open_sync_pins_fixture(dir.join("live.sqlite").display().to_string(), slot.clone()).unwrap());
        let pins = slot.pin_read().unwrap();
        let path = dir.join("local.sqlite").display().to_string();
        let local = WorkspaceStore::open_pinned_browser(path.clone(), false, slot.clone()).unwrap();
        let old = local.sync_restored_writer().unwrap().unwrap().device;
        let credentials = bootstrap_for_restore(&slot, false);
        assert!(local.sync_reset_proof(credentials, None, slot.clone()).unwrap().is_none());
        let credentials = bootstrap_for_restore(&slot, true);
        assert!(local.sync_reset_proof(credentials.clone(), None, slot.clone()).unwrap().is_none());
        let credentials = bootstrap_for_restore(&slot, false);
        *slot.2.lock().unwrap()[0].body.last_mut().unwrap() ^= 1;
        assert!(local.sync_reset_proof(credentials.clone(), None, slot.clone()).is_err());
        slot.2.lock().unwrap().push(SyncHttpResponse { status: 503, retry_after: None, body: vec![] });
        assert!(local.sync_reset_proof(credentials, None, slot.clone()).is_err());
        let credentials = bootstrap_for_restore(&slot, false);
        let review = crate::sync_actions::prepare_sync_replacement(local.clone(), credentials, slot.clone()).unwrap();
        assert_eq!(review.old_device, old);
        assert_ne!(review.new_device, old);
        drop(local);
        let local = WorkspaceStore::open_pinned_browser(path, false, slot.clone()).unwrap();
        assert!(!local.sync_active());
        assert_eq!(local.sync_restored_writer().unwrap().unwrap().device, old);
        assert_eq!(slot.pin_read().unwrap(), pins);
        drop(local);
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn restored_import_after_removal(survived: bool) {
        let dir = std::env::temp_dir().join(format!("arc-restore-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("copy.sqlite");
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_sync_pins_fixture(dir.join("live.sqlite").display().to_string(), slot.clone()).unwrap();
        arc(&store, ARC);
        store.store.sync_backup(copy.clone()).unwrap();
        store.rename_space("w".into(), "space-work".into(), "Later".into()).unwrap();
        drop(store);
        if !survived { *slot.0.lock().unwrap() = None; }
        let restored = WorkspaceStore::open_pinned_browser(copy.display().to_string(), false, slot.clone()).unwrap();
        assert_eq!(restored.sync_restored_writer().unwrap().unwrap().pins_survived, survived);
        let pins = slot.0.lock().unwrap().clone();
        let changed = ARC.replace("Profile 1", "Profile 8");
        assert!(arc(&restored, &changed).workspace_refusal.is_some());

        let credentials = bootstrap_for_restore(&slot, true);
        let result = crate::sync_actions::prepare_sync_replacement(restored.clone(), credentials, slot.clone());
        assert!(matches!(result, Err(CoreError::Store { message }) if message == "Signed roster no longer admits this device"));
        assert!(arc(&restored, &changed).workspace_refusal.is_none());
        assert!(restored.is_regular_profile_registered("Profile 8".into()));
        assert_eq!(restored.sync_writer_state().unwrap(), Some(SyncWriterState::Fenced));
        assert_eq!(*slot.0.lock().unwrap(), pins);
        drop(restored);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn arc_only_verified_removal_lifts_the_profile_restriction() {
        let (epoch, _) = fixture_epoch().unwrap();
        let mut lineage = fixture_lineage(&fixture_data().unwrap()).unwrap();
        lineage.push(epoch.roster().self_replacement(&DEVICE_SEED, &[70; 32], ararat_core::sync::roster::Replacement {
            seal: [71; 32], final_head: None, handoff_hash: [72; 32],
        }).unwrap());
        let next = Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&DEVICE_SEED), &CONTENT).unwrap();
        for restored in [true, false] {
            let path = std::env::temp_dir().join(format!("arc-remove-{restored}-{}.sqlite", std::process::id()));
            let store = WorkspaceStore::open_sync_pins_fixture(path.display().to_string(), Arc::new(Slot::default())).unwrap();
            arc(&store, ARC);
            let changed = ARC.replace("Profile 1", "Profile 8");
            if restored {
                store.store.fence_restored_sync().unwrap();
                assert!(arc(&store, &changed).workspace_refusal.is_some());
            }
            assert!(store.store.fence_removed_sync(next.roster(), next.roster_tip(), next.epoch()).unwrap());
            assert!(arc(&store, &changed).workspace_refusal.is_none(), "restored={restored}");
            assert!(store.is_regular_profile_registered("Profile 8".into()));
            drop(store);
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn arc_large_split_and_folder_are_named_once_each() {
        let path = std::env::temp_dir().join(format!("arc-split-{}.sqlite", std::process::id()));
        let store = WorkspaceStore::open_sync_pins_fixture(path.display().to_string(), Arc::new(Slot::default())).unwrap();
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn only_an_empty_unpaired_workspace_can_seed_a_space() {
        let path = std::env::temp_dir().join(format!("ararat-empty-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    fn review_store(name: &str) -> (Arc<WorkspaceStore>, std::path::PathBuf) {
        let path = std::env::temp_dir().join(format!("ararat-review-{name}-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let store = WorkspaceStore::open_sync_pins_fixture(path.to_string_lossy().into(), Arc::new(Slot::default())).unwrap();
        review_sample(&store, 60_000_000);
        store.create_space("w".into(), "One".into(), "one".into()).unwrap();
        (store, path)
    }

    fn queued_clear(name: &str, count: usize) -> (Arc<WorkspaceStore>, std::path::PathBuf, Arc<Slot>) {
        let path = std::env::temp_dir().join(format!("ararat-clear-{name}-{}.sqlite", std::process::id()));
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_sync_pins_fixture(path.to_string_lossy().into(), slot.clone()).unwrap();
        review_sample(&store, 60_000_000);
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
            let (store,path,_) = queued_clear(if delete { "delete-pane" } else { "restore-pane" },70);
            let a = store.create_tab("w".into(), "https://a.test".into()).unwrap().selected_id.unwrap();
            let b = store.create_tab("w".into(), "https://b.test".into()).unwrap().selected_id.unwrap();
            let split = store.make_split("w".into(), a.clone(), b.clone(), crate::SplitSide::Left).unwrap().split;
            store.archive_item("w".into(), split.clone()).unwrap();
            let listed = store.sync_clear_archive_preview("w".into()).unwrap();
            let first = listed.into_iter().filter(|i| i.id != b).collect();
            let shown = store.confirm_sync_clear_archive("w".into(), first).unwrap();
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
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn only_waiting_members_disappear_from_folders_and_splits() {
        let path = std::env::temp_dir().join(format!("ararat-partial-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_restored_waiting_tab_can_be_selected_and_archived_again() {
        let (store, path, _) = queued_clear("restore", 70);
        let listed = store.sync_clear_archive_preview("w".into()).unwrap();
        let id = listed.last().unwrap().id.clone();
        store.confirm_sync_clear_archive("w".into(), listed).unwrap();
        let restored = store.restore_item("w".into(), id.clone(), None).unwrap();
        assert_eq!(restored.selected_id.as_ref(), Some(&id));
        let shown = store.archive_item("w".into(), id.clone()).unwrap();
        assert_eq!(shown.archive.len(), 1);
        assert_eq!(shown.archive[0].id, id);
        let again = store.sync_clear_archive_preview("w".into()).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].id, id);
        assert!(store.confirm_sync_clear_archive("w".into(), again).unwrap().archive.is_empty());
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn waiting_archive_retries_after_an_unreadable_pin() {
        let (store, path, slot) = queued_clear("retry", 70);
        let listed = store.sync_clear_archive_preview("w".into()).unwrap();
        store.confirm_sync_clear_archive("w".into(), listed).unwrap();
        drop(store);
        slot.1.store(true, std::sync::atomic::Ordering::SeqCst);
        let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot.clone()).unwrap();
        assert_eq!(store.snapshot("w".into()).archive.len(), 6);
        slot.1.store(false, std::sync::atomic::Ordering::SeqCst);
        store.store.flush().unwrap();
        assert!(store.snapshot("w".into()).archive.is_empty());
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn confirmed_archive_is_hidden_across_restart_and_returns_on_fence() {
        let (store, path, slot) = queued_clear("restart", 70);
        let listed = store.sync_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 70);
        let after = store.confirm_sync_clear_archive("w".into(), listed).unwrap();
        assert!(after.archive.is_empty() && !after.has_archived_items);
        assert!(store.sync_clear_archive_preview("w".into()).unwrap().is_empty());
        let edited = store.create_tab("w".into(), "https://example.test/new".into()).unwrap();
        assert!(edited.archive.is_empty());
        drop(store);
        let store = WorkspaceStore::open_pinned_browser(path.display().to_string(), false, slot).unwrap();
        assert!(store.snapshot("w".into()).archive.is_empty());
        store.store.fence_restored_sync().unwrap();
        assert_eq!(store.snapshot("w".into()).archive.len(), 6);
        assert_eq!(store.sync_clear_archive_preview("w".into()).unwrap().len(), 6);
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore]
    fn snapshot_with_three_thousand_waiting() {
        let (store, path, _) = queued_clear("cost", 4064);
        let listed = store.sync_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 3064);
        store.confirm_sync_clear_archive("w".into(), listed).unwrap();
        let current = store.workspace.lock().unwrap().clone();
        assert_eq!(current.items.values().filter(|item| matches!(item.kind, ararat_core::model::ItemKind::Tab { .. })).count(), 4000);
        assert_eq!(current.archive().len(), 3000);
        for _ in 0..12 {
            let start = std::time::Instant::now();
            let snap = store.snapshot("w".into());
            eprintln!("clear snapshot rows={} us={}", snap.archive.len(), start.elapsed().as_micros());
        }
        drop(store);
        std::fs::remove_file(path).unwrap();
    }

    fn review_sample(store: &WorkspaceStore, relay_millis: u64) {
        use ararat_core::sync::clock::{Reading, Sample};
        store.store.sync_record_sample(Sample { reading: Reading { boot: "test".into(), monotonic_millis: 0 }, relay_millis }).unwrap();
    }

    fn review_tab(store: &WorkspaceStore) -> (String, String) {
        let id = store.create_tab("w".into(), "https://example.test/".into()).unwrap().selected_id.unwrap();
        let page = store.live_open("w".into(), id.clone(), "https://example.test/".into()).unwrap().id;
        (id, page)
    }

    #[test]
    fn deleting_one_expired_row_purges_only_that_tab_and_closes_its_page() {
        let (store, path) = review_store("expired-row");
        let (idle, page) = review_tab(&store);
        let (other, _) = review_tab(&store);
        review_tab(&store);
        review_sample(&store, 60_000_000 + 12 * 3_600_000 + 60_000);
        let after = store.delete_archive_item("w".into(), idle.clone()).unwrap();
        assert_eq!(after.archive.len(), 1);
        assert_eq!(after.archive[0].id, other);
        assert!(!store.workspace.lock().unwrap().is_archived(&other));
        assert_eq!(store.take_sync_page_changes().closed, [page]);
        let purges = store.pending_history_purges().unwrap();
        assert_eq!(purges.len(), 1);
        assert_eq!(purges[0].item, idle);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn review_clear_archive_between_expiry_and_the_tick() {
        let (store, path) = review_store("clear");
        let (idle, page) = review_tab(&store);
        let (_selected, _) = review_tab(&store);
        review_sample(&store, 60_000_000 + 12 * 3_600_000 + 60_000);
        assert!(store.snapshot("w".into()).archive.iter().any(|entry| entry.id == idle));
        let items = store.sync_clear_archive_preview("w".into()).unwrap();
        assert!(items.iter().any(|item| item.id == idle));
        store.confirm_sync_clear_archive("w".into(), items).unwrap();
        assert!(!store.workspace.lock().unwrap().items.contains_key(&idle));
        assert_eq!(store.take_sync_page_changes().closed, [page]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn review_clear_archive_of_a_row_opened_while_the_sheet_waits() {
        let (store, path) = review_store("sheet");
        let (idle, old) = review_tab(&store);
        review_tab(&store);
        review_sample(&store, 60_000_000 + 12 * 3_600_000 + 60_000);
        store.live_auto_archive("w".into(), 0).unwrap();
        assert_eq!(store.take_sync_page_changes().closed, [old]);
        let items = store.sync_clear_archive_preview("w".into()).unwrap();
        store.show_space("second".into(), "one".into()).unwrap();
        store.restore_item("second".into(), idle.clone(), None).unwrap();
        store.select_item("second".into(), idle.clone()).unwrap();
        let page = store.live_open("second".into(), idle.clone(), "https://example.test/".into()).unwrap().id;
        store.confirm_sync_clear_archive("w".into(), items).unwrap();
        assert!(store.workspace.lock().unwrap().items.contains_key(&idle));
        assert!(store.take_sync_page_changes().closed.is_empty());
        assert_eq!(store.live_tab(idle).unwrap(), page);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn review_orphan_of_a_deleted_space() {
        let (store, path) = review_store("orphan");
        let (tab, page) = review_tab(&store);
        let mut local = store.workspace.lock().unwrap();
        let mut received = local.clone();
        received.spaces.clear();
        received.items.retain(|id, _| *id == tab);
        for window in received.windows.values_mut() { window.selected = None; }
        store.install_received(&mut local, received);
        drop(local);
        assert_eq!(store.take_sync_page_changes().closed, [page]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn clear_skips_renewed_tabs_and_new_arrivals() {
        let (store, path) = review_store("renewed");
        let (renewed, page) = review_tab(&store);
        let (expired, expired_page) = review_tab(&store);
        review_tab(&store);
        let now = 60_000_000 + 12 * 3_600_000 + 60_000;
        review_sample(&store, now);
        let items = store.sync_clear_archive_preview("w".into()).unwrap();
        assert_eq!(items.len(), 2);
        store.store.write_confirmed(vec![Op::Put(Record::LastSelected { item: renewed.clone(), at: now })]).unwrap();
        let (added, _) = review_tab(&store);
        store.archive_item("w".into(), added.clone()).unwrap();
        let after = store.confirm_sync_clear_archive("w".into(), items).unwrap();
        assert!(after.archive.iter().any(|row| row.id == added));
        assert!(!store.workspace.lock().unwrap().items.contains_key(&expired));
        assert_eq!(store.live_tab(renewed), Some(page));
        assert_eq!(store.take_sync_page_changes().closed, [expired_page]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn clear_without_sync_keeps_a_restored_folder_tab_and_a_detached_split_pane() {
        let path = std::env::temp_dir().join(format!("ararat-list-{}.sqlite", std::process::id()));
        let store = WorkspaceStore::open(path.display().to_string()).unwrap();
        store.import_arc_sidebar("w".into(), include_str!("../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(), None, None, None, None, None).unwrap();
        for id in ["tab-spec", "split-1"] {
            store.archive_item("w".into(), id.into()).unwrap();
        }
        let items = store.sync_clear_archive_preview("w".into()).unwrap();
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
        let after = store.confirm_sync_clear_archive("w".into(), items).unwrap();
        assert_eq!(after.archive.len(), 1);
        assert_eq!(after.archive[0].title, "Later");
        assert_eq!(store.live_tab("tab-spec".into()), Some(page));
        assert!(store.take_sync_page_changes().closed.is_empty());
        let local = store.workspace.lock().unwrap();
        assert!(local.items.contains_key("tab-a") && !local.is_archived("tab-a"));
        assert!(!local.items.contains_key("tab-b") && !local.items.contains_key("split-1"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn restoring_an_expired_tab_renews_even_at_the_cached_millisecond() {
        let (store, path) = review_store("same-time");
        let (id, _) = review_tab(&store);
        review_tab(&store);
        review_sample(&store, 60_000_000 + 12 * 3_600_000 + 60_000);
        let listed = store.sync_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 1);
        let mut local = store.workspace.lock().unwrap();
        let cached = local.last_selected[&id];
        store.store.write_confirmed(local.renew_expired(&id, cached)).unwrap();
        drop(local);
        let after = store.confirm_sync_clear_archive("w".into(), listed).unwrap();
        assert!(after.archive.is_empty());
        assert!(store.workspace.lock().unwrap().items.contains_key(&id));
        std::fs::remove_file(path).unwrap();
    }

    fn generation(slot: &Slot) -> u64 {
        let raw = slot.0.lock().unwrap().clone().unwrap();
        serde_json::from_slice::<serde_json::Value>(&raw).unwrap()["generation"].as_u64().unwrap()
    }

    #[test]
    fn the_fixture_writes_through_independent_pins_and_reports_a_fenced_mismatch() {
        let dir = std::env::temp_dir().join(format!("ararat-syncpins-ffi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("db.sqlite").to_str().unwrap().to_owned();
        let slot = Arc::new(Slot::default());
        let store = WorkspaceStore::open_sync_pins_fixture(path.clone(), slot.clone()).unwrap();
        assert_eq!(generation(&slot), 1);
        let pins = slot.0.lock().unwrap().take();
        assert_eq!(store.initial_space_profile(), None);
        slot.1.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(store.initial_space_profile(), None);
        slot.1.store(false, std::sync::atomic::Ordering::Relaxed);
        *slot.0.lock().unwrap() = pins;
        assert_eq!(store.sync_writer_state().unwrap(), None);
        store.create_space_in_profile("w".into(), "One".into(), "one".into(), "Default".into()).unwrap();
        assert_eq!(generation(&slot), 2);
        assert_eq!(store.sync_writer_state().unwrap(), Some(SyncWriterState::Unsealed));
        drop(store);
        *slot.0.lock().unwrap() = None;
        let reopened = WorkspaceStore::open_pinned_browser(path, false, slot.clone()).unwrap();
        assert_eq!(reopened.sync_writer_state().unwrap(), Some(SyncWriterState::Fenced));
        reopened.create_space_in_profile("w".into(), "Two".into(), "two".into(), "Default".into()).unwrap();
        assert!(slot.0.lock().unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_rule_without_a_space_opens_in_its_own_profile() {
        use crate::{Destination, MatchStyle, Profile, Rule, SpaceTarget, UrlCondition};
        let path = std::env::temp_dir().join(format!("ararat-route-empty-{}.sqlite", std::process::id()));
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
        std::fs::remove_file(path).unwrap();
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
    assert!(matches!(CoreError::interrupted_reset(StoreError::network()), CoreError::Sync { kind: SyncFailureKind::InterruptedReset, .. }));
}
