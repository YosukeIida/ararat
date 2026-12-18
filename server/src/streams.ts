import { reap, removeStage } from "./snapshots";
import { blob, vector } from "./objects";
import type { Proof, Route } from "./routes";
import { bind, bytes, matches, maxLog, type GroupRow, type HeadRow, type RelayStorage } from "./storage";
import {
  base64url, binary, cbor, decode, encode, equal, fromKey, hash, HttpError, now, raw, requireThat, tuple, u64key, uint, validSignature,
  type Bytes, type Value,
} from "./wire";

type Scope = Route & { epoch: bigint };
type Blob = Scope & { name: Bytes };
type Page = Scope & { device: Bytes; after: bigint; limit: bigint };

export async function logInput(body: Bytes, sign: Bytes) {
  const info = await blob(body, sign, "log");
  const seq = uint(info.coordinate, 1n);
  requireThat(seq !== 1n || info.previous === null);
  return { info, seq, previous: seq === 1n ? null : binary(info.previous, 32), checkpoint: binary(info.checkpoint, 32),
    chain: await hash(info.proof) };
}

export function append(
  db: RelayStorage, group: GroupRow, target: Blob, auth: Proof, body: Bytes,
  input: Awaited<ReturnType<typeof logInput>>,
) {
  const { info, seq, previous, checkpoint, chain } = input;
  requireThat(info.epoch === target.epoch && matches(group.group_id, info.group) &&
    equal(info.device, auth.device) && equal(info.name, target.name));
  const epoch = Number(target.epoch);
  requireThat(target.epoch === BigInt(group.epoch), 409);
  const sequence = bind(u64key(seq));
  const known = db.get<{ chain: ArrayBuffer }>("SELECT chain FROM log WHERE epoch = ? AND device = ? AND seq = ?",
    epoch, bind(auth.device), sequence);
  if (known) {
    db.mutation(target, auth, 0);
    if (!matches(known.chain, chain)) return cbor([409n, null], 409);
    return cbor([target.epoch, auth.device, seq, bytes(known.chain)]);
  }
  const revision = db.get<{ epoch: number }>("SELECT epoch FROM roster WHERE revision = ?", Number(info.revision));
  const device = db.device(auth.device);
  requireThat(revision?.epoch === epoch && device && BigInt(device.added) <= info.revision &&
    device.removed === null, 409);
  const lease = db.lease(group);
  if (lease && (lease.purpose !== "initial" || !matches(lease.holder, auth.device) ||
      !info.guard || !matches(lease.id, info.guard))) {
    throw new HttpError(409, BigInt(lease.expires) - now());
  }
  requireThat(lease || info.guard === null, 409);
  if (!matches(group.base_hash, bytes(group.checkpoint))) {
    const manifest = db.get<{ author: ArrayBuffer }>("SELECT author FROM manifest WHERE digest = ?", group.checkpoint);
    requireThat(manifest && db.device(bytes(manifest.author))?.removed === null, 409);
  }
  const head = db.head(epoch, auth.device);
  requireThat(seq === (head ? fromKey(head.seq) : 0n) + 1n && matches(group.checkpoint, checkpoint) &&
    (!head || previous && matches(head.chain, previous)), 409);
  const charged = body.length + 128;
  if (group.tail_count >= 1024 || group.tail_bytes + charged > 8 * 1024 * 1024) throw new HttpError(507, 300n);
  requireThat(group.log_count < 100000 && group.log_bytes + charged <= maxLog, 507);
  if (!head) requireThat(db.heads(epoch).length < 8, 507);
  const name = bind(target.name);
  requireThat(!db.get("SELECT 1 FROM blob WHERE epoch = ? AND name = ?", epoch, name) &&
    !db.get("SELECT 1 FROM snapshot_chunk WHERE epoch = ? AND name = ?", epoch, name), 409);
  const growth = charged + info.proof.length;
  if (!db.fits(growth)) {
    const cleaning = reap(db, target, auth, false, 2);
    if (cleaning) return cleaning;
    if (!lease && !db.stage(group) && db.get("SELECT slot FROM stage WHERE slot = 1")) {
      db.mutation(target, auth, 2);
      removeStage(db);
      return cbor([409n, 0n], 409);
    }
  }
  db.capacity(group, 0, growth);
  db.mutation(target, auth, 5);
  db.query("INSERT INTO log VALUES (?, ?, ?, ?, ?, ?)", epoch, bind(auth.device), sequence,
    name, bind(chain), bind(info.proof));
  db.query("INSERT INTO blob VALUES (?, ?, ?, ?)", epoch, name, body.length, bind(body));
  db.query("INSERT OR REPLACE INTO stream_head VALUES (?, ?, ?, ?, ?)", epoch, bind(auth.device),
    sequence, name, bind(chain));
  db.query(`UPDATE sync_group SET tail_count = tail_count + 1, tail_bytes = tail_bytes + ?,
    log_count = log_count + 1, log_bytes = log_bytes + ? WHERE slot = 1`, charged, charged);
  return cbor([target.epoch, auth.device, seq, chain]);
}

