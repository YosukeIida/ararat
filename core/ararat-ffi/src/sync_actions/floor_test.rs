use super::*;

struct Seat { name: &'static str, w: Arc<WorkspaceStore>, m: Arc<Mac>, k: Vec<u8>, errors: Vec<String> }

impl Seat {
    fn new(name: &'static str, w: Arc<WorkspaceStore>, m: Arc<Mac>, k: Vec<u8>) -> Self {
        Self { name, w, m, k, errors: vec![] }
    }
    fn group(&self) -> Arc<SyncGroupAction> { restore_replica_group(self.k.clone(), self.m.clone()).unwrap() }
    fn sync(&mut self) -> bool {
        let mut last = String::new();
        for _ in 0..12 {
            advance(61_000);
            match self.w.run_replica_sync(self.k.clone(), self.m.clone(), true, true) {
                Ok(c) => match c.progress {
                    SyncReplicaProgress::Rotated { credentials } => { self.k = credentials; last = "rotated".into(); }
                    SyncReplicaProgress::Current if c.pending == 0 => return true,
                    SyncReplicaProgress::Current => last = format!("pending {}", c.pending),
                    SyncReplicaProgress::Wait { .. } => last = "wait".into(),
                    SyncReplicaProgress::Review { review } => {
                        last = format!("review edits={}", review.edits);
                        break;
                    }
                },
                Err(e) => { last = e.to_string(); break; }
            }
        }
        self.errors.push(last);
        false
    }
    fn tab(&self, url: &str) -> String {
        let before = tabs(&self.w);
        self.w.create_tab("w".into(), url.into()).unwrap();
        tabs(&self.w).into_iter().find(|id| !before.contains(id)).unwrap()
    }
    fn delete(&self, id: &str) {
        self.w.archive_item("w".into(), id.into()).unwrap();
        self.w.delete_archive_item("w".into(), id.into()).unwrap();
    }
    fn rotate(&self) { switch_epoch(&self.w, &self.m, &self.group()); }
    fn lie(&self, floor: u64, signed: &Value) { *self.m.reported_floor.lock().unwrap() = Some((floor, signed.clone())); }
    fn honest(&self) { self.m.reported_floor.lock().unwrap().take(); }
}

fn join(sponsor: &Seat, dir: &std::path::Path, name: &'static str) -> Seat {
    let (w, m) = second(dir, name);
    let joined = admit(&sponsor.w, &sponsor.m, &sponsor.group(), &w, &m, dir.join(format!("before-{name}")).display().to_string());
    install(&joined, &m).unwrap();
    Seat::new(name, w, m, joined.1.credential_bytes().unwrap())
}

fn heads(seat: &Seat) -> Arc<Mutex<Vec<Value>>> {
    let heads = Arc::new(Mutex::new(Vec::new()));
    let sink = heads.clone();
    *seat.m.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if url.ends_with("/commit") && status == 200 {
            let raw = decode(body, 2 * LOG_LIMIT).unwrap();
            sink.lock().unwrap().push(raw.as_array().unwrap()[0].as_array().unwrap()[1].clone());
        }
    }));
    heads
}

fn revision(signed: &Value) -> u64 {
    u64::try_from(signed.as_array().unwrap()[0].as_array().unwrap()[1].as_integer().unwrap()).unwrap()
}
fn scene(kind: &str) -> (PathBuf, Vec<Seat>, String, Value) {
    let (a, mac, dir, group) = creator();
    let a = Seat::new("a", a, mac, group.credential_bytes().unwrap());
    let b = join(&a, &dir, "b");
    let mut seats = vec![a, b];
    let gone = seats[0].tab("https://gone.test");
    for i in [1, 0, 1, 0, 1] { assert!(seats[i].sync()); }
    assert!(tabs(&seats[1].w).contains(&gone));
    let log = heads(&seats[0]);
    seats[0].delete(&gone);
    assert!(seats[0].sync());
    let mut signed = log.lock().unwrap().last().unwrap().clone();
    for url in ["https://later.test", "https://later2.test"] { seats[0].tab(url); assert!(seats[0].sync()); }
    let c = join(&seats[0], &dir, "c");
    seats.push(c);
    if kind == "forged" {
        let f = signed.as_array_mut().unwrap();
        f[0].as_array_mut().unwrap()[6] = bytes([9; 32]);
        f[0].as_array_mut().unwrap()[3] = bytes([8; 32]);
        f[1] = bytes([7; 64]);
    }
    (dir, seats, gone, signed)
}

