use super::*;
use crate::model::{ProfileId, SplitSide};
use crate::sync::{
    initial::{
        Choice, Choices, Resolution, publication_operations, remote_records, replica_preview,
    },
    wire,
};

fn answer(n: u8) -> Choices {
    let mut choices = Choices::default();
    choices
        .kept
        .insert(wire::hex(&[4; 16]), wire::hex(&[n; 16]));
    choices
}

fn workspace() -> Workspace {
    let mut base = rejoin_workspace();
    base.profile_bindings
        .insert("Profile 1".into(), ProfileId([5; 16]));
    base.profile_names
        .insert("Profile 1".into(), base.profile_names["Default"].clone());
    for op in base
        .create_space_in_profile_ops("Live", "live", "Profile 1")
        .unwrap()
    {
        base.apply(&op);
    }
    base
}

fn retire(base: &Workspace) -> Workspace {
    let mut shared = base.clone();
    shared.delete_space("extra").unwrap();
    shared.delete_space("home").unwrap();
    shared.profile_names.remove("Default");
    shared.profile_bindings.remove("Default");
    shared.retired_profiles.insert(ProfileId([4; 16]));
    shared
}

fn states(base: &Workspace, shared: &Workspace) -> Result<(State, State)> {
    let mut first = base.clone();
    first.rename_profile("Default".into(), "Before").unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &first, 1, None)?;
    publish_after(&mut prior, &first, base, (2, 1, 2), (1, 1))?;
    let mut remote = prior.clone();
    publish_after(&mut remote, base, shared, (1, 2, 3), (2, 1))?;
    Ok((prior, remote))
}

#[test]
fn rejoining_keeps_work_first_when_its_space_gets_a_new_id() -> Result<()> {
    let mut base = workspace();
    base.delete_space("home").unwrap();
    base.rename_space("extra", "Work").unwrap();
    base.spaces[1].order = base.spaces[0].order.clone();
    base.create_tab("w", "https://kept.test/").unwrap();
    let tab = base.selected("w").unwrap();
    let mut shared = base.clone();
    shared.delete_space("extra").unwrap();
    shared.delete_archive_item(tab).unwrap();
    shared.profile_names.remove("Default");
    shared.profile_bindings.remove("Default");
    shared.retired_profiles.insert(ProfileId([4; 16]));
    let (prior, mut remote) = states(&base, &shared)?;
    remote.replace_verified(vec![], "item", tab)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("share.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(base.to_ops())?;
    let (_, directory, pin) = initial();
    Replica::install(&Connection::open(&path)?, &*pins, pin, directory, Map::default(), prior)?;
    let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
    store.with_replica(|mac| {
        mac.image.removed = true;
        mac.save()
    })?;
    assert_eq!(store.replica_local()?.spaces[0].title, "Work");
    let preview = install_rejoin(&store, dir.path(), Map::default(), remote, answer(7))?;
    let joined = store.replica_local()?;
    assert_eq!(joined.spaces.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["Work", "Live"]);
    let new = preview.mapping.id(tab);
    assert_ne!(new, tab);
    assert_eq!(joined.selected("w"), Some(new.as_str()));
    assert!(joined.items.contains_key(&new));
    assert!(joined.history_purges.is_empty());
    Ok(())
}

#[test]
fn archive_reuses_the_entire_split_and_keeps_distinct_space_roots() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    let widths = vec![(tab.clone(), 0.3), (split.pane.clone(), 0.7)];
    base.set_split_factors(&split.split, widths.clone())
        .unwrap();
    base.create_folder(
        "folder",
        "Folder",
        "extra:pinned",
        0,
        std::slice::from_ref(&split.split),
    )
    .unwrap();
    let (prior, remote) = states(&base, &retire(&base))?;
    let preview = |n| replica_preview([1; 16], &base, &answer(n), &remote, Some(&prior));
    let review = preview(7)?;
    let before = replica_preview([1; 16], &base, &Choices::default(), &remote, Some(&prior))?;
    for p in [&before, &review] {
        let json = p.review()?;
        let info = &json["kept_profiles"][wire::hex(&[4; 16])];
        assert_eq!(info["tabs"], 2);
        assert_eq!(info["folders"], 1);
        assert_eq!(info["splits"], 1);
        assert_eq!(info["spaces"], 2);
        assert_eq!(info["from_archive"], 4);
    }
    assert!(review.ready(), "{:?}", review.conflicts);
    assert_ne!(review.mapping.id("extra"), "extra");
    assert_ne!(review.mapping.id("extra"), preview(8)?.mapping.id("extra"));
    for id in ["folder", &split.split, &tab, &split.pane] {
        assert_eq!(review.mapping.id(id), id);
        let op = review
            .batches
            .iter()
            .flatten()
            .find(|op| op.key == Key::v1("item", id))
            .unwrap();
        let item: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
        assert_eq!(item.profile, wire::hex(&[7; 16]));
        if let records::ItemBodyKind::Split { width_factors, .. } = item.kind {
            assert_eq!(width_factors, widths);
        }
    }
    let unrelated = replica_preview([2; 16], &base, &answer(7), &remote, None)?;
    assert_ne!(unrelated.mapping.id(&tab), tab);
    Ok(())
}

#[test]
fn matching_space_names_identify_each_mac_in_the_location_question() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    base.rename_space("extra", "Profile 1").unwrap();
    base.move_item(&tab, "extra:pinned", 0, false).unwrap();
    let mut shared = retire(&base);
    shared.rename_space("live", "Profile 1").unwrap();
    shared.restore_item_in_profile("w", &tab, Some("Profile 1")).unwrap();
    shared.move_item(&tab, "live:pinned", 0, false).unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?.review()?;
    let location = review["questions"].as_array().unwrap().iter()
        .find(|q| q["field"] == "membership").unwrap();
    assert_eq!(location["local"], "This Mac · Profile 1 · Pinned · position 1");
    assert_eq!(location["shared"], "Other Macs · Profile 1 · Pinned · position 1");
    Ok(())
}

#[test]
fn restored_on_another_mac_requires_a_location_answer() -> Result<()> {
    let base = workspace();
    let tab = base.selected("w").unwrap();
    let mut shared = retire(&base);
    shared
        .restore_item_in_profile("w", tab, Some("Profile 1"))
        .unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let mut c = answer(7);
    let question = preview(&c)?;
    c = question.choices.clone();
    assert!(!question.ready());
    let key = Key::v1("item", tab);
    assert!(
        question
            .conflicts
            .iter()
            .any(|q| q.key == key && q.field == "membership")
    );
    for choice in [Choice::Local, Choice::Remote] {
        c.values = vec![Resolution {
            key: key.clone(),
            field: "membership".into(),
            choice,
        }];
        let review = preview(&c)?;
        assert_eq!(
            review.rejoin.open_spaces.get(tab).map(String::as_str),
            (choice == Choice::Remote).then_some("live")
        );
        let mut changed = review.choices.clone();
        changed.kept = answer(8).kept;
        let again = preview(&changed)?;
        assert!(!again.ready());
        assert!(again.choices.values.is_empty());
        assert_ne!(again.approved_content, review.approved_content);
        assert!(review.ready(), "{:?}", review.conflicts);
        assert_eq!(review.mapping.id(tab), tab);
        assert_eq!(
            review.batches.iter().flatten().any(|o| o.key == key),
            choice == Choice::Local
        );
    }
    Ok(())
}

