import { ed25519 } from "@noble/curves/ed25519.js";
import type { Route } from "./routes";

export type Bytes = Uint8Array<ArrayBuffer>;
export type Value = null | boolean | bigint | string | Bytes | Value[];

const maxU64 = 0xffff_ffff_ffff_ffffn;
const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });
export const logBytes = 1024 * 1024;
export const chunkBytes = 256 * 1024;
export const controlBytes = 1024 * 1024;

export class HttpError extends Error {
  constructor(readonly status: number, readonly retry: bigint | null = null) {
    super(String(status));
  }
}

export function requireThat(condition: unknown, status = 400): asserts condition {
  if (!condition) throw new HttpError(status);
}

export function equal(a: Bytes, b: Bytes): boolean {
  return a.length === b.length && a.every((byte, index) => byte === b[index]);
}

export function u64key(value: bigint): Bytes {
  requireThat(value >= 0n && value <= maxU64);
  const data = new Uint8Array(8);
  new DataView(data.buffer).setBigUint64(0, value);
  return data;
}

export function encode(value: Value): Bytes {
  const parts: Bytes[] = [];
  function head(major: number, argument: bigint) {
    requireThat(argument >= 0n && argument <= maxU64);
    const tag = major << 5;
    if (argument < 24n) {
      parts.push(Uint8Array.of(tag | Number(argument)));
      return;
    }
    const width = argument <= 0xffn ? 1 : argument <= 0xffffn ? 2 : argument <= 0xffff_ffffn ? 4 : 8;
    parts.push(Uint8Array.of(tag | (24 + Math.log2(width))), u64key(argument).slice(8 - width));
  }
  function write(item: Value) {
    if (item === null || typeof item === "boolean") {
      parts.push(Uint8Array.of(item === null ? 0xf6 : item ? 0xf5 : 0xf4));
    } else if (typeof item === "bigint") {
      head(0, item);
    } else if (Array.isArray(item)) {
      head(4, BigInt(item.length));
      item.forEach(write);
    } else {
      const bytes = typeof item === "string" ? encoder.encode(item) : item;
      head(typeof item === "string" ? 3 : 2, BigInt(bytes.length));
      parts.push(bytes);
    }
  }
  write(value);
  const output = new Uint8Array(parts.reduce((size, part) => size + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    output.set(part, offset);
    offset += part.length;
  }
  return output;
}

export function decode(data: Bytes): Value {
  let offset = 0;
  function read(depth: number): Value {
    requireThat(offset < data.length && depth <= 16);
    const start = data[offset++];
    if (start === 0xf4) return false;
    if (start === 0xf5) return true;
    if (start === 0xf6) return null;
    const kind = start >> 5;
    const info = start & 31;
    requireThat((kind === 0 || (kind >= 2 && kind <= 4)) && info <= 27);
    let arg = BigInt(info);
    if (info >= 24) {
      const width = 1 << (info - 24);
      requireThat(offset + width <= data.length);
      arg = 0n;
      for (let i = 0; i < width; ++i) arg = (arg << 8n) | BigInt(data[offset++]);
      const minimum = [24n, 0x100n, 0x1_0000n, 0x1_0000_0000n][info - 24];
      requireThat(arg >= minimum);
    }
    if (kind === 0) return arg;
    requireThat(arg <= BigInt(data.length - offset));
    const length = Number(arg);
    if (kind === 4) {
      requireThat(length <= 2048);
      return Array.from({ length }, () => read(depth + 1));
    }
    const bytes = data.subarray(offset, offset += length);
    if (kind === 2) return bytes;
    try {
      return decoder.decode(bytes);
    } catch {
      throw new HttpError(400);
    }
  }
  const value = read(0);
  requireThat(offset === data.length);
  return value;
}

export function tuple(value: Value, length: number): Value[] {
  requireThat(Array.isArray(value) && value.length === length);
  return value;
}

export function binary(value: Value, length?: number): Bytes {
  requireThat(value instanceof Uint8Array && (length === undefined || value.length === length));
  return value;
}

export function uint(value: Value, minimum = 0n): bigint {
  requireThat(typeof value === "bigint" && value >= minimum);
  return value;
}

export function decimal(value: string, minimum: bigint, status = 400): bigint {
  requireThat(/^(0|[1-9][0-9]{0,19})$/.test(value), status);
  const number = BigInt(value);
  requireThat(number >= minimum && number <= maxU64, status);
  return number;
}

export function base64url(bytes: Bytes): string {
  return btoa(String.fromCharCode(...bytes)).replaceAll("+", "-").replaceAll("/", "_").replace(/=+$/, "");
}

export function id(value: string, length: number, status = 400): Bytes {
  requireThat(value.length === Math.ceil(length * 4 / 3) && /^[A-Za-z0-9_-]+$/.test(value), status);
  const bytes = Uint8Array.from(atob(value.replaceAll("-", "+").replaceAll("_", "/")), c => c.charCodeAt(0));
  requireThat(base64url(bytes) === value, status);
  return bytes;
}

export async function hash(bytes: Bytes): Promise<Bytes> {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}

export async function validSignature(key: Bytes, message: Value, signature: Bytes): Promise<boolean> {
  try {
    if (ed25519.Point.fromBytes(key, true).isSmallOrder() ||
        ed25519.Point.fromBytes(signature.subarray(0, 32)).isSmallOrder()) return false;
    const verifier = await crypto.subtle.importKey("raw", key, "Ed25519", false, ["verify"]);
    return await crypto.subtle.verify("Ed25519", verifier, signature, encode(message));
  } catch {
    return false;
  }
}

export function now(): bigint {
  return BigInt(Math.floor(Date.now() / 1000));
}

export function cbor(value: Value, status = 200): Response {
  return raw(encode(value), status);
}

export function raw(bytes: Bytes, status = 200): Response {
  return new Response(bytes, {
    status,
    headers: { "Content-Type": "application/cbor", "Cache-Control": "no-store" },
  });
}

const groupPath = "/v2/groups/:group";
const epochPath = groupPath + "/epochs/:epoch";
const httpMethods = new Set(["GET", "HEAD", "POST", "PUT", "DELETE", "CONNECT", "OPTIONS", "TRACE", "PATCH"]);
const routeShapes: Record<Route["kind"], string> = {
  time: "/v1/time",
  retired: "/v1/retired/:group",
  create: "/v2/groups",
  recovery: "/v2/recovery/:locator",
  prepare: "/v2/recovery/:locator/prepare",
  recover: "/v2/recovery/:locator/devices",
  pair: "/v2/pair/:pair",
  "pair-create": groupPath + "/pair/:pair",
  bootstrap: groupPath + "/bootstrap",
  membership: groupPath + "/membership",
  freeze: groupPath + "/freeze",
  upload: groupPath + "/upload",
  renew: groupPath + "/renew",
  abort: groupPath + "/abort",
  switch: groupPath + "/switch",
  slot: epochPath + "/slot",
  commit: epochPath + "/commit",
  release: epochPath + "/release",
  page: epochPath + "/page",
  "state-ack": epochPath + "/ack",
  base: epochPath + "/base",
  limits: epochPath + "/limits",
};

function stackLocations(error: Error): string[] | undefined {
  const previous = Error.prepareStackTrace;
  const locations: string[] = [];
  const prepare: typeof Error.prepareStackTrace = (owner, frames) => {
    if (owner !== error) return previous?.(owner, frames);
    for (const frame of frames.slice(0, 3)) {
      const source = frame.getFileName()?.replace(/^file:\/\//, "");
      if (!source || source.includes(":") || frame.isEval()) continue;
      const file = source.match(/(?:^|[/\\])([\w.-]+\.[cm]?[jt]s)$/)?.[1];
      const line = frame.getLineNumber();
      const column = frame.getColumnNumber();
      const name = frame.getFunctionName();
      if (file && line && column && (!name || /^[\w$.#]+$/.test(name))) {
        locations.push(`${name ?? "<anonymous>"} (${file}:${line}:${column})`);
      }
    }
    return previous ? previous(owner, frames) : locations.join("\n");
  };
  if (!Reflect.set(Error, "prepareStackTrace", prepare)) return;
  try {
    void error.stack;
    if (locations.length) return locations;
  } catch {
    return;
  } finally {
    if (previous === undefined) Reflect.deleteProperty(Error, "prepareStackTrace");
    else Error.prepareStackTrace = previous;
  }
}

interface FailureContext {
  dataset: AnalyticsEngineDataset;
  request: Request;
  kind?: Route["kind"];
}

function recordFailure(error: unknown, message: string, full: boolean, { dataset, request, kind }: FailureContext) {
  const name = error instanceof HttpError ? "HttpError" : [TypeError, SyntaxError, RangeError, ReferenceError, URIError, DOMException, Error]
    .find(type => error instanceof type)?.name ?? "NonError";
  const sqlite = /\bSQLITE_(?:BUSY|LOCKED|CONSTRAINT|CORRUPT|ERROR|IOERR|READONLY|MISUSE)\b(?=\s*(?:\(extended:|$))/.exec(message)?.[0];
  const diagnostic = full ? "SQLITE_FULL" : sqlite ?? (message === "Invalid URL" ? "Invalid URL" : "Exception message omitted");
  const flags = typeof error === "object" && error !== null ? error : {};
  const locations = error instanceof Error ? stackLocations(error) : undefined;
  dataset.writeDataPoint({
    indexes: ["sync-relay-error"],
    blobs: [
      httpMethods.has(request.method) ? request.method : "other",
      kind ? routeShapes[kind] : "unknown",
      name,
      diagnostic,
      JSON.stringify({
        retryable: "retryable" in flags && flags.retryable === true,
        overloaded: "overloaded" in flags && flags.overloaded === true,
        durableObjectReset: "durableObjectReset" in flags && flags.durableObjectReset === true,
      }),
      ...(locations ?? []),
    ],
  });
}

export function failure(error: unknown, context?: FailureContext): Response {
  const message = error instanceof Error ? error.message : "";
  const full = /\bSQLITE_FULL\b/.test(message);
  const status = error instanceof HttpError ? error.status : full ? 507 : 500;
  const retry = error instanceof HttpError ? error.retry : null;
  const response = cbor([BigInt(status), retry], status);
  if (retry !== null) response.headers.set("Retry-After", String(retry));
  if (context && (!(error instanceof HttpError) || status === 500)) {
    try {
      recordFailure(error, message, full, context);
    } catch {
      return response;
    }
  }
  return response;
}

export async function boundedBody(request: Request, max: number): Promise<Bytes> {
  const length = request.headers.get("Content-Length");
  if (length !== null) requireThat(decimal(length, 0n) <= BigInt(max), 413);
  if (!request.body) return new Uint8Array(0);
  const reader = request.body.getReader();
  const parts: Uint8Array[] = [];
  let size = 0;
  try {
    for (;;) {
      const { value, done } = await reader.read().catch(() => { throw new HttpError(408); });
      if (done) break;
      size += value.length;
      requireThat(size <= max, 413);
      parts.push(value);
    }
  } catch (error) {
    void reader.cancel().catch(() => {});
    throw error;
  } finally {
    reader.releaseLock();
  }
  const data = new Uint8Array(size);
  let offset = 0;
  for (const chunk of parts) {
    data.set(chunk, offset);
    offset += chunk.length;
  }
  return data;
}
