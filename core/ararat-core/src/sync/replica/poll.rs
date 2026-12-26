use super::*;
use crate::storage::{Store, StoreFailure};

#[derive(Default)]
pub(crate) struct PollCache {
    anchor: Option<Vec<u8>>,
    checked_copy: bool,
    pub(super) rotation: RotationDownload,
}

pub enum Receive<'a, 'db> {
    Quiet(Vec<Device>, Vec<Notice>, Option<(u64, Option<Limit>)>),
    Full(&'a mut Replica<'db>),
}

fn latest(db: &Connection) -> Result<(i64, Vec<u8>, Vec<u8>)> {
    Ok(db.query_row(
        "SELECT slot,image,anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
        [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?)
}

fn eligible(db: &Connection, pins: &dyn PinStorage, previous: &[u8], clock: impl FnOnce() -> Result<u64>) -> Result<Option<(Image, u64)>> {
    let (slot, raw, anchor) = latest(db)?;
    if slot != 0 || previous != anchor || pins.read()?.as_ref() != Some(&anchor) {
        return Ok(None);
    }
    let (image, ids, expires, _, _): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
    if !ids.is_empty() || expires != 0 || image.attempt.is_some() || image.receipt.is_some() || image.handoff.is_some() || image.replaced_by.is_some()
        || !matches!(image.recovery, Recovery::Normal)
        || image.contact.blocked_since.is_some()
        || image.anchor(&raw)? != anchor
        || db.query_row("SELECT EXISTS(SELECT 1 FROM sync_pages) OR EXISTS(
            SELECT 1 FROM sync_outbox WHERE status='state' AND ordinal>?1)",
            [image.imported], |row| row.get::<_, bool>(0))?
    {
        return Ok(None);
    }
    let now = clock()?;
    Ok(pace::idle(db, now)?.then_some((image, now)))
}

fn unchanged(image: &Image, reply: &Value) -> Result<bool> {
    let [head, proofs, rows, cursor, done, _] = tuple(reply)?;
    let revision = image.revision()?;
    Ok(list(proofs)?.is_empty() && list(rows)?.is_empty()
        && done.as_bool() == Some(true)
        && receive::position(cursor)? == (image.directory.base, revision, revision, [255; 32])
        && hash_value("manifest", head) == image.pin.hash())
}

fn schedule_image(db: &Connection, pins: &dyn PinStorage, previous: &[u8]) -> Result<Option<Image>> {
    let tx = db.unchecked_transaction()?;
    let (slot, raw, anchor) = latest(&tx)?;
    if slot != 0 || previous != anchor {
        return Ok(None);
    }
    let (mut image, ids, _, root, _): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
    if !ids.is_empty() || image.attempt.is_some() || image.receipt.is_some()
        || image.removed || image.replaced_by.is_some() || !matches!(image.recovery, Recovery::Normal)
        || image.anchor(&raw)? != anchor || Rows::verify_root(&tx, root).is_err()
    {
        return Ok(None);
    }
    tx.commit()?;
    if pins.read()?.as_ref() != Some(&anchor) || image.restored_copy(db, pins)? {
        return Err(invalid("Restored sync writer"));
    }
    image.import_pending(db)?;
    Ok(Some(image))
}

pub(super) fn schedule(
    db: &Connection, pins: &dyn PinStorage, verified: &VerifiedMap, previous: Option<&[u8]>,
    resumed: bool, clock: impl FnOnce() -> Result<u64>,
) -> Result<Option<u64>> {
    let clock = std::cell::LazyCell::new(clock);
    if !resumed && let Some(anchor) = previous {
        let version = || db.query_row("PRAGMA data_version", [], |row| row.get::<_, i64>(0));
        let before = version()?;
        if let Some(mut image) = schedule_image(db, pins, anchor)? {
            if !image.queue.iter().any(Intent::sendable_edit) { return Ok(None); }
            let now = clock.clone()?;
            if version()? == before && pins.read()?.as_deref() == Some(anchor) {
                return Ok(image.schedule(db, now, false)?.map(|at| at.saturating_sub(now)));
            }
        }
    }
    let mut replica = Replica::load_writer(db, pins, false, Some(verified))?;
    if replica.retired() || replica.review().is_some() || replica.forked()
        || !resumed && !replica.has_sendable_edits()
    {
        return Ok(None);
    }
    let now = clock.clone()?;
    Ok(replica.schedule(now, resumed)?.map(|at| at.saturating_sub(now)))
}

impl<'a> Replica<'a> {
    fn load_reloading(db: &'a Connection, pins: &'a dyn PinStorage, verified: &'a VerifiedMap, reload: &'a Reload<'a>) -> Result<Self> {
        let load = || Self::load_writer(db, pins, false, Some(verified));
        if latest(db)?.0 == 1 { reload(&mut || load().map(|_| ()))?; }
        Ok(Self { reload: Some(reload), ..load()? })
    }
}

impl Store {
    pub fn with_reloading_replica<T>(&self, reload: &Reload<'_>, run: impl FnOnce(&mut Replica<'_>) -> Result<T>) -> Result<T> {
        self.with_replica_connection(|db, pins| run(&mut Replica::load_reloading(db, pins, &self.verified_map, reload)?))
    }

    pub fn schedule_replica(&self, resumed: bool, clock: impl FnOnce() -> Result<u64>) -> Result<Option<u64>> {
        self.with_replica_connection(|db, pins| {
            let previous = self.last_receive.lock().unwrap().anchor.clone();
            schedule(db, pins, &self.verified_map, previous.as_deref(), resumed, clock)
        })
    }

    pub fn poll_replica<T>(
        &self, client: &Client<'_>, content: &Digest, read: &Digest, epoch: u64, periodic: bool,
        reload: &Reload<'_>, run: impl FnOnce(Receive<'_, '_>) -> Result<T>,
    ) -> Result<T> {
        self.with_replica_connection(|db, pins| {
            let mut last = self.last_receive.lock().unwrap();
            let mut first_page = None;
            if !periodic && let Some(anchor) = last.anchor.as_ref() {
                let version = || db.query_row("PRAGMA data_version", [], |row| row.get::<_, i64>(0));
                let before = version()?;
                if let Some((image, now)) = eligible(db, pins, anchor, || client.time())? {
                    let session = image.session(client, content, read, now, 128)?;
                    if session.epoch != epoch {
                        return Err(invalid("Invalid replica epoch"));
                    }
                    let request = array([uint(image.revision()?), uint(session.size), Value::Bool(false)]);
                    let reply = session.post(db, "page", encode(&request));
                    self.flush()?;
                    if version()? == before && pins.read()?.as_ref() == Some(anchor) {
                        let quiet = match &reply {
                            Ok(Reply::Data(page)) if unchanged(&image, page).unwrap_or(false)
                                && pace::midnight(client.request_time(now)?) == pace::midnight(now) => Some(None),
                            Ok(Reply::Wait(at)) => Some(Some((*at, image.send_status(db)?.limit))),
                            Err(error) if matches!(error.1, StoreFailure::TemporaryNetwork | StoreFailure::Http(429, _)) => {
                                return Err(error.clone());
                            }
                            _ => None,
                        };
                        if let Some(wait) = quiet {
                            let devices = image.pin.stored.members.iter().map(|(key, _)| digest(key)).collect();
                            #[cfg(feature = "test-counts")]
                            if wait.is_none() { UNCHANGED_RECEIVES.set(UNCHANGED_RECEIVES.get() + 1); }
                            return run(Receive::Quiet(devices, image.notices, wait));
                        }
                    }
                    first_page = Some((now, reply));
                }
            }
            let prior = last.anchor.take();
            #[cfg(feature = "test-counts")]
            FULL_RECEIVES.set(FULL_RECEIVES.get() + 1);
            let mut replica = Replica::load_reloading(db, pins, &self.verified_map, reload)?;
            replica.checked_copy = last.checked_copy && replica.anchor == prior;
            replica.first_page = first_page.filter(|_| replica.anchor == prior);
            replica.rotation_download = std::mem::take(&mut last.rotation);
            let result = run(Receive::Full(&mut replica));
            last.rotation = replica.rotation_download;
            let result = result?;
            last.checked_copy = replica.checked_copy;
            last.anchor = replica.anchor;
            Ok(result)
        })
    }
}

#[cfg(test)]
#[path = "poll_test.rs"]
mod tests;
