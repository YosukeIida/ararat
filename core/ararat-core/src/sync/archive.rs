use std::collections::{BTreeSet, HashMap};

use rusqlite::OptionalExtension;

use super::{Result, clock::Sample, invalid, records::Edit};
use crate::{model::Workspace, storage::Store};

pub(crate) struct CachedView {
    input: Workspace,
    derived: Option<Workspace>,
    stamps: HashMap<String, u64>,
    revision: (u64, i64),
    minute: u64,
    until: u64,
}

impl CachedView {
    fn matches(&self, workspace: &mut Workspace, revision: (u64, i64), minute: u64) -> bool {
        if minute < self.minute || minute >= self.until {
            return false;
        }
        if self.derived.is_some() {
            return revision == self.revision && *workspace == self.input;
        }
        if self
            .stamps
            .iter()
            .any(|(id, at)| workspace.last_selected.get(id).is_none_or(|new| new < at))
            || workspace
                .last_selected
                .iter()
                .any(|(id, at)| *at / 60_000 < self.minute && !self.stamps.contains_key(id))
        {
            return false;
        }
        let windows = std::mem::take(&mut workspace.windows);
        let stamps = std::mem::take(&mut workspace.last_selected);
        let same = *workspace == self.input;
        workspace.windows = windows;
        workspace.last_selected = stamps;
        same
    }
}

impl Store {
    pub fn snapshot_archive_view(&self, mut workspace: Workspace) -> Result<Workspace> {
        if !self.sync_enabled() {
            return Ok(workspace);
        }
        let Some(reading) = self.pins.as_ref().and_then(|p| p.clock()) else {
            return Ok(workspace);
        };
        let cache = self.archive.clone();
        self.sync_transaction(move |tx| {
            let raw: Option<Vec<u8>> = tx
                .query_row("SELECT sample FROM sync_time", [], |r| r.get(0))
                .optional()?;
            let sample: Option<Sample> = raw.as_deref().map(serde_json::from_slice).transpose()?;
            let Some(now) = sample.and_then(|s| s.corrected_time(&reading)) else {
                return Ok(workspace);
            };
            let minute = now / 60_000;
            let revision = (
                tx.total_changes(),
                tx.query_row("PRAGMA data_version", [], |r| r.get(0))?,
            );
            let mut cache = cache.lock().unwrap();
            let mut query =
                tx.prepare_cached("SELECT id, body FROM records WHERE kind='last_selected'")?;
            let mut rows = query.query([])?;
            workspace.last_selected.clear();
            while let Some(row) = rows.next()? {
                let body: String = row.get(1)?;
                workspace
                    .last_selected
                    .insert(row.get(0)?, serde_json::from_str(&body)?);
            }
            if let Some(entry) = cache.as_ref()
                && entry.matches(&mut workspace, revision, minute)
            {
                return Ok(entry.derived.clone().unwrap_or(workspace));
            }
            let mut pending = BTreeSet::new();
            let mut query = tx.prepare_cached(
                "SELECT intent FROM sync_outbox WHERE blob IS NULL ORDER BY ordinal",
            )?;
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                let raw: Vec<u8> = row.get(0)?;
                for edit in serde_json::from_slice::<Vec<Edit>>(&raw)? {
                    if edit.stamp.is_some() {
                        pending.insert(edit.key.id);
                    }
                }
            }
            let (view, first, next) = workspace
                .sync_archive_expiry(now, &pending)
                .map_err(|e| invalid(&e.0))?;
            let unchanged = minute < first && workspace == view;
            let stamps = if unchanged {
                workspace.windows.clear();
                std::mem::take(&mut workspace.last_selected)
            } else {
                HashMap::new()
            };
            *cache = Some(CachedView {
                input: workspace,
                stamps,
                derived: (!unchanged).then(|| view.clone()),
                revision,
                minute,
                until: if unchanged { first } else { next },
            });
            Ok(view)
        })
    }
}
