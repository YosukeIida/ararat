use super::*;
use crate::sync::replica::ack_test::{Pins, edit, install};
use crypto::item::descriptor;

const OLD: Digest = [8; 32];
const NEW: Digest = [9; 32];
const LEASE: RotationLease = RotationLease {
    id: [17; 16],
    expires: 1800,
    reserved_bytes: 998 * CHUNK_PAYLOAD as u64,
};

fn sample(tabs: usize) -> Result<Image> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut image = Replica::open(&db, &pins)?.image;
    let mut ws = Workspace::default();
    ws.profile_bindings
        .insert("Default".into(), crate::model::ProfileId([4; 16]));
    ws.create_space("w", "Home", "home").unwrap();
    for _ in 0..tabs {
        ws.create_tab("w", "https://example.test").unwrap();
    }
    let keys = ItemKeys::new(&OLD, [42; 16], 1);
    let dot = merge::Dot {
        epoch: 1,
        device: [1; 32],
        incarnation: [2; 16],
        seq: 1,
    };
    let clock = Clock {
        millis: 1_800_000_000_000,
        counter: 7,
        device: dot.device,
    };
    let mut ops = vec![edit("unknown")];
    if tabs > 0 {
        for (key, body) in records::project(&ws)? {
            ops.extend(records::expand(
                &Operation {
                    key,
                    body: Some(body),
                    verb: Verb::Create,
                },
                None,
            )?);
        }
    }
    for op in &ops {
        image.map.items.insert(
            keys.name(family(&op.key), &op.key.id),
            descriptor([1; 16], [2; 16], [3; 32], false),
        );
    }
    image.state.merge_verified(dot, &[], clock, ops)?;
    let mut deletes = vec![];
    for (i, name) in ["kept", "overlay", "expired", "masked", "unknown"]
        .iter()
        .enumerate()
    {
        let id = keys.name("future", name);
        let desc = descriptor([4; 16], [5; 16], [6; 32], true);
        if i == 1 {
            image.pin.deletions.insert(id, (desc, 5));
        } else {
            image
                .directory
                .entries
                .push((id, desc, Some(if i == 2 { 2 } else { 4 })));
        }
        if i != 4 {
            deletes.push(Operation {
                key: Key::v1("future", name),
                verb: Verb::Delete,
                body: None,
            });
        }
    }
    image.state.merge_verified(
        merge::Dot { seq: 2, ..dot },
        &[dot],
        clock.advance(None, clock.millis, dot.device)?,
        deletes,
    )?;
    image.map.bitmap = vec![0x30];
    image.pin.floor = 2;
    Ok(image)
}

