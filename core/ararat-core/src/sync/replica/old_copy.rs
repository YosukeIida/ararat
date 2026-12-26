use super::super::{catchup::continuity::verify_history, crypto::Epoch, pins::StoredPin};
use super::*;
use crate::storage::{Store, StoreError, StoreFailure};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CopyReset {
    pub revision: u64,
    pub edits: u64,
    pub pin_present: bool,
}

pub(super) struct CopyCut {
    pub review: CopyReset,
    pub pin: StatePin,
    floor: u64,
    bitmap: Vec<u8>,
    prior: Option<Vec<u8>>,
}

impl Store {
    pub fn copy_reset_inputs(&self, roster: &Roster, old: Device) -> Result<CopyReset> {
        self.with_replica_connection(|db, pins| {
            let replica = Replica::load_writer(db, pins, true, Some(&self.verified_map))?;
            if roster.lineage(replica.image.pin.stored.local, old).is_none() {
                return Err(invalid("Restored writer changed"));
            }
            replica.copy_inputs(pins.read()?.is_some())
        })
    }
}

impl Replica<'_> {
    fn copy_inputs(&self, pin_present: bool) -> Result<CopyReset> {
        Ok(CopyReset {
            revision: self.image.revision()?,
            edits: self.image.pending_except_visits() as u64,
            pin_present: pin_present && !self.image.restored_copy(self.db, self.pins)?,
        })
    }

    pub(super) fn copy_cut(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        successor: Option<Device>,
    ) -> Result<Option<CopyCut>> {
        self.read_copy_cut(client, epoch, content, successor, true)
    }

    fn read_copy_cut(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        successor: Option<Device>,
        retry: bool,
    ) -> Result<Option<CopyCut>> {
        self.set_reset_roster(epoch.roster())?;
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let page = |body| join::fetch(client, epoch.epoch(), &read, "page", body);
        let start = join::start_page(page)?;
        let (head, boundary, bitmap) = join::start_fields(&start, epoch)?;
        let [through, signed] = tuple(boundary)?;
        let floor = natural(through)?;
        let revision = self.image.revision()?;
        if floor <= revision {
            return Ok(None);
        }
        if self.image.handoff.is_some() {
            return Err(invalid("The copy has a pending rotation handoff"));
        }
        let boundary = self.reset_head(signed, false, successor)?;
        let mut pin = self.reset_head(head, true, successor)?;
        let current = pin.manifest()?;
        if pin.stored.local != digest(&crypto::public_key(&client.signing))
            || !Self::consistent_cut(&boundary.manifest()?, &current, signed, head, floor)?
            || self.head_conflicts(&self.image.pin, &boundary)?
            || self.head_conflicts(&self.image.pin, &pin)?
        {
            return Err(invalid("Conflicting replacement history"));
        }
        let prior = self.pins.read()?;
        let mut pinned = None;
        if let Some(raw) = &prior {
            let (_, saved, _): (Digest, StoredPin, Option<Value>) = unpack(raw)?;
            let anchor = StatePin::from_trusted(
                &saved.signed,
                saved.members,
                &self.image.directory,
                saved.local,
            )?;
            anchor.check_authority(epoch.roster())?;
            let after = anchor.manifest()?.revision;
            if !epoch.roster().lineage(self.image.pin.stored.local, pin.stored.local)
                .is_some_and(|chain| chain.contains(&saved.local))
            {
                return Err(invalid("Replacement conflicts with independent pin"));
            }
            if self.head_conflicts(&anchor, &pin)?
                || after <= floor && self.head_conflicts(&anchor, &boundary)?
                || after <= revision && self.image.pin.verified_manifest_hash(after)? != Some(anchor.hash())
            {
                return Err(StoreError::replacement_history_not_covered());
            }
            pin.stored.generation = saved.generation;
            pinned = (after >= floor).then(|| (after, anchor.hash()));
        }
        let from = pinned.map_or(current.revision, |p| p.0);
        let mut later = Vec::new();
        if from < current.revision && join::check_tail(from, &mut later, page)? != pin.hash() {
            return Err(StoreError::join_changed());
        }
        let mut proofs = Vec::new();
        if floor < from {
            match join::check_tail(floor, &mut proofs, page) {
                Err(e) if retry && e == StoreError::http(409) => {
                    return self.read_copy_cut(client, epoch, content, successor, false);
                }
                result => result?,
            };
            if (proofs.len() as u64) < from - floor {
                return Err(StoreError::join_changed());
            }
            proofs.truncate((from - floor) as usize);
        }
        proofs.append(&mut later);
        let mut anchor = boundary.clone();
        let mut suffix = proofs.as_slice();
        if natural(&tuple::<6>(&anchor.manifest()?.scope)?[3])? != epoch.epoch() {
            let mut end = None;
            for (i, raw) in proofs.iter().enumerate() {
                let proof = decode(raw, LOG_LIMIT)?;
                if list(&tuple::<2>(&proof)?[0])?
                    .first()
                    .and_then(Value::as_text)
                    == Some("rotation")
                {
                    end = Some(i + 1);
                }
            }
            let prefix;
            (prefix, suffix) = proofs
                .split_at(end.ok_or_else(|| invalid("Missing replacement rotation"))?);
            anchor = Self::check_rotations(
                &anchor,
                &self.image.directory,
                None,
                successor,
                epoch,
                content,
                floor,
                prefix,
                &mut BTreeMap::new(),
                |body| join::fetch(client, epoch.epoch(), &read, "base", body),
            )
            .map_err(super::transitions::replacement_error)?
            .candidate
            .pin;
        }
        verify_history(
            &mut anchor,
            suffix,
            HeadCut {
                revision: current.revision,
                hash: pin.hash(),
                floor,
            },
            epoch.roster(),
            successor,
        )
        .map_err(super::transitions::continuity_error)?;
        if let Some((revision, hash)) = pinned && anchor.verified_manifest_hash(revision)? != Some(hash) {
            return Err(StoreError::replacement_history_not_covered());
        }
        pin.ancestors.extend(anchor.ancestors);
        if pin
            .ancestors
            .first_key_value()
            .is_some_and(|(&first, _)| first.checked_sub(1) == Some(floor))
        {
            pin.ancestors.insert(floor, boundary.hash());
        }
        let review = self.copy_inputs(prior.is_some())?;
        Ok(Some(CopyCut {
            review,
            pin,
            floor,
            bitmap,
            prior,
        }))
    }

    pub(super) fn match_copy(
        &mut self,
        client: &Client<'_>,
        epoch: &Epoch,
        content: &Digest,
        cut: CopyCut,
        approved: Option<CopyReset>,
    ) -> Result<()> {
        if Some(cut.review) != approved {
            return Err(StoreError(
                "Review the edits on the replaced Mac again.".into(),
                StoreFailure::SyncReview,
            ));
        }
        let read = crypto::epoch_key(content, epoch.group(), epoch.epoch(), "relay");
        let get = |route, body| join::fetch(client, epoch.epoch(), &read, route, body);
        let state = if self.image.directory.base == epoch.base() {
            None
        } else {
            let mut base = base::Download::default();
            base.fetch(epoch.base(), &cut.bitmap, |body| get("base", body))?;
            Some(base.open(epoch.base(), epoch.group(), epoch.epoch(), content)?)
        };
        let mut pages = receive::Pages::default();
        let latest = join::download_pages(
            &mut pages,
            epoch.base(),
            cut.pin.manifest()?.revision,
            |body| get("page", body),
        )?;
        let keys = ItemKeys::new(content, epoch.group(), epoch.epoch());
        self.inherit_writer(cut.pin.stored.local)?;
        self.install_current(
            &keys,
            cut.floor,
            cut.pin,
            cut.bitmap,
            pages,
            latest,
            self.contact(client.time()?),
            state,
            Some(reset::ResetOrigin::Replacement(cut.prior)),
        )
    }
}
