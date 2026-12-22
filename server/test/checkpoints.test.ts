import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";
import worker from "../src/worker";
import { base64url, binary, chunkBytes, decode, encode, hash, tuple, type Value } from "../src/wire";
import {
  addition, admitSeed, identity, prepare, append, checkpoint, config, epochSeed, fill, generation, group, groupPath, locator, manifest, openStage,
  paced, recoverySeed, result, rootLease, send, sign, signedBlob, signedRequest, sql, stageChunk, started,
} from "./support";

const epoch1 = groupPath + "/epochs/1";

test("checkpoint commit compares indexed chunk metadata and the current cut while guarded writers use the lease", async () => {
  await paced(async advance => {
    const a = await started();
    const id = fill(16, 18);
    const stage = await openStage(a.author, id, a.tip);
    expect(await openStage(a.author, id, a.tip)).toEqual(stage);
    const first = await signedBlob(a.author, 1n, 1n, [id, 0n], fill(32, 24), null, null);
    const initialCheckpoint = await manifest(a.author, id, 1n, "periodic", a.tip, a.initial.digest, [], 1n, [first]);
    const truncated = first.raw.subarray(0, -1);
    await result(await stageChunk(a.author, stage, 0, truncated), 400);
    await result(await stageChunk(a.author, stage, 1, first.raw), 400);
    await result(await checkpoint(a.author, stage, initialCheckpoint.raw), 409);
    await result(await stageChunk(a.author, stage, 0, first.raw));
    const unreadable = epoch1 + "/blobs/" + base64url(first.name);
    await result(await send("GET", unreadable, a.author, undefined, { epoch: 1n, read: epochSeed }), 404);
    const changed = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 25), null, a.initial.digest);
    await result(await append(a.author, 1n, changed));
    await result(await checkpoint(a.author, stage, initialCheckpoint.raw), 409);
    const cut = [[1n, a.author.id, 1n, changed.chain]];
    const corrupted = await manifest(a.author, id, 1n, "periodic", a.tip, a.initial.digest, cut, 1n,
      [{ name: first.name, digest: fill(32, 4) }]);
    await result(await checkpoint(a.author, stage, corrupted.raw), 409);
    const verified = await manifest(a.author, id, 1n, "periodic", a.tip, a.initial.digest, cut, 1n, [first]);
    expect(await result(await checkpoint(a.author, stage, verified.raw))).toEqual([verified.digest]);

    const [leaseRaw, , checkpointHash, frozen] = tuple(await result(await rootLease("initial", a.author, a.tip)), 4);
    const lease = binary(leaseRaw, 16);
    expect([checkpointHash, frozen]).toEqual([verified.digest, cut]);
    const unguarded = await signedBlob(a.author, 1n, 1n, 2n, fill(32, 26), changed.chain, verified.digest);
    expect(await result(await append(a.author, 1n, unguarded), 409)).toEqual([409n, 1800n]);
    const guarded = await signedBlob(a.author, 1n, 1n, 2n, fill(32, 27), changed.chain, verified.digest, 1024, lease);
    await result(await append(a.author, 1n, guarded));
    const id2 = fill(16, 19);
    const stage2 = await openStage(a.author, id2, a.tip, lease);
    const second = await signedBlob(a.author, 1n, 1n, [id2, 0n], fill(32, 28), null, null);
    await result(await stageChunk(a.author, stage2, 0, second.raw));
    const replacement = await manifest(a.author, id2, 1n, "periodic", a.tip, a.initial.digest,
      [[1n, a.author.id, 2n, guarded.chain]], 1n, [second]);
    await result(await checkpoint(a.author, stage2, replacement.raw));
    advance(1801);
    await result(await append(a.author, 1n, guarded));

    const names = [second.name, changed.name, a.blob.name].map(base64url).join(",");
    const read = { epoch: 1n, read: epochSeed };
    const earlier = await send("GET", epoch1 + "/snapshots/" + base64url(verified.digest), a.author, undefined, read);
    expect(earlier.status).toBe(200);
    expect(new Uint8Array(await earlier.arrayBuffer())).toEqual(verified.raw);
    expect(await result(await send("GET", epoch1 + "/blobs?names=" + names, a.author, undefined, read)))
      .toEqual([[second.name, second.raw], [changed.name, changed.raw], [a.blob.name, a.blob.raw]]);
    await result(await send("GET", unreadable, a.author, undefined, read), 404);
    await result(await send("GET", epoch1 + "/blobs?names=" + base64url(fill(32, 98)), a.author, undefined, read), 404);
    await result(await send("GET", epoch1 + "/blobs?names=" + [second.name, second.name].map(base64url).join(","), a.author, undefined, read), 400);
  });
});

