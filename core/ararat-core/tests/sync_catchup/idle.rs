use super::*;

#[test]
fn idle_install_requires_a_stable_local_cut_and_advances_the_writer() {
    use ararat_core::{
        model::{Kind, Op},
        storage::Store,
        sync::clock::{Reading, Sample},
    };
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("idle");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let relay = Relay::fixture(&epoch, &[], &snapshot, &[]);
    let stage = |db: &Store| {
        relay
            .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
            .unwrap()
    };
    let round = |db: &Store| {
        db.install_sync_if_changed(epoch.clone(), stage(db), NOW)
            .unwrap()
    };
    assert!(round(&db).is_some());
    let prior = db.independent_pins().unwrap().unwrap();
    db.sync_record_sample(Sample {
        reading: Reading {
            boot: "fixture".into(),
            monotonic_millis: 1,
        },
        relay_millis: NOW + 10,
    })
    .unwrap();
    assert!(
        db.install_sync_if_changed(epoch.clone(), stage(&db), NOW + 10)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db.independent_pins().unwrap().unwrap().generation,
        prior.generation + 1
    );
    let sql = rusqlite::Connection::open(&path).unwrap();
    let clock: String = sql
        .query_row("SELECT clock FROM sync_configuration", [], |r| r.get(0))
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Clock>(&clock).unwrap().millis,
        NOW + 10
    );
    assert!(round(&db).is_none());
    db.write_confirmed(vec![Op::Put(ararat_core::model::Record::HistoryPurge {
        id: "one".into(),
        profile: ararat_core::model::Profile::Default,
        item: "tab".into(),
        changed_at: 1,
    })])
    .unwrap();
    assert!(round(&db).unwrap().history_purges.contains_key("one"));
    assert!(round(&db).is_none());
    db.write_confirmed(vec![Op::Delete(Kind::HistoryPurge, "one".into())])
        .unwrap();
    assert!(round(&db).unwrap().history_purges.is_empty());
    sql.execute("UPDATE sync_configuration SET paused = 'retry'", [])
        .unwrap();
    assert!(round(&db).is_some());
    assert!(!db.sync_pending().unwrap().paused);
    assert!(round(&db).is_none());
    drop(db);
    let (db, mut local) = reopen(&path);
    assert!(round(&db).is_some());
    assert!(round(&db).is_none());
    let stale = stage(&db);
    db.write_confirmed(local.create_space("owner", "Home", "home").unwrap())
        .unwrap();
    assert!(
        db.install_sync_if_changed(epoch.clone(), stale, NOW)
            .is_err()
    );
    assert!(round(&db).is_some());
    assert!(round(&db).is_some());
    assert_eq!(db.sync_pending().unwrap().queued, 1);
}

#[test]
fn an_idle_writer_still_checks_the_relay_and_fences_a_restored_anchor() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("idle-fence");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let remote = seal(&LogState::default(), &epoch, &B, Vec::new(), NOW);
    let stage = |relay: &Relay| {
        relay
            .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
            .unwrap()
    };
    let idle = Relay::fixture(&epoch, &[], &snapshot, &[]);
    let round = |relay: &Relay| {
        db.install_sync_if_changed(epoch.clone(), stage(relay), NOW)
            .unwrap()
    };
    assert!(round(&idle).is_some());
    assert!(round(&idle).is_none());
    let frozen = stage(&idle);
    let independent = pins(&path).slot.lock().unwrap().take();
    assert!(
        db.install_sync_if_changed(epoch.clone(), frozen, NOW)
            .is_err()
    );
    *pins(&path).slot.lock().unwrap() = independent;
    let updated = Relay::fixture(&epoch, &[end(&remote)], &snapshot, &[&remote]);
    assert!(round(&updated).is_some());
    assert_eq!(db.sync_state().unwrap().heads(), vec![end(&remote)]);
    let old = pins(&path).slot.lock().unwrap().clone().unwrap();
    let staged = stage(&updated);
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("INSERT INTO sync_fence VALUES (1, 'restored')", [])
        .unwrap();
    assert!(
        db.install_sync_if_changed(epoch.clone(), staged, NOW)
            .is_err()
    );
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute("DELETE FROM sync_fence", []).unwrap();
    assert!(round(&updated).is_some());
    let staged = stage(&updated);
    sql.execute("UPDATE sync_anchor SET pins = ?1", [old])
        .unwrap();
    assert!(
        db.install_sync_if_changed(epoch.clone(), staged, NOW)
            .is_err()
    );
    assert_eq!(
        db.writer_state().unwrap(),
        Some(ararat_core::sync::WriterState::Fenced)
    );
}

