#![allow(dead_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use ararat_core::{
    key_bindings::KeyCombination,
    model::{Id, Op, Profile, ProfileId, ProfileName, Record, Workspace},
    routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition},
    storage::{ProfileDeletionStep, Store, StoreError},
    sync::{
        WriterState,
        catchup::CatchUp,
        clock::{Reading, Sample},
        crypto::{Epoch, Sealed, digest, epoch_key, public_key, sign},
        records::{self, Body, Projection},
        snapshot::{self, Snapshot},
        transport::{Client, Request, Response, Transport, base64url},
        wire::*,
    },
};
use zeroize::Zeroizing;

pub use crate::sync_support::*;

pub const ORIGIN: &str = "https://ararat-sync.iodine2.net";
pub const START: u64 = 1_796_000_000_000;
pub const C: [u8; 32] = [48; 32];
pub const SECOND: &str = "Profile 1";
pub const SECOND_ID: ProfileId = ProfileId([5; 16]);

pub struct Relay {
    pub epoch: Arc<Epoch>,
    pub snapshot: Snapshot,
    pub logs: Vec<Sealed>,
}

impl Relay {
    pub fn heads(&self) -> Vec<Head> {
        let mut heads = BTreeMap::new();
        for log in &self.logs {
            let Coordinate::Log(seq) = log.header.coordinate else {
                unreachable!()
            };
            let dot = Dot {
                epoch: log.header.epoch,
                device: log.header.device,
                seq,
            };
            heads.insert(
                dot.device,
                Head {
                    dot,
                    digest: log.chain,
                },
            );
        }
        heads.into_values().collect()
    }

    pub fn append(&mut self, log: Sealed) {
        if self
            .logs
            .iter()
            .all(|known| known.header.name != log.header.name)
        {
            self.logs.push(log);
        }
    }

    pub fn stream(&self, query: &str) -> Vec<u8> {
        let mut query = query.split('&').map(|pair| pair.split_once('=').unwrap().1);
        let (device, after) = (query.next().unwrap(), query.next().unwrap());
        let after: u64 = after.parse().unwrap();
        let rows: Vec<_> = self
            .logs
            .iter()
            .filter(|log| base64url(&log.header.device) == device)
            .filter_map(|log| match log.header.coordinate {
                Coordinate::Log(seq) if seq > after => {
                    Some(array([uint(seq), bytes(log.header.name), bytes(log.chain)]))
                }
                _ => None,
            })
            .collect();
        let page = rows.iter().take(32).cloned();
        encode(&array([rows.last().unwrap().clone(), array(page)]))
    }
}

impl Transport for Relay {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        let manifest = digest(&self.snapshot.manifest);
        let tail = request.url.rsplit('/').next().unwrap();
        let body = if tail == "blobs" {
            encode(&array([
                array(self.heads().iter().map(Head::value)),
                bytes(self.epoch.roster_tip()),
                bytes(self.epoch.base()),
                bytes(manifest),
                array([]),
            ]))
        } else if let Some(query) = tail.strip_prefix("blobs?") {
            self.stream(query)
        } else if let Some(query) = tail.strip_prefix("proofs?") {
            let mut args = query.split('&').map(|pair| pair.split_once('=').unwrap().1);
            let device = args.next().unwrap();
            let after: u64 = args.next().unwrap().parse().unwrap();
            let links = self
                .logs
                .iter()
                .filter(|log| {
                    base64url(&log.header.device) == device
                        && matches!(log.header.coordinate, Coordinate::Log(n) if n > after)
                })
                .take(32)
                .map(|log| {
                    let mut value = decode(&log.raw, LOG_LIMIT + 1024).unwrap();
                    let fields = value.as_array_mut().unwrap();
                    fields[2] = bytes(digest(fields[2].as_bytes().unwrap()));
                    value
                });
            encode(&array([array(links), Value::Null]))
        } else if tail == base64url(&manifest) {
            self.snapshot.manifest.clone()
        } else {
            self.logs
                .iter()
                .find(|log| base64url(&log.header.name) == tail)
                .map_or_else(
                    || {
                        self.snapshot
                            .chunks
                            .iter()
                            .find(|chunk| {
                                let value = decode(chunk, CHUNK_LIMIT + 512).unwrap();
                                let header = Header::parse(&value.as_array().unwrap()[0]).unwrap();
                                base64url(&header.name) == tail
                            })
                            .unwrap_or_else(|| panic!("missing {}", request.url))
                            .clone()
                    },
                    |log| log.raw.clone(),
                )
        };
        Ok(Response { status: 200, body })
    }
}

