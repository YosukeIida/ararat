import { groupPath, result, send, signedRequest, sql, started } from "./support";
import { reset, runInDurableObject, SELF } from "cloudflare:test";
import { env } from "cloudflare:workers";
import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test, vi } from "vitest";

import endpointFixtures from "../../core/ararat-core/tests/fixtures/sync-v1/endpoints.json";
import type { Env } from "../src/routes";
import {
  base64url, decode, encode, hash, now, tuple, validSignature,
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
  const relay = config.RELAY.getByName("v2/" + config.DEPLOYMENT_GENERATION);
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
  const path = "/v2/recovery/" + base64url(locator);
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
  expect((await SELF.fetch(config.ORIGIN + "/v2/recovery/" + base64url(fill(32, 86)), { headers })).status).toBe(401);
  headers.set("Ararat-Auth-Recovery-Read-Proof", base64url(fill(64, 1)));
  expect((await SELF.fetch(config.ORIGIN + path, { headers })).status).toBe(401);
});

test("the Worker caps streamed bodies before handing requests to SQLite", async () => {
  const signature = base64url(fill(64, 1));
  const response = await SELF.fetch(config.ORIGIN + "/v2/groups", {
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
  const a = await started();
  const target = groupPath + "/epochs/1/limits";
  const domain = "ararat-sync/v2/request";
  const options = { domain, epoch: 1n, read: epochSeed };
  const read = (url: string) => send("GET", url, a.author, undefined, options);
  const changes = () => sql(db => db.exec("SELECT total_changes()").one());
  const before = await changes();
  const accepted = await read(target);
  expect(accepted.headers.get("Cache-Control")).toBe("no-store");
  expect(tuple(await result(accepted), 9)).toHaveLength(9);
  await result(await read(target));
  await result(await send("GET", target, a.author, undefined, { domain }), 401);
  const wrong = await signedRequest("GET", target + "s", a.author, undefined, options);
  await result(await SELF.fetch(config.ORIGIN + target, { headers: wrong.headers }), 401);
  await result(await send("GET", target, a.author, undefined, { ...options, time: now() - 121n }), 401);
  await result(await read(target + "?limit=1"), 404);
  await result(await read(target.replace("/1/", "/01/")), 400);
  await result(await read(target.replace("limits", "%6cimits")), 404);
  expect((await SELF.fetch(config.ORIGIN + "/v2/recovery/unknown")).status).toBe(401);
  expect(await changes()).toEqual(before);
});

test("retired sync routes never reach a v2 group", async () => {
  const a = await started();
  await result(await send("POST", "/v1/groups", a.author, a.body), 404);
  const old = groupPath.replace("/v2/", "/v1/");
  for (const target of [old + "/bootstrap?after=0", old + "/epochs/1/blobs", "/v1/recovery/" + base64url(fill(32, 49)),
    "/v1/pair/" + base64url(group), groupPath + "/epochs/1/blobs"]) {
    await result(await send("GET", target, a.author), 404);
  }
  await result(await send("GET", groupPath + "/bootstrap?after=0", a.author, undefined, { domain: "ararat-sync/v2/request" }));
});

test("only authenticated requests consume the group rate limit", async () => {
  const a = await started();
  const fetch = (deviceProof: Bytes) => send("GET", groupPath + "/bootstrap?after=0", a.author, undefined,
    { domain: "ararat-sync/v2/request", deviceProof });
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
