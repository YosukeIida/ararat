use std::collections::HashSet;

use crate::model::{Id, Item, ItemKind, Kind, Lifecycle, Op, Profile, ProfileDeletionState, Record, Settings, SidebarTree, SplitSide, WindowState, Workspace};

pub const HISTORY_LIMIT: usize = 50;

// The New Tab page a new split pane opens: the same page a fresh window's tab shows.
pub(crate) const NEW_TAB_PAGE: &str = "chrome://newtab/";

// What a split op built, for the caller that opens and focuses the pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitChange {
    pub split: Id,
    pub pane: Id,
}

#[derive(Debug, PartialEq, Eq)]
pub struct EditError(pub String);

#[derive(Debug, Clone)]
pub struct ClearTodayBatch {
    pub space: Id,
    pub items: Vec<crate::model::Item>,
    pub changed_at: u64,
}

impl WindowState {
    pub(crate) fn select(&mut self, id: Option<Id>) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_SELECTION_WRITE: AtomicU64 = AtomicU64::new(1);
        self.selection_writes.previous = self.selected.clone().map(|id| (id, self.selection_writes.current));
        self.selection_writes.current = NEXT_SELECTION_WRITE.fetch_add(1, Ordering::Relaxed);
        if let Some(id) = &id {
            self.history.retain(|entry| entry != id);
            self.history.insert(0, id.clone());
            self.history.truncate(HISTORY_LIMIT);
        }
        self.selected = id;
    }
}

fn insertion_key<T>(rows: &[&T], index: usize, id: &str, position: fn(&T) -> (&str, &str),
    put: fn(&T, String) -> Record) -> Result<(String, Vec<Op>), EditError> {
    use crate::order::key_between;
    if index > rows.len() { return Err(EditError("item index out of range".into())); }
    let (left, right) = rows.split_at(index);
    let before = left.last().map(|row| position(row));
    let after = right.first().map(|row| position(row));
    let lo = before.map(|p| p.0);
    let hi = after.map(|p| p.0);
    let (Some((a, prev)), Some((b, next))) = (before, after) else {
        return Ok((key_between(lo, hi), Vec::new()));
    };
    if a > b { return Err(EditError("neighbours are out of order".into())); }
    if a != b { return Ok((key_between(lo, hi), Vec::new())); }
    if prev < id && id < next { return Ok((a.into(), Vec::new())); }
    let start = left.partition_point(|row| position(row).0 < a);
    let end = right.partition_point(|row| position(row).0 == a);
    let prefix = &left[start..];
    let suffix = &right[..end];
    let mut ops = Vec::new();
    let slots = 2 * (prefix.len() + suffix.len());
    let key = if prefix.len() < suffix.len() {
        let lower = left[..start].last().map(|row| position(row).0);
        let keys = crate::order::between_many(lower, hi, slots);
        for (row, key) in prefix.iter().zip(keys.iter().step_by(2)) {
            ops.push(Op::Put(put(row, key.clone())));
        }
        keys[2 * prefix.len() - 1].clone()
    } else {
        let upper = right.get(end).map(|row| position(row).0);
        let keys = crate::order::between_many(lo, upper, slots);
        for (row, key) in suffix.iter().rev().zip(keys.iter().rev().step_by(2)) {
            ops.push(Op::Put(put(row, key.clone())));
        }
        keys[slots - 2 * suffix.len()].clone()
    };
    Ok((key, ops))
}

