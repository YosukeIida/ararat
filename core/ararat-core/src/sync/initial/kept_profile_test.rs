use super::*;

#[test]
fn only_explicit_new_profile_answers_release_both_namesakes() {
    let mut local = Workspace::default();
    for (dir, byte) in [("Default", 4), ("Profile 1", 5)] {
        local
            .profile_bindings
            .insert(dir.into(), ProfileId([byte; 16]));
    }
    local.profile_names.insert(
        "Default".into(),
        crate::model::ProfileName {
            name: "Same".into(),
            user_renamed: true,
        },
    );
    local
        .profile_names
        .insert("Profile 1".into(), local.profile_names["Default"].clone());
    let mut shared = local.clone();
    shared
        .retired_profiles
        .extend(local.profile_bindings.values());
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &shared, 1);
    let preview = |answers: &Choices| replica_preview([1; 16], &local, answers, &remote, None);
    let mut choices = Choices::default();
    assert!(
        preview(&choices)
            .unwrap()
            .conflicts
            .iter()
            .any(|c| c.field == "retired_profile")
    );
    for n in [4, 5] {
        choices
            .profiles
            .insert(wire::hex(&[n; 16]), wire::hex(&[n + 2; 16]));
    }
    assert!(!preview(&choices).unwrap().ready());
    choices.kept = std::mem::take(&mut choices.profiles);
    let a = wire::hex(&[4; 16]);
    let b = wire::hex(&[5; 16]);
    for bad in [
        a.clone(),
        b.clone(),
        choices.kept[&b].clone(),
        "invalid".into(),
    ] {
        choices.kept.insert(a.clone(), bad);
        assert!(preview(&choices).is_err());
    }
    choices.kept.insert(a.clone(), String::new());
    choices.profiles.insert(a.clone(), b.clone());
    assert!(preview(&choices).is_err());
    choices.profiles.clear();
    let review = preview(&choices).unwrap();
    assert!(review.ready(), "{:?}", review.conflicts);
    assert_eq!(review.mapping.profiles.len(), 2);
    assert_eq!(review.mapping, preview(&review.choices).unwrap().mapping);
    assert_ne!(review.mapping, preview(&choices).unwrap().mapping);
    let info = review.review().unwrap();
    for id in [&a, &b] {
        assert_eq!(info["kept_profiles"][id]["tabs"], 0);
        assert_eq!(info["kept_profiles"][id]["spaces"], 0);
    }
    assert!(review.batches.iter().flatten().all(|op| op.key.kind != "space"));
    assert_ne!(
        info["kept_profiles"][&a]["label"],
        info["kept_profiles"][&b]["label"]
    );
    let mut partial = review.choices.clone();
    partial.kept.remove(&b);
    assert!(!preview(&partial).unwrap().ready());
    local.profile_deletions.insert(
        "Default".into(),
        crate::model::ProfileDeletionState::Pending("Profile 1".into()),
    );
    assert!(replica_preview([1; 16], &local, &choices, &remote, None).is_err());
    local.profile_deletions.clear();
    local.retired_profiles.insert(ProfileId([4; 16]));
    assert!(replica_preview([1; 16], &local, &choices, &remote, None).is_err());
    local.profile_bindings.remove("Default");
    assert!(replica_preview([1; 16], &local, &choices, &remote, None).is_err());
    local.profile_names.remove("Default");
    let remaining = replica_preview([1; 16], &local, &review.choices, &remote, None).unwrap();
    assert!(remaining.ready());
    assert_eq!(remaining.choices.kept.len(), 1);
    assert_eq!(remaining.choices.kept[&b], review.choices.kept[&b]);
}
