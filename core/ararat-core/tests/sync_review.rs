mod sync_support;
use ararat_core::{
    import::{arc_sidebar, bind_imported_items},
    key_bindings::KeyCombination,
    model::*,
    storage::Store,
    sync::{
        initial::{Choice, Choices, Preview, Resolution, replica_preview},
        merge::State,
        records::project,
        wire::*,
    },
};
use sync_support::{A, fixture, pins, publish, temporary};
const NOW: u64 = 1796000000000;
fn empty_store() -> Workspace {
    let p = temporary("ra");
    Store::open_pinned(&p, Some(false), pins(&p)).unwrap().1
}
fn fresh() -> Workspace {
    let mut w = empty_store();
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).unwrap();
    let id = hex(&bytes);
    w.create_space("window", "Space", &id).unwrap();
    w
}
fn arc() -> Workspace {
    let mut w = empty_store();
    let (mut inc, _) = arc_sidebar(
        include_str!("fixtures/arc-sidebar-synthetic.json"),
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    w.register_profile_bindings(
        inc.profile_directories()
            .into_iter()
            .map(str::to_owned)
            .collect(),
        false,
    )
    .unwrap();
    bind_imported_items(&w, &mut inc);
    for op in inc.to_ops() {
        w.apply(&op)
    }
    w
}
fn tabs() -> Workspace {
    let mut w = empty_store();
    w.create_space("w", "Work", "space-tabs").unwrap();
    for i in 0..3 {
        w.create_tab("w", &format!("https://example.test/{i}"))
            .unwrap();
    }
    w
}
fn shared(w: &Workspace) -> State {
    let mut s = State::default();
    let ops = project(w).unwrap().into_iter().map(|(key, mut body)| {
        if key.kind == "item" {
            let mut v: serde_json::Value = serde_json::from_slice(&body).unwrap();
            v["membership"]["hlc"] = serde_json::json!({"millis":NOW,"counter":0,"node":hex(&sync_support::device(&A))});
            body = serde_json::to_vec(&v).unwrap();
        }
        let verb=if key.kind=="last_selected" {Verb::Put} else {Verb::Create};
        Operation { key, verb, body: Some(body) }
    }).collect();
    publish(&mut s, 1, ops, NOW);
    s
}
fn pair(l: &Workspace, r: &Workspace) -> Choices {
    let mut c = Choices::default();
    for (d, id) in &l.profile_bindings {
        if let Some(o) = r.profile_bindings.get(d) {
            c.profiles.insert(hex(&id.0), hex(&o.0));
        }
    }
    c
}
fn run(l: &Workspace, s: &State, c: &Choices) -> Result<Preview, String> {
    replica_preview(fixture().0.group(), l, c, s, None).map_err(|e| e.0)
}
fn res(c: &mut Choices, key: &Key, field: &str, choice: Choice) {
    c.values.push(Resolution {
        key: key.clone(),
        field: field.into(),
        choice,
    })
}
fn tab(w: &mut Workspace, id: &str, f: impl Fn(&mut Item)) {
    f(w.items.get_mut(id).unwrap())
}
#[test]
fn item_fields() {
    let edits: Vec<(&str, Box<dyn Fn(&mut Workspace)>)> = vec![
        (
            "url",
            Box::new(|w| {
                w.set_tab_url("tab-spec", "https://example.test/x").unwrap();
            }),
        ),
        (
            "saved_title changed",
            Box::new(|w| {
                tab(w, "tab-spec", |i| {
                    if let ItemKind::Tab { saved_title, .. } = &mut i.kind {
                        *saved_title = Some("New".into())
                    }
                })
            }),
        ),
        (
            "saved_title cleared",
            Box::new(|w| {
                tab(w, "tab-spec", |i| {
                    if let ItemKind::Tab { saved_title, .. } = &mut i.kind {
                        *saved_title = None
                    }
                })
            }),
        ),
        (
            "rename tab that had a name",
            Box::new(|w| {
                w.rename_tab("tab-spec", "Mine").unwrap();
            }),
        ),
        (
            "rename tab without a name",
            Box::new(|w| {
                w.rename_tab("tab-a", "Mine").unwrap();
            }),
        ),
        (
            "clear tab name",
            Box::new(|w| {
                w.rename_tab("tab-spec", "").unwrap();
            }),
        ),
        (
            "rename folder",
            Box::new(|w| {
                w.rename_folder("folder-docs", "Mine").unwrap();
            }),
        ),
        (
            "move tab out of folder",
            Box::new(|w| {
                let p = w
                    .spaces
                    .iter()
                    .find(|s| s.id == "space-work")
                    .unwrap()
                    .pinned
                    .clone();
                w.move_item("tab-spec", &p, 0, false).unwrap();
            }),
        ),
        (
            "split orientation",
            Box::new(|w| {
                w.convert_split("split-1").unwrap();
            }),
        ),
        (
            "split widths",
            Box::new(|w| {
                w.set_split_factors(
                    "split-1",
                    vec![("tab-a".into(), 1.5), ("tab-b".into(), 0.5)],
                )
                .unwrap();
            }),
        ),
        (
            "space icon",
            Box::new(|w| {
                w.set_space_icon("space-work", Some("star".into())).unwrap();
            }),
        ),
        (
            "space title",
            Box::new(|w| {
                w.rename_space("space-work", "Studio").unwrap();
            }),
        ),
        (
            "space order",
            Box::new(|w| {
                w.move_space("space-home", 0).unwrap();
            }),
        ),
    ];
    for (name, edit) in &edits {
        for side in ["this Mac", "shared"] {
            let (mut l, mut r) = (arc(), arc());
            edit(if side == "this Mac" { &mut l } else { &mut r });
            let s = shared(&r);
            let base = pair(&l, &r);
            let p = run(&l, &s, &base);
            let p = p.unwrap_or_else(|e| panic!("{name} / {side}: {e}"));
            for choice in [Choice::Local, Choice::Remote] {
                let mut c = base.clone();
                for x in &p.conflicts {
                    res(&mut c, &x.key, &x.field, choice)
                }
                let result =
                    run(&l, &s, &c).unwrap_or_else(|e| panic!("{name} / {side} / {choice:?}: {e}"));
                assert!(result.ready(), "{name} / {side} / {choice:?}");
            }
        }
    }
}
fn chord(key: &str, shift: bool, control: bool) -> Option<KeyCombination> {
    Some(KeyCombination {
        key: key.into(),
        command: true,
        shift,
        control,
        option: false,
    })
}
#[test]
fn shortcuts_are_whole_and_one_chord_cannot_claim_two_commands() {
    for same_command in [true, false] {
        let (mut l, mut r) = (empty_store(), empty_store());
        l.set_key_binding("force_reload", chord("e", true, false))
            .unwrap();
        if same_command {
            r.set_key_binding("force_reload", chord("y", false, true))
                .unwrap();
        } else {
            r.set_key_binding("copy_link", chord("e", true, false))
                .unwrap();
        }
        let s = shared(&r);
        let base = pair(&l, &r);
        let p = run(&l, &s, &base).unwrap();
        assert_eq!(p.conflicts.len(), 1);
        let x = &p.conflicts[0];
        assert_eq!(x.key.kind, "key_binding");
        assert_eq!(x.field.is_empty(), same_command);
        for choice in [Choice::Local, Choice::Remote] {
            let mut c = base.clone();
            res(&mut c, &x.key, &x.field, choice);
            let result = run(&l, &s, &c).unwrap();
            assert!(result.ready());
            if !same_command {
                let summary = result.review().unwrap()["summary"].to_string();
                let loser = if choice == Choice::Local {
                    "Copy Link"
                } else {
                    "Force Reload"
                };
                assert!(
                    summary.contains(&format!("{loser} · Disabled")),
                    "{summary}"
                );
                assert_eq!(summary.matches("⇧⌘E").count(), 1);
            }
        }
    }
}
#[test]
fn oversized_space_is_reported_as_a_space() {
    let mut w = tabs();
    w.spaces[0].title = "X".repeat(LOG_LIMIT);
    let p = run(&w, &State::default(), &Choices::default()).unwrap();
    assert!(p.too_large.contains(&Key::v1("space", "space-tabs")));
    let review = p.review().unwrap();
    assert_eq!(review["oversized"][0]["allowed"], false);
    assert!(
        review["oversized"][0]["advice"]
            .as_str()
            .unwrap()
            .contains("space name")
    );
    assert!(!p.ready());
}
#[test]
fn pages_follow_the_address_and_keep_both_preserves_a_split() {
    let (mut l, r) = (arc(), arc());
    for i in l.items.values_mut() {
        if let ItemKind::Tab { url, saved_title } = &mut i.kind {
            url.push_str("/next");
            *saved_title = Some(format!("{url} title"));
        }
    }
    let s = shared(&r);
    let base = pair(&l, &r);
    let p = run(&l, &s, &base).unwrap();
    assert_eq!(p.conflicts.len(), 4);
    for choice in [Choice::Local, Choice::Remote, Choice::KeepBoth] {
        let mut c = base.clone();
        for x in &p.conflicts {
            assert_eq!(x.field, "kind.url");
            res(&mut c, &x.key, &x.field, choice);
        }
        let result = run(&l, &s, &c).unwrap();
        assert!(result.ready(), "{:?}", result.conflicts);
        let serialized = serde_json::to_value(&result).unwrap();
        let ops = serialized["batches"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|batch| batch.as_array().unwrap());
        let mut changed = 0;
        for op in ops.filter(|op| op["key"]["kind"] == "item") {
            let raw: Vec<u8> = serde_json::from_value(op["body"].clone()).unwrap();
            let row: serde_json::Value = serde_json::from_slice(&raw).unwrap();
            let Some(url) = row["kind"]["url"].as_str() else {
                continue;
            };
            assert!(url.ends_with("/next"));
            assert_eq!(row["kind"]["saved_title"], format!("{url} title"));
            if choice == Choice::Local {
                assert_eq!(
                    row["membership"]["hlc"],
                    serde_json::json!({"millis":NOW,"counter":0,"node":hex(&sync_support::device(&A))})
                );
            }
            if choice == Choice::KeepBoth {
                assert_ne!(row["membership"]["parent"], "split-1");
            }
            changed += 1;
        }
        assert_eq!(changed, if choice == Choice::Remote { 0 } else { 4 });
    }
}

#[test]
fn only_untouched_profiles_are_proposed_and_can_be_separated() {
    let (l, r) = (fresh(), fresh());
    let s = shared(&r);
    let p = run(&l, &s, &Choices::default()).unwrap();
    assert_eq!(
        p.review().unwrap()["summary"],
        serde_json::json!(["Matched spaces · Space"])
    );
    assert_eq!(p.mapping.id(&l.spaces[0].id), r.spaces[0].id);

    assert!(p.ready());
    assert_eq!(p.mapping.profiles, pair(&l, &r).profiles);
    let mut choices = Choices::default();
    choices
        .directories
        .insert(hex(&r.profile_bindings["Default"].0), "Profile 9".into());
    let p = run(&l, &s, &choices).unwrap();
    assert_eq!(p.conflicts.len(), 1);
    let rule = &p.conflicts[0];
    assert_eq!(rule.field, "profile");
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = choices.clone();
        res(&mut c, &rule.key, &rule.field, choice);
        assert!(run(&l, &s, &c).unwrap().ready());
    }
    for (l, r) in [
        (tabs(), fresh()),
        (fresh(), tabs()),
        (arc(), fresh()),
        (fresh(), arc()),
        (tabs(), arc()),
        (arc(), arc()),
    ] {
        let s = shared(&r);
        let first = run(&l, &s, &Choices::default()).unwrap();
        assert!(first.mapping.profiles.is_empty());
        assert_eq!(
            first
                .conflicts
                .iter()
                .filter(|x| x.field == "directory")
                .count(),
            r.profile_bindings.len()
        );
        let mut c = pair(&l, &r);
        for (dir, id) in &r.profile_bindings {
            if !l.profile_bindings.contains_key(dir) {
                c.directories.insert(hex(&id.0), "Profile 9".into());
            }
        }
        assert!(run(&l, &s, &c).unwrap().ready());
    }
}
#[test]
fn review_names_additions_preferences_and_moves() {
    let (mut l, mut r) = (arc(), arc());
    l.set_theme(Theme::Dark);
    l.archive_item("tab-spec").unwrap();
    r.delete_rule("ararat-default-google-meet").unwrap();
    let s = shared(&r);
    let c = pair(&l, &r);
    let p = run(&l, &s, &c).unwrap();
    let review = p.review().unwrap();
    let text = review["summary"].to_string();
    for name in [
        "Changed on one Mac, used on all: Theme · Dark",
        "Spec (renamed)",
        "Google Meet link rule will return",
        "second copy",
    ] {
        assert!(text.contains(name), "{text}");
    }
    let other = tabs();
    let summary = run(&other, &s, &pair(&other, &r))
        .unwrap()
        .review()
        .unwrap()["summary"]
        .to_string();
    for name in ["Add to this Mac", "Share with other Macs", " more"] {
        assert!(summary.contains(name), "{summary}");
    }
    let mut crossed = Choices::default();

    for (dir, other) in [("Default", "Profile 1"), ("Profile 1", "Default")] {
        crossed.profiles.insert(
            hex(&l.profile_bindings[dir].0),
            hex(&r.profile_bindings[other].0),
        );
    }
    let p = run(&l, &s, &crossed).unwrap();
    let review = p.review().unwrap();
    assert!(review["questions"].to_string().contains("Spec (renamed)"));
}
#[test]
fn oversized_activity_alone_offers_the_same_action_as_its_tab() {
    let mut p = run(&arc(), &State::default(), &Choices::default()).unwrap();
    p.mapping.ids.insert("tab-spec".into(), "copy".into());
    for (id, name, allowed) in [("tab-spec", "Spec (renamed)", true), ("tab-a", "A", false)] {
        p.too_large = [Key::v1("last_selected", &p.mapping.id(id))].into();
        let review = p.review().unwrap();
        let rows = review["oversized"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["key"], serde_json::json!(Key::v1("item", id)));
        assert_eq!(rows[0]["name"], name);
        assert_eq!(rows[0]["allowed"], allowed);
    }
}

