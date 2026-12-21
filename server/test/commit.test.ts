import { evictDurableObject, reset, runInDurableObject } from "cloudflare:test";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import vectors from "../../core/ararat-core/tests/fixtures/sync-v2/vectors.json";
import { RelayStorage } from "../src/storage";
import { requestDigest } from "../src/state";
import { base64url, binary, decode, encode, equal, hash, now, tuple, type Value } from "../src/wire";
import { config, epochSeed, fill, generation, identity, result, send, sign, sql as legacySql } from "./support";

const read = (name: keyof typeof vectors) =>
  decode(Uint8Array.from(vectors[name].match(/../g)!, pair => parseInt(pair, 16)));
const seed = fill(32, 7);
const signed = (domain: string, value: Value) => [value, sign(seed, ["ararat-sync/v2/" + domain, value])];
const scope = tuple(read("scope"), 6).with(1, generation);
const path = "/v2/groups/" + base64url(binary(scope[2])) + "/epochs/3/";
const slot = tuple(tuple(tuple(read("ticket"), 6)[0], 2)[0], 6).with(0, scope);
const batch = tuple(tuple(read("batch"), 2)[0], 6);
const reads = tuple(batch[4], 4).map(r => tuple(r, 3));
const previous = reads.find(r => r[1] !== null && r[2] === null)!;
const anchor = tuple(tuple(read("parent"), 2)[0], 7).with(0, scope);
const parent = [anchor, sign(fill(32, 31), ["ararat-sync/v2/manifest", anchor])];
const relay = () => config.RELAY.getByName("v2/" + config.DEPLOYMENT_GENERATION);
const sql = <T>(work: (db: SqlStorage) => T) => runInDurableObject(relay(), (_, ctx) => work(ctx.storage.sql));
let seconds = 1800000000;

