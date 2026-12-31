#![allow(dead_code)]

use super::*;
use ararat_core::{
    storage::StoreError,
    sync::{
        catchup::continuity::{Directory, HeadCut, Map, Source, verify},
        pins::{PinStorage, StatePin},
        replica::*,
        snapshot::state::*,
        transport::{
            Client as SyncClient, Request, Response, Transport,
        },
        wire::*,
    },
};
use rusqlite::Connection;
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
};
use zeroize::Zeroizing;

#[path = "http_origin.rs"]
mod origin;

pub const NOW: u64 = 1796000000;

pub fn initial() -> Vec<u8> {
    encode(
        &Manifest {
            scope: array([
                uint(2),
                bytes(GENERATION),
                bytes(GROUP),
                uint(1),
                uint(1),
                bytes([9; 32]),
            ]),
            revision: 1,
            positions: array([]),
            root: state_root(Tree::default().root(), [8; 32], &[]),
            transition: [7; 32],
            parent: None,
            signer: device(&A),
        }
        .sign(&A)
        .unwrap(),
    )
}

pub fn start(db: &Connection, pins: &MemoryPins, key: Digest) {
    install_floor(db, pins, key, 0);
}

pub fn install_floor(db: &Connection, pins: &MemoryPins, key: Digest, floor: u64) {
    install_members(db, pins, key, floor, &[A, B]);
}

pub fn install_members(db: &Connection, pins: &MemoryPins, key: Digest, floor: u64, members: &[Digest]) {
    let directory = Directory {
        base: [8; 32],
        entries: vec![],
    };
    let pin = StatePin::from_trusted(
        &initial(),
        members.iter().enumerate().map(|(i, k)| (public_key(k), [i as u8 + 1; 16])).collect(),
        &directory,
        device(&key),
    )
    .unwrap();
    let pin = verify(
        &pin,
        &directory,
        Source::Pinned(Map {
            items: Default::default(),
            bitmap: vec![],
        }),
        &[],
        HeadCut {
            revision: 1,
            hash: pin.hash(),
            floor,
        },
    )
    .unwrap()
    .pin;
    Replica::install(
        db,
        pins,
        pin,
        directory,
        Map {
            items: Default::default(),
            bitmap: vec![],
        },
        ararat_core::sync::merge::State::default(),
    )
    .unwrap();
}

pub fn tuple<const N: usize>(value: &Value) -> &[Value; N] {
    value.as_array().unwrap().as_slice().try_into().unwrap()
}

pub fn retry(status: u16, delay: Value) -> Response {
    Response {
        status,
        body: encode(&array([uint(status.into()), delay])),
    }
}

pub fn commit_fields(value: &Value) -> &[Value; 6] {
    tuple(&tuple::<2>(&tuple::<2>(&tuple::<2>(value)[0])[0])[0])
}

pub fn archive_client(relay: &dyn Transport, key: Digest) -> SyncClient<'_> {
    SyncClient::new(
        relay,
        origin::loopback(),
        GROUP,
        GENERATION,
        Zeroizing::new(key),
    )
    .unwrap()
}

#[derive(Default)]
pub struct Names(pub MemoryPins);

impl PinStorage for Names {
    fn allocate_profiles(
        &self,
        n: u64,
        _: Vec<String>,
        _: Vec<String>,
    ) -> Result<Vec<String>, StoreError> {
        Ok((0..n).map(|i| format!("Sync-{i}")).collect())
    }
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.read()
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<(), StoreError> {
        self.0.compare_and_set(old, new)
    }
    fn clock(&self) -> Option<ararat_core::sync::clock::Reading> {
        self.0.clock()
    }
    fn relay_sample(&self) -> Option<ararat_core::sync::clock::Sample> {
        self.0.relay_sample()
    }
}

pub struct Mac {
    pub store: Store,
    pub key: Digest,
    pins: std::sync::Arc<Names>,
    _dir: tempfile::TempDir,
}

