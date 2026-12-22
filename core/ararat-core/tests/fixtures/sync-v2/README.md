# Sync v2 wire vectors

Run these commands from the repository root. Only the first command rewrites `vectors.json`. Review its diff before accepting a wire change.

```sh
(cd core && UPDATE_SYNC_V2=1 cargo test --release -p ararat-core --lib shared_vectors)
(cd core && cargo test --release -p ararat-core --lib shared_vectors)
(cd server && node_modules/.bin/vitest run test/state.test.ts test/state-rotation.test.ts)
```

Each JSON value is lowercase hex of one canonical CBOR value. The Rust test in `vectors.rs` fixes the synthetic signing seeds (32 bytes of 07 for the writer and 1f for the parent), epoch secret (32 bytes of 08), nonces (24 repetitions of 0e, 0f, 10 or 11) and Unix time (1800000000 seconds). Never use these inputs outside tests. Normal sealing draws a fresh nonce.

The synthetic parent at revision 4 carries the previous writer’s second commit and contains live tabs b and c. Revision 5 creates tab-a, deletes tab-b at base ordinal 0, updates the override for tab-c and restores tab-d from a tombstone carried into base ordinal 1 during rotation. The bitmap changes from 00 to c0. Only the restore changes an existing generation. All four writes have fresh versions. Deleting an existing tombstone preserves its generation and assigns a fresh version.

The separate two-leaf tree for tabs a and b exercises a nonempty sibling in `path`. The `absence` path for `absentId` (tab-b) verifies against the final tree root in `rootInput`.

The rotation vector uses the relay test signer (32 bytes of 2d) and stage ID (16 bytes of 11). The two roster hashes in `rotation_vectors` come from `started()` and `proposal(id)` in the relay tests. Compute `directoryDigest = digest("directory", rotationEntries)` from the new directory in ordinal order, excluding the base. Include this digest in `rotationIndex`, then compute `rotationBase = digest("index", rotationIndex)`. The signed manifest’s state root binds this base. The relay verifies the Rust signature at switch and stores `rotationLink` with the new manifest. The payload and old map chunks are synthetic bytes.

## Encoding

Signatures cover CBOR of [“ararat-sync/v2/DOMAIN”, value] with Ed25519. Hashes use SHA-256 of the same framing. A signed value is [value, signature]. Domains are case sensitive. IDs for deployments, groups, incarnations, operations, tickets, generations and versions have 16 bytes. Device IDs are SHA-256 of the signing public key. External IDs and digests have 32 bytes.

- Derive name and content keys with HKDF-SHA256, salt `ararat-sync/v2/epoch` and CBOR info [“name” or “content”, group, epoch]. HMAC-SHA256 of CBOR [family, internal ID] under the name key gives the external ID.
- The plaintext is [family, internal ID, body]. A deletion body is [generation, sorted causal dots]. Prefix the encoded payload with its four-byte big-endian length and pad with zeros to a multiple of 1024. XChaCha20-Poly1305 authenticates the encoded header. The item signature covers the ciphertext-domain digest of [header, nonce, sealed bytes]. The row digest includes the signature.
- The ticket embeds the signed slot request. The request must expire within 60 seconds of ticket issuance. The HLC may be at most 300 seconds ahead of that issuance time. Its expiry is the earlier of request expiry and issue time plus five seconds. The batch signs [ticket, HLC, observed floor, dependencies, reads, writes]. Sort both sets by raw ID. A read carries the prior descriptor or null and an optional [base digest, ordinal, entry hash]. Only writes to base entries set bits, most significant first. A descriptor carries generation, version, row digest and deletion flag. Hash [ID, descriptor] in the `entry` domain for both live and deleted base entries.
- The manifest signs [scope, revision, writer positions, state root, signed batch hash, previous signed manifest hash, signer]. Genesis uses the base digest and null parent. A proof pairs signed batch and signed manifest. The commit pairs that proof with rows in write order. The relay looks up each override by ID. Without an override it accepts absence or an unmasked base coordinate. It checks dependency sequences against committed writer receipts. Peers verify the base directory, causal history and resulting root independently.
- The receipt digest `requestDigest` hashes the exact encoded commit as a CBOR byte string in the `request` domain. Compare this with the stored receipt before checking expiry. The `transition` hash covers only the signed batch.
- A commit fits in 1 MiB. An encoded row reserves 4 KiB of that budget for metadata. Check the final encoded size even when each row fits. The read set has at most 2048 entries.
- Hash live leaves as [ID, generation, version, row digest]. Hash null in the empty domain at depth 256, then hash ordered child pairs up to depth zero. Paths list only nonempty siblings as [bit index, digest] in descending order, with bit zero the most significant. The root binds [tree root, base digest, bitmap hash].
