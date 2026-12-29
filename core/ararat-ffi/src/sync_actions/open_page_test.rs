use super::*;
use ararat_core::model::ItemKind;

fn w() -> String { "w".into() }

fn clear(store: &WorkspaceStore, id: &str) {
    let list = store.replica_clear_archive_preview(w()).unwrap();
    assert!(list.iter().any(|i| i.id == id));
    store.confirm_replica_clear_archive(w(), list).unwrap();
}

fn copies(store: &WorkspaceStore, url: &str) -> Vec<String> {
    let view = store.store.replica_local().unwrap();
    view.items.values()
        .filter(|i| matches!(&i.kind, ItemKind::Tab { url: saved, .. } if saved == url) && !view.is_archived(&i.id))
        .map(|i| i.id.clone()).collect()
}

fn deleted_while_open(windows: &[&str], renamed: bool, split: bool, one_row: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    gone_tab(&a, "rest");
    let beside = gone_tab(&a, "beside");
    let id = gone_tab(&a, "page");
    let root = if split {
        a.make_split(w(), id.clone(), beside.clone(), crate::SplitSide::Right).unwrap();
        a.store.replica_local().unwrap().outermost_split(&id).unwrap()
    } else {
        id.clone()
    };
    converge(&a, &mac, &group, &peer, &other);
    for window in windows { b.select_item((*window).into(), id.clone()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if renamed { b.set_tab_url(w(), id.clone(), "https://edited.test/".into()).unwrap(); }
    let url = if renamed { "https://edited.test/" } else { "https://page.test/" };
    if renamed { b.rename_tab(w(), id.clone(), "Mine".into()).unwrap(); }
    a.archive_item(w(), root.clone()).unwrap();
    if one_row { a.delete_archive_item(w(), root).unwrap(); } else { clear(&a, &id); }
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(b, &other, &peer.1), 0);

    let made = copies(b, url);
    assert!(b.replica_notices().unwrap().restore.is_none());
    assert_eq!(made.len(), 1, "the open page is kept once");
    assert_ne!(made[0], id);
    let view = b.store.replica_local().unwrap();
    assert!(view.history_purges.values().any(|(_, item, _)| item == &id));
    assert!(view.history_purges.values().all(|(_, item, _)| item != &made[0]));
    let space = view.space_of(&made[0]).unwrap();
    assert_eq!(view.items[&made[0]].membership.parent.as_ref(), Some(&space.today));
    assert_eq!(view.outline(&space.today)[0].1.id, made[0]);
    for window in windows { assert_eq!(view.selected(window), Some(made[0].as_str())); }
    if renamed { assert_eq!(view.items[&made[0]].title.as_deref(), Some("Mine")); }
    if split { assert!(copies(b, "https://beside.test/").is_empty()); }
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(copies(&b, url), made);
    advance(61_000);
    assert_eq!(drain(&b, &other, &peer.1), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(copies(&a, url), made, "the kept page reaches the other Mac");
    assert!(!a.store.replica_local().unwrap().items.contains_key(&id));
}

fn interrupt_install(b: &WorkspaceStore, peer: &AdmittedPeer, other: &Arc<Mac>, dir: &std::path::Path, id: &str) {
    interrupt_with_selection(b, peer, other, dir, id, id);
}

fn interrupt_with_selection(b: &WorkspaceStore, peer: &AdmittedPeer, other: &Arc<Mac>, dir: &std::path::Path, id: &str, selected: &str) {
    let old = b.replica_notices().unwrap().restore.map(|n| (n.first, n.count, n.url));
    let db = rusqlite::Connection::open(dir.join("b.sqlite")).unwrap();
    db.execute_batch(&format!("CREATE TRIGGER interrupt BEFORE UPDATE OF slot ON sync_replica
        WHEN NOT EXISTS(SELECT 1 FROM records WHERE kind='item' AND id='{id}')
        BEGIN SELECT RAISE(ABORT,'interrupted'); END")).unwrap();
    assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).is_err());
    assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_replica WHERE slot=1", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
    let local = b.store.replica_local().unwrap();
    assert!(local.items.contains_key(id));
    assert_eq!(local.selected("w"), Some(selected));
    assert_eq!(b.replica_notices().unwrap().restore.map(|n| (n.first, n.count, n.url)), old);
    db.execute_batch("DROP TRIGGER interrupt").unwrap();
}

#[test]
#[ignore]
fn clear_keeps_the_page_open_on_the_other_mac() { deleted_while_open(&["w"], false, false, false); }

#[test]
#[ignore]
fn clear_keeps_an_unsent_name_of_the_open_page() { deleted_while_open(&["w"], true, false, false); }

#[test]
#[ignore]
fn deleting_one_row_keeps_the_page_open_on_the_other_mac() { deleted_while_open(&["w"], false, false, true); }

#[test]
#[ignore]
fn clear_keeps_the_focused_pane_of_an_open_split() { deleted_while_open(&["w"], false, true, false); }

#[test]
#[ignore]
fn clear_keeps_one_page_for_two_windows() { deleted_while_open(&["w", "w2"], false, false, false); }

#[test]
#[ignore]
fn deleted_page_with_a_held_title_reopens_once_after_restart() {
    let (a, mac, dir, group, (b, joined, _), other) = pair();
    let id = gone_tab(&a, "held");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&b, &other, &joined), 0);
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    let title = "あ".repeat(350_000);
    b.rename_tab(w(), id.clone(), title.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 1);
    drop(b);
    a.archive_item(w(), id.clone()).unwrap();
    a.delete_archive_item(w(), id.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let b = open(&dir.join("b.sqlite"), other.clone());
    let url = "https://held.test/";
    let old = b.live_open(w(), id.clone(), url.into()).unwrap();
    assert_eq!(drain(&b, &other, &joined), 0);
    let changes = b.take_sync_page_changes();
    assert_eq!(changes.closed, [old.id]);
    let new = &changes.selections["w"];
    assert_ne!(new, &id);
    b.live_open(w(), new.clone(), url.into()).unwrap();
    assert!(b.take_sync_page_changes().selections.is_empty());
    let notice = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!(notice.count, 1);
    assert!(notice.title == title);
    assert!(matches!(notice.reason, crate::sync_actions::SyncRestoreLoss::PageAlreadyOpen));
    assert_eq!(notice.url.as_deref(), Some(url));
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    for store in [&a, &b] {
        assert_eq!(copies(store, url), std::slice::from_ref(new));
    }
    let other_tab = gone_tab(&b, "other");
    drop(b);
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(b.store.replica_local().unwrap().selected("w"), Some(other_tab.as_str()));
    let notice = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!(notice.url.as_deref(), Some(url));
    assert!(matches!(notice.reason, crate::sync_actions::SyncRestoreLoss::PageAlreadyOpen));
    assert_eq!(copies(&b, url), std::slice::from_ref(new));
}

#[test]
#[ignore]
fn page_loading_during_the_receive_does_not_bring_back_its_deleted_tab() {
    let (a, mac, dir, group, (b, joined, _), other) = pair();
    let id = gone_tab(&a, "held");
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    assert_eq!(drain(&b, &other, &joined), 0);
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    let title = "あ".repeat(350_000);
    b.rename_tab(w(), id.clone(), title.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 1);
    drop(b);
    a.archive_item(w(), id.clone()).unwrap();
    a.delete_archive_item(w(), id.clone()).unwrap();
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);

    let b = open(&dir.join("b.sqlite"), other.clone());
    let url = "https://held.test/";
    let old = b.live_open(w(), id.clone(), url.into()).unwrap();
    let loaded = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (store, page, item, seen, path) = (Arc::downgrade(&b), old.id.clone(), id.clone(), loaded.clone(), dir.join("b.sqlite"));
    *other.before.lock().unwrap() = Some(Box::new(move |_, _| {
        let present: bool = rusqlite::Connection::open(&path).unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM records WHERE kind='item' AND id=?1)", [&item], |r| r.get(0)).unwrap();
        if !present && !seen.swap(true, SeqCst) {
            finish_loading(&store.upgrade().unwrap(), &item, &page);
        }
        false
    }));
    let pending = drain(&b, &other, &joined);
    *other.before.lock().unwrap() = None;
    assert!(loaded.load(SeqCst), "no request followed the received deletion");
    let made = copies(&b, url);
    assert_eq!((made.len(), pending), (1, 0), "tabs for the page and edits still waiting");
    assert_ne!(made[0], id);
    assert_eq!(b.selected_item(w()).as_ref(), Some(&made[0]));
    let changes = b.take_sync_page_changes();
    assert_eq!(changes.closed, [old.id]);
    assert_eq!(changes.selections["w"], made[0]);
    assert!(b.replica_notices().unwrap().restore.unwrap().title == title);
    advance(61_000);
    assert_eq!(drain(&b, &other, &joined), 0);
    assert_eq!(drain(&a, &mac, &group), 0);
    for store in [&a, &b] { assert_eq!(copies(store, url), made); }
}

