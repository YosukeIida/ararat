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

fn fixture_epoch() -> Result<(Epoch, snapshot::Verified), CoreError> {
    let data: serde_json::Value = serde_json::from_str(FIXTURE)
        .map_err(|error| CoreError::Store { message: error.to_string() })?;
    let hex = |value: &serde_json::Value| -> Result<Vec<u8>, CoreError> {
        let text = value.as_str().filter(|text| text.len() % 2 == 0)
            .ok_or_else(|| CoreError::Store { message: "Invalid sync fixture".into() })?;
        (0..text.len()).step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16)
                .map_err(|_| CoreError::Store { message: "Invalid sync fixture".into() }))
            .collect()
    };
    let lineage = data["roster"].as_array()
        .ok_or_else(|| CoreError::Store { message: "Invalid sync fixture".into() })?
        .iter().map(hex).collect::<Result<Vec<_>, _>>()?;
    let epoch = Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&DEVICE_SEED), &CONTENT)?;
    let genesis = Snapshot { manifest: hex(&data["genesis_manifest"])?, chunks: vec![hex(&data["genesis_chunk"])?] };
    let verified = snapshot::verify(&epoch, &genesis, 0)?;
    Ok((epoch, verified))
}

#[uniffi::export]
impl WorkspaceStore {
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
        Ok(Arc::new(Self { store, workspace: Mutex::new(workspace), live: Mutex::new(ararat_core::live::Live::new()), private: false, sync_installs: Default::default(), sync_attempts: Default::default(), sync_closed_pages: Default::default() }))
    }

    pub fn sync_writer_state(&self) -> Result<Option<SyncWriterState>, CoreError> {
        Ok(self.store.writer_state()?.map(Into::into))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SyncClockReading, SyncHttpRequest, SyncHttpResponse};

    #[derive(Default)]
    struct Slot(Mutex<Option<Vec<u8>>>);

    impl SyncPlatform for Slot {
        fn allocate_profiles(&self, _: u64, _: Vec<String>, _: Vec<String>) -> Result<Vec<String>, CoreError> { unreachable!() }
        fn pin_read(&self) -> Result<Option<Vec<u8>>, CoreError> { Ok(self.0.lock().unwrap().clone()) }
        fn pin_advance(&self, expected: Option<Vec<u8>>, next: Vec<u8>) -> Result<(), CoreError> {
            let mut slot = self.0.lock().unwrap();
            if *slot != expected { return Err(CoreError::Store { message: "changed".into() }); }
            *slot = Some(next);
            Ok(())
        }
        fn clock(&self) -> Option<SyncClockReading> { None }
        fn request(&self, _: SyncHttpRequest) -> Result<SyncHttpResponse, CoreError> { unreachable!() }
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
        assert_eq!(store.take_sync_closed_pages(), [mail.live_id]);
        assert!(store.take_sync_closed_pages().is_empty());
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
            assert_eq!(store.take_sync_closed_pages(), [page.id]);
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
            let mut discard = store.take_sync_closed_pages();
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
}
