use ararat_core::sync;
#[path = "fixtures/rotation.rs"]
mod rotation_fixture;
mod sync_support;
use ararat_core::sync::{
    catchup::continuity::*,
    crypto::{
        digest,
        item::{descriptor, hash_value},
        public_key,
    },
    pins::StatePin,
    snapshot::state::*,
    wire::*,
};
use rusqlite::Connection;
use std::collections::BTreeMap;
use sync_support::MemoryPins;

const SEED: Digest = [3; 32];
const OTHER: Digest = [4; 32];
const ID: Digest = [5; 32];
const BASE: Digest = [6; 32];

fn desc(v: u8) -> Value {
    descriptor([1; 16], [v; 16], [v; 32], false)
}
fn scope() -> Value {
    array([
        uint(2),
        bytes([1; 16]),
        bytes([2; 16]),
        uint(1),
        uint(1),
        bytes([3; 32]),
    ])
}
fn position(seed: Digest, seq: u64, hash: Digest) -> Value {
    array([
        bytes(digest(&public_key(&seed))),
        bytes([seed[0]; 16]),
        uint(seq),
        bytes(hash),
    ])
}
fn root(value: &Value) -> Digest {
    let mut tree = Tree::default();
    tree.set(ID, Some(value)).unwrap();
    state_root(tree.root(), BASE, &[0x80])
}
fn start() -> (StatePin, Directory, Map) {
    let directory = Directory {
        base: BASE,
        entries: vec![(ID, desc(1), None)],
    };
    let map = Map {
        items: BTreeMap::from([(ID, desc(1))]),
        bitmap: vec![0],
    };
    (
        StatePin::from_trusted(&anchor(), members(), &directory, author(SEED)).unwrap(),
        directory,
        map,
    )
}

fn anchor() -> Vec<u8> {
    let mut tree = Tree::default();
    tree.set(ID, Some(&desc(1))).unwrap();
    let anchor = Manifest {
        scope: scope(),
        revision: 2,
        positions: array([position(OTHER, 1, [7; 32])]),
        root: state_root(tree.root(), BASE, &[0]),
        transition: [7; 32],
        parent: Some([8; 32]),
        signer: digest(&public_key(&OTHER)),
    };
    encode(&anchor.sign(&OTHER).unwrap())
}

fn members() -> Vec<(Device, Group)> {
    [SEED, OTHER].map(|s| (public_key(&s), [s[0]; 16])).to_vec()
}
fn author(seed: Digest) -> Device {
    digest(&public_key(&seed))
}
fn at_pin(pin: &StatePin) -> HeadCut {
    HeadCut {
        revision: 2,
        hash: pin.hash(),
        floor: 1,
    }
}
fn base_read(old: &Value) -> Value {
    array([bytes(BASE), uint(0), bytes(entry_hash(ID, old).unwrap())])
}

fn change(
    parent: Digest,
    seq: u64,
    v: u8,
    edit: impl FnOnce(&mut Batch, &mut Manifest),
) -> Vec<u8> {
    let author = digest(&public_key(&SEED));
    let slot = Slot {
        scope: scope(),
        author,
        incarnation: [3; 16],
        sequence: seq,
        operation: [v; 16],
        expires: 102,
    };
    let ticket = slot
        .ticket(&slot.sign(&SEED).unwrap(), [2; 16], 100, parent, seq + 2)
        .unwrap();
    let old = desc(seq as u8);
    let ordinal = if seq == 1 {
        array([bytes(BASE), uint(0), bytes(entry_hash(ID, &old).unwrap())])
    } else {
        Value::Null
    };
    let mut batch = Batch {
        archive_start: None,
        ticket,
        clock: Clock {
            millis: 100000,
            counter: 1,
            device: author,
        },
        floor: 1,
        dependencies: array([position(OTHER, 1, [7; 32])]),
        reads: array([array([bytes(ID), old, ordinal])]),
        writes: array([array([bytes(ID), desc(v)])]),
    };
    let mut manifest = Manifest {
        scope: scope(),
        revision: seq + 2,
        positions: array([]),
        root: root(&desc(v)),
        transition: [0; 32],
        parent: Some(parent),
        signer: author,
    };
    edit(&mut batch, &mut manifest);
    sign_batch(SEED, seq, batch, manifest, position(OTHER, 1, [7; 32]))
}
fn sign_batch(
    seed: Digest,
    seq: u64,
    batch: Batch,
    mut manifest: Manifest,
    other: Value,
) -> Vec<u8> {
    let signed = batch.sign(&seed).unwrap();
    manifest.transition = hash_value("batch", &signed);
    let mut positions = vec![position(seed, seq, manifest.transition), other];
    if !manifest.positions.as_array().unwrap().is_empty() {
        positions[1] = manifest.positions.clone();
    }
    positions.sort_by_key(|p| encode(p));
    manifest.positions = array(positions);
    encode(&manifest.proof(&seed, &batch, signed).unwrap())
}
fn head(raw: &[u8]) -> Digest {
    hash_value(
        "manifest",
        &decode(raw, LOG_LIMIT).unwrap().as_array().unwrap()[1],
    )
}
fn latest(v: u8) -> Map {
    Map {
        items: BTreeMap::from([(ID, desc(v))]),
        bitmap: vec![128],
    }
}

#[test]
fn rebuilds_missing_map_and_checks_every_signed_step() {
    let (pin, dir, map) = start();
    let a = change(pin.hash(), 1, 2, |_, _| {});
    let b = change(head(&a), 2, 3, |_, _| {});
    let target = HeadCut {
        revision: 4,
        hash: head(&b),
        floor: 2,
    };
    let proofs = [a, b];
    let run = |source| verify(&pin, &dir, source, &proofs, target);
    let installed = run(Source::Pinned(map)).unwrap();
    assert_eq!(installed.map(), &latest(3));
    assert_eq!(
        run(Source::Current(latest(3))).unwrap().pin.hash(),
        target.hash
    );
    for mut bad in [latest(3), latest(3), latest(4), latest(3)]
        .into_iter()
        .enumerate()
    {
        match bad.0 {
            0 => bad.1.items.clear(),
            1 => {
                bad.1.items.insert([99; 32], desc(9));
            }
            3 => bad.1.bitmap[0] = 0,
            _ => {}
        }
        assert!(run(Source::Current(bad.1)).is_err());
    }
    assert!(verify(&pin, &dir, Source::Current(latest(3)), &proofs[1..], target).is_err());
    assert!(
        verify(
            &pin,
            &dir,
            Source::Current(latest(3)),
            &proofs,
            HeadCut { floor: 3, ..target }
        )
        .is_err()
    );
    assert!(
        verify(
            &installed.pin,
            &dir,
            Source::Cached(&installed.cache),
            &[],
            HeadCut {
                revision: 2,
                hash: pin.hash(),
                floor: 1
            }
        )
        .is_err()
    );
}

