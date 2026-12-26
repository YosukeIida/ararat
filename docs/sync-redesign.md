# Current state and live sync

TASK-101 · Proposal for review · 2026-12-21 · [日本語](sync-redesign.ja.md)

Store the encrypted current workspace. Send change notifications separately. Keep signed proofs until each member acknowledges the change or has gone 30 days since the last catch-up recorded by the relay. A returning Mac verifies continuity from its Keychain pin. It installs the current state and discards unsent shared edits only if at least 30 days have passed since its last completed catch-up and its pin is below the collection floor. The recovery phrase opens the current state only.

This replaces the history path in [protocol §§1–9](sync-protocol.md) and [architecture §8](architecture.md#8-sync). Production had zero groups at the decision. Use a fresh protocol domain and deployment generation, reject old clients on all routes including bootstrap and locator, and build no migration or compatibility path. Keep TASK-098 from stage 1 onward (retain stage 0) and TASK-099 on hold. After acceptance fold these rules and test vectors into both editions of the protocol, update architecture §8 and retire this proposal as a normative source.

The old relay stopped on day 53 at the cumulative 100,000-log limit (TASK-077, 232.72 MB). Normal append checks the writer head and checkpoint. The 50% rejection and about 2.3 s rebuild in TASK-098 describe simultaneous sends in an experimental all-head check. Neither figure predicts the new path.

## 1. State and authority

Keep one SQLite Durable Object (DO) per deployment generation, including the locator. The DO orders requests and sees opaque keys. Rust owns meaning. Each Mac keeps a verified shared state, pending local intent and a derived workspace. Keep the existing scope, administration, OPAQUE pairing, recovery authority, request authentication, epoch read proof, deployment fence, independent pins and limits on clock skew. Assume honest active members. A malicious relay can deny service or isolate branches. A compromised member can sign bad state.

An item here groups one logical entity including existence and all fields, generations, raw causal maxima, dependencies, clocks and unknown versions. A standalone setting or independent record has its own key. Use canonical CBOR and domain-separated hashes and signatures throughout. Derive a separate name key per epoch via HKDF. Use the full HMAC over family and stable internal ID as the 32-byte external ID. Encrypt each replacement under the epoch content key with XChaCha20-Poly1305, fresh nonce, 1 KiB padding and no compression. Bind protocol, group, epoch, author, operation ID, external ID, generation and version in AAD. Sign the ciphertext digest including header and nonce. Recompute names after decryption. Never expose the internal ID or field names. The relay sees IPs, writers, timing, size buckets and which items change together. Generation and version survive rotation, so the relay can link items across epochs and track updates. Anyone with relay data and a removed Mac’s records can learn when previously known items changed or were deleted, but cannot read the changes or the names of items created after removal.

When replacing a restored copy older than the signed collection boundary, the Mac always verifies the signatures and chain from the boundary manifest to the head. If the independent pin is at or above the boundary, the chain must also pass through the pin’s hash. The range from the copy’s position to the boundary cannot be verified because its proofs have been collected. For that range the Mac checks only the boundary’s signature and that neither the copy nor the pin contradicts it. If collection advances while the Mac is fetching the proofs from the boundary and the relay returns 409, fetch the head, boundary and proofs again once and verify from the start. If the copy’s revision, unsent edit count, pin presence or need to discard then differs from what was approved, ask again without discarding anything.

Two kinds of copy cannot be replaced. Sync stops and the edits stay on the Mac. In either case, remove this Mac from another Mac, use the button on the screen to check again, then pair it. Its unsent edits are kept.

- A copy at or above the boundary made before a key rotation, when this Mac’s saved keys are from after the rotation. Without the old key the Mac cannot compare the copy with the rotated state.
- A copy made during a key rotation, before the Mac installed the keys it had received.

### Storage layout

A device incarnation is a registered writer identity. Replacement fences the old identity, making its writes invalid (§§3–4 of the protocol). A pin is the verified position kept independently in Keychain. A cut is the complete state at a given group revision. The signed manifest identifies that cut (§3).

The base is the encrypted snapshot installed at genesis or rotation. Its directory gives each item an ordinal. An override is a later row for that item. A leaf describes an item by external ID, generation, version and content digest. A tombstone is a non-live record of a deletion (§4).

| DO storage | Key | Value and lifetime |
|---|---|---|
| base(n,b) | Packed slot and chunk number | Immutable encrypted base or descriptor chunk until retirement and collection |
| item(e,k,v,b) | Epoch e and external ID k | Latest revision v and encrypted live row or tombstone b with signed version header. Index (e,v,k) |
| proof(v,b) | Group revision | Signed transition and manifest until collection |
| meta(n,b) | Fixed integer slots | Head, base pointer, bitmap, collection position and boundary manifest (the signed cut at that position) |
| Writer receipt in meta | Incarnation slot | Last committed sequence, operation ID, ticket ID, signed request digest and result |
| ACK in meta | Incarnation slot | Highest verified revision, hash, signature, latest signed report and accepted contact time and reset status |
| day_budget, range_budget, nonce | UTC day counters or request nonce | Write and bulk read budgets. Retain nonce rows for other authenticated mutations (§8), excluding slots, commits and sync ACKs. |
| Ticket in memory | Group | One expiring reservation (§2), no SQL row |

The base mask is a bitmap of superseded ordinals (12,500 bytes for 100,000 items). The base-only version is (base digest, ordinal, base entry digest). The base entry digest hashes the external ID and the descriptor including its deletion flag, in a domain separate from leaves, so it also covers tombstones carried into the base (§5). On first change check base identity, a bit equal to 0 and no override, then set that bit permanently for this base. The DO checks bounds and bit state. Peers verify the ordinal against the authenticated directory. New IDs have no ordinal.

Read unmasked base items and overlay the latest rows. Collecting a deleted override cannot reveal an old base value. The manifest binds the bitmap digest. Apply §4 to non-live entries before use.

## 2. Atomic changes across items

**Operation ID** is a random ID for a frozen unit of editing intent. Keep it across retries and rebuilds of that intent. Freeze a bundle before requesting a slot. Later edits wait for the next operation. Allow only one outstanding operation per incarnation.

An **attempt** is one ticket for that operation. Its unique random ticket ID identifies the attempt. Retransmission uses identical signed bytes and fresh HTTP authentication. A new ticket always needs a new signature.

The **writer sequence** counts committed operations per incarnation, starting at 1 without gaps. Every attempt proposes last committed sequence plus 1. Rejection stores no receipt and consumes no sequence or revision. Never advance to another operation until the outstanding result is known.

### From reservation to commit

| Step | Mac | DO |
|---|---|---|
| 1 | Persist intent and operation ID, catch up and prepare ciphertext. Sign the slot request with scope, incarnation, sequence, operation ID and expiry. | Authenticate, check current roster and sequence. Give rotation priority. Return an existing matching ticket without extension, or create a ticket for the next revision. Return `[ticket, precedingManifest, floor]` in either case. |
| 2 | Verify through that parent (§3). Reuse unrelated writes. If a dependency changed, release the ticket, merge and prepare another attempt. | Reserve only final publication, including roster changes. Return 409 with remaining seconds when busy. |
| 3 | Sign the batch, then its resulting manifest at the ticket revision. Persist the signed body in SQLite and its digest, ticket, operation ID, sequence and signature in device-local Keychain before sending. | Keep the reservation only in memory. The proposed revision is still uncommitted. |
| 4 | Submit the signed bytes. Reconcile the returned revision and digest before clearing the outbox. | Execute the transaction below. Send a hint only after commit. |

When applying a deletion or preparing a send, remove queued values such as the last selection time if their item is missing. Keep them if the same or an earlier queued operation creates or restores the item. Before requesting a slot, the sending Mac runs the receiver’s checks on the resulting state and each row’s clock. If a referenced item was deleted or changed profiles, apply the repairs in §5 and validate the result again.

When applying received state to the local view, also refresh the keys that left the queue and the items whose local parent differs from the committed one. A placement repaired only locally because of a pending edit then returns to the committed placement once that edit commits or is dropped.

Record Validation for a unit that still fails validation and Oversized for an indivisible unit that exceeds a limit. The sender reports the reason through send_status and continues receiving changes. Batch subsequent edits that do not depend on a held unit. Mark edits waiting on a held unit as Dependent. Exclude both from the send interval calculation. When collection removes the last held unit, schedule the remaining edits again. A contradictory writer position or a missing result row is a sync error.

The signed batch binds 3 groups of fields.

- Authority and time. Protocol, group, epoch, roster revision and hash, device, incarnation and HLC (§6 of the protocol).
- Identity. Writer sequence, operation ID and complete ticket including expiry, parent and proposed revision.
- Data. Observed dependencies, sorted read set and writes. The read set lists absence or generation and version for every target and required reference. Writes bind fresh versions, ciphertext digests, bitmap changes and deletions.

In a single synchronous transaction recheck current authorization and immutable signed bytes. First match the last SQL receipt by incarnation, sequence, operation ID and signed request digest. Return the stored result on an exact retry even after expiry. Reject any other use of a committed sequence or a gap. Allow a surviving writer to query its own receipt under current credentials after rotation.

For a new commit require the exact live ticket, DO time before expiry, authorized signatures, current epoch and roster, unfenced writer, verified collection position, valid preconditions, complete distinct writes, matching body digests and sufficient budget. Assign the reserved next group revision once. Stamp all rows and atomically update the bitmap, proof, head, receipt and counters. Release the ticket. Failure leaves shared state unchanged. There is no global root CAS.

### Failure handling

| Failure | DO storage and reply | Next Mac action |
|---|---|---|
| Slot reply lost | No SQL change. Same live ticket or a fresh reservation after loss. | Repeat the slot request. Sign only for the returned ticket. |
| Commit request lost | No receipt. Accept exact retry while live, otherwise reject it. | Resend unchanged. After definitive rejection reacquire with the same sequence and operation ID. |
| Commit reply lost before expiry | Durable receipt returns the original result. | Retry identical bytes and verify the receipt. |
| Commit reply lost after expiry | Receipt lookup precedes expiry and returns the same result. | Resolve before requesting another ticket. |
| Mac sleeps holding ticket | Receipt if committed, otherwise only a volatile ticket until loss or expiry. | On wake reconcile any sent attempt first, then reacquire if needed. |
| Older attempt arrives after rebuild | Reject wrong ticket or conflicting digest at committed sequence. No new receipt. | Continue with the current attempt only. |
| DO hibernates or restarts | SQL survives. Return a committed result or reject the lost ticket. | Silently reacquire after resolving uncertainty. |

The slot request writes no SQL nonce. Replaying it after commit fails the next-sequence check. Before commit the replay can at most reserve the same intent until the signed request expires. A replacement ticket has a new random ID. A lost ticket cannot authorize a commit and the SQL receipt and sequence prevent a second commit. If SQLite no longer matches Keychain, stop sending and use the restored-writer fence (§4 of the protocol).

Ordinary commits and sync ACKs also need no SQL nonce. Keep HTTP authentication, expiry checks and encryption nonces. Only the next writer sequence can commit. Concurrent copies of the signed request serialize in the DO. After the first commit, the receipt returns the same result without writes, and older sequences cannot commit again. A different attempt at an already committed sequence fails even if the DO lost its in-memory slot.

Propose a nonrenewable 5-second maximum, capped by request expiry. Retry a busy slot after the indicated delay with jitter within 48 requests per minute. Do not long-poll. The final sleep or quit flush waits at most 150 ms in total and leaves uncertain operations queued. One extra round trip and serialization ensure a signed final cut even if every Mac disconnects. Measure fairness and signing latency in §7.

The relay encodes contention as `[409, seconds]`. The Mac persists the retry time with 0–2 seconds of jitter and keeps the last 60 seconds of request times in SQLite. A commit with a stale collection floor returns `[409, null]`, as does a lost reservation. An old epoch can also return this reply before the relay checks the receipt. Keep the exact signed request until the Mac verifies the current chain. If the ticket failed, reserve again with the same operation ID and sequence. For a page, the same reply invalidates the staged cursor. Retry from the verified revision. If that also fails or the base identity differs, request a verified base transition. A change of roster scope also requires a verified membership transition, even within an epoch.

If the transition extends the saved attempt, verify that attempt and the signed transition, including the inherited writer positions. If the reply was lost, resend the exact bytes under current credentials to recover the receipt. Match the receipt against the request digest and revision, apply the saved rows with the old content key and remove the intent only after verification. If the transition extends the original pin directly, retain the unsent intent and renew its expiry in the new scope. Stop on a contradictory receipt.

## 3. Verification and delivery

Order live leaves by raw external ID. Use a sparse binary Merkle tree keyed by the 256 ID bits, most significant first. Hash canonical leaf descriptors, empty subtrees and ordered pairs of child hashes in distinct domains. Cache unchanged subtrees locally. Bind the live tree root, base identity and bitmap digest in the state root. The live tree has no deletion flag. A delete replaces the leaf with absence and binds the signed tombstone digest in the transition.

Each proof contains the old and new descriptors (including absence), bitmap changes, signed batch metadata without bodies and the signed manifest. Hash the batch before signing the manifest. The manifest binds protocol, group, epoch, roster revision and hash, group revision, writer positions and digests, state root, transition digest, previous signed manifest hash and signer. Genesis has an empty parent. Membership changes also advance the chain.

**Cost estimate.** At 100 bytes per leaf, hashing a flat list of 100,000 items across 57,600 revisions would process 576 GB. At an assumed 1 GB/s this alone takes 576 seconds, or 10 ms per publication. Use incremental roots from the start. For one changed ID per revision, 256 pairs of 32-byte hashes per path give about 944 MB of child hashes in total. The byte-rate model excludes short-message overhead, tree construction, signatures and I/O. Measure real time on a Mac before setting the final ticket duration.

**Continuity check**

1. Start from the deployment, group, roster, epoch, group revision, manifest hash, root and writer positions pinned in Keychain. If the local descriptor map is missing, obtain the full current map and the proofs back to the pin.
2. For a missing map, walk proofs backwards. Match each new descriptor and bitmap change before restoring the prior value. At a rotation use the signed maps in §5. Require the reconstructed map and bitmap to reproduce the pinned root.
3. Verify forward without gaps in group revisions or committed writer sequences. Check parents, authorization at each revision, signatures, observed dependencies, preconditions, exact changes and every resulting root. Reject rollback, omissions, unexplained additions and conflicting hashes. This checks signed continuity. The semantics of overwritten bodies still depend on honest authors.

A read lease briefly freezes publication to let a reader finish a consistent cut. Each group can acquire one 5-second read lease every 10 seconds, leaving writers 5 seconds after expiry to reserve a slot. An ACK is a signed acknowledgment of durable installation.

- Ask for head H. Fetch proofs in order and latest rows using `WHERE e=? AND (v,k)>(?,?) AND v<=? ORDER BY v,k LIMIT ?` with v the revision and k the ID. Stage pages separately, including ties across pages. Apply deletion from proofs. Check the final set against the reconstructed map, verify signatures, AEAD, padding, schema, references and clocks, then merge and repair. If row 105 moved to 120 while reading through 110, extend through 120 or restart at a new head. Never declare 110 complete with a missing body. Under sustained churn take a bounded read lease to finish. Count the lease once per fetch after a successful response. If the relay refuses it, retry after the indicated delay and jitter. Restart on base change. Reuse verified pages only when their digests still match.
- Keep the prior state and pending edits until a complete candidate is durable. Journal the candidate in SQLite, advance Keychain, then atomically activate the matching state and cursor. After a crash finish the matching journal or refetch through the pin. Never lower the pin. Sign an ACK over scope, incarnation, revision and manifest hash only after activation and reconciliation of older pending operations. A temporary page cursor cannot authorize writes or GC.
- A Hibernation WebSocket carries only a high-water hint. Coalesce duplicates. On launch, wake, reconnect, gaps and every five minutes fetch from the verified cursor over authenticated HTTP. A successful send or hint alone never completes sync. Persist retry time and staged progress across restarts. Respect UTC reset and per-minute limits even outside a normal cycle.

When a page crosses a membership change within the same epoch, verify and install the commits before the change first. Resume after checking the signed membership manifest. If a later commit has already replaced a required body, keep the pages staged. For each membership change, verify the preceding proofs under the roster in effect at that point, then verify the signature and link for the change. Install the final rows together once the proofs after the last change also verify.

Persist a local edit with its operation ID in the workspace transaction. Save the signed attempt before submission. On a successful round trip, reconcile its receipt and install changed frontiers and descriptors in one candidate. A normal commit updates the pin twice, once for the signed attempt and once for the confirmed state, regardless of the number of edits in the commit or items in the workspace. Keep the base directory until rotation. Bind the ordered digests of stored keys and values to the independent pin. If receipt reconciliation must wait, preserve the signed attempt for recovery.

For ordinary live replacements the encrypted plaintext is `[family, id, entries]`. Group dependent fields with their owner and order entries by wire key and dot. Each entry contains `[dot, clock, dependencies, operation]`, where a dot is `[epoch, device, incarnation, sequence]` and each dependency is `[device, incarnation, sequence]`. Preserve the complete frontier so a reader can skip overwritten bodies. For deletions keep the tombstone format in §4.

The durable ACK row acts as a receipt per incarnation. Authenticate the signer and check the signed revision and manifest hash against the verified chain. Atomically advance the position only to a higher valid revision. Return the stored position without writing for an identical ACK or an older valid position. If the same ACK carries a new valid contact report (§4), update only the report and time. Write any changes to the row atomically. Reject a conflicting hash at the same position. A replay cannot advance a writer sequence, clear a reset requirement or refresh the Mac’s local contact time.

After collection, a provisionally registered Mac can start reading without a cursor or an ACK. Send CBOR `["start"]` to `POST /v2/groups/{group}/epochs/{epoch}/page` with the v2 device signature and the current epoch read proof. In one transaction the relay returns `[head, [floor, boundaryManifest], base, bitmap]`. The head and boundaryManifest are the signed manifests at the tip and the collection floor. The base is the same 32-byte base digest used in page cursors. The bitmap is a CBOR byte string for the base at the same revision as head. It is empty for an empty base and has ⌈N / 8⌉ bytes for N entries. Ordinal 0 occupies the most significant bit of the first byte. Assign bits from most to least significant in each byte and set unused trailing bits to zero. A superseded entry keeps its bit set even after collection removes its tombstone and proof. The Mac recomputes the state root with this bitmap and compares it with the root in the signed head.

Every successful start returns this metadata and updates only the page budget. The relay returns 429 at the limit. Starting a read acquires no lease and leaves ACKs unchanged. Ordinary empty pages follow §6.

Send `POST /v2/groups/{group}/epochs/{epoch}/ack` with device and epoch authentication. The CBOR body is `[value, signature]`. Sign `["ararat-sync/v2/ack", value]` with `value = [scope, incarnation, revision, manifestHash, contactSeconds]`. Use the slot scope and Unix seconds. Reject reports more than 120 seconds ahead of receipt. A revision below the floor, beyond the head or without a matching manifest returns 409. Send CBOR null to read without updating. Both operations return `[row, [floor, boundaryManifest]]`. The row is null before the first ACK, then `[highestSignedAck, latestSignedReport, acceptedSeconds]`. Each signed field holds the complete envelope.

## 4. Collection and the returning Mac

Keep the deletion frontier (including generation and causal dots) in the encrypted tombstone row until collection. Bind its digest in the deletion proof. While present it participates in the read set and merge even though it contributes no live leaf. A later restore replaces that row only after checking its version. Reclaim by exact ID and deletion version so a concurrent restore survives. Discarding the tombstone leaves the signed live root unchanged. Check the writer's observed floor under the same transaction as admission. At expiry invalidate outstanding tickets from lagging writers before reclaiming anything.

The collection floor is the last revision whose proof may be discarded. Track the highest contiguous ACK per active incarnation. An ACK cannot pass an unresolved restore or older queued write unless it has been safely rebased and no longer needs the old evidence. A join installs a signed cut first. A replacement fences the predecessor and inherits its ACK position and unresolved work. Only signed removal drops a member from the roster.

A Mac that cancels pairing after admission but before installation remains on the roster. It counts toward both send pacing and the eight-device limit. Without a first ACK, the 30-day clock never starts. The collection floor cannot advance until the relay accepts the first ACK or a signed removal takes effect.

When an indivisible edit exceeds a limit or an edit fails preflight validation, the Mac may advance its ACK only after rebasing the entire queue, including dependent edits, on the latest verified state. Drop updates that lost to deletions and repair missing references under §5 before collection. Persist the rebased queue and the new ACK limit together. An unresolved restore of a tombstone, an uncertain commit or an active reservation still blocks advancement. The existing ACK rules continue to apply during daily budget and capacity waits.

For each incarnation, start the 30-day deadline for collection without its ACK at the accepted time in its ACK row. Advance the floor to the minimum ACK among those still within the deadline, or to the head if all have expired. Never lower the floor. Persist the floor and signed boundary manifest before bounded cleanup of proofs and tombstones. An alarm handles idle groups. Retain membership evidence, current sealed key deliveries (§5 of the protocol), writer fences, base mask and application data including permanent profile deletion markers and unknown live records.

The DO checks for collection within a minute of a commit or ACK update and schedules the next relevant expiry. A registered writer without an initial ACK holds the floor until its first report. Each alarm processes up to 32 proofs (1 MiB combined) and 32 tombstones. Check the epoch, ID, revision and complete deletion descriptor from the proof. Keep the proof until all its deletions have been checked. Resume after one second at a batch limit. If the ordinary budget runs out or proof deletion reaches 6,400 per UTC day, schedule the next alarm for midnight UTC. Store the UTC day and number of proofs deleted in `meta` slot 5 in the deletion transaction. Check this counter even when a commit or ACK brings the alarm forward. Start from zero on a new day.

Require a fresh random ID for creation. Never convert a stale put into a create. Restore before collection must observe all deletions and start a new generation. After collection an item may be recreated under the same ID when three conditions hold: the edit started with no local item, the verified state has neither a live item nor a tombstone above the collection floor, and the generation is freshly generated. Never turn an edit based on a committed value (rename, move, restore) into a creation. If its target was collected the deletion wins, with a notice for a restore. If the slot reply carries a newer collection floor, rebase the queue to it first. The relay treats a deletion row at or below the floor that awaits cleanup as absent and does not count it twice. Reject replay and writes based below the floor.

During pairing the sponsor queries the relay for the collection floor F. F is the higher of its own floor and the relay’s. It checks that F does not exceed its own ACK limit and that the relay’s boundary manifest is consistent with the verified chain. The encrypted pairing channel carries F and a digest of deletions after F. The joining Mac checks that the current floor does not exceed the sponsor’s pinned revision and verifies the deletions after F. A lower floor is ignored in favor of F.

The relay’s clock determines when the 30-day deadline expires, so the sponsor cannot independently verify that all required ACKs are in. If the relay falsely claims it can collect early, the joining Mac has no evidence of deletions at or below F. The signed manifest root still detects missing or altered live items.

The joining Mac also trusts the relay’s collection floor from F up to the start of its own pinned chain. It cannot check the boundary manifest’s hash in this range. It checks only that the manifest’s revision equals the floor and that the group and generation match its own. It ignores a floor below its own. It does not check the signature, because the signer may have left the roster since then and the keys in the local pin may not cover it. From the start of the chain onwards the hash must match.

If the relay reports a floor too early within this range, the joining Mac loses the evidence of deletions at or below that floor. It keeps checking tombstones after the new floor and keeps its own commit records.

A Mac rotating the keys leaves tombstones at or below its own collection floor out of the new base. A receiving Mac derives the rotation’s floor from the signed base, not from the floor the relay reports. The rotation’s floor is the highest revision among the tombstones held before the rotation that are missing from the new base. Accept the rotation only if every live item matches, every tombstone above that floor is present and none at or below it remains. Otherwise stop with a history conflict.

The floor a Mac uses never moves back while it verifies the chain. If the relay reports a lower one, ignore it and keep using the local floor for sending, ACKs, pairing and rotation checks. A relay that reports a floor ahead of the real one therefore cannot stop the rotating Mac or the others. Only the evidence of deletions at or below that floor is lost. Live items are still checked against the signed root, so deleted tabs do not return. The real floor catches up as every Mac’s ACK advances. Do not check the signature of a boundary before the start of the chain. The relay can present a genuine manifest from a position not yet collected, so the check would not prevent this. Only a Mac that matches the group’s current state again replaces its floor with the one the relay reports.

A receiving Mac treats a deletion missing from the new base as a received deletion. It discards an unsent restore with a notice and applies the usual deletion rules to open pages and browsing history. A Mac that an earlier version stopped at a rotation check verifies again from its saved position when Ararat starts or on Retry. It accepts only a history that begins with the proofs saved at the stop. If the check succeeds, it resumes with its unsent edits. If the required proofs have been collected, it asks before discarding local changes to match the group.

A Mac stopped by a real fork fetches the roster only on Retry or when Ararat starts. It saves a removal or replacement only when the signed roster confirms it. Otherwise it stays stopped and saves nothing. Once removed, it can sync again by pairing or by recovering with the phrase.

### A restore blocking an ACK

Keep verifying and pinning new revisions while a queued restore blocks the ACK. The first time this Mac observes both a pending restore and an ACK limit (ack_limit) below the verified revision, save the relay time from GET /v1/time. If the request fails, try again on the next sync. Keep one start time for this Mac’s sync state. Reports, retries, new operation IDs, additional restores, restarts and key rotations leave it unchanged. Clear it when the ACK limit catches up to the verified revision or when no restores remain pending. The next restore gets a new start time even if other edits are still queued. A daily quota pause alone is temporary.

Measure elapsed time from that saved time using the relay clock. Stop retrying the blocking restore after 23 days, or on the first contact thereafter. Resolve any uncertain commit via its receipt and invalidate any outstanding ticket before discarding. Discard all still-unsent restores blocking the ACK at that first deadline. Restores added during the delay may therefore have less than 23 days to retry. Persist a notice for each discarded restore. Discarding an empty edit or an expired restore does not by itself advance the ACK while other edits remain queued. If bundled, requeue the other edits under a new operation ID after resolving the old attempt. Never drop unrelated edits. At each sync and wake, estimate the relay time from the signing sample. When the estimate reaches the deadline, fetch GET /v1/time again and discard only if the response confirms expiry. A Mac that completes catch-up daily never undergoes a whole-workspace reset because an ACK stalled.

Before discarding a restore, read the tab name and saved URL from local state. Save them in a notice in the same transaction as the discard. Record the reason for the loss. Attribute a deletion to local expiry or Clear Archive only when the winning deletion matches the operation this Mac committed. Keep the notice only on this Mac across restarts until the user dismisses it. Include renames made after the restore. Use the name the user gave the tab. If none is available, use the saved page title or, failing that, the URL. Ignore empty names and names consisting only of whitespace. Read the latest saved image without loading sync rows, activating a pending installation or writing a pin. Reading notices need not wait for a network request.

In Settings › Sync, show the oldest lost tab notice in its own card beside the reset notification. Keep it available offline, when sync stops and during a device change. Use the following text.

- Remote deletion — “{title}” was deleted on another Mac before your change was sent.
- Local expiry, “Tab expired in Archive”. “{title}” expired in Archive on this Mac before your change was sent.
- Automatic reset, “Tab lost during sync”. “{title}” was lost during sync before this Mac could send your changes.
- Local Clear Archive — “{title}” was already being deleted from Archive when you restored it.
- Retry deadline — “{title}” couldn’t be restored. Ararat stopped trying to send restores from this Mac after 23 days.

“OK” dismisses only the displayed notice. For a valid HTTP or HTTPS URL with a host, also offer “Open in New Tab”. Only this button opens the saved URL. Create an ordinary tab with a fresh ID and dismiss the notice only after the tab has been saved and opened. Keep the notice on failure. With two or more notices, show “1 of {n}” and “Dismiss All”. Dismiss only the notices included in that count, without confirmation. Keep any later arrivals. After dismissal, show the next notice and the remaining count. “Discard and Match” produces only the reset notification and preserves existing restore notices.

After at least 30 days away, an automatic reset can remove a tab even after the relay has collected its deletion record. Before discarding the queue, identify unsent moves, restores from Archive, and creations. Include tabs inside affected folders and splits. Save one notice per missing live tab alongside the reset completion notice. Skip archived or locally deleted tabs, renames alone, empty URLs, and new tab pages. When preparing the reset, exclude tabs that the new workspace retains, including pages kept by the selection rules.

If the reset stops after Ararat saves the notices, a local edit can keep a tab visible when the reset resumes. The next sync can still delete the tab. Keep the notice with the title and URL saved before the interruption, even if the tab remains visible.

Stage the notices and the new workspace in the same SQLite journal entry. Restart completes that entry without appending the notices again. Only the local notice reason gains two values, `LocalExpiry` and `AutomaticReset`. Read existing reasons unchanged when opening an older database. No table migration or relay change is needed. Never include private windows.

Even with 500 notices, show one at a time starting with “1 of 500”. There is no list or option to open all tabs at once. “Dismiss All” also removes the titles and URLs of the dismissed notices.

On 2026-12-25, the release test `lost_move_notice_cost` alternated one and 500 missing tabs five times each. Median reset and save time rose from 1.05 ms to 10.63 ms (9.05 to 13.20 ms for 500). The first read for Settings, including the reset notice, took 0.32 ms and 1.17 ms respectively (0.48 to 1.26 ms for 500). These timings exclude network requests and SwiftUI layout.

In five release runs on 2026-12-25, `unsent_tab_notice_cost` verified 499 new tabs and one restored tab per reset. The median reset and save time was 8.43 ms (8.33 to 8.58 ms). The first read of all 501 notices, including the reset notification, took 0.48 ms (0.45 to 0.54 ms). These measurements exclude network requests and SwiftUI layout.

Use “Tab permanently deleted” for a restore lost to Clear Archive on this Mac. Use “Tab deleted on another Mac” for a remote deletion and “Restore not completed” for the 23-day retry deadline. Keep “Sync” for a completed reset. Always show the saved URL as selectable text. Truncate long URLs in the middle and provide the full URL in the tooltip and VoiceOver label. On click, choose an available regular window or open one. If opening fails with no spaces, show “Couldn’t open the tab. Create a space, then try again.” For other failures, show “Couldn’t open the tab. Try again.” Show errors from opening or dismissing in the notice card even while sync is paused.

### Spaces and routes removed after profile deletion

In Settings › Sync, show the local name of each removed Space and tell the user its tabs are in Archive. Identify each removed Air Traffic Control route by its match types and URL conditions. The first sync review separately names the deleted profile and explains how to continue setup.

When applying a sync change, compare the local workspace before and after the change. Save a notice only when a Space or route disappears and its profile has been deleted. This includes a removed route whose Little Window destination used that profile. Pending edits can delay removal until a later transaction. Save the notice in the transaction that removes the entry. Replaying the change finds no entry to remove.

Opening an existing workspace creates the empty local SQLite table `sync_profile_removals` if absent. Earlier removals have no saved names. Pending entries still produce notices when removed. Each row holds one message and an increasing ID. Keep the messages across restarts. **OK** deletes rows through the last displayed ID so later arrivals remain. These rows never enter shared records or reach the relay.

### Return after absence

On a periodic poll that sends an ACK, the Mac signs the contact time after verifying the head and installing the matching state and pin. This includes confirming an already current pin even when a restore blocks the ACK. Authentication alone and interrupted catch-up do not qualify. Send at most one report per poll with the piggybacked ACK, even if hints triggered several fetches. For a newer valid signed time, the DO records the earlier of that time and receipt time in the ACK row. Keep the signed report and accepted time per incarnation across rotations so replay cannot extend the deadline. Keep the member on the roster.

If the pin is at or above the collection floor, use the normal checks in §3 and keep unsent edits even after an absence of 30 days or more. If required proofs are missing, preserve edits, stop sync and show the message below to let the user choose. Measure absence only from the accepted time the Mac confirms in the report response or the ACK row read on a later poll. Until then keep the previous confirmed time. If the pin is below the floor, treat the intervening proofs as collected regardless of cleanup progress. Reset automatically only in this case and only after at least 30 days of absence. For a shorter absence, preserve edits, stop sync and show the message below to let the user choose. Treat this stop as a clock conflict. Persist the reset requirement before installation and block writes until installation completes.

Save a fresh TLS /time sample (worker.ts, protocol §6), wall time, boot ID and continuous clock with the pin on completion of initial setup, joining or reset, and on completed catch-up at each periodic poll that sends an ACK. Save it even if the ACK fails. Other fetches leave this evidence unchanged. With five-minute polls the saved time can precede the last completed catch-up by up to five minutes, so the Mac may reach the 30-day threshold that much earlier. Fetch the relay time again before deciding whether to reset.

Check the duration of absence only when the pin is below the collection floor. For this decision require both relay and local elapsed intervals to support the absence. On the same boot check elapsed time including sleep against the wall clock. If the Mac rebooted during the absence, preserve edits, stop sync and wait for the user’s choice. Keep the confirmed samples alongside any pending samples. If the latest installation was less than 30 days ago and its report is unconfirmed, it contradicts the claimed absence. On conflict or uncertainty preserve edits, stop sync and show the message below to let the user choose. Persist this stop across retries so waiting alone cannot authorize discard. A relay error or relay time alone never authorizes discard.

When sync stops because of a clock conflict or missing proofs, show the heading, the applicable reason, the message for the number n of unsent local edits and the button in Settings › Sync. The button opens a confirmation dialog.

| Element or condition | Text |
| --- | --- |
| Heading | Sync stopped on this Mac |
| Clock conflict | Ararat can’t confirm when this Mac last synced. |
| Missing proofs | Ararat can’t verify the changes made while this Mac was away. |
| n = 0 | To continue, match your other Macs. |
| n = 1 | This Mac has 1 local edit that hasn’t been sent. To continue, discard it and match your other Macs. |
| n ≥ 2 | This Mac has n local edits that haven’t been sent. To continue, discard them and match your other Macs. |
| Button | Match Other Macs… |
| Confirmation title, n = 0 | Match your other Macs? |
| Confirmation title, n = 1 | Discard 1 local edit and match your other Macs? |
| Confirmation title, n ≥ 2 | Discard n local edits and match your other Macs? |
| Confirmation body, n ≥ 1 | This Mac will be updated to match your other Macs. The discarded edits can’t be recovered. |
| Confirm, n = 0 | Match |
| Confirm, n ≥ 1 | Discard and Match |
| Cancel | Cancel |

Ask once to replace the restored Mac and reset its state only when the copy predates the verified signed collection boundary. A 409 or network failure alone does not qualify. Normal replacement preserves edits at or above the boundary. Show “This copy will keep its unsent edits. If you still use the original Mac, it will stop syncing until you pair it again.” Never reset a copy automatically, even after 30 days away. Keep the restored copy heading and show both device IDs in their usual places. Use only reads before confirmation. Cancel changes nothing. Ask again if the unsent edit count, copy revision or roster changes.

Keep a SQLite backup before replacement. Reject rollback or divergence from any independent pin. §1 defines how much of the history chain is verified. After admission, resume the same operation ID on restart. Discard unsent edits in the transaction that installs the current state and pin. Preserve local-only data and show the usual reset completion notice.

If the connection drops after the relay accepts the replacement, keep offering Resume Replacement while the verified roster lists the approved new device as this Mac’s successor. Resuming sends no second replacement request and does not use the daily allowance. If that device was itself replaced or removed, stop and ask the owner to pair this Mac again from another Mac. Keep its unsent edits. When recording such a later change, accept only a verified roster that extends the saved one.

If the owner restores the same backup again after a replacement, the database names an earlier identity than the saved keys. Follow the signed roster from the database identity to the identity of the saved keys. Offer the replacement review only when every step is a self-replacement, the pin and the saved keys name the same identity, that identity is still a member, and the verified history contains the pin. The new identity then replaces the current one, so the number of devices stays the same. Never resume as the current identity without confirmation. A later pairing or recovery is not a replacement and does not qualify.

At or above the collection boundary, keep the unsent edits. Below it, use the same match and confirmation as for the first restore. The dialog shows how many unsent edits the match discards, and “Cancel” changes nothing. For a copy below the boundary, including on the first restore, that count leaves out edits that change only when a tab was last used. The match replaces those times with the group’s. If a condition fails, stop, keep the edits and offer to pair again. If the group changed during the check, the request failed, or this Mac couldn’t read its own storage, keep the review available and try again. If the relay’s history lacks the pin, show the uncovered history message and do not offer pairing until another Mac removes this one. If the pin belongs to an identity outside the chain, stop without offering pairing.

If the approved identity was removed before installation, a retry on the same or a newly restored copy reports the removal, keeps the edits and offers pairing.

| Location | Text |
|---|---|
| Reason | This copy of your data is too old to catch up with the sync group. |
| n = 0 | To sync again, match this Mac to the sync group. |
| n = 1 | It has 1 local edit that hasn’t been sent. To sync again, discard it and match this Mac to the sync group. |
| n ≥ 2 | It has n local edits that haven’t been sent. To sync again, discard them and match this Mac to the sync group. |
| Button | Match Sync Group… |
| Confirmation title, n = 0 | Match this Mac to the sync group? |
| Confirmation title, n = 1 | Discard 1 local edit and match the sync group? |
| Confirmation title, n ≥ 2 | Discard n local edits and match the sync group? |
| Confirmation body | This Mac will show the group’s current spaces and tabs, and will replace its earlier entry in Devices. |
| Add for n ≥ 1 | The discarded edits can’t be recovered. |
| Add if the independent pin is missing | This Mac’s own record of its last sync is missing, so Ararat can’t tell whether the sync server is hiding newer changes. |
| Confirm, n = 0 / n ≥ 1 | Match / Discard and Match |
| Cancel | Cancel |

Only “Match” or “Discard and Match” in the dialog triggers the reset and notification below. As after expiry, trust the latest signed state for this one reset only. “Cancel” changes nothing. Accept confirmation only if the stop reason, unsent edit count from `pending()` and review generation still match those captured when the dialog opened. Use the pin generation for the review. Preserve the review generation across saves that only dismiss a match or lost restore notice. If the review has changed, keep the edits and refresh the review.

For additions within one epoch, verify the signed chain from the pinned roster revision and hash to the latest roster. Check that this Mac retains its incarnation. Derive each new incarnation from the first 16 bytes of the hash of its admission entry. Verify the boundary manifest under the roster at that revision and check the head scope and signer against the latest roster. Verifying membership alone never authorizes discard. If the epoch changed or any incarnation was replaced while this Mac was away, follow the usual catch-up procedure while proofs remain available. If proofs are missing despite a retained boundary, ask for confirmation with the missing proofs reason. If the signed collection boundary passed the pin, apply the absence checks above. A confirmation from before rotation does not authorize discarding edits after rotation. Check the signed roster, collection boundary, reason, pending count and review generation again. Cancel keeps the edits.

Reject a conflicting membership head and discard its staged pages. Keep the pin and local edits. Fetch fresh pages at the next scheduled receive without user action. Report network, authentication and signature failures separately.

For a reset, verify the signed membership chain, removal evidence, sealed key delivery, active signer, full latest manifest, chunks, overrides and root. Reject any state older than or conflicting with the known pin. For this one reset only, trust the signed state without the intervening change proofs. Stage first, then replace shared state, discard unsent shared edits and outstanding old attempts, fence the old writer session and pin the reset cut before enabling writes. Preserve local-only data. Persist the notification with the reset so a crash cannot hide it. Show “This Mac could no longer verify all changes since it last finished syncing. This Mac has been updated to match your other Macs.” If applicable also show “Unsent edits on this Mac were discarded.” No new pairing. Subsequent writes sign the reset manifest as ancestor and resume normal checks.

**Fork check.** A pins 120, B last knew 70. A relay shows returning B a valid stale 90. On an honest DO a write based on 90 cannot get a slot on that branch. If an isolated relay accepts B’s 91, A rejects 91 as rollback. If the relay extends that fork to 121, the predecessor at 120 must match A’s exact hash. Replaying B’s signed bytes on A’s branch changes the ticket, parent or position. Even an unrelated item fails verification. Two conflicting signed successors of 90 show a fork only with evidence of acceptance on both branches. A signature from an abandoned attempt alone is insufficient. An older prefix alone shows staleness. A missing link only proves failure to verify. If A never sees B’s branch, or both lose independent evidence and trust the same stale cut, detection is impossible. A signature alone cannot establish global freshness.

On rollback or fork stop both sending and applying changes. Preserve the pin, last verified workspace, outbox, signed conflicting manifests, relevant proofs and roster locally. Show “Sync stopped because the history conflicts with this Mac. Edits are saved here.” Compare independently with another Mac before recovery. Never auto-reset on this error.

## 5. Merge and rotation

Preserve [§§6–7](sync-protocol.md#6-merge-rules) in Rust. The transport revision gives no edit priority. Preserve causal intent separately from the publication parent. Merge per wire key, retain causal maxima, choose existence and generation before dependent fields, let explicit delete win concurrent edits and require restore to observe all deletes. Use (millis, counter, device, sequence) for concurrent values, retain the raw maximum last_selected in the winning generation, and preserve unknown versions. Rebase unsigned intent using existing reorder and clock rules. Never restamp signed operations.

Replace merge.rs State.batches, heads, checkpoint fields and replay via at(heads()) with a persisted map from Key to the frontier of Entry values. A frontier holds causal maxima plus the retained activity maximum. Feed this map to selected, winner and fields::rows, then repair the derived workspace. Keep the verified high-water clock separately.

A Dot identifies an operation by epoch, device incarnation and committed writer sequence. Dependencies store the greatest observed sequence per incarnation in that epoch. Entry::observed_by compares the corresponding component with the dot sequence using ≥. Only a verified rotation establishes coverage of the prior epoch. Preserve original dots on carryover and revalidate pending intent against the new base. Never infer observation from the ticket revision.

Check each dependency against the last committed sequence for that writer incarnation at the parent. Keep the last position of each removed or replaced incarnation in the signed manifest until the next epoch starts. The relay retains the corresponding writer row and receipt for the same period and returns the committed sequence. At rotation, drop those positions, rows and receipts and keep the positions of surviving writers. An incarnation is unknown only if it appears in neither the roster nor the manifest. Reject unknown incarnations and sequences above the last committed sequence. A writer with no position has committed zero batches. For sequences at or above the pinned position, also match the hash against the pin or the verified chain. For older sequences, check only the upper bound, with one exception. Each Mac keeps the hashes of its own commits in its local database until the collection floor covers them. Compare dependencies on those commits with the retained hashes even if they predate the pin. On a mismatch, stop for a fork under §4 without an automatic reset.

Keeping the positions in the manifest gives a newly paired Mac the same bounds as a Mac that verified the roster changes. It preserves observations used to detect conflicts without requiring a separate trusted history at pairing or recovery. A writer can reuse an edit after unrelated commits advance the parent. Requiring dependencies to equal the parent would force writers to rebuild those edits and compete for the same head. Keeping every writer’s history in Keychain would make the pin grow with the number of commits. Retaining each Mac’s own hashes lets that Mac detect a false account of its history shown to another writer without increasing the size of the pin.

Follow protocol §§6–7 for Today destinations and automatic archive. A snapshot shows the recorded placement even when the archive interval has elapsed.

- Keep membership, owner and archive state together in item_place. Move descendants changing profiles atomically. Repair a concurrent new child using the full eligible path. Break folder cycles by move HLC and ID. Try a valid previous parent, source Today, eligible Today in the same profile, then Archive. If a concurrent Space deletion removes the destination, keep the new or moved subtree in the same profile’s Archive before considering any Today fallback. If the same send queue recreates the Space and it exists locally, keep its items in place even when the Space and its items ship in separate commits. Check the destination of a restore after applying its edit to the shared row. If a concurrent Space deletion removes that destination, keep the item in Archive with its original display time and no retention deadline. Before deleting a folder or split, the sending Mac rechecks which parents it will delete and finds their surviving live children in the latest shared rows. It places each child in its source Today, then the first eligible Today in the same profile, falling back to Archive. A folder or split keeps its subtree. A Mac sending a move or pane addition after the deletion uses the same placement rule. If an unsent edit chose the deleted folder or split as its parent, apply that placement rule as soon as the deletion arrives, preserving the open state and selection of a tab that returns to Today. Send the child placements and parent deletion in one commit when they fit. Otherwise send the placements first and delete the parent last, so unsent children retain their parent across an interruption. When a received live row has no parent row and no Space owns that root, as can happen with an older Preview writer, show the item and its descendants in the same profile’s Archive. This display repair produces no outgoing edit. Keep deleted-profile rescue and binding rules. Derive inherited archive after tree repair and before split collapse. Repair writes no synthetic edits.
- If a new, unsent tab belongs to a split that another Mac archived directly or as part of an enclosing split, move the tab to Today. Record the move as an ordinary edit in the transaction that saves the received changes. If this Mac has pending edits to the split, compare the archive state of the split before the first edit and after the last. If they differ, keep the pane in the split. If the Space was deleted, keep the pane in Archive.
- If a move out of a folder is held, wait for the move before sending the change that archives that folder or any enclosing folder. Continue sending unrelated edits.
- Order equal fractional keys by ID. When key_between lacks a strict interval, check both bounds, reassign the affected run and insert. Split a run only when it exceeds a limit, as described in §6. Hold an indivisible move that exceeds a limit and show the reason.
- Freeze the confirmed Clear Archive IDs. Exclude tabs still in Today. Recheck eligibility before each bounded batch, preserving renewals, restores and later additions. Persist progress and operation IDs. Resume after conflict, crash or quota reset.
- When sync is active, Delete on an Archive row queues only that row and its split panes for Clear Archive. Hide them immediately, including after a restart. If another Mac has already restored the tab, keep it when the restore arrives before deletion. Closing and discarding a tab is a separate action. If a tab in the row is too large to send, Delete removes the row immediately and can delete a tab restored on another Mac before this Mac receives that restore.
- When a local edit takes an item out of Archive, record its ID in the same transaction. Exclude it from earlier unsigned Clear Archive requests, including children restored with a folder or split. Archiving it again requires a new confirmation to delete it. Import edits after reserving a slot, before signing and saving the request. Retry a signed request unchanged. If it is rejected, apply restores before signing again. If this Mac’s accepted deletion removes a restored tab, save a notice even if the user archived it again.

For removal, phrase change and recovery rotation keep the existing exclusion closure, explicit review, self-removal prohibition and surviving sponsor rules. Verify before freezing, reserve the day and bytes, then freeze roster and final head by lease and verify the final delta. Generate independent epoch and recovery secrets. Canonically serialize all current live state including causal metadata. Re-encrypt in new names and chunks. Persist stage ID, signed index, encrypted bytes and progress before upload. Resume identical chunks, check contiguous indices, lengths and hashes, and review again after a lost freeze. If Ararat quit while the change was in progress, read its state again after each sync until one completes with the relay. Later syncs do not read it again.

Include every uncollected tombstone as a non-live base entry in the same chunks. Preserve its original deletion revision, time when known, causal frontier, generation and version, and authenticate its new ID and ordinal in the signed base. No per-item SQL insert is required. The empty override namespace therefore loses no deletions. Once its deletion revision is at or below the floor, never use a base tombstone for display, merging or as grounds for a restore. Read it only as a precondition that gives the base coordinate when the same ID is recreated. Physical ciphertext remains until base retirement. Verifiers accept such a read only if all of the following hold.

- The tombstone’s deletion revision is at or below the batch’s collection floor.
- The base identity, ordinal and base entry digest match the signed directory, and the mask bit is 0.
- The same batch writes a live item of a different generation to that ID.

Above the floor, the restore rules in §4 apply. The next rotation does not carry collected tombstones.

Group revisions, ACK positions, collection floor, writer sequences, receipts, reset status and fences continue across rotation. Installing a key alone never acknowledges data. If A deletes X and B queues a restore before C is removed, B withholds the ACK covering X, verifies the rotation and retries against the carried tombstone using its new base coordinate. A concurrent stale edit still loses. If the restore cannot be sent, apply §4’s rule for that restore. Automatically reset the whole shared state only when both the absence and pin conditions in §4 hold.

The rotation proof signs both old and new manifest hashes via a separate signed link between epochs, with old final root, new base root, roster transition and digest of the chunk index. The new manifest names the old parent. Keep the old final descriptor map and bitmap with this link until the normal proof floor passes it, packed into chunks if needed. Verify the old chain through that root and the authorized change of keys, then reconstruct the new map from the new base and verify its root. Keep the current base descriptor map with its payload even after proof collection. Once superseded, retain that map until the floor reaches the proof that introduced it. The rotator attests to unchanged plaintext across re-encryption. New members need no old content key.

Peers with both states compare the canonical plaintext. For a deletion with unknown time after joining or resetting, use time zero and no dependencies. Reject zero time with dependencies. Only if either side uses the unknown form, skip that row’s time and dependencies. Always compare dot, generation, version and deletion revision. Require exact equality for live rows and deletions with known times on both sides.

The signed index authenticates the highest HLC known to the rotating Mac. It may fall short of the actual maximum and differ from the local value, but must cover every base entry’s clock. After installation advance local edits from the greater of the local and base values. For incoming edits use only the signed base value if enforcing a clock lower bound.

In a single transaction recheck lease, roster, head, reservation and complete index. Switch base pointer, empty overlay namespace, manifest, roster, capsule, locator, verifiers and sealed key deliveries to surviving devices. Reauthorize sockets before any further hint. Reject old credentials, invitations and writes. Verify the committed result before showing the new phrase. Old ciphertext can remain decryptable with an old capsule. Retire unreachable rows incrementally outside the switch. If the current state is corrupt, stop at the last verified local copy and recover from a peer or independently supplied backup with explicit preview. There is no arbitrary historical cut or phrase-only repair of a corrupt tail.

### Relay requests for rotation

Register with POST /v2/groups and [genesisBytes, signedManifest]. The relay checks the original genesis envelope, assigns the first 16 bytes of the roster hash as the writer incarnation and sets the boundary to [1, signedManifest]. A replacement inherits the old ACK and starts with no receipt. Pack the retired writer identities and receipts in meta slot −2 for dependency checks. Clear that slot at the epoch change so the switch cost is bounded by the active roster.

The following POST paths are relative to /v2/groups/{group}. Sign the device request in the v2 domain. Recovery candidates also supply the recovery admission proof. The roster, admissions and handoff commitments retain their existing encodings.

| Path | CBOR body | Result |
|---|---|---|
| freeze | [rosterHash, headHash, reservedPayloadBytes] | [stageID, expiry, head] with a 30-minute lease |
| renew | [stageID] | [expiry, nextChunkNumber] |
| upload | [stageID, number, bytes] | [digest("chunk", bytes)] for a contiguous or identical repeated chunk |
| abort | [stageID] | null |
| switch | [rosterBytes, handoffs, stageID, index, capsuleBytes, manifest, linkSignature] | [rosterRevision, rosterHash] |
| epochs/{epoch}/base | [stageID or null for current base, number] | [index, bytes] under the epoch read proof and page budget |

The index is [stageID, itemCount, directoryDigest, dataChunks, oldMapChunks, dependencies, entries]. List data, old map and new map in that order. Each entry is [number, length, chunkDigest], numbered from zero.

Encode three independent canonical CBOR values. Split each into consecutive 262,140-byte chunks, shortening only its last chunk. Never pack two values into one chunk. Use at most 900 body chunks and 49 per map. Check the reservation, numbering, lengths and digest("chunk", bytes) before upload. Set dependencies to the final old manifest’s positions.

1. The body is `[sealedHighWaterClock, sealedRows]`. Use one row per new directory ordinal. Encrypt the verified high-water HLC with CBOR null as associated data. Each row encrypts the complete array of §3 frontier entries, including unknown fields and deletion clocks, in ascending (kind, schema, internal ID, dot) order. Use CBOR `[newExternalID, generation, version, deletionRevisionOrNull]` as associated data. Keep generation and version. Recompute the external ID with the new epoch name key and the row digest as `digest("row", sealedRow)`.
2. The old map is `[liveEntries, oldBitmap]`. Sort `[oldExternalID, descriptor]` pairs by raw old ID. Use the bitmap from the final old root.
3. The new map is exactly `directoryEntries`, sorted by raw new ID. Omit deletions at or below the floor. A set bit without an override means a collected deletion. Carry only the current version after recreation.

For each sealed value use `[nonce, ciphertextWithTag]`. Derive a 32-byte key by HKDF-SHA256 from the new epoch secret with salt `ararat-sync/v2/epoch` and CBOR info `["base", group, newEpoch]`. Prefix the CBOR plaintext with its four-byte big-endian length, zero-pad to a multiple of 1,024 bytes and use XChaCha20-Poly1305 with a fresh random 24-byte nonce. The signed index authenticates the order and bytes of all three values.

Let `directoryEntries` be the new directory in ordinal order. Each element is [external ID, descriptor, deletion revision or null for a live item]. Compute `directoryDigest = digest("directory", directoryEntries)` without including `base`. The roster base is digest("index", index) with an empty cutoff. Sign [oldManifestHash, newManifestHash, oldRoot, newRoot, rosterHash, base, directoryDigest] in the v2 rotation domain. Store [["rotation", link, linkSignature, index, oldBitmap], manifest] as the proof. For membership without rotation use the same seven fields with null stage, index, capsule and link signature. If a membership response is lost without rotation, fetch the roster via bootstrap and verify that the signed entry at the proposed revision matches the submitted entry. Retry a lost switch response with the identical body and a fresh device request, omitting the recovery proof after admission. A new lease requires a new review.

### Archive retention (TASK-104)

The deletion deadline for each newly archived tab is 365 × 24 hours after the start defined below. The owner’s consent covers only new entries while sync is enabled. Never backfill a start time for tabs already in Archive, including those imported or present at first sync. The existing archived_at comes from the originating Mac and remains for display.

When a user action or the periodic task records a move to Archive, store the relay UTC start in the encrypted placement with the archive operation. Use the same clock correction as for activity in protocol §§6–7, including the first sample after reboot if necessary. Panes newly archived with a split use its start. Preserve independent entries and their exemptions. When deleting a folder detaches a tab or split that inherited its archive state, record the deletion time as its archive time. Start retention then only if the nearest archived ancestor had a retention start. Otherwise, keep the exemption. Keep the original times for items already archived in their own right.

Until a move is recorded, exclude the tab from deadlines, the seven-day count and expiry deletions. If two Macs archive the same tab, count 365 days from the move that wins the merge. A later move recorded by a Mac returning after a long absence can delay deletion.

Repair and settings changes alone never start retention. For an item displayed in Archive because its parent disappeared, use the shared archive time, or the winning placement clock in milliseconds when the row has no archive time. Restoring a tab ends that archive interval. A tab recreated after collection inherits no start time. Archiving it again starts a new interval. Preserve the start or exemption across settings changes, edits, retries and rotation.

When splitting pending edits or rebasing held edits, carry forward each item's local body from before the retention start was recorded. If a later edit or Clear Archive expects that body, update its precondition to include the retention start.

The journal writes rows only for new operation IDs. Assign a new ID before saving any change to a row, including a Clear Archive precondition updated during rebase. The journal stores queue order and the first operation's expiry separately.

On Macs with sync enabled, show the following English text. With sync off, omit all three notices and perform no expiry deletions.

- In Settings › Sync show “Archived tabs”, “Kept for 1 year” and “Tabs you archive from now on are removed from all your Macs after 1 year. Tabs already in Archive are kept.”
- Every syncing Mac computes the same deadline from the shared start plus 365 days. Each Mac may use its own clock to show a banner above the Archive list starting seven days before that deadline. Include overdue tabs still waiting because of a limit. Use “n tabs will be removed from Archive within 7 days. Restore a tab to keep it.” For one tab use “1 tab will be removed from Archive within 7 days. Restore a tab to keep it.” Use this text for the current profile. For all other profiles combined, including profiles without a space, use “1 tab in another profile will be removed from Archive within 7 days. Open or create a space in that profile to restore it.” or “n tabs in other profiles will be removed from Archive within 7 days. Open or create a space in those profiles to restore them.” Show the current profile first and the other profiles on a separate line in the same banner. Omit each zero count.
- On the next opening of Archive after verified removal, show “n tabs archived more than a year ago were removed.” once per Mac. For one tab use “1 tab archived more than a year ago was removed.” Count distinct removals since the previous notice. Hide zero counts. Each Mac counts only removals in expiry batches it verifies. If a reset skips batches while catching up after an absence, omit those removals. After displaying the notice, subtract only the displayed count. Keep removals received during display for the next notice.

If a deletion arrives while a restore from Archive is still unsent, the deletion wins. A restore combined with its own unsent archive is still a restore. Apply the same rule when Clear Archive or expiry on another Mac deletes a tab before its move is sent, even if the move only changed folders within the same Space. Include held moves and moves of entire folders. Read the destination, title and URL from local state before applying the deletion. The receiving Mac saves one notice per lost tab under §4 in the same transaction that applies the deletion. Show each notice in Settings › Sync as specified in §4, without attributing the deletion to expiry or Clear Archive. Only a verified expiry batch also increments the removal count. Omit the notice if the restore or move already committed, only a rename was lost, the destination Space was also deleted, or the user deleted the tab locally. For a restored split or folder, count only the lost tabs inside it.

Any authorized Mac can send a signed expiry batch after catching up. Changing senders leaves the deadline unchanged. If all Macs are offline, deletion waits until one can send. Suspend expiry during a reset, a fork or a pause after a device change. Before each batch verify the parent and fetch relay UTC from /time even if the signing sample is still valid. Skip entries without a fresh sample, outside the agreed scope, restored, renewed, selected or no longer due. Include the relevant path and placement versions in the read set. Recheck changed dependencies before retrying. Delete only eligible tabs, never an entire container by association.

Include the latest start among the target tabs in the signed batch header so the DO can check all deadlines without reading encrypted placements. The DO accepts tombstones under §2 only if that start plus 365 days is at or before its own UTC time. Reconcile uncertain outcomes first. A competing Mac skips IDs already deleted or collected. Each Mac removes the tabs on verified installation. The recovery phrase cannot bring them back. Collect tombstones only through the §4 floor with the exact deletion version. The separate limit of 6,400 proofs per UTC day still applies.

Charge expiry and subsequent collection to the 50,000 ordinary writes in §6. Leave protected writes and unallocated headroom untouched. Limit the group to 1,024 newly tombstoned tabs per UTC day in expiry batches of at most 128. The daily limit of 1,024 is a ceiling. If fewer slots remain than the batch requires, the entire batch waits until the next day. On acceptance the DO atomically adds distinct deletions to meta at n=-3 and writes to day_budget.

Exclude expiry from both queued and sealed edit counts and from the number of tabs and folders left to send. Deduct the writes from the ordinary budget and leave the time of the last edit send unchanged. Send all sendable edits first, including the remaining ranges of an order key reassignment. Send expiry batches when no sendable edits remain, even if held edits and their dependents remain queued. Preserve the edit send interval and the displayed wait status. If the references for a batch of 128 tabs exceed 2,048 in total, defer the entire batch. Skip tabs whose pending restore or new archive changes the start. After deletion, retry any held folder profile change that now fits.

Before sending an expiry batch, compute the remaining ordinary writes R as in the send interval calculation in §6. Fetch the relay limits if they are unavailable locally. If the fetch fails, skip expiry until the next periodic check. If sending the batch would leave fewer than 5,000 writes, keep the batch size unchanged and save the next 00:00 UTC as the retry time for expiry alone. Continue ordinary sends and receives without showing a quota or capacity warning. If the Mac is only used after R falls below 5,000 each day, expired tabs may remain for several days.

On any 507 response to an expiry batch, discard that attempt and its expiry intent. Persist the next 00:00 UTC as the time to recheck expiry. Continue ordinary sends and receives. Use ordinary commit responses to report quota or capacity limits. Retain attempts with uncertain outcomes until reconciliation. If refreshing relay time fails, skip expiry for this cycle and report completed reception as successful. Carry unreported removal counts across state reinstallation. A reset also preserves the expiry retry time.

Each tab costs two writes for an update or three for a first override, plus one for later collection. Add six writes per commit and one budget write per collection batch. For eight commits of 128 tabs and 32 collection batches of 32, even first overrides cost 1,024 × (3 + 1) + 8 × 6 + 32 = 4,176 writes, within 5,000 (10% of ordinary writes). With full daily capacity, 20,000 overdue tabs take 20 days to clear without new arrivals. With 192 more per day, the backlog falls by 832 per day and clears on day 25. If unit 8 measures proof bodies near 2 KiB and the 120 sends/hour example exceeds ordinary storage before day 365, return a shorter retention proposal to design.

## 6. Evidence and budgets

### Measurements

TASK-077 used two Macs and 4,000 tabs. The following steps reuse the stored workload.

1. Open the existing full-v2-2 day 731 SQLite file immutable. Skip four setup rows. For blob rowids 5 through 1,401,604 group by integer quotient (rowid − 5) / 1,920.
2. Match each count and sum(length + 128) to the 730 daily differences and check the total of 2,295,476,935 bytes against TASK-099.
3. The generator selects one tab before records::expand. Classify sequence modulo 100 as delete at 98, restore at 99, otherwise long title at multiples of 10 and short title elsewhere. Counts were 14,016, 14,016, 140,160 and 1,233,408 respectively.

By construction 1,401,600 sends each changed 1 ID (100%, median, p95 and maximum all 1). This does not measure real usage or count encrypted fields.

Local Miniflare 5.20261208.1 / workerd 1.20261208.1, fresh SQLite DO per size. Use ordinary rowid tables item(e,k,v,b) with primary key (e,k) and index (e,v,k), proof(v,b), base(n,b) and meta(n,b) with integer primary keys on the latter three. Use globally unique packed base slot and chunk numbers. Consume every SQL cursor and sum rowsRead and rowsWritten. Read databaseSize in bytes after each step. Use 32-byte synthetic IDs and blobs filled with null bytes. These are local counters, with no cloud invoice or CPU measurement.

| Step | Read | Written | 2,048 B items | 4,096 B items |
|---|---:|---:|---:|---:|
| Schema and six metadata rows | 12 | 16 | 28,672 | 28,672 |
| Add 900 × 256 KiB chunks | 900 | 900 | 236,421,120 | 236,421,120 |
| Add 20,000 items | 0 | 60,000 | 320,454,656 | 330,530,816 |
| Add 20,000 × 1,024 B proofs | 20,000 | 20,000 | 347,824,128 | 357,900,288 |
| Update 1 | 11 | 7 | 347,824,128 | 357,900,288 |
| Update 16 | 41 | 37 | 347,828,224 | 357,904,384 |
| Update 128 | 265 | 261 | 347,828,224 | 357,904,384 |

Each update reads four metadata rows and k versions, upserts k rows at a common revision, inserts one proof and updates four metadata rows. Fetching 65 remaining ties after ID 63 read 66 rows. Fetching 128 proofs read 129. Deleting 128 proofs cost 129 reads and 128 writes. Deleting an item cost 1 and 1. Test fixtures omit real authentication and payload distributions.

The review also used a fresh DO with the same item keys and index. Insert 1,000 rows of 2,048 bytes, change every revision and delete every row in separate phases. Writes were 3,000, 2,000 and 1,000. Updating a 12,500-byte bitmap cost 1 write. A nonce with an expiry index cost 2 to insert and 1 to expire. These local counts do not establish cloud billing.

### Calculations under stated assumptions

[Worker limits](https://developers.cloudflare.com/workers/platform/limits/), [DO pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/) and [DO limits](https://developers.cloudflare.com/durable-objects/platform/limits/) give 100,000 daily requests each, 5,000,000 reads, 100,000 writes, 13,000 GB-s, 5 GB total SQL and 1 GB per Free DO. If idle time is billed all day, the upper bound for a 128 MiB DO is 10,800 GB-s/day at 0.125 GB or 11,059 GB-s/day rounded at 0.128 GB. Share account limits with other workloads.

After the first receive, a Mac can skip loading the journal rows on a foreground poll with no pending work. Verify the saved image against the Keychain pin and check that no edits, reservations, partial pages, recovery or daily retries need processing. Request a page at the pinned revision. Accept an empty, complete page only if its cursor, base and signed manifest hash match the pin and local state stayed unchanged during the request. If local state and the pin are unchanged, return temporary network errors and waits directly, preserving the retry time and daily page limit. Use the full receive path for other responses, including HTTP 401, without repeating the page request. The manifest covers the roster. Damage confined to journal rows may go undetected until the next full verification.

Check Archive deadlines on full receives, including startup, ACKs, incoming changes and sends. A quiet Mac may therefore start processing expired tabs at the next five-minute ACK. Tabs beyond the first 128 may wait for later ACKs. Confirm expiry with fresh relay time before deleting. The 23-day restore deadline still applies.

Store the base only in the anchored image. Save it and the directory entries in the same transaction at creation, admission, rotation and reset. Full verification still checks the state root against the signed manifest. Earlier development databases with a v2 replica cannot be opened with this format. No released version used that format.

Receive every 15 seconds while the app is active and every 300 seconds in the background. On activation receive immediately if at least 15 seconds have elapsed since the last receive. Check for pending edits locally every 15 seconds. Two Macs active for eight hours and in the background for 16 make 2 × (8 × 240 + 16 × 12) = 4,224 scheduled fetches per day. Two active all day make 11,520. Each Mac reads and updates its ACK every five minutes, adding 576 × 2 requests across the pair. The §4 samples add 576 Worker-only requests to `/v1/time`.

For both cases keep the comparison workload of two Macs × 8 hours × 120 sends/hour = 1,920 batches. Count a sender fetch before publication, slot, commit, sender fetch after publication and one peer fetch per batch. Assuming no overlap with scheduled fetches adds 9,600 requests. Include 300 limits checks and two upgrades. Add 1,440 active alarms and 200 cleanup alarms to the DO total. Percentages use the respective daily limits of 100,000 requests.

| Active hours per Mac | Scheduled fetches and ACKs only (DO) | Worker total | DO total |
|---|---:|---:|---:|
| 8 | 5,376 (5.38%) | 15,854 (15.85%) | 16,918 (16.92%) |
| 24 | 12,672 (12.67%) | 23,150 (23.15%) | 24,214 (24.21%) |

[Duration charges](https://developers.cloudflare.com/durable-objects/platform/pricing/) exclude idle time while [eligible for hibernation](https://developers.cloudflare.com/durable-objects/concepts/durable-object-lifecycle/), including the delay before hibernation. On staging (7313d084), two Macs in one synthetic group each committed every 15 seconds and fetched the other’s changes. Over 788 seconds Cloudflare recorded 354 DO calls (including alarms, zero errors), 5.16 seconds of activeTime and 0.661 GB-s of duration. Processing times from 353 logs (mean 14.3 ms, p95 32 ms, maximum 55 ms) imply 0.644 GB-s. Billing idle time too would give about 101 GB-s. The planned 20-minute run ended early when slot returned HTTP 500. The request was absent from Worker logs and the cause is unknown.

Applying the mean including commits (0.00187 GB-s per call) to scheduled fetches and ACKs in the table gives about 10 GB-s/day for eight active hours and 24 GB-s/day for 24 (both under 0.2% of the daily allowance). Sustaining the measured workload for 24 hours would use about 72 GB-s (0.6%). The run did not isolate unchanged fetches or cover large groups.

For signing, keep one sample in memory per relay origin and generation. Reuse it for up to five minutes on the same boot while the continuous clock is available and has not gone backwards. On HTTP 401 discard the sample, fetch a new one and retry once with new authentication and the same body. Mark that sample. Return subsequent 401s without refreshing or retrying while the marked sample remains valid. Expiry or a fresh sample for another reason clears the mark. A failed refresh counts as a network failure. A 401 alone cannot establish removal. Count cold starts, extra refreshes, initial installations, resets, restore deadline checks and Archive expiry checks separately. Count extra low-balance checks, retries, additional pages and rotation separately. At 32 reads per DO request plus 6,400 proof deletions, allow 547,776 and 781,248 reads per day respectively. Preserve separate bulk reservations of 2,500,000 reads and 8,000 requests per UTC day. The Mac persists the resume cursor and the time to resume. At 128 rows/page, 100,000 items and 101,760 proofs need 782 + 795 pages plus up to 129 base fetches at seven chunks each, before byte limits and membership. Meter actual scans and stop at the reservation.

| Daily write allocation | Rows per UTC day |
|---|---:|
| Ordinary | 50,000 |
| Protected | 30,000 |
| `page_budget` | 8,000 |
| Unallocated headroom | 12,000 |

After checking daily and minute limits, skip daily accounting only for an unfrozen, complete page requested at the head (both revisions equal the head and the key is lastId) with no proofs or items. In a five-minute test, 20 such requests each read nine rows and wrote none. The two ACK requests together wrote two rows. All other successful page and base requests write one `page_budget` row, so the 8,000-request cap also bounds these writes. With two Macs and 1,920 commits in total, one peer fetch per commit takes about 1,920 pages. At 128 items per page, an initial set of 10,000 items takes about 80 pages before byte limits.

For a day with 200 full cleanup batches, allow 2,880 active `setAlarm` writes (two per minute), 200 cleanup `setAlarm` writes, 6,400 proof deletions and 200 counter writes. Allow another 1,152 writes for 576 boundary advances at two rows each. This conservative estimate uses 10,832 of the 12,000 spare rows and leaves 1,168. Boundary writes also count against the ordinary budget. Only the proof count has a hard daily cap here. Smaller batches due to byte or tombstone limits can require more alarms and counter writes.

### Ordinary writes and pacing

The 120 sends/hour above are a comparison workload only. Keep the 50,000 ordinary and 30,000 protected allocations. Borrowing from protection could delay removal of a stolen Mac. The following allowances revise the former 16 fixed writes per batch.

| Component | Prior | Proposed | Reason |
|---|---:|---:|---|
| Commit | 5 | 5 | Proof, head, receipt, budget and at most one bitmap update. Skip the bitmap write if unchanged, budget the worst case. |
| Slot | 6 | 0 | Volatile reservation with sequence checks (§2). |
| Commit nonce | 4 | 0 | The receipt and writer sequence prevent a second commit (§2). |
| Proof deletion | 1 | 1 | Batch cleanup reduces requests, but each deleted proof still costs a row. |

The fixed allowance falls from 16 to 6 writes per batch. At most one update per poll covers both position and time, including time-only updates. At five-minute intervals, 2 × 24 × 12 = 576 updates/day cover two Macs. Each ACK update costs 2 writes for the ACK and budget rows, down from 6. Removing nonce rows from both saves (1,920 + 576) × 4 = 9,984 writes/day compared with the previous draft.

Charge the ordinary budget for proof deletion on the commit day only. Advancing the boundary costs two additional writes including the budget row. A cleanup batch that deletes tombstones costs one write per tombstone plus one budget write. A batch deleting only proofs needs no budget update.

Let i count new SQL rows (including first overrides), u existing rows updated and k = i + u per batch. Budget 6 + 3i + 2u writes. With 1,920 commits and 576 ACKs the fixed daily cost is 12,672 rows. With no other writes, the mean counts must satisfy 1,920 × (3i + 2u) ≤ 37,328. The mean k limit is 37,328 / 5,760 ≈ 6.481 for inserts or 37,328 / 3,840 ≈ 9.721 for updates. Use the exact inequality at the boundary. Subtract boundary and tombstone cleanup costs from 37,328 before applying this limit. With 576 boundary advances alone, 36,176 remain.

| k | Inserts only, rows/day | Fits | Updates only, rows/day | Fits |
|---:|---:|---|---:|---|
| 1 | 18,432 | yes | 16,512 | yes |
| 2 | 24,192 | yes | 20,352 | yes |
| 3 | 29,952 | yes | 24,192 | yes |
| 4 | 35,712 | yes | 28,032 | yes |
| 5 | 41,472 | yes | 31,872 | yes |
| 6 | 47,232 | yes | 35,712 | yes |
| 7 | 52,992 | no | 39,552 | yes |
| 8 | 58,752 | no | 43,392 | yes |
| 9 | 64,512 | no | 47,232 | yes |
| 10 | 70,272 | no | 51,072 | no |

Send owner edits after 3 seconds of quiet or 10 seconds from the first edit, whichever comes first. Before sleep or quit, skip only this batching delay. Keep the 150 ms total wait, request and storage limits, daily allocations, send intervals and retry deadlines. Bundle compatible unsigned edits only. Keep the visit-only pacing in protocol §8.

For comparison, 2 Macs each sending 120 batches per hour for 8 hours at a mean of 1.9 items per batch, with 200 inserts and 3,448 updates in total, would cost 20,168 writes per day. The distribution in actual use is unknown.

Read the ordinary usage and UTC reset from the v2 epoch limits endpoint at startup, on wake and at UTC rollover. During sending refresh at most once every ten minutes, then before each send below 5,000 rows. Refresh before sending again after HTTP 429 or 507. A periodic check by itself does not require a limits request.

For commit requests, the relay returns `[507, seconds to UTC midnight]` when the ordinary budget is insufficient and `[507, null]` for capacity failures, including the overlay and item limits and SQLITE_FULL. On a capacity failure, keep receiving and suspend sends until UTC midnight, then refresh limits before reserving another slot.

Let R be the nonnegative ordinary balance after allowances for outstanding ACKs and retries. Estimate two rows per writer per remaining five-minute interval, rounding intervals up, and reserve nine rows for one single-insert retry. Reported usage includes actual proof collection writes. Do not subtract projected collection costs from R. Let W count all authorized writers in the current verified roster, including offline writers. Each Mac estimates its own remaining sends of this size as floor((R / W) / (6 + 3i + 2u)). A Mac without write authority sends nothing. Recalculate after bundling, roster changes and limits refreshes. The DO allocates no per-writer shares. It atomically checks the shared balance and charges actual work on its UTC day.

Only when R falls below 5,000 rows, lengthen the normal interval to at least the time until reset divided by the positive send ceiling. Continue receiving immediately. If the ceiling is zero or the next unit cannot fit, keep it in the outbox and persist the reset time. On wake or reset refresh limits, revalidate and send with 1–2 seconds of jitter. Use the UTC midnight estimate of R for both bundle sizing and the empty-day test. A unit too large even for an empty day requires a size warning and suspension of daily retries.

In Settings › Sync (§9), show the pending count and reuse SyncDailyLimit.message. Convert the next 00:00 UTC to local time, including “tomorrow” when needed. On the previous local evening in Japan, show “3 edits waiting” and “Today’s sync limit is reached. Edits stay on this Mac and are sent after 9:00 AM tomorrow.”

Count an edit split across commits once. Keep it queued until only confirmation of its last commit remains. Count distinct item IDs in queued operations. Exclude held edits and commits awaiting confirmation. Only when this count exceeds the edit count, show “1 edit waiting (30 tabs and folders left to send)” or “2 edits waiting (30 tabs and folders left to send)”. During a history check, append the existing sentence after the closing parenthesis, as in “1 edit waiting (30 tabs and folders left to send). It’ll be sent when the check finishes.”

When showing a retry time, use “Next send at {time}.” if edits are queued, sending can continue, no error or limit message is visible and this Mac is not waiting for another Mac. Keep “Ararat will try again at {time}.” when only confirmation is pending, while waiting for another Mac or after an error. While a fork, reset or device change stops sync, show the reason and hide limit messages. Show any remaining hold again when sync resumes.

For validation failures, oversized edits, full storage and reduced send frequency respectively, show these messages. Replace {time} with the local phrase above or “later” if the time is unknown.

- “Ararat couldn’t validate an edit. It stays on this Mac. Other edits still sync.”
- “An edit is too large to sync. It stays on this Mac. If you restored or imported a large folder, move some of its tabs out of the folder. If you deleted the space it was in, that space stays on your other Macs until the edit syncs. Other edits still sync.”
- “Sync storage is full. Edits stay on this Mac. Ararat tries again {time}.”
- “Ararat is sending edits less often today. Edits stay on this Mac and are sent {time}.”

When a blocking restore reaches the deadline, keep unrelated edits and show the retry deadline notice in §4.

If 20,000 shared IDs remain eligible after rechecking and batches can hold 128 IDs, Clear Archive takes 157 commits. Budget 60,942 writes for inserts only or 40,942 for updates only. At 1 later cleanup write per ID, the respective totals are 80,942 and 60,942. Count ACKs and other edits separately. Spread the work across days as needed to respect the daily limit. Recheck actual deletion costs before scheduling cleanup.

### Indivisible edits

Before requesting a slot, persist each batch with a distinct operation ID. Order prerequisites first and keep mutually dependent changes together, including split panes and profile changes across a subtree. Pack batches up to 1 MiB per commit, 2,048 distinct reads and the writer’s allowance for a full day. Count a user action once until its last batch completes, including Clear Archive. Exclude actions that cancel each other out.

Send order key reassignment and its insertion in one commit whenever they fit. Only when they exceed a limit, split them into contiguous ranges in the new order and send the remaining ranges before other edits. Visit items in the new order, sending prerequisites first. Treat split panes and atomic profile changes as indivisible groups at their first occurrence, even when their members are far apart. A range may skip members already sent with such a group. Other Macs may temporarily show a different order during pacing or daily budget waits. Resolve concurrent moves by their move HLC. Repair never generates another reassignment.

A profile change for one Space with one folder and one two-pane split measured 1,047,652 bytes at 414 tabs and exceeded 1 MiB at 415 tabs with 38-character URLs and 24-character titles. The threshold depends on the encoded contents. When reimporting a folder moved across profiles in Arc, apply pending edits before running the same size and budget checks as the sender. Reserve an extra 64 KiB for this import check alone and reject the import if the move does not fit. The margin cannot guarantee delivery. If additional dependencies or concurrent edits push the move over a limit before sending, hold it.

Restoring a folder from a deleted profile leaves it usable on this Mac. If the move cannot fit, persist Oversized, keep receiving and send unrelated edits. Hold edits to the same items and edits that depend on them. When only held edits remain, keep the normal receive interval and schedule no send. Recompute groups and prerequisite order across the entire queue, including parents created by later actions. Send the move automatically once it fits. Undoing the changes clears the hold. Archiving the tabs of a held folder and running Clear Archive leaves the hold in place. Deleting those tabs one at a time from Archive clears it.

When rebasing pending edits, combine changes to each key into one operation. If Arc recreates an item before its deletion is sent, apply the net change since the first pending edit to the committed value. This preserves concurrent changes to other fields. A concurrent deletion wins. Clear Archive rechecks eligibility separately. If this Mac commits a pending archive after confirmation and only its move clock changes, update the expected clock for that item. Keep the original precondition for any other change. Apply incoming changes to the local database while Clear Archive or expiry is pending. After a rename, the next Clear Archive confirmation uses the updated title.

When a folder changes profiles, commit tabs leaving it before sending the folder. Their destination must already exist or be committed with them. Rebuild this order after a restart or rebase. Keep cyclic dependencies together, including moves into a new subfolder of the same folder. Archived tabs retain their parent for restoration and count toward the size of the move even when hidden.

After rebasing, check each batch against the limits. Split a batch only into strictly smaller parts. Hold any indivisible part that still exceeds a limit and continue with independent edits. If none can be sent, return without regrouping.

### Rotation and cleanup

Cap the logical state including uncollected tombstones at 100,000 items. Also cap the overlay at 100,000 rows. Enforce a separate limit of 900 chunks of 262,140 payload bytes (235,926,000 bytes including directory and framing). Check totals before signing and verify the signed totals on admission. At 128 bytes per packed descriptor and a bitmap per map, the pre- and post-rotation maps need 2 × ceil((12,800,000 + 12,500) / 262,140) = 98 chunks.

Let B be the byte count declared at v2 freeze. Payload and the two maps are split separately, adding up to two partial chunks. Set N = min(998, ceil(B / 262,140) + 2). Reserve min(16,000, N × 8 + 64 × 16 + 3 × 64 + 128 × 8) of the 30,000 protected writes for uploads, controls including renewals, switch attempts and retries respectively. This reserves at most 10,224 writes. On the first request after UTC rollover reserve the same amount again from stored B. If insufficient, release the lease without switching. Release unused writes on commit or abort. Only consumed writes count. No per-item copy or mass deletion occurs in the switch.

Cleanup stops before protected usage would exceed 14,000. Starting at 14,000, a 15,000-item rotation declaring 86 chunks worth of bytes reserves 2,944 writes. At 768 writes per rotation this allows 18 rotations that UTC day if no other limit intervenes. At 100,000 items with maximum consumption of 10,224 writes each, one rotation fits there and two fit starting at zero.

For v2 recovery registration and device admission that exceed the ordinary daily budget, or a rotation that cannot reserve protected writes at freeze or UTC rollover, return HTTP 507 with CBOR `[507, seconds]` and the same Retry-After in seconds until UTC midnight (1–86,400). Storage, metadata, roster, declared byte and per-rotation limits take precedence and return `[507, null]` without Retry-After. On these routes 300 seconds has no v1 checkpoint meaning. The Mac adds a valid delay to the receipt time for display and leaves retry to the user.

After retirement, reclaim up to 100,000 old overlay rows, 900 superseded payload chunks and two sets of 49 descriptor chunks. Collect the old final map when the floor reaches the rotation. Collect the new map only after both replacement and proof collection. At 14,000 remaining protected writes/day, 100,998 deletions take 8 days at 1 write each or 22 days at 3, ignoring overhead. With separate batches of 32 per table and up to 6 extra writes per request, allow 3,125 + 29 + 2 + 2 requests in total. Dividing aggregate cost by the daily allowance gives 9 or 23 days. With indivisible requests, budget 38 or 102 writes per full batch. At 368 or 137 batches/day allow 9 or 24 days respectively. Other protection work and waiting for the floor may extend this.

If space cannot cover the next rotation, a second stolen Mac may remain authorized. Show the blocked removal and cleanup progress, pause ordinary publication, prioritize eligible cleanup and retry as soon as the actual required space and reservation are available. Never claim revocation before the atomic switch.

- Reserve 998 × 262,140 B plus 4,096 B for freeze, 15 MiB for pages, 256 KiB metadata and 64 KiB slack before ordinary growth. Require databaseSize plus projected growth ≤ 1,000,000,000 minus that reserve. Also reserve the projected growth in proofs over the 53 days below, counting proofs already in databaseSize only once. This leaves about 583 MB for ordinary data other than proofs. The current payload and map occupy up to 949 × 256 KiB (248,774,656 B), including 12,845,056 B for the map. Count them once in databaseSize, leaving about 334 MB for other data. Count retained rotation links, old rows, staging and cleanup backlog. Refuse growth early, keep pending edits, allow reads and reserved rotation. Reclaim retired rows before promising another full rotation. Repeated rotations within 30 days can exhaust space.
- Measured marginal sizes were 4,202 or 4,705 B/item and 1,368 B/proof rounded. Allow up to about 53 days if a restore blocks the ACK for 23 days and the Mac then goes offline for 30 days before the ACK advances at the DO. At 1,920/day, 101,760 similar proofs cost about 139 MB. With a full base and 100,000 overrides at 4,705 B that totals about 858 MB before tombstones and metadata, already above ordinary space. Starting at 10,000 items and adding 0, 50, 100 or 200 net Archive entries/day gives 10,000, 46,500, 83,000 or 156,000 after 730 days (about 47, 219, 391 or 734 MB of overrides at that rate). The last exceeds the count cap. Actual size, proof length, churn and available days are unknown. Never promise 2 years or silently purge Archive.

**Cleanup after expiry.** The daily proof deletion limit must exceed the maximum creation rate of 50,000 / 8 = 6,250 proofs per day. At 6,400 deletions and 1,920 new proofs per day, the backlog shrinks by 4,480 per day. Clearing 101,760 proofs takes about 23 days without increasing the 53-day reservation under these assumptions. At 6,250 new proofs per day, 30 days already require 187,500 proofs (about 256 MB). Apply the admission check above before that growth consumes reserved space.

## 7. Implementation units

Paths below are relative to server/src, core/ararat-core/src/sync and macos/Sources/AraratKit unless qualified. New responsibilities are proposed destinations.

| Area | Remove | Keep | Add or replace |
|---|---|---|---|
| Relay | streams.ts append, stream, range, historical proofs and log blobs. storage.ts log, stream_head and lifetime limits | relay.ts authentication, routes.ts dispatch, wire.ts encoding, storage.ts budgets | storage.ts tables in §1, relay.ts ticket and commit, routes.ts revision pages and ACK, relay.ts Hibernation sockets |
| Membership | snapshots.ts periodic publish and checkpoint replacement | pairing.ts, membership.ts authorization, snapshots.ts staging and chunk checks | membership.ts atomic base switch, snapshots.ts descriptor maps and cleanup |
| Keys and wire | Old log domains and dependencies on checkpoint cutoffs | crypto.rs primitives, wire.rs CBOR, pairing.rs, membership.rs, roster.rs and clock.rs | crypto.rs item IDs and encryption, snapshot.rs manifest, proofs and rotation maps |
| Receive and send | catchup.rs replay and verified_prefix, transport.rs publish_checkpoint and resume | initial.rs additive preview, pins.rs independent storage | catchup.rs continuity and paging, transport.rs slot, commit and ACK, pins.rs new pin format |
| Local data | merge.rs batch history, store.rs sync_log and checkpoint-only tables, sync/archive.rs | records.rs, records/fields.rs, merge.rs winner and selected, ../tree.rs repair, sync_clear, sync_clear_cursor and sync_outbox intent | merge.rs frontier State, store.rs verified map, durable attempts, activation journal and reset transaction |
| Client | Remaining days in SyncPace.swift | SyncPlatformAdapter.swift, WorkspaceSync.swift pending count and SyncDailyLimit.message in SyncPace.swift | core/ararat-ffi/src/sync_actions/cycle.rs progress, WorkspaceSync.swift reconnect and reset, SyncPace.swift pacing, SyncSettingsCheck.swift acceptance |

### Removing historical recovery

Remove the following identifiers or the named branches only. The roster wire field `recovery_override` is the protocol name (§§3, 5). In Rust it is serialized as `RevisionDraft.recovery`. FFI paths below are relative to core/ararat-ffi/src.

| Location | Remove | Retain or adapt for current state |
|---|---|---|
| membership.rs, roster.rs | `RevisionDraft.recovery`, the `RecoveryRotation.frozen` and `.floor` override inputs, the separate cutoff and approval in `Proposal::recover_rotate`, `RecoveryApproval`, `Roster::sign_recovery`, `Revision.recovery`, `Recovery`, the `confirmed` verification branch and `historical_clock_allowed` | Phrase authorization, lost/kept device selection and signed rotation over the full verified state |
| catchup.rs, catchup/resume.rs, transport.rs | `VerifiedPrefix`, `verified_prefix`, `resume_prefix`, `prefix`, `check_prefix`, `Replay::Prefix`, `confirmed_clock_repair`, `lift_clock`, `CatchUp.recovery_approval` and its resume binding, `fetch_target` approval of excluded heads, `prove` exclusion checks and `HistoryPage.exclusion` | Verify current state, frozen position and pins |
| crypto.rs, snapshot.rs, merge.rs, store.rs, store/initial_publish.rs | Optional clock override in `seal_rotation`, signed floor check against `epoch_base.recovery`, historical clock exception, `Staged.confirmed_recovery` branches and installation of an excluded local copy | Normal HLC checks and pending edits. In `can_mark_initial_ready` and store/initial_publish.rs, use the signed current recovery rotation instead of testing for an override. |
| objects.ts, membership.ts, storage.ts, streams.ts | `override` in the roster tuple, `proposal` and `commit` branches for `next.override`, signed floor and partial cutoff, `epoch_close.frozen` versus `.cutoff`, `proofScope` exclusion and its `range` and `proofs` responses | Verify the frozen current head, membership signatures and epoch ACKs |
| sync_actions/session/reenrollment.rs | `SyncRecoveryStream`, `SyncRecoveryCut`, `recovery_streams`, `verify_recovery_cut` | `sync_reset_proof`, `fence_sync_restore`, `prepare_sync_replacement`, `replace_sync_writer`, `reenrollment_preview` and `begin_reenrollment` |
| sync_actions/session/rotation.rs, sync_actions.rs, lib.rs | Old `begin_recovery_upload` entry point, `SyncRecoverySelection` fields `cutoff_cbor`, `frozen_cbor`, `reset_millis`, `prepare_rotation` reviewed branch `Cut::Reviewed` and floor, `SyncCycle.recovery_approval` | Current-only upload and resume, `start_sync_recovery`, `recovery_candidates`, lost/keep selection and `reenrollment_approval` |
| WorkspaceSync.swift | `recoveryStreams()`, `verifyRecoveryCut`, `confirmRecovery` cut argument, `cutoffCbor`, `frozenCbor`, `resetMillis` and call to `beginRecoveryUpload` | `recoveryPreview`, current-state confirmation and writer replacement |
| macos/Sources/AraratUI/SyncSettingsPane.swift | `reviewCut`, `resetClock`, `recoveryStreams`, `recoveryCut`, `recoveryCutControls`, `keepThrough` input, exclusion ranges, clock-floor display and related confirmation gating | Device selection and confirmation of current-state recovery |

Replace prefix, exclusion and clock-reset cases in sync_catchup.rs, sync_catchup/ranges.rs, sync_checkpoint.rs, sync_http/checkpoint.rs, cycle_test.rs, server/test/membership.test.ts and SyncSettingsCheck.swift. Keep coverage for recovery authorization, quota resume and restored-writer fencing. Regenerate the Swift bindings from the revised FFI.

### Order and checks

| Unit | Requires | Deliverable and check |
|---|---|---|
| 1 | — | Trace title, move, folder move, cross-profile move, renumber and Clear Archive from ../edit.rs through records::expand. Group fields by logical ID, deduplicate per atomic unit, classify against the overlay as insert or update, record k and apply §6 before and after bundling. |
| 2 | 1 | Define common wire vectors for item encryption, ticket, batch, manifest, tombstone and root. Reject modified fields. |
| 3 | 2 | Create DO tables and commit transaction. Run §2 failures including eviction against vectors. |
| 4 | 3 | Implement revision pages and bounded reads. Test ties, overwrite during paging and quota resume. |
| 5 | 2 | Verify proofs and pins in Rust. For each ordinary commit, check that every other writer’s position matches the parent manifest. Test missing maps, tampering, fork and maximum root timings. |
| 6 | 5 | Replace State and check both delivery orders for §5 merge and repair cases. |
| 7 | 4, 6 | Connect transport and store. Test crash before and after Keychain writes and restart of Clear Archive. |
| 8 | 7 | Connect FFI and macOS over HTTP. In this first working 2-Mac path measure test deployment CPU, billed rows including DELETE, proof bytes, queue fairness and retry latency. |
| 9 | 7 | Implement signed ACK and DO collection. Test duplicate ACKs, stale replay, expiry of the ACK wait 30 days after the accepted time and no resurrection of masked rows. |
| 9a | 8, 9 | Implement retention and notices together. Check exemptions, restore, duplicate sends, the shared banner deadline, sender changes, overdue counts and UTC rollover on two Macs. |
| 10 | 8, 9 | Implement reset and fork UI. After at least 30 days of absence, verify normal catch-up with edits preserved at or above the floor even with uncertain elapsed time. Below the floor, verify reset and notification even before cleanup. Interrupt catch-up after at least 30 days away, let the floor pass the pin and verify reset on reconnect using the original contact time. Below the floor, verify that absence under 30 days or conflicting clocks stop sync without losing edits. Go offline after installation before the report reaches the DO. Let the DO deadline pass and the floor overtake the pin. Return less than 30 days after installation and verify edits survive both the stop and later retries. Lose only the response and confirm the accepted time on a later poll. For both clock conflicts and missing proofs, check all text in Settings › Sync and the confirmation dialog against §4 for n = 0, 1, 2. Verify that retries preserve edits and leave sync stopped without a choice, and that “Cancel” in the dialog changes nothing. Only confirmation should replace shared state, discard any unsent shared edits and notify the user. Check lost notifications and daily catch-up with a blocked restore. |
| 11 | 9 | Implement server staging, switch and cleanup. Check maximum admission, exhausted reserve and uncertain commit. |
| 12 | 10, 11 | Connect rotation and current-only recovery. Verify pending restore across removal, multiple rotations and returning Macs with and without a complete proof chain. Verify that the sponsor can use Remove device to remove a Mac that canceled pairing before installation. Check that a slot opens and collection advances according to the remaining members’ ACKs. |
| 13 | 8, 9 | Implement pacing and limit UI. Check concurrent send ceilings, burst edits and local reset time across midnight. |
| 14 | 12, 13 | Add socket hints and reconnect. Test stale sockets and convergence with every hint lost. Remove superseded routes and fixtures before adoption. |