pub(crate) fn base_vector(record: &mut dyn FnMut(&'static str, &Value)) {
    let mut n = 0;
    let base = sample(0)
        .unwrap()
        .base(&OLD, &NEW, || {
            n += 1;
            Ok([n; 24])
        })
        .unwrap()
        .bind(&LEASE)
        .unwrap();
    record("baseIndex", &base.index);
    record("baseChunks", &array(base.chunks.iter().map(bytes)));
}

fn check(image: &Image, base: &RotationBase) -> Result<()> {
    base.check(&LEASE)?;
    let [_, count, digest, data, old, _, _] = tuple(&base.index)?;
    let n = natural(data)? as usize;
    let end = n + natural(old)? as usize;
    let read = |chunks: &[Vec<u8>]| decode(&chunks.concat(), 900 * CHUNK_PAYLOAD);
    let previous = read(&base.chunks[n..end])?;
    let [items, bitmap] = tuple(&previous)?;
    assert!(binary(bitmap)? == image.map.bitmap);
    assert!(
        *items
            == array(
                image
                    .map
                    .items
                    .iter()
                    .map(|(id, d)| array([bytes(id), d.clone()]))
            )
    );
    assert!(read(&base.chunks[end..])? == base.directory.value()?);
    assert!(fixed::<32>(digest)? == base.directory.digest()?);
    let body = read(&base.chunks[..n])?;
    let [clock, rows] = tuple(&body)?;
    let open = |secret, row: &Value, aad| -> Result<Value> {
        let key = crypto::derive(
            secret,
            b"ararat-sync/v2/epoch",
            array([text("base"), bytes([42; 16]), uint(2)]),
        );
        let [nonce, data] = tuple(row)?;
        let raw = crypto::decrypt(&key, &fixed(nonce)?, binary(data)?, &encode(&aad))?;
        decode(crypto::unpad(&raw)?, raw.len())
    };
    assert!(open(&NEW, clock, Value::Null)? == image.state.high_water().value());
    let mut expected = image.state.frontiers();
    for name in ["expired", "masked"] {
        expected.remove(&Key::v1("future", name));
    }
    let names = ItemKeys::new(&NEW, [42; 16], 2);
    let mut actual = BTreeMap::<_, Vec<_>>::new();
    assert_eq!(number(count)? as usize, image.map.items.len() + 2);
    assert_eq!(list(rows)?.len(), base.directory.entries.len());
    let mut last = None;
    for (row, (id, desc, rev)) in list(rows)?.iter().zip(&base.directory.entries) {
        assert!(last < Some(*id));
        last = Some(*id);
        let (g, v, h, deleted) = fields(desc)?;
        assert!(h == hash_value("row", row));
        let aad = array([bytes(id), bytes(g), bytes(v), rev.map_or(Value::Null, uint)]);
        assert!(open(&OLD, row, aad.clone()).is_err());
        for value in list(&open(&NEW, row, aad)?)? {
            let e = receive::parse_entry(value)?;
            let k = &e.operation.key;
            assert!(names.name(family(k), &k.id) == *id);
            if deleted {
                assert!((g, v) == ([4; 16], [5; 16]));
                assert_eq!(*rev, Some(if k.id == "kept" { 4 } else { 5 }));
            } else {
                assert!((g, v) == ([1; 16], [2; 16]));
            }
            actual.entry(k.clone()).or_default().push(e);
        }
    }
    assert!(actual == expected);
    Ok(())
}

fn read_back(base: &RotationBase, secret: &Digest) -> Result<State> {
    let start = std::time::Instant::now();
    let mut requests = 0;
    let bitmap = vec![0; base.directory.entries.len().div_ceil(8)];
    let mut download = crate::sync::replica::base::Download::default();
    download.fetch(base.directory.base, &bitmap, |request| {
        let [id, n] = tuple(&request)?;
        let n = number(n)? as usize;
        assert!(if n == 0 {
            id.is_null()
        } else {
            id == &bytes(LEASE.id)
        });
        requests += 1;
        let part = base.chunks.get(n).ok_or_else(|| invalid("Missing chunk"))?;
        decode(
            &encode(&array([base.index.clone(), bytes(part)])),
            2 * LOG_LIMIT,
        )
    })?;
    let (directory, state) = download.open(base.directory.base, [42; 16], 2, secret)?;
    eprintln!("base requests={requests} read={:?}", start.elapsed());
    assert_eq!(directory.entries, base.directory.entries);
    assert_eq!(
        requests,
        base.chunks.len() - natural(&tuple::<7>(&base.index)?[4])? as usize
    );
    Ok(state)
}

#[test]
#[ignore]
fn measure_read() -> Result<()> {
    let base = sample(5000)?
        .base(&OLD, &NEW, crypto::random)?
        .bind(&LEASE)?;
    eprintln!(
        "tabs=5000 items={} chunks={}",
        base.directory.entries.len(),
        base.chunks.len()
    );
    read_back(&base, &NEW)?;
    Ok(())
}

#[test]
fn a_rotated_tab_can_be_renamed_after_creation_but_not_in_the_same_dot() -> Result<()> {
    let base = sample(1)?.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    for later in [true, false] {
        let mut state = read_back(&base, &NEW)?;
        let (key, entries) = state.entries.iter_mut().find(|(k, _)| k.kind == "item_title").unwrap();
        let tab = Key::v1("item", &key.id);
        let title = &mut entries[0];
        title.operation.verb = Verb::Put;
        title.operation.body = Some(br#""Renamed""#.to_vec());
        if later {
            title.dependencies.insert((title.dot.device, title.dot.incarnation), title.dot.seq);
            title.dot.seq += 1;
            title.clock = state.high_water;
        }
        let result = state.finish_verified(&State::default(), &BTreeSet::new());
        assert_eq!(result.is_ok(), later);
        if later {
            let row: records::ItemBody = serde_json::from_slice(state.winning()[&tab].operation.body.as_ref().unwrap())?;
            assert_eq!(row.title.as_deref(), Some("Renamed"));
        }
    }
    Ok(())
}

#[test]
fn shortcut_reset_survives_rotation_with_the_newer_value() -> Result<()> {
    let mut image = sample(0)?;
    let key = Key::v1("key_binding", "new_tab");
    let newer = Key { schema: 2, ..key.clone() };
    let id = ItemKeys::new(&OLD, [42; 16], 1).name(&key.kind, &key.id);
    image.map.items.insert(id, descriptor([1; 16], [2; 16], [3; 32], false));
    let prior = image.state.entries[&edit("kept").key][0].dot;
    let clock = image.state.high_water();
    image.state.merge_verified(
        merge::Dot { seq: 3, ..prior }, &[prior], clock.advance(None, clock.millis, prior.device)?,
        vec![
            Operation { key: key.clone(), verb: Verb::Delete, body: None },
            Operation { key: newer.clone(), verb: Verb::Put, body: Some(b"true".to_vec()) },
        ],
    )?;
    let base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    let state = read_back(&base, &NEW)?;
    assert_eq!(state.entries[&newer], image.state.entries[&newer]);
    assert_eq!(state.winning()[&key].operation.verb, Verb::Delete);
    Ok(())
}

#[test]
fn a_tab_deleted_beside_a_newer_value_stays_deleted_after_rotation() -> Result<()> {
    let mut image = sample(2)?;
    let (tab, body) = image.state.winning().iter()
        .find(|(k, _)| k.kind == "item").map(|(k, e)| (k.clone(), e.operation.body.clone())).unwrap();
    let newer = Key { schema: 2, ..tab.clone() };
    let prior = image.state.entries[&tab][0].dot;
    let mut last = merge::Dot { seq: 2, ..prior };
    let delete = Operation { key: tab.clone(), verb: Verb::Delete, body: None };
    for ops in [
        vec![Operation { key: newer.clone(), verb: Verb::Put, body: Some(b"{}".to_vec()) }],
        records::expand(&delete, body.as_deref())?,
    ] {
        let dot = merge::Dot { seq: last.seq + 1, ..last };
        let clock = image.state.high_water();
        image.state.merge_verified(dot, &[last], clock.advance(None, clock.millis, dot.device)?, ops)?;
        last = dot;
    }
    let base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    let state = read_back(&base, &NEW)?;
    assert_eq!(state.winning()[&tab].operation.verb, Verb::Delete);
    assert_eq!(state.entries[&newer], image.state.entries[&newer]);
    assert!(!state.entries.keys().any(|k| k.id == tab.id && k.kind.starts_with("item_")));
    assert_eq!(state.winning().iter().filter(|(k, e)| k.kind == "item" && k.schema == 1 && e.operation.body.is_some()).count(), 1);
    Ok(())
}

#[test]
fn a_shortcut_reset_without_newer_values_still_rotates_as_a_deletion() -> Result<()> {
    let mut image = sample(0)?;
    let key = Key::v1("key_binding", "new_tab");
    let id = ItemKeys::new(&OLD, [42; 16], 1).name(&key.kind, &key.id);
    let prior = image.state.entries[&edit("kept").key][0].dot;
    let clock = image.state.high_water();
    image.state.merge_verified(
        merge::Dot { seq: 3, ..prior }, &[prior], clock.advance(None, clock.millis, prior.device)?,
        vec![Operation { key: key.clone(), verb: Verb::Delete, body: None }],
    )?;
    image.pin.deletions.insert(id, (descriptor([1; 16], [2; 16], [3; 32], true), 5));
    let base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    assert_eq!(read_back(&base, &NEW)?.winning()[&key].operation.verb, Verb::Delete);
    image.map.items.insert(id, descriptor([1; 16], [2; 16], [3; 32], false));
    assert!(image.base(&OLD, &NEW, crypto::random).is_err());
    Ok(())
}

#[test]
fn rotation_preserves_frontiers_and_rejects_incomplete_uploads() -> Result<()> {
    let image = sample(300)?;
    let mut base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    check(&image, &base)?;
    assert!(base.chunks.len() >= 5);
    let mut state = read_back(&base, &NEW)?;
    assert_eq!(state.high_water(), image.state.high_water());
    assert!(state.frontiers().contains_key(&edit("kept").key));
    assert!(!state.frontiers().contains_key(&edit("expired").key));
    let high = state.high_water();
    let dot = merge::Dot {
        epoch: 2,
        device: [7; 32],
        incarnation: [8; 16],
        seq: 1,
    };
    state.advance_verified(
        dot,
        &[],
        Clock {
            device: dot.device,
            millis: high.millis - 1,
            counter: 0,
        },
    )?;
    assert_eq!(state.high_water(), high);
    let local = high.advance(None, high.millis + 1, dot.device)?;
    state.advance_verified(merge::Dot { seq: 2, ..dot }, &[], local)?;
    assert_eq!(state.high_water(), local);
    assert!(read_back(&base, &OLD).is_err());
    base.directory.base[0] ^= 1;
    assert!(read_back(&base, &NEW).is_err());
    base.directory.base[0] ^= 1;
    assert!(
        base.check(&RotationLease {
            reserved_bytes: 1,
            ..LEASE
        })
        .is_err()
    );
    base.chunks.swap(0, 1);
    assert!(base.check(&LEASE).is_err());
    assert!(read_back(&base, &NEW).is_err());
    base.chunks.swap(0, 1);
    base.chunks[1][0] ^= 1;
    assert!(base.check(&LEASE).is_err());
    assert!(read_back(&base, &NEW).is_err());
    base.chunks.remove(1);
    assert!(base.check(&LEASE).is_err());
    assert!(read_back(&base, &NEW).is_err());
    bounded(100000, 900, 49, 49)?;
    assert!(bounded(100001, 900, 49, 49).is_err());
    assert!(bounded(1, 901, 49, 49).is_err());
    assert!(bounded(1, 900, 50, 48).is_err());
    assert!(bounded(1, 900, 48, 50).is_err());
    Ok(())
}

#[test]
fn unreadable_rotation_record_reports_local_damage() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let writer = Replica::open(&db, &pins)?;
    let job = sample_job(Value::Null);
    Record::default().save(&writer, &OLD, &job, true)?;
    let signer = crypto::public_key(&OLD);
    let mut raw: Vec<u8> = db.query_row("SELECT data FROM sync_rotation WHERE slot=-1", [], |r| r.get(0))?;
    raw[0] ^= 1;
    db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [&raw])?;
    let error = Record::load(&db)?.job(&signer).err().unwrap();
    assert_eq!(error.0, "Unreadable sync record");
    let keys = crate::sync::membership::DeviceKeys::generate()?;
    let mut reopened = Replica::open(&db, &pins)?;
    reopened.image.pin.stored.local = keys.candidate()?.id;
    assert_eq!(reopened.rotation_status(&keys)?, Some(RotationStatus::Pending(None)));
    let data = pack(&job)?;
    let mut damaged = crypto::sign(&OLD, &crypto::item::statement("local-rotation", &bytes(&data))).to_vec();
    damaged.extend(b"not cbor");
    db.execute("UPDATE sync_rotation SET data=?1 WHERE slot=-1", [&damaged])?;
    let error = Record::load(&db)?.job(&signer).err().unwrap();
    assert_eq!(error.0, "Unreadable sync record");
    let relay = crypto::verify(&crypto::public_key(&NEW), &array([uint(1)]), &[0; 64]).err().unwrap();
    assert_eq!(relay.0, "Invalid sync signature");
    Ok(())
}