#[test]
fn rejects_signed_fork_wrong_root_read_dependency_and_other_writer() {
    let (pin, dir, map) = start();
    let a = change(pin.hash(), 1, 2, |_, _| {});
    let fork = change(pin.hash(), 1, 3, |_, _| {});
    let target = HeadCut {
        revision: 3,
        hash: head(&a),
        floor: 1,
    };
    let run = |proof: Vec<u8>, h| {
        verify(
            &pin,
            &dir,
            Source::Pinned(map.clone()),
            &[proof],
            HeadCut { hash: h, ..target },
        )
    };
    let accepted = run(a.clone(), target.hash).unwrap();
    assert!(run(fork.clone(), head(&fork)).is_ok());
    assert!(run(fork.clone(), target.hash).is_err());
    assert!(
        verify(
            &accepted.pin,
            &dir,
            Source::Cached(&accepted.cache),
            &[],
            HeadCut {
                hash: head(&fork),
                ..target
            }
        )
        .is_err()
    );
    for bad in [
        change(pin.hash(), 1, 2, |_, m| m.root = [0; 32]),
        change(pin.hash(), 1, 2, |_, m| {
            m.positions = position(OTHER, 1, [0; 32])
        }),
        change(pin.hash(), 1, 2, |b, _| {
            b.dependencies = array([position(OTHER, 1, [0; 32])])
        }),
        change(pin.hash(), 1, 2, |b, _| {
            b.reads = array([array([bytes(ID), desc(9), Value::Null])])
        }),
        change([0; 32], 1, 2, |_, _| {}),
    ] {
        assert!(run(bad.clone(), head(&bad)).is_err());
    }
    let mut corrupt = a;
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(run(corrupt.clone(), head(&corrupt)).is_err());
}

#[test]
fn advancing_generation_fences_restored_sqlite_even_at_same_revision() {
    let (pin, _, _) = start();
    let storage = MemoryPins::default();
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("db");
    let mut db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE sync_anchor(only_row INTEGER PRIMARY KEY,pins BLOB)")
        .unwrap();
    let tx = db.transaction().unwrap();
    pin.install(&tx, &storage).unwrap();
    tx.commit().unwrap();
    let prior = StatePin::check(&db, &storage).unwrap();
    let stale = StatePin::check(&db, &storage).unwrap();
    let backup = temp.path().join("copy");
    db.backup(
        rusqlite::MAIN_DB,
        &backup,
        None::<fn(rusqlite::backup::Progress)>,
    )
    .unwrap();
    let tx = db.transaction().unwrap();
    prior.install(&tx, &storage).unwrap();
    tx.commit().unwrap();
    assert_eq!(StatePin::check(&db, &storage).unwrap().generation(), 2);
    assert!(stale.install(&db.transaction().unwrap(), &storage).is_err());
    let mut restored = Connection::open(backup).unwrap();
    assert!(StatePin::check(&restored, &storage).is_err());
    assert!(
        prior
            .install(&restored.transaction().unwrap(), &storage)
            .is_err()
    );
}

#[test]
fn deletion_survives_a_pin_and_restore_requires_a_new_generation_before_collection() {
    let (pin, dir, map) = start();
    let tomb = descriptor([1; 16], [2; 16], [4; 32], true);
    let delete = change(pin.hash(), 1, 2, |b, m| {
        b.writes = array([array([bytes(ID), tomb.clone()])]);
        m.root = state_root(Tree::default().root(), BASE, &[128]);
    });
    let removed = verify(
        &pin,
        &dir,
        Source::Pinned(map),
        &[delete.clone()],
        HeadCut {
            revision: 3,
            hash: head(&delete),
            floor: 1,
        },
    )
    .unwrap();
    assert!(removed.map().items.is_empty());
    let storage = MemoryPins::default();
    let mut db = database();
    install(&mut db, &storage, &removed.pin);
    let loaded = StatePin::check(&db, &storage).unwrap();
    let run = |pin: &StatePin| {
        verify(
            pin,
            &dir,
            Source::Current(removed.map().clone()),
            &[],
            HeadCut {
                revision: 3,
                hash: head(&delete),
                floor: 1,
            },
        )
    };
    assert!(run(&loaded).is_err());
    assert!(loaded.clone().with_deletions(Deletions::new()).is_err());
    assert!(
        run(&loaded
            .with_deletions(removed.pin.deletions().clone())
            .unwrap())
        .is_ok()
    );
    let restored = descriptor([2; 16], [3; 16], [3; 32], false);
    for floor in [2, 3] {
        let restore = change(head(&delete), 2, 3, |b, m| {
            b.floor = floor;
            b.reads = array([array([bytes(ID), tomb.clone(), Value::Null])]);
            b.writes = array([array([bytes(ID), restored.clone()])]);
            m.root = root(&restored);
        });
        let result = verify(
            &removed.pin,
            &dir,
            Source::Pinned(removed.map().clone()),
            &[restore.clone()],
            HeadCut {
                revision: 4,
                hash: head(&restore),
                floor,
            },
        );
        assert_eq!(result.is_ok(), floor < 3);
    }
}

