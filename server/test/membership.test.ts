import { evictDurableObject } from "cloudflare:test";
import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";

import { binary, base64url, decode, encode, hash, tuple, type Value } from "../src/wire";
import {
  addition, admitSeed, append, claim, claims, epochSeed, fill, group, groupPath, identity, locator, manifest, paced,
  prepare, recoverySeed, relay, result, rootLease, send, sign, signedBlob, sql, stageChunk, started,
} from "./support";

test("the pair reservation binds the sponsor, joiner key, role and ordinal to one consumed invitation", async () => {
  const initial = await started();
  await result(await claim(initial.author, initial.tip));
  const incoming = await identity(fill(32, 95));
  const id = fill(16, 2);
  const target = "/v1/pair/" + base64url(id);
  const create = groupPath + "/pair/" + base64url(id);
  const empty = encode([]);
  await result(await send("POST", create, initial.author, empty, { pair: id }));
  const reserve = encode(["reserve", incoming.sign]);
  const [slot] = tuple(await result(await send("POST", target, null, reserve)), 2);
  const token = binary(slot, 16);
  await result(await send("POST", target, null, reserve), 409);
  await result(await send("GET", target, null, undefined, { slot: fill(16, 90) }), 401);

  const unrelated = encode([fill(32, 97), fill(96, 5)]);
  await result(await send("POST", target, null, encode(["send", ["joiner", 1n, unrelated]]), { slot: token }), 403);
  const ke1 = ["joiner", 1n, encode([incoming.sign, fill(96, 5)])];
  await result(await send("POST", target, null, encode(["send", ke1]), { slot: token }));
  await result(await send("POST", target, null, encode(["send", ["joiner", 3n, fill(64, 4)]]), { slot: token }), 409);
  await result(await send("POST", target, null, encode(["send", ["sponsor", 1n, fill(320, 3)]]), { slot: token }), 400);
  expect(await result(await send("GET", target, initial.author, undefined, { pair: id }))).toEqual([ke1]);
  const ke2 = ["sponsor", 1n, fill(320, 4)];
  await result(await send("POST", target, initial.author, encode(["send", ke2]), { pair: id }));
  expect(await result(await send("GET", target, null, undefined, { slot: token }))).toEqual([ke2]);
  const wrong = await identity(fill(32, 96));
  const rejected = await addition(initial.statement, initial.tip, initial.author, wrong, id);
  await result(await send("POST", groupPath + "/membership", initial.author, rejected.body), 403);
  const proposal = await addition(initial.statement, initial.tip, initial.author, incoming, id);
  expect(await result(await send("POST", groupPath + "/membership", initial.author, proposal.body))).toEqual([2n, proposal.tip]);
  expect(await claims(initial.author)).toEqual([proposal.tip, "history-v2", [incoming.id]]);
  await result(await claim(initial.author, initial.tip), 409);
  await result(await claim(incoming, initial.tip), 409);
  expect(await result(await claim(incoming, proposal.tip))).toEqual([proposal.tip, "history-v2", []]);
  await result(await send("GET", target, null, undefined, { slot: token }), 404);
  const [, tip, , box] = tuple(await result(await send("GET", groupPath + "/bootstrap?after=1", incoming)), 5);
  expect([tip, box]).toEqual([proposal.tip, proposal.handoff]);
  const log = await signedBlob(incoming, 1n, 2n, 1n, fill(32, 12), null, initial.initial.digest);
  expect(await result(await append(incoming, 1n, log))).toEqual([1n, incoming.id, 1n, log.chain]);
});

test("the third replacement can resume at UTC midnight", async () => {
  await paced(async advance => {
    const initial = await started();
    let { author, statement, tip } = initial;
    for (const seed of [95, 96, 97]) {
      const next = await identity(fill(32, seed));
      const change = await addition(statement, tip, author, next, null, null);
      const replace = () => send("POST", groupPath + "/membership", author, change.body);
      if (seed === 97) {
        const refused = await replace();
        await result(refused, 429);
        expect(refused.headers.get("Retry-After")).toBe("43200");
        advance(43200);
      }
      await result(await replace());
      author = next;
      ({ statement, tip } = change);
    }
  });
});

