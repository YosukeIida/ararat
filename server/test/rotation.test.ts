import { runInDurableObject } from "cloudflare:test";
import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";
import { base64url, binary, chunkBytes, encode, hash, tuple, type Value, type Bytes } from "../src/wire";
import { append, checkpoint, claim, claims, relay, fill, groupPath, manifest, openStage, paced, result, rootLease, send, sign, signedBlob, sql, stageChunk, started } from "./support";

const budget = () => sql(db => db.exec<{ ordinary: number; protection: number }>("SELECT * FROM day_budget").toArray()[0]);
type A = Awaited<ReturnType<typeof started>>;

async function rotate(a: A, state: { epoch: bigint; revision: bigint; tip: Bytes; statement: Value[]; base: Bytes }, id: Bytes, count: number, advance: (n: number) => void, tag: number, midnight = false) {
  const grant = await rootLease("rotation", a.author, state.tip, id);
  const [rawLease, , , frozen] = tuple(await result(grant), 4);
  const lease = binary(rawLease);
  const chunks: { name: Bytes; digest: Bytes }[] = [];
  const next = state.epoch + 1n;
  let cleaning = 0;
  for (let i = 0; i < count; i++) {
    if (i % 40 === 0 && i > 0) advance(60);
    if (midnight && i === 400) {
      advance(14 * 60);
      const name0 = fill(32, tag + 1);
      const c = await signedBlob(a.author, next, state.revision, [id, BigInt(i)], name0, null, null);
      expect((await stageChunk(a.author, lease, i, c.raw)).status).not.toBe(200);
      expect((await send("POST", groupPath + "/exclusive-lease", a.author, encode(["renew", lease]))).status).toBe(200);
    }
    const name = fill(32, tag);
    new DataView(name.buffer).setUint32(0, i);
    const chunk = await signedBlob(a.author, next, state.revision, [id, BigInt(i)], name, null, null, i === count - 1 ? 1024 : chunkBytes);
    let r = await stageChunk(a.author, lease, i, chunk.raw);
    while (r.status === 409 && cleaning < 200) {
      await result(r, 409);
      if (++cleaning % 15 === 0) advance(60);
      r = await stageChunk(a.author, lease, i, chunk.raw);
    }
    await result(r);
    chunks.push({ name, digest: chunk.digest });
  }
  const m = await manifest(a.author, id, next, "rotation", state.tip, state.base, frozen, BigInt(count - 1) * BigInt(chunkBytes - 4) + 1n, chunks);
  const capsule = encode([fill(24, tag), fill(1040, tag)]);
  const box = encode([fill(32, 89), fill(119, 90)]);
  const read = fill(32, tag + 2);
  const s = [...state.statement];
  s.splice(3, 14, next, state.revision + 1n, state.tip, "rotate", state.statement[7],
    fill(32, tag + 3), ed25519.getPublicKey(read), ed25519.getPublicKey(fill(32, tag + 4)), ed25519.getPublicKey(fill(32, tag + 5)),
    await hash(capsule), [[a.author.id, await hash(box)]], [m.digest, frozen], null, null);
  const signer = ["device", a.author.id];
  const entry = encode([s, signer, sign(a.author.key, ["ararat-sync/v1/roster", s, signer])]);
  advance(60);
  await result(await send("POST", groupPath + "/membership", a.author, encode([entry, [[a.author.id, box]], lease, m.raw, capsule])));
  return { epoch: next, revision: state.revision + 1n, tip: await hash(entry), statement: s, base: m.digest, read };
}

async function retry(a: A, epoch: bigint, log: Awaited<ReturnType<typeof signedBlob>>, advance: (n: number) => void) {
  const before = await budget();
  let previous = before.ordinary;
  for (let i = 0; i <= 902; i++) {
    const response = await append(a.author, epoch, log);
    const after = await budget();
    expect(after.ordinary - previous).toBeLessThanOrEqual(10);
    expect(after.ordinary).toBeLessThanOrEqual(50000);
    expect(after.protection).toBe(before.protection);
    previous = after.ordinary;
    if (response.status === 200) {
      await result(response);
      console.log({ retries: i, ordinary: after.ordinary - before.ordinary, total: after.ordinary });
      return i;
    }
    expect(await result(response, 409)).toEqual([409n, 0n]);
    advance(5);
  }
  throw new Error("Cleanup never finished");
}

