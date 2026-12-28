import AppKit
import CryptoKit
import Foundation
import OSLog
import Security
import Synchronization

enum SyncCredentialItem: String, CaseIterable {
    case group, pairing, rotation, replacement, recoveryCandidate, replicaRecovery, rejoin

    static let enrollment: [Self] = [.group, .pairing, .rotation, .replacement]
}

protocol SyncCredentialSlot {
    func contains(_ item: SyncCredentialItem) -> Bool
    func read(_ item: SyncCredentialItem) throws -> Data?
    func save(_ data: Data, as item: SyncCredentialItem) throws
    func remove(_ item: SyncCredentialItem) throws
}

extension SyncCredentialSlot {
    func hasSaved(_ item: SyncCredentialItem) -> Bool {
        guard contains(item) else { return false }
        do { return try read(item) != nil }
        catch { return true }
    }

    var activated: Bool { hasSaved(.group) }
    func read() throws -> Data? { try read(.group) }
    func save(_ data: Data) throws { try save(data, as: .group) }
}

struct KeychainSyncCredentials: SyncCredentialSlot {
    private let account: String
    private func marker(_ item: SyncCredentialItem) -> String {
        item == .group ? "sync-activated-" + account : "sync-pending-" + item.rawValue + "-" + account
    }

    init(path: String) {
        account = SyncAccounts(path: path).current
    }

    init(legacyAccount: String) {
        account = legacyAccount
    }

    func contains(_ item: SyncCredentialItem) -> Bool { UserDefaults.standard.bool(forKey: marker(item)) }

    private func query(_ item: SyncCredentialItem) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "net.iodine2.ararat.sync-credentials",
            kSecAttrAccount as String: item == .group ? account : account + "-" + item.rawValue,
            kSecAttrSynchronizable as String: false,
            kSecUseDataProtectionKeychain as String: true,
        ]
    }

    func read(_ item: SyncCredentialItem) throws -> Data? {
        var lookup = query(item)
        lookup[kSecReturnData as String] = true
        lookup[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: CFTypeRef?
        let status = SecItemCopyMatching(lookup as CFDictionary, &result)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = result as? Data else {
            throw CoreError.Store(message: "Could not read sync credentials (\(status)).")
        }
        return data
    }

    func save(_ data: Data, as item: SyncCredentialItem) throws {
        let query = query(item)
        let value = [kSecValueData as String: data]
        var status = SecItemUpdate(query as CFDictionary, value as CFDictionary)
        if status == errSecItemNotFound {
            var entry = query.merging(value) { _, value in value }
            entry[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(entry as CFDictionary, nil)
        }
        guard status == errSecSuccess else {
            throw CoreError.Store(message: "Could not save sync credentials (\(status)).")
        }
        UserDefaults.standard.set(true, forKey: marker(item))
    }

    func remove(_ item: SyncCredentialItem) throws {
        let status = SecItemDelete(query(item) as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else {
            throw CoreError.Store(message: "Could not remove pending sync credentials (\(status)).")
        }
        UserDefaults.standard.removeObject(forKey: marker(item))
    }
}

extension CoreError {
    public var storeMessage: String? {
        switch self {
        case .Sync(_, .groupBusy(let seconds)):
            SyncRotationLimit(retryAfter: seconds).groupBusyMessage
        case .Store(let message), .Sync(let message, _): message
        default: nil
        }
    }
}

public struct SyncReset: Sendable, Equatable {
    public let unfinished: Bool
    fileprivate let manifest: Data
    fileprivate let proof: Data?
}

public struct SyncRotationLimit: Codable, Sendable, Equatable {
    public let received: Date
    public let retryAt: Date?

    public init(retryAfter: UInt64?, received: Date = Date()) {
        self.received = received
        retryAt = retryAfter.flatMap { (1...86400).contains($0) ? received.addingTimeInterval(Double($0)) : nil }
    }

    public enum Operation {
        case remove(String)
        case changePhrase
        case recover
    }

    fileprivate var retryTime: String? {
        guard let retryAt else { return nil }
        let shown = Date(timeIntervalSinceReferenceDate: (retryAt.timeIntervalSinceReferenceDate / 60).rounded(.up) * 60)
        let sameDay = Calendar.current.isDate(received, inSameDayAs: shown)
        return shown.formatted(date: sameDay ? .omitted : .abbreviated, time: .shortened)
    }

    package var groupBusyMessage: String {
        let when = retryTime.map { "after \($0)." } ?? "in a few minutes. It can take up to 30 minutes."
        return "Another change to the sync group is still in progress. Your edits stay on this Mac. Try again \(when)"
    }

    public func message(for operation: Operation) -> String {
        let reason: String
        let retry: String
        if let time = retryTime {
            reason = "The sync server reached its daily limit."
            retry = "Try again after \(time)."
        } else {
            reason = "The sync server couldn’t complete the change."
            retry = "Try again later."
        }
        switch operation {
        case .remove(let name):
            return "“\(name)” wasn’t removed. \(reason) “\(name)” can keep syncing until you remove it. \(retry)"
        case .changePhrase:
            return "The recovery phrase wasn’t changed. \(reason) Your current phrase still works. \(retry)"
        case .recover:
            return "Recovery didn’t finish. \(reason) \(retry)"
        }
    }
}

public struct WorkspaceSyncStatus: Sendable {
    public enum Recovery: Sendable, Equatable {
        case idle, unavailable, pending, review, needsApproval(SyncInitialPreview, notRemoved: [Data]), installed, cancelled

        public var blocksSync: Bool {
            switch self {
            case .unavailable, .pending, .review, .needsApproval: true
            default: false
            }
        }
    }
    package static let changedReview = "This Mac or the sync group changed during your review. Check the updated merge before you approve it."
    package static let alreadyJoined = "This Mac has already joined the sync group. Resume recovery to finish setup."
    public fileprivate(set) var recovery: Recovery = .idle
    public fileprivate(set) var recoverySelection: SyncReplicaRecoverySelection?
    public fileprivate(set) var reviewedDeviceIDs: [Data] = []
    public struct Removal: Sendable, Equatable {
        public let selection: SyncReplicaRecoverySelection
        public let devices: [Data]
    }

    public var removal: Removal? {
        guard let selection = recoverySelection, !selection.lost.isEmpty else { return nil }
        return Removal(selection: selection, devices: reviewedDeviceIDs)
    }

    private static let recoveryPhraseMessages: [(raw: String, message: String)] = [
        ("Ararat couldn’t confirm whether this Mac joined. Resume recovery to check.",
         "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."),
        ("Unreadable sync record",
         "Ararat can’t read the unfinished recovery on this Mac. Enter your recovery phrase again to continue. Your edits stay on this Mac."),
    ]

    private static func recoveryPhraseMessage(_ error: String) -> String? {
        recoveryPhraseMessages.first { $0.raw == error || $0.message == error }?.message
    }

    public var offerNewPhrase: Bool {
        recovery == .pending && rotationLimit == nil &&
            error.flatMap { Self.recoveryPhraseMessage($0) } != nil
    }

    public fileprivate(set) var canCancelRecovery = false
    public fileprivate(set) var advancingRotation = false
    public fileprivate(set) var canCancelRotation = false
    public fileprivate(set) var rotationLost: [Data]?
    public fileprivate(set) var rotationLimit: SyncRotationLimit?
    public fileprivate(set) var reset: SyncReset?
    public fileprivate(set) var candidateReset: SyncReset?
    package var showsArchiveExpiry: Bool { active && !setupAvailable && !rosterDeparture && restoredWriter == nil }
    public var active = false
    public var publishing = false
    public var reviewingPublication = false
    public var setupAvailable = false
    public var membershipAvailable = false
    package static let invitationUnavailable = "This invitation is no longer valid. Click Cancel Pairing, then create a new invitation on your other Mac."
    fileprivate static let groupRetired = "The operator retired the old sync group. Your edits stay on this Mac. Choose Pair with another Mac to join the new group, or Start a New Sync Group… if you’re setting it up here."

    package var pairingWaitMessage: String? {
        guard !setupAvailable else { return nil }
        if !resumingPairing { return "Waiting for the other Mac." }
        return error == nil ? "Waiting for your other Mac to finish pairing." : nil
    }

    public var resumingPairing = false {
        didSet {
            if resumingPairing && canSetUp {
                canSetUp = false
                progress = "Checking…"
            }
        }
    }
    public fileprivate(set) var rotation: SyncReplicaRotation = .idle {
        didSet {
            switch rotation {
            case .pending(let lost):
                rotating = true
                if let lost { rotationLost = lost }
            case .installing: rotating = true
            case .idle, .unseen:
                rotating = false
                rotationLost = nil
            default: rotating = false
            }
        }
    }
    public var restoredWriter: SyncRestoredWriter?
    public fileprivate(set) var damage: SyncLocalDamage?
    package fileprivate(set) var phraseSaved = false
    fileprivate(set) var checkingDamage = false
    public var rotating = false {
        didSet { if rotating { canSetUp = false } }
    }
    public fileprivate(set) var replacementDevice: Data?
    public fileprivate(set) var replacementReason: String?
    public var replacing = false
    var sendLimit: SyncSendLimit?
    public var dailyLimit: SyncDailyLimit?
    public var retryAt: Date?
    var retryInitialPreview = false

    mutating func expireWait(at now: Date) -> Bool {
        var changed = false
        if let retryAt, retryAt <= now {
            self.retryAt = nil
            changed = true
        }
        if let limit = dailyLimit, limit.reset.map({ Double($0) <= now.timeIntervalSince1970 }) ?? changed {
            dailyLimit = nil
            changed = true
        }
        return changed
    }
    public var progress = "Checking…"
    enum CheckPurpose { case receive, recovery, replacement }
    var checkPurpose = CheckPurpose.receive
    var check: SyncCheckProgress?
    public static let restored = "This Mac was restored and can’t send edits yet"
    private var sendingStopped: Bool {
        authorizationRefused || (pending?.paused == true && restoredWriter == nil)
    }
    private var sendPaused: Bool {
        sendingStopped || resetReview != nil || reset != nil ||
            failureKind == .reviewRequired || restoredWriter != nil || rejected
    }
    public var checkingHistory: Bool { receiving && historyHeading != nil && reset == nil && !sendingStopped }
    public func waitingEdits(_ count: UInt64) -> String {
        let one = count == 1
        var text = one ? "1 edit waiting" : "\(count) edits waiting"
        if let items = pending?.items, items > count {
            text += " (\(items) tabs and folders left to send)"
        }
        guard checkingHistory, !sendPaused, !stalled else { return text }
        return text + (one ? ". It’ll be sent when the check finishes." : ". They’ll be sent when the check finishes.")
    }
    package var replacementCheckHeading: String? {
        checkPurpose == .replacement ? "Checking sync history…" : nil
    }
    var historyHeading: String? {
        guard let check else { return nil }
        switch checkPurpose {
        case .receive: return check.step == "short" ? nil : "Checking history…"
        case .recovery: return "Checking history for recovery…"
        case .replacement: return replacementCheckHeading
        }
    }
    public var historyDetail: String? {
        guard let check, historyHeading != nil else { return nil }
        let count = check.step != "proofs" && check.target > 0 && check.checked <= check.target
            ? "\(check.checked) of \(check.target) \(check.target == 1 ? "change" : "changes") checked." : nil
        let detail: String
        switch checkPurpose {
        case .receive:
            if check.step == "proofs" { return nil }
            detail = "You can quit Ararat or close your Mac. The check will continue from here."
        case .recovery:
            detail = "If you quit, you’ll need to enter your recovery phrase again. The check continues from here."
        case .replacement:
            return count
        }
        return [count, detail].compactMap { $0 }.joined(separator: " ")
    }
    fileprivate(set) var receiveStarted: ContinuousClock.Instant?
    public var receiving: Bool { receiving(at: .now) }
    func receiving(at now: ContinuousClock.Instant) -> Bool {
        receiveStarted.map { $0.duration(to: now) >= .seconds(3) } ?? false
    }
    public fileprivate(set) var resetReview: SyncResetReview?
    public fileprivate(set) var matched: String?
    public fileprivate(set) var profileRemovals: SyncProfileRemovals?
    public fileprivate(set) var profileRemovalsError: String?
    fileprivate struct Restores {
        var notice: SyncRestoreNotice?
        var notRemoved: [Data] = []
        var readError: String?
        var actionError: String?
        var busy = false
    }
    fileprivate var restores = Restores()
    public var notRemoved: [Data] {
        if case .needsApproval(_, let ids) = recovery { return ids }
        return recovery.blocksSync ? [] : restores.notRemoved
    }
    public var restoreNotice: SyncRestoreNotice? { restores.notice }
    public var restoreBusy: Bool { restores.busy }
    public var restoreError: String? { restores.actionError }
    public var restoreReadFailed: Bool { restores.readError != nil }
    public var restoreReadMessage: String? {
        guard let reason = restores.readError else { return nil }
        if error != nil && !checkingHistory && resetReview == nil { return nil }
        return restoreNotice == nil ? reason : "Couldn’t read restore notices. Reopen Sync settings to try again."
    }

    static func matchMessage(discarded: UInt64) -> String {
        let message = "This Mac could no longer verify all changes since it last finished syncing. This Mac has been updated to match your other Macs."
        return discarded == 0 ? message : message + " Unsent edits on this Mac were discarded."
    }

    public fileprivate(set) var updateNotice = false
    public fileprivate(set) var canSetUp = false
    public fileprivate(set) var canRejoin = false
    fileprivate var phraseCopy = false
    public var canStartNewGroup: Bool {
        damage == nil && !checkingDamage && !recovery.blocksSync && !resumingPairing && !setupAvailable
            && !receiving && !rotating && (canRejoin || restoredWriter != nil && phraseCopy)
    }
    public var lastVerified: Date?
    public var pending: SyncPending?
    fileprivate var showsPending: Bool { active && !setupAvailable && !publishing && reset == nil }
    public var deployment: SyncDeployment?
    public fileprivate(set) var groupID: Data?
    package static let devicesChanged = "Devices changed. Review the list again before continuing."
    package static func knownStatusMessage(_ error: String, rotating: Bool = false, recovery: Bool = false) -> String? {
        if recovery && error != "Invalid sync signature" { return recoveryPhraseMessage(error) }
        return switch error {
        case "Rotation review does not match verified roster":
            WorkspaceSyncStatus.devicesChanged
        case WorkspaceSyncStatus.historyConflict:
            "Sync stopped because this Mac’s history doesn’t match the group. Your edits stay on this Mac. To sync again, remove this Mac under Devices on another Mac, then click \(rotating ? "Resume" : "Retry") here."
        case "Reset verification failed", "Invalid reset root", "Invalid sync signature":
            "Ararat couldn’t verify the sync data from the server. Your edits stay on this Mac. Ararat will try again later."
        case "Invalid proposed transition":
            "Ararat couldn’t prepare this Mac’s edits to send. Your edits stay on this Mac. Click Retry. If this continues, remove this Mac under Devices on another Mac, then pair it again."
        case "Invalid collection floor":
            "This Mac can’t send edits because the sync server reported an older state. Your edits stay on this Mac. Ararat may be able to send them after 30 days. To sync sooner, set up another Mac with your recovery phrase and remove this Mac there."
        case "Waiting for deletion collection":
            "The sync server still has a deletion record for an item you imported again. Your edits stay on this Mac. Ararat will retry automatically."
        case "This sync incarnation is fenced", "Writer fenced":
            WorkspaceSyncStatus.restored
        case "Unsupported sync envelope version", "Relay returned HTTP 426":
            "Sync is paused. Update Ararat to continue."
        case "Finish syncing before showing the recovery phrase":
            "The recovery phrase changed again. Sync this Mac before showing it."
        case "Relay returned HTTP 507": "Sync server storage or write quota reached. Edits remain on this Mac."
        case "Relay returned HTTP 429": "The sync server is busy. Please retry later."
        case "Recovery phrase rejected":
            "The sync server didn’t accept this recovery phrase. Your edits stay on this Mac. If the phrase was changed on another Mac, enter the new one. If the phrase is correct, check this Mac’s date and time, then try again."
        case "Relay returned HTTP 401":
            "The sync server could not verify this Mac. Your edits stay on this Mac. Try again in five minutes. If this continues, check Devices on another Mac."
        case "Relay returned HTTP 403":
            "The sync server refused this Mac. It may have been removed from the group. Check Devices on another Mac. Your edits stay on this Mac."
        case "Signed roster no longer admits this device":
            "This Mac was removed from the sync group. Your spaces, tabs and unsent edits stay on this Mac. To sync again, pair this Mac from another Mac in the group."
        case "Writer sequence rejected":
            "Ararat couldn’t send this Mac’s edits. They’re still on this Mac. Click Retry to check again."
        case "Writer replaced":
            "This Mac was replaced by a restored copy. Its workspace and unsent edits stay on this Mac. To sync again, pair it from another Mac."
        case "Owner approval is for a different preview", "The local or remote inputs need a new preview approval":
            "The workspace changed. Choose Review Later, then open Review Workspace Merge and check your answers."
        case "Invalid schema-1 item membership", "Invalid record reference or membership clock at author's cut":
            "These tabs or link rules cannot be combined. Review your choices or undo the last change to the workspace, then try again."
        case "Expected fixed-width lowercase hex":
            "Ararat could not read a sync record. Update Ararat on both Macs and try again."
        case "Relay request failed":
            "Can’t reach the sync server. Check your internet connection and try syncing again."
        case "Pairing invitation expired", "The pairing invitation expired.":
            "The invitation expired. Create a new one on a Mac that already syncs, then try again."
        case "Invitation has already consumed its one pairing attempt":
            "This invitation was already used. Create a new invitation and try again."
        case "Invalid invitation":
            "The invitation is invalid. Create a new invitation and try again."
        case "Missing signed retirement":
            WorkspaceSyncStatus.keysReturned
        case "This workspace already has sync credentials or an approved pairing.", "Cannot cancel installed device":
            "The sync settings on this Mac changed. Check Sync settings before continuing. Your edits stay on this Mac."
        case "Sync must finish before adding another Mac":
            "Wait for sync to finish, then create a new invitation."
        case "Invalid invitation or eight-digit code":
            "Enter the eight-digit code shown on the other Mac."
        case "Pairing authentication failed",
             "Pairing failed. Check the code, and make sure both Macs have the latest version of Ararat. Then create a new invitation.":
            "Check the code. Update Ararat on both Macs, create a new invitation and enter its eight-digit code."
        case "Invalid English recovery phrase", "Recovery requires 24 words":
            "Check all 24 words of your recovery phrase and enter them in order."
        case "Local sync clock is ahead of relay time", "Snapshot clock is ahead of relay time":
            "Check the date and time on both Macs and try syncing again."
        default: nil
        }
    }

    package static let historyConflict = "Sync stopped because the history conflicts with this Mac. Edits are saved here."
    package static let keysMissing = "This Mac doesn’t have the sync keys for this data. This can happen after you move to a new Mac. Your spaces, tabs and unsent edits stay on this Mac. To sync again, pair this Mac from another Mac in the group, or join with a recovery phrase."
    package static let keysReturned = "This Mac’s previous sync settings are available again. Click Cancel Pairing to check them. Your unsent edits stay on this Mac."
    package var previousDevice: Data?
    package var earlierDevice: Data?
    package var phraseChanged = false
    public var devices: [SyncDeviceStatus] = [] {
        didSet {
            if let previousDevice, !devices.contains(where: { $0.id == previousDevice }) { self.previousDevice = nil }
            if let earlierDevice, !devices.contains(where: { $0.id == earlierDevice }) { self.earlierDevice = nil }
            if Set(oldValue.map(\.id)) != Set(devices.map(\.id)) { invitationNotice = nil }
        }
    }
    public var firstVerified: [Data: Date] = [:]
    public var epoch: UInt64 = 1
    public var pinsPresent: Bool?
    public var error: String? {
        didSet {
            failureKind = .other
            reviewReplacementAgain = false
            if recovery == .pending, let error,
               let message = Self.knownStatusMessage(error, recovery: true), error != message {
                self.error = message
            }
        }
    }
    package fileprivate(set) var reviewReplacementAgain = false
    package private(set) var failureKind: SyncFailureKind = .other

    mutating func recordFailure(_ error: Error, resetting: Bool = false) {
        self.error = (error as? CoreError)?.storeMessage ?? error.localizedDescription
        if rosterDeparture {
            rotation = .idle
            rotationLimit = nil
        }
        if case let CoreError.Sync(_, kind) = error {
            failureKind = kind
        } else if resetting {
            failureKind = .interruptedReset
        }
    }
    public fileprivate(set) var approvalNotice: String?
    public var invitationNotice: String?
    package fileprivate(set) var invitationFailure: String?

    mutating func recordInvitationFailure(_ error: Error, reason: String, candidate: String?, waiting: Bool) {
        if let candidate, devices.contains(where: { $0.id.map { String(format: "%02x", $0) }.joined() == candidate }) { return }
        switch error {
        case CoreError.Sync(_, .temporaryNetwork), CoreError.Sync(_, .temporaryDatabase), CoreError.Sync(_, .interruptedAdmission):
            break
        default:
            if !waiting {
                invitationFailure = reason
                return
            }
        }
        invitationNotice = "Pairing was interrupted. If the other Mac doesn’t appear under Devices, create a new invitation."
    }

    private var attempts: (first: Int64, since: ContinuousClock.Instant, count: Int)?
    public private(set) var stalled = false

    mutating func recordAttempt(first: Int64?, now: ContinuousClock.Instant = .now) {
        guard let first, first == pending?.first else {
            attempts = nil
            stalled = false
            return
        }
        guard let previous = attempts, previous.first == first else {
            attempts = (first, now, 1)
            stalled = false
            return
        }
        let count = previous.count + 1
        attempts = (first, previous.since, count)
        stalled = count >= 3 && previous.since.duration(to: now) >= .seconds(30)
    }

    private var rosterDeparture: Bool {
        error == "Signed roster no longer admits this device" || error == "Writer replaced" || error == Self.groupRetired
    }

    public var authorizationRefused: Bool {
        error == "Relay returned HTTP 401" || error == "Relay returned HTTP 403" || rosterDeparture
    }

    public var rejected: Bool {
        guard let error else { return false }
        if authorizationRefused { return true }
        guard error.hasPrefix("Relay returned HTTP "), let code = Int(error.suffix(3)) else { return false }
        return code == 507 || (400..<500).contains(code) && ![408, 409, 425, 429].contains(code)
    }

    fileprivate var resetInterrupted: Bool { failureKind == .interruptedReset }
    public var canRetry: Bool {
        if error == Self.invitationUnavailable { return false }
        if failureKind == .reviewRequired { return active && error == Self.historyConflict && receiveStarted == nil }
        if case .relayBusy = failureKind, retriesAutomatically { return false }
        if error != nil && (resumingPairing || active && failureKind == .other) {
            return receiveStarted == nil && retryAt == nil
        }
        return canRetryAutomatically
    }

    var canRetryAutomatically: Bool {
        retriesAutomatically && (receiveStarted == nil || resetInterrupted)
    }

    fileprivate var resetVerificationFailed: Bool {
        error == "Reset verification failed" || error == "Invalid reset root"
    }

    package var retriesAutomatically: Bool {
        guard restoredWriter == nil else { return false }
        switch failureKind {
        case .interruptedReset: return true
        case .relayBusy: return active || retryInitialPreview
        case .temporaryNetwork, .temporaryDatabase:
            return active && retryAt == nil && dailyLimit == nil &&
                pending?.paused != true
        case .other:
            return active && (resetVerificationFailed || error == "Conflicting membership manifest" || error == "Invalid roster transition" ||
                error == "Relay returned HTTP 409" || error == "Waiting for deletion collection")
        case .groupBusy, .relayLimit, .reviewRequired, .interruptedAdmission, .joinPending, .joinChanged, .replacementHistoryNotCovered: return false
        }
    }

    public var connectionStatus: String {
        if checkingDamage { return "Checking sync data on this Mac…" }
        if damage != nil { return "Sync can’t continue on this Mac" }
        if recoverySelection != nil { return "Review first sync" }
        if case .needsApproval = recovery { return "Review first sync" }
        if resetReview != nil { return "Sync stopped on this Mac" }
        if reset != nil || failureKind == .reviewRequired || rosterDeparture { return "Sync can’t continue on this Mac" }
        if restoredWriter?.removed == true && error == nil { return progress }
        if sendingStopped { return "Sending stopped" }
        if receiving {
            if let historyHeading { return historyHeading }
            if publishing { return "First sync" }
            return (pending?.queued ?? 0) > 0 ? "Waiting to send" : "Receiving edits…"
        }
        if progress == "Writer fenced" { return Self.restored }
        if dailyLimitMessage != nil || retryAt != nil || (retryInitialPreview && retriesAutomatically) {
            return "Waiting to send"
        }
        if let pending, restoredWriter == nil {
            if error == nil && !stalled {
                if !pending.reviews.isEmpty || pending.oversized + pending.dependent > 0 { return "Review unsent edits" }
                if pending.blocked > 0 && pending.queued + pending.sealed == 0 { return "Update Ararat" }
            }
            if pending.queued + pending.sealed > 0 {
                if rejected || stalled { return "Sending stopped" }
                if error != nil || pending.queued > 0 { return "Waiting to send" }
                return progress == "Sent" ? progress : "Waiting for confirmation"
            }
        }
        if progress == "Up to date" && (pending == nil || lastVerified == nil || error != nil || restoredWriter != nil) {
            return error == nil ? "Checking sync" : "Sync interrupted"
        }
        if error != nil && progress == "Checking…" { return "Sync interrupted" }
        if setupAvailable && !publishing && !active { return "Review Workspace Merge" }
        return active && error != nil || resetInterrupted ? "Sync interrupted" : progress
    }
    public var retryMessage: String? {
        guard let retryAt, !authorizationRefused else { return nil }
        let time = retryAt.formatted(date: .omitted, time: .standard)
        if error == nil, (pending?.queued ?? 0) > 0, dailyLimitMessage == nil, !sendPaused, !stalled {
            return "Next send at \(time)."
        }
        return "Ararat will try again at \(time)."
    }
    public var dailyLimitMessage: String? {
        guard !sendPaused else { return nil }
        if stalled && (sendLimit == .validation || sendLimit == .oversized) { return nil }
        if let sendLimit { return sendLimit.message() }
        guard let dailyLimit else { return nil }
        if let reset = dailyLimit.reset, Double(reset) <= Date().timeIntervalSince1970 { return nil }
        return dailyLimit.message()
    }

    public init() {}
}

public struct WorkspaceSyncInvite: Sendable {
    public let link: String
    public let code: String
    public let expires: Date
}

package struct SyncReviewDraft: Codable, Sendable {
    package let choices: String
    package let answers: Data

    package init(choices: String, answers: Data) {
        self.choices = choices
        self.answers = answers
    }

    package static func read(backup: String) -> Self? {
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: backup + ".review")),
              let draft = try? JSONDecoder().decode(Self.self, from: data),
              (try? JSONSerialization.jsonObject(with: Data(draft.choices.utf8))) is [String: Any],
              (try? JSONSerialization.jsonObject(with: draft.answers)) is [[String: Any]] else { return nil }
        return draft
    }

    package func save(backup: String) throws {
        let path = backup + ".review"
        let temporary = path + "." + UUID().uuidString
        let data = try JSONEncoder().encode(self)
        guard FileManager.default.createFile(atPath: temporary, contents: data, attributes: [.posixPermissions: 0o600]),
              rename(temporary, path) == 0 else {
            try? FileManager.default.removeItem(atPath: temporary)
            throw CoreError.Store(message: "Could not save your answers. Check available disk space and try again.")
        }
    }

    package static func discard(backup: String) throws {
        if unlink(backup + ".review") != 0 && errno != ENOENT {
            throw CoreError.Store(message: "Could not remove saved answers. Check the backup folder permissions and try again.")
        }
    }
}