fn agree(seats: &mut [Seat], gone: &str, signed: &Value) {
    for _ in 0..3 { for s in seats.iter_mut() { s.sync(); } }
    let errors: Vec<_> = seats.iter().filter(|s| !s.errors.is_empty()).map(|s| (s.name, s.errors.clone())).collect();
    assert!(errors.is_empty(), "{errors:?}");
    for s in seats.iter() {
        split_test::same_contents(&seats[0].w, &s.w);
        assert!(!tabs(&s.w).contains(&gone.to_owned()), "{}", s.name);
        assert_eq!(s.w.replica_pending().unwrap().edits, 0);
    }
    let group = seats[0].group();
    let mac = seats[0].m.clone();
    wait_for_floor(revision(signed), || { for s in seats.iter_mut() { s.sync(); } collection_floor(&mac, &group) });
}

fn count(seat: &Seat, wanted: &str) -> usize {
    seat.w.store.replica_local().unwrap().items.values()
        .filter(|i| matches!(&i.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == wanted)).count()
}

fn unsent_once(seats: &[Seat]) {
    for name in ["a", "b", "c"] { assert_eq!(count(&seats[0], &format!("https://unsent-{name}.test")), 1); }
}

fn early(kind: &str, who: usize, turns: usize) {
    let (_dir, mut seats, gone, signed) = scene(kind);
    if who == 0 { assert!(seats[2].sync()); }
    let floor = revision(&signed);
    assert!(collection_floor(&seats[1].m, &seats[0].group()) < floor);
    if kind != "honest" { seats[who].lie(floor, &signed); }
    seats[who].tab("https://from-author.test");
    assert!(seats[who].sync());
    if who == 2 { assert!(seats[0].sync()); }
    for n in 0..turns {
        seats[who].rotate();
        seats[who].tab(&format!("https://turn-{n}.test"));
        seats[who].sync();
    }
    seats[1].w.rename_tab("w".into(), gone.clone(), "Old edit".into()).unwrap();
    for s in &seats { s.tab(&format!("https://unsent-{}.test", s.name)); }
    seats[who].honest();
    agree(&mut seats, &gone, &signed);
    unsent_once(&seats);
}

#[test]
#[ignore]
fn honest_join() { early("honest", 2, 1); }

#[test]
#[ignore]
fn honest_member() { early("honest", 0, 1); }

#[test]
#[ignore]
fn honest_twice() { early("honest", 0, 2); }

#[test]
#[ignore]
fn forged_join() { early("forged", 2, 1); }

#[test]
#[ignore]
fn genuine_join() { early("genuine", 2, 1); }

#[test]
#[ignore]
fn genuine_member() { early("genuine", 0, 1); }

#[test]
#[ignore]
fn genuine_twice() { early("genuine", 2, 2); }

