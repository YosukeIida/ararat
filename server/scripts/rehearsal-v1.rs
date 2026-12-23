fn send(method: &str, url: &str, headers: Vec<(String, String)>, body: &[u8]) -> (u16, Vec<u8>, Option<u64>) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    std::thread::sleep(std::time::Duration::from_millis(1050));
    advance(0);
    REQS.fetch_add(1, SeqCst);
    let port: u16 = std::env::var("ARARAT_SYNC_HTTP_PORT").unwrap().parse().unwrap();
    let path = url.strip_prefix(ORIGIN).unwrap();
    let mut curl = Command::new("curl");
    curl.args(["--disable", "--silent", "--show-error", "--noproxy", "*", "--proto", "=http",
        "--max-time", "10", "--request", method, "--write-out", "%{http_code}",
        "--url", &format!("http://127.0.0.1:{port}{path}")]);
    for (k, v) in headers { curl.args(["--header", &format!("{k}: {v}")]); }
    if method != "GET" { curl.args(["--header", "Content-Type: application/cbor", "--data-binary", "@-"]); }
    let mut child = curl.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    let mut bytes = out.stdout;
    let status = bytes.split_off(bytes.len() - 3);
    (std::str::from_utf8(&status).unwrap().parse().unwrap(), bytes, None)
}

use std::{fs, path::PathBuf};

fn state_dir() -> PathBuf {
    std::env::var_os("REHEARSAL_STATE").unwrap().into()
}

struct Writer {
    db: Arc<WorkspaceStore>,
    mac: Arc<Mac>,
    credentials: Vec<u8>,
}

impl Writer {
    fn save(&self, name: &str) {
        self.db.store.flush().unwrap();
        let dir = state_dir();
        fs::write(dir.join(name), &self.credentials).unwrap();
        fs::write(dir.join(format!("{name}.pin")), self.mac.pin_read().unwrap().unwrap()).unwrap();
    }

    fn load(name: &str) -> Self {
        let dir = state_dir();
        let mac = Arc::new(Mac::default());
        mac.pin_advance(None, fs::read(dir.join(format!("{name}.pin"))).unwrap()).unwrap();
        let db = open(&dir.join(format!("{name}.sqlite")), mac.clone());
        Self { db, mac, credentials: fs::read(dir.join(name)).unwrap() }
    }

    fn sync(&mut self) -> Arc<SyncGroupAction> {
        let result = run_credential_sync(self.db.clone(), self.credentials.clone(), self.mac.clone(), true).unwrap();
        self.credentials = result.group.credential_bytes().unwrap();
        result.group
    }

    fn join(name: &str, group: &SyncGroupAction) -> Self {
        let dir = state_dir();
        let mac = Arc::new(Mac::default());
        let db = open(&dir.join(format!("{name}.sqlite")), mac.clone());
        let joined = SyncDeviceAction::generate().unwrap().start_recovery(
            group.recovery_phrase().unwrap(), ORIGIN.into(), GENERATION.to_vec(),
            public_key(&OPERATOR).to_vec(), mac.clone(),
        ).unwrap().add(mac.clone()).unwrap();
        let backup = dir.join(format!("{name}.backup")).display().to_string();
        db.initial_sync_backup(backup.clone()).unwrap();
        let preview = |choices| joined.initial_preview(db.clone(), backup.clone(), choices, mac.clone()).unwrap();
        let first = preview("{}".into());
        let choices = if first.readiness { "{}".into() } else {
            let info: serde_json::Value = serde_json::from_str(&first.preview_json).unwrap();
            let map = &info["mapping_options"];
            assert!(map["local"]["profiles"].as_array().unwrap().is_empty());
            let shared = map["shared"]["profiles"].as_array().unwrap();
            assert_eq!(shared.len(), 1);
            let profile = shared[0]["id"].as_str().unwrap();
            serde_json::json!({"directories": { (profile): "Profile 8" }}).to_string()
        };
        let review = preview(choices.clone());
        assert!(review.readiness);
        let lease = joined.initial_acquire(mac.clone()).unwrap();
        let approval = SyncInitialApproval { backup, approval: review.approval, choices, creator: false };
        joined.initial_begin(db.clone(), lease.clone(), approval, mac.clone()).unwrap();
        loop {
            match joined.initial_step(db.clone(), lease.clone(), "w".into(), mac.clone()).unwrap() {
                SyncPublicationStep::Installed { .. } => break,
                SyncPublicationStep::Sent => (),
                _ => panic!("unexpected publication step"),
            }
        }
        Self { db, mac, credentials: joined.credential_bytes().unwrap() }
    }

    fn equal(&self, other: &Self) {
        let rows = self.db.store.sync_state().unwrap().winners();
        assert!(rows == other.db.store.sync_state().unwrap().winners());
        eprintln!("v1 equal records={}", rows.len());
    }

    fn exchange(&mut self, other: &mut Self, phase: &str) -> Arc<SyncGroupAction> {
        for (writer, id) in [(&*self, "a"), (&*other, "b")] {
            writer.db.create_tab("w".into(), format!("https://{id}-{phase}.test/")).unwrap();
            writer.db.store.flush().unwrap();
        }
        self.sync();
        other.sync();
        let group = self.sync();
        other.sync();
        self.equal(other);
        for writer in [self, other] {
            let pending = writer.db.sync_pending().unwrap();
            assert_eq!(pending.queued + pending.sealed, 0);
        }
        eprintln!("v1 {phase} exchanged");
        group
    }
}

#[test]
#[ignore]
fn replacement_before() {
    let (db, mac, group, peer, dir) = setup(3);
    let mut a = Writer { db, mac, credentials: group.credential_bytes().unwrap() };
    let mut b = Writer::join("b", &group);
    let group = a.exchange(&mut b, "before");
    let lost = vec![peer.keys.candidate().unwrap().id.to_vec()];
    let keep = group.removal_candidates(lost.clone()).unwrap().into_iter().filter(|id| id != &lost[0]).collect();
    let path = dir.join("remove").display().to_string();
    let job = group.begin_rotation_upload(a.db.clone(), lost, keep, path.clone(), a.mac.clone()).unwrap();
    let SyncRotationStep::Progress { job, sent, total } = advance_sync_rotation(job, path, a.mac.clone()).unwrap()
        else { panic!("expected an uncommitted removal") };
    assert_eq!(sent, 1);
    a.save("a");
    b.save("b");
    fs::write(dir.join("job"), job).unwrap();
    eprintln!("v1 removal pending {sent}/{total}");
}

#[test]
#[ignore]
fn replacement_after() {
    advance(0);
    let dir = state_dir();
    let mut a = Writer::load("a");
    let mut b = Writer::load("b");
    a.equal(&b);
    let mut job = fs::read(dir.join("job")).unwrap();
    loop {
        match advance_sync_rotation(job, dir.join("remove").display().to_string(), a.mac.clone()).unwrap() {
            SyncRotationStep::Progress { job: next, .. } => job = next,
            SyncRotationStep::Finished { .. } => break,
            SyncRotationStep::Expired => panic!("removal lease expired"),
        }
    }
    a.sync();
    b.sync();
    let group = a.exchange(&mut b, "after");
    assert_eq!(group.epoch.epoch(), 2);
    assert_eq!(group.epoch.roster().active_devices().len(), 2);
    let mut c = Writer::join("c", &group);
    let group = a.sync();
    b.sync();
    c.sync();
    assert_eq!(group.epoch.roster().active_devices().len(), 3);
    a.equal(&b);
    a.equal(&c);
    eprintln!("v1 resumed epoch=2 members=3");
}
