use super::*;
use crate::sync::transport::Limits;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Limit {
    Interval(u64),
    Ordinary(u64),
    Capacity(u64),
    Pages(u64),
    Oversized,
    Validation,
}

#[derive(Debug)]
pub struct SendStatus {
    pub pending: PendingCounts,
    pub limit: Option<Limit>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Pace {
    window: Option<(Group, u64, u64)>,
    budget: Option<(u64, u64)>,
    last: u64,
    jitter_until: u64,
    limit: Option<Limit>,
}

pub(super) fn midnight(now: u64) -> u64 {
    (now / 86400 + 1).saturating_mul(86400)
}

pub(super) fn remaining(rows: u64, seconds: u64, writers: u64, retry: u64) -> u64 {
    rows.saturating_sub(seconds.div_ceil(300) * 2 * writers)
        .saturating_sub(retry)
}

fn resume_at(now: u64) -> Result<u64> {
    Ok(now.saturating_add(1 + u64::from(crypto::random::<1>()?[0] % 2)))
}

impl StatePin {
    fn estimate(&self, rows: u64, seconds: u64) -> u64 {
        remaining(rows, seconds, self.stored.members.len() as u64, 9)
    }

    pub(super) fn fits_day(&self, cost: u64) -> Result<bool> {
        Ok(self.allowance(self.estimate(50000, 86400), cost)? > 0)
    }

    pub(super) fn allowance(&self, rows: u64, cost: u64) -> Result<u64> {
        self.member(self.stored.local)?;
        Ok(rows / self.stored.members.len() as u64 / cost)
    }
}

pub(super) fn plan(
    pin: &StatePin,
    rows: u64,
    cost: u64,
    now: u64,
    last: u64,
) -> Result<Option<Limit>> {
    let reset = midnight(now);
    if !pin.fits_day(cost)? {
        return Ok(Some(Limit::Oversized));
    }
    let sends = pin.allowance(rows, cost)?;
    if sends == 0 {
        return Ok(Some(Limit::Ordinary(reset)));
    }
    if rows < 5000 {
        let due = last.saturating_add((reset - now).div_ceil(sends));
        if due > now {
            return Ok(Some(Limit::Interval(due.min(reset))));
        }
    }
    Ok(None)
}

impl Intent {
    fn visits_only(&self) -> bool {
        let visits = match &self.action {
            Action::Edit => true,
            Action::Capture { archived, restored, .. } => archived.is_empty() && restored.is_empty(),
            _ => false,
        };
        visits && self.ops.iter().zip(&self.before).all(|(op, before)| {
            if op.verb != Verb::Put || op.key.schema != 1 { return false; }
            if op.key.kind == "last_selected" {
                let minute = |raw: &[u8]| match records::parse(&op.key, raw) {
                    Ok(Some(records::Body::LastSelected(at))) => Some(at),
                    _ => None,
                };
                return matches!((before.as_deref().and_then(minute), op.body.as_deref().and_then(minute)),
                    (Some(old), Some(new)) if new.saturating_sub(old) < 60);
            }
            if self.reopens(&op.key).unwrap_or(true) { return false; }
            let (Ok(Some(mut old)), Ok(Some(new))) = (
                item_body(&op.key, before.as_deref()), item_body(&op.key, op.body.as_deref())
            ) else { return false };
            let (records::ItemBodyKind::Tab { saved_title, .. }, records::ItemBodyKind::Tab { saved_title: title, .. })
                = (&mut old.kind, &new.kind) else { return false };
            saved_title.clone_from(title);
            old == new
        })
    }

    pub(super) fn sendable_edit(&self) -> bool {
        self.plan.sendable() && !self.edits.is_empty()
    }
}

impl Replica<'_> {
    pub fn has_sendable_edits(&self) -> bool {
        self.image.queue.iter().any(Intent::sendable_edit)
    }

    pub fn schedule(&mut self, now: u64, resumed: bool) -> Result<Option<u64>> {
        self.image.schedule(self.db, now, resumed)
    }

    pub fn send_status(&self) -> Result<SendStatus> {
        self.image.send_status(self.db)
    }
}

impl Image {
    pub(super) fn schedule(&mut self, db: &Connection, now: u64, resumed: bool) -> Result<Option<u64>> {
        self.import_pending(db)?;
        let mut pace = Pace::load(db)?.unwrap_or_default();
        if resumed {
            pace.budget = None;
            pace.jitter_until = resume_at(now)?;
        }
        let due = pace.observe(self, now);
        pace.save(db)?;
        Ok(due)
    }

    pub(super) fn send_status(&self, db: &Connection) -> Result<SendStatus> {
        let daily = db
            .query_row(
                "SELECT daily,retry FROM sync_pace WHERE daily IS NOT NULL AND retry>0",
                [],
                |r| {
                    let at = r.get::<_, i64>(1)? as u64;
                    Ok(match r.get::<_, String>(0)?.as_str() {
                        "pages" => Limit::Pages(at),
                        "capacity" => Limit::Capacity(at),
                        _ => Limit::Ordinary(at),
                    })
                },
            )
            .optional()?;
        let limit = daily
            .or(Pace::load(db)?.and_then(|p| p.limit))
            .or_else(|| self.queue.iter().find_map(|i| i.plan.held()));
        Ok(SendStatus {
            pending: self.pending_counts(),
            limit,
        })
    }
}

