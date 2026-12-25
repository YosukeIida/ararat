use super::*;

#[test]
#[ignore]
fn phrase_during_first_upload() {
    join_during_upload(false);
}

#[test]
#[ignore]
fn phrase_during_first_upload_with_restart() {
    join_during_upload(true);
}

fn join_during_upload(restart: bool) {
    let (mut a, mac, dir, group, backup) = prepare_creator_with_tabs(500);
    let preview = group
        .replica_preview(backup.clone(), "{}".into(), mac.clone())
        .unwrap();
    group
        .install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone())
        .unwrap();
    let original = tabs(&a);
    assert_eq!(original.len(), 500);
    let mut ka = group.credential_bytes().unwrap();
    a.schedule_replica(ka.clone(), mac.clone(), true).unwrap();
    advance(61_000);
    let now = NOW.load(SeqCst) / 1000;
    let midnight = (now / 86400 + 1) * 86400;
    let sender = Arc::downgrade(&mac);
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if url.ends_with("/commit") && status == 200 {
            sender
                .upgrade()
                .unwrap()
                .refusal
                .lock()
                .unwrap()
                .replace(uint(midnight - now));
        }
    }));
    let cycle = a.run_replica_sync(ka.clone(), mac.clone(), false, true).unwrap();
    mac.hook.lock().unwrap().take();
    assert!(matches!(cycle.limit, Some(SyncSendLimit::Ordinary { reset }) if reset == midnight));
    assert!(
        matches!(cycle.progress, SyncReplicaProgress::Wait { retry_at_seconds, .. } if retry_at_seconds == midnight)
    );
    assert!((1..500).contains(&cycle.pending_items));

    advance(61_000);
    let (mut b, other) = second(&dir, "b");
    other.commit_bodies.lock().unwrap().replace(vec![]);
    stage_recovery(
        &b,
        &other,
        &group,
        dir.join("before-b").display().to_string(),
        vec![],
    )
    .unwrap();
    let mut kb = finish_phrase_install(&b, &other);
    let received = tabs(&b);
    let partial: Vec<_> = original.iter().filter(|id| received.contains(id)).collect();
    assert_eq!(partial.len() as u64 + cycle.pending_items, 500);
    let edited = partial[0];
    b.rename_tab("w".into(), edited.clone(), "During upload".into())
        .unwrap();
    if restart {
        drop(a);
        drop(b);
        a = open(&dir.join("a.sqlite"), mac.clone());
        b = open(&dir.join("b.sqlite"), other.clone());
    }
    settle_copy(&b, &other, &mut kb);
    assert!(NOW.load(SeqCst) < midnight * 1000);
    let commits = other.commit_bodies.lock().unwrap().take().unwrap();
    let keys = ararat_core::sync::crypto::item::ItemKeys::new(
        &group.secrets.content,
        group.epoch.group(),
        group.epoch_number(),
    );
    let renamed = bytes(keys.name("item", edited));
    let mut sent_edit = false;
    for body in commits {
        let commit = decode(&body, LOG_LIMIT).unwrap();
        for row in commit.as_array().unwrap()[1].as_array().unwrap() {
            let header = row.as_array().unwrap()[0].as_array().unwrap()[0]
                .as_array()
                .unwrap();
            sent_edit |= header[5] == renamed;
            assert_eq!(header[8], Value::Bool(false));
        }
    }

    assert!(sent_edit);

    NOW.store((midnight + 1) * 1000, SeqCst);
    settle_copy(&a, &mac, &mut ka);
    settle_copy(&b, &other, &mut kb);
    assert!(NOW.load(SeqCst) / 1000 < midnight + 86400);
    let check = |store: &WorkspaceStore| {
        let view = store.store.replica_local().unwrap();

        for id in &original {
            assert!(
                matches!(view.items[id].kind, ararat_core::model::ItemKind::Tab { .. })
                    && !view.is_archived(id),
                "missing tab {id}"
            );
        }
        assert_eq!(view.items[edited].title.as_deref(), Some("During upload"));
    };
    check(&a);
    check(&b);
    split_test::same_contents(&a, &b);

    advance(61_000);
    let (c, third) = second(&dir, "c");
    stage_recovery(
        &c,
        &third,
        &group,
        dir.join("before-c").display().to_string(),
        vec![],
    )
    .unwrap();
    finish_phrase_install(&c, &third);
    check(&c);
}
