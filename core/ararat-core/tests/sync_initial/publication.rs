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
    rosters: Vec<Vec<u8>>,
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

fn fresh_network() -> Net {
    let genesis = Genesis::generate(ORIGIN.into(), GENERATION).unwrap();
    let epoch = Arc::new(genesis.epoch().unwrap());
    let relay = LocalRelay(Mutex::new(Relay {
        epoch: epoch.clone(),
        checkpoint: Snapshot {
            manifest: genesis.snapshot.manifest.clone(),
            chunks: genesis.snapshot.chunks.clone(),
        },
        state: LogState::default(),
        logs: Vec::new(),
    }));
    let rosters = vec![genesis.roster.clone()];
    admit_peer(relay, epoch, genesis, rosters)
}

fn admit_peer(relay: LocalRelay, epoch: Arc<Epoch>, genesis: Genesis, mut rosters: Vec<Vec<u8>>) -> Net {
    let peer = DeviceKeys::generate().unwrap();
    let target = AdmissionTarget::current(&epoch);
    let proposal = Proposal::add(
        &epoch,
        &genesis.secrets,
        peer.admit(&target, None).unwrap(),
        None,
    )
    .unwrap();
    rosters.push(proposal.roster);
    let joined = Arc::new(
        Epoch::verify_roster(
            &rosters,
            target.group,
            GENERATION,
            target.genesis,
            &genesis.secrets.content,
        )
        .unwrap(),
    );
    Net {
        relay,
        epoch,
        joined,
        genesis,
        peer,
        rosters,
    }
}

fn network(a: &Store) -> Net {
    let net = fresh_network();
    let backup = temporary("backup-a");
    a.sync_backup(backup.clone()).unwrap();
    publish(&net, a, backup, false, Choices::default(), 7).unwrap();
    net.relay.lock().epoch = net.joined.clone();
    net
}

fn arc_into(db: &Store, w: &mut Workspace) {
    import_sidebar(db, w, true);
}

