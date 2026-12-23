use super::*;

pub(crate) const INITIAL_BURST: u64 = 12;

pub(crate) fn paced_clock<'a>(
    client: &'a Client<'_>,
    renew_after: u64,
    renew: impl Fn(u64) -> SyncResult<()> + 'a,
) -> impl Fn() -> SyncResult<u64> + 'a {
    paced_clock_with_burst(client, renew_after, renew, INITIAL_BURST)
}

pub(crate) fn paced_clock_with_burst<'a>(
    client: &'a Client<'_>,
    renew_after: u64,
    renew: impl Fn(u64) -> SyncResult<()> + 'a,
    burst: u64,
) -> impl Fn() -> SyncResult<u64> + 'a {
    use std::{cell::Cell, time::Instant};
    let requests = Cell::new(0_u64);
    let last = Cell::new(Instant::now());
    let renewal = Cell::new(None::<u64>);
    move || {
        if requests.get() >= burst {
            #[cfg(test)]
            crate::sync_actions::cycle_test::advance(3000);
            #[cfg(not(test))]
            std::thread::sleep(
                std::time::Duration::from_secs(3).saturating_sub(last.get().elapsed()),
            );
        }
        let seconds = client.time()?;
        if renewal.get().is_some_and(|due| seconds >= due) {
            renew(seconds)?;
            renewal.set(Some(seconds.saturating_add(renew_after)));
        } else if renewal.get().is_none() {
            renewal.set(Some(seconds.saturating_add(renew_after)));
        }
        requests.set(requests.get().saturating_add(1));
        last.set(Instant::now());
        Ok(seconds)
    }
}
