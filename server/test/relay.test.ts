import { reset, runInDurableObject, SELF } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test, vi } from "vitest";

import endpointFixtures from "../../core/ararat-core/tests/fixtures/sync-v1/endpoints.json";
import type { Env } from "../src/routes";
import {
  base64url, decode, encode, hash, now, u64key, validSignature,
  type Bytes, type Value,
} from "../src/wire";

const config = env as unknown as Env;
const fill = (length: number, byte: number) => new Uint8Array(length).fill(byte);
const group = fill(16, 42);
const seed = fill(32, 45);
const epochSeed = fill(32, 11);

function unhex(hex: string): Bytes {
  return Uint8Array.from(hex.match(/../g) ?? [], pair => Number.parseInt(pair, 16));
}

test("the deterministic decoder preserves u64 and rejects noncanonical forms", () => {
  const maximum = 0xffff_ffff_ffff_ffffn;
  expect(encode(maximum)).toEqual(unhex("1bffffffffffffffff"));
  expect(decode(encode(maximum))).toBe(maximum);
  for (const bad of ["1817", "1900ff", "1a0000ffff", "1b00000000ffffffff", "9fff", "810000",
    "63c08000", "c001", "2001", "fa00000000", "5a01000000", "8500"]) {
    expect(() => decode(unhex(bad))).toThrow();
  }
  for (const { hex } of Object.values(endpointFixtures)) {
    const bytes = unhex(hex);
    expect(encode(decode(bytes))).toEqual(bytes);
  }
});

test("the Ed25519 acceptance cases equal the Rust byte-vector test", async () => {
  const key = ed25519.getPublicKey(seed);
  const message = 3n;
  const signature = ed25519.sign(encode(message), seed);
  expect(await validSignature(key, message, signature)).toBe(true);
  expect(await validSignature(key, 4n, signature)).toBe(false);
  const weak = new Uint8Array(32);
  weak[0] = 1;
  const weakR = signature.slice();
  weakR.set(weak);
  expect(await validSignature(key, message, weakR)).toBe(false);
  expect(await validSignature(weak, message, signature)).toBe(false);
  const badS = signature.slice();
  badS.fill(255, 32);
  expect(await validSignature(key, message, badS)).toBe(false);
});

