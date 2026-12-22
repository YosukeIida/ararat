use super::*;

fn named(n: usize, folder: &str, added: &[String]) -> serde_json::Value {
    use serde_json::json;
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/matrix-seed.json")).unwrap();
    let items = data["sidebar"]["containers"][1]["items"]
        .as_array_mut()
        .unwrap();
    let ids = (0..n)
        .map(|i| format!("tab-{i:05}"))
        .chain(added.iter().cloned())
        .collect::<Vec<_>>();
    let at = items.iter().position(|v| v == folder).unwrap() + 1;
    items[at]["childrenIds"] = json!(["folder"]);
    items.extend([json!("folder"), json!({"id":"folder","parentID":folder,"childrenIds":ids,"title":"Docs","data":{"list":{}}})]);
    for id in &ids {
        items.extend([json!(id), json!({"id":id,"parentID":"folder","childrenIds":[],
            "data":{"tab":{"savedURL":format!("https://example.com/articles/{id}"),"savedTitle":format!("Article number {id}")}}})]);
    }
    data
}

fn pair() -> (
    Arc<WorkspaceStore>,
    Arc<Mac>,
    PathBuf,
    Arc<SyncGroupAction>,
    AdmittedPeer,
    Arc<Mac>,
) {
    let (a, mac, dir, group) = creator();
    let (b, other) = second(&dir, "b");
    let peer = admit(
        &a,
        &mac,
        &group,
        &b,
        &other,
        dir.join("before-b").display().to_string(),
    );
    install(&peer, &other).unwrap();
    drain(&b, &other, &peer.1);
    drain(&a, &mac, &group);
    (a, mac, dir, group, peer, other)
}

fn move_folder(a: &WorkspaceStore, container: &str) {
    let mut live = a.workspace.lock().unwrap();
    let profile = live.logical_profile_id("Default");
    let mut ops = vec![];
    let ids: Vec<_> = live
        .items
        .values()
        .filter(|i| i.id == "folder" || i.membership.parent.as_deref() == Some("folder"))
        .map(|i| i.id.clone())
        .collect();
    for id in ids {
        let mut item = live.items[&id].clone();
        item.profile_id = profile;
        if id == "folder" {
            item.membership.parent = Some(container.into());
        }
        ops.push(Op::Put(Record::Item(item)));
    }
    for op in &ops {
        live.apply(op);
    }
    a.store.write_confirmed(ops).unwrap();
}

#[test]
#[ignore]
fn repeated_import() {
    let (a, _, _, _, _, _) = pair();
    import(&a, 500, "pin-named");
    assert!(
        a.import_arc_sidebar(
            "w".into(),
            named(500, "pin-default", &[]).to_string(),
            None,
            None,
            None,
            None,
            None
        )
        .unwrap()
        .workspace_refusal
        .unwrap()
        .contains("too large")
    );
}

fn import(a: &WorkspaceStore, n: usize, parent: &str) {
    import_data(a, named(n, parent, &[]));
}

fn import_data(a: &WorkspaceStore, data: serde_json::Value) {
    advance(61000);
    assert!(
        a.import_arc_sidebar("w".into(), data.to_string(), None, None, None, None, None)
            .unwrap()
            .workspace_refusal
            .is_none()
    );
}

fn drain(w: &WorkspaceStore, m: &Arc<Mac>, g: &SyncGroupAction) -> u64 {
    for _ in 0..50 {
        let c = w
            .run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true)
            .unwrap();
        match c.progress {
            SyncReplicaProgress::Current => return c.pending as u64,
            SyncReplicaProgress::Wait {
                retry_at_seconds, ..
            } => NOW.store((retry_at_seconds + 1) * 1000, SeqCst),
            _ => panic!(),
        }
    }
    panic!()
}

