use super::*;
use ararat_core::{model::*, routing::*, storage::Store, sync::records::Projection};
use std::path::PathBuf;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

pub struct World {
    epoch: Arc<Epoch>,
    snapshot: Snapshot,
    logs: Vec<Sealed>,
}

pub struct Mac {
    path: PathBuf,
    seed: [u8; 32],
    store: Option<Store>,
    ws: Workspace,
}

impl Mac {
    fn write(&self, ops: Vec<Op>) {
        self.store.as_ref().unwrap().write_confirmed(ops).unwrap();
    }
    fn store(&self) -> &Store {
        self.store.as_ref().unwrap()
    }
    fn reopen(&mut self, pinned: bool) {
        self.store = None;
        let (store, ws) = if pinned {
            reopen(&self.path)
        } else {
            Store::open(&self.path).unwrap()
        };
        self.store = Some(store);
        self.ws = ws;
    }
    fn view(&self) -> Projection {
        records::project(&self.ws).unwrap()
    }
}

impl World {
    fn new(n: usize) -> (Self, Vec<Mac>) {
        let (epoch, genesis, snapshot, _) = fixture();
        let macs = [A, B]
            .into_iter()
            .take(n)
            .map(|seed| {
                let path = temporary("review");
                let (store, ws) = store(&path, &seed, &epoch, &genesis, "Default");
                Mac {
                    path,
                    seed,
                    store: Some(store),
                    ws,
                }
            })
            .collect();
        (
            Self {
                epoch,
                snapshot,
                logs: Vec::new(),
            },
            macs,
        )
    }
    fn stage(&self, mac: &Mac) -> Result<Staged, StoreError> {
        let mut heads = BTreeMap::new();
        for log in &self.logs {
            heads.insert(log.header.device, end(log));
        }
        let logs: Vec<_> = self.logs.iter().collect();
        let relay = Relay::fixture(
            &self.epoch,
            &heads.into_values().collect::<Vec<_>>(),
            &self.snapshot,
            &logs,
        );
        let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
        CatchUp {
            epoch: &self.epoch,
            previous: None,
            read_seed: &epoch_key(&CONTENT, GROUP, self.epoch.epoch(), "relay"),
            relay_millis: now(),
            recovery_approval: None,
        }
        .fetch(&client, mac.store().independent_pins()?.unwrap(), false)
    }
    fn install(&self, mac: &mut Mac) -> Result<(), StoreError> {
        let staged = self.stage(mac)?;
        mac.ws = mac.store().install_sync(
            self.epoch.clone(),
            prepare(mac.store(), staged, false),
            now(),
        )?;
        Ok(())
    }
    fn push(&mut self, mac: &mut Mac) -> Result<bool, StoreError> {
        let Some(log) =
            mac.store()
                .seal_sync(self.epoch.clone(), Zeroizing::new(mac.seed), now())?
        else {
            return Ok(false);
        };
        mac.store().sync_mark_sent(log.header.name)?;
        self.logs.push(log);
        Ok(true)
    }
    fn settle(&mut self, macs: &mut [Mac]) -> Result<(), StoreError> {
        for _ in 0..60 {
            let mut busy = false;
            for mac in macs.iter_mut() {
                self.install(mac)?;
                busy |= self.push(mac)?;
                self.install(mac)?;
            }
            if !busy {
                return Ok(());
            }
        }
        panic!(
            "sync never settles: {:?}",
            macs.iter()
                .map(|m| m.store().sync_pending().unwrap())
                .collect::<Vec<_>>()
        );
    }
}

fn legacy_receive(world: &mut World, macs: &mut [Mac]) {
    let first = world.logs.len();
    world.settle(&mut macs[..1]).unwrap();
    for log in &world.logs[first..] {
        macs[1].ws = macs[1]
            .store()
            .receive_sync(world.epoch.clone(), log.header.name, log.raw.clone(), now())
            .unwrap();
    }
}

fn rule(id: &str, destination: Destination) -> Rule {
    Rule {
        id: id.into(),
        conditions: vec![UrlCondition {
            style: MatchStyle::Contains,
            text: "x.test".into(),
        }],
        destination,
        profile: Profile::Default,
    }
}

fn second_profile(mac: &mut Mac) -> Profile {
    let ops = mac
        .ws
        .register_profile_bindings(vec!["Profile 1".into()], false)
        .unwrap();
    mac.write(ops);
    Profile::from_directory("Profile 1")
}

fn bind(mac: &mut Mac, author: &Mac) {
    let ops = vec![Op::Put(Record::ProfileBinding {
        directory: "Profile 7".into(),
        profile_id: author.ws.logical_profile_id("Profile 1").unwrap(),
    })];
    mac.write(ops);
}

fn quiet(world: &World, mac: &mut Mac) -> Vec<String> {
    mac.reopen(true);
    let before = mac.store().sync_pending().unwrap();
    world.install(mac).unwrap();
    let after = mac.store().sync_pending().unwrap();
    if after.queued > before.queued {
        vec![format!("{before:?} -> {after:?}")]
    } else {
        vec![]
    }
}

#[test]
fn rule_retargeted_to_an_unbound_profile() {
    let (mut world, mut macs) = World::new(2);
    let ops = macs[0]
        .ws
        .add_rule(rule("r", Destination::Space(SpaceTarget::MostRecent)))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .edit_rule(rule("r", Destination::LittleWindow(p)))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let wanted = macs[0].view();
    let found = quiet(&world, &mut macs[1]);
    world.settle(&mut macs).unwrap();
    assert_eq!(
        macs[0].view(),
        wanted,
        "the author's rule was overwritten; recovered {found:#?}"
    );
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn default_destination_set_to_an_unbound_profile() {
    let (mut world, mut macs) = World::new(2);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::Space(SpaceTarget::MostRecent))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::LittleWindow(p))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let wanted = macs[0].view();
    let found = quiet(&world, &mut macs[1]);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].view(), wanted, "recovered {found:#?}");
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn late_binding_of_the_default_destinations_profile() {
    let (mut world, mut macs) = World::new(2);
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::LittleWindow(p))
        .unwrap();
    macs[0].write(ops);
    legacy_receive(&mut world, &mut macs);
    let wanted = macs[0].view();
    let (one, two) = macs.split_at_mut(1);
    bind(&mut two[0], &one[0]);
    let found = quiet(&world, &mut two[0]);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].view(), wanted, "recovered {found:#?}");
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn an_old_deletion_row_is_not_a_new_deletion() {
    let (mut world, mut macs) = World::new(2);
    let ops = macs[0]
        .ws
        .add_rule(rule("r", Destination::Space(SpaceTarget::MostRecent)))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let ops = macs[1].ws.delete_rule("r").unwrap();
    macs[1].write(ops);
    world.settle(&mut macs).unwrap();
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .add_rule(rule("r", Destination::LittleWindow(p)))
        .unwrap();
    macs[0].write(ops);
    legacy_receive(&mut world, &mut macs);
    let wanted = macs[0].view();
    let before = quiet(&world, &mut macs[1]);
    let found = quiet(&world, &mut macs[1]);
    world.settle(&mut macs).unwrap();
    assert_eq!(
        macs[0].view(),
        wanted,
        "before {before:#?} recovered {found:#?}"
    );
}

fn home(world: &mut World, macs: &mut Vec<Mac>) -> String {
    let mut ops = macs[0].ws.create_space("w", "Home", "home").unwrap();
    ops.extend(macs[0].ws.create_tab("w", "https://one.test").unwrap());
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    ops.extend(macs[0].ws.create_tab("w", "https://two.test").unwrap());
    macs[0].write(ops);
    world.settle(macs).unwrap();
    tab
}

fn profile_deleted(pinned: bool) -> (Vec<String>, Vec<String>) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let p = second_profile(&mut macs[0]);
    let mut r = rule("cross", Destination::LittleWindow(p.clone()));
    let mut ops = macs[0].ws.add_rule(r.clone()).unwrap();
    r.id = "own".into();
    r.profile = p.clone();
    r.destination = Destination::Space(SpaceTarget::MostRecent);
    ops.extend(macs[0].ws.add_rule(r).unwrap());
    ops.extend(macs[0].ws.set_archive_after(p.clone(), ArchiveAfter::Days7));
    macs[0].write(ops);
    let (one, two) = macs.split_at_mut(1);
    bind(&mut two[0], &one[0]);
    world.settle(&mut macs).unwrap();
    macs[0].reopen(pinned);
    use ararat_core::storage::ProfileDeletionStep::*;
    macs[0]
        .store()
        .delete_profile(
            "Profile 1".into(),
            Begin {
                fallback: "Default".into(),
                rule_count: 2,
            },
        )
        .unwrap();
    macs[0]
        .store()
        .delete_profile("Profile 1".into(), Finish)
        .unwrap();
    macs[0].reopen(true);
    world.settle(&mut macs).unwrap();
    let keys = |m: &Mac| {
        m.store()
            .sync_state()
            .unwrap()
            .winners()
            .into_iter()
            .filter(|(_, e)| e.operation.body.is_some())
            .map(|(k, _)| format!("{}/{}", k.kind, if k.id.len() == 32 { "P" } else { &k.id }))
            .collect::<Vec<_>>()
    };
    let shared = keys(&macs[1]);
    let found: Vec<_> = (0..2).flat_map(|i| quiet(&world, &mut macs[i])).collect();
    (shared, found)
}
#[test]
fn profile_deleted_both_ways() {
    let (plain, a) = profile_deleted(false);
    let (pinned, b) = profile_deleted(true);
    let sorted = |mut values: Vec<String>| {
        values.sort();
        values
    };
    assert_eq!(sorted(plain), sorted(pinned));
    assert!(a.is_empty() && b.is_empty(), "{a:#?} {b:#?}");
}

struct Outage {
    pins: Arc<MemoryPins>,
    down: std::sync::atomic::AtomicBool,
}
impl ararat_core::sync::pins::PinStorage for Outage {
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        if self.down.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(StoreError::new("Keychain unavailable".into()));
        }
        self.pins.read()
    }
    fn compare_and_set(&self, a: Option<&[u8]>, b: &[u8]) -> Result<(), StoreError> {
        if self.down.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(StoreError::new("Keychain unavailable".into()));
        }
        self.pins.compare_and_set(a, b)
    }
    fn clock(&self) -> Option<ararat_core::sync::clock::Reading> {
        self.pins.clock()
    }
}

fn tab_opened_then_its_shared_space_deleted(pinned: bool) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    macs[0].reopen(pinned);
    let ops = macs[0].ws.create_tab("w", "https://trip.test").unwrap();
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    let ops = macs[0].ws.delete_space("trip").unwrap();
    macs[0].write(ops);
    macs[0].reopen(true);
    let result = world.settle(&mut macs);
    assert!(
        result.is_ok(),
        "{result:?} pending {:?}",
        macs[0].store().sync_pending()
    );
    assert!(macs[1].ws.items.contains_key(&tab));
}
#[test]
fn shared_space_deleted_plain() {
    tab_opened_then_its_shared_space_deleted(false)
}
#[test]
fn shared_space_deleted_pinned_control() {
    tab_opened_then_its_shared_space_deleted(true)
}

fn item_body(m: &Mac, id: &str) -> serde_json::Value {
    let state = m.store().sync_state().unwrap();
    serde_json::from_slice(
        state.winners()[&Key::v1("item", id)]
            .operation
            .body
            .as_ref()
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn recovery_precedes_the_first_pinned_write() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    macs[0].reopen(false);
    let ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
    macs[0].write(ops);
    macs[0].reopen(true);
    let ops = macs[0].ws.create_tab("w", "https://in-trip.test").unwrap();
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    assert!(macs[1].ws.items.contains_key(&tab));
}

#[test]
fn recovery_precedes_activity_refresh() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    macs[0].reopen(false);
    let ops = macs[0].ws.create_tab("w", "https://plain.test").unwrap();
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    macs[0].reopen(true);
    let reading = ararat_core::sync::clock::Reading {
        boot: "fixture".into(),
        monotonic_millis: 0,
    };
    macs[0]
        .store()
        .sync_record_sample(ararat_core::sync::clock::Sample {
            reading,
            relay_millis: now() + 600_000,
        })
        .unwrap();
    world.settle(&mut macs).unwrap();
    assert!(macs[1].ws.items.contains_key(&tab));
}