test("replacement must use the stored final head and old keys only receive their capped bootstrap", async () => {
  const initial = await started();
  await result(await claim(initial.author, initial.tip));
  const second = await identity(fill(32, 95));
  const third = await identity(fill(32, 96));
  const fourth = await identity(fill(32, 97));
  const log = await signedBlob(initial.author, 1n, 1n, 1n, fill(32, 12), null, initial.initial.digest);
  await result(await append(initial.author, 1n, log));
  const wrong = await addition(initial.statement, initial.tip, initial.author, second, null, null);
  await result(await send("POST", groupPath + "/membership", initial.author, wrong.body), 409);
  const range = groupPath + "/epochs/1/log-range?device=" + base64url(initial.author.id) +
    "&after=0&through=1&chain=" + base64url(log.chain);
  const fetchRange = () => send("GET", range, initial.author, undefined, { epoch: 1n, read: epochSeed });
  await result(await fetchRange());
  const one = await addition(initial.statement, initial.tip, initial.author, second, null, [1n, initial.author.id, 1n, log.chain]);
  await result(await send("POST", groupPath + "/membership", initial.author, one.body));
  expect(await claims(second)).toEqual([one.tip, "history-v2", [second.id]]);
  await result(await fetchRange(), 403);
  await result(await claim(initial.author, one.tip), 403);
  const two = await addition(one.statement, one.tip, second, third, null, null);
  await result(await send("POST", groupPath + "/membership", second, two.body));
  const three = await addition(two.statement, two.tip, third, fourth, null, null);
  await result(await send("POST", groupPath + "/membership", third, three.body), 429);
  const [, tip, entries, box] = tuple(await result(await send("GET", groupPath + "/bootstrap?after=0", initial.author)), 5);
  expect(tip).toEqual(one.tip);
  expect((entries as Value[]).length).toBe(2);
  expect(box).toBe(null);
  await result(await send("GET", groupPath + "/bootstrap?after=3", initial.author), 409);
  await result(await append(initial.author, 1n, log), 403);
  const path = groupPath + "/epochs/1/proofs?device=" + base64url(initial.author.id) + "&after=0&limit=1";
  const [links] = tuple(await result(await send("GET", path, third, undefined, { epoch: 1n, read: epochSeed })), 2);
  expect((links as Value[]).length).toBe(1);
  expect(await hash(encode((links as Value[])[0]))).toEqual(log.chain);
});