export function currentHeads(db: RelayStorage, group: GroupRow): Value {
  const acks = db.query<{ body: ArrayBuffer }>("SELECT body FROM ack WHERE epoch = ? ORDER BY device", group.epoch);
  return [db.heads(group.epoch), bytes(group.roster_hash), bytes(group.base_hash), bytes(group.checkpoint),
    acks.map(row => decode(bytes(row.body)))];
}

export function stream(db: RelayStorage, group: GroupRow, target: Page): Response {
  const head = db.head(group.epoch, target.device);
  const rows = db.query<HeadRow>(`SELECT device, seq, name, chain FROM log WHERE epoch = ?
    AND device = ? AND seq > ? ORDER BY seq LIMIT ?`, group.epoch, bind(target.device),
    bind(u64key(target.after)), Number(target.limit));
  const link = (row: HeadRow) => [fromKey(row.seq), bytes(row.name), bytes(row.chain)];
  return cbor([head ? link(head) : [0n, null, null], rows.map(link)]);
}

export function range(db: RelayStorage, group: GroupRow, target: Extract<Route, { through: bigint }>): Response {
  const epoch = Number(target.epoch);
  const proofs = target.kind === "proof-range";
  let exclusion: Value = null;
  if (target.epoch !== BigInt(group.epoch)) {
    requireThat(proofs && target.epoch < BigInt(group.epoch), 409);
    const closed = proofScope(db, group, target);
    if (!closed.end || target.through > fromKey(closed.end)) return cbor([409n, "head"], 409);
    exclusion = closed.exclusion;
  }
  if (!db.hasCutoff(epoch, target.device, target.through, target.chain)) return cbor([409n, "head"], 409);
  const limit = proofs ? 512 : 256;
  const entries: Value[] = [];
  const last = target.after + BigInt(limit) < target.through ? target.after + BigInt(limit) : target.through;
  const source = proofs ? "l.detached AS payload FROM log l" :
    "b.body AS payload FROM log l JOIN blob b ON b.epoch = l.epoch AND b.name = l.name";
  const cursor = db.storage.sql.exec<{ seq: ArrayBuffer; payload: ArrayBuffer }>(
    `SELECT l.seq, ${source} WHERE l.epoch = ? AND l.device = ? AND l.seq > ? AND l.seq <= ? ORDER BY l.seq LIMIT ?`,
    epoch, bind(target.device), bind(u64key(target.after)), bind(u64key(last)), limit);
  let size = encode([[], exclusion]).length - 1;
  let accepted = target.after;
  for (const row of cursor) {
    const seq = fromKey(row.seq);
    if (seq !== accepted + 1n) break;
    requireThat(seq <= last, 409);
    const length = row.payload.byteLength;
    size += 1 + encode(seq).length + byteStringHeader(length).length + length;
    if (size + byteStringHeader(entries.length + 1).length > 2 * 1024 * 1024) {
      requireThat(entries.length > 0, 413);
      db.rowsRead += cursor.rowsRead;
      return cbor([entries, exclusion]);
    }
    entries.push([seq, bytes(row.payload)]);
    accepted = seq;
  }
  db.rowsRead += cursor.rowsRead;
  if (accepted !== last) return cbor([409n, "missing"], 409);
  return cbor([entries, exclusion]);
}

function proofScope(db: RelayStorage, group: GroupRow, target: Scope & { device: Bytes }) {
  requireThat(target.epoch <= BigInt(group.epoch), 409);
  const epoch = Number(target.epoch);
  let end = db.head(epoch, target.device)?.seq;
  let exclusion: Value = null;
  if (epoch < group.epoch) {
    const sealed = db.get<{ frozen: ArrayBuffer; cutoff: ArrayBuffer; revision: number }>(
      "SELECT frozen, cutoff, revision FROM epoch_close WHERE epoch = ?", epoch);
    requireThat(sealed, 404);
    const frozen = vector(decode(bytes(sealed.frozen))).find(head => equal(head.device, target.device));
    end = frozen && bind(u64key(frozen.sequence));
    const kept = vector(decode(bytes(sealed.cutoff))).find(head => equal(head.device, target.device))?.sequence ?? 0n;
    if (frozen && kept < frozen.sequence) {
      const signed = db.get<{ entry: ArrayBuffer }>("SELECT entry FROM roster WHERE revision = ?", sealed.revision);
      requireThat(signed, 500);
      exclusion = [kept + 1n, frozen.sequence, bytes(signed.entry)];
    }
  }
  return { epoch, end, exclusion };
}

export function proofs(db: RelayStorage, group: GroupRow, target: Page): Response {
  const { epoch, end, exclusion } = proofScope(db, group, target);
  const links = end ? db.query<{ detached: ArrayBuffer }>(`SELECT detached FROM log WHERE epoch = ? AND device = ?
    AND seq > ? AND seq <= ? ORDER BY seq LIMIT ?`, epoch, bind(target.device), bind(u64key(target.after)), end,
    Number(target.limit)) : [];
  return cbor([links.map(row => decode(bytes(row.detached))), exclusion]);
}

