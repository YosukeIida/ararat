use super::*;

#[derive(Clone, Copy)]
enum FirstCopy {
    Active,
    Removed,
    Replaced,
    ReplacedTwiceRemoved,
    PairedAgainRemoved,
}

struct Restored {
    a: Arc<WorkspaceStore>,
    owner: Arc<Mac>,
    ka: Vec<u8>,
    mac: Arc<Mac>,
    kb: Vec<u8>,
    dir: PathBuf,
    path: PathBuf,
}

fn device(keys: &[u8]) -> Device {
    sync_fixed(sync_credential_device(keys.to_vec()).unwrap()).unwrap()
}

fn add_tab(store: &WorkspaceStore, url: &str) -> String {
    let before = tabs(store);
    store.create_tab("w".into(), url.into()).unwrap();
    tabs(store).into_iter().find(|id| !before.contains(id)).unwrap()
}

fn copy_database(from: &std::path::Path, to: &std::path::Path) {
    rusqlite::Connection::open(from).unwrap().execute("VACUUM INTO ?1", [to.to_str().unwrap()]).unwrap();
}

impl Restored {
    fn once() -> Self {
        let (a, owner, dir, group) = creator();
        let mut ka = group.credential_bytes().unwrap();
        let (b, mac) = second(&dir, "b");
        let peer = admit(&a, &owner, &group, &b, &mac, dir.join("before-b").display().to_string());
        install(&peer, &mac).unwrap();
        let mut kb = peer.1.credential_bytes().unwrap();
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        settle_copy(&b, &mac, &mut kb);
        copy_database(&dir.join("b.sqlite"), &dir.join("backup.sqlite"));
        add_tab(&b, "https://edited.test");
        settle_copy(&b, &mac, &mut kb);
        settle_copy(&a, &owner, &mut ka);
        drop(b);
        let mut restored = Self { a, owner, ka, mac, kb, path: dir.join("b.sqlite"), dir };
        let first = restored.restore("first");
        add_tab(&first, "https://first.test");
        restored.stops(&first);
        let review = first.review_replica_replacement(restored.kb.clone(), restored.mac.clone()).unwrap();
        restored.kb = first.replace_replica_writer(restored.kb.clone(), review, restored.mac.clone()).unwrap();
        settle_copy(&first, &restored.mac, &mut restored.kb);
        settle_copy(&restored.a, &restored.owner, &mut restored.ka);
        restored
    }

    fn move_current(&mut self) {
        let mac = Arc::new(Mac::default());
        let moved = open(&self.path, mac.clone());
        let review = moved.review_replica_replacement(self.kb.clone(), mac.clone()).unwrap();
        self.kb = moved.replace_replica_writer(self.kb.clone(), review, mac.clone()).unwrap();
        self.mac = mac;
        settle_copy(&moved, &self.mac, &mut self.kb);
        settle_copy(&self.a, &self.owner, &mut self.ka);
    }

    fn remove_current(&mut self) {
        remove_and_switch(&self.a, &self.owner, &self.group(), &[device(&self.kb)]);
        settle_copy(&self.a, &self.owner, &mut self.ka);
    }

    fn restore(&mut self, name: &str) -> Arc<WorkspaceStore> {
        self.path = self.dir.join(format!("{name}.sqlite"));
        std::fs::copy(self.dir.join("backup.sqlite"), &self.path).unwrap();
        open(&self.path, self.mac.clone())
    }

    fn group(&self) -> Arc<SyncGroupAction> {
        restore_replica_group(self.ka.clone(), self.owner.clone()).unwrap()
    }

    fn stops(&self, store: &WorkspaceStore) {
        advance(61_000);
        let error = store.run_replica_sync(self.kb.clone(), self.mac.clone(), true, true).err().unwrap().to_string();
        assert!(error.contains("Restored sync writer"), "{error}");
        assert!(!store.replica_retired().unwrap_or(false));
    }

    fn reports(&self, store: Arc<WorkspaceStore>, removed: bool) -> Arc<WorkspaceStore> {
        let message = if removed { "Signed roster no longer admits this device" } else { "Writer replaced" };
        for _ in 0..2 {
            let error = store.review_replica_replacement(self.kb.clone(), self.mac.clone()).err().unwrap();
            assert!(matches!(&error, CoreError::Sync { message: m, kind: crate::SyncFailureKind::ReviewRequired } if m == message), "{error}");
        }
        drop(store);
        let store = open(&self.path, self.mac.clone());
        assert!(store.replica_retired().unwrap());
        assert_eq!(store.replica_writer_identity(self.kb.clone()).unwrap().removed, removed);
        store
    }

