use std::{cmp::Reverse, collections::{BTreeMap, BTreeSet, BinaryHeap}};

use crate::model::{Id, Item, ItemKind, Lifecycle, Op, Profile, ProfileId, Record, Space, Workspace};

enum Walk {
    Root,
    Cycle(Vec<Id>),
    Orphan(Id),
}

impl Workspace {
    pub fn check_tree(&self) -> Result<(), String> {
        #[cfg(any(test, feature = "test-counts"))]
        crate::model::TREE_CHECKS.with(|checks| checks.set(checks.get() + 1));
        for id in self.sorted_ids() {
            if matches!(self.items[&id].kind, ItemKind::Container) && self.items[&id].membership.parent.is_some() {
                return Err(format!("container {id} has a parent"));
            }
            match self.walk(&id) {
                Walk::Root => {}
                Walk::Cycle(ids) => return Err(format!("cycle {ids:?}")),
                Walk::Orphan(at) if self.detached_archive(&at) => {}
                Walk::Orphan(at) => return Err(format!("{id} is cut off at {at}")),
            }
        }
        Ok(())
    }

    pub(crate) fn ancestors<'a>(&'a self, id: &str) -> impl Iterator<Item = &'a Item> + 'a {
        std::iter::successors(self.items.get(id), |item| self.items.get(item.membership.parent.as_deref()?))
            .take(self.items.len())
    }

    pub fn is_archived(&self, id: &str) -> bool {
        let owner = self.items.get(id).and_then(|item| item.profile_id);
        self.ancestors(id).take_while(|item| owner == item.profile_id || matches!(item.kind, ItemKind::Container))
            .any(|item| matches!(item.lifecycle, Lifecycle::Closed | Lifecycle::Archived))
    }

    pub(crate) fn placement_profile(&self, item: &Item) -> Option<Profile> {
        if let Some(owner) = item.profile_id {
            return self.bound_directory(owner).map(Profile::from_directory);
        }
        item.archive.as_ref().map(|info| info.profile.clone())
            .or_else(|| self.space_of(&item.id).map(|space| space.profile.clone()))
            .or_else(|| item.membership.previous_parent.as_deref().and_then(|id| self.space_of(id)).map(|space| space.profile.clone()))
    }

    pub(crate) fn destination_space(&self, item: &Item, parent: &str, owner: Option<ProfileId>,
        profile: Option<&Profile>, live: bool) -> Option<&Space> {
        let mut child = &item.kind;
        for ancestor in self.ancestors(parent) {
            let foreign = ancestor.profile_id != owner
                && (ancestor.profile_id.is_some() || !matches!(ancestor.kind, ItemKind::Container));
            if ancestor.id == item.id || foreign
                || (live && matches!(ancestor.lifecycle, Lifecycle::Closed | Lifecycle::Archived)) {
                return None;
            }
            match (&ancestor.kind, child) {
                (ItemKind::Container, _) if ancestor.membership.parent.is_none() => {
                    return self.spaces.iter().find(|space| space.owns_root(&ancestor.id)
                        && profile.is_none_or(|p| p == &space.profile)
                        && owner.is_none_or(|id| self.logical_profile_id(space.profile.directory()) == Some(id))
                        && (self.is_private() || (Profile::regular_directory(space.profile.directory())
                            && !self.profile_deletions.contains_key(space.profile.directory())
                            && !owner.is_some_and(|id| self.retired_profiles.contains(&id))))
                        && (space.favorites.as_ref() != Some(&ancestor.id) || matches!(child, ItemKind::Tab { .. })));
                }
                (ItemKind::Folder, ItemKind::Tab { .. } | ItemKind::Folder | ItemKind::Split { .. }) |
                (ItemKind::Split { .. }, ItemKind::Tab { .. } | ItemKind::Split { .. }) => {}
                _ => return None,
            }
            child = &ancestor.kind;
        }
        None
    }

    pub(crate) fn fallback_today(&self, item: &Item, owner: Option<ProfileId>, profile: Option<&Profile>,
        source: Option<&str>) -> Option<&Space> {
        let eligible = |space: &&Space| self.destination_space(item, &space.today, owner, profile, true).is_some();
        source.and_then(|id| self.spaces.iter().find(|space| space.today == id)).filter(eligible)
            .or_else(|| self.spaces.iter().find(eligible))
    }

    pub fn stranded_tab(&self, item: &Item) -> bool {
        matches!(item.kind, ItemKind::Tab { .. }) && self.space_of(&item.id).is_none()
            && self.fallback_today(item, item.profile_id, self.placement_profile(item).as_ref(), None).is_none()
    }

    pub fn repair_tree(&mut self) -> Vec<Op> {
        self.repair_tree_with_pending(&BTreeMap::new())
    }

    pub(crate) fn repair_tree_with_pending(&mut self, moves: &BTreeMap<Id, usize>) -> Vec<Op> {
        let ids = self.sorted_ids();
        let mut changed = BTreeSet::new();
        for id in &ids {
            let item = self.items.get_mut(id).unwrap();
            if matches!(item.kind, ItemKind::Container) && item.membership.parent.is_some() {
                item.membership.previous_parent = item.membership.parent.take();
                changed.insert(id.clone());
            }
        }
        for id in &ids {
            while let Some((id, cycle)) = match self.walk(id) {
                Walk::Cycle(cycle) => cycle.into_iter().min_by(|a, b|
                    (moves.get(a), &self.items[a].membership.hlc, a)
                        .cmp(&(moves.get(b), &self.items[b].membership.hlc, b))).map(|id| (id, true)),
                Walk::Orphan(at) if !self.detached_archive(&at) => Some((at, false)),
                _ => None,
            } {
                self.repair_item(&id, cycle);
                changed.insert(id);
            }
        }
        let mut misplaced: BinaryHeap<_> = ids.iter().filter(|id| self.is_misplaced(id))
            .map(|id| Reverse((self.ancestors(id).count(), id.clone()))).collect();
        if !misplaced.is_empty() {
            let mut children: BTreeMap<_, Vec<_>> = BTreeMap::new();
            for item in self.items.values() {
                if let Some(parent) = &item.membership.parent { children.entry(parent.clone()).or_default().push(item.id.clone()); }
            }
            while let Some(Reverse((_, id))) = misplaced.pop() {
                if !self.is_misplaced(&id) { continue; }
                self.repair_item(&id, false);
                let mut below = children.get(&id).cloned().unwrap_or_default();
                while let Some(id) = below.pop() {
                    if self.is_misplaced(&id) { misplaced.push(Reverse((self.ancestors(&id).count(), id.clone()))); }
                    below.extend(children.get(&id).into_iter().flatten().cloned());
                }
                changed.insert(id);
            }
        }
        changed.into_iter().map(|id| Op::Put(Record::Item(self.items[&id].clone()))).collect()
    }

    fn detached_archive(&self, id: &str) -> bool {
        let item = &self.items[id];
        self.is_archived(id) && (item.membership.parent.is_none()
            || item.archive.as_ref().and_then(|info| info.source_today.as_ref())
                .is_some_and(|today| !self.spaces.iter().any(|space| &space.today == today)))
    }

    fn is_misplaced(&self, id: &str) -> bool {
        let item = &self.items[id];
        let Some(parent) = item.membership.parent.as_deref() else { return false };
        if self.ancestors(parent).any(|ancestor| ancestor.id != id &&
            ancestor.profile_id == item.profile_id && ancestor.membership.parent.is_none() && self.is_archived(&ancestor.id)) {
            return false;
        }
        let profile = self.placement_profile(item);
        self.destination_space(item, parent, item.profile_id, profile.as_ref(), false).is_none()
            && (!self.is_archived(id) || self.space_of(id).is_some())
    }

    fn repair_item(&mut self, id: &str, cycle: bool) {
        let item = &self.items[id];
        let profile = self.placement_profile(item);
        let previous = item.membership.previous_parent.as_deref();
        let source = item.archive.as_ref().and_then(|info| info.source_today.as_deref())
            .or_else(|| previous.and_then(|p| self.space_of(p)).map(|space| space.today.as_str()))
            .or_else(|| self.space_of(id).map(|space| space.today.as_str()));
        let target = previous.filter(|parent| cycle
            && self.destination_space(item, parent, item.profile_id, profile.as_ref(), true).is_some())
            .map(str::to_owned)
            .or_else(|| self.fallback_today(item, item.profile_id, profile.as_ref(), source).map(|space| space.today.clone()));
        let item = self.items.get_mut(id).unwrap();
        if target.is_none() && !matches!(item.lifecycle, Lifecycle::Archived | Lifecycle::Closed) {
            item.lifecycle = Lifecycle::Archived;
            item.archive = profile.map(|profile| crate::model::ArchiveInfo {
                profile, source: "tabs".into(), group: None, source_today: None,
            });
        }
        item.membership.previous_parent = std::mem::replace(&mut item.membership.parent, target);
    }

    pub fn collapse_splits(&mut self) {
        let mut splits: Vec<_> = self.items.values().filter(|item| matches!(item.kind, ItemKind::Split { .. }) && !self.is_archived(&item.id))
            .map(|item| (Reverse(self.ancestors(&item.id).count()), item.id.clone())).collect();
        splits.sort();
        let mut removed = BTreeSet::new();
        for (_, id) in splits {
            let factors = self.split_factors(&id).unwrap();
            match factors.as_slice() {
                [] => { self.items.remove(&id); removed.insert(id); }
                [(child_id, _)] => {
                    let split = self.items.remove(&id).unwrap();
                    let child = self.items.get_mut(child_id).unwrap();
                    child.membership.parent = split.membership.parent.clone();
                    child.membership.order = split.membership.order;
                    if let Some(parent) = split.membership.parent.as_ref().and_then(|id| self.items.get_mut(id))
                        && let ItemKind::Split { width_factors, .. } = &mut parent.kind {
                        width_factors.retain(|(key, _)| key != child_id);
                        for (key, _) in width_factors {
                            if *key == id { *key = child_id.clone(); }
                        }
                    }
                    removed.insert(id);
                }
                _ => {
                    if let ItemKind::Split { width_factors, .. } = &mut self.items.get_mut(&id).unwrap().kind {
                        *width_factors = factors;
                    }
                }
            }
        }
        let mut orphans: Vec<_> = self.items.values()
            .filter(|item| item.membership.parent.as_deref().is_some_and(|parent| removed.contains(parent)))
            .map(|item| item.id.clone()).collect();
        orphans.sort();
        for id in orphans {
            if matches!(self.items[&id].kind, ItemKind::Container) {
                let item = self.items.get_mut(&id).unwrap();
                item.membership.previous_parent = item.membership.parent.take();
            } else if !self.detached_archive(&id) {
                self.repair_item(&id, false);
            }
        }
    }

    fn sorted_ids(&self) -> Vec<Id> {
        let mut ids: Vec<_> = self.items.keys().cloned().collect();
        ids.sort();
        ids
    }

    fn walk(&self, start: &str) -> Walk {
        let mut path: Vec<&str> = Vec::new();
        let mut id = start;
        loop {
            if matches!(self.items[id].kind, ItemKind::Container) { return Walk::Root; }
            if let Some(pos) = path.iter().position(|p| *p == id) {
                return Walk::Cycle(path[pos..].iter().map(|s| s.to_string()).collect());
            }
            path.push(id);
            match self.items[id].membership.parent.as_deref().and_then(|p| self.items.get_key_value(p)) {
                Some((parent, _)) => id = parent,
                None => return Walk::Orphan(id.to_string()),
            }
        }
    }
}