pub fn three_member_epoch(mut lineage: Vec<Vec<u8>>) -> Arc<Epoch> {
    let last = decode(lineage.last().unwrap(), 4096).unwrap();
    let mut statement = last.as_array().unwrap()[0].as_array().unwrap().clone();
    let (id, key, seal, rendezvous) = (device(&C), public_key(&C), [49; 32], bytes([65; 16]));
    statement[4] = uint(lineage.len() as u64 + 1);
    statement[5] = bytes(digest(lineage.last().unwrap()));
    statement[6] = text("add");
    statement[13] = array([array([bytes(id), bytes([63; 32])])]);
    let mut members = statement[7].as_array().unwrap().clone();
    members.push(array([bytes(id), bytes(key), bytes(seal)]));
    members.sort_by_key(|member| member.as_array().unwrap()[0].as_bytes().unwrap().clone());
    statement[7] = array(members);
    let proof = sign(
        &C,
        &array([
            text("ararat-sync/v1/admit"),
            bytes(GROUP),
            statement[5].clone(),
            statement[4].clone(),
            rendezvous.clone(),
            bytes(id),
            bytes(key),
            bytes(seal),
        ]),
    );
    statement[15] = array([bytes(id), rendezvous, bytes(proof)]);
    let (statement, signer) = (array(statement), array([text("device"), bytes(device(&A))]));
    let signature = sign(
        &A,
        &array([
            text("ararat-sync/v1/roster"),
            statement.clone(),
            signer.clone(),
        ]),
    );
    lineage.push(encode(&array([statement, signer, bytes(signature)])));
    Arc::new(Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap())
}

pub struct Mac {
    pub path: PathBuf,
    pub seed: [u8; 32],
    pub store: Option<Store>,
    pub workspace: Workspace,
    pub online: bool,
}

impl Drop for Mac {
    fn drop(&mut self) {
        self.store = None;
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
    }
}

impl Mac {
    pub fn store(&self) -> &Store {
        self.store.as_ref().unwrap()
    }

    pub fn edit(&mut self, change: impl FnOnce(&mut Workspace) -> Vec<Op>) {
        let ops = change(&mut self.workspace);
        self.store().write_confirmed(ops).unwrap();
    }

    pub fn open_tab(&mut self, url: &str) -> Id {
        self.edit(|workspace| workspace.create_tab("w", url).unwrap());
        self.workspace.selected("w").unwrap().to_owned()
    }

    pub fn local(&self) -> Projection {
        records::project(&self.workspace).unwrap()
    }