test("large logs reach the charged byte cap independently of count and bulk reads enforce the framing limit", async () => {
  const a = await started();
  let previous = null;
  const accepted: Awaited<ReturnType<typeof signedBlob>>[] = [];
  for (let index = 1; index <= 8; index++) {
    const value = await signedBlob(a.author, 1n, 1n, BigInt(index), fill(32, 80 + index), previous,
      a.initial.digest, 1024 * 1024);
    const receipt = await result(await append(a.author, 1n, value), index === 8 ? 507 : 200);
    if (index === 8) expect(receipt).toEqual([507n, 300n]);
    if (index < 8) accepted.push(value);
    previous = value.chain;
  }
  const read = { epoch: 1n, read: epochSeed };
  const query = (count: number) => epoch1 + "/blobs?names=" + accepted.slice(0, count).map(item => base64url(item.name)).join(",");
  await result(await send("GET", query(2), a.author, undefined, read), 413);
  const [one] = await result(await send("GET", query(1), a.author, undefined, read)) as Value[];
  expect(one).toEqual([accepted[0].name, accepted[0].raw]);
  const state = await sql(db => db.exec<{ tail_count: number; tail_bytes: number }>("SELECT tail_count, tail_bytes FROM sync_group").one());
  expect(state.tail_count).toBe(7);
  expect(state.tail_bytes).toBeLessThan(8 * 1024 * 1024);
});

test("a lost lease receipt can only be recovered by its holder without extending the deadline", async () => {
  await paced(async advance => {
    const a = await started();
    const peer = await identity(fill(32, 95));
    await result(await prepare(peer, 1n, 1n));
    const add = await addition(a.statement, a.tip, a.author, peer, null);
    await result(await send("POST", "/v1/recovery/" + base64url(locator) + "/devices", peer, add.body,
      { locator, recovery: admitSeed }));
    const acquire = () => rootLease("initial", a.author, add.tip);
    const lost = tuple(await result(await acquire()), 4);
    await result(await rootLease("initial", peer, add.tip), 409);
    await result(await rootLease("rotation", a.author, add.tip, fill(16, 42)), 409);
    await result(await rootLease("initial", a.author, a.tip), 409);
    for (let i = 0; i < 10; ++i) {
      advance(60);
      expect(await result(await acquire())).toEqual(lost);
    }
    advance(1);
    await result(await acquire(), 409);
    const renewed = tuple(await result(await send("POST", groupPath + "/exclusive-lease", a.author, encode(["renew", lost[0]]))), 4);
    expect(renewed[0]).toEqual(lost[0]);
    advance(600);
    expect(await result(await acquire())).toEqual(renewed);
    advance(1);
    await result(await acquire(), 409);
    advance(1200);
    const next = tuple(await result(await acquire()), 4);
    expect(next[0]).not.toEqual(lost[0]);
    expect(next[1]).toBe(BigInt(Date.now() / 1000 + 1800));
  });
});

