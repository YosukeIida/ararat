use super::*;

pub(super) struct ReceivedRows {
    pub frontiers: BTreeSet<Key>,
    pub items: Vec<Digest>,
}

pub(super) enum Change<'a> {
    Control,
    Dismiss,
    Rebase(BTreeSet<Key>),
    Evidence,
    Install,
    Recover,
    Reset,
    Receive {
        rotated: bool,
        state: &'a State,
        map: &'a Map,
        released: BTreeSet<Key>,
        local_deletions: BTreeMap<Key, RestoreLoss>,
        foreign: BTreeSet<String>,
        removed: usize,
    },
    Rotate,
}
#[derive(Serialize, Deserialize)]
pub(super) enum Refresh {
    None,
    All,
    Reset,
    Keys(BTreeSet<Key>),
}
impl Change<'_> {
    pub(super) fn refresh(&self, current: &State) -> Refresh {
        match self {
            Self::Rebase(keys) if keys.is_empty() => Refresh::None,
            Self::Rebase(keys) => Refresh::Keys(keys.clone()),
            Self::Reset | Self::Receive { rotated: true, .. } => Refresh::Reset,
            Self::Install | Self::Recover => Refresh::All,
            Self::Receive { state, released, .. } => {
                let old = state.winning();
                let changed = current
                    .winning()
                    .iter()
                    .filter(|(k, e)| old.get(k) != Some(*e) || current.activity_changed(state, k))
                    .map(|(k, _)| k.clone())
                    .chain(released.iter().cloned())
                    .collect::<BTreeSet<_>>();
                if changed.iter().any(|k| k.kind == "profile_deletion") {
                    Refresh::All
                } else {
                    Refresh::Keys(changed)
                }
            }
            _ => Refresh::None,
        }
    }
}
#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum Row {
    Directory,
    Frontier(Key),
    Item(Digest),
    Mask(usize),
    Ancestor(u64),
    Own(Group, u64),
    Deleted(Digest),
    Intent(Group),
}
#[derive(Default)]
pub(super) struct Rows {
    hashes: BTreeMap<Row, Digest>,
    root: Option<Digest>,
    #[cfg(test)]
    builds: usize,
    intents: BTreeSet<Group>,
}
fn row_hash(k: &[u8], v: &[u8]) -> Digest {
    digest(&[digest(k), digest(v)].concat())
}
pub(super) fn load_intent(db: &Connection, id: Group) -> Result<Intent> {
    let raw: Vec<u8> = db.prepare_cached("SELECT v FROM sync_rows WHERE k=?1")?
        .query_row([pack(&Row::Intent(id))?], |row| row.get(0))?;
    unpack(&raw)
}
pub(super) fn load_frontier(db: &Connection, state: &mut State, key: &Key) -> Result<()> {
    let raw: Option<Vec<u8>> = db.prepare_cached("SELECT v FROM sync_rows WHERE k=?1")?
        .query_row([pack(&Row::Frontier(key.clone()))?], |row| row.get(0)).optional()?;
    if let Some(raw) = raw { state.entries.insert(key.clone(), unpack(&raw)?); }
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(super) static FRONTIERS_COMPARED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static DECODED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Rows {
    fn root(&mut self) -> Digest {
        let root = *self.root.get_or_insert_with(|| {
            #[cfg(test)]
            { self.builds += 1; }
            digest(self.hashes.values().copied().collect::<Vec<_>>().as_flattened())
        });
        #[cfg(any(test, feature = "test-counts"))]
        assert_eq!(root, digest(&self.hashes.values().copied().collect::<Vec<_>>().concat()));
        root
    }
    fn scan(db: &Connection, expected: Digest, mut read: impl FnMut(&Row, &[u8]) -> Result<()>) -> Result<Self> {
        let mut rows = Self::default();
        let mut q = db.prepare("SELECT k,v FROM sync_rows")?;
        let mut cursor = q.query([])?;
        while let Some(row) = cursor.next()? {
            let k = row
                .get_ref(0)?
                .as_blob()
                .map_err(|_| invalid("Invalid journal key"))?;
            let v = row
                .get_ref(1)?
                .as_blob()
                .map_err(|_| invalid("Invalid journal row"))?;
            let key: Row = unpack(k)?;
            read(&key, v)?;
            if rows.hashes.insert(key, row_hash(k, v)).is_some() {
                return Err(invalid("Duplicate journal entry"));
            }
        }
        if rows.root() != expected {
            return Err(invalid("Damaged sync journal"));
        }
        Ok(rows)
    }

    pub(super) fn verify_root(db: &Connection, expected: Digest) -> Result<()> {
        Self::scan(db, expected, |_, _| Ok(())).map(|_| ())
    }

    pub(super) fn load(db: &Connection, raw: &[u8]) -> Result<(Image, Self, Refresh)> {
        let (mut image, ids, expires, expected, refresh): (
            Image,
            Vec<Group>,
            u64,
            Digest,
            Refresh,
        ) = unpack(raw)?;
        let mut intents = BTreeMap::new();
        let mut rows = Self::scan(db, expected, |key, v| {
            #[cfg(test)]
            DECODED.set(DECODED.get() + 1);
            match key {
                Row::Directory => image.directory.entries = unpack(v)?,
                Row::Frontier(key) => {
                    image.state.entries.insert(key.clone(), unpack(v)?);
                }
                Row::Item(id) => {
                    image.map.items.insert(*id, unpack(v)?);
                }
                Row::Mask(i) => {
                    let chunk: Vec<u8> = unpack(v)?;
                    if chunk.len() > 512 || *i >= 25 {
                        return Err(invalid("Invalid saved base bitmap"));
                    }
                    let start = i * 512;
                    image
                        .map
                        .bitmap
                        .resize(image.map.bitmap.len().max(start + chunk.len()), 0);
                    image.map.bitmap[start..start + chunk.len()].copy_from_slice(&chunk);
                }
                Row::Ancestor(n) => {
                    image.pin.ancestors.insert(*n, unpack(v)?);
                }
                Row::Own(inc, n) => {
                    image.pin.own.insert((*inc, *n), unpack(v)?);
                }
                Row::Deleted(id) => {
                    image.pin.deletions.insert(*id, unpack(v)?);
                }
                Row::Intent(id) => {
                    intents.insert(*id, unpack::<Intent>(v)?);
                }
            }
            Ok(())
        })?;
        for id in ids {
            let intent = intents
                .remove(&id)
                .ok_or_else(|| invalid("Missing saved intent"))?;
            rows.intents.insert(id);
            image.queue.push_back(intent);
        }
        if let Some(first) = image.queue.front_mut() {
            first.expires = expires;
        }
        Ok((image, rows, refresh))
    }
    fn put(&mut self, db: &Connection, row: Row, value: &impl Serialize) -> Result<()> {
        let key = pack(&row)?;
        let data = pack(value)?;
        let hash = row_hash(&key, &data);
        if self.hashes.get(&row) != Some(&hash) {
            db.prepare_cached(
                "INSERT INTO sync_rows VALUES(?1,?2) ON CONFLICT(k) DO UPDATE SET v=excluded.v",
            )?
            .execute(params![key, data])?;
            self.hashes.insert(row, hash);
            self.root = None;
        }
        Ok(())
    }
    fn remove(&mut self, db: &Connection, row: Row) -> Result<()> {
        db.prepare_cached("DELETE FROM sync_rows WHERE k=?1")?
            .execute([pack(&row)?])?;
        self.hashes.remove(&row);
        self.root = None;
        Ok(())
    }
    fn stage_map<'a, K: Ord + Clone + 'a, V: Serialize + PartialEq>(
        &mut self, db: &Connection, row: fn(K) -> Row, current: &BTreeMap<K, V>,
        old: Option<&BTreeMap<K, V>>, changed: Option<impl Iterator<Item = &'a K>>,
    ) -> Result<()> {
        if let Some(keys) = changed {
            for key in keys {
                let value = current.get(key);
                if old.and_then(|m| m.get(key)) != value {
                    match value {
                        Some(value) => self.put(db, row(key.clone()), value)?,
                        None => self.remove(db, row(key.clone()))?,
                    }
                }
            }
        } else {
            for (key, value) in current {
                if old.and_then(|m| m.get(key)) != Some(value) {
                    self.put(db, row(key.clone()), value)?;
                }
            }
        }
        Ok(())
    }
    pub(super) fn stage(
        &mut self,
        db: &Connection,
        image: &mut Image,
        change: Change,
        refresh: &Refresh,
        received: Option<&ReceivedRows>,
    ) -> Result<Vec<u8>> {
        if let Change::Receive { removed, .. } = change
            && removed > 0
        {
            db.execute("INSERT INTO sync_removals VALUES(1,?1) ON CONFLICT(slot) DO UPDATE SET count=count+excluded.count", [removed as i64])?;
        }
        if matches!(change, Change::Install | Change::Recover | Change::Reset | Change::Rotate | Change::Receive { rotated: true, .. }) {
            self.put(db, Row::Directory, &image.directory.entries)?;
        }
        if matches!(
            change,
            Change::Install | Change::Recover | Change::Reset | Change::Receive { .. }
        ) {
            let old = match change {
                Change::Receive { state, .. } => Some(&state.entries),
                _ => None,
            };
            let keys = received.map(|rows| rows.frontiers.iter());
            #[cfg(test)]
            FRONTIERS_COMPARED.set(keys.as_ref().map_or(image.state.entries.len(), |keys| keys.len()));
            self.stage_map(db, Row::Frontier, &image.state.entries, old, keys)?;
            if received.is_none() && let Some(old) = old {
                for key in old.keys().filter(|k| !image.state.entries.contains_key(k)) {
                    self.remove(db, Row::Frontier(key.clone()))?;
                }
            }
        }
        if !matches!(
            change,
            Change::Control | Change::Rebase(_) | Change::Evidence
        ) {
            let old = match change {
                Change::Receive { map, .. } => Some(&map.items),
                _ => None,
            };
            self.stage_map(db, Row::Item, &image.map.items, old, received.map(|rows| rows.items.iter()))?;
            for (index, chunk) in image.map.bitmap.chunks(512).enumerate() {
                self.put(db, Row::Mask(index), &chunk)?;
            }
            for (&id, value) in &image.pin.deletions {
                self.put(db, Row::Deleted(id), value)?;
            }
        }
        if !matches!(change, Change::Control | Change::Rebase(_)) {
            for (&n, value) in &image.pin.ancestors {
                if !self.hashes.contains_key(&Row::Ancestor(n)) {
                    self.put(db, Row::Ancestor(n), value)?;
                }
            }
            for (&(inc, n), value) in &image.pin.own {
                if !self.hashes.contains_key(&Row::Own(inc, n)) {
                    self.put(db, Row::Own(inc, n), value)?;
                }
            }
            let start = if received.is_some() { Row::Mask(0) } else { Row::Item([0; 32]) };
            let removed: Vec<_> = self
                .hashes
                .range(start..)
                .filter_map(|(k, _)| match k {
                    Row::Item(id) if !image.map.items.contains_key(id) => Some(Row::Item(*id)),
                    Row::Mask(i) if *i >= image.map.bitmap.len().div_ceil(512) => {
                        Some(Row::Mask(*i))
                    }
                    Row::Ancestor(n) if *n < image.pin.floor => Some(Row::Ancestor(*n)),
                    Row::Own(inc, n) if !image.pin.own.contains_key(&(*inc, *n)) => {
                        Some(Row::Own(*inc, *n))
                    }
                    Row::Deleted(id) if !image.pin.deletions.contains_key(id) => {
                        Some(Row::Deleted(*id))
                    }
                    _ => None,
                })
                .collect();
            for key in removed {
                self.remove(db, key)?;
            }
        }
        let ids = image.queue.iter().map(|i| i.id).collect::<Vec<_>>();
        let current = ids.iter().copied().collect::<BTreeSet<_>>();
        for intent in &image.queue {
            if !self.intents.contains(&intent.id) {
                self.put(db, Row::Intent(intent.id), intent)?;
            }
        }
        let prior = std::mem::replace(&mut self.intents, current);
        for id in prior.difference(&self.intents).copied().collect::<Vec<_>>() {
            self.remove(db, Row::Intent(id))?;
        }
        let expires = image.queue.front().map_or(0, |i| i.expires);
        let directory = std::mem::take(&mut image.directory.entries);
        let entries = std::mem::take(&mut image.state.entries);
        let ancestors = std::mem::take(&mut image.pin.ancestors);
        let own = std::mem::take(&mut image.pin.own);
        let deletions = std::mem::take(&mut image.pin.deletions);
        let raw = pack(&(&*image, ids, expires, self.root(), refresh));
        image.directory.entries = directory;
        image.state.entries = entries;
        image.pin.ancestors = ancestors;
        image.pin.own = own;
        image.pin.deletions = deletions;
        raw
    }
}

#[test]
fn saving_a_pending_edit_again_reuses_the_verified_journal_root() -> Result<()> {
    let db = Connection::open_in_memory()?;
    let pins = ack_test::Pins::default();
    ack_test::install(&db, &pins)?;
    let mut mac = Replica::open(&db, &pins)?;
    mac.queue(vec![ack_test::edit("pending")], vec![])?;
    let builds = mac.rows.builds;
    mac.save()?;
    assert_eq!(mac.rows.builds, builds);
    assert_eq!(Replica::open(&db, &pins)?.pending(), 1);
    Ok(())
}
