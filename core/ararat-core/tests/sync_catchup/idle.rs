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
fn idle_heads_do_not_hide_a_new_checkpoint_roster_or_clear_cursor() {
    let (epoch, genesis, snapshot, mut lineage) = fixture();
    let path = temporary("idle-cut");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let relay = Relay::fixture(&epoch, &[], &snapshot, &[]);
    let round = |relay: &Relay, epoch: &Arc<Epoch>| ordinary(&db, relay, epoch, NOW);
    assert!(round(&relay, &epoch).is_some());
    assert!(round(&relay, &epoch).is_none());
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute("INSERT INTO sync_clear_cursor VALUES (1,0,0)", [])
        .unwrap();
    for _ in 0..3 {
        assert!(round(&relay, &epoch).is_some());
    }
    assert!(db.sync_advance_clear().unwrap().is_none());
    assert!(round(&relay, &epoch).is_some());
    assert!(round(&relay, &epoch).is_none());
    let candidate = [48; 32];
    let mut statement = decode(lineage.last().unwrap(), 4096)
        .unwrap()
        .as_array()
        .unwrap()[0]
        .as_array()
        .unwrap()
        .clone();
    statement[4] = uint(3);
    statement[5] = bytes(epoch.roster_tip());
    statement[13] = array([array([bytes(device(&candidate)), bytes([63; 32])])]);
    admit_candidate(&mut statement, &candidate, bytes([65; 16]));
    lineage.push(signed_revision(
        statement,
        array([text("device"), bytes(device(&A))]),
        &A,
    ));
    let added = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    let relay = Relay::fixture(&added, &[], &snapshot, &[]);
    assert!(round(&relay, &added).is_some());
    assert_eq!(
        db.independent_pins().unwrap().unwrap().roster_hash,
        added.roster_tip()
    );
    assert!(round(&relay, &added).is_none());
    let next = snapshot::seal(
        &added,
        &db.sync_state().unwrap(),
        Purpose::Periodic,
        [41; 16],
        &B,
    )
    .unwrap();
    let relay = Relay::fixture(&added, &[], &next, &[]);
    assert!(round(&relay, &added).is_some());
    assert!(round(&relay, &added).is_none());
}

#[test]
fn the_next_edit_uses_the_new_checkpoint_even_when_no_heads_moved() {
    let (epoch, genesis, snapshot, _) = fixture();
    let path = temporary("idle-checkpoint");
    let (db, mut local) = store(&path, &A, &epoch, &genesis, "Default");
    let receive = |snapshot| {
        let relay = Relay::fixture(&epoch, &[], snapshot, &[]);
        let staged = relay
            .stage(&epoch, db.independent_pins().unwrap().unwrap(), false)
            .unwrap();
        db.install_sync_if_changed(epoch.clone(), staged, NOW)
            .unwrap();
    };
    receive(&snapshot);
    let next = snapshot::seal(
        &epoch,
        &db.sync_state().unwrap(),
        Purpose::Periodic,
        [41; 16],
        &B,
    )
    .unwrap();
    receive(&next);
    db.write_confirmed(local.create_space("w", "Home", "home").unwrap())
        .unwrap();
    assert_eq!(
        seal_outbox(&db, &epoch).header.checkpoint,
        Some(digest(&next.manifest))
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

#[test]
fn a_retired_authors_checkpoint_need_not_be_downloaded_again() {
    use ararat_core::sync::roster::Replacement;
    let (epoch, genesis, base, mut lineage) = fixture();
    let path = temporary("idle-retired");
    let (db, _) = store(&path, &A, &epoch, &genesis, "Default");
    let old = snapshot::seal(
        &epoch,
        &db.sync_state().unwrap(),
        Purpose::Periodic,
        [41; 16],
        &B,
    )
    .unwrap();
    lineage.push(
        epoch
            .roster()
            .self_replacement(
                &B,
                &[70; 32],
                Replacement {
                    seal: [71; 32],
                    final_head: None,
                    handoff_hash: [72; 32],
                },
            )
            .unwrap(),
    );
    let next = Arc::new(
        Epoch::verify_roster(&lineage, GROUP, GENERATION, public_key(&A), &CONTENT).unwrap(),
    );
    let mut relay = Relay::fixture(&next, &[], &base, &[]);
    ordinary(&db, &relay, &next, NOW);
    assert!(ordinary(&db, &relay, &next, NOW).is_none());
    relay
        .responses
        .extend(Relay::fixture(&next, &[], &old, &[]).responses);
    let client = Client::new(&relay, ORIGIN, GROUP, GENERATION, Zeroizing::new(A)).unwrap();
    let staged = CatchUp {
        epoch: &next,
        previous: None,
        read_seed: &epoch_key(&CONTENT, GROUP, next.epoch(), "relay"),
        relay_millis: NOW,
        recovery_approval: None,
    }
    .receive(
        &client,
        db.independent_pins().unwrap().unwrap(),
        false,
        None,
    )
    .unwrap();
    db.install_sync_if_changed(next.clone(), staged, NOW)
        .unwrap();
    relay
        .responses
        .retain(|url, _| !url.contains("/snapshots/"));
    ordinary(&db, &relay, &next, NOW);
}
