import { ed25519 } from "@noble/curves/ed25519.js";
import { expect, test } from "vitest";
import fixtures from "../../core/ararat-core/tests/fixtures/sync-v2/vectors.json";
import { checkCommit as commit, checkTicket as ticketCheck, parseCommit, requestDigest, type Admission } from "../src/state";
import { binary, decode, encode, equal, hash, logBytes, tuple, type Value } from "../src/wire";

const checkCommit = async (state: Admission, raw: Uint8Array<ArrayBuffer>) => commit(state, parseCommit(raw));
const checkTicket = async (...args: Parameters<typeof ticketCheck>) => ticketCheck(...args);
const raw = (name: keyof typeof fixtures) =>
  Uint8Array.from(fixtures[name].match(/../g)!, pair => parseInt(pair, 16));
const read = (name: keyof typeof fixtures) => decode(raw(name));
const fill = (n: number, byte = 0) => new Uint8Array(n).fill(byte);
const now = 1800000000n;
const fields = tuple(tuple(read("batch"), 2)[0], 6);
const head = tuple(tuple(read("manifest"), 2)[0], 7);
const reads = tuple(fields[4], 4).map(v => tuple(v, 3));
const writes = tuple(fields[5], 4).map(v => tuple(v, 2));
const rows = tuple(tuple(read("commit"), 2)[1], 4);
const [create, remove, update, restore] = [12, 13, 14, 15].map(version =>
  writes.findIndex(w => binary(tuple(w[1], 4)[1])[0] === version));
const state: Admission = {
  key: binary(read("key")), scope: read("scope"), incarnation: fill(16, 6),
  sequence: 1n, revision: 5n, parent: binary(read("parentHash")), floor: 1n,
  positions: tuple(tuple(read("parent"), 2)[0], 7)[2],
  ticket: read("ticket"), bitmap: fill(1), base: fill(32, 21), count: 2, now,
  override: id => equal(id, binary(reads[update][0])) ? reads[update][1] : null,
  committed: (id, incarnation) => equal(id, binary(read("parentDevice"))) && equal(incarnation, fill(16, 32)) ? 2n : 0n,
};

function sign(domain: string, value: Value): Value[] {
  return [value, ed25519.sign(encode(["ararat-sync/v2/" + domain, value]), fill(32, 7))];
}

const digest = (domain: string, value: Value) => hash(encode(["ararat-sync/v2/" + domain, value]));

async function resign(batch = fields, bodies = rows, edit = (m: Value[]) => m) {
  const signed = sign("batch", batch);
  const change = await digest("batch", signed);
  const positions = tuple(head[2], 2).map(p => {
    const position = tuple(p, 4);
    return equal(binary(position[0]), binary(head[6])) ? position.with(3, change) : position;
  });
  const manifest = edit(head.with(2, positions).with(4, change));
  return encode([[signed, sign("manifest", manifest)], bodies]);
}

async function replaceRows(indices: number[], options: {
  generation?: Value; version?: Value; nonce?: Value; flip?: boolean; length?: number; badSignature?: boolean;
}) {
  const bodies = [...rows];
  const next = [...writes];
  for (const i of indices) {
    const [aad, nonce, cipher] = tuple(tuple(rows[i], 2)[0], 3);
    const header = [...tuple(aad, 9)];
    const desc = [...tuple(writes[i][1], 4)];
    if (options.generation) header[6] = desc[0] = options.generation;
    if (options.version) header[7] = desc[1] = options.version;
    if (options.flip) header[8] = !header[8];
    const body = [header, options.nonce ?? nonce, options.length ? fill(options.length) : cipher];
    const signature = sign("item", await digest("ciphertext", body))[1];
    bodies[i] = [body, options.badSignature ? fill(64) : signature];
    desc[2] = await digest("row", bodies[i]);
    next[i] = [writes[i][0], desc];
  }
  return resign(fields.with(5, next), bodies);
}

