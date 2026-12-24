use super::*;
use crate::{Destination, Profile, SpaceTarget};

fn target(name: &str) -> Destination {
    Destination::Space(SpaceTarget::Space(name.into()))
}

fn stored(w: &WorkspaceStore) -> Destination {
    w.routing().rules.into_iter().find(|r| r.id == "probe").unwrap().destination
}

fn add_rule(w: &WorkspaceStore) {
    import(w, 2, "pin-named");
    let view = w.store.replica_local().unwrap();
    let owner = view.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory();
    w.create_space_in_profile("w".into(), "Safe".into(), "safe".into(), owner.into()).unwrap();
    w.add_rule("w".into(), crate::Rule {
        id: "probe".into(),
        conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: "probe.test".into() }],
        destination: target("named"),
        profile: Profile::Named(owner.into()),
    }).unwrap();
}

fn reimport(w: &WorkspaceStore) {
    add_rule(w);
    import_data(w, other_profile_import(2));
    assert_eq!(stored(w), target("named"));
    assert_eq!(w.route("https://probe.test/".into()).destination, target("safe"));
}

fn edit_after_preview(w: &WorkspaceStore) {
    let mut rule = w.routing().rules.into_iter().find(|r| r.id == "probe").unwrap();
    rule.conditions[0].text = "after.test".into();
    w.edit_rule("w".into(), rule).unwrap();
}

fn check_edit(w: &WorkspaceStore) {
    let view = w.store.replica_local().unwrap();
    assert_eq!(view.routing_rules["probe"].rule.conditions[0].text, "after.test");
    assert_eq!(stored(w), target("named"));
}

pub(super) fn publish(w: &Arc<WorkspaceStore>, mac: &Arc<Mac>, dir: &std::path::Path, edit: bool) -> Result<Arc<SyncGroupAction>, CoreError> {
    let before = stored(w);
    let backup = dir.join("initial").display().to_string();
    let g = w.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    let review = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    assert!(review.readiness, "{}", review.preview_json);
    assert_eq!(stored(w), before);
    if edit { edit_after_preview(w); }
    group.install_replica(w.clone(), backup, review.approval, "{}".into(), mac.clone())?;
    Ok(group)
}

pub(super) fn check_late(w: &Arc<WorkspaceStore>, mac: &Arc<Mac>, dir: &std::path::Path, group: &Arc<SyncGroupAction>, expected: &str) {
    advance(61_000);
    assert_eq!(drain(w, mac, group), 0);
    let default = w.store.replica_local().unwrap().logical_profile_id("Default").unwrap();
    let (late, third) = second(dir, "late-rule");
    let joined = admit(w, mac, group, &late, &third, dir.join("before-late-rule").display().to_string());
    install_with_profile(&joined, &third, default).unwrap();
    assert_eq!(drain(&late, &third, &joined.1), 0);
    for store in [w, &late] {
        assert_eq!(stored(store), Destination::Space(SpaceTarget::MostRecent));
        let answer = store.route("https://probe.test/".into());
        assert_eq!(answer.rule_id.as_deref(), Some("probe"));
        assert_eq!(answer.destination, target(expected));
    }
}

#[test]
#[ignore]
fn publish_reimported_rule() {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    let (a, mac) = second(&dir, "a");
    reimport(&a);
    let group = publish(&a, &mac, &dir, false).unwrap();
    check_late(&a, &mac, &dir, &group, "safe");
}

#[test]
#[ignore]
fn publish_rechecks_rule() {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    let (a, mac) = second(&dir, "a");
    reimport(&a);
    let error = publish(&a, &mac, &dir, true).err().unwrap();
    assert!(error.to_string().contains("new preview approval"), "{error}");
    check_edit(&a);
}

fn join(phrase: bool, edit: bool) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    reimport(&b);
    let default = b.store.replica_local().unwrap().logical_profile_id("Default").unwrap();
    let choices = serde_json::json!({"profiles": {hex(&default.0): hex(&DEFAULT_PROFILE.0)}}).to_string();
    let backup = dir.join("before-b").display().to_string();
    let joined = if phrase {
        advance(61_000);
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
        }, other.clone()).unwrap();
        let preview = |choices| action.preview(backup.clone(), choices, vec![], other.clone()).unwrap();
        let review = preview(choices.clone());
        let choices = if review.initial.readiness { choices } else { answer_profile_names(&review.initial) };
        let review = preview(choices.clone());
        assert!(review.initial.readiness, "{}", review.initial.preview_json);
        assert_eq!(stored(&b), target("named"));
        if edit { edit_after_preview(&b); }
        let result = action.confirm(b.clone(), SyncInitialApproval {
            backup, choices, approval: review.initial.approval, creator: false,
        }, SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: review.removals }, other.clone());
        if edit {
            assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. })), "{result:?}");
            return check_edit(&b);
        }
        result.unwrap();
        restore_replica_group(finish_phrase_install(&b, &other), other.clone()).unwrap()
    } else {
        let (_, paired, backup) = admit(&a, &mac, &group, &b, &other, backup);
        advance(61_000);
        let preview = |choices| paired.join_replica_preview(b.clone(), backup.clone(), choices, other.clone()).unwrap();
        let review = preview(choices.clone());
        let choices = if review.readiness { choices } else { answer_profile_names(&review) };
        let review = preview(choices.clone());
        assert!(review.readiness, "{}", review.preview_json);
        assert_eq!(stored(&b), target("named"));
        if edit { edit_after_preview(&b); }
        let result = paired.install_replica(b.clone(), backup, review.approval, choices, other.clone());
        if edit {
            assert!(matches!(result, Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinChanged, .. })), "{result:?}");
            return check_edit(&b);
        }
        result.unwrap();
        paired
    };
    check_late(&b, &other, &dir, &joined, "safe");
}

