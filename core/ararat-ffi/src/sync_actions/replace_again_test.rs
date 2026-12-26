use super::*;

type Peer = (Arc<WorkspaceStore>, Arc<Mac>, Vec<u8>);

struct Twice {
    s: Restored,
    idle: Option<Peer>,
    queued: String,
}

fn urls(store: &WorkspaceStore, url: &str) -> usize {
    store.store.replica_local().unwrap().items.values()
        .filter(|item| matches!(&item.kind, ararat_core::model::ItemKind::Tab { url: u, .. } if u == url)).count()
}

impl Twice {
    fn new(idle: bool) -> Self { Self::from_backup(idle, "queued") }

    fn from_backup(idle: bool, backup: &str) -> Self {
        let idle_kept = idle;
        let (a, owner, dir, group) = creator();
        let mut ka = group.credential_bytes().unwrap();
        let idle = idle.then(|| {
            let (c, mac) = second(&dir, "idle");
            let peer = admit(&a, &owner, &group, &c, &mac, dir.join("before-idle").display().to_string());
            install(&peer, &mac).unwrap();
            (c, mac, peer.1.credential_bytes().unwrap())
        });
        settle_copy(&a, &owner, &mut ka);
        let (b, mac) = second(&dir, "b");
        let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
        let peer = admit(&a, &owner, &current, &b, &mac, dir.join("before-b").display().to_string());
        install(&peer, &mac).unwrap();
        let mut kb = peer.1.credential_bytes().unwrap();
        for _ in 0..2 {
            settle_copy(&b, &mac, &mut kb);
            settle_copy(&a, &owner, &mut ka);
        }
        if backup == "clean" { copy_database(&dir.join("b.sqlite"), &dir.join("backup.sqlite")); }
        let queued = add_tab(&b, "https://queued.test");
        if backup == "queued" { copy_database(&dir.join("b.sqlite"), &dir.join("backup.sqlite")); }
        if backup == "attempt" {
            let (from, to) = (dir.join("b.sqlite"), dir.join("backup.sqlite"));
            *mac.backup_before_write.lock().unwrap() = Some(Box::new(move |_, url| {
                if url.ends_with("/commit") && !to.exists() { copy_database(&from, &to); }
            }));
        }
        settle_copy(&b, &mac, &mut kb);
        mac.backup_before_write.lock().unwrap().take();
        assert!(dir.join("backup.sqlite").exists());
        add_tab(&b, "https://edited.test");
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        drop(b);
        let s = Restored { a, owner, ka, mac, kb, path: dir.join("b.sqlite"), dir };
        let mut t = Self { s, idle, queued };
        let first = t.s.restore("first");
        add_tab(&first, "https://first.test");
        t.s.stops(&first);
        t.replace_with(&first, idle_kept);
        t
    }

    fn members(&self) -> Vec<Device> {
        self.s.group().epoch.roster().active_devices().iter().map(|(id, _)| *id).collect()
    }

    fn admissions(&self) -> usize {
        self.s.mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/membership") && r.3 == 200).count()
    }

    fn settle(&mut self, store: &WorkspaceStore) {
        for _ in 0..2 {
            settle_copy(store, &self.s.mac, &mut self.s.kb);
            settle_copy(&self.s.a, &self.s.owner, &mut self.s.ka);
        }
    }

    fn replace(&mut self, store: &WorkspaceStore) { self.replace_with(store, true); }

    fn replace_with(&mut self, store: &WorkspaceStore, kept: bool) {
        let (old, count) = (device(&self.s.kb), self.members().len());
        let review = store.review_replica_replacement(self.s.kb.clone(), self.s.mac.clone()).unwrap();
        assert_eq!(review.old_device, old);
        assert_eq!(review.reset.is_none(), kept);
        self.s.kb = store.replace_replica_writer(self.s.kb.clone(), review, self.s.mac.clone()).unwrap();
        self.settle(store);
        assert_eq!(self.members().len(), count);
        assert!(!self.members().contains(&old));
    }

    fn collect(&mut self, store: &WorkspaceStore) {
        let group = self.s.group();
        let Restored { a, owner, ka, mac, kb, .. } = &mut self.s;
        collect_through_head(owner, &group, || {
            settle_copy(a, owner, ka);
            settle_copy(store, mac, kb);
        });
    }

    fn live(&self) -> Arc<WorkspaceStore> { open(&self.s.path, self.s.mac.clone()) }

    fn delivered(&self, store: &WorkspaceStore, made: &[String]) {
        for id in made {
            for w in [&*self.s.a, store] { assert_eq!(tabs(w).iter().filter(|tab| *tab == id).count(), 1); }
        }
        split_test::same_contents(&self.s.a, store);
    }

