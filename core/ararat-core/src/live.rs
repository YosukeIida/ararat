// The live-tab coordinator (architecture 5.1/5.2): the core owns the map from workspace
// item to live tab and applies the engine's transactions. Chrome's TabStripModel stays
// the one writer of which WebContents exist and which is active — the coordinator only
// reads them from the transactions and answers with commands.

use std::collections::{HashMap, HashSet};

use crate::model::{Id, Item, ItemKind, Lifecycle, Membership, Op, Profile, Record, Workspace};

#[cfg(feature = "test-counts")]
thread_local! {
    pub static CLOSE_UNDO_PROBES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A command the engine must carry out. The fresh id doubles as the live tab's id in the
/// map, so an opened tab comes to life under the id the command already carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: Id,
    pub kind: CommandKind,
    pub item: Id,
    pub url: Option<String>,
    pub target_window: Option<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind { Open, Activate, Close }

/// Why a transaction happened. One value per transaction, so a transaction that mixed
/// causes cannot be built — and none of the core's parse paths can produce one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    /// The engine's reply to the command with this id.
    Command(Id),
    /// The engine reported state on its own call (metadata, profile switch, window close);
    /// within an epoch it never changes the selection.
    Engine,
    /// Chrome changed something on its own (user gesture, extension).
    Chrome,
}

/// One live tab as the engine reports it: the engine-side id and the workspace item id
/// its per-tab session data carries, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveTab {
    pub off_the_record: bool,
    pub profile: Profile,
    pub live_id: Id,
    pub item: Option<Id>,
    pub opener: Option<Id>,
    pub navigated: bool,
    pub url: Option<String>,
    pub title: Option<String>,
}

/// The live tabs of one window, with the active tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    pub window: Id,
    pub tabs: Vec<LiveTab>,
    pub active: Option<Id>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub off_the_record: bool,
    pub epoch: u64,
    pub rev: u64,
    pub cause: Cause,
    pub strips: Vec<Strip>,
}

/// What one apply did. `applied` is false for a transaction that was stale, from an old
/// epoch, whose completion named no command in flight, or that would break the map's
/// uniqueness — it is dropped and counted, and its rev is consumed.
#[derive(Debug, Default, PartialEq)]
pub struct ApplyOutcome {
    pub error: Option<LiveError>,
    pub applied: bool,
    /// Commands the apply produced: closes for engine tabs whose item is closed,
    /// archived or deleted, and window-targeted activates that restore the core selection.
    pub commands: Vec<Command>,
    /// Live tabs the apply adopted, beside the items it created for them — the engine
    /// stores the item id in the tab's session data (§5.2).
    pub adopted: Vec<(Id, Id)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveError(pub String);

#[derive(Debug, Clone)]
struct CancelledClose {
    live: Id,
    window: Option<Id>,
    undo: Vec<(Op, Op)>,
    bulk: bool,
    space: Option<Id>,
}

#[derive(Debug, Clone)]
struct OpenSelection {
    window: Id,
    write: u64,
    previous: Option<(Id, u64)>,
    departures: HashMap<Id, (Option<Id>, u64)>,
}

pub enum Cancellation<'a> {
    Withdraw,
    Failed { displayed_item: Option<&'a str> },
}

impl From<crate::edit::EditError> for LiveError {
    fn from(error: crate::edit::EditError) -> Self {
        LiveError(error.0)
    }
}

#[derive(Debug, Default, Clone)]
pub struct Live {
    map: HashMap<Id, Id>,
    reverse: HashMap<Id, Id>,
    windows: HashMap<Id, Id>,
    discarded: HashMap<Id, Id>,
    previous_media: HashSet<Id>,
    pending: HashMap<Id, (CommandKind, Id)>,
    open_selections: HashMap<Id, OpenSelection>,
    close_undo: HashMap<Id, CancelledClose>,
    selection_intents: HashMap<Id, Id>,
    epoch: Option<u64>,
    last_rev: u64,
    dropped: u64,
}

impl Live {
    fn selection_allowed(workspace: &Workspace, map: &HashMap<Id, Id>, windows: &HashMap<Id, Id>, window: &str, explicit: bool) -> bool {
        explicit || !workspace.selected(window).and_then(|item| map.get(item))
            .and_then(|live| windows.get(live)).is_some_and(|owner| owner != window)
    }
    pub fn new() -> Self {
        Self::default()
    }

    pub fn live_tab(&self, item: &str) -> Option<Id> {
        self.map.get(item).cloned()
    }

    pub fn release_window(&mut self, window: &str) {
        self.discarded.retain(|_, owner| owner != window);
        let items = self.windows.iter().filter(|(_, owner)| *owner == window)
            .filter_map(|(live, _)| self.reverse.get(live).cloned()).collect();
        self.release_items(&items);
    }

    fn release_items(&mut self, items: &HashSet<Id>) {
        for id in items {
            if let Some(live) = self.map.remove(id) {
                self.reverse.remove(&live);
                self.windows.remove(&live);
            }
        }
        self.pending.retain(|_, (_, item)| !items.contains(item.as_str()));
        self.close_undo.retain(|command, _| self.pending.contains_key(command));
        self.selection_intents.retain(|command, _| self.pending.contains_key(command));
        self.open_selections.retain(|command, _| self.pending.contains_key(command));
    }

    pub fn pages_for_items(&self, items: &HashSet<Id>) -> Vec<Id> {
        let mut pages: Vec<_> = items.iter().filter_map(|id| self.live_tab(id)).collect();
        for (command, close) in &self.close_undo {
            if self.pending.get(command).is_some_and(|(_, item)| items.contains(item)) {
                pages.push(close.live.clone());
            }
        }
        pages
    }

    pub fn forget_items(&mut self, items: &HashSet<Id>) {
        for live in items.iter().filter_map(|item| self.map.get(item)) {
            if let Some(window) = self.windows.get(live) {
                self.discarded.insert(live.clone(), window.clone());
            }
        }
        for (command, close) in &self.close_undo {
            if self.pending.get(command).is_some_and(|(_, item)| items.contains(item))
                && let Some(window) = &close.window {
                self.discarded.insert(close.live.clone(), window.clone());
            }
        }
        self.release_items(items);
        for selection in self.open_selections.values_mut() {
            if selection.previous.as_ref().is_some_and(|(id, _)| items.contains(id.as_str())) { selection.previous = None; }
            selection.departures.retain(|_, (id, _)| !id.as_ref().is_some_and(|id| items.contains(id.as_str())));
        }
    }

    pub fn live_window(&self, item: &str) -> Option<Id> {
        self.map.get(item).and_then(|live| self.windows.get(live)).cloned()
    }

    pub fn item_for(&self, live_id: &str) -> Option<Id> {
        self.reverse.get(live_id).cloned()
    }

