import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";
import { binary, chunkBytes, encode, hash, tuple, type Value, type Bytes } from "../src/wire";
import { append, checkpoint, fill, groupPath, manifest, openStage, paced, result, rootLease, send, sign, signedBlob, sql, stageChunk, started } from "./support";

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
    for (const snap of [fill(16, 3), id])
      for (let i = 1; i < chunksEach; i++) db.exec("INSERT INTO snapshot_chunk VALUES (?, ?, 1, randomblob(32), zeroblob(32), 262144, 262500, zeroblob(262500))", snap.buffer, i);
    for (let i = 0; i < logMiB; i++) db.exec("INSERT INTO blob VALUES (1, randomblob(32), 1048576, zeroblob(1048576))");
    db.exec("UPDATE sync_group SET log_count = ?, log_bytes = ?", logMiB, logMiB * 1048704);
  });
  return a;
}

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
