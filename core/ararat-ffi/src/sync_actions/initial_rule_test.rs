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
