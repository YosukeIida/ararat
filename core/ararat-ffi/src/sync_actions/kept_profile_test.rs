use super::split_test::{
    converge, delete_named_profile, drain, gone_tab, import, pair, same_contents,
};
use super::*;
use ararat_core::model::{ItemKind, ProfileId};

type Seat = (Arc<WorkspaceStore>, Arc<Mac>, Arc<SyncGroupAction>);

fn leave(
    a: &Arc<WorkspaceStore>,
    mac: &Arc<Mac>,
    group: &Arc<SyncGroupAction>,
    away: &[&Arc<SyncGroupAction>],
) -> Arc<SyncGroupAction> {
    let ids: Vec<_> = away
        .iter()
        .map(|g| g.device.keys.candidate().unwrap().id)
        .collect();
    remove_and_switch(a, mac, group, &ids);
    let SyncReplicaProgress::Rotated { credentials } = a
        .run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true)
        .unwrap()
        .progress
    else {
        panic!()
    };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(a, mac, &current), 0);
    current
}

fn keep(info: &SyncInitialPreview, old: ProfileId, pick: &str) -> Option<String> {
    let info: serde_json::Value = serde_json::from_str(&info.preview_json).unwrap();
    let mut choices = info["choices"].clone();
    if choices["kept"].is_null() {
        choices["kept"] = serde_json::json!({ hex(&old.0): "" });
        return Some(choices.to_string());
    }
    let questions = info["questions"].as_array().unwrap();
    let missing: Vec<_> = info["missing"]
        .as_array()
        .map(|m| {
            m.iter()
                .filter_map(|m| m["id"].as_str().or(m.as_str()).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if questions.is_empty() && missing.is_empty() {
        return None;
    }
    for (i, id) in missing.iter().enumerate() {
        choices["directories"][id] = serde_json::json!(format!("Profile 9{i}"));
    }
    for q in questions {
        choices["values"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"key": q["key"], "field": q["field"], "choice": pick}));
    }
    Some(choices.to_string())
}

fn answered(
    old: ProfileId,
    pick: &str,
    preview: &dyn Fn(String) -> SyncInitialPreview,
) -> (SyncInitialPreview, String) {
    let mut next = preview("{}".into());
    assert!(!next.readiness);
    let mut answers = String::from("{}");
    for _ in 0..6 {
        if next.readiness {
            break;
        }
        let Some(more) = keep(&next, old, pick) else {
            break;
        };
        next = preview(more);
        let info: serde_json::Value = serde_json::from_str(&next.preview_json).unwrap();
        answers = info["choices"].to_string();
    }
    assert!(next.readiness, "{}", next.preview_json);
    let again = preview(answers.clone());
    assert_eq!(again.approval, next.approval);
    (again, answers)
}

fn enter(
    a: &Seat,
    b: &Arc<WorkspaceStore>,
    other: &Arc<Mac>,
    backup: PathBuf,
    old: ProfileId,
    phrase: bool,
    pick: &str,
) -> Seat {
    let backup = backup.display().to_string();
    if phrase {
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(
            a.2.recovery_phrase().unwrap(),
            SyncDeployment {
                origin: loopback().into(),
                generation: GENERATION.to_vec(),
                operator: public_key(&OPERATOR).to_vec(),
            },
            other.clone(),
        )
        .unwrap();
        let (ready, choices) = answered(old, pick, &|c| {
            action
                .preview(backup.clone(), c, vec![], other.clone())
                .unwrap()
                .initial
        });
        action
            .confirm(
                b.clone(),
                SyncInitialApproval {
                    backup,
                    approval: ready.approval,
                    choices,
                    creator: false,
                },
                SyncReplicaRecoverySelection {
                    lost: vec![],
                    keep: vec![],
                    reviewed: vec![],
                },
                other.clone(),
            )
            .unwrap();
        let saved = finish_phrase_install(b, other);
        (
            b.clone(),
            other.clone(),
            restore_replica_group(saved, other.clone()).unwrap(),
        )
    } else {
        let j = admit(&a.0, &a.1, &a.2, b, other, backup.clone());
        let (ready, choices) = answered(old, pick, &|c| {
            j.1.join_replica_preview(b.clone(), backup.clone(), c, other.clone())
                .unwrap()
        });
        j.1.install_replica(b.clone(), backup, ready.approval, choices, other.clone())
            .unwrap();
        (b.clone(), other.clone(), j.1)
    }
}

fn settle(seats: &[&Seat]) {
    for _ in 0..4 {
        for s in seats {
            advance(61_000);
            drain(&s.0, &s.1, &s.2);
        }
    }
    for s in seats {
        assert_eq!(s.0.replica_pending().unwrap().edits, 0);
    }
    for pair in seats.windows(2) {
        same_contents(&pair[0].0, &pair[1].0);
    }
}

fn tabs_at(w: &WorkspaceStore, url: &str) -> usize {
    w.store
        .replica_local()
        .unwrap()
        .items
        .values()
        .filter(|i| matches!(&i.kind, ItemKind::Tab { url: u, .. } if u.contains(url)))
        .count()
}

fn kept_rejoin(phrase: bool, count: usize) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, count, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = peer.0.clone();
    b.show_space("w".into(), "named".into()).unwrap();
    let shared = gone_tab(&b, "shared");
    b.make_split(
        "w".into(),
        "tab-00000".into(),
        "tab-00001".into(),
        crate::SplitSide::Right,
    )
    .unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    let directory = view
        .spaces
        .iter()
        .find(|s| s.id == "named")
        .unwrap()
        .profile
        .directory()
        .to_owned();
    let old = view.logical_profile_id(&directory).unwrap();
    let offline = gone_tab(&b, "offline");
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let current = leave(&a, &mac, &group, &[&peer.1]);
    assert!(
        b.run_replica_sync(
            peer.1.credential_bytes().unwrap(),
            other.clone(),
            true,
            true
        )
        .is_err()
    );
    drop((b, peer));
    let b = open(&dir.join("b.sqlite"), other.clone());
    let before = b.store.replica_local().unwrap();
    let owner: Seat = (a, mac, current);
    if count >= 480 {
        return oversized_folder(&owner, &b, &other, &dir, old);
    }
    let joined = enter(&owner, &b, &other, dir.join("kept-b"), old, phrase, "Local");
    let check = |w: &WorkspaceStore, stage: &str| {
        let v = w.store.replica_local().unwrap();
        let new = v.logical_profile_id(&directory).unwrap();
        assert_ne!(new, old, "{stage}");
        assert!(v.is_regular_profile(&directory), "{stage}");
        assert!(v.retired_profiles.contains(&old));
        assert!(
            w.confirmed_profile_directories().is_empty()
                && w.blocked_profile_directories().is_empty()
        );
        assert!(w.pending_profile_deletion().is_none());
        assert!(
            v.history_purges.is_empty(),
            "{stage} {:?}",
            v.history_purges
        );
        for id in [
            &shared,
            &offline,
            &"tab-00000".to_owned(),
            &"tab-00001".to_owned(),
        ] {
            assert_eq!(v.items[id].profile_id, Some(new), "{stage} {id}");
            assert!(!v.is_archived(id), "{stage} {id}");
        }
        assert_eq!(v.selected("w"), before.selected("w"), "{stage}");
        assert_eq!(
            v.space_of(&offline).map(|s| s.id.clone()),
            v.shown_space("w").map(str::to_owned),
            "{stage}"
        );
        assert_eq!(tabs_at(w, "example.com/articles"), count, "{stage}");
        new
    };
    let new = check(&b, "installed");
    drop((b, joined.0));
    let b = open(&dir.join("b.sqlite"), other.clone());
    let directories: Vec<_> = b
        .store
        .replica_local()
        .unwrap()
        .profile_bindings
        .keys()
        .cloned()
        .collect();
    b.register_regular_profiles(directories).unwrap();
    assert_eq!(check(&b, "restarted"), new);
    let joined: Seat = (b, joined.1, joined.2);
    let watch = Arc::new(AtomicU64::new(0));
    if count > 100 {
        let (peer, relay, keys) = (
            owner.0.clone(),
            owner.1.clone(),
            owner.2.credential_bytes().unwrap(),
        );
        let seen = watch.clone();
        *other.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
            if url.ends_with("/commit") && status == 200 {
                peer.run_replica_sync(keys.clone(), relay.clone(), true, false)
                    .unwrap();
                let v = peer.store.replica_local().unwrap();
                v.check_tree().unwrap();
                let lost = v
                    .items
                    .values()
                    .filter(|i| matches!(i.kind, ItemKind::Tab { .. }) && i.profile_id == Some(old))
                    .count();
                let hidden = v
                    .items
                    .values()
                    .filter(|i| {
                        !matches!(i.kind, ItemKind::Container)
                            && i.profile_id == Some(old)
                            && !v.is_archived(&i.id)
                    })
                    .count();
                assert_eq!(tabs_at(&peer, "example.com/articles"), count);
                assert_eq!(
                    v.archive().len(),
                    lost.saturating_sub(1),
                    "every waiting tab is reachable from Archive"
                );
                assert_eq!(hidden, 0);
                seen.fetch_add(1, SeqCst);
            }
        }));
    }
    advance(61_000);
    drain(&joined.0, &joined.1, &joined.2);
    other.hook.lock().unwrap().take();
    if count > 100 {
        assert!(watch.load(SeqCst) > 0);
    }
    settle(&[&owner, &joined]);
    assert_eq!(check(&joined.0, "synced"), new);
    let v = owner.0.store.replica_local().unwrap();
    assert!(v.bound_directory(new).is_some() && v.bound_directory(old).is_none());
    assert_eq!(tabs_at(&owner.0, "example.com/articles"), count);
    assert_eq!(
        v.archive().len(),
        0,
        "{:?}",
        v.archive().iter().map(|i| &i.id).collect::<Vec<_>>()
    );
    let later = gone_tab(&joined.0, "later");
    settle(&[&owner, &joined]);
    assert!(
        owner
            .0
            .store
            .replica_local()
            .unwrap()
            .items
            .contains_key(&later)
    );
}

