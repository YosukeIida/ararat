#![allow(dead_code)]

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
        crypto::{Epoch, Sealed, digest, public_key},
        merge::State,
        pins::PinStorage,
        snapshot::{self, Snapshot, Verified},
        wire::*,
    },
};
pub const GROUP: Group = [42; 16];
pub const GENERATION: Group = [43; 16];
pub const CONTENT: [u8; 32] = [44; 32];
pub const A: [u8; 32] = [45; 32];
pub const B: [u8; 32] = [46; 32];
pub const PROFILE: ProfileId = ProfileId([4; 16]);

#[derive(Default)]
pub struct MemoryPins {
    pub reads: std::sync::atomic::AtomicUsize,
    pub writes: std::sync::atomic::AtomicUsize,
    pub slot: Mutex<Option<Vec<u8>>>,
    pub fail_after_write: std::sync::atomic::AtomicBool,
    pub reading: Mutex<Option<Reading>>,
}

impl PinStorage for MemoryPins {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(self.slot.lock().unwrap().clone())
    }

    fn compare_and_set(&self, expected: Option<&[u8]>, next: &[u8]) -> Result<(), StoreError> {
        self.writes.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mut slot = self.slot.lock().unwrap();
        if slot.as_deref() != expected {
            return Err(StoreError("Independent sync pins changed".into()));
        }
        *slot = Some(next.to_vec());
        if self
            .fail_after_write
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(StoreError(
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
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("sync-{name}-{}.sqlite", hex(&suffix)))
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
    state: &State,
    epoch: &Epoch,
    seed: &[u8; 32],
    operations: Vec<Operation>,
    millis: u64,
) -> Sealed {
    let device = device(seed);
    let previous = state.head(&device);
    let log = Log {
        base: epoch.base(),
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
                checkpoint: Some(epoch.base()),
                guard: None,
                revision: epoch.revision(),
                name: [0; 32],
            },
            &encode(&log.value()),
            seed,
        )
        .unwrap()
}

pub fn apply(state: &mut State, epoch: &Epoch, sealed: &Sealed, now: u64) {
    state
        .admit(
            epoch,
            epoch.open(&sealed.raw, &sealed.header.name).unwrap(),
            now,
        )
        .unwrap();
}
