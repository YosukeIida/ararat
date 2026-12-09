use std::collections::{HashMap, HashSet};

use rusqlite::{Transaction, params};

use crate::edit::EditError;
use crate::model::{Id, Item, ItemKind, Kind, Op, Profile, ProfileName, Record, Space, Workspace, profile_id};
use crate::routing::{Destination, SpaceTarget};
use crate::storage::StoreError;

impl Workspace {
    pub fn register_profiles(&self, directories: impl IntoIterator<Item = String>) -> Vec<Op> {
        let mut seen = HashSet::new();
        directories.into_iter().filter(|id| Profile::regular_directory(id)
            && !self.profile_names.contains_key(id) && !self.profile_deletions.contains_key(id)
            && seen.insert(id.clone())).map(|directory| Op::Put(Record::ProfileName {
                value: ProfileName { name: directory.clone(), user_renamed: false }, directory,
            })).collect()
    }

    pub(crate) fn check_deletion_target(&self, target: &str) -> Result<(), EditError> {
        if self.is_private() || !self.is_regular_profile(target) { return Err(EditError("Unknown regular profile.".into())); }
        if self.profile_deletions.values().any(Option::is_some) { return Err(EditError("Another profile deletion is pending.".into())); }
        if !self.profile_names.keys().any(|id| id != target && self.is_regular_profile(id)) {
            return Err(EditError("The last regular profile must be kept.".into()));
        }
        if self.spaces.iter().any(|s| s.profile.directory() == target) { return Err(EditError("Delete this profile’s spaces first.".into())); }
        Ok(())
    }

    pub(crate) fn is_deletion_fallback(&self, directory: &str) -> bool {
        self.is_regular_profile(directory) && self.spaces.iter().any(|s| s.profile.directory() == directory)
    }

    pub fn deletion_fallback(&self, target: &str) -> Result<Id, EditError> {
        self.check_deletion_target(target)?;
        let spaces = self.routing_spaces();
        spaces.recency.iter().find_map(|id| self.spaces.iter().find(|s| &s.id == id && self.is_regular_profile(s.profile.directory())))
            .map(|s| s.profile.directory().into()).ok_or_else(|| EditError("A remaining profile needs a space.".into()))
    }

    pub fn profile_deletion_rule_count(&self, target: &str) -> u64 {
        self.routing_rules.values().filter(|r| r.rule.removed_with_profile(target)).count() as u64
    }

    pub fn apply_profile_deletion(&mut self, mut ops: Vec<Op>) -> HashSet<Id> {
        let removed: HashSet<_> = ops.iter().filter_map(|op| match op {
            Op::Delete(Kind::Item, id) => Some(id.clone()),
            _ => None,
        }).collect();
        for op in &mut ops {
            if let Op::Put(Record::Window(window)) = op && let Some(current) = self.windows.get(&window.id) {
                // SQLite carries no pending selection writes. A surviving open command still uses its stamp.
                window.selection_writes = current.selection_writes.clone();
            }
            self.apply(op);
        }
        for window in self.windows.values_mut() {
            if window.selection_writes.previous.as_ref().is_some_and(|(id, _)| removed.contains(id)) {
                window.selection_writes.previous = None;
            }
            window.selection_writes.departures.retain(|space, _| window.departure_selections.contains_key(space));
        }
        removed
    }
}

fn drop_profile_extension_records(tx: &Transaction<'_>, directory: &str, ops: &mut Vec<Op>) -> Result<(), StoreError> {
    let kind = "web_store_extensions";
    if let Some(kind) = Kind::parse(kind) {
        ops.push(Op::Delete(kind, directory.into()));
    } else {
        // A workspace written by the extensions build can already contain this device-local row.
        tx.execute("DELETE FROM records WHERE kind=?1 AND id=?2", params![kind, directory])?;
    }
    Ok(())
}