    fn refuses(&mut self, store: Arc<WorkspaceStore>, made: &[String]) {
        let sent = self.admissions();
        let error = store.review_replica_replacement(self.s.kb.clone(), self.s.mac.clone()).err().unwrap();
        assert!(matches!(&error, CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired } if message == "Writer replaced"), "{error}");
        assert_eq!(self.admissions(), sent);
        assert!(store.replica_retired().unwrap());
        assert!(!store.replica_writer_identity(self.s.kb.clone()).unwrap().removed);
        self.s.rejoin(&store, false, "before-rejoin", made);
    }

    fn matches(&mut self, store: Arc<WorkspaceStore>, edits: u64, lost: &[String]) {
        let (old, count) = (device(&self.s.kb), self.members().len());
        let review = store.review_replica_replacement(self.s.kb.clone(), self.s.mac.clone()).unwrap();
        let reset = review.reset.clone().unwrap();
        assert_eq!((reset.edits, reset.pin_present), (edits, true));
        self.s.kb = store.replace_replica_writer(self.s.kb.clone(), review, self.s.mac.clone()).unwrap();
        self.settle(&store);
        assert_eq!(self.members().len(), count);
        assert!(!self.members().contains(&old));
        assert!(lost.iter().all(|id| !tabs(&store).contains(id)));
        let after = add_tab(&store, "https://after.test");
        self.settle(&store);
        self.delivered(&store, &[after]);
    }
}

#[test]
#[ignore]
fn again_and_again() {
    let mut t = Twice::new(true);
    for name in ["second", "third", "fourth"] {
        advance(86_400_000);
        let peer = add_tab(&t.s.a, &format!("https://peer-{name}.test"));
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
        let store = t.s.restore(name);
        let mut made = vec![add_tab(&store, &format!("https://{name}.test"))];
        t.s.stops(&store);
        made.push(add_tab(&store, &format!("https://{name}-stopped.test")));
        t.replace(&store);
        made.push(peer);
        t.delivered(&store, &made);
        for (id, count) in [("https://queued.test", 1), ("https://edited.test", 1), ("https://first.test", 1)] {
            assert_eq!(urls(&store, id), count, "{id}");
        }
        assert!(!store.replica_retired().unwrap());
        drop(store);
        let store = t.live();
        let after = add_tab(&store, &format!("https://{name}-after.test"));
        t.settle(&store);
        t.delivered(&store, &[after]);
    }
    let (c, mac, mut kc) = t.idle.take().unwrap();
    for _ in 0..2 {
        settle_copy(&c, &mac, &mut kc);
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    }
    split_test::same_contents(&t.s.a, &c);
}

#[test]
#[ignore]
fn peer_deleted_the_queued_tab() {
    let mut t = Twice::new(true);
    let queued = t.queued.clone();
    assert!(tabs(&t.s.a).contains(&queued));
    t.s.a.archive_item("w".into(), queued.clone()).unwrap();
    t.s.a.delete_archive_item("w".into(), queued.clone()).unwrap();
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    let store = t.s.restore("second");
    assert!(tabs(&store).contains(&queued));
    let made = vec![add_tab(&store, "https://second.test")];
    t.replace(&store);
    t.delivered(&store, &made);
    assert!(tabs(&store).contains(&queued) && tabs(&t.s.a).contains(&queued));
}

#[test]
#[ignore]
fn peer_writes_at_bootstrap() { peer_writes_during_the_review("/bootstrap"); }

#[test]
#[ignore]
fn peer_writes_at_ack() { peer_writes_during_the_review("/ack"); }

#[test]
#[ignore]
fn peer_writes_at_page() { peer_writes_during_the_review("/page"); }

fn peer_writes_during_the_review(route: &'static str) {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let mut made = vec![add_tab(&store, "https://second.test")];
    let (a, owner, ka) = (t.s.a.clone(), t.s.owner.clone(), Mutex::new(t.s.ka.clone()));
    let peer = add_tab(&a, "https://during.test");
    let mut fired = false;
    *t.s.mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if !fired && url.split('?').next().unwrap().ends_with(route) {
            fired = true;
            settle_copy(&a, &owner, &mut ka.lock().unwrap());
        }
    }));
    let _ = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone());
    t.s.mac.hook.lock().unwrap().take();
    assert!(tabs(&t.s.a).contains(&peer));
    assert!(!store.replica_retired().unwrap_or(false), "{route}");
    made.push(peer);
    t.replace(&store);
    t.delivered(&store, &made);
}

#[test]
#[ignore]
fn peer_rotates_during_the_review() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    let (a, owner, ka) = (t.s.a.clone(), t.s.owner.clone(), Arc::new(Mutex::new(t.s.ka.clone())));
    let (saved, mut fired) = (ka.clone(), false);
    *t.s.mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if fired || !url.split('?').next().unwrap().ends_with("/page") { return; }
        fired = true;
        let mut keys = ka.lock().unwrap();
        switch_epoch(&a, &owner, &restore_replica_group(keys.clone(), owner.clone()).unwrap());
        settle_copy(&a, &owner, &mut keys);
    }));
    assert!(store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).is_err());
    t.s.mac.hook.lock().unwrap().take();
    assert!(!store.replica_retired().unwrap_or(false));
    t.s.ka = saved.lock().unwrap().clone();
    t.replace(&store);
    t.delivered(&store, &made);
}