fn held(case: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 500, "pin-named");
    a.create_tab("w".into(), "https://filler.test".into())
        .unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    let target = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone();
    move_folder(&a, &target);
    assert_eq!(drain(&a, &mac, &group), 1);
    match case {
        "subfolder" | "undo" => {
            a.create_folder(
                "w".into(),
                "sub".into(),
                "Sub".into(),
                "folder".into(),
                0,
                vec![],
            )
            .unwrap();
            a.move_item("w".into(), "tab-00005".into(), "sub".into(), 0, false)
                .unwrap();

            if case == "undo" {
                assert_eq!(drain(&a, &mac, &group), 3);
                drop(a);
                let a = open(&dir.join("a.sqlite"), mac.clone());
                a.move_item("w".into(), "tab-00005".into(), "folder".into(), 6, false)
                    .unwrap();
                assert_eq!(drain(&a, &mac, &group), 2);
                return;
            }
        }
        "wrap" => {
            a.create_folder(
                "w".into(),
                "sub".into(),
                "Sub".into(),
                "folder".into(),
                3,
                vec!["tab-00005".into(), "tab-00006".into()],
            )
            .unwrap();
        }
        "into-new" => {
            a.create_folder(
                "w".into(),
                "outer".into(),
                "Outer".into(),
                target.clone(),
                0,
                vec![],
            )
            .unwrap();
            a.move_item("w".into(), "folder".into(), "outer".into(), 0, false)
                .unwrap();
        }
        "new-space" => {
            a.create_space("w".into(), "Fresh".into(), "fresh".into())
                .unwrap();
            let pinned = a
                .store
                .replica_local()
                .unwrap()
                .spaces
                .iter()
                .find(|s| s.id == "fresh")
                .unwrap()
                .pinned
                .clone();
            a.move_item("w".into(), "folder".into(), pinned, 0, false)
                .unwrap();
        }
        _ => panic!(),
    }
    a.rename_space("w".into(), "space-b".into(), "Ready".into())
        .unwrap();
    assert!(drain(&a, &mac, &group) > 0);
    drain(&peer.0, &other, &peer.1);
    assert!(
        peer.0
            .store
            .replica_local()
            .unwrap()
            .spaces
            .iter()
            .any(|s| s.title == "Ready")
    );
    drop(a);
    let a = open(&dir.join("a.sqlite"), mac.clone());
    let before = a.store.replica_local().unwrap();
    let mut after = before.clone();
    for i in 100..260 {
        after.items.remove(&format!("tab-{i:05}"));
    }
    a.store
        .with_replica(|r| r.queue_workspace(&before, &after))
        .unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    let b = peer.0.store.replica_local().unwrap();
    b.check_tree().unwrap();
    for id in ["folder", "tab-00005", "tab-00006"] {
        assert_eq!(
            b.items[id].membership.parent,
            before.items[id].membership.parent
        );
    }
    assert!(!b.items.contains_key("tab-00100"));
}

#[test]
#[ignore]
fn subfolder() {
    held("subfolder")
}

#[test]
#[ignore]
fn wrap() {
    held("wrap")
}

#[test]
#[ignore]
fn into_new() {
    held("into-new")
}

#[test]
#[ignore]
fn new_space() {
    held("new-space")
}

fn order(a: &WorkspaceStore) -> Vec<String> {
    let w = a.store.replica_local().unwrap();
    w.check_tree().unwrap();
    w.children("folder").iter().map(|i| i.id.clone()).collect()
}

fn insert_tab(w: &WorkspaceStore, index: u32) -> String {
    w.show_space("w".into(), "named".into()).unwrap();
    let prior = tabs(w);
    w.create_tab("w".into(), "https://extra.test".into())
        .unwrap();
    let id = tabs(w).into_iter().find(|id| !prior.contains(id)).unwrap();
    w.move_item("w".into(), id.clone(), "folder".into(), index, false)
        .unwrap();
    id
}