fn import_sidebar(db: &Store, w: &mut Workspace, split: bool) {
    let (mut inc, _) = arc_sidebar(
        include_str!("../fixtures/arc-sidebar-synthetic.json"),
        None,
        None,
        None,
        None,
        None,
    )
    .unwrap();
    if !split {
        inc.items.remove("split-1");
        for id in ["tab-a", "tab-b"] {
            inc.items.get_mut(id).unwrap().membership.parent = Some("pin-work".into());
        }
    }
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
    setup_b: impl FnOnce(&Store, &mut Workspace),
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
    let (net, a, wa, b, wb, backup) = two(arc_into, |d, w| {
        arc_into(d, w);
        d.write_confirmed(w.archive_item("tab-spec").unwrap())
            .unwrap();
        let o = w.rename_space("space-work", "Studio").unwrap();
        d.write_confirmed(o).unwrap();
        d.write_confirmed(w.select_item("w", "tab-a").unwrap()).unwrap();
        d.write_confirmed(w.create_tab("w", "https://first.test/").unwrap()).unwrap();
    });
    let mut wb = wb;
    let id = wb.selected("w").unwrap().to_owned();
    page_update(&b, &mut wb, &id, "https://next.test/", "At approval");
    let installed = approve_again(&net, &a, wa, b, &wb, backup, partial);
    assert_eq!(installed.items[&id].kind, wb.items[&id].kind);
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

fn approve_again(
    net: &Net,
    a: &Store,
    mut wa: Workspace,
    b: Store,
    wb: &Workspace,
    backup: std::path::PathBuf,
    partial: bool,
) -> Workspace {
    let mut choices = Choices {
        profiles: pairs(wb, &wa),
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
    drain(net, a, false).unwrap();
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
    if partial {
        assert_eq!(n.conflicts.len(), 1);
        assert_eq!(n.conflicts[0].key, Key::v1("space", "space-home"));
        assert_eq!(n.conflicts[0].field, "title");
    }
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
    loop {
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
    append(
        &net.relay,
        &net.joined,
        keys,
        &take_append(step(&b, &lease)),
    );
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
            PublicationStep::Installed(w) => {
                assert!(w.history_purges.is_empty(), "{edit}");
                break;
            }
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

#[test]
fn first_sync_after_both_macs_delete_the_same_space() {
    use ararat_core::model::ItemKind;
    for (split, nested, changed) in [
        (false, false, "tab-a"),
        (false, false, "tab-spec"),
        (true, false, "tab-spec"),
        (true, false, "tab-a"),
        (true, true, "tab-a"),
    ] {
        for other in [false, true] {
            let setup = |db: &Store, w: &mut Workspace| {
                import_sidebar(db, w, split);
                if nested {
                    db.write_confirmed(w.move_item("split-1", "folder-docs", 0, false).unwrap())
                        .unwrap();
                }
                if other {
                    let ops = w
                        .create_space_in_profile_ops("Other", "other", "Default")
                        .unwrap();
                    for op in &ops {
                        w.apply(op);
                    }
                    db.write_confirmed(ops).unwrap();
                }
            };
            for choice in [Choice::Local, Choice::Remote, Choice::KeepBoth] {
                let (net, a, mut wa, b, wb, backup) = two(setup, |db, w| {
                    setup(db, w);
                    db.write_confirmed(w.set_tab_url(changed, "https://local.test/").unwrap())
                        .unwrap();
                    db.write_confirmed(w.delete_space("space-work").unwrap())
                        .unwrap();
                });
                a.write_confirmed(wa.delete_space("space-work").unwrap())
                    .unwrap();
                let wa = drain(&net, &a, false).unwrap();
                assert_ne!(pid(&wa, "Default"), pid(&wb, "Default"));
                let mut choices = Choices {
                    profiles: pairs(&wb, &wa),
                    ..Default::default()
                };
                let staged = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
                let preview = b
                    .sync_initial_preview(&net.joined, &staged, &backup, &choices)
                    .unwrap();
                let key = Key::v1("item", changed);
                let asked: Vec<_> = preview
                    .conflicts
                    .iter()
                    .map(|c| (&c.key, c.field.as_str()))
                    .collect();
                assert_eq!(asked, [(&key, "kind.url")], "{split} {other} {choice:?}");
                choices.values.push(Resolution {
                    key,
                    field: "kind.url".into(),
                    choice,
                });
                publish(&net, &b, backup, true, choices, 9)
                    .unwrap_or_else(|e| panic!("{split} {changed} {other} {choice:?} {e}"));
                let archive = |w: &Workspace| {
                    w.archive()
                        .into_iter()
                        .map(|i| (i.id.clone(), i.lifecycle_changed_at))
                        .collect::<Vec<_>>()
                };
                let left = drain(&net, &a, false).unwrap();
                let right = drain(&net, &b, true).unwrap();
                assert_eq!(archive(&left), archive(&right));
                let urls = |w: &Workspace| {
                    let mut urls: Vec<_> = w
                        .items
                        .values()
                        .filter_map(|i| match &i.kind {
                            ItemKind::Tab { url, .. } if w.is_archived(&i.id) => Some(url.clone()),
                            _ => None,
                        })
                        .collect();
                    urls.sort();
                    urls
                };
                let mut expected = urls(if choice == Choice::Local { &wb } else { &wa });
                if choice == Choice::KeepBoth {
                    expected.push("https://local.test/".into());
                    expected.sort();
                }
                assert_eq!(urls(&left), expected);
                assert_eq!(urls(&right), expected);
            }
        }
    }
}

#[test]
fn local_split_survives_first_sync_after_both_macs_delete_its_space() {
    use ararat_core::model::{ItemKind, SplitSide};
    for again in [false, true] {
        for parent in ["pin-work", "folder-docs", "outer"] {
            let setup = |db: &Store, w: &mut Workspace| {
                import_sidebar(db, w, false);
                let ops = w
                    .create_space_in_profile_ops("Other", "other", "Default")
                    .unwrap();
                for op in &ops {
                    w.apply(op);
                }
                db.write_confirmed(ops).unwrap();
            };
            let (net, a, mut wa, b, wb, backup) = two(setup, |db, w| {
                setup(db, w);
                let (ops, change) = w.make_split("tab-a", "tab-b", SplitSide::Right).unwrap();
                db.write_confirmed(ops).unwrap();
                let split = change.split;
                if parent == "outer" {
                    let mut outer = w.items[&split].clone();
                    outer.id = parent.into();
                    if let ItemKind::Split { width_factors, .. } = &mut outer.kind {
                        width_factors.clear();
                    }
                    let mut ops = vec![Op::Put(Record::Item(outer))];
                    for id in [&*split, "tab-spec"] {
                        let mut item = w.items[id].clone();
                        item.membership.parent = Some(parent.into());
                        ops.push(Op::Put(Record::Item(item)));
                    }
                    for op in &ops {
                        w.apply(op);
                    }
                    db.write_confirmed(ops).unwrap();
                } else if parent == "folder-docs" {
                    db.write_confirmed(w.move_item(&split, parent, 0, false).unwrap())
                        .unwrap();
                }
                db.write_confirmed(w.delete_space("space-work").unwrap())
                    .unwrap();
            });
            let split = wb.items["tab-a"].membership.parent.clone().unwrap();
            a.write_confirmed(wa.delete_space("space-work").unwrap())
                .unwrap();
            let wa = drain(&net, &a, false).unwrap();
            let right = if again {
                approve_again(&net, &a, wa, b, &wb, backup, true)
            } else {
                let choices = Choices {
                    profiles: pairs(&wb, &wa),
                    ..Default::default()
                };
                publish(&net, &b, backup, true, choices, 9).unwrap()
            };
            let left = drain(&net, &a, false).unwrap();
            let archive =
                |w: &Workspace| w.archive().iter().map(|i| i.id.clone()).collect::<Vec<_>>();
            assert_eq!(archive(&left), archive(&right));
            for mut w in [left, right] {
                assert_eq!(
                    w.items
                        .values()
                        .filter(|i| matches!(i.kind, ItemKind::Split { .. }))
                        .count(),
                    if parent == "outer" { 2 } else { 1 }
                );
                w.restore_item("owner", if parent == "outer" { parent } else { &split })
                    .unwrap();
                assert!(!w.is_archived(&split));
                let urls: Vec<_> = w
                    .children(&split)
                    .into_iter()
                    .map(|i| match &i.kind {
                        ItemKind::Tab { url, .. } => url.as_str(),
                        _ => panic!("expected a tab"),
                    })
                    .collect();
                assert_eq!(
                    urls,
                    ["https://b.example.com", "https://a.example.com"],
                    "{parent}"
                );
            }
        }
    }
}

#[test]
fn archived_rows_moved_on_one_mac_stay_single_after_both_delete_the_space() {
    use ararat_core::model::{ItemKind, SplitSide};
    for (row, here, again) in [
        ("split", false, false),
        ("split", true, false),
        ("split", false, true),
        ("split", true, true),
        ("tab-spec", false, false),
        ("tab-spec", true, false),
        ("tab-spec", false, true),
        ("tab-spec", true, true),
    ] {
        let setup = |db: &Store, w: &mut Workspace| {
            import_sidebar(db, w, false);
            let ops = w
                .create_space_in_profile_ops("Other", "other", "Default")
                .unwrap();
            for op in &ops {
                w.apply(op);
            }
            db.write_confirmed(ops).unwrap();
            db.write_confirmed(w.move_item("tab-spec", "folder-docs", 0, false).unwrap())
                .unwrap();
            let mut made = w.clone();
            let (_, change) = made.make_split("tab-a", "tab-b", SplitSide::Right).unwrap();
            let mut split = made.items[&change.split].clone();
            split.id = "split".into();
            split.membership.parent = Some("folder-docs".into());
            if let ItemKind::Split { width_factors, .. } = &mut split.kind {
                width_factors.clear();
            }
            let mut ops = vec![Op::Put(Record::Item(split))];
            for id in ["tab-a", "tab-b"] {
                let mut item = w.items[id].clone();
                item.membership.parent = Some("split".into());
                ops.push(Op::Put(Record::Item(item)));
            }
            for op in &ops {
                w.apply(op);
            }
            db.write_confirmed(ops).unwrap();
        };
        let remove = |db: &Store, w: &mut Workspace, moved: bool| {
            if moved {
                let order = w.items[row].membership.order.clone();
                db.write_confirmed(w.move_item(row, "pin-work", 0, false).unwrap())
                    .unwrap();
                let at = if row == "split" { 0 } else { w.children("folder-docs").len() };
                db.write_confirmed(w.move_item(row, "folder-docs", at, false).unwrap())
                    .unwrap();
                assert_ne!(w.items[row].membership.order, order);
            }
            db.write_confirmed(w.delete_space("space-work").unwrap())
                .unwrap();
        };
        let (net, a, mut wa, b, wb, backup) = two(setup, |db, w| {
            setup(db, w);
            remove(db, w, here);
        });
        remove(&a, &mut wa, !here);
        let wa = drain(&net, &a, false).unwrap();
        let right = if again {
            approve_again(&net, &a, wa.clone(), b, &wb, backup, true)
        } else {
            let choices = Choices {
                profiles: pairs(&wb, &wa),
                ..Default::default()
            };
            publish(&net, &b, backup, true, choices, 9).unwrap()
        };
        let left = drain(&net, &a, false).unwrap();
        for w in [&left, &right] {
            let splits = w
                .items
                .values()
                .filter(|i| matches!(i.kind, ItemKind::Split { .. }))
                .count();
            assert_eq!(splits, 1, "{row} {here} {again}");
            for page in ["https://a.example.com", "https://b.example.com", "https://docs.example.com/spec"] {
                let copies = w
                    .items
                    .values()
                    .filter(|i| matches!(&i.kind, ItemKind::Tab { url, .. } if url == page))
                    .count();
                assert_eq!(copies, 1, "{row} {here} {again} {page}");
            }
            assert_eq!(w.items[row].membership.parent, wa.items[row].membership.parent);
            assert_eq!(w.items[row].membership.order, wa.items[row].membership.order);
        }
    }
}

#[test]
fn approval_keeps_open_pages_for_close_commands() {
    use ararat_core::{live::Live, model::Lifecycle, sync::records::project};

    let mut live = Live::new();
    let mut today = String::new();
    let (net, a, wa, b, wb, backup) = two(arc_into, |db, w| {
        arc_into(db, w);
        db.write_confirmed(w.select_item("w", "tab-spec").unwrap())
            .unwrap();
        db.write_confirmed(w.create_tab("w", "https://example.test/today").unwrap())
            .unwrap();
        today = w.selected("w").unwrap().into();
        for (window, id) in [
            ("pin", "tab-spec"),
            ("favorite", "tab-mail"),
            ("split", "tab-b"),
            ("split", "tab-a"),
            ("w", today.as_str()),
        ] {
            db.write_confirmed(w.select_item(window, id).unwrap())
                .unwrap();
            let (ops, command) = live.open(w, id, "https://example.test").unwrap();
            db.write_confirmed(ops).unwrap();
            live.open_sent(w, &command, window);
        }
    });
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let mut w = publish(&net, &b, backup, true, choices, 9).unwrap();
    let items = |workspace: &Workspace| {
        let mut projection = project(workspace).unwrap();
        projection.retain(|key, _| key.kind == "item");
        projection
    };
    let before = items(&w);
    let mut published = net.relay.lock().state.frontiers();
    for id in ["tab-spec", "tab-mail", "split-1", "tab-a", "tab-b", &today] {
        assert_ne!(wb.items[id].profile_id, w.items[id].profile_id);
        assert_eq!(w.items[id].lifecycle, Lifecycle::Open, "{id}");
    }
    for (window, id) in [("pin", "tab-spec"), ("favorite", "tab-mail")] {
        assert_eq!(w.selected(window), Some(id));
        let (ops, command) = live.close(&mut w, id).unwrap();
        assert_eq!(command.item, id);
        b.write_confirmed(ops).unwrap();
        assert_eq!(w.items[id].lifecycle, Lifecycle::Unloaded);
    }
    assert_eq!(w.selected("pin"), Some("tab-a"));
    assert_eq!(w.selected("split"), Some("tab-a"));
    let (ops, commands) = live.close_split(&mut w, "split-1").unwrap();
    assert_eq!(commands.len(), 2);
    b.write_confirmed(ops).unwrap();
    for id in ["split-1", "tab-a", "tab-b"] {
        assert_eq!(w.items[id].lifecycle, Lifecycle::Unloaded);
    }
    assert_eq!(items(&w), before);

    assert_eq!(w.selected("w"), Some(today.as_str()));
    let (ops, command) = live.archive(&mut w, &today).unwrap();
    assert_eq!(command.item, today);
    b.write_confirmed(ops).unwrap();
    assert_eq!(w.items[&today].lifecycle, Lifecycle::Archived);
    let mut expected = before;
    let after = items(&w);
    let key = Key::v1("item", &today);
    expected.insert(key.clone(), after[&key].clone());
    assert_eq!(after, expected);
    drain(&net, &b, true).unwrap();
    let mut synced = net.relay.lock().state.frontiers();
    let place = Key::v1("item_place", &today);
    assert_ne!(synced.remove(&place), published.remove(&place));
    let successor = Key::v1("last_selected", "tab-a");
    synced.remove(&successor);
    published.remove(&successor);
    assert_eq!(synced, published);
    assert_eq!(items(&drain(&net, &a, false).unwrap()), expected);
}

#[test]
fn receiving_a_url_and_split_width_keeps_the_pages_open() {
    use ararat_core::model::Lifecycle;

    let (net, a, mut wa, b, wb, backup) = two(arc_into, |db, w| {
        arc_into(db, w);
        for id in ["tab-spec", "tab-a", "tab-mail"] {
            db.write_confirmed(w.select_item("w", id).unwrap()).unwrap();
        }
    });
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let installed = publish(&net, &b, backup, true, choices, 9).unwrap();
    let mut moved = wa.items["tab-mail"].clone();
    moved.profile_id = wa.logical_profile_id("Profile 1");
    moved.membership.parent = Some("pin-home".into());
    a.write_confirmed(vec![Op::Put(Record::Item(moved))])
        .unwrap();
    a.write_confirmed(
        wa.set_tab_url("tab-spec", "https://example.test/new")
            .unwrap(),
    )
    .unwrap();
    a.write_confirmed(
        wa.set_split_factors(
            "split-1",
            vec![("tab-a".into(), 0.6), ("tab-b".into(), 0.4)],
        )
        .unwrap(),
    )
    .unwrap();
    drain(&net, &a, false).unwrap();
    let received = drain(&net, &b, true).unwrap();
    assert_eq!(installed.items["tab-mail"].lifecycle, Lifecycle::Open);
    assert_ne!(
        installed.items["tab-mail"].profile_id,
        received.items["tab-mail"].profile_id
    );
    assert_eq!(received.items["tab-mail"].lifecycle, Lifecycle::Unloaded);
    for id in ["tab-spec", "split-1"] {
        assert_ne!(installed.items[id].kind, received.items[id].kind);
        assert_eq!(installed.items[id].lifecycle, Lifecycle::Open);
        assert_eq!(received.items[id].lifecycle, Lifecycle::Open, "{id}");
    }
}

fn page_update(db: &Store, w: &mut Workspace, id: &str, url: &str, title: &str) {
    let mut item = w.items[id].clone();
    item.kind = ararat_core::model::ItemKind::Tab {
        url: url.into(),
        saved_title: Some(title.into()),
    };
    let op = Op::Put(Record::Item(item));
    w.apply(&op);
    db.write_confirmed(vec![op]).unwrap();
}

#[test]
fn approval_publishes_the_current_page_and_title() {
    for joining in [false, true] {
        let (a, mut owner) = open("owner");
        arc_into(&a, &mut owner);
        let net = if joining { network(&a) } else { fresh_network() };
        let (db, mut w) = open("review");
        arc_into(&db, &mut w);
        db.write_confirmed(w.select_item("w", "tab-spec").unwrap()).unwrap();
        db.write_confirmed(w.create_tab("w", "https://first.test/").unwrap()).unwrap();
        let id = w.selected("w").unwrap().to_owned();
        let backup = temporary("review");
        db.sync_backup(backup.clone()).unwrap();
        let choices = Choices {
            profiles: if joining { pairs(&w, &owner) } else { BTreeMap::new() },
            ..Default::default()
        };
        let epoch = if joining { &net.joined } else { &net.epoch };
        let keys = if joining { &net.peer } else { &net.genesis.keys };
        let staged = stage(&net.relay, &db, epoch, &net.genesis.secrets, keys);
        let preview = db.sync_initial_preview(epoch, &staged, &backup, &choices).unwrap();
        assert!(preview.ready(), "{:?}", preview.conflicts);
        page_update(&db, &mut w, &id, "https://first.test/", "Tick");
        assert!(db.sync_initial_backup_matches(backup.clone()).unwrap());
        page_update(&db, &mut w, &id, "https://next.test/", "Tock");
        let installed = publish(&net, &db, backup, joining, choices, 9).unwrap();
        let expected = &w.items[&id].kind;
        assert_eq!(&installed.items[&id].kind, expected);
        let body = net.relay.lock().state.winners()[&Key::v1("item", &id)].operation.body.clone().unwrap();
        let row: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(row["kind"]["url"], "https://next.test/");
        assert_eq!(row["kind"]["saved_title"], "Tock");
    }
}

#[test]
fn approval_rejects_owner_edits() {
    for joining in [false, true] {
        let (a, mut owner) = open("owner");
        arc_into(&a, &mut owner);
        let net = if joining { network(&a) } else { fresh_network() };
        for edit in ["open", "delete", "move", "rename", "profile", "pin URL"] {
            let (db, mut w) = open("review");
            arc_into(&db, &mut w);
            db.write_confirmed(w.select_item("w", "tab-spec").unwrap()).unwrap();
            let backup = temporary("review");
            db.sync_backup(backup.clone()).unwrap();
            let choices = Choices {
                profiles: if joining { pairs(&w, &owner) } else { BTreeMap::new() },
                ..Default::default()
            };
            let ops = match edit {
                "open" => w.create_tab("w", "https://new.test/").unwrap(),
                "delete" => {
                    let mut ops = w.archive_item("tab-spec").unwrap();
                    ops.extend(w.delete_archive_item("tab-spec").unwrap());
                    ops
                }
                "move" => w.move_item("tab-spec", "pin-work", 0, false).unwrap(),
                "rename" => w.rename_tab("tab-spec", "Mine").unwrap(),
                "profile" => vec![w.rename_profile("Default".into(), "Mine").unwrap()],
                _ => w.set_tab_url("tab-spec", "https://changed.test/").unwrap(),
            };
            db.write_confirmed(ops).unwrap();
            let error = publish(&net, &db, backup, joining, choices, 9).unwrap_err();
            assert!(error.contains("new preview approval"), "{edit}: {error}");
        }
    }
}

#[test]
fn approval_binds_the_answer_to_the_today_address_only() {
    fn setup(db: &Store, w: &mut Workspace) {
        arc_into(db, w);
        db.write_confirmed(w.move_item("tab-spec", "today-work", 0, false).unwrap()).unwrap();
    }
    let (net, _, wa, b, mut wb, backup) = two(setup, |db, w| {
        setup(db, w);
        db.write_confirmed(w.set_tab_url("tab-spec", "https://local.test/").unwrap()).unwrap();
    });
    let st = || stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let p = b.sync_initial_preview(&net.joined, &st(), &backup, &Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    }).unwrap();
    let mut choices: Choices = serde_json::from_value(p.review().unwrap()["choices"].clone()).unwrap();
    assert!(p.conflicts.iter().any(|q| q.field == "kind.url"));
    for q in p.conflicts {
        choices.values.push(Resolution { key: q.key, field: q.field, choice: Choice::Local });
    }
    let p = b.sync_initial_preview(&net.joined, &st(), &backup, &choices).unwrap();
    assert!(p.ready());
    let begin = || {
        let lease = net.relay.lock().lease([9; 16]);
        b.sync_begin_initial(net.joined.clone(), st(), Publication {
            role: InitialRole::Joiner,
            lease,
            approval: p.approved_content,
            choices: choices.clone(),
            backup: backup.clone(),
            device: net.peer.candidate().unwrap().id,
        }, NOW)
    };
    page_update(&b, &mut wb, "tab-spec", "https://local.test/", "Tick");
    begin().unwrap();
    b.sync_cancel_initial().unwrap();
    page_update(&b, &mut wb, "tab-spec", "https://other.test/", "Tick");
    assert!(begin().unwrap_err().0.contains("new preview approval"));
}

#[test]
fn title_updates_during_publication_survive_restart() {
    let (net, a, mut wa, b, mut wb, backup) = two(arc_into, |db, w| {
        arc_into(db, w);
        db.write_confirmed(w.select_item("w", "tab-spec").unwrap()).unwrap();
        db.write_confirmed(w.create_tab("w", "https://timer.test/").unwrap()).unwrap();
    });
    let id = wb.selected("w").unwrap().to_owned();
    let keys = &net.peer;
    let st = |db: &Store| stage(&net.relay, db, &net.joined, &net.genesis.secrets, keys);
    let choices = Choices { profiles: pairs(&wb, &wa), ..Default::default() };
    let p = b.sync_initial_preview(&net.joined, &st(&b), &backup, &choices).unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    b.sync_begin_initial(net.joined.clone(), st(&b), Publication {
        role: InitialRole::Joiner,
        lease: lease.clone(),
        approval: p.approved_content,
        choices,
        backup: backup.clone(),
        device: keys.candidate().unwrap().id,
    }, NOW).unwrap();
    page_update(&b, &mut wb, &id, "https://timer.test/", "Tick");
    page_update(&a, &mut wa, "tab-spec", "https://docs.example.com/spec", "Remote tick");
    drain(&net, &a, false).unwrap();
    drop(b);
    let (b, mut wb) = reopen(&backup.with_extension("joining"));
    page_update(&b, &mut wb, &id, "https://timer.test/", "Tock");
    for n in 0..300 {
        page_update(&b, &mut wb, &id, "https://timer.test/", &format!("Tick {n}"));
    }
    b.write_confirmed(wb.rename_tab(&id, "Timer").unwrap()).unwrap();
    page_update(&b, &mut wb, &id, "https://timer.test/", "Latest");
    let lease = net.relay.lock().lease([10; 16]);
    loop {
        match b.sync_initial_step(net.joined.clone(), st(&b), lease.clone(), keys.signing.clone(), NOW).unwrap() {
            PublicationStep::Append(batch) => append(&net.relay, &net.joined, keys, &batch),
            PublicationStep::Installed(w) => {
                assert_eq!(w.items[&id].kind, wb.items[&id].kind);
                break;
            }
            _ => panic!("a title update interrupted publication"),
        }
    }
    assert_eq!(b.sync_pending().unwrap().queued, 3);
    drain(&net, &b, true).unwrap();
    let other = drain(&net, &a, false).unwrap();
    assert_eq!(other.items[&id].title.as_deref(), Some("Timer"));
    assert_eq!(other.items[&id].kind, wb.items[&id].kind);
}

#[test]
fn local_writes_during_publication_stay_local_and_survive_install() {
    let (net, _a, wa, b, mut wb, backup) = two(
        |d, w| {
            d.write_confirmed(w.create_space("owner", "Home", "home").unwrap())
                .unwrap();
            d.write_confirmed(w.create_tab("owner", "https://home.test/").unwrap())
                .unwrap();
        },
        |d, w| {
            d.write_confirmed(w.create_space("owner", "Space", "mine").unwrap()).unwrap();
            use ararat_core::routing::{Rule, MatchStyle, UrlCondition};
            d.write_confirmed(w.add_rule(Rule {
                id: "probe".into(),
                conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "before.test".into() }],
                destination: Destination::Space(SpaceTarget::MostRecent),
                profile: Profile::Default,
            }).unwrap()).unwrap();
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
    let path = backup.with_extension("joining");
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
    let connection = rusqlite::Connection::open(path).unwrap();
    let count = || connection.query_row("SELECT count(*) FROM sync_initial_edit", [], |row| row.get::<_, i64>(0)).unwrap();
    let purge = |id: &str| Op::Put(Record::HistoryPurge {
        id: id.into(), profile: Profile::Default, item: "gone".into(), changed_at: 3,
    });
    b.write_confirmed(vec![purge("keep"), purge("done")]).unwrap();
    b.write_confirmed(vec![Op::Delete(ararat_core::model::Kind::HistoryPurge, "done".into())]).unwrap();
    assert_eq!(count(), 0);
    let mut mixed = wb.rename_space("mine", "Renamed").unwrap();
    let mut rule = wb.routing_rules["probe"].rule.clone();
    rule.conditions[0].text = "after.test".into();
    mixed.extend(wb.edit_rule(rule).unwrap());
    mixed.push(purge("mixed"));
    b.write_confirmed(mixed).unwrap();
    assert_eq!(count(), 1);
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
            PublicationStep::Installed(w) => {
                assert_eq!(w.routing_rules["probe"].rule.conditions[0].text, "after.test");
                assert_eq!(w.history_purges.len(), 2);
                assert!(w.history_purges.contains_key("keep"));
                assert!(w.history_purges.contains_key("mixed"));
                break;
            }
            _ => panic!(),
        }
    }
}

#[test]
fn initial_join_preserves_a_later_field() {
    let (net, _, wa, b, wb, backup) = two(
        |db, w| {
            let mut ops = w.create_space("w", "Home", "home").unwrap();
            ops.extend(w.create_tab("w", "https://later.test").unwrap());
            db.write_confirmed(ops).unwrap();
        },
        |_, _| {},
    );
    let id = wa
        .items
        .values()
        .find(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. }))
        .unwrap()
        .id
        .clone();
    let note = sync_support::note(&id);
    let sealed = sync_support::seal_fields(
        &net.relay.lock().state,
        &net.joined,
        &net.genesis.keys.signing,
        vec![note.clone()],
        NOW + 1,
    );
    append(&net.relay, &net.joined, &net.genesis.keys, &sealed);
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let installed = publish(&net, &b, backup, true, choices, 9).unwrap();
    assert!(installed.items.contains_key(&id));
    assert_eq!(b.sync_state().unwrap().winners()[&note.key].operation, note);
}

