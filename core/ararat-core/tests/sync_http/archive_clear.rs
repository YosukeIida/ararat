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
        self.try_sync(relay, at).unwrap();
    }
    fn try_sync(&self, relay: &LocalState, at: u64) -> Result<Progress, StoreError> {
        let c = archive_client(relay, self.key);
        self.store
            .with_replica(|r| {
                let l = r.local_workspace()?;
                r.sync(&c, &CONTENT, &CONTENT, at, 128, &l)
            })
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

fn retry_after(relay: &LocalState, a: &Mac, b: &Mac, edit: impl FnOnce()) -> usize {
    relay.interrupt_commit.set(true);
    assert_eq!(a.try_sync(relay, NOW + 100).unwrap_err().0, "offline");
    edit();
    b.sync(relay, NOW + 200);
    relay.restarts.set(0);
    let before = relay.commits.borrow().len();
    a.sync(relay, NOW + 300);
    b.sync(relay, NOW + 301);
    relay.commits.borrow().len() - before
}

#[test]
fn interrupted_auto_archive_keeps_the_tab_selected_on_another_mac() {
    let (relay, a, b, _) = pair();
    let id = sync_idle_tab(&relay, &a, &b);
    let late = a.view().last_selected[&id] + 14 * 3_600_000;
    a.edit(|w| w.auto_archive(late).unwrap());
    assert!(a.view().is_archived(&id));
    retry_after(&relay, &a, &b, || {
        b.edit(|w| w.select_item_at("w", &id, late).unwrap());
    });
    assert!(!b.view().is_archived(&id));
    assert_eq!(b.view().selected("w"), Some(id.as_str()));
    assert!(!a.view().is_archived(&id));
}

#[test]
fn accepted_auto_archive_survives_a_lost_reply_once() {
    let (relay, a, b, id) = pair();
    let late = a.view().last_selected[&id] + 13 * 3_600_000;
    a.edit(|w| w.auto_archive(late).unwrap());
    let before = relay.commits.borrow().len();
    relay.lose_commit_reply.set(true);
    assert_eq!(a.try_sync(&relay, NOW + 100).unwrap_err().0, "reply lost");
    assert_eq!(relay.commits.borrow().len(), before + 1);
    relay.restarts.set(0);
    a.sync(&relay, NOW + 200);
    b.sync(&relay, NOW + 201);
    a.sync(&relay, NOW + 300);
    assert_eq!(relay.commits.borrow().len(), before + 1);
    assert!(a.view().is_archived(&id));
    assert!(b.view().is_archived(&id));
}

#[test]
fn interrupted_explicit_archive_still_applies_after_selection() {
    let (relay, a, b, id) = pair();
    let late = a.view().last_selected[&id] + 13 * 3_600_000;
    a.edit(|w| w.archive_item(&id).unwrap());
    retry_after(&relay, &a, &b, || {
        b.edit(|w| w.select_item_at("w", &id, late).unwrap());
    });
    assert!(b.view().is_archived(&id));
}

#[test]
fn interrupted_auto_archive_respects_a_move_into_a_folder() {
    let (relay, a, b, id) = pair();
    let late = a.view().last_selected[&id] + 13 * 3_600_000;
    a.edit(|w| w.auto_archive(late).unwrap());
    retry_after(&relay, &a, &b, || {
        b.edit(|w| w.create_folder("folder", "Folder", "home:pinned", 0, std::slice::from_ref(&id)).unwrap());
    });
    for mac in [&a, &b] {
        assert!(!mac.view().is_archived(&id));
        assert_eq!(mac.view().items[&id].membership.parent.as_deref(), Some("folder"));
    }
}

fn sync_idle_tab(relay: &LocalState, a: &Mac, b: &Mac) -> String {
    let mut idle = String::new();
    a.edit(|w| {
        let mut ops = w.create_tab("w", "https://idle.test").unwrap();
        idle = w.selected("w").unwrap().to_owned();
        ops.extend(w.create_tab("w", "https://current.test").unwrap());
        ops.extend(w.stamp_selection(&idle, w.last_selected[&idle] - 14 * 3_600_000));
        ops
    });
    a.sync(relay, NOW + 50);
    b.sync(relay, NOW + 51);
    idle
}

#[test]
fn interrupted_auto_archive_keeps_an_active_split_and_archives_the_idle_tab() {
    let (relay, a, b, left) = pair();
    let right = a.view().selected("w").unwrap().to_owned();
    a.edit(|w| w.make_split(&left, &right, ararat_core::model::SplitSide::Right).unwrap().0);
    let split = a.view().outermost_split(&left).unwrap();
    let idle = sync_idle_tab(&relay, &a, &b);
    let late = a.view().last_selected[&left] + 13 * 3_600_000;
    a.edit(|w| w.auto_archive(late).unwrap());
    assert!(a.view().is_archived(&split));
    assert!(a.view().is_archived(&idle));
    let sent = retry_after(&relay, &a, &b, || {
        b.edit(|w| w.select_item_at("w", &left, late).unwrap());
        b.edit(|w| w.rename_tab(&idle, "still idle").unwrap());
    });
    assert_eq!(sent, 1);
    for mac in [&a, &b] {
        let w = mac.view();
        assert!(!w.is_archived(&split));
        assert!(!w.is_archived(&left));
        assert!(!w.is_archived(&right));
        assert!(w.is_archived(&idle));
        assert_eq!(w.items[&idle].title.as_deref(), Some("still idle"));
    }
}

#[test]
fn interrupted_auto_archive_uses_the_new_profile_interval() {
    use ararat_core::model::ArchiveAfter;

    let (relay, a, b, _) = pair();
    let id = sync_idle_tab(&relay, &a, &b);
    let now = a.view().last_selected[&id] + 14 * 3_600_000;
    a.edit(|w| w.auto_archive(now).unwrap());
    assert!(a.view().is_archived(&id));
    retry_after(&relay, &a, &b, || {
        b.edit(|w| w.set_archive_after(w.spaces[0].profile.clone(), ArchiveAfter::Hours24));
    });
    assert!(!b.view().is_archived(&id));
}

enum PaneChange {
    ArchivedBefore,
    ClosedBefore,
    ArchivedDuringOutage,
}

fn retry_with_one_open_pane(change: PaneChange) {
    let (relay, a, b, left) = pair();
    let right = a.view().selected("w").unwrap().to_owned();
    a.edit(|w| w.make_split(&left, &right, ararat_core::model::SplitSide::Right).unwrap().0);
    let idle = sync_idle_tab(&relay, &a, &b);
    if !matches!(change, PaneChange::ArchivedDuringOutage) {
        b.edit(|w| if matches!(change, PaneChange::ClosedBefore) {
            w.close_item(&right).unwrap()
        } else {
            w.archive_item(&right).unwrap()
        });
        b.sync(&relay, NOW + 60);
        a.sync(&relay, NOW + 61);
    }
    let now = a.view().last_selected[&idle] + 14 * 3_600_000;
    a.edit(|w| w.auto_archive(now).unwrap());
    assert!(a.view().is_archived(&idle));
    retry_after(&relay, &a, &b, || {
        if matches!(change, PaneChange::ArchivedDuringOutage) {
            b.edit(|w| w.archive_item(&right).unwrap());
        }
        b.edit(|w| w.rename_tab(&left, "from B").unwrap());
    });
    assert_eq!(a.view().items[&left].title.as_deref(), Some("from B"));
    assert!(b.view().is_archived(&idle));
    assert_eq!(a.store.with_replica(|r| Ok(r.pending())).unwrap(), 0);
}

#[test]
fn auto_archive_retry_after_archiving_a_pane() {
    retry_with_one_open_pane(PaneChange::ArchivedBefore);
}

#[test]
fn auto_archive_retry_after_closing_a_pane() {
    retry_with_one_open_pane(PaneChange::ClosedBefore);
}

#[test]
fn auto_archive_retry_when_another_mac_archives_a_pane_during_the_outage() {
    retry_with_one_open_pane(PaneChange::ArchivedDuringOutage);
}

mod pending_pane {
    use super::*;
    use ararat_core::model::SplitSide;

    fn paced(mac: &Mac, relay: &LocalState, at: u64) -> Result<Progress, StoreError> {
        relay.relay_time.set(NOW + at);
        let client = archive_client(relay, mac.key);
        mac.store.with_replica(|r| {
            let local = r.local_workspace()?;
            r.schedule(NOW + at, false)?;
            r.sync_with_clock(&client, &CONTENT, &CONTENT, relay.busy_ack_after.get().is_some(), true, &local, &mut None).sync
        })
    }

    fn check(case: &str) {
        let (relay, a, b, left) = pair();
        let right = a.view().selected("w").unwrap().to_owned();
        a.edit(|w| w.make_split(&left, &right, SplitSide::Right).unwrap().0);
        if case == "space" {
            a.edit(|w| w.create_space("w2", "Second", "two").unwrap());
        }
        if case == "nested" {
            use ararat_core::model::{Op, Record};
            a.edit(|w| w.create_tab("w", "https://outer.test").unwrap());
            let outer = a.view().selected("w").unwrap().to_owned();
            a.edit(|w| {
                let mut inner = w.items[&w.outermost_split(&left).unwrap()].clone();
                let (mut ops, change) = w.add_split_pane(&outer, SplitSide::Right).unwrap();
                inner.membership.parent = Some(change.split);
                ops.push(Op::Put(Record::Item(inner)));
                ops
            });
        }
        paced(&a, &relay, 61).unwrap();
        paced(&b, &relay, 62).unwrap();
        let split = b.view().outermost_split(&left).unwrap();
        let today = b.view().spaces[0].today.clone();
        if case == "restore" {
            b.edit(|w| w.archive_item(&split).unwrap());
            paced(&b, &relay, 150).unwrap();
            b.edit(|w| w.restore_item("w", &split).unwrap());
        }
        let pane = if case == "drag" {
            b.edit(|w| w.create_tab("w", "https://drag.test").unwrap());
            b.view().selected("w").unwrap().to_owned()
        } else {
            let mut local = b.view();
            let (mut ops, added) = local.add_split_pane(&left, SplitSide::Right).unwrap();
            ops.extend(local.select_item("w", &added.pane).unwrap());
            if case == "oversized" {
                use ararat_core::model::{ItemKind, Op, Record};
                let mut item = local.items[&added.pane].clone();
                item.kind = ItemKind::Tab { url: format!("data:text/plain,{}", "x".repeat(LOG_LIMIT + 1)), saved_title: None };
                ops.push(Op::Put(Record::Item(item)));
            }
            b.store.write_confirmed(ops).unwrap();
            added.pane
        };
        match case {
            "archive" => b.edit(|w| w.archive_item(&split).unwrap()),
            "auto" => b.edit(|w| {
                let mut ops = w.create_tab("w", "https://selected.test").unwrap();
                ops.extend(w.auto_archive(w.last_selected[&pane] + 14 * 3_600_000).unwrap());
                ops
            }),
            "oversized" => {
                paced(&b, &relay, 200).unwrap();
                b.edit(|w| w.archive_item(&split).unwrap());
            }
            "reorder" => b.edit(|w| w.move_pane(&pane, false).unwrap()),
            "drag" | "rejoin" => {
                if case == "rejoin" {
                    b.edit(|w| w.separate_pane(&pane).unwrap());
                }
                b.edit(|w| w.make_split(&pane, &left, SplitSide::Right).unwrap().0);
            }
            "reopen" => {
                b.edit(|w| w.close_item(&pane).unwrap());
                relay.interrupt_commit.set(true);
                assert_eq!(paced(&b, &relay, 150).unwrap_err().0, "offline");
                b.edit(|w| w.restore_item("w", &pane).unwrap());
            }
            "undo" => {
                let (ops, batch) = b.view().clear_today("home").unwrap();
                b.store.write_confirmed(ops).unwrap();
                b.edit(|w| w.undo_clear_today("w", &batch, None).unwrap());
            }
            "restore" | "add" | "rename" | "nested" | "space" => {}
            _ => unreachable!(),
        }
        if case != "restore" {
            a.edit(|w| w.archive_item(&split).unwrap());
            if case == "space" {
                a.edit(|w| w.delete_space("home").unwrap());
            }
            paced(&a, &relay, 250).unwrap();
        }
        if case == "rename" {
            relay.busy_ack_after.set(Some(1));
            assert_eq!(paced(&b, &relay, 500).unwrap_err(), StoreError::http(429));
            assert_eq!(b.view().items[&pane].membership.parent.as_ref(), Some(&today));
            b.edit(|w| w.rename_tab(&pane, "Mine").unwrap());
        }
        paced(&b, &relay, 1000).unwrap();
        if case == "reopen" {
            b.edit(|w| w.create_tab("w", "https://later.test").unwrap());
            let later = b.view().selected("w").unwrap().to_owned();
            paced(&b, &relay, 1400).unwrap();
            paced(&a, &relay, 1500).unwrap();
            assert!(a.view().items.contains_key(&later));
        }
        if case == "oversized" {
            a.edit(|w| w.create_tab("w", "https://later.test").unwrap());
            paced(&a, &relay, 1400).unwrap();
            paced(&b, &relay, 1800).unwrap();
            assert!(b.view().is_archived(&pane));
            return;
        }
        paced(&a, &relay, 2000).unwrap();
        if case == "add" {
            assert_eq!(b.view().selected("w"), Some(pane.as_str()));
        }
        for view in [b.view(), a.view()] {
            assert_eq!(view.is_archived(&split), case != "restore");
            assert_eq!(view.is_archived(&left), case != "restore");
            assert_eq!(view.is_archived(&pane), matches!(case, "archive" | "auto" | "space"));
            if case == "space" { continue; }
            let parent = if matches!(case, "archive" | "auto" | "restore") { &split } else { &today };
            assert_eq!(view.items[&pane].membership.parent.as_ref(), Some(parent));
            if case == "rename" {
                assert_eq!(view.items[&pane].title.as_deref(), Some("Mine"));
            }
        }
    }

    #[test]
    fn add() { check("add"); }

    #[test]
    fn archived_outer_split() { check("nested"); }

    #[test]
    fn deleted_space() { check("space"); }

    #[test]
    fn archive() { check("archive"); }

    #[test]
    fn automatic_archive() { check("auto"); }

    #[test]
    fn archive_while_the_new_pane_is_too_large_to_send() { check("oversized"); }

    #[test]
    fn reorder() { check("reorder"); }

    #[test]
    fn rejoin() { check("rejoin"); }

    #[test]
    fn drag() { check("drag"); }

    #[test]
    fn reopen() { check("reopen"); }

    #[test]
    fn restore() { check("restore"); }

    #[test]
    fn undo() { check("undo"); }

    #[test]
    fn rename() { check("rename"); }
}

#[test]
fn clearing_a_folder_drops_its_collapsed_state_on_both_macs() {
    let (relay, a, b, id) = pair();
    a.edit(|w| w.create_space("w", "Trip", "trip").unwrap());
    a.edit(|w| w.create_folder("f", "F", "trip:pinned", 0, &[]).unwrap());
    a.edit(|w| w.move_item(&id, "f", 0, false).unwrap());
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    for m in [&a, &b] { m.edit(|w| w.set_folder_collapsed("f", true).unwrap()); }
    a.edit(|w| w.delete_space("trip").unwrap());
    a.sync(&relay, NOW + 200);
    b.sync(&relay, NOW + 201);
    let ids = a.store.replica_clear_preview(a.view(), Some(&ararat_core::model::Profile::Default));
    a.store.confirm_replica_clear("w".into(), ids.into_iter().collect()).unwrap();
    a.sync(&relay, NOW + 300);
    b.sync(&relay, NOW + 301);
    for (n, m) in [("a", &a), ("b", &b)] {
        let v = m.view();
        assert!(!v.items.contains_key("f") && !v.items.contains_key(&id));
        assert!(!v.folder_collapsed.contains_key("f"), "{n}");
    }
}

#[test]
fn clear_keeps_a_tab_restored_between_the_list_and_the_confirmation() {
    let (relay, a, b, id) = pair();
    a.edit(|w| w.create_tab("w", "https://gone.test").unwrap());
    let gone = a.view().selected("w").unwrap().to_owned();
    a.edit(|w| w.create_tab("w", "https://last.test").unwrap());
    for i in [&id, &gone] { a.edit(|w| w.archive_item(i).unwrap()); }
    a.sync(&relay, NOW + 100);
    b.sync(&relay, NOW + 101);
    let count = |m: &Mac, i: &str| m.view().history_purges.values().filter(|(_, x, _)| x == i).count();
    let before = count(&a, &id);
    let listed: HashSet<String> = a.store.replica_clear_preview(a.view(), Some(&ararat_core::model::Profile::Default)).into_iter().collect();
    assert_eq!(listed.len(), 2);
    b.edit(|w| w.restore_item("w", &id).unwrap());
    b.sync(&relay, NOW + 200);
    a.sync(&relay, NOW + 201);
    assert!(!a.view().is_archived(&id));
    a.store.confirm_replica_clear("w".into(), listed).unwrap();
    assert!(!a.store.waiting_clear().contains(&id));
    a.sync(&relay, NOW + 300);
    b.sync(&relay, NOW + 301);
    for m in [&a, &b] {
        assert!(m.view().items.contains_key(&id) && !m.view().is_archived(&id));
        assert!(!m.view().items.contains_key(&gone));
    }
    assert_eq!(count(&a, &id), before);
}

#[test]
fn clear_keeps_a_tab_moved_into_a_deleted_space() {
    for b_first in [false, true] {
        let (relay, a, b, arriving) = pair();
        a.edit(|w| w.create_space("w", "Trip", "trip").unwrap());
        a.edit(|w| w.create_folder("f", "F", "trip:pinned", 0, &[]).unwrap());
        a.edit(|w| w.create_tab("w", "https://old.test").unwrap());
        let old = a.view().selected("w").unwrap().to_owned();
        a.edit(|w| w.move_item(&old, "f", 0, false).unwrap());
        a.edit(|w| w.show_space("w", "home").unwrap());
        a.sync(&relay, NOW + 100);
        b.sync(&relay, NOW + 101);
        b.edit(|w| w.move_item(&arriving, "f", 0, false).unwrap());
        a.edit(|w| w.delete_space("trip").unwrap());
        let ids = a.store.replica_clear_preview(a.view(), Some(&ararat_core::model::Profile::Default));
        assert!(ids.contains(&old) && !ids.contains(&arriving));
        a.store.confirm_replica_clear("w".into(), ids.into_iter().collect()).unwrap();
        let (x, y) = if b_first { (&b, &a) } else { (&a, &b) };
        for (i, m) in [x, y, x, y, x, y].into_iter().enumerate() { m.sync(&relay, NOW + 200 + 100 * i as u64); }
        for m in [&a, &b] {
            let v = m.view();
            assert!(v.items.contains_key(&arriving));
        }
    }
}

#[test]
fn a_retried_automatic_archive_keeps_a_split_with_one_archived_pane() {
    use ararat_core::model::{Op, Record, SplitSide};
    for one_archived in [false, true] {
        let (relay, a, b, other) = pair();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let old = now - 14 * 3_600_000;
        let (mut left, mut split) = (String::new(), String::new());
        a.edit(|w| {
            let mut ops = w.create_tab("w", "https://left.test").unwrap();
            left = w.selected("w").unwrap().to_owned();
            ops.extend(w.create_tab("w", "https://right.test").unwrap());
            let right = w.selected("w").unwrap().to_owned();
            let (more, change) = w.make_split(&left, &right, SplitSide::Right).unwrap();
            ops.extend(more);
            split = change.split;
            if one_archived { ops.extend(w.archive_item(&right).unwrap()); }
            ops.extend(w.create_tab("w", "https://current.test").unwrap());
            for id in [&left, &right, &split] {
                let op = Op::Put(Record::LastSelected { item: id.clone(), at: old });
                w.apply(&op);
                ops.push(op);
            }
            ops
        });
        a.sync(&relay, NOW + 50);
        b.sync(&relay, NOW + 51);
        a.edit(|w| w.auto_archive(now).unwrap());
        assert!(a.view().is_archived(&left));
        retry_after(&relay, &a, &b, || b.edit(|w| w.rename_tab(&other, "unrelated").unwrap()));
        for mac in [&a, &b] {
            assert!(mac.view().is_archived(&split) && mac.view().is_archived(&left), "{one_archived}");
        }
    }
}
