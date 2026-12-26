use crate::storage::{Store, StoreError, StoreFailure};
use std::collections::{BTreeMap, VecDeque};

use super::{
    Result,
    crypto::{Epoch, Opened, digest},
    invalid,
    merge::LogState,
    pins::Pins,
    snapshot::{self, Snapshot},
    transport::Client,
    wire::*,
};

mod resume;
pub use resume::CheckProgress;
use resume::Journal;

pub const RECHECK_BEFORE_LEASE: &str = "Review the updated history before acquiring another lease.";

pub struct CatchUp<'a> {
    pub epoch: &'a Epoch,
    pub previous: Option<&'a Epoch>,
    pub read_seed: &'a [u8; 32],
    pub relay_millis: u64,
    pub recovery_approval: Option<Digest>,
}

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

#[derive(serde::Serialize, serde::Deserialize)]
struct Budget {
    entries: usize,
    bytes: usize,
}

impl Budget {
    const HISTORY: Self = Self {
        entries: 100_000,
        bytes: 224 * LOG_LIMIT,
    };
    const TAIL: Self = Self {
        entries: 1024,
        bytes: 8 * LOG_LIMIT,
    };

    fn charge(&mut self, size: usize) -> Result<()> {
        if size > LOG_LIMIT + 512 {
            return Err(invalid("Log exceeds its byte limit"));
        }
        if self.entries == 0 || self.bytes < size + 128 {
            return Err(invalid("Frozen target exceeds the checkpoint tail budget"));
        }
        self.entries -= 1;
        self.bytes -= size + 128;
        Ok(())
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Downloaded {
    target: Vec<Head>,
    budget: Budget,
    proofs: BTreeMap<Device, Head>,
    checked: usize,
    cutoff: Vec<Head>,
    frontier: Digest,
    state: LogState,
    links: BTreeMap<Dot, Digest>,
    raw: BTreeMap<Dot, Vec<u8>>,
}

struct Fetched {
    opened: Opened,
    advertised: Head,
    raw: Vec<u8>,
    log: Log,
}

struct Stream {
    ranged: bool,
    terminal: Head,
    index: VecDeque<(Head, Digest)>,
    ready: VecDeque<Fetched>,
}

enum Replay<'a> {
    Tail,
    Retired(&'a Pins),
}

impl CatchUp<'_> {
    fn download(
        &self,
        client: &Client<'_>,
        checkpoint: Digest,
        heads: &[Head],
        replay: Replay<'_>,
        lift_clock: bool,
        saved: Option<(LogState, BTreeMap<Dot, Vec<u8>>)>,
        journal: Option<&Journal<'_>>,
        rejected: &mut Option<Head>,
    ) -> Result<Downloaded> {
        let scope = self.epoch;
        let seconds = self.relay_millis / 1000;
        let recovery = !matches!(replay, Replay::Tail);
        let resumed = journal
            .map(|j| {
                j.load(
                    if lift_clock {
                        u64::MAX
                    } else {
                        self.relay_millis
                    },
                    heads,
                )
            })
            .transpose()?
            .flatten();
        if client.leased && recovery && resumed.is_none() {
            return Err(invalid(RECHECK_BEFORE_LEASE));
        }
        let mut data = if let Some(data) = resumed {
            data
        } else {
            let (state, raw, cutoff, frontier) = if let Some((state, raw)) = saved {
                if state.high_water().millis > self.relay_millis.saturating_add(300_000) {
                    return Err(invalid("Verified state exceeds the current clock bound"));
                }
                let cutoff = state.heads();
                let frontier = state.frontier_digest();
                (state, raw, cutoff, frontier)
            } else {
                let manifest =
                    client.manifest(scope.epoch(), checkpoint, seconds, self.read_seed)?;
                if digest(&manifest) != checkpoint {
                    return Err(invalid("Relay returned a different checkpoint"));
                }
                let mut chunks = Vec::new();
                for names in snapshot::chunk_names(&manifest)?.chunks(7) {
                    let batch = client.bodies(scope.epoch(), names, seconds, self.read_seed)?;
                    if batch.iter().any(|bytes| bytes.len() > CHUNK_LIMIT + 512) {
                        return Err(invalid("Snapshot chunk exceeds its byte limit"));
                    }
                    chunks.extend(batch);
                }
                let clock_bound = if lift_clock {
                    u64::MAX
                } else {
                    self.relay_millis
                };
                let verified =
                    snapshot::verify(scope, &Snapshot { manifest, chunks }, clock_bound)?;
                let state = verified.state();
                (
                    state.clone(),
                    BTreeMap::new(),
                    state.heads(),
                    state.frontier_digest(),
                )
            };
            let mut budget = if recovery {
                Budget::HISTORY
            } else {
                Budget::TAIL
            };
            for body in raw.values() {
                budget.charge(body.len())?;
            }
            Downloaded {
                target: heads.to_vec(),
                checked: 0,
                budget,
                cutoff,
                frontier,
                state,
                raw,
                links: BTreeMap::new(),
                proofs: BTreeMap::new(),
            }
        };
        data.target = heads.to_vec();
        let mut streams: Vec<_> = heads
            .iter()
            .map(|&terminal| Stream {
                ranged: terminal.dot.seq.saturating_sub(
                    data.state
                        .head(&terminal.dot.device)
                        .map_or(0, |h| h.dot.seq),
                ) > 32
                    || data.checked >= 256 && !client.leased,
                terminal,
                index: VecDeque::new(),
                ready: VecDeque::new(),
            })
            .collect();
        if client.leased && streams.iter().any(|stream| stream.ranged) {
            return Err(invalid(RECHECK_BEFORE_LEASE));
        }
        let mut checked = data
            .state
            .heads()
            .iter()
            .fold(0u64, |n, h| n.saturating_add(h.dot.seq));
        let mut since_save = 0;
        let step = if streams.iter().any(|stream| stream.ranged) { "logs" } else { "short" };
        if let Some(j) = journal {
            j.progress(step, checked, None);
        }
        let mut cuts = BTreeMap::new();
        loop {
            let mut progress = false;
            let mut blocked = false;
            for stream in &mut streams {
                let device = stream.terminal.dot.device;
                loop {
                    let after = data.state.head(&device).map_or(0, |h| h.dot.seq);
                    if after >= stream.terminal.dot.seq {
                        break;
                    }
                    if stream.ready.is_empty() {
                        let ranged = stream.ranged;
                        let mut read = || self.fetch_batch(client, stream, after, lift_clock);
                        let batch = match journal {
                            Some(j) if ranged => j.range(self, client, &data, read),
                            _ => read(),
                        };
                        if let Err(error) = batch {
                            *rejected = Some(stream.terminal);
                            return Err(error);
                        }
                    }
                    let item = stream.ready.front().unwrap();
                    let hash = item.log.base;
                    if hash != data.state.basis(scope) {
                        if recovery && hash != checkpoint && !cuts.contains_key(&hash) {
                            let manifest =
                                client.manifest(scope.epoch(), hash, seconds, self.read_seed)?;
                            cuts.insert(
                                hash,
                                Some(snapshot::historical_cut(scope, &manifest, hash)?),
                            );
                        }
                        blocked = true;
                        break;
                    }
                    if item.log.dependencies.iter().any(|dep| {
                        data.state
                            .head(&dep.dot.device)
                            .is_none_or(|p| p.dot.seq < dep.dot.seq)
                    }) {
                        blocked = true;
                        break;
                    }
                    let item = stream.ready.pop_front().unwrap();
                    data.budget.charge(item.raw.len())?;
                    if let Err(error) = data.state.admit_with_bound(
                        scope,
                        item.opened,
                        (!lift_clock).then_some(self.relay_millis),
                    ) {
                        if error.0 == "Log predecessor or sequence mismatch"
                            && let Some(j) = journal
                        {
                            j.discard()?;
                        }
                        return Err(error);
                    }
                    if item.advertised.dot == stream.terminal.dot
                        && item.advertised != stream.terminal
                    {
                        return Err(invalid(
                            "Relay head is behind or contradicts the verified checkpoint",
                        ));
                    }
                    let dot = item.advertised.dot;
                    let keep = match replay {
                        Replay::Tail => true,
                        Replay::Retired(pins) => {
                            let pin = pins.heads.iter().find(|p| p.dot.device == device);
                            pin.is_some_and(|p| p.dot == dot)
                                || (device == pins.device
                                    && pin.map_or(0, |p| p.dot.seq).checked_add(1) == Some(dot.seq))
                        }
                    };
                    if keep {
                        data.links.insert(dot, item.advertised.digest);
                    }
                    data.raw.insert(dot, item.raw);
                    data.checked += 1;
                    checked = checked.saturating_add(1);
                    since_save += 1;
                    if let Some(j) = journal
                        && since_save % 256 == 0
                    {
                        j.progress(step, checked, None);
                        if since_save == 1024 {
                            j.save(&data)?;
                            since_save = 0;
                        }
                    }
                    progress = true;
                }
            }
            if !blocked {
                break;
            }
            if progress {
                cuts.retain(|_, cut| cut.is_some());
            } else {
                let current = data.state.heads();
                let next = cuts
                    .iter()
                    .find(|(_, cut)| cut.as_ref() == Some(&current))
                    .map(|(hash, _)| *hash)
                    .ok_or_else(|| invalid("Frozen target has missing causal dependencies"))?;
                cuts.insert(next, None);
                data.state.advance_checkpoint(next);
                data.raw.clear();
            }
        }
        if heads != data.state.heads() {
            return Err(invalid(
                "Relay head is behind or contradicts the verified checkpoint",
            ));
        }
        if let Some(j) = journal {
            j.progress(step, checked, None);
        }
        Ok(data)
    }

    fn fetch_batch(
        &self,
        client: &Client<'_>,
        stream: &mut Stream,
        after: u64,
        lift_clock: bool,
    ) -> Result<()> {
        let scope = self.epoch;
        let seconds = self.relay_millis / 1000;
        if stream.ranged {
            let page = client.log_range(stream.terminal, after, seconds, self.read_seed)?;
            for (i, raw) in page.entries.into_iter().enumerate() {
                let opened = scope.open_named(&raw, None)?;
                let indexed = Head {
                    dot: Dot {
                        seq: after + i as u64 + 1,
                        ..stream.terminal.dot
                    },
                    digest: opened.chain,
                };
                self.queue(stream, opened, indexed, raw, lift_clock)?;
            }
            return Ok(());
        }
        if stream.index.is_empty() {
            let page = client.stream(
                scope.epoch(),
                stream.terminal.dot.device,
                after,
                seconds,
                self.read_seed,
            )?;
            stream.index.extend(
                page.into_iter()
                    .take_while(|(h, _)| h.dot.seq <= stream.terminal.dot.seq),
            );
        }
        if stream.index.is_empty() {
            return Err(invalid("Frozen target lost a stream page"));
        }
        let names: Vec<_> = stream.index.iter().take(8).map(|(_, name)| *name).collect();
        let bodies = client.bodies(scope.epoch(), &names, seconds, self.read_seed)?;
        for raw in bodies {
            let (indexed, name) = stream.index.pop_front().unwrap();
            let opened = scope.open(&raw, &name)?;
            self.queue(stream, opened, indexed, raw, lift_clock)?;
        }
        Ok(())
    }

    fn queue(
        &self,
        stream: &mut Stream,
        opened: Opened,
        indexed: Head,
        raw: Vec<u8>,
        lift_clock: bool,
    ) -> Result<()> {
        if opened.header.device != indexed.dot.device
            || opened.header.coordinate != Coordinate::Log(indexed.dot.seq)
            || opened.chain != indexed.digest
        {
            return Err(invalid("Log index contradicts the signed object"));
        }
        let log = Log::parse(&decode(&opened.payload, LOG_LIMIT - 4)?)?;
        if !lift_clock && log.clock.millis > self.relay_millis.saturating_add(5 * 60_000) {
            return Err(invalid("Frozen target contains a quarantined future HLC"));
        }
        stream.ready.push_back(Fetched {
            opened,
            raw,
            advertised: indexed,
            log,
        });
        Ok(())
    }

    fn prove(
        &self,
        client: &Client<'_>,
        target: Head,
        starting: Option<Head>,
        data: &mut Downloaded,
        journal: Option<&Journal<'_>>,
    ) -> Result<()> {
        if starting == Some(target) {
            data.links.insert(target.dot, target.digest);
            return Ok(());
        }
        let scope = if self.epoch.epoch() == target.dot.epoch {
            self.epoch
        } else {
            self.previous
                .filter(|e| {
                    e.epoch() == target.dot.epoch
                        && e.group() == self.epoch.group()
                        && e.genesis_hash() == self.epoch.genesis_hash()
                })
                .ok_or_else(|| invalid("Prior epoch key is required for detached proof"))?
        };
        let start = starting.map_or(0, |p| p.dot.seq);
        let cursor = data.proofs.get(&target.dot.device).copied().or(starting);
        let mut after = cursor.map_or(0, |p| p.dot.seq);
        let mut previous = cursor.map(|p| p.digest);
        while after < target.dot.seq {
            let page = if target.dot.seq - start > 32 {
                if client.leased {
                    return Err(invalid(RECHECK_BEFORE_LEASE));
                }
                let read = || client.proof_range(target, after, self.relay_millis / 1000, self.read_seed);
                let page = match journal {
                    Some(j) => j.range(self, client, data, read)?,
                    None => read()?,
                };
                let expected = self
                    .epoch
                    .roster()
                    .revisions
                    .iter()
                    .find(|r| r.epoch.checked_sub(1) == Some(target.dot.epoch))
                    .and_then(|r| {
                        let frozen = r
                            .recovery
                            .as_ref()?
                            .frozen
                            .iter()
                            .find(|h| h.dot.device == target.dot.device)?;
                        let kept = r
                            .cutoff
                            .iter()
                            .find(|h| h.dot.device == target.dot.device)
                            .map_or(0, |h| h.dot.seq);
                        (kept < frozen.dot.seq).then(|| (kept + 1, frozen.dot.seq, r.hash))
                    });
                if page.exclusion.map(|(a, b, raw)| (a, b, digest(&raw))) != expected {
                    return Err(invalid("History exclusion differs from signed roster"));
                }
                page.entries
            } else {
                client.detached(target, after, self.relay_millis / 1000, self.read_seed)?
            };
            let before = after;
            for raw in page {
                if after == target.dot.seq {
                    break;
                }
                let (header, head) = scope.detached(&raw)?;
                if head.dot.device != target.dot.device
                    || after.checked_add(1) != Some(head.dot.seq)
                    || header.previous != previous
                {
                    return Err(invalid("Detached proof contradicts the independent prefix"));
                }
                if data
                    .links
                    .get(&head.dot)
                    .is_some_and(|old| *old != head.digest)
                {
                    return Err(invalid("Conflicting detached proof"));
                }
                data.checked += 1;
                if after == start {
                    data.links.insert(head.dot, head.digest);
                }
                after = head.dot.seq;
                previous = Some(head.digest);
                data.proofs.insert(head.dot.device, head);
            }
            if before == after || data.checked > Budget::HISTORY.entries {
                return Err(invalid("Detached proof is missing or too long"));
            }
            if after == target.dot.seq && previous != Some(target.digest) {
                return Err(invalid("Detached proof does not reach the signed cutoff"));
            }
            if let Some(j) = journal
                && target.dot.seq - start > 32
            {
                j.progress("proofs", after - start, Some(target.dot.seq - start));
                j.save(data)?;
            }
        }
        if previous != Some(target.digest) {
            return Err(invalid("Detached proof does not reach the signed cutoff"));
        }
        data.links.insert(target.dot, target.digest);
        Ok(())
    }
}

pub mod continuity;
