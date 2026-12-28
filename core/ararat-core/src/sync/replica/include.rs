use super::*;
use crate::storage::{Store, load};
use crate::sync::{initial::{self, review::Catalog}, store::local_keys};
use serde_json::{Value as Json, json};

impl Store {
    pub fn sync_kept_here(&self, kind: String, id: String) -> Result<bool> {
        let Some(path) = &self.path else { return Ok(false) };
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(std::time::Duration::ZERO)?;
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_local_key WHERE kind=?1 AND id=?2)",
            [kind, id], |row| row.get(0),
        )?)
    }

    pub fn local_sync_rows(&self) -> Result<Json> {
        self.sync_transaction(|tx| {
            let saved = local_keys(tx)?;
            if saved.is_empty() { return Ok(json!([])); }
            let rows = records::project(&load(tx)?)?;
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
            let catalog = Catalog::new(&source)?;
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
                    if !matches!(key.kind.as_str(), "space" | "item" | "routing_rule" | "routing_default" | "settings")
                        || (key.kind != "settings" && !source.contains_key(key)) || catalog.deleted_profile(key) { continue; }
                    kept.remove(key);
                    if key.kind == "item" {
                        kept.remove(&Key::v1("last_selected", &key.id));
                        for split in local.ancestors(&key.id).filter(|i| matches!(i.kind, crate::model::ItemKind::Split { .. })) {
                            kept.remove(&Key::v1("item", &split.id));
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
            let mut rows = catalog.local_rows(&saved, &kept, &large);
            for row in &mut rows {
                if row["kept"] == true { continue; }
                let key: Key = serde_json::from_value(row["key"].clone())?;
                if !matches!(key.kind.as_str(), "space" | "item") { continue; }
                let Some(raw) = previous.get(&key) else { continue };
                let shared: Json = serde_json::from_slice(raw)?;
                if let Some(name) = shared["title"].as_str().or(shared["kind"]["saved_title"].as_str())
                    && row["name"] != name {
                    row["replaces_name"] = json!(name);
                }
                if shared["kind"]["url"].is_string() && shared["kind"]["url"] != row["url"] {
                    row["replaces_url"] = shared["kind"]["url"].clone();
                }
            }
            let token = hex(&digest(&pack(&(&rows, &batches))?));
            if let Some(approved) = approval {
                if token != approved { return Err(invalid("Items changed. Review them again before sharing.")); }
                let edit = crypto::random()?;
                for mut ops in batches {
                    let mut references = vec![];
                    for op in &mut ops {
                        if !private.contains(&op.key) || !records::entity(&op.key.kind) { continue; }
                        if op.verb == Verb::Put || op.key.kind != "item" { references.push(op.key.clone()); }
                        op.verb = Verb::Create;
                    }
                    enqueue_captured(&tx, &Intent {
                        history: BTreeMap::new(),
                        edits: BTreeMap::from([(edit, (0..ops.len()).collect())]),
                        plan: Plan::Open,
                        id: crypto::random()?,
                        before: vec![None; ops.len()],
                        references,
                        ops,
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

impl Image {
    pub(super) fn keep_includes_without_profile(&mut self, tx: &Transaction<'_>, obsolete: &mut BTreeSet<Key>) -> Result<()> {
        let mut kept = BTreeSet::new();
        for intent in self.queue.iter().filter(|i| !i.references.is_empty()) {
            for op in &intent.ops {
                if matches!(op.key.kind.as_str(), "space" | "routing_rule")
                    && intent.references.contains(&op.key)
                    && let Some(raw) = &op.body
                    && let Some(records::Body::Space(records::SpaceBody { profile, .. })
                        | records::Body::RoutingRule(records::RuleBody { profile, .. })) = records::parse(&op.key, raw)?
                    && self.state.winning().contains_key(&Key::v1("profile_deletion", &profile))
                {
                    kept.insert(op.key.clone());
                }
            }
        }
        if kept.is_empty() { return Ok(()); }
        initial::exclude_local_edits(&mut records::project(&load(tx)?)?, &mut kept)?;
        for key in &kept {
            tx.execute("INSERT OR IGNORE INTO sync_local_key VALUES (?1, ?2)", params![key.kind, key.id])?;
        }
        if self.queue.front().is_some_and(|i| i.ops.iter().any(|op| kept.contains(&op.key))) {
            self.attempt = None;
        }
        obsolete.extend(kept);
        Ok(())
    }
}