// The latest records cannot identify the roots of a space already deleted. Its journal
// versions also distinguish items moved between profiles from items owned by just one.
#[derive(Default)]
struct Ownership {
    roots: HashMap<Id, Vec<(i64, Id)>>,
    spaces: HashMap<Id, Vec<(i64, Id)>>,
    items: HashMap<Id, Vec<(i64, ItemOwner)>>,
}

#[derive(PartialEq)]
enum ItemOwner { Root, Archive(Profile), Parent(Option<Id>) }

fn remember<T: PartialEq>(versions: &mut Vec<(i64, T)>, seq: i64, value: T) {
    if versions.last().is_none_or(|(_, old)| *old != value) { versions.push((seq, value)); }
}

fn at<T>(versions: &[(i64, T)], seq: i64) -> Option<&T> {
    // An import can journal a child before its parent in the same batch.
    versions.get(versions.partition_point(|(n, _)| *n <= seq).saturating_sub(1)).map(|(_, value)| value)
}

impl Ownership {
    fn add_space(&mut self, seq: i64, s: Space) {
        let owner = s.profile.directory();
        remember(self.spaces.entry(s.id).or_default(), seq, owner.into());
        for root in [Some(s.pinned), Some(s.today), s.favorites].into_iter().flatten() {
            remember(self.roots.entry(root).or_default(), seq, owner.into());
        }
    }

    fn add_item(&mut self, seq: i64, item: &Item) {
        let owner = if let Some(info) = &item.archive { ItemOwner::Archive(info.profile.clone()) }
            else if matches!(item.kind, ItemKind::Container) { ItemOwner::Root }
            else { ItemOwner::Parent(item.membership.parent.clone()) };
        remember(self.items.entry(item.id.clone()).or_default(), seq, owner);
    }

    fn read(tx: &Transaction<'_>, ws: &Workspace) -> Result<Self, StoreError> {
        let mut ownership = Self::default();
        let mut scan = tx.prepare("SELECT seq,kind,body FROM journal WHERE body IS NOT NULL AND kind IN ('space','item') ORDER BY seq")?;
        let mut rows = scan.query([])?;
        while let Some(row) = rows.next()? {
            let seq = row.get(0)?;
            let body: String = row.get(2)?;
            if row.get::<_, String>(1)? == "space" {
                ownership.add_space(seq, serde_json::from_str(&body)?);
            } else {
                ownership.add_item(seq, &serde_json::from_str(&body)?);
            }
        }
        for s in &ws.spaces { ownership.add_space(i64::MAX, s.clone()); }
        for item in ws.items.values() { ownership.add_item(i64::MAX, item); }
        Ok(ownership)
    }

    fn item_owner(&self, id: &str, seq: i64) -> Option<&str> {
        let mut next = id;
        let mut visited = HashSet::new();
        while visited.insert(next) {
            match self.items.get(next).and_then(|v| at(v, seq))? {
                ItemOwner::Archive(p) => return Some(p.directory()),
                ItemOwner::Root => return self.roots.get(next).and_then(|v| at(v, seq)).map(String::as_str),
                ItemOwner::Parent(parent) => next = parent.as_deref()?,
            }
        }
        None
    }

    fn owns_space(&self, id: &str, seq: i64, target: &str) -> bool {
        self.spaces.get(id).and_then(|v| at(v, seq)).is_some_and(|owner| owner == target)
    }

    fn owns_destination(&self, dest: &Destination, seq: i64, target: &str) -> bool {
        match dest {
            Destination::LittleWindow(profile) => profile.directory() == target,
            Destination::Space(SpaceTarget::Space(id)) => self.owns_space(id, seq, target),
            Destination::Space(SpaceTarget::MostRecent) => false,
        }
    }
}