pub(super) fn request_wait(
    db: &Connection, action: &str, times: &[u64], now: u64, sender: Option<&mut Replica<'_>>,
) -> Result<Option<u64>> {
    let available = 48usize.saturating_sub(times.len());
    let opens = |count: usize| (available < count).then(|| times[count - available - 1] + 60);
    let Some(replica) = sender else { return Ok(opens(1)) };
    let confirming = replica.image.attempt.is_some();
    match action {
        "slot" if available < 2 => {}
        "page" if replica.plan_send && available < 4 && replica.image.queue.iter()
            .skip(usize::from(confirming)).any(Intent::sendable_edit) => {}
        _ => return Ok(opens(1)),
    }
    let needed = 3 + usize::from(confirming);
    let at = opens(needed).unwrap_or(now);
    let limits = Pace::load(db)?.is_some_and(|p| p.needs_limits(&replica.image.pin, at, true));
    let send = opens(needed + usize::from(limits));
    if confirming {
        if available == 0 { replica.next_send = send; }
        Ok(opens(1))
    } else {
        Ok(send)
    }
}

impl Pace {
    pub(super) fn load(db: &Connection) -> Result<Option<Self>> {
        let row = db
            .query_row(
                "SELECT schedule,stale FROM sync_pace WHERE schedule IS NOT NULL",
                [],
                |r| Ok((r.get::<_, Vec<u8>>(0)?, r.get::<_, bool>(1)?)),
            )
            .optional()?;
        let Some((raw, stale)) = row else {
            return Ok(None);
        };
        let mut pace: Self = unpack(&raw)?;
        if stale {
            pace.budget = None;
        }
        Ok(Some(pace))
    }

    pub(super) fn save(&self, db: &Connection) -> Result<()> {
        db.execute("INSERT INTO sync_pace(slot,retry,times,schedule) VALUES(1,0,x'80',?1) ON CONFLICT(slot) DO UPDATE SET schedule=excluded.schedule", [pack(self)?])?;
        Ok(())
    }

    pub(super) fn observe(&mut self, image: &Image, now: u64) -> Option<u64> {
        let mut queued = image.queue.iter().skip(usize::from(image.attempt.is_some()))
            .rev().filter(|i| i.sendable_edit());
        let Some(tail) = queued.clone().find(|i| !i.visits_only()) else {
            if image.attempt.is_some() { return Some(now.max(self.jitter_until)); }
            if queued.next().is_some() {
                self.window = None;
                return Some(self.last.saturating_add(300).max(now).max(self.jitter_until));
            }
            self.window = None;
            self.limit = None;
            return None;
        };
        let edit = *tail.edits.keys().next().unwrap();
        let (id, first, latest) = self.window
            .filter(|(id, _, _)| queued.any(|i| i.edits.contains_key(id)))
            .unwrap_or((edit, now, now));
        let latest = if edit == id { latest } else { now };
        self.window = Some((edit, first, latest));
        Some(
            first
                .saturating_add(10)
                .min(latest.saturating_add(3))
                .max(self.jitter_until),
        )
    }

    fn needs_limits(&self, pin: &StatePin, now: u64, sending: bool) -> bool {
        let reset = midnight(now);
        self.budget.is_none_or(|(at, rows)| {
            midnight(at) != reset || sending && (now.saturating_sub(at) >= 600 || pin.estimate(rows, reset - now) < 5000)
        })
    }

