use super::*;
use crate::model::{ItemKind, Op, ProfileId, ProfileName, Record, SplitSide};
use crate::sync::replica::ack_test::{self, Pins};

struct Fixture {
    _dir: tempfile::TempDir,
    db: Connection,
    pins: Pins,
    workspace: Workspace,
}

fn fixture() -> Result<Fixture> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("workspace.sqlite");
    let (store, mut workspace) = crate::storage::Store::open(&path).map_err(|e| match e {
        crate::storage::OpenError::Store(e) => e,
        crate::storage::OpenError::NewerData => invalid("newer"),
    })?;
    let ops = vec![
        Op::Put(Record::ProfileName {
            directory: "Default".into(),
            value: ProfileName { name: "Personal".into(), user_renamed: true },
        }),
        Op::Put(Record::ProfileBinding { directory: "Default".into(), profile_id: ProfileId([4; 16]) }),
    ];
    store.write_confirmed(ops.clone())?;
    for op in &ops { workspace.apply(op); }
    let ops = workspace.create_space("w", "Home", "home").map_err(|e| invalid(&e.0))?;
    store.write_confirmed(ops)?;
    let ops = workspace.create_space("w", "Work", "work").map_err(|e| invalid(&e.0))?;
    store.write_confirmed(ops)?;
    let ops = workspace.show_space("w", "home").map_err(|e| invalid(&e.0))?;
    store.write_confirmed(ops)?;
    for i in 0..4 {
        let ops = workspace
            .create_tab("w", &format!("https://seed.test/{i}"))
            .map_err(|e| invalid(&e.0))?;
        store.write_confirmed(ops)?;
    }
    drop(store);
    let pins = Pins::default();
    let db = Connection::open(&path)?;
    ack_test::install(&db, &pins)?;
    Ok(Fixture { _dir: dir, db, pins, workspace })
}

fn records(db: &Connection) -> Result<Vec<(String, String, String)>> {
    let mut stmt = db.prepare("SELECT kind, id, body FROM records ORDER BY kind, id")?;
    Ok(stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<std::result::Result<_, _>>()?)
}

fn outbox(db: &Connection) -> Result<Vec<(String, Intent)>> {
    let mut stmt = db.prepare("SELECT status, intent FROM sync_outbox ORDER BY ordinal")?;
    let rows: Vec<(String, Vec<u8>)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<std::result::Result<_, _>>()?;
    rows.into_iter()
        .map(|(status, raw)| {
            let mut intent: Intent = unpack(&raw)?;
            let indices: BTreeSet<usize> =
                intent.edits.values().flat_map(|set| set.iter().copied()).collect();
            intent.id = [0; 16];
            intent.edits = BTreeMap::from([([0; 16], indices)]);
            Ok((status, intent))
        })
        .collect()
}

fn compare_writes(db: &Connection, batches: &[Vec<Op>]) -> Result<()> {
    let (new_rows, new_outbox) = {
        let tx = db.unchecked_transaction()?;
        for ops in batches {
            crate::sync::store::write(&tx, ops, None)?;
        }
        let result = (records(&tx)?, outbox(&tx)?);
        drop(tx);
        result
    };
    let (old_rows, old_outbox) = {
        let tx = db.unchecked_transaction()?;
        for ops in batches {
            crate::sync::store::write_captured(&tx, ops, None, None)?;
        }
        let result = (records(&tx)?, outbox(&tx)?);
        drop(tx);
        result
    };
    assert!(new_rows == old_rows);
    assert!(new_outbox == old_outbox);
    let tx = db.unchecked_transaction()?;
    for ops in batches {
        crate::sync::store::write(&tx, ops, None)?;
    }
    tx.commit()?;
    Ok(())
}

fn compare_write(db: &Connection, ops: &[Op]) -> Result<()> {
    compare_writes(db, &[ops.to_vec()])
}