#[test]
#[ignore]
fn kept_profile_by_pairing() {
    kept_rejoin(false, 3);
}
#[test]
#[ignore]
fn kept_profile_by_phrase() {
    kept_rejoin(true, 3);
}
#[test]
#[ignore]
fn kept_profile_of_900_is_blocked() {
    kept_rejoin(false, 900);
}
#[test]
#[ignore]
fn kept_profile_of_300() {
    kept_rejoin(false, 300);
}
#[test]
#[ignore]
fn kept_profile_of_480_is_blocked() {
    kept_rejoin(false, 480);
}

fn two_macs(concurrent: bool, pick: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 3, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let (c, third) = second(&dir, "c");
    let j = admit(
        &a,
        &mac,
        &group,
        &c,
        &third,
        dir.join("before-c").display().to_string(),
    );
    advance(61_000);
    let first =
        j.1.join_replica_preview(c.clone(), j.2.clone(), "{}".into(), third.clone())
            .unwrap();
    let (approved, answers) = approve_profiles(&first, DEFAULT_PROFILE, |answers| {
        j.1.join_replica_preview(c.clone(), j.2.clone(), answers.clone(), third.clone())
    })
    .unwrap();
    j.1.install_replica(
        c.clone(),
        j.2.clone(),
        approved.approval,
        answers,
        third.clone(),
    )
    .unwrap();
    let seats = [
        (a.clone(), mac.clone(), group.clone()),
        (peer.0.clone(), other.clone(), peer.1.clone()),
        (c.clone(), third.clone(), j.1.clone()),
    ];
    settle(&seats.iter().collect::<Vec<_>>());
    let old = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "named")
        .map(|s| {
            a.store
                .replica_local()
                .unwrap()
                .logical_profile_id(s.profile.directory())
                .unwrap()
        })
        .unwrap();
    for (w, name) in [(&peer.0, "only-b"), (&c, "only-c")] {
        w.show_space("w".into(), "named".into()).unwrap();
        gone_tab(w, name);
    }
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let current = leave(&a, &mac, &group, &[&peer.1, &j.1]);
    for s in &seats[1..] {
        assert!(
            s.0.run_replica_sync(s.2.credential_bytes().unwrap(), s.1.clone(), true, true)
                .is_err()
        );
    }
    drop((seats, peer, j, c));
    let owner: Seat = (a, mac, current);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let c = open(&dir.join("c.sqlite"), third.clone());
    let sb = enter(&owner, &b, &other, dir.join("kept-b"), old, false, pick);
    if !concurrent {
        advance(61_000);
        drain(&sb.0, &sb.1, &sb.2);
    }
    let sc = enter(&owner, &c, &third, dir.join("kept-c"), old, false, pick);
    settle(&[&owner, &sb, &sc]);
    for s in [&owner, &sb, &sc] {
        assert_eq!(tabs_at(&s.0, "example.com/articles"), 3);
        assert_eq!(tabs_at(&s.0, "only-b"), 1);
        assert_eq!(tabs_at(&s.0, "only-c"), 1);
    }
}