impl Workspace {
    pub fn move_pane(&mut self, id: &str, forward: bool) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        self.pane_row(id)?;
        let split = self.pane_split(id).map(|split| split.id.clone())
            .ok_or_else(|| EditError(format!("item {id} is not in a split")))?;
        let children = self.active_children(&split);
        let index = children.iter().position(|item| item.id == id).unwrap();
        let other = if forward { index.checked_add(1).filter(|i| *i < children.len()) } else { index.checked_sub(1) }
            .ok_or_else(|| EditError("pane has no neighbour in that direction".into()))?;
        // Only the moved pane takes a key: between the neighbours it lands between, with a tied
        // seam re-keyed first, so the other members (and the inactive ones) keep their records.
        let mut next = self.clone();
        let ops = next.rekey_pane(id, &split, other)?;
        *self = next;
        Ok(ops)
    }

    pub fn convert_split(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        let mut item = self.items.get(id).filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            .cloned().ok_or_else(|| EditError(format!("item {id} is not an open split")))?;
        let ItemKind::Split { orientation, .. } = &mut item.kind else {
            return Err(EditError(format!("item {id} is not a split")));
        };
        *orientation = match orientation {
            crate::model::Orientation::Horizontal => crate::model::Orientation::Vertical,
            crate::model::Orientation::Vertical => crate::model::Orientation::Horizontal,
        };
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    // The new pane opens the New Tab page. It joins the focused pane's split beside that pane,
    // or wraps the focused row in a new split at the row's place.
    pub fn add_split_pane(&mut self, id: &str, side: SplitSide) -> Result<(Vec<Op>, SplitChange), EditError> {
        self.check_tree().map_err(EditError)?;
        let item = self.pane_row(id)?.clone();
        self.list_for(id).ok_or_else(|| EditError(format!("item {id} is not in a workspace list")))?;
        let now = self.lifecycle_time();
        let mut next = self.clone();
        let (split, index, mut ops) = match next.pane_split(id).map(|split| split.id.clone()) {
            Some(split) => {
                let index = next.active_children(&split).iter().position(|child| child.id == id)
                    .map(|index| if side == SplitSide::Left { index } else { index + 1 })
                    .ok_or_else(|| EditError(format!("item {id} is not a member of its split")))?;
                (split, index, Vec::new())
            }
            None if matches!(item.kind, ItemKind::Split { .. }) => {
                let index = if side == SplitSide::Left { 0 } else { next.active_children(id).len() };
                (id.to_string(), index, Vec::new())
            }
            None => {
                // A lone row: the split takes the row's place and the row its first key.
                let split = next.fresh_id();
                let ops = next.wrap_in_split(id, &split, now)?;
                (split, if side == SplitSide::Left { 0 } else { 1 }, ops)
            }
        };
        let pane = next.fresh_id();
        let tab = crate::model::Item {
            id: pane.clone(), profile_id: next.items[&split].profile_id, title: None,
            kind: ItemKind::Tab { url: NEW_TAB_PAGE.into(), saved_title: None },
            lifecycle: Lifecycle::Open, lifecycle_changed_at: now, archive: None,
            membership: crate::model::Membership {
                parent: None, previous_parent: None, hlc: Default::default(), order: String::new(),
            },
        };
        ops.extend(next.insert_into_split(tab, &split, index)?);
        *self = next;
        Ok((ops, SplitChange { split, pane }))
    }

    // Separate Tab from Split: the pane becomes its own Today row right after the split row (at
    // the top of Today when the split is pinned, since Today is the row list it moves to). A
    // split left with one pane becomes that pane's tab; the split goes in the same transaction.
    pub fn separate_pane(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        if !matches!(self.pane_row(id)?.kind, ItemKind::Tab { .. }) {
            return Err(EditError(format!("item {id} is not a pane")));
        }
        let now = self.lifecycle_time();
        let mut next = self.clone();
        let ops = next.detach_row(id, now)?;
        *self = next;
        Ok(ops)
    }

    // Drag-to-split. The dragged row joins the shown row's split beside it (design S1: no split
    // inside a split), or wraps a lone shown row in a new split at its place. A row dragged out of
    // its own split leaves it first (the same rule as a member moved to another space); two panes
    // of one split are re-ordered in place.
    pub fn make_split(&mut self, dragged: &str, target: &str, side: SplitSide) -> Result<(Vec<Op>, SplitChange), EditError> {
        self.check_tree().map_err(EditError)?;
        if dragged == target { return Err(EditError("a split needs two different rows".into())); }
        self.pane_row(dragged)?;
        self.pane_row(target)?;
        // A split joins nothing: a split inside a split is what design's S1 keeps out, so a split
        // row is not a row a page half accepts.
        if matches!(self.items[dragged].kind, ItemKind::Split { .. }) {
            return Err(EditError(format!("item {dragged} is a split, not a pane")));
        }
        let (root, _) = self.list_for(dragged).ok_or_else(|| EditError(format!("item {dragged} is not in a workspace list")))?;
        let favorite_partner = |favorite: &str, other: &str| -> bool {
            let Some((favorite_root, _)) = self.list_for(favorite) else { return false };
            let Some(space) = self.spaces.iter().find(|space| space.favorites.as_deref() == Some(favorite_root)) else { return false };
            matches!(self.items.get(favorite).map(|item| &item.kind), Some(ItemKind::Tab { .. }))
                && matches!(self.items.get(other).map(|item| &item.kind), Some(ItemKind::Tab { .. }))
                && self.pane_split(favorite).is_none() && self.pane_split(other).is_none()
                && self.list_for(other).is_some_and(|(other_root, _)| other_root == space.pinned || other_root == space.today)
        };
        let favorite = if favorite_partner(dragged, target) { Some(dragged.to_string()) }
            else if favorite_partner(target, dragged) { Some(target.to_string()) } else { None };
        if self.list_for(target).map(|(root, _)| root) != Some(root) && favorite.is_none() {
            return Err(EditError("a split holds rows of one list".into()));
        }
        if self.is_descendant(dragged, target) || self.is_descendant(target, dragged) {
            return Err(EditError("a split cannot hold a row inside another".into()));
        }
        let now = self.lifecycle_time();
        let mut next = self.clone();
        let mut ops = Vec::new();
        // The split the target belongs to: its own pane's split, or itself when the row is a split.
        let target_split = next.pane_split(target).map(|split| split.id.clone())
            .or_else(|| matches!(next.items[target].kind, ItemKind::Split { .. }).then(|| target.to_string()));
        let split = match (next.pane_split(dragged).map(|split| split.id.clone()), target_split) {
            (Some(dragged_split), Some(target_split)) if dragged_split == target_split => {
                // Both are panes of one split: the dragged pane takes its place beside the other.
                // The index counts the split without the dragged pane, since it is being re-keyed.
                let others: Vec<crate::model::Item> = next.active_children(&target_split).into_iter()
                    .filter(|child| child.id != dragged).collect();
                let position = others.iter().position(|child| child.id == target)
                    .ok_or_else(|| EditError(format!("item {target} is not a member of its split")))?;
                let index = if side == SplitSide::Left { position } else { position + 1 };
                ops.extend(next.rekey_pane(dragged, &target_split, index)?);
                target_split
            }
            (_, Some(target_split)) => {
                if next.pane_split(dragged).is_some() { ops.extend(next.detach_row(dragged, now)?); }
                let others: Vec<crate::model::Item> = next.active_children(&target_split).into_iter()
                    .filter(|child| child.id != dragged).collect();
                let index = match others.iter().position(|child| child.id == target) {
                    Some(position) => if side == SplitSide::Left { position } else { position + 1 },
                    // The target is the split row itself: the pane joins at that end.
                    None => if side == SplitSide::Left { 0 } else { others.len() },
                };
                ops.extend(next.insert_into_split(next.items[dragged].clone(), &target_split, index)?);
                target_split
            }
            (_, None) => {
                if next.pane_split(dragged).is_some() { ops.extend(next.detach_row(dragged, now)?); }
                let split = next.fresh_id();
                if let Some(favorite) = &favorite {
                    ops.extend(next.wrap_in_split(favorite, &split, now)?);
                    let favorite_is_dragged = favorite.as_str() == dragged;
                    let other = if favorite_is_dragged { target } else { dragged };
                    let index = if favorite_is_dragged == (side == SplitSide::Left) { 1 } else { 0 };
                    ops.extend(next.insert_into_split(next.items[other].clone(), &split, index)?);
                } else {
                    ops.extend(next.wrap_in_split(target, &split, now)?);
                    ops.extend(next.insert_into_split(next.items[dragged].clone(), &split,
                        if side == SplitSide::Left { 0 } else { 1 })?);
                }
                split
            }
        };
        *self = next;
        Ok((ops, SplitChange { split, pane: dragged.into() }))
    }

    // The split a tab hangs in directly, when it is one a pane op may work on.
    fn pane_split(&self, id: &str) -> Option<&crate::model::Item> {
        let parent = self.items.get(id)?.membership.parent.as_deref()?;
        self.items.get(parent).filter(|item| matches!(item.kind, ItemKind::Split { .. })
            && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
    }

    fn pane_row(&self, id: &str) -> Result<&crate::model::Item, EditError> {
        self.items.get(id).filter(|item| matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. })
            && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            .ok_or_else(|| EditError(format!("item {id} is not an open row")))
    }

    fn active_children(&self, parent: &str) -> Vec<crate::model::Item> {
        self.children(parent).into_iter()
            .filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).cloned().collect()
    }

    fn fresh_id(&self) -> Id {
        use std::hash::BuildHasher;
        loop {
            let random = std::collections::hash_map::RandomState::new();
            let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(2u8));
            if !self.items.contains_key(&id) && !self.spaces.iter().any(|space| space.id == id) { break id; }
        }
    }

    // A new split in the row's place with the row inside it; a favorite row's split joins the
    // end of the space's pinned list. Empty width factors mean equal panes.
    fn wrap_in_split(&mut self, id: &str, split: &str, now: u64) -> Result<Vec<Op>, EditError> {
        let mut row = self.items.get(id).cloned().ok_or_else(|| EditError(format!("unknown item {id}")))?;
        let parent = row.membership.parent.clone()
            .ok_or_else(|| EditError(format!("item {id} is not in a workspace list")))?;
        let favorite = self.spaces.iter()
            .find(|space| space.favorites.as_deref() == Some(parent.as_str()))
            .map(|space| space.pinned.clone());
        let (parent, order, mut ops) = match favorite {
            Some(pinned) => {
                let index = self.active_children(&pinned).len();
                let (order, ops) = self.item_order(&pinned, index, &HashSet::new(), split)?;
                (pinned, order, ops)
            }
            None => (parent, row.membership.order.clone(), Vec::new()),
        };
        ops.push(Op::Put(Record::Item(crate::model::Item {
            id: split.into(), profile_id: row.profile_id, title: None,
            kind: ItemKind::Split { orientation: crate::model::Orientation::Horizontal, width_factors: Vec::new() },
            lifecycle: Lifecycle::Open, lifecycle_changed_at: now, archive: None,
            membership: crate::model::Membership {
                parent: Some(parent.clone()), previous_parent: Some(parent), hlc: Default::default(),
                order,
            },
        })));
        row.membership.previous_parent = row.membership.parent.replace(split.into());
        row.membership.order = crate::order::key_between(None, None);
        ops.push(Op::Put(Record::Item(row)));
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    // Puts a row into a split at `index` among its active children.
    fn insert_into_split(&mut self, mut item: crate::model::Item, split: &str, index: usize) -> Result<Vec<Op>, EditError> {
        let (key, mut ops) = self.item_order(split, index, &HashSet::new(), &item.id)?;
        item.membership.previous_parent = item.membership.parent.replace(split.into());
        item.membership.order = key;
        ops.push(Op::Put(Record::Item(item)));
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    // The one key a re-ordered pane takes: between its new neighbours among the split's other
    // active children (the pane stands at `index` with itself left out). Only the moved pane and
    // a tied run at that seam are written (review 1, S2).
    fn rekey_pane(&mut self, id: &str, split: &str, index: usize) -> Result<Vec<Op>, EditError> {
        let (order, mut ops) = self.item_order(split, index, &HashSet::from([id.into()]), id)?;
        let mut moved = self.items.get(id).cloned().ok_or_else(|| EditError(format!("unknown item {id}")))?;
        moved.membership.order = order;
        ops.push(Op::Put(Record::Item(moved)));
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    // The row a split hangs from in its list: the split itself, or the outermost row it sits in
    // (a split nested by an import, whose members the sidebar hides behind that one row).
    fn list_row(&self, id: &str) -> Id {
        let mut current = id;
        for _ in 0..self.items.len() {
            let Some(parent) = self.items.get(current).and_then(|item| item.membership.parent.as_deref()) else { break };
            if self.items.get(parent).is_some_and(|item| matches!(item.kind, ItemKind::Container)) {
                return current.into();
            }
            current = parent;
        }
        id.into()
    }

    // Leaves the split: the row becomes its own Today row right after the split's row in the list
    // it was shown in, and the split's leftovers tidy up.
    fn detach_row(&mut self, id: &str, now: u64) -> Result<Vec<Op>, EditError> {
        self.pane_row(id)?;
        let split = self.pane_split(id).map(|split| split.id.clone())
            .ok_or_else(|| EditError(format!("item {id} is not in a split")))?;
        let (root, _) = self.list_for(id).ok_or_else(|| EditError(format!("item {id} is not in a workspace list")))?;
        let today = self.spaces.iter().find(|space| space.pinned == root || space.today == root)
            .map(|space| space.today.clone())
            .ok_or_else(|| EditError(format!("item {id} has no Today list to separate into")))?;
        let row = self.list_row(&split);
        let index = self.active_children(&today).iter().position(|child| child.id == row)
            .map(|position| position + 1).unwrap_or(0);
        let (order, mut ops) = self.item_order(&today, index, &HashSet::from([id.to_string()]), id)?;
        let mut item = self.items[id].clone();
        item.membership.previous_parent = item.membership.parent.replace(today);
        item.membership.order = order;
        ops.push(Op::Put(Record::Item(item)));
        for op in &ops { self.apply(op); }
        ops.extend(self.collapse_split(&split, now)?);
        Ok(ops)
    }

    // A split left with one pane becomes that pane's row, taking the split's place; a split with
    // none goes alone. A window that was on the split follows, and the row it lands on loads, so
    // no window is left on a row that no longer exists. An inactive pane (closed or archived with
    // Close Pane) keeps its record but joins the split's list, the way a deleted folder's tabs
    // join the pinned list, so the tree stays whole (review 1, M1).
    fn collapse_split(&mut self, split: &str, now: u64) -> Result<Vec<Op>, EditError> {
        let Some(split_item) = self.items.get(split).cloned() else { return Ok(Vec::new()) };
        if !matches!(split_item.kind, ItemKind::Split { .. }) { return Ok(Vec::new()); }
        let remaining = self.active_children(split);
        if remaining.len() > 1 { return Ok(Vec::new()); }
        let only = remaining.first().cloned();
        let mut ops = Vec::new();
        if let Some(parent) = split_item.membership.parent.clone() {
            for mut child in self.children(split).into_iter()
                .filter(|child| !matches!(child.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).cloned() {
                child.membership.previous_parent = child.membership.parent.replace(parent.clone());
                ops.push(Op::Put(Record::Item(child)));
            }
        }
        if let Some(only) = &only {
            let mut item = only.clone();
            item.membership.previous_parent = split_item.membership.parent.clone();
            item.membership.parent = split_item.membership.parent.clone();
            item.membership.order = split_item.membership.order.clone();
            ops.push(Op::Put(Record::Item(item)));
        }
        ops.push(Op::Delete(crate::model::Kind::Item, split.into()));
        let mut windows: Vec<_> = self.windows.values().cloned().collect();
        windows.sort_by(|a, b| a.id.cmp(&b.id));
        for mut state in windows {
            let before = state.clone();
            state.history.retain(|id| id != split);
            if state.selected.as_deref() == Some(split) {
                state.select(only.as_ref().map(|only| only.id.clone()));
                state.changed_at = now;
            }
            if state != before { ops.push(Op::Put(Record::Window(state))); }
        }
        for op in &ops { self.apply(op); }
        if let Some(only) = &only {
            if self.windows.values().any(|state| state.selected.as_deref() == Some(only.id.as_str())) {
                ops.extend(self.flip_active(&only.id, now));
                ops.extend(self.stamp_selection(&only.id, now));
            }
        }
        Ok(ops)
    }

    fn is_descendant(&self, id: &str, ancestor: &str) -> bool {
        let mut parent = self.items.get(id).and_then(|item| item.membership.parent.as_deref());
        for _ in 0..self.items.len() {
            let Some(current) = parent else { return false };
            if current == ancestor { return true; }
            parent = self.items.get(current).and_then(|item| item.membership.parent.as_deref());
        }
        false
    }

    // Whether the row lives in a Today list (the private workspace's only list).
    pub fn is_in_today(&self, id: &str) -> bool {
        self.list_for(id).is_some_and(|(_, today)| today)
    }

    pub fn split_factors(&self, id: &str) -> Option<Vec<(Id, f64)>> {
        let ItemKind::Split { width_factors, .. } = &self.items.get(id)?.kind else { return None };
        let children: Vec<_> = self.children(id).into_iter()
            .filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).collect();
        if children.is_empty() { return Some(Vec::new()); }
        let values: Vec<_> = children.iter().map(|child| {
            let mut matches = width_factors.iter().filter(|(key, _)| key == &child.id);
            let value = matches.next().map(|(_, value)| *value);
            if matches.next().is_some() { None } else { value.filter(|v| v.is_finite() && *v > 0.0) }
        }).collect();
        let max = values.iter().flatten().copied().fold(0.0_f64, f64::max);
        let scaled = |v: f64| (v / max).max(f64::MIN_POSITIVE);
        let valid: Vec<_> = values.iter().flatten().map(|v| scaled(*v)).collect();
        let mean = if valid.is_empty() { 1.0 } else { valid.iter().sum::<f64>() / valid.len() as f64 };
        let weights: Vec<_> = values.iter().map(|value| value.map_or(mean, scaled)).collect();
        let total: f64 = weights.iter().sum();
        Some(children.into_iter().zip(weights).map(|(child, weight)| (child.id.clone(), weight / total)).collect())
    }

    pub fn set_split_factors(&mut self, id: &str, factors: Vec<(Id, f64)>) -> Result<Vec<Op>, EditError> {
        let mut view = self.clone();
        view.repair_tree();
        let original = view.split_factors(id).ok_or_else(|| EditError(format!("item {id} is not a split")))?;
        view.collapse_splits();
        let children = view.split_factors(id).unwrap_or(original);
        if factors.len() != children.len() || factors.iter().any(|(key, value)|
            !value.is_finite() || *value <= 0.0 || !children.iter().any(|(child, _)| child == key)
                || factors.iter().filter(|(other, _)| other == key).count() != 1) {
            return Err(EditError("invalid split factors".into()));
        }
        let factors: Vec<_> = factors.into_iter().map(|(key, value)| {
            self.ancestors(&key).find(|item| item.membership.parent.as_deref() == Some(id))
                .map(|item| (item.id.clone(), value)).ok_or_else(|| EditError("invalid split factors".into()))
        }).collect::<Result<_, _>>()?;
        let mut item = self.items[id].clone();
        let ItemKind::Split { width_factors, .. } = &mut item.kind else { unreachable!() };
        width_factors.retain(|(key, _)| !factors.iter().any(|(child, _)| child == key));
        width_factors.extend(factors);
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    pub fn duplicate_item(&mut self, id: &str) -> Result<(Vec<Op>, std::collections::HashMap<String, String>), EditError> {
        self.check_tree().map_err(EditError)?;
        let original = self.movable_item(id)?;
        let list_root = self.list_for(&original.id).unwrap().0.to_string();
        let parent = original.membership.parent.as_deref().ok_or_else(|| EditError("item has no parent".into()))?;
        let siblings: Vec<_> = self.children(parent).into_iter()
            .filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).collect();
        let insertion = siblings.iter().position(|item| item.id == original.id).unwrap() + 1;
        let mut originals = vec![original.clone()];
        let mut index = 0;
        while index < originals.len() {
            originals.extend(self.children(&originals[index].id).into_iter()
                .filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).cloned());
            index += 1;
        }
        let mut ids = std::collections::HashMap::new();
        // Why not Swift ids or uuid: Swift cannot know subtree size; randomized SipHash plus collision checks avoids a new dependency.
        for item in &originals {
            use std::hash::BuildHasher;
            let id = loop {
                let random = std::collections::hash_map::RandomState::new();
                let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
                if !self.items.contains_key(&id) && !self.spaces.iter().any(|s| s.id == id)
                    && !ids.values().any(|value| value == &id) { break id; }
            };
            ids.insert(item.id.clone(), id);
        }
        let (order, mut ops) = self.item_order(parent, insertion, &HashSet::new(), &ids[&original.id])?;
        let now = self.lifecycle_time();
        for mut item in originals {
            let old_id = item.id.clone();
            item.id = ids[&old_id].clone();
            if old_id == original.id { item.membership.order = order.clone(); }
            else { item.membership.parent = item.membership.parent.as_ref().map(|parent| ids[parent].clone()); }
            item.membership.previous_parent = (old_id == original.id).then(|| list_root.clone());
            item.membership.hlc = Default::default();
            item.lifecycle = Lifecycle::Unloaded;
            item.lifecycle_changed_at = now;
            match &mut item.kind {
                ItemKind::Tab { .. } => ops.push(Op::Put(Record::LastSelected { item: item.id.clone(), at: now })),
                ItemKind::Folder => ops.push(Op::Put(Record::FolderState {
                    item: item.id.clone(), collapsed: self.folder_collapsed.get(&old_id).copied().unwrap_or(false),
                })),
                ItemKind::Split { width_factors, .. } => {
                    *width_factors = width_factors.iter().filter_map(|(id, width)| ids.get(id).map(|id| (id.clone(), *width))).collect();
                }
                ItemKind::Container => unreachable!(),
            }
            ops.push(Op::Put(Record::Item(item)));
        }
        ids.retain(|source, _| matches!(self.items[source].kind, ItemKind::Tab { .. }));
        Ok((self.commit_edit(ops), ids))
    }

    fn commit_edit(&mut self, ops: Vec<Op>) -> Vec<Op> {
        for op in &ops { self.apply(op); }
        ops
    }

    fn movable_item(&self, id: &str) -> Result<crate::model::Item, EditError> {
        let mut item = self.items.get(id).ok_or_else(|| EditError(format!("unknown item {id}")))?;
        if !matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
            || matches!(item.kind, ItemKind::Container) || self.list_for(id).is_none() {
            return Err(EditError(format!("item {id} cannot move")));
        }
        let mut parent = item.membership.parent.as_deref();
        while let Some(ancestor) = parent.and_then(|id| self.items.get(id)) {
            if !matches!(ancestor.lifecycle, Lifecycle::Open | Lifecycle::Unloaded) {
                return Err(EditError("item has an inactive ancestor".into()));
            }
            if matches!(ancestor.kind, ItemKind::Split { .. }) { item = ancestor; }
            parent = ancestor.membership.parent.as_deref();
        }
        Ok(item.clone())
    }

    fn check_destination(&self, item: &crate::model::Item, container: &str) -> Result<(), EditError> {
        let target = self.items.get(container).ok_or_else(|| EditError(format!("unknown container {container}")))?;
        if !matches!(target.kind, ItemKind::Container | ItemKind::Folder)
            || !matches!(target.lifecycle, Lifecycle::Open | Lifecycle::Unloaded) {
            return Err(EditError("destination is not an open container or folder".into()));
        }
        let (root, today) = self.list_for(container).ok_or_else(|| EditError("destination has no active list".into()))?;
        if matches!(item.kind, ItemKind::Folder) && (today || !self.spaces.iter().any(|s| s.pinned == root)) {
            return Err(EditError("folders belong in pinned".into()));
        }
        if self.spaces.iter().any(|space| space.favorites.as_deref() == Some(root)) && !matches!(item.kind, ItemKind::Tab { .. }) {
            return Err(EditError("favorites hold tabs only".into()));
        }
        let mut parent = Some(container);
        while let Some(ancestor) = parent.and_then(|id| self.items.get(id)) {
            if ancestor.id == item.id { return Err(EditError("cannot move an item into its subtree".into())); }
            if !matches!(ancestor.lifecycle, Lifecycle::Open | Lifecycle::Unloaded) {
                return Err(EditError("destination has an inactive ancestor".into()));
            }
            parent = ancestor.membership.parent.as_deref();
        }
        Ok(())
    }

    fn item_order(&self, container: &str, index: usize, excluding: &HashSet<Id>, id: &str) -> Result<(String, Vec<Op>), EditError> {
        let others: Vec<_> = self.children(container).into_iter()
            .filter(|item| !excluding.contains(&item.id) && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).collect();
        insertion_key(&others, index, id, |item| (&item.membership.order, &item.id), |item, order| {
            let mut item = item.clone();
            item.membership.order = order;
            Record::Item(item)
        })
    }

    pub fn item_profile(&self, id: &str) -> Option<&crate::model::Profile> {
        self.space_of(id).map(|space| &space.profile)
    }

    pub fn move_item(&mut self, id: &str, container: &str, index: usize, open_folder: bool) -> Result<Vec<Op>, EditError> {
        self.move_item_at(id, container, index, open_folder, self.lifecycle_time())
    }

    pub fn move_item_at(&mut self, id: &str, container: &str, index: usize, open_folder: bool, now: u64) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        // A member carried to another space (or out of the lists into favourites) leaves its
        // split first: the split is one row of one list, so a tab cannot arrive in another
        // space's list as a pane (the HANDOVER finding). The destination is judged before
        // anything changes, and the detach and the move stay one transaction; after it the row
        // is a top-level tab and the ordinary rule applies.
        let destination_space = self.space_of(container);
        if self.items.get(id).is_some_and(|item| matches!(item.kind, ItemKind::Tab { .. }) && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            && self.pane_split(id).is_some()
            && (self.space_of(id).map(|space| &space.id) != destination_space.map(|space| &space.id)
                || destination_space.and_then(|space| space.favorites.as_deref()) == Some(container)) {
            let item = self.items[id].clone();
            self.check_destination(&item, container)?;
            if self.item_profile(id) != self.item_profile(container) {
                return Err(EditError("cannot move across profiles".into()));
            }
            // On a clone: the detach and the move are one answer, and an error later (a bad
            // index, say) leaves the split whole (review 1, S3).
            let mut next = self.clone();
            let mut ops = next.detach_row(id, now)?;
            ops.extend(next.move_item_at(id, container, index, open_folder, now)?);
            *self = next;
            return Ok(ops);
        }
        let mut item = self.movable_item(id)?;
        self.check_destination(&item, container)?;
        if self.item_profile(&item.id) != self.item_profile(container) {
            return Err(EditError("cannot move across profiles".into()));
        }
        let folder_ops = if open_folder { self.expand_ancestors(Some(container)) } else { Vec::new() };
        let same_parent = item.membership.parent.as_deref() == Some(container);
        if same_parent && self.children(container).into_iter().filter(|i| matches!(i.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            .position(|i| i.id == item.id) == Some(index) {
            return Ok(self.commit_edit(folder_ops));
        }
        let entering_today = !self.list_for(&item.id).is_some_and(|(_, today)| today)
            && self.list_for(container).is_some_and(|(_, today)| today);
        let (order, mut ops) = self.item_order(container, index, &HashSet::from([item.id.clone()]), id)?;
        item.membership.order = order;
        if !same_parent { item.membership.previous_parent = item.membership.parent.replace(container.into()); }
        let id = item.id.clone();
        ops.push(Op::Put(Record::Item(item)));
        for op in &ops { self.apply(op); }
        if entering_today { ops.extend(self.stamp_selection(&id, now)); }
        ops.extend(self.prune_today_protection());
        ops.extend(self.commit_edit(folder_ops));
        Ok(ops)
    }

    pub fn create_folder(&mut self, id: &str, name: &str, container: &str, index: usize, wrapping: &[Id]) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        let name = name.trim();
        if name.is_empty() || id.trim().is_empty() || self.items.contains_key(id) || self.spaces.iter().any(|s| s.id == id) {
            return Err(EditError("folder name or id is empty, or id already exists".into()));
        }
        let (root, _) = self.list_for(container).ok_or_else(|| EditError("destination has no active list".into()))?;
        let space = self.spaces.iter().find(|s| s.pinned == root)
            .ok_or_else(|| EditError("folders belong in pinned".into()))?;
        let mut selected = HashSet::new();
        for id in wrapping {
            let item = self.movable_item(id)?;
            if !self.list_for(&item.id).is_some_and(|(root, _)| root == space.pinned || root == space.today) {
                return Err(EditError("wrap selection must belong to the destination space, excluding favorites".into()));
            }
            selected.insert(item.id);
        }
        for id in selected.iter().map(String::as_str).chain(std::iter::once(container)) {
            let mut parent = self.items[id].membership.parent.as_deref();
            if id == container && selected.contains(id) { return Err(EditError("cannot wrap the destination".into())); }
            while let Some(ancestor) = parent.and_then(|id| self.items.get(id)) {
                if selected.contains(&ancestor.id) { return Err(EditError("wrap selection contains an ancestor".into())); }
                parent = ancestor.membership.parent.as_deref();
            }
        }
        let ordered: Vec<_> = [&space.pinned, &space.today].into_iter()
            .flat_map(|root| self.outline_entries(root)).filter(|(_, i, _)| selected.contains(&i.id))
            .map(|(_, i, _)| i.clone()).collect();
        let (order, mut ops) = self.item_order(container, index, &selected, id)?;
        let folder = crate::model::Item {
            id: id.into(), profile_id: self.logical_profile_id(space.profile.directory()), title: Some(name.into()), kind: ItemKind::Folder, lifecycle: Lifecycle::Open,
            lifecycle_changed_at: self.lifecycle_time(), archive: None, membership: crate::model::Membership {
                parent: Some(container.into()), previous_parent: Some(root.into()), hlc: Default::default(),
                order,
            },
        };
        self.check_destination(&folder, container)?;
        ops.push(Op::Put(Record::Item(folder)));
        for (order, mut item) in crate::order::spaced(ordered.len()).zip(ordered) {
            item.membership.previous_parent = item.membership.parent.replace(id.into());
            item.membership.order = order;
            ops.push(Op::Put(Record::Item(item)));
        }
        Ok(self.commit_edit(ops))
    }

    pub fn rename_folder(&mut self, id: &str, name: &str) -> Result<Vec<Op>, EditError> {
        let name = name.trim();
        let mut item = self.items.get(id).filter(|i| matches!(i.kind, ItemKind::Folder)).cloned()
            .ok_or_else(|| EditError(format!("item {id} is not a folder")))?;
        if name.is_empty() { return Err(EditError("folder name is empty".into())); }
        item.title = Some(name.into());
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    pub fn rename_tab(&mut self, id: &str, title: &str) -> Result<Vec<Op>, EditError> {
        let mut item = self.items.get(id).filter(|i| matches!(i.kind, ItemKind::Tab { .. })).cloned()
            .ok_or_else(|| EditError(format!("item {id} is not a tab")))?;
        item.title = (!title.trim().is_empty()).then(|| title.trim().into());
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    // A new tab from the command bar: a tab at the top of the shown space's Today list, selected.
    // It is Open like a restored tab (the selection surfaces in snapshots); a browser runtime
    // loads its URL when the engine lands.
    pub fn create_tab(&mut self, window: &str, url: &str) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        let space_id = self.shown_space(window).ok_or_else(|| EditError("no space to create a tab in".into()))?.to_owned();
        let space = self.spaces.iter().find(|space| space.id == space_id)
            .ok_or_else(|| EditError("no space to create a tab in".into()))?;
        let today = space.today.clone();
        let id = loop {
            use std::hash::BuildHasher;
            let random = std::collections::hash_map::RandomState::new();
            let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
            if !self.items.contains_key(&id) && !self.spaces.iter().any(|space| space.id == id) { break id; }
        };
        let (order, mut ops) = self.item_order(&today, 0, &HashSet::new(), &id)?;
        let now = self.lifecycle_time();
        let item = crate::model::Item {
            id: id.clone(),
            profile_id: self.logical_profile_id(space.profile.directory()),
            membership: crate::model::Membership { parent: Some(today), previous_parent: None, hlc: Default::default(), order },
            title: None,
            kind: ItemKind::Tab { url: url.into(), saved_title: None },
            lifecycle: Lifecycle::Open,
            lifecycle_changed_at: now, archive: None,
        };
        self.check_destination(&item, &item.membership.parent.as_ref().map(String::as_str).unwrap_or_default())?;
        ops.extend(self.stamp_outgoing(window, Some(&id), now));
        let mut state = self.window_state(window);
        state.shown_space = Some(space_id);
        state.select(Some(id.clone()));
        ops.push(Op::Put(Record::Item(item)));
        state.changed_at = now;
        ops.push(Op::Put(Record::Window(state)));
        for op in &ops { self.apply(op); }
        ops.extend(self.stamp_selection(&id, now));
        Ok(ops)
    }

    pub(crate) fn sync_page_destination(&self, page: &Item, windows: &[Id]) -> Option<&crate::model::Space> {
        let owner = page.profile_id;
        let profile = self.placement_profile(page);
        let shown = windows.iter().find_map(|window| self.shown_space(window))
            .and_then(|id| self.spaces.iter().find(|space| space.id == id)).map(|space| space.today.as_str());
        self.fallback_today(page, owner, profile.as_ref(), shown).or_else(|| {
            if !owner.is_some_and(|id| self.retired_profiles.contains(&id)) { return None; }
            self.spaces.iter().filter_map(|space| {
                let id = self.logical_profile_id(space.profile.directory())?;
                self.destination_space(page, &space.today, Some(id), Some(&space.profile), true).map(|_| (id, space))
            }).min_by_key(|(id, _)| *id).map(|(_, space)| space)
        })
    }

    pub(crate) fn archive_sync_page(&mut self, mut page: Item, profile: Profile, now: u64) -> Op {
        page.id = self.fresh_id();
        page.lifecycle = Lifecycle::Archived;
        page.lifecycle_changed_at = now;
        page.archive = Some(crate::model::ArchiveInfo { profile, source: "tabs".into(), group: None, source_today: None });
        if !page.membership.parent.as_ref().and_then(|id| self.items.get(id))
            .is_some_and(|parent| matches!(parent.kind, ItemKind::Container))
        {
            page.membership.previous_parent = page.membership.parent.take();
        }
        let op = Op::Put(Record::Item(page));
        self.apply(&op);
        op
    }

    pub(crate) fn recreate_sync_page(&mut self, mut page: crate::model::Item, windows: &[Id], now: u64) -> Result<Option<Vec<Op>>, EditError> {
        let Some(space) = self.sync_page_destination(&page, windows) else { return Ok(None); };
        let space_id = space.id.clone();
        let today = space.today.clone();
        page.profile_id = self.logical_profile_id(space.profile.directory());
        page.id = self.fresh_id();
        let (order, mut ops) = self.item_order(&today, 0, &HashSet::new(), &page.id)?;
        page.membership = crate::model::Membership { parent: Some(today), order, hlc: Default::default(), previous_parent: None };
        page.lifecycle = Lifecycle::Open;
        page.lifecycle_changed_at = now;
        page.archive = None;
        let new_id = page.id.clone();
        ops.push(Op::Put(Record::Item(page)));
        for window in windows {
            let mut state = self.window_state(window);
            state.shown_space = Some(space_id.clone());
            state.select(Some(new_id.clone()));
            state.changed_at = now;
            ops.push(Op::Put(Record::Window(state)));
        }
        ops.push(Op::Put(Record::LastSelected { item: new_id, at: now }));
        for op in &ops { self.apply(op); }
        Ok(Some(ops))
    }

    // The ⌘L commit: the current tab navigates to the edited URL.
    pub fn set_tab_url(&mut self, id: &str, url: &str) -> Result<Vec<Op>, EditError> {
        let mut item = self.items.get(id).filter(|i| matches!(i.kind, ItemKind::Tab { .. })
            && matches!(i.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).cloned()
            .ok_or_else(|| EditError(format!("item {id} is not an open tab")))?;
        match &mut item.kind { ItemKind::Tab { url: current, .. } => *current = url.into(), _ => unreachable!() }
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    pub fn set_folder_collapsed(&mut self, id: &str, collapsed: bool) -> Result<Vec<Op>, EditError> {
        if !self.items.get(id).is_some_and(|i| matches!(i.kind, ItemKind::Folder)) {
            return Err(EditError(format!("item {id} is not a folder")));
        }
        Ok(self.commit_edit(vec![Op::Put(Record::FolderState { item: id.into(), collapsed })]))
    }

    // The pinned section's chevron (D1): the record is per space, not per window, and stays
    // on the device like FolderState (design, review 1).
    pub fn set_section_collapsed(&mut self, space: &str, collapsed: bool) -> Result<Vec<Op>, EditError> {
        if !self.spaces.iter().any(|entry| entry.id == space) {
            return Err(EditError(format!("unknown space {space}")));
        }
        Ok(self.commit_edit(vec![Op::Put(Record::SectionState { space: space.into(), collapsed })]))
    }

    pub fn is_section_collapsed(&self, space: &str) -> bool {
        self.section_collapsed.get(space).copied().unwrap_or(false)
    }

    pub fn delete_folder(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        if !self.items.get(id).is_some_and(|item| matches!(item.kind, ItemKind::Folder)) {
            return Err(EditError(format!("item {id} is not a folder")));
        }
        let (root, _) = self.list_for(id).ok_or_else(|| EditError("folder has no space".into()))?;
        let space = self.spaces.iter().find(|space| space.owns_root(root))
            .ok_or_else(|| EditError("folder has no space".into()))?;
        let outline = self.outline_entries(root);
        let start = outline.iter().position(|(_, item, _)| item.id == id).unwrap() + 1;
        let depth = outline[start - 1].0;
        let descendants: Vec<_> = outline[start..].iter().take_while(|(d, _, _)| *d > depth)
            .map(|(_, item, _)| item.id.clone()).collect();
        let folders: HashSet<_> = std::iter::once(id.to_string()).chain(descendants.iter()
            .filter(|id| matches!(self.items[*id].kind, ItemKind::Folder)).cloned()).collect();
        let mut next = self.clone();
        let changed_at = self.lifecycle_time();
        let mut ops = Vec::new();
        for (offset, id) in descendants.iter().enumerate() {
            if next.items.get(id).is_some_and(|item| matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. }))
                && !next.is_archived(id) {
                ops.extend(next.finish_listed_item(id, true, "tabs", changed_at, Some((&outline, start + offset)))?);
            }
        }
        let mut cleanup = Vec::new();
        let mut closing = Vec::new();
        for (offset, id) in descendants.iter().enumerate() {
            let Some(mut item) = next.items.get(id).cloned() else { continue };
            if !folders.contains(id) && item.membership.parent.as_ref().is_some_and(|parent| folders.contains(parent)) {
                item.membership.previous_parent = item.membership.parent.take();
                if matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded) {
                    let position = start + offset;
                    let depth = outline[position].0;
                    closing.push(item.clone());
                    closing.extend(outline[position + 1..].iter().take_while(|(d, _, _)| *d > depth)
                        .filter_map(|(_, member, _)| next.items.get(&member.id))
                        .filter(|member| matches!(member.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)).cloned());
                    item.lifecycle = Lifecycle::Archived;
                    item.lifecycle_changed_at = changed_at;
                    item.archive = Some(crate::model::ArchiveInfo {
                        profile: space.profile.clone(), source: "tabs".into(), group: None, source_today: Some(space.today.clone()),
                    });
                } else if let Some(info) = &mut item.archive {
                    info.source_today = Some(space.today.clone());
                }
                cleanup.push(Op::Put(Record::Item(item)));
            }
        }
        if !closing.is_empty() {
            let changing: HashSet<_> = closing.iter().map(|item| item.id.clone()).collect();
            let closed: Vec<_> = closing.into_iter().map(|mut item| {
                item.lifecycle = Lifecycle::Archived;
                item.lifecycle_changed_at = changed_at;
                Op::Put(Record::Item(item))
            }).collect();
            cleanup.extend(next.history_purge_ops(&closed));
            let mut windows: Vec<_> = next.windows.values().cloned().collect();
            windows.sort_by(|a, b| a.id.cmp(&b.id));
            for mut state in windows {
                let before = state.clone();
                if state.selected.as_ref().is_some_and(|id| changing.contains(id)) { state.selected = None; }
                state.history.retain(|id| !changing.contains(id));
                if state != before {
                    state.changed_at = changed_at;
                    cleanup.push(Op::Put(Record::Window(state)));
                }
            }
        }
        for folder in descendants.iter().rev().map(String::as_str).chain(std::iter::once(id)).filter(|id| folders.contains(*id)) {
            cleanup.push(Op::Delete(crate::model::Kind::Item, folder.into()));
            if next.folder_collapsed.contains_key(folder) { cleanup.push(Op::Delete(crate::model::Kind::FolderState, folder.into())); }
        }
        ops.extend(next.commit_edit(cleanup));
        next.check_tree().map_err(EditError)?;
        *self = next;
        Ok(ops)
    }

    fn edit_space(&mut self, id: &str, edit: impl FnOnce(&mut crate::model::Space)) -> Result<Vec<Op>, EditError> {
        let mut space = self.spaces.iter().find(|space| space.id == id).cloned()
            .ok_or_else(|| EditError(format!("unknown space {id}")))?;
        edit(&mut space);
        let ops = vec![Op::Put(Record::Space(space))];
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    pub fn rename_space(&mut self, id: &str, name: &str) -> Result<Vec<Op>, EditError> {
        let name = name.trim();
        if name.is_empty() { return Err(EditError("space name is empty".into())); }
        self.edit_space(id, |space| space.title = name.into())
    }

    pub fn set_space_icon(&mut self, id: &str, icon: Option<String>) -> Result<Vec<Op>, EditError> {
        if icon.as_ref().is_some_and(|icon| icon.trim().is_empty() || icon.len() > 64
            || icon.chars().any(|c| c.is_whitespace() || c.is_control())) {
            return Err(EditError("invalid space icon".into()));
        }
        self.edit_space(id, |space| space.icon = icon)
    }

    pub fn set_space_look(&mut self, id: &str, look: Option<crate::model::Look>) -> Result<Vec<Op>, EditError> {
        if look.as_ref().is_some_and(|look| !look.is_valid()) { return Err(EditError("invalid space look".into())); }
        self.edit_space(id, |space| space.look = look)
    }

    pub fn move_space(&mut self, id: &str, index: usize) -> Result<Vec<Op>, EditError> {
        if index >= self.spaces.len() { return Err(EditError("space index out of range".into())); }
        let others: Vec<_> = self.spaces.iter().filter(|space| space.id != id).collect();
        let mut moved = self.spaces.iter().find(|space| space.id == id).cloned()
            .ok_or_else(|| EditError(format!("unknown space {id}")))?;
        let (order, mut ops) = insertion_key(&others, index, id, |space| (&space.order, &space.id),
            |space, order| Record::Space(crate::model::Space { order, ..space.clone() }))?;
        moved.order = order;
        ops.push(Op::Put(Record::Space(moved)));
        Ok(self.commit_edit(ops))
    }

    pub fn delete_space(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        let index = self.spaces.iter().position(|space| space.id == id)
            .ok_or_else(|| EditError(format!("unknown space {id}")))?;
        if self.spaces.len() == 1 { return Err(EditError("cannot delete the last space".into())); }
        let space = &self.spaces[index];
        if self.profile_deletions.values().filter_map(ProfileDeletionState::fallback).any(|fallback| fallback == space.profile.directory())
            && !self.spaces.iter().any(|s| s.id != space.id && s.profile == space.profile) {
            return Err(EditError("This space is needed to finish deleting a profile.".into()));
        }
        let neighbour = &self.spaces[if index + 1 < self.spaces.len() { index + 1 } else { index - 1 }].id;
        let tree = SidebarTree::new(self);
        let changing: HashSet<_> = [&space.pinned, &space.today].into_iter().chain(space.favorites.iter())
            .flat_map(|root| tree.outline_entries(root).into_iter().map(|(_, item, _)| item.id.clone())).collect();
        let changed_at = self.lifecycle_time();
        let mut ids: Vec<_> = changing.iter().collect();
        ids.sort();
        let mut ops: Vec<_> = ids
            .into_iter()
            .filter(|id| {
                !self.is_archived(id)
                    && matches!(
                        self.items[*id].kind,
                        ItemKind::Tab { .. } | ItemKind::Split { .. } | ItemKind::Folder
                    )
            })
            .map(|id| {
                let mut item = self.items[id].clone();
                item.lifecycle = Lifecycle::Archived;
                item.lifecycle_changed_at = changed_at;
                item.archive = Some(crate::model::ArchiveInfo {
                    profile: space.profile.clone(),
                    source: "tabs".into(),
                    group: None,
                    source_today: Some(space.today.clone()),
                });
                Op::Put(Record::Item(item))
            })
            .collect();
        let purge = self.history_purge_ops(&ops);
        ops.retain(|op| matches!(op, Op::Put(Record::Item(item)) if
            self.outermost_split(&item.id).is_none_or(|root| root == item.id)));
        ops.extend(purge);
        let mut windows: Vec<_> = self.windows.values().cloned().collect();
        windows.sort_by(|a, b| a.id.cmp(&b.id));
        for mut state in windows {
            let before = state.clone();
            if self.shown_space(&state.id) == Some(id) { state.shown_space = Some(neighbour.clone()); }
            state.departure_selections.remove(id);
            state.selection_writes.departures.remove(id);
            if state.selected.as_ref().is_some_and(|id| changing.contains(id)) { state.selected = None; }
            state.history.retain(|id| !changing.contains(id));
            if state != before {
                state.changed_at = changed_at;
                ops.push(Op::Put(Record::Window(state)));
            }
        }
        ops.push(Op::Delete(crate::model::Kind::Space, id.into()));
        // The section's record names the space, so it goes with it (a device-only row, but
        // one that would otherwise outlive what it names).
        if self.section_collapsed.contains_key(id) {
            ops.push(Op::Delete(crate::model::Kind::SectionState, id.into()));
        }
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    pub fn create_space(&mut self, window: &str, name: &str, id: &str) -> Result<Vec<Op>, EditError> {
        let profile = self.shown_space(window).and_then(|id| self.spaces.iter().find(|space| space.id == id))
            .map_or(Profile::Default, |space| space.profile.clone());
        if self.profile_deletions.contains_key(profile.directory()) {
            return Err(EditError("this profile has been deleted".into()));
        }
        let changed_at = self.lifecycle_time();
        let created = self.new_space_ops(name, id, profile, changed_at)?;
        let mut ops = self.stamp_outgoing(window, None, changed_at);
        ops.extend(created);
        let mut state = self.window_state(window);
        self.set_shown_space(&mut state, id);
        state.space_history.insert(0, id.into());
        state.select(None);
        state.changed_at = changed_at;
        ops.push(Op::Put(Record::Window(state)));
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    pub fn create_space_in_profile_ops(&self, name: &str, id: &str, directory: &str) -> Result<Vec<Op>, EditError> {
        if self.is_private() || !self.is_regular_profile(directory) {
            return Err(EditError("the profile is unavailable".into()));
        }
        self.new_space_ops(name, id, Profile::from_directory(directory), self.lifecycle_time())
    }

    fn new_space_ops(&self, name: &str, id: &str, profile: Profile, changed_at: u64) -> Result<Vec<Op>, EditError> {
        let name = name.trim();
        if name.is_empty() { return Err(EditError("space name is empty".into())); }
        let pinned = format!("{id}:pinned");
        let today = format!("{id}:today");
        let favorites = (!self.is_private()).then(|| crate::model::Space::favorites_id(id));
        if id.trim().is_empty() || [id, pinned.as_str(), today.as_str()].into_iter().chain(favorites.as_deref()).any(|id| {
            self.items.contains_key(id) || self.spaces.iter().any(|space| space.id == id)
        }) { return Err(EditError("space id already exists or is empty".into())); }
        let space = crate::model::Space {
            id: id.into(), order: crate::order::key_between(self.spaces.last().map(|space| space.order.as_str()), None),
            title: name.into(), profile, icon: None, look: None, pinned: pinned.clone(), today: today.clone(), favorites: favorites.clone(),
        };
        let owner = self.logical_profile_id(space.profile.directory());
        let mut ops = vec![Op::Put(Record::Space(space))];
        for id in [pinned, today].into_iter().chain(favorites) {
            let mut root = crate::model::Item::container(id, changed_at);
            root.profile_id = owner;
            ops.push(Op::Put(Record::Item(root)));
        }
        Ok(ops)
    }

    fn window_state(&self, window: &str) -> WindowState {
        self.windows.get(window).cloned().unwrap_or_else(|| WindowState {
            id: window.into(), shown_space: self.spaces.first().map(|space| space.id.clone()), selected: None, history: Vec::new(), space_history: Vec::new(), departure_selections: Default::default(), selection_writes: Default::default(), changed_at: 0, frame: None, sidebar_width: None, sidebar_hidden: false,
        })
    }

    fn set_shown_space(&self, state: &mut WindowState, space: &str) {
        if !self.is_private() && self.windows.contains_key(&state.id)
            && let Some(previous) = self.shown_space(&state.id).filter(|previous| *previous != space)
        {
            let selected = state.selected.as_ref().filter(|id| self.is_in_space(id, previous)
                && self.items.get(*id).is_some_and(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
                    && matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. })));
            state.departure_selections.insert(previous.into(), selected.cloned());
            state.selection_writes.departures.insert(previous.into(), state.selection_writes.current);
        }
        state.shown_space = Some(space.into());
    }

    pub fn show_space(&mut self, window: &str, space: &str) -> Result<Vec<Op>, EditError> {
        if !self.spaces.iter().any(|entry| entry.id == space) { return Err(EditError(format!("unknown space {space}"))); }
        let mut state = self.window_state(window);
        if let Some(previous) = &state.shown_space {
            if !state.space_history.contains(previous) {
                state.space_history.push(previous.clone());
            }
        }
        self.set_shown_space(&mut state, space);
        state.space_history.retain(|id| id != space);
        state.space_history.insert(0, space.into());
        state.changed_at = self.lifecycle_time();
        let ops = vec![Op::Put(Record::Window(state))];
        for op in &ops { self.apply(op); }
        Ok(ops)
    }

    pub fn set_window_presentation(&mut self, window: &str, frame: Option<crate::model::LittleWindowFrame>, sidebar_width: f64, sidebar_hidden: bool) -> Result<Vec<Op>, EditError> {
        if !sidebar_width.is_finite() || sidebar_width <= 0.0 || frame.is_some_and(|f|
            ![f.x, f.y, f.width, f.height].iter().all(|n| n.is_finite()) || f.width <= 0.0 || f.height <= 0.0) {
            return Err(EditError("invalid window presentation".into()));
        }
        let Some(mut state) = self.windows.get(window).cloned() else { return Ok(Vec::new()); };
        if let Some(frame) = frame { state.frame = Some(frame); }
        state.sidebar_width = Some(sidebar_width);
        state.sidebar_hidden = sidebar_hidden;
        if self.windows.get(window) == Some(&state) { return Ok(Vec::new()); }
        state.changed_at = self.lifecycle_time();
        let op = Op::Put(Record::Window(state));
        self.apply(&op);
        Ok(vec![op])
    }

    pub fn close_window(&mut self, window: &str, quitting: bool) -> Vec<Op> {
        if quitting { return Vec::new(); }
        let Some(state) = self.windows.get(window) else { return Vec::new(); };
        let mut ops = Vec::new();
        if !self.is_private() {
            ops.extend(state.frame.map(|frame| Op::Put(Record::LastClosedWindow(frame))));
        }
        ops.push(Op::Delete(Kind::Window, window.into()));
        for op in &ops { self.apply(op); }
        ops
    }

    pub fn shown_space(&self, window: &str) -> Option<&str> {
        self.windows.get(window).and_then(|state| state.shown_space.as_deref())
            .filter(|id| self.spaces.iter().any(|space| space.id == *id))
            .or_else(|| self.spaces.first().map(|space| space.id.as_str()))
    }

    pub fn recent_space_for_profile(&self, window: &str, profile: &crate::model::Profile) -> Option<&str> {
        let matching = |id: &str| self.spaces.iter().any(|space| space.id == id && &space.profile == profile);
        self.shown_space(window).filter(|id| matching(id))
            .or_else(|| self.windows.get(window)?.space_history.iter().find(|id| matching(id)).map(String::as_str))
            .or_else(|| self.spaces.iter().find(|space| &space.profile == profile).map(|space| space.id.as_str()))
    }

    pub(crate) fn lifecycle_time(&self) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        use std::sync::atomic::{AtomicU64, Ordering};
        static LAST: AtomicU64 = AtomicU64::new(0);
        let next = |last: u64| now.max(last.saturating_add(1));
        let previous = LAST.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |last| Some(next(last))).unwrap();
        let latest = self.items.values()
            .filter(|item| matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            .map(|item| item.lifecycle_changed_at)
            .chain(self.history_purges.values()
                .filter(|(_, id, _)| self.items.contains_key(id))
                .map(|(_, _, at)| *at))
            .max().unwrap_or(0);
        next(previous).max(latest.saturating_add(1))
    }

    pub fn archive(&self) -> Vec<&crate::model::Item> {
        self.archive_except(&HashSet::new())
    }

    pub fn archive_except(&self, waiting: &HashSet<Id>) -> Vec<&crate::model::Item> {
        let tree = std::cell::LazyCell::new(|| SidebarTree::new(self));
        let mut items: Vec<_> = self
            .items
            .values()
            .filter(|item| {
                !waiting.contains(&item.id) && self.is_archived(&item.id)
                    && (!self.item_profile_is_blocked(&item.id)
                        || self.item_profile_is_retired(&item.id))
                    && matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. })
                    && (!matches!(item.kind, ItemKind::Split { .. })
                        || tree
                            .outline_entries(&item.id)
                            .iter()
                            .any(|(_, child, _)| !waiting.contains(&child.id) && matches!(child.kind, ItemKind::Tab { .. })))
                    && !self.ancestors(&item.id).skip(1).any(|ancestor| {
                        !waiting.contains(&ancestor.id) && ancestor.profile_id == item.profile_id
                            && matches!(ancestor.kind, ItemKind::Split { .. })
                            && self.is_archived(&ancestor.id)
                    })
            })
            .collect();
        items.sort_by(|a, b| {
            b.lifecycle_changed_at
                .cmp(&a.lifecycle_changed_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        items
    }

    pub fn kept_windows(&self) -> Vec<WindowState> {
        let mut windows: Vec<WindowState> = self.windows.values().cloned().collect();
        windows.sort_unstable_by(|a, b| b.changed_at.cmp(&a.changed_at).then_with(|| a.id.cmp(&b.id)));
        windows
    }

    pub fn archive_little_window(&mut self, window: &str, profile: &Profile, url: &str, title: &str) -> Result<Vec<Op>, EditError> {
        if self.profile_deletions.contains_key(profile.directory()) { return Ok(Vec::new()); }
        if self.is_private() || url.is_empty() || url == "about:blank" { return Ok(Vec::new()); }
        let today = self.recent_space_for_profile(window, profile)
            .and_then(|id| self.spaces.iter().find(|space| space.id == id))
            .map(|space| &space.today);
        if today.is_none() && !self.is_regular_profile(profile.directory()) {
            return Err(EditError("unknown Little Window profile".into()));
        }
        let first = today.and_then(|parent| self.children(parent).first().copied());
        let item = crate::model::Item {
            id: self.fresh_id(),
            profile_id: self.logical_profile_id(profile.directory()),
            title: None,
            membership: crate::model::Membership {
                parent: today.cloned(),
                previous_parent: None,
                order: crate::order::key_between(None, first.map(|item| item.membership.order.as_str())),
                hlc: Default::default(),
            },
            kind: ItemKind::Tab {
                url: url.into(),
                saved_title: (!title.is_empty()).then(|| title.into()),
            },
            lifecycle: Lifecycle::Archived,
            lifecycle_changed_at: self.lifecycle_time(),
            archive: Some(crate::model::ArchiveInfo {
                profile: profile.clone(),
                source: "littleArc".into(),
                group: None,
                source_today: today.cloned(),
            }),
        };
        Ok(self.commit_edit(vec![Op::Put(Record::Item(item))]))
    }

    pub fn archive_profile(&self, id: &str) -> Option<&Profile> {
        let owner = self.items.get(id)?.profile_id;
        self.ancestors(id).take_while(|item| item.profile_id == owner)
            .find_map(|item| item.archive.as_ref().map(|info| &info.profile))
            .or_else(|| self.item_profile(id)).or_else(|| self.history_profiles.get(id))
    }

    pub fn item_profile_is_retired(&self, id: &str) -> bool {
        match self.items.get(id).and_then(|item| item.profile_id) {
            Some(owner) => self.retired_profiles.contains(&owner),
            None => self.archive_profile(id).is_some_and(|profile|
                self.profile_deletions.get(profile.directory()) == Some(&ProfileDeletionState::Confirmed)),
        }
    }

    pub fn archive_display_profile(&self, id: &str) -> Option<Profile> {
        if self.item_profile_is_retired(id) {
            return self.profile_bindings.iter().filter(|(directory, _)| self.is_regular_profile(directory))
                .min_by_key(|(_, id)| *id).map(|(directory, _)| Profile::from_directory(directory))
                .or_else(|| self.spaces.iter().find(|space| self.is_regular_profile(space.profile.directory()))
                    .map(|space| space.profile.clone()));
        }
        if self.item_profile_is_blocked(id) { return None; }
        if let Some(directory) = self.items.get(id).and_then(|item| self.bound_directory(item.profile_id?)) {
            return Some(Profile::from_directory(directory));
        }
        self.archive_profile(id).cloned()
    }

    pub fn archive_visible_in(&self, id: &str, profile: Option<&Profile>) -> bool {
        let display = self.archive_display_profile(id);
        if (display.is_none() || self.item_profile_is_retired(id))
            && !self.spaces.iter().any(|space| Some(&space.profile) == display.as_ref()) {
            return self.spaces.iter().find(|space| self.is_regular_profile(space.profile.directory()))
                .or_else(|| self.spaces.first()).map(|space| &space.profile) == profile;
        }
        display.as_ref() == profile
    }

    pub fn item_profile_is_blocked(&self, id: &str) -> bool {
        match self.items.get(id).and_then(|item| item.profile_id) {
            Some(owner) => self.retired_profiles.contains(&owner) || self.bound_directory(owner)
                .is_none_or(|directory| self.profile_deletions.contains_key(directory)),
            None => !self.profile_deletions.is_empty() && self.archive_profile(id).is_some_and(|p| self.profile_deletions.contains_key(p.directory())),
        }
    }

    // P5b: a launch that opens a new window throws the kept records away, one delete each, as
    // closing that window did: nothing piles up across launches and P5c finds no window to bring
    // back.
    pub fn discard_kept_windows(&mut self) -> Vec<Op> {
        let kept = self.kept_windows();
        let mut ops = Vec::new();
        if !self.is_private() {
            ops.extend(kept.first().and_then(|window| window.frame)
                .map(|frame| Op::Put(Record::LastClosedWindow(frame))));
        }
        ops.extend(kept.into_iter().map(|window| Op::Delete(Kind::Window, window.id)));
        for op in &ops { self.apply(op); }
        ops
    }

    pub fn delete_archive_item(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        self.delete_listed_archive_item(id, &HashSet::new(), true)
    }

    pub fn delete_listed_archive_item(&mut self, id: &str, waiting: &HashSet<Id>, local_only: bool) -> Result<Vec<Op>, EditError> {
        if !self.archive_entry_exists(id, waiting) {
            return Err(EditError(format!("item {id} is not an archive entry")));
        }
        let mut view = self.clone();
        view.repair_tree();
        let mut ids: Vec<_> = crate::model::SidebarTree::new(&view).archived_members(id)
            .into_iter().map(|item| item.id.clone()).collect();
        ids.push(id.into());
        Ok(self.delete_archive_ids(ids, local_only))
    }

    pub(crate) fn archive_delete_ops(&self, ids: &[Id]) -> Vec<Op> {
        let mut ops: Vec<_> = ids.iter().map(|id| Op::Delete(Kind::Item, id.clone())).collect();
        ops.extend(self.history_purge_ops(&ops));
        for id in ids {
            ops.push(Op::Delete(Kind::HistoryProfile, id.clone()));
            if self.folder_collapsed.contains_key(id) { ops.push(Op::Delete(Kind::FolderState, id.clone())); }
            if self.last_selected.contains_key(id) { ops.push(Op::Delete(Kind::LastSelected, id.clone())); }
        }
        ops
    }

    pub(crate) fn empty_splits(
        &self,
        deleted: &HashSet<Id>,
        shared: Option<&std::collections::BTreeMap<Id, (bool, Option<Id>)>>,
        pending: &HashSet<Id>,
    ) -> Vec<Id> {
        let mut remaining = self.items.values()
            .filter(|i| matches!(i.kind, ItemKind::Split { .. }) && !deleted.contains(&i.id)
                && !pending.contains(&i.id) && shared.is_none_or(|rows| rows.get(&i.id).is_some_and(|row| row.0)))
            .map(|i| (&i.id, 0usize)).collect::<std::collections::BTreeMap<_, _>>();
        if remaining.is_empty() { return Vec::new(); }
        let mut affected = HashSet::new();
        let edges = self.items.values().map(|i| (&i.id, &i.membership.parent))
            .chain(shared.into_iter().flat_map(|rows| rows.iter().map(|(id, (_, parent))| (id, parent))));
        for (id, parent) in edges {
            let Some(parent) = parent else { continue };
            let Some(count) = remaining.get_mut(parent) else { continue };
            if deleted.contains(id) && !pending.contains(id) {
                affected.insert(parent);
            } else {
                *count += 1;
            }
        }
        let mut result: Vec<_> = remaining.iter()
            .filter(|(id, count)| **count == 0 && (shared.is_none() || deleted.is_empty() || affected.contains(**id)))
            .map(|(id, _)| (*id).clone()).collect();
        let mut index = 0;
        while index < result.len() {
            let id = &result[index];
            let local_parent = self.items[id].membership.parent.as_ref();
            let remote_parent = shared.and_then(|rows| rows[id].1.as_ref());
            for parent in local_parent.into_iter().chain(remote_parent) {
                if let Some(count) = remaining.get_mut(parent) {
                    *count -= 1;
                    if *count == 0 { result.push(parent.clone()); }
                }
            }
            index += 1;
        }
        result
    }

    pub(crate) fn delete_archive_ids(&mut self, mut ids: Vec<Id>, local_only: bool) -> Vec<Op> {
        if local_only {
            ids.extend(self.empty_splits(&ids.iter().cloned().collect(), None, &HashSet::new()));
        }
        ids.sort();
        let deleted: HashSet<_> = ids.iter().collect();
        let mut ops = self.archive_delete_ops(&ids);
        for child in self.items.values().filter(|item| !deleted.contains(&item.id)
            && item.membership.parent.as_ref().is_some_and(|parent| deleted.contains(parent))) {
            let mut child = child.clone();
            child.membership.previous_parent = child.membership.parent.clone();
            child.membership.parent = self.ancestors(&child.id).skip(1).find(|parent| !deleted.contains(&parent.id)).map(|parent| parent.id.clone());
            ops.push(Op::Put(Record::Item(child)));
        }
        for op in &ops { self.apply(op); }
        ops
    }

    fn archive_entry_exists(&self, id: &str, waiting: &HashSet<Id>) -> bool {
        if !waiting.is_empty() && self.archive_except(waiting).iter().any(|item| item.id == id) { return true; }
        if self.archive().iter().any(|item| item.id == id) { return true; }
        let mut view = self.clone();
        view.repair_tree();
        view.archive().iter().any(|item| item.id == id)
    }

    pub fn restore_profiles(&self, id: &str) -> Option<Vec<&str>> {
        let item = self.items.get(id)?;
        self.item_profile_is_retired(id).then(|| self.profile_directories().into_iter().filter(|directory|
            self.fallback_today(item, self.logical_profile_id(directory), Some(&Profile::from_directory(directory)), None).is_some())
            .collect())
    }

    pub fn restore_item(&mut self, window: &str, id: &str) -> Result<Vec<Op>, EditError> {
        self.restore_item_in_profile(window, id, None)
    }

    pub fn restore_item_in_profile(&mut self, window: &str, id: &str, directory: Option<&str>) -> Result<Vec<Op>, EditError> {
        self.restore_listed_item(window, id, directory, &HashSet::new())
    }

    pub fn restore_listed_item(&mut self, window: &str, id: &str, directory: Option<&str>, waiting: &HashSet<Id>) -> Result<Vec<Op>, EditError> {
        if !self.archive_entry_exists(id, waiting) {
            return Err(EditError(format!("item {id} is not an archived tab")));
        }
        let mut item = self.items[id].clone();
        let stranded = self.item_profile_is_retired(id);
        let profile = match directory {
            Some(directory) if stranded && self.is_regular_profile(directory) => Some(Profile::from_directory(directory)),
            None if !stranded => self.placement_profile(&item),
            None if self.restore_profiles(id).is_some_and(|profiles| profiles.is_empty()) =>
                return Err(EditError("No eligible space to restore into.".into())),
            _ => return Err(EditError("Choose a live profile to restore this item.".into())),
        };
        let owner = if stranded { profile.as_ref().and_then(|p| self.logical_profile_id(p.directory())) } else { item.profile_id };
        let space = self.restore_space(&item, owner, profile.as_ref(), stranded)
            .ok_or_else(|| EditError(if !stranded && profile.as_ref().is_some_and(|p| !self.spaces.iter().any(|s| &s.profile == p)) {
                "Choose New Space… in this profile before restoring tabs."
            } else {
                "No eligible space to restore into."
            }.into()))?;
        let space_id = space.id.clone();
        let new_profile = space.profile.clone();
        self.place_restored_item(&mut item, space, stranded, || self.children(&space.today).first().copied());
        let now = self.lifecycle_time();
        let mut ops = self.expand_ancestors(item.membership.parent.as_deref());
        let mut next = self.clone();
        next.set_item_profile(&mut item, &new_profile);
        let rebind = stranded || item.profile_id != self.items[id].profile_id;
        item.lifecycle = Lifecycle::Open;
        item.archive = None;
        item.lifecycle_changed_at = now;
        ops.push(Op::Put(Record::Item(item)));
        let members = if self.children(id).is_empty() { Vec::new() } else { self.outline_entries(id) };
        for (_, member, _) in members {
            if !self.ancestors(&member.id).take_while(|ancestor| ancestor.id != id)
                .all(|ancestor| ancestor.profile_id == self.items[id].profile_id) { continue; }
            let mut member = member.clone();
            if rebind { self.set_item_profile(&mut member, &new_profile); }
            if member.archive.as_ref().is_some_and(|info| info.group.as_deref() == Some(id)) {
                member.lifecycle = Lifecycle::Unloaded;
                member.archive = None;
                member.lifecycle_changed_at = now;
            }
            if member != self.items[&member.id] { ops.push(Op::Put(Record::Item(member))); }
        }
        let outgoing = next.stamp_outgoing(window, Some(id), now);
        for op in &ops { next.apply(op); }
        let selected = if matches!(next.items[id].kind, ItemKind::Split { .. }) {
            next.focused_member(window, id, |member| member.profile_id == next.items[id].profile_id)
        } else { Some(id.into()) };
        ops.extend(outgoing);
        let mut local = Vec::new();
        local.extend(next.flip_active(id, now));
        let mut state = next.window_state(window);
        next.set_shown_space(&mut state, &space_id);
        state.select(selected);
        state.changed_at = now;
        local.push(Op::Put(Record::Window(state)));
        local.push(Op::Put(Record::LastSelected { item: id.into(), at: now }));
        for op in &local { next.apply(op); }
        ops.extend(local);
        *self = next;
        Ok(ops)
    }

    fn restore_space(&self, item: &Item, owner: Option<crate::model::ProfileId>, profile: Option<&Profile>, stranded: bool) -> Option<&crate::model::Space> {
        let exact = item.membership.parent.as_deref().filter(|_| !stranded)
            .and_then(|parent| self.destination_space(item, parent, owner, profile, true));
        let source = item.archive.as_ref().and_then(|info| info.source_today.as_deref())
            .or_else(|| self.space_of(&item.id).map(|space| space.today.as_str()));
        exact.or_else(|| self.fallback_today(item, owner, profile, source))
    }

    fn place_restored_item<'a>(&self, item: &mut Item, space: &crate::model::Space, stranded: bool, first: impl FnOnce() -> Option<&'a Item>) {
        if stranded || item.membership.parent.as_deref().is_none_or(|parent|
            self.destination_space(item, parent, item.profile_id, Some(&space.profile), true).is_none()) {
            item.membership.order = crate::order::key_between(None, first().map(|item| item.membership.order.as_str()));
            item.membership.previous_parent = item.membership.parent.replace(space.today.clone());
        }
    }

    fn expand_ancestors<'a>(&'a self, mut parent: Option<&'a str>) -> Vec<Op> {
        let mut ops = Vec::new();
        for _ in 0..self.items.len() {
            let Some(ancestor) = parent.and_then(|id| self.items.get(id)) else { break };
            if self.folder_collapsed.get(&ancestor.id) == Some(&true) {
                ops.push(Op::Put(Record::FolderState { item: ancestor.id.clone(), collapsed: false }));
            }
            parent = ancestor.membership.parent.as_deref();
        }
        ops
    }

    pub fn selected(&self, window: &str) -> Option<&str> {
        self.windows.get(window).and_then(|state| state.selected.as_deref())
    }

    pub fn clear_selection(&mut self, window: &str) -> Vec<Op> {
        if self.selected(window).is_none() { return Vec::new(); }
        let now = self.lifecycle_time();
        let mut ops = self.stamp_outgoing(window, None, now);
        let mut state = self.window_state(window);
        state.select(None);
        state.changed_at = now;
        ops.push(Op::Put(Record::Window(state)));
        for op in &ops { self.apply(op); }
        ops
    }

    pub fn is_selectable(&self, id: &str) -> bool {
        let Some(item) = self.items.get(id) else { return false };
        matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. }) && self.list_for(id).is_some_and(|(root, _)| {
            self.outline(root).iter().any(|(_, item)| item.id == id)
        })
    }

    pub fn select_item(&mut self, window: &str, id: &str) -> Result<Vec<Op>, EditError> {
        self.select_item_at(window, id, self.lifecycle_time())
    }

    pub fn select_item_at(&mut self, window: &str, id: &str, now: u64) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        let item = self.items.get(id).filter(|i| matches!(i.kind, ItemKind::Tab { .. } | ItemKind::Split { .. }))
            .ok_or_else(|| EditError(format!("item {id} cannot be selected")))?;
        self.movable_item(id)?;
        if matches!(item.kind, ItemKind::Split { .. }) && !self.has_open_tab(id) {
            return Err(EditError(format!("item {id} cannot be selected")));
        }
        let group = self.outermost_split(id);
        let selected = if matches!(item.kind, ItemKind::Split { .. }) {
            self.focused_member(window, group.as_deref().unwrap_or(id), |_| true)
                .ok_or_else(|| EditError(format!("item {id} cannot be selected")))?
        } else { id.to_string() };
        let mut ops = self.expand_ancestors(item.membership.parent.as_deref());
        for op in &ops { self.apply(op); }
        if let Some(group) = group {
            ops.extend(self.flip_active(&group, now));
            ops.extend(self.stamp_selection(&group, now));
        }
        ops.extend(self.record_active(window, &selected, now)?);
        Ok(ops)
    }

    pub fn outermost_split(&self, id: &str) -> Option<Id> {
        let mut item = self.items.get(id)?;
        let mut split = matches!(item.kind, ItemKind::Split { .. }).then(|| item.id.clone());
        for _ in 0..self.items.len() {
            let Some(parent) = item.membership.parent.as_ref().and_then(|id| self.items.get(id)) else { break };
            if matches!(parent.kind, ItemKind::Split { .. }) { split = Some(parent.id.clone()); }
            item = parent;
        }
        split
    }

    pub(crate) fn focused_member(&self, window: &str, split: &str, eligible: impl Fn(&Item) -> bool) -> Option<Id> {
        let members: Vec<_> = self.outline(split).into_iter().filter(|(_, item)|
            matches!(item.kind, ItemKind::Tab { .. }) && eligible(item)).map(|(_, item)| item.id.clone()).collect();
        self.windows.get(window).and_then(|state| state.history.iter().find(|id| members.contains(id)).cloned())
            .or_else(|| members.into_iter().next())
    }

    // The load-side write the selection shares with the coordinator: an active row is
    // open, and so are its split members and the split ancestors it hangs in.
    pub(crate) fn flip_active(&mut self, id: &str, now: u64) -> Vec<Op> {
        let Some(item) = self.items.get(id).filter(|_| !self.is_archived(id)) else { return Vec::new() };
        let mut loading = vec![item.clone()];
        if matches!(item.kind, ItemKind::Split { .. }) {
            loading.extend(self.outline_entries(id).into_iter().filter(|(_, member, _)| member.profile_id == item.profile_id)
                .map(|(_, member, _)| member.clone()));
        }
        let mut parent = item.membership.parent.as_ref();
        while let Some(ancestor) = parent.and_then(|pid| self.items.get(pid)) {
            if matches!(ancestor.kind, ItemKind::Split { .. }) { loading.push(ancestor.clone()); }
            parent = ancestor.membership.parent.as_ref();
        }
        let mut ops = Vec::new();
        for mut item in loading {
            let before = item.clone();
            if item.lifecycle == Lifecycle::Unloaded && !self.is_archived(&item.id) {
                item.lifecycle = Lifecycle::Open;
                item.lifecycle_changed_at = now;
            }
            if item != before { ops.push(Op::Put(Record::Item(item))); }
        }
        for op in &ops { self.apply(op); }
        ops
    }

    // The one selection write: flip the row active, select it in the window and stamp the
    // selection history. No visibility checks here — Chrome's own activations are
    // recorded whatever the outline says.
    pub(crate) fn record_active(&mut self, window: &str, id: &str, now: u64) -> Result<Vec<Op>, EditError> {
        if !self.items.contains_key(id) {
            return Err(EditError(format!("unknown item {id}")));
        }
        let mut ops = self.stamp_outgoing(window, Some(id), now);
        ops.extend(self.flip_active(id, now));
        let mut state = self.window_state(window);
        state.select(Some(id.into()));
        state.changed_at = now;
        ops.push(Op::Put(Record::Window(state)));
        for op in &ops { self.apply(op); }
        ops.extend(self.stamp_selection(id, now));
        Ok(ops)
    }

    fn stamp_outgoing(&mut self, window: &str, new: Option<&str>, now: u64) -> Vec<Op> {
        let outgoing = self.selected(window).filter(|selected| Some(*selected) != new).map(str::to_string);
        outgoing.map_or_else(Vec::new, |selected| self.stamp_selection(&selected, now))
    }

    pub fn close_item(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        self.finish_item(id, false, self.lifecycle_time())
    }

    pub fn archive_item(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        if !self.items.get(id).is_some_and(|item| matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. })) {
            return Err(EditError(format!("item {id} is not a tab or split")));
        }
        self.finish_item(id, true, self.lifecycle_time())
    }

    // Clear Today (D6): the space's whole Today list goes to the Archive in one batch —
    // loaded and unloaded rows, and the tabs inside a split row — so the undo toast reverses
    // it as one step. Pins and favourites are other lists and keep their tabs.
    // Every archived row shares one instant, which is what makes the batch read as one action.
    pub fn clear_today(&mut self, space: &str) -> Result<(Vec<Op>, ClearTodayBatch), EditError> {
        self.archive_today(space, None)
    }

    pub fn archive_today(&mut self, space: &str, below: Option<&str>) -> Result<(Vec<Op>, ClearTodayBatch), EditError> {
        self.check_tree().map_err(EditError)?;
        let today = self.spaces.iter().find(|entry| entry.id == space).map(|entry| entry.today.clone())
            .ok_or_else(|| EditError(format!("unknown space {space}")))?;
        let tree = SidebarTree::new(self);
        let mut outline = tree.outline_entries(&today);
        let start = if let Some(anchor) = below {
            let mut view = self.clone();
            view.repair_tree();
            view.collapse_splits();
            let valid = view.outline(&today).iter().any(|(depth, item)| *depth == 0 && item.id == anchor);
            let root = valid.then(|| self.ancestors(anchor).find(|item| item.membership.parent.as_ref() == Some(&today))).flatten();
            outline.iter().position(|(depth, item, visible)| *depth == 0 && *visible && Some(item.id.as_str()) == root.map(|item| item.id.as_str())
                && matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. }))
                .ok_or_else(|| EditError(format!("item {anchor} is not a row in Today for {space}")))? + 1
        } else { 0 };
        let mut positions: Vec<_> = (start..outline.len()).filter(|&position| {
            let (depth, item, visible) = outline[position];
            (below.is_none() || (depth == 0 && visible)) && !self.is_archived(&item.id)
                && !item.membership.parent.as_ref().and_then(|id| self.items.get(id)).is_some_and(|parent| matches!(parent.kind, ItemKind::Split { .. }))
                && match item.kind {
                    ItemKind::Tab { .. } => true,
                    ItemKind::Split { .. } => tree.has_open_tab(&item.id),
                    _ => false,
                }
        }).collect();
        if below.is_some() { positions.reverse(); }
        if positions.is_empty() { return Ok((Vec::new(), ClearTodayBatch { space: space.into(), items: Vec::new(), changed_at: 0 })); }
        let now = self.lifecycle_time();
        let mut next = self.clone();
        let mut ops = Vec::new();
        let mut closing_from_end = below.is_some();
        for position in positions {
            ops.extend(next.finish_listed_item(&outline[position].1.id, true, "tabs", now, Some((&outline, position)))?);
            if closing_from_end {
                closing_from_end = !outline[position + 1..].iter().skip_while(|(depth, _, _)| *depth > 0)
                    .any(|(_, item, visible)| *visible && matches!(item.kind, ItemKind::Tab { .. }));
                if closing_from_end { outline.truncate(position); }
            }
        }
        let items = ops.iter().filter_map(|op| match op {
            Op::Put(Record::Item(item)) if item.lifecycle == Lifecycle::Archived && item.lifecycle_changed_at == now => Some(item.clone()),
            _ => None,
        }).collect();
        *self = next;
        Ok((ops, ClearTodayBatch { space: space.into(), items, changed_at: now }))
    }

    pub fn undo_clear_today(&mut self, window: &str, batch: &ClearTodayBatch, selected: Option<&str>) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        let now = self.lifecycle_time();
        let mut ops = Vec::new();
        let tree = SidebarTree::new(self);
        for original in &batch.items {
            let Some(item) = self.items.get(&original.id) else { continue };
            let mut item = item.clone();
            if &item != original || item.lifecycle != Lifecycle::Archived || item.lifecycle_changed_at != batch.changed_at { continue; }
            let profile = self.placement_profile(&item);
            let Some(space) = self.restore_space(&item, item.profile_id, profile.as_ref(), false) else { continue };
            self.place_restored_item(&mut item, space, false, || tree.children(&space.today).first().copied());
            item.lifecycle = Lifecycle::Unloaded;
            item.archive = None;
            item.lifecycle_changed_at = now;
            for (_, member, _) in tree.outline_entries(&item.id) {
                let was_grouped = member.archive.as_ref().is_some_and(|info| info.group.as_deref() == Some(item.id.as_str()));
                if was_grouped || (member.lifecycle == Lifecycle::Open && self.ancestors(&member.id).take_while(|ancestor| ancestor.id != item.id)
                    .all(|ancestor| matches!(ancestor.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))) {
                    let mut member = member.clone();
                    member.lifecycle = Lifecycle::Unloaded;
                    member.archive = None;
                    member.lifecycle_changed_at = now;
                    ops.push(Op::Put(Record::Item(member)));
                }
            }
            ops.push(Op::Put(Record::LastSelected { item: item.id.clone(), at: now }));
            ops.push(Op::Put(Record::Item(item)));
        }
        let selected = selected.filter(|id| self.ancestors(id).any(|ancestor| ops.iter().any(|op|
            matches!(op, Op::Put(Record::Item(restored)) if restored.id == ancestor.id))));
        for op in &ops { self.apply(op); }
        if let Some(id) = selected.filter(|id| self.is_selectable(id)) {
            let space = self.space_of(id).unwrap().id.clone();
            let mut state = self.window_state(window);
            self.set_shown_space(&mut state, &space);
            state.select(Some(id.into()));
            state.changed_at = now;
            let op = Op::Put(Record::Window(state));
            self.apply(&op);
            ops.push(op);
        }
        Ok(ops)
    }

    fn finish_item(&mut self, id: &str, archive: bool, changed_at: u64) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        self.finish_listed_item(id, archive, "tabs", changed_at, None)
    }

    fn finish_listed_item(&mut self, id: &str, archive: bool, source: &str, changed_at: u64,
        listed: Option<(&[(usize, &Item, bool)], usize)>) -> Result<Vec<Op>, EditError> {
        let item = self.items.get(id).ok_or_else(|| EditError(format!("unknown item {id}")))?;
        if !matches!(item.kind, ItemKind::Tab { .. } | ItemKind::Split { .. }) || self.is_archived(id) {
            return Err(EditError(format!("item {id} is not an open tab or split")));
        }
        let (root, today) = self.list_for(id).ok_or_else(|| EditError(format!("item {id} is not a workspace tab or split")))?;
        let space = self.space_of(id).unwrap();
        if item.membership.parent.as_deref().is_none_or(|parent|
            self.destination_space(item, parent, item.profile_id, Some(&space.profile), true).is_none()) {
            return Err(EditError(format!("item {id} has no eligible archive path")));
        }
        if !today && !archive && item.lifecycle == Lifecycle::Unloaded { return Err(EditError(format!("item {id} is already unloaded"))); }
        let today = today || archive;
        let rows;
        let (outline, position) = if let Some(listed) = listed { listed } else {
            rows = self.outline_entries(root);
            let position = rows.iter().position(|(_, item, _)| item.id == id).unwrap();
            (rows.as_slice(), position)
        };
        let mut changing = HashSet::from([id.to_string()]);
        if matches!(item.kind, ItemKind::Split { .. }) {
            let depth = outline[position].0;
            changing.extend(outline[position + 1..].iter().take_while(|(d, _, _)| *d > depth).map(|(_, i, _)| i.id.clone()));
        }
        if !today || self.is_private() {
            let mut parent = item.membership.parent.as_ref();
            while let Some(ancestor) = parent.and_then(|id| self.items.get(id)) {
                if matches!(ancestor.kind, ItemKind::Split { .. }) && !self.outline_entries(&ancestor.id).iter().any(|(_, i, _)| {
                    matches!(i.kind, ItemKind::Tab { .. }) && (i.lifecycle == Lifecycle::Open || (today && i.lifecycle == Lifecycle::Unloaded)) && !changing.contains(&i.id)
                }) {
                    changing.insert(ancestor.id.clone());
                    // The split goes as one row: every member inside it is this close's too,
                    // so neither the successor nor the history comes back to one of them.
                    changing.extend(self.outline_entries(&ancestor.id).into_iter().map(|(_, member, _)| member.id.clone()));
                }
                parent = ancestor.membership.parent.as_ref();
            }
        }
        let affected = if changing.len() == 1 || (today && !self.is_private()) {
            &outline[position..position + changing.len()]
        } else { outline };
        let mut ops: Vec<_> = affected.iter().filter_map(|(_, item, _)| self.items.get(&item.id))
            .filter(|item| changing.contains(&item.id) && !self.is_archived(&item.id)
            && (item.lifecycle == Lifecycle::Open || (today && item.lifecycle == Lifecycle::Unloaded)))
            .map(|item| {
                if self.is_private() { return Op::Delete(crate::model::Kind::Item, item.id.clone()); }
                let mut changed = item.clone();
                changed.lifecycle = if archive { Lifecycle::Archived } else if today { Lifecycle::Closed } else { Lifecycle::Unloaded };
                changed.lifecycle_changed_at = changed_at;
                if today {
                    changed.archive = Some(crate::model::ArchiveInfo {
                        profile: self.item_profile(id).cloned().unwrap_or_default(), source: source.into(),
                        group: None, source_today: Some(space.today.clone()),
                    });
                }
                Op::Put(Record::Item(changed))
            }).collect();
        let purge = self.history_purge_ops(&ops);
        if today && !self.is_private() {
            ops.retain(|op| matches!(op, Op::Put(Record::Item(item)) if item.id == id));
        }
        ops.extend(purge);
        let mut windows: Vec<_> = self.windows.values().collect();
        windows.sort_by(|a, b| a.id.cmp(&b.id));
        let eligible = |item: &Item| !changing.contains(&item.id) && (today || item.lifecycle == Lifecycle::Open);
        for before in windows {
            let mut state = before.clone();
            if state.selected.as_ref().is_some_and(|selected| changing.contains(selected)
                || self.items.get(selected).is_some_and(|item| matches!(item.kind, ItemKind::Split { .. })
                    && self.ancestors(id).any(|ancestor| ancestor.id == *selected)
                    && self.outline(selected).iter().all(|(_, pane)| !matches!(pane.kind, ItemKind::Tab { .. }) || changing.contains(&pane.id)))) {
                let mut parent = state.selected.as_ref().and_then(|id| self.items.get(id)).and_then(|item| item.membership.parent.as_ref());
                let mut split = None;
                while let Some(ancestor) = parent.and_then(|id| self.items.get(id)) {
                    if matches!(ancestor.kind, ItemKind::Split { .. }) && ancestor.lifecycle == Lifecycle::Open
                        && !changing.contains(&ancestor.id) && self.is_selectable(&ancestor.id) {
                        split = self.focused_member(&state.id, &ancestor.id, eligible);
                        break;
                    }
                    parent = ancestor.membership.parent.as_ref();
                }
                let in_space = |id: &str| state.shown_space.as_deref().is_some_and(|space| self.is_in_space(id, space));
                let candidate = |id: &str| {
                    #[cfg(any(test, feature = "test-counts"))]
                    crate::model::SUCCESSOR_PROBES.with(|count| count.set(count.get() + 1));
                    let item = self.items.get(id)?;
                    (matches!(item.kind, ItemKind::Tab { .. }) && eligible(item)
                        && in_space(id) && self.ancestors(id).take_while(|row| !matches!(row.kind, ItemKind::Container))
                            .all(|row| matches!(row.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
                                && (row.id == id || !self.folder_collapsed.get(&row.id).copied().unwrap_or(false))))
                        .then(|| item.id.clone())
                };
                let successor = split.or_else(|| state.history.iter().find_map(|id| candidate(id)))
                    .or_else(|| outline[position + 1..].iter().chain(outline[..position].iter().rev())
                        .filter(|(_, _, visible)| *visible)
                        .find_map(|(_, item, _)| candidate(&item.id)));
                state.select(successor);
            }
            // A later Today close can still select an unloaded row from history.
            state.history.retain(|id| !changing.contains(id));
            if state != *before {
                state.changed_at = changed_at;
                ops.push(Op::Put(Record::Window(state)));
            }
        }
        let selected: HashSet<_> = ops.iter().filter_map(|op| match op {
            Op::Put(Record::Window(state)) if state.selected.as_deref() != self.selected(&state.id) => state.selected.clone(), _ => None,
        }).collect();
        for op in &ops { self.apply(op); }
        let mut selected: Vec<_> = selected.into_iter().collect();
        selected.sort();
        for id in selected {
            ops.extend(self.flip_active(&id, changed_at));
            ops.extend(self.stamp_selection(&id, changed_at));
        }
        Ok(ops)
    }

    fn history_purge_ops(&self, changes: &[Op]) -> Vec<Op> {
        if self.is_private() { return Vec::new(); }
        use std::hash::BuildHasher;
        let mut deleted_at = None;
        changes.iter().filter_map(|op| {
            let (item, changed_at) = match op {
                Op::Put(Record::Item(item)) if item.lifecycle != Lifecycle::Unloaded => (item, item.lifecycle_changed_at),
                Op::Delete(crate::model::Kind::Item, id) => {
                    let item = self.items.get(id)?;
                    let now = *deleted_at.get_or_insert_with(|| self.lifecycle_time());
                    (item, now.max(item.lifecycle_changed_at.saturating_add(1)))
                }
                _ => return None,
            };
            if !matches!(item.kind, ItemKind::Tab { .. }) { return None; }
            let profile = if matches!(op, Op::Delete(..)) && self.item_profile_is_retired(&item.id) {
                let profile = match item.profile_id.and_then(|id| self.bound_directory(id)) {
                    Some(directory) => Profile::from_directory(directory),
                    None => self.history_profiles.get(&item.id)?.clone(),
                };
                if self.profile_deletions.contains_key(profile.directory()) { return None; }
                profile
            } else {
                if self.item_profile_is_blocked(&item.id) { return None; }
                self.item_profile(&item.id).or_else(|| self.history_profiles.get(&item.id)).cloned()
                    .or_else(|| self.archive_display_profile(&item.id))?
            };
            let random = std::collections::hash_map::RandomState::new();
            let id = format!("{:016x}{:016x}", random.hash_one(0u8), random.hash_one(1u8));
            Some((id, profile, item.id.clone(), changed_at))
        }).flat_map(|(id, profile, item, changed_at)| [
            Op::Put(Record::HistoryPurge { id, profile: profile.clone(), item: item.clone(), changed_at }),
            Op::Put(Record::HistoryProfile { item, profile }),
        ]).collect()
    }

    pub(crate) fn item_root(&self, id: &str) -> Option<&str> {
        let mut item = self.items.get(id)?;
        for _ in 0..self.items.len() {
            let Some(parent) = &item.membership.parent else { break };
            item = self.items.get(parent)?;
        }
        item.membership.parent.is_none().then_some(item.id.as_str())
    }

    pub(crate) fn list_for(&self, id: &str) -> Option<(&str, bool)> {
        let root = self.item_root(id)?;
        self.spaces.iter().find(|space| space.owns_root(root)).map(|space| (root, space.today == root))
    }

    // The selection's own test for "does this row belong to the space the window shows",
    // shared with the live coordinator: the row's outermost container decides.
    pub(crate) fn is_in_space(&self, id: &str, space: &str) -> bool {
        self.space_of(id).is_some_and(|owner| owner.id == space)
    }
}