async function afterwards(a: A, st: Awaited<ReturnType<typeof rotate>>, advance: (n: number) => void) {
  const body = encode([a.author.id, st.tip, sign(a.author.key, ["ararat-sync/v1/epoch-ack", fill(16, 42), st.epoch, st.tip, a.author.id])]);
  await result(await send("POST", groupPath + "/epochs/" + st.epoch + "/ack", a.author, body, { epoch: st.epoch }));
  const log = await signedBlob(a.author, st.epoch, st.revision, 1n, fill(32, 7), null, st.base);
  return retry(a, st.epoch, log, advance);
}

async function large(chunksEach: number, logMiB: number) {
  const a = await started();
  const id = fill(16, 18);
  const stage = await openStage(a.author, id, a.tip);
  const first = await signedBlob(a.author, 1n, 1n, [id, 0n], fill(32, 24), null, null);
  await result(await stageChunk(a.author, stage, 0, first.raw));
  const cp = await manifest(a.author, id, 1n, "periodic", a.tip, a.initial.digest, [], 1n, [first]);
  await result(await checkpoint(a.author, stage, cp.raw));
  await sql(db => {
    for (const [snap, tag] of [[fill(16, 3), 1], [id, 2]] as const)
      for (let i = 1; i < chunksEach; i++) db.exec("INSERT INTO snapshot_chunk VALUES (?, ?, 1, randomblob(32), zeroblob(32), 262144, 262500, zeroblob(262500))", snap.buffer, i);
    for (let i = 0; i < logMiB; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))");
    db.exec("UPDATE sync_group SET log_count = ?, log_bytes = ?", logMiB, logMiB * 1048704);
  });
  return a;
}