#[test]
fn independent_shares_converge_with_one_copy_of_every_common_item() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    base.create_folder(
        "folder",
        "Folder",
        "extra:pinned",
        0,
        std::slice::from_ref(&split.split),
    )
    .unwrap();
    let (prior, remote) = states(&base, &retire(&base))?;
    let current = remote_records(&remote);
    let send = |n| -> Result<_> {
        let preview = replica_preview([1; 16], &base, &answer(n), &remote, Some(&prior))?;
        assert!(preview.ready());
        let review = preview.review()?;
        let notices = review["summary"].as_array().unwrap().iter()
            .filter_map(|line| line.as_str()).filter(|line| line.contains("Settings → Profiles"))
            .collect::<Vec<_>>();
        assert_eq!(notices.len(), 1);
        assert!(notices[0].contains("Home (Default)"));
        assert!(notices[0].contains("the other Mac’s new profile"));
        assert!(notices[0].contains("sign-ins stay"));
        assert_eq!(preview.batches.len(), 1);
        let clock = Clock {
            millis: 4,
            counter: 0,
            device: [n; 32],
        };
        let mut fields = Vec::new();
        for op in publication_operations(preview.batches[0].clone(), &current, clock)? {
            fields.extend(records::expand(
                &op,
                current.get(&op.key).map(Vec::as_slice),
            )?);
        }
        Ok((clock, fields))
    };
    let a = send(7)?;
    let b = send(8)?;
    let receive = |order: [&(Clock, Vec<wire::Operation>); 2]| -> Result<_> {
        let mut peer = remote.clone();
        for (clock, fields) in order {
            peer.merge_verified(
                Dot {
                    epoch: 1,
                    device: clock.device,
                    seq: 1,
                }
                .into(),
                &[Dot {
                    epoch: 1,
                    device: [1; 32],
                    seq: 2,
                }
                .into()],
                *clock,
                fields.clone(),
            )?;
        }
        Ok(remote_records(&peer))
    };
    let rows = receive([&a, &b])?;
    assert_eq!(rows, receive([&b, &a])?);
    assert_eq!(rows.keys().filter(|k| k.kind == "item").count(), 4);
    for id in ["folder", &tab, &split.split, &split.pane] {
        let row: records::ItemBody = serde_json::from_slice(&rows[&Key::v1("item", id)])?;
        assert_eq!(row.profile, wire::hex(&[8; 16]));
    }
    Ok(())
}

#[test]
fn individually_deleted_tab_is_recreated_with_its_selection() -> Result<()> {
    let base = workspace();
    let id = base.selected("w").unwrap();
    let mut shared = retire(&base);
    shared.delete_archive_item(id).unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(review.ready());
    let json = review.review()?;
    assert!(!json["summary"].to_string().contains("the other Mac’s new profile"));
    assert_eq!(json["kept_profiles"][wire::hex(&[4; 16])]["recreated"], 1);
    let new = review.mapping.id(id);
    let mut window = base.windows["w"].clone();
    window.history = vec![id.into()];
    window.space_history = vec!["extra".into()];
    window
        .departure_selections
        .insert("extra".into(), Some(id.into()));
    let crate::model::Record::Window(remapped) = review
        .mapping
        .local_record(crate::model::Record::Window(window))
    else {
        unreachable!()
    };
    assert_eq!(remapped.selected.as_ref(), Some(&new));
    assert_eq!(remapped.history, std::slice::from_ref(&new));
    let space = review.mapping.id("extra");
    assert_eq!(remapped.space_history, std::slice::from_ref(&space));
    assert_eq!(remapped.departure_selections[&space].as_ref(), Some(&new));
    assert_ne!(new, id);
    assert!(
        review
            .batches
            .iter()
            .flatten()
            .any(|o| o.key == Key::v1("item", &new))
    );
    Ok(())
}

#[test]
fn rules_settings_and_chords_follow_the_review() -> Result<()> {
    use crate::model::{ArchiveAfter, LittleWindowOpenIn, Op, Profile, Record, Theme};
    use crate::routing::{Destination, MatchStyle, Rule, UrlCondition};
    use crate::storage::INITIAL_MEET_RULE_ID;
    let mut base = workspace();
    let other = Profile::Named("Profile 1".into());
    for (id, profile, target) in [
        ("to-other", Profile::Default, other.clone()),
        ("to-kept", other, Profile::Default),
        (INITIAL_MEET_RULE_ID, Profile::Default, Profile::Default),
    ] {
        base.apply(&Op::Put(Record::RoutingRule {
            order: crate::order::key_between(None, None),
            rule: Rule {
                id: id.into(),
                profile,
                destination: Destination::LittleWindow(target),
                conditions: vec![UrlCondition {
                    style: MatchStyle::Contains,
                    text: id.into(),
                }],
            },
        }));
    }
    let mut shared = retire(&base);
    shared.routing_rules.clear();
    let chord = Some(crate::key_bindings::KeyCombination {
        key: "e".into(),
        shift: true,
        command: true,
        option: false,
        control: false,
    });
    shared.set_theme(Theme::Dark);
    shared.set_key_binding("copy_link", chord.clone()).unwrap();
    let (prior, remote) = states(&base, &shared)?;
    base.set_key_binding("force_reload", chord).unwrap();
    base.set_theme(Theme::Light);
    base.settings.little_window_open_in = LittleWindowOpenIn::Space("extra".into());
    base.set_archive_after(Profile::Default, ArchiveAfter::Days7);
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let question = preview(&answer(7))?;
    assert!(question.conflicts.iter().any(|c| c.field == "theme"));
    assert!(
        question
            .conflicts
            .iter()
            .any(|c| c.field.starts_with("shortcut."))
    );
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = question.choices.clone();
        c.values = question
            .conflicts
            .iter()
            .map(|q| Resolution {
                key: q.key.clone(),
                field: q.field.clone(),
                choice,
            })
            .collect();
        let review = preview(&c)?;
        assert!(review.ready(), "{:?}", review.conflicts);
        let ops: Vec<_> = review.batches.iter().flatten().collect();
        assert!(
            ops.iter()
                .any(|op| op.key == Key::v1("archive_after", &wire::hex(&[7; 16])))
        );
        let rules: Vec<_> = ops
            .iter()
            .filter(|o| o.key.kind == "routing_rule")
            .collect();
        assert_eq!(rules.len(), 2);
        assert_eq!(
            review.review()?["kept_profiles"][wire::hex(&[4; 16])]["rules"],
            2
        );
        for (id, owner, target) in [("to-other", 7, 5), ("to-kept", 5, 7)] {
            let op = rules
                .iter()
                .find(|o| o.key.id == review.mapping.id(id))
                .unwrap();
            assert_ne!(op.key.id, id);
            let row: records::RuleBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            assert_eq!(row.profile, wire::hex(&[owner; 16]));
            assert_eq!(
                row.destination,
                records::Target::LittleWindow {
                    profile: wire::hex(&[target; 16])
                }
            );
        }
        let settings = ops.iter().find(|o| o.key.kind == "settings").unwrap();
        let row: crate::model::Settings = serde_json::from_slice(settings.body.as_ref().unwrap())?;
        assert_eq!(
            row.little_window_open_in,
            LittleWindowOpenIn::Space(review.mapping.id("extra"))
        );
    }
    Ok(())
}

