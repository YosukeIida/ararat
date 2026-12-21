use super::*;
use crate::sync::store::{coordinate, stored_dot};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

type Context = (u64, Value, Value, Value, Value, Value);

impl LogState {
    fn context(&self) -> Context {
        (
            self.epoch,
            self.high_water.value(),
            wire::array(self.heads.values().map(Head::value)),
            wire::optional(self.checkpoint),
            self.checkpoint_clock.value(),
            wire::array(self.checkpoint_heads.iter().map(Head::value)),
        )
    }

    fn open(
        (epoch, high_water, heads, checkpoint, clock, cut): Context,
        proofs: Vec<Proof>,
    ) -> Result<Self> {
        Ok(Self {
            state: State {
                epoch,
                high_water: Clock::parse(&high_water)?,
                ..State::default()
            },
            proofs: proofs.into_iter().map(|p| (p.head.dot, p)).collect(),
            heads: wire::heads(&heads)?
                .into_iter()
                .map(|h| (h.dot.device, h))
                .collect(),
            checkpoint: wire::maybe_fixed(&checkpoint)?,
            checkpoint_clock: Clock::parse(&clock)?,
            checkpoint_heads: wire::heads(&cut)?,
            validation_versions: Frontiers::new(),
        })
    }
}

impl Serialize for Proof {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        (
            self.head.value(),
            wire::bytes(self.base),
            self.clock.value(),
            wire::array(self.dependencies.iter().map(Head::value)),
            &self.order,
        )
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Proof {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let (head, base, clock, deps, order) =
            <(Value, Value, Value, Value, Vec<Key>)>::deserialize(deserializer)?;
        let restore = || -> Result<Self> {
            Ok(Self {
                head: Head::parse(&head)?,
                base: wire::fixed(&base)?,
                clock: Clock::parse(&clock)?,
                dependencies: wire::heads(&deps)?,
                order,
            })
        };
        restore().map_err(|e| serde::de::Error::custom(e.0))
    }
}

type Positions = Vec<(Value, Value, u64)>;
type StoredEntry = (u64, Value, Value, u64, Value, Value, Positions);

fn positions(deps: &Dependencies) -> Positions {
    deps.iter()
        .map(|((device, inc), seq)| (wire::bytes(device), wire::bytes(inc), *seq))
        .collect()
}

fn dependencies(positions: Positions) -> Result<Dependencies> {
    positions
        .into_iter()
        .map(|(device, inc, seq)| Ok(((wire::fixed(&device)?, wire::fixed(&inc)?), seq)))
        .collect()
}

impl Serialize for State {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let entries = self
            .entries
            .values()
            .flatten()
            .map(|e| {
                (
                    e.dot.epoch,
                    wire::bytes(e.dot.device),
                    wire::bytes(e.dot.incarnation),
                    e.dot.seq,
                    e.clock.value(),
                    e.operation.value(),
                    positions(&e.dependencies),
                )
            })
            .collect::<Vec<_>>();
        (
            self.epoch,
            self.high_water.value(),
            positions(&self.positions),
            entries,
        )
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for State {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let (epoch, clock, positions, entries) =
            <(u64, Value, Positions, Vec<StoredEntry>)>::deserialize(deserializer)?;
        let restore = || -> Result<Self> {
            let mut state = Self {
                epoch,
                high_water: Clock::parse(&clock)?,
                positions: dependencies(positions)?,
                ..Self::default()
            };
            for (epoch, device, incarnation, seq, clock, op, deps) in entries {
                let dot = Dot {
                    epoch,
                    device: wire::fixed(&device)?,
                    incarnation: wire::fixed(&incarnation)?,
                    seq,
                };
                let operation = Operation::parse(&op)?;
                state
                    .entries
                    .entry(operation.key.clone())
                    .or_default()
                    .push(Entry {
                        dot,
                        generation: None,
                        clock: Clock::parse(&clock)?,
                        operation,
                        dependencies: dependencies(deps)?,
                    });
            }
            Ok(state)
        };
        restore().map_err(|e| serde::de::Error::custom(e.0))
    }
}

type Row = Vec<(Value, Verb, Option<Value>)>;
type Rows = Vec<(String, u32, String, Row)>;

fn pack(values: &[Entry]) -> Row {
    values
        .iter()
        .map(|e| {
            (
                Value::Bytes(coordinate(e.dot.coordinate())),
                e.operation.verb,
                e.operation.body.as_ref().map(wire::bytes),
            )
        })
        .collect()
}

fn unpack(key: &Key, row: Row, proofs: &BTreeMap<wire::Dot, Proof>) -> Result<Vec<Entry>> {
    row.into_iter()
        .map(|(index, verb, body)| {
            let p = proofs
                .get(&stored_dot(wire::fixed(&index)?))
                .ok_or_else(|| invalid("Missing stored writer proof"))?;
            let body = body
                .map(|b| {
                    b.into_bytes()
                        .map_err(|_| invalid("Invalid stored operation"))
                })
                .transpose()?;
            Ok(Entry {
                dot: p.head.dot.into(),
                clock: p.clock,
                dependencies: p
                    .dependencies
                    .iter()
                    .map(|h| ((h.dot.device, [0; 16]), h.dot.seq))
                    .collect(),
                generation: None,
                operation: Operation {
                    key: key.clone(),
                    verb,
                    body,
                },
            })
        })
        .collect()
}

