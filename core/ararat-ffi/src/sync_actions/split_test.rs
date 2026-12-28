use super::*;

#[path = "../../../ararat-core/tests/sync_support/activity.rs"]
mod activity;

#[path = "open_page_test.rs"]
mod open_page;

#[path = "empty_split_test.rs"]
mod empty_split;

#[path = "split_parts_test.rs"]
mod split_parts;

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
    let before = a.store.replica_local().unwrap();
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
    assert_eq!(a.store.replica_local().unwrap().items, before.items);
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
    a.store.replica_local().unwrap().check_tree().unwrap();
}

thread_local! {
    static RANDOM_PACE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn random_pace(seed: u64) {
    let paced = match std::env::var("ARARAT_PACE").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        Err(std::env::VarError::NotPresent) => seed & 2 != 0,
        _ => panic!("ARARAT_PACE must be 0 or 1"),
    };
    RANDOM_PACE.set(Some(paced));
    eprintln!("seed={seed} pace={paced}");
}

pub(super) fn drain(w: &WorkspaceStore, m: &Arc<Mac>, g: &SyncGroupAction) -> u64 {
    if RANDOM_PACE.get() == Some(true) {
        w.schedule_replica(g.credential_bytes().unwrap(), m.clone(), false).unwrap();
    }
    for _ in 0..50 {
        let c = w
            .run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true, false)
            .unwrap();
        match c.progress {
            SyncReplicaProgress::Current => {
                use ararat_core::sync::replica::Limit;
                assert!(
                    !w.store
                        .with_replica(|r| Ok(r.send_status()?.limit == Some(Limit::Validation)))
                        .unwrap(),
                    "validation hold"
                );
                no_live_item_under_a_removed_space(w);
                return c.pending as u64;
            }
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

static SPACE_ROOTS: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());

pub(super) fn no_live_item_under_a_removed_space(w: &WorkspaceStore) {
    let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    let bodies = |kind: &str| rows.iter().filter(|(key, _)| key.kind == kind)
        .filter_map(|(key, row)| Some((key.id.clone(), serde_json::from_slice::<serde_json::Value>(row.operation.body.as_deref()?).unwrap())))
        .collect::<std::collections::BTreeMap<_, _>>();
    let current: std::collections::BTreeSet<_> = bodies("space").values()
        .flat_map(|space| ["today", "pinned", "favorites"].map(|root| space[root].as_str().unwrap().to_owned())).collect();
    let mut known = SPACE_ROOTS.lock().unwrap();
    known.extend(current.iter().cloned());
    let items = bodies("item");
    for (id, item) in &items {
        let mut top = item;
        for _ in 0..=items.len() {
            if top["state"] != "live" { break; }
            let Some(parent) = top["membership"]["parent"].as_str() else { break };
            assert!(current.contains(parent) || !known.contains(parent), "live item {id} under removed Space root {parent}");
            let Some(above) = items.get(parent) else { break };
            top = above;
        }
    }
}

pub(super) fn same_contents(a: &WorkspaceStore, b: &WorkspaceStore) {
    for w in [a, b] { no_live_item_under_a_removed_space(w); }
    assert_eq!(a.routing(), b.routing());
    let projected_without_windows_selection_collapsed_state_and_move_clocks = |w: &WorkspaceStore| {
        let mut view = w.store.replica_local().unwrap();
        w.store.archive_time(&mut view, NOW.load(SeqCst)).unwrap();
        view.check_tree().unwrap();
        for space in &view.spaces {
            for root in [&space.today, &space.pinned, space.favorites.as_ref().unwrap()] {
                assert!(matches!(view.items[root].kind, ararat_core::model::ItemKind::Container));
            }
        }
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
    let (mut left, mut right) = (
        projected_without_windows_selection_collapsed_state_and_move_clocks(a),
        projected_without_windows_selection_collapsed_state_and_move_clocks(b),
    );
    let minute = |raw: &[u8]| serde_json::from_slice::<u64>(raw).unwrap();
    let now = NOW.load(SeqCst) / 60_000;
    for (w, (local, shared)) in [(a, &mut left), (b, &mut right)] {
        let frontiers = w.store.with_replica(|r| Ok(r.state().frontiers())).unwrap();
        for (key, value) in shared.iter().filter(|(key, _)| key.kind == "last_selected") {
            let shown = local.get_mut(key).unwrap();
            activity::assert_activity(key, minute(shown), minute(value), &frontiers[key], now);
            shown.clone_from(value);
        }
    }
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

pub(super) fn converge(
    a: &WorkspaceStore,
    mac: &Arc<Mac>,
    group: &SyncGroupAction,
    peer: &AdmittedPeer,
    other: &Arc<Mac>,
) {
    for _ in 0..3 {
        for (w, m, g) in [(a, mac, group), (&*peer.0, other, &*peer.1)] {
            if drain(w, m, g) != 0 {
                let delay = w.schedule_replica(g.credential_bytes().unwrap(), m.clone(), false).unwrap().unwrap();
                assert!((1..=300).contains(&delay));
                advance(delay * 1000);
                assert_eq!(drain(w, m, g), 0);
            }
        }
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
    let ops = b.workspace.lock().unwrap().clear_selection("w");
    b.store.write_confirmed(ops).unwrap();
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

/// Why each tab or folder may be gone. Built only from the edits the test runs and the workspace each Mac shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Removal { Clear, Delete, Expiry }

#[derive(Clone, Debug)]
struct Reason { mac: &'static str, step: u64, kind: Removal, knew: std::collections::BTreeMap<&'static str, u64> }

#[derive(Default)]
struct Losses {
    databases: std::collections::BTreeMap<&'static str, PathBuf>,
    step: u64,
    known: std::collections::BTreeMap<&'static str, std::collections::BTreeMap<&'static str, u64>>,
    relay: std::collections::BTreeMap<&'static str, u64>,
    reasons: std::collections::BTreeMap<String, Vec<Reason>>,
    restores: std::collections::BTreeMap<String, Vec<(&'static str, u64)>>,
    keys: Option<Arc<ararat_core::sync::crypto::item::ItemKeys>>,
    kept: std::collections::BTreeMap<Kept, usize>,
    commits: Arc<Mutex<Vec<ObservedCommit>>>,
    seen: std::collections::BTreeMap<&'static str, usize>,
    checks: std::collections::BTreeMap<(&'static str, String), ClearCheck>,
    history: std::collections::BTreeMap<String, Vec<String>>,
}

struct ObservedCommit {
    mac: &'static str,
    deleted: std::collections::BTreeMap<[u8; 32], bool>,
    splits: std::collections::BTreeMap<String, Vec<String>>,
    placements: Vec<Vec<ararat_core::sync::merge::Entry>>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kept { Local, ForeignItem, ForeignParent, SharedParentOnly }

struct ClearCheck {
    step: u64,
    seen: usize,
    path: Vec<String>,
    shared_parents: Vec<String>,
    knew: std::collections::BTreeMap<&'static str, u64>,
    edited: Option<u64>,
    reopened_or_renamed: bool,
    settled: Option<usize>,
}

impl ClearCheck {
    fn reason(&self, mac: &str, id: &str, keys: &ararat_core::sync::crypto::item::ItemKeys,
        commits: &[ObservedCommit]) -> Option<Kept> {
        let writes = &commits[self.seen..self.settled.unwrap_or(commits.len())];
        let written = |key: &String| {
            let name = keys.name("item", key);
            writes.iter().any(|c| c.mac != mac && c.deleted.contains_key(&name))
        };
        if let Some(key) = self.path.iter().find(|key| written(key)) {
            return Some(if key == id { Kept::ForeignItem } else { Kept::ForeignParent });
        }
        if self.shared_parents.iter().any(written) {
            return Some(if self.edited.is_none() { Kept::SharedParentOnly } else { Kept::ForeignParent });
        }
        self.edited.map(|_| Kept::Local)
    }

    fn other_removal(&self, mac: &str, r: &Reason) -> bool {
        (r.kind != Removal::Clear || r.mac != mac) && (r.step > self.step
            || r.mac != mac && r.kind != Removal::Expiry && self.knew.get(r.mac).is_none_or(|seen| *seen < r.step))
    }
}

fn placement_parent(e: &ararat_core::sync::merge::Entry) -> Option<String> {
    let body: serde_json::Value = serde_json::from_slice(e.operation.body.as_ref()?).unwrap();
    body["membership"]["parent"].as_str().map(String::from)
}

impl ObservedCommit {
    fn record_splits(&mut self, path: &std::path::Path, keys: &ararat_core::sync::crypto::item::ItemKeys) {
        use ararat_core::sync::merge::Entry;
        if !self.deleted.values().any(|d| *d) { return; }
        let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let mut q = db.prepare("SELECT id FROM records WHERE kind='item' AND json_type(body,'$.kind.Split') IS NOT NULL").unwrap();
        for id in q.query_map([], |r| r.get::<_, String>(0)).unwrap() {
            let id = id.unwrap();
            if self.deleted.get(&keys.name("item", &id)) == Some(&true) {
                let mut children = db.prepare("SELECT id FROM records WHERE kind='item' AND json_extract(body,'$.membership.parent')=?1").unwrap();
                let local = children.query_map([&id], |r| r.get(0)).unwrap().collect::<Result<_, _>>().unwrap();
                self.splits.insert(id, local);
            }
        }
        if self.splits.is_empty() { return; }
        let mut q = db.prepare("SELECT v FROM sync_rows WHERE instr(k,'Frontier')>0 AND instr(k,'item_place')>0").unwrap();
        let mut rows = q.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let entries: Vec<Entry> = ciborium::from_reader(row.get_ref(0).unwrap().as_blob().unwrap()).unwrap();
            if entries.iter().any(|e| e.operation.key.kind == "item_place" &&
                placement_parent(e).is_some_and(|p| self.splits.contains_key(&p))) {
                self.placements.push(entries);
            }
        }
    }
}

fn removed_empty_split(w: &WorkspaceStore, id: &str, commits: &[ObservedCommit]) -> bool {
    let Some(commit) = commits.iter().rev().find(|c| c.splits.contains_key(id)) else { return false };
    let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    let Some(parent) = rows.get(&Key::v1("item", id)).filter(|e| e.operation.verb == Verb::Delete) else { return false };
    let known = |d: ararat_core::sync::merge::Dot| d.epoch < parent.dot.epoch || d.epoch == parent.dot.epoch
        && (d.device == parent.dot.device && d.incarnation == parent.dot.incarnation && d.seq < parent.dot.seq
            || parent.dependencies.get(&(d.device, d.incarnation)).is_some_and(|seq| *seq >= d.seq));
    let shared = commit.placements.iter().filter_map(|entries| {
        let e = entries.iter().filter(|e| known(e.dot)).max_by_key(|e| (e.clock.millis, e.clock.counter, e.dot.device, e.dot.seq))?;
        (placement_parent(e).as_deref() == Some(id)).then_some(&e.operation.key.id)
    });
    for child in commit.splits[id].iter().chain(shared) {
        if !rows.get(&Key::v1("item", child)).is_some_and(|e| e.dot == parent.dot) { return false; }
    }
    !rows.values().any(|e| e.dot == parent.dot && e.operation.key.kind == "item" && placement_parent(e).as_deref() == Some(id))
}

impl Losses {
    fn observe_pair(&mut self, dir: &std::path::Path, group: &SyncGroupAction, mac: &Mac, other: &Mac) {
        self.keys = Some(Arc::new(ararat_core::sync::crypto::item::ItemKeys::new(&group.secrets.content, group.epoch.group(), 1)));
        self.observe("A", mac, dir.join("a.sqlite"));
        self.observe("B", other, dir.join("b.sqlite"));
    }

    fn observe(&self, mac: &'static str, m: &Mac, path: PathBuf) {
        let keys = self.keys.clone().unwrap();
        let commits = self.commits.clone();
        *m.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
            if url.ends_with("/commit") && status == 200 {
                let commit = decode(body, LOG_LIMIT).unwrap();
                let deleted = commit.as_array().unwrap()[1].as_array().unwrap().iter().map(|row| {
                    let header = row.as_array().unwrap()[0].as_array().unwrap()[0].as_array().unwrap();
                    (header[5].as_bytes().unwrap().as_slice().try_into().unwrap(), header[8] == Value::Bool(true))
                }).collect();
                let mut observed = ObservedCommit { mac, deleted, splits: Default::default(), placements: vec![] };
                observed.record_splits(&path, &keys);
                commits.lock().unwrap().push(observed);
            }
        }));
    }

    fn family(view: &ararat_core::model::Workspace, id: &str) -> Vec<String> {
        use ararat_core::model::ItemKind;
        Self::path(view, id).into_iter().filter(|key| key == id || view.items.get(key)
            .is_some_and(|i| matches!(i.kind, ItemKind::Folder | ItemKind::Split { .. }))).collect()
    }

    fn check_clears(&self, a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction, peer: &AdmittedPeer, other: &Arc<Mac>) {
        use std::collections::BTreeSet;
        let before = a.store.replica_local().unwrap();
        let keys = self.keys.as_ref().unwrap();
        let mut kept = BTreeSet::new();
        for ((who, id), check) in &self.checks {
            if !before.items.contains_key(id) { continue; }
            let commits = self.commits.lock().unwrap();
            assert!(check.settled.is_some());
            let reason = check.reason(who, id, keys, &commits);
            assert!(reason.is_some(),
                "{who} kept {id} after Clear {} without an edit on {:?}: {:?}", check.step, check.path, self.history.get(id));
            if Self::hidden(&before, id) {
                eprintln!("kept {id} after {who} Clear {} local {:?} reason {reason:?}", check.step, check.edited);
                kept.insert(id.clone());
            }
        }
        let mut confirmed = BTreeSet::new();
        for (w, clear) in [(peer.0.as_ref(), false), (a, true)] {
            let view = w.store.replica_local().unwrap();
            let mut missing = kept.clone();
            for space in &view.spaces {
                if missing.is_empty() { break; }
                w.show_space("w".into(), space.id.clone()).unwrap();
                let rows = w.snapshot("w".into()).archive;
                let listed = w.replica_clear_archive_preview("w".into()).unwrap();
                let visible = |id: &String| listed.iter().any(|i| i.id == *id)
                    && (matches!(view.items[id].kind, ararat_core::model::ItemKind::Folder)
                        || Self::path(&view, id).iter().any(|p| rows.iter().any(|row| row.id == *p)));
                if !missing.iter().any(visible) { continue; }
                missing.retain(|id| !visible(id));
                if clear {
                    confirmed.extend(listed.iter().map(|i| i.id.clone()));
                    w.confirm_replica_clear_archive("w".into(), listed).unwrap();
                }
            }
            assert!(missing.is_empty(), "not visible in Archive: {missing:?}");
        }
        if !kept.is_empty() {
            advance(61_000);
            converge(a, mac, group, peer, other);
            for w in [a, &peer.0] {
                let after = w.store.replica_local().unwrap();
                for id in before.items.keys().filter(|id| !matches!(before.items[*id].kind, ararat_core::model::ItemKind::Container)) {
                    let remove = confirmed.contains(id) && Self::hidden(&before, id)
                        || matches!(before.items[id].kind, ararat_core::model::ItemKind::Split { .. })
                            && removed_empty_split(w, id, &self.commits.lock().unwrap());
                    assert_eq!(after.items.contains_key(id), !remove, "second Clear {id}, confirmed {confirmed:?}");
                }
            }
        }
        eprintln!("Clear by reason kept={} cleared_again={}", kept.len(), kept.intersection(&confirmed).count());
    }

    fn tracked(view: &ararat_core::model::Workspace) -> impl Iterator<Item = &String> {
        use ararat_core::model::ItemKind;
        view.items.values().filter(|i| matches!(i.kind, ItemKind::Tab { .. } | ItemKind::Folder)).map(|i| &i.id)
    }

    fn path(view: &ararat_core::model::Workspace, id: &str) -> Vec<String> {
        let mut path: Vec<String> = vec![];
        let mut next = Some(id.to_owned());
        while let Some(id) = next.filter(|id| !path.contains(id)) {
            next = view.items.get(&id).and_then(|i| i.membership.parent.as_ref().map(|p| p.to_string()));
            path.push(id);
        }
        path
    }

    fn hidden(view: &ararat_core::model::Workspace, id: &str) -> bool {
        use ararat_core::model::{ItemKind, Lifecycle::{Archived, Closed}};
        let owner = view.items.get(id).and_then(|i| i.profile_id);
        Self::path(view, id).iter().filter_map(|id| view.items.get(id))
            .take_while(|i| i.profile_id == owner || matches!(i.kind, ItemKind::Container))
            .any(|i| matches!(i.lifecycle, Archived | Closed))
    }

    fn note(&mut self, id: &str, text: String) {
        self.history.entry(id.to_owned()).or_default().push(format!("{} {text}", self.step));
    }

    fn reason(&mut self, id: &str, mac: &'static str, kind: Removal) {
        let knew = self.known.get(mac).cloned().unwrap_or_default();
        self.note(id, format!("{mac} {kind:?}"));
        self.reasons.entry(id.to_owned()).or_default().push(Reason { mac, step: self.step, kind, knew });
    }

    fn edit(&mut self, mac: &'static str, before: &ararat_core::model::Workspace, after: &ararat_core::model::Workspace,
        w: &WorkspaceStore, cleared: &[String], deletes: bool) {
        self.step += 1;
        self.known.entry(mac).or_default().insert(mac, self.step);
        for id in Self::tracked(before).filter(|id| !after.items.contains_key(*id)) {
            assert!(deletes, "{mac} lost {id} in an edit that deletes nothing: {:?}", self.history.get(id));
            self.reason(id, mac, Removal::Delete);
        }
        self.checks.retain(|(who, id), _| *who != mac || after.items.contains_key(id));
        for ((who, id), check) in &mut self.checks {
            if *who != mac || check.settled.is_some() { continue; }
            for key in Self::family(after, id) {
                if !check.path.contains(&key) { check.path.push(key); }
            }
            let hidden_changed = Self::hidden(before, id) != Self::hidden(after, id);
            if before.items.get(id) != after.items.get(id) || hidden_changed {
                check.edited.get_or_insert(self.step);
                check.reopened_or_renamed |= hidden_changed || before.items[id].title != after.items[id].title;
            }
        }
        for id in Self::tracked(after) {
            let old = before.items.get(id);
            let (was, is) = (old.is_none() || Self::hidden(before, id), Self::hidden(after, id));
            if was != is { self.note(id, format!("{mac} {}", if is { "archived" } else { "opened" })); }
            if was && !is {
                self.restores.entry(id.clone()).or_default().push((mac, self.step));
                let sent = self.relay.get(mac).copied().unwrap_or_default();
                if let Some(reasons) = self.reasons.get_mut(id) {
                    reasons.retain(|r| r.mac != mac || r.kind == Removal::Expiry || r.step <= sent);
                }
            }
        }
        if cleared.is_empty() { return; }
        use ararat_core::sync::records::{ItemBody, ItemBodyKind};
        let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
        let shared = |id: &str| -> Option<ItemBody> {
            let raw = rows.get(&Key::v1("item", id))?.operation.body.as_deref()?;
            Some(serde_json::from_slice(raw).unwrap())
        };
        for id in cleared {
            self.reason(id, mac, Removal::Clear);
            if !after.items.contains_key(id) { continue; }
            let mut shared_parents = vec![];
            let mut next = shared(id).and_then(|i| i.membership.parent);
            while let Some(parent) = next {
                if parent == *id || shared_parents.contains(&parent) { break; }
                let Some(item) = shared(&parent) else { break };
                if !matches!(item.kind, ItemBodyKind::Folder | ItemBodyKind::Split { .. }) { break; }
                shared_parents.push(parent);
                next = item.membership.parent;
            }
            self.checks.insert((mac, id.clone()), ClearCheck {
                shared_parents,
                step: self.step, seen: self.seen.get(mac).copied().unwrap_or_default(),
                knew: self.known[mac].clone(), path: Self::family(before, id),
                edited: None, reopened_or_renamed: false, settled: None,
            });
        }
    }

    fn expire(&mut self, mac: &'static str, view: &ararat_core::model::Workspace) {
        self.step += 1;
        let today: Vec<_> = view.spaces.iter().map(|s| s.today.to_string()).collect();
        for id in Self::tracked(view) {
            if Self::hidden(view, id) || Self::path(view, id).iter().any(|p| today.contains(p)) {
                self.reason(id, mac, Removal::Expiry);
            }
        }
    }

    fn received(&mut self, mac: &'static str, w: &WorkspaceStore, before: &ararat_core::model::Workspace, pending: u64) {
        let after = w.store.replica_local().unwrap();
        let known = self.known.entry(mac).or_default();
        for (from, step) in &*known {
            let seen = self.relay.entry(from).or_default();
            *seen = (*seen).max(*step);
        }
        *known = self.relay.clone();
        for id in Self::tracked(&after).filter(|id| !before.items.contains_key(*id)) {
            self.history.entry(id.clone()).or_default().push(format!("{} {mac} received", self.step));
        }
        for id in Self::tracked(before).filter(|id| !after.items.contains_key(*id)) {
            let history = self.history.entry(id.clone()).or_default();
            history.push(format!("{} {mac} saw it disappear", self.step));
            let reasons = self.reasons.get(id).map(Vec::as_slice).unwrap_or_default();
            assert!(!reasons.is_empty(), "{mac} lost {id} without a reason: {history:#?}");
            let restored = self.restores.get(id).into_iter().flatten().filter(|r| r.0 == mac).map(|r| r.1).max();
            let settled = restored.is_none_or(|step| reasons.iter().any(|r| r.knew.get(mac).is_some_and(|seen| *seen >= step)));
            if !settled && !Self::hidden(before, id) && matches!(before.items[id].kind, ararat_core::model::ItemKind::Tab { .. }) {
                use ararat_core::sync::replica::Notice;
                let told = w.store.with_replica(|r| Ok(r.notices().iter()
                    .any(|n| matches!(n, Notice::RestoreDiscarded { key, .. } if key.id == *id)))).unwrap();
                let page = Self::page(before, id);
                let again = Self::tracked(&after).any(|new| !before.items.contains_key(new)
                    && matches!(after.items[new].kind, ararat_core::model::ItemKind::Tab { .. }) && Self::page(&after, new) == page);
                assert!(told || again, "{mac} lost the restored tab {id} without a notice: {:#?} {reasons:?}", self.history.get(id));
            }
        }
        let Some(keys) = &self.keys else { return };
        let commits = self.commits.lock().unwrap();
        self.seen.insert(mac, commits.len());
        for ((who, id), check) in &mut self.checks {
            if *who != mac || check.settled.is_some() { continue; }
            for key in Self::family(&after, id) {
                if !check.path.contains(&key) { check.path.push(key); }
            }
            let reason = check.reason(mac, id, keys, &commits);
            if !after.items.contains_key(id) {
                let protected = check.reopened_or_renamed || matches!(reason, Some(Kept::ForeignItem | Kept::ForeignParent | Kept::SharedParentOnly));
                let name = keys.name("item", id);
                let deleted = commits[check.seen..].iter().any(|c| c.mac != mac && c.deleted.get(&name) == Some(&true));
                assert!(!protected || deleted || removed_empty_split(w, id, &commits) || self.reasons.get(id).into_iter().flatten().any(|r| check.other_removal(mac, r)),
                    "{mac} lost {id} after Clear {} despite {reason:?}: {:?}", check.step, self.history.get(id));
            } else if pending == 0 {
                check.settled = Some(commits.len());
                let why = reason.unwrap_or_else(|| panic!(
                    "{mac} kept {id} after Clear {} without a reason: {:?}", check.step, self.history.get(id)));
                *self.kept.entry(why).or_default() += 1;
            }
        }
        self.checks.retain(|(who, id), _| *who != mac || after.items.contains_key(id));
    }

    fn page(view: &ararat_core::model::Workspace, id: &str) -> (Option<String>, String) {
        let item = &view.items[id];
        let ararat_core::model::ItemKind::Tab { url, .. } = &item.kind else { panic!("{id} is not a tab") };
        (item.title.clone(), url.to_string())
    }

    /// The open tab each window shows: the selected tab, or the last used pane of the selected split.
    fn shown(view: &ararat_core::model::Workspace) -> Vec<(String, String)> {
        use ararat_core::model::{ItemKind, Lifecycle};
        view.windows.iter().filter_map(|(window, state)| {
            let selected = state.selected.as_ref().filter(|id| view.items.contains_key(*id))?;
            let panes: Vec<_> = Self::tracked(view).filter(|id| matches!(view.items[*id].kind, ItemKind::Tab { .. })
                && view.items[*id].lifecycle == Lifecycle::Open && !Self::hidden(view, id)
                && Self::path(view, id).contains(selected)).collect();
            let id = state.history.iter().find(|id| panes.contains(id)).or_else(|| panes.first().copied())?;
            Some((window.to_string(), id.to_string()))
        }).collect()
    }

    fn reopened_then_archived(&self, mac: &str, w: &WorkspaceStore, before: &ararat_core::model::Workspace,
        after: &ararat_core::model::Workspace, page: &(Option<String>, String)) -> Option<String> {
        use rusqlite::OptionalExtension;
        use ararat_core::model::{Item, ItemKind, Lifecycle};
        let path = self.databases.get(mac)?;
        let mut copies = after.items.values().filter(|item| !before.items.contains_key(&item.id)
            && matches!(item.kind, ItemKind::Tab { .. }) && item.lifecycle == Lifecycle::Archived
            && Self::page(after, &item.id) == *page);
        let item = copies.next()?;
        if copies.next().is_some() { return None; }
        let today = item.membership.previous_parent.as_ref()?;
        let space = before.spaces.iter().find(|s| s.today == *today)?;
        if after.spaces.iter().any(|s| s.id == space.id) { return None; }
        let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
        if rows.get(&Key::v1("space", &space.id))?.operation.verb != Verb::Delete { return None; }
        let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let raw: Option<String> = db.query_row("SELECT body FROM journal WHERE kind='item' AND id=?1 ORDER BY seq LIMIT 1",
            [&item.id], |r| r.get(0)).optional().unwrap().flatten();
        let opened: Item = serde_json::from_str(&raw?).unwrap();
        let ItemKind::Tab { url, .. } = opened.kind else { return None };
        (opened.lifecycle == Lifecycle::Open && opened.membership.parent.as_ref() == Some(today)
            && (opened.title, url.to_string()) == *page).then(|| item.id.clone())
    }

    /// A tab a window shows comes back under a new ID when another Mac deletes it.
    /// It becomes a notice only when this Mac has no space left for its profile.
    fn keeps_shown_tabs(&self, mac: &str, w: &WorkspaceStore, before: &ararat_core::model::Workspace) {
        use ararat_core::sync::replica::Notice;
        let after = &w.store.replica_local().unwrap();
        let mut made = std::collections::BTreeMap::new();
        for (window, id) in Self::shown(before).into_iter().filter(|(_, id)| !after.items.contains_key(id)) {
            if self.reasons.get(&id).into_iter().flatten().all(|r| r.mac == mac) { continue; }
            let page = Self::page(before, &id);
            let now = Self::shown(after).into_iter().find(|(w, _)| *w == window).map(|(_, id)| id)
                .filter(|new| !before.items.contains_key(new) && Self::page(after, new) == page)
                .or_else(|| self.reopened_then_archived(mac, w, before, after, &page));
            let owner = before.items[&id].profile_id;
            let homeless = !after.spaces.iter().any(|s| after.logical_profile_id(s.profile.directory()) == owner);
            let told = homeless && w.store.with_replica(|r| Ok(r.notices().iter()
                .any(|n| matches!(n, Notice::RestoreDiscarded { key, .. } if key.id == id)))).unwrap();
            println!("shown tab {id} deleted elsewhere: again {} told {told}", now.is_some());
            assert!(now.is_some() || told, "{mac} window {window} lost the shown tab {id} {page:?}: {:#?}", self.history.get(&id));
            assert_eq!(made.entry(id.clone()).or_insert_with(|| now.clone()), &now, "{mac} made more than one tab for {id}");
        }
    }

    fn drain(&mut self, mac: &'static str, w: &WorkspaceStore, m: &Arc<Mac>, g: &SyncGroupAction) -> u64 {
        let before = w.store.replica_local().unwrap();
        let pending = drain(w, m, g);
        self.received(mac, w, &before, pending);
        self.keeps_shown_tabs(mac, w, &before);
        pending
    }
}

/// The third Mac syncs once and is then away for a year: it asks, and after the answer all three match.
#[test]
#[ignore]
fn third_mac_away_for_a_year() {
    let (a, mac, dir, group, peer, other) = pair();
    converge(&a, &mac, &group, &peer, &other);
    let (c, third) = second(&dir, "middle");
    let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-middle").display().to_string());
    install(&joined, &third).unwrap();
    assert_eq!(drain(&c, &third, &joined.1), 0);
    for turn in 0..26 {
        if turn == 1 { gone_tab(&a, "while-away"); }
        advance(14 * 86_400_000);
        drain(&a, &mac, &group);
        drain(&peer.0, &other, &peer.1);
    }
    let first = c.run_replica_sync(joined.1.credential_bytes().unwrap(), third.clone(), true, false).unwrap();
    let SyncReplicaProgress::Review { review } = first.progress else { panic!("expected review") };
    assert!(matches!(review.reason, SyncResetReason::ClockConflict));
    c.confirm_replica_reset(review).unwrap();
    for _ in 0..2 {
        assert_eq!(drain(&c, &third, &joined.1), 0);
        converge(&a, &mac, &group, &peer, &other);
    }
    assert_eq!(drain(&c, &third, &joined.1), 0);
    same_contents(&a, &c);
    same_contents(&a, &peer.0);
}

/// Runs one edit and records it the way `random_edits` does.
fn recorded(losses: &mut Losses, mac: &'static str, w: &WorkspaceStore, clear: bool, edit: impl FnOnce(&WorkspaceStore)) {
    let before = w.store.replica_local().unwrap();
    let mut cleared = vec![];
    if clear {
        let items = w.replica_clear_archive_preview("w".into()).unwrap();
        cleared = items.iter().map(|i| i.id.clone()).collect();
        w.confirm_replica_clear_archive("w".into(), items).unwrap();
    }
    edit(w);
    losses.edit(mac, &before, &w.store.replica_local().unwrap(), w, &cleared, true);
}

#[test]
#[ignore]
fn clear_keeps_a_tab_restored_by_a_peer_until_confirmed_again() {
    let (a, mac, dir, group, peer, other) = pair();
    let (b, x) = (&peer.0, gone_tab(&a, "x"));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    recorded(&mut losses, "A", &a, false, |a| { a.archive_item("w".into(), x.clone()).unwrap(); });
    recorded(&mut losses, "A", &a, false, |a| { a.restore_item("w".into(), x.clone(), None).unwrap(); gone_tab(a, "y"); });
    advance(61_000);
    losses.drain("A", &a, &mac, &group);
    recorded(&mut losses, "B", b, false, |b| { b.archive_item("w".into(), x.clone()).unwrap(); });
    let archived = b.store.replica_local().unwrap().items[&x].clone();
    recorded(&mut losses, "B", b, true, |_| {});
    advance(61_000);
    losses.drain("B", b, &other, &peer.1);
    losses.drain("A", &a, &mac, &group);
    assert_eq!(losses.kept.get(&Kept::ForeignItem), Some(&1));
    for w in [&a, b] {
        assert_eq!(w.store.replica_local().unwrap().items[&x], archived);
        assert!(w.snapshot("w".into()).archive.iter().any(|row| row.id == x));
    }
    losses.check_clears(&a, &mac, &group, &peer, &other);
    for w in [&a, b] { assert!(!item_exists(w, &x)); }
}

fn restore_against_clear(folder: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let (b, x) = (&peer.0, gone_tab(&a, "x"));
    a.create_folder("w".into(), "f".into(), "F".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.move_item("w".into(), x.clone(), "f".into(), 0, false).unwrap();
    gone_tab(&a, "y");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let mut losses = Losses::default();
    recorded(&mut losses, "A", &a, false, |a| { a.archive_item("w".into(), x.clone()).unwrap(); });
    advance(61_000);
    losses.drain("A", &a, &mac, &group);
    losses.drain("B", b, &other, &peer.1);
    if folder { recorded(&mut losses, "A", &a, false, |a| { a.delete_folder("w".into(), "f".into()).unwrap(); }); }
    recorded(&mut losses, "A", &a, true, |_| {});
    recorded(&mut losses, "B", b, false, |b| { b.restore_item("w".into(), x.clone(), None).unwrap(); gone_tab(b, "z"); });
    advance(61_000);
    losses.drain("B", b, &other, &peer.1);
    losses.drain("A", &a, &mac, &group);
    losses.drain("B", b, &other, &peer.1);
    let open = |w: &WorkspaceStore| {
        let view = w.store.replica_local().unwrap();
        view.items.contains_key(&x) && !view.is_archived(&x)
    };
    if folder {
        for w in [&a, b] {
            assert!(w.store.replica_local().unwrap().items.contains_key(&x));
        }
        return;
    }
    assert_eq!((open(&a), open(b)), (true, true));
    let before = b.store.replica_local().unwrap();
    b.archive_item("w".into(), x.clone()).unwrap();
    b.delete_archive_item("w".into(), x.clone()).unwrap();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| losses.received("B", b, &before, 0))).unwrap_err();
    assert!(caught.downcast_ref::<String>().unwrap().starts_with(&format!("B lost the restored tab {x} without a notice")));
}

#[test]
#[ignore]
fn losses_catch_a_restore_cleared_from_the_archive_of_another_mac() { restore_against_clear(false); }

#[test]
#[ignore]
fn losses_catch_a_restore_cleared_after_its_folder_was_deleted() { restore_against_clear(true); }

fn restore_packed_with_its_archive(undo: bool, selected: bool, rejected: bool) {
    use ararat_core::sync::replica::Notice;
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let view = a.store.replica_local().unwrap();
    let x = Losses::tracked(&view).find(|id| matches!(&view.items[*id].kind,
        ararat_core::model::ItemKind::Tab { url, .. } if url == "https://b.test")).unwrap().clone();
    let space = view.space_of(&x).unwrap().id.clone();
    for w in [&a, b] { w.show_space("w".into(), space.clone()).unwrap(); }
    if selected { a.select_item("w".into(), x.clone()).unwrap(); } else { gone_tab(&a, "y"); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.archive_item("w".into(), x.clone()).unwrap();
    if undo {
        let batch = a.live_archive_today("w".into(), space, None).unwrap().batch.unwrap();
        a.undo_clear_today("w".into(), batch).unwrap();
    } else {
        a.archive_item("w".into(), x.clone()).unwrap();
        a.restore_item("w".into(), x.clone(), None).unwrap();
    }
    if !selected { gone_tab(&a, "z"); }
    a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    advance(61_000);
    if rejected {
        *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        mac.before.lock().unwrap().take();
        advance(61_000);
    } else {
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let listed = b.replica_clear_archive_preview("w".into()).unwrap();
    assert!(listed.iter().any(|item| item.id == x));
    b.confirm_replica_clear_archive("w".into(), listed).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    let view = a.store.replica_local().unwrap();
    if !rejected {
        for w in [&a, b] { assert!(w.snapshot("w".into()).archive.iter().any(|row| row.id == x)); }
    } else if selected {
        let shown = view.selected("w").unwrap();
        assert!(shown != x && Losses::page(&view, shown).1 == "https://b.test");
    } else {
        assert!(!item_exists(&a, &x) && !item_exists(b, &x));
        let told = a.store.with_replica(|r| Ok(r.notices().iter()
            .filter(|n| matches!(n, Notice::RestoreDiscarded { key, .. } if key.id == x)).count())).unwrap();
        assert_eq!(told, 1);
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
}

#[test]
#[ignore]
fn undone_clear_today_survives_a_clear_that_has_not_seen_it() { restore_packed_with_its_archive(true, false, false); }

#[test]
#[ignore]
fn undone_clear_today_of_the_shown_tab_survives_a_clear() { restore_packed_with_its_archive(true, true, false); }

#[test]
#[ignore]
fn quick_restore_survives_a_clear_that_has_not_seen_it() { restore_packed_with_its_archive(false, false, false); }

#[test]
#[ignore]
fn undone_clear_today_leaves_a_notice_when_a_clear_is_first() { restore_packed_with_its_archive(true, false, true); }

#[test]
#[ignore]
fn undone_clear_today_of_the_shown_tab_reopens_when_a_clear_is_first() { restore_packed_with_its_archive(true, true, true); }

#[test]
#[ignore]
fn quick_restore_leaves_a_notice_when_a_clear_is_first() { restore_packed_with_its_archive(false, false, true); }

fn rotate_with_early_floor(rng: &mut Dice, trail: &mut Vec<String>, macs: [(&Arc<WorkspaceStore>, &Arc<Mac>, &Arc<SyncGroupAction>); 3]) {
    let mut keys = macs.map(|(_, _, group)| group.credential_bytes().unwrap());
    let before = tabs(macs[0].0);
    for i in 0..6 { macs[0].0.create_tab("w".into(), format!("https://rotation-{i}.test")).unwrap(); }
    let mut made: Vec<_> = tabs(macs[0].0).into_iter().filter(|id| !before.contains(id)).collect();
    made.sort();
    for _ in 0..2 { for (i, (w, m, _)) in macs.iter().enumerate() { settle_copy(w, m, &mut keys[i]); } }
    for (w, _, _) in &macs {
        let id = made[rng.gen_range(0..6) as usize].clone();
        trail.push(format!("rotation: select {id}"));
        w.select_item("w".into(), id).unwrap();
    }
    for _ in 0..4 {
        let who = rng.gen_range(0..2) as usize;
        let (w, m, _) = macs[who];
        let id = made.remove(rng.gen_range(0..made.len() as u64) as usize);
        settle_copy(w, m, &mut keys[who]);
        trail.push(format!("rotation: {who} deletes {id}"));
        w.archive_item("w".into(), id.clone()).unwrap();
        let deleted = w.delete_archive_row("w".into(), id).map(|_| ());
        trail.push(format!("result {deleted:?}"));
        settle_copy(w, m, &mut keys[who]);
    }
    let author = rng.gen_range(0..2) as usize;
    let (w, m, _) = macs[author];
    settle_copy(w, m, &mut keys[author]);
    let group = restore_replica_group(keys[author].clone(), m.clone()).unwrap();
    let (floor, signed) = (relay_head(m, &group).0, signed_head(m, &group));
    trail.push(format!("{author} rotates after hearing floor {floor}"));
    *m.reported_floor.lock().unwrap() = Some((floor, signed));
    settle_copy(w, m, &mut keys[author]);
    switch_epoch(w, m, &group);
    settle_copy(w, m, &mut keys[author]);
    m.reported_floor.lock().unwrap().take();
    for (i, (w, _, _)) in macs.iter().enumerate() {
        w.create_tab("w".into(), format!("https://after-rotation-{i}.test")).unwrap();
    }
    for _ in 0..3 { for (i, (w, m, _)) in macs.iter().enumerate() { settle_copy(w, m, &mut keys[i]); } }
    for (w, _, _) in &macs[1..] { same_contents(macs[0].0, w); }
}

#[test]
#[ignore]
fn random_edits() {
    let seed: u64 = std::env::var("ARARAT_RANDOM_SEED")
        .unwrap_or_else(|_| "501".into())
        .parse()
        .unwrap();
    if seed >= 91_180 {
        random_pace(seed);
    } else {
        eprintln!("seed={seed} pace=false");
    }
    let mut rng = Dice(seed.wrapping_mul(7919).wrapping_add(1));
    NOW.fetch_add(seed % 1000, SeqCst);
    let (mut a, mac, dir, group, mut peer, other) = pair();
    let acts = if seed < 10_000 { 14 } else { 17 };
    let clears = seed >= 1_000_000;
    let mut losses = Losses::default();
    losses.databases = [("A", dir.join("a.sqlite")), ("B", dir.join("b.sqlite")), ("C", dir.join("middle.sqlite"))].into();
    let mut undo: Vec<(&str, Arc<crate::ClearTodayUndo>)> = vec![];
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
        let prefix = format!("n{seed}-");
        for id in ["west", "east"] {
            a.create_space_in_profile("w".into(), id.into(), id.into(), "Default".into()).unwrap();
            a.show_space("w".into(), id.into()).unwrap();
            a.create_tab("w".into(), format!("https://{id}.test/inside")).unwrap();
            let tab = a.store.replica_local().unwrap().selected("w").unwrap().to_owned();
            a.create_folder("w".into(), format!("{id}-folder"), "Folder".into(), format!("{id}:pinned"), 0, vec![tab]).unwrap();
            a.create_tab("w".into(), format!("https://{id}.test/pane")).unwrap();
            let pane = a.store.replica_local().unwrap().selected("w").unwrap().to_owned();
            a.add_split_pane("w".into(), pane, crate::SplitSide::Right).unwrap();
            a.create_tab("w".into(), format!("https://{id}.test/loose")).unwrap();
        }
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
        losses.observe_pair(&dir, &group, &mac, &other);
        let join_step = rng.gen_range(3..27);
        let mut middle: Option<(AdmittedPeer, Arc<Mac>)> = None;
        let mut early = [None, None];
        let mut heard = [0; 2];
        for step in 0..30 {
            for _ in 0..rng.gen_range(1..6) {
                let (who, w): (&'static str, _) = if rng.gen_bool(0.3) {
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
                let mut cleared = vec![];
                let act = if clears && rng.gen_bool(0.35) { rng.gen_range(25..32) } else if rng.gen_bool(0.35) { rng.gen_range(17..25) } else { rng.gen_range(0..acts) };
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
                    5 => {
                        let tabs = live.iter().filter(|id| matches!(view.items[*id].kind, ararat_core::model::ItemKind::Tab { .. })).cloned().collect();
                        let id = pick(&tabs, &mut rng);
                        trail.push(format!("archive existing {id}"));
                        w.archive_item("w".into(), id).map(|_| ())
                    }
                    6 | 7 => {
                        let id = pick(&arch, &mut rng);
                        trail.push(format!("archive {id}"));
                        if act == 6 {
                            w.restore_item("w".into(), id, None)
                        } else {
                            cleared = view.items.keys().filter(|child| Losses::path(&view, child).contains(&id))
                                .map(|child| child.to_string()).collect();
                            w.delete_archive_row("w".into(), id)
                        }
                        .map(|_| ())
                    }
                    8 | 26 => {
                        let items = w.replica_clear_archive_preview("w".into()).unwrap();
                        if items.is_empty() {
                            continue;
                        }
                        cleared = items.iter().map(|i| i.id.clone()).collect();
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
                        if heard[usize::from(who == "B")] > collection_floor(&mac, &group) { continue; }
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
                    22..=24 => {
                        use ararat_core::model::ItemKind;
                        let candidates: Vec<_> = live.iter().filter(|id| {
                            let record = &view.items[*id];
                            if act == 23 {
                                matches!(record.kind, ItemKind::Tab { .. }) && record.membership.parent.as_ref()
                                    .and_then(|p| view.items.get(p)).is_some_and(|p| matches!(p.kind, ItemKind::Split { .. }))
                            } else {
                                matches!(record.kind, ItemKind::Folder)
                            }
                        }).cloned().collect();
                        if candidates.is_empty() { continue; }
                        let id = pick(&candidates, &mut rng);
                        trail.push(format!("target {id}"));
                        if act == 23 {
                            w.add_split_pane("w".into(), id, crate::SplitSide::Right).map(|_| ())
                        } else if act == 24 {
                            w.delete_folder("w".into(), id).map(|_| ())
                        } else {
                            w.create_tab("w".into(), format!("https://{name}.test")).and_then(|_| {
                                let tab = w.store.replica_local().unwrap().selected("w").unwrap().to_owned();
                                w.move_item("w".into(), tab, id, 0, false).map(|_| ())
                            })
                        }
                    }
                    17..=21 => {
                        use ararat_core::model::ItemKind;
                        let spaces: Vec<_> = view.spaces.iter().filter(|space| {
                            matches!(space.id.as_str(), "west" | "east") || space.id.starts_with(&prefix)
                        }).collect();
                        if spaces.is_empty() { continue; }
                        let space = spaces[rng.gen_range(0..spaces.len() as u64) as usize];
                        trail.push(format!("space {}", space.id));
                        if act == 17 {
                            w.show_space("w".into(), space.id.clone()).and_then(|_| {
                                let id = archived(w, &format!("https://{name}.test"));
                                trail.push(format!("new archive {id}"));
                                Ok(())
                            })
                        } else if act == 21 {
                            if !live.iter().any(|id| !matches!(view.items[id].kind, ItemKind::Container)
                                && view.space_of(id) == Some(space)) { continue; }
                            w.live_delete_space("w".into(), space.id.clone()).map(|_| ())
                        } else {
                            let candidates: Vec<_> = live.iter().filter(|id| {
                                let kind = &view.items[*id].kind;
                                matches!((act, kind), (20, ItemKind::Folder) | (18 | 19, ItemKind::Tab { .. }))
                                    && view.space_of(id).is_some_and(|source| source.profile == space.profile
                                        && (source == space) == (act == 18))
                            }).cloned().collect();
                            if candidates.is_empty() { continue; }
                            let id = pick(&candidates, &mut rng);
                            let target = if act == 19 { &space.today } else { &space.pinned };
                            trail.push(format!("move {id} to {target}"));
                            w.move_item("w".into(), id, target.clone(), 0, false).map(|_| ())
                        }
                    }
                    25 => {
                        let space = &view.spaces[rng.gen_range(0..view.spaces.len() as u64) as usize].id;
                        w.show_space("w".into(), space.clone()).and_then(|_| w.live_archive_today("w".into(), space.clone(), None)).map(|today| {
                            undo.retain(|(mac, _)| *mac != who);
                            undo.extend(today.batch.filter(|_| today.has_items).map(|batch| (who, batch)));
                        })
                    }
                    27 => {
                        let Some(index) = undo.iter().position(|(mac, _)| *mac == who) else { continue };
                        w.undo_clear_today("w".into(), undo.remove(index).1).map(|_| ())
                    }
                    28 => {
                        let waiting = arch.iter().filter(|id| losses.reasons.get(*id).into_iter().flatten()
                            .any(|r| r.mac == who && r.kind == Removal::Clear)).cloned().collect();
                        let id = pick(&waiting, &mut rng);
                        trail.push(format!("restore cleared {id}"));
                        w.restore_item("w".into(), id, None).map(|_| ())
                    }
                    29 => {
                        let again = live.iter().filter(|id| losses.restores.get(*id).into_iter().flatten().any(|r| r.0 == who)
                            && matches!(view.items[*id].kind, ararat_core::model::ItemKind::Tab { .. })).cloned().collect();
                        let id = pick(&again, &mut rng);
                        trail.push(format!("archive again {id}"));
                        w.archive_item("w".into(), id).map(|_| ())
                    }
                    31 => {
                        use ararat_core::model::ItemKind;
                        let splits = live.iter().filter(|id| matches!(view.items[*id].kind, ItemKind::Split { .. })
                            && view.children(id).iter().any(|child| matches!(child.kind, ItemKind::Tab { .. })
                                && !view.is_archived(&child.id))).cloned().collect();
                        let id = pick(&splits, &mut rng);
                        let panes: Vec<_> = view.children(&id).into_iter()
                            .filter(|child| matches!(child.kind, ItemKind::Tab { .. }) && !view.is_archived(&child.id))
                            .map(|child| child.id.clone()).collect();
                        trail.push(format!("archive panes {id} {panes:?}"));
                        panes.into_iter().try_for_each(|pane| w.archive_item("w".into(), pane).map(|_| ()))
                    }
                    30 => {
                        let splits = live.iter().filter(|id| matches!(view.items[*id].kind, ararat_core::model::ItemKind::Split { .. })).cloned().collect();
                        let id = pick(&splits, &mut rng);
                        trail.push(format!("archive split {id}"));
                        w.archive_item("w".into(), id).map(|_| ())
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
                now.check_tree().unwrap();
                if r.is_err() { cleared.clear(); }
                losses.edit(who, &view, &now, w, &cleared, matches!(act, 7 | 21 | 24));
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
                for _ in 0..2 {
                    losses.drain("A", &a, &mac, &group);
                    losses.drain("B", &peer.0, &other, &peer.1);
                }
                converge(&a, &mac, &group, &peer, &other);
                let shown = [&a, &peer.0].map(|w| w.store.replica_local().unwrap());
                losses.expire("time", &shown[0]);
                for _ in 0..26 {
                    advance(14 * 86_400_000);
                    drain(&a, &mac, &group);
                    drain(&peer.0, &other, &peer.1);
                    if let Some((joined, third)) = &middle { drain(&joined.0, third, &joined.1); }
                }
                losses.received("A", &a, &shown[0], 0);
                losses.received("B", &peer.0, &shown[1], 0);
                let mut restore = |id: &String| {
                    let before = peer.0.store.replica_local().unwrap();
                    peer.0.restore_item("w".into(), id.clone(), None).unwrap();
                    losses.edit("B", &before, &peer.0.store.replica_local().unwrap(), &peer.0, &[], false);
                };
                assert_eq!((a.replica_pending().unwrap().edits, peer.0.replica_pending().unwrap().edits), (0, 0));
                let commits = |m: &Arc<Mac>| m.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count();
                let sent_b = commits(&other);
                restore(&ids[0]);
                advance(86_400_000);
                drain(&a, &mac, &group);
                restore(&ids[3]);
                let deleted = || { let view = a.store.replica_local().unwrap(); [0, 3].map(|i: usize| !view.items.contains_key(&ids[i])) };
                let mut gone_first = if commits(&other) == sent_b { deleted() } else { [false; 2] };
                for _ in 0..3 {
                    losses.drain("A", &a, &mac, &group);
                    if commits(&other) == sent_b { gone_first = deleted(); }
                    losses.drain("B", &peer.0, &other, &peer.1);
                }
                let kept: Vec<usize> = [0, 3].into_iter().zip(gone_first).filter(|(_, gone)| !gone).map(|(i, _)| i).collect();
                converge(&a, &mac, &group, &peer, &other);
                let removed = a.store.with_replica(|r| r.archive_removals()).unwrap();
                eprintln!("expiry seed={seed} removed={removed} kept={kept:?}");
                assert!(removed >= ids.len() - kept.len());
                for (i, id) in ids.iter().enumerate() {
                    for w in [&a, &peer.0] {
                        let view = w.store.replica_local().unwrap();
                        assert_eq!(view.items.contains_key(id) && !view.is_archived(id), kept.contains(&i), "expiry item {i} {id}, kept {kept:?}");
                        assert!(kept.contains(&i) || !view.items.contains_key(id), "expiry item {i} {id} stays in Archive");
                    }
                }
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
            if step == join_step {
                trail.push(format!("{step} join middle"));
                advance(300_000);
                assert_eq!(losses.drain("A", &a, &mac, &group), 0);
                let (c, third) = second(&dir, "middle");
                let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-middle").display().to_string());
                install(&joined, &third).unwrap();
                assert_eq!(drain(&joined.0, &third, &joined.1), 0);
                middle = Some((joined, third));
            }
            for (i, (who, w, m, g, chance)) in [("A", &a, &mac, &group, 0.4), ("B", &peer.0, &other, &peer.1, 0.3)].into_iter().enumerate() {
                if !rng.gen_bool(chance) { continue; }
                trail.push(format!("{step} {who} sync"));
                if seed >= 2_000_000 && early[i].is_some() && rng.gen_bool(0.3) {
                    trail.push(format!("{step} {who} hears an early floor"));
                    let position: (u64, Value) = early[i].take().unwrap();
                    heard[i] = position.0;
                    *m.reported_floor.lock().unwrap() = Some(position);
                }
                let pending = losses.drain(who, w, m, g);
                m.reported_floor.lock().unwrap().take();
                if seed >= 2_000_000 && pending == 0 { early[i] = Some((relay_head(m, g).0, signed_head(m, g))); }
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
            for w in [&a, &peer.0] { w.store.replica_local().unwrap().check_tree().unwrap(); }
        }
        advance(300_000);
        for _ in 0..2 {
            losses.drain("A", &a, &mac, &group);
            losses.drain("B", &peer.0, &other, &peer.1);
        }
        converge(&a, &mac, &group, &peer, &other);
        for store in [&a, &peer.0] { empty_split::assert_populated(store); }
        losses.check_clears(&a, &mac, &group, &peer, &other);
        mac.hook.lock().unwrap().take();
        other.hook.lock().unwrap().take();
        eprintln!("settled by reason {:?}", losses.kept);
        eprintln!("removal reasons={} restores={}", losses.reasons.len(), losses.restores.len());
        advance(61_000);
        let (joined, third) = middle.unwrap();
        let shown = joined.0.store.replica_local().unwrap();
        assert_eq!(drain(&joined.0, &third, &joined.1), 0);
        losses.keeps_shown_tabs("C", &joined.0, &shown);
        for _ in 0..2 {
            losses.drain("A", &a, &mac, &group);
            losses.drain("B", &peer.0, &other, &peer.1);
            assert_eq!(drain(&joined.0, &third, &joined.1), 0);
        }
        for store in [&a, &peer.0, &joined.0] { empty_split::assert_populated(store); }
        same_contents(&a, &joined.0);
        let targets = |w: &WorkspaceStore| {
            let view = w.store.replica_local().unwrap();
            view.archive().iter().map(|item| (item.id.clone(), restore_target(&view, &item.id)))
                .collect::<std::collections::BTreeMap<_, _>>()
        };
        assert_eq!(targets(&a), targets(&joined.0));
        assert_eq!(targets(&a), targets(&peer.0));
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
        let shown = a.store.replica_local().unwrap();
        losses.expire("time", &shown);
        let (c, third) = late_join(&a, &mac, &dir, &group, seed % 2 == 0);
        losses.received("A", &a, &shown, 0);
        let shown = a.store.replica_local().unwrap();
        reset_absent(&a, &mac, &group, &peer, &other, Some((&c, &third)));
        losses.received("A", &a, &shown, 0);
        for store in [&a, &peer.0, &c.0] { empty_split::assert_populated(store); }
        same_contents(&a, &c.0);
        assert_eq!(targets(&a), targets(&c.0));
        if seed >= 2_000_000 {
            rotate_with_early_floor(&mut rng, &mut trail, [(&a, &mac, &group), (&peer.0, &other, &peer.1), (&c.0, &third, &c.1)]);
        }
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
    let shown = store.replica_notices().unwrap().restore.unwrap();
    let quiet = quiet_receive(store, &other, g);
    assert_eq!((quiet.pending, quiet.pending_items, quiet.sealed), (full.pending, full.pending_items, full.sealed));
    assert!(full.limit.is_none());
    assert_eq!((quiet.matched, quiet.devices, quiet.group), (full.matched, full.devices, full.group));
    let counts = store.replica_pending().unwrap();
    assert_eq!((counts.edits, counts.items, counts.sealed), (0, 0, 0));
    let again = store.replica_notices().unwrap().restore.unwrap();
    assert_eq!((shown.first, shown.count, shown.url), (again.first, again.count, again.url));
    assert!(store.dismiss_replica_restores(shown.first, shown.count).unwrap().is_none());
    let before = FULL_RECEIVES.get();
    let first = store.run_replica_sync(g.credential_bytes().unwrap(), other.clone(), false, false).unwrap();
    assert!(matches!(first.progress, SyncReplicaProgress::Current));
    assert_eq!(FULL_RECEIVES.get(), before + 1);
    quiet_receive(store, &other, g);
    assert!(store.replica_notices().unwrap().restore.is_none());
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
    late_join_with_profile(a, mac, dir, group, recreate, DEFAULT_PROFILE)
}

fn late_join_with_profile(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, dir: &std::path::Path, group: &Arc<SyncGroupAction>,
    recreate: bool, target: ProfileId) -> (AdmittedPeer, Arc<Mac>) {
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
        approve_profiles(&first, target, |answers| Ok(preview(answers.clone()))).unwrap();
    }
    preview("{}".into());
    assert_eq!(third.log.lock().unwrap().len(), requests);
    install_with_profile(&joined, &third, target).unwrap();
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
    late_join_with_profile(&a, &mac, &dir, &group, false, ProfileId([1; 16]));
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
    let preview = a.preview_profile_deletion("Profile 2".into(), vec![]).unwrap();
    a.begin_profile_deletion(preview).unwrap();
    a.finish_profile_deletion("Profile 2".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let (c, third) = late_join(&a, &mac, &dir, &group, false);
    reset_absent(&a, &mac, &group, &peer, &other, Some((&c, &third)));
    same_contents(&a, &c.0);
}

fn signed_head(mac: &Arc<Mac>, group: &SyncGroupAction) -> Value {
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
    value.as_array().unwrap()[0].clone()
}

pub(super) fn relay_head(mac: &Arc<Mac>, group: &SyncGroupAction) -> (u64, Value) {
    let signed = signed_head(mac, group);
    let manifest = signed.as_array().unwrap()[0]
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
        a.begin_profile_deletion(a.preview_profile_deletion("Profile 2".into(), vec![]).unwrap())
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

fn deleted_space_edits(a: &WorkspaceStore, mac: &Arc<Mac>, group: &SyncGroupAction,
    peer: &AdmittedPeer, other: &Arc<Mac>, case: &str, accepted: bool) {
    let b = &peer.0;
    let tab = |w: &WorkspaceStore, name: &str| {
        w.create_tab("w".into(), format!("https://held.test/{name}")).unwrap();
        w.store.replica_local().unwrap().selected("w").unwrap().to_owned()
    };
    a.create_space("w".into(), "Source".into(), "source142".into()).unwrap();
    a.show_space("w".into(), "source142".into()).unwrap();
    let moved = tab(a, "moved");
    let child = tab(a, "child");
    a.create_folder("w".into(), "folder142".into(), "Folder".into(), "source142:pinned".into(), 0, vec![child.clone()]).unwrap();
    a.create_space("w".into(), "Gone".into(), "gone142".into()).unwrap();
    a.show_space("w".into(), "gone142".into()).unwrap();
    let pinned = tab(a, "pin");
    a.show_space("w".into(), "source142".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(a, mac, group), 0);
    assert_eq!(drain(b, other, &peer.1), 0);
    b.show_space("w".into(), "gone142".into()).unwrap();
    let space = b.store.replica_local().unwrap().spaces.into_iter().find(|s| s.id == "gone142").unwrap();
    let mut ids = vec![];
    if case == "folder" {
        b.move_item("w".into(), "folder142".into(), space.pinned.clone(), 0, false).unwrap();
        ids.push(child);
        let inner = tab(b, "inner");
        b.create_folder("w".into(), "inner142".into(), "Inner".into(), space.pinned.clone(), 0, vec![inner.clone()]).unwrap();
        ids.push(inner);
    }
    if case == "batch" {
        ids.extend((0..4).map(|i| tab(b, &format!("batch{i}"))));
        b.clear_today("w".into(), space.id.clone()).unwrap();
    }
    if matches!(case, "archive" | "all" | "retry") {
        let id = tab(b, "new");
        b.rename_tab("w".into(), id.clone(), "New tab".into()).unwrap();
        b.archive_item("w".into(), id.clone()).unwrap();
        ids.push(id);
    }
    if matches!(case, "pin" | "all" | "concurrent") {
        b.move_item("w".into(), pinned.clone(), space.pinned.clone(), 0, false).unwrap();
        ids.push(pinned.clone());
    }
    if case == "move" || case == "all" {
        b.move_item("w".into(), moved.clone(), space.today.clone(), 0, false).unwrap();
        ids.push(moved);
    }
    let before = b.store.replica_local().unwrap();
    advance(61_000);
    if case == "concurrent" {
        let home = a.store.replica_local().unwrap().spaces.into_iter().find(|s| s.id == "source142").unwrap();
        a.move_item("w".into(), pinned.clone(), home.pinned, 0, false).unwrap();
    }
    a.live_delete_space("w".into(), "gone142".into()).unwrap();
    if accepted { assert_eq!(drain(b, other, &peer.1), 0); }
    assert_eq!(drain(a, mac, group), 0);
    let sent = a.store.replica_local().unwrap();
    if case == "retry" {
        other.commit_bodies.lock().unwrap().replace(Vec::new());
        other.lose_reply.lock().unwrap().replace("/commit".into());
        let cycle = b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false);
        assert!(cycle.is_err() && other.lose_reply.lock().unwrap().is_none());
    }
    assert_eq!(drain(b, other, &peer.1), 0);
    if case == "retry" {
        let sent = other.commit_bodies.lock().unwrap().take().unwrap();
        assert!(sent.len() >= 2);
        assert_eq!(sent[0], sent[1]);
    }
    assert_eq!(drain(a, mac, group), 0);
    same_contents(a, b);
    for w in [a, b] {
        let view = w.store.replica_local().unwrap();
        if case == "concurrent" {
            assert!(!view.is_archived(&pinned));
            assert_eq!(view.items[&pinned].membership, sent.items[&pinned].membership);
            continue;
        }
        if case == "pin" {
            assert_eq!(view.items[&pinned].lifecycle_changed_at, sent.items[&pinned].lifecycle_changed_at);
            assert_eq!(view.items[&pinned].membership.hlc, sent.items[&pinned].membership.hlc);
        }
        for id in &ids {
            assert!(view.is_archived(id), "{id} {:?}", view.items.get(id));
            let (old, item) = (&before.items[id], &view.items[id]);
            assert_eq!(item.kind, old.kind);
            assert_eq!(item.title, old.title);
            if before.is_archived(id) { assert_eq!(item.lifecycle_changed_at, old.lifecycle_changed_at); }
        }
    }
}

#[test]
#[ignore]
fn deleted_space_archive() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "archive", false);
}

#[test]
#[ignore]
fn deleted_space_pin() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "pin", false);
}

#[test]
#[ignore]
fn deleted_space_move() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "move", false);
}

#[test]
#[ignore]
fn deleted_space_all() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "all", false);
}

#[test]
#[ignore]
fn deleted_space_accepted() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "all", true);
}

#[test]
#[ignore]
fn deleted_space_folder() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "folder", false);
}