#[test]
#[ignore]
fn measure_base() -> Result<()> {
    let tabs = std::env::var("TABS").unwrap().parse().unwrap();
    let image = sample(tabs)?;
    let start = std::time::Instant::now();
    let base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    let elapsed = start.elapsed();
    check(&image, &base)?;
    eprintln!(
        "tabs={tabs} items={} chunks={} bytes={} elapsed={elapsed:?}",
        base.directory.entries.len(),
        base.chunks.len(),
        base.chunks.iter().map(Vec::len).sum::<usize>()
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replica");
    let db = Connection::open(&path)?;
    db.execute_batch("PRAGMA journal_mode=WAL")?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let replica = Replica::open(&db, &pins)?;
    let measure = |label: &str| -> Result<()> {
        let n = |sql| db.query_row(sql, [], |r| r.get::<_, i64>(0));
        let page = n("PRAGMA page_size")?;
        let allocated = page * n("PRAGMA page_count")?;
        let free = page * n("PRAGMA freelist_count")?;
        let wal = dir.path().join("replica-wal").metadata().unwrap().len();
        let rows = n("SELECT count(*) FROM sync_rotation")?;
        eprintln!(
            "{label} allocated={allocated} live={} free={free} wal={wal} rows={rows}",
            allocated - free
        );
        Ok(())
    };
    let mut record = Record::default();
    let mut job = sample_job(base.index);
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    measure("before")?;
    saved::LOCKS.with_borrow_mut(Vec::clear);
    record.stage(&replica, &OLD, &mut job, &base.chunks)?;
    saved::LOCKS.with_borrow_mut(|times| {
        times.sort();
        assert_eq!(times.len(), base.chunks.len() + 2);
        let median = times[times.len() / 2];
        eprintln!(
            "transactions={} median={median:?} max={:?}",
            times.len(),
            times.last().unwrap()
        );
        assert!(median < std::time::Duration::from_millis(200));
    });
    measure("staged")?;
    record.clear(&replica, RotationStep::Cancelled).unwrap();
    measure("deleted")?;
    db.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")?;
    measure("checkpoint")?;
    Ok(())
}

fn sample_job(body: Value) -> Job {
    Job {
        approval: None,
        tip: [1; 32],
        revision: 1,
        seal: [2; 32],
        lost: vec![],
        keep: vec![],
        reviewed: vec![],
        phase: Phase::Upload,
        conflicts: 0,
        body,
        next: 0,
        expires: 1800,
    }
}

#[test]
fn replacing_replica_state_preserves_the_rotation_and_unseen_notice() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    Record::default().stage(&mac, &OLD, &mut sample_job(Value::Null), &[vec![1]])?;
    db.execute(
        "INSERT INTO sync_rotation_notice VALUES(?1,?2)",
        params![OLD, NEW],
    )?;
    for change in [Change::Rotate, Change::Reset] {
        mac.persist(change)?;
        mac = Replica::open(&db, &pins)?;
        Record::load(&db)?.job(&crypto::public_key(&OLD))?;
        saved::chunk(&db, 0, &entry(0, &[1]), false)?;
        assert_eq!(
            db.query_row(
                "SELECT hash FROM sync_rotation_notice WHERE device=?1",
                [OLD],
                |r| r.get::<_, Digest>(0)
            )?,
            NEW
        );
    }
    Ok(())
}