    fn rejoin(&mut self, store: &Arc<WorkspaceStore>, phrase: bool, name: &str, made: &[String]) {
        advance(61_000);
        let backup = self.dir.join(name).display().to_string();
        self.kb = if phrase {
            stage_recovery(store, &self.mac, &self.group(), backup, vec![]).unwrap();
            finish_phrase_install(store, &self.mac)
        } else {
            let peer = admit(&self.a, &self.owner, &self.group(), store, &self.mac, backup);
            install(&peer, &self.mac).unwrap();
            peer.1.credential_bytes().unwrap()
        };
        for _ in 0..2 {
            settle_copy(store, &self.mac, &mut self.kb);
            settle_copy(&self.a, &self.owner, &mut self.ka);
        }
        for id in made {
            for store in [&self.a, store] {
                assert_eq!(tabs(store).iter().filter(|tab| *tab == id).count(), 1);
            }
        }
        split_test::same_contents(&self.a, store);
    }
}

fn restore_again(first: FirstCopy, phrase: bool) {
    let mut s = Restored::once();
    match first {
        FirstCopy::Active => *s.mac.pins.lock().unwrap() = None,
        FirstCopy::Removed => s.remove_current(),
        FirstCopy::ReplacedTwiceRemoved => {
            s.move_current();
            s.remove_current();
        }
        FirstCopy::PairedAgainRemoved => {
            let old = device(&s.kb);
            *s.mac.pins.lock().unwrap() = None;
            let store = s.restore("again");
            s.stops(&store);
            let store = s.reports(store, false);
            s.rejoin(&store, false, "before-again", &[]);
            assert!(s.group().epoch.roster().active_devices().iter().any(|(id, _)| *id == old));
            s.remove_current();
        }
        FirstCopy::Replaced => {
            let path = s.dir.join("moved.sqlite");
            copy_database(&s.dir.join("first.sqlite"), &path);
            let mac = Arc::new(Mac::default());
            let moved = open(&path, mac.clone());
            let review = moved.review_replica_replacement(s.kb.clone(), mac.clone()).unwrap();
            let mut keys = moved.replace_replica_writer(s.kb.clone(), review, mac.clone()).unwrap();
            settle_copy(&moved, &mac, &mut keys);
            settle_copy(&s.a, &s.owner, &mut s.ka);
        }
    }
    for (name, removed) in [("second", !matches!(first, FirstCopy::Active | FirstCopy::Replaced)), ("third", false)] {
        let store = s.restore(name);
        let mut made = vec![add_tab(&store, &format!("https://{name}.test"))];
        s.stops(&store);
        let store = s.reports(store, removed);
        made.push(add_tab(&store, &format!("https://{name}-reopened.test")));
        s.rejoin(&store, phrase, &format!("before-{name}"), &made);
    }
}

#[test]
#[ignore]
fn active_pair() { restore_again(FirstCopy::Active, false); }

#[test]
#[ignore]
fn active_phrase() { restore_again(FirstCopy::Active, true); }

#[test]
#[ignore]
fn removed_pair() { restore_again(FirstCopy::Removed, false); }

#[test]
#[ignore]
fn removed_phrase() { restore_again(FirstCopy::Removed, true); }

#[test]
#[ignore]
fn replaced_pair() { restore_again(FirstCopy::Replaced, false); }

#[test]
#[ignore]
fn replaced_phrase() { restore_again(FirstCopy::Replaced, true); }

#[test]
#[ignore]
fn twice_removed_pair() { restore_again(FirstCopy::ReplacedTwiceRemoved, false); }

#[test]
#[ignore]
fn twice_removed_phrase() { restore_again(FirstCopy::ReplacedTwiceRemoved, true); }

#[test]
#[ignore]
fn paired_again_removed_pair() { restore_again(FirstCopy::PairedAgainRemoved, false); }

#[test]
#[ignore]
fn paired_again_removed_phrase() { restore_again(FirstCopy::PairedAgainRemoved, true); }

#[test]
#[ignore]
fn twice_removed_without_pin() {
    let mut s = Restored::once();
    s.move_current();
    s.remove_current();
    *s.mac.pins.lock().unwrap() = None;
    let store = s.restore("second");
    let made = vec![add_tab(&store, "https://second.test")];
    let store = s.reports(store, true);
    s.rejoin(&store, false, "before-second", &made);
}

#[test]
#[ignore]
fn new_group_accepts_a_copy_from_before_an_earlier_replacement() {
    let mut s = Restored::once();
    let group = s.group().epoch.group();
    let current = open(&s.path, s.mac.clone());
    check_retired(&current, &s.mac, group, s.kb.clone()).unwrap();
    drop(current);
    let store = s.restore("again");
    add_tab(&store, "https://unsent.test");
    check_retired(&store, &s.mac, group, s.kb.clone()).unwrap();
    assert!(store.replica_retired().unwrap());
    let mut deployment = s.group().deployment();
    deployment.generation = vec![44; 16];
    let backup = s.dir.join("before-new").display().to_string();
    store.prepare_new_group(deployment, Some(s.kb.clone()), backup, None, None).unwrap();
}

#[path = "replace_again_test.rs"]
mod replace_again_test;