#[derive(Default)]
struct InterruptPins {
    saved: Pins,
    fail: Mutex<bool>,
}
impl PinStorage for InterruptPins {
    fn read(&self) -> Result<Option<Vec<u8>>> {
        self.saved.read()
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<()> {
        if std::mem::take(&mut *self.fail.lock().unwrap()) {
            return Err(invalid("stop before pin"));
        }
        self.saved.compare_and_set(old, new)
    }
}

#[test]
fn invitation_and_recovery_are_atomic_across_activation() -> Result<()> {
    let genesis =
        crate::sync::membership::Genesis::generate("https://example.com".into(), [43; 16])?;
    let epoch = genesis.epoch()?;
    for (stage, invite) in [
        ("INSERT", false),
        ("pin", true),
        ("UPDATE", false),
        ("done", true),
    ] {
        let mut base = workspace();
        let tab = base.selected("w").unwrap().to_owned();
        let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
        base.create_folder(
            "folder",
            "Folder",
            "extra:pinned",
            0,
            std::slice::from_ref(&split.split),
        )
        .unwrap();
        let (prior, state) = states(&base, &retire(&base))?;
        if stage == "done" {
            base.create_tab("w", "https://many.test").unwrap();
            let many = base.selected("w").unwrap().to_owned();
            add_tabs(&mut base, &many, 299);
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.sqlite");
        let pins = std::sync::Arc::new(InterruptPins::default());
        crate::storage::Store::open(&path)
            .unwrap()
            .0
            .write_confirmed(base.to_ops())?;
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), prior)?;
        let open = || {
            crate::storage::Store::open_pinned(&path, None, pins.clone())
                .unwrap()
                .0
        };
        let store = open();
        store.with_replica(|mac| {
            mac.image.removed = true;
            mac.save()
        })?;
        let backup = dir.path().join("backup.sqlite");
        store.sync_backup(backup.clone())?;
        let client = Client::new(
            &Clocked,
            "https://relay.example",
            [42; 16],
            [43; 16],
            Zeroizing::new(A),
        )?;
        let (m, directory, _) = initial();
        let other = public_key(&[46; 32]);
        let pin = StatePin::from_trusted(
            &encode(&m.sign(&A)?),
            vec![(public_key(&A), [1; 16]), (other, [2; 16])],
            &directory,
            digest(&other),
        )?;
        let pairing = invite.then_some(([3; 32], Some(epoch.roster())));
        let creator = Creator {
            pairing,
            pin,
            directory,
            map: Map::default(),
            state,
            group: [42; 16],
            client: &client,
        };
        let review = creator.preview(&backup, &answer(7))?;
        assert!(review.ready(), "{:?}", review.conflicts);
        drop(store);
        let store = open();
        assert_eq!(
            store.replica_local()?.profile_bindings["Default"],
            ProfileId([4; 16])
        );
        assert_eq!(
            review.approved_content,
            creator.preview(&backup, &review.choices)?.approved_content
        );
        assert_ne!(
            review.approved_content,
            creator.preview(&backup, &answer(8))?.approved_content
        );
        if stage == "pin" {
            *pins.fail.lock().unwrap() = true;
        }
        if stage == "done" {
            let id = base.selected("w").unwrap().to_owned();
            let mut page = base.items[&id].clone();
            let crate::model::ItemKind::Tab { saved_title, .. } = &mut page.kind else { unreachable!() };
            *saved_title = Some("New page title".into());
            store.write_confirmed(vec![
                crate::model::Op::Put(crate::model::Record::Item(page)),
                crate::model::Op::Put(crate::model::Record::LastSelected { item: id, at: 1_900_000_000_000 }),
            ])?;
            assert!(store.replica_backup_matches(&backup)?);
        }
        if matches!(stage, "INSERT" | "UPDATE") {
            db.execute_batch(&format!("CREATE TRIGGER stop BEFORE {stage} ON sync_replica BEGIN SELECT RAISE(ABORT,'stop'); END"))?;
        }
        let result = creator.install_as(
            &store,
            &backup,
            &review.choices,
            review.approved_content,
            if invite { None } else { Some(&[]) },
        );
        if stage == "done" {
            result?;
        } else {
            assert!(format!("{result:?}").contains("stop"), "{result:?}");
        }
        drop(store);
        db.execute_batch("DROP TRIGGER IF EXISTS stop")?;
        let target = ProfileId([if stage == "INSERT" { 4 } else { 7 }; 16]);
        let mut queue = None;
        for pass in 0..3 {
            if pass > 0 {
                let mac = Replica::open(&db, &*pins)?;
                if stage != "INSERT" {
                    assert_eq!(mac.image.queue.len(), review.batches.len());
                    let ids: Vec<_> = mac.image.queue.iter().map(|i| i.id).collect();
                    assert_eq!(queue.get_or_insert(ids.clone()), &ids);
                }
            }
            let view = open().replica_local()?;
            if stage == "done" {
                let id = base.selected("w").unwrap();
                assert_eq!(view.last_selected[id] / 60_000, 1_900_000_000_000 / 60_000);
                assert!(matches!(&view.items[id].kind, crate::model::ItemKind::Tab { saved_title: Some(t), .. } if t == "New page title"));
            }
            assert_eq!(view.profile_bindings["Default"], target);
            assert_eq!(
                view.retired_profiles.contains(&ProfileId([4; 16])),
                stage != "INSERT",
                "{stage} {pass}"
            );
            assert_eq!(view.items[&tab].profile_id, Some(target));
            assert_eq!(view.selected("w"), base.selected("w"));
            assert_eq!(
                view.items[&split.split].membership.parent.as_deref(),
                Some("folder")
            );
            assert_eq!(
                view.items[&split.pane].membership.parent.as_ref(),
                Some(&split.split)
            );
            assert!(!view.is_archived(&tab));
        }
        if stage == "done" {
            resume_batches(&db, &pins, &queue.unwrap())?;
        }
    }
    Ok(())
}

