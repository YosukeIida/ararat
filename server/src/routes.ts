import type { Relay } from "./relay";
import {
  HttpError, base64url, chunkBytes, controlBytes, decimal, failure, hash, id, logBytes, now, requireThat, validSignature,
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
  ERRORS?: AnalyticsEngineDataset;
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
  | (Group & { kind: "membership" })
  | (Epoch & { kind: "slot" | "commit" | "release" | "page" | "state-ack" | "base" | "limits" });

export function bodyLimit(route: Route): number {
  switch (route.kind) {
    case "state-ack": case "page": case "slot": case "release": return 512;
    case "base": case "freeze": case "renew": case "abort": return 256;
    case "upload": return chunkBytes + 64;
    case "switch": case "commit": return logBytes;
    case "membership": case "recover": return 128 * 1024;
    case "create": return controlBytes;
    case "pair": return 4608;
    case "prepare": case "pair-create": return 256;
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
  if (method === "POST" && target === "/v2/groups") return { kind: "create", target };
  if (/^\/v2\/recovery\//.test(target)) {
    const lookup = /^\/v2\/recovery\/([A-Za-z0-9_-]+)(?:\/(prepare|devices))?$/.exec(target);
    requireThat(lookup && method === (lookup[2] ? "POST" : "GET"), 401);
    return {
      kind: lookup[2] === "prepare" ? "prepare" : lookup[2] ? "recover" : "recovery",
      target, locator: id(lookup[1], 32, 401),
    };
  }
  const retired = /^\/v1\/retired\/([A-Za-z0-9_-]+)$/.exec(target);
  if (retired && method === "GET") return { kind: "retired", target, group: id(retired[1], 16, 404) };
  const pair = /^\/v2\/pair\/([A-Za-z0-9_-]+)$/.exec(target);
  if (pair && (method === "GET" || method === "POST")) return { kind: "pair", target, pair: id(pair[1], 16, 404) };

  const state = /^\/v2\/groups\/([A-Za-z0-9_-]+)\/epochs\/([0-9]+)\/(slot|commit|release|page|ack|base)$/.exec(target);
  if (state && method === "POST") {
    const kind = state[3] === "ack" ? "state-ack" : state[3];
    requireThat(kind === "slot" || kind === "commit" || kind === "release" || kind === "page" || kind === "state-ack" || kind === "base", 404);
    return { kind, target, group: id(state[1], 16, 404), epoch: decimal(state[2], 1n) };
  }
  const groupPath = /^\/v2\/groups\/([A-Za-z0-9_-]+)\/(.+)$/.exec(url.pathname);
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
    if (rest === "membership") return { ...scope, kind: "membership" };
    const pair = /^pair\/([A-Za-z0-9_-]+)$/.exec(rest);
    if (pair) return { ...scope, kind: "pair-create", pair: id(pair[1], 16, 404) };
  }
  const limits = /^epochs\/([0-9]+)\/limits$/.exec(rest);
  requireThat(limits && method === "GET" && !url.search, 404);
  return { ...scope, kind: "limits", epoch: decimal(limits[1], 1n) };
}

export function requestFailure(error: unknown, request: Request, dataset?: AnalyticsEngineDataset): Response {
  if (!dataset || (error instanceof HttpError && error.status !== 500)) return failure(error);
  let target: Route;
  try {
    target = route(request, new URL(request.url).origin);
  } catch {
    return failure(error, { dataset, request });
  }
  return failure(error, { dataset, request, kind: target.kind });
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
  return "epoch" in target;
}

export function proof(request: Request, target: Route): Proof {
  const header = (name: string) => request.headers.get(name) ?? "";
  const timestamp = decimal(header("Ararat-Auth-Time"), 0n, 401);
  fresh(timestamp);
  const needsEpoch = epochRead(target);
  const recovery = request.headers.has("Ararat-Auth-Recovery-Admit-Proof");
  requireThat(needsEpoch === request.headers.has("Ararat-Auth-Epoch-Proof") &&
    (!recovery || ["prepare", "recover", "freeze", "renew", "abort", "upload", "switch"].includes(target.kind)) &&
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
  const domain = "ararat-sync/v2/request";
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
