import * as membership from "./membership";
import { same, values } from "./objects";
import type { Proof, Route } from "./routes";
import { checkDependencies, digest, signed } from "./state";
import {
  bind, bytes, cleanupLimit, matches, metaSlot, protectionLimit, randomId, rotationWrites, untilMidnight, type GroupRow, type RelayStorage,
} from "./storage";
import { binary, cbor, decode, encode, equal, failure, HttpError, now, requireThat, tuple, uint, type Bytes, type Value } from "./wire";

const payload = 262140;
const stride = 1000;
const overhead = 15 * 1024 * 1024 + 256 * 1024;
const maximum = 998 * payload + overhead + 4096;

function reservation(size: number) {
  const chunks = Math.min(998, Math.ceil(size / payload) + 2);
  return Math.min(rotationWrites, chunks * 8 + 64 * 16 + 3 * 64 + 128 * 8);
}

type Stage = {
  slot: number; size: number; controls: number; retries: number; attempts: number; count: number; total: number;
};

export function register(db: RelayStorage, scope: Value, device: Bytes, key: Bytes, head: Value) {
  const fields = tuple(signed("manifest", key, head), 7);
  const tip = binary(tuple(scope, 6)[5], 32);
  requireThat(same(fields, [scope, 1n, [], binary(fields[3], 32), tip, null, device]));
  db.query("INSERT INTO writer VALUES (0, ?, ?)", bind(device), bind(tip.slice(0, 16)));
  db.setMeta(metaSlot.head, head);
  db.setMeta(metaSlot.base, [0n, bytes(db.group()!.base_hash), 0n]);
  db.setMeta(metaSlot.bitmap, new Uint8Array());
  db.setMeta(metaSlot.boundary, [1n, head]);
}

export async function change(body: Bytes, group: GroupRow, auth: Proof, key: Bytes, recovering: boolean) {
  const [entry, boxes, id, index, capsule, manifest, signature] = tuple(decode(body), 7);
  const fields = tuple(tuple(manifest, 2)[0], 7);
  values(fields[2], 512);
  const input = await membership.proposal(encode([entry, boxes, id, null, capsule]), group, auth, key, recovering, true);
  return { input, index, manifest, signature, request: digest("request", body) };
}

function install(db: RelayStorage, group: GroupRow, target: Route, auth: Proof, generation: Bytes,
  update: Awaited<ReturnType<typeof change>>, stage?: Stage) {
  const { input, index, manifest, signature, request } = update;
  const { next, rotating, newcomer } = input;
  requireThat(rotating === !!stage);
  requireThat(next.revision === BigInt(group.revision + 1) && next.prior && matches(group.roster_hash, next.prior), 409);
  const prior = db.meta(metaSlot.head);
  const [, revision, positions, oldRoot] = tuple(tuple(prior, 2)[0], 7);
  const parent = digest("manifest", prior);
  const author = next.devices.find(member => equal(member.id, auth.device)) ?? newcomer;
  requireThat(author, 403);
  const fields = tuple(signed("manifest", author.sign, manifest), 7);
  const root = binary(fields[3], 32);
  const cut = uint(revision) + 1n;
  requireThat(cut <= BigInt(Number.MAX_SAFE_INTEGER));
  const kept = values(positions, 512).filter(position =>
    !rotating || next.devices.some(member => same(member.id, tuple(position, 4)[0])));
  const scope = [2n, generation, bytes(group.group_id), next.epoch, next.revision, next.hash];
  requireThat(same(fields, [scope, cut, kept, root, next.hash, parent, author.id]));
  let proof: Value;
  if (stage) {
    const [id, count, directory, data, oldMap, dependencies, chunks] = tuple(index, 7);
    const entries = values(chunks, 998);
    requireThat(same(id, input.leaseId) && uint(count) <= 100000n && uint(data, 1n) <= 900n &&
      uint(oldMap, 1n) <= 49n && entries.length > Number(uint(data) + uint(oldMap)) &&
      entries.length <= Number(uint(data) + uint(oldMap)) + 49 && equal(next.base, digest("index", index)));
    checkDependencies({ positions, committed: db.committed.bind(db) }, dependencies);
    const link = [parent, digest("manifest", manifest), oldRoot, root, next.hash, next.base, binary(directory, 32)];
    signed("rotation", author.sign, [link, signature]);
    const start = stage.slot * stride;
    const rows = db.query<{ n: number; size: number; digest: ArrayBuffer }>(
      "SELECT n,length(b) AS size,digest FROM base WHERE n>=? AND n<? ORDER BY n", start, start + stride);
    if (rows.length !== entries.length || stage.count !== rows.length || stage.total > stage.size ||
      !rows.every((row, i) => row.n === start + i && same(entries[i], [BigInt(i), BigInt(row.size), bytes(row.digest)]))) {
      if (stage.attempts === 2) {
        db.query("DELETE FROM lease");
        db.query("UPDATE day_budget SET remaining=0");
      } else db.query("UPDATE rotation SET attempts=attempts+1 WHERE slot=?", stage.slot);
      return cbor([409n, null], 409);
    }
    db.query("UPDATE day_budget SET remaining=0");
    proof = ["rotation", link, signature, index, db.meta(metaSlot.bitmap)];
    db.query("UPDATE rotation SET cut=?, parts=?, idx=? WHERE slot=?", Number(cut), Number(data), bind(encode(index)), stage.slot);
    db.query("UPDATE meta SET overlay=0, added=0 WHERE n IN (1,5)");
    db.setMeta(metaSlot.base, [BigInt(stage.slot), next.base, count]);
    db.setMeta(metaSlot.bitmap, new Uint8Array(Math.ceil(Number(count) / 8)));
    db.setMeta(metaSlot.switched, [request, next.revision, next.hash]);
  } else {
    requireThat(index === null && signature === null && same(oldRoot, root));
    proof = ["membership", next.hash];
  }
  const response = membership.commit(db, group, target, auth, next.role === "recovery", input, generation);
  db.query("INSERT INTO proof VALUES (?, ?)", Number(cut), bind(encode([proof, manifest])));
  db.setMeta(metaSlot.head, manifest);
  return response;
}