#[test]
fn recovery_precedes_direct_receive() {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    macs[0].reopen(false);
    let ops = macs[0].ws.set_tab_url(&tab, "https://plain.test").unwrap();
    macs[0].write(ops);
    macs[0].reopen(true);
    let ops = macs[1].ws.set_theme(Theme::Dark);
    macs[1].write(ops);
    let log = macs[1]
        .store()
        .seal_sync(world.epoch.clone(), Zeroizing::new(B), now())
        .unwrap()
        .unwrap();
    let ws = macs[0]
        .store()
        .receive_sync(world.epoch.clone(), log.header.name, log.raw.clone(), now())
        .unwrap();
    assert!(
        matches!(&ws.items[&tab].kind, ItemKind::Tab { url, .. } if url == "https://plain.test")
    );
}

#[test]
fn recheck_after_pin_mismatch_or_external_write() {
    for other_connection in [false, true] {
        let (mut world, mut macs) = World::new(2);
        let tab = home(&mut world, &mut macs);
        let ops = macs[0].ws.set_theme(Theme::Dark);
        macs[0].write(ops);
        let ops = macs[0]
            .ws
            .set_tab_url(&tab, "https://unqueued.test")
            .unwrap();
        if other_connection {
            let (plain, _) = Store::open(&macs[0].path).unwrap();
            plain.write_confirmed(ops).unwrap();
        } else {
            let saved = pins(&macs[0].path).slot.lock().unwrap().take();
            macs[0].write(ops);
            *pins(&macs[0].path).slot.lock().unwrap() = saved;
        }
        world.settle(&mut macs).unwrap();
        assert_eq!(
            item_body(&macs[1], &tab)["kind"]["url"],
            "https://unqueued.test"
        );
    }
}

#[test]
fn prolonged_outage_keeps_edits_across_quit_and_recovers_on_the_same_connection() {
    use std::sync::atomic::Ordering::SeqCst;
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let author = &mut macs[0];
    let deleted = author.ws.selected("w").unwrap().to_owned();
    let platform = Arc::new(Outage {
        pins: pins(&author.path),
        down: false.into(),
    });
    author.store = None;
    let (store, mut ws) = Store::open_pinned(&author.path, None, platform.clone()).unwrap();
    store
        .write_confirmed(ws.set_section_collapsed("home", true).unwrap())
        .unwrap();
    platform.down.store(true, SeqCst);
    store
        .write_confirmed(ws.set_section_collapsed("home", false).unwrap())
        .unwrap();
    store
        .write_confirmed(ws.set_tab_url(&tab, "https://first.test").unwrap())
        .unwrap();
    store.write(ws.create_tab("w", "https://created.test").unwrap());
    let created = ws.selected("w").unwrap().to_owned();
    store.flush().unwrap();
    drop(store);
    let (store, mut ws) = Store::open_pinned(&author.path, None, platform.clone()).unwrap();
    assert!(!ws.section_collapsed["home"]);
    assert!(matches!(&ws.items[&tab].kind, ItemKind::Tab{url,..} if url == "https://first.test"));
    assert!(ws.items.contains_key(&created));
    store
        .write_confirmed(ws.archive_item(&deleted).unwrap())
        .unwrap();
    store
        .write_confirmed(ws.delete_archive_item(&deleted).unwrap())
        .unwrap();
    store.write(ws.set_tab_url(&tab, "https://second.test").unwrap());
    store.flush().unwrap();
    assert!(store.last_error().is_none());
    platform.down.store(false, SeqCst);
    author.store = Some(store);
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        assert_eq!(item_body(mac, &tab)["kind"]["url"], "https://second.test");
        assert_eq!(
            item_body(mac, &created)["kind"]["url"],
            "https://created.test"
        );
        assert!(!mac.ws.items.contains_key(&deleted));
        assert_eq!(mac.store().sync_pending().unwrap(), Default::default());
    }
    assert!(!macs[1].ws.section_collapsed.contains_key("home"));
}

#[test]
fn recovery_alone_advances_the_anchor_on_local_write_and_sample() {
    use ararat_core::sync::clock::{Reading, Sample};
    for sample in [false, true] {
        let (mut world, mut macs) = World::new(2);
        let tab = home(&mut world, &mut macs);
        let mac = &mut macs[0];
        mac.reopen(false);
        let ops = mac.ws.set_tab_url(&tab, "https://recovered.test").unwrap();
        mac.write(ops);
        mac.reopen(true);
        let generation = mac.store().independent_pins().unwrap().unwrap().generation;
        if sample {
            mac.store()
                .sync_record_sample(Sample {
                    reading: Reading {
                        boot: "fixture".into(),
                        monotonic_millis: 0,
                    },
                    relay_millis: now(),
                })
                .unwrap();
        } else {
            let ops = mac.ws.set_section_collapsed("home", true).unwrap();
            mac.write(ops);
        }
        assert_eq!(mac.store().sync_pending().unwrap().queued, 1);
        assert_eq!(
            mac.store().independent_pins().unwrap().unwrap().generation,
            generation + 1
        );
    }
}

#[test]
fn recovered_activity_preserves_the_older_minute_and_caps_future_time() {
    use ararat_core::sync::clock::{Reading, Sample};
    for sample in [false, true] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        let mac = &mut macs[0];
        mac.reopen(false);
        let mut ids = Vec::new();
        for _ in 0..2 {
            let ops = mac.ws.create_tab("w", "https://activity.test").unwrap();
            let item = mac.ws.selected("w").unwrap().to_owned();
            ids.push(item);
            mac.write(ops);
        }
        let ops = mac.ws.create_tab("w", "https://selected.test").unwrap();
        mac.write(ops);
        mac.write(
            ids.iter()
                .zip([60_000, now() + 86_400_000])
                .map(|(item, at)| {
                    Op::Put(Record::LastSelected {
                        item: item.clone(),
                        at,
                    })
                })
                .collect(),
        );
        mac.reopen(true);
        let start = now() / 60_000;
        if sample {
            mac.store()
                .sync_record_sample(Sample {
                    reading: Reading {
                        boot: "fixture".into(),
                        monotonic_millis: 0,
                    },
                    relay_millis: now(),
                })
                .unwrap();
        }
        world.settle(&mut macs).unwrap();
        assert_eq!(macs[1].ws.last_selected[&ids[0]], 60_000);
        assert!((start..=now() / 60_000).contains(&(macs[1].ws.last_selected[&ids[1]] / 60_000)));
    }
}

#[test]
fn legacy_edit_over_an_unbound_destination_stays_local() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::LittleWindow(p.clone()))
        .unwrap();
    macs[0].write(ops);
    legacy_receive(&mut world, &mut macs);
    let mac = &mut macs[1];
    mac.reopen(false);
    let local = Destination::Space(SpaceTarget::Space("home".into()));
    let ops = mac.ws.set_default_destination(local.clone()).unwrap();
    mac.write(ops);
    let db = rusqlite::Connection::open(&mac.path).unwrap();
    db.execute_batch("DROP TABLE IF EXISTS sync_journal_cursor")
        .unwrap();
    mac.reopen(true);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[1].ws.routing_default, local);
    assert_eq!(macs[0].ws.routing_default, Destination::LittleWindow(p));
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::Space(SpaceTarget::MostRecent))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[1].ws.routing_default, local);
}

#[test]
fn recovered_log_lists_space_folder_and_child_in_dependency_order() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let mac = &mut macs[0];
    mac.reopen(false);
    let mut ops = mac.ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(mac.ws.create_tab("w", "https://trip.test").unwrap());
    let child = mac.ws.selected("w").unwrap().to_owned();
    let pinned = mac
        .ws
        .spaces
        .iter()
        .find(|s| s.id == "trip")
        .unwrap()
        .pinned
        .clone();
    ops.extend(
        mac.ws
            .create_folder("z-folder", "F", &pinned, 0, &[child.clone()])
            .unwrap(),
    );
    mac.write(ops);
    mac.reopen(true);
    world.install(mac).unwrap();
    let mut state = mac.store().sync_state().unwrap();
    assert!(world.push(mac).unwrap());
    let log = world.logs.last().unwrap();
    let opened = world.epoch.open(&log.raw, &log.header.name).unwrap();
    let batch = state.admit(&world.epoch, opened, now()).unwrap().unwrap();
    let keys: Vec<_> = batch
        .log
        .operations
        .into_iter()
        .map(|op| op.key)
        .filter(|k| k.kind == "space" || k.kind == "item")
        .collect();
    assert_eq!(
        keys,
        [
            Key::v1("space", "trip"),
            Key::v1("item", "z-folder"),
            Key::v1("item", &child)
        ]
    );
}

#[test]
fn seeded_edits_survive_restarts_without_spurious_publication() {
    use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
    let mut rng = StdRng::seed_from_u64(0x9E37_79B9_7F4A_7C15);
    let mut retries = rng.clone();
    let mut gaps = [0, 1, 2, 3, 4, 5];
    gaps.shuffle(&mut retries);
    for gap in gaps {
        retry_with_peer_edit(gap, true, retries.gen_bool(0.5), retries.gen_bool(0.5));
    }
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::Space(SpaceTarget::MostRecent))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    for round in 0..4 {
        let mac = &mut macs[0];
        mac.reopen(false);
        let mut ops = mac.ws.create_tab("w", "https://discard.test").unwrap();
        let discard = mac.ws.selected("w").unwrap().to_owned();
        ops.extend(mac.ws.archive_item(&discard).unwrap());
        ops.extend(mac.ws.delete_archive_item(&discard).unwrap());
        let pinned = mac.ws.spaces[0].pinned.clone();
        ops.extend(mac.ws.create_tab("w", "https://move.test").unwrap());
        let moved = mac.ws.selected("w").unwrap().to_owned();
        ops.extend(mac.ws.move_item(&moved, &pinned, 0, false).unwrap());
        ops.extend(mac.ws.create_tab("w", "https://split.test").unwrap());
        let pane = mac.ws.selected("w").unwrap().to_owned();
        let side = if rng.gen_bool(0.5) {
            SplitSide::Left
        } else {
            SplitSide::Right
        };
        ops.extend(mac.ws.move_item(&pane, &pinned, 0, false).unwrap());
        ops.extend(mac.ws.make_split(&pane, &moved, side).unwrap().0);
        mac.write(ops);
        for step in 0..8 {
            let ws = &mut mac.ws;
            let id = format!("r{round}-{step}");
            let ops = match rng.gen_range(0..8) {
                0 => ws.create_tab("w", &format!("https://{id}.test")).unwrap(),
                1 => ws.set_tab_url(&tab, &format!("https://{id}.test")).unwrap(),
                2 => ws.rename_tab(&tab, &id).unwrap(),
                3 => ws.set_theme(if rng.gen_bool(0.5) {
                    Theme::Dark
                } else {
                    Theme::Light
                }),
                4 => ws
                    .add_rule(rule(&id, Destination::Space(SpaceTarget::MostRecent)))
                    .unwrap(),
                5 => ws.rename_space("home", &id).unwrap(),
                6 => ws.set_archive_after(Profile::Default, ArchiveAfter::Days7),
                _ => ws
                    .set_default_destination(Destination::LittleWindow(p.clone()))
                    .unwrap(),
            };
            mac.write(ops);
        }
        let ops = mac
            .ws
            .set_default_destination(Destination::LittleWindow(p.clone()))
            .unwrap();
        mac.write(ops);
        mac.reopen(true);
        let wanted = mac.view();
        world.settle(&mut macs).unwrap();
        for mac in &mut macs {
            assert!(quiet(&world, mac).is_empty());
            let installed = mac.view();
            let shared = mac.store().sync_state().unwrap().winners();
            for (key, raw) in &wanted {
                if key.kind == "last_selected" {
                    continue;
                }
                let normalize = |v: &[u8]| {
                    let mut body: serde_json::Value = serde_json::from_slice(v).unwrap();
                    if let Some(m) = body.get_mut("membership") {
                        m.as_object_mut().unwrap().remove("hlc");
                    }
                    body
                };
                assert_eq!(
                    normalize(shared[key].operation.body.as_ref().unwrap()),
                    normalize(raw),
                    "{key:?}"
                );
                if mac.seed == A || !matches!(key.kind.as_str(), "profile_name" | "routing_default")
                {
                    assert_eq!(normalize(&installed[key]), normalize(raw), "{key:?}");
                }
            }
        }
    }
    let mac = &mut macs[0];
    mac.reopen(false);
    let ops = mac.ws.create_space("w", "Trip", "trip").unwrap();
    mac.write(ops);
    let (left, right, split) = make_pair(
        mac,
        if rng.gen_bool(0.5) {
            SplitSide::Left
        } else {
            SplitSide::Right
        },
    );
    if rng.gen_bool(0.5) {
        let pinned = mac
            .ws
            .spaces
            .iter()
            .find(|s| s.id == "trip")
            .unwrap()
            .pinned
            .clone();
        let ops = mac
            .ws
            .create_folder("nested", "Nested", &pinned, 0, &[split])
            .unwrap();
        mac.write(ops);
    }
    let ops = mac.ws.delete_space("trip").unwrap();
    mac.write(ops);
    mac.reopen(true);
    world.settle(&mut macs).unwrap();
    for id in [left, right] {
        assert!(macs[1].ws.is_archived(&id));
    }
    let mac = &mut macs[0];
    mac.reopen(false);
    work_space(mac);
    let ops = mac
        .ws
        .create_tab("w", &format!("https://{}.test", rng.r#gen::<u32>()))
        .unwrap();
    let archived = mac.ws.selected("w").unwrap().to_owned();
    mac.write(ops);
    remove_profile(mac);
    mac.reopen(true);
    world.settle(&mut macs).unwrap();
    assert!(macs[1].ws.is_archived(&archived));
}
fn down_then_up(
    work: impl FnOnce(&mut Mac),
    prepare: impl FnOnce(&mut World, &mut Vec<Mac>),
) -> (Result<(), StoreError>, World, Vec<Mac>) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    prepare(&mut world, &mut macs);
    let platform = Arc::new(Outage {
        pins: pins(&macs[0].path),
        down: true.into(),
    });
    macs[0].store = None;
    let (store, ws) = Store::open_pinned(&macs[0].path, None, platform.clone()).unwrap();
    macs[0].store = Some(store);
    macs[0].ws = ws;
    work(&mut macs[0]);
    platform
        .down
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let result = world.settle(&mut macs);
    (result, world, macs)
}