fn add_tabs(base: &mut Workspace, tab: &str, count: usize) {
    for i in 0..count {
        let mut item = base.items[tab].clone();
        item.id = format!("pane-{i}");
        item.membership.order = format!("V{i:08}z");
        item.title = Some("a".repeat(3500));
        base.items.insert(item.id.clone(), item);
    }
}

#[test]
fn oversized_split_cannot_be_partially_approved() -> Result<()> {
    let mut base = workspace();
    let (prior, remote) = states(&base, &retire(&base))?;
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    add_tabs(&mut base, &tab, 300);
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(!review.ready());
    let key = Key::v1("item", &split.split);
    assert!(review.too_large.contains(&key));
    let mut choices = review.choices;
    choices.keep_local.insert(key);
    let partial = replica_preview([1; 16], &base, &choices, &remote, Some(&prior))?;
    assert!(!partial.ready());
    Ok(())
}

fn resume_batches(db: &Connection, pins: &InterruptPins, ids: &[[u8; 16]]) -> Result<()> {
    assert!(ids.len() > 1);
    for (i, id) in ids.iter().enumerate() {
        let mut mac = Replica::open(db, pins)?;
        let intent = mac.image.queue.pop_front().unwrap();
        assert_eq!(intent.id, *id);
        let old = mac.image.state.clone();
        let current = remote_records(&old);
        let clock = Clock {
            millis: 4 + i as u64,
            counter: 0,
            device: [1; 32],
        };
        let mut fields = vec![];
        for op in publication_operations(intent.ops, &current, clock)? {
            assert_eq!(op.key.schema, 1);
            fields.extend(records::expand(
                &op,
                current.get(&op.key).map(Vec::as_slice),
            )?);
        }
        let changed = fields.iter().map(|op| op.key.id.clone()).collect();
        mac.image.state.merge_verified(
            Dot {
                epoch: 1,
                device: clock.device,
                seq: clock.millis - 1,
            }
            .into(),
            &[],
            clock,
            fields,
        )?;
        mac.image.state.check_sent(&old, clock)?;
        mac.image.state.check_received_changes(
            &old, &BTreeSet::from([clock]), &changed, &mut mac.received_references,
        )?;
        mac.persist(Change::Install)?;
        let view = crate::storage::load(db)?;
        assert_eq!(view.profile_bindings["Default"], ProfileId([7; 16]));
        assert!(view.retired_profiles.contains(&ProfileId([4; 16])));
        assert_eq!(
            view.items
                .values()
                .filter(|item| matches!(item.kind, crate::model::ItemKind::Tab { .. }))
                .count(),
            302
        );
    }
    let mac = Replica::open(db, pins)?;
    assert!(mac.image.queue.is_empty());
    assert_eq!(
        remote_records(&mac.image.state)
            .keys()
            .filter(|k| k.kind == "item")
            .count(),
        304
    );
    Ok(())
}

#[test]
fn restored_split_has_one_location_choice_for_all_panes() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    let mut shared = retire(&base);
    shared
        .restore_item_in_profile("w", &split.split, Some("Profile 1"))
        .unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let added = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let question = preview(&answer(7))?;
    assert_eq!(question.conflicts.len(), 1, "{:?}", question.conflicts);
    assert_eq!(question.conflicts[0].key.id, split.split);
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = question.choices.clone();
        c.values.push(Resolution {
            key: Key::v1("item", &split.split),
            field: "membership".into(),
            choice,
        });
        let review = preview(&c)?;
        assert!(review.ready());
        for id in [&tab, &split.split, &split.pane, &added.pane] {
            assert_eq!(review.mapping.id(id), *id);
            let row = review
                .batches
                .iter()
                .flatten()
                .find(|op| op.key == Key::v1("item", id));
            if choice == Choice::Local || id == &added.pane {
                assert!(row.is_some());
            }
            if let Some(op) = row {
                let item: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
                assert_eq!(
                    item.profile,
                    wire::hex(&[if choice == Choice::Local { 7 } else { 5 }; 16])
                );
            }
        }
    }
    Ok(())
}

fn publish_after(
    state: &mut State,
    before: &Workspace,
    after: &Workspace,
    (device, seq, millis): (u8, u64, u64),
    seen: (u8, u64),
) -> Result<()> {
    let device = [device; 32];
    let clock = Clock {
        millis,
        counter: 0,
        device,
    };
    let current = remote_records(state);
    let mut fields = vec![];
    for op in publication_operations(
        changes(before, after, &BTreeSet::new(), None)?.unwrap().ops,
        &current,
        clock,
    )? {
        fields.extend(records::expand(
            &op,
            current.get(&op.key).map(Vec::as_slice),
        )?);
    }
    state.merge_verified(
        Dot {
            epoch: 1,
            device,
            seq,
        }
        .into(),
        &[Dot {
            epoch: 1,
            device: [seen.0; 32],
            seq: seen.1,
        }
        .into()],
        clock,
        fields,
    )
}

#[test]
fn a_kept_answer_works_after_a_commit_that_depends_on_another() -> Result<()> {
    let first = workspace();
    let mut base = first.clone();
    base.create_tab("w", "https://second-commit.test/").unwrap();
    let mut prior = State::default();
    publish_rejoin(&mut prior, &Workspace::default(), &first, 1, None)?;
    publish_after(&mut prior, &first, &base, (2, 1, 2), (1, 1))?;
    let mut remote = prior.clone();
    publish_after(&mut remote, &base, &retire(&base), (1, 2, 3), (2, 1))?;
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(review.ready(), "{:?}", review.conflicts);
    Ok(())
}

#[test]
fn shared_folder_location_includes_local_and_recreated_descendants() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    base.create_folder(
        "folder",
        "Folder",
        "extra:pinned",
        0,
        std::slice::from_ref(&tab),
    )
    .unwrap();
    base.create_folder("nested", "Nested", "folder", 0, std::slice::from_ref(&tab))
        .unwrap();
    let mut shared = retire(&base);
    shared.items.remove(&tab);
    shared.last_selected.remove(&tab);
    for (id, parent) in [("folder", "live:pinned"), ("nested", "folder")] {
        let mut row = base.items[id].clone();
        row.profile_id = Some(ProfileId([5; 16]));
        row.membership.parent = Some(parent.into());
        shared.items.insert(id.into(), row);
    }
    shared.check_tree().unwrap();
    let (prior, remote) = states(&base, &shared)?;
    base.create_tab("w", "https://offline.test").unwrap();
    let added = base.selected("w").unwrap().to_owned();
    base.create_folder(
        "offline",
        "Offline",
        "nested",
        0,
        std::slice::from_ref(&added),
    )
    .unwrap();
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let mut c = preview(&answer(7))?.choices;
    for choice in [Choice::Local, Choice::Remote] {
        c.values = vec![Resolution {
            key: Key::v1("item", "folder"),
            field: "membership".into(),
            choice,
        }];
        let review = preview(&c)?;
        assert!(review.ready(), "{:?}", review.conflicts);
        assert_ne!(review.mapping.id(&tab), tab);
        for id in [&*tab, "offline", &added] {
            let key = Key::v1("item", &review.mapping.id(id));
            let op = review
                .batches
                .iter()
                .flatten()
                .find(|op| op.key == key)
                .unwrap();
            let item: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            assert_eq!(
                item.profile,
                wire::hex(&[if choice == Choice::Local { 7 } else { 5 }; 16])
            );
        }
    }
    Ok(())
}