#[test]
#[ignore]
fn peer_writes_during_the_match_review() {
    let (mut t, store) = below_boundary("clean");
    add_tab(&t.s.a, "https://before.test");
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    add_tab(&t.s.a, "https://during.test");
    let (a, owner, ka) = (t.s.a.clone(), t.s.owner.clone(), Mutex::new(t.s.ka.clone()));
    let mut fired = false;
    *t.s.mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if fired || !url.split('?').next().unwrap().ends_with("/page") { return; }
        fired = true;
        settle_copy(&a, &owner, &mut ka.lock().unwrap());
    }));
    let error = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).err().unwrap();
    t.s.mac.hook.lock().unwrap().take();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. }), "{error}");
    assert!(!store.replica_retired().unwrap_or(false));
    t.matches(store, 0, &[]);
}

#[test]
#[ignore]
fn peer_writes_between_review_and_confirmation() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let mut made = vec![add_tab(&store, "https://second.test")];
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    made.push(add_tab(&t.s.a, "https://between.test"));
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    t.settle(&store);
    t.delivered(&store, &made);
}

fn accepted(cut: &'static str, removed: bool) {
    let mut t = Twice::new(true);
    let old = device(&t.s.kb);
    let store = t.s.restore("second");
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    if cut == "pin" { t.s.mac.refuse_pin.store(true, SeqCst); } else {
        let mut sent = false;
        *t.s.mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
            sent |= url.ends_with("/membership");
            sent && url.split('?').next().unwrap().ends_with(cut)
        }));
    }
    assert!(store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).is_err());
    t.s.mac.before.lock().unwrap().take();
    t.s.mac.refuse_pin.store(false, SeqCst);
    drop(store);
    let new: Device = sync_fixed(review.new_device.clone()).unwrap();
    assert!(t.members().contains(&new) && !t.members().contains(&old));
    {
        let stopped = t.live();
        assert!(!stopped.replica_retired().unwrap_or(false) || stopped.active_replica_replacement().unwrap() == Some(review.new_device.clone()));
    }
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    if removed {
        remove_and_switch(&t.s.a, &t.s.owner, &t.s.group(), &[new]);
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    }
    let store = t.s.restore("again");
    let made = vec![add_tab(&store, "https://again.test")];
    let sent = t.admissions();
    let result = store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone());
    assert_eq!(t.admissions(), sent);
    if !removed {
        t.s.kb = result.unwrap();
        t.settle(&store);
        t.delivered(&store, &made);
        assert_eq!(t.members().len(), 3);
        return;
    }
    assert!(matches!(result, Err(CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired }) if message == "Signed roster no longer admits this device"));
    assert!(store.replica_retired().unwrap());
    assert!(store.replica_writer_identity(t.s.kb.clone()).unwrap().removed);
    assert_eq!(store.active_replica_replacement().unwrap(), None);
    assert!(tabs(&store).contains(&made[0]));
    drop(store);
    let store = t.live();
    assert!(store.replica_retired().unwrap());
    t.s.rejoin(&store, false, "before-rejoin", &made);
    assert_eq!(t.members().len(), 3);
}

#[test]
#[ignore]
fn accepted_then_removed_before_bootstrap() { accepted("/bootstrap", true); }

#[test]
#[ignore]
fn accepted_then_removed_before_page() { accepted("/page", true); }

#[test]
#[ignore]
fn accepted_then_removed_before_pin() { accepted("pin", true); }

#[test]
#[ignore]
fn accepted_resumes_before_bootstrap() { accepted("/bootstrap", false); }

#[test]
#[ignore]
fn accepted_resumes_before_page() { accepted("/page", false); }

#[test]
#[ignore]
fn accepted_resumes_before_pin() { accepted("pin", false); }

fn cloned(t: &Twice, name: &str) -> (Arc<WorkspaceStore>, Arc<Mac>) {
    let mac = Arc::new(Mac::default());
    *mac.pins.lock().unwrap() = t.s.mac.pins.lock().unwrap().clone();
    let path = t.s.dir.join(format!("{name}.sqlite"));
    std::fs::copy(t.s.dir.join("backup.sqlite"), &path).unwrap();
    (open(&path, mac.clone()), mac)
}