#[test]
fn oversized_profile_marker_is_shown_once_with_the_profile() {
    let mut w = arc();
    w.rename_profile("Default".into(), "Personal").unwrap();
    let id = hex(&w.profile_bindings["Default"].0);
    let mut p = run(&w, &State::default(), &Choices::default()).unwrap();
    p.too_large = [Key::v1("profile_name", &id), Key::v1("profile_deletion", &id)].into();
    let review = p.review().unwrap();
    let rows = review["oversized"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["name"], "Personal");
    assert_eq!(rows[0]["allowed"], false);
}

#[test]
fn oversized_containers_and_panes_cannot_be_excluded() {
    let l = arc();
    let mut p = run(&l, &State::default(), &Choices::default()).unwrap();
    for (kind, id, allow) in [
        ("space", "space-work", false),
        (
            "profile_name",
            &hex(&l.profile_bindings["Default"].0),
            false,
        ),
        ("item", "folder-docs", false),
        ("item", "split-1", false),
        ("item", "tab-a", false),
        ("item", "tab-spec", true),
        ("routing_rule", "ararat-default-google-meet", true),
        ("settings", "workspace", true),
        ("routing_default", "workspace", true),
    ] {
        p.too_large = [Key::v1(kind, id)].into();
        let review = p.review().unwrap();
        assert_eq!(review["oversized"][0]["allowed"], allow, "{kind} {id}");
    }
}