test("repeated rotation requests freeze one cut and reclaim a canceled stage in indexed batches", async () => {
  const a = await started();
  const draft = fill(16, 32);
  const stage = await openStage(a.author, draft, a.tip);
  for (let ordinal = 0; ordinal < 33; ordinal++) {
    const chunk = await signedBlob(a.author, 1n, 1n, [draft, BigInt(ordinal)], fill(32, 50 + ordinal), null, null);
    await result(await stageChunk(a.author, stage, ordinal, chunk.raw));
  }
  const next = fill(16, 42);
  const candidates = await Promise.all([
    rootLease("rotation", a.author, a.tip, next),
    rootLease("rotation", a.author, a.tip, next),
  ]);
  const receipt = tuple(await result(candidates[0]), 4);
  expect(await result(candidates[1])).toEqual(receipt);
  await result(await rootLease("rotation", a.author, a.tip, fill(16, 43)), 409);
  const [lease] = receipt;
  const id = binary(lease, 16);
  const counters = () => sql(db => ({
    chunks: db.exec<{ count: number }>("SELECT count(*) AS count FROM snapshot_chunk WHERE snapshot_id = ?", draft.buffer).one().count,
    protection: db.exec<{ protection: number }>("SELECT protection FROM day_budget").one().protection,
  }));
  const before = await counters();
  const chunk = await signedBlob(a.author, 2n, 1n, [next, 0n], fill(32, 85), null, null);
  expect(await result(await stageChunk(a.author, id, 0, chunk.raw), 409)).toEqual([409n, 0n]);
  const first = await counters();
  expect(first.chunks).toBe(1);
  expect(first.protection - before.protection).toBeLessThanOrEqual(70);
  expect(await result(await stageChunk(a.author, id, 0, chunk.raw), 409)).toEqual([409n, 0n]);
  const second = await counters();
  expect(second.chunks).toBe(0);
  expect(second.protection - first.protection).toBeLessThanOrEqual(8);
  await result(await stageChunk(a.author, id, 0, chunk.raw));
  await result(await send("POST", groupPath + "/exclusive-lease", a.author, encode(["abort", id])));
  expect(await sql(db => db.exec<{ remaining: number }>("SELECT remaining FROM day_budget").one().remaining)).toBe(0);
});

test("metadata pressure stops ordinary growth before consuming the protection reserve", async () => {
  const a = await started();
  await sql(db => db.exec("UPDATE sync_group SET metadata = ? WHERE slot = 1", 13 * 1024 * 1024 - 256 * 1024).toArray());
  const pair = fill(16, 13);
  const path = groupPath + "/pair/" + base64url(pair);
  await result(await send("POST", path, a.author, encode([]), { pair }), 507);
  const rotation = fill(16, 31);
  await result(await rootLease("rotation", a.author, a.tip, rotation));
  const counts = await sql(db => db.exec<{ ordinary: number; remaining: number }>("SELECT ordinary, remaining FROM day_budget").one());
  expect(counts.ordinary).toBeLessThan(16);
  expect(counts.remaining).toBeGreaterThanOrEqual(15984);
});

test("the Worker fence covers restored SQLite state, including the stale recovery locator", async () => {
  const a = await started();
  const path = "/v1/recovery/" + base64url(locator);
  const auth = { locator, recovery: recoverySeed };
  await result(await send("GET", path, null, undefined, auth));
  const statement = ["ararat-sync/v1/retire", config.ORIGIN, generation, group, a.tip];
  const notice = encode([statement, sign(fill(32, 66), statement)]);
  const retirement = JSON.stringify({ [base64url(group)]: base64url(notice) });
  const origin = config.ORIGIN;
  const request = () => signedRequest("GET", path, null, undefined, auth);
  await sql(db => db.exec("UPDATE sync_group SET locator = ? WHERE slot = 1", fill(32, 57).buffer).toArray());
  await result(await send("GET", path, null, undefined, auth), 401);
  await sql(db => db.exec("UPDATE sync_group SET locator = ? WHERE slot = 1", locator.buffer).toArray());
  await result(await worker.fetch(await request(), { ...config, SERVING: "0" }), 401);
  await result(await worker.fetch(await request(), { ...config, RETIREMENT_NOTICES: retirement }), 401);
  await result(await worker.fetch(new Request(origin + groupPath + "/bootstrap?after=0"),
    { ...config, RETIREMENT_NOTICES: retirement }), 403);
  expect(await result(await worker.fetch(new Request(origin + "/v1/retired/" + base64url(group)),
    { ...config, RETIREMENT_NOTICES: retirement }))).toEqual(decode(notice));
  expect(await sql(db => db.exec<{ epoch: number }>("SELECT epoch FROM sync_group").one())).toEqual({ epoch: 1 });
  await result(await send("GET", path, null, undefined, auth));
});

