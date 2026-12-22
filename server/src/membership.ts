import { capsule, roster, same, snapshot, values, vector } from "./objects";
import type { Proof, Route } from "./routes";
import { checkChunks, reclaimManifest, removeStage, saveManifest } from "./snapshots";
import {
  bind, bytes, matches, utcDay, type GroupRow, type RelayStorage, type StageRow,
} from "./storage";
import { binary, cbor, decode, encode, equal, fromKey, hash, now, requireThat, tuple, uint, validSignature, type Bytes } from "./wire";

export const maxRevision = 512n;

export async function candidate(body: Bytes) {
  const value = values(decode(body), 7);
  requireThat(value.length === 6 || value.length === 7);
  const [group, epoch, revision, device, sign, seal, id] = value;
  const key = binary(sign, 32);
  const deviceId = binary(device, 32);
  requireThat(equal(await hash(key), deviceId), 401);
  return {
    key, device: deviceId, seal: binary(seal, 32), group: binary(group, 16),
    epoch: uint(epoch, 1n), revision: uint(revision, 1n), lease: id === undefined ? null : binary(id, 16),
  };
}

export function prepare(
  db: RelayStorage, group: GroupRow, target: Route, auth: Proof, value: Awaited<ReturnType<typeof candidate>>,
) {
  requireThat(matches(group.group_id, value.group) && value.epoch === BigInt(group.epoch) &&
    value.revision === BigInt(group.revision), 409);
  requireThat(!db.device(value.device), 409);
  const lease = db.lease(group);
  const expires = Number(now()) + 600;
  if (lease) {
    requireThat(!target.target.startsWith("/v2/"), 409);
    const registration = db.provisional(group, auth.device);
    requireThat(lease.purpose === "rotation" && lease.provisional && matches(lease.holder, auth.device) &&
      value.lease && matches(lease.id, value.lease) && registration &&
      matches(registration.sign, value.key) && matches(registration.seal, value.seal), 409);
    db.mutation(target, auth, 3, lease.day === utcDay() ? "protection" : "reserve");
    const leaseExpiry = Number(now()) + 1800;
    db.query("UPDATE provisional SET expires = ? WHERE slot = 1", expires);
    db.query("UPDATE lease SET expires = ?, day = ? WHERE slot = 1", leaseExpiry, utcDay());
    db.query("UPDATE stage SET expires = ? WHERE lease = ?", leaseExpiry, lease.id);
  } else {
    requireThat(value.lease === null, 409);
    if (target.target.startsWith("/v2/")) requireThat(BigInt(group.revision) < maxRevision, 507);
    db.capacity(group, 256, 0, true);
    db.mutation(target, auth, 1);
    db.query("INSERT OR REPLACE INTO provisional VALUES (1, ?, ?, ?, ?, ?)",
      bind(value.device), bind(value.key), bind(value.seal), group.roster_hash, expires);
  }
  return cbor([BigInt(expires)]);
}