#[test]
fn newer_format_and_retired_profile_are_blockers_with_an_exit() {
    for retired in [false, true] {
        let w = arc();
        let mut s = shared(&w);
        let (key, body) = if retired {
            (
                Key::v1("profile_deletion", &hex(&w.profile_bindings["Default"].0)),
                b"true".to_vec(),
            )
        } else {
            (
                Key {
                    kind: "item".into(),
                    schema: 2,
                    id: "tab-spec".into(),
                },
                b"{}".to_vec(),
            )
        };
        publish(&mut s, 2,
            vec![Operation {
                key,
                verb: Verb::Create,
                body: Some(body),
            }],
            NOW + 1,
        );
        let p = run(&w, &s, &Choices::default()).unwrap();
        assert!(!p.ready());
        let review = p.review().unwrap();
        let reason = review["blockers"][0].as_str().unwrap();
        assert!(reason.contains(if retired { "Delete Profile" } else { "Update" }));
    }
}

#[test]
fn retired_profile_notices_use_local_profile_labels() {
    for directory in ["Profile 1", "Sync-1234"] {
        let mut local = empty_store();
        local.register_profile_bindings(vec![directory.into()], false).unwrap();
        assert_retired_profile_notices(local, directory, directory);
    }
}

#[test]
fn retired_profile_notices_distinguish_duplicate_profile_names() {
    let mut local = empty_store();
    local.register_profile_bindings(vec!["Profile 1".into()], false).unwrap();
    local.rename_profile("Default".into(), "Cafe\u{301}").unwrap();
    local.rename_profile("Profile 1".into(), "Café").unwrap();
    assert_retired_profile_notices(local, "Profile 1", "Café (Profile 1)");
}

