import {
  binary, chunkBytes, decode, encode, equal, hash, logBytes, requireThat, tuple, uint, validSignature,
  type Bytes,
} from "./wire";

export async function blob(raw: Bytes, key: Bytes, kind: "log" | "snapshot-chunk") {
  const [header, nonce, sealed, signature] = tuple(decode(raw), 4);
  const [version, type, group, epoch, device, coordinate, previous, revision, name, checkpoint, guard] = tuple(header, 11);
  requireThat(version === 1n && type === kind && guard === null);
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
    revision: uint(revision, 1n), name: binary(name), checkpoint, padded,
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
    locator: binary(locator),
  };
}