#[test]
#[ignore]
fn deleted_space_batch() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "batch", false);
}

#[test]
#[ignore]
fn deleted_space_retry() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "retry", false);
}

#[test]
#[ignore]
fn unknown_archive_parent_stays_held() {
    let (a, mac, _, group, _, _) = pair();
    let id = archived(&a, "https://invalid-parent.test");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let original = a.store.replica_local().unwrap();
    let mut invalid = original.clone();
    invalid.items.get_mut(&id).unwrap().membership.parent = Some("unknown".into());
    a.store.with_replica(|r| r.queue_workspace(&original, &invalid)).unwrap();
    for _ in 0..2 {
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
        let status = a.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.limit, Some(ararat_core::sync::replica::Limit::Validation));
        assert_eq!(status.pending.edits, 1);
    }
}

#[test]
#[ignore]
fn deleted_space_concurrent_move() {
    let (a, mac, _, group, peer, other) = pair();
    deleted_space_edits(&a, &mac, &group, &peer, &other, "concurrent", false);
}

fn restore_target(view: &ararat_core::model::Workspace, id: &str) -> Option<String> {
    let mut restored = view.clone();
    restored.restore_item("w", id).ok()?;
    restored.items.get(id)?.membership.parent.clone()
}

fn removed_destination(case: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let tab = |w: &WorkspaceStore, name: &str| {
        w.create_tab("w".into(), format!("https://{name}.test")).unwrap();
        w.store.replica_local().unwrap().selected("w").unwrap().to_owned()
    };
    let kept = tab(&a, "kept");
    let second = tab(&a, "second");
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let old = tab(&a, "old");
    let folder = "folder:today";
    if case == "nested_split" {
        a.add_split_pane("w".into(), old.clone(), crate::SplitSide::Right).unwrap();
    } else {
        a.create_folder("w".into(), folder.into(), "Folder".into(), "gone:pinned".into(), 0, vec![old.clone()]).unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space("w".into(), "gone".into()).unwrap();
    let move_to = |id: &String, parent: &str| b.move_item("w".into(), id.clone(), parent.into(), 0, false).unwrap();
    let id = match case {
        "nested_split" => b.add_split_pane("w".into(), old, crate::SplitSide::Right).unwrap().pane,
        "nested_new" | "nested_archived" => {
            let id = tab(b, "nested");
            move_to(&id, folder);
            if case == "nested_archived" { b.archive_item("w".into(), id.clone()).unwrap(); }
            id
        }
        "nested_move" | "deleted_folder_late" => {
            move_to(&kept, folder);
            if case == "deleted_folder_late" {
                b.select_item("w".into(), kept.clone()).unwrap();
                assert_eq!(b.store.replica_local().unwrap().selected("w"), Some(kept.as_str()));
                advance(61_000);
                assert_eq!(drain(b, &other, &peer.1), 0);
            }
            kept
        }
        "deleted_space_late_pin" | "deleted_space_late_favorite" => {
            let id = tab(b, "new");
            advance(61_000);
            assert_eq!(drain(b, &other, &peer.1), 0);
            id
        }
        "deleted_space_with_invalid" => kept,
        _ => unreachable!(),
    };
    if case == "deleted_folder_late" {
        a.delete_folder("w".into(), folder.into()).unwrap();
    } else {
        a.live_delete_space("w".into(), "gone".into()).unwrap();
    }
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    if case == "deleted_space_with_invalid" {
        assert_eq!(drain(b, &other, &peer.1), 0);
        let original = b.store.replica_local().unwrap();
        let mut wrong = original.clone();
        wrong.items.get_mut(&id).unwrap().membership.parent = Some("gone:today".into());
        wrong.items.get_mut(&second).unwrap().membership.parent = Some("unknown".into());
        b.store.with_replica(|r| r.queue_workspace(&original, &wrong)).unwrap();
        for _ in 0..2 {
            advance(61_000);
            b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
        }
        let status = b.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.limit, Some(ararat_core::sync::replica::Limit::Validation));
        assert_eq!(drain(&a, &mac, &group), 0);
        assert!(a.store.replica_local().unwrap().is_archived(&id));
        assert!(!a.store.replica_local().unwrap().is_archived(&second));
        return;
    }
    if case == "deleted_space_late_pin" { move_to(&id, "gone:pinned"); }
    if case == "deleted_space_late_favorite" { move_to(&id, "gone:favorites"); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    let first = a.store.replica_local().unwrap();
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(view.items.contains_key(&id));
        if case == "deleted_folder_late" {
            assert_eq!(view.items[&id].membership.parent.as_deref(), Some("home:today"));
            assert!(!view.is_archived(&id));
        } else {
            assert!(view.is_archived(&id));
        }
        assert_eq!(view.items[&id].membership.parent, first.items[&id].membership.parent);
        if case.starts_with("deleted_space_late") {
            assert!(restore_target(&first, &id).is_some());
            assert_eq!(restore_target(&view, &id), restore_target(&first, &id));
        }
    }
    if case == "deleted_folder_late" {
        b.show_space("w".into(), "home".into()).unwrap();
        b.select_item("w".into(), id.clone()).unwrap();
        b.move_item("w".into(), id.clone(), "home:pinned".into(), 0, false).unwrap();
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        assert_eq!(drain(&late.0, &third, &late.1), 0);
        for w in [&a, b, &late.0] {
            let view = w.store.replica_local().unwrap();
            assert_eq!(view.items[&id].membership.parent.as_deref(), Some("home:pinned"));
            assert!(!view.is_archived(&id));
        }
    }
}

#[test]
#[ignore]
fn nested_new() { removed_destination("nested_new"); }

#[test]
#[ignore]
fn nested_archived() { removed_destination("nested_archived"); }

#[test]
#[ignore]
fn nested_move() { removed_destination("nested_move"); }

#[test]
#[ignore]
fn nested_split() { removed_destination("nested_split"); }

#[test]
#[ignore]
fn deleted_folder_late() { removed_destination("deleted_folder_late"); }

#[test]
#[ignore]
fn deleted_space_late_pin() { removed_destination("deleted_space_late_pin"); }

#[test]
#[ignore]
fn deleted_space_late_favorite() { removed_destination("deleted_space_late_favorite"); }

#[test]
#[ignore]
fn deleted_space_with_invalid() { removed_destination("deleted_space_with_invalid"); }

fn add_unseen_tabs(b: &WorkspaceStore, start: usize, count: usize) {
    let mut live = b.workspace.lock().unwrap();
    let template = live.items.values().find(|i| matches!(&i.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://seed.test/")).unwrap().clone();
    let ops: Vec<_> = (start..start+count).map(|n| {
        let mut tab = template.clone();
        tab.id = format!("unseen-{n:05}");
        tab.membership.order = format!("V{n:05}V");
        Op::Put(Record::Item(tab))
    }).collect();
    for op in &ops { live.apply(op); }
    b.store.write_confirmed(ops).unwrap();
}

fn paged_reset() -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, AdmittedPeer, Arc<Mac>) {
    let (a, mac, dir, group, peer, other) = pair();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    a.store.flush().unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    let b = &peer.0;
    b.show_space("w".into(), "home".into()).unwrap();
    b.create_tab("w".into(), "https://offline.test/".into()).unwrap();
    b.store.flush().unwrap();
    add_unseen_tabs(&a, 0, 420);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    for days in [15, 16] {
        advance(days * 86_400_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let stopped = b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
    let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected reset") };
    b.confirm_replica_reset(review).unwrap();
    (a, mac, dir, group, peer, other)
}

fn interrupted_reset(edits_after: &'static [usize], cut: usize, reopen: bool) {
    let (a, mac, dir, group, (mut b, credentials, _), other) = paged_reset();
    let editor = a.clone();
    let mut request = 0;
    *other.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if !url.ends_with("/page") { return false; }
        request += 1;
        request > cut
    }));
    let mut page = 0;
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, _, status| {
        if !url.ends_with("/page") || status != 200 { return; }
        if edits_after.contains(&page) {
            editor.rename_tab("w".into(), format!("unseen-{:05}", 3 + page), format!("Changed {page}")).unwrap();
            editor.store.flush().unwrap();
            assert_eq!(drain(&editor, &mac, &group), 0);
        }
        page += 1;
    }));
    let run = |b: &WorkspaceStore| b.run_replica_sync(credentials.credential_bytes().unwrap(), other.clone(), true, false);
    let count = || other.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/page")).count();
    let start = count();
    assert!(run(&b).err().unwrap().to_string().contains("Relay request failed"));
    assert_eq!(count() - start, cut);
    other.before.lock().unwrap().take();
    other.hook.lock().unwrap().take();
    if reopen {
        drop(b);
        b = open(&dir.join("b.sqlite"), other.clone());
    }
    advance(61_000);
    let cursors = Arc::new(AtomicUsize::new(0));
    let requests = cursors.clone();
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, body, _| {
        if url.ends_with("/page") && decode(body, LOG_LIMIT).unwrap().as_array().unwrap()[0].is_array() {
            requests.fetch_add(1, SeqCst);
        }
    }));
    let result = run(&b).unwrap();
    assert!(matches!(result.progress, SyncReplicaProgress::Current));
    assert_eq!(result.pending, 0);
    if edits_after.is_empty() { assert_eq!(cursors.load(SeqCst), 4 - (cut - 1)); }
    same_contents(&a, &b);
}

#[test]
#[ignore]
fn reset_edit_before_first_page() { interrupted_reset(&[0], 2, false); }

#[test]
#[ignore]
fn reset_edit_before_second_page() { interrupted_reset(&[1], 3, false); }

#[test]
#[ignore]
fn reset_edit_before_last_page() { interrupted_reset(&[3], 4, false); }

#[test]
#[ignore]
fn reset_two_edits_between_pages() { interrupted_reset(&[0, 1], 3, false); }

#[test]
#[ignore]
fn reset_edit_then_restart() { interrupted_reset(&[0], 2, true); }

#[test]
#[ignore]
fn reset_resumes_saved_pages() { interrupted_reset(&[], 3, false); }


fn reset_missing_row(repeat: bool) {
    let (a, _, _, _, (b, credentials, _), other) = paged_reset();
    let requests = Arc::new(AtomicUsize::new(0));
    let pages = requests.clone();
    *other.reply.lock().unwrap() = Some(Box::new(move |q| {
        let (status, body, _) = send(&q.method, &q.url, q.headers.clone().into_iter().collect(), &q.body);
        if status != 200 { return (status, Value::Null); }
        let mut value = decode(&body, 4 * LOG_LIMIT).unwrap();
        if q.url.ends_with("/page") && !decode(&q.body, LOG_LIMIT).unwrap().as_array().unwrap()[0].is_integer() {
            let n = pages.fetch_add(1, SeqCst);
            if n == 1 || repeat && n == 5 + 2 + 1 {
                let rows = value.as_array_mut().unwrap()[2].as_array_mut().unwrap();
                assert_eq!(rows.len(), 128);
                rows.drain(..64);
            }
        }
        (status, value)
    }));
    let run = || b.run_replica_sync(credentials.credential_bytes().unwrap(), other.clone(), true, false);
    let error = run().err().unwrap().to_string();
    assert!(error.contains("Invalid reset root"), "{error}");
    assert_eq!(requests.load(SeqCst), 5);
    advance(61_000);
    let resumed = run();
    if repeat {
        assert!(resumed.err().unwrap().to_string().contains("Reset verification failed"));
    } else {
        assert_eq!(resumed.unwrap().pending, 0);
        same_contents(&a, &b);
    }
    assert_eq!(requests.load(SeqCst), 5 + 2 + 5);
}

#[test]
#[ignore]
fn reset_retries_invalid_saved_page() { reset_missing_row(false); }

#[test]
#[ignore]
fn reset_only_retries_invalid_saved_page_once() { reset_missing_row(true); }


fn large_unseen(count: usize, interrupt: bool) {
    let (mut a, mac, dir, group, peer, other) = pair();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    add_unseen_tabs(&peer.0, 0, count);
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    let start = std::time::Instant::now();
    if interrupt {
        let mut commits = 0;
        *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
            if !url.ends_with("/commit") { return false; }
            commits += 1;
            commits == 2
        }));
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        mac.before.lock().unwrap().take();
        a.store.flush().unwrap();
        a = restart(a, &dir, &mac);
        advance(61_000);
        add_unseen_tabs(&peer.0, count, 1);
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
        assert!(peer.0.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"));
        advance(61_000);
    }
    let pending = drain(&a, &mac, &group);
    eprintln!("delete {count} pending {pending} took {:?} limit {:?}", start.elapsed(),
        a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap());
    assert_eq!(pending, 0);
    converge(&a, &mac, &group, &peer, &other);
    eprintln!("converged {count} in {:?}", start.elapsed());
    for w in [&a, &peer.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        for n in 0..count + usize::from(interrupt) {
            let id = format!("unseen-{n:05}");
            assert!(view.items.contains_key(&id) && view.is_archived(&id), "{id}");
        }
    }
}

#[test]
#[ignore]
fn unseen_450() { large_unseen(450, false); }

#[test]
#[ignore]
fn unseen_1500() { large_unseen(1500, false); }

#[test]
#[ignore]
fn unseen_restart() { large_unseen(450, true); }

pub(super) fn gone_tab(w: &WorkspaceStore, name: &str) -> String {
    w.create_tab("w".into(), format!("https://{name}.test/")).unwrap();
    w.store.replica_local().unwrap().selected("w").unwrap().to_owned()
}

