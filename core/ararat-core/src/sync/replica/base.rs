use super::*;
use crate::sync::snapshot::CHUNK_PAYLOAD;

#[derive(Default)]
pub(super) struct Download {
    index: Option<Value>,
    next: usize,
    body: Vec<u8>,
    previous: Vec<u8>,
    directory: Vec<u8>,
}

impl Download {
    pub(super) fn fetch(
        &mut self,
        base: Digest,
        bitmap: &[u8],
        mut fetch: impl FnMut(Value) -> Result<Value>,
    ) -> Result<()> {
        let mut initial = None;
        if self.index.is_none() {
            let first = fetch(array([Value::Null, uint(0)]))?;
            let [index, part] = tuple(&first)?;
            if hash_value("index", index) != base {
                return Err(crate::sync::Error::http(409));
            }
            self.index = Some(index.clone());
            initial = Some(part.clone());
        }
        let count = number(&tuple::<7>(self.index.as_ref().unwrap())?[1])? as usize;
        if bitmap.len() != count.div_ceil(8)
            || count % 8 != 0 && bitmap[count / 8] << (count % 8) != 0
        {
            return Err(invalid("Invalid base bitmap"));
        }
        self.parts(initial, true, None, fetch)
    }

    pub(super) fn prior_directory(
        &mut self,
        base: Digest,
        index: &Value,
        fetch: impl FnMut(Value) -> Result<Value>,
    ) -> Result<Directory> {
        if hash_value("index", index) != base {
            return Err(invalid("Invalid pairing base"));
        }
        self.index = Some(index.clone());
        self.parts(None, false, None, fetch)?;
        self.directory(base)
    }

    pub(super) fn rotation(
        &mut self,
        index: &Value,
        current: bool,
        fetch: impl FnMut(Value) -> Result<Value>,
    ) -> Result<Map> {
        if self.index.as_ref() != Some(index) {
            *self = Self {
                index: Some(index.clone()),
                ..Self::default()
            };
        }
        let mut previous = std::mem::take(&mut self.previous);
        let result = self.parts(None, current, Some(&mut previous), fetch);
        self.previous = previous;
        result?;
        let value = decode(&self.previous, self.previous.len())?;
        let [entries, bitmap] = tuple(&value)?;
        let mut items = BTreeMap::new();
        for entry in list(entries)? {
            let [id, desc] = tuple(entry)?;
            let id = fixed(id)?;
            if items.len() >= 100000
                || items.last_key_value().is_some_and(|(last, _)| *last >= id)
                || fields(desc)?.3
            {
                return Err(invalid("Invalid previous directory"));
            }
            items.insert(id, desc.clone());
        }
        Ok(Map {
            items,
            bitmap: binary(bitmap)?.to_vec(),
        })
    }

    fn parts(
        &mut self,
        initial: Option<Value>,
        body: bool,
        mut previous: Option<&mut Vec<u8>>,
        mut fetch: impl FnMut(Value) -> Result<Value>,
    ) -> Result<()> {
        let index = self.index.as_ref().unwrap();
        let [id, count, _, data, old, deps, entries] = tuple(index)?;
        let stage = fixed::<16>(id)?;
        let count = number(count)? as usize;
        let data = natural(data)? as usize;
        let old = natural(old)? as usize;
        let entries = list(entries)?;
        let directory_at = data
            .checked_add(old)
            .ok_or_else(|| invalid("Invalid base offsets"))?;
        rotation::bounded(count, data, old, entries.len().saturating_sub(directory_at))?;
        positions(deps)?;
        for (i, entry) in entries.iter().enumerate().skip(self.next) {
            let [n, length, digest] = tuple(entry)?;
            let length = natural(length)? as usize;
            fixed::<32>(digest)?;
            if number(n)? != i as u64
                || length > CHUNK_PAYLOAD
                || length != CHUNK_PAYLOAD
                    && ![data, directory_at, entries.len()].contains(&(i + 1))
            {
                return Err(invalid("Invalid base chunk bounds"));
            }
            if i < data && !body || (data..directory_at).contains(&i) && previous.is_none() {
                continue;
            }
            let reply;
            let raw = if i == 0
                && let Some(part) = &initial
            {
                binary(part)?
            } else {
                reply = fetch(array([bytes(stage), uint(i as u64)]))?;
                let [current, part] = tuple(&reply)?;
                if current != index {
                    if previous.is_some() {
                        return Err(invalid("Rotation index mismatch"));
                    }
                    return Err(crate::sync::Error::http(409));
                }
                binary(part)?
            };
            if rotation::entry(i, raw) != *entry {
                return Err(invalid("Invalid base chunk"));
            }
            if i < data {
                self.body.extend_from_slice(raw);
            } else if i < directory_at {
                previous.as_deref_mut().unwrap().extend_from_slice(raw);
            } else {
                self.directory.extend_from_slice(raw);
            }
            self.next = i + 1;
        }
        Ok(())
    }

