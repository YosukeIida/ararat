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

pub(super) fn pair() -> (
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

pub(super) fn import(a: &WorkspaceStore, n: usize, parent: &str) {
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
            .run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true, false)
            .unwrap();
        use ararat_core::sync::replica::Limit;
        assert!(
            !w.store
                .with_replica(|r| Ok(r.send_status()?.limit == Some(Limit::Validation)))
                .unwrap(),
            "validation hold"
        );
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
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false)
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
    let worker = std::thread::spawn(move || tx.send(drain(&a, &mac, &group)).unwrap());
    let result = rx.recv_timeout(std::time::Duration::from_secs(40))
        .expect("sync panicked or did not return");
    worker.join().unwrap();
    result
}

fn hold(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &Arc<SyncGroupAction>) {
    let pinned = default_pinned(&a);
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
    let pinned = default_pinned(&a);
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
    let schedule = |store: &WorkspaceStore| store.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    advance(301_000);
    let requests = mac.log.lock().unwrap().len();
    assert_eq!(schedule(&a), None);
    assert_eq!(mac.log.lock().unwrap().len(), requests);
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
        assert_eq!(schedule(&a), None);
        assert!(a.store.replica_local().unwrap().is_archived("tab-00000"));
        return;
    }
    assert!(schedule(&a).is_some());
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
    let confirmed = |w: &WorkspaceStore| w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    let (left, right) = (confirmed(a), confirmed(b));
    for key in left.keys().chain(right.keys()) {
        assert_eq!(left.get(key), right.get(key), "{key:?}");
    }
    same_contents(a, b);
}

