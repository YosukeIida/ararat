import { SELF, evictDurableObject, reset, runDurableObjectAlarm, runInDurableObject } from "cloudflare:test";
import { ed25519 } from "@noble/curves/ed25519.js";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import vectors from "../../core/ararat-core/tests/fixtures/sync-v2/vectors.json";
import { bind, RelayStorage } from "../src/storage";
import { retire } from "../src/rotation";
import { dailyProofLimit } from "../src/collection";
import { checkDependencies, digest, signed as verifySigned } from "../src/state";
import { base64url, binary, decode, encode, hash, logBytes, now, tuple, type Bytes, type Value } from "../src/wire";
import { addition, admitSeed, config, locator, recoverySeed, epochSeed, fill, generation, group, identity, result, seed, send, sign, signedRequest, started } from "./support";

const relay = () => config.RELAY.getByName("v2/" + config.DEPLOYMENT_GENERATION);
const inspect = <T>(work: (db: RelayStorage) => T) =>
  runInDurableObject(relay(), (_, ctx) => work(new RelayStorage(ctx.storage)));
const path = "/v2/groups/" + base64url(group);
const domain = "ararat-sync/v2/request";
const signed = (name: string, value: Value) => [value, sign(seed, ["ararat-sync/v2/" + name, value])];
const root = fill(32, 37);
const read = fill(32, 73);
const vector = (name: keyof typeof vectors) =>
  decode(Uint8Array.from(vectors[name].match(/../g)!, pair => parseInt(pair, 16)));
const entries = vector("rotationEntries");
const directoryDigest = digest("directory", entries);
const chunks = [fill(42, 8), fill(12, 7), encode(entries)];
const size = chunks.reduce((n, chunk) => n + chunk.length, 0);
let a: Awaited<ReturnType<typeof started>>;
let head: Value[];
let seconds = 0;
const post = (action: string, body: Value) => send("POST", path + "/" + action, a.author, encode(body), { domain });

beforeEach(async () => {
  await reset();
  seconds = 1800000000;
  vi.spyOn(Date, "now").mockImplementation(() => seconds * 1000);
  a = await started();
  head = a.head;
});
afterEach(() => { vi.restoreAllMocks(); });

async function freeze(reserved = size) {
  const response = await post("freeze", [tuple(head[0], 7)[4], digest("manifest", head), BigInt(reserved)]);
  return binary(tuple(await result(response), 3)[0]);
}

async function proposal(id: Value, positions: Value = [], dependencies: Value = [], parts = chunks,
  stateRoot = (_base: Value) => tuple(vector("rotationLink"), 7)[3], rows?: bigint) {
  const [, revision, , oldRoot, prior] = tuple(head[0], 7);
  const next = (revision as bigint) + 1n;
  const delta = Number(next - 2n);
  const large = parts.length === 998;
  const data = rows ? BigInt(parts.length - 2) : 1n;
  const index = [id, rows ?? (large ? 100000n : 1n), directoryDigest,
    large ? 900n : data, large ? 49n : BigInt(parts.length - 1) - data, dependencies,
    parts.map((b, i) => [BigInt(i), BigInt(b.length), digest("chunk", b)])];
  const base = digest("index", index);
  const capsule = encode([fill(24, 23), fill(1040, 22 + delta)]);
  const box = encode([fill(32, 18), fill(119, 20)]);
  const statement = [...a.statement];
  statement.splice(3, 14, next, next, prior, "rotate", a.statement[7], fill(32, 24 + delta),
    ed25519.getPublicKey(fill(32, 73 + delta)), fill(32, 25 + delta), fill(32, 26 + delta), await hash(capsule),
    [[a.author.id, await hash(box)]], [base, []], null, null);
  const signer = ["device", a.author.id];
  const entry = encode([statement, signer, sign(seed, ["ararat-sync/v1/roster", statement, signer])]);
  const tip = await hash(entry);
  const parent = digest("manifest", head);
  const nextRoot = stateRoot(base);
  const manifest = signed("manifest", [[2n, generation, group, next, next, tip], next, positions, nextRoot, tip, parent, a.author.id]);
  const link = [parent, digest("manifest", manifest), oldRoot, nextRoot, tip, base, index[2]];
  return [entry, [[a.author.id, box]], id, index, capsule, manifest, sign(seed, ["ararat-sync/v2/rotation", link])];
}

const upload = (id: Value, i: number, b = chunks[i]) => post("upload", [id, BigInt(i), b]);

test("generated base chunks match the lengths and digests checked at switch", () => {
  const chunks = tuple(vector("baseChunks"), 3).map(value => binary(value));
  const [, count, , data, oldMap, , entries] = tuple(vector("baseIndex"), 7);
  expect([count, data, oldMap]).toEqual([3n, 1n, 1n]);
  expect(entries).toEqual(chunks.map((chunk, i) =>
    [BigInt(i), BigInt(chunk.length), digest("chunk", chunk)]));
});

test("shared rotation vector verifies the Rust signature and stores the same link", async () => {
  const index = tuple(vector("rotationIndex"), 7);
  const id = binary(index[0]);
  const issued = await freeze();
  await inspect(db => {
    db.query("UPDATE lease SET id=? WHERE id=?", bind(id), bind(issued));
    db.query("UPDATE rotation SET id=? WHERE id=?", bind(id), bind(issued));
  });
  for (const i of chunks.keys()) await result(await upload(id, i));
  const body = await proposal(id);
  expect(body[3]).toEqual(index);
  expect(digest("index", index)).toEqual(vector("rotationBase"));
  expect(body[5]).toEqual(vector("rotationManifest"));
  expect(singleEntryRoot(entries, vector("rotationBase"), fill(1, 0))).toEqual(tuple(vector("rotationLink"), 7)[3]);
  expect(body[6]).toEqual(vector("rotationSignature"));
  await result(await post("switch", body.with(6, vector("rotationSignature"))));
  const start = (key: typeof read) => send("POST", path + "/epochs/2/page", a.author,
    encode(vector("pageStart")), { domain, epoch: 2n, read: key });
  await result(await start(epochSeed), 401);
  expect(await result(await start(read))).toEqual([body[5], [1n, head], vector("rotationBase"), fill(1, 0)]);
  const proof = await inspect(db => db.get<{ b: ArrayBuffer }>("SELECT b FROM proof WHERE v=2")!.b);
  expect(decode(new Uint8Array(proof))).toEqual([
    ["rotation", vector("rotationLink"), vector("rotationSignature"), index, new Uint8Array()],
    vector("rotationManifest"),
  ]);
});