#[test]
#[ignore]
fn an_archive_received_first_clears_the_selection() {
    received_archive(false);
}

#[test]
#[ignore]
fn reopening_a_received_archive_submits_the_old_sessions_purge() {
    received_archive(true);
}

fn received_archive(restore: bool) {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    gone_tab(&a, "rest");
    let id = gone_tab(&a, "page");
    converge(&a, &mac, &group, &peer, &other);
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    a.archive_item(w(), id.clone()).unwrap();
    advance(61_000);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    assert_eq!(b.store.replica_local().unwrap().selected("w"), None);
    b.take_sync_page_changes();
    let archived = b.pending_history_purges().unwrap().into_iter().find(|p| p.item == id).unwrap();
    if restore {
        b.restore_item(w(), id.clone(), None).unwrap();
        let admission = b.history_admission(id);
        assert!(admission.stamp > archived.changed_at);
        assert!(admission.purges.contains(&archived));
        return;
    }
    b.acknowledge_history_purges(vec![archived.id]).unwrap();
    clear(&a, &id);
    advance(61_000);
    drain(&a, &mac, &group);
    drain(b, &other, &peer.1);
    assert!(copies(b, "https://page.test/").is_empty());
    assert_eq!(b.pending_history_purges().unwrap().iter().filter(|p| p.item == id).count(), 1);
}

#[test]
#[ignore]
fn no_space_keeps_one_notice_until_opened() { staged_notice(false, false); }

#[test]
#[ignore]
fn archive_later_address_after_notice() { staged_notice(true, false); }

#[test]
#[ignore]
fn archive_later_name_after_notice() { staged_notice(false, true); }

#[test]
#[ignore]
fn archive_later_address_and_name_after_notice() { staged_notice(true, true); }

