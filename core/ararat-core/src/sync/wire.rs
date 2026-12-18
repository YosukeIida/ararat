use std::collections::BTreeSet;

pub use ciborium::value::Value;
use serde::{Deserialize, Serialize};

use super::{Result, invalid};

pub type Group = [u8; 16];
pub type Device = [u8; 32];
pub type Digest = [u8; 32];
pub const LOG_LIMIT: usize = 1024 * 1024;
pub const CHUNK_LIMIT: usize = 256 * 1024;
pub const MAX_MEMBERS: usize = 8;

pub fn array(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(items.into_iter().collect())
}

pub fn text(s: &str) -> Value {
    Value::Text(s.into())
}
pub fn uint(n: u64) -> Value {
    Value::Integer(n.into())
}
pub fn bytes(b: impl AsRef<[u8]>) -> Value {
    Value::Bytes(b.as_ref().into())
}
pub fn optional(b: Option<impl AsRef<[u8]>>) -> Value {
    b.map_or(Value::Null, bytes)
}

pub fn encode(value: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    ciborium::into_writer(value, &mut out).expect("CBOR value encodes to Vec");
    out
}

pub fn decode(input: &[u8], limit: usize) -> Result<Value> {
    if input.len() > limit {
        return Err(invalid("CBOR size limit"));
    }
    fn scan(input: &mut &[u8], depth: usize, budget: &mut usize) -> Result<()> {
        if depth > 16 {
            return Err(invalid("CBOR nesting limit"));
        }
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| invalid("CBOR value count limit"))?;
        let first = *input
            .split_off_first()
            .ok_or_else(|| invalid("Truncated CBOR"))?;
        if matches!(first, 0xf4..=0xf6) {
            return Ok(());
        }
        let n = match first & 31 {
            n @ 0..=23 => u64::from(n),
            width @ 24..=27 => {
                let count = 1 << (width - 24);
                let mut number = [0; 8];
                let part = input
                    .split_off(..count)
                    .ok_or_else(|| invalid("Truncated CBOR length"))?;
                number[8 - count..].copy_from_slice(part);
                let n = u64::from_be_bytes(number);
                if n < [24, 256, 65536, 1 << 32][usize::from(width - 24)] {
                    return Err(invalid("Noncanonical CBOR integer or length"));
                }
                n
            }
            _ => return Err(invalid("Indefinite or unsupported CBOR encoding")),
        };
        match first >> 5 {
            0 => Ok(()),
            2 | 3 => {
                let n = usize::try_from(n).map_err(|_| invalid("CBOR length overflow"))?;
                input
                    .split_off(..n)
                    .ok_or_else(|| invalid("Truncated CBOR string"))?;
                Ok(())
            }
            4 if n <= input.len() as u64 && n <= 100_000 => {
                for _ in 0..n {
                    scan(input, depth + 1, budget)?;
                }
                Ok(())
            }
            _ => Err(invalid("Unsupported or truncated CBOR value")),
        }
    }
    let mut rest = input;
    let mut budget = 1 << 20;
    scan(&mut rest, 0, &mut budget)?;
    if !rest.is_empty() {
        return Err(invalid("Trailing CBOR bytes"));
    }
    ciborium::from_reader(input).map_err(|_| invalid("Malformed CBOR"))
}