#[test]
#[ignore]
fn original_keeps_writing_beside_a_clone() {
    let mut t = Twice::new(true);
    let original = t.live();
    let (clone, other) = cloned(&t, "clone");
    let shared = t.s.kb.clone();
    let mut made = vec![add_tab(&clone, "https://clone.test")];
    let review = clone.review_replica_replacement(shared.clone(), other.clone()).unwrap();
    made.push(add_tab(&original, "https://original-sent.test"));
    settle_copy(&original, &t.s.mac, &mut t.s.kb);
    let unsent = add_tab(&original, "https://original-unsent.test");
    let mut keys = clone.replace_replica_writer(shared, review, other.clone()).unwrap();
    for _ in 0..2 {
        settle_copy(&clone, &other, &mut keys);
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    }
    t.delivered(&clone, &made);
    let commits = |mac: &Mac| mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count();
    let before = commits(&t.s.mac);
    let error = original.run_replica_sync(t.s.kb.clone(), t.s.mac.clone(), true, true).err().unwrap();
    assert!(error.to_string().contains("Writer replaced"), "{error}");
    assert_eq!(commits(&t.s.mac), before);
    assert!(tabs(&original).contains(&unsent) && !tabs(&t.s.a).contains(&unsent));
    t.s.rejoin(&original, false, "before-original", &[unsent]);
    for _ in 0..2 {
        settle_copy(&clone, &other, &mut keys);
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    }
    split_test::same_contents(&t.s.a, &clone);
}

#[test]
#[ignore]
fn two_clones_confirm_at_once() {
    let mut t = Twice::new(true);
    advance(86_400_000);
    let here = t.s.restore("second");
    let mine = add_tab(&here, "https://here.test");
    let (there, other) = cloned(&t, "clone");
    let theirs = add_tab(&there, "https://there.test");
    let shared = t.s.kb.clone();
    let first = here.review_replica_replacement(shared.clone(), t.s.mac.clone()).unwrap();
    let second = there.review_replica_replacement(shared.clone(), other.clone()).unwrap();
    assert_ne!(first.new_device, second.new_device);
    t.s.kb = here.replace_replica_writer(shared.clone(), first, t.s.mac.clone()).unwrap();
    assert!(there.replace_replica_writer(shared.clone(), second, other.clone()).is_err());
    assert!(!other.log.lock().unwrap().iter().any(|r| r.2.ends_with("/membership") && r.3 == 200));
    assert_eq!(t.members().len(), 3);
    t.settle(&here);
    t.delivered(&here, &[mine]);
    assert!(tabs(&there).contains(&theirs) && !tabs(&t.s.a).contains(&theirs));
    assert!(there.review_replica_replacement(shared, other.clone()).is_err());
    assert!(there.replica_retired().unwrap());
}

fn below_boundary(backup: &str) -> (Twice, Arc<WorkspaceStore>) {
    let mut t = Twice::from_backup(false, backup);
    let live = t.live();
    t.collect(&live);
    add_tab(&live, "https://later.test");
    t.settle(&live);
    drop(live);
    let store = t.s.restore("second");
    (t, store)
}

#[test]
#[ignore]
fn collected_without_edits() {
    let (mut t, store) = below_boundary("clean");
    t.matches(store, 0, &[]);
}

#[test]
#[ignore]
fn collected_with_a_queued_edit() {
    let (mut t, store) = below_boundary("queued");
    t.matches(store, 1, &[]);
    assert_eq!(urls(&t.s.a, "https://queued.test"), 1);
}

#[test]
#[ignore]
fn collected_with_edits() {
    let (mut t, store) = below_boundary("clean");
    let made = [add_tab(&store, "https://second.test")];
    t.matches(store, 1, &made);
}

fn visit(store: &WorkspaceStore) {
    let before = store.replica_pending().unwrap().edits;
    let item = tabs(store)[0].clone();
    let at = store.store.replica_local().unwrap().last_selected[&item] + 2 * 3_600_000;
    store.store.write_confirmed(vec![ararat_core::model::Op::Put(ararat_core::model::Record::LastSelected { item, at })]).unwrap();
    assert!(store.replica_pending().unwrap().edits > before);
}

#[test]
#[ignore]
fn collected_with_only_a_visit() {
    let (mut t, store) = below_boundary("clean");
    visit(&store);
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    assert_eq!(review.reset.as_ref().unwrap().edits, 0);
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    advance(61_000);
    let step = store.run_replica_sync(t.s.kb.clone(), t.s.mac.clone(), true, true).unwrap();
    assert_eq!(step.matched, Some(0));
    t.settle(&store);
    t.delivered(&store, &[]);
}

#[test]
#[ignore]
fn collected_with_a_renamed_tab() {
    let (mut t, store) = below_boundary("clean");
    visit(&store);
    let renamed = tabs(&store)[0].clone();
    store.rename_tab("w".into(), renamed.clone(), "Renamed".into()).unwrap();
    t.matches(store, 1, &[]);
    let title = t.s.a.store.replica_local().unwrap().items.get(&renamed).unwrap().display_title().to_string();
    assert_ne!(title, "Renamed");
}

