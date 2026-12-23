#[path = "../../ararat-core/tests/fixtures/test_folder.rs"]
mod test_folder;

use ararat_ffi::*;

fn reopen(path: &str) -> std::sync::Arc<WorkspaceStore> {
    let store = WorkspaceStore::open(path.into()).unwrap();
    assert!(store.live_apply(LiveTransaction {
        off_the_record: false, epoch: 1, rev: 0, cause: LiveCause::Engine, strips: vec![],
    }).unwrap().applied);
    store
}

fn check_empty(store: &WorkspaceStore, window: &str, space_id: &str, row_id: &str) {
    let snapshot = store.snapshot(window.into());
    assert_eq!(snapshot.shown_space_id.as_deref(), Some(space_id));
    assert_eq!(snapshot.selected_id, None);
    assert_eq!(store.selected_item(window.into()), None);
    let space = snapshot.spaces.iter().find(|space| space.id == space_id).unwrap();
    let rows = space.today.iter().chain(&space.pinned).chain(&space.favorites);
    assert!(rows.clone().any(|row| row.id == row_id));
    for row in rows {
        assert!(row.unloaded, "unexpected Open row {}", row.id);
        assert!(store.live_tab(row.id.clone()).is_none());
    }
}

fn fixture(case: &str) -> (String, std::sync::Arc<WorkspaceStore>) {
    let path = test_folder::create().join(format!("{case}.sqlite"))
        .to_string_lossy().into_owned();
    let store = reopen(&path);
    store.import_arc_sidebar("window".into(), include_str!("matrix-seed.json").into(), None, None, None, None, None).unwrap();
    store.show_space("window".into(), "default".into()).unwrap();
    (path, store)
}

#[test]
fn relaunch_after_cancelling_the_shown_selection() {
    let (path, store) = fixture("cancel-shown");
    let row = store.create_tab("window".into(), "about:blank?cancel".into()).unwrap().selected_id.unwrap();
    let command = store.live_open("window".into(), row.clone(), "about:blank?cancel".into()).unwrap();
    assert!(store.live_cancel(command.id, None));
    assert_eq!(store.snapshot("window".into()).selected_id, None);
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    assert_eq!(store.restoration_candidate("window".into()), None);
    check_empty(&store, "window", "default", &row);
}

#[test]
fn relaunch_after_cancelling_a_selection_recorded_on_departure() {
    let (path, store) = fixture("cancel-departure");
    let row = store.create_tab("window".into(), "about:blank?depart".into()).unwrap().selected_id.unwrap();
    let command = store.live_open("window".into(), row.clone(), "about:blank?depart".into()).unwrap();
    store.show_space_selecting("window".into(), "named".into()).unwrap();
    let selected = store.create_tab("window".into(), "about:blank?keep".into()).unwrap().selected_id.unwrap();
    assert!(store.live_cancel(command.id, None));
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    assert_eq!(store.restoration_candidate("window".into()).unwrap().id, selected);
    store.show_space_selecting("window".into(), "default".into()).unwrap();
    check_empty(&store, "window", "default", &row);
    assert_eq!(store.show_space_selecting("window".into(), "named".into()).unwrap().selected_id, Some(selected));
}

#[test]
fn relaunch_and_switch_to_an_unvisited_populated_space() {
    let (path, store) = fixture("unvisited");
    store.show_space("seed".into(), "named".into()).unwrap();
    let row = store.create_tab("seed".into(), "about:blank?unvisited".into()).unwrap().selected_id.unwrap();
    store.close_window("seed".into(), false).unwrap();
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    assert_eq!(store.restoration_candidate("window".into()), None);
    store.show_space_selecting("window".into(), "named".into()).unwrap();
    check_empty(&store, "window", "named", &row);
}

#[test]
fn cancelling_an_open_preserves_newer_and_other_window_selections_of_the_same_row() {
    let (path, store) = fixture("cancel-superseded");
    let url = "about:blank?reselected";
    let row = store.create_tab("window".into(), url.into()).unwrap().selected_id.unwrap();
    store.show_space_selecting("window".into(), "named".into()).unwrap();
    store.show_space_selecting("window".into(), "default".into()).unwrap();
    store.select_item("window".into(), row.clone()).unwrap();
    let first = store.live_open("window".into(), row.clone(), url.into()).unwrap();
    store.select_item("other".into(), row.clone()).unwrap();
    store.select_item("window".into(), row.clone()).unwrap();

    assert!(store.live_cancel(first.id, None));
    assert_eq!(store.restoration_candidate("window".into()).unwrap().id, row);
    assert_eq!(store.restoration_candidate("other".into()).unwrap().id, row);

    let second = store.live_open("window".into(), row.clone(), url.into()).unwrap();
    assert!(store.live_cancel(second.id, None));
    assert_eq!(store.selected_item("window".into()), None);
    assert_eq!(store.restoration_candidate("other".into()).unwrap().id, row);
    store.close_window("window".into(), true).unwrap();
    drop(store);
    let (_, workspace) = ararat_core::storage::Store::open(std::path::Path::new(&path)).unwrap();
    assert_eq!(workspace.windows["window"].departure_selections["default"], Some(row));
}

