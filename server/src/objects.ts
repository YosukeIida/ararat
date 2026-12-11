import {
  binary, chunkBytes, decode, encode, equal, hash, logBytes, requireThat, tuple, uint, validSignature,
  type Bytes, type Value,
} from "./wire";

export async function blob(raw: Bytes, key: Bytes, kind: "log" | "snapshot-chunk") {
  const [header, nonce, sealed, signature] = tuple(decode(raw), 4);
  const [version, type, group, epoch, device, coordinate, previous, revision, name, checkpoint, guard] = tuple(header, 11);
  requireThat(version === 1n && type === kind && (kind === "log" || guard === null));
  binary(group, 16);
  binary(device, 32);
  binary(name, 32);
  binary(nonce, 24);
  const ciphertext = binary(sealed);
  const cap = kind === "log" ? logBytes : chunkBytes;
  const padded = ciphertext.length - 16;
  requireThat(padded >= 1024 && padded <= cap && padded % 1024 === 0);
  const signed = [header, nonce, await hash(ciphertext)];
  requireThat(await validSignature(key, ["ararat-sync/v1/blob", ...signed], binary(signature, 64)), 401);
  return {
    group: binary(group), epoch: uint(epoch, 1n), device: binary(device), coordinate, previous,
    revision: uint(revision, 1n), name: binary(name), checkpoint, padded, guard: guard === null ? null : binary(guard, 16),
    proof: encode([...signed, signature]),
  };
}

export async function genesis(
  body: Bytes, scope: { origin: string; generation: Bytes; operator: Bytes },
) {
  const [entry, provision, manifest, chunk, capsule] = tuple(decode(body), 5);
  const [statement, signer, rosterSignature] = tuple(decode(binary(entry)), 3);
  const [version, group, generation, epoch, revision, prior, action, members, locator,
    epochKey, recoveryRead, recoveryAdmit, capsuleHash, boxes, base, admission, override] = tuple(statement, 17);
  requireThat(version === 1n && epoch === 1n && revision === 1n && prior === null && action === "create" &&
    equal(binary(generation, 16), scope.generation) && admission === null && override === null);
  const groupId = binary(group, 16);
  binary(locator, 32);
  const readKey = binary(epochKey, 32);
  binary(recoveryRead, 32);
  binary(recoveryAdmit, 32);
  const [deviceId, signPub, sealPub] = tuple(tuple(members, 1)[0], 3);
  binary(sealPub, 32);
  const device = binary(deviceId, 32);
  const signKey = binary(signPub, 32);
  requireThat(equal(device, await hash(signKey)));
  const [signerRole, signerId] = tuple(signer, 2);
  requireThat(signerRole === "device" && equal(binary(signerId, 32), device));
  tuple(boxes, 0);
  const [baseHash, cutoff] = tuple(base, 2);
  const manifestHash = binary(baseHash, 32);
  tuple(cutoff, 0);

  const entryHash = await hash(binary(entry));
  const [origin, stagedGeneration, stagedGroup, stagedRoster, operatorSignature] = tuple(provision, 5);
  requireThat(origin === scope.origin &&
    equal(binary(stagedGeneration, 16), scope.generation) &&
    equal(binary(stagedGroup, 16), groupId) && equal(binary(stagedRoster, 32), entryHash), 401);
  requireThat(await validSignature(scope.operator,
    ["ararat-sync/v1/provision", origin, stagedGeneration, stagedGroup, stagedRoster],
    binary(operatorSignature, 64)), 401);
  requireThat(await validSignature(signKey, ["ararat-sync/v1/roster", statement, signer], binary(rosterSignature, 64)), 401);

  const manifestBytes = binary(manifest);
  requireThat(equal(manifestHash, await hash(manifestBytes)));
  const [snapshot, snapshotSignature] = tuple(decode(manifestBytes), 2);
  const [snapshotVersion, snapshotGroup, snapshotEpoch, author, snapshotId, purpose,
    snapshotPrior, source, snapshotCut, length, index] = tuple(snapshot, 11);
  requireThat(snapshotVersion === 1n && purpose === "genesis" && snapshotEpoch === 1n &&
    snapshotPrior === null && source === null &&
    equal(binary(snapshotGroup, 16), groupId) && equal(binary(author, 32), device));
  requireThat(length === BigInt(encode([null, [], [0n, 0n, new Uint8Array(32)], []]).length));
  tuple(snapshotCut, 0);
  const [chunkIndex, chunkName, chunkHash] = tuple(tuple(index, 1)[0], 3);
  const inline = binary(chunk);
  requireThat(chunkIndex === 0n && equal(binary(chunkHash, 32), await hash(inline)));
  requireThat(await validSignature(signKey, ["ararat-sync/v1/snapshot", snapshot], binary(snapshotSignature, 64)), 401);
  const info = await blob(inline, signKey, "snapshot-chunk");
  const [chunkSnapshot, chunkCoordinate] = tuple(info.coordinate, 2);
  requireThat(info.epoch === 1n && info.revision === 1n && info.previous === null && info.checkpoint === null &&
    info.padded === 1024 && chunkCoordinate === 0n && equal(binary(chunkSnapshot, 16), binary(snapshotId, 16)) &&
    equal(info.group, groupId) && equal(info.device, device) && equal(info.name, binary(chunkName, 32)));

  const capsuleBytes = binary(capsule);
  requireThat(equal(binary(capsuleHash, 32), await hash(capsuleBytes)));
  const [capsuleNonce, capsuleSealed] = tuple(decode(capsuleBytes), 2);
  binary(capsuleNonce, 24);
  binary(capsuleSealed, 1040);
  return {
    groupId, device, signKey, readKey, entry: binary(entry), entryHash, provision: encode(provision),
    manifest: manifestBytes, manifestHash, chunkName: info.name, inline, capsule: capsuleBytes,
    locator: binary(locator), recoveryRead: binary(recoveryRead), recoveryAdmit: binary(recoveryAdmit),
    seal: binary(sealPub), snapshotId: binary(snapshotId, 16), padded: info.padded, chunkHash: binary(chunkHash, 32),
  };
}

