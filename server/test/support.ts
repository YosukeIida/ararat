import { reset, runInDurableObject, SELF } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, vi } from "vitest";

import { compare } from "../src/objects";
import type { Env } from "../src/routes";
import { base64url, binary, decode, encode, equal, hash, id, now, tuple, type Bytes, type Value } from "../src/wire";

export const config = env as unknown as Env;
export const fill = (length: number, byte: number): Bytes => new Uint8Array(length).fill(byte);
export const group = fill(16, 42);
export const groupPath = "/v1/groups/" + base64url(group);
export const seed = fill(32, 45);
export const epochSeed = fill(32, 11);
export const admitSeed = fill(32, 47);
export const recoverySeed = fill(32, 83);
export const locator = fill(32, 49);
export const generation = id(config.DEPLOYMENT_GENERATION, 16);
export const sign = (key: Bytes, message: Value) => ed25519.sign(encode(message), key);
export const relay = () => config.RELAY.getByName(config.DEPLOYMENT_GENERATION);
export const sql = <T>(work: (sql: SqlStorage) => T) => runInDurableObject(relay(), (_, { storage }) => work(storage.sql));

export async function identity(key: Bytes) {
  const sign = ed25519.getPublicKey(key);
  return { key, sign, id: await hash(sign), seal: fill(32, key[0] + 1) };
}

export type Device = Awaited<ReturnType<typeof identity>>;

export async function signedRequest(
  method: string, target: string, sender: Device | null, body: Bytes = new Uint8Array(),
  options: { domain?: string; epoch?: bigint; read?: Bytes; recovery?: Bytes; locator?: Bytes; pair?: Bytes; slot?: Bytes;
    time?: bigint; nonce?: Bytes; deviceProof?: Bytes } = {},
) {
  const { epoch, read, recovery, pair, slot, time = now(), nonce = crypto.getRandomValues(new Uint8Array(16)) } = options;
  const headers = new Headers();
  if (sender || recovery) {
    const principal = options.locator ?? pair ?? sender?.id;
    const scope: Value[] = [method, config.ORIGIN, target, principal!, epoch ?? null, time, nonce, await hash(body)];
    headers.set("Ararat-Auth-Time", String(time));
    headers.set("Ararat-Auth-Nonce", base64url(nonce));
    if (sender) {
      headers.set("Ararat-Auth-Device", base64url(sender.id));
      headers.set("Ararat-Auth-Device-Proof",
        base64url(sign(options.deviceProof ?? sender.key, [options.domain ?? "ararat-sync/v1/request", "device", ...scope])));
    }
    if (read) headers.set("Ararat-Auth-Epoch-Proof", base64url(sign(read, [options.domain ?? "ararat-sync/v1/request", "epoch-read", ...scope])));
    if (recovery) {
      const role = sender ? "recovery-admit" : "recovery-read";
      headers.set(sender ? "Ararat-Auth-Recovery-Admit-Proof" : "Ararat-Auth-Recovery-Read-Proof",
        base64url(sign(recovery, ["ararat-sync/v1/request", role, ...scope])));
    }
  }
  if (slot) headers.set("Ararat-Pair-Slot", base64url(slot));
  return new Request(config.ORIGIN + target, { method, headers, body: method === "GET" ? null : body });
}

export async function send(...args: Parameters<typeof signedRequest>) {
  return SELF.fetch(await signedRequest(...args));
}

export async function result(response: Response, status = 200): Promise<Value> {
  const raw = new Uint8Array(await response.arrayBuffer());
  const context = response.status === status ? "" : `expected HTTP ${status}`;
  expect(response.status, context).toBe(status);
  return decode(raw);
}

export async function signedBlob(
  device: Device, epoch: bigint, revision: bigint, coordinate: Value, name: Bytes,
  previous: Bytes | null, checkpoint: Bytes | null, padded = 1024, guard: Bytes | null = null,
) {
  const kind = Array.isArray(coordinate) ? "snapshot-chunk" : "log";
  const header: Value[] = [1n, kind, group, epoch, device.id, coordinate, previous, revision, name, checkpoint, guard];
  const nonce = fill(24, 56);
  const sealed = fill(padded + 16, 57);
  const digest = await hash(sealed);
  const signature = sign(device.key, ["ararat-sync/v1/blob", header, nonce, digest]);
  const raw = encode([header, nonce, sealed, signature]);
  return { raw, name, digest: await hash(raw), chain: await hash(encode([header, nonce, digest, signature])) };
}

export async function manifest(
  device: Device, id: Bytes, epoch: bigint, purpose: string, prior: Bytes | null, source: Bytes | null,
  cutoff: Value, length: bigint, chunks: { name: Bytes; digest: Bytes }[],
) {
  const statement = [1n, group, epoch, device.id, id, purpose, prior, source, cutoff, length,
    chunks.map((chunk, index) => [BigInt(index), chunk.name, chunk.digest])];
  const raw = encode([statement, sign(device.key, ["ararat-sync/v1/snapshot", statement])]);
  return { raw, digest: await hash(raw) };
}