    /// Stale, repeated, old-epoch, unmatched-completion and conflicting transactions,
    /// counted.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    // Command ids avoid the item namespace; item ids use create_tab's bare hex form.
    fn fresh_command_id(&self, workspace: &Workspace) -> Id {
        loop {
            use std::hash::BuildHasher;
            let random = std::collections::hash_map::RandomState::new();
            let id = format!("cmd-{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
            if !workspace.items.contains_key(&id)
                && !self.map.contains_key(&id) && !self.reverse.contains_key(&id)
                && !self.pending.contains_key(&id) {
                break id;
            }
        }
    }

    fn fresh_item_id(workspace: &Workspace) -> Id {
        loop {
            use std::hash::BuildHasher;
            let random = std::collections::hash_map::RandomState::new();
            let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
            if !workspace.items.contains_key(&id) { break id; }
        }
    }

    /// One Activate for a row the window keeps, in flight with the transaction that asked for
    /// it: both the close successor and an off-space strip's re-assertion answer with this.
    fn reactivate(&self, workspace: &Workspace, pending: &mut HashMap<Id, (CommandKind, Id)>, window: &str, item: &str) -> Command {
        let command = Command {
            id: self.fresh_command_id(workspace), kind: CommandKind::Activate,
            item: item.into(), url: None, target_window: Some(window.into()),
        };
        pending.insert(command.id.clone(), (CommandKind::Activate, command.item.clone()));
        command
    }

    /// Opens a live tab for a workspace row: the flip rides the returned ops, and the
    /// command comes back. The map and the in-flight marker land in `command_sent` —
    /// after the caller's flush succeeded, so a failed flush leaves no engine-facing
    /// entry for a command that was never sent.
    pub fn open(&mut self, workspace: &mut Workspace, item: &str, url: &str) -> Result<(Vec<Op>, Command), LiveError> {
        if workspace.item_profile_is_blocked(item) { return Err(LiveError("the tab's profile has been deleted".into())); }
        workspace.items.get(item).filter(|i| matches!(i.kind, ItemKind::Tab { .. }))
            .ok_or_else(|| LiveError(format!("item {item} is not a tab")))?;
        if workspace.is_archived(item) {
            return Err(LiveError(format!("item {item} is not open or unloaded")));
        }
        if self.map.contains_key(item)
            || self.pending.values().any(|(kind, open_item)| *kind == CommandKind::Open && open_item == item) {
            return Err(LiveError(format!("item {item} already has a live tab")));
        }
        let ops = workspace.flip_active(item, workspace.lifecycle_time());
        Ok((ops, Command {
            id: self.fresh_command_id(workspace), kind: CommandKind::Open,
            item: item.into(), url: Some(url.into()), target_window: None,
        }))
    }

    /// Registers a command whose flush succeeded: the open's map entry and the in-flight
    /// marker for every kind land here, so a failed flush leaves nothing behind.
    pub fn command_sent(&mut self, command: &Command) {
        match command.kind {
            CommandKind::Open => {
                self.map.insert(command.item.clone(), command.id.clone());
                self.reverse.insert(command.id.clone(), command.item.clone());
            }
            // The close's map removal already ran at close time, where it matched the
            // in-memory lifecycle change.
            CommandKind::Close => {}
            CommandKind::Activate => {}
        }
        self.pending.insert(command.id.clone(), (command.kind, command.item.clone()));
    }

    pub fn open_sent(&mut self, workspace: &Workspace, command: &Command, window: &str) {
        self.command_sent(command);
        if let Some(state) = workspace.windows.get(window).filter(|state| state.selected.as_ref() == Some(&command.item)) {
            self.open_selections.insert(command.id.clone(), OpenSelection {
                window: window.into(),
                write: state.selection_writes.current,
                previous: state.selection_writes.previous.clone(),
                departures: state.departure_selections.iter().map(|(space, remembered)| {
                    (space.clone(), (remembered.clone(), state.selection_writes.departures.get(space).copied().unwrap_or_default()))
                }).collect(),
            });
        }
    }

    pub fn selection_intent(&mut self, command_id: &str, window: &str) -> bool {
        if !self.pending.get(command_id).is_some_and(|(kind, _)| *kind == CommandKind::Activate) { return false; }
        let superseded: Vec<_> = self.selection_intents.iter().filter(|(id, owner)| owner.as_str() == window && id.as_str() != command_id)
            .map(|(id, _)| id.clone()).collect();
        for id in superseded {
            self.selection_intents.remove(&id);
            self.pending.remove(&id);
        }
        self.selection_intents.insert(command_id.into(), window.into());
        true
    }

    pub fn cancel(&mut self, workspace: &mut Workspace, command_id: &str, reason: Cancellation<'_>) -> (bool, Vec<Op>) {
        self.selection_intents.remove(command_id);
        if self.pending.get(command_id).is_some_and(|(kind, _)| *kind == CommandKind::Activate) {
            self.pending.remove(command_id);
            return (true, Vec::new());
        }
        let mut ops = Vec::new();
        let selection = match (reason, self.open_selections.remove(command_id)) {
            (Cancellation::Failed { displayed_item }, Some(selection)) => Some((selection, displayed_item)),
            _ => None,
        };
        let cancelled = Self::cancel_open(workspace, command_id, &mut self.map, &mut self.reverse,
                          &mut self.windows, &mut self.pending, selection, &mut ops);
        (cancelled, ops)
    }

    pub fn settle_close(&mut self, command_id: &str) -> bool {
        if self.pending.get(command_id).is_some_and(|(kind, _)| *kind == CommandKind::Close) {
            self.pending.remove(command_id);
            self.close_undo.remove(command_id);
            true
        } else { false }
    }

    pub fn pending_close_purge(&self, id: &str) -> bool {
        self.close_undo.values().any(|close| close.undo.iter().any(|(op, _)|
            matches!(op, Op::Put(Record::HistoryPurge { id: purge, .. }) if purge == id)))
    }

    pub fn cancel_close(&mut self, workspace: &mut Workspace, command_id: &str) -> (bool, Vec<Op>) {
        let Some((CommandKind::Close, item)) = self.pending.get(command_id).cloned() else {
            return (false, Vec::new());
        };
        if workspace.item_profile_is_blocked(&item) { return (self.settle_close(command_id), Vec::new()); }
        let Some(saved) = self.close_undo.remove(command_id) else {
            return (self.settle_close(command_id), Vec::new());
        };
        self.pending.remove(command_id);
        let current = workspace.to_ops();
        let mut ops = Vec::new();
        let lost_space = saved.space.as_ref().is_some_and(|space| !workspace.spaces.iter().any(|entry| &entry.id == space));
        let destination = lost_space.then(|| {
            let row = workspace.items.get(&item)?;
            let profile = workspace.placement_profile(row);
            workspace.shown_space(saved.window.as_deref().unwrap_or("")).and_then(|id|
                workspace.spaces.iter().find(|space| space.id == id &&
                    workspace.destination_space(row, &space.today, row.profile_id, profile.as_ref(), true).is_some()))
                .or_else(|| workspace.fallback_today(row, row.profile_id, profile.as_ref(), None))
                .map(|space| space.today.clone())
        }).flatten();
        for (expected, mut undo) in saved.undo {
            if saved.bulk {
                if let Op::Put(Record::Window(before)) = &undo {
                    let Some(mut state) = workspace.windows.get(&before.id).cloned() else { continue };
                    let Op::Put(Record::Window(after)) = &expected else { continue };
                    if before.selected.as_deref() == Some(&item) && state.selected == after.selected {
                        state.selected = Some(item.clone());
                        state.selection_writes.current = before.selection_writes.current;
                        state.selection_writes.previous = before.selection_writes.previous.clone();
                    }
                    if before.history.contains(&item) && !state.history.contains(&item) {
                        let index = before.history.iter().position(|id| id == &item).unwrap().min(state.history.len());
                        state.history.insert(index, item.clone());
                    }
                    if workspace.windows.get(&state.id) != Some(&state) {
                        let op = Op::Put(Record::Window(state));
                        workspace.apply(&op);
                        ops.push(op);
                    }
                    continue;
                }
                if let (Some(today), Op::Put(Record::Item(row))) = (&destination, &mut undo) {
                    if row.id != item { continue; }
                    row.membership.parent = Some(today.clone());
                    row.membership.previous_parent = None;
                    row.membership.order = crate::order::key_between(workspace.children(today).last().map(|row| row.membership.order.as_str()), None);
                }
            }
            let (kind, id) = match &expected {
                Op::Put(record) => (record.kind(), record.id()),
                Op::Delete(kind, id) => (*kind, id.clone()),
            };
            let actual = current.iter().find(|op| matches!(op, Op::Put(record) if record.kind() == kind && record.id() == id));
            // A later edit must not be overwritten by the refused close's rollback.
            if actual == Some(&expected) || (actual.is_none() && matches!(expected, Op::Delete(..))) {
                if let (Op::Put(Record::Item(root)), Op::Put(Record::Item(before))) = (&expected, &undo)
                    && root.id != item && matches!(root.kind, ItemKind::Split { .. })
                    && let Some(root_archive) = &root.archive
                    && before.archive.is_none() {
                    let others: Vec<_> = workspace.outline_entries(&root.id).into_iter().filter(|(_, row, _)| row.id != item
                        && matches!(row.kind, ItemKind::Tab { .. })
                        && workspace.ancestors(&row.id).take_while(|ancestor| ancestor.id != root.id)
                            .all(|ancestor| matches!(ancestor.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)))
                        .map(|(_, row, _)| row.clone()).collect();
                    for mut row in others {
                        let previous = Op::Put(Record::Item(row.clone()));
                        let mut info = root_archive.clone();
                        info.group = Some(root.id.clone());
                        row.lifecycle = root.lifecycle;
                        row.lifecycle_changed_at = root.lifecycle_changed_at;
                        row.archive = Some(info);
                        let op = Op::Put(Record::Item(row.clone()));
                        for (command, (kind, pending)) in &self.pending {
                            if *kind == CommandKind::Close && pending == &row.id
                                && let Some(saved) = self.close_undo.get_mut(command) {
                                saved.undo.push((op.clone(), previous.clone()));
                            }
                        }
                        workspace.apply(&op);
                        ops.push(op);
                    }
                }
                workspace.apply(&undo);
                ops.push(undo);
            }
        }
        if workspace.items.get(&item).is_some_and(|item| item.lifecycle == Lifecycle::Open)
            && !workspace.is_archived(&item)
            && !self.map.contains_key(&item) && !self.reverse.contains_key(&saved.live) {
            self.map.insert(item.clone(), saved.live.clone());
            self.reverse.insert(saved.live.clone(), item);
            if let Some(window) = saved.window { self.windows.insert(saved.live, window); }
        }
        (true, ops)
    }

    fn cancel_open(
        workspace: &mut Workspace,
        command_id: &str,
        map: &mut HashMap<Id, Id>,
        reverse: &mut HashMap<Id, Id>,
        windows: &mut HashMap<Id, Id>,
        pending: &mut HashMap<Id, (CommandKind, Id)>,
        selection: Option<(OpenSelection, Option<&str>)>,
        ops: &mut Vec<Op>,
    ) -> bool {
        let Some((CommandKind::Open, item)) = pending.get(command_id).cloned() else {
            return false;
        };
        pending.remove(command_id);
        if map.get(&item).is_some_and(|live| live == command_id) {
            map.remove(&item);
        }
        if reverse.get(command_id) == Some(&item) {
            reverse.remove(command_id);
        }
        windows.remove(command_id);
        if !map.contains_key(&item)
            && !pending.values().any(|(kind, id)| *kind == CommandKind::Open && id == &item) {
            if let Some(tab) = workspace.items.get_mut(&item).filter(|tab|
                matches!(tab.kind, ItemKind::Tab { .. }) && tab.lifecycle == Lifecycle::Open) {
                tab.lifecycle = Lifecycle::Unloaded;
                ops.push(Op::Put(Record::Item(tab.clone())));
                if let Some((selection, displayed_item)) = selection {
                    ops.extend(Self::cancel_open_selection(workspace, &item, selection, displayed_item));
                }
            }
        }
        true
    }

    fn cancel_open_selection(workspace: &mut Workspace, item: &str, mut selection: OpenSelection, displayed_item: Option<&str>) -> Vec<Op> {
        let Some(mut state) = workspace.windows.get(&selection.window).cloned() else { return Vec::new(); };
        let mut changed = false;
        if state.selected.as_deref() == Some(item) && state.selection_writes.current == selection.write {
            let previous = selection.previous.filter(|(id, _)| Some(id.as_str()) == displayed_item
                && workspace.shown_space(&state.id).is_some_and(|space| workspace.is_in_space(id, space))
                && workspace.items.get(id).is_some_and(|row| row.lifecycle == Lifecycle::Open));
            let (selected, write) = previous.map_or((None, 0), |(id, write)| (Some(id), write));
            state.selected = selected;
            state.selection_writes.current = write;
            state.selection_writes.previous = None;
            changed = true;
        }
        for (space, remembered) in &mut state.departure_selections {
            if remembered.as_deref() == Some(item) && state.selection_writes.departures.get(space) == Some(&selection.write) {
                if let Some((prior, write)) = selection.departures.remove(space) {
                    *remembered = prior;
                    state.selection_writes.departures.insert(space.clone(), write);
                } else {
                    *remembered = None;
                    state.selection_writes.departures.remove(space);
                }
                changed = true;
            }
        }
        if !changed { return Vec::new(); }
        state.changed_at = workspace.lifecycle_time();
        let op = Op::Put(Record::Window(state));
        workspace.apply(&op);
        vec![op]
    }

    /// Activates a live tab. The selection is recorded when the engine's transaction
    /// confirms it, not here: the strips are the one report of which tab is active.
    pub fn activate(&mut self, workspace: &Workspace, item: &str) -> Result<Command, LiveError> {
        if workspace.item_profile_is_blocked(item) { return Err(LiveError("the tab's profile has been deleted".into())); }
        self.map.get(item).ok_or_else(|| LiveError(format!("item {item} has no live tab")))?;
        Ok(Command { id: self.fresh_command_id(workspace), kind: CommandKind::Activate, item: item.into(), url: None, target_window: None })
    }

    /// Closes a live tab. The lifecycle change rides the ⌘W rule's own ops — a Today tab
    /// closes, a pinned or favorite row unloads and keeps its place, and the successor is
    /// selected by the selection history — and is committed before the command is
    /// returned (§5.2).
    pub fn close(&mut self, workspace: &mut Workspace, item: &str) -> Result<(Vec<Op>, Command), LiveError> {
        self.finish(workspace, item, false)
    }

    pub fn close_split(&mut self, workspace: &mut Workspace, split: &str) -> Result<(Vec<Op>, Vec<(Id, Command)>), LiveError> {
        self.finish_split(workspace, split, false)
    }

    pub fn archive_split(&mut self, workspace: &mut Workspace, split: &str) -> Result<(Vec<Op>, Vec<(Id, Command)>), LiveError> {
        self.finish_split(workspace, split, true)
    }

    fn finish_split(&mut self, workspace: &mut Workspace, split: &str, archive: bool) -> Result<(Vec<Op>, Vec<(Id, Command)>), LiveError> {
        workspace.check_tree().map_err(LiveError)?;
        if !workspace.items.get(split).is_some_and(|item| matches!(item.kind, ItemKind::Split { .. })) {
            return Err(LiveError(format!("item {split} is not a split")));
        }
        let before = workspace.clone();
        let items = workspace.outline_entries(split).into_iter()
            .filter(|(_, child, _)| matches!(child.kind, ItemKind::Tab { .. }))
            .map(|(_, child, _)| child.id.clone()).collect();
        let ops = if archive { workspace.archive_item(split)? } else { workspace.close_item(split)? };
        let commands = self.close_targets(workspace, &before, &ops, items);
        Ok((ops, commands))
    }

    pub fn archive(&mut self, workspace: &mut Workspace, item: &str) -> Result<(Vec<Op>, Command), LiveError> {
        self.finish(workspace, item, true)
    }

    /// Archive Today rows and, in the same step, register a Close for every mapped live row
    /// it archives — the way `close_split` does — so the engine's replies name commands that
    /// are in flight (apply drops a reply whose command is not pending). The caller closes the
    /// returned live tabs with the commands' ids.
    pub fn archive_today(&mut self, workspace: &mut Workspace, space: &str, below: Option<&str>) -> Result<(Vec<Op>, Vec<(Id, Command)>, crate::edit::ClearTodayBatch), LiveError> {
        let before = workspace.clone();
        let (ops, batch) = workspace.archive_today(space, below)?;
        let targets = self.close_archived(workspace, &before, &ops);
        Ok((ops, targets, batch))
    }

    pub fn auto_archive(&mut self, workspace: &mut Workspace, now: u64, media: Vec<Id>) -> Result<(Vec<Op>, Vec<(Id, Command)>), LiveError> {
        if workspace.is_private() { return Ok((Vec::new(), Vec::new())); }
        let before = workspace.clone();
        let active = workspace.archive_protection(media.iter().filter(|id|
            workspace.items.get(*id).is_some_and(|item| item.lifecycle == Lifecycle::Open)));
        let mut ops = workspace.auto_archive_except(now, active.union(&self.previous_media).cloned().collect())?;
        ops.extend(workspace.refresh_today(now, &active, &self.previous_media));
        self.previous_media = active;
        let targets = self.close_archived(workspace, &before, &ops);
        Ok((ops, targets))
    }

    pub fn delete_space(&mut self, workspace: &mut Workspace, space: &str) -> Result<(Vec<Op>, Vec<(Id, Command)>), LiveError> {
        if workspace.is_private() { return Err(LiveError("operation unavailable in a private workspace".into())); }
        let before = workspace.clone();
        let ops = workspace.delete_space(space)?;
        let targets = self.close_archived(workspace, &before, &ops);
        Ok((ops, targets))
    }

    fn close_archived(&mut self, workspace: &Workspace, before: &Workspace, ops: &[Op]) -> Vec<(Id, Command)> {
        let tree = std::cell::LazyCell::new(|| crate::model::SidebarTree::new(before));
        let mut seen = HashSet::new();
        let mut items = Vec::new();
        for op in ops {
            let id = match op {
                Op::Put(Record::Item(item)) if workspace.is_archived(&item.id) => &item.id,
                Op::Delete(crate::model::Kind::Item, id) if workspace.is_private() => id,
                _ => continue,
            };
            items.extend(std::iter::once(id).chain(tree.outline_entries(id).into_iter().map(|(_, item, _)| &item.id))
                .filter(|id| self.map.contains_key(*id) && !before.is_archived(id)
                    && (!workspace.items.contains_key(*id) || workspace.is_archived(id)) && seen.insert((*id).clone())).cloned());
        }
        self.close_targets(workspace, before, ops, items)
    }

    fn close_targets(&mut self, workspace: &Workspace, before: &Workspace, ops: &[Op], items: Vec<Id>) -> Vec<(Id, Command)> {
        let mut targets = Vec::new();
        let closing: HashSet<_> = items.iter().filter(|id| self.map.contains_key(*id)).collect();
        self.pending.retain(|_, (kind, item)| *kind != CommandKind::Activate || !closing.contains(item));
        self.selection_intents.retain(|id, _| self.pending.contains_key(id));
        if closing.is_empty() { return targets; }
        let inverse = Self::close_inverse(&before.to_ops(), &workspace.to_ops(), ops);
        let mut rows = HashMap::new();
        let mut local: HashMap<_, Vec<usize>> = HashMap::new();
        let mut windows = Vec::new();
        for (index, (expected, _)) in inverse.iter().enumerate() {
            #[cfg(feature = "test-counts")]
            CLOSE_UNDO_PROBES.set(CLOSE_UNDO_PROBES.get() + 1);
            match expected {
                Op::Put(Record::Item(row)) => { rows.insert(&row.id, index); }
                Op::Delete(crate::model::Kind::Item, id) => { rows.insert(id, index); }
                Op::Put(Record::HistoryPurge { item, .. } | Record::HistoryProfile { item, .. } | Record::LastSelected { item, .. })
                | Op::Delete(crate::model::Kind::LastSelected, item) => local.entry(item).or_default().push(index),
                Op::Put(Record::Window(_)) => windows.push(index),
                _ => {}
            }
        }
        for item in items {
            let Some(live) = self.map.remove(&item) else { continue };
            self.reverse.remove(&live);
            let window = self.windows.remove(&live);
            let command = Command { id: self.fresh_command_id(workspace), kind: CommandKind::Close, item: item.clone(), url: None, target_window: None };
            let mut indices = local.remove(&item).unwrap_or_default();
            indices.extend(&windows);
            indices.extend(before.ancestors(&item)
                .filter(|row| row.id == item || matches!(row.kind, ItemKind::Split { .. }))
                .filter_map(|row| rows.get(&row.id)));
            indices.sort_unstable();
            let mut undo: Vec<_> = indices.into_iter().map(|index| inverse[index].clone()).collect();
            let space = before.space_of(&item).map(|space| space.id.clone());
            if space.as_ref().is_some_and(|id| !workspace.spaces.iter().any(|space| &space.id == id))
                && !undo.iter().any(|(expected, _)| matches!(expected, Op::Put(Record::Item(row)) if row.id == item)) {
                undo.push((Op::Put(Record::Item(workspace.items[&item].clone())), Op::Put(Record::Item(before.items[&item].clone()))));
            }
            self.close_undo.insert(command.id.clone(), CancelledClose { live: live.clone(), window, undo, bulk: true, space });
            self.pending.insert(command.id.clone(), (CommandKind::Close, item));
            targets.push((live, command));
        }
        targets
    }

    fn close_inverse(before: &[Op], after: &[Op], ops: &[Op]) -> Vec<(Op, Op)> {
        fn index(records: &[Op]) -> HashMap<(crate::model::Kind, Id), &Op> {
            let mut rows = HashMap::with_capacity(records.len());
            for op in records {
                if let Op::Put(record) = op {
                    rows.entry((record.kind(), record.id())).or_insert(op);
                }
            }
            rows
        }

        let (before, after) = (index(before), index(after));
        let mut seen = HashSet::new();
        let mut undo = Vec::new();
        for op in ops {
            let key = match op {
                Op::Put(record) => (record.kind(), record.id()),
                Op::Delete(kind, id) => (*kind, id.clone()),
            };
            if !seen.insert(key.clone()) { continue; }
            let lookup = |rows: &HashMap<_, &Op>| rows.get(&key).copied().cloned()
                .unwrap_or_else(|| Op::Delete(key.0, key.1.clone()));
            undo.push((lookup(&after), lookup(&before)));
        }
        undo
    }

    fn finish(&mut self, workspace: &mut Workspace, item: &str, archive: bool) -> Result<(Vec<Op>, Command), LiveError> {
        let live = self.map.get(item).cloned().ok_or_else(|| LiveError(format!("item {item} has no live tab")))?;
        // restore_item changes placement and cannot undo the close's selection/history ops.
        let before = workspace.to_ops();
        let ops = if archive { workspace.archive_item(item)? } else { workspace.close_item(item)? };
        let after = workspace.to_ops();
        let undo = Self::close_inverse(&before, &after, &ops);
        self.map.remove(item);
        self.reverse.remove(&live);
        let window = self.windows.remove(&live);
        let command = Command {
            id: self.fresh_command_id(workspace), kind: CommandKind::Close,
            item: item.into(), url: None, target_window: None,
        };
        self.pending.insert(command.id.clone(), (CommandKind::Close, item.into()));
        self.close_undo.insert(command.id.clone(), CancelledClose { live, window, undo, bulk: false, space: None });
        Ok((ops, command))
    }

    /// Applies one engine transaction and returns the workspace ops (lifecycle, adopted
    /// rows, selection) as one storage batch, beside the commands the transaction calls
    /// for. The workspace and the maps commit only when the transaction is accepted: a
    /// dropped one leaves both exactly as they were.
    pub fn apply(&mut self, workspace: &mut Workspace, transaction: Transaction) -> (Vec<Op>, ApplyOutcome) {
        let mut outcome = ApplyOutcome::default();
        if transaction.off_the_record != workspace.is_private() || transaction.strips.iter().flat_map(|strip| &strip.tabs).any(|tab| tab.off_the_record != transaction.off_the_record) {
            outcome.error = Some(LiveError("transaction privacy mismatch".into()));
            return (Vec::new(), outcome);
        }
        if !workspace.profile_deletions.is_empty() && transaction.strips.iter().flat_map(|strip| &strip.tabs)
            .any(|tab| workspace.profile_deletions.contains_key(tab.profile.directory())) {
            self.dropped += 1;
            return (Vec::new(), outcome);
        }
        if workspace.is_private() && transaction.strips.iter().flat_map(|strip| &strip.tabs).any(|tab| workspace.spaces.first().is_none_or(|space| space.profile != tab.profile)) {
            outcome.error = Some(LiveError("private profile mismatch".into()));
            return (Vec::new(), outcome);
        }
        match self.epoch {
            Some(current) if transaction.epoch < current => { self.dropped += 1; return (Vec::new(), outcome); }
            Some(current) if transaction.epoch == current => {
                if transaction.rev <= self.last_rev { self.dropped += 1; return (Vec::new(), outcome); }
            }
            // A new epoch must arrive as a full snapshot.
            _ if transaction.rev != 0 => { self.dropped += 1; return (Vec::new(), outcome); }
            _ => {},
        }
        // A completion must name a command that is still in flight.
        if let Cause::Command(id) = &transaction.cause {
            if !self.pending.contains_key(id) {
                self.dropped += 1;
                return (Vec::new(), outcome);
            }
        }
        let is_new_epoch = self.epoch != Some(transaction.epoch);
        if !is_new_epoch { self.last_rev = transaction.rev; }

        let mut windows = HashSet::new();
        let mut lives = HashSet::new();
        let mut items = HashSet::new();
        if transaction.strips.iter().any(|strip| {
            !windows.insert(&strip.window) || strip.tabs.iter().any(|tab| {
                !lives.insert(&tab.live_id) || tab.item.as_ref().is_some_and(|item| !items.insert(item))
            })
        }) || transaction.strips.iter().flat_map(|strip| &strip.tabs).any(|tab| {
            tab.item.as_deref().and_then(|id| workspace.item_profile(id))
                .is_some_and(|profile| profile != &tab.profile)
        }) {
            self.dropped += 1;
            outcome.applied = false;
            return (Vec::new(), outcome);
        }
        self.epoch = Some(transaction.epoch);
        self.last_rev = transaction.rev;
        outcome.applied = true;

        // Validate and compute on clones; the workspace and the maps commit only when the
        // transaction is accepted (the way auto_archive commits) — a dropped one leaves
        // both exactly as they were.
        let mut next = workspace.clone();
        let mut next_map = self.map.clone();
        let mut next_reverse = self.reverse.clone();
        let mut next_windows = self.windows.clone();
        let mut next_pending = self.pending.clone();
        let mut next_intents = self.selection_intents.clone();
        let mut ops = Vec::new();

        if is_new_epoch {
            self.discarded.clear();
            // A new epoch clears the commands in flight, and the map is rebuilt from the
            // snapshot, not merged.
            next_pending.clear();
            next_intents.clear();
            next_map.clear();
            next_reverse.clear();
            next_windows.clear();
            // §5.2: the workspace is the authority; the snapshot is the engine's tab set.
            // Engine tabs whose item is closed, archived or deleted come back as close
            // commands and are never adopted; tabs with no item are adopted into Today of
            // the strip's shown space in this transaction; workspace-open rows the engine
            // lacks become unloaded.
            let mut seen: HashSet<Id> = HashSet::new();
            let mut claimed_lives: HashSet<Id> = HashSet::new();
            let mut close_seen: HashSet<Id> = HashSet::new();
            let mut adopted_for: HashMap<Id, Id> = HashMap::new();
            for strip in &transaction.strips {
                for tab in &strip.tabs {
                    match &tab.item {
                        Some(item) => match next.items.get(item) {
                            Some(existing) if matches!(existing.kind, ItemKind::Tab { .. })
                                && !next.is_archived(item)
                                && !claimed_lives.contains(&tab.live_id) && !seen.contains(item) => {
                                seen.insert(item.clone());
                                claimed_lives.insert(tab.live_id.clone());
                                // The engine owns which tabs exist: a row it reports live
                                // is open from here on.
                                if existing.lifecycle == Lifecycle::Unloaded {
                                    let mut changed = existing.clone();
                                    changed.lifecycle = Lifecycle::Open;
                                    changed.lifecycle_changed_at = next.lifecycle_time();
                                    ops.push(Op::Put(Record::Item(changed)));
                                }
                            }
                            _ => {
                                if close_seen.insert(item.clone()) {
                                    let command = Command {
                                        id: self.fresh_command_id(&next), kind: CommandKind::Close,
                                        item: item.clone(), url: None, target_window: None,
                                    };
                                    next_pending.insert(command.id.clone(), (command.kind, command.item.clone()));
                                    outcome.commands.push(command);
                                }
                            }
                        }
                        None => {
                            if claimed_lives.contains(&tab.live_id) { continue; }
                            if let Some((mut adopt_ops, id)) = Self::adopt(&mut next, &strip.window, &tab.profile, strip.active.is_none() && strip.tabs.len() == 1) {
                                ops.append(&mut adopt_ops);
                                outcome.adopted.push((tab.live_id.clone(), id.clone()));
                                adopted_for.insert(tab.live_id.clone(), id.clone());
                                seen.insert(id);
                                claimed_lives.insert(tab.live_id.clone());
                            }
                        }
                    }
                }
            }
            // The map is rebuilt from the snapshot claims, not merged: the epoch changed.
            for strip in &transaction.strips {
                for tab in &strip.tabs {
                    // An adopted tab's strip carries no item; the item the adoption wrote
                    // for it is what the map now names.
                    let item = tab.item.as_ref().or_else(|| adopted_for.get(&tab.live_id));
                    if let Some(item) = item {
                        if seen.contains(item) && !next_map.contains_key(item) && !next_reverse.contains_key(&tab.live_id) {
                            next_map.insert(item.clone(), tab.live_id.clone());
                            next_reverse.insert(tab.live_id.clone(), item.clone());
                            next_windows.insert(tab.live_id.clone(), strip.window.clone());
                        }
                    }
                }
            }
            for item in &next.items.values().cloned().collect::<Vec<_>>() {
                if matches!(item.kind, ItemKind::Tab { .. }) && matches!(item.lifecycle, Lifecycle::Open)
                    && !seen.contains(&item.id) && !next.is_archived(&item.id) {
                    let mut changed = item.clone();
                    changed.lifecycle = Lifecycle::Unloaded;
                    changed.lifecycle_changed_at = next.lifecycle_time();
                    ops.push(Op::Put(Record::Item(changed)));
                }
            }
            for op in &ops { next.apply(op); }
            Self::update_metadata(&mut next, &transaction.strips, &next_reverse, &mut ops);
            // The strips' active tab is Chrome's report of the selection; recorded for the
            // mapped rows of each window.
            for strip in &transaction.strips {
                if let Some(active) = &strip.active {
                    if let Some(item) = next_reverse.get(active).cloned() {
                        if Self::selection_allowed(&next, &next_map, &next_windows, &strip.window, false) {
                          if let Ok(mut selection_ops) = next.record_active(&strip.window, &item, next.lifecycle_time()) {
                            ops.append(&mut selection_ops);
                          }
                        }
                    }
                }
            }
            outcome.adopted.retain(|(live, _)| next_reverse.contains_key(live));
            // Commit the reconcile in one step, like the within-epoch path does.
            *workspace = next;
            self.map = next_map;
            self.reverse = next_reverse;
            self.windows = next_windows;
            self.pending = next_pending;
            self.open_selections.clear();
            self.close_undo.clear();
            self.selection_intents = next_intents;
            return (ops, outcome);
        }

        // Windows the transaction carries: the gone pass is limited to them, so a
        // transaction naming one window leaves the other windows' tabs alone. A closed
        // window arrives as an empty strip.
        let carried: HashSet<&Id> = transaction.strips.iter().map(|strip| &strip.window).collect();
        let reported: HashSet<&Id> = transaction.strips.iter()
            .flat_map(|strip| strip.tabs.iter().map(|tab| &tab.live_id)).collect();
        let intent = if let Cause::Command(id) = &transaction.cause {
            next_intents.remove(id).and_then(|window| self.pending.get(id).map(|(_, item)| (window, item.clone())))
        } else { None };
        if let Cause::Command(id) = &transaction.cause {
            if !reported.contains(id) && next_pending.get(id).is_some_and(|(kind, _)| *kind == CommandKind::Open) {
                let selection = self.open_selections.get(id).cloned().map(|selection| {
                    let displayed_item = transaction.strips.iter().find(|strip| strip.window == selection.window)
                        .and_then(|strip| strip.active.as_ref())
                        .and_then(|active| self.reverse.get(active)).map(String::as_str);
                    (selection, displayed_item)
                });
                Self::cancel_open(&mut next, id, &mut next_map, &mut next_reverse,
                                  &mut next_windows, &mut next_pending, selection, &mut ops);
            } else {
                next_pending.remove(id);
            }
        }
        let claimed_items: HashSet<&Id> = transaction.strips.iter()
            .flat_map(|strip| strip.tabs.iter().filter_map(|tab| tab.item.as_ref())).collect();
        let pending_opens: HashSet<&Id> = self.pending.iter()
            .filter(|(_, (kind, _))| *kind == CommandKind::Open).map(|(_, (_, item))| item).collect();
        let pending_closes: HashSet<&Id> = self.pending.iter()
            .filter(|(_, (kind, _))| *kind == CommandKind::Close).map(|(_, (_, item))| item).collect();

        // A mapped live tab the strips no longer carry leaves the map for every cause;
        // a Chrome-caused one also closes its row with the ⌘W rule — whose ops select
        // the successor by the selection history — and returns an activate for that
        // successor instead of trusting Chrome's next active tab.
        let mut gone: Vec<(Id, Id)> = self.reverse.iter()
            .filter(|(live, item)| !reported.contains(*live) && !claimed_items.contains(*item)
                && !pending_opens.contains(*item)
                && next_windows.get(*live).is_some_and(|window| carried.contains(window)))
            .map(|(live, item)| (live.clone(), item.clone())).collect();
        gone.sort();
        let mut changed_windows: HashSet<Id> = HashSet::new();
        for (live, item) in gone {
            let window = next_windows.get(&live).cloned();
            next_map.remove(&item);
            next_reverse.remove(&live);
            next_windows.remove(&live);
            // A row that left the map cannot answer an Activate any more, and the engine may
            // swallow one without replying (no contents, or a tab closed in between). Drop the
            // in-flight ones for the row, so a reopened row is not silenced by a stale entry.
            next_pending.retain(|_, (kind, pending)| !(*kind == CommandKind::Activate && pending == &item));
            if transaction.cause == Cause::Chrome {
                if let Some(window) = window {
                    let before = next.selected(&window).map(str::to_string);
                    if let Ok(mut close_ops) = next.close_item(&item) {
                        ops.append(&mut close_ops);
                        let after = next.selected(&window).map(str::to_string);
                        if after != before {
                            // The closed tab was the active one: the rule's successor is
                            // the answer, and Chrome's next active tab is not recorded
                            // for this window.
                            changed_windows.insert(window.clone());
                            if let Some(successor) = after {
                                outcome.commands.push(self.reactivate(&next, &mut next_pending, &window, &successor));
                            }
                        }
                    }
                }
            }
        }

        // The strips' mappings join the map; one live tab per item and one item per live
        // tab, so a transaction that would double-map is dropped whole (its rev stays
        // consumed). A tab whose item has a pending close is left alone — no re-map, no
        // re-selection, no second close. A tab with no item is adopted in this
        // transaction, the same way the snapshot adopts it.
        for strip in &transaction.strips {
            for tab in &strip.tabs {
                let Some(item) = &tab.item else {
                    let id = if let Some(id) = next_reverse.get(&tab.live_id) {
                        id.clone()
                    } else {
                        let Some((mut adopt_ops, id)) = Self::adopt(&mut next, &strip.window, &tab.profile, strip.active.is_none() && strip.tabs.len() == 1) else { continue; };
                        ops.append(&mut adopt_ops);
                        next_map.insert(id.clone(), tab.live_id.clone());
                        next_reverse.insert(tab.live_id.clone(), id.clone());
                        id
                    };
                    next_windows.insert(tab.live_id.clone(), strip.window.clone());
                    outcome.adopted.push((tab.live_id.clone(), id));
                    continue;
                };
                // A pending close is in flight for the item: no re-map, no re-selection,
                // no second close until the engine's completion lands.
                if pending_closes.contains(item) || self.discarded.contains_key(&tab.live_id) { continue; }
                match next.items.get(item) {
                    Some(existing) if matches!(existing.kind, ItemKind::Tab { .. })
                        && !next.is_archived(item) => {}
                    _ => {
                        if !outcome.commands.iter().any(|c| c.kind == CommandKind::Close && c.item == *item) {
                            let command = Command {
                                id: self.fresh_command_id(&next), kind: CommandKind::Close,
                                item: item.clone(), url: None, target_window: None,
                            };
                            next_pending.insert(command.id.clone(), (command.kind, command.item.clone()));
                            outcome.commands.push(command);
                        }
                        continue;
                    }
                }
                if next_reverse.get(&tab.live_id).is_some_and(|current| current != item)
                    || next_map.get(item).is_some_and(|current| current != &tab.live_id) {
                    self.dropped += 1;
                    return (Vec::new(), ApplyOutcome::default());
                }
                let previous = next_map.insert(item.clone(), tab.live_id.clone());
                if let Some(previous) = previous {
                    next_reverse.remove(&previous);
                    next_windows.remove(&previous);
                }
                let previous_item = next_reverse.insert(tab.live_id.clone(), item.clone());
                if let Some(previous_item) = previous_item {
                    next_map.remove(&previous_item);
                }
                next_windows.insert(tab.live_id.clone(), strip.window.clone());
            }
        }
        for strip in &transaction.strips {
            if matches!(transaction.cause, Cause::Engine) || changed_windows.contains(&strip.window) { continue; }
            let target = intent.as_ref().filter(|(window, _)| *window == strip.window)
                .and_then(|(_, item)| next_map.get(item)).filter(|live| strip.tabs.iter().any(|tab| tab.live_id == **live)).cloned();
            if let Some(active) = strip.active.as_ref().or(target.as_ref()) {
                if let Some(item) = next_reverse.get(active).cloned() {
                    let opened_active = matches!(&transaction.cause, Cause::Command(id) if id == active
                        && self.pending.get(id).is_some_and(|(kind, _)| *kind == CommandKind::Open));
                    let explicit = opened_active || intent.as_ref().is_some_and(|(window, target)| window == &strip.window && target == &item);
                    if !Self::selection_allowed(&next, &next_map, &next_windows, &strip.window, explicit) { continue; }
                    // A strip can arrive after the window showed another space: a selection
                    // made before the switch completes late, and its active tab belongs to
                    // the space the window no longer shows. Recording it would select a row
                    // outside the shown space, leaving the page empty; the strip's other
                    // effects (map, metadata) stand.
                    let shown_space = next.shown_space(&strip.window).map(str::to_string);
                    let in_shown_space = shown_space.as_deref()
                        .is_none_or(|space| next.is_in_space(&item, space));
                    if !in_shown_space {
                        // Chrome's active tab would otherwise stay on the space the window
                        // left, and the page follows Chrome, so the sidebar would name one
                        // row while the other space's page showed. The answer is the close
                        // successor's re-activation of the row the window keeps: the reply
                        // names a tab of the shown space, its strip passes this guard and
                        // records nothing new, so the exchange ends there. Only a selection
                        // the window shows is re-activated; one outside it is left for the
                        // next strip of its own space to record. A strip that still names the
                        // off-space tab while the Activate is in flight finds the in-flight
                        // entry and asks for nothing, so a run of Chrome strips does not mint
                        // one command each.
                        if let Some(selected) = next.selected(&strip.window).map(str::to_string)
                            && shown_space.as_deref().is_some_and(|space| next.is_in_space(&selected, space))
                            && selected != item && next_map.contains_key(&selected)
                            && !outcome.commands.iter().any(|command| {
                                command.kind == CommandKind::Activate && command.item == selected
                            })
                            && !next_pending.values().any(|(kind, pending_item)| {
                                *kind == CommandKind::Activate && pending_item == &selected
                            }) {
                            outcome.commands.push(self.reactivate(&next, &mut next_pending, &strip.window, &selected));
                        }
                        continue;
                    }
                    if next.selected(&strip.window) != Some(item.as_str())
                        || next.items.get(&item).is_some_and(|item| item.lifecycle == Lifecycle::Unloaded) {
                        if let Ok(mut selection_ops) = next.record_active(&strip.window, &item, next.lifecycle_time()) {
                            ops.append(&mut selection_ops);
                        }
                    }
                }
            }
        }

        Self::update_metadata(&mut next, &transaction.strips, &next_reverse, &mut ops);
        next_intents.retain(|id, _| next_pending.contains_key(id));
        self.discarded.retain(|live, window| !carried.contains(window) || reported.contains(live));

        // Commit: the workspace and the maps take the accepted transaction in one step.
        *workspace = next;
        self.map = next_map;
        self.reverse = next_reverse;
        self.windows = next_windows;
        self.pending = next_pending;
        if let Cause::Command(id) = &transaction.cause { self.open_selections.remove(id); }
        self.close_undo.retain(|id, _| self.pending.contains_key(id));
        self.selection_intents = next_intents;
        (ops, outcome)
    }

    fn update_metadata(workspace: &mut Workspace, strips: &[Strip], reverse: &HashMap<Id, Id>, ops: &mut Vec<Op>) {
        for tab in strips.iter().flat_map(|strip| &strip.tabs) {
            let Some(id) = reverse.get(&tab.live_id) else { continue };
            if !workspace.list_for(id).is_some_and(|(_, today)| today) { continue; }
            let Some(mut item) = workspace.items.get(id).cloned() else { continue };
            let ItemKind::Tab { url, saved_title } = &mut item.kind else { continue };
            let mut changed = false;
            if let Some(next) = tab.url.as_ref().filter(|next| !next.is_empty()) {
                if (url.is_empty() || tab.navigated) && *url != *next { *url = next.clone(); changed = true; }
            }
            if let Some(next) = tab.title.as_ref().filter(|_| tab.url.as_ref() == Some(url)) {
                let next = (!next.is_empty()).then(|| next.clone());
                if *saved_title != next { *saved_title = next; changed = true; }
            }
            if changed {
                let op = Op::Put(Record::Item(item));
                workspace.apply(&op);
                ops.push(op);
            }
        }
    }

    /// Adopts an itemless engine tab: one open row at the end of the shown space's Today,
    /// membership in the same transaction (§5.2). The engine owns the tab's url until
    /// Chrome reports a navigation, so the core's copy stays empty.
    fn adopt(workspace: &mut Workspace, window: &str, profile: &Profile, sole_inactive: bool) -> Option<(Vec<Op>, Id)> {
        let space_id = workspace.recent_space_for_profile(window, profile)?.to_string();
        let today = workspace.spaces.iter().find(|space| space.id == space_id).map(|space| space.today.clone())?;
        let id = Self::fresh_item_id(workspace);
        let order = crate::order::key_between(
            workspace.children(&today).last().map(|item| item.membership.order.as_str()), None);
        let item = Item {
            id: id.clone(),
            profile_id: workspace.logical_profile_id(profile.directory()),
            membership: Membership { parent: Some(today), order, hlc: Default::default(), previous_parent: None },
            title: None,
            kind: ItemKind::Tab { url: String::new(), saved_title: None },
            lifecycle: Lifecycle::Open,
            lifecycle_changed_at: workspace.lifecycle_time(), archive: None,
        };
        let op = Op::Put(Record::Item(item));
        workspace.apply(&op);
        let mut ops = vec![op];
        if workspace.is_private() && sole_inactive && workspace.selected(window).is_none() {
            if let Ok(selection) = workspace.record_active(window, &id, workspace.lifecycle_time()) {
                ops.extend(selection);
            }
        }
        Some((ops, id))
    }
}

#[test]
fn close_inverse_matches_the_first_change_in_random_workspaces() {
    let mut seed = 123u64;
    let mut pick = |n| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 32) as usize % n
    };
    for _ in 0..128 {
        let mut ws = Workspace::default();
        ws.create_space("w", "Keep", "keep").unwrap();
        ws.create_space("w", "Home", "home").unwrap();
        ws.create_folder("folder", "Folder", "home:pinned", 0, &[])
            .unwrap();
        let mut previous: Option<Id> = None;
        for i in 0..(3 + pick(16)) {
            ws.create_tab("w", &format!("https://t{i}.test")).unwrap();
            let id = ws.selected("w").unwrap().to_owned();
            match pick(5) {
                0 => {
                    ws.move_item(&id, "folder", 0, false).unwrap();
                }
                1 => {
                    ws.archive_item(&id).unwrap();
                }
                2 if previous.is_some() => {
                    ws.make_split(
                        &id,
                        &previous.take().unwrap(),
                        crate::model::SplitSide::Right,
                    )
                    .unwrap();
                }
                _ => previous = Some(id),
            }
        }
        let before = ws.to_ops();
        let mut ops = if pick(2) == 0 {
            ws.clear_today("home").unwrap().0
        } else {
            ws.delete_space("home").unwrap()
        };
        let after = ws.to_ops();
        ops.extend_from_within(..);
        let mut expected = Vec::new();
        for op in &ops {
            let (kind, id) = match op {
                Op::Put(record) => (record.kind(), record.id()),
                Op::Delete(kind, id) => (*kind, id.clone()),
            };
            let lookup = |records: &[Op]| {
                records.iter().find(|op| matches!(op, Op::Put(record) if record.kind() == kind && record.id() == id)).cloned()
                .unwrap_or_else(|| Op::Delete(kind, id.clone()))
            };
            let change = (lookup(&after), lookup(&before));
            if !expected.contains(&change) {
                expected.push(change);
            }
        }
        assert_eq!(Live::close_inverse(&before, &after, &ops), expected);
    }
}