#[test]
fn roster_changes_require_an_authorized_link_and_a_matching_base() {
    use ararat_core::sync::{
        crypto::{Epoch, sign},
        membership::{
            DeviceKeys, Genesis, Proposal, EpochSecrets, RecoveryOffer, RecoverySelection,
        },

    };
    let genesis = Genesis::generate("https://example.com".into(), [1; 16]).unwrap();
    let epoch = genesis.epoch().unwrap();
    let seed = &genesis.keys.signing;
    let author = digest(&public_key(seed));
    let directory = Directory {
        base: epoch.base(),
        entries: vec![],
    };
    let empty = Tree::default().root();
    let scope = |e: &Epoch| {
        array([
            uint(2),
            bytes(e.generation()),
            bytes(e.group()),
            uint(e.epoch()),
            uint(e.revision()),
            bytes(e.roster_tip()),
        ])
    };
    let old = Manifest {
        scope: scope(&epoch),
        revision: 1,
        root: state_root(empty, epoch.base(), &[]),
        transition: epoch.base(),
        parent: None,
        signer: author,
        positions: array([]),
    };
    let pin = StatePin::from_trusted(
        &encode(&old.sign(seed).unwrap()),
        vec![(public_key(seed), [1; 16])],
        &directory,
        author,
    )
    .unwrap();
    let incoming = DeviceKeys::generate().unwrap();
    for (recovery, legacy) in [(false, false), (true, false), (true, true)] {
        let (proposal, secrets) = if recovery {
            let offer = array([
                bytes(epoch.group()), uint(epoch.epoch()), bytes(epoch.roster_tip()),
                bytes(&genesis.capsule), uint(epoch.revision()),
            ]);
            let auth = RecoveryOffer::open(genesis.secrets.recovery.clone(), &encode(&offer)).unwrap().authorization();
            let (members, _) = Proposal::recovery_members(&epoch, incoming.candidate().unwrap(),
                RecoverySelection { lost: &[author], keep: &[] }).unwrap();
            let secrets = EpochSecrets::generate().unwrap();
            let (mut proposal, _) = Proposal::recovery_entry(&epoch, &members, &secrets, [6; 32], &incoming, &auth).unwrap();
            if legacy {
                let key = sync_support::recovery_key(&genesis.secrets.recovery, "admit");
                let approval = sync::roster::RecoveryApproval {
                    frozen: vec![], cutoff: vec![], manifest: [6; 32], floor: None,
                };
                let mut signed = decode(&proposal.roster, CHUNK_LIMIT).unwrap();
                let row = signed.as_array_mut().unwrap();
                row[0].as_array_mut().unwrap()[16] = epoch.roster().sign_recovery(&approval, &key).unwrap();
                row[2] = bytes(sign(&key, &array([text("ararat-sync/v1/roster"), row[0].clone(), row[1].clone()])));
                proposal.roster = encode(&signed);
            }
            (proposal, secrets)
        } else {
            rotation_fixture::rotate(&epoch, &genesis.keys, RecoverySelection { lost: &[], keep: &[] }).unwrap()
        };
        let next = Epoch::verify_roster(
            &[genesis.roster.clone(), proposal.roster],
            epoch.group(),
            epoch.generation(),
            public_key(seed),
            &secrets.content,
        )
        .unwrap();
        let seed = if recovery { &incoming.signing } else { seed };
        let author = digest(&public_key(seed));
        let newdir = Directory {
            base: next.base(),
            entries: vec![],
        };
        let new = Manifest {
            scope: scope(&next),
            revision: 2,
            root: state_root(empty, next.base(), &[]),
            transition: next.roster_tip(),
            parent: Some(pin.hash()),
            signer: author,
            positions: array([]),
        };
        let run = |new: &Manifest, link_seed: &Digest, dir: &Directory| {
            let signed = new.sign(seed).unwrap();
            let hash = hash_value("manifest", &signed);
            let link = array([
                text("ararat-sync/v2/rotation"),
                array([
                    bytes(pin.hash()),
                    bytes(hash),
                    bytes(old.root),
                    bytes(new.root),
                    bytes(next.roster_tip()),
                    bytes(next.base()),
                    bytes(newdir.digest().unwrap()),
                ]),
            ]);
            let signature = sign(link_seed, &link);
            let previous = verify(
                &pin,
                &directory,
                Source::Current(Map {
                    items: BTreeMap::new(),
                    bitmap: vec![],
                }),
                &[],
                HeadCut {
                    revision: 1,
                    hash: pin.hash(),
                    floor: 1,
                },
            )
            .unwrap();
            previous.change_roster(next.roster(), &encode(&signed), Some((dir, signature)))
        };
        if legacy {
            assert!(run(&new, seed, &newdir).is_err());
            continue;
        }
        assert_eq!(
            run(&new, seed, &newdir).unwrap().pin.hash(),
            hash_value("manifest", &new.sign(seed).unwrap())
        );
        assert!(run(&new, &OTHER, &newdir).is_err());
        assert!(run(&new, seed, &directory).is_err());
        assert!(
            run(
                &Manifest {
                    root: [0; 32],
                    ..new.clone()
                },
                seed,
                &newdir
            )
            .is_err()
        );
    }
}

#[test]
fn shared_vector_reads_a_base_tombstone_before_and_after_collection() {
    let vectors: BTreeMap<String, String> =
        serde_json::from_str(include_str!("fixtures/sync-v2/vectors.json")).unwrap();
    let raw = |name: &str| {
        vectors[name]
            .as_bytes()
            .chunks_exact(2)
            .map(|s| u8::from_str_radix(std::str::from_utf8(s).unwrap(), 16).unwrap())
            .collect::<Vec<u8>>()
    };
    let batch = Batch::from_signed(&public_key(&[7; 32]), &raw("batch")).unwrap();
    let mut entries = vec![];
    for read in batch.reads.as_array().unwrap() {
        let values = read.as_array().unwrap();
        if let Some(coordinate) = values[2].as_array() {
            let i = u64::try_from(coordinate[1].as_integer().unwrap()).unwrap();
            entries.push((
                i,
                values[0].as_bytes().unwrap().as_slice().try_into().unwrap(),
                values[1].clone(),
            ));
        }
    }
    entries.sort_by_key(|e| e.0);
    let mut items = BTreeMap::new();
    for write in batch.writes.as_array().unwrap() {
        let pair = write.as_array().unwrap();
        if pair[1].as_array().unwrap()[3] == Value::Bool(false) {
            items.insert(
                pair[0].as_bytes().unwrap().as_slice().try_into().unwrap(),
                pair[1].clone(),
            );
        }
    }
    for deletion in [1, 2] {
        let dir = Directory {
            base: [21; 32],
            entries: entries
                .iter()
                .map(|(i, id, d)| (*id, d.clone(), (*i == 1).then_some(deletion)))
                .collect(),
        };
        let pin = StatePin::from_trusted(
            &raw("parent"),
            vec![
                (public_key(&[7; 32]), [6; 16]),
                (public_key(&[31; 32]), [32; 16]),
            ],
            &dir,
            author([7; 32]),
        )
        .unwrap();
        let target = HeadCut {
            revision: 5,
            hash: head(&raw("proof")),
            floor: 1,
        };
        let result = verify(
            &pin,
            &dir,
            Source::Current(Map {
                items: items.clone(),
                bitmap: vec![192],
            }),
            &[raw("proof")],
            target,
        );
        assert!(result.is_ok(), "{deletion}: {:?}", result.err());
        let pin = StatePin::from_trusted(
            &raw("retiredParent"),
            vec![(public_key(&[7; 32]), [6; 16])],
            &dir,
            author([7; 32]),
        )
        .unwrap();
        let commit = decode(&raw("retiredCommit"), 1000000).unwrap();
        let proof = encode(&commit.as_array().unwrap()[0]);
        let result = verify(
            &pin,
            &dir,
            Source::Current(Map {
                items: items.clone(),
                bitmap: vec![192],
            }),
            &[proof.clone()],
            cut(6, &proof),
        );
        assert!(result.is_ok(), "{deletion}: {:?}", result.err());
    }
}

