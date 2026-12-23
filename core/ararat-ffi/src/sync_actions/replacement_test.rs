use super::*;
use ararat_core::{model::ItemKind, sync::membership::Proposal};

struct Stopped {
    a: Arc<WorkspaceStore>, mac: Arc<Mac>, ka: Vec<u8>, dir: std::path::PathBuf,
    path: std::path::PathBuf, copy: Arc<Mac>, keys: Vec<u8>, review: crate::sync_actions::SyncReplacementReview,
    branch: Vec<u8>, active: Vec<u8>, latest: Vec<u8>,
}

fn stop(cut: &str, end: &str) -> Stopped {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut keys = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut keys);
    settle_copy(&a, &mac, &mut ka);
    let path = dir.join("copy.sqlite");
    let backup = |from: &std::path::Path, to: &std::path::Path| {
        rusqlite::Connection::open(from).unwrap().execute("VACUUM INTO ?1", [to.to_str().unwrap()]).unwrap();
    };
    backup(&dir.join("b.sqlite"), &path);
    let copy = Arc::new(Mac::default());
    let restored = open(&path, copy.clone());
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let review = restored.review_replica_replacement(keys.clone(), copy.clone()).unwrap();
    assert!(review.reset.is_none());
    let own = restore_replica_group(keys.clone(), other.clone()).unwrap();
    let branch = Proposal::replace(&own.epoch, &own.secrets, &own.device.keys, &DeviceKeys::generate().unwrap(), None).unwrap().roster;
    if cut == "pin" {
        copy.interrupt_pin.store(true, SeqCst);
    } else {
        let route = if cut == "proof" { "/page" } else { "/bootstrap" };
        let mut sent = false;
        *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
            sent |= url.ends_with("/membership");
            sent && url.split('?').next().unwrap().ends_with(route)
        }));
    }
    assert!(restored.replace_replica_writer(keys.clone(), review.clone(), copy.clone()).is_err());
    assert!(!copy.interrupt_pin.load(SeqCst));
    copy.before.lock().unwrap().take();
    drop(restored);
    let winner = Arc::new(Mac::default());
    let writer = open(&dir.join("b.sqlite"), winner.clone());
    let mut current = writer.replace_replica_writer(keys.clone(), review.clone(), winner.clone()).unwrap();
    let active = winner.roster.lock().unwrap().clone().unwrap();
    settle_copy(&writer, &winner, &mut current);
    settle_copy(&a, &mac, &mut ka);
    drop(writer);
    if end == "removed" {
        remove_and_switch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap(),
            &[sync_fixed(review.new_device.clone()).unwrap()]);
        settle_copy(&a, &mac, &mut ka);
    } else {
        advance(86_400_000);
        let fresh = Arc::new(Mac::default());
        let writer = open(&dir.join("b.sqlite"), fresh.clone());
        let next = writer.review_replica_replacement(current.clone(), fresh.clone()).unwrap();
        current = writer.replace_replica_writer(current, next, fresh.clone()).unwrap();
        settle_copy(&writer, &fresh, &mut current);
        settle_copy(&a, &mac, &mut ka);
        if end == "rotated" {
            switch_epoch(&a, &mac, &restore_replica_group(ka.clone(), mac.clone()).unwrap());
            settle_copy(&a, &mac, &mut ka);
        }
    }
    let spare = dir.join("spare.sqlite");
    backup(&path, &spare);
    let reader = Arc::new(Mac::default());
    *reader.pins.lock().unwrap() = copy.pins.lock().unwrap().clone();
    assert!(open(&spare, reader.clone()).replace_replica_writer(keys.clone(), review.clone(), reader.clone()).is_err());
    let latest = reader.roster.lock().unwrap().take().unwrap();
    copy.roster.lock().unwrap().take();
    Stopped { a, mac, ka, dir, path, copy, keys, review, branch, active, latest }
}

fn database(path: &std::path::Path) -> std::collections::BTreeMap<String, Vec<String>> {
    let db = rusqlite::Connection::open(path).unwrap();
    let mut names = db.prepare("SELECT name FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'").unwrap();
    let names: Vec<String> = names.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
    names.into_iter().map(|name| {
        let mut rows = db.prepare(&format!("SELECT * FROM \"{name}\"")).unwrap();
        let count = rows.column_count();
        let mut rows: Vec<String> = rows.query_map([], |r| {
            (0..count).map(|i| r.get::<_, rusqlite::types::Value>(i).map(|v| format!("{v:?}"))).collect::<rusqlite::Result<Vec<_>>>()
        }).unwrap().map(|r| r.unwrap().join("|")).collect();
        rows.sort();
        (name, rows)
    }).collect()
}

impl Stopped {
    fn open(&self) -> Arc<WorkspaceStore> { open(&self.path, self.copy.clone()) }

    fn resume(&self, w: &WorkspaceStore) -> Result<Vec<u8>, CoreError> {
        w.replace_replica_writer(self.keys.clone(), self.review.clone(), self.copy.clone())
    }

