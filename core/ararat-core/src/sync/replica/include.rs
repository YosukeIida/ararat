use super::*;
use crate::storage::{Store, load};
use crate::sync::{initial::{self, review::Catalog}, store::local_keys};
use serde_json::{Value as Json, json};

impl Store {
    pub fn sync_kept_here(&self, kind: String, id: String) -> Result<bool> {
        self.sync_transaction(move |tx| Ok(tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_local_key WHERE kind=?1 AND id=?2)",
            [kind, id], |row| row.get(0),
        )?))
    }

    pub fn local_sync_rows(&self) -> Result<Json> {
        self.sync_transaction(|tx| {
            let saved = local_keys(tx)?;
            if saved.is_empty() { return Ok(json!([])); }
            let rows = records::project(&load(tx)?)?.into_iter().collect::<Vec<_>>();
            Ok(json!(Catalog::new(&rows)?.local_rows(&saved, &saved, &BTreeSet::new())))
        })
    }

    pub fn include_local(&self, selected: BTreeSet<Key>, approval: Option<String>) -> Result<Json> {
        self.with_replica(|mac| {
            if mac.retired() { return Err(invalid("Rejoin sync before sharing these items.")); }
            let tx = Transaction::new_unchecked(mac.db, TransactionBehavior::Immediate)?;
            mac.image.import_pending(&tx)?;
            let saved = local_keys(&tx)?;
            let local = load(&tx)?;
            let source = records::project(&local)?;
            let mut old = source.clone();
            let mut private = saved.clone();
            initial::exclude_local_edits(&mut old, &mut private)?;
            let mut previous = initial::remote_records(mac.state());
            for op in mac.image.queue.iter().flat_map(|intent| &intent.ops) {
                if let Some(body) = &op.body {
                    previous.insert(op.key.clone(), body.clone());
                } else {
                    previous.remove(&op.key);
                }
            }
            let mut large = BTreeSet::new();
            let (kept, batches) = loop {
                let mut kept = private.clone();
                for key in selected.intersection(&saved) {
                    if !matches!(key.kind.as_str(), "space" | "item") || !source.contains_key(key) { continue; }
                    kept.remove(key);
                    if key.kind == "item" {
                        kept.remove(&Key::v1("last_selected", &key.id));
                        if let Some(split) = local.outermost_split(&key.id) {
                            kept.remove(&Key::v1("item", &split));
                        }
                    }
                }
                kept.extend(large.iter().cloned());
                let mut send = source.clone();
                initial::exclude_local_edits(&mut send, &mut kept)?;
                send.retain(|key, body| !kept.contains(key) && (private.contains(key) || old.get(key) != Some(body)));
                let (batches, oversized) = initial::replica_batches(&send, &previous, &BTreeMap::new(), None, mac.state())?;
                if oversized.is_empty() { break (kept, batches); }
                large.extend(oversized);
            };
            let catalog = Catalog::new(&source.into_iter().collect::<Vec<_>>())?;
            let rows = catalog.local_rows(&saved, &kept, &large);
            let token = hex(&digest(&pack(&(mac.image.pin.hash(), &rows, &batches))?));
            if let Some(approved) = approval {
                if token != approved { return Err(invalid("Items changed. Review them again before sharing.")); }
                let edit = crypto::random()?;
                for ops in batches {
                    enqueue_captured(&tx, &Intent {
                        history: BTreeMap::new(),
                        edits: BTreeMap::from([(edit, (0..ops.len()).collect())]),
                        plan: Plan::Open,
                        id: crypto::random()?,
                        before: vec![None; ops.len()],
                        ops,
                        references: vec![],
                        action: Action::Edit,
                        local: BTreeMap::new(),
                        expires: 0,
                    })?;
                }
                for key in saved.difference(&kept) {
                    tx.execute("DELETE FROM sync_local_key WHERE kind=?1 AND id=?2", params![key.kind, key.id])?;
                }
                tx.commit()?;
            }
            Ok(json!({"rows":rows,"approval":token}))
        })
    }
}
