# TASK-175. Pairing after both Macs approve

Line numbers refer to 95466da4 unless marked otherwise.

## Why the new Mac kept waiting

1. The inviting Mac enters `sponsorCommit` at `WorkspaceSync.swift:2484`. It reads message 4 at line 2540 through `core/ararat-ffi/src/sync_actions/session.rs:622`. It verifies the proof and submits the membership change through `sync_actions.rs:532` and `core/ararat-core/src/sync/pairing.rs:428`.
2. The new Mac pins the target and creates the proof at `pairing.rs:495` through `sync_actions.rs:576`. It saves the proof and the reservation at `WorkspaceSync.swift:2495` and clears the in-memory deadline. The reservation carries the relay expiry from `session.rs:782`.
3. The new Mac calls `finish_pairing` at `sync_actions.rs:210`. Before admission, bootstrap can return 401. The FFI maps this to a store error at `core/ararat-ffi/src/lib.rs:78`. At 8e872fb8, `WorkspaceSync.swift:2586-2592` resent the proof on 401, 403 or 404. A successful resend left the previous network error and **Retry** visible. Expiry threw an error into the same retry path. `SyncSettingsPane.swift:818` kept showing the waiting text.
4. If the inviting Mac fails to poll or commit, `WorkspaceSync.swift:1394-1404` calls `interruptPairing` at line 2446. It clears the invitation, deadline and approval locally. The relay receives no cancellation. It can still accept the same message at the same ordinal (`server/src/pairing.ts:89-95`). Delivery alone cannot tell the new Mac whether the inviter is still listening.

## When the next step changes

- While the invitation is live, a successful resend through `session.rs:816` clears the error and schedules another check in five seconds (`WorkspaceSync.swift:2604-2610`). The card shows **Waiting for your other Mac to finish pairing.** at `SyncSettingsPane.swift:817`. A short outage needs no action if the sponsor still has its channel or the relay already committed admission. A failed sponsor poll can close that channel even during a short outage.
- The relay sets a five-minute lifetime at creation (`server/src/pairing.ts:22`). It excludes expired rows at `storage.ts:300` and requires a live reservation at `membership.ts:130`. The new Mac compares the saved expiry with relay time from `session.rs:849`. The first online check after expiry can occur later because of network backoff or sleep.
- A missing mailbox returns 404 (`pairing.ts:34`). Admission also consumes it (`membership.ts:155`). After expiry or a mailbox 404, the new Mac checks bootstrap again before offering cancellation (`WorkspaceSync.swift:2613-2619`). A verified admission opens the merge preview. A network failure still follows normal backoff. If bootstrap still returns 401, 403 or 404, the app stops polling and hides **Retry** (lines 1407 and 472). **Cancel Pairing** remains available at `SyncSettingsPane.swift:820`.
- Closing Settings detaches the observer (`SyncSettingsPane.swift:582`). Reopening receives the latest status (`WorkspaceSync.swift:745`). After app restart, the new Mac reloads the saved proof at line 2571. The inviter loses its in-memory channel on quit. Cancellation clears the saved attempt at line 2436. Once the inviter has synced again, a new invitation uses a fresh ID (line 2308). The old reservation does not block a different ID. The existing group size, lease, capacity and six-invitations-per-hour limits still apply.

## Verification

The Swift parser and Git whitespace checks passed in the sandbox. Full Swift tests and the local relay checks need a macOS build outside the sandbox.

- `approvedPairingWaitsOnlyWhileTheInvitationCanStillWork` checks waiting text and **Retry**. It replaces the old expectation in `movedNoticeFollowsVerifiedDevices` that the post-approval expiry message passes through unchanged.
- `syncinvitation` interrupts both Macs, waits for automatic delivery, simulates a missing mailbox, opens Settings, cancels and pairs again.
- `syncsettings` reopens an expired approval, then uses the live reservation to deliver the proof. After admission it simulates a stale first bootstrap response. The next lookup must verify the committed admission and open the preview.