public enum WorkspaceSyncEvent: Sendable {
    case status(WorkspaceSyncStatus)
    case preview(SyncInitialPreview, Data?, changed: Bool)
    case sponsorApproval(String)
    case joinApproval(String)
    case pairingFinished
    case phraseCreated
}

enum SyncPairPhase {
    case sponsorWait(SyncGroupAction, SyncPairingInvitation)
    case sponsorKe3(SyncGroupAction, SyncPairingInvitation)
    case sponsorCandidate(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel)
    case sponsorConfirm(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel, Data, String)
    case sponsorCommit(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel, String)
    case joinWait(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncPairingJoiner)
    case joinTarget(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel)
    case joinConfirm(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel, Data)
}

public final class WorkspaceSync: @unchecked Sendable {
    struct SavedGroup: Codable {
        var credentials: Data
        var backup: String
        let creator: Bool
        var replica: Bool? = nil
        var newProfiles: [String]? = nil
        var rotationLimit: SyncRotationLimit? = nil
        var replacement: Replacement? = nil
    }

    enum Cancellation: Codable {
        case pending(Data)
        case admitted(Data)

        func matches(_ saved: SavedGroup) throws -> Bool {
            switch self {
            case .admitted(let credentials): return credentials == saved.credentials
            case .pending(let device):
                let candidate = try SyncDeviceAction.restorePairingCredential(bytes: device).candidate()
                let id = try syncCredentialDevice(bytes: saved.credentials)
                return try syncCandidateCode(candidate: candidate) == id.map { String(format: "%02x", $0) }.joined()
            }
        }
    }

    private struct SavedPair: Codable {
        let replica: Bool
        let origin: String
        let generation: Data
        let operatorKey: Data
        let rendezvous: Data
        let device: Data
        let slot: Data
        let expires: UInt64
        let message: Data
        let backup: String
    }

    private let store: WorkspaceStore
    private let platform: any SyncPinsSlot
    private let slot: any SyncCredentialSlot
    private let path: String
    private let userData: URL?
    private let queue = DispatchQueue(label: "Ararat.sync")
    private let editQueued = Mutex(false)
    private let installed: () -> Void
    private var announcedInstalls: UInt64
    private let invitationLifetime: Duration
    @MainActor private var observers: [UUID: @MainActor @Sendable (WorkspaceSyncEvent) -> Void] = [:]
    @MainActor private var displayed = WorkspaceSyncStatus()
    @MainActor private var removalRead: Task<Void, Never>?
    @MainActor private var restoreRead: Task<Void, Never>?
    @MainActor private(set) var pendingRead: Task<Void, Never>?
    @MainActor private var progressRead: Task<Void, Never>?
    @MainActor private var pendingChanged = false
    private var status = WorkspaceSyncStatus()
    private var timer: DispatchSourceTimer?
    private var nextSync = ContinuousClock.now
    private var pace = SyncPace(now: .now)
    private var clockPace = SyncPace(now: .now)
    private var clockRead = false
    private var resumed = true
    private var synced = false
    private var scheduledSend: ContinuousClock.Instant?
    private var sendRetry: (retry: UInt64, send: UInt64, wall: Date, clock: ContinuousClock.Instant)?
    private var nextPair = ContinuousClock.now
    private var activity: SyncActivity?
    private var backup: String?
    private var creator = false
    private var genesis: (action: SyncGenesisAction, deployment: SyncDeployment)?
    private var checkNewGroup = true
    private var group: SyncGroupAction?
    private var pendingPreview: WorkspaceSyncEvent?
    private enum JoinStep {
        case preview(String, Data?)
        case install(SyncInitialPreview, String)
    }
    private var pendingJoin: JoinStep?
    private var joinChanges = 0
    private(set) var joinRetry = ContinuousClock.now
    private var reviewChanged = false
    private let restoreGroup: (@Sendable (Data, any SyncPlatform) throws -> SyncGroupAction)?
    private var visiblePairApproval: WorkspaceSyncEvent?
    private var pair: SyncPairPhase?
    private var pairDeadline: ContinuousClock.Instant?

