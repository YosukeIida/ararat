use super::*;

impl StatePin {
    pub(super) fn manifest_hash(&self, revision: u64) -> Result<Digest> {
        self.verified_manifest_hash(revision)?.ok_or_else(|| invalid("Missing verified manifest"))
    }

    pub(super) fn verified_manifest_hash(&self, revision: u64) -> Result<Option<Digest>> {
        if revision == self.manifest()?.revision {
            return Ok(Some(self.hash()));
        }
        Ok(self.ancestors.get(&revision).copied())
    }

    pub(super) fn collect(&mut self, boundary: &Value) -> Result<()> {
        let [floor, signed] = tuple(boundary)?;
        let floor = natural(floor)?;
        if floor < self.floor {
            return Ok(());
        }
        let head = self.manifest()?;
        let first = self
            .ancestors
            .keys()
            .next()
            .copied()
            .unwrap_or(head.revision);
        if floor > head.revision {
            return Err(invalid("Collection boundary outside verified range"));
        }
        if floor < first {
            let fields = tuple::<7>(&tuple::<2>(signed)?[0])?;
            if natural(&fields[1])? != floor
                || tuple::<6>(&fields[0])?[..3] != tuple::<6>(&head.scope)?[..3]
            {
                return Err(invalid("Wrong collection boundary"));
            }
            self.floor = floor;
            return Ok(());
        }
        if hash_value("manifest", signed) != self.manifest_hash(floor)? {
            return Err(invalid("Collection boundary conflicts with pin"));
        }
        self.floor = floor;
        self.ancestors.retain(|revision, _| *revision >= floor);
        self.own.retain(|_, (revision, _)| *revision > floor);
        Ok(())
    }
}

impl Replica<'_> {
    fn check_ack(&self, pin: &StatePin, ack: &Value) -> Result<(u64, u64)> {
        let [value, signature] = tuple(ack)?;
        let [scope, incarnation, revision, hash, time] = tuple(value)?;
        let current = pin.member(pin.stored.local)?;
        let inc = fixed::<16>(incarnation)?;
        let (key, local) = self.image.inherited_ack.iter().copied()
            .find(|(_, prior)| *prior == inc).unwrap_or(current);
        let revision = natural(revision)?;
        if revision > self.image.ack_limit
            || inc != local
            || tuple::<6>(scope)?[..3] != tuple::<6>(&pin.manifest()?.scope)?[..3]
            || (revision >= pin.floor && pin.manifest_hash(revision)? != fixed::<32>(hash)?)
        {
            return Err(invalid("Unexpected ACK receipt"));
        }
        crypto::verify(
            &key,
            &crypto::item::statement("ack", value),
            &fixed(signature)?,
        )?;
        Ok((revision, natural(time)?))
    }
    pub(super) fn check_receipt(&self, pin: &StatePin, row: &Value, posted: bool) -> Result<(Digest, u64)> {
        let [highest, report, accepted] = tuple(row)?;
        let (position, _) = self.check_ack(pin, highest)?;
        if posted && position != self.image.ack_limit {
            return Err(invalid("Unexpected ACK receipt"));
        }
        let (reported, time) = self.check_ack(pin, report)?;
        let accepted = natural(accepted)?;
        if reported > position || accepted > time || time - accepted > 120 {
            return Err(invalid("Invalid accepted contact"));
        }
        Ok((digest(&encode(report)), accepted))
    }
    pub(super) fn receipt_time(&mut self, row: &Value, posted: bool) -> Result<()> {
        if row.is_null() && !posted {
            return Ok(());
        }
        self.inspect_copy_ack(row)?;
        let (hash, accepted) = self.check_receipt(&self.image.pin, row, posted)?;
        let contacts = &mut self.image.contact;
        if let Some((id, sample)) = &contacts.pending
            && *id == hash
        {
            if contacts
                .confirmed
                .as_ref()
                .is_none_or(|(prior, _)| accepted > *prior)
            {
                contacts.confirmed = Some((accepted, sample.clone()));
            }
            contacts.pending = None;
            self.save()?;
        }
        Ok(())
    }
    pub(super) fn acknowledge(&mut self, s: &Session<'_>) -> AckResult {
        let contact = s.client.request_time(s.seconds)?;
        let mut body = Value::Null;
        loop {
            let value = match s.post(self.db, "ack", encode(&body))? {
                Reply::Wait(t) => return Err(AckError::Wait(t)),
                Reply::Conflict => return Err(AckError::Conflict),
                Reply::Data(v) => v,
            };
            let [row, boundary] = tuple(&value)?;
            if natural(&tuple::<2>(boundary)?[0])? > self.image.ack_limit {
                self.inspect_copy_ack(row)?;
            }
            let old = self.image.pin.floor;
            self.image.pin.collect(boundary)?;
            let floor = self.image.pin.floor;
            if old != floor || self.image.ack_limit < floor {
                self.image.ack_limit = self.image.ack_limit.max(floor);
                if floor == self.image.revision()? {
                    self.image.contact.blocked_since = None;
                }
                self.persist(Change::Evidence)?
            }
            self.receipt_time(row, !body.is_null())?;
            self.checked_copy = true;
            if !body.is_null() {
                return Ok(());
            }
            if self.anchor.is_none() || self.pins.read()? != self.anchor {
                return Err(invalid("Stale writer").into());
            }
            let pin = &self.image.pin;
            let through = self.image.ack_limit;
            let (_, incarnation) = pin.member(pin.stored.local)?;
            #[cfg(any(test, feature = "test-counts"))]
            {
                let (_, stored, _): (Digest, crate::sync::pins::StoredPin, Option<Value>) =
                    unpack(self.anchor.as_deref().unwrap())?;
                assert_eq!(stored.signed, pin.stored.signed);
                assert_eq!(stored.local, pin.stored.local);
                assert!(through <= pin.manifest()?.revision);
            }
            body = signed(
                "ack",
                &s.client.signing,
                array([
                    pin.manifest()?.scope,
                    bytes(incarnation),
                    uint(through),
                    bytes(pin.manifest_hash(through)?),
                    uint(contact),
                ]),
            );
            if let Some(sample) = self.image.contact.installed.clone() {
                self.image.contact.pending = Some((digest(&encode(&body)), sample));
                self.save()?;
            }
        }
    }
}