#[test]
fn valid_signatures_do_not_authorize_an_unknown_writer_or_a_sequence_gap() {
    let (pin, dir, map) = start();
    let proof = change(pin.hash(), 1, 2, |_, _| {});
    let value = decode(&proof, LOG_LIMIT).unwrap();
    let pair = value.as_array().unwrap();
    let mut batch = Batch::from_signed(&public_key(&SEED), &encode(&pair[0])).unwrap();
    let mut manifest = Manifest::from_signed(&public_key(&SEED), &encode(&pair[1])).unwrap();
    for (seed, sequence, incarnation) in [
        (SEED, 2, [3; 16]),
        ([8; 32], 1, [8; 16]),
        (SEED, 1, [9; 16]),
        (SEED, 1, [3; 16]),
    ] {
        let author = digest(&public_key(&seed));
        let slot = Slot {
            scope: scope(),
            author,
            incarnation,
            sequence,
            operation: [2; 16],
            expires: 102,
        };
        batch.clock.device = author;
        batch.ticket = slot
            .ticket(&slot.sign(&seed).unwrap(), [2; 16], 100, pin.hash(), 3)
            .unwrap();
        let signed = batch.sign(&seed).unwrap();
        manifest.signer = author;
        manifest.transition = hash_value("batch", &signed);
        let mut positions = vec![
            array([
                bytes(author),
                bytes(incarnation),
                uint(sequence),
                bytes(manifest.transition),
            ]),
            position(OTHER, 1, [7; 32]),
        ];
        positions.sort_by_key(encode);
        manifest.positions = array(positions);
        let raw = encode(&manifest.proof(&seed, &batch, signed).unwrap());
        let target = HeadCut {
            revision: 3,
            hash: head(&raw),
            floor: 1,
        };
        assert_eq!(
            verify(&pin, &dir, Source::Pinned(map.clone()), &[raw], target).is_ok(),
            seed == SEED && sequence == 1 && incarnation == [3; 16]
        );
    }
}

fn database() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE sync_anchor(only_row INTEGER PRIMARY KEY,pins BLOB)")
        .unwrap();
    db
}
fn install(db: &mut Connection, storage: &MemoryPins, pin: &StatePin) {
    let tx = db.transaction().unwrap();
    pin.install(&tx, storage).unwrap();
    tx.commit().unwrap();
}
fn cut(revision: u64, proof: &[u8]) -> HeadCut {
    HeadCut {
        revision,
        hash: head(proof),
        floor: 1,
    }
}

#[test]
fn distinguishes_stops_and_checks_the_reported_revision() {
    let (pin, dir, map) = start();
    let target = at_pin(&pin);
    let run = |end, proofs: &[Vec<u8>]| {
        verify(&pin, &dir, Source::Pinned(map.clone()), proofs, end).err()
    };
    assert_eq!(
        run(HeadCut { floor: 3, ..target }, &[]),
        Some(VerifyError::BelowFloor)
    );
    assert_eq!(
        run(
            HeadCut {
                revision: 1,
                ..target
            },
            &[]
        ),
        Some(VerifyError::Rollback)
    );
    assert_eq!(
        run(
            HeadCut {
                revision: 3,
                ..target
            },
            &[]
        ),
        Some(VerifyError::MissingProofs)
    );
    assert_eq!(
        run(
            HeadCut {
                hash: [0; 32],
                ..target
            },
            &[]
        ),
        Some(VerifyError::Fork)
    );
    assert!(matches!(
        run(
            HeadCut {
                revision: 3,
                ..target
            },
            &[vec![0]]
        ),
        Some(VerifyError::InvalidProof(_))
    ));
}

#[test]
fn signed_root_rejects_a_changed_base_with_the_same_directory_digest() {
    let (pin, mut dir, map) = start();
    let digest = dir.digest().unwrap();
    dir.base[0] ^= 1;
    assert_eq!(dir.digest().unwrap(), digest);
    assert!(matches!(
        verify(&pin, &dir, Source::Pinned(map), &[], at_pin(&pin)),
        Err(VerifyError::InvalidProof(_))
    ));
}

#[test]
fn rejects_inconsistent_pin_directory_and_unmasked_entries() {
    let (pin, mut dir, mut map) = start();
    let run = |pin: &StatePin, dir: &Directory, map: Map| {
        verify(pin, dir, Source::Pinned(map), &[], at_pin(pin)).is_ok()
    };
    assert!(run(&pin, &dir, map.clone()));
    map.items.insert([9; 32], desc(9));
    assert!(!run(&pin, &dir, map.clone()));
    map.items.remove(&[9; 32]);
    dir.entries.push((
        [9; 32],
        descriptor([1; 16], [2; 16], [2; 32], true),
        Some(1),
    ));
    assert!(!run(&pin, &dir, map.clone()));
    let trusted =
        |d: &Directory| StatePin::from_trusted(&anchor(), members(), d, author(SEED)).unwrap();
    assert!(run(&trusted(&dir), &dir, map.clone()));
    dir.entries[1].2 = Some(5);
    assert!(!run(&trusted(&dir), &dir, map.clone()));
    dir.entries.pop();
    dir.entries[0].1 = desc(9);
    assert!(!run(&trusted(&dir), &dir, map.clone()));
    let mut a = Manifest::from_signed(&public_key(&OTHER), &anchor()).unwrap();
    dir.entries[0].1 = desc(1);
    let mut tree = Tree::default();
    tree.set(ID, Some(&desc(1))).unwrap();
    map.bitmap.push(0);
    a.root = state_root(tree.root(), BASE, &map.bitmap);
    let wrong = StatePin::from_trusted(
        &encode(&a.sign(&OTHER).unwrap()),
        members(),
        &dir,
        author(SEED),
    )
    .unwrap();
    assert!(!run(&wrong, &dir, map));
}

#[test]
fn rejects_duplicate_and_inconsistent_members_and_generation_zero() {
    let (pin, dir, _) = start();
    let mut duplicate = members();
    duplicate.push(duplicate[0]);
    assert!(StatePin::from_trusted(&anchor(), duplicate, &dir, author(SEED)).is_err());
    let mut changed = members();
    changed[1].1 = [99; 16];
    assert!(StatePin::from_trusted(&anchor(), changed, &dir, author(SEED)).is_err());
    let mut db = database();
    let storage = MemoryPins::default();
    install(&mut db, &storage, &pin);
    let mut slot = storage.slot.lock().unwrap();
    let mut raw: serde_json::Value = serde_json::from_slice(slot.as_ref().unwrap()).unwrap();
    raw["generation"] = 0.into();
    let bytes = serde_json::to_vec(&raw).unwrap();
    db.execute("UPDATE sync_anchor SET pins=?1", [&bytes])
        .unwrap();
    *slot = Some(bytes);
    drop(slot);
    assert!(StatePin::check(&db, &storage).is_err());
}

