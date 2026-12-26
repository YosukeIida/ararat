use std::collections::{HashMap, HashSet};

use rusqlite::Transaction;

use crate::edit::EditError;
use crate::model::{Id, Item, ItemKind, Kind, Op, Profile, ProfileDeletionState, ProfileId, ProfileName, Record, Space, Workspace, profile_id};
use crate::routing::{Destination, SpaceTarget};
use crate::storage::StoreError;

impl Workspace {
    pub fn logical_profile_id(&self, directory: &str) -> Option<ProfileId> {
        self.profile_bindings.get(directory).copied()
    }

    pub fn bound_directory(&self, id: ProfileId) -> Option<&str> {
        self.profile_bindings.iter().find_map(|(directory, bound)| (*bound == id).then_some(directory.as_str()))
    }

    pub fn same_profile_directory(&self, owner: Option<ProfileId>, next: &Self, next_owner: Option<ProfileId>) -> bool {
        owner.and_then(|id| self.bound_directory(id)).is_some_and(|directory| {
            next_owner.and_then(|id| next.bound_directory(id)) == Some(directory)
        })
    }

    pub fn bind_profile(&self, directory: &str, id: ProfileId) -> Result<Op, EditError> {
        if self.is_private() || !self.is_regular_profile(directory) || self.retired_profiles.contains(&id) {
            return Err(EditError("The profile binding is unavailable.".into()));
        }
        if self.bound_directory(id).is_some_and(|bound| bound != directory)
            || self.logical_profile_id(directory).is_some_and(|current| current != id) {
            return Err(EditError("A logical profile and directory can have only one binding.".into()));
        }
        Ok(Op::Put(Record::ProfileBinding { directory: directory.into(), profile_id: id }))
    }