impl Workspace {
    pub fn set_archive_after(&mut self, profile: crate::model::Profile, value: crate::model::ArchiveAfter) -> Vec<Op> {
        let ops = vec![Op::Put(Record::ArchiveAfter { profile, value })];
        for op in &ops { self.apply(op); }
        ops
    }

    // The New Tab row switch (D5). The built-in value (shown) is derived, never stored, so a
    // reset is a tombstone the way the routing default's reset is.
    pub fn set_new_tab_row_shown(&mut self, shown: bool) -> Vec<Op> {
        if self.settings.new_tab_row_shown == shown { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.new_tab_row_shown = shown;
        self.commit_settings(settings)
    }

    // The sideways scroll direction (D3). Same record as the New Tab row switch, so the two
    // travel together and either one's reset rewrites the other's value with them.
    pub fn set_space_scroll_direction(&mut self, direction: crate::model::SpaceScrollDirection) -> Vec<Op> {
        if self.settings.space_scroll_direction == direction { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.space_scroll_direction = direction;
        self.commit_settings(settings)
    }

    // The Tooltips switch (U27d, D4): every sidebar and header tooltip. Same record as the New
    // Tab row switch and the scroll direction, so the three travel together.
    pub fn set_tooltips_shown(&mut self, shown: bool) -> Vec<Op> {
        if self.settings.tooltips_shown == shown { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.tooltips_shown = shown;
        self.commit_settings(settings)
    }

    // U27i D9: where the Little Window's Open-in button sends the page. Same synced record as the
    // switches above, so every device opens a Little Window's page in the same destination.
    pub fn set_little_window_open_in(&mut self, open_in: crate::model::LittleWindowOpenIn) -> Vec<Op> {
        if self.settings.little_window_open_in == open_in { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.little_window_open_in = open_in;
        self.commit_settings(settings)
    }

    // U27i D8: whether a successful Open in closes the Little Window. Same synced record.
    pub fn set_little_window_close_after(&mut self, close: bool) -> Vec<Op> {
        if self.settings.little_window_close_after == close { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.little_window_close_after = close;
        self.commit_settings(settings)
    }

    // U27k D5: every window's theme. Same synced record as the switches above, so a second Mac
    // reads the theme the first one chose.
    pub fn set_theme(&mut self, theme: crate::model::Theme) -> Vec<Op> {
        if self.settings.theme == theme { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.theme = theme;
        self.commit_settings(settings)
    }

    // U27w W1: the eight site defaults, one write of the whole record. The pane edits one kind at
    // a time and the app pushes the whole record into Chromium's profiles. A value a kind cannot
    // take as a default is refused by the record's parse and by the FFI write; this assertion only
    // catches a caller inside the core that skips both.
    pub fn set_site_defaults(&mut self, defaults: crate::model::SiteDefaults) -> Vec<Op> {
        debug_assert!(defaults.invalid().is_none(), "site default refused by Chromium for its kind");
        if self.settings.site_defaults == defaults { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.site_defaults = defaults;
        self.commit_settings(settings)
    }

    // U27p P2/P3: the Privacy pane's cookie choice, GPC signal and history retention, one write
    // of the whole record. The app pushes the record into Chromium on every change and at every
    // window start, so the engine never keeps a different value from the one the pane shows.
    pub fn set_privacy(&mut self, privacy: crate::model::PrivacySettings) -> Vec<Op> {
        if self.settings.privacy == privacy { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.privacy = privacy;
        self.commit_settings(settings)
    }

    // P5b: the General pane's When Ararat opens. Same synced record as the switches above; the
    // app reads it at the launch site, and the core keeps no state of its own for it.
    pub fn set_startup(&mut self, startup: crate::model::StartupBehavior) -> Vec<Op> {
        if self.settings.startup == startup { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.startup = startup;
        self.commit_settings(settings)
    }

    pub fn set_warn_before_quitting(&mut self, warn: bool) -> Vec<Op> {
        if self.settings.warn_before_quitting == warn { return Vec::new(); }
        let mut settings = self.settings.clone();
        settings.warn_before_quitting = warn;
        self.commit_settings(settings)
    }

    // P5b: the General pane's downloads pair, one write of the whole device record (F3: the
    // folder is a path of this Mac, so it stays beside the Little Window frame rather than in the
    // synced Settings). The app pushes it into Chromium's prefs at the launch's first window and
    // after every change, so the pane and the browser never disagree about where a download goes.
    pub fn set_download_device(&mut self, device: crate::model::DownloadDevice) -> Vec<Op> {
        debug_assert!(device.invalid().is_none(), "a download folder must be an absolute path");
        if self.download_device == device { return Vec::new(); }
        let op = if device == crate::model::DownloadDevice::default() {
            Op::Delete(Kind::DownloadDevice, "workspace".into())
        } else {
            Op::Put(Record::DownloadDevice(device))
        };
        self.commit_edit(vec![op])
    }

    fn commit_settings(&mut self, settings: Settings) -> Vec<Op> {
        let op = if settings == Settings::default() {
            Op::Delete(Kind::Settings, "workspace".into())
        } else {
            Op::Put(Record::Settings(settings))
        };
        self.commit_edit(vec![op])
    }

    // U27h D8: the Little Window's frame is per device, so it is its own record kind (kept out
    // of the sync journal) rather than a field of the synced Settings. `None` forgets it.
    pub fn set_little_window_frame(&mut self, frame: Option<crate::model::LittleWindowFrame>) -> Vec<Op> {
        let op = match frame {
            Some(frame) => Op::Put(Record::LittleWindow(frame)),
            None => Op::Delete(Kind::LittleWindow, "workspace".into()),
        };
        self.commit_edit(vec![op])
    }

    // U27i D8: "Remember its size and place" and the global shortcut are per device too, so they
    // live in one record beside the frame. The built-in value is derived: a reset is a tombstone.
    pub fn set_little_window_remember_frame(&mut self, remember: bool) -> Vec<Op> {
        if self.little_window_device.remember_frame == remember { return Vec::new(); }
        let mut device = self.little_window_device.clone();
        device.remember_frame = remember;
        self.commit_little_window_device(device)
    }

    pub fn set_little_window_hot_key(&mut self, key: Option<crate::model::LittleWindowHotKey>) -> Vec<Op> {
        if self.little_window_device.hot_key == key { return Vec::new(); }
        let mut device = self.little_window_device.clone();
        device.hot_key = key;
        self.commit_little_window_device(device)
    }

    fn commit_little_window_device(&mut self, device: crate::model::LittleWindowDevice) -> Vec<Op> {
        let op = if device == crate::model::LittleWindowDevice::default() {
            Op::Delete(Kind::LittleWindowDevice, "workspace".into())
        } else {
            Op::Put(Record::LittleWindowDevice(device))
        };
        self.commit_edit(vec![op])
    }

    pub(crate) fn archive_selection_protection(&self) -> HashSet<Id> {
        self.archive_protection(self.windows.values().filter_map(|w| w.selected.as_ref()))
    }

    pub(crate) fn archive_protection<'a>(&self, items: impl Iterator<Item = &'a Id>) -> HashSet<Id> {
        let mut protected = HashSet::new();
        for id in items {
            protected.insert(id.clone());
            if let Some(split) = self.outermost_split(id) {
                protected.extend(self.outline_entries(&split).into_iter().map(|(_, i, _)| i.id.clone()));
            }
        }
        protected
    }

    pub(crate) fn derive_sync_archive(&self, now: u64, pending: &std::collections::BTreeSet<Id>) -> Result<Self, EditError> {
        let mut view = self.clone();
        view.repair_tree();
        let protected = view.archive_selection_protection();
        let mut expired = std::collections::HashMap::new();
        let mut outlines = Vec::new();
        let tree = SidebarTree::new(&view);
        for space in &view.spaces {
            let threshold = view.archive_after.get(&space.profile).copied().unwrap_or_default().millis() / 60_000;
            let outline = tree.outline_entries(&space.today);
            for (_, item, _) in &outline {
                if !matches!(item.kind, ItemKind::Tab { .. }) || view.is_archived(&item.id) {
                    continue;
                }
                let last = view.ancestors(&item.id).filter_map(|p| view.last_selected.get(&p.id)).chain(view.repaired_today.get(&item.id)).max()
                    .copied().unwrap_or(item.lifecycle_changed_at) / 60_000;
                let expiry = last + threshold + 1;
                if protected.contains(&item.id) || view.ancestors(&item.id).any(|p| pending.contains(&p.id)) {
                    continue;
                }
                if now / 60_000 >= expiry {
                    expired.insert(item.id.as_str(), expiry * 60_000);
                }
            }
            outlines.push(outline);
        }
        if expired.is_empty() { return Ok(view); }
        view.check_tree().map_err(EditError)?;
        let mut next = view.clone();
        next.archive_expired(outlines, expired)?;
        Ok(next)
    }

    pub fn refresh_selected_today(&mut self, now: u64) -> Vec<Op> {
        self.refresh_today(now, &self.archive_selection_protection(), &HashSet::new())
    }

    pub(crate) fn refresh_today(&mut self, now: u64, active: &HashSet<Id>, previous: &HashSet<Id>) -> Vec<Op> {
        if self.is_private() { return Vec::new(); }
        let mut ops = Vec::new();
        for id in active.union(previous) {
            if self.items.get(id).is_some_and(|i| matches!(i.kind, ItemKind::Tab { .. }))
                && self.list_for(id).is_some_and(|(_, today)| today)
                && (!active.contains(id) || self.last_selected.get(id).is_none_or(|at| now.saturating_sub(*at) >= 3_600_000))
            {
                ops.extend(self.stamp_selection(id, now));
            }
        }
        ops
    }

    pub fn auto_archive(&mut self, now: u64) -> Result<Vec<Op>, EditError> {
        self.auto_archive_except(now, HashSet::new())
    }

    pub(crate) fn auto_archive_except(&mut self, now: u64, mut protected: HashSet<Id>) -> Result<Vec<Op>, EditError> {
        self.check_tree().map_err(EditError)?;
        protected.extend(self.archive_selection_protection());
        let mut expired = std::collections::HashMap::new();
        let mut stamp = None;
        let mut outlines = Vec::new();
        let mut ops = Vec::new();
        let tree = SidebarTree::new(self);
        for space in &self.spaces {
            let threshold = self.archive_after.get(&space.profile).copied().unwrap_or_default().millis();
            let outline = tree.outline_entries(&space.today);
            for (_, item, _) in &outline {
                if matches!(item.kind, ItemKind::Tab { .. }) && matches!(item.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
                {
                    if self.is_archived(&item.id) { continue; }
                    match self.ancestors(&item.id).filter_map(|item| self.last_selected.get(&item.id)).chain(self.repaired_today.get(&item.id)).max() {
                        None => ops.push(Op::Put(Record::LastSelected { item: item.id.clone(), at: now })),
                        Some(at) if !protected.contains(&item.id) && now.saturating_sub(*at) > threshold => { expired.insert(item.id.as_str(), *stamp.get_or_insert_with(|| self.lifecycle_time())); }
                        _ => {},
                    }
                }
            }
            outlines.push(outline);
        }
        if ops.is_empty() && expired.is_empty() { return Ok(ops); }
        let mut next = self.clone();
        for op in &ops { next.apply(op); }
        if !expired.is_empty() {
            ops.extend(next.archive_expired(outlines, expired)?);
        }
        *self = next;
        Ok(ops)
    }

    fn archive_expired(&mut self, outlines: Vec<Vec<(usize, &Item, bool)>>, expired: std::collections::HashMap<&str, u64>) -> Result<Vec<Op>, EditError> {
        let mut ops = Vec::new();
        for outline in outlines {
            let mut skip = 0;
            for (position, &(depth, item, _)) in outline.iter().enumerate() {
                if position < skip { continue; }
                let now = if matches!(item.kind, ItemKind::Split { .. }) && self.outermost_split(&item.id).as_ref() == Some(&item.id) {
                    let members = outline[position + 1..].iter().take_while(|(d, _, _)| *d > depth);
                    let mut tabs = members.clone().filter(|(_, child, _)|
                        matches!(child.kind, ItemKind::Tab { .. }) && !self.is_archived(&child.id)).peekable();
                    if tabs.peek().is_none() { continue; }
                    let Some(last) = tabs.try_fold(0, |last, (_, child, _)|
                        expired.get(child.id.as_str()).map(|at| last.max(*at))) else { continue; };
                    skip = position + 1 + members.count();
                    last
                } else if let Some(at) = expired.get(item.id.as_str()) { *at } else { continue; };
                ops.extend(self.finish_listed_item(&item.id, true, "automatic", now, Some((&outline, position)))?);
            }
        }
        Ok(ops)
    }
}

impl Workspace {
    pub fn protect_repaired_today(&mut self, repairs: &[Op], now: u64) -> Vec<Op> {
        let mut ops = self.prune_today_protection();
        let changed: std::collections::HashSet<_> = repairs.iter().filter_map(|op| match op {
            Op::Put(Record::Item(row)) => Some(&row.id),
            _ => None,
        }).collect();
        if changed.is_empty() { return ops; }
        for (id, item) in &self.items {
            if !matches!(item.kind, ItemKind::Tab { .. }) || self.repaired_today.contains_key(id)
                || !self.ancestors(id).any(|row| changed.contains(&row.id))
                || !self.list_for(id).is_some_and(|(_, today)| today) || self.is_archived(id) { continue; }
            self.repaired_today.insert(id.clone(), now);
            ops.push(Op::Put(Record::RepairedToday { item: id.clone(), at: now }));
        }
        ops
    }

    pub(crate) fn prune_today_protection(&mut self) -> Vec<Op> {
        let deletes: Vec<_> = self.repaired_today.keys()
            .filter(|id| !self.list_for(id).is_some_and(|(_, today)| today) || self.is_archived(id))
            .map(|id| Op::Delete(Kind::RepairedToday, id.clone())).collect();
        for op in &deletes { self.apply(op); }
        deletes
    }

    pub fn stamp_selection(&mut self, id: &str, now: u64) -> Vec<Op> {
        self.selection_stamps(id, now, false)
    }

    pub fn renew_expired(&mut self, id: &str, now: u64) -> Vec<Op> {
        self.selection_stamps(id, now, true)
    }

    fn selection_stamps(&mut self, id: &str, now: u64, renew: bool) -> Vec<Op> {
        if self.is_private() { return Vec::new(); }
        let mut ids = vec![id.to_string()];
        if self.items.get(id).is_some_and(|i| matches!(i.kind, ItemKind::Split { .. } | ItemKind::Folder)) {
            ids.extend(self.outline_entries(id).into_iter().map(|(_, item, _)| item.id.clone()));
        }
        let ops: Vec<_> = ids.into_iter().filter(|id| self.items.get(id).is_some_and(|i|
            matches!(i.kind, ItemKind::Tab { .. }) && matches!(i.lifecycle, Lifecycle::Open | Lifecycle::Unloaded))
            && !self.is_archived(id) && (renew || self.last_selected.get(id) != Some(&now)))
            .map(|item| Op::Put(Record::LastSelected { item, at: now })).collect();
        for op in &ops { self.apply(op); }
        ops
    }
}

// Air Traffic Control edits. One record per rule, so two devices that add, edit, move or
// delete different rules before they sync both get applied (architecture 8.3 merges per
// record). The rule's order key follows the item keys: a write lands between its
// neighbours' keys, and a move onto a tied run re-keys that run, so the same records give
// every device the same rule order.
impl Workspace {
    pub fn add_rule(&mut self, mut rule: crate::routing::Rule) -> Result<Vec<Op>, EditError> {
        if rule.id.trim().is_empty() { return Err(EditError("rule id is empty".into())); }
        if self.routing_rules.contains_key(&rule.id) {
            return Err(EditError(format!("rule {} already exists", rule.id)));
        }
        self.check_routing_destination(&rule.destination, Some(&rule.profile))?;
        for condition in &mut rule.conditions { condition.strip_controls(); }
        // New rules join at the end: one key after the last rule in the order now has (the
        // key is independent of how the tied run after it scores, ties fall back to the id).
        let last = self.routing_rules.values().map(|s| s.order.as_str()).max();
        let order = crate::order::key_between(last, None);
        Ok(self.commit_edit(vec![Op::Put(Record::RoutingRule { order, rule })]))
    }

    pub fn edit_rule(&mut self, rule: crate::routing::Rule) -> Result<Vec<Op>, EditError> {
        if rule.id.trim().is_empty() { return Err(EditError("rule id is empty".into())); }
        let Some(stored) = self.routing_rules.get(&rule.id) else {
            return Err(EditError(format!("unknown rule {}", rule.id)));
        };
        // A rule's profile is fixed at its start (add or import): the edit answers to the
        // stored one, not to whatever the caller resent, so a stale row cannot move the
        // rule into another profile by rewriting it whole.
        let mut rule = rule;
        rule.profile = stored.rule.profile.clone();
        for condition in &mut rule.conditions { condition.strip_controls(); }
        // An edit that changes nothing writes nothing.
        if stored.rule == rule { return Ok(Vec::new()); }
        // Only a destination the edit changes to is checked: one keeping the rule's current
        // destination (a text or style change only) still writes, so a rule whose space was
        // deleted can still be fixed.
        if stored.rule.destination != rule.destination {
            self.check_routing_destination(&rule.destination, Some(&rule.profile))?;
        }
        // The order key stays: an edit changes what the rule does, not where it sits.
        let op = Op::Put(Record::RoutingRule { order: stored.order.clone(), rule });
        Ok(self.commit_edit(vec![op]))
    }

    pub fn delete_rule(&mut self, id: &str) -> Result<Vec<Op>, EditError> {
        if !self.routing_rules.contains_key(id) {
            return Err(EditError(format!("unknown rule {id}")));
        }
        let op = Op::Delete(Kind::RoutingRule, id.into());
        Ok(self.commit_edit(vec![op]))
    }

    pub fn move_rule(&mut self, id: &str, index: usize) -> Result<Vec<Op>, EditError> {
        let list = self.routing().rules;
        let others: Vec<_> = list.iter().filter(|rule| rule.id != id).map(|rule| &self.routing_rules[&rule.id]).collect();
        // The range is checked before the id, so a bad index is reported for an unknown one too.
        if index > others.len() { return Err(EditError("rule index out of range".into())); }
        let position = list.iter().position(|rule| rule.id == id)
            .ok_or_else(|| EditError(format!("unknown rule {id}")))?;
        // A move to the position the rule already holds changes nothing.
        if position == index { return Ok(Vec::new()); }
        let (key, mut ops) = insertion_key(&others, index, id, |stored| (&stored.order, &stored.rule.id),
            |stored, order| Record::RoutingRule { order, rule: stored.rule.clone() })?;
        ops.push(Op::Put(Record::RoutingRule { order: key, rule: list[position].clone() }));
        Ok(self.commit_edit(ops))
    }

    // The default destination belongs to no rule, so only existence decides its space; a
    // Little window still names a profile the workspace has.
    fn check_routing_destination(&self, destination: &crate::routing::Destination, profile: Option<&Profile>) -> Result<(), EditError> {
        if profile.is_some_and(|p| self.profile_deletions.contains_key(p.directory())) {
            return Err(EditError("the route's profile has been deleted".into()));
        }
        match destination {
            crate::routing::Destination::Space(crate::routing::SpaceTarget::Space(id)) => {
                let space = self.spaces.iter().find(|space| &space.id == id)
                    .ok_or_else(|| EditError(format!("unknown space {id}")))?;
                if profile.is_some_and(|profile| &space.profile != profile) {
                    return Err(EditError(format!("space {id} belongs to another profile")));
                }
            }
            crate::routing::Destination::LittleWindow(profile) => {
                if self.profile_deletions.contains_key(profile.directory()) {
                    return Err(EditError("the destination profile has been deleted".into()));
                }
                if let Profile::Named(name) = profile {
                    if !self.is_regular_profile(name) {
                        return Err(EditError(format!("unknown profile {name}")));
                    }
                }
            }
            crate::routing::Destination::Space(crate::routing::SpaceTarget::MostRecent) => {},
        }
        Ok(())
    }

    pub fn set_default_destination(&mut self, destination: crate::routing::Destination) -> Result<Vec<Op>, EditError> {
        self.check_routing_destination(&destination, None)?;
        // An edit that changes nothing writes nothing.
        if self.routing_default == destination { return Ok(Vec::new()); }
        let op = Self::routing_default_op(destination);
        Ok(self.commit_edit(vec![op]))
    }

    pub(crate) fn routing_default_op(destination: crate::routing::Destination) -> Op {
        // The built-in default is derived, never stored (like to_ops emits no record for it):
        // a reset deletes the stored record, so the journal replays it as a delete instead of
        // holding a row that only restates the built-in value.
        let id = "workspace".to_string();
        if destination == crate::routing::Destination::default() {
            Op::Delete(Kind::RoutingDefault, id)
        } else {
            Op::Put(Record::RoutingDefault { destination })
        }
    }
}

#[test]
fn timer_archive_uses_the_last_pane_and_the_current_limit() {
    let mut ws = Workspace::default();
    ws.create_space("w", "Home", "home").unwrap();
    ws.create_tab("w", "https://a.test").unwrap();
    let a = ws.selected("w").unwrap().to_owned();
    ws.create_tab("w", "https://b.test").unwrap();
    let b = ws.selected("w").unwrap().to_owned();
    let (_, pair) = ws.make_split(&a, &b, crate::model::SplitSide::Right).unwrap();
    ws.windows.clear();
    ws.last_selected.clear();
    ws.last_selected.insert(a, 60_000);
    ws.last_selected.insert(b, 180_000);
    ws.last_selected.insert(pair.split.clone(), 120_000);
    for limit in [crate::model::ArchiveAfter::Hours12, crate::model::ArchiveAfter::Hours24] {
        ws.archive_after.insert(crate::model::Profile::Default, limit);
        let expiry = limit.millis() + 240_000;
        for now in [expiry, expiry + 60_000_000] {
            let view = ws.derive_sync_archive(now, &Default::default()).unwrap();
            assert!(view.is_archived(&pair.split));
            assert_eq!(view.items[&pair.split].lifecycle_changed_at, expiry);
        }
    }
    assert!(!ws.is_archived(&pair.split));
}