test("a frozen upload resumes after eviction and a lost switch response is replayable", async () => {
  expect(await inspect(db => db.meta(4))).toEqual([1n, head]);
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  const id = await freeze();
  await result(await upload(id, 1), 409);
  await result(await upload(id, 0));
  await evictDurableObject(relay());
  await result(await upload(id, 0));
  await result(await upload(id, 0, fill(42, 3)), 409);
  const body = await proposal(id);
  await result(await post("switch", body), 409);
  await result(await upload(id, 1));
  await result(await upload(id, 2));
  await result(await post("switch", await proposal(id, [], [], chunks.with(1, fill(12, 8)))), 409);
  await runInDurableObject(relay(), (_, ctx) => ctx.storage.deleteAlarm());
  const response = await result(await post("switch", body));
  const alarm = await runInDurableObject(relay(), (_, ctx) => ctx.storage.getAlarm());
  expect(alarm).toBeGreaterThan(Date.now());
  expect(alarm).toBeLessThanOrEqual(Date.now() + 3000);
  await evictDurableObject(relay());
  expect(await result(await post("switch", body))).toEqual(response);
  expect(await inspect(db => [db.group()?.epoch, db.meta(1), db.meta(4)])).toEqual([2, body[5], [1n, head]]);
  await result(await send("POST", path + "/epochs/1/ack", a.author, encode(null), { domain, epoch: 1n, read: epochSeed }), 401);
  const fetch = (index: bigint) => send("POST", path + "/epochs/2/base", a.author, encode([id, index]),
    { domain, epoch: 2n, read });
  expect(tuple(await result(await fetch(2n)), 2)[1]).toEqual(chunks[2]);
  expect(await runDurableObjectAlarm(relay())).toBe(true);
  const scope = tuple(tuple(body[5], 2)[0], 7)[0];
  for (const [i, manifest] of [head, body[5]].entries()) {
    const ack = signed("ack", [scope, a.tip.slice(0, 16), BigInt(i + 1), digest("manifest", manifest), now()]);
    await result(await send("POST", path + "/epochs/2/ack", a.author, encode(ack), { domain, epoch: 2n, read }));
    await runDurableObjectAlarm(relay());
    expect(await inspect(db => db.meta(4))).toEqual([BigInt(i + 1), manifest]);
  }
  await result(await fetch(1n), 404);
  expect(tuple(await result(await fetch(2n)), 2)[1]).toEqual(chunks[2]);
  expect(tuple(await result(await fetch(0n)), 2)[1]).toEqual(chunks[0]);
  const writes = measured.mock.contexts.map(db => (db as RelayStorage).rowsWritten);
  console.log({ rotationWrites: writes });
  expect(Math.max(...writes)).toBeLessThanOrEqual(64);
});

test.each([0, 14000])("three removals with 15000 rows after %i protected writes", async used => {
  vi.spyOn(config.GROUP_LIMIT, "limit").mockResolvedValue({ success: true });
  vi.spyOn(config.SOURCE_LIMIT, "limit").mockResolvedValue({ success: true });
  const parts = Array<Bytes>(86).fill(fill(262140, 81));
  for (let round = 1; round <= 3; ++round) {
    const device = fill(32, round).buffer;
    await inspect(db => {
      db.query("INSERT INTO device VALUES (?,x'',x'',1,NULL)", device);
      db.query("INSERT INTO writer VALUES (1,?,?)", device, fill(16, round).buffer);
      if (round === 1 && used) db.charge(used, "cleanup");
      if (round === 2 && !used) db.charge(13899 - db.budget().protection, "cleanup");
    });
    const before = await inspect(db => db.budget().protection);
    const measured = vi.spyOn(RelayStorage.prototype, "mutation");
    const id = await freeze(parts.length * 262140);
    for (const [i, part] of parts.entries()) {
      if (i % 40 === 0) seconds += 60;
      await result(await upload(id, i, part));
    }
    const body = await proposal(id, [], [], parts, undefined, 15000n);
    await result(await post("switch", body));
    head = tuple(body[5], 2);
    const budget = await inspect(db => db.budget());
    const writes = measured.mock.contexts.reduce<number>((n, db) => n + (db as RelayStorage).rowsWritten, 0);
    measured.mockRestore();
    console.log({ round, before, writes, charged: budget.protection - before });
    expect(writes).toBeLessThanOrEqual(2944);
    expect(budget.protection - before).toBe(768);
    expect(budget.remaining).toBe(0);
    expect(await inspect(db => db.writer(new Uint8Array(device)))).toBeUndefined();
  }
}, 90000);

async function refusal(response: Response, delay: bigint | null) {
  expect(response.headers.get("Retry-After")).toBe(delay?.toString() ?? null);
  expect(await result(response, 507)).toEqual([507n, delay]);
}

test.each([1, 300, 86400])("daily freeze refusal with %i seconds left yields to capacity", async delay => {
  seconds += 86400 - seconds % 86400 - delay;
  await inspect(db => { db.charge(1, "ordinary"); db.query("UPDATE day_budget SET protection=27737"); });
  const request = () => post("freeze", [a.tip, digest("manifest", head), BigInt(size)]);
  await refusal(await request(), BigInt(delay));
  await inspect(db => { db.query("UPDATE sync_group SET metadata=16777216"); });
  await refusal(await request(), null);
});