#[test]
fn year_of_created_and_adopted_tabs() {
    for adopt in [false, true] {
        for n in [0, 1000, 4000] {
            let mut ws = Workspace::default();
            ws.create_space("w", "Home", "home").unwrap();
            ws.create_tab("w", "https://example.test/").unwrap();
            let mut last = ws.selected("w").unwrap().to_owned();
            if n > 0 {
                ws.items.get_mut(&last).unwrap().membership.order =
                    if adopt { "z".repeat(n) } else { "0".repeat(n - 1) + "1" };
            }
            let mut longest = 0;
            let mut archived = None;
            for _ in 0..365 {
                for _ in 0..100 {
                    let next = if adopt {
                        Live::adopt(&mut ws, "w", &Profile::Default, false).unwrap().1
                    } else {
                        ws.create_tab("w", "https://example.test/").unwrap();
                        ws.selected("w").unwrap().to_owned()
                    };
                    let key = &ws.items[&next].membership.order;
                    assert_eq!(key > &ws.items[&last].membership.order, adopt);
                    longest = longest.max(key.len());
                    assert!(longest <= n + 20);
                    ws.archive_item(&last).unwrap();
                    assert!(ws.is_archived(&last));
                    if let Some(old) = archived.replace(last) {
                        ws.items.remove(&old);
                        ws.last_selected.remove(&old);
                    }
                    ws.history_purges.clear();
                    last = next;
                }
            }
            eprintln!(
                "adopt {adopt} start {n} max {longest} final {}",
                ws.items[&last].membership.order.len()
            );
        }
    }
}
