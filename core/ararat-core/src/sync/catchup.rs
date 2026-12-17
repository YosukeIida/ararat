use std::collections::BTreeMap;

use super::{
    Result,
    crypto::{Epoch, Opened, digest},
    invalid,
    merge::State,
    pins::Pins,
    snapshot::{self, Snapshot},
    transport::Client,
    wire::*,
};

const CHECKPOINT_CONFLICT: &str = "Relay could not serve the active checkpoint";

pub struct CatchUp<'a> {
    pub epoch: &'a Epoch,
    pub previous: Option<&'a Epoch>,
    pub read_seed: &'a [u8; 32],
    pub relay_millis: u64,
    pub recovery_approval: Option<Digest>,
}

pub struct Staged {
    pub(super) pins: Pins,
    pub(super) state: State,
    pub(super) old_cutoff: Vec<Head>,
    pub(super) links: BTreeMap<Dot, Digest>,
    pub(super) raw: BTreeMap<Dot, Vec<u8>>,
    pub(super) roster: Digest,
    pub(super) checkpoint: Digest,
    pub(super) checkpoint_cutoff: Vec<Head>,
    pub(super) checkpoint_frontier: Digest,
    pub(super) directories: BTreeMap<crate::model::ProfileId, String>,
    pub(super) confirmed_recovery: bool,
}

impl Staged {
    pub fn state(&self) -> &State {
        &self.state
    }
    pub fn checkpoint(&self) -> Digest {
        self.checkpoint
    }
}

pub struct VerifiedPrefix {
    pub state: State,
    pub frozen: Vec<Head>,
}

struct Downloaded {
    verified: snapshot::Verified,
    state: State,
    links: BTreeMap<Dot, Digest>,
    raw: BTreeMap<Dot, Vec<u8>>,
}

struct Fetched {
    opened: Opened,
    advertised: Head,
    raw: Vec<u8>,
    log: Log,
}