fn signed_step(
    slot: Slot,
    seed: Digest,
    parent: Digest,
    revision: u64,
    mut batch: Batch,
    root: Digest,
    mut positions: Vec<Value>,
) -> (Vec<u8>, Digest) {
    batch.ticket = slot
        .ticket(&slot.sign(&seed).unwrap(), [2; 16], 100, parent, revision)
        .unwrap();
    batch.clock.device = slot.author;
    let signed = batch.sign(&seed).unwrap();
    let transition = hash_value("batch", &signed);
    positions.push(array([
        bytes(slot.author),
        bytes(slot.incarnation),
        uint(slot.sequence),
        bytes(transition),
    ]));
    positions.sort_by_key(encode);
    let manifest = Manifest {
        scope: slot.scope,
        revision,
        positions: array(positions),
        root,
        transition,
        parent: Some(parent),
        signer: slot.author,
    };
    (
        encode(&manifest.proof(&seed, &batch, signed).unwrap()),
        transition,
    )
}
fn slot(seed: Digest, seq: u64) -> Slot {
    Slot {
        scope: scope(),
        author: author(seed),
        incarnation: [seed[0]; 16],
        sequence: seq,
        operation: [2; 16],
        expires: 102,
    }
}
fn batch_for(parent: Digest, seq: u64) -> Batch {
    let proof = decode(&change(parent, seq, seq as u8 + 1, |_, _| {}), LOG_LIMIT).unwrap();
    Batch::from_signed(&public_key(&SEED), &encode(&proof.as_array().unwrap()[0])).unwrap()
}

#[test]
fn resigned_revision_scope_reads_and_base_coordinates_must_match() {
    let (pin, dir, map) = start();
    let run = |revision, scope: Value, old: Value, ordinal: Value| {
        let mut batch = batch_for(pin.hash(), 1);
        batch.reads = array([array([bytes(ID), old, ordinal])]);
        let (proof, _) = signed_step(
            Slot {
                scope,
                ..slot(SEED, 1)
            },
            SEED,
            pin.hash(),
            revision,
            batch,
            root(&desc(2)),
            vec![position(OTHER, 1, [7; 32])],
        );
        verify(
            &pin,
            &dir,
            Source::Pinned(map.clone()),
            &[proof.clone()],
            cut(3, &proof),
        )
        .is_ok()
    };
    assert!(run(3, scope(), desc(1), base_read(&desc(1))));
    assert!(!run(4, scope(), desc(1), base_read(&desc(1))));
    let mut other = scope();
    other.as_array_mut().unwrap()[3] = uint(2);
    assert!(!run(3, other, desc(1), base_read(&desc(1))));
    assert!(!run(3, scope(), desc(9), base_read(&desc(9))));
    let mut ordinal = base_read(&desc(1));
    ordinal.as_array_mut().unwrap()[1] = uint(1);
    assert!(!run(3, scope(), desc(1), ordinal));
    let a = change(pin.hash(), 1, 2, |_, _| {});
    let b = change(head(&a), 2, 3, |b, _| {
        b.reads = array([array([bytes(ID), desc(2), base_read(&desc(2))])])
    });
    assert!(verify(&pin, &dir, Source::Pinned(map), &[a, b.clone()], cut(4, &b)).is_err());
}

#[test]
fn old_dependency_is_accepted_from_both_pins_but_a_false_local_commit_is_a_fork() {
    let (pin, dir, map) = start();
    let mut batch = batch_for(pin.hash(), 1);
    batch.dependencies = array([]);
    let (x, xt) = signed_step(
        slot(OTHER, 2),
        OTHER,
        pin.hash(),
        3,
        batch,
        root(&desc(2)),
        vec![],
    );
    let second = |seq, hash| {
        let mut batch = batch_for(head(&x), 2);
        batch.dependencies = array([position(OTHER, seq, hash)]);
        signed_step(
            slot(SEED, 1),
            SEED,
            head(&x),
            4,
            batch,
            root(&desc(3)),
            vec![position(OTHER, 2, xt)],
        )
        .0
    };
    let y = second(1, [7; 32]);
    let mut third = batch_for(head(&x), 2);
    third.dependencies = array([]);
    let (z, zt) = signed_step(
        slot(OTHER, 3),
        OTHER,
        head(&x),
        4,
        third,
        root(&desc(3)),
        vec![],
    );
    let check = |hash| {
        let mut batch = batch_for(head(&z), 3);
        batch.dependencies = array([position(OTHER, 2, hash)]);
        let (last, _) = signed_step(
            slot(SEED, 1),
            SEED,
            head(&z),
            5,
            batch,
            root(&desc(4)),
            vec![position(OTHER, 3, zt)],
        );
        verify(
            &pin,
            &dir,
            Source::Pinned(map.clone()),
            &[x.clone(), z.clone(), last.clone()],
            cut(5, &last),
        )
        .is_ok()
    };
    assert!(check(xt));
    assert!(!check([0; 32]));
    let whole = verify(
        &pin,
        &dir,
        Source::Pinned(map.clone()),
        &[x.clone(), y.clone()],
        cut(4, &y),
    )
    .unwrap();
    let middle = verify(
        &pin,
        &dir,
        Source::Pinned(map.clone()),
        &[x.clone()],
        cut(3, &x),
    )
    .unwrap();
    let split = verify(
        &middle.pin,
        &dir,
        Source::Cached(&middle.cache),
        &[y.clone()],
        cut(4, &y),
    )
    .unwrap();
    assert_eq!(whole.pin.hash(), split.pin.hash());
    assert_eq!(whole.map(), split.map());
    let run = |pin: &StatePin, proof: Vec<u8>| {
        verify(
            pin,
            &dir,
            Source::Pinned(latest(2)),
            &[proof.clone()],
            cut(4, &proof),
        )
        .err()
    };
    assert_eq!(run(&middle.pin, second(1, [9; 32])), None);
    assert!(matches!(
        run(&middle.pin, second(3, xt)),
        Some(VerifyError::InvalidProof(_))
    ));
    let local = StatePin::from_trusted(&anchor(), members(), &dir, author(OTHER)).unwrap();
    let storage = MemoryPins::default();
    let mut db = database();
    install(&mut db, &storage, &local);
    let local = StatePin::check(&db, &storage).unwrap();
    let mid = verify(&local, &dir, Source::Pinned(map), &[x.clone()], cut(3, &x)).unwrap();
    install(&mut db, &storage, &mid.pin);
    let reloaded = StatePin::check(&db, &storage).unwrap();
    assert_eq!(run(&reloaded, y), None);
    assert_eq!(run(&reloaded, second(1, [9; 32])), Some(VerifyError::Fork));
    assert_eq!(run(&reloaded, second(2, [9; 32])), Some(VerifyError::Fork));
    let collected = verify(
        &reloaded,
        &dir,
        Source::Cached(&mid.cache),
        &[],
        HeadCut {
            revision: 3,
            hash: reloaded.hash(),
            floor: 2,
        },
    )
    .unwrap();
    assert_eq!(run(&collected.pin, second(1, [9; 32])), None);
    install(&mut db, &storage, &collected.pin);
    let reloaded = StatePin::check(&db, &storage).unwrap();
    assert_eq!(run(&reloaded, second(1, [9; 32])), None);
    assert_eq!(run(&reloaded, second(2, [9; 32])), Some(VerifyError::Fork));
}