#[test]
fn oversized_profile_change_can_be_replaced_before_approval() {
    let (net, _, wa, b, _wb, backup) = two(
        |db, w| {
            let mut ops = w.create_space("w", "Home", "home").unwrap();
            ops.extend(w.create_tab("w", "https://example.test/ordinary-address-for-a-page-in-the-workspace").unwrap());
            let mut item = w.items[w.selected("w").unwrap()].clone();
            for i in 1..3000 {
                item.id = format!("{i:032x}");
                item.membership.order = format!("V{i:08}z");
                ops.push(Op::Put(Record::Item(item.clone())));
            }
            db.write_confirmed(ops).unwrap();
        },
        |db, w| db.write_confirmed(w.create_space("w", "Home", "home").unwrap()).unwrap(),
    );
    let staged = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let mut choices = Choices {
        directories: BTreeMap::from([(pid(&wa, "Default"), "Recovered Profile".into())]),
        ..Default::default()
    };
    let preview = |c: &Choices| b.sync_initial_preview(&net.joined, &staged, &backup, c).unwrap();
    let question = preview(&choices).conflicts.remove(0);
    assert_eq!(question.field, "profile");
    choices.values.push(Resolution { key: question.key, field: question.field, choice: Choice::Local });
    let blocked = preview(&choices);
    assert!(!blocked.ready());
    let review = blocked.review().unwrap();
    assert_eq!(review["oversized"].as_array().unwrap().len(), 1);
    assert_eq!(review["oversized"][0]["advice"], "This profile change is too large to send. Choose the shared profile to continue.");
    choices.values[0].choice = Choice::Remote;
    let shared = preview(&choices);
    assert!(shared.too_large.is_empty());
    for question in shared.conflicts {
        assert_ne!(question.key.kind, "space");
        choices.values.push(Resolution { key: question.key, field: question.field, choice: Choice::Remote });
    }
    assert!(preview(&choices).ready());
    let installed = publish(&net, &b, backup, true, choices, 9).unwrap();
    assert_eq!(installed.children("home:today").len(), 3000);
    assert_eq!(installed.spaces[0].profile.directory(), "Recovered Profile");
}