#[test]
fn kept_folder_accounts_for_the_writers_on_each_tab() -> Result<()> {
    for (members, count, fits) in [(3, 335, true), (4, 335, true), (5, 300, true), (4, 450, false), (5, 450, false)] {
        let mut base = workspace();
        let tab = base.selected("w").unwrap().to_owned();
        base.create_folder("folder", "Docs", "extra:pinned", 0, std::slice::from_ref(&tab)).unwrap();
        for i in 1..count {
            let mut item = base.items[&tab].clone();
            item.id = format!("tab-{i:05}");
            item.title = Some(format!("Pinned article {i}"));
            item.membership.order = format!("V{i:08}z");
            item.kind = crate::model::ItemKind::Tab {
                url: format!("https://example.com/articles/{}", item.id),
                saved_title: Some(format!("Article number {}", item.id)),
            };
            base.items.insert(item.id.clone(), item);
        }
        let (prior, mut remote) = states(&base, &retire(&base))?;
        for n in 3..members {
            let device = [n; 32];
            remote.advance_verified(Dot { epoch: 1, device, seq: 1 }.into(), &[],
                Clock { millis: 4, counter: 0, device })?;
        }
        let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
        assert_eq!(review.ready(), fits, "{members} Macs, {count} tabs");
        if !fits {
            assert_eq!(review.too_large, BTreeSet::from([Key::v1("item", "folder")]));
        }
    }
    Ok(())
}

#[test]
fn a_folder_that_cannot_move_in_one_send_is_not_approvable() -> Result<()> {
    for count in [300, 480, 700, 900] {
        let mut base = workspace();
        let tab = base.selected("w").unwrap().to_owned();
        base.create_folder(
            "folder",
            "Folder",
            "extra:pinned",
            0,
            std::slice::from_ref(&tab),
        )
        .unwrap();
        for i in 0..count {
            let mut item = base.items[&tab].clone();
            item.id = format!("kid-{i}");
            item.membership.order = format!("V{i:08}z");
            base.items.insert(item.id.clone(), item);
        }
        let (prior, remote) = states(&base, &retire(&base))?;
        let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
        if count == 300 {
            assert!(review.ready());
            assert!(
                review.batches.iter().any(|batch| batch
                    .iter()
                    .filter(|op| op.key.kind == "item")
                    .count()
                    == count + 2)
            );
            continue;
        }
        assert!(
            !review.ready(),
            "approved {} sends that the sender holds as oversized",
            review.batches.len()
        );
        let key = Key::v1("item", "folder");
        assert_eq!(review.too_large, BTreeSet::from([key.clone()]));
        let json = review.review()?;
        assert_eq!(json["oversized"][0]["allowed"], true);
        assert!(
            json["oversized"][0]["advice"]
                .as_str()
                .unwrap()
                .contains("Review Later")
        );
        let mut choices = review.choices;
        choices.keep_local.insert(key);
        let excluded = replica_preview([1; 16], &base, &choices, &remote, Some(&prior))?;
        assert!(excluded.ready());
        assert_eq!(
            excluded
                .local_only
                .iter()
                .filter(|k| k.kind == "item")
                .count(),
            count + 2
        );
    }
    Ok(())
}

#[test]
fn kept_approval_survives_activity_and_page_titles_but_not_a_rename() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let (prior, remote) = states(&base, &retire(&base))?;
    let preview = |w: &Workspace, c: &Choices| replica_preview([1; 16], w, c, &remote, Some(&prior));
    let approved = preview(&base, &answer(7))?;
    assert!(approved.ready());
    let approval = |w: &Workspace| preview(w, &approved.choices).map(|p| p.approved_content);
    *base.last_selected.entry(tab.clone()).or_default() += 120_000;
    assert_eq!(approval(&base)?, approved.approved_content);
    let crate::model::ItemKind::Tab { saved_title, .. } = &mut base.items.get_mut(&tab).unwrap().kind else { unreachable!() };
    *saved_title = Some("Page updated".into());
    assert_eq!(approval(&base)?, approved.approved_content);
    base.rename_tab(&tab, "My name").unwrap();
    assert_ne!(approval(&base)?, approved.approved_content);
    Ok(())
}

#[test]
fn adding_a_tab_while_resharing_a_profile_keeps_the_included_tab() -> Result<()> {
    let mut local = workspace();
    let (prior, remote) = states(&local, &retire(&local))?;
    local.create_tab("w", "https://private.test/").unwrap();
    let tab = Key::v1("item", local.selected("w").unwrap());
    let review = |local: &_, choices: &_| crate::sync::initial::review_workspace(
        [1; 16], local, choices, &remote, Some(&prior), BTreeSet::from([tab.clone()]),
    );
    let mut choices = review(&local, &answer(7))?.choices;
    assert!(choices.keep_local.remove(&tab));
    local.create_tab("w", "https://new.test/").unwrap();
    assert!(!review(&local, &choices)?.choices.keep_local.contains(&tab));
    choices.kept = answer(8).kept;
    assert!(review(&local, &choices)?.choices.keep_local.contains(&tab));
    Ok(())
}

#[test]
fn remote_activity_preserves_location_and_exclusion_answers() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let mut shared = retire(&base);
    shared
        .restore_item_in_profile("w", &tab, Some("Profile 1"))
        .unwrap();
    let (prior, mut remote) = states(&base, &shared)?;
    base.create_tab("w", "https://private.test").unwrap();
    let excluded = Key::v1("item", base.selected("w").unwrap());
    let mut c = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?.choices;
    c.keep_local.insert(excluded.clone());
    c.values.push(Resolution {
        key: Key::v1("item", &tab),
        field: "membership".into(),
        choice: Choice::Remote,
    });
    let before = replica_preview([1; 16], &base, &c, &remote, Some(&prior))?;
    assert!(before.ready());
    let mut active = shared.clone();
    *active.last_selected.entry(tab.clone()).or_default() += 120_000;
    publish_after(&mut remote, &shared, &active, (2, 2, 4), (1, 2))?;
    let after = replica_preview([1; 16], &base, &before.choices, &remote, Some(&prior))?;
    assert_eq!(after.choices.values.len(), 1);
    assert!(after.choices.keep_local.contains(&excluded));
    assert!(after.ready());
    let mut moved = active.clone();
    moved.move_item(&tab, "live:pinned", 0, false).unwrap();
    publish_after(&mut remote, &active, &moved, (1, 3, 5), (2, 2))?;
    let changed = replica_preview([1; 16], &base, &after.choices, &remote, Some(&prior))?;
    assert!(!changed.ready());
    assert!(changed.choices.keep_local.is_empty());
    Ok(())
}