#[test]
#[ignore]
fn collected_edit_after_the_review() {
    let (mut t, store) = below_boundary("clean");
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    assert_eq!(review.reset.as_ref().unwrap().edits, 0);
    let made = [add_tab(&store, "https://second.test")];
    let sent = t.admissions();
    let error = store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).err().unwrap();
    assert!(matches!(&error, CoreError::Sync { message, .. } if message == "Stale reset confirmation"), "{error}");
    let review = store.refresh_replica_replacement(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    assert_eq!(review.reset.as_ref().unwrap().edits, 1);
    assert_eq!(t.admissions(), sent);
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    t.settle(&store);
    assert!(!tabs(&store).contains(&made[0]));
    t.delivered(&store, &[]);
}

#[test]
#[ignore]
fn one_failed_pin_read_does_not_stop_the_copy() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    let mut failures = 0;
    loop {
        t.s.mac.fail_pin_read.store(failures + 1, SeqCst);
        let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone());
        let unused = t.s.mac.fail_pin_read.swap(0, SeqCst) > 0;
        assert!(!store.replica_retired().unwrap_or(false), "read {failures}");
        if unused { break; }
        assert!(review.is_err(), "read {failures}");
        failures += 1;
    }
    assert!(failures > 1);
    t.replace(&store);
    t.delivered(&store, &made);
}

#[test]
#[ignore]
fn rotated_with_new_keys() {
    let mut t = Twice::new(true);
    switch_epoch(&t.s.a, &t.s.owner, &t.s.group());
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    let live = t.live();
    settle_copy(&live, &t.s.mac, &mut t.s.kb);
    drop(live);
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    t.refuses(store, &made);
}

#[test]
#[ignore]
fn rotated_with_old_keys() {
    let mut t = Twice::new(true);
    switch_epoch(&t.s.a, &t.s.owner, &t.s.group());
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    t.replace(&store);
    t.delivered(&store, &made);
}

#[test]
#[ignore]
fn missing_pin() {
    let mut t = Twice::new(true);
    t.s.mac.pins.lock().unwrap().take();
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    t.refuses(store, &made);
}

#[test]
#[ignore]
fn pin_of_another_history() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = add_tab(&store, "https://second.test");
    let saved = t.s.mac.pins.lock().unwrap().clone();
    *t.s.mac.pins.lock().unwrap() = t.s.owner.pins.lock().unwrap().clone();
    assert!(store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).is_err());
    assert!(!store.replica_retired().unwrap_or(false));
    *t.s.mac.pins.lock().unwrap() = saved;
    t.replace(&store);
    t.delivered(&store, &[made]);
}

#[test]
#[ignore]
fn relay_refuses_the_bootstrap() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = add_tab(&store, "https://second.test");
    t.s.mac.deny_bootstrap.store(403, SeqCst);
    assert!(store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).is_err());
    assert!(!store.replica_retired().unwrap_or(false));
    t.s.mac.deny_bootstrap.store(0, SeqCst);
    t.replace(&store);
    t.delivered(&store, &[made]);
}

#[test]
#[ignore]
fn paired_again_is_not_a_replacement() {
    let mut t = Twice::new(true);
    switch_epoch(&t.s.a, &t.s.owner, &t.s.group());
    settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
    let live = t.live();
    settle_copy(&live, &t.s.mac, &mut t.s.kb);
    drop(live);
    let store = t.s.restore("second");
    t.refuses(store, &[]);
    let store = t.s.restore("third");
    let made = [add_tab(&store, "https://third.test")];
    let error = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).err().unwrap();
    assert!(matches!(&error, CoreError::Sync { message, .. } if message == "Writer replaced"), "{error}");
    t.s.rejoin(&store, false, "before-third", &made);
}

#[test]
#[ignore]
fn control_first_restore_after_peer_deleted_the_queued_tab() {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (c, idle) = second(&dir, "idle");
    install(&admit(&a, &owner, &group, &c, &idle, dir.join("before-idle").display().to_string()), &idle).unwrap();
    settle_copy(&a, &owner, &mut ka);
    let (b, mac) = second(&dir, "b");
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let peer = admit(&a, &owner, &current, &b, &mac, dir.join("before-b").display().to_string());
    install(&peer, &mac).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    for _ in 0..2 { settle_copy(&b, &mac, &mut kb); settle_copy(&a, &owner, &mut ka); }
    let queued = add_tab(&b, "https://queued.test");
    copy_database(&dir.join("b.sqlite"), &dir.join("backup.sqlite"));
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    a.archive_item("w".into(), queued.clone()).unwrap();
    a.delete_archive_item("w".into(), queued.clone()).unwrap();
    settle_copy(&a, &owner, &mut ka);
    settle_copy(&b, &mac, &mut kb);
    drop(b);
    let mut s = Restored { a, owner, ka, mac, kb, path: dir.join("b.sqlite"), dir };
    let store = s.restore("first");
    let review = store.review_replica_replacement(s.kb.clone(), s.mac.clone()).unwrap();
    assert!(review.reset.is_none());
    s.kb = store.replace_replica_writer(s.kb.clone(), review, s.mac.clone()).unwrap();
    for _ in 0..2 { settle_copy(&store, &s.mac, &mut s.kb); settle_copy(&s.a, &s.owner, &mut s.ka); }
    assert!(tabs(&store).contains(&queued) && tabs(&s.a).contains(&queued));
}