fn restore_race(both: bool, nested: bool, newcomer: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let id = gone_tab(&a, "old");
    let mut ids = vec![id.clone()];
    if nested {
        a.create_folder("w".into(), "outer".into(), "Outer".into(), "gone:pinned".into(), 0, vec![id.clone()]).unwrap();
        let pane = gone_tab(&a, "pane");
        ids.push(a.add_split_pane("w".into(), pane, crate::SplitSide::Right).unwrap().split);
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for tab in &ids { a.archive_item("w".into(), tab.clone()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if both {
        a.restore_item("w".into(), id.clone(), None).unwrap();
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    for tab in &ids { b.restore_item("w".into(), tab.clone(), None).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        for tab in &ids { assert!(view.items.contains_key(tab) && view.is_archived(tab), "{tab}"); }
    }
    if nested { return; }
    let (w, m, g) = if newcomer { (&late.0, &third, &late.1) } else { (b, &other, &peer.1) };
    w.restore_item("w".into(), id.clone(), None).unwrap();
    advance(61_000);
    assert_eq!(drain(w, m, g), 0);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    same_contents(&a, &late.0);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.is_archived(&id));
        assert!(view.spaces.iter().any(|s| Some(&s.today) == view.items[&id].membership.parent.as_ref()));
    }
}

#[test]
#[ignore]
fn restore_one() { restore_race(false, false, false); }

#[test]
#[ignore]
fn restore_both() { restore_race(true, false, false); }

#[test]
#[ignore]
fn restore_after_join() { restore_race(false, false, true); }

#[test]
#[ignore]
fn restore_nested() { restore_race(false, true, false); }

#[test]
#[ignore]
fn move_out_before_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_folder("w".into(), "dest".into(), "Dest".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space("w".into(), "gone".into()).unwrap();
    let tabs = [(gone_tab(b, "pinned"), "home:pinned"), (gone_tab(b, "inside"), "dest")];
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    for (id, target) in &tabs { b.move_item("w".into(), id.clone(), (*target).into(), 0, false).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        for (id, target) in &tabs {
            assert!(view.is_archived(id));
            assert_eq!(restore_target(&view, id).as_deref(), Some(*target));
        }
    }
    for (id, _) in &tabs { b.restore_item("w".into(), id.clone(), None).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    same_contents(&a, &late.0);
    for (id, target) in &tabs {
        let view = a.store.replica_local().unwrap();
        assert!(!view.is_archived(id));
        assert_eq!(view.items[id].membership.parent.as_deref(), Some(*target));
    }
}

fn inside_removed_folder(split: bool, pending: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let kept = gone_tab(&a, "kept");
    a.create_folder("w".into(), "outer".into(), "Outer".into(), "home:pinned".into(), 0, vec![]).unwrap();
    let panes = split.then(|| a.add_split_pane("w".into(), kept.clone(), crate::SplitSide::Right).unwrap());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let mut children = vec![kept.clone()];
    let parent = if let Some(s) = &panes {
        children.push(s.pane.clone());
        b.move_item("w".into(), s.split.clone(), "outer".into(), 0, false).unwrap();
        s.split.clone()
    } else {
        b.create_folder("w".into(), "inner".into(), "Inner".into(), "outer".into(), 0, vec![kept.clone()]).unwrap();
        "inner".into()
    };
    a.delete_folder("w".into(), "outer".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    if pending {
        children.push(b.add_split_pane("w".into(), kept.clone(), crate::SplitSide::Right).unwrap().pane);
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert_eq!(view.items[&parent].membership.parent.as_deref(), Some("home:today"));
        assert!(!view.is_archived(&parent));
        for id in &children {
            assert!(!view.is_archived(id));
            assert_eq!(view.items[id].membership.parent.as_ref(), Some(&parent));
        }
    }
    b.move_item("w".into(), parent.clone(), "home:pinned".into(), 0, false).unwrap();
    if split {
        children.push(b.add_split_pane("w".into(), kept.clone(), crate::SplitSide::Right).unwrap().pane);
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert_eq!(view.items[&parent].membership.parent.as_deref(), Some("home:pinned"));
        for id in &children {
            assert!(view.items.contains_key(id) && !view.is_archived(id));
            assert_eq!(view.items[id].membership.parent.as_ref(), Some(&parent));
        }
    }
    let head = relay_head(&mac, &group).0;
    for (store, device, credentials) in [(&a, &mac, &group), (b, &other, &peer.1), (&late.0, &third, &late.1)] {
        advance(63_000);
        assert_eq!(drain(store, device, credentials), 0);
    }
    assert_eq!(relay_head(&mac, &group).0, head);
}

#[test]
#[ignore]
fn split_in_removed_folder() { inside_removed_folder(true, false); }

#[test]
#[ignore]
fn inner_in_removed_folder() { inside_removed_folder(false, false); }

#[test]
#[ignore]
fn legacy_genesis() {
    FIXED_TIME.store(true, SeqCst);
    let (_, _, dir) = populated_workspace(0);
    let path = dir.join("legacy.sqlite");
    rusqlite::Connection::open(&path).unwrap().execute_batch(
        include_str!("../../../ararat-core/tests/fixtures/workspace-0.0.9.sql")).unwrap();
    let mac = Arc::new(Mac::default());
    let a = open(&path, mac.clone());
    a.register_regular_profiles(vec!["Default".into(), "Profile 1".into()]).unwrap();
    let backup = dir.join("legacy-backup").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(tabs(&a).len(), 28);
}

#[test]
#[ignore]
fn rejoin_unsent_restore() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let id = archived(&a, "https://unsent-restore.test/");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.restore_item("w".into(), id.clone(), None).unwrap();
    b.store.flush().unwrap();
    assert!(b.replica_pending().unwrap().edits > 0);
    let floor = collection_floor(&mac, &group);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    for days in [0, 15, 16] {
        advance(days * 86_400_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    assert!(collection_floor(&mac, &group) > floor);
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(
        group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &current), 0);
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    assert!(b.replica_retired().unwrap());
    let b = open(&dir.join("b.sqlite"), other.clone());
    let joined = admit(&a, &mac, &current, &b, &other, dir.join("rejoin").display().to_string());
    install(&joined, &other).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined.1), 0);
    assert_eq!(drain(&a, &mac, &current), 0);
    same_contents(&a, &b);
    let (late, _) = late_join(&a, &mac, &dir, &current, false);
    for w in [&a, &b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(view.items.contains_key(&id) && view.is_archived(&id));
        no_live_item_under_a_removed_space(w);
    }
}

#[test]
#[ignore]
fn restoring_from_a_deleted_space_keeps_the_archive_on_every_mac() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://restored.test".into()).unwrap();
    let id = a.store.replica_local().unwrap().selected("w").unwrap().to_owned();
    a.archive_item("w".into(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let shared = |w: &WorkspaceStore| {
        let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
        let row = rows.iter().find(|(key, _)| key.kind == "item" && key.id == id).unwrap().1;
        let item: serde_json::Value = serde_json::from_slice(row.operation.body.as_deref().unwrap()).unwrap();
        (item["state"].clone(), item["archived_at"].clone(), item["kind"].clone())
    };
    let archived = shared(&a);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    b.restore_item("w".into(), id.clone(), None).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        assert!(w.store.replica_local().unwrap().is_archived(&id));
        assert_eq!(shared(w), archived);
    }
    same_contents(&a, &late.0);
}

fn retention_row(w: &WorkspaceStore, id: &str) -> (Option<u64>, Option<u64>) {
    w.store.with_replica(|r| {
        let rows = r.state().winners();
        let raw = rows[&Key::v1("item", id)].operation.body.as_ref().unwrap();
        let item: ararat_core::sync::records::ItemBody = serde_json::from_slice(raw).unwrap();
        Ok((item.archived_at, item.retention))
    }).unwrap()
}

#[test]
#[ignore]
fn restore_ends_retention_after_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let tab = gone_tab(&a, "plain");
    let inside = gone_tab(&a, "inside");
    a.create_folder("w".into(), "folder".into(), "Folder".into(), "gone:pinned".into(), 0, vec![inside.clone()]).unwrap();
    let pane = gone_tab(&a, "pane");
    let split = a.add_split_pane("w".into(), pane.clone(), crate::SplitSide::Right).unwrap();
    let control = gone_tab(&a, "untouched");
    let roots = [&tab, &inside, &split.split];
    let tabs = [&tab, &inside, &pane, &split.pane];
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for id in roots.into_iter().chain([&control]) { a.archive_item("w".into(), id.clone()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let original = roots.map(|id| retention_row(&a, id));
    let unchanged = retention_row(&a, &control);
    assert!(original.iter().chain([&unchanged]).all(|(at, start)| at.is_some() && start.is_some()));
    advance_364_days(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    let now = NOW.load(SeqCst);
    let due = b.store.with_replica(|r| r.archive_retention(&view, now)).unwrap();
    for id in tabs { assert!((now+1..=now+7*86_400_000).contains(&due.deadlines[id]), "{id}"); }
    for id in roots { b.restore_item("w".into(), id.clone(), None).unwrap(); }
    b.rename_tab("w".into(), control.clone(), "Renamed".into()).unwrap();
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(retention_row(&a, &control), unchanged);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    advance(2 * 86_400_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    same_contents(&a, &late.0);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&control));
        for id in tabs { assert!(view.items.contains_key(id) && view.is_archived(id), "{id}"); }
        for (id, (at, _)) in roots.into_iter().zip(original) {
            assert_eq!(retention_row(w, id), (at, None));
        }
    }
}

#[test]
#[ignore]
fn restore_then_move_after_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let id = archived(&a, "https://moved.test/");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.restore_item("w".into(), id.clone(), None).unwrap();
    b.move_item("w".into(), id.clone(), "home:pinned".into(), 0, false).unwrap();
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(view.is_archived(&id));
        assert_eq!(restore_target(&view, &id).as_deref(), Some("home:pinned"));
    }
    b.restore_item("w".into(), id.clone(), None).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    same_contents(&a, &late.0);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.is_archived(&id));
        assert_eq!(view.items[&id].membership.parent.as_deref(), Some("home:pinned"));
    }
}

fn peer_edits_before_deletion_arrives(count: usize) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_folder("w".into(), "dest".into(), "Dest".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    add_unseen_tabs(b, 0, count);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    let (route, nth) = if count == 2 { ("/slot", 1) } else { ("/commit", 2) };
    let mut seen = 0;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        seen += usize::from(url.ends_with(route));
        url.ends_with(route) && seen == nth
    }));
    assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
    mac.before.lock().unwrap().take();
    advance(400_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    let mut open = (0..count).map(|n| format!("unseen-{n:05}")).filter(|id| !view.is_archived(id));
    let (moved, kept) = (open.next().unwrap(), open.next().unwrap());
    b.move_item("w".into(), moved.clone(), "dest".into(), 0, false).unwrap();
    b.archive_item("w".into(), kept.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let archived = retention_row(b, &kept);
    assert!(archived.1.is_some());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        assert!(!view.is_archived(&moved));
        assert_eq!(view.items[&moved].membership.parent.as_deref(), Some("dest"));
        assert_eq!(retention_row(w, &kept), archived);
        assert_eq!(view.items.keys().filter(|id| id.starts_with("unseen-") && view.is_archived(id)).count(), count - 1);
    }
}

#[test]
#[ignore]
fn peer_edits_before_small_deletion() { peer_edits_before_deletion_arrives(2); }

#[test]
#[ignore]
fn peer_edits_during_large_deletion() { peer_edits_before_deletion_arrives(450); }

#[test]
#[ignore]
fn ten_space_deletions_send_together() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    for n in 0..10 { a.create_space("w".into(), format!("S{n}"), format!("s{n}")).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let unseen: Vec<_> = (0..10).map(|n| {
        b.show_space("w".into(), format!("s{n}")).unwrap();
        gone_tab(b, &format!("unseen{n}"))
    }).collect();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    for n in 0..10 { a.live_delete_space("w".into(), format!("s{n}")).unwrap(); }
    advance(61_000);
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
    advance(3_000);
    mac.log.lock().unwrap().clear();
    let cycle = a.run_replica_sync(keys, mac.clone(), false, false).unwrap();
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    assert_eq!(cycle.pending, 0);
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    converge(&a, &mac, &group, &peer, &other);
    let view = b.store.replica_local().unwrap();
    for id in &unseen { assert!(view.is_archived(id)); }
}

fn rejoin_with_unsent_restore(phrase: bool, delete: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let mut ka = group.credential_bytes().unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let id = archived(&a, "https://keep.test/");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    advance_364_days(&a, &mac, &group, &peer, &other);
    let original = retention_row(b, &id);
    let child = gone_tab(&a, "deleted-folder");
    a.create_folder("w".into(), "removed".into(), "Removed".into(), "gone:pinned".into(), 0, vec![child.clone()]).unwrap();
    let nested = delete.then(|| {
        let inside = gone_tab(&a, "inside");
        a.create_folder("w".into(), "folder".into(), "Folder".into(), "gone:pinned".into(), 0, vec![inside.clone()]).unwrap();
        let pane = gone_tab(&a, "pane");
        let split = a.add_split_pane("w".into(), pane.clone(), crate::SplitSide::Right).unwrap();
        let renamed = gone_tab(&a, "renamed");
        (inside, pane, split, renamed)
    });
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if let Some((_, _, _, renamed)) = &nested {
        b.rename_tab("w".into(), renamed.clone(), "Local name".into()).unwrap();
    }
    let now = NOW.load(SeqCst);
    let view = b.store.replica_local().unwrap();
    let due = b.store.with_replica(|r| r.archive_retention(&view, now)).unwrap().deadlines[&id];
    assert!((now+1..=now+7*86_400_000).contains(&due));
    b.restore_item("w".into(), id.clone(), None).unwrap();
    let extra = delete.then(|| {
        b.show_space("w".into(), "gone".into()).unwrap();
        gone_tab(b, "extra")
    });
    b.store.flush().unwrap();
    assert!(b.replica_pending().unwrap().edits > 0);
    a.delete_folder("w".into(), "removed".into()).unwrap();
    if delete { a.live_delete_space("w".into(), "gone".into()).unwrap(); }
    settle_copy(&a, &mac, &mut ka);
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    settle_copy(&a, &mac, &mut ka);
    assert!(b.run_replica_sync(kb, other.clone(), true, true).is_err());
    let current = restore_replica_group(ka.clone(), mac.clone()).unwrap();
    let backup = dir.join("again").display().to_string();
    kb = if phrase {
        stage_recovery(b, &other, &current, backup, vec![]).unwrap();
        finish_phrase_install(b, &other)
    } else {
        let joined = admit(&a, &mac, &current, b, &other, backup);
        install(&joined, &other).unwrap();
        joined.1.credential_bytes().unwrap()
    };
    settle_copy(b, &other, &mut kb);
    settle_copy(&a, &mac, &mut ka);
    let (late, third) = late_join(&a, &mac, &dir, &current, false);
    settle_copy(b, &other, &mut kb);
    assert!(NOW.load(SeqCst) < due);
    let mut kc = late.1.credential_bytes().unwrap();
    for elapsed in [61_000, 2 * 86_400_000] {
        advance(elapsed);
        settle_copy(b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
        settle_copy(&late.0, &third, &mut kc);
        for (w, used_deleted_space) in [(&a, true), (b, true), (&late.0, false)] {
            let view = w.store.replica_local().unwrap();
            assert!(!view.items.contains_key("removed"));
            assert!(view.is_archived(&child));
            assert_eq!(view.items.values().filter(|i| matches!(&i.kind,
                ararat_core::model::ItemKind::Tab { url, .. } if url == "https://deleted-folder.test/")).count(), 1);
            assert!(view.items.contains_key(&id));
            assert_eq!(view.is_archived(&id), delete);
            assert_eq!(retention_row(w, &id), (if delete { original.0 } else { None }, None));
            assert_eq!(view.items.values().filter(|i| matches!(&i.kind,
                ararat_core::model::ItemKind::Tab { url, .. } if url == "https://keep.test/")).count(), 1);
            if let Some((inside, pane, split, renamed)) = &nested {
                assert!(!view.spaces.iter().any(|s| s.title == "Gone"));
                for item in [inside, pane, &split.split, &split.pane, renamed, extra.as_ref().unwrap()] {
                    assert!(view.items.contains_key(item) && view.is_archived(item), "{item}");
                }
                assert_eq!(view.items[renamed].title.as_deref(), Some("Local name"));
                if used_deleted_space { assert_eq!(view.selected("w"), None); }
            }
        }
        same_contents(&a, b);
        same_contents(&a, &late.0);
    }
    assert!(NOW.load(SeqCst) > due);
}

#[test]
#[ignore]
fn rejoin_restore_by_pairing() { rejoin_with_unsent_restore(false, false); }

#[test]
#[ignore]
fn rejoin_restore_by_phrase() { rejoin_with_unsent_restore(true, false); }

#[test]
#[ignore]
fn rejoin_deleted_space_by_pairing() { rejoin_with_unsent_restore(false, true); }

#[test]
#[ignore]
fn rejoin_deleted_space_by_phrase() { rejoin_with_unsent_restore(true, true); }

#[test]
#[ignore]
fn every_tab_moves_before_the_archive_reservation() {
    let (a, mac, _, group, peer, other) = pair();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    add_unseen_tabs(&peer.0, 0, 450);
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    let mut sender = Some((peer.clone(), other.clone()));
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with("/slot") && let Some(((b, bg, _), platform)) = sender.take() {
            let mut view = b.workspace.lock().unwrap();
            let ops = (0..450).map(|n| {
                let mut tab = view.items[&format!("unseen-{n:05}")].clone();
                tab.membership.previous_parent = tab.membership.parent.replace("home:today".into());
                Op::Put(Record::Item(tab))
            }).collect::<Vec<_>>();
            for op in &ops { view.apply(op); }
            b.store.write_confirmed(ops).unwrap();
            drop(view);
            assert_eq!(drain(&b, &platform, &bg), 0);
        }
        false
    }));
    mac.log.lock().unwrap().clear();
    assert_eq!(drain(&a, &mac, &group), 0);
    mac.before.lock().unwrap().take();
    assert_eq!(mac.log.lock().unwrap().iter().filter(|r| r.2.ends_with("/commit") && r.3 == 200).count(), 1);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let view = a.store.replica_local().unwrap();
    for n in 0..450 {
        let id = format!("unseen-{n:05}");
        assert!(!view.is_archived(&id));
        assert_eq!(view.items[&id].membership.parent.as_deref(), Some("home:today"));
    }
}

#[test]
#[ignore]
fn renamed_tabs_moved_into_a_deleted_space() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "home".into()).unwrap();
    let ids = [gone_tab(&a, "before"), gone_tab(&a, "after")];
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for id in &ids { b.move_item("w".into(), id.clone(), "gone:pinned".into(), 0, false).unwrap(); }
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    a.rename_tab("w".into(), ids[0].clone(), "Renamed".into()).unwrap();
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    a.rename_tab("w".into(), ids[1].clone(), "Renamed".into()).unwrap();
    advance(61_000);
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
    advance(3_000);
    assert_eq!(a.run_replica_sync(keys, mac.clone(), false, false).unwrap().pending, 0);
    no_live_item_under_a_removed_space(&a);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, b] {
        let view = w.store.replica_local().unwrap();
        for id in &ids {
            assert!(view.is_archived(id));
            assert_eq!(view.items[id].title.as_deref(), Some("Renamed"));
            assert!(retention_row(w, id).0.is_some());
        }
    }
}

#[test]
#[ignore]
fn peer_edits_during_large_deletion_behind_a_held_edit() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    a.create_folder("w".into(), "dest".into(), "Dest".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    a.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    import(&a, 500, "pin-named");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(b, &other, &peer.1), 0);
    add_unseen_tabs(b, 0, 900);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    move_folder(&a, &default_pinned(&a));
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    let mut commits = 0;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        commits += usize::from(url.ends_with("/commit"));
        url.ends_with("/commit") && commits == 2
    }));
    assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
    mac.before.lock().unwrap().take();
    advance(400_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    let open: Vec<_> = (0..900).map(|n| format!("unseen-{n:05}")).filter(|id| !view.is_archived(id)).collect();
    assert!((2..900).contains(&open.len()));
    let kept = open.last().unwrap();
    for id in &open[..open.len() - 1] { b.move_item("w".into(), id.clone(), "dest".into(), 0, false).unwrap(); }
    b.archive_item("w".into(), kept.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let time = retention_row(b, kept);
    advance(61_000);
    assert_eq!(finishes(&a, &mac, &group), 1);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    for w in [&a, b] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        for id in &open[..open.len() - 1] { assert_eq!(view.items[id].membership.parent.as_deref(), Some("dest")); assert!(!view.is_archived(id)); }
        assert_eq!(retention_row(w, kept), time);
    }
}

#[test]
#[ignore]
fn held_folder_leaves_a_deleted_space() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    import(&a, 500, "pin-named");
    let space = a.store.replica_local().unwrap().spaces.iter().find(|s| s.pinned == "pin-named").unwrap().id.clone();
    a.show_space(w(), space).unwrap();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    a.move_item(w(), "folder".into(), "gone:pinned".into(), 0, false).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let pinned = default_pinned(&a);
    move_folder(&a, &pinned);
    a.live_delete_space(w(), "gone".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 2);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    assert!(view.spaces.iter().any(|s| s.id == "gone"));
    assert!(!view.is_archived("folder"));
    let before = a.store.replica_local().unwrap();
    let mut after = before.clone();
    for i in 100..260 { after.items.remove(&format!("tab-{i:05}")); }
    a.store.with_replica(|r| r.queue_workspace(&before, &after)).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        assert!(!view.is_archived("folder"));
        assert_eq!(view.items["folder"].membership.parent.as_ref(), Some(&pinned));
    }
}

fn delete_around_archived_folder(outward: bool, action: &str) {
    use ararat_core::model::Lifecycle;
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    if action == "profile" {
        a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    }
    for id in ["keep", "gone"] {
        if action == "profile" {
            a.create_space_in_profile("w".into(), id.into(), id.into(), "Profile 2".into()).unwrap();
        } else {
            a.create_space("w".into(), id.into(), id.into()).unwrap();
        }
    }
    a.show_space("w".into(), "keep".into()).unwrap();
    let old = gone_tab(&a, "prior");
    for (id, parent) in [("parent", "keep:pinned"), ("middle", "parent"),
        ("nested", if outward { "gone:pinned" } else { "middle" })] {
        a.create_folder("w".into(), id.into(), id.into(), parent.into(), 0, vec![]).unwrap();
    }
    a.move_item("w".into(), old.clone(), "parent".into(), 0, false).unwrap();
    a.archive_item("w".into(), old.clone()).unwrap();
    let populate = |w: &WorkspaceStore| {
        let tab = gone_tab(w, "inside");
        w.rename_tab("w".into(), tab.clone(), "Inside".into()).unwrap();
        w.move_item("w".into(), tab.clone(), "nested".into(), 0, false).unwrap();
        let pane = gone_tab(w, "pane");
        w.move_item("w".into(), pane.clone(), "nested".into(), 0, false).unwrap();
        let split = w.add_split_pane("w".into(), pane.clone(), crate::SplitSide::Right).unwrap();
        (tab, pane, split)
    };
    let prior = (!outward).then(|| populate(&a));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (tab, pane, split) = prior.unwrap_or_else(|| populate(b));
    b.move_item("w".into(), "nested".into(), if outward { "middle" } else { "gone:pinned" }.into(), 0, false).unwrap();
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    if outward { assert_eq!(drain(b, &other, &peer.1), 0); }
    converge(&a, &mac, &group, &peer, &other);
    let before = a.store.replica_local().unwrap();
    assert_eq!(before.items["nested"].membership.parent.as_deref(), Some("middle"));
    assert_eq!(before.items["nested"].lifecycle, Lifecycle::Archived);
    let tabs = [&tab, &pane, &split.pane];
    for id in tabs {
        assert!(before.is_archived(id));
        assert!(matches!(before.items[id].lifecycle, Lifecycle::Open | Lifecycle::Unloaded));
    }
    let original = retention_row(&a, &old);
    let ancestor = retention_row(&a, "nested").1;
    advance(86_400_000);
    let deletion = NOW.load(SeqCst);
    let mut concurrent = None;
    match action {
        "folder" | "same" | "inner" => {
            a.delete_folder("w".into(), "parent".into()).unwrap();
            if action != "folder" {
                advance(61_000);
                let folder = if action == "same" { "parent" } else { "nested" };
                b.delete_folder("w".into(), folder.into()).unwrap();
                concurrent = Some(b.store.replica_local().unwrap().items[&tab].lifecycle_changed_at);
            }
        }
        "space" | "profile" => {
            a.live_delete_space("w".into(), "keep".into()).unwrap();
            if action == "profile" {
                let preview = a.preview_profile_deletion("Profile 2".into(), vec![]).unwrap();
                a.begin_profile_deletion(preview).unwrap();
                a.finish_profile_deletion("Profile 2".into()).unwrap();
            }
        }
        "clear" => {
            let list = a.replica_clear_archive_preview("w".into()).unwrap();
            for id in tabs { assert!(list.iter().any(|i| i.id == *id)); }
            a.confirm_replica_clear_archive("w".into(), list).unwrap();
        }
        "expiry" => {
            advance_364_days(&a, &mac, &group, &peer, &other);
            advance(2 * 86_400_000);
        }
        _ => unreachable!(),
    }
    let changed = a.store.replica_local().unwrap();
    changed.check_tree().unwrap();
    let a = restart(a, &dir, &mac);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    same_contents(&a, b);
    same_contents(&a, &late.0);
    for w in [&a, b, &late.0] {
        let view = w.store.replica_local().unwrap();
        view.check_tree().unwrap();
        for id in tabs {
            if action == "clear" {
                assert!(!view.items.contains_key(id));
                continue;
            }
            assert!(view.is_archived(id));
            assert_eq!(view.items[id].kind, before.items[id].kind);
            assert_eq!(view.items[id].profile_id, before.items[id].profile_id);
        }
        if action == "expiry" { assert!(!view.items.contains_key(&old)); }
        if matches!(action, "folder" | "same" | "inner") {
            assert_eq!(ancestor.is_some(), outward);
            assert_eq!(retention_row(w, &old), original);
            for id in [&tab, &split.split] {
                let item = &view.items[id];
                assert_eq!(item.lifecycle, Lifecycle::Archived);
                assert_eq!(item.membership.parent, None);
                assert!(item.lifecycle_changed_at == changed.items[&tab].lifecycle_changed_at
                    || concurrent == Some(item.lifecycle_changed_at));
                let (at, marker) = retention_row(w, id);
                assert_eq!(at, Some(item.lifecycle_changed_at));
                assert_eq!((at, marker), retention_row(&a, id));
                if outward {
                    assert!(marker == Some(deletion) || concurrent.is_some() && marker == Some(deletion + 61_000));
                } else {
                    assert_eq!(marker, None);
                }
            }
            for id in [&pane, &split.pane] {
                assert_eq!(view.items[id].membership.parent.as_ref(), Some(&split.split));
            }
        }
    }
}

#[test]
#[ignore]
fn delete_after_moving_out_of_deleted_space() { delete_around_archived_folder(true, "folder"); }

#[test]
#[ignore]
fn delete_after_moving_into_deleted_space() { delete_around_archived_folder(false, "folder"); }

#[test]
#[ignore]
fn delete_space_around_archived_folder() { delete_around_archived_folder(false, "space"); }

#[test]
#[ignore]
fn clear_inherited_archive() { delete_around_archived_folder(false, "clear"); }

#[test]
#[ignore]
fn expire_inherited_archive() { delete_around_archived_folder(false, "expiry"); }

#[test]
#[ignore]
fn delete_profile_around_archived_folder() { delete_around_archived_folder(false, "profile"); }

#[test]
#[ignore]
fn invalid_edit_holds_the_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    import(&a, 500, "pin-named");
    let space = a.store.replica_local().unwrap().spaces.iter().find(|s| s.pinned == "pin-named").unwrap().id.clone();
    a.show_space("w".into(), space).unwrap();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.move_item("w".into(), "folder".into(), "gone:pinned".into(), 0, false).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let id = gone_tab(&a, "blocked");
    a.create_space("w".into(), "Free".into(), "free".into()).unwrap();
    a.show_space("w".into(), "free".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);

    let before = a.store.replica_local().unwrap();
    let mut invalid = before.clone();
    invalid.items.get_mut(&id).unwrap().membership.parent = Some("unknown".into());
    a.store.with_replica(|r| r.queue_workspace(&before, &invalid)).unwrap();
    a.live_delete_space("w".into(), "gone".into()).unwrap();

    let check = |a: &Arc<WorkspaceStore>| {
        advance(61_000);
        let (tx, rx) = std::sync::mpsc::channel();
        let (store, platform, keys) = (a.clone(), mac.clone(), group.credential_bytes().unwrap());
        let worker = std::thread::spawn(move || {
            tx.send(store.run_replica_sync(keys, platform, true, false).unwrap().pending).unwrap();
        });
        let pending = rx.recv_timeout(std::time::Duration::from_secs(40)).expect("sync panicked or did not return");
        worker.join().unwrap();
        assert_eq!(pending, 2);
        let status = a.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.pending.edits, 2);
        assert_eq!(status.limit, Some(ararat_core::sync::replica::Limit::Validation));
        assert_eq!(drain(b, &other, &peer.1), 0);
        assert!(b.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"));
    };
    check(&a);
    let a = restart(a, &dir, &mac);
    check(&a);
    a.show_space("w".into(), "free".into()).unwrap();
    let free = gone_tab(&a, "unrelated");
    check(&a);
    assert!(b.store.replica_local().unwrap().items.contains_key(&free));

    a.delete_archive_item("w".into(), id.clone()).unwrap();
    advance(61_000);
    assert_eq!(finishes(&a, &mac, &group), 0);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    assert!(!view.spaces.iter().any(|s| s.id == "gone"));
    assert!(!view.items.contains_key(&id));
    same_contents(&a, b);
}

#[test]
#[ignore]
fn delete_same_folder_concurrently() { delete_around_archived_folder(true, "same"); }

#[test]
#[ignore]
fn delete_inner_folder_concurrently() { delete_around_archived_folder(true, "inner"); }

fn exempt_folder(subfolder: bool, siblings: usize) -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>) {
    FIXED_TIME.store(true, SeqCst);
    let w = || "w".to_owned();
    let (a, mac, dir) = populated_workspace(3);
    a.register_regular_profiles(vec!["Default".into(), "Profile 1".into()]).unwrap();
    let load = |json: &str| {
        assert!(a.import_arc_sidebar(w(), json.into(), None, None, None, None, None).unwrap().workspace_refusal.is_none());
    };
    load(include_str!("../../tests/folder/outer.json"));
    a.live_delete_space(w(), "space-x".into()).unwrap();
    load(include_str!("../../tests/folder/without-inner.json"));
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../../tests/folder/new-profile.json")).unwrap();
    let items = data["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
    if subfolder {
        items[5]["childrenIds"] = serde_json::json!(["arc-tab", "sub"]);
        items[9]["parentID"] = serde_json::json!("sub");
        items.extend([serde_json::json!("sub"), serde_json::json!({
            "id":"sub","parentID":"arc-inner","childrenIds":["arc-new"],"title":"Sub","data":{"list":{}}
        })]);
    }
    for i in 0..siblings {
        let id = serde_json::json!(format!("ordinary-{i}"));
        items[3]["childrenIds"].as_array_mut().unwrap().push(id.clone());
        items.extend([id.clone(), serde_json::json!({
            "id":id,"parentID":"arc-outer","childrenIds":[],
            "data":{"tab":{"savedURL":format!("https://ordinary.test/{i}")}}
        })]);
    }
    load(&data.to_string());
    let backup = dir.join("before").display().to_string();
    let g = a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request = &g.genesis.request;
    let proof = encode(&array([request.value(), bytes(request.sign(&OPERATOR))]));
    let group = g.confirm_replica_provision(public_key(&OPERATOR).to_vec(), proof, mac.clone()).unwrap();
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    let before = a.store.replica_local().unwrap();
    assert!(before.is_archived("arc-new"));
    assert_eq!(before.items["arc-new"].lifecycle, ararat_core::model::Lifecycle::Unloaded);
    (a, mac, dir, group)
}

#[test]
#[ignore]
fn exempt_parent_stays() {
    let (a, mac, _, group) = exempt_folder(true, 0);
    a.delete_folder("w".into(), "sub".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert!(a.store.replica_local().unwrap().items.contains_key("arc-inner"));
    assert_eq!(retention_row(&a, "arc-new").1, None);
}

#[test]
#[ignore]
fn exempt_tab_restored_then_archived() {
    let (a, mac, _, group) = exempt_folder(false, 0);
    a.delete_folder("w".into(), "arc-outer".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(retention_row(&a, "arc-new").1, None);
    a.restore_item("w".into(), "arc-new".into(), None).unwrap();
    a.archive_item("w".into(), "arc-new".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert!(retention_row(&a, "arc-new").1.is_some());
}

fn concurrent_exempt_deletion(held: bool) {
    let (a, mac, dir, group) = exempt_folder(false, if held { 500 } else { 1 });
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    install(&peer, &other).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    if held {
        let pinned = "home:pinned".to_owned();
        let mut live = a.workspace.lock().unwrap();
        let profile = live.logical_profile_id("Default");
        let mut ops = vec![];
        for item in live.items.values() {
            if matches!(item.id.as_str(), "arc-outer" | "arc-inner" | "arc-new")
                || item.id.starts_with("ordinary-")
            {
                let mut item = item.clone();
                item.profile_id = profile;
                if item.id == "arc-outer" {
                    item.membership.parent = Some(pinned.clone());
                }
                ops.push(Op::Put(Record::Item(item)));
            }
        }
        for op in &ops { live.apply(op); }
        a.store.write_confirmed(ops).unwrap();
        drop(live);
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 1);
    }
    b.delete_folder("w".into(), "arc-outer".into()).unwrap();
    advance(61_000);
    a.delete_folder("w".into(), "arc-outer".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &b] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key("arc-outer"));
        assert!(view.is_archived("arc-new") && view.is_archived("ordinary-0"));
        assert_eq!(retention_row(store, "arc-new").1, None);
        assert!(retention_row(store, "ordinary-0").1.is_some());
    }
}

#[test]
#[ignore]
fn both_delete_exempt_folder() { concurrent_exempt_deletion(false); }

#[test]
#[ignore]
fn both_delete_exempt_folder_during_hold() { concurrent_exempt_deletion(true); }

#[test]
#[ignore]
fn delete_folder_keeps_an_exempt_tab() {
    let w = || "w".to_owned();
    let (a, mac, _, group) = exempt_folder(false, 0);
    a.delete_folder(w(), "arc-outer".into()).unwrap();
    let new = gone_tab(&a, "new");
    a.archive_item(w(), new.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(retention_row(&a, "arc-new").1, None);
    assert!(retention_row(&a, &new).1.is_some());
    for _ in 0..27 {
        advance(14 * 86_400_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let view = a.store.replica_local().unwrap();
    assert!(view.is_archived("arc-new"));
    assert!(!view.items.contains_key(&new));
}

#[path = "legacy_tree_test.rs"]
mod legacy_tree;

fn nested_hold(depth: usize, first: &str, expiry: Option<bool>, n: usize) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    import(&a, n, "pin-named");
    let space = a.store.replica_local().unwrap().spaces.iter().find(|s| s.pinned == "pin-named").unwrap().id.clone();
    a.show_space(w(), space).unwrap();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    let mut parent = "gone:pinned".to_owned();
    for i in 0..depth {
        let id = format!("outer-{i}");
        a.create_folder(w(), id.clone(), id.clone(), parent, 0, vec![]).unwrap();
        parent = id;
    }
    a.move_item(w(), "folder".into(), parent, 0, false).unwrap();
    a.create_space(w(), "Free".into(), "free".into()).unwrap();
    a.show_space(w(), "gone".into()).unwrap();
    let control = gone_tab(&a, "control");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let pinned = default_pinned(&a);
    move_folder(&a, &pinned);
    if first != "space" {
        if first == "delete" || first == "together" {
            a.delete_folder(w(), "outer-0".into()).unwrap();
        } else {
            let mut live = a.workspace.lock().unwrap();
            let mut deleted = live.clone();
            let ops: Vec<_> = deleted.delete_space("gone").unwrap().into_iter()
                .filter(|op| matches!(op, Op::Put(Record::Item(item)) if item.id == "outer-0")).collect();
            assert_eq!(ops.len(), 1);
            live.apply(&ops[0]);
            a.store.write_confirmed(ops).unwrap();
        }
        if first != "together" {
            advance(61_000);
            assert!(drain(&a, &mac, &group) > 0);
            assert_eq!(drain(b, &other, &peer.1), 0);
            assert!(!b.store.replica_local().unwrap().is_archived("folder"));
        }
    }
    a.archive_item(w(), control.clone()).unwrap();
    a.live_delete_space(w(), "gone".into()).unwrap();
    a.live_delete_space(w(), "free".into()).unwrap();
    advance(61_000);
    assert!(drain(&a, &mac, &group) > 0);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert!(!b.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "free"));
    let a = restart(a, &dir, &mac);
    let exposed = b.store.replica_local().unwrap().is_archived("folder");
    if first == "space" {
        assert!(b.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"));
    }
    if let Some(a_first) = expiry {
        advance_364_days(&a, &mac, &group, &peer, &other);
        advance(2 * 86_400_000);
        if a_first { drain(&a, &mac, &group); }
    } else {
        b.show_space(w(), "named".into()).unwrap();
        let list = b.replica_clear_archive_preview(w()).unwrap();
        assert!(list.iter().any(|i| i.id == control));
        b.confirm_replica_clear_archive(w(), list).unwrap();
    }
    advance(61_000);
    drain(b, &other, &peer.1);
    advance(61_000);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        let left = (0..n).filter(|i| view.items.contains_key(&format!("tab-{i:05}"))).count();
        assert_eq!(left, n, "depth={depth} first={first} expiry={expiry:?} exposed={exposed}");
        assert!(!view.is_archived("folder"));
        assert!(!view.items.contains_key(&control));
        view.check_tree().unwrap();
    }
    assert!(!exposed);
    assert!(a.replica_pending().unwrap().edits > 0);
    let mut live = a.workspace.lock().unwrap();
    let mut ops = Vec::new();
    for i in 0..n-300 {
        let mut item = live.items[&format!("tab-{i:05}")].clone();
        item.membership.parent = Some(pinned.clone());
        ops.push(Op::Put(Record::Item(item)));
    }
    for op in &ops { live.apply(op); }
    a.store.write_confirmed(ops).unwrap();
    drop(live);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!((0..n).all(|i| view.items.contains_key(&format!("tab-{i:05}"))));
    }
    a.archive_item(w(), "tab-00000".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "default".into()).unwrap();
    let clear = b.replica_clear_archive_preview(w()).unwrap();
    assert!(clear.iter().any(|i| i.id == "tab-00000"));
    b.confirm_replica_clear_archive(w(), clear).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    for store in [&a, b, &late.0] {
        same_contents(&a, store);
        let view = store.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        assert_eq!(view.items["folder"].membership.parent.as_ref(), Some(&pinned));
        assert!(!view.items.contains_key("tab-00000"));
        assert!((1..n).all(|i| view.items.contains_key(&format!("tab-{i:05}"))));
        assert_eq!(store.replica_pending().unwrap().edits, 0);
        view.check_tree().unwrap();
    }
}

#[test]
#[ignore]
fn held_clear_0() { nested_hold(0, "space", None, 500); }

#[test]
#[ignore]
fn held_clear_1() { nested_hold(1, "space", None, 500); }

#[test]
#[ignore]
fn held_peer_1() { nested_hold(1, "space", Some(false), 500); }

#[test]
#[ignore]
fn held_local_1() { nested_hold(1, "space", Some(true), 500); }

#[test]
#[ignore]
fn held_archive_1() { nested_hold(1, "archive", None, 500); }

#[test]
#[ignore]
fn held_clear_2() { nested_hold(2, "space", None, 500); }

#[test]
#[ignore]
fn held_delete_2() { nested_hold(2, "delete", None, 500); }

#[test]
#[ignore]
fn held_archive_2() { nested_hold(2, "archive", None, 500); }

#[test]
#[ignore]
fn held_delete_together_2() { nested_hold(2, "together", None, 500); }

type HeldSpace = (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, AdmittedPeer, Arc<Mac>);
fn folder_in_deleted_space(depth: usize) -> HeldSpace {
    let (a, mac, dir, group, peer, other) = pair();
    let w = || "w".to_owned();
    import(&a, 500, "pin-named");
    a.show_space(w(), "named".into()).unwrap();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    let mut parent = "gone:pinned".to_owned();
    for i in 0..depth {
        let id = format!("outer-{i}");
        a.create_folder(w(), id.clone(), id.clone(), parent, 0, vec![]).unwrap();
        parent = id;
    }
    a.move_item(w(), "folder".into(), parent, 0, false).unwrap();
    (a, mac, dir, group, peer, other)
}

fn add_tabs(a: &WorkspaceStore, parent: &str, prefix: &str, n: usize) {
    let mut live = a.workspace.lock().unwrap();
    let ops: Vec<_> = (0..n).map(|i| {
        let mut item = live.items["tab-00000"].clone();
        item.id = format!("{prefix}-{i:05}");
        item.profile_id = live.items[parent].profile_id;
        item.membership.parent = Some(parent.into());
        Op::Put(Record::Item(item))
    }).collect();
    for op in &ops { live.apply(op); }
    a.store.write_confirmed(ops).unwrap();
}

fn release_held_folder(a: &WorkspaceStore) {
    let pinned = default_pinned(a);
    let mut live = a.workspace.lock().unwrap();
    let ops: Vec<_> = (0..200).map(|i| {
        let mut item = live.items[&format!("tab-{i:05}")].clone();
        item.membership.parent = Some(pinned.clone());
        Op::Put(Record::Item(item))
    }).collect();
    for op in &ops { live.apply(op); }
    a.store.write_confirmed(ops).unwrap();
}

fn keeps_held_tabs(w: &WorkspaceStore) {
    let view = w.store.replica_local().unwrap();
    assert!((0..500).all(|i| view.items.contains_key(&format!("tab-{i:05}"))));
    assert!(!view.is_archived("folder"));
    view.check_tree().unwrap();
}

fn moves_inside_deleted_space(swap: bool, n: usize) {
    let (a, mac, _dir, group, peer, other) = folder_in_deleted_space(1);
    let w = || "w".to_owned();
    for id in ["left", "right"] {
        a.create_folder(w(), id.into(), id.into(), if swap { "gone:pinned" } else { "outer-0" }.into(), 1, vec![]).unwrap();
    }
    add_tabs(&a, "left", "x", n);
    if swap { add_tabs(&a, "right", "y", n); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    move_folder(&a, &default_pinned(&a));
    for i in 0..n {
        a.move_item(w(), format!("x-{i:05}"), "right".into(), 0, false).unwrap();
        if swap { a.move_item(w(), format!("y-{i:05}"), "left".into(), 0, false).unwrap(); }
    }
    a.live_delete_space(w(), "gone".into()).unwrap();
    advance(61_000);
    assert!(drain(&a, &mac, &group) > 0);
    drain(&peer.0, &other, &peer.1);
    keeps_held_tabs(&peer.0);
    release_held_folder(&a);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        keeps_held_tabs(store);
        let view = store.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "gone"));
        assert!((0..n).all(|i| view.is_archived(&format!("x-{i:05}"))));
    }
}

#[test]
#[ignore]
fn held_moves_inside_outer_folder() { moves_inside_deleted_space(false, 500); }

#[test]
#[ignore]
fn held_swap_between_folders() { moves_inside_deleted_space(true, 300); }