#[test]
fn a_pane_pulled_out_of_a_shared_split_accepts_every_location_answer() -> Result<()> {
    for pulled_before_deletion in [true, false] {
        let mut base = workspace();
        let one = base.selected("w").unwrap().to_owned();
        let split = base.add_split_pane(&one, SplitSide::Right).unwrap().1;
        let third = base.add_split_pane(&one, SplitSide::Right).unwrap().1.pane;
        let mut before = base.clone();
        if pulled_before_deletion {
            before.separate_pane(&third).unwrap();
        }
        let mut shared = retire(&before);
        shared.restore_item_in_profile("w", &split.split, Some("Profile 1")).unwrap();
        if !pulled_before_deletion {
            shared.separate_pane(&third).unwrap();
        }
        let (prior, remote) = states(&base, &shared)?;
        let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
        let question = preview(&answer(7))?;
        assert_eq!(question.conflicts.len(), if pulled_before_deletion { 1 } else { 2 });
        for bits in 0..1u32 << question.conflicts.len() {
            let mut c = question.choices.clone();
            for (i, q) in question.conflicts.iter().enumerate() {
                let choice = if bits >> i & 1 == 1 { Choice::Remote } else { Choice::Local };
                c.values.push(Resolution { key: q.key.clone(), field: q.field.clone(), choice });
            }
            let review = preview(&c)?;
            assert!(review.ready(), "{bits:b}");
            let mut rows = remote_records(&remote);
            for op in review.batches.iter().flatten() {
                rows.insert(op.key.clone(), op.body.clone().unwrap());
            }
            for id in [&one, &split.pane, &third] {
                let item: records::ItemBody =
                    serde_json::from_slice(&rows[&Key::v1("item", &review.mapping.id(id))])?;
                assert_eq!(item.state, records::ItemState::Live, "{bits:b} {id}");
            }
        }
    }
    Ok(())
}

#[test]
fn kept_archive_without_spaces() -> Result<()> {
    check_kept_archive(false)
}

#[test]
fn kept_archive_with_a_split_in_a_folder() -> Result<()> {
    check_kept_archive(true)
}

fn check_kept_archive(nested: bool) -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let mut ids = vec![tab.clone()];
    if nested {
        let split = base.add_split_pane(&tab, SplitSide::Right).unwrap().1;
        base.create_folder(
            "folder",
            "Folder",
            "extra:pinned",
            0,
            std::slice::from_ref(&split.split),
        )
        .unwrap();
        ids.extend([split.pane, split.split, "folder".into()]);
    }
    let (prior, remote) = states(&base, &retire(&base))?;
    base.delete_space("extra").unwrap();
    base.delete_space("home").unwrap();
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(review.ready(), "{:?}", review.conflicts);
    let mut rows = remote_records(&remote);
    for op in review.batches.iter().flatten() {
        assert_ne!(op.key.kind, "space");
        rows.insert(op.key.clone(), op.body.clone().unwrap());
    }
    for id in &ids {
        assert_eq!(review.mapping.id(id), *id);
        let item: records::ItemBody = serde_json::from_slice(&rows[&Key::v1("item", id)])?;
        assert_eq!(item.profile, wire::hex(&[7; 16]));
        if id == ids.last().unwrap() {
            assert_eq!(item.state, records::ItemState::Archived);
            assert_eq!(item.membership.parent, None);
        } else {
            assert_eq!(item.membership.parent, base.items[id].membership.parent);
        }
    }
    Ok(())
}

#[test]
fn kept_archive_and_space_follow_the_work_tab_location() -> Result<()> {
    let mut base = workspace();
    let fay = base.selected("w").unwrap().to_owned();
    base.show_space("w", "live").unwrap();
    base.create_tab("w", "https://work.test/").unwrap();
    let work = base.selected("w").unwrap().to_owned();
    base.profile_bindings
        .insert("Profile 2".into(), ProfileId([6; 16]));
    base.profile_names
        .insert("Profile 2".into(), base.profile_names["Default"].clone());
    for op in base
        .create_space_in_profile_ops("Other", "other", "Profile 2")
        .unwrap()
    {
        base.apply(&op);
    }
    let mut shared = retire(&base);
    shared.delete_space("live").unwrap();
    shared.profile_names.remove("Profile 1");
    shared.profile_bindings.remove("Profile 1");
    shared.retired_profiles.insert(ProfileId([5; 16]));
    shared
        .restore_item_in_profile("w", &work, Some("Profile 2"))
        .unwrap();
    let (prior, remote) = states(&base, &shared)?;
    let before = base.to_ops();
    let mut deletions = base.delete_space("extra").unwrap();
    deletions.extend(base.delete_space("home").unwrap());
    let mut choices = answer(7);
    choices
        .kept
        .insert(wire::hex(&[5; 16]), wire::hex(&[8; 16]));
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let question = preview(&choices)?;
    assert_eq!(question.conflicts.len(), 1);
    assert_eq!(question.conflicts[0].key.id, work);
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = question.choices.clone();
        c.values.push(Resolution {
            key: Key::v1("item", &work),
            field: "membership".into(),
            choice,
        });
        let review = preview(&c)?;
        assert!(review.ready(), "{:?}", review.conflicts);
        let mut ops = review.batches.iter().flatten();
        let fay_op = ops
            .clone()
            .find(|op| op.key == Key::v1("item", &fay))
            .unwrap();
        let item: records::ItemBody = serde_json::from_slice(fay_op.body.as_ref().unwrap())?;
        assert_eq!(item.profile, wire::hex(&[7; 16]));
        assert_eq!(item.state, records::ItemState::Archived);
        assert_eq!(ops.clone().filter(|op| op.key.kind == "space").count(), 1);
        assert_eq!(
            ops.any(|op| op.key == Key::v1("item", &work)),
            choice == Choice::Local
        );

        let dir = tempfile::tempdir()?;
        let path = dir.path().join("share.sqlite");
        let pins = std::sync::Arc::new(Pins::default());
        crate::storage::Store::open(&path).unwrap().0.write_confirmed(before.clone())?;
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), prior.clone())?;
        let (store, _) = crate::storage::Store::open_pinned(&path, None, pins).unwrap();
        store.write_confirmed(deletions.clone())?;
        store.with_replica(|mac| {
            mac.image.removed = true;
            mac.save()
        })?;
        install_rejoin(&store, dir.path(), Map::default(), remote.clone(), c)?;
        let mut view = store.replica_local()?;
        assert_eq!(view.profile_bindings["Default"], ProfileId([7; 16]));
        assert_eq!(view.profile_bindings["Profile 1"], ProfileId([8; 16]));
        assert_eq!(view.items[&fay].profile_id, Some(ProfileId([7; 16])));
        assert!(view.is_archived(&fay));
        let destination = if choice == Choice::Local { "Profile 1" } else { "Profile 2" };
        assert_eq!(view.space_of(&work).unwrap().profile.directory(), destination);
        assert_eq!(view.restore_item("w", &fay).unwrap_err().0,
            "Choose New Space… in this profile before restoring tabs.");
        for op in view.create_space_in_profile_ops("Fay", "new", "Default").unwrap() {
            view.apply(&op);
        }
        view.restore_item("w", &fay).unwrap();
        assert_eq!(view.space_of(&fay).unwrap().id, "new");
    }
    Ok(())
}

