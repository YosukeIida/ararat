use ararat_core::{
    storage::StoreError,
    sync::{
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