test("Rust's four writes, reservation and receipt round trip", async () => {
  for (const key of Object.keys(fixtures) as (keyof typeof fixtures)[]) {
    expect(encode(read(key))).toEqual(raw(key));
  }
  expect(await hash(binary(read("parentKey")))).toEqual(read("parentDevice"));
  expect(await digest("manifest", read("parent"))).toEqual(state.parent);
  expect(await resign()).toEqual(raw("commit"));
  expect(await replaceRows([update], {})).toEqual(raw("commit"));
  await checkTicket(state, state.ticket);
  expect((await checkCommit(state, raw("commit"))).transition).toEqual(read("transition"));
  expect(await requestDigest(raw("commit"))).toEqual(read("requestDigest"));
  const otherRoot = await resign(fields, rows, m => m.with(3, fill(32)));
  expect(await requestDigest(otherRoot)).not.toEqual(read("requestDigest"));
});

test("ticket fields are checked against the reservation and trusted scope", async () => {
  for (const change of [{ now: now + 5n }, { now: now - 1n }, { revision: 6n },
    { sequence: 2n }, { parent: fill(32) }, { ticket: null }, { scope: [] }, { incarnation: fill(16) }]) {
    await expect(checkTicket({ ...state, ...change }, state.ticket)).rejects.toThrow();
  }
  const ticket = tuple(state.ticket, 6);
  const slot = tuple(tuple(ticket[0], 2)[0], 6);
  const other = tuple(slot[0], 6).with(0, 1n);
  for (const invalid of [ticket.with(3, now + 6n), ticket.with(3, now + 4n),
    ticket.with(1, fill(15)), ticket.with(0, sign("slot", slot.with(4, fill(15)))),
    ticket.with(0, sign("slot", slot.with(5, now + 61n))),
    ticket.with(0, tuple(ticket[0], 2).with(1, fill(64)))]) {
    await expect(checkTicket({ ...state, ticket: invalid }, invalid)).rejects.toThrow();
  }
  const v1 = ticket.with(0, sign("slot", slot.with(0, other)));
  await expect(checkTicket({ ...state, scope: other, ticket: v1 }, v1)).rejects.toThrow();
  const capped = ticket.with(0, sign("slot", slot.with(5, now + 60n)));
  await checkTicket({ ...state, ticket: capped }, capped);
});

function* changes(value: Value): Generator<Value> {
  if (Array.isArray(value)) {
    for (const [i, item] of value.entries()) {
      for (const changed of changes(item)) yield value.with(i, changed);
    }
    yield [...value, null];
  } else if (value instanceof Uint8Array) yield value.with(0, value[0] ^ 1);
  else if (typeof value === "bigint") yield value ^ 1n;
  else if (typeof value === "boolean") yield !value;
  else yield 0n;
}

test("one changed field invalidates the commit", async () => {
  for (const bad of changes(read("commit"))) {
    await expect(checkCommit(state, encode(bad))).rejects.toThrow();
  }
});

test("checks stored overrides, base coordinates, receipts and collection floor", async () => {
  for (const change of [{ floor: 2n }, { bitmap: Uint8Array.of(128) }, { bitmap: Uint8Array.of(64) },
    { count: 1 }, { base: fill(32) }, { override: () => null }, { override: () => reads[update][1] },
    { override: (id: Uint8Array<ArrayBuffer>) =>
      equal(id, binary(reads[remove][0])) ? reads[remove][1] : state.override(id) },
    { committed: () => 1n }]) {
    await expect(checkCommit({ ...state, ...change }, raw("commit"))).rejects.toThrow();
  }
  const dep = tuple(tuple(fields[3], 1)[0], 4);
  const clock = tuple(fields[1], 3);
  for (const batch of [fields.with(1, clock.with(2, fill(32))),
    fields.with(1, clock.with(0, (now + 300n) * 1000n + 1n)),
    fields.with(1, clock.with(1, 0x100000000n)), fields.with(2, 5n),
    fields.with(3, [dep.with(3, fill(31))]), fields.with(3, [dep, dep]), fields.with(3, [dep.with(1, fill(16))])]) {
    await expect(checkCommit(state, await resign(batch))).rejects.toThrow();
  }
});