impl Serialize for LogState {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        let rows = |map: &Frontiers| {
            map.iter()
                .map(|(key, v)| (key.kind.clone(), key.schema, key.id.clone(), pack(v)))
                .collect::<Rows>()
        };
        (
            self.context(),
            self.proofs.values().collect::<Vec<_>>(),
            rows(&self.entries),
            rows(&self.validation_versions),
        )
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for LogState {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let (context, proofs, entries, versions) =
            <(Context, Vec<Proof>, Rows, Rows)>::deserialize(deserializer)?;
        let mut state =
            LogState::open(context, proofs).map_err(|e| serde::de::Error::custom(e.0))?;
        let rows = |rows: Rows| {
            rows.into_iter()
                .map(|(kind, schema, id, row)| {
                    let key = Key { kind, schema, id };
                    let values = unpack(&key, row, &state.proofs)
                        .map_err(|e| serde::de::Error::custom(e.0))?;
                    Ok((key, values))
                })
                .collect::<std::result::Result<Frontiers, D::Error>>()
        };
        let entries = rows(entries)?;
        let versions = rows(versions)?;
        state.state.entries = entries;
        state.validation_versions = versions;
        Ok(state)
    }
}

fn encode(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    ciborium::into_writer(value, &mut bytes).map_err(|_| invalid("Cannot encode sync frontier"))?;
    Ok(bytes)
}

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    ciborium::from_reader(bytes).map_err(|_| invalid("Invalid stored sync frontier"))
}

pub(in crate::sync) fn load_state(db: &Connection) -> Result<LogState> {
    let raw: Option<Vec<u8>> = db
        .query_row("SELECT state FROM sync_log_context", [], |r| r.get(0))
        .optional()?;
    let Some(raw) = raw else {
        return Ok(LogState::default());
    };
    let context: Context = decode(&raw)?;
    let mut scan = db.prepare_cached("SELECT proof FROM sync_log")?;
    let mut cursor = scan.query([])?;
    let mut proofs = Vec::new();
    while let Some(row) = cursor.next()? {
        proofs.push(decode(
            row.get_ref(0)?
                .as_blob()
                .map_err(|_| invalid("Invalid log proof"))?,
        )?);
    }
    let mut state = LogState::open(context, proofs)?;
    let rows = |table: &str| -> Result<Frontiers> {
        let mut scan = db.prepare_cached(&format!("SELECT kind,schema,id,state FROM {table}"))?;
        let mut cursor = scan.query([])?;
        let mut map = Frontiers::new();
        while let Some(row) = cursor.next()? {
            let key = Key {
                kind: row.get(0)?,
                schema: row.get(1)?,
                id: row.get(2)?,
            };
            let bytes = row
                .get_ref(3)?
                .as_blob()
                .map_err(|_| invalid("Invalid frontier row"))?;
            let values = unpack(&key, decode(bytes)?, &state.proofs)?;
            map.insert(key, values);
        }
        Ok(map)
    };
    let entries = rows("sync_frontier")?;
    let versions = rows("sync_log_validation")?;
    state.state.entries = entries;
    state.validation_versions = versions;
    Ok(state)
}

impl LogState {
    fn save_rows(&self, tx: &Transaction<'_>, changed: Option<&BTreeSet<Key>>) -> Result<()> {
        tx.execute(
            "INSERT OR REPLACE INTO sync_log_context VALUES (1,?1)",
            [encode(&self.context())?],
        )?;
        for (table, map) in [
            ("sync_frontier", &self.entries),
            ("sync_log_validation", &self.validation_versions),
        ] {
            let mut save = tx.prepare_cached(&format!(
                "INSERT INTO {table} VALUES (?1,?2,?3,?4) ON CONFLICT(kind,schema,id) DO UPDATE SET state=excluded.state WHERE state != excluded.state"
            ))?;
            let mut remove = tx.prepare_cached(&format!(
                "DELETE FROM {table} WHERE kind=?1 AND schema=?2 AND id=?3"
            ))?;
            let mut write = |key: &Key| -> Result<()> {
                if let Some(values) = map.get(key) {
                    save.execute(params![
                        key.kind,
                        key.schema,
                        key.id,
                        encode(&pack(values))?
                    ])?;
                } else {
                    remove.execute(params![key.kind, key.schema, key.id])?;
                }
                Ok(())
            };
            if let Some(keys) = changed {
                for key in keys {
                    write(key)?;
                }
            } else {
                let mut query =
                    tx.prepare_cached(&format!("SELECT kind,schema,id FROM {table}"))?;
                let stale = query
                    .query_map([], |r| {
                        Ok(Key {
                            kind: r.get(0)?,
                            schema: r.get(1)?,
                            id: r.get(2)?,
                        })
                    })?
                    .filter(|key| !key.as_ref().is_ok_and(|k| map.contains_key(k)))
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                for key in stale {
                    write(&key)?;
                }
                for key in map.keys() {
                    write(key)?;
                }
            }
        }
        Ok(())
    }

    pub(in crate::sync) fn save_receipt(
        &self,
        tx: &Transaction<'_>,
        dot: wire::Dot,
        changed: &BTreeSet<Key>,
        raw: &[u8],
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO sync_log VALUES (?1,?2,?3)",
            params![coordinate(dot), encode(&self.proofs[&dot])?, raw],
        )?;
        self.save_rows(tx, Some(changed))
    }

    pub(in crate::sync) fn save_cut(
        &self,
        tx: &Transaction<'_>,
        raw: &BTreeMap<wire::Dot, Vec<u8>>,
    ) -> Result<()> {
        tx.execute_batch("DELETE FROM sync_log;")?;
        let mut insert = tx.prepare_cached("INSERT INTO sync_log VALUES (?1,?2,?3)")?;
        for (dot, proof) in &self.proofs {
            insert.execute(params![
                coordinate(*dot),
                encode(proof)?,
                raw.get(dot).map_or(&[][..], Vec::as_slice)
            ])?;
        }
        self.save_rows(tx, None)
    }
}
