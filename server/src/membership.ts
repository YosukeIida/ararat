import { capsule, roster, same, values, vector } from "./objects";
import type { Proof, Route } from "./routes";
import {
  bind, bytes, matches, type GroupRow, type RelayStorage,
} from "./storage";
import { binary, cbor, decode, equal, hash, now, requireThat, tuple, uint, validSignature, type Bytes } from "./wire";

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
  requireThat(!db.lease(group) && value.lease === null, 409);
  requireThat(BigInt(group.revision) < maxRevision, 507);
  const expires = Number(now()) + 600;
  db.capacity(group, 256, 0, true);
  db.mutation(target, auth, 1);
  db.query("INSERT OR REPLACE INTO provisional VALUES (1, ?, ?, ?, ?, ?)",
    bind(value.device), bind(value.key), bind(value.seal), group.roster_hash, expires);
  return cbor([BigInt(expires)]);
}

export async function proposal(body: Bytes, group: GroupRow, auth: Proof, sign: Bytes, recovering: boolean) {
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
  if (admit) {
    newcomer = next.devices.find(member => equal(member.id, binary(admit[0], 32)));
    invitation = admit[1] === null ? null : binary(admit[1], 16);
    requireThat(newcomer && await validSignature(newcomer.sign, [
      "ararat-sync/v1/admit", next.group, next.prior, next.revision, invitation, newcomer.id, newcomer.sign, newcomer.seal,
    ], binary(admit[2], 64)), 401);
    if (next.action === "replace") {
      if (admit[3] !== null) requireThat(equal(vector([admit[3]], next.epoch)[0].device, auth.device));
      requireThat(admit[3] === null, 409);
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
  requireThat(next.override === null && same(next.cutoff, []) && manifest === null);
  const newCapsule = rotating ? binary(nextCapsule) : null;
  if (newCapsule) await capsule(newCapsule, next.capsule);
  requireThat(rotating || lease === null && manifest === null && nextCapsule === null);
  const metadata = next.raw.length + 128 + committed.reduce((sum, item) => sum + item.box.length + 96, 0) +
    (newcomer ? 128 : 0) +
    (newCapsule ? newCapsule.length - group.capsule.byteLength : 0);
  return { next, rotating, newcomer, invitation, committed, leaseId, newCapsule, metadata };
}

export function commit(
  db: RelayStorage, group: GroupRow, target: Route, auth: Proof, recovering: boolean,
  input: Awaited<ReturnType<typeof proposal>>, generation: Bytes,
) {
  const { next, rotating, newcomer, invitation, committed, leaseId, newCapsule, metadata } = input;
  requireThat(matches(group.group_id, next.group) && equal(generation, next.generation));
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
  const replacing = next.action === "replace";

  if (newcomer) {
    requireThat(!db.device(newcomer.id), 409);
    if (recovering) {
      const provisional = db.provisional(group, auth.device);
      requireThat(provisional && equal(auth.device, newcomer.id) &&
        matches(provisional.sign, newcomer.sign) && matches(provisional.seal, newcomer.seal) && invitation === null, 403);
    } else if (replacing) {
      requireThat(invitation === null && removed.length === 1 && matches(removed[0].id, auth.device), 403);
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
  db.capacity(group, metadata, 0, rotating);
  if (!rotating) db.mutation(target, auth, 19, "ordinary", replacing);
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
  if (newcomer) {
    db.query("INSERT INTO writer VALUES (?, ?, ?)", revision, bind(newcomer.id), bind(next.hash.slice(0, 16)));
    if (replacing) db.replaceWriter(auth.device, newcomer.id);
  }
  if (rotating && newCapsule) {
    db.query("UPDATE sync_group SET base_hash=?, checkpoint=?, capsule=? WHERE slot=1",
      bind(next.base), bind(next.base), bind(newCapsule));
    db.query("DELETE FROM lease WHERE slot=1");
  }
  db.query(`UPDATE sync_group SET epoch = ?, revision = ?, roster_hash = ?, locator = ?, read_key = ?,
    recovery_read = ?, recovery_admit = ?, metadata = metadata + ? WHERE slot = 1`,
    epoch, revision, bind(next.hash), bind(next.locator), bind(next.read), bind(next.recoveryRead), bind(next.recoveryAdmit), metadata);
  return cbor([next.revision, next.hash]);
}