#[test]
fn rotation_requires_both_the_installed_row_and_pin() -> Result<()> {
    for missing_pin in [false, true] {
        let db = Connection::open_in_memory()?;
        let pins = Pins::default();
        install(&db, &pins)?;
        let writer = Replica::open(&db, &pins)?;
        if missing_pin {
            let empty = Pins::default();
            let mut writer = writer;
            writer.pins = &empty;
            assert!(Record::default().save(&writer, &OLD, &sample_job(Value::Null), true).is_err());
        } else {
            db.execute("DELETE FROM sync_replica", [])?;
            assert!(Record::default().save(&writer, &OLD, &sample_job(Value::Null), true).is_err());
        }
        assert!(Record::load(&db)?.job(&crypto::public_key(&OLD)).is_err());
    }
    Ok(())
}

#[test]
fn rotation_journal_rejects_stale_writers_and_rolls_back_failed_cleanup() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    let stale = Replica::open(&db, &pins)?;
    let mut writer = Replica::open(&db, &pins)?;
    let mut record = Record::default();
    let mut job = sample_job(Value::Null);
    db.execute_batch("CREATE TEMP TRIGGER stop_write BEFORE INSERT ON sync_rotation WHEN new.slot=1 BEGIN SELECT RAISE(ABORT,'interrupted'); END")?;
    assert!(
        record
            .stage(&writer, &OLD, &mut job, &[vec![1], vec![2]])
            .is_err()
    );
    assert!(Record::load(&db)?.job(&crypto::public_key(&OLD))?.phase == Phase::Writing);
    assert!(saved::chunk(&db, 0, &entry(0, &[1]), false).is_ok());
    db.execute_batch("DROP TRIGGER stop_write")?;
    record.stage(&writer, &OLD, &mut job, &[vec![1], vec![2]])?;
    let first = Record::load(&db)?;
    writer.queue(vec![edit("during-rotation")], vec![])?;
    assert!(record.clear(&stale, RotationStep::Cancelled).is_err());
    job.next = 1;
    record.save(&writer, &OLD, &job, false)?;
    assert!(first.clear(&writer, RotationStep::Cancelled).is_err());
    let latest = Record::load(&db)?;
    assert_eq!(latest.job(&crypto::public_key(&OLD))?.next, 1);
    assert!(latest.job(&crypto::public_key(&NEW)).is_err());
    db.execute_batch("CREATE TEMP TRIGGER stop_cleanup BEFORE DELETE ON sync_rotation WHEN old.slot=1 BEGIN SELECT RAISE(ABORT,'interrupted'); END")?;
    assert!(latest.clear(&writer, RotationStep::Cancelled).is_err());
    assert!(saved::chunk(&db, 0, &entry(0, &[1]), false).is_ok());
    assert!(saved::chunk(&db, 1, &entry(1, &[1]), false).is_err());
    db.execute_batch("DROP TRIGGER stop_cleanup")?;
    latest.clear(&writer, RotationStep::Cancelled).unwrap();
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}
#[test]
#[ignore]
fn large_join_resumes_after_throttling() -> Result<()> {
    let base = sample(15000)?
        .base(&OLD, &NEW, crypto::random)?
        .bind(&LEASE)?;
    let bitmap = vec![0; base.directory.entries.len().div_ceil(8)];
    let mut received = BTreeSet::new();
    let mut download = crate::sync::replica::base::Download::default();
    for minute in 1..=3 {
        let mut requests = 0;
        let result = download.fetch(base.directory.base, &bitmap, |request| {
            if requests == 60 {
                return Err(crate::sync::Error::http_retry(429, Some(60)));
            }
            requests += 1;
            let n = number(&tuple::<2>(&request)?[1])? as usize;
            assert!(received.insert(n));
            Ok(array([base.index.clone(), bytes(&base.chunks[n])]))
        });
        eprintln!(
            "minute={minute} fetched={requests} unique={}",
            received.len()
        );
        match result {
            Ok(()) => {
                download.fetch(base.directory.base, &bitmap, |_| {
                    panic!("duplicate download")
                })?;
                let (directory, _) = download.open(base.directory.base, [42; 16], 2, &NEW)?;
                assert_eq!(directory.entries, base.directory.entries);
                assert_eq!(minute, 3);
                return Ok(());
            }
            Err(e) => assert_eq!(e, crate::sync::Error::http_retry(429, Some(60))),
        }
    }
    panic!("join did not complete");
}

