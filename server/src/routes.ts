import type { Relay } from "./relay";
import {
  base64url, chunkBytes, controlBytes, decimal, hash, id, logBytes, now, requireThat, validSignature,
  type Bytes,
} from "./wire";

export interface Env {
  RELAY: DurableObjectNamespace<Relay>;
  SOURCE_LIMIT: RateLimit;
  GROUP_LIMIT: RateLimit;
  DEPLOYMENT_GENERATION: string;
  ORIGIN: string;
  OPERATOR_PUBLIC_KEY: string;
  SERVING: string;
  RETIREMENT_NOTICES: string;
  METRICS?: string;
}

type Target = { target: string };
type Group = Target & { group: Bytes };
type Epoch = Group & { epoch: bigint };
export type Route =
  | (Target & { kind: "time" | "create" })
  | (Target & { kind: "recovery" | "prepare" | "recover"; locator: Bytes })
  | (Group & { kind: "retired" | "freeze" | "upload" | "renew" | "abort" | "switch" })
  | (Target & { kind: "pair"; pair: Bytes })
  | (Group & { kind: "pair-create"; pair: Bytes })
  | (Group & { kind: "bootstrap"; after: bigint })
  | (Group & { kind: "membership" | "stage" | "checkpoint" | "lease" })
  | (Group & { kind: "chunk"; stage: Bytes; index: number })
  | (Epoch & { kind: "slot" | "commit" | "release" | "page" | "state-ack" | "base" })
  | (Epoch & { kind: "append" | "blob" | "manifest"; name: Bytes })
  | (Epoch & { kind: "heads" | "ack" | "limits" | "claim" | "claims" })
  | (Epoch & { kind: "bulk"; names: Bytes[] })
  | (Epoch & { kind: "log-range" | "proof-range"; device: Bytes; after: bigint; through: bigint; chain: Bytes })
  | (Epoch & { kind: "stream" | "proofs"; device: Bytes; after: bigint; limit: bigint });

export function bodyLimit(route: Route): number {
  switch (route.kind) {
    case "state-ack": case "page": case "slot": case "release": return 512;
    case "base": case "freeze": case "renew": case "abort": return 256;
    case "upload": return chunkBytes + 64;
    case "switch": case "commit": return logBytes;
    case "append": return logBytes + 512;
    case "chunk": return chunkBytes + 512;
    case "membership": case "recover": case "checkpoint": return 128 * 1024;
    case "create": return controlBytes;
    case "pair": return 4608;
    case "lease": case "stage": case "prepare": case "pair-create": case "ack": case "claim": return 256;
    default: return 0;
  }
}