#[test]
fn outage_rule_to_a_space_made_and_deleted() {
    let (result, _, macs) = down_then_up(
        |m| {
            let ops = m.ws.create_space("w", "Trip", "trip").unwrap();
            m.write(ops);
            let ops =
                m.ws.add_rule(rule(
                    "r",
                    Destination::Space(SpaceTarget::Space("trip".into())),
                ))
                .unwrap();
            m.write(ops);
            let ops = m.ws.delete_space("trip").unwrap();
            m.write(ops);
        },
        |_, _| {},
    );
    assert!(
        result.is_ok(),
        "{result:?} {:?}",
        macs[0].store().sync_pending()
    );
}

#[test]
fn outage_default_to_a_space_made_and_deleted() {
    let (result, _, macs) = down_then_up(
        |m| {
            let ops = m.ws.create_space("w", "Trip", "trip").unwrap();
            m.write(ops);
            let ops =
                m.ws.set_default_destination(Destination::Space(SpaceTarget::Space("trip".into())))
                    .unwrap();
            m.write(ops);
            let ops = m.ws.delete_space("trip").unwrap();
            m.write(ops);
        },
        |_, _| {},
    );
    assert!(
        result.is_ok(),
        "{result:?} {:?}",
        macs[0].store().sync_pending()
    );
}

fn work_space(m: &mut Mac) {
    let mut ops =
        m.ws.create_space_in_profile_ops("Work", "work", "Profile 1")
            .unwrap();
    for op in &ops {
        m.ws.apply(op);
    }
    ops.extend(m.ws.show_space("w", "work").unwrap());
    m.write(ops);
}
fn remove_profile(m: &mut Mac) {
    use ararat_core::storage::ProfileDeletionStep::*;
    let ops = m.ws.delete_space("work").unwrap();
    m.write(ops);
    m.store()
        .delete_profile(
            "Profile 1".into(),
            Begin {
                fallback: "Default".into(),
                rule_count: 0,
            },
        )
        .unwrap();
    m.store()
        .delete_profile("Profile 1".into(), Finish)
        .unwrap();
}

#[test]
fn outage_tab_in_a_shared_profile_then_the_profile_deleted() {
    let mut id = String::new();
    let (result, _, macs) = down_then_up(
        |m| {
            let ops = m.ws.create_tab("w", "https://work.test").unwrap();
            id = m.ws.selected("w").unwrap().to_owned();
            m.write(ops);
            remove_profile(m);
        },
        |world, macs| {
            second_profile(&mut macs[0]);
            work_space(&mut macs[0]);
            world.settle(macs).unwrap();
        },
    );
    assert!(
        result.is_ok(),
        "{result:?} {:?}",
        macs[0].store().sync_pending()
    );
    assert!(macs[1].ws.is_archived(&id));
}

#[test]
fn outage_profile_made_used_and_deleted() {
    let (result, _, macs) = down_then_up(
        |m| {
            second_profile(m);
            work_space(m);
            let ops = m.ws.create_tab("w", "https://work.test").unwrap();
            m.write(ops);
            remove_profile(m);
        },
        |_, _| {},
    );
    assert!(
        result.is_ok(),
        "{result:?} {:?}",
        macs[0].store().sync_pending()
    );
}

fn hidden_default(world: &mut World, macs: &mut Vec<Mac>) -> Destination {
    let p = second_profile(&mut macs[0]);
    let to = Destination::LittleWindow(p);
    let ops = macs[0].ws.set_default_destination(to.clone()).unwrap();
    macs[0].write(ops);
    world.settle(macs).unwrap();
    to
}

#[test]
fn cursor_owner_edit_over_a_hidden_value_is_sent() {
    for wait in [false, true] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        hidden_default(&mut world, &mut macs);
        macs[1].reopen(false);
        let ops = macs[1]
            .ws
            .set_default_destination(Destination::Space(SpaceTarget::MostRecent))
            .unwrap();
        macs[1].write(ops);
        if wait {
            let ops = macs[0].ws.set_theme(Theme::Dark);
            macs[0].write(ops);
            world.push(&mut macs[0]).unwrap();
        }
        macs[1].reopen(true);
        world.settle(&mut macs).unwrap();
        assert_eq!(
            macs[0].ws.routing_default,
            Destination::Space(SpaceTarget::MostRecent)
        );
    }
}

#[test]
fn direct_receive_records_position_before_an_edit_over_a_hidden_value() {
    let (mut world, mut macs) = World::new(2);
    let p = second_profile(&mut macs[0]);
    let ops = macs[0]
        .ws
        .set_default_destination(Destination::LittleWindow(p))
        .unwrap();
    macs[0].write(ops);
    world.settle(&mut macs[..1]).unwrap();
    for log in &world.logs {
        macs[1].ws = macs[1]
            .store()
            .receive_sync(world.epoch.clone(), log.header.name, log.raw.clone(), now())
            .unwrap();
    }
    macs[1].reopen(false);
    let target = Destination::Space(SpaceTarget::MostRecent);
    let ops = macs[1].ws.set_default_destination(target.clone()).unwrap();
    macs[1].write(ops);
    macs[1].reopen(true);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].ws.routing_default, target);
}

#[test]
fn protocol_metadata_and_explicit_default_settings_are_quiet() {
    let (mut world, mut macs) = World::new(2);
    let ops = vec![
        (
            Key::v1("device_label", &hex(&device(&A))),
            Body::DeviceLabel("Office".into()),
        ),
        (
            Key::v1("initial_ready", "workspace"),
            Body::InitialReady(true),
        ),
        (
            Key::v1("settings", "workspace"),
            Body::Settings(Default::default()),
        ),
    ]
    .into_iter()
    .map(|(key, body)| Operation {
        key,
        verb: Verb::Create,
        body: Some(serde_json::to_vec(&body).unwrap()),
    })
    .collect();
    world.logs.push(seal(
        &macs[1].store().sync_state().unwrap(),
        &world.epoch,
        &A,
        ops,
        now(),
    ));
    world.install(&mut macs[1]).unwrap();
    assert!(quiet(&world, &mut macs[1]).is_empty());
}

fn trip() -> Destination {
    Destination::Space(SpaceTarget::Space("trip".into()))
}

#[test]
fn missing_destinations_sync_before_and_after_correction() {
    for mode in 0..3 {
        let (result, mut world, mut macs) = down_then_up(
            |m| {
                let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
                ops.extend(m.ws.edit_rule(rule("r", trip())).unwrap());
                ops.extend(m.ws.set_default_destination(trip()).unwrap());
                ops.extend(m.ws.delete_space("trip").unwrap());
                m.write(ops);
            },
            |world, macs| {
                let to = Destination::Space(SpaceTarget::MostRecent);
                let mut ops = macs[0].ws.add_rule(rule("r", to.clone())).unwrap();
                ops.extend(macs[0].ws.set_default_destination(to).unwrap());
                macs[0].write(ops);
                world.settle(macs).unwrap();
            },
        );
        result.unwrap();
        if mode != 0 {
            macs[0].reopen(true);
        }
        let ops = macs[1].ws.set_theme(Theme::Light);
        macs[1].write(ops);
        assert!(world.push(&mut macs[1]).unwrap());
        let log = world.logs.last().unwrap();
        macs[0].ws = macs[0]
            .store()
            .receive_sync(world.epoch.clone(), log.header.name, log.raw.clone(), now())
            .unwrap();
        let ops = macs[0].ws.rename_space("home", "Later").unwrap();
        macs[0].write(ops);
        world.settle(&mut macs).unwrap();
        assert_eq!(macs[1].ws.spaces[0].title, "Later");
        assert_eq!(macs[0].ws.routing_rules["r"].rule.destination, trip());
        assert_eq!(macs[0].ws.routing_default, trip());
        assert_eq!(macs[1].ws.routing_default, trip());
        assert_eq!(macs[1].ws.routing_rules["r"].rule.destination, trip());
        assert_eq!(macs[1].ws.deleted_space_destinations().len(), 2);
        for url in ["https://x.test", "https://other.test"] {
            assert_eq!(
                macs[1]
                    .ws
                    .routing()
                    .route(url, &macs[1].ws.routing_spaces()),
                Destination::Space(SpaceTarget::Space("home".into()))
            );
        }
        if mode == 2 {
            macs[0].reopen(false);
        }
        let to = Destination::Space(SpaceTarget::Space("home".into()));
        let mut ops = macs[0].ws.edit_rule(rule("r", to.clone())).unwrap();
        ops.extend(macs[0].ws.set_default_destination(to.clone()).unwrap());
        macs[0].write(ops);
        if mode == 2 {
            macs[0].reopen(true);
        } else {
            assert!(macs[0].store().sync_pending().unwrap().queued > 0);
        }
        world.settle(&mut macs).unwrap();
        assert_eq!(macs[1].ws.routing_rules["r"].rule.destination, to);
        assert_eq!(macs[1].ws.routing_default, to);
    }
}

#[test]
fn unshared_owner_tab_arrives_in_archive_and_syncs_on_restore() {
    for activity in [true, false] {
        let mut id = String::new();
        let (result, mut world, mut macs) = down_then_up(
            |m| {
                second_profile(m);
                work_space(m);
                let ops = m.ws.create_tab("w", "https://work.test").unwrap();
                id = m.ws.selected("w").unwrap().into();
                m.write(ops);
                if !activity {
                    m.write(vec![Op::Delete(Kind::LastSelected, id.clone())]);
                }
                remove_profile(m);
            },
            |_, _| {},
        );
        result.unwrap();
        macs[0].reopen(true);
        world.settle(&mut macs).unwrap();
        assert!(macs[0].ws.archive().iter().any(|tab| tab.id == id));
        assert!(macs[0].ws.archive_visible_in(&id, Some(&Profile::Default)));
        assert!(macs[1].ws.archive_visible_in(&id, Some(&Profile::Default)));
        assert!(macs[1].ws.is_archived(&id));
        let body = item_body(&macs[1], &id);
        assert!(body["membership"]["parent"].is_null());
        assert_eq!(body["membership"]["previous_parent"], "work:today");
        assert!(
            macs[1]
                .ws
                .retired_profiles
                .contains(&macs[1].ws.items[&id].profile_id.unwrap())
        );
        let ops = macs[0]
            .ws
            .restore_item_in_profile("w", &id, Some("Default"))
            .unwrap();
        macs[0].write(ops);
        world.settle(&mut macs).unwrap();
        assert_eq!(item_body(&macs[1], &id)["kind"]["url"], "https://work.test");
        assert!(macs[1].ws.last_selected.contains_key(&id));
    }
}