test("recovery lookup serves the revision, roster hash and capsule from one committed row", async () => {
  await reset();
  const locator = fill(32, 83);
  const recoveryKey = ed25519.getPublicKey(seed);
  const roster: Value[] = Array(17).fill(null);
  roster[3] = 2n;
  roster[4] = 7n;
  roster[10] = recoveryKey;
  const entry = encode([roster, null, null]);
  const tip = await hash(entry);
  const capsule = encode([fill(24, 1), fill(1040, 2)]);
  const relay = config.RELAY.getByName(config.DEPLOYMENT_GENERATION);
  await runInDurableObject(relay, (_, { storage }) => {
    const empty = encode([]).buffer;
    storage.sql.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
      recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
      VALUES (1, ?, 2, 7, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)`,
      group.buffer, tip.buffer, locator.buffer, empty, recoveryKey.buffer, empty, capsule.buffer, empty, empty, empty);
    storage.sql.exec("INSERT INTO roster VALUES (7, 2, ?, ?)", tip.buffer, entry.buffer);
  });
  const timestamp = now();
  const nonce = fill(16, 18);
  const path = "/v1/recovery/" + base64url(locator);
  const message = ["ararat-sync/v1/request", "recovery-read", "GET", config.ORIGIN, path, locator,
    null, timestamp, nonce, await hash(new Uint8Array())];
  const headers = new Headers({
    "Ararat-Auth-Time": String(timestamp),
    "Ararat-Auth-Nonce": base64url(nonce),
    "Ararat-Auth-Recovery-Read-Proof": base64url(ed25519.sign(encode(message), seed)),
  });
  const result = await SELF.fetch(config.ORIGIN + path, { headers });
  expect(result.status).toBe(200);
  expect(decode(new Uint8Array(await result.arrayBuffer()))).toEqual([group, 2n, tip, capsule, 7n]);
  expect((await SELF.fetch(config.ORIGIN + "/v1/recovery/" + base64url(fill(32, 86)), { headers })).status).toBe(401);
  headers.set("Ararat-Auth-Recovery-Read-Proof", base64url(fill(64, 1)));
  expect((await SELF.fetch(config.ORIGIN + path, { headers })).status).toBe(401);
});

test("the Worker caps streamed bodies before handing requests to SQLite", async () => {
  const signature = base64url(fill(64, 1));
  const response = await SELF.fetch(config.ORIGIN + "/v1/groups", {
    method: "POST",
    headers: {
      "Ararat-Auth-Device": base64url(fill(32, 1)),
      "Ararat-Auth-Time": String(now()),
      "Ararat-Auth-Nonce": base64url(fill(16, 1)),
      "Ararat-Auth-Device-Proof": signature,
    },
    body: new ReadableStream<Bytes>({
      start(controller) {
        controller.enqueue(new Uint8Array(1024 * 1024));
        controller.enqueue(Uint8Array.of(1));
        controller.close();
      },
    }),
  });
  expect(response.status).toBe(413);
  expect(response.headers.get("Cache-Control")).toBe("no-store");
});

test("the Worker only serves canonical scoped reads and the SQLite read path writes zero rows", async () => {
  await reset();
  const deviceKey = ed25519.getPublicKey(seed);
  const epochKey = ed25519.getPublicKey(epochSeed);
  const device = await hash(deviceKey);
  const relay = config.RELAY.getByName(config.DEPLOYMENT_GENERATION);
  const origin = config.ORIGIN;
  const base = `/v1/groups/${base64url(group)}/epochs/1/blobs`;
  const name = fill(32, 51);
  const chain = fill(32, 52);
  const after = (1n << 63n) + 1n;
  const maximum = 0xffff_ffff_ffff_ffffn;
  await runInDurableObject(relay, (_, { storage }) => {
    const sql = storage.sql;
    const placeholder = new Uint8Array().buffer;
    sql.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
      recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
      VALUES (1, ?, 1, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)`,
      group.buffer, chain.buffer, placeholder, epochKey.buffer, placeholder, placeholder, placeholder,
      placeholder, chain.buffer, chain.buffer);
    sql.exec("INSERT INTO device VALUES (?, ?, ?, 1, NULL)", device.buffer, deviceKey.buffer, placeholder);
    for (const sequence of [after, maximum]) {
      sql.exec("INSERT INTO log VALUES (1, ?, ?, ?, ?, ?)", device.buffer, u64key(sequence).buffer,
        name.buffer, chain.buffer, placeholder);
    }
    sql.exec("INSERT INTO stream_head VALUES (1, ?, ?, ?, ?)", device.buffer, u64key(maximum).buffer,
      name.buffer, chain.buffer);
  });
  const changes = () => runInDurableObject(relay, (_, { storage }) =>
    storage.sql.exec<{ count: number }>("SELECT total_changes() AS count").one().count);
  const before = await changes();

  const query = `?device=${base64url(device)}&after=${after}&limit=1`;
  const send = async (target: string, epochProof = true, signedTarget = target, time = now()) => {
    const nonce = fill(16, 34);
    const body = await hash(new Uint8Array());
    const scope: Value[] = ["GET", origin, signedTarget, device, 1n, time, nonce, body];
    const headers = new Headers({
      "Ararat-Auth-Device": base64url(device),
      "Ararat-Auth-Time": String(time),
      "Ararat-Auth-Nonce": base64url(nonce),
      "Ararat-Auth-Device-Proof": base64url(ed25519.sign(encode(["ararat-sync/v1/request", "device", ...scope]), seed)),
    });
    if (epochProof) {
      headers.set("Ararat-Auth-Epoch-Proof",
        base64url(ed25519.sign(encode(["ararat-sync/v1/request", "epoch-read", ...scope]), epochSeed)));
    }
    return SELF.fetch(origin + target, { headers });
  };
  const accepted = await send(base + query);
  const link: Value = [maximum, name, chain];
  expect(accepted.status).toBe(200);
  expect(accepted.headers.get("Cache-Control")).toBe("no-store");
  expect(decode(new Uint8Array(await accepted.arrayBuffer()))).toEqual([link, [link]]);
  expect((await send(base + query)).status).toBe(200);
  expect((await send(base + query, false)).status).toBe(401);
  expect((await send(base + query, true, base)).status).toBe(401);
  expect((await send(base + query, true, base + query, now() - 121n)).status).toBe(401);
  expect((await send(base + query + "&limit=1")).status).toBe(400);
  expect((await send(base + query.replace("limit=1", "limit=01"))).status).toBe(400);
  expect((await send(base + query.replace("limit=1", "limit=33"))).status).toBe(400);
  expect((await send(base + query.replace(String(after), String(maximum + 1n)))).status).toBe(400);
  expect((await send(base.replace("/epochs/1/", "/epochs/01/") + query)).status).toBe(400);
  expect((await send(base.replace("/blobs", "/%62lobs") + query)).status).toBe(404);
  expect((await SELF.fetch(origin + "/v1/recovery/unknown")).status).toBe(401);
  expect(await changes()).toBe(before);
});

test("only authenticated requests consume the group rate limit", async () => {
  await reset();
  const key = ed25519.getPublicKey(seed);
  const device = await hash(key);
  const relay = config.RELAY.getByName(config.DEPLOYMENT_GENERATION);
  await runInDurableObject(relay, (_, { storage }) => {
    const empty = encode([]).buffer;
    storage.sql.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
      recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
      VALUES (1, ?, 1, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)`,
      group.buffer, empty, empty, key.buffer, empty, empty, empty, empty, empty, empty);
    storage.sql.exec("INSERT INTO roster VALUES (1, 1, ?, ?)", empty, empty);
    storage.sql.exec("INSERT INTO device VALUES (?, ?, ?, 1, NULL)", device.buffer, key.buffer, empty);
  });
  const target = `/v1/groups/${base64url(group)}/bootstrap?after=0`;
  const timestamp = now();
  const nonce = fill(16, 1);
  const proof = encode(["ararat-sync/v1/request", "device", "GET", config.ORIGIN, target,
    device, null, timestamp, nonce, await hash(new Uint8Array())]);
  const fetch = (signer: Bytes) => SELF.fetch(config.ORIGIN + target, {
    headers: {
      "Ararat-Auth-Device": base64url(device),
      "Ararat-Auth-Time": String(timestamp),
      "Ararat-Auth-Nonce": base64url(nonce),
      "Ararat-Auth-Device-Proof": base64url(ed25519.sign(proof, signer)),
    },
  });
  const limit = vi.spyOn(config.GROUP_LIMIT, "limit")
    .mockResolvedValue({ success: false })
    .mockResolvedValueOnce({ success: true });
  try {
    expect((await fetch(epochSeed)).status).toBe(401);
    expect(limit).not.toHaveBeenCalled();
    expect((await fetch(seed)).status).toBe(200);
    expect((await fetch(seed)).status).toBe(429);
    expect(limit).toHaveBeenCalledTimes(2);
  } finally {
    limit.mockRestore();
  }
});