test("ordinary writes stop at their durable quota, then a maximum rotation uses its separate reserve", async () => {
  await paced(async advance => {
    const a = await started();
    let prior = null;
    let active = a.initial.digest;
    let count = 0;
    for (; count < 6000; ++count) {
      if (count % 48 === 0) advance(60);
      const name = new Uint8Array(32);
      new DataView(name.buffer).setUint32(0, count + 1);
      const value = await signedBlob(a.author, 1n, 1n, BigInt(count + 1), name, prior, active);
      const accepted = await append(a.author, 1n, value);
      if (count > 0 && count % 1024 === 0) {
        await result(accepted, 507);
        const id = fill(16, 31 + count / 1024);
        const stageRequest = encode([id, a.tip, null]);
        let grant = await send("POST", groupPath + "/snapshot-stage", a.author, stageRequest);
        if (grant.status === 409) grant = await send("POST", groupPath + "/snapshot-stage", a.author, stageRequest);
        const stage = binary(tuple(await result(grant), 2)[0], 16);
        const chunk = await signedBlob(a.author, 1n, 1n, [id, 0n], fill(32, 61 + count / 1024), null, null);
        await result(await stageChunk(a.author, stage, 0, chunk.raw));
        const previous = [[1n, a.author.id, BigInt(count), prior]];
        const next = await manifest(a.author, id, 1n, "periodic", a.tip, a.initial.digest, previous, 1n, [chunk]);
        await result(await checkpoint(a.author, stage, next.raw));
        active = next.digest;
        const retry = await signedBlob(a.author, 1n, 1n, BigInt(count + 1), name, prior, active);
        await result(await append(a.author, 1n, retry));
        prior = retry.chain;
      } else if (accepted.status === 507) {
        await result(accepted, 507);
        break;
      } else {
        await result(accepted);
        prior = value.chain;
      }
    }
    expect(count).toBeGreaterThan(4096);
    expect(count).toBeLessThan(6000);
    const ordinary = await sql(db => db.exec<{ ordinary: number }>("SELECT ordinary FROM day_budget").one().ordinary);
    expect(ordinary).toBeGreaterThan(49990);
    expect(ordinary).toBeLessThanOrEqual(50000);

    advance(60);
    const startBytes = await sql(db => {
      db.exec("UPDATE sync_group SET log_count = 100000, log_bytes = ?, metadata = ?",
        224 * 1024 * 1024, 13 * 1024 * 1024 - 256 * 1024);
      return db.databaseSize;
    });
    const id = fill(16, 79);
    const removed = fill(32, 87);
    await sql(db => {
      db.exec("INSERT INTO device VALUES (?,x'',x'',1,NULL)", removed.buffer);
      db.exec("UPDATE day_budget SET protection=14001");
    });
    const refused = await rootLease("rotation", a.author, a.tip, id);
    expect(refused.headers.get("Retry-After")).toBeNull();
    expect(await result(refused, 507)).toEqual([507n, null]);
    await sql(db => { db.exec("UPDATE day_budget SET protection=0"); });
    const [rawLease, , checkpointHash, frozen] = tuple(await result(await rootLease("rotation", a.author, a.tip, id)), 4);
    const lease = binary(rawLease);
    expect([checkpointHash, frozen]).toEqual([active, [[1n, a.author.id, BigInt(count), prior]]]);
    const budget = await sql(db => db.exec<{ remaining: number }>("SELECT remaining FROM day_budget").one().remaining);
    expect(budget).toBeGreaterThan(15980);
    const chunks = [];
    for (let index = 0; index < 900; index++) {
      if (index % 48 === 0 && index > 0) advance(60);
      const name = fill(32, 91);
      new DataView(name.buffer).setUint32(0, index);
      const chunk = await signedBlob(a.author, 2n, 1n, [id, BigInt(index)], name,
        null, null, index === 899 ? 1024 : chunkBytes);
      let response = await stageChunk(a.author, lease, index, chunk.raw);
      if (response.status === 409 && index === 0) response = await stageChunk(a.author, lease, index, chunk.raw);
      expect(await result(response)).toEqual([chunk.digest]);
      chunks.push({ name, digest: chunk.digest });
    }
    const next = await manifest(a.author, id, 2n, "rotation", a.tip, a.initial.digest, frozen,
      899n * BigInt(chunkBytes - 4) + 1n, chunks);
    const capsule = encode([fill(24, 85), fill(1040, 86)]);
    const box = encode([fill(32, 89), fill(119, 90)]);
    const epochSeed2 = fill(32, 81);
    const nextState = [...a.statement];
    nextState.splice(3, 14, 2n, 2n, a.tip, "rotate", a.statement[7],
      fill(32, 80), ed25519.getPublicKey(epochSeed2), ed25519.getPublicKey(fill(32, 82)),
      ed25519.getPublicKey(fill(32, 84)), await hash(capsule), [[a.author.id, await hash(box)]],
      [next.digest, frozen], null, null);
    const signer = ["device", a.author.id];
    const entry = encode([nextState, signer, sign(a.author.key, ["ararat-sync/v1/roster", nextState, signer])]);
    await result(await send("POST", groupPath + "/membership", a.author, encode([entry, [[a.author.id, box]], lease, next.raw, capsule])));
    expect(await sql(db => db.exec<{ removed: number }>("SELECT removed FROM device WHERE id=?", removed.buffer).one().removed)).toBe(2);
    const counters = await sql(db => ({
      ...db.exec<{ ordinary: number; protection: number; remaining: number }>("SELECT ordinary, protection, remaining FROM day_budget").one(),
      chunks: db.exec<{ count: number }>("SELECT count(*) AS count FROM snapshot_chunk WHERE epoch = 2").one().count,
      bytes: db.databaseSize,
    }));
    expect(counters.ordinary).toBe(ordinary);
    expect(counters.protection).toBeLessThan(16000);
    expect(counters.remaining).toBe(0);
    expect(counters.chunks).toBe(900);
    expect(counters.bytes).toBeGreaterThan(225 * 1000 * 1000);
    expect(counters.bytes).toBeLessThan(1_000_000_000);
    expect(counters.bytes - startBytes).toBeLessThan(240 * 1024 * 1024);
    console.info("relay load", { logs: count, ...counters });
    const epoch2 = groupPath + "/epochs/2";
    const read = { epoch: 2n, read: epochSeed2 };
    expect(tuple(await result(await send("GET", epoch2 + "/blobs", a.author, undefined, read)), 5)[0]).toEqual([]);
    const response = await send("GET", epoch2 + "/snapshots/" + base64url(next.digest), a.author, undefined, read);
    expect(new Uint8Array(await response.arrayBuffer())).toEqual(next.raw);
  });
}, 120_000);

