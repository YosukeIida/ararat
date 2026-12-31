use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Return { Periodic, PeriodicWithoutAck, AfterFailedPeriodic }

struct Away { w: Arc<WorkspaceStore>, m: Arc<Mac>, group: Arc<SyncGroupAction>, sent: String, later: String, head: u64, _dir: PathBuf }

impl Away {
    fn run(&self, periodic: bool) -> Result<SyncReplicaCycle, CoreError> {
        self.w.run_replica_sync(self.group.credential_bytes().unwrap(), self.m.clone(), periodic, false)
    }
    fn floor(&self) -> u64 { collection_floor(&self.m, &self.group) }
    fn settle(&self) {
        for _ in 0..12 {
            let cycle = self.run(true).unwrap();
            if matches!(cycle.progress, SyncReplicaProgress::Current) && cycle.pending == 0 { return; }
            advance(61_000);
        }
        panic!("sync did not finish");
    }
}

fn add(w: &WorkspaceStore, url: &str) -> String {
    let before = tabs(w);
    w.create_tab("w".into(), url.into()).unwrap();
    tabs(w).into_iter().find(|id| !before.contains(id)).unwrap()
}

fn lose_first_reply(kind: Return, paired: bool) -> Away {
    let (w, m, dir, group) = creator();
    let peer = paired.then(|| {
        let (b, other) = second(&dir, "b");
        let joined = admit(&w, &m, &group, &b, &other, dir.join("before-b").display().to_string());
        install(&joined, &other).unwrap();
        (b, other, joined.1.credential_bytes().unwrap())
    });
    let sync_peer = || if let Some((b, other, keys)) = &peer {
        for _ in 0..12 {
            advance(61_000);
            let cycle = b.run_replica_sync(keys.clone(), other.clone(), true, true).unwrap();
            if matches!(cycle.progress, SyncReplicaProgress::Current) && cycle.pending == 0 { return; }
        }
        panic!("peer did not finish");
    };
    let mut away = Away { w, m, group, sent: String::new(), later: String::new(), head: 0, _dir: dir };
    away.settle();
    sync_peer();
    away.settle();
    for _ in 0..3 {
        advance(11 * 86_400_000);
        sync_peer();
    }
    let before = split_test::relay_head(&away.m, &away.group).0;
    away.sent = add(&away.w, "https://sent.test");
    let acks = away.m.ack_posts.load(SeqCst);
    if kind == Return::AfterFailedPeriodic {
        *away.m.before.lock().unwrap() = Some(Box::new(|_, _| true));
        assert!(away.run(true).is_err());
        *away.m.before.lock().unwrap() = None;
    }
    if kind == Return::PeriodicWithoutAck {
        *away.m.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/ack")));
    }
    *away.m.lose_reply.lock().unwrap() = Some("/commit".into());
    for _ in 0..12 {
        let result = away.run(kind != Return::AfterFailedPeriodic);
        if away.m.lose_reply.lock().unwrap().is_none() {
            assert!(result.is_err());
            break;
        }
        let SyncReplicaProgress::Wait { retry_at_seconds, relay_now_seconds } = result.unwrap().progress else { continue };
        advance((retry_at_seconds - relay_now_seconds + 1) * 1000);
    }
    assert!(away.m.lose_reply.lock().unwrap().is_none());
    *away.m.before.lock().unwrap() = None;
    assert_eq!(away.m.ack_posts.load(SeqCst) > acks, kind == Return::Periodic);
    away.head = split_test::relay_head(&away.m, &away.group).0;
    assert_eq!(away.head, before + 1);
    away.later = add(&away.w, "https://later.test");
    sync_peer();
    advance(61_000);
    away
}

fn stops(kind: Return, paired: bool) {
    let away = lose_first_reply(kind, paired);
    wait_for_floor(away.head, || away.floor());
    let SyncReplicaProgress::Review { review } = away.run(false).unwrap().progress else { panic!("expected review") };
    assert!(matches!(review.reason, SyncResetReason::ClockConflict));
    assert_eq!(review.edits, 2);
    let SyncReplicaProgress::Review { review } = away.run(true).unwrap().progress else { panic!("expected review") };
    for id in [&away.sent, &away.later] { assert!(tabs(&away.w).contains(id)); }
    away.w.confirm_replica_reset(review).unwrap();
    away.settle();
    assert!(tabs(&away.w).contains(&away.sent));
    assert!(!tabs(&away.w).contains(&away.later));
}

#[test]
#[ignore]
fn periodic_return_acknowledges_first_and_resumes_after_a_lost_commit_reply() {
    let away = lose_first_reply(Return::Periodic, false);
    for _ in 0..10 {
        assert!(away.floor() < away.head);
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    away.settle();
    for id in [&away.sent, &away.later] { assert!(tabs(&away.w).contains(id)); }
}

#[test]
#[ignore]
fn return_after_a_failed_periodic_sync_stops_for_review_and_matching_discards_the_later_tab() {
    stops(Return::AfterFailedPeriodic, false);
}

#[test]
#[ignore]
fn return_beside_an_active_mac_stops_for_review_and_matching_discards_the_later_tab() {
    stops(Return::AfterFailedPeriodic, true);
}

#[test]
#[ignore]
fn periodic_return_with_a_failed_ack_stops_for_review_and_matching_discards_the_later_tab() {
    stops(Return::PeriodicWithoutAck, false);
}
