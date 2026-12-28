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

#[test]
fn continuous_relay_time_corrects_captured_millis_and_expires_on_reboot() {
    let reading = |boot, millis| Reading {
        boot: String::from(boot),
        monotonic_millis: millis,
    };
    let sample = Sample {
        reading: reading("new", 100_000),
        relay_millis: 660_000,
    };
    assert_eq!(sample.captured_millis(Some(&reading("new", 99_999))), 659_999);
    assert_eq!(sample.captured_millis(Some(&reading("old", 1_000_000))), 660_000);
    assert_eq!(sample.now(&reading("new", 160_000)), Some(720_000));
    assert_eq!(sample.now(&reading("new", 400_001)), None);
    assert_eq!(sample.now(&reading("old", 160_000)), None);
}
