use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::key_bindings::KeyCombination;
use crate::model::{
    ArchiveAfter, ArchiveInfo, Hlc, Item, ItemKind, Kind, Lifecycle, Look, Membership, Op,
    Orientation, Profile, ProfileId, ProfileName, Record, Settings, Space, Workspace,
};
use crate::routing::{Destination, Rule, SpaceTarget, UrlCondition};

use super::{
    Result, invalid,
    wire::{Clock, Key, Operation, Verb, hex, unhex},
};

mod units;
pub(super) use units::{Grouping, ordered_units, units};
pub(crate) mod fields;
pub(crate) mod json;
pub use fields::expand;

pub type Projection = BTreeMap<Key, Vec<u8>>;

pub type Minute = u64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpaceBody {
    pub order: String,
    pub title: String,
    pub profile: String,
    pub icon: Option<String>,
    pub look: Option<Look>,
    pub pinned: String,
    pub today: String,
    pub favorites: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    Live,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ItemBodyKind {
    Tab {
        url: String,
        saved_title: Option<String>,
    },
    Folder,
    Split {
        orientation: Orientation,
        width_factors: Vec<(String, f64)>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemBody {
    pub profile: String,
    pub title: Option<String>,
    pub kind: ItemBodyKind,
    pub membership: Membership,
    pub state: ItemState,
    pub source_today: Option<String>,
    pub archived_at: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retention: Option<u64>,
}

impl ItemBody {
    pub(super) fn same_placement(&self, other: &Self) -> bool {
        let (a, b) = (&self.membership, &other.membership);
        a.parent == b.parent && a.previous_parent == b.previous_parent && a.order == b.order
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    MostRecent,
    Space { id: String },
    LittleWindow { profile: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleBody {
    pub profile: String,
    pub order: String,
    pub conditions: Vec<UrlCondition>,
    pub destination: Target,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Body {
    ProfileName(ProfileName),
    ProfileDeletion(bool),
    Space(SpaceBody),
    Item(ItemBody),
    LastSelected(Minute),
    RoutingRule(RuleBody),
    RoutingDefault(Target),
    KeyBinding(Option<KeyCombination>),
    Settings(Settings),
    ArchiveAfter(ArchiveAfter),
    DeviceLabel(String),
    InitialReady(bool),
}

fn exact<T: DeserializeOwned + Serialize>(raw: &[u8]) -> Result<T> {
    let decoded: T = serde_json::from_slice(raw)?;
    if json::value(raw)? != serde_json::to_value(&decoded)? {
        return Err(invalid("Unknown or missing schema-1 JSON fields"));
    }
    Ok(decoded)
}

fn order(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 4096
        && !s.ends_with('0')
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

pub fn known(kind: &str) -> bool {
    matches!(
        kind,
        "profile_name"
            | "profile_deletion"
            | "space"
            | "item"
            | "last_selected"
            | "routing_rule"
            | "routing_default"
            | "key_binding"
            | "settings"
            | "archive_after"
            | "device_label"
            | "initial_ready"
    )
}

pub(super) fn entity(kind: &str) -> bool {
    matches!(kind, "space" | "item" | "routing_rule")
}

fn logical(s: &str) -> Result<ProfileId> {
    Ok(ProfileId(unhex(s)?))
}

fn id(s: &str) -> Result<()> {
    if s.is_empty() {
        Err(invalid("Empty schema-1 reference"))
    } else {
        Ok(())
    }
}

fn check_target(target: &Target) -> Result<()> {
    match target {
        Target::MostRecent => Ok(()),
        Target::Space { id: space } => id(space),
        Target::LittleWindow { profile } => logical(profile).map(drop),
    }
}

pub fn validate_key(key: &Key) -> Result<()> {
    if key.schema != 1 || !known(&key.kind) {
        return Ok(());
    }
    match key.kind.as_str() {
        "key_binding" => crate::key_bindings::validate_sync_command(&key.id)?,
        "profile_name" | "profile_deletion" | "archive_after" => {
            logical(&key.id)?;
        }
        "device_label" => {
            unhex::<32>(&key.id)?;
        }
        "settings" | "routing_default" | "initial_ready" if key.id != "workspace" => {
            return Err(invalid("Invalid singleton ID"));
        }
        _ => id(&key.id)?,
    }
    Ok(())
}

pub fn parse(key: &Key, raw: &[u8]) -> Result<Option<Body>> {
    validate_key(key)?;
    if key.schema != 1 || !known(&key.kind) {
        json::value(raw)?;
        return Ok(None);
    }
    let body = match key.kind.as_str() {
        "profile_name" => {
            let value: ProfileName = exact(raw)?;
            if value.name.trim().is_empty() {
                return Err(invalid("Empty profile name"));
            }
            Body::ProfileName(value)
        }
        "profile_deletion" => {
            if !exact::<bool>(raw)? {
                return Err(invalid("Invalid profile deletion marker"));
            }
            Body::ProfileDeletion(true)
        }
        "space" => {
            let value: SpaceBody = exact(raw)?;
            logical(&value.profile)?;
            id(&value.pinned)?;
            id(&value.today)?;
            if value.pinned == value.today
                || value.favorites != Space::favorites_id(&key.id)
                || value.pinned == value.favorites
                || value.today == value.favorites
                || !order(&value.order)
                || value.title.trim().is_empty()
                || value.look.as_ref().is_some_and(|look| !look.is_valid())
                || value.icon.as_ref().is_some_and(|icon| {
                    icon.trim().is_empty()
                        || icon.len() > 64
                        || icon.chars().any(|c| c.is_whitespace() || c.is_control())
                })
            {
                return Err(invalid("Invalid schema-1 space"));
            }
            Body::Space(value)
        }
        "item" => {
            let value: ItemBody = exact(raw)?;
            logical(&value.profile)?;
            let m = &value.membership;
            unhex::<32>(&m.hlc.node)?;
            if !order(&m.order)
                || (value.state == ItemState::Live
                    && (m.parent.is_none() || value.source_today.is_some()))
                || (value.state == ItemState::Archived) != value.archived_at.is_some()
                || value.source_today.as_ref().is_some_and(String::is_empty)
                || m.parent
                    .as_deref()
                    .is_some_and(|parent| parent.is_empty() || parent == key.id)
                || m.previous_parent.as_deref().is_some_and(str::is_empty)
            {
                return Err(invalid("Invalid schema-1 item membership"));
            }
            if let ItemBodyKind::Split { width_factors, .. } = &value.kind {
                let mut ids = BTreeSet::new();
                if width_factors.iter().any(|(id, weight)| {
                    id.is_empty()
                        || id == &key.id
                        || !weight.is_finite()
                        || *weight <= 0.0
                        || !ids.insert(id)
                }) {
                    return Err(invalid("Invalid schema-1 split factors"));
                }
            }
            Body::Item(value)
        }
        "last_selected" => Body::LastSelected(exact(raw)?),
        "routing_rule" => {
            let value: RuleBody = exact(raw)?;
            logical(&value.profile)?;
            check_target(&value.destination)?;
            if !order(&value.order)
                || value.conditions.is_empty()
                || value
                    .conditions
                    .iter()
                    .any(|condition| condition.text.trim().is_empty())
            {
                return Err(invalid("Invalid schema-1 routing rule"));
            }
            Body::RoutingRule(value)
        }
        "routing_default" => {
            let value: Target = exact(raw)?;
            check_target(&value)?;
            Body::RoutingDefault(value)
        }
        "key_binding" => {
            let value: Option<KeyCombination> = exact(raw)?;
            if let Some(key) = &value { crate::key_bindings::validate_sync_binding(key)?; }
            Body::KeyBinding(value)
        }
        "settings" => Body::Settings(exact(raw)?),
        "archive_after" => Body::ArchiveAfter(exact(raw)?),
        "device_label" => {
            let value: String = exact(raw)?;
            if value.trim().is_empty() {
                return Err(invalid("Empty device label"));
            }
            Body::DeviceLabel(value)
        }
        "initial_ready" => {
            if !exact::<bool>(raw)? {
                return Err(invalid("Invalid initial-ready marker"));
            }
            Body::InitialReady(true)
        }
        _ => return Ok(None),
    };
    Ok(Some(body))
}

fn project_target(target: Destination, bindings: &Workspace) -> Option<Target> {
    Some(match target {
        Destination::Space(SpaceTarget::MostRecent) => Target::MostRecent,
        Destination::Space(SpaceTarget::Space(id)) => Target::Space { id },
        Destination::LittleWindow(p) => Target::LittleWindow {
            profile: hex(&bindings.logical_profile_id(p.directory())?.0),
        },
    })
}

fn project_space(space: Space, bindings: &Workspace) -> Option<SpaceBody> {
    Some(SpaceBody {
        order: space.order,
        title: space.title,
        profile: hex(&bindings.logical_profile_id(space.profile.directory())?.0),
        icon: space.icon,
        look: space.look,
        pinned: space.pinned,
        today: space.today,
        favorites: Space::favorites_id(&space.id),
    })
}

pub(super) fn project_item(item: Item, workspace: &Workspace) -> Option<ItemBody> {
    let kind = match item.kind {
        ItemKind::Container => return None,
        ItemKind::Folder => ItemBodyKind::Folder,
        ItemKind::Tab { url, saved_title } => ItemBodyKind::Tab { url, saved_title },
        ItemKind::Split {
            orientation,
            width_factors,
        } => ItemBodyKind::Split {
            orientation,
            width_factors,
        },
    };
    let inherited = item
        .archive
        .as_ref()
        .and_then(|archive| archive.group.as_deref())
        .is_some_and(|group| {
            workspace
                .ancestors(&item.id)
                .skip(1)
                .any(|ancestor| ancestor.id == group && workspace.is_archived(group))
        });
    let state = match item.lifecycle {
        Lifecycle::Open | Lifecycle::Unloaded => ItemState::Live,
        Lifecycle::Closed | Lifecycle::Archived if inherited => ItemState::Live,
        Lifecycle::Closed | Lifecycle::Archived => ItemState::Archived,
    };
    let mut membership = item.membership;
    if membership.hlc.node.is_empty() {
        membership.hlc.node = hex(&[0; 32]);
    }
    let source_today = (state == ItemState::Archived)
        .then(|| item.archive.and_then(|archive| archive.source_today))
        .flatten();
    Some(ItemBody {
        profile: hex(&item.profile_id?.0),
        title: item.title,
        kind,
        membership,
        retention: None,
        archived_at: (state == ItemState::Archived).then_some(item.lifecycle_changed_at),
        state,
        source_today,
    })
}

pub fn project(workspace: &Workspace) -> Result<Projection> {
    let mut result = BTreeMap::new();
    if workspace.is_private() {
        return Ok(result);
    }
    let profile_key = |kind, profile: &Profile| {
        workspace
            .logical_profile_id(profile.directory())
            .map(|profile| Key::v1(kind, &hex(&profile.0)))
    };
    for op in workspace.to_ops() {
        let Op::Put(record) = op else { continue };
        let id = record.id();
        let (key, body) = match record {
            Record::ProfileName { directory, value } => {
                if workspace.logical_profile_id(&directory).is_some_and(|id| workspace.retired_profiles.contains(&id)) {
                    continue;
                }
                let Some(key) = profile_key("profile_name", &Profile::from_directory(&directory))
                else {
                    continue;
                };
                (key, Body::ProfileName(value))
            }
            Record::RetiredProfile(profile) => (
                Key::v1("profile_deletion", &hex(&profile.0)),
                Body::ProfileDeletion(true),
            ),
            Record::Space(space) => {
                let Some(body) = project_space(space, workspace) else {
                    continue;
                };
                (Key::v1("space", &id), Body::Space(body))
            }
            Record::Item(item) => {
                let Some(body) = project_item(item, workspace) else {
                    continue;
                };
                (Key::v1("item", &id), Body::Item(body))
            }
            Record::LastSelected { item, at }
                if workspace.items.get(&item).is_some_and(|item| {
                    item.profile_id.is_some() && !matches!(item.kind, ItemKind::Container)
                }) =>
            {
                (
                    Key::v1("last_selected", &item),
                    Body::LastSelected(at / 60_000),
                )
            }
            Record::ArchiveAfter { profile, value } => {
                let Some(key) = profile_key("archive_after", &profile) else {
                    continue;
                };
                (key, Body::ArchiveAfter(value))
            }
            Record::KeyBinding { key, .. } => (Key::v1("key_binding", &id), Body::KeyBinding(key)),
            Record::Settings(settings) => {
                (Key::v1("settings", "workspace"), Body::Settings(settings))
            }
            Record::RoutingRule { order, rule } => {
                let Some(profile) = workspace.logical_profile_id(rule.profile.directory()) else {
                    continue;
                };
                let Some(destination) = project_target(rule.destination, workspace) else {
                    continue;
                };
                (
                    Key::v1("routing_rule", &id),
                    Body::RoutingRule(RuleBody {
                        profile: hex(&profile.0),
                        order,
                        conditions: rule.conditions,
                        destination,
                    }),
                )
            }
            Record::RoutingDefault { destination } => {
                let Some(target) = project_target(destination, workspace) else {
                    continue;
                };
                (
                    Key::v1("routing_default", "workspace"),
                    Body::RoutingDefault(target),
                )
            }
            _ => continue,
        };
        result.insert(key, serde_json::to_vec(&body)?);
    }
    Ok(result)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Review {
    pub root: Key,
    pub lengths: Vec<usize>,
    pub input: super::wire::Digest,
    pub build: u64,
    pub detached: bool,
}

#[derive(Debug)]
pub(super) enum ApplyError {
    Conflict(Key, super::Error),
    Invalid(super::Error),
}

impl From<super::Error> for ApplyError {
    fn from(error: super::Error) -> Self {
        Self::Invalid(error)
    }
}

impl From<serde_json::Error> for ApplyError {
    fn from(error: serde_json::Error) -> Self {
        Self::Invalid(error.into())
    }
}

impl ApplyError {
    pub(super) fn error(self) -> super::Error {
        match self {
            Self::Invalid(error) | Self::Conflict(_, error) => error,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edit {
    pub key: Key,
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
    pub fields: Vec<String>,
    pub(super) generation: Option<super::merge::Dot>,
    pub(super) stamp: Option<super::clock::Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) owner_millis: Option<[u64; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) newer: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) reorder_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) review: Option<Box<Review>>,
    #[serde(flatten)]
    pub(super) extra: BTreeMap<String, serde_json::Value>,
}

impl Edit {
    pub(super) fn between(
        key: Key,
        before: Option<Vec<u8>>,
        after: Option<Vec<u8>>,
    ) -> Result<Self> {
        let object = |body: Option<&[u8]>| -> Result<serde_json::Value> {
            body.map_or(Ok(serde_json::Value::Null), |body| {
                Ok(serde_json::from_slice(body)?)
            })
        };
        let old = object(before.as_deref())?;
        let new = object(after.as_deref())?;
        let fields = if let (Some(old), Some(new)) = (old.as_object(), new.as_object()) {
            old.keys()
                .chain(new.keys())
                .filter(|field| old.get(*field) != new.get(*field))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        if key.kind == "space"
            && fields
                .iter()
                .any(|name| matches!(name.as_str(), "pinned" | "today"))
        {
            return Err(invalid("Cannot change entity identity"));
        }
        Ok(Self {
            key,
            before,
            after,
            fields,
            generation: None,
            stamp: None,
            newer: false,
            reorder_only: false,
            owner_millis: None,
            review: None,
            extra: BTreeMap::new(),
        })
    }

    pub(super) fn through(self, last: Self) -> Result<Self> {
        let mut combined = Self::between(self.key, self.before, last.after)?;
        combined.generation = self.generation;
        combined.stamp = last.stamp;
        combined.extra = self.extra;
        combined.extra.extend(last.extra);
        combined.owner_millis = match (self.owner_millis, last.owner_millis) {
            (Some([first, _]), Some([_, last])) => Some([first, last]),
            (a, b) => a.or(b),
        };
        Ok(combined)
    }

    pub(super) fn starts_generation(&self) -> bool {
        entity(&self.key.kind) && self.before.is_none() && self.after.is_some()
    }

    pub(super) fn entity_key(&self) -> Key {
        if self.key.kind == "last_selected" {
            Key::v1("item", &self.key.id)
        } else {
            self.key.clone()
        }
    }

    pub(super) fn operation(
        &self,
        verb: Verb,
        clock: Clock,
        current: Option<&[u8]>,
    ) -> Result<Operation> {
        self.checked_operation(verb, clock, current)
            .map_err(ApplyError::error)
    }

    pub(super) fn checked_operation(
        &self,
        verb: Verb,
        clock: Clock,
        current: Option<&[u8]>,
    ) -> std::result::Result<Operation, ApplyError> {
        let mut body = self.reapply(current)?;
        if let Some(raw) = &body
            && let Some(Body::Item(mut item)) = parse(&self.key, raw)?
        {
            let shared = current
                .map(|raw| parse(&self.key, raw))
                .transpose()?
                .flatten();
            item.membership.hlc = match shared {
                Some(Body::Item(shared)) if item.same_placement(&shared) => shared.membership.hlc,
                _ => Hlc {
                    millis: clock.millis,
                    counter: clock.counter,
                    node: hex(&clock.device),
                },
            };
            body = Some(serde_json::to_vec(&item)?);
        }
        Ok(Operation {
            key: self.key.clone(),
            verb,
            body,
        })
    }

    fn conflict(&self, current: Option<&[u8]>, error: super::Error) -> ApplyError {
        let validate = || -> Result<()> {
            for raw in [self.before.as_deref(), self.after.as_deref(), current]
                .into_iter()
                .flatten()
            {
                parse(&self.key, raw)?.ok_or_else(|| invalid("Unknown local edit"))?;
            }
            let edit = Self::between(self.key.clone(), self.before.clone(), self.after.clone())?;
            if edit.fields != self.fields {
                return Err(invalid("Damaged local edit fields"));
            }
            Ok(())
        };
        match validate() {
            Ok(()) => ApplyError::Conflict(self.key.clone(), error),
            Err(error) => ApplyError::Invalid(error),
        }
    }

    pub(super) fn reapply(
        &self,
        current: Option<&[u8]>,
    ) -> std::result::Result<Option<Vec<u8>>, ApplyError> {
        #[cfg(feature = "test-counts")]
        if self
            .extra
            .get("force_invalid_overlay")
            .and_then(|value| value.as_bool())
            == Some(true)
        {
            return Err(self.conflict(current, invalid("Forced invalid overlay")));
        }
        if self.key.kind == "settings" {
            return fields::reapply_settings(self, current);
        }
        let (Some(old), Some(new), Some(current)) =
            (self.before.as_deref(), self.after.as_deref(), current)
        else {
            return Ok(self.after.clone());
        };
        if old == new {
            return Ok(Some(current.to_vec()));
        }
        if self.fields.is_empty() || old == current || self.key.kind == "key_binding" {
            return Ok(self.after.clone());
        }
        fn overlay(
            old: &serde_json::Value,
            new: &serde_json::Value,
            current: &mut serde_json::Value,
        ) {
            if current.get("type") != new.get("type") {
                *current = new.clone();
                return;
            }
            match (old.as_object(), new.as_object(), current.as_object_mut()) {
                (Some(old), Some(new), Some(current)) => {
                    for field in old.keys().filter(|field| !new.contains_key(*field)) {
                        current.remove(field);
                    }
                    for (field, value) in new {
                        let Some(prior) = old.get(field) else {
                            current.insert(field.clone(), value.clone());
                            continue;
                        };
                        if prior == value {
                            continue;
                        }
                        if field != "membership"
                            && let Some(current) = current.get_mut(field)
                        {
                            overlay(prior, value, current);
                        } else {
                            current.insert(field.clone(), value.clone());
                        }
                    }
                }
                _ => *current = new.clone(),
            }
        }
        let previous = serde_json::from_slice(old)?;
        let desired: serde_json::Value = serde_json::from_slice(new)?;
        let shared: serde_json::Value = serde_json::from_slice(current)?;
        let mut result = shared.clone();
        overlay(&previous, &desired, &mut result);
        if self.key.kind == "item" && previous["state"] != desired["state"] && desired.get("retention").is_none() {
            result.as_object_mut().ok_or_else(|| invalid("Invalid placement"))?.remove("retention");
        }
        if self.key.kind == "item"
            && result["state"] == "live"
            && (result["membership"]["parent"].is_null()
                || !result["source_today"].is_null()
                || !result["archived_at"].is_null())
        {
            let archived = if desired["state"] == "archived" {
                &desired
            } else {
                &shared
            };
            result["archived_at"] = archived["archived_at"].clone();
            result["source_today"] = archived["source_today"].clone();
            result["state"] = "archived".into();
        }
        #[cfg(feature = "test-counts")]
        if self
            .extra
            .get("force_invalid_overlay")
            .and_then(|value| value.as_str())
            == Some("merged")
        {
            result["membership"] = serde_json::Value::Null;
        }
        let body = serde_json::to_vec(&result)?;
        Ok(Some(
            match parse(&self.key, &body).map_err(|e| self.conflict(Some(current), e))? {
                Some(typed) => serde_json::to_vec(&typed)?,
                None => body,
            },
        ))
    }
}

fn local_profile(workspace: &Workspace, id: &str) -> Option<Profile> {
    workspace
        .bound_directory(logical(id).ok()?)
        .map(Profile::from_directory)
}

fn local_target(workspace: &Workspace, target: Target) -> Option<Destination> {
    Some(match target {
        Target::MostRecent => Destination::Space(SpaceTarget::MostRecent),
        Target::Space { id } => Destination::Space(SpaceTarget::Space(id)),
        Target::LittleWindow { profile } => {
            Destination::LittleWindow(local_profile(workspace, &profile)?)
        }
    })
}


pub(super) fn materialize(
    before: &Workspace,
    workspace: &Workspace,
    key: &Key,
    body: Body,
    changed: u64,
) -> Result<Vec<Op>> {
    let id = &key.id;
    let record = match body {
        Body::Item(body) => {
            let profile_id = logical(&body.profile)?;
            let kind = match body.kind {
                ItemBodyKind::Tab { url, saved_title } => ItemKind::Tab { url, saved_title },
                ItemBodyKind::Folder => ItemKind::Folder,
                ItemBodyKind::Split {
                    orientation,
                    width_factors,
                } => ItemKind::Split {
                    orientation,
                    width_factors,
                },
            };
            let archive = (body.state == ItemState::Archived).then(|| ArchiveInfo {
                profile: local_profile(workspace, &body.profile).unwrap_or_default(),
                source: "tabs".into(),
                group: None,
                source_today: body.source_today,
            });
            let lifecycle = if archive.is_some() {
                Lifecycle::Archived
            } else if before.items.get(id).is_some_and(|local| {
                local.lifecycle == Lifecycle::Open
                    && std::mem::discriminant(&local.kind) == std::mem::discriminant(&kind)
                    && before.same_profile_directory(local.profile_id, workspace, Some(profile_id))
            }) {
                Lifecycle::Open
            } else {
                Lifecycle::Unloaded
            };
            let item = Item {
                id: id.clone(),
                profile_id: Some(profile_id),
                kind,
                title: body.title,
                membership: body.membership,
                lifecycle,
                lifecycle_changed_at: body.archived_at.unwrap_or(changed),
                archive,
            };
            Record::Item(item)
        }
        Body::Space(body) => {
            let Some(profile) = local_profile(workspace, &body.profile) else {
                return Ok(Vec::new());
            };
            let profile_id = logical(&body.profile)?;
            let roots = [&body.pinned, &body.today, &body.favorites]
                .into_iter()
                .map(|id| {
                    Op::Put(Record::Item(Item {
                        id: id.clone(),
                        profile_id: Some(profile_id),
                        kind: ItemKind::Container,
                        title: None,
                        membership: Membership {
                            parent: None,
                            previous_parent: None,
                            order: "V".into(),
                            hlc: Hlc::default(),
                        },
                        lifecycle: Lifecycle::Unloaded,
                        lifecycle_changed_at: 0,
                        archive: None,
                    }))
                });
            return Ok(std::iter::once(Op::Put(Record::Space(Space {
                id: id.clone(),
                profile,
                order: body.order,
                title: body.title,
                icon: body.icon,
                look: body.look,
                pinned: body.pinned.clone(),
                today: body.today.clone(),
                favorites: Some(body.favorites.clone()),
            })))
            .chain(roots)
            .collect());
        }
        Body::ProfileName(value) => {
            let Some(profile) = local_profile(workspace, id) else {
                return Ok(Vec::new());
            };
            Record::ProfileName {
                directory: profile.directory().into(),
                value,
            }
        }
        Body::ProfileDeletion(_) => Record::RetiredProfile(logical(id)?),
        Body::LastSelected(at) => Record::LastSelected {
            item: id.clone(),
            at: at.saturating_mul(60_000),
        },
        Body::ArchiveAfter(value) => {
            let Some(profile) = local_profile(workspace, id) else {
                return Ok(Vec::new());
            };
            Record::ArchiveAfter { profile, value }
        }
        Body::KeyBinding(key) => Record::KeyBinding {
            command: id.clone(),
            key,
        },
        Body::Settings(settings) => Record::Settings(settings),
        Body::RoutingDefault(target) => {
            let Some(destination) = local_target(workspace, target) else {
                return Ok(Vec::new());
            };
            Record::RoutingDefault { destination }
        }
        Body::RoutingRule(rule) => {
            let Some(profile) = local_profile(workspace, &rule.profile) else {
                return Ok(Vec::new());
            };
            let Some(destination) = local_target(workspace, rule.destination) else {
                return Ok(Vec::new());
            };
            Record::RoutingRule {
                order: rule.order,
                rule: Rule {
                    id: id.clone(),
                    conditions: rule.conditions,
                    destination,
                    profile,
                },
            }
        }
        Body::InitialReady(_) | Body::DeviceLabel(_) => return Ok(Vec::new()),
    };
    Ok(vec![Op::Put(record)])
}

pub(super) fn reflect(
    before: &Workspace,
    workspace: &Workspace,
    key: &Key,
    raw: Option<&[u8]>,
    retired: &BTreeSet<String>,
    changed: u64,
) -> Result<Vec<Op>> {
    if key.kind == "profile_name" && retired.contains(&key.id) {
        return Ok(Vec::new());
    }
    let Some(raw) = raw else {
        return Ok(deletion(workspace, key).into_iter().collect());
    };
    let Some(body) = parse(key, raw)? else {
        return Ok(Vec::new());
    };
    let hidden = match &body {
        Body::Space(space) => retired.contains(&space.profile),
        _ => false,
    };
    if hidden {
        Ok(deletion(workspace, key).into_iter().collect())
    } else {
        materialize(before, workspace, key, body, changed)
    }
}

pub(super) fn deletion(workspace: &Workspace, key: &Key) -> Option<Op> {
    let id = key.id.clone();
    Some(match key.kind.as_str() {
        "item" => Op::Delete(Kind::Item, id),
        "space" => Op::Delete(Kind::Space, id),
        "profile_name" => Op::Delete(
            Kind::ProfileName,
            local_profile(workspace, &id)?.directory().into(),
        ),
        "last_selected" => Op::Delete(Kind::LastSelected, id),
        "archive_after" => Op::Delete(
            Kind::ArchiveAfter,
            crate::model::profile_id(&local_profile(workspace, &id)?),
        ),
        "key_binding" => Op::Delete(Kind::KeyBinding, id),
        "settings" => Op::Delete(Kind::Settings, id),
        "routing_default" => Op::Delete(Kind::RoutingDefault, id),
        "routing_rule" => Op::Delete(Kind::RoutingRule, id),
        _ => return None,
    })
}

#[cfg(test)]
mod reapply_tests;