pub(super) fn same_contents(a: &WorkspaceStore, b: &WorkspaceStore) {
    assert_eq!(a.routing(), b.routing());
    let projected_without_windows_selection_collapsed_state_and_move_clocks = |w: &WorkspaceStore| {
        let mut view = w.store.replica_local().unwrap();
        view.check_tree().unwrap();
        let mut shared = w.store.with_replica(|r| r.workspace(&view)).unwrap();
        for workspace in [&mut view, &mut shared] {
            let rules = workspace.routing().rules;
            workspace.routing_rules.retain(|id, _| rules.iter().any(|rule| &rule.id == id));
        }
        view.collapse_splits();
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
    let (left, right) = (
        projected_without_windows_selection_collapsed_state_and_move_clocks(a),
        projected_without_windows_selection_collapsed_state_and_move_clocks(b),
    );
    for (pair, a, b) in [
        ("A local and shared", &left.0, &left.1),
        ("B local and shared", &right.0, &right.1),
        ("A shared and B shared", &left.1, &right.1),
    ] {
        for key in a.keys().chain(b.keys()) {
            assert_eq!(
                a.get(key).map(|v| String::from_utf8_lossy(v)),
                b.get(key).map(|v| String::from_utf8_lossy(v)),
                "{pair}: {key:?}"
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
    let pinned = default_pinned(&a);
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
                    a = restart(a, &dir, &mac);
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
    let pinned = default_pinned(&a);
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
            a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false)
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

fn restart(a: Arc<WorkspaceStore>, dir: &std::path::Path, mac: &Arc<Mac>) -> Arc<WorkspaceStore> {
    drop(a);
    open(&dir.join("a.sqlite"), mac.clone())
}

fn default_pinned(a: &WorkspaceStore) -> String {
    a.store
        .replica_local()
        .unwrap()
        .spaces
        .iter()
        .find(|s| s.id == "default")
        .unwrap()
        .pinned
        .clone()
}

struct Dice(u64);
impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }
    fn gen_range(&mut self, r: std::ops::Range<u64>) -> u64 {
        r.start + self.next() % (r.end - r.start)
    }
    fn gen_bool(&mut self, p: f64) -> bool {
        (self.next() % 1000) as f64 / 1000.0 < p
    }
}

fn converge(
    a: &WorkspaceStore,
    mac: &Arc<Mac>,
    group: &SyncGroupAction,
    peer: &AdmittedPeer,
    other: &Arc<Mac>,
) {
    for _ in 0..3 {
        assert_eq!(drain(a, mac, group), 0);
        assert_eq!(drain(&peer.0, other, &peer.1), 0);
    }
    same_workspace(a, &peer.0);
}

fn collect_deleted(
    a: &WorkspaceStore,
    mac: &Arc<Mac>,
    group: &Arc<SyncGroupAction>,
    peer: &AdmittedPeer,
    other: &Arc<Mac>,
    id: &str,
) {
    let floor = collection_floor(mac, group);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.delete_archive_item("w".into(), "small".into()).unwrap();
    if id == "little" {
        a.delete_folder("w".into(), id.into()).unwrap();
    }
    converge(a, mac, group, peer, other);
    assert!(collection_floor(mac, group) > floor);
    assert!(
        !peer
            .0
            .store
            .replica_local()
            .unwrap()
            .items
            .contains_key("small")
    );
}

fn advance_364_days(
    a: &WorkspaceStore,
    mac: &Arc<Mac>,
    group: &SyncGroupAction,
    peer: &AdmittedPeer,
    other: &Arc<Mac>,
) {
    for _ in 0..26 {
        advance(14 * 86_400_000);
        drain(a, mac, group);
        drain(&peer.0, other, &peer.1);
    }
}

#[test]
#[ignore]
fn reimport_after_expiry_and_collection() {
    let (a, mac, _dir, group, peer, other) = pair();
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    a.archive_item("w".into(), "small".into()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let view = a.store.replica_local().unwrap();
    let initial = a.store.with_replica(|r| r.archive_retention(&view, NOW.load(SeqCst))).unwrap();
    let deadline = initial.deadlines["small"];
    advance_364_days(&a, &mac, &group, &peer, &other);
    advance(86_400_000);
    assert!(NOW.load(SeqCst) >= deadline);
    let floor = collection_floor(&mac, &group);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(a.store.with_replica(|r| r.archive_removals()).unwrap(), 1);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert!(collection_floor(&mac, &group) > floor);
    assert!(!a.store.replica_local().unwrap().items.contains_key("small"));
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    assert!(!peer.0.store.replica_local().unwrap().is_archived("small"));
    let start = NOW.load(SeqCst) / 1000 * 1000;
    a.archive_item("w".into(), "small".into()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let view = peer.0.store.replica_local().unwrap();
    let report = peer.0.store.with_replica(|r| r.archive_retention(&view, NOW.load(SeqCst))).unwrap();
    assert!((start..=NOW.load(SeqCst)).contains(&(report.deadlines["small"] - 365 * 86_400_000)));
}

#[test]
#[ignore]
fn reimport_after_collection() {
    let (a, mac, _dir, group, peer, other) = pair();
    let mut data = little();
    data["sidebar"]["containers"][1]["spaces"][3]["profile"] = serde_json::json!({"default":true});
    import_data(&a, data.clone());
    converge(&a, &mac, &group, &peer, &other);
    for id in ["small", "small", "little"] {
        collect_deleted(&a, &mac, &group, &peer, &other, id);
        import_data(&a, data.clone());
        if id == "little" {
            import_data(&peer.0, data.clone());
        }
        converge(&a, &mac, &group, &peer, &other);
        let view = peer.0.store.replica_local().unwrap();
        assert_eq!(view.children("little").len(), 1);
        assert_eq!(view.children("little")[0].id, "small");
    }
}

#[test]
#[ignore]
fn select_deleted_tab_then_collect() {
    let (a, mac, _dir, group, peer, other) = pair();
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    let floor = collection_floor(&mac, &group);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.delete_archive_item("w".into(), "small".into()).unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    advance(6 * 60_000);
    peer.0.select_item("w".into(), "small".into()).unwrap();
    assert!(
        peer.0
            .store
            .replica_local()
            .unwrap()
            .last_selected
            .contains_key("small")
    );
    converge(&a, &mac, &group, &peer, &other);
    assert!(collection_floor(&mac, &group) > floor);
    assert!(
        !peer
            .0
            .store
            .replica_local()
            .unwrap()
            .last_selected
            .contains_key("small")
    );
    peer.0
        .create_tab("w".into(), "https://later.test".into())
        .unwrap();
    converge(&a, &mac, &group, &peer, &other);
}

#[test]
#[ignore]
fn delete_against_restore() {
    let (a, mac, _dir, group, peer, other) = pair();
    lose_restore(&a, &mac, &group, &peer, &other);
}

pub(super) fn lose_restore(a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction, peer: &AdmittedPeer, other: &Arc<Mac>) {
    delete_during_restore(a, mac, group, peer, other, archived(a, "https://restore.test"));
}

fn delete_during_restore(a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction, peer: &AdmittedPeer, other: &Arc<Mac>, id: String) {
    use ararat_core::sync::replica::Notice;
    let b = &peer.0;
    drain(a, mac, group);
    drain(b, other, &peer.1);
    b.restore_item("w".into(), id.clone(), None).unwrap();
    a.delete_archive_item("w".into(), id.clone()).unwrap();
    converge(a, mac, group, peer, other);
    assert!(!tabs(b).contains(&id));
    assert!(
        b.store
            .with_replica(|r| Ok(r
                .notices()
                .iter()
                .any(|n| matches!(n, Notice::RestoreDiscarded {key, ..} if key.id == id))))
            .unwrap()
    );
}

fn inside_moving_folder(split: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    import(&a, 10, "pin-named");
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    if split {
        b.make_split(
            "w".into(),
            "tab-00003".into(),
            "tab-00001".into(),
            crate::SplitSide::Right,
        )
        .unwrap();
    } else {
        b.create_folder(
            "w".into(),
            "wrapped".into(),
            "Wrap".into(),
            "folder".into(),
            0,
            vec!["tab-00003".into()],
        )
        .unwrap();
    }
    drain(b, &other, &peer.1);
    let pinned = default_pinned(&a);
    move_folder(&a, &pinned);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(
        b.store.replica_local().unwrap().items["folder"]
            .membership
            .parent
            .as_ref(),
        Some(&pinned)
    );
}

#[test]
#[ignore]
fn split_inside_moving_folder() {
    inside_moving_folder(true);
}

#[test]
#[ignore]
fn wrap_inside_moving_folder() {
    inside_moving_folder(false);
}

#[test]
#[ignore]
fn random_edits() {
    let seed: u64 = std::env::var("ARARAT_RANDOM_SEED")
        .unwrap_or_else(|_| "501".into())
        .parse()
        .unwrap();
    let mut rng = Dice(seed.wrapping_mul(7919).wrapping_add(1));
    NOW.fetch_add(seed % 1000, SeqCst);
    let (mut a, mac, dir, group, mut peer, other) = pair();
    let acts = if seed < 10_000 { 14 } else { 17 };
    import_data(&a, little());
    import(&a, 100, "pin-named");
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    advance(61_000);
    let floor = collection_floor(&mac, &group);
    let mut initial = tabs(&a);
    initial.sort();
    let mut trail = vec![format!("initial tabs {initial:?}")];
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        trail.push("A delete small, sync both, collect, reimport".into());
        collect_deleted(&a, &mac, &group, &peer, &other, "small");
        import_data(&a, little());
        if seed % 2 == 0 {
            let pinned = default_pinned(&a);
            trail.push(format!("A move folder to Default {pinned}"));
            move_folder(&a, &pinned);
        }
        for step in 0..30 {
            for _ in 0..rng.gen_range(1..6) {
                let (who, w) = if rng.gen_bool(0.3) {
                    ("B", &peer.0)
                } else {
                    ("A", &a)
                };
                advance(1500);
                let view = w.store.replica_local().unwrap();
                let mut live: Vec<_> = view
                    .items
                    .keys()
                    .filter(|k| !view.is_archived(k))
                    .cloned()
                    .collect();
                let mut arch: Vec<_> = view
                    .items
                    .keys()
                    .filter(|k| view.is_archived(k))
                    .cloned()
                    .collect();
                let mut folders: Vec<String> = view
                    .items
                    .values()
                    .filter(|i| {
                        matches!(i.kind, ararat_core::model::ItemKind::Folder)
                            && !view.is_archived(&i.id)
                    })
                    .map(|i| i.id.clone())
                    .collect();
                live.sort();
                arch.sort();
                folders.sort();
                folders.extend(
                    view.spaces
                        .iter()
                        .flat_map(|s| [s.today.clone(), s.pinned.clone()]),
                );
                let pick = |v: &Vec<String>, rng: &mut Dice| {
                    if v.is_empty() {
                        String::new()
                    } else {
                        v[rng.gen_range(0..v.len() as u64) as usize].clone()
                    }
                };
                let name = format!("n{seed}-{step}-{}", rng.gen_range(0..1_000_000));
                let act = rng.gen_range(0..acts);
                let item = if rng.gen_bool(0.5) {
                    pick(&live, &mut rng)
                } else {
                    pick(
                        &live
                            .iter()
                            .filter(|k| !k.starts_with("tab-0"))
                            .cloned()
                            .collect(),
                        &mut rng,
                    )
                };
                let into = pick(&folders, &mut rng);
                trail.push(format!(
                    "{} step {step} {who} action {act} {name} item {item} into {into} dice {}",
                    NOW.load(SeqCst),
                    rng.0
                ));
                let r = match act {
                    0 => w
                        .create_tab("w".into(), format!("https://{name}.test"))
                        .map(|_| ()),
                    1 => w
                        .create_folder("w".into(), name, "New".into(), into, 0, vec![])
                        .map(|_| ()),
                    2 => w
                        .create_folder("w".into(), name, "Wrap".into(), into, 0, vec![item])
                        .map(|_| ()),
                    3 | 4 => {
                        let index = rng.gen_range(0..5) as u32;
                        trail.push(format!("index {index}"));
                        w.move_item("w".into(), item, into, index, false)
                            .map(|_| ())
                    }
                    5 => w.archive_item("w".into(), item).map(|_| ()),
                    6 | 7 => {
                        let id = pick(&arch, &mut rng);
                        trail.push(format!("archive {id}"));
                        if act == 6 {
                            w.restore_item("w".into(), id, None)
                        } else {
                            w.delete_archive_item("w".into(), id)
                        }
                        .map(|_| ())
                    }
                    8 => {
                        let items = w.replica_clear_archive_preview("w".into()).unwrap();
                        if items.is_empty() {
                            continue;
                        }
                        trail.push(format!(
                            "clear {:?}",
                            items.iter().map(|i| &i.id).collect::<Vec<_>>()
                        ));
                        w.confirm_replica_clear_archive("w".into(), items)
                            .map(|_| ())
                    }
                    9 => w
                        .rename_space("w".into(), "space-b".into(), name)
                        .map(|_| ()),
                    10 => w.create_space("w".into(), "S".into(), name).map(|_| ()),
                    11 => w.rename_tab("w".into(), item, name).map(|_| ()),
                    12 => {
                        let (x, y) = (item, pick(&live, &mut rng));
                        trail.push(format!("target {y}"));
                        w.make_split("w".into(), x, y, crate::SplitSide::Right)
                            .map(|_| ())
                    }
                    14 => {
                        let report = w
                            .import_arc_sidebar(
                                "w".into(),
                                little().to_string(),
                                None,
                                None,
                                None,
                                None,
                                None,
                            )
                            .unwrap();
                        trail.push(format!("import refused {:?}", report.workspace_refusal));
                        Ok(())
                    }
                    15 => w.select_item("w".into(), item).map(|_| ()),
                    16 => {
                        let into = if rng.gen_bool(0.5) {
                            default_pinned(w)
                        } else {
                            "pin-named".into()
                        };
                        trail.push(format!("move folder to {into}"));
                        w.move_item("w".into(), "folder".into(), into, 0, false)
                            .map(|_| ())
                    }
                    _ => {
                        let s = view.spaces[rng.gen_range(0..view.spaces.len() as u64) as usize]
                            .id
                            .clone();
                        trail.push(format!("space {s}"));
                        w.show_space("w".into(), s).map(|_| ())
                    }
                };

                let now = w.store.replica_local().unwrap();
                trail.push(format!(
                    "result {r:?} created {:?}",
                    now.items
                        .keys()
                        .filter(|k| !view.items.contains_key(*k))
                        .collect::<Vec<_>>()
                ));
            }
            if std::env::var("ARARAT_RANDOM_EXPIRY").as_deref() == Ok("1") && step == 10 + seed % 15 {
                let mut ids = vec![];
                for (name, w) in [("a", &a), ("b", &peer.0)] {
                    for i in 0..3 {
                        ids.push(archived(w, &format!("https://expiry-{name}-{i}.test")));
                    }
                }
                trail.push(format!("{step} archived {ids:?}"));
                converge(&a, &mac, &group, &peer, &other);
                advance_364_days(&a, &mac, &group, &peer, &other);
                peer.0.restore_item("w".into(), ids[0].clone(), None).unwrap();
                advance(86_400_000);
                drain(&a, &mac, &group);
                peer.0.restore_item("w".into(), ids[3].clone(), None).unwrap();
                converge(&a, &mac, &group, &peer, &other);
                let removed = a.store.with_replica(|r| r.archive_removals()).unwrap();
                eprintln!("expiry seed={seed} removed={removed}");
                assert!(removed >= ids.len());
                assert!(ids.iter().all(|id| !peer.0.store.replica_local().unwrap().items.contains_key(id)));
            }
            if step == seed % 30 {
                let mut ids = tabs(&a);
                ids.sort();
                if let Some(id) = ids.first() {
                    trail.push(format!("A select {id}"));
                    let selected = a.select_item("w".into(), id.clone()).map(|_| ());
                    trail.push(format!("selection {selected:?}"));
                }
            }
            advance(61_000);
            if rng.gen_bool(0.4) {
                trail.push(format!("{step} A sync"));
                drain(&a, &mac, &group);
            }
            if rng.gen_bool(0.3) {
                trail.push(format!("{step} B sync"));
                drain(&peer.0, &other, &peer.1);
            }
            if rng.gen_bool(0.2) {
                trail.push(format!("{step} restart A"));
                a = restart(a, &dir, &mac);
            }
            if acts > 14 && rng.gen_bool(0.1) {
                trail.push(format!("{step} restart B"));
                peer.0.store.flush().unwrap();
                peer.0 = open(&dir.join("b.sqlite"), other.clone());
            }
        }
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        advance(61_000);
        assert!(collection_floor(&mac, &group) > floor);
        if seed >= 75000 {
            drain(&a, &mac, &group);
            advance(15_000);
            quiet_receive(&a, &mac, &group);
            eprintln!("quiet receives {}", ararat_core::sync::replica::UNCHANGED_RECEIVES.get());
        }
        a.create_space("w".into(), "Temporary".into(), "temporary".into()).unwrap();
        a.create_tab("w".into(), "https://temporary.test".into()).unwrap();
        advance(61_000);
        drain(&a, &mac, &group);
        let temporary = a.store.replica_local().unwrap();
        let tab = temporary.selected("w").unwrap().to_owned();
        let space = temporary.spaces.iter().find(|s| s.id == "temporary").unwrap();
        let parent = space.pinned.clone();
        let destination = temporary.spaces.iter().find(|s| s.id != space.id && s.profile == space.profile).unwrap();
        a.archive_item("w".into(), tab.clone()).unwrap();
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        a.restore_item("w".into(), tab.clone(), None).unwrap();
        a.move_item("w".into(), tab, destination.pinned.clone(), 0, false).unwrap();
        a.create_folder("w".into(), "temp-folder".into(), "Folder".into(), parent, 0, vec![]).unwrap();
        advance(61_000);
        drain(&a, &mac, &group);
        a.delete_folder("w".into(), "temp-folder".into()).unwrap();
        a.live_delete_space("w".into(), "temporary".into()).unwrap();
        reorder_and_close(&a, &mac, &group);
        let (c, third) = late_join(&a, &mac, &dir, &group, seed % 2 == 0);
        reset_absent(&a, &mac, &group, &peer, &other, Some((&c, &third)));
        same_contents(&a, &c.0);
        let kinds = ["archive", "favorites", "split", "folder", "profile"];
        SECOND_GROUP.store(true, SeqCst);
        deletion_round(kinds[(seed % 5) as usize]);
        SECOND_GROUP.store(false, SeqCst);
    }));
    if let Err(error) = result {
        eprintln!(
            "ARARAT_RANDOM_SEED={seed} ARARAT_RANDOM_COUNT=1\n{}",
            trail.join("\n")
        );
        std::panic::resume_unwind(error);
    }
}
#[test]
#[ignore]
fn clear_of_a_peer_restored_tab_shows_it_again() {
    let (a, mac, dir, group, peer, other) = pair();
    for i in 0..2 {
        a.create_tab("w".into(), format!("https://clear-{i}.test"))
            .unwrap();
    }
    let ids = tabs(&a);
    let (kept, cleared) = (ids[0].clone(), ids[1].clone());
    a.archive_item("w".into(), kept.clone()).unwrap();
    a.archive_item("w".into(), cleared.clone()).unwrap();
    advance(61_000);
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    a.restore_item("w".into(), kept.clone(), None).unwrap();
    advance(61_000);
    drain(&a, &mac, &group);
    let items = peer.0.replica_clear_archive_preview("w".into()).unwrap();
    assert!([&kept, &cleared]
        .iter()
        .all(|id| items.iter().any(|item| item.id == **id)));
    peer.0
        .confirm_replica_clear_archive("w".into(), items)
        .unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let view = peer.0.store.replica_local().unwrap();
    assert!(view.items.contains_key(&kept) && !view.is_archived(&kept));
    assert!(!view.items.contains_key(&cleared));
    drop(dir);
}

#[test]
#[ignore]
fn tabs_return_to_a_folder_wrapped_during_its_profile_move() {
    let (a, mac, dir, group, peer, other) = pair();
    import_data(&a, little());
    import(&a, 20, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    peer.0
        .create_folder(
            "w".into(),
            "outer".into(),
            "Outer".into(),
            "pin-named".into(),
            0,
            vec!["folder".into()],
        )
        .unwrap();
    advance(61_000);
    move_folder(&a, &default_pinned(&a));
    drain(&a, &mac, &group);
    converge(&a, &mac, &group, &peer, &other);
    let view = peer.0.store.replica_local().unwrap();
    for i in 0..20 {
        assert_eq!(
            view.items[&format!("tab-{i:05}")].membership.parent.as_deref(),
            Some("folder")
        );
    }
    drop(dir);
}

fn stale_edit(days: u64) {
    let (a, mac, _dir, group, peer, other) = pair();
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    a.archive_item("w".into(), "small".into()).unwrap();
    delete_during_restore(&a, &mac, &group, &peer, &other, "small".into());
    let previous = Arc::new(Mutex::new(None));
    let captured = previous.clone();
    mac.hook
        .lock()
        .unwrap()
        .replace(Box::new(move |_, url, body, status| {
            if url.ends_with("/commit") && status == 200 {
                captured.lock().unwrap().replace(body.to_vec());
            }
        }));
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    mac.hook.lock().unwrap().take();
    let signed = previous.lock().unwrap().take().unwrap();
    let b = &peer.0;
    if days == 29 {
        advance(2 * 86_400_000);
        a.create_tab("w".into(), "https://marker.test".into())
            .unwrap();
        drain(&a, &mac, &group);
        b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), false, false)
            .unwrap();
    }
    b.rename_tab("w".into(), "small".into(), "Old edit".into())
        .unwrap();
    b.store.flush().unwrap();
    assert!(b.replica_pending().unwrap().edits > 0);
    other.log.lock().unwrap().clear();
    let floor = collection_floor(&mac, &group);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.delete_archive_item("w".into(), "small".into()).unwrap();
    drain(&a, &mac, &group);
    for delta in [15, days - 15] {
        advance(delta * 86_400_000);
        drain(&a, &mac, &group);
    }
    assert!(collection_floor(&mac, &group) > floor);
    import_data(&a, little());
    assert_eq!(drain(&a, &mac, &group), 0);
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), 1, "relay");
    let replay = client
        .state_request(1, &read, client.time().unwrap(), "commit", signed)
        .unwrap();
    assert_eq!(replay.status, 409);
    let sync = || b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
    let stopped = sync();
    let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected review") };
    assert_eq!((review.edits, stopped.pending, stopped.matched), (1, 1, None));
    assert_eq!(b.replica_pending().unwrap().edits, 1);
    assert_eq!(b.store.replica_local().unwrap().items["small"].title.as_deref(), Some("Old edit"));
    b.confirm_replica_reset(review).unwrap();
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(sync().matched, Some(1));
    advance(61_000);
    assert_eq!(quiet_receive(b, &other, &peer.1).matched, Some(1));
    b.dismiss_replica_match().unwrap();
    assert_eq!(sync().matched, None);
    b.store.with_replica(|r| {
        assert!(matches!(r.notices(), [ararat_core::sync::replica::Notice::RestoreDiscarded { .. }]));
        Ok(())
    }).unwrap();
    same_workspace(b, &a);
    assert_ne!(title(b, "small").as_deref(), Some("Old edit"));
    assert!(
        !other
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|(_, _, url, _)| url.ends_with("/commit"))
    );
}