test("roster exhaustion takes precedence over both daily limits", async () => {
  await inspect(db => {
    db.query("UPDATE sync_group SET revision=512");
    db.query("UPDATE day_budget SET ordinary=50000, protection=30000");
  });
  await refusal(await post("freeze", [a.tip, digest("manifest", head), BigInt(size)]), null);
  const peer = await identity(fill(32, 95));
  await refusal(await send("POST", "/v2/recovery/" + base64url(locator) + "/prepare", peer,
    encode([group, 1n, 512n, peer.id, peer.sign, peer.seal]), { domain, locator, recovery: admitSeed }), null);
});

test("a complete small rotation fits exactly and only consumed writes count", async () => {
  await inspect(db => { db.query("UPDATE day_budget SET protection=27736"); });
  const measured = vi.spyOn(RelayStorage.prototype, "mutation");
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  await result(await post("switch", await proposal(id)));
  const writes = measured.mock.contexts.reduce<number>((n, db) => n + (db as RelayStorage).rowsWritten, 0);
  console.log({ size, writes });
  expect(writes).toBeLessThanOrEqual(2264);
  expect(await inspect(db => db.budget())).toMatchObject({ protection: 27840, remaining: 0 });
});

test("declaring less than the upload does not buy extra bytes or writes", async () => {
  const id = await freeze(42);
  await result(await upload(id, 0));
  await refusal(await upload(id, 1), null);
  expect(await inspect(db => db.budget())).toMatchObject({ protection: 24, remaining: 2240 });
  await result(await post("abort", [id]));
  expect(await inspect(db => db.budget())).toMatchObject({ protection: 40, remaining: 0 });
});

test.each(["daily", "space", "bytes", "retry"])("mid-upload refusal releases the lease at rollover (%s)", async reason => {
  seconds += 86390 - seconds % 86400;
  const id = await freeze(reason === "bytes" ? 42 : size);
  await result(await upload(id, 0));
  seconds += 11;
  await inspect(db => {
    db.query("UPDATE day_budget SET day=?, protection=27737, remaining=0", Number(now() / 86400n));
    if (reason === "retry") db.query("UPDATE rotation SET retries=128");
  });
  const fits = vi.spyOn(RelayStorage.prototype, "fits");
  if (reason === "space") fits.mockReturnValue(false);
  await refusal(await upload(id, reason === "retry" ? 0 : 1), reason === "daily" ? 86399n : null);
  fits.mockRestore();
  expect(await inspect(db => db.lease(db.group()!))).toBeUndefined();
  seconds += 86399;
  expect(await freeze()).not.toEqual(id);
});

test("the maximum reservation fits and one byte more fails", async () => {
  await result(await post("freeze", [a.tip, digest("manifest", head), 998n * 262140n + 1n]), 400);
  await inspect(db => { db.query("UPDATE day_budget SET protection=19777"); });
  await refusal(await post("freeze", [a.tip, digest("manifest", head), 998n * 262140n]), 86400n - now() % 86400n);
  await inspect(db => { db.query("UPDATE day_budget SET ordinary=50000,protection=19776"); });
  await freeze(998 * 262140);
  expect(await inspect(db => db.budget().remaining)).toBe(10208);
});

test("exhaustion releases the freeze without moving the head", async () => {
  const id = await freeze();
  await inspect(db => { db.query("UPDATE day_budget SET remaining=15"); });
  await refusal(await upload(id, 0), null);
  expect(await inspect(db => [db.meta(1), db.lease(db.group()!)])).toEqual([head, undefined]);
});

test("renewal obtains a new UTC reservation", async () => {
  seconds += 86390 - seconds % 86400;
  const id = await freeze();
  seconds += 11;
  await result(await post("renew", [id]));
  expect(await inspect(db => db.budget().remaining)).toBe(2248);
});

function positions(count: number) {
  return Array.from({ length: count }, (_, i) => {
    const device = fill(32, 0);
    new DataView(device.buffer).setUint32(28, i);
    return [device, a.tip.slice(0, 16), 1n, root];
  });
}

function singleEntryRoot(directory: Value, base: Value, bitmap: Bytes) {
  const [key, desc] = tuple(tuple(directory, 1)[0], 3);
  const id = binary(key, 32);
  let empty = digest("empty", null);
  let node = bitmap[0] & 128 ? empty : digest("leaf", [id, ...tuple(desc, 4).slice(0, 3)]);
  for (let bit = 255; bit >= 0; bit--) {
    node = digest("pair", id[bit >> 3] & (128 >> (bit % 8)) ? [empty, node] : [node, empty]);
    empty = digest("pair", [empty, empty]);
  }
  return digest("root", [node, base, digest("bitmap", bitmap)]);
}