export function route(request: Request, origin: string): Route {
  const url = new URL(request.url);
  requireThat(url.origin === origin && request.url === origin + url.pathname + url.search, 404);
  const target = url.pathname + url.search;
  const method = request.method;
  if (method === "GET" && target === "/v1/time") return { kind: "time", target };
  const rotation = /^\/v2\/groups\/([A-Za-z0-9_-]+)\/(freeze|upload|renew|abort|switch)$/.exec(target);
  if (rotation && method === "POST") {
    const kind = rotation[2];
    requireThat(kind === "freeze" || kind === "upload" || kind === "renew" || kind === "abort" || kind === "switch");
    return { kind, target, group: id(rotation[1], 16) };
  }
  if (method === "POST" && (target === "/v1/groups" || target === "/v2/groups")) return { kind: "create", target };
  if (/^\/v[12]\/recovery\//.test(target)) {
    const lookup = /^\/v[12]\/recovery\/([A-Za-z0-9_-]+)(?:\/(prepare|devices))?$/.exec(target);
    requireThat(lookup && method === (lookup[2] ? "POST" : "GET"), 401);
    return {
      kind: lookup[2] === "prepare" ? "prepare" : lookup[2] ? "recover" : "recovery",
      target, locator: id(lookup[1], 32, 401),
    };
  }
  const retired = /^\/v1\/retired\/([A-Za-z0-9_-]+)$/.exec(target);
  if (retired && method === "GET") return { kind: "retired", target, group: id(retired[1], 16, 404) };
  const pair = /^\/v[12]\/pair\/([A-Za-z0-9_-]+)$/.exec(target);
  if (pair && (method === "GET" || method === "POST")) return { kind: "pair", target, pair: id(pair[1], 16, 404) };

  const state = /^\/v2\/groups\/([A-Za-z0-9_-]+)\/epochs\/([0-9]+)\/(slot|commit|release|page|ack|base)$/.exec(target);
  if (state && method === "POST") {
    const kind = state[3] === "ack" ? "state-ack" : state[3];
    requireThat(kind === "slot" || kind === "commit" || kind === "release" || kind === "page" || kind === "state-ack" || kind === "base", 404);
    return { kind, target, group: id(state[1], 16, 404), epoch: decimal(state[2], 1n) };
  }
  if (target.startsWith("/v2/")) requireThat(/^\/v2\/groups\/[^/]+\/(bootstrap\?|pair\/|membership$|epochs\/[0-9]+\/limits$)/.test(target), 404);
  const groupPath = /^\/v[12]\/groups\/([A-Za-z0-9_-]+)\/(.+)$/.exec(url.pathname);
  requireThat(groupPath, 404);
  const group = id(groupPath[1], 16, 404);
  const rest = groupPath[2];
  const scope = { target, group };
  if (rest === "bootstrap") {
    const cursor = /^\?after=([^&]+)$/.exec(url.search);
    requireThat(method === "GET" && cursor, 404);
    return { ...scope, kind: "bootstrap", after: decimal(cursor[1], 0n) };
  }
  if (method === "POST" && !url.search) {
    switch (rest) {
      case "membership": return { ...scope, kind: "membership" };
      case "snapshot-stage": return { ...scope, kind: "stage" };
      case "snapshots": return { ...scope, kind: "checkpoint" };
      case "exclusive-lease": return { ...scope, kind: "lease" };
    }
    const pair = /^pair\/([A-Za-z0-9_-]+)$/.exec(rest);
    if (pair) return { ...scope, kind: "pair-create", pair: id(pair[1], 16, 404) };
  }
  const staged = /^snapshot-stage\/([A-Za-z0-9_-]+)\/([^/]+)$/.exec(rest);
  if (staged && method === "PUT" && !url.search) {
    const index = decimal(staged[2], 0n);
    requireThat(index < 900n);
    return { ...scope, kind: "chunk", stage: id(staged[1], 16, 404), index: Number(index) };
  }

  const path = /^epochs\/([^/]+)\/(blobs|snapshots|proofs|ack|limits|limit-claims|log-range|proof-range)(?:\/([A-Za-z0-9_-]+))?$/.exec(rest);
  requireThat(path, 404);
  const epoch = { ...scope, epoch: decimal(path[1], 1n) };
  if (path[3]) {
    const name = id(path[3], 32, 404);
    requireThat(!url.search && (path[2] === "blobs" || path[2] === "snapshots"), 404);
    if (method === "GET") return { ...epoch, kind: path[2] === "blobs" ? "blob" : "manifest", name };
    requireThat(method === "PUT" && path[2] === "blobs", 404);
    return { ...epoch, kind: "append", name };
  }
  if (path[2] === "log-range" || path[2] === "proof-range") {
    requireThat(method === "GET", 404);
    const range = /^\?device=([A-Za-z0-9_-]+)&after=([^&]+)&through=([^&]+)&chain=([A-Za-z0-9_-]+)$/.exec(url.search);
    requireThat(range);
    const after = decimal(range[2], 0n);
    const through = decimal(range[3], 1n);
    requireThat(after <= through);
    return { ...epoch, kind: path[2], device: id(range[1], 32), after, through, chain: id(range[4], 32) };
  }
  if (path[2] === "limit-claims" && !url.search && (method === "POST" || method === "GET")) {
    return { ...epoch, kind: method === "POST" ? "claim" : "claims" };
  }
  if (path[2] === "limits" && method === "GET" && !url.search) return { ...epoch, kind: "limits" };
  if (path[2] === "ack" && method === "POST" && !url.search) return { ...epoch, kind: "ack" };
  requireThat(method === "GET" && (path[2] === "blobs" || path[2] === "proofs"), 404);
  if (path[2] === "blobs" && !url.search) return { ...epoch, kind: "heads" };
  const bulk = path[2] === "blobs" && /^\?names=([A-Za-z0-9_,-]+)$/.exec(url.search);
  if (bulk) {
    const keys = bulk[1].split(",");
    requireThat(keys.length <= 8 && new Set(keys).size === keys.length);
    return { ...epoch, kind: "bulk", names: keys.map(key => id(key, 32)) };
  }
  const list = /^\?device=([A-Za-z0-9_-]+)&after=([^&]+)&limit=([^&]+)$/.exec(url.search);
  requireThat(list);
  const limit = decimal(list[3], 1n);
  requireThat(limit <= 32n);
  return {
    ...epoch, kind: path[2] === "proofs" ? "proofs" : "stream", limit,
    device: id(list[1], 32), after: decimal(list[2], 0n),
  };
}

