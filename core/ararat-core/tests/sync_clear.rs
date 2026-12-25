mod sync_support;

use ararat_core::model::Profile;

#[test]
fn clearing_without_sync_removes_only_the_archived_folders_in_this_profile() {
    let path = sync_support::temporary("local-clear");
    let (store, mut ws) = ararat_core::storage::Store::open(&path).unwrap();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_space("w", "Trip", "trip").unwrap();
    ws.create_folder("empty", "Old", "trip:pinned", 0, &[]).unwrap();
    ws.set_folder_collapsed("empty", true).unwrap();
    ws.delete_space("trip").unwrap();
    store.write_confirmed(ws.to_ops()).unwrap();
    assert!(store.replica_clear_preview(ws.clone(), Some(&Profile::Named("Other".into()))).is_empty());
    let ids = store.replica_clear_preview(ws, Some(&Profile::Default));
    assert_eq!(ids, ["empty"]);
    store.confirm_clear(ids).unwrap().unwrap();
    drop(store);
    let (_, ws) = ararat_core::storage::Store::open(&path).unwrap();
    assert!(!ws.items.contains_key("empty"));
    assert!(!ws.folder_collapsed.contains_key("empty"));
}