    pub(crate) fn fresh_profile_id(&self) -> Result<ProfileId, EditError> {
        loop {
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).map_err(|error| EditError(format!("Could not generate a profile ID: {error}")))?;
            let id = ProfileId(bytes);
            if self.bound_directory(id).is_none() && !self.retired_profiles.contains(&id) { return Ok(id); }
        }
    }

    pub fn register_profile_bindings(&mut self, directories: Vec<String>, verified_reuse: bool) -> Result<Vec<Op>, EditError> {
        let mut ops = Vec::new();
        for directory in directories.into_iter().filter(|directory| Profile::regular_directory(directory)) {
            if verified_reuse && self.profile_deletions.get(&directory) == Some(&ProfileDeletionState::Confirmed) {
                let op = Op::Delete(Kind::ProfileDeletion, directory.clone());
                self.apply(&op);
                ops.push(op);
            }
            for op in self.register_profiles([directory.clone()]) {
                self.apply(&op);
                ops.push(op);
            }
            if self.is_regular_profile(&directory) && self.logical_profile_id(&directory).is_none() {
                let op = self.bind_profile(&directory, self.fresh_profile_id()?)?;
                self.apply(&op);
                ops.push(op);
            }
        }
        Ok(ops)
    }

    pub fn unresolved_profile_items(&self) -> Vec<Id> {
        let mut items: Vec<_> = self.items.values().filter(|item| item.profile_id.is_none()
            && !matches!(item.kind, ItemKind::Container)).map(|item| item.id.clone()).collect();
        items.sort();
        items
    }

    pub fn set_item_profile(&self, item: &mut Item, profile: &Profile) {
        item.profile_id = self.logical_profile_id(profile.directory());
        if let Some(archive) = &mut item.archive { archive.profile = profile.clone(); }
    }

    pub fn register_profiles(&self, directories: impl IntoIterator<Item = String>) -> Vec<Op> {
        let mut seen = HashSet::new();
        directories.into_iter().filter(|id| Profile::regular_directory(id)
            && !self.profile_names.contains_key(id) && !self.profile_deletions.contains_key(id)
            && seen.insert(id.clone())).map(|directory| Op::Put(Record::ProfileName {
                value: ProfileName { name: directory.clone(), user_renamed: false }, directory,
            })).collect()
    }

    pub fn deleted_elsewhere(&self, directory: &str) -> bool {
        !self.is_private() && Profile::regular_directory(directory)
            && !self.profile_deletions.contains_key(directory)
            && self.logical_profile_id(directory).is_some_and(|id| self.retired_profiles.contains(&id))
    }

    pub(crate) fn keep_deleted_elsewhere(&self, directory: &str) -> Result<Vec<Op>, EditError> {
        if !self.deleted_elsewhere(directory) {
            return Err(EditError("The profile is no longer available to keep.".into()));
        }
        let retired = self.logical_profile_id(directory);
        let profile = Profile::from_directory(directory);
        let mut ops = self.register_profiles([directory.into()]);
        ops.extend(self.items.values().filter(|item| item.profile_id == retired && matches!(item.kind, ItemKind::Tab { .. }))
            .map(|item| Op::Put(Record::HistoryProfile { item: item.id.clone(), profile: profile.clone() })));
        ops.extend(self.routing_rules.values().filter(|stored| stored.rule.removed_with_profile(directory))
            .map(|stored| Op::Delete(Kind::RoutingRule, stored.rule.id.clone())));
        ops.push(Op::Delete(Kind::ProfileBinding, directory.into()));
        ops.push(Op::Put(Record::ProfileBinding { directory: directory.into(), profile_id: self.fresh_profile_id()? }));
        Ok(ops)
    }

    pub(crate) fn check_deletion_target(&self, target: &str) -> Result<(), EditError> {
        if self.is_private() || !(self.is_regular_profile(target) || self.deleted_elsewhere(target)) { return Err(EditError("Unknown regular profile.".into())); }
        if self.profile_deletions.values().any(|state| state.fallback().is_some()) { return Err(EditError("Another profile deletion is pending.".into())); }
        if !self.profile_names.keys().any(|id| id != target && self.is_regular_profile(id)) {
            return Err(EditError("The last regular profile must be kept.".into()));
        }
        if self.spaces.iter().any(|s| s.profile.directory() == target) { return Err(EditError("Delete this profile’s spaces first.".into())); }
        Ok(())
    }

    pub(crate) fn is_deletion_fallback(&self, directory: &str) -> bool {
        self.is_regular_profile(directory) && self.spaces.iter().any(|s| s.profile.directory() == directory)
    }

    pub fn deletion_fallback(&self, target: &str, registered: &[String]) -> Result<Id, EditError> {
        self.check_deletion_target(target)?;
        self.recent_fallback(None, registered)
    }

    pub fn resumed_deletion_fallback(&self, saved: &str, registered: &[String]) -> Result<Id, EditError> {
        self.recent_fallback(Some(saved), registered)
    }

    fn recent_fallback(&self, saved: Option<&str>, registered: &[String]) -> Result<Id, EditError> {
        let spaces = self.routing_spaces();
        let recent = spaces.recency.iter().filter_map(|id| self.spaces.iter().find(|s| &s.id == id)).map(|s| s.profile.directory());
        let usable: Vec<_> = saved.into_iter().chain(recent).filter(|directory| self.is_deletion_fallback(directory)).collect();
        usable.iter().find(|directory| registered.iter().any(|id| id == *directory)).or(usable.first())
            .map(|directory| (*directory).into()).ok_or_else(|| EditError("A remaining profile needs a space.".into()))
    }

    pub fn profile_deletion_rule_count(&self, target: &str) -> u64 {
        self.routing_rules.values().filter(|r| r.rule.removed_with_profile(target)).count() as u64
    }

    pub fn apply_profile_deletion(&mut self, directory: &str, mut ops: Vec<Op>) -> HashSet<Id> {
        let affected = self.profile_item_ids(directory);
        for op in &mut ops {
            if let Op::Put(Record::Window(window)) = op && let Some(current) = self.windows.get(&window.id) {
                // SQLite carries no pending selection writes. A surviving open command still uses its stamp.
                window.selection_writes = current.selection_writes.clone();
            }
            self.apply(op);
        }
        for window in self.windows.values_mut() {
            if window.selection_writes.previous.as_ref().is_some_and(|(id, _)| affected.contains(id)) {
                window.selection_writes.previous = None;
            }
            window.selection_writes.departures.retain(|space, _| window.departure_selections.contains_key(space));
        }
        affected
    }

    fn profile_item_ids(&self, directory: &str) -> HashSet<Id> {
        let logical = self.logical_profile_id(directory);
        self.items.values().filter(|item| match item.profile_id {
            Some(id) => Some(id) == logical,
            None => self.archive_profile(&item.id).is_some_and(|profile| profile.directory() == directory),
        }).map(|item| &item.id)
            .chain(self.history_profiles.iter().filter_map(|(id, profile)|
                (profile.directory() == directory && !self.items.contains_key(id)).then_some(id)))
            .cloned().collect()
    }
}

