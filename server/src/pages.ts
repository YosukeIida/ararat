import { readBase } from "./rotation";
import type { Proof, Route } from "./routes";
import { bind, bytes, metaSlot, randomId, type GroupRow, type RelayStorage } from "./storage";
import {
  HttpError, binary, cbor, decode, equal, logBytes, now, requireThat, tuple, uint, type Bytes, type Value,
} from "./wire";

const lastId = new Uint8Array(32).fill(255);

export function page(db: RelayStorage, group: GroupRow, target: Route, auth: Proof, body: Bytes, ticket?: Value[]) {
  const time = now();
  const day = Number(time / 86400n);
  const saved = db.get<{ day: number; reads: number; requests: number; next_lease: number }>(
    "SELECT * FROM page_budget WHERE slot = 1");
  const budget = saved?.day === day ? saved : { reads: 0, requests: 0 };
  let nextLease = BigInt(saved?.next_lease ?? 0);
  const retry = () => new HttpError(429, BigInt(day + 1) * 86400n - time);
  if (budget.requests >= 8000 || budget.reads + 32 > 2500000) throw retry();
  function finish(response: Response) {
    const reads = budget.reads + db.rowsRead + 1;
    if (reads > 2500000) throw retry();
    db.query("INSERT OR REPLACE INTO page_budget VALUES (1, ?, ?, ?, ?)", day, reads, budget.requests + 1, Number(nextLease));
    return response;
  }
  if (target.kind === "base") return finish(readBase(db, body));
  const request = decode(body);
  const head = db.meta(metaSlot.head);
  const [, identityHash, count] = tuple(db.meta(metaSlot.base), 3);
  const base = binary(identityHash, 32);
  const boundary = tuple(db.meta(metaSlot.boundary), 2);
  if (Array.isArray(request) && request.length === 1 && request[0] === "start") {
    const entries = Number(uint(count));
    requireThat(entries <= 100000);
    const bitmap = binary(db.meta(metaSlot.bitmap), Math.ceil(entries / 8));
    const unused = bitmap.length * 8 - entries;
    requireThat(!unused || (bitmap[bitmap.length - 1] & ((1 << unused) - 1)) === 0);
    return finish(cbor([head, boundary, base, bitmap]));
  }
  const [cursor, size, freeze] = tuple(request, 3);
  requireThat(uint(size, 1n) <= 128n && typeof freeze === "boolean");
  let remaining = Math.min(Number(size), Math.floor((2500000 - budget.reads - 24) / 2));
  const through = uint(tuple(tuple(head, 2)[0], 7)[1]);
  const floor = uint(boundary[0]);
  const [identity, proofAt, revision, key] = typeof cursor === "bigint"
    ? [base, cursor, cursor, lastId] : tuple(cursor, 4);
  let after = uint(proofAt);
  let v = uint(revision);
  let k = binary(key, 32);
  requireThat(equal(binary(identity, 32), base) && floor <= after && v <= after && after <= through, 409);

  let expires: bigint | null = null;
  if (freeze) {
    if (ticket && uint(ticket[3]) > time) throw new HttpError(409, uint(ticket[3]) - time);
    const lease = db.lease(group);
    if (lease) throw new HttpError(409, BigInt(lease.expires) - time);
    if (nextLease > time) throw new HttpError(409, nextLease - time);
    const device = bind(auth.device);
    db.mutation(target, auth, 2);
    expires = time + 5n;
    nextLease = expires + 5n;
    db.query("INSERT OR REPLACE INTO lease VALUES (1, ?, ?, 'read', ?, x'', x'', ?, 0, ?)",
      bind(randomId()), device, group.roster_hash, Number(expires), day);
  }
  const proofs: Value[] = [];
  const items: Value[] = [];
  let available = logBytes;
  if (after < through) {
    const rows = db.storage.sql.exec<{ v: number; b: ArrayBuffer }>(
      "SELECT v,b FROM proof WHERE v > ? AND v <= ? ORDER BY v LIMIT ?", Number(after), Number(through), remaining);
    for (const row of rows) {
      requireThat(BigInt(row.v) === after + 1n, 409);
      if (row.b.byteLength > available) break;
      available -= row.b.byteLength;
      proofs.push([++after, bytes(row.b)]);
      --remaining;
    }
    db.rowsRead += rows.rowsRead;
    requireThat(proofs.length > 0, 409);
  }
  let done = false;
  if (after === through && remaining > 0) {
    const rows = db.storage.sql.exec<{ v: number; k: ArrayBuffer; b: ArrayBuffer }>(
      "SELECT v,k,b FROM item WHERE e=? AND (v,k)>(?,?) AND v<=? ORDER BY v,k LIMIT ?",
      group.epoch, Number(v), bind(k), Number(through), remaining + 1);
    done = true;
    for (const row of rows) {
      if (!remaining || row.b.byteLength > available) {
        done = false;
        break;
      }
      available -= row.b.byteLength;
      v = BigInt(row.v);
      k = bytes(row.k);
      items.push([v, k, bytes(row.b)]);
      --remaining;
    }
    db.rowsRead += rows.rowsRead;
  }
  const next = [base, after, done ? through : v, done ? lastId : k];
  const response = cbor([head, proofs, items, next, done, expires]);
  if (!freeze && proofAt === through && revision === through && equal(binary(key, 32), lastId) &&
    done && !proofs.length && !items.length) return response;
  return finish(response);
}
