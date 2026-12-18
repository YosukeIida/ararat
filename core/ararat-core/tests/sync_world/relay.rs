use std::{collections::BTreeMap, sync::Arc};

use ararat_core::{
    storage::StoreError,
    sync::{
        crypto::{Epoch, Sealed, digest},
        snapshot::Snapshot,
        transport::{Request, Response, Transport, base64url},
        wire::*,
    },
};

pub struct Relay {
    pub epoch: Arc<Epoch>,
    pub history: BTreeMap<String, Vec<u8>>,
    pub snapshot: Snapshot,
    pub logs: Vec<Sealed>,
}

impl Relay {
    pub fn heads(&self) -> Vec<Head> {
        let mut heads = BTreeMap::new();
        for log in &self.logs {
            let Coordinate::Log(seq) = log.header.coordinate else {
                unreachable!()
            };
            let dot = Dot {
                epoch: log.header.epoch,
                device: log.header.device,
                seq,
            };
            heads.insert(
                dot.device,
                Head {
                    dot,
                    digest: log.chain,
                },
            );
        }
        heads.into_values().collect()
    }

    pub fn append(&mut self, log: Sealed) {
        if self
            .logs
            .iter()
            .all(|known| known.header.name != log.header.name)
        {
            self.logs.push(log);
        }
    }

    pub fn stream(&self, query: &str) -> Vec<u8> {
        let mut query = query.split('&').map(|pair| pair.split_once('=').unwrap().1);
        let (device, after) = (query.next().unwrap(), query.next().unwrap());
        let after: u64 = after.parse().unwrap();
        let rows: Vec<_> = self
            .logs
            .iter()
            .filter(|log| base64url(&log.header.device) == device)
            .filter_map(|log| match log.header.coordinate {
                Coordinate::Log(seq) if seq > after => {
                    Some(array([uint(seq), bytes(log.header.name), bytes(log.chain)]))
                }
                _ => None,
            })
            .collect();
        let page = rows.iter().take(32).cloned();
        encode(&array([rows.last().unwrap().clone(), array(page)]))
    }
}

impl Transport for Relay {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        if let Some(reply) = super::bulk::execute(&request, |part| self.execute(part)) {
            return reply;
        }
        let manifest = digest(&self.snapshot.manifest);
        let tail = request.url.rsplit('/').next().unwrap();
        let body = if tail == "blobs" {
            encode(&array([
                array(self.heads().iter().map(Head::value)),
                bytes(self.epoch.roster_tip()),
                bytes(self.epoch.base()),
                bytes(manifest),
                array([]),
            ]))
        } else if let Some(page) = super::bulk::history_range(tail, &self.logs) {
            page
        } else if let Some(query) = tail.strip_prefix("blobs?") {
            self.stream(query)
        } else if let Some(query) = tail.strip_prefix("proofs?") {
            let mut args = query.split('&').map(|pair| pair.split_once('=').unwrap().1);
            let device = args.next().unwrap();
            let after: u64 = args.next().unwrap().parse().unwrap();
            let links = self
                .logs
                .iter()
                .filter(|log| {
                    base64url(&log.header.device) == device
                        && matches!(log.header.coordinate, Coordinate::Log(n) if n > after)
                })
                .take(32)
                .map(|log| {
                    let mut value = decode(&log.raw, LOG_LIMIT + 1024).unwrap();
                    let fields = value.as_array_mut().unwrap();
                    fields[2] = bytes(digest(fields[2].as_bytes().unwrap()));
                    value
                });
            encode(&array([array(links), Value::Null]))
        } else if let Some(raw) = self.history.get(tail) {
            raw.clone()
        } else if tail == base64url(&manifest) {
            self.snapshot.manifest.clone()
        } else {
            self.logs
                .iter()
                .find(|log| base64url(&log.header.name) == tail)
                .map_or_else(
                    || {
                        self.snapshot
                            .chunks
                            .iter()
                            .find(|chunk| {
                                let value = decode(chunk, CHUNK_LIMIT + 512).unwrap();
                                let header = Header::parse(&value.as_array().unwrap()[0]).unwrap();
                                base64url(&header.name) == tail
                            })
                            .unwrap_or_else(|| panic!("missing {}", request.url))
                            .clone()
                    },
                    |log| log.raw.clone(),
                )
        };
        Ok(Response { status: 200, body })
    }
}