#[test]
fn idle_archive_follows_the_sample_and_a_damaged_tree_is_reinstalled() {
    use ararat_core::sync::clock::{Reading, Sample};
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("idle-time");
    let (db, mut ws) = store(&path, &A, &epoch, &genesis, "Default");
    let sample = |relay_millis| {
        db.sync_record_sample(Sample {
            reading: Reading {
                boot: "fixture".into(),
                monotonic_millis: 0,
            },
            relay_millis,
        })
        .unwrap()
    };
    sample(NOW);
    let mut ops = ws.create_space("w", "Home", "home").unwrap();
    ops.extend(ws.create_tab("w", "https://idle.test").unwrap());
    let tab = ws.selected("w").unwrap().to_owned();
    ops.extend(ws.create_tab("w", "https://visible.test").unwrap());
    db.write_confirmed(ops).unwrap();
    let batch = seal_outbox(&db, &epoch);
    db.receive_sync(epoch.clone(), batch.header.name, batch.raw.clone(), NOW)
        .unwrap();
    let relay = Relay::fixture(&epoch, &[end(&batch)], &snapshot, &[&batch]);
    let round = |now| ordinary(&db, &relay, &epoch, now);
    let local = round(NOW).unwrap();
    assert!(round(NOW).is_none());
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute(
        "UPDATE records SET body=json_set(body,'$.membership.parent','missing') WHERE kind='item' AND id=?1",
        [&local.spaces[0].today],
    )
    .unwrap();
    let repaired = round(NOW).unwrap();
    repaired.check_tree().unwrap();
    assert!(round(NOW).is_some());
    assert!(round(NOW).is_none());
    db.write_confirmed(ws.close_window("w", false)).unwrap();
    let closed = round(NOW).unwrap();
    assert!(closed.windows.is_empty());
    assert!(
        !db.sync_archive_view(closed.clone())
            .unwrap()
            .is_archived(&tab)
    );
    let later = NOW + 13 * 60 * 60_000;
    sample(later);
    assert!(round(later).is_none());
    assert!(db.sync_archive_view(closed).unwrap().is_archived(&tab));
    assert_eq!(db.sync_pending().unwrap().queued, 0);
}

#[test]
fn idle_profile_creation_and_deletion_cannot_be_hidden_by_the_old_cut() {
    use ararat_core::storage::ProfileDeletionStep::{Begin, Finish};
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("idle-profile");
    let (db, mut local) = store(&path, &A, &epoch, &genesis, "Default");
    db.write_confirmed(local.create_space("w", "Home", "home").unwrap())
        .unwrap();
    let first = seal_outbox(&db, &epoch);
    db.receive_sync(epoch.clone(), first.header.name, first.raw.clone(), NOW)
        .unwrap();
    let relay = Relay::fixture(&epoch, &[end(&first)], &snapshot, &[&first]);
    let round = || ordinary(&db, &relay, &epoch, NOW);
    assert!(round().is_some());
    assert!(round().is_none());
    db.write_confirmed(
        local
            .register_profile_bindings(vec!["Profile 1".into()], false)
            .unwrap(),
    )
    .unwrap();
    let id = local.logical_profile_id("Profile 1").unwrap();
    assert_eq!(round().unwrap().bound_directory(id), Some("Profile 1"));
    db.delete_profile(
        "Profile 1".into(),
        Begin {
            fallback: "Default".into(),
            rule_count: 0,
        },
    )
    .unwrap();
    db.delete_profile("Profile 1".into(), Finish).unwrap();
    assert!(round().unwrap().retired_profiles.contains(&id));
}