test("positions and dependencies include retired writers up to the roster history limit", async () => {
  const deps = Array.from({ length: 513 }, (_, i) => {
    const id = fill(32);
    new DataView(id.buffer).setUint32(28, i);
    return [id, fill(16), 1n, fill(32)];
  });
  const submit = async (positions: Value[], dependencies: Value[]) => {
    const trusted = { ...state, positions, committed: () => 1n };
    const body = await resign(fields.with(3, dependencies), rows, m => m.with(2, [...positions,
      tuple(m[2], 2).find(p => equal(binary(tuple(p, 4)[0]), binary(head[6])))!]));
    return checkCommit(trusted, body);
  };
  const prior = deps.slice(0, 511);
  await submit(prior, prior);
  await expect(submit(prior, [deps[0].with(1, fill(15))])).rejects.toThrow();
  await expect(submit(prior, deps)).rejects.toThrow();
  await expect(submit(deps.slice(0, 512), [])).rejects.toThrow();
});

test("only a present base entry may claim an ordinal within the directory and bitmap", async () => {
  const [id] = reads[create];
  const coordinate = [state.base, 2n, await digest("entry", [id, null])];
  const absent = reads.with(create, [id, null, coordinate]);
  await expect(checkCommit({ ...state, count: 3 }, await resign(fields.with(4, absent)))).rejects.toThrow();
  const outside = reads[remove].with(2, tuple(reads[remove][2], 3).with(1, 100000n));
  const oversized = { ...state, count: 100001, bitmap: fill(12501) };
  await expect(checkCommit(oversized, await resign(fields.with(4, reads.with(remove, outside))))).rejects.toThrow();
  await expect(checkCommit({ ...state, bitmap: fill(0) }, raw("commit"))).rejects.toThrow();
});

test("deleting a tombstone preserves its generation and requires a boolean flag", async () => {
  const [id, old, base] = reads[remove];
  async function repeat(previous: Value[]) {
    const coordinate = tuple(base, 3).with(2, await digest("entry", [id, previous]));
    return resign(fields.with(4, reads.with(remove, [id, previous, coordinate])));
  }
  const deleted = tuple(old, 4).with(3, true);
  await expect(checkCommit(state, await repeat(deleted.with(0, fill(16, 99))))).rejects.toThrow();
  await checkCommit(state, await repeat(deleted));
  await expect(checkCommit(state, await repeat(deleted.with(3, 1n)))).rejects.toThrow();
});

test("base entries bind deleted status and require distinct ordinals", async () => {
  const entry = reads[restore];
  const coordinate = tuple(entry[2], 3);
  const live = tuple(entry[1], 4).with(3, false);
  const wrongFlag = await digest("entry", [entry[0], live]);
  for (const invalid of [coordinate.with(2, wrongFlag), coordinate.with(1, 0n), coordinate.with(2, fill(32))]) {
    const batch = fields.with(4, reads.with(restore, entry.with(2, invalid)));
    await expect(checkCommit(state, await resign(batch))).rejects.toThrow();
  }
  const stale = reads.with(update, reads[update].with(1, tuple(reads[update][1], 4).with(2, fill(32))));
  await expect(checkCommit(state, await resign(fields.with(4, stale)))).rejects.toThrow();
  const bad = reads.with(remove, [reads[remove][0], null, null]);
  await expect(checkCommit(state, await resign(fields.with(4, bad)))).rejects.toThrow();
});

test("fresh signatures do not authorize missing, duplicate or unordered IDs", async () => {
  for (const order of [[create, create], [3, 2, 1, 0], []]) {
    const batch = fields.with(5, order.map(i => writes[i]));
    await expect(checkCommit(state, await resign(batch, order.map(i => rows[i])))).rejects.toThrow();
  }
  const shortId = [fill(31), null, null];
  for (const invalid of [[shortId, ...reads], reads.toReversed(), reads.toSpliced(create, 0, reads[create]),
    reads.toSpliced(create, 1)]) {
    await expect(checkCommit(state, await resign(fields.with(4, invalid)))).rejects.toThrow();
  }
  await expect(checkCommit(state, await resign(fields, rows.slice(1)))).rejects.toThrow();
});