#[test]
#[ignore]
fn backup_with_an_uncertain_commit() {
    let mut t = Twice::from_backup(true, "attempt");
    advance(86_400_000);
    let store = t.s.restore("second");
    let made = [add_tab(&store, "https://second.test")];
    t.replace(&store);
    t.delivered(&store, &made);
    assert_eq!(urls(&store, "https://queued.test"), 1);
}

#[test]
#[ignore]
fn boundary_passes_after_the_review() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = add_tab(&store, "https://second.test");
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    assert!(review.reset.is_none());
    let (c, idle, mut kc) = t.idle.take().unwrap();
    let live = open(&t.s.dir.join("first.sqlite"), t.s.mac.clone());
    let group = t.s.group();
    let Restored { a, owner, ka, mac, kb, .. } = &mut t.s;
    collect_through_head(owner, &group, || {
        settle_copy(a, owner, ka);
        settle_copy(&live, mac, kb);
        settle_copy(&c, &idle, &mut kc);
    });
    drop(live);
    let sent = t.admissions();
    let error = store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).err().unwrap();
    assert!(matches!(&error, CoreError::Sync { message, .. } if message == "Stale reset confirmation"), "{error}");
    assert_eq!(t.admissions(), sent);
    assert!(tabs(&store).contains(&made));
    assert!(!store.replica_retired().unwrap_or(false));
    let review = store.refresh_replica_replacement(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    assert_eq!(review.reset.as_ref().unwrap().edits, 2);
    assert!(tabs(&store).contains(&made));
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    t.settle(&store);
    assert!(!tabs(&store).contains(&made));
    t.delivered(&store, &[]);
}

#[test]
#[ignore]
fn boundary_passes_after_acceptance() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let made = add_tab(&store, "https://second.test");
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    t.s.mac.refuse_pin.store(true, SeqCst);
    assert!(store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).is_err());
    t.s.mac.refuse_pin.store(false, SeqCst);
    let (c, idle, mut kc) = t.idle.take().unwrap();
    advance(31 * 86_400_000);
    for _ in 0..4 {
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
        settle_copy(&c, &idle, &mut kc);
    }
    drop(store);
    let store = t.live();
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).unwrap();
    advance(61_000);
    let step = store.run_replica_sync(t.s.kb.clone(), t.s.mac.clone(), true, true).unwrap();
    assert!(matches!(step.progress, SyncReplicaProgress::Review { .. }));
    assert!(tabs(&store).contains(&made));
    assert_eq!(t.members().len(), 3);
}

#[test]
#[ignore]
fn copy_older_than_thirty_days() {
    let mut t = Twice::new(true);
    advance(40 * 86_400_000);
    let live = t.live();
    for _ in 0..4 { t.settle(&live); }
    drop(live);
    let store = t.s.restore("second");
    t.replace(&store);
    let after = add_tab(&store, "https://after.test");
    t.settle(&store);
    t.delivered(&store, &[after]);
}

#[test]
#[ignore]
fn installed_before_the_credentials_were_saved() {
    let mut t = Twice::new(true);
    let store = t.s.restore("second");
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).unwrap();
    drop(store);
    let sent = t.admissions();
    let store = t.live();
    store.replace_replica_writer(t.s.kb.clone(), review.clone(), t.s.mac.clone()).unwrap();
    drop(store);
    let store = t.s.restore("again");
    let made = [add_tab(&store, "https://again.test")];
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    assert_eq!(t.admissions(), sent);
    t.settle(&store);
    t.delivered(&store, &made);
}