fn scrub_item_links(item: &mut Item, removed: impl Fn(&str) -> bool) -> bool {
    let mut changed = false;
    if item.membership.previous_parent.as_deref().is_some_and(&removed) {
        item.membership.previous_parent = None;
        changed = true;
    }
    if let Some(info) = &mut item.archive && info.group.as_deref().is_some_and(&removed) {
        info.group = None;
        changed = true;
    }
    if let ItemKind::Split { width_factors, .. } = &mut item.kind {
        let count = width_factors.len();
        width_factors.retain(|(id, _)| !removed(id));
        changed |= width_factors.len() != count;
    }
    changed
}

pub(crate) fn purge(tx: &Transaction<'_>, ws: &Workspace, target: &str) -> Result<Vec<Op>, StoreError> {
    let fallback = ws.profile_deletions.get(target).and_then(Option::as_ref)
        .ok_or_else(|| StoreError("No pending profile deletion.".into()))?;
    if ws.spaces.iter().any(|s| s.profile.directory() == target) || !ws.is_deletion_fallback(fallback) {
        return Err(StoreError("Profile ownership changed during deletion.".into()));
    }
    let ownership = Ownership::read(tx, ws)?;
    let now = i64::MAX;
    let mut removed: HashSet<Id> = ownership.items.keys().filter(|id| ownership.item_owner(id, now) == Some(target)).cloned().collect();
    removed.extend(ws.history_profiles.iter().filter(|(id, p)| p.directory() == target && !ws.items.contains_key(*id)).map(|(id, _)| id.clone()));
    // A previous deletion can leave a neutral container for archives whose owner has no space.
    let mut neutral_roots = HashMap::new();
    for item in ws.items.values() {
        if let Some(root) = &item.membership.parent && !ownership.roots.contains_key(root)
            && ws.items.get(root).is_some_and(|p| matches!(p.kind, ItemKind::Container)) {
            *neutral_roots.entry(root).or_insert(true) &= removed.contains(&item.id);
        }
    }
    removed.extend(neutral_roots.into_iter().filter(|(_, empty)| *empty).map(|(root, _)| root.clone()));
    let mut ops = Vec::new();
    let mut shared_roots = HashSet::new();
    for item in ws.items.values().filter(|i| !removed.contains(&i.id)) {
        let mut kept = item.clone();
        let mut changed = scrub_item_links(&mut kept, |id| removed.contains(id));
        if kept.membership.parent.as_ref().is_some_and(|id| removed.contains(id)) {
            // Reimport can reassign a space while an archived child still belongs to its original profile.
            let owner = kept.archive.as_ref().map(|a| a.profile.directory());
            let root = if let Some(space) = ws.spaces.iter().find(|s| Some(s.profile.directory()) == owner) {
                space.today.clone()
            } else {
                let mut ancestor = item;
                let mut seen = HashSet::new();
                while let Some(parent) = &ancestor.membership.parent {
                    ancestor = ws.items.get(parent).filter(|_| seen.insert(parent))
                        .ok_or_else(|| StoreError("Could not identify the archive's shared container.".into()))?;
                }
                if !matches!(ancestor.kind, ItemKind::Container) { return Err(StoreError("Missing shared archive container.".into())); }
                if removed.contains(&ancestor.id) { shared_roots.insert(ancestor.id.clone()); }
                ancestor.id.clone()
            };
            kept.membership.parent = Some(root);
            changed = true;
        }
        if changed { ops.push(Op::Put(Record::Item(kept))); }
    }
    for id in &removed {
        if shared_roots.contains(id) {
            ops.push(Op::Put(Record::Item(Item::container(id.clone(), 0))));
        } else if ws.items.contains_key(id) {
            ops.push(Op::Delete(Kind::Item, id.clone()));
        }
        if ws.folder_collapsed.contains_key(id) { ops.push(Op::Delete(Kind::FolderState, id.clone())); }
        if ws.last_selected.contains_key(id) { ops.push(Op::Delete(Kind::LastSelected, id.clone())); }
    }
    for (id, (p, _, _)) in &ws.history_purges { if p.directory() == target { ops.push(Op::Delete(Kind::HistoryPurge, id.clone())); } }
    for (id, p) in &ws.history_profiles { if p.directory() == target { ops.push(Op::Delete(Kind::HistoryProfile, id.clone())); } }
    for id in ws.section_collapsed.keys().filter(|id| ownership.owns_space(id, now, target)) {
        ops.push(Op::Delete(Kind::SectionState, id.clone()));
    }
    for window in ws.windows.values() {
        let mut w = window.clone();
        w.history.retain(|id| !removed.contains(id));
        w.space_history.retain(|id| !ownership.owns_space(id, now, target));
        w.departure_selections.retain(|id, value| !ownership.owns_space(id, now, target) && !value.as_ref().is_some_and(|v| removed.contains(v)));
        if w.selected.as_ref().is_some_and(|id| removed.contains(id)) { w.selected = None; }
        if w.shown_space.as_ref().is_some_and(|id| ownership.owns_space(id, now, target)) {
            w.shown_space = ws.recent_space_for_profile(&w.id, &Profile::from_directory(fallback)).map(str::to_owned);
        }
        if &w != window { ops.push(Op::Put(Record::Window(w))); }
    }
    for s in ws.routing_rules.values() {
        if s.rule.removed_with_profile(target) {
            ops.push(Op::Delete(Kind::RoutingRule, s.rule.id.clone()));
        }
    }
    if ownership.owns_destination(&ws.routing_default, now, target) {
        ops.push(Op::Put(Record::RoutingDefault { destination: Destination::LittleWindow(Profile::from_directory(fallback)) }));
    }
    for p in ws.archive_after.keys().filter(|p| p.directory() == target) {
        ops.push(Op::Delete(Kind::ArchiveAfter, profile_id(p)));
    }
    drop_profile_extension_records(tx, target, &mut ops)?;
    ops.push(Op::Delete(Kind::ProfileName, target.into()));

    scrub_journal(tx, &ownership, target)?;
    ops.push(Op::Put(Record::ProfileDeletion { directory: target.into(), fallback: None }));
    Ok(ops)
}

