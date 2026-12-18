use super::*;
use crate::sync::{
    catchup::CatchUp,
    snapshot::{self, Purpose, Snapshot},
    transport::{CUT_MOVED, Client, SNAPSHOT_CLEANUP},
};

impl Staged {
    pub fn needs_active_author(&self) -> bool {
        self.retired
    }

    pub fn needs_checkpoint(&self) -> bool {
        self.needs_active_author() || tail_due(self.raw.values().map(Vec::len))
    }
}

fn tail_due(lengths: impl ExactSizeIterator<Item = usize>) -> bool {
    lengths.len() >= 512 || lengths.map(|length| length + 128).sum::<usize>() >= 4 * wire::LOG_LIMIT
}

#[test]
fn count_and_charged_bytes_trigger_independently() {
    assert!(!tail_due([1024; 511].into_iter()));
    assert!(tail_due([1024; 512].into_iter()));
    assert!(!tail_due([wire::LOG_LIMIT - 129; 4].into_iter()));
    assert!(tail_due([wire::LOG_LIMIT - 128; 4].into_iter()));
}

fn unavailable(error: &storage::StoreError) -> bool {
    error.0 == "Relay request failed" || error.0.starts_with("Relay returned HTTP ")
}

impl Store {
    pub(crate) fn checkpoint_position(&self, stage: Group) -> Result<usize> {
        self.sync_transaction(move |tx| {
            Ok(tx.query_row(
                "INSERT INTO sync_checkpoint_progress VALUES (1, ?1, 0)
                 ON CONFLICT(only_row) DO UPDATE SET
                 uploaded = CASE WHEN stage = ?1 THEN uploaded ELSE 0 END, stage = ?1
                 RETURNING uploaded",
                [stage.as_slice()],
                |row| row.get::<_, u32>(0),
            )? as usize)
        })
    }

    pub(crate) fn checkpoint_uploaded(&self, stage: Group, position: usize) -> Result<()> {
        self.sync_transaction(move |tx| {
            if tx.execute(
                "UPDATE sync_checkpoint_progress SET uploaded = ?2 WHERE stage = ?1",
                params![stage.as_slice(), position as i64],
            )? != 1
            {
                return Err(invalid("Checkpoint upload changed"));
            }
            Ok(())
        })
    }

    fn check_checkpoint_cut(&self, staged: &Staged) -> Result<()> {
        let pins = staged.pins.clone();
        let history = staged.history;
        let platform = self.pins.clone();
        let known_cut = pins.heads == staged.checkpoint_cutoff;
        let frontier = staged.checkpoint_frontier;
        self.sync_transaction(move |tx| {
            if pins.generation != 0 {
                check_read_pins(tx, &Pins::check(tx, platform.as_deref())?, &pins, history,
                    "Checkpoint no longer matches the independent pins")?;
            }
            if Scope::read(tx)?.is_some() {
                if is_fenced(tx)? {
                    return Err(invalid("This sync incarnation is fenced"));
                }
                if known_cut && load_state(tx)?.frontier_digest() != frontier {
                    return Err(invalid(
                        "Signed checkpoint disagrees with the locally verified cut",
                    ));
                }
            }
            Ok(())
        })
    }

