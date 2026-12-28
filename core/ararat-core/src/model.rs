use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

#[cfg(any(test, feature = "test-counts"))]
thread_local! {
    pub static TREE_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static SUCCESSOR_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static CHILDREN_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static CHILDREN_BY_PARENT_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub type Id = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProfileId(pub [u8; 16]);

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Profile {
    #[default]
    Default,
    Named(String),
}

impl Profile {
    pub fn from_directory(directory: &str) -> Self {
        if directory == "Default" { Self::Default } else { Self::Named(directory.into()) }
    }

    pub fn regular_directory(directory: &str) -> bool {
        !matches!(directory, "" | "." | "..")
            && !directory.eq_ignore_ascii_case("Guest Profile") && !directory.eq_ignore_ascii_case("System Profile")
            && !directory.contains(['/', '\\', '\0'])
    }

    pub fn directory(&self) -> &str {
        match self { Self::Default => "Default", Self::Named(directory) => directory }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileName {
    pub name: String,
    #[serde(default)]
    pub user_renamed: bool,
}

pub fn profile_label<'a>(
    directory: &str,
    name: &str,
    other_names: impl IntoIterator<Item = &'a str>,
) -> String {
    if other_names.into_iter().any(|other| other.nfd().eq(name.nfd())) {
        format!("{name} ({directory})")
    } else {
        name.to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileDeletionState {
    Pending(Id),
    Blocked,
    Confirmed,
}

impl ProfileDeletionState {
    pub fn fallback(&self) -> Option<&Id> {
        match self {
            Self::Pending(fallback) => Some(fallback),
            Self::Blocked | Self::Confirmed => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebStoreExtension {
    pub id: String,
    pub name: String,
    pub icon: Option<Vec<u8>>,
}

// Spaces carry an order key for the same reason items do: a stored space list would be a second
// copy of the order that sync could merge into duplicates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Space {
    pub id: Id,
    pub order: String,
    pub title: String,
    pub profile: Profile,
    pub icon: Option<String>,
    #[serde(default)]
    pub look: Option<Look>,
    pub pinned: Id,
    pub today: Id,
    pub favorites: Option<Id>,
}

impl Space {
    pub fn owns_root(&self, root: &str) -> bool {
        self.today == root || self.pinned == root || self.favorites.as_deref() == Some(root)
    }

    pub(crate) fn favorites_id(id: &str) -> Id { format!("{id}:favorites") }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Appearance { Auto, Light, Dark }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LookColor {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub colors: Vec<LookColor>,
    pub opacity: f64,
    pub grain: f64,
    pub glass: bool,
    pub appearance: Appearance,
}

impl Look {
    pub fn is_valid(&self) -> bool {
        (1..=3).contains(&self.colors.len()) && self.colors.iter().all(|c|
            [c.red, c.green, c.blue, c.x, c.y].into_iter().all(|v| (0.0..=1.0).contains(&v)))
            && [self.opacity, self.grain].into_iter().all(|v| (0.0..=1.0).contains(&v))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Orientation {
    Horizontal,
    Vertical,
}

// Which side of the focused pane a new pane joins (Add Left/Right Split), and which side the
// dragged row takes when a drop on a page half makes the split. Left and right are the row's
// order: a split is horizontal here (Move Left/Right is the axis's menu title).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ItemKind {
    Container,
    Tab { url: String, saved_title: Option<String> },
    Folder,
    Split { orientation: Orientation, width_factors: Vec<(Id, f64)> },
}

// Child lists are not stored: two independently merged child lists can put one item in two
// places, or in none (architecture 6.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Membership {
    pub parent: Option<Id>,
    pub order: String,
    pub hlc: Hlc,
    // Where the last move took the item from; tree repair undoes a losing move with it.
    pub previous_parent: Option<Id>,
}

// shortcut: local `node` accepts any string, use a device ID type when local edits
// start writing device IDs outside sync.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Hlc {
    pub millis: u64,
    pub counter: u32,
    pub node: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lifecycle {
    Open,
    Unloaded,
    Closed,
    Archived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveInfo {
    pub profile: Profile,
    pub source: String,
    pub group: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_today: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_id: Option<ProfileId>,
    pub membership: Membership,
    pub title: Option<String>,
    pub kind: ItemKind,
    pub lifecycle: Lifecycle,
    pub lifecycle_changed_at: u64,
    pub archive: Option<ArchiveInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowState {
    pub id: Id,
    pub shown_space: Option<Id>,
    pub selected: Option<Id>,
    pub history: Vec<Id>,
    #[serde(default)]
    pub space_history: Vec<Id>,
    #[serde(default)]
    pub departure_selections: HashMap<Id, Option<Id>>,
    // Pending Opens are process-local, so write identities need not survive a restart either.
    #[serde(skip)]
    pub selection_writes: SelectionWrites,
    // Why the field: the kept-records query orders launch and reopen adoption by it, so
    // every write of the record stamps its instant (shown-space change, selection,
    // creation). `default` reads records stored before the field existed.
    #[serde(default)]
    pub changed_at: u64,
    #[serde(default)]
    pub frame: Option<LittleWindowFrame>,
    #[serde(default)]
    pub sidebar_width: Option<f64>,
    #[serde(default)]
    pub sidebar_hidden: bool,
}

impl PartialEq for WindowState {
    fn eq(&self, other: &Self) -> bool {
        // Process-local selection writes do not affect equality of persisted window records.
        self.id == other.id
            && self.shown_space == other.shown_space
            && self.selected == other.selected
            && self.history == other.history
            && self.space_history == other.space_history
            && self.departure_selections == other.departure_selections
            && self.changed_at == other.changed_at
            && self.frame == other.frame
            && self.sidebar_width == other.sidebar_width
            && self.sidebar_hidden == other.sidebar_hidden
    }
}

#[derive(Debug, Clone, Default)]
pub struct SelectionWrites {
    pub(crate) current: u64,
    pub(crate) previous: Option<(Id, u64)>,
    pub(crate) departures: HashMap<Id, u64>,
}

/// The Little Window's frame on this device (U27h D8). The Open-in default and close-after
/// are synced settings; the frame is per device, like a `Window` record, so it is stored in
/// its own kind and kept out of the sync journal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LittleWindowFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// U27i D8/O3: the Little Window's global shortcut on this device. Carbon registers a virtual
/// key code, so the record keeps the code the registrar uses beside the combination its keycaps
/// show. It stays on the device: a shortcut registered on one Mac must not make another Mac's
/// registration fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LittleWindowHotKey {
    pub key_code: u16,
    pub combination: crate::key_bindings::KeyCombination,
}

impl LittleWindowHotKey {
    /// ⌥⌘N, the board's default (key code 45 is N on the ANSI layout).
    pub fn default_shortcut() -> Self {
        Self { key_code: 45, combination: crate::key_bindings::KeyCombination {
            key: "n".into(), command: true, control: false, option: true, shift: false } }
    }
}

/// U27i D8: the Little Window's per-device switches, stored beside its frame and kept out of
/// the sync journal. `None` for the shortcut is the user's own "no global shortcut"; no record
/// at all is the built-in state (remember on, ⌥⌘N). Unlike the pre-existing `Settings` record,
/// this kind is new in this unit and always written whole, so it carries no serde defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LittleWindowDevice {
    pub remember_frame: bool,
    pub hot_key: Option<LittleWindowHotKey>,
}

impl Default for LittleWindowDevice {
    fn default() -> Self {
        Self { remember_frame: true, hot_key: Some(LittleWindowHotKey::default_shortcut()) }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Workspace {
    pub(crate) off_the_record: bool,
    pub key_binding_overrides: HashMap<String, Option<crate::key_bindings::KeyCombination>>,
    pub folder_collapsed: HashMap<Id, bool>,
    // The pinned section's collapsed state is per space but stays on the device, like
    // FolderState: collapsing on one Mac does not collapse another. The core reads it to
    // keep the current pin's row visible (outline_keeping) the way it does for a collapsed
    // folder.
    pub section_collapsed: HashMap<Id, bool>,
    // The workspace's own preferences (D5), one record that syncs.
    pub settings: Settings,
    pub archive_after: HashMap<Profile, ArchiveAfter>,
    pub repaired_today: HashMap<Id, u64>,
    pub last_selected: HashMap<Id, u64>,
    pub windows: HashMap<Id, WindowState>,
    pub last_closed_window_frame: Option<LittleWindowFrame>,
    // The Little Window's remembered frame, per device (U27h D8).
    pub little_window_frame: Option<LittleWindowFrame>,
    // The Little Window's per-device switches (U27i D8): whether this Mac remembers the frame
    // and which global shortcut it registers.
    pub little_window_device: LittleWindowDevice,
    // Settings › General's downloads rows (P5b), per device: the folder this Mac saves to and
    // whether it asks for each file.
    pub download_device: DownloadDevice,
    pub history_purges: HashMap<Id, (Profile, Id, u64)>,
    pub history_profiles: HashMap<Id, Profile>,
    pub spaces: Vec<Space>,
    pub profile_names: HashMap<Id, ProfileName>,
    pub profile_bindings: HashMap<Id, ProfileId>,
    pub retired_profiles: HashSet<ProfileId>,
    pub web_store_extensions: HashMap<Id, Arc<[WebStoreExtension]>>,
    pub profile_deletions: HashMap<Id, ProfileDeletionState>,
    pub items: HashMap<Id, Item>,
    // Where links from other apps go, synced with the workspace (architecture 8.4): one record
    // per rule (topic.8.3 merges per record), and the default destination when it differs from
    // the built-in one.
    pub routing_rules: HashMap<Id, crate::routing::StoredRule>,
    pub routing_default: crate::routing::Destination,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    ProfileDeletion,
    ProfileBinding,
    RetiredProfile,
    KeyBinding,
    Space,
    Item,
    Window,
    LastClosedWindow,
    LittleWindow,
    LittleWindowDevice,
    DownloadDevice,
    ArchiveAfter,
    RepairedToday,
    LastSelected,
    FolderState,
    SectionState,
    Settings,
    RoutingRule,
    RoutingDefault,
    HistoryPurge,
    HistoryProfile,
    ProfileName,
    WebStoreExtensions,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::ProfileDeletion => "profile_deletion",
            Kind::ProfileBinding => "profile_binding",
            Kind::RetiredProfile => "retired_profile",
            Kind::KeyBinding => "key_binding",
            Kind::Space => "space",
            Kind::Item => "item",
            Kind::Window => "window",
            Kind::LastClosedWindow => "last_closed_window",
            Kind::LittleWindow => "little_window",
            Kind::LittleWindowDevice => "little_window_device",
            Kind::DownloadDevice => "download_device",
            Kind::ArchiveAfter => "archive_after",
            Kind::RepairedToday => "repaired_today",
            Kind::LastSelected => "last_selected",
            Kind::FolderState => "folder_state",
            Kind::SectionState => "section_state",
            Kind::Settings => "settings",
            Kind::RoutingRule => "routing_rule",
            Kind::RoutingDefault => "routing_default",
            Kind::HistoryPurge => "history_purge",
            Kind::HistoryProfile => "history_profile",
            Kind::ProfileName => "profile_name",
            Kind::WebStoreExtensions => "web_store_extensions",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        [Kind::ProfileDeletion, Kind::ProfileBinding, Kind::RetiredProfile, Kind::KeyBinding, Kind::Space, Kind::Item, Kind::Window, Kind::LastClosedWindow, Kind::LittleWindow, Kind::LittleWindowDevice, Kind::DownloadDevice, Kind::ArchiveAfter, Kind::RepairedToday, Kind::LastSelected, Kind::FolderState, Kind::SectionState, Kind::Settings, Kind::RoutingRule, Kind::RoutingDefault, Kind::HistoryPurge, Kind::HistoryProfile, Kind::ProfileName, Kind::WebStoreExtensions].into_iter().find(|k| k.as_str() == s)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    ProfileDeletion { directory: Id, state: ProfileDeletionState },
    ProfileBinding { directory: Id, profile_id: ProfileId },
    RetiredProfile(ProfileId),
    KeyBinding { command: String, key: Option<crate::key_bindings::KeyCombination> },
    FolderState { item: Id, collapsed: bool },
    SectionState { space: Id, collapsed: bool },
    Settings(Settings),
    ArchiveAfter { profile: Profile, value: ArchiveAfter },
    RepairedToday { item: Id, at: u64 },
    LastSelected { item: Id, at: u64 },
    Space(Space),
    Item(Item),
    Window(WindowState),
    LastClosedWindow(LittleWindowFrame),
    LittleWindow(LittleWindowFrame),
    LittleWindowDevice(LittleWindowDevice),
    DownloadDevice(DownloadDevice),
    RoutingRule { order: String, rule: crate::routing::Rule },
    RoutingDefault { destination: crate::routing::Destination },
    HistoryPurge { id: Id, profile: Profile, item: Id, changed_at: u64 },
    HistoryProfile { item: Id, profile: Profile },
    ProfileName { directory: Id, value: ProfileName },
    WebStoreExtensions { directory: Id, extensions: Arc<[WebStoreExtension]> },
}

impl Record {
    pub fn kind(&self) -> Kind {
        match self {
            Record::ProfileDeletion { .. } => Kind::ProfileDeletion,
            Record::ProfileBinding { .. } => Kind::ProfileBinding,
            Record::RetiredProfile(_) => Kind::RetiredProfile,
            Record::KeyBinding { .. } => Kind::KeyBinding,
            Record::ArchiveAfter { .. } => Kind::ArchiveAfter,
            Record::LastSelected { .. } => Kind::LastSelected,
            Record::FolderState { .. } => Kind::FolderState,
            Record::RepairedToday { .. } => Kind::RepairedToday,
            Record::SectionState { .. } => Kind::SectionState,
            Record::Settings(_) => Kind::Settings,
            Record::Space(_) => Kind::Space,
            Record::Window(_) => Kind::Window,
            Record::LastClosedWindow(_) => Kind::LastClosedWindow,
            Record::LittleWindow(_) => Kind::LittleWindow,
            Record::LittleWindowDevice(_) => Kind::LittleWindowDevice,
            Record::DownloadDevice(_) => Kind::DownloadDevice,
            Record::Item(_) => Kind::Item,
            Record::RoutingRule { .. } => Kind::RoutingRule,
            Record::RoutingDefault { .. } => Kind::RoutingDefault,
            Record::HistoryPurge { .. } => Kind::HistoryPurge,
            Record::HistoryProfile { .. } => Kind::HistoryProfile,
            Record::ProfileName { .. } => Kind::ProfileName,
            Record::WebStoreExtensions { .. } => Kind::WebStoreExtensions,
        }
    }

    pub fn id(&self) -> Id {
        match self {
            Record::ProfileDeletion { directory, .. } => directory.clone(),
            Record::ProfileBinding { directory, .. } => directory.clone(),
            Record::RetiredProfile(profile_id) => serde_json::to_string(profile_id).expect("profile IDs serialise"),
            Record::KeyBinding { command, .. } => command.clone(),
            Record::ArchiveAfter { profile, .. } => profile_id(profile),
            Record::LastSelected { item, .. } => item.clone(),
            Record::FolderState { item, .. } => item.clone(),
            Record::RepairedToday { item, .. } => item.clone(),
            Record::SectionState { space, .. } => space.clone(),
            Record::Settings(_) => "workspace".into(),
            Record::Space(s) => s.id.clone(),
            Record::Window(window) => window.id.clone(),
            Record::LastClosedWindow(_) => "workspace".into(),
            Record::LittleWindow(_) => "workspace".into(),
            Record::LittleWindowDevice(_) => "workspace".into(),
            Record::DownloadDevice(_) => "workspace".into(),
            Record::Item(i) => i.id.clone(),
            Record::RoutingRule { rule, .. } => rule.id.clone(),
            Record::RoutingDefault { .. } => "workspace".into(),
            Record::HistoryPurge { id, .. } => id.clone(),
            Record::HistoryProfile { item, .. } => item.clone(),
            Record::ProfileName { directory, .. } => directory.clone(),
            Record::WebStoreExtensions { directory, .. } => directory.clone(),
        }
    }

    pub fn body(&self) -> String {
        match self {
            Record::ProfileDeletion { state: ProfileDeletionState::Confirmed, .. } => Ok("true".into()),
            Record::ProfileDeletion { state, .. } => serde_json::to_string(&state.fallback()),
            Record::ProfileBinding { profile_id, .. } => serde_json::to_string(profile_id),
            Record::RetiredProfile(_) => Ok("true".into()),
            Record::KeyBinding { key, .. } => serde_json::to_string(key),
            Record::ArchiveAfter { value, .. } => serde_json::to_string(value),
            Record::LastSelected { at, .. } => serde_json::to_string(at),
            Record::FolderState { collapsed, .. } => serde_json::to_string(collapsed),
            Record::RepairedToday { at, .. } => serde_json::to_string(at),
            Record::SectionState { collapsed, .. } => serde_json::to_string(collapsed),
            Record::Settings(settings) => serde_json::to_string(settings),
            Record::Space(s) => serde_json::to_string(s),
            Record::Window(window) => serde_json::to_string(window),
            Record::LastClosedWindow(frame) => serde_json::to_string(frame),
            Record::LittleWindow(frame) => serde_json::to_string(frame),
            Record::LittleWindowDevice(device) => serde_json::to_string(device),
            Record::DownloadDevice(device) => serde_json::to_string(device),
            Record::Item(i) => serde_json::to_string(i),
            Record::RoutingRule { order, rule } => serde_json::to_string(&crate::routing::StoredRuleBody {
                order: order.clone(), conditions: rule.conditions.clone(), destination: rule.destination.clone(),
                profile: rule.profile.clone() }),
            Record::RoutingDefault { destination } => serde_json::to_string(destination),
            Record::HistoryPurge { profile, item, changed_at, .. } => serde_json::to_string(&(profile, item, changed_at)),
            Record::HistoryProfile { profile, .. } => serde_json::to_string(profile),
            Record::ProfileName { value, .. } => serde_json::to_string(value),
            Record::WebStoreExtensions { extensions, .. } => serde_json::to_string(extensions.as_ref()),
        }
        .expect("model types serialise")
    }

    pub fn parse(kind: Kind, id: &str, body: &str) -> serde_json::Result<Record> {
        Ok(match kind {
            Kind::ProfileDeletion => Record::ProfileDeletion { directory: id.into(), state: if body == "true" {
                ProfileDeletionState::Confirmed
            } else {
                serde_json::from_str::<Option<Id>>(body)?.map_or(ProfileDeletionState::Blocked, ProfileDeletionState::Pending)
            } },
            Kind::ProfileBinding => Record::ProfileBinding { directory: id.into(), profile_id: serde_json::from_str(body)? },
            Kind::RetiredProfile => Record::RetiredProfile(serde_json::from_str(id)?),
            Kind::KeyBinding => Record::KeyBinding { command: id.into(), key: serde_json::from_str(body)? },
            Kind::FolderState => Record::FolderState { item: id.into(), collapsed: serde_json::from_str(body)? },
            Kind::RepairedToday => Record::RepairedToday { item: id.into(), at: serde_json::from_str(body)? },
            Kind::SectionState => Record::SectionState { space: id.into(), collapsed: serde_json::from_str(body)? },
            Kind::Settings => Record::Settings(serde_json::from_str(body)?),
            Kind::LastSelected => Record::LastSelected { item: id.into(), at: serde_json::from_str(body)? },
            Kind::ArchiveAfter => Record::ArchiveAfter { profile: serde_json::from_str(id)?, value: serde_json::from_str(body)? },
            Kind::Space => Record::Space(serde_json::from_str(body)?),
            Kind::Window => Record::Window(serde_json::from_str(body)?),
            Kind::LastClosedWindow => Record::LastClosedWindow(serde_json::from_str(body)?),
            Kind::LittleWindow => Record::LittleWindow(serde_json::from_str(body)?),
            Kind::LittleWindowDevice => Record::LittleWindowDevice(serde_json::from_str(body)?),
            Kind::DownloadDevice => Record::DownloadDevice(serde_json::from_str(body)?),
            Kind::Item => Record::Item(serde_json::from_str(body)?),
            Kind::RoutingRule => {
                let stored: crate::routing::StoredRuleBody = serde_json::from_str(body)?;
                Record::RoutingRule {
                    order: stored.order,
                    rule: crate::routing::Rule {
                        id: id.into(), conditions: stored.conditions, destination: stored.destination,
                        profile: stored.profile,
                    },
                }
            }
            Kind::RoutingDefault => Record::RoutingDefault { destination: serde_json::from_str(body)? },
            Kind::HistoryPurge => {
                let (profile, item, changed_at) = serde_json::from_str(body)?;
                Record::HistoryPurge { id: id.into(), profile, item, changed_at }
            },
            Kind::HistoryProfile => Record::HistoryProfile { item: id.into(), profile: serde_json::from_str(body)? },
            Kind::ProfileName => Record::ProfileName { directory: id.into(), value: serde_json::from_str(body)? },
            Kind::WebStoreExtensions => Record::WebStoreExtensions {
                directory: id.into(), extensions: serde_json::from_str::<Vec<_>>(body)?.into(),
            },
        })
    }
}

pub fn profile_id(profile: &Profile) -> Id {
    serde_json::to_string(profile).expect("profiles serialise")
}

// One change type for memory and disk, so the stored workspace cannot drift from the live one.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Put(Record),
    Delete(Kind, Id),
}

pub struct SidebarTree<'a> {
    workspace: &'a Workspace,
    children: HashMap<&'a str, Vec<&'a Item>>,
}

impl<'a> SidebarTree<'a> {
    pub fn new(workspace: &'a Workspace) -> Self {
        Self { workspace, children: workspace.children_by_parent() }
    }

    pub(crate) fn children(&self, parent: &str) -> &[&'a Item] {
        self.children.get(parent).map_or(&[], Vec::as_slice)
    }

    pub fn live_children(&self, parent: &str) -> impl Iterator<Item = &'a Item> + '_ {
        self.children(parent).iter().copied().filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
    }

    pub fn has_open_tab(&self, parent: &str) -> bool {
        has_open_tab(parent, |id| self.children(id).iter().copied())
    }

    pub(crate) fn outline_entries(&self, container: &str) -> Vec<(usize, &'a Item, bool)> {
        let mut rows = Vec::new();
        let mut stack: Vec<_> = self.children(container).iter().rev().map(|&i| (0, i, true)).collect();
        while let Some((depth, item, parent_visible)) = stack.pop() {
            let visible = parent_visible && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
                && (!matches!(item.kind, ItemKind::Split { .. }) || self.has_open_tab(&item.id));
            rows.push((depth, item, visible));
            let expanded = visible && !self.workspace.folder_collapsed.get(&item.id).copied().unwrap_or(false);
            stack.extend(self.children(&item.id).iter().rev().map(|&c| (depth + 1, c, expanded)));
        }
        rows
    }

    pub fn archived_members(&self, root: &str) -> Vec<&'a Item> {
        let mut members = Vec::new();
        let mut stack: Vec<_> = self.children(root).iter().rev().copied().collect();
        while let Some(item) = stack.pop() {
            if item.profile_id == self.workspace.items[root].profile_id {
                members.push(item);
                stack.extend(self.children(&item.id).iter().rev().copied());
            }
        }
        members
    }

    pub fn outline_keeping(&self, container: &str, current: Option<&str>) -> Vec<(usize, usize, &'a Item)> {
        let keep = self.workspace.holder_path(container, current);
        let mut rows = Vec::new();
        let mut stack = vec![(0, self.live_children(container).enumerate(), self.workspace.section_hidden(container))];
        while let Some((depth, siblings, held)) = stack.last_mut() {
            let Some((index, item)) = siblings.next() else { stack.pop(); continue };
            let split = matches!(item.kind, ItemKind::Split { .. });
            if (*held && !keep.contains(&item.id)) || (split && !self.has_open_tab(&item.id)) { continue }
            rows.push((*depth, index, item));
            // A split kept by a collapsed holder still draws all its panes.
            let children_held = (*held && !split) || self.workspace.folder_collapsed.get(&item.id).copied().unwrap_or(false);
            let next_depth = *depth + 1;
            stack.push((next_depth, self.live_children(&item.id).enumerate(), children_held));
        }
        rows
    }
}

fn has_open_tab<'a, C: IntoIterator<Item = &'a Item>>(parent: &str, children: impl Fn(&str) -> C) -> bool {
    let mut stack: Vec<_> = children(parent).into_iter().collect();
    while let Some(item) = stack.pop() {
        if !matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded) { continue }
        if matches!(item.kind, ItemKind::Tab { .. }) { return true }
        stack.extend(children(&item.id));
    }
    false
}

impl Workspace {
    pub fn is_regular_profile(&self, directory: &str) -> bool {
        Profile::regular_directory(directory) && self.profile_names.contains_key(directory)
            && !self.profile_deletions.contains_key(directory)
            && self.logical_profile_id(directory).is_none_or(|id| !self.retired_profiles.contains(&id))
    }

    pub fn profile_directories(&self) -> Vec<&str> {
        let mut directories: Vec<_> = self.profile_names.keys().map(String::as_str)
            .filter(|directory| self.is_regular_profile(directory)).collect();
        directories.sort_by_key(|&id| (id != "Default", self.spaces.iter().position(|s| s.profile.directory() == id).unwrap_or(usize::MAX), id));
        directories
    }

    pub fn profile_display_name<'a>(&'a self, directory: &'a str) -> &'a str {
        self.profile_names.get(directory).map_or(directory, |value| &value.name)
    }

    pub fn rename_profile(&mut self, directory: Id, name: &str) -> Result<Op, crate::edit::EditError> {
        let name = name.trim();
        if name.is_empty() || !self.is_regular_profile(&directory) {
            return Err(crate::edit::EditError("a known profile and a non-empty name are required".into()));
        }
        let op = Op::Put(Record::ProfileName {
            directory, value: ProfileName { name: name.into(), user_renamed: true },
        });
        self.apply(&op);
        Ok(op)
    }

    pub fn is_private(&self) -> bool { self.off_the_record }

    pub fn private(profile: Profile) -> Self {
        let mut workspace = Self { off_the_record: true, ..Self::default() };
        workspace.create_space("", "Private", "private").expect("private space");
        workspace.windows.clear();
        workspace.spaces[0].profile = profile;
        for op in workspace.register_profiles([workspace.spaces[0].profile.directory().into()]) { workspace.apply(&op); }
        workspace
    }

    pub fn children(&self, parent: &str) -> Vec<&Item> {
        #[cfg(any(test, feature = "test-counts"))]
        CHILDREN_SCANS.with(|scans| scans.set(scans.get() + 1));
        let mut children: Vec<_> = self
            .items
            .values()
            .filter(|item| item.membership.parent.as_deref() == Some(parent))
            .collect();
        Self::sort_children(&mut children);
        children
    }

    pub(crate) fn children_by_parent(&self) -> HashMap<&str, Vec<&Item>> {
        #[cfg(any(test, feature = "test-counts"))]
        CHILDREN_BY_PARENT_SCANS.with(|scans| scans.set(scans.get() + 1));
        let mut by_parent: HashMap<_, Vec<_>> = HashMap::new();
        for item in self.items.values() {
            if let Some(parent) = item.membership.parent.as_deref() {
                by_parent.entry(parent).or_default().push(item);
            }
        }
        for children in by_parent.values_mut() {
            Self::sort_children(children);
        }
        by_parent
    }

    // Ties fall back to the id, not to map order, so every device derives the same list.
    fn sort_children(children: &mut [&Item]) {
        children.sort_by(|a, b| {
            (&a.membership.order, &a.id).cmp(&(&b.membership.order, &b.id))
        });
    }

    pub fn outline(&self, container: &str) -> Vec<(usize, &Item)> {
        self.outline_entries(container).into_iter().filter(|(_, _, visible)| *visible)
            .map(|(depth, item, _)| (depth, item)).collect()
    }

    // The ids from the current row up to the container it sits in; empty when the row is in
    // another list, so only its own path survives a collapsed holder.
    fn holder_path(&self, container: &str, current: Option<&str>) -> std::collections::HashSet<Id> {
        let mut path = std::collections::HashSet::new();
        let mut id = current;
        for _ in 0..self.items.len() {
            let Some(item) = id.and_then(|id| self.items.get(id)) else { return std::collections::HashSet::new() };
            if item.membership.parent.as_deref() == Some(container) {
                path.insert(item.id.clone());
                return path;
            }
            if item.membership.parent.is_none() { return std::collections::HashSet::new(); }
            path.insert(item.id.clone());
            id = item.membership.parent.as_deref();
        }
        std::collections::HashSet::new()
    }

    // A space's pinned section, keyed by the space the record names; favourites have none.
    fn section_hidden(&self, container: &str) -> bool {
        self.spaces.iter().find(|space| space.pinned == container)
            .is_some_and(|space| self.section_collapsed.get(&space.id).copied().unwrap_or(false))
    }

    pub(crate) fn outline_entries(&self, container: &str) -> Vec<(usize, &Item, bool)> {
        SidebarTree::new(self).outline_entries(container)
    }

    pub(crate) fn has_open_tab(&self, parent: &str) -> bool {
        has_open_tab(parent, |id| self.children(id))
    }

    pub fn apply(&mut self, op: &Op) {
        match op {
            Op::Put(Record::KeyBinding { command, key }) => { self.key_binding_overrides.insert(command.clone(), key.clone()); },
            Op::Delete(Kind::KeyBinding, id) => { self.key_binding_overrides.remove(id); },
            Op::Put(Record::FolderState { item, collapsed }) => { self.folder_collapsed.insert(item.clone(), *collapsed); },
            Op::Delete(Kind::FolderState, id) => { self.folder_collapsed.remove(id); },
            Op::Put(Record::RepairedToday { item, at }) => { self.repaired_today.insert(item.clone(), *at); }
            Op::Delete(Kind::RepairedToday, id) => { self.repaired_today.remove(id); }
            Op::Put(Record::SectionState { space, collapsed }) => { self.section_collapsed.insert(space.clone(), *collapsed); },
            Op::Delete(Kind::SectionState, id) => { self.section_collapsed.remove(id); },
            Op::Put(Record::Settings(settings)) => { self.settings = settings.clone(); },
            // Like the routing default: a tombstone resets the workspace to the built-in
            // value, so a synced reset is a delete rather than a row restating the default.
            Op::Delete(Kind::Settings, _) => { self.settings = Settings::default(); },
            Op::Put(Record::LastSelected { item, at }) => { self.last_selected.insert(item.clone(), *at); },
            Op::Delete(Kind::LastSelected, id) => { self.last_selected.remove(id); },
            Op::Put(Record::ArchiveAfter { profile, value }) => { self.archive_after.insert(profile.clone(), *value); },
            Op::Delete(Kind::ArchiveAfter, id) => self.archive_after.retain(|p, _| &profile_id(p) != id),
            Op::Put(Record::Window(window)) => { let mut window = window.clone(); if self.is_private() { window.history.clear(); window.space_history.clear(); } self.windows.insert(window.id.clone(), window); },
            Op::Delete(Kind::Window, id) => { self.windows.remove(id); },
            Op::Put(Record::LastClosedWindow(frame)) => { self.last_closed_window_frame = Some(*frame); },
            Op::Delete(Kind::LastClosedWindow, _) => { self.last_closed_window_frame = None; },
            Op::Put(Record::LittleWindow(frame)) => { self.little_window_frame = Some(*frame); },
            Op::Delete(Kind::LittleWindow, _) => { self.little_window_frame = None; },
            Op::Put(Record::LittleWindowDevice(device)) => { self.little_window_device = device.clone(); },
            Op::Delete(Kind::LittleWindowDevice, _) => { self.little_window_device = LittleWindowDevice::default(); },
            Op::Put(Record::DownloadDevice(device)) => { self.download_device = device.clone(); },
            Op::Delete(Kind::DownloadDevice, _) => { self.download_device = DownloadDevice::default(); },
            Op::Put(Record::Space(space)) => {
                self.spaces.retain(|s| s.id != space.id);
                self.spaces.push(space.clone());
                self.spaces.sort_by(|a, b| (&a.order, &a.id).cmp(&(&b.order, &b.id)));
            }
            Op::Put(Record::Item(item)) => {
                self.items.insert(item.id.clone(), item.clone());
            }
            Op::Delete(Kind::Space, id) => self.spaces.retain(|s| &s.id != id),
            Op::Delete(Kind::Item, id) => {
                self.items.remove(id);
                self.repaired_today.remove(id);
            }
            Op::Put(Record::RoutingRule { order, rule }) => {
                self.routing_rules.insert(rule.id.clone(), crate::routing::StoredRule { order: order.clone(), rule: rule.clone() });
            },
            Op::Delete(Kind::RoutingRule, id) => { self.routing_rules.remove(id); },
            Op::Put(Record::RoutingDefault { destination }) => { self.routing_default = destination.clone(); },
            // Default records changed since the last sync: a tombstone resets ours to the
            // built-in default the same way rule deletes remove their rule.
            Op::Delete(Kind::RoutingDefault, _) => { self.routing_default = crate::routing::Destination::default(); },
            Op::Put(Record::HistoryPurge { id, profile, item, changed_at }) => { self.history_purges.insert(id.clone(), (profile.clone(), item.clone(), *changed_at)); },
            Op::Delete(Kind::HistoryPurge, id) => { self.history_purges.remove(id); },
            Op::Put(Record::HistoryProfile { item, profile }) => { self.history_profiles.insert(item.clone(), profile.clone()); },
            Op::Delete(Kind::HistoryProfile, id) => { self.history_profiles.remove(id); },
            Op::Put(Record::ProfileName { directory, value }) => { self.profile_names.insert(directory.clone(), value.clone()); },
            Op::Put(Record::ProfileDeletion { directory, state }) => { self.profile_deletions.insert(directory.clone(), state.clone()); },
            Op::Delete(Kind::ProfileDeletion, id) => { self.profile_deletions.remove(id); },
            Op::Put(Record::ProfileBinding { directory, profile_id }) => { self.profile_bindings.insert(directory.clone(), *profile_id); },
            Op::Delete(Kind::ProfileBinding, directory) => { self.profile_bindings.remove(directory); },
            Op::Put(Record::RetiredProfile(profile_id)) => { self.retired_profiles.insert(*profile_id); },
            Op::Delete(Kind::RetiredProfile, _) => {},
            Op::Delete(Kind::ProfileName, id) => { self.profile_names.remove(id); },
            Op::Put(Record::WebStoreExtensions { directory, extensions }) => {
                self.web_store_extensions.insert(directory.clone(), extensions.clone());
            },
            Op::Delete(Kind::WebStoreExtensions, id) => { self.web_store_extensions.remove(id); },
        }
    }

    pub fn to_ops(&self) -> Vec<Op> {
        let spaces = self.spaces.iter().map(|s| Record::Space(s.clone()));
        let items = self.items.values().map(|i| Record::Item(i.clone()));
        let rules = self.routing_rules.values().map(|s| Record::RoutingRule { order: s.order.clone(), rule: s.rule.clone() });
        // The built-in default is derived, never stored: records carry a change from it only
        // (Workspace::default().to_ops() stays empty).
        let default = (self.routing_default != crate::routing::Destination::default())
            .then(|| Record::RoutingDefault { destination: self.routing_default.clone() });
        let purges = self.history_purges.iter().map(|(id, (profile, item, changed_at))| Record::HistoryPurge { id: id.clone(), profile: profile.clone(), item: item.clone(), changed_at: *changed_at });
        let history_profiles = self.history_profiles.iter().map(|(item, profile)| Record::HistoryProfile { item: item.clone(), profile: profile.clone() });
        spaces.chain(items).chain(self.key_binding_overrides.iter().map(|(command, key)| Record::KeyBinding { command: command.clone(), key: key.clone() })).chain(self.folder_collapsed.iter().map(|(item, collapsed)| Record::FolderState { item: item.clone(), collapsed: *collapsed })).chain(self.section_collapsed.iter().map(|(space, collapsed)| Record::SectionState { space: space.clone(), collapsed: *collapsed })).chain((self.settings != Settings::default()).then(|| Record::Settings(self.settings.clone()))).chain(self.archive_after.iter().map(|(p, v)| Record::ArchiveAfter { profile: p.clone(), value: *v })).chain(self.last_selected.iter().map(|(item, at)| Record::LastSelected { item: item.clone(), at: *at })).chain(self.windows.values().cloned().map(Record::Window)).chain(self.last_closed_window_frame.map(Record::LastClosedWindow)).chain(self.little_window_frame.map(Record::LittleWindow)).chain((self.little_window_device != LittleWindowDevice::default()).then(|| Record::LittleWindowDevice(self.little_window_device.clone()))).chain((self.download_device != DownloadDevice::default()).then(|| Record::DownloadDevice(self.download_device.clone()))).chain(rules).chain(default.into_iter()).chain(purges).chain(history_profiles)
            .chain(self.profile_names.iter().map(|(directory, value)| Record::ProfileName {
                directory: directory.clone(), value: value.clone(),
            }))
            .chain(self.web_store_extensions.iter().map(|(directory, extensions)| Record::WebStoreExtensions {
                directory: directory.clone(), extensions: extensions.clone(),
            }))
            .chain(self.profile_deletions.iter().map(|(directory, state)| Record::ProfileDeletion {
                directory: directory.clone(), state: state.clone(),
            }))
            .chain(self.profile_bindings.iter().map(|(directory, profile_id)| Record::ProfileBinding {
                directory: directory.clone(), profile_id: *profile_id,
            }))
            .chain(self.retired_profiles.iter().copied().map(Record::RetiredProfile))
            .map(Op::Put).collect()
    }

    // Rules in the order matching reads them: by order key, ties by id, the same derived order
    // children() gives items, so the same records give every device the same rule order.
    pub fn routing(&self) -> crate::routing::Routing {
        use crate::routing::Destination;
        let deleted = |p: &Profile| self.profile_deletions.contains_key(p.directory())
            || self.logical_profile_id(p.directory()).is_some_and(|id| self.retired_profiles.contains(&id));
        let blocked = |d: &Destination| matches!(d, Destination::LittleWindow(p) if deleted(p));
        let mut rules: Vec<_> = self.routing_rules.values().filter(|s|
            !deleted(&s.rule.profile) && !blocked(&s.rule.destination)).collect();
        rules.sort_by(|a, b| (&a.order, &a.rule.id).cmp(&(&b.order, &b.rule.id)));
        let default = if blocked(&self.routing_default) {
            self.profile_deletions.values().find_map(ProfileDeletionState::fallback).map(|id| Destination::LittleWindow(Profile::from_directory(id)))
                .unwrap_or(Destination::Space(crate::routing::SpaceTarget::MostRecent))
        } else { self.routing_default.clone() };
        crate::routing::Routing {
            rules: rules.into_iter().map(|s| s.rule.clone()).collect(),
            default,
        }
    }

    // Recency reads the device's own selection record, never a synced time: derived from
    // the same records, every device reads the same order without the times moving.
    pub fn routing_spaces(&self) -> crate::routing::Spaces {
        use crate::routing::Spaces;
        let mut newest: HashMap<&Id, u64> = HashMap::new();
        for (id, at) in &self.last_selected {
            if let Some(space) = self.space_of(id) {
                let rank = newest.entry(&space.id).or_insert(0);
                *rank = (*rank).max(*at);
            }
        }
        let mut ranked: Vec<&Space> = self.spaces.iter().collect();
        ranked.sort_by_key(|space| std::cmp::Reverse(newest.get(&space.id).copied()));
        Spaces {
            entries: self.spaces.iter().map(|s| (s.id.clone(), s.profile.clone())).collect(),
            recency: ranked.into_iter().map(|s| s.id.clone()).collect(),
        }
    }

    pub fn space_of(&self, id: &str) -> Option<&Space> {
        let (root, _) = self.list_for(id)?;
        self.spaces.iter().find(|space| space.owns_root(root))
    }

    // The pane's "Deleted space" menus read the core's one answer, not a Swift-side compare.
    pub fn deleted_space_destinations(&self) -> Vec<crate::routing::DeletedDestination> {
        let mut gone = Vec::new();
        for rule in self.routing().rules {
            if let crate::routing::Destination::Space(crate::routing::SpaceTarget::Space(ref id)) = rule.destination {
                if !self.spaces.iter().any(|s| &s.id == id) {
                    gone.push(crate::routing::DeletedDestination { rule_id: Some(rule.id.clone()), space_id: id.clone() });
                }
            }
        }
        if let crate::routing::Destination::Space(crate::routing::SpaceTarget::Space(ref id)) = self.routing_default {
            if !self.spaces.iter().any(|s| &s.id == id) {
                gone.push(crate::routing::DeletedDestination { rule_id: None, space_id: id.clone() });
            }
        }
        gone
    }
}

impl Item {
    pub(crate) fn container(id: Id, changed_at: u64) -> Self {
        Self {
            id, profile_id: None, membership: Membership { parent: None, order: crate::order::key_between(None, None), hlc: Hlc::default(), previous_parent: None },
            title: None, kind: ItemKind::Container, lifecycle: Lifecycle::Open, lifecycle_changed_at: changed_at, archive: None,
        }
    }

    pub fn display_title(&self) -> &str {
        if let Some(title) = &self.title {
            return title;
        }
        match &self.kind {
            ItemKind::Tab { saved_title: Some(t), .. } => t,
            ItemKind::Tab { url, .. } => url,
            _ => "",
        }
    }
}

// Arc's four choices and default: https://resources.arc.net/hc/en-us/articles/19228855311127
// Option list: https://browserinc.notion.site/Archive-2813ff2c5e5f4ba8a71f07c39a4892f0
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveAfter { #[default] Hours12, Hours24, Days7, Days30 }
impl ArchiveAfter {
    pub fn millis(self) -> u64 { (match self { Self::Hours12 => 12, Self::Hours24 => 24, Self::Days7 => 168, Self::Days30 => 720 }) * 3_600_000 }
}

// The sideways scroll that pages spaces (D3, architecture §7): Natural is Arc's behaviour as
// built (the wheel cancels the system's natural-scrolling inversion, a trackpad gesture keeps
// its sign); Reversed turns the final paging direction around for every device. It is one
// setting, not one per input device.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpaceScrollDirection { #[default] Natural, Reversed }

// The window's theme (U27k, D5): System follows the Mac's appearance, Light and Dark force one
// for every window. A space's Look still colours only the sidebar; a Look whose mode is Auto
// follows the appearance this setting resolves to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme { #[default] System, Light, Dark }

// U27w W1: the eight per-permission defaults, one value each. Ask, Allow and Block are
// Chromium's three uniform values. Which of them a kind takes as a *default* differs, so
// `SiteDefaults::invalid` enforces the per-kind set at parse and at the FFI write: pop-ups and
// sound take no Ask (`content_settings_registry.cc:138,265` in Chromium 157) and the camera and
// microphone take no Allow as a default (`content_settings_info.cc:50-55`), while their site
// exceptions still do.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SitePermissionValue { #[default] Ask, Allow, Block }

impl std::fmt::Display for SitePermissionValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self { Self::Ask => "Ask", Self::Allow => "Allow", Self::Block => "Block" })
    }
}

// U27w W1: the Websites pane's defaults, one synced record. The names follow the pane's board
// order; the built-in values are the board's (Ask everywhere, pop-ups Block, sound Allow).
// Chromium's own default prefs are written from this record, never read back as a second source.
// A value a kind cannot take as a default is refused when the record is parsed and when the FFI
// writes it, so the pane and Chromium never disagree (no compatibility path).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SiteDefaults {
    pub camera: SitePermissionValue,
    pub microphone: SitePermissionValue,
    pub location: SitePermissionValue,
    pub notifications: SitePermissionValue,
    pub popups: SitePermissionValue,
    pub automatic_downloads: SitePermissionValue,
    pub sound: SitePermissionValue,
    pub auto_picture_in_picture: SitePermissionValue,
}

impl SiteDefaults {
    /// The eight kinds with the values Chromium accepts as a *default* for each: Camera and
    /// Microphone Ask/Block (Allow is refused for a media default), Pop-up windows and Sound
    /// Allow/Block (no Ask), and the rest all three.
    pub fn entries(&self) -> [(&'static str, SitePermissionValue); 8] {
        [("camera", self.camera), ("microphone", self.microphone), ("location", self.location),
            ("notifications", self.notifications), ("popups", self.popups),
            ("automatic_downloads", self.automatic_downloads), ("sound", self.sound), ("auto_picture_in_picture", self.auto_picture_in_picture)]
    }

    /// The first kind whose stored value Chromium would refuse as a default, with the value.
    pub fn invalid(&self) -> Option<(&'static str, SitePermissionValue)> {
        for (kind, value) in self.entries() {
            let accepted = match kind {
                "camera" | "microphone" => matches!(value, SitePermissionValue::Ask | SitePermissionValue::Block),
                "popups" | "sound" => matches!(value, SitePermissionValue::Allow | SitePermissionValue::Block),
                _ => true,
            };
            if !accepted { return Some((kind, value)); }
        }
        None
    }
}

impl Default for SiteDefaults {
    fn default() -> Self {
        Self { camera: SitePermissionValue::Ask, microphone: SitePermissionValue::Ask,
            location: SitePermissionValue::Ask, notifications: SitePermissionValue::Ask,
            popups: SitePermissionValue::Block, automatic_downloads: SitePermissionValue::Ask,
            sound: SitePermissionValue::Allow, auto_picture_in_picture: SitePermissionValue::Ask }
    }
}

impl<'de> Deserialize<'de> for SiteDefaults {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where D: serde::Deserializer<'de> {
        #[derive(Deserialize)]
        #[serde(default)]
        struct Fields {
            camera: SitePermissionValue,
            microphone: SitePermissionValue,
            location: SitePermissionValue,
            notifications: SitePermissionValue,
            popups: SitePermissionValue,
            automatic_downloads: SitePermissionValue,
            sound: SitePermissionValue,
            auto_picture_in_picture: SitePermissionValue,
        }
        impl Default for Fields {
            fn default() -> Self {
                let value = SiteDefaults::default();
                Self { camera: value.camera, microphone: value.microphone, location: value.location,
                    notifications: value.notifications, popups: value.popups,
                    automatic_downloads: value.automatic_downloads, sound: value.sound, auto_picture_in_picture: value.auto_picture_in_picture }
            }
        }
        let fields = Fields::deserialize(deserializer)?;
        let settings = SiteDefaults { camera: fields.camera, microphone: fields.microphone,
            location: fields.location, notifications: fields.notifications, popups: fields.popups,
            automatic_downloads: fields.automatic_downloads, sound: fields.sound, auto_picture_in_picture: fields.auto_picture_in_picture };
        if let Some((kind, value)) = settings.invalid() {
            return Err(serde::de::Error::custom(format!("{kind} cannot take {value} as a default")));
        }
        Ok(settings)
    }
}

// U27p P2: the Privacy pane's third-party cookie choice. Block writes Chromium's cookie-controls
// pref (CookieControlsMode::kBlockThirdParty); Allow writes kOff, which behaves as
// kIncognitoOnly since June 2025 (third-party cookies only in private windows).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThirdPartyCookies { #[default] Block, Allow }

// U27p P3: how long browsing history is kept. The engine's history expiry reads the workspace
// record instead of Chromium's fixed 90 days; Forever keeps every visit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HistoryRetention { Week, Month, ThreeMonths, #[default] Year, Forever }


// U27p P2/P3: the Privacy pane's one synced record — the third-party cookie choice, the Global
// Privacy Control signal and the history retention. The board's built-in values are Block, on and
// One year. One record, so a second Mac blocks, asks and keeps history the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrivacySettings {
    pub third_party_cookies: ThirdPartyCookies,
    pub global_privacy_control: bool,
    pub history_retention: HistoryRetention,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self { third_party_cookies: ThirdPartyCookies::Block, global_privacy_control: true,
            history_retention: HistoryRetention::Year }
    }
}