fn wrapped_before_deletion(depth: usize, wrapped_first: bool) {
    let (a, mac, dir, group, peer, other) = folder_in_deleted_space(depth);
    let b = &peer.0;
    let w = || "w".to_owned();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "gone".into()).unwrap();
    let wrap = || {
        b.create_folder(w(), "wrap".into(), "wrap".into(), "gone:pinned".into(), 0, vec![]).unwrap();
        b.move_item(w(), if depth == 0 { "folder" } else { "outer-0" }.into(), "wrap".into(), 0, false).unwrap();
        advance(61_000);
        assert_eq!(drain(b, &other, &peer.1), 0);
    };
    let send = || {
        for _ in 0..2 {
            advance(61_000);
            assert!(drain(&a, &mac, &group) > 0);
        }
        drain(b, &other, &peer.1);
        keeps_held_tabs(b);
    };
    move_folder(&a, &default_pinned(&a));
    if wrapped_first { wrap(); }
    a.live_delete_space(w(), "gone".into()).unwrap();
    if !wrapped_first { send(); wrap(); }
    send();
    b.show_space(w(), "named".into()).unwrap();
    let list = b.replica_clear_archive_preview(w()).unwrap();
    if !list.is_empty() { b.confirm_replica_clear_archive(w(), list).unwrap(); }
    for _ in 0..2 {
        advance(61_000);
        drain(b, &other, &peer.1);
        drain(&a, &mac, &group);
    }
    for store in [&a, b] { keeps_held_tabs(store); }
    release_held_folder(&a);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for store in [&a, b, &late.0] {
        keeps_held_tabs(store);
        assert!(!store.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"));
    }
}

#[test]
#[ignore]
fn held_wrap_after_deletion_0() { wrapped_before_deletion(0, false); }

#[test]
#[ignore]
fn held_wrap_after_deletion_1() { wrapped_before_deletion(1, false); }

#[test]
#[ignore]
fn held_wrap_before_deletion_0() { wrapped_before_deletion(0, true); }

#[test]
#[ignore]
fn held_wrap_before_deletion_1() { wrapped_before_deletion(1, true); }

fn repair_with_held_folder(inside: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    import(&a, 500, "pin-named");
    a.show_space(w(), "default".into()).unwrap();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    a.create_folder(w(), "outer-0".into(), "Outer".into(), "gone:pinned".into(), 0, vec![]).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "gone".into()).unwrap();
    let watch = ["gone:pinned", "outer-0"].map(|parent| {
        let id = gone_tab(b, "foreign");
        b.move_item(w(), id.clone(), parent.into(), 0, false).unwrap();
        id
    });
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    {
        let mut live = a.workspace.lock().unwrap();
        let mut space = live.spaces.iter().find(|s| s.id == "gone").unwrap().clone();
        space.profile = live.spaces.iter().find(|s| s.id == "named").unwrap().profile.clone();
        let mut outer = live.items["outer-0"].clone();
        outer.profile_id = live.items["folder"].profile_id;
        let ops = vec![Op::Put(Record::Space(space)), Op::Put(Record::Item(outer))];
        for op in &ops { live.apply(op); }
        a.store.write_confirmed(ops).unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let check = |store: &WorkspaceStore| {
        keeps_held_tabs(store);
        let view = store.store.replica_local().unwrap();
        for id in &watch {
            assert!(!view.is_archived(id));
            assert_ne!(view.items[id].profile_id, view.items["pin-named"].profile_id);
            assert_ne!(view.space_of(id).unwrap().id, "gone");
        }
    };
    check(&a);
    if inside { a.move_item(w(), "folder".into(), "outer-0".into(), 0, false).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    move_folder(&a, &default_pinned(&a));
    a.live_delete_space(w(), "gone".into()).unwrap();
    advance(61_000);
    assert!(drain(&a, &mac, &group) > 0);
    drain(b, &other, &peer.1);
    check(b);
    assert_eq!(b.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"), inside);
    let (c, third) = second(&dir, "during");
    let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-during").display().to_string());
    install(&joined, &third).unwrap();
    drain(&c, &third, &joined.1);
    check(&c);
    release_held_folder(&a);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for store in [&a, b, &late.0] {
        check(store);
        assert!(!store.store.replica_local().unwrap().spaces.iter().any(|s| s.id == "gone"));
    }
}

#[test]
#[ignore]
fn held_folder_elsewhere_lets_a_repair_through() { repair_with_held_folder(false); }

#[test]
#[ignore]
fn held_folder_releases_a_waiting_repair() { repair_with_held_folder(true); }

#[test]
#[ignore]
fn random_nested_hold() {
    let seed = std::env::var("ARARAT_RANDOM_SEED").unwrap_or_else(|_| "90350".into()).parse::<u64>().unwrap();
    let mut rng = Dice(seed.wrapping_mul(7919).wrapping_add(1));
    let depth = rng.gen_range(1..6) as usize;
    let n = rng.gen_range(490..601) as usize;
    let first = if rng.gen_bool(0.25) { "archive" } else { "space" };
    eprintln!("seed={seed} depth={depth} tabs={n} first={first}");
    nested_hold(depth, first, None, n);
}

fn lost_notices(store: &WorkspaceStore) -> Vec<(String, String)> {
    use ararat_core::sync::replica::{Notice, RestoreLoss};
    store.store.with_replica(|r| Ok(r.notices().iter().filter_map(|notice| match notice {
        Notice::RestoreDiscarded { title, url: Some(url), reason: RestoreLoss::RemoteDeletion, .. } =>
            Some((title.clone(), url.clone())),
        _ => None,
    }).collect())).unwrap()
}

fn lost_offline_edit(edit: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    let source = a.store.replica_local().unwrap().shown_space("w").unwrap().to_owned();
    let target = a.store.replica_local().unwrap().spaces.iter().find(|s| s.id == source).unwrap().pinned.clone();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    a.show_space(w(), "gone".into()).unwrap();
    let id = gone_tab(&a, "lost");
    let inside = gone_tab(&a, "inside");
    let children = if edit == "folder" { vec![id.clone()] } else { vec![] };
    a.create_folder(w(), "small".into(), "Small".into(), "gone:pinned".into(), 0, children).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    a.rename_tab(w(), id.clone(), "Renamed".into()).unwrap();
    if edit != "rename" {
        let moved = if edit == "folder" { "small".to_owned() } else { id.clone() };
        a.move_item(w(), moved, target, 0, false).unwrap();
    }
    if edit == "own" {
        a.archive_item(w(), id.clone()).unwrap();
        a.delete_archive_item(w(), id.clone()).unwrap();
    }
    if edit == "tab" {
        a.move_item(w(), inside, "small".into(), 0, false).unwrap();
    }
    b.live_delete_space(w(), "gone".into()).unwrap();
    b.show_space(w(), source).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    let list = b.replica_clear_archive_preview(w()).unwrap();
    b.confirm_replica_clear_archive(w(), list).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    drain(&a, &mac, &group);
    converge(&a, &mac, &group, &peer, &other);
    let expected = if matches!(edit, "rename" | "tab" | "folder") {
        vec![("Renamed".to_owned(), "https://lost.test/".to_owned())]
    } else { vec![] };
    assert!(!a.store.replica_local().unwrap().items.contains_key(&id));
    assert_eq!(lost_notices(&a), expected);
    assert!(lost_notices(b).is_empty());
    let a = restart(a, &dir, &mac);
    drain(&a, &mac, &group);
    assert_eq!(lost_notices(&a), expected);
}

#[test]
#[ignore]
fn lost_offline_tab() { lost_offline_edit("tab"); }

#[test]
#[ignore]
fn lost_offline_folder() { lost_offline_edit("folder"); }

#[test]
#[ignore]
fn lost_rename_only() { lost_offline_edit("rename"); }

#[test]
#[ignore]
fn lost_own_deletion() { lost_offline_edit("own"); }

#[test]
#[ignore]
fn lost_held_folder() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    import(&a, 500, "pin-named");
    let source = a.store.replica_local().unwrap().spaces.iter().find(|s| s.pinned == "pin-named").unwrap().id.clone();
    a.show_space(w(), source.clone()).unwrap();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    a.move_item(w(), "folder".into(), "gone:pinned".into(), 0, false).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    move_folder(&a, &default_pinned(&a));
    advance(61_000);
    assert!(drain(&a, &mac, &group) > 0);
    b.live_delete_space(w(), "gone".into()).unwrap();
    b.show_space(w(), source).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    drain(&a, &mac, &group);
    assert!(lost_notices(&a).is_empty());
    advance_364_days(&a, &mac, &group, &peer, &other);
    advance(2 * 86_400_000);
    drain(b, &other, &peer.1);
    drain(&a, &mac, &group);
    let mut shown = lost_notices(&a);
    shown.sort();
    let expected: Vec<_> = (0..500).map(|i| (format!("Article number tab-{i:05}"), format!("https://example.com/articles/tab-{i:05}"))).collect();
    assert_eq!(shown.len(), 500);
    assert_eq!(shown, expected);
    assert!(lost_notices(b).is_empty());
    let a = restart(a, &dir, &mac);
    drain(&a, &mac, &group);
    assert_eq!(lost_notices(&a).len(), 500);
}

#[test]
#[ignore]
fn repaired_tab_is_protected_locally() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a,&mac,&group,&peer,&other);
    let id = insert_tab(&peer.0,0);
    let pin = insert_tab(&peer.0,1);
    peer.0.show_space("w".into(),"home".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&peer.0,&other,&peer.1),0);
    import(&a,1,"pin-default");
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    let local = a.store.replica_local().unwrap();
    assert!(a.store.with_replica(|r| Ok(r.state().winners().keys().all(|key| key.kind != "repaired_today"))).unwrap());
    let at = local.repaired_today[&id];
    assert!(at.abs_diff(NOW.load(SeqCst)) < 600_000);
    let mut view = local.clone();
    view.windows.clear();
    view.last_selected.insert(id.clone(), 1);
    let mut old = view.clone();
    old.repaired_today.clear();
    assert_eq!(ararat_core::sync::records::project(&view).unwrap(),ararat_core::sync::records::project(&old).unwrap());
    assert!(!view.to_ops().iter().any(|op| matches!(op, Op::Put(Record::RepairedToday { .. }))));
    old.auto_archive(at+1).unwrap();
    assert!(old.is_archived(&id));
    view.auto_archive(at+1).unwrap();
    assert!(!view.is_archived(&id));
    let a=restart(a,&dir,&mac);
    assert_eq!(a.store.replica_local().unwrap().repaired_today[&id],at);
    peer.0.rename_folder("w".into(),"folder".into(),"New".into()).unwrap();
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    assert_eq!(a.store.replica_local().unwrap().repaired_today[&id],at);
    assert_eq!(a.replica_pending().unwrap().edits,0);
    a.move_item("w".into(),pin.clone(),"pin-named".into(),0,false).unwrap();
    a.store.flush().unwrap();
    assert!(!a.store.replica_local().unwrap().repaired_today.contains_key(&pin));
    peer.0.archive_item("w".into(),id.clone()).unwrap();
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    let v=a.store.replica_local().unwrap();
    assert!(v.is_archived(&id));
    assert!(!v.repaired_today.contains_key(&id));
    peer.0.delete_archive_item("w".into(),id.clone()).unwrap();
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    let v=a.store.replica_local().unwrap();
    assert!(!v.items.contains_key(&id) && !v.repaired_today.contains_key(&id));
}

fn detached_user_tab(space: bool, expire: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    peer.0.schedule_replica(peer.1.credential_bytes().unwrap(), other.clone(), false).unwrap();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let child = insert_tab(&peer.0, 0);
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    import(&a, 1, "pin-default");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let check = |w: &WorkspaceStore| {
        let v = w.store.replica_local().unwrap();
        assert_eq!(v.items[&child].membership.parent.as_deref(), Some("today-named"));
        assert_eq!(v.items[&child].profile_id, v.items["today-named"].profile_id);
        assert!(!v.is_archived(&child));
    };
    check(&a);
    let w = || "w".to_string();
    a.show_space(w(), "default".into()).unwrap();
    if space { a.live_delete_space(w(), "default".into()).unwrap(); }
    else { a.delete_folder(w(), "folder".into()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    check(&a);
    check(&peer.0);
    if expire {
        advance_364_days(&a, &mac, &group, &peer, &other);
        advance(2 * 86_400_000);
    } else {
        peer.0.show_space(w(), if space { "home" } else { "default" }.into()).unwrap();
        let clear = peer.0.replica_clear_archive_preview(w()).unwrap();
        eprintln!("clear={:?}",clear.iter().map(|x| &x.id).collect::<Vec<_>>());
        assert!(!clear.iter().any(|x| x.id==child));
        assert!(!clear.is_empty());
        peer.0.confirm_replica_clear_archive(w(), clear).unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    check(&a);
    check(&peer.0);
    assert!(!a.store.replica_local().unwrap().items.contains_key("tab-00000"));
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    check(&late.0);
}

#[test]
#[ignore]
fn foreign_folder_clear() { detached_user_tab(false, false); }
#[test]
#[ignore]
fn foreign_space_clear() { detached_user_tab(true, false); }
#[test]
#[ignore]
fn foreign_folder_expire() { detached_user_tab(false, true); }
#[test]
#[ignore]
fn foreign_space_expire() { detached_user_tab(true, true); }

#[test]
#[ignore]
fn missing_new_parent_row() {
    let (a, mac, _, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let child = insert_tab(&peer.0, 0);
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    import(&a, 1, "pin-default");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let name = ararat_core::sync::crypto::item::ItemKeys::new(&group.secrets.content, group.epoch.group(), 1).name("item", "folder");
    *other.omit_item.lock().unwrap() = Some(name);
    let before = peer.0.store.replica_local().unwrap();
    let err = peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(),other.clone(),true,false).err().unwrap();
    assert!(format!("{err:?}").contains("Missing or extra state rows"));
    assert!(other.omit_item.lock().unwrap().is_none());
    assert_eq!(before,peer.0.store.replica_local().unwrap());
    advance(61_000);
    assert_eq!(drain(&peer.0,&other,&peer.1),0);
    assert_eq!(peer.0.store.replica_local().unwrap().items[&child].membership.parent.as_deref(),Some("today-named"));
}
fn missing_current_parent(reset: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let (j, m) = if reset {
        peer.0.create_tab("w".into(),"https://offline.test/".into()).unwrap();
        peer.0.store.flush().unwrap();
        import(&a,1,"pin-default");
        assert_eq!(drain(&a,&mac,&group),0);
        for days in [15,16] {
            advance(days * 86_400_000);
            assert_eq!(drain(&a,&mac,&group),0);
        }
        advance(61_000);
        let stopped = peer.0.run_replica_sync(peer.1.credential_bytes().unwrap(),other.clone(),true,false).unwrap();
        let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected reset") };
        peer.0.confirm_replica_reset(review).unwrap();
        (peer, other)
    } else {
        let (c, third) = second(&dir, "late");
        (admit(&a,&mac,&group,&c,&third,dir.join("before-late").display().to_string()), third)
    };
    if !reset { import(&a,1,"pin-default"); } else { a.rename_folder("w".into(),"folder".into(),"New".into()).unwrap(); }
    advance(61_000);
    assert_eq!(drain(&a,&mac,&group),0);
    let name = ararat_core::sync::crypto::item::ItemKeys::new(&group.secrets.content,group.epoch.group(),1).name("item","folder");
    *m.omit_item.lock().unwrap() = Some(name);
    let before = j.0.store.replica_local().unwrap();
    advance(61_000);
    let result = if reset {
        j.0.run_replica_sync(j.1.credential_bytes().unwrap(),m.clone(),true,false).map(|_| ())
    } else { install(&j,&m) };
    eprintln!("omitted={} result={result:?}",m.omit_item.lock().unwrap().is_none());
    assert!(m.omit_item.lock().unwrap().is_none());
    let reason = if reset { "Invalid reset root" } else { "Current descriptor mismatch" };
    assert!(format!("{:?}",result.err().unwrap()).contains(reason));
    assert_eq!(before, j.0.store.replica_local().unwrap());
}

#[test]
#[ignore]
fn missing_parent_reset() { missing_current_parent(true); }
#[test]
#[ignore]
fn missing_parent_join() { missing_current_parent(false); }

fn imported_child(mode: &str) {
    let (a, mac, dir, group) = creator();
    import(&a, 0, "pin-named");
    assert_eq!(drain(&a, &mac, &group), 0);
    let child = match mode {
        "tab" => insert_tab(&a,0),
        "split" => a.make_split("w".into(),insert_tab(&a,0),insert_tab(&a,1),crate::SplitSide::Right).unwrap().split,
        _ => { a.create_folder("w".into(), "sub".into(), "Sub".into(), "folder".into(), 0, vec![]).unwrap(); "sub".into() }
    };
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    import(&a, 0, "pin-default");
    let check = |w:&WorkspaceStore| {
        let v = w.store.replica_local().unwrap();
        assert_eq!(v.items[&child].membership.parent.as_deref(),Some("today-named"));
        assert_eq!(v.items[&child].profile_id,v.items["today-named"].profile_id);
    };
    check(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let (c, third) = second(&dir, "late");
    let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-late").display().to_string());
    install(&joined, &third).unwrap();
    check(&c);
    advance(61_000);
    converge(&a,&mac,&group,&joined,&third);
}

#[test]
#[ignore]
fn imported_child_folder() { imported_child("folder"); }
#[test]
#[ignore]
fn imported_child_split() { imported_child("split"); }
#[test]
#[ignore]
fn imported_child_tab() { imported_child("tab"); }

fn concurrent_placement(cycle: bool, n: usize, reset: bool, phrase: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, n, "pin-named");
    let w=|| "w".to_owned();
    if cycle { a.create_folder(w(), "side".into(), "Side".into(), "pin-named".into(), 0, vec![]).unwrap(); }
    converge(&a,&mac,&group,&peer,&other);
    let (c, third) = second(&dir, "absent");
    let j = admit(&a,&mac,&group,&c,&third,dir.join("before-absent").display().to_string());
    install(&j,&third).unwrap();
    converge(&a,&mac,&group,&peer,&other);
    assert_eq!(drain(&c,&third,&j.1),0);
    let shown = a.store.replica_local().unwrap();
    if cycle {
        a.move_item(w(),"folder".into(),"side".into(),0,false).unwrap();
        peer.0.move_item(w(),"side".into(),"folder".into(),0,false).unwrap();
    } else {
        import(&a,n,"pin-default");
        peer.0.create_folder(w(),"sub".into(),"Sub".into(),"folder".into(),0,vec![]).unwrap();
    }
    advance(61_000);
    let (b, bg, o) = (peer.0.clone(), peer.1.clone(), other.clone());
    if !cycle && n % 2 == 0 {
        assert_eq!(drain(&b,&o,&bg),0);
        assert_eq!(drain(&c,&third,&j.1),0);
    }
    let mut once = true;
    *mac.before.lock().unwrap() = Some(Box::new(move |_,url| {
        if url.ends_with("/slot") && std::mem::take(&mut once) {
            assert_eq!(drain(&b,&o,&bg),0);
        }
        false
    }));
    let left = drain(&a,&mac,&group);
    eprintln!("A pending={left} limit={:?}",a.store.with_replica(|r|Ok(r.send_status()?.limit)).unwrap());
    assert_eq!(left,0);
    if cycle { assert!(mac.log.lock().unwrap().iter().any(|r| r.2.ends_with("/release"))); }
    mac.before.lock().unwrap().take();
    assert_eq!(peer.0.replica_pending().unwrap().edits,0);
    if reset {
        c.create_tab(w(),"https://offline.test/".into()).unwrap();
        c.store.flush().unwrap();
        for days in [15,16] { advance(days * 86_400_000); converge(&a,&mac,&group,&peer,&other); }
        let stopped = c.run_replica_sync(j.1.credential_bytes().unwrap(),third.clone(),true,false).unwrap();
        let SyncReplicaProgress::Review { review } = stopped.progress else { panic!("expected reset") };
        c.confirm_replica_reset(review).unwrap();
    }
    if phrase {
        let (fourth,platform) = second(&dir,"phrase");
        let backup = dir.join("before-phrase").display().to_string();
        fourth.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(group.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec()
        }, platform.clone()).unwrap();
        action.preview(backup,"{}".into(),vec![],platform).unwrap();
    }
    advance(61_000);
    assert_eq!(drain(&c,&third,&j.1),0);
    let v=c.store.replica_local().unwrap();
    v.check_tree().unwrap();
    if cycle {
        assert_eq!(v.items["folder"].membership.parent.as_deref(),Some("side"));
        assert_eq!(v.items["side"].membership.parent.as_deref(),Some("pin-named"));
    } else { assert_eq!(v.items["sub"].membership.parent.as_deref(),Some("today-named")); }
    if reset { same_contents(&a,&c); return; }
    let (late,_) = late_join(&c,&third,&dir,&j.1,false);
    advance(61_000);
    for (name, w) in [("C", &c), ("late", &late.0)] {
        let view = w.store.replica_local().unwrap();
        for id in Losses::tracked(&shown) { assert!(view.items.contains_key(id), "{name} lost {id}"); }
    }
    converge(&a,&mac,&group,&peer,&other);
    same_contents(&a,&c);
    same_contents(&a,&late.0);
}

#[test]
#[ignore]
fn competing_profile() { concurrent_placement(false,1,false,false); }
#[test]
#[ignore]
fn competing_cycle() { concurrent_placement(true,1,false,false); }
#[test]
#[ignore]
fn competing_reset() { concurrent_placement(false,1,true,false); }
#[test]
#[ignore]
fn competing_phrase() { concurrent_placement(false,1,false,true); }
#[test]
#[ignore]
fn cycle_phrase() { concurrent_placement(true,1,false,true); }

#[test]
#[ignore]
fn random_placement() {
    let seed: u64 = std::env::var("ARARAT_RANDOM_SEED").unwrap_or_else(|_| "90640".into()).parse().unwrap();
    let mut rng = Dice(seed.wrapping_mul(7919).wrapping_add(1));
    random_pace(seed);
    let scene = rng.gen_range(0..5);
    if scene == 4 {
        let kind = ["tab", "folder", "split"][rng.gen_range(0..3) as usize];
        let reverse = rng.gen_bool(0.5);
        eprintln!("delete=both kind={kind} reverse={reverse}");
        move_and_delete_both(kind, reverse, false);
        return;
    }
    if scene != 0 {
        let action = ["rename", "url", "order", "split", "folder"][rng.gen_range(0..5) as usize];
        let order = match rng.gen_range(0..3) {
            0 => SendOrder::Together,
            1 => SendOrder::Peer,
            _ => SendOrder::DeleteFirst,
        };
        let rule = rng.gen_bool(0.5);
        eprintln!("delete={} action={action} order={order:?} rule={rule}", if scene == 1 { "folder" } else { "space" });
        edit_and_delete(action, order, scene == 1, rule);
        return;
    }
    let cycle = rng.gen_bool(0.3);
    let n = rng.gen_range(0..21) as usize;
    let phrase = rng.gen_bool(0.4);
    eprintln!("seed={seed} cycle={cycle} tabs={n} phrase={phrase}");
    concurrent_placement(cycle,n,false,phrase);
}

#[test]
#[ignore]
fn space_changes_while_a_tab_is_added() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a,0,"pin-named");
    a.show_space("w".into(),"named".into()).unwrap();
    a.create_space("w".into(),"Moving".into(),"moving".into()).unwrap();
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    peer.0.show_space("w".into(),"moving".into()).unwrap();
    let id=gone_tab(&peer.0,"mine");
    advance(61_000);
    assert_eq!(drain(&peer.0,&other,&peer.1),0);
    {
        let mut live = a.workspace.lock().unwrap();
        let mut moved = live.spaces.iter().find(|s|s.id=="moving").unwrap().clone();
        moved.profile = live.spaces.iter().find(|s|s.id=="default").unwrap().profile.clone();
        let op=Op::Put(Record::Space(moved));
        live.apply(&op);
        a.store.write_confirmed(vec![op]).unwrap();
    }
    advance(61_000);
    converge(&a,&mac,&group,&peer,&other);
    let (late,_)=late_join(&a,&mac,&dir,&group,false);
    for w in [&a,&peer.0,&late.0] {
        let v = w.store.replica_local().unwrap();
        assert_eq!(v.items[&id].membership.parent.as_deref(),Some("today-named"));
        assert_eq!(v.items[&id].profile_id,v.items["today-named"].profile_id);
    }
}

#[test]
#[ignore]
fn publish_previous_import() {
    FIXED_TIME.store(true, SeqCst);
    let (a, mac, dir) = populated_workspace(3);
    import(&a,0,"pin-named");
    let id = insert_tab(&a,0);
    {
        let mut v = a.workspace.lock().unwrap();
        let mut item=v.items["folder"].clone();
        item.profile_id=v.logical_profile_id("Default");
        item.membership.parent=Some("pin-default".into());
        let op=Op::Put(Record::Item(item));
        v.apply(&op);
        a.store.write_confirmed(vec![op]).unwrap();
    }
    let a=restart(a,&dir,&mac);
    let backup=dir.join("before").display().to_string();
    let g=a.prepare_replica_genesis(loopback().into(), GENERATION.to_vec(), backup.clone(), "{}".into()).unwrap();
    let request=&g.genesis.request;
    let proof=encode(&array([request.value(),bytes(request.sign(&OPERATOR))]));
    let group=g.confirm_replica_provision(public_key(&OPERATOR).to_vec(),proof,mac.clone()).unwrap();
    let preview=group.replica_preview(backup.clone(),"{}".into(),mac.clone()).unwrap();
    group.install_replica(a.clone(),backup,preview.approval,"{}".into(),mac.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a,&mac,&group),0);
    let (late,_)=late_join(&a,&mac,&dir,&group,false);
    assert_eq!(late.0.store.replica_local().unwrap().items[&id].membership.parent.as_deref(),Some("today-named"));
}


fn add_nested(w: &WorkspaceStore, id: &str, parent: &str) {
    w.create_folder("w".into(), id.into(), id.into(), parent.into(), 0, vec![]).unwrap();
}

fn named_tab(w: &WorkspaceStore, name: &str) -> String {
    w.show_space("w".into(), "named".into()).unwrap();
    w.create_tab("w".into(), format!("https://{name}.test")).unwrap();
    w.store.replica_local().unwrap().selected("w").unwrap().to_owned()
}

fn assert_named_sub(w: &WorkspaceStore, shared_parent: &str) {
    let view = w.store.replica_local().unwrap();
    assert_eq!(view.items["sub"].membership.parent.as_deref(), Some("today-named"));
    assert_eq!(view.items["sub"].profile_id, view.items["today-named"].profile_id);
    w.store.with_replica(|r| {
        let items = r.state().winners();
        let read = |id: &str| {
            let (_, e) = items.iter().find(|(k, _)| k.kind == "item" && k.id == id).unwrap();
            serde_json::from_slice::<serde_json::Value>(e.operation.body.as_ref().unwrap()).unwrap()
        };
        let sub = read("sub");
        assert_eq!(sub["membership"]["parent"], shared_parent);
        if shared_parent == "folder" { assert_ne!(sub["profile"], read("folder")["profile"]); }
        Ok(())
    }).unwrap();
}

fn profile_move(deep: bool) -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, AdmittedPeer, Arc<Mac>) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 4, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    add_nested(&peer.0, "sub", "folder");
    if deep { add_nested(&peer.0, "inner", "sub"); }
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    import(&a, 4, "pin-default");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_named_sub(&a, "folder");
    (a, mac, dir, group, peer, other)
}

#[test]
#[ignore]
fn edits_inside_a_folder_left_behind_by_a_profile_move_sync() {
    let (a, mac, dir, group, mut peer, other) = profile_move(false);
    let b = &peer.0;
    b.create_folder("w".into(), "wrap".into(), "Wrap".into(), "sub".into(), 0, vec!["tab-00001".into()]).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.show_space("w".into(), "named".into()).unwrap();
    b.create_tab("w".into(), "https://later.test".into()).unwrap();
    let later = b.store.replica_local().unwrap().selected("w").unwrap().to_owned();
    b.move_item("w".into(), later.clone(), "sub".into(), 0, false).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    b.store.flush().unwrap();
    peer.0 = open(&dir.join("b.sqlite"), other.clone());
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, &peer.0, &late.0] {
        assert_named_sub(w, "today-named");
        let view = w.store.replica_local().unwrap();
        for id in ["wrap", &later] {
            assert_eq!(view.items[id].membership.parent.as_deref(), Some("sub"));
        }
    }
}

#[test]
#[ignore]
fn deeper_profile_move() {
    let (a, mac, dir, group, peer, other) = profile_move(true);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    assert_named_sub(&peer.0, "folder");
    let leaf = named_tab(&peer.0, "leaf");
    peer.0.move_item("w".into(), leaf.clone(), "inner".into(), 0, false).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, &peer.0, &late.0] {
        assert_named_sub(w, "today-named");
        let view = w.store.replica_local().unwrap();
        assert_eq!(view.items["inner"].membership.parent.as_deref(), Some("sub"));
        assert_eq!(view.items[&leaf].membership.parent.as_deref(), Some("inner"));
    }
}

fn competing_profile_edits(back: bool) {
    let (a, mac, dir, group, peer, other) = profile_move(false);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    let from_b = named_tab(&peer.0, "from-b");
    let from_a = named_tab(&a, "from-a");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    peer.0.move_item("w".into(), from_b.clone(), "sub".into(), 0, false).unwrap();
    if back { import(&a, 4, "pin-named"); } else {
        a.move_item("w".into(), from_a.clone(), "sub".into(), 0, false).unwrap();
    }
    advance(61_000);
    for (w, m, g) in [(&peer.0, &other, &peer.1), (&a, &mac, &group)] {
        m.commit_bodies.lock().unwrap().replace(Vec::new());
        *m.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
        for _ in 0..4 {
            if w.run_replica_sync(g.credential_bytes().unwrap(), m.clone(), true, false).is_err() { break; }
            assert_ne!(w.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap(),
                Some(ararat_core::sync::replica::Limit::Validation));
        }
        m.before.lock().unwrap().take();
        assert_eq!(m.commit_bodies.lock().unwrap().take().unwrap().len(), 1);
        advance(61_000);
    }
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, &peer.0, &late.0] {
        let view = w.store.replica_local().unwrap();
        let children = view.children("sub");
        assert_eq!(children.len(), if back { 1 } else { 2 });
        assert!(children.iter().any(|child| child.id == from_b));
        if back {
            assert_eq!(view.items["folder"].membership.parent.as_deref(), Some("pin-named"));
            assert_eq!(view.items["sub"].profile_id, view.items["today-named"].profile_id);
        } else {
            assert_named_sub(w, "today-named");
            assert!(children.iter().any(|child| child.id == from_a));
        }
    }
}

#[test]
#[ignore]
fn simultaneous_profile_repairs() { competing_profile_edits(false); }

#[test]
#[ignore]
fn return_during_profile_repair() { competing_profile_edits(true); }

#[test]
#[ignore]
fn invalid_direct_profile_parent_stays_held() {
    let (a, mac, _, group, _, _) = profile_move(false);
    let bad = named_tab(&a, "bad-parent");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let original = a.store.replica_local().unwrap();
    let mut invalid = original.clone();
    invalid.items.get_mut(&bad).unwrap().membership.parent = Some("not-a-parent".into());
    a.store.with_replica(|r| r.queue_workspace(&original, &invalid)).unwrap();
    for _ in 0..2 {
        advance(61_000);
        a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
        let status = a.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.limit, Some(ararat_core::sync::replica::Limit::Validation));
        assert_eq!(status.pending.edits, 1);
    }
}

fn foreign_space_children(b: &WorkspaceStore, kind: &str, space: &str, parent: &str) -> Vec<String> {
    b.show_space("w".into(), space.into()).unwrap();
    let one = gone_tab(b, "one");
    match kind {
        "tab" => { b.move_item("w".into(), one.clone(), parent.into(), 0, false).unwrap(); vec![one] }
        "split" => {
            let two = gone_tab(b, "two");
            let split = b.make_split("w".into(), one.clone(), two.clone(), crate::SplitSide::Right).unwrap().split;
            b.move_item("w".into(), split.clone(), parent.into(), 0, false).unwrap();
            vec![split, one, two]
        }
        _ => { b.create_folder("w".into(), "sub".into(), "Sub".into(), parent.into(), 0, vec![one.clone()]).unwrap(); vec!["sub".into(), one] }
    }
}

fn check_foreign_children(w: &WorkspaceStore, watch: &[String]) {
    let v = w.store.replica_local().unwrap();
    v.check_tree().unwrap();
    assert_eq!(v.items[&watch[0]].membership.parent.as_deref(), Some("today-named"));
    for id in watch {
        assert!(!v.is_archived(id));
        assert_eq!(v.space_of(id).unwrap().id, "named");
        assert_eq!(v.items[id].profile_id, v.items["today-named"].profile_id);
    }
}

fn foreign_space_pair(kind: &str, by_peer: bool, receive_first: bool) -> (Arc<WorkspaceStore>, Arc<Mac>, PathBuf, Arc<SyncGroupAction>, AdmittedPeer, Arc<Mac>, Vec<String>, String) {
    let (a, mac, dir, group, peer, other) = pair();
    if RANDOM_PACE.get().is_none() {
        a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
        peer.0.schedule_replica(peer.1.credential_bytes().unwrap(), other.clone(), false).unwrap();
    }
    import(&a, 2, "pin-named");
    a.show_space("w".into(), "named".into()).unwrap();
    a.create_space("w".into(), "Moving".into(), "moving".into()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let watch = foreign_space_children(&peer.0, kind, "moving", if kind == "split" || kind == "tab" && !by_peer { "moving:today" } else { "moving:pinned" });
    if receive_first {
        let inside = gone_tab(&peer.0, "inside");
        if kind != "folder" {
            peer.0.create_folder("w".into(), "other-folder".into(), "Other".into(), "moving:pinned".into(), 0, vec![inside]).unwrap();
        }
    }
    advance(61_000);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    if receive_first {
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    {
        let mut live = a.workspace.lock().unwrap();
        let mut moved = live.spaces.iter().find(|s| s.id == "moving").unwrap().clone();
        moved.profile = live.spaces.iter().find(|s| s.id == "default").unwrap().profile.clone();
        let op = Op::Put(Record::Space(moved));
        live.apply(&op);
        a.store.write_confirmed(vec![op]).unwrap();
    }
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    sync();
    let check = |w: &WorkspaceStore| check_foreign_children(w, &watch);
    check(&a);
    check(&peer.0);
    peer.0.show_space("w".into(), "moving".into()).unwrap();
    let control = gone_tab(&peer.0, "control");
    sync();
    (a, mac, dir, group, peer, other, watch, control)
}

fn removed_foreign_space(kind: &str, by_peer: bool, expire: bool) {
    let (a, mac, dir, group, peer, other, watch, control) = foreign_space_pair(kind, by_peer, false);
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let check = |w: &WorkspaceStore| check_foreign_children(w, &watch);
    let (writer, reader) = if by_peer { (&peer.0, &a) } else { (&a, &peer.0) };
    let floor = collection_floor(&mac, &group);
    writer.show_space("w".into(), "home".into()).unwrap();
    writer.live_delete_space("w".into(), "moving".into()).unwrap();
    check(writer);
    sync();
    for w in [writer, reader] {
        check(w);
        assert!(w.store.replica_local().unwrap().is_archived(&control));
    }
    if expire {
        advance_364_days(&a, &mac, &group, &peer, &other);
        advance(2 * 86_400_000);
        sync();
    } else {
        for space in ["default", "named"] {
            reader.show_space("w".into(), space.into()).unwrap();
            let list = reader.replica_clear_archive_preview("w".into()).unwrap();
            if space == "default" { assert!(list.iter().any(|i| i.id == control)); }
            assert!(!list.iter().any(|i| watch.contains(&i.id)));
            if !list.is_empty() { reader.confirm_replica_clear_archive("w".into(), list).unwrap(); }
            sync();
        }
    }
    assert!(collection_floor(&mac, &group) > floor);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [writer, reader, &late.0] {
        check(w);
        assert!(!w.store.replica_local().unwrap().items.contains_key(&control));
    }
}

#[test]
#[ignore]
fn removed_foreign_space_tab_local() { removed_foreign_space("tab", false, false); }

#[test]
#[ignore]
fn removed_foreign_space_tab_expire() { removed_foreign_space("tab", false, true); }

#[test]
#[ignore]
fn removed_foreign_space_tab_peer() { removed_foreign_space("tab", true, false); }

#[test]
#[ignore]
fn removed_foreign_space_folder_local() { removed_foreign_space("folder", false, false); }

#[test]
#[ignore]
fn removed_foreign_space_folder_peer() { removed_foreign_space("folder", true, false); }

#[test]
#[ignore]
fn removed_foreign_space_folder_expire() { removed_foreign_space("folder", true, true); }

#[test]
#[ignore]
fn removed_foreign_space_split_local() { removed_foreign_space("split", false, false); }

#[test]
#[ignore]
fn removed_foreign_space_split_peer() { removed_foreign_space("split", true, false); }

fn delete_imported_space(a: Arc<WorkspaceStore>, mac: Arc<Mac>, dir: PathBuf, group: Arc<SyncGroupAction>, peer: AdmittedPeer, other: Arc<Mac>, id: String) {
    a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    peer.0.schedule_replica(peer.1.credential_bytes().unwrap(), other.clone(), false).unwrap();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let check = |w: &WorkspaceStore| {
        let v = w.store.replica_local().unwrap();
        assert!(!v.is_archived(&id));
        assert_eq!(v.space_of(&id).unwrap().id, "second");
        assert_eq!(v.items[&id].profile_id, v.items["second:today"].profile_id);
    };
    sync();
    check(&a);
    check(&peer.0);
    a.show_space("w".into(), "home".into()).unwrap();
    a.live_delete_space("w".into(), "named".into()).unwrap();
    sync();
    check(&a);
    check(&peer.0);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    check(&late.0);
}

fn other_profile_import(n: usize) -> serde_json::Value {
    let mut data = named(n, "pin-named", &[]);
    for space in data["sidebar"]["containers"][1]["spaces"].as_array_mut().unwrap() {
        if space["id"] == "named" { space["profile"] = serde_json::json!({"default": true}); }
    }
    data
}

#[test] #[ignore]
fn foreign_space_two_imports() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 2, "pin-named");
    let p1 = a.store.replica_local().unwrap().spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    a.show_space("w".into(), "named".into()).unwrap();
    let id = gone_tab(&a, "mine");
    a.create_space_in_profile("w".into(), "Second".into(), "second".into(), p1).unwrap();
    import_data(&peer.0, other_profile_import(2));
    advance(61_000);
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    delete_imported_space(a, mac, dir, group, peer, other, id);
}

#[test] #[ignore]
fn foreign_space_join_with_this_macs_profile() {
    let (a, mac, dir, group) = creator();
    import(&a, 2, "pin-named");
    let p1 = a.store.replica_local().unwrap().spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    a.create_space_in_profile("w".into(), "Second".into(), "second".into(), p1).unwrap();
    a.show_space("w".into(), "named".into()).unwrap();
    advance(61_000);
    drain(&a, &mac, &group);
    let (b, other) = second(&dir, "b");
    import_data(&b, other_profile_import(2));
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    advance(61_000);
    let view = |answers: String| peer.1.join_replica_preview(b.clone(), peer.2.clone(), answers, other.clone()).unwrap();
    let first = view("{}".into());
    let mut answers: String = if first.readiness { "{}".into() } else { map_profile(&first) };
    let mut approved = view(answers.clone());
    let mut chose_local_profile = false;
    for _ in 0..4 {
        if approved.readiness { break; }
        let info: serde_json::Value = serde_json::from_str(&approved.preview_json).unwrap();
        let mut choices = info["choices"].clone();
        for q in info["questions"].as_array().unwrap() {
            chose_local_profile |= q["field"] == "profile" && q["key"]["id"] == "named";
            choices["values"].as_array_mut().unwrap().push(serde_json::json!({"key": q["key"], "field": q["field"],
                "choice": if q["field"] == "profile" { "Local" } else { "Remote" }}));
        }
        answers = choices.to_string();
        approved = view(answers.clone());
    }
    assert!(chose_local_profile);
    assert!(approved.readiness, "{}", approved.preview_json);
    peer.1.install_replica(b.clone(), peer.2.clone(), approved.approval, answers, other.clone()).unwrap();
    let id = gone_tab(&a, "mine");
    advance(61_000);
    drain(&a, &mac, &group);
    drain(&b, &other, &peer.1);
    delete_imported_space(a, mac, dir, group, peer, other, id);
}

