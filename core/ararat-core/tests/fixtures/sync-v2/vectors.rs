use crate::sync::{
    catchup::continuity::Directory,
    crypto::{digest, item::*, public_key, sign},
    snapshot::state::*,
    wire::*,
};
use std::collections::BTreeMap;

const SEED: Digest = [7; 32];
const SECRET: Digest = [8; 32];
const NOW: u64 = 1_800_000_000;
fn mutations(value: &Value, check: &mut dyn FnMut(&Value)) {
    if let Value::Array(items) = value {
        for (i, item) in items.iter().enumerate() {
            mutations(item, &mut |changed| {
                let mut copy = items.clone();
                copy[i] = changed.clone();
                check(&array(copy));
            });
        }
        let mut longer = items.clone();
        longer.push(Value::Null);
        check(&array(longer));
    } else {
        check(&match value {
            Value::Bytes(b) if !b.is_empty() => {
                let mut b = b.clone();
                b[0] ^= 1;
                bytes(b)
            }
            Value::Integer(n) => uint(u64::try_from(*n).unwrap() ^ 1),
            Value::Bool(b) => Value::Bool(!b),
            _ => uint(0),
        });
    }
}

#[test]
fn shared_vectors() {
    let key = public_key(&SEED);
    let author = digest(&key);
    let parent_seed = [31; 32];
    let parent_key = public_key(&parent_seed);
    let previous_writer = digest(&parent_key);
    let scope = array([
        uint(2),
        bytes([1; 16]),
        bytes([2; 16]),
        uint(3),
        uint(4),
        bytes([5; 32]),
    ]);
    let slot = Slot {
        scope: scope.clone(),
        author,
        incarnation: [6; 16],
        sequence: 1,
        operation: [9; 16],
        expires: NOW + 8,
    };
    for seconds in [60, 61] {
        let limited = Slot {
            expires: NOW + seconds,
            ..slot.clone()
        };
        let signed = limited.sign(&SEED).unwrap();
        assert_eq!(
            limited.ticket(&signed, [23; 16], NOW, [0; 32], 5).is_ok(),
            seconds == 60
        );
    }
    let request = slot.sign(&SEED).unwrap();
    let base = [21; 32];
    let keys = ItemKeys::new(&SECRET, [2; 16], 3);
    let mut items = BTreeMap::new();
    for (n, id) in ["tab-a", "tab-b", "tab-c", "tab-d"].into_iter().enumerate() {
        let deleted = n == 1;
        let external = keys.name("tab", id);
        let header = ItemHeader {
            author,
            operation: slot.operation,
            id: external,
            generation: [11; 16],
            version: [12 + n as u8; 16],
            deleted,
        };
        let payload = if deleted {
            array([
                bytes(header.generation),
                array([array([uint(3), bytes(author), uint(slot.sequence)])]),
            ])
        } else {
            array([text("title"), text("example")])
        };
        let plain = array([text("tab"), text(id), payload]);
        let row = keys
            .seal_with_nonce(&SEED, &header, &plain, [14 + n as u8; 24])
            .unwrap();
        assert_eq!(keys.open(&key, &header, &row).unwrap(), plain);
        mutations(&row, &mut |bad| {
            assert!(keys.open(&key, &header, bad).is_err())
        });
        let wrong = array([text("tab"), text("different"), Value::Null]);
        assert!(keys.seal(&SEED, &header, &wrong).is_err());
        assert_ne!(external, ItemKeys::new(&SECRET, [2; 16], 4).name("tab", id));
        if n == 0 {
            let too_large = array([text("tab"), text(id), bytes(vec![0; LOG_LIMIT - 3072 - 32])]);
            assert!(keys.seal(&SEED, &header, &too_large).is_err());
        }
        let fresh = keys.seal(&SEED, &header, &plain).unwrap();
        assert_ne!(row, fresh);
        assert_eq!(keys.open(&key, &header, &fresh).unwrap(), plain);
        items.insert(external, (header, row));
    }
    let mut old = BTreeMap::new();
    let mut new = BTreeMap::new();
    let mut reads = vec![];
    let mut writes = vec![];
    let mut rows = vec![];
    let mut vectors = BTreeMap::new();
    let mut record = |name, value: &Value| {
        vectors.insert(name, hex(&encode(value)));
    };
    for (id, (header, row)) in &items {
        let desc = header.descriptor(row);
        let (name, previous, index) = match header.version[0] {
            12 => ("item", Value::Null, None),
            13 => (
                "tombstone",
                descriptor(header.generation, [20; 16], [22; 32], false),
                Some(0),
            ),
            14 => (
                "update",
                descriptor(header.generation, [24; 16], [25; 32], false),
                None,
            ),
            15 => (
                "restore",
                descriptor([26; 16], [27; 16], [28; 32], true),
                Some(1),
            ),
            _ => unreachable!(),
        };
        record(name, row);
        if !previous.is_null() && name != "restore" {
            old.insert(*id, previous.clone());
        }
        if !header.deleted {
            new.insert(*id, desc.clone());
        }
        let ordinal = index.map_or(Value::Null, |i| {
            array([
                bytes(base),
                uint(i),
                bytes(entry_hash(*id, &previous).unwrap()),
            ])
        });
        reads.push(array([bytes(id), previous, ordinal]));
        writes.push(array([bytes(id), desc]));
        rows.push(row.clone());
    }
    let id = keys.name("tab", "tab-a");
    let desc = &new[&id];
    let leaf = leaf(id, desc).unwrap();
    let both = BTreeMap::from([
        (id, desc.clone()),
        (
            keys.name("tab", "tab-b"),
            old[&keys.name("tab", "tab-b")].clone(),
        ),
    ]);
    let mut tree = Tree::default();
    for (k, v) in &both {
        tree.set(*k, Some(v)).unwrap();
    }
    let path = tree.proof(id);
    verify_path(tree.root(), id, Some(desc), &path).unwrap();
    mutations(&path, &mut |bad| {
        assert!(verify_path(tree.root(), id, Some(desc), bad).is_err())
    });
    mutations(&leaf, &mut |bad| {
        assert!(verify_leaf(leaf_hash(id, desc).unwrap(), bad).is_err())
    });
    record("path", &path);
    record("both", &bytes(tree.root()));
    record("leaf", &leaf);
    record("leafHash", &bytes(leaf_hash(id, desc).unwrap()));
    tree.set(id, None).unwrap();
    verify_path(tree.root(), id, None, &tree.proof(id)).unwrap();
    let mut tree = Tree::default();
    for (k, v) in &old {
        tree.set(*k, Some(v)).unwrap();
    }
    let dependencies = array([array([
        bytes(previous_writer),
        bytes([32; 16]),
        uint(2),
        bytes([33; 32]),
    ])]);
    let anchor = Manifest {
        scope: scope.clone(),
        revision: 4,
        positions: dependencies.clone(),
        root: state_root(tree.root(), base, &[0]),
        transition: [33; 32],
        parent: Some([35; 32]),
        signer: previous_writer,
    };
    let parent = anchor.sign(&parent_seed).unwrap();
    anchor.verify(&parent_key, &parent).unwrap();
    let prev = hash_value("manifest", &parent);
    assert!(slot.ticket(&request, [23; 16], NOW, prev, 1).is_err());
    let ticket = slot.ticket(&request, [23; 16], NOW, prev, 5).unwrap();
    assert!(
        slot.check(&key, &ticket, &ticket, NOW - 1, prev, 5)
            .is_err()
    );
    slot.check(&key, &ticket, &ticket, NOW + 4, prev, 5)
        .unwrap();
    assert!(
        slot.check(&key, &ticket, &ticket, NOW + 5, prev, 5)
            .is_err()
    );
    mutations(&ticket, &mut |bad| {
        assert!(slot.check(&key, &ticket, bad, NOW, prev, 5).is_err())
    });
    let mut expired = ticket.clone();
    *at(&mut expired, 3) = uint(NOW + 6);
    assert!(slot.check(&key, &expired, &expired, NOW, prev, 5).is_err());
    let reads = array(reads);
    let batch = Batch {
        archive_start: None,
        ticket: ticket.clone(),
        clock: Clock {
            millis: NOW * 1000,
            counter: 2,
            device: author,
        },
        floor: 1,
        dependencies,
        reads: reads.clone(),
        writes: array(writes),
    };
    check_preconditions(&batch);
    let signed = batch.sign(&SEED).unwrap();
    batch.verify(&key, &signed, &rows).unwrap();
    for (extra, accepted) in [(0, true), (1, false)] {
        let mut value = tuple::<2>(&signed).unwrap()[0].clone();
        *at(at(&mut value, 1), 0) = uint((NOW + 300) * 1000 + extra);
        let raw = encode(&resign("batch", value));
        assert_eq!(Batch::from_signed(&key, &raw).is_ok(), accepted);
    }
    mutations(&signed, &mut |bad| {
        assert!(batch.verify(&key, bad, &rows).is_err())
    });
    let mut duplicate = batch.clone();
    duplicate.writes = array(vec![batch.writes.as_array().unwrap()[0].clone(); 2]);
    assert!(duplicate.sign(&SEED).is_err());
    let deleted = keys.name("tab", "tab-b");
    tree.set(deleted, None).unwrap();
    for (k, v) in &new {
        tree.set(*k, Some(v)).unwrap();
    }
    let absent = tree.proof(deleted);
    verify_path(tree.root(), deleted, None, &absent).unwrap();
    mutations(&absent, &mut |bad| {
        assert!(verify_path(tree.root(), deleted, None, bad).is_err())
    });
    record("absentId", &bytes(deleted));
    record("absence", &absent);
    let root = state_root(tree.root(), base, &[192]);
    let transition = hash_value("batch", &signed);
    let mut positions = list(&batch.dependencies).unwrap().to_vec();
    positions.push(array([
        bytes(author),
        bytes(slot.incarnation),
        uint(1),
        bytes(transition),
    ]));
    positions.sort_by_key(encode);
    let manifest = Manifest {
        revision: 5,
        positions: array(positions),
        root,
        transition,
        parent: Some(prev),
        scope: scope.clone(),
        signer: author,
    };
    let head = manifest.sign(&SEED).unwrap();
    let proof = manifest.proof(&SEED, &batch, signed.clone()).unwrap();
    let commit = array([proof.clone(), array(rows.clone())]);
    let parsed_batch = Batch::from_signed(&key, &encode(&signed)).unwrap();
    let parsed_head = Manifest::from_signed(&key, &encode(&head)).unwrap();
    parsed_head
        .verify_commit(&key, &parsed_batch, &encode(&commit))
        .unwrap();
    mutations(&commit, &mut |bad| {
        assert!(manifest.verify_commit(&key, &batch, &encode(bad)).is_err())
    });
    record(
        "requestDigest",
        &bytes(request_digest(&encode(&commit)).unwrap()),
    );
    check_manifest(&manifest, &batch, &signed, &head);
    check_rows(&batch, &signed, &rows, &manifest);

    manifest
        .verify_commit(&key, &batch, &encode(&commit))
        .unwrap();
    mutations(&parent, &mut |bad| {
        assert!(anchor.verify(&parent_key, bad).is_err())
    });
    manifest.verify_proof(&key, &batch, &proof).unwrap();
    mutations(&proof, &mut |bad| {
        assert!(manifest.verify_proof(&key, &batch, bad).is_err())
    });
    let mut retired_slot = slot.clone();
    *at(&mut retired_slot.scope, 4) = uint(5);
    *at(&mut retired_slot.scope, 5) = bytes([36; 32]);
    let replacement = Manifest {
        scope: retired_slot.scope.clone(),
        revision: 5,
        parent: Some(prev),
        transition: [36; 32],
        signer: author,
        ..anchor.clone()
    };
    let retired_parent = replacement.sign(&SEED).unwrap();
    let retired_hash = hash_value("manifest", &retired_parent);
    let mut retired_batch = batch.clone();
    retired_batch.ticket = retired_slot
        .ticket(
            &retired_slot.sign(&SEED).unwrap(),
            [24; 16],
            NOW,
            retired_hash,
            6,
        )
        .unwrap();
    let retired_signed = retired_batch.sign(&SEED).unwrap();
    let mut retired_head = with_transition(&manifest, hash_value("batch", &retired_signed));
    retired_head.scope = retired_slot.scope.clone();
    retired_head.revision = 6;
    retired_head.parent = Some(retired_hash);
    let retired_proof = retired_head
        .proof(&SEED, &retired_batch, retired_signed)
        .unwrap();
    record("retiredParent", &retired_parent);
    record(
        "retiredCommit",
        &array([retired_proof, array(rows.clone())]),
    );
    let root_input = array([
        bytes(tree.root()),
        bytes(base),
        bytes(hash_value("bitmap", &bytes([192]))),
    ]);
    mutations(&root_input, &mut |bad| {
        let wrong = Manifest {
            root: hash_value("root", bad),
            ..manifest.clone()
        };
        let proof = array([signed.clone(), wrong.sign(&SEED).unwrap()]);
        assert!(manifest.verify_proof(&key, &batch, &proof).is_err());
    });
    for (name, value) in [
        ("key", bytes(key)),
        ("scope", scope),
        ("slot", request),
        ("ticket", ticket),
        ("reads", reads),
        ("batch", signed),
        ("pageStart", array([text("start")])),
        (
            "pageStartResponse",
            array([
                head.clone(),
                array([uint(anchor.revision), parent.clone()]),
                bytes(base),
                bytes([192]),
            ]),
        ),
        (
            "pageStartCollected",
            array([
                head.clone(),
                array([uint(manifest.revision), head.clone()]),
                bytes(base),
                bytes([192]),
            ]),
        ),
        ("parent", parent),
        ("parentKey", bytes(parent_key)),
        ("parentDevice", bytes(previous_writer)),
        ("parentHash", bytes(prev)),
        ("manifest", head),
        ("transition", bytes(transition)),
        ("proof", proof.clone()),
        ("rootInput", root_input),
        ("root", bytes(root)),
        ("commit", commit),
    ] {
        record(name, &value);
    }
    rotation_vectors(&mut record);
    crate::sync::replica::rotation::tests::base_vector(&mut record);
    let json = serde_json::to_string_pretty(&vectors).unwrap() + "\n";
    let path = "tests/fixtures/sync-v2/vectors.json";
    if std::env::var_os("UPDATE_SYNC_V2").is_some() {
        std::fs::write(path, &json).unwrap();
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), json);
}