fn assert_retired_profile_notices(mut local: Workspace, directory: &str, expected: &str) {
    let ops = local.create_space_in_profile_ops("Travel", "travel", directory).unwrap();
    for op in &ops {
        local.apply(op);
    }
    let mut remote = Workspace::default();
    remote.retired_profiles.insert(local.profile_bindings[directory]);
    let state = shared(&remote);
    let blockers = |local: &Workspace| run(local, &state, &Choices::default()).unwrap().review().unwrap();

    let last_profile = blockers(&local);
    for op in local.create_space_in_profile_ops("Home", "home", "Default").unwrap() {
        local.apply(&op);
    }
    let other_profile = blockers(&local);
    let last = last_profile["blockers"][0].as_str().unwrap();
    let other = other_profile["blockers"][0].as_str().unwrap();
    assert!(
        last.starts_with(&format!("“{expected}” was deleted from sync."))
            && other.starts_with(&format!("{expected} was deleted from sync."))
            && other.contains(&format!("choose Delete Profile for {expected}.")),
        "Expected {expected:?} in both notices:\n{last}\n{other}"
    );
    for step in ["Review Later", "passwords", "Delete Space", "Archive", "Review Workspace Merge"] {
        assert!(other.contains(step), "{step}: {other}");
    }
    assert!(!last.contains("Delete Profile"), "{last}");
}

