use zeroize::Zeroizing;

use super::{
    Result,
    crypto::{self, Sealed},
    invalid,
    wire::*,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Put => "PUT",
        }
    }
}

pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub response_limit: usize,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub trait Transport {
    fn execute(&self, request: Request) -> Result<Response>;
}

#[derive(Debug, Clone)]
pub struct Target {
    pub heads: Vec<Head>,
    pub roster: Digest,
    pub base: Digest,
    pub checkpoint: Digest,
}

pub struct Bootstrap {
    pub epoch: u64,
    pub tip: Digest,
    pub revisions: Vec<Vec<u8>>,
    pub handoff: Option<Vec<u8>>,
}

pub struct Client<'a> {
    transport: &'a dyn Transport,
    origin: String,
    group: Group,
    generation: Group,
    signing: Zeroizing<[u8; 32]>,
    relay_clock: Option<&'a dyn Fn() -> Result<u64>>,
}

pub(super) struct Auth<'a> {
    pub seconds: u64,
    pub epoch: Option<u64>,
    pub read_key: Option<&'a [u8; 32]>,
}

impl<'a> Client<'a> {
    pub fn new(
        transport: &'a dyn Transport,
        origin: &str,
        group: Group,
        generation: Group,
        signing: Zeroizing<[u8; 32]>,
    ) -> Result<Self> {
        let url = url::Url::parse(origin).map_err(|_| invalid("Invalid relay origin"))?;
        if url.origin().ascii_serialization() != origin
            || !(url.scheme() == "https"
                || url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
        {
            return Err(invalid("Sync requires a pinned HTTPS or loopback origin"));
        }
        Ok(Self {
            transport,
            origin: origin.into(),
            group,
            generation,
            signing,
            relay_clock: None,
        })
    }

    pub fn with_relay_clock(mut self, clock: &'a dyn Fn() -> Result<u64>) -> Self {
        self.relay_clock = Some(clock);
        self
    }

    fn group_route(&self) -> String {
        format!("/v1/groups/{}", base64url(&self.group))
    }
    fn epoch_route(&self, epoch: u64) -> String {
        format!("{}/epochs/{epoch}", self.group_route())
    }

    pub fn time(&self) -> Result<u64> {
        let response = self.execute(Method::Get, "/v1/time", Vec::new(), 64, None)?;
        let value = decode(&response, 64)?;
        let [seconds, generation] = tuple(&value)?;
        if fixed::<16>(generation)? != self.generation {
            return Err(invalid("Relay generation changed"));
        }
        number(seconds)
    }

    pub fn bootstrap(&self, seconds: u64, operator: &Device) -> Result<Bootstrap> {
        let mut revisions = Vec::new();
        let mut handoff = None;
        let mut frozen = None;
        let mut provision = None;
        loop {
            let target = format!("{}/bootstrap?after={}", self.group_route(), revisions.len());
            let raw = self.execute(
                Method::Get,
                &target,
                Vec::new(),
                LOG_LIMIT,
                Some(Auth {
                    seconds,
                    epoch: None,
                    read_key: None,
                }),
            )?;
            let value = decode(&raw, LOG_LIMIT)?;
            let [epoch, tip, entries, box_value, proof] = tuple(&value)?;
            let scope = (natural(epoch)?, fixed(tip)?);
            if frozen.is_some_and(|p| p != scope) || provision.as_ref().is_some_and(|p| p != proof)
            {
                return Err(invalid("Roster changed during bootstrap"));
            }
            frozen = Some(scope);
            provision = Some(proof.clone());
            if let Some(boxed) = (!box_value.is_null())
                .then(|| binary(box_value))
                .transpose()?
            {
                if boxed.len() > 256 || handoff.as_deref().is_some_and(|p| p != boxed) {
                    return Err(invalid("Invalid or changing bootstrap handoff"));
                }
                handoff = Some(boxed.to_vec());
            }
            let entries = list(entries)?;
            if entries.len() > 16 || revisions.len() + entries.len() > 512 {
                return Err(invalid("Bootstrap roster page exceeds limits"));
            }
            for item in entries {
                let entry = binary(item)?;
                if entry.len() > CHUNK_LIMIT {
                    return Err(invalid("Bootstrap roster entry exceeds its limit"));
                }
                revisions.push(entry.to_vec());
            }
            if revisions
                .last()
                .is_some_and(|entry| crypto::digest(entry) == scope.1)
            {
                let [origin, generation, group, genesis, signature] = tuple(proof)?;
                if string(origin)? != self.origin
                    || fixed::<16>(generation)? != self.generation
                    || fixed::<16>(group)? != self.group
                    || fixed::<32>(genesis)? != crypto::digest(&revisions[0])
                {
                    return Err(invalid("Provisioning proof does not match the bootstrap"));
                }
                crypto::verify(
                    operator,
                    &array([
                        text("ararat-sync/v1/provision"),
                        origin.clone(),
                        generation.clone(),
                        group.clone(),
                        genesis.clone(),
                    ]),
                    &fixed(signature)?,
                )?;
                return Ok(Bootstrap {
                    epoch: scope.0,
                    tip: scope.1,
                    revisions,
                    handoff,
                });
            }
            if entries.is_empty() {
                return Err(invalid("Bootstrap did not reach the advertised roster"));
            }
        }
    }

    pub fn heads(&self, epoch: u64, seconds: u64, read_key: &[u8; 32]) -> Result<Target> {
        let path = format!("{}/blobs", self.epoch_route(epoch));
        let raw = self.read(&path, epoch, seconds, read_key, 16 * 1024)?;
        let value = decode(&raw, 16 * 1024)?;
        let [streams, roster, base, checkpoint, _] = tuple(&value)?;
        let heads = heads(streams)?;
        if heads.iter().any(|head| head.dot.epoch != epoch) {
            return Err(invalid("Relay head is outside the requested epoch"));
        }
        Ok(Target {
            heads,
            roster: fixed(roster)?,
            base: fixed(base)?,
            checkpoint: fixed(checkpoint)?,
        })
    }

    pub(super) fn read(
        &self,
        target: &str,
        epoch: u64,
        seconds: u64,
        read_key: &[u8; 32],
        cap: usize,
    ) -> Result<Vec<u8>> {
        self.execute(
            Method::Get,
            target,
            Vec::new(),
            cap,
            Some(Auth {
                seconds,
                epoch: Some(epoch),
                read_key: Some(read_key),
            }),
        )
    }

    pub fn blob(
        &self,
        epoch: u64,
        name: Digest,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<u8>> {
        let path = format!("{}/blobs/{}", self.epoch_route(epoch), base64url(&name));
        self.read(&path, epoch, seconds, read_key, LOG_LIMIT + 512)
    }

    pub fn manifest(
        &self,
        epoch: u64,
        hash: Digest,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<u8>> {
        let path = format!("{}/snapshots/{}", self.epoch_route(epoch), base64url(&hash));
        self.read(&path, epoch, seconds, read_key, CHUNK_LIMIT)
    }

    pub fn stream(
        &self,
        epoch: u64,
        device: Device,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<(Head, Digest)>> {
        let path = format!(
            "{}/blobs?device={}&after={after}&limit=32",
            self.epoch_route(epoch),
            base64url(&device)
        );
        let raw = self.read(&path, epoch, seconds, read_key, 16 * 1024)?;
        let value = decode(&raw, 16 * 1024)?;
        let [terminal, entries] = tuple(&value)?;
        let [last, name, chain] = tuple(terminal)?;
        let last = number(last)?;
        if last == 0 {
            if !name.is_null() || !chain.is_null() {
                return Err(invalid("Invalid empty stream head"));
            }
        } else {
            fixed::<32>(name)?;
            fixed::<32>(chain)?;
        }
        let entries = list(entries)?;
        if entries.len() > 32 {
            return Err(invalid("Stream page exceeds its limit"));
        }
        entries
            .iter()
            .enumerate()
            .map(|(offset, value)| {
                let [seq, name, digest] = tuple(value)?;
                let seq = natural(seq)?;
                if after.checked_add(offset as u64 + 1) != Some(seq) || seq > last {
                    return Err(invalid("Stream page has a missing or reordered log"));
                }
                Ok((
                    Head {
                        dot: Dot { epoch, device, seq },
                        digest: fixed(digest)?,
                    },
                    fixed(name)?,
                ))
            })
            .collect()
    }

    pub fn detached(
        &self,
        head: Head,
        after: u64,
        seconds: u64,
        read_key: &[u8; 32],
    ) -> Result<Vec<Vec<u8>>> {
        let epoch = head.dot.epoch;
        let path = format!(
            "{}/proofs?device={}&after={after}&limit=32",
            self.epoch_route(epoch),
            base64url(&head.dot.device)
        );
        let raw = self.read(&path, epoch, seconds, read_key, 32 * 1024)?;
        let value = decode(&raw, 32 * 1024)?;
        let [links, _exclusion] = tuple(&value)?;
        let links = list(links)?;
        if links.len() > 32 {
            return Err(invalid("Proof page exceeds its limit"));
        }
        Ok(links.iter().map(encode).collect())
    }

    pub fn append(&self, sealed: &Sealed, seconds: u64) -> Result<()> {
        let path = format!(
            "{}/blobs/{}",
            self.epoch_route(sealed.header.epoch),
            base64url(&sealed.header.name)
        );
        let raw = self.execute(
            Method::Put,
            &path,
            sealed.raw.clone(),
            512,
            Some(Auth {
                seconds,
                epoch: Some(sealed.header.epoch),
                read_key: None,
            }),
        )?;
        let expected = match sealed.header.coordinate {
            Coordinate::Log(seq) => array([
                uint(sealed.header.epoch),
                bytes(sealed.header.device),
                uint(seq),
                bytes(sealed.chain),
            ]),
            _ => return Err(invalid("Only a log can be appended")),
        };
        if raw != encode(&expected) {
            return Err(invalid(
                "Relay acknowledgment does not match the sealed edit",
            ));
        }
        Ok(())
    }

    fn execute(
        &self,
        method: Method,
        target: &str,
        body: Vec<u8>,
        cap: usize,
        auth: Option<Auth<'_>>,
    ) -> Result<Vec<u8>> {
        let mut headers = Vec::new();
        if let Some(auth) = auth {
            let seconds = self.relay_clock.map_or(Ok(auth.seconds), |clock| clock())?;
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(|_| invalid("OS randomness unavailable"))?;
            let device = crypto::digest(&crypto::public_key(&self.signing));
            let raw_digest = crypto::digest(&body);
            let message = |role| {
                array([
                    text("ararat-sync/v1/request"),
                    text(role),
                    text(method.as_str()),
                    text(&self.origin),
                    text(target),
                    bytes(device),
                    auth.epoch.map_or(Value::Null, uint),
                    uint(seconds),
                    bytes(nonce),
                    bytes(raw_digest),
                ])
            };
            headers.extend([
                ("Ararat-Auth-Device".into(), base64url(&device)),
                ("Ararat-Auth-Time".into(), seconds.to_string()),
                ("Ararat-Auth-Nonce".into(), base64url(&nonce)),
                (
                    "Ararat-Auth-Device-Proof".into(),
                    base64url(&crypto::sign(&self.signing, &message("device"))),
                ),
            ]);
            if let Some(seed) = auth.read_key {
                headers.push((
                    "Ararat-Auth-Epoch-Proof".into(),
                    base64url(&crypto::sign(seed, &message("epoch-read"))),
                ));
            }
        }
        if !body.is_empty() {
            headers.push(("Content-Type".into(), "application/cbor".into()));
        }
        let response = self.transport.execute(Request {
            method,
            url: format!("{}{target}", self.origin),
            headers,
            body,
            response_limit: cap,
        })?;
        if response.body.len() > cap {
            return Err(invalid("Relay body exceeds its route limit"));
        }
        if response.status != 200 {
            return Err(invalid(&format!("Relay returned HTTP {}", response.status)));
        }
        Ok(response.body)
    }
}

pub fn base64url(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut buffer = 0_u32;
    let mut bits = 0;
    let mut encoded = String::new();
    for &byte in input {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 6 {
            bits -= 6;
            encoded.push(ALPHABET[((buffer >> bits) & 63) as usize] as char);
        }
    }
    if bits != 0 {
        encoded.push(ALPHABET[((buffer << (6 - bits)) & 63) as usize] as char);
    }
    encoded
}