fn rotation_index(entries: &Value) -> Value {
    let directory = hash_value("directory", entries);
    let chunks = [vec![8; 42], vec![7; 12], encode(entries)];
    array([
        bytes([17; 16]),
        uint(1),
        bytes(directory),
        uint(1),
        uint(1),
        array([]),
        array(chunks.iter().enumerate().map(|(n, data)| {
            array([
                uint(n as u64),
                uint(data.len() as u64),
                bytes(hash_value("chunk", &bytes(data))),
            ])
        })),
    ])
}

fn rotation_vectors(record: &mut dyn FnMut(&'static str, &Value)) {
    let seed = [45; 32];
    let id = [3; 32];
    let desc = descriptor([4; 16], [5; 16], [6; 32], false);
    let entries = array([array([bytes(id), desc.clone(), Value::Null])]);
    let index = rotation_index(&entries);
    let directory = tuple::<7>(&index).unwrap()[2].clone();
    let base = hash_value("index", &index);
    let old_tip =
        unhex("b77260ba928a5b315b105170a9f449aef3c3f63c6e3e36987006c447e6bf140c").unwrap();
    let tip = unhex("baeabccf41fd5607bf1031d1f4bf9f219a1c6d6240c7adbbde51d51a80986804").unwrap();
    let scope = |n, roster: Digest| {
        array([
            uint(2),
            bytes([43; 16]),
            bytes([42; 16]),
            uint(n),
            uint(n),
            bytes(roster),
        ])
    };
    let old = Manifest {
        scope: scope(1, old_tip),
        revision: 1,
        positions: array([]),
        root: [37; 32],
        transition: old_tip,
        parent: None,
        signer: digest(&public_key(&seed)),
    };
    let parent = hash_value("manifest", &old.sign(&seed).unwrap());
    let mut tree = Tree::default();
    tree.set(id, Some(&desc)).unwrap();
    let next = Manifest {
        scope: scope(2, tip),
        revision: 2,
        root: state_root(tree.root(), base, &[0]),
        transition: tip,
        parent: Some(parent),
        ..old.clone()
    };
    let manifest = next.sign(&seed).unwrap();
    let link = array([
        bytes(parent),
        bytes(hash_value("manifest", &manifest)),
        bytes(old.root),
        bytes(next.root),
        bytes(tip),
        bytes(base),
        directory,
    ]);
    record("rotationEntries", &entries);
    record("rotationIndex", &index);
    record("rotationBase", &bytes(base));
    record("rotationManifest", &manifest);
    record("rotationLink", &link);
    record(
        "rotationSignature",
        &bytes(sign(&seed, &statement("rotation", &link))),
    );
}

#[test]
fn rotation_directory_digest_is_independent_of_base() {
    let mut directory = Directory {
        base: [0; 32],
        entries: vec![([3; 32], descriptor([4; 16], [5; 16], [6; 32], false), None)],
    };
    let (id, desc, _) = &directory.entries[0];
    let entries = array([array([bytes(id), desc.clone(), Value::Null])]);
    let index = rotation_index(&entries);
    directory.base = hash_value("index", &index);
    assert_eq!(
        bytes(directory.digest().unwrap()),
        tuple::<7>(&index).unwrap()[2]
    );
}

fn at(value: &mut Value, i: usize) -> &mut Value {
    &mut value.as_array_mut().unwrap()[i]
}

fn check_preconditions(batch: &Batch) {
    let mut invalid = batch.clone();
    invalid.clock.device = [0; 32];
    assert!(invalid.sign(&SEED).is_err());
    let mut invalid = batch.clone();
    invalid.clock.millis = (NOW + 300) * 1000 + 1;
    assert!(invalid.sign(&SEED).is_err());
    let mut invalid = batch.clone();
    invalid.floor = 5;
    assert!(invalid.sign(&SEED).is_err());
    for (i, read) in list(&batch.reads).unwrap().iter().enumerate() {
        let [_, old, base] = tuple(read).unwrap();
        if old.is_null() {
            let mut missing = batch.clone();
            missing.reads.as_array_mut().unwrap().remove(i);
            assert!(missing.sign(&SEED).is_err());
            let mut absent = batch.clone();
            *at(at(at(&mut absent.writes, i), 1), 3) = Value::Bool(true);
            assert!(absent.sign(&SEED).is_err());
            continue;
        }
        let [g, v, _, deleted] = tuple(old).unwrap();
        let wrong = if *deleted == Value::Bool(true) {
            g.clone()
        } else {
            bytes([99; 16])
        };
        for (field, value) in [(0, wrong), (1, v.clone())] {
            let mut invalid = batch.clone();
            *at(at(at(&mut invalid.writes, i), 1), field) = value;
            assert!(invalid.sign(&SEED).is_err());
        }
        if base.is_null() {
            continue;
        }
        let mut invalid = batch.clone();
        *at(at(at(&mut invalid.reads, i), 2), 2) = bytes([0; 32]);
        assert!(invalid.sign(&SEED).is_err());
        let mut invalid = batch.clone();
        *at(at(at(&mut invalid.reads, i), 1), 3) = Value::Bool(!deleted.as_bool().unwrap());
        assert!(invalid.sign(&SEED).is_err());
        let mut outside = batch.clone();
        *at(at(at(&mut outside.reads, i), 2), 1) = uint(100000);
        assert!(outside.sign(&SEED).is_err());
        if *deleted == Value::Bool(true) {
            let mut again = batch.clone();
            let next = at(at(&mut again.writes, i), 1);
            *at(next, 3) = Value::Bool(true);
            assert!(again.sign(&SEED).is_err());
            *at(at(at(&mut again.writes, i), 1), 0) = g.clone();
            again.sign(&SEED).unwrap();
            let mut invalid = batch.clone();
            *at(at(at(&mut invalid.reads, i), 2), 1) = uint(0);
            assert!(invalid.sign(&SEED).is_err());
        }
    }
    let mut many = batch.clone();
    let extra = (0..2045u32).map(|n| {
        let mut id = [0; 32];
        id[28..].copy_from_slice(&n.to_be_bytes());
        array([bytes(id), Value::Null, Value::Null])
    });
    many.reads = array(extra.chain(list(&batch.reads).unwrap().iter().cloned()));
    assert!(many.sign(&SEED).is_err());
    many.reads.as_array_mut().unwrap().remove(0);
    many.sign(&SEED).unwrap();
}

fn resign(domain: &str, value: Value) -> Value {
    let sig = sign(&SEED, &statement(domain, &value));
    array([value, bytes(sig)])
}

fn check_manifest(manifest: &Manifest, batch: &Batch, signed: &Value, head: &Value) {
    let key = public_key(&SEED);
    let original = &tuple::<2>(head).unwrap()[0];
    let mut wrong_scope = manifest.scope.clone();
    *at(&mut wrong_scope, 1) = bytes([99; 16]);
    let mut wrong_positions = manifest.positions.clone();
    let writer = wrong_positions
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|p| tuple::<4>(p).unwrap()[0] == bytes(manifest.signer))
        .unwrap();
    *at(writer, 2) = uint(2);
    for (i, wrong) in [
        wrong_scope,
        uint(6),
        wrong_positions,
        bytes([98; 32]),
        bytes([97; 32]),
        bytes([96; 32]),
        bytes([95; 32]),
    ]
    .into_iter()
    .enumerate()
    {
        let mut value = original.clone();
        *at(&mut value, i) = wrong;
        let changed = resign("manifest", value);
        let proof = array([signed.clone(), changed.clone()]);
        assert!(manifest.verify_proof(&key, batch, &proof).is_err());
        let parsed = Manifest::from_signed(&key, &encode(&changed));
        if i == 6 {
            assert!(parsed.is_err());
        } else if i != 3 {
            assert!(parsed.unwrap().verify_proof(&key, batch, &proof).is_err());
        }
    }
    let inconsistent = with_transition(manifest, [97; 32]);
    let proof = array([signed.clone(), inconsistent.sign(&SEED).unwrap()]);
    assert!(inconsistent.verify_proof(&key, batch, &proof).is_err());
    let mut reversed = manifest.positions.clone();
    reversed.as_array_mut().unwrap().reverse();
    let positions_for = |n: u32| {
        array((0..n).map(|i| {
            let mut id = [0; 32];
            id[28..].copy_from_slice(&i.to_be_bytes());
            array([bytes(id), bytes([1; 16]), uint(1), bytes([2; 32])])
        }))
    };
    let mut observed = batch.clone();
    observed.dependencies = positions_for(512);
    observed.sign(&SEED).unwrap();
    observed.dependencies = positions_for(513);
    assert!(observed.sign(&SEED).is_err());
    let mut full = manifest.clone();
    full.positions = positions_for(512);
    full.sign(&SEED).unwrap();
    for positions in [reversed, positions_for(513)] {
        let mut value = original.clone();
        *at(&mut value, 2) = positions;
        assert!(Manifest::from_signed(&key, &encode(&resign("manifest", value))).is_err());
    }
}