#[test]
fn recreation_during_publication_survives_restart() {
    let (net, a, wa, b, mut wb, backup) = two(arc_into, |db, w| {
        arc_into(db, w);
        db.write_confirmed(w.select_item("w", "tab-spec").unwrap()).unwrap();
        db.write_confirmed(w.create_tab("w", "https://timer.test/").unwrap()).unwrap();
    });
    let id = wb.selected("w").unwrap().to_owned();
    let keys = &net.peer;
    let st = |db: &Store| stage(&net.relay, db, &net.joined, &net.genesis.secrets, keys);
    let choices = Choices { profiles: pairs(&wb, &wa), ..Default::default() };
    let p = b.sync_initial_preview(&net.joined, &st(&b), &backup, &choices).unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    b.sync_begin_initial(net.joined.clone(), st(&b), Publication {
        role: InitialRole::Joiner,
        lease: lease.clone(),
        approval: p.approved_content,
        choices,
        backup: backup.clone(),
        device: keys.candidate().unwrap().id,
    }, NOW).unwrap();
    let tab = wb.items[&id].clone();
    b.write_confirmed(wb.archive_item(&id).unwrap()).unwrap();
    b.write_confirmed(wb.delete_archive_item(&id).unwrap()).unwrap();
    let op = Op::Put(Record::Item(tab));
    wb.apply(&op);
    b.write_confirmed(vec![op]).unwrap();
    b.write_confirmed(wb.rename_tab(&id, "Restored").unwrap()).unwrap();
    drop(b);
    let (b, _) = reopen(&backup.with_extension("joining"));
    let lease = net.relay.lock().lease([10; 16]);
    loop {
        match b.sync_initial_step(net.joined.clone(), st(&b), lease.clone(), keys.signing.clone(), NOW).unwrap() {
            PublicationStep::Append(batch) => append(&net.relay, &net.joined, keys, &batch),
            PublicationStep::Installed(w) => {
                assert_eq!(w.items[&id].title.as_deref(), Some("Restored"));
                break;
            }
            _ => panic!("a title update interrupted publication"),
        }
    }
    drain(&net, &b, true).unwrap();
    let other = drain(&net, &a, false).unwrap();
    assert_eq!(other.items[&id].title.as_deref(), Some("Restored"));
}

#[test]
fn publication_keeps_the_held_value_off_the_wire() {
    let (net, _, wa, b, wb, backup) = two(
        |db, w| db.write_confirmed(w.create_space("w", "Home", "home").unwrap()).unwrap(),
        |db, w| db.write_confirmed(w.set_key_binding("new_tab", None).unwrap()).unwrap(),
    );
    let held = format!("[{}]", include_str!("../fixtures/sync-v1/held.json")).into_bytes();
    rusqlite::Connection::open(backup.with_extension("joining")).unwrap()
        .execute("INSERT INTO sync_outbox(intent,status) VALUES (?1,'blocked')", [held]).unwrap();
    let key = Key { schema: 2, ..Key::v1("key_binding", "new_tab") };
    let op = Operation { key: key.clone(), verb: Verb::Put, body: Some(b"true".to_vec()) };
    let sealed = sync_support::seal_fields(&net.relay.lock().state, &net.joined,
        &net.genesis.keys.signing, vec![op.clone()], NOW + 1);
    append(&net.relay, &net.joined, &net.genesis.keys, &sealed);
    let choices = Choices { profiles: pairs(&wb, &wa), ..Default::default() };
    publish(&net, &b, backup, true, choices, 9).unwrap();
    let installed = drain(&net, &b, true).unwrap();
    assert_eq!(installed.key_binding_overrides["new_tab"], None);
    assert_eq!(b.sync_pending().unwrap().blocked, 1);
    let winners = b.sync_state().unwrap().winners();
    assert_eq!(winners[&key].operation, op);
    assert!(!winners.contains_key(&Key::v1("key_binding", "new_tab")));
}

fn drop_held_target(w: &mut Workspace, id: &str) -> Vec<Op> {
    match id {
        "space-work" => w.delete_space(id).unwrap(),
        "folder-docs" => w.delete_folder(id).unwrap(),
        _ => {
            let mut ops = w.archive_item(id).unwrap();
            ops.extend(w.delete_archive_item(id).unwrap());
            ops
        }
    }
}

fn local_hold(
    db: &Store,
    w: &mut Workspace,
    path: &std::path::Path,
    id: &str,
    operation: &str,
) -> Key {
    let key = Key::v1(if id == "space-work" { "space" } else { "item" }, id);
    let project = |w: &Workspace| ararat_core::sync::records::project(w).unwrap().remove(&key);
    let before = project(w).unwrap();
    let ops = match operation {
        "delete" => drop_held_target(w, id),
        "visit" => w.set_tab_url(id, "https://visited.test").unwrap(),
        _ => match id {
            "space-work" => w.rename_space(id, "Mine").unwrap(),
            "folder-docs" => w.rename_folder(id, "Mine").unwrap(),
            "split-1" => w
                .set_split_factors(id, vec![("tab-a".into(), 0.6), ("tab-b".into(), 0.4)])
                .unwrap(),
            _ => w.rename_tab(id, "Mine").unwrap(),
        },
    };
    db.write_confirmed(ops).unwrap();
    let after = project(w);
    assert_ne!(Some(&before), after.as_ref());
    let fields = match operation {
        "delete" => vec![],
        "visit" => vec!["kind"],
        _ if id == "split-1" => vec!["kind"],
        _ => vec!["title"],
    };
    let mut row = serde_json::json!({"key":key,"before":before,"after":after,"fields":fields,"generation":null,"stamp":null,"newer":true});
    if operation != "visit" {
        row["owner_millis"] = serde_json::json!([1, 2]);
    }
    rusqlite::Connection::open(path)
        .unwrap()
        .execute(
            "INSERT INTO sync_outbox(intent,status) VALUES (?1,'blocked')",
            [serde_json::to_vec(&[row]).unwrap()],
        )
        .unwrap();
    key
}

fn initial_home(d: &Store, w: &mut Workspace) {
    d.write_confirmed(
        w.register_profile_bindings(vec!["Profile 1".to_owned()], false)
            .unwrap(),
    )
    .unwrap();
    d.write_confirmed(w.create_space("owner", "Home", "home").unwrap())
        .unwrap();
}

