# TASK-301. Retirement during recovery

Before candidate credentials are saved, cancellation is safe once the Mac verifies the operator's retirement notice. Under [§8 of the sync protocol](sync-protocol.md#deployment-retirement-and-replacement), the operator archives the final state, closes the group permanently and uses fresh keys for its successor. Verify the signature with the saved operator key and match the operation, endpoint, deployment generation and group. A 403 or a generation change alone proves nothing.

The candidate key then has no further use, even if admission or rotation succeeded. This holds with or without lost devices and for every SQLite recovery state, including a missing record, Upload, Check, Freeze, Writing and Committed. Upload can survive a 429, a 507 or a database restore. Check can survive a successful commit.

`Record::clear` removes only the matching `sync_rotation` record and chunks (slot below −1 with existing sync data, otherwise −1 or above). Cancellation discards the plan and candidate key together. The workspace, unsent edits and existing pin survive. Shared changes that never reached this Mac depend on the operator's archive.

## TASK-306. Waiting for merge approval

At NeedsApproval, Keychain's `replicaRecovery` holds the plan, candidate keys, admitted credentials and previous group copy. Neither `recoveryInstall` nor `install_as` has run. Keep the group credentials, pin and initial backup. Clear only the signed Committed record and chunks matching the plan, then remove only credentials for that candidate device and group from the plan. Cancel Recovery clears the plan.

After interruption, verify retirement again while credentials remain. Updates and cancellation require the saved plan to match. If installation already succeeded, finish saving the keys. Keep unrelated records and direct the user to back up and report the problem.

For TASK-313, an older database on a previously synced Mac can identify another device and lack an independent pin, a `sync_retirement` row and a recovery record. Resume Recovery verifies retirement and removes candidate credentials from the plan without adding database rows. Cancel Recovery verifies the notice again. Keep the plan and keys if verification fails, the pin returns or another record remains.

## TASK-304 and TASK-311. Active groups

Before discarding a candidate, Cancel Recovery checks a signed directory against the plan's version and hash and any newer matching pin. The candidate must have no admission history. Require a later directory version unless Upload matches the plan and the lost list is empty. If necessary, add or remove a device on another Mac and retry. Recheck the pin at cancellation. Keep existing credentials, the pin and unsent edits for Review Replacement….

| Recovery state without `removed` | Before credentials are saved, with a newer pin | After credentials are saved and only the database is restored |
| --- | --- | --- |
| No record | Require a later directory, even after clearing Upload | Reconfirm admission and rebuild Committed |
| Matching Upload without lost devices | The same version can suffice | Reconfirm admission |
| Freeze, Writing, Upload with removals, Renew, Abort, RejectedAdd or Check | Verify the plan and non-admission, waiting for any freeze to expire | Reconfirm admission without replaying old requests |
| Pin advances during the check | Keep the plan and retry | Stop without overwriting the pin |
| Committed | Stop with the record intact | Reconfirm admission or process signed removal |
| Installed | Cannot cancel | Check device and group and finish saving credentials |
| Restored before recovery, no retirement row or recovery record | Stop and keep the plan | Without a pin, rebuild the retirement row and Committed together after verification |
| Missing retirement row with another record, or a different plan's record | Cannot cancel | Keep records, keys and credentials even if cancellation started |

A lost add response followed by a 429 or 507 can return Check to Upload. Restoring an earlier Upload has the same risk. A delayed add might succeed after cancellation discarded the key. This has not been reproduced.

Resume Recovery checks phrase admission at the next directory version, continued membership and a key generation at least as recent as the saved one. Verify the keys opened by the candidate before rebuilding the record. A changed merge needs fresh approval. A stale directory requires a retry even if Enter New Phrase… appears. A retirement 404 does not establish membership.

If the TASK-313 database above lacks both credentials for the candidate and `removed`, both actions need verified retirement. A 404 or outage leaves the plan and keys intact without marking cancellation. Restore the database with the original record to resume membership checks. Retry Cancel Recovery after an interrupted cancellation.

### TASK-321 and TASK-328. Removal already verified

A signed directory proving admission followed by removal allows the plan to store the recovery record hash in `removed`. A device cannot rejoin the same group. With the TASK-313 database and no pin, either action can finish cancellation without fetching retirement if the candidate key yields the expected device ID and the group and deployment generation match. Delete the plan and key only if the stored plan is unchanged. Interrupted deletion can be retried.

If a restored record has another hash, verify its signature with the candidate key. Match the directory version and hash, approval, public key and lost, retained and confirmed device lists. Verify the recovery base from the freeze request or signed manifest. Only then clear the record and chunks and finish cancellation. Recheck a matching newer pin in the same transaction. With the original credentials, Cancel Recovery can lead to Review Replacement….

Keep the plan if the base or plan cannot be verified. A newer pin without a retirement row after restoring the pre-recovery database blocks both actions even with `removed`. Cancel Recovery is hidden and Resume Recovery advises backup and reporting. A conflicting device pin, conflicting signed record, or admission history with a newer pin and no `removed` can also prevent progress.