pub(super) fn delete_named_profile(a: &WorkspaceStore) {
    let v = a.store.replica_local().unwrap();
    let directory = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    a.show_space("w".into(), "home".into()).unwrap();
    a.live_delete_space("w".into(), "named".into()).unwrap();
    let plan = a.preview_profile_deletion(directory.clone(), vec![]).unwrap();
    a.begin_profile_deletion(plan).unwrap();
    a.finish_profile_deletion(directory).unwrap();
}

fn rejoin_retired(received: bool, phrase: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 2, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    b.show_space("w".into(), "named".into()).unwrap();
    let id = gone_tab(b, "keep");
    delete_named_profile(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    if received {
        assert_eq!(drain(b, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let old = b.store.replica_local().unwrap();
    assert_eq!(old.item_profile_is_retired(&id), received);
    let profile = old.archive_display_profile(&id);
    assert!(profile.is_some());
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &current), 0);
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    let b = open(&dir.join("b.sqlite"), other.clone());
    let backup = dir.join("retired").display().to_string();
    let check = |preview: &SyncInitialPreview| {
        let info: serde_json::Value = serde_json::from_str(&preview.preview_json).unwrap();
        if !received {
            assert!(!preview.readiness);
            assert!(info["blockers"].to_string().contains("was deleted from sync"), "{info}");
            let v = b.store.replica_local().unwrap();
            assert_eq!(v.space_of(&id).unwrap().id, "named");
            assert!(!v.is_archived(&id));
        } else {
            assert!(preview.readiness, "{info}");
        }
    };
    let joined = if phrase {
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(current.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
        }, other.clone()).unwrap();
        let ready = action.preview(backup.clone(), "{}".into(), vec![], other.clone()).unwrap().initial;
        check(&ready);
        if !received { return; }
        action.confirm(b.clone(), SyncInitialApproval { backup, approval: ready.approval, choices: "{}".into(), creator: false },
            SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: vec![] }, other.clone()).unwrap();
        for _ in 0..10 {
            match b.advance_replica_recovery(None, other.clone()).unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => break,
                _ => panic!("unexpected review"),
            }
        }
        let saved = other.installed.lock().unwrap().clone().unwrap();
        restore_replica_group(saved, other.clone()).unwrap()
    } else {
        let j = admit(&a, &mac, &current, &b, &other, backup.clone());
        let ready = j.1.join_replica_preview(b.clone(), backup.clone(), "{}".into(), other.clone()).unwrap();
        check(&ready);
        if !received { return; }
        j.1.install_replica(b.clone(), backup, ready.approval, "{}".into(), other.clone()).unwrap();
        j.1
    };
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &current), 0);
    for w in [&a, &b] {
        let v = w.store.replica_local().unwrap();
        assert!(v.item_profile_is_retired(&id) && v.is_archived(&id));
        assert_eq!(v.items.values().filter(|i| matches!(&i.kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://keep.test/")).count(), 1);
    }
    assert_eq!(b.store.replica_local().unwrap().archive_display_profile(&id), profile);
}

#[test]
#[ignore]
fn rejoin_after_profile_deletion() { rejoin_retired(true, false); }
#[test]
#[ignore]
fn recover_after_profile_deletion() { rejoin_retired(true, true); }
#[test]
#[ignore]
fn rejoin_before_profile_deletion_arrives() { rejoin_retired(false, false); }
#[test]
#[ignore]
fn recover_before_profile_deletion_arrives() { rejoin_retired(false, true); }

fn retired_new_space(kind: &str, sent_first: bool, reopen: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    let v = b.store.replica_local().unwrap();
    let owner = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    delete_named_profile(&a);
    if !sent_first {
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    b.create_space_in_profile("w".into(), "Second".into(), "second".into(), owner).unwrap();
    let watch = foreign_space_children(b, kind, "second", "second:pinned");
    let open_tab = gone_tab(b, "open");
    b.store.flush().unwrap();
    let b = if reopen { open(&dir.join("b.sqlite"), other.clone()) } else { b.clone() };
    advance(61_000);
    assert_eq!(drain(&b, &other, &peer.1), 0);
    let peer = (b.clone(), peer.1.clone(), peer.2.clone());
    converge(&a, &mac, &group, &peer, &other);
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(drain(&b, &other, &peer.1), 0);
    for w in [&a, &b] {
        let view = w.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == "second"));
        assert_eq!(w.replica_pending().unwrap().edits, 0);
        for id in watch.iter().chain([&open_tab]) {
            assert!(view.items.contains_key(id), "{id}");
            assert!(view.item_profile_is_retired(id) && view.is_archived(id), "{id}");
            let display = view.archive_display_profile(id).unwrap();
            assert!(view.is_regular_profile(display.directory()));
        }
        if !sent_first {
            assert!(!w.store.with_replica(|r| Ok(r.state().winners().contains_key(&Key::v1("space", "second")))).unwrap());
        }
    }
}

#[test]
#[ignore]
fn retired_space_tab() { retired_new_space("tab", false, false); }
#[test]
#[ignore]
fn retired_space_folder_restart() { retired_new_space("folder", false, true); }
#[test]
#[ignore]
fn retired_space_split() { retired_new_space("split", false, false); }
#[test]
#[ignore]
fn retired_space_sent_first() { retired_new_space("split", true, false); }

fn add_survivor(w: &WorkspaceStore, key: &str) {
    w.register_regular_profiles(vec!["Profile 7".into()]).unwrap();
    w.create_space_in_profile("w".into(), "Survivor".into(), key.into(), "Profile 7".into()).unwrap();
    w.show_space("w".into(), key.into()).unwrap();
}

fn remove_default(w: &WorkspaceStore) {
    let v = w.store.replica_local().unwrap();
    for space in v.spaces.iter().filter(|s| s.profile.directory() == "Default") {
        w.live_delete_space("w".into(), space.id.clone()).unwrap();
    }
    let plan = w.preview_profile_deletion("Default".into(), vec![]).unwrap();
    w.begin_profile_deletion(plan).unwrap();
    w.finish_profile_deletion("Default".into()).unwrap();
}

fn one_profile_rejoin(mode: &str, phrase: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    assert_eq!(b.snapshot("w".into()).profiles.len(), 1);
    let id = gone_tab(b, "private");
    add_survivor(&a, "remote");
    if mode == "existing" {
        add_survivor(b, "survivor");
        b.show_space("w".into(), "space-b".into()).unwrap();
    }
    remove_default(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &current), 0);
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    let b = open(&dir.join("b.sqlite"), other.clone());
    let backup = dir.join("retired").display().to_string();
    let review = |preview: &dyn Fn(String, String) -> SyncInitialPreview| {
        let first = preview(backup.clone(), "{}".into());
        let info: serde_json::Value = serde_json::from_str(&first.preview_json).unwrap();
        let reason = info["blockers"][0].as_str().unwrap();
        assert!(!first.readiness && b.replica_retired().unwrap());
        assert!(b.store.replica_local().unwrap().items.contains_key(&id));
        if mode != "existing" {
            assert_eq!(reason, "“P” was deleted from sync. To keep it on this Mac, choose Review Later. To join, first create a space in another profile, then open this review again.");
            drop(first);
            assert_eq!(b.snapshot("w".into()).profiles.len(), 1);
            assert!(b.replica_retired().unwrap());
            assert!(!b.store.replica_local().unwrap().is_archived(&id));
            add_survivor(&b, "survivor");
        } else {
            assert!(reason.contains("Delete Profile") && reason.contains("passwords"));
        }
        let again = dir.join("review-again").display().to_string();
        b.initial_sync_backup(again.clone()).unwrap();
        let second = preview(again, "{}".into());
        let info: serde_json::Value = serde_json::from_str(&second.preview_json).unwrap();
        let warning = info["blockers"][0].as_str().unwrap();
        assert!(warning.starts_with("P was deleted from sync. Choose Review Later to keep your local data."));
        assert!(warning.contains("Delete Profile") && warning.contains("passwords"), "{warning}");
        remove_default(&b);
        assert!(b.store.replica_local().unwrap().is_archived(&id));
        if mode != "no" { b.restore_item("w".into(), id.clone(), Some("Profile 7".into())).unwrap(); }
        let path = dir.join("after-delete").display().to_string();
        b.initial_sync_backup(path.clone()).unwrap();
        let first = preview(path.clone(), "{}".into());
        let (ready, choices) = approve_profiles(&first, DEFAULT_PROFILE, |answers| Ok(preview(path.clone(), answers.clone()))).unwrap();
        assert!(ready.readiness, "{}", ready.preview_json);
        (path, ready, choices)
    };
    let joined = if phrase {
        b.initial_sync_backup(backup.clone()).unwrap();
        let action = start_replica_recovery(current.recovery_phrase().unwrap(), SyncDeployment {
            origin: loopback().into(), generation: GENERATION.to_vec(), operator: public_key(&OPERATOR).to_vec(),
        }, other.clone()).unwrap();
        let (path, ready, choices) = review(&|path, answers| action.preview(path, answers, vec![], other.clone()).unwrap().initial);
        action.confirm(b.clone(), SyncInitialApproval { backup: path, approval: ready.approval, choices, creator: false },
            SyncReplicaRecoverySelection { lost: vec![], keep: vec![], reviewed: vec![] }, other.clone()).unwrap();
        for _ in 0..10 {
            match b.advance_replica_recovery(None, other.clone()).unwrap() {
                SyncReplicaRecoveryStep::Pending => (),
                SyncReplicaRecoveryStep::Installed => break,
                _ => panic!("unexpected review"),
            }
        }
        let saved = other.installed.lock().unwrap().clone().unwrap();
        restore_replica_group(saved, other.clone()).unwrap()
    } else {
        let j = admit(&a, &mac, &current, &b, &other, backup.clone());
        let (path, ready, choices) = review(&|path, answers| j.1.join_replica_preview(b.clone(), path, answers, other.clone()).unwrap());
        j.1.install_replica(b.clone(), path, ready.approval, choices, other.clone()).unwrap();
        j.1
    };
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &current), 0);
    let sent = gone_tab(&b, "after-rejoin");
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &current), 0);
    for w in [&a, &b] {
        let v = w.store.replica_local().unwrap();
        assert!(v.items.contains_key(&sent));
        assert!(v.items.contains_key(&id));
        assert_eq!(v.is_archived(&id), mode == "no");
    }
}

fn retired_little_window(rule: bool) {
    let (a, mac, _, group, peer, _) = pair();
    add_survivor(&a, "remote");
    let destination = crate::Destination::LittleWindow(crate::Profile::Default);
    let key = if rule {
        a.add_rule("w".into(), crate::Rule {
            id: "later".into(),
            conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: "later.test".into() }],
            destination,
            profile: crate::Profile::Named("Profile 7".into()),
        }).unwrap();
        Key::v1("routing_rule", "later")
    } else {
        a.set_default_destination("w".into(), destination).unwrap();
        Key::v1("routing_default", "workspace")
    };
    let local = a.store.replica_local().unwrap();
    let body = if rule {
        ararat_core::sync::records::project(&local).unwrap()[&key].clone()
    } else {
        serde_json::to_vec(&ararat_core::sync::records::Target::LittleWindow {
            profile: ararat_core::sync::wire::hex(&local.logical_profile_id("Default").unwrap().0),
        }).unwrap()
    };
    remove_default(&a);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    remove_and_switch(&a, &mac, &group, &[peer.1.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &current), 0);
    let verb = if rule { Verb::Create } else { Verb::Put };
    a.store.with_replica(|r| r.queue(vec![Operation { key: key.clone(), verb, body: Some(body.clone()) }], vec![])).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &current), 0);
    assert_eq!(a.store.with_replica(|r| Ok(r.state().winners()[&key].operation.body.clone())).unwrap(), Some(body));
}

fn retired_race(first: bool) {
    let (a, mac, _, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    b.show_space("w".into(), "named".into()).unwrap();
    let id = gone_tab(b, "racing");
    delete_named_profile(&a);
    advance(61_000);
    if first {
        assert_eq!(drain(b, &other, &peer.1), 0);
    }
    assert_eq!(drain(&a, &mac, &group), 0);
    let revision = relay_head(&mac, &group).0;
    assert!(collection_floor(&mac,&group) < revision);
    for days in [0, 15, 16] {
        advance(days * 86_400_000 + 61_000);
        converge(&a, &mac, &group, &peer, &other);
        for w in [&a,b] {
            let v = w.store.replica_local().unwrap();
            assert!(v.items.contains_key(&id) && v.is_archived(&id));
        }
    }
    assert!(collection_floor(&mac,&group) >= revision);
}

#[test]
#[ignore]
fn retired_rejoin_existing() { one_profile_rejoin("existing", false); }

#[test]
#[ignore]
fn retired_rejoin_archive() { one_profile_rejoin("no", false); }

#[test]
#[ignore]
fn retired_rejoin_new() { one_profile_rejoin("new", false); }

#[test]
#[ignore]
fn retired_recovery_new() { one_profile_rejoin("new", true); }

#[test]
#[ignore]
fn retired_destination_rule() { retired_little_window(true); }

#[test]
#[ignore]
fn retired_destination_default() { retired_little_window(false); }

#[test]
#[ignore]
fn retired_edit_first() { retired_race(true); }

#[test]
#[ignore]
fn retired_delete_first() { retired_race(false); }

#[derive(Debug, PartialEq)]
enum SendOrder { Together, Peer, DeleteFirst, Reopen, LoseReply, Separate }

fn edit_and_delete_space(action: &str, order: SendOrder) {
    edit_and_delete(action, order, false, false);
}

fn edit_and_delete(action: &str, order: SendOrder, folder: bool, rule: bool) {
    let by_peer = order == SendOrder::Peer;
    let later = order == SendOrder::DeleteFirst;
    let lost = order == SendOrder::LoseReply;
    let reopen = order == SendOrder::Reopen;
    let kind = match action { "folder" | "split" => action, _ => "tab" };
    let (a, mac, dir, group, peer, other, watch) = if folder {
        let (a, mac, dir, group, peer, other) = pair();
        import(&a, 1, "pin-named");
        converge(&a, &mac, &group, &peer, &other);
        let watch = foreign_space_children(&peer.0, kind, "named", "folder");
        advance(61_000);
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
        import(&a, 1, "pin-default");
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        check_foreign_children(&a, &watch);
        check_foreign_children(&peer.0, &watch);
        (a, mac, dir, group, peer, other, watch)
    } else {
        let (a, mac, dir, group, peer, other, watch, _) = foreign_space_pair(kind, by_peer, true);
        (a, mac, dir, group, peer, other, watch)
    };
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let writer = if by_peer { &peer.0 } else { &a };
    let (device, keys) = if by_peer { (&other, &peer.1) } else { (&mac, &group) };
    let id = watch[0].clone();
    let link = |text: &str| crate::Rule {
        id: "placement-rule".into(),
        conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: text.into() }],
        destination: crate::Destination::Space(crate::SpaceTarget::Space("home".into())),
        profile: crate::Profile::Default,
    };
    if rule { writer.add_rule("w".into(), link("before.test")).unwrap(); }
    if action == "order" {
        writer.show_space("w".into(), "named".into()).unwrap();
        let sibling = gone_tab(writer, "sibling");
        writer.move_item("w".into(), sibling, "today-named".into(), 0, false).unwrap();
    }
    if rule || action == "order" { sync(); }
    let edit = || {
        writer.show_space("w".into(), "named".into()).unwrap();
        match action {
            "folder" => { writer.rename_folder("w".into(), id.clone(), "Updated".into()).unwrap(); }
            "url" => { writer.set_tab_url("w".into(), id.clone(), "https://updated.test/".into()).unwrap(); }
            "split" => writer.set_split_factors(id.clone(), vec![
                crate::SplitFactor { id: watch[1].clone(), factor: 0.75 },
                crate::SplitFactor { id: watch[2].clone(), factor: 1.25 },
            ]).unwrap(),
            "order" => { writer.move_item("w".into(), id.clone(), "today-named".into(), 0, false).unwrap(); }
            "move" => { writer.move_item("w".into(), id.clone(), "pin-named".into(), 0, false).unwrap(); }
            "archive" => { writer.archive_item("w".into(), id.clone()).unwrap(); }
            _ => { writer.rename_tab("w".into(), id.clone(), "Updated".into()).unwrap(); }
        }
    };
    if !later { edit(); }
    if order == SendOrder::Separate { sync(); }
    writer.show_space("w".into(), "home".into()).unwrap();
    if folder {
        writer.delete_folder("w".into(), "folder".into()).unwrap();
    } else {
        writer.live_delete_space("w".into(), "moving".into()).unwrap();
    }
    if rule { writer.edit_rule("w".into(), link("after.test")).unwrap(); }
    if later { edit(); }
    let expected = writer.store.replica_local().unwrap().items[&id].clone();
    if RANDOM_PACE.get().is_none() {
        writer.schedule_replica(keys.credential_bytes().unwrap(), device.clone(), false).unwrap();
    }
    advance(61_000);
    if lost {
        *device.lose_reply.lock().unwrap() = Some("/commit".into());
        advance(61_000);
        assert!(writer.run_replica_sync(keys.credential_bytes().unwrap(), device.clone(), true, true).is_err());
    }
    if !reopen && !lost { assert_eq!(drain(writer, device, keys), 0); }
    let a = if reopen || lost { restart(a, &dir, &mac) } else { a };
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for w in [&a, &peer.0, &late.0] {
        let v = w.store.replica_local().unwrap();
        v.check_tree().unwrap();
        if rule {
            assert!(w.routing().rules.contains(&link("after.test")));
        }
        if action == "order" {
            assert_eq!(v.children("today-named")[0].id, id);
        }
        assert_eq!(v.items[&id].title, expected.title);
        if action == "split" {
            let factors = v.split_factors(&id).unwrap();
            let first = factors.iter().find(|(item, _)| item == &watch[1]).unwrap().1;
            assert!((first / factors.iter().map(|(_, f)| f).sum::<f64>() - 0.375).abs() < 1e-8);
        } else {
            assert_eq!(v.items[&id].kind, expected.kind);
        }
        assert_eq!(v.is_archived(&id), action == "archive");
        if action != "archive" {
            assert_eq!(v.items[&id].membership.parent, expected.membership.parent);
            for child in &watch { assert_eq!(v.space_of(child).unwrap().id, "named"); }
        }
    }
}

#[test]
#[ignore]
fn own_rename() { edit_and_delete_space("rename", SendOrder::Together); }

#[test]
#[ignore]
fn own_rename_b() { edit_and_delete_space("rename", SendOrder::Peer); }

#[test]
#[ignore]
fn own_url() { edit_and_delete_space("url", SendOrder::Together); }

#[test]
#[ignore]
fn own_then_rename() { edit_and_delete_space("rename", SendOrder::DeleteFirst); }

#[test]
#[ignore]
fn own_then_url() { edit_and_delete_space("url", SendOrder::DeleteFirst); }

#[test]
#[ignore]
fn own_folder() { edit_and_delete_space("folder", SendOrder::Together); }

#[test]
#[ignore]
fn own_then_folder() { edit_and_delete_space("folder", SendOrder::DeleteFirst); }

#[test]
#[ignore]
fn own_split() { edit_and_delete_space("split", SendOrder::Together); }

#[test]
#[ignore]
fn own_move() { edit_and_delete_space("move", SendOrder::Together); }

#[test]
#[ignore]
fn own_archive() { edit_and_delete_space("archive", SendOrder::Together); }

#[test]
#[ignore]
fn own_split_restarted() { edit_and_delete_space("split", SendOrder::Reopen); }

#[test]
#[ignore]
fn own_url_lost_reply() { edit_and_delete_space("url", SendOrder::LoseReply); }

#[test]
#[ignore]
fn own_separate_url() { edit_and_delete_space("url", SendOrder::Separate); }

#[test]
#[ignore]
fn own_separate_folder() { edit_and_delete_space("folder", SendOrder::Separate); }

fn rules_after_two_imports(deletion: bool, phrase: bool, map_safe: bool) {
    use crate::{Destination, SpaceTarget};
    let (a, mac, dir, group, peer, other) = pair();
    let (c, third) = second(&dir, "c");
    let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-c").display().to_string());
    install(&joined, &third).unwrap();
    if deletion {
        a.create_folder("w".into(), "brief".into(), "Brief".into(), "home:pinned".into(), 0, vec![]).unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(drain(&c, &third, &joined.1), 0);
    import(&a, 2, "pin-named");
    let view = a.store.replica_local().unwrap();
    let profile = view.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    a.create_space_in_profile("w".into(), "Safe".into(), "safe".into(), profile.clone()).unwrap();
    let target = |id: &str| Destination::Space(SpaceTarget::Space(id.into()));
    for id in ["probe", "discard"] {
        a.add_rule("w".into(), crate::Rule {
            id: id.into(),
            conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: format!("{id}.test") }],
            destination: target("named"),
            profile: crate::Profile::Named(profile.clone()),
        }).unwrap();
    }
    if deletion { a.delete_folder("w".into(), "brief".into()).unwrap(); }
    import_data(&peer.0, other_profile_import(2));
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let rule = |w: &WorkspaceStore| w.routing().rules.into_iter().find(|r| r.id == "probe").unwrap();
    let check = |w: &WorkspaceStore, expected: &str| {
        let view = w.store.replica_local().unwrap();
        let owner = |id: &str| view.spaces.iter().find(|s| s.id == id).unwrap().profile.clone();
        assert_ne!(owner("safe"), owner("named"));
        assert_eq!(rule(w).destination, target("named"));
        assert_eq!(view.routing_rules["probe"].rule.profile, owner("safe"));
        let answer = w.route("https://probe.test/".into());
        assert_eq!(answer.rule_id.as_deref(), Some("probe"));
        assert_eq!(answer.destination, target(expected));
    };
    check(&a, "safe");
    if !phrase {
        assert_eq!(drain(&c, &third, &joined.1), 0);
        check(&c, "safe");
    }
    let mapping = if map_safe { view.logical_profile_id(&profile).unwrap() } else { DEFAULT_PROFILE };
    let expected = if map_safe { "space-d" } else { "safe" };
    let (d, fourth) = second(&dir, "d");
    let backup = dir.join("before-d").display().to_string();
    if phrase {
        advance(61_000);
        stage_with_keep(&d, &fourth, &group, backup, vec![], vec![], mapping).unwrap();
        finish_phrase_install(&d, &fourth);
        check(&d, expected);
        return;
    }
    let invited = admit(&a, &mac, &group, &d, &fourth, backup);
    install_with_profile(&invited, &fourth, mapping).unwrap();
    check(&d, expected);
    let send = || {
        advance(61_000);
        assert_eq!(drain(&c, &third, &joined.1), 0);
        assert_eq!(drain(&d, &fourth, &invited.1), 0);
    };
    let mut edit = rule(&c);
    edit.conditions[0].text = "edited.test".into();
    c.edit_rule("w".into(), edit.clone()).unwrap();
    send();
    assert_eq!(rule(&d).conditions, edit.conditions);
    assert_eq!(rule(&d).destination, target("named"));
    assert_eq!(d.route("https://edited.test/".into()).destination, target(expected));
    c.move_rule("w".into(), "probe".into(), 1).unwrap();
    send();
    assert_eq!(d.routing().rules[1].id, "probe");
    assert_eq!(rule(&d).destination, target("named"));
    c.delete_rule("w".into(), "discard".into()).unwrap();
    send();
    assert!(!d.routing().rules.iter().any(|r| r.id == "discard"));
    edit.destination = target("safe");
    c.edit_rule("w".into(), edit.clone()).unwrap();
    send();
    assert_eq!(rule(&d).destination, target("safe"));
    edit.destination = target("named");
    assert!(c.edit_rule("w".into(), edit).is_err());
}

#[test]
#[ignore]
fn rule_target_two_imports() { rules_after_two_imports(false, false, false); }

#[test]
#[ignore]
fn rule_target_two_imports_safe() { rules_after_two_imports(false, false, true); }

#[test]
#[ignore]
fn rule_target_two_imports_with_delete() { rules_after_two_imports(true, false, false); }

#[test]
#[ignore]
fn rule_target_two_imports_with_delete_safe() { rules_after_two_imports(true, false, true); }

#[test]
#[ignore]
fn rule_target_phrase() { rules_after_two_imports(false, true, false); }

#[test]
#[ignore]
fn rule_target_phrase_safe() { rules_after_two_imports(false, true, true); }

#[test]
#[ignore]
fn rule_target_phrase_with_delete() { rules_after_two_imports(true, true, false); }

#[test]
#[ignore]
fn rule_target_phrase_with_delete_safe() { rules_after_two_imports(true, true, true); }

fn retired_pending_space(edit: &str, paced: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    if paced {
        b.schedule_replica(peer.1.credential_bytes().unwrap(), other.clone(), false).unwrap();
        a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    }
    let w = || "w".to_owned();
    let new = matches!(edit, "new" | "held");
    let space = if new { "second" } else { "named" };
    let v = b.store.replica_local().unwrap();
    let owner = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    if new {
        delete_named_profile(&a);
        b.create_space_in_profile(w(), "Second".into(), space.into(), owner).unwrap();
    }
    b.show_space(w(), space.into()).unwrap();
    let id = gone_tab(b, "sent");
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    if !new {
        assert_eq!(drain(&a, &mac, &group), 0);
        delete_named_profile(&a);
    }
    let large = (edit == "held").then(|| {
        b.show_space(w(), "home".into()).unwrap();
        let tab = gone_tab(b, "large");
        b.select_item(w(), id.clone()).unwrap();
        advance(61_000);
        assert_eq!(drain(b, &other, &peer.1), 0);
        b.rename_tab(w(), tab.clone(), "x".repeat(LOG_LIMIT)).unwrap();
        advance(61_000);
        assert_eq!(drain(b, &other, &peer.1), 1);
        tab
    });
    match edit {
        "icon" => b.set_space_icon(w(), space.into(), Some("⭐".into())),
        "look" => b.set_space_look(w(), space.into(), Some(crate::Look {
            colors: vec![crate::LookColor { red: 0.1, green: 0.2, blue: 0.3, x: 0.4, y: 0.5 }],
            opacity: 0.6, grain: 0.7, glass: true, appearance: crate::Appearance::Dark,
        })),
        "order" => b.move_space(w(), space.into(), if v.spaces[0].id == space { 1 } else { 0 }),
        _ => b.rename_space(w(), space.into(), "Changed".into()),
    }.unwrap();
    b.store.flush().unwrap();
    assert!(b.replica_pending().unwrap().edits > 0);
    if new {
        b.rename_tab(w(), id.clone(), "Edited".into()).unwrap();
        gone_tab(b, "offline");
        b.rename_space(w(), "home".into(), "Kept".into()).unwrap();
    }
    let before = b.store.replica_local().unwrap();
    let ids: Vec<_> = before.items.values().filter(|i| matches!(i.kind, ararat_core::model::ItemKind::Tab { .. })).map(|i| i.id.clone()).collect();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let key = Key::v1("space", space);
    let original = a.store.with_replica(|r| Ok(r.state().winners().get(&key).cloned())).unwrap();
    if new { assert!(original.as_ref().unwrap().operation.body.is_some()); }
    if let Some(tab) = large {
        assert_eq!(drain(b, &other, &peer.1), 1);
        let status = b.store.with_replica(|r| r.send_status()).unwrap();
        assert_eq!(status.limit, Some(ararat_core::sync::replica::Limit::Oversized));
        assert_eq!(b.store.replica_local().unwrap().items[&tab].title.as_ref().unwrap().len(), LOG_LIMIT);
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        assert_eq!(a.store.replica_local().unwrap().items[&id].title.as_deref(), Some("Edited"));
        b.rename_tab(w(), tab, "Reduced".into()).unwrap();
        advance(61_000);
    }
    assert_eq!(drain(b, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    if new {
        let notice = b.sync_profile_removals().unwrap().unwrap();
        assert_eq!(notice.message.matches("Changed").count(), 1);
        assert!(notice.message.contains("Archive") && !notice.message.contains("Kept"));
        b.dismiss_sync_profile_removals(notice.through).unwrap();
        assert!(b.sync_profile_removals().unwrap().is_none());
    }
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for store in [&a, b, &late.0] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.spaces.iter().any(|s| s.id == space));
        assert_eq!(view.items.values().filter(|item| {
            ids.contains(&item.id) && matches!(item.kind, ararat_core::model::ItemKind::Tab { .. })
        }).count(), ids.len());
        assert!(view.is_archived(&id));
        if new {
            assert_eq!(view.items[&id].title.as_deref(), Some("Edited"));
            assert!(view.spaces.iter().any(|s| s.id == "home" && s.title == "Kept"));
            assert_eq!(store.store.with_replica(|r| Ok(r.state().winners().get(&key).cloned())).unwrap(), original);
        }
    }
}

#[test]
#[ignore]
fn retired_name_single() { retired_pending_space("name", false); }

#[test]
#[ignore]
fn retired_name_paced() { retired_pending_space("name", true); }

#[test]
#[ignore]
fn retired_icon_single() { retired_pending_space("icon", false); }

#[test]
#[ignore]
fn retired_icon_paced() { retired_pending_space("icon", true); }

#[test]
#[ignore]
fn retired_look_single() { retired_pending_space("look", false); }

#[test]
#[ignore]
fn retired_look_paced() { retired_pending_space("look", true); }

#[test]
#[ignore]
fn retired_order_single() { retired_pending_space("order", false); }

#[test]
#[ignore]
fn retired_order_paced() { retired_pending_space("order", true); }

#[test]
#[ignore]
fn retired_new_single() { retired_pending_space("new", false); }

#[test]
#[ignore]
fn retired_new_paced() { retired_pending_space("new", true); }

#[test]
#[ignore]
fn retired_keeps_oversized() { retired_pending_space("held", true); }

fn retired_edit(kind: &str, edit: &str, sent: bool, paced: bool) {
    use crate::{Destination, Profile, SpaceTarget};
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    let w = || "w".to_owned();
    let v = b.store.replica_local().unwrap();
    let directory = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    let owner = Profile::Named(directory.clone());
    let window = || Destination::LittleWindow(owner.clone());
    let rule = |text: &str| crate::Rule {
        id: "rule".into(),
        conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: text.into() }],
        destination: if kind == "target" { window() } else { Destination::Space(SpaceTarget::Space("named".into())) },
        profile: if kind == "target" { Profile::Default } else { owner.clone() },
    };
    b.show_space(w(), "home".into()).unwrap();
    let kept = gone_tab(b, "keep");
    b.show_space(w(), "named".into()).unwrap();
    let mut tab = String::new();
    let mut split = String::new();
    if edit != "create" {
        match kind {
            "tab" | "selected" | "split" => {
                tab = gone_tab(b, "one");
                let other = gone_tab(b, "two");
                if kind == "split" {
                    split = b.make_split(w(), tab.clone(), other, crate::SplitSide::Right).unwrap().split;
                }
            }
            "rule" | "target" => { b.add_rule(w(), rule("first.test")).unwrap(); }
            "default" => {
                let target = if edit == "change" { Destination::Space(SpaceTarget::MostRecent) } else { window() };
                b.set_default_destination(w(), target).unwrap();
            }
            "settings" => {
                let id = if edit == "change" { "home" } else { "named" };
                b.set_little_window_open_in(w(), crate::LittleWindowOpenIn::Space(id.into())).unwrap();
            }
            "archive" => { b.set_archive_after(w(), "named".into(), crate::ArchiveAfter::Days7).unwrap(); }
            _ => {}
        }
    }
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    delete_named_profile(&a);
    if paced {
        b.schedule_replica(peer.1.credential_bytes().unwrap(), other.clone(), false).unwrap();
        a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    }
    advance(61_000);
    match (kind, edit) {
        ("space", "create") => { b.create_space_in_profile(w(), "Second".into(), "second".into(), directory.clone()).unwrap(); }
        ("space", "change") => { b.rename_space(w(), "named".into(), "Edited".into()).unwrap(); }
        ("space", "delete") => {
            b.show_space(w(), "home".into()).unwrap();
            b.live_delete_space(w(), "named".into()).unwrap();
        }
        ("tab" | "selected", "create") => { tab = gone_tab(b, "new"); }
        ("tab", "change") => { b.rename_tab(w(), tab.clone(), "Edited".into()).unwrap(); }
        ("selected", "change") => {
            let mut live = b.workspace.lock().unwrap();
            let next = live.last_selected[&tab] + 61_000;
            let ops = live.model.select_item_at("w", &tab, next).unwrap();
            b.store.write_confirmed(ops).unwrap();
        }
        ("tab" | "selected", "delete") => {
            b.archive_item(w(), tab.clone()).unwrap();
            b.delete_archive_item(w(), tab.clone()).unwrap();
        }
        ("folder", "create") => { b.create_folder(w(), "extra".into(), "Extra".into(), "pin-named".into(), 0, vec![]).unwrap(); }
        ("folder", "change") => { b.rename_folder(w(), "folder".into(), "Edited".into()).unwrap(); }
        ("folder", "delete") => { b.delete_folder(w(), "folder".into()).unwrap(); }
        ("split", "create") => {
            tab = gone_tab(b, "left");
            let right = gone_tab(b, "right");
            b.make_split(w(), tab.clone(), right, crate::SplitSide::Right).unwrap();
        }
        ("split", "change") => { b.convert_split(w(), split).unwrap(); }
        ("split", "delete") => { b.separate_pane(w(), tab.clone()).unwrap(); }
        ("rule" | "target", "create") => { b.add_rule(w(), rule("new.test")).unwrap(); }
        ("rule" | "target", "change") => { b.edit_rule(w(), rule("updated.test")).unwrap(); }
        ("rule" | "target", "delete") => { b.delete_rule(w(), "rule".into()).unwrap(); }
        ("default", _) => {
            let target = if edit == "delete" { Destination::LittleWindow(Profile::Default) } else { window() };
            b.set_default_destination(w(), target).unwrap();
        }
        ("settings", _) => {
            let target = if edit == "delete" { crate::LittleWindowOpenIn::MostRecent } else { crate::LittleWindowOpenIn::Space("named".into()) };
            b.set_little_window_open_in(w(), target).unwrap();
        }
        ("archive", "delete") | ("name", "delete") => delete_named_profile(b),
        ("archive", _) => { b.set_archive_after(w(), "named".into(), crate::ArchiveAfter::Days30).unwrap(); }
        ("name", "change") => { b.rename_profile(w(), directory.clone(), "Renamed".into()).unwrap(); }
        _ => unreachable!(),
    }
    b.store.flush().unwrap();
    assert!(b.replica_pending().unwrap().edits > 0);
    b.rename_tab(w(), kept.clone(), "Kept".into()).unwrap();
    b.store.flush().unwrap();
    advance(61_000);
    if sent { assert_eq!(drain(b, &other, &peer.1), 0); }
    assert_eq!(drain(&a, &mac, &group), 0);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    let keys = peer.1.clone();
    drop(peer);
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(drain(&b, &other, &keys), 0);
    for store in [&a, &b] {
        let view = store.store.replica_local().unwrap();
        assert_eq!(view.items[&kept].title.as_deref(), Some("Kept"));
        assert!(view.spaces.iter().any(|s| s.id == "home"));
        if !tab.is_empty() && edit != "delete" { assert!(view.items.contains_key(&tab)); }
        if matches!(kind, "target" | "default") {
            let key = if kind == "target" { Key::v1("routing_rule", "rule") } else { Key::v1("routing_default", "workspace") };
            let shared = store.store.with_replica(|r| Ok(r.state().winners().get(&key).and_then(|e| e.operation.body.clone()))).unwrap();
            if kind == "target" {
                assert_eq!(shared.is_some(), edit == "create");
                if Arc::ptr_eq(store, &b) {
                    assert_eq!(view.routing_rules.contains_key("rule"), edit == "create");
                    assert!(!store.routing().rules.iter().any(|rule| rule.id == "rule"));
                }
            } else if edit == "delete" {
                assert!(shared.is_none());
            } else {
                let target = ararat_core::sync::records::Target::LittleWindow {
                    profile: ararat_core::sync::wire::hex(&v.logical_profile_id(&directory).unwrap().0),
                };
                assert_eq!(shared, Some(serde_json::to_vec(&target).unwrap()));
            }
        }
    }
}

macro_rules! retirement_cases {
    ($module:ident, $kind:literal, $edit:literal) => {
        mod $module {
            #[test]
            #[ignore]
            fn pending() { super::retired_edit($kind, $edit, false, false); }
            #[test]
            #[ignore]
            fn pending_paced() { super::retired_edit($kind, $edit, false, true); }
            #[test]
            #[ignore]
            fn sent() { super::retired_edit($kind, $edit, true, false); }
            #[test]
            #[ignore]
            fn sent_paced() { super::retired_edit($kind, $edit, true, true); }
        }
    };
}

retirement_cases!(retire_rule_create, "rule", "create");
retirement_cases!(retire_rule_change, "rule", "change");
retirement_cases!(retire_rule_delete, "rule", "delete");
retirement_cases!(retire_target_create, "target", "create");
retirement_cases!(retire_target_change, "target", "change");
retirement_cases!(retire_target_delete, "target", "delete");
retirement_cases!(retire_default_create, "default", "create");
retirement_cases!(retire_default_change, "default", "change");
retirement_cases!(retire_default_delete, "default", "delete");
retirement_cases!(retire_archive_create, "archive", "create");
retirement_cases!(retire_archive_change, "archive", "change");
retirement_cases!(retire_archive_delete, "archive", "delete");
retirement_cases!(retire_name_change, "name", "change");
retirement_cases!(retire_name_delete, "name", "delete");
retirement_cases!(retire_settings_create, "settings", "create");
retirement_cases!(retire_settings_change, "settings", "change");
retirement_cases!(retire_settings_delete, "settings", "delete");
retirement_cases!(retire_space_create, "space", "create");
retirement_cases!(retire_space_change, "space", "change");
retirement_cases!(retire_space_delete, "space", "delete");
retirement_cases!(retire_tab_create, "tab", "create");
retirement_cases!(retire_tab_change, "tab", "change");
retirement_cases!(retire_tab_delete, "tab", "delete");
retirement_cases!(retire_folder_create, "folder", "create");
retirement_cases!(retire_folder_change, "folder", "change");
retirement_cases!(retire_folder_delete, "folder", "delete");
retirement_cases!(retire_split_create, "split", "create");
retirement_cases!(retire_split_change, "split", "change");
retirement_cases!(retire_split_delete, "split", "delete");
retirement_cases!(retire_selected_create, "selected", "create");
retirement_cases!(retire_selected_change, "selected", "change");
retirement_cases!(retire_selected_delete, "selected", "delete");

#[path = "initial_rule_test.rs"]
mod initial_rule;