    pub(super) fn check(
        &mut self,
        replica: &Replica<'_>,
        s: &Session<'_>,
        now: u64,
        cost: Option<u64>,
        flush: bool,
    ) -> Result<Option<Progress>> {
        let db = replica.db;
        let pin = &replica.image.pin;
        let expiry = replica
            .image
            .queue
            .front()
            .is_some_and(|i| matches!(i.action, Action::Expire(_)));
        let due = if expiry {
            Some(now)
        } else {
            self.observe(&replica.image, now).map(|at| if flush && self.window.is_some() { self.jitter_until } else { at })
        };
        let reset = midnight(now);
        if let Some(Limit::Capacity(at)) = self.limit
            && now < at
        {
            return Ok(Some(Progress::Wait(at)));
        }
        let estimate = |rows| pin.estimate(rows, reset - now);
        let rollover = self.budget.is_some_and(|(at, _)| midnight(at) != reset);
        let waiting = match self.limit {
            Some(Limit::Ordinary(t) | Limit::Interval(t)) if now < t => match (self.budget, cost) {
                (Some((_, rows)), Some(cost)) => {
                    plan(pin, estimate(rows), cost, now, self.last)?.is_some()
                }
                _ => true,
            },
            _ => false,
        };
        let sending = !waiting && cost.is_some() && due.is_some_and(|at| now >= at);
        if self.needs_limits(pin, now, sending) {
            let limits = match s.post(db, "limits", vec![]) {
                Ok(Reply::Data(value)) => Limits::parse(&value, now),
                Err(e) if matches!(e.1, crate::storage::StoreFailure::Http(429, _)) => return Err(e),
                _ if expiry && cost.is_some() => return Ok(Some(Progress::Current)),
                Ok(Reply::Wait(t)) => return Ok(Some(Progress::Wait(t))),
                Ok(Reply::Conflict) => return Ok(Some(Progress::NewBase)),
                Err(e) => return Err(e),
            };
            let limits = match limits {
                Err(_) if expiry && cost.is_some() => return Ok(Some(Progress::Current)),
                result => result?,
            };
            self.budget = Some((now, 50000 - limits.used));
            if rollover
                || matches!(self.limit,Some(Limit::Ordinary(at) | Limit::Capacity(at)) if at<=now)
            {
                self.jitter_until = resume_at(now)?;
            }
            db.execute("UPDATE sync_pace SET stale=0", [])?;
        }
        let Some(cost) = cost else {
            self.save(db)?;
            return Ok(None);
        };
        let (_, balance) = self.budget.ok_or_else(|| invalid("Missing send budget"))?;
        let rows = estimate(balance);
        if expiry {
            if rows.saturating_sub(cost) < 5000 {
                return Ok(Some(Progress::Wait(reset)));
            }
            return Ok((self.jitter_until > now).then_some(Progress::Wait(self.jitter_until)));
        }
        let next = plan(pin, rows, cost, now, self.last)?;
        let limit = match (self.limit, next) {
            (Some(Limit::Interval(t)), Some(Limit::Interval(other))) if t > other && t > now => {
                Some(Limit::Interval(t))
            }
            _ => next,
        };
        self.limit = limit;
        self.save(db)?;
        let mut at = due.unwrap_or(now).max(self.jitter_until);
        match limit {
            Some(Limit::Validation) => return Err(invalid("Unexpected validation limit")),
            Some(Limit::Oversized) => return Err(invalid("Sync unit exceeds daily budget")),
            Some(
                Limit::Ordinary(t) | Limit::Interval(t) | Limit::Pages(t) | Limit::Capacity(t),
            ) => at = at.max(t),
            None => {}
        }
        Ok((at > now).then(|| self.wait_progress(now, at)))
    }

    pub(super) fn wait_progress(&self, now: u64, at: u64) -> Progress {
        if self.limit.is_none() && self.jitter_until <= now && self.window.is_none() {
            Progress::Current
        } else {
            Progress::Wait(at)
        }
    }

    pub(super) fn refused(&mut self, limit: Limit) {
        self.limit = Some(limit);
        self.budget = None;
    }

    pub(super) fn sent(&mut self, db: &Connection, now: u64, cost: u64, expiry: bool) -> Result<()> {
        if !expiry {
            self.last = now;
        }
        if let Some((_, rows)) = &mut self.budget {
            *rows = rows.saturating_sub(cost);
        }
        self.save(db)
    }
}

pub(super) fn idle(db: &Connection, now: u64) -> Result<bool> {
    let (reservation, times, blocked): (Option<Vec<u8>>, Vec<u8>, bool) = db.query_row(
        "SELECT reservation,times,stale OR daily IS NOT NULL OR retry>0 FROM sync_pace WHERE slot=1",
        [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    ).optional()?.unwrap_or((None, vec![0x80], false));
    if blocked || unpack::<Vec<u64>>(&times)?.last().is_none_or(|at| midnight(*at) != midnight(now)) {
        return Ok(false);
    }
    if let Some(raw) = reservation {
        let signed = decode(&raw, LOG_LIMIT)?;
        if natural(&tuple::<6>(&tuple::<2>(&signed)?[0])?[5])? > now {
            return Ok(false);
        }
    }
    Ok(Pace::load(db)?.is_none_or(|p| {
        p.window.is_none() && p.limit.is_none() && p.jitter_until <= now
            && p.budget.is_some_and(|(at, _)| midnight(at) == midnight(now))
    }))
}

#[test]
fn quiet_receives_wait_for_scheduling_work() -> Result<()> {
    let db = Connection::open_in_memory()?;
    schema(&db)?;
    let now = 100_000;
    db.execute("INSERT INTO sync_pace(slot,retry,times) VALUES(1,0,?1)", [pack(&[now])?])?;
    let mut pace = Pace { budget: Some((now, 100)), ..Pace::default() };
    pace.save(&db)?;
    assert!(idle(&db, now)?);
    pace.window = Some(([3; 16], now, now));
    pace.save(&db)?;
    assert!(!idle(&db, now)?);
    pace.window = None;
    pace.limit = Some(Limit::Interval(now + 1));
    pace.save(&db)?;
    assert!(!idle(&db, now)?);
    pace.limit = None;
    pace.jitter_until = now + 1;
    pace.save(&db)?;
    assert!(!idle(&db, now)?);
    assert!(idle(&db, now + 1)?);
    pace.budget = Some((now - 86400, 100));
    pace.save(&db)?;
    assert!(!idle(&db, now + 1)?);
    pace.budget = None;
    pace.save(&db)?;
    assert!(!idle(&db, now + 1)?);
    Ok(())
}