test("a restore changes generation, an update preserves it, both change version", async () => {
  for (const i of [update, restore, remove]) {
    const prior = tuple(reads[i][1], 4);
    const generation = i === restore ? prior[0] : fill(16, 99);
    await expect(checkCommit(state, await replaceRows([i], { generation }))).rejects.toThrow();
    await expect(checkCommit(state, await replaceRows([i], { version: prior[1] }))).rejects.toThrow();
  }
});

test("row signature, header, digest and padding survive outer re-signing", async () => {
  for (const change of [{ nonce: fill(23) }, { flip: true }, { badSignature: true }, { length: 16 }, { length: 1041 }]) {
    await expect(checkCommit(state, await replaceRows([create], change))).rejects.toThrow();
  }
  const bad = writes.with(create, [writes[create][0], tuple(writes[create][1], 4).with(2, fill(32))]);
  await expect(checkCommit(state, await resign(fields.with(5, bad)))).rejects.toThrow();
});

test("the whole request and individual rows have separate size limits", async () => {
  expect(() => requestDigest(fill(logBytes + 1))).toThrow();
  const oversized = await replaceRows([create, update], { length: logBytes / 2 + 16 });
  expect(oversized.length).toBeGreaterThan(logBytes);
  await expect(checkCommit(state, oversized)).rejects.toMatchObject({ status: 413 });
  const large = await replaceRows([create], { length: logBytes - 3072 + 16 });
  const [proof, bodies] = tuple(decode(large), 2);
  const batch = tuple(tuple(tuple(proof, 2)[0], 2)[0], 6);
  const single = await resign(batch.with(5, [tuple(batch[5], 4)[create]]), [tuple(bodies, 4)[create]]);
  expect(single.length).toBeLessThan(logBytes);
  await expect(checkCommit(state, single)).rejects.toThrow();
});

test("2048 ordered reads fit and 2049 do not", async () => {
  const more = Array.from({ length: 2045 }, (_, i) => {
    const id = fill(32);
    new DataView(id.buffer).setUint16(30, i);
    return [id, null, null];
  });
  await checkCommit(state, await resign(fields.with(4, [...more.slice(1), ...reads])));
  await expect(checkCommit(state, await resign(fields.with(4, [...more, ...reads])))).rejects.toThrow();
});

test("a signed manifest must describe this transition and writer", async () => {
  const positions = tuple(head[2], 2).map(p => tuple(p, 4));
  const writer = positions.findIndex(p => equal(binary(p[0]), binary(head[6])));
  const peer = 1 - writer;
  for (const position of [positions[peer].with(1, fill(15)), positions[peer].with(2, 0n),
    positions[peer].with(3, fill(31))]) {
    const invalid = head.with(2, positions.with(peer, position));
    await expect(checkCommit(state, await resign(fields, rows, () => invalid))).rejects.toThrow();
  }
  const extra = Array.from({ length: 7 }, (_, i) => [fill(32, i), fill(16), 1n, fill(32)]);
  const nine = [...extra, ...positions].sort((a, b) => binary(a[0])[0] - binary(b[0])[0]);
  await checkCommit({ ...state, positions: [...extra, positions[peer]] }, await resign(fields, rows, m => m.with(2, nine)));
  for (const invalid of [head.with(2, [positions[writer]]),
    head.with(2, positions.with(peer, positions[peer].with(3, fill(32)))), head.with(0, []), head.with(1, 6n), head.with(3, fill(31)), head.with(4, fill(32)),
    head.with(5, fill(32)), head.with(6, fill(32)), head.with(2, nine), head.with(2, positions.toReversed()),
    head.with(2, positions.toSpliced(writer, 1)), head.with(2, positions.with(writer, positions[writer].with(2, 2n)))]) {
    await expect(checkCommit(state, await resign(fields, rows, () => invalid))).rejects.toThrow();
  }
});

test("a replacement preserves the last position of the retired writer", async () => {
  const parent = tuple(tuple(read("retiredParent"), 2)[0], 7);
  const commit = parseCommit(raw("retiredCommit"));
  const ticket = tuple(tuple(commit.batch, 2)[0], 6)[0];
  await checkCommit({ ...state, ticket, revision: 6n, scope: parent[0], positions: parent[2],
    parent: await digest("manifest", read("retiredParent")) }, raw("retiredCommit"));
});