fn staged_notice(navigate: bool, rename: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    a.show_space(w(), "home".into()).unwrap();
    let id = gone_tab(&a, "page");
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "home".into()).unwrap();
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.live_delete_space(w(), "space-b".into()).unwrap();
    b.set_tab_url(w(), id.clone(), "https://mine.test/".into()).unwrap();
    b.rename_tab(w(), id.clone(), "Local name".into()).unwrap();
    b.store.flush().unwrap();
    a.live_delete_space(w(), "home".into()).unwrap();
    clear(&a, &id);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    interrupt_install(b, &peer, &other, &dir, &id);
    let current = if navigate { "https://later.test/" } else { "https://mine.test/" };
    if navigate { b.set_tab_url(w(), id.clone(), current.into()).unwrap(); }
    if rename { b.rename_tab(w(), id.clone(), "Later".into()).unwrap(); }
    b.store.flush().unwrap();
    let reopened = open(&dir.join("b.sqlite"), other.clone());
    let b = &reopened;
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert!(b.store.replica_local().unwrap().spaces.is_empty());
    assert!(copies(b, "https://mine.test/").is_empty());
    let notice = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!(notice.count, 1);
    assert_eq!(notice.title, "Local name");
    assert_eq!(notice.url.as_deref(), Some("https://mine.test/"));
    assert!(matches!(notice.reason, crate::sync_actions::session::SyncRestoreLoss::RemoteDeletion));
    let b = open(&dir.join("b.sqlite"), other.clone());
    assert_eq!(drain(&b, &other, &peer.1), 0);
    let again = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!((again.first, again.count, again.url), (notice.first, 1, notice.url.clone()));
    b.create_space(w(), "New".into(), "new".into()).unwrap();
    b.show_space(w(), "new".into()).unwrap();
    let pages = |store: &WorkspaceStore| store.snapshot(w()).archive.into_iter()
        .filter(|row| matches!(row.url.as_str(), "https://mine.test/" | "https://later.test/" | "https://page.test/"))
        .collect::<Vec<_>>();
    let archive = pages(&b);
    if navigate || rename {
        let title = if rename { "Later" } else { "Local name" };
        assert_eq!(archive.len(), 1);
        let row = &archive[0];
        assert_eq!((&*row.url, &*row.title), (current, title));
        assert_ne!(row.id, id);
        for _ in 0..2 {
            advance(61_000);
            let reopened = open(&dir.join("b.sqlite"), other.clone());
            assert_eq!(drain(&reopened, &other, &peer.1), 0);
            assert_eq!(drain(&a, &mac, &group), 0);
            assert_eq!(pages(&reopened), archive);
            assert_eq!(reopened.replica_notices().unwrap().restore.unwrap().count, 1);
        }
        let reopened = open(&dir.join("b.sqlite"), other.clone());
        reopened.restore_item(w(), row.id.clone(), None).unwrap();
        advance(61_000);
        assert_eq!(drain(&reopened, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
        for store in [&a, &reopened] {
            assert_eq!(copies(store, current), [row.id.clone()]);
            assert!(pages(store).is_empty());
        }
        return;
    }
    assert!(archive.is_empty());
    let url = notice.url.unwrap();
    b.create_tab(w(), url.clone()).unwrap();
    assert_eq!(copies(&b, &url).len(), 1);
    assert!(b.dismiss_replica_restores(notice.first, 1).unwrap().is_none());
}

#[test]
#[ignore]
fn archiving_one_pane_preserves_the_other_selection_after_restore() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    let left = gone_tab(&a, "left");
    let right = gone_tab(&a, "right");
    a.make_split(w(), right.clone(), left.clone(), crate::SplitSide::Right).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    b.select_item(w(), left.clone()).unwrap();
    b.select_item("w2".into(), right.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    a.separate_pane(w(), right.clone()).unwrap();
    a.archive_item(w(), right.clone()).unwrap();
    for restore in [false, true] {
        if restore { a.restore_item(w(), right.clone(), None).unwrap(); }
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
        let view = b.store.replica_local().unwrap();
        assert_eq!(view.is_archived(&right), !restore);
        assert_eq!(view.selected("w"), Some(left.as_str()));
        assert_eq!(view.selected("w2"), None);
    }
}

#[test]
#[ignore]
fn interrupted_receive_keeps_only_the_selected_tab() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let id = gone_tab(&a, "visible");
    let hidden = gone_tab(&a, "hidden");
    converge(&a, &mac, &group, &peer, &other);
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    b.rename_tab(w(), hidden.clone(), "Not selected".into()).unwrap();
    a.archive_item(w(), hidden).unwrap();
    a.archive_item(w(), id.clone()).unwrap();
    clear(&a, &id);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    interrupt_install(b, &peer, &other, &dir, &id);
    let b = open(&dir.join("b.sqlite"), other.clone());
    for _ in 0..2 {
        assert_eq!(drain(&b, &other, &peer.1), 0);
        let ids = copies(&b, "https://visible.test/");
        assert_eq!(ids.len(), 1);
        assert_ne!(ids[0], id);
        assert_eq!(b.store.replica_local().unwrap().selected("w"), Some(ids[0].as_str()));
        assert!(copies(&b, "https://hidden.test/").is_empty());
        let lost = b.replica_notices().unwrap().restore.unwrap();
        assert_eq!((lost.count, lost.title.as_str(), lost.url.as_deref()), (1, "Not selected", Some("https://hidden.test/")));
        assert!(matches!(lost.reason, crate::sync_actions::session::SyncRestoreLoss::RemoteDeletion));
    }
}