#[test]
fn admission_and_replacement_preserve_only_authorized_positions() {
    use ararat_core::sync::{
        crypto::Epoch,
        membership::{AdmissionTarget, DeviceKeys, Genesis, Proposal},
    };
    let genesis = Genesis::generate("https://example.com".into(), [1; 16]).unwrap();
    let epoch = genesis.epoch().unwrap();
    let old = *genesis.keys.signing;
    let peer = DeviceKeys::generate().unwrap();
    let admitted = peer.admit(&AdmissionTarget::current(&epoch), None).unwrap();
    let add = Proposal::add(&epoch, &genesis.secrets, admitted, None).unwrap();
    let mut history = vec![genesis.roster, add.roster];
    let load = |history: &[Vec<u8>]| {
        Epoch::verify_roster(
            history,
            epoch.group(),
            epoch.generation(),
            public_key(&old),
            &genesis.secrets.content,
        )
        .unwrap()
    };
    let joined = load(&history);
    let dir = Directory {
        base: epoch.base(),
        entries: vec![],
    };
    let scope = |e: &Epoch, g: Group| {
        array([
            uint(2),
            bytes(e.generation()),
            bytes(g),
            uint(e.epoch()),
            uint(e.revision()),
            bytes(e.roster_tip()),
        ])
    };
    let root = state_root(Tree::default().root(), dir.base, &[]);
    let pos =
        |seq, hash: Digest| array([bytes(author(old)), bytes([8; 16]), uint(seq), bytes(hash)]);
    let prior = pos(2, [7; 32]);
    let run = |group, seed, positions, expected| {
        let parent = Manifest {
            scope: scope(&epoch, group),
            revision: 3,
            positions: array([prior.clone()]),
            root,
            transition: [7; 32],
            parent: Some([2; 32]),
            signer: author(old),
        };
        let pin = StatePin::from_trusted(
            &encode(&parent.sign(&old).unwrap()),
            vec![(public_key(&old), [8; 16])],
            &dir,
            author(old),
        )
        .unwrap();
        let prev = verify(
            &pin,
            &dir,
            Source::Pinned(Map {
                items: BTreeMap::new(),
                bitmap: vec![],
            }),
            &[],
            HeadCut {
                revision: 3,
                hash: pin.hash(),
                floor: 1,
            },
        )
        .unwrap();
        let manifest = Manifest {
            scope: scope(&joined, group),
            revision: 4,
            positions,
            root: expected,
            transition: joined.roster_tip(),
            parent: Some(pin.hash()),
            signer: author(seed),
        };
        let signed = manifest.sign(&seed).unwrap();
        let proof = |tip: Digest, head: Value| {
            encode(&array([array([text("membership"), bytes(tip)]), head]))
        };
        let run = |raw: Vec<u8>| {
            verify_epoch(
                &pin,
                &dir,
                Source::Current(Map::default()),
                &[raw.clone()],
                HeadCut {
                    revision: 4,
                    hash: head(&raw),
                    floor: 1,
                },
                Some(joined.roster()),
            )
        };
        let checked = run(proof(joined.roster_tip(), signed.clone()));
        let direct = prev.change_roster(joined.roster(), &encode(&signed), None);
        assert_eq!(checked.is_ok(), direct.is_ok());
        if let Ok((candidate, authorities)) = checked {
            assert_eq!(candidate.pin.hash(), hash_value("manifest", &signed));
            assert_eq!(authorities[&4][&author(old)], (public_key(&old), [8; 16]));
            assert!(!authorities[&4].contains_key(&author(seed)));
            let mut proofs = vec![proof(joined.roster_tip(), signed.clone())];
            let mut tree = Tree::default();
            let tomb = descriptor([1; 16], [2; 16], [4; 32], true);
            for seq in 1..=2 {
                let slot = Slot {
                    scope: scope(&joined, group),
                    incarnation: joined.roster_tip()[..16].try_into().unwrap(),
                    ..slot(seed, seq)
                };
                let mut batch = batch_for([0; 32], 1);
                batch.dependencies = array([prior.clone()]);
                let (before, after) = if seq == 1 {
                    (Value::Null, desc(1))
                } else {
                    (desc(1), tomb.clone())
                };
                tree.set(ID, (seq == 1).then_some(&after)).unwrap();
                batch.reads = array([array([bytes(ID), before, Value::Null])]);
                batch.writes = array([array([bytes(ID), after])]);
                let (raw, _) = signed_step(
                    slot,
                    seed,
                    head(proofs.last().unwrap()),
                    4 + seq,
                    batch,
                    state_root(tree.root(), dir.base, &[]),
                    vec![prior.clone()],
                );
                proofs.push(raw);
            }
            let cut = HeadCut {
                revision: 6,
                hash: head(&proofs[2]),
                floor: 1,
            };
            let (end, _) = verify_epoch(
                &pin,
                &dir,
                Source::Current(Map::default()),
                &proofs,
                cut,
                Some(joined.roster()),
            )
            .unwrap();
            assert_eq!(end.pin.deletions()[&ID], (tomb, 6));
            assert_eq!(end.pin.hash(), cut.hash);
            assert!(run(proof([0; 32], signed)).is_err());
            let fork = Manifest {
                parent: Some([9; 32]),
                ..manifest
            };
            assert!(matches!(
                run(proof(joined.roster_tip(), fork.sign(&seed).unwrap())),
                Err(VerifyError::Fork)
            ));
            assert!(matches!(
                run(proof(
                    joined.roster_tip(),
                    Manifest {
                        signer: author(old),
                        ..fork
                    }
                    .sign(&old)
                    .unwrap()
                )),
                Err(VerifyError::InvalidMembership(_))
            ));
        }
        direct
    };
    let group = epoch.group();
    assert!(run(group, *peer.signing, array([]), root).is_err());
    assert!(run(group, *peer.signing, array([prior.clone()]), [0; 32]).is_err());
    assert!(run(group, old, array([prior.clone()]), root).is_err());
    assert!(run([0; 16], *peer.signing, array([prior.clone()]), root).is_err());
    let joined_state = run(group, *peer.signing, array([prior.clone()]), root).unwrap();
    let new = DeviceKeys::generate().unwrap();
    let replace = Proposal::replace(&joined, &genesis.secrets, &genesis.keys, &new, None).unwrap();
    history.push(replace.roster);
    let replaced = load(&history);
    let manifest = Manifest {
        scope: scope(&replaced, group),
        revision: 5,
        positions: array([prior.clone()]),
        root,
        transition: replaced.roster_tip(),
        parent: Some(joined_state.pin.hash()),
        signer: author(*new.signing),
    };
    let dropped = Manifest {
        positions: array([]),
        ..manifest.clone()
    };
    assert!(
        joined_state
            .change_roster(
                replaced.roster(),
                &encode(&dropped.sign(&new.signing).unwrap()),
                None
            )
            .is_err()
    );
    let after = joined_state
        .change_roster(
            replaced.roster(),
            &encode(&manifest.sign(&new.signing).unwrap()),
            None,
        )
        .unwrap();
    let mut db = database();
    let storage = MemoryPins::default();
    install(&mut db, &storage, &after.pin);
    let pin = StatePin::check(&db, &storage).unwrap();
    let signed = encode(&manifest.sign(&new.signing).unwrap());
    let members = vec![
        (
            public_key(&peer.signing),
            joined.roster_tip()[..16].try_into().unwrap(),
        ),
        (
            public_key(&new.signing),
            replaced.roster_tip()[..16].try_into().unwrap(),
        ),
    ];
    let fresh =
        StatePin::from_trusted(&signed, members.clone(), &dir, author(*peer.signing)).unwrap();
    let replacement =
        StatePin::from_trusted(&signed, members.clone(), &dir, author(*new.signing)).unwrap();
    let run = |pin: &StatePin, e: &Epoch, seq, hash, positions| {
        let mut batch = batch_for(pin.hash(), 1);
        batch.reads = array([array([bytes(ID), Value::Null, Value::Null])]);
        batch.dependencies = if seq == 0 {
            array([])
        } else {
            array([pos(seq, hash)])
        };
        let mut tree = Tree::default();
        tree.set(ID, Some(&desc(2))).unwrap();
        let slot = Slot {
            scope: scope(e, group),
            incarnation: joined.roster_tip()[..16].try_into().unwrap(),
            ..slot(*peer.signing, 1)
        };
        let (proof, _) = signed_step(
            slot,
            *peer.signing,
            pin.hash(),
            e.revision() + 3,
            batch,
            state_root(tree.root(), e.base(), &[]),
            positions,
        );
        verify(
            pin,
            &Directory {
                base: e.base(),
                entries: vec![],
            },
            Source::Pinned(after.map().clone()),
            &[proof.clone()],
            cut(e.revision() + 3, &proof),
        )
        .err()
    };
    for candidate in [&pin, &fresh, &replacement] {
        assert_eq!(candidate.hash(), pin.hash());
        let check = |seq, hash| run(candidate, &replaced, seq, hash, vec![prior.clone()]);
        assert_eq!(check(1, [6; 32]), None);
        assert_eq!(check(2, [7; 32]), None);
        assert!(check(2, [9; 32]).is_some());
        assert!(check(3, [9; 32]).is_some());
        assert!(run(candidate, &replaced, 1, [6; 32], vec![]).is_some());
    }

    use ararat_core::sync::{
        crypto::sign,
        membership::{RecoverySelection},

    };
    let third = DeviceKeys::generate().unwrap();
    let add = Proposal::add(
        &replaced,
        &genesis.secrets,
        third
            .admit(&AdmissionTarget::current(&replaced), None)
            .unwrap(),
        None,
    )
    .unwrap();
    let mut branch = history.clone();
    branch.push(add.roster);
    let later = load(&branch);
    let next = Manifest {
        scope: scope(&later, group),
        revision: 6,
        transition: later.roster_tip(),
        parent: Some(pin.hash()),
        signer: author(*third.signing),
        ..manifest.clone()
    };
    let signed = encode(&next.sign(&third.signing).unwrap());
    let verified = after.change_roster(later.roster(), &signed, None).unwrap();
    let mut members = members;
    members.push((
        public_key(&third.signing),
        later.roster_tip()[..16].try_into().unwrap(),
    ));
    let paired = StatePin::from_trusted(&signed, members, &dir, author(*third.signing)).unwrap();
    for origin in [&verified.pin, &paired] {
        assert_eq!(run(origin, &later, 1, [6; 32], vec![prior.clone()]), None);
    }
    let (rotate, secrets) = rotation_fixture::rotate(&replaced, &peer, RecoverySelection {
            lost: &[],
            keep: &[],
        })
    .unwrap();
    history.push(rotate.roster);
    let rotated = Epoch::verify_roster(
        &history,
        group,
        epoch.generation(),
        public_key(&old),
        &secrets.content,
    )
    .unwrap();
    let base = Directory {
        base: rotated.base(),
        entries: vec![],
    };
    let switch = |positions| {
        let next = Manifest {
            scope: scope(&rotated, group),
            revision: 6,
            positions,
            root: state_root(Tree::default().root(), base.base, &[]),
            transition: rotated.roster_tip(),
            parent: Some(pin.hash()),
            signer: author(*peer.signing),
        };
        let envelope = next.sign(&peer.signing).unwrap();
        let link = array([
            text("ararat-sync/v2/rotation"),
            array([
                bytes(pin.hash()),
                bytes(hash_value("manifest", &envelope)),
                bytes(root),
                bytes(next.root),
                bytes(rotated.roster_tip()),
                bytes(base.base),
                bytes(base.digest().unwrap()),
            ]),
        ]);
        after.change_roster(
            rotated.roster(),
            &encode(&envelope),
            Some((&base, sign(&peer.signing, &link))),
        )
    };
    assert!(switch(array([prior])).is_err());
    let switched = switch(array([])).unwrap();
    assert_eq!(run(&switched.pin, &rotated, 0, [0; 32], vec![]), None);
    assert!(run(&switched.pin, &rotated, 1, [6; 32], vec![]).is_some());
}

