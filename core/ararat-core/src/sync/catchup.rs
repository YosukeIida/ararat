use std::collections::BTreeMap;

use super::{
    merge::LogState,
    pins::Pins,
    wire::*,
};

mod resume;
pub use resume::CheckProgress;

pub struct Staged {
    pub(super) history: Option<Digest>,
    pub(super) retired: bool,
    pub notice: Option<String>,
    pub(super) pins: Pins,
    pub(super) state: LogState,
    pub(super) old_cutoff: Vec<Head>,
    pub(super) links: BTreeMap<Dot, Digest>,
    pub(super) raw: BTreeMap<Dot, Vec<u8>>,
    pub(super) roster: Digest,
    pub(super) advertised: Digest,
    pub(super) checkpoint: Digest,
    pub(super) checkpoint_cutoff: Vec<Head>,
    pub(super) checkpoint_frontier: Digest,
    pub(super) directories: BTreeMap<crate::model::ProfileId, String>,
    pub(super) confirmed_recovery: bool,
}

impl Staged {
    pub fn state(&self) -> &LogState {
        &self.state
    }

    pub fn checkpoint(&self) -> Digest {
        self.checkpoint
    }

    pub fn needs_active_author(&self) -> bool {
        self.retired
    }

    pub fn needs_checkpoint(&self) -> bool {
        self.needs_active_author() || tail_due(self.raw.values().map(Vec::len))
    }
}

fn tail_due(lengths: impl ExactSizeIterator<Item = usize>) -> bool {
    lengths.len() >= 512 || lengths.map(|length| length + 128).sum::<usize>() >= 4 * LOG_LIMIT
}

pub mod continuity;