test("page start identifies a deleted base entry after its tombstone and proof are collected", async () => {
  const parts = chunks.with(0, encode(entries));
  const stage = await freeze(parts.reduce((sum, chunk) => sum + chunk.length, 0));
  for (const [n, part] of parts.entries()) await result(await upload(stage, n, part));
  const change = await proposal(stage, [], [], parts, base => singleEntryRoot(entries, base, fill(1, 0)));
  await result(await post("switch", change));
  const call = async (action: string, body: Value) => result(await send("POST", path + "/epochs/2/" + action,
    a.author, encode(body), { domain, epoch: 2n, read }));
  const [scope] = tuple(tuple(change[5], 2)[0], 7);
  const base = digest("index", change[3]);
  const [id, old] = tuple(tuple(entries, 1)[0], 3);
  const author = a.author.id;
  const incarnation = a.tip.slice(0, 16);
  const op = fill(16, 11);
  const [ticket, , floor] = tuple(await call("slot", signed("slot", [scope, author, incarnation, 1n, op, now() + 5n])), 3);
  const version = fill(16, 12);
  const generation = tuple(old, 4)[0];
  const body = [[2n, group, 2n, author, op, id, generation, version, true], fill(24, 1), fill(1040, 2)];
  const row = [body, sign(seed, ["ararat-sync/v2/item", digest("ciphertext", body)])];
  const reads = [[id, old, [base, 0n, digest("entry", [id, old])]]];
  const writes = [[id, [generation, version, digest("row", row), true]]];
  const batch = signed("batch", [ticket, [now() * 1000n, 0n, author], floor, [], reads, writes]);
  const transition = digest("batch", batch);
  const manifest = signed("manifest", [scope, 3n, [[author, incarnation, 1n, transition]],
    singleEntryRoot(entries, base, fill(1, 128)), transition, digest("manifest", change[5]), author]);
  const [, , before, prior] = tuple(await call("page", vector("pageStart")), 4);
  expect(prior).toEqual(fill(1, 0));
  await call("commit", [[batch, manifest], [row]]);
  await call("ack", signed("ack", [scope, incarnation, 3n, digest("manifest", manifest), now()]));
  await runDurableObjectAlarm(relay());

  await result(await send("POST", path + "/epochs/2/page", a.author,
    encode([[before, 2n, 0n, fill(32, 0)], 128n, false]), { domain, epoch: 2n, read }), 409);
  const [current, boundary, identity, bits] = tuple(await call("page", vector("pageStart")), 4);
  expect(boundary).toEqual([3n, current]);
  const [tip, proofs, items, , done] = tuple(await call("page", [[identity, 3n, 0n, fill(32, 0)], 128n, false]), 6);
  expect([tip, proofs, items, done]).toEqual([current, [], [], true]);
  expect(await inspect(db => db.query("SELECT v FROM proof"))).toEqual([]);
  const [index, data] = tuple(await call("base", [null, 0n]), 2);
  expect(digest("index", index)).toEqual(identity);
  const directory = decode(binary(data));
  expect(digest("directory", directory)).toEqual(tuple(index, 7)[2]);
  const root = tuple(verifySigned("manifest", a.author.sign, current), 7)[3];
  const bitmap = binary(bits, 1);
  expect(bitmap).toEqual(fill(1, 128));
  expect(singleEntryRoot(directory, identity, bitmap)).toEqual(root);
  bitmap[0] ^= 128;
  expect(singleEntryRoot(directory, identity, bitmap)).not.toEqual(root);
});

const start = () => send("POST", path + "/epochs/1/page", a.author, encode(["start"]),
  { domain, epoch: 1n, read: epochSeed });

test("page start requires the exact bitmap length and zero padding", async () => {
  expect(tuple(await result(await start()), 4)[3]).toEqual(new Uint8Array());
  await inspect(db => db.setMeta(2, [0n, root, 9n]));
  for (const bitmap of [fill(1, 0), fill(3, 0), fill(2, 1)]) {
    await inspect(db => db.setMeta(3, bitmap));
    await result(await start(), 400);
  }
  const padded = Uint8Array.of(255, 128);
  await inspect(db => db.setMeta(3, padded));
  expect(tuple(await result(await start()), 4)[3]).toEqual(padded);
});

test("page start fits the final read allowance with 100000 entries and 512 positions", async () => {
  const bitmap = fill(12500, 255);
  const full = signed("manifest", tuple(head[0], 7).with(2, positions(512)));
  await inspect(db => {
    db.setMeta(1, full);
    db.setMeta(2, [0n, root, 100000n]);
    db.setMeta(3, bitmap);
    db.setMeta(4, [1n, full]);
    db.query("INSERT INTO page_budget VALUES (1, ?, 2499968, 7999, 0)", Number(now() / 86400n));
  });
  const answer = await result(await start());
  const size = encode(answer).length;
  expect(binary(tuple(answer, 4)[3], 12500)).toEqual(bitmap);
  expect(size).toBeLessThanOrEqual(2 * logBytes);
  const budget = await inspect(db => db.get<{ reads: number; requests: number }>("SELECT reads, requests FROM page_budget")!);
  console.log("page start bytes and charged reads", size, budget.reads - 2499968);
  expect(budget.requests).toBe(8000);
  expect(budget.reads).toBeGreaterThan(2499968);
  expect(budget.reads).toBeLessThanOrEqual(2500000);
  await result(await start(), 429);
});

test("dependency validation accepts 512 committed positions and rejects the 513th", () => {
  const all = positions(513);
  const state = { positions: all, committed: () => 1n };
  checkDependencies(state, all.slice(0, 512));
  expect(() => checkDependencies(state, all)).toThrow("400");
});

test.each([512, 513])("rotation checks %i old positions before discarding retired writers", async count => {
  const old = positions(count);
  head = signed("manifest", tuple(head[0], 7).with(2, old));
  await inspect(db => {
    db.setMeta(1, head);
    db.setMeta(-2, old.map(([device, incarnation]) => [device, incarnation, [1n, null, null, root, 1n]]));
  });
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  if (count === 513) await result(await post("switch", await proposal(id, [], old)), 400);
  await result(await post("switch", await proposal(id, [], old.slice(0, 512))), count === 512 ? 200 : 400);
});

test.each([512, 513])("rotation checks %i retained positions before lease admission", async count => {
  const kept = positions(count).map(([device]) => [a.author.id, binary(device).slice(16), 1n, root]);
  head = signed("manifest", tuple(head[0], 7).with(2, kept));
  await inspect(db => db.setMeta(1, head));
  const id = await freeze();
  const body = await proposal(id, kept);
  for (const i of chunks.keys()) await result(await upload(id, i));
  await result(await post("switch", body), count === 512 ? 200 : 400);
  if (count === 513) {
    await result(await post("abort", [id]));
    await result(await post("switch", body), 400);
  }
});