#[test]
#[ignore]
fn restored_and_open_gets_a_new_tab_only() { restore_selected(true); }

#[test]
#[ignore]
fn restored_and_selected_but_unloaded_gets_a_new_tab_only() { restore_selected(false); }

fn restore_selected(opened: bool) {
    use ararat_core::model::Lifecycle;
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    let url = "https://restored.test/";
    let id = archived(&a, url);
    converge(&a, &mac, &group, &peer, &other);
    b.restore_item(w(), id.clone(), None).unwrap();
    if !opened {
        let mut local = b.workspace.lock().unwrap();
        let item = local.items.get_mut(&id).unwrap();
        item.lifecycle = Lifecycle::Unloaded;
        b.store.write_confirmed(vec![Op::Put(Record::Item(item.clone()))]).unwrap();
    }
    assert_eq!(b.store.replica_local().unwrap().selected("w"), Some(id.as_str()));
    a.delete_archive_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert!(!b.store.replica_local().unwrap().items.contains_key(&id));
    let tabs = copies(b, url);
    assert_eq!(tabs.len(), 1);
    assert_eq!(b.store.replica_local().unwrap().selected("w"), Some(tabs[0].as_str()));
    assert!(b.replica_notices().unwrap().restore.is_none());
}

#[test]
#[ignore]
fn retired_profile_uses_another_space_before_a_notice() {
    let (a, mac, _, group, peer, other) = pair();
    let b = &peer.0;
    import(&a, 2, "pin-named");
    a.show_space(w(), "named".into()).unwrap();
    let id = gone_tab(&a, "retired");
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "named".into()).unwrap();
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    delete_named_profile(&a);
    clear(&a, &id);
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let made = copies(b, "https://retired.test/");
    assert_eq!(made.len(), 1);
    assert_ne!(made[0], id);
    let view = b.store.replica_local().unwrap();
    assert_eq!(view.selected("w"), Some(made[0].as_str()));
    assert_eq!(view.space_of(&made[0]).unwrap().profile.directory(), "Default");
    assert!(b.replica_notices().unwrap().restore.is_none());
}

#[test]
#[ignore]
fn stage_restart_without_destination() { edit_after_stage("space", true); }

#[test]
#[ignore]
fn stage_restart_after_restore() { edit_after_stage("restore", true); }

#[test]
#[ignore]
fn stage_switch_selection() { edit_after_stage("select", false); }

#[test]
#[ignore]
fn stage_select_another_deleted_tab() { edit_after_stage("both", false); }

#[test]
#[ignore]
fn stage_drop_destination() { edit_after_stage("space", false); }

#[test]
#[ignore]
fn stage_drop_destination_of_split() { edit_after_stage("split", false); }

#[test]
#[ignore]
fn stage_add_space_after_notice() { edit_after_stage("create", false); }

#[test]
#[ignore]
fn stage_archive() { edit_after_stage("archive", false); }

#[test]
#[ignore]
fn stage_close_window() { edit_after_stage("close", false); }

fn edit_after_stage(mode: &'static str, interrupted: bool) {
    use ararat_core::sync::replica::AFTER_PAGE_STAGE;
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let path = dir.join("b.sqlite");
    a.show_space(w(), "home".into()).unwrap();
    let alternate = gone_tab(&a, "alternate");
    let id = gone_tab(&a, "original");
    if mode == "restore" { a.archive_item(w(), id.clone()).unwrap(); }
    if mode == "split" {
        a.make_split(w(), id.clone(), alternate.clone(), crate::SplitSide::Right).unwrap();
    }
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "home".into()).unwrap();
    if mode != "restore" { b.select_item(w(), id.clone()).unwrap(); }
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if mode == "create" { b.live_delete_space(w(), "space-b".into()).unwrap(); }
    match mode {
        "space" | "create" | "split" => { a.live_delete_space(w(), "home".into()).unwrap(); }
        "restore" => { b.restore_item(w(), id.clone(), None).unwrap(); }
        _ => {
            if mode == "both" { a.archive_item(w(), alternate.clone()).unwrap(); }
            a.archive_item(w(), id.clone()).unwrap();
        }
    }
    b.rename_tab(w(), id.clone(), "Mine".into()).unwrap();
    b.store.flush().unwrap();
    clear(&a, &id);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let edit = {
        let tab = id.clone();
        let next = alternate.clone();
        let path = path.clone();
        let platform = other.clone();
        move || {
            let editor = open(&path, platform);
            let db = rusqlite::Connection::open(&path).unwrap();
            let staged = || db.query_row("SELECT COUNT(*) FROM sync_replica WHERE slot=1", [], |r| r.get::<_, i64>(0)).unwrap();
            assert_eq!(staged(), 1);
            assert_eq!(editor.store.replica_local().unwrap().selected("w"), Some(tab.as_str()));
            match mode {
                "space" | "split" => { editor.live_delete_space(w(), "space-b".into()).unwrap(); }
                "create" => { editor.create_space(w(), "New".into(), "again".into()).unwrap(); }
                "close" => editor.close_window(w(), false).unwrap(),
                "archive" => { editor.archive_item(w(), tab).unwrap(); }
                _ => { editor.select_item(w(), next).unwrap(); }
            }
            editor.store.flush().unwrap();
            assert_eq!(staged(), 1);
        }
    };
    if interrupted {
        interrupt_install(b, &peer, &other, &dir, &id);
        edit();
    } else {
        AFTER_PAGE_STAGE.set(Some(Box::new(edit)));
    }
    assert_eq!(drain(b, &other, &peer.1), 0);
    assert!(AFTER_PAGE_STAGE.take().is_none());
    converge(&a, &mac, &group, &peer, &other);
    let b = open(&path, other.clone());
    assert_eq!(drain(&b, &other, &peer.1), 0);
    let view = b.store.replica_local().unwrap();
    assert!(!view.items.contains_key(&id));
    let kept: Vec<_> = view.items.values().filter(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://original.test/")).collect();
    let notices = lost_notices(&b);
    assert_eq!(kept.len() + notices.len(), 1);
    if mode == "create" {
        assert_eq!(notices, vec![("Mine".into(), "https://original.test/".into())]);
        assert!(view.spaces.iter().any(|s| s.id == "again"));
        return;
    }
    let new = &kept[0].id;
    assert_eq!(kept[0].title.as_deref(), Some("Mine"));
    match mode {
        "close" => assert!(!view.windows.contains_key("w")),
        "select" | "restore" => assert_eq!(view.selected("w"), Some(alternate.as_str())),
        "both" => {
            let second = copies(&b, "https://alternate.test/");
            assert_eq!(second.len(), 1);
            assert_eq!(view.selected("w"), Some(second[0].as_str()));
        }
        "space" | "split" | "archive" => {
            for store in [&a, &b] {
                let local = store.store.replica_local().unwrap();
                local.check_tree().unwrap();
                assert!(local.archive().iter().any(|item| &item.id == new));
            }
            if mode != "archive" {
                assert!(view.spaces.is_empty());
                b.create_space(w(), "Again".into(), "again".into()).unwrap();
            }
            b.restore_item(w(), new.clone(), None).unwrap();
            advance(61_000);
            assert_eq!(drain(&b, &other, &peer.1), 0);
            assert_eq!(drain(&a, &mac, &group), 0);
            assert_eq!(copies(&a, "https://original.test/"), [new.clone()]);
        }
        _ => unreachable!(),
    }
}