#[test]
fn incoming_target_makes_a_missing_destination_usable() {
    for direct in [false, true] {
        let (result, mut world, mut macs) = down_then_up(
            |m| {
                let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
                ops.extend(m.ws.add_rule(rule("r", trip())).unwrap());
                ops.extend(m.ws.delete_space("trip").unwrap());
                m.write(ops);
            },
            |_, _| {},
        );
        result.unwrap();
        assert_eq!(macs[1].ws.routing_rules["r"].rule.destination, trip());
        let ops = macs[1].ws.create_space("w", "Trip", "trip").unwrap();
        macs[1].write(ops);
        assert!(world.push(&mut macs[1]).unwrap());
        if direct {
            let log = world.logs.last().unwrap();
            macs[0].ws = macs[0]
                .store()
                .receive_sync(world.epoch.clone(), log.header.name, log.raw.clone(), now())
                .unwrap();
        } else {
            world.install(&mut macs[0]).unwrap();
        }
        world.settle(&mut macs).unwrap();
        assert_eq!(macs[1].ws.routing_rules["r"].rule.destination, trip());
        assert_eq!(
            macs[0]
                .ws
                .routing()
                .route("https://x.test", &macs[0].ws.routing_spaces()),
            trip()
        );
    }
}
#[test]
fn default_to_a_deleted_profile_is_reset_everywhere() {
    for (pinned, bound) in [(true, true), (true, false), (false, true), (false, false)] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        let p = second_profile(&mut macs[0]);
        work_space(&mut macs[0]);
        legacy_receive(&mut world, &mut macs);
        if bound {
            let (a, b) = macs.split_at_mut(1);
            bind(&mut b[0], &a[0]);
            world.settle(&mut macs).unwrap();
        }
        let ops = macs[0]
            .ws
            .set_default_destination(Destination::LittleWindow(p))
            .unwrap();
        macs[0].write(ops);
        legacy_receive(&mut world, &mut macs);
        macs[0].reopen(pinned);
        remove_profile(&mut macs[0]);
        macs[0].reopen(true);
        world.settle(&mut macs).unwrap();
        assert_eq!(macs[1].ws.routing_default, Destination::default());
        let key = Key::v1("routing_default", "workspace");
        let shared = macs[1]
            .store()
            .sync_state()
            .unwrap()
            .winners()
            .get(&key)
            .and_then(|e| e.operation.body.clone())
            .map(|b| String::from_utf8(b).unwrap());
        assert_eq!(shared, None, "pinned {pinned} bound {bound}");
    }
}

#[test]
fn outage_rule_destination_and_remote_condition_both_arrive() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let current = Destination::Space(SpaceTarget::MostRecent);
    let ops = macs[0].ws.add_rule(rule("r", current.clone())).unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    m.reopen(false);
    let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(m.ws.edit_rule(rule("r", trip())).unwrap());
    ops.extend(m.ws.delete_space("trip").unwrap());
    m.write(ops);
    m.reopen(true);
    let mut remote = rule("r", current);
    remote.conditions[0].text = "theirs.test".into();
    let ops = macs[1].ws.edit_rule(remote.clone()).unwrap();
    macs[1].write(ops);
    assert!(world.push(&mut macs[1]).unwrap());
    world.settle(&mut macs).unwrap();
    remote.destination = trip();
    for m in macs {
        assert_eq!(m.ws.routing_rules["r"].rule, remote);
    }
}

fn signed_change(world: &World, m: &Mac, ops: Vec<Operation>) -> Sealed {
    let state = m.store().sync_state().unwrap();
    seal(
        &state,
        &world.epoch,
        &A,
        ops,
        state.high_water().millis.max(now()) + 1,
    )
}

fn create(kind: &str, id: &str, body: Body) -> Operation {
    Operation {
        key: Key::v1(kind, id),
        verb: Verb::Create,
        body: Some(serde_json::to_vec(&body).unwrap()),
    }
}

#[test]
fn deleted_little_window_destination_is_accepted_but_never_opened() {
    use records::Target;
    for bound in [true, false] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        second_profile(&mut macs[0]);
        let profile = hex(&macs[0].ws.logical_profile_id("Profile 1").unwrap().0);
        if bound {
            let (a, b) = macs.split_at_mut(1);
            bind(&mut b[0], &a[0]);
        }
        legacy_receive(&mut world, &mut macs);
        let target = Target::LittleWindow {
            profile: profile.clone(),
        };
        let log = signed_change(
            &world,
            &macs[0],
            vec![
                create("profile_deletion", &profile, Body::ProfileDeletion(true)),
                create(
                    "routing_default",
                    "workspace",
                    Body::RoutingDefault(target.clone()),
                ),
                create(
                    "routing_rule",
                    "r",
                    Body::RoutingRule(records::RuleBody {
                        profile: hex(&PROFILE.0),
                        order: "V".into(),
                        conditions: rule("r", trip()).conditions,
                        destination: target,
                    }),
                ),
            ],
        );
        let ws = macs[1]
            .store()
            .receive_sync(world.epoch.clone(), log.header.name, log.raw, now() + 1)
            .unwrap();
        assert!(ws.routing().rules.is_empty());
        assert_eq!(
            ws.routing().default,
            if bound {
                Destination::Space(SpaceTarget::MostRecent)
            } else {
                Destination::default()
            }
        );
        assert!(
            macs[1]
                .store()
                .sync_state()
                .unwrap()
                .winners()
                .contains_key(&Key::v1("routing_rule", "r"))
        );
    }
}

#[test]
fn invalid_destinations_and_live_items_with_a_deleted_owner_are_rejected() {
    use records::{ItemState, Target};
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let state = macs[1].store().sync_state().unwrap();
    let profile = hex(&[99; 16]);
    let reject = |ops| {
        let log = signed_change(&world, &macs[0], ops);
        let opened = world.epoch.open(&log.raw, &log.header.name).unwrap();
        assert!(
            state
                .clone()
                .admit(&world.epoch, opened, now() + 1)
                .is_err()
        );
    };
    for target in [
        Target::Space { id: String::new() },
        Target::LittleWindow {
            profile: "bad".into(),
        },
        Target::LittleWindow {
            profile: profile.clone(),
        },
    ] {
        reject(vec![create(
            "routing_default",
            "workspace",
            Body::RoutingDefault(target),
        )]);
    }
    let mut item: records::ItemBody = serde_json::from_value(item_body(&macs[0], &tab)).unwrap();
    let owner = hex(&PROFILE.0);
    let t = state.high_water().millis.max(now()) + 1;
    item.membership.hlc = Hlc {
        node: hex(&device(&A)),
        millis: t,
        counter: 0,
    };
    let accepted = |ops| {
        let log = seal(&state, &world.epoch, &A, ops, t);
        let opened = world.epoch.open(&log.raw, &log.header.name).unwrap();
        state.clone().admit(&world.epoch, opened, t).is_ok()
    };
    let deleted = create("profile_deletion", &owner, Body::ProfileDeletion(true));
    let tab = create("item", "another", Body::Item(item.clone()));
    assert!(accepted(vec![tab.clone()]));
    assert!(!accepted(vec![deleted.clone(), tab]));
    item.state = ItemState::Archived;
    item.archived_at = Some(0);
    assert!(!accepted(vec![
        deleted.clone(),
        create("item", "attached", Body::Item(item.clone()))
    ]));
    item.membership.parent = None;
    assert!(accepted(vec![
        deleted,
        create("item", "archive", Body::Item(item.clone()))
    ]));
    item.profile = profile;
    assert!(!accepted(vec![create("item", "unknown", Body::Item(item))]));
}

#[test]
fn new_space_and_rule_of_a_retired_owner_are_skipped_but_the_tab_arrives() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let p = second_profile(&mut macs[0]);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    m.reopen(false);
    work_space(m);
    let mut r = rule("own", Destination::Space(SpaceTarget::MostRecent));
    r.profile = p;
    let mut ops = m.ws.add_rule(r).unwrap();
    ops.extend(m.ws.create_tab("w", "https://keep.test").unwrap());
    let id = m.ws.selected("w").unwrap().to_owned();
    let owner = m.ws.logical_profile_id("Profile 1").unwrap();
    ops.push(Op::Put(Record::RetiredProfile(owner)));
    m.write(ops);
    m.reopen(true);
    let ops = m.ws.set_section_collapsed("home", true).unwrap();
    m.write(ops);
    assert!(world.push(m).unwrap());
    world.settle(&mut macs).unwrap();
    let shared = macs[1].store().sync_state().unwrap().winners();
    assert!(!shared.contains_key(&Key::v1("space", "work")));
    assert!(!shared.contains_key(&Key::v1("routing_rule", "own")));
    assert!(macs[1].ws.is_archived(&id));
    assert_eq!(macs[1].ws.items[&id].profile_id, Some(owner));
    assert!(macs[0].ws.routing().rules.is_empty());
}

#[test]
fn repeated_writes_do_not_duplicate_a_detached_archive_before_send() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    let mut ops = m.ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(m.ws.create_tab("w", "https://archive.test").unwrap());
    let tab = m.ws.selected("w").unwrap().to_owned();
    ops.extend(m.ws.add_rule(rule("r", trip())).unwrap());
    ops.extend(m.ws.delete_space("trip").unwrap());
    m.write(ops);
    for i in 0..5 {
        m.reopen(true);
        let ops = m.ws.set_section_collapsed("home", i % 2 == 0).unwrap();
        m.write(ops);
        assert_eq!(m.store().sync_pending().unwrap().queued, 1);
    }
    assert!(world.push(m).unwrap());
    world.settle(&mut macs).unwrap();
    assert_eq!(
        item_body(&macs[1], &tab)["membership"]["previous_parent"],
        "trip:today"
    );
}

#[test]
fn restoring_an_item_without_a_new_minute_includes_its_existing_activity() {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let live = macs[0].ws.items[&tab].clone();
    let ops = macs[0].ws.archive_item(&tab).unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    macs[0].write(vec![Op::Put(Record::Item(live))]);
    assert!(world.push(&mut macs[0]).unwrap());
    let log = world.logs.last().unwrap();
    let opened = world.epoch.open(&log.raw, &log.header.name).unwrap();
    let batch = macs[0]
        .store()
        .sync_state()
        .unwrap()
        .admit(&world.epoch, opened, now())
        .unwrap()
        .unwrap();
    assert!(
        batch
            .log
            .operations
            .iter()
            .any(|op| op.key == Key::v1("last_selected", &tab))
    );
}

#[test]
fn restoring_before_first_install_brings_back_both_panes() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    second_profile(m);
    work_space(m);
    let (left, right, split) = make_pair(m, SplitSide::Right);
    remove_profile(m);
    m.reopen(true);
    let ops =
        m.ws.restore_item_in_profile("w", &split, Some("Default"))
            .unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for mac in macs {
        for id in [&left, &right] {
            assert!(!mac.ws.is_archived(id));
            assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&split));
        }
    }
}

fn make_pair(m: &mut Mac, side: SplitSide) -> (String, String, String) {
    let mut ops = m.ws.create_tab("w", "https://left.test").unwrap();
    let left = m.ws.selected("w").unwrap().to_owned();
    ops.extend(m.ws.create_tab("w", "https://right.test").unwrap());
    let right = m.ws.selected("w").unwrap().to_owned();
    let (split, change) = m.ws.make_split(&right, &left, side).unwrap();
    ops.extend(split);
    m.write(ops);
    (left, right, change.split)
}

