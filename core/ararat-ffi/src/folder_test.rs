use super::*;
use ararat_core::model::{ItemKind, Lifecycle};
use std::path::PathBuf;

const FIRST: &str = include_str!("../tests/folder/stay.json");
const OUTER: &str = include_str!("../tests/folder/outer.json");
const WITHOUT_INNER: &str = include_str!("../tests/folder/without-inner.json");
const NEW_PROFILE: &str = include_str!("../tests/folder/new-profile.json");

fn start(name: &str) -> (PathBuf, Arc<WorkspaceStore>) {
    let path = crate::temp_db::fresh_db(name);
    let ws = reopen(&path);
    ws.register_regular_profiles(vec!["Default".into(), "Profile 1".into()])
        .unwrap();
    ws.create_space("w".into(), "Home".into(), "home".into())
        .unwrap();
    (path, ws)
}

fn reopen(path: &Path) -> Arc<WorkspaceStore> {
    WorkspaceStore::open(path.display().to_string()).unwrap()
}

fn import(ws: &WorkspaceStore, json: &str) {
    let result = ws
        .import_arc_sidebar("w".into(), json.into(), None, None, None, None, None)
        .unwrap();
    assert!(result.workspace_refusal.is_none());
    let check = ws.workspace.lock().unwrap().check_tree();
    check.unwrap();
}

fn stay(ws: &WorkspaceStore, split: bool) -> String {
    import(ws, FIRST);
    ws.show_space("w".into(), "space-x".into()).unwrap();
    let url = "https://mine.example.com";
    ws.create_tab("w".into(), url.into()).unwrap();
    let tab = ws
        .workspace
        .lock()
        .unwrap()
        .selected("w")
        .unwrap()
        .to_owned();
    ws.rename_tab("w".into(), tab.clone(), "Mine".into())
        .unwrap();
    ws.create_folder(
        "w".into(),
        "mine".into(),
        "Mine".into(),
        "arc-folder".into(),
        0,
        vec![],
    )
    .unwrap();
    ws.move_item("w".into(), tab.clone(), "mine".into(), 0, false)
        .unwrap();
    let root = if split {
        ws.add_split_pane("w".into(), tab.clone(), SplitSide::Right)
            .unwrap()
            .split
    } else {
        tab.clone()
    };
    ws.live_open("w".into(), tab, url.into()).unwrap();
    let closing = ws
        .live_delete_space("w".into(), "space-x".into())
        .unwrap()
        .targets;
    assert_eq!(closing.len(), 1);
    import(ws, FIRST);
    for target in closing {
        assert!(ws.live_cancel_close(target.command.id).unwrap());
    }
    root
}

fn changed_import(ws: &WorkspaceStore) {
    import(ws, OUTER);
    ws.live_delete_space("w".into(), "space-x".into()).unwrap();
    import(ws, WITHOUT_INNER);
    import(ws, NEW_PROFILE);
}

