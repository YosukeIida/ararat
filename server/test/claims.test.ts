import { evictDurableObject, SELF } from "cloudflare:test";
import { expect, test } from "vitest";
import { encode, now, type Value } from "../src/wire";
import {
  claim, claims, epochSeed, fill, generation, group, groupPath, identity, paced, prepare,
  relay, result, send, signedRequest, sql, started,
} from "./support";

const path = groupPath + "/epochs/1/limit-claims";
const budget = () => sql(db => db.exec<{ ordinary: number }>("SELECT ordinary FROM day_budget").one().ordinary);

test("a claim binds the deployment, group, epoch, roster and limit to a current writer", async () => {
  const { author, tip } = await started();
  const candidate = await identity(fill(32, 98));
  await result(await prepare(candidate, 1n, 1n));
  const statement = [generation, group, 1n, tip, "history-v2"];
  expect(await claims(author)).toEqual([tip, "history-v2", [author.id]]);
  const before = await budget();
  for (const [index, other] of [fill(16, 8), fill(16, 9), 2n, fill(32, 9), "history-v3"].entries()) {
    const wrong: Value[] = [...statement];
    wrong[index] = other;
    await result(await send("POST", path, author, encode(wrong), { epoch: 1n }), 409);
  }
  const body = encode(statement);
  await result(await send("POST", path, candidate, body, { epoch: 1n }), 403);
  await result(await send("GET", path, candidate, undefined, { epoch: 1n, read: epochSeed }), 403);
  await result(await send("GET", path, author, undefined, { epoch: 1n }), 401);
  await result(await send("POST", path, author, body, { epoch: 1n, time: now() - 121n }), 401);
  await result(await send("POST", path, author, body, { epoch: 1n, deviceProof: candidate.key }), 401);
  const signed = await signedRequest("POST", path, author, encode([...statement, 0n]), { epoch: 1n });
  await result(await SELF.fetch(signed.url, { method: "POST", headers: signed.headers, body }), 401);
  expect(await budget()).toBe(before);
  expect(await claims(author)).toEqual([tip, "history-v2", [author.id]]);
});

test("one durable claim survives sleep and racing old reads without charging each poll", async () => {
  await paced(async advance => {
    const { author, tip } = await started();
    const read = () => send("GET", groupPath + "/epochs/1/blobs", author, undefined, { epoch: 1n, read: epochSeed });
    const old = new Uint8Array(await (await read()).arrayBuffer());
    const before = await budget();
    const nonce = fill(16, 96);
    const [issued, concurrent] = await Promise.all([claim(author, tip, nonce), read()]);
    expect(await result(issued)).toEqual([tip, "history-v2", []]);
    expect(new Uint8Array(await concurrent.arrayBuffer())).toEqual(old);
    const charged = await budget();
    expect(charged - before).toBe(5);
    await result(await claim(author, tip, nonce), 401);
    const changes = () => sql(db => db.exec<{ n: number }>("SELECT total_changes() AS n").one().n);
    const count = await changes();
    for (let i = 0; i < 3; i++) {
      expect(await claims(author)).toEqual([tip, "history-v2", []]);
      expect(new Uint8Array(await (await read()).arrayBuffer())).toEqual(old);
    }
    expect(await changes()).toBe(count);
    expect(await budget()).toBe(charged);
    advance(86400 * 45);
    await evictDurableObject(relay());
    expect(await claims(author)).toEqual([tip, "history-v2", []]);
  });
});

test("a full log still permits a claim, an exhausted daily budget does not", async () => {
  const { author, tip } = await started();
  await sql(db => {
    db.exec("UPDATE sync_group SET log_count = 100000, log_bytes = 234881024");
    db.exec("UPDATE day_budget SET ordinary = 50000");
  });
  const nonce = fill(16, 77);
  await result(await claim(author, tip, nonce), 507);
  expect(await claims(author)).toEqual([tip, "history-v2", [author.id]]);
  await sql(db => { db.exec("UPDATE day_budget SET ordinary = 49995"); });
  expect(await result(await claim(author, tip, nonce))).toEqual([tip, "history-v2", []]);
  expect(await budget()).toBe(50000);
});

test("concurrent claims consume the shared nonce once and leave one claim", async () => {
  const { author, tip } = await started();
  const nonce = fill(16, 82);
  const replies = await Promise.all([claim(author, tip, nonce), claim(author, tip, nonce)]);
  expect(replies.map(r => r.status).sort()).toEqual([200, 401]);
  const before = await budget();
  expect(await result(await claim(author, tip))).toEqual([tip, "history-v2", []]);
  expect(await budget()).toBe(before + 3);
  expect(await claims(author)).toEqual([tip, "history-v2", []]);
});

test("the signed history-v2 example uses the device role and exact request body", async () => {
  const { author } = await started();
  const body = encode([generation, group, 1n, fill(32, 7), "history-v2"]);
  const r = await signedRequest("POST", path, author, body, { epoch: 1n, time: 1800000000n, nonce: fill(16, 5) });
  expect(r.headers.get("Ararat-Auth-Device-Proof")).toBe("Deh5fqSndHvay0sPZM4vJSwZzqWEZ_qxmGBYZ95ae9nUbG9CezZ0ReecWf1Wya55PgJYuJ2UBASJum3yITu8DA");
});
