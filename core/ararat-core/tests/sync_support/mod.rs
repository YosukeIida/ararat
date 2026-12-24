#![allow(dead_code)]

pub mod opaque_peer;
#[path = "../fixtures/temp_db.rs"]
mod temp_db;

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use ararat_core::{
    model::{Op, ProfileId, ProfileName, Record, Workspace},
    storage::{Store, StoreError},
    sync::{
        clock::{Reading, Sample},
        crypto::{Epoch, Sealed, derive, digest, public_key},
        merge::LogState,
        pins::PinStorage,
        snapshot::{self, Snapshot, Verified},
        wire::*,
    },
};
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};

pub mod bulk;

pub const GROUP: Group = [42; 16];
pub const GENERATION: Group = [43; 16];
pub const CONTENT: [u8; 32] = [44; 32];
pub const A: [u8; 32] = [45; 32];
pub const B: [u8; 32] = [46; 32];
pub const OLD_PAIR: &str = "ararat-sync/v1/pair-2";
pub const OLD_CAPSULE: &str = "ararat-sync/v1/capsule-2";
pub const PAIR: &str = "ararat-sync/v1/pair-3";
pub const CAPSULE: &str = "ararat-sync/v1/capsule-3";
pub const PROFILE: ProfileId = ProfileId([4; 16]);

#[derive(Default)]
pub struct MemoryPins {
    pub interrupt_cleanup: std::sync::atomic::AtomicBool,
    pub reads: std::sync::atomic::AtomicUsize,
    pub writes: std::sync::atomic::AtomicUsize,
    pub slot: Mutex<Option<Vec<u8>>>,
    pub legacy: Mutex<Option<Vec<u8>>>,
    pub fail_after_write: std::sync::atomic::AtomicBool,
    pub reading: Mutex<Option<Reading>>,
}

impl PinStorage for MemoryPins {
    fn remove_legacy_sync(&self, _backup: Option<String>) -> bool {
        self.legacy.lock().unwrap().take();
        !self.interrupt_cleanup.swap(false, std::sync::atomic::Ordering::SeqCst)
    }
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.slot.lock().unwrap().clone())
    }

    fn compare_and_set(&self, expected: Option<&[u8]>, next: &[u8]) -> Result<(), StoreError> {
        self.writes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut slot = self.slot.lock().unwrap();
        if slot.as_deref() != expected {
            return Err(StoreError::new("Independent sync pins changed".into()));
        }
        *slot = Some(next.to_vec());
        if self
            .fail_after_write
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(StoreError::new(
                "Interrupted after updating independent pins".into(),
            ));
        }
        Ok(())
    }

    fn clock(&self) -> Option<Reading> {
        self.reading.lock().unwrap().clone()
    }
}

pub fn pins(path: &Path) -> Arc<MemoryPins> {
    static PINS: OnceLock<Mutex<BTreeMap<PathBuf, Arc<MemoryPins>>>> = OnceLock::new();
    PINS.get_or_init(Mutex::default)
        .lock()
        .unwrap()
        .entry(path.into())
        .or_default()
        .clone()
}

pub fn reopen(path: &Path) -> (Store, Workspace) {
    Store::open_pinned(path, None, pins(path)).unwrap()
}

pub fn device(seed: &[u8; 32]) -> Device {
    digest(&public_key(seed))
}

pub fn capsule_aad(label: &str, locator: Digest, group: Group) -> Vec<u8> {
    encode(&array([text(label), bytes(locator), bytes(group), uint(1)]))
}

pub fn recovery_key(recovery: &[u8; 32], purpose: &str) -> zeroize::Zeroizing<[u8; 32]> {
    derive(recovery, b"ararat-sync/v1/recovery", array([text(purpose)]))
}

pub fn capsule(
    label: &str,
    recovery: &[u8; 32],
    content: &[u8; 32],
    group: Group,
    genesis: Device,
) -> Vec<u8> {
    let nonce = [48; 24];
    let content = encode(&array([bytes(content), bytes(genesis)]));
    let mut padded = vec![0; 1024];
    padded[..4].copy_from_slice(&(content.len() as u32).to_be_bytes());
    padded[4..4 + content.len()].copy_from_slice(&content);
    let aad = capsule_aad(label, *recovery_key(recovery, "locator"), group);
    let sealed = XChaCha20Poly1305::new((&*recovery_key(recovery, "seal")).into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &padded,
                aad: &aad,
            },
        )
        .unwrap();
    encode(&array([bytes(nonce), bytes(sealed)]))
}