#[test]
#[ignore]
fn short_absence_before_recreation() {
    stale_edit(29);
}

#[test]
#[ignore]
fn long_absence_before_recreation() {
    stale_edit(31);
}

fn title(w: &WorkspaceStore, id: &str) -> Option<String> {
    w.store.replica_local().unwrap().items[id].title.clone()
}

fn clear_against_rename(sent: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.store.flush().unwrap();
    advance(1500);
    a.show_space("w".into(), "named".into()).unwrap();
    let mut confirmed = a.replica_clear_archive_preview("w".into()).unwrap();
    confirmed.retain(|i| i.id == "small");
    assert_eq!(confirmed.len(), 1);
    a.confirm_replica_clear_archive("w".into(), confirmed)
        .unwrap();
    a.store.flush().unwrap();
    let rename = || {
        b.rename_tab("w".into(), "small".into(), "Other".into())
            .unwrap();
        b.store.flush().unwrap();
        drain(b, &other, &peer.1);
    };
    if sent {
        let (committed, ready) = std::sync::mpsc::channel();
        let (resume, renamed) = std::sync::mpsc::channel();
        let mut resumed = Some(renamed);
        mac.hook
            .lock()
            .unwrap()
            .replace(Box::new(move |_, url, _, status| {
                if url.ends_with("/commit") && status == 200 {
                    if let Some(renamed) = resumed.take() {
                        committed.send(()).unwrap();
                        renamed.recv().unwrap();
                    }
                }
            }));
        std::thread::scope(|s| {
            let sync = s.spawn(|| drain(&a, &mac, &group));
            ready.recv().unwrap();
            drain(b, &other, &peer.1);
            assert!(b.store.replica_local().unwrap().is_archived("small"));
            advance(1500);
            rename();
            resume.send(()).unwrap();
            sync.join().unwrap();
        });
        mac.hook.lock().unwrap().take();
    } else {
        rename();
    }
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(title(&a, "small").as_deref(), Some("Other"));
    assert_eq!(title(b, "small").as_deref(), Some("Other"));
}