export function values(value: Value, max: number): Value[] {
  requireThat(Array.isArray(value) && value.length <= max);
  return value;
}

export function same(a: Value, b: Value): boolean {
  return equal(encode(a), encode(b));
}

export function compare(a: Bytes, b: Bytes): number {
  for (let i = 0; i < a.length; ++i) {
    if (a[i] !== b[i]) return a[i] - b[i];
  }
  return 0;
}

export function vector(value: Value, epoch?: bigint) {
  let previous: Bytes | null = null;
  return values(value, 8).map(item => {
    const [e, d, s, digest] = tuple(item, 4);
    const entry = { epoch: uint(e, 1n), device: binary(d, 32), sequence: uint(s, 1n), chain: binary(digest, 32) };
    requireThat((epoch === undefined || epoch === entry.epoch) &&
      (!previous || compare(previous, entry.device) < 0));
    previous = entry.device;
    return entry;
  });
}

export async function roster(raw: Bytes) {
  const [statement, signer, signature] = tuple(decode(raw), 3);
  const [version, group, generation, epoch, revision, prior, action, members, locator,
    read, recoveryRead, recoveryAdmit, capsule, commitments, base, admission, override] = tuple(statement, 17);
  requireThat(version === 1n &&
    (action === "create" || action === "add" || action === "replace" || action === "rotate" || action === "recover-rotate"));
  const devices = await Promise.all(values(members, 8).map(async entry => {
    const [id, sign, seal] = tuple(entry, 3).map(value => binary(value, 32));
    requireThat(equal(id, await hash(sign)));
    return { id, sign, seal };
  }));
  requireThat(devices.length > 0 && devices.every((device, index) => index === 0 || compare(devices[index - 1].id, device.id) < 0));
  const [manifest, cutoff] = tuple(base, 2);
  vector(cutoff, uint(epoch, 1n) - 1n);
  const [role, signerId] = tuple(signer, 2);
  requireThat(role === "device" || role === "recovery");
  return {
    raw, hash: await hash(raw), group: binary(group, 16), generation: binary(generation, 16),
    epoch: uint(epoch, 1n), revision: uint(revision, 1n), prior: prior === null ? null : binary(prior, 32),
    action, devices, locator: binary(locator, 32), read: binary(read, 32), recoveryRead: binary(recoveryRead, 32),
    recoveryAdmit: binary(recoveryAdmit, 32), capsule: binary(capsule, 32), commitments: values(commitments, 8),
    base: binary(manifest, 32), cutoff, admission, override, role, signerId: binary(signerId, 32),
    verify: (key: Bytes) => validSignature(key, ["ararat-sync/v1/roster", statement, signer], binary(signature, 64)),
  };
}

export async function snapshot(raw: Bytes, key: Bytes) {
  const [statement, signature] = tuple(decode(raw), 2);
  const [version, group, epoch, author, id, purpose, prior, source, cutoff, length, index] = tuple(statement, 11);
  requireThat(version === 1n && (purpose === "periodic" || purpose === "rotation"));
  const snapshotEpoch = uint(epoch, 1n);
  vector(cutoff, purpose === "periodic" ? snapshotEpoch : snapshotEpoch - 1n);
  const plain = uint(length, 1n);
  const payload = BigInt(chunkBytes - 4);
  const entries = values(index, 900);
  requireThat(BigInt(entries.length) === (plain + payload - 1n) / payload);
  const chunks = entries.map((entry, ordinal) => {
    const [position, name, digest] = tuple(entry, 3);
    requireThat(position === BigInt(ordinal));
    const remaining = plain - BigInt(ordinal) * payload;
    const padded = remaining >= payload ? chunkBytes : Math.ceil((Number(remaining) + 4) / 1024) * 1024;
    return { name: binary(name, 32), digest: binary(digest, 32), padded };
  });
  requireThat(await validSignature(key, ["ararat-sync/v1/snapshot", statement], binary(signature, 64)), 401);
  return {
    raw, hash: await hash(raw), group: binary(group, 16), epoch: snapshotEpoch, author: binary(author, 32),
    id: binary(id, 16), purpose, prior: binary(prior, 32), source: binary(source, 32), cutoff, chunks,
  };
}

export async function capsule(raw: Bytes, digest: Bytes) {
  const [nonce, sealed] = tuple(decode(raw), 2);
  binary(nonce, 24);
  binary(sealed, 1040);
  requireThat(equal(digest, await hash(raw)));
}