#[test]
#[ignore]
fn invite_reimported_rule() { join(false, false); }

#[test]
#[ignore]
fn recover_reimported_rule() { join(true, false); }

#[test]
#[ignore]
fn invite_rechecks_rule() { join(false, true); }

#[test]
#[ignore]
fn recover_rechecks_rule() { join(true, true); }

fn removed_mac(create: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    add_rule(&a);
    import_data(&peer.0, other_profile_import(2));
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(stored(&peer.0), target("named"));
    assert_eq!(peer.0.route("https://probe.test/".into()).destination, target("safe"));
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    assert!(peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    assert!(peer.0.replica_retired().unwrap());
    SECOND_GROUP.store(true, SeqCst);
    assert_eq!(stored(&peer.0), target("named"));
    if create {
        let error = publish(&peer.0, &other, &dir, false).err().unwrap();
        assert!(error.to_string().contains("new preview approval"), "{error}");
        assert!(peer.0.replica_retired().unwrap());
        assert_eq!(stored(&peer.0), target("named"));
        return;
    }
    let (c, third, _, next) = creator();
    let admitted = admit(&c, &third, &next, &peer.0, &other, dir.join("rejoin").display().to_string());
    install(&admitted, &other).unwrap();
    assert!(!peer.0.replica_retired().unwrap());
    check_late(&peer.0, &other, &dir, &admitted.1, "safe");
}

#[test]
#[ignore]
fn removed_mac_cannot_publish_after_review() { removed_mac(true); }

#[test]
#[ignore]
fn removed_mac_joins_new_group_with_rule() { removed_mac(false); }

fn directory(s: &WorkspaceStore, space: &str) -> String {
    let view = s.store.replica_local().unwrap();
    view.spaces.iter().find(|x| x.id == space).unwrap().profile.directory().to_owned()
}

fn genesis(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, dir: &std::path::Path) -> Arc<SyncGroupAction> {
    let backup = dir.join("before").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    assert_eq!(drain(a, mac, &group), 0);
    group
}

fn space_question(distinct: bool, choice: &str, phrase: bool) {
    FIXED_TIME.store(true, SeqCst);
    let dir = test_folder::create();
    let (a, mac) = second(&dir, "a");
    let (b, other) = second(&dir, "b");
    import(&a, 2, "pin-named");
    reimport(&b);
    let p = directory(&b, "safe");
    let group = genesis(&a, &mac, &dir);
    advance(61_000);
    let l = b.store.replica_local().unwrap();
    let mut c = serde_json::json!({"profiles": {}, "directories": {}});
    for (d, id) in &a.store.replica_local().unwrap().profile_bindings {
        if distinct && d == &p {
            c["directories"][hex(&id.0)] = serde_json::json!("Profile 2");
            continue;
        }
        match l.logical_profile_id(d) {
            Some(x) => c["profiles"][hex(&x.0)] = serde_json::json!(hex(&id.0)),
            None => c["directories"][hex(&id.0)] = serde_json::json!(d),
        }
    }
    let settle = |look: &dyn Fn(String) -> SyncInitialPreview| {
        let mut c = c.clone();
        for _ in 0..5 {
            let v = look(c.to_string());
            if v.readiness {
                let change = |previous: &SyncInitialPreview, next: &str| {
                    let data: serde_json::Value = serde_json::from_str(&previous.preview_json).unwrap();
                    let mut answers = data["choices"].clone();
                    let values = answers["values"].as_array_mut().unwrap();
                    let index = values.iter().position(|q| q["key"]["id"] == "named" && q["field"] == "profile").unwrap();
                    let mut answer = values.remove(index);
                    let reopened = look(answers.to_string());
                    assert!(!reopened.readiness);
                    let data: serde_json::Value = serde_json::from_str(&reopened.preview_json).unwrap();
                    let mut choices = data["choices"].clone();
                    answer["choice"] = serde_json::json!(next);
                    choices["values"].as_array_mut().unwrap().push(answer);
                    let review = look(choices.to_string());
                    assert!(review.readiness, "{}", review.preview_json);
                    (choices.to_string(), review)
                };
                let (_, changed) = change(&v, if choice == "Remote" { "Local" } else { "Remote" });
                assert_ne!(changed.approval, v.approval);
                let (choices, last) = change(&changed, choice);
                assert_eq!(last.approval, v.approval);
                assert_eq!(stored(&b), target("named"));
                return (choices, last);
            }
            let data: serde_json::Value = serde_json::from_str(&v.preview_json).unwrap();
            c = data["choices"].clone();
            for q in data["questions"].as_array().unwrap() {
                let pick = if q["key"]["kind"] == "space" && q["field"] == "profile" { choice } else { "Remote" };
                c["values"].as_array_mut().unwrap().push(serde_json::json!({"key": q["key"], "field": q["field"], "choice": pick}));
            }
        }
        panic!("not ready {c}");
    };
    let backup = dir.join("join").display().to_string();
    let joined = if phrase {
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec() }, other.clone()).unwrap();
        let (choices, _) = settle(&|c| action.preview(backup.clone(), c, vec![], other.clone()).unwrap().initial);
        let review = action.preview(backup.clone(), choices.clone(), vec![], other.clone()).unwrap();
        action.confirm(b.clone(), SyncInitialApproval { backup, choices, approval: review.initial.approval, creator: false },
            SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: review.removals }, other.clone()).unwrap();
        restore_replica_group(finish_phrase_install(&b, &other), other.clone()).unwrap()
    } else {
        let j = admit(&a, &mac, &group, &b, &other, backup);
        advance(61_000);
        let (choices, review) = settle(&|c| j.1.join_replica_preview(b.clone(), j.2.clone(), c, other.clone()).unwrap());
        j.1.install_replica(b.clone(), j.2.clone(), review.approval, choices, other.clone()).unwrap();
        j.1
    };
    for _ in 0..2 {
        advance(61_000);
        assert_eq!(drain(&b, &other, &joined), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let keep = !distinct && choice == "Remote";
    for w in [&a, &b] {
        let owner = directory(w, "safe");
        let rule = w.routing().rules.into_iter().find(|r| r.id == "probe").unwrap();
        assert_eq!(rule.profile, Profile::Named(owner));
        assert_eq!(rule.destination, if keep { target("named") } else { Destination::Space(SpaceTarget::MostRecent) });
        assert_eq!(w.route("https://probe.test/".into()).destination, target(if keep { "named" } else { "safe" }));
    }
    assert_eq!(directory(&b, "safe"), p);
    assert_eq!(directory(&b, "named"), if choice == "Local" { "Default" } else if distinct { "Profile 2" } else { &p });
}

#[test]
#[ignore]
fn gone_invite() { space_question(false, "Remote", false); }

#[test]
#[ignore]
fn gone_phrase() { space_question(false, "Remote", true); }

#[test]
#[ignore]
fn distinct_remote_invite() { space_question(true, "Remote", false); }

#[test]
#[ignore]
fn distinct_remote_phrase() { space_question(true, "Remote", true); }

#[test]
#[ignore]
fn distinct_local_invite() { space_question(true, "Local", false); }

#[test]
#[ignore]
fn distinct_local_phrase() { space_question(true, "Local", true); }

fn shared_rule(choice: &str, recent: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    add_rule(&a);
    import_data(&peer.0, other_profile_import(2));
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(stored(&peer.0), target("named"));
    let b = peer.0.clone();
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &current), 0);
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    let mut rule = a.routing().rules.into_iter().find(|r| r.id == "probe").unwrap();
    rule.destination = if recent { Destination::Space(SpaceTarget::MostRecent) } else { target("safe") };
    a.edit_rule("w".into(), rule).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &current), 0);
    let j = admit(&a, &mac, &current, &b, &other, dir.join("again").display().to_string());
    advance(61_000);
    let mut asked = false;
    let mut c = "{}".to_string();
    for _ in 0..5 {
        let v = j.1.join_replica_preview(b.clone(), j.2.clone(), c.clone(), other.clone()).unwrap();
        if v.readiness {
            j.1.install_replica(b.clone(), j.2.clone(), v.approval, c, other.clone()).unwrap();
            break;
        }
        let data: serde_json::Value = serde_json::from_str(&v.preview_json).unwrap();
        let mut n = data["choices"].clone();
        if data["questions"].as_array().unwrap().is_empty() { c = map_profile(&v); continue; }
        for q in data["questions"].as_array().unwrap() {
            if q["key"]["id"] == "probe" { assert!(!asked); asked = true; }
            n["values"].as_array_mut().unwrap().push(serde_json::json!({"key": q["key"], "field": q["field"], "choice": choice}));
        }
        c = n.to_string();
    }
    assert!(!b.replica_retired().unwrap());
    for _ in 0..2 {
        advance(61_000);
        assert_eq!(drain(&b, &other, &j.1), 0);
        assert_eq!(drain(&a, &mac, &current), 0);
    }
    assert_eq!(asked, !recent);
    assert_eq!(stored(&a), stored(&b));
    assert_eq!(stored(&a), if recent || choice == "Local" { Destination::Space(SpaceTarget::MostRecent) } else { target("safe") });
}

#[test]
#[ignore]
fn shared_rule_local() { shared_rule("Local", false); }

#[test]
#[ignore]
fn shared_rule_remote() { shared_rule("Remote", false); }

#[test]
#[ignore]
fn shared_rule_recent() { shared_rule("Local", true); }
