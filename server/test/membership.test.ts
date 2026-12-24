import { expect, test } from "vitest";
import { digest } from "../src/state";
import { binary, base64url, decode, encode, hash, tuple, type Bytes, type Value } from "../src/wire";
import {
  addition, epochSeed, fill, generation, group, groupPath, identity, paced, result, send, sign, sql, started, type Device,
} from "./support";

const domain = "ararat-sync/v2/request";

function submission(head: Value[], next: Awaited<ReturnType<typeof addition>>, author: Device) {
  const revision = next.statement[4];
  const fields = [[2n, generation, group, next.epoch, revision, next.tip], revision, [], tuple(head[0], 7)[3],
    next.tip, digest("manifest", head), author.id];
  const manifest = [fields, sign(author.key, ["ararat-sync/v2/manifest", fields])];
  return { manifest, body: encode([...tuple(decode(next.body), 5), manifest, null]) };
}

test("the pair reservation binds the sponsor, joiner key, role and ordinal to one consumed invitation", async () => {
  const initial = await started();
  const incoming = await identity(fill(32, 95));
  const id = fill(16, 2);
  const target = "/v2/pair/" + base64url(id);
  const create = groupPath + "/pair/" + base64url(id);
  const empty = encode([]);
  await result(await send("POST", create, initial.author, empty, { domain, pair: id }));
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
  expect(await result(await send("GET", target, initial.author, undefined, { domain, pair: id }))).toEqual([ke1]);
  const ke2 = ["sponsor", 1n, fill(320, 4)];
  await result(await send("POST", target, initial.author, encode(["send", ke2]), { domain, pair: id }));
  expect(await result(await send("GET", target, null, undefined, { slot: token }))).toEqual([ke2]);
  const wrong = await identity(fill(32, 96));
  const rejected = await addition(initial.statement, initial.tip, initial.author, wrong, id);
  await result(await send("POST", groupPath + "/membership", initial.author, submission(initial.head, rejected, initial.author).body, { domain }), 403);
  const proposal = await addition(initial.statement, initial.tip, initial.author, incoming, id);
  expect(await result(await send("POST", groupPath + "/membership", initial.author, submission(initial.head, proposal, initial.author).body, { domain }))).toEqual([2n, proposal.tip]);
  await result(await send("GET", target, null, undefined, { slot: token }), 404);
  const [, tip, , box] = tuple(await result(await send("GET", groupPath + "/bootstrap?after=1", incoming, undefined, { domain })), 5);
  expect([tip, box]).toEqual([proposal.tip, proposal.handoff]);
  await result(await send("GET", groupPath + "/epochs/1/limits", incoming, undefined,
    { domain, epoch: 1n, read: epochSeed }));
});

test("the third replacement can resume at UTC midnight", async () => {
  await paced(async advance => {
    const initial = await started();
    let { author, statement, tip, head } = initial;
    for (const seed of [95, 96, 97]) {
      const next = await identity(fill(32, seed));
      if (seed === 95) {
        const legacy = await addition(statement, tip, author, next, null, [1n, author.id, 3n, fill(32, 37)]);
        await result(await send("POST", groupPath + "/membership", author, submission(head, legacy, next).body, { domain }), 409);
      }
      const change = await addition(statement, tip, author, next, null, null);
      const update = submission(head, change, next);
      const replace = () => send("POST", groupPath + "/membership", author, update.body, { domain });
      if (seed === 97) {
        const refused = await replace();
        await result(refused, 429);
        expect(refused.headers.get("Retry-After")).toBe("43200");
        advance(43200);
      }
      await result(await replace());
      head = update.manifest;
      author = next;
      ({ statement, tip } = change);
    }
  });
});

test("a roster change with a bad signature or an altered field leaves the group unchanged", async () => {
  const initial = await started();
  const incoming = await identity(fill(32, 95));
  const id = fill(16, 2);
  await result(await send("POST", groupPath + "/pair/" + base64url(id), initial.author, encode([]), { domain, pair: id }));
  await result(await send("POST", "/v2/pair/" + base64url(id), null, encode(["reserve", incoming.sign])));
  const next = await addition(initial.statement, initial.tip, initial.author, incoming, id);
  const [entry, ...rest] = tuple(decode(next.body), 5);
  const [statement, signer, signature] = tuple(decode(entry as Bytes), 3);
  const submit = async (raw: Bytes) => {
    const change = { ...next, tip: await hash(raw), body: encode([raw, ...rest]) };
    return send("POST", groupPath + "/membership", initial.author, submission(initial.head, change, initial.author).body, { domain });
  };
  const alter = (value: Value): Value => {
    if (value instanceof Uint8Array) return value.map((byte, i) => i ? byte : byte ^ 1);
    return typeof value === "bigint" ? value + 1n : value === null ? fill(32, 1) : null;
  };
  const changes = () => sql(db => db.exec<{ n: number }>("SELECT total_changes() AS n").one().n);
  const before = await changes();
  expect((await submit(encode([statement, signer, alter(signature)]))).status).toBe(401);
  for (const [index, field] of (statement as Value[]).entries()) {
    const altered = [...statement as Value[]];
    altered[index] = alter(field);
    expect([400, 401, 403], String(index)).toContain((await submit(encode([altered, signer, signature]))).status);
  }
  expect(await changes()).toBe(before);
  expect(await result(await submit(entry as Bytes))).toEqual([2n, next.tip]);
});

test("a replaced Mac reads the roster only up to its own removal and cannot send", async () => {
  const initial = await started();
  let { author, statement, tip, head } = initial;
  const tips = [];
  for (const seed of [95, 96]) {
    const incoming = await identity(fill(32, seed));
    const next = await addition(statement, tip, author, incoming, null, null);
    const update = submission(head, next, incoming);
    await result(await send("POST", groupPath + "/membership", author, update.body, { domain }));
    head = update.manifest;
    ({ statement, tip } = next);
    author = incoming;
    tips.push(tip);
  }
  const [, seen, entries, box] = tuple(await result(
    await send("GET", groupPath + "/bootstrap?after=0", initial.author, undefined, { domain })), 5);
  expect(seen).toEqual(tips[0]);
  expect(entries).toHaveLength(2);
  expect(box).toBeNull();
  await result(await send("GET", groupPath + "/bootstrap?after=3", initial.author, undefined, { domain }), 409);
  await result(await send("GET", groupPath + "/epochs/1/limits", initial.author, undefined,
    { domain, epoch: 1n, read: epochSeed }), 403);
});