fn move_and_delete_both(kind: &str, reverse: bool, apart: bool) {
    let (a, mac, dir, group, peer, other, watch, _) = foreign_space_pair(kind, false, true);
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let v = a.store.replica_local().unwrap();
    let profile = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    a.create_space_in_profile("w".into(), "Else".into(), "else".into(), profile).unwrap();
    sync();
    let top = &watch[0];
    a.show_space("w".into(), "named".into()).unwrap();
    a.move_item("w".into(), top.clone(), "pin-named".into(), 0, false).unwrap();
    if apart { sync(); }
    a.show_space("w".into(), "home".into()).unwrap();
    let spaces = if reverse { ["named", "moving"] } else { ["moving", "named"] };
    a.live_delete_space("w".into(), spaces[0].into()).unwrap();
    if apart { sync(); }
    a.live_delete_space("w".into(), spaces[1].into()).unwrap();
    a.store.flush().unwrap();
    if RANDOM_PACE.get().is_none() {
        a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), false).unwrap();
    }
    sync();
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    let start = retention_row(&a, top);
    assert!(matches!(start, (Some(_), Some(_))), "{start:?}");
    for store in [&a, &peer.0, &late.0] {
        let view = store.store.replica_local().unwrap();
        assert!(view.spaces.iter().all(|s| !spaces.contains(&s.id.as_str())));
        for id in &watch {
            assert!(view.items.contains_key(id) && view.is_archived(id), "{id}");
        }
        assert_eq!(retention_row(store, top), start);
    }
}

#[test]
#[ignore]
fn both_spaces_tab() { move_and_delete_both("tab", false, false); }
#[test]
#[ignore]
fn both_spaces_tab_apart() { move_and_delete_both("tab", false, true); }
#[test]
#[ignore]
fn both_spaces_tab_reverse() { move_and_delete_both("tab", true, false); }
#[test]
#[ignore]
fn both_spaces_tab_reverse_apart() { move_and_delete_both("tab", true, true); }
#[test]
#[ignore]
fn both_spaces_folder() { move_and_delete_both("folder", false, false); }
#[test]
#[ignore]
fn both_spaces_folder_apart() { move_and_delete_both("folder", false, true); }
#[test]
#[ignore]
fn both_spaces_folder_reverse() { move_and_delete_both("folder", true, false); }
#[test]
#[ignore]
fn both_spaces_folder_reverse_apart() { move_and_delete_both("folder", true, true); }
#[test]
#[ignore]
fn both_spaces_split() { move_and_delete_both("split", false, false); }
#[test]
#[ignore]
fn both_spaces_split_apart() { move_and_delete_both("split", false, true); }
#[test]
#[ignore]
fn both_spaces_split_reverse() { move_and_delete_both("split", true, false); }
#[test]
#[ignore]
fn both_spaces_split_reverse_apart() { move_and_delete_both("split", true, true); }

fn pending_rule(id: &str, owner: crate::Profile, destination: crate::Destination) -> crate::Rule {
    crate::Rule {
        id: id.into(),
        conditions: vec![crate::UrlCondition { style: crate::MatchStyle::Contains, text: format!("{id}.test") }],
        destination,
        profile: owner,
    }
}

fn remove_rule_peer(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, group: &Arc<SyncGroupAction>,
                    b: &Arc<WorkspaceStore>, other: &Arc<Mac>, old: &Arc<SyncGroupAction>) -> Arc<SyncGroupAction> {
    remove_and_switch(a, mac, group, &[old.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { credentials } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    let current = restore_replica_group(credentials, mac.clone()).unwrap();
    assert_eq!(drain(a, mac, &current), 0);
    assert!(b.run_replica_sync(old.credential_bytes().unwrap(), other.clone(), true, true).is_err());
    assert!(b.replica_retired().unwrap());
    current
}

fn readmit_rule_peer(a: &Arc<WorkspaceStore>, mac: &Arc<Mac>, current: &Arc<SyncGroupAction>,
                     b: &Arc<WorkspaceStore>, other: &Arc<Mac>, backup: String, phrase: bool) -> Arc<SyncGroupAction> {
    if !phrase {
        let j = admit(a, mac, current, b, other, backup);
        install(&j, other).unwrap();
        return j.1;
    }
    stage_recovery(b, other, current, backup, vec![]).unwrap();
    for _ in 0..10 {
        match b.advance_replica_recovery(None, other.clone()).unwrap() {
            SyncReplicaRecoveryStep::Pending => (),
            SyncReplicaRecoveryStep::Installed => {
                let saved = other.installed.lock().unwrap().clone().unwrap();
                return restore_replica_group(saved, other.clone()).unwrap();
            }
            _ => panic!("unexpected review"),
        }
    }
    panic!("recovery did not finish")
}

fn retired_rule_case(action: &str, target_only: bool) {
    use crate::{Destination, Profile, SpaceTarget};
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let (b, old, _) = peer;
    let v = b.store.replica_local().unwrap();
    let owner = Profile::Named(v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().into());
    let space = |id: &str| Destination::Space(SpaceTarget::Space(id.into()));
    delete_named_profile(&a);
    let rule = if target_only {
        pending_rule("new", Profile::Default, Destination::LittleWindow(owner))
    } else {
        pending_rule("new", owner, space("named"))
    };
    b.add_rule("w".into(), rule).unwrap();
    b.add_rule("w".into(), pending_rule("probe", Profile::Default, space("home"))).unwrap();
    b.store.flush().unwrap();
    assert!(b.store.replica_local().unwrap().routing_rules.contains_key("new"));
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&b, &other, &old), 0);
    drop(b);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let after = b.store.replica_local().unwrap();
    assert!(after.routing_rules.contains_key("probe"));
    if target_only || action == "restart" {
        assert_eq!(after.routing_rules.contains_key("new"), target_only);
    }
    assert_eq!(drain(&b, &other, &old), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    let message = b.sync_profile_removals().unwrap().map(|notice| notice.message).unwrap_or_default();
    assert_eq!(message.matches("new.test").count(), usize::from(!target_only));
    assert!(!message.contains("probe.test"));
    if action == "restart" { return; }
    let current = remove_rule_peer(&a, &mac, &group, &b, &other, &old);
    if action == "create" {
        assert!(b.replica_active());
        SECOND_GROUP.store(true, SeqCst);
        let error = initial_rule::publish(&b, &other, &dir, false).err().unwrap();
        assert!(error.to_string().contains("new preview approval"), "{error}");
        assert!(b.replica_retired().unwrap());
        return;
    }
    let joined = readmit_rule_peer(&a, &mac, &current, &b, &other, dir.join("again").display().to_string(), action == "phrase");
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &current), 0);
    assert!(!b.replica_retired().unwrap());
    assert!(b.store.replica_local().unwrap().routing_rules.contains_key("probe"));
    same_contents(&a, &b);
}

#[test]
#[ignore]
fn retired_rule_invite() { retired_rule_case("invite", false); }
#[test]
#[ignore]
fn retired_rule_phrase() { retired_rule_case("phrase", false); }
#[test]
#[ignore]
fn retired_rule_create() { retired_rule_case("create", false); }
#[test]
#[ignore]
fn retired_rule_restart() { retired_rule_case("restart", false); }
#[test]
#[ignore]
fn retired_rule_target_invite() { retired_rule_case("invite", true); }
#[test]
#[ignore]
fn retired_rule_target_phrase() { retired_rule_case("phrase", true); }

#[test]
#[ignore]
fn random_retired_profile() {
    let seed = std::env::var("ARARAT_RANDOM_SEED").unwrap_or_else(|_| "91550".into()).parse::<u64>().unwrap();
    retired_profile_edits(seed, AfterDeletion::Rejoin);
}

#[test]
#[ignore]
fn retired_profile_reset_without_edits() {
    retired_profile_edits(91550, AfterDeletion::Reset);
}

#[test]
#[ignore]
fn retired_profile_cancel_keeps_offline_tab() {
    retired_profile_edits(91550, AfterDeletion::Cancel);
}

#[test]
#[ignore]
fn retired_profile_rotation_without_removal() {
    retired_profile_edits(91550, AfterDeletion::Rotate);
}

enum AfterDeletion { Rejoin, Reset, Cancel, Rotate }

fn retired_profile_edits(seed: u64, action: AfterDeletion) {
    use crate::{Destination, Profile, SpaceTarget};
    random_pace(seed);
    let mut rng = Dice(seed.wrapping_mul(7919).wrapping_add(1));
    let phrase = rng.gen_bool(0.5);
    let sent = rng.gen_bool(0.5);
    let restart = rng.gen_range(0..3);
    let delete_first = rng.gen_bool(0.5);
    let count = rng.gen_range(1..5);
    let rename = rng.gen_bool(0.5);
    eprintln!("phrase={phrase} sent={sent} restart={restart} delete_first={delete_first} count={count} rename={rename}");
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 1, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let (mut b, old, _) = peer;
    let w = || "w".to_owned();
    let v = b.store.replica_local().unwrap();
    let owner = v.spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    let deleted = v.logical_profile_id(&owner).unwrap();
    if delete_first { delete_named_profile(&a); }
    b.create_space_in_profile(w(), "Extra".into(), "extra".into(), owner.clone()).unwrap();
    b.show_space(w(), "extra".into()).unwrap();
    let items: Vec<_> = (0..count).map(|n| gone_tab(&b, &format!("extra-{n}"))).collect();
    let rule = |id: &str| pending_rule(id, Profile::Named(owner.clone()), Destination::Space(SpaceTarget::Space("extra".into())));
    b.add_rule(w(), rule("first")).unwrap();
    if !delete_first { delete_named_profile(&a); }
    if sent {
        advance(61_000);
        assert_eq!(drain(&b, &other, &old), 0);
    }
    b.rename_space(w(), "extra".into(), "Changed".into()).unwrap();
    let mut edited = rule("first");
    edited.conditions[0].text = "changed.test".into();
    b.edit_rule(w(), edited).unwrap();
    b.add_rule(w(), rule("second")).unwrap();
    let tab = items[rng.gen_range(0..count) as usize].clone();
    if rename {
        b.rename_tab(w(), tab.clone(), "Edited".into()).unwrap();
    } else {
        b.set_tab_url(w(), tab.clone(), "https://edited.test/".into()).unwrap();
    }
    b.store.flush().unwrap();
    let mut expected = tabs(&b);
    let reopen = |b: Arc<WorkspaceStore>| { drop(b); open(&dir.join("b.sqlite"), other.clone()) };
    if restart == 0 { b = reopen(b); }
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&b, &other, &old), 0);
    if restart == 1 { b = reopen(b); }
    assert_eq!(drain(&a, &mac, &group), 0);
    if !matches!(action, AfterDeletion::Rejoin) {
        assert!(sent && count > 1);
        let check = |w: &WorkspaceStore, ids: &[String]| {
            let mut actual = tabs(w);
            actual.sort();
            assert_eq!(actual, ids);
        };
        expected.sort();
        check(&a, &expected);
        check(&b, &expected);
        if matches!(action, AfterDeletion::Rotate) {
            switch_epoch(&a, &mac, &group);
            let mut ka = group.credential_bytes().unwrap();
            let mut kb = old.credential_bytes().unwrap();
            settle_copy(&a, &mac, &mut ka);
            settle_copy(&b, &other, &mut kb);
            assert!(restore_replica_group(kb, other.clone()).unwrap().epoch_number() > old.epoch_number());
        } else {
            let cancel = matches!(action, AfterDeletion::Cancel);
            if cancel {
                expected.push(gone_tab(&b, "offline"));
                b.store.flush().unwrap();
            }
            let later = gone_tab(&a, "later");
            advance(61_000);
            assert_eq!(drain(&a, &mac, &group), 0);
            for days in [15, 16] {
                advance(days * 86_400_000);
                assert_eq!(drain(&a, &mac, &group), 0);
            }
            let start = other.log.lock().unwrap().len();
            let step = b.run_replica_sync(old.credential_bytes().unwrap(), other.clone(), true, false).unwrap();
            let SyncReplicaProgress::Review { review } = step.progress else { panic!("expected reset") };
            assert!(matches!(review.reason, SyncResetReason::ClockConflict));
            assert_eq!(review.edits, u64::from(cancel));
            if cancel {
                expected.sort();
                check(&b, &expected);
                b = reopen(b);
                check(&b, &expected);
                assert_eq!(b.replica_pending().unwrap().edits, 1);
                return;
            }
            expected.push(later);
            expected.sort();
            b.confirm_replica_reset(review).unwrap();
            assert_eq!(drain(&b, &other, &old), 0);
            assert!(other.log.lock().unwrap()[start..].iter().any(|r| r.2.ends_with("/page") && r.3 == 200));
            assert_eq!(drain(&a, &mac, &group), 0);
        }
        check(&a, &expected);
        check(&b, &expected);
        same_contents(&a, &b);
        return;
    }
    let (mut current, mut joined) = (group, old);
    expected.sort();
    for round in 0..3 {
        current = remove_rule_peer(&a, &mac, &current, &b, &other, &joined);
        if round == 0 && restart == 2 { b = reopen(b); }
        let backup = dir.join(format!("rejoin-{round}")).display().to_string();
        joined = readmit_rule_peer(&a, &mac, &current, &b, &other, backup, round == 2 && phrase);
        advance(61_000);
        assert_eq!(drain(&b, &other, &joined), 0);
        assert_eq!(drain(&a, &mac, &current), 0);
        let mut actual = tabs(&b);
        actual.sort();
        assert_eq!(actual, expected);
    }
    let (c, third) = second(&dir, "third");
    expected.extend(tabs(&c));
    expected.sort();
    let late = admit(&a, &mac, &current, &c, &third, dir.join("third-backup").display().to_string());
    install(&late, &third).unwrap();
    for _ in 0..3 {
        advance(61_000);
        assert_eq!(drain(&c, &third, &late.1), 0);
        assert_eq!(drain(&a, &mac, &current), 0);
        assert_eq!(drain(&b, &other, &joined), 0);
    }
    for store in [&a, &b, &c] {
        let v = store.store.replica_local().unwrap();
        assert!(v.retired_profiles.contains(&deleted));
        let mut actual = tabs(store);
        actual.sort();
        assert_eq!(actual, expected);
        assert!(items.iter().all(|id| v.is_archived(id)));
        assert!(!v.spaces.iter().any(|s| s.id == "extra" || s.id == "named"));
        assert!(store.routing().rules.is_empty());
        if rename {
            assert_eq!(v.items[&tab].title.as_deref(), Some("Edited"));
        } else {
            assert!(matches!(&v.items[&tab].kind, ararat_core::model::ItemKind::Tab { url, .. } if url == "https://edited.test/"));
        }
    }
    same_workspace(&a, &b);
    same_workspace(&a, &c);
}

fn discarded_reasons(w: &WorkspaceStore) -> Vec<String> {
    use ararat_core::sync::replica::Notice;
    w.store.with_replica(|r| Ok(r.notices().iter().filter_map(|n| match n {
        Notice::RestoreDiscarded { key, reason, .. } => Some(format!("{} {reason:?}", key.id)),
        _ => None,
    }).collect())).unwrap()
}
fn item_exists(w: &WorkspaceStore, id: &str) -> bool { w.store.replica_local().unwrap().items.contains_key(id) }
fn clear_archive_ids(w: &WorkspaceStore) -> Vec<String> {
    let items = w.replica_clear_archive_preview("w".into()).unwrap();
    let ids = items.iter().map(|i| i.id.clone()).collect();
    w.confirm_replica_clear_archive("w".into(), items).unwrap();
    ids
}
fn assert_live(w: &WorkspaceStore, id: &str) {
    let view = w.store.replica_local().unwrap();
    assert!(view.items.contains_key(id) && !view.is_archived(id), "{id} must stay open");
}

#[test]
#[ignore]
fn large_clear_split_after_lost_reply() {
    let (a, mac, dir, group, peer, other) = pair();
    a.show_space("w".into(), "home".into()).unwrap();
    let left = gone_tab(&a, "left");
    let right = gone_tab(&a, "right");
    let split = a.make_split("w".into(), right, left, crate::SplitSide::Right).unwrap().split;
    a.archive_item("w".into(), split.clone()).unwrap();
    for i in 0..63 {
        let id = gone_tab(&a, &format!("tab-{i}"));
        a.archive_item("w".into(), id).unwrap();
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let ids = clear_archive_ids(&a);
    assert_eq!(ids.len(), 66);
    assert_eq!(ids[63], split);
    advance(61_000);
    mac.lose_reply.lock().unwrap().replace("/commit".into());
    assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    let a = restart(a, &dir, &mac);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        let view = w.store.replica_local().unwrap();
        assert!(ids.iter().all(|id| !view.items.contains_key(id)));
    }
}

fn clear_pending_pane(signed: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap();
    a.show_space("w".into(), "gone".into()).unwrap();
    let (left, right) = (gone_tab(&a, "left"), gone_tab(&a, "right"));
    let split = a.make_split("w".into(), right.clone(), left.clone(), crate::SplitSide::Right).unwrap().split;
    let alone = gone_tab(&a, "alone");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let cleared = clear_archive_ids(&a);
    for id in [&split, &alone, &left, &right] { assert!(cleared.contains(id), "{cleared:?}"); }
    advance(61_000);
    if signed {
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
    }
    a.restore_item("w".into(), split.clone(), None).unwrap();
    for id in [&split, &left, &right] { assert_live(&a, id); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        assert!(!item_exists(w, &alone));
        for id in [&split, &left, &right] {
            if signed { assert!(!item_exists(w, id), "{id}"); } else { assert_live(w, id); }
        }
    }
    let mut want = if signed { vec![format!("{left} LocalClear"), format!("{right} LocalClear")] } else { vec![] };
    let mut got = discarded_reasons(&a);
    want.sort();
    got.sort();
    assert_eq!(got, want);
    assert!(discarded_reasons(&peer.0).is_empty());
}

#[test]
#[ignore]
fn clear_pending_pane_kept() { clear_pending_pane(false); }

#[test]
#[ignore]
fn clear_pending_pane_signed() { clear_pending_pane(true); }

#[test]
#[ignore]
fn notices_during_first_install() {
    let (a, mac, dir, group) = creator();
    assert_eq!(drain(&a, &mac, &group), 0);
    let db = rusqlite::Connection::open(dir.join("a.sqlite")).unwrap();
    assert_eq!(db.execute("UPDATE sync_replica SET slot=1 WHERE slot=0", []).unwrap(), 1);
    assert!(a.replica_notices().unwrap().restore.is_none());
}

fn clear_pending(mode: &str) {
    let solo = mode == "solo";
    let (mut a, mac, dir, group, others) = if solo {
        let (a, m, d, g) = creator();
        (a, m, d, g, None)
    } else {
        let (a, m, d, g, p, o) = pair();
        (a, m, d, g, Some((p, o)))
    };
    a.show_space("w".into(), "home".into()).unwrap();
    let add = |url: &str| a.create_tab("w".into(), url.into()).unwrap().selected_id.unwrap();
    let gone = add("https://clear.test/");
    a.archive_item("w".into(), gone.clone()).unwrap();
    let tab = add("https://keep.test/");
    let mut kept = vec![tab.clone()];
    let mut root = tab.clone();
    if mode == "split" {
        let pane = add("https://pane.test/");
        root = a.make_split("w".into(), pane.clone(), tab.clone(), crate::SplitSide::Right).unwrap().split;
        kept.extend([pane, root.clone()]);
    }
    if mode == "folder" {
        a.create_folder("w".into(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
        a.move_item("w".into(), tab.clone(), "docs".into(), 0, false).unwrap();
    }
    if matches!(mode, "many" | "twice") {
        for i in 0..68 {
            let id = add(&format!("https://many.test/{i}"));
            a.archive_item("w".into(), id).unwrap();
        }
    }
    let undo = matches!(mode, "solo" | "undo");
    let batch = if undo {
        a.live_archive_today("w".into(), "home".into(), None).unwrap().batch
    } else {
        a.archive_item("w".into(), root.clone()).unwrap();
        None
    };
    if !undo {
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        if let Some((p,o)) = &others { drain(&p.0, o, &p.1); }
    }
    if mode == "second" {
        a.rename_space("w".into(), "home".into(), "Signed".into()).unwrap();
        advance(61_000);
        *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        mac.before.lock().unwrap().take();
    }
    let listed = a.replica_clear_archive_preview("w".into()).unwrap();
    assert!(listed.iter().any(|item| item.id == root));
    if mode == "twice" { assert_eq!(listed.len(), 70); }
    a.confirm_replica_clear_archive("w".into(), listed).unwrap();
    assert!(kept.iter().all(|id| a.store.waiting_clear().contains(id)));
    if matches!(mode, "slot" | "signed" | "rejected" | "signed_again") {
        let editor = a.clone();
        let id = root.clone();
        let route = if mode == "slot" { "/slot" } else { "/commit" };
        let mut once = true;
        *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
            if once && url.ends_with(route) {
                once = false;
                editor.restore_item("w".into(), id.clone(), None).unwrap();
                return route == "/commit";
            }
            false
        }));
        advance(61_000);
        let result = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false);
        assert_eq!(result.is_err(), mode != "slot");
        mac.before.lock().unwrap().take();
        assert!(!a.store.replica_local().unwrap().is_archived(&tab));
    } else if mode == "lost" {
        advance(61_000);
        mac.commit_bodies.lock().unwrap().replace(vec![]);
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        assert!(mac.lose_reply.lock().unwrap().is_none());
        a.restore_item("w".into(), root.clone(), None).unwrap();
    } else if let Some(batch) = batch {
        let restored = a.undo_clear_today("w".into(), batch).unwrap();
        assert!(restored.spaces.iter().any(|s| s.today.iter().any(|row| row.id == tab)));
    } else if mode != "plain" {
        let restored = a.restore_item("w".into(), root.clone(), None).unwrap();
        if mode == "twice" { assert_eq!(restored.selected_id.as_ref(), Some(&tab)); }
    }
    if mode == "second" { assert!(!a.store.waiting_clear().contains(&tab)); }
    let archived = matches!(mode, "again" | "twice");
    if archived {
        let view = a.archive_item("w".into(), tab.clone()).unwrap();
        assert_eq!(view.archive.len(), 1);
        assert_eq!(view.archive[0].id, tab);
    }
    if mode == "twice" {
        let listed = a.replica_clear_archive_preview("w".into()).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id, tab);
        assert!(a.confirm_replica_clear_archive("w".into(), listed).unwrap().archive.is_empty());
    }
    if mode == "signed_again" {
        a.archive_item("w".into(), tab.clone()).unwrap();
    }
    if mode == "rejected" {
        let (p, o) = others.as_ref().unwrap();
        advance(61_000);
        p.0.rename_space("w".into(), "home".into(), "Changed".into()).unwrap();
        assert_eq!(drain(&p.0, o, &p.1), 0);
    }
    if mode == "restart" { a.save_replica_pending().unwrap(); }
    if matches!(mode, "restart" | "lost") { a = restart(a, &dir, &mac); }
    if mode == "lost" {
        let db = rusqlite::Connection::open(dir.join("a.sqlite")).unwrap();
        db.execute_batch(&format!("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
            WHEN NOT EXISTS(SELECT 1 FROM records WHERE kind='item' AND id='{tab}')
            BEGIN SELECT RAISE(ABORT,'interrupted'); END")).unwrap();
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_replica WHERE slot=1", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
        assert!(a.store.replica_local().unwrap().items.contains_key(&tab));
        assert!(a.replica_notices().unwrap().restore.is_none());
        db.execute_batch("DROP TRIGGER interrupt").unwrap();
        a = restart(a, &dir, &mac);
    } else if !mode.starts_with("signed") { advance(61_000); }
    assert_eq!(drain(&a, &mac, &group), 0);
    let signed = matches!(mode, "lost" | "signed" | "signed_again");
    if mode == "lost" {
        let bodies = mac.commit_bodies.lock().unwrap().take().unwrap();
        assert!(bodies.len() >= 2);
        assert_eq!(bodies[0], bodies[1]);
        let keys = ararat_core::sync::crypto::item::ItemKeys::new(&group.secrets.content, group.epoch.group(), 1);
        let mut wanted = [keys.name("item", &gone), keys.name("item", &tab)];
        wanted.sort();
        let mut clears = 0;
        for body in &bodies {
            let commit = decode(body, LOG_LIMIT).unwrap();
            let mut deleted = Vec::new();
            for row in commit.as_array().unwrap()[1].as_array().unwrap() {
                let header = row.as_array().unwrap()[0].as_array().unwrap()[0].as_array().unwrap();
                if header[8] == Value::Bool(true) {
                    deleted.push(<[u8; 32]>::try_from(header[5].as_bytes().unwrap().as_slice()).unwrap());
                }
            }
            if !deleted.is_empty() {
                deleted.sort();
                assert_eq!(deleted, wanted);
                clears += 1;
            }
        }
        assert_eq!(clears, 2);
    }
    let mut reopened = None;
    if signed {
        a = restart(a, &dir, &mac);
        let notice = a.replica_notices().unwrap().restore.unwrap();
        assert_eq!(notice.title, "https://keep.test/");
        assert_eq!(notice.url.as_deref(), Some("https://keep.test/"));
        assert!(matches!(notice.reason, SyncRestoreLoss::LocalClear));
        reopened = a.create_tab("w".into(), notice.url.unwrap()).unwrap().selected_id;
        assert_ne!(reopened.as_ref(), Some(&tab));
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    } else {
        assert!(a.replica_notices().unwrap().restore.is_none());
    }
    if let Some((p,o)) = &others { converge(&a, &mac, &group, p, o); }
    for store in std::iter::once(&a).chain(others.iter().map(|(p,_)| &p.0)) {
        let db = store.store.replica_local().unwrap();
        let view = store.snapshot("w".into());
        assert!(!db.items.contains_key(&gone));
        if signed || matches!(mode, "plain" | "twice") {
            assert!(!db.items.contains_key(&tab));
            if let Some(id) = &reopened { assert!(db.items.contains_key(id)); }
        } else {
            for id in &kept {
                assert!(db.items.contains_key(id), "{mode} lost {id}");
                assert_eq!(db.is_archived(id), archived);
            }
            assert_eq!(view.archive.iter().any(|row| row.id == tab), archived);
            if undo { assert!(view.spaces.iter().any(|s| s.today.iter().any(|row| row.id == tab))); }
        }
    }
}

#[test]
#[ignore]
fn clear_pending_solo() { clear_pending("solo"); }

#[test]
#[ignore]
fn clear_pending_undo() { clear_pending("undo"); }

#[test]
#[ignore]
fn clear_pending_restore() { clear_pending("restore"); }

#[test]
#[ignore]
fn clear_pending_again() { clear_pending("again"); }

#[test]
#[ignore]
fn clear_pending_restart() { clear_pending("restart"); }

#[test]
#[ignore]
fn clear_pending_folder() { clear_pending("folder"); }

#[test]
#[ignore]
fn clear_pending_split() { clear_pending("split"); }

#[test]
#[ignore]
fn clear_pending_many() { clear_pending("many"); }

#[test]
#[ignore]
fn clear_pending_slot() { clear_pending("slot"); }

#[test]
#[ignore]
fn clear_pending_signed() { clear_pending("signed"); }

#[test]
#[ignore]
fn clear_pending_lost() { clear_pending("lost"); }

#[test]
#[ignore]
fn clear_pending_plain() { clear_pending("plain"); }

#[test]
#[ignore]
fn clear_pending_twice() { clear_pending("twice"); }

#[test]
#[ignore]
fn clear_pending_signed_again() { clear_pending("signed_again"); }

#[test]
#[ignore]
fn clear_pending_rejected() { clear_pending("rejected"); }

#[test]
#[ignore]
fn clear_pending_second() { clear_pending("second"); }

#[test]
#[ignore]
fn clear_pending_arc_reimport() {
    let (a, mac, _dir, group, peer, other) = pair();
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    a.show_space("w".into(), "named".into()).unwrap();
    a.archive_item("w".into(), "small".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let listed = a.replica_clear_archive_preview("w".into()).unwrap();
    assert!(listed.iter().any(|item| item.id == "small"));
    a.confirm_replica_clear_archive("w".into(), listed).unwrap();
    import_data(&a, little());
    assert!(!a.store.replica_local().unwrap().is_archived("small"));
    assert!(!a.store.waiting_clear().contains("small"));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        let db = w.store.replica_local().unwrap();
        assert!(db.items.contains_key("small") && !db.is_archived("small"));
        assert!(w.replica_notices().unwrap().restore.is_none());
    }
}

fn space_reimport(sent: bool, cleared: bool, extra: usize) {
    use serde_json::json;
    let (a, mac, _dir, group, peer, other) = pair();
    let mut sidebar: serde_json::Value = serde_json::from_str(
        include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json")
    ).unwrap();
    let items = sidebar["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
    let pinned = items.iter().position(|v| v == "pin-work").unwrap() + 1;
    for i in 0..extra {
        let id = format!("again-{i:04}");
        items[pinned]["childrenIds"].as_array_mut().unwrap().push(json!(id));
        items.extend([json!(id), json!({"id":id, "parentID":"pin-work", "childrenIds":[],
            "data":{"tab":{"savedURL":format!("https://again.test/{i}")}}})]);
    }
    let import = || import_data(&a, sidebar.clone());
    let places = |w: &WorkspaceStore| {
        let db = w.store.replica_local().unwrap();
        db.items.iter().filter(|(id, _)| !db.is_archived(id))
            .map(|(id, item)| (id.clone(), item.membership.parent.clone()))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    import();
    converge(&a, &mac, &group, &peer, &other);
    a.live_delete_space("w".into(), "space-work".into()).unwrap();
    if cleared {
        let listed = a.replica_clear_archive_preview("w".into()).unwrap();
        assert!(!listed.is_empty());
        a.confirm_replica_clear_archive("w".into(), listed).unwrap();
    }
    if sent {
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
    }
    import();
    let wanted = places(&a);
    for id in ["folder-docs", "tab-spec", "split-1", "tab-a", "tab-b", "tab-mail"] {
        assert!(wanted.contains_key(id));
    }
    advance(61_000);
    if extra > 0 {
        let count = |w: &WorkspaceStore| places(w).keys().filter(|id| id.starts_with("again-")).count();
        assert_eq!(count(&a), extra);
        let mut commits = 0;
        *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
            if !url.ends_with("/commit") { return false; }
            commits += 1;
            commits == 2
        }));
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        mac.before.lock().unwrap().take();
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
        assert!(peer.0.snapshot("w".into()).spaces.iter().any(|s| s.id == "space-work"));
        let first = count(&peer.0);
        eprintln!("Space restored with {first} of {extra} tabs in first commit");
        assert!(first < extra);
    }
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        assert_eq!(places(store), wanted);
        assert!(store.replica_notices().unwrap().restore.is_none());
    }
}

#[test]
#[ignore]
fn clear_pending_space_reimport() { space_reimport(false, true, 0); }

#[test]
#[ignore]
fn space_reimport_before_send() { space_reimport(false, false, 0); }

#[test]
#[ignore]
fn space_reimport_after_send() { space_reimport(true, false, 0); }

#[test]
#[ignore]
fn space_reimport_across_commits() { space_reimport(true, false, 850); }

#[test]
#[ignore]
fn row_delete_after_remote_restore() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    let id = gone_tab(&a, "page");
    let rest = gone_tab(&a, "rest");
    a.archive_item("w".into(), id.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    b.restore_item("w".into(), id.clone(), None).unwrap();
    b.select_item("w".into(), rest).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    a.delete_archive_row("w".into(), id.clone()).unwrap();
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    drain(&a, &mac, &group);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!(view.items.contains_key(&id) && !view.is_archived(&id));
    }
}

#[test]
#[ignore]
fn row_delete_offline_restart() {
    let (a, mac, dir, group, peer, other) = pair();
    let id = gone_tab(&a, "offline");
    let keep = gone_tab(&a, "neighbor");
    for item in [&id, &keep] { a.archive_item("w".into(), item.clone()).unwrap(); }
    converge(&a, &mac, &group, &peer, &other);
    let requests = mac.log.lock().unwrap().len();
    let check = |w: &WorkspaceStore| {
        let pending = w.replica_pending().unwrap();
        assert_eq!((pending.edits, pending.items), (1, 1));
        let db = w.store.replica_local().unwrap();
        assert!(db.items.contains_key(&id) && db.is_archived(&id));
        let rows = w.snapshot("w".into()).archive;
        assert!(rows.iter().all(|row| row.id != id));
        assert!(rows.iter().any(|row| row.id == keep));
    };
    let view = a.delete_archive_row("w".into(), id.clone()).unwrap();
    assert!(view.archive.iter().all(|row| row.id != id));
    check(&a);
    let a = restart(a, &dir, &mac);
    check(&a);
    assert_eq!(mac.log.lock().unwrap().len(), requests);
    assert!(peer.0.snapshot("w".into()).archive.iter().any(|row| row.id == id));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        let db = store.store.replica_local().unwrap();
        assert!(!db.items.contains_key(&id));
        assert!(db.items.contains_key(&keep) && db.is_archived(&keep));
        assert_eq!(store.replica_pending().unwrap().edits, 0);
    }
}

#[test]
#[ignore]
fn row_delete_restore() {
    let (a, mac, _, group, peer, other) = pair();
    let id = gone_tab(&a, "restore");
    a.archive_item("w".into(), id.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    a.delete_archive_row("w".into(), id.clone()).unwrap();
    assert!(a.store.waiting_clear().contains(&id));
    a.restore_item("w".into(), id.clone(), None).unwrap();
    assert!(!a.store.waiting_clear().contains(&id));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        let db = store.store.replica_local().unwrap();
        assert!(db.items.contains_key(&id) && !db.is_archived(&id));
        assert!(store.replica_notices().unwrap().restore.is_none());
    }
}