#[test]
fn every_preference_and_rule_question_has_a_working_answer() {
    use ararat_core::routing::{Destination, SpaceTarget};
    let (mut l, mut r) = (arc(), arc());
    for (w, local) in [(&mut l, true), (&mut r, false)] {
        w.rename_profile("Default".into(), if local { "Personal" } else { "Office" })
            .unwrap();
        w.set_theme(if local { Theme::Light } else { Theme::Dark });
        w.set_archive_after(
            Profile::Default,
            if local {
                ArchiveAfter::Days7
            } else {
                ArchiveAfter::Days30
            },
        );
        w.set_key_binding(
            "force_reload",
            if local { None } else { chord("e", true, false) },
        )
        .unwrap();
        w.set_default_destination(Destination::Space(SpaceTarget::Space(
            if local { "space-home" } else { "space-work" }.into(),
        )))
        .unwrap();
        let mut rule = w.routing_rules["ararat-default-google-meet"].rule.clone();
        rule.conditions[0].text = if local {
            "work.example"
        } else {
            "home.example"
        }
        .into();
        w.edit_rule(rule).unwrap();
    }
    l.set_new_tab_row_shown(false);
    let s = shared(&r);
    let base = pair(&l, &r);
    let p = run(&l, &s, &base).unwrap();
    assert_eq!(p.conflicts.len(), 6, "{:?}", p.conflicts);
    let review = p.review().unwrap();
    for question in review["questions"].as_array().unwrap() {
        for side in ["local", "shared"] {
            let label = question[side].as_str().unwrap();
            assert!(
                !label.is_empty()
                    && !label.contains("space-")
                    && !label.contains("null")
                    && !label.contains('{'),
                "{label}"
            );
        }
    }
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = base.clone();
        for x in &p.conflicts {
            res(&mut c, &x.key, &x.field, choice);
        }
        assert!(run(&l, &s, &c).unwrap().ready());
    }
}

