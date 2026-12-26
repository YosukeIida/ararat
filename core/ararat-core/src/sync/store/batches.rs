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