fn verify_delete(path: &Path, ws: Arc<WorkspaceStore>, folder: &str, id: &str) {
    let before = ws.workspace.lock().unwrap().clone();
    before.check_tree().unwrap();
    assert!(before.is_archived(id));
    assert!(matches!(
        before.items[id].lifecycle,
        Lifecycle::Open | Lifecycle::Unloaded
    ));
    ws.delete_folder("w".into(), folder.into()).unwrap();
    ws.workspace.lock().unwrap().check_tree().unwrap();
    ws.create_tab("w".into(), "https://after.example.com".into())
        .unwrap();
    ws.store.flush().unwrap();
    drop(ws);
    let ws = reopen(path);
    let after = ws.workspace.lock().unwrap();
    after.check_tree().unwrap();
    let root = &after.items[id];
    assert_eq!(root.lifecycle, Lifecycle::Archived);
    assert_eq!(root.membership.parent, None);
    assert!(root.lifecycle_changed_at > before.items[id].lifecycle_changed_at);
    for old in before
        .items
        .values()
        .filter(|i| matches!(i.kind, ItemKind::Tab { .. }) && i.lifecycle == Lifecycle::Archived)
    {
        assert_eq!(
            after.items[&old.id].lifecycle_changed_at,
            old.lifecycle_changed_at
        );
    }
    for item in before
        .items
        .values()
        .filter(|i| i.id == id || i.membership.parent.as_deref() == Some(id))
    {
        let saved = &after.items[&item.id];
        assert_eq!(saved.kind, item.kind);
        assert_eq!(saved.title, item.title);
        assert_eq!(saved.profile_id, item.profile_id);
        if matches!(item.kind, ItemKind::Tab { .. }) {
            assert!(
                !after
                    .windows
                    .values()
                    .any(|w| w.selected.as_ref() == Some(&item.id) || w.history.contains(&item.id))
            );
            assert_eq!(
                after
                    .history_purges
                    .values()
                    .filter(|(_, key, at)| key == &item.id && *at == root.lifecycle_changed_at)
                    .count(),
                usize::from(matches!(
                    item.lifecycle,
                    Lifecycle::Open | Lifecycle::Unloaded
                ))
            );
        }
        if item.id != id {
            assert_eq!(saved.membership.parent, item.membership.parent);
        }
    }
}

#[test]
fn stay_after_reimport() {
    let (path, ws) = start("stay");
    let id = stay(&ws, false);
    verify_delete(&path, ws, "arc-folder", &id);
}

#[test]
fn stay_in_split_after_reimport() {
    let (path, ws) = start("split");
    let id = stay(&ws, true);
    verify_delete(&path, ws, "arc-folder", &id);
}

#[test]
fn reimport_keeps_space_container_ids() {
    let (path, ws) = start("reimport-roots");
    let roots = |ws: &WorkspaceStore| {
        let workspace = ws.workspace.lock().unwrap();
        let space = workspace.spaces.iter().find(|s| s.id == "space-x").unwrap();
        (space.pinned.clone(), space.today.clone(), space.favorites.clone())
    };
    import(&ws, FIRST);
    let before = roots(&ws);
    assert_eq!(before.0, "pin-x");
    assert_eq!(before.1, "day-x");
    assert_eq!(before.2.as_deref(), Some("space-x:favorites"));
    for json in [
        OUTER,
        WITHOUT_INNER,
        NEW_PROFILE,
        include_str!("../tests/folder/reversed.json"),
        FIRST,
    ] {
        import(&ws, json);
        assert_eq!(roots(&ws), before);
    }
    ws.store.flush().unwrap();
    drop(ws);
    let ws = reopen(&path);
    import(&ws, OUTER);
    assert_eq!(roots(&ws), before);
}

#[test]
fn changed_profile_after_reimport() {
    let (path, ws) = start("profile");
    changed_import(&ws);
    verify_delete(&path, ws, "arc-outer", "arc-new");
}

fn tabs(ws: &WorkspaceStore) -> std::collections::BTreeMap<String, (String, Option<String>)> {
    ws.workspace
        .lock()
        .unwrap()
        .items
        .values()
        .filter_map(|item| {
            let ItemKind::Tab { url, .. } = &item.kind else {
                return None;
            };
            Some((item.id.clone(), (url.clone(), item.title.clone())))
        })
        .collect()
}

fn reverse_parents(ws: &WorkspaceStore) {
    ws.create_tab("w".into(), "https://local.example.com".into())
        .unwrap();
    let tab = ws
        .workspace
        .lock()
        .unwrap()
        .selected("w")
        .unwrap()
        .to_owned();
    ws.rename_tab("w".into(), tab, "Local".into()).unwrap();
    import(ws, include_str!("../tests/folder/one.json"));
    ws.live_delete_space("w".into(), "space-x".into()).unwrap();
    import(ws, include_str!("../tests/folder/single.json"));
    let mut expected = tabs(ws);
    assert!(expected.contains_key("arc-tab"));
    let mut data: serde_json::Value =
        serde_json::from_str(include_str!("../tests/folder/reversed.json")).unwrap();
    let items = data["sidebar"]["containers"][1]["items"]
        .as_array_mut()
        .unwrap();
    items[3]["childrenIds"]
        .as_array_mut()
        .unwrap()
        .push("fresh".into());
    items.extend([
        serde_json::json!("fresh"),
        serde_json::json!({
            "id":"fresh","parentID":"arc-two","childrenIds":[],"title":"Added",
            "data":{"tab":{"savedURL":"https://fresh.example.com/","savedTitle":"Added"}}
        }),
    ]);
    expected.insert(
        "fresh".into(),
        ("https://fresh.example.com/".into(), Some("Added".into())),
    );
    import(ws, &data.to_string());
    assert_eq!(tabs(ws), expected);
}