    fn checkpoint_snapshot(
        &self,
        client: &Client<'_>,
        epoch: &Epoch,
        staged: &Staged,
        lease: Option<Group>,
        now: u64,
    ) -> Result<Snapshot> {
        let target = crypto::digest(&serde_json::to_vec(&(
            staged.roster,
            staged.advertised,
            staged.state.heads(),
            crypto::public_key(&client.signing),
            lease,
        ))?);
        let prior = self.sync_transaction(move |tx| {
            Ok(tx
                .query_row(
                    "SELECT manifest, chunks FROM sync_checkpoint_upload WHERE target = ?1",
                    [target.as_slice()],
                    |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
                )
                .optional()?)
        })?;
        if let Some((manifest, chunks)) = prior {
            let saved = (|| -> Result<Snapshot> {
                let value = wire::decode(&chunks, chunks.len())?;
                let chunks = wire::list(&value)?
                    .iter()
                    .map(|v| Ok(wire::binary(v)?.to_vec()))
                    .collect::<Result<_>>()?;
                let snapshot = Snapshot { manifest, chunks };
                let verified = snapshot::verify(epoch, &snapshot, now)?;
                if verified.state().heads() != staged.state.heads()
                    || verified.state().frontier_digest() != staged.state.frontier_digest()
                {
                    return Err(invalid("Saved checkpoint disagrees with verified streams"));
                }
                Ok(snapshot)
            })();
            if let Ok(snapshot) = saved {
                return Ok(snapshot);
            }
            self.clear_checkpoint_upload()?;
        }
        let snapshot = snapshot::seal(
            epoch,
            staged.state(),
            Purpose::Periodic,
            crypto::random()?,
            &client.signing,
        )?;
        self.sync_transaction(move |tx| {
            let chunks = wire::encode(&wire::array(snapshot.chunks.iter().map(wire::bytes)));
            tx.execute("INSERT OR REPLACE INTO sync_checkpoint_upload (only_row,target,manifest,chunks) VALUES (1,?1,?2,?3)",
                params![target.as_slice(), snapshot.manifest, chunks])?;
            Ok(snapshot)
        })
    }

    fn release_checkpoint(&self, client: &Client<'_>, seconds: u64, id: Group) -> Result<()> {
        match client.release_initial(id, seconds) {
            Ok(()) => (),
            Err(error) if error.0 == "Relay returned HTTP 409" => (),
            Err(error) => return Err(error),
        }
        self.sync_transaction(move |tx| {
            tx.execute("DELETE FROM sync_checkpoint_release WHERE lease = ?1", [id])?;
            Ok(())
        })
    }

    pub fn maintain_checkpoint(
        &self,
        catchup: &CatchUp<'_>,
        client: &Client<'_>,
        staged: Staged,
        lease: Option<Group>,
    ) -> Result<Staged> {
        let force = match lease {
            Some(id) => self.sync_initial_needs_cut(id, &staged)?,
            None => {
                let pending = self.sync_transaction(|tx| {
                    Ok(tx
                        .query_row("SELECT lease FROM sync_checkpoint_release", [], |r| {
                            r.get::<_, Group>(0)
                        })
                        .optional()?)
                })?;
                if let Some(id) = pending {
                    self.release_checkpoint(client, catchup.relay_millis / 1000, id)?;
                }
                false
            }
        };
        if !staged.needs_checkpoint() && !force {
            self.clear_checkpoint_upload()?;
            return Ok(staged);
        }
        let epoch = catchup.epoch;
        let seconds = catchup.relay_millis / 1000;
        self.check_checkpoint_cut(&staged)?;
        let checkpoint = staged.advertised;
        let retry = self.sync_transaction(move |tx| {
            Ok(tx
                .query_row(
                    "SELECT retry_at FROM sync_checkpoint_retry WHERE checkpoint = ?1",
                    [checkpoint.as_slice()],
                    |row| row.get::<_, i64>(0),
                )
                .optional()?)
        })?;
        let retrying = retry.is_some();
        let pending = |staged: Staged| {
            if lease.is_some() && staged.needs_active_author() {
                Err(invalid(
                    "Waiting for a checkpoint signed by an active device.",
                ))
            } else if force {
                Err(invalid(
                    "Waiting for a checkpoint to verify the previous publication lease.",
                ))
            } else {
                Ok(staged)
            }
        };
        if retry.is_some_and(|at| at > seconds as i64) {
            return pending(staged);
        }
        let defer = |staged: Staged| {
            let retry_at = client
                .request_time(seconds)
                .unwrap_or(seconds)
                .saturating_add(300);
            self.sync_transaction(move |tx| {
                tx.execute(
                    "INSERT OR REPLACE INTO sync_checkpoint_retry VALUES (1, ?1, ?2)",
                    params![checkpoint.as_slice(), retry_at as i64],
                )?;
                Ok(())
            })?;
            pending(staged)
        };
        let current = || -> Result<CatchUp<'_>> {
            let relay_millis = client
                .request_time(seconds)?
                .checked_mul(1000)
                .ok_or_else(|| invalid("Relay time overflow"))?;
            Ok(CatchUp {
                relay_millis,
                ..*catchup
            })
        };
        let publish = |staged: &Staged, lease| {
            let snapshot =
                self.checkpoint_snapshot(client, epoch, staged, lease, catchup.relay_millis)?;
            client.publish_checkpoint(&snapshot, staged.roster, lease, seconds, Some(self))
        };