#[test]
#[ignore]
fn clear_keeps_a_tab_renamed_before_the_archive_is_sent() {
    clear_against_rename(false);
}

#[test]
#[ignore]
fn clear_keeps_a_tab_renamed_after_the_archive_is_sent() {
    clear_against_rename(true);
}

fn change_profiles(a: &WorkspaceStore, folder: &str) {
    let pinned = default_pinned(a);
    let mut live = a.workspace.lock().unwrap();
    let profile = live.logical_profile_id("Default");
    let mut ops = vec![];
    for item in live.items.values() {
        if item.id == folder || item.membership.parent.as_deref() == Some(folder) {
            let mut item = item.clone();
            item.profile_id = profile;
            if item.id == folder {
                item.membership.parent = Some(pinned.clone());
            }
            ops.push(Op::Put(Record::Item(item)));
        }
    }
    for op in &ops {
        live.apply(op);
    }
    a.store.write_confirmed(ops).unwrap();
}

fn departure_into_held_folder(nested: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let mut data = named(100, "pin-named", &[]);
    let second: serde_json::Value = serde_json::from_str(
        &named(500, "pin-named", &[])
            .to_string()
            .replace("\"folder\"", "\"second\"")
            .replace("tab-0", "other-0"),
    )
    .unwrap();
    let from = second["sidebar"]["containers"][1]["items"]
        .as_array()
        .unwrap();
    let start = from.iter().position(|v| v == "second").unwrap();
    let items = data["sidebar"]["containers"][1]["items"]
        .as_array_mut()
        .unwrap();
    items.extend(from[start..].iter().cloned());
    let parent = items.iter().position(|v| v == "pin-named").unwrap() + 1;
    items[parent]["childrenIds"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!("second"));
    import_data(&a, data);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    let old = b.store.replica_local().unwrap().items["folder"].profile_id;
    change_profiles(&a, "second");
    assert_eq!(drain(&a, &mac, &group), 1);
    change_profiles(&a, "folder");
    let target = if nested {
        a.create_folder(
            "w".into(),
            "nested".into(),
            "Nested".into(),
            "second".into(),
            0,
            vec![],
        )
        .unwrap();
        "nested"
    } else {
        "second"
    };
    a.move_item("w".into(), "tab-00003".into(), target.into(), 0, false)
        .unwrap();
    a.rename_space("w".into(), "space-b".into(), "Ready".into())
        .unwrap();
    assert!(drain(&a, &mac, &group) > 0);
    drain(b, &other, &peer.1);
    let view = b.store.replica_local().unwrap();
    assert!(view.spaces.iter().any(|s| s.title == "Ready"));
    assert_eq!(view.items["folder"].profile_id, old);
    assert_eq!(
        view.items["tab-00003"].membership.parent.as_deref(),
        Some("folder")
    );
    let pinned = default_pinned(&a);
    for i in 10..160 {
        a.move_item(
            "w".into(),
            format!("other-{i:05}"),
            pinned.clone(),
            0,
            false,
        )
        .unwrap();
    }
    converge(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    assert_ne!(view.items["folder"].profile_id, old);
    assert_eq!(
        view.items["tab-00003"].membership.parent.as_deref(),
        Some(target)
    );
}

#[test]
#[ignore]
fn departure_into_a_held_folder_keeps_the_source_waiting() {
    departure_into_held_folder(false);
}

#[test]
#[ignore]
fn departure_into_a_new_folder_inside_a_held_folder_keeps_the_source_waiting() {
    departure_into_held_folder(true);
}

#[test]
#[ignore]
fn reimport_while_held_shows_a_concurrent_rename_on_both_macs() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    import_data(&a, little());
    import(&a, 500, "pin-named");
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    hold(&a, &mac, &group);
    a.archive_item("w".into(), "small".into()).unwrap();
    a.delete_archive_item("w".into(), "small".into()).unwrap();
    import_data(&a, little());
    b.rename_tab("w".into(), "small".into(), "Other".into())
        .unwrap();
    b.store.flush().unwrap();
    drain(b, &other, &peer.1);
    for _ in 0..2 {
        assert_eq!(drain(&a, &mac, &group), 1);
        drain(b, &other, &peer.1);
    }
    assert_eq!(title(b, "small").as_deref(), Some("Other"));
    assert_eq!(title(&a, "small").as_deref(), Some("Other"));
}

#[test]
#[ignore]
fn import_accepts_a_profile_change_beside_a_large_reorder() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let put = |data: &mut serde_json::Value, parent: &str| {
        let items = data["sidebar"]["containers"][1]["items"]
            .as_array_mut()
            .unwrap();
        let at = items.iter().position(|v| v == parent).unwrap() + 1;
        items[at]["childrenIds"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!("moving"));
        items.extend([
            serde_json::json!("moving"),
            serde_json::json!({"id":"moving","parentID":parent,"childrenIds":[],
                "data":{"tab":{"savedURL":"https://moving.test","savedTitle":"Moving"}}}),
        ]);
    };
    let mut data = named(498, "pin-named", &[]);
    put(&mut data, "pin-default");
    import_data(&a, data);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    let added = [insert_tab(&a, 7), insert_tab(b, 7)];
    for _ in 0..2 {
        drain(&a, &mac, &group);
        drain(b, &other, &peer.1);
    }
    let mut data = named(599, "pin-named", &added);
    put(&mut data, "folder");
    import_data(&a, data);
    converge(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    assert_eq!(view.items["moving"].membership.parent.as_deref(), Some("folder"));
    assert_eq!(view.children("folder").len(), 602);
}

