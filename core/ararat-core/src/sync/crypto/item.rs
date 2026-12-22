use super::*;

pub const ITEM_LIMIT: usize = LOG_LIMIT - 4096;

pub fn hash_value(domain: &str, value: &Value) -> Digest {
    digest(&encode(&statement(domain, value)))
}

pub(in crate::sync) fn statement(domain: &str, value: &Value) -> Value {
    array([text(&format!("ararat-sync/v2/{domain}")), value.clone()])
}

pub struct ItemKeys {
    group: Group,
    epoch: u64,
    names: Zeroizing<Digest>,
    content: Zeroizing<Digest>,
}

pub struct ItemHeader {
    pub author: Device,
    pub operation: Group,
    pub id: Digest,
    pub generation: Group,
    pub version: Group,
    pub deleted: bool,
}

pub fn descriptor(generation: Group, version: Group, content: Digest, deleted: bool) -> Value {
    array([
        bytes(generation),
        bytes(version),
        bytes(content),
        Value::Bool(deleted),
    ])
}

impl ItemHeader {
    pub fn descriptor(&self, row: &Value) -> Value {
        descriptor(
            self.generation,
            self.version,
            hash_value("row", row),
            self.deleted,
        )
    }

    pub(in crate::sync) fn sized_row(&self, keys: &ItemKeys, padded: usize) -> Value {
        array([
            array([
                self.aad(keys),
                bytes([0; 24]),
                Value::Bytes(vec![0; padded + 16]),
            ]),
            bytes([0; 64]),
        ])
    }

    fn aad(&self, keys: &ItemKeys) -> Value {
        array([
            uint(2),
            bytes(keys.group),
            uint(keys.epoch),
            bytes(self.author),
            bytes(self.operation),
            bytes(self.id),
            bytes(self.generation),
            bytes(self.version),
            Value::Bool(self.deleted),
        ])
    }
}

impl ItemKeys {
    pub fn new(secret: &Digest, group: Group, epoch: u64) -> Self {
        let key = |purpose| {
            derive(
                secret,
                b"ararat-sync/v2/epoch",
                array([text(purpose), bytes(group), uint(epoch)]),
            )
        };
        Self {
            group,
            epoch,
            names: key("name"),
            content: key("content"),
        }
    }

    pub fn name(&self, family: &str, id: &str) -> Digest {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&*self.names).expect("32-byte key");
        mac.update(&encode(&array([text(family), text(id)])));
        mac.finalize().into_bytes().into()
    }

    fn validate(&self, key: &Device, header: &ItemHeader, plain: &Value) -> Result<()> {
        let [family, id, body] = tuple(plain)?;
        let (family, id) = (string(family)?, string(id)?);
        if family.is_empty()
            || id.is_empty()
            || self.name(family, id) != header.id
            || digest(key) != header.author
            || self.epoch == 0
        {
            return Err(invalid("Invalid item identity"));
        }
        if header.deleted {
            let [generation, frontier] = tuple(body)?;
            if fixed::<16>(generation)? != header.generation {
                return Err(invalid("Wrong deletion generation"));
            }
            let dots = list(frontier)?;
            if dots.is_empty() {
                return Err(invalid("Missing deletion frontier"));
            }
            let mut last = None;
            for dot in dots {
                let [epoch, device, seq] = tuple(dot)?;
                let dot = (natural(epoch)?, fixed::<32>(device)?, natural(seq)?);
                if dot.0 > self.epoch || last >= Some(dot) {
                    return Err(invalid("Invalid deletion frontier"));
                }
                last = Some(dot);
            }
        }
        Ok(())
    }

    pub fn seal(&self, seed: &Digest, header: &ItemHeader, plain: &Value) -> Result<Value> {
        self.seal_with_nonce(seed, header, plain, random()?)
    }

    pub(super) fn seal_with_nonce(
        &self,
        seed: &Digest,
        header: &ItemHeader,
        plain: &Value,
        nonce: [u8; 24],
    ) -> Result<Value> {
        self.validate(&public_key(seed), header, plain)?;
        let aad = header.aad(self);
        let payload = Zeroizing::new(encode(plain));
        decode(&payload, ITEM_LIMIT)?;
        let sealed = encrypt(
            &self.content,
            &nonce,
            &pad(&payload, ITEM_LIMIT)?,
            &encode(&aad),
        )?;
        let body = array([aad, bytes(nonce), Value::Bytes(sealed)]);
        let sig = sign(
            seed,
            &statement("item", &bytes(hash_value("ciphertext", &body))),
        );
        let row = array([body, bytes(sig)]);
        if encode(&row).len() > ITEM_LIMIT {
            return Err(invalid("Item too large"));
        }
        Ok(row)
    }

    pub fn open(&self, key: &Device, header: &ItemHeader, row: &Value) -> Result<Value> {
        let [body, sig] = tuple(row)?;
        let [aad, nonce, sealed] = tuple(body)?;
        if *aad != header.aad(self) || encode(row).len() > ITEM_LIMIT {
            return Err(invalid("Unexpected item header or size"));
        }
        verify(
            key,
            &statement("item", &bytes(hash_value("ciphertext", body))),
            &fixed(sig)?,
        )?;
        let padded = decrypt(&self.content, &fixed(nonce)?, binary(sealed)?, &encode(aad))?;
        let plain = decode(unpad(&padded)?, ITEM_LIMIT)?;
        self.validate(key, header, &plain)?;
        Ok(plain)
    }
}
