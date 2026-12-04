use ararat_ffi::*;

#[test]
fn mixed_profile_matrix_keeps_exact_command_lives_and_rejects_invalid_readiness() {
    let path = std::env::temp_dir().join(format!("matrix-review-{}.sqlite", std::process::id()));
    assert!(!path.exists());
    let store = WorkspaceStore::open(path.to_string_lossy().into_owned()).unwrap();
    let w = "matrix-review".to_string();
    store.import_arc_sidebar(w.clone(), include_str!("matrix-seed.json").into(), None, None, None, None, None).unwrap();
    let mut targets = vec![];
    for space in ["default", "named"] {
        store.show_space(w.clone(), space.into()).unwrap();
        let item = store.create_tab(w.clone(), "about:blank".into()).unwrap().selected_id.unwrap();
        targets.push((space.to_string(), item));
    }
    store.show_space_selecting(w.clone(), "default".into()).unwrap();
    for n in 3..=9 {
        let space = format!("matrix-{n}");
        store.create_space(w.clone(), space.clone(), space.clone()).unwrap();
        let item = store.create_tab(w.clone(), format!("about:blank?matrix={n}")).unwrap().selected_id.unwrap();
        targets.push((space, item));
    }
    let apply = |epoch, rev, cause, tabs, active| store.live_apply(LiveTransaction { off_the_record: false,
        epoch, rev, cause, strips: vec![LiveStrip { window: w.clone(), tabs, active }]
    }).unwrap();
    assert!(apply(1, 0, LiveCause::Engine, vec![], None).applied);
    let mut tabs = vec![];
    for (i, (space, item)) in targets.iter().enumerate() {
        // The empty epoch left every row Unloaded; the switch selects this space's last
        // selected row and that selection loads it (Unloaded -> Open).
        let switched = store.show_space_selecting(w.clone(), space.clone()).unwrap();
        assert_eq!(switched.selected_id.as_ref(), Some(item));
        assert!(switched.spaces.iter().find(|s| &s.id == space).unwrap().today.iter().any(|row| &row.id == item && !row.unloaded));
        assert_eq!(store.show_space_selecting_tab(w.clone(), space.clone(), item.clone()).unwrap().selected_id.as_ref(), Some(item));
        let cmd = store.live_open(item.clone(), "about:blank".into()).unwrap();
        assert!(cmd.id.starts_with("cmd-"));
        assert_eq!(store.live_tab(item.clone()), Some(cmd.id.clone()));
        assert_eq!(store.item_for_live(cmd.id.clone()), Some(item.clone()));
        assert!(!tabs.iter().any(|t: &LiveTab| t.live_id == cmd.id));
        let profile = if i == 1 { Profile::Named("Profile 1".into()) } else { Profile::Default };
        assert_eq!(store.item_profile(item.clone()), Some(profile.clone()));
        tabs.push(LiveTab { off_the_record: false, profile, live_id: cmd.id.clone(), item: Some(item.clone()), opener: None,
            navigated: false, url: None, title: None });
        assert!(apply(1, i as u64 + 1, LiveCause::Command(cmd.id.clone()), tabs.clone(), Some(cmd.id.clone())).applied);
        assert_eq!(store.live_tab(item.clone()), Some(cmd.id));
    }
    assert_eq!(tabs.len(), 9);
    for (space, item) in &targets {
        assert_eq!(store.show_space_selecting(w.clone(), space.clone()).unwrap().selected_id.as_ref(), Some(item));
        let live = store.live_tab(item.clone()).unwrap();
        assert!(tabs.iter().any(|t| t.item.as_ref() == Some(item) && t.live_id == live));
        assert_eq!(store.item_for_live(live), Some(item.clone()));
    }
    let (space, item) = &targets[0];
    let before = store.snapshot(w.clone());
    let mut bad = tabs.clone(); bad[1].profile = Profile::Default;
    assert!(!apply(1, 10, LiveCause::Engine, bad, None).applied);
    assert_eq!(store.snapshot(w.clone()), before);
    let activate = store.live_activate(item.clone()).unwrap();
    assert!(store.live_cancel(activate.id.clone()));
    assert!(!apply(1, 11, LiveCause::Command(activate.id), tabs.clone(), tabs.first().map(|t| t.live_id.clone())).applied);
    let missing = tabs.remove(0);
    assert!(apply(1, 12, LiveCause::Engine, tabs.clone(), None).applied);
    assert_eq!(store.live_tab(item.clone()), None);
    assert_eq!(store.item_for_live(missing.live_id), None);
    let snapshot = store.show_space_selecting(w.clone(), space.clone()).unwrap();
    assert_eq!(snapshot.selected_id.as_ref(), Some(item));
    assert!(!snapshot.spaces.iter().find(|s| &s.id == space).unwrap().today[0].unloaded);
    assert!(apply(2, 0, LiveCause::Engine, vec![], None).applied);
    for (space, item) in &targets {
        assert_eq!(store.live_tab(item.clone()), None);
        // Unloaded rows are eligible, so the switch again selects the history's row for
        // this space instead of hiding the page.
        let switched = store.show_space_selecting(w.clone(), space.clone()).unwrap();
        assert_eq!(switched.selected_id.as_ref(), Some(item));
        assert!(switched.spaces.iter().find(|s| &s.id == space).unwrap().today.iter().any(|row| &row.id == item && !row.unloaded));
    }
    store.create_space(w.clone(), "Empty".into(), "empty".into()).unwrap();
    let empty = store.show_space_selecting(w.clone(), "empty".into()).unwrap();
    assert_eq!(empty.shown_space_id.as_deref(), Some("empty"));
    assert_eq!(empty.selected_id, None);
    let before = store.snapshot(w.clone());
    assert!(store.show_space_selecting_tab(w.clone(), "empty".into(), item.clone()).is_err());
    assert_eq!(store.snapshot(w.clone()), before);
}