#[test]
fn crossed_profiles_list_moving_tabs_and_link_rules() {
    use ararat_core::routing::{Destination, SpaceTarget};
    let (mut l, mut r) = (arc(), arc());
    for w in [&mut l, &mut r] {
        let mut rule = w.routing_rules["ararat-default-google-meet"].rule.clone();
        rule.destination = Destination::Space(SpaceTarget::Space("space-work".into()));
        w.edit_rule(rule).unwrap();
    }
    let s = shared(&r);
    let mut c = Choices::default();
    for (dir, other) in [("Default", "Profile 1"), ("Profile 1", "Default")] {
        c.profiles.insert(
            hex(&l.profile_bindings[dir].0),
            hex(&r.profile_bindings[other].0),
        );
    }
    let p = run(&l, &s, &c).unwrap();
    let review = p.review().unwrap();
    let question = review["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["key"]["id"] == "space-work")
        .unwrap();
    let detail = question["detail"].as_str().unwrap();
    assert_eq!(detail.matches("Spec (renamed)").count(), 2, "{detail}");
    assert_eq!(detail.matches("Google Meet").count(), 2);
    assert_ne!(question["local"], question["shared"]);
    for choice in [Choice::Local, Choice::Remote] {
        let mut choices = c.clone();
        for x in &p.conflicts {
            res(&mut choices, &x.key, &x.field, choice);
        }
        let answered = run(&l, &s, &choices).unwrap();
        assert!(answered.ready(), "{:?}", answered.conflicts);
        assert!(!answered.rebound.is_empty());
    }
}

#[test]
fn generated_profile_names_and_route_ids_are_not_questions() {
    use ararat_core::routing::{Destination, SpaceTarget};
    let (mut l, mut r) = (arc(), arc());
    l.rename_profile("Profile 1".into(), "Office").unwrap();
    l.set_default_destination(Destination::Space(SpaceTarget::Space("space-home".into())))
        .unwrap();
    r.set_default_destination(Destination::Space(SpaceTarget::Space("space-work".into())))
        .unwrap();
    let p = run(&l, &shared(&r), &pair(&l, &r)).unwrap();
    assert_eq!(p.conflicts.len(), 1);
    let data = p.review().unwrap();
    assert_eq!(data["questions"][0]["local"], "Home");
    assert_eq!(data["questions"][0]["shared"], "Work");
    assert!(!data.to_string().contains("Profile 1"));
}

#[test]
fn review_names_both_sides_and_asks_about_tab_and_space_names() {
    let (mut l, r) = (arc(), arc());
    l.rename_space("space-work", "Studio").unwrap();
    l.rename_tab("tab-spec", "Draft").unwrap();
    let review = run(&l, &shared(&r), &pair(&l, &r))
        .unwrap()
        .review()
        .unwrap();
    let profiles = &review["mapping_options"]["shared"]["profiles"];
    assert!(
        profiles
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["label"] == "Default (Work)")
    );
    let questions = review["questions"].to_string();
    assert!(questions.contains("What should this space be called?"));
    assert!(questions.contains("What should this tab be called?"));
    assert!(questions.contains("Tab name") && questions.contains("Space name"));
    let other = tabs();
    let summary = run(&other, &shared(&r), &pair(&other, &r))
        .unwrap()
        .review()
        .unwrap()["summary"]
        .to_string();
    assert!(summary.contains("tab https://example.test/"), "{summary}");
}