#[test]
#[ignore]
fn kept_twice_in_turn() {
    two_macs(false, "Local");
}
#[test]
#[ignore]
fn kept_twice_in_turn_shared() {
    two_macs(false, "Remote");
}
#[test]
#[ignore]
fn kept_twice_at_once() {
    two_macs(true, "Local");
}

fn oversized_folder(
    owner: &Seat,
    b: &Arc<WorkspaceStore>,
    other: &Arc<Mac>,
    dir: &std::path::Path,
    old: ProfileId,
) {
    let j = admit(
        &owner.0,
        &owner.1,
        &owner.2,
        b,
        other,
        dir.join("kept-b").display().to_string(),
    );
    let preview = |choices| {
        j.1.join_replica_preview(b.clone(), j.2.clone(), choices, other.clone())
            .unwrap()
    };
    let blocked = preview(keep(&preview("{}".into()), old, "Local").unwrap());
    assert!(!blocked.readiness);
    let info: serde_json::Value = serde_json::from_str(&blocked.preview_json).unwrap();
    assert!(
        info["oversized"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["key"]["id"] == "folder"),
        "{info}"
    );
}

fn many_loose(count: usize, foldered: usize) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, foldered, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = peer.0.clone();
    b.show_space("w".into(), "named".into()).unwrap();
    for i in 0..count {
        b.create_tab("w".into(), format!("https://loose.test/{i}"))
            .unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    let old = view
        .logical_profile_id(
            view.spaces
                .iter()
                .find(|s| s.id == "named")
                .unwrap()
                .profile
                .directory(),
        )
        .unwrap();
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let current = leave(&a, &mac, &group, &[&peer.1]);
    assert!(
        b.run_replica_sync(
            peer.1.credential_bytes().unwrap(),
            other.clone(),
            true,
            true
        )
        .is_err()
    );
    drop((b, peer));
    let b = open(&dir.join("b.sqlite"), other.clone());
    let owner: Seat = (a, mac, current);
    if foldered >= 480 {
        return oversized_folder(&owner, &b, &other, &dir, old);
    }
    let joined = enter(&owner, &b, &other, dir.join("kept-b"), old, false, "Local");
    let (peer, relay, keys) = (
        owner.0.clone(),
        owner.1.clone(),
        owner.2.credential_bytes().unwrap(),
    );
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if url.ends_with("/commit") && status == 200 {
            peer.run_replica_sync(keys.clone(), relay.clone(), true, false)
                .unwrap();
            let v = peer.store.replica_local().unwrap();
            v.check_tree().unwrap();
            assert_eq!(tabs_at(&peer, "loose.test"), count);
        }
    }));
    advance(61_000);
    drain(&joined.0, &joined.1, &joined.2);
    other.hook.lock().unwrap().take();
    let later = gone_tab(&joined.0, "later");
    for _ in 0..3 {
        for s in [&owner, &joined] {
            advance(61_000);
            drain(&s.0, &s.1, &s.2);
        }
    }
    let v = owner.0.store.replica_local().unwrap();
    assert!(v.items.contains_key(&later));
    assert_eq!(tabs_at(&owner.0, "loose.test"), count);
    settle(&[&owner, &joined]);
    assert_eq!(v.archive().len(), 0);
}
#[test]
#[ignore]
fn kept_loose_tabs_in_batches() {
    many_loose(500, 60);
}
#[test]
#[ignore]
fn oversized_folder_blocks_approval_even_with_a_loose_tab() {
    many_loose(1, 480);
}