test.each([true, false])("append after rotation with 100 MiB snapshots and 466 MB of logs, prior cleanup %s", async cleaned => {
  await paced(async advance => {
    const a = await large(400, 220);
    await sql(db => { for (let i = 0; i < 225; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))"); });
    const st = await rotate(a, { epoch: 1n, revision: 1n, tip: a.tip, statement: a.statement, base: a.initial.digest }, fill(16, 79), 400, advance, 100);
    if (!cleaned) {
      expect(await afterwards(a, st, advance)).toBeGreaterThan(0);
      return;
    }
    let calls = 0;
    for (; calls < 60; calls++) {
      if (calls % 30 === 29) advance(60);
      const response = await send("POST", groupPath + "/snapshot-stage", a.author, encode([fill(16, 99), st.tip, null]));
      if (response.status !== 409) {
        await result(response);
        break;
      }
      await response.arrayBuffer();
    }
    expect(calls).toBe(26);
    expect(await afterwards(a, st, advance)).toBe(0);
  });
}, 300_000);

test.each(["invitation", "first publication"])("a large rotation leaves room for an %s without another append", async kind => {
  await paced(async advance => {
    const a = await large(400, 220);
    await sql(db => { for (let i = 0; i < 225; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))"); });
    const st = await rotate(a, { epoch: 1n, revision: 1n, tip: a.tip, statement: a.statement, base: a.initial.digest }, fill(16, 79), 400, advance, 100);
    const pair = fill(16, 120);
    const attempt = () => kind === "invitation"
      ? send("POST", groupPath + "/pair/" + base64url(pair), a.author, encode([]), { pair })
      : rootLease("initial", a.author, st.tip);
    let response = await attempt();
    for (let i = 0; i < 60 && response.status === 409; i++) {
      expect(await result(response, 409)).toEqual([409n, 0n]);
      advance(5);
      response = await attempt();
    }
    await result(response);
    expect(await sql(db => db.exec("SELECT idx FROM snapshot_chunk WHERE snapshot_id = ?", fill(16, 79).buffer).toArray().length)).toBe(400);
  });
}, 300_000);

test.each(["aborted", "expired"])("an %s rotation gives space back to appends", async mode => {
  await paced(async advance => {
    const a = await large(400, 220);
    await sql(db => { for (let i = 0; i < 225; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))"); });
    const id = fill(16, 79);
    const lease = binary(tuple(await result(await rootLease("rotation", a.author, a.tip, id)), 4)[0]);
    for (let i = 0; i < 400; i++) {
      if (i % 48 === 47) advance(60);
      const name = fill(32, 100); new DataView(name.buffer).setUint32(0, i);
      const c = await signedBlob(a.author, 2n, 1n, [id, BigInt(i)], name, null, null, chunkBytes);
      await result(await stageChunk(a.author, lease, i, c.raw));
    }
    advance(60);
    if (mode === "expired") advance(1801);
    else await result(await send("POST", groupPath + "/exclusive-lease", a.author, encode(["abort", lease])));
    const cp = await sql(db => new Uint8Array(db.exec<{ checkpoint: ArrayBuffer }>("SELECT checkpoint FROM sync_group").one().checkpoint));
    const log = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 7), null, cp);
    expect(await retry(a, 1n, log, advance)).toBeGreaterThan(0);
  });
}, 300_000);

test("two largest rotations from the fullest real state, the second across midnight", async () => {
  await paced(async advance => {
    const a = await large(900, 220);
    await sql(db => { for (let i = 0; db.databaseSize < 747_000_000 && i < 300; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))"); });
    const st = await rotate(a, { epoch: 1n, revision: 1n, tip: a.tip, statement: a.statement, base: a.initial.digest }, fill(16, 79), 900, advance, 100);
    expect(await afterwards(a, st, advance)).toBeGreaterThan(0);
    const left = 86400 - Date.now() / 1000 % 86400;
    advance(left - 20 * 60);
    const again = await rotate(a, st, fill(16, 80), 900, advance, 120, true);
    await afterwards(a, again, advance);
  });
}, 600_000);

test("a physical limit without obsolete snapshots refuses an append", async () => {
  const a = await started();
  await sql(db => {
    while (db.databaseSize < 748014080) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))");
  });
  const log = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 7), null, a.initial.digest);
  expect(await result(await append(a.author, 1n, log), 507)).toEqual([507n, null]);
  const snapshot = fill(16, 78);
  const remaining = () => sql(db => db.exec("SELECT idx FROM snapshot_chunk WHERE snapshot_id = ?", snapshot.buffer).toArray().length);
  await sql(db => {
    db.exec("INSERT INTO snapshot_cleanup VALUES (?)", snapshot.buffer);
    db.exec("INSERT INTO snapshot_chunk VALUES (?, 0, 1, randomblob(32), zeroblob(32), 1, 1, zeroblob(1))", snapshot.buffer);
  });
  await runInDurableObject(relay(), instance => {
    (instance as unknown as { snapshotReaders: Map<string, number> }).snapshotReaders.set(base64url(snapshot), 1);
  });
  expect(await result(await append(a.author, 1n, log), 409)).toEqual([409n, 0n]);
  expect(await remaining()).toBe(1);
  await runInDurableObject(relay(), instance => {
    (instance as unknown as { snapshotReaders: Map<string, number> }).snapshotReaders.delete(base64url(snapshot));
  });
  await sql(db => { db.exec("UPDATE day_budget SET ordinary = 50000"); });
  await result(await append(a.author, 1n, log), 507);
  expect(await remaining()).toBe(1);
  await sql(db => { db.exec("UPDATE day_budget SET ordinary = 49990"); });
  expect(await result(await append(a.author, 1n, log), 409)).toEqual([409n, 0n]);
  expect(await remaining()).toBe(0);
}, 60000);

test("a limit claim follows the surviving key through rotation with no ordinary budget", async () => {
  await paced(async advance => {
    const a = await started();
    await result(await claim(a.author, a.tip));
    await sql(db => { db.exec("UPDATE day_budget SET ordinary = 50000"); });
    const st = await rotate(a, { epoch: 1n, revision: 1n, tip: a.tip, statement: a.statement,
      base: a.initial.digest }, fill(16, 79), 1, advance, 100);
    expect(await claims(a.author, st.epoch, st.read)).toEqual([st.tip, "history-v2", []]);
    await result(await claim(a.author, a.tip), 409);
    expect((await budget()).ordinary).toBe(50000);
  });
});