#[test]
fn only_the_single_empty_space_of_the_paired_profile_matches() {
    let (l, mut r) = (fresh(), tabs());
    let used = run(&l, &shared(&r), &pair(&l, &r)).unwrap();
    assert!(used.ready() && used.remaining() == 0 && used.matched_spaces.len() == 1);
    assert_eq!(used.mapping.id(&l.spaces[0].id), "space-tabs");
    r.set_space_icon("space-tabs", Some("star".into())).unwrap();
    r.create_space("w", "Later", "a-sorts-first").unwrap();
    let s = shared(&r);
    let start = run(&l, &s, &Choices::default()).unwrap();
    assert_eq!(
        start.review().unwrap()["missing"].as_array().unwrap().len(),
        1
    );
    assert!(start.matched_spaces.is_empty());
    let p = run(&l, &s, &pair(&l, &r)).unwrap();
    assert!(p.ready(), "{:?}", p.conflicts);
    assert_eq!(p.mapping.id(&l.spaces[0].id), "space-tabs");
    assert_eq!(p.remaining(), 0);
    assert!(
        p.review().unwrap()["summary"]
            .to_string()
            .contains("Matched spaces · Work")
    );
    let empty = empty_store();
    let other = empty_store();
    for (local, remote) in [(&l, &empty), (&empty, &l), (&empty, &other)] {
        let s = shared(remote);
        assert!(!run(local, &s, &Choices::default()).unwrap().ready());
        let p = run(local, &s, &pair(local, remote)).unwrap();
        assert!(p.ready() && p.matched_spaces.is_empty());
        assert_eq!(
            p.added.iter().filter(|k| k.kind == "space").count(),
            local.spaces.len()
        );
    }
    let mut r = arc();
    r.move_space("space-home", 0).unwrap();
    let mut c = pair(&l, &r);
    c.directories.insert(
        hex(&r.profile_bindings["Profile 1"].0),
        "New profile".into(),
    );
    let p = run(&l, &shared(&r), &c).unwrap();
    assert_eq!(p.mapping.id(&l.spaces[0].id), "space-work");
    let mut uncertain = l.clone();
    uncertain
        .create_tab("window", "https://example.test/unknown")
        .unwrap();
    let tab = uncertain.selected("window").unwrap().to_owned();
    uncertain.items.get_mut(&tab).unwrap().profile_id = None;
    let r = fresh();
    let s = shared(&r);
    assert!(
        run(&uncertain, &s, &Choices::default())
            .unwrap()
            .mapping
            .profiles
            .is_empty()
    );
    assert!(
        run(&uncertain, &s, &pair(&uncertain, &r))
            .unwrap()
            .matched_spaces
            .is_empty()
    );
}

