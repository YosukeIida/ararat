use ararat_core::sync::{merge::Entry, wire::Key};

pub fn assert_activity(key: &Key, shown: u64, shared: u64, entries: &[Entry], now: u64) {
    let latest = entries.iter()
        .filter_map(|entry| entry.operation.body.as_deref())
        .map(|raw| serde_json::from_slice::<u64>(raw).unwrap())
        .filter(|minute| *minute <= now)
        .max();
    assert_eq!(shown, latest.unwrap_or(shared), "{key:?} at relay minute {now}");
}
