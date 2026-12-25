use super::*;

fn shared(record: &Record) -> bool {
    match record {
        Record::RetiredProfile(_)
        | Record::KeyBinding { command: _, key: _ }
        | Record::Settings(_)
        | Record::ArchiveAfter {
            profile: _,
            value: _,
        }
        | Record::LastSelected { item: _, at: _ }
        | Record::Space(_)
        | Record::Item(_)
        | Record::RoutingRule { order: _, rule: _ }
        | Record::RoutingDefault { destination: _ }
        | Record::ProfileName {
            directory: _,
            value: _,
        } => true,
        Record::ProfileDeletion {
            directory: _,
            state: _,
        }
        | Record::ProfileBinding {
            directory: _,
            profile_id: _,
        }
        | Record::FolderState {
            item: _,
            collapsed: _,
        }
        | Record::SectionState {
            space: _,
            collapsed: _,
        }
        | Record::RepairedToday { item: _, at: _ }
        | Record::Window(_)
        | Record::LastClosedWindow(_)
        | Record::LittleWindow(_)
        | Record::LittleWindowDevice(_)
        | Record::DownloadDevice(_)
        | Record::HistoryPurge {
            id: _,
            profile: _,
            item: _,
            changed_at: _,
        }
        | Record::HistoryProfile {
            item: _,
            profile: _,
        }
        | Record::WebStoreExtensions {
            directory: _,
            extensions: _,
        } => false,
    }
}