fn away_with(
    prepare: impl Fn(&WorkspaceStore),
) -> (Seat, Arc<WorkspaceStore>, Arc<Mac>, PathBuf, ProfileId) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 3, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = peer.0.clone();
    let view = b.store.replica_local().unwrap();
    let old = view
        .logical_profile_id(
            view.spaces
                .iter()
                .find(|s| s.id == "named")
                .unwrap()
                .profile
                .directory(),
        )
        .unwrap();
    prepare(&b);
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let current = leave(&a, &mac, &group, &[&peer.1]);
    assert!(
        b.run_replica_sync(
            peer.1.credential_bytes().unwrap(),
            other.clone(),
            true,
            true
        )
        .is_err()
    );
    drop((b, peer));
    let b = open(&dir.join("b.sqlite"), other.clone());
    ((a, mac, current), b, other, dir, old)
}

#[test]
#[ignore]
fn kept_selection_follows_a_shared_answer() {
    let (owner, b, other, dir, old) = away_with(|b| {
        b.show_space("w".into(), "named".into()).unwrap();
        b.select_item("w".into(), "tab-00000".into()).unwrap();
    });
    owner
        .0
        .restore_item("w".into(), "tab-00000".into(), Some("Default".into()))
        .unwrap();
    advance(61_000);
    drain(&owner.0, &owner.1, &owner.2);
    let check = || {
        let v = b.store.replica_local().unwrap();
        assert_eq!(v.selected("w"), Some("tab-00000"));
        assert_eq!(
            v.shown_space("w"),
            Some(v.space_of("tab-00000").unwrap().id.as_str())
        );
    };
    let joined = enter(&owner, &b, &other, dir.join("kept-b"), old, false, "Remote");
    check();
    let changes = b.take_sync_page_changes();
    assert_eq!(changes.selections["w"], "tab-00000");
    let candidate = b.restoration_candidate("w".into()).unwrap();
    assert_eq!(candidate.space, b.shown_space("w".into()).unwrap());
    b.live_open("w".into(), candidate.id, candidate.url).unwrap();
    assert_eq!(b.snapshot("w".into()).selected_id.as_deref(), Some("tab-00000"));
    settle(&[&owner, &joined]);
    check();
}