export interface Proof {
  device: Bytes;
  nonce: Bytes;
  timestamp: bigint;
  signature: Bytes;
  epochProof: Bytes | null;
  recoveryProof: Bytes | null;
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

export function epochRead(target: Route): boolean {
  return ["base", "state-ack", "page", "slot", "commit", "release", "blob", "bulk", "heads", "limits", "claims", "manifest", "stream", "proofs", "log-range", "proof-range"].includes(target.kind);
}

export function proof(request: Request, target: Route): Proof {
  const header = (name: string) => request.headers.get(name) ?? "";
  const timestamp = decimal(header("Ararat-Auth-Time"), 0n, 401);
  fresh(timestamp);
  const needsEpoch = epochRead(target);
  const recovery = request.headers.has("Ararat-Auth-Recovery-Admit-Proof");
  requireThat(needsEpoch === request.headers.has("Ararat-Auth-Epoch-Proof") &&
    (!recovery || ["prepare", "recover", "lease", "stage", "chunk", "freeze", "renew", "abort", "upload", "switch"].includes(target.kind)) &&
    ((target.kind !== "prepare" && target.kind !== "recover") || recovery), 401);
  return {
    timestamp,
    device: id(header("Ararat-Auth-Device"), 32, 401),
    nonce: id(header("Ararat-Auth-Nonce"), 16, 401),
    signature: id(header("Ararat-Auth-Device-Proof"), 64, 401),
    epochProof: needsEpoch ? id(header("Ararat-Auth-Epoch-Proof"), 64, 401) : null,
    recoveryProof: recovery ? id(header("Ararat-Auth-Recovery-Admit-Proof"), 64, 401) : null,
  };
}

export function principal(target: Route, auth: Proof): Bytes {
  return "locator" in target ? target.locator : "pair" in target ? target.pair : auth.device;
}

export async function authenticate(
  request: Request, origin: string, route: Route, proof: Proof, body: Bytes,
  key: Bytes, epochKey: Bytes | null, recoveryKey: Bytes | null = null,
) {
  const domain = route.target.startsWith("/v2/") ? "ararat-sync/v2/request" : "ararat-sync/v1/request";
  const digest = await hash(body);
  const scope = [
    request.method, origin, route.target, principal(route, proof),
    "epoch" in route ? route.epoch : null, proof.timestamp, proof.nonce, digest,
  ];
  requireThat(await validSignature(key, [domain, "device", ...scope], proof.signature), 401);
  if (proof.epochProof) {
    requireThat(epochKey && await validSignature(epochKey, [domain, "epoch-read", ...scope], proof.epochProof), 401);
  }
  if (proof.recoveryProof) {
    requireThat(recoveryKey && await validSignature(recoveryKey, ["ararat-sync/v1/request", "recovery-admit", ...scope], proof.recoveryProof), 401);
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