fn write_new(db: &Connection, ops: &[Op]) -> Result<()> {
    let tx = db.unchecked_transaction()?;
    crate::sync::store::write(&tx, ops, None)?;
    tx.commit()?;
    Ok(())
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn pick(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn live_tabs(ws: &Workspace) -> Vec<String> {
    ws.items
        .values()
        .filter(|item| matches!(item.kind, ItemKind::Tab { .. }) && !ws.is_archived(&item.id))
        .map(|item| item.id.clone())
        .collect()
}

fn archived_tabs(ws: &Workspace) -> Vec<String> {
    ws.items
        .values()
        .filter(|item| matches!(item.kind, ItemKind::Tab { .. }) && ws.is_archived(&item.id))
        .map(|item| item.id.clone())
        .collect()
}

fn create(ws: &mut Workspace, prefix: &str, step: usize) -> Result<Vec<Op>> {
    ws.create_tab("w", &format!("{prefix}/{step}"))
        .map_err(|e| invalid(&e.0))
}

fn action(ws: &mut Workspace, rng: &mut Rng, step: usize) -> Result<Vec<Op>> {
    match rng.pick(10) {
        0..=4 => {
            let tabs = live_tabs(ws);
            if tabs.is_empty() {
                return create(ws, "https://fallback.test", step);
            }
            let id = tabs[rng.pick(tabs.len())].clone();
            ws.select_item_at("w", &id, 1_796_000_000_000 + step as u64 * 60_000)
                .map_err(|e| invalid(&e.0))
        }
        5 => create(ws, "https://made.test", step),
        6 => {
            let tabs = live_tabs(ws);
            if tabs.is_empty() {
                return create(ws, "https://move-fallback.test", step);
            }
            let id = tabs[rng.pick(tabs.len())].clone();
            let spaces: Vec<String> = ws.spaces.iter().map(|s| s.today.clone()).collect();
            let dest = spaces[rng.pick(spaces.len())].clone();
            match ws.move_item(&id, &dest, rng.pick(3), false) {
                Ok(ops) => Ok(ops),
                Err(_) => Ok(ws.move_item(&id, &dest, 0, false).map_err(|e| invalid(&e.0))?),
            }
        }
        7 => {
            let tabs = live_tabs(ws);
            if tabs.is_empty() {
                return create(ws, "https://archive-fallback.test", step);
            }
            let id = tabs[rng.pick(tabs.len())].clone();
            match ws.archive_item(&id) {
                Ok(ops) => Ok(ops),
                Err(_) => create(ws, "https://archive-create.test", step),
            }
        }
        8 => {
            let tabs = live_tabs(ws);
            if tabs.len() < 2 {
                return create(ws, "https://split-fallback.test", step);
            }
            let a = tabs[rng.pick(tabs.len())].clone();
            let b = tabs[rng.pick(tabs.len())].clone();
            if a == b {
                return create(ws, "https://split-one.test", step);
            }
            let clone = ws.clone();
            match ws.make_split(&a, &b, SplitSide::Right) {
                Ok((ops, _)) => Ok(ops),
                Err(_) => {
                    *ws = clone;
                    create(ws, "https://split-create.test", step)
                }
            }
        }
        _ => {
            let tabs = archived_tabs(ws);
            if tabs.is_empty() {
                let tabs = live_tabs(ws);
                if let Some(id) = tabs.first()
                    && let Ok(ops) = ws.archive_item(id) {
                    return Ok(ops);
                }
                return create(ws, "https://restore-fallback.test", step);
            }
            let id = tabs[rng.pick(tabs.len())].clone();
            match ws.restore_item("w", &id) {
                Ok(ops) => Ok(ops),
                Err(_) => create(ws, "https://restore-create.test", step),
            }
        }
    }
}

fn queue_pending_clear(db: &Connection, pins: &Pins, id: &str) -> Result<()> {
    let view = crate::storage::load(db)?;
    let mut replica = Replica::open(db, pins)?;
    replica.image.queue_clear(&[id.to_string()], &view)?;
    replica.save()
}

#[test]
fn selection_and_other_edits_match_the_full_capture_path_for_twenty_seeds() {
    for seed in 1..=20u64 {
        let Fixture { _dir, db, pins, mut workspace } = fixture().unwrap();
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut queued: BTreeSet<String> = BTreeSet::new();
        for step in 0..60usize {
            if rng.pick(6) == 0 {
                let archived = archived_tabs(&workspace);
                if let Some(id) = archived.iter().find(|id| !queued.contains(*id)) {
                    queue_pending_clear(&db, &pins, id).unwrap();
                    queued.insert(id.clone());
                }
            }
            let ops = action(&mut workspace, &mut rng, step).unwrap();
            compare_write(&db, &ops)
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e:?}"));
        }
        drop(db);
    }
}

#[test]
fn selection_write_does_not_read_other_records() -> Result<()> {
    let Fixture { _dir, db, pins: _, mut workspace } = fixture()?;
    let tabs = live_tabs(&workspace);
    let (a, b) = (tabs[0].clone(), tabs[1].clone());
    for (id, at) in [(&a, 1_900_000_000_000), (&b, 1_900_000_060_000)] {
        let ops = workspace.select_item_at("w", id, at).map_err(|e| invalid(&e.0))?;
        write_new(&db, &ops)?;
    }
    db.execute("INSERT INTO records(kind, id, body) VALUES('space', 'broken', '{')", [])?;
    let ops = workspace.select_item_at("w", &a, 1_900_000_120_000).map_err(|e| invalid(&e.0))?;
    let tx = db.unchecked_transaction()?;
    assert!(crate::sync::store::write_captured(&tx, &ops, None, None).is_err());
    drop(tx);
    write_new(&db, &ops)?;
    assert!(crate::storage::load(&db).is_err());
    Ok(())
}

#[test]
fn selection_write_excludes_local_keys() -> Result<()> {
    let Fixture { _dir, db, pins: _, mut workspace } = fixture()?;
    let current = workspace.selected("w").unwrap().to_string();
    db.execute("INSERT INTO sync_local_key VALUES('last_selected', ?1)", [&current])?;
    let ops = workspace
        .select_item_at("w", &current, 1_900_000_000_000)
        .map_err(|e| invalid(&e.0))?;
    compare_write(&db, &ops)?;
    assert!(outbox(&db)?.is_empty());
    Ok(())
}

#[test]
fn selection_write_keeps_the_fenced_removed_behavior() -> Result<()> {
    let Fixture { _dir, db, pins: _, mut workspace } = fixture()?;
    let tabs = live_tabs(&workspace);
    let current = workspace.selected("w").unwrap().to_string();
    let target = tabs.into_iter().find(|id| id != &current).unwrap();
    db.execute_batch("INSERT INTO sync_fence VALUES (1, 'removed'); INSERT INTO sync_removed VALUES (1);")?;
    let ops = workspace
        .select_item_at("w", &target, 1_900_000_000_000)
        .map_err(|e| invalid(&e.0))?;
    compare_write(&db, &ops)?;
    assert_eq!(outbox(&db)?.len(), 1);
    Ok(())
}

#[test]
fn selection_write_rolls_back_a_midway_failure_like_the_full_path() -> Result<()> {
    let Fixture { _dir, db, pins: _, mut workspace } = fixture()?;
    let tabs = live_tabs(&workspace);
    let current = workspace.selected("w").unwrap().to_string();
    let target = tabs.into_iter().find(|id| id != &current).unwrap();
    let ops = workspace
        .select_item_at("w", &target, 1_900_000_000_000)
        .map_err(|e| invalid(&e.0))?;
    db.execute_batch(&format!(
        "CREATE TRIGGER fail_second BEFORE INSERT ON records
         WHEN NEW.kind='last_selected' AND NEW.id='{target}'
         BEGIN SELECT RAISE(ABORT, 'interrupted'); END;"
    ))?;
    let before = (records(&db)?, outbox(&db)?);
    let new_error = {
        let tx = db.unchecked_transaction()?;
        let error = crate::sync::store::write(&tx, &ops, None).unwrap_err();
        drop(tx);
        error
    };
    assert!(records(&db)? == before.0 && outbox(&db)? == before.1);
    let old_error = {
        let tx = db.unchecked_transaction()?;
        let error = crate::sync::store::write_captured(&tx, &ops, None, None).unwrap_err();
        drop(tx);
        error
    };
    assert!(records(&db)? == before.0 && outbox(&db)? == before.1);
    assert_eq!(new_error, old_error);
    db.execute_batch("DROP TRIGGER fail_second")?;
    Ok(())
}

#[test]
fn selection_writes_in_one_transaction_keep_their_order() -> Result<()> {
    let Fixture { _dir, db, pins: _, mut workspace } = fixture()?;
    let tabs = live_tabs(&workspace);
    let (a, b) = (tabs[0].clone(), tabs[1].clone());
    let first = workspace.select_item_at("w", &a, 1_900_000_000_000).map_err(|e| invalid(&e.0))?;
    let second = workspace.select_item_at("w", &b, 1_900_000_060_000).map_err(|e| invalid(&e.0))?;
    compare_writes(&db, &[first, second])?;
    assert_eq!(outbox(&db)?.len(), 2);
    Ok(())
}

#[test]
fn selection_write_keeps_the_pending_clear_repair() -> Result<()> {
    let Fixture { _dir, db, pins, mut workspace } = fixture()?;
    let id = live_tabs(&workspace)[0].clone();
    let archive = workspace.archive_item(&id).map_err(|e| invalid(&e.0))?;
    write_new(&db, &archive)?;
    queue_pending_clear(&db, &pins, &id)?;
    let restore = workspace.restore_item("w", &id).map_err(|e| invalid(&e.0))?;
    compare_write(&db, &restore)?;
    let raw: Vec<u8> = db.query_row(
        "SELECT intent FROM sync_outbox ORDER BY ordinal DESC LIMIT 1",
        [],
        |r| r.get(0),
    )?;
    let intent: Intent = unpack(&raw)?;
    let restored = match intent.action {
        Action::Capture { restored, .. } => restored,
        _ => panic!("restore was not marked as a pending-clear repair"),
    };
    assert!(restored.contains(&id));
    Ok(())
}

fn schedule_rows(db: &Connection) -> Result<Vec<Vec<rusqlite::types::Value>>> {
    let mut values = Vec::new();
    for table in ["sync_pace", "sync_replica", "sync_rows", "sync_outbox", "records"] {
        let mut query = db.prepare(&format!("SELECT * FROM {table} ORDER BY 1,2"))?;
        let columns = query.column_count();
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            values.push((0..columns).map(|i| row.get(i)).collect::<rusqlite::Result<_>>()?);
        }
    }
    Ok(values)
}