test("a restarted uploader reuses its snapshot ID after expired chunks are reclaimed", async () => {
  await paced(async advance => {
    const a = await started();
    const id = fill(16, 18);
    const stage = await openStage(a.author, id, a.tip);
    const chunk = await signedBlob(a.author, 1n, 1n, [id, 0n], fill(32, 24), null, null);
    await result(await stageChunk(a.author, stage, 0, chunk.raw));
    advance(1801);
    const begin = () => send("POST", groupPath + "/snapshot-stage", a.author, encode([id, a.tip, null]));
    expect(await result(await begin(), 409)).toEqual([409n, 0n]);
    expect(await result(await begin(), 409)).toEqual([409n, 0n]);
    expect(await openStage(a.author, id, a.tip)).not.toEqual(stage);
  });
});

test("only an epoch reader sees charged tail, lifetime, capacity and daily limits", async () => {
  const a = await started();
  const path = epoch1 + "/limits";
  await result(await send("GET", path, a.author, undefined, { epoch: 1n }), 401);
  const read = { epoch: 1n, read: epochSeed };
  const log = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 25), null, a.initial.digest);
  await result(await append(a.author, 1n, log));
  const limits = tuple(await result(await send("GET", path, a.author, undefined, read)), 9);
  const charge = BigInt(log.raw.length + 128);
  expect(limits.slice(0, 4)).toEqual([1n, charge, 1n, charge]);
  expect(limits[4]).toBeGreaterThan(0n);
  expect(limits[5]).toBeGreaterThan(0n);
  expect(limits[6]).toBeGreaterThan(0n);
  expect(limits[7]).toEqual(0n);
  expect(limits[8]).toBeGreaterThan(0n);
});
