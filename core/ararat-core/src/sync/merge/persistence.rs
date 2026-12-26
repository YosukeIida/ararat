use super::*;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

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