#[test]
fn record_fields_after_install_and_reopen() {
    let (mut world, mut macs) = World::new(2);
    let at = 1_700_000_012_345;
    let reading = pins(&macs[0].path).reading.lock().unwrap().clone().unwrap();
    macs[0].store().sync_record_sample(ararat_core::sync::clock::Sample {
        reading,
        relay_millis: at,
    }).unwrap();
    let tab = home(&mut world, &mut macs);
    let m = &mut macs[0];
    let (pane, _, split) = make_pair(m, SplitSide::Right);
    let mut ops =
        m.ws.create_folder("folder", "Folder", "home:pinned", 0, &[])
            .unwrap();
    ops.extend(m.ws.rename_tab(&pane, "Pane").unwrap());
    ops.extend(m.ws.archive_item(&tab).unwrap());
    ops.extend(
        m.ws.add_rule(rule("route", Destination::LittleWindow(Profile::Default)))
            .unwrap(),
    );
    let mut space = m.ws.spaces[0].clone();
    space.icon = Some("star".into());
    space.look = Some(Look {
        colors: vec![LookColor {
            red: 0.1,
            green: 0.2,
            blue: 0.3,
            x: 0.4,
            y: 0.5,
        }],
        opacity: 0.8,
        grain: 0.1,
        glass: true,
        appearance: Appearance::Dark,
    });
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/sync-v1/records.json")).unwrap();
    let settings: Settings = serde_json::from_str(
        fixture
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["kind"] == "settings")
            .unwrap()["changed"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    let mut item = m.ws.items[&pane].clone();
    if let ItemKind::Tab { saved_title, .. } = &mut item.kind {
        *saved_title = Some("Saved".into());
    }
    let mut pair = m.ws.items[&split].clone();
    if let ItemKind::Split { width_factors, .. } = &mut pair.kind {
        *width_factors = vec![(pane.clone(), 1.2)];
    }
    for record in [
        Record::Space(space),
        Record::KeyBinding {
            command: "force_reload".into(),
            key: Some(ararat_core::key_bindings::KeyCombination {
                key: "u".into(),
                command: true,
                option: true,
                control: false,
                shift: true,
            }),
        },
        Record::Item(item),
        Record::Item(pair),
        Record::Settings(settings),
        Record::ArchiveAfter {
            profile: Profile::Default,
            value: ArchiveAfter::Days7,
        },
        Record::RoutingDefault {
            destination: Destination::LittleWindow(Profile::Default),
        },
        Record::FolderState {
            item: "folder".into(),
            collapsed: true,
        },
    ] {
        assert_eq!(
            shared(&record),
            !matches!(record, Record::FolderState { .. })
        );
        let op = Op::Put(record);
        m.ws.apply(&op);
        ops.push(op);
    }
    for (item, time) in &mut m.ws.last_selected {
        *time = at;
        ops.push(Op::Put(Record::LastSelected { item: item.clone(), at }));
    }
    m.write(ops);
    let expected = m.ws.clone();
    world.settle(&mut macs).unwrap();
    macs[1].reopen(true);
    let actual = &macs[1].ws;
    let Settings {
        new_tab_row_shown: _,
        space_scroll_direction: _,
        tooltips_shown: _,
        little_window_open_in: _,
        little_window_close_after: _,
        theme: _,
        site_defaults:
            SiteDefaults {
                camera: _,
                microphone: _,
                location: _,
                notifications: _,
                popups: _,
                automatic_downloads: _,
                sound: _,
                auto_picture_in_picture: _,
            },
        privacy:
            PrivacySettings {
                third_party_cookies: _,
                global_privacy_control: _,
                history_retention: _,
            },
        startup: _,
        warn_before_quitting: _,
    } = &actual.settings;
    assert_eq!(actual.settings, expected.settings);
    for Space {
        id: _,
        order: _,
        title: _,
        profile: _,
        icon: _,
        look,
        pinned: _,
        today: _,
        favorites: _,
    } in &actual.spaces
    {
        if let Some(Look {
            colors,
            opacity: _,
            grain: _,
            glass: _,
            appearance: _,
        }) = look
        {
            for LookColor {
                red: _,
                green: _,
                blue: _,
                x: _,
                y: _,
            } in colors
            {}
        }
    }
    for StoredRule {
        order: _,
        rule:
            Rule {
                id: _,
                conditions,
                destination: _,
                profile: _,
            },
    } in actual.routing_rules.values()
    {
        for UrlCondition { style: _, text: _ } in conditions {}
    }
    assert_eq!(actual.spaces, expected.spaces);
    assert_eq!(actual.profile_names, expected.profile_names);
    assert_eq!(actual.profile_bindings, expected.profile_bindings);
    assert_eq!(actual.retired_profiles, expected.retired_profiles);
    assert_eq!(actual.routing_default, expected.routing_default);
    assert_eq!(actual.routing_rules, expected.routing_rules);
    assert_eq!(actual.key_binding_overrides, expected.key_binding_overrides);
    assert_eq!(actual.archive_after, expected.archive_after);
    assert!(actual.folder_collapsed.is_empty());
    assert_eq!(actual.items.len(), expected.items.len());
    for (id, item) in &expected.items {
        let Item {
            id: _,
            profile_id: _,
            membership:
                Membership {
                    parent: _,
                    order: _,
                    previous_parent: _,
                    hlc: _,
                },
            title: _,
            kind,
            lifecycle: _,
            lifecycle_changed_at: _,
            archive: _,
        } = item;
        match kind {
            ItemKind::Container => continue,
            ItemKind::Tab {
                url: _,
                saved_title: _,
            }
            | ItemKind::Folder
            | ItemKind::Split {
                orientation: _,
                width_factors: _,
            } => {}
        }
        let mut wanted = item.clone();
        let found = &actual.items[id];
        wanted.membership.hlc = found.membership.hlc.clone();
        if wanted.lifecycle != Lifecycle::Archived {
            wanted.lifecycle = Lifecycle::Unloaded;
            wanted.lifecycle_changed_at = found.lifecycle_changed_at;
        }
        assert_eq!(found, &wanted);
    }
    for (id, at) in &expected.last_selected {
        assert_eq!(actual.last_selected[id], at / 60000 * 60000);
    }
}

#[test]
fn archive_time_only_is_not_a_question() {
    let (mut world, mut macs) = World::new(2);
    let id = home(&mut world, &mut macs);
    let ops = macs[0].ws.archive_item(&id).unwrap();
    macs[0].write(ops);
    let stamp = macs[0].ws.items[&id].lifecycle_changed_at;
    world.settle(&mut macs).unwrap();
    let ops = macs[1].ws.rename_tab(&id, "Archived name").unwrap();
    macs[1].write(ops);
    world.settle(&mut macs).unwrap();
    macs[0].reopen(true);
    assert_eq!(macs[0].ws.items[&id].lifecycle_changed_at, stamp);
    let state = macs[1].store().sync_state().unwrap();
    for time in [0, u64::MAX] {
        let mut local = macs[1].ws.clone();
        assert_eq!(local.items[&id].lifecycle_changed_at, stamp);
        local.items.get_mut(&id).unwrap().lifecycle_changed_at = time;
        let review =
            ararat_core::sync::initial::preview(GROUP, &local, &state, &Default::default())
                .unwrap();
        assert!(review.conflicts.is_empty());
        assert!(review.added.is_empty());
        let encoded = serde_json::to_value(&review).unwrap();
        let batches: Vec<Vec<Operation>> =
            serde_json::from_value(encoded["batches"].clone()).unwrap();
        let replacement = batches
            .iter()
            .flatten()
            .find(|op| op.key == Key::v1("item", &id));
        let at = replacement.map(|op| {
            let body: serde_json::Value =
                serde_json::from_slice(op.body.as_ref().unwrap()).unwrap();
            body["archived_at"].as_u64().unwrap()
        });
        assert_eq!(at.unwrap_or(stamp), stamp.max(time));
    }
}

#[test]
fn archive_clock_edges() {
    let (mut world, mut macs) = World::new(2);
    let id = home(&mut world, &mut macs);
    let m = &mut macs[0];
    let ops = m.ws.archive_item(&id).unwrap();
    m.write(ops);
    let key = Key::v1("item", &id);
    let raw = m.view();
    let mut item: serde_json::Value = serde_json::from_slice(&raw[&key]).unwrap();
    let valid =
        |item: &serde_json::Value| records::parse(&key, &serde_json::to_vec(item).unwrap()).is_ok();
    item.as_object_mut().unwrap().remove("archived_at");
    assert!(!valid(&item));
    for value in ["null", "-1", "0.1", "18446744073709551616"] {
        item["archived_at"] = serde_json::from_str(value).unwrap();
        assert!(!valid(&item));
    }
    for at in [0, u64::MAX] {
        item["archived_at"] = at.into();
        assert!(valid(&item));
    }
    item["state"] = "live".into();
    item["source_today"] = serde_json::Value::Null;
    assert!(!valid(&item));
    let mut ws = m.ws.clone();
    let mut tab = ws.items.remove(&id).unwrap();
    for (name, stamp) in [("é", u64::MAX), ("é", u64::MAX), ("old", 0)] {
        tab.id = name.into();
        tab.lifecycle_changed_at = stamp;
        ws.items.insert(name.into(), tab.clone());
    }
    assert_eq!(
        ws.archive()
            .iter()
            .map(|i| i.id.as_str())
            .collect::<Vec<_>>(),
        ["é", "é", "old"]
    );
    ws.restore_item("w", "é").unwrap();
    assert_ne!(ws.items["é"].lifecycle_changed_at, u64::MAX);
    ws.archive_item("é").unwrap();
    assert_ne!(ws.items["é"].lifecycle_changed_at, u64::MAX);
}

#[test]
fn empty_archived_split_is_stored_but_hidden() {
    let (mut world, mut macs) = World::new(2);
    home(&mut world, &mut macs);
    let (a, b, split) = make_pair(&mut macs[0], SplitSide::Right);
    let ws = &mut macs[0].ws;
    ws.archive_item(&split).unwrap();
    assert!(ws.archive().iter().any(|i| i.id == split));
    ws.items.remove(&a);
    ws.items.remove(&b);
    assert!(ws.archive().iter().all(|i| i.id != split));
    assert!(
        records::project(ws)
            .unwrap()
            .contains_key(&Key::v1("item", &split))
    );
}