impl Mac {
    pub fn new(key: Digest) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let pins = std::sync::Arc::new(Names::default());
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        start(&Connection::open(&path).unwrap(), &pins.0, key);
        drop(store);
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        Mac {
            store,
            key,
            pins,
            _dir: dir,
        }
    }
    pub fn view(&self) -> Workspace {
        self.store.with_replica(|r| r.local_workspace()).unwrap()
    }
    pub fn edit(&self, f: impl FnOnce(&mut Workspace) -> Vec<ararat_core::model::Op>) {
        let mut w = self.view();
        let ops = f(&mut w);
        self.store.write_confirmed(ops).unwrap();
    }
    pub fn sync(&self, relay: &LocalState, at: u64) {
        self.try_sync(relay, at).unwrap();
    }
    pub fn set_clock(&self, millis: u64) {
        *self.pins.0.relay.lock().unwrap() = Some(ararat_core::sync::clock::Sample {
            reading: ararat_core::sync::clock::Reading { boot: "fixture".into(), monotonic_millis: millis },
            relay_millis: millis,
        });
    }
    pub fn try_sync(&self, relay: &LocalState, at: u64) -> Result<Progress, StoreError> {
        self.set_clock(at * 1000);
        let c = archive_client(relay, self.key);
        self.store
            .with_replica(|r| {
                let l = r.local_workspace()?;
                r.sync(&c, &CONTENT, &CONTENT, at, 128, &l)
            })
    }
    pub fn clear(&self) {
        let ids: HashSet<String> = self.view().archive().iter().map(|i| i.id.clone()).collect();
        self.store.confirm_replica_clear("w".into(), ids).unwrap();
    }
}

#[derive(Default)]
pub struct LocalState {
    pub interrupt_commit: Cell<bool>,
    pub busy_ack_after: Cell<Option<usize>>,
    pub lose_commit_reply: Cell<bool>,
    pub expiry_refusal: Cell<Option<Value>>,
    pub time_reads: Cell<u32>,
    pub fail_time: Cell<bool>,
    pub relay_time: Cell<u64>,
    pub commits: RefCell<Vec<Value>>,
    pub busy: Cell<bool>,
    pub expire: Cell<bool>,
    pub substitute: RefCell<Option<Value>>,
    pub origin: RefCell<Option<(Value, Digest, u64)>>,
    pub boundary: Option<Value>,
    pub restarts: Cell<u32>,
    pub lose_body: Cell<bool>,
}