#[test]
#[ignore]
fn kept_again_after_a_second_deletion() {
    let (owner, b, other, dir, old) = away_with(|_| {});
    let joined = enter(&owner, &b, &other, dir.join("kept-b"), old, false, "Local");
    settle(&[&owner, &joined]);
    let first = b.store.replica_local().unwrap();
    let new = first.items["tab-00000"].profile_id.unwrap();
    assert_ne!(new, old);
    let a = &owner.0;
    let v = a.store.replica_local().unwrap();
    let directory = v.bound_directory(new).unwrap().to_owned();
    a.show_space("w".into(), "home".into()).unwrap();
    for space in v
        .spaces
        .iter()
        .filter(|s| s.profile.directory() == directory)
    {
        a.live_delete_space("w".into(), space.id.clone()).unwrap();
    }
    let plan = a.preview_profile_deletion(directory.clone(), vec![]).unwrap();
    a.begin_profile_deletion(plan).unwrap();
    a.finish_profile_deletion(directory).unwrap();
    advance(61_000);
    drain(a, &owner.1, &owner.2);
    let current = leave(a, &owner.1, &owner.2, &[&joined.2]);
    assert!(
        b.run_replica_sync(
            joined.2.credential_bytes().unwrap(),
            other.clone(),
            true,
            true
        )
        .is_err()
    );
    let owner: Seat = (owner.0.clone(), owner.1.clone(), current);
    let again = enter(&owner, &b, &other, dir.join("kept-b2"), new, true, "Local");
    settle(&[&owner, &again]);
    let v = b.store.replica_local().unwrap();
    let last = v.items["tab-00000"].profile_id.unwrap();
    assert!(last != old && last != new && !v.is_archived("tab-00000"));
    assert!(v.retired_profiles.contains(&old) && v.retired_profiles.contains(&new));
    assert_eq!(v.bound_directory(last), first.bound_directory(new));
    assert_eq!(tabs_at(&owner.0, "example.com/articles"), 3);
}

#[test]
#[ignore]
fn kept_answer_is_refused_after_a_local_edit() {
    let (owner, b, other, dir, old) = away_with(|_| {});
    let backup = dir.join("kept-b").display().to_string();
    let j = admit(&owner.0, &owner.1, &owner.2, &b, &other, backup.clone());
    let (ready, choices) = answered(old, "Local", &|c| {
        j.1.join_replica_preview(b.clone(), backup.clone(), c, other.clone())
            .unwrap()
    });
    let tab = gone_tab(&b, "late");
    let install = |approval: &Vec<u8>, choices: &String| {
        j.1.install_replica(
            b.clone(),
            backup.clone(),
            approval.clone(),
            choices.clone(),
            other.clone(),
        )
    };
    assert!(install(&ready.approval, &choices).is_err());
    let v = b.store.replica_local().unwrap();
    assert!(
        v.items.contains_key(&tab)
            && v.bound_directory(old).is_some()
            && !v.retired_profiles.contains(&old)
    );
    let raw = serde_json::json!({"kept": {hex(&old.0): ""}}).to_string();
    assert!(install(&ready.approval, &raw).is_err());
}