#[test]
#[ignore]
fn gap_restored_nothing() { gap_edit("restored"); }

#[test]
#[ignore]
fn gap_restored_other_tab() { gap_edit("restored_switch"); }

#[test]
#[ignore]
fn gap_restored_unselected() { gap_edit("restored_unselected"); }

#[test]
#[ignore]
fn gap_space_deleted() { gap_edit("space"); }

#[test]
#[ignore]
fn gap_address() { gap_edit("address"); }

#[test]
#[ignore]
fn gap_name() { gap_edit("name"); }

#[test]
#[ignore]
fn stage_address_name_and_switch() { gap_edit("edit_switch"); }

#[test]
#[ignore]
fn stage_select_late_and_navigate() { gap_edit("late"); }

fn gap_edit(mode: &str) {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let restored = mode.starts_with("restored");
    let initially_selected = !matches!(mode, "restored_unselected" | "late");
    let navigate = matches!(mode, "address" | "edit_switch" | "late");
    let rename = matches!(mode, "name" | "edit_switch");
    a.show_space(w(), "home".into()).unwrap();
    let rest = gone_tab(&a, "rest");
    let id = gone_tab(&a, "page");
    if restored { a.archive_item(w(), id.clone()).unwrap(); }
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "home".into()).unwrap();
    if restored { b.restore_item(w(), id.clone(), None).unwrap(); }
    b.select_item(w(), if initially_selected { id.clone() } else { rest.clone() }).unwrap();
    if !restored {
        advance(61_000);
        converge(&a, &mac, &group, &peer, &other);
    }
    if restored {
        a.delete_archive_item(w(), id.clone()).unwrap();
    } else {
        if mode == "space" { a.live_delete_space(w(), "home".into()).unwrap(); }
        else { a.archive_item(w(), id.clone()).unwrap(); }
        clear(&a, &id);
    }
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    interrupt_with_selection(b, &peer, &other, &dir, &id, if initially_selected { &id } else { &rest });
    if mode == "space" { b.live_delete_space(w(), "space-b".into()).unwrap(); }
    if mode == "late" { b.select_item(w(), id.clone()).unwrap(); }
    if navigate { b.set_tab_url(w(), id.clone(), "https://edited.test/".into()).unwrap(); }
    if rename { b.rename_tab(w(), id.clone(), "Mine".into()).unwrap(); }
    let switch = matches!(mode, "restored_switch" | "edit_switch");
    if switch { b.select_item(w(), rest.clone()).unwrap(); }
    b.store.flush().unwrap();
    let mut saved = None;
    for _ in 0..3 {
        advance(61_000);
        assert_eq!(drain(b, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
        let view = b.store.replica_local().unwrap();
        assert!(!view.items.contains_key(&id));
        let kept: Vec<_> = view.items.values().filter(|item| matches!(&item.kind,
            ItemKind::Tab { url, .. } if url == "https://page.test/" || url == "https://edited.test/")).collect();
        let notice = b.replica_notices().unwrap().restore;
        if mode == "restored_unselected" {
            assert!(kept.is_empty());
            let notice = notice.unwrap();
            assert_eq!(notice.count, 1);
            assert_eq!(notice.url.as_deref(), Some("https://page.test/"));
            continue;
        }
        assert!(notice.is_none());
        assert_eq!(kept.len(), 1);
        let item = kept[0];
        assert_eq!(a.store.replica_local().unwrap().items[&item.id].kind, item.kind);
        assert_eq!(saved.get_or_insert(item.id.clone()), &item.id);
        let expected = if navigate { "https://edited.test/" } else { "https://page.test/" };
        assert!(matches!(&item.kind, ItemKind::Tab { url, .. } if url == expected));
        if rename { assert_eq!(item.title.as_deref(), Some("Mine")); }
        if mode == "space" { assert!(view.is_archived(&item.id)); }
        else {
            assert!(!view.is_archived(&item.id));
            assert_eq!(view.selected("w"), Some(if switch { rest.as_str() } else { item.id.as_str() }));
        }
    }
    same_workspace(&a, b);
}

#[test]
#[ignore]
fn receive_deleted_split_folder_space_and_profile() { deleted_page_profile(false, false); }

#[test]
#[ignore]
fn delete_profile_after_page_stage() { deleted_page_profile(true, false); }

#[test]
#[ignore]
fn resume_deleted_page_profile_without_spaces() { deleted_page_profile(true, true); }

fn deleted_page_profile(gap: bool, restart: bool) {
    use ararat_core::sync::replica::AFTER_PAGE_STAGE;
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    import(&a, 2, "pin-named");
    a.show_space(w(), "named".into()).unwrap();
    let id = gone_tab(&a, "primary");
    let beside = gone_tab(&a, "beside");
    let split = a.make_split(w(), id.clone(), beside, crate::SplitSide::Right).unwrap().split;
    a.move_item(w(), split, "folder".into(), 0, false).unwrap();
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "named".into()).unwrap();
    b.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    delete_named_profile(&a);
    if restart { a.live_delete_space(w(), "home".into()).unwrap(); }
    clear(&a, &id);
    advance(61_000);
    assert_eq!(drain(&a, &mac, &group), 0);
    let path = dir.join("b.sqlite");
    if gap {
        let path = path.clone();
        let platform = other.clone();
        let tab = id.clone();
        let edit = move || {
            let editor = open(&path, platform);
            delete_named_profile(&editor);
            if restart {
                for space in ["space-b", "default"] {
                    editor.live_delete_space(w(), space.into()).unwrap();
                }
            }
            editor.store.flush().unwrap();
            let v = editor.store.replica_local().unwrap();
            assert!(v.item_profile_is_retired(&tab));
            assert!(v.bound_directory(v.items[&tab].profile_id.unwrap()).is_none());
            let db = rusqlite::Connection::open(&path).unwrap();
            assert_eq!(db.query_row("SELECT COUNT(*) FROM sync_replica WHERE slot=1", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        };
        if restart {
            interrupt_install(b, &peer, &other, &dir, &id);
            edit();
        } else {
            AFTER_PAGE_STAGE.set(Some(Box::new(edit)));
        }
    }
    let b = if restart { open(&path, other.clone()) } else { b.clone() };
    advance(61_000);
    assert_eq!(drain(&b, &other, &peer.1), 0);
    assert!(AFTER_PAGE_STAGE.take().is_none());
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let b = open(&path, other.clone());
    let mut kept = vec![];
    for store in [&a, &b] {
        let view = store.store.replica_local().unwrap();
        view.check_tree().unwrap();
        assert!(lost_notices(store).is_empty());
        let pages: Vec<_> = view.items.values().filter(|item| matches!(&item.kind, ItemKind::Tab { url, .. } if url == "https://primary.test/")).collect();
        assert_eq!(pages.len(), 1);
        let new = &pages[0].id;
        assert_ne!(new, &id);
        assert_eq!(view.is_archived(new), gap);
        if gap {
            assert!(view.archive().iter().any(|item| &item.id == new));
            assert!(view.item_profile_is_retired(new));
            assert_eq!(view.archive_display_profile(new).unwrap().directory(), "Default");
        }
        assert_eq!(view.spaces.is_empty(), restart);
        kept.push(new.clone());
    }
    assert_eq!(kept[0], kept[1]);
    if restart {
        b.create_space(w(), "Again".into(), "again".into()).unwrap();
        b.restore_item(w(), kept[0].clone(), Some("Default".into())).unwrap();
        advance(61_000);
        assert_eq!(drain(&b, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
        for store in [&a, &b] {
            assert_eq!(copies(store, "https://primary.test/"), [kept[0].clone()]);
        }
    }
}

#[test]
#[ignore]
fn old_notice_kept() { repeat_page_deletion(false, false); }

#[test]
#[ignore]
fn old_remote_notice_after_restart() { repeat_page_deletion(true, false); }

#[test]
#[ignore]
fn old_notice_and_new_page_without_destination() { repeat_page_deletion(false, true); }

fn repeat_page_deletion(remote: bool, no_destination: bool) {
    use crate::sync_actions::session::SyncRestoreLoss;
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    import_data(&a, little());
    converge(&a, &mac, &group, &peer, &other);
    b.show_space(w(), "named".into()).unwrap();
    b.archive_item(w(), "small".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    if remote {
        a.delete_archive_item(w(), "small".into()).unwrap();
        advance(61_000);
        drain(&a, &mac, &group);
    } else {
        clear(b, "small");
        other.lose_reply.lock().unwrap().replace("/commit".into());
        advance(61_000);
        assert!(b.run_replica_sync(peer.1.credential_bytes().unwrap(), other.clone(), true, false).is_err());
    }
    b.restore_item(w(), "small".into(), None).unwrap();
    if remote { gone_tab(b, "another"); }
    for _ in 0..3 {
        advance(61_000);
        drain(b, &other, &peer.1);
        drain(&a, &mac, &group);
    }
    let old = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!(old.count, 1);
    assert!(matches!((remote, old.reason), (true, SyncRestoreLoss::RemoteDeletion) | (false, SyncRestoreLoss::LocalClear)));
    assert!(!b.store.replica_local().unwrap().items.contains_key("small"));
    import_data(&a, little());
    for _ in 0..2 {
        advance(61_000);
        drain(b, &other, &peer.1);
        drain(&a, &mac, &group);
    }
    b.show_space(w(), "named".into()).unwrap();
    b.select_item(w(), "small".into()).unwrap();
    let url = "https://page.test/now";
    b.set_tab_url(w(), "small".into(), url.into()).unwrap();
    b.rename_tab(w(), "small".into(), "Current".into()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    assert_eq!(copies(b, url), ["small"]);
    a.show_space(w(), "named".into()).unwrap();
    a.archive_item(w(), "small".into()).unwrap();
    a.delete_archive_item(w(), "small".into()).unwrap();
    if no_destination { a.live_delete_space(w(), "named".into()).unwrap(); }
    advance(61_000);
    drain(&a, &mac, &group);
    if remote || no_destination { interrupt_install(b, &peer, &other, &dir, "small"); }
    let b = open(&dir.join("b.sqlite"), other.clone());
    for _ in 0..2 {
        advance(61_000);
        assert_eq!(drain(&b, &other, &peer.1), 0);
        assert_eq!(drain(&a, &mac, &group), 0);
    }
    let notice = b.replica_notices().unwrap().restore.unwrap();
    assert_eq!(notice.url, old.url);
    assert_eq!(notice.count, 1 + u64::from(no_destination));
    for store in [&a, &b] {
        let view = store.store.replica_local().unwrap();
        let pages: Vec<_> = view.items.values().filter(|i| matches!(&i.kind, ItemKind::Tab { url: saved, .. } if saved == url)).collect();
        assert_eq!(pages.len(), usize::from(!no_destination));
        if !no_destination {
            assert_ne!(pages[0].id, "small");
            assert!(!view.is_archived(&pages[0].id));
            assert_eq!(pages[0].title.as_deref(), Some("Current"));
        }
    }
    if no_destination {
        assert_eq!(lost_notices(&b), [("Current".into(), url.into())]);
    }
}

#[test]
#[ignore]
fn lost_moved_split_and_open_tabs() {
    let (a, mac, dir, group, peer, other) = pair();
    let b = &peer.0;
    let target = a.store.replica_local().unwrap().spaces.iter().find(|s| s.id == "home").unwrap().pinned.clone();
    a.create_space(w(), "Gone".into(), "gone".into()).unwrap();
    a.show_space(w(), "gone".into()).unwrap();
    let left = gone_tab(&a, "left");
    let right = gone_tab(&a, "right");
    let split = a.make_split(w(), right.clone(), left.clone(), crate::SplitSide::Right).unwrap().split;
    let background = gone_tab(&a, "background");
    let selected = gone_tab(&a, "selected");
    converge(&a, &mac, &group, &peer, &other);
    for id in [&split, &background, &selected] {
        a.move_item(w(), id.clone(), target.clone(), 0, false).unwrap();
    }
    a.show_space(w(), "home".into()).unwrap();
    a.select_item(w(), background.clone()).unwrap();
    a.select_item(w(), selected.clone()).unwrap();
    let view = a.store.replica_local().unwrap();
    assert_eq!(view.selected("w"), Some(selected.as_str()));
    assert_eq!(view.items[&background].lifecycle, ararat_core::model::Lifecycle::Open);
    b.live_delete_space(w(), "gone".into()).unwrap();
    b.show_space(w(), "home".into()).unwrap();
    advance(61_000);
    drain(b, &other, &peer.1);
    clear(b, &background);
    advance(61_000);
    drain(b, &other, &peer.1);
    converge(&a, &mac, &group, &peer, &other);
    let a = restart(a, &dir, &mac);
    converge(&a, &mac, &group, &peer, &other);
    let (late, _) = late_join(&a, &mac, &dir, &group, false);
    let made = copies(&a, "https://selected.test/");
    assert_eq!(made.len(), 1);
    assert_ne!(made[0], selected);
    let mut notices = discarded_reasons(&a);
    let mut expected = [&left, &right, &background].map(|id| format!("{id} RemoteDeletion"));
    notices.sort();
    expected.sort();
    assert_eq!(notices, expected);
    for store in [&a, b, &late.0] {
        assert_eq!(copies(store, "https://selected.test/"), made);
        for id in [&left, &right, &background, &selected] { assert!(!item_exists(store, id)); }
        for name in ["left", "right", "background"] { assert!(copies(store, &format!("https://{name}.test/")).is_empty()); }
    }
    for store in [b, &late.0] { assert!(discarded_reasons(store).is_empty()); }
}

fn finish_loading(store: &WorkspaceStore, item: &str, page: &str) {
    let tab = crate::LiveTab {
        off_the_record: false, profile: crate::Profile::Default, live_id: page.into(), item: Some(item.into()),
        opener: None, navigated: false, url: Some("https://held.test/".into()), title: Some("Loaded".into()),
    };
    let outcome = store.live_apply(crate::LiveTransaction {
        off_the_record: false, epoch: 1, rev: 0, cause: crate::LiveCause::Engine,
        strips: vec![crate::LiveStrip { window: w(), tabs: vec![tab], active: Some(page.into()) }],
    }).unwrap();
    assert_eq!(outcome.persistence_error, None);
    assert!(!store.store.replica_local().unwrap().items.contains_key(item));
}

fn resume_deleted_tab(resume: impl FnOnce(&WorkspaceStore, Arc<Mac>, &rusqlite::Connection)) {
    let (_dir, path, mac, _) = interrupted_install(false, true);
    let target = open(&path, mac.clone());
    target.create_space(w(), "Local".into(), "local".into()).unwrap();
    let id = gone_tab(&target, "held");
    let page = target.live_open(w(), id.clone(), "https://held.test/".into()).unwrap();
    let db = rusqlite::Connection::open(path).unwrap();
    db.execute_batch(&format!(
        "CREATE TRIGGER remote_delete AFTER UPDATE OF slot ON sync_replica
         BEGIN DELETE FROM records WHERE kind='item' AND id='{id}'; END"
    )).unwrap();
    resume(&target, mac, &db);
    assert!(!target.store.replica_local().unwrap().items.contains_key(&id));
    finish_loading(&target, &id, &page.id);
}

#[test]
fn resume_deleted_tab_on_status() {
    resume_deleted_tab(|store, _, _| { store.replica_retired().unwrap(); });
}

#[test]
fn resume_deleted_tab_on_schedule() {
    resume_deleted_tab(|store, mac, _| {
        *mac.before.lock().unwrap() = Some(Box::new(|_, _| true));
        store.schedule_replica(fixture_credentials(), mac, false).unwrap_err();
    });
}

#[test]
fn resume_deleted_tab_before_pin_error() {
    resume_deleted_tab(|store, mac, _| {
        mac.fail_pin_read.store(2, SeqCst);
        let error = store.run_replica_sync(fixture_credentials(), mac, true, false).err().unwrap();
        assert!(error.to_string().contains("Independent pins unavailable"), "{error}");
    });
}

#[test]
fn resume_deleted_tab_on_rotation_status() {
    resume_deleted_tab(|store, _, _| { store.replica_rotation_status(fixture_credentials()).unwrap(); });
}

#[test]
fn resume_deleted_tab_before_import_error() {
    resume_deleted_tab(|store, mac, db| {
        db.execute_batch("CREATE TRIGGER broken_pending AFTER UPDATE OF slot ON sync_replica
            BEGIN INSERT INTO sync_outbox(intent,status) VALUES (x'ff','state'); END").unwrap();
        let error = store.run_replica_sync(fixture_credentials(), mac, true, false).err().unwrap();
        assert!(error.to_string().contains("Invalid saved sync state"), "{error}");
    });
}

fn load_during_install(replacing: bool) {
    let (a, mac, dir, group, peer, other) = pair();
    let id = gone_tab(&a, "held");
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    peer.0.select_item(w(), id.clone()).unwrap();
    advance(61_000);
    converge(&a, &mac, &group, &peer, &other);
    let (b, joined, _) = peer;
    let bytes = joined.credential_bytes().unwrap();
    drop(b);
    let path = dir.join("b.sqlite");
    let other = if replacing { Arc::new(Mac::default()) } else { other };
    let b = open(&path, other.clone());
    let page = b.live_open(w(), id.clone(), "https://held.test/".into()).unwrap();
    let loaded = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (store, item, seen) = (Arc::downgrade(&b), id.clone(), loaded.clone());
    let load = move || {
        let present: bool = rusqlite::Connection::open(&path).unwrap().query_row(
            "SELECT EXISTS(SELECT 1 FROM records WHERE kind='item' AND id=?1)", [&item], |r| r.get(0)).unwrap();
        if !present && !seen.swap(true, SeqCst) {
            finish_loading(&store.upgrade().unwrap(), &item, &page.id);
        }
    };
    let delete = || {
        a.archive_item(w(), id.clone()).unwrap();
        a.delete_archive_item(w(), id.clone()).unwrap();
        advance(61_000);
        assert_eq!(drain(&a, &mac, &group), 0);
    };
    if replacing {
        delete();
        let review = b.review_replica_replacement(bytes.clone(), other.clone()).unwrap();
        *other.on_read.lock().unwrap() = Some(Box::new(load));
        b.replace_replica_writer(bytes, review, other.clone()).unwrap();
        *other.on_read.lock().unwrap() = None;
    } else {
        let (c, third) = second(&dir, "c");
        let sponsor = restore_replica_group(bytes, other.clone()).unwrap();
        let (channel, proof, _, _) = pair_offer(&b, &other, &sponsor, &c, &third);
        delete();
        *other.before.lock().unwrap() = Some(Box::new(move |_, _| { load(); false }));
        channel.admit_replica(b.clone(), proof, sponsor, other.clone()).unwrap();
        *other.before.lock().unwrap() = None;
    }
    assert!(loaded.load(SeqCst));
    assert!(!tabs(&b).contains(&id));
}

#[test]
#[ignore]
fn page_loading_during_admission_keeps_the_deleted_tab_absent() { load_during_install(false); }

#[test]
#[ignore]
fn page_loading_during_replacement_keeps_the_deleted_tab_absent() { load_during_install(true); }