#[test]
#[ignore]
fn clear_after_held_folder_waits_for_relay() {
    let (a, mac, _, group, peer, other) = pair();
    import(&a, 440, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    a.archive_item("w".into(), "tab-00003".into()).unwrap();
    drain(&a, &mac, &group);
    hold(&a, &mac, &group);
    let list = a.replica_clear_archive_preview("w".into()).unwrap();
    assert_eq!(list.len(), 1);
    a.confirm_replica_clear_archive("w".into(), list).unwrap();
    assert_eq!(drain(&a, &mac, &group), 2);
    let schedule = || a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
    assert_eq!(schedule(), None);
    let view = a.store.replica_local().unwrap();
    let pinned = &view.spaces.iter().find(|s| s.id == "default").unwrap().pinned;
    for i in 10..90 {
        a.move_item("w".into(), format!("tab-{i:05}"), pinned.clone(), 0, false).unwrap();
    }
    mac.slot_limit.store(3, SeqCst);
    let run = || a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    for _ in 0..10 {
        advance(schedule().unwrap() * 1000);
        let cycle = run();
        if let SyncReplicaProgress::Wait { retry_at_seconds, .. } = cycle.progress {
            if cycle.pending == 1 {
                assert!(schedule().is_some());
                NOW.store(retry_at_seconds * 1000, SeqCst);
                assert_eq!(run().pending, 0);
                return;
            }
            NOW.store(retry_at_seconds * 1000, SeqCst);
        }
    }
    panic!("Clear Archive never reached the relay wait");
}

#[test]
#[ignore]
fn idle_poll_keeps_held_rows() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 500, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    hold(&a, &mac, &group);
    for (id, parent) in [("outer", "folder"), ("inner", "outer")] {
        a.create_folder("w".into(), id.into(), id.into(), parent.into(), 0, vec![]).unwrap();
    }
    assert_eq!(drain(&a, &mac, &group), 3);
    let db = rusqlite::Connection::open(dir.join("a.sqlite")).unwrap();
    let rows = || {
        db.prepare("SELECT k FROM sync_rows").unwrap()
            .query_map([], |r| r.get::<_, Vec<u8>>(0)).unwrap()
            .map(Result::unwrap).collect::<std::collections::BTreeSet<_>>()
    };
    let before = rows();
    advance(301_000);
    assert_eq!(drain(&a, &mac, &group), 3);
    assert_eq!(before.symmetric_difference(&rows()).count(), 0);
    for i in 0..120 {
        let id = format!("tab-{i:05}");
        a.archive_item("w".into(), id.clone()).unwrap();
        a.delete_archive_item("w".into(), id).unwrap();
    }
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(order(&a), order(&peer.0));
}

#[test]
#[ignore]
fn flush_sends_an_edit_behind_a_held_folder() {
    let (a, mac, _dir, group, peer, other) = pair();
    import(&a, 440, "pin-named");
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    let keys = group.credential_bytes().unwrap();
    let schedule = |resumed| a.schedule_replica(keys.clone(), mac.clone(), resumed).unwrap();
    schedule(true);
    hold(&a, &mac, &group);
    assert_eq!(schedule(false), None);
    advance(61_000);
    a.rename_space("w".into(), "space-b".into(), "Free".into()).unwrap();
    assert_eq!(schedule(false), Some(3));
    let cycle = a.run_replica_sync(keys.clone(), mac.clone(), false, true).unwrap();
    assert_eq!(cycle.pending, 1);
    assert_eq!(schedule(false), None);
}

#[test]
#[ignore]
fn import_counts_remaining_items_across_commits() {
    let (a, mac, _dir, group, _peer, _other) = pair();
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    import(&a, 5000, "pin-named");
    let initial = a.replica_pending().unwrap();
    assert_eq!(initial.edits, 1);
    assert!(initial.items >= 5000);
    let mut remaining = vec![initial.items];
    let mut delay = a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
    for _ in 0..60 {
        let Some(seconds) = delay else { break };
        advance(seconds * 1000);
        let cycle = a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
        let reread = a.replica_pending().unwrap();
        assert_eq!((cycle.pending, cycle.pending_items, cycle.sealed), (reread.edits, reread.items, reread.sealed));
        assert!(reread.items <= *remaining.last().unwrap());
        if reread.items != *remaining.last().unwrap() {
            remaining.push(reread.items);
        }
        delay = match cycle.progress {
            SyncReplicaProgress::Wait { retry_at_seconds, relay_now_seconds } =>
                Some(retry_at_seconds.saturating_sub(relay_now_seconds)),
            SyncReplicaProgress::Current => a.schedule_replica(keys.clone(), mac.clone(), false).unwrap(),
            _ => panic!(),
        };
    }
    assert!(remaining.len() > 2, "{remaining:?}");
    assert_eq!(remaining.last(), Some(&0));
    assert_eq!(a.replica_pending().unwrap().edits, 0);
}

fn quiet_receive(w: &WorkspaceStore, m: &Arc<Mac>, group: &SyncGroupAction) -> SyncReplicaCycle {
    use ararat_core::sync::replica::UNCHANGED_RECEIVES;
    let before = UNCHANGED_RECEIVES.get();
    let cycle = w.run_replica_sync(group.credential_bytes().unwrap(), m.clone(), false, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(!cycle.installed);
    assert_eq!((cycle.pending, cycle.pending_items, cycle.sealed), (0, 0, 0));
    assert!(cycle.limit.is_none());
    assert_eq!(UNCHANGED_RECEIVES.get(), before + 1);
    cycle
}

#[test]
#[ignore]
fn quiet_receive_rechecks_local_edits_and_reuses_the_page() {
    use ararat_core::sync::replica::UNCHANGED_RECEIVES;
    let (a, mac, _dir, group, peer, other) = pair();
    a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), true).unwrap();
    advance(15_000);
    drain(&a, &mac, &group);
    advance(61_000);
    quiet_receive(&a, &mac, &group);
    let prior = UNCHANGED_RECEIVES.get();
    let start = mac.log.lock().unwrap().len();
    let local = a.clone();
    let shown = !a.workspace.lock().unwrap().settings.tooltips_shown;
    let mut once = true;
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/page") && std::mem::take(&mut once) {
            local.set_tooltips_shown("w".into(), shown).unwrap();
        }
    }));
    a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    mac.hook.lock().unwrap().take();
    assert_eq!(mac.log.lock().unwrap()[start..].iter().filter(|r| r.2.ends_with("/page")).count(), 1);
    assert_eq!(UNCHANGED_RECEIVES.get(), prior);
    assert_eq!(a.store.replica_local().unwrap().settings.tooltips_shown, shown);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    advance(61_000);
    let start = mac.log.lock().unwrap().len();
    let local = a.clone();
    let mut once = true;
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/page") && std::mem::take(&mut once) {
            local.create_tab("w".into(), "https://local.test".into()).unwrap();
        }
    }));
    let cycle = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false).unwrap();
    mac.hook.lock().unwrap().take();
    assert_eq!(mac.log.lock().unwrap()[start..].iter().filter(|r| r.2.ends_with("/page")).count(), 1);
    assert_eq!(UNCHANGED_RECEIVES.get(), prior);
    assert!(cycle.pending > 0 || matches!(cycle.progress, SyncReplicaProgress::Current));
    assert!(a.store.replica_local().unwrap().items.values().any(|i| {
        matches!(&i.kind, ararat_core::model::ItemKind::Tab { url, .. } if url.starts_with("https://local.test"))
    }));
    advance(61_000);
    drain(&a, &mac, &group);
    let start = other.log.lock().unwrap().len();
    let cycle = peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
    assert!(cycle.installed);
    assert_eq!(UNCHANGED_RECEIVES.get(), prior);
    assert_eq!(other.log.lock().unwrap()[start..].iter().filter(|r| r.2.ends_with("/page")).count(), 1);
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn quiet_receive_defers_archive_expiry_until_ack() {
    let (a, mac, _dir, group, peer, other) = pair();
    let id = archived(&a, "https://expiry.test");
    converge(&a, &mac, &group, &peer, &other);
    let view = a.store.replica_local().unwrap();
    let deadline = a.store.with_replica(|r| r.archive_retention(&view, NOW.load(SeqCst))).unwrap().deadlines[&id];
    advance_364_days(&a, &mac, &group, &peer, &other);
    NOW.store(deadline - 60_000, SeqCst);
    drain(&a, &mac, &group);
    advance(61_000);
    for _ in 0..3 {
        quiet_receive(&a, &mac, &group);
        advance(15_000);
    }
    assert!(a.store.replica_local().unwrap().items.contains_key(&id));
    drain(&a, &mac, &group);
    assert!(!a.store.replica_local().unwrap().items.contains_key(&id));
    assert_eq!(a.store.with_replica(|r| r.archive_removals()).unwrap(), 1);
}