fn kept_archive(phrase: bool) {
    let (owner, b, other, dir, old) = away_with(|b| {
        b.show_space("w".into(), "home".into()).unwrap();
        b.live_delete_space("w".into(), "named".into()).unwrap();
    });
    let joined = enter(&owner, &b, &other, dir.join("kept-b"), old, phrase, "Local");
    settle(&[&owner, &joined]);
    for seat in [&owner, &joined] {
        let view = seat.0.store.replica_local().unwrap();
        let new = view.items["tab-00000"].profile_id.unwrap();
        assert_ne!(new, old);
        assert!(view.retired_profiles.contains(&old));
        assert!(view.profile_bindings.values().any(|id| *id == new));
        assert!(
            view.spaces
                .iter()
                .all(|s| view.logical_profile_id(s.profile.directory()) != Some(new))
        );
        for id in ["tab-00000", "tab-00001", "tab-00002"] {
            assert!(view.is_archived(id));
            assert_eq!(view.items[id].profile_id, Some(new));
        }
    }
}

#[test]
#[ignore]
fn kept_archive_by_pairing() {
    kept_archive(false);
}

#[test]
#[ignore]
fn kept_archive_by_phrase() {
    kept_archive(true);
}

fn folder_near_the_limit(members: usize, count: usize) {
    let (a, mac, dir, group, peer, other) = pair();
    let mut extra = vec![];
    for n in 0..members - 2 {
        let (c, third) = second(&dir, &format!("x{n}"));
        let j = admit(&a, &mac, &group, &c, &third, dir.join(format!("before-x{n}")).display().to_string());
        advance(61_000);
        let preview = |x| j.1.join_replica_preview(c.clone(), j.2.clone(), x, third.clone());
        let first = preview("{}".into()).unwrap();
        let (approved, answers) = approve_profiles(&first, DEFAULT_PROFILE, |x| preview(x.clone())).unwrap();
        j.1.install_replica(c.clone(), j.2.clone(), approved.approval, answers, third.clone()).unwrap();
        drain(&c, &third, &j.1);
        advance(61_000);
        drain(&a, &mac, &group);
        extra.push((c, third, j));
    }
    import(&a, count, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let old = peer.0.store.replica_local().unwrap().items["folder"].profile_id.unwrap();
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let current = leave(&a, &mac, &group, &[&peer.1]);
    let _ = peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true);
    drop(peer);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let backup = dir.join("kept-b").display().to_string();
    let j = admit(&a, &mac, &current, &b, &other, backup.clone());
    let preview = |x| j.1.join_replica_preview(b.clone(), backup.clone(), x, other.clone()).unwrap();
    let mut next = preview("{}".into());
    for _ in 0..5 {
        let Some(more) = keep(&next, old, "Local").filter(|_| !next.readiness) else { break };
        next = preview(more);
    }
    let info: serde_json::Value = serde_json::from_str(&next.preview_json).unwrap();
    if !next.readiness {
        assert_eq!(info["oversized"][0]["key"]["id"], "folder");
        return;
    }
    j.1.install_replica(b.clone(), backup.clone(), next.approval, info["choices"].to_string(), other.clone()).unwrap();
    for _ in 0..4 {
        for s in [(&b, &other, &j.1), (&a, &mac, &current)] {
            advance(61_000);
            drain(s.0, s.1, s.2);
        }
    }
    assert_eq!(b.replica_pending().unwrap().edits, 0, "an approved folder was held as oversized");
    assert_eq!(a.store.replica_local().unwrap().archive().len(), 0);
}

#[test]
#[ignore]
fn kept_folder_of_335_with_three_macs() {
    folder_near_the_limit(3, 335);
}
#[test]
#[ignore]
fn kept_folder_of_335_with_four_macs() {
    folder_near_the_limit(4, 335);
}
#[test]
#[ignore]
fn kept_folder_of_280_with_five_macs() {
    folder_near_the_limit(5, 280);
}
#[test]
#[ignore]
fn kept_folder_of_300_with_five_macs() {
    folder_near_the_limit(5, 300);
}