test("three mismatches consume the lease and a fourth switch cannot install a corrected index", async () => {
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  const wrong = await proposal(id, [], [], chunks.with(0, fill(42, 1)));
  for (let i = 0; i < 3; ++i) await result(await post("switch", wrong), 409);
  await result(await post("switch", await proposal(id)), 409);
  expect(await inspect(db => [db.budget().remaining, db.lease(db.group()!), db.meta(1)])).toEqual([0, undefined, head]);
});

test("pairing can read the current directory during and after old map collection", async () => {
  const parts = [chunks[0], ...Array(49).fill(chunks[1]), chunks[2]];
  const id = await freeze(parts.reduce((n, chunk) => n + chunk.length, 0));
  for (const [i, chunk] of parts.entries()) await result(await upload(id, i, chunk));
  await result(await post("switch", await proposal(id, [], [], parts)));
  const part = (n: bigint) => send("POST", path + "/epochs/2/base", a.author,
    encode([id, n]), { domain, epoch: 2n, read });
  const count = () => inspect(db => db.query("SELECT n FROM base").length);
  for (const remaining of [19, 2]) {
    await inspect(db => {
      const before = db.budget().protection;
      expect(retire(db, 2n)).toBeDefined();
      expect(db.budget().protection - before).toBeLessThanOrEqual(102);
    });
    expect(await count()).toBe(remaining);
    expect(tuple(await result(await part(0n)), 2)[1]).toEqual(chunks[0]);
    expect(tuple(await result(await part(50n)), 2)[1]).toEqual(chunks[2]);
  }
  expect(await inspect(db => retire(db, 2n))).toBeUndefined();
  await result(await part(1n), 404);
});

test("a former stage map stops being readable at its cut before physical cleanup", async () => {
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  const body = await proposal(id);
  await result(await post("switch", body));
  const map = () => send("POST", path + "/epochs/2/base", a.author, encode([id, 1n]), { domain, epoch: 2n, read });
  await inspect(db => db.setMeta(2, [2n, root, 1n]));
  await inspect(db => retire(db, 1n));
  expect(await inspect(db => db.query("SELECT n FROM base"))).toHaveLength(2);
  expect(tuple(await result(await map()), 2)[1]).toEqual(chunks[1]);
  await inspect(db => db.setMeta(4, [2n, body[5]]));
  await result(await map(), 409);
  await inspect(db => retire(db, 2n));
  expect(await inspect(db => db.query("SELECT n FROM base"))).toHaveLength(0);
});

test("rotation clears both counters and collecting an old tombstone leaves them at zero", async () => {
  const descriptor = [root, root, root, true];
  const batch = [null, null, null, null, [], [[root, descriptor]]];
  await inspect(db => {
    db.query("INSERT INTO item VALUES (1,?,1,?)", root.buffer, encode([descriptor, null]).buffer);
    db.query("INSERT INTO proof VALUES (1,?)", encode([[batch, null], head]).buffer);
    db.setMeta(5, [now() / 86400n, 1n]);
    db.query("UPDATE meta SET overlay=2, added=2 WHERE n=1");
    db.query("UPDATE meta SET overlay=-1, added=-1 WHERE n=5");
  });
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  await result(await post("switch", await proposal(id)));
  const usage = () => inspect(db => db.query("SELECT overlay,added FROM meta WHERE n IN (1,5)"));
  const zero = [{ overlay: 0, added: 0 }, { overlay: 0, added: 0 }];
  expect(await usage()).toEqual(zero);
  await runDurableObjectAlarm(relay());
  expect(await inspect(db => db.query("SELECT v FROM proof WHERE v=1"))).toEqual([]);
  expect(await usage()).toEqual(zero);
});

test("retirement is bounded separately from the proof allowance", async () => {
  await inspect(db => {
    for (let i = 0; i < 33; ++i) db.query("INSERT INTO item VALUES (1, ?, 1, x'')", fill(32, i).buffer);
    db.setMeta(5, [now() / 86400n, 6400n]);
  });
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  await result(await post("switch", await proposal(id)));
  const before = await inspect(db => db.budget().protection);
  await runDurableObjectAlarm(relay());
  const after = await inspect(db => db.budget().protection);
  console.log("retiring 32 item rows, protected allowance", after - before);
  expect(after - before).toBeGreaterThanOrEqual(32);
  expect(after - before).toBeLessThanOrEqual(102);
  expect(await inspect(db => db.query("SELECT k FROM item"))).toHaveLength(1);
  await inspect(db => { db.query("UPDATE day_budget SET protection=14000,ordinary=50000"); });
  await runDurableObjectAlarm(relay());
  expect(await inspect(db => db.query("SELECT k FROM item"))).toHaveLength(1);
  const full = await inspect(db => db.budget());
  const proofs = Number(dailyProofLimit);
  const batches = Math.ceil(proofs / 32);
  const day = full.ordinary + full.protection + 16000 + 8000 + proofs + 2880 + 2 * batches + 1152;
  expect(day).toBeLessThanOrEqual(100000);
  seconds += 86400;
  await runDurableObjectAlarm(relay());
  expect(await inspect(db => db.query("SELECT k FROM item"))).toHaveLength(0);
});

test("metadata pressure stops ordinary growth before consuming the protection reserve", async () => {
  await inspect(db => { db.query("UPDATE sync_group SET metadata=?", 13 * 1024 * 1024 - 256 * 1024); });
  const pair = fill(16, 13);
  await result(await send("POST", path + "/pair/" + base64url(pair), a.author, encode([]), { domain, pair }), 507);
  await freeze();
  expect(await inspect(db => db.budget().remaining)).toBeGreaterThan(0);
});