export function rotate(db: RelayStorage, group: GroupRow, target: Route, auth: Proof, generation: Bytes,
  body: Bytes, update?: Awaited<ReturnType<typeof change>>) {
  if (update && target.kind !== "switch") return install(db, group, target, auth, generation, update);
  const head = db.meta(metaSlot.head);
  const parent = digest("manifest", head);
  const lease = db.lease(group);
  const budget = db.budget();
  const expires = Number(now()) + 1800;
  if (target.kind === "freeze") {
    const [tip, hash, size] = tuple(decode(body), 3);
    requireThat(uint(size, 1n) <= 998n * BigInt(payload));
    requireThat(matches(group.roster_hash, binary(tip, 32)) && same(hash, parent), 409);
    if (lease) {
      requireThat(db.get("SELECT 1 FROM rotation WHERE id=? AND size=?", lease.id, Number(size)), 409);
      requireThat(lease.purpose === "rotation" && matches(lease.holder, auth.device) && matches(lease.checkpoint, parent), 409);
      return cbor([bytes(lease.id), BigInt(lease.expires), head]);
    }
    requireThat(BigInt(group.revision) < membership.maxRevision, 507);
    db.capacity(group, 0, Number(size) + overhead + 4096, true);
    const id = bind(randomId());
    db.mutation(target, auth, 16, { reserve: reservation(Number(size)) });
    db.query("INSERT OR REPLACE INTO lease VALUES (1, ?, ?, 'rotation', ?, ?, x'', ?, ?, ?)",
      id, bind(auth.device), group.roster_hash, bind(parent), expires, Number(!!auth.recoveryProof), budget.day);
    db.query("INSERT INTO rotation(id,size,controls,retries,attempts,count,total) VALUES (?,?,1,0,0,0,0)", id, Number(size));
    if (auth.recoveryProof) db.query("UPDATE provisional SET expires=? WHERE id=?", expires, bind(auth.device));
    return cbor([bytes(id), BigInt(expires), head]);
  }
  const upload = target.kind === "upload";
  const [id, number, chunk] = update ? [update.input.leaseId] : tuple(decode(body), upload ? 3 : 1);
  requireThat(lease?.purpose === "rotation" && matches(lease.id, binary(id, 16)) &&
    matches(lease.holder, auth.device) && matches(lease.checkpoint, parent), 409);
  const stage = db.get<Stage>("SELECT * FROM rotation WHERE id=?", lease.id);
  requireThat(stage, 409);
  const retry = upload && uint(number) < BigInt(stage.count);
  const cost = upload ? 8 : update ? 64 : 16;
  const renew = budget.day !== lease.day;
  const reserve = reservation(stage.size);
  const daily = renew && budget.protection + reserve > protectionLimit;
  const abort = target.kind === "abort";
  const release = abort || (!!update && stage.attempts === 2);
  const exhausted = !renew && (budget.remaining < cost + (release ? 0 : 8) ||
    budget.protection + cost > protectionLimit);
  const space = update ? 256 * 1024 : upload && !retry ? body.length + 4096 : 0;
  const limited = (space && !db.fits(space, true)) || (retry && stage.retries >= 128) ||
    (!upload && !update && stage.controls >= 64);
  if (daily || exhausted || limited) {
    const permanent = limited || (update && (update.input.next.revision > membership.maxRevision ||
      !db.fitsMetadata(group, update.input.metadata, true))) ||
      (upload && !retry && stage.total + binary(chunk).length > stage.size);
    db.query("DELETE FROM lease");
    db.query("UPDATE day_budget SET remaining=0, protection=min(?,protection+3) WHERE day=?", protectionLimit, budget.day);
    return failure(new HttpError(507, daily && !permanent ? untilMidnight() : null));
  }
  db.mutation(target, auth, cost, renew ? { reserve } : "protection", false, release);
  if (renew) db.query("UPDATE lease SET day=?", budget.day);
  if (update) return install(db, group, target, auth, generation, update, stage);
  if (abort) {
    db.query("DELETE FROM lease");
    return cbor(null);
  }
  if (!upload) {
    db.query("UPDATE lease SET expires=?", expires);
    db.query("UPDATE provisional SET expires=? WHERE id=?", expires, lease.holder);
    db.query("UPDATE rotation SET controls=controls+1 WHERE slot=?", stage.slot);
    return cbor([BigInt(expires), BigInt(stage.count)]);
  }
  const data = binary(chunk);
  requireThat(data.length > 0 && data.length <= payload && uint(number) < 998n);
  const n = stage.slot * stride + Number(number);
  const hash = digest("chunk", data);
  if (retry) {
    const row = db.get<{ b: ArrayBuffer }>("SELECT b FROM base WHERE n=?", n);
    requireThat(row && matches(row.b, data), 409);
    db.query("UPDATE rotation SET retries=retries+1 WHERE slot=?", stage.slot);
  } else {
    requireThat(number === BigInt(stage.count), 409);
    requireThat(stage.total + data.length <= stage.size, 507);
    db.query("INSERT INTO base VALUES (?, ?, ?)", n, bind(data), bind(hash));
    db.query("UPDATE rotation SET count=count+1,total=total+? WHERE slot=?", data.length, stage.slot);
  }
  return cbor([hash]);
}

