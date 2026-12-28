package enum SyncIssue: Equatable {
    case membership, retry, rotationReview, devices, pairing, invitation, recovery, server, reconnect, verification
    case removed, replaced, restored, fenced, rejected, changingPhrase, changedCopy, invalidCopy

    package init?(_ reason: String) {
        switch reason {
        case "Conflicting membership manifest", "Invalid roster transition": self = .membership
        case "Signed roster no longer admits this device": self = .removed
        case "Writer replaced": self = .replaced
        case "Restored sync writer": self = .restored
        case "This sync incarnation is fenced", "Writer fenced": self = .fenced
        case "Writer sequence rejected": self = .rejected
        case "The copy has a pending rotation handoff": self = .changingPhrase
        case "Stale sync writer", "Unknown roster revision": self = .changedCopy
        case "Collection boundary conflicts with pin", "Replacement conflicts with independent pin",
             "Replacement does not follow the approved roster.", "Bootstrap did not reach the advertised roster": self = .invalidCopy
        case "The roster changed. Review the devices again.", "Rotation review does not match verified roster": self = .rotationReview
        case "Rotation differs from verified roster", "Unexpected rotation epoch": self = .devices
        case "Missing epoch handoff", "Missing signed handoff", "Missing signed roster", "No pending handoff",
             "No signed handoff for this recipient", "Save the new epoch keys before syncing", "Unexpected saved handoff":
            self = .retry
        case "Duplicate pinned deletion", "Invalid pinned deletion evidence", "Pairing anchor below collection floor",
             "Collection floor below pairing anchor", "Sponsor pin mismatch": self = .pairing
        case "A different lineage is already pinned for this invitation", "Admission differs from the verified roster",
             "Admission handoff is outside the confirmed lineage", "Candidate cannot be admitted into this roster",
             "Candidate is missing from roster", "Missing admission handoff", "Missing pairing pin", "Missing sponsor handoff",
             "Pairing anchor does not match the admitted device", "Pairing confirmation does not match the sponsor's lineage",
             "Pairing proof belongs to a different invitation or roster revision", "Pairing requires the current verified roster",
             "Start before pairing pin", "The approved admission handoff is unavailable.": self = .invitation
        case "Invalid recovery handoff", "Missing recovery handoff", "Missing recovery journal",
             "Recovery candidate keys disagree with the signed roster", "Unexpected recovery roster",
             "Recovery candidate or phrase is outside the verified roster": self = .recovery
        case "Sync requires a pinned HTTPS or loopback origin": self = .server
        case "Different independent writer", "Missing replica for independent pin", "Missing retired writer",
             "New admission conflicts with the previous pin", "Roster does not extend pinned authority": self = .reconnect
        case "Invalid replica epoch", "Invalid roster session", "Reopen interrupted sync writer",
             "Roster changed during bootstrap", "Roster changed during reset", "Stale rotation writer",
             "Stale sync journal", "Stale writer", "The relay returned an older epoch.",
             "Bootstrap does not end at the verified roster.", "Membership changes require an active verified writer.",
             "No restored writer to replace.", "Restored writer identities changed.", "Restored writer changed": self = .retry
        case "A rotation needs the new epoch secret", "Acknowledgments are outside the verified roster",
             "Blob author not authorized by the roster", "Blob authorizing revision belongs to another epoch",
             "Blob names a future roster revision", "Blob outside authorized group or epoch",
             "Bootstrap does not extend the pinned roster", "Bootstrap does not match the signed roster.",
             "Bootstrap roster entry exceeds its limit", "Bootstrap roster page exceeds limits",
             "Checkpoint roster is outside the epoch", "Checkpoint upload changed", "Conflicting writer position",
             "Contradictory operation at writer position", "Damaged sync journal", "Dependency outside log epoch",
             "Duplicate journal entry", "Epoch exhausted", "Epoch is missing from the verified roster", "Epoch overflow",
             "Epoch secret does not match the verified relay key", "Exclusive checkpoint cut changed",
             "Expired checkpoint stage", "Frozen target exceeds the checkpoint tail budget",
             "Frozen target no longer matches the durable writer", "HPKE handoff authentication failed",
             "HPKE handoff seal failed", "Handoff address mismatch", "Handoff does not match its signed digest",
             "Handoff does not name the pinned genesis key", "Handoff keys do not match the signed verifiers",
             "Handoff list does not match the roster", "Handoff recipient mismatch",
             "Handoff supplies a different genesis key", "Historical checkpoint roster is outside the epoch",
             "History exclusion differs from signed roster", "Independent pins changed during re-enrollment",
             "Independent pins unavailable", "Independent state pin fences this database",
             "Independent sync pins are required", "Independent sync pins are unavailable",
             "Independent sync pins fence this incarnation", "Independent writer advance failed",
             "Initial publication requires a verified cut in the admitted incarnation",
             "Initial publication writer no longer matches its pins", "Invalid HPKE handoff plaintext",
             "Invalid checkpoint stage renewal", "Invalid durable writer state", "Invalid handoff key",
             "Invalid handoff recipient", "Invalid historical checkpoint scope", "Invalid independent sync pins",
             "Invalid journal key", "Invalid journal row", "Invalid manifest signer or parent",
             "Invalid membership manifest", "Invalid or changing bootstrap handoff", "Invalid pinned roster",
             "Invalid roster member count", "Invalid roster member order or identity", "Invalid roster revision count",
             "Invalid roster signer", "Invalid verified writer position", "Invalid writer generation",
             "Invalid writer positions", "Log checkpoint scope mismatch", "Log clock precedes its epoch base",
             "Log dependencies precede the installed checkpoint", "Membership receipt names a different roster entry",
             "Missing handoff predecessor", "Missing independent pins", "Missing pinned deletion evidence",
             "Missing replacement handoff", "Missing restored writer", "Missing state pin", "Missing stored writer proof",
             "Missing verified manifest", "Missing writer sequence",
             "New checkpoint does not prove absence of the uncertain append", "Pinned root mismatch",
             "Prior epoch key is required for detached proof", "Re-enrollment requires a fenced incarnation",
             "Re-enrollment requires a fenced writer", "Read roster is behind its independent pin",
             "Recovery capsule and verified roster disagree", "Relay committed a different checkpoint",
             "Relay head is behind or contradicts the verified checkpoint", "Relay head is outside the requested epoch",
             "Relay returned a different checkpoint", "Relay roster is behind or inconsistent with independent pins",
             "Relay stored a different checkpoint chunk", "Relay target does not cover the independent pin",
             "Relay target is inconsistent with the verified roster", "Replacement does not match the current roster",
             "Replacement does not match the current writer", "Replacement handoff is unavailable.",
             "Replacement history does not cover the independent pin",
             "Replacement identities or final head do not match the current roster",
             "Restored writer or independent anchor changed", "Retired checkpoint contradicts replayed streams",
             "Roster does not extend saved retirement", "Roster revision exhausted",
             "Roster scope or predecessor mismatch", "Roster signer is not active",
             "Rotation manifest does not use the signed clock floor", "Rotation receipt names a different roster entry",
             "Saved checkpoint cut changed", "Saved checkpoint disagrees with verified streams",
             "Sending is waiting for a checkpoint. The relay log limit is 1,024 entries or 8 MiB.",
             "Signed checkpoint disagrees with the locally verified cut",
             "Signed membership does not replace the confirmed writer", "Snapshot heads belong to another epoch",
             "Snapshot purpose, base or roster mismatch", "State pin changed during verification",
             "Sync writer generation exhausted", "Sync writer key mismatch",
             "The frozen rotation roster or heads changed.", "The new checkpoint is not available yet.",
             "The restored copy belongs to a different independently pinned group",
             "The restored writer's signing key is unavailable.",
             "The signed transition does not replace the confirmed writer",
             "This workspace already has independent pins for a different writer", "Transition does not match manifest",
             "Unauthorized state writer", "Unexpected epoch-base or recovery change", "Unexpected replacement handoff",
             "Unknown pinned incarnation", "Unknown roster action", "Unknown state writer", "Unknown writer dependency",
             "Unordered writer positions", "Unverified writer dependency",
             "Verified state does not match independent pins", "Waiting for a checkpoint signed by an active device.",
             "Waiting for a checkpoint to verify the previous publication lease.",
             "Workspace has no matching independent writer anchor", "Writer generation exhausted",
             "Writer incarnation changed", "Writer roster is behind its independent pin", "Writer sequence exhausted":
            self = .verification
        default: return nil
        }
    }

    package func message(pairing: Bool = false, automatic: Bool = false) -> String {
        switch self {
        case .membership where automatic:
            "Ararat couldn’t verify the list of devices. Ararat will retry automatically."
        case .membership, .retry, .changedCopy:
            "Ararat couldn’t confirm the latest changes with the sync server. Reopen Sync settings and try again."
        case .rotationReview, .devices: WorkspaceSyncStatus.devicesChanged
        case .pairing where pairing:
            "This Mac couldn’t finish pairing. Click Cancel Pairing, then create a new invitation on your other Mac."
        case .invitation:
            "Ararat couldn’t add this Mac to the group. Create a new invitation and try again."
        case .recovery:
            "Ararat couldn’t verify the recovery information. Check your recovery phrase and try again."
        case .server:
            "Ararat couldn’t use this sync server address. Check the HTTPS address with your operator and try again."
        case .reconnect:
            "This Mac’s sync data doesn’t match the group. Check Devices on another Mac, remove this Mac there, then pair it again."
        case .restored: "This Mac was restored from a backup. It can’t send edits yet. Review the replacement to reconnect this Mac."
        case .fenced: WorkspaceSyncStatus.restored
        case .removed:
            "This Mac was removed from the sync group. Your spaces, tabs and unsent edits stay on this Mac. To sync again, pair this Mac from another Mac in the group."
        case .replaced:
            "This Mac was replaced by a restored copy. Its workspace and unsent edits stay on this Mac. To sync again, pair it from another Mac."
        case .rejected:
            "Ararat couldn’t send this Mac’s edits. They’re still on this Mac. Click Retry to check again."
        case .verification, .invalidCopy, .changingPhrase, .pairing:
            "Ararat couldn’t verify the sync data. Keep a backup of this Mac and contact support."
        }
    }
}