#[test]
#[ignore]
fn expiry_resumes_after_restart_without_counting_the_first_batch_twice() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 129, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    for i in 0..129 {
        a.archive_item("w".into(), format!("tab-{i:05}")).unwrap();
    }
    converge(&a, &mac, &group, &peer, &other);
    advance_364_days(&a, &mac, &group, &peer, &other);
    advance(86_400_000);
    let mut slots = 0;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/slot") { slots += 1; }
        slots == 2
    }));
    let _ = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false);
    mac.before.lock().unwrap().take();
    assert_eq!(a.store.with_replica(|r| r.archive_removals()).unwrap(), 128);
    let a = restart(a, &dir, &mac);
    advance(301_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        assert_eq!(w.store.with_replica(|r| r.archive_removals()).unwrap(), 129);
        assert!(!w.store.replica_local().unwrap().items.keys().any(|id| id.starts_with("tab-")));
    }
}

#[test]
#[ignore]
fn quiet_receive_after_dismissing_a_restore_reloads_once() {
    use ararat_core::sync::replica::FULL_RECEIVES;
    let (a, mac, _dir, group, peer, other) = pair();
    lose_restore(&a, &mac, &group, &peer, &other);
    let (store, g, _) = &peer;
    advance(61_000);
    let full = store.run_replica_sync(g.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
    let shown = store.replica_restore_notice().unwrap().unwrap();
    let quiet = quiet_receive(store, &other, g);
    assert_eq!((quiet.pending, quiet.pending_items, quiet.sealed), (full.pending, full.pending_items, full.sealed));
    assert!(full.limit.is_none());
    assert_eq!((quiet.matched, quiet.devices, quiet.group), (full.matched, full.devices, full.group));
    let counts = store.replica_pending().unwrap();
    assert_eq!((counts.edits, counts.items, counts.sealed), (0, 0, 0));
    let again = store.replica_restore_notice().unwrap().unwrap();
    assert_eq!((shown.first, shown.count, shown.url), (again.first, again.count, again.url));
    assert!(store.dismiss_replica_restores(shown.first, shown.count).unwrap().is_none());
    let before = FULL_RECEIVES.get();
    let first = store.run_replica_sync(g.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
    assert!(matches!(first.progress, SyncReplicaProgress::Current));
    assert_eq!(FULL_RECEIVES.get(), before + 1);
    quiet_receive(store, &other, g);
    assert!(store.replica_restore_notice().unwrap().is_none());
}

#[test]
#[ignore]
fn quiet_receive_preserves_offline_and_daily_page_limit() {
    use ararat_core::sync::replica::FULL_RECEIVES;
    let (a, mac, _dir, group, _peer, _other) = pair();
    advance(61_000);
    quiet_receive(&a, &mac, &group);
    let before = FULL_RECEIVES.get();
    let poll = |periodic| a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), periodic, false);
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/page")));
    for _ in 0..2 {
        assert!(matches!(poll(false), Err(CoreError::Sync { kind: crate::SyncFailureKind::TemporaryNetwork, .. })));
        advance(15_000);
    }
    mac.before.lock().unwrap().take();
    quiet_receive(&a, &mac, &group);
    *mac.reply.lock().unwrap() = Some(Box::new(|request| {
        assert!(request.url.ends_with("/page"));
        (429, Value::Null)
    }));
    let wait = poll(false).unwrap();
    mac.reply.lock().unwrap().take();
    assert_eq!(FULL_RECEIVES.get(), before);
    let retry = |cycle: SyncReplicaCycle| {
        let SyncReplicaProgress::Wait { retry_at_seconds, relay_now_seconds } = cycle.progress else { panic!() };
        assert!(matches!(cycle.limit, Some(SyncSendLimit::Pages { reset }) if reset == retry_at_seconds));
        assert_eq!((cycle.pending, cycle.pending_items, cycle.sealed), (0, 0, 0));
        (retry_at_seconds, relay_now_seconds)
    };
    assert_eq!(retry(wait), retry(poll(true).unwrap()));
    assert_eq!(FULL_RECEIVES.get(), before + 1);
}

#[test]
#[ignore]
fn second_writer_advancing_during_page_does_not_fork() {
    let (a, mac, dir, group, peer, other) = pair();
    advance(61_000);
    quiet_receive(&a, &mac, &group);
    let second = open(&dir.join("a.sqlite"), mac.clone());
    let (b, bg) = (peer.0.clone(), peer.1.clone());
    let (g, m) = (group.clone(), mac.clone());
    let mut once = true;
    advance(61_000);
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/page") && std::mem::take(&mut once) {
            b.create_tab("w".into(), "https://second-writer.test".into()).unwrap();
            advance(61_000);
            drain(&b, &other, &bg);
            let received = second.run_replica_sync(g.credential_bytes().unwrap(), m.clone(), false, false).unwrap();
            assert!(received.installed);
        }
    }));
    let poll = || a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false);
    let during = poll();
    mac.hook.lock().unwrap().take();
    advance(61_000);
    let after = poll();
    let stopped = a.store.with_replica(|r| Ok((r.forked(), r.review().is_some()))).unwrap();
    assert_eq!(stopped, (false, false));
    assert!(matches!(during.unwrap().progress, SyncReplicaProgress::Current));
    assert!(matches!(after.unwrap().progress, SyncReplicaProgress::Current));
    same_workspace(&a, &peer.0);
}

fn reorder_and_close(a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction) {
    a.create_space("w".into(), "Order".into(), "order".into()).unwrap();
    for n in 0..3 {
        a.create_tab("w".into(), format!("https://order.test/{n}")).unwrap();
    }
    advance(61_000);
    assert_eq!(drain(a, mac, group), 0);
    let view = a.store.replica_local().unwrap();
    let tab = view.selected("w").unwrap().to_owned();
    let item = &view.items[&tab];
    let parent = item.membership.parent.clone().unwrap().to_string();
    for index in 0..3 {
        a.move_item("w".into(), tab.clone(), parent.clone(), index, false).unwrap();
        if a.workspace.lock().unwrap().items[&tab].membership.order != item.membership.order { break; }
    }
    assert_ne!(a.workspace.lock().unwrap().items[&tab].membership.order, item.membership.order);
    advance(61_000);
    assert_eq!(drain(a, mac, group), 0);
    a.archive_item("w".into(), tab).unwrap();
    advance(61_000);
    assert_eq!(drain(a, mac, group), 0);
}

fn reset_absent(a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction,
    peer: &AdmittedPeer, other: &Arc<Mac>, third: Option<(&AdmittedPeer, &Arc<Mac>)>) {
    let b = &peer.0;
    b.create_tab("w".into(), "https://offline.test/".into()).unwrap();
    b.store.flush().unwrap();
    for days in [15, 16] {
        advance(days * 86_400_000);
        assert_eq!(drain(a, mac, group), 0);
        if let Some((c, platform)) = third { assert_eq!(drain(&c.0, platform, &c.1), 0); }
    }
    let stopped = b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
    let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected reset") };
    b.confirm_replica_reset(review).unwrap();
    assert_eq!(drain(b, other, &peer.1), 0);
    same_contents(a, b);
}

#[test]
#[ignore]
fn reset_after_reordered_tab_closes() {
    let (a, mac, _, group, peer, other) = pair();
    reorder_and_close(&a, &mac, &group);
    reset_absent(&a, &mac, &group, &peer, &other, None);
}