        match publish(&staged, lease) {
            Err(e)
                if lease.is_none()
                    && (e.0 == CUT_MOVED
                        || e.0 == "Relay returned HTTP 409"
                            && (staged.raw.len() >= 1024
                                || staged
                                    .raw
                                    .values()
                                    .map(|raw| raw.len() + 128)
                                    .sum::<usize>()
                                    >= 7 * wire::LOG_LIMIT
                                || staged.retired
                                || retrying)) =>
            {
                let mut acquired = client.acquire_initial(staged.roster, seconds);
                for _ in 0..88 {
                    if !acquired.as_ref().is_err_and(|e| e.0 == SNAPSHOT_CLEANUP) {
                        break;
                    }
                    acquired = client.acquire_initial(staged.roster, seconds);
                }
                let exclusive = match acquired {
                    Ok(lease) => lease,
                    Err(error) => {
                        let mut staged = staged;
                        staged.notice = Some(format!("Checkpoint delayed. {}", error.0));
                        return defer(staged);
                    }
                };
                let id = exclusive.id;
                self.sync_transaction(move |tx| {
                    tx.execute("INSERT INTO sync_checkpoint_release VALUES (1, ?1)", [id])?;
                    Ok(())
                })?;
                let result = (|| {
                    if exclusive.checkpoint != staged.advertised {
                        return Ok(None);
                    }
                    let fresh = client.with_renewal(&exclusive, seconds, |reader| {
                        current()?.extend_lease(reader, &staged, &exclusive.heads)
                    })?;
                    if !fresh.matches_lease(&exclusive) {
                        return Err(invalid("Exclusive checkpoint cut changed"));
                    }
                    if fresh.needs_checkpoint() {
                        self.check_checkpoint_cut(&fresh)?;
                        return Ok(publish(&fresh, Some(exclusive.id)).err());
                    }
                    Ok(None)
                })();
                self.release_checkpoint(client, seconds, id)?;
                match result {
                    Ok(None) => (),
                    Err(e) if !unavailable(&e) => return Err(e),
                    Err(e) | Ok(Some(e)) => {
                        let mut staged = staged;
                        staged.notice = Some(format!("Checkpoint delayed. {}", e.0));
                        return defer(staged);
                    }
                }
            }
            Err(error) => {
                let mut staged = staged;
                staged.notice = Some(format!("Checkpoint delayed. {}", error.0));
                return defer(staged);
            }
            Ok(_) => (),
        }
        let refreshed = current()?.receive(
            client,
            staged.pins.clone(),
            true,
            (lease.is_none() && staged.pins.generation != 0).then_some(self),
        )?;
        if refreshed.advertised == checkpoint {
            return Err(invalid("The new checkpoint is not available yet."));
        }
        self.clear_checkpoint_upload()?;
        Ok(refreshed)
    }

    fn clear_checkpoint_upload(&self) -> Result<()> {
        self.sync_transaction(|tx| {
            tx.execute_batch(
                "DELETE FROM sync_checkpoint_retry; DELETE FROM sync_checkpoint_progress; DELETE FROM sync_checkpoint_upload;",
            )?;
            Ok(())
        })
    }
}
