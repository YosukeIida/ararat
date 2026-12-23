use super::*;
#[test]
fn unrotated_join_resumes_the_overlay_cursor() -> Result<()> {
    let (_, directory, pin) = crate::sync::replica::ack_test::initial();
    let mut head = decode(&pin.stored.signed, LOG_LIMIT)?;

    let mut sent = 0;
    let mut pages = Pages::default();
    for minute in 1..=4 {
        let through = 1 + if minute == 1 { 61 } else { 62 } * 128;
        head.as_array_mut().unwrap()[0].as_array_mut().unwrap()[1] = uint(through);
        let mut budget = 60;
        let result = download_pages(&mut pages, directory.base, 1, |request| {
            if budget == 0 {
                return Err(StoreError::http_retry(429, Some(60)));
            }
            budget -= 1;
            sent += 1;
            let cursor = &tuple::<3>(&request)?[0];
            let (_, after, _, last) = receive::position(cursor)?;
            if after < through {
                let proofs = array((after + 1..=after + 128).map(|n| array([uint(n), bytes([1])])));
                let next = array([
                    bytes(directory.base),
                    uint(after + 128),
                    uint(0),
                    bytes(last),
                ]);
                return Ok(array([
                    head.clone(),
                    proofs,
                    array([]),
                    next,
                    Value::Bool(false),
                    Value::Null,
                ]));
            }
            let offset = u32::from_be_bytes(last[..4].try_into().unwrap());
            let key = |n: u32| {
                let mut key = [0; 32];
                key[..4].copy_from_slice(&n.to_be_bytes());
                key
            };
            let items = array(
                (offset + 1..=offset + 128).map(|n| array([uint(1), bytes(key(n)), bytes([1])])),
            );
            let done = offset + 128 == 128 * 121;
            let next = array([
                bytes(directory.base),
                uint(through),
                uint(if done { through } else { 1 }),
                bytes(if done { [255; 32] } else { key(offset + 128) }),
            ]);
            Ok(array([
                head.clone(),
                array([]),
                items,
                next,
                Value::Bool(done),
                Value::Null,
            ]))
        });
        eprintln!("minute={minute} pages sent={sent}");
        match result {
            Ok(_) => {
                assert_eq!(pages.rows.len(), 128 * 121);
                assert_eq!(pages.proofs.len(), 128 * 62);
                assert_eq!(sent, 183);
                return Ok(());
            }
            Err(e) => assert_eq!(e, StoreError::http_retry(429, Some(60))),
        }
    }
    panic!("overlay did not finish")
}

#[test]
fn pairing_binds_only_outstanding_deletions_at_the_sponsor_revision() -> Result<()> {
    let directory = Directory {
        base: [0; 32],
        entries: vec![
            ([1; 32], uint(1), Some(2)),
            ([2; 32], uint(2), Some(3)),
            ([3; 32], uint(3), Some(4)),
            ([4; 32], uint(4), None),
        ],
    };
    let overlay = Deletions::from([([2; 32], (uint(5), 5)), ([5; 32], (uint(6), 2))]);
    let expected = Deletions::from([([2; 32], (uint(5), 5)), ([3; 32], (uint(3), 4))]);
    assert_eq!(
        pairing_deletions(&directory, &[0x40], &overlay, 2, 7)?,
        (deletion_digest(&expected), 3)
    );
    assert_eq!(
        pairing_deletions(&directory, &[0x40], &overlay, 5, 7)?,
        (deletion_digest(&Deletions::new()), 7)
    );
    Ok(())
}

#[test]
fn deletion_history_resumes_after_each_interruption() -> Result<()> {
    use std::cell::Cell;
    let genesis =
        crate::sync::membership::Genesis::generate("https://example.com".into(), [1; 16])?;
    let epoch = genesis.epoch()?;
    let (_, _, pin) = crate::sync::replica::ack_test::initial();
    let signed = decode(&pin.stored.signed, LOG_LIMIT)?;
    let proof = bytes(encode(&array([
        array([text("membership"), bytes([0; 32])]),
        signed,
    ])));
    let mut download = JoinDownload::default();
    let cursor = Cell::new(0);
    for error in [
        StoreError::http_retry(429, Some(60)),
        StoreError::network(),
        StoreError("paused".into(), StoreFailure::JoinPending),
    ] {
        let pause = download.restored.after + 128;
        let get = |route: &str, request: Value| {
            assert_eq!(route, "page");
            let after = number(&tuple::<3>(&request)?[0])?;
            assert_eq!(after, cursor.get());
            if after == pause {
                return Err(error.clone());
            }
            cursor.set(after + 128);
            let batch = array((after + 1..=after + 128).map(|n| array([uint(n), proof.clone()])));
            Ok(array([
                Value::Null,
                batch,
                array([]),
                Value::Null,
                Value::Bool(false),
                Value::Null,
            ]))
        };
        let missing = BTreeMap::from([([1; 32], Value::Null)]);
        assert_eq!(
            pairing_history(
                &get,
                epoch.roster(),
                1,
                512,
                &mut download.restored,
                Some(missing),
                None
            ),
            Err(error.clone())
        );
        assert_eq!(download.restored.after, cursor.get());
    }
    assert_eq!(download.restored.after, 384);
    download.restart_pages();
    assert_eq!(download.restored.after, 0);
    Ok(())
}
