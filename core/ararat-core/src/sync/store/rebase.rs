use super::*;
use records::ApplyError;
use crate::{
    model::{Hlc, Lifecycle},
    sync::merge::References,
};

pub(super) struct Rebase {
    now: u64,
    settled: BTreeMap<Key, Option<Vec<u8>>>,
    pub(super) generations: BTreeMap<Key, crate::sync::merge::Dot>,
    refs: References,
    view: Workspace,
    moves: u32,
    pub(super) opaque: BTreeSet<Key>,
}

pub(super) fn replay(
    tx: &Transaction<'_>,
    local: &Workspace,
    state: &LogState,
) -> Result<Rebase> {
    'retry: loop {
        let mut replay = Rebase::new(local, state, 0)?;
        let mut query =
            tx.prepare_cached("SELECT intent, status, ordinal FROM sync_outbox ORDER BY ordinal")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let (raw, status): (Vec<u8>, String) = (row.get(0)?, row.get(1)?);
            let mut removed = false;
            let edits = serde_json::from_slice::<Vec<Edit>>(&raw)?;
            if status == "review" && review::metadata(&edits)?.detached {
                continue;
            }
            for mut edit in edits {
                if edit.newer {
                    replay.opaque.insert(edit.key.clone());
                } else if status == "queued" {
                    edit.after = match edit.reapply(replay.shared(&edit.key)) {
                        Ok(after) => after,
                        Err(ApplyError::Invalid(error)) => return Err(error),
                        Err(ApplyError::Conflict(key, error)) => {
                            if edit.generation.is_some()
                                && edit.generation
                                    != replay.generations.get(&edit.entity_key()).copied()
                            {
                                return Err(error);
                            }
                            let ordinal = row.get(2)?;
                            drop(rows);
                            review::hold(tx, local, state, ordinal, key)?;
                            continue 'retry;
                        }
                    };
                }
                removed |= match edit.key.kind.as_str() {
                    "profile_deletion" => true,
                    "space" => edit.after.is_none(),
                    "item" => {
                        edit.after.is_none()
                            && replay
                                .view
                                .items
                                .get(&edit.key.id)
                                .is_some_and(|item| !matches!(item.kind, ItemKind::Tab { .. }))
                    }
                    _ => false,
                };
                replay.settle(vec![edit])?;
            }
            if removed {
                replay.view.repair_tree();
            }
        }
        replay.view.repair_tree();
        return Ok(replay);
    }
}

fn repair_from(tx: &Transaction<'_>, local: &Workspace, state: &LogState) -> Result<Vec<Op>> {
    let mut repaired = local.clone();
    let replay = replay(tx, local, state)?;
    let mut changed = BTreeSet::new();
    for id in replay.derived() {
        let (shown, shared) = (&replay.view.items[id], &replay.refs.items[id]);
        let Some(item) = repaired.items.get_mut(id) else {
            continue;
        };
        if item.membership.parent != shared.membership.parent
            || item.membership.previous_parent != shared.membership.previous_parent
        {
            continue;
        }
        item.membership.parent = shown.membership.parent.clone();
        item.membership.previous_parent = shown.membership.previous_parent.clone();
        if shown.membership.parent.is_none() && shared.state == ItemState::Live {
            item.lifecycle = shown.lifecycle;
            item.lifecycle_changed_at = shown.lifecycle_changed_at;
            item.archive = shown.archive.clone();
        }
        changed.insert(id.clone());
    }
    let mut ops: Vec<_> = changed
        .iter()
        .map(|id| Op::Put(Record::Item(repaired.items[id].clone())))
        .collect();
    ops.extend(repaired.repair_tree());
    Ok(ops)
}

pub(crate) fn stored_repair(tx: &Transaction<'_>, local: &Workspace) -> Result<Vec<Op>> {
    if local.clone().repair_tree().is_empty() {
        return Ok(Vec::new());
    }
    repair_from(tx, local, &load_state(tx)?)
}

fn item_body(key: &Key, raw: Option<&[u8]>) -> Result<Option<records::ItemBody>> {
    Ok(
        match raw
            .map(|raw| records::parse(key, raw))
            .transpose()?
            .flatten()
        {
            Some(Body::Item(item)) => Some(item),
            _ => None,
        },
    )
}

pub(super) fn shared_view(local: &Workspace, state: &LogState) -> Result<Workspace> {
    let mut view = local.clone();
    view.spaces.clear();
    view.items.clear();
    for op in state.materialization(local, local, &BTreeSet::new())? {
        view.apply(&op);
    }
    view.repair_tree();
    Ok(view)
}

impl Rebase {
    fn new(local: &Workspace, state: &LogState, now: u64) -> Result<Self> {
        let winners = state.winners();
        let generations = winners
            .iter()
            .filter_map(|(key, e)| Some((key.clone(), e.generation?)))
            .collect();
        let settled: BTreeMap<_, _> = winners
            .into_iter()
            .map(|(key, entry)| (key, entry.operation.body))
            .collect();
        let mut refs = References::default();
        for (key, raw) in &settled {
            refs.set(key, raw.as_deref())?;
        }

        Ok(Self {
            now,
            settled,
            generations,
            refs,
            view: shared_view(local, state)?,
            moves: 0,
            opaque: state.opaque_keys(),
        })
    }

    fn shared(&self, key: &Key) -> Option<&[u8]> {
        self.settled.get(key).and_then(Option::as_deref)
    }

    fn derived(&self) -> impl Iterator<Item = &String> {
        self.refs.items.iter().filter_map(|(id, shared)| {
            let shown = &self.view.items.get(id)?.membership;
            (shown.parent != shared.membership.parent
                || shown.previous_parent != shared.membership.previous_parent)
                .then_some(id)
        })
    }

    fn note_creations(&mut self, edits: &[Edit]) {
        for edit in edits.iter().filter(|e| e.starts_generation()) {
            self.generations.remove(&edit.key);
        }
    }

    fn settle(&mut self, edits: Vec<Edit>) -> Result<()> {
        self.note_creations(&edits);
        for edit in edits {
            self.refs.set(&edit.key, edit.after.as_deref())?;
            self.show(&edit)?;
            self.settled.insert(edit.key, edit.after);
        }
        Ok(())
    }

    fn show(&mut self, edit: &Edit) -> Result<()> {
        let after = item_body(&edit.key, edit.after.as_deref())?;
        let before = item_body(&edit.key, self.shared(&edit.key))?;
        let stays = matches!((&before, &after), (Some(before), Some(after)) if before.same_placement(after));
        let shown = self.view.items.get(&edit.key.id).filter(|_| stays).cloned();
        for op in records::reflect(
            &self.view,
            &self.view,
            &edit.key,
            edit.after.as_deref(),
            &self.refs.retired,
            self.now,
        )? {
            self.view.apply(&op);
        }
        let Some(item) = self.view.items.get_mut(&edit.key.id) else {
            return Ok(());
        };
        if let Some(shown) = shown {
            item.membership = shown.membership;
            if item.membership.parent.is_none()
                && !matches!(shown.lifecycle, Lifecycle::Open | Lifecycle::Unloaded)
            {
                item.lifecycle = shown.lifecycle;
                item.lifecycle_changed_at = shown.lifecycle_changed_at;
                item.archive = shown.archive;
            }
        } else if after.is_some() {
            self.moves += 1;
            item.membership.hlc = Hlc {
                millis: u64::MAX,
                counter: self.moves,
                node: String::new(),
            };
        }
        Ok(())
    }

}