beforeEach(async () => {
  await reset();
  seconds = 1800000000;
  vi.spyOn(Date, "now").mockImplementation(() => seconds * 1000);
  const epoch = await identity(epochSeed);
  await sql(db => {
    db.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
      recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
      VALUES (1, ?, 3, 4, ?, x'', ?, x'', x'', x'', x'', x'', x'', 0)`,
      binary(scope[2]), binary(scope[5]), epoch.sign);
    db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", binary(slot[1]), binary(read("key")));
    db.exec("INSERT INTO writer VALUES (0, ?, ?), (1, ?, ?)", binary(slot[1]), binary(slot[2]),
      binary(read("parentDevice")), fill(16, 32));
    db.exec("INSERT INTO meta VALUES (1, ?), (2, ?), (3, ?), (4, ?), (8, ?)",
      encode(parent), encode([0n, fill(32, 21), 2n]), encode(fill(1, 0)), encode([1n, null]),
      encode([2n, fill(16, 1), fill(16, 2), fill(32, 3), 4n]));
    db.exec("INSERT INTO item VALUES (3, ?, 4, ?)", binary(previous[0]), encode([previous[1], null]));
    db.exec("INSERT INTO day_budget VALUES (1, ?, 0, 0, 0, 0)", Number(now() / 86400n));
  });
});
afterEach(() => { vi.restoreAllMocks(); });

async function post(action: string, body: Value, epoch = 3n) {
  return send("POST", path.replace("/3/", "/" + epoch + "/") + action, await identity(seed), encode(body),
    { epoch, read: epochSeed, domain: "ararat-sync/v2/request" });
}

async function reserve() {
  const [ticket, preceding] = tuple(await result(await post("slot", signed("slot", slot))), 2);
  expect(preceding).toEqual(parent);
  return tuple(ticket, 6);
}

async function attempt(ticket: Value[], fields = batch, bodies = tuple(tuple(read("commit"), 2)[1], 4)) {
  const change = signed("batch", fields.with(0, ticket));
  const digest = await hash(encode(["ararat-sync/v2/batch", change]));
  const head = tuple(tuple(read("manifest"), 2)[0], 7);
  const positions = tuple(head[2], 2).map(p => {
    const position = tuple(p, 4);
    return equal(binary(position[0]), binary(slot[1])) ? position.with(3, digest) : p;
  });
  return [[change, signed("manifest", head.with(0, scope).with(2, positions).with(4, digest).with(5, ticket[4]))], bodies];
}

const snapshot = () => sql(db => ["item", "meta", "proof", "nonce", "day_budget"].map(table =>
  db.exec("SELECT * FROM " + table).toArray()));

test("v1 keeps its own tables and cannot authenticate a v2 slot", async () => {
  const tables = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name IN ('base','item','proof','meta','writer')";
  expect(await legacySql(db => db.exec(tables).toArray())).toEqual([]);
  expect(await sql(db => db.exec(tables).toArray())).toHaveLength(5);
  const sender = await identity(seed);
  await result(await send("POST", path + "slot", sender, encode(signed("slot", slot)),
    { epoch: 3n, read: epochSeed }), 401);
  await reserve();
});

test("lost slot reply, busy, sleep and expired unsent commit consume no sequence", async () => {
  const initial = await snapshot();
  const first = await reserve();
  seconds += 3;
  expect(await reserve()).toEqual(first);
  const busy = await post("slot", signed("slot", slot.with(4, fill(16, 99))));
  await result(busy, 409);
  expect(busy.headers.get("Retry-After")).toBe("2");
  seconds += 2;
  const old = await attempt(first);
  await result(await post("commit", old), 409);
  const next = await reserve();
  expect(next[1]).not.toEqual(first[1]);
  expect(next[3]).toBe(now() + 3n);
  await result(await post("commit", old), 409);
  expect(await snapshot()).toEqual(initial);
  await result(await post("commit", await attempt(next)));
  await result(await post("commit", old), 409);
  await result(await post("slot", signed("slot", slot)), 409);
});

test("eviction loses only reservations, concurrent deliveries and lost replies return one receipt", async () => {
  const transactions = vi.spyOn(RelayStorage.prototype, "run");
  const lost = await attempt(await reserve());
  await evictDurableObject(relay());
  await result(await post("commit", lost), 409);
  const body = await attempt(await reserve());
  const receipt = [5n, await requestDigest(encode(body))];
  const results = await Promise.all([post("commit", body), post("commit", body)]);
  for (const response of results) expect(await result(response)).toEqual(receipt);
  const written = transactions.mock.contexts.map(db => (db as RelayStorage).rowsWritten);
  console.log("slot, evicted attempt, slot, concurrent commits", written);
  expect(written.slice(0, 3)).toEqual([0, 0, 0]);
  expect(written.slice(3).sort((a, b) => a - b)).toEqual([0, 16]);
  const committed = await snapshot();
  await result(await post("commit", [body[0], []]), 409);
  expect(committed[0]).toHaveLength(4);
  expect(committed[0].every(row => row.v === 5)).toBe(true);
  const [proof, bodies] = body;
  expect(committed[2]).toEqual([{ v: 5, b: encode(proof).buffer }]);
  expect(committed[1].find(row => row.n === 1)?.b).toEqual(encode(proof[1]).buffer);
  for (const [i, write] of tuple(batch[5], 4).entries()) {
    const [id, descriptor] = tuple(write, 2);
    expect(committed[0]).toContainEqual({ e: 3, k: binary(id).slice().buffer, v: 5,
      b: encode([descriptor, bodies[i]]).buffer });
  }
  expect(committed[3]).toHaveLength(0);
  expect(committed[4][0].ordinary).toBe(17);
  expect(decode(new Uint8Array(committed[1].find(row => row.n === 3)!.b as ArrayBuffer))).toEqual(fill(1, 192));
  seconds += 600;
  await evictDurableObject(relay());
  expect(await result(await post("commit", body))).toEqual(receipt);
  expect(await snapshot()).toEqual(committed);
  await sql(db => { db.exec("UPDATE sync_group SET epoch = 4, revision = 5"); });
  expect(await result(await post("commit", body, 4n))).toEqual(receipt);
  await sql(db => { db.exec("UPDATE device SET removed = 5"); });
  await result(await post("commit", body, 4n), 403);
});

test("rechecks registration, roster, floor, overrides and ordinary budget without partial writes", async () => {
  await result(await post("slot", signed("slot", slot.with(3, 2n))), 409);
  await result(await post("slot", signed("slot", slot.with(0, read("scope")))), 400);
  const ticket = await reserve();
  const body = await attempt(ticket);
  const initial = await snapshot();
  await sql(db => {
    db.exec("INSERT INTO lease SELECT 1, x'', x'', 'rotation', roster_hash, x'', x'', ?, 0, 0 FROM sync_group", seconds + 30);
  });
  await result(await post("slot", signed("slot", slot)), 409);
  await result(await post("commit", body), 409);
  await sql(db => { db.exec("DELETE FROM lease"); });
  await result(await post("commit", [body[0], []]), 400);
  expect(await snapshot()).toEqual(initial);
  for (const [change, restore, status] of [
    ["UPDATE writer SET incarnation = zeroblob(16) WHERE slot = 0", "UPDATE writer SET incarnation = x'06060606060606060606060606060606' WHERE slot = 0", 400],
    ["UPDATE sync_group SET revision = 5", "UPDATE sync_group SET revision = 4", 400],
    ["UPDATE meta SET b = x'8202f6' WHERE n = 4", "UPDATE meta SET b = x'8201f6' WHERE n = 4", 400],
    ["UPDATE item SET e = 2", "UPDATE item SET e = 3", 400],
    ["UPDATE day_budget SET ordinary = 49984", "UPDATE day_budget SET ordinary = 49983", 507],
  ] as const) {
    await sql(db => { db.exec(change); });
    const before = await snapshot();
    await result(await post("commit", body), status);
    expect(await snapshot()).toEqual(before);
    await sql(db => { db.exec(restore); });
  }
  await result(await post("commit", body));
});

test("release invalidates only that attempt and unwritten base references stay unmasked", async () => {
  const ticket = await reserve();
  await result(await post("release", ticket));
  await result(await post("commit", await attempt(ticket)), 409);
  const i = reads.indexOf(previous);
  const update = batch.with(5, [tuple(batch[5], 4)[i]]);
  const row = tuple(tuple(read("commit"), 2)[1], 4)[i];
  const transactions = vi.spyOn(RelayStorage.prototype, "run");
  await result(await post("commit", await attempt(await reserve(), update, [row])));
  const written = transactions.mock.contexts.map(db => (db as RelayStorage).rowsWritten);
  console.log("slot, update", written);
  expect(written).toEqual([0, 6]);
  const committed = await snapshot();
  const cleanup = await sql(db => {
    const cursor = db.exec("DELETE FROM proof WHERE v = 5");
    cursor.toArray();
    return cursor.rowsWritten;
  });
  console.log("proof cleanup", cleanup);
  expect(cleanup).toBe(1);
  expect(committed[4][0].ordinary).toBe(8);
  expect(decode(new Uint8Array(committed[1].find(r => r.n === 3)!.b as ArrayBuffer))).toEqual(fill(1, 0));
});

test("a proof collision rolls back the item, bitmap and budget writes and preserves the ticket", async () => {
  const body = await attempt(await reserve());
  await sql(db => { db.exec("INSERT INTO proof VALUES (5, x'')"); });
  const initial = await snapshot();
  await result(await post("commit", body), 500);
  expect(await snapshot()).toEqual(initial);
  await sql(db => { db.exec("DELETE FROM proof WHERE v = 5"); });
  await result(await post("commit", body));
  const next = signed("slot", slot.with(3, 2n).with(4, fill(16, 44)));
  const [ticket, head] = tuple(await result(await post("slot", next)), 2);
  expect(tuple(ticket, 6)[5]).toBe(6n);
  expect(head).toEqual(body[0][1]);
  await result(await post("commit", body));
  expect(tuple(await result(await post("slot", next)), 2)[0]).toEqual(ticket);
});

test("dependencies must refer to an already committed sequence of that incarnation", async () => {
  const ticket = await reserve();
  const dependency = tuple(tuple(batch[3], 1)[0], 4);
  const before = await snapshot();
  for (const invalid of [dependency.with(2, 3n), dependency.with(1, fill(16, 77))]) {
    await result(await post("commit", await attempt(ticket, batch.with(3, [invalid]))), 400);
    expect(await snapshot()).toEqual(before);
  }
  await result(await post("commit", await attempt(ticket)));
});

test("a peer and a delayed release cannot cancel the current reservation", async () => {
  const peer = await identity(fill(32, 31));
  await sql(db => { db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", peer.id, peer.sign); });
  const first = await reserve();
  await result(await post("release", first));
  const current = await reserve();
  const before = await snapshot();
  await result(await post("release", first), 409);
  expect(await snapshot()).toEqual(before);
  expect(await reserve()).toEqual(current);
  await result(await send("POST", path + "release", peer, encode(current),
    { epoch: 3n, read: epochSeed, domain: "ararat-sync/v2/request" }), 403);
  expect(await snapshot()).toEqual(before);
  await result(await post("commit", await attempt(current)));
});

test("insufficient physical space leaves the budget and ticket available for retry", async () => {
  const body = await attempt(await reserve());
  const before = await snapshot();
  vi.spyOn(RelayStorage.prototype, "fits").mockReturnValueOnce(false);
  await result(await post("commit", body), 507);
  expect(await snapshot()).toEqual(before);
  await result(await post("commit", body));
});

test("a current read key does not authorize a different epoch in the URL", async () => {
  const body = await attempt(await reserve());
  const before = await snapshot();
  await result(await post("commit", body, 4n), 409);
  expect(await snapshot()).toEqual(before);
  await result(await post("commit", body));
});

test.each(["UPDATE device SET removed = 5", "UPDATE sync_group SET read_key = zeroblob(32)"])(
  "authorization is checked again after authentication and %s", async change => {
    const body = await attempt(await reserve());
    const before = await snapshot();
    vi.spyOn(RelayStorage.prototype, "run").mockImplementationOnce(function(this: RelayStorage, mutate) {
      this.query(change);
      return this.storage.transactionSync(mutate);
    });
    await result(await post("commit", body), 403);
    expect(await snapshot()).toEqual(before);
  });

test("only the original registered writer can resolve a receipt", async () => {
  const peer = await identity(fill(32, 31));
  const body = await attempt(await reserve());
  await result(await post("commit", body));
  await sql(db => {
    db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", peer.id, peer.sign);
    db.exec("UPDATE writer SET incarnation = ? WHERE slot = 1", binary(slot[2]));
  });
  const before = await snapshot();
  await result(await send("POST", path + "commit", peer, encode(body),
    { epoch: 3n, read: epochSeed, domain: "ararat-sync/v2/request" }), 400);
  await sql(db => { db.exec("UPDATE writer SET incarnation = zeroblob(16) WHERE slot = 0"); });
  await result(await post("commit", body), 400);
  expect(await snapshot()).toEqual(before);
});

test("a matching digest cannot override inconsistent receipt fields", async () => {
  const body = await attempt(await reserve());
  await result(await post("commit", body));
  const receipt = await sql(db =>
    tuple(decode(new Uint8Array(db.exec<{ b: ArrayBuffer }>("SELECT b FROM meta WHERE n = 6").one().b)), 5));
  for (const changed of [receipt.with(1, fill(16, 0)), receipt.with(2, fill(16, 0))]) {
    await sql(db => { db.exec("UPDATE meta SET b = ? WHERE n = 6", encode(changed)); });
    const before = await snapshot();
    await result(await post("commit", body), 409);
    expect(await snapshot()).toEqual(before);
  }
});

test("a writer sequence overtaken during a reservation is a conflict", async () => {
  const body = await attempt(await reserve());
  await sql(db => { db.exec("INSERT INTO meta VALUES (6, ?)",
    encode([2n, fill(16, 61), fill(16, 62), fill(32, 63), 6n])); });
  const before = await snapshot();
  await result(await post("commit", body), 409);
  expect(await snapshot()).toEqual(before);
});

test("retired receipts bound dependencies until the epoch changes", async () => {
  await sql(db => { db.exec("INSERT INTO device VALUES (?, ?, x'', 1, 4)", binary(read("parentDevice")), binary(read("parentKey"))); });
  await evictDurableObject(relay());
  const ticket = await reserve();
  const dep = tuple(tuple(batch[3], 1)[0], 4);
  const submit = async (p: Value) => post("commit", await attempt(ticket, batch.with(3, [p])));
  await result(await submit(dep.with(2, 3n)), 400);
  await result(await submit(dep.with(3, fill(32, 0))), 400);
  await result(await submit(dep.with(2, 1n).with(3, fill(32, 0))));
  const slots = () => sql(db => [db.exec("SELECT slot FROM writer ORDER BY slot").toArray(),
    db.exec("SELECT n FROM meta WHERE n >= 6 ORDER BY n").toArray()]);
  expect(await slots()).toEqual([[{slot: 0}, {slot: 1}], [{n: 6}, {n: 8}]]);
  await sql(db => { db.exec("UPDATE sync_group SET epoch = 4, revision = 5"); });
  expect(await slots()).toEqual([[{slot: 0}], [{n: 6}]]);
});

const page = (cursor: Value, limit = 128n, freeze = false) => post("page", [cursor, limit, freeze]);
const fetchPage = async (cursor: Value, limit?: bigint) => tuple(await result(await page(cursor, limit)), 6);

test("pages return the signed proof once and split tied IDs in byte order", async () => {
  const [proof, bodies] = await attempt(await reserve());
  await result(await post("commit", [proof, bodies]));
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  const expected = tuple(batch[5], 4).map((write, i) => {
    const [id, descriptor] = tuple(write, 2);
    return [5n, id, encode([descriptor, bodies[i]])];
  });
  for (let i = 0; i < 5; ++i) {
    const [head, proofs, items, , done] = await fetchPage(4n);
    expect([head, proofs, items, done]).toEqual([proof[1], [[5n, encode(proof)]], expected, true]);
  }
  const counts = measured.mock.contexts.map(db => (db as RelayStorage).rowsRead);
  console.log("page reads, one proof and four items", counts);
  expect(counts).toEqual([14, 14, 14, 14, 14]);
  expect(Math.max(...counts)).toBeLessThanOrEqual(32);
  const [, proofs, first, cursor, done] = await fetchPage(4n, 3n);
  expect([proofs, first, done]).toEqual([[[5n, encode(proof)]], expected.slice(0, 2), false]);
  const [, rest, last, , complete] = await fetchPage(cursor);
  expect([rest, last, complete]).toEqual([[], expected.slice(2), true]);
});

test("a pending row overwritten between pages extends the cut to the new head", async () => {
  await sql(db => {
    db.exec("INSERT INTO proof VALUES (4, ?)", encode(parent));
    db.exec("INSERT INTO item VALUES (3, ?, 4, x'01')", fill(32, 0));
  });
  const [, , first, cursor, done] = await fetchPage(3n, 2n);
  expect([first, done]).toEqual([[[4n, fill(32, 0), fill(1, 1)]], false]);
  const change = await attempt(await reserve());
  await result(await post("commit", change));
  const [head, proofs, items, , complete] = await fetchPage(cursor);
  expect([head, proofs, complete]).toEqual([change[0][1], [[5n, encode(change[0])]], true]);
  expect(tuple(items, 4).map(row => tuple(row, 3)[0])).toEqual([5n, 5n, 5n, 5n]);
});

test.each(["requests", "reads"])("page %s stop until UTC rollover and resume after eviction", async column => {
  await result(await post("commit", await attempt(await reserve())));
  const [, , first, cursor] = await fetchPage(4n, 2n);
  await sql(db => db.exec("UPDATE page_budget SET " + column + " = ?", column === "requests" ? 8000 : 2499969).toArray());
  const stopped = await page(cursor);
  await result(stopped, 429);
  expect(stopped.headers.get("Retry-After")).toBe(String(86400 - seconds % 86400));
  await evictDurableObject(relay());
  await result(await page(cursor), 429);
  seconds += 86400 - seconds % 86400;
  const resumed = await fetchPage(cursor);
  expect(await fetchPage(cursor)).toEqual(resumed);
  const [, proofs, rest, , done] = resumed;
  expect([proofs, done]).toEqual([[], true]);
  expect([...tuple(first, 1), ...tuple(rest, 3)].map(row => tuple(row, 3)[1]))
    .toEqual(tuple(batch[5], 4).map(write => tuple(write, 2)[0]));
});

test("base replacement invalidates explicit cursors", async () => {
  const [, , , cursor] = await fetchPage(4n);
  await sql(db => db.exec("UPDATE meta SET b = ? WHERE n = 2", encode([1n, fill(32, 22), 0n])).toArray());
  await result(await page(cursor), 409);
  expect(tuple((await fetchPage(4n))[3], 4)[0]).toEqual(fill(32, 22));
});

test("read lease excludes slots, survives eviction and cannot displace an outstanding ticket", async () => {
  const ticket = await reserve();
  await result(await page(4n, 1n, true), 409);
  await result(await post("release", ticket));
  expect(tuple(await result(await page(4n, 1n, true)), 6)[5]).toBe(now() + 5n);
  await evictDurableObject(relay());
  const blocked = await post("slot", signed("slot", slot));
  await result(blocked, 409);
  expect(blocked.headers.get("Retry-After")).toBe("5");
  seconds += 5;
  await reserve();
});

test("page requires v2 signatures and bounds the cursor and row count", async () => {
  await result(await send("POST", path + "page", await identity(seed), encode([4n, 1n, false]),
    { epoch: 3n, read: epochSeed }), 401);
  await result(await page(4n, 129n), 400);
  await result(await page([fill(32, 21), 4n, 4n, fill(31, 1)]), 400);
  await result(await page(5n), 409);
});

test("bulk pages meter actual scans including lookahead and stop before the next large body", async () => {
  await sql(db => {
    db.exec("INSERT INTO proof VALUES (4, ?)", encode(parent));
    for (let i = 0; i < 130; ++i) db.exec("INSERT INTO item VALUES (3, ?, 4, x'01')", fill(32, i));
  });
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  const [, , first, cursor, done] = await fetchPage(3n);
  expect(first).toHaveLength(127);
  expect(done).toBe(false);
  const [, , rest, , complete] = await fetchPage(cursor);
  expect(rest).toHaveLength(4);
  expect(complete).toBe(true);
  const counts = measured.mock.contexts.map(db => (db as RelayStorage).rowsRead);
  console.log("bulk page reads, 128 and 4 records", counts);
  expect(counts).toEqual([138, 14]);
  expect(await sql(db => db.exec("SELECT reads,requests FROM page_budget").one()))
    .toEqual({ reads: 152, requests: 2 });
  await sql(db => { db.exec("UPDATE item SET b = zeroblob(600000) WHERE k IN (?, ?)", fill(32, 127), fill(32, 128)); });
  const [, , large, next, more] = await fetchPage(cursor);
  expect(large).toHaveLength(1);
  expect(more).toBe(false);
  expect((await fetchPage(next))[2]).toHaveLength(3);
});

test("the final daily request shrinks to the remaining scan budget", async () => {
  await result(await post("commit", await attempt(await reserve())));
  await sql(db => { db.exec("INSERT INTO page_budget VALUES (1, ?, 2499968, 7999, 0)", Number(now() / 86400n)); });
  const [, proofs, items, cursor, done] = await fetchPage(4n);
  expect(proofs).toHaveLength(1);
  expect(items).toHaveLength(3);
  expect(done).toBe(false);
  const counters = await sql(db => db.exec("SELECT requests, reads FROM page_budget").one());
  expect(counters.requests).toBe(8000);
  expect(counters.reads).toBeLessThanOrEqual(2500000);
  await result(await page(cursor), 429);
});

test("ordered proof pages reject gaps and cursors below the collection floor", async () => {
  await result(await post("commit", await attempt(await reserve())));
  await result(await page(3n), 409);
  await sql(db => { db.exec("INSERT INTO proof VALUES (4, ?)", encode(parent)); });
  const [, proofs, items, cursor, done] = await fetchPage(3n, 1n);
  expect([proofs, items, done]).toEqual([[[4n, encode(parent)]], [], false]);
  expect((await fetchPage(cursor, 1n))[1]).toHaveLength(1);
  await sql(db => { db.exec("UPDATE meta SET b = ? WHERE n = 4", encode([5n, parent])); });
  await result(await page(cursor), 409);
});

test("a lost reply can only resume from the client's last durable cursor", async () => {
  await result(await post("commit", await attempt(await reserve())));
  const cursor = (await fetchPage(4n, 2n))[3];
  const lost = await fetchPage(cursor, 1n);
  await evictDurableObject(relay());
  await result(await page(null), 400);
  expect(await fetchPage(cursor, 1n)).toEqual(lost);
  expect(tuple(lost[2], 1)[0]).toEqual(tuple((await fetchPage(4n))[2], 4)[1]);
});

test("an ordinary page spends one reserved write and no ordinary or protected writes", async () => {
  const before = await snapshot();
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  await fetchPage(4n);
  await fetchPage(4n);
  expect(measured.mock.contexts.map(db => (db as RelayStorage).rowsWritten)).toEqual([1, 1]);
  expect(await snapshot()).toEqual(before);
  expect(await sql(db => db.exec("SELECT requests FROM page_budget").one())).toEqual({ requests: 2 });
});

test("a missing final proof and item positions ahead of proofs are conflicts", async () => {
  await result(await page(3n), 409);
  await sql(db => { db.exec("INSERT INTO proof VALUES (4, ?)", encode(parent)); });
  await result(await page([fill(32, 21), 3n, 4n, fill(32, 0)]), 409);
});

test("a byte-limited proof page defers items until the last proof", async () => {
  await sql(db => { db.exec("INSERT INTO proof VALUES (3, zeroblob(600000)), (4, zeroblob(600000))"); });
  const [, proofs, items, cursor, done] = await fetchPage(2n);
  expect(tuple(tuple(proofs, 1)[0], 2)[0]).toBe(3n);
  expect([items, done]).toEqual([[], false]);
  const [, rest, rows, , complete] = await fetchPage(cursor);
  expect(tuple(tuple(rest, 1)[0], 2)[0]).toBe(4n);
  expect(rows).toHaveLength(1);
  expect(complete).toBe(true);
});

const pageState = () => sql(db => ["page_budget", "lease", "nonce", "day_budget"].map(table =>
  db.exec("SELECT * FROM " + table).toArray()));

test("a refused lease leaves both budgets and the nonce unchanged", async () => {
  await sql(db => { db.exec("UPDATE day_budget SET ordinary = 50000"); });
  const before = await pageState();
  await result(await page(4n, 1n, true), 507);
  expect(await pageState()).toEqual(before);
});

test("read leases leave a five-second publication window across midnight and eviction", async () => {
  seconds += 86400 - seconds % 86400 - 5;
  await result(await page(4n, 1n, true));
  const busy = await page(4n, 1n, true);
  await result(busy, 409);
  expect(busy.headers.get("Retry-After")).toBe("5");
  seconds += 5;
  await evictDurableObject(relay());
  await fetchPage(4n);
  const blocked = await page(4n, 1n, true);
  await result(blocked, 409);
  expect(blocked.headers.get("Retry-After")).toBe("5");
  await result(await post("slot", signed("slot", slot.with(5, now() + 5n))));
  seconds += 5;
  await result(await page(4n, 1n, true));
});

test("unexpected scan costs beyond the reservation roll back the lease and counters", async () => {
  await fetchPage(4n);
  await sql(db => { db.exec("UPDATE page_budget SET reads = 2499968"); });
  const before = await pageState();
  const meta = RelayStorage.prototype.meta;
  vi.spyOn(RelayStorage.prototype, "meta").mockImplementationOnce(function (this: RelayStorage, slot) {
    this.rowsRead += 32;
    return meta.call(this, slot);
  });
  await result(await page(4n, 1n, true), 429);
  expect(await pageState()).toEqual(before);
});