#[test]
#[ignore]
fn row_delete_split() {
    let (a, mac, _, group, peer, other) = pair();
    a.show_space("w".into(), "home".into()).unwrap();
    let keep = gone_tab(&a, "folder");
    a.create_folder("w".into(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.move_item("w".into(), keep.clone(), "docs".into(), 0, false).unwrap();
    a.archive_item("w".into(), keep.clone()).unwrap();
    let prior = gone_tab(&a, "prior");
    a.archive_item("w".into(), prior.clone()).unwrap();
    let x = gone_tab(&a, "x");
    let y = gone_tab(&a, "y");
    let split = a.make_split("w".into(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap().split;
    a.archive_item("w".into(), split.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let mut listed = a.replica_clear_archive_preview("w".into()).unwrap();
    listed.retain(|row| row.id == prior);
    a.confirm_replica_clear_archive("w".into(), listed).unwrap();
    a.delete_archive_row("w".into(), split.clone()).unwrap();
    let pending = a.replica_pending().unwrap();
    assert_eq!((pending.edits, pending.items), (2, 4));
    let deleted = [prior, split, x, y];
    assert_eq!(*a.store.waiting_clear(), deleted.iter().cloned().collect());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, &peer.0] {
        let db = store.store.replica_local().unwrap();
        assert!(deleted.iter().all(|id| !db.items.contains_key(id)));
        assert!(db.items.contains_key("docs") && db.items.contains_key(&keep) && db.is_archived(&keep));
    }
}

#[test]
#[ignore]
fn row_delete_profile_and_pin() {
    let (a, mac, _, group) = creator();
    a.show_space("w".into(), "home".into()).unwrap();
    let keep = gone_tab(&a, "elsewhere");
    a.archive_item("w".into(), keep.clone()).unwrap();
    a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    a.create_space_in_profile("w".into(), "Work".into(), "work".into(), "Profile 2".into()).unwrap();
    a.show_space("w".into(), "work".into()).unwrap();
    let id = gone_tab(&a, "here");
    a.archive_item("w".into(), id.clone()).unwrap();
    assert_eq!(drain(&a, &mac, &group), 0);
    assert!(a.delete_archive_row("w".into(), keep.clone()).is_err());
    let pins = mac.pins.lock().unwrap().take().unwrap();
    assert!(a.delete_archive_row("w".into(), id.clone()).is_err());
    mac.pins.lock().unwrap().replace(pins);
    assert!(a.store.waiting_clear().is_empty());
    assert!(a.snapshot("w".into()).archive.iter().any(|row| row.id == id));
    a.delete_archive_row("w".into(), id.clone()).unwrap();
    assert_eq!(*a.store.waiting_clear(), [id.clone()].into_iter().collect());
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let db = a.store.replica_local().unwrap();
    assert!(db.items.contains_key(&keep) && !db.items.contains_key(&id));
}

#[test]
fn row_delete_without_sync_is_immediate() {
    let dir = test_folder::create();
    let path = dir.join("local.sqlite").display().to_string();
    let a = WorkspaceStore::open(path.clone()).unwrap();
    a.create_space("w".into(), "Home".into(), "home".into()).unwrap();
    let id = a.create_tab("w".into(), "https://local.test/".into()).unwrap().selected_id.unwrap();
    a.archive_item("w".into(), id.clone()).unwrap();
    a.delete_archive_row("w".into(), id.clone()).unwrap();
    assert!(a.store.waiting_clear().is_empty());
    drop(a);
    let reopened = WorkspaceStore::open(path).unwrap();
    assert!(!reopened.workspace.lock().unwrap().items.contains_key(&id));
}

fn held_row(shared: bool, split: bool, url: bool, restored: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let id = gone_tab(&a, "page");
    let neighbor = gone_tab(&a, "regular");
    let mut targets = vec![id.clone()];
    let row = if split {
        let second = gone_tab(&a, "second");
        let root = a.make_split("w".into(), second.clone(), id.clone(), crate::SplitSide::Right).unwrap().split;
        targets.extend([second, root.clone()]);
        root
    } else { id.clone() };
    if shared {
        if restored {
            a.archive_item("w".into(), row.clone()).unwrap();
            a.archive_item("w".into(), neighbor.clone()).unwrap();
        }
        converge(&a, &mac, &group, &peer, &other);
    }
    if url {
        a.set_tab_url("w".into(), id.clone(), format!("https://page.test/{}", "x".repeat(LOG_LIMIT))).unwrap();
    } else {
        a.rename_tab("w".into(), id.clone(), "x".repeat(LOG_LIMIT)).unwrap();
    }
    advance(61_000);
    drain(&a, &mac, &group);
    if restored {
        for key in [&id, &neighbor] {
            peer.0.restore_item("w".into(), key.clone(), None).unwrap();
        }
        advance(61_000);
        drain(&peer.0, &other, &peer.1);
    } else {
        a.archive_item("w".into(), row.clone()).unwrap();
        advance(61_000);
        drain(&a, &mac, &group);
    }
    assert_eq!(a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap(), Some(ararat_core::sync::replica::Limit::Oversized));
    if restored {
        a.delete_archive_row("w".into(), neighbor.clone()).unwrap();
        assert!(a.store.waiting_clear().contains(&neighbor));
    }
    a.delete_archive_row("w".into(), row).unwrap();
    let db = a.store.replica_local().unwrap();
    for key in &targets {
        assert!(!db.items.contains_key(key));
        assert!(!a.store.waiting_clear().contains(key));
    }
    if restored {
        assert!(a.store.waiting_clear().contains(&neighbor));
    }
    let a = restart(a, &dir, &mac);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        let db = w.store.replica_local().unwrap();
        assert!(targets.iter().all(|key| !db.items.contains_key(key)));
        assert!(db.items.contains_key(&neighbor) && !db.is_archived(&neighbor));
        assert_eq!(w.replica_pending().unwrap().edits, 0);
    }
}

#[test]
#[ignore]
fn held_new_row() { held_row(false, false, false, false); }

#[test]
#[ignore]
fn held_shared_row() { held_row(true, false, false, false); }

#[test]
#[ignore]
fn held_url_row() { held_row(true, false, true, false); }

#[test]
#[ignore]
fn held_split_row() { held_row(true, true, false, false); }


#[test]
#[ignore]
fn held_only_row_loses_protection() { held_row(true, false, false, true); }

fn delete_edited_row(case: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    let id = gone_tab(&a, "page");
    gone_tab(&a, "rest");
    if case != "new" { converge(&a, &mac, &group, &peer, &other); }
    let size = match case {
        "below" => ararat_core::sync::crypto::item::ITEM_LIMIT - 4096,
        "send below" => ararat_core::sync::crypto::item::ITEM_LIMIT - 3072,
        "send above" => ararat_core::sync::crypto::item::ITEM_LIMIT - 1024,
        "boundary" | "send equal" => ararat_core::sync::crypto::item::ITEM_LIMIT - 2048,
        _ => LOG_LIMIT,
    };
    if case == "url" {
        a.set_tab_url("w".into(), id.clone(), format!("https://page.test/{}", "x".repeat(size))).unwrap();
    } else {
        a.rename_tab("w".into(), id.clone(), "x".repeat(size)).unwrap();
    }
    if case == "held then short" {
        advance(61_000);
        drain(&a, &mac, &group);
        assert_eq!(a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap(), Some(ararat_core::sync::replica::Limit::Oversized));
    }
    if matches!(case, "short" | "held then short") {
        a.rename_tab("w".into(), id.clone(), "short".into()).unwrap();
    }
    a.archive_item("w".into(), id.clone()).unwrap();
    if case.starts_with("send ") {
        advance(61_000);
        drain(&a, &mac, &group);
        let limit = a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap();
        if case == "send below" {
            assert_eq!(limit, None);
            assert_eq!(a.replica_pending().unwrap().edits, 0);
            drain(&peer.0, &other, &peer.1);
            let remote = peer.0.store.replica_local().unwrap();
            assert!(remote.is_archived(&id));
            assert_eq!(remote.items[&id].title.as_ref().unwrap().len(), size);
        } else {
            assert_eq!(limit, Some(ararat_core::sync::replica::Limit::Oversized));
        }
    }
    let a = if case == "reopen" { restart(a, &dir, &mac) } else { a };
    a.delete_archive_row("w".into(), id.clone()).unwrap();
    let waiting = a.store.waiting_clear().contains(&id);
    assert_eq!(a.store.replica_local().unwrap().items.contains_key(&id), waiting);
    for _ in 0..4 {
        advance(61_000);
        drain(&a, &mac, &group);
        drain(&peer.0, &other, &peer.1);
    }
    for w in [&a, &peer.0] {
        assert!(!w.store.replica_local().unwrap().items.contains_key(&id));
        assert!(!w.store.waiting_clear().contains(&id));
        assert_eq!(w.replica_pending().unwrap().edits, 0);
    }
    assert_eq!(waiting, matches!(case, "below" | "send below" | "short"));
}

#[test]
#[ignore]
fn at_once_shared_row() { delete_edited_row("shared"); }

#[test]
#[ignore]
fn at_once_new_row() { delete_edited_row("new"); }

#[test]
#[ignore]
fn at_once_url_row() { delete_edited_row("url"); }

#[test]
#[ignore]
fn at_once_reopen_row() { delete_edited_row("reopen"); }

#[test]
#[ignore]
fn at_once_below_limit() { delete_edited_row("below"); }

#[test]
#[ignore]
fn at_once_shortened() { delete_edited_row("short"); }

#[test]
#[ignore]
fn at_once_shortened_after_hold() { delete_edited_row("held then short"); }

#[test]
#[ignore]
fn at_once_boundary() { delete_edited_row("boundary"); }

#[test]
#[ignore]
fn row_size_below() { delete_edited_row("send below"); }

#[test]
#[ignore]
fn row_size_equal() { delete_edited_row("send equal"); }

#[test]
#[ignore]
fn row_size_above() { delete_edited_row("send above"); }

fn delete_held_move(whole: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 440, "pin-named");
    assert_eq!(drain(&a, &mac, &group), 0);
    drain(&peer.0, &other, &peer.1);
    hold(&a, &mac, &group);
    assert_eq!(a.store.with_replica(|r| Ok(r.send_status()?.limit)).unwrap(), Some(ararat_core::sync::replica::Limit::Oversized));
    let count = if whole { 440 } else { 60 };
    for i in 0..count {
        let id = format!("tab-{i:05}");
        a.archive_item("w".into(), id.clone()).unwrap();
        if !whole {
            a.delete_archive_row("w".into(), id).unwrap();
        }
    }
    if whole {
        let rows = a.snapshot("w".into()).archive;
        assert_eq!(rows.len(), count);
        for row in rows {
            a.delete_archive_row("w".into(), row.id).unwrap();
        }
    }
    assert!(a.store.waiting_clear().is_empty());
    let a = restart(a, &dir, &mac);
    for _ in 0..4 {
        advance(61_000);
        drain(&a, &mac, &group);
        drain(&peer.0, &other, &peer.1);
    }
    for w in [&a, &peer.0] {
        let db = w.store.replica_local().unwrap();
        for i in 0..440 {
            let id = format!("tab-{i:05}");
            assert_eq!(db.items.contains_key(&id), i >= count, "{id}");
            if i >= count { assert!(!db.is_archived(&id)); }
        }
        assert!(w.store.waiting_clear().is_empty());
        assert_eq!(w.replica_pending().unwrap().edits, 0);
    }
}

#[test]
#[ignore]
fn by_count_row() { delete_held_move(false); }

#[test]
#[ignore]
fn whole_folder_row() { delete_held_move(true); }

fn home_space(view: &crate::WorkspaceSnapshot) -> &crate::SpaceSnapshot {
    view.spaces.iter().find(|s| s.id == "home").unwrap()
}

#[test]
#[ignore]
fn browsing_across_interrupted_pages() {
    let (a, mac, dir, group, peer, other) = pair();
    let tab = home_space(&a.snapshot("w".into())).today[0].id.clone();
    peer.0.create_tab("w".into(), "https://seed.test/".into()).unwrap();
    add_unseen_tabs(&peer.0, 0, 260);
    advance(61_000);
    drain(&peer.0, &other, &peer.1);
    let start = mac.log.lock().unwrap().len();
    let mut first = true;
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        url.ends_with("/page") && !std::mem::take(&mut first)
    }));
    let receive = |store: &WorkspaceStore| store.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), false, false);
    assert!(receive(&a).err().unwrap().to_string().contains("Relay request failed"));
    mac.before.lock().unwrap().take();
    let a = restart(a, &dir, &mac);
    advance(61_000);
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    let editor = a.clone();
    let id = tab.clone();
    let visits = Arc::new(AtomicUsize::new(0));
    let count = visits.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, _, _, _| {
        let n = count.fetch_add(1, SeqCst) + 1;
        let mut w = editor.workspace.lock().unwrap();
        let mut item = w.items[&id].clone();
        item.kind = ararat_core::model::ItemKind::Tab {
            url: format!("https://visit.test/{n}"), saved_title: Some(format!("Reading {n}")),
        };
        let op = Op::Put(Record::Item(item));
        w.apply(&op);
        editor.store.write_confirmed(vec![op]).unwrap();
    }));
    let mut cycle = receive(&a).unwrap();
    mac.hook.lock().unwrap().take();
    let n = visits.load(SeqCst);
    assert!(n >= 2);
    let log = mac.log.lock().unwrap();
    let requests = &log[start..];
    assert_eq!(requests.iter().filter(|r| r.2.ends_with("/page")).count(), 3);
    assert!(requests.len() <= 8, "{} requests", requests.len());
    drop(log);
    let snapshot = a.snapshot("w".into());
    let received = snapshot.spaces.iter().find(|s| s.id == "space-b").unwrap();
    assert_eq!(received.today.iter().filter(|r| r.id.starts_with("unseen-")).count(), 260);
    for _ in 0..5 {
        if cycle.pending == 0 { break; }
        let delay = a.schedule_replica(keys.clone(), mac.clone(), false).unwrap().unwrap();
        advance(delay * 1000);
        cycle = receive(&a).unwrap();
    }
    assert_eq!(cycle.pending, 0);
    assert!(matches!(cycle.progress, SyncReplicaProgress::Current));
    drain(&peer.0, &other, &peer.1);
    for w in [&a, &peer.0] {
        let view = w.snapshot("w".into());
        let row = view.spaces.iter().flat_map(|s| &s.today).find(|r| r.id == tab).unwrap();
        assert_eq!(row.url.as_ref().unwrap(), &format!("https://visit.test/{n}"));
        assert_eq!(row.title, format!("Reading {n}"));
    }
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn ticking_page_title_reaches_peer() {
    let (a, mac, _dir, group, peer, other) = pair();
    let id = home_space(&a.snapshot("w".into())).today[0].id.clone();
    let keys = group.credential_bytes().unwrap();
    a.schedule_replica(keys.clone(), mac.clone(), true).unwrap();
    let schedule = || a.schedule_replica(keys.clone(), mac.clone(), false).unwrap();
    let send = || a.run_replica_sync(keys.clone(), mac.clone(), false, false).unwrap();
    let mut sent = false;
    for n in 1..=24 {
        advance(1000);
        {
            let mut w = a.workspace.lock().unwrap();
            let mut item = w.items[&id].clone();
            let ararat_core::model::ItemKind::Tab { saved_title, .. } = &mut item.kind else { unreachable!() };
            *saved_title = Some(format!("Reading {n}"));
            let op = Op::Put(Record::Item(item));
            w.apply(&op);
            a.store.write_confirmed(vec![op]).unwrap();
        }
        if schedule() == Some(0) {
            sent |= send().pending == 0;
        }
    }
    assert!(sent);
    if let Some(delay) = schedule() {
        advance(delay * 1000);
        send();
    }
    assert_eq!(a.replica_pending().unwrap().edits, 0);
    drain(&peer.0, &other, &peer.1);
    let view = peer.0.snapshot("w".into());
    let row = view.spaces.iter().flat_map(|s| &s.today).find(|r| r.id == id).unwrap();
    assert_eq!(row.title, "Reading 24");
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn move_while_receiving_folder_deletion() {
    let (a, mac, _dir, group, peer, other) = pair();
    let tab = home_space(&a.snapshot("w".into())).today[0].id.clone();
    a.select_item("w".into(), tab.clone()).unwrap();
    a.create_folder("w".into(), "gone".into(), "Gone".into(), "home:pinned".into(), 0, vec![]).unwrap();
    drain(&a, &mac, &group);
    drain(&peer.0, &other, &peer.1);
    peer.0.delete_folder("w".into(), "gone".into()).unwrap();
    advance(61_000);
    drain(&peer.0, &other, &peer.1);
    a.rename_space("w".into(), "home".into(), "Local".into()).unwrap();
    let editor = a.clone();
    let id = tab.clone();
    let moved = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let attempted = moved.clone();
    *mac.hook.lock().unwrap() = Some(Box::new(move |_, url, _, _| {
        if url.ends_with("/page") && !attempted.swap(true, SeqCst) {
            let view = editor.move_item("w".into(), id.clone(), "gone".into(), 0, false).unwrap();
            assert!(home_space(&view).pinned.iter().any(|r| r.id == id && r.parent_id == "gone"));
        }
    }));
    drain(&a, &mac, &group);
    mac.hook.lock().unwrap().take();
    assert!(moved.load(SeqCst));
    assert!(a.move_item("w".into(), tab.clone(), "gone".into(), 0, false).is_err());
    drain(&peer.0, &other, &peer.1);
    for w in [&a, &peer.0] {
        let snapshot = w.snapshot("w".into());
        let home = home_space(&snapshot);
        assert_eq!(home.title, "Local");
        assert!(!home.pinned.iter().any(|r| r.id == "gone"));
        assert!(home.today.iter().any(|r| r.id == tab));
    }
    let local = a.workspace.lock().unwrap();
    assert_eq!(local.items[&tab].lifecycle, ararat_core::model::Lifecycle::Open);
    assert_eq!(local.selected("w"), Some(tab.as_str()));
    drop(local);
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn edits_after_unsent_commit() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_tab("w".into(), "https://fourth.test/".into()).unwrap();
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    let ids: Vec<_> = home_space(&a.snapshot("w".into())).today.iter().map(|r| r.id.clone()).collect();
    let [title, url, moved, archived] = ids.as_slice() else { panic!() };
    a.rename_tab("w".into(), title.clone(), "Mine".into()).unwrap();
    a.set_tab_url("w".into(), url.clone(), "https://new.test/".into()).unwrap();
    a.move_item("w".into(), moved.clone(), "home:pinned".into(), 0, false).unwrap();
    a.archive_item("w".into(), archived.clone()).unwrap();
    advance(61_000);
    *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
    assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).err().unwrap().to_string().contains("Relay request failed"));
    mac.before.lock().unwrap().take();
    advance(61_000);
    for id in [title, moved, archived] {
        b.set_tab_url("w".into(), id.clone(), "https://peer.test/".into()).unwrap();
    }
    b.move_item("w".into(), url.clone(), "home:pinned".into(), 0, false).unwrap();
    drain(b, &other, &peer.1);
    advance(61_000);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    for w in [&a, b] {
        let view = w.snapshot("w".into());
        let home = home_space(&view);
        let renamed = home.today.iter().find(|r| &r.id == title).unwrap();
        assert_eq!(renamed.title, "Mine");
        assert_eq!(renamed.url.as_deref(), Some("https://peer.test/"));
        for (id, expected) in [(url, "https://new.test/"), (moved, "https://peer.test/")] {
            assert!(home.pinned.iter().any(|r| &r.id == id && r.url.as_deref() == Some(expected)));
        }
        assert!(view.archive.iter().any(|r| &r.id == archived && r.url == "https://peer.test/"));
    }
    same_workspace(&a, &peer.0);
}

#[test]
#[ignore]
fn reimport_before_deletions_leave_this_mac() {
    let (a, mac, dir, group, peer, other) = pair();
    let import = || {
        let result = a.import_arc_sidebar("w".into(),
            include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json").into(),
            None, None, Some(include_str!("../../../ararat-core/tests/fixtures/link-routing-synthetic.json").into()),
            None, None).unwrap();
        assert!(result.workspace_refusal.is_none());
    };
    import();
    drain(&a, &mac, &group);
    let b = &peer.0;
    drain(b, &other, &peer.1);
    a.delete_rule("w".into(), "meet".into()).unwrap();
    a.delete_folder("w".into(), "folder-docs".into()).unwrap();
    a.live_delete_space("w".into(), "space-work".into()).unwrap();
    import();
    a.rename_space("w".into(), "space-work".into(), "Again".into()).unwrap();
    a.rename_folder("w".into(), "folder-docs".into(), "Restored folder".into()).unwrap();
    a.move_rule("w".into(), "meet".into(), 1).unwrap();
    b.rename_space("w".into(), "space-work".into(), "Old space".into()).unwrap();
    b.rename_folder("w".into(), "folder-docs".into(), "Old folder".into()).unwrap();
    b.move_rule("w".into(), "meet".into(), 2).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).unwrap();
    let a = restart(a, &dir, &mac);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    for w in [&a, b] {
        let view = w.snapshot("w".into());
        let space = view.spaces.iter().find(|s| s.id == "space-work").unwrap();
        assert_eq!(space.title, "Again");
        assert!(space.pinned.iter().any(|r| r.id == "folder-docs" && r.title == "Restored folder"));
        assert_eq!(w.routing().rules[1].id, "meet");
    }
}

fn check_join_requests(log: &[(u64, String, String, u16)], delays: &[u64]) {
    let mut waits = delays.iter();
    let mut busy = 0;
    for (i, request) in log.iter().enumerate() {
        if request.3 == 429 {
            busy += 1;
            assert!(busy <= 3, "more than three 429 responses");
            let seconds = waits.next().expect("missing retry delay");
            assert!(log[i + 1].0 >= request.0 + seconds * 1000, "retried before Retry-After");
        }
    }
    assert_eq!(busy, delays.len());
}

fn check_join_pages(pages: &[(Vec<u8>, u16)]) {
    let mut received = std::collections::HashSet::new();
    let mut retry = None;
    for (cursor, status) in pages {
        if let Some(previous) = retry.take() {
            assert_eq!(cursor, previous, "resumed at a different cursor");
        }
        match status {
            200 => assert!(received.insert(cursor), "read a successful page twice"),
            429 => retry = Some(cursor),
            _ => panic!("unexpected page status {status}"),
        }
    }
    assert!(!received.is_empty() && retry.is_none());
}

fn install_large(peer: &AdmittedPeer, other: &Arc<Mac>) {
    fn read_join<T>(delays: &std::cell::RefCell<Vec<u64>>, step: impl Fn() -> Result<T, CoreError>) -> Result<T, CoreError> {
        for _ in 0..32 {
            match step() {
                Err(CoreError::Sync { kind: crate::SyncFailureKind::JoinPending, .. }) => advance(1_000),
                Err(CoreError::Sync { kind: crate::SyncFailureKind::RelayBusy { retry_after: Some(seconds) }, .. }) => {
                    assert_eq!(seconds, 60, "relay asked for 60 seconds");
                    delays.borrow_mut().push(seconds);
                    advance((seconds + 1) * 1_000);
                }
                result => return result,
            }
        }
        panic!("Join still pending after 32 attempts");
    }

    let pages = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = pages.clone();
    *other.hook.lock().unwrap() = Some(Box::new(move |_, url, body, status| {
        if url.ends_with("/page") {
            let request = decode(body, LOG_LIMIT).unwrap();
            let cursor = &request.as_array().unwrap()[0];
            if cursor.is_array() {
                recorded.lock().unwrap().push((encode(cursor), status));
            }
        }
    }));
    advance(61_000);
    let (b, paired, backup) = peer;
    let delays = std::cell::RefCell::new(Vec::new());
    let preview = |answers: &String| read_join(&delays, || {
        paired.join_replica_preview(b.clone(), backup.clone(), answers.clone(), other.clone())
    });
    let first = preview(&"{}".into()).unwrap();
    let (approved, answers) = approve_profiles(&first, DEFAULT_PROFILE, preview).unwrap();
    read_join(&delays, || paired.install_replica(
        b.clone(), backup.clone(), approved.approval.clone(), answers.clone(), other.clone(),
    )).unwrap();
    other.hook.lock().unwrap().take();
    check_join_requests(&other.log.lock().unwrap(), &delays.into_inner());
    check_join_pages(&pages.lock().unwrap());
}

fn unnamed_tabs(count: usize) {
    let start = std::time::Instant::now();
    let (a, mac, dir, group, backup) = prepare_creator_with_tabs(count);
    let preview = group.replica_preview(backup.clone(), "{}".into(), mac.clone()).unwrap();
    group.install_replica(a.clone(), backup, preview.approval, "{}".into(), mac.clone()).unwrap();
    if count == 20_000 {
        a.schedule_replica(group.credential_bytes().unwrap(), mac.clone(), true).unwrap();
    }
    let before = NOW.load(SeqCst);
    assert_eq!(drain(&a, &mac, &group), 0);
    if count == 20_000 {
        eprintln!("Publication advanced the simulated clock from {before} to {} ms UTC", NOW.load(SeqCst));
    }
    let (b, other) = second(&dir, "b");
    let peer = admit(&a, &mac, &group, &b, &other, dir.join("before-b").display().to_string());
    let receiving = std::time::Instant::now();
    if count == 20_000 {
        install_large(&peer, &other);
    } else {
        install(&peer, &other).unwrap();
    }
    let elapsed = receiving.elapsed();
    eprintln!("{count} tabs, publication and install {:?}, receipt and install {elapsed:?}", start.elapsed());
    assert!(elapsed.as_secs() < 120);
    let installed = b.store.replica_local().unwrap();
    let ids = tabs(&a);
    assert_eq!(ids.len(), count);
    assert!(ids.iter().all(|id| installed.items[id].title.is_none()));
    assert!(mac.log.lock().unwrap().iter().all(|r| !matches!(r.3, 429 | 507)));
    assert!(other.log.lock().unwrap().iter().all(|r| r.3 != 507 && (count == 20_000 || r.3 != 429)));
    converge(&a, &mac, &group, &peer, &other);
    for i in 1..=3 {
        a.rename_space("w".into(), "home".into(), format!("After {i}")).unwrap();
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        assert_eq!(home_space(&b.snapshot("w".into())).title, format!("After {i}"));
    }
    let at = mac.log.lock().unwrap().len();
    assert_eq!(drain(&a, &mac, &group), 0);
    let log = mac.log.lock().unwrap();
    assert!(log[at..].iter().filter(|r| r.2.ends_with("/page")).count() <= 1);
    assert!(!log[at..].iter().any(|r| r.2.ends_with("/commit")));
    drop(log);
    same_workspace(&a, &b);
}

#[test]
#[ignore]
fn unnamed_tabs_install() { unnamed_tabs(260); }

#[test]
#[ignore]
fn twenty_thousand_unnamed_tabs() { unnamed_tabs(20_000); }

#[test]
#[ignore]
fn arc_small_folder_move_reaches_peer() {
    let (a, mac, _, group, peer, other) = pair();
    for moved in [false, true] {
        let sidebar = crate::sync_check::tests::folder_sidebar(20, moved);
        import_data(&a, serde_json::from_str(&sidebar).unwrap());
        converge(&a, &mac, &group, &peer, &other);
        let db = peer.0.store.replica_local().unwrap();
        assert_eq!(db.children("folder-docs").len(), 20);
        assert_eq!(db.space_of("spec-19").unwrap().id, if moved { "space-home" } else { "space-work" });
    }
}

#[test]
#[ignore]
fn arc_import_on_both_macs() {
    let (a, mac, _, group, peer, other) = pair();
    let arc = include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");
    let b = &peer.0;
    let import = |w: &WorkspaceStore, data: String| w.import_arc_sidebar("w".into(), data, None, None, None, None, None).unwrap();
    assert!(import(&a, arc.into()).workspace_refusal.is_none());
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    let home = view.spaces.iter().find(|space| space.id == "space-home").unwrap();
    let local = home.profile.directory();
    assert_ne!(local, "Profile 1");
    assert!(import(b, arc.into()).workspace_refusal.is_some());
    assert_eq!(b.store.replica_local().unwrap(), view);
    let update = arc.replace("Profile 1", local).replace("tab-mail", "accepted");
    assert!(import(b, update).workspace_refusal.is_none());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert!(a.store.replica_local().unwrap().items.contains_key("accepted"));
}

#[test]
#[ignore]
fn arc_before_receiving() {
    let (a, mac, _, group, peer, other) = pair();
    let arc = include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");
    for w in [&a, &peer.0] {
        import_data(w, serde_json::from_str(arc).unwrap());
        assert!(w.store.replica_local().unwrap().items.contains_key("tab-mail"));
    }
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
}

fn removed_import(copy: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let (b, old, _) = peer;
    let arc = include_str!("../../../ararat-core/tests/fixtures/arc-sidebar-synthetic.json");
    import_data(&b, serde_json::from_str(arc).unwrap());
    drain(&b, &other, &old);
    drain(&a, &mac, &group);
    let waiting = archived(&b, "https://waiting.test/");
    drain(&b, &other, &old);
    drain(&a, &mac, &group);
    let mut preview = b.replica_clear_archive_preview("w".into()).unwrap();
    preview.retain(|row| row.id == waiting);
    assert_eq!(preview.len(), 1);
    b.confirm_replica_clear_archive("w".into(), preview).unwrap();
    let keys = old.credential_bytes().unwrap();
    let (b, other) = if copy {
        let path = dir.join("copy.sqlite");
        b.initial_sync_backup(path.display().to_string()).unwrap();
        let other = Arc::new(Mac::default());
        (open(&path, other.clone()), other)
    } else { (b, other) };
    let check = || {
        let before = b.store.replica_local().unwrap();
        assert!(before.is_archived(&waiting));
        assert!(b.store.waiting_clear().contains(&waiting));
        assert!(b.snapshot("w".into()).archive.iter().all(|r| r.id != waiting));
        let result = b.import_arc_sidebar("w".into(), arc.replace("Profile 1","Profile 8"), None, None, None, None, None).unwrap();
        assert!(result.workspace_refusal.unwrap().contains("change the profile of Home"));
        assert_eq!(before, b.store.replica_local().unwrap());
    };
    check();
    remove_and_switch(&a, &mac, &group, &[old.device.keys.candidate().unwrap().id]);
    let SyncReplicaProgress::Rotated { .. } = a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, true).unwrap().progress else { panic!() };
    if copy {
        assert!(b.review_replica_replacement(keys, other.clone()).is_err());
    } else {
        assert!(b.run_replica_sync(keys, other.clone(), true, true).is_err());
    }
    assert!(b.replica_retired().unwrap());
    check();
    assert!(b.import_arc_sidebar("w".into(), arc.replace("tab-mail","allowed"), None, None, None, None, None).unwrap().workspace_refusal.is_none());
    assert!(b.store.replica_local().unwrap().items.contains_key("allowed"));
}

#[test]
#[ignore]
fn arc_removed_original() { removed_import(false); }

#[test]
#[ignore]
fn arc_removed_copy() { removed_import(true); }

fn edit_during_removal(restore: bool, before: bool) {
    let (a, mac, _, group, peer, other) = pair();
    a.create_space("w".into(), "Trip".into(), "trip".into()).unwrap();
    a.show_space("w".into(), "home".into()).unwrap();
    let tab = gone_tab(&a, "trip");
    let folder = || a.create_folder("w".into(), "outer".into(), "Outer".into(), "trip:pinned".into(), 0, vec![]).unwrap();
    if restore {
        folder();
        a.move_item("w".into(), tab.clone(), "outer".into(), 0, false).unwrap();
        a.archive_item("w".into(), tab.clone()).unwrap();
    }
    converge(&a, &mac, &group, &peer, &other);
    if restore {
        a.rename_tab("w".into(), tab.clone(), "Mine".into()).unwrap();
        peer.0.delete_folder("w".into(), "outer".into()).unwrap();
    } else {
        folder();
        peer.0.live_delete_space("w".into(), "trip".into()).unwrap();
    }
    advance(61_000);
    drain(&peer.0, &other, &peer.1);
    let installed = a.sync_installs.load(SeqCst);
    let edit = |w: &WorkspaceStore, id: String| {
        if restore {
            w.restore_item("w".into(), id, None).unwrap();
        } else {
            w.move_item("w".into(), id, "outer".into(), 0, false).unwrap();
        }
    };
    if before { edit(&a, tab.clone()); }
    drain(&a, &mac, &group);
    assert!(a.sync_installs.load(SeqCst) > installed);
    if !before {
        if restore { edit(&a, tab.clone()); }
        else { assert!(a.move_item("w".into(), tab.clone(), "outer".into(), 0, false).is_err()); }
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        let db = w.store.replica_local().unwrap();
        if restore && before {
            assert!(db.items.contains_key(&tab) && db.is_archived(&tab));
            assert!(w.snapshot("w".into()).archive.iter().any(|row| row.id == tab));
        } else if restore {
            assert_eq!(db.items[&tab].membership.parent.as_deref(), Some("trip:today"));
            assert!(!db.is_archived(&tab));
        } else if before {
            assert_eq!(db.items[&tab].membership.parent.as_deref(), Some("outer"));
            assert!(db.is_archived(&tab));
        } else {
            assert_eq!(db.items[&tab].membership.parent.as_deref(), Some("home:today"));
            assert!(!db.is_archived(&tab));
        }
    }
}

#[test]
#[ignore]
fn move_into_local_folder_during_space_deletion() { edit_during_removal(false, false); }

#[test]
#[ignore]
fn restore_while_receiving_folder_deletion() { edit_during_removal(true, false); }

#[test]
#[ignore]
fn restore_before_receiving_folder_deletion() { edit_during_removal(true, true); }

#[test]
#[ignore]
fn move_before_receiving_space_deletion() { edit_during_removal(false, true); }

#[test]
#[ignore]
fn restore_before_setup_requires_installed_replica() {
    let (_, mac, dir, group) = creator();
    let keys = group.credential_bytes().unwrap();
    let pins = mac.pins.lock().unwrap().clone();
    let local = open(&dir.join("empty.sqlite"), mac.clone());
    assert!(!local.replica_active());
    assert!(local.replica_writer_identity(keys.clone()).is_err());
    assert!(local.review_replica_replacement(keys.clone(), mac.clone()).is_err());
    let current = restore_replica_group(keys.clone(), mac.clone()).unwrap();
    let own = current.replica_devices().unwrap().into_iter().find(|d| d.own).unwrap();
    assert_eq!(own.id, sync_credential_device(keys).unwrap());
    assert!(!local.replica_active());
    assert_eq!(*mac.pins.lock().unwrap(), pins);
}

#[test]
#[ignore]
fn clear_unsent_pane_after_peer_deletes_its_space() {
    random_pace(1094326);
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let send_a = || { advance(61_000); assert_eq!(drain(&a, &mac, &group), 0); };
    let send_b = || { advance(61_000); assert_eq!(drain(b, &other, &peer.1), 0); };
    let sync = || { send_a(); send_b(); send_a(); send_b(); };
    let keep = gone_tab(&a, "outside");
    a.create_space_in_profile(w(), "west".into(), "west".into(), "Default".into()).unwrap();
    a.show_space(w(), "west".into()).unwrap();
    let left = gone_tab(&a, "left");
    let pair = a.add_split_pane(w(), left.clone(), crate::SplitSide::Right).unwrap();
    let loose = gone_tab(&a, "loose");
    let initial = a.store.replica_local().unwrap();
    let outside: Vec<_> = tabs(&a).into_iter().filter(|id| id != &left && id != &pair.pane).collect();
    sync();
    let third = a.add_split_pane(w(), left.clone(), crate::SplitSide::Right).unwrap().pane;
    send_a();
    b.show_space(w(), "west".into()).unwrap();
    b.live_archive_today(w(), "west".into(), None).unwrap();
    b.live_delete_space(w(), "west".into()).unwrap();
    let pane = a.add_split_pane(w(), pair.pane.clone(), crate::SplitSide::Right).unwrap().pane;
    send_b();
    a.archive_item(w(), pair.split.clone()).unwrap();
    let first = a.replica_clear_archive_preview(w()).unwrap();
    let targets = [&pair.split, &left, &pair.pane, &third, &pane];
    assert!(targets.iter().all(|id| first.iter().any(|i| i.id == **id)));
    assert_eq!(first.len(), targets.len());
    a.confirm_replica_clear_archive(w(), first).unwrap();
    a.live_delete_space(w(), "west".into()).unwrap();
    sync();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        let listed = store.replica_clear_archive_preview(w()).unwrap();
        for id in targets {
            assert!(view.is_archived(id));
            assert!(listed.iter().any(|row| &row.id == id));
        }
        assert!(view.items.contains_key(&keep) && !view.is_archived(&keep));
        assert!(view.items.contains_key(&loose) && view.is_archived(&loose));
        for id in &outside {
            assert_eq!(Losses::page(&view, id), Losses::page(&initial, id));
        }
    }
    let second = clear_archive_ids(&a);
    sync();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        for id in targets {
            assert!(!view.items.contains_key(id), "second Clear left {id}");
        }
        for id in outside.iter().filter(|id| !second.contains(id)) {
            assert_eq!(Losses::page(&view, id), Losses::page(&initial, id));
        }
        assert!(view.items.contains_key(&keep) && !view.is_archived(&keep));
    }
}

#[test]
#[ignore]
fn clear_pane_after_peer_clears_its_split() {
    random_pace(1094412);
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_owned();
    let send_a = || { advance(61_000); assert_eq!(drain(&a, &mac, &group), 0); };
    let send_b = || { advance(61_000); assert_eq!(drain(b, &other, &peer.1), 0); };
    let sync = || { send_a(); send_b(); send_a(); send_b(); };
    let left = gone_tab(&a, "left");
    let pair = a.add_split_pane(w(), left.clone(), crate::SplitSide::Right).unwrap();
    let keep = gone_tab(&a, "outside");
    sync();
    let pane = b.add_split_pane(w(), left.clone(), crate::SplitSide::Right).unwrap().pane;
    a.archive_item(w(), pair.split.clone()).unwrap();
    send_a();
    let first = a.replica_clear_archive_preview(w()).unwrap();
    assert_eq!(first.len(), 3);
    assert!(!first.iter().any(|i| i.id == pane));
    a.confirm_replica_clear_archive(w(), first).unwrap();
    send_b();
    sync();
    let initial = a.store.replica_local().unwrap();
    let protected = tabs(&a);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&pair.split));
        assert_eq!(view.items[&pane].membership.parent.as_ref(), Some(&view.space_of(&pane).unwrap().today));
        assert_eq!(view.items[&pane].membership.previous_parent.as_ref(), Some(&pair.split));
        assert!(!view.is_archived(&pane));
    }
    b.archive_item(w(), pane.clone()).unwrap();
    let clear = || {
        let entries = b.replica_clear_archive_preview(w()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, pane);
        b.confirm_replica_clear_archive(w(), entries).unwrap();
        send_b();
        sync();
    };
    clear();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&pane));
        assert!(!view.is_archived(&keep));
        for id in protected.iter().filter(|id| **id != pane) {
            assert_eq!(Losses::page(&initial, id), Losses::page(&view, id));
        }
    }
}