#[test]
#[ignore]
fn maximum_cached_verification() {
    use std::time::Instant;
    let mut items: BTreeMap<_, _> = (1u32..100000)
        .map(|i| (digest(&i.to_be_bytes()), desc(1)))
        .collect();
    items.insert(ID, desc(1));
    let dir = Directory {
        base: BASE,
        entries: items.iter().map(|(&id, d)| (id, d.clone(), None)).collect(),
    };
    let mut tree = Tree::default();
    for (&id, d) in &items {
        tree.set(id, Some(d)).unwrap();
    }
    let mut bitmap = vec![0; 12500];
    let mut parent = Manifest::from_signed(&public_key(&OTHER), &anchor()).unwrap();
    parent.root = state_root(tree.root(), BASE, &bitmap);
    let pin = StatePin::from_trusted(
        &encode(&parent.sign(&OTHER).unwrap()),
        members(),
        &dir,
        author(SEED),
    )
    .unwrap();
    let start = Instant::now();
    let mut result = verify(
        &pin,
        &dir,
        Source::Pinned(Map {
            items,
            bitmap: bitmap.clone(),
        }),
        &[],
        at_pin(&pin),
    )
    .unwrap();
    eprintln!("cold={:?}", start.elapsed());
    let i = dir.entries.iter().position(|e| e.0 == ID).unwrap();
    bitmap[i / 8] |= 128 >> (i % 8);
    for seq in 1..=5 {
        let v = seq as u8 + 1;
        tree.set(ID, Some(&desc(v))).unwrap();
        let proof = change(result.pin.hash(), seq, v, |b, m| {
            if seq == 1 {
                b.reads = array([array([
                    bytes(ID),
                    desc(1),
                    array([
                        bytes(BASE),
                        uint(i as u64),
                        bytes(entry_hash(ID, &desc(1)).unwrap()),
                    ]),
                ])]);
            }
            m.root = state_root(tree.root(), BASE, &bitmap);
        });
        let target = cut(seq + 2, &proof);
        if seq == 2 {
            let bad = change(result.pin.hash(), seq, v, |_, m| m.root = [0; 32]);
            let start = Instant::now();
            assert!(
                verify(
                    &result.pin,
                    &dir,
                    Source::Cached(&result.cache),
                    &[bad.clone()],
                    cut(seq + 2, &bad)
                )
                .is_err()
            );
            eprintln!("rejected={:?}", start.elapsed());
        }
        let start = Instant::now();
        result = verify(
            &result.pin,
            &dir,
            Source::Cached(&result.cache),
            &[proof],
            target,
        )
        .unwrap();
        let elapsed = start.elapsed();
        assert_eq!(result.map().items[&ID], desc(v));
        assert_eq!(result.pin.hash(), target.hash);
        eprintln!("seq={seq} cached={elapsed:?}");
        assert!(elapsed.as_secs() < 5);
    }
}

