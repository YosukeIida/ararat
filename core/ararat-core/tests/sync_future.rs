mod sync_support;
#[path = "sync_world/replica.rs"]
mod sync_world;

use ararat_core::{
    model::{Op, Record},
    sync::wire::Key,
};
use sync_world::*;

fn assert_no_visit(w: &World, id: &str) {
    for (index, mac) in w.macs.iter().enumerate() {
        assert!(mac.workspace.items.contains_key(id));
        assert!(!mac.shared().contains_key(&Key::v1("last_selected", id)));
        assert!(
            !mac.workspace.last_selected.contains_key(id),
            "Mac {index} memory"
        );
        let db = rusqlite::Connection::open(&mac.path).unwrap();
        let found: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE kind='last_selected' AND id=?1)",
                [id],
                |r| r.get(0),
            )
            .unwrap();
        assert!(!found, "Mac {index} database");
    }
}

fn recreate_without_visit(split: bool, separately: bool) {
    let mut w = World::new(2);
    let a = w.macs[0].open_tab("https://old.test");
    let mut ids = vec![a.clone()];
    if split {
        let b = w.macs[0].open_tab("https://other.test");
        w.macs[0].edit(|x| {
            x.make_split(&b, &a, ararat_core::model::SplitSide::Right)
                .unwrap()
                .0
        });
        let root = w.macs[0].workspace.outermost_split(&a).unwrap();
        w.macs[0].open_tab("https://keep.test");
        w.macs[0].edit(|x| x.archive_item(&root).unwrap());
        w.macs[0].edit(|x| x.restore_item("w", &root).unwrap());
        ids = vec![root, a, b];
    }
    let id = &ids[0];
    w.macs[0].open_tab("https://keep2.test");
    w.converge().unwrap();
    let saved: Vec<_> = ids
        .iter()
        .map(|i| Op::Put(Record::Item(w.macs[0].workspace.items[i].clone())))
        .collect();
    for m in &w.macs {
        assert!(m.workspace.last_selected.contains_key(id));
        assert!(m.shared().contains_key(&Key::v1("last_selected", id)));
    }
    w.macs[0].edit(|x| x.archive_item(id).unwrap());
    w.macs[0].edit(|x| x.delete_archive_item(id).unwrap());
    w.send(0);
    if separately {
        w.receive(1).unwrap();
        assert!(!w.macs[1].workspace.items.contains_key(id));
    }
    w.macs[0].edit(|x| {
        for op in &saved {
            x.apply(op);
        }
        saved
    });
    w.send(0);
    w.receive(1).unwrap();
    assert_no_visit(&w, id);
    w.reopen(1);
    w.reopen(0);
    assert_no_visit(&w, id);
    assert!(!w.sync(1).unwrap());
    w.converge().unwrap();
    assert_no_visit(&w, id);
}

#[test]
fn tab_recreated_in_one_receive() {
    recreate_without_visit(false, false);
}
#[test]
fn tab_recreated_in_two_receives() {
    recreate_without_visit(false, true);
}
#[test]
fn split_recreated_in_one_receive() {
    recreate_without_visit(true, false);
}
#[test]
fn split_recreated_in_two_receives() {
    recreate_without_visit(true, true);
}
