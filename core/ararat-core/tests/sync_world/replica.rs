#![allow(dead_code)]

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use ararat_core::{
    key_bindings::KeyCombination,
    model::{Id, Op, Profile, ProfileId, ProfileName, Record, Workspace},
    routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition},
    storage::{ProfileDeletionStep, Store, StoreError},
    sync::{
        clock::{Reading, Sample},
        records::{self, Projection},
    },
};
use rusqlite::Connection;

pub use crate::sync_support::*;
use crate::sync_support::local_state::{
    LocalState, Names, archive_client, install_members,
};

pub const ORIGIN: &str = "https://ararat-sync.iodine2.net";
pub const START: u64 = 1_796_000_000_000;
pub const C: [u8; 32] = [48; 32];
pub const SECOND: &str = "Profile 1";
pub const SECOND_ID: ProfileId = ProfileId([5; 16]);

pub struct Mac {
    pub path: PathBuf,
    pub seed: [u8; 32],
    pub store: Option<Store>,
    pub workspace: Workspace,
    pub online: bool,
    pub pins: Arc<Names>,
    _dir: tempfile::TempDir,
}

impl Mac {
    fn new(seed: [u8; 32], members: &[[u8; 32]]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let pins = Arc::new(Names::default());
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        install_members(&Connection::open(&path).unwrap(), &pins.0, seed, 0, members);
        drop(store);
        let (store, workspace) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        Mac {
            path,
            seed,
            store: Some(store),
            workspace,
            online: true,
            pins,
            _dir: dir,
        }
    }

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
        self.store()
            .with_replica(|r| {
                Ok(r.state()
                    .winners()
                    .into_iter()
                    .filter_map(|(key, entry)| Some((key, entry.operation.body?)))
                    .collect())
            })
            .unwrap()
    }

    pub fn reload(&mut self) {
        self.workspace = self.store().with_replica(|r| r.local_workspace()).unwrap();
    }

    fn try_sync(
        &mut self,
        relay: &LocalState,
        at: u64,
    ) -> Result<ararat_core::sync::replica::Progress, StoreError> {
        let client = archive_client(relay, self.seed);
        let result = self.store().with_replica(|r| {
            let local = r.local_workspace()?;
            r.sync(&client, &CONTENT, &CONTENT, at, 128, &local)
        });
        if result.is_ok() {
            self.reload();
        }
        result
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
    pub relay: LocalState,
    pub macs: Vec<Mac>,
    pub clock: u64,
    pub labels: BTreeMap<String, Id>,
    pub once_without_spaces: BTreeSet<String>,
    pub recovered: BTreeSet<usize>,
    pub hidden: BTreeMap<[u8; 32], Mac>,
}

impl World {
    pub fn new(count: usize) -> Self {
        Self::with_members(count, count)
    }

