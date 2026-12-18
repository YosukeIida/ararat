use super::*;
use crate::sync::crypto::{public_key, sign, verify};
use rusqlite::OptionalExtension;

#[derive(Clone)]
pub struct CheckProgress {
    pub step: &'static str,
    pub checked: u64,
    pub target: u64,
    pub waiting: Option<String>,
}

impl Store {
    pub fn sync_check_progress(&self) -> Option<CheckProgress> {
        self.check_progress.lock().unwrap().clone()
    }

    pub fn check_waiting(&self, reason: &str) {
        if let Some(progress) = self.check_progress.lock().unwrap().as_mut() {
            progress.waiting = Some(reason.to_owned());
        }
    }

    pub fn finish_check(&self) -> Result<()> {
        self.sync_transaction(|tx| {
            tx.execute("DELETE FROM sync_resume", [])?;
            Ok(())
        })?;
        self.check_progress.lock().unwrap().take();
        Ok(())
    }
}

pub(super) struct Journal<'a> {
    db: &'a Store,
    key: &'a Device,
    scope: Digest,
    target: u64,
}

impl<'a> Journal<'a> {
    pub(super) fn new(
        db: &'a Store,
        client: &'a Client<'_>,
        check: &CatchUp<'_>,
        heads: &[Head],
        context: impl serde::Serialize,
    ) -> Result<Self> {
        let epoch = check.epoch;
        let mirror = db.sync_transaction(|tx| Pins::mirror(tx))?;
        let scope = digest(&serde_json::to_vec(&(
            epoch.generation(),
            epoch.group(),
            epoch.epoch(),
            epoch.roster_tip(),
            epoch.base(),
            check.recovery_approval,
            mirror,
            db.independent_pins()?,
            context,
        ))?);
        let target = heads.iter().fold(0u64, |n, h| n.saturating_add(h.dot.seq));
        Ok(Self {
            db,
            key: &client.signing,
            scope,
            target,
        })
    }

    fn statement(&self, body: &[u8]) -> Value {
        array([
            text("ararat/local/history-resume/v1"),
            bytes(self.scope),
            bytes(digest(body)),
        ])
    }

    pub(super) fn load(&self, bound: u64, heads: &[Head]) -> Result<Option<Downloaded>> {
        let row = self.db.sync_transaction(|tx| {
            Ok(tx
                .query_row(
                    "SELECT body, signature FROM sync_resume WHERE only_row=1",
                    [],
                    |r| Ok((r.get::<_, Vec<u8>>(0).ok(), r.get::<_, Vec<u8>>(1).ok())),
                )
                .optional()?)
        })?;
        if let Some((Some(body), Some(signature))) = row
            && let Ok(sig) = signature.as_slice().try_into()
            && verify(&public_key(self.key), &self.statement(&body), sig).is_ok()
            && let Ok(data) = ciborium::from_reader::<Downloaded, _>(&body[..])
            && data.target.iter().all(|old| {
                heads.iter().any(|new| {
                    old == new
                        || old.dot.device == new.dot.device
                            && old.dot.epoch == new.dot.epoch
                            && old.dot.seq < new.dot.seq
                })
            })
            && data.state.high_water().millis <= bound.saturating_add(300_000)
        {
            return Ok(Some(data));
        }
        Ok(None)
    }

    pub(super) fn progress(&self, step: &'static str, checked: u64, target: Option<u64>) {
        *self.db.check_progress.lock().unwrap() = Some(CheckProgress {
            step,
            checked,
            target: target.unwrap_or(self.target),
            waiting: None,
        });
    }

    pub(super) fn save(&self, data: &Downloaded) -> Result<()> {
        let mut body = Vec::new();
        ciborium::into_writer(data, &mut body)
            .map_err(|_| invalid("Cannot encode verified history"))?;
        let signature = sign(self.key, &self.statement(&body));
        self.db.sync_transaction(move |tx| {
            tx.execute(
                "INSERT OR REPLACE INTO sync_resume VALUES (1,?1,?2)",
                rusqlite::params![body, signature.as_slice()],
            )?;
            Ok(())
        })
    }
}