#[test]
fn reversed_folders_keep_existing_and_imported_tabs() {
    let (path, ws) = start("reverse");
    reverse_parents(&ws);
    let expected = tabs(&ws);
    assert_eq!(expected.len(), 3);
    ws.store.flush().unwrap();
    drop(ws);
    let ws = reopen(&path);
    ws.workspace.lock().unwrap().check_tree().unwrap();
    assert_eq!(tabs(&ws), expected);
    ws.create_tab("w".into(), "https://after.example.com".into())
        .unwrap();
}

fn records(path: &Path) -> Vec<(String, String, String)> {
    let db = rusqlite::Connection::open(path).unwrap();
    db.prepare("SELECT kind,id,body FROM records ORDER BY kind,id")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn unchanged(path: &Path) {
    let original = records(path);
    let ws = reopen(path);
    ws.workspace.lock().unwrap().check_tree().unwrap();
    drop(ws);
    assert_eq!(records(path), original);
}

#[test]
fn valid_import_archive_and_upgrade_preserve_records() {
    let (path, ws) = start("valid");
    import(&ws, FIRST);
    ws.store.flush().unwrap();
    drop(ws);
    unchanged(&path);
    let ws = reopen(&path);
    for i in 0..100 {
        ws.create_tab("w".into(), format!("https://archive.example.com/{i}"))
            .unwrap();
        let id = ws
            .workspace
            .lock()
            .unwrap()
            .selected("w")
            .unwrap()
            .to_owned();
        ws.archive_item("w".into(), id).unwrap();
    }
    ws.store.flush().unwrap();
    drop(ws);
    unchanged(&path);
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 8)
        .unwrap();
    unchanged(&path);
    unchanged(&path);
}

#[test]
fn reopen_repairs_an_orphan_and_a_cycle_and_retries_a_failed_write() {
    let (path, ws) = start("retry");
    import(&ws, include_str!("../tests/folder/one.json"));
    let expected = tabs(&ws);
    ws.store.flush().unwrap();
    drop(ws);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("
        UPDATE records SET body=json_set(body,'$.membership.parent','arc-two') WHERE kind='item' AND id='arc-one';
        UPDATE records SET body=json_set(body,'$.membership.parent',NULL) WHERE kind='item' AND id='arc-tab';
        CREATE TRIGGER refuse BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT,'injected failure'); END;
    ").unwrap();
    let broken = records(&path);
    let ws = reopen(&path);
    ws.workspace.lock().unwrap().check_tree().unwrap();
    assert_eq!(tabs(&ws), expected);
    assert_eq!(records(&path), broken);
    db.execute_batch("DROP TRIGGER refuse").unwrap();
    ws.store.flush().unwrap();
    drop(ws);
    assert_ne!(records(&path), broken);
    unchanged(&path);
    let ws = reopen(&path);
    assert_eq!(tabs(&ws), expected);
    ws.create_tab("w".into(), "https://after.example.com".into())
        .unwrap();
}

