use super::*;

impl StatePin {
    fn manifest_hash(&self, revision: u64) -> Result<Digest> {
        if revision == self.manifest()?.revision {
            return Ok(self.hash());
        }
        self.ancestors
            .get(&revision)
            .copied()
            .ok_or_else(|| invalid("Missing verified manifest"))
    }

    pub(super) fn collect(&mut self, boundary: &Value) -> Result<()> {
        let [floor, signed] = tuple(boundary)?;
        let floor = natural(floor)?;
        let head = self.manifest()?;
        let first = self
            .ancestors
            .keys()
            .next()
            .copied()
            .unwrap_or(head.revision);
        if floor < self.floor || floor > head.revision {
            return Err(invalid("Collection boundary outside verified range"));
        }
        if floor < first {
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
                return Err(invalid("Collection passed pending operations").into());
            }
            let old = self.image.pin.floor;
            self.image.pin.collect(boundary)?;
            if self.image.pin.floor != old {
                self.persist(Change::Evidence)?;
            }
            if !body.is_null() {
                let [highest, _, _] = tuple(row)?;
                let [value, signature] = tuple(highest)?;
                let [scope, incarnation, revision, hash, time] = tuple(value)?;
                let pin = &self.image.pin;
                if natural(revision)? != self.image.ack_limit
                    || fixed::<32>(hash)? != pin.manifest_hash(self.image.ack_limit)?
                {
                    return Err(invalid("Unexpected ACK receipt").into());
                }
                natural(time)?;
                let (key, local) = pin.member(pin.stored.local)?;
                if fixed::<16>(incarnation)? != local
                    || tuple::<6>(scope)?[..3] != tuple::<6>(&pin.manifest()?.scope)?[..3]
                {
                    return Err(invalid("Unexpected ACK receipt").into());
                }
                crypto::verify(
                    &key,
                    &crypto::item::statement("ack", value),
                    &fixed(signature)?,
                )?;
                return Ok(());
            }
            if self.anchor.is_none() || self.pins.read()? != self.anchor {
                return Err(invalid("Stale writer").into());
            }
            let pin = &self.image.pin;
            let through = self.image.ack_limit;
            let (_, incarnation) = pin.member(pin.stored.local)?;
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
        }
    }
}
