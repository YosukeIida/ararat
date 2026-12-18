use ararat_core::{
    storage::StoreError,
    sync::{
        crypto::{Sealed, digest},
        transport::{Request, Response},
        wire::*,
    },
};

pub fn execute(
    request: &Request,
    get: impl Fn(Request) -> Result<Response, StoreError>,
) -> Option<Result<Response, StoreError>> {
    let (path, names) = request.url.split_once("?names=")?;
    let pairs = names
        .split(',')
        .map(|name| {
            let reply = get(Request {
                url: format!("{path}/{name}"),
                method: request.method,
                headers: request.headers.clone(),
                body: vec![],
                response_limit: LOG_LIMIT + 512,
            })?;
            let value = decode(&reply.body, LOG_LIMIT + 512)?;
            let header = Header::parse(&value.as_array().unwrap()[0])?;
            Ok(array([bytes(header.name), bytes(reply.body)]))
        })
        .collect::<Result<Vec<_>, StoreError>>();
    Some(pairs.map(|pairs| Response {
        status: 200,
        body: encode(&array(pairs)),
    }))
}

pub fn history_range(route: &str, logs: &[Sealed]) -> Option<Vec<u8>> {
    use ararat_core::sync::transport::base64url;
    let (kind, query) = route.split_once('?')?;
    let limit = match kind {
        "log-range" => 256,
        "proof-range" => 512,
        _ => return None,
    };
    let mut args = query.split('&').map(|pair| pair.split_once('=').unwrap().1);
    let device = args.next().unwrap();
    let after: u64 = args.next().unwrap().parse().unwrap();
    let end: u64 = args.next().unwrap().parse().unwrap();
    let entries = logs.iter().filter_map(|log| {
        let Coordinate::Log(n) = log.header.coordinate else {
            return None;
        };
        if base64url(&log.header.device) != device || n <= after || n > end {
            return None;
        }
        let body = if kind == "proof-range" {
            let mut value = decode(&log.raw, LOG_LIMIT + 1024).unwrap();
            let fields = value.as_array_mut().unwrap();
            fields[2] = bytes(digest(fields[2].as_bytes().unwrap()));
            encode(&value)
        } else {
            log.raw.clone()
        };
        Some(array([uint(n), bytes(body)]))
    });
    Some(encode(&array([array(entries.take(limit)), Value::Null])))
}