fn moved_sidebar(profile: &str, x: &[&str], y: &[&str]) -> String {
    use serde_json::json;
    let named = json!({"custom": {"_0": {"directoryBasename": "Profile 1"}}});
    let item = |id: &str, parent: Option<&str>, children: Vec<&str>, data| json!({"id": id, "parentID": parent, "childrenIds": children, "title": id, "data": data});
    let tab = |id: &str| json!({"tab": {"savedURL": format!("https://{id}.example.com/"), "savedTitle": id}});
    let mut items = vec![
        item("pin-x", None, vec!["outer"], json!({"itemContainer": {}})),
        item("day-x", None, vec![], json!({"itemContainer": {}})),
        item("pin-y", None, y.to_vec(), json!({"itemContainer": {}})),
        item("day-y", None, vec![], json!({"itemContainer": {}})),
        item(
            "outer",
            Some("pin-x"),
            if x.is_empty() { vec![] } else { vec!["inner"] },
            json!({"list": {}}),
        ),
    ];
    if !x.is_empty() {
        items.push(item(
            "inner",
            Some("outer"),
            x.to_vec(),
            json!({"list": {}}),
        ));
    }
    items.extend(x.iter().map(|id| item(id, Some("inner"), vec![], tab(id))));
    items.extend(y.iter().map(|id| item(id, Some("pin-y"), vec![], tab(id))));
    let items: Vec<_> = items
        .into_iter()
        .flat_map(|item| [item["id"].clone(), item])
        .collect();
    json!({"sidebar": {"containers": [{"global": {}}, {"spaces": [
        "space-x", {"id": "space-x", "title": "X", "profile": if profile == "Default" { json!({"default": true}) } else { named.clone() }, "containerIDs": ["pinned", "pin-x", "unpinned", "day-x"]},
        "space-y", {"id": "space-y", "title": "Y", "profile": named, "containerIDs": ["pinned", "pin-y", "unpinned", "day-y"]},
    ], "topAppsContainerIDs": [], "items": items}]}}).to_string()
}

#[test]
fn open_tab_moved_into_an_archived_folder_leaves_the_window_and_history() {
    let (path, ws) = start("moved");
    import(
        &ws,
        &moved_sidebar("Default", &["old"], &["moving", "kept"]),
    );
    ws.live_delete_space("w".into(), "space-x".into()).unwrap();
    import(&ws, &moved_sidebar("Default", &[], &["moving", "kept"]));
    ws.show_space("w".into(), "space-y".into()).unwrap();
    ws.select_item("w".into(), "kept".into()).unwrap();
    ws.select_item("w".into(), "moving".into()).unwrap();
    let page = |rev, cause| LiveTransaction {
        off_the_record: false,
        epoch: 1,
        rev,
        cause,
        strips: vec![LiveStrip {
            window: "w".into(),
            active: Some("page".into()),
            tabs: vec![LiveTab {
                off_the_record: false,
                profile: Profile::Named("Profile 1".into()),
                live_id: "page".into(),
                item: Some("moving".into()),
                opener: None,
                navigated: false,
                url: Some("https://moving.example.com/".into()),
                title: None,
            }],
        }],
    };
    assert!(ws.live_apply(page(0, LiveCause::Engine)).unwrap().applied);
    import(
        &ws,
        &moved_sidebar("Profile 1", &["old", "moving"], &["kept"]),
    );
    assert_eq!(ws.live_tab("moving".into()).as_deref(), Some("page"));
    {
        let workspace = ws.workspace.lock().unwrap();
        assert!(workspace.is_archived("moving"));
        assert_eq!(workspace.items["moving"].lifecycle, Lifecycle::Open);
    }
    ws.delete_folder("w".into(), "outer".into()).unwrap();
    let closing = ws.live_apply(page(1, LiveCause::Chrome)).unwrap().commands;
    assert!(
        closing
            .iter()
            .any(|command| command.kind == LiveCommandKind::Close && command.item == "moving")
    );
    ws.store.flush().unwrap();
    drop(ws);
    let ws = reopen(&path);
    let workspace = ws.workspace.lock().unwrap();
    assert_eq!(workspace.items["moving"].lifecycle, Lifecycle::Archived);
    assert_eq!(workspace.selected("w"), None);
    assert_eq!(workspace.windows["w"].history, ["kept"]);
    assert_eq!(
        workspace
            .history_purges
            .values()
            .filter(|(_, item, _)| item == "moving")
            .count(),
        1
    );
}
