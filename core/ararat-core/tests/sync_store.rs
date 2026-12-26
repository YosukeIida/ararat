mod sync_support;

use ararat_core::{
    model::{Op, ProfileName, Record, Workspace},
    storage::Store,
    sync::{
        records::{self, Body},
        wire::{Key, unhex},
    },
};
use sync_support::local_state::{LocalState, Mac, NOW};
use sync_support::*;

#[test]
fn profile_registration_projects_a_logical_id_and_does_not_serialize_local_directory() {
    let (store, mut workspace) = reopen(&temporary("profile"));
    let ops = vec![
        Op::Put(Record::ProfileName {
            directory: "A directory with a private name".into(),
            value: ProfileName {
                name: "Personal".into(),
                user_renamed: true,
            },
        }),
        Op::Put(Record::ProfileBinding {
            directory: "A directory with a private name".into(),
            profile_id: PROFILE,
        }),
    ];
    store.write_confirmed(ops.clone()).unwrap();
    for op in &ops {
        workspace.apply(op);
    }
    let projection = records::project(&workspace).unwrap();
    let (key, body) = projection.first_key_value().unwrap();
    assert_eq!(key.kind, "profile_name");
    assert_eq!(unhex::<16>(&key.id).unwrap(), PROFILE.0);
    assert!(matches!(
        records::parse(&Key::v1("profile_name", &key.id), body).unwrap(),
        Some(Body::ProfileName(_))
    ));
    assert!(!std::str::from_utf8(body).unwrap().contains("private"));
    assert!(!store.replica_active());
}

#[test]
fn private_edits_never_project_and_have_no_sync_store() {
    let mut private = Workspace::private(Default::default());
    private
        .create_tab("private", "https://example.test/private")
        .unwrap();
    assert!(records::project(&private).unwrap().is_empty());
    let private_store = Store::private();
    assert!(!private_store.replica_active());
    assert!(private_store.replica_local().is_err());
}

#[test]
fn member_sends_split_archived_in_a_deleted_folder() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (origin, peer) = (Mac::new(A), Mac::new(B));
    origin.edit(|ws| ws.bind_profile("Default", PROFILE).into_iter().collect());
    let (mut split, mut a, mut b) = (String::new(), String::new(), String::new());
    origin.edit(|ws| {
        let mut ops = ws.create_space("w", "Personal", "space").unwrap();
        ops.extend(ws.create_tab("w", "https://example.test/a").unwrap());
        a = ws.selected("w").unwrap().to_owned();
        ops.extend(ws.create_tab("w", "https://example.test/b").unwrap());
        b = ws.selected("w").unwrap().to_owned();
        let (changes, change) = ws
            .make_split(&a, &b, ararat_core::model::SplitSide::Right)
            .unwrap();
        ops.extend(changes);
        split = change.split;
        let pinned = ws.spaces[0].pinned.clone();
        ops.extend(
            ws.create_folder("folder", "Folder", &pinned, 0, &[])
                .unwrap(),
        );
        ops.extend(ws.move_item(&split, "folder", 0, false).unwrap());
        ops.extend(ws.delete_folder("folder").unwrap());
        ops
    });
    origin.sync(&relay, NOW);
    peer.sync(&relay, NOW + 1);
    let mut remote = peer.view();
    assert!(remote.is_archived(&split));
    remote.restore_item("w", &split).unwrap();
    for pane in [a, b] {
        assert!(!remote.is_archived(&pane));
        assert_eq!(remote.items[&pane].membership.parent.as_ref(), Some(&split));
    }
}

#[test]
fn member_creates_and_deletes_space_with_a_plain_tab_in_one_write() {
    let relay = LocalState::default();
    relay.restarts.set(1);
    let (origin, peer) = (Mac::new(A), Mac::new(B));
    origin.edit(|ws| ws.bind_profile("Default", PROFILE).into_iter().collect());
    let mut tab = String::new();
    origin.edit(|ws| {
        let mut ops = ws.create_space("w", "Personal", "home").unwrap();
        ops.extend(ws.create_space("w", "Other", "other").unwrap());
        ops.extend(ws.create_tab("w", "https://example.test/a").unwrap());
        tab = ws.selected("w").unwrap().to_owned();
        ops.extend(ws.delete_space("other").unwrap());
        ops
    });
    origin.sync(&relay, NOW);
    peer.sync(&relay, NOW + 1);
    assert!(peer.view().is_archived(&tab));
}