#[test]
fn kept_archive_moved_to_another_archive_follows_the_answer() -> Result<()> {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    let mut shared = retire(&base);
    shared
        .restore_item_in_profile("w", &tab, Some("Profile 1"))
        .unwrap();
    shared.archive_item(&tab).unwrap();
    let (prior, remote) = states(&base, &shared)?;
    base.delete_space("extra").unwrap();
    base.delete_space("home").unwrap();
    let preview = |c: &Choices| replica_preview([1; 16], &base, c, &remote, Some(&prior));
    let question = preview(&answer(7))?;
    assert_eq!(question.conflicts.len(), 1);
    let key = Key::v1("item", &tab);
    for choice in [Choice::Local, Choice::Remote] {
        let mut c = question.choices.clone();
        c.values.push(Resolution {
            key: key.clone(),
            field: "membership".into(),
            choice,
        });
        let review = preview(&c)?;
        assert!(review.ready(), "{:?}", review.conflicts);
        assert_eq!(review.mapping.id(&tab), tab);
        let edit = review.batches.iter().flatten().find(|op| op.key == key);
        assert_eq!(edit.is_some(), choice == Choice::Local);
        if let Some(op) = edit {
            let item: records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            assert_eq!(item.profile, wire::hex(&[7; 16]));
            assert_eq!(item.state, records::ItemState::Archived);
        }
    }
    Ok(())
}

enum Join { Creator, Pairing, Rejoin, Kept }

fn install_after(join: &Join, edit: impl FnOnce(&mut Workspace) -> Vec<crate::model::Op>) -> Result<(Workspace, Workspace, Result<()>)> {
    let genesis = crate::sync::membership::Genesis::generate("https://example.com".into(), [43; 16])?;
    let epoch = genesis.epoch()?;
    let mut base = workspace();
    base.create_folder("folder", "Folder", "home:pinned", 0, &[]).unwrap();
    base.create_tab("w", "https://pinned.test/").unwrap();
    let pinned = base.selected("w").unwrap().to_owned();
    base.move_item(&pinned, "folder", 0, false).unwrap();
    base.create_tab("w", "https://archived.test/").unwrap();
    let archived = base.selected("w").unwrap().to_owned();
    base.archive_item(&archived).unwrap();
    base.create_tab("w", "https://today.test/").unwrap();
    let mut shared = if matches!(join, Join::Kept) { retire(&base) } else { base.clone() };
    if !matches!(join, Join::Kept) { shared.create_tab("w", "https://peer.test/").unwrap(); }
    let (prior, mut state) = states(&base, &shared)?;
    if matches!(join, Join::Creator) { state = State::default(); }
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.sqlite");
    let pins = std::sync::Arc::new(Pins::default());
    crate::storage::Store::open(&path).unwrap().0.write_confirmed(base.to_ops())?;
    let rejoin = matches!(join, Join::Rejoin | Join::Kept);
    if rejoin {
        let db = Connection::open(&path)?;
        let (_, directory, pin) = initial();
        Replica::install(&db, &*pins, pin, directory, Map::default(), prior)?;
    }
    let store = crate::storage::Store::open_pinned(&path, None, pins.clone()).unwrap().0;
    if rejoin {
        store.with_replica(|mac| { mac.image.removed = true; mac.save() })?;
    }
    let backup = dir.path().join("backup.sqlite");
    store.sync_backup(backup.clone())?;
    let client = Client::new(&Clocked, "https://relay.example", [42; 16], [43; 16], Zeroizing::new(A))?;
    let (m, directory, _) = initial();
    let other = public_key(&[46; 32]);
    let pin = StatePin::from_trusted(&encode(&m.sign(&A)?), vec![(public_key(&A), [1; 16]), (other, [2; 16])], &directory, digest(&other))?;
    let pairing = matches!(join, Join::Pairing).then_some(([3; 32], Some(epoch.roster())));
    let creator = Creator { pairing, pin, directory, map: Map::default(), state, group: [42; 16], client: &client };
    let choices = if matches!(join, Join::Kept) { answer(7) } else { Choices::default() };
    let review = creator.preview(&backup, &choices)?;
    assert!(review.ready(), "{:?} {:?}", review.conflicts, review.too_large);
    let mut edited = store.replica_local()?;
    let before = edited.clone();
    let ops = edit(&mut edited);
    assert!(!ops.is_empty() && edited != before, "the edit did nothing");
    store.write_confirmed(ops)?;
    let edited = store.replica_local()?;
    let result = creator.install_as(&store, &backup, &review.choices, review.approved_content, if rejoin { Some(&[]) } else { None });
    assert_eq!(store.replica_active(), result.is_ok() || rejoin);
    Ok((edited, store.replica_local()?, result))
}

fn find(w: &Workspace, want: &str) -> String {
    use crate::model::ItemKind;
    w.items.values().find(|i| matches!(&i.kind, ItemKind::Tab { url, .. } if url == want)).unwrap().id.clone()
}

fn retitle(w: &mut Workspace, url: &str) -> Vec<crate::model::Op> {
    use crate::model::{ItemKind, Op, Record};
    let id = find(w, url);
    let mut item = w.items[&id].clone();
    let ItemKind::Tab { saved_title, .. } = &mut item.kind else { unreachable!() };
    *saved_title = Some("New page title".into());
    let op = Op::Put(Record::Item(item));
    w.apply(&op);
    vec![op]
}

type Edit = fn(&mut Workspace) -> Vec<crate::model::Op>;