export async function proposal(body: Bytes, group: GroupRow, auth: Proof, sign: Bytes, recovering: boolean, state = false) {
  const [entry, handoffs, lease, manifest, nextCapsule] = tuple(decode(body), 5);
  const next = await roster(binary(entry));
  requireThat(next.action !== "create" && (recovering
    ? next.role === "recovery" && (next.action === "add" || next.action === "recover-rotate")
    : next.role === "device" && next.action !== "recover-rotate"), 403);
  const signer = recovering ? bytes(group.recovery_admit) : auth.device;
  requireThat(equal(signer, next.signerId) &&
    await next.verify(recovering ? bytes(group.recovery_admit) : sign), 401);
  const rotating = next.action === "rotate" || next.action === "recover-rotate";
  const admit = next.admission === null ? null : tuple(next.admission, next.action === "replace" ? 4 : 3);
  requireThat(!!admit === ["add", "replace", "recover-rotate"].includes(next.action));
  let newcomer = null;
  let invitation = null;
  let finalHead = null;
  if (admit) {
    newcomer = next.devices.find(member => equal(member.id, binary(admit[0], 32)));
    invitation = admit[1] === null ? null : binary(admit[1], 16);
    requireThat(newcomer && await validSignature(newcomer.sign, [
      "ararat-sync/v1/admit", next.group, next.prior, next.revision, invitation, newcomer.id, newcomer.sign, newcomer.seal,
    ], binary(admit[2], 64)), 401);
    if (next.action === "replace" && admit[3] !== null) {
      finalHead = vector([admit[3]], next.epoch)[0];
      requireThat(equal(finalHead.device, auth.device));
    }
  }
  const expected = rotating ? next.devices : newcomer ? [newcomer] : [];
  const boxes = values(handoffs, 8);
  requireThat(boxes.length === expected.length && next.commitments.length === expected.length);
  const committed = await Promise.all(boxes.map(async (item, index) => {
    const [address, raw] = tuple(item, 2);
    const [recipient, digest] = tuple(next.commitments[index], 2);
    const device = binary(address, 32);
    const box = binary(raw);
    const [encapsulation, ciphertext] = tuple(decode(box), 2);
    binary(encapsulation, 32);
    binary(ciphertext, 119);
    requireThat(equal(device, expected[index].id) && equal(device, binary(recipient, 32)) &&
      equal(await hash(box), binary(digest, 32)));
    return { device, box };
  }));

  const leaseId = rotating ? binary(lease, 16) : null;
  if (state) requireThat(next.override === null && same(next.cutoff, []) && manifest === null);
  const snap = rotating && !state ? await snapshot(binary(manifest), sign) : null;
  const newCapsule = rotating ? binary(nextCapsule) : null;
  if (newCapsule) await capsule(newCapsule, next.capsule);
  requireThat(rotating || lease === null && manifest === null && nextCapsule === null);
  if (snap) requireThat(snap.purpose === "rotation" && equal(snap.author, auth.device) &&
    equal(snap.group, next.group) && snap.epoch === next.epoch && equal(snap.hash, next.base) && same(snap.cutoff, next.cutoff));

  let frozen = null;
  if (next.override !== null) {
    requireThat(next.action === "recover-rotate");
    const [heads, floor, approval] = tuple(next.override, 3);
    vector(heads, next.epoch - 1n);
    if (floor !== null) {
      const [millis, counter, node] = tuple(floor, 3);
      requireThat(uint(millis) <= now() * 1000n + 300000n && counter === 0n && equal(binary(node, 32), auth.device));
    }
    requireThat(await validSignature(bytes(group.recovery_admit), [
      "ararat-sync/v1/recovery", next.group, next.prior, next.epoch, heads, next.cutoff, next.base, floor,
    ], binary(approval, 64)), 401);
    frozen = heads;
  }
  const metadata = next.raw.length + 128 + committed.reduce((sum, item) => sum + item.box.length + 96, 0) +
    (newcomer ? 128 : 0) + (snap ? snap.raw.length + encode(frozen ?? next.cutoff).length + encode(next.cutoff).length + 256 : 0) +
    (newCapsule ? newCapsule.length - group.capsule.byteLength : 0);
  return { next, rotating, newcomer, invitation, finalHead, committed, leaseId, snap, newCapsule, frozen, metadata };
}