#[test]
fn scheduling_captured_edits_matches_full_load() -> Result<()> {
    for seed in [124, 78523, 20261223] {
        let Fixture { _dir, db, pins, mut workspace } = fixture()?;
        let anchor = pins.read()?.unwrap();
        let mut rng = Rng(seed);
        let runtime = ReplicaRuntime::default();
        for step in 0..32 {
            let ops = action(&mut workspace, &mut rng, step)?;
            write_new(&db, &ops)?;
            let mut full = Connection::open_in_memory()?;
            rusqlite::backup::Backup::new(&db, &mut full)?
                .run_to_completion(128, std::time::Duration::ZERO, None)?;
            let now = 1796000000 + step as u64;
            let clock = || if step % 9 == 8 { Err(invalid("No relay time")) } else { Ok(now) };
            let fast = poll::schedule(&db, &pins, &runtime, Some(&anchor), false, clock);
            let expected = poll::schedule(&full, &pins, &runtime, None, false, clock);
            assert_eq!(fast, expected, "seed {seed} step {step}");
            assert_eq!(schedule_rows(&db)?, schedule_rows(&full)?);
            assert_eq!(pins.read()?.as_ref(), Some(&anchor));
        }
    }
    Ok(())
}

#[test]
fn scheduling_checks_the_journal_without_decoding_verified_values() -> Result<()> {
    let Fixture { _dir, db, pins, mut workspace } = fixture()?;
    let ops = create(&mut workspace, "https://example.test", 1)?;
    write_new(&db, &ops)?;
    let anchor = pins.read()?.unwrap();
    let runtime = ReplicaRuntime::default();
    let run = |previous| poll::schedule(&db, &pins, &runtime, previous, false, || Ok(1796000000));
    journal::DECODED.set(0);
    assert!(run(Some(&anchor))?.is_some());
    assert_eq!(journal::DECODED.get(), 0);
    run(None)?;
    let count: i64 = db.query_row("SELECT count(*) FROM sync_rows", [], |row| row.get(0))?;
    assert!(count > 0);
    assert_eq!(journal::DECODED.get(), count as usize);
    for sql in ["UPDATE sync_rows SET v=x'ff'", "DELETE FROM sync_rows"] {
        db.execute(sql, [])?;
        assert_eq!(run(Some(&anchor)).unwrap_err(), run(None).unwrap_err());
    }
    Ok(())
}

#[test]
fn scheduling_rechecks_other_writes_during_clock_request() -> Result<()> {
    let Fixture { _dir, db, pins, mut workspace } = fixture()?;
    write_new(&db, &create(&mut workspace, "https://example.test", 1)?)?;
    let other = Connection::open(db.path().unwrap())?;
    let error = poll::schedule(&db, &pins, &ReplicaRuntime::default(), pins.read()?.as_deref(), false, || {
        other.execute("DELETE FROM sync_rows", [])?;
        Ok(1796000000)
    }).unwrap_err();
    assert_eq!(error, invalid("Damaged sync journal"));
    Ok(())
}