#[test]
#[ignore]
fn maximum_join_download() -> Result<()> {
    let chunk = vec![3; CHUNK_PAYLOAD];
    let index = array([
        bytes(LEASE.id),
        uint(100000),
        bytes([1; 32]),
        uint(900),
        uint(49),
        array([]),
        array((0..998).map(|n| entry(n, &chunk))),
    ]);
    let hash = hash_value("index", &index);
    let mut cache = crate::sync::replica::base::Download::default();
    let mut received = BTreeSet::new();
    let start = std::time::Instant::now();
    for minute in 1..=16 {
        let mut budget = 60;
        let result = cache.fetch(hash, &[0; 12500], |request| {
            if budget == 0 {
                return Err(crate::sync::Error::http_retry(429, Some(60)));
            }
            budget -= 1;
            let n = number(&tuple::<2>(&request)?[1])?;
            assert!(received.insert(n));
            decode(
                &encode(&array([index.clone(), bytes(&chunk)])),
                2 * LOG_LIMIT,
            )
        });
        if minute < 16 {
            assert_eq!(result, Err(crate::sync::Error::http_retry(429, Some(60))));
        } else {
            result?;
        }
    }
    assert_eq!(received.len(), 949);
    eprintln!(
        "requests={} bytes={} elapsed={:?}",
        received.len(),
        received.len() * CHUNK_PAYLOAD,
        start.elapsed()
    );
    Ok(())
}