impl Transport for LocalState {
    fn execute(&self, r: Request) -> Result<Response, StoreError> {
        if r.url.ends_with("/release") {
            return Ok(Response {status: 200, body: encode(&Value::Null)});
        }
        if r.url.ends_with("/time") {
            self.time_reads.set(self.time_reads.get() + 1);
            if self.fail_time.take() {
                return Err(StoreError::new("clock unavailable".into()));
            }
            return Ok(Response {
                status: 200,
                body: encode(&array([uint(self.relay_time.get()), bytes(GENERATION)])),
            });
        }
        if r.url.ends_with("/limits") {
            return Ok(Response {
                status: 200,
                body: encode(&array([0; 8].map(uint).into_iter().chain([Value::Null]))),
            });
        }
        let value = decode(&r.body, LOG_LIMIT).unwrap();
        let now = r
            .headers
            .iter()
            .find(|(k, _)| k == "Ararat-Auth-Time")
            .unwrap()
            .1
            .parse::<u64>()
            .unwrap();
        let mut commits = self.commits.borrow_mut();
        let (initial_head, base, first) = self
            .origin
            .borrow()
            .clone()
            .unwrap_or_else(|| (decode(&initial(), LOG_LIMIT).unwrap(), [8; 32], 1));
        let head = commits
            .last()
            .map(|v| tuple::<2>(&tuple::<2>(v)[0])[1].clone())
            .unwrap_or_else(|| initial_head.clone());
        let rev = first + commits.len() as u64;
        let body = match r.url.rsplit('/').next().unwrap() {
            "page" => {
                let [cursor, limit, _] = tuple(&value);
                let (after, start, last) = if let Some(n) = cursor.as_integer() {
                    (
                        u64::try_from(n).unwrap(),
                        u64::try_from(n).unwrap(),
                        &[255; 32][..],
                    )
                } else {
                    let [_, after, start, last] = tuple(cursor);
                    (
                        u64::try_from(after.as_integer().unwrap()).unwrap(),
                        u64::try_from(start.as_integer().unwrap()).unwrap(),
                        last.as_bytes().unwrap().as_slice(),
                    )
                };
                let mut rows = std::collections::BTreeMap::new();
                let mut proofs = vec![];
                for (i, commit) in commits
                    .iter()
                    .enumerate()
                    .skip(start.saturating_sub(first + 1) as usize)
                {
                    let [proof, bodies] = tuple(commit);
                    let index = i as u64 + first + 1;
                    if index > after {
                        proofs.push(array([uint(index), bytes(encode(proof))]));
                    }
                    if bodies.as_array().unwrap().is_empty() {
                        continue;
                    }
                    let batch = &tuple::<2>(&tuple::<2>(proof)[0])[0];
                    for (w, row) in tuple::<6>(batch)[5]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(bodies.as_array().unwrap())
                    {
                        let [id, desc] = tuple(w);
                        rows.insert(
                            id.as_bytes().unwrap(),
                            (
                                index,
                                array([
                                    uint(index),
                                    id.clone(),
                                    bytes(encode(&array([desc.clone(), row.clone()]))),
                                ]),
                            ),
                        );
                    }
                }
                let mut items = rows
                    .into_iter()
                    .filter(|(key, (index, _))| (*index, key.as_slice()) > (start, last))
                    .map(|(_, item)| item)
                    .collect::<Vec<_>>();
                items.sort_by_key(|v| v.0);
                if self.lose_body.replace(false) {
                    items.pop();
                }
                let room = usize::try_from(limit.as_integer().unwrap()).unwrap() - proofs.len();
                let mut size = 0;
                let room = room.min(items.iter().take_while(|(_, v)| { size += encode(v).len(); size < 700_000 }).count().max(1));
                let done = items.len() <= room;
                items.truncate(room);
                let (pos, key) = if done {
                    (rev, bytes([255; 32]))
                } else if let Some((index, item)) = items.last() {
                    (*index, tuple::<3>(item)[1].clone())
                } else {
                    (start, bytes(last))
                };
                array([
                    head,
                    array(proofs),
                    array(items.into_iter().map(|p| p.1)),
                    array([bytes(base), uint(rev), uint(pos), key]),
                    Value::Bool(done),
                    Value::Null,
                ])
            }
            "slot" => {
                if self.busy.replace(false) {
                    return Ok(retry(409, uint(3)));
                }
                let now = if self.expire.replace(false) {
                    now - 6
                } else {
                    now
                };
                let limit = &tuple::<6>(&tuple::<2>(&value)[0])[5];
                let limit = u64::try_from(limit.as_integer().unwrap()).unwrap();
                let ticket = array([
                    value,
                    bytes([self.restarts.get() as u8; 16]),
                    uint(now),
                    uint(limit.min(now + 5)),
                    bytes(ararat_core::sync::crypto::item::hash_value(
                        "manifest", &head,
                    )),
                    uint(rev + 1),
                ]);
                array([ticket, head, uint(0)])
            }
            "ack" => {
                match self.busy_ack_after.take() {
                    Some(0) => return Err(StoreError::http(429)),
                    Some(n) => self.busy_ack_after.set(Some(n - 1)),
                    None => {}
                }
                let row = if value.is_null() { Value::Null } else { array([value.clone(), value, uint(now)]) };
                array([row, self.boundary.clone().unwrap_or_else(|| array([uint(first), initial_head]))])
            }
            "commit" => {
                if let Some(i) = commits.iter().position(|v| *v == value) {
                    return Ok(Response {
                        status: 200,
                        body: encode(&array([uint(first + i as u64 + 1), bytes(request_digest(&r.body).unwrap())])),
                    });
                }
                let manifest = &tuple::<2>(&tuple::<2>(&value)[0])[1];
                if tuple::<7>(&tuple::<2>(manifest)[0])[1] != uint(rev + 1) {
                    return Ok(retry(409, Value::Null));
                }
                if self.interrupt_commit.take() {
                    return Err(StoreError::new("offline".into()));
                }
                if commit_fields(&value)[2].is_array()
                    && let Some(delay) = self.expiry_refusal.take()
                {
                    return Ok(retry(507, delay));
                }
                if self.restarts.get() == 0 {
                    self.restarts.set(1);
                    return Ok(retry(409, Value::Null));
                }
                commits.push(self.substitute.take().unwrap_or(value));
                if self.lose_commit_reply.take() {
                    return Err(StoreError::new("reply lost".into()));
                }
                array([uint(rev + 1), bytes(request_digest(&r.body).unwrap())])
            }
            _ => panic!(),
        };
        Ok(Response {
            status: 200,
            body: encode(&body),
        })
    }
}