    init(store: WorkspaceStore, path: String, platform: any SyncPinsSlot,
         slot: any SyncCredentialSlot, userData: URL? = nil, invitationLifetime: Duration = .seconds(299),
         restoreGroup: (@Sendable (Data, any SyncPlatform) throws -> SyncGroupAction)? = nil,
         installed: @escaping () -> Void) {
        self.store = store
        self.userData = userData
        self.path = path
        self.platform = platform
        self.slot = slot
        self.invitationLifetime = invitationLifetime
        self.restoreGroup = restoreGroup
        self.installed = installed
        announcedInstalls = store.syncInstallCount()
    }

    private func announceInstalls() {
        let installs = store.syncInstallCount()
        guard installs != announcedInstalls else { return }
        announcedInstalls = installs
        installed()
    }

    var isStarted: Bool { timer != nil }

    @MainActor public func startForApplication() {
        guard !isStarted else { return }
        activity = SyncActivity(sync: self)
        start()
    }

    func changeActivity(_ active: Bool, wake: Bool) {
        let now = ContinuousClock.now
        queue.async {
            if wake { self.resumed = true }
            self.pace.activity(active, at: now, wake: wake)
            self.clockPace.activity(active, at: now, wake: wake)
            self.tick()
        }
    }

    func networkRestored() {
        queue.async {
            guard self.pace.active else { return }
            self.pace.reconnected(at: .now)
            self.clockPace.reconnected(at: .now)
            self.tick()
        }
    }

    public func flushBeforeSuspension() {
        guard store.replicaActive() else { return }
        let done = DispatchSemaphore(value: 0)
        queue.async {
            self.tick(flush: true)
            done.signal()
        }
        _ = done.wait(timeout: .now() + .milliseconds(150))
    }