impl RotationBase {
    pub(in crate::sync::replica) fn part(&self, request: Value) -> Result<Value> {
        let [stage, n] = tuple(&request)?;
        assert_eq!(stage, &tuple::<7>(&self.index)?[0]);
        Ok(array([self.index.clone(), bytes(&self.chunks[number(n)? as usize])]))
    }
}

#[test]
#[ignore]
fn rotation_download_large_base() -> Result<()> {
    let image = sample(15000)?;
    let base = image.base(&OLD, &NEW, crypto::random)?.bind(&LEASE)?;
    let mut download = crate::sync::replica::base::Download::default();
    let mut received = 0;
    for minute in 1..=3 {
        let first = received;
        let result = download.rotation(&base.index, true, |request| {
            if received == first + 60 {
                return Err(crate::sync::Error::http_retry(429, Some(60)));
            }
            let n = number(&tuple::<2>(&request)?[1])? as usize;
            assert_eq!(n, received);
            received += 1;
            Ok(array([base.index.clone(), bytes(&base.chunks[n])]))
        });
        eprintln!("tabs=15000 minute={minute} first={first} requests={}", received - first);
        match result {
            Ok(map) => {
                assert_eq!(minute, 3);
                assert_eq!(received, base.chunks.len());
                assert_eq!(map.items, image.map.items);
                assert_eq!(map.bitmap, image.map.bitmap);
                let (directory, _) = download.open(base.directory.base, [42; 16], 2, &NEW)?;
                assert_eq!(directory.entries, base.directory.entries);
                return Ok(());
            }
            Err(error) => assert_eq!(error, crate::sync::Error::http_retry(429, Some(60))),
        }
    }
    panic!("rotation download did not complete")
}

