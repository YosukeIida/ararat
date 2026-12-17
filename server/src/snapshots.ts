import { blob, same, snapshot } from "./objects";
import type { Proof, Route } from "./routes";
import {
  bind, bytes, matches, maxSlot, randomId, receipt, serializedHeads, utcDay,
  type GroupRow, type RelayStorage, type StageRow,
} from "./storage";
import { base64url, binary, cbor, decode, equal, hash, HttpError, now, requireThat, tuple, type Bytes } from "./wire";

export function removeStage(db: RelayStorage) {
  db.query(`INSERT OR IGNORE INTO snapshot_cleanup
    SELECT snapshot FROM stage WHERE slot = 1 AND EXISTS (
      SELECT 1 FROM snapshot_chunk WHERE snapshot_id = stage.snapshot
    )`);
  db.query("DELETE FROM stage WHERE slot = 1");
}

export function reclaimManifest(db: RelayStorage, digest: ArrayBuffer) {
  db.query("INSERT OR IGNORE INTO snapshot_cleanup SELECT snapshot FROM manifest WHERE digest = ?", digest);
}

export function reap(
  db: RelayStorage, route: Route, auth: Proof, protection: boolean, limit = 32,
): Response | undefined {
  const unused = db.get<{ snapshot: ArrayBuffer }>("SELECT snapshot FROM snapshot_cleanup ORDER BY snapshot LIMIT 1");
  if (!unused) return;
  if (db.snapshotReaders.has(base64url(bytes(unused.snapshot)))) return cbor([409n, 0n], 409);
  const rows = db.query<{ idx: number }>("SELECT idx FROM snapshot_chunk WHERE snapshot_id = ? ORDER BY idx LIMIT ?", unused.snapshot, limit + 1);
  const last = rows.length <= limit;
  db.mutation(route, auth, Math.min(rows.length, limit) * 2 + Number(last), protection ? "protection" : "ordinary");
  for (const row of rows.slice(0, limit)) db.query("DELETE FROM snapshot_chunk WHERE snapshot_id = ? AND idx = ?", unused.snapshot, row.idx);
  if (last) db.query("DELETE FROM snapshot_cleanup WHERE snapshot = ?", unused.snapshot);
  return cbor([409n, 0n], 409);
}

function freeSnapshotId(db: RelayStorage, id: Bytes) {
  requireThat(!db.get("SELECT 1 FROM manifest WHERE snapshot = ?", bind(id)) &&
    !db.get("SELECT 1 FROM snapshot_chunk WHERE snapshot_id = ? LIMIT 1", bind(id)), 409);
}