test("two maximum v2 rotations from the physical reservation boundary, the second across midnight", async () => {
  vi.spyOn(config.GROUP_LIMIT, "limit").mockResolvedValue({ success: true });
  vi.spyOn(config.SOURCE_LIMIT, "limit").mockResolvedValue({ success: true });
  const size = 998 * 262140;
  const boundary = 1_000_000_000 - 65536 - size - 15 * 1024 * 1024 - 256 * 1024 - 4096;
  await inspect(db => {
    for (let i = 0; i < 700 && db.storage.sql.databaseSize < boundary - 1100000; ++i)
      db.query("INSERT INTO item VALUES (1,randomblob(32),1,zeroblob(1048576))");
    expect(db.storage.sql.databaseSize).toBeGreaterThanOrEqual(boundary - 1100000);
    expect(db.storage.sql.databaseSize).toBeLessThanOrEqual(boundary);
  });
  for (const round of [1, 2]) {
    if (round === 2) seconds += 86400 - seconds % 86400 - 600;
    const day = Math.floor(seconds / 86400);
    const id = await freeze(size);
    const parts = Array<Bytes>(998).fill(fill(262140, round));
    for (const [i, part] of parts.entries()) {
      if (i % 40 === 0) {
        seconds += 60;
        await result(await post("renew", [id]));
      }
      await result(await upload(id, i, part));
    }
    expect(Math.floor(seconds / 86400)).toBe(day + round - 1);
    const body = await proposal(id, [], [], parts);
    await result(await post("switch", body));
    head = tuple(body[5], 2);
    await inspect(db => {
      expect(db.group()!.epoch).toBe(round + 1);
      expect(db.storage.sql.databaseSize).toBeLessThan(1_000_000_000);
      for (let i = 0; i < 100 && retire(db, BigInt(round + 1)); ++i) seconds++;
      expect(db.query("SELECT k FROM item")).toHaveLength(0);
    });
  }
}, 600000);

test("900 payload and 98 map chunks fit, including controls, retries and three switch attempts", async () => {
  const measured = vi.spyOn(RelayStorage.prototype, "mutation");
  vi.spyOn(config.GROUP_LIMIT, "limit").mockResolvedValue({ success: true });
  vi.spyOn(config.SOURCE_LIMIT, "limit").mockResolvedValue({ success: true });
  await inspect(db => { db.query("UPDATE day_budget SET ordinary=50000,protection=19776"); });
  const id = await freeze(998 * 262140);
  const part = fill(262140, 81);
  const parts = Array(998).fill(part);
  const body = await proposal(id, [], [], parts);
  for (let i = 0; i < 998; ++i) {
    if (i % 40 === 0) {
      seconds += 60;
      await result(await post("renew", [id]));
    }
    if (i === 996 || i === 997) await result(await post("switch", body), 409);
    await result(await upload(id, i, part));
  }
  for (let i = 0; i < 128; ++i) {
    if (i % 40 === 0) seconds += 60;
    await result(await upload(id, i, part));
  }
  seconds += 60;
  for (let i = 26; i < 64; ++i) await result(await post("renew", [id]));
  await result(await post("switch", body));
  const usage = await inspect(db => [db.budget().protection, db.budget().remaining, db.storage.sql.databaseSize]);
  const writes = measured.mock.contexts.map(db => (db as RelayStorage).rowsWritten);
  const maxima = Object.fromEntries(["freeze", "renew", "upload", "switch"].map(kind =>
    [kind, Math.max(...writes.filter((_, i) => measured.mock.calls[i][0].kind === kind))]));
  const total = writes.reduce((n, v) => n + v, 0);
  console.log("maximum", usage, "writes", maxima, total);
  expect(total).toBeLessThanOrEqual(10224);
  expect(maxima.upload).toBeLessThanOrEqual(8);
  expect(Math.max(maxima.freeze, maxima.renew)).toBeLessThanOrEqual(16);
  expect(usage.slice(0, 2)).toEqual([30000, 0]);
  expect(Math.max(...writes)).toBeLessThanOrEqual(64);
}, 180000);

test("removed and previously replaced writers lose receipts and ACKs but the survivor retains both", async () => {
  const survivor = [a.author.id, a.tip.slice(0, 16), 3n, root];
  const removed = [fill(32, 1), fill(16, 1), 1n, root];
  const replaced = [fill(32, 2), fill(16, 2), 1n, root];
  head = signed("manifest", tuple(head[0], 7).with(2, [removed, replaced, survivor]));
  const receipt = [3n, fill(16, 1), fill(16, 2), root, 1n];
  const ack = signed("ack", [tuple(head[0], 7)[0], a.tip.slice(0, 16), 1n, digest("manifest", head), now()]);
  await inspect(db => {
    db.setMeta(1, head);
    db.setMeta(4, [1n, head]);
    for (const slot of [0, 1, 2]) {
      if (slot) {
        const device = fill(32, slot).buffer;
        db.query("INSERT INTO device VALUES (?,x'',x'',1,?)", device, slot === 2 ? 1 : null);
        db.query("INSERT INTO writer VALUES (?,?,?)", slot, device, fill(16, slot).buffer);
      }
      db.setMeta(6 + 2 * slot, receipt);
      db.setMeta(7 + 2 * slot, [ack, ack, now()]);
    }
  });
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  await result(await post("switch", await proposal(id, [removed, survivor])), 400);
  await result(await post("switch", await proposal(id, [survivor])));
  expect(await inspect(db => [6, 7, 8, 9, 10, 11].map(n => db.meta(n))))
    .toEqual([receipt, [ack, ack, now()], null, null, null, null]);
});