#[test]
#[ignore]
fn follower_heard_early() {
    let (_dir, mut seats, gone, signed) = scene("genuine");
    let floor = revision(&signed);
    seats[2].lie(floor, &signed);
    seats[2].tab("https://c.test/more");
    assert!(seats[2].sync());
    seats[2].honest();
    assert!(seats[0].sync());
    seats[0].rotate();
    seats[2].tab("https://unsent-c.test");
    seats[2].sync();
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn heard_early_once() {
    let (_dir, mut seats, gone, signed) = scene("genuine");
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].honest();
    seats[2].tab("https://unsent-c.test");
    seats[2].sync();
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn removal_then_rotation() {
    let (_dir, mut seats, gone, signed) = scene("honest");
    assert!(seats[2].sync());
    let lost = sync_fixed(sync_credential_device(seats[1].k.clone()).unwrap()).unwrap();
    remove_and_switch(&seats[0].w, &seats[0].m, &seats[0].group(), &[lost]);
    let b = seats.remove(1);
    assert!(seats[0].sync());
    let extra = seats[0].tab("https://extra.test");
    assert!(seats[0].sync());
    seats[0].delete(&extra);
    assert!(seats[0].sync());
    seats[0].rotate();
    agree(&mut seats, &gone, &signed);
    drop(b);
}

#[test]
#[ignore]
fn early_removal() {
    let (_dir, mut seats, gone, signed) = scene("genuine");
    assert!(seats[2].sync());
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    let lost = sync_fixed(sync_credential_device(seats[1].k.clone()).unwrap()).unwrap();
    remove_and_switch(&seats[2].w, &seats[2].m, &seats[2].group(), &[lost]);
    seats.remove(1);
    seats[1].honest();
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn pending_restore() { restoring("genuine"); }

#[test]
#[ignore]
fn honest_pending_restore() { restoring("honest"); }

fn restoring(kind: &str) {
    let (_dir, mut seats, gone, signed) = scene(kind);
    seats[1].w.archive_item("w".into(), gone.clone()).unwrap();
    seats[1].w.restore_item("w".into(), gone.clone(), None).unwrap();
    seats[1].tab("https://unsent-b.test");
    if kind != "honest" { seats[2].lie(revision(&signed), &signed); }
    assert!(seats[2].sync());
    seats[2].rotate();
    seats[2].sync();
    seats[2].honest();
    for _ in 0..3 { for s in seats.iter_mut() { s.sync(); } }
    assert!(seats[1].w.replica_notices().unwrap().restore.is_some());
    for s in &seats { assert!(s.errors.is_empty(), "{:?}", s.errors); }
    for s in &seats { split_test::same_contents(&seats[0].w, &s.w); }
}

#[test]
#[ignore]
fn early_sponsor() {
    let (dir, mut seats, gone, signed) = scene("genuine");
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].honest();
    let d = join(&seats[2], &dir, "d");
    seats.push(d);
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn away_thirty_days() { away("genuine"); }

#[test]
#[ignore]
fn honest_away_thirty_days() { away("honest"); }

fn away(kind: &str) {
    let (_dir, mut seats, gone, signed) = scene(kind);
    assert!(seats[2].sync());
    if kind != "honest" { seats[0].lie(revision(&signed), &signed); }
    assert!(seats[0].sync());
    seats[0].rotate();
    seats[0].sync();
    seats[0].honest();
    seats[1].tab("https://offline.test");
    for _ in 0..3 {
        advance(11 * 86_400_000);
        for i in [0, 2, 0] { assert!(seats[i].sync(), "{:?}", seats[i].errors); }
    }
    let (mac, group) = (seats[0].m.clone(), seats[0].group());
    let head = split_test::relay_head(&mac, &group).0;
    wait_for_floor(head, || { for i in [0, 2] { seats[i].sync(); } collection_floor(&mac, &group) });
    let b = &mut seats[1];
    let step = b.w.run_replica_sync(b.k.clone(), b.m.clone(), true, false).unwrap();
    let SyncReplicaProgress::Review { review } = step.progress else { panic!("expected reset") };
    b.w.confirm_replica_reset(review).unwrap();
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn early_while_joining() {
    let (dir, mut seats, gone, signed) = scene("genuine");
    let (w, m) = second(&dir, "e");
    let joined = admit(&seats[0].w, &seats[0].m, &seats[0].group(), &w, &m, dir.join("before-e").display().to_string());
    *m.reported_floor.lock().unwrap() = Some((revision(&signed), signed.clone()));
    assert!(install(&joined, &m).is_err());
    m.reported_floor.lock().unwrap().take();
    joined.1.download.lock().unwrap().replace(Default::default());
    install(&joined, &m).unwrap();
    seats.push(Seat::new("e", w, m, joined.1.credential_bytes().unwrap()));
    agree(&mut seats, &gone, &signed);
}
fn reopened_once(seats: &[Seat], gone: &str) {
    for s in seats { assert_eq!(count(s, "https://gone.test"), 1, "{}", s.name); }
    assert!(seats[1].w.store.replica_local().unwrap().history_purges.values().any(|(_, item, _)| item == gone));
}

fn open_page(kind: &str) {
    let (_dir, mut seats, gone, signed) = scene(kind);
    seats[1].w.select_item("w".into(), gone.clone()).unwrap();
    if kind != "honest" { seats[2].lie(revision(&signed), &signed); }
    assert!(seats[2].sync());
    seats[2].rotate();
    seats[2].sync();
    seats[2].honest();
    agree(&mut seats, &gone, &signed);
    reopened_once(&seats, &gone);
}

#[test]
#[ignore]
fn honest_open_page() { open_page("honest"); }

#[test]
#[ignore]
fn early_open_page() { open_page("genuine"); }

#[test]
#[ignore]
fn early_phrase_recovery() { phrase_recovery("genuine"); }

#[test]
#[ignore]
fn honest_phrase_recovery() { phrase_recovery("honest"); }

fn phrase_recovery(kind: &str) {
    let (dir, mut seats, gone, signed) = scene(kind);
    assert!(seats[2].sync());
    let (w, m) = second(&dir, "d");
    if kind != "honest" { *m.reported_floor.lock().unwrap() = Some((revision(&signed), signed.clone())); }
    let id = |s: &Seat| sync_credential_device(s.k.clone()).unwrap();
    stage_with_keep(&w, &m, &seats[0].group(), dir.join("before-d").display().to_string(),
        vec![id(&seats[0])], vec![id(&seats[1]), id(&seats[2])], DEFAULT_PROFILE).unwrap();
    let keys = finish_phrase_install(&w, &m);
    seats[0] = Seat::new("d", w, m, keys);
    seats[0].sync();
    seats[1].tab("https://unsent-b.test");
    seats[2].tab("https://unsent-c.test");
    for i in [2, 1] { assert!(seats[i].sync(), "{:?}", seats[i].errors); }
    seats[0].honest();
    agree(&mut seats, &gone, &signed);
}

fn updated(kind: &str, who: usize) {
    let (_dir, mut seats, gone, signed) = scene(kind);
    if who == 0 { assert!(seats[2].sync()); }
    seats[who].lie(revision(&signed), &signed);
    assert!(seats[who].sync());
    if who == 2 { assert!(seats[0].sync()); }
    seats[who].rotate();
    seats[who].sync();
    seats[who].honest();
    for s in &seats { s.tab(&format!("https://unsent-{}.test", s.name)); }
    for i in (0..3).filter(|i| *i != who) {
        for _ in 0..2 { assert!(!released(|| seats[i].sync())); }
        assert!(seats[i].w.store.with_replica(|r| Ok(r.forked())).unwrap());
        assert_eq!(seats[i].w.replica_pending().unwrap().edits, 1);
        seats[i].errors.clear();
    }
    agree(&mut seats, &gone, &signed);
    unsent_once(&seats);
}

#[test]
#[ignore]
fn updated_after_member() { updated("genuine", 0); }

#[test]
#[ignore]
fn updated_after_join() { updated("forged", 2); }

#[test]
#[ignore]
fn released_author() {
    let (_dir, mut seats, gone, signed) = scene("genuine");
    released(|| {
        seats[2].lie(revision(&signed), &signed);
        assert!(seats[2].sync());
        seats[2].rotate();
        seats[2].sync();
        seats[2].honest();
    });
    for i in [0, 1] { seats[i].tab("https://more.test"); assert!(seats[i].sync(), "{:?}", seats[i].errors); }
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn updated_after_thirty_days() {
    let (_dir, mut seats, gone, signed) = scene("genuine");
    assert!(seats[2].sync());
    seats[0].lie(revision(&signed), &signed);
    assert!(seats[0].sync());
    seats[0].rotate();
    seats[0].sync();
    seats[0].honest();
    seats[1].tab("https://unsent-b.test");
    for i in [1, 2] {
        assert!(!released(|| seats[i].sync()));
        seats[i].errors.clear();
    }
    for _ in 0..3 {
        advance(11 * 86_400_000);
        for i in [0, 2, 0] { assert!(seats[i].sync(), "{:?}", seats[i].errors); }
    }
    let (mac, group) = (seats[0].m.clone(), seats[0].group());
    let head = split_test::relay_head(&mac, &group).0;
    wait_for_floor(head, || { for i in [0, 2] { seats[i].sync(); } collection_floor(&mac, &group) });
    let b = &mut seats[1];
    let step = b.w.run_replica_sync(b.k.clone(), b.m.clone(), true, false).unwrap();
    let SyncReplicaProgress::Review { review } = step.progress else { panic!("expected reset") };
    assert_eq!(review.edits, 1);
    b.w.confirm_replica_reset(review).unwrap();
    agree(&mut seats, &gone, &signed);
}

#[test]
#[ignore]
fn open_page_deleted_between_two_rotations() {
    let (a, mac, dir, group) = creator();
    let a = Seat::new("a", a, mac, group.credential_bytes().unwrap());
    let b = join(&a, &dir, "b");
    let c = join(&a, &dir, "c");
    let mut seats = [a, b, c];
    let gone = seats[1].tab("https://gone.test");
    seats[1].w.select_item("w".into(), gone.clone()).unwrap();
    for i in [1, 0, 2, 1, 0, 2] { assert!(seats[i].sync()); }
    seats[0].rotate();
    for i in [0, 2] { assert!(seats[i].sync()); }
    let log = heads(&seats[0]);
    seats[0].delete(&gone);
    assert!(seats[0].sync());
    let signed = log.lock().unwrap().last().unwrap().clone();
    assert!(seats[2].sync());
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].rotate();
    assert!(seats[2].sync());
    seats[2].honest();
    agree(&mut seats, &gone, &signed);
    reopened_once(&seats, &gone);
}

#[test]
#[ignore]
fn replaced_after_hearing_early() {
    let (dir, mut seats, gone, signed) = scene("genuine");
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].honest();
    assert!(seats[0].sync());
    seats[2].w.store.flush().unwrap();
    let path = dir.join("copy.sqlite");
    rusqlite::Connection::open(dir.join("c.sqlite")).unwrap()
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()]).unwrap();
    seats[0].rotate();
    assert!(seats[0].sync());
    let mac = Arc::new(Mac::default());
    let copy = open(&path, mac.clone());
    let keys = seats.pop().unwrap().k;
    let review = copy.review_replica_replacement(keys.clone(), mac.clone()).unwrap();
    let keys = copy.replace_replica_writer(keys, review, mac.clone()).unwrap();
    seats.push(Seat::new("copy", copy, mac, keys));
    assert!(seats[2].sync());
    assert!(collection_floor(&seats[2].m, &seats[2].group()) < revision(&signed));
    seats[2].rotate();
    assert!(seats[2].sync());
    agree(&mut seats, &gone, &signed);
}