export async function started() {
  await reset();
  const author = await identity(seed);
  const snapshot = fill(16, 3);
  const blob = await signedBlob(author, 1n, 1n, [snapshot, 0n], fill(32, 4), null, null);
  const initial = await manifest(author, snapshot, 1n, "genesis", null, null, [],
    BigInt(encode([null, [], [0n, 0n, fill(32, 0)], []]).length), [blob]);
  const capsule = encode([fill(24, 8), fill(1040, 9)]);
  const statement: Value[] = [1n, group, generation, 1n, 1n, null, "create", [[author.id, author.sign, author.seal]],
    locator, ed25519.getPublicKey(epochSeed), ed25519.getPublicKey(recoverySeed), ed25519.getPublicKey(admitSeed),
    await hash(capsule), [], [initial.digest, []], null, null];
  const signer = ["device", author.id];
  const entry = encode([statement, signer, sign(author.key, ["ararat-sync/v1/roster", statement, signer])]);
  const tip = await hash(entry);
  const scope = [config.ORIGIN, generation, group, tip];
  const provision = [...scope, sign(fill(32, 66), ["ararat-sync/v1/provision", ...scope])];
  const body = encode([entry, provision, initial.raw, blob.raw, capsule]);
  expect(await result(await send("POST", "/v1/groups", author, body))).toEqual([group, tip]);
  return { author, statement, entry, tip, initial, blob, capsule };
}

export async function addition(
  current: Value[], previous: Bytes, author: Device, incoming: Device, rendezvous: Bytes | null,
  replacement?: Value,
) {
  const epoch = current[3] as bigint;
  const revision = (current[4] as bigint) + 1n;
  const replace = replacement !== undefined;
  const statement = [...current];
  statement[4] = revision;
  statement[5] = previous;
  statement[6] = replace ? "replace" : "add";
  const old = current[7] as Value[][];
  const rows = [...old.filter(row => !replace || !equal(binary(row[0]), author.id)), [incoming.id, incoming.sign, incoming.seal]];
  rows.sort((a, b) => compare(binary(a[0]), binary(b[0])));
  statement[7] = rows;
  const handoff = encode([fill(32, 3), fill(119, 4)]);
  statement[13] = [[incoming.id, await hash(handoff)]];
  const proof = sign(incoming.key, [
    "ararat-sync/v1/admit", group, previous, revision, rendezvous, incoming.id, incoming.sign, incoming.seal,
  ]);
  statement[15] = [incoming.id, rendezvous, proof, ...(replace ? [replacement] : [])];
  const recovering = !replace && rendezvous === null;
  const signer = recovering ? ["recovery", current[11]] : ["device", author.id];
  const entry = encode([statement, signer, sign(recovering ? admitSeed : author.key, ["ararat-sync/v1/roster", statement, signer])]);
  return { statement, tip: await hash(entry), body: encode([entry, [[incoming.id, handoff]], null, null, null]), handoff, epoch };
}

export async function prepare(device: Device, epoch: bigint, revision: bigint, lease?: Bytes) {
  const path = "/v1/recovery/" + base64url(locator) + "/prepare";
  return send("POST", path, device, encode([group, epoch, revision, device.id, device.sign, device.seal, ...(lease ? [lease] : [])]),
    { recovery: admitSeed, locator });
}

export async function rootLease(purpose: "initial" | "rotation", sender: Device, tip: Bytes, snapshot: Bytes | null = null, recovery?: Bytes) {
  return send("POST", groupPath + "/exclusive-lease", sender, encode([purpose, tip, snapshot]), { recovery });
}

export async function openStage(sender: Device, snapshot: Bytes, tip: Bytes, lease: Bytes | null = null) {
  const body = await result(await send("POST", groupPath + "/snapshot-stage", sender, encode([snapshot, tip, lease])));
  return binary(tuple(body, 2)[0]);
}

export async function stageChunk(sender: Device, stage: Bytes, index: number, body: Bytes, recovery?: Bytes) {
  return send("PUT", groupPath + "/snapshot-stage/" + base64url(stage) + "/" + index, sender, body, { recovery });
}

export async function checkpoint(sender: Device, stage: Bytes, body: Bytes) {
  return send("POST", groupPath + "/snapshots", sender, encode([stage, body]));
}

export async function append(sender: Device, epoch: bigint, value: { name: Bytes; raw: Bytes }, nonce?: Bytes) {
  return send("PUT", groupPath + "/epochs/" + epoch + "/blobs/" + base64url(value.name), sender, value.raw, { epoch, nonce });
}

export async function paced<T>(run: (advance: (seconds: number) => void) => Promise<T>) {
  let seconds = Date.UTC(2026, 0, 1, 12) / 1000;
  const clock = vi.spyOn(Date, "now").mockImplementation(() => seconds * 1000);
  const group = vi.spyOn(config.GROUP_LIMIT, "limit").mockResolvedValue({ success: true });
  const source = vi.spyOn(config.SOURCE_LIMIT, "limit").mockResolvedValue({ success: true });
  try {
    return await run(delta => { seconds += delta; });
  } finally {
    clock.mockRestore();
    group.mockRestore();
    source.mockRestore();
  }
}

export function claim(sender: Device, tip: Bytes, nonce?: Bytes) {
  return send("POST", groupPath + "/epochs/1/limit-claims", sender,
    encode([generation, group, 1n, tip, "history-v2"]), { epoch: 1n, nonce });
}

export async function claims(sender: Device, epoch = 1n, read = epochSeed) {
  return result(await send("GET", groupPath + "/epochs/" + epoch + "/limit-claims", sender, undefined, { epoch, read }));
}