#[test]
fn browsing_after_approval_installs_the_latest_pages() -> Result<()> {
    use crate::model::{Op, Record};
    let edits: &[(&str, Edit)] = &[
        ("activity", |w| { let id = find(w, "https://today.test/"); let op = Op::Put(Record::LastSelected { item: id, at: 1_900_000_000_000 }); w.apply(&op); vec![op] }),
        ("select", |w| { let id = find(w, "https://pinned.test/"); w.select_item_at("w", &id, 1_900_000_000_000).unwrap() }),
        ("page title today", |w| retitle(w, "https://today.test/")),
        ("page title pinned", |w| retitle(w, "https://pinned.test/")),
        ("page title archived", |w| retitle(w, "https://archived.test/")),
        ("window", |w| w.set_window_presentation("w", Some(crate::model::LittleWindowFrame { x: 1.0, y: 2.0, width: 700.0, height: 500.0 }), 300.0, true).unwrap()),
        ("collapse folder", |w| w.set_folder_collapsed("folder", true).unwrap()),
        ("collapse section", |w| w.set_section_collapsed("home", true).unwrap()),
    ];
    for join in [Join::Creator, Join::Pairing, Join::Rejoin, Join::Kept] {
        for (name, edit) in edits {
            let (before, after, result) = install_after(&join, edit)?;
            assert_eq!(result, Ok(()), "{name}");
            let pages = |w: &Workspace| w.items.values().filter_map(|i| match &i.kind {
                crate::model::ItemKind::Tab { url, saved_title } => Some((url.clone(), saved_title.clone())),
                _ => None,
            }).collect::<BTreeSet<_>>();
            assert!(pages(&before).is_subset(&pages(&after)), "{name}");
            for (id, at) in &before.last_selected {
                assert!(after.last_selected.get(id).is_some_and(|new| new / 60_000 >= at / 60_000), "{name}");
            }
        }
    }
    Ok(())
}

#[test]
fn changing_the_workspace_after_approval_requires_another_review() -> Result<()> {
    use crate::model::{Op, Record};
    let edits: &[(&str, Edit)] = &[
        ("navigate pinned", |w| { let id = find(w, "https://pinned.test/"); w.set_tab_url(&id, "https://moved.test/").unwrap() }),
        ("open", |w| w.create_tab("w", "https://new.test/").unwrap()),
        ("archive", |w| { let id = find(w, "https://today.test/"); w.archive_item(&id).unwrap() }),
        ("restore", |w| { let id = find(w, "https://archived.test/"); w.restore_item("w", &id).unwrap() }),
        ("delete archived", |w| { let id = find(w, "https://archived.test/"); w.delete_archive_item(&id).unwrap() }),
        ("move", |w| { let id = find(w, "https://today.test/"); w.move_item(&id, "home:pinned", 0, false).unwrap() }),
        ("rename tab", |w| { let id = find(w, "https://today.test/"); w.rename_tab(&id, "Mine").unwrap() }),
        ("rename folder", |w| w.rename_folder("folder", "Mine").unwrap()),
        ("create folder", |w| w.create_folder("second", "Second", "home:pinned", 0, &[]).unwrap()),
        ("delete folder", |w| w.delete_folder("folder").unwrap()),
        ("split", |w| { let id = find(w, "https://today.test/"); w.add_split_pane(&id, SplitSide::Right).unwrap().0 }),
        ("rename space", |w| w.rename_space("home", "Mine").unwrap()),
        ("space icon", |w| w.set_space_icon("home", Some("star".into())).unwrap()),
        ("move space", |w| w.move_space("home", 2).unwrap()),
        ("create space", |w| w.create_space("w", "Second", "second").unwrap()),
        ("delete space", |w| w.delete_space("extra").unwrap()),
        ("rename profile", |w| vec![w.rename_profile("Default".into(), "Mine").unwrap()]),
        ("archive after", |w| w.set_archive_after(crate::model::Profile::Default, crate::model::ArchiveAfter::Days30)),
        ("theme", |w| w.set_theme(crate::model::Theme::Dark)),
        ("shortcut", |w| { let op = Op::Put(Record::KeyBinding { command: "new_tab".into(), key: None }); w.apply(&op); vec![op] }),
        ("link rule", |w| w.add_rule(crate::routing::Rule { id: "rule".into(), conditions: vec![crate::routing::UrlCondition { style: crate::routing::MatchStyle::Contains, text: "x.test".into() }], destination: crate::routing::Destination::Space(crate::routing::SpaceTarget::MostRecent), profile: crate::model::Profile::Default }).unwrap()),
    ];
    for join in [Join::Pairing, Join::Kept] {
        for (name, edit) in edits {
            let (before, after, result) = install_after(&join, edit)?;
            assert!(result.is_err(), "{name}");
            assert!(before == after, "{name}");
        }
    }
    Ok(())
}

fn folders(count: usize) -> Workspace {
    let mut base = workspace();
    let tab = base.selected("w").unwrap().to_owned();
    base.create_folder("folder", "Docs", "extra:pinned", 0, std::slice::from_ref(&tab)).unwrap();
    for i in 1..count {
        let mut folder = base.items["folder"].clone();
        folder.id = format!("folder-{i:05}");
        folder.membership.order = format!("V{i:08}z");
        let mut child = base.items[&tab].clone();
        child.id = format!("tab-{i:05}");
        child.membership.parent = Some(folder.id.clone());
        base.items.insert(folder.id.clone(), folder);
        base.items.insert(child.id.clone(), child);
    }
    base
}

#[test]
fn keeping_many_folders_reads_the_shared_items_once() -> Result<()> {
    use super::super::send::FOLDER_ENTRY_VISITS;
    let base = folders(32);
    let (prior, remote) = states(&base, &retire(&base))?;
    FOLDER_ENTRY_VISITS.set(0);
    let review = replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior))?;
    assert!(review.ready());
    assert_eq!(FOLDER_ENTRY_VISITS.get(), remote.entries.len());
    Ok(())
}

#[test]
fn kept_trees_match_full_scan_batches_and_oversized_folders() -> Result<()> {
    use super::super::send::FULL_SCAN;
    use rand::{Rng, SeedableRng, rngs::StdRng};

    let mut rng = StdRng::seed_from_u64(275);
    for (count, nested, oversized) in [(18, 8, false), (250, 70, false), (300, 270, true)] {
        let mut base = folders(count);
        let mut parents = vec!["folder".to_owned()];
        for i in 1..=nested {
            let id = format!("folder-{i:05}");
            let parent = &parents[rng.gen_range(0..parents.len())];
            base.items.get_mut(&id).unwrap().membership.parent = Some(parent.clone());
            parents.push(id);
        }
        base.check_tree().unwrap();
        let (prior, remote) = states(&base, &retire(&base))?;
        let preview = || replica_preview([1; 16], &base, &answer(7), &remote, Some(&prior));
        FULL_SCAN.set(true);
        let expected = preview()?;
        FULL_SCAN.set(false);
        let actual = preview()?;
        assert_eq!(actual.batches, expected.batches);
        assert_eq!(actual.too_large, expected.too_large);
        assert_eq!(!actual.too_large.is_empty(), oversized);
        if count == 250 {
            assert!(actual.batches.len() > 1);
        }
    }
    Ok(())
}
