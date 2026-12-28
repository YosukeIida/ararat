use super::*;
use crate::model::{Profile, ProfileId, SplitSide};
use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
use crate::storage::Store;
use crate::sync::initial::{Choices, Mapping};

fn with_private_roots(edit: impl FnOnce(&Store, &mut Workspace, &Mapping, &str, &str) -> Result<()>) -> Result<()> {
    check_private_roots(false, edit)
}

fn check_private_roots(include: bool, edit: impl FnOnce(&Store, &mut Workspace, &Mapping, &str, &str) -> Result<()>) -> Result<()> {
    let (mut local, tab) = removed_space_workspace();
    local.create_folder("folder", "Private", "home:pinned", 0, &[]).unwrap();
    local.create_tab("w", "https://pane.test/").unwrap();
    let pane = local.selected("w").unwrap().to_owned();
    let split = local.add_split_pane(&pane, SplitSide::Right).unwrap().1.split;
    local.create_space("w", "Private", "private").unwrap();
    local.profile_bindings.insert("Profile 1".into(), ProfileId([5; 16]));
    local.profile_names.insert("Profile 1".into(), local.profile_names["Default"].clone());
    let choices = Choices {
        keep_local: BTreeSet::from([
            Key::v1("space", "private"), Key::v1("item", "folder"),
            Key::v1("item", &split), Key::v1("profile_name", &hex(&[5; 16])),
        ]),
        ..Default::default()
    };
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("workspace");
    let backup = dir.path().join("backup");
    let pins = std::sync::Arc::new(ack_test::Pins::default());
    let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
    store.write_confirmed(local.to_ops())?;
    store.sync_backup(backup.clone())?;
    let client = Client::new(&ack_test::Clocked, "https://relay.example", [42; 16], [43; 16], zeroize::Zeroizing::new([45; 32]))?;
    let (_, directory, pin) = ack_test::initial();
    let creator = Creator { pairing: None, pin, directory, map: Map::default(), state: State::default(), group: [42; 16], client: &client };
    let review = creator.preview(&backup, &choices)?;
    assert!(review.ready(), "{:?}", review.review()?);
    creator.install(&store, &backup, &choices, review.approved_content)?;
    let mut local = store.replica_local()?;
    let tab = review.mapping.id(&tab.id);
    let pane = review.mapping.id(&pane);
    assert_eq!(local.shown_space("w"), Some(review.mapping.id("private").as_str()));
    edit(&store, &mut local, &review.mapping, &tab, &pane)?;
    drop(store);
    let (store, mut local) = Store::open_pinned(&path, None, pins).unwrap();
    if include {
        let selected = BTreeSet::from([Key::v1("item", &tab)]);
        let review = store.include_local(selected.clone(), None)?;
        let rows = review["rows"].as_array().unwrap();
        let send: Vec<_> = rows.iter().filter(|row| row["kept"] == false).collect();
        assert_eq!(send.len(), 1);
        assert_eq!(send[0]["name"], "Shared again");
        assert_eq!(send[0]["url"], "https://updated.test/");
        assert_eq!(send[0]["space"], "home");
        assert_eq!(store.local_sync_rows()?.as_array().unwrap().len(), rows.len());
        store.include_local(selected, Some(review["approval"].as_str().unwrap().into()))?;
        assert_eq!(store.local_sync_rows()?.as_array().unwrap().len(), rows.len() - 1);
    }
    store.write_confirmed(local.rename_space("home", "Shared edit").unwrap())?;
    store.with_replica(|mac| {
        let now = 1_900_000_000;
        let session = mac.image.session(&client, &[2; 32], &[44; 32], now, 128)?;
        while let Some(intent) = mac.image.queue.pop_front() {
            mac.build(&session, &intent, &local, now)?;
            apply_shared_edit(mac, &session.keys, &intent, now)?;
        }
        let shared = crate::sync::initial::remote_records(mac.state());
        let home: records::SpaceBody = serde_json::from_slice(&shared[&Key::v1("space", "home")])?;
        assert_eq!(home.title, "Shared edit");
        let item: records::ItemBody = serde_json::from_slice(&shared[&Key::v1("item", &tab)])?;
        assert_eq!(item.membership.parent.as_deref(), Some("home:today"));
        assert_eq!(item.title.as_deref(), include.then_some("Shared again"));
        if include {
            let here: records::ItemBody = serde_json::from_slice(&records::project(&local)?[&Key::v1("item", &tab)])?;
            assert_eq!(item.kind, here.kind);
            assert_eq!(item.membership.order, here.membership.order);
        }
        for key in shared.keys() {
            match key.kind.as_str() {
                "item" | "last_selected" => assert_eq!(key.id, tab),
                "space" => assert_eq!(key.id, "home"),
                "routing_rule" | "routing_default" => panic!("shared a private destination"),
                "archive_after" | "profile_name" => assert_eq!(key.id, hex(&[4; 16])),
                _ => {}
            }
        }
        Ok(())
    })
}

