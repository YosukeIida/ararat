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
        Ok(Arc::new(Self { store, workspace: Mutex::new(workspace), live: Mutex::new(ararat_core::live::Live::new()), private: false, sync_installs: Default::default() }))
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