#[test]
fn deleting_the_space_of_a_new_split_keeps_both_tabs_and_later_writes() {
    for shared in [true, false] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        if !shared {
            macs[0].reopen(false);
        }
        let ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
        macs[0].write(ops);
        if shared {
            world.settle(&mut macs).unwrap();
            macs[0].reopen(false);
        }
        let m = &mut macs[0];
        let (left, right, split) = make_pair(m, SplitSide::Right);
        let ops = m.ws.delete_space("trip").unwrap();
        m.write(ops);
        m.reopen(true);
        let ops = m.ws.set_theme(Theme::Dark);
        m.write(ops);
        assert!(world.push(m).unwrap());
        world.settle(&mut macs).unwrap();
        let peer = &mut macs[1];
        assert_eq!(peer.ws.settings.theme, Theme::Dark);
        let mut view = peer.ws.clone();
        view.repair_tree();
        let rows: Vec<_> = view
            .archive()
            .into_iter()
            .filter(|row| view.archive_visible_in(&row.id, Some(&Profile::Default)))
            .collect();
        assert_eq!(SidebarTree::new(&view).archived_members(&split).len(), 2);
        assert!(rows.iter().any(|i| i.id == split));
        for id in [&left, &right] {
            assert!(!rows.iter().any(|i| &i.id == id));
        }
        let ops = peer.ws.restore_item("w", &split).unwrap();
        peer.write(ops);
        assert_eq!(peer.ws.children(&split).len(), 2);
        world.settle(&mut macs).unwrap();
        for mac in &macs {
            for (id, url) in [(&left, "https://left.test"), (&right, "https://right.test")] {
                assert!(!mac.ws.is_archived(id));
                assert_eq!(item_body(mac, id)["kind"]["url"], url);
            }
        }
    }
}

#[test]
fn archived_rename_preserves_the_other_devices_restore() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let mut ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
    ops.extend(macs[0].ws.create_tab("w", "https://trip.test").unwrap());
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let ops = macs[0].ws.delete_space("trip").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    macs[1].reopen(false);
    let ops = macs[1].ws.rename_tab(&tab, "Mine").unwrap();
    macs[1].write(ops);
    let ops = macs[0].ws.restore_item("w", &tab).unwrap();
    macs[0].write(ops);
    world.push(&mut macs[0]).unwrap();
    macs[1].reopen(true);
    world.settle(&mut macs).unwrap();
    for m in &macs {
        assert_eq!(item_body(m, &tab)["title"], "Mine");
        assert_eq!(item_body(m, &tab)["membership"]["parent"], "home:today");
    }
}

fn shared_work_tab(world: &mut World, macs: &mut Vec<Mac>) -> String {
    home(world, macs);
    second_profile(&mut macs[0]);
    work_space(&mut macs[0]);
    let ops = macs[0].ws.create_tab("w", "https://work.test").unwrap();
    let tab = macs[0].ws.selected("w").unwrap().to_owned();
    macs[0].write(ops);
    let (a, b) = macs.split_at_mut(1);
    bind(&mut b[0], &a[0]);
    world.settle(macs).unwrap();
    tab
}

#[test]
fn pending_retired_tab_rename_does_not_reattach_it() {
    let (mut world, mut macs) = World::new(2);
    let tab = shared_work_tab(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    remove_profile(m);
    m.reopen(true);
    let ops = m.ws.set_theme(Theme::Dark);
    m.write(ops);
    let ops = m.ws.rename_tab(&tab, "Mine").unwrap();
    m.write(ops);
    assert_eq!(last_item_edit(m, &tab).fields, ["title"]);
    world.settle(&mut macs).unwrap();
    assert_eq!(item_body(&macs[1], &tab)["title"], "Mine");
    assert!(macs[1].ws.is_archived(&tab));
}

#[test]
fn settled_restore_uses_the_actual_archived_parent_as_its_base() {
    let (mut world, mut macs) = World::new(2);
    let tab = shared_work_tab(&mut world, &mut macs);
    remove_profile(&mut macs[0]);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    assert_eq!(m.store().sync_pending().unwrap().queued, 0);
    let base = item_body(m, &tab);
    assert_eq!(base["membership"]["parent"], "work:today");
    let ops =
        m.ws.restore_item_in_profile("w", &tab, Some("Default"))
            .unwrap();
    m.write(ops);
    let edit = last_item_edit(m, &tab);
    let before: serde_json::Value = serde_json::from_slice(edit.before.as_ref().unwrap()).unwrap();
    assert_eq!(before["membership"]["parent"], base["membership"]["parent"]);
}

fn last_edits(m: &Mac) -> Vec<records::Edit> {
    let db = rusqlite::Connection::open(&m.path).unwrap();
    let raw: Vec<u8> = db
        .query_row(
            "SELECT intent FROM sync_outbox ORDER BY ordinal DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    serde_json::from_slice(&raw).unwrap()
}

fn last_item_edit(m: &Mac, tab: &str) -> records::Edit {
    last_edits(m)
        .into_iter()
        .find(|e| e.key == Key::v1("item", tab))
        .unwrap()
}

#[test]
fn missing_clock_caps_activity_at_seal_without_a_new_sample() {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let m = &mut macs[0];
    *pins(&m.path).reading.lock().unwrap() = None;
    m.write(vec![Op::Put(Record::LastSelected {
        item: tab.clone(),
        at: now() + 365 * 86_400_000,
    })]);
    let start = now() / 60_000;
    assert!(world.push(m).unwrap());
    world.settle(&mut macs).unwrap();
    let winners = macs[1].store().sync_state().unwrap().winners();
    let raw = winners[&Key::v1("last_selected", &tab)]
        .operation
        .body
        .as_ref()
        .unwrap();
    let minute: u64 = serde_json::from_slice(raw).unwrap();
    assert!((start..=now() / 60_000).contains(&minute));
}

#[test]
fn moving_a_visible_rule_skips_retired_destinations() {
    let (mut world, mut macs) = World::new(2);
    shared_work_tab(&mut world, &mut macs);
    let m = &mut macs[1];
    let mut ops =
        m.ws.add_rule(rule(
            "hidden",
            Destination::LittleWindow(Profile::from_directory("Profile 7")),
        ))
        .unwrap();
    for id in ["first", "second"] {
        ops.extend(
            m.ws.add_rule(rule(id, Destination::Space(SpaceTarget::MostRecent)))
                .unwrap(),
        );
    }
    m.write(ops);
    world.push(m).unwrap();
    remove_profile(&mut macs[0]);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[1];
    assert!(m.ws.routing_rules.contains_key("hidden"));
    let ops = m.ws.move_rule("first", 1).unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for m in &macs {
        let ids: Vec<_> = m.ws.routing().rules.into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["second", "first"]);
    }
}

#[test]
fn signed_rule_cannot_target_an_existing_space_of_another_profile() {
    let (mut world, mut macs) = World::new(2);
    shared_work_tab(&mut world, &mut macs);
    for id in ["home", "work"] {
        let body = Body::RoutingRule(records::RuleBody {
            profile: hex(&PROFILE.0),
            order: "V".into(),
            conditions: rule("r", trip()).conditions,
            destination: records::Target::Space { id: id.into() },
        });
        let log = signed_change(&world, &macs[0], vec![create("routing_rule", "r", body)]);
        let opened = world.epoch.open(&log.raw, &log.header.name).unwrap();
        let mut state = macs[1].store().sync_state().unwrap();
        assert_eq!(
            state.admit(&world.epoch, opened, now() + 1).is_ok(),
            id == "home"
        );
    }
}

fn disconnected_split(m: &mut Mac, delete_space: bool) -> (String, String, String) {
    m.reopen(false);
    if delete_space {
        let ops = m.ws.create_space("w", "Trip", "trip").unwrap();
        m.write(ops);
    }
    let pair = make_pair(m, SplitSide::Right);
    let ops = if delete_space {
        m.ws.delete_space("trip").unwrap()
    } else {
        let pinned = m.ws.spaces[0].pinned.clone();
        let mut ops =
            m.ws.create_folder("f", "Folder", &pinned, 0, std::slice::from_ref(&pair.2))
                .unwrap();
        ops.extend(m.ws.archive_item(&pair.2).unwrap());
        ops.extend(m.ws.delete_folder("f").unwrap());
        ops
    };
    m.write(ops);
    m.reopen(true);
    pair
}

#[test]
fn restoring_before_install_keeps_both_panes_after_space_or_folder_deletion() {
    for delete_space in [true, false] {
        for moment in ["first write", "after recovery", "after seal"] {
            let (mut world, mut macs) = World::new(2);
            home(&mut world, &mut macs);
            let m = &mut macs[0];
            let (left, right, split) = disconnected_split(m, delete_space);
            if moment != "first write" {
                let ops = m.ws.set_theme(Theme::Dark);
                m.write(ops);
            }
            if moment == "after seal" {
                assert!(world.push(m).unwrap());
            }
            let ops = m.ws.restore_item("w", &split).unwrap();
            m.write(ops);
            for id in [&left, &right] {
                assert!(!m.ws.is_archived(id));
            }
            world.settle(&mut macs).unwrap();
            for mac in &macs {
                for id in [&left, &right] {
                    assert!(
                        !mac.ws.is_archived(id),
                        "space deleted {delete_space}, {moment}"
                    );
                    assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&split));
                }
                assert_eq!(mac.store().sync_pending().unwrap(), Default::default());
            }
        }
    }
}

#[test]
fn rename_between_recovery_and_restore_only_edits_the_title_once() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    let (left, _, split) = disconnected_split(m, true);
    let ops = m.ws.rename_tab(&left, "Renamed").unwrap();
    m.write(ops);
    assert_eq!(last_item_edit(m, &left).fields, ["title"]);
    let ops = m.ws.restore_item("w", &split).unwrap();
    m.write(ops);
    assert!(
        !last_edits(m)
            .iter()
            .any(|edit| edit.key == Key::v1("item", &left))
    );
    let ops = m.ws.archive_item(&split).unwrap();
    m.write(ops);
    let ops = m.ws.restore_item("w", &split).unwrap();
    m.write(ops);
    assert!(
        !last_edits(m)
            .iter()
            .any(|edit| edit.key == Key::v1("item", &left))
    );
    world.settle(&mut macs).unwrap();
    assert_eq!(item_body(&macs[1], &left)["title"], "Renamed");
    assert!(!macs[1].ws.is_archived(&left));
}

#[test]
fn deleting_a_detached_split_before_install_deletes_both_tabs() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    let (left, right, split) = disconnected_split(m, true);
    let today = m.ws.spaces[0].today.clone();
    assert!(m.ws.move_item(&left, &today, 0, false).is_err());
    assert!(m.ws.make_split(&left, &right, SplitSide::Right).is_err());
    let ops = m.ws.delete_archive_item(&split).unwrap();
    m.write(ops);
    let ops = m.ws.set_theme(Theme::Light);
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        for id in [&left, &right, &split] {
            assert!(!mac.ws.items.contains_key(id));
        }
        assert_eq!(mac.ws.settings.theme, Theme::Light);
    }
}

#[test]
fn recovered_folder_keeps_the_shared_pinned_root_when_its_space_is_deleted() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let ops = macs[0].ws.create_space("w", "Trip", "trip").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    m.reopen(false);
    let root =
        m.ws.spaces
            .iter()
            .find(|s| s.id == "trip")
            .unwrap()
            .pinned
            .clone();
    let mut ops = m.ws.create_folder("f", "Folder", &root, 0, &[]).unwrap();
    ops.extend(m.ws.delete_space("trip").unwrap());
    m.write(ops);
    m.reopen(true);
    world.settle(&mut macs).unwrap();
    assert_eq!(item_body(&macs[1], "f")["membership"]["parent"], root);
}

#[test]
fn a_broken_parent_chain_is_repaired_before_sealing() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    m.reopen(false);
    let (left, right, split) = make_pair(m, SplitSide::Right);
    let pinned = m.ws.spaces[0].pinned.clone();
    let mut ops =
        m.ws.create_folder("f", "Folder", &pinned, 0, std::slice::from_ref(&split))
            .unwrap();
    ops.push(Op::Delete(Kind::Item, "f".into()));
    m.write(ops);
    m.reopen(true);
    let ops = m.ws.set_theme(Theme::Dark);
    m.write(ops);
    assert!(world.push(m).unwrap());
    world.settle(&mut macs).unwrap();
    for id in [&left, &right] {
        assert!(!macs[1].ws.is_archived(id));
        assert_eq!(item_body(&macs[1], id)["membership"]["parent"], split);
    }
    assert_eq!(
        item_body(&macs[1], &split)["membership"]["parent"],
        "home:today"
    );
    assert_eq!(macs[1].ws.settings.theme, Theme::Dark);
}