pub(super) fn tuple<const N: usize>(value: &Value) -> Result<&[Value; N]> {
    list(value)?
        .try_into()
        .map_err(|_| invalid("Unexpected CBOR tuple length"))
}
pub(super) fn list(value: &Value) -> Result<&[Value]> {
    value
        .as_array()
        .map(Vec::as_slice)
        .ok_or_else(|| invalid("Expected CBOR array"))
}
pub(super) fn string(value: &Value) -> Result<&str> {
    value.as_text().ok_or_else(|| invalid("Expected CBOR text"))
}
pub(super) fn number(value: &Value) -> Result<u64> {
    value
        .as_integer()
        .and_then(|n| u64::try_from(n).ok())
        .ok_or_else(|| invalid("Expected u64"))
}
pub(super) fn natural(value: &Value) -> Result<u64> {
    let n = number(value)?;
    if n == 0 {
        return Err(invalid("Expected positive integer"));
    }
    Ok(n)
}
pub(super) fn binary(value: &Value) -> Result<&[u8]> {
    value
        .as_bytes()
        .map(Vec::as_slice)
        .ok_or_else(|| invalid("Expected CBOR bytes"))
}
pub(super) fn fixed<const N: usize>(value: &Value) -> Result<[u8; N]> {
    binary(value)?
        .try_into()
        .map_err(|_| invalid("Unexpected CBOR byte string length"))
}
pub(super) fn maybe_fixed<const N: usize>(value: &Value) -> Result<Option<[u8; N]>> {
    if value.is_null() {
        Ok(None)
    } else {
        fixed(value).map(Some)
    }
}
pub(super) fn version(value: &Value) -> Result<()> {
    if number(value)? == 1 {
        Ok(())
    } else {
        Err(invalid("Unsupported sync envelope version"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Dot {
    pub epoch: u64,
    pub device: Device,
    pub seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub dot: Dot,
    pub digest: Digest,
}

impl Head {
    pub fn value(&self) -> Value {
        array([
            uint(self.dot.epoch),
            bytes(self.dot.device),
            uint(self.dot.seq),
            bytes(self.digest),
        ])
    }

    pub(super) fn parse(value: &Value) -> Result<Self> {
        let [epoch, device, seq, digest] = tuple(value)?;
        Ok(Self {
            dot: Dot {
                epoch: natural(epoch)?,
                device: fixed(device)?,
                seq: natural(seq)?,
            },
            digest: fixed(digest)?,
        })
    }
}

pub(super) fn heads(value: &Value) -> Result<Vec<Head>> {
    let heads: Vec<_> = list(value)?
        .iter()
        .map(Head::parse)
        .collect::<Result<_>>()?;
    if heads.len() > MAX_MEMBERS
        || !heads.windows(2).all(|pair| {
            (pair[0].dot.epoch, pair[0].dot.device) < (pair[1].dot.epoch, pair[1].dot.device)
        })
    {
        return Err(invalid("Unsorted, duplicate or oversized head vector"));
    }
    Ok(heads)
}

pub fn decode_heads(raw: &[u8]) -> Result<Vec<Head>> {
    heads(&decode(raw, 2048)?)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Clock {
    pub millis: u64,
    pub counter: u32,
    pub device: Device,
}

impl Clock {
    pub fn advance(self, observed: Option<Self>, now: u64, device: Device) -> Result<Self> {
        let observed = observed.unwrap_or_default();
        let millis = now.max(self.millis).max(observed.millis);
        let counter = match (millis == self.millis, millis == observed.millis) {
            (true, true) => self.counter.max(observed.counter).checked_add(1),
            (true, false) => self.counter.checked_add(1),
            (false, true) => observed.counter.checked_add(1),
            (false, false) => Some(0),
        }
        .ok_or_else(|| invalid("HLC counter overflow"))?;
        Ok(Self {
            millis,
            counter,
            device,
        })
    }

    pub fn value(&self) -> Value {
        array([
            uint(self.millis),
            uint(self.counter.into()),
            bytes(self.device),
        ])
    }
    pub(super) fn parse(value: &Value) -> Result<Self> {
        let [millis, counter, device] = tuple(value)?;
        Ok(Self {
            millis: number(millis)?,
            counter: number(counter)?
                .try_into()
                .map_err(|_| invalid("HLC counter overflow"))?,
            device: fixed(device)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Key {
    pub kind: String,
    pub schema: u32,
    pub id: String,
}

impl Key {
    pub fn v1(kind: &str, id: &str) -> Self {
        Self {
            kind: kind.into(),
            schema: 1,
            id: id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verb {
    Create,
    Put,
    Delete,
    Restore,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Operation {
    pub key: Key,
    pub verb: Verb,
    pub body: Option<Vec<u8>>,
}

impl Operation {
    pub fn value(&self) -> Value {
        let verb = match self.verb {
            Verb::Create => "create",
            Verb::Put => "put",
            Verb::Delete => "delete",
            Verb::Restore => "restore",
        };
        array([
            text(&self.key.kind),
            uint(self.key.schema.into()),
            text(&self.key.id),
            text(verb),
            optional(self.body.as_deref()),
        ])
    }

    pub(super) fn parse(value: &Value) -> Result<Self> {
        let [kind, schema, id, verb, body] = tuple(value)?;
        let verb = match string(verb)? {
            "create" => Verb::Create,
            "put" => Verb::Put,
            "delete" => Verb::Delete,
            "restore" => Verb::Restore,
            _ => return Err(invalid("Unknown sync verb")),
        };
        let body = if body.is_null() {
            None
        } else {
            Some(binary(body)?.into())
        };
        if (verb == Verb::Delete) != body.is_none() {
            return Err(invalid("Wrong body for sync verb"));
        }
        let schema = natural(schema)?
            .try_into()
            .map_err(|_| invalid("Schema integer overflow"))?;
        let key = Key {
            kind: string(kind)?.into(),
            schema,
            id: string(id)?.into(),
        };
        if key.kind.is_empty() || key.id.is_empty() {
            return Err(invalid("Empty record kind or ID"));
        }
        Ok(Self { key, verb, body })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Log {
    pub base: Digest,
    pub dependencies: Vec<Head>,
    pub clock: Clock,
    pub operations: Vec<Operation>,
}

impl Log {
    pub fn value(&self) -> Value {
        array([
            bytes(self.base),
            array(self.dependencies.iter().map(Head::value)),
            self.clock.value(),
            array(self.operations.iter().map(Operation::value)),
        ])
    }

    pub fn parse(value: &Value) -> Result<Self> {
        let [base, dependencies, clock, records] = tuple(value)?;
        let operations: Vec<_> = list(records)?
            .iter()
            .map(Operation::parse)
            .collect::<Result<_>>()?;
        if operations
            .iter()
            .map(|op| &op.key)
            .collect::<BTreeSet<_>>()
            .len()
            != operations.len()
        {
            return Err(invalid("Duplicate key in sync batch"));
        }
        Ok(Self {
            base: fixed(base)?,
            dependencies: heads(dependencies)?,
            clock: Clock::parse(clock)?,
            operations,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coordinate {
    Log(u64),
    Chunk { snapshot: Group, index: u64 },
}

impl Coordinate {
    fn class(self) -> &'static str {
        match self {
            Self::Log(_) => "log",
            Self::Chunk { .. } => "snapshot-chunk",
        }
    }
    pub(super) fn limit(self) -> usize {
        match self {
            Self::Log(_) => LOG_LIMIT,
            Self::Chunk { .. } => CHUNK_LIMIT,
        }
    }
    fn value(self) -> Value {
        match self {
            Self::Log(seq) => uint(seq),
            Self::Chunk { snapshot, index } => array([bytes(snapshot), uint(index)]),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub group: Group,
    pub epoch: u64,
    pub device: Device,
    pub coordinate: Coordinate,
    pub previous: Option<Digest>,
    pub revision: u64,
    pub name: Digest,
    pub checkpoint: Option<Digest>,
    pub guard: Option<Group>,
}

impl Header {
    pub fn name_input(&self) -> Value {
        array([
            text(self.coordinate.class()),
            bytes(self.group),
            uint(self.epoch),
            bytes(self.device),
            self.coordinate.value(),
            optional(self.checkpoint),
            optional(self.guard),
        ])
    }

    pub fn value(&self) -> Value {
        array([
            uint(1),
            text(self.coordinate.class()),
            bytes(self.group),
            uint(self.epoch),
            bytes(self.device),
            self.coordinate.value(),
            optional(self.previous),
            uint(self.revision),
            bytes(self.name),
            optional(self.checkpoint),
            optional(self.guard),
        ])
    }

    pub fn parse(value: &Value) -> Result<Self> {
        let [
            v,
            class,
            group,
            epoch,
            device,
            coordinate,
            previous,
            revision,
            name,
            checkpoint,
            guard,
        ] = tuple(value)?;
        version(v)?;
        let coordinate = match string(class)? {
            "log" => Coordinate::Log(natural(coordinate)?),
            "snapshot-chunk" => {
                let [snapshot, index] = tuple(coordinate)?;
                Coordinate::Chunk {
                    snapshot: fixed(snapshot)?,
                    index: number(index)?,
                }
            }
            _ => return Err(invalid("Unknown sync blob class")),
        };
        let header = Self {
            group: fixed(group)?,
            epoch: natural(epoch)?,
            device: fixed(device)?,
            coordinate,
            previous: maybe_fixed(previous)?,
            revision: natural(revision)?,
            name: fixed(name)?,
            checkpoint: maybe_fixed(checkpoint)?,
            guard: maybe_fixed(guard)?,
        };
        match coordinate {
            Coordinate::Log(seq)
                if header.checkpoint.is_some() && (seq == 1) == header.previous.is_none() =>
            {
                Ok(header)
            }
            Coordinate::Chunk { .. }
                if header.checkpoint.is_none()
                    && header.previous.is_none()
                    && header.guard.is_none() =>
            {
                Ok(header)
            }
            _ => Err(invalid("Invalid blob header scope")),
        }
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex<const N: usize>(value: &str) -> Result<[u8; N]> {
    if value.len() != N * 2
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(invalid("Expected fixed-width lowercase hex"));
    }
    let mut result = [0; N];
    for (i, byte) in result.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&value[i * 2..i * 2 + 2], 16).expect("validated hex");
    }
    Ok(result)
}
