use super::*;
use super::super::ack_test::{Pins, install};

const NOW: u64 = 1796000000;

fn eligible(db: &Connection, pins: &Pins, anchor: &[u8], now: u64) -> Result<Option<Image>> {
    Ok(super::eligible(db, pins, anchor, || Ok(now))?.map(|(image, _)| image))
}

fn setup() -> Result<(Connection, Pins, Vec<u8>)> {
    let db = Connection::open_in_memory()?;
    let pins = Pins::default();
    install(&db, &pins)?;
    db.execute_batch("CREATE TABLE sync_outbox(ordinal INTEGER PRIMARY KEY,status TEXT,intent BLOB);
        INSERT INTO sync_pace(slot,retry,times) VALUES(1,0,x'80');")?;
    db.execute("UPDATE sync_pace SET times=?1", [pack(&[NOW])?])?;
    let anchor = pins.read()?.unwrap();
    assert!(eligible(&db, &pins, &anchor, NOW)?.is_some());
    Ok((db, pins, anchor))
}

#[test]
fn pending_work_prevents_a_quiet_receive() -> Result<()> {
    for sql in [
        "UPDATE sync_replica SET slot=1",
        "INSERT INTO sync_outbox VALUES(1,'state',NULL)",
        "INSERT INTO sync_pages VALUES(-1,x'')",
        "INSERT INTO sync_pages VALUES(0,x'')",
        "INSERT INTO sync_pages VALUES(1,x'')",
        "UPDATE sync_pace SET retry=1",
        "UPDATE sync_pace SET stale=1",
        "UPDATE sync_pace SET daily='pages'",
    ] {
        let (db, pins, anchor) = setup()?;
        db.execute(sql, [])?;
        assert!(eligible(&db, &pins, &anchor, NOW)?.is_none(), "{sql}");
    }
    let (db, pins, anchor) = setup()?;
    assert!(eligible(&db, &pins, &anchor, NOW + 86400)?.is_none());
    assert!(eligible(&db, &pins, &[], NOW)?.is_none());
    assert!(eligible(&db, &Pins::default(), &anchor, NOW)?.is_none());
    let reservation = array([array([uint(1), uint(2), uint(3), uint(4), bytes([7;16]), uint(NOW+1)]), Value::Null]);
    db.execute("UPDATE sync_pace SET reservation=?1", [encode(&reservation)])?;
    assert!(eligible(&db, &pins, &anchor, NOW)?.is_none());
    assert!(eligible(&db, &pins, &anchor, NOW+1)?.is_some());
    Ok(())
}

#[test]
fn recovery_and_unfinished_sends_require_the_full_journal() -> Result<()> {
    for case in ["stopped", "matching", "fork", "restore", "expires", "attempt", "receipt", "send", "held", "dependent", "expiry"] {
        let (db, pins, _) = setup()?;
        let mut mac = Replica::open(&db, &pins)?;
        match case {
            "stopped" => mac.image.recovery = Recovery::Stopped(StopReason::ClockConflict, 1),
            "matching" => mac.image.recovery = Recovery::Matching { floor: 1, edits: 0, confirmed: false },
            "fork" => mac.image.recovery = Recovery::Fork(vec![]),
            "restore" => mac.image.contact.blocked_since = Some(NOW - 23*86400),
            "expires" => {}
            "attempt" => {
                let batch = array([uint(1),uint(2),uint(3),uint(4),uint(5),uint(6)]);
                let proof = array([array([batch, Value::Null]),Value::Null]);
                mac.image.attempt = Some(encode(&array([proof, Value::Null])));
            }
            "receipt" => mac.image.receipt = Some((1, [0;32])),
            _ => {
                mac.image.queue_clear(&["x".into()], &Workspace::default())?;
                let intent = mac.image.queue.front_mut().unwrap();
                match case {
                    "held" => intent.plan = Plan::Oversized,
                    "dependent" => intent.plan = Plan::Dependent,
                    "expiry" => { intent.action = Action::Expire(NOW); intent.edits.clear(); }
                    _ => {}
                }
            }
        }
        if matches!(case, "restore" | "expires") {
            let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica", [], |r| r.get(0))?;
            let (_, ids, _, root, refresh): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
            let expires = if case == "expires" { NOW } else { 0 };
            let raw = pack(&(&mac.image, ids, expires, root, refresh))?;
            let anchor = mac.image.anchor(&raw)?;
            pins.compare_and_set(mac.anchor.as_deref(), &anchor)?;
            db.execute("UPDATE sync_replica SET image=?1,anchor=?2",params![raw,anchor])?;
        } else {
            mac.save()?;
        }
        assert!(eligible(&db, &pins, &pins.read()?.unwrap(), NOW)?.is_none(), "{case}");
    }
    Ok(())
}

#[test]
fn only_a_complete_empty_page_with_the_pinned_head_and_base_is_current() -> Result<()> {
    let (db, pins, anchor) = setup()?;
    let image = eligible(&db, &pins, &anchor, NOW)?.unwrap();
    let head = decode(&image.pin.stored.signed, LOG_LIMIT)?;
    let page = [head, array([]), array([]), array([bytes(image.directory.base),uint(1),uint(1),bytes([255;32])]), Value::Bool(true),Value::Null];
    assert!(unchanged(&image, &array(page.clone()))?);
    for (index, value) in [
        (1, array([Value::Null])),
        (2, array([Value::Null])),
        (3, array([bytes([9;32]),uint(1),uint(1),bytes([255;32])])),
        (3, array([bytes(image.directory.base),uint(1),uint(2),bytes([255;32])])),
        (4, Value::Bool(false)),
    ] {
        let mut changed = page.clone();
        changed[index] = value;
        assert!(!unchanged(&image, &array(changed))?);
    }
    for field in ["roster", "revision", "root"] {
        let mut changed = page.clone();
        let (mut manifest, _, _) = super::super::ack_test::initial();
        match field {
            "roster" => {
                let mut scope = tuple::<6>(&manifest.scope)?.clone();
                scope[5] = bytes([10; 32]);
                manifest.scope = array(scope);
            }
            "revision" => { manifest.revision += 1; manifest.parent = Some(image.pin.hash()); }
            _ => manifest.root[0] ^= 1,
        }
        changed[0] = manifest.sign(&[45; 32]).unwrap();
        assert!(!unchanged(&image, &array(changed))?);
    }
    Ok(())
}

#[test]
fn changed_image_base_fails_anchor_then_root_verification() -> Result<()> {
    let (db, pins, original) = setup()?;
    let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica", [], |r| r.get(0))?;
    let (mut image, ids, expires, root, refresh): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
    image.directory.base[0] ^= 1;
    let raw = pack(&(&image, ids, expires, root, refresh))?;
    db.execute("UPDATE sync_replica SET image=?1", [&raw])?;
    assert!(eligible(&db,&pins,&original,NOW)?.is_none());
    assert_eq!(Replica::open(&db,&pins).err().unwrap().0,"Damaged sync journal");
    let anchor = image.anchor(&raw)?;
    pins.compare_and_set(Some(&original), &anchor)?;
    db.execute("UPDATE sync_replica SET anchor=?1", [&anchor])?;
    assert_eq!(Replica::open(&db,&pins).err().unwrap().0,"Invalid verified cache");
    Ok(())
}