#[test]
fn a_single_difference_keeps_the_joining_space_and_requires_profile_selection() {
    for change in ["name", "icon", "look", "tab", "folder", "archive", "second"] {
        let (mut l, r) = (fresh(), fresh());
        let id = l.spaces[0].id.clone();
        match change {
            "name" => {
                l.rename_space(&id, "My space").unwrap();
            }
            "icon" => {
                l.set_space_icon(&id, Some("star".into())).unwrap();
            }
            "look" => {
                l.set_space_look(
                    &id,
                    Some(Look {
                        colors: vec![LookColor {
                            red: 0.5,
                            green: 0.2,
                            blue: 0.2,
                            x: 0.1,
                            y: 0.2,
                        }],
                        opacity: 1.,
                        grain: 0.,
                        glass: false,
                        appearance: Appearance::Auto,
                    }),
                )
                .unwrap();
            }
            "folder" => {
                let root = l.spaces[0].pinned.clone();
                l.create_folder("folder", "Files", &root, 0, &[]).unwrap();
            }
            "second" => {
                l.create_space("window", "Space", "second").unwrap();
            }
            _ => {
                l.create_tab("window", "https://example.test/").unwrap();
                if change == "archive" {
                    let tab = l.selected("window").unwrap().to_owned();
                    l.archive_item(&tab).unwrap();
                }
            }
        }
        for (a, b) in [(&l, &r), (&r, &l)] {
            assert!(
                run(a, &shared(b), &Choices::default())
                    .unwrap()
                    .mapping
                    .profiles
                    .is_empty(),
                "{change}"
            );
        }
        let p = run(&l, &shared(&r), &pair(&l, &r)).unwrap();
        assert!(p.ready() && p.matched_spaces.is_empty(), "{change}");
        assert_eq!(
            p.added.iter().filter(|k| k.kind == "space").count(),
            l.spaces.len(),
            "{change}"
        );
    }
}

#[test]
fn a_rule_for_another_profiles_space_uses_the_most_recent_space() {
    use ararat_core::routing::{Destination, SpaceTarget};
    let mut local = arc();
    local.routing_rules.get_mut("ararat-default-google-meet").unwrap().rule.destination =
        Destination::Space(SpaceTarget::Space("space-home".into()));
    let preview = run(&local, &State::default(), &Choices::default()).unwrap();
    let batches: Vec<Vec<Operation>> = serde_json::from_value(serde_json::to_value(preview).unwrap()["batches"].take()).unwrap();
    let rule = batches.iter().flatten().find(|op| op.key.id == "ararat-default-google-meet").unwrap();
    let body: serde_json::Value = serde_json::from_slice(rule.body.as_ref().unwrap()).unwrap();
    assert_eq!(body["destination"]["type"], "most_recent");
}

#[test]
fn archived_pane_and_separately_archived_tab_keep_distinct_placements() {
    let (mut local, mut remote) = (arc(), arc());
    remote.delete_folder("folder-docs").unwrap();
    let (_, split) = local.make_split("tab-b", "tab-spec", SplitSide::Left).unwrap();
    local.archive_item(&split.split).unwrap();
    let p = run(&local, &shared(&remote), &pair(&local, &remote)).unwrap();
    assert_ne!(p.mapping.id("tab-spec"), "tab-spec");
    assert!(!p.conflicts.iter().any(|c| c.field == "state"));
}

#[test]
fn unavailable_profile_and_page_answers_do_not_block_review() {
    let (l, r) = (arc(), arc());
    let mut c = pair(&l, &r);
    c.profiles.insert(c.profiles.keys().next().unwrap().clone(), "gone".into());
    c.directories.insert("missing".into(), "Unused".into());
    let p = run(&l, &shared(&r), &c).unwrap();
    assert!(!p.review().unwrap()["missing"].as_array().unwrap().is_empty());
    let mut c = pair(&l, &r);
    res(&mut c, &Key::v1("item", "tab-spec"), "kind.url", Choice::KeepBoth);
    let p = run(&l, &shared(&r), &c).unwrap();
    assert_eq!(p.review().unwrap()["choices"]["values"], serde_json::json!([]));
}
