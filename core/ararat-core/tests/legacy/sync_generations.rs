use ararat_core::{
    model::{ItemKind, Op, Record, Workspace},
    routing::{Destination, SpaceTarget},
};
use crate::sync_world::*;
fn put(w: &mut Workspace, ops: Vec<Op>) -> Vec<Op> {
    for op in &ops {
        w.apply(op);
    }
    ops
}
fn purge(w: &mut World, i: usize, t: &str) {
    w.macs[i].edit(|ws| ws.archive_item(t).unwrap());
    w.macs[i].edit(|ws| ws.delete_archive_item(t).unwrap());
}

#[test]
fn concurrent_restores_do_not_mix_names_and_urls() {
    for first in 0..2 {
        for cp in [false, true] {
            let mut w = World::new(3);
            w.macs[0].open_tab("https://other.test");
            let t = w.macs[0].open_tab("https://mine.test");
            w.settle().unwrap();
            let item = w.macs[0].workspace.items[&t].clone();
            purge(&mut w, 2, &t);
            w.settle().unwrap();
            for i in 0..2 {
                let mut it = item.clone();
                it.title = Some(format!("from {i}"));
                it.kind = ItemKind::Tab {
                    url: format!("https://r{i}.test"),
                    saved_title: None,
                };
                w.macs[i].edit(|ws| {
                    put(
                        ws,
                        vec![
                            Op::Put(Record::Item(it)),
                            Op::Put(Record::LastSelected {
                                item: t.clone(),
                                at: START,
                            }),
                        ],
                    )
                });
                w.macs[i].edit(|ws| ws.rename_tab(&t, &format!("again {i}")).unwrap());
                w.sync_with(i, Delivery::LostRequest).unwrap();
            }
            w.send(first);
            if cp {
                let st = w.macs[first].store().sync_state().unwrap();
                w.checkpoint(first, &st).unwrap();
            }
            w.converge().unwrap();
            let i = &w.macs[0].workspace.items[&t];
            let ItemKind::Tab { url, .. } = &i.kind else {
                panic!()
            };
            let winner = if url == "https://r0.test" { 0 } else { 1 };
            assert_eq!(i.title, Some(format!("again {winner}")));
        }
    }
}
#[test]
fn rename_queued_behind_creation_then_deleted_and_restored() {
    let mut w = World::new(2);
    w.macs[0].open_tab("https://other.test");
    w.settle().unwrap();
    let t = w.macs[0].open_tab("https://mine.test");
    w.macs[0].edit(|ws| ws.rename_tab(&t, "old generation").unwrap());
    w.macs[0].open_tab("https://third.test");
    assert!(w.sync(0).unwrap());
    w.receive(1).unwrap();
    let item = w.macs[1].workspace.items[&t].clone();
    purge(&mut w, 1, &t);
    w.send(1);
    w.macs[1].edit(|ws| {
        put(
            ws,
            vec![
                Op::Put(Record::Item(item)),
                Op::Put(Record::LastSelected {
                    item: t.clone(),
                    at: START,
                }),
            ],
        )
    });
    w.send(1);
    w.converge().unwrap();
    for m in &w.macs {
        eprintln!("title {:?}", m.workspace.items[&t].title);
    }
    for m in &w.macs {
        assert_eq!(m.workspace.items[&t].title, None);
    }
}