fn joining_with_hold(id: &str, operation: &str, remote: &str) {
    let (net, a, mut wa, b, mut wb, backup) = two(
        |d, w| {
            if remote == "absent" {
                initial_home(d, w);
            } else {
                arc_into(d, w)
            }
        },
        arc_into,
    );
    let path = backup.with_extension("joining");
    let held_space = (remote == "deleted" && operation == "edit")
        .then(|| wb.spaces.iter().find(|s| s.id == id).cloned())
        .flatten();
    let key = local_hold(&b, &mut wb, &path, id, operation);
    if remote == "deleted" {
        a.write_confirmed(drop_held_target(&mut wa, id)).unwrap();
        wa = drain(&net, &a, false).unwrap();
        assert_eq!(
            a.sync_state().unwrap().winners()[&key].operation.verb,
            Verb::Delete
        );
    }
    let fresh = temporary("holding");
    b.sync_backup(fresh.clone()).unwrap();
    let mut choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let staged = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let preview = b
        .sync_initial_preview(&net.joined, &staged, &fresh, &choices)
        .unwrap();
    for c in preview.conflicts {
        choices.values.push(Resolution {
            key: c.key,
            field: c.field,
            choice: Choice::Remote,
        });
    }
    publish(&net, &b, fresh, true, choices, 9).unwrap();
    let here = drain(&net, &b, true).unwrap();
    let mut there = drain(&net, &a, false).unwrap();
    let left = a.sync_state().unwrap().winners();
    let right = b.sync_state().unwrap().winners();
    assert_eq!(left.len(), right.len());
    for (key, entry) in left {
        assert_eq!(entry.operation, right[&key].operation);
    }
    if remote == "present" && operation == "delete" {
        there.apply(&Op::Delete(
            if key.kind == "space" {
                ararat_core::model::Kind::Space
            } else {
                ararat_core::model::Kind::Item
            },
            id.into(),
        ));
        there.repair_tree();
    }
    let local = ararat_core::sync::records::project(&here).unwrap();
    let peer = ararat_core::sync::records::project(&there).unwrap();
    let retained = remote != "absent" && operation != "visit";
    if remote == "absent" {
        assert_eq!(local.contains_key(&key), operation != "delete");
    }
    if remote == "deleted" && operation == "edit" {
        assert_eq!(
            a.sync_state().unwrap().winners()[&key].operation.verb,
            Verb::Delete
        );
        assert!(!peer.contains_key(&key));
    }
    assert_eq!(b.sync_pending().unwrap().blocked, u64::from(retained));
    if retained {
        assert_eq!(local.contains_key(&key), operation != "delete");
    } else {
        assert_eq!(local.get(&key), peer.get(&key));
    }
    assert_eq!(
        a.sync_state().unwrap().heads(),
        b.sync_state().unwrap().heads()
    );
    if let Some(space) = held_space {
        assert_eq!(here.spaces.iter().find(|s| s.id == id).unwrap().title, "Mine");
        let archive = |w: &Workspace| w.archive().iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(archive(&here), archive(&there));
        let mut rows = local;
        assert!(rows.remove(&key).is_some());
        assert_eq!(rows, peer);
        let mut restored = here;
        b.write_confirmed(restored.rename_space(id, &space.title).unwrap()).unwrap();
        let joined = drain(&net, &b, true).unwrap();
        let owner = drain(&net, &a, false).unwrap();
        assert_eq!(b.sync_pending().unwrap().blocked, 0);
        assert_eq!(ararat_core::sync::records::project(&joined).unwrap(), peer);
        assert_eq!(ararat_core::sync::records::project(&owner).unwrap(), peer);
        return;
    }
    for (key, value) in &peer {
        if key.kind == "item" && (!retained || key.id != id) {
            assert_eq!(
                local.get(key),
                Some(value),
                "{} {operation} {remote} {id}",
                key.id
            );
        }
    }
}

#[test]
fn held_rows_can_join_without_a_shared_record() {
    for id in ["tab-spec", "folder-docs", "space-work", "split-1"] {
        for op in ["edit", "delete"] {
            joining_with_hold(id, op, "absent");
        }
    }
    joining_with_hold("tab-spec", "visit", "absent");
}
#[test]
fn held_rows_can_join_a_group_with_the_record() {
    for id in ["tab-spec", "folder-docs", "space-work", "split-1"] {
        for op in ["edit", "delete"] {
            joining_with_hold(id, op, "present");
        }
    }
}
#[test]
fn held_rows_can_join_a_group_with_a_tombstone() {
    for id in ["tab-spec", "folder-docs", "space-work", "split-1"] {
        for op in ["edit", "delete"] {
            joining_with_hold(id, op, "deleted");
        }
    }
}

#[test]
fn creator_releases_missing_rows_only_after_confirmation() {
    for id in ["tab-spec", "folder-docs", "space-work", "split-1"] {
        for op in ["edit", "delete"] {
            let path = temporary("held-creator");
            let (mut db, mut w) =
                Store::open_pinned(&path, Some(false), sync_support::pins(&path)).unwrap();
            arc_into(&db, &mut w);
            let key = local_hold(&db, &mut w, &path, id, op);
            let net = fresh_network();
            let keys = &net.genesis.keys;
            let st = |db: &Store| stage(&net.relay, db, &net.epoch, &net.genesis.secrets, keys);
            let lease = net.relay.lock().lease([7; 16]);
            let backup = temporary("new-backup");
            db.sync_backup(backup.clone()).unwrap();
            for cancel in [true, false] {
                let preview = db
                    .sync_initial_preview(&net.epoch, &st(&db), &backup, &Choices::default())
                    .unwrap();
                db.sync_begin_initial(
                    net.epoch.clone(),
                    st(&db),
                    Publication {
                        role: InitialRole::Creator,
                        lease: lease.clone(),
                        approval: preview.approved_content,
                        choices: Choices::default(),
                        backup: backup.clone(),
                        device: keys.candidate().unwrap().id,
                    },
                    NOW,
                )
                .unwrap();
                if cancel {
                    db.sync_cancel_initial().unwrap();
                }
                assert_eq!(db.sync_pending().unwrap().blocked, 1);
            }
            let mut logs = 0;
            loop {
                drop(db);
                db = reopen(&path).0;
                assert_eq!(db.sync_pending().unwrap().blocked, 1);
                let step = db
                    .sync_initial_step(
                        net.epoch.clone(),
                        st(&db),
                        lease.clone(),
                        keys.signing.clone(),
                        NOW,
                    )
                    .unwrap();
                match step {
                    PublicationStep::Append(blob) => {
                        append(&net.relay, &net.epoch, keys, &blob);
                        logs += 1;
                    }
                    PublicationStep::Installed(_) => break,
                    _ => panic!("unexpected publication state"),
                }
                assert!(logs < 10);
            }
            assert!(logs >= 2);
            net.relay.lock().epoch = net.joined.clone();
            let (peer, mut other) = open("peer-of-creator");
            peer.write_confirmed(
                other
                    .register_profile_bindings(w.profile_bindings.keys().cloned().collect(), false)
                    .unwrap(),
            )
            .unwrap();
            let backup = temporary("join-creator");
            peer.sync_backup(backup.clone()).unwrap();
            let choices = Choices {
                profiles: pairs(&other, &w),
                ..Default::default()
            };
            publish(&net, &peer, backup, true, choices, 10).unwrap();
            let here = drain(&net, &db, false).unwrap();
            let there = drain(&net, &peer, true).unwrap();
            assert_eq!(
                ararat_core::sync::records::project(&here).unwrap(),
                ararat_core::sync::records::project(&there).unwrap()
            );
            assert_eq!(db.sync_pending().unwrap().blocked, 0);
            assert_eq!(
                db.sync_state().unwrap().winners().contains_key(&key),
                op != "delete"
            );
        }
    }
}

fn edit_published(w: &mut Workspace, id: &str, title: &str) -> Vec<Op> {
    match id {
        "space-work" => w.rename_space(id, title).unwrap(),
        "folder-docs" => w.rename_folder(id, title).unwrap(),
        "split-1" => {
            let a = if title == "During" { 0.3 } else { 0.5 };
            w.set_split_factors(id, vec![("tab-a".into(), a), ("tab-b".into(), 1.0 - a)])
                .unwrap()
        }
        _ => w.rename_tab(id, title).unwrap(),
    }
}