test("ordinary exhaustion at both v2 recovery endpoints returns the daily delay", async () => {
  seconds += 86100 - seconds % 86400;
  const peer = await identity(fill(32, 95));
  const call = (route: string, body: Value) => send("POST", "/v2/recovery/" + base64url(locator) + route,
    peer, encode(body), { domain, locator, recovery: admitSeed });
  const prepare = () => call("/prepare", [group, 1n, 1n, peer.id, peer.sign, peer.seal]);
  const usage = (n: number) => inspect(db => { db.query("UPDATE day_budget SET ordinary=?", n); });
  await inspect(db => { db.charge(50000 - db.budget().ordinary, "ordinary"); });
  await refusal(await prepare(), 300n);
  await usage(0);
  await result(await prepare());
  const next = await addition(a.statement, a.tip, a.author, peer, null);
  const fields = [[2n, generation, group, 1n, 2n, next.tip], 2n, [], root, next.tip, digest("manifest", head), peer.id];
  const manifest = [fields, sign(peer.key, ["ararat-sync/v2/manifest", fields])];
  await usage(50000);
  await refusal(await call("/devices", [...tuple(decode(next.body), 5), manifest, null]), 300n);
});

test("recovery installs the admitted signer, revokes old credentials and invalidates an invitation", async () => {
  seconds += 86390 - seconds % 86400;
  const newcomer = await identity(fill(32, 97));
  await inspect(db => {
    for (let i = 1; i < 8; ++i) {
      const device = fill(32, i).buffer;
      db.query("INSERT INTO device VALUES (?,x'',x'',1,NULL)", device);
      db.query("INSERT INTO writer VALUES (?,?,?)", i + 2, device, fill(16, i).buffer);
    }
    for (const slot of [0, 3, 4, 5, 6, 7, 8, 9]) {
      db.setMeta(6 + 2 * slot, [1n, null, null, root, 1n]);
      db.setMeta(7 + 2 * slot, [head, head, now()]);
    }
    db.setMeta(-2, []);
    db.setMeta(5, [now() / 86400n, 0n]);
  });
  const pair = fill(16, 85);
  await result(await send("POST", path + "/pair/" + base64url(pair), a.author, encode([]), { pair, domain }));
  const recovery = "/v2/recovery/" + base64url(locator);
  const admission = [group, 1n, 1n, newcomer.id, newcomer.sign, newcomer.seal];
  await result(await send("POST", recovery + "/prepare", newcomer, encode(admission), { domain, locator, recovery: admitSeed }));
  const request = (action: string, body: Value) => send("POST", path + "/" + action, newcomer,
    encode(body), { domain, recovery: admitSeed });
  const parent = digest("manifest", head);
  await inspect(db => { db.query("UPDATE day_budget SET protection=27737"); });
  await refusal(await request("freeze", [a.tip, parent, BigInt(size)]), 86400n - now() % 86400n);
  await inspect(db => { db.query("UPDATE day_budget SET protection=27736"); });
  const [id] = tuple(await result(await request("freeze", [a.tip, parent, BigInt(size)])), 3);
  seconds += 11;
  expect(await result(await request("renew", [id]))).toEqual([now() + 1800n, 0n]);
  for (const [i, b] of chunks.entries()) await result(await request("upload", [id, BigInt(i), b]));
  const [, , , index, capsule] = await proposal(id);
  const box = encode([fill(32, 18), fill(119, 20)]);
  const base = digest("index", index);
  const proof = sign(newcomer.key, ["ararat-sync/v1/admit", group, a.tip, 2n, null,
    newcomer.id, newcomer.sign, newcomer.seal]);
  const statement = [...a.statement];
  statement.splice(3, 14, 2n, 2n, a.tip, "recover-rotate", [[newcomer.id, newcomer.sign, newcomer.seal]],
    fill(32, 24), ed25519.getPublicKey(read), fill(32, 25), fill(32, 26), await hash(binary(capsule)),
    [[newcomer.id, await hash(box)]], [base, []], [newcomer.id, null, proof], null);
  const signer = ["recovery", a.statement[11]];
  const entry = encode([statement, signer, sign(admitSeed, ["ararat-sync/v1/roster", statement, signer])]);
  const tip = await hash(entry);
  const fields = [[2n, generation, group, 2n, 2n, tip], 2n, [], root, tip, parent, newcomer.id];
  const manifest = [fields, sign(newcomer.key, ["ararat-sync/v2/manifest", fields])];
  const link = [parent, digest("manifest", manifest), root, root, tip, base, tuple(index, 7)[2]];
  const body = [entry, [[newcomer.id, box]], id, index, capsule, manifest, sign(newcomer.key, ["ararat-sync/v2/rotation", link])];
  const measured = vi.spyOn(RelayStorage.prototype, "mutation");
  await result(await request("switch", body));
  const writes = (measured.mock.contexts[0] as RelayStorage).rowsWritten;
  console.log("recovery replacing eight devices", writes);
  expect(writes).toBeLessThanOrEqual(64);
  await result(await send("POST", path + "/switch", newcomer, encode(body), { domain }));
  await result(await send("GET", recovery, null, undefined, { locator, recovery: recoverySeed }), 401);
  await result(await send("POST", "/v2/pair/" + base64url(pair), null, encode(["reserve", newcomer.sign])), 404);
  await result(await post("freeze", [tip, digest("manifest", manifest), 65n]), 403);
  const bootstrap = await send("GET", path + "/bootstrap?after=1", newcomer, undefined, { domain });
  expect(tuple(await result(bootstrap), 5)[3]).toEqual(box);
  expect(await inspect(db => db.writer(newcomer.id)?.incarnation)).toEqual(tip.slice(0, 16));
});