    public func start() {
        guard !isStarted else { return }
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now(), repeating: .seconds(1), leeway: .milliseconds(100))
        timer.setEventHandler { [weak self] in self?.tick() }
        self.timer = timer
        timer.resume()
    }

    deinit { timer?.cancel() }

    @MainActor public func observe(id: UUID = UUID(), _ receive: (@MainActor @Sendable (WorkspaceSyncEvent) -> Void)?) {
        let wasEmpty = observers.isEmpty
        observers[id] = receive
        if observers.isEmpty != wasEmpty { watchProgress() }
        guard let receive else { return }
        receive(.status(displayed))
        refreshDisplayedPending()
        refreshNotices()
        refreshProfileRemovals()
        queue.async {
            self.checkDisabled()
            let events = [self.pendingPreview, self.visiblePairApproval].compactMap { $0 }
            DispatchQueue.main.async {
                for event in events { self.observers[id]?(event) }
            }
        }
    }

    @MainActor private var archiveObservers: [UUID: @MainActor (Bool) -> Void] = [:]
    @MainActor private var removalRevision: UInt64 = 0
    @MainActor private var archiveRevision: UInt64 = 0

    @MainActor package func observeArchive(id: UUID, _ receive: (@MainActor (Bool) -> Void)?) {
        archiveObservers[id] = receive
        receive?(displayed.showsArchiveExpiry)
    }

    private typealias ArchiveReader = @MainActor @Sendable (SyncArchiveExpiry?) -> Bool
    private let waitingArchives = Mutex<Set<UUID>>([])
    @MainActor private var archiveReaders: [(id: UUID, window: String, show: ArchiveReader)] = []

    package func cancelArchiveRead(id: UUID) {
        _ = waitingArchives.withLock { $0.remove(id) }
    }

    @MainActor package func readArchiveExpiry(id: UUID, window: String, _ show: @escaping @MainActor @Sendable (SyncArchiveExpiry?) -> Bool) {
        guard waitingArchives.withLock({ $0.insert(id).inserted }) else { return }
        archiveReaders.append((id, window, show))
        if archiveReaders.count == 1 { readNextArchiveExpiry() }
    }

    @MainActor private func readNextArchiveExpiry() {
        let reader = archiveReaders[0]
        perform({ sync in
            guard sync.waitingArchives.withLock({ $0.remove(reader.id) != nil }),
                  sync.status.showsArchiveExpiry else { return nil as SyncArchiveExpiry? }
            return try sync.store.replicaArchiveExpiry(windowId: reader.window, nowMs: UInt64(Date.now.timeIntervalSince1970 * 1000))
        }) { [self] result in
            let expiry = try? result.get()
            if reader.show(expiry), let shown = expiry?.removed, shown > 0 {
                queue.async {
                    do { try self.store.dismissArchiveRemovals(shown: shown) }
                    catch { FileHandle.standardError.write(Data("ararat: could not dismiss Archive removals\n".utf8)) }
                }
            }
            archiveReaders.removeFirst()
            if !archiveReaders.isEmpty { readNextArchiveExpiry() }
        }
    }

    @MainActor private func refreshProfileRemovals() {
        removalRead?.cancel()
        removalRead = Task {
            let result = await Task.detached { [store] in
                Result { try store.syncProfileRemovals() }
            }.value
            guard !Task.isCancelled else { return }
            switch result {
            case .success(let notice):
                displayed.profileRemovals = notice
                displayed.profileRemovalsError = nil
            case .failure(let error):
                displayed.profileRemovalsError = message(error)
            }
            notify(.status(displayed))
        }
    }

    public func dismissProfileRemovals(through: Int64) throws {
        try store.dismissSyncProfileRemovals(through: through)
        DispatchQueue.main.async { self.refreshProfileRemovals() }
    }

    @MainActor private func refreshNotices() {
        restoreRead?.cancel()
        restoreRead = Task {
            let result = await Task.detached { [store] in
                Result { try store.replicaActive() ? store.replicaNotices() : nil }
            }.value
            guard !Task.isCancelled else { return }
            switch result {
            case .success(let notices):
                displayed.restores.notRemoved = notices?.notRemoved ?? []
                let notice = notices?.restore
                if notice?.first != displayed.restoreNotice?.first { displayed.restores.actionError = nil }
                displayed.restores.notice = notice
                displayed.restores.readError = nil
            case .failure(let error):
                displayed.restores.readError = message(error)
            }
            notify(.status(displayed))
        }
    }

    @MainActor public func beginRestore(_ notice: SyncRestoreNotice) -> Bool {
        guard !displayed.restoreBusy, !displayed.restoreReadFailed,
              displayed.restoreNotice?.first == notice.first else { return false }
        displayed.restores.busy = true
        displayed.restores.actionError = nil
        notify(.status(displayed))
        return true
    }

    @MainActor public func finishRestore(_ notice: SyncRestoreNotice, all: Bool, opened: Bool = true) {
        guard opened else {
            displayed.restores.busy = false
            displayed.restores.actionError = store.mostRecentSpace() == nil
                ? "Couldn’t open the tab. Create a space, then try again."
                : "Couldn’t open the tab. Try again."
            notify(.status(displayed))
            return
        }
        perform({ try $0.store.dismissReplicaRestores(first: notice.first, count: all ? notice.count : 1) }) { [self] result in
            displayed.restores.busy = false
            switch result {
            case .success(let next):
                restoreRead?.cancel()
                displayed.restores.notice = next
                displayed.restores.readError = nil
            case .failure(let error):
                displayed.restores.actionError = message(error)
            }
            notify(.status(displayed))
        }
    }

    public func dismissNotRemoved(_ devices: [Data]) throws {
        try store.dismissReplicaNotRemoved(devices: devices)
        DispatchQueue.main.async { self.refreshNotices() }
    }

    public func dismissMatch() throws {
        try store.dismissReplicaMatch()
        status.matched = nil
        emit(.status(status))
    }

    public func confirmReset(_ review: SyncResetReview) throws {
        defer {
            nextSync = .now
            pace.retry(at: nextSync)
            tick(force: true)
        }
        do {
            try store.confirmReplicaReset(review: review)
            status.resetReview = nil
        } catch CoreError.Sync(_, .reviewRequired) {
            return
        }
    }

    public func dismissUpdateNotice() throws {
        try store.dismissSyncUpdateNotice()
        status.updateNotice = false
        emit(.status(status))
    }

    private func checkDisabled() {
        guard recoveryChecked || (try? platform.recoveryRead() == nil) == true,
              !status.recovery.blocksSync, !slot.hasSaved(.replicaRecovery), !status.resumingPairing, !store.replicaActive(),
              ![SyncCredentialItem.group, .pairing, .rotation].contains(where: slot.hasSaved) else { return }
        guard status.damage == nil, !findMissingDatabase(), !status.canSetUp else { return }
        let previous = status
        status = WorkspaceSyncStatus()
        status.error = previous.error
        status.updateNotice = (try? store.syncUpdateNotice()) == true
        status.canSetUp = true
        status.progress = "Sync is off"
        emit(.status(status))
    }

    public func perform<T: Sendable>(_ action: @escaping @Sendable (WorkspaceSync) throws -> T,
                                     complete: @escaping @MainActor @Sendable (Result<T, Error>) -> Void) {
        queue.async {
            let result = Result { try action(self) }
            DispatchQueue.main.async { complete(result) }
        }
    }

    private func emit(_ event: WorkspaceSyncEvent) {
        DispatchQueue.main.async { self.display(event) }
    }

    @MainActor private func display(_ event: WorkspaceSyncEvent) {
        if case .status(var next) = event {
            if !next.showsPending || (next.restoredWriter == nil) != (displayed.restoredWriter == nil) {
                next.pending = nil
            } else if displayed.showsPending {
                next.pending = displayed.pending
            }
            pendingRead?.cancel()
            pendingRead = nil
            let recovered = next.recovery == .installed && displayed.recovery != .installed
            let changed = next.receiveStarted != displayed.receiveStarted
            if !changed { next.check = displayed.check }
            if next.canSetUp && !store.replicaActive() {
                restoreRead?.cancel()
            } else {
                next.restores = displayed.restores
            }
            next.profileRemovals = displayed.profileRemovals
            next.profileRemovalsError = displayed.profileRemovalsError
            let installs = store.syncInstallCount()
            if installs != removalRevision && !observers.isEmpty {
                removalRevision = installs
                refreshProfileRemovals()
            }
            let revision = store.archiveInstallCount()
            let archiveChanged = next.showsArchiveExpiry != displayed.showsArchiveExpiry || revision != archiveRevision
            displayed = next
            archiveRevision = revision
            if archiveChanged {
                for receive in archiveObservers.values { receive(next.showsArchiveExpiry) }
            }
            refreshDisplayedPending()
            if changed { watchProgress() }
            if (recovered || (changed && next.receiveStarted == nil)) && !observers.isEmpty {
                refreshNotices()
            }
            notify(.status(displayed))
        } else {
            notify(event)
        }
    }

    @MainActor private func watchProgress() {
        progressRead?.cancel()
        progressRead = nil
        guard !observers.isEmpty, let start = displayed.receiveStarted else {
            displayed.check = nil
            return
        }
        progressRead = Task { [weak self] in
            try? await Task.sleep(until: start + .seconds(3), clock: .continuous)
            guard !Task.isCancelled else { return }
            if let self { self.notify(.status(self.displayed)) }
        }
    }

    @MainActor private func notify(_ event: WorkspaceSyncEvent) {
        for observer in observers.values { observer(event) }
    }

    private var admissionSlot: SyncCredentialItem { slot.hasSaved(.rejoin) ? .rejoin : .group }

    private func finishRejoin() throws {
        guard let data = try slot.read(.rejoin) else { return }
        let saved = try JSONDecoder().decode(SavedGroup.self, from: data)
        guard try store.replicaInstalled(bytes: saved.credentials) else { throw invalid("Rejoining is incomplete.") }
        try slot.installAdmission(saved)
        try slot.remove(.rejoin)
        status.canRejoin = false
    }

    private var savedGroup: SavedGroup {
        get throws {
            guard let data = try slot.read(admissionSlot) else { throw invalid("Device credentials are unavailable.") }
            return try JSONDecoder().decode(SavedGroup.self, from: data)
        }
    }

    private func keysMissing() throws -> Bool {
        try store.replicaActive() && slot.read(.group) == nil && slot.read(.rejoin) == nil
            && platform.pinRead() == nil && store.missingKeyWriter() != nil
    }

    private func retiredAfterReplacement(_ approved: Replacement?) throws -> Bool {
        guard try store.replicaRetired() && !pairingKeysReturned() else { return false }
        guard let approved else { return true }
        return try store.activeReplicaReplacement() != approved.newDevice
    }

    private func pairingKeysReturned() throws -> Bool {
        guard store.replicaActive() else { return false }
        if try slot.read(.group) == nil {
            guard try platform.pinRead() != nil else { return false }
            if slot.hasSaved(.pairing), try slot.read(.rejoin) == nil { return true }
        }
        return try store.movedPairing()
    }

    private func checkPairingKeys() throws {
        guard try pairingKeysReturned() else { return }
        status.resumingPairing = true
        if let data = try slot.read(.group) {
            let saved = try JSONDecoder().decode(SavedGroup.self, from: data)
            do {
                try verifyRetirement(saved.credentials)
                return
            } catch CoreError.Store("Relay returned HTTP 404") {}
        }
        closePreview()
        status.setupAvailable = false
        status.error = WorkspaceSyncStatus.keysReturned
        emit(.status(status))
        throw invalid(WorkspaceSyncStatus.keysReturned)
    }

    private func canRejoinGroup() throws -> Bool {
        if try keysMissing() { return true }
        return try status.error != WorkspaceSyncStatus.keysMissing && retiredAfterReplacement((try? savedGroup)?.replacement)
    }

    private func resumeRetirement() throws -> Bool {
        do {
            if try store.replicaRetired() { return true }
        } catch CoreError.Store("Recovery already installed") {}
        guard store.replicaActive(), let data = try slot.read(.group) else { return false }
        if slot.hasSaved(.rejoin), (try? store.replicaInstalled(bytes: savedGroup.credentials)) == true { return false }
        let saved = try JSONDecoder().decode(SavedGroup.self, from: data)
        try verifyRetirement(saved.credentials)
        return true
    }

    private var retiredGroup: Data?

    private func verifyRetirement(_ credentials: Data) throws {
        try store.verifyGroupRetirement(credentials: credentials, platform: platform)
        retiredGroup = try store.savedGroupId()
    }

    private func invalid(_ message: String) -> CoreError { .Store(message: message) }

    private func mappedRecoveryError(_ error: Error) -> Error {
        guard status.recovery == .pending, let message = status.error,
              message != (error as? CoreError)?.storeMessage else { return error }
        return invalid(message)
    }

    private func message(_ error: Error) -> String {
        (error as? CoreError)?.storeMessage ?? error.localizedDescription
    }

    public func workspaceChanged() {
        let enqueue = editQueued.withLock { queued in
            if queued { return false }
            queued = true
            return true
        }
        if enqueue {
            queue.async {
                self.editQueued.withLock { $0 = false }
                self.tick(edited: true)
            }
        }
        DispatchQueue.main.async {
            guard self.displayed.showsPending else { return }
            if let pending = self.displayed.pending, pending.queued == 0, pending.sealed == 0, pending.reviews.isEmpty {
                self.displayed.pending = nil
            }
            self.notify(.status(self.displayed))
            self.refreshDisplayedPending()
        }
    }

    @MainActor private func refreshDisplayedPending() {
        guard displayed.showsPending, !observers.isEmpty else { return }
        pendingChanged = true
        guard pendingRead == nil else { return }
        pendingRead = Task {
            repeat {
                pendingChanged = false
                let restored = displayed.restoredWriter != nil
                let pending = await Task.detached { [store] () -> SyncPending? in
                    guard let counts = try? store.replicaPending() else { return nil }
                    if restored { return Self.replicaPending(counts.replacementEdits, items: 0, sealed: 0) }
                    return Self.replicaPending(counts.edits, items: counts.items, sealed: counts.sealed)
                }.value
                guard !Task.isCancelled else { return }
                if pendingChanged { continue }
                if pending?.first != displayed.pending?.first { displayed.recordAttempt(first: nil) }
                displayed.pending = pending
                notify(.status(displayed))
            } while pendingChanged
            pendingRead = nil
        }
    }

    private func pairingFailed(_ error: Error, candidate: String? = nil, now start: ContinuousClock.Instant = .now) {
        let now = max(start, .now)
        let reason = message(error)
        if reason == "Local edits changed during sync. Try again." {
            nextSync = now
            pace.retry(at: nextSync)
            emit(.status(status))
            return
        }
        let jitter = Double.random(in: 0...3)
        let deadline: ContinuousClock.Instant
        if case let CoreError.Sync(_, .relayBusy(seconds)) = error {
            deadline = pace.relayBusy(seconds, at: now, jitter: jitter)
        } else if case CoreError.Sync(_, .temporaryNetwork) = error {
            deadline = pace.connectionFailed(at: now, jitter: jitter)
        } else {
            deadline = pace.failed(reason, at: now, jitter: jitter)
        }
        if status.active && !status.resumingPairing {
            status.recordInvitationFailure(error, reason: reason, candidate: candidate, waiting: !pace.ready(at: now))
        } else {
            status.recordFailure(error)
        }
        status.membershipAvailable = false
        nextSync = reason == "Relay request failed" ? now : deadline
        status.retryInitialPreview = status.resumingPairing && status.setupAvailable && pace.retryAfter > now
        if pace.retryAfter > now && (status.active || status.resumingPairing) {
            status.retryAt = Date().addingTimeInterval(TimeInterval(now.duration(to: pace.retryAfter).components.seconds + 1))
        }
        emit(.status(status))
    }

    private func nextBackup() throws -> String {
        let directory = URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("Sync Backups")
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        return directory.appendingPathComponent(UUID().uuidString + ".sqlite").path
    }

    private var recoveryChecked = false
    private var recoveryAction: (any SyncReplicaRecoveryProtocol)?
    private var recoverySelection: SyncReplicaRecoverySelection?
    private var recoveryBackup: String?
    private var recoveryReview: SyncReplicaRecoveryReview?
    private var recoveryProfiles: [String] = []

    private func requireNoRecovery() throws {
        guard recoveryAction == nil, !status.recovery.blocksSync, try platform.recoveryRead() == nil else {
            throw invalid("Finish recovery first.")
        }
    }

    private func recoveryTick() -> Bool {
        guard !recoveryChecked || slot.contains(.replicaRecovery) || status.recovery.blocksSync else { return false }
        do {
            guard try platform.recoveryRead() != nil else {
                recoveryChecked = true
                if status.recovery.blocksSync {
                    status = WorkspaceSyncStatus()
                    emit(.status(status))
                }
                return slot.hasSaved(.replicaRecovery)
            }
            if !recoveryChecked || !status.recovery.blocksSync {
                let limit = try slot.recoveryRecord()?.limit
                recoveryChecked = true
                status = WorkspaceSyncStatus()
                status.recovery = .pending
                status.rotationLimit = limit
                publishRecovery()
            }
        } catch {
            recoveryChecked = false
            if !status.recovery.blocksSync { status.recovery = .unavailable }
            status.recordFailure(error)
            publishRecovery()
            return true
        }
        if status.recovery == .pending && status.rotationLimit == nil && status.error == nil {
            try? resumeRecovery()
        }
        return true
    }

    private func publishRecovery() {
        status.canCancelRecovery = status.recovery != .unavailable && status.recovery.blocksSync && (try? store.canCancelReplicaRecovery(platform: platform)) == true
        emit(.status(status))
    }

    private func recoveryFailure(_ error: Error) throws {
        if case CoreError.Sync(_, .joinChanged) = error {
            closePreview()
            status.recovery = .review
            status.error = WorkspaceSyncStatus.changedReview
            publishRecovery()
            throw invalid(WorkspaceSyncStatus.changedReview)
        }
        status.recordFailure(error)
        defer { publishRecovery() }
        if case CoreError.Sync(_, .relayLimit(let seconds)) = error {
            let limit = SyncRotationLimit(retryAfter: seconds)
            status.rotationLimit = limit
            try slot.saveRecoveryLimit(limit)
        }
    }

    public func resumeRecovery() throws { try resumeRecovery(nil) }

    private func resumeRecovery(_ approval: SyncInitialApproval?, cancel: Bool = false) throws {
        if !recoveryChecked || !status.recovery.blocksSync {
            guard try platform.recoveryRead() != nil else { throw invalid("Recovery changed.") }
            status.rotationLimit = try slot.recoveryRecord()?.limit
            recoveryChecked = true
        }
        defer { announceInstalls() }
        status.error = nil
        status.recovery = .pending
        do {
            let retry = status.rotationLimit != nil
            if retry {
                try slot.saveRecoveryLimit(nil)
                status.rotationLimit = nil
            }
            status.canCancelRecovery = false
            emit(.status(status))
            var previous = try keysMissing() ? store.missingKeyWriter() : nil
            var returned: Data?
            if let record = try slot.recoveryRecord() {
                let current = try slot.read(.group)
                if record.previous == current {
                    _ = try? resumeRetirement()
                }
                if let current, try store.movedPairing() {
                    let saved = try JSONDecoder().decode(SavedGroup.self, from: current)
                    let id = try syncCredentialDevice(bytes: saved.credentials)
                    guard saved.replica == true, record.previous == nil || record.previous == current,
                          try store.missingKeyWriter() == id
                            || store.replicaInstalled(bytes: saved.credentials) else {
                        throw invalid("Sync credentials changed.")
                    }
                    previous = id
                    returned = saved.credentials
                    if record.previous == nil {
                        let updated = RecoveryRecord(previous: current, plan: record.plan)
                        try slot.save(JSONEncoder().encode(updated), as: .replicaRecovery)
                    }
                }
            }
            let earlier = cancel ? nil : earlierEntry()
            let step: SyncReplicaRecoveryStep
            if cancel { step = try store.cancelReplicaRecovery(previous: returned, platform: platform) }
            else if retry { step = try store.retryReplicaRecovery(platform: platform) }
            else { step = try store.advanceReplicaRecovery(approval: approval, platform: platform) }
            switch step {
            case .pending: break
            case .cancelled:
                closePreview()
                status = WorkspaceSyncStatus()
                status.recovery = .cancelled
            case .review:
                if try platform.recoveryRead() == nil {
                    closePreview()
                    status = WorkspaceSyncStatus()
                    markRetired()
                    status.error = "Signed roster no longer admits this device"
                } else {
                    status.recovery = .review
                }
            case .needsApproval(let initial, let ids): status.recovery = .needsApproval(initial, notRemoved: ids)
            case .installed:
                status = WorkspaceSyncStatus()
                status.previousDevice = previous
                status.earlierDevice = earlier
                status.recovery = .installed
                resumed = true
                nextSync = .now
                group = nil
                closePreview()
                status.rotation = try store.replicaRotationStatus(bytes: savedGroup.credentials)
            }
            publishRecovery()
        } catch {
            try recoveryFailure(error)
            throw mappedRecoveryError(error)
        }
    }

    public func cancelRecovery() async throws {
        try await withCheckedThrowingContinuation { continuation in
            perform({ try $0.cancelOnQueue() }, complete: { continuation.resume(with: $0) })
        }
    }

    private func cancelOnQueue() throws {
        if case .needsApproval = status.recovery { throw invalid(WorkspaceSyncStatus.alreadyJoined) }
        guard status.canCancelRecovery, try store.canCancelReplicaRecovery(platform: platform) else {
            publishRecovery()
            throw invalid(status.error == WorkspaceSyncStatus.alreadyJoined ? WorkspaceSyncStatus.alreadyJoined : "Resume recovery to check.")
        }
        try resumeRecovery(nil, cancel: true)
    }

    public func beginRecovery(phrase: String, deployment: SyncDeployment) throws -> SyncReplicaRecoveryReview {
        try beginRecovery { try startReplicaRecovery(phrase: phrase, deployment: deployment, platform: platform) }
    }

    func beginRecovery(_ start: () throws -> any SyncReplicaRecoveryProtocol) throws -> SyncReplicaRecoveryReview {
        guard pair == nil, !slot.hasSaved(.pairing), !slot.hasSaved(.rejoin),
              try canRejoinGroup() || (!store.replicaActive() && !slot.activated),
              try platform.recoveryRead() == nil || status.recovery == .review || status.offerNewPhrase ||
                (status.recovery == .pending && status.error != nil && status.rotationLimit == nil && !status.canCancelRecovery) else {
            throw invalid("Finish the previous change first.")
        }
        closePreview()
        let started = beginFirstFetch(.recovery)
        defer { endFirstFetch(started) }
        recoveryAction = try start()
        do { return try reviewRecovery(lost: []) }
        catch { closePreview(); throw error }
    }

    private func currentRecoveryBackup() throws -> String {
        if let path = recoveryBackup, try store.replicaBackupMatches(path: path) { return path }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        recoveryBackup = path
        return path
    }

    private func checkPreviousRecovery(_ error: Error) throws {
        if case CoreError.Sync(_, .joinChanged) = error {
            if try platform.recoveryRead() != nil { try recoveryFailure(error) }
            closePreview()
            throw invalid(WorkspaceSyncStatus.changedReview)
        }
        guard status.recovery.blocksSync, let message = (error as? CoreError)?.storeMessage else { return }
        switch message {
        case "Finish the pending recovery first":
            closePreview()
            status.recovery = .pending
            status.error = WorkspaceSyncStatus.alreadyJoined
            publishRecovery()
            throw error
        case "Signed roster no longer admits this device":
            closePreview()
            try resumeRecovery()
            throw error
        default: return
        }
    }

    public func reviewRecovery(lost: [Data], choices: String = "{}") throws -> SyncReplicaRecoveryReview {
        guard let recoveryAction else { throw invalid("Recovery changed.") }
        let review: SyncReplicaRecoveryReview
        do {
            review = try recoveryAction.preview(backup: currentRecoveryBackup(), choices: choices, lost: lost, platform: platform)
        } catch {
            try checkPreviousRecovery(error)
            throw error
        }
        if let previous = recoveryReview, previous.devices != review.devices {
            closePreview()
            throw invalid("Devices changed. Review the list again before continuing.")
        }
        recoveryReview = review
        recoverySelection = SyncReplicaRecoverySelection(lost: lost, keep: [], reviewed: review.removals)
        return review
    }

    public func reviewRecoveryMerge(keep: [Data]) throws {
        guard let review = recoveryReview, var selection = recoverySelection else { throw invalid("Recovery changed.") }
        selection.keep = keep
        recoverySelection = selection
        showPreview(review.initial, answers: nil)
    }

    private func refreshRecovery(choices: String, answers: Data?) throws {
        let initial: SyncInitialPreview
        if let selection = recoverySelection {
            let next = try reviewRecovery(lost: selection.lost, choices: choices)
            guard next.removals == selection.reviewed else {
                closePreview()
                throw invalid("Devices changed. Review the list again before continuing.")
            }
            recoverySelection = selection
            initial = next.initial
        } else {
            initial = try store.previewRecoveredMerge(backup: currentRecoveryBackup(), choices: choices, platform: platform)
        }
        showPreview(initial, answers: answers)
    }

    private static func recoveryDirectories(_ choices: String) throws -> [String] {
        struct Bindings: Decodable { var directories: [String: String]? }
        return Array((try JSONDecoder().decode(Bindings.self, from: Data(choices.utf8)).directories ?? [:]).values)
    }

    private func approveRecovery(_ preview: SyncInitialPreview, choices: String, selection: SyncReplicaRecoverySelection?) throws {
        guard preview.readiness, let path = recoveryBackup,
              case .preview(let shown, _, _) = pendingPreview, shown == preview else { throw invalid("Recovery changed.") }
        guard try store.replicaBackupMatches(path: path) else {
            reviewChanged = true
            return try refreshRecovery(choices: choices, answers: nil)
        }
        let names = try Self.recoveryDirectories(choices)
        try checkProfiles(names, existing: recoveryProfiles)
        recoveryProfiles = names
        let approval = SyncInitialApproval(backup: path, approval: preview.approval, choices: choices, creator: false)
        if let action = recoveryAction, let selection {
            do {
                guard try !store.replicaActive() || canRejoinGroup() else { throw invalid("Recovery changed.") }
                try action.confirm(workspace: store, approval: approval, selection: selection, platform: platform)
            } catch {
                if case CoreError.Sync(_, .joinChanged) = error, try platform.recoveryRead() == nil {
                    reviewChanged = true
                    return try refreshRecovery(choices: choices, answers: nil)
                }
                try checkPreviousRecovery(error)
                if try platform.recoveryRead() != nil {
                    closePreview()
                    status = WorkspaceSyncStatus()
                    status.recovery = .pending
                    try recoveryFailure(error)
                    throw mappedRecoveryError(error)
                }
                throw error
            }
            closePreview()
            status = WorkspaceSyncStatus()
            status.recovery = .pending
            publishRecovery()
        } else {
            closePreview()
            try resumeRecovery(approval)
        }
    }

    public func retry() {
        guard !status.recovery.blocksSync else { return }
        guard status.failureKind != .reviewRequired || status.canRetry, status.error != nil || ContinuousClock.now >= pace.writesAfter else { return }
        if status.resumingPairing && (!store.replicaActive() || slot.hasSaved(.rejoin)) && slot.activated && !slot.hasSaved(.pairing) {
            guard ContinuousClock.now >= pace.retryAfter else { return }
            pace.retry(at: .now)
            do {
                if let step = pendingJoin { try advanceJoin(step) }
                else { try resumePreview() }
            } catch { pairingFailed(error) }
            return
        }
        nextSync = .now
        pace.retry(at: nextSync)
        tick(force: true)
    }

    @discardableResult private func expirePairing() -> Bool {
        guard let deadline = pairDeadline, ContinuousClock.now >= deadline else { return false }
        switch pair {
        case .joinWait, .joinTarget, .joinConfirm:
            stopPairing()
            pairingFailed(invalid("The pairing invitation expired."))
        default:
            status.invitationNotice = "The pairing invitation expired. If the other Mac showed an error, update Ararat on both Macs and create a new invitation."
            stopPairing()
        }
        return true
    }

    package func receiveBeforeImport(until deadline: ContinuousClock.Instant,
                                     completion: @escaping @MainActor @Sendable (Bool) -> Void) {
        queue.async {
            guard ContinuousClock.now < deadline else { return }
            var progress: SyncReplicaProgress?
            self.tick(force: true) { progress = $0 }
            let retry = progress == nil ? self.pace.retryAfter : self.scheduledSend
            if let retry, retry > .now, retry < deadline {
                Task {
                    try await Task.sleep(until: retry, clock: .continuous)
                    self.receiveBeforeImport(until: deadline, completion: completion)
                }
                return
            }
            let current = progress == .current && ContinuousClock.now < deadline
            DispatchQueue.main.async { completion(current) }
        }
    }

    func tick(flush: Bool = false, force: Bool = false, edited: Bool = false, now: ContinuousClock.Instant = .now,
              afterPoll: (SyncReplicaProgress) -> Void = { _ in }) {
        defer { announceInstalls() }
        defer { readArchiveClock(at: max(now, .now)) }
        guard !recoveryTick(), status.damage == nil else { return }
        expirePairing()
        if status.expireWait(at: Date()) { emit(.status(status)) }
        guard pace.ready(at: now) else { return }
        let heartbeat = now >= nextPair
        if heartbeat { nextPair = now + .seconds(5) }
        if heartbeat, damageUnread, findDamage() { return }
        func sendDue() -> Bool { scheduledSend.map { now >= $0 && now >= pace.writesAfter } ?? false }
        let due = status.active && (now >= pace.receive || now >= pace.edit || sendDue() || edited)
        guard heartbeat || force || flush || due else { return }
        if pair != nil, heartbeat || force {
            do { try advancePair() }
            catch {
                if case .joinTarget = pair, message(error) == "Unexpected CBOR tuple length" {
                    pair = nil
                    pairDeadline = nil
                    status.resumingPairing = true
                    pairingFailed(error)
                    return
                }
                interruptPairing(error)
            }
        }
        if slot.hasSaved(.pairing) {
            guard status.error != WorkspaceSyncStatus.invitationUnavailable, ContinuousClock.now >= nextSync else { return }
            do { try resumePairing() } catch { pairingFailed(error) }
            return
        }
        if slot.hasSaved(.rejoin) {
            guard force || now >= nextSync else { return }
            do {
                try checkPairingKeys()
                if try resumeRetirement() {
                    if let step = pendingJoin {
                        guard now >= joinRetry else { return }
                        try advanceJoin(step, now: now)
                    } else if !status.setupAvailable {
                        status.resumingPairing = true
                        status.setupAvailable = true
                        status.active = false
                        status.error = nil
                        status.retryAt = nil
                        emit(.status(status))
                    }
                    return
                }
                try finishRejoin()
            } catch {
                if message(error) == WorkspaceSyncStatus.keysReturned {
                    nextSync = now + .seconds(60)
                    return
                }
                if (try? store.replicaRetired()) == true || !findDamage(after: error) {
                    pairingFailed(error, now: now)
                }
                return
            }
        }
        if store.replicaActive() {
            if checkNewGroup {
                do {
                    if try finishNewGroup() { return }
                    checkNewGroup = false
                    if status.canRejoin || status.restoredWriter != nil { emit(.status(status)) }
                } catch {
                    if status.damage == nil {
                        var failure = status
                        failure.recordFailure(error)
                        emit(.status(failure))
                    }
                    return
                }
            }
            if pair == nil, status.error == WorkspaceSyncStatus.keysMissing,
               (try? slot.read() != nil || platform.pinRead() != nil) == true {
                status = WorkspaceSyncStatus()
            }
            if status.canRejoin || status.restoredWriter != nil { return }
            let installedGroup = try? savedGroup
            if installedGroup == nil, (try? keysMissing()) == true {
                markRetired()
                status.error = WorkspaceSyncStatus.keysMissing
                emit(.status(status))
                return
            }
            if !status.active, !force, let saved = installedGroup, !saved.creator, saved.replacement == nil,
               let pending = try? store.pendingReplicaInstallation(),
               pending == (try? store.replicaWriterIdentity(bytes: saved.credentials).device), (try? platform.pinRead() == nil) == true {
                status.resumingPairing = true
                status.setupAvailable = true
                status.error = "The installation was interrupted. Click Retry to finish it."
                emit(.status(status))
                return
            }
            if !status.active || installedGroup?.replacement != nil,
               let saved = installedGroup, (try? retiredAfterReplacement(saved.replacement)) == true {
                markRetired()
                status.error = retiredGroup != nil && retiredGroup == status.groupID ? WorkspaceSyncStatus.groupRetired
                    : (try? store.replicaWriterIdentity(bytes: saved.credentials).removed) == true
                    ? "Signed roster no longer admits this device" : "Writer replaced"
                emit(.status(status))
                return
            }
            if let saved = installedGroup, let approved = saved.replacement {
                status.replacementReason = approved.reason
                do {
                    fenceWriter(try store.replicaWriterIdentity(bytes: saved.credentials), successor: approved.newDevice)
                } catch { if force || status.error != message(error), !findDamage(after: error) { status.recordFailure(error) } }
                emit(.status(status))
                return
            }
            if status.resetReview != nil && !force && !edited { return }
            guard force || status.error == nil || status.rotationLimit != nil || status.canRetryAutomatically else { return }
            guard now >= nextSync, force || flush || !status.active || due || pace.failures > 0 else { return }
            let receive = !status.active || force || now >= pace.receive || pace.failures > 0 || status.resetReview != nil
            do {
                pace.checked(at: now)
                if !resumed, status.resetReview == nil, edited || (!receive && scheduledSend == nil), try store.replicaPending().edits > 0 {
                    let delay = try store.scheduleReplica(bytes: savedGroup.credentials, platform: platform, resumed: false)
                    scheduledSend = delay.map { now + .seconds(Double($0)) }
                    if sendRetry != nil, let scheduledSend {
                        pace.writesAfter = min(pace.writesAfter, scheduledSend)
                    }
                }
                guard receive || sendDue() || (flush && scheduledSend != nil) else { return }
                afterPoll(try tickReplica(at: now, flush: flush, periodic: !flush && !force && now >= pace.poll))
                emit(.status(status))
            } catch {
                guard replicaFailure(error) != nil else {
                    emit(.status(status))
                    return
                }
                switch status.failureKind {
                case let .relayBusy(seconds):
                    let finished = max(now, ContinuousClock.now)
                    nextSync = pace.relayBusy(seconds, at: finished, jitter: Double.random(in: 0...3))
                    status.retryAt = Date().addingTimeInterval(TimeInterval(finished.duration(to: nextSync).components.seconds + 1))
                case .temporaryNetwork, .temporaryDatabase:
                    nextSync = now
                    _ = pace.connectionFailed(at: now, jitter: Double.random(in: 0...3))
                case .other where status.resetVerificationFailed:
                    nextSync = pace.failed(status.error, at: max(now, .now), jitter: Double.random(in: 0...3))
                case .other where status.retriesAutomatically:
                    pace.received(at: max(now, .now), jitter: 0)
                    nextSync = pace.receive
                default:
                    pace.failures = 0
                }
                emit(.status(status))
            }
            return
        }
        if findMissingDatabase() { return }
        if slot.activated, let saved = try? savedGroup, saved.replica == true {
            if let step = pendingJoin {
                guard now >= joinRetry else { return }
                do { try advanceJoin(step, now: now) } catch { pairingFailed(error, now: now) }
            } else if !status.setupAvailable {
                status.resumingPairing = !saved.creator && (try? platform.pinRead() == nil) == true
                status.setupAvailable = true
                status.canSetUp = false
                status.progress = "Review the updated preview"
                emit(.status(status))
            }
            return
        }
        checkDisabled()
    }

    private func readArchiveClock(at now: ContinuousClock.Instant) {
        guard !clockRead, pair == nil, now >= pace.receive, pace.ready(at: now), clockPace.ready(at: now),
              store.replicaActive() else { return }
        let credentials: Data?
        do { credentials = try localCredentials() } catch { return }
        do {
            try store.readArchiveClock(credentials: credentials, platform: platform)
            clockRead = true
        } catch CoreError.Sync(_, .temporaryNetwork) {
            _ = clockPace.connectionFailed(at: max(now, .now), jitter: Double.random(in: 0...3))
        } catch {
            var delay: UInt64?
            if case CoreError.Sync(_, .relayBusy(let seconds)) = error { delay = seconds }
            _ = clockPace.relayBusy(delay, at: max(now, .now), jitter: Double.random(in: 0...3))
        }
    }

    package struct ReplacementRequired: Error {}

    private var pinsAbsent = false
    private var damageUnread = false

    private func findMissingDatabase() -> Bool {
        guard !pinsAbsent, pair == nil, !store.replicaActive(), let absent = try? platform.pinRead() == nil else { return false }
        pinsAbsent = absent
        return !absent && findDamage()
    }

    private func findDamage(after error: Error) -> Bool {
        if case CoreError.Sync(_, let kind) = error, kind != .other { return false }
        return !message(error).hasPrefix("Relay ") && findDamage()
    }

    private func findDamage() -> Bool {
        guard let damage = try? localDamage() else { return false }
        if pair != nil || status.resumingPairing { stopPairing() }
        closePreview()
        markRetired()
        status.canRejoin = false
        status.canSetUp = false
        status.rotation = .idle
        status.rotationLimit = nil
        status.resetReview = nil
        status.retryAt = nil
        status.error = nil
        status.damage = damage
        emit(.status(status))
        return true
    }

    private func localDamage() throws -> SyncLocalDamage? {
        damageUnread = true
        try requireNoRecovery()
        let pairing = try slot.read(.pairing)
        let rejoin = try slot.read(.rejoin)
        let pin = try platform.pinRead()
        let credentials = try localCredentials()
        damageUnread = false
        guard pairing == nil, rejoin == nil || pin != nil else { return nil }
        status.phraseSaved = (try? credentials.map { try syncSavedPhrase(bytes: $0) }) != nil
        status.checkingDamage = true
        emit(.status(status))
        defer {
            status.checkingDamage = false
            emit(.status(status))
        }
        return try store.replicaDamage(credentials: credentials)
    }

    private func localCredentials() throws -> Data? {
        guard let data = try slot.read(.rejoin) ?? slot.read(.group) else { return nil }
        return (try? JSONDecoder().decode(SavedGroup.self, from: data))?.credentials ?? data
    }

    public func repairSync(_ approved: SyncLocalDamage) throws {
        guard status.damage == approved else { throw invalid("The sync data changed.") }
        do {
            if try localDamage() == approved { try removeDamage(approved) }
        } catch {
            if (try? localDamage()) != approved {
                status.damage = nil
                status.active = true
                status.recordFailure(error)
            }
            emit(.status(status))
            throw error
        }
        status.damage = nil
        group = nil
        resumed = true
        nextSync = .now
        pace.retry(at: nextSync)
        emit(.status(status))
        tick(force: true)
    }

    private func removeDamage(_ damage: SyncLocalDamage) throws {
        if damage != .position {
            for item in [SyncCredentialItem.recoveryCandidate, .replacement, .rotation, .group, .rejoin] { try slot.remove(item) }
        }
        guard try store.repairReplica(credentials: damage == .position ? localCredentials() : nil, approved: damage) else { return }
        if damage == .position, let data = try slot.read(.rejoin) {
            try slot.installAdmission(JSONDecoder().decode(SavedGroup.self, from: data))
            try slot.remove(.rejoin)
        }
        try platform.removePins()
    }

    private func replicaFailure(_ error: Error) -> Error? {
        if findDamage(after: error) { return nil }
        if ["Relay generation changed", "Relay returned HTTP 403"].contains(message(error)),
           (try? acceptRetirement(savedGroup.credentials)) != nil {
            status.error = WorkspaceSyncStatus.groupRetired
            return nil
        }
        if (try? retiredAfterReplacement(nil)) == true {
            markRetired()
        } else if message(error) == "Restored sync writer" {
            do {
                let old = try store.replicaWriterIdentity(bytes: savedGroup.credentials)
                fenceWriter(old, successor: nil)
                return nil
            } catch {
                status.recordFailure(error)
                return error
            }
        }
        if status.groupID == nil { status.groupID = try? store.savedGroupId() }
        status.recordFailure(error)
        return error
    }

    @discardableResult
    private func tickReplica(at now: ContinuousClock.Instant, flush: Bool, periodic: Bool) throws -> SyncReplicaProgress {
        status.membershipAvailable = false
        status.active = true
        status.setupAvailable = false
        status.canSetUp = false
        status.receiveStarted = now
        emit(.status(status))
        defer {
            announceInstalls()
            status.receiveStarted = nil
        }
        let previous = sendRetry
        let previousDate = status.retryAt
        sendRetry = nil
        status.retryAt = nil
        var saved = try savedGroup
        guard saved.replica == true else { throw invalid("Device credentials are unavailable.") }
        guard saved.replacement == nil else { throw invalid("Finish replacing this Mac first.") }
        defer { if periodic { pace.polled(at: max(now, .now)) } }
        if resumed {
            status.rotation = try store.replicaRotationStatus(bytes: saved.credentials)
            status.rotationLimit = status.rotating ? saved.rotationLimit : nil
            if case .pending = status.rotation {
                status.canCancelRotation = try store.canCancelReplicaRotation(bytes: saved.credentials)
            }
            _ = try store.scheduleReplica(bytes: saved.credentials, platform: platform, resumed: true)
            resumed = false
        }
        var rotations = 0
        var cycle = try store.runReplicaSync(bytes: saved.credentials, platform: platform, periodic: periodic, flush: flush)
        while case .rotated(let credentials) = cycle.progress {
            saved.credentials = credentials
            saved.rotationLimit = nil
            status.rotationLimit = nil
            try slot.save(JSONEncoder().encode(saved))
            status.rotation = .installing
            rotations += 1
            status.devices = []
            group = nil
            if rotations >= 3 {
                throw CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork)
            }
            cycle = try store.runReplicaSync(bytes: credentials, platform: platform, periodic: periodic, flush: flush)
        }
        if status.rotation == .installing || !synced && status.rotating {
            status.rotation = try store.replicaRotationStatus(bytes: saved.credentials)
            if !status.rotating {
                status.canCancelRotation = false
                status.rotationLimit = nil
            }
        }
        status.groupID = cycle.group
        if cycle.progress == .current { synced = true }
        status.matched = cycle.matched.map(WorkspaceSyncStatus.matchMessage)
        status.resetReview = nil
        status.pending = Self.replicaPending(cycle.pending, items: cycle.pendingItems, sealed: cycle.sealed)
        status.sendLimit = cycle.limit
        if cycle.progress == .current, rotations > 0 || Set(status.devices.map(\.id)) != Set(cycle.devices) {
            group = nil
            let verified = try requireGroup()
            let devices = try verified.replicaDevices()
            guard Set(devices.map(\.id)) == Set(cycle.devices) else {
                throw CoreError.Sync(message: "The verified group changed. Review the workspace again.", kind: .reviewRequired)
            }
            status.devices = devices
            status.deployment = verified.deployment()
            status.epoch = verified.epochNumber()
            recordAdmissionDates(devices)
        }
        if status.resumingPairing { stopPairing() }
        status.pinsPresent = true
        status.membershipAvailable = cycle.progress == .current
        status.error = nil
        let finished = max(now, ContinuousClock.now)
        pace.checked(at: finished)
        pace.received(at: finished, jitter: 0)
        nextSync = finished
        switch cycle.progress {
        case .current:
            status.approvalNotice = nil
            scheduledSend = nil
            pace.writesAfter = finished
            status.lastVerified = Date()
            status.progress = cycle.pending == 0 ? "Up to date" : "Waiting to send"
        case let .wait(retryAt, relayNow):
            let sending = cycle.limit == nil && cycle.pending > cycle.sealed
            let send = sending ? cycle.nextSendSeconds ?? retryAt : retryAt
            if !sending || previous?.retry != retryAt || retryAt <= relayNow || pace.writesAfter <= finished {
                pace.waitForReplica(retryAt: retryAt, relayNow: relayNow, at: finished)
            }
            if cycle.limit == nil {
                let wall = Date()
                let clock = ContinuousClock.now
                if sending, let previous, previous.send == send, send > relayNow, let previousDate,
                   abs(wall.timeIntervalSince(previous.wall) - Double(previous.clock.duration(to: clock).components.seconds)) < 2 {
                    status.retryAt = previousDate
                } else {
                    status.retryAt = wall.addingTimeInterval(Double(max(send, relayNow) - relayNow))
                }
                if sending { sendRetry = (retryAt, send, wall, clock) }
            }
            scheduledSend = pace.writesAfter
            status.progress = "Waiting to send"
        case .review(let review):
            scheduledSend = nil
            status.resetReview = review
        case .rotated:
            break
        }
        return cycle.progress
    }

    private static func replicaPending(_ count: UInt64, items: UInt64, sealed: UInt64) -> SyncPending {
        SyncPending(items: items, visitsOnly: false, visitsFirst: false, queued: count - sealed, sealed: sealed, oversized: 0,
                    blocked: 0, dependent: 0, examples: [], first: nil, paused: false)
    }

    private func requireGroup() throws -> SyncGroupAction {
        if let group { return group }
        var saved = try savedGroup
        guard saved.replica == true else { throw invalid("Device credentials are unavailable.") }
        let existing: SyncGroupAction
        if let restoreGroup {
            existing = try restoreGroup(saved.credentials, platform)
        } else if !saved.creator && (!store.replicaActive() || slot.hasSaved(.rejoin)) {
            existing = try store.restoreReplicaJoin(bytes: saved.credentials, platform: platform)
            let credentials = try existing.credentialBytes()
            if credentials != saved.credentials {
                saved.credentials = credentials
                try slot.save(JSONEncoder().encode(saved), as: admissionSlot)
            }
        } else {
            existing = try restoreReplicaGroup(bytes: saved.credentials, platform: platform)
        }
        backup = saved.backup
        creator = saved.creator
        group = existing
        return existing
    }

    public func preflight() throws -> String { try store.initialSyncPreflight() }

    package func localSyncRows() throws -> String { try store.localSyncRows() }

    package func keptHere(kind: String, id: String) -> Bool {
        (try? store.syncKeptHere(kind: kind, id: id)) == true
    }

    package func includeLocal(_ selected: String, approval: String?) throws -> String {
        let review = try store.includeLocal(selected: selected, approval: approval)
        if approval != nil { workspaceChanged() }
        return review
    }

    private func previousCredentials() throws -> Data? {
        try requireNoRecovery()
        guard status.canStartNewGroup, pair == nil, pendingJoin == nil,
              try slot.read(.pairing) == nil, try slot.read(.rejoin) == nil,
              try slot.read(.replicaRecovery) == nil else { throw invalid("Finish the current sync operation first.") }
        if try keysMissing() { return nil }
        let saved = try savedGroup
        guard saved.replica == true, try status.restoredWriter != nil || retiredAfterReplacement(saved.replacement) else {
            throw invalid("This Mac can’t start a new group.")
        }
        return saved.credentials
    }

    private func stagedCreator() throws -> SavedGroup? {
        guard let data = try slot.read(.recoveryCandidate),
              let saved = try? JSONDecoder().decode(SavedGroup.self, from: data),
              saved.creator, saved.replica == true,
              (try? syncCredentialDevice(bytes: saved.credentials)) != nil else { return nil }
        return saved
    }

    public func prepareNewGroup(deployment: SyncDeployment) throws -> SyncProvision {
        let credentials = try previousCredentials()
        if let genesis, genesis.deployment == deployment, try store.replicaBackupMatches(path: genesis.action.backupPath()) {
            return genesis.action.provisionApproval()
        }
        let action = try store.prepareNewGroup(deployment: deployment, credentials: credentials,
                                               backup: nextBackup(), staged: stagedCreator()?.credentials,
                                               creation: slot.read(.replacement))
        genesis = (action, deployment)
        return action.provisionApproval()
    }

    private func stageCreation(_ text: String) throws -> (SyncGenesisAction, SyncDeployment, Data) {
        guard let (action, deployment) = genesis else { throw invalid("Create a new request first.") }
        let proof = try decodeSyncProof(proof: text)
        let approved = try action.approveNewGroup(deployment: deployment, proof: proof)
        let saved = SavedGroup(credentials: approved.credentials, backup: action.backupPath(), creator: true, replica: true)
        try slot.save(approved.creation, as: .replacement)
        try slot.save(JSONEncoder().encode(saved), as: .recoveryCandidate)
        checkNewGroup = true
        return (action, deployment, proof)
    }

    public func startNewGroup(proof: String) throws {
        let credentials = try previousCredentials()
        let (action, deployment, proof) = try stageCreation(proof)
        do {
            try action.startNewGroup(workspace: store, credentials: credentials, deployment: deployment,
                                     proof: proof, platform: platform)
        } catch {
            if try finishNewGroup() { return }
            throw error
        }
        guard try finishNewGroup() else { throw invalid("Couldn’t finish setting up sync. Try again.") }
    }

    private func finishNewGroup() throws -> Bool {
        guard let saved = try stagedCreator() else { return false }
        do {
            guard try store.finishNewGroup(credentials: saved.credentials) else { return false }
        } catch {
            if (try? store.replicaDamage(credentials: saved.credentials)) != nil { _ = findDamage(after: error) }
            throw error
        }
        try slot.installAdmission(saved)
        checkNewGroup = false
        genesis = nil
        group = nil
        backup = nil
        creator = false
        refreshedReplacement = nil
        scheduledSend = nil
        sendRetry = nil
        resumed = true
        synced = false
        pace = SyncPace(now: .now)
        nextSync = .now
        status = WorkspaceSyncStatus()
        status.active = true
        status.groupID = try? store.savedGroupId()
        status.progress = "Waiting to send"
        announceInstalls()
        DispatchQueue.main.async {
            self.restoreRead?.cancel()
            self.removalRead?.cancel()
            self.displayed.restores = .init()
            self.displayed.profileRemovals = nil
            self.displayed.profileRemovalsError = nil
        }
        emit(.status(status))
        emit(.phraseCreated)
        return true
    }

    private func requireNewGroup() throws {
        try requireNoRecovery()
        _ = try slot.read()
        guard !store.replicaActive() && !slot.activated && !slot.hasSaved(.pairing) else { throw invalid("This workspace already has sync credentials or an approved pairing.") }
    }

    public func prepareCreate(deployment: SyncDeployment, choices: String) throws -> SyncProvision {
        try requireNewGroup()
        if let genesis, genesis.deployment == deployment { return genesis.action.provisionApproval() }
        let action = try store.prepareCreation(deployment: deployment, backup: nextBackup(), choices: choices,
                                               staged: stagedCreator()?.credentials, creation: slot.read(.replacement))
        genesis = (action, deployment)
        return action.provisionApproval()
    }

    public func importProof(_ text: String, choices: String) throws -> SyncInitialPreview {
        try requireNewGroup()
        let (action, deployment, proof) = try stageCreation(text)
        let group = try action.confirmReplicaProvision(operatorKey: deployment.operator, proof: proof, platform: platform)
        creator = true
        backup = action.backupPath()
        return try preparePreview(group, choices: choices)
    }

    private func preparePreview(_ action: SyncGroupAction, choices: String) throws -> SyncInitialPreview {
        if backup == nil {
            let path = try nextBackup()
            try store.initialSyncBackup(path: path)
            backup = path
        }
        guard let backup else { throw invalid("The local backup is unavailable.") }
        let saved = SavedGroup(credentials: try action.credentialBytes(), backup: backup, creator: creator, replica: true)
        if !creator { try checkPairingKeys() }
        let destination: SyncCredentialItem = try !creator && store.replicaRetired() ? .rejoin : .group
        guard creator || !store.replicaActive() || destination == .rejoin else { throw invalid(WorkspaceSyncStatus.keysReturned) }
        try slot.save(JSONEncoder().encode(saved), as: destination)
        if creator {
            try slot.remove(.replacement)
            try slot.remove(.recoveryCandidate)
            genesis = nil
        } else {
            try slot.remove(.pairing)
        }
        group = action
        status.dailyLimit = nil
        pace.writesAfter = .now
        if pace.retryAfter <= .now { status.retryAt = nil }
        status.setupAvailable = true
        status.canSetUp = false
        status.progress = "Checking…"
        emit(.status(status))
        return try preview(choices: choices)
    }

    public func resumePreview() throws {
        if case .needsApproval(let initial, _) = status.recovery {
            reviewChanged = true
            let choices = try Self.recoveredChoices(initial)
            recoveryProfiles = try Self.recoveryDirectories(choices)
            return try refreshRecovery(choices: choices, answers: nil)
        }
        let draft = try SyncReviewDraft.read(backup: savedGroup.backup)
        try refreshPreview(choices: draft?.choices ?? "{}", answers: draft?.answers)
    }

    private static func recoveredChoices(_ initial: SyncInitialPreview) throws -> String {
        let json = try JSONSerialization.jsonObject(with: Data(initial.previewJson.utf8)) as? [String: Any]
        let data = try JSONSerialization.data(withJSONObject: json?["choices"] ?? [:])
        return String(decoding: data, as: UTF8.self)
    }

    public func refreshPreview(choices: String, answers: Data?) throws {
        if recoveryAction != nil || status.recovery.blocksSync {
            return try refreshRecovery(choices: choices, answers: answers)
        }
        try advanceJoin(.preview(choices, answers))
    }

    private func advanceJoin(_ step: JoinStep, now: ContinuousClock.Instant = .now) throws {
        if slot.hasSaved(.rejoin) { try checkPairingKeys() }
        pendingJoin = nil
        status.retryInitialPreview = false
        do {
            switch step {
            case let .preview(choices, answers):
                _ = try preview(choices: choices, answers: answers)
            case let .install(preview, choices):
                pendingPreview = nil
                try installPreview(preview, choices: choices)
            }
        } catch {
            try deferJoin(step, error, now: max(now, .now))
            return
        }
        if status.resumingPairing {
            status.retryAt = nil
            status.error = nil
            emit(.status(status))
        }
    }

    private func deferJoin(_ step: JoinStep, _ error: Error, now: ContinuousClock.Instant) throws {
        guard !creator, status.setupAvailable else { throw error }
        switch error {
        case CoreError.Sync(_, .joinChanged):
            group = nil
            guard joinChanges < 3 else {
                joinChanges = 0
                throw error
            }
            joinChanges += 1
            joinRetry = now + .seconds(5)
            switch step {
            case let .install(_, choices):
                let draft = try SyncReviewDraft.read(backup: savedGroup.backup)
                pendingJoin = .preview(choices, draft?.answers)
                reviewChanged = true
            case .preview:
                pendingJoin = step
                if pendingPreview != nil { reviewChanged = true }
            }
            nextPair = joinRetry
            return
        case CoreError.Sync(_, .joinPending):
            status.retryAt = nil
            status.error = nil
            nextPair = .now
            emit(.status(status))
        case CoreError.Sync(_, .relayBusy), CoreError.Sync(_, .temporaryNetwork):
            pairingFailed(error, now: now)
        default:
            group = nil
            throw error
        }
        pendingJoin = step
    }

    private func beginFirstFetch(_ purpose: WorkspaceSyncStatus.CheckPurpose = .receive) -> Bool {
        guard status.receiveStarted == nil else { return false }
        status.checkPurpose = purpose
        status.receiveStarted = .now
        emit(.status(status))
        return true
    }

    private func endFirstFetch(_ started: Bool) {
        guard started else { return }
        status.checkPurpose = .receive
        status.receiveStarted = nil
        emit(.status(status))
    }

    public func preview(choices: String, answers: Data? = nil) throws -> SyncInitialPreview {
        let started = beginFirstFetch()
        defer { endFirstFetch(started) }
        let group = try requireGroup()
        var saved = try savedGroup
        if try !store.replicaBackupMatches(path: saved.backup) {
            let refreshed = try nextBackup()
            try store.initialSyncBackup(path: refreshed)
            let previous = saved.backup
            if answers != nil || choices != "{}" {
                try SyncReviewDraft(choices: choices, answers: answers ?? Data("[]".utf8)).save(backup: refreshed)
            }
            saved.backup = refreshed
            try slot.save(JSONEncoder().encode(saved), as: admissionSlot)
            backup = refreshed
            try SyncReviewDraft.discard(backup: previous)
        }
        let backup = saved.backup
        let preview = if saved.creator {
            try group.replicaPreview(backup: backup, choices: choices, platform: platform)
        } else {
            try group.joinReplicaPreview(workspace: store, backup: backup, choices: choices, platform: platform)
        }
        if answers != nil || choices != "{}" {
            let review = try JSONSerialization.jsonObject(with: Data(preview.previewJson.utf8)) as? [String: Any]
            guard let current = review?["choices"] else { throw invalid("Open Review Workspace Merge to try again.") }
            let data = try JSONSerialization.data(withJSONObject: current)
            try SyncReviewDraft(choices: String(decoding: data, as: UTF8.self),
                                answers: answers ?? Data("[]".utf8)).save(backup: backup)
        }
        showPreview(preview, answers: answers)
        return preview
    }

    private func showPreview(_ preview: SyncInitialPreview, answers: Data?) {
        joinChanges = 0
        joinRetry = .now
        if let recoverySelection, let recoveryReview {
            status.recoverySelection = recoverySelection
            status.reviewedDeviceIDs = recoveryReview.devices.map(\.id)
            emit(.status(status))
        }
        let event = WorkspaceSyncEvent.preview(preview, answers, changed: reviewChanged)
        pendingPreview = event
        emit(event)
    }

    public func discardRecoveryInput() {
        if recoveryAction != nil && pendingPreview == nil { closePreview() }
    }

    public func closePreview() {
        if status.recoverySelection != nil {
            status.recoverySelection = nil
            status.reviewedDeviceIDs = []
            emit(.status(status))
        }
        recoveryAction = nil
        recoverySelection = nil
        recoveryReview = nil
        recoveryBackup = nil
        joinChanges = 0
        joinRetry = .now
        reviewChanged = false
        pendingPreview = nil
        pendingJoin = nil
        status.retryInitialPreview = false
        if !creator { group = nil }
    }

    private func checkProfiles(_ names: [String], existing: [String]) throws {
        guard !names.isEmpty else { return }
        guard let userData else { throw invalid("The browser profile folder is unavailable.") }
        let registered = store.snapshot(windowId: "").profileDirectories + store.blockedProfileDirectories()
        for name in names {
            if existing.contains(name) {
                try SyncProfileDirectory.resume(name, in: userData, registered: registered)
            } else {
                try SyncProfileDirectory.create(name, in: userData, registered: registered)
            }
        }
    }

    public func approvePreview(_ preview: SyncInitialPreview, choices: String, removal: WorkspaceSyncStatus.Removal? = nil) throws {
        guard removal == status.removal, recoverySelection == status.recoverySelection,
              removal == nil || removal?.devices == recoveryReview?.devices.map(\.id) else {
            throw invalid("Devices changed. Review the list again before continuing.")
        }
        reviewChanged = false
        if recoveryAction != nil || status.recovery.blocksSync {
            return try approveRecovery(preview, choices: choices, selection: removal?.selection ?? recoverySelection)
        }
        try advanceJoin(.install(preview, choices))
    }

    private func installPreview(_ preview: SyncInitialPreview, choices: String) throws {
        let started = beginFirstFetch()
        defer { endFirstFetch(started) }
        guard preview.readiness, let backup else { throw invalid("Resolve the preview choices first.") }
        let group = try requireGroup()
        var saved = try savedGroup
        struct Bindings: Decodable { var directories: [String: String]? }
        let bindings = try JSONDecoder().decode(Bindings.self, from: Data(choices.utf8))
        let names = Array((bindings.directories ?? [:]).values)
        let existing = saved.newProfiles ?? []
        if let userData {
            for name in names where !existing.contains(name) {
                try SyncProfileDirectory.reserve(name, in: userData)
            }
        }
        if !names.isEmpty || saved.newProfiles != nil {
            saved.newProfiles = names.isEmpty ? nil : names
            try slot.save(JSONEncoder().encode(saved), as: admissionSlot)
        }
        try checkProfiles(names, existing: existing)
        defer {
            announceInstalls()
            if store.replicaActive(), !slot.hasSaved(.rejoin), (try? platform.pinRead()) != nil {
                if status.resumingPairing { stopPairing() }
                pendingPreview = nil
                status.setupAvailable = false
                status.active = true
                status.canRejoin = false
                status.retryAt = nil
                status.deployment = group.deployment()
                status.groupID = try? store.savedGroupId()
                status.error = nil
                status.progress = "Waiting to send"
                nextSync = .now
                emit(.status(status))
                if creator { emit(.phraseCreated) }
            }
        }
        let previous = try slot.hasSaved(.rejoin) && slot.read(.group) == nil ? store.missingKeyWriter() : nil
        let earlier = earlierEntry()
        try group.installReplica(workspace: store, backup: backup, approval: preview.approval,
                                 choices: choices, platform: platform)
        try finishRejoin()
        if !creator {
            for item in [SyncCredentialItem.replacement, .recoveryCandidate] { try? slot.remove(item) }
        }
        status.previousDevice = previous
        status.earlierDevice = earlier
    }

    public struct CopyReset: Sendable, Codable, Equatable {
        public let revision: UInt64
        public let edits: UInt64
        public let pinPresent: Bool
    }

    public struct Replacement: Sendable, Codable, Equatable {
        public let reset: CopyReset?
        fileprivate static let tooOld = "This copy of your data is too old to catch up with the sync group."
        public var reason: String? { reset == nil ? nil : Self.tooOld }
        public let oldDevice: Data
        public let newDevice: Data
        private let candidate: Data
        private let predecessor: Data

        init(_ review: SyncReplacementReview) {
            oldDevice = review.oldDevice
            newDevice = review.newDevice
            candidate = review.candidate
            predecessor = review.predecessor
            reset = review.reset.map { CopyReset(revision: $0.revision, edits: $0.edits, pinPresent: $0.pinPresent) }
        }

        fileprivate var review: SyncReplacementReview {
            SyncReplacementReview(oldDevice: oldDevice, newDevice: newDevice, candidate: candidate,
                                  predecessor: predecessor, reset: reset.map {
                SyncCopyReset(revision: $0.revision, edits: $0.edits, pinPresent: $0.pinPresent)
            })
        }
    }

    private func earlierEntry() -> Data? {
        guard store.replicaActive(), let data = try? slot.read(.group),
              let saved = try? JSONDecoder().decode(SavedGroup.self, from: data),
              let device = try? syncCredentialDevice(bytes: saved.credentials),
              (try? store.activeReplicaReplacement()) == device else { return nil }
        return device
    }

    private func markRetired() {
        status.deployment = try? syncCredentialDeployment(bytes: savedGroup.credentials)
        status.groupID = try? store.savedGroupId()
        status.earlierDevice = earlierEntry()
        status.resumingPairing = false
        status.setupAvailable = false
        refreshedReplacement = nil
        status.canRejoin = true
        status.replacementReason = nil
        status.active = false
        status.membershipAvailable = false
        status.restoredWriter = nil
        status.replacing = false
        status.replacementDevice = nil
    }

    private func acceptRetirement(_ credentials: Data) throws {
        try verifyRetirement(credentials)
        markRetired()
        status.rotation = .idle
        status.rotationLimit = nil
    }

    private func fenceWriter(_ old: SyncRestoredWriter, successor: Data?) {
        status.resumingPairing = false
        status.setupAvailable = false
        status.membershipAvailable = false
        status.rotation = .idle
        status.rotationLimit = nil
        status.canRejoin = false
        status.restoredWriter = old
        status.deployment = try? syncCredentialDeployment(bytes: savedGroup.credentials)
        status.groupID = try? store.savedGroupId()
        status.phraseCopy = false
        status.replacementDevice = successor
        status.replacing = successor != nil
        status.progress = "Writer fenced"
        status.error = nil
    }

    private var refreshedReplacement: Replacement?

    private static let log = Logger(subsystem: "net.iodine2.ararat", category: "sync")

    private func replacementFailure(_ error: Error, credentials: Data) -> Error {
        guard let failure = error as? CoreError, let reason = failure.storeMessage else { return error }
        let button = status.replacing ? "Resume Replacement" : "Review Replacement…"
        if case .Sync(_, .replacementHistoryNotCovered) = failure {
            return CoreError.Sync(message: "Ararat couldn’t verify all the changes this Mac had already seen. Sync is paused. Keep your backup and check your latest edits on another Mac before continuing. To sync again, remove this Mac under Devices on another Mac, then click \(button) here and pair it.", kind: .replacementHistoryNotCovered)
        }
        if case let .Sync(_, .relayBusy(seconds)) = failure {
            let message: String
            if let seconds, seconds > 60, let time = SyncRotationLimit(retryAfter: seconds).retryTime {
                message = "This sync group can’t replace more Macs today. Your edits stay on this Mac. Try again after \(time)."
            } else {
                message = "The sync server is busy. Try again in a minute."
            }
            return CoreError.Sync(message: message, kind: .relayBusy(retryAfter: seconds))
        }
        if reason.hasPrefix("store failed: ") {
            return invalid(reason.dropFirst("store failed: ".count).replacingOccurrences(of: "click Retry", with: "click \(button)")
                .replacingOccurrences(of: "Retry will", with: "\(button) will"))
        }
        let press = "then click \(button) here and pair it."
        let kept = "Your spaces, tabs and unsent edits stay on this Mac. If you have another Mac in the group, remove this Mac there under Devices, " + press
        let message: String
        switch reason {
        case "Relay generation changed", "Relay returned HTTP 403":
            guard (try? acceptRetirement(credentials)) != nil else {
                return invalid("Ararat couldn’t verify that the old group was retired. Check the deployment and retirement notice with your operator, then click \(button).")
            }
            message = WorkspaceSyncStatus.groupRetired
        case "Invalid prior content key":
            status.phraseCopy = true
            message = "This copy of your data was made before the recovery phrase changed, so this Mac can’t resume sync with it. " + kept
        case "The copy has a pending rotation handoff":
            status.phraseCopy = true
            message = "This copy of your data was made while the recovery phrase was changing, so this Mac can’t resume sync with it. " + kept
        case "Invalid reset root", "Stale sync writer", "Stale reset confirmation",
             "The local or remote inputs need a new preview approval",
             "Missing replacement rotation proofs", "Unknown roster revision":
            message = "The sync group changed. Click \(button) to try again."
        case "Sync stopped pending reset", "Conflicting sync history",
             "Invalid replacement rotation", "Invalid replacement history",
             "Replacement continuity check failed", "Invalid item order",
             "Conflicting rotation history", "Conflicting replacement history",
             "Collection boundary conflicts with pin", "Invalid sync signature",
             "Replacement conflicts with independent pin", "Invalid base chunk",
             "The replacement was not admitted.",
             "Replacement does not follow the approved roster.",
             "Bootstrap did not reach the advertised roster":
            message = "Ararat couldn’t verify this Mac’s sync data. " + kept
        case "database or disk is full", "Review the edits on the replaced Mac again.", "Finish the pending recovery first":
            return error
        default:
            if WorkspaceSyncStatus.knownStatusMessage(reason) != nil || reason.hasPrefix("Relay returned HTTP ") ||
                reason.hasPrefix("Sync is busy. Retry in ") { return error }
            if case let .Sync(_, kind) = failure {
                switch kind {
                case .groupBusy, .temporaryNetwork, .temporaryDatabase, .relayLimit: return error
                default: break
                }
            }
            Self.log.notice("sync_replacement_stopped reason=\(reason, privacy: .private)")
            let fallback = "Ararat couldn’t finish replacing this Mac. Your spaces, tabs and unsent edits stay on this Mac."
            if case let .Sync(_, kind) = failure { return CoreError.Sync(message: fallback, kind: kind) }
            return invalid(fallback)
        }
        Self.log.notice("sync_replacement_stopped reason=\(reason, privacy: .public)")
        if case let .Sync(_, kind) = failure { return CoreError.Sync(message: message, kind: kind) }
        return invalid(message)
    }

    public func reviewReplacement() throws -> Replacement {
        let saved = try savedGroup
        guard saved.replica == true, store.replicaActive(), status.restoredWriter != nil,
              !slot.hasSaved(.replicaRecovery), !slot.hasSaved(.rejoin) else {
            throw invalid("No restored writer to replace.")
        }
        if saved.replacement != nil && status.replacementReason == nil { throw invalid("Finish replacing this Mac first.") }
        let review: Replacement
        if status.failureKind == .replacementHistoryNotCovered || status.phraseCopy { status.error = nil }
        status.phraseCopy = false
        status.checkPurpose = .replacement
        emit(.status(status))
        defer {
            status.checkPurpose = .receive
            emit(.status(status))
        }
        do {
            if let approved = saved.replacement {
                review = Replacement(try store.refreshReplicaReplacement(credentials: saved.credentials, review: approved.review, platform: platform))
                refreshedReplacement = review
            } else {
                review = Replacement(try store.reviewReplicaReplacement(credentials: saved.credentials, platform: platform))
            }
        } catch {
            if findDamage(after: error) { throw ReplacementRequired() }
            if (try? retiredAfterReplacement(saved.replacement)) == true { markRetired() }
            let error = replacementFailure(error, credentials: saved.credentials)
            status.recordFailure(error)
            throw error
        }
        status.replacementReason = review.reason
        return review
    }

    public func confirmReplacement(_ approved: Replacement) throws {
        var saved = try savedGroup
        guard !slot.hasSaved(.replicaRecovery), !slot.hasSaved(.rejoin),
              saved.replica == true, !status.canRejoin,
              saved.replacement == nil || refreshedReplacement == approved,
              status.restoredWriter?.device == approved.oldDevice,
              try store.replicaWriterIdentity(bytes: saved.credentials).device == approved.oldDevice else {
            throw invalid("Restored writer identities changed.")
        }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        saved.backup = path
        saved.replacement = approved
        try slot.save(JSONEncoder().encode(saved))
        refreshedReplacement = nil
        try resumeReplacement()
    }

    public func resumeReplacement() throws {
        var saved = try savedGroup
        guard !slot.hasSaved(.replicaRecovery), !slot.hasSaved(.rejoin),
              !status.canRejoin, store.replicaActive(), saved.replica == true, let approved = saved.replacement else {
            throw invalid("No confirmed replacement.")
        }
        status.replacementReason = approved.reason
        do {
            fenceWriter(try store.replicaWriterIdentity(bytes: saved.credentials), successor: approved.newDevice)
        } catch {
            if findDamage(after: error) { throw ReplacementRequired() }
            throw error
        }
        status.checkPurpose = .replacement
        emit(.status(status))
        defer {
            status.checkPurpose = .receive
            announceInstalls()
            emit(.status(status))
        }
        do {
            let epoch = try? store.savedEpoch()
            saved.credentials = try store.replaceReplicaWriter(credentials: saved.credentials,
                                                               review: approved.review, platform: platform)
            saved.replacement = nil
            saved.rotationLimit = nil
            try slot.save(JSONEncoder().encode(saved))
            group = nil
            resumed = true
            if let epoch, let current = try? store.savedEpoch() { status.phraseChanged = current > epoch }
            status.devices = []
            status.restoredWriter = nil
            status.replacementDevice = nil
            status.replacementReason = nil
            status.replacing = false
            status.progress = "Checking…"
            nextSync = .now
            pace.retry(at: nextSync)
        } catch {
            if findDamage(after: error) { throw ReplacementRequired() }
            var reviewAgain = false
            if (try? retiredAfterReplacement(approved)) == true {
                markRetired()
            } else if case CoreError.Sync(let message, .reviewRequired) = error,
                      message == "Stale reset confirmation" || message == "Review the edits on the replaced Mac again." {
                status.replacing = false
                status.replacementReason = Replacement.tooOld
                reviewAgain = true
            }
            let error = saved.replacement == nil ? error : replacementFailure(error, credentials: saved.credentials)
            status.recordFailure(error)
            status.reviewReplacementAgain = reviewAgain
            throw error
        }
    }

    private func syncBeforeRotation() throws -> Data {
        try requireNoRecovery()
        guard !slot.hasSaved(.rejoin), !status.canRejoin,
              pair == nil, store.replicaActive(), status.restoredWriter == nil, !status.rotating, status.resetReview == nil else {
            throw invalid("Finish syncing before changing the group.")
        }
        do {
            try tickReplica(at: .now, flush: true, periodic: false)
        } catch {
            throw replicaFailure(error) ?? ReplacementRequired()
        }
        try requirePairingWriter()
        guard status.rotation == .idle || status.rotation == .review else {
            throw invalid("Finish the previous change first.")
        }
        return try savedGroup.credentials
    }

    public func dismissRotationReview() {
        guard status.rotation == .review else { return }
        status.rotation = .idle
        emit(.status(status))
    }

    public func reviewRotation(lost: [Data]) throws -> SyncReplicaRotationReview {
        defer { emit(.status(status)) }
        return try store.reviewReplicaRotation(bytes: syncBeforeRotation(), lost: lost, platform: platform)
    }

    public func confirmRotation(_ review: SyncReplicaRotationReview, keep: [Data]) throws {
        defer { emit(.status(status)) }
        let bytes = try syncBeforeRotation()
        do {
            try store.prepareReplicaRotation(bytes: bytes, review: review, keep: keep, platform: platform)
        } catch {
            let reason = (error as? CoreError)?.storeMessage
            if reason == "The roster changed. Review the devices again." || reason == "Rotation review does not match verified roster" {
                status.rotationLost = review.lost
                status.rotation = .review
            }
            throw error
        }
        status.rotation = .pending(lost: review.lost)
        status.canCancelRotation = true
    }

    public func runRotation() throws {
        status.canCancelRotation = false
        status.advancingRotation = true
        status.error = nil
        emit(.status(status))
        do {
            if case .pending = try advanceRotation() {
                queue.async { [weak self] in
                    guard let self, self.status.advancingRotation, self.status.rotating else { return }
                    try? self.runRotation()
                }
                return
            }
        } catch {
            status.advancingRotation = false
            status.recordFailure(error)
            emit(.status(status))
            throw error
        }
        status.advancingRotation = false
        emit(.status(status))
    }

    @discardableResult public func advanceRotation(cancel: Bool = false) throws -> SyncReplicaRotation {
        try requireNoRecovery()
        defer { emit(.status(status)) }
        do {
            var saved = try savedGroup
            if cancel { status.advancingRotation = false }
            if cancel, !(try store.canCancelReplicaRotation(bytes: saved.credentials)) {
                throw invalid("Resume to check.")
            }
            defer { status.canCancelRotation = status.rotating && (try? store.canCancelReplicaRotation(bytes: saved.credentials)) == true }
            if saved.rotationLimit != nil {
                saved.rotationLimit = nil
                try slot.save(JSONEncoder().encode(saved))
                status.rotationLimit = nil
            }
            do {
                defer { announceInstalls() }
                status.rotation = try store.advanceReplicaRotation(bytes: saved.credentials, cancel: cancel, platform: platform)
            } catch let error as CoreError {
                if !cancel, case .Sync(_, .relayLimit(let seconds)) = error {
                    let limit = SyncRotationLimit(retryAfter: seconds)
                    status.rotationLimit = limit
                    saved.rotationLimit = limit
                    try slot.save(JSONEncoder().encode(saved))
                }
                throw error
            }
            status.error = nil
            if status.rotation == .installing {
                try tickReplica(at: .now, flush: true, periodic: false)
            }
            return status.rotation
        } catch {
            if let failure = replicaFailure(error) { throw failure }
            return status.rotation
        }
    }

    public func showPhrase() throws -> (words: String, notice: Data?) {
        try requireNoRecovery()
        if status.damage != nil {
            guard let credentials = try localCredentials() else { throw invalid("Device credentials are unavailable.") }
            return (try syncSavedPhrase(bytes: credentials), nil)
        }
        let notice: Data?
        if case let .unseen(hash) = status.rotation { notice = hash } else { notice = nil }
        do {
            return (try store.replicaPhrase(bytes: savedGroup.credentials, notice: notice, platform: platform), notice)
        } catch let error as CoreError where error.storeMessage == "The initial group changed. Review the workspace again." {
            throw invalid("Finish syncing before showing the recovery phrase")
        }
    }

    public func phraseSeen(_ hash: Data) throws {
        guard status.rotation == .unseen(hash: hash) else { return }
        let current = try store.replicaRotationStatus(bytes: savedGroup.credentials)
        guard current == status.rotation else {
            status.rotation = current
            emit(.status(status))
            return
        }
        try store.replicaPhraseSeen(hash: hash)
        status.rotation = .idle
        emit(.status(status))
    }

    public func invite() throws -> WorkspaceSyncInvite {
        try requireNoRecovery()
        try requirePairingWriter()
        self.group = nil
        return try invite(using: requireGroup())
    }

    func invite(using group: SyncGroupAction) throws -> WorkspaceSyncInvite {
        guard status.devices.count < 8 else { throw invalid("Sync group is full") }
        let deadline = ContinuousClock.now.advanced(by: invitationLifetime)
        let invite = try group.createInvitation(platform: platform)
        let link = try syncPairingLink(deployment: group.deployment(), rendezvous: invite.rendezvous)
        pair = .sponsorWait(group, invite)
        pairDeadline = deadline
        status.invitationFailure = nil
        status.invitationNotice = nil
        emit(.status(status))
        return WorkspaceSyncInvite(link: link,
                                   code: invite.code, expires: Date(timeIntervalSince1970: Double(invite.expires)))
    }

    package static func base64url(_ data: Data) -> String {
        data.base64EncodedString().replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_").replacingOccurrences(of: "=", with: "")
    }

    package static func decodeBase64url(_ text: String, count: Int) -> Data? {
        let length = (count * 4 + 2) / 3
        guard text.utf8.count == length else { return nil }
        let padded = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
            + String(repeating: "=", count: (4 - length % 4) % 4)
        guard let data = Data(base64Encoded: padded), data.count == count, base64url(data) == text else { return nil }
        return data
    }

    public func joinPair(link: String, code: String) throws {
        try requireNoRecovery()
        _ = try slot.read()
        let retired = try canRejoinGroup()
        guard (retired || (!store.replicaActive() && !slot.activated)), !slot.hasSaved(.pairing),
              !slot.hasSaved(.rejoin), !slot.hasSaved(.replicaRecovery) else { throw invalid("This workspace already has sync credentials or an approved pairing.") }
        let invitation = try parseSyncPairingLink(link: link)
        let deployment = invitation.deployment
        let rendezvous = invitation.rendezvous
        if retired, slot.activated, try syncCredentialDeployment(bytes: savedGroup.credentials).operator != deployment.operator {
            throw invalid("Use a link from another Mac on your sync server.")
        }
        guard code.utf8.count == 8, code.utf8.allSatisfy({ (48...57).contains($0) }) else {
            throw invalid("Invalid invitation or eight-digit code")
        }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        group = nil
        backup = path
        let device = try SyncDeviceAction.generate()
        let reservation = try device.reserveInvitation(deployment: deployment, rendezvous: rendezvous, platform: platform)
        let started = try startSyncPairing(rendezvous: rendezvous, code: code, expires: reservation.expires, now: reservation.now)
        try device.sendPairingStart(deployment: deployment, rendezvous: rendezvous, slot: reservation.slot, ke1: started.ke1, platform: platform)
        pair = .joinWait(deployment, rendezvous, device, reservation, started.joiner)
        pairDeadline = .now.advanced(by: .seconds(min(reservation.expires - reservation.now, 300)))
    }

    private func canCancelRejoin() throws -> Bool {
        if store.replicaActive(), try slot.read(.rejoin) == nil { return true }
        if try pairingKeysReturned() { return true }
        if slot.activated { _ = try resumeRetirement() }
        return try canRejoinGroup()
    }

    public func cancelPairing() throws {
        if pair == nil || slot.hasSaved(.pairing) {
            let data = try slot.read(.pairing)
            if let data, let interrupted = try? JSONDecoder().decode(Cancellation.self, from: data) {
                return try finishCancellation(interrupted)
            }
            let pending = try store.replicaActive() ? store.pendingReplicaInstallation() : nil
            let rejoining = try pending == nil && (slot.hasSaved(.rejoin) || data != nil) && canCancelRejoin()
            guard try rejoining || (platform.pinRead() == nil && (!store.replicaActive() || pending != nil)) else {
                throw invalid("This Mac has already installed sync.")
            }
            let cancellation: Cancellation
            if let data {
                guard let device = try? JSONDecoder().decode(SavedPair.self, from: data).device else {
                    throw invalid("Ararat couldn’t read the pending pairing on this Mac.")
                }
                if let pending {
                    let candidate = try SyncDeviceAction.restorePairingCredential(bytes: device).candidate()
                    guard try syncCandidateCode(candidate: candidate) == pending.map({ String(format: "%02x", $0) }).joined() else {
                        throw invalid("Pending installation belongs to another device")
                    }
                }
                cancellation = .pending(device)
            } else if slot.hasSaved(.rejoin) || slot.activated {
                let saved = try savedGroup
                guard !saved.creator else { throw invalid("There is no pairing to cancel.") }
                if let pending, pending != (try store.replicaWriterIdentity(bytes: saved.credentials).device) {
                    throw invalid("Pending installation belongs to another device")
                }
                cancellation = .admitted(saved.credentials)
            } else {
                status.error = nil
                backup = nil
                stopPairing()
                checkDisabled()
                return
            }
            if status.resumingPairing { closePreview() }
            try slot.save(JSONEncoder().encode(cancellation), as: .pairing)
            if status.error == WorkspaceSyncStatus.invitationUnavailable { status.error = nil }
            return try finishCancellation(cancellation)
        }
        stopPairing()
    }

    private func finishCancellation(_ cancellation: Cancellation) throws {
        var destination = SyncCredentialItem.group
        if store.replicaActive(), try store.pendingReplicaInstallation() == nil {
            let rejoining: Bool
            switch cancellation {
            case .admitted: rejoining = slot.hasSaved(.rejoin)
            case .pending: rejoining = true
            }
            if try !rejoining || !canCancelRejoin() {
                try slot.remove(.pairing)
                status = WorkspaceSyncStatus()
                nextSync = .now
                stopPairing()
                return
            }
            destination = .rejoin
        }
        switch cancellation {
        case .pending(let device):
            try store.cancelReplicaPairing(pairing: device, group: nil)
        case .admitted(let credentials):
            try store.cancelReplicaPairing(pairing: nil, group: credentials)
        }
        if let saved = try slot.read(destination).map({ try JSONDecoder().decode(SavedGroup.self, from: $0) }),
           try destination != .rejoin || cancellation.matches(saved) {
            try SyncReviewDraft.discard(backup: saved.backup)
            if let userData {
                let registered = store.snapshot(windowId: "").profileDirectories + store.blockedProfileDirectories()
                for name in saved.newProfiles ?? [] {
                    if (try? SyncProfileDirectory.verify(name, in: userData, registered: registered)) != nil {
                        rmdir(userData.appendingPathComponent(name).path)
                    }
                }
            }
            try slot.remove(destination)
        }
        try slot.remove(.pairing)
        pendingPreview = nil
        backup = nil
        group = nil
        status = WorkspaceSyncStatus()
        nextSync = .now
        stopPairing()
        checkDisabled()
    }

    private func interruptPairing(_ error: Error) {
        let candidate: String? = switch pair {
        case .sponsorConfirm(_, _, _, _, let code), .sponsorCommit(_, _, _, let code): code
        default: nil
        }
        stopPairing()
        pairingFailed(error, candidate: candidate)
    }

    private func stopPairing() {
        joinChanges = 0
        joinRetry = .now
        status.approvalNotice = nil
        pendingJoin = nil
        status.retryInitialPreview = false
        pair = nil
        pairDeadline = nil
        visiblePairApproval = nil
        status.resumingPairing = false
        emit(.pairingFinished)
        emit(.status(status))
    }

    public func approvePairing() throws {
        switch pair {
        case .sponsorConfirm(let group, let invite, let channel, let candidate, let code):
            if expirePairing() { return }
            guard status.devices.count < 8 else { return interruptPairing(invalid("Sync group is full")) }
            do { try requirePairingWriter() }
            catch {
                status.approvalNotice = "This Mac is still syncing. When this message disappears, click Approve Pairing again."
                emit(.status(status))
                return
            }
            status.approvalNotice = nil
            do {
                let message = try channel.confirmReplica(workspace: store, candidate: candidate, group: group, platform: platform)
                try group.pairingSend(rendezvous: invite.rendezvous, ordinal: 2, payload: message, platform: platform)
                pair = .sponsorCommit(group, invite, channel, code)
            } catch {
                interruptPairing(error)
            }
        case .joinConfirm(let deployment, let rendezvous, let device, let reservation, let channel, let target):
            guard let backup else { throw invalid("The local backup is unavailable.") }
            let time = try device.pairingSeconds(deployment: deployment, platform: platform)
            try slot.save(JSONEncoder().encode(Cancellation.pending(device.pairingCredential())), as: .pairing)
            let message = try channel.confirm(workspace: store, device: device, target: target, now: time)
            let pending = try Self.approvedPair(deployment: deployment, rendezvous: rendezvous, device: device,
                                                reservation: reservation, message: message, backup: backup)
            try slot.save(pending, as: .pairing)
            pair = nil
            pairDeadline = nil
            status.resumingPairing = true
            nextSync = .now
            emit(.status(status))
        default:
            throw invalid("There is no pairing approval pending.")
        }
        visiblePairApproval = nil
    }

    static func approvedPair(deployment: SyncDeployment, rendezvous: Data, device: SyncDeviceAction,
                             reservation: SyncReservedPairing, message: Data, backup: String) throws -> Data {
        let pending = SavedPair(replica: true, origin: deployment.origin, generation: deployment.generation, operatorKey: deployment.operator,
                                rendezvous: rendezvous, device: device.pairingCredential(), slot: reservation.slot,
                                expires: reservation.expires, message: message, backup: backup)
        return try JSONEncoder().encode(pending)
    }

    private func advancePair() throws {
        switch pair {
        case .sponsorWait(let group, let invite):
            if let first = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 1, platform: platform) {
                let reply = try invite.sponsor.startReserved(payload: first, now: group.relaySeconds(platform: platform))
                try group.pairingSend(rendezvous: invite.rendezvous, ordinal: 1, payload: reply, platform: platform)
                pair = .sponsorKe3(group, invite)
            }
        case .sponsorKe3(let group, let invite):
            if let last = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 2, platform: platform) {
                let channel = try invite.sponsor.finish(ke3: last, now: group.relaySeconds(platform: platform))
                pair = .sponsorCandidate(group, invite, channel)
            }
        case .sponsorCandidate(let group, let invite, let channel):
            if let payload = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 3, platform: platform) {
                guard status.devices.count < 8 else { throw invalid("Sync group is full") }
                let candidate = try channel.candidate(payload: payload, now: group.relaySeconds(platform: platform))
                let code = try syncCandidateCode(candidate: candidate)
                pair = .sponsorConfirm(group, invite, channel, candidate, code)
                let approval = WorkspaceSyncEvent.sponsorApproval(code)
                visiblePairApproval = approval
                emit(approval)
            }
        case .sponsorCommit(let group, let invite, let channel, _):
            try requirePairingWriter()
            if let proof = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 4, platform: platform) {
                defer { announceInstalls() }
                try channel.admitReplica(workspace: store, payload: proof, group: group, platform: platform)
                self.group = nil
                pace.retry(at: .now)
                stopPairing()
                nextSync = .now
            }
        case .joinWait(let deployment, let id, let device, let reservation, let joiner):
            if let reply = try device.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 1, platform: platform) {
                let time = try device.pairingSeconds(deployment: deployment, platform: platform)
                let finished = try joiner.finish(ke2: reply, now: time)
                try device.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, payload: finished.ke3, platform: platform)
                let payload = try finished.joiner.candidate(device: device, now: time)
                try device.pairingSend(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 3, payload: payload, platform: platform)
                pair = .joinTarget(deployment, id, device, reservation, finished.joiner)
            }
        case .joinTarget(let deployment, let id, let device, let reservation, let channel):
            if let payload = try device.pairingInbox(deployment: deployment, rendezvous: id, slot: reservation.slot, ordinal: 2, platform: platform) {
                let target = try channel.target(payload: payload, now: device.pairingSeconds(deployment: deployment, platform: platform))
                pair = .joinConfirm(deployment, id, device, reservation, channel, target)
                let approval = WorkspaceSyncEvent.joinApproval(try syncCandidateCode(candidate: device.candidate()))
                visiblePairApproval = approval
                emit(approval)
            }
        case .sponsorConfirm, .joinConfirm, nil:
            break
        }
    }

    private func resumePairing() throws {
        let started = beginFirstFetch()
        defer { endFirstFetch(started) }
        guard let data = try slot.read(.pairing) else { throw invalid("Pending pairing credentials are unavailable.") }
        if let cancellation = try? JSONDecoder().decode(Cancellation.self, from: data) {
            try finishCancellation(cancellation)
            return
        }
        if store.replicaActive() { status.resumingPairing = true }
        try checkPairingKeys()
        let admitted: Bool
        do {
            admitted = try slot.hasSaved(.rejoin) || (slot.read(.group) != nil && !resumeRetirement())
        } catch where store.replicaActive() {
            switch error {
            case CoreError.Sync(_, .temporaryNetwork), CoreError.Sync(_, .relayBusy): throw error
            default: throw invalid("Ararat couldn’t verify that this Mac can switch groups. Click Cancel Pairing to keep its previous sync settings. Your edits stay on this Mac.")
            }
        }
        if admitted {
            try slot.remove(.pairing)
            status.resumingPairing = try slot.hasSaved(.rejoin) || platform.pinRead() == nil
            status.setupAvailable = status.resumingPairing
            emit(.status(status))
            return
        }
        let saved = try JSONDecoder().decode(SavedPair.self, from: data)
        guard saved.replica else { throw invalid("Pending pairing credentials are unavailable.") }
        let deployment = SyncDeployment(origin: saved.origin, generation: saved.generation, operator: saved.operatorKey)
        let device = try SyncDeviceAction.restorePairingCredential(bytes: saved.device)
        status.resumingPairing = true
        emit(.status(status))
        func admission() throws -> SyncGroupAction? {
            do {
                return try device.finishPairing(workspace: store, origin: saved.origin, generation: saved.generation,
                                                operator: saved.operatorKey, rendezvous: saved.rendezvous, platform: platform)
            } catch CoreError.Store(let message) where ["Relay returned HTTP 401", "Relay returned HTTP 403", "Relay returned HTTP 404"].contains(message) {
                return nil
            }
        }

        var action = try admission()
        status.retryAt = nil
        if action == nil {
            if try device.pairingSeconds(deployment: deployment, platform: platform) < saved.expires {
                do {
                    try device.pairingSend(deployment: deployment, rendezvous: saved.rendezvous, slot: saved.slot, ordinal: 4,
                                           payload: saved.message, platform: platform)
                    status.error = nil
                    nextSync = .now.advanced(by: .seconds(5))
                    return
                } catch CoreError.Store("Relay returned HTTP 404") {}
            }
            action = try admission()
        }
        guard let action else {
            status.error = WorkspaceSyncStatus.invitationUnavailable
            return
        }
        status.error = nil
        backup = saved.backup
        creator = false
        do {
            _ = try preparePreview(action, choices: "{}")
        } catch {
            try deferJoin(.preview("{}", nil), error, now: .now)
        }
    }

    private func recordAdmissionDates(_ devices: [SyncDeviceStatus]) {
        let namespace = SHA256.hash(data: Data(path.utf8)).prefix(16)
        for device in devices {
            let marker = "sync-admission-" + Self.base64url(Data(namespace)) + "-"
                + Self.base64url(device.id) + "-" + String(device.revision)
            let defaults = UserDefaults.standard
            let known = defaults.object(forKey: marker) as? Date
            let date = known ?? Date()
            if known == nil { defaults.set(date, forKey: marker) }
            status.firstVerified[device.id] = date
        }
    }

    private func requirePairingWriter() throws {
        guard status.membershipAvailable, !status.rotating, !status.replacing, store.replicaActive() else {
            throw invalid("Membership changes require an active verified writer.")
        }
    }

}