fn renewed_hold(id: &str, during: bool, other: Option<u32>, approvals: u8) {
    let (net, a, mut wa, mut b, mut wb, original) = two(initial_home, arc_into);
    let path = original.with_extension("joining");
    let key = local_hold(&b, &mut wb, &path, id, "edit");
    let backup = temporary("approved-hold");
    b.sync_backup(backup.clone()).unwrap();
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let keys = &net.peer;
    let st = |db: &Store| stage(&net.relay, db, &net.joined, &net.genesis.secrets, keys);
    let mut lease = net.relay.lock().lease([9; 16]);
    let approval = b
        .sync_initial_preview(&net.joined, &st(&b), &backup, &choices)
        .unwrap()
        .approved_content;
    b.sync_begin_initial(
        net.joined.clone(),
        st(&b),
        Publication {
            role: InitialRole::Joiner,
            lease: lease.clone(),
            approval,
            choices,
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
    if let Some(schema) = other {
        arc_into(&a, &mut wa);
        wa = drain(&net, &a, false).unwrap();
        if schema == 2 {
            let op = Operation {
                key: Key {
                    schema: 2,
                    ..Key::v1("item_title", id)
                },
                verb: Verb::Put,
                body: Some(br#"{"title":"Newer"}"#.to_vec()),
            };
            let sealed = sync_support::seal_fields(
                &net.relay.lock().state,
                &net.joined,
                &net.genesis.keys.signing,
                vec![op],
                NOW + 11,
            );
            append(&net.relay, &net.joined, &net.genesis.keys, &sealed);
        }
    } else {
        let blob = take_append(step(&b, &lease));
        append(&net.relay, &net.joined, keys, &blob);
        if during {
            b.write_confirmed(edit_published(&mut wb, id, "During"))
                .unwrap();
        }
    }
    for round in 2..=approvals {
        if other.is_none() || round > 2 {
            a.write_confirmed(
                wa.create_space("owner", "Elsewhere", &format!("extra-{round}"))
                    .unwrap(),
            )
            .unwrap();
            wa = drain(&net, &a, false).unwrap();
        }
        drop(b);
        b = reopen(&path).0;
        let PublicationStep::NeedsApproval(n) = step(&b, &lease) else {
            panic!("approval {round}")
        };
        let mut choices: Choices =
            serde_json::from_value(n.review().unwrap()["choices"].clone()).unwrap();
        for c in n.conflicts {
            assert_ne!(c.field, "schema");
            choices.values.push(Resolution {
                key: c.key,
                field: c.field,
                choice: Choice::Local,
            });
        }
        let p = b
            .sync_initial_preview(&net.joined, &st(&b), &backup, &choices)
            .unwrap();
        assert!(p.ready(), "{:?}", p.conflicts);
        lease = net.relay.lock().lease([8 + round; 16]);
        b.sync_reapprove_initial(
            net.joined.clone(),
            st(&b),
            lease.clone(),
            p.approved_content,
            choices,
            NOW,
        )
        .unwrap();
        drop(b);
        b = reopen(&path).0;
        assert_eq!(b.sync_pending().unwrap().blocked, 1);
    }
    loop {
        match step(&b, &lease) {
            PublicationStep::Append(blob) => append(&net.relay, &net.joined, keys, &blob),
            PublicationStep::Installed(_) => break,
            _ => panic!("approval not installed"),
        }
    }
    let mut here = drain(&net, &b, true).unwrap();
    let held = other == Some(2);
    assert_eq!(
        b.sync_pending().unwrap().blocked,
        u64::from(held),
        "{id} {during}"
    );
    let original = ararat_core::sync::records::project(&here).unwrap()[&key].clone();
    let field = if id == "split-1" { "kind" } else { "title" };
    let value =
        |raw: &[u8]| serde_json::from_slice::<serde_json::Value>(raw).unwrap()[field].clone();
    assert_eq!(
        value(&original),
        value(&ararat_core::sync::records::project(&wb).unwrap()[&key])
    );
    if !held {
        let first = drain(&net, &a, false).unwrap();
        assert_eq!(
            original,
            ararat_core::sync::records::project(&first).unwrap()[&key]
        );
    }
    b.write_confirmed(edit_published(&mut here, id, "Later"))
        .unwrap();
    let here = drain(&net, &b, true).unwrap();
    let now = ararat_core::sync::records::project(&here).unwrap();
    assert_ne!(now[&key], original);
    if held {
        let remote = net.relay.lock().state.winners();
        let title = Key {
            schema: 2,
            ..Key::v1("item_title", id)
        };
        assert_eq!(
            remote[&title].operation.body.as_deref(),
            Some(br#"{"title":"Newer"}"#.as_slice())
        );
        assert_ne!(remote[&key].operation.body.as_ref(), Some(&now[&key]));
    } else {
        let there = drain(&net, &a, false).unwrap();
        assert_eq!(
            now[&key],
            ararat_core::sync::records::project(&there).unwrap()[&key]
        );
    }
    assert_eq!(b.sync_pending().unwrap().blocked, u64::from(held));
}

#[test]
fn a_second_approval_releases_our_own_publication() {
    for id in ["tab-spec", "folder-docs", "space-work", "split-1"] {
        for during in [false, true] {
            renewed_hold(id, during, None, 2);
        }
    }
}

#[test]
fn a_third_approval_does_not_restore_the_hold() {
    renewed_hold("tab-spec", true, None, 3);
}
#[test]
fn the_other_import_of_the_same_tab_is_compared_normally() {
    renewed_hold("tab-spec", false, Some(1), 2);
}
#[test]
fn a_newer_field_in_the_other_import_still_holds_the_tab() {
    renewed_hold("tab-spec", false, Some(2), 2);
}

#[test]
fn fresh_imports_share_one_archive_after_deleting_work() {
    for nested in [false, true] {
        for again in [false, true] {
            let setup = |first| {
                move |db: &Store, w: &mut Workspace| {
                    db.write_confirmed(w.create_space("owner", "Space", first).unwrap())
                        .unwrap();
                    arc_into(db, w);
                    if nested {
                        db.write_confirmed(
                            w.move_item("split-1", "folder-docs", 0, false).unwrap(),
                        )
                        .unwrap();
                    }
                    db.write_confirmed(w.delete_space("space-work").unwrap()).unwrap();
                    let item = w.items.get_mut("folder-docs").unwrap();
                    item.lifecycle_changed_at = if first == "first-b" { NOW } else { NOW - 1000 };
                    db.write_confirmed(vec![Op::Put(Record::Item(item.clone()))]).unwrap();
                }
            };
            let (net, a, wa, b, wb, backup) = two(setup("first-a"), setup("first-b"));
            let right = if again {
                approve_again(&net, &a, wa.clone(), b, &wb, backup, true)
            } else {
                let choices = Choices {
                    profiles: pairs(&wb, &wa),
                    ..Default::default()
                };
                publish(&net, &b, backup, true, choices, 9).unwrap()
            };
            let left = drain(&net, &a, false).unwrap();
            let archived = |w: &Workspace| {
                w.items
                    .iter()
                    .filter(|(id, _)| w.is_archived(id))
                    .map(|(id, item)| (id.clone(), item.membership.parent.clone()))
                    .collect::<BTreeMap<_, _>>()
            };
            let net = admit_peer(net.relay, net.joined, net.genesis, net.rosters);
            net.relay.lock().epoch = net.joined.clone();
            let (c, mut wc) = open("third-mac");
            setup("first-c")(&c, &mut wc);
            let backup = temporary("third-backup");
            c.sync_backup(backup.clone()).unwrap();
            let choices = Choices {
                profiles: pairs(&wc, &left),
                ..Default::default()
            };
            let third = publish(&net, &c, backup, true, choices, 11).unwrap();
            let after = drain(&net, &a, false).unwrap();
            for w in [&left, &right, &third, &after] {
                for id in ["folder-docs", "tab-spec", "split-1", "tab-a", "tab-b"] {
                    assert!(w.is_archived(id));
                }
                assert_eq!(w.items["folder-docs"].lifecycle_changed_at, NOW);
                assert_eq!(archived(w), archived(&wa), "{nested} {again}");
            }
        }
    }
}

#[test]
fn fresh_imports_review_archive_edits_after_deleting_work() {
    use ararat_core::model::ItemKind;
    let setup = |first| {
        move |db: &Store, w: &mut Workspace| {
            db.write_confirmed(w.create_space("owner", "Space", first).unwrap())
                .unwrap();
            arc_into(db, w);
            if first == "first-b" {
                db.write_confirmed(w.rename_folder("folder-docs", "Local").unwrap())
                    .unwrap();
                db.write_confirmed(w.set_tab_url("tab-spec", "https://local.test/").unwrap())
                    .unwrap();
            }
            db.write_confirmed(w.delete_space("space-work").unwrap())
                .unwrap();
        }
    };
    let (net, a, wa, b, wb, backup) = two(setup("first-a"), setup("first-b"));
    let mut choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let staged = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let preview = b
        .sync_initial_preview(&net.joined, &staged, &backup, &choices)
        .unwrap();
    let asked: Vec<_> = preview
        .conflicts
        .iter()
        .map(|c| (c.key.id.as_str(), c.field.as_str()))
        .collect();
    assert_eq!(asked, [("folder-docs", "title"), ("tab-spec", "kind.url")]);
    for c in preview.conflicts {
        choices.values.push(Resolution {
            key: c.key,
            field: c.field,
            choice: if c.keep_both {
                Choice::KeepBoth
            } else {
                Choice::Local
            },
        });
    }
    let right = publish(&net, &b, backup, true, choices, 9).unwrap();
    let left = drain(&net, &a, false).unwrap();
    for w in [&left, &right] {
        assert_eq!(w.items["folder-docs"].title.as_deref(), Some("Local"));
        for page in ["https://docs.example.com/spec", "https://local.test/"] {
            assert!(w.items.values().any(|i| w.is_archived(&i.id)
                && matches!(&i.kind, ItemKind::Tab { url, .. } if url == page)));
        }
    }
}

#[test]
fn archived_tab_in_an_existing_space_still_asks_about_a_move() {
    let setup = |moved| {
        move |db: &Store, w: &mut Workspace| {
            arc_into(db, w);
            if moved {
                db.write_confirmed(w.move_item("tab-spec", "pin-work", 0, false).unwrap())
                    .unwrap();
            }
            db.write_confirmed(w.archive_item("tab-spec").unwrap())
                .unwrap();
        }
    };
    let (net, _a, wa, b, wb, backup) = two(setup(false), setup(true));
    let choices = Choices {
        profiles: pairs(&wb, &wa),
        ..Default::default()
    };
    let staged = stage(&net.relay, &b, &net.joined, &net.genesis.secrets, &net.peer);
    let preview = b
        .sync_initial_preview(&net.joined, &staged, &backup, &choices)
        .unwrap();
    assert_eq!(preview.conflicts.len(), 1);
    assert_eq!(preview.conflicts[0].key, Key::v1("item", "tab-spec"));
    assert_eq!(preview.conflicts[0].field, "membership");
}

#[test]
fn restore_before_setup_replaces_only_the_pinned_writer() {
    for interrupt in [true, false] {
        replace_after_restore(interrupt);
    }
}

fn replace_after_restore(interrupt: bool) {
    let path = temporary("live");
    let (live, _) = reopen(&path);
    let net = network(&live);
    let old = net.genesis.keys.candidate().unwrap().id;
    let pinned = live.independent_pins().unwrap();
    drop(live);
    let local = temporary("before");
    let open_local = || Store::open_pinned(&local, None, sync_support::pins(&path)).unwrap();
    let (db, mut workspace) = open_local();
    db.write_confirmed(workspace.create_space("w", "Kept", "kept").unwrap()).unwrap();
    assert_eq!(db.independent_pins().unwrap(), pinned);
    assert!(!db.sync_enabled());
    assert!(db.sync_check_restored_group(&fresh_network().epoch).is_err());
    assert_eq!(db.sync_check_restored_group(&net.epoch).unwrap(), old);
    let new = net.peer.candidate().unwrap().id;
    let head = net.relay.lock().state.head(&old);
    let change = Proposal::replace(&net.epoch, &net.genesis.secrets, &net.genesis.keys, &net.peer, head).unwrap();
    let epoch = Arc::new(Epoch::verify_roster(
        &[net.genesis.roster.clone(), change.roster], net.epoch.group(), GENERATION,
        AdmissionTarget::current(&net.epoch).genesis, &net.genesis.secrets.content,
    ).unwrap());
    net.relay.lock().epoch = epoch.clone();
    let backup = temporary("review");
    db.sync_backup(backup.clone()).unwrap();
    drop(db);
    let (db, _) = open_local();
    let client = Client::new(&net.relay, ORIGIN, epoch.group(), GENERATION, net.peer.signing.clone()).unwrap();
    let read = epoch_key(&net.genesis.secrets.content, epoch.group(), epoch.epoch(), "relay");
    let fetch = || CatchUp {
        epoch: &epoch, previous: None, read_seed: &read, relay_millis: NOW, recovery_approval: Some(epoch.roster_tip()),
    }.fetch_reenrollment(&client, pinned.clone(), new).unwrap();
    assert!(db.sync_reenrollment_cut(&epoch, fetch(), new, [0; 32]).is_err());
    assert!(!db.sync_reset_allowed(epoch.roster(), epoch.roster_tip(), epoch.epoch(), old, Some((new, &fetch()))).unwrap());
    let staged = db.sync_reenrollment_cut(&epoch, fetch(), new, epoch.roster_tip()).unwrap();
    let preview = db.sync_initial_preview(&epoch, &staged, &backup, &Choices::default()).unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    sync_support::pins(&path).fail_after_write.store(interrupt, std::sync::atomic::Ordering::SeqCst);
    let result = db.sync_begin_reenrollment(epoch.clone(), fetch(), Publication {
        role: InitialRole::Joiner, lease: lease.clone(), approval: preview.approved_content,
        choices: Choices::default(), backup, device: new,
    }, epoch.roster_tip(), NOW);
    drop(db);
    if interrupt {
        assert!(result.unwrap_err().0.contains("Interrupted after updating independent pins"));
        let (db, recovered) = open_local();
        assert!(!db.sync_enabled());
        assert_eq!(db.sync_initial_lease().unwrap(), None);
        assert_eq!(db.sync_replacement_device().unwrap(), Some(new));
        assert!(recovered.spaces.iter().any(|space| space.title == "Kept"));
        return;
    }
    result.unwrap();
    loop {
        let (db, _) = open_local();
        assert_eq!(db.independent_pins().unwrap().unwrap().device, new);
        assert!(db.sync_check_restored_group(&epoch).is_err());
        let staged = stage(&net.relay, &db, &epoch, &net.genesis.secrets, &net.peer);
        match db.sync_initial_step(epoch.clone(), staged, lease.clone(), net.peer.signing.clone(), NOW).unwrap() {
            PublicationStep::Append(log) => append(&net.relay, &epoch, &net.peer, &log),
            PublicationStep::Installed(w) => {
                assert!(w.spaces.iter().any(|space| space.title == "Kept"));
                assert!(db.sync_enabled());
                break;
            }
            _ => panic!("unexpected publication step"),
        }
    }
}

#[test]
fn sync_reset_requires_signed_removal_or_unfinished_creator_replacement() {
    for join in [true, false] {
        reset_before_setup(join);
    }
}

fn reset_before_setup(join: bool) {
    use ararat_core::model::ItemKind;
    let path = temporary("creator");
    let (live, _) = reopen(&path);
    let net = fresh_network();
    let old = net.genesis.keys.candidate().unwrap().id;
    let backup = temporary("creator-backup");
    live.sync_backup(backup.clone()).unwrap();
    let first = stage(&net.relay, &live, &net.epoch, &net.genesis.secrets, &net.genesis.keys);
    let preview = live.sync_initial_preview(&net.epoch, &first, &backup, &Choices::default()).unwrap();
    sync_support::pins(&path).fail_after_write.store(join, std::sync::atomic::Ordering::SeqCst);
    let result = live.sync_begin_initial(net.epoch.clone(), first, Publication {
        role: InitialRole::Creator, lease: net.relay.lock().lease([7; 16]),
        approval: preview.approved_content, choices: Choices::default(), backup, device: old,
    }, NOW);
    assert_eq!(result.is_err(), join);
    assert_eq!(live.sync_initial_lease().unwrap().is_none(), join);
    let local = temporary("local");
    let open = || Store::open_pinned(&local, Some(false), sync_support::pins(&path)).unwrap();
    let (db, mut workspace) = open();
    db.write_confirmed(workspace.create_space("w", "Kept", "kept").unwrap()).unwrap();
    db.write_confirmed(workspace.create_tab("w", "https://kept.test/").unwrap()).unwrap();
    let genesis = AdmissionTarget::current(&net.epoch).genesis;
    let change = Proposal::replace(&net.epoch, &net.genesis.secrets, &net.genesis.keys, &net.peer, None).unwrap();
    let epoch = Arc::new(Epoch::verify_roster(
        &[net.genesis.roster.clone(), change.roster], net.epoch.group(), GENERATION,
        genesis, &net.genesis.secrets.content,
    ).unwrap());
    net.relay.lock().epoch = epoch.clone();
    let new = net.peer.candidate().unwrap().id;
    let client = Client::new(&net.relay, ORIGIN, epoch.group(), GENERATION, net.peer.signing.clone()).unwrap();
    let read = epoch_key(&net.genesis.secrets.content, epoch.group(), epoch.epoch(), "relay");
    let staged = CatchUp {
        epoch: &epoch, previous: None, read_seed: &read, relay_millis: NOW, recovery_approval: Some(epoch.roster_tip()),
    }.fetch_reenrollment(&client, db.independent_pins().unwrap(), new).unwrap();
    assert!(!db.sync_reset_allowed(epoch.roster(), epoch.roster_tip(), 1, old, None).unwrap());
    assert!(db.sync_reset_allowed(epoch.roster(), epoch.roster_tip(), 1, old, Some((new, &staged))).unwrap());
    let backup = temporary("restored-backup");
    db.sync_backup(backup.clone()).unwrap();
    let reviewed = CatchUp {
        epoch: &epoch, previous: None, read_seed: &read, relay_millis: NOW, recovery_approval: Some(epoch.roster_tip()),
    }.fetch_reenrollment(&client, db.independent_pins().unwrap(), new).unwrap();
    let cut = db.sync_reenrollment_cut(&epoch, reviewed, new, epoch.roster_tip()).unwrap();
    let preview = db.sync_initial_preview(&epoch, &cut, &backup, &Choices::default()).unwrap();
    let error = db.sync_begin_reenrollment(epoch.clone(), staged, Publication {
        role: InitialRole::Joiner, lease: net.relay.lock().lease([8; 16]),
        approval: preview.approved_content, choices: Choices::default(), backup, device: new,
    }, epoch.roster_tip(), NOW).unwrap_err();
    assert_eq!(error.0, "The verified group is not ready for this initial publication role");
    let rotation = Proposal::recover_rotate(RecoveryRotation {
        epoch: &net.epoch, secrets: &net.genesis.secrets, candidate: &net.peer,
        lease: [65; 16], snapshot_id: [66; 16], selection: RecoverySelection { lost: &[old], keep: &[] },
        cut: &LogState::default(), frozen: &[], floor: None,
    }).unwrap();
    let mut history = vec![net.genesis.roster.clone(), rotation.roster];
    let secrets = rotation.rotation.unwrap().secrets;
    let verify = |history: &[Vec<u8>], secrets: &EpochSecrets| {
        Epoch::verify_roster(history, net.epoch.group(), GENERATION, genesis, &secrets.content).unwrap()
    };
    let removed = verify(&history, &secrets);
    let allowed = |db: &Store, e: &Epoch, tip, device| db.sync_reset_allowed(e.roster(), tip, e.epoch(), device, None).unwrap();
    assert!(!allowed(&db, &net.epoch, net.epoch.roster_tip(), old));
    assert_eq!(allowed(&live, &removed, removed.roster_tip(), old), join);
    assert!(!allowed(&db, &removed, removed.roster_tip(), new));
    assert!(!allowed(&db, &removed, net.epoch.roster_tip(), old));
    assert!(allowed(&db, &removed, removed.roster_tip(), old));
    let sql = rusqlite::Connection::open(&local).unwrap();
    for (table, insert) in [
        ("sync_outbox", "INSERT INTO sync_outbox(intent) VALUES (X'5B5D')"),
        ("sync_checkpoint_release", "INSERT INTO sync_checkpoint_release VALUES (1, zeroblob(16))"),
    ] {
        sql.execute(insert, []).unwrap();
        assert!(!allowed(&db, &removed, removed.roster_tip(), old));
        sql.execute(&format!("DELETE FROM {table}"), []).unwrap();
    }
    drop(sql);
    let extra = DeviceKeys::generate().unwrap();
    let id = extra.candidate().unwrap().id;
    let admission = extra.admit(&AdmissionTarget::current(&removed), None).unwrap();
    history.push(Proposal::add(&removed, &secrets, admission, None).unwrap().roster);
    let added = verify(&history, &secrets);
    assert!(allowed(&db, &added, added.roster_tip(), old));
    assert!(!allowed(&db, &added, removed.roster_tip(), old));
    for lost in [vec![], vec![id]] {
        let keep = if lost.is_empty() { vec![id] } else { vec![] };
        let rotation = Proposal::rotate(ararat_core::sync::membership::DeviceRotation {
            epoch: &added, author: &net.peer, selection: RecoverySelection { lost: &lost, keep: &keep },
            lease: [67; 16], snapshot_id: [68; 16], cut: &LogState::default(),
        }).unwrap();
        history.push(rotation.roster);
        let later = verify(&history, &rotation.rotation.unwrap().secrets);
        assert_eq!(later.roster().active_devices().iter().any(|(device, _)| *device == id), lost.is_empty());
        assert!(allowed(&db, &later, later.roster_tip(), old));
        history.pop();
    }
    use ararat_core::sync::pins::PinStorage;
    let pins = sync_support::pins(&path).read().unwrap().unwrap();
    assert!(db.begin_candidate_reset(vec![1]).is_err());
    assert!(db.begin_sync_reset(vec![], vec![1]).is_err());
    assert!(db.pending_sync_reset().unwrap().is_none());
    db.begin_sync_reset(pins, vec![1]).unwrap();
    drop(db);
    let (db, workspace) = open();
    assert!(workspace.spaces.iter().any(|s| s.title == "Kept"));
    assert_eq!(db.pending_sync_reset().unwrap(), Some(vec![1]));
    assert!(db.finish_sync_reset(vec![2]).is_err());
    sync_support::pins(&path).slot.lock().unwrap().take();
    db.finish_sync_reset(vec![1]).unwrap();
    assert_eq!(db.pending_sync_reset().unwrap(), None);
    drop(db);
    let (db, local) = open();
    let kept = |w: &Workspace| w.items.values().any(|i| matches!(&i.kind, ItemKind::Tab { url, .. } if url == "https://kept.test/"));
    assert!(kept(&local));
    let (peer, mut peer_workspace) = self::open("reset-peer");
    peer.write_confirmed(peer_workspace.create_space("w", "Peer", "peer").unwrap()).unwrap();
    let (writer, reader) = if join { (&peer, &db) } else { (&db, &peer) };
    let fresh = network(writer);
    let remote = drain(&fresh, writer, false).unwrap();
    let backup = temporary("new-join");
    reader.sync_backup(backup.clone()).unwrap();
    let reader_workspace = if join { &local } else { &peer_workspace };
    let choices = Choices { profiles: pairs(reader_workspace, &remote), ..Default::default() };
    let joined = publish(&fresh, reader, backup, true, choices, 9).unwrap();
    let other = drain(&fresh, writer, false).unwrap();
    for w in [&joined, &other] {
        assert!(w.spaces.iter().any(|s| s.title == "Kept"));
        assert!(kept(w));
    }
}

#[test]
fn removed_mac_can_reset_with_its_installed_database() {
    use ararat_core::sync::pins::PinStorage;
    let path = temporary("removed");
    let (db, mut workspace) = reopen(&path);
    arc_into(&db, &mut workspace);
    let mut net = network(&db);
    let mut local = drain(&net, &db, false).unwrap();
    assert_eq!(db.sync_pending().unwrap().queued, 0);
    db.write_confirmed(local.set_tab_url("tab-spec", "https://offline.test/").unwrap()).unwrap();
    assert!(db.sync_pending().unwrap().queued > 0);
    let old = net.genesis.keys.candidate().unwrap().id;
    let rotation = Proposal::rotate(ararat_core::sync::membership::DeviceRotation {
        epoch: &net.joined, author: &net.peer, selection: RecoverySelection { lost: &[old], keep: &[] },
        lease: [67; 16], snapshot_id: [68; 16], cut: &net.relay.lock().state,
    }).unwrap();
    net.rosters.push(rotation.roster);
    let next = Epoch::verify_roster(&net.rosters, net.epoch.group(), GENERATION,
        AdmissionTarget::current(&net.epoch).genesis, &rotation.rotation.unwrap().secrets.content).unwrap();
    let allowed = |db: &Store| db.sync_reset_allowed(next.roster(), next.roster_tip(), next.epoch(), old, None).unwrap();
    let prior = sync_support::pins(&path).read().unwrap().unwrap();
    assert!(!allowed(&db));
    assert!(db.begin_sync_reset(prior.clone(), vec![1]).is_err());
    assert!(db.fence_removed_sync(next.roster(), next.roster_tip(), next.epoch()).unwrap());
    assert!(allowed(&db));
    let sql = rusqlite::Connection::open(&path).unwrap();
    sql.execute("INSERT INTO sync_checkpoint_release VALUES (1, ?1)", [[7u8; 16]]).unwrap();
    assert!(allowed(&db));
    for (table, insert) in [
        ("sync_initial_edit", "INSERT INTO sync_initial_edit(body) VALUES (X'5B5D')"),
        ("sync_reset", "INSERT INTO sync_reset VALUES (1, X'01')"),
    ] {
        sql.execute(insert, []).unwrap();
        assert!(!allowed(&db));
        assert!(db.begin_sync_reset(sync_support::pins(&path).read().unwrap().unwrap(), vec![1]).is_err());
        sql.execute(&format!("DELETE FROM {table}"), []).unwrap();
    }
    db.write_confirmed(local.create_space("w", "Kept", "kept").unwrap()).unwrap();
    drop(db);
    let (db, _) = reopen(&path);
    assert!(allowed(&db));
    let pins = sync_support::pins(&path).read().unwrap().unwrap();
    *sync_support::pins(&path).slot.lock().unwrap() = Some(prior.clone());
    assert!(!allowed(&db));
    assert!(db.begin_sync_reset(prior, vec![1]).is_err());
    *sync_support::pins(&path).slot.lock().unwrap() = Some(pins.clone());
    db.begin_sync_reset(pins, vec![1]).unwrap();
    assert!(!db.sync_enabled());
    drop(db);
    let (db, kept) = reopen(&path);
    assert!(kept.spaces.iter().any(|s| s.title == "Kept"));
    assert!(matches!(&kept.items["tab-spec"].kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://offline.test/"));
    assert_eq!(db.sync_pending().unwrap().queued, 0);
    assert_eq!(sql.query_row("SELECT count(*) FROM sync_checkpoint_release", [], |r| r.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn candidate_reset_preserves_the_local_workspace_and_resumes_after_reopening() {
    let path = temporary("candidate-reset");
    let (db, ws) = occupied(&path, "Kept", "https://example.test/kept");
    assert!(db.begin_candidate_reset(vec![]).is_err());
    db.begin_candidate_reset(vec![42]).unwrap();
    assert!(db.begin_candidate_reset(vec![43]).is_err());
    drop(db);
    let (db, after) = reopen(&path);
    assert_eq!(ws.items, after.items);
    assert!(after.spaces.iter().any(|s| s.title == "Kept"));
    assert_eq!(db.pending_sync_reset().unwrap(), Some(vec![42]));
    db.finish_sync_reset(vec![42]).unwrap();
    assert!(db.pending_sync_reset().unwrap().is_none());
}

#[cfg(feature = "test-counts")]
#[test]
fn publication_installs_with_a_held_edit_made_during_the_lease() {
    let net = fresh_network();
    let path = temporary("initial-hold");
    let (db, mut local) = occupied(&path, "Home", "https://held.test");
    let tab = local.selected("owner").unwrap().to_owned();
    let backup = temporary("initial-hold-backup");
    db.sync_backup(backup.clone()).unwrap();
    let keys = &net.genesis.keys;
    let staged = || stage(&net.relay, &db, &net.epoch, &net.genesis.secrets, keys);
    let preview = db
        .sync_initial_preview(&net.epoch, &staged(), &backup, &Choices::default())
        .unwrap();
    let lease = net.relay.lock().lease([9; 16]);
    db.sync_begin_initial(
        net.epoch.clone(),
        staged(),
        Publication {
            role: InitialRole::Creator,
            lease: lease.clone(),
            approval: preview.approved_content,
            choices: Choices::default(),
            backup,
            device: keys.candidate().unwrap().id,
        },
        NOW,
    )
    .unwrap();
    db.write_confirmed(local.rename_tab(&tab, "during publication").unwrap())
        .unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let raw: Vec<u8> = conn
        .query_row("SELECT body FROM sync_initial_edit", [], |r| r.get(0))
        .unwrap();
    let mut edits: Vec<serde_json::Value> = serde_json::from_slice(&raw).unwrap();
    edits[0]["force_invalid_overlay"] = true.into();
    conn.execute(
        "UPDATE sync_initial_edit SET body=?1",
        [serde_json::to_vec(&edits).unwrap()],
    )
    .unwrap();
    loop {
        match db
            .sync_initial_step(
                net.epoch.clone(),
                staged(),
                lease.clone(),
                keys.signing.clone(),
                NOW,
            )
            .unwrap()
        {
            PublicationStep::Append(b) => append(&net.relay, &net.epoch, keys, &b),
            PublicationStep::Installed(w) => {
                assert_eq!(w.items[&tab].title.as_deref(), Some("during publication"));
                break;
            }
            _ => panic!("publication stopped"),
        }
    }
    assert_eq!(db.sync_pending().unwrap().reviews.len(), 1);
    drop(db);
    assert_eq!(reopen(&path).0.sync_pending().unwrap().reviews.len(), 1);
}