    pub fn shared(&self) -> Projection {
        let state = self.store().sync_state().unwrap();
        state
            .winners()
            .into_iter()
            .filter_map(|(key, entry)| Some((key, entry.operation.body?)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stop {
    pub stage: &'static str,
    pub error: String,
}

impl Stop {
    pub fn stops(&self) -> &'static str {
        match self.stage {
            "fetch" | "install" => "receiving",
            "seal" => "sending",
            _ => "other",
        }
    }
}

pub fn at(stage: &'static str) -> impl Fn(StoreError) -> Stop {
    move |error| Stop {
        stage,
        error: error.0,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Acknowledged,
    LostReceipt,
    LostRequest,
}

pub struct World {
    pub relay: Relay,
    pub macs: Vec<Mac>,
    pub clock: u64,
    pub labels: BTreeMap<String, Id>,
    pub once_without_spaces: BTreeSet<String>,
}

impl World {
    pub fn new(count: usize) -> Self {
        let (mut epoch, _, snapshot, lineage) = fixture();
        if count == 3 {
            epoch = three_member_epoch(lineage);
        }
        let genesis = snapshot::verify(&epoch, &snapshot, 0).unwrap();
        let macs = [A, B, C]
            .into_iter()
            .take(count)
            .map(|seed| {
                let path = temporary("stall");
                let (store, workspace) = store(&path, &seed, &epoch, &genesis, "Default");
                Mac {
                    path,
                    seed,
                    store: Some(store),
                    workspace,
                    online: true,
                }
            })
            .collect();
        let mut world = Self {
            relay: Relay {
                epoch,
                snapshot,
                logs: Vec::new(),
            },
            macs,
            clock: START,
            labels: BTreeMap::new(),
            once_without_spaces: BTreeSet::new(),
        };
        for mac in &mut world.macs {
            mac.edit(|workspace| {
                let ops = vec![
                    Op::Put(Record::ProfileName {
                        directory: SECOND.into(),
                        value: ProfileName {
                            name: "Work".into(),
                            user_renamed: true,
                        },
                    }),
                    Op::Put(Record::ProfileBinding {
                        directory: SECOND.into(),
                        profile_id: SECOND_ID,
                    }),
                ];
                for op in &ops {
                    workspace.apply(op);
                }
                ops
            });
        }
        world.macs[0].edit(|workspace| workspace.create_space("w", "Home", "home").unwrap());
        world.settle().unwrap();
        for mac in &mut world.macs[1..] {
            mac.edit(|workspace| workspace.show_space("w", "home").unwrap());
        }
        world
    }

    pub fn reopen(&mut self, index: usize) {
        let mac = &mut self.macs[index];
        mac.store = None;
        let (store, workspace) = reopen(&mac.path);
        mac.store = Some(store);
        mac.workspace = workspace;
        mac.online = true;
    }

    pub fn reopen_without_pins(&mut self, index: usize) {
        let mac = &mut self.macs[index];
        mac.store = None;
        let (store, workspace) = Store::open(&mac.path).unwrap();
        mac.store = Some(store);
        mac.workspace = workspace;
        mac.online = false;
    }

    pub fn save(&mut self, directory: &Path, stop: &Stop) {
        std::fs::create_dir_all(directory).unwrap();
        let write = |name: &str, body: &[u8]| std::fs::write(directory.join(name), body).unwrap();
        write("stop", format!("{stop:?}").as_bytes());
        write("clock", self.clock.to_string().as_bytes());
        let logs: Vec<_> = self
            .relay
            .logs
            .iter()
            .map(|log| (log.header.name.to_vec(), &log.raw))
            .collect();
        write("logs", &serde_json::to_vec(&logs).unwrap());
        for (index, mac) in self.macs.iter_mut().enumerate() {
            mac.store = None;
            let copy = directory.join(format!("{index}.sqlite"));
            std::fs::copy(&mac.path, copy).unwrap();
            let slot = pins(&mac.path).slot.lock().unwrap().clone();
            write(&format!("{index}.pins"), &slot.unwrap());
        }
    }

    pub fn restore(directory: &Path) -> Self {
        let read = |name: &str| std::fs::read(directory.join(name)).unwrap();
        let count = (0..)
            .take_while(|index| directory.join(format!("{index}.sqlite")).exists())
            .count();
        let mut world = Self::new(count);
        let logs: Vec<(Vec<u8>, Vec<u8>)> = serde_json::from_slice(&read("logs")).unwrap();
        world.relay.logs = logs
            .into_iter()
            .map(|(_, raw)| {
                let value = decode(&raw, LOG_LIMIT + 512).unwrap();
                let mut link = value.as_array().unwrap().clone();
                link[2] = bytes(digest(link[2].as_bytes().unwrap()));
                Sealed {
                    header: Header::parse(&link[0]).unwrap(),
                    chain: digest(&encode(&array(link))),
                    raw,
                }
            })
            .collect();
        world.clock = String::from_utf8(read("clock")).unwrap().parse().unwrap();
        for index in 0..count {
            let path = temporary("restored");
            std::fs::copy(directory.join(format!("{index}.sqlite")), &path).unwrap();
            *pins(&path).slot.lock().unwrap() = Some(read(&format!("{index}.pins")));
            world.macs[index].store = None;
            world.macs[index].path = path;
            world.reopen(index);
        }
        world.set_clocks();
        world
    }

    pub fn delete_second_profile(&mut self, index: usize) -> Result<(), Stop> {
        let mac = &mut self.macs[index];
        let second = Profile::from_directory(SECOND);
        let mut owned: Vec<_> = mac.workspace.spaces.clone();
        owned.retain(|space| space.profile == second);
        for space in owned {
            let Ok(ops) = mac.workspace.delete_space(&space.id) else {
                return Ok(());
            };
            mac.store().write_confirmed(ops).map_err(at("write"))?;
        }
        let begin = ProfileDeletionStep::Begin {
            fallback: "Default".into(),
            rule_count: mac.workspace.profile_deletion_rule_count(SECOND),
        };
        if mac.store().delete_profile(SECOND.into(), begin).is_ok() {
            mac.store()
                .delete_profile(SECOND.into(), ProfileDeletionStep::Finish)
                .map_err(at("write"))?;
        }
        if self.macs[index].online {
            self.reopen(index);
        } else {
            self.reopen_without_pins(index);
        }
        Ok(())
    }

    pub fn set_clocks(&self) -> Reading {
        let reading = Reading {
            boot: "fixture".into(),
            monotonic_millis: self.clock - START,
        };
        for mac in &self.macs {
            *pins(&mac.path).reading.lock().unwrap() = Some(reading.clone());
        }
        reading
    }

    pub fn wait_past_the_activity_interval(&mut self) {
        self.clock += 6 * 60_000;
        self.set_clocks();
    }

    pub fn receive(&mut self, index: usize) -> Result<(), Stop> {
        if !self.macs[index].online {
            self.reopen(index);
        }
        self.clock += 1;
        let now = self.clock;
        let reading = self.set_clocks();
        let mac = &mut self.macs[index];
        mac.store()
            .sync_record_sample(Sample {
                reading,
                relay_millis: now,
            })
            .map_err(at("sample"))?;
        let epoch = &self.relay.epoch;
        let client = Client::new(
            &self.relay,
            ORIGIN,
            GROUP,
            GENERATION,
            Zeroizing::new(mac.seed),
        )
        .unwrap();
        let in_flight = matches!(
            mac.store().writer_state().unwrap(),
            Some(WriterState::Sealed | WriterState::Uncertain | WriterState::Accepted)
        );
        let staged = CatchUp {
            epoch,
            previous: None,
            read_seed: &epoch_key(&CONTENT, GROUP, epoch.epoch(), "relay"),
            relay_millis: now,
            recovery_approval: None,
        }
        .fetch(
            &client,
            mac.store().independent_pins().unwrap().unwrap(),
            in_flight,
        )
        .map_err(at("fetch"))?;
        mac.workspace = mac
            .store()
            .install_sync(epoch.clone(), staged, now)
            .map_err(at("install"))?;
        self.note_profiles_without_spaces(index);
        Ok(())
    }

    fn note_profiles_without_spaces(&mut self, index: usize) {
        let (mut owners, mut housed) = (BTreeSet::new(), BTreeSet::new());
        for (key, raw) in self.macs[index].shared() {
            match records::parse(&key, &raw).unwrap() {
                Some(Body::Space(space)) => {
                    housed.insert(space.profile);
                }
                Some(Body::Item(item)) => {
                    owners.insert(item.profile);
                }
                Some(Body::ProfileName(_)) => {
                    owners.insert(key.id);
                }
                _ => {}
            }
        }
        self.once_without_spaces
            .extend(owners.difference(&housed).cloned());
    }

    pub fn sync_with(&mut self, index: usize, delivery: Delivery) -> Result<bool, Stop> {
        self.receive(index)?;
        self.upload(index, delivery)
    }

    pub fn upload(&mut self, index: usize, delivery: Delivery) -> Result<bool, Stop> {
        let mac = &self.macs[index];
        if mac.store().writer_state().unwrap() == Some(WriterState::Accepted) {
            return Ok(true);
        }
        let Some(log) = mac
            .store()
            .seal_sync(
                self.relay.epoch.clone(),
                Zeroizing::new(mac.seed),
                self.clock,
            )
            .map_err(at("seal"))?
        else {
            return Ok(false);
        };
        let name = log.header.name;
        mac.store().sync_mark_sent(name).unwrap();
        if delivery != Delivery::LostRequest {
            self.relay.append(log);
        }
        if delivery == Delivery::Acknowledged {
            mac.store().sync_mark_acknowledged(name).unwrap();
        }
        Ok(true)
    }

    pub fn sync(&mut self, index: usize) -> Result<bool, Stop> {
        self.sync_with(index, Delivery::Acknowledged)
    }

    pub fn settle(&mut self) -> Result<(), Stop> {
        for _ in 0..200 {
            let mut busy = false;
            for index in 0..self.macs.len() {
                busy |= self.sync(index)?;
            }
            if !busy {
                return Ok(());
            }
        }
        Err(Stop {
            stage: "settle",
            error: "Sync never becomes idle".into(),
        })
    }

    pub fn converge(&mut self) -> Result<(), Stop> {
        self.settle()?;
        let first = self.macs[0].shared();
        for mac in &self.macs {
            let pending = mac.store().sync_pending().unwrap();
            if (
                pending.queued,
                pending.sealed,
                pending.oversized,
                pending.paused,
            ) != (0, 0, 0, false)
            {
                return Err(Stop {
                    stage: "outbox",
                    error: format!("{pending:?}"),
                });
            }
            let shared = mac.shared();
            let mut differing = differing_kinds(&first, &shared);
            if !shared.keys().any(|key| key.kind == "profile_deletion") {
                differing.extend(differing_kinds(&visible(shared), &mac.local()));
            }
            if !differing.is_empty() {
                return Err(Stop {
                    stage: "compare",
                    error: format!("{differing:?}"),
                });
            }
        }
        Ok(())
    }
}

pub fn differing_kinds(a: &Projection, b: &Projection) -> BTreeSet<String> {
    a.keys()
        .chain(b.keys())
        .filter(|key| a.get(key) != b.get(key))
        .map(|key| key.kind.clone())
        .collect()
}

pub fn visible(mut shared: Projection) -> Projection {
    let items: BTreeSet<_> = shared
        .keys()
        .filter(|key| key.kind == "item")
        .map(|key| key.id.clone())
        .collect();
    shared.retain(|key, _| key.kind != "last_selected" || items.contains(&key.id));
    shared
}

pub fn rule(workspace: &Workspace, id: Id, to: &Destination) -> Rule {
    let profile = match to {
        Destination::LittleWindow(profile) => Some(profile),
        Destination::Space(SpaceTarget::Space(id)) => workspace
            .spaces
            .iter()
            .find(|space| space.id == *id)
            .map(|space| &space.profile),
        Destination::Space(SpaceTarget::MostRecent) => None,
    };
    Rule {
        id,
        conditions: vec![UrlCondition {
            style: MatchStyle::Contains,
            text: "x.test".into(),
        }],
        destination: to.clone(),
        profile: profile.cloned().unwrap_or(Profile::Default),
    }
}

impl World {
    pub fn with_shared_spaces(spaces: &[&str]) -> Self {
        let mut world = Self::new(2);
        for space in spaces {
            world.macs[0].edit(|workspace| workspace.create_space("w", space, space).unwrap());
        }
        world.macs[0].edit(|workspace| workspace.show_space("w", "home").unwrap());
        world.settle().unwrap();
        world
    }

    pub fn with_shared_tab() -> (Self, Id) {
        let mut world = Self::new(2);
        let tab = world.macs[0].open_tab("https://shared.test");
        world.settle().unwrap();
        (world, tab)
    }

    pub fn send(&mut self, index: usize) {
        while self.sync(index).unwrap() {}
    }

    pub fn sign_without_seeing_each_other(&mut self, order: [usize; 2]) {
        for index in order {
            self.clock += 1_000;
            assert!(self.upload(index, Delivery::Acknowledged).unwrap());
        }
    }

    pub fn assert_both_still_send(&mut self) {
        let last = [0, 1].map(|index| {
            let mac = &mut self.macs[index];
            mac.edit(|workspace| workspace.show_space("w", "home").unwrap());
            mac.open_tab(&format!("https://last-edit-of-{index}.test"))
        });
        if let Err(stop) = self.converge() {
            let pending = [0, 1].map(|index| self.macs[index].store().sync_pending().unwrap());
            panic!("{stop:?}, outboxes {pending:?}");
        }
        for mac in &self.macs {
            for tab in &last {
                assert!(mac.workspace.items.contains_key(tab));
            }
        }
    }
}

pub fn shortcut(key: &str, command: bool, option: bool) -> KeyCombination {
    KeyCombination {
        key: key.into(),
        command,
        control: false,
        option,
        shift: false,
    }
}

fn batch_tabs(w: &mut Workspace, n: usize, root: &str, profile: Option<ProfileId>) -> Vec<Op> {
    let url = format!("https://example.test/{}", "山".repeat(850));
    let mut ops = w.create_tab("w", &url).unwrap();
    let first = w.selected("w").unwrap().to_owned();
    let mut item = w.items[&first].clone();
    item.membership.parent = Some(root.into());
    if profile.is_some() {
        item.profile_id = profile;
    }
    for i in 0..n {
        item.id = format!("t{i:030x}");
        item.membership.order = format!("V{i:08}z");
        ops.push(Op::Put(Record::Item(item.clone())));
    }
    for op in &ops {
        w.apply(op);
    }
    ops
}

pub fn retire_unshared(world: &mut World, mac: usize, n: usize) {
    world.reopen_without_pins(mac);
    let dir = "Profile 2";
    let id = ProfileId([7; 16]);
    world.macs[mac].edit(|w| {
        let mut ops = vec![
            Op::Put(Record::ProfileName {
                directory: dir.into(),
                value: ProfileName {
                    name: "Tmp".into(),
                    user_renamed: true,
                },
            }),
            Op::Put(Record::ProfileBinding {
                directory: dir.into(),
                profile_id: id,
            }),
        ];
        for op in &ops {
            w.apply(op);
        }
        let more = w.create_space_in_profile_ops("Tmp", "tmp", dir).unwrap();
        for op in &more {
            w.apply(op);
        }
        ops.extend(more);
        ops.extend(w.show_space("w", "tmp").unwrap());
        ops
    });
    world.macs[mac].edit(|w| batch_tabs(w, n, "tmp:today", Some(id)));
    world.macs[mac].edit(|w| w.delete_space("tmp").unwrap());
    let device = &world.macs[mac];
    let count = device.workspace.profile_deletion_rule_count(dir);
    device
        .store()
        .delete_profile(
            dir.into(),
            ProfileDeletionStep::Begin {
                fallback: "Default".into(),
                rule_count: count,
            },
        )
        .unwrap();
    device
        .store()
        .delete_profile(dir.into(), ProfileDeletionStep::Finish)
        .unwrap();
    world.reopen(mac);
}

pub fn end_split(world: &mut World, mac: usize, n: usize) {
    let a = world.macs[mac].open_tab("https://a.test");
    let b = world.macs[mac].open_tab("https://b.test");
    world.macs[mac].edit(|w| {
        w.make_split(&a, &b, ararat_core::model::SplitSide::Right)
            .unwrap()
            .0
    });
    world.converge().unwrap();
    world.macs[mac].edit(|w| {
        let mut ops = w
            .create_folder("zouter", "Outer", "home:pinned", 0, &[])
            .unwrap();
        ops.extend(
            w.create_folder("zinner", "Inner", "zouter", 0, &[])
                .unwrap(),
        );
        let mut pane = w.items[&a].clone();
        pane.membership.parent = Some("zinner".into());
        let mut other = w.items[&b].clone();
        other.membership.parent = Some("home:pinned".into());
        for item in [pane, other] {
            let op = Op::Put(Record::Item(item));
            w.apply(&op);
            ops.push(op);
        }
        ops.extend(batch_tabs(w, n, "home:today", None));
        ops
    });
}
