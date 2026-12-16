use super::*;
use ararat_core::{
    import::{arc_sidebar, bind_imported_items},
    model::Profile,
    routing::{Destination, SpaceTarget},
};
fn open(name: &str) -> (Store, Workspace) {
    let p = temporary(name);
    Store::open_pinned(&p, Some(false), sync_support::pins(&p)).unwrap()
}

struct Net {
    relay: LocalRelay,
    epoch: Arc<Epoch>,
    joined: Arc<Epoch>,
    genesis: Genesis,
    peer: DeviceKeys,
}

fn publish(
    net: &Net,
    db: &Store,
    backup: std::path::PathBuf,
    joiner: bool,
    choices: Choices,
    lease: u8,
) -> Result<Workspace, String> {
    let (epoch, keys, role) = if joiner {
        (&net.joined, &net.peer, InitialRole::Joiner)
    } else {
        (&net.epoch, &net.genesis.keys, InitialRole::Creator)
    };
    let st = || stage(&net.relay, db, epoch, &net.genesis.secrets, keys);
    let staged = st();
    let preview = db
        .sync_initial_preview(epoch, &staged, &backup, &choices)
        .map_err(|e| e.0)?;
    if !preview.ready() {
        return Err(format!("not ready {:?}", preview.conflicts));
    }
    let lease = net.relay.lock().lease([lease; 16]);
    db.sync_begin_initial(
        epoch.clone(),
        staged,
        Publication {
            role,
            lease: lease.clone(),
            approval: preview.approved_content,
            choices,
            backup,
            device: keys.candidate().unwrap().id,
        },
        NOW,
    )
    .map_err(|e| e.0)?;
    loop {
        match db
            .sync_initial_step(
                epoch.clone(),
                st(),
                lease.clone(),
                keys.signing.clone(),
                NOW,
            )
            .map_err(|e| e.0)?
        {
            PublicationStep::Append(b) => append(&net.relay, epoch, keys, &b),
            PublicationStep::Installed(w) => return Ok(*w),
            _ => panic!("transition"),
        }
    }
}

fn network(a: &Store) -> Net {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = Arc::new(genesis.epoch().unwrap());
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: epoch.clone(),
        checkpoint: Snapshot {
            manifest: genesis.snapshot.manifest.clone(),
            chunks: genesis.snapshot.chunks.clone(),
        },
        state: State::default(),
        logs: Vec::new(),
    }));
    let peer = DeviceKeys::generate().unwrap();
    let target = AdmissionTarget::current(&epoch);
    let proposal = Proposal::add(
        &epoch,
        &genesis.secrets,
        peer.admit(&target, None).unwrap(),
        None,
    )
    .unwrap();
    let joined = Arc::new(
        Epoch::verify_roster(
            &[genesis.roster.clone(), proposal.roster],
            target.group,
            GENERATION,
            target.genesis,
            &genesis.secrets.content,
        )
        .unwrap(),
    );
    let net = Net {
        relay,
        epoch,
        joined,
        genesis,
        peer,
    };
    let backup = temporary("backup-a");
    a.sync_backup(backup.clone()).unwrap();
    publish(&net, a, backup, false, Choices::default(), 7).unwrap();
    net.relay.lock().epoch = net.joined.clone();
    net
}