#[test]
fn include_a_tab_after_leaving_a_private_split_and_restarting() -> Result<()> {
    check_private_roots(true, |store, local, _, tab, pane| {
        store.write_confirmed(local.make_split(tab, pane, SplitSide::Right).unwrap().0)?;
        store.write_confirmed(local.set_tab_url(tab, "https://updated.test/").unwrap())?;
        store.write_confirmed(local.separate_pane(tab).unwrap())?;
        store.write_confirmed(local.move_item(tab, "home:today", 0, false).unwrap())?;
        store.write_confirmed(local.rename_tab(tab, "Shared again").unwrap())
    })
}

#[test]
fn a_tab_opened_in_a_private_space_stays_private_even_after_moving_to_shared_today() -> Result<()> {
    with_private_roots(|store, local, _, _, _| {
        store.write_confirmed(local.create_tab("w", "https://private.test/").unwrap())?;
        let id = local.selected("w").unwrap().to_owned();
        store.write_confirmed(local.move_item(&id, "home:today", 0, false).unwrap())?;
        store.write_confirmed(local.rename_tab(&id, "Still private").unwrap())?;
        store.write_confirmed(local.stamp_selection(&id, 1_900_000_000_000))?;
        Ok(())
    })
}

#[test]
fn a_rule_for_a_private_space_stays_on_this_mac() -> Result<()> {
    with_private_roots(|store, local, mapping, _, _| {
        let destination = Destination::Space(SpaceTarget::Space(mapping.id("private")));
        store.write_confirmed(local.set_default_destination(destination.clone()).unwrap())?;
        store.write_confirmed(local.add_rule(Rule {
            id: "private-rule".into(),
            conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "private.test".into() }],
            profile: Profile::Default,
            destination,
        }).unwrap())
    })
}

#[test]
fn a_private_profile_keeps_new_spaces_and_their_tabs_local() -> Result<()> {
    with_private_roots(|store, local, _, _, _| {
        store.write_confirmed(local.create_space_in_profile_ops("Private work", "work", "Profile 1").unwrap())?;
        *local = store.replica_local()?;
        store.write_confirmed(local.show_space("w", "work").unwrap())?;
        let profile = Profile::Named("Profile 1".into());
        store.write_confirmed(local.set_archive_after(profile.clone(), crate::model::ArchiveAfter::Days7))?;
        store.write_confirmed(local.add_rule(Rule {
            id: "work-rule".into(),
            conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "work.test".into() }],
            profile,
            destination: Destination::Space(SpaceTarget::MostRecent),
        }).unwrap())?;
        store.write_confirmed(local.create_tab("w", "https://work.test/").unwrap())
    })
}

#[test]
fn new_tabs_in_private_folders_and_splits_stay_local() -> Result<()> {
    with_private_roots(|store, local, mapping, _, pane| {
        store.write_confirmed(local.create_folder("nested", "Nested", &mapping.id("folder"), 0, &[]).unwrap())?;
        let mut ops = local.create_tab("w", "https://folder.test/").unwrap();
        let id = local.selected("w").unwrap().to_owned();
        ops.extend(local.move_item(&id, "nested", 0, false).unwrap());
        store.write_confirmed(ops)?;
        let (ops, added) = local.add_split_pane(pane, SplitSide::Right).unwrap();
        store.write_confirmed(ops)?;
        store.write_confirmed(local.set_tab_url(&added.pane, "https://split.test/").unwrap())
    })
}

#[test]
fn moving_a_shared_tab_into_a_private_container_leaves_the_other_mac_unchanged() -> Result<()> {
    for target in ["private:today", "folder", "split"] {
        with_private_roots(|store, local, mapping, tab, pane| {
            let ops = if target == "split" {
                local.make_split(tab, pane, SplitSide::Right).unwrap().0
            } else {
                local.move_item(tab, &mapping.id(target), 0, false).unwrap()
            };
            store.write_confirmed(ops)?;
            store.write_confirmed(local.rename_tab(tab, "Private title").unwrap())
        })?;
    }
    Ok(())
}