    fn refuses(&self, name: &str, body: Vec<u8>) {
        let state = |w: &WorkspaceStore| (w.replica_retired().ok(), w.active_replica_replacement().ok(),
            w.replica_pending().unwrap().edits, w.replica_writer_identity(self.keys.clone()).unwrap().removed);
        let w = self.open();
        let known = state(&w);
        assert_eq!(known.2, 1, "{name}");
        let before = (database(&self.path), self.copy.pins.lock().unwrap().clone());
        for action in ["resume", "refresh", "reset"] {
            *self.copy.roster.lock().unwrap() = Some(body.clone());
            self.copy.replay.store(true, SeqCst);
            let mut answered = false;
            *self.copy.before.lock().unwrap() = Some(Box::new(move |_, url| url.contains("/bootstrap") && std::mem::replace(&mut answered, true)));
            let mut review = self.review.clone();
            let result = match action {
                "refresh" => w.refresh_replica_replacement(self.keys.clone(), review, self.copy.clone()).map(|_| ()),
                "reset" => {
                    review.reset = Some(crate::sync_actions::SyncCopyReset { revision: 1, edits: 1, pin_present: false });
                    w.replace_replica_writer(self.keys.clone(), review, self.copy.clone()).map(|_| ())
                }
                _ => self.resume(&w).map(|_| ()),
            };
            self.copy.before.lock().unwrap().take();
            assert!(!self.copy.replay.load(SeqCst), "{name} {action}");
            assert!(action == "refresh" || result.is_err(), "{name} {action}");
            assert_eq!(state(&w), known, "{name} {action}");
            assert_eq!(*self.copy.pins.lock().unwrap(), before.1, "{name} {action}");
            for (table, rows) in database(&self.path) {
                assert!(before.0[&table] == rows, "{name} {action} changed {table}");
            }
        }
        drop(w);
        assert_eq!(state(&self.open()), known, "{name} reopened");
        self.copy.roster.lock().unwrap().take();
    }

    fn forged(&self) -> Vec<(String, Vec<u8>)> {
        let edit = |change: &dyn Fn(&mut Vec<Value>)| {
            let mut body = decode(&self.latest, LOG_LIMIT).unwrap();
            change(body.as_array_mut().unwrap()[2].as_array_mut().unwrap());
            body
        };
        let count = edit(&|_| ()).as_array().unwrap()[2].as_array().unwrap().len();
        let tip = |mut body: Value| {
            let hash = {
                let entries = body.as_array().unwrap()[2].as_array().unwrap();
                ararat_core::sync::crypto::digest(entries.last().unwrap().as_bytes().unwrap())
            };
            body.as_array_mut().unwrap()[1] = bytes(hash);
            encode(&body)
        };
        let mut out = vec![];
        for index in 0..count {
            out.push((format!("missing {index} of {count}"), encode(&edit(&|e| { e.remove(index); }))));
            if index + 1 < count { out.push((format!("missing {index} with its tip"), tip(edit(&|e| { e.remove(index); })))); }
            let signature = edit(&|e| {
                let mut entry = e[index].as_bytes().unwrap().clone();
                *entry.last_mut().unwrap() ^= 1;
                e[index] = bytes(entry);
            });
            out.push((format!("signature {index}"), tip(signature)));
        }
        out.push(("order".into(), tip(edit(&|e| e.swap(count - 1, count - 2)))));
        out.push(("empty".into(), encode(&edit(&|e| e.clear()))));
        let admitted = decode(&self.active, LOG_LIMIT).unwrap().as_array().unwrap()[2].as_array().unwrap().len();
        out.push(("branch before the approved Mac".into(), tip(edit(&|e| {
            e.truncate(admitted - 1);
            e.push(bytes(self.branch.clone()));
        }))));
        out
    }

