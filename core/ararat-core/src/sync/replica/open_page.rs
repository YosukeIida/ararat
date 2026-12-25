use super::*;
use crate::sync::store;
use crate::model::{ItemKind, Lifecycle, Op, Record};

fn selected(local: &Workspace) -> BTreeMap<String, Vec<String>> {
    let mut pages = BTreeMap::<String, Vec<String>>::new();
    for (window, state) in &local.windows {
        let Some(item) = state.selected.as_ref().and_then(|id| local.items.get(id)) else { continue };
        if local.is_archived(&item.id) { continue; }
        let id = match item.kind {
            ItemKind::Tab { .. } => item.id.clone(),
            ItemKind::Split { .. } => {
                let Some(id) = local.focused_member(window, &item.id, |i| i.lifecycle == Lifecycle::Open && !local.is_archived(&i.id)) else { continue };
                id
            }
            _ => continue,
        };
        pages.entry(id).or_default().push(window.clone());
    }
    pages
}

impl Image {
    fn deleted_elsewhere(&self, key: &Key) -> bool {
        self.state.winning().get(key).is_some_and(|e|
            e.operation.verb == Verb::Delete && e.dot.device != self.pin.stored.local)
    }

    fn page_notice(&self, key: &Key) -> Option<&Notice> {
        self.notices.iter().skip(self.page_notice_start.unwrap_or_default())
            .find(|n| matches!(n, Notice::RestoreDiscarded { key: k, .. } if k == key))
    }

    pub(super) fn prepare_open_pages(&mut self, tx: &Connection, refresh: &journal::Refresh, reset_changes: &BTreeSet<String>) -> Result<BTreeMap<String, Vec<String>>> {
        if let journal::Refresh::Keys(keys) = refresh
            && !keys.iter().any(|k| k.kind == "item" && self.deleted_elsewhere(k))
        {
            return Ok(BTreeMap::new());
        }
        let mut local = crate::storage::load(tx)?;
        let mut pages = selected(&local);
        pages.retain(|id, _| local.items[id].lifecycle == Lifecycle::Open && self.deleted_elsewhere(&Key::v1("item", id)));
        if pages.is_empty() && reset_changes.is_empty() { return Ok(pages); }
        let incoming = captured(tx, self.imported)?;
        let pending = pending_keys(tx, self, &incoming)?;
        let (missing, _) = store::sync_profiles(&self.state, &local, &pending)?;
        for profile_id in missing {
            let mut directory = format!("Sync-{}", hex(&profile_id.0));
            while store::registered_directories(&local).iter().any(|d| d.eq_ignore_ascii_case(&directory)) {
                directory.push('_');
            }
            local.apply(&Op::Put(Record::ProfileBinding { directory, profile_id }));
        }
        let mut after = local.clone();
        for op in reflected_ops(self, &local, &pending, refresh)? { after.apply(&op); }
        self.repair_pending(&mut after, &incoming)?;
        pages.retain(|id, _| !after.items.contains_key(id));
        let has_url = |kind: &ItemKind| matches!(kind, ItemKind::Tab { url, .. }
            if !matches!(url.trim(), "" | "about:blank" | "chrome://newtab" | crate::edit::NEW_TAB_PAGE));
        if !reset_changes.is_empty() {
            for item in local.items.values() {
                if has_url(&item.kind)
                    && !after.items.contains_key(&item.id)
                    && !pages.contains_key(&item.id)
                    && !local.is_archived(&item.id)
                    && local.ancestors(&item.id).any(|parent| reset_changes.contains(&parent.id))
                    && let Some(body) = records::project_item(item.clone(), &local)
                {
                    self.notices.push(Notice::restore(Key::v1("item", &item.id), Some(body), RestoreLoss::AutomaticReset));
                }
            }
        }
        let mut added = self.notices.split_off(self.page_notice_start.unwrap_or_default());
        added.retain_mut(|notice| {
            if let Notice::RestoreDiscarded { key, reason, .. } = notice
                && key.kind == "item" && pages.contains_key(&key.id)
            {
                if *reason == RestoreLoss::RemoteDeletion { return false; }
                *notice = Notice::restore(key.clone(), records::project_item(local.items[&key.id].clone(), &local), *reason);
            }
            true
        });
        self.notices.extend(added);
        for (id, windows) in &pages {
            let key = Key::v1("item", id);
            let item = &local.items[id];
            if (reset_changes.is_empty() || has_url(&item.kind))
                && self.page_notice(&key).is_none() && after.sync_page_destination(item, windows).is_none()
            {
                self.notices.push(Notice::restore(key, records::project_item(item.clone(), &local), RestoreLoss::RemoteDeletion));
            }
        }
        Ok(pages)
    }

    pub(super) fn remove_preserved_notices(&mut self, pending: &BTreeSet<Key>, local: &Workspace) -> bool {
        let Some(start) = self.page_notice_start else { return false };
        let count = self.notices.len();
        let mut added = self.notices.split_off(start);
        added.retain(|n| !matches!(n, Notice::RestoreDiscarded {
            key, reason: RestoreLoss::AutomaticReset, ..
        } if pending.contains(key) || !local.items.contains_key(&key.id) || local.is_archived(&key.id)));
        self.notices.extend(added);
        self.notices.len() != count
    }

    pub(super) fn keep_open_pages(&self, staged: &BTreeMap<String, Vec<String>>, local: &Workspace, after: &mut Workspace, now: u64) -> Vec<Op> {
        let mut ops = vec![];
        let mut current = selected(local);
        for id in staged.keys() {
            current.entry(id.clone()).or_default();
        }
        for (id, windows) in current {
            let Some(item) = local.items.get(&id) else { continue };
            let key = Key::v1("item", &id);
            if !after.items.contains_key(&id) && self.deleted_elsewhere(&key) {
                let notice = self.page_notice(&key);
                let saved = matches!(notice, Some(n @ Notice::RestoreDiscarded { reason, .. })
                    if *n == Notice::restore(key.clone(), records::project_item(item.clone(), local), *reason));
                if !saved && (staged.contains_key(&id) || item.lifecycle == Lifecycle::Open) {
                    if notice.is_none() && !local.is_archived(&id)
                        && let Ok(Some(created)) = after.recreate_sync_page(item.clone(), &windows, now)
                    {
                        ops.extend(created);
                        continue;
                    }
                    let profile = local.archive_display_profile(&id).unwrap_or_default();
                    ops.push(after.archive_sync_page(item.clone(), profile, now));
                }
            } else if !after.is_archived(&id) {
                continue;
            }
            for window in windows {
                let mut state = local.windows[&window].clone();
                state.select(None);
                state.changed_at = now;
                ops.push(Op::Put(Record::Window(state)));
            }
        }
        ops
    }
}