#[test]
fn an_unloaded_space_switch_loads_the_last_selected_row_and_an_empty_history_the_first() {
    let path = std::env::temp_dir().join(format!("matrix-review-unloaded-{}.sqlite", std::process::id()));
    assert!(!path.exists());
    let store = WorkspaceStore::open(path.to_string_lossy().into_owned()).unwrap();
    let (w, fresh) = ("unloaded-history".to_string(), "unloaded-fresh".to_string());
    store.create_space(w.clone(), "Work".into(), "work".into()).unwrap();
    let mut ids = vec![];
    for n in 1..=3 {
        ids.push(store.create_tab(w.clone(), format!("https://example.test/{n}")).unwrap().selected_id.unwrap());
    }
    // create_tab puts each new tab at the top of Today, so Today reads 3, 2, 1.
    let today = |snapshot: &WorkspaceSnapshot| -> Vec<String> {
        snapshot.spaces.iter().find(|s| s.id == "work").unwrap().today.iter().map(|row| row.id.clone()).collect()
    };
    let rows = today(&store.snapshot(w.clone()));
    assert_eq!(rows, vec![ids[2].clone(), ids[1].clone(), ids[0].clone()]);
    // Selecting 1 last makes it the history's row, not the first row.
    store.select_item(w.clone(), ids[0].clone()).unwrap();
    // The engine's first empty snapshot unloads every row (the store had no live tabs).
    assert!(store.live_apply(LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine, strips: vec![] }).unwrap().applied);
    let unloaded = store.snapshot(w.clone());
    assert_eq!(unloaded.selected_id, None);
    assert!(unloaded.spaces.iter().find(|s| s.id == "work").unwrap().today.iter().all(|row| row.unloaded));
    // The switch picks the space's last selected row and that selection loads it.
    let switched = store.show_space_selecting(w.clone(), "work".into()).unwrap();
    assert_eq!(switched.selected_id.as_ref(), Some(&ids[0]));
    let today = switched.spaces.iter().find(|s| s.id == "work").unwrap();
    let first = today.today.iter().find(|row| row.id == ids[0]).unwrap();
    assert_eq!(first.url.as_deref(), Some("https://example.test/1"));
    assert!(!first.unloaded);
    assert!(today.today.iter().filter(|row| row.id != ids[0]).all(|row| row.unloaded));
    // A second window has no history in the space, so the first eligible row wins (an
    // Unloaded one, which the switch loads) even though window w left 1 Open.
    store.create_space(fresh.clone(), "Home".into(), "home".into()).unwrap();
    let switched = store.show_space_selecting(fresh.clone(), "work".into()).unwrap();
    assert_eq!(switched.selected_id.as_ref(), Some(&ids[2]));
    let today = switched.spaces.iter().find(|s| s.id == "work").unwrap();
    let first = today.today.iter().find(|row| row.id == ids[2]).unwrap();
    assert_eq!(first.url.as_deref(), Some("https://example.test/3"));
    assert!(!first.unloaded);
}
#[test]
fn showing_the_current_space_keeps_an_empty_selection_in_a_window_that_never_left() {
    let path = std::env::temp_dir().join(format!("matrix-review-current-space-{}.sqlite", std::process::id()));
    assert!(!path.exists());
    let store = WorkspaceStore::open(path.to_string_lossy().into_owned()).unwrap();
    let window = "current-space".to_string();
    store.import_arc_sidebar(window.clone(), include_str!("matrix-seed.json").into(), None, None, None, None, None).unwrap();
    let candidate = store.create_tab(window.clone(), "about:blank?candidate".into()).unwrap().selected_id.unwrap();
    let last = store.create_tab(window.clone(), "about:blank?last".into()).unwrap().selected_id.unwrap();
    store.move_item(window.clone(), last.clone(), "pin-default".into(), 0, false).unwrap();
    assert!(store.live_apply(LiveTransaction { off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine, strips: vec![] }).unwrap().applied);
    store.select_item(window.clone(), last.clone()).unwrap();
    assert_eq!(store.show_space_selecting(window.clone(), "default".into()).unwrap().selected_id.as_ref(), Some(&last));
    assert_eq!(store.close_item(window.clone(), last).unwrap().selected_id, None);

    let same = store.show_space_selecting(window.clone(), "default".into()).unwrap();
    assert_eq!(same.shown_space_id.as_deref(), Some("default"));
    assert_eq!(same.selected_id, None);
    let space = same.spaces.iter().find(|space| space.id == "default").unwrap();
    assert!(space.today.iter().any(|row| row.id == candidate && row.unloaded));
    assert!(space.today.iter().chain(&space.pinned).chain(&space.favorites).all(|row| row.unloaded));
    assert_eq!(store.live_tab(candidate), None);
}

