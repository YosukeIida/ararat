use super::records;
use super::{
    Result,
    catchup::continuity::{CachedMap, Directory, HeadCut, Map, Source, VerifyError, verify},
    crypto::{
        self, digest,
        item::{ItemHeader, ItemKeys, hash_value},
    },
    invalid,
    merge::{self, State},
    pins::{PinStorage, StatePin},
    roster::Roster,
    snapshot::state::*,
    transport::Client,
    wire::*,
};
use crate::model::Workspace;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};

pub(crate) type VerifiedMap = std::sync::Mutex<Option<std::sync::Arc<CachedMap>>>;

mod base;
mod open_page;
mod transitions;
pub use transitions::VerifiedRotation;
#[cfg(any(test, feature = "test-counts"))]
pub use transitions::RELEASED_ROTATION_CHECK;
use transitions::RotationDownload;
pub(crate) use poll::PollCache;
mod creator;
mod include;
mod damage;
pub use damage::LocalDamage;
mod join;
mod old_copy;
mod restored;
pub use old_copy::CopyReset;
pub use join::{JoinDownload, RecoveryCandidate};
pub use creator::Creator;
pub(super) use creator::creator_head;
mod journal;
use journal::{Change, Rows};
mod ack;
mod pace;
mod receive;
mod poll;
pub use poll::Receive;
#[cfg(feature = "test-counts")]
thread_local! {
    pub static UNCHANGED_RECEIVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static AFTER_PAGE_STAGE: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
    pub static FULL_RECEIVES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
mod reset;
mod retention;
pub(crate) mod rotation;
pub use rotation::{Cancellation, RecoveryPlan, RecoveryStep, Recovered, RotationBase, RotationPayload, RotationStatus, RotationStep};
mod send;
pub(super) use send::{import_conflict, initial_folder_size};
pub use pace::{Limit, SendStatus};
use reset::{Contacts, Recovery};
pub use reset::{Contact, Notice, RestoreLoss, Review, StopReason};
pub use retention::ArchiveRetention;

#[derive(Debug, PartialEq, Eq)]
pub enum AckError {
    Conflict,
    Wait(u64),
    Failed(super::Error),
}

impl From<super::Error> for AckError {
    fn from(error: super::Error) -> Self {
        Self::Failed(error)
    }
}

pub type AckResult = std::result::Result<(), AckError>;

#[derive(Debug)]
pub struct Poll {
    pub sync: Result<Progress>,
    pub ack: Option<AckResult>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    Current,
    Wait(u64),
    NewBase,
    ResetRoster,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Plan {
    Open,
    Packed,
    Oversized,
    Dependent,
    Validation,
    Archive,
}

impl Plan {
    fn sendable(&self) -> bool {
        matches!(self, Self::Open | Self::Packed | Self::Archive)
    }

    fn held(&self) -> Option<Limit> {
        match self {
            Self::Oversized => Some(Limit::Oversized),
            Self::Validation => Some(Limit::Validation),
            Self::Packed | Self::Open | Self::Dependent | Self::Archive => None,
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Action {
    Capture {
        reading: Option<super::clock::Reading>,
        archived: BTreeSet<String>,
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        restored: BTreeSet<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        imported_at: Option<u64>,
    },
    Edit,
    Clear,
    Expire(u64),
    ConfirmedClear,
    EmptySplits,
}

impl Action {
    fn clear(&self) -> bool {
        matches!(self, Self::Clear | Self::ConfirmedClear)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(any(test, feature = "test-counts"), derive(PartialEq))]
struct Intent {
    edits: BTreeMap<Group, BTreeSet<usize>>,
    history: BTreeMap<Key, Vec<(Vec<u8>, Vec<Group>)>>,
    plan: Plan,
    id: Group,
    ops: Vec<Operation>,
    before: Vec<Option<Vec<u8>>>,
    references: Vec<Key>,
    local: BTreeMap<Key, Option<Vec<u8>>>,
    action: Action,
    #[serde(skip)]
    expires: u64,
}

impl Intent {
    fn check_splits(&self) -> bool {
        self.action.clear() || matches!(self.action, Action::EmptySplits)
            || matches!(self.action, Action::Edit) && self.ops.iter().any(|op| op.verb == Verb::Delete && op.key.kind == "item")
    }

    fn restored(&self) -> impl Iterator<Item = &Key> {
        self.ops.iter().zip(&self.before)
            .filter(|(op, before)| op.verb == Verb::Restore || op.verb == Verb::Create && before.is_some())
            .map(|(op, _)| &op.key)
    }

    fn copy_local(&mut self, source: &Intent, key: &Key) {
        if let Some(body) = source.local.get(key) {
            self.local.insert(key.clone(), body.clone());
        } else {
            self.local.remove(key);
        }
    }

    fn inherit_edits(&mut self, source: &Self, old: usize, new: usize) {
        let key = &source.ops[old].key;
        self.copy_local(source, key);
        if let Some(history) = source.history.get(key) {
            self.history.insert(key.clone(), history.clone());
        }
        for (&id, indices) in &source.edits {
            if indices.contains(&old) {
                self.edits.entry(id).or_default().insert(new);
            }
        }
    }

    fn remove_op(&mut self, i: usize) {
        let key = self.ops.remove(i).key;
        self.history.remove(&key);
        self.local.remove(&key);
        self.before.remove(i);
        self.edits.retain(|_, indices| {
            indices.remove(&i);
            let later = indices.split_off(&i);
            indices.extend(later.into_iter().map(|j| j - 1));
            !indices.is_empty()
        });
    }
}

const RESTORED: &[u8] = b"0";

fn restores_tab(op: &Operation, before: &Option<Vec<u8>>) -> bool {
    op.key.kind == "last_selected" && op.body.is_some() && before.as_deref() == Some(RESTORED)
}

#[derive(Serialize, Deserialize)]
struct Image {
    pin: StatePin,
    #[serde(default)]
    replaced_by: Option<Device>,
    #[serde(default)]
    removed: bool,
    #[serde(default)]
    inherited_ack: Vec<(Device, Group)>,
    ack_limit: u64,
    contact: Contacts,
    recovery: Recovery,
    notices: Vec<Notice>,
    #[serde(rename = "open_pages", default, skip_serializing_if = "Option::is_none")]
    removed_pages: Option<BTreeMap<String, Vec<String>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page_notice_start: Option<usize>,
    #[serde(default)]
    restore_offset: u64,
    #[serde(default)]
    review_generation: Option<u64>,
    #[serde(default)]
    rotation_review: Option<Digest>,
    directory: Directory,
    #[serde(skip)]
    map: Map,
    state: State,
    #[serde(skip)]
    queue: VecDeque<Intent>,
    attempt: Option<Vec<u8>>,
    receipt: Option<(u64, Digest)>,
    #[serde(default)]
    handoff: Option<(crypto::HandoffScope, Digest, Vec<u8>)>,
    #[serde(default)]
    rotation_install: Option<(Digest, Option<Digest>)>,
    imported: i64,
    expiry_retry: u64,
}

pub type WorkspaceInstall<'a> = Box<dyn FnOnce(&mut dyn FnMut(Workspace)) -> Result<()> + 'a>;
type WithWorkspace = dyn Fn(WorkspaceInstall<'_>) -> Result<()> + Send + Sync;

#[derive(Default)]
pub(crate) struct ReplicaRuntime {
    pub(crate) verified: std::sync::Arc<VerifiedMap>,
    retirement: std::sync::Mutex<Option<creator::Retirement>>,
    install: Option<Box<WithWorkspace>>,
}

impl crate::storage::Store {
    pub fn set_workspace_install(&mut self, install: impl Fn(WorkspaceInstall<'_>) -> Result<()> + Send + Sync + 'static) {
        self.replica.install = Some(Box::new(install));
    }
}

fn with_workspace(
    runtime: Option<&ReplicaRuntime>,
    run: impl FnOnce(Option<&mut dyn FnMut(Workspace)>) -> Result<()>,
) -> Result<()> {
    match runtime.and_then(|r| r.install.as_ref()) {
        Some(install) => install(Box::new(|publish| run(Some(publish)))),
        None => run(None),
    }
}

pub(super) type ReceivedReferences = Option<(std::sync::Weak<BTreeMap<Key, merge::Entry>>, merge::References)>;

pub struct Replica<'a> {
    db: &'a Connection,
    pins: &'a dyn PinStorage,
    runtime: Option<&'a ReplicaRuntime>,
    anchor: Option<Vec<u8>>,
    saved_notice_count: usize,
    image: Image,
    cache: CachedMap,
    rows: Rows,
    received_references: ReceivedReferences,
    hint: u64,
    reset_roster: Option<Roster>,
    #[cfg(test)]
    local_time: Option<(u64, super::clock::Reading)>,
    admission: Option<Vec<u8>>,
    rotation_download: RotationDownload,
    first_page: Option<(u64, Result<Reply>)>,
    plan_send: bool,
    checked_copy: bool,
    next_send: Option<u64>,
}
fn roster_transition_error(error: VerifyError) -> super::Error {
    match error {
        VerifyError::InvalidProof(cause) if cause.0 == "Invalid sync signature" => cause,
        _ => invalid("Invalid roster transition"),
    }
}

fn pack(v: &impl Serialize) -> Result<Vec<u8>> {
    let mut raw = vec![];
    ciborium::into_writer(v, &mut raw).map_err(|_| invalid("Cannot encode sync state"))?;
    Ok(raw)
}
fn invalid_saved_state() -> super::Error {
    invalid("Invalid saved sync state")
}
fn unpack<T: serde::de::DeserializeOwned>(raw: &[u8]) -> Result<T> {
    ciborium::from_reader(raw).map_err(|_| invalid_saved_state())
}

pub(crate) fn installed(db: &Connection) -> Result<bool> {
    Ok(db.table_exists(None, "sync_replica")?
        && db.query_row("SELECT EXISTS(SELECT 1 FROM sync_replica)", [], |r| r.get::<_, bool>(0))?)
}

fn schema(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS sync_replica(
 slot INTEGER PRIMARY KEY, image BLOB NOT NULL, anchor BLOB NOT NULL, prior BLOB);
 CREATE TABLE IF NOT EXISTS sync_rows(k BLOB PRIMARY KEY, v BLOB NOT NULL) WITHOUT ROWID;
 CREATE TABLE IF NOT EXISTS sync_restored_copy(slot INTEGER PRIMARY KEY, device BLOB NOT NULL, proof BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_retirement(slot INTEGER PRIMARY KEY, device BLOB NOT NULL, proof BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_removals(slot INTEGER PRIMARY KEY, count INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_rotation_notice(device BLOB PRIMARY KEY, hash BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_rotation(slot INTEGER PRIMARY KEY, data BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_pages(slot INTEGER PRIMARY KEY, data BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS sync_pace(slot INTEGER PRIMARY KEY, retry INTEGER NOT NULL, times BLOB NOT NULL,reservation BLOB,ack_retry INTEGER NOT NULL DEFAULT 0, schedule BLOB, stale INTEGER NOT NULL DEFAULT 0, daily TEXT);")?;
    Ok(())
}
fn pending_keys(tx: &Connection, image: &Image, incoming: &[(i64, Intent)]) -> Result<(BTreeSet<Key>, BTreeSet<Key>)> {
    let mut pending: BTreeSet<_> = image
        .queue
        .iter()
        .chain(incoming.iter().map(|(_, i)| i))
        .filter(|i| !matches!(i.action, Action::Clear | Action::ConfirmedClear | Action::Expire(_) | Action::EmptySplits))
        .flat_map(|i| &i.ops)
        .map(|op| op.key.clone())
        .collect();
    let private = super::store::local_keys(tx)?;
    pending.extend(private.iter().cloned());
    Ok((pending, private))
}

fn item_body(key: &Key, raw: Option<&[u8]>) -> Result<Option<records::ItemBody>> {
    if key.kind == "item"
        && let Some(raw) = raw
        && let Some(records::Body::Item(item)) = records::parse(key, raw)?
    {
        return Ok(Some(item));
    }
    Ok(None)
}

impl Image {
    fn move_new_panes(&self, local: &Workspace, view: &mut Workspace, incoming: &[(i64, Intent)]) -> Result<Vec<crate::model::Op>> {
        use crate::model::{ItemKind, Op, Record};
        use records::ItemState;

        let mut edits = BTreeMap::new();
        for intent in self.queue.iter().chain(incoming.iter().map(|(_, intent)| intent)) {
            if intent.plan == Plan::Archive || !matches!(intent.action, Action::Edit | Action::Capture { .. }) { continue; }
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                if op.key.kind == "item" {
                    edits.entry(&op.key).or_insert((before, op)).1 = op;
                }
            }
        }
        let mut moved = Vec::new();
        let state = |key: &Key, raw: Option<&[u8]>| -> Result<_> { Ok(item_body(key, raw)?.map(|i| i.state)) };
        'pane: for (key, (before, last)) in &edits {
            if before.is_some() || self.state.winning().contains_key(key) || local.is_archived(&key.id) { continue; }
            let Some(tab) = item_body(key, last.body.as_deref())? else { continue };
            if !matches!(tab.kind, records::ItemBodyKind::Tab { .. }) || tab.state != ItemState::Live { continue; }
            let Some(space) = view.space_of(&key.id) else { continue };
            let mut archived = false;
            for split in view.ancestors(&key.id).skip(1).take_while(|i| matches!(i.kind, ItemKind::Split { .. })) {
                let parent = Key::v1("item", &split.id);
                if let Some((before, last)) = edits.get(&parent)
                    && state(&parent, before.as_deref())? != state(&parent, last.body.as_deref())?
                {
                    continue 'pane;
                }
                if let Some(entry) = self.state.winning().get(&parent) {
                    archived |= state(&parent, entry.operation.body.as_deref())? == Some(ItemState::Archived);
                }
            }
            if archived {
                let today = space.today.clone();
                let Some(item) = view.items.get_mut(&key.id) else { continue };
                item.membership.previous_parent = item.membership.parent.replace(today);
                moved.push(Op::Put(Record::Item(item.clone())));
            }
        }
        Ok(moved)
    }

    fn repair_pending(
        &self, view: &mut Workspace, incoming: &[(i64, Intent)], mut reattach: BTreeSet<Key>,
    ) -> Result<Vec<crate::model::Op>> {
        let mut deleting = BTreeSet::new();
        let mut moves = BTreeMap::new();
        let mut order = 0;
        for intent in self.queue.iter().chain(incoming.iter().map(|(_, intent)| intent)) {
            if intent.plan == Plan::Archive || !matches!(intent.action, Action::Edit | Action::Capture { .. }) { continue; }
            for (op, before) in intent.ops.iter().zip(&intent.before) {
                if op.key.kind != "item" { continue; }
                if op.verb == Verb::Delete {
                    deleting.insert(&op.key.id);
                    continue;
                }
                let Some(parent) = view.items.get(&op.key.id).and_then(|item| item.membership.parent.as_ref()) else { continue };
                if let Some(next) = item_body(&op.key, op.body.as_deref())?
                    && next.membership.parent.as_ref() == Some(parent)
                    && item_body(&op.key, before.as_deref())?.and_then(|old| old.membership.parent) != next.membership.parent
                {
                    if view.items.contains_key(parent) {
                        order += 1;
                        moves.insert(op.key.id.clone(), order);
                    } else if self.state.winning().get(&Key::v1("item", parent)).is_some_and(|e| e.operation.verb == Verb::Delete) {
                        reattach.insert(op.key.clone());
                    }
                }
            }
        }
        if !deleting.is_empty() {
            for item in view.items.values() {
                if item.membership.parent.as_ref().is_some_and(|id| deleting.contains(id))
                    && !view.is_archived(&item.id)
                {
                    reattach.insert(Key::v1("item", &item.id));
                }
            }
        }
        self.state.repair_replica(view, &reattach, &moves)
    }
}

fn reflected_ops(image: &Image, local: &Workspace, pending: &BTreeSet<Key>, refresh: &journal::Refresh) -> Result<Vec<crate::model::Op>> {
    let changed = match refresh {
        journal::Refresh::Keys(keys) => Some(keys),
        _ => None,
    };
    let mut ops = image
        .state
        .materialization_of(local, local, pending, changed, true)?;
    if let Some(keys) = changed {
        let winning = image.state.winning();
        let spaces = local.spaces.iter().map(|s| (Key::v1("space", &s.id), &s.profile));
        let rules = local.routing_rules.values().map(|r| (Key::v1("routing_rule", &r.rule.id), &r.rule.profile));
        for (key, profile) in spaces.chain(rules) {
            if keys.contains(&key) && !pending.contains(&key) && !winning.contains_key(&key)
                && let Some(owner) = local.logical_profile_id(profile.directory())
                && winning.contains_key(&Key::v1("profile_deletion", &hex(&owner.0)))
            {
                ops.extend(records::deletion(local, &key));
            }
        }
    }
    if matches!(refresh, journal::Refresh::Reset) {
        let winning = image.state.winning();
        for key in records::project(local)?.keys() {
            if !winning.contains_key(key) && !pending.contains(key) {
                ops.extend(records::deletion(local, key));
            }
        }
    }
    Ok(ops)
}

fn keep_private_widths(local: &Workspace, workspace: &mut Workspace, private: &BTreeSet<Key>, ops: &mut [crate::model::Op]) {
    use crate::model::{ItemKind, Op, Record};
    for op in ops {
        let Op::Put(Record::Item(item)) = op else { continue };
        let ItemKind::Split { width_factors, .. } = &mut item.kind else { continue };
        let Some(old) = local.split_factors(&item.id) else { continue };
        let kept: BTreeMap<_, _> = old.into_iter().filter(|(id, _)| private.contains(&Key::v1("item", id))).collect();
        if kept.is_empty() { continue; }
        let Some(mut panes) = workspace.split_factors(&item.id) else { continue };
        let remaining = 1.0 - kept.values().sum::<f64>();
        let shared: f64 = panes.iter().filter(|(id, _)| !kept.contains_key(id)).map(|(_, width)| width).sum();
        if remaining <= 0.0 && shared > 0.0 { continue; }
        for (id, width) in &mut panes {
            *width = kept.get(id).copied().unwrap_or_else(|| (*width / shared * remaining).max(f64::MIN_POSITIVE));
        }
        width_factors.retain(|(id, _)| !panes.iter().any(|(pane, _)| pane == id));
        width_factors.extend(panes);
        workspace.apply(op);
    }
}

fn save_profile_removals(tx: &Transaction<'_>, before: &Workspace, after: &Workspace, private: &BTreeSet<Key>) -> Result<()> {
    let retired = |profile: &crate::model::Profile| {
        before.logical_profile_id(profile.directory()).is_some_and(|id| after.retired_profiles.contains(&id))
    };
    let save = |message: String| tx.execute("INSERT INTO sync_profile_removals(message) VALUES(?1)", [message]);
    for space in &before.spaces {
        if !retired(&space.profile) { continue; }
        if !after.spaces.iter().any(|s| s.id == space.id) {
            save(format!("The Space “{}” was removed. Its tabs are in Archive.", space.title))?;
        } else if private.contains(&Key::v1("space", &space.id)) && !before.deleted_elsewhere(space.profile.directory()) {
            let count = before.items.values().filter(|item|
                matches!(item.kind, crate::model::ItemKind::Tab { .. })
                    && !before.is_archived(&item.id) && after.is_archived(&item.id)
                    && before.space_of(&item.id).is_some_and(|s| s.id == space.id)
            ).count();
            if count > 0 {
                let tabs = if count == 1 { "tab" } else { "tabs" };
                save(format!("{count} {tabs} from “{}” moved to Archive.", space.title))?;
            }
        }
    }
    for (id, stored) in &before.routing_rules {
        let rule = &stored.rule;
        let lost = match after.routing_rules.get(id) {
            Some(next) => next.rule.profile == rule.profile && retired(&rule.profile),
            None => retired(&rule.profile) || rule.destination.little_window_profile().is_some_and(retired),
        };
        if !lost || before.deleted_elsewhere(rule.profile.directory()) {
            continue;
        }
        let conditions = rule.conditions.iter().map(|condition| {
            let style = match condition.style {
                crate::routing::MatchStyle::Contains => "Contains",
                crate::routing::MatchStyle::Equals => "Is equal to",
            };
            format!("{style} “{}”", condition.text)
        }).collect::<Vec<_>>().join(" or ");
        save(format!("Route removed: {conditions}."))?;
    }
    Ok(())
}

pub(crate) fn resume_installation(db: &Connection, pins: &dyn PinStorage) -> Result<()> {
    if !db.table_exists(None, "sync_replica")? { return Ok(()); }
    let tx = db.unchecked_transaction()?;
    let Some((raw, anchor, prior, previous)) = tx.query_row(
        "SELECT image, anchor, prior, (SELECT anchor FROM sync_replica WHERE slot=0)
         FROM sync_replica WHERE slot=1", [],
        |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, Vec<u8>>(1)?, r.get(2)?, r.get::<_, Option<Vec<u8>>>(3)?)),
    ).optional()? else { return Ok(()) };
    let Ok((image, _, refresh, _)) = Image::load(&tx, &raw, &anchor, None) else { return Ok(()) };
    let device = image.pin.stored.local;
    if let Some(previous) = previous {
        let (_, old, _): (Digest, super::pins::StoredPin, Option<Value>) = unpack(&previous)?;
        if old.local == device { return Ok(()); }
    }
    let saved = pins.read()?;
    if saved.as_ref() != Some(&anchor) {
        if saved != prior { return Ok(()); }
        if saved.is_none() && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_pair_anchor WHERE device=?1)", [device], |r| r.get::<_, bool>(0),
        )? { return Ok(()); }
    }
    tx.commit()?;
    activate(db, pins, &image, &anchor, &prior, &refresh, None)
}

fn activate(
    db: &Connection,
    pins: &dyn PinStorage,
    image: &Image,
    anchor: &[u8],
    prior: &Option<Vec<u8>>,
    refresh: &journal::Refresh,
    runtime: Option<&ReplicaRuntime>,
) -> Result<()> {
    let runtime = runtime.filter(|_| !matches!(refresh, journal::Refresh::None));
    with_workspace(runtime, |publish| activate_locked(db, pins, image, anchor, prior, refresh, publish))
}

fn activate_locked(
    db: &Connection, pins: &dyn PinStorage, image: &Image, anchor: &[u8], prior: &Option<Vec<u8>>,
    refresh: &journal::Refresh, publish: Option<&mut dyn FnMut(Workspace)>,
) -> Result<()> {
    let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
    let staged: Vec<u8> =
        tx.query_row("SELECT anchor FROM sync_replica WHERE slot=1", [], |r| {
            r.get(0)
        })?;
    if staged != anchor {
        return Err(invalid("Stale sync journal"));
    }
    if tx.table_exists(None, "records")? {
        if prior.is_none() {
            tx.execute("DELETE FROM legacy_sync_notice", [])?;
        }
        tx.execute(
            "DELETE FROM sync_outbox WHERE status='state' AND ordinal<=?1",
            [image.imported],
        )?;
        if !matches!(refresh, journal::Refresh::None) {
            let incoming = match captured(&tx, image.imported) {
                Err(error) if error == invalid_saved_state() => return Err(super::Error::unreadable_sync()),
                result => result?,
            };
            let (mut pending, private) = pending_keys(&tx, image, &incoming)?;
            let mut collected = BTreeSet::new();
            for (id, windows) in image.removed_pages.iter().flatten() {
                if windows.is_empty() { collected.insert(id.clone()); }
                else { pending.remove(&Key::v1("item", id)); }
            }
            let mut local = crate::storage::load(&tx)?;
            let (missing, existing) = super::store::sync_profiles(&image.state, &local, &pending)?;
            if !missing.is_empty() || !existing.is_empty() {
                let names = pins.allocate_profiles(
                    missing.len() as u64, super::store::registered_directories(&local), existing,
                )?;
                if names.len() != missing.len() {
                    return Err(invalid("Could not prepare every new profile"));
                }
                let directories = missing.into_iter().zip(names).collect();
                super::store::bind_directories(&tx, &directories, &mut local)?;
            }
            let relay_now = retention::relay_millis(pins);
            let mut ops = reflected_ops(image, &local, &pending, refresh)?;
            image.state.skip_future_activity(&mut ops, relay_now)?;
            let mut workspace = local.clone();
            for op in &ops {
                workspace.apply(op);
            }
            if !private.is_empty() {
                keep_private_widths(&local, &mut workspace, &private, &mut ops);
            }
            crate::storage::write_ops(&tx, &ops, false)?;
            let mut repairs = image.move_new_panes(&local, &mut workspace, &incoming)?;
            if !repairs.is_empty() {
                super::store::write(&tx, &repairs, Some(pins))?;
            }
            let open = private.iter().filter(|key| !local.is_archived(&key.id)).cloned().collect();
            repairs.extend(image.repair_pending(&mut workspace, &incoming, open)?);
            save_profile_removals(&tx, &local, &workspace, &private)?;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default().as_millis() as u64;
            let protected = workspace.protect_repaired_today(&repairs, relay_now);
            repairs.extend(protected);
            crate::storage::write_ops(&tx, &repairs, false)?;
            super::store::cleanup_item_state_after_merge(&tx, &local, &image.state, &pending, collected, &mut workspace)?;
            if let Some(pages) = &image.removed_pages && image.page_notice_start.is_some() {
                let edits = image.keep_open_pages(pages, &local, &mut workspace, now)?;
                if !edits.is_empty() {
                    super::store::write(&tx, &edits, Some(pins))?;
                }
            }
        }
    }
    let saved = pins.read()?;
    if saved.as_deref() != Some(anchor) {
        if saved != *prior {
            return Err(crate::sync::Error::restored_writer());
        }
        pins.compare_and_set(prior.as_deref(), &anchor)?;
    }
    tx.execute(
        "UPDATE OR REPLACE sync_replica SET slot=0,prior=NULL WHERE slot=1",
        [],
    )?;
    if prior.is_none() {
        tx.execute("DELETE FROM sync_pace", [])?;
    }
    if prior.is_none() || matches!(refresh, journal::Refresh::Reset) {
        tx.execute("DELETE FROM sync_pages", [])?;
    } else if !matches!(refresh, journal::Refresh::None) {
        tx.execute("DELETE FROM sync_pages WHERE NOT EXISTS (SELECT 1 FROM sync_pages WHERE slot=-1)", [])?;
    }
    let current = publish.as_ref().map(|_| crate::storage::load(&tx)).transpose()?;
    tx.commit()?;
    if let (Some(publish), Some(current)) = (publish, current) {
        publish(current);
    }
    Ok(())
}
impl Image {
    fn import_pending(&mut self, db: &Connection) -> Result<()> {
        for (ordinal, intent) in captured(db, self.imported)? {
            self.imported = ordinal;
            self.queue.push_back(intent);
        }
        self.exclude_clear(&BTreeSet::new())
    }

    fn exclude_clear(&mut self, foreign: &BTreeSet<String>) -> Result<()> {
        let mut restored = foreign.clone();
        let signed = usize::from(self.attempt.is_some() || self.receipt.is_some());
        for intent in self.queue.iter_mut().skip(signed).rev() {
            if let Action::Capture { restored: ids, .. } = &intent.action {
                restored.extend(ids.iter().cloned());
            }
            if matches!(intent.action, Action::Clear) {
                intent.ops.clear();
                continue;
            }
            if !intent.action.clear() || restored.is_empty() { continue; }
            let count = intent.ops.len();
            for i in (0..count).rev() {
                if restored.contains(&intent.ops[i].key.id) { intent.remove_op(i); }
            }
            if intent.ops.len() != count {
                intent.id = crypto::random()?;
                intent.expires = 0;
            }
        }
        self.queue.retain(|i| !i.action.clear() || !i.ops.is_empty());
        Ok(())
    }
    fn waiting_clear(&self) -> HashSet<String> {
        self.queue.iter().filter(|intent| intent.action.clear())
            .flat_map(|intent| intent.ops.iter().map(|op| op.key.id.clone())).collect()
    }

    fn pending(&self) -> usize {
        self.queue.iter().flat_map(|i| i.edits.keys()).collect::<BTreeSet<_>>().len()
    }

    fn pending_except_visits(&self) -> usize {
        self.queue.iter().flat_map(|intent| {
            intent.edits.iter().filter(|(_, indices)| {
                indices.iter().any(|&i| intent.ops.get(i).is_none_or(|op| op.key.kind != "last_selected"))
            }).map(|(id, _)| id)
        }).collect::<BTreeSet<_>>().len()
    }

    fn pending_counts(&self) -> PendingCounts {
        let mut queued = self.queue.iter();
        let signed = self.attempt.as_ref().and_then(|_| queued.next());
        let mut edits: BTreeSet<&Group> = BTreeSet::new();
        let mut items: HashSet<&String> = HashSet::new();
        for intent in queued {
            edits.extend(intent.edits.keys());
            if intent.sendable_edit() {
                items.extend(intent.ops.iter().filter(|op| op.key.kind == "item").map(|op| &op.key.id));
            }
        }
        let unsent = edits.len();
        if let Some(intent) = signed {
            edits.extend(intent.edits.keys());
        }
        PendingCounts {
            replacement_edits: self.pending_except_visits() as u64,
            edits: edits.len() as u64,
            sealed: (edits.len() - unsent) as u64,
            items: items.len() as u64,
        }
    }

    fn queue_clear(&mut self, ids: &[String], view: &Workspace) -> Result<()> {
        let mut seen = self.waiting_clear();
        let mut ops: Vec<_> = ids
            .iter()
            .filter(|id| seen.insert((*id).clone()))
            .map(|id| Operation {
                key: Key::v1("item", id),
                verb: Verb::Delete,
                body: None,
            })
            .collect();
        ops.sort_by_cached_key(|op| std::cmp::Reverse(view.ancestors(&op.key.id).count()));
        let edit = crypto::random()?;
        for chunk in ops.chunks(64) {
            self.queue.push_back(Intent {
                history: BTreeMap::new(),
                edits: BTreeMap::from([(edit, (0..chunk.len()).collect())]),
                plan: Plan::Open,
                id: crypto::random()?,
                before: vec![None; chunk.len()],
                ops: chunk.to_vec(),
                references: vec![],
                action: Action::ConfirmedClear,
                local: BTreeMap::new(),
                expires: 0,
            });
        }
        Ok(())
    }
    fn load(db: &Connection, raw: &[u8], anchor: &[u8], verified: Option<&VerifiedMap>) -> Result<(Self, Rows, journal::Refresh, CachedMap)> {
        let (image, rows, refresh) = Rows::load(db, raw)?;
        if image.anchor(raw)? != anchor {
            return Err(invalid("Damaged sync journal"));
        }
        let cache = image.cache(verified)?;
        Ok((image, rows, refresh, cache))
    }
    fn anchor(&self, raw: &[u8]) -> Result<Vec<u8>> {
        let attempt = self
            .attempt
            .as_ref()
            .map(|body| -> Result<_> {
                let value = decode(body, LOG_LIMIT)?;
                let [proof, _] = tuple(&value)?;
                let [signed, _] = tuple(proof)?;
                let [batch, signature] = tuple(signed)?;
                Ok(array([
                    bytes(request_digest(body)?),
                    tuple::<6>(batch)?[0].clone(),
                    signature.clone(),
                ]))
            })
            .transpose()?;
        pack(&(digest(raw), &self.pin.stored, attempt))
    }
    fn revision(&self) -> Result<u64> {
        Ok(self.pin.manifest()?.revision)
    }
    fn cache(&self, verified: Option<&VerifiedMap>) -> Result<CachedMap> {
        let target = HeadCut {
            revision: self.revision()?,
            hash: self.pin.hash(),
            floor: self.pin.floor,
        };
        let prior = verified.and_then(|slot| slot.lock().unwrap().clone())
            .filter(|cache| cache.matches(&self.map));
        let source = match prior.as_deref() {
            Some(cache) => Source::Cached(cache),
            None => Source::Pinned(self.map.clone()),
        };
        let candidate = verify(&self.pin, &self.directory, source, &[], target)
            .map_err(|_| invalid("Invalid verified cache"))?;
        if prior.is_none() && let Some(slot) = verified {
            *slot.lock().unwrap() = Some(std::sync::Arc::new(candidate.cache.clone()));
        }
        Ok(candidate.cache)
    }
}
impl<'a> Replica<'a> {
    pub fn install(
        db: &'a Connection,
        pins: &'a dyn PinStorage,
        pin: StatePin,
        directory: Directory,
        map: Map,
        state: State,
    ) -> Result<()> {
        Self::new_install(db, pins, pin, directory, map, state, None)?.persist(Change::Install)
    }

    fn new_install(
        db: &'a Connection,
        pins: &'a dyn PinStorage,
        pin: StatePin,
        directory: Directory,
        map: Map,
        state: State,
        runtime: Option<&'a ReplicaRuntime>,
    ) -> Result<Self> {
        schema(db)?;
        let image = Image {
            contact: Contacts::default(),
            recovery: Recovery::Normal,
            notices: vec![],
            removed_pages: None,
            page_notice_start: None,
            restore_offset: 0,
            review_generation: None,
            rotation_review: None,
            replaced_by: None,
            removed: false,
            inherited_ack: vec![],
            ack_limit: pin.manifest()?.revision,
            pin,
            directory,
            map,
            state,
            queue: VecDeque::new(),
            attempt: None,
            receipt: None,
            handoff: None,
            rotation_install: None,
            imported: 0,
            expiry_retry: 0,
        };
        let cache = image.cache(None)?;
        Ok(Self {
            db,
            pins,
            runtime,
            anchor: None,
            saved_notice_count: image.notices.len(),
            image,
            cache,
            rows: Rows::default(),
            received_references: None,
            hint: 0,
            reset_roster: None,
            #[cfg(test)]
            local_time: None,
            admission: None,
            rotation_download: Default::default(),
            first_page: None,
            plan_send: false,
            checked_copy: false,
            next_send: None,
        })
    }
    pub fn open(db: &'a Connection, pins: &'a dyn PinStorage) -> Result<Self> {
        Self::load_writer(db, pins, false, None)
    }

    pub(crate) fn load_writer(db: &'a Connection, pins: &'a dyn PinStorage, restoring: bool, runtime: Option<&'a ReplicaRuntime>) -> Result<Self> {
        schema(db)?;
        let tx = db.unchecked_transaction()?;
        let (slot, raw, anchor, prior): (i64, Vec<u8>, Vec<u8>, Option<Vec<u8>>) = tx.query_row(
            "SELECT slot,image,anchor,prior FROM sync_replica ORDER BY slot DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        let (image, rows, refresh, cache) = Image::load(&tx, &raw, &anchor, runtime.map(|r| r.verified.as_ref()))?;
        tx.commit()?;
        if slot == 1 {
            activate(db, pins, &image, &anchor, &prior, &refresh, runtime)?;
        }
        if !restoring && (pins.read()?.as_ref() != Some(&anchor) || image.restored_copy(db, pins)?) {
            return Err(crate::sync::Error::restored_writer());
        }
        let mut replica = Self {
            db,
            pins,
            runtime,
            anchor: Some(anchor),
            rows,
            received_references: None,
            saved_notice_count: image.notices.len(),
            image,
            cache,
            hint: 0,
            reset_roster: None,
            #[cfg(test)]
            local_time: None,
            admission: None,
            rotation_download: Default::default(),
            first_page: None,
            plan_send: false,
            checked_copy: false,
            next_send: None,
        };
        replica.import_pending()?;
        Ok(replica)
    }
    fn import_pending(&mut self) -> Result<()> {
        self.image.import_pending(self.db)
    }
    pub fn save_pending(&mut self) -> Result<()> {
        self.import_pending()?;
        self.save()
    }

    fn save(&mut self) -> Result<()> {
        self.persist(Change::Control)
    }
    fn persist(&mut self, change: Change) -> Result<()> {
        self.persist_checked(change, |_| Ok(()))
    }

    fn persist_checked(&mut self, change: Change, check: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<()>) -> Result<()> {
        self.persist_anchored(change, None, check)
    }

    fn persist_anchored(&mut self, change: Change, replacement: Option<Option<Vec<u8>>>, check: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<()>) -> Result<()> {
        self.persist_rows(change, replacement, check, None)
    }

    fn persist_rows(&mut self, change: Change, replacement: Option<Option<Vec<u8>>>,
        check: impl FnOnce(&Transaction<'_>) -> Result<()>, received: Option<journal::ReceivedRows>) -> Result<()> {
        let old = self.anchor.take();
        if matches!(change, Change::Receive { .. }) {
            self.import_pending()?;
        }
        let runtime = self.runtime.filter(|_| matches!(change, Change::Install | Change::Recover));
        with_workspace(runtime, |publish| {
            let tx = Transaction::new_unchecked(self.db, TransactionBehavior::Immediate)?;
            self.persist_transaction(tx, old, change, replacement, check, publish, received)
        })
    }

    fn persist_transaction(&mut self, tx: Transaction<'_>, old: Option<Vec<u8>>, mut change: Change,
        replacement: Option<Option<Vec<u8>>>, check: impl FnOnce(&Transaction<'_>) -> Result<()>, publish: Option<&mut dyn FnMut(Workspace)>,
        received: Option<journal::ReceivedRows>) -> Result<()> {
        if let Change::Receive { state, released, local_deletions, foreign, .. } = &mut change {
            self.image.import_pending(&tx)?;
            self.image.protect_clear(state, foreign)?;
            if (!foreign.is_empty() || self.image.attempt.is_some())
                && !self.image.queue.is_empty() && tx.table_exists(None, "records")?
            {
                self.image.cancel_stale_archives(&crate::storage::load(&tx)?, foreign, released, retention::relay_millis(self.pins))?;
            }
            retention::keep_folder_exemptions(&mut self.image.queue, state)?;
            let mut obsolete = self.image.notify_deleted_tabs(state, &tx, local_deletions)?;
            self.image.keep_includes_without_profile(&tx, &mut obsolete)?;
            released.extend(self.image.discard_ops(&obsolete)?);
        }
        let mut reset_changes = BTreeSet::new();
        if matches!(change, Change::Reset) {
            if matches!(self.image.recovery, Recovery::Matching { confirmed: false, .. }) {
                reset_changes = self.image.pending_tab_changes(true)?;
            }
            let discarded = if replacement.is_some() { self.image.pending_except_visits() } else { self.pending() };
            self.image.notices.push(Notice::Matched { discarded });
            self.image.queue.clear();
            self.image.attempt = None;
            self.image.receipt = None;
            self.image.recovery = Recovery::Normal;
        }
        if self.image.queue.is_empty() && self.image.attempt.is_none() {
            self.image.ack_limit = self.image.revision()?;
        }
        if self.image.contact.blocked_since.is_some() && self.blocked_restores().is_empty() {
            self.image.contact.blocked_since = None;
        }
        if self.image.pin.generation() > 0 && old.is_none() {
            return Err(invalid("Reopen interrupted sync writer"));
        }
        self.image.review_generation = if matches!(change, Change::Dismiss) {
            change = Change::Control;
            self.review().map(|review| review.generation)
        } else {
            None
        };
        self.image.pin.stored.generation = self
            .image
            .pin
            .generation()
            .checked_add(1)
            .ok_or_else(|| invalid("Writer generation exhausted"))?;
        check(&tx)?;
        let prior: Option<Vec<u8>> = tx
            .query_row("SELECT anchor FROM sync_replica WHERE slot=0", [], |r| {
                r.get(0)
            })
            .optional()?;
        if prior != old {
            return Err(invalid("Stale sync writer"));
        }
        if replacement.is_some() || matches!(change, Change::Install | Change::Recover) {
            tx.execute("DELETE FROM sync_restored_copy", [])?;
        }
        if replacement.is_some() {
            tx.execute("UPDATE sync_pace SET reservation=NULL,schedule=NULL", [])?;
        }
        if matches!(change, Change::Install) || replacement.is_some() && !matches!(change, Change::Recover) {
            tx.execute("DELETE FROM sync_rotation WHERE slot>=-1", [])?;
            let kept = replacement.is_some().then_some(self.image.pin.stored.local);
            tx.execute("DELETE FROM sync_rotation_notice WHERE ?1 IS NULL OR device<>?1", [kept])?;
        }
        if replacement.is_none() && (matches!(change, Change::Receive { rotated: true, .. })
            || matches!(change, Change::Reset) && self.image.handoff.is_some())
        {
            let local = self.image.pin.stored.local;
            tx.execute("DELETE FROM sync_rotation_notice WHERE device=?1", [local])?;
            if self.image.rotation_install.is_none()
                && let Some(roster) = &self.reset_roster
                && let Some(rotation) = roster.revisions.iter().find(|r| r.epoch == roster.tip().epoch)
                && rotation.author == local
            {
                tx.execute("INSERT INTO sync_rotation_notice VALUES(?1,?2)", params![local, rotation.hash])?;
            }
        }
        let preserve_pages = replacement.is_none()
            && matches!(change, Change::Receive { .. } | Change::Reset | Change::Rebase(_));
        let prior = replacement.unwrap_or(prior);
        if self.pins.read()? != prior {
            return Err(invalid("Stale sync writer"));
        }
        if matches!(change, Change::Reset) {
            if !captured(&tx, self.image.imported)?.is_empty() {
                tx.rollback()?;
                *self = Self::load_writer(self.db, self.pins, false, self.runtime)?;
                let Recovery::Matching { floor, .. } = self.image.recovery else {
                    return Err(invalid("No pending reset"));
                };
                return self.stop(StopReason::ClockConflict, floor);
            }
            tx.execute("DELETE FROM sync_rows", [])?;
            tx.execute("UPDATE sync_pace SET reservation=NULL, schedule=CASE WHEN schedule IS NOT NULL THEN ?1 END", [pack(&pace::Pace::default())?])?;
            self.rows = Rows::default();
        }
        let refresh = change.refresh(&self.image.state);
        self.image.page_notice_start = None;
        if !matches!(change, Change::Reset) { self.image.removed_pages = None; }
        if preserve_pages && !matches!(refresh, journal::Refresh::None) && tx.table_exists(None, "records")? {
            self.image.page_notice_start = Some(self.saved_notice_count);
            let pages = self.image.prepare_open_pages(&tx, &refresh, &reset_changes)?;
            self.image.removed_pages.get_or_insert_with(BTreeMap::new).extend(pages);
        }
        let raw = self.rows.stage(&tx, &mut self.image, change, &refresh, received.as_ref())?;
        let anchor = self.image.anchor(&raw)?;
        tx.execute(
            "INSERT INTO sync_replica VALUES(1,?1,?2,?3)",
            params![raw, anchor, prior],
        )?;
        #[cfg(any(test, feature = "test-counts"))]
        {
            let saved: Vec<u8> = tx.query_row(
                "SELECT image FROM sync_replica WHERE slot=1", [], |r| r.get(0),
            )?;
            let (loaded, _, _) = Rows::load(&tx, &saved)?;
            if received.is_some() {
                assert_eq!(loaded.state.entries, self.image.state.entries);
                assert_eq!(loaded.map, self.image.map);
            }
            assert!(loaded.queue == self.image.queue, "Saved sync queue differs from memory");
        }
        let staged = publish.as_ref().map(|_| crate::storage::load(&tx)).transpose()?;
        tx.commit()?;
        #[cfg(feature = "test-counts")]
        if self.image.page_notice_start.is_some() && let Some(edit) = AFTER_PAGE_STAGE.take() {
            edit();
        }
        if let (Some(publish), Some(staged)) = (publish, staged) {
            if let Err(error) = activate_locked(self.db, self.pins, &self.image, &anchor, &prior, &refresh, Some(publish)) {
                publish(staged);
                return Err(error);
            }
        } else {
            activate(self.db, self.pins, &self.image, &anchor, &prior, &refresh, self.runtime)?;
        }
        if let Some(runtime) = self.runtime
            && self.cache.matches(&self.image.map)
        {
            let mut slot = runtime.verified.lock().unwrap();
            if !slot.as_ref().is_some_and(|cache| cache.matches(&self.image.map)) {
                *slot = Some(std::sync::Arc::new(self.cache.clone()));
            }
        }
        self.saved_notice_count = self.image.notices.len();
        self.anchor = Some(anchor);
        Ok(())
    }
    pub fn local_workspace(&self) -> Result<Workspace> {
        crate::storage::load(self.db)
    }

    pub fn installed_epoch(&self) -> Result<u64> {
        natural(&tuple::<6>(&self.image.pin.manifest()?.scope)?[3])
    }

    pub fn devices(&self, epoch: u64) -> Result<Vec<Device>> {
        if self.installed_epoch()? != epoch {
            return Err(invalid("Invalid replica epoch"));
        }
        Ok(self.image.pin.stored.members.iter().map(|(key, _)| digest(key)).collect())
    }

    pub fn refresh_pending(&mut self) -> Result<usize> {
        self.import_pending()?;
        Ok(self.pending())
    }

    pub fn state(&self) -> &State {
        &self.image.state
    }
    pub fn pending(&self) -> usize {
        self.image.pending()
    }
    pub fn workspace(&self, local: &Workspace) -> Result<Workspace> {
        self.state().workspace(local)
    }
    pub fn queue_workspace(&mut self, before: &Workspace, after: &Workspace) -> Result<()> {
        if let Some(intent) = changes(before, after, &BTreeSet::new(), self.pins.clock().map(|r| (r, &[][..])))? {
            self.image.queue.push_back(intent);
            self.save()?;
        }
        Ok(())
    }
    pub fn queue(&mut self, ops: Vec<Operation>, references: Vec<Key>) -> Result<()> {
        if ops.is_empty() {
            return Err(invalid("Missing sync intent"));
        }
        let prior = ops
            .iter()
            .map(|op| {
                self.state()
                    .winning()
                    .get(&op.key)
                    .and_then(|e| e.operation.body.clone())
            })
            .collect();
        self.enqueue(ops, prior, references)
    }
    fn enqueue(
        &mut self,
        ops: Vec<Operation>,
        before: Vec<Option<Vec<u8>>>,
        references: Vec<Key>,
    ) -> Result<()> {
        self.image.queue.push_back(Intent {
            history: BTreeMap::new(),
            edits: BTreeMap::from([(crypto::random()?, (0..ops.len()).collect())]),
            plan: Plan::Open,
            before,
            id: crypto::random()?,
            ops,
            references,
            action: Action::Edit,
            local: BTreeMap::new(),
            expires: 0,
        });
        self.save()
    }
    pub fn clear_archive(&mut self, ids: &[String]) -> Result<()> {
        self.image.queue_clear(ids, &self.image.shared_tree(&[])?)?;
        self.save()
    }
    fn membership_staged(&self) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sync_pages WHERE slot=-1)",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn change_roster(
        &mut self,
        roster: &super::roster::Roster,
        signed: &[u8],
        rotation: Option<(Directory, [u8; 64])>,
        client: &Client<'_>,
        old_content: &Digest,
        read: &Digest,
        seconds: u64,
    ) -> Result<Option<Progress>> {
        self.ensure_running()?;
        let parent = self.image.pin.manifest()?;
        let [_, generation, group, epoch, _, _] = tuple(&parent.scope)?;
        let group = fixed(group)?;
        if self.anchor.is_none()
            || self.pins.read()? != self.anchor
            || !client.matches_state(group, fixed(generation)?)
            || digest(&crypto::public_key(&client.signing)) != self.image.pin.stored.local
        {
            return Err(invalid("Invalid roster session"));
        }
        if rotation.is_none() && self.membership_staged()? {
            self.resume_membership(
                &ItemKeys::new(old_content, group, natural(epoch)?),
                roster,
                signed,
            )?;
            return Ok(None);
        }
        let advance = |current: &super::catchup::continuity::Candidate| {
            current
                .change_roster(roster, signed, rotation.as_ref().map(|(d, s)| (d, *s)))
                .map_err(roster_transition_error)
        };
        let current = super::catchup::continuity::Candidate {
            pin: self.image.pin.clone(),
            cache: self.cache.clone(),
        };
        let next = match advance(&current) {
            Ok(next) if self.image.receipt.is_none() => next,
            Ok(_) => return Err(invalid("Receipt fork")),
            Err(err) => {
                let Some(raw) = &self.image.attempt else {
                    return Err(err);
                };
                let commit = decode(raw, LOG_LIMIT)?;
                let [proof, _] = tuple(&commit)?;
                let [_, head] = tuple(proof)?;
                let candidate = verify(
                    &self.image.pin,
                    &self.image.directory,
                    Source::Cached(&self.cache),
                    &[encode(proof)],
                    HeadCut {
                        revision: parent.revision + 1,
                        hash: hash_value("manifest", head),
                        floor: self.image.pin.floor,
                    },
                )
                .map_err(|_| invalid("Invalid saved commit"))?;
                let next = advance(&candidate)?;
                next.pin.member(next.pin.stored.local)?;
                let old_epoch = natural(epoch)?;
                let session = Session {
                    client,
                    epoch: natural(&tuple::<6>(&next.pin.manifest()?.scope)?[3])?,
                    keys: ItemKeys::new(old_content, group, old_epoch),
                    read,
                    seconds,
                    size: 128,
                };
                if self.image.receipt.is_none() {
                    match session.post(self.db, "commit", raw.clone())? {
                        Reply::Wait(t) => return Ok(Some(Progress::Wait(t))),
                        Reply::Conflict => return Err(invalid("Missing commit receipt")),
                        Reply::Data(value) => self.record_receipt(&value)?,
                    }
                }
                self.apply_receipt(&session.keys, &commit)?;
                next
            }
        };
        next.pin.member(next.pin.stored.local)?;
        self.image.attempt = None;
        let rotate = rotation.is_some();
        if let Some((directory, _)) = rotation {
            self.image.state.rotate_verified(&next.pin.manifest()?)?;
            self.image.directory = directory;
        }
        self.db.execute("DELETE FROM sync_pages", [])?;
        self.image.map = next.map().clone();
        self.image.pin = next.pin;
        self.cache = next.cache;
        for intent in &mut self.image.queue {
            intent.expires = 0;
        }
        self.persist(if rotate {
            Change::Rotate
        } else {
            Change::Evidence
        })?;
        Ok(None)
    }
    pub fn accept_hint(&mut self, hint: u64) -> Result<bool> {
        if hint <= self.hint || !self.needs_fetch(hint)? {
            return Ok(false);
        }
        self.hint = hint;
        Ok(true)
    }
    pub fn needs_fetch(&self, hint: u64) -> Result<bool> {
        Ok(hint > self.image.revision()?)
    }
}
struct Session<'a> {
    client: &'a Client<'a>,
    epoch: u64,
    keys: ItemKeys,
    read: &'a Digest,
    seconds: u64,
    size: u64,
}
enum Reply {
    Data(Value),
    Conflict,
    Wait(u64),
}
#[cfg(test)]
#[test]
fn busy_retry_spreads_over_three_seconds() {
    assert_eq!([0, 1, 2, 3].map(jitter), [0, 1, 2, 0]);
}
fn jitter(byte: u8) -> u64 {
    u64::from(byte % 3)
}
impl Session<'_> {
    fn post(&self, db: &Connection, action: &str, body: Vec<u8>) -> Result<Reply> {
        self.post_with_sender(db, action, body, None)
    }
    fn post_with_sender(
        &self,
        db: &Connection,
        action: &str,
        body: Vec<u8>,
        mut sender: Option<&mut Replica<'_>>,
    ) -> Result<Reply> {
        let now = self.client.request_time(self.seconds)?;
        let tx = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?;
        let (retry, raw): (i64, Vec<u8>) = tx
            .query_row(
                "SELECT CASE WHEN ?1 THEN max(retry,ack_retry) ELSE retry END,times FROM sync_pace",
                [action == "ack"],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or((0, vec![0x80]));
        let retry = u64::try_from(retry).map_err(|_| invalid("Invalid saved retry"))?;
        let mut times: Vec<u64> = unpack(&raw)?;
        times.retain(|t| t.saturating_add(60) > now);
        if retry > now {
            return Ok(Reply::Wait(retry));
        }
        if let Some(at) = pace::request_wait(&tx, action, &times, now, sender.as_deref_mut())? {
            return Ok(Reply::Wait(at));
        }
        times.push(now);
        tx.execute(
            "INSERT INTO sync_pace(slot,retry,times,reservation) VALUES(1,0,?1,?2) ON CONFLICT(slot) DO UPDATE SET retry=0,daily=NULL,times=excluded.times,reservation=coalesce(excluded.reservation,reservation)",
            params![pack(&times)?,(action=="slot").then_some(&body)],
        )?;
        tx.commit()?;
        let response = self
            .client
            .state_request(self.epoch, self.read, now, action, body)?;
        let status = response.status;
        if status == 200 {
            return Ok(Reply::Data(decode(&response.body, 2 * LOG_LIMIT)?));
        }
        let value = decode(&response.body, 128)?;
        let [code, delay] = tuple(&value)?;
        if number(code)? != u64::from(status) {
            return Err(invalid("Invalid relay status"));
        }
        let wait = match status {
            409 if delay.is_null() => return Ok(Reply::Conflict),
            409 => natural(delay)?.saturating_add(jitter(crypto::random::<1>()?[0])),
            429 | 507 if delay.is_null() => 86400 - now % 86400,
            429 | 507 => natural(delay)?,
            _ => return Err(super::Error::http(status)),
        };
        let until = now
            .checked_add(wait)
            .ok_or_else(|| invalid("Invalid retry time"))?;
        if status == 507 && action == "commit" {
            let until = pace::midnight(now);
            if let Some(mac) = sender.as_deref_mut()
                && mac.image.queue.front().is_some_and(|i| matches!(i.action, Action::Expire(_)))
            {
                mac.image.attempt = None;
                mac.image.queue.pop_front();
                mac.image.expiry_retry = until;
                mac.save()?;
                return Ok(Reply::Conflict);
            }
            if let Some(mut pace) = pace::Pace::load(db)? {
                pace.refused(if delay.is_null() {
                    Limit::Capacity(until)
                } else {
                    Limit::Ordinary(until)
                });
                if let Some(mac) = sender {
                    mac.image.attempt = None;
                    if let Some(first) = mac.image.queue.front_mut() {
                        first.expires = 0;
                    }
                    mac.persist_checked(Change::Control, |tx| pace.save(tx))?;
                } else {
                    pace.save(db)?;
                }
                return Ok(Reply::Wait(until));
            }
        }
        db.execute(
            if action == "ack" {
                "UPDATE sync_pace SET ack_retry=max(ack_retry,?1)"
            } else {
                "UPDATE sync_pace SET retry=max(retry,?1)"
            },
            [i64::try_from(until).map_err(|_| invalid("Invalid retry time"))?],
        )?;
        if matches!(status, 429 | 507) {
            let daily = match (action, status) {
                ("page", 429) if until % 86400 == 0 => Some("pages"),
                ("commit", 507) if delay.is_null() => Some("capacity"),
                ("commit", 507) => Some("ordinary"),
                _ => None,
            };
            db.execute(
                "UPDATE sync_pace SET stale=1,daily=coalesce(?1,daily)",
                [daily],
            )?;
        }
        Ok(Reply::Wait(until))
    }
}
pub(super) fn family(key: &Key) -> &str {
    merge::dependent_owner(key).unwrap_or(&key.kind)
}

fn row_deleted<'a>(kind: &str, entries: impl Iterator<Item = &'a merge::Entry>) -> bool {
    let mut deleted = false;
    for entry in entries {
        let op = &entry.operation;
        if op.key.schema != 1 {
            return false;
        }
        deleted |= op.key.kind == kind && op.verb == Verb::Delete;
    }
    deleted
}

fn dots(epoch: u64, positions: &Value) -> Result<Vec<merge::Dot>> {
    list(positions)?
        .iter()
        .map(|v| {
            let [device, inc, seq, _] = tuple(v)?;
            Ok(merge::Dot {
                epoch,
                device: fixed(device)?,
                incarnation: fixed(inc)?,
                seq: natural(seq)?,
            })
        })
        .collect()
}
fn dot_value(dot: merge::Dot) -> Value {
    array([
        uint(dot.epoch),
        bytes(dot.device),
        bytes(dot.incarnation),
        uint(dot.seq),
    ])
}
fn entry_value(entry: &merge::Entry) -> Value {
    array([
        dot_value(entry.dot),
        entry.clock.value(),
        array(
            entry
                .dependencies
                .iter()
                .map(|((device, inc), seq)| array([bytes(device), bytes(inc), uint(*seq)])),
        ),
        entry.operation.value(),
    ])
}

fn changes(
    before: &Workspace,
    after: &Workspace,
    excluded: &BTreeSet<Key>,
    activity: Option<(super::clock::Reading, &[crate::model::Op])>,
) -> Result<Option<Intent>> {
    projected_changes(before, after, &records::project(before)?, &records::project(after)?, excluded, activity)
}

fn projected_changes(
    before: &Workspace,
    after: &Workspace,
    old: &records::Projection,
    new: &records::Projection,
    excluded: &BTreeSet<Key>,
    activity: Option<(super::clock::Reading, &[crate::model::Op])>,
) -> Result<Option<Intent>> {
    let (reading, unsampled) = activity.unzip();
    let unsampled = unsampled.unwrap_or_default();
    let visits: BTreeSet<_> = unsampled.iter().filter_map(|op| match op {
        crate::model::Op::Put(crate::model::Record::LastSelected { item, .. }) => Some(item),
        _ => None,
    }).collect();
    let mut archived = BTreeSet::new();
    let keys: BTreeSet<_> = old.keys().chain(new.keys()).collect();
    let mut ops = vec![];
    let mut prior = vec![];
    for key in keys {
        let unsampled_visit = key.kind == "last_selected" && visits.contains(&key.id);
        let restored = key.kind == "last_selected" && new.contains_key(key)
            && before.is_archived(&key.id) && !after.is_archived(&key.id) && {
                let item = Key::v1("item", &key.id);
                item_body(&item, old.get(&item).map(Vec::as_slice))?.is_some_and(|i| i.state == records::ItemState::Archived)
            };
        if excluded.contains(key) || !restored && !unsampled_visit && old.get(key) == new.get(key) {
            continue;
        }
        records::Edit::between(key.clone(), old.get(key).cloned(), new.get(key).cloned())?;
        if key.kind == "item"
            && let Some(archive) = after.items.get(&key.id).and_then(|i| i.archive.as_ref())
            && archive.source_today.is_some()
            && before.items.get(&key.id).is_none_or(|item| matches!(item.lifecycle, crate::model::Lifecycle::Open | crate::model::Lifecycle::Unloaded))
            && (old.contains_key(key) || archive.source == "littleArc" && !before.spaces.is_empty())
        {
            archived.insert(key.id.clone());
        }
        let verb = if !new.contains_key(key) {
            Verb::Delete
        } else if records::entity(&key.kind) && !old.contains_key(key) {
            Verb::Create
        } else {
            Verb::Put
        };
        ops.push(Operation {
            key: key.clone(),
            verb,
            body: new.get(key).cloned(),
        });
        prior.push(if restored { Some(RESTORED.to_vec()) } else { old.get(key).cloned() });
    }
    if ops.is_empty() {
        return Ok(None);
    }
    let visits = ops.iter().any(|op| op.key.kind == "last_selected" && op.body.is_some());
    Ok(Some(Intent {
        history: BTreeMap::new(),
        edits: BTreeMap::from([(crypto::random()?, (0..ops.len()).collect())]),
        plan: Plan::Open,
        id: crypto::random()?,
        before: prior,
        ops,
        references: vec![],
        action: if archived.is_empty() && !visits {
            Action::Edit
        } else {
            Action::Capture {
                reading,
                archived,
                restored: BTreeSet::new(),
                imported_at: None,
            }
        },
        local: BTreeMap::new(),
        expires: 0,
    }))
}

fn enqueue_captured(db: &Connection, intent: &Intent) -> Result<()> {
    db.execute(
        "INSERT INTO sync_outbox(intent,status) VALUES(?1,'state')",
        [pack(intent)?],
    )?;
    Ok(())
}

fn combine_visits(db: &Connection, intent: &mut Intent) -> Result<()> {
    let Action::Capture { reading: Some(now), imported_at: None, .. } = &intent.action else { return Ok(()) };
    let minute = &intent.ops[0].body;
    let same_minute = |op: &Operation| op.key.kind == "last_selected" && op.verb == Verb::Put && &op.body == minute;
    if !intent.ops.iter().all(same_minute) { return Ok(()); }
    let mut stmt = db.prepare_cached("SELECT ordinal,intent FROM sync_outbox WHERE status='state' ORDER BY ordinal DESC")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let ordinal: i64 = row.get(0)?;
        let Ok(mut prior) = unpack::<Intent>(&row.get::<_, Vec<u8>>(1)?) else { break };
        let Action::Capture { reading: Some(last), imported_at: None, .. } = &prior.action else { break };
        if last.boot != now.boot || last.monotonic_millis > now.monotonic_millis
            || prior.ops.len() != prior.before.len() || !prior.ops.iter().all(same_minute)
        {
            break;
        }
        let count = prior.ops.len();
        for i in (0..count).rev() {
            if let Some(j) = intent.ops.iter().position(|op| op == &prior.ops[i]) {
                intent.before[j] = prior.before[i].clone();
                prior.remove_op(i);
            }
        }
        if prior.ops.is_empty() {
            db.execute("DELETE FROM sync_outbox WHERE ordinal=?1", [ordinal])?;
        } else if prior.ops.len() < count {
            db.execute("UPDATE sync_outbox SET intent=?1 WHERE ordinal=?2", params![pack(&prior)?, ordinal])?;
        }
    }
    Ok(())
}

pub(super) fn capture(
    db: &Connection,
    before: &Workspace,
    after: &Workspace,
    activity: Option<(super::clock::Reading, &[crate::model::Op])>,
    imported: Option<u64>,
) -> Result<()> {
    let unsampled = activity.as_ref().is_some_and(|(_, ops)| !ops.is_empty());
    let mut old = records::project(before)?;
    let mut new = records::project(after)?;
    let roots = super::store::local_keys(db)?;
    let mut excluded = roots.clone();
    super::initial::exclude_local_edits(&mut old, &mut excluded)?;
    super::initial::exclude_local_edits(&mut new, &mut excluded)?;
    for key in excluded.difference(&roots) {
        db.execute("INSERT INTO sync_local_key VALUES (?1, ?2)", params![key.kind, key.id])?;
    }
    if let Some(mut intent) = projected_changes(before, after, &old, &new, &excluded, activity.clone())? {
        if intent.ops.iter().any(|op| op.key.kind == "item"
            && (before.is_archived(&op.key.id) || after.is_archived(&op.key.id)))
        {
            let changed = |id: &String| {
                if !before.is_archived(id) || !after.is_archived(id) { return true; }
                let project = |w: &Workspace| records::project_item(w.items[id].clone(), w);
                let (Some(old), Some(new)) = (project(before), project(after)) else { return true };
                old.title != new.title || old.kind != new.kind || old.profile != new.profile
                    || matches!((old.archived_at, new.archived_at), (Some(a), Some(b)) if a != b)
            };
            let waiting = match waiting_clear(db) {
                Err(error) if error == invalid_saved_state() =>
                    intent.ops.iter().filter(|op| op.key.kind == "item").map(|op| op.key.id.clone()).collect(),
                waiting => waiting?,
            };
            let ids: BTreeSet<_> = waiting.into_iter().filter(changed).collect();
            if !ids.is_empty() {
                if let Action::Capture { restored, .. } = &mut intent.action {
                    *restored = ids;
                } else {
                    intent.action = Action::Capture { reading: activity.map(|a| a.0), archived: BTreeSet::new(), restored: ids, imported_at: None };
                }
            }
        }
        if let Action::Capture { imported_at, .. } = &mut intent.action { *imported_at = imported; }
        if unsampled { combine_visits(db, &mut intent)?; }
        enqueue_captured(db, &intent)?;
    }
    Ok(())
}

pub(crate) fn capture_clear(
    db: &Connection,
    pins: &dyn PinStorage,
    verified: &VerifiedMap,
    window: &str,
    ids: &HashSet<String>,
    single_row: bool,
) -> Result<bool> {
    let (slot, raw, anchor): (i64, Vec<u8>, Vec<u8>) = db.query_row(
        "SELECT slot,image,anchor FROM sync_replica ORDER BY slot DESC LIMIT 1",
        [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    if slot != 0 || pins.read()?.as_ref() != Some(&anchor) {
        return Err(invalid("Stale sync writer"));
    }
    let (mut image, _, _, _) = Image::load(db, &raw, &anchor, Some(verified))?;
    image.import_pending(db)?;
    let mut local = crate::storage::load(db)?;
    let profile = local.shown_space(window)
        .and_then(|id| local.spaces.iter().find(|space| space.id == id))
        .map(|space| space.profile.clone());
    let mut archived = crate::storage::Store::archive_ids(&mut local, &image.waiting_clear(),
        |view, id| view.archive_visible_in(id, profile.as_ref()));
    archived.retain(|id| ids.contains(id));
    if single_row && (image.queue.iter().any(|intent| {
        intent.plan.held() == Some(Limit::Oversized)
            && intent.ops.iter().any(|op| family(&op.key) == "item" && ids.contains(&op.key.id))
    }) || image.oversized_row(&local, ids.iter().filter_map(|id| local.items.get(id)))?) {
        return Ok(false);
    }
    let prior = image.queue.len();
    image.queue_clear(&archived, &local)?;
    for intent in image.queue.iter().skip(prior) {
        enqueue_captured(db, intent)?;
    }
    Ok(true)
}

fn saved_image(db: &Connection) -> Result<(Image, Vec<Group>)> {
    let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica ORDER BY slot DESC LIMIT 1", [], |row| row.get(0))?;
    let (image, ids, _, _, _): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
    Ok((image, ids))
}

pub(crate) fn saved_notices(db: &rusqlite::Transaction<'_>) -> Result<(u64, Vec<Notice>)> {
    let raw: Vec<u8> = db.query_row("SELECT image FROM sync_replica ORDER BY slot LIMIT 1", [], |row| row.get(0))?;
    let (image, _, _, _, _): (Image, Vec<Group>, u64, Digest, journal::Refresh) = unpack(&raw)?;
    Ok((image.restore_offset, image.notices))
}

pub(crate) fn waiting_clear(db: &Connection) -> Result<HashSet<String>> {
    Ok(pending_image(db)?.waiting_clear())
}

#[derive(Debug)]
pub struct PendingCounts {
    pub replacement_edits: u64,
    pub sealed: u64,
    pub edits: u64,
    pub items: u64,
}

pub(crate) fn pending_count(db: &rusqlite::Transaction<'_>) -> Result<PendingCounts> {
    Ok(pending_image(db)?.pending_counts())
}

fn pending_image(db: &Connection) -> Result<Image> {
    let (mut image, ids) = saved_image(db)?;
    for id in ids {
        image.queue.push_back(journal::load_intent(db, id)?);
    }
    image.import_pending(db)?;
    Ok(image)
}

fn captured(db: &Connection, after: i64) -> Result<Vec<(i64, Intent)>> {
    if !db.table_exists(None, "sync_outbox")? {
        return Ok(vec![]);
    }
    let mut stmt =
        db.prepare("SELECT ordinal,intent FROM sync_outbox WHERE status='state' AND ordinal>?1 ORDER BY ordinal")?;
    let mut rows = stmt.query([after])?;
    let mut intents = vec![];
    while let Some(row) = rows.next()? {
        intents.push((row.get(0)?, unpack(&row.get::<_, Vec<u8>>(1)?)?));
    }
    Ok(intents)
}

#[cfg(test)]
mod ack_test;
#[cfg(test)]
mod selection_write_test;

#[cfg(feature = "test-counts")]
impl Replica<'_> {
    pub fn save_preview_clear_fixture(&mut self) -> Result<()> {
        let clear = self.image.queue.front_mut().unwrap();
        assert!(clear.ops.iter().all(|op| op.verb == Verb::Delete));
        clear.action = Action::Clear;
        clear.before = clear.ops.iter().map(|op|
            self.image.state.winning()[&op.key].operation.body.clone()
        ).collect();
        clear.id = crypto::random()?;
        self.save()
    }
}

#[cfg(feature = "test-counts")]
pub fn install_archive_fixture(store: &crate::storage::Store, workspace: &Workspace) -> Result<()> {
    let seed = [45; 32];
    let public = crypto::public_key(&seed);
    let device = digest(&public);
    let keys = ItemKeys::new(&[44; 32], [42; 16], 1);
    let dot = merge::Dot { epoch: 1, device, incarnation: [1; 16], seq: 1 };
    let clock = Clock { millis: 1796000000000, counter: 0, device };
    let mut state = State::default();
    let mut map = Map::default();
    let mut tree = Tree::default();
    for (key, body) in records::project(workspace)? {
        let verb = if matches!(key.kind.as_str(), "item" | "space") { Verb::Create } else { Verb::Put };
        let op = records::Edit::between(key, None, Some(body))?.operation(verb, clock, None)?;
        for operation in records::expand(&op, None)? {
            let id = keys.name(family(&operation.key), &operation.key.id);
            let entry = merge::Entry { dot, clock, operation, generation: None, dependencies: BTreeMap::new() };
            map.items.entry(id).or_insert_with(|| crypto::item::descriptor([1; 16], [2; 16], id, false));
            state.entries.insert(entry.operation.key.clone(), vec![entry]);
        }
    }
    for (&id, desc) in &map.items {
        tree.set(id, Some(desc))?;
    }
    let dir = Directory { base: [8; 32], entries: vec![] };
    let m = Manifest {
        scope: array([uint(2), bytes([43; 16]), bytes([42; 16]), uint(1), uint(1), bytes([9; 32])]),
        revision: 2,
        positions: array([array([bytes(device), bytes(dot.incarnation), uint(1), bytes([7; 32])])]),
        root: state_root(tree.root(), dir.base, &[]),
        transition: [7; 32],
        parent: Some([6; 32]),
        signer: device,
    };
    let pin = StatePin::from_trusted(&encode(&m.sign(&seed)?), vec![(public, dot.incarnation)], &dir, device)?;
    store.with_replica_connection(|db, pins| {
        Replica::new_install(db, pins, pin, dir, map, state, Some(&store.replica))?.persist(Change::Install)
    })?;
    store.replica_active.store(true, std::sync::atomic::Ordering::Release);
    Ok(())
}
