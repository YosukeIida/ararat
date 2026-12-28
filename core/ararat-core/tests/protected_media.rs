use ararat_core::{model::Op, storage::Store, sync::records::project};
use std::fs;

#[test]
fn profile_sync_export_and_backup_leave_webkit_ownership_on_this_mac() {
    let user = tempfile::tempdir().unwrap();
    let app = user.path().join("Ararat");
    fs::create_dir(&app).unwrap();
    let id = "71e91060-3752-46b4-92eb-222a96258c84";
    let local = serde_json::json!({"ararat": {"protected_media": {(id): {
        "profile": "Default", "owner": "test.ararat",
        "root": "90a8ea69-1138-4baa-ad34-448a2cb130f0:42:13:0",
        "identity": "90a8ea69-1138-4baa-ad34-448a2cb130f0:43:14:0",
        "created": "13410000000000000", "pending": true
    }}}});
    fs::write(user.path().join("Local State"), local.to_string()).unwrap();
    let (store, workspace) = Store::open_browser(&app.join("workspace.sqlite"), false).unwrap();
    let backup = app.join("before.sqlite");
    let copy = store.sync_backup(backup.clone()).unwrap();
    let bytes = fs::read(&backup).unwrap();
    let contents = String::from_utf8_lossy(&bytes);
    for data in [workspace, copy] {
        let sync = project(&data).unwrap();
        assert!(sync.keys().any(|key| key.kind == "profile_name"));
        let exported = data.to_ops().into_iter().filter_map(|op| match op {
            Op::Put(record) => Some((record.kind().as_str(), record.id(), record.body())),
            Op::Delete(..) => None,
        }).collect::<Vec<_>>();
        assert!(exported.iter().any(|(_, name, _)| name == "Default"));
        for marker in [id, "protected_media", "90a8ea69-1138-4baa-ad34-448a2cb130f0"] {
            assert!(!format!("{exported:?}").contains(marker));
            assert!(sync.iter().all(|(key, body)| !key.id.contains(marker)
                && !String::from_utf8_lossy(body).contains(marker)));
            assert!(!contents.contains(marker));
        }
    }
}