#[test]
fn rotation_download_long_history() -> Result<()> {
    use crate::sync::replica::{RotationDownload, ack_test, receive};
    let (_, directory, pin) = ack_test::initial();
    let mut head = decode(&pin.stored.signed, LOG_LIMIT)?;
    let raw = encode(&array([array([text("membership"), bytes([0; 32])]), head.clone()]));
    let rotation = encode(&array([array([text("rotation")]), head.clone()]));
    let mut download = RotationDownload::default();
    let mut count = 0;
    for minute in 1..=2 {
        download.bind(pin.hash(), [1; 32], [2; 32], [9; 32]);
        let through = 1 + 62 * 128 + minute - 1;
        head.as_array_mut().unwrap()[0].as_array_mut().unwrap()[1] = uint(through);
        let first = count;
        let result = download.read(1, 1, |request| {
            if count == first + 60 {
                return Err(crate::sync::Error::http_retry(429, Some(60)));
            }
            let cursor = &tuple::<3>(&request)?[0];
            let after = if count == 0 { natural(cursor)? } else { receive::position(cursor)?.1 };
            assert_eq!(after, 1 + count * 128);
            count += 1;
            let proofs = array((after + 1..=after + 128).map(|n| {
                array([uint(n), bytes(if n == 1 + 62 * 128 { &rotation } else { &raw })])
            }));
            let next = array([bytes(directory.base), uint(after + 128), uint(1), bytes([255; 32])]);
            Ok(array([head.clone(), proofs, array([]), next, Value::Bool(false), Value::Null]))
        });
        eprintln!("pages=62 minute={minute} first={first} requests={}", count - first);
        if minute == 1 {
            assert_eq!(result, Err(crate::sync::Error::http_retry(429, Some(60))));
        } else {
            assert!(result?);
            assert_eq!(count, 62);
        }
    }
    assert!(download.read(1, 1, |_| panic!("proof fetched twice"))?);
    for (pin, tip) in [(pin.hash(), [3; 32]), ([4; 32], [3; 32])] {
        download.bind(pin, [1; 32], tip, [9; 32]);
        let result = download.read(1, 1, |request| {
            assert_eq!(tuple::<3>(&request)?[0], uint(1));
            Err(crate::sync::Error::network())
        });
        assert_eq!(result, Err(crate::sync::Error::network()));
    }
    Ok(())
}