test("recovery renews the same candidate and frozen cut across midnight and commits the signed exclusion once", async () => {
  await paced(async advance => {
    const initial = await started();
    await result(await claim(initial.author, initial.tip));
    const utc = Math.floor(Date.now() / 1000) % 86400;
    advance((86400 - utc - 90 + 86400) % 86400);
    const log = await signedBlob(initial.author, 1n, 1n, 1n, fill(32, 13), null, initial.initial.digest);
    await result(await append(initial.author, 1n, log));
    const newcomer = await identity(fill(32, 98));
    await result(await prepare(newcomer, 1n, 1n));
    await result(await send("GET", groupPath + "/epochs/1/blobs", newcomer, undefined, { epoch: 1n, read: epochSeed }));
    await result(await append(newcomer, 1n, log), 403);
    const snapshotId = fill(16, 39);
    const [leaseRaw, , checkpoint, frozen] = tuple(await result(await rootLease(
      "rotation", newcomer, initial.tip, snapshotId, admitSeed,
    )), 4);
    const lease = binary(leaseRaw, 16);
    expect(checkpoint).toEqual(initial.initial.digest);
    expect(frozen).toEqual([[1n, initial.author.id, 1n, log.chain]]);
    const chunk = await signedBlob(newcomer, 2n, 1n, [snapshotId, 0n], fill(32, 22), null, null);
    await result(await stageChunk(newcomer, lease, 0, chunk.raw, admitSeed));
    const ordinary = await signedBlob(initial.author, 1n, 1n, 2n, fill(32, 14), log.chain, initial.initial.digest);
    await result(await append(initial.author, 1n, ordinary), 409);
    advance(120);
    await result(await stageChunk(newcomer, lease, 0, chunk.raw, admitSeed), 409);
    const wrong = await identity(fill(32, 99));
    await result(await prepare(wrong, 1n, 1n, lease), 409);
    for (let round = 0; round < 5; round++) {
      await result(await prepare(newcomer, 1n, 1n, lease));
      if (round === 2) await evictDurableObject(relay());
      advance(400);
    }
    expect(await result(await stageChunk(newcomer, lease, 0, chunk.raw, admitSeed))).toEqual([chunk.digest]);
    const cut: Value = [];
    const next = await manifest(newcomer, snapshotId, 2n, "rotation", initial.tip, initial.initial.digest, cut, 1n, [chunk]);
    const newEpoch = fill(32, 76);
    const newLocator = fill(32, 77);
    const newCapsule = encode([fill(24, 14), fill(1040, 15)]);
    const box = encode([fill(32, 3), fill(119, 6)]);
    const newAdmission = [newcomer.id, null, sign(newcomer.key, ["ararat-sync/v1/admit", group, initial.tip, 2n,
      null, newcomer.id, newcomer.sign, newcomer.seal])];
    const floor = [BigInt(Date.now()), 0n, newcomer.id];
    const recovery = sign(admitSeed, ["ararat-sync/v1/recovery", group, initial.tip, 2n, frozen, cut, next.digest, floor]);
    const statement = [...initial.statement];
    statement.splice(3, 14, 2n, 2n, initial.tip, "recover-rotate", [[newcomer.id, newcomer.sign, newcomer.seal]],
      newLocator, ed25519.getPublicKey(newEpoch), ed25519.getPublicKey(fill(32, 78)), ed25519.getPublicKey(fill(32, 79)),
      await hash(newCapsule), [[newcomer.id, await hash(box)]], [next.digest, cut], newAdmission, [frozen, floor, recovery]);
    const signer = ["recovery", initial.statement[11]];
    const publish = async (signed: Value[], signedProof: Value) => {
      const entry = encode([signed, signer, signedProof]);
      const body = encode([entry, [[newcomer.id, box]], lease, next.raw, newCapsule]);
      const path = "/v1/recovery/" + base64url(locator) + "/devices";
      return send("POST", path, newcomer, body, { locator, recovery: admitSeed });
    };
    const signature = sign(admitSeed, ["ararat-sync/v1/roster", statement, signer]);
    const changes = () => sql(db => db.exec<{ count: number }>("SELECT total_changes() AS count").one().count);
    const before = await changes();
    for (const [index, field] of statement.entries()) {
      const altered = [...statement];
      if (field instanceof Uint8Array) {
        altered[index] = field.slice();
        binary(altered[index])[0] ^= 1;
      } else {
        altered[index] = typeof field === "bigint" ? field + 1n : null;
      }
      const rejected = await publish(altered, signature);
      expect([400, 401, 403]).toContain(rejected.status);
    }
    expect(await changes()).toBe(before);
    const used = await sql(db => db.exec<{ ordinary: number }>("SELECT ordinary FROM day_budget").one().ordinary);
    await sql(db => { db.exec("UPDATE day_budget SET ordinary = 50000"); });
    const receipt = tuple(await result(await publish(statement, signature)), 2);
    const rotation = receipt[1];
    expect(await sql(db => db.exec<{ ordinary: number }>("SELECT ordinary FROM day_budget").one().ordinary)).toBe(50000);
    await sql(db => { db.exec("UPDATE day_budget SET ordinary = ?", used); });
    expect(await claims(newcomer, 2n, newEpoch)).toEqual([rotation, "history-v2", [newcomer.id]]);
    expect(receipt[0]).toBe(2n);
    const oldRecovery = "/v1/recovery/" + base64url(locator);
    await result(await send("GET", oldRecovery, null, undefined, { locator, recovery: recoverySeed }), 401);
    await result(await send("GET", groupPath + "/epochs/1/blobs", newcomer, undefined, { epoch: 1n, read: newEpoch }), 409);
    const proofs = groupPath + "/epochs/1/proofs?device=" + base64url(initial.author.id) + "&after=0&limit=32";
    const [links, exclusion] = tuple(await result(await send("GET", proofs, newcomer, undefined, { epoch: 1n, read: newEpoch })), 2);
    expect((links as Value[]).length).toBe(1);
    expect(tuple(exclusion, 3).slice(0, 2)).toEqual([1n, 1n]);
    const query = "?device=" + base64url(initial.author.id) + "&after=0&through=1&chain=" + base64url(log.chain);
    const auth = { epoch: 1n, read: newEpoch };
    const root = groupPath + "/epochs/1/";
    expect(await result(await send("GET", root + "log-range" + query, newcomer, undefined, auth), 409))
      .toEqual([409n, null]);
    const beyond = query.replace("through=1", "through=2");
    expect(await result(await send("GET", root + "proof-range" + beyond, newcomer, undefined, auth), 409))
      .toEqual([409n, "head"]);
    const range = await result(await send("GET", root + "proof-range" + query, newcomer, undefined, auth));
    expect(range).toEqual([[[1n, encode((links as Value[])[0])]], exclusion]);
    const epoch2 = groupPath + "/epochs/2";
    const ack = encode([newcomer.id, rotation, sign(newcomer.key, ["ararat-sync/v1/epoch-ack", group, 2n, rotation, newcomer.id])]);
    await result(await send("POST", epoch2 + "/ack", newcomer, ack, { epoch: 2n }));
    await result(await send("POST", epoch2 + "/ack", newcomer, ack, { epoch: 2n }));
    const heads = tuple(await result(await send("GET", epoch2 + "/blobs", newcomer, undefined, { epoch: 2n, read: newEpoch })), 5);
    expect(heads).toEqual([[], rotation, next.digest, next.digest, [decode(ack)]]);
    const day = await sql(db => db.exec<{ protection: number; remaining: number }>("SELECT protection, remaining FROM day_budget").one());
    expect(day.protection).toBeGreaterThan(0);
    expect(day.remaining).toBe(0);
  });
});
