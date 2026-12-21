import { digest, signed } from "./state";
import { bind, bytes, metaSlot, type RelayStorage } from "./storage";
import { binary, cbor, decode, encode, equal, logBytes, now, requireThat, tuple, uint, type Bytes, type Value } from "./wire";

const revision = (manifest: Value) => uint(tuple(tuple(manifest, 2)[0], 7)[1], 1n);
function fields(ack: Value) {
  const [, , position, , time] = tuple(tuple(ack, 2)[0], 5);
  return { position: uint(position), time: uint(time) };
}

function manifestAt(db: RelayStorage, v: bigint, head: Value, boundary: Value[]) {
  requireThat(v >= uint(boundary[0]) && v <= revision(head), 409);
  if (v === revision(head)) return head;
  if (v === boundary[0]) return boundary[1];
  const row = db.get<{ b: ArrayBuffer }>("SELECT b FROM proof WHERE v=?", Number(v));
  requireThat(row, 409);
  const manifest = tuple(decode(bytes(row.b)), 2)[1];
  requireThat(revision(manifest) === v, 409);
  return manifest;
}

export function acknowledge(db: RelayStorage, device: Bytes, key: Bytes, scope: Value, body: Bytes) {
  const writer = db.writer(device);
  requireThat(writer, 403);
  const boundary = tuple(db.meta(metaSlot.boundary), 2);
  const saved = db.meta(writer.ackSlot);
  const ack = decode(body);
  if (ack === null) return cbor([saved, boundary]);
  const [area, incarnation, position, hash, time] = tuple(signed("ack", key, ack), 5);
  const received = now();
  requireThat(equal(encode(area), encode(scope)) && equal(binary(incarnation, 16), writer.incarnation) &&
    uint(time, 1n) <= received + 120n);
  const v = uint(position, 1n);
  const manifest = manifestAt(db, v, db.meta(metaSlot.head), boundary);
  requireThat(manifest !== null && equal(binary(hash, 32), digest("manifest", manifest)), 409);
  const [prior, report, accepted] = saved === null ? [null, null, null] : tuple(saved, 3);
  const last = prior === null ? 0n : fields(prior).position;
  const newer = v >= last && (report === null || uint(time) > fields(report).time);
  if (v <= last && !newer) return cbor([saved, boundary]);
  const contact = uint(time) < received ? time : received;
  const row = [v > last ? ack : prior, newer ? ack : report, newer ? contact : accepted];
  db.charge(2, "ordinary");
  db.setMeta(writer.ackSlot, row);
  return cbor([row, boundary]);
}

export const dailyProofLimit = 6400n;
const tomorrow = () => (now() / 86400n + 1n) * 86400n;

export function advance(db: RelayStorage, holder?: Bytes) {
  const boundary = tuple(db.meta(metaSlot.boundary), 2);
  const floor = uint(boundary[0]);
  const head = db.meta(metaSlot.head);
  const through = revision(head);
  let target = through;
  let wake: bigint | undefined;
  let heldAt = through;
  const writers = db.query<{ device: ArrayBuffer; b: ArrayBuffer | null }>(
    "SELECT device,b FROM writer LEFT JOIN meta ON n=7+2*slot");
  for (const writer of writers) {
    if (!writer.b) {
      target = floor;
      break;
    }
    const [ack, , accepted] = tuple(decode(bytes(writer.b)), 3);
    const deadline = uint(accepted) + 30n * 86400n;
    const v = fields(ack).position;
    if (deadline <= now()) {
      if (holder && equal(holder, bytes(writer.device))) heldAt = v;
    } else {
      if (v < target) target = v;
      if (v < through && (!wake || deadline < wake)) wake = deadline;
    }
  }
  if (!writers.length || target <= floor) return { floor, wake, invalidate: false };
  if (db.budget().ordinary + 2 > 50000) return { floor, wake: tomorrow(), invalidate: false };
  const manifest = manifestAt(db, target, head, boundary);
  db.charge(2, "ordinary");
  db.setMeta(metaSlot.boundary, [target, manifest]);
  return { floor: target, wake, invalidate: heldAt < target };
}

export function collect(db: RelayStorage, floor: bigint, wake?: bigint) {
  const budget = db.budget();
  const remaining = 50000 - budget.ordinary;
  const day = BigInt(budget.day);
  const saved = db.meta(metaSlot.collected);
  const [date, count] = saved === null ? [day, 0n] : tuple(saved, 2);
  const start = date === day ? uint(count) : 0n;
  if (start >= dailyProofLimit) return tomorrow();
  let collected = start;
  let deleted = 0;
  let reclaimed = 0;
  const current = db.group()!.epoch;
  let available = logBytes;
  proofs: for (let i = 0; i < 32; ++i) {
    const row = db.get<{ v: number; b: ArrayBuffer }>(
      "SELECT v,b FROM proof WHERE v<=? ORDER BY v LIMIT 1", Number(floor));
    if (!row) break;
    if (row.b.byteLength > available) {
      wake = now() + 1n;
      break;
    }
    available -= row.b.byteLength;
    const [batch, manifest] = tuple(decode(bytes(row.b)), 2);
    const epoch = uint(tuple(tuple(tuple(manifest, 2)[0], 7)[0], 6)[3]);
    const writes = Array.isArray(batch) && (batch[0] === "rotation" || batch[0] === "membership")
      ? [] : tuple(tuple(batch, 2)[0], 6)[5];
    requireThat(Array.isArray(writes));
    for (const write of writes) {
      const [id, descriptor] = tuple(write, 2);
      if (Number(epoch) !== current || !tuple(descriptor, 4)[3]) continue;
      const args = [Number(epoch), bind(binary(id, 32)), row.v];
      const item = db.get<{ b: ArrayBuffer }>("SELECT b FROM item WHERE e=? AND k=? AND v=?", ...args);
      if (!item || !equal(encode(tuple(decode(bytes(item.b)), 2)[0]), encode(descriptor))) continue;
      if (deleted === 32 || deleted + 2 > remaining) {
        wake = deleted === 32 ? now() + 1n : tomorrow();
        break proofs;
      }
      db.query("DELETE FROM item WHERE e=? AND k=? AND v=?", ...args);
      ++deleted;
    }
    if (Array.isArray(batch) && Array.isArray(batch[0])) reclaimed += row.b.byteLength;
    db.query("DELETE FROM proof WHERE v=?", row.v);
    if (++collected === dailyProofLimit) {
      wake = tomorrow();
      break;
    }
    if (i === 31) wake = now() + 1n;
  }
  if (collected > start || deleted) {
    db.query(`INSERT INTO meta(n,b,overlay,added,proof_bytes) VALUES (5,?,?,?,?)
      ON CONFLICT(n) DO UPDATE SET b=excluded.b, overlay=overlay+excluded.overlay,
      added=added+excluded.added, proof_bytes=proof_bytes+excluded.proof_bytes`,
      bind(encode([day, collected])), -deleted, -deleted, -reclaimed);
  }
  if (deleted) db.charge(deleted + 1, "ordinary");
  return wake;
}