#[test]
fn restoring_during_a_second_outage_keeps_the_edited_pane_in_the_split() {
    for delete_space in [true, false] {
        let (mut world, mut macs) = World::new(2);
        home(&mut world, &mut macs);
        let m = &mut macs[0];
        let (left, right, split) = disconnected_split(m, delete_space);
        let ops = m.ws.rename_tab(&left, "Left").unwrap();
        m.write(ops);
        let ops = m.ws.set_tab_url(&right, "https://edited.test").unwrap();
        m.write(ops);
        m.reopen(false);
        let ops = m.ws.restore_item("w", &split).unwrap();
        m.write(ops);
        m.reopen(true);
        world.settle(&mut macs).unwrap();
        for mac in &macs {
            for id in [&left, &right] {
                assert!(!mac.ws.is_archived(id));
                assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&split));
            }
            assert_eq!(item_body(mac, &left)["title"], "Left");
            assert_eq!(item_body(mac, &right)["kind"]["url"], "https://edited.test");
            assert_eq!(mac.store().sync_pending().unwrap(), Default::default());
        }
    }
}

#[test]
fn unsent_pane_returns_with_a_shared_split_restored_to_another_profile() {
    let (mut world, mut macs) = World::new(2);
    shared_work_tab(&mut world, &mut macs);
    let m = &mut macs[0];
    let ops = m.ws.show_space("w", "work").unwrap();
    m.write(ops);
    let (left, right, split) = make_pair(m, SplitSide::Left);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    let ops = m.ws.create_tab("w", "https://added.test").unwrap();
    let added = m.ws.selected("w").unwrap().to_owned();
    m.write(ops);
    let (ops, change) = m.ws.make_split(&added, &left, SplitSide::Left).unwrap();
    assert_eq!(change.split, split);
    m.write(ops);
    remove_profile(m);
    m.reopen(true);
    let ops =
        m.ws.restore_item_in_profile("w", &split, Some("Default"))
            .unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    for mac in &macs {
        for id in [&added, &left, &right] {
            assert!(!mac.ws.is_archived(id));
            assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&split));
            assert_eq!(mac.ws.items[id].profile_id, Some(PROFILE));
        }
        assert_eq!(mac.store().sync_pending().unwrap(), Default::default());
    }
}

fn retry_with_peer_edit(restart_after: usize, sent: bool, later: bool, change_url: bool) {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let restart = |m: &mut Mac, step| {
        if restart_after == step {
            m.reopen(true)
        }
    };
    let edit = |m: &mut Mac, url: bool| {
        let ops = if url {
            m.ws.set_tab_url(&tab, "https://new.test")
        } else {
            m.ws.rename_tab(&tab, "New")
        };
        m.write(ops.unwrap());
    };
    let (a, b) = macs.split_at_mut(1);
    let (a, b) = (&mut a[0], &mut b[0]);
    edit(a, change_url);
    restart(a, 0);
    let failed = a
        .store()
        .seal_sync(world.epoch.clone(), Zeroizing::new(a.seed), now())
        .unwrap()
        .unwrap();
    if sent {
        a.store().sync_mark_sent(failed.header.name).unwrap();
    }
    restart(a, 1);
    edit(b, !change_url);
    let peer = b
        .store()
        .seal_sync(world.epoch.clone(), Zeroizing::new(b.seed), now() + 1000)
        .unwrap()
        .unwrap();
    b.store().sync_mark_sent(peer.header.name).unwrap();
    world.logs.push(peer);
    restart(a, 2);
    if later {
        let ops = a.ws.rename_tab(&tab, "Later").unwrap();
        a.write(ops);
    }
    world.install(a).unwrap();
    restart(a, 3);
    let pending = a.store().sync_pending().unwrap();
    let ops = a.ws.set_section_collapsed("home", true).unwrap();
    a.write(ops);
    assert_eq!(a.store().sync_pending().unwrap(), pending);
    assert!(world.push(a).unwrap());
    assert_eq!(world.logs.last().unwrap().raw, failed.raw);
    restart(a, 4);
    a.store()
        .sync_mark_acknowledged(failed.header.name)
        .unwrap();
    restart(a, 5);
    let ops = a.ws.set_theme(Theme::Dark);
    a.write(ops);
    let queued = a.store().sync_pending().unwrap().queued;
    world.settle(&mut macs).unwrap();
    for m in &macs {
        let body = item_body(m, &tab);
        assert_eq!(body["kind"]["url"], "https://new.test");
        assert_eq!(
            body["title"].as_str(),
            Some(if later { "Later" } else { "New" })
        );
        assert_eq!(m.ws.settings.theme, Theme::Dark);
        assert_eq!(m.store().sync_pending().unwrap(), Default::default());
    }
    assert_eq!(
        queued,
        pending.queued + 1,
        "restart after step {restart_after}"
    );
}

#[test]
fn restart_after_unanswered_upload_does_not_queue_a_reversal() {
    for sent in [false, true] {
        retry_with_peer_edit(3, sent, false, true);
    }
}

#[test]
fn restart_after_retry_preserves_the_peers_url_until_confirmation() {
    for later in [false, true] {
        retry_with_peer_edit(5, true, later, false);
    }
}

#[test]
fn nested_archive_keeps_splits_and_panes_even_after_an_outage() {
    for outage in [false, true] {
        for retired in [false, true] {
            let (mut world, mut macs) = World::new(2);
            home(&mut world, &mut macs);
            second_profile(&mut macs[0]);
            let (a, b) = macs.split_at_mut(1);
            bind(&mut b[0], &a[0]);
            world.settle(&mut macs).unwrap();
            let m = &mut macs[0];
            if outage {
                m.reopen(false);
            }
            work_space(m);
            let pinned =
                m.ws.spaces
                    .iter()
                    .find(|s| s.id == "work")
                    .unwrap()
                    .pinned
                    .clone();
            let ops =
                m.ws.create_folder("parent", "Parent", &pinned, 0, &[])
                    .unwrap();
            m.write(ops);
            let (left, right, outer) = make_pair(m, SplitSide::Right);
            let (first, last, inner) = make_pair(m, SplitSide::Left);
            let mut nested = m.ws.items[&inner].clone();
            nested.membership.parent = Some(outer.clone());
            let op = Op::Put(Record::Item(nested));
            m.ws.apply(&op);
            let mut ops = vec![op];
            ops.extend(m.ws.rename_tab(&first, "Custom").unwrap());
            ops.extend(m.ws.move_item(&outer, "parent", 0, false).unwrap());
            ops.extend(m.ws.archive_item(&outer).unwrap());
            m.write(ops);
            if retired {
                remove_profile(m);
            } else {
                let ops = m.ws.delete_space("work").unwrap();
                m.write(ops);
            }
            m.reopen(true);
            let original = m.ws.clone();
            assert_eq!(
                original.items[&first].membership.parent.as_ref(),
                Some(&inner)
            );
            world.settle(&mut macs).unwrap();
            let archive = |ws: &Workspace| {
                ws.archive()
                    .into_iter()
                    .map(|i| (i.id.clone(), i.lifecycle_changed_at))
                    .collect::<Vec<_>>()
            };
            assert_eq!(archive(&macs[0].ws), archive(&macs[1].ws));
            {
                for mac in &macs {
                    assert!(mac.ws.archive().iter().any(|row| row.id == outer));
                    for id in [&first, &last, &left, &right, &inner] {
                        let item = &mac.ws.items[id];
                        assert!(mac.ws.is_archived(id));
                        assert_eq!(item.membership.parent, original.items[id].membership.parent);
                        assert_eq!(item.membership.order, original.items[id].membership.order);
                        assert_eq!(item.title, original.items[id].title);
                        assert_eq!(item.kind, original.items[id].kind);
                    }
                }
            }
            if !retired {
                let ops = macs[0]
                    .ws
                    .create_space_in_profile_ops("Return", "return", "Profile 1")
                    .unwrap();
                for op in &ops {
                    macs[0].ws.apply(op);
                }
                macs[0].write(ops);
                world.settle(&mut macs).unwrap();
            }
            let ops = macs[0]
                .ws
                .restore_item_in_profile("w", &outer, retired.then_some("Default"))
                .unwrap();
            macs[0].write(ops);
            world.settle(&mut macs).unwrap();
            for mac in &macs {
                for id in [&first, &last, &left, &right, &inner] {
                    assert!(!mac.ws.is_archived(id));
                    assert_eq!(mac.ws.items[id].profile_id, mac.ws.items[&outer].profile_id);
                    assert_eq!(
                        mac.ws.items[id].membership.parent,
                        original.items[id].membership.parent
                    );
                }
            }
        }
    }
}

#[test]
fn an_unbound_peer_keeps_the_owners_archived_split() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    second_profile(m);
    work_space(m);
    let (left, right, split) = make_pair(m, SplitSide::Right);
    let ops = m.ws.archive_item(&split).unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    macs[1].reopen(true);
    let ops = macs[1].ws.set_theme(Theme::Light);
    macs[1].write(ops);
    world.settle(&mut macs).unwrap();
    for mac in macs {
        for pane in [&left, &right] {
            assert_eq!(item_body(&mac, pane)["membership"]["parent"], split);
        }
    }
}

#[test]
fn a_split_created_inside_a_folder_can_be_sent_after_retirement() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let m = &mut macs[0];
    second_profile(m);
    work_space(m);
    let pinned =
        m.ws.spaces
            .iter()
            .find(|s| s.id == "work")
            .unwrap()
            .pinned
            .clone();
    let ops =
        m.ws.create_folder("parent", "Parent", &pinned, 0, &[])
            .unwrap();
    m.write(ops);
    let mut tabs = Vec::new();
    for url in ["https://one.test", "https://two.test"] {
        let mut ops = m.ws.create_tab("w", url).unwrap();
        let id = m.ws.selected("w").unwrap().to_owned();
        ops.extend(m.ws.move_item(&id, "parent", 0, false).unwrap());
        m.write(ops);
        tabs.push(id);
    }
    let (ops, change) =
        m.ws.make_split(&tabs[0], &tabs[1], SplitSide::Right)
            .unwrap();
    m.write(ops);
    remove_profile(m);
    m.reopen(true);
    world.settle(&mut macs).unwrap();
    assert_archive(&macs, &tabs[0]);
    for mac in &macs {
        for id in &tabs {
            assert!(mac.ws.is_archived(id));
            assert_eq!(mac.ws.items[id].membership.parent.as_ref(), Some(&change.split));
        }
    }
}

#[test]
fn moving_between_tied_spaces_converges_on_both_macs() {
    for reverse in [false, true] {
        let (mut world, mut macs) = World::new(2);
        for (mac, id) in macs.iter_mut().zip(["a", "b"]) {
            let ops = mac.ws.create_space("w", id, id).unwrap();
            mac.write(ops);
        }
        let ops = macs[0].ws.create_space("w", "Third", "third").unwrap();
        macs[0].write(ops);
        if reverse {
            macs.reverse();
        }
        world.settle(&mut macs).unwrap();
        for mac in &mut macs {
            mac.reopen(true);
        }
        let spaces = &macs[1].ws.spaces;
        assert_eq!(spaces[0].order, spaces[1].order);
        let ops = macs[1].ws.move_space("third", 1).unwrap();
        macs[1].write(ops);
        world.settle(&mut macs).unwrap();
        for mac in macs {
            assert_eq!(
                mac.ws
                    .spaces
                    .iter()
                    .map(|s| s.id.as_str())
                    .collect::<Vec<_>>(),
                ["a", "third", "b"]
            );
        }
    }
}

