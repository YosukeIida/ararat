use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) mod review;

use crate::model::{ItemKind, LittleWindowOpenIn, ProfileId, Record, Settings, Space, Workspace};

use super::{
    Result,
    crypto::digest,
    invalid,
    merge::{LogState, State},
    records::{self, Body, ItemBody, ItemBodyKind, Projection, Target},
    wire::{self, Clock, Digest, Dot, Head, Key, LOG_LIMIT, Log, MAX_MEMBERS, Operation, Verb},
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Choice {
    Local,
    Remote,
    KeepBoth,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Resolution {
    pub key: Key,
    pub field: String,
    pub choice: Choice,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Choices {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub kept: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, String>,
    pub directories: BTreeMap<String, String>,
    pub spaces: BTreeMap<String, String>,
    pub values: Vec<Resolution>,
    pub inputs: BTreeMap<String, String>,
    pub keep_local: BTreeSet<Key>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Conflict {
    pub key: Key,
    pub field: String,
    pub local: Value,
    pub remote: Value,
    pub keep_both: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Mapping {
    pub ids: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, String>,
    #[serde(with = "record_profiles")]
    pub record_profiles: BTreeMap<Key, String>,
}

mod record_profiles {
    use super::{BTreeMap, Key};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(
        profiles: &BTreeMap<Key, String>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        profiles.iter().collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<Key, String>, D::Error> {
        Ok(Vec::<(Key, String)>::deserialize(deserializer)?
            .into_iter()
            .collect())
    }
}

impl Mapping {
    pub fn id(&self, id: &str) -> String {
        self.ids.get(id).cloned().unwrap_or_else(|| id.to_owned())
    }

    fn profile(&self, profile: &str) -> String {
        self.profiles
            .get(profile)
            .cloned()
            .unwrap_or_else(|| profile.to_owned())
    }

    fn record_profile(&self, record: &Key, profile: &str) -> String {
        self.record_profiles
            .get(record)
            .cloned()
            .unwrap_or_else(|| self.profile(profile))
    }

    fn option(&self, id: Option<String>) -> Option<String> {
        id.map(|id| self.id(&id))
    }

    fn target(&self, target: Target) -> Target {
        match target {
            Target::Space { id } => Target::Space { id: self.id(&id) },
            Target::LittleWindow { profile } => Target::LittleWindow {
                profile: self.profile(&profile),
            },
            Target::MostRecent => Target::MostRecent,
        }
    }

    pub(super) fn record(&self, key: &Key, raw: &[u8]) -> Result<(Key, Vec<u8>)> {
        self.map_record(key, raw, &BTreeSet::new())
    }

    fn map_record(&self, key: &Key, raw: &[u8], excluded: &BTreeSet<Key>) -> Result<(Key, Vec<u8>)> {
        let mut key = key.clone();
        let Some(body) = records::parse(&key, raw)? else {
            return Ok((key, raw.to_vec()));
        };
        let body = match body {
            Body::Space(mut body) => {
                body.profile = self.record_profile(&key, &body.profile);
                key.id = self.id(&key.id);
                body.pinned = self.id(&body.pinned);
                body.today = self.id(&body.today);
                body.favorites = self.id(&body.favorites);
                Body::Space(body)
            }
            Body::Item(mut body) => {
                body.profile = self.record_profile(&key, &body.profile);
                key.id = self.id(&key.id);
                body.membership.parent = self.option(body.membership.parent);
                body.membership.previous_parent = self.option(body.membership.previous_parent);
                body.source_today = self.option(body.source_today);
                if let ItemBodyKind::Split { width_factors, .. } = &mut body.kind {
                    exclude_widths(width_factors, excluded);
                    for (pane, _) in width_factors {
                        *pane = self.id(pane);
                    }
                }
                Body::Item(body)
            }
            Body::LastSelected(_) => {
                key.id = self.id(&key.id);
                body
            }
            Body::ProfileName(_) | Body::ArchiveAfter(_) | Body::ProfileDeletion(_) => {
                key.id = self.profile(&key.id);
                body
            }
            Body::RoutingRule(mut rule) => {
                rule.profile = self.record_profile(&key, &rule.profile);
                key.id = self.id(&key.id);
                rule.destination = self.target(rule.destination);
                Body::RoutingRule(rule)
            }
            Body::RoutingDefault(target) => Body::RoutingDefault(self.target(target)),
            Body::Settings(mut settings) => {
                if let LittleWindowOpenIn::Space(id) = &mut settings.little_window_open_in {
                    *id = self.id(id);
                }
                Body::Settings(settings)
            }
            _ => body,
        };
        Ok((key, serde_json::to_vec(&body)?))
    }

    pub(super) fn local_record(&self, record: Record) -> Record {
        match record {
            Record::Window(mut window) => {
                window.shown_space = self.option(window.shown_space);
                window.selected = self.option(window.selected);
                for id in window.history.iter_mut().chain(&mut window.space_history) {
                    *id = self.id(id);
                }
                window.departure_selections = window
                    .departure_selections
                    .into_iter()
                    .map(|(space, selected)| (self.id(&space), self.option(selected)))
                    .collect();
                window.selection_writes = Default::default();
                Record::Window(window)
            }
            Record::FolderState { item, collapsed } => Record::FolderState {
                item: self.id(&item),
                collapsed,
            },
            Record::SectionState { space, collapsed } => Record::SectionState {
                space: self.id(&space),
                collapsed,
            },
            Record::HistoryProfile { item, profile } => Record::HistoryProfile {
                item: self.id(&item),
                profile,
            },
            other => other,
        }
    }

    pub(super) fn remap_item(&self, item: &mut crate::model::Item) -> Result<()> {
        if let Some(profile) = item.profile_id {
            item.profile_id = Some(ProfileId(wire::unhex(
                &self.record_profile(&Key::v1("item", &item.id), &wire::hex(&profile.0)),
            )?));
        }
        item.id = self.id(&item.id);
        item.membership.parent = self.option(item.membership.parent.take());
        item.membership.previous_parent = self.option(item.membership.previous_parent.take());
        if let ItemKind::Split { width_factors, .. } = &mut item.kind {
            for (pane, _) in width_factors {
                *pane = self.id(pane);
            }
        }
        if let Some(archive) = &mut item.archive {
            archive.group = self.option(archive.group.take());
            archive.source_today = self.option(archive.source_today.take());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
pub struct Preview {
    pub(super) choices: Choices,
    #[serde(skip)]
    kept_profiles: BTreeMap<String, review::KeptProfile>,
    meet_removed: bool,
    #[serde(skip)]
    pub(super) rejoin: Rejoin,
    pub approved_content: Digest,
    pub heads: Vec<Head>,
    pub mapping: Mapping,
    pub conflicts: Vec<Conflict>,
    pub local_only: BTreeSet<Key>,
    pub too_large: BTreeSet<Key>,
    pub added: Vec<Key>,
    pub(super) held: BTreeSet<Key>,
    pub(super) empty_spaces: BTreeSet<String>,
    pub matched_spaces: Vec<(String, String)>,
    pub markers: Vec<Key>,
    pub rebound: BTreeSet<Key>,
    pub(super) source: Vec<(Key, Vec<u8>)>,
    #[serde(skip)]
    retired_profile_labels: BTreeMap<String, String>,
    pub(super) batches: Vec<Vec<Operation>>,
    pub(super) remote: Vec<(Key, Vec<u8>)>,
    pub(super) original_exclusions: BTreeSet<Key>,
    #[serde(skip)]
    pub(super) saved_local: BTreeSet<Key>,
}

impl Preview {
    pub fn remaining(&self) -> usize {
        self.batches.len()
    }

    pub fn ready(&self) -> bool {
        self.conflicts.is_empty() && self.too_large.is_empty()
    }
}

pub(super) fn publication_operations(
    batch: Vec<Operation>,
    current: &Projection,
    clock: Clock,
) -> Result<Vec<Operation>> {
    batch
        .into_iter()
        .map(|op| {
            if let Some(raw) = &op.body {
                records::parse(&op.key, raw)?;
            }
            let prior = current.get(&op.key);
            let edit = records::Edit::between(op.key, prior.cloned(), op.body)?;
            edit.operation(op.verb, clock, prior.map(Vec::as_slice))
        })
        .collect()
}

pub(super) fn review_version(records: &Projection, local: Option<&Workspace>) -> Result<Digest> {
    let mut encoded = Vec::new();
    for (key, raw) in records {
        if key.kind == "last_selected" {
            continue;
        }
        encoded.push((key, stable(key, raw, local)?));
    }
    Ok(digest(&serde_json::to_vec(&encoded)?))
}

fn stable(key: &Key, raw: &[u8], local: Option<&Workspace>) -> Result<Value> {
    if key.schema != 1 || !records::known(&key.kind) {
        return Ok(Value::String(wire::hex(raw)));
    }
    if key.kind == "item" {
        let Some(Body::Item(mut body)) = records::parse(key, raw)? else {
            return Err(invalid("Invalid shared item"));
        };
        body.membership.hlc = Default::default();
        body.archived_at = body.archived_at.map(|_| 0);
        if let ItemBodyKind::Tab { url, saved_title } = &mut body.kind {
            *saved_title = None;
            if local.is_some_and(|w| w.is_in_today(&key.id)) {
                url.clear();
            }
        }
        return Ok(serde_json::to_value(body)?);
    }
    Ok(serde_json::from_slice(raw)?)
}

fn fresh(id: &str, group: wire::Group, taken: &mut BTreeSet<String>) -> String {
    for counter in 0u32.. {
        let body = wire::encode(&wire::array([
            wire::bytes(group),
            wire::text(id),
            wire::uint(counter.into()),
        ]));
        let value = format!("sync-{}", wire::hex(&digest(&body)[..16]));
        if taken.insert(value.clone()) {
            return value;
        }
    }
    unreachable!()
}

pub(super) fn remote_records(state: &super::merge::State) -> Projection {
    state
        .winners()
        .into_iter()
        .filter_map(|(key, entry)| entry.operation.body.clone().map(|body| (key, body)))
        .collect()
}

pub fn preview(
    group: wire::Group,
    local: &Workspace,
    remote: &LogState,
    choices: &Choices,
) -> Result<Preview> {
    preview_with_mapping(group, local, remote, choices, None, &HeldKeys::default())
}

#[derive(Default)]
pub(super) struct HeldKeys {
    pub blocked: BTreeSet<Key>,
    pub review: BTreeSet<Key>,
}

pub(super) fn preview_with_mapping(
    group: wire::Group,
    local: &Workspace,
    remote: &LogState,
    choices: &Choices,
    previous: Option<&Preview>,
    held: &HeldKeys,
) -> Result<Preview> {
    preview_state(group, local, remote, choices, previous, held, Some(remote.heads()), None, BTreeSet::new())
}

#[derive(Default)]
pub(super) struct Rejoin {
    remove_or_archive: usize,
    pub(super) removed: BTreeSet<Key>,
    pub(super) open_spaces: BTreeMap<String, String>,
    pub(super) stranded: BTreeSet<String>,
    restored: BTreeMap<String, bool>,
    unmatched: BTreeSet<String>,
    verified: BTreeSet<String>,
}

fn reconcile_rejoin(
    kept: &BTreeMap<String, String>,
    local: &mut Workspace,
    source: &Projection,
    previous: &State,
    (remote, remote_owners): (&BTreeMap<String, ItemBody>, &BTreeMap<String, String>),
    shown: &Projection,
    deleted: &BTreeSet<Key>,
) -> Result<Rejoin> {
    let prior = remote_records(previous);
    let mut removed = BTreeSet::new();
    let mut restored = BTreeMap::new();
    let mut open_spaces = BTreeMap::new();
    let prior_items = items(&prior)?;
    let mut deleted_spaces = BTreeSet::new();
    for key in deleted.iter().filter(|k| k.kind == "space") {
        let (Some(raw), Some(old)) = (source.get(key), prior.get(key)) else { continue };
        let current: records::SpaceBody = serde_json::from_slice(raw)?;
        let old: records::SpaceBody = serde_json::from_slice(old)?;
        if kept.contains_key(&current.profile) { continue; }
        if current == old { removed.insert(key.clone()); }
        if current.profile == old.profile && current.pinned == old.pinned
            && current.today == old.today && current.favorites == old.favorites
        {
            deleted_spaces.insert(&key.id);
        }
    }
    let mut stranded = BTreeSet::new();
    let mut unmatched = BTreeSet::new();
    let mut verified = BTreeSet::new();
    let current = items(source)?;
    for (id, item) in &current {
        let key = Key::v1("item", id);
        let space = local.space_of(id);
        let gone = space.is_some_and(|s| deleted_spaces.contains(&s.id));
        if gone { stranded.insert(id.clone()); }
        let matches = |other: &&ItemBody| other.profile == item.profile
            && std::mem::discriminant(&other.kind) == std::mem::discriminant(&item.kind);
        let Some(old) = prior_items.get(id).filter(matches) else {
            if gone && remote.contains_key(id) { unmatched.insert(id.clone()); }
            continue;
        };
        if kept.contains_key(&item.profile) {
            if remote.get(id).is_some_and(|peer| std::mem::discriminant(&peer.kind) == std::mem::discriminant(&old.kind)) {
                verified.insert(id.clone());
            }
            continue;
        }
        let peer = remote.get(id).filter(matches);
        let split = [&current, &prior_items, remote].into_iter().any(|rows| {
            rows.get(id).is_some_and(|row| inherits(row, rows, |i| matches!(i.kind, ItemBodyKind::Split { .. })))
        });
        let shared_archived = peer.is_some_and(|p| inherited_archive(p, remote));
        let archived = local.is_archived(id);
        let was_archived = inherited_archive(old, &prior_items);
        let known_space = space.is_none_or(|s| shown.contains_key(&Key::v1("space", &s.id)));
        if !split && peer.is_some() && !shared_archived && (gone || archived)
            && let Some(space) = remote_owners.get(id)
        {
            open_spaces.insert(id.clone(), space.clone());
        }
        if !archived && was_archived {
            if let Some(peer) = peer && (!split || gone || known_space) {
                restored.insert(id.clone(), old.same_placement(peer));
            }
            continue;
        }
        let automatic = !split && archived && !was_archived && local.ancestors(id)
            .find_map(|a| a.archive.as_ref()).is_some_and(|info| info.source == "automatic");
        let archived_by_deletion = shared_archived
            && (gone || local.ancestors(id).any(|a| deleted.contains(&Key::v1("item", &a.id))));
        let shared_archive = archived_by_deletion || shared_archived && !split && !archived && known_space;
        let follow_peer = !split && peer.is_some() && (gone || automatic);
        if !deleted.contains(&key) && !shared_archive && !follow_peer { continue; }
        if !split && peer.is_some() && !archived_by_deletion && local.ancestors(id).skip(1).any(|parent| {
            current.get(&parent.id).is_some_and(|row| {
                prior_items.get(&parent.id).is_none_or(|old| !old.same_placement(row))
            })
        }) { continue; }
        let mut projected = old.clone();
        projected.retention = None;
        projected.membership.hlc = item.membership.hlc.clone();
        if automatic {
            projected.state = item.state;
            projected.archived_at = item.archived_at;
            projected.source_today = item.source_today.clone();
        }
        if projected == *item { removed.insert(key); }
    }
    open_spaces.retain(|id, _| removed.contains(&Key::v1("item", id)) || restored.contains_key(id));
    for key in &removed {
        if let Some(op) = records::deletion(local, key) { local.apply(&op); }
        if key.kind == "item" && !open_spaces.contains_key(&key.id) { local.last_selected.remove(&key.id); }
    }
    for id in &stranded {
        let Some(item) = local.items.get(id) else { continue };
        if item.membership.parent.as_ref().and_then(|p| local.items.get(p))
            .is_some_and(|p| !matches!(p.kind, ItemKind::Container)) { continue; }
        let profile = local.placement_profile(item);
        let item = local.items.get_mut(id).unwrap();
        item.membership.previous_parent = item.membership.parent.take();
        item.lifecycle = crate::model::Lifecycle::Archived;
        item.archive = profile.map(|profile| crate::model::ArchiveInfo {
            profile, source: "tabs".into(), group: None, source_today: None,
        });
    }
    local.repair_tree();
    Ok(Rejoin { verified, removed, restored, stranded, unmatched, open_spaces, ..Default::default() })
}

fn preview_state(
    group: wire::Group,
    local: &Workspace,
    remote: &super::merge::State,
    choices: &Choices,
    previous: Option<&Preview>,
    held: &HeldKeys,
    heads: Option<Vec<Head>>,
    previous_state: Option<&State>,
    saved_local: BTreeSet<Key>,
) -> Result<Preview> {
    if local.is_private() {
        return Err(invalid("Private workspaces cannot contribute to sync"));
    }
    let shown = remote_records(remote);
    let remote_refs = super::merge::References::new(
        &shown.iter().map(|(k, v)| (k, v.as_slice())).collect(),
    )?;
    let remote_items = &remote_refs.items;
    let mut choices = choices.clone();
    if choices.inputs.contains_key("kept") {
        choices.kept.retain(|old, _| {
            wire::unhex(old).ok().is_none_or(|id| {
                local.bound_directory(ProfileId(id)).is_some_and(|dir| local.is_regular_profile(dir))
            })
        });
    }
    for (old, new) in &mut choices.kept {
        let from = ProfileId(wire::unhex(old)?);
        if heads.is_some() || !remote_refs.retired.contains(old)
            || !local.bound_directory(from).is_some_and(|dir| local.is_regular_profile(dir))
            || choices.profiles.contains_key(old) || wire::hex(&from.0) != *old
        {
            return Err(invalid("Only a locally active, remotely deleted profile can be shared again"));
        }
        if new.is_empty() {
            *new = wire::hex(&local.fresh_profile_id().map_err(|e| invalid(&e.0))?.0);
        }
        let to = ProfileId(wire::unhex(new)?);
        if wire::hex(&to.0) != *new || local.bound_directory(to).is_some()
            || local.retired_profiles.contains(&to) || remote.entries.keys().any(|k| k.id == *new)
            || previous_state.is_some_and(|s| s.entries.keys().any(|k| k.id == *new))
            || choices.directories.contains_key(new) || local.items.contains_key(new)
            || local.spaces.iter().any(|s| s.id == *new) || local.routing_rules.contains_key(new)
        {
            return Err(invalid("A replacement profile needs an unused ID"));
        }
    }
    let remote_spaces = spaces(&shown)?;
    let remote_owners = owners(&remote_spaces, remote_items);
    let prior = previous.map(|p| &p.mapping);
    let mut source = match previous {
        Some(p) => p.source.iter().cloned().collect(),
        None => records::project(local)?,
    };
    choices.keep_local.retain(|key| source.contains_key(key));
    let is_split = |key: &Key| key.kind == "item"
        && local.items.get(&key.id).is_some_and(|item| matches!(item.kind, ItemKind::Split { .. }));
    let defaults: BTreeSet<_> = saved_local.iter()
        .filter(|key| key.kind != "last_selected" && !is_split(key) && source.contains_key(*key))
        .cloned().collect();
    let mut deleted: BTreeSet<_> = remote
        .winning()
        .iter()
        .filter(|(_, item)| item.operation.verb == Verb::Delete)
        .map(|(key, _)| key.clone())
        .collect();
    let before_rejoin = local;
    let mut rejoin = Rejoin::default();
    let mut rejoined;
    let local = if let Some(previous) = previous_state {
        let opaque = remote.opaque_keys();
        for (key, entry) in previous.winning() {
            if key.schema == 1 && matches!(key.kind.as_str(), "space" | "item")
                && entry.operation.body.is_some() && !remote.winning().contains_key(key)
                && !opaque.contains(key)
            {
                deleted.insert(key.clone());
            }
        }
        rejoined = local.clone();
        rejoin = reconcile_rejoin(
            &choices.kept, &mut rejoined, &source, previous,
            (remote_items, &remote_owners), &shown, &deleted,
        )?;
        if !rejoin.removed.is_empty() || !rejoin.stranded.is_empty() {
            let mut projected = records::project(&rejoined)?;
            for id in rejoin.open_spaces.keys() {
                let stamp = Key::v1("last_selected", id);
                if let Some(value) = source.remove(&stamp) { projected.insert(stamp, value); }
            }
            source = projected;
        }
        &rejoined
    } else {
        local
    };
    for id in local.profile_bindings.values() {
        let key = Key::v1("profile_name", &wire::hex(&id.0));
        if local.retired_profiles.contains(id)
            && shown.contains_key(&Key::v1("profile_deletion", &key.id))
            && !local.spaces.iter().any(|s| local.logical_profile_id(s.profile.directory()) == Some(*id))
        {
            source.remove(&key);
            source.remove(&Key::v1("archive_after", &key.id));
            continue;
        }
        if let std::collections::btree_map::Entry::Vacant(entry) = source.entry(key) {
            entry.insert(serde_json::to_vec(&crate::model::ProfileName {
                name: "Default".into(),
                user_renamed: false,
            })?);
        }
    }
    let review_local = local;
    let mut original = source.clone();
    let held: BTreeSet<_> = held.blocked.iter().filter(|key| {
        remote.opaque_key(key)
            || previous.is_none_or(|preview| preview.held.contains(*key))
                && remote.winning().contains_key(*key)
    }).chain(&held.review).cloned().collect();
    let missing: Vec<_> = held.iter().filter(|key| {
        matches!(key.kind.as_str(), "item" | "space")
            && source.contains_key(*key) && !shown.contains_key(*key)
    }).collect();
    let mut repaired;
    let local = if missing.is_empty() {
        local
    } else {
        repaired = local.clone();
        for key in missing {
            if let Some(op) = records::deletion(local, key) {
                repaired.apply(&op);
            }
            source.remove(key);
            source.remove(&Key::v1("last_selected", &key.id));
        }
        repaired.repair_tree();
        source.extend(records::project(&repaired)?);
        &repaired
    };
    let mut detached = source.clone();
    adjust_archive(local, &mut detached, &Projection::new(), &BTreeSet::new())?;
    for (key, raw) in &mut source {
        if key.kind != "item" || *raw == detached[key] {
            continue;
        }
        let item: ItemBody = serde_json::from_slice(raw)?;
        let profile = choices.kept.get(&item.profile)
            .or_else(|| choices.profiles.get(&item.profile))
            .unwrap_or(&item.profile);
        if !remote_items.get(&key.id).is_some_and(|old| {
            old.profile == *profile && old.same_placement(&item)
        }) {
            *raw = detached[key].clone();
        }
    }
    let local_items = items(&source)?;
    let live = |id: &String| {
        shown.contains_key(&Key::v1("profile_name", id))
            && !shown.contains_key(&Key::v1("profile_deletion", id))
    };
    let pair_count = choices.profiles.len() + choices.directories.len();
    choices
        .profiles
        .retain(|from, to| source.contains_key(&Key::v1("profile_name", from)) && live(to));
    choices.directories.retain(|id, _| live(id));
    let mut inputs = BTreeMap::new();
    if !choices.kept.is_empty() {
        let spaces = spaces(&source)?;
        choices.spaces.retain(|id, _| spaces.get(id).is_some_and(|s| !choices.kept.contains_key(&s.profile)));
        let context = digest(&serde_json::to_vec(&(
            group, &choices.kept, &choices.profiles, &choices.directories, &choices.spaces,
            before_rejoin.profile_bindings.iter().collect::<BTreeMap<_, _>>(),
            previous_state.map(|s| s.winning().iter().map(|(key, e)| (key, e.dot, &e.operation)).collect::<Vec<_>>()),
            review_version(&source, Some(local))?, review_version(&shown, None)?,
            deleted.iter().filter(|key| key.kind != "last_selected").collect::<Vec<_>>(),
        ))?);
        inputs.insert("kept".into(), wire::hex(&context));
    }
    let lost_pair = pair_count != choices.profiles.len() + choices.directories.len();
    if lost_pair || choices.inputs.get("kept") != inputs.get("kept") {
        choices.values.clear();
        choices.keep_local.retain(|key| defaults.contains(key));
    }
    if !saved_local.is_empty() {
        let context = wire::hex(&digest(&serde_json::to_vec(&(
            group, &saved_local, &defaults, &choices.profiles, &choices.directories, &choices.kept,
        ))?));
        if lost_pair || choices.inputs.get("keep_local") != Some(&context) {
            choices.keep_local.extend(defaults);
        }
        inputs.insert("keep_local".into(), context);
    }
    let input = |key: &Key, field: &str| -> Result<(String, String)> {
        Ok((
            serde_json::to_string(&(key, field))?,
            answer_input(&source, &shown, &choices.profiles, key, field)?,
        ))
    };
    let mut values = Vec::new();
    for v in choices.values {
        let (name, hash) = input(&v.key, &v.field)?;
        if choices.inputs.get(&name).is_some_and(|old| *old != hash) {
            continue;
        }
        if v.choice == Choice::KeepBoth
            && !matches!(
                (
                    local_items.get(&v.key.id).map(|i| &i.kind),
                    remote_items.get(&v.key.id).map(|i| &i.kind),
                ),
                (Some(ItemBodyKind::Tab { url: a, .. }),Some(ItemBodyKind::Tab { url: b, .. })) if a != b
            )
        {
            continue;
        }
        inputs.insert(name, hash);
        values.push(v);
    }
    choices.values = values;
    let mut mapping = map_profiles(local, &shown, &choices)?;
    let ownership_known = local.unresolved_profile_items().is_empty();
    if choices.kept.is_empty() && choices.profiles.is_empty()
        && choices.directories.is_empty()
        && ownership_known
        && local.profile_bindings.len() == 1
        && local.profile_deletions.is_empty()
        && let Some(default) = local.logical_profile_id("Default")
        && let Some(local_id) = untouched_default(&source)?
        && local_id == wire::hex(&default.0)
        && let Some(shared_id) = untouched_default(&shown)?
        && local_id != shared_id
    {
        mapping.profiles.insert(local_id, shared_id);
    }
    let local_spaces = spaces(&source)?;
    let local_owners = owners(&local_spaces, &local_items);
    let resolutions: BTreeMap<_, _> = choices
        .values
        .iter()
        .map(|entry| ((entry.key.clone(), entry.field.as_str()), entry.choice))
        .collect();
    if resolutions.len() != choices.values.len() {
        return Err(invalid("A preview resolution is duplicated"));
    }
    let mut occupied: BTreeSet<_> = local
        .items
        .keys()
        .chain(local_spaces.keys())
        .chain(remote_owners.keys())
        .chain(remote_spaces.keys())
        .cloned()
        .collect();
    occupied.extend(
        remote
            .frontiers()
            .into_keys()
            .filter(|key| matches!(key.kind.as_str(), "item" | "space" | "routing_rule"))
            .map(|key| key.id),
    );
    let mut conflicts = Vec::new();
    let mut original_exclusions = choices.keep_local.clone();
    dependents(&source, &local_items, &mut original_exclusions, Some(&saved_local))?;
    let mut sendable = source.clone();
    sendable.retain(|key, _| !original_exclusions.contains(key) || !saved_local.contains(key));
    let implicit = preflight_batches(&sendable)?.1;
    for (id, item) in &local.items {
        if !matches!(item.kind, ItemKind::Container) && !source.contains_key(&Key::v1("item", id)) {
            original_exclusions.insert(Key::v1("item", id));
        }
    }
    check_directories(local, &shown, &choices, &mapping, &mut conflicts)?;
    let mut retired_profile_labels = BTreeMap::new();
    for key in source
        .keys()
        .filter(|key| !original_exclusions.contains(*key))
    {
        let loses_schema = !held.contains(key) && remote.opaque_key(key);
        let retired_binding = key.kind == "profile_name"
            && shown.contains_key(&Key::v1("profile_deletion", &mapping.profile(&key.id)));
        if retired_binding && !loses_schema
            && let Some(directory) = review_local.bound_directory(ProfileId(wire::unhex(&key.id)?))
        {
            let name = review_local.profile_display_name(directory);
            let other_names = review_local.profile_directories().into_iter()
                .filter(|other| *other != directory)
                .map(|other| review_local.profile_display_name(other));
            let label = crate::model::profile_label(directory, name, other_names);
            retired_profile_labels.insert(key.id.clone(), label);
        }
        if loses_schema || retired_binding {
            conflicts.push(Conflict {
                key: key.clone(),
                field: if loses_schema {
                    "schema"
                } else {
                    "retired_profile"
                }
                .into(),
                local: Value::String(key.id.clone()),
                remote: Value::Null,
                keep_both: false,
            });
        }
    }
    let mut matched = BTreeMap::new();
    let mut use_shared = BTreeSet::new();
    let mut local_rebind = BTreeMap::new();
    let mut remote_rebind = BTreeMap::new();
    for (id, space) in &local_spaces {
        if original_exclusions.contains(&Key::v1("space", id)) {
            continue;
        }
        let prior_space = prior
            .and_then(|map| map.ids.get(id))
            .filter(|mapped| remote_spaces.contains_key(*mapped));
        let profile = mapping.profile(&space.profile);
        if choices.kept.contains_key(&space.profile) {
            continue;
        }
        if !choices.spaces.contains_key(id)
            && !remote_spaces.contains_key(id)
            && initial_space(space)
            && !local_spaces
                .iter()
                .any(|(other, s)| other != id && s.profile == space.profile)
            && ownership_known
            && !shown.contains_key(&Key::v1("profile_deletion", &profile))
            && !local_items
                .values()
                .any(|item| item.profile == space.profile)
            && let Some((shared, _)) = remote_spaces
                .iter()
                .filter(|(_, candidate)| candidate.profile == profile)
                .min_by_key(|(key, candidate)| (prior_space != Some(*key), &candidate.order, *key))
            && !local_spaces.contains_key(shared)
        {
            matched.insert(id.clone(), shared.clone());
            use_shared.insert(id);
            continue;
        }
        let target = choices
            .spaces
            .get(id)
            .or(prior_space)
            .or_else(|| remote_spaces.contains_key(id).then_some(id));
        if let Some(target) = target {
            let body = remote_spaces
                .get(target)
                .ok_or_else(|| invalid("Chosen remote space is unavailable"))?;
            let key = Key::v1("space", id);
            if profile != body.profile {
                match resolutions.get(&(key.clone(), "profile")) {
                    Some(Choice::Remote) => {
                        local_rebind.insert(id.clone(), body.profile.clone());
                    }
                    Some(Choice::Local) => {
                        remote_rebind.insert(target.clone(), profile);
                    }
                    _ => {
                        conflicts.push(Conflict {
                            key,
                            field: "profile".into(),
                            local: Value::String(profile),
                            remote: Value::String(body.profile.clone()),
                            keep_both: false,
                        });
                        continue;
                    }
                }
            }
            matched.insert(id.clone(), target.clone());
        }
    }
    if choices
        .spaces
        .keys()
        .any(|id| !local_spaces.contains_key(id))
    {
        return Err(invalid("Chosen local space is unavailable"));
    }
    for (id, space) in &local_spaces {
        let namespace = choices.kept.get(&space.profile).map(|p| wire::unhex(p)).transpose()?;
        let mapped = if let Some(target) = matched.get(id) {
            target.clone()
        } else if original_exclusions.contains(&Key::v1("space", id))
            || deleted.contains(&Key::v1("space", id))
            || remote.frontiers().contains_key(&Key::v1("space", id))
            || remote_owners.contains_key(id)
        {
            fresh(id, namespace.unwrap_or(group), &mut occupied)
        } else {
            id.clone()
        };
        if let Some(existing) = remote_spaces.get(&mapped) {
            for (from, to) in [
                (&space.today, &existing.today),
                (&space.pinned, &existing.pinned),
                (&space.favorites, &existing.favorites),
            ] {
                mapping.ids.insert(from.clone(), to.clone());
            }
        } else {
            let favorites = Space::favorites_id(&mapped);
            mapping.ids.insert(space.favorites.clone(), favorites);
            for root in [&space.pinned, &space.today] {
                let to = if original_exclusions.contains(&Key::v1("space", id))
                    || namespace.is_some() || remote_owners.contains_key(root)
                {
                    fresh(root, namespace.unwrap_or(group), &mut occupied)
                } else {
                    root.clone()
                };
                mapping.ids.insert(root.clone(), to);
            }
        }
        mapping.ids.insert(id.clone(), mapped);
    }
    if heads.is_none() && !local.routing_rules.is_empty() {
        let targets = super::merge::References::new(&source.iter().filter(|(k, _)| k.kind == "space").map(|(k, v)| (k, v.as_slice())).collect())?;
        for (key, raw) in original.iter_mut().filter(|(k, _)| k.kind == "routing_rule") {
            if let Some(Body::RoutingRule(mut rule)) = records::parse(key, raw)?
                && let Target::Space { id } = &rule.destination
                && !targets.target(&rule.destination, Some(&rule.profile))
                && local_rebind.get(id).is_none_or(|p| *p != mapping.profile(&rule.profile))
                && !matches!(shown.get(key).map(|v| records::parse(key, v)).transpose()?.flatten(),
                    Some(Body::RoutingRule(shared)) if shared.destination == mapping.target(rule.destination.clone())
                        && shared.profile == mapping.profile(&rule.profile)) {
                rule.destination = Target::MostRecent;
                *raw = serde_json::to_vec(&rule)?;
            }
        }
    }
    let local_changes = rebind_keys(&local_rebind, &local_owners, if heads.is_none() { &original } else { &source })?;
    mapping.record_profiles = local_changes
        .into_iter()
        .map(|(key, (_, profile))| (key, profile))
        .collect();
    let changed_remote = rebind_keys(&remote_rebind, &remote_owners, &shown)?;
    let remote_mapping = Mapping {
        record_profiles: changed_remote
            .iter()
            .map(|(key, (_, profile))| (key.clone(), profile.clone()))
            .collect(),
        ..Default::default()
    };
    let mut comparison = shown.clone();
    for key in changed_remote.keys() {
        comparison.insert(key.clone(), remote_mapping.record(key, &shown[key])?.1);
    }
    let mut collision_ids = BTreeSet::new();
    let mut shared_archive = BTreeSet::new();
    let mut extra_panes = BTreeMap::new();
    for (id, item) in &local_items {
        let key = Key::v1("item", id);
        let keep_both = resolutions.get(&(key.clone(), "kind.url")) == Some(&Choice::KeepBoth);
        if keep_both {
            if let Some(parent) = item.membership.parent.as_ref()
                && let Some(split) = local_items.get(parent)
                && matches!(split.kind, ItemBodyKind::Split { .. })
            {
                let split: ItemBody = serde_json::from_slice(&detached[&Key::v1("item", parent)])?;
                extra_panes.insert(id.clone(), split);
            }
        }
        let collides = remote_items.contains_key(id)
            || remote_owners.contains_key(id)
            || deleted.contains(&key);
        let archived = collides && inherited_archive(item, &local_items);
        let kind = std::mem::discriminant(&item.kind);
        let same_retired_item = if let Some(previous) = previous_state
            && archived
            && local.space_of(id).is_none()
            && remote_refs.retired.contains(&item.profile)
            && source.contains_key(&Key::v1("profile_deletion", &item.profile))
            && previous.winning().contains_key(&Key::v1("profile_deletion", &item.profile))
            && let Some(raw) = previous.winning().get(&key).and_then(|e| e.operation.body.as_deref())
            && let Some(Body::Item(old)) = records::parse(&key, raw)?
            && old.profile == item.profile && std::mem::discriminant(&old.kind) == kind
        {
            match remote_items.get(id) {
                Some(peer) => peer.profile == item.profile && peer.state == records::ItemState::Live
                    && std::mem::discriminant(&peer.kind) == kind,
                None => deleted.contains(&key) && item.state == records::ItemState::Archived
                    && matches!(item.kind, ItemBodyKind::Tab { .. })
                    && old.kind == item.kind && old.title == item.title,
            }
        } else {
            false
        };
        let restoring = rejoin.restored.contains_key(id) && remote_items.get(id).is_some_and(|peer| {
            mapping.record_profile(&key, &item.profile) == remote_mapping.record_profile(&key, &peer.profile)
        });
        let compatible = rejoin.verified.contains(id) || restoring || same_retired_item || remote_items.get(id).is_some_and(|peer| {
            if std::mem::discriminant(&peer.kind) != kind
                || item.state != peer.state
                || archived != inherited_archive(peer, remote_items)
                || mapping.record_profile(&key, &item.profile)
                    != remote_mapping.record_profile(&key, &peer.profile)
            {
                return false;
            }
            if archived && local.space_of(id).is_none() {
                shared_archive.insert(id.clone());
                return true;
            }
            local_owners.get(id).map(|space| mapping.id(space)) == remote_owners.get(id).cloned()
        });
        if keep_both || original_exclusions.contains(&key) || rejoin.unmatched.contains(id) || collides && !compatible {
            collision_ids.insert(id.clone());
        }
    }
    for (id, item) in &local_items {
        if held.contains(&Key::v1("item", id)) { continue; }
        if rejoin.verified.contains(id) && !collision_ids.contains(id) { continue; }
        let mut parent = Some(id.as_str());
        let mut seen = BTreeSet::new();
        while let Some(related) = parent.filter(|value| seen.insert(*value)) {
            if collision_ids.contains(related) {
                let assigned = prior
                    .and_then(|map| map.ids.get(id))
                    .filter(|assigned| {
                        *assigned != id && !deleted.contains(&Key::v1("item", assigned))
                    })
                    .cloned()
                    .unwrap_or_else(|| fresh(id, group, &mut occupied));
                mapping.ids.insert(id.clone(), assigned);
                break;
            }
            parent = if related == id {
                item.membership.parent.as_deref()
            } else {
                local_items
                    .get(related)
                    .and_then(|item| item.membership.parent.as_deref())
            };
        }
    }
    for key in &original_exclusions {
        if key.kind == "item" && !mapping.ids.contains_key(&key.id) {
            mapping
                .ids
                .insert(key.id.clone(), fresh(&key.id, group, &mut occupied));
        }
    }
    let rule_target = |rule: &records::RuleBody| match &rule.destination {
        Target::LittleWindow { profile } => Some(profile.clone()),
        Target::Space { id } => local_spaces.get(id).map(|s| s.profile.clone()),
        Target::MostRecent => None,
    };
    if !choices.kept.is_empty() {
        occupied.extend(local.routing_rules.keys().cloned());
        for (key, raw) in &source {
            if key.kind != "routing_rule" || key.id == crate::storage::INITIAL_MEET_RULE_ID
                || !deleted.contains(key)
            {
                continue;
            }
            let rule: records::RuleBody = serde_json::from_slice(raw)?;
            if choices.kept.contains_key(&rule.profile)
                || rule_target(&rule).is_some_and(|p| choices.kept.contains_key(&p))
            {
                mapping.ids.insert(key.id.clone(), fresh(&key.id, group, &mut occupied));
            }
        }
    }
    if mapping.ids.values().collect::<BTreeSet<_>>().len() != mapping.ids.len() {
        return Err(invalid("A preview ID mapping is not injective"));
    }
    let location_root = |id: &str| {
        let mut root = Key::v1("item", id);
        for child in local.ancestors(id) {
            let Some(parent) = &child.membership.parent else { break };
            if !rejoin.verified.contains(parent)
                || remote_items[&child.id].membership.parent.as_ref() != Some(parent)
                || remote_items[parent].profile != remote_items[id].profile
            {
                break;
            }
            root = Key::v1("item", parent);
        }
        root
    };
    if !rejoin.verified.is_empty() {
        for id in local_items.keys() {
            if let Some(parent) = local.ancestors(id).find(|a| rejoin.verified.contains(&a.id)
                && remote_items[&a.id].profile != local_items[&a.id].profile
                && resolutions.get(&(location_root(&a.id), "membership")) == Some(&Choice::Remote))
            {
                mapping.record_profiles.insert(Key::v1("item", id), remote_items[&parent.id].profile.clone());
                if let Some(space) = remote_owners.get(&parent.id) {
                    rejoin.open_spaces.insert(id.clone(), space.clone());
                }
            }
        }
    }
    let mut remapped = Projection::new();
    let mut local_only = BTreeSet::new();
    for (key, body) in &source {
        if held.contains(key) { continue; }
        if key.kind == "space" && use_shared.contains(&key.id) {
            continue;
        }
        let new_item = key.kind == "item" && mapping.ids.contains_key(&key.id);
        let body = if new_item {
            &detached[key]
        } else if heads.is_none() && key.kind == "routing_rule" {
            &original[key]
        } else {
            body
        };
        let (key_after, mut body) = mapping.map_record(key, body, &original_exclusions)?;
        if key.kind == "item"
            && (new_item || !extra_panes.is_empty()
                || !remote_items.contains_key(&key.id) && local.is_archived(&key.id))
        {
            let mut item: ItemBody = serde_json::from_slice(&body)?;
            if let Some(split) = extra_panes.get(&key.id) {
                let placement = &split.membership;
                if split.state == records::ItemState::Archived {
                    item.state = records::ItemState::Archived;
                    item.archived_at = split.archived_at;
                }
                item.membership = placement.clone();
                item.membership.parent = mapping.option(placement.parent.clone());
                item.membership.previous_parent = None;
            } else if let ItemBodyKind::Split { width_factors, .. } = &mut item.kind {
                for (pane, _) in width_factors {
                    if let Some(id) = extra_panes.keys().find(|id| mapping.id(id) == *pane) {
                        *pane = id.clone();
                    }
                }
            }
            if !remote_items.contains_key(&key_after.id)
                && let Some(parent) = item.membership.parent.as_ref()
                && remote_items.contains_key(parent)
                && local.is_archived(&key.id)
                && !remote_refs.accepts(&key_after.id, &Body::Item(item.clone()), None)
            {
                item.membership.previous_parent = item.membership.parent.take();
                item.state = records::ItemState::Archived;
                item.archived_at.get_or_insert(local.items[&key.id].lifecycle_changed_at);
            }
            body = serde_json::to_vec(&item)?;
        }
        if original_exclusions.contains(key) {
            local_only.insert(key_after);
        } else if remapped.insert(key_after, body).is_some() {
            return Err(invalid("Two local rows map to the same shared key"));
        }
    }
    for key in &original_exclusions {
        if !source.contains_key(key) && key.kind == "item" {
            local_only.insert(Key::v1("item", &mapping.id(&key.id)));
        }
    }
    let original_spaces = local_spaces.keys().filter_map(|id| {
        mapping.ids.get(id).filter(|new| *new != id).map(|new| (new.as_str(), id.as_str()))
    }).collect();
    align_orders(&mut remapped, &comparison, &original_spaces)?;
    let mut additions: Projection = changed_remote
        .keys()
        .map(|key| (key.clone(), comparison[key].clone()))
        .collect();
    let mut added = Vec::new();
    for (key, value) in remapped {
        if key.kind == "key_binding" && !crate::key_bindings::known_command(&key.id) { continue; }
        if deleted.contains(&key)
            && !matches!(
                key.kind.as_str(),
                "settings" | "key_binding" | "archive_after" | "routing_default"
            )
        {
            continue;
        }
        if let Some(remote_raw) = comparison.get(&key) {
            let mut left: Value = serde_json::from_slice(&value)?;
            let shared: Value = serde_json::from_slice(remote_raw)?;
            let mut right = shared.clone();
            if key.kind == "item" {
                if rejoin.verified.contains(&key.id) {
                    let mut use_remote = false;
                    if remote_items[&key.id].profile != local_items[&key.id].profile {
                        let root = location_root(&key.id);
                        match resolutions.get(&(root.clone(), "membership")) {
                            Some(Choice::Remote) => use_remote = true,
                            Some(Choice::Local) => {}
                            _ if root != key => {}
                            _ => conflicts.push(Conflict {
                                key: key.clone(), field: "membership".into(),
                                local: serde_json::to_value(&local_items[&key.id].membership)?,
                                remote: right["membership"].clone(),
                                keep_both: false,
                            }),
                        }
                    }
                    let (from, to) = if use_remote { (&right, &mut left) } else { (&left, &mut right) };
                    let object = to.as_object_mut().ok_or_else(|| invalid("Invalid item placement"))?;
                    for field in ["profile", "state", "membership", "source_today", "archived_at", "retention"] {
                        if let Some(value) = from.get(field) {
                            object.insert(field.into(), value.clone());
                        } else {
                            object.remove(field);
                        }
                    }
                }
                let stranded = rejoin.stranded.contains(&key.id) && left["state"] == "archived" && right["state"] == "archived";
                if stranded && rejoin.restored.contains_key(&key.id)
                    && matches!(local_items[&key.id].kind, ItemBodyKind::Split { .. })
                    && !remote_refs.accepts(&key.id, &Body::Item(remote_items[&key.id].clone()), None)
                {
                    right["membership"] = left["membership"].clone();
                }
                if shared_archive.contains(&key.id) || stranded {
                    for field in ["membership", "source_today"] {
                        left[field] = right[field].clone();
                    }
                    if stranded { left["archived_at"] = right["archived_at"].clone(); }
                }
                if let Some(same_placement) = rejoin.restored.get(&key.id) {
                    right.as_object_mut().ok_or_else(|| invalid("Invalid shared item"))?.remove("retention");
                    if left["state"] == "live" && right["state"] == "archived" {
                        for field in ["state", "source_today", "archived_at"] {
                            right[field] = left[field].clone();
                        }
                        if *same_placement {
                            right["membership"] = left["membership"].clone();
                        }
                    }
                }
                if left["state"] != right["state"] {
                    for field in ["state", "membership", "source_today", "archived_at"] {
                        left[field] = right[field].clone();
                    }
                }
                left["membership"]["hlc"] = right["membership"]["hlc"].clone();
            }
            if key.kind == "last_selected" {
                if left.as_u64() > right.as_u64() {
                    additions.insert(key, value);
                }
                continue;
            }
            let original_key = source
                .keys()
                .find(|candidate| {
                    candidate.kind == key.kind
                        && (candidate.id == key.id
                            || mapping.ids.get(&candidate.id) == Some(&key.id)
                            || mapping.profiles.get(&candidate.id) == Some(&key.id))
                })
                .unwrap_or(&key);
            let default = if key.kind == "settings" {
                serde_json::to_value(Settings::default())?
            } else {
                Value::Null
            };
            let merged = merge_value(
                original_key,
                "",
                left,
                right,
                &default,
                &resolutions,
                &mut conflicts,
            )?;
            if merged != shared {
                additions.insert(key, serde_json::to_vec(&merged)?);
            }
        } else {
            added.push(key.clone());
            additions.insert(key, value);
        }
    }
    resolve_shortcuts(&comparison, &mut additions, &resolutions, &mut conflicts)?;
    let groups = changed_remote
        .iter()
        .map(|(key, (space, _))| (key.clone(), space.clone()))
        .collect();
    let (batches, mut too_large) = if heads.is_some() {
        prepare_batches(&additions, &shown, &groups)?
    } else {
        replica_batches(&additions, &shown, &groups, (!choices.kept.is_empty()).then_some(remote_items), remote)?
    };
    too_large.extend(implicit.difference(&original_exclusions).cloned());
    if !choices.kept.is_empty() {
        for key in &implicit {
            if key.kind == "item" && local_items.get(&key.id).is_some_and(|item| {
                choices.kept.contains_key(&item.profile)
                    && inherits(item, &local_items, |row| matches!(row.kind, ItemBodyKind::Split { .. }))
            }) {
                too_large.insert(key.clone());
            }
        }
    }
    if conflicts.is_empty() && too_large.is_empty() {
        super::merge::validate_initial(&shown, &batches)?;
    }
    let mut kept_profiles = BTreeMap::new();
    if heads.is_none() {
        for directory in before_rejoin.profile_directories() {
            let Some(id) = before_rejoin.logical_profile_id(directory) else { continue };
            let old = wire::hex(&id.0);
            if remote_refs.retired.contains(&old) && !choices.profiles.contains_key(&old) {
                let others = before_rejoin.profile_directories().into_iter()
                    .filter(|d| *d != directory).map(|d| before_rejoin.profile_display_name(d));
                let name = before_rejoin.profile_display_name(directory);
                kept_profiles.insert(old, review::KeptProfile {
                    label: crate::model::profile_label(directory, name, others),
                    ..Default::default()
                });
            }
        }
    }
    if !kept_profiles.is_empty() {
        let prior = previous_state.map(remote_records).unwrap_or_default();
        for (key, raw) in records::project(before_rejoin)? {
            if original_exclusions.contains(&key) { continue; }
            match records::parse(&key, &raw)? {
                Some(Body::Space(space)) => {
                    if let Some(info) = kept_profiles.get_mut(&space.profile) { info.spaces += 1; }
                }
                Some(Body::RoutingRule(rule)) => {
                    if key.id == crate::storage::INITIAL_MEET_RULE_ID && deleted.contains(&key) { continue; }
                    if let Some(info) = kept_profiles.get_mut(&rule.profile) { info.rules += 1; }
                    if let Some(target) = rule_target(&rule)
                        && target != rule.profile && let Some(info) = kept_profiles.get_mut(&target)
                    {
                        info.rules += 1;
                    }
                }
                Some(Body::Item(item)) => {
                    let Some(info) = kept_profiles.get_mut(&item.profile) else { continue };
                    let id = mapping.id(&key.id);
                    if choices.kept.contains_key(&item.profile)
                        && !additions.contains_key(&Key::v1("item", &id)) { continue; }
                    match item.kind {
                        ItemBodyKind::Tab { .. } => info.tabs += 1,
                        ItemBodyKind::Folder => info.folders += 1,
                        ItemBodyKind::Split { .. } => info.splits += 1,
                    }
                    if deleted.contains(&key) { info.recreated += 1; }
                    if let Some(peer) = remote_items.get(&key.id)
                        && peer.profile == item.profile && inherited_archive(peer, remote_items)
                        && !before_rejoin.is_archived(&key.id)
                        && let Some(old) = prior.get(&key)
                        && let Some(Body::Item(old)) = records::parse(&key, old)?
                        && old.profile == item.profile
                        && std::mem::discriminant(&old.kind) == std::mem::discriminant(&item.kind)
                        && std::mem::discriminant(&peer.kind) == std::mem::discriminant(&item.kind)
                        && (!choices.kept.contains_key(&item.profile) || id == key.id)
                    {
                        info.from_archive += 1;
                    }
                }
                _ => {}
            }
        }
    }
    if previous_state.is_some() {
        let mut merged = remote_refs.items;
        merged.extend(items(&additions)?);
        let lost = before_rejoin.items.values().filter(|item| {
            if matches!(item.kind, ItemKind::Container)
                || original_exclusions.contains(&Key::v1("item", &item.id)) { return false; }
            let archived = before_rejoin.is_archived(&item.id);
            let retained = |id: &String| merged.get(id).is_some_and(|after| {
                archived || !inherited_archive(after, &merged)
            });
            !retained(&item.id) && !mapping.ids.get(&item.id).is_some_and(retained)
        });
        rejoin.remove_or_archive = rejoin.removed.iter().filter(|key| key.kind == "space").count()
            + lost.count();
    }
    let markers: BTreeSet<_> = shown
        .keys()
        .chain(additions.keys())
        .filter(|key| key.kind == "profile_deletion")
        .cloned()
        .collect();
    for conflict in &conflicts {
        let (name, hash) = input(&conflict.key, &conflict.field)?;
        inputs.insert(name, hash);
    }
    choices.inputs = inputs;
    let remote_version = review_version(&shown, None)?;
    let approved_content = digest(&serde_json::to_vec(&(
        &mapping,
        &choices,
        review_version(&original, Some(review_local))?,
        &held,
        &rejoin.removed,
        &rejoin.stranded,
        &rejoin.restored,
        deleted.iter().filter(|key| key.kind != "last_selected").collect::<Vec<_>>(),
        &conflicts,
        &local_only,
        &markers,
        remote_version,
    ))?);
    let rebound = mapping
        .record_profiles
        .keys()
        .chain(changed_remote.keys())
        .cloned()
        .collect();
    Ok(Preview {
        saved_local,
        rejoin,
        kept_profiles,
        held,
        empty_spaces: use_shared.into_iter().cloned().collect(),
        choices,
        meet_removed: deleted.contains(&Key::v1(
            "routing_rule",
            crate::storage::INITIAL_MEET_RULE_ID,
        )),
        approved_content,
        heads: heads.unwrap_or_default(),
        mapping,
        conflicts,
        local_only,
        too_large,
        added,
        matched_spaces: matched.into_iter().collect(),
        markers: markers.into_iter().collect(),
        rebound,
        source: original.into_iter().collect(),
        retired_profile_labels,
        batches,
        remote: shown.into_iter().collect(),
        original_exclusions,
    })
}

fn answer_input(
    source: &Projection,
    shown: &Projection,
    profiles: &BTreeMap<String, String>,
    key: &Key,
    field: &str,
) -> Result<String> {
    let mut target = key.clone();
    if matches!(key.kind.as_str(), "profile_name" | "archive_after") {
        if let Some(id) = profiles.get(&key.id) {
            target.id = id.clone();
        }
    } else if let Some(id) = field.strip_prefix("shortcut.") {
        target.id = id.to_owned();
    }
    let value = |rows: &Projection, k: &Key| -> Result<Value> {
        let Some(raw) = rows.get(k) else {
            return Ok(Value::Null);
        };
        let row = stable(k, raw, None)?;
        Ok(match field {
            "route" => serde_json::json!([row["profile"], row["destination"]]),
            "" => row,
            _ if field.starts_with("shortcut.") => row,
            _ => field.split('.').fold(&row, |v, f| &v[f]).clone(),
        })
    };
    let pair = (value(&source, key)?, value(&shown, &target)?);
    Ok(wire::hex(&digest(&serde_json::to_vec(&pair)?)))
}

fn initial_space(space: &records::SpaceBody) -> bool {
    space.title == "Space" && space.icon.is_none() && space.look.is_none()
}

fn untouched_default(rows: &Projection) -> Result<Option<String>> {
    use crate::routing::{MatchStyle, UrlCondition};
    let mut profile = None;
    let mut rule = None;
    let mut space = None;
    for (key, raw) in rows {
        match records::parse(key, raw)? {
            Some(Body::ProfileName(name))
                if profile.is_none() && name.name == "Default" && !name.user_renamed =>
            {
                profile = Some(key.id.clone())
            }
            Some(Body::RoutingRule(body))
                if key.id == crate::storage::INITIAL_MEET_RULE_ID
                    && body.order == crate::order::key_between(None, None)
                    && body.destination == Target::MostRecent
                    && body.conditions
                        == [UrlCondition {
                            style: MatchStyle::Contains,
                            text: "meet.google.com".into(),
                        }] =>
            {
                rule = Some(body.profile)
            }
            Some(Body::Space(body)) if space.is_none() && initial_space(&body) => {
                space = Some(body.profile)
            }
            Some(Body::InitialReady(_) | Body::DeviceLabel(_)) => (),
            _ => return Ok(None),
        }
    }
    Ok(profile.filter(|id| Some(id) == rule.as_ref() && Some(id) == space.as_ref()))
}

fn map_profiles(local: &Workspace, remote: &Projection, choices: &Choices) -> Result<Mapping> {
    let local_ids: BTreeSet<_> = local
        .profile_bindings
        .values()
        .map(|id| wire::hex(&id.0))
        .collect();
    let mut map = Mapping::default();
    for (local_id, remote_id) in &choices.profiles {
        if !local_ids.contains(local_id)
            || !remote.contains_key(&Key::v1("profile_name", remote_id))
            || remote.contains_key(&Key::v1("profile_deletion", remote_id))
        {
            return Err(invalid(
                "Profile mapping requires an available local and remote profile",
            ));
        }
        map.profiles.insert(local_id.clone(), remote_id.clone());
    }
    map.profiles.extend(choices.kept.clone());
    let resulting: Vec<_> = local_ids.iter().map(|id| map.profile(id)).collect();
    if resulting.iter().collect::<BTreeSet<_>>().len() != resulting.len() {
        return Err(invalid("Two logical profiles map to the same binding"));
    }
    Ok(map)
}

fn check_directories(
    local: &Workspace,
    remote: &Projection,
    choices: &Choices,
    mapping: &Mapping,
    conflicts: &mut Vec<Conflict>,
) -> Result<()> {
    let bound: BTreeSet<_> = local
        .profile_bindings
        .values()
        .map(|id| mapping.profile(&wire::hex(&id.0)))
        .collect();
    let mut used = BTreeSet::new();
    for (id, directory) in &choices.directories {
        if !remote.contains_key(&Key::v1("profile_name", id))
            || remote.contains_key(&Key::v1("profile_deletion", id))
            || bound.contains(id)
            || local.profile_bindings.contains_key(directory)
            || !used.insert(directory)
            || directory.is_empty()
            || directory == "."
            || directory == ".."
            || directory.contains(['/', '\\', '\0'])
        {
            return Err(invalid(
                "Remote profiles require distinct empty local Chromium directories",
            ));
        }
    }
    for key in remote.keys().filter(|key| key.kind == "profile_name") {
        if !bound.contains(&key.id)
            && !choices.directories.contains_key(&key.id)
            && !remote.contains_key(&Key::v1("profile_deletion", &key.id))
        {
            conflicts.push(Conflict {
                key: key.clone(),
                field: "directory".into(),
                local: Value::Null,
                remote: Value::String(key.id.clone()),
                keep_both: false,
            });
        }
    }
    Ok(())
}

fn spaces(records: &Projection) -> Result<BTreeMap<String, records::SpaceBody>> {
    records
        .iter()
        .filter(|(key, _)| key.kind == "space" && key.schema == 1)
        .map(|(key, raw)| {
            let Some(Body::Space(space)) = records::parse(key, raw)? else {
                return Err(invalid("Invalid space"));
            };
            Ok((key.id.clone(), space))
        })
        .collect()
}

fn align_orders(local: &mut Projection, remote: &Projection, original_spaces: &BTreeMap<&str, &str>) -> Result<()> {
    type Groups = BTreeMap<(String, Option<String>), Vec<(String, Key)>>;
    fn groups(records: &Projection) -> Result<Groups> {
        let mut groups = Groups::new();
        for (key, raw) in records {
            if key.schema != 1 || !matches!(key.kind.as_str(), "item" | "space" | "routing_rule") {
                continue;
            }
            let body: Value = serde_json::from_slice(raw)?;
            let place = if key.kind == "item" { &body["membership"] } else { &body };
            let Some(order) = place["order"].as_str() else { continue };
            let parent = place["parent"].as_str().map(str::to_owned);
            groups
                .entry((key.kind.clone(), parent))
                .or_default()
                .push((order.to_owned(), key.clone()));
        }
        Ok(groups)
    }
    if remote.is_empty() {
        return Ok(());
    }
    let shared = groups(remote)?;
    for (parent, mut rows) in groups(local)? {
        let remapped = parent.0 == "space" && !original_spaces.is_empty();
        if !remapped && !shared.contains_key(&parent) { continue; }
        let others = shared.get(&parent).map(Vec::as_slice).unwrap_or_default();
        let keys: BTreeMap<_, _> = others.iter().map(|(order, key)| (key, order.as_str())).collect();
        if remapped {
            rows.sort_by(|(a, x), (b, y)| a.cmp(b).then_with(|| {
                let original = |id| original_spaces.get(id).copied().unwrap_or(id);
                original(x.id.as_str()).cmp(original(y.id.as_str()))
            }));
        } else {
            rows.sort();
        }
        let anchors: Vec<_> = rows
            .iter()
            .enumerate()
            .filter_map(|(i, (_, key))| keys.get(key).map(|&order| (i, order, key)))
            .collect();
        if !anchors.windows(2).all(|w| (w[0].1, w[0].2) < (w[1].1, w[1].2))
            || (!remapped || rows.is_sorted()) && anchors.iter().all(|&(i, order, _)| rows[i].0 == order)
        {
            continue;
        }
        let mut write = |key: &Key, order: &str| -> Result<()> {
            let raw = local.get_mut(key).unwrap();
            let mut body: Value = serde_json::from_slice(raw)?;
            let place = if key.kind == "item" {
                &mut body["membership"]
            } else {
                &mut body
            };
            place["order"] = Value::String(order.to_owned());
            *raw = serde_json::to_vec(&body)?;
            Ok(())
        };
        let mut start = 0;
        let mut lower: Option<(&str, &Key)> = None;
        let mut deferred = Vec::new();
        for upper in anchors.into_iter().map(Some).chain(std::iter::once(None)) {
            let end = upper.map_or(rows.len(), |(i, _, _)| i);
            let gap = rows[start..end].iter().map(|(_, key)| key);
            let lo = lower.map(|(order, _)| order);
            let hi = upper.map(|(_, order, _)| order);
            if let (Some((a, left)), Some((_, b, right))) = (lower, upper)
                && a == b
            {
                let mut previous = left;
                for key in gap {
                    if deferred.is_empty() && previous < key && key < right {
                        write(key, a)?;
                        previous = key;
                    } else {
                        deferred.push(key);
                    }
                }
            } else {
                let bound = if deferred.is_empty() {
                    hi
                } else {
                    others.iter().map(|(k, _)| k.as_str()).filter(|&k| Some(k) > lo).min()
                };
                deferred.extend(gap);
                let orders = crate::order::between_many(lo, bound, deferred.len());
                for (key, order) in deferred.drain(..).zip(orders) {
                    write(key, &order)?;
                }
            }
            if let Some((i, order, key)) = upper {
                write(key, order)?;
                lower = Some((order, key));
                start = i + 1;
            }
        }
    }
    Ok(())
}

fn items(records: &Projection) -> Result<BTreeMap<String, ItemBody>> {
    records
        .iter()
        .filter(|(key, _)| key.kind == "item" && key.schema == 1)
        .map(|(key, raw)| {
            let Some(Body::Item(item)) = records::parse(key, raw)? else {
                return Err(invalid("Invalid item"));
            };
            Ok((key.id.clone(), item))
        })
        .collect()
}

fn owners(
    spaces: &BTreeMap<String, records::SpaceBody>,
    items: &BTreeMap<String, ItemBody>,
) -> BTreeMap<String, String> {
    let mut owners = BTreeMap::new();
    for (id, space) in spaces {
        for root in [&space.today, &space.pinned, &space.favorites] {
            owners.insert(root.clone(), id.clone());
        }
    }
    for (id, item) in items {
        let mut pending = item
            .membership
            .parent
            .as_deref()
            .or(item.source_today.as_deref());
        let mut seen = BTreeSet::new();
        while let Some(parent) = pending.filter(|parent| seen.insert(*parent)) {
            if let Some(owner) = owners.get(parent) {
                owners.insert(id.clone(), owner.clone());
                break;
            }
            pending = items.get(parent).and_then(|item| {
                item.membership
                    .parent
                    .as_deref()
                    .or(item.source_today.as_deref())
            });
        }
    }
    owners
}

fn inherited_archive(item: &ItemBody, items: &BTreeMap<String, ItemBody>) -> bool {
    inherits(item, items, |i| i.state == records::ItemState::Archived)
}

fn inherits<'a>(mut item: &'a ItemBody, items: &'a BTreeMap<String, ItemBody>, matches: impl Fn(&ItemBody) -> bool) -> bool {
    let mut seen = BTreeSet::new();
    while !matches(item) {
        let Some(parent) = item
            .membership
            .parent
            .as_deref()
            .filter(|parent| seen.insert(*parent))
            .and_then(|parent| items.get(parent))
        else {
            return false;
        };
        item = parent;
    }
    true
}

fn rebind_keys(
    changes: &BTreeMap<String, String>,
    owners: &BTreeMap<String, String>,
    records: &Projection,
) -> Result<BTreeMap<Key, (String, String)>> {
    let mut rebound = BTreeMap::new();
    if changes.is_empty() {
        return Ok(rebound);
    }
    for (key, raw) in records {
        let owner = match records::parse(key, raw)? {
            Some(Body::Space(_)) => Some(key.id.clone()),
            Some(Body::Item(_)) => owners.get(&key.id).cloned(),
            Some(Body::RoutingRule(rule)) => match rule.destination {
                Target::Space { id } => Some(id),
                _ => None,
            },
            _ => None,
        };
        if let Some(space) = owner
            && let Some(profile) = changes.get(&space)
        {
            rebound.insert(key.clone(), (space, profile.clone()));
        }
    }
    Ok(rebound)
}

fn resolve_shortcuts(
    shared: &Projection,
    additions: &mut Projection,
    resolutions: &BTreeMap<(Key, &str), Choice>,
    conflicts: &mut Vec<Conflict>,
) -> Result<()> {
    let mut claimed = BTreeMap::new();
    for command in crate::key_bindings::commands() {
        let key = Key::v1("key_binding", &command.id);
        let Some(raw) = additions.get(&key).or_else(|| shared.get(&key)) else {
            continue;
        };
        let Some(binding) =
            serde_json::from_slice::<Option<crate::key_bindings::KeyCombination>>(raw)?
        else {
            continue;
        };
        let chord = serde_json::to_vec(&binding)?;
        if let Some(previous) = claimed.insert(chord.clone(), key.clone()) {
            if !additions.contains_key(&previous) && !additions.contains_key(&key) { continue; }
            let (local, remote) = if additions.contains_key(&key) {
                (key, previous)
            } else {
                (previous, key)
            };
            let field = format!("shortcut.{}", remote.id);
            let (winner, loser) = match resolutions.get(&(local.clone(), field.as_str())) {
                Some(Choice::Local) => (local, remote),
                Some(Choice::Remote) => (remote, local),
                _ => {
                    conflicts.push(Conflict {
                        key: local.clone(),
                        field,
                        local: Value::String(local.id),
                        remote: Value::String(remote.id),
                        keep_both: false,
                    });
                    continue;
                }
            };
            claimed.insert(chord, winner);
            additions.insert(loser, b"null".to_vec());
        }
    }
    Ok(())
}

fn split_ratios(kind: &Value) -> Result<Vec<(String, f64)>> {
    let mut widths: Vec<(String, f64)> = serde_json::from_value(kind["width_factors"].clone())?;
    widths.sort_by(|a, b| a.0.cmp(&b.0));
    normalize_widths(&mut widths);
    Ok(widths)
}

pub(super) fn normalize_widths(widths: &mut [(String, f64)]) {
    let max = widths.iter().map(|(_, w)| *w).fold(0.0, f64::max);
    let total: f64 = widths.iter().map(|(_, w)| w / max).sum();
    for (_, width) in widths { *width = ((*width / max) / total).max(f64::MIN_POSITIVE); }
}

fn exclude_widths(widths: &mut Vec<(String, f64)>, excluded: &BTreeSet<Key>) -> bool {
    let count = widths.len();
    widths.retain(|(pane, _)| !excluded.contains(&Key::v1("item", pane)));
    if widths.len() == count { return false; }
    normalize_widths(widths);
    true
}

fn merge_value(
    key: &Key,
    field: &str,
    local: Value,
    remote: Value,
    default: &Value,
    resolutions: &BTreeMap<(Key, &str), Choice>,
    conflicts: &mut Vec<Conflict>,
) -> Result<Value> {
    if key.kind == "item" && field == "archived_at" {
        return Ok(if local.as_u64() > remote.as_u64() {
            local
        } else {
            remote
        });
    }
    if local == remote {
        return Ok(remote);
    }
    if field == "kind" && local["type"] == "split" && remote["type"] == "split"
        && local["orientation"] == remote["orientation"]
    {
        let a = split_ratios(&local)?;
        let b = split_ratios(&remote)?;
        if a.len() == b.len() && a.iter().zip(&b).all(|((i, x), (j, y))| i == j && (x - y).abs() < 1e-9) {
            return Ok(remote);
        }
    }
    if key.kind == "profile_name"
        && field.is_empty()
        && local["user_renamed"] != remote["user_renamed"]
    {
        return Ok(if local["user_renamed"] == true {
            local
        } else {
            remote
        });
    }
    if !default.is_null() {
        if local == *default {
            return Ok(remote);
        }
        if remote == *default {
            return Ok(local);
        }
    }
    if let Some(value) = resolutions.get(&(key.clone(), field)) {
        return match value {
            Choice::Local => Ok(local),
            Choice::Remote => Ok(remote),
            Choice::KeepBoth if key.kind == "item" && field == "kind.url" => Ok(remote),
            Choice::KeepBoth => Err(invalid(
                "Keep both is available only for differing tab URLs",
            )),
        };
    }
    let merge_fields = field.is_empty()
        && !matches!(key.kind.as_str(), "key_binding" | "routing_default")
        || key.kind == "settings" && matches!(field, "privacy" | "site_defaults")
        || field == "kind" && local.get("type") == Some(&Value::String("tab".into()));
    if merge_fields && let (Some(left), Some(right)) = (local.as_object(), remote.as_object()) {
        let mut merged = right.clone();
        let paired = key.kind == "routing_rule"
            && local["profile"] != remote["profile"]
            && local["destination"] != remote["destination"]
            && [&local, &remote]
                .iter()
                .any(|v| v["destination"]["id"].is_string());
        if paired {
            let route = |v: &Value| serde_json::json!({"profile":v["profile"],"destination":v["destination"]});
            let selected = merge_value(
                key,
                "route",
                route(&local),
                route(&remote),
                &Value::Null,
                resolutions,
                conflicts,
            )?;
            merged.insert("profile".into(), selected["profile"].clone());
            merged.insert("destination".into(), selected["destination"].clone());
        }
        for (name, value) in left {
            if paired && matches!(name.as_str(), "profile" | "destination") {
                continue;
            }
            if field == "kind" && name == "saved_title" {
                if left.get("url") != right.get("url") {
                    if resolutions.get(&(key.clone(), "kind.url")) == Some(&Choice::Local) {
                        merged.insert(name.clone(), value.clone());
                    }
                    continue;
                }
                if right.get(name).is_some_and(|v| !v.is_null()) {
                    continue;
                }
            }
            let other = right.get(name).cloned().unwrap_or(Value::Null);
            let field = if field.is_empty() {
                name.clone()
            } else {
                format!("{field}.{name}")
            };
            let default_value = default.get(name).unwrap_or(&Value::Null);
            merged.insert(
                name.clone(),
                merge_value(
                    key,
                    &field,
                    value.clone(),
                    other,
                    default_value,
                    resolutions,
                    conflicts,
                )?,
            );
        }
        return Ok(Value::Object(merged));
    }
    if (local.is_null() || remote.is_null()) && key.kind != "key_binding" && field != "membership" {
        return Ok(if local.is_null() { remote } else { local });
    }
    conflicts.push(Conflict {
        key: key.clone(),
        field: field.into(),
        local,
        remote: remote.clone(),
        keep_both: key.kind == "item" && field == "kind.url",
    });
    Ok(remote)
}

pub(super) fn exclude_local_edits(records: &mut Projection, excluded: &mut BTreeSet<Key>) -> Result<()> {
    if excluded.is_empty() { return Ok(()); }
    let items = items(records)?;
    dependents(records, &items, excluded, None)?;
    for (id, mut item) in items {
        if let ItemBodyKind::Split { width_factors, .. } = &mut item.kind
            && exclude_widths(width_factors, excluded)
        {
            records.insert(Key::v1("item", &id), serde_json::to_vec(&item)?);
        }
    }
    Ok(())
}

fn dependents(records: &Projection, items: &BTreeMap<String, ItemBody>, excluded: &mut BTreeSet<Key>, saved_local: Option<&BTreeSet<Key>>) -> Result<()> {
    if excluded.is_empty() { return Ok(()); }
    let spaces = spaces(records)?;
    let owners = owners(&spaces, items);
    let mut splits = BTreeMap::<_, Vec<_>>::new();
    for (id, item) in items {
        if let Some(parent) = &item.membership.parent
            && items.get(parent).is_some_and(|row| matches!(row.kind, ItemBodyKind::Split { .. }))
        {
            splits.entry(parent).or_default().push(Key::v1("item", id));
        }
    }
    loop {
        let count = excluded.len();
        for (id, space) in &spaces {
            if excluded.contains(&Key::v1("profile_name", &space.profile)) {
                excluded.insert(Key::v1("space", id));
            }
        }
        for (id, item) in items {
            let key = Key::v1("item", id);
            let parent = item
                .membership
                .parent
                .as_deref()
                .map(|id| Key::v1("item", id));
            let under_excluded = parent.as_ref().is_some_and(|key| excluded.contains(key))
                || owners
                    .get(id)
                    .is_some_and(|owner| excluded.contains(&Key::v1("space", owner)))
                || excluded.contains(&Key::v1("profile_name", &item.profile));
            if under_excluded {
                excluded.insert(key);
            }
        }
        for (parent, panes) in &splits {
            if panes.iter().all(|key| excluded.contains(key))
                || saved_local.is_some_and(|saved| panes.iter().any(|key| excluded.contains(key) && !saved.contains(key)))
            {
                excluded.insert(Key::v1("item", parent));
            }
        }
        if excluded.len() == count {
            break;
        }
    }
    for (key, raw) in records {
        let private_profile = |id: &str| excluded.contains(&Key::v1("profile_name", id));
        let private_space = |id: &str| excluded.contains(&Key::v1("space", id));
        let private_target = |target: Target| match target {
            Target::Space { id } => private_space(&id),
            Target::LittleWindow { profile } => private_profile(&profile),
            Target::MostRecent => false,
        };
        let local = match key.kind.as_str() {
            "last_selected" => excluded.contains(&Key::v1("item", &key.id)),
            "archive_after" => private_profile(&key.id),
            "routing_rule" | "routing_default" | "settings" => match records::parse(key, raw)? {
                Some(Body::RoutingRule(rule)) => private_profile(&rule.profile) || private_target(rule.destination),
                Some(Body::RoutingDefault(target)) => private_target(target),
                Some(Body::Settings(settings)) => matches!(settings.little_window_open_in,
                    LittleWindowOpenIn::Space(id) if private_space(&id)),
                _ => false,
            },
            _ => false,
        };
        if local { excluded.insert(key.clone()); }
    }
    Ok(())
}

fn adjust_archive(
    local: &Workspace,
    source: &mut Projection,
    prior: &Projection,
    shared_roots: &BTreeSet<String>,
) -> Result<()> {
    for item in local.items.values() {
        let Some(owner) = item.profile_id else { continue };
        if matches!(item.kind, ItemKind::Container)
            || local.space_of(&item.id).is_some()
            || !local.is_archived(&item.id)
            || local.bound_directory(owner).is_none() && !local.retired_profiles.contains(&owner)
        {
            continue;
        }
        let key = Key::v1("item", &item.id);
        let Some(raw) = source.get_mut(&key) else { continue };
        let Some(Body::Item(mut body)) = records::parse(&key, raw)? else { continue };
        let space = local.fallback_today(item, item.profile_id, None, body.source_today.as_deref());
        let parent = item
            .membership
            .parent
            .as_ref()
            .and_then(|id| local.items.get(id));
        if parent.is_some_and(|row| {
            row.profile_id == item.profile_id
                && match row.kind {
                    ItemKind::Container => shared_roots.contains(&row.id),
                    ItemKind::Folder | ItemKind::Split { .. } => true,
                    ItemKind::Tab { .. } => false,
                }
        }) {
            continue;
        }
        if let Some(old) = prior.get(&key)
            && let Some(Body::Item(old)) = records::parse(&key, old)?
            && old.profile == body.profile && old.same_placement(&body)
        {
            continue;
        }
        if let Some(old) = body.membership.parent.take() {
            body.membership.previous_parent = Some(old);
        }
        body.state = records::ItemState::Archived;
        body.archived_at = Some(item.lifecycle_changed_at);
        body.membership.parent = space.and_then(|space| match item.kind {
            ItemKind::Folder => Some(space.pinned.clone()),
            ItemKind::Split { .. } => Some(space.today.clone()),
            _ => None,
        });
        *raw = serde_json::to_vec(&body)?;
    }
    Ok(())
}

fn preflight_batches(records: &Projection) -> Result<(Vec<Vec<Operation>>, BTreeSet<Key>)> {
    prepare_batches(records, &Projection::new(), &BTreeMap::new())
}

fn operation_groups(
    records: &Projection,
    previous: &Projection,
    rebinds: &BTreeMap<Key, String>,
    shared: Option<&BTreeMap<String, ItemBody>>,
) -> Result<impl Iterator<Item = (Option<Key>, Vec<Operation>)> + use<>> {
    let items = items(records)?;
    let mut moving = BTreeSet::new();
    if let Some(shared) = shared {
        for (id, item) in &items {
            if matches!(item.kind, ItemBodyKind::Folder)
                && shared.get(id).is_some_and(|old| old.profile != item.profile)
            {
                moving.insert(id.clone());
            }
        }
    }
    let depth_and_group = |id: &str| {
        let mut depth = 0;
        let mut root = id;
        let mut parent = Some(id);
        let mut seen = BTreeSet::new();
        while let Some(next) = parent.filter(|value| seen.insert(*value)) {
            depth += 1;
            let Some(item) = items.get(next) else {
                break;
            };
            if matches!(item.kind, ItemBodyKind::Split { .. }) || moving.contains(next) {
                root = next;
            }
            parent = item.membership.parent.as_deref();
        }
        (depth, root.to_owned())
    };
    let mut grouped = BTreeMap::<(u8, usize, String), Vec<Operation>>::new();
    for (key, raw) in records {
        let rebind = if key.kind == "last_selected" {
            rebinds.get(&Key::v1("item", &key.id))
        } else {
            rebinds.get(key)
        };
        let group = if let Some(space) = rebind {
            (1, 0, space.clone())
        } else {
            match key.kind.as_str() {
                "profile_name" | "profile_deletion" => (0, 0, key.id.clone()),
                "space" => (1, 0, key.id.clone()),
                "item" | "last_selected" => {
                    let (_, root) = depth_and_group(&key.id);
                    let (depth, _) = depth_and_group(&root);
                    (2, depth, root)
                }
                _ => (3, 0, key.id.clone()),
            }
        };
        grouped.entry(group).or_default().push(Operation {
            key: key.clone(),
            verb: if !previous.contains_key(key)
                && (records::entity(&key.kind) || key.kind == "profile_deletion")
            {
                Verb::Create
            } else {
                Verb::Put
            },
            body: Some(raw.clone()),
        });
    }
    Ok(grouped.into_iter().map(move |((rank, _, root), ops)| {
        let folder = (rank == 2 && moving.contains(&root)).then(|| Key::v1("item", &root));
        (folder, ops)
    }))
}

pub fn creator_preview(
    group: wire::Group,
    local: &Workspace,
    choices: &Choices,
) -> Result<Preview> {
    replica_preview(group, local, choices, &super::merge::State::default(), None)
}

pub(super) fn replica_preview(
    group: wire::Group,
    local: &Workspace,
    choices: &Choices,
    state: &super::merge::State,
    previous_state: Option<&State>,
) -> Result<Preview> {
    review_workspace(group, local, choices, state, previous_state, BTreeSet::new())
}

pub(super) fn review_workspace(
    group: wire::Group, local: &Workspace, choices: &Choices, state: &State,
    previous_state: Option<&State>, saved: BTreeSet<Key>,
) -> Result<Preview> {
    let mut repaired = local.clone();
    repaired.repair_tree();
    preview_state(
        group,
        &repaired,
        state,
        choices,
        None,
        &HeldKeys::default(),
        None,
        previous_state,
        saved,
    )
}

pub(super) fn replica_batches(
    additions: &Projection,
    previous: &Projection,
    rebinds: &BTreeMap<Key, String>,
    shared: Option<&BTreeMap<String, ItemBody>>,
    state: &State,
) -> Result<(Vec<Vec<Operation>>, BTreeSet<Key>)> {
    let mut batches = Vec::new();
    let mut too_large = BTreeSet::new();
    let mut batch = Vec::new();
    let mut size = 0;
    let clock = Clock {
        millis: u64::MAX,
        counter: u32::MAX,
        device: [255; 32],
    };
    let mut item_fields = None;
    for (folder, group) in operation_groups(additions, previous, rebinds, shared)? {
        let mut cost = 0;
        let mut fields = Vec::new();
        for op in publication_operations(group.clone(), previous, clock)? {
            let expanded = records::expand(&op, previous.get(&op.key).map(Vec::as_slice))?;
            if folder.is_some() {
                fields.extend(expanded);
            } else {
                let payload: usize = expanded.iter().map(|field| wire::encode(&field.value()).len() + 256).sum();
                cost += (payload + 5).next_multiple_of(1024) + 1024;
            }
        }
        if folder.is_some() {
            cost = super::replica::initial_folder_size(state, clock, fields, &mut item_fields);
        }
        if cost > super::crypto::item::ITEM_LIMIT {
            if let Some(key) = folder {
                too_large.insert(key);
            } else if let Some(space) = group.iter().find_map(|op| rebinds.get(&op.key)) {
                too_large.insert(Key::v1("space", space));
            } else {
                too_large.extend(group.into_iter().map(|op| op.key));
            }
            continue;
        }
        if !batch.is_empty() && size + cost > super::crypto::item::ITEM_LIMIT {
            batches.push(std::mem::take(&mut batch));
            size = 0;
        }
        size += cost;
        batch.extend(group);
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    Ok((batches, too_large))
}

fn prepare_batches(
    records: &Projection,
    previous: &Projection,
    rebinds: &BTreeMap<Key, String>,
) -> Result<(Vec<Vec<Operation>>, BTreeSet<Key>)> {
    let overhead = wire::encode(
        &Log {
            base: [255; 32],
            dependencies: (0..MAX_MEMBERS)
                .map(|i| Head {
                    dot: Dot {
                        epoch: u64::MAX,
                        device: [i as u8; 32],
                        seq: u64::MAX,
                    },
                    digest: [255; 32],
                })
                .collect(),
            clock: Clock {
                millis: u64::MAX,
                counter: u32::MAX,
                device: [255; 32],
            },
            operations: Vec::new(),
        }
        .value(),
    )
    .len()
        - 1;
    let padding_fits = |size: usize, count: usize| {
        let array_header = match count {
            0..24 => 1,
            24..=255 => 2,
            256..=65_535 => 3,
            _ => 5,
        };
        (overhead + array_header + size + 4).div_ceil(1024) * 1024 <= LOG_LIMIT
    };
    let mut batches = Vec::new();
    let mut oversized = BTreeSet::new();
    let mut batch: Vec<Operation> = Vec::new();
    let mut batch_size = 0;
    let mut count = 0;
    let largest_clock = Clock {
        millis: u64::MAX,
        counter: u32::MAX,
        device: [255; 32],
    };
    for (_, group) in operation_groups(records, previous, rebinds, None)? {
        let mut group_size = 0;
        let mut group_count = 0;
        for op in publication_operations(group.clone(), previous, largest_clock)? {
            for field in records::expand(&op, previous.get(&op.key).map(Vec::as_slice))? {
                group_size += wire::encode(&field.value()).len();
                group_count += 1;
            }
        }
        if !padding_fits(group_size, group_count) {
            if let Some(space) = group.iter().find_map(|op| rebinds.get(&op.key)) {
                oversized.insert(Key::v1("space", space));
                continue;
            }
            oversized.extend(
                group
                    .into_iter()
                    .filter(|op| op.key.kind != "last_selected")
                    .map(|op| op.key),
            );
            continue;
        }
        if !padding_fits(batch_size + group_size, count + group_count) {
            batches.push(std::mem::take(&mut batch));
            batch_size = 0;
            count = 0;
        }
        count += group_count;
        batch.extend(group);
        batch_size += group_size;
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    Ok((batches, oversized))
}

#[test]
fn initial_publication_rejects_duplicate_names_before_rewriting() {
    for (kind, raw) in [
        ("profile_name", r#"{"name":"first","name":"last","user_renamed":false}"#),
        ("ext_item_note", r#"{"list":[{"a":1,"a":2}]}"#),
    ] {
        let op = Operation { key: Key::v1(kind, &"04".repeat(16)), verb: Verb::Put, body: Some(raw.as_bytes().to_vec()) };
        assert!(publication_operations(vec![op], &Projection::new(), Clock::default()).is_err());
    }
}

#[test]
fn initial_order_preserves_both_lists_between_common_rows() {
    fn list(ids: &str, keys: &str) -> Projection {
        ids.chars()
            .zip(keys.chars())
            .map(|(id, order)| {
                (
                    Key::v1("space", &id.to_string()),
                    serde_json::to_vec(&serde_json::json!({"order":order})).unwrap(),
                )
            })
            .collect()
    }
    let original = list("xabyzcw", "ABCDEFG");
    for remote in [list("arbc", "UVWX"), list("ambnc", "12345")] {
        let mut local = original.clone();
        align_orders(&mut local, &remote, &BTreeMap::new()).unwrap();
        for (key, value) in &remote {
            if let Some(raw) = local.get(key) {
                assert_eq!(raw, value);
            }
        }
        let mut merged = remote.clone();
        merged.extend(local);
        let mut rows: Vec<_> = merged
            .iter()
            .map(|(k, v)| {
                (
                    serde_json::from_slice::<Value>(v).unwrap()["order"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                    k.id.as_str(),
                )
            })
            .collect();
        rows.sort();
        for side in [&original, &remote] {
            let ids: Vec<_> = rows
                .iter()
                .filter(|(_, id)| side.contains_key(&Key::v1("space", id)))
                .map(|(_, id)| *id)
                .collect();
            assert_eq!(
                ids.concat(),
                if side == &original {
                    "xabyzcw"
                } else if side.len() == 4 {
                    "arbc"
                } else {
                    "ambnc"
                }
            );
        }
    }
    let tied = list("acefg", "VVVWX");
    let mut local = list("abczeg", "123456");
    align_orders(&mut local, &tied, &BTreeMap::new()).unwrap();
    let order = |id| {
        serde_json::from_slice::<Value>(&local[&Key::v1("space", id)]).unwrap()["order"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(order("b"), "V");
    assert!(order("z").as_str() > "V" && order("z").as_str() < "W");
    for id in ["a", "c", "e", "g"] {
        let k = Key::v1("space", id);
        assert_eq!(local[&k], tied[&k]);
    }
    let mut changed = original.clone();
    align_orders(&mut changed, &list("cba", "UVX"), &BTreeMap::new()).unwrap();
    assert_eq!(changed, original);
}

#[test]
fn macs_that_rejoin_in_turn_keep_the_shared_space_order() {
    type Rows = Vec<(String, String)>;
    fn list(rows: &[(String, String)]) -> Projection {
        rows.iter().map(|(order, id)| {
            (Key::v1("space", id), serde_json::to_vec(&serde_json::json!({"order":order})).unwrap())
        }).collect()
    }
    fn sorted(rows: &Projection) -> Rows {
        let mut rows: Rows = rows.iter().map(|(key, raw)| {
            (serde_json::from_slice::<Value>(raw).unwrap()["order"].as_str().unwrap().to_owned(), key.id.clone())
        }).collect();
        rows.sort();
        rows
    }
    let mut seed = 7u64;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let (mut kept, mut moved) = (0, 0);
    for _ in 0..5_000 {
        let tied = next(2) == 0;
        let orders = |next: &mut dyn FnMut(u64) -> u64, i: usize| {
            if tied { ["F", "V"][next(2) as usize].to_owned() } else { format!("{}V", (b'B' + i as u8) as char) }
        };
        let mut shared = Vec::new();
        for (i, id) in ["b", "d", "m"].iter().enumerate() {
            if next(3) != 0 { shared.push((orders(&mut next, i), (*id).to_owned())); }
        }
        let mut shared = list(&shared);
        if shared.is_empty() { continue; }
        for mac in 0..2 {
            let mut names = BTreeMap::new();
            let mut rows = Vec::new();
            for (i, id) in ["a", "b", "c", "d"].iter().enumerate() {
                let new = if next(2) == 0 { format!("{}{mac}{id}", ["A", "k", "z"][next(3) as usize]) } else { (*id).to_owned() };
                rows.push((orders(&mut next, i), (*id).to_owned()));
                names.insert((*id).to_owned(), new);
            }
            rows.sort();
            let before: Vec<_> = rows.iter().map(|(_, id)| names[id].clone()).collect();
            let renamed: Rows = rows.into_iter().map(|(order, id)| (order, names[&id].clone())).collect();
            let original = names.iter().filter(|(old, new)| old != new).map(|(old, new)| (new.as_str(), old.as_str())).collect();
            let mut local = list(&renamed);
            let mut plain = local.clone();
            align_orders(&mut local, &shared, &original).unwrap();
            align_orders(&mut plain, &shared, &BTreeMap::new()).unwrap();
            if !tied { assert_eq!(local, plain); }
            let anchors: Vec<_> = before.iter().filter(|id| shared.contains_key(&Key::v1("space", id))).collect();
            let common: Vec<_> = sorted(&shared).into_iter().filter(|(_, id)| before.contains(id)).collect();
            let agreed = anchors.iter().map(|id| id.as_str()).eq(common.iter().map(|(_, id)| id.as_str()));
            let room = common.windows(2).all(|pair| pair[0].0 < pair[1].0);
            let mut merged = local.clone();
            merged.extend(shared.clone());
            if agreed {
                kept += 1;
                assert!(shared.iter().all(|(key, raw)| local.get(key).is_none_or(|own| own == raw)));
                let after: Vec<_> = sorted(&merged).into_iter().map(|(_, id)| id).filter(|id| before.contains(id)).collect();
                if room { assert_eq!(after, before); }
            } else {
                moved += 1;
                assert_eq!(local, list(&renamed));
            }
            shared = merged;
        }
    }
    assert!(kept > 500 && moved > 500);
}

#[test]
fn second_approval_places_the_local_space_between_updated_neighbours() {
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    for id in ["a", "x", "b"] {
        local.create_space("w", id, id).unwrap();
    }
    let mut shared = local.clone();
    shared.spaces.remove(1);
    let mut state = LogState::default();
    let mut previous = None;
    for (seq, lo, hi) in [(1, "A", "B"), (2, "X", "Y")] {
        shared.spaces[0].order = lo.into();
        shared.spaces[1].order = hi.into();
        publish_for_preview(&mut state, &shared, seq);
        let p = preview_with_mapping(
            [1; 16],
            &local,
            &state,
            &Choices::default(),
            previous.as_ref(),
            &HeldKeys::default(),
        )
        .unwrap();
        assert!(p.ready(), "{:?}", p.conflicts);
        let spaces: Vec<_> = p.batches.iter().flatten().filter(|op| op.key.kind == "space").collect();
        assert_eq!(spaces.len(), 1);
        assert_eq!(spaces[0].key.id, "x");
        let body: records::SpaceBody = serde_json::from_slice(spaces[0].body.as_ref().unwrap()).unwrap();
        assert!(lo < body.order.as_str() && body.order.as_str() < hi);
        previous = Some(p);
    }
}

#[cfg(test)]
fn publish_for_preview(state: &mut LogState, shared: &Workspace, seq: u64) {
    use crate::sync::merge::Batch;
    let device = [1; 32];
    let clock = Clock {
        millis: seq,
        counter: 0,
        device,
    };
    let current = remote_records(state);
    let ops = records::project(shared)
        .unwrap()
        .into_iter()
        .filter(|(key, _)| matches!(key.kind.as_str(), "space" | "profile_name" | "profile_deletion" | "item" | "routing_rule"))
        .map(|(key, raw)| Operation {
            key,
            verb: if seq == 1 { Verb::Create } else { Verb::Put },
            body: Some(raw),
        })
        .collect();
    state.load_batch(Batch {
        head: Head {
            dot: Dot { epoch: 1, device, seq },
            digest: [seq as u8; 32],
        },
        log: Log {
            base: [0; 32],
            dependencies: state.heads(),
            clock,
            operations: publication_operations(ops, &current, clock)
                .unwrap()
                .iter()
                .flat_map(|op| records::expand(op, current.get(&op.key).map(Vec::as_slice)).unwrap())
                .collect(),
        },
    });
}

#[test]
fn joining_with_a_shared_rule_of_another_owner_profile_accepts_either_choice() {
    use crate::model::{Op, Profile, ProfileName};
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    let make = |default: [u8; 16], named: [u8; 16], owner: Profile, destination: Destination| {
        let mut workspace = Workspace::default();
        for (directory, id) in [("Default", default), ("Profile 1", named)] {
            workspace.profile_names.insert(directory.into(), ProfileName {
                name: directory.into(),
                user_renamed: false,
            });
            workspace.profile_bindings.insert(directory.into(), ProfileId(id));
        }
        for op in workspace.create_space_in_profile_ops("Space", "named", "Default").unwrap() {
            workspace.apply(&op);
        }
        workspace.apply(&Op::Put(Record::RoutingRule {
            order: crate::order::key_between(None, None),
            rule: Rule {
                id: "probe".into(),
                conditions: vec![UrlCondition { style: MatchStyle::Contains, text: "probe.test".into() }],
                destination,
                profile: owner,
            },
        }));
        workspace
    };
    for little in [false, true] {
        let destination = if little {
            Destination::LittleWindow(Profile::Default)
        } else {
            Destination::Space(SpaceTarget::Space("named".into()))
        };
        for choice in [Choice::Local, Choice::Remote] {
            let local = make([1; 16], [2; 16], Profile::Named("Profile 1".into()), destination.clone());
            let shared = make([3; 16], [4; 16], Profile::Default, destination.clone());
            let mut state = LogState::default();
            publish_for_preview(&mut state, &shared, 1);
            let mut choices = Choices {
                profiles: BTreeMap::from([
                    (wire::hex(&[1; 16]), wire::hex(&[3; 16])),
                    (wire::hex(&[2; 16]), wire::hex(&[4; 16])),
                ]),
                ..Default::default()
            };
            let preview = replica_preview([1; 16], &local, &choices, &state, None).unwrap();
            for conflict in &preview.conflicts {
                choices.values.push(Resolution {
                    key: conflict.key.clone(),
                    field: conflict.field.clone(),
                    choice: choice.clone(),
                });
            }
            let result = replica_preview([1; 16], &local, &choices, &state, None)
                .unwrap_or_else(|error| panic!("{little} {choice:?}: {error:?}"));
            assert!(result.ready(), "{little} {choice:?}: {:?}", result.conflicts);
            let mut merged = remote_records(&state);
            for op in result.batches.iter().flatten() {
                merged.insert(op.key.clone(), op.body.clone().unwrap());
            }
            let key = Key::v1("routing_rule", "probe");
            let Some(Body::RoutingRule(rule)) = records::parse(&key, &merged[&key]).unwrap() else {
                panic!("missing rule");
            };
            assert_eq!(rule.profile, if choice == Choice::Local { wire::hex(&[4; 16]) } else { wire::hex(&[3; 16]) }, "{little} {choice:?}");
            let expected = match (little, &choice) {
                (true, _) => Target::LittleWindow { profile: wire::hex(&[3; 16]) },
                (false, Choice::Remote) => Target::Space { id: "named".into() },
                (false, Choice::Local) => Target::MostRecent,
                (false, Choice::KeepBoth) => unreachable!(),
            };
            assert_eq!(rule.destination, expected, "{little} {choice:?}");
        }
    }
}

#[test]
fn first_sync_keeps_the_chosen_position_after_moving_to_another_list() {
    use crate::model::SplitSide;
    for case in ["tab", "folder", "pane", "local folder", "group folder"] {
        let mut local = Workspace::default();
        local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
        local.create_space("w", "Home", "home").unwrap();
        let [left, right, child] = ["left", "right", "child"].map(|name| {
            local.create_tab("w", &format!("https://{name}.test")).unwrap();
            let id = local.selected("w").unwrap().to_owned();
            local.move_item(&id, "home:pinned", 0, false).unwrap();
            id
        });
        let row = if case == "folder" {
            local.create_folder("row", "Row", "home:pinned", 0, &[child.clone()]).unwrap();
            "row"
        } else {
            &child
        };
        let target = if case == "pane" {
            local.make_split(&right, &left, SplitSide::Right).unwrap().1.split
        } else {
            local.create_folder("target", "Target", "home:pinned", 0, &[left.clone(), right.clone()]).unwrap();
            "target".to_owned()
        };
        let mut shared = local.clone();
        if case == "local folder" {
            local.create_folder("only", "Only here", "home:pinned", 0, &[]).unwrap();
            local.move_item(row, "only", 0, false).unwrap();
        } else {
            for (id, a, b) in [(&left, "A", "X"), (&right, "B", "Y")] {
                local.items.get_mut(id).unwrap().membership.order = a.into();
                shared.items.get_mut(id).unwrap().membership.order = b.into();
            }
            if case == "pane" {
                local.make_split(row, &left, SplitSide::Right).unwrap();
            } else {
                local.move_item(row, &target, 1, false).unwrap();
            }
        }
        if case == "group folder" {
            shared.create_folder("other", "Other", "home:pinned", 0, &[]).unwrap();
            shared.move_item(row, "other", 0, false).unwrap();
        } else if case != "folder" {
            shared.move_item(row, "home:today", 0, false).unwrap();
        }
        let mut state = LogState::default();
        publish_for_preview(&mut state, &shared, 1);
        let question = preview([1; 16], &local, &state, &Choices::default()).unwrap();
        assert!(question.conflicts.iter().any(|c| c.key.id == row && c.field == "membership"), "{case}: {:?}", question.conflicts);
        for (choice, expected) in [(Choice::Remote, &shared), (Choice::Local, &local)] {
            let mut choices = question.choices.clone();
            choices.values.extend(question.conflicts.iter().map(|c| Resolution {
                key: c.key.clone(), field: c.field.clone(), choice: choice.clone(),
            }));
            let result = preview([1; 16], &local, &state, &choices).unwrap();
            assert!(result.ready(), "{case}: {:?}", result.conflicts);
            let mut merged = remote_records(&state);
            for op in result.batches.iter().flatten() {
                merged.insert(op.key.clone(), op.body.clone().unwrap());
            }
            let after = items(&merged).unwrap();
            let parent = expected.items[row].membership.parent.as_deref().unwrap();
            assert_eq!(after[row].membership.parent.as_deref(), Some(parent));
            if case == "folder" {
                assert_eq!(after[&child].membership.parent.as_deref(), Some(row));
            }
            let mut rows: Vec<_> = after.iter().filter(|(_, item)| item.membership.parent.as_deref() == Some(parent))
                .map(|(id, item)| (&item.membership.order, id)).collect();
            rows.sort();
            let actual: Vec<_> = rows.iter().map(|(_, id)| id.as_str()).collect();
            let wanted: Vec<_> = expected.children(parent).iter().map(|item| item.id.as_str()).collect();
            assert_eq!(actual, wanted, "{case} {choice:?}");
        }
    }
}

#[cfg(test)]
pub(super) fn retired_tab() -> (LogState, Workspace, String) {
    let profile = ProfileId([4; 16]);
    let mut shared = Workspace::default();
    shared.profile_bindings.insert("Default".into(), profile);
    shared.create_space("w", "Extra", "extra").unwrap();
    shared.create_tab("w", "https://example.test/").unwrap();
    let id = shared.selected("w").unwrap().to_owned();
    shared.retired_profiles.insert(profile);
    let mut state = LogState::default();
    publish_for_preview(&mut state, &shared, 1);
    let local = state.workspace(&Workspace::default()).unwrap();
    assert!(local.is_archived(&id));
    (state, local, id)
}

#[test]
fn rejoining_preserves_tabs_archived_by_profile_deletion() {
    let (state, mut local, id) = retired_tab();
    for _ in 0..3 {
        let review = replica_preview([1; 16], &local, &Choices::default(), &state, Some(&state)).unwrap();
        assert!(review.ready(), "{:?}", review.conflicts);
        assert_eq!(review.mapping.id(&id), id);
        assert!(!review.batches.iter().flatten().any(|op| op.key.kind == "item"));
        local = state.workspace(&local).unwrap();
        assert!(local.is_archived(&id));
        assert_eq!(local.items.values().filter(|i| matches!(i.kind, ItemKind::Tab { .. })).count(), 1);
    }
}

#[test]
fn matching_url_and_id_without_a_shared_record_preserves_both_tabs() {
    let (state, mut local, id) = retired_tab();
    local.items.get_mut(&id).unwrap().title = Some("Only here".into());
    let (other, _, _) = retired_tab();
    let review = replica_preview([1; 16], &local, &Choices::default(), &state, Some(&other)).unwrap();
    assert!(review.ready());
    let copy = review.mapping.id(&id);
    assert_ne!(copy, id);
    let op = review.batches.iter().flatten().find(|op| op.key == Key::v1("item", &copy)).unwrap();
    let tab: ItemBody = serde_json::from_slice(op.body.as_ref().unwrap()).unwrap();
    assert_eq!(tab.title.as_deref(), Some("Only here"));
    assert_eq!(tab.state, records::ItemState::Archived);
}

#[test]
fn rejoining_a_retired_profile_honors_the_url_choice() {
    let (state, mut local, id) = retired_tab();
    let ItemKind::Tab { url, .. } = &mut local.items.get_mut(&id).unwrap().kind else { unreachable!() };
    *url = "https://edited.test/".into();
    let preview = |choices: &Choices| replica_preview([1; 16], &local, choices, &state, Some(&state)).unwrap();
    let question = preview(&Choices::default());
    assert_eq!(question.conflicts.len(), 1);
    assert!(question.conflicts[0].keep_both);
    for choice in [Choice::Local, Choice::Remote, Choice::KeepBoth] {
        let mut choices = question.choices.clone();
        choices.values.push(Resolution { key: Key::v1("item", &id), field: "kind.url".into(), choice });
        let review = preview(&choices);
        assert!(review.ready(), "{:?}", review.conflicts);
        let mut merged = remote_records(&state);
        for op in review.batches.iter().flatten() {
            merged.insert(op.key.clone(), op.body.clone().unwrap());
        }
        let mut urls: Vec<_> = items(&merged).unwrap().into_values().map(|item| {
            let ItemBodyKind::Tab { url, .. } = item.kind else { unreachable!() };
            url
        }).collect();
        urls.sort();
        match choice {
            Choice::Local => assert_eq!(urls, ["https://edited.test/"]),
            Choice::Remote => assert_eq!(urls, ["https://example.test/"]),
            Choice::KeepBoth => assert_eq!(urls, ["https://edited.test/", "https://example.test/"]),
        }
    }
}

#[test]
fn rejoining_respects_a_remote_deletion_unless_the_archived_tab_was_edited() {
    let (state, previous, id) = retired_tab();
    let mut remote = (*state).clone();
    let key = Key::v1("item", &id);
    let delete = Operation { key: key.clone(), verb: Verb::Delete, body: None };
    let device = [2; 32];
    remote.merge_verified(
        Dot { epoch: 1, device, seq: 1 }.into(), &[],
        Clock { millis: 2, counter: 0, device },
        records::expand(&delete, Some(&remote_records(&state)[&key])).unwrap(),
    ).unwrap();
    let preview = |local| replica_preview([1; 16], local, &Choices::default(), &remote, Some(&state)).unwrap();
    let review = preview(&previous);
    assert!(review.ready());
    assert!(!review.batches.iter().flatten().any(|op| op.key.kind == "item"));
    assert!(!remote.workspace(&previous).unwrap().items.contains_key(&id));
    let mut edited = previous.clone();
    edited.items.get_mut(&id).unwrap().title = Some("Local edit".into());
    assert!(preview(&edited).added.iter().any(|key| key.kind == "item" && key.id != id));
}

#[test]
fn rejoining_keeps_a_live_tab_of_another_profile_separate() {
    let (previous, local, id) = retired_tab();
    let mut shared = local.clone();
    shared.profile_bindings.insert("Default".into(), ProfileId([5; 16]));
    shared.create_space("w", "New", "new").unwrap();
    let tab = shared.items.get_mut(&id).unwrap();
    tab.profile_id = Some(ProfileId([5; 16]));
    tab.lifecycle = crate::model::Lifecycle::Open;
    tab.membership.parent = Some("new:today".into());
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &shared, 1);
    let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
    assert!(review.added.contains(&Key::v1("item", &review.mapping.id(&id))));
    assert_ne!(review.mapping.id(&id), id);
}

#[test]
fn rejoining_keeps_the_shared_placement_of_an_already_archived_tab() {
    let (previous, mut local, id) = retired_tab();
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &local, 1);
    local.items.get_mut(&id).unwrap().membership.previous_parent = Some("other:pinned".into());
    let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
    assert!(review.ready(), "{:?}", review.conflicts);
    assert!(!review.batches.iter().flatten().any(|op| op.key.kind == "item"));
}

#[test]
fn rejoining_preserves_archived_folders_splits_and_their_ordered_tabs() {
    for split in [false, true] {
        let profile = ProfileId([4; 16]);
        let mut shared = Workspace::default();
        shared.profile_bindings.insert("Default".into(), profile);
        shared.create_space("w", "Extra", "extra").unwrap();
        let tabs = ["one", "two"].map(|name| {
            shared.create_tab("w", &format!("https://{name}.test/")).unwrap();
            let id = shared.selected("w").unwrap().to_owned();
            shared.move_item(&id, "extra:pinned", 0, false).unwrap();
            id
        });
        let parent = if split {
            shared.make_split(&tabs[1], &tabs[0], crate::model::SplitSide::Right).unwrap().1.split
        } else {
            shared.create_folder("folder", "Folder", "extra:pinned", 0, &tabs).unwrap();
            "folder".into()
        };
        let children = |ws: &Workspace| ws.children(&parent).iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        let order = children(&shared);
        assert_eq!(order.len(), 2);
        shared.retired_profiles.insert(profile);
        let mut previous = LogState::default();
        publish_for_preview(&mut previous, &shared, 1);
        let mut local = previous.workspace(&Workspace::default()).unwrap();
        for _ in 0..3 {
            let review = replica_preview([1; 16], &local, &Choices::default(), &previous, Some(&previous)).unwrap();
            assert!(review.ready(), "{:?}", review.conflicts);
            assert!(!review.batches.iter().flatten().any(|op| op.key.kind == "item"), "split={split}");
            local = previous.workspace(&local).unwrap();
            assert!(local.is_archived(&parent));
            assert_eq!(children(&local), order);
            assert_eq!(local.items.values().filter(|i| matches!(i.kind, ItemKind::Tab { .. })).count(), 2);
        }
        local.items.get_mut(&tabs[0]).unwrap().title = Some("Local".into());
        shared.items.get_mut(&tabs[1]).unwrap().title = Some("Shared".into());
        let mut remote = LogState::default();
        publish_for_preview(&mut remote, &shared, 1);
        let merged_items = |review: &Preview| {
            assert!(review.ready(), "{:?}", review.conflicts);
            let mut merged = remote_records(&remote);
            for op in review.batches.iter().flatten() {
                merged.insert(op.key.clone(), op.body.clone().unwrap());
            }
            items(&merged).unwrap()
        };
        let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
        let rows = merged_items(&review);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[&tabs[0]].title.as_deref(), Some("Local"));
        assert_eq!(rows[&tabs[1]].title.as_deref(), Some("Shared"));
        for id in &tabs {
            assert_eq!(rows[id].membership.parent.as_ref(), Some(&parent));
        }

        let ItemKind::Tab { url, .. } = &mut local.items.get_mut(&tabs[0]).unwrap().kind else { unreachable!() };
        *url = "https://edited.test/".into();
        let preview = |choices: &Choices| replica_preview([1; 16], &local, choices, &remote, Some(&previous)).unwrap();
        let question = preview(&Choices::default());
        assert_eq!(question.conflicts.len(), 1);
        assert!(question.conflicts[0].keep_both);
        let mut choices = question.choices;
        choices.values.push(Resolution { key: Key::v1("item", &tabs[0]), field: "kind.url".into(), choice: Choice::KeepBoth });
        let keep = preview(&choices);
        let rows = merged_items(&keep);
        let original = items(&remote_records(&remote)).unwrap();
        assert_eq!(rows.len(), original.len() + 1);
        let copy = &rows[&keep.mapping.id(&tabs[0])];
        assert_eq!(copy.state, records::ItemState::Archived);
        assert!(matches!(&copy.kind, ItemBodyKind::Tab { url, .. } if url == "https://edited.test/"));
        for id in tabs {
            assert_eq!(rows[&id], original[&id]);
        }
    }
}

#[cfg(test)]
fn deleted_item_remote(state: &State, key: &Key) -> State {
    let mut remote = state.clone();
    let delete = Operation { key: key.clone(), verb: Verb::Delete, body: None };
    let device = [2; 32];
    remote
        .merge_verified(
            Dot { epoch: 1, device, seq: 1 }.into(),
            &[],
            Clock { millis: 2, counter: 0, device },
            records::expand(&delete, Some(&remote_records(state)[key])).unwrap(),
        )
        .unwrap();
    remote
}

#[test]
fn rejoining_keeps_only_an_edited_tab_that_inherits_archive_after_a_remote_deletion() {
    let profile = ProfileId([4; 16]);
    let mut shared = Workspace::default();
    shared.profile_bindings.insert("Default".into(), profile);
    shared.create_space("w", "Extra", "extra").unwrap();
    shared.create_tab("w", "https://example.test/").unwrap();
    let tab = shared.selected("w").unwrap().to_owned();
    shared.move_item(&tab, "extra:pinned", 0, false).unwrap();
    shared.create_folder("folder", "Folder", "extra:pinned", 0, &[tab.clone()]).unwrap();
    shared.retired_profiles.insert(profile);
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &shared, 1);
    let mut local = previous.workspace(&Workspace::default()).unwrap();
    let before = items(&records::project(&local).unwrap()).unwrap();
    assert_eq!(before[&tab].state, records::ItemState::Live);
    assert_eq!(before["folder"].state, records::ItemState::Archived);
    let key = Key::v1("item", &tab);
    let remote = deleted_item_remote(&previous, &key);
    for edited in [false, true] {
        if edited { local.rename_tab(&tab, "Edited").unwrap(); }
        let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
        let mapped = review.mapping.id(&tab);
        assert_eq!(review.added.contains(&Key::v1("item", &mapped)), edited);
        if edited { assert_ne!(mapped, tab); }
    }
}

#[test]
fn rejoining_keeps_only_edited_archived_folders_and_splits_after_a_remote_deletion() {
    for split in [false, true] {
        let (_, base_local, id) = retired_tab();
        let mut local = base_local;
        local.items.get_mut(&id).unwrap().kind = if split {
            ItemKind::Split { orientation: crate::model::Orientation::Horizontal, width_factors: vec![] }
        } else {
            ItemKind::Folder
        };
        let mut previous = LogState::default();
        publish_for_preview(&mut previous, &local, 1);
        let key = Key::v1("item", &id);
        let remote = deleted_item_remote(&previous, &key);
        for edited in [false, true] {
            if edited { local.items.get_mut(&id).unwrap().title = Some("Edited".into()); }
            let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
            let mapped = review.mapping.id(&id);
            assert_eq!(review.added.contains(&Key::v1("item", &mapped)), edited, "split={split}");
            if edited { assert_ne!(mapped, id, "split={split}"); }
        }
    }
}

#[test]
fn rejoining_restores_the_split_and_both_panes_in_place() {
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.create_space("w", "Extra", "extra").unwrap();
    local.create_tab("w", "https://one.test/").unwrap();
    let first = local.selected("w").unwrap().to_owned();
    let (_, split) = local.add_split_pane(&first, crate::model::SplitSide::Right).unwrap();
    local.archive_item(&split.split).unwrap();
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &local, 1);
    local.restore_item("w", &split.split).unwrap();
    let review = replica_preview([1; 16], &local, &Choices::default(), &previous, Some(&previous)).unwrap();
    assert!(review.ready(), "{:?}", review.conflicts);
    for id in [split.split, first, split.pane] {
        assert_eq!(review.mapping.id(&id), id);
    }
}

#[test]
fn rejoining_does_not_match_an_archived_tab_from_a_previous_profile() {
    let (_, base_local, id) = retired_tab();
    let new_profile = ProfileId([5; 16]);
    let mut previous_local = base_local.clone();
    previous_local.retired_profiles.insert(new_profile);
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &previous_local, 1);
    let mut local = base_local;
    local.retired_profiles.insert(new_profile);
    local.items.get_mut(&id).unwrap().profile_id = Some(new_profile);
    let key = Key::v1("item", &id);
    let remote = deleted_item_remote(&previous, &key);
    let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
    let mapped = review.mapping.id(&id);
    assert_ne!(mapped, id);
    assert!(review.added.contains(&Key::v1("item", &mapped)));
}

#[test]
fn rejoining_does_not_match_an_archived_tab_from_a_previous_record_of_another_kind() {
    let (_, local, id) = retired_tab();
    let mut previous_workspace = local.clone();
    previous_workspace.items.get_mut(&id).unwrap().kind = ItemKind::Folder;
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &previous_workspace, 1);
    let mut remote_workspace = local.clone();
    let tab = remote_workspace.items.get_mut(&id).unwrap();
    tab.lifecycle = crate::model::Lifecycle::Open;
    tab.archive = None;
    tab.membership.parent = Some("extra:today".into());
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &remote_workspace, 1);
    let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
    let mapped = review.mapping.id(&id);
    assert_ne!(mapped, id);
    assert!(review.added.contains(&Key::v1("item", &mapped)));
}

#[test]
fn rejoining_does_not_match_an_archived_tab_with_a_live_shared_record_of_another_kind() {
    let (previous, local, id) = retired_tab();
    let mut remote_workspace = local.clone();
    let peer = remote_workspace.items.get_mut(&id).unwrap();
    peer.kind = ItemKind::Folder;
    peer.lifecycle = crate::model::Lifecycle::Open;
    peer.archive = None;
    peer.membership.parent = Some("extra:today".into());
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &remote_workspace, 1);
    let review = replica_preview([1; 16], &local, &Choices::default(), &remote, Some(&previous)).unwrap();
    let mapped = review.mapping.id(&id);
    assert_ne!(mapped, id);
    assert!(review.added.contains(&Key::v1("item", &mapped)));
}

#[test]
fn rejoining_a_restored_tab_reviews_concurrent_edits_and_survives_permanent_deletion() {
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.create_space("w", "Extra", "extra").unwrap();
    local.create_tab("w", "https://one.test/").unwrap();
    let id = local.selected("w").unwrap().to_owned();
    local.rename_tab(&id, "One").unwrap();
    local.archive_item(&id).unwrap();
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &local, 1);
    let mut shared = local.clone();
    local.restore_item("w", &id).unwrap();
    let tab = shared.items.get_mut(&id).unwrap();
    tab.title = Some("Two".into());
    tab.kind = ItemKind::Tab { url: "https://two.test/".into(), saved_title: None };
    tab.membership.parent = Some("extra:pinned".into());
    let mut remote = LogState::default();
    publish_for_preview(&mut remote, &shared, 1);
    let preview = |state: &State, prior| replica_preview([1; 16], &local, &Choices::default(), state, prior).unwrap();
    let review = preview(&remote, Some(&previous));
    assert_eq!(review.mapping.id(&id), id);
    for field in ["title", "kind.url", "membership"] {
        assert!(review.conflicts.iter().any(|c| c.field == field), "{:?}", review.conflicts);
    }
    assert_ne!(preview(&remote, None).mapping.id(&id), id);
    let mut deleted = (*previous).clone();
    let key = Key::v1("item", &id);
    let op = Operation { key: key.clone(), verb: Verb::Delete, body: None };
    let device = [2; 32];
    deleted.merge_verified(
        Dot { epoch: 1, device, seq: 1 }.into(), &[],
        Clock { millis: 2, counter: 0, device },
        records::expand(&op, Some(&remote_records(&previous)[&key])).unwrap(),
    ).unwrap();
    let review = preview(&deleted, Some(&previous));
    assert!(review.ready());
    let new_id = review.mapping.id(&id);
    assert_ne!(new_id, id);
    assert!(review.added.contains(&Key::v1("item", &new_id)));
    let collected = preview(&State::default(), Some(&previous));
    assert_eq!(collected.mapping.id(&id), new_id);
    assert!(collected.added.contains(&Key::v1("item", &new_id)));
}

#[test]
fn deleted_rule_summary() {
    use crate::model::{Profile, ProfileId};
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.profile_names.insert(
        "Default".into(),
        crate::model::ProfileName { name: "Home".into(), user_renamed: true },
    );
    local.create_space("w", "Home", "home").unwrap();
    let ops = local
        .add_rule(Rule {
            id: crate::storage::INITIAL_MEET_RULE_ID.into(),
            conditions: vec![UrlCondition {
                style: MatchStyle::Contains,
                text: "meet.google.com".into(),
            }],
            destination: Destination::Space(SpaceTarget::MostRecent),
            profile: Profile::Default,
        })
        .unwrap();
    for op in &ops {
        local.apply(op);
    }
    let mut state = LogState::default();
    publish_for_preview(&mut state, &local, 1);
    let key = Key::v1("routing_rule", crate::storage::INITIAL_MEET_RULE_ID);
    let remote = deleted_item_remote(&state, &key);
    let preview = replica_preview([1; 16], &local, &Choices::default(), &remote, None).unwrap();
    assert!(preview.ready(), "{:?}", preview.conflicts);
    let summary = preview.review().unwrap()["summary"].to_string();
    assert!(summary.contains("removed from this Mac"), "{summary}");
    assert!(!preview.added.contains(&key));
    assert!(!preview.batches.iter().flatten().any(|op| op.key == key));
}

#[test]
fn saved_answers_follow_only_unchanged_questions() {
    use crate::model::{ItemKind, ProfileId, ProfileName};
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://local.test/").unwrap();
    let tab = local.selected("w").unwrap().to_owned();
    local.rename_tab(&tab, "Local").unwrap();
    let mut shared = local.clone();
    shared.items.get_mut(&tab).unwrap().title = Some("Shared".into());
    if let ItemKind::Tab { url, .. } = &mut shared.items.get_mut(&tab).unwrap().kind {
        *url = "https://shared.test/".into();
    }
    let mut state = LogState::default();
    publish_for_preview(&mut state, &shared, 1);
    let first = replica_preview([1; 16], &local, &Choices::default(), &state, None).unwrap();
    let fields: BTreeSet<_> = first.conflicts.iter().map(|c| c.field.clone()).collect();
    assert!(
        fields.contains("title") && fields.contains("kind.url"),
        "{:?}",
        first.conflicts
    );
    let mut choices = first.choices.clone();
    for conflict in &first.conflicts {
        choices.values.push(Resolution {
            key: conflict.key.clone(),
            field: conflict.field.clone(),
            choice: Choice::Remote,
        });
    }
    let accepted = replica_preview([1; 16], &local, &choices, &state, None).unwrap();
    assert!(accepted.ready(), "{:?}", accepted.conflicts);
    let saved = accepted.choices.clone();
    let mut changed = shared.clone();
    changed.items.get_mut(&tab).unwrap().title = Some("Changed".into());
    let mut state2 = LogState::default();
    publish_for_preview(&mut state2, &changed, 1);
    let review = replica_preview([1; 16], &local, &saved, &state2, None).unwrap();
    assert_eq!(review.conflicts.len(), 1);
    assert_eq!(review.conflicts[0].field, "title");
    let kept = &review.review().unwrap()["choices"]["values"];
    assert_eq!(kept.as_array().unwrap().len(), 1);
    assert_eq!(kept[0]["field"], "kind.url");
    if let ItemKind::Tab { url, .. } = &mut changed.items.get_mut(&tab).unwrap().kind {
        *url = "https://changed.test/".into();
    }
    let mut state3 = LogState::default();
    publish_for_preview(&mut state3, &changed, 1);
    let review = replica_preview([1; 16], &local, &saved, &state3, None).unwrap();
    let fields: BTreeSet<_> = review.conflicts.iter().map(|c| c.field.clone()).collect();
    assert_eq!(
        fields,
        BTreeSet::from(["title".to_string(), "kind.url".to_string()])
    );
}

#[test]
fn oversized_profile_change_can_be_replaced_before_approval() {
    use crate::model::{Op, ProfileId, ProfileName, Record};
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([2; 16]));
    local.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    local.create_space("w", "Home", "home").unwrap();
    let mut remote = Workspace::default();
    remote.profile_bindings.insert("Default".into(), ProfileId([1; 16]));
    remote.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    remote.create_space("w", "Home", "home").unwrap();
    remote
        .create_tab("w", "https://example.test/ordinary-address-for-a-page-in-the-workspace")
        .unwrap();
    let mut item = remote.items[remote.selected("w").unwrap()].clone();
    let mut ops = Vec::new();
    for i in 1..3000 {
        item.id = format!("{i:032x}");
        item.membership.order = format!("V{i:08}z");
        ops.push(Op::Put(Record::Item(item.clone())));
    }
    for op in &ops {
        remote.apply(op);
    }
    let mut state = LogState::default();
    publish_for_preview(&mut state, &remote, 1);
    let remote_profile = wire::hex(&[1u8; 16]);
    let mut choices = Choices {
        directories: BTreeMap::from([(remote_profile.clone(), "Recovered Profile".into())]),
        ..Default::default()
    };
    let preview = |choices: &Choices| {
        replica_preview([1; 16], &local, choices, &state, None).unwrap()
    };
    let p = preview(&choices);
    let question = p
        .conflicts
        .iter()
        .find(|conflict| conflict.field == "profile")
        .map(|conflict| (conflict.key.clone(), conflict.field.clone()))
        .unwrap();
    choices.values.push(Resolution {
        key: question.0,
        field: question.1,
        choice: Choice::Local,
    });
    let blocked = preview(&choices);
    assert!(!blocked.ready());
    assert!(blocked.too_large.contains(&Key::v1("space", "home")));
    let review = blocked.review().unwrap();
    let oversized = review["oversized"].as_array().unwrap();
    assert_eq!(oversized.len(), 1);
    assert_eq!(oversized[0]["advice"], "This profile change is too large to send. Choose the shared profile to continue.");
    choices.values[0].choice = Choice::Remote;
    let shared = preview(&choices);
    assert!(shared.too_large.is_empty(), "{:?}", shared.too_large);
    let remaining: Vec<_> = shared
        .conflicts
        .iter()
        .map(|conflict| (conflict.key.clone(), conflict.field.clone()))
        .collect();
    for (key, field) in remaining {
        assert_ne!(key.kind, "space");
        choices.values.push(Resolution {
            key,
            field,
            choice: Choice::Remote,
        });
    }
    let ready = preview(&choices);
    assert!(ready.ready(), "{:?}", ready.conflicts);
    assert_eq!(ready.mapping.id("home"), "home");
    assert_eq!(
        ready.mapping.record_profiles.get(&Key::v1("space", "home")),
        Some(&remote_profile)
    );
    assert_eq!(
        ready.choices.directories.get(&remote_profile).map(String::as_str),
        Some("Recovered Profile")
    );
}

#[test]
fn fresh_imports_review_archive_edits_after_deleting_work() {
    use crate::model::{ProfileId, ProfileName};
    let mut remote = Workspace::default();
    remote.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    remote.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    remote.create_space("w", "Work", "work").unwrap();
    remote.create_space("w", "Other", "other").unwrap();
    remote
        .create_folder("folder-docs", "Docs", "work:pinned", 0, &[])
        .unwrap();
    remote
        .create_tab("w", "https://docs.example.com/spec")
        .unwrap();
    let tab = remote.selected("w").unwrap().to_owned();
    remote.move_item(&tab, "folder-docs", 0, false).unwrap();
    let mut local = remote.clone();
    local.rename_folder("folder-docs", "Local").unwrap();
    local.set_tab_url(&tab, "https://local.test/").unwrap();
    remote.delete_space("work").unwrap();
    local.delete_space("work").unwrap();
    let mut state = LogState::default();
    publish_for_preview(&mut state, &remote, 1);
    let preview = replica_preview([1; 16], &local, &Choices::default(), &state, None).unwrap();
    assert_eq!(preview.conflicts.len(), 2, "{:?}", preview.conflicts);
    assert!(preview.conflicts.iter().any(|conflict| {
        conflict.key.id == "folder-docs" && conflict.field == "title"
    }));
    assert!(preview.conflicts.iter().any(|conflict| {
        conflict.key == Key::v1("item", &tab) && conflict.field == "kind.url"
    }));
}

#[test]
fn archived_tab_in_an_existing_space_still_asks_about_a_move() {
    use crate::model::{ProfileId, ProfileName};
    let mut base = Workspace::default();
    base.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    base.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    base.create_space("w", "Home", "home").unwrap();
    base.create_tab("w", "https://example.test/spec").unwrap();
    let tab = base.selected("w").unwrap().to_owned();
    let mut remote = base.clone();
    remote.archive_item(&tab).unwrap();
    let mut local = base;
    local
        .create_folder("pin-work", "Pinned", "home:pinned", 0, &[])
        .unwrap();
    local.move_item(&tab, "pin-work", 0, false).unwrap();
    local.archive_item(&tab).unwrap();
    let mut state = LogState::default();
    publish_for_preview(&mut state, &remote, 1);
    let preview = replica_preview([1; 16], &local, &Choices::default(), &state, None).unwrap();
    assert_eq!(preview.conflicts.len(), 1);
    assert_eq!(preview.conflicts[0].key, Key::v1("item", &tab));
    assert_eq!(preview.conflicts[0].field, "membership");
}

#[test]
fn joining_windows_and_routes_follow_the_shared_space_on_three_macs() {
    use crate::model::{Profile, ProfileId, ProfileName};
    use crate::routing::{Destination, MatchStyle, Rule, SpaceTarget, UrlCondition};
    let mut remote = Workspace::default();
    remote.profile_bindings.insert("Default".into(), ProfileId([1; 16]));
    remote.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    remote.create_space("owner", "Space", "shared").unwrap();
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([2; 16]));
    local.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    local.create_space("owner", "Space", "third").unwrap();
    local
        .add_rule(Rule {
            id: "local-rule".into(),
            conditions: vec![UrlCondition {
                style: MatchStyle::Contains,
                text: "probe.test".into(),
            }],
            destination: Destination::Space(SpaceTarget::Space("third".into())),
            profile: Profile::Default,
        })
        .unwrap();
    local
        .set_default_destination(Destination::Space(SpaceTarget::Space("third".into())))
        .unwrap();
    local.windows.get_mut("owner").unwrap().shown_space = Some("third".into());
    let mut state = LogState::default();
    publish_for_preview(&mut state, &remote, 1);
    let choices = Choices {
        profiles: BTreeMap::from([(wire::hex(&[2u8; 16]), wire::hex(&[1u8; 16]))]),
        ..Default::default()
    };
    let preview = replica_preview([1; 16], &local, &choices, &state, None).unwrap();
    assert!(preview.ready(), "{:?}", preview.conflicts);
    assert_eq!(preview.mapping.id("third"), "shared");
    let window = match preview
        .mapping
        .local_record(Record::Window(local.windows["owner"].clone()))
    {
        Record::Window(window) => window,
        _ => unreachable!(),
    };
    assert_eq!(window.shown_space.as_deref(), Some("shared"));
    assert_eq!(
        preview.mapping.target(Target::Space { id: "third".into() }),
        Target::Space { id: "shared".into() }
    );
}

#[test]
fn initial_join_preserves_a_later_field() {
    use crate::model::{ProfileId, ProfileName};
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.profile_names.insert(
        "Default".into(),
        ProfileName { name: "Home".into(), user_renamed: true },
    );
    local.create_space("w", "Home", "home").unwrap();
    local.create_tab("w", "https://later.test/").unwrap();
    let tab = local.selected("w").unwrap().to_owned();
    let mut state = LogState::default();
    publish_for_preview(&mut state, &local, 1);
    let key = Key::v1("ext_item_note", &tab);
    let note = Operation {
        key: key.clone(),
        verb: Verb::Put,
        body: Some(br#"{"note":"later"}"#.to_vec()),
    };
    let device = [1; 32];
    let mut remote = (*state).clone();
    remote
        .merge_verified(
            Dot { epoch: 1, device, seq: 1 }.into(),
            &[],
            Clock { millis: 2, counter: 0, device },
            vec![note],
        )
        .unwrap();
    let preview = replica_preview([1; 16], &local, &Choices::default(), &remote, None).unwrap();
    assert!(preview.ready(), "{:?}", preview.conflicts);
    assert!(remote.winning().contains_key(&key));
    assert!(
        preview.remote.iter().any(|(candidate, _)| candidate == &key),
        "{:?}",
        preview.remote.iter().map(|(candidate, _)| candidate).collect::<Vec<_>>()
    );
    assert!(!preview.added.contains(&key));
}

#[test]
fn rejoining_drops_unchanged_records_before_and_after_collection() {
    let mut local = Workspace::default();
    local.profile_bindings.insert("Default".into(), ProfileId([4; 16]));
    local.create_space("w", "Extra", "extra").unwrap();
    local.create_tab("w", "https://extra.test/").unwrap();
    let mut previous = LogState::default();
    publish_for_preview(&mut previous, &local, 1);
    let mut remote = (*previous).clone();
    let device = [2; 32];
    let rows = remote_records(&previous);
    let deletes = rows.iter().filter(|(k, _)| matches!(k.kind.as_str(), "space" | "item"))
        .flat_map(|(key, raw)| records::expand(&Operation {
            key: key.clone(), verb: Verb::Delete, body: None,
        }, Some(raw)).unwrap()).collect();
    remote.merge_verified(Dot { epoch: 1, device, seq: 1 }.into(), &[],
        Clock { millis: 2, counter: 0, device }, deletes).unwrap();
    let added = |local: &Workspace, remote: &State, prior| {
        let review = replica_preview([1; 16], local, &Choices::default(), remote, prior).unwrap();
        assert!(review.ready(), "{:?}", review.conflicts);
        review.added.iter().filter(|k| matches!(k.kind.as_str(), "space" | "item")).count()
    };
    assert_eq!(added(&local, &remote, Some(&previous)), 0);
    assert_eq!(added(&local, &remote, None), 2);
    assert_eq!(added(&local, &State::default(), None), 2);
    assert_eq!(added(&local, &State::default(), Some(&remote)), 2);
    assert_eq!(added(&local, &State::default(), Some(&previous)), 0);
    let mut edited = local.clone();
    edited.rename_space("extra", "Edited").unwrap();
    assert_eq!(added(&edited, &remote, Some(&previous)), 1);
    let mut with_new = edited.clone();
    with_new.create_tab("w", "https://new.test/").unwrap();
    let new = with_new.selected("w").unwrap();
    let saved_space = |state| {
        let preview = replica_preview([1; 16], &with_new, &Choices::default(), state, Some(&previous)).unwrap();
        assert!(preview.ready());
        let space = preview.mapping.id("extra");
        assert_ne!(space, "extra");
        let row = |key: Key| preview.batches.iter().flatten().find(|op| op.key == key).unwrap().body.as_deref().unwrap();
        let saved: records::SpaceBody = serde_json::from_slice(row(Key::v1("space", &space))).unwrap();
        assert_eq!(saved.title, "Edited");
        assert_eq!(saved.favorites, Space::favorites_id(&space));
        let tab: ItemBody = serde_json::from_slice(row(Key::v1("item", &preview.mapping.id(new)))).unwrap();
        assert_eq!(tab.state, records::ItemState::Archived);
        assert!(matches!(tab.kind, ItemBodyKind::Tab { url, .. } if url == "https://new.test/"));
        (space, saved)
    };
    assert_eq!(saved_space(&remote), saved_space(&State::default()));
    let id = edited.selected("w").unwrap().to_owned();
    edited.rename_tab(&id, "New name").unwrap();
    let review = replica_preview([1; 16], &edited, &Choices::default(), &remote, Some(&previous)).unwrap();
    assert!(review.ready());
    let new_id = review.mapping.id(&id);
    assert_ne!(new_id, id);
    let op = review.batches.iter().flatten().find(|op| op.key == Key::v1("item", &new_id)).unwrap();
    let saved: ItemBody = serde_json::from_slice(op.body.as_ref().unwrap()).unwrap();
    assert_eq!(saved.title.as_deref(), Some("New name"));
    assert_eq!(saved.state, records::ItemState::Archived);
}

#[cfg(test)]
mod kept_profile_test;