    fn rejoin_once(mut self, reason: &str) {
        let w = self.open();
        let error = self.resume(&w).unwrap_err();
        assert!(matches!(&error, CoreError::Sync { message, kind: crate::SyncFailureKind::ReviewRequired } if message == reason), "{error}");
        let after = (database(&self.path), self.copy.pins.lock().unwrap().clone());
        drop(w);
        let w = self.open();
        assert!(w.replica_retired().unwrap());
        assert_ne!(w.active_replica_replacement().unwrap(), Some(self.review.new_device.clone()));
        assert!(self.resume(&w).is_err());
        assert!((database(&self.path), self.copy.pins.lock().unwrap().clone()) == after);
        assert_eq!(w.replica_pending().unwrap().edits, 1);
        let count = |w: &WorkspaceStore| w.store.replica_local().unwrap().items.values()
            .filter(|i| matches!(&i.kind, ItemKind::Tab { url, .. } if url == "https://pending.test")).count();
        assert_eq!((count(&w), count(&self.a)), (1, 0));
        let current = restore_replica_group(self.ka.clone(), self.mac.clone()).unwrap();
        let peer = admit(&self.a, &self.mac, &current, &w, &self.copy, self.dir.join("rejoin").display().to_string());
        install(&peer, &self.copy).unwrap();
        let mut keys = peer.1.credential_bytes().unwrap();
        for _ in 0..3 {
            settle_copy(&w, &self.copy, &mut keys);
            settle_copy(&self.a, &self.mac, &mut self.ka);
        }
        assert_eq!((count(&w), count(&self.a)), (1, 1));
        split_test::same_contents(&w, &self.a);
        assert_eq!(self.copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    }
}

fn forged(cut: &str) {
    let s = stop(cut, "replaced");
    for (name, body) in s.forged() { s.refuses(&name, body); }
    s.rejoin_once("Writer replaced");
}

#[test]
#[ignore]
fn forged_roster_before_proof() { forged("bootstrap"); }

#[test]
#[ignore]
fn forged_roster_after_proof() { forged("proof"); }

#[test]
#[ignore]
fn forged_roster_after_pin() { forged("pin"); }

#[test]
#[ignore]
fn forged_roster_after_retirement() {
    let s = stop("proof", "replaced");
    assert!(s.resume(&s.open()).is_err());
    s.copy.roster.lock().unwrap().take();
    s.refuses("old roster", s.active.clone());
    for (name, body) in s.forged() { s.refuses(&name, body); }
    s.rejoin_once("Writer replaced");
}

fn retirement_write_fails(end: &str) {
    let s = stop("proof", end);
    let sql = |text: &str| rusqlite::Connection::open(&s.path).unwrap().execute_batch(text).unwrap();
    let before = (database(&s.path), s.copy.pins.lock().unwrap().clone());
    sql("CREATE TRIGGER halt BEFORE INSERT ON sync_retirement BEGIN SELECT RAISE(ABORT, 'halt'); END");
    let w = s.open();
    let error = s.resume(&w).unwrap_err().to_string();
    assert!(error.contains("halt"), "{error}");
    assert_eq!(w.active_replica_replacement().unwrap(), Some(s.review.new_device.clone()));
    drop(w);
    sql("DROP TRIGGER halt");
    assert!((database(&s.path), s.copy.pins.lock().unwrap().clone()) == before);
    s.rejoin_once(if end == "removed" { "Signed roster no longer admits this device" } else { "Writer replaced" });
}

#[test]
#[ignore]
fn replaced_write_fails() { retirement_write_fails("replaced"); }

#[test]
#[ignore]
fn removed_write_fails() { retirement_write_fails("removed"); }

#[test]
#[ignore]
fn removed_before_proof() { stop("bootstrap", "removed").rejoin_once("Signed roster no longer admits this device"); }

#[test]
#[ignore]
fn removed_after_pin() { stop("pin", "removed").rejoin_once("Signed roster no longer admits this device"); }

#[test]
#[ignore]
fn rotated_after_replacement() { stop("proof", "rotated").rejoin_once("Writer replaced"); }

#[test]
#[ignore]
fn rotated_after_pin() { stop("pin", "rotated").rejoin_once("Writer replaced"); }

#[test]
#[ignore]
fn accepted_replacement_ignores_the_daily_limit() {
    let (a, mac, dir, group) = creator();
    let mut ka = group.credential_bytes().unwrap();
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("backup-b").display().to_string());
    install(&peer, &other).unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut ka);
    drop(b);
    let replace = |keys: Vec<u8>| {
        let fresh = Arc::new(Mac::default());
        let w = open(&dir.join("b.sqlite"), fresh.clone());
        let review = w.review_replica_replacement(keys.clone(), fresh.clone()).unwrap();
        let result = w.replace_replica_writer(keys, review, fresh.clone());
        (w, fresh, result)
    };
    let (b, other, first) = replace(kb);
    let mut kb = first.unwrap();
    settle_copy(&b, &other, &mut kb);
    settle_copy(&a, &mac, &mut ka);
    drop((a, b));
    let copy = Arc::new(Mac::default());
    let restored = open(&dir.join("a.sqlite"), copy.clone());
    restored.create_tab("w".into(), "https://pending.test".into()).unwrap();
    let review = restored.review_replica_replacement(ka.clone(), copy.clone()).unwrap();
    *copy.lose_reply.lock().unwrap() = Some("/membership".into());
    let mut submitted = false;
    *copy.before.lock().unwrap() = Some(Box::new(move |_, url| {
        submitted |= url.ends_with("/membership");
        submitted && !url.ends_with("/membership")
    }));
    assert!(restored.replace_replica_writer(ka.clone(), review.clone(), copy.clone()).is_err());
    copy.before.lock().unwrap().take();
    drop(restored);
    let (b, other, third) = replace(kb.clone());
    assert!(third.is_err());
    let refused = other.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/membership")).map(|r| r.3).collect::<Vec<_>>();
    assert_eq!(refused, [429]);
    drop(b);
    let restored = open(&dir.join("a.sqlite"), copy.clone());
    let mut new = restored.replace_replica_writer(ka, review, copy.clone()).unwrap();
    assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/membership")).count(), 1);
    settle_copy(&restored, &copy, &mut new);
    assert_eq!(copy.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
}
