use super::*;
pub(super) use records::units;

pub(super) fn fits(overhead: usize, bytes: usize, count: usize) -> bool {
    let extra = match count {
        0..=23 => 0,
        24..=255 => 1,
        256..=65535 => 2,
        _ => 4,
    };
    overhead + bytes + extra <= wire::LOG_LIMIT - 4
}

pub(super) fn cut(
    tx: &Transaction<'_>,
    ordinal: i64,
    edits: &[Edit],
    lengths: &[usize],
    log: &mut Log,
    state: &LogState,
) -> Result<bool> {
    let operations = std::mem::take(&mut log.operations);
    let mut offset = 0;
    let groups: Vec<_> = lengths
        .iter()
        .map(|len| {
            let start = offset;
            offset += len;
            &operations[start..offset]
        })
        .collect();
    let overhead = wire::encode(&log.value()).len();
    let mut bytes = 0;
    let mut prefix = Vec::new();
    let mut rest = Vec::new();
    for unit in units(edits, &rebase::shared_view(&storage::load(tx)?, state)?)? {
        let size = unit
            .iter()
            .flat_map(|&i| groups[i])
            .map(|op| wire::encode(&op.value()).len())
            .sum::<usize>();
        let count = unit.iter().map(|&i| lengths[i]).sum();
        if !fits(overhead, size, count) {
            return Ok(false);
        }
        if rest.is_empty() && fits(overhead, bytes + size, log.operations.len() + count) {
            bytes += size;
            for i in unit {
                prefix.push(&edits[i]);
                log.operations.extend_from_slice(groups[i]);
            }
        } else {
            rest.extend(unit.into_iter().map(|i| &edits[i]));
        }
    }
    make_room(tx, ordinal, 1)?;
    tx.execute(
        "UPDATE sync_outbox SET intent = ?1 WHERE ordinal = ?2",
        params![serde_json::to_vec(&prefix)?, ordinal],
    )?;
    tx.execute(
        "INSERT INTO sync_outbox (ordinal,intent) VALUES (?1,?2)",
        params![ordinal + 1, serde_json::to_vec(&rest)?],
    )?;
    Ok(true)
}

pub(super) fn make_room(tx: &Transaction<'_>, ordinal: i64, count: i64) -> Result<()> {
    tx.execute(
        "UPDATE sync_outbox SET ordinal = -ordinal WHERE ordinal > ?1",
        [ordinal],
    )?;
    tx.execute(
        "UPDATE sync_outbox SET ordinal = ?1 - ordinal WHERE ordinal < 0",
        [count],
    )?;
    tx.execute(
        "UPDATE sync_visit_boundary SET ordinal = ordinal + ?2 WHERE ordinal >= ?1",
        [ordinal, count],
    )?;
    Ok(())
}