#[derive(Default)]
struct SpaceOwnership {
    spaces: HashMap<Id, Vec<(i64, Id)>>,
    roots: HashMap<Id, HashSet<Id>>,
}

impl SpaceOwnership {
    fn add_space(&mut self, seq: i64, s: Space) {
        for root in [Some(s.pinned), Some(s.today), s.favorites].into_iter().flatten() {
            self.roots.entry(root).or_default().insert(s.profile.directory().into());
        }
        let versions = self.spaces.entry(s.id).or_default();
        if versions.last().is_none_or(|(_, prior)| prior != s.profile.directory()) {
            versions.push((seq, s.profile.directory().into()));
        }
    }

    fn read(tx: &Transaction<'_>, ws: &Workspace) -> Result<Self, StoreError> {
        let mut ownership = Self::default();
        let mut scan = tx.prepare("SELECT seq,body FROM journal WHERE body IS NOT NULL AND kind = 'space' ORDER BY seq")?;
        let mut rows = scan.query([])?;
        while let Some(row) = rows.next()? {
            let body: String = row.get(1)?;
            ownership.add_space(row.get(0)?, serde_json::from_str(&body)?);
        }
        for space in &ws.spaces { ownership.add_space(i64::MAX, space.clone()); }
        Ok(ownership)
    }

    fn owns_space(&self, id: &str, seq: i64, target: &str) -> bool {
        self.spaces.get(id).is_some_and(|versions| {
            let index = versions.partition_point(|(start, _)| *start <= seq).saturating_sub(1);
            versions[index].1 == target
        })
    }

    fn owns_destination(&self, dest: &Destination, seq: i64, target: &str) -> bool {
        match dest {
            Destination::LittleWindow(profile) => profile.directory() == target,
            Destination::Space(SpaceTarget::Space(id)) => self.owns_space(id, seq, target),
            Destination::Space(SpaceTarget::MostRecent) => false,
        }
    }
}

pub(crate) fn backfill_profile_ownership(tx: &Transaction<'_>, mut ws: Workspace) -> Result<Vec<Op>, StoreError> {
    let ownership = SpaceOwnership::read(tx, &ws)?;
    let directories: HashSet<_> = ws.profile_names.keys().chain(ws.profile_deletions.keys()).cloned().collect();
    let mut ops = Vec::new();
    for directory in directories {
        if ws.logical_profile_id(&directory).is_some() || !Profile::regular_directory(&directory) { continue; }
        let profile_id = ws.fresh_profile_id().map_err(|e| StoreError::new(e.0))?;
        let binding = Op::Put(Record::ProfileBinding { directory: directory.clone(), profile_id });
        ws.apply(&binding);
        if ws.profile_deletions.get(&directory) == Some(&ProfileDeletionState::Confirmed) {
            ops.push(Op::Put(Record::RetiredProfile(profile_id)));
        } else {
            ops.push(binding);
        }
    }
    for item in ws.items.values().filter(|item| item.profile_id.is_none()) {
        let root = ws.item_root(&item.id);
        let historical = root.and_then(|root| ownership.roots.get(root));
        let directory = if let Some(directory) = ws.ancestors(&item.id).find_map(|item|
            item.archive.as_ref().map(|archive| archive.profile.directory())) {
            Some(directory)
        } else if matches!(item.lifecycle, crate::model::Lifecycle::Open | crate::model::Lifecycle::Unloaded)
            && let Some(space) = ws.space_of(&item.id) {
            Some(space.profile.directory())
        } else {
            historical.filter(|candidates| candidates.len() == 1)
                .and_then(|candidates| candidates.iter().next().map(String::as_str))
        };
        if let Some(id) = directory.and_then(|directory| ws.logical_profile_id(directory)) {
            let mut item = item.clone();
            item.profile_id = Some(id);
            ops.push(Op::Put(Record::Item(item)));
        }
    }
    Ok(ops)
}