fn late_join(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, dir: &std::path::Path, group: &Arc<SyncGroupAction>,
    recreate: bool) -> (AdmittedPeer, Arc<Mac>) {
    let pinned = a.store.replica_local().unwrap().spaces.into_iter().find(|s| s.id == "home").unwrap().pinned;
    let folder = || a.create_folder("w".into(), "reused".into(), "Reused".into(), pinned.clone(), 0, vec![]).unwrap();
    if recreate {
        folder();
        advance(61_000);
        assert_eq!(drain(a, mac, group), 0);
        a.delete_folder("w".into(), "reused".into()).unwrap();
        advance(61_000);
        assert_eq!(drain(a, mac, group), 0);
    }
    let (c, third) = second(dir, "late");
    let joined = admit(a, mac, group, &c, &third, dir.join("before-late").display().to_string());
    if recreate {
        folder();
        advance(61_000);
        assert_eq!(drain(a, mac, group), 0);
    }
    let ranges = Arc::new(Mutex::new(vec![]));
    let reads = ranges.clone();
    *third.hook.lock().unwrap() = Some(Box::new(move |_, url, body, _| {
        if url.ends_with("/page")
            && let Some([after, size, _]) = decode(body, LOG_LIMIT).unwrap().as_array().map(Vec::as_slice)
            && after.is_integer()
            && *size != uint(1)
        {
            reads.lock().unwrap().push(encode(after));
        }
    }));
    let preview = |choices| joined.1.join_replica_preview(c.clone(), joined.2.clone(), choices, third.clone()).unwrap();
    let first = preview("{}".into());
    assert_eq!(ranges.lock().unwrap().len(), usize::from(recreate));
    let requests = third.log.lock().unwrap().len();
    if !first.readiness {
        approve_profiles(&first, |answers| Ok(preview(answers.clone()))).unwrap();
    }
    preview("{}".into());
    assert_eq!(third.log.lock().unwrap().len(), requests);
    install(&joined, &third).unwrap();
    let ranges = ranges.lock().unwrap().clone();
    assert_eq!(ranges.len(), ranges.iter().collect::<std::collections::BTreeSet<_>>().len());
    third.hook.lock().unwrap().take();
    assert_eq!(drain(&c, &third, &joined.1), 0);
    assert_eq!(drain(a, mac, group), 0);
    same_contents(a, &c);
    (joined, third)
}

