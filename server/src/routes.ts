import type { Relay } from "./relay";
import {
  HttpError, base64url, controlBytes, decimal, hash, id, logBytes, now, requireThat, validSignature,
  type Bytes,
} from "./wire";

export interface Env {
  RELAY: DurableObjectNamespace<Relay>;
  SOURCE_LIMIT: RateLimit;
  GROUP_LIMIT: RateLimit;
  DEPLOYMENT_GENERATION: string;
  ORIGIN: string;
  OPERATOR_PUBLIC_KEY: string;
  METRICS?: string;
}

export type Route =
  | { kind: "time"; target: string }
  | { kind: "create"; target: string }
  | { kind: "recovery"; target: string; locator: Bytes }
  | { kind: "bootstrap"; target: string; group: Bytes; after: bigint }
  | { kind: "append"; target: string; group: Bytes; epoch: bigint; name: Bytes }
  | { kind: "blob"; target: string; group: Bytes; epoch: bigint; name: Bytes }
  | { kind: "manifest"; target: string; group: Bytes; epoch: bigint; name: Bytes }
  | { kind: "heads"; target: string; group: Bytes; epoch: bigint }
  | { kind: "stream"; target: string; group: Bytes; epoch: bigint; device: Bytes; after: bigint; limit: bigint };

export function bodyLimit(route: Route): number {
  return route.kind === "create" ? controlBytes : route.kind === "append" ? logBytes + 512 : 0;
}

export function route(request: Request, origin: string): Route {
  const url = new URL(request.url);
  requireThat(url.origin === origin && request.url === origin + url.pathname + url.search, 404);
  const target = url.pathname + url.search;
  const method = request.method;
  if (method === "GET" && target === "/v1/time") return { kind: "time", target };
  if (method === "POST" && target === "/v1/groups") return { kind: "create", target };
  if (target.startsWith("/v1/recovery/")) {
    const lookup = /^\/v1\/recovery\/([A-Za-z0-9_-]+)$/.exec(target);
    requireThat(method === "GET" && lookup, 401);
    return { kind: "recovery", target, locator: id(lookup[1], 32, 401) };
  }

  const scope = /^\/v1\/groups\/([A-Za-z0-9_-]+)\/(bootstrap|epochs\/([^/]+)\/(blobs|snapshots)(?:\/([A-Za-z0-9_-]+))?)$/.exec(url.pathname);
  requireThat(scope, 404);
  const group = id(scope[1], 16, 404);
  if (scope[2] === "bootstrap") {
    const cursor = /^\?after=([^&]+)$/.exec(url.search);
    requireThat(method === "GET" && cursor, 404);
    return { kind: "bootstrap", target, group, after: decimal(cursor[1], 0n) };
  }

  const epoch = decimal(scope[3], 1n);
  if (scope[5]) {
    const name = id(scope[5], 32, 404);
    requireThat(!url.search, 404);
    if (method === "GET") return { kind: scope[4] === "blobs" ? "blob" : "manifest", target, group, epoch, name };
    requireThat(method === "PUT" && scope[4] === "blobs", 404);
    return { kind: "append", target, group, epoch, name };
  }
  requireThat(method === "GET" && scope[4] === "blobs", 404);
  if (!url.search) return { kind: "heads", target, group, epoch };
  const list = /^\?device=([A-Za-z0-9_-]+)&after=([^&]+)&limit=([^&]+)$/.exec(url.search);
  requireThat(list);
  const limit = decimal(list[3], 1n);
  requireThat(limit <= 32n);
  return {
    kind: "stream", target, group, epoch, limit,
    device: id(list[1], 32), after: decimal(list[2], 0n),
  };
}

export interface Proof {
  device: Bytes;
  nonce: Bytes;
  timestamp: bigint;
  signature: Bytes;
  epochProof: Bytes | null;
}

export function fresh(timestamp: bigint) {
  const current = now();
  requireThat(timestamp + 120n >= current && timestamp <= current + 120n, 401);
}

export function recoveryReadProof(request: Request) {
  const header = (name: string) => request.headers.get(name) ?? "";
  const timestamp = decimal(header("Ararat-Auth-Time"), 0n, 401);
  fresh(timestamp);
  return {
    timestamp,
    nonce: id(header("Ararat-Auth-Nonce"), 16, 401),
    signature: id(header("Ararat-Auth-Recovery-Read-Proof"), 64, 401),
  };
}

export function proof(request: Request, needsEpoch: boolean): Proof {
  const header = (name: string) => request.headers.get(name) ?? "";
  const timestamp = decimal(header("Ararat-Auth-Time"), 0n, 401);
  fresh(timestamp);
  requireThat(needsEpoch === request.headers.has("Ararat-Auth-Epoch-Proof"), 401);
  return {
    timestamp,
    device: id(header("Ararat-Auth-Device"), 32, 401),
    nonce: id(header("Ararat-Auth-Nonce"), 16, 401),
    signature: id(header("Ararat-Auth-Device-Proof"), 64, 401),
    epochProof: needsEpoch ? id(header("Ararat-Auth-Epoch-Proof"), 64, 401) : null,
  };
}

export async function authenticate(
  request: Request, origin: string, route: Route, proof: Proof, body: Bytes, key: Bytes, epochKey: Bytes | null,
) {
  const digest = await hash(body);
  const scope = [
    request.method, origin, route.target, proof.device,
    "epoch" in route ? route.epoch : null, proof.timestamp, proof.nonce, digest,
  ];
  requireThat(await validSignature(key, ["ararat-sync/v1/request", "device", ...scope], proof.signature), 401);
  if (proof.epochProof) {
    requireThat(epochKey && await validSignature(epochKey, ["ararat-sync/v1/request", "epoch-read", ...scope], proof.epochProof), 401);
  }
  fresh(proof.timestamp);
}

export function deployment(env: Env) {
  const generation = id(env.DEPLOYMENT_GENERATION, 16);
  const url = new URL(env.ORIGIN);
  requireThat(url.origin === env.ORIGIN &&
    (url.protocol === "https:" || (url.protocol === "http:" && url.hostname === "127.0.0.1")), 500);
  const operator = id(env.OPERATOR_PUBLIC_KEY, 32);
  return { generation, operator, origin: url.origin, key: base64url(generation) };
}
