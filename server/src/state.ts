import {
  base64url, binary, decode, encode, equal, hash, logBytes, requireThat, tuple, uint,
  validSignature, type Bytes, type Value,
} from "./wire";

export interface Admission {
  key: Bytes;
  scope: Value;
  incarnation: Bytes;
  sequence: bigint;
  revision: bigint;
  parent: Bytes;
  floor: bigint;
  ticket: Value;
  override(id: Bytes): Value;
  committed(device: Bytes, incarnation: Bytes): bigint;
  base: Bytes;
  bitmap: Bytes;
  count: number;
  now: bigint;
}

function same(actual: Value, expected: Value) {
  requireThat(equal(encode(actual), encode(expected)));
}

function statement(domain: string, value: Value): Value {
  return ["ararat-sync/v2/" + domain, value];
}

function digest(domain: string, value: Value) {
  return hash(encode(statement(domain, value)));
}

export function requestDigest(raw: Bytes) {
  requireThat(raw.byteLength <= logBytes, 413);
  return digest("request", raw);
}

async function signed(domain: string, key: Bytes, envelope: Value) {
  const [value, signature] = tuple(envelope, 2);
  requireThat(await validSignature(key, statement(domain, value), binary(signature, 64)));
  return value;
}

export async function checkTicket(state: Admission, ticket: Value) {
  same(ticket, state.ticket);
  const [request, id, issued, expires, parent, revision] = tuple(ticket, 6);
  const [scope, author, incarnation, sequence, operation, limit] =
    tuple(await signed("slot", state.key, request), 6);
  const [protocol, deployment, group, epoch, roster, tip] = tuple(scope, 6);
  same(scope, state.scope);
  requireThat(protocol === 2n);
  binary(deployment, 16);
  binary(group, 16);
  uint(epoch, 1n);
  uint(roster, 1n);
  binary(tip, 32);
  binary(id, 16);
  binary(operation, 16);
  requireThat(equal(binary(author, 32), await hash(state.key)) &&
    equal(binary(incarnation, 16), state.incarnation) && uint(sequence, 1n) === state.sequence &&
    equal(binary(parent, 32), state.parent) && uint(revision, 2n) === state.revision);
  requireThat(uint(limit) <= uint(issued) + 60n);
  const cap = uint(issued) + 5n;
  requireThat(uint(issued) <= state.now && state.now < uint(expires) &&
    expires === (uint(limit) < cap ? limit : cap));
  return { group, epoch, author, operation, issued: uint(issued) };
}

function descriptor(value: Value) {
  const [generation, version, content, deleted] = tuple(value, 4);
  requireThat(typeof deleted === "boolean");
  return { generation: binary(generation, 16), version: binary(version, 16),
    content: binary(content, 32), deleted };
}

function ordered(previous: Bytes | undefined, id: Bytes) {
  if (!previous) return;
  const i = id.findIndex((byte, index) => byte !== previous[index]);
  requireThat(i >= 0 && previous[i] < id[i]);
}

async function readSet(state: Admission, reads: Value) {
  requireThat(Array.isArray(reads) && reads.length <= 2048);
  const result = new Map<string, ReturnType<typeof descriptor> | null>();
  const ordinals = new Set<number>();
  let previous;
  for (const read of reads) {
    const [key, old, ordinal] = tuple(read, 3);
    const id = binary(key, 32);
    ordered(previous, id);
    previous = id;
    if (ordinal !== null) {
      requireThat(state.override(id) === null);
      const [base, index, entry] = tuple(ordinal, 3);
      same(base, state.base);
      same(entry, await digest("entry", [id, old]));
      const n = Number(uint(index));
      requireThat(old !== null && n < state.count && n < 100000 && !ordinals.has(n) &&
        (n >> 3) < state.bitmap.length && !(state.bitmap[n >> 3] & (128 >> (n % 8))));
      ordinals.add(n);
    } else {
      same(old, state.override(id));
    }
    result.set(base64url(id), old === null ? null : descriptor(old));
  }
  return result;
}

function checkDependencies(state: Admission, dependencies: Value) {
  requireThat(Array.isArray(dependencies) && dependencies.length <= 8);
  let previous;
  for (const position of dependencies) {
    const [device, incarnation, seq, value] = tuple(position, 4);
    const writer = binary(device, 32);
    ordered(previous, writer);
    previous = writer;
    binary(value, 32);
    requireThat(uint(seq, 1n) <= state.committed(writer, binary(incarnation, 16)));
  }
}

export async function checkCommit(state: Admission, raw: Bytes) {
  requireThat(raw.length <= logBytes, 413);
  const [proof, rows] = tuple(decode(raw), 2);
  const [batch, manifest] = tuple(proof, 2);
  const [ticket, clock, floor, dependencies, reads, writes] =
    tuple(await signed("batch", state.key, batch), 6);
  const { group, epoch, author, operation, issued } = await checkTicket(state, ticket);
  const [millis, counter, node] = tuple(clock, 3);
  same(node, author);
  requireThat(uint(millis) <= (issued + 300n) * 1000n && uint(counter) <= 0xffffffffn);
  requireThat(uint(floor) >= state.floor && uint(floor) < state.revision);
  checkDependencies(state, dependencies);
  const current = await readSet(state, reads);
  requireThat(Array.isArray(writes) && writes.length > 0);
  const bodies = tuple(rows, writes.length);
  let previous;
  for (const [i, write] of writes.entries()) {
    const [key, next] = tuple(write, 2);
    const id = binary(key, 32);
    ordered(previous, id);
    previous = id;
    const old = current.get(base64url(id));
    const { generation, version, content, deleted } = descriptor(next);
    requireThat(old !== undefined);
    if (old === null) requireThat(!deleted);
    else requireThat(!equal(version, old.version) &&
      equal(generation, old.generation) === !(old.deleted && !deleted));
    const row = bodies[i];
    requireThat(encode(row).length <= logBytes - 4096, 413);
    const [body, signature] = tuple(row, 2);
    const [aad, nonce, ciphertext] = tuple(body, 3);
    same(aad, [2n, group, epoch, author, operation, id, generation, version, deleted]);
    binary(nonce, 24);
    const length = binary(ciphertext).length;
    requireThat(length >= 1040 && length % 1024 === 16 && equal(content, await digest("row", row)));
    requireThat(await validSignature(state.key, statement("item", await digest("ciphertext", body)),
      binary(signature, 64)));
  }
  const transition = await digest("batch", batch);
  const [scope, revision, positions, root, change, parent, signer] =
    tuple(await signed("manifest", state.key, manifest), 7);
  same(scope, state.scope);
  same(parent, state.parent);
  same(signer, author);
  same(change, transition);
  binary(root, 32);
  requireThat(revision === state.revision && Array.isArray(positions) && positions.length <= 8);
  let found = false;
  let last;
  for (const position of positions) {
    const [device, incarnation, seq, value] = tuple(position, 4);
    const writer = binary(device, 32);
    ordered(last, writer);
    last = writer;
    binary(incarnation, 16);
    uint(seq, 1n);
    binary(value, 32);
    if (equal(writer, binary(author))) {
      same(position, [author, state.incarnation, state.sequence, transition]);
      found = true;
    }
  }
  requireThat(found);
  return transition;
}
