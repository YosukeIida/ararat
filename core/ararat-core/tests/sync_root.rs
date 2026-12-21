use ararat_core::sync::{
    crypto::{digest, item::descriptor},
    snapshot::state::*,
    wire::*,
};
const BASE: Digest = [6; 32];

fn desc(v: u8) -> Value {
    descriptor([1; 16], [v; 16], [v; 32], false)
}
#[test]
#[ignore]
fn maximum_root() {
    use std::time::Instant;
    let ids: Vec<_> = (0u32..100000).map(|i| digest(&i.to_be_bytes())).collect();
    let original = desc(1);
    let changed = desc(2);
    let bitmap = vec![0; 12500];
    let mut expected = None;
    for _ in 0..5 {
        let mut tree = Tree::default();
        let start = Instant::now();
        for id in &ids {
            tree.set(*id, Some(&original)).unwrap();
        }
        let full = state_root(tree.root(), BASE, &bitmap);
        let elapsed = start.elapsed();
        assert_eq!(*expected.get_or_insert(full), full);
        let start = Instant::now();
        tree.set(ids[0], Some(&changed)).unwrap();
        let updated = state_root(tree.root(), BASE, &bitmap);
        let incremental = start.elapsed();
        assert_ne!(full, updated);
        verify_path(tree.root(), ids[0], Some(&changed), &tree.proof(ids[0])).unwrap();
        tree.set(ids[0], Some(&original)).unwrap();
        assert_eq!(full, state_root(tree.root(), BASE, &bitmap));
        eprintln!("full={elapsed:?} update={incremental:?} root={full:?}");
    }
}

#[test]
fn compressed_paths_match_canonical_hashes_after_insert_and_remove() {
    use ararat_core::sync::crypto::item::hash_value;
    let mut tree = Tree::default();
    let mut ids = [[0; 32], [0; 32], [128; 32], [255; 32]];
    ids[1][31] = 1;
    for i in [0, 1, 2, 3] {
        tree.set(ids[i], Some(&desc(1))).unwrap();
        for (j, id) in ids.iter().enumerate() {
            verify_path(
                tree.root(),
                *id,
                (j <= i).then_some(&desc(1)),
                &tree.proof(*id),
            )
            .unwrap();
        }
    }
    for i in [1, 3, 2] {
        tree.set(ids[i], None).unwrap();
    }
    let mut empty = hash_value("empty", &Value::Null);
    let mut expected = leaf_hash(ids[0], &desc(1)).unwrap();
    for _ in 0..256 {
        expected = hash_value("pair", &array([bytes(expected), bytes(empty)]));
        empty = hash_value("pair", &array([bytes(empty), bytes(empty)]));
    }
    assert_eq!(tree.root(), expected);
    tree.set(ids[0], None).unwrap();
    assert_eq!(tree.root(), empty);
}
