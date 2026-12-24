import { evictDurableObject, reset, runDurableObjectAlarm, runInDurableObject } from "cloudflare:test";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import vectors from "../../core/ararat-core/tests/fixtures/sync-v2/vectors.json";
import { collect } from "../src/collection";
import { RelayStorage } from "../src/storage";
import { digest, requestDigest } from "../src/state";
import { base64url, binary, decode, encode, equal, failure, hash, now, tuple, type Value } from "../src/wire";
import { admitSeed, config, epochSeed, fill, generation, identity, locator, result, send, sign, sql as legacySql } from "./support";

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
    db.exec("INSERT INTO meta(n,b) VALUES (1, ?), (2, ?), (3, ?), (4, ?), (8, ?)",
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

async function reserve(expectedFloor = 1n) {
  const [ticket, preceding, floor] = tuple(await result(await post("slot", signed("slot", slot))), 3);
  expect(floor).toBe(expectedFloor);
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

test("a collected row awaiting cleanup can be recreated without counting it twice", async () => {
  const id = binary(reads.find(r => r[1] === null)![0]);
  const deleted = tuple(previous[1], 4).with(3, true);
  await sql(db => {
    db.exec("INSERT INTO item VALUES (3, ?, 1, ?)", id, encode([deleted, null]));
    db.exec("UPDATE meta SET overlay=1, added=1 WHERE n=1");
  });
  await result(await post("commit", await attempt(await reserve())));
  const [items, meta] = await snapshot();
  expect(items).toHaveLength(4);
  expect(items.every(row => row.v === 5)).toBe(true);
  expect(meta.find(row => row.n === 1)).toMatchObject({ overlay: 3, added: 1 });
});

const recreated = binary(reads.find(r => r[1] === null)![0]);
const tombstone = (v: number) => sql(db => db.exec("INSERT INTO item VALUES (3, ?, ?, ?)",
  recreated, v, encode([tuple(previous[1], 4).with(3, true), null])));

test.each([["overlay", 99998], ["added", 99998]])("a collected row leaves room at the %s limit", async (column, used) => {
  await sql(db => db.exec(`UPDATE meta SET ${column}=? WHERE n=1`, used));
  await result(await post("commit", await attempt(await reserve())), 507);
  await tombstone(1);
  seconds += 5;
  await result(await post("commit", await attempt(await reserve())));
  expect((await snapshot())[0].find(row => equal(new Uint8Array(row.k as ArrayBuffer), recreated))!.v).toBe(5);
});

test("a deletion after the collection floor still conflicts with a recreation", async () => {
  await tombstone(2);
  const before = await snapshot();
  await result(await post("commit", await attempt(await reserve())), 400);
  const after = await snapshot();
  expect(after[0]).toEqual(before[0]);
  expect(after[1]).toEqual(before[1]);
});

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
    ["UPDATE meta SET b = x'8202f6' WHERE n = 4", "UPDATE meta SET b = x'8201f6' WHERE n = 4", 409],
    ["UPDATE item SET e = 2", "UPDATE item SET e = 3", 400],
    ["UPDATE day_budget SET ordinary = 49984", "UPDATE day_budget SET ordinary = 49983", 507],
  ] as const) {
    await sql(db => { db.exec(change); });
    const before = await snapshot();
    const reply = await result(await post("commit", body), status);
    if (status === 507) expect(reply).toEqual([507n, 86400n - now() % 86400n]);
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
  const [ticket, head] = tuple(await result(await post("slot", next)), 3);
  expect(tuple(ticket, 6)[5]).toBe(6n);
  expect(head).toEqual(body[0][1]);
  await result(await post("commit", body));
  expect(tuple(await result(await post("slot", next)), 3)[0]).toEqual(ticket);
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
  expect(await result(await post("commit", body), 507)).toEqual([507n, null]);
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
  await sql(db => { db.exec("INSERT INTO meta(n,b) VALUES (6, ?)",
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

test("page start returns the shared signed manifests and base without a cursor or freeze", async () => {
  await sql(db => {
    db.exec("UPDATE meta SET b=? WHERE n=1", encode(read("manifest")));
    db.exec("UPDATE meta SET b=? WHERE n=3", encode(fill(1, 192)));
    db.exec("UPDATE meta SET b=? WHERE n=4", encode([4n, read("parent")]));
  });
  expect(read("pageStart")).toEqual(["start"]);
  expect(await result(await post("page", read("pageStart")))).toEqual(read("pageStartResponse"));
  await sql(db => { db.exec("UPDATE meta SET b=? WHERE n=4", encode([5n, read("manifest")])); });
  const collected = await result(await post("page", read("pageStart")));
  expect(collected).toEqual(read("pageStartCollected"));
  const [head, , base, bitmap] = tuple(collected, 4);
  const [tree] = tuple(read("rootInput"), 3);
  const stateRoot = (bits: Value) => digest("root", [tree, base, digest("bitmap", bits)]);
  const root = tuple(tuple(head, 2)[0], 7)[3];
  expect(stateRoot(bitmap)).toEqual(root);
  expect(stateRoot(fill(1, 64))).not.toEqual(root);
  await result(await post("page", ["start", true]), 400);
  await result(await page("start", 1n, true), 400);
});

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
  await result(await page(5n), 429);
  await result(await post("page", ["start"]), 429);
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

test("five minutes at the head write only the periodic ACK", async () => {
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  let cursor: Value = 4n;
  for (let i = 0; i < 20; ++i) {
    const [, proofs, items, next, done] = await fetchPage(cursor);
    expect([proofs, items, done]).toEqual([[], [], true]);
    cursor = next;
    seconds += 15;
  }
  const pages = measured.mock.contexts as RelayStorage[];
  console.log("unchanged page reads", pages.map(db => db.rowsRead));
  expect(pages.map(db => db.rowsWritten)).toEqual(Array(20).fill(0));
  expect(await sql(db => db.exec("SELECT requests, reads FROM page_budget").toArray())).toEqual([]);
  await result(await post("ack", null));
  await result(await post("ack", ack(parent)));
  expect(pages.slice(20).map(db => db.rowsWritten)).toEqual([0, 2]);
});

const partial = [fill(32, 21), 4n, 4n, fill(32, 254)];
test("partial cursors, freezes, base downloads and changes spend page budget", async () => {
  await sql(db => {
    db.exec("INSERT INTO rotation(slot, cut, parts, idx) VALUES(0, 1, 1, ?)", encode([]));
    db.exec("INSERT INTO base VALUES(0, x'01', x'')");
  });
  await fetchPage(partial);
  await result(await post("base", [null, 0n]));
  await result(await page(4n, 1n, true));
  seconds += 6;
  await result(await post("commit", await attempt(await reserve())));
  await fetchPage(4n);
  expect(await sql(db => db.exec("SELECT requests FROM page_budget").one())).toEqual({ requests: 4 });
});

test("unchanged pages still consume device and group minute limits", async () => {
  vi.spyOn(config.SOURCE_LIMIT, "limit").mockResolvedValue({ success: true });
  vi.spyOn(config.GROUP_LIMIT, "limit").mockResolvedValue({ success: true });
  const devices = await Promise.all([11, 12, 13, 14, 15].map(n => identity(fill(32, n))));
  await sql(db => {
    for (const device of devices) db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", device.id, device.sign);
  });
  const poll = (index: number) => send("POST", path + "page", devices[index], encode([4n, 128n, false]),
    { epoch: 3n, read: epochSeed, domain: "ararat-sync/v2/request" });
  for (let i = 0; i < 4; ++i) {
    for (let n = 0; n < 60; ++n) await result(await poll(i));
    if (i === 0) await result(await poll(i), 429);
  }
  await result(await poll(4), 429);
  seconds += 60;
  await result(await poll(4));
}, 30000);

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
  await fetchPage(partial);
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

const ack = (manifest: Value, time = now(), incarnation = slot[2], area = scope) =>
  signed("ack", [area, incarnation, tuple(tuple(manifest, 2)[0], 7)[1], digest("manifest", manifest), time]);
const scheduled = () => runInDurableObject(relay(), (_, ctx) => ctx.storage.getAlarm());
const midnight = () => (Math.floor(seconds / 86400) + 1) * 86400000;
const day = () => now() / 86400n;
const alarm = async () => expect(await runDurableObjectAlarm(relay())).toBe(true);
const meta = (n: number) => sql(db => decode(new Uint8Array(
  db.exec<{ b: ArrayBuffer }>("SELECT b FROM meta WHERE n=?", n).one().b)));

test("signed ACK advances position and contact independently without charging replays", async () => {
  const first = ack(parent, now() - 60n);
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  const submit = async (body: Value) => tuple(await result(await post("ack", body)), 2)[0];
  expect(await submit(first)).toEqual([first, first, now() - 60n]);
  expect(await scheduled()).toBe(Date.now() + 60000);
  const contact = ack(parent, now() + 30n);
  const stored = [first, contact, now()];
  expect(await submit(contact)).toEqual(stored);
  ++seconds;
  expect(await submit(contact)).toEqual(stored);
  expect(await submit(first)).toEqual(stored);
  const writes = measured.mock.contexts.map(db => (db as RelayStorage).rowsWritten);
  console.log("ACK, contact, duplicate, stale", writes);
  expect(writes).toEqual([2, 2, 0, 0]);
  expect(await meta(7)).toEqual(stored);
  const body = await attempt(await reserve());
  await result(await post("commit", body));
  await sql(db => { db.exec("INSERT INTO proof VALUES (4, ?)", encode([null, parent])); });
  const next = ack(body[0][1]);
  expect(await submit(next)).toEqual([next, contact, now() - 1n]);
  expect(await submit(first)).toEqual([next, contact, now() - 1n]);
  const before = await snapshot();
  expect(await submit(ack(parent, now() + 60n))).toEqual([next, contact, now() - 1n]);
  expect(await snapshot()).toEqual(before);
  expect(before[4][0].ordinary).toBe(23);
});

test("ACK rejects a forged report, wrong scope, incarnation, hash and unknown writer", async () => {
  const valid = ack(parent);
  await result(await post("ack", ack(parent, now() + 121n)), 400);
  const before = await snapshot();
  await result(await post("ack", [valid[0], fill(64, 0)]), 400);
  await result(await post("ack", ack(parent, now(), slot[2], tuple(read("scope"), 6))), 400);
  await result(await post("ack", ack(parent, now(), fill(16, 1))), 400);
  await result(await post("ack", ack([anchor, fill(64, 1)])), 409);
  expect(await snapshot()).toEqual(before);
  await sql(db => { db.exec("DELETE FROM writer WHERE slot=0"); });
  await result(await post("ack", valid), 403);
});

const absence = 30 * 86400;
async function pendingCollection(blocked = false) {
  const peer = await identity(fill(32, 31));
  await sql(db => {
    db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", peer.id, peer.sign);
    db.exec("INSERT INTO proof VALUES (4, ?)", encode([[batch.with(5, []), null], parent]));
  });
  const report = ack(parent, now() - 10n, fill(16, 32))[0];
  await result(await send("POST", path + "ack", peer,
    encode([report, sign(fill(32, 31), ["ararat-sync/v2/ack", report])]),
    { epoch: 3n, read: epochSeed, domain: "ararat-sync/v2/request" }));
  const body = await attempt(await reserve());
  await result(await post("commit", body));
  await result(await post("ack", ack(blocked ? parent : body[0][1])));
  return body[0][1];
}

test("a provisional reader can start after collection without advancing ACKs or acquiring a lease", async () => {
  const head = await pendingCollection();
  seconds += 60;
  await alarm();
  const reader = await identity(fill(32, 44));
  const admit = await identity(admitSeed);
  await sql(db => {
    db.exec("UPDATE sync_group SET locator=?, recovery_admit=?", locator, admit.sign);
  });
  const domain = "ararat-sync/v2/request";
  await result(await send("POST", "/v2/recovery/" + base64url(locator) + "/prepare", reader,
    encode([scope[2], 3n, 4n, reader.id, reader.sign, reader.seal]), { domain, locator, recovery: admitSeed }));
  const request = (body: Value, read = epochSeed, action = "page") =>
    send("POST", path + action, reader, encode(body), { epoch: 3n, read, domain });
  const before = await snapshot();
  await result(await request([1n, 128n, false]), 409);
  await result(await request(null, epochSeed, "ack"), 403);
  await result(await request(["start"], fill(32, 77)), 401);
  expect(await result(await request(["start"]))).toEqual([head, [4n, parent], fill(32, 21), fill(1, 192)]);
  await result(await request([5n, 128n, false]));
  expect(await snapshot()).toEqual(before);
  expect(await sql(db => db.exec("SELECT * FROM lease").toArray())).toEqual([]);
  const budget = await sql(db => db.exec("SELECT requests, reads FROM page_budget").one());
  expect(budget.requests).toBe(1);
  expect(budget.reads).toBeGreaterThan(0);
  await sql(db => { db.exec("UPDATE device SET removed=4 WHERE id=?", binary(slot[1])); });
  await result(await post("page", ["start"]), 403);
});

test("an idle group collects at the minimum ACK until exactly 30 days after accepted contact", async () => {
  const head = await pendingCollection();
  const saved = await meta(7);
  await evictDurableObject(relay());
  seconds += absence - 11;
  await alarm();
  expect(await scheduled()).toBe(Date.now() + 1000);
  expect(await meta(4)).toEqual([4n, parent]);
  expect((await snapshot())[2]).toHaveLength(1);
  ++seconds;
  const measured = vi.spyOn(RelayStorage.prototype, "run");
  await alarm();
  const counts = [...new Set(measured.mock.contexts as RelayStorage[])].map(db => db.rowsWritten);
  console.log("boundary, proof and tombstone cleanup", counts);
  expect(counts).toEqual([6]);
  expect(await meta(4)).toEqual([5n, head]);
  const [items, , proofs, , budget] = await snapshot();
  expect(items).toHaveLength(3);
  expect(proofs).toEqual([]);
  expect(await meta(3)).toEqual(fill(1, 192));
  expect(budget[0].ordinary).toBe(6);
  await result(await post("ack", ack(parent)), 409);
  expect(await result(await post("ack", null))).toEqual([saved, [5n, head]]);
  seconds -= 20;
  await result(await post("ack", ack(head, now() + 60n)));
  await alarm();
  expect(await meta(4)).toEqual([5n, head]);
});

test("all expired writers permit collection to head while a restored row survives", async () => {
  const head = await pendingCollection(true);
  const [id] = tuple(tuple(batch[5], 4).find(w => tuple(tuple(w, 2)[1], 4)[3])!, 2);
  await sql(db => {
    db.exec("UPDATE item SET b=? WHERE k=?", encode([previous[1], null]), binary(id));
  });
  seconds += absence - 1;
  const next = slot.with(3, 2n).with(4, fill(16, 88)).with(5, now() + 5n);
  const [ticket] = tuple(await result(await post("slot", signed("slot", next))), 3);
  ++seconds;
  await alarm();
  await result(await post("release", ticket), 409);
  expect(await meta(4)).toEqual([5n, head]);
  expect((await snapshot())[0]).toHaveLength(4);
});

test("rotation removes the retiring receipt and ACK together and preserves survivor contact", async () => {
  await pendingCollection();
  const survivor = await meta(7);
  await sql(db => {
    db.exec("UPDATE device SET removed=5 WHERE id=?", binary(read("parentDevice")));
    db.exec("UPDATE sync_group SET epoch=4, revision=5");
  });
  expect(await meta(7)).toEqual(survivor);
  expect(await sql(db => db.exec("SELECT n FROM meta WHERE n IN (8,9)").toArray())).toEqual([]);
});

test("the boundary survives a cleanup pause and the next UTC day charges only tombstone and budget", async () => {
  const head = await pendingCollection();
  seconds += absence;
  await sql(db => { db.exec("UPDATE day_budget SET day=?, ordinary=49998", Number(now() / 86400n)); });
  await alarm();
  expect(await meta(4)).toEqual([5n, head]);
  const pending = await snapshot();
  expect(pending[2]).toHaveLength(1);
  expect(pending[4][0].ordinary).toBe(50000);
  expect(await scheduled()).toBe(midnight());
  await result(await post("ack", ack(head)), 507);
  expect(await snapshot()).toEqual(pending);
  await evictDurableObject(relay());
  seconds += 86400;
  await alarm();
  const done = await snapshot();
  expect(done[2]).toEqual([]);
  expect(done[4][0].ordinary).toBe(2);
});

test("a proof with 33 deletions survives until the second alarm", async () => {
  const head = await pendingCollection();
  const [, descriptor] = tuple(tuple(batch[5], 4).find(w => tuple(tuple(w, 2)[1], 4)[3])!, 2);
  const writes = Array.from({ length: 33 }, (_, i) => [fill(32, i), descriptor]);
  await sql(db => {
    db.exec("DELETE FROM item");
    for (const [id] of writes) db.exec("INSERT INTO item VALUES (3, ?, 5, ?)", binary(id), encode([descriptor, null]));
    db.exec("UPDATE proof SET b=? WHERE v=5", encode([[batch.with(5, writes), null], head]));
  });
  seconds += absence;
  await alarm();
  const first = await snapshot();
  expect(first[0]).toHaveLength(1);
  expect(first[2]).toHaveLength(1);
  expect(first[4][0].ordinary).toBe(35);
  await alarm();
  const second = await snapshot();
  expect(second[0]).toEqual([]);
  expect(second[2]).toEqual([]);
  expect(second[4][0].ordinary).toBe(37);
});

test("a writer without a confirmed contact prevents expiry", async () => {
  await result(await post("commit", await attempt(await reserve())));
  seconds += absence;
  await alarm();
  expect(await meta(4)).toEqual([1n, null]);
  expect((await snapshot())[2]).toHaveLength(1);
});

test("proof collection stops at 32 and charges no additional rows for proofs", async () => {
  await pendingCollection();
  await sql(db => {
    const manifest = [anchor.with(1, 33n), parent[1]];
    db.exec("UPDATE meta SET b=? WHERE n=1", encode(manifest));
    for (let v = 1; v <= 33; ++v) {
      db.exec("INSERT OR REPLACE INTO proof VALUES (?, ?)", v,
        encode([[batch.with(5, []), null], [anchor.with(1, BigInt(v)), parent[1]]]));
    }
  });
  seconds += absence;
  await alarm();
  const first = await snapshot();
  expect(first[2].map(row => row.v)).toEqual([33]);
  expect(await scheduled()).toBe(Date.now() + 1000);
  expect(first[4][0].ordinary).toBe(2);
  await alarm();
  const second = await snapshot();
  expect(second[2]).toEqual([]);
  expect(second[4]).toEqual(first[4]);
});

test("the initial signed boundary supports time-only ACKs after a commit without an initial proof", async () => {
  await sql(db => { db.exec("UPDATE meta SET b=? WHERE n=4", encode([4n, parent])); });
  const first = ack(parent);
  await result(await post("ack", first));
  await result(await post("commit", await attempt(await reserve(4n), batch.with(2, 4n))));
  ++seconds;
  const newer = ack(parent);
  await result(await post("ack", newer));
  expect(await meta(7)).toEqual([first, newer, now()]);
  await alarm();
  expect(await meta(4)).toEqual([4n, parent]);
  expect((await snapshot())[2].map(row => row.v)).toEqual([5]);
});

test("one remaining ordinary write defers the boundary until UTC midnight", async () => {
  const head = await pendingCollection();
  await sql(db => { db.exec("UPDATE day_budget SET ordinary=49999"); });
  await alarm();
  expect(await scheduled()).toBe(midnight());
  expect(await meta(4)).toEqual([1n, null]);
  expect((await snapshot())[2]).toHaveLength(2);
  seconds = midnight() / 1000;
  await alarm();
  expect(await meta(4)).toEqual([4n, parent]);
  expect(await meta(1)).toEqual(head);
});

test("a retained proof below the floor and a stray proof beyond the head cannot authorize ACKs", async () => {
  const head = await pendingCollection();
  const future = signed("manifest", anchor.with(1, 6n));
  await sql(db => {
    db.exec("UPDATE meta SET b=? WHERE n=4", encode([5n, head]));
    db.exec("INSERT INTO proof VALUES (6, ?)", encode([null, future]));
  });
  await result(await post("ack", ack(parent)), 409);
  await result(await post("ack", ack(future)), 409);
});

test("cleanup leaves the same deletion descriptor at a different revision", async () => {
  await pendingCollection();
  await sql(db => { db.exec("UPDATE item SET v=6 WHERE v=5"); });
  seconds += absence;
  await alarm();
  expect((await snapshot())[0]).toHaveLength(4);
});

test("two proofs exceeding one MiB together require separate alarms", async () => {
  await pendingCollection();
  await sql(db => {
    db.exec("UPDATE proof SET b=?", encode([[batch.with(5, []), fill(530000, 1)], parent]));
  });
  seconds += absence;
  await alarm();
  expect((await snapshot())[2].map(row => row.v)).toEqual([5]);
  expect(await scheduled()).toBe(Date.now() + 1000);
  await alarm();
  expect((await snapshot())[2]).toEqual([]);
});

const collected = (count: bigint) => sql(db => {
  db.exec("INSERT INTO meta(n,b) VALUES (5, ?)", encode([day(), count]));
});

test("collection stops at 6,400 proofs per UTC day and leaves the 6,401st until midnight despite an ACK", async () => {
  const head = await pendingCollection();
  seconds += absence;
  await collected(6399n);
  await alarm();
  expect(await meta(5)).toEqual([day(), 6400n]);
  expect((await snapshot())[2].map(row => row.v)).toEqual([5]);
  expect(await scheduled()).toBe(midnight());
  await evictDurableObject(relay());
  await result(await post("ack", ack(head)));
  expect(await scheduled()).toBe(Date.now() + 60000);
  seconds += 60;
  await alarm();
  expect(await scheduled()).toBe(midnight());
  expect(await meta(5)).toEqual([day(), 6400n]);
  expect((await snapshot())[2].map(row => row.v)).toEqual([5]);
  seconds = midnight() / 1000;
  await alarm();
  expect(await meta(5)).toEqual([day(), 1n]);
  expect((await snapshot())[2]).toEqual([]);
});

test("a commit schedules collection but cannot bypass the daily proof quota", async () => {
  await collected(6400n);
  await result(await post("commit", await attempt(await reserve())));
  expect(await scheduled()).toBe(Date.now() + 60000);
  await sql(db => {
    db.exec("UPDATE meta SET b=? WHERE n=4", encode([4n, parent]));
    db.exec("INSERT INTO proof VALUES (4, ?)", encode([[batch.with(5, []), null], parent]));
  });
  await alarm();
  expect(await meta(5)).toEqual([day(), 6400n]);
  expect((await snapshot())[2]).toHaveLength(2);
  expect(await scheduled()).toBe(midnight());
});

test.each(["overlay", "added"])("one excess item in %s rejects the commit without consuming its ticket", async column => {
  const body = await attempt(await reserve());
  await sql(db => { db.exec("UPDATE meta SET " + column + "=99998 WHERE n=1"); });
  expect(await result(await post("commit", body), 507)).toEqual([507n, null]);
  await sql(db => { db.exec("UPDATE meta SET " + column + "=99997 WHERE n=1"); });
  await result(await post("commit", body));
});

test("commit reserves the next rotation and unused proof allowance down to the last byte", async () => {
  const body = await attempt(await reserve());
  const reserveBytes = 998 * 262140 + 4096 + 15 * 1024 * 1024 + 256 * 1024 + 101760 * 1368;
  let free = reserveBytes + encode(body).length + 4096 - 1;
  vi.spyOn(RelayStorage.prototype, "fits").mockImplementation(growth => growth <= free);
  expect(await result(await post("commit", body), 507)).toEqual([507n, null]);
  ++free;
  await result(await post("commit", body));
});

test("an old epoch tombstone cannot free space for overlay row 100001", async () => {
  const [, descriptor] = tuple(tuple(batch[5], 4).find(w => tuple(tuple(w, 2)[1], 4)[3])!, 2);
  const key = fill(32, 101);
  const old = anchor.with(0, scope.with(3, 2n)).with(1, 1n);
  const proof = [[batch.with(5, [[key, descriptor]]), null], [old, null]];
  const overlay = await runInDurableObject(relay(), (_, ctx) => {
    const db = new RelayStorage(ctx.storage);
    db.query("INSERT INTO item VALUES (2,?,1,?)", key.buffer, encode([descriptor, null]).buffer);
    db.query("INSERT INTO proof VALUES (1,?)", encode(proof).buffer);
    db.run(() => collect(db, 1n));
    db.query("UPDATE meta SET overlay=99998 WHERE n=1");
    return db.get("SELECT overlay FROM meta WHERE n=5")!.overlay;
  });
  const response = await post("commit", await attempt(await reserve()));
  expect([overlay, response.status]).toEqual([0, 507]);
});

test("v2 limits require an epoch reader and leave day_budget unchanged across UTC midnight", async () => {
  const sender = await identity(seed);
  await result(await send("GET", path + "limits", sender, undefined,
    { epoch: 3n, domain: "ararat-sync/v2/request" }), 401);
  const limits = async () => tuple(await result(await send("GET", path + "limits", sender, undefined,
    { epoch: 3n, read: epochSeed, domain: "ararat-sync/v2/request" })), 9).slice(6);
  await sql(db => { db.exec("UPDATE day_budget SET ordinary=49990"); });
  const before = await snapshot();
  const reset = (now() / 86400n + 1n) * 86400n;
  expect(await limits()).toEqual([49990n, 0n, reset]);
  await collected(6400n);
  expect(await limits()).toEqual([49990n, 0n, reset]);
  const withCollection = await snapshot();
  seconds = Number(reset);
  expect(await limits()).toEqual([0n, 0n, reset + 86400n]);
  expect(await snapshot()).toEqual(withCollection);
  expect(withCollection[4]).toEqual(before[4]);
});

test("concurrent commits spend the last 17 ordinary rows only once", async () => {
  const body = await attempt(await reserve());
  await sql(db => { db.exec("UPDATE day_budget SET ordinary=49983"); });
  const replies = await Promise.all([post("commit", body), post("commit", body)]);
  expect(await result(replies[0])).toEqual(await result(replies[1]));
  expect((await snapshot())[4][0].ordinary).toBe(50000);
});

test.each([1023n, 1024n])("archive expiry uses relay UTC and counts once after %i deletions", async count => {
  const day = now() / 86400n;
  await sql(db => db.exec("INSERT INTO meta(n,b) VALUES (-3, ?), (5, ?)",
    encode([count === 1024n ? day - 1n : day, count]), encode([day, 6400n])).toArray());
  const ticket = await reserve();
  const tombstone = tuple(batch[5], 4).filter(w => tuple(tuple(w, 2)[1], 4)[3]);
  const start = now() * 1000n - 365n * 86400000n;
  const expiry = (at: bigint) => attempt(ticket, batch.with(2, [1n, at]).with(5, tombstone), [read("tombstone")]);
  await result(await post("commit", await expiry(start + 1n)), 409);
  await result(await post("commit", await attempt(ticket, batch.with(2, [1n, start]))), 400);
  const body = await expiry(start);
  await sql(db => db.exec("UPDATE day_budget SET ordinary=49992").toArray());
  const full = await snapshot();
  await result(await post("commit", body), 507);
  expect(await snapshot()).toEqual(full);
  await sql(db => db.exec("UPDATE day_budget SET ordinary=49991").toArray());
  const receipt = await result(await post("commit", body));
  expect(await result(await post("commit", body))).toEqual(receipt);
  expect(await sql(db => db.exec("SELECT ordinary, protection FROM day_budget").one()))
    .toEqual({ ordinary: 50000, protection: 0 });
  expect(await runInDurableObject(relay(), (_, ctx) => new RelayStorage(ctx.storage).meta(-3))).toEqual([day, count === 1024n ? 1n : 1024n]);
});

test("full UTC archive quota rejects a deletion atomically", async () => {
  await sql(db => db.exec("INSERT INTO meta(n,b) VALUES (-3, ?)", encode([now() / 86400n, 1024n])).toArray());
  const ticket = await reserve();
  const before = await snapshot();
  const writes = tuple(batch[5], 4).filter(w => tuple(tuple(w, 2)[1], 4)[3]);
  await result(await post("commit", await attempt(ticket, batch.with(2, [1n, 1n]).with(5, writes),
    [read("tombstone")])), 507);
  expect(await snapshot()).toEqual(before);
});

test.each([2, 128, 129])("archive expiry counts %i distinct tabs across epoch rotation", async count => {
  const ticket = await reserve();
  const [source, descriptor] = tuple(tuple(batch[5], 4).find(w => tuple(tuple(w, 2)[1], 4)[3])!, 2);
  const [aad, nonce, ciphertext] = tuple(tuple(read("tombstone"), 2)[0], 3);
  const ids = Array.from({ length: count }, (_, i) => fill(32, i + 1));
  const prior = reads.find(r => equal(binary(r[0]), binary(source)))!;
  const inputs = ids.map(id => [id, prior[1], null]);
  const bodies = ids.map(id => {
    const body = [tuple(aad, 9).with(5, id), nonce, ciphertext];
    return [body, sign(seed, ["ararat-sync/v2/item", digest("ciphertext", body)])];
  });
  const writes = ids.map((id, i) => [id, tuple(descriptor, 4).with(2, digest("row", bodies[i]))]);
  await sql(db => {
    db.exec("DELETE FROM item");
    for (const id of ids) db.exec("INSERT INTO item VALUES (3, ?, 4, ?)", id, encode([prior[1], null]));
  });
  const body = await attempt(ticket, batch.with(2, [1n, 1n]).with(4, inputs).with(5, writes), bodies);
  const counter = () => runInDurableObject(relay(), (_, ctx) => new RelayStorage(ctx.storage).meta(-3));
  if (count === 129) {
    await result(await post("commit", body), 400);
    expect(await counter()).toBeNull();
    return;
  }
  await result(await post("commit", body));
  const expected = [now() / 86400n, BigInt(count)];
  expect(await counter()).toEqual(expected);
  await sql(db => db.exec("UPDATE sync_group SET epoch=4").toArray());
  expect(await counter()).toEqual(expected);
});

test("expiry rejects an existing tombstone without charging another deletion", async () => {
  const ticket = await reserve();
  const writes = tuple(batch[5], 4).filter(w => tuple(tuple(w, 2)[1], 4)[3]);
  const id = binary(tuple(writes[0], 2)[0]);
  const old = tuple(reads.find(r => equal(binary(r[0]), id))![1], 4).with(3, true);
  await sql(db => db.exec("INSERT OR REPLACE INTO item VALUES (3, ?, 4, ?)", id, encode([old, null])).toArray());
  const before = await snapshot();
  const fields = batch.with(2, [1n, 1n]).with(4, [[id, old, null]]).with(5, writes);
  await result(await post("commit", await attempt(ticket, fields, [read("tombstone")])), 400);
  expect(await snapshot()).toEqual(before);
});

test("a caught SQLITE_FULL uses the storage response understood by existing writers", async () => {
  expect(await result(failure(new Error("database or disk is full: SQLITE_FULL")), 507)).toEqual([507n, null]);
  await result(failure(new Error("SQLITE_BUSY")), 500);
});