fn reorder(n: usize, concurrent: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let added = tie(n, &a, &mac, &group, &peer, &other);
    let tied = a.store.replica_local().unwrap();
    assert_eq!(order(&a).len(), n);
    import_data(&a, named(n - 2 + 101, "pin-named", &added));
    let expected = order(&a);
    assert_eq!(expected.len(), n + 101);
    advance(61000);
    let commits = Arc::new(AtomicUsize::new(0));
    let count = commits.clone();
    mac.hook
        .lock()
        .unwrap()
        .replace(Box::new(move |_, url, _, status| {
            if url.ends_with("/commit") && status == 200 {
                count.fetch_add(1, SeqCst);
            }
        }));
    let mut extra = String::new();
    let a = if n == 500 {
        let intended = a.store.replica_local().unwrap();
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false)
                .is_err()
        );
        assert!(mac.lose_reply.lock().unwrap().is_none());
        drop(a);
        drain(b, &other, &peer.1);
        let partial = b.store.replica_local().unwrap();

        let mut pending = false;
        let mut delivered = 0;
        for id in &expected {
            let key = &intended.items[id].membership.order;
            if tied
                .items
                .get(id)
                .is_some_and(|i| i.membership.order == *key)
            {
                continue;
            }
            if partial
                .items
                .get(id)
                .is_some_and(|i| i.membership.order == *key)
            {
                assert!(!pending, "out of order: {id}");
                delivered += 1;
            } else {
                pending = true;
            }
        }
        assert!(delivered > 0 && pending, "delivered {delivered}");
        eprintln!("first range: {delivered}");
        if concurrent {
            b.move_item("w".into(), "tab-00010".into(), "folder".into(), 1, false)
                .unwrap();
            extra = insert_tab(b, 2);
            b.archive_item("w".into(), "tab-00020".into()).unwrap();
            b.delete_archive_item("w".into(), "tab-00020".into())
                .unwrap();
            drain(b, &other, &peer.1);
        }
        open(&dir.join("a.sqlite"), mac.clone())
    } else {
        a
    };
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(order(&a), order(b));
    let contents = |w: &WorkspaceStore| {
        let view = w.store.replica_local().unwrap();
        view.children("folder")
            .iter()
            .map(|i| (i.id.clone(), i.kind.clone(), i.title.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(contents(&a), contents(b));
    if !concurrent {
        assert_eq!(order(b), expected);
    } else {
        assert!(!order(b).contains(&"tab-00020".into()));
        assert!(order(b).contains(&extra));
    }
    if n < 500 {
        assert_eq!(commits.load(SeqCst), 1);
    }
}

#[test]
#[ignore]
fn large_reorder() {
    reorder(500, false)
}

#[test]
#[ignore]
fn concurrent_reorder() {
    reorder(500, true)
}

#[test]
#[ignore]
fn small_reorder() {
    reorder(50, false)
}

#[test]
#[ignore]
fn import_margin() {
    let (a, mac, _, group, peer, other) = pair();
    import(&a, 414, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    for padded in [0, 5] {
        let mut data = named(414, "pin-default", &[]);
        for item in data["sidebar"]["containers"][1]["items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .filter(|v| v["data"]["tab"].is_object())
            .take(padded)
        {
            item["data"]["tab"]["savedTitle"] = serde_json::json!("x".repeat(1048));
        }
        let result = a
            .import_arc_sidebar("w".into(), data.to_string(), None, None, None, None, None)
            .unwrap();
        assert!(result.workspace_refusal.is_some(), "{padded}");
    }
}

#[test]
#[ignore]
fn first_peer_commit_after_check() {
    let (a, mac, dir, group, peer, other) = pair();
    let (c, third) = second(&dir, "c");
    let joined = admit(
        &peer.0,
        &other,
        &peer.1,
        &c,
        &third,
        dir.join("before-c").display().to_string(),
    );
    install(&joined, &third).unwrap();
    assert!(
        !third
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.2.ends_with("/commit"))
    );
    import(&a, 370, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    import(&a, 370, "pin-default");
    drain(&c, &third, &joined.1);
    assert!(
        third
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.2.ends_with("/commit") && r.3 == 200)
    );
    advance(61000);
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    assert_eq!(order(&a), order(&peer.0));
    assert_eq!(
        peer.0.store.replica_local().unwrap().items["folder"]
            .membership
            .parent
            .as_deref(),
        Some("pin-default")
    );
}

#[test]
#[ignore]
fn undo() {
    held("undo")
}

fn little() -> serde_json::Value {
    serde_json::from_str(
        &named(1, "pin-named", &[])
            .to_string()
            .replace("\"folder\"", "\"little\"")
            .replace("tab-00000", "small"),
    )
    .unwrap()
}

fn finishes(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) -> u64 {
    let (tx, rx) = std::sync::mpsc::channel();
    let (a, mac, group) = (a.clone(), mac.clone(), group.clone());
    std::thread::spawn(move || tx.send(drain(&a, &mac, &group)));
    rx.recv_timeout(std::time::Duration::from_secs(40))
        .expect("sync panicked or did not return")
}

fn hold(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) {
    let pinned = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone();
    move_folder(a, &pinned);
    assert_eq!(drain(a, mac, group), 1);
}

fn tie(
    n: usize,
    a: &Arc<WorkspaceStore>,
    mac: &Arc<Mac>,
    group: &Arc<SyncGroupAction>,
    peer: &AdmittedPeer,
    other: &Arc<Mac>,
) -> [String; 2] {
    import(a, n - 2, "pin-named");
    drain(a, mac, group);
    drain(&peer.0, other, &peer.1);
    let added = [insert_tab(a, 7), insert_tab(&peer.0, 7)];
    for _ in 0..2 {
        drain(a, mac, group);
        drain(&peer.0, other, &peer.1);
    }
    let view = a.store.replica_local().unwrap();
    assert_eq!(
        view.items[&added[0]].membership.order,
        view.items[&added[1]].membership.order
    );
    added
}

#[test]
#[ignore]
fn review_reimport_a_deleted_tab_while_held() {
    let (a, mac, _dir, group, peer, other) = pair();
    let other_folder = little();
    import_data(&a, other_folder.clone());
    import(&a, 500, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    hold(&a, &mac, &group);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.delete_archive_item("w".into(), "small".into()).unwrap();
    import_data(&a, other_folder);
    assert_eq!(finishes(&a, &mac, &group), 1);
    drain(&peer.0, &other, &peer.1);
    assert!(
        peer.0
            .store
            .replica_local()
            .unwrap()
            .items
            .contains_key("small")
    );
}

#[test]
#[ignore]
fn review_reimport_after_splitting_distant_tabs() {
    let (a, mac, _dir, group, peer, other) = pair();
    let added = tie(500, &a, &mac, &group, &peer, &other);
    a.make_split(
        "w".into(),
        "tab-00480".into(),
        "tab-00010".into(),
        crate::SplitSide::Right,
    )
    .unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    import_data(&a, named(599, "pin-named", &added));
    assert_eq!(finishes(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    assert_eq!(order(&a), order(&peer.0));
}

#[test]
#[ignore]
fn review_reimport_into_the_held_folder() {
    let (a, mac, _dir, group, peer, other) = pair();
    let added = tie(500, &a, &mac, &group, &peer, &other);
    hold(&a, &mac, &group);
    import_data(&a, named(599, "pin-default", &added));
    a.rename_space("w".into(), "space-b".into(), "Ready".into())
        .unwrap();
    assert!(finishes(&a, &mac, &group) > 0);
    drain(&peer.0, &other, &peer.1);
    assert!(
        peer.0
            .store
            .replica_local()
            .unwrap()
            .spaces
            .iter()
            .any(|s| s.title == "Ready")
    );
}

fn reduce_held(action: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 440, "pin-named");
    let pinned = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone();
    a.create_folder(
        "w".into(),
        "destination".into(),
        "Destination".into(),
        pinned,
        0,
        vec![],
    )
    .unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    hold(&a, &mac, &group);
    for i in 0..60 {
        let id = format!("tab-{i:05}");
        if action == "move" {
            a.move_item("w".into(), id, "destination".into(), 0, false)
                .unwrap();
        } else {
            a.archive_item("w".into(), id.clone()).unwrap();
            if action == "delete" {
                a.delete_archive_item("w".into(), id).unwrap();
            }
        }
    }
    drop(a);
    let a = open(&dir.join("a.sqlite"), mac.clone());
    if action == "archive" {
        assert_eq!(finishes(&a, &mac, &group), 61);
        assert!(a.store.replica_local().unwrap().is_archived("tab-00000"));
        return;
    }
    assert_eq!(finishes(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    let view = peer.0.store.replica_local().unwrap();
    assert_eq!(
        view.items["folder"].membership.parent,
        a.store.replica_local().unwrap().items["folder"]
            .membership
            .parent
    );
    for i in 0..60 {
        let id = format!("tab-{i:05}");
        match action {
            "move" => assert_eq!(
                view.items[&id].membership.parent.as_deref(),
                Some("destination")
            ),
            "delete" => assert!(!view.items.contains_key(&id)),
            _ => unreachable!(),
        }
    }
}

#[test]
#[ignore]
fn reduce_by_moving() {
    reduce_held("move")
}

#[test]
#[ignore]
fn reduce_by_archiving() {
    reduce_held("archive")
}

#[test]
#[ignore]
fn reduce_by_deleting() {
    reduce_held("delete")
}

fn same_workspace(a: &WorkspaceStore, b: &WorkspaceStore) {
    let projection = |w: &WorkspaceStore| {
        let mut view = w.store.replica_local().unwrap();
        view.check_tree().unwrap();
        let shared = w.store.with_replica(|r| r.workspace(&view)).unwrap();
        for item in view.items.values_mut() {
            if let Some(record) = shared.items.get(&item.id) {
                item.membership.hlc = record.membership.hlc.clone();
            }
        }
        (
            ararat_core::sync::records::project(&view).unwrap(),
            ararat_core::sync::records::project(&shared).unwrap(),
        )
    };
    let (left, right) = (projection(a), projection(b));
    for (a, b) in [(&left.0, &right.0), (&left.1, &right.1)] {
        for key in a.keys().chain(b.keys()) {
            assert_eq!(
                a.get(key).map(|v| String::from_utf8_lossy(v)),
                b.get(key).map(|v| String::from_utf8_lossy(v)),
                "{key:?}"
            );
        }
    }
}

#[test]
#[ignore]
fn reimport_deleted_folder_then_reopen_and_reduce() {
    let (a, mac, dir, group, peer, other) = pair();
    import_data(&a, little());
    import(&a, 440, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    hold(&a, &mac, &group);
    a.delete_folder("w".into(), "little".into()).unwrap();
    import_data(&a, little());
    a.rename_space("w".into(), "space-b".into(), "Ready".into())
        .unwrap();
    assert_eq!(finishes(&a, &mac, &group), 1);
    drop(a);
    let a = open(&dir.join("a.sqlite"), mac.clone());
    assert_eq!(finishes(&a, &mac, &group), 1);
    for i in 0..60 {
        let id = format!("tab-{i:05}");
        a.archive_item("w".into(), id.clone()).unwrap();
        a.delete_archive_item("w".into(), id).unwrap();
    }
    assert_eq!(finishes(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    let view = peer.0.store.replica_local().unwrap();
    assert!(view.spaces.iter().any(|s| s.title == "Ready"));
    assert_eq!(
        view.items["small"].membership.parent.as_deref(),
        Some("little")
    );
    same_workspace(&a, &peer.0);
}

fn mixed_edits(seed: u64, rounds: usize) {
    use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
    let mut rng = StdRng::seed_from_u64(seed);
    let (mut a, mac, dir, group, peer, other) = pair();
    import_data(&a, little());
    let added = tie(440, &a, &mac, &group, &peer, &other);
    hold(&a, &mac, &group);
    let pinned = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone();
    for round in 0..rounds {
        let mut cleared = None;
        let mut actions = [0, 1, 2, 3, 4, 5, 6];
        actions.shuffle(&mut rng);
        for action in actions {
            eprintln!("seed {seed} round {round} action {action}");
            let folder = order(&a);
            let id = folder[rng.gen_range(100..200)].clone();
            match action {
                0 => {
                    a.archive_item("w".into(), "small".into()).unwrap();
                    a.delete_archive_item("w".into(), "small".into()).unwrap();
                    import_data(&a, little());
                }
                1 => {
                    let target = folder[rng.gen_range(300..400)].clone();
                    a.make_split("w".into(), id.clone(), target, crate::SplitSide::Right)
                        .unwrap();
                    a.separate_pane("w".into(), id).unwrap();
                }
                2 => {
                    a.archive_item("w".into(), id.clone()).unwrap();
                    a.restore_item("w".into(), id, None).unwrap();
                }
                3 => {
                    let gone = archived(&a, "https://clear.test");
                    let list = a
                        .replica_clear_archive_preview("w".into())
                        .unwrap()
                        .into_iter()
                        .filter(|i| i.id == gone)
                        .collect::<Vec<_>>();
                    assert_eq!(list.len(), 1);
                    a.confirm_replica_clear_archive("w".into(), list).unwrap();
                    cleared = Some(gone);
                }
                4 => {
                    drop(a);
                    a = open(&dir.join("a.sqlite"), mac.clone());
                }
                5 if round == 0 => import_data(&a, named(445, "pin-default", &added)),
                5 => {
                    a.move_item("w".into(), id, "folder".into(), rng.gen_range(1..80), false)
                        .unwrap();
                }
                _ => {
                    assert!(finishes(&a, &mac, &group) > 0);
                }
            }
        }
        let gone = cleared.unwrap();
        let title = format!("Ready {round}");
        a.rename_space("w".into(), "space-b".into(), title.clone())
            .unwrap();
        assert!(finishes(&a, &mac, &group) > 0);
        drain(&peer.0, &other, &peer.1);
        assert!(
            !peer
                .0
                .store
                .replica_local()
                .unwrap()
                .items
                .contains_key(&gone)
        );
        assert!(
            peer.0
                .store
                .replica_local()
                .unwrap()
                .spaces
                .iter()
                .any(|s| s.title == title)
        );
    }
    for i in 0..70 {
        a.move_item("w".into(), format!("tab-{i:05}"), pinned.clone(), 0, false)
            .unwrap();
    }
    assert_eq!(finishes(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn mixed_held_edits() {
    mixed_edits(122, 1);
}

#[test]
#[ignore]
fn long_mixed_held_edits() {
    let seed = std::env::var("ARARAT_SPLIT_SEED")
        .unwrap_or_else(|_| "138".into())
        .parse()
        .unwrap();
    mixed_edits(seed, 8);
}

fn departures(concurrent: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 440, "pin-named");
    drain(&a, &mac, &group);
    let b = &peer.0;
    drain(b, &other, &peer.1);
    let old = b.store.replica_local().unwrap().items["folder"].profile_id;
    hold(&a, &mac, &group);
    let pinned = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone();
    for i in 0..61 {
        a.move_item("w".into(), format!("tab-{i:05}"), pinned.clone(), 0, false)
            .unwrap();
    }
    a.move_item("w".into(), "tab-00060".into(), "folder".into(), 0, false)
        .unwrap();
    if concurrent == "delete" {
        b.delete_folder("w".into(), "folder".into()).unwrap();
        drain(b, &other, &peer.1);
        assert_eq!(finishes(&a, &mac, &group), 0);
        drain(b, &other, &peer.1);
        assert!(
            !b.store
                .replica_local()
                .unwrap()
                .items
                .contains_key("folder")
        );
    } else {
        b.rename_tab("w".into(), "tab-00000".into(), "Other".into())
            .unwrap();
        advance(61000);
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false)
                .is_err()
        );
        assert!(mac.lose_reply.lock().unwrap().is_none());
        drop(a);
        drain(b, &other, &peer.1);
        let partial = b.store.replica_local().unwrap();
        partial.check_tree().unwrap();
        assert_eq!(partial.items["folder"].profile_id, old);
        assert_eq!(
            partial.items["tab-00060"].membership.parent.as_deref(),
            Some("folder")
        );
        assert_eq!(
            partial
                .children(&pinned)
                .iter()
                .filter(|i| i.id == "tab-00000")
                .count(),
            1
        );
        assert_eq!(partial.items["tab-00000"].title.as_deref(), Some("Other"));
        b.rename_folder("w".into(), "folder".into(), "Changed".into())
            .unwrap();
        drain(b, &other, &peer.1);
        let a = open(&dir.join("a.sqlite"), mac.clone());
        assert_eq!(finishes(&a, &mac, &group), 0);
        drain(b, &other, &peer.1);
        let final_view = b.store.replica_local().unwrap();
        assert_ne!(final_view.items["folder"].profile_id, old);
        assert_eq!(final_view.items["folder"].title.as_deref(), Some("Changed"));
        assert_eq!(
            final_view.items["tab-00060"].membership.parent.as_deref(),
            Some("folder")
        );
        same_workspace(&a, b);
        return;
    }
    same_workspace(&a, b);
}

#[test]
#[ignore]
fn departure_before_folder_survives_restart_and_renames() {
    departures("rename")
}

#[test]
#[ignore]
fn departure_during_folder_deletion() {
    departures("delete")
}