test("a replacement inherits contact but starts a fresh sequence, and the old position lasts until rotation", async () => {
  const incoming = await identity(fill(32, 95));
  const old = [a.author.id, a.tip.slice(0, 16), 3n, root];
  head = signed("manifest", tuple(head[0], 7).with(2, [old]));
  const ack = signed("ack", [tuple(head[0], 7)[0], old[1], 1n, digest("manifest", head), now()]);
  await inspect(db => {
    db.setMeta(1, head);
    db.setMeta(4, [1n, head]);
    db.setMeta(6, [3n, fill(16, 1), fill(16, 2), root, 1n]);
    db.setMeta(7, [ack, ack, now()]);
  });
  const next = await addition(a.statement, a.tip, a.author, incoming, null, null);
  const fields = [[2n, generation, group, 1n, 2n, next.tip], 2n, [old], root, next.tip, digest("manifest", head), incoming.id];
  const manifest = [fields, sign(incoming.key, ["ararat-sync/v2/manifest", fields])];
  const update = [...tuple(decode(next.body), 5), manifest, null];
  await result(await post("membership", update));
  await result(await post("membership", update), 403);
  const bootstrap = await send("GET", path + "/bootstrap?after=1", a.author, undefined, { domain });
  expect(tuple(await result(bootstrap), 5).slice(1, 3)).toEqual([next.tip, [update[0]]]);
  expect(await inspect(db => db.committed(a.author.id, a.tip.slice(0, 16)))).toBe(3n);
  expect(await inspect(db => db.writer(incoming.id)?.receipt)).toBeNull();
  expect(await inspect(db => db.meta(db.writer(incoming.id)!.ackSlot))).toEqual([ack, ack, now()]);
  await inspect(db => { db.query("UPDATE sync_group SET epoch=2"); });
  expect(await inspect(db => db.committed(a.author.id, a.tip.slice(0, 16)))).toBe(0n);
});

test("a lost lease requires review, and UTC exhaustion cannot switch a complete stage", async () => {
  seconds += 86390 - seconds % 86400;
  const id = await freeze();
  for (const i of chunks.keys()) await result(await upload(id, i));
  seconds += 11;
  await inspect(db => {
    db.query("UPDATE day_budget SET day=?, protection=27737, remaining=0", Number(now() / 86400n));
  });
  await refusal(await post("switch", await proposal(id)), 86399n);
  expect(await inspect(db => [db.group()?.epoch, db.lease(db.group()!), db.meta(1)])).toEqual([1, undefined, head]);
  seconds += 86400;
  const next = await freeze();
  expect(next).not.toEqual(id);
  await result(await upload(id, 0), 409);
  await result(await post("abort", [next]));
  await runDurableObjectAlarm(relay());
  expect(await inspect(db => db.query("SELECT n FROM base"))).toEqual([]);
});

test("the last charged retry and control succeed and the next releases the lease", async () => {
  const id = await freeze();
  await result(await upload(id, 0));
  await inspect(db => { db.query("UPDATE rotation SET retries=127"); });
  await result(await upload(id, 0));
  await refusal(await upload(id, 0), null);
  const next = await freeze();
  await inspect(db => { db.query("UPDATE rotation SET controls=63"); });
  await result(await post("renew", [next]));
  await refusal(await post("renew", [next]), null);
  expect(await inspect(db => db.lease(db.group()!))).toBeUndefined();
});

test("a late proof collision rolls back the complete switch and leaves the stage retryable", async () => {
  const id = await freeze();
  const slot = signed("slot", [tuple(head[0], 7)[0], a.author.id, a.tip.slice(0, 16), 1n, fill(16, 77), now() + 5n]);
  await result(await send("POST", path + "/epochs/1/slot", a.author, encode(slot),
    { domain, epoch: 1n, read: epochSeed }), 409);
  for (const i of chunks.keys()) await result(await upload(id, i));
  const body = await proposal(id);
  const snapshot = () => inspect(db => ["sync_group", "roster", "device", "writer", "meta", "handoff", "lease",
    "rotation", "base", "day_budget", "nonce"].map(name => db.query("SELECT * FROM " + name)));
  await inspect(db => { db.query("INSERT INTO proof VALUES (2,x'')"); });
  const frozen = await snapshot();
  await result(await post("switch", body), 500);
  expect(await snapshot()).toEqual(frozen);
  await inspect(db => { db.query("DELETE FROM proof WHERE v=2"); });
  await result(await post("switch", body));
});

test("after a lost addition response the sponsor verifies the submitted entry via bootstrap", async () => {
  const incoming = await identity(fill(32, 96));
  const pair = fill(16, 85);
  await result(await send("POST", path + "/pair/" + base64url(pair), a.author, encode([]), { pair, domain }));
  await result(await send("POST", "/v2/pair/" + base64url(pair), null, encode(["reserve", incoming.sign])));
  const next = await addition(a.statement, a.tip, a.author, incoming, pair);
  const scope = [2n, generation, group, 1n, 2n, next.tip];
  const manifest = signed("manifest", [scope, 2n, [], root, next.tip, digest("manifest", head), a.author.id]);
  const update = [...tuple(decode(next.body), 5), manifest, null];
  await result(await post("membership", update));
  await result(await post("membership", update), 409);
  const bootstrap = await send("GET", path + "/bootstrap?after=1", a.author, undefined, { domain });
  expect(tuple(await result(bootstrap), 5).slice(1, 3)).toEqual([next.tip, [update[0]]]);
});

test("a rotation request sent again after it was cancelled cannot stop the group", async () => {
  const body = encode([tuple(head[0], 7)[4], digest("manifest", head), BigInt(size)]);
  const request = await signedRequest("POST", path + "/freeze", a.author, body, { domain });
  const id = tuple(await result(await SELF.fetch(request.clone())), 3)[0];
  await result(await post("abort", [id]));
  const state = () => inspect(db => [db.lease(db.group()!), db.budget()]);
  const before = await state();
  await result(await SELF.fetch(request), 401);
  expect(await state()).toEqual(before);
});
