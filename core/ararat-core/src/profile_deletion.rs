use std::collections::{HashMap, HashSet};

use rusqlite::Transaction;

use crate::edit::EditError;
use crate::model::{Id, Kind, Op, Profile, ProfileDeletionState, ProfileName, Record, Space, Workspace, profile_id};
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

    pub fn deletion_fallback(&self, target: &str) -> Result<Id, EditError> {
        self.check_deletion_target(target)?;
        let spaces = self.routing_spaces();
        spaces.recency.iter().find_map(|id| self.spaces.iter().find(|s| &s.id == id && self.is_regular_profile(s.profile.directory())))
            .map(|s| s.profile.directory().into()).ok_or_else(|| EditError("A remaining profile needs a space.".into()))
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
        self.items.keys().filter(|id| self.archive_profile(id).is_some_and(|profile| profile.directory() == directory))
            .chain(self.history_profiles.iter().filter_map(|(id, profile)|
                (profile.directory() == directory && !self.items.contains_key(id)).then_some(id)))
            .cloned().collect()
    }
}

#[derive(Default)]
struct SpaceOwnership {
    spaces: HashMap<Id, Vec<(i64, Id)>>,
}

impl SpaceOwnership {
    fn add_space(&mut self, seq: i64, s: Space) {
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

pub(crate) fn purge(tx: &Transaction<'_>, ws: &Workspace, target: &str) -> Result<Vec<Op>, StoreError> {
    let fallback = ws.profile_deletions.get(target).and_then(ProfileDeletionState::fallback)
        .ok_or_else(|| StoreError("No pending profile deletion.".into()))?;
    if ws.spaces.iter().any(|s| s.profile.directory() == target) || !ws.is_deletion_fallback(fallback) {
        return Err(StoreError("Profile ownership changed during deletion.".into()));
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
        ops.push(Op::Put(Record::RoutingDefault { destination: Destination::LittleWindow(Profile::from_directory(fallback)) }));
    }
    for p in ws.archive_after.keys().filter(|p| p.directory() == target) {
        ops.push(Op::Delete(Kind::ArchiveAfter, profile_id(p)));
    }
    ops.push(Op::Delete(Kind::WebStoreExtensions, target.into()));
    ops.push(Op::Delete(Kind::ProfileName, target.into()));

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