    pub(super) fn directory(&self, base: Digest) -> Result<Directory> {
        let [_, count, hash, ..] = tuple::<7>(
            self.index
                .as_ref()
                .ok_or_else(|| invalid("Missing index"))?,
        )?;
        let count = number(count)? as usize;
        let values = decode(&self.directory, self.directory.len())?;
        if hash_value("directory", &values) != fixed::<32>(hash)? {
            return Err(invalid("Invalid base directory"));
        }
        let mut directory = Directory {
            base,
            entries: Vec::with_capacity(count),
        };
        if list(&values)?.len() != count {
            return Err(invalid("Incomplete base directory"));
        }
        for entry in list(&values)? {
            let [id, desc, rev] = tuple(entry)?;
            let id = fixed(id)?;
            let deleted = fields(desc)?.3;
            if directory.entries.last().is_some_and(|e| e.0 >= id) || deleted == rev.is_null() {
                return Err(invalid("Invalid base descriptor"));
            }
            directory.entries.push((
                id,
                desc.clone(),
                if deleted { Some(natural(rev)?) } else { None },
            ));
        }
        Ok(directory)
    }

    pub(super) fn open(
        &self,
        base: Digest,
        group: Group,
        epoch: u64,
        secret: &Digest,
    ) -> Result<(Directory, State)> {
        let directory = self.directory(base)?;
        let key = crypto::derive(
            secret,
            b"ararat-sync/v2/epoch",
            array([text("base"), bytes(group), uint(epoch)]),
        );
        let names = ItemKeys::new(secret, group, epoch);
        let open = |row: &Value, aad: Value| -> Result<Value> {
            let [nonce, encrypted] = tuple(row)?;
            let plain = crypto::decrypt(&key, &fixed(nonce)?, binary(encrypted)?, &encode(&aad))?;
            decode(crypto::unpad(&plain)?, plain.len())
        };
        let Value::Array(mut sealed) = decode(&self.body, self.body.len())? else {
            return Err(invalid("Invalid sealed base"));
        };
        let Some(Value::Array(rows)) = sealed.pop() else {
            return Err(invalid("Invalid base rows"));
        };
        let [clock] = sealed.as_slice() else {
            return Err(invalid("Invalid base clock"));
        };
        let mut state = State::from_base(epoch, Clock::parse(&open(clock, Value::Null)?)?);
        if rows.len() != directory.entries.len() {
            return Err(invalid("Incomplete base"));
        }
        for (row, &(id, ref desc, rev)) in rows.into_iter().zip(&directory.entries) {
            let (g, v, h, deleted) = fields(desc)?;
            if h != hash_value("row", &row) {
                return Err(invalid("Invalid base descriptor"));
            }
            let value = open(
                &row,
                array([bytes(id), bytes(g), bytes(v), rev.map_or(Value::Null, uint)]),
            )?;
            let entries = list(&value)?
                .iter()
                .map(receive::parse_entry)
                .collect::<Result<Vec<_>>>()?;
            let first = &entries
                .first()
                .ok_or_else(|| invalid("Empty base row"))?
                .operation
                .key;
            let kind = family(first).to_owned();
            let name = first.id.clone();
            if names.name(&kind, &name) != id
                || entries.iter().any(|e| e.dot.epoch >= epoch)
                || entries
                    .windows(2)
                    .any(|w| w[0].operation.key > w[1].operation.key)
                || entries
                    .iter()
                    .any(|e| e.operation.key.kind == kind && e.operation.verb == Verb::Delete)
                    != deleted
            {
                return Err(invalid("Invalid base frontier"));
            }
            state.insert_verified(entries, &kind, &name)?;
        }
        Ok((directory, state))
    }
}