pub(crate) fn purge(tx: &Transaction<'_>, ws: &Workspace, target: &str) -> Result<Vec<Op>, StoreError> {
    let fallback = ws.profile_deletions.get(target).and_then(ProfileDeletionState::fallback)
        .ok_or_else(|| StoreError::new("No pending profile deletion.".into()))?;
    if ws.spaces.iter().any(|s| s.profile.directory() == target) || !ws.is_deletion_fallback(fallback) {
        return Err(StoreError::new("Profile ownership changed during deletion.".into()));
    }
    let ownership = SpaceOwnership::read(tx, ws)?;
    let now = i64::MAX;
    let affected = ws.profile_item_ids(target);
    let mut ops = Vec::new();
    for (id, (p, _, _)) in &ws.history_purges { if p.directory() == target { ops.push(Op::Delete(Kind::HistoryPurge, id.clone())); } }
    for (id, p) in &ws.history_profiles { if p.directory() == target { ops.push(Op::Delete(Kind::HistoryProfile, id.clone())); } }
    for id in ws.section_collapsed.keys().filter(|id| ownership.owns_space(id, now, target)) {
        ops.push(Op::Delete(Kind::SectionState, id.clone()));
    }
    for window in ws.windows.values() {
        let mut w = window.clone();
        w.history.retain(|id| !affected.contains(id));
        w.space_history.retain(|id| !ownership.owns_space(id, now, target));
        w.departure_selections.retain(|id, value| !ownership.owns_space(id, now, target) && !value.as_ref().is_some_and(|v| affected.contains(v)));
        if w.selected.as_ref().is_some_and(|id| affected.contains(id)) { w.selected = None; }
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
        ops.push(Workspace::routing_default_op(Destination::LittleWindow(Profile::from_directory(fallback))));
    }
    for p in ws.archive_after.keys().filter(|p| p.directory() == target) {
        ops.push(Op::Delete(Kind::ArchiveAfter, profile_id(p)));
    }
    ops.push(Op::Delete(Kind::WebStoreExtensions, target.into()));
    ops.push(Op::Delete(Kind::ProfileName, target.into()));
    if let Some(id) = ws.logical_profile_id(target) {
        ops.push(Op::Put(Record::RetiredProfile(id)));
        ops.push(Op::Delete(Kind::ProfileBinding, target.into()));
    }

    scrub_journal(tx, &ownership, target)?;
    ops.push(Op::Put(Record::ProfileDeletion { directory: target.into(), state: ProfileDeletionState::Confirmed }));
    Ok(ops)
}

fn scrub_journal(tx: &Transaction<'_>, ownership: &SpaceOwnership, target: &str) -> Result<(), StoreError> {
    let mut scan = tx.prepare("SELECT seq,kind,id,body FROM journal WHERE body IS NOT NULL AND
        kind IN ('archive_after','profile_name','routing_rule','routing_default') ORDER BY seq")?;
    let mut rows = scan.query([])?;
    let mut erase = tx.prepare("DELETE FROM journal WHERE seq=?1")?;
    while let Some(row) = rows.next()? {
        let seq: i64 = row.get(0)?;
        let kind: String = row.get(1)?;
        let id: String = row.get(2)?;
        let Some(kind) = Kind::parse(&kind) else { continue };
        let body: String = row.get(3)?;
        let owned = match Record::parse(kind, &id, &body)? {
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