#[test]
fn concurrent_moves_into_reopened_ties_keep_the_winning_position() {
    for (destinations, next, final_order) in [
        ([1, 2], 4, ["a", "b", "c", "d", "z", "e"]),
        ([4, 3], 1, ["a", "z", "b", "c", "d", "e"]),
    ] {
        for reverse in [false, true] {
            let (mut world, mut macs) = World::new(2);
            let m = &mut macs[0];
            let mut ops = Vec::new();
            for id in ["a", "b", "c", "d", "e", "z"] {
                ops.extend(m.ws.create_space("w", id, id).unwrap());
                let mut space = m.ws.spaces.last().unwrap().clone();
                if id != "z" {
                    space.order = "V".into();
                }
                let op = Op::Put(Record::Space(space));
                m.ws.apply(&op);
                ops.push(op);
            }
            m.write(ops);
            world.settle(&mut macs).unwrap();
            for (m, index) in macs.iter_mut().zip(destinations) {
                m.reopen(true);
                let ops = m.ws.move_space("z", index).unwrap();
                m.write(ops);
            }
            for index in if reverse { [1, 0] } else { [0, 1] } {
                assert!(world.push(&mut macs[index]).unwrap());
            }
            world.settle(&mut macs).unwrap();
            let winner = macs[0].store().sync_state().unwrap().frontiers()
                [&Key::v1("space_order", "z")]
                .iter()
                .max_by_key(|e| (e.clock, e.dot.seq))
                .unwrap()
                .dot
                .device;
            let mut expected = vec!["a", "b", "c", "d", "e"];
            expected.insert(
                if winner == device(&A) {
                    destinations[0]
                } else {
                    destinations[1]
                },
                "z",
            );
            for m in &macs {
                assert_eq!(
                    m.ws.spaces
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>(),
                    expected
                );
            }
            let ops = macs[1].ws.move_space("z", next).unwrap();
            macs[1].write(ops);
            world.settle(&mut macs).unwrap();
            for m in &macs {
                assert_eq!(
                    m.ws.spaces
                        .iter()
                        .map(|s| s.id.as_str())
                        .collect::<Vec<_>>(),
                    final_order
                );
            }
        }
    }
}

fn archive_content(m: &mut Mac, split: bool) -> String {
    if split {
        return make_pair(m, SplitSide::Right).0;
    }
    let pinned =
        m.ws.spaces
            .iter()
            .find(|s| s.id == "work")
            .unwrap()
            .pinned
            .clone();
    let mut ops = m.ws.create_tab("w", "https://folder.test").unwrap();
    let tab = m.ws.selected("w").unwrap().to_owned();
    ops.extend(
        m.ws.create_folder("folder", "Folder", &pinned, 0, std::slice::from_ref(&tab))
            .unwrap(),
    );
    m.write(ops);
    tab
}

fn assert_archive(macs: &[Mac], tab: &str) {
    let archive = |m: &Mac| {
        m.ws.archive()
            .into_iter()
            .map(|i| (i.id.clone(), i.lifecycle_changed_at))
            .collect::<Vec<_>>()
    };
    assert_eq!(archive(&macs[0]), archive(&macs[1]));
    for m in macs {
        assert!(m.ws.is_archived(tab));
    }
}

fn archive_pair(split: bool) -> (World, Vec<Mac>, String) {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    second_profile(&mut macs[0]);
    let (a, b) = macs.split_at_mut(1);
    bind(&mut b[0], &a[0]);
    world.settle(&mut macs).unwrap();
    work_space(&mut macs[0]);
    let tab = archive_content(&mut macs[0], split);
    world.settle(&mut macs).unwrap();
    (world, macs, tab)
}

fn other_space(m: &mut Mac) {
    let ops =
        m.ws.create_space_in_profile_ops("Other", "other", "Profile 7")
            .unwrap();
    for op in &ops {
        m.ws.apply(op);
    }
    m.write(ops);
}

#[test]
fn concurrent_space_deletions_keep_sending() {
    for split in [false, true] {
        for first in [1, 0] {
            for restart in [false, true] {
                let (mut world, mut macs, tab) = archive_pair(split);
                other_space(&mut macs[1]);
                world.settle(&mut macs).unwrap();
                for (m, id) in macs.iter_mut().zip(["work", "other"]) {
                    let ops = m.ws.delete_space(id).unwrap();
                    m.write(ops);
                }
                assert!(world.push(&mut macs[first]).unwrap());
                if restart {
                    macs[1 - first].reopen(true);
                }
                world.settle(&mut macs).unwrap();
                assert_archive(&macs, &tab);
            }
        }
    }
}

#[test]
fn relaunch_before_receiving_the_other_spaces_deletion_adds_no_edit() {
    for split in [false, true] {
        let (mut world, mut macs, tab) = archive_pair(split);
        let ops = macs[0].ws.delete_space("work").unwrap();
        macs[0].write(ops);
        other_space(&mut macs[1]);
        world.settle(&mut macs).unwrap();
        let ops = macs[0].ws.delete_space("other").unwrap();
        macs[0].write(ops);
        assert!(world.push(&mut macs[0]).unwrap());
        macs[1].reopen(true);
        assert_eq!(macs[1].store().sync_pending().unwrap().queued, 0);
        world.settle(&mut macs).unwrap();
        assert_archive(&macs, &tab);
    }
}

#[test]
fn rejoining_after_deletion_does_not_question_an_unchanged_tab() {
    use ararat_core::sync::initial::{self, Choices};
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let ops = macs[0].ws.create_space("w", "Other", "other").unwrap();
    macs[0].write(ops);
    let ops = macs[0].ws.delete_space("home").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    macs[0].reopen(true);
    let remote = macs[1].store().sync_state().unwrap();
    let preview = initial::preview(GROUP, &macs[0].ws, &remote, &Choices::default()).unwrap();
    assert!(preview.conflicts.is_empty(), "{:?}", preview.conflicts);
    assert_archive(&macs, &tab);
}

#[test]
fn a_new_space_shows_its_profiles_archive_again_on_both_macs() {
    let (mut world, mut macs, tab) = archive_pair(false);
    let ops = macs[0].ws.archive_item(&tab).unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    let ops = macs[0].ws.delete_space("work").unwrap();
    macs[0].write(ops);
    world.settle(&mut macs).unwrap();
    for (m, directory) in macs.iter().zip(["Profile 1", "Profile 7"]) {
        let view = m.store().sync_archive_view(m.ws.clone()).unwrap();
        assert_eq!(view.archive_display_profile(&tab), Some(Profile::from_directory(directory)));
        assert!(view.is_regular_profile(directory));
        assert!(!view.spaces.iter().any(|space| space.profile.directory() == directory));
    }
    other_space(&mut macs[1]);
    world.settle(&mut macs).unwrap();
    for (m, directory) in macs.iter_mut().zip(["Profile 1", "Profile 7"]) {
        let mut view = m.store().sync_archive_view(m.ws.clone()).unwrap();
        view.repair_tree();
        let profile = Profile::from_directory(directory);
        assert!(view.archive().iter().any(|row| row.id == tab));
        assert!(view.archive_visible_in(&tab, Some(&profile)));
        assert!(!view.archive_visible_in(&tab, Some(&Profile::Default)));
        view.restore_item("w", &tab).unwrap();
        assert_eq!(view.shown_space("w"), Some("other"));
        assert_eq!(view.selected("w"), Some(tab.as_str()));
    }
}

#[test]
fn a_new_space_and_restart_leave_archived_items_alone() {
    for split in [false, true] {
        let (mut world, mut macs, tab) = archive_pair(split);
        let ops = macs[0].ws.delete_space("work").unwrap();
        macs[0].write(ops);
        world.settle(&mut macs).unwrap();
        other_space(&mut macs[1]);
        assert!(
            last_edits(&macs[1])
                .iter()
                .all(|edit| edit.key.kind != "item")
        );
        world.settle(&mut macs).unwrap();
        for m in &mut macs {
            m.reopen(true);
            assert_eq!(m.store().sync_pending().unwrap().queued, 0);
        }
        assert_archive(&macs, &tab);
    }
}

#[test]
fn moving_a_split_before_deleting_its_destination_updates_its_place() {
    let (mut world, mut macs, tab) = archive_pair(true);
    other_space(&mut macs[1]);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    let split = m.ws.items[&tab].membership.parent.clone().unwrap();
    let mut ops = m.ws.move_item(&split, "other:pinned", 0, false).unwrap();
    ops.extend(m.ws.delete_space("other").unwrap());
    m.write(ops);
    m.reopen(true);
    world.settle(&mut macs).unwrap();
    for m in &macs {
        assert_eq!(
            item_body(m, &split)["membership"]["previous_parent"],
            "other:pinned"
        );
    }
    assert_archive(&macs, &tab);
}

#[test]
fn both_import_the_same_arc_sidebar_after_sync() {
    for reverse in [false, true] {
        import_on_both_macs(reverse);
    }
}

fn import_on_both_macs(reverse: bool) {
    use ararat_core::import;
    let (mut world, mut macs) = World::new(2);
    let first = home(&mut world, &mut macs);
    let second = macs[0].ws.selected("w").unwrap().to_owned();
    let (source, _) = import::arc_sidebar(
        include_str!("../fixtures/arc-sidebar-synthetic.json"),
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    for mac in &mut macs {
        let mut imported = source.clone();
        imported.profile_names.remove("Default");
        for item in imported
            .items
            .values()
            .filter(|i| matches!(i.kind, ItemKind::Tab { .. }))
        {
            imported.last_selected.insert(item.id.clone(), now());
        }
        let mut ops = mac
            .ws
            .register_profile_bindings(vec!["Profile 1".into()], false)
            .unwrap();
        ops.retain(|op| !matches!(op, Op::Put(Record::ProfileName { directory, .. }) if imported.profile_names.contains_key(directory)));
        ops.extend(import::bind_imported_items(&mac.ws, &mut imported));
        ops.extend(imported.to_ops());
        mac.write(ops);
    }
    assert_ne!(
        macs[0].ws.logical_profile_id("Profile 1"),
        macs[1].ws.logical_profile_id("Profile 1")
    );
    if reverse {
        macs.reverse();
    }
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].view(), macs[1].view());
    let mut added = Vec::new();
    for mac in &mut macs {
        let mut view = mac.ws.clone();
        view.repair_tree();
        view.collapse_splits();
        assert_eq!(
            view.profile_names
                .values()
                .filter(|p| p.name == "Profile 1")
                .count(),
            2
        );
        assert_eq!(view.spaces.len(), 3);
        for tab in [&first, &second] {
            assert_eq!(view.space_of(tab).unwrap().id, "home");
            assert!(!view.is_archived(tab));
        }
        for item in source
            .items
            .values()
            .filter(|i| matches!(i.kind, ItemKind::Tab { .. }))
        {
            assert_eq!(
                view.space_of(&item.id).unwrap().id,
                source.space_of(&item.id).unwrap().id
            );
            assert!(!view.is_archived(&item.id));
        }
        let mut ops = mac.ws.show_space("w", "space-home").unwrap();
        ops.extend(mac.ws.create_tab("w", "https://after.test").unwrap());
        added.push(mac.ws.selected("w").unwrap().to_owned());
        mac.write(ops);
    }
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].view(), macs[1].view());
    for mac in &macs {
        let pending = mac.store().sync_pending().unwrap();
        assert_eq!(
            (pending.queued, pending.sealed, pending.oversized),
            (0, 0, 0)
        );
        assert!(!pending.paused);
        for tab in &added {
            assert_eq!(mac.ws.space_of(tab).unwrap().id, "space-home");
        }
    }
}

#[test]
fn missed_profiles_use_latest_names_and_keep_the_selected_tab() {
    let (mut world, mut macs) = World::new(2);
    let tab = home(&mut world, &mut macs);
    let (a, b) = macs.split_at_mut(1);
    let (a, b) = (&mut a[0], &mut b[0]);
    let ops = b.ws.select_item("w", &tab).unwrap();
    b.write(ops);
    second_profile(b);
    let local = b.ws.logical_profile_id("Profile 1").unwrap();
    let ops =
        a.ws.register_profile_bindings(vec!["Profile 1".into(), "Profile 2".into()], false)
            .unwrap();
    a.write(ops);
    world.settle(std::slice::from_mut(a)).unwrap();
    let rename = a.ws.rename_profile("Profile 2".into(), "Renamed").unwrap();
    a.write(vec![rename]);
    world.settle(std::slice::from_mut(a)).unwrap();
    world.install(b).unwrap();
    let (a, b) = (&macs[0].ws, &macs[1].ws);
    assert_eq!(b.logical_profile_id("Profile 1"), Some(local));
    assert_eq!(b.profile_directories().len(), 4);
    for (name, display) in [("Profile 1", "Profile 1"), ("Profile 2", "Renamed")] {
        let directory = b
            .bound_directory(a.logical_profile_id(name).unwrap())
            .unwrap();
        assert_ne!(directory, "Profile 1");
        assert_eq!(b.profile_display_name(directory), display);
    }
    assert_eq!(b.selected("w"), Some(tab.as_str()));
    assert_eq!(b.windows["w"].shown_space.as_deref(), Some("home"));
}

