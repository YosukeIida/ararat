use super::*;
use std::collections::HashSet;
#[derive(Default)]
pub(super) struct Names(pub(super) MemoryPins);
impl PinStorage for Names {
    fn allocate_profiles(
        &self,
        n: u64,
        _: Vec<String>,
        _: Vec<String>,
    ) -> Result<Vec<String>, StoreError> {
        Ok((0..n).map(|i| format!("Sync-{i}")).collect())
    }
    fn read(&self) -> Result<Option<Vec<u8>>, StoreError> {
        self.0.read()
    }
    fn compare_and_set(&self, old: Option<&[u8]>, new: &[u8]) -> Result<(), StoreError> {
        self.0.compare_and_set(old, new)
    }
}
struct Mac {
    store: Store,
    key: Digest,
    _dir: tempfile::TempDir,
}
impl Mac {
    fn new(key: Digest) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("db");
        let pins = Arc::new(Names::default());
        let (store, _) = Store::open_pinned(&path, None, pins.clone()).unwrap();
        start(&Connection::open(&path).unwrap(), &pins.0, key);
        drop(store);
        let (store, _) = Store::open_pinned(&path, None, pins).unwrap();
        Mac {
            store,
            key,
            _dir: dir,
        }
    }
    fn view(&self) -> Workspace {
        self.store.with_replica(|r| r.local_workspace()).unwrap()
    }
    fn edit(&self, f: impl FnOnce(&mut Workspace) -> Vec<ararat_core::model::Op>) {
        let mut w = self.view();
        let ops = f(&mut w);
        self.store.write_confirmed(ops).unwrap();
    }
    fn sync(&self, relay: &LocalState, at: u64) {
        let c = archive_client(relay, self.key);
        self.store
            .with_replica(|r| {
                let l = r.local_workspace()?;
                r.sync(&c, &CONTENT, &CONTENT, at, 128, &l)
            })
            .unwrap();
    }
    fn clear(&self) {
        let ids: HashSet<String> = self.view().archive().iter().map(|i| i.id.clone()).collect();
        self.store.confirm_replica_clear("w".into(), ids).unwrap();
    }
}
fn pair() -> (LocalState, Mac, Mac, String) {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (a, b) = (Mac::new(A), Mac::new(B));
    a.edit(|w| w.bind_profile("Default", PROFILE).into_iter().collect());
    a.edit(|w| w.create_space("w", "Home", "home").unwrap());
    a.edit(|w| w.create_tab("w", "https://x.test").unwrap());
    let id = a.view().selected("w").unwrap().to_owned();
    a.edit(|w| w.create_tab("w", "https://y.test").unwrap());
    a.sync(&relay, NOW);
    b.sync(&relay, NOW + 1);
    (relay, a, b, id)
}
fn lagging(restore: bool) {
    let (relay, a, b, id) = pair();
    a.edit(|w| w.archive_item(&id).unwrap());
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    a.clear();
    b.edit(|w| {
        if restore {
            w.restore_item("w", &id).unwrap()
        } else {
            w.rename_tab(&id, "New").unwrap()
        }
    });
    b.sync(&relay, NOW + 200);
    a.sync(&relay, NOW + 201);
    assert!(a.view().items.contains_key(&id));
    if restore {
        assert!(!a.view().is_archived(&id));
    } else {
        assert_eq!(a.view().items[&id].title.as_deref(), Some("New"));
    }
    a.clear();
    a.sync(&relay, NOW + 2000);
    b.sync(&relay, NOW + 2001);
    assert_eq!(b.view().items.contains_key(&id), restore);
}
#[test]
fn lagging_rename() {
    lagging(false)
}
#[test]
fn lagging_restore() {
    lagging(true)
}

fn quick(f: &dyn Fn(&Mac, &str)) {
    let (relay, a, b, id) = pair();
    f(&a, &id);
    a.clear();
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    assert!(!b.view().items.contains_key(&id));
}
#[test]
fn quick_archive() {
    quick(&|a, id| a.edit(|w| w.archive_item(id).unwrap()))
}
#[test]
fn quick_move() {
    quick(&|a, id| {
        a.edit(|w| {
            let t = w.spaces[0].today.clone();
            w.move_item(id, &t, 0, false).unwrap()
        });
        a.edit(|w| w.archive_item(id).unwrap());
    })
}
#[test]
fn quick_restore() {
    quick(&|a, id| {
        a.edit(|w| w.archive_item(id).unwrap());
        a.edit(|w| w.restore_item("w", id).unwrap());
        a.edit(|w| w.archive_item(id).unwrap());
    })
}
#[test]
fn quick_new() {
    let (relay, a, b, _) = pair();
    a.edit(|w| w.create_tab("w", "https://n.test").unwrap());
    let id = a.view().selected("w").unwrap().to_owned();
    a.edit(|w| w.archive_item(&id).unwrap());
    a.clear();
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    assert!(!a.view().items.contains_key(&id));
}