#[test]
fn cached_state_survives_rejection_after_a_write_and_failed_install() {
    let (pin, dir, map) = start();
    let mut db = database();
    let storage = MemoryPins::default();
    install(&mut db, &storage, &pin);
    let pin = StatePin::check(&db, &storage).unwrap();
    let current = verify(&pin, &dir, Source::Pinned(map.clone()), &[], at_pin(&pin)).unwrap();
    let retry = |raw: Vec<u8>| {
        verify(
            &pin,
            &dir,
            Source::Cached(&current.cache),
            &[raw.clone()],
            cut(3, &raw),
        )
    };
    assert!(retry(change(pin.hash(), 1, 2, |_, m| m.root = [0; 32])).is_err());
    let good = change(pin.hash(), 1, 2, |_, _| {});
    let candidate = retry(good.clone()).unwrap();
    let wrong = MemoryPins::default();
    assert!(
        candidate
            .pin
            .install(&db.transaction().unwrap(), &wrong)
            .is_err()
    );
    assert_eq!(StatePin::check(&db, &storage).unwrap().hash(), pin.hash());
    assert_eq!(current.map(), &map);
    assert_eq!(retry(good).unwrap().map(), &latest(2));
}

#[test]
fn collected_base_deletion_is_only_a_coordinate_for_a_recreation() {
    let tomb = descriptor([9; 16], [1; 16], [1; 32], true);
    let other = [7; 32];
    let empty = Tree::default().root();
    let coordinate = base_read(&tomb);
    let read = |old: &Value, ordinal: &Value| array([bytes(ID), old.clone(), ordinal.clone()]);
    let run = |deletion: u64, listed: bool, reads: Vec<Value>, id: Digest, next: Value| {
        let directory = Directory {
            base: BASE,
            entries: if listed {
                vec![(ID, tomb.clone(), Some(deletion))]
            } else {
                vec![]
            },
        };
        let bitmap = vec![0; usize::from(listed)];
        let mut trusted = Manifest::from_signed(&public_key(&OTHER), &anchor()).unwrap();
        trusted.root = state_root(empty, BASE, &bitmap);
        let signed = encode(&trusted.sign(&OTHER).unwrap());
        let pin = StatePin::from_trusted(&signed, members(), &directory, author(SEED)).unwrap();
        let mut tree = Tree::default();
        let live = !next.as_array().unwrap()[3].as_bool().unwrap();
        tree.set(id, live.then_some(&next)).unwrap();
        let marked = if listed && id == ID { vec![128] } else { bitmap.clone() };
        let proof = change(pin.hash(), 1, 2, |batch, manifest| {
            batch.reads = array(reads);
            batch.writes = array([array([bytes(id), next])]);
            manifest.root = state_root(tree.root(), BASE, &marked);
        });
        let map = Map {
            items: BTreeMap::new(),
            bitmap,
        };
        let result = verify(
            &pin,
            &directory,
            Source::Pinned(map),
            &[proof.clone()],
            HeadCut {
                revision: 3,
                hash: head(&proof),
                floor: 1,
            },
        );
        (result, directory, proof)
    };
    let (result, directory, proof) =
        run(1, true, vec![read(&tomb, &coordinate)], ID, desc(2));
    let candidate = result.unwrap();
    assert_eq!(candidate.map().items, BTreeMap::from([(ID, desc(2))]));
    assert_eq!(candidate.map().bitmap, [128]);

    let again = change(head(&proof), 2, 3, |batch, manifest| {
        batch.reads = array([read(&tomb, &coordinate)]);
        batch.writes = array([array([bytes(ID), desc(3)])]);
        manifest.root = root(&desc(3));
    });
    let masked = verify(
        &candidate.pin,
        &directory,
        Source::Cached(&candidate.cache),
        &[again.clone()],
        HeadCut {
            revision: 4,
            hash: head(&again),
            floor: 1,
        },
    );
    assert!(masked.is_err());

    let null = Value::Null;
    let deleted_again = descriptor([9; 16], [2; 16], [2; 32], true);
    for (case, deletion, listed, reads, id, next) in [
        ("deletion", 1, true, vec![read(&tomb, &coordinate)], ID, deleted_again),
        (
            "unwritten",
            1,
            true,
            vec![read(&tomb, &coordinate), array([bytes(other), null.clone(), null.clone()])],
            other,
            desc(2),
        ),
        ("absent", 1, true, vec![read(&null, &null)], ID, desc(2)),
        ("uncollected", 2, true, vec![read(&null, &null)], ID, desc(2)),
        ("unlisted", 1, false, vec![read(&tomb, &coordinate)], ID, desc(2)),
        ("unlisted row", 1, false, vec![read(&tomb, &null)], ID, desc(2)),
    ] {
        assert!(run(deletion, listed, reads, id, next).0.is_err(), "{case}");
    }

    let batch = Batch::from_signed(
        &public_key(&SEED),
        &encode(&decode(&proof, LOG_LIMIT).unwrap().as_array().unwrap()[0]),
    )
    .unwrap();
    let same = Batch {
        writes: array([array([bytes(ID), descriptor([9; 16], [2; 16], [2; 32], false)])]),
        ..batch
    };
    assert!(same.sign(&SEED).is_err());
}
