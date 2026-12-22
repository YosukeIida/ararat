use serde::{Deserialize, Serialize};

const SAMPLE_LIFETIME_MS: u64 = 5 * 60_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub boot: String,
    pub monotonic_millis: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub reading: Reading,
    pub relay_millis: u64,
}

impl Sample {
    pub fn now(&self, reading: &Reading) -> Option<u64> {
        self.corrected_time(reading)
            .filter(|time| time - self.relay_millis <= SAMPLE_LIFETIME_MS)
    }

    pub(super) fn corrected_time(&self, reading: &Reading) -> Option<u64> {
        let age = reading
            .monotonic_millis
            .checked_sub(self.reading.monotonic_millis)?;
        if reading.boot != self.reading.boot {
            return None;
        }
        self.relay_millis.checked_add(age)
    }

    pub fn captured_minute(&self, reading: Option<&Reading>) -> u64 {
        self.captured_millis(reading) / 60_000
    }

    pub(super) fn captured_millis(&self, reading: Option<&Reading>) -> u64 {
        let Some(reading) = reading.filter(|r| r.boot == self.reading.boot) else {
            return self.relay_millis;
        };
        if reading.monotonic_millis < self.reading.monotonic_millis {
            self.relay_millis
                .saturating_sub(self.reading.monotonic_millis - reading.monotonic_millis)
        } else {
            self.relay_millis
                .saturating_add(reading.monotonic_millis - self.reading.monotonic_millis)
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub(super) enum Stamp {
    Captured(Reading),
    Recovered(u64),
}

impl Stamp {
    pub(super) fn capture(reading: Option<Reading>, raw: &[u8]) -> serde_json::Result<Self> {
        Ok(match reading {
            Some(reading) => Self::Captured(reading),
            None => Self::Recovered(serde_json::from_slice(raw)?),
        })
    }
}