fn scrub_journal(tx: &Transaction<'_>, ownership: &Ownership, target: &str) -> Result<(), StoreError> {
    let mut scan = tx.prepare("SELECT seq,kind,id,body FROM journal WHERE body IS NOT NULL AND
        kind IN ('item','space','archive_after','profile_name','routing_rule','routing_default') ORDER BY seq")?;
    let mut rows = scan.query([])?;
    let mut erase = tx.prepare("DELETE FROM journal WHERE seq=?1")?;
    let mut update = tx.prepare("UPDATE journal SET body=?2 WHERE seq=?1")?;
    while let Some(row) = rows.next()? {
        let seq: i64 = row.get(0)?;
        let kind: String = row.get(1)?;
        let id: String = row.get(2)?;
        let Some(kind) = Kind::parse(&kind) else { continue };
        let body: String = row.get(3)?;
        let owned = match Record::parse(kind, &id, &body)? {
            Record::Item(_) if ownership.item_owner(&id, seq) == Some(target) => true,
            Record::Item(mut i) => {
                let removed = |p: &str| ownership.item_owner(p, seq) == Some(target);
                let mut changed = scrub_item_links(&mut i, removed);
                if i.membership.parent.as_deref().is_some_and(removed) {
                    i.membership.parent = None;
                    changed = true;
                }
                if changed {
                    update.execute(params![seq, Record::Item(i).body()])?;
                }
                false
            }
            Record::Space(s) => s.profile.directory() == target,
            Record::ArchiveAfter { profile, .. } => profile.directory() == target,
            Record::ProfileName { directory, .. } => directory == target,
            Record::RoutingRule { rule, .. } => rule.removed_with_profile(target),
            Record::RoutingDefault { destination } => ownership.owns_destination(&destination, seq, target),
            _ => false,
        };
        if owned { erase.execute([seq])?; }
    }
    Ok(())
}