#[test]
#[ignore]
fn join_after_reordered_tab_closes() {
    let (a, mac, dir, group) = creator();
    reorder_and_close(&a, &mac, &group);
    let (b, other) = second(&dir, "retry");
    let invite = |name| admit(&a, &mac, &group, &b, &other, dir.join(name).display().to_string());
    let first = invite("before-first");
    *other.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/page")));
    install(&first, &other).unwrap_err();
    other.before.lock().unwrap().take();
    b.cancel_replica_pairing(None, Some(first.1.credential_bytes().unwrap())).unwrap();
    let again = invite("before-second");
    install(&again, &other).unwrap();
    assert_eq!(drain(&b, &other, &again.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    same_contents(&a, &b);
}

#[test]
#[ignore]
fn late_join_with_two_shared_profiles() {
    let (a, mac, dir, group) = creator();
    let ops = vec![
        Op::Put(Record::ProfileName {
            directory: "Profile 2".into(),
            value: ProfileName { name: "Work".into(), user_renamed: false },
        }),
        Op::Put(Record::ProfileBinding {
            directory: "Profile 2".into(),
            profile_id: ProfileId([1; 16]),
        }),
    ];
    a.store.write_confirmed(ops.clone()).unwrap();
    for op in ops { a.workspace.lock().unwrap().apply(&op); }
    a.create_space_in_profile("w".into(), "Work".into(), "work".into(), "Profile 2".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    late_join(&a, &mac, &dir, &group, false);
}

#[test]
#[ignore]
fn join_after_recreation_during_admission() {
    let (a, mac, dir, group, _peer, _other) = pair();
    late_join(&a, &mac, &dir, &group, true);
}

#[test]
#[ignore]
fn join_after_one_commit() {
    let (a, mac, dir, group) = creator();
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    late_join(&a, &mac, &dir, &group, false);
}

#[test]
#[ignore]
fn join_after_profile_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    a.create_space_in_profile("w".into(), "Temporary".into(), "temporary".into(), "Profile 2".into()).unwrap();
    a.show_space("w".into(), "temporary".into()).unwrap();
    a.create_tab("w".into(), "https://temporary.test".into()).unwrap();
    drain(&a, &mac, &group);
    a.live_delete_space("w".into(), "temporary".into()).unwrap();
    let preview = a.preview_profile_deletion("Profile 2".into()).unwrap();
    a.begin_profile_deletion(preview).unwrap();
    a.finish_profile_deletion("Profile 2".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let (c, third) = late_join(&a, &mac, &dir, &group, false);
    reset_absent(&a, &mac, &group, &peer, &other, Some((&c, &third)));
    same_contents(&a, &c.0);
}

pub(super) fn relay_head(mac: &Arc<Mac>, group: &SyncGroupAction) -> (u64, Value) {
    let platform = Platform(mac.clone());
    let client = group.client(&platform).unwrap();
    let read = epoch_key(&group.secrets.content, group.epoch.group(), group.epoch_number(), "relay");
    let response = client
        .state_request(
            group.epoch_number(),
            &read,
            client.time().unwrap(),
            "page",
            encode(&array([Value::Text("start".into())])),
        )
        .unwrap();
    assert_eq!(response.status, 200);
    let value = decode(&response.body, 2 * LOG_LIMIT).unwrap();
    let manifest = value.as_array().unwrap()[0].as_array().unwrap()[0]
        .as_array()
        .unwrap();
    (
        manifest[1].as_integer().unwrap().try_into().unwrap(),
        manifest[3].clone(),
    )
}

fn deletion_round(kind: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    let join = |name: &str| {
        let (w, m) = second(&dir, name);
        let j = admit(
            &a,
            &mac,
            &group,
            &w,
            &m,
            dir.join(format!("before-{name}")).display().to_string(),
        );
        install(&j, &m).unwrap();
        (j, m)
    };
    let (normal, holder) = join("holder");
    let h = &normal.0;
    let b = &peer.0;
    let sync = || {
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        assert_eq!(drain(h, &holder, &normal.1), 0);
    };
    sync();
    drain(b, &other, &peer.1);
    let offline = |w: &WorkspaceStore| {
        w.create_tab("w".into(), "https://offline.test".into()).unwrap();
        w.store.flush().unwrap();
    };
    let reset = |j: &AdmittedPeer, m: &Arc<Mac>| {
        let w = &j.0;
        let stopped = w
            .run_replica_sync(j.1.credential_bytes().unwrap(), m.clone(), true, false)
            .unwrap();
        let SyncReplicaProgress::Review { review } = stopped.progress else {
            panic!("expected review")
        };
        w.confirm_replica_reset(review).unwrap();
        assert_eq!(drain(w, m, &j.1), 0);
    };
    offline(b);
    for days in [15, 16] {
        advance(days * 86_400_000);
        sync();
    }
    if kind == "profile" {
        a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()])
            .unwrap();
        a.create_space_in_profile("w".into(), "Tmp".into(), "tmp".into(), "Profile 2".into())
            .unwrap();
        a.show_space("w".into(), "tmp".into()).unwrap();
    } else {
        a.create_space("w".into(), "Tmp".into(), "tmp".into()).unwrap();
    }
    let mut ids = vec![];
    for n in 0..2 {
        a.create_tab("w".into(), format!("https://probe.test/{n}"))
            .unwrap();
        ids.push(a.store.replica_local().unwrap().selected("w").unwrap().to_owned());
    }
    let v = a.store.replica_local().unwrap();
    let first = ids[0].clone();
    let space = v.spaces.iter().find(|s| s.id == "tmp").unwrap();
    match kind {
        "archive" => {
            a.archive_item("w".into(), ids[0].clone()).unwrap();
        }
        "favorites" => {
            a.move_item(
                "w".into(),
                ids[0].clone(),
                space.favorites.clone().unwrap(),
                0,
                false,
            )
            .unwrap();
        }
        "split" => {
            ids[0] = a
                .add_split_pane("w".into(), ids[0].clone(), crate::SplitSide::Right)
                .unwrap()
                .split;
        }
        "folder" => {
            a.move_item("w".into(), ids[0].clone(), space.pinned.clone(), 0, false)
                .unwrap();
            a.create_folder(
                "w".into(),
                "outer".into(),
                "Outer".into(),
                space.pinned.clone(),
                0,
                vec![ids[0].clone()],
            )
            .unwrap();
            a.create_folder(
                "w".into(),
                "inner".into(),
                "Inner".into(),
                "outer".into(),
                0,
                vec![ids[0].clone()],
            )
            .unwrap();
        }
        _ => {}
    }
    sync();
    if kind == "folder" {
        a.delete_folder("w".into(), "outer".into()).unwrap();
        sync();
    }
    a.live_delete_space("w".into(), "tmp".into()).unwrap();
    if kind == "profile" {
        a.begin_profile_deletion(a.preview_profile_deletion("Profile 2".into()).unwrap())
            .unwrap();
        a.finish_profile_deletion("Profile 2".into()).unwrap();
        let local = h.store.replica_local().unwrap();
        let directory = local.spaces.iter().find(|s| s.id == "tmp").unwrap().profile.directory().to_owned();
        let profile = crate::Profile::Named(directory.clone());
        let destination = crate::Destination::LittleWindow(profile.clone());
        h.add_rule("w".into(), crate::Rule {
            id: "offline-rule".into(),
            conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: "probe.test".into() }],
            destination: destination.clone(),
            profile,
        }).unwrap();
        h.set_default_destination("w".into(), destination).unwrap();
        h.create_space_in_profile("w".into(), "Offline".into(), "offline-space".into(), directory).unwrap();
        h.show_space("w".into(), "offline-space".into()).unwrap();
        h.create_tab("w".into(), "https://offline-space.test".into()).unwrap();
        advance(61_000);
        assert_eq!(drain(h, &holder, &normal.1), 0);
    }
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    if kind == "profile" {
        let raw = a.store.with_replica(|r| Ok(r.state().winners())).unwrap();
        for (kind, id) in [("routing_rule", "offline-rule"), ("space", "offline-space")] {
            assert!(raw.iter().any(|(k, e)| k.kind == kind && k.id == id && e.operation.body.is_some()));
        }
    }
    let (revision, root) = relay_head(&mac, &group);
    assert!(collection_floor(&mac, &group) < revision);
    let (early, third) = join("early");
    reset(&peer, &other);
    assert_eq!(relay_head(&mac, &group).1, root);
    assert!(collection_floor(&mac, &group) < revision);
    offline(h);
    let active = || {
        assert_eq!(drain(&a, &mac, &group), 0);
        assert_eq!(drain(&early.0, &third, &early.1), 0);
        assert_eq!(drain(b, &other, &peer.1), 0);
    };
    active();
    for days in [15, 16] {
        advance(days * 86_400_000);
        active();
    }
    advance(61_000);
    active();
    assert!(collection_floor(&mac, &group) >= revision);
    let (_, root) = relay_head(&mac, &group);
    let (late, fourth) = join("late");
    reset(&normal, &holder);
    assert_eq!(relay_head(&mac, &group).1, root);
    let c = &late.0;
    let settle = || {
        advance(61_000);
        assert_eq!(drain(c, &fourth, &late.1), 0);
        active();
        assert_eq!(drain(h, &holder, &normal.1), 0);
        assert_eq!(drain(c, &fourth, &late.1), 0);
        for w in [h, b, &early.0, c] {
            same_contents(&a, w);
        }
    };
    settle();
    if kind == "profile" {
        use crate::{Destination, Profile, SpaceTarget};
        let peers = [(&a, "a", &mac), (h, "holder", &holder), (b, "b", &other),
            (&early.0, "early", &third), (c, "late", &fourth)];
        let check = |w: &WorkspaceStore, expected: &Destination| {
            assert_eq!(&w.routing().default, expected);
            let decision = w.route("https://probe.test/".into());
            assert_eq!(decision.rule_id, None);
            assert_eq!(&decision.destination, expected);
        };
        assert!(h.store.replica_local().unwrap().routing_rules.contains_key("offline-rule"));
        let routes = |w: &WorkspaceStore| w.store.with_replica(|r| Ok(r.state().winners()
            .into_iter().filter(|(k, _)| matches!(k.kind.as_str(), "routing_default" | "routing_rule"))
            .collect::<Vec<_>>())).unwrap();
        let original = routes(&a);
        assert!(original.iter().any(|(k, e)| k.kind == "routing_default" && e.operation.body.is_some()));
        for (w, name, m) in peers {
            let expected = Destination::LittleWindow(Profile::Default);
            check(w, &expected);
            w.store.flush().unwrap();
            check(&open(&dir.join(format!("{name}.sqlite")), m.clone()), &expected);
            assert_eq!(routes(w), original);
            assert_eq!(w.replica_pending().unwrap().edits, 0);
        }
        let chosen = Destination::Space(SpaceTarget::Space("home".into()));
        c.set_default_destination("w".into(), chosen.clone()).unwrap();
        settle();
        for (w, _, _) in peers {
            check(w, &chosen);
        }
        for id in ["first", "second"] {
            h.add_rule("w".into(), crate::Rule {
                id: id.into(),
                conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: id.into() }],
                destination: Destination::Space(SpaceTarget::MostRecent),
                profile: Profile::Default,
            }).unwrap();
        }
        h.move_rule("w".into(), "first".into(), 1).unwrap();
        sync();
        settle();
        for (w, _, _) in peers {
            let ids = w.routing().rules.into_iter().map(|rule| rule.id).collect::<Vec<_>>();
            assert_eq!(ids, ["second", "first"]);
        }
    }
    let home = a
        .store
        .replica_local()
        .unwrap()
        .spaces
        .into_iter()
        .find(|s| s.id == "home")
        .unwrap();
    for (w, id) in [(&a, &ids[0]), (c, &ids[1])] {
        w.restore_item(
            "w".into(),
            id.clone(),
            (kind == "profile").then(|| "Default".into()),
        )
        .unwrap();
        w.move_item("w".into(), id.clone(), home.pinned.clone(), 0, false)
            .unwrap();
        let tab = if kind == "split" && id == &ids[0] {
            first.clone()
        } else {
            id.clone()
        };
        w.rename_tab("w".into(), tab, "Restored".into()).unwrap();
        settle();
    }
}

#[test]
#[ignore]
fn join_after_offline_routes_and_space_outlive_their_profile() {
    deletion_round("profile");
}

#[test]
#[ignore]
fn pending_space_rename_meets_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    a.create_space_in_profile("w".into(), "Work".into(), "work".into(), "Profile 2".into()).unwrap();
    a.show_space("w".into(), "work".into()).unwrap();
    a.create_tab("w".into(), "https://pin.test/".into()).unwrap();
    let view = a.store.replica_local().unwrap();
    let pin = view.spaces.iter().find(|s| s.id == "work").unwrap().pinned.clone();
    let tab = view.selected("w").unwrap().to_owned();
    a.move_item("w".into(), tab.clone(), pin.clone(), 0, false).unwrap();
    a.create_folder("w".into(), "docs".into(), "Docs".into(), pin.clone(), 0, vec![tab]).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    b.rename_space("w".into(), "work".into(), "Mine".into()).unwrap();
    b.store.flush().unwrap();
    a.live_delete_space("w".into(), "work".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(b.replica_pending().unwrap().edits, 1);
    let pending = b.store.replica_local().unwrap();
    assert_eq!(pending.spaces.iter().find(|s| s.id == "work").unwrap().title, "Mine");
    assert_eq!(pending.items["docs"].membership.parent.as_ref(), Some(&pin));
    assert_eq!(drain(b, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    let joined = b.store.replica_local().unwrap();
    assert!(!joined.spaces.iter().any(|s| s.id == "work"));
    assert!(joined.is_archived("docs"));
    let placement = &joined.items["docs"].membership;
    assert_eq!(placement.parent.as_ref(), Some(&pin));
    late_join(&a, &mac, &dir, &group, false);
}