function lookup(db: RelayStorage, group: GroupRow, name: Bytes) {
  const key = bind(name);
  const log = db.get<{ length: number }>("SELECT length FROM blob WHERE epoch = ? AND name = ?", group.epoch, key);
  if (log) {
    return { length: log.length, snapshot: null, body: () => db.get<{ body: ArrayBuffer }>(
      "SELECT body FROM blob WHERE epoch = ? AND name = ?", group.epoch, key)?.body };
  }
  const query = `FROM snapshot_chunk WHERE epoch = ? AND name = ?
    AND snapshot_id IN (SELECT snapshot FROM manifest WHERE digest IN (?, ?))`;
  const args = [group.epoch, key, group.base_hash, group.checkpoint] as const;
  const chunk = db.get<{ length: number; snapshot_id: ArrayBuffer; idx: number }>("SELECT length, snapshot_id, idx " + query, ...args);
  requireThat(chunk, 404);
  return { length: chunk.length, snapshot: base64url(bytes(chunk.snapshot_id)), body: () => db.get<{ body: ArrayBuffer }>(
    "SELECT body FROM snapshot_chunk WHERE snapshot_id = ? AND idx = ?", chunk.snapshot_id, chunk.idx)?.body };
}

export function readBlob(db: RelayStorage, group: GroupRow, name: Bytes): Response {
  const stored = lookup(db, group, name).body();
  requireThat(stored, 404);
  return raw(bytes(stored));
}

function byteStringHeader(length: number): Bytes {
  if (length < 24) return Uint8Array.of(0x40 + length);
  if (length < 256) return Uint8Array.of(0x58, length);
  if (length < 65536) return Uint8Array.of(0x59, length >> 8, length);
  return Uint8Array.of(0x5a, length >>> 24, length >>> 16, length >>> 8, length);
}

export function bulk(db: RelayStorage, group: GroupRow, names: Bytes[], report: (status: number) => void): Response {
  const items = names.map(name => {
    const record = lookup(db, group, name);
    return { ...record, prefix: encode(name), header: byteStringHeader(record.length) };
  });
  requireThat(items.reduce((sum, item) => sum + 1 + item.prefix.length + item.header.length + item.length, 1) <= 2 * 1024 * 1024, 413);
  const snapshots = new Set(items.flatMap(item => item.snapshot ? [item.snapshot] : []));
  for (const key of snapshots) db.snapshotReaders.set(key, (db.snapshotReaders.get(key) ?? 0) + 1);
  let finished = false;
  const release = (status: number) => {
    if (finished) return;
    finished = true;
    for (const key of snapshots) {
      const readers = db.snapshotReaders.get(key)!;
      if (readers === 1) db.snapshotReaders.delete(key);
      else db.snapshotReaders.set(key, readers - 1);
    }
    report(status);
  };
  let index = 0;
  const stream = new ReadableStream<Bytes>({
    start(controller) { controller.enqueue(Uint8Array.of(0x80 + items.length)); },
    pull(controller) {
      try {
        const item = items[index++];
        const content = item.body();
        requireThat(content, 404);
        controller.enqueue(Uint8Array.of(0x82));
        controller.enqueue(item.prefix);
        controller.enqueue(item.header);
        controller.enqueue(bytes(content));
        if (index === items.length) { release(200); controller.close(); }
      } catch (error) {
        release(500);
        controller.error(error);
      }
    },
    cancel() { release(200); },
  });
  return new Response(stream, { headers: { "Content-Type": "application/cbor", "Cache-Control": "no-store" } });
}

export async function ackInput(body: Bytes, group: GroupRow, auth: Proof, sign: Bytes) {
  const [device, rotation, signature] = tuple(decode(body), 3);
  const roster = binary(rotation, 32);
  requireThat(equal(binary(device, 32), auth.device) && await validSignature(sign, [
    "ararat-sync/v1/epoch-ack", bytes(group.group_id), BigInt(group.epoch), roster, auth.device,
  ], binary(signature, 64)), 401);
  return roster;
}

export function acknowledge(db: RelayStorage, group: GroupRow, target: Scope, auth: Proof, body: Bytes, rotation: Bytes) {
  requireThat(group.epoch > 1 && target.epoch === BigInt(group.epoch), 409);
  const close = db.get<{ revision: number }>("SELECT revision FROM epoch_close WHERE epoch = ?", group.epoch - 1);
  const revision = close && db.get<{ digest: ArrayBuffer }>("SELECT digest FROM roster WHERE revision = ?", close.revision);
  const device = db.device(auth.device);
  requireThat(revision && close && device && device.added <= close.revision && matches(revision.digest, rotation), 409);
  const previous = db.get<{ body: ArrayBuffer }>("SELECT body FROM ack WHERE epoch = ? AND device = ?",
    group.epoch, bind(auth.device));
  if (previous) {
    requireThat(matches(previous.body, body), 409);
    db.mutation(target, auth, 0);
    return cbor([]);
  }
  db.capacity(group, body.length + 96, 0, true);
  db.mutation(target, auth, 2);
  db.query("INSERT INTO ack VALUES (?, ?, ?)", group.epoch, bind(auth.device), bind(body));
  db.adjustMetadata(body.length + 96);
  return cbor([]);
}