fn check_rows(batch: &Batch, signed: &Value, rows: &[Value], manifest: &Manifest) {
    let key = public_key(&SEED);
    for mode in ["aad", "length", "signature", "content", "raw", "item"] {
        let mut bodies = rows.to_vec();
        let mut changed = batch.clone();
        if mode == "item" {
            bodies.truncate(1);
            changed.writes.as_array_mut().unwrap().truncate(1);
        }
        for i in 0..if mode == "raw" { 2 } else { 1 } {
            let mut body = tuple::<2>(&rows[i]).unwrap()[0].clone();
            match mode {
                "aad" => *at(at(&mut body, 0), 4) = bytes([55; 16]),
                "length" => *at(&mut body, 2) = bytes([0; 16]),
                "item" => *at(&mut body, 2) = bytes(vec![0; ITEM_LIMIT + 16]),
                "raw" => *at(&mut body, 2) = bytes(vec![0; LOG_LIMIT / 2 + 16]),
                _ => {}
            }
            let mut sig = sign(
                &SEED,
                &statement("item", &bytes(hash_value("ciphertext", &body))),
            );
            if mode == "signature" {
                sig[0] ^= 1;
            }
            bodies[i] = array([body, bytes(sig)]);
            let hash = if mode == "content" {
                [0; 32]
            } else {
                hash_value("row", &bodies[i])
            };
            *at(at(at(&mut changed.writes, i), 1), 2) = bytes(hash);
        }
        let envelope = changed.sign(&SEED).unwrap();
        assert!(changed.verify(&key, &envelope, &bodies).is_err(), "{mode}");
        let current = with_transition(manifest, hash_value("batch", &envelope));
        let proof = current.proof(&SEED, &changed, envelope).unwrap();
        let raw = encode(&array([proof, array(bodies)]));
        assert_eq!(raw.len() > LOG_LIMIT, mode == "raw");
        assert!(
            current.verify_commit(&key, &changed, &raw).is_err(),
            "{mode}"
        );
    }
    assert!(batch.verify(&key, signed, &rows[1..]).is_err());
}

fn with_transition(manifest: &Manifest, transition: Digest) -> Manifest {
    let mut current = manifest.clone();
    current.transition = transition;
    for entry in current.positions.as_array_mut().unwrap() {
        if tuple::<4>(entry).unwrap()[0] == bytes(current.signer) {
            *at(entry, 3) = bytes(current.transition);
        }
    }
    current
}