fn clear_after_folder_delete(case: &str) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let settle = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    let id = gone_tab(&a, "x");
    a.create_folder("w".into(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    a.move_item("w".into(), id.clone(), "docs".into(), 0, false).unwrap();
    settle();
    a.archive_item("w".into(), id.clone()).unwrap();
    settle();
    let start = retention_row(b, &id).1.unwrap();
    a.delete_folder("w".into(), "docs".into()).unwrap();
    assert!(clear_archive_ids(&a).contains(&id));
    let lose = || {
        advance(61_000);
        mac.lose_reply.lock().unwrap().replace("/commit".into());
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        assert!(mac.lose_reply.lock().unwrap().is_none());
        assert_eq!(a.replica_pending().unwrap().sealed, 1);
    };
    if case == "restore_after" {
        lose();
        assert_eq!(drain(b, &other, &peer.1), 0);
    }
    let edit = case.split('_').next().unwrap();
    match edit {
        "extend" => b.store.with_replica(|r| {
            let mut op = r.state().winners()[&Key::v1("item", &id)].operation.clone();
            let mut item: ararat_core::sync::records::ItemBody = serde_json::from_slice(op.body.as_ref().unwrap())?;
            item.retention = Some(start + 1000);
            op.body = Some(serde_json::to_vec(&item)?);
            op.verb = Verb::Put;
            r.queue(vec![op], vec![])
        }).unwrap(),
        "rename" => { b.rename_tab("w".into(), id.clone(), "Other".into()).unwrap(); }
        "restore" => { b.restore_item("w".into(), id.clone(), None).unwrap(); }
        "move" => {
            b.restore_item("w".into(), id.clone(), None).unwrap();
            b.move_item("w".into(), id.clone(), "home:today".into(), 0, false).unwrap();
        }
        "local" => { a.restore_item("w".into(), id.clone(), None).unwrap(); }
        "own" => {}
        _ => unreachable!(),
    }
    if !matches!(edit, "own" | "local") {
        advance(61_000);
        assert_eq!(drain(b, &other, &peer.1), 0);
        if matches!(edit, "restore" | "move") { assert_live(b, &id); }
    }
    if case.ends_with("_lost") || case == "restore_rotation" { lose(); }
    if case == "restore_rotation" {
        assert_eq!(drain(b, &other, &peer.1), 0);
        switch_epoch(b, &other, &peer.1);
        let mut ka = group.credential_bytes().unwrap();
        let mut kb = peer.1.credential_bytes().unwrap();
        settle_copy(b, &other, &mut kb);
        settle_copy(&a, &mac, &mut ka);
        settle_copy(b, &other, &mut kb);
        assert!(restore_replica_group(ka, mac.clone()).unwrap().epoch_number() > group.epoch_number());
        same_workspace(&a, b);
    } else {
        settle();
    }
    for w in [&a, b] {
        let view = w.store.replica_local().unwrap();
        assert!(w.store.waiting_clear().is_empty());
        assert!(w.store.with_replica(|r| Ok(r.notices().is_empty())).unwrap());
        assert_eq!(view.items.contains_key(&id), edit != "own");
        match edit {
            "extend" => assert_eq!(retention_row(w, &id).1, Some(start + 1000)),
            "rename" => assert_eq!(title(w, &id).as_deref(), Some("Other")),
            "local" => assert_live(w, &id),
            "restore" | "move" if view.is_archived(&id) => assert!(w.snapshot("w".into()).archive.iter().any(|row| row.id == id)),
            _ => {}
        }
    }
}

#[test]
#[ignore]
fn clear_folder_own() { clear_after_folder_delete("own"); }

#[test]
#[ignore]
fn clear_folder_extend() { clear_after_folder_delete("extend"); }

#[test]
#[ignore]
fn clear_folder_rename() { clear_after_folder_delete("rename"); }

#[test]
#[ignore]
fn clear_folder_restore() { clear_after_folder_delete("restore"); }

#[test]
#[ignore]
fn clear_folder_move() { clear_after_folder_delete("move"); }

#[test]
#[ignore]
fn clear_folder_local() { clear_after_folder_delete("local"); }

#[test]
#[ignore]
fn clear_folder_own_lost() { clear_after_folder_delete("own_lost"); }

#[test]
#[ignore]
fn clear_folder_extend_lost() { clear_after_folder_delete("extend_lost"); }

#[test]
#[ignore]
fn clear_folder_rename_lost() { clear_after_folder_delete("rename_lost"); }

#[test]
#[ignore]
fn clear_folder_restore_lost() { clear_after_folder_delete("restore_lost"); }

#[test]
#[ignore]
fn clear_folder_restore_after() { clear_after_folder_delete("restore_after"); }

#[test]
#[ignore]
fn clear_folder_restore_rotation() { clear_after_folder_delete("restore_rotation"); }

#[test]
#[ignore]
fn clear_after_separating_a_sibling_of_an_archived_pane() {
    let (a, mac, _dir, group, peer, other) = pair();
    let live = gone_tab(&a, "one");
    let view = || a.store.replica_local().unwrap();
    a.add_split_pane("w".into(), live.clone(), crate::SplitSide::Right).unwrap();
    let before = view();
    let split = before.items[&live].membership.parent.clone().unwrap();
    a.add_split_pane("w".into(), live.clone(), crate::SplitSide::Right).unwrap();
    let page = view().items.keys().find(|id| !before.items.contains_key(*id)).unwrap().clone();
    a.archive_item("w".into(), page.clone()).unwrap();
    let sync = || {
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
    };
    sync();
    assert_eq!(view().items[&page].membership.parent.as_ref(), Some(&split));
    a.separate_pane("w".into(), live).unwrap();
    assert!(!view().items.contains_key(&split));
    assert!(clear_archive_ids(&a).contains(&page));
    sync();
    for w in [&a, &peer.0] {
        assert!(!w.store.replica_local().unwrap().items.contains_key(&page));
    }
}

fn clear_split_change(case: &str) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    a.show_space(w(), "home".into()).unwrap();
    let x = gone_tab(&a, "x");
    let y = gone_tab(&a, "y");
    gone_tab(&a, "outside");
    if case.starts_with("folder") {
        a.create_folder(w(), "holder".into(), "Holder".into(), "home:pinned".into(), 0, vec![x.clone(), y.clone()]).unwrap();
    }
    let split = a.make_split(w(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap().split;
    a.archive_item(w(), split.clone()).unwrap();
    sync();
    if case.starts_with("folder") {
        assert_eq!(a.store.replica_local().unwrap().items[&split].membership.parent.as_deref(), Some("holder"));
    }
    if case == "folder_delete" { a.delete_folder(w(), "holder".into()).unwrap(); }
    let ids = [&split, &x, &y];
    let cleared = clear_archive_ids(&a);
    assert!(ids.iter().all(|id| cleared.contains(id)));
    match case {
        "space" => { b.rename_space(w(), "home".into(), "New".into()).unwrap(); }
        "folder_delete" => {}
        _ => {
            let editor = if case == "local" { &a } else { b };
            editor.restore_item(w(), split.clone(), None).unwrap();
            editor.show_space(w(), "home".into()).unwrap();
            editor.archive_item(w(), split.clone()).unwrap();
        }
    }
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let rotate = case == "rotate";
    let mut ka = group.credential_bytes().unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    if rotate { switch_epoch(b, &other, &peer.1); }
    let mut settle = || {
        if rotate {
            settle_copy(b, &other, &mut kb);
            settle_copy(&a, &mac, &mut ka);
            settle_copy(b, &other, &mut kb);
        } else { sync(); }
    };
    settle();
    if !matches!(case, "space" | "folder_delete") {
        for store in [&a, b] {
            let listed = store.replica_clear_archive_preview(w()).unwrap();
            assert!(store.snapshot(w()).archive.iter().any(|row| row.id == split));
            for id in ids { assert!(listed.iter().any(|row| &row.id == id)); }
        }
        clear_archive_ids(&a);
        settle();
    }
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        for id in ids { assert!(!view.items.contains_key(id)); }
    }
}

#[test]
#[ignore]
fn clear_split_reclose() { clear_split_change("peer"); }

#[test]
#[ignore]
fn clear_split_folder_reclose() { clear_split_change("folder"); }

#[test]
#[ignore]
fn clear_split_parent_before_rotation() { clear_split_change("rotate"); }

#[test]
#[ignore]
fn clear_split_local_reclose() { clear_split_change("local"); }

#[test]
#[ignore]
fn clear_split_space_rename() { clear_split_change("space"); }

#[test]
#[ignore]
fn clear_split_folder_delete() { clear_split_change("folder_delete"); }

fn preview_clear(signed: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let tab = gone_tab(&a, "preview");
    a.archive_item("w".into(), tab.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert!(clear_archive_ids(&a).contains(&tab));
    if signed {
        *mac.before.lock().unwrap() = Some(Box::new(|_, url| url.ends_with("/commit")));
        advance(61_000);
        assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
        mac.before.lock().unwrap().take();
        assert_eq!(a.replica_pending().unwrap().sealed, 1);
    }
    a.store.with_replica(|r| r.save_preview_clear_fixture()).unwrap();
    let a = restart(a, &dir, &mac);
    assert_eq!(a.store.waiting_clear().contains(&tab), signed);
    if signed {
        peer.0.rename_space("w".into(), "home".into(), "New".into()).unwrap();
        advance(61_000);
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        assert!(w.snapshot("w".into()).archive.iter().any(|row| row.id == tab));
    }
}

#[test]
#[ignore]
fn clear_preview_unsigned() { preview_clear(false); }

#[test]
#[ignore]
fn clear_preview_rejected() { preview_clear(true); }

fn clear_during_page(rotate: bool, split: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    a.show_space(w(), "home".into()).unwrap();
    let x = gone_tab(&a, "x");
    let mut ids = vec![x.clone()];
    let root = if split {
        let y = gone_tab(&a, "y");
        let root = a.make_split(w(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap().split;
        ids.extend([root.clone(), y]);
        root
    } else { x.clone() };
    gone_tab(&a, "outside");
    a.archive_item(w(), root.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if split {
        b.restore_item(w(), root.clone(), None).unwrap();
        b.show_space(w(), "home".into()).unwrap();
        b.archive_item(w(), root.clone()).unwrap();
    } else {
        b.rename_tab(w(), x.clone(), "Other".into()).unwrap();
    }
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    if rotate { switch_epoch(b, &other, &peer.1); }
    let mut ka = group.credential_bytes().unwrap();
    let mut kb = peer.1.credential_bytes().unwrap();
    settle_copy(b, &other, &mut kb);
    let page = format!("/epochs/{}/page", group.epoch_number() + u64::from(rotate));
    let editor = a.clone();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let expected = ids.clone();
    assert!(a.store.waiting_clear().is_empty());
    *mac.before.lock().unwrap() = Some(Box::new(move |_, url| {
        if url.ends_with(&page) && observed.load(SeqCst) == 0 {
            let confirmed = clear_archive_ids(&editor);
            assert!(expected.iter().all(|id| confirmed.contains(id)));
            observed.fetch_add(1, SeqCst);
        }
        false
    }));
    advance(61_000);
    let step = a.run_replica_sync(ka.clone(), mac.clone(), true, true).unwrap();
    mac.before.lock().unwrap().take();
    assert_eq!(calls.load(SeqCst), 1);
    if let SyncReplicaProgress::Rotated { credentials } = step.progress {
        assert!(rotate);
        ka = credentials;
    } else {
        assert!(!rotate);
    }
    let mut sync = || {
        settle_copy(&a, &mac, &mut ka);
        settle_copy(b, &other, &mut kb);
    };
    sync();
    for store in [&a, b] {
        let listed = store.replica_clear_archive_preview(w()).unwrap();
        for id in &ids { assert!(listed.iter().any(|row| &row.id == id), "missing {id}"); }
        if !split { assert_eq!(title(store, &x).as_deref(), Some("Other")); }
    }
    clear_archive_ids(&a);
    sync();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        for id in &ids { assert!(!view.items.contains_key(id)); }
    }
}

#[test]
#[ignore]
fn clear_during_rotation_rename() { clear_during_page(true, false); }

#[test]
#[ignore]
fn clear_during_rotation_reclose() { clear_during_page(true, true); }

#[test]
#[ignore]
fn clear_during_receive_rename() { clear_during_page(false, false); }

fn clear_pending_parent(split: bool, leaving: bool) {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    a.show_space(w(), "home".into()).unwrap();
    let x = gone_tab(&a, "moving");
    let y = gone_tab(&a, "inside");
    let outside = gone_tab(&a, "outside");
    let mut ids = vec![x.clone(), y.clone()];
    let parent = if split {
        let z = gone_tab(&a, "second");
        let root = a.make_split(w(), y.clone(), z.clone(), crate::SplitSide::Right).unwrap().split;
        ids.extend([root.clone(), z]);
        root
    } else {
        a.create_folder(w(), "holder".into(), "Holder".into(), "home:pinned".into(), 0, vec![y.clone()]).unwrap();
        if leaving { a.move_item(w(), x.clone(), "holder".into(), 0, false).unwrap(); }
        "holder".to_string()
    };
    sync();
    let inside = || a.store.replica_local().unwrap().items[&x].membership.parent.as_ref() == Some(&parent);
    assert_eq!(inside(), leaving);
    if split {
        let change = a.make_split(w(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap();
        assert_eq!(change.split, parent);
        a.archive_item(w(), parent.clone()).unwrap();
    } else {
        let target = if leaving { "home:today" } else { "holder" };
        a.move_item(w(), x.clone(), target.into(), 0, false).unwrap();
        for id in &ids { a.archive_item(w(), id.clone()).unwrap(); }
    }
    assert_eq!(inside(), !leaving);
    let confirmed = clear_archive_ids(&a);
    assert!(ids.iter().all(|id| confirmed.contains(id)));
    if split {
        b.show_space(w(), "home".into()).unwrap();
        b.archive_item(w(), parent.clone()).unwrap();
        b.restore_item(w(), parent.clone(), None).unwrap();
        b.archive_item(w(), parent.clone()).unwrap();
    } else {
        b.rename_folder(w(), parent.clone(), "Other".into()).unwrap();
    }
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    sync();
    for store in [&a, b] {
        let listed = store.replica_clear_archive_preview(w()).unwrap();
        for id in &ids { assert!(listed.iter().any(|row| &row.id == id), "missing {id}"); }
    }
    clear_archive_ids(&a);
    sync();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        for id in &ids { assert!(!view.items.contains_key(id)); }
        assert!(view.items.contains_key(&outside));
        if !split { assert!(view.items.contains_key(&parent)); }
    }
}

#[test]
#[ignore]
fn clear_pending_into_split() { clear_pending_parent(true, false); }

#[test]
#[ignore]
fn clear_pending_into_folder() { clear_pending_parent(false, false); }

#[test]
#[ignore]
fn clear_pending_out_of_folder() { clear_pending_parent(false, true); }

#[test]
#[ignore]
fn clear_pending_parent_after_lost_move_reply() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    a.show_space(w(), "home".into()).unwrap();
    let x = gone_tab(&a, "moving");
    let y = gone_tab(&a, "left");
    let z = gone_tab(&a, "right");
    gone_tab(&a, "outside");
    for id in [&x, &y, &z] {
        a.move_item(w(), id.clone(), "home:pinned".into(), 0, false).unwrap();
    }
    let split = a.make_split(w(), y.clone(), z.clone(), crate::SplitSide::Right).unwrap().split;
    let folder = "holder".to_string();
    a.create_folder(w(), folder.clone(), "Holder".into(), "home:pinned".into(), 0, vec![]).unwrap();
    sync();

    let proof = |device: &Mac| {
        let commits = device.commit_bodies.lock().unwrap().take().unwrap();
        assert_eq!(commits.len(), 1);
        encode(&decode(&commits[0], LOG_LIMIT).unwrap().as_array().unwrap()[0])
    };
    a.move_item(w(), split.clone(), folder.clone(), 0, false).unwrap();
    mac.commit_bodies.lock().unwrap().replace(vec![]);
    mac.lose_reply.lock().unwrap().replace("/commit".into());
    advance(61_000);
    assert!(a.run_replica_sync(group.credential_bytes().unwrap(), mac.clone(), true, false).is_err());
    assert!(mac.lose_reply.lock().unwrap().is_none());
    assert_eq!(a.replica_pending().unwrap().sealed, 1);
    let moved = proof(&mac);

    let change = a.make_split(w(), x.clone(), y.clone(), crate::SplitSide::Right).unwrap();
    assert_eq!(change.split, split);
    a.archive_item(w(), x.clone()).unwrap();
    assert_eq!(clear_archive_ids(&a), [x.clone()]);
    b.rename_folder(w(), folder.clone(), "Other".into()).unwrap();
    other.commit_bodies.lock().unwrap().replace(vec![]);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    let renamed = proof(&other);

    let combined = Arc::new(AtomicUsize::new(0));
    let seen = combined.clone();
    *mac.reply.lock().unwrap() = Some(Box::new(move |q| {
        let (status, body, _) = send(&q.method, &q.url, q.headers.clone().into_iter().collect(), &q.body);
        if status != 200 { return (status, Value::Null); }
        let value = decode(&body, 4 * LOG_LIMIT).unwrap();
        if q.url.ends_with("/page") {
            let proofs = value.as_array().unwrap()[1].as_array().unwrap();
            let raw = |i: usize| proofs[i].as_array().unwrap()[1].as_bytes().unwrap();
            if proofs.len() == 2 && raw(0) == &moved && raw(1) == &renamed {
                seen.fetch_add(1, SeqCst);
            }
        }
        (status, value)
    }));
    sync();
    mac.reply.lock().unwrap().take();
    assert_eq!(combined.load(SeqCst), 1);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert_eq!(view.items[&split].membership.parent.as_ref(), Some(&folder));
        assert!(view.items.contains_key(&x), "lost {x}");
        assert_eq!(view.items[&x].membership.parent.as_ref(), Some(&split));
        assert!(store.replica_clear_archive_preview(w()).unwrap().iter().any(|row| row.id == x));
    }
    assert_eq!(clear_archive_ids(&a), [x.clone()]);
    sync();
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&x));
        for id in [&folder, &split, &y, &z] { assert!(view.items.contains_key(id)); }
    }
}

#[test]
#[ignore]
fn clear_tab_of_a_folder_a_peer_deleted() {
    let (a, mac, _dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    a.show_space(w(), "home".into()).unwrap();
    a.create_folder(w(), "docs".into(), "Docs".into(), "home:pinned".into(), 0, vec![]).unwrap();
    let keep = gone_tab(&a, "keep");
    a.move_item(w(), keep.clone(), "home:pinned".into(), 0, false).unwrap();
    a.create_space_in_profile(w(), "west".into(), "west".into(), "Default".into()).unwrap();
    a.show_space(w(), "west".into()).unwrap();
    let there = gone_tab(&a, "there");
    a.show_space(w(), "home".into()).unwrap();
    let send_a = || { advance(61_000); assert_eq!(drain(&a, &mac, &group), 0); };
    let send_b = || { advance(61_000); assert_eq!(drain(b, &other, &peer.1), 0); };
    send_a();
    send_b();

    a.show_space(w(), "home".into()).unwrap();
    let tab = gone_tab(&a, "filed");
    a.move_item(w(), tab.clone(), "docs".into(), 0, false).unwrap();
    b.delete_folder(w(), "docs".into()).unwrap();
    send_a();
    send_b();
    send_a();
    let view = a.store.replica_local().unwrap();
    assert!(!view.items.contains_key("docs") && !view.is_archived(&tab));
    assert_eq!(view.items[&tab].membership.parent.as_ref().map(|p| p.to_string()).as_deref(), Some("home:today"));

    a.live_archive_today(w(), "home".into(), None).unwrap();
    send_b();
    let first = a.replica_clear_archive_preview(w()).unwrap();
    assert!(first.iter().any(|i| i.id == tab));
    let before = a.store.replica_local().unwrap();
    let outside: Vec<_> = tabs(&a).into_iter().filter(|id| !first.iter().any(|i| i.id == *id)).collect();
    assert!(outside.contains(&keep) && outside.contains(&there));
    a.confirm_replica_clear_archive(w(), first).unwrap();
    for _ in 0..2 {
        send_a();
        send_b();
    }
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&tab), "the tab survived the first Clear");
        assert!(!store.replica_clear_archive_preview(w()).unwrap().iter().any(|i| i.id == tab));
        for id in &outside { assert_eq!(Losses::page(&view, id), Losses::page(&before, id)); }
        assert!(!view.is_archived(&keep) && !view.is_archived(&there));
    }
}

#[test]
#[ignore]
fn clear_after_parent_changes_profile() {
    let (a, mac, _dir, group, peer, other) = pair();
    let w = || "w".to_string();
    let sync = || { advance(61_000); converge(&a, &mac, &group, &peer, &other); };
    a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    a.create_space_in_profile(w(), "Work".into(), "work".into(), "Profile 2".into()).unwrap();
    a.show_space(w(), "work".into()).unwrap();
    let filed = gone_tab(&a, "filed");
    let folder = "docs".to_string();
    a.create_folder(w(), folder.clone(), "Docs".into(), "work:pinned".into(), 0, vec![filed.clone()]).unwrap();
    let pane = gone_tab(&a, "pane");
    let side = gone_tab(&a, "side");
    let split = a.make_split(w(), pane.clone(), side.clone(), crate::SplitSide::Right).unwrap().split;
    a.add_split_pane(w(), side, crate::SplitSide::Right).unwrap();
    gone_tab(&a, "outside");
    a.archive_item(w(), filed.clone()).unwrap();
    a.archive_item(w(), pane.clone()).unwrap();
    sync();

    let before = a.store.replica_local().unwrap();
    let targets = [&filed, &pane];
    let outside: Vec<_> = tabs(&a).into_iter().filter(|id| !targets.contains(&id)).collect();
    let first = clear_archive_ids(&a);
    eprintln!("folder {folder} tab {filed}, split {split} pane {pane}, first {first:?}");
    for (parent, child, root) in [(&folder, &filed, "home:pinned"), (&split, &pane, "home:today")] {
        assert!(first.contains(child));
        assert_eq!(before.items[child].membership.parent.as_ref(), Some(parent));
        assert!(matches!(a.move_item(w(), parent.clone(), root.into(), 0, false),
            Err(CoreError::Edit { message }) if message == "cannot move across profiles"));

        let mut live = a.workspace.lock().unwrap();
        let profile = live.logical_profile_id("Default").unwrap();
        let ops: Vec<_> = live.items.values().filter(|i| &i.id == parent || i.membership.parent.as_ref() == Some(parent))
            .map(|i| {
                let mut moved = i.clone();
                moved.profile_id = Some(profile);
                if &i.id == parent { moved.membership.parent = Some(root.into()); }
                Op::Put(Record::Item(moved))
            }).collect();
        for op in &ops { live.apply(op); }
        a.store.write_confirmed(ops).unwrap();
        let mut expected = before.items[child].clone();
        assert_ne!(expected.profile_id.replace(profile), Some(profile));
        assert_eq!(live.items[child], expected);
    }
    sync();
    for store in [&a, &peer.0] {
        store.show_space(w(), "home".into()).unwrap();
        let rows = store.snapshot(w()).archive;
        let listed = store.replica_clear_archive_preview(w()).unwrap();
        let view = store.store.replica_local().unwrap();
        for id in targets {
            assert_eq!(view.items[id].profile_id, view.logical_profile_id("Default"));
            assert!(rows.iter().any(|row| &row.id == id));
            assert!(listed.iter().any(|row| &row.id == id));
        }
    }
    let second = clear_archive_ids(&a);
    assert!(targets.iter().all(|id| second.contains(id)));
    sync();
    for store in [&a, &peer.0] {
        let view = store.store.replica_local().unwrap();
        for id in targets { assert!(!view.items.contains_key(id)); }
        for id in &outside {
            assert_eq!(Losses::page(&view, id), Losses::page(&before, id));
            assert!(!view.is_archived(id));
        }
    }
}

#[test]
#[ignore]
fn clear_after_peer_moves_the_deleted_folder() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    for space in ["west", "east"] {
        a.create_space_in_profile(w(), space.into(), space.into(), "Default".into()).unwrap();
    }
    a.show_space(w(), "east".into()).unwrap();
    let tab = gone_tab(&a, "inside");
    let folder = "east-folder".to_string();
    a.create_folder(w(), folder.clone(), "Folder".into(), "east:pinned".into(), 0, vec![tab.clone()]).unwrap();
    let outside = gone_tab(&a, "outside");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);

    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    b.move_item(w(), folder.clone(), "west:pinned".into(), 0, false).unwrap();
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert_eq!(b.item_space(tab.clone()).as_deref(), Some("west"));
    assert_eq!(a.item_space(tab.clone()).as_deref(), Some("east"));
    a.delete_folder(w(), folder.clone()).unwrap();
    recorded(&mut losses, "A", &a, true, |_| {});
    let check = &losses.checks[&("A", tab.clone())];
    assert_eq!(check.path, [tab.clone()]);
    assert_eq!(check.shared_parents, [folder]);
    advance(61_000);
    assert_eq!(losses.drain("A", &a, &mac, &group), 0);
    assert_eq!(losses.kept.get(&Kept::SharedParentOnly), Some(&1));
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "west".into()).unwrap();
    for store in [&a, b] {
        assert!(store.snapshot(w()).archive.iter().any(|row| row.id == tab));
        assert!(store.replica_clear_archive_preview(w()).unwrap().iter().any(|row| row.id == tab));
        assert_live(store, &outside);
    }
    assert!(clear_archive_ids(&a).contains(&tab));
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, b] {
        assert!(!item_exists(store, &tab));
        assert_live(store, &outside);
    }
}

#[test]
#[ignore]
fn shown_tab_cleared_before_join_and_space_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    let w = || "w".to_string();
    a.create_space_in_profile(w(), "East".into(), "east".into(), "Default".into()).unwrap();
    a.show_space(w(), "east".into()).unwrap();
    gone_tab(&a, "other");
    a.show_space(w(), "home".into()).unwrap();
    let id = gone_tab(&a, "watch");
    converge(&a, &mac, &group, &peer, &other);
    let b = &peer.0;
    b.show_space(w(), "east".into()).unwrap();
    b.move_item(w(), id.clone(), "east:today".into(), 0, false).unwrap();
    b.select_item(w(), id.clone()).unwrap();
    let mut losses = Losses::default();
    losses.databases.insert("B", dir.join("b.sqlite"));
    let before = b.store.replica_local().unwrap();
    assert!(Losses::shown(&before).contains(&(w(), id.clone())));
    a.archive_item(w(), id.clone()).unwrap();
    recorded(&mut losses, "A", &a, true, |_| {});
    assert!(losses.reasons.contains_key(&id));
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let (c, third) = second(&dir, "middle");
    let joined = admit(&a, &mac, &group, &c, &third, dir.join("before-middle").display().to_string());
    install(&joined, &third).unwrap();
    assert_eq!(drain(&c, &third, &joined.1), 0);
    a.live_delete_space(w(), "east".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    advance(61_000);
    assert_eq!(losses.drain("B", b, &other, &peer.1), 0);
    let after = b.store.replica_local().unwrap();
    assert!(!after.items.contains_key(&id));
    let copy = losses.reopened_then_archived("B", b, &before, &after, &Losses::page(&before, &id)).unwrap();
    assert!(b.snapshot(w()).archive.iter().any(|row| row.id == copy));
    eprintln!("B reopened {id} as {copy} in east and archived it");
}

#[test]
#[ignore]
fn clear_restored_split_after_closing_panes() {
    let (a, mac, dir, group, peer, other) = pair();
    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    for keep in [true, false] {
        let x = gone_tab(&a, "left");
        let pair = a.add_split_pane("w".into(), x.clone(), crate::SplitSide::Right).unwrap();
        gone_tab(&a, "outside");
        for id in [&x, &pair.pane, &pair.split] { a.archive_item("w".into(), id.clone()).unwrap(); }
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        assert!(a.snapshot("w".into()).archive.iter().any(|row| row.id == pair.split));
        recorded(&mut losses, "A", &a, true, |_| {});
        assert!(!a.snapshot("w".into()).archive.iter().any(|row| row.id == pair.split));
        recorded(&mut losses, "A", &a, false, |w| { w.restore_item("w".into(), pair.split.clone(), None).unwrap(); });
        if keep {
            recorded(&mut losses, "A", &a, false, |w| { w.rename_tab("w".into(), x.clone(), "Edited".into()).unwrap(); });
        }
        advance(61_000);
        assert_eq!(losses.drain("A", &a, &mac, &group), 0);
        assert_eq!(drain(&peer.0, &other, &peer.1), 0);
        for store in [&a, &peer.0] {
            assert_eq!(item_exists(store, &pair.split), keep);
            assert_eq!(item_exists(store, &x), keep);
            assert!(!item_exists(store, &pair.pane));
        }
        losses.check_clears(&a, &mac, &group, &peer, &other);
        assert!(!item_exists(&a, &pair.split));
    }
}

fn split_check(join: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let w = || "w".to_string();
    let mut losses = Losses::default();
    losses.observe_pair(&dir, &group, &mac, &other);
    let x = gone_tab(&a, "left");
    let pair = a.add_split_pane(w(), x.clone(), crate::SplitSide::Right).unwrap();
    let split = pair.split.clone();
    let p = a.add_split_pane(w(), x.clone(), crate::SplitSide::Right).unwrap().pane;
    gone_tab(&a, "outside");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for id in [&x, &pair.pane, &p, &split] { a.archive_item(w(), id.clone()).unwrap(); }
    recorded(&mut losses, "A", &a, true, |_| {});
    recorded(&mut losses, "A", &a, false, |a| { a.restore_item(w(), split.clone(), None).unwrap(); });
    let mut moved = p.clone();
    recorded(&mut losses, "B", b, false, |b| {
        if join {
            moved = b.add_split_pane(w(), x.clone(), crate::SplitSide::Right).unwrap().pane;
        } else {
            b.separate_pane(w(), p.clone()).unwrap();
        }
    });
    advance(61_000);
    assert_eq!(losses.drain("B", b, &other, &peer.1), 0);
    advance(61_000);
    assert_eq!(losses.drain("A", &a, &mac, &group), 0);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    for store in [&a, b] {
        let view = store.store.replica_local().unwrap();
        assert_eq!(view.items.contains_key(&split), join);
        let expected = if join { &split } else { &view.space_of(&moved).unwrap().today };
        assert_eq!(view.items[&moved].membership.parent.as_ref(), Some(expected));
        assert_eq!(view.is_archived(&moved), !join);
        empty_split::assert_populated(store);
    }
}

#[test]
#[ignore]
fn split_check_allows_a_pane_a_peer_moved_out() { split_check(false); }
#[test]
#[ignore]
fn split_check_catches_a_late_pane_left_behind() { split_check(true); }

fn undone_archive_after_its_new_space_was_deleted(undo: bool, unseen: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.create_space("w".into(), "Stays".into(), "stays".into()).unwrap();
    a.show_space("w".into(), "stays".into()).unwrap();
    let id = gone_tab(&a, "wanted");
    if !unseen { a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    other.lag.store(2_000, SeqCst);
    let away = unseen.then(|| {
        let away = late_join(&a, &mac, &dir, &group, false);
        away.1.ahead.store(3_000, SeqCst);
        away
    });
    if undo {
        b.show_space("w".into(), "stays".into()).unwrap();
        let today = b.live_archive_today("w".into(), "stays".into(), None).unwrap();
        b.undo_clear_today("w".into(), today.batch.unwrap()).unwrap();
    } else {
        b.archive_item("w".into(), id.clone()).unwrap();
        b.restore_item("w".into(), id.clone(), None).unwrap();
    }
    b.show_space("w".into(), "stays".into()).unwrap();
    b.select_item("w".into(), id.clone()).unwrap();
    if unseen { a.create_space("w".into(), "Gone".into(), "gone".into()).unwrap(); }
    a.move_item("w".into(), id.clone(), "gone:today".into(), 0, false).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    a.live_delete_space("w".into(), "gone".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    advance(61_000);
    assert_eq!(drain(b, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    let (late, third) = away.unwrap_or_else(|| late_join(&a, &mac, &dir, &group, false));
    third.ahead.store(3_000, SeqCst);
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    let check = |w: &WorkspaceStore| {
        let view = w.store.replica_local().unwrap();
        assert!(view.archive().iter().any(|i| i.id == id));
        let (at, retention) = retention_row(w, &id);
        assert_eq!(at, Some(view.items[&id].lifecycle_changed_at));
        assert_eq!(retention, None);
        assert!(!w.store.with_replica(|r| r.archive_retention(&view, NOW.load(SeqCst))).unwrap().deadlines.contains_key(&id));
        at
    };
    assert_ne!(b.store.replica_local().unwrap().selected("w"), Some(id.as_str()));
    let at = check(&a);
    let head = relay_head(&mac, &group).0;
    for (w, m, g) in [(&a, &mac, &group), (b, &other, &peer.1), (&late.0, &third, &late.1)] {
        advance(63_000);
        assert_eq!(drain(w, m, g), 0);
        assert_eq!(check(w), at);
    }
    assert_eq!(relay_head(&mac, &group).0, head);
    same_contents(&a, &late.0);
    if unseen {
        let (c, recovery) = second(&dir, "phrase");
        stage_recovery(&c, &recovery, &group, dir.join("before-phrase").display().to_string(), vec![]).unwrap();
        let mut keys = finish_phrase_install(&c, &recovery);
        settle_copy(&c, &recovery, &mut keys);
        assert_eq!(check(&c), at);
        return;
    }
    if undo {
        let spare = gone_tab(&a, "spare");
        a.archive_item("w".into(), spare.clone()).unwrap();
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        a.delete_archive_item("w".into(), spare).unwrap();
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
        reset_absent(&a, &mac, &group, &peer, &other, Some((&late, &third)));
        assert_eq!(check(b), at);
        let preview = b.replica_clear_archive_preview("w".into()).unwrap();
        assert!(preview.iter().any(|row| row.id == id));
        b.confirm_replica_clear_archive("w".into(), preview).unwrap();
    } else {
        late.0.restore_item("w".into(), id.clone(), None).unwrap();
        advance(61_000);
        assert_eq!(drain(&late.0, &third, &late.1), 0);
        converge(&a, &mac, &group, &peer, &other);
        for w in [&a, b, &late.0] {
            let view = w.store.replica_local().unwrap();
            assert!(view.space_of(&id).is_some() && !view.is_archived(&id));
        }
        late.0.move_item("w".into(), id.clone(), "stays:pinned".into(), 0, false).unwrap();
        advance(61_000);
        assert_eq!(drain(&late.0, &third, &late.1), 0);
        converge(&a, &mac, &group, &peer, &other);
        for w in [&a, b, &late.0] {
            let view = w.store.replica_local().unwrap();
            assert!(!view.is_archived(&id));
            assert_eq!(view.items[&id].membership.parent.as_deref(), Some("stays:pinned"));
        }
        a.archive_item("w".into(), id.clone()).unwrap();
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        assert_eq!(drain(&late.0, &third, &late.1), 0);
        a.delete_archive_item("w".into(), id.clone()).unwrap();
    }
    advance(61_000);
    if undo {
        assert_eq!(drain(b, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
        assert_eq!(drain(b, &other, &peer.1), 0);
        same_contents(&a, b);
    } else {
        converge(&a, &mac, &group, &peer, &other);
    }
    assert_eq!(drain(&late.0, &third, &late.1), 0);
    if undo { same_contents(&a, &late.0); }
    for w in [&a, b, &late.0] { assert!(!item_exists(w, &id)); }
}

#[test]
#[ignore]
fn clear_today_undone_after_the_tab_moved_to_a_deleted_space() { undone_archive_after_its_new_space_was_deleted(true, false); }

#[test]
#[ignore]
fn restore_after_the_tab_moved_to_a_deleted_space() { undone_archive_after_its_new_space_was_deleted(false, false); }

#[test]
#[ignore]
fn pending_pane_in_removed_folder() { inside_removed_folder(true, true); }

#[test]
#[ignore]
fn live_undo_never_saw_the_space() { undone_archive_after_its_new_space_was_deleted(true, true); }

#[test]
#[ignore]
fn archive_expiry_notices() {
    const DAY: u64 = 86_400_000;
    let (a, mac, dir, group, peer, other) = pair();
    import_data(&a, named(2, "pin-named", &[]));
    converge(&a, &mac, &group, &peer, &other);
    a.show_space("w".into(), "named".into()).unwrap();
    peer.0.show_space("w".into(), "named".into()).unwrap();
    let read = |w: &WorkspaceStore, now| w.replica_archive_expiry("w".into(), now).unwrap().unwrap();
    let now = || NOW.load(SeqCst);
    let (offline, _) = second(&dir, "offline");
    assert!(offline.replica_archive_expiry("w".into(), now()).unwrap().is_none());
    assert_eq!(read(&a, now()).within_week, 0);
    a.archive_item("w".into(), "tab-00000".into()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let warning = read(&a, now()).next_warning_ms.unwrap();
    assert_eq!(read(&a, warning - 1).within_week, 0);
    assert_eq!(read(&a, warning).within_week, 1);
    assert_eq!(read(&a, warning + 1).within_week, 1);
    assert_eq!(read(&a, warning + 7 * DAY + 1).within_week, 1);
    advance(3 * DAY);
    a.archive_item("w".into(), "tab-00001".into()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(read(&peer.0, warning + 6 * DAY).within_week, 2);
    advance_364_days(&a, &mac, &group, &peer, &other);
    let first = read(&a, now());
    assert_eq!((first.within_week, first.removed), (1, 1));
    advance(2 * DAY);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(read(&a, now()).removed, 2);
    a.dismiss_archive_removals(first.removed).unwrap();
    let a = restart(a, &dir, &mac);
    assert_eq!(read(&a, now()).removed, 1);
    a.dismiss_archive_removals(1).unwrap();
    assert_eq!(read(&a, now()).removed, 0);
    assert_eq!(read(&peer.0, now()).removed, 2);

    let id = a.create_tab("w".into(), "https://restore.test".into()).unwrap().selected_id.unwrap();
    a.archive_item("w".into(), id.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let future = now() + 366 * DAY;
    assert_eq!(read(&a, future).within_week, 1);
    a.restore_item("w".into(), id.clone(), None).unwrap();
    assert_eq!(read(&a, future).within_week, 0);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(read(&peer.0, future).within_week, 0);
    a.archive_item("w".into(), id.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(read(&a, future).within_week, 1);
    let rows = a.replica_clear_archive_preview("w".into()).unwrap();
    assert!(rows.iter().any(|row| row.id == id));
    a.confirm_replica_clear_archive("w".into(), rows).unwrap();
    assert_eq!(read(&a, future).within_week, 0);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(read(&peer.0, future).within_week, 0);
    assert_eq!(read(&a, now()).removed, 0);
}

#[test]
#[ignore]
fn expiry_other_profile() {
    const DAY: u64 = 86_400_000;
    let (a, mac, _dir, group, peer, other) = pair();
    let w = || "w".to_string();
    a.register_regular_profiles(vec!["Default".into(), "Profile 2".into()]).unwrap();
    a.create_space_in_profile(w(), "mine".into(), "mine".into(), "Default".into()).unwrap();
    a.create_space_in_profile(w(), "theirs".into(), "theirs".into(), "Profile 2".into()).unwrap();
    a.show_space(w(), "theirs".into()).unwrap();
    let id = gone_tab(&a, "elsewhere");
    a.archive_item(w(), id.clone()).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    let future = NOW.load(SeqCst) + 360 * DAY;
    let counts = |window: &str| {
        let value = a.replica_archive_expiry(window.into(), future).unwrap().unwrap();
        (value.within_week, value.other_profiles)
    };
    a.show_space("default-window".into(), "mine".into()).unwrap();
    assert_eq!(counts("w"), (1, 0));
    assert_eq!(counts("default-window"), (0, 1));
    a.live_delete_space(w(), "theirs".into()).unwrap();
    let view = a.snapshot(w());
    assert!(view.spaceless_archives.iter().any(|row| row.profile.directory == "Profile 2" && row.tab_count == 1));
    assert_eq!(counts("w"), (0, 1));
    a.create_space_in_profile(w(), "New".into(), "new".into(), "Profile 2".into()).unwrap();
    a.show_space_selecting(w(), "new".into()).unwrap();
    assert!(a.snapshot(w()).archive.iter().any(|row| row.id == id));
    assert_eq!(counts("w"), (1, 0));
    a.restore_item(w(), id, None).unwrap();
    assert_eq!(counts("w"), (0, 0));
}

#[test]
#[ignore]
fn lost_direct_archive_expiry() {
    let (a, mac, dir, group, peer, other) = pair();
    let remote = gone_tab(&a, "remote");
    let local = gone_tab(&a, "local");
    let untouched = gone_tab(&a, "untouched");
    let rest = gone_tab(&a, "rest");
    for id in [&remote, &local, &untouched] { a.archive_item("w".into(), id.clone()).unwrap(); }
    converge(&a, &mac, &group, &peer, &other);
    advance_364_days(&a, &mac, &group, &peer, &other);
    let pin = a.store.replica_local().unwrap().spaces.iter().find(|s| s.id == "home").unwrap().pinned.clone();
    a.restore_item("w".into(), remote.clone(), None).unwrap();
    a.move_item("w".into(), remote.clone(), pin, 0, false).unwrap();
    a.select_item("w".into(), rest).unwrap();
    advance(2 * 86_400_000);
    other.lose_reply.lock().unwrap().replace("/commit".into());
    let b = &peer.0;
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).is_err());
    assert!(other.lose_reply.lock().unwrap().is_none());
    b.restore_item("w".into(), local.clone(), None).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for store in [&a, b, &late.0] {
        for id in [&local, &remote, &untouched] { assert!(!item_exists(store, id)); }
    }
    assert_eq!(discarded_reasons(&a), [format!("{remote} RemoteDeletion")]);
    assert_eq!(discarded_reasons(b), [format!("{local} LocalExpiry")]);
    assert!(discarded_reasons(&late.0).is_empty());
}

#[test]
#[ignore]
fn lost_reimport_before_profile_deletion() {
    let (a, mac, dir, group, peer, other) = pair();
    import(&a, 2, "pin-named");
    converge(&a, &mac, &group, &peer, &other);
    let old = a.store.replica_local().unwrap().items["tab-00000"].profile_id;
    import(&a, 2, "pin-default");
    assert_ne!(a.store.replica_local().unwrap().items["tab-00000"].profile_id, old);
    delete_named_profile(&a);
    let b = &peer.0;
    let directory = b.store.replica_local().unwrap().spaces.iter().find(|s| s.id == "named").unwrap().profile.directory().to_owned();
    b.create_space_in_profile("w".into(), "Other".into(), "other".into(), directory).unwrap();
    b.show_space("w".into(), "other".into()).unwrap();
    b.live_delete_space("w".into(), "named".into()).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    let cleared = clear_archive_ids(b);
    for id in ["tab-00000", "tab-00001"] { assert!(cleared.iter().any(|key| key == id)); }
    advance(61_000);
    drain(b, &other, &peer.1);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    for store in [&a, b, &late.0] {
        for id in ["tab-00000", "tab-00001"] { assert!(!item_exists(store, id)); }
    }
    let mut notices = lost_notices(&a);
    notices.sort();
    assert_eq!(notices, ["tab-00000", "tab-00001"].map(|id|
        (format!("Article number {id}"), format!("https://example.com/articles/{id}"))));
    for store in [b, &late.0] { assert!(discarded_reasons(store).is_empty()); }
}

fn split_item(w: &WorkspaceStore, id: &str) -> ararat_core::sync::records::ItemBody {
    let rows = w.store.with_replica(|r| Ok(r.state().winners())).unwrap();
    serde_json::from_slice(rows[&Key::v1("item", id)].operation.body.as_ref().unwrap()).unwrap()
}

fn held_split_action(action: &str) {
    let (a, mac, _dir, group, peer, other) = pair();
    let add = |url: &str| {
        let before = tabs(&a);
        a.create_tab("w".into(), url.into()).unwrap();
        tabs(&a).into_iter().find(|id| !before.contains(id)).unwrap()
    };
    let large = add("https://large.test");
    let one = add("https://one.test");
    let two = add("https://two.test");
    a.create_folder("w".into(), "folder".into(), "Folder".into(), "home:pinned".into(), 0, vec![]).unwrap();
    let split = a.make_split("w".into(), two.clone(), one.clone(), crate::SplitSide::Right).unwrap().split;
    a.move_item("w".into(), split.clone(), "folder".into(), 0, false).unwrap();
    a.archive_item("w".into(), one.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    let huge = format!("data:text/html,{}", "x".repeat(1_049_000));
    a.set_tab_url("w".into(), large.clone(), huge).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 1);
    match action {
        "rename open" => a.rename_tab("w".into(), two.clone(), "Open renamed".into()).unwrap(),
        "restore archived" => a.restore_item("w".into(), one.clone(), None).unwrap(),
        "rename archived" => a.rename_tab("w".into(), one.clone(), "Archived renamed".into()).unwrap(),
        _ => unreachable!(),
    };
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 1);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    for w in [&a, &peer.0] {
        assert_eq!(split_item(w, &one).membership.parent.as_deref(), Some(split.as_str()), "{action}");
        assert_eq!(split_item(w, &two).membership.parent.as_deref(), Some(split.as_str()), "{action}");
        match action {
            "rename open" => {
                assert_eq!(split_item(w, &two).title.as_deref(), Some("Open renamed"));
                assert_eq!(split_item(w, &two).state, ararat_core::sync::records::ItemState::Live);
                assert!(!w.store.replica_local().unwrap().is_archived(&two));
            }
            "restore archived" => {
                assert_eq!(split_item(w, &one).state, ararat_core::sync::records::ItemState::Live);
                let view = w.store.replica_local().unwrap();
                assert!(view.items.contains_key(&one) && !view.is_archived(&one), "{action}");
            }
            "rename archived" => {
                assert_eq!(split_item(w, &one).title.as_deref(), Some("Archived renamed"));
                assert_eq!(split_item(w, &one).state, ararat_core::sync::records::ItemState::Archived);
            }
            _ => unreachable!(),
        }
    }
    a.set_tab_url("w".into(), large.clone(), "https://small.test".into()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&peer.0, &other, &peer.1), 0);
    converge(&a, &mac, &group, &peer, &other);
    for w in [&a, &peer.0] {
        let ararat_core::model::ItemKind::Tab { url, .. } = &w.store.replica_local().unwrap().items[&large].kind else { panic!() };
        assert_eq!(url, "https://small.test");
        assert_eq!(split_item(w, &one).membership.parent.as_deref(), Some(split.as_str()), "{action}");
    }
}

#[test]
#[ignore]
fn held_split_open_pane_rename_keeps_the_parent() {
    held_split_action("rename open");
}

#[test]
#[ignore]
fn held_split_archived_pane_restore_keeps_the_parent() {
    held_split_action("restore archived");
}

#[test]
#[ignore]
fn held_split_archived_pane_rename_keeps_the_parent() {
    held_split_action("rename archived");
}
