use crate::storage::{Store, StoreError, StoreFailure};
use std::collections::{BTreeMap, VecDeque};

use super::{
    Result,
    crypto::{Epoch, Opened, digest},
    invalid,
    merge::LogState,
    pins::Pins,
    snapshot::{self, Snapshot},
    transport::{Client, RANGE_HEAD, Target},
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
    pub acknowledgments: Vec<Device>,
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
    pub fn matches_lease(&self, lease: &super::transport::Lease) -> bool {
        self.advertised == lease.checkpoint && self.state.heads() == lease.heads
    }

    pub fn checkpoint(&self) -> Digest {
        self.checkpoint
    }
}

pub struct VerifiedPrefix {
    pub state: LogState,
    pub frozen: Vec<Head>,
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
    Prefix,
}

impl CatchUp<'_> {
    fn with_target<T>(
        &self,
        client: &Client<'_>,
        mut check: impl FnMut(Target, &mut Option<Head>) -> Result<T>,
    ) -> Result<T> {
        let read = || client.heads(self.epoch.epoch(), self.relay_millis / 1000, self.read_seed);
        let target = read()?;
        let checkpoint = target.checkpoint;
        let mut rejected = None;
        let first = check(target, &mut rejected);
        if !matches!(&first, Err(e) if e.0 == RANGE_HEAD) {
            return first;
        }
        let fresh = read()?;
        let unchanged = match rejected {
            Some(end) => fresh.heads.contains(&end),
            None => fresh.checkpoint == checkpoint,
        };
        if !unchanged {
            let second = check(fresh, &mut None);
            if !matches!(&second, Err(e) if e.0 == RANGE_HEAD) {
                return second;
            }
        }
        Err(invalid("Log index contradicts the signed object"))
    }

    pub fn fetch_initial(&self, client: &Client<'_>, device: Device) -> Result<Staged> {
        self.fetch(client, self.initial_pins(device), false)
    }

    pub fn fetch_reenrollment(
        &self,
        client: &Client<'_>,
        pins: Option<Pins>,
        device: Device,
    ) -> Result<Staged> {
        let pins = pins.unwrap_or_else(|| self.initial_pins(device));
        self.fetch_for_publication(client, pins, false)
    }

    fn initial_pins(&self, device: Device) -> Pins {
        Pins {
            group: self.epoch.group(),
            epoch: self.epoch.epoch(),
            roster_revision: self.epoch.revision(),
            roster_hash: self.epoch.roster_tip(),
            base: self.epoch.base(),
            heads: Vec::new(),
            device,
            generation: 0,
        }
    }

    pub fn fetch(&self, client: &Client<'_>, pins: Pins, has_pending: bool) -> Result<Staged> {
        self.fetch_checkpoint(client, pins, has_pending, false, None, false)
    }

    pub fn fetch_for_publication(
        &self,
        client: &Client<'_>,
        pins: Pins,
        pending: bool,
    ) -> Result<Staged> {
        self.receive(client, pins, pending, None)
    }

    pub fn receive(
        &self,
        client: &Client<'_>,
        pins: Pins,
        pending: bool,
        store: Option<&Store>,
    ) -> Result<Staged> {
        self.receive_from(client, pins, pending, store, true)
    }

    pub fn paused_writer(
        &self, client: &Client<'_>, mut pins: Pins, store: &Store,
    ) -> Result<(Vec<Device>, bool)> {
        let target = client.heads(self.epoch.epoch(), self.relay_millis / 1000, self.read_seed)?;
        let acks = client.check_acks(self.epoch, &target)?;
        let own = |head: &&Head| head.dot.device == pins.device;
        let current = pins.roster_hash == target.roster && target.base == pins.base
            && target.heads.iter().find(own) == pins.heads.iter().find(own)
            && matches!(store.verified_tail(self.epoch, &mut pins, target.checkpoint, false)?, Some((_, _, false)));
        Ok((acks, current))
    }

    pub fn restart(
        &self,
        client: &Client<'_>,
        pins: Option<Pins>,
        device: Device,
        pending: bool,
        store: &Store,
    ) -> Result<Staged> {
        let staged = self.preview(client, pins, device, pending, store)?;
        store.finish_check()?;
        Ok(staged)
    }

    pub fn preview(
        &self,
        client: &Client<'_>,
        pins: Option<Pins>,
        device: Device,
        pending: bool,
        store: &Store,
    ) -> Result<Staged> {
        self.receive_from(
            client,
            pins.unwrap_or_else(|| self.initial_pins(device)),
            pending,
            Some(store),
            false,
        )
    }

    fn receive_from(
        &self,
        client: &Client<'_>,
        pins: Pins,
        pending: bool,
        store: Option<&Store>,
        reuse: bool,
    ) -> Result<Staged> {
        match self.fetch_checkpoint(client, pins.clone(), pending, false, store, reuse) {
            Err(error) if error.0 == snapshot::RETIRED_CHECKPOINT_AUTHOR => {
                self.fetch_checkpoint(client, pins, pending, true, store, reuse)
            }
            result => result,
        }
    }

    fn fetch_checkpoint(
        &self,
        client: &Client<'_>,
        pins: Pins,
        has_pending: bool,
        use_epoch_base: bool,
        store: Option<&Store>,
        reuse: bool,
    ) -> Result<Staged> {
        let scope = self.epoch;
        let pinned = scope.roster().revision(pins.roster_revision)?;
        if scope.group() != pins.group
            || scope.epoch() < pins.epoch
            || pinned.hash != pins.roster_hash
            || pinned.epoch != pins.epoch
            || pinned.base != pins.base
        {
            return Err(invalid(
                "Relay roster is behind or inconsistent with independent pins",
            ));
        }
        self.with_target(client, |target, rejected| {
            self.fetch_target(
                client,
                pins.clone(),
                has_pending,
                use_epoch_base,
                store,
                reuse,
                target,
                rejected,
            )
        })
    }

    fn fetch_target(
        &self,
        client: &Client<'_>,
        mut pins: Pins,
        has_pending: bool,
        use_epoch_base: bool,
        store: Option<&Store>,
        reuse: bool,
        target: Target,
        rejected: &mut Option<Head>,
    ) -> Result<Staged> {
        let scope = self.epoch;
        let seconds = self.relay_millis / 1000;
        if target.roster != scope.roster_tip() || target.base != scope.base() {
            return Err(invalid(
                "Relay target is inconsistent with the verified roster",
            ));
        }
        let checkpoint = if use_epoch_base {
            target.base
        } else {
            target.checkpoint
        };
        let acknowledgments = client.check_acks(scope, &target)?;
        let mut retired = use_epoch_base && target.checkpoint != target.base;
        let saved = if let Some((state, raw, known_retired)) = store
            .filter(|_| reuse && pins.generation != 0)
            .map(|db| db.verified_tail(scope, &mut pins, target.checkpoint, use_epoch_base))
            .transpose()?
            .flatten()
        {
            retired |= known_retired;
            if pins.roster_hash != scope.roster_tip() {
                for head in &pins.heads {
                    scope.roster().verify_replacement_head(*head)?;
                }
                let checkpoint = state.basis(scope);
                if checkpoint != scope.base() && !known_retired {
                    let manifest =
                        client.manifest(scope.epoch(), checkpoint, seconds, self.read_seed)?;
                    let cut = snapshot::historical_cut(scope, &manifest, checkpoint)?;
                    if cut != state.checkpoint_heads {
                        return Err(invalid("Saved checkpoint cut changed"));
                    }
                    let value = decode(&manifest, CHUNK_LIMIT)?;
                    let [statement, _] = tuple(&value)?;
                    retired |= scope
                        .latest_key(&fixed(&tuple::<11>(statement)?[3])?)
                        .is_err();
                }
            }
            Some((state, raw))
        } else {
            None
        };
        let resume = store.filter(|_| saved.is_none() || target.heads != pins.heads);
        let cached;
        let reader = if let Some(db) = resume {
            let key = digest(&serde_json::to_vec(&(
                pins.group,
                pins.device,
                pins.epoch,
                &pins.heads,
                pins.roster_hash,
                target.roster,
                target.checkpoint,
            ))?);
            db.clear_reads(Some(key))?;
            cached = client.downloading(db, key);
            &cached
        } else {
            client
        };
        let long = !reuse
            || use_epoch_base
            || pins.epoch != scope.epoch()
            || target.heads.iter().any(|end| {
                let after = pins
                    .heads
                    .iter()
                    .find(|h| h.dot.device == end.dot.device)
                    .map_or(0, |h| h.dot.seq);
                end.dot.seq.saturating_sub(after) > 32
            });
        let journal = store
            .filter(|_| long)
            .map(|db| {
                Journal::new(
                    db,
                    client,
                    self,
                    &target.heads,
                    Some(&pins),
                    (
                        "receive",
                        target.checkpoint,
                        use_epoch_base,
                        reuse,
                    ),
                )
            })
            .transpose()?;
        let result = (|| {
            let mut data = self.download(
                reader,
                checkpoint,
                &target.heads,
                if use_epoch_base {
                    Replay::Retired(&pins)
                } else {
                    Replay::Tail
                },
                false,
                saved,
                journal.as_ref(),
                rejected,
            )?;
            let Downloaded {
                cutoff: checkpoint_heads,
                state,
                raw,
                ..
            } = &mut data;
            if use_epoch_base
                && target.checkpoint != target.base
                && state.basis(scope) != target.checkpoint
            {
                let manifest =
                    reader.manifest(scope.epoch(), target.checkpoint, seconds, self.read_seed)?;
                let cut = snapshot::historical_cut(scope, &manifest, target.checkpoint)?;
                if cut != target.heads {
                    return Err(invalid("Retired checkpoint contradicts replayed streams"));
                }
                state.advance_checkpoint(target.checkpoint);
                raw.clear();
            }
            let pin_cut = if pins.epoch == scope.epoch() {
                checkpoint_heads.clone()
            } else {
                scope.roster().epoch_cutoff(pins.epoch).to_vec()
            };
            let mut recoveries = scope.roster().revisions.iter().filter_map(|revision| {
                revision
                    .recovery
                    .as_ref()
                    .filter(|_| pins.epoch < revision.epoch && revision.epoch <= scope.epoch())
                    .map(|recovery| (revision, recovery))
            });
            let recovery = recoveries.next();
            let trusted_cut = if let Some((revision, recovery)) = recovery {
                if recoveries.next().is_some() || self.recovery_approval != Some(revision.hash) {
                    return Err(invalid(
                        "Installing this recovery requires confirmation of the signed exclusions",
                    ));
                }
                if revision.epoch.checked_sub(1) == Some(pins.epoch) {
                    &recovery.frozen
                } else {
                    &pin_cut
                }
            } else {
                &pin_cut
            };
            for pin in &pins.heads {
                let checkpoint = trusted_cut
                    .iter()
                    .find(|head| head.dot.device == pin.dot.device);
                if let Some(head) = checkpoint.filter(|head| head.dot.seq >= pin.dot.seq) {
                    self.prove(reader, *head, Some(*pin), &mut data, journal.as_ref())?;
                } else if data.links.get(&pin.dot) != Some(&pin.digest) {
                    return Err(invalid("Relay target does not cover the independent pin"));
                }
            }
            if has_pending
                && !pins.heads.iter().any(|head| head.dot.device == pins.device)
                && let Some(head) = trusted_cut
                    .iter()
                    .find(|head| head.dot.device == pins.device)
            {
                self.prove(reader, *head, None, &mut data, journal.as_ref())?;
            }
            if !reuse
                && !client.leased
                && (use_epoch_base || data.checked > 32)
                && let Some(j) = &journal
            {
                j.save(&data)?;
            }
            let old_cutoff = if pins.epoch == scope.epoch() {
                target.heads
            } else {
                pin_cut
            };
            let Downloaded {
                state,
                links,
                raw,
                cutoff: checkpoint_heads,
                frontier,
                ..
            } = data;
            Ok(Staged {
                history: journal.as_ref().and_then(|j| j.history),
                acknowledgments,
                retired,
                notice: None,
                pins,
                checkpoint: state.basis(scope),
                state,
                old_cutoff,
                links,
                raw,
                roster: target.roster,
                advertised: target.checkpoint,
                checkpoint_cutoff: checkpoint_heads,
                checkpoint_frontier: frontier,
                directories: BTreeMap::new(),
                confirmed_recovery: recovery.is_some(),
            })
        })();
        if let Some(db) = resume
            && !matches!(&result, Ok(stage) if stage.pins.generation != 0)
            && !matches!(&result, Err(e) if e.0 == snapshot::RETIRED_CHECKPOINT_AUTHOR || matches!(e.1, StoreFailure::HistoryLimit(_)) || e.0 == "Relay request failed"
                || e.0.starts_with("Sync is busy.") || e.0.starts_with("Relay returned HTTP "))
        {
            db.clear_reads(None)?;
        }
        if let Some(db) = store.filter(|_| long) {
            match &result {
                Ok(_) => db.check_waiting("confirmation"),
                Err(error) => db.check_waiting(&error.0),
            }
        }
        result
    }

    pub fn check_frozen(
        &self,
        client: &Client<'_>,
        lease: &super::transport::Lease,
        now: u64,
    ) -> Result<()> {
        let target = client.heads(self.epoch.epoch(), now, self.read_seed)?;
        if target.roster != self.epoch.roster_tip()
            || target.base != self.epoch.base()
            || target.heads != lease.heads
            || target.checkpoint != lease.checkpoint
        {
            return Err(invalid("The frozen rotation roster or heads changed."));
        }
        Ok(())
    }

    pub fn rotation_state(
        &self,
        client: &Client<'_>,
        stage: Staged,
        lease: &super::transport::Lease,
    ) -> Result<LogState> {
        let now = client.fresh_time()?;
        if lease.expires <= now
            || stage.roster != self.epoch.roster_tip()
            || stage.advertised != lease.checkpoint
        {
            return Err(invalid("The frozen rotation target changed."));
        }
        self.check_frozen(client, lease, now)?;
        if stage.matches_lease(lease) {
            return Ok(stage.state);
        }
        let fresh = CatchUp {
            relay_millis: now.saturating_mul(1000),
            ..*self
        };
        let next = fresh.extend_lease(client, &stage, &lease.heads)?;
        if client.fresh_time()? >= lease.expires {
            return Err(invalid("The rotation lease expired."));
        }
        Ok(next.state)
    }

    pub(super) fn extend_lease(
        &self,
        client: &Client<'_>,
        staged: &Staged,
        heads: &[Head],
    ) -> Result<Staged> {
        let saved = Some((staged.state.clone(), staged.raw.clone()));
        let mut rejected = None;
        let mut next = match self.download(
            client,
            staged.advertised,
            heads,
            Replay::Tail,
            false,
            saved,
            None,
            &mut rejected,
        ) {
            Err(e) if e.0 == RANGE_HEAD => {
                let fresh =
                    client.heads(self.epoch.epoch(), self.relay_millis / 1000, self.read_seed)?;
                return Err(invalid(
                    if rejected.is_some_and(|end| fresh.heads.contains(&end)) {
                        "Log index contradicts the signed object"
                    } else {
                        "Exclusive checkpoint cut changed"
                    },
                ));
            }
            result => result?,
        };
        next.links.extend(staged.links.clone());
        Ok(Staged {
            history: staged.history,
            state: next.state,
            raw: next.raw,
            links: next.links,
            old_cutoff: heads.to_vec(),
            pins: staged.pins.clone(),
            roster: staged.roster,
            advertised: staged.advertised,
            checkpoint: staged.checkpoint,
            checkpoint_cutoff: staged.checkpoint_cutoff.clone(),
            checkpoint_frontier: staged.checkpoint_frontier,
            directories: BTreeMap::new(),
            confirmed_recovery: staged.confirmed_recovery,
            retired: staged.retired,
            notice: None,
            acknowledgments: staged.acknowledgments.clone(),
        })
    }

    pub fn verified_prefix(
        &self,
        client: &Client<'_>,
        cutoff: &[Head],
        confirmed_clock_repair: bool,
    ) -> Result<VerifiedPrefix> {
        self.prefix(client, cutoff, confirmed_clock_repair, None)
    }

    pub fn resume_prefix(
        &self,
        client: &Client<'_>,
        cutoff: &[Head],
        repair: bool,
        store: &Store,
    ) -> Result<VerifiedPrefix> {
        self.prefix(client, cutoff, repair, Some(store))
    }

    fn prefix(
        &self,
        client: &Client<'_>,
        cutoff: &[Head],
        confirmed_clock_repair: bool,
        store: Option<&Store>,
    ) -> Result<VerifiedPrefix> {
        self.with_target(client, |target, rejected| {
            self.check_prefix(
                client,
                cutoff,
                confirmed_clock_repair,
                store,
                target,
                rejected,
            )
        })
    }

    fn check_prefix(
        &self,
        client: &Client<'_>,
        cutoff: &[Head],
        confirmed_clock_repair: bool,
        store: Option<&Store>,
        target: Target,
        rejected: &mut Option<Head>,
    ) -> Result<VerifiedPrefix> {
        if target.roster != self.epoch.roster_tip()
            || target.base != self.epoch.base()
            || cutoff.iter().any(|head| {
                !target.heads.iter().any(|end| {
                    head.dot.device == end.dot.device
                        && head.dot.epoch == end.dot.epoch
                        && (head.dot.seq < end.dot.seq || head == end)
                })
            })
        {
            return Err(invalid("Recovery cutoff is outside the frozen heads"));
        }
        let journal = store
            .map(|db| {
                Journal::new(
                    db,
                    client,
                    self,
                    cutoff,
                    None,
                    ("prefix", confirmed_clock_repair),
                )
            })
            .transpose()?;
        let staged = self.download(
            client,
            self.epoch.base(),
            cutoff,
            Replay::Prefix,
            confirmed_clock_repair,
            None,
            journal.as_ref(),
            rejected,
        );
        if let Some(db) = store {
            db.check_waiting(staged.as_ref().err().map_or("confirmation", |e| &e.0));
        }
        let staged = staged?;
        Ok(VerifiedPrefix {
            state: staged.state,
            frozen: target.heads,
        })
    }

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
                        Replay::Prefix => false,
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
                    if !matches!(replay, Replay::Prefix) {
                        data.raw.insert(dot, item.raw);
                    }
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
            if matches!(replay, Replay::Prefix) && (since_save > 0 || data.checked == 0) {
                j.save(&data)?;
            }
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

#[test]
fn history_budget_includes_framing_and_does_not_reset_at_a_cut() {
    let mut count = Budget::HISTORY;
    count.entries -= 99_999;
    count.charge(1024).unwrap();
    assert!(count.charge(1024).is_err());
    let mut bytes = Budget::HISTORY;
    for _ in 0..223 {
        bytes.charge(LOG_LIMIT - 128).unwrap();
    }
    assert!(bytes.charge(LOG_LIMIT - 127).is_err());
    bytes.charge(LOG_LIMIT - 128).unwrap();
    assert!(bytes.charge(1).is_err());
}

pub mod continuity;