    pub fn with_members(members: usize, count: usize) -> Self {
        let relay = LocalState::default();
        relay.restarts.set(1);
        let seeds = [A, B, C];
        let members = &seeds[..members];
        let macs = seeds[..count]
            .iter()
            .map(|seed| Mac::new(*seed, members))
            .collect();
        let mut world = Self {
            relay,
            macs,
            clock: START,
            labels: BTreeMap::new(),
            once_without_spaces: BTreeSet::new(),
            recovered: BTreeSet::new(),
            hidden: BTreeMap::new(),
        };
        for mac in &mut world.macs {
            mac.edit(|workspace| {
                let ops = vec![
                    Op::Put(Record::ProfileBinding {
                        directory: "Default".into(),
                        profile_id: PROFILE,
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
        world.macs[0].edit(|workspace| {
            let ops = vec![
                Op::Put(Record::ProfileName {
                    directory: "Default".into(),
                    value: ProfileName {
                        name: "Personal".into(),
                        user_renamed: true,
                    },
                }),
                Op::Put(Record::ProfileName {
                    directory: SECOND.into(),
                    value: ProfileName {
                        name: "Work".into(),
                        user_renamed: true,
                    },
                }),
            ];
            for op in &ops {
                workspace.apply(op);
            }
            ops
        });
        world.macs[0].edit(|workspace| workspace.create_space("w", "Home", "home").unwrap());
        world.set_clocks();
        world.settle().unwrap();
        for mac in &mut world.macs[1..] {
            mac.edit(|workspace| workspace.show_space("w", "home").unwrap());
        }
        world
    }

    pub fn reopen(&mut self, index: usize) {
        let mac = &mut self.macs[index];
        mac.store = None;
        let (store, workspace) = Store::open_pinned(&mac.path, None, mac.pins.clone()).unwrap();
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
            *mac.pins.0.reading.lock().unwrap() = Some(reading.clone());
            *mac.pins.0.relay.lock().unwrap() = Some(Sample {
                reading: reading.clone(),
                relay_millis: self.clock,
            });
        }
        reading
    }

    pub fn wait_past_the_activity_interval(&mut self) {
        self.clock += 6 * 60_000;
        self.set_clocks();
    }

    fn snapshot(&self, index: usize) -> (Workspace, Projection, usize) {
        let mac = &self.macs[index];
        let shared = mac.shared();
        let pending = mac
            .store()
            .with_replica(|r| Ok(r.pending()))
            .unwrap();
        (mac.workspace.clone(), shared, pending)
    }

    fn attempt(&mut self, index: usize, delivery: Delivery) -> Result<bool, Stop> {
        if !self.macs[index].online {
            self.reopen(index);
        }
        let before = self.snapshot(index);
        self.clock += 1_000;
        self.set_clocks();
        let mut retries = 0;
        loop {
            let at_time = self.clock / 1_000;
            let result = match delivery {
                Delivery::Acknowledged => self.macs[index].try_sync(&self.relay, at_time),
                Delivery::LostRequest => {
                    self.relay.interrupt_commit.set(true);
                    let result = self.macs[index].try_sync(&self.relay, at_time);
                    self.relay.interrupt_commit.set(false);
                    match result {
                        Err(error) if error.0 == "offline" => {
                            Ok(ararat_core::sync::replica::Progress::Current)
                        }
                        other => other,
                    }
                }
                Delivery::LostReceipt => {
                    self.relay.lose_commit_reply.set(true);
                    let result = self.macs[index].try_sync(&self.relay, at_time);
                    self.relay.lose_commit_reply.set(false);
                    match result {
                        Err(error) if error.0 == "reply lost" => {
                            Ok(ararat_core::sync::replica::Progress::Current)
                        }
                        other => other,
                    }
                }
            };
            let progress = result.map_err(at("sync"))?;
            let ararat_core::sync::replica::Progress::Wait(until) = progress else {
                break;
            };
            retries += 1;
            if retries > 64 {
                return Err(Stop {
                    stage: "sync",
                    error: format!("Still waiting until {until}"),
                });
            }
            self.clock = self.clock.max(until.saturating_mul(1_000)).max(self.clock + 1_000);
            self.set_clocks();
        }
        let after = self.snapshot(index);
        Ok(before != after)
    }

    pub fn receive(&mut self, index: usize) -> Result<(), Stop> {
        self.attempt(index, Delivery::Acknowledged).map(|_| ())
    }

    pub fn sync_with(&mut self, index: usize, delivery: Delivery) -> Result<bool, Stop> {
        self.attempt(index, delivery)
    }

    pub fn upload(&mut self, index: usize, delivery: Delivery) -> Result<bool, Stop> {
        self.attempt(index, delivery)
    }

    pub fn sync(&mut self, index: usize) -> Result<bool, Stop> {
        self.attempt(index, Delivery::Acknowledged)
    }

    pub fn settle(&mut self) -> Result<(), Stop> {
        for _ in 0..200 {
            let mut busy = false;
            for index in 0..self.macs.len() {
                busy |= self.attempt(index, Delivery::Acknowledged)?;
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
        if self.macs.iter().any(|mac| mac.store().replica_pending().unwrap().edits > 0) {
            self.clock += 30_000;
            self.settle()?;
        }
        let first = self.macs[0].shared();
        for mac in &self.macs {
            let pending = mac.store().replica_pending().unwrap();
            let unsent = mac.store().with_replica(|r| Ok(r.pending())).unwrap();
            if unsent != 0
                || (pending.sealed, pending.edits, pending.items) != (0, 0, 0)
            {
                return Err(Stop {
                    stage: "outbox",
                    error: format!("{pending:?} pending {unsent}"),
                });
            }
            let shared = mac.shared();
            let mut differing = differing_kinds(&first, &shared);
            if !shared.keys().any(|key| key.kind == "profile_deletion") {
                let (shared, local) = (visible(shared), mac.local());
                differing.extend(differing_kinds(&placeless(&shared), &placeless(&local)));
                if shown(&self.macs[0].workspace) != shown(&mac.workspace) {
                    differing.insert("sidebar".into());
                }
            }
            if let Err(error) = mac.workspace.check_tree() {
                return Err(Stop {
                    stage: "tree",
                    error,
                });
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
            let pending = [0, 1].map(|index| self.macs[index].store().replica_pending().unwrap());
            panic!("{stop:?}, outboxes {pending:?}");
        }
        for mac in &self.macs {
            for tab in &last {
                assert!(mac.workspace.items.contains_key(tab));
            }
        }
    }
}

pub fn differing_kinds(a: &Projection, b: &Projection) -> BTreeSet<String> {
    a.keys()
        .chain(b.keys())
        .filter(|key| a.get(key) != b.get(key))
        .map(|key| key.kind.clone())
        .collect()
}

pub fn shown(workspace: &Workspace) -> (Vec<String>, Vec<Id>) {
    let mut view = workspace.clone();
    view.repair_tree();
    let archive = view.archive().iter().map(|item| item.id.clone()).collect();
    view.collapse_splits();
    let mut rows = Vec::new();
    for space in &view.spaces {
        for root in [
            &space.pinned,
            &space.today,
            space.favorites.as_ref().unwrap(),
        ] {
            for (depth, item) in view.outline(root) {
                rows.push(format!("{root} {depth} {}", item.id));
            }
        }
    }
    (rows, archive)
}

pub fn places(workspace: &Workspace) -> BTreeMap<Id, Option<Id>> {
    let items = workspace.items.values();
    items
        .map(|item| (item.id.clone(), item.membership.parent.clone()))
        .collect()
}

pub fn stored_places(mac: &Mac) -> BTreeMap<Id, Option<Id>> {
    let database = rusqlite::Connection::open(&mac.path).unwrap();
    let mut rows = database
        .prepare("SELECT id, body FROM records WHERE kind = 'item'")
        .unwrap();
    let rows = rows
        .query_map([], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))
        .unwrap();
    rows.map(|row| {
        let (id, body) = row.unwrap();
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        let parent = body["membership"]["parent"].as_str().map(Into::into);
        (id, parent)
    })
    .collect()
}

fn placeless(records: &Projection) -> Projection {
    let mut records = records.clone();
    for (_, raw) in records.iter_mut().filter(|(key, _)| key.kind == "item") {
        let mut body: serde_json::Value = serde_json::from_slice(raw).unwrap();
        for field in ["membership", "state", "source_today", "archived_at", "retention"] {
            body[field].take();
        }
        *raw = serde_json::to_vec(&body).unwrap();
    }
    records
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

pub fn end_split(world: &mut World, mac: usize, n: usize) -> Projection {
    let a = world.macs[mac].open_tab("https://a.test");
    let b = world.macs[mac].open_tab("https://b.test");
    world.macs[mac].edit(|w| {
        w.make_split(&a, &b, ararat_core::model::SplitSide::Right)
            .unwrap()
            .0
    });
    world.converge().unwrap();
    let shared = world.macs[mac].local();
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
    shared
}

fn advance_hidden(world: &mut World, mac: &mut Mac) {
    let mut tries = 0;
    loop {
        let reading = Reading {
            boot: "fixture".into(),
            monotonic_millis: world.clock - START,
        };
        *mac.pins.0.reading.lock().unwrap() = Some(reading);
        match mac.try_sync(&world.relay, world.clock / 1_000).unwrap() {
            ararat_core::sync::replica::Progress::Wait(until) => {
                tries += 1;
                assert!(tries <= 64);
                world.clock = world
                    .clock
                    .max(until.saturating_mul(1_000))
                    .max(world.clock + 1_000);
            }
            _ => break,
        }
    }
}

impl World {
    fn hidden_mac(&mut self, seed: [u8; 32], members: &[[u8; 32]]) -> Mac {
        if let Some(mac) = self.hidden.remove(&seed) {
            return mac;
        }
        let mut mac = Mac::new(seed, members);
        advance_hidden(self, &mut mac);
        mac
    }

    pub fn publish_as(
        &mut self,
        seed: [u8; 32],
        members: &[[u8; 32]],
        ops: Vec<ararat_core::sync::wire::Operation>,
    ) {
        let mut mac = self.hidden_mac(seed, members);
        mac.store().with_replica(|r| r.queue(ops, vec![])).unwrap();
        advance_hidden(self, &mut mac);
        self.hidden.insert(seed, mac);
    }

    pub fn edit_as(
        &mut self,
        seed: [u8; 32],
        members: &[[u8; 32]],
        change: impl FnOnce(&mut Workspace) -> Vec<Op>,
    ) {
        let mut mac = self.hidden_mac(seed, members);
        mac.edit(change);
        advance_hidden(self, &mut mac);
        self.hidden.insert(seed, mac);
    }
}

pub mod flat {
    use super::*;
    use super::Mac as Inner;
    pub struct World { relay: LocalState, clock: std::cell::Cell<u64> }
    pub struct Mac { inner: Inner, pub path: PathBuf, pub ws: Workspace }
    #[derive(Debug, Clone)]
    pub struct Pending { pub queued: u64, pub sealed: u64 }
    fn wall() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 }
    impl Mac {
        pub fn write(&self, ops: Vec<Op>) { self.inner.store().write_confirmed(ops).unwrap(); }
        pub fn store(&self) -> &Store { self.inner.store() }
        pub fn reopen(&mut self, pinned: bool) {
            self.inner.store = None;
            let (store, ws) = if pinned { Store::open_pinned(&self.path, None, self.inner.pins.clone()).unwrap() } else { Store::open(&self.path).unwrap() };
            self.inner.store = Some(store);
            self.ws = ws;
        }
        pub fn view(&self) -> Projection { records::project(&self.ws).unwrap() }
        pub fn winners(&self) -> BTreeMap<ararat_core::sync::wire::Key, ararat_core::sync::merge::Entry> { self.store().with_replica(|r| Ok(r.state().winners())).unwrap() }
        pub fn pending(&self) -> Result<Pending, StoreError> { self.store().replica_pending().map(|p| Pending { queued: p.edits - p.sealed, sealed: p.sealed }) }
        pub fn no_clock(&self) { *self.inner.pins.0.reading.lock().unwrap() = None; }
    }
    impl World {
        pub fn new(n: usize) -> (Self, Vec<Mac>) {
            let relay = LocalState::default();
            relay.restarts.set(1);
            let mut world = Self { relay, clock: std::cell::Cell::new(wall() / 1_000) };
            let mut macs: Vec<_> = [A, B].into_iter().take(n).map(|seed| {
                let inner = Inner::new(seed, &[A, B]);
                *inner.pins.0.reading.lock().unwrap() = Some(Reading { boot: "fixture".into(), monotonic_millis: 0 });
                let mut ws = inner.workspace.clone();
                let op = Op::Put(Record::ProfileBinding { directory: "Default".into(), profile_id: PROFILE });
                ws.apply(&op);
                let mac = Mac { path: inner.path.clone(), inner, ws };
                mac.write(vec![op]);
                mac
            }).collect();
            let op = Op::Put(Record::ProfileName { directory: "Default".into(), value: ProfileName { name: "Personal".into(), user_renamed: true } });
            macs[0].ws.apply(&op);
            macs[0].write(vec![op]);
            world.settle(&mut macs).unwrap();
            (world, macs)
        }
        pub fn install(&self, mac: &mut Mac) -> Result<(), StoreError> {
            for _ in 0..200 {
                let client = archive_client(&self.relay, mac.inner.seed);
                self.clock.set(self.clock.get().max(wall() / 1_000));
                let at = self.clock.get();
                let progress = mac.store().with_replica(|r| { let local = r.local_workspace()?; r.sync(&client, &CONTENT, &CONTENT, at, 128, &local) })?;
                mac.ws = mac.store().with_replica(|r| r.local_workspace())?;
                match progress { ararat_core::sync::replica::Progress::Wait(until) => self.clock.set(until.max(at + 1)), _ => return Ok(()) }
            }
            panic!("still waiting")
        }
        pub fn push(&mut self, mac: &mut Mac) -> Result<bool, StoreError> {
            let busy = mac.pending()?.queued + mac.pending()?.sealed != 0;
            self.install(mac)?;
            Ok(busy)
        }
        pub fn settle(&mut self, macs: &mut [Mac]) -> Result<(), StoreError> {
            for _ in 0..60 {
                let mut busy = false;
                for mac in macs.iter_mut() { busy |= self.push(mac)?; }
                for mac in macs.iter_mut() { self.install(mac)?; busy |= mac.pending()?.queued != 0; }
                if !busy { return Ok(()); }
            }
            Ok(())
        }
    }
}
