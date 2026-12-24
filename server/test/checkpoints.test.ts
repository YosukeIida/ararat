import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";
import worker from "../src/worker";
import { base64url, binary, chunkBytes, decode, encode, hash, tuple } from "../src/wire";
import {
  append, checkpoint, config, fill, generation, group, groupPath, locator, manifest,
  paced, recoverySeed, result, rootLease, send, sign, signedBlob, signedRequest, sql, stageChunk, started,
} from "./support";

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