#[test]
fn passing_through_a_space_preserves_its_remembered_tab() {
    let (_, store) = fixture("pass-through");
    let url = "about:blank?remembered";
    store.show_space_selecting("window".into(), "named".into()).unwrap();
    let row = store.create_tab("window".into(), url.into()).unwrap().selected_id.unwrap();
    store.show_space_selecting("window".into(), "default".into()).unwrap();
    let snapshot = store.show_space_selecting("window".into(), "named".into()).unwrap();
    assert_eq!(snapshot.selected_id, Some(row.clone()));
    let command = store.live_open("window".into(), row.clone(), url.into()).unwrap();
    store.show_space_selecting("window".into(), "default".into()).unwrap();
    assert!(store.live_withdraw(command.id));
    assert!(store.live_tab(row.clone()).is_none());
    let snapshot = store.show_space_selecting("window".into(), "named".into()).unwrap();
    assert_eq!(snapshot.selected_id, Some(row));
}

#[test]
fn quitting_during_recovery_preserves_the_restoration_candidate() {
    let (path, store) = fixture("quit-recovery");
    let row = store.create_tab("window".into(), "about:blank?recovery".into()).unwrap().selected_id.unwrap();
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    let candidate = store.restoration_candidate("window".into()).unwrap();
    assert_eq!(candidate.id, row);
    store.select_item("window".into(), candidate.id.clone()).unwrap();
    let command = store.live_open("window".into(), candidate.id, candidate.url).unwrap();
    assert!(store.live_withdraw(command.id));
    assert!(store.live_tab(row.clone()).is_none());
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    assert_eq!(store.restoration_candidate("window".into()).map(|candidate| candidate.id), Some(row));
}

#[test]
fn quitting_before_open_completes_preserves_the_new_selection() {
    let (path, store) = fixture("quit-selected");
    let url = "about:blank?quit";
    let row = store.create_tab("window".into(), url.into()).unwrap().selected_id.unwrap();
    let command = store.live_open("window".into(), row.clone(), url.into()).unwrap();
    assert!(store.live_withdraw(command.id));
    assert!(store.live_tab(row.clone()).is_none());
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    assert_eq!(store.restoration_candidate("window".into()).map(|candidate| candidate.id), Some(row));
}

#[test]
fn failed_open_restores_the_prior_row_when_it_is_still_displayed() {
    let (_, store) = fixture("failed-with-displayed-row");
    let prior = store.create_tab("window".into(), "about:blank?prior".into()).unwrap().selected_id.unwrap();
    let url = "about:blank?failed";
    let row = store.create_tab("window".into(), url.into()).unwrap().selected_id.unwrap();
    let command = store.live_open("window".into(), row.clone(), url.into()).unwrap();

    assert!(store.live_cancel(command.id, Some(prior.clone())));
    assert!(store.live_tab(row).is_none());
    assert_eq!(store.snapshot("window".into()).selected_id, Some(prior));
}

#[test]
fn failed_open_restores_the_prior_departure() {
    let (path, store) = fixture("failed-with-prior-departure");
    let prior = store.create_tab("window".into(), "about:blank?prior".into()).unwrap().selected_id.unwrap();
    store.show_space_selecting("window".into(), "named".into()).unwrap();
    store.show_space_selecting("window".into(), "default".into()).unwrap();
    let url = "about:blank?failed";
    let row = store.create_tab("window".into(), url.into()).unwrap().selected_id.unwrap();
    let command = store.live_open("window".into(), row.clone(), url.into()).unwrap();
    store.show_space_selecting("window".into(), "named".into()).unwrap();

    assert!(store.live_apply(LiveTransaction {
        off_the_record: false, epoch: 1, rev: 1, cause: LiveCause::Command(command.id), strips: vec![],
    }).unwrap().applied);
    assert!(store.live_tab(row).is_none());
    store.close_window("window".into(), true).unwrap();
    drop(store);

    let store = reopen(&path);
    let snapshot = store.show_space_selecting("window".into(), "default".into()).unwrap();
    assert_eq!(snapshot.selected_id, Some(prior));
}