#[test]
fn switching_back_restores_empty_and_valid_selections_but_skips_an_archived_selection() {
    let path = std::env::temp_dir().join(format!("matrix-review-departures-{}.sqlite", std::process::id()));
    assert!(!path.exists());
    let open = || WorkspaceStore::open(path.to_string_lossy().into_owned()).unwrap();
    let store = open();
    let window = "departures".to_string();
    store.import_arc_sidebar(window.clone(), include_str!("matrix-seed.json").into(), None, None, None, None, None).unwrap();
    let today = store.create_tab(window.clone(), "about:blank?today".into()).unwrap().selected_id.unwrap();
    let pin = store.create_tab(window.clone(), "about:blank?pin".into()).unwrap().selected_id.unwrap();
    store.move_item(window.clone(), pin.clone(), "pin-default".into(), 0, false).unwrap();
    let unload = |store: &WorkspaceStore, epoch| {
        assert!(store.live_apply(LiveTransaction { off_the_record: false, epoch, rev: 0, cause: LiveCause::Engine, strips: vec![] }).unwrap().applied);
    };
    unload(&store, 1);
    store.select_item(window.clone(), pin.clone()).unwrap();
    assert_eq!(store.close_item(window.clone(), pin.clone()).unwrap().selected_id, None);
    assert_eq!(store.selected_item(window.clone()), None);
    store.show_space_selecting(window.clone(), "named".into()).unwrap();
    let other = store.create_tab(window.clone(), "about:blank?other".into()).unwrap().selected_id.unwrap();
    let target = store.create_tab(window.clone(), "about:blank?target".into()).unwrap().selected_id.unwrap();
    store.flush().unwrap();
    drop(store);

    let store = open();
    unload(&store, 1);
    assert_eq!(store.restoration_candidate(window.clone()).unwrap().id, target);
    for _ in 0..2 {
        let returned = store.show_space_selecting(window.clone(), "default".into()).unwrap();
        assert_eq!(returned.shown_space_id.as_deref(), Some("default"));
        assert_eq!(returned.selected_id, None);
        assert_eq!(store.selected_item(window.clone()), None);
        let space = returned.spaces.iter().find(|space| space.id == "default").unwrap();
        assert!(space.today.iter().any(|row| row.id == today && row.unloaded));
        assert!(space.pinned.iter().any(|row| row.id == pin && row.unloaded));
        assert!(space.today.iter().chain(&space.pinned).all(|row| row.unloaded));
    }
    assert_eq!(store.live_tab(today), None);
    assert_eq!(store.live_tab(pin), None);
    let returned = store.show_space_selecting(window.clone(), "named".into()).unwrap();
    assert_eq!(returned.selected_id.as_ref(), Some(&target));
    store.show_space_selecting(window.clone(), "default".into()).unwrap();
    store.archive_item(window.clone(), target).unwrap();
    let returned = store.show_space_selecting(window.clone(), "named".into()).unwrap();
    assert_eq!(returned.selected_id, None);
    let space = returned.spaces.iter().find(|space| space.id == "named").unwrap();
    assert!(space.today.iter().any(|row| row.id == other && row.unloaded));
    assert_eq!(store.live_tab(other), None);
}