#[test]
fn failed_profile_setup_preserves_the_cut_and_sends_local_edits_after_retry() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let (a, b) = macs.split_at_mut(1);
    let (a, b) = (&mut a[0], &mut b[0]);
    let old = b.store().sync_state().unwrap().heads();
    second_profile(a);
    work_space(a);
    let id = a.ws.logical_profile_id("Profile 1").unwrap();
    world.settle(std::slice::from_mut(a)).unwrap();
    let failed =
        b.store()
            .prepare_sync_profiles(world.stage(b).unwrap(), false, |count, names, _| {
                assert_eq!(count, 1);
                assert!(names.contains(&"Default".to_owned()));
                Err(StoreError::new("disk full".into()))
            });
    assert_eq!(failed.err().unwrap().0, "disk full");
    let ops = b.ws.rename_space("home", "Queued").unwrap();
    b.write(ops);
    let abandoned = b
        .store()
        .prepare_sync_profiles(world.stage(b).unwrap(), false, |_, _, _| {
            Ok(vec!["Sync-abandoned".into()])
        })
        .unwrap();
    drop(abandoned);
    b.reopen(true);
    assert_eq!(b.store().sync_state().unwrap().heads(), old);
    assert_eq!(b.store().sync_pending().unwrap().queued, 1);
    assert_eq!(b.ws.spaces.len(), 1);
    assert_eq!(b.ws.bound_directory(id), None);
    let db = rusqlite::Connection::open(&b.path).unwrap();
    db.execute_batch("CREATE TRIGGER stop_install BEFORE INSERT ON records WHEN NEW.kind='space' AND NEW.id='work' BEGIN SELECT RAISE(ABORT,'stop'); END").unwrap();
    assert!(world.install(b).unwrap_err().0.contains("stop"));
    db.execute_batch("DROP TRIGGER stop_install").unwrap();
    b.reopen(true);
    assert_eq!(b.ws.bound_directory(id), None);
    assert_eq!(b.store().sync_state().unwrap().heads(), old);
    assert_eq!(b.store().sync_pending().unwrap().queued, 1);
    let staged = prepare(b.store(), world.stage(b).unwrap(), false);
    drop(
        b.store()
            .install_sync(world.epoch.clone(), staged, now())
            .unwrap(),
    );
    b.reopen(true);
    let directory = b.ws.bound_directory(id).unwrap().to_owned();
    assert_ne!(directory, "Sync-abandoned");
    let missing =
        b.store()
            .prepare_sync_profiles(world.stage(b).unwrap(), false, |count, _, existing| {
                assert_eq!(count, 0);
                assert_eq!(existing, [directory.clone()]);
                Err(StoreError::new("directory missing".into()))
            });
    assert_eq!(missing.err().unwrap().0, "directory missing");
    assert_eq!(
        b.ws.spaces
            .iter()
            .find(|s| s.id == "work")
            .unwrap()
            .profile
            .directory(),
        directory
    );
    let mut ops = b.ws.show_space("w", "work").unwrap();
    ops.extend(b.ws.create_tab("w", "https://from-b.test").unwrap());
    let tab = b.ws.selected("w").unwrap().to_owned();
    b.write(ops);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[1].ws.bound_directory(id), Some(directory.as_str()));
    assert_eq!(macs[0].ws.space_of(&tab).unwrap().id, "work");
    assert_eq!(
        macs[0]
            .ws
            .spaces
            .iter()
            .find(|s| s.id == "home")
            .unwrap()
            .title,
        "Queued"
    );
}

#[test]
fn deleted_before_first_receive_needs_no_directory() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    second_profile(&mut macs[0]);
    work_space(&mut macs[0]);
    let id = macs[0].ws.logical_profile_id("Profile 1").unwrap();
    world.settle(&mut macs[..1]).unwrap();
    world.logs.push(signed_change(
        &world,
        &macs[0],
        vec![create(
            "profile_deletion",
            &hex(&id.0),
            Body::ProfileDeletion(true),
        )],
    ));
    let b = &macs[1];
    let staged = b
        .store()
        .prepare_sync_profiles(world.stage(b).unwrap(), false, |_, _, _| {
            panic!("deleted profile")
        })
        .unwrap();
    let installed = b
        .store()
        .install_sync(world.epoch.clone(), staged, now())
        .unwrap();
    assert_eq!(installed.bound_directory(id), None);
    assert!(installed.retired_profiles.contains(&id));
}

#[test]
fn unchanged_heads_repair_all_old_unbound_profiles_without_reusing_a_directory() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let a = &mut macs[0];
    let ops =
        a.ws.register_profile_bindings(vec!["Profile 1".into(), "Profile 2".into()], false)
            .unwrap();
    a.write(ops);
    work_space(a);
    let ops = a.ws.create_tab("w", "https://old.test").unwrap();
    let tab = a.ws.selected("w").unwrap().to_owned();
    a.write(ops);
    legacy_receive(&mut world, &mut macs);
    let b = &mut macs[1];
    assert!(b.ws.items.contains_key(&tab));
    assert!(b.ws.space_of(&tab).is_none());
    let heads = b.store().sync_state().unwrap().heads();
    assert!(
        b.store()
            .prepare_sync_profiles(world.stage(b).unwrap(), false, |_, _, _| Ok(vec![
                "Sync-one".into()
            ]))
            .is_err()
    );
    let staged = b
        .store()
        .prepare_sync_profiles(world.stage(b).unwrap(), false, |count, _, _| {
            assert_eq!(count, 2);
            Ok(vec!["Sync-A".into(), "Sync-a".into()])
        })
        .unwrap();
    assert!(
        b.store()
            .install_sync(world.epoch.clone(), staged, now())
            .is_err()
    );
    let staged = b
        .store()
        .prepare_sync_profiles(world.stage(b).unwrap(), false, |_, _, _| {
            Ok(vec!["Sync-taken".into(), "Sync-free".into()])
        })
        .unwrap();
    let ops =
        b.ws.register_profile_bindings(vec!["sync-TAKEN".into()], false)
            .unwrap();
    b.write(ops);
    assert!(
        b.store()
            .install_sync(world.epoch.clone(), staged, now())
            .is_err()
    );
    world.install(b).unwrap();
    assert_eq!(b.store().sync_state().unwrap().heads(), heads);
    assert_eq!(b.ws.profile_directories().len(), 4);
    assert_eq!(b.ws.space_of(&tab).unwrap().id, "work");
    assert_eq!(b.store().sync_pending().unwrap().queued, 1);
}

#[test]
fn oversized_restore_waits_intact_until_one_pane_is_shortened() {
    let (mut world, mut macs) = World::new(2);
    shared_work_tab(&mut world, &mut macs);
    let m = &mut macs[0];
    let ops = m.ws.show_space("w", "work").unwrap();
    m.write(ops);
    let (left, right, split) = make_pair(m, SplitSide::Left);
    world.settle(&mut macs).unwrap();
    for id in [&left, &right] {
        let m = &mut macs[0];
        let ops = m.ws.rename_tab(id, &"x".repeat(550_000)).unwrap();
        m.write(ops);
        world.settle(&mut macs).unwrap();
    }
    remove_profile(&mut macs[0]);
    macs[0].reopen(true);
    world.settle(&mut macs).unwrap();
    let m = &mut macs[0];
    let mut ops =
        m.ws.restore_item_in_profile("w", &split, Some("Default"))
            .unwrap();
    for id in [&left, &right] {
        ops.extend(m.ws.rename_tab(id, &"y".repeat(550_000)).unwrap());
    }
    m.write(ops);
    let ops = m.ws.set_theme(Theme::Dark);
    m.write(ops);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[1].ws.settings.theme, Theme::Dark);
    assert!(macs[1].ws.is_archived(&left));
    assert!(macs[1].ws.is_archived(&right));
    let pending = macs[0].store().sync_pending().unwrap();
    assert_eq!(pending.oversized, 1);
    assert!(pending.examples[0].contains("Split too large"));
    let m = &mut macs[0];
    m.reopen(true);
    let ops = m.ws.rename_tab(&left, "Short").unwrap();
    m.write(ops);
    world.settle(&mut macs).unwrap();
    assert_eq!(macs[0].store().sync_pending().unwrap().oversized, 0);
    for m in &macs {
        for id in [&left, &right] {
            assert_eq!(m.ws.items[id].membership.parent.as_ref(), Some(&split));
            assert!(!m.ws.is_archived(id));
        }
    }
}

#[test]
fn receive_archive_before_delete_or_in_one_install() {
    for separate in [true, false] {
        for split in [false, true] {
            let (mut world, mut macs) = World::new(2);
            let first = home(&mut world, &mut macs);
            let g = &mut macs[0];
            let tab = g.ws.selected("w").unwrap().to_owned();
            let root = if split {
                let (ops, _) = g.ws.make_split(&tab, &first, SplitSide::Right).unwrap();
                g.write(ops);
                g.ws.outermost_split(&tab).unwrap()
            } else {
                tab.clone()
            };
            for window in ["w", "inactive"] {
                let ops = g.ws.select_item(window, &tab).unwrap();
                g.write(ops);
            }
            if split {
                let mut window = g.ws.windows["inactive"].clone();
                window.selected = Some(root.clone());
                g.write(vec![Op::Put(Record::Window(window))]);
            }
            world.settle(&mut macs).unwrap();
            let f = &mut macs[1];
            let ops = f.ws.archive_item(&root).unwrap();
            f.write(ops);
            world.settle(&mut macs[1..]).unwrap();
            if separate {
                let previous = macs[0].ws.windows["w"].clone();
                world.install(&mut macs[0]).unwrap();
                assert!(macs[0].ws.is_archived(&tab));
                assert_eq!(macs[0].ws.selected("w"), None);
                assert_eq!(macs[0].ws.selected("inactive"), None);
                macs[0].write(vec![Op::Put(Record::Window(previous))]);
                macs[0].reopen(true);
            }
            let f = &mut macs[1];
            let ops = f.ws.delete_archive_item(&root).unwrap();
            f.write(ops);
            world.settle(&mut macs[1..]).unwrap();
            let staged = world.stage(&macs[0]).unwrap();
            let g = &mut macs[0];
            g.reopen(true);
            g.ws = g
                .store()
                .install_sync(
                    world.epoch.clone(),
                    prepare(g.store(), staged, false),
                    now(),
                )
                .unwrap();
            world.settle(&mut macs).unwrap();
            for mac in &macs {
                let tabs: Vec<_> = mac
                    .ws
                    .items
                    .values()
                    .filter(|item| matches!(item.kind, ItemKind::Tab { .. }))
                    .collect();
                assert_eq!(
                    tabs.len(),
                    usize::from(!split) + usize::from(!separate),
                    "separate={separate} split={split}"
                );
                assert!(!mac.ws.items.contains_key(&tab));
            }
            let ws = &macs[0].ws;
            assert_eq!(ws.selected("w"), ws.selected("inactive"));
            if !separate {
                let replacement = ws.selected("w").unwrap();
                assert!(
                    matches!(&ws.items[replacement].kind, ItemKind::Tab { url, .. } if url == "https://two.test")
                );
            }
        }
    }
}

#[test]
fn receive_archive_discards_old_pending_archived_and_unfocused_pages() {
    let (mut world, mut macs) = World::new(2);
    let first = home(&mut world, &mut macs);
    let g = &mut macs[0];
    let db = rusqlite::Connection::open(&g.path).unwrap();
    for (id, lifecycle, windows) in [
        ("closed", Lifecycle::Closed, vec!["w"]),
        ("archived", Lifecycle::Archived, vec!["w"]),
        ("sibling", Lifecycle::Open, vec![]),
    ] {
        let mut item = g.ws.items[&first].clone();
        item.id = id.into();
        item.lifecycle = lifecycle;
        let raw = serde_json::to_vec(&serde_json::json!({"item":item,"windows":windows})).unwrap();
        db.execute(
            "INSERT INTO sync_selected VALUES (?1, ?2)",
            rusqlite::params![id, raw],
        )
        .unwrap();
    }
    g.reopen(true);
    world.install(g).unwrap();
    assert_eq!(g.store().sync_pending().unwrap().queued, 0);
    assert_eq!(
        db.query_row("SELECT count(*) FROM sync_selected", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[path = "record_fields.rs"]
mod record_fields;