pub fn fixture() -> (Arc<Epoch>, Verified, Snapshot, Vec<Vec<u8>>) {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/sync-v1/genesis-and-log.json")).unwrap();
    let from_hex = |raw: &serde_json::Value| {
        raw.as_str()
            .unwrap()
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    };
    let lineage: Vec<_> = data["roster"]
        .as_array()
        .unwrap()
        .iter()
        .map(from_hex)
        .collect();
    let snapshot = Snapshot {
        manifest: from_hex(&data["genesis_manifest"]),
        chunks: vec![from_hex(&data["genesis_chunk"])],
    };
    let epoch = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    let verified = snapshot::verify(&epoch, &snapshot, 0).unwrap();
    (epoch, verified, snapshot, lineage)
}

pub fn temporary(name: &str) -> PathBuf {
    let mut suffix = [0; 8];
    getrandom::fill(&mut suffix).unwrap();
    temp_db::fresh_db(&format!("sync-{name}-{}", hex(&suffix)))
}

pub fn store(
    path: &Path,
    seed: &[u8; 32],
    epoch: &Epoch,
    genesis: &Verified,
    directory: &str,
) -> (Store, Workspace) {
    let (store, mut workspace) = reopen(path);
    let ops = vec![
        Op::Put(Record::ProfileName {
            directory: directory.into(),
            value: ProfileName {
                name: "Personal".into(),
                user_renamed: true,
            },
        }),
        Op::Put(Record::ProfileBinding {
            directory: directory.into(),
            profile_id: PROFILE,
        }),
    ];
    store.write_confirmed(ops.clone()).unwrap();
    for op in &ops {
        workspace.apply(op);
    }
    store.enable_sync(epoch, device(seed), genesis).unwrap();
    let reading = Reading {
        boot: "fixture".into(),
        monotonic_millis: 0,
    };
    *pins(path).reading.lock().unwrap() = Some(reading.clone());
    store
        .sync_record_sample(Sample {
            reading,
            relay_millis: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as u64,
        })
        .unwrap();
    (store, workspace)
}

pub fn seal(
    state: &LogState,
    epoch: &Epoch,
    seed: &[u8; 32],
    operations: Vec<Operation>,
    millis: u64,
) -> Sealed {
    let rows = state.winners();
    let operations = operations
        .into_iter()
        .flat_map(|op| {
            let current = rows.get(&op.key).and_then(|e| e.operation.body.as_deref());
            ararat_core::sync::records::expand(&op, current).unwrap()
        })
        .collect();
    seal_fields(state, epoch, seed, operations, millis)
}

pub fn seal_fields(
    state: &LogState,
    epoch: &Epoch,
    seed: &[u8; 32],
    operations: Vec<Operation>,
    millis: u64,
) -> Sealed {
    seal_fields_at(state, epoch, seed, operations, millis, epoch.base())
}

pub fn seal_fields_at(
    state: &LogState,
    epoch: &Epoch,
    seed: &[u8; 32],
    operations: Vec<Operation>,
    millis: u64,
    base: Digest,
) -> Sealed {
    let device = device(seed);
    let previous = state.head(&device);
    let log = Log {
        base,
        dependencies: state.heads(),
        clock: Clock {
            millis,
            counter: 0,
            device,
        },
        operations,
    };
    epoch
        .seal(
            Header {
                group: epoch.group(),
                epoch: epoch.epoch(),
                device,
                coordinate: Coordinate::Log(previous.map_or(1, |head| head.dot.seq + 1)),
                previous: previous.map(|head| head.digest),
                checkpoint: Some(base),
                guard: None,
                revision: epoch.revision(),
                name: [0; 32],
            },
            &encode(&log.value()),
            seed,
        )
        .unwrap()
}

pub fn apply(state: &mut LogState, epoch: &Epoch, sealed: &Sealed, now: u64) {
    state
        .admit(
            epoch,
            epoch.open(&sealed.raw, &sealed.header.name).unwrap(),
            now,
        )
        .unwrap();
}

pub const NOTE: &[u8] = br#"{ "note" : "later", "order": 1.00 }"#;

pub fn note(id: &str) -> Operation {
    Operation {
        key: Key::v1("ext_item_note", id),
        verb: Verb::Put,
        body: Some(NOTE.to_vec()),
    }
}

pub fn assert_snapshot_archive(db: &Store, ws: &Workspace) {
    let expected = db.sync_archive_view(ws.clone()).unwrap();
    for _ in 0..2 {
        let mut actual = db.snapshot_archive_view(ws.clone()).unwrap();
        let mut reference = expected.clone();
        let purges = |view: &mut Workspace| {
            let mut values: Vec<_> = view.history_purges.drain().map(|(_, value)| value).collect();
            values.sort_by_key(|(_, item, at)| (item.clone(), *at));
            values
        };
        assert_eq!(purges(&mut actual), purges(&mut reference));
        assert_eq!(actual, reference);
    }
}