// P5b: what launching Ararat does with the windows it kept. Restore is the behaviour the app
// had before the setting existed and the board's default: the launch restores every kept
// Window record (P5c). NewWindow starts one fresh window on the newest kept record's space and
// discards the kept Window records, as closing each window did, so a later Restore finds
// nothing to bring back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartupBehavior { #[default] RestoreWindows, NewWindow }

// P5b: Settings › General's downloads rows — the folder Chromium saves to and whether it asks
// for each file. The values stay on this device (design's call, review 1 F3): the folder is an
// absolute path of one Mac, so a second Mac receiving it through the sync journal would save into
// a folder it may not have, and the ask switch is this Mac's own way of working. The record is the
// source for the engine, which pushes it into Chromium's prefs; an empty directory is Chromium's
// own default (the account's Downloads folder), which the pane shows as "Downloads". Like the
// Little Window's device record this one is new in this unit and always written whole, so it
// carries no serde defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadDevice {
    pub directory: String,
    pub ask_where_to_save: bool,
}

impl DownloadDevice {
    /// A directory the engine can be given: empty (Chromium's default) or an absolute path. A
    /// relative path names no folder a download can be saved in, so it never reaches a pref.
    pub fn invalid(&self) -> Option<&'static str> {
        (!self.directory.is_empty() && !self.directory.starts_with('/'))
            .then_some("a download folder must be an absolute path")
    }
}