impl CatchUp<'_> {
    pub fn fetch_initial(&self, client: &Client<'_>, device: Device) -> Result<Staged> {
        self.fetch(client, self.initial_pins(device), false)
    }

    pub fn fetch_reenrollment(
        &self, client: &Client<'_>, pins: Option<Pins>, device: Device,
    ) -> Result<Staged> {
        let pins = pins.unwrap_or_else(|| self.initial_pins(device));
        self.fetch(client, pins.clone(), false).or_else(|error| {
            if matches!(error.0.as_str(), snapshot::RETIRED_CHECKPOINT_AUTHOR | CHECKPOINT_CONFLICT) {
                self.fetch_checkpoint(client, pins, false, true)
            } else {
                Err(error)
            }
        })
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
        self.fetch_checkpoint(client, pins, has_pending, false)
    }

    fn fetch_checkpoint(
        &self, client: &Client<'_>, pins: Pins, has_pending: bool, use_epoch_base: bool,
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
        let seconds = self.relay_millis / 1000;
        let target = client.heads(scope.epoch(), seconds, self.read_seed)?;
        if target.roster != scope.roster_tip() || target.base != scope.base() {
            return Err(invalid(
                "Relay target is inconsistent with the verified roster",
            ));
        }
        let checkpoint = if use_epoch_base { target.base } else { target.checkpoint };
        let Downloaded {
            verified,
            state,
            mut links,
            raw,
        } = self.download(client, checkpoint, &target.heads, use_epoch_base, false)?;
        let checkpoint_heads = verified.state().heads();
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
                self.prove(client, *head, Some(*pin), &mut links)?;
            } else if links.get(&pin.dot) != Some(&pin.digest) {
                return Err(invalid("Relay target does not cover the independent pin"));
            }
        }
        if has_pending
            && !pins.heads.iter().any(|head| head.dot.device == pins.device)
            && let Some(head) = trusted_cut
                .iter()
                .find(|head| head.dot.device == pins.device)
        {
            self.prove(client, *head, None, &mut links)?;
        }
        let old_cutoff = if pins.epoch == scope.epoch() {
            target.heads
        } else {
            pin_cut
        };
        Ok(Staged {
            pins,
            state,
            old_cutoff,
            links,
            raw,
            roster: target.roster,
            checkpoint,
            checkpoint_cutoff: checkpoint_heads,
            checkpoint_frontier: verified.state().frontier_digest(),
            directories: BTreeMap::new(),
            confirmed_recovery: recovery.is_some(),
        })
    }

    pub fn verified_prefix(
        &self,
        client: &Client<'_>,
        cutoff: &[Head],
        confirmed_clock_repair: bool,
    ) -> Result<VerifiedPrefix> {
        let target = client.heads(self.epoch.epoch(), self.relay_millis / 1000, self.read_seed)?;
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
        let staged = self.download(
            client,
            self.epoch.base(),
            cutoff,
            true,
            confirmed_clock_repair,
        )?;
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
        recovery: bool,
        lift_clock: bool,
    ) -> Result<Downloaded> {
        let scope = self.epoch;
        let seconds = self.relay_millis / 1000;
        let manifest = client.manifest(scope.epoch(), checkpoint, seconds, self.read_seed).map_err(|error| {
            if checkpoint != scope.base() && error.0 == "Relay returned HTTP 409" {
                invalid(CHECKPOINT_CONFLICT)
            } else {
                error
            }
        })?;
        if digest(&manifest) != checkpoint {
            return Err(invalid("Relay returned a different checkpoint"));
        }
        let mut chunks = Vec::new();
        for name in snapshot::chunk_names(&manifest)? {
            let bytes = client.blob(scope.epoch(), name, seconds, self.read_seed)?;
            if bytes.len() > CHUNK_LIMIT + 512 {
                return Err(invalid("Snapshot chunk exceeds its byte limit"));
            }
            chunks.push(bytes);
        }
        let clock_bound = if lift_clock { u64::MAX } else { self.relay_millis };
        let verified = snapshot::verify(scope, &Snapshot { manifest, chunks }, clock_bound)?;
        let mut state = verified.state().clone();
        let mut fetched = Vec::new();
        let mut total = 0;
        for terminal in heads {
            let mut after = state.head(&terminal.dot.device).map_or(0, |p| p.dot.seq);
            while after < terminal.dot.seq {
                let page = client.stream(
                    scope.epoch(),
                    terminal.dot.device,
                    after,
                    seconds,
                    self.read_seed,
                )?;
                let before = after;
                for (indexed, name) in page
                    .into_iter()
                    .take_while(|(p, _)| p.dot.seq <= terminal.dot.seq)
                {
                    let raw = client.blob(scope.epoch(), name, seconds, self.read_seed)?;
                    total += raw.len() + 128;
                    if fetched.len() >= if recovery { 100_000 } else { 1024 }
                        || total
                            > if recovery {
                                224 * LOG_LIMIT
                            } else {
                                8 * LOG_LIMIT
                            }
                    {
                        return Err(invalid("Frozen target exceeds the checkpoint tail budget"));
                    }
                    let opened = scope.open(&raw, &name)?;
                    if opened.header.device != indexed.dot.device
                        || opened.header.coordinate != Coordinate::Log(indexed.dot.seq)
                        || opened.chain != indexed.digest
                    {
                        return Err(invalid("Log index contradicts the signed object"));
                    }
                    let log = Log::parse(&decode(&opened.payload, LOG_LIMIT - 4)?)?;
                    if !lift_clock
                        && log.clock.millis > self.relay_millis.saturating_add(5 * 60_000)
                    {
                        return Err(invalid("Frozen target contains a quarantined future HLC"));
                    }
                    fetched.push(Fetched {
                        opened,
                        raw,
                        advertised: indexed,
                        log,
                    });
                    after = indexed.dot.seq;
                }
                if after == before {
                    return Err(invalid("Frozen target lost a stream page"));
                }
            }
        }
        let mut links = BTreeMap::new();
        let mut raw = BTreeMap::new();
        while !fetched.is_empty() {
            let before = fetched.len();
            let mut waiting = Vec::new();
            for item in fetched {
                let dot = item.advertised.dot;
                if state
                    .head(&dot.device)
                    .map_or(Some(1), |p| p.dot.seq.checked_add(1))
                    != Some(dot.seq)
                    || item.log.dependencies.iter().any(|dep| {
                        state
                            .head(&dep.dot.device)
                            .is_none_or(|p| p.dot.seq < dep.dot.seq)
                    })
                {
                    waiting.push(item);
                    continue;
                }
                state.admit_with_bound(
                    scope,
                    item.opened,
                    (!lift_clock).then_some(self.relay_millis),
                )?;
                links.insert(dot, item.advertised.digest);
                raw.insert(dot, item.raw);
            }
            if waiting.len() == before {
                return Err(invalid("Frozen target has missing causal dependencies"));
            }
            fetched = waiting;
        }
        if heads != state.heads() {
            return Err(invalid(
                "Relay head is behind or contradicts the verified checkpoint",
            ));
        }
        Ok(Downloaded {
            verified,
            state,
            links,
            raw,
        })
    }

    fn prove(
        &self,
        client: &Client<'_>,
        target: Head,
        starting: Option<Head>,
        links: &mut BTreeMap<Dot, Digest>,
    ) -> Result<()> {
        if starting == Some(target) {
            links.insert(target.dot, target.digest);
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
        let mut after = starting.map_or(0, |p| p.dot.seq);
        let mut previous = starting.map(|p| p.digest);
        while after < target.dot.seq {
            let page = client.detached(target, after, self.relay_millis / 1000, self.read_seed)?;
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
                if links
                    .insert(head.dot, head.digest)
                    .is_some_and(|old| old != head.digest)
                {
                    return Err(invalid("Conflicting detached proof"));
                }
                after = head.dot.seq;
                previous = Some(head.digest);
            }
            if before == after || links.len() > 100_000 {
                return Err(invalid("Detached proof is missing or too long"));
            }
        }
        if previous != Some(target.digest) {
            return Err(invalid("Detached proof does not reach the signed cutoff"));
        }
        links.insert(target.dot, target.digest);
        Ok(())
    }
}