fn arc_into(db: &Store, w: &mut Workspace) {
    let (mut inc, _) = arc_sidebar(
        include_str!("../fixtures/arc-sidebar-synthetic.json"),
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    let ops = w
        .register_profile_bindings(
            inc.profile_directories()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            false,
        )
        .unwrap();
    db.write_confirmed(ops).unwrap();
    bind_imported_items(w, &mut inc);
    let ops = inc.to_ops();
    for op in &ops {
        w.apply(op)
    }
    db.write_confirmed(ops).unwrap();
}

fn drain(net: &Net, db: &Store, joiner: bool) -> Result<Workspace, String> {
    let keys = if joiner { &net.peer } else { &net.genesis.keys };
    let install = || {
        db.install_sync(
            net.joined.clone(),
            stage(&net.relay, db, &net.joined, &net.genesis.secrets, keys),
            NOW + 10,
        )
        .map_err(|e| format!("install {}", e.0))
    };
    let mut last = install()?;
    for _ in 0..200 {
        match db
            .seal_sync(net.joined.clone(), keys.signing.clone(), NOW + 10)
            .map_err(|e| format!("seal {}", e.0))?
        {
            None => return Ok(last),
            Some(b) => {
                append(&net.relay, &net.joined, keys, &b);
                db.sync_mark_sent(b.header.name).unwrap();
                db.sync_mark_acknowledged(b.header.name).unwrap();
                last = install()?;
            }
        }
    }
    Err("never drains".into())
}

fn two(
    setup_a: impl Fn(&Store, &mut Workspace),
    setup_b: impl Fn(&Store, &mut Workspace),
) -> (Net, Store, Workspace, Store, Workspace, std::path::PathBuf) {
    let (a, mut wa) = open("ta");
    setup_a(&a, &mut wa);
    let net = network(&a);
    let wa = drain(&net, &a, false).unwrap();
    let backup = temporary("tbk");
    let path = backup.with_extension("joining");
    let (b, mut wb) = Store::open_pinned(&path, Some(false), sync_support::pins(&path)).unwrap();
    setup_b(&b, &mut wb);
    b.sync_backup(backup.clone()).unwrap();
    (net, a, wa, b, wb, backup)
}

fn pid(w: &Workspace, d: &str) -> String {
    hex(&w.profile_bindings[d].0)
}

fn pairs(l: &Workspace, s: &Workspace) -> BTreeMap<String, String> {
    l.profile_bindings
        .keys()
        .filter(|d| s.profile_bindings.contains_key(*d))
        .map(|d| (pid(l, d), pid(s, d)))
        .collect()
}

#[test]
fn deleted_rule_summary() {
    let (net, a, mut wa, b, wb, backup) = two(arc_into, arc_into);
    let o = wa.delete_rule("ararat-default-google-meet").unwrap();
    a.write_confirmed(o).unwrap();
    let wa = drain(&net, &a, false).unwrap();
    let c = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let st = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    assert!(
        b.sync_initial_preview(&net.joined, &st, &backup, &c)
            .unwrap()
            .review()
            .unwrap()["summary"]
            .to_string()
            .contains("removed from this Mac")
    );
    let w = publish(&net, &b, backup, true, c, 9).unwrap();
    let na = drain(&net, &a, false).unwrap();
    for mac in [w, na] {
        assert!(!mac.routing_rules.contains_key("ararat-default-google-meet"));
    }
}

#[test]
fn rule_profile_and_space_are_one_answer() {
    for choice in [Choice::Local, Choice::Remote] {
        let (net, a, wa, b, wb, backup) = two(arc_into, |d, w| {
            arc_into(d, w);
            let mut m = w.routing_rules["ararat-default-google-meet"].rule.clone();
            m.profile = Profile::from_directory("Profile 1");
            m.destination = Destination::Space(SpaceTarget::Space("space-home".into()));
            let op = Op::Put(Record::RoutingRule {
                order: w.routing_rules[&m.id].order.clone(),
                rule: m,
            });
            w.apply(&op);
            d.write_confirmed(vec![op]).unwrap();
        });
        let mut c = Choices {
            profiles: pairs(&wb, &wa),
            ..Default::default()
        };
        let st = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
        let p = b
            .sync_initial_preview(&net.joined, &st, &backup, &c)
            .unwrap();
        assert_eq!(p.conflicts.len(), 1);
        let q = &p.conflicts[0];
        assert!(
            p.review().unwrap()["questions"][0]["local"]
                .as_str()
                .unwrap()
                .contains("Home")
        );
        c.values.push(Resolution {
            key: q.key.clone(),
            field: q.field.clone(),
            choice,
        });
        let expected = if choice == Choice::Local { &wb } else { &wa };
        for mac in [
            publish(&net, &b, backup, true, c, 9).unwrap(),
            drain(&net, &a, false).unwrap(),
        ] {
            let rule = |w: &Workspace| w.routing_rules["ararat-default-google-meet"].rule.clone();
            assert_eq!(rule(&mac), rule(expected));
        }
    }
}

#[test]
fn answers_survive_publication_restart() {
    reapprove(false);
}

#[test]
fn answer_after_first_append_uses_saved_ids() {
    reapprove(true);
}

fn reapprove(partial: bool) {
    let (net, a, mut wa, b, wb, backup) = two(arc_into, |d, w| {
        arc_into(d, w);
        d.write_confirmed(w.archive_item("tab-spec").unwrap())
            .unwrap();
        let o = w.rename_space("space-work", "Studio").unwrap();
        d.write_confirmed(o).unwrap();
    });
    let mut choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let keys = &net.peer;
    let st = || stage(&net.relay, &b, &net.joined, &net.genesis.secrets, keys);
    let fill = |choices: &mut Choices, p: &initial::Preview| {
        for c in &p.conflicts {
            choices.values.push(Resolution {
                key: c.key.clone(),
                field: c.field.clone(),
                choice: Choice::Local,
            });
        }
    };
    let p = b
        .sync_initial_preview(&net.joined, &st(), &backup, &choices)
        .unwrap();
    fill(&mut choices, &p);
    let p = b
        .sync_initial_preview(&net.joined, &st(), &backup, &choices)
        .unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    b.sync_begin_initial(
        net.joined.clone(),
        st(),
        Publication {
            role: InitialRole::Joiner,
            lease: lease.clone(),
            approval: p.approved_content,
            choices,
            backup: backup.clone(),
            device: keys.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    if partial {
        let x = take_append(
            b.sync_initial_step(
                net.joined.clone(),
                st(),
                lease.clone(),
                keys.signing.clone(),
                NOW,
            )
            .unwrap(),
        );
        append(&net.relay, &net.joined, keys, &x);
    }
    let o = if !partial {
        wa.create_tab("owner", "https://example.test/meanwhile")
            .unwrap()
    } else {
        wa.rename_space("space-home", "Changed meanwhile").unwrap()
    };
    a.write_confirmed(o).unwrap();
    drain(&net, &a, false).unwrap();
    drop(b);
    let (b, _) = reopen(&backup.with_extension("joining"));
    let st = || stage(&net.relay, &b, &net.joined, &net.genesis.secrets, keys);
    let PublicationStep::NeedsApproval(n) = b
        .sync_initial_step(
            net.joined.clone(),
            st(),
            lease.clone(),
            keys.signing.clone(),
            NOW,
        )
        .unwrap()
    else {
        panic!("no approval needed")
    };
    assert_eq!(n.ready(), !partial);
    let mut restored: Choices =
        serde_json::from_value(n.review().unwrap()["choices"].clone()).unwrap();
    fill(&mut restored, &n);
    let q = b
        .sync_initial_preview(&net.joined, &st(), &backup, &restored)
        .unwrap();
    assert!(q.ready());
    let lease = net.relay.lock().lease([10; 16]);
    b.sync_reapprove_initial(
        net.joined.clone(),
        st(),
        lease.clone(),
        q.approved_content,
        restored,
        NOW,
    )
    .unwrap();
    let installed = loop {
        match b
            .sync_initial_step(
                net.joined.clone(),
                st(),
                lease.clone(),
                keys.signing.clone(),
                NOW,
            )
            .unwrap()
        {
            PublicationStep::Append(x) => append(&net.relay, &net.joined, keys, &x),
            PublicationStep::Installed(w) => break *w,
            _ => panic!("expected installation"),
        }
    };
    for w in [installed, drain(&net, &a, false).unwrap()] {
        assert!(w.spaces.iter().any(|s| s.title == "Studio"));
        let copies = w.items.values().filter(|i| {
            matches!(&i.kind,
            ararat_core::model::ItemKind::Tab { url, .. } if url == "https://docs.example.com/spec")
        });
        assert_eq!(copies.count(), 2);
        if partial {
            assert!(w.spaces.iter().any(|s| s.title == "Home"));
        } else {
            assert!(w.items.values().any(|i| matches!(&i.kind,
                ararat_core::model::ItemKind::Tab { url, .. } if url == "https://example.test/meanwhile")));
        }
    }
}

#[test]
fn fixed_seed_first_syncs() {
    use ararat_core::model::Theme;
    for seed in [1000u64, 1202, 15091, 4254, 6009, 3001, 2002, 5000] {
        let mut state = seed;
        let mut pick = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as usize % n
        };
        let mut edit = |db: &Store, w: &mut Workspace| {
            arc_into(db, w);
            for _ in 0..1 + pick(5) {
                let id = ["tab-spec", "tab-a", "tab-b"][pick(3)];
                let tag = pick(100000);
                let ops = match pick(4) {
                    0 => w
                        .set_tab_url(id, &format!("https://example.test/{tag}"))
                        .unwrap(),
                    1 => w.rename_tab(id, &format!("Tab {tag}")).unwrap(),
                    2 => w
                        .rename_space("space-work", &format!("Work {tag}"))
                        .unwrap(),
                    _ => w.set_theme([Theme::Dark, Theme::Light][pick(2)]),
                };
                db.write_confirmed(ops).unwrap();
            }
        };
        let (a, mut wa) = open("random-a");
        let (b, mut wb) = open("random-b");
        edit(&a, &mut wa);
        edit(&b, &mut wb);
        let net = network(&a);
        let wa = drain(&net, &a, false).unwrap();
        let backup = temporary("random-backup");
        b.sync_backup(backup.clone()).unwrap();
        let mut c = Choices {
            profiles: pairs(&wb, &wa),
            ..Default::default()
        };
        let st = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
        for _ in 0..32 {
            let p = b
                .sync_initial_preview(&net.joined, &st, &backup, &c)
                .unwrap();
            if p.ready() {
                break;
            }
            let q = &p.conflicts[pick(p.conflicts.len())];
            let choice = [Choice::Local, Choice::Remote, Choice::KeepBoth]
                [pick(if q.keep_both { 3 } else { 2 })];
            c.values.push(Resolution {
                key: q.key.clone(),
                field: q.field.clone(),
                choice,
            });
        }
        let right = publish(&net, &b, backup, true, c, 9).unwrap();
        let left = drain(&net, &a, false).unwrap();
        assert_eq!(
            ararat_core::sync::records::project(&left).unwrap(),
            ararat_core::sync::records::project(&right).unwrap(),
            "seed {seed}"
        );
    }
}

#[test]
fn saved_answers_follow_only_unchanged_questions() {
    let (net, a, mut wa, b, wb, backup) = two(arc_into, |d, w| {
        arc_into(d, w);
        d.write_confirmed(w.rename_space("space-work", "Studio").unwrap())
            .unwrap();
        d.write_confirmed(w.set_tab_url("tab-spec", "https://local.test/").unwrap())
            .unwrap();
    });
    let st = || stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let preview = |c: &Choices| {
        b.sync_initial_preview(&net.joined, &st(), &backup, c)
            .unwrap()
    };
    let p = preview(&Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    });
    let mut c: Choices = serde_json::from_value(p.review().unwrap()["choices"].clone()).unwrap();
    for q in p.conflicts {
        c.values.push(Resolution {
            key: q.key,
            field: q.field,
            choice: if q.keep_both {
                Choice::KeepBoth
            } else {
                Choice::Local
            },
        });
    }
    let p = preview(&c);
    assert!(p.ready());
    let summary = p.review().unwrap()["summary"].to_string();
    let lease = net.relay.lock().lease([9; 16]);
    b.sync_begin_initial(
        net.joined.clone(),
        st(),
        Publication {
            role: InitialRole::Joiner,
            lease: lease.clone(),
            approval: p.approved_content,
            choices: c.clone(),
            backup: backup.clone(),
            device: net.peer.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    a.write_confirmed(wa.rename_space("space-work", "Office").unwrap())
        .unwrap();
    drain(&net, &a, false).unwrap();
    let p = preview(&c);
    assert_eq!(p.conflicts.len(), 1);
    assert_eq!(
        p.review().unwrap()["choices"]["values"][0]["field"],
        "kind.url"
    );
    a.write_confirmed(wa.set_tab_url("tab-spec", "https://changed.test/").unwrap())
        .unwrap();
    drain(&net, &a, false).unwrap();
    assert_eq!(preview(&c).conflicts.len(), 2);
    assert!(summary.contains("Studio"));
    a.write_confirmed(wa.set_tab_url("tab-spec", "https://local.test/").unwrap())
        .unwrap();
    drain(&net, &a, false).unwrap();
    let PublicationStep::NeedsApproval(p) = b
        .sync_initial_step(
            net.joined.clone(),
            st(),
            lease,
            net.peer.signing.clone(),
            NOW,
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(p.conflicts.len(), 1);
    assert_eq!(
        p.review().unwrap()["choices"]["values"],
        serde_json::json!([])
    );
}

#[test]
fn empty_space_edits_during_publication_leave_shared_space_intact() {
    for (delete, icon) in [(false, false), (true, false), (false, true)] {
        let (net, a, wa, b, mut wb, backup) = two(
            |d, w| {
                d.write_confirmed(w.create_space("owner", "Home", "home").unwrap())
                    .unwrap();
                d.write_confirmed(w.create_tab("owner", "https://home.test/").unwrap())
                    .unwrap();
            },
            |d, w| {
                d.write_confirmed(w.create_space("owner", "Space", "mine").unwrap())
                    .unwrap()
            },
        );
        let choices = Choices {
            profiles: pairs(&wb, &wa),
            ..Default::default()
        };
        let st = || stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
        let p = b
            .sync_initial_preview(&net.joined, &st(), &backup, &choices)
            .unwrap();
        let lease = net.relay.lock().lease([9; 16]);
        b.sync_begin_initial(
            net.joined.clone(),
            st(),
            Publication {
                role: InitialRole::Joiner,
                lease: lease.clone(),
                approval: p.approved_content,
                choices,
                backup,
                device: net.peer.candidate().unwrap().id,
            },
            NOW,
        )
        .unwrap();
        if delete {
            b.write_confirmed(wb.create_space("owner", "Extra", "extra").unwrap())
                .unwrap();
            b.write_confirmed(wb.delete_space("mine").unwrap()).unwrap();
        } else {
            let mut ops = wb.rename_space("mine", "Renamed").unwrap();
            if icon {
                ops.extend(wb.set_space_icon("mine", Some("star".into())).unwrap());
            }
            b.write_confirmed(ops).unwrap();
        }
        loop {
            match b
                .sync_initial_step(
                    net.joined.clone(),
                    st(),
                    lease.clone(),
                    net.peer.signing.clone(),
                    NOW,
                )
                .unwrap()
            {
                PublicationStep::Append(x) => append(&net.relay, &net.joined, &net.peer, &x),
                PublicationStep::Installed(_) => break,
                _ => panic!(),
            }
        }
        for w in [
            drain(&net, &b, true).unwrap(),
            drain(&net, &a, false).unwrap(),
        ] {
            assert!(w.spaces.iter().any(|s| s.id == "home" && s.title == "Home"));
            if icon {
                assert_eq!(w.spaces[0].icon.as_deref(), Some("star"));
            }
            assert_eq!(w.spaces.len(), if delete { 2 } else { 1 });
        }
    }
}

#[test]
fn kept_copy_edits_survive_publication() {
    for edit in [
        "browse",
        "set page",
        "rename",
        "archive",
        "delete",
        "delete space",
    ] {
        for restart in [false, true] {
            kept_copy_edit(edit, restart);
        }
    }
}

fn kept_copy_edit(edit: &str, restart: bool) {
    use ararat_core::model::ItemKind;
    let local = "https://local.test/";
    let changed = "https://changed.test/";
    let (net, a, wa, mut b, wb, backup) = two(arc_into, |d, w| {
        arc_into(d, w);
        d.write_confirmed(w.set_tab_url("tab-spec", local).unwrap())
            .unwrap();
    });
    let keys = &net.peer;
    let st = |db: &Store| stage(&net.relay, db, &net.joined, &net.genesis.secrets, keys);
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        values: vec![Resolution {
            key: Key::v1("item", "tab-spec"),
            field: "kind.url".into(),
            choice: Choice::KeepBoth,
        }],
        ..Default::default()
    };
    let p = b
        .sync_initial_preview(&net.joined, &st(&b), &backup, &choices)
        .unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    b.sync_begin_initial(
        net.joined.clone(),
        st(&b),
        Publication {
            role: InitialRole::Joiner,
            lease: lease.clone(),
            approval: p.approved_content,
            choices: serde_json::from_value(p.review().unwrap()["choices"].clone()).unwrap(),
            backup: backup.clone(),
            device: keys.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    let step = |db: &Store, lease: &Lease| {
        db.sync_initial_step(
            net.joined.clone(),
            st(db),
            lease.clone(),
            keys.signing.clone(),
            NOW,
        )
        .unwrap()
    };
    append(&net.relay, &net.joined, keys, &take_append(step(&b, &lease)));
    let mut wa = drain(&net, &a, false).unwrap();
    let copy = wa
        .items
        .values()
        .find(|i| matches!(&i.kind, ItemKind::Tab { url, .. } if url == local))
        .unwrap()
        .id
        .clone();
    let ops = match edit {
        "browse" => {
            let mut item = wa.items[&copy].clone();
            item.kind = ItemKind::Tab {
                url: changed.into(),
                saved_title: Some("New page".into()),
            };
            vec![Op::Put(Record::Item(item))]
        }
        "set page" => wa.set_tab_url(&copy, changed).unwrap(),
        "rename" => wa.rename_tab(&copy, "Edited").unwrap(),
        "archive" => wa.archive_item(&copy).unwrap(),
        "delete" => {
            let mut ops = wa.archive_item(&copy).unwrap();
            ops.extend(wa.delete_archive_item(&copy).unwrap());
            ops
        }
        "delete space" => wa.delete_space("space-work").unwrap(),
        _ => unreachable!(),
    };
    a.write_confirmed(ops).unwrap();
    drain(&net, &a, false).unwrap();
    if restart {
        drop(b);
        b = reopen(&backup.with_extension("joining")).0;
    }
    let lease = net.relay.lock().lease([10; 16]);
    let PublicationStep::NeedsApproval(p) = step(&b, &lease) else {
        panic!("{edit}")
    };
    let mut answers: Choices =
        serde_json::from_value(p.review().unwrap()["choices"].clone()).unwrap();
    for q in &p.conflicts {
        assert_ne!(q.field, "state", "{edit}");
        assert_ne!(q.field, "kind.url", "{edit}");
        answers.values.push(Resolution {
            key: q.key.clone(),
            field: q.field.clone(),
            choice: Choice::Remote,
        });
    }
    let p = b
        .sync_initial_preview(&net.joined, &st(&b), &backup, &answers)
        .unwrap();
    assert!(p.ready(), "{edit}");
    b.sync_reapprove_initial(
        net.joined.clone(),
        st(&b),
        lease.clone(),
        p.approved_content,
        answers,
        NOW,
    )
    .unwrap();
    loop {
        match step(&b, &lease) {
            PublicationStep::Append(x) => append(&net.relay, &net.joined, keys, &x),
            PublicationStep::Installed(_) => break,
            _ => panic!("{edit}"),
        }
    }
    for w in [
        drain(&net, &b, true).unwrap(),
        drain(&net, &a, false).unwrap(),
    ] {
        match edit {
            "browse" | "set page" => assert!(
                matches!(&w.items[&copy].kind, ItemKind::Tab {url, saved_title} if url == changed && (edit != "browse" || saved_title.as_deref() == Some("New page")))
            ),
            "rename" => assert_eq!(w.items[&copy].title.as_deref(), Some("Edited")),
            "archive" | "delete space" => {
                assert!(w.archive().iter().any(|i| i.id == copy), "{edit}")
            }
            "delete" => {
                assert!(!w.items.contains_key(&copy));
                assert_eq!(
                    w.items
                        .values()
                        .filter(|i| matches!(&i.kind, ItemKind::Tab {url,..} if url == local))
                        .count(),
                    1
                );
            }
            _ => unreachable!(),
        }
    }
}