fn many_archived_splits() -> (Workspace, Vec<String>) {
    let mut ws = Workspace::default();
    ws.profile_bindings.insert("Default".into(), PROFILE);
    ws.profile_names.insert(
        "Default".into(),
        ProfileName {
            name: "Home".into(),
            user_renamed: true,
        },
    );
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://template.test").unwrap();
    let template = ws.selected("w").unwrap().to_owned();
    let base = ws.items.remove(&template).unwrap();
    let mut solo = base.clone();
    solo.id = "solo".into();
    solo.title = Some("Solo".into());
    solo.kind = ararat_core::model::ItemKind::Tab {
        url: "https://solo.test".into(),
        saved_title: None,
    };
    solo.membership.parent = Some("home:today".into());
    solo.membership.previous_parent = None;
    solo.membership.order = "1".into();
    solo.lifecycle = ararat_core::model::Lifecycle::Open;
    solo.lifecycle_changed_at = 1;
    solo.archive = None;
    ws.items.insert(solo.id.clone(), solo);
    for i in 0..33 {
        let panes = if i < 25 { 3 } else { 2 };
        let split_id = format!("split-{i:02}");
        let mut split = base.clone();
        split.id = split_id.clone();
        split.title = None;
        split.kind = ararat_core::model::ItemKind::Split {
            orientation: ararat_core::model::Orientation::Horizontal,
            width_factors: Vec::new(),
        };
        split.membership.parent = Some("home:today".into());
        split.membership.previous_parent = None;
        split.membership.order = format!("A{i:04}Z");
        split.lifecycle = ararat_core::model::Lifecycle::Open;
        split.lifecycle_changed_at = 1;
        split.archive = None;
        ws.items.insert(split_id.clone(), split);
        for j in 0..panes {
            let pane_id = format!("pane-{i:02}-{j}");
            let mut pane = base.clone();
            pane.id = pane_id;
            pane.title = Some(format!("Pane {i}-{j}"));
            pane.kind = ararat_core::model::ItemKind::Tab {
                url: format!("https://pane-{i}-{j}.test"),
                saved_title: None,
            };
            pane.membership.parent = Some(split_id.clone());
            pane.membership.previous_parent = None;
            pane.membership.order = format!("B{}Z", j + 1);
            pane.lifecycle = ararat_core::model::Lifecycle::Open;
            pane.lifecycle_changed_at = 1;
            pane.archive = None;
            ws.items.insert(format!("pane-{i:02}-{j}"), pane);
        }
    }
    for i in (0..33).rev() {
        ws.archive_item(&format!("split-{i:02}")).unwrap();
    }
    ws.archive_item("solo").unwrap();
    let listed: Vec<_> = std::iter::once("solo".to_string())
        .chain((0..33).flat_map(|i| {
            let panes = if i < 25 { 3 } else { 2 };
            std::iter::once(format!("split-{i:02}"))
                .chain((0..panes).map(move |j| format!("pane-{i:02}-{j}")))
        }))
        .collect();
    (ws, listed)
}

#[test]
fn clear_archive_app_path_removes_archived_splits_across_chunks() {
    let (ws, listed) = many_archived_splits();
    let panes: Vec<_> = listed
        .iter()
        .filter(|id| id.starts_with("pane-"))
        .cloned()
        .collect();
    assert_eq!(panes[63], "pane-21-0");
    assert_eq!(panes[64], "pane-21-1");
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (a, b) = (Mac::new(A), Mac::new(B));
    a.edit(|w| {
        let ops = ws.to_ops();
        *w = ws.clone();
        ops
    });
    a.sync(&relay, NOW);
    b.sync(&relay, NOW + 1);
    let profile = ws.spaces[0].profile.clone();
    let ids = a.store.replica_clear_preview(a.view(), Some(&profile));
    assert_eq!(ids.len(), 125);
    assert_eq!(ids, listed);
    let commits = relay.commits.borrow().len();
    a.store
        .confirm_replica_clear("w".into(), ids.iter().cloned().collect())
        .unwrap();
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    assert_eq!(relay.commits.borrow().len() - commits, 2);
    for mac in [&a, &b] {
        let view = mac.view();
        assert!(ids.iter().all(|id| !view.items.contains_key(id)));
    }
}

#[test]
fn activity_before_unseen_timer_and_clear() {
    for restore in [false, true] {
        let (relay, a, b, id) = pair();
        let late = a.view().last_selected[&id] + 31 * 86_400_000;
        if restore {
            b.edit(|w| w.archive_item(&id).unwrap());
            b.sync(&relay, NOW + 60);
            b.edit(|w| w.restore_item("w", &id).unwrap());
        }
        b.edit(|w| w.select_item_at("w", &id, late).unwrap());
        b.sync(&relay, NOW + 120);
        a.edit(|w| {
            let mut ops = if restore { w.rename_tab(&id, "keep").unwrap() } else { Vec::new() };
            ops.extend(w.auto_archive(late).unwrap());
            ops
        });
        assert!(a.view().is_archived(&id));
        a.clear();
        a.sync(&relay, NOW + 180);
        b.sync(&relay, NOW + 181);
        assert!(b.view().items.contains_key(&id), "deleted, restore={restore}");
        assert!(!b.view().is_archived(&id), "restore={restore}");
        if restore { assert_eq!(b.view().items[&id].title.as_deref(), Some("keep")); }
    }
}

#[test]
fn activity_reopened_tab_reaches_the_other_mac_before_auto_archive() {
    let (relay, a, b, id) = pair();
    let late = a.view().last_selected[&id] + 12 * 3_600_000 + 120_000;
    let due = |at| b.store.with_replica(|r| r.schedule(at, false)).unwrap().unwrap();
    b.edit(|w| w.create_tab("w", "https://z.test").unwrap());
    b.sync(&relay, due(NOW + 100));
    b.edit(|w| w.select_item_at("w", &id, late).unwrap());
    assert_eq!(due(NOW + 110), NOW + 113);
    b.sync(&relay, NOW + 113);
    a.sync(&relay, NOW + 116);
    a.edit(|w| w.auto_archive(late).unwrap());
    a.sync(&relay, NOW + 120);
    b.sync(&relay, NOW + 131);
    assert!(!b.view().is_archived(&id));
    assert_eq!(b.view().selected("w"), Some(id.as_str()));
}