// The workspace's own preferences, one synced record (D5). The built-in value is derived
// rather than stored: to_ops writes a record only for a change from it, so a workspace that
// never touched a setting emits nothing and a reset is a delete (like the routing default).
// U27d's Tooltips switch (D4) rides here too, on by default, so it travels with the workspace
// the way the New Tab row does. U27i's Little Window pair (D8) rides here as well: the Open-in
// destination and close-after are workspace preferences, while the frame and the global
// shortcut stay on the device (LittleWindowDevice). U27k's Theme is synced on purpose, so a
// second Mac shows the same theme. U27w's eight site defaults (W1) ride here too: one record,
// so a second Mac asks, allows and blocks the same eight kinds. U27p's privacy record (P2, P3)
// rides here as well: the cookie choice, the GPC signal and the history retention travel with
// the workspace. P5b's When Ararat opens rides here too: the choice is a preference of the
// person, not of the Mac the windows were kept on. P5b's downloads pair does not: it is a device
// record (DownloadDevice), because its folder is a path of this Mac.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub new_tab_row_shown: bool,
    pub space_scroll_direction: SpaceScrollDirection,
    pub tooltips_shown: bool,
    pub little_window_open_in: LittleWindowOpenIn,
    pub little_window_close_after: bool,
    pub theme: Theme,
    pub site_defaults: SiteDefaults,
    /// U27p: the Privacy pane's cookies, GPC and history retention.
    pub privacy: PrivacySettings,
    /// P5b: what the first window of a launch does (restore the kept windows or open a new one).
    pub startup: StartupBehavior,
    pub warn_before_quitting: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { new_tab_row_shown: true, space_scroll_direction: SpaceScrollDirection::Natural, tooltips_shown: true,
            little_window_open_in: LittleWindowOpenIn::MostRecent, little_window_close_after: true, theme: Theme::System,
            site_defaults: SiteDefaults::default(), privacy: PrivacySettings::default(),
            startup: StartupBehavior::RestoreWindows, warn_before_quitting: true }
    }
}

/// U27i D9: where the Little Window's "Open in" button sends the page: the most recent space of
/// the window's own profile, or one space by name. A named space of another profile, or one that
/// has since been deleted, reads as the most recent space when the Little Window applies it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LittleWindowOpenIn {
    #[default]
    MostRecent,
    Space(Id),
}

#[test]
fn classify_every_workspace_field_for_sync() {
    let Workspace {
        off_the_record: _,
        key_binding_overrides: _,
        folder_collapsed: _,
        section_collapsed: _,
        repaired_today: _,
        settings: _,
        archive_after: _,
        last_selected: _,
        windows: _,
        last_closed_window_frame: _,
        little_window_frame: _,
        little_window_device: _,
        download_device: _,
        history_purges: _,
        history_profiles: _,
        spaces: _,
        profile_names: _,
        profile_bindings: _,
        retired_profiles: _,
        web_store_extensions: _,
        profile_deletions: _,
        items: _,
        routing_rules: _,
        routing_default: _,
    } = Workspace::default();
}