export function exclusive(db: RelayStorage, group: GroupRow, target: Route, auth: Proof, body: Bytes, provisional: boolean) {
  const value = decode(body);
  const lease = db.lease(group);
  if (Array.isArray(value) && value.length === 2) {
    const [action, id] = tuple(value, 2);
    requireThat(action === "renew" || action === "abort" || action === "release");
    requireThat(lease && matches(lease.id, binary(id, 16)) && matches(lease.holder, auth.device), 409);
    const protection = lease.purpose === "rotation";
    if (action === "renew") {
      requireThat(!provisional, 403);
      db.mutation(target, auth, protection ? 2 : 1, protection ? lease.day === utcDay() ? "protection" : "reserve" : "ordinary");
      lease.expires = Number(now()) + 1800;
      lease.day = utcDay();
      db.query("UPDATE lease SET expires = ?, day = ? WHERE slot = 1", lease.expires, lease.day);
      if (protection) db.query("UPDATE stage SET expires = ? WHERE lease = ?", lease.expires, lease.id);
      return cbor(receipt(lease));
    }
    db.mutation(target, auth, 3, protection && lease.day === utcDay() ? "protection" : "ordinary", false, protection);
    removeStage(db);
    db.query("DELETE FROM lease WHERE slot = 1");
    return cbor([]);
  }
  const [purpose, expected, snapshotId] = tuple(value, 3);
  requireThat(purpose === "initial" || purpose === "rotation");
  requireThat(!provisional || purpose === "rotation", 403);
  requireThat(matches(group.roster_hash, binary(expected, 32)), 409);
  const rotation = purpose === "rotation";
  const snapshot = rotation ? binary(snapshotId, 16) : null;
  requireThat(rotation || snapshotId === null);
  if (lease) {
    const stage = rotation ? db.stage(group) : undefined;
    if (BigInt(lease.expires) - now() < 1200n || lease.purpose !== purpose || !matches(lease.holder, auth.device) ||
        lease.provisional !== Number(provisional) || !matches(lease.checkpoint, bytes(group.checkpoint)) ||
        (snapshot && (!stage || !matches(stage.snapshot, snapshot) || !matches(stage.lease, bytes(lease.id))))) {
      throw new HttpError(409, BigInt(lease.expires) - now());
    }
    db.mutation(target, auth, 0, rotation && lease.day === utcDay() ? "protection" : "ordinary");
    return cbor(receipt(lease));
  }
  if (snapshot) freeSnapshotId(db, snapshot);

  const obsolete = db.get("SELECT slot FROM stage WHERE slot = 1");
  if (!rotation && !obsolete) {
    const cleaning = reap(db, target, auth, false);
    if (cleaning) return cleaning;
  }
  db.capacity(group, 0, 0, rotation);
  db.mutation(target, auth, 4, rotation ? "reserve" : "ordinary");
  removeStage(db);
  const id = randomId();
  const expires = Number(now()) + 1800;
  const frozen = serializedHeads(db, group.epoch);
  db.query("INSERT OR REPLACE INTO lease VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    bind(id), bind(auth.device), purpose, group.roster_hash, group.checkpoint, frozen, expires, Number(provisional), utcDay());
  if (snapshot) {
    db.query("INSERT INTO stage (slot, id, snapshot, holder, lease, roster, expires) VALUES (1, ?, ?, ?, ?, ?, ?)",
      bind(id), bind(snapshot), bind(auth.device), bind(id), group.roster_hash, expires);
  }
  return cbor([id, BigInt(expires), bytes(group.checkpoint), decode(bytes(frozen))]);
}

export function stageSnapshot(db: RelayStorage, group: GroupRow, target: Route, auth: Proof, body: Bytes) {
  const value = decode(body);
  const lease = db.lease(group);
  const stage = db.stage(group);
  if (Array.isArray(value) && value.length === 2) {
    const [action, id] = tuple(value, 2);
    requireThat(action === "renew" || action === "abort" || action === "release");
    requireThat(stage && matches(stage.id, binary(id, 16)) && matches(stage.holder, auth.device), 409);
    if (stage.lease) requireThat(lease && matches(lease.id, bytes(stage.lease)), 409);
    const protection = lease?.purpose === "rotation";
    if (protection) requireThat(lease.day === utcDay(), 409);
    const release = protection && action !== "renew";
    db.mutation(target, auth, release ? 3 : 2, protection ? "protection" : "ordinary", false, release);
    if (action === "renew") {
      const expires = Math.min(Number(now()) + 1800, lease?.expires ?? Infinity);
      db.query("UPDATE stage SET expires = ? WHERE slot = 1", expires);
      return cbor([bytes(stage.id), BigInt(expires)]);
    }
    removeStage(db);
    if (release) db.query("DELETE FROM lease WHERE slot = 1");
    return cbor([]);
  }
  const [snapshot, expected, exclusive] = tuple(value, 3);
  requireThat(matches(group.roster_hash, binary(expected, 32)), 409);
  requireThat(lease
    ? lease.purpose === "initial" && matches(lease.holder, auth.device) && matches(lease.id, binary(exclusive, 16))
    : exclusive === null, 409);
  const snapshotId = binary(snapshot, 16);
  if (stage) {
    requireThat(matches(stage.holder, auth.device) && matches(stage.snapshot, snapshotId) &&
      (lease ? matches(stage.lease, bytes(lease.id)) : stage.lease === null), 409);
    db.mutation(target, auth, 0);
    return cbor([bytes(stage.id), BigInt(stage.expires)]);
  }
  if (db.get("SELECT slot FROM stage WHERE slot = 1")) {
    db.mutation(target, auth, 2);
    removeStage(db);
    return cbor([409n, 0n], 409);
  }
  const cleaning = reap(db, target, auth, false);
  if (cleaning) return cleaning;
  freeSnapshotId(db, snapshotId);
  db.capacity(group, 512);
  db.mutation(target, auth, 1);
  const id = randomId();
  const expires = Math.min(Number(now()) + 1800, lease?.expires ?? Infinity);
  db.query("INSERT INTO stage (slot, id, snapshot, holder, lease, roster, expires) VALUES (1, ?, ?, ?, ?, ?, ?)",
    bind(id), bind(snapshotId), bind(auth.device), lease?.id ?? null, group.roster_hash, expires);
  return cbor([id, BigInt(expires)]);
}

export async function chunkInput(body: Bytes, sign: Bytes) {
  const info = await blob(body, sign, "snapshot-chunk");
  const [id, index] = tuple(info.coordinate, 2);
  requireThat(info.previous === null && info.checkpoint === null);
  return { info, id: binary(id, 16), index, digest: await hash(body) };
}

export function ingest(
  db: RelayStorage, group: GroupRow, target: Route & { stage: Bytes; index: number }, auth: Proof,
  body: Bytes, parsed: Awaited<ReturnType<typeof chunkInput>>,
) {
  const { info, digest, id, index } = parsed;
  const stage = db.stage(group);
  const lease = db.lease(group);
  requireThat(stage && matches(stage.id, target.stage) && matches(stage.holder, auth.device) &&
    (!stage.lease || lease && matches(lease.id, bytes(stage.lease))), 409);
  const protection = lease?.purpose === "rotation";
  if (protection) requireThat(lease.day === utcDay(), 409);
  requireThat(info.epoch === BigInt(group.epoch + Number(!!protection)) &&
    info.revision === BigInt(group.revision) && matches(group.group_id, info.group) &&
    equal(info.device, auth.device) && matches(stage.snapshot, id) && index === BigInt(target.index));
  const old = db.get<{ digest: ArrayBuffer }>("SELECT digest FROM snapshot_chunk WHERE snapshot_id = ? AND idx = ?",
    stage.snapshot, target.index);
  if (old) {
    requireThat(matches(old.digest, digest), 409);
    db.mutation(target, auth, 0, protection ? "protection" : "ordinary");
    return cbor([digest]);
  }
  if (protection) {
    const cleaning = reap(db, target, auth, true);
    if (cleaning) return cleaning;
  }
  requireThat(stage.count < 900 && stage.bytes + body.length <= maxSlot, 507);
  requireThat(!db.get("SELECT 1 FROM snapshot_chunk WHERE epoch = ? AND name = ?", Number(info.epoch), bind(info.name)) &&
    !db.get("SELECT 1 FROM blob WHERE epoch = ? AND name = ?", Number(info.epoch), bind(info.name)), 409);
  db.capacity(group, 0, body.length + 128, protection);
  db.mutation(target, auth, 3, protection ? "protection" : "ordinary");
  db.query("INSERT INTO snapshot_chunk VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    stage.snapshot, target.index, Number(info.epoch), bind(info.name), bind(digest), info.padded, body.length, bind(body));
  db.query("UPDATE stage SET count = count + 1, bytes = bytes + ? WHERE slot = 1", body.length);
  return cbor([digest]);
}

export function checkChunks(db: RelayStorage, stage: StageRow, value: Awaited<ReturnType<typeof snapshot>>) {
  requireThat(matches(stage.snapshot, value.id) && stage.count === value.chunks.length, 409);
  const stored = db.query<{ idx: number; name: ArrayBuffer; digest: ArrayBuffer; padded: number }>(
    "SELECT idx, name, digest, padded FROM snapshot_chunk WHERE snapshot_id = ? ORDER BY idx", stage.snapshot);
  requireThat(stored.length === value.chunks.length && value.chunks.every((chunk, ordinal) => {
    const row = stored[ordinal];
    return row.idx === ordinal && matches(row.name, chunk.name) && matches(row.digest, chunk.digest) &&
      row.padded === chunk.padded;
  }), 409);
}

export function saveManifest(db: RelayStorage, value: Awaited<ReturnType<typeof snapshot>>) {
  db.query("INSERT INTO manifest VALUES (?, ?, ?, ?, ?)", bind(value.hash), Number(value.epoch),
    bind(value.author), bind(value.id), bind(value.raw));
  db.query("DELETE FROM stage WHERE slot = 1");
}

export function publish(
  db: RelayStorage, group: GroupRow, target: Route, auth: Proof, stageId: Bytes,
  value: Awaited<ReturnType<typeof snapshot>>,
) {
  requireThat(value.purpose === "periodic" && matches(group.group_id, value.group) &&
    equal(value.author, auth.device) && value.epoch === BigInt(group.epoch));
  if (matches(group.checkpoint, value.hash)) {
    db.mutation(target, auth, 0);
    return cbor([value.hash]);
  }
  const lease = db.lease(group);
  const stage = db.stage(group);
  requireThat(stage && matches(stage.id, stageId) && matches(stage.holder, auth.device) &&
    matches(group.roster_hash, value.prior) && matches(group.base_hash, value.source) &&
    (!lease || lease.purpose === "initial" && matches(lease.holder, auth.device)) &&
    (stage.lease === null || lease && matches(lease.id, bytes(stage.lease))) &&
    same(value.cutoff, db.heads(group.epoch)), 409);
  checkChunks(db, stage, value);
  db.capacity(group, value.raw.length + 128);
  db.mutation(target, auth, 5);
  if (!matches(group.base_hash, bytes(group.checkpoint))) reclaimManifest(db, group.checkpoint);
  saveManifest(db, value);
  db.query("UPDATE sync_group SET checkpoint = ?, tail_count = 0, tail_bytes = 0, metadata = metadata + ? WHERE slot = 1",
    bind(value.hash), value.raw.length + 128);
  return cbor([value.hash]);
}