export function commit(
  db: RelayStorage, group: GroupRow, target: Route, auth: Proof, recovering: boolean,
  input: Awaited<ReturnType<typeof proposal>>, generation: Bytes,
) {
  const state = target.target.startsWith("/v2/");
  const { next, rotating, newcomer, invitation, finalHead, committed, leaseId, snap, newCapsule, frozen, metadata } = input;
  requireThat(matches(group.group_id, next.group) && equal(generation, next.generation));
  if (!state && !recovering && matches(group.roster_hash, next.hash)) {
    db.mutation(target, auth, 0);
    return cbor([next.revision, next.hash]);
  }
  requireThat(next.revision === BigInt(group.revision + 1) && next.prior &&
    matches(group.roster_hash, next.prior) && next.epoch === BigInt(group.epoch + Number(rotating)), 409);
  requireThat(next.revision <= (rotating ? maxRevision : 496n), 507);
  const previous = db.get<{ entry: ArrayBuffer }>("SELECT entry FROM roster WHERE revision = ?", group.revision);
  requireThat(previous, 500);
  const [prior] = tuple(decode(bytes(previous.entry)), 3);
  const priorFields = tuple(prior, 17);
  const keys = [next.locator, next.read, next.recoveryRead, next.recoveryAdmit, next.capsule];
  if (!rotating) {
    requireThat(keys.every((key, index) => equal(key, binary(priorFields[index + 8], 32))) &&
      same([next.base, next.cutoff], priorFields[14]));
  } else {
    requireThat(keys.every((key, index) => !equal(key, binary(priorFields[index + 8], 32))) &&
      !matches(group.base_hash, next.base));
  }
  const old = db.query<{ id: ArrayBuffer; sign: ArrayBuffer; seal: ArrayBuffer }>(
    "SELECT id, sign, seal FROM device WHERE removed IS NULL ORDER BY id");
  const nextKnown = next.devices.filter(device => !newcomer || !equal(device.id, newcomer.id));
  requireThat(nextKnown.every(member => old.some(row => matches(row.id, member.id) &&
    matches(row.sign, member.sign) && matches(row.seal, member.seal))));
  const removed = old.filter(row => !nextKnown.some(member => matches(row.id, member.id)));
  const lease = db.lease(group);
  let stage: StageRow | undefined;
  const replacing = next.action === "replace";

  if (newcomer) {
    requireThat(!db.device(newcomer.id), 409);
    if (recovering) {
      const provisional = db.provisional(group, auth.device);
      requireThat(provisional && equal(auth.device, newcomer.id) &&
        matches(provisional.sign, newcomer.sign) && matches(provisional.seal, newcomer.seal) && invitation === null, 403);
    } else if (replacing) {
      requireThat(invitation === null && removed.length === 1 && matches(removed[0].id, auth.device), 403);
      const head = db.head(group.epoch, auth.device);
      requireThat(head ? finalHead && fromKey(head.seq) === finalHead.sequence && matches(head.chain, finalHead.chain) : finalHead === null, 409);
    } else {
      const pair = invitation && db.invite(invitation);
      requireThat(pair && pair.epoch === group.epoch && matches(pair.sponsor, auth.device) &&
        matches(pair.join_key, newcomer.sign), 403);
    }
  } else {
    requireThat(rotating && !recovering && next.admission === null);
  }

  if (!rotating) {
    requireThat(!lease && (replacing || removed.length === 0), 409);
  } else {
    requireThat(!recovering || removed.length > 0, 409);
    requireThat(lease && leaseId && matches(lease.id, leaseId) && matches(lease.holder, auth.device) &&
      lease.purpose === "rotation" && next.devices.some(member => equal(member.id, auth.device)), 409);
  }
  if (rotating && !state) {
    requireThat(lease && lease.day === utcDay() && snap && newCapsule &&
      matches(group.roster_hash, snap.prior) && matches(group.base_hash, snap.source), 409);
    stage = db.stage(group);
    requireThat(stage && matches(stage.id, bytes(lease.id)) && matches(stage.holder, auth.device), 409);
    const storedHeads = db.heads(group.epoch);
    requireThat(same(decode(bytes(lease.heads)), storedHeads) && same(frozen ?? next.cutoff, storedHeads), 409);
    if (frozen !== null) {
      const maximum = vector(frozen, BigInt(group.epoch));
      requireThat(vector(next.cutoff, BigInt(group.epoch)).every(head => {
        const limit = maximum.find(row => equal(row.device, head.device));
        return limit && head.sequence <= limit.sequence && db.hasCutoff(group.epoch, head.device, head.sequence, head.chain);
      }), 409);
    }
    checkChunks(db, stage, snap);
  }

  db.capacity(group, metadata, 0, rotating);
  if (!state) db.mutation(target, auth, rotating ? 28 : 13, rotating ? "protection" : "ordinary", replacing, rotating);
  else if (!rotating) db.mutation(target, auth, 19, "ordinary", replacing);
  const revision = Number(next.revision);
  const epoch = Number(next.epoch);
  db.query("INSERT INTO roster VALUES (?, ?, ?, ?)", revision, epoch, bind(next.hash), bind(next.raw));
  for (const device of removed) db.query("UPDATE device SET removed = ? WHERE id = ?", revision, device.id);
  if (newcomer) {
    db.query("INSERT INTO device VALUES (?, ?, ?, ?, NULL)", bind(newcomer.id), bind(newcomer.sign), bind(newcomer.seal), revision);
  }
  for (const handoff of committed) db.query("INSERT INTO handoff VALUES (?, ?, ?)", epoch, bind(handoff.device), bind(handoff.box));
  if (invitation) db.query("DELETE FROM pairing WHERE id = ?", bind(invitation));
  if (recovering) db.query("DELETE FROM provisional WHERE slot = 1");
  if (state && newcomer) {
    db.query("INSERT INTO writer VALUES (?, ?, ?)", revision, bind(newcomer.id), bind(next.hash.slice(0, 16)));
    if (replacing) db.replaceWriter(auth.device, newcomer.id);
  }
  if (state && rotating && newCapsule) {
    db.query("UPDATE sync_group SET base_hash=?, checkpoint=?, capsule=? WHERE slot=1",
      bind(next.base), bind(next.base), bind(newCapsule));
    db.query("DELETE FROM lease WHERE slot=1");
  } else if (snap && newCapsule) {
    saveManifest(db, snap);
    reclaimManifest(db, group.base_hash);
    if (!matches(group.base_hash, bytes(group.checkpoint))) reclaimManifest(db, group.checkpoint);
    db.query("INSERT INTO epoch_close VALUES (?, ?, ?, ?)", group.epoch, bind(encode(frozen ?? next.cutoff)),
      bind(encode(next.cutoff)), revision);
    db.query("UPDATE sync_group SET base_hash = ?, checkpoint = ?, tail_count = 0, tail_bytes = 0, capsule = ? WHERE slot = 1",
      bind(next.base), bind(next.base), bind(newCapsule));
    db.query("DELETE FROM lease WHERE slot = 1");
  } else if (db.stage(group)) {
    removeStage(db);
  }
  db.query(`UPDATE sync_group SET epoch = ?, revision = ?, roster_hash = ?, locator = ?, read_key = ?,
    recovery_read = ?, recovery_admit = ?, metadata = metadata + ? WHERE slot = 1`,
    epoch, revision, bind(next.hash), bind(next.locator), bind(next.read), bind(next.recoveryRead), bind(next.recoveryAdmit), metadata);
  return cbor([next.revision, next.hash]);
}