fn drop_by_rotation(seats: &mut [Seat], kind: &str, signed: &Value) {
    if kind != "honest" { seats[2].lie(revision(signed), signed); }
    assert!(seats[2].sync());
    seats[2].rotate();
    seats[2].sync();
    seats[2].honest();
}

fn last_head(log: &Arc<Mutex<Vec<Value>>>) -> Value { log.lock().unwrap().last().unwrap().clone() }

fn receive_without_sending(seat: &Seat) {
    advance(61_000);
    seat.m.slot_limit.store(1, SeqCst);
    let step = seat.w.run_replica_sync(seat.k.clone(), seat.m.clone(), true, true).unwrap();
    assert!(matches!(step.progress, SyncReplicaProgress::Wait { .. }), "the slot must be refused");
    assert_eq!(seat.m.slot_limit.load(SeqCst), 0);
    assert_ne!(step.pending, 0);
}

fn unsent_tab_in_deleted_folder(kind: &str) {
    let (_dir, mut seats, gone, _) = scene("genuine");
    let w = || "w".to_string();
    seats[0].w.create_folder(w(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    for i in [0, 1, 2, 0, 1, 2] { assert!(seats[i].sync()); }
    let made = seats[1].tab("https://unsent-b.test");
    seats[1].w.move_item(w(), made.clone(), "docs".into(), 0, false).unwrap();
    let log = heads(&seats[0]);
    seats[0].w.delete_folder(w(), "docs".into()).unwrap();
    assert!(seats[0].sync());
    let signed = last_head(&log);
    receive_without_sending(&seats[1]);
    drop_by_rotation(&mut seats, kind, &signed);
    for _ in 0..3 { for s in seats.iter_mut() { s.sync(); } }
    for s in &seats { assert_eq!(count(s, "https://unsent-b.test"), 1, "{} {:?}", s.name, s.errors); }
    agree_after(&mut seats, &gone);
}

fn agree_after(seats: &mut [Seat], gone: &str) {
    for s in seats.iter() {
        assert!(s.errors.is_empty(), "{} {:?}", s.name, s.errors);
        split_test::same_contents(&seats[0].w, &s.w);
        assert!(!tabs(&s.w).contains(&gone.to_owned()), "{}", s.name);
        assert_eq!(s.w.replica_pending().unwrap().edits, 0, "{}", s.name);
    }
}

#[test]
#[ignore]
fn honest_unsent_tab_in_deleted_folder() { unsent_tab_in_deleted_folder("honest"); }

#[test]
#[ignore]
fn early_unsent_tab_in_deleted_folder() { unsent_tab_in_deleted_folder("genuine"); }

#[test]
#[ignore]
fn follower_rotates_and_sponsors_after_carrying_a_deletion() {
    let (dir, mut seats, gone, signed) = scene("genuine");
    drop_by_rotation(&mut seats, "genuine", &signed);
    assert!(seats[1].sync(), "{:?}", seats[1].errors);
    seats[1].rotate();
    assert!(seats[1].sync(), "{:?}", seats[1].errors);
    let d = join(&seats[1], &dir, "d");
    seats.push(d);
    seats[3].tab("https://from-d.test");
    assert!(seats[3].sync());
    seats[1].rotate();
    agree(&mut seats, &gone, &signed);
    for s in &seats { assert_eq!(count(s, "https://from-d.test"), 1); }
}

fn resume_after_a_cut(n: i64) {
    let (dir, mut seats, gone, signed) = scene("genuine");
    drop_by_rotation(&mut seats, "genuine", &signed);
    seats[1].tab("https://unsent-b.test");
    assert!(!released(|| seats[1].sync()));
    assert!(seats[1].w.store.with_replica(|r| Ok(r.forked())).unwrap());
    let mut left = n;
    *seats[1].m.before.lock().unwrap() = Some(Box::new(move |_, url| {
        left -= 1;
        left < 0
    }));
    advance(61_000);
    let first = seats[1].w.run_replica_sync(seats[1].k.clone(), seats[1].m.clone(), true, true);
    seats[1].m.before.lock().unwrap().take();
    assert!(matches!(first, Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
    assert_eq!(seats[1].w.replica_pending().unwrap().edits, 1);
    seats[1].w.store.flush().unwrap();
    seats[1].w = open(&dir.join("b.sqlite"), seats[1].m.clone());
    for s in seats.iter_mut() { s.errors.clear(); }
    agree(&mut seats, &gone, &signed);
    assert_eq!(count(&seats[0], "https://unsent-b.test"), 1);
}

#[test]
#[ignore]
fn resume_survives_a_cut_at_request_0() { resume_after_a_cut(0); }

#[test]
#[ignore]
fn resume_survives_a_cut_at_request_2() { resume_after_a_cut(2); }

#[test]
#[ignore]
fn resume_survives_a_cut_at_request_4() { resume_after_a_cut(4); }

fn refused_resume(route: &'static str, status: u16) -> CoreError {
    let (_dir, mut seats, _, signed) = scene("genuine");
    drop_by_rotation(&mut seats, "genuine", &signed);
    assert!(!released(|| seats[1].sync()));
    assert!(seats[1].w.store.with_replica(|r| Ok(r.rotation_conflict())).unwrap());
    advance(61_000);
    *seats[1].m.old_relay.lock().unwrap() = Some((route, status));
    let error = seats[1].w.run_replica_sync(seats[1].k.clone(), seats[1].m.clone(), true, true).err().unwrap();
    seats[1].m.old_relay.lock().unwrap().take();
    error
}

#[test]
#[ignore]
fn resume_retries_when_the_server_is_unavailable() {
    assert!(matches!(refused_resume("page", 503), CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. }));
}

#[test]
#[ignore]
fn resume_waits_when_the_server_is_busy() {
    assert!(matches!(refused_resume("page", 429), CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { .. }, .. }));
}

#[test]
#[ignore]
fn resume_stops_when_the_server_refuses_this_mac() {
    assert!(matches!(refused_resume("page", 401), CoreError::Sync { kind: crate::SyncFailureKind::ReviewRequired, .. }));
}

#[test]
#[ignore]
fn different_history_stops_again_after_the_network_returns() {
    let (_dir, mut seats, _, signed) = scene("genuine");
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].rotate();
    seats[2].sync();
    seats[2].honest();
    seats[1].tab("https://unsent-b.test");
    assert!(!released(|| seats[1].sync()));
    seats[1].w.store.with_replica(|r| r.swap_fork_evidence()).unwrap();
    for cut in [true, false, true, false] {
        advance(61_000);
        *seats[1].m.before.lock().unwrap() = cut.then(|| Box::new(|_: &str, _: &str| true) as _);
        let error = seats[1].w.run_replica_sync(seats[1].k.clone(), seats[1].m.clone(), true, true).err().unwrap();
        let CoreError::Sync { kind, .. } = error else { panic!() };
        assert!(if cut { matches!(kind, crate::SyncFailureKind::TemporaryNetwork) }
            else { matches!(kind, crate::SyncFailureKind::ReviewRequired) }, "{cut}");
        assert!(seats[1].w.store.with_replica(|r| Ok(r.forked())).unwrap());
    }
}

#[test]
#[ignore]
fn resume_rejects_a_history_other_than_the_saved_one() {
    let (_dir, mut seats, _, signed) = scene("genuine");
    seats[2].lie(revision(&signed), &signed);
    assert!(seats[2].sync());
    seats[2].rotate();
    seats[2].sync();
    seats[2].honest();
    seats[1].tab("https://unsent-b.test");
    assert!(!released(|| seats[1].sync()));
    seats[1].w.store.with_replica(|r| r.swap_fork_evidence()).unwrap();
    for _ in 0..3 {
        assert!(!seats[1].sync());
        assert!(seats[1].w.store.with_replica(|r| Ok(r.forked())).unwrap(), "{:?}", seats[1].errors);
        assert!(seats[1].w.store.with_replica(|r| Ok(r.rotation_conflict())).unwrap());
    }
}

#[path = "page_load_test.rs"]
mod page_load_test;
