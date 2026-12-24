#[path = "sync_support/http_origin.rs"]
mod http_origin;
use http_origin::loopback;
mod sync_support;

use std::{
    io::Write,
    process::{Command, Stdio},
    sync::Arc,
};

use ararat_core::{
    storage::{Store, StoreError},
    sync::{
        crypto::{Epoch, digest, public_key, sign, verify},
        membership::{
            AdmissionTarget, DeviceKeys, EpochSecrets, Proposal,
            RecoverySelection,
        },
        pairing::{Joiner, Sponsor},
        transport::{Client as SyncClient, Request, Response, Transport},
        wire::*,
    },
};
use zeroize::Zeroizing;

use sync_support::*;

const OPERATOR: [u8; 32] = [66; 32];
const RECOVERY: [u8; 32] = [47; 32];
const STAGING_ORIGIN: &str = "https://ararat-sync-staging.invalid";

const REHEARSAL: &str = "https://ararat-sync-rehearsal.invalid";

fn rehearsal_origin() -> &'static str {
    match std::env::var("ARARAT_SYNC_SCENARIO").as_deref() {
        Ok("rehearsal-local") => loopback(),
        Ok("rehearsal") => REHEARSAL,
        _ => panic!("Use scripts/rehearsal.mjs"),
    }
}

fn rehearsal_generation() -> [u8; 16] {
    unhex(&std::env::var("REHEARSAL_HEX").unwrap()).unwrap()
}

struct CurlTransport<'a>(&'a str);

impl Transport for CurlTransport<'_> {
    fn execute(&self, request: Request) -> Result<Response, StoreError> {
        let route = request.url.strip_prefix(self.0).unwrap();
        let headers: Vec<_> = request
            .headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.clone()))
            .collect();
        let (status, body) = http(route, request.method.as_str(), &headers, &request.body);
        assert!(body.len() <= request.response_limit);
        Ok(Response { status, body })
    }
}

fn tuple<const N: usize>(value: &Value) -> &[Value; N] {
    value.as_array().unwrap().as_slice().try_into().unwrap()
}

fn base64url(input: &[u8]) -> String {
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

fn http(route: &str, method: &str, headers: &[(&str, String)], body: &[u8]) -> (u16, Vec<u8>) {
    let origin = if std::env::var("ARARAT_SYNC_SCENARIO").as_deref() == Ok("staging") {
        "http://127.0.0.1:8787"
    } else {
        loopback()
    };
    http_at(origin, route, method, headers, body)
}

fn http_at(origin: &str, route: &str, method: &str, headers: &[(&str, String)], body: &[u8]) -> (u16, Vec<u8>) {
    assert!(route.starts_with('/'));
    let mut command = Command::new("curl");
    let rehearsal = matches!(std::env::var("ARARAT_SYNC_SCENARIO").as_deref(), Ok("rehearsal" | "rehearsal-local"));
    let mut parts = route.split('?').next().unwrap().rsplit('/');
    let last = parts.next().unwrap();
    let kind = if last.len() >= 22 { parts.next().unwrap_or("unknown") } else { last };
    let timestamp = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
    command.args([
        "--disable",
        "--silent",
        "--show-error",
        "--noproxy",
        "*",
        "--proto",
        "=http",
        "--max-time",
        "10",
        "--request",
        method,
        "--write-out",
        if rehearsal { "\n%header{cf-ray}\n%{http_code}" } else { "%{http_code}" },
        "--url",
        &format!("{origin}{route}"),
    ]);
    for (key, value) in headers {
        command.args(["--header", &format!("{key}: {value}")]);
    }
    if method != "GET" {
        command.args([
            "--header",
            "Content-Type: application/cbor",
            "--data-binary",
            "@-",
        ]);
    }
    let mut process = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let sent = process.stdin.take().unwrap().write_all(body);
    let mut output = process.wait_with_output().unwrap();
    if !output.status.success() || sent.is_err() {
        let reason = String::from_utf8_lossy(&output.stderr);
        eprintln!("unix_ms={} {method} {kind} connection={} reason={reason:?} write={sent:?}", timestamp(), output.status);
        assert!(rehearsal, "curl failed");
        return (0, Vec::new());
    }
    let status = output.stdout.split_off(output.stdout.len() - 3);
    if rehearsal {
        assert_eq!(output.stdout.pop(), Some(b'\n'));
        let at = output.stdout.iter().rposition(|&b| b == b'\n').unwrap();
        let ray = output.stdout.split_off(at);
        if status[0] == b'5' || status == b"408" {
            eprintln!("unix_ms={} {method} {kind} HTTP {} cf-ray={:?} body_hex={}",
                timestamp(), String::from_utf8_lossy(&status), String::from_utf8_lossy(&ray[1..]), hex(&output.stdout));
        }
    }
    (
        std::str::from_utf8(&status).unwrap().parse().unwrap(),
        output.stdout,
    )
}

#[track_caller]
fn successful(response: (u16, Vec<u8>)) -> Vec<u8> {
    assert_eq!(response.0, 200, "relay error {}", hex(&response.1));
    response.1
}

#[test]
fn strict_signature_acceptance_matches_the_worker_cases() {
    let key = public_key(&A);
    let signature = sign(&A, &uint(3));
    assert!(verify(&key, &uint(3), &signature).is_ok());
    assert!(verify(&key, &uint(4), &signature).is_err());
    let mut weak = [0; 32];
    weak[0] = 1;
    assert!(verify(&weak, &uint(3), &signature).is_err());
    let mut weak_r = signature;
    weak_r[..32].copy_from_slice(&weak);
    assert!(verify(&key, &uint(3), &weak_r).is_err());
    let mut bad_s = signature;
    bad_s[32..].fill(255);
    assert!(verify(&key, &uint(3), &bad_s).is_err());
}

#[path = "sync_http/state.rs"]
mod state;
#[path = "sync_http/measure.rs"]
mod measure;
