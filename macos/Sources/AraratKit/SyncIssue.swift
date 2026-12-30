package enum SyncIssue: Equatable {
    case membership, retry, rotationReview, devices, pairing, invitation, recovery, server, reconnect, verification
    case removed, replaced, restored, fenced, rejected, changingPhrase, changedCopy, invalidCopy, keychain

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
        case "Independent pins unavailable", _ where reason.hasPrefix("Could not read independent sync pins (")
            || reason.hasPrefix("Could not update independent sync pins ("): self = .keychain
        default:
            let words = reason.replacing(#/“[^”]*”/#, with: "")
            guard words.contains(#/(?i)\b(pins?|pinned|fence[ds]?|incarnations?|writers?|rosters?|epochs?|checkpoints?|manifests?|journals?|handoffs?|anchors?|lineages?)\b/#) else { return nil }
            self = .verification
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
        case .keychain: "Ararat couldn’t access this Mac’s sync data in Keychain. Your edits stay on this Mac. Unlock this Mac, then try again."
        case .verification, .invalidCopy, .changingPhrase, .pairing:
            "Ararat couldn’t verify the sync data. Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase."
        }
    }
}