fn late_resume(mut s: Restored, idle: Peer, name: &str) {
    let store = s.restore(name);
    let made = add_tab(&store, "https://late.test");
    let review = store.review_replica_replacement(s.kb.clone(), s.mac.clone()).unwrap();
    s.mac.refuse_pin.store(true, SeqCst);
    assert!(store.replace_replica_writer(s.kb.clone(), review.clone(), s.mac.clone()).is_err());
    s.mac.refuse_pin.store(false, SeqCst);
    drop(store);
    advance(31 * 86_400_000);
    let (c, other, mut kc) = idle;
    for _ in 0..4 {
        settle_copy(&s.a, &s.owner, &mut s.ka);
        settle_copy(&c, &other, &mut kc);
    }
    let store = open(&s.path, s.mac.clone());
    let edits = store.replica_pending().unwrap().edits;
    assert!(edits > 0);
    s.kb = store.replace_replica_writer(s.kb.clone(), review, s.mac.clone()).unwrap();
    advance(61_000);
    let step = store.run_replica_sync(s.kb.clone(), s.mac.clone(), true, true).unwrap();
    assert!(matches!(step.progress, SyncReplicaProgress::Review { review } if review.edits == edits));
    assert!(tabs(&store).contains(&made) && !tabs(&s.a).contains(&made));
}

#[test]
#[ignore]
fn control_late_resume_of_the_first_restore() { late_first(false); }

#[test]
#[ignore]
fn control_late_resume_of_the_first_queued_restore() { late_first(true); }

fn late_first(queued: bool) {
    let (a, owner, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (c, other) = second(&dir, "idle");
    let peer = admit(&a, &owner, &group, &c, &other, dir.join("before-idle").display().to_string());
    install(&peer, &other).unwrap();
    let kc = peer.1.credential_bytes().unwrap();
    settle_copy(&a, &owner, &mut ka);
    let (b, mac) = second(&dir, "b");
    let current = restore_replica_group(ka.clone(), owner.clone()).unwrap();
    let peer = admit(&a, &owner, &current, &b, &mac, dir.join("before-b").display().to_string());
    install(&peer, &mac).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    for _ in 0..2 { settle_copy(&b, &mac, &mut kb); settle_copy(&a, &owner, &mut ka); }
    if queued { add_tab(&b, "https://queued.test"); }
    copy_database(&dir.join("b.sqlite"), &dir.join("backup.sqlite"));
    settle_copy(&b, &mac, &mut kb);
    add_tab(&b, "https://edited.test");
    settle_copy(&b, &mac, &mut kb);
    settle_copy(&a, &owner, &mut ka);
    drop(b);
    late_resume(Restored { a, owner, ka, mac, kb, path: dir.join("b.sqlite"), dir }, (c, other, kc), "first");
}

#[test]
#[ignore]
fn late_resume_of_the_second_restore() {
    let mut t = Twice::from_backup(true, "clean");
    let idle = t.idle.take().unwrap();
    late_resume(t.s, idle, "second");
}

#[test]
#[ignore]
fn late_resume_of_the_second_queued_restore() {
    let mut t = Twice::new(true);
    let idle = t.idle.take().unwrap();
    late_resume(t.s, idle, "second");
}

#[test]
#[ignore]
fn history_misses_the_pin() {
    let mut t = Twice::from_backup(false, "clean");
    let live = t.live();
    t.collect(&live);
    let group = t.s.group();
    let platform = Platform(t.s.owner.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let earlier = client.state_request(1, &read, client.time().unwrap(), "page", encode(&array([text("start")]))).unwrap();
    assert_eq!(earlier.status, 200);
    add_tab(&live, "https://later.test");
    t.settle(&live);
    drop(live);
    let store = t.s.restore("second");
    let made = add_tab(&store, "https://second.test");
    *t.s.mac.old_page.lock().unwrap() = Some(earlier.body);
    let error = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).err().unwrap();
    assert!(matches!(error, CoreError::Sync { kind: crate::SyncFailureKind::ReplacementHistoryNotCovered, .. }), "{error}");
    assert!(!store.replica_retired().unwrap_or(false));
    assert!(tabs(&store).contains(&made));
    t.s.remove_current();
    let made = vec![made];
    let error = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).err().unwrap();
    assert!(matches!(&error, CoreError::Sync { message, .. } if message == "Signed roster no longer admits this device"), "{error}");
    t.s.rejoin(&store, false, "before-rejoin", &made);
    assert_eq!(t.members().len(), 2);
}

#[test]
#[ignore]
fn keys_newer_than_the_pin() {
    let (old, t) = {
        let mut t = Twice::new(true);
        let old = t.s.mac.pins.lock().unwrap().clone();
        advance(86_400_000);
        let store = t.s.restore("second");
        t.replace(&store);
        (old, t)
    };
    *t.s.mac.pins.lock().unwrap() = old;
    let mut t = t;
    let store = t.s.restore("third");
    let made = [add_tab(&store, "https://third.test")];
    t.refuses(store, &made);
}

