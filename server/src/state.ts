import { ed25519 } from "@noble/curves/ed25519.js";
import { sha256 } from "@noble/hashes/sha2.js";
import {
  base64url, binary, decode, encode, equal, logBytes, requireThat, tuple, uint,
  type Bytes, type Value,
} from "./wire";

export interface Admission {
  key: Bytes;
  scope: Value;
  incarnation: Bytes;
  sequence: bigint;
  revision: bigint;
  parent: Bytes;
  positions: Value;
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

function validSignature(key: Bytes, message: Value, signature: Bytes) {
  try {
    return !ed25519.Point.fromBytes(key, true).isSmallOrder() &&
      !ed25519.Point.fromBytes(signature.subarray(0, 32)).isSmallOrder() &&
      ed25519.verify(signature, encode(message), key, { zip215: false });
  } catch {
    return false;
  }
}

export function digest(domain: string, value: Value) {
  return sha256(encode(statement(domain, value)));
}

export function requestDigest(raw: Bytes) {
  requireThat(raw.byteLength <= logBytes, 413);
  return digest("request", raw);
}

export function signed(domain: string, key: Bytes, envelope: Value) {
  const [value, signature] = tuple(envelope, 2);
  requireThat(validSignature(key, statement(domain, value), binary(signature, 64)));
  return value;
}

export function checkTicket(state: Admission, ticket: Value) {
  requireThat(equal(encode(ticket), encode(state.ticket)), 409);
  const [request, id, issued, expires, parent, revision] = tuple(ticket, 6);
  const [scope, author, incarnation, sequence, operation, limit] =
    tuple(signed("slot", state.key, request), 6);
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
  requireThat(equal(binary(author, 32), sha256(state.key)) &&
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

function readSet(state: Admission, reads: Value) {
  requireThat(Array.isArray(reads) && reads.length <= 2048);
  const result = new Map<string, ReturnType<typeof descriptor> | null>();
  const ordinals = new Set<number>();
  const coordinates = new Map<string, number>();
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
      same(entry, digest("entry", [id, old]));
      const n = Number(uint(index));
      requireThat(old !== null && n < state.count && n < 100000 && !ordinals.has(n) &&
        (n >> 3) < state.bitmap.length && !(state.bitmap[n >> 3] & (128 >> (n % 8))));
      ordinals.add(n);
      coordinates.set(base64url(id), n);
    } else {
      same(old, state.override(id));
    }
    result.set(base64url(id), old === null ? null : descriptor(old));
  }
  return { current: result, coordinates };
}

const maxPositions = 512;

export function checkDependencies(state: Pick<Admission, "positions" | "committed">, dependencies: Value) {
  requireThat(Array.isArray(state.positions));
  requireThat(Array.isArray(dependencies) && dependencies.length <= maxPositions);
  let index = 0;
  let previous;
  for (const position of dependencies) {
    const [device, incarnation, seq, value] = tuple(position, 4);
    const writer = binary(device, 32);
    ordered(previous, writer);
    previous = writer;
    binary(value, 32);
    const last = state.committed(writer, binary(incarnation, 16));
    requireThat(uint(seq, 1n) <= last);
    while (index < state.positions.length && !equal(binary(tuple(state.positions[index], 4)[0]), writer)) index++;
    requireThat(index < state.positions.length);
    const [, registered, sequence, digest] = tuple(state.positions[index++], 4);
    same(incarnation, registered);
    requireThat(last === sequence);
    if (seq === last) same(value, digest);
  }
}

export function parseCommit(raw: Bytes) {
  requireThat(raw.length <= logBytes, 413);
  const [proof, rows] = tuple(decode(raw), 2);
  const [batch, manifest] = tuple(proof, 2);
  const fields = tuple(tuple(batch, 2)[0], 6);
  const [slot, id] = tuple(fields[0], 6);
  const [, author, incarnation, sequence, operation] = tuple(tuple(slot, 2)[0], 6);
  return { proof, rows, batch, manifest, id, author, incarnation, sequence, operation };
}

export function checkCommit(state: Admission, commit: ReturnType<typeof parseCommit>) {
  const { proof, rows, batch, manifest } = commit;
  const [ticket, clock, header, dependencies, reads, writes] = tuple(signed("batch", state.key, batch), 6);
  const { group, epoch, author, operation, issued } = checkTicket(state, ticket);
  const [millis, counter, node] = tuple(clock, 3);
  same(node, author);
  requireThat(uint(millis) <= (issued + 300n) * 1000n && uint(counter) <= 0xffffffffn);
  const [floor, start] = Array.isArray(header) ? tuple(header, 2) : [header];
  const expiry = start !== undefined;
  if (expiry) requireThat(uint(start) + 365n * 86400000n <= state.now * 1000n, 409);
  requireThat(uint(floor) >= state.floor, 409);
  requireThat(uint(floor) < state.revision);
  checkDependencies(state, dependencies);
  const { current, coordinates } = readSet(state, reads);
  const items = [];
  let bitmap;
  requireThat(Array.isArray(writes) && writes.length > 0);
  if (expiry) requireThat(writes.length <= 128);
  const bodies = tuple(rows, writes.length);
  let previous;
  for (const [i, write] of writes.entries()) {
    const [key, next] = tuple(write, 2);
    const id = binary(key, 32);
    ordered(previous, id);
    previous = id;
    const name = base64url(id);
    const old = current.get(name);
    const ordinal = coordinates.get(name);
    if (ordinal !== undefined) {
      bitmap ??= state.bitmap.slice();
      bitmap[ordinal >> 3] |= 128 >> (ordinal % 8);
    }
    const { generation, version, content, deleted } = descriptor(next);
    requireThat(old !== undefined);
    if (expiry) requireThat(deleted && old && !old.deleted);
    if (old === null) requireThat(!deleted);
    else requireThat(!equal(version, old.version) &&
      equal(generation, old.generation) === !(old.deleted && !deleted));
    const row = bodies[i];
    items.push({ id, value: encode([next, row]), insert: old === null || ordinal !== undefined, added: old === null });
    requireThat(encode(row).length <= logBytes - 4096, 413);
    const [body, signature] = tuple(row, 2);
    const [aad, nonce, ciphertext] = tuple(body, 3);
    same(aad, [2n, group, epoch, author, operation, id, generation, version, deleted]);
    binary(nonce, 24);
    const length = binary(ciphertext).length;
    requireThat(length >= 1040 && length % 1024 === 16 && equal(content, digest("row", row)));
    requireThat(validSignature(state.key, statement("item", digest("ciphertext", body)),
      binary(signature, 64)));
  }
  const transition = digest("batch", batch);
  const [scope, revision, positions, root, change, parent, signer] =
    tuple(signed("manifest", state.key, manifest), 7);
  same(scope, state.scope);
  same(parent, state.parent);
  same(signer, author);
  same(change, transition);
  binary(root, 32);
  requireThat(revision === state.revision && Array.isArray(positions) && positions.length <= maxPositions);
  requireThat(Array.isArray(state.positions));
  const other = (p: Value) => !equal(binary(tuple(p, 4)[0]), binary(author));
  same(positions.filter(other), state.positions.filter(other));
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
  return { expiry, transition, items, bitmap, proof, manifest, operation };
}