export function readBase(db: RelayStorage, body: Bytes) {
  const [id, index] = tuple(decode(body), 2);
  const current = tuple(db.meta(metaSlot.base), 3)[0];
  const row = db.get<{ idx: ArrayBuffer; cut: number; parts: number; slot: number }>(
    id === null ? "SELECT idx,cut,parts,slot FROM rotation WHERE slot=? AND cut IS NOT NULL" :
      "SELECT idx,cut,parts,slot FROM rotation WHERE id=? AND cut IS NOT NULL",
    id === null ? Number(current) : bind(binary(id, 16)));
  requireThat(row && (BigInt(row.slot) === current || BigInt(row.cut) > uint(tuple(db.meta(metaSlot.boundary), 2)[0])), 409);
  requireThat(uint(index) < 998n && (BigInt(row.slot) === current || Number(index) >= row.parts), 409);
  const chunk = db.get<{ b: ArrayBuffer }>("SELECT b FROM base WHERE n=?", row.slot * stride + Number(index));
  requireThat(chunk, 404);
  return cbor([decode(bytes(row.idx)), bytes(chunk.b)]);
}

export function fitsState(db: RelayStorage, proofs: number, growth: number) {
  return db.fits(growth + maximum + Math.max(0, 101760 * 1368 - proofs), true);
}

export function retire(db: RelayStorage, floor: bigint, wake?: bigint) {
  const group = db.group()!;
  const lease = db.lease(group);
  const sooner = (at: bigint) => !wake || at < wake ? at : wake;
  if (lease?.purpose === "rotation") wake = sooner(BigInt(lease.expires));
  const old = db.query<{ rowid: number }>("SELECT rowid FROM item WHERE e<? LIMIT 32", group.epoch);
  const current = Number(tuple(db.meta(metaSlot.base), 3)[0]);
  const stage = db.get<{ slot: number; parts: number; cut: number | null; idx: ArrayBuffer }>(
    `SELECT slot,parts,cut,idx FROM rotation WHERE (cut IS NULL AND id IS NOT ?)
     OR (cut IS NOT NULL AND (slot<>? AND parts>0 OR cut<=? AND (slot<>? OR maps=1)))
     ORDER BY slot LIMIT 1`, lease?.id ?? null, current, Number(floor), current);
  if (!old.length && !stage) return wake;
  const budget = db.budget();
  if (budget.protection + 102 > cleanupLimit) return sooner(BigInt(budget.day + 1) * 86400n);
  const before = db.rowsWritten;
  if (old.length) {
    for (const row of old) db.query("DELETE FROM item WHERE rowid=?", row.rowid);
  } else if (stage) {
    const active = stage.slot === current;
    const maps = !stage.cut || BigInt(stage.cut) <= floor;
    const start = stride * stage.slot;
    const end = active ? stage.parts + Number(uint(tuple(decode(bytes(stage.idx)), 7)[4])) : maps ? stride : stage.parts;
    const rows = db.query<{ n: number }>("SELECT n FROM base WHERE n>=? AND n<? LIMIT 32",
      start + (active ? stage.parts : 0), start + end);
    for (const row of rows) db.query("DELETE FROM base WHERE n=?", row.n);
    if (rows.length < 32) {
      if (active) db.query("UPDATE rotation SET maps=0 WHERE slot=?", stage.slot);
      else if (maps) db.query("DELETE FROM rotation WHERE slot=?", stage.slot);
      else db.query("UPDATE rotation SET parts=0 WHERE slot=?", stage.slot);
    }
  }
  db.charge(db.rowsWritten - before + 3, "cleanup");
  return sooner(now() + 1n);
}