#[test]
#[ignore]
fn first_mac_of_the_group_restored_again() {
    let (first, mac, dir, group) = creator();
    let mut keys = group.credential_bytes().unwrap();
    let (peer, other) = second(&dir, "peer");
    let joined = admit(&first, &mac, &group, &peer, &other, dir.join("before-peer").display().to_string());
    install(&joined, &other).unwrap();
    let mut kp = joined.1.credential_bytes().unwrap();
    for _ in 0..2 { settle_copy(&first, &mac, &mut keys); settle_copy(&peer, &other, &mut kp); }
    let backup = dir.join("backup.sqlite");
    copy_database(&dir.join("a.sqlite"), &backup);
    drop(first);
    let old = device(&keys);
    for name in ["once", "again"] {
        let path = dir.join(format!("{name}.sqlite"));
        std::fs::copy(&backup, &path).unwrap();
        let store = open(&path, mac.clone());
        add_tab(&peer, &format!("https://peer-{name}.test"));
        settle_copy(&peer, &other, &mut kp);
        let review = store.review_replica_replacement(keys.clone(), mac.clone()).unwrap();
        keys = store.replace_replica_writer(keys, review, mac.clone()).unwrap();
        for _ in 0..2 { settle_copy(&store, &mac, &mut keys); settle_copy(&peer, &other, &mut kp); }
        let made = add_tab(&store, &format!("https://{name}.test"));
        for _ in 0..2 { settle_copy(&store, &mac, &mut keys); settle_copy(&peer, &other, &mut kp); }
        assert!(tabs(&peer).contains(&made));
        split_test::same_contents(&store, &peer);
        let roster = restore_replica_group(kp.clone(), other.clone()).unwrap();
        let active: Vec<_> = roster.epoch.roster().active_devices().iter().map(|(id, _)| *id).collect();
        assert!(active.len() == 2 && !active.contains(&old));
    }
}

fn admit_during(route: &'static str, below: bool) {
    let (mut t, store) = if below { below_boundary("clean") } else {
        let mut t = Twice::new(true);
        let store = t.s.restore("second");
        (t, store)
    };
    let made = if below { vec![] } else { vec![add_tab(&store, "https://second.test")] };
    let (a, owner, group, dir) = (t.s.a.clone(), t.s.owner.clone(), t.s.group(), t.s.dir.clone());
    let mut fired = false;
    *t.s.mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if fired || !url.split('?').next().unwrap().ends_with(route) { return; }
        fired = true;
        let (d, mac) = second(&dir, "newcomer");
        admit(&a, &owner, &group, &d, &mac, dir.join("before-newcomer").display().to_string());
    }));
    let count = t.members().len();
    let result = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone());
    t.s.mac.hook.lock().unwrap().take();
    assert_eq!(t.members().len(), count + 1);
    assert!(!store.replica_retired().unwrap_or(false), "copy was stopped for good: {:?}", result.err());
    let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
    t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
    t.settle(&store);
    t.delivered(&store, &made);
}

#[test]
#[ignore]
fn peer_admitted_after_bootstrap() { admit_during("/bootstrap", false); }

#[test]
#[ignore]
fn peer_admitted_after_bootstrap_below_boundary() { admit_during("/bootstrap", true); }

fn commits(mac: &Mac) -> usize {
    mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count()
}

#[test]
#[ignore]
fn chain_without_receipts() {
    let mut t = Twice::new(true);
    let mut made = vec![];
    for name in ["second", "third", "fourth", "fifth"] {
        advance(86_400_000);
        let store = t.s.restore(name);
        made = vec![add_tab(&store, &format!("https://{name}.test"))];
        let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
        assert!(review.reset.is_none());
        t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
        settle_copy(&t.s.a, &t.s.owner, &mut t.s.ka);
        drop(store);
    }
    let store = t.live();
    let sent = commits(&t.s.mac);
    t.settle(&store);
    assert!(commits(&t.s.mac) > sent);
    t.delivered(&store, &made);
    for url in ["https://queued.test", "https://edited.test", "https://first.test", "https://fifth.test"] {
        assert_eq!(urls(&store, url), 1, "{url}");
        assert_eq!(urls(&t.s.a, url), 1, "{url}");
    }
    let sent = commits(&t.s.mac);
    t.settle(&store);
    assert_eq!(commits(&t.s.mac), sent);
    assert_eq!(store.replica_pending().unwrap().edits, 0);
}

#[test]
#[ignore]
fn receipts_of_every_ancestor() {
    let mut t = Twice::new(true);
    for skip in 0..4 {
        advance(86_400_000);
        let store = t.s.restore(&format!("turn-{skip}"));
        let made = [add_tab(&store, &format!("https://turn-{skip}.test"))];
        let review = store.review_replica_replacement(t.s.kb.clone(), t.s.mac.clone()).unwrap();
        t.s.kb = store.replace_replica_writer(t.s.kb.clone(), review, t.s.mac.clone()).unwrap();
        if skip % 2 == 0 { continue; }
        t.settle(&store);
        t.delivered(&store, &made);
        let backup = t.s.dir.join("backup.sqlite");
        std::fs::remove_file(&backup).unwrap();
        copy_database(&t.s.path, &backup);
    }
}
