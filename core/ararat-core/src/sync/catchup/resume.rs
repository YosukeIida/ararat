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
    pub fn history_resume(&self, epoch: &Epoch, seconds: u64) -> Result<Option<u64>> {
        let (deployment, group) = (epoch.generation(), epoch.group());
        self.sync_transaction(move |tx| {
            let reset = tx.query_row(
                "SELECT reset FROM sync_range_limit WHERE deployment=?1 AND group_id=?2",
                [deployment, group], |row| row.get::<_, i64>(0),
            ).optional()?;
            Ok(reset.and_then(|at| u64::try_from(at).ok()).filter(|at| *at > seconds && *at - seconds <= 86400 && *at % 86400 == 0))
        })
    }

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
    pub(super) history: Option<Digest>,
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
        pins: Option<&Pins>,
        context: impl serde::Serialize,
    ) -> Result<Self> {
        let epoch = check.epoch;
        let platform = db.pins.clone();
        let mut expected = pins.cloned();
        let signer = digest(&public_key(&client.signing));
        let (identity, history, upload) = db.sync_transaction(move |tx| {
            let mirror = Pins::mirror(tx)?;
            let independent = platform.as_deref()
                .ok_or_else(|| invalid("Independent sync pins are unavailable"))?.read()?;
            let mut current = independent.as_deref().map(Pins::decode).transpose()?;
            let upload = Store::unconfirmed_digest(tx)?;
            if mirror != independent || crate::sync::store::is_fenced(tx)? {
                if current.as_ref().is_some_and(|p| p.device == signer)
                    || mirror.as_deref().map(Pins::decode).transpose()?.is_some_and(|p| p.device == signer) {
                    return Err(invalid("Independent sync pins fence this incarnation"));
                }
                return Ok(((mirror, independent, expected), None, upload));
            }
            if current.as_ref().is_some_and(|p| p.device != signer) {
                return Ok(((mirror, independent, expected), None, upload));
            }
            let history = if current.is_some() && expected == current {
                tx.execute_batch(crate::sync::store::HISTORY)?;
                Some(tx.query_row(
                    "INSERT OR REPLACE INTO temp.sync_history VALUES
                    (1, (SELECT data_version FROM pragma_data_version), randomblob(32), ?1) RETURNING token",
                    [mirror], |r| r.get::<_, Digest>(0),
                )?)
            } else {
                None
            };
            for pins in [&mut current, &mut expected].into_iter().flatten() {
                pins.generation = 0;
            }
            let normalized = current.map(|p| serde_json::to_vec(&p)).transpose()?;
            Ok(((None, normalized, expected), history, upload))
        })?;
        let scope = digest(&serde_json::to_vec(&(
            epoch.generation(),
            epoch.group(),
            epoch.epoch(),
            epoch.roster_tip(),
            epoch.base(),
            check.recovery_approval,
            identity,
            upload,
            context,
        ))?);
        let target = heads.iter().fold(0u64, |n, h| n.saturating_add(h.dot.seq));
        Ok(Self {
            history,
            db,
            key: &client.signing,
            scope,
            target,
        })
    }

    pub(super) fn range<T>(
        &self, check: &CatchUp<'_>, client: &Client<'_>, data: &Downloaded,
        read: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let seconds = client.request_time(check.relay_millis / 1000)?;
        if self.db.history_resume(check.epoch, seconds)?.is_some() {
            return Err(invalid(RANGE_LIMIT));
        }
        let result = read();
        if matches!(&result, Err(e) if e.0 == RANGE_LIMIT) {
            let (deployment, group) = (check.epoch.generation(), check.epoch.group());
            let reset = i64::try_from(seconds / 86400 + 1).ok().and_then(|day| day.checked_mul(86400))
                .ok_or_else(|| invalid("Relay time overflow"))?;
            self.persist(data, Some((deployment, group, reset)))?;
        }
        result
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

    pub(super) fn discard(&self) -> Result<()> {
        self.db.finish_check()
    }

    pub(super) fn save(&self, data: &Downloaded) -> Result<()> {
        self.persist(data, None)
    }

    fn persist(&self, data: &Downloaded, limit: Option<(Group, Group, i64)>) -> Result<()> {
        let mut body = Vec::new();
        ciborium::into_writer(data, &mut body)
            .map_err(|_| invalid("Cannot encode verified history"))?;
        let signature = sign(self.key, &self.statement(&body));
        self.db.sync_transaction(move |tx| {
            if let Some((deployment, group, reset)) = limit {
                tx.execute("INSERT OR REPLACE INTO sync_range_limit VALUES (1,?1,?2,?3)",
                    rusqlite::params![deployment, group, reset])?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO sync_resume VALUES (1,?1,?2)",
                rusqlite::params![body, signature.as_slice()],
            )?;
            Ok(())
        })
    }
}
