import AppKit
import CryptoKit
import Foundation
import Security

enum SyncCredentialItem: String, CaseIterable {
    case group, pairing, rotation, replacement, recoveryCandidate

    static let enrollment = allCases.filter { $0 != .recoveryCandidate }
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
        case .Sync(_, .historyLimit(let reset)):
            WorkspaceSyncStatus.historyMessage(resumingAt: Date(timeIntervalSince1970: Double(reset)))
                + " You can try again then. Your edits stay on this Mac."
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

public struct WorkspaceSyncStatus: Sendable {
    public fileprivate(set) var reset: SyncReset?
    public fileprivate(set) var candidateReset: SyncReset?
    public var active = false
    public var publishing = false
    public var reviewingPublication = false
    public var blockedFolder: URL?
    public var setupAvailable = false
    public var membershipAvailable = false
    public var resumingPairing = false {
        didSet {
            if resumingPairing && canSetUp {
                canSetUp = false
                progress = "Checking…"
            }
        }
    }
    public var restoredWriter: SyncRestoredWriter?
    public var rotating = false {
        didSet { if rotating { canSetUp = false } }
    }
    public var replacing = false
    var historyResume: Date?
    public func historyMessage(at now: Date) -> String? {
        guard let historyResume, historyResume > now else { return nil }
        return Self.historyMessage(resumingAt: historyResume)
    }

    static func historyMessage(resumingAt historyResume: Date) -> String {
        "The daily limit for downloading history has been reached. Checking will resume at \(historyResume.formatted(date: .abbreviated, time: .shortened))."
    }
    public var dailyLimit: SyncDailyLimit?
    var storageFull = false {
        didSet { if oldValue != storageFull { capacityWarning = nil } }
    }
    var capacityWarning: String?
    public var capacityMessage: String? {
        storageFull ? "Sync storage is full, so syncing has stopped. Edits stay on this Mac." : capacityWarning
    }
    public var retryAt: Date?
    var waitingForLease = false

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
    public static let otherMac = "Another Mac is updating the group. Your edits will be sent when it finishes."
    public var waitingForMac: Bool {
        waitingForLease || error?.hasPrefix("Waiting for the exclusive sync lease.") == true
    }
    private var sendingStopped: Bool {
        storageFull || authorizationRefused || (pending?.paused == true && restoredWriter == nil)
    }
    public var checkingHistory: Bool { receiving && historyHeading != nil && reset == nil && !sendingStopped }
    public func waitingEdits(_ count: UInt64) -> String {
        let one = count == 1
        let text = one ? "1 edit waiting" : "\(count) edits waiting"
        guard checkingHistory else { return text }
        return text + (one ? ". It’ll be sent when the check finishes." : ". They’ll be sent when the check finishes.")
    }
    var historyHeading: String? {
        guard let check else { return nil }
        switch checkPurpose {
        case .receive: return check.step == "short" ? nil : "Checking history…"
        case .recovery: return "Checking history for recovery…"
        case .replacement: return "Checking history before replacing this Mac’s key…"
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
    fileprivate var receiveStarted: ContinuousClock.Instant?
    public var receiving: Bool { receiveStarted.map { $0.duration(to: .now) >= .seconds(3) } ?? false }
    public fileprivate(set) var updateNotice = false
    public fileprivate(set) var canSetUp = false
    public var lastVerified: Date?
    public var pending: SyncPending?
    fileprivate var showsPending: Bool { active && !setupAvailable && !publishing && reset == nil }
    public var deployment: SyncDeployment?
    public var devices: [SyncDeviceStatus] = []
    public var firstVerified: [Data: Date] = [:]
    public var epoch: UInt64 = 1
    public var pinsPresent: Bool?
    public var error: String? {
        didSet { failureKind = .other }
    }
    private(set) var failureKind: SyncFailureKind = .other

    mutating func recordFailure(_ error: Error, resetting: Bool = false) {
        self.error = (error as? CoreError)?.storeMessage ?? error.localizedDescription
        if case let CoreError.Sync(_, kind) = error {
            failureKind = kind
        } else if resetting {
            failureKind = .interruptedReset
        }
    }
    fileprivate var errorFromPairing = false
    public var invitationNotice: String?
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

    public var authorizationRefused: Bool {
        error == "Relay returned HTTP 401" || error == "Relay returned HTTP 403" ||
            error == "Signed roster no longer admits this device"
    }

    public var rejected: Bool {
        guard let error else { return false }
        if authorizationRefused { return true }
        guard error.hasPrefix("Relay returned HTTP "), let code = Int(error.suffix(3)) else { return false }
        return code == 507 || (400..<500).contains(code) && ![408, 409, 425, 429].contains(code)
    }

    fileprivate var resetInterrupted: Bool { failureKind == .interruptedReset }
    public var canRetry: Bool {
        switch failureKind {
        case .interruptedReset: return true
        case .temporaryNetwork, .temporaryDatabase:
            return active && receiveStarted == nil && !waitingForLease && retryAt == nil && dailyLimit == nil &&
                !storageFull && pending?.paused != true && restoredWriter == nil && !errorFromPairing
        case .other, .historyLimit: return false
        }
    }
    public var connectionStatus: String {
        if reset != nil { return "Sync can’t continue on this Mac" }
        if restoredWriter?.removed == true && error == nil { return progress }
        if sendingStopped { return "Sending stopped" }
        if receiving {
            if let historyHeading { return historyHeading }
            if publishing { return "First sync" }
            return (pending?.queued ?? 0) > 0 ? "Waiting to send" : "Receiving edits…"
        }
        if progress == "Writer fenced" { return Self.restored }
        if dailyLimitMessage != nil || retryAt != nil || waitingForMac {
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
        if historyMessage(at: Date()) != nil && error == nil { return "History check paused" }
        if progress == "Up to date" && (pending == nil || lastVerified == nil || error != nil || restoredWriter != nil) {
            return error == nil ? "Checking sync" : "Sync interrupted"
        }
        if error != nil && progress == "Checking…" { return "Sync interrupted" }
        if setupAvailable && !publishing && !active { return "Review Workspace Merge" }
        return active && error != nil || resetInterrupted ? "Sync interrupted" : progress
    }
    public var dailyLimitMessage: String? {
        guard let dailyLimit, !authorizationRefused else { return nil }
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

public struct WorkspaceRecoveryReview: Sendable {
    public let devices: [SyncDeviceStatus]
    public let replaced: Data?
    public let replacement: Data
}

public struct WorkspaceReplacementReview: Sendable {
    public let old: Data
    public let new: Data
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
    case preview(SyncInitialPreview, Data?)
    case sponsorApproval(String)
    case joinApproval(String)
    case pairingFinished
    case phraseCreated
}

enum SyncPairPhase {
    case sponsorWait(SyncGroupAction, SyncPairingInvitation)
    case sponsorKe3(SyncGroupAction, SyncPairingInvitation)
    case sponsorCandidate(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel)
    case sponsorConfirm(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel, Data)
    case sponsorCommit(SyncGroupAction, SyncPairingInvitation, SyncSponsorChannel)
    case joinWait(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncPairingJoiner)
    case joinTarget(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel)
    case joinConfirm(SyncDeployment, Data, SyncDeviceAction, SyncReservedPairing, SyncJoinerChannel, Data)
}

public final class WorkspaceSync: @unchecked Sendable {
    struct SavedGroup: Codable {
        var credentials: Data
        var backup: String
        let creator: Bool
        var storageFull: Bool?
        var reenrollment: Bool? = nil
        var prior: Data? = nil
        var pendingRelease: Data? = nil
        var newProfiles: [String]? = nil
    }

    private struct SavedPair: Codable {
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

    private struct SavedRotation: Codable {
        var job: Data
        let directory: String
        let backup: String?
        let recovery: Bool
        let reenrollment: Bool
        let prior: Data?
    }

    private struct SavedReplacement: Codable {
        let prior: Data
        let backup: String
        let old: Data
        let new: Data
        let candidate: Data
        let predecessor: Data

        var review: SyncReplacementReview {
            SyncReplacementReview(oldDevice: old, newDevice: new, candidate: candidate, predecessor: predecessor)
        }
    }

    private let store: WorkspaceStore
    private let platform: any SyncPlatform
    private let slot: any SyncCredentialSlot
    private let path: String
    private let userData: URL?
    private let queue = DispatchQueue(label: "Ararat.sync")
    private let installed: () -> Void
    private let invitationLifetime: Duration
    @MainActor private var observers: [UUID: @MainActor @Sendable (WorkspaceSyncEvent) -> Void] = [:]
    @MainActor private var displayed = WorkspaceSyncStatus()
    @MainActor private var pendingRead: Task<Void, Never>?
    @MainActor private var progressRead: Task<Void, Never>?
    @MainActor private var pendingChanged = false
    private var resetChecked = false
    private let resetKeys: SyncResetKeys?
    private var status = WorkspaceSyncStatus()
    private var timer: DispatchSourceTimer?
    private var nextSync = ContinuousClock.now
    private var pace = SyncPace(now: .now)
    private var nextPair = ContinuousClock.now
    private var activity: SyncActivity?
    private var sendProgress = ""
    private var backup: String?
    private var creator = false
    private var lease: SyncLeaseAction?
    private var genesis: SyncGenesisAction?
    private var group: SyncGroupAction?
    private var recovery: SyncRecoveryAction?
    private var recoveryRestored: Data?
    private var replacement: SavedReplacement?
    private var rotation: SyncGroupAction?
    private var pendingPreview: WorkspaceSyncEvent?
    private var visiblePairApproval: WorkspaceSyncEvent?
    private var pair: SyncPairPhase?
    private var pairDeadline: ContinuousClock.Instant?

    init(store: WorkspaceStore, path: String, platform: any SyncPlatform,
         slot: any SyncCredentialSlot, userData: URL? = nil, invitationLifetime: Duration = .seconds(299),
         resetKeys: SyncResetKeys? = nil, installed: @escaping () -> Void) {
        self.resetKeys = resetKeys ?? (platform as? SyncPlatformAdapter)?.resetKeys(current: slot)
        self.store = store
        self.userData = userData
        self.path = path
        self.platform = platform
        self.slot = slot
        self.invitationLifetime = invitationLifetime
        self.installed = installed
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
            let flush = self.pace.active && !active
            if active && !self.pace.active { self.retryLease(at: now) }
            self.pace.activity(active, at: now, wake: wake)
            self.tick(flush: flush)
        }
    }

    func networkRestored() {
        queue.async {
            guard self.pace.active else { return }
            self.pace.reconnected(at: .now)
            self.tick()
        }
    }

    public func flushBeforeSuspension() {
        guard store.syncActive() else { return }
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
        queue.async {
            self.checkDisabled()
            let events = [self.pendingPreview, self.visiblePairApproval].compactMap { $0 }
            DispatchQueue.main.async {
                for event in events { self.observers[id]?(event) }
            }
        }
    }

    private func resumeReset() throws {
        guard !resetChecked else { return }
        do {
            if let manifest = try store.pendingSyncReset() {
                guard let resetKeys else { throw invalid("The sync keys are unavailable.") }
                try resetKeys.remove(manifest)
                try store.finishSyncReset(manifest: manifest)
                status = WorkspaceSyncStatus()
            }
            resetChecked = true
        } catch {
            status = WorkspaceSyncStatus()
            status.recordFailure(error, resetting: true)
            emit(.status(status))
            throw error
        }
    }

    private func verifiedReset(unfinished: Bool) throws -> (SyncReset, Data) {
        let changed = invalid("Sync changed. Review this workspace again.")
        guard let resetKeys, !status.publishing, !status.waitingForLease,
              !status.rotating, !status.replacing, !status.resumingPairing,
              status.retryAt == nil, lease == nil, recovery == nil, rotation == nil,
              replacement == nil, pair == nil, try store.syncInitialLease() == nil,
              try slot.read(.pairing) == nil, try slot.read(.replacement) == nil, try slot.read(.rotation) == nil,
              let pins = try platform.pinRead() else { throw changed }
        let manifest = try resetKeys.manifest()
        let saved = try savedGroup
        guard saved.pendingRelease == nil, (saved.reenrollment == true) == unfinished,
              (saved.prior != nil) == unfinished, !unfinished || !saved.creator,
              let proof = try store.syncResetProof(credentials: saved.credentials, prior: saved.prior, platform: platform),
              try resetKeys.manifest() == manifest, try platform.pinRead() == pins else { throw changed }
        return (SyncReset(unfinished: unfinished, manifest: manifest, proof: proof), pins)
    }

    private static let resetCheckInterval = Duration.seconds(300)

    private func checkRemovedWriter(_ writer: SyncRestoredWriter, at now: ContinuousClock.Instant) {
        status.receiveStarted = nil
        status.membershipAvailable = false
        status.setupAvailable = false
        status.error = nil
        status.reset = try? verifiedReset(unfinished: false).0
        if status.reset == nil {
            status.restoredWriter = writer
            status.progress = WorkspaceSyncStatus.restored
        } else {
            status.restoredWriter = nil
            pendingPreview = nil
        }
        nextSync = now + Self.resetCheckInterval
        emit(.status(status))
    }

    func offerReset(unfinished: Bool) throws {
        status.receiveStarted = nil
        status.progress = "Checking…"
        status.setupAvailable = false
        emit(.status(status))
        defer { emit(.status(status)) }
        nextSync = .now
        status.reset = try verifiedReset(unfinished: unfinished).0
        status.restoredWriter = nil
        status.membershipAvailable = false
        nextSync = .now + Self.resetCheckInterval
        status.error = nil
        pendingPreview = nil
    }

    public func resetSync(_ expected: SyncReset) throws {
        let candidateOnly = expected.proof == nil
        guard (candidateOnly ? status.candidateReset : status.reset) == expected else {
            throw invalid("Review sync on this Mac again.")
        }
        status.candidateReset = nil
        status.reset = nil
        defer { nextSync = .now; emit(.status(status)) }
        status.progress = "Checking…"
        emit(.status(status))
        guard try resetKeys?.manifest() == expected.manifest else { throw invalid("The sync keys changed.") }
        if candidateOnly {
            guard try verifiedCandidateReset() == expected else { throw invalid("The sync keys changed.") }
            try store.beginCandidateReset(manifest: expected.manifest)
        } else {
            let (current, pins) = try verifiedReset(unfinished: expected.unfinished)
            guard current == expected else { throw invalid("The sync keys or group changed.") }
            try store.beginSyncReset(pins: pins, manifest: current.manifest)
        }
        resetChecked = false
        group = nil
        genesis = nil
        backup = nil
        creator = false
        recoveryRestored = nil
        pendingPreview = nil
        visiblePairApproval = nil
        pairDeadline = nil
        status = WorkspaceSyncStatus()
        try resumeReset()
        checkDisabled()
    }

    public func dismissUpdateNotice() throws {
        try store.dismissSyncUpdateNotice()
        status.updateNotice = false
        emit(.status(status))
    }

    private func checkDisabled() {
        guard (try? resumeReset()) != nil, status.reset == nil else { return }
        guard !store.syncActive(), !SyncCredentialItem.enrollment.contains(where: slot.hasSaved) else { return }
        guard !status.canSetUp else { return }
        let previous = status
        status = WorkspaceSyncStatus()
        status.error = previous.error
        status.errorFromPairing = previous.errorFromPairing
        status.updateNotice = (try? store.syncUpdateNotice()) == true
        status.canSetUp = true
        status.progress = "Sync is off"
        emit(.status(status))
    }

    public func perform<T: Sendable>(_ action: @escaping @Sendable (WorkspaceSync) throws -> T,
                                     complete: @escaping @MainActor @Sendable (Result<T, Error>) -> Void) {
        queue.async {
            let result = Result { try self.resumeReset(); return try action(self) }
            DispatchQueue.main.async { complete(result) }
        }
    }

    private func emit(_ event: WorkspaceSyncEvent) {
        DispatchQueue.main.async { self.display(event) }
    }

    @MainActor private func display(_ event: WorkspaceSyncEvent) {
        if case .status(var next) = event {
            if !next.showsPending {
                next.pending = nil
            } else if displayed.showsPending {
                next.pending = displayed.pending
            }
            pendingRead?.cancel()
            pendingRead = nil
            let changed = next.receiveStarted != displayed.receiveStarted
            if !changed { next.check = displayed.check }
            displayed = next
            refreshDisplayedPending()
            if changed { watchProgress() }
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
        progressRead = Task { [weak self, store] in
            try? await Task.sleep(until: start + .seconds(3), clock: .continuous)
            guard !Task.isCancelled else { return }
            if let self { self.notify(.status(self.displayed)) }
            while !Task.isCancelled {
                let sample = await Task.detached { store.syncCheckProgress() }.value
                guard !Task.isCancelled, let self else { return }
                let current = sample?.waiting == nil ? sample : nil
                if self.displayed.check != current {
                    self.displayed.check = current
                    self.notify(.status(self.displayed))
                }
                try? await Task.sleep(for: .milliseconds(500))
            }
        }
    }

    @MainActor private func notify(_ event: WorkspaceSyncEvent) {
        for observer in observers.values { observer(event) }
    }

    private var savedGroup: SavedGroup {
        get throws {
            guard let data = try slot.read() else { throw invalid("Device credentials are unavailable.") }
            return try JSONDecoder().decode(SavedGroup.self, from: data)
        }
    }

    private func invalid(_ message: String) -> CoreError { .Store(message: message) }

    private func message(_ error: Error) -> String {
        (error as? CoreError)?.storeMessage ?? error.localizedDescription
    }

    public func workspaceChanged() {
        DispatchQueue.main.async {
            guard self.displayed.showsPending else { return }
            if let pending = self.displayed.pending, pending.queued == 0 && pending.reviews.isEmpty { self.displayed.pending = nil }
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
                let pending = await Task.detached { [store] in try? store.syncPending() }.value
                guard !Task.isCancelled else { return }
                if pendingChanged { continue }
                if pending?.first != displayed.pending?.first { displayed.recordAttempt(first: nil) }
                displayed.pending = pending
                notify(.status(displayed))
            } while pendingChanged
            pendingRead = nil
        }
    }

    private func refreshPending() {
        if status.active, let pending = try? store.syncPending() {
            if pending.first != status.pending?.first { status.recordAttempt(first: nil) }
            status.pending = pending
        }
    }

    private func failed(_ error: Error, retrying: Bool = false, pairing: Bool = false) {
        refreshPending()
        let reason = message(error)
        if reason == "Local edits changed during sync. Try again." {
            nextSync = .now
            pace.retry(at: nextSync)
            emit(.status(status))
            return
        }
        status.recordFailure(error)
        status.errorFromPairing = pairing
        if retrying, status.error == "Some sync data is missing, so this Mac can’t finish yet. Try again later." {
            status.error = "Some sync data is missing, so this Mac can’t finish syncing yet. Ararat keeps trying."
        }
        status.membershipAvailable = false
        let now = ContinuousClock.now
        let deadline = pace.failed(status.error, at: now, jitter: Double.random(in: 0...3))
        nextSync = reason == "Relay request failed" ? now : deadline
        if pace.retryAfter > now {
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

    public func discardSyncEdit(id: String) throws {
        let before = store.syncInstallCount()
        let discarded = try store.discardSyncEdit(id: id)
        if before != store.syncInstallCount() { installed() }
        refreshPending()
        emit(.status(status))
        if !discarded { throw invalid("This item changed. Review the edits again.") }
    }

    public func retry() {
        nextSync = .now
        retryLease(at: nextSync)
        pace.retry(at: nextSync)
        tick(force: true)
    }

    private func retryLease(at now: ContinuousClock.Instant) {
        guard status.waitingForLease else { return }
        pace.retryLease(at: now)
        status.waitingForLease = false
        if pace.retryAfter <= now { status.retryAt = nil }
        sendProgress = ""
    }

    func tick(flush: Bool = false, force: Bool = false, now: ContinuousClock.Instant = .now) {
        guard !status.resetInterrupted || force, (try? resumeReset()) != nil else { return }
        if let reset = status.reset {
            guard pace.active, now >= nextSync else { return }
            if !reset.unfinished, let writer = try? store.syncRestoredWriter(), writer.removed {
                checkRemovedWriter(writer, at: now)
                return
            }
            if (try? verifiedReset(unfinished: reset.unfinished).0) == reset {
                nextSync = now + Self.resetCheckInterval
                return
            }
            status.reset = nil
            emit(.status(status))
            nextSync = now
        }
        if status.expireWait(at: Date()) { emit(.status(status)) }
        guard pace.ready(at: now) else { return }
        let heartbeat = now >= nextPair
        if heartbeat { nextPair = now + .seconds(5) }
        let due = status.active && (now >= pace.receive || now >= pace.edit ||
            (status.pending?.visitsOnly == true && now >= pace.visits && now >= pace.writesAfter))
        guard heartbeat || force || flush || due else { return }
        let rotating = slot.hasSaved(.rotation)
        if rotating || slot.hasSaved(.replacement) {
            guard ContinuousClock.now >= nextSync else { return }
            do {
                if rotating { try continueRotation() }
                else { try continueReplacement() }
                status.error = nil
                pace.failures = 0
                emit(.status(status))
            } catch { failed(error, retrying: true) }
            return
        }
        if slot.hasSaved(.pairing), ContinuousClock.now >= nextSync {
            do { try resumePairing() } catch { failed(error, pairing: true) }
            return
        }
        if let deadline = pairDeadline, ContinuousClock.now >= deadline {
            switch pair {
            case .joinWait, .joinTarget, .joinConfirm:
                stopPairing()
                failed(invalid("The pairing invitation expired."), pairing: true)
            default:
                status.invitationNotice = "The pairing invitation expired. If the other Mac showed an error, update Ararat on both Macs and create a new invitation."
                stopPairing()
            }
        } else if pair != nil, heartbeat || force {
            do { try advancePair() }
            catch {
                stopPairing()
                failed(error, pairing: true)
            }
        }
        guard store.syncActive() || slot.activated else {
            if !status.canSetUp { checkDisabled() }
            return
        }
        guard now >= nextSync else {
            if status.pending?.first == nil && status.pending?.examples.isEmpty != false {
                DispatchQueue.main.async { self.refreshDisplayedPending() }
            }
            return
        }
        var retrying = false
        do {
            var send = false
            if status.active && !status.publishing && !force {
                guard flush || due || pace.failures > 0 else { return }
                let pending = try store.syncPending()
                status.pending = pending
                let work: SyncPace.Work
                if pending.queued > 0 {
                    work = pending.visitsOnly ? .visits : .edit
                } else if pending.sealed > 0, try store.syncWriterState() != .accepted {
                    work = .edit
                } else {
                    work = .idle
                }
                send = pace.send(work, at: now, flush: flush)
                pace.checked(at: now)
                guard send || now >= pace.receive || pace.failures > 0 else { return }
                if work == .idle { send = now >= pace.writesAfter && now >= pace.visits }
            } else {
                send = now >= pace.writesAfter
            }
            if status.canSetUp {
                status.canSetUp = false
                status.progress = "Checking…"
            }
            status.active = store.syncActive()
            status.publishing = try store.syncInitialLease() != nil
            status.restoredWriter = try store.syncRestoredWriter()
            status.pinsPresent = status.restoredWriter?.pinsSurvived
            let saved = try slot.read().map { try JSONDecoder().decode(SavedGroup.self, from: $0) }
            status.storageFull = saved?.storageFull == true
            var reenrolling = saved?.reenrollment == true
            if reenrolling && status.active && !status.publishing && status.restoredWriter == nil {
                var saved = try savedGroup
                saved.reenrollment = nil
                saved.prior = nil
                try slot.save(JSONEncoder().encode(saved))
                reenrolling = false
            }
            let sameWriter = if let restored = status.restoredWriter, let saved, reenrolling {
                try syncCredentialDevice(bytes: saved.credentials) == restored.device
            } else { false }
            status.setupAvailable = (!status.active && status.restoredWriter == nil) || (reenrolling && !sameWriter)
            let publishing = status.publishing && !status.reviewingPublication
            let syncing = status.active && !status.publishing && status.restoredWriter == nil && !reenrolling
            if publishing || syncing {
                status.receiveStarted = .now
                emit(.status(status))
            }
            if !status.publishing || status.reviewingPublication {
                try releaseSavedInitialLease()
            }
            if publishing {
                retrying = true
                try publish()
            } else if syncing {
                retrying = true
                let visitsBeforeEdit = send && status.pending?.visitsFirst == true && status.pending?.visitsOnly == false
                let queued = status.pending?.queued ?? 0
                try cycle(send: send)
                if visitsBeforeEdit, let pending = status.pending, pending.queued < queued,
                   pending.queued > 0, ContinuousClock.now >= pace.writesAfter,
                   try store.syncWriterState() == .accepted {
                    try cycle(send: true)
                }
            } else if let writer = status.restoredWriter, writer.removed && !reenrolling {
                checkRemovedWriter(writer, at: now)
                return
            } else if status.restoredWriter != nil {
                status.membershipAvailable = false
                status.progress = WorkspaceSyncStatus.restored
            }
            status.receiveStarted = nil
            status.error = nil
            pace.received(at: now, jitter: Double.random(in: 0...3))
            nextSync = status.active && !status.publishing ? now : .now + .seconds(status.publishing ? 5 : 15)
            emit(.status(status))
        } catch {
            status.receiveStarted = nil
            if message(error) == "Signed roster no longer admits this device",
               let writer = try? store.syncRestoredWriter(), writer.removed {
                checkRemovedWriter(writer, at: now)
                return
            }
            failed(error, retrying: retrying)
        }
    }

    private func cycle(send: Bool) throws {
        var saved = try savedGroup
        let data = saved.credentials
        status.pinsPresent = try store.syncPinsAvailable()
        let pending = try store.syncPending()
        if status.pending?.first != pending.first { status.recordAttempt(first: nil) }
        status.pending = pending
        let before = store.syncInstallCount()
        defer {
            if before != store.syncInstallCount() { installed() }
        }
        let first = status.pending?.first
        let attempts = store.syncAttempts()
        let receipt: SyncReceipt
        do {
            receipt = try runCredentialSync(workspace: store, bytes: data, platform: platform, send: send)
        } catch {
            refreshPending()
            let transient = ["Relay request failed", "Relay returned HTTP 429", "Relay is reclaiming snapshot storage"]
            status.recordAttempt(first: send && attempts != store.syncAttempts() && !transient.contains(message(error)) && !message(error).hasPrefix("Sync is busy.") ? first : nil)
            throw error
        }
        if let full = receipt.storageFull, full != (saved.storageFull == true) {
            saved.storageFull = full ? true : nil
            try slot.save(JSONEncoder().encode(saved))
            status.storageFull = full
        }
        if send {
            sendProgress = ""
            status.waitingForLease = receipt.waitingForLease
            status.dailyLimit = receipt.dailyLimit
            if status.pending?.visitsFirst == true { pace.sentVisits(at: .now) }
        } else if receipt.headsChanged {
            retryLease(at: .now)
        }
        if let wait = receipt.wait {
            let delay = SyncPace.writeDelay(wait, lease: receipt.waitingForLease, jitter: .random(in: 0...3))
            pace.writesAfter = .now + .seconds(delay)
            status.retryAt = Date().addingTimeInterval(delay)
            sendProgress = receipt.progress
        }
        status.progress = send || sendProgress.isEmpty ? receipt.progress : sendProgress
        status.historyResume = receipt.historyResume.map { Date(timeIntervalSince1970: Double($0)) }
        if receipt.historyResume == nil { status.lastVerified = Date() }
        status.pending = try store.syncPending()
        if attempts != store.syncAttempts() { status.recordAttempt(first: receipt.wait == nil ? first : nil) }
        if receipt.historyResume != nil { return }
        let updated = receipt.group
        let epoch = updated.epochNumber()
        var devices = receipt.devices
        if send, receipt.wait == nil, devices.contains(where: { $0.own && $0.ackExpected && !$0.acknowledged }) {
            try updated.ackEpoch(platform: platform)
            devices = try updated.deviceStatus(platform: platform)
        }
        let updatedBytes = try updated.credentialBytes()
        if updatedBytes != data {
            saved.credentials = updatedBytes
            try slot.save(JSONEncoder().encode(saved))
        }
        group = updated
        let deployment = updated.deployment()
        if let capacity = receipt.capacity, let own = devices.first(where: { $0.own }) {
            status.capacityWarning = capacity.message(key: "sync-capacity-" + Self.base64url(deployment.generation + own.id))
        }
        status.deployment = deployment
        if !Set(devices.map(\.id)).isSubset(of: status.devices.map(\.id)) { status.invitationNotice = nil }
        status.devices = devices
        status.epoch = epoch
        status.membershipAvailable = try store.syncCanChangeMembership()
        recordAdmissionDates(devices)
    }

    private func requireGroup() throws -> SyncGroupAction {
        if let group { return group }
        let saved = try savedGroup
        let existing = try restoreSyncGroup(bytes: saved.credentials, platform: platform)
        backup = saved.backup
        creator = saved.creator
        group = existing
        return existing
    }

    private func publish() throws {
        if lease == nil { self.group = nil }
        let group = try requireGroup()
        var pending = try savedGroup
        status.blockedFolder = nil
        try checkProfiles(pending.newProfiles ?? [], existing: pending.newProfiles ?? [], publishing: true)
        if lease == nil, let id = try store.syncInitialLease() {
            lease = try group.resumeInitial(workspace: store, id: id, platform: platform)
        }
        guard let lease else { throw invalid("The initial publication lease is unavailable.") }
        if pending.pendingRelease != lease.leaseId() {
            pending.pendingRelease = lease.leaseId()
            try slot.save(JSONEncoder().encode(pending))
        }
        switch try group.initialStep(workspace: store, lease: lease, window: "", platform: platform) {
        case .sent:
            status.progress = "First sync"
        case .needsLease:
            self.lease = nil
        case .needsApproval:
            self.lease = nil
            try resumePreview()
            status.reviewingPublication = true
            status.progress = "Review the updated preview"
        case .installed:
            self.lease = nil
            status.publishing = false
            status.setupAvailable = false
            status.active = true
            status.pending = try store.syncPending()
            status.progress = try store.syncWriterProgress()
            status.lastVerified = Date()
            installed()
            var saved = try savedGroup
            if saved.reenrollment == true || saved.newProfiles != nil {
                saved.newProfiles = nil
                saved.reenrollment = nil
                saved.prior = nil
                try slot.save(JSONEncoder().encode(saved))
            }
            if creator { emit(.phraseCreated) }
        }
    }

    public func preflight() throws -> String { try store.initialSyncPreflight() }

    public func prepareCreate(deployment: SyncDeployment, choices: String) throws -> Data {
        try resumeReset()
        _ = try slot.read()
        guard !slot.activated && !slot.hasSaved(.pairing) else { throw invalid("This workspace already has sync credentials or an approved pairing.") }
        let path = try nextBackup()
        let action = try store.prepareSyncGenesis(origin: deployment.origin, generation: deployment.generation,
                                                  backup: path, choices: choices)
        backup = path
        creator = true
        genesis = action
        return action.provisionRequest()
    }

    public func importProof(_ proof: Data, deployment: SyncDeployment, choices: String) throws -> SyncInitialPreview {
        guard let genesis else { throw invalid("Prepare a provisioning request first.") }
        return try preparePreview(genesis.confirmProvision(operatorKey: deployment.operator, proof: proof, platform: platform),
                                  choices: choices)
    }

    private func preparePreview(_ action: SyncGroupAction, choices: String,
                                reenrollment: Bool = false, prior: Data? = nil) throws -> SyncInitialPreview {
        if backup == nil {
            let path = try nextBackup()
            try store.initialSyncBackup(path: path)
            backup = path
        }
        guard let backup else { throw invalid("The local backup is unavailable.") }
        let saved = SavedGroup(credentials: try action.credentialBytes(), backup: backup, creator: creator,
                               reenrollment: reenrollment ? true : nil, prior: prior)
        try slot.save(JSONEncoder().encode(saved))
        group = action
        status.storageFull = false
        status.capacityWarning = nil
        status.dailyLimit = nil
        status.waitingForLease = false
        sendProgress = ""
        pace.writesAfter = .now
        if pace.retryAfter <= .now { status.retryAt = nil }
        status.setupAvailable = true
        status.canSetUp = false
        status.progress = "Checking…"
        emit(.status(status))
        return try preview(choices: choices)
    }

    public func resumePreview() throws {
        let draft = try SyncReviewDraft.read(backup: savedGroup.backup)
        _ = try preview(choices: draft?.choices ?? "{}", answers: draft?.answers)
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
        if try store.syncInitialLease() == nil, try !store.initialBackupMatches(path: saved.backup) {
            let refreshed = try nextBackup()
            try store.initialSyncBackup(path: refreshed)
            try SyncReviewDraft.discard(backup: saved.backup)
            saved.backup = refreshed
            try slot.save(JSONEncoder().encode(saved))
            backup = refreshed
        }
        let backup = saved.backup
        let preview = if saved.reenrollment == true, try store.syncRestoredWriter() != nil {
            try group.reenrollmentPreview(workspace: store,
                review: SyncEnrollmentPreview(backup: backup, choices: choices, priorCredentials: saved.prior), platform: platform)
        } else {
            try group.initialPreview(workspace: store, backup: backup, choices: choices, platform: platform)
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
        let event = WorkspaceSyncEvent.preview(preview, answers)
        pendingPreview = event
        emit(event)
    }

    public func closePreview() { pendingPreview = nil }

    private func checkProfiles(_ names: [String], existing: [String], publishing: Bool = false) throws {
        guard !names.isEmpty else { return }
        guard let userData else { throw invalid("The browser profile folder is unavailable.") }
        let registered = store.snapshot(windowId: "").profiles.map(\.directory) + store.blockedProfileDirectories()
        for name in names {
            if existing.contains(name) {
                do {
                    try SyncProfileDirectory.resume(name, in: userData, registered: registered)
                } catch {
                    if publishing && !registered.contains(where: { $0.caseInsensitiveCompare(name) == .orderedSame }) {
                        status.blockedFolder = userData.appendingPathComponent(name)
                        throw invalid("Ararat needs an empty folder. Move the new profile folder shown in Finder to a safe place. Ararat will retry automatically.")
                    }
                    throw error
                }
            } else {
                try SyncProfileDirectory.create(name, in: userData, registered: registered)
            }
        }
    }

    public func approvePreview(_ preview: SyncInitialPreview, choices: String) throws {
        let started = beginFirstFetch()
        defer { endFirstFetch(started) }
        guard preview.readiness, let backup else { throw invalid("Resolve the preview choices first.") }
        let group = try requireGroup()
        if status.reviewingPublication {
            try releaseSavedInitialLease()
        } else if try store.syncInitialLease() != nil {
            throw invalid("Initial publication is already in progress.")
        }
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
            try slot.save(JSONEncoder().encode(saved))
        }
        try checkProfiles(names, existing: existing)
        let lease = try group.initialAcquire(platform: platform)
        saved.pendingRelease = lease.leaseId()
        let pending: Data
        do {
            pending = try JSONEncoder().encode(saved)
            try slot.save(pending)
        } catch {
            try? group.initialRelease(lease: lease, platform: platform)
            throw error
        }
        if status.reviewingPublication {
            try group.initialReapprove(workspace: store, lease: lease, approval: preview.approval, choices: choices, platform: platform)
        } else if saved.reenrollment == true, try store.syncRestoredWriter() != nil {
            do {
                try group.beginReenrollment(workspace: store, lease: lease,
                    review: SyncEnrollmentPreview(backup: backup, choices: choices, priorCredentials: saved.prior),
                    approval: preview.approval, platform: platform)
            } catch CoreError.Store(let message) where message == "The verified group is not ready for this initial publication role" {
                guard try slot.read() == pending else { throw invalid(message) }
                saved.pendingRelease = nil
                try slot.save(JSONEncoder().encode(saved))
                try offerReset(unfinished: true)
                return
            }
        } else {
            try group.initialBegin(workspace: store, lease: lease,
                approved: SyncInitialApproval(backup: backup, approval: preview.approval, choices: choices, creator: creator),
                platform: platform)
        }
        self.lease = lease
        pendingPreview = nil
        status.reviewingPublication = false
        status.publishing = true
        status.progress = "Waiting to send"
        emit(.status(status))
        nextSync = .now
    }

    private func releaseSavedInitialLease() throws {
        guard slot.contains(.group) else { return }
        var saved = try savedGroup
        guard let released = saved.pendingRelease else { return }
        try requireGroup().releaseInitialId(id: released, platform: platform)
        saved.pendingRelease = nil
        try slot.save(JSONEncoder().encode(saved))
    }

    public func showPhrase() throws -> String { try requireGroup().recoveryPhrase() }

    private func verifiedCandidateReset() throws -> SyncReset? {
        guard let resetKeys, !store.syncActive(), group == nil, genesis == nil, lease == nil,
              pair == nil, recovery == nil, rotation == nil, replacement == nil,
              try store.syncInitialLease() == nil, try platform.pinRead() == nil,
              try slot.read(.recoveryCandidate) != nil,
              try SyncCredentialItem.enrollment.allSatisfy({ try slot.read($0) == nil }),
              try resetKeys.legacy.allSatisfy({ old in
                  try old.pins.pinRead() == nil && SyncCredentialItem.allCases.allSatisfy { try old.credentials.read($0) == nil }
              })
        else { return nil }
        return SyncReset(unfinished: false, manifest: try resetKeys.manifest(), proof: nil)
    }

    func recoveryCandidate<T>(_ start: (Data?) throws -> (T, Data)) throws -> T {
        status.candidateReset = nil
        recovery = nil
        defer { emit(.status(status)) }
        let saved = try slot.read(.recoveryCandidate)
        do {
            let (action, credential) = try start(saved)
            guard try slot.read(.recoveryCandidate) == saved else { throw invalid("The sync keys changed.") }
            if saved != credential {
                if let saved { try checkRecoveryCandidate(saved: saved, next: credential) }
                try slot.save(credential, as: .recoveryCandidate)
            }
            return action
        } catch CoreError.Store(let message) where message == "This Mac is still joining another sync group. Enter that group’s recovery phrase to finish, or reset sync on this Mac to start over." {
            status.candidateReset = try verifiedCandidateReset()
            throw invalid(message)
        }
    }

    public func recoveryPreview(phrase: String, deployment: SyncDeployment) throws -> WorkspaceRecoveryReview? {
        try resumeReset()
        _ = try slot.read()
        let restored = try store.syncRestoredWriter()
        guard (!slot.activated || restored != nil) && !slot.hasSaved(.pairing) && !slot.hasSaved(.replacement)
            && !slot.hasSaved(.rotation) else {
            throw invalid("This workspace already has sync credentials or a pending enrollment.")
        }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        backup = path
        let action = try recoveryCandidate { saved in
            let action = try startSyncRecovery(saved: saved, phrase: phrase, origin: deployment.origin,
                generation: deployment.generation, operator: deployment.operator, platform: platform)
            recoveryRestored = restored == nil ? nil : try action.restoredId(workspace: store)
            return (action, try action.candidateCredential())
        }
        if let joined = action.joinedGroup() {
            let started = beginFirstFetch(.recovery)
            defer { endFirstFetch(started) }
            recovery = nil
            creator = false
            _ = try preparePreview(joined, choices: "{}")
            try slot.remove(.recoveryCandidate)
            return nil
        }
        recovery = action
        let devices = action.recoveryDevices()
        recordAdmissionDates(devices)
        emit(.status(status))
        return WorkspaceRecoveryReview(devices: devices, replaced: recoveryRestored, replacement: try action.replacementId())
    }

    public func recoveryCandidates(lost: [Data]) throws -> [Data] {
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        return try recovery.recoveryCandidates(namedLost: lost)
    }

    public func recoveryStreams() throws -> [SyncRecoveryStream] {
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        return try recovery.recoveryStreams(platform: platform)
    }

    public func verifyRecoveryCut(streams: [SyncRecoveryStream], reset: Bool) throws -> SyncRecoveryCut {
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        let started = beginFirstFetch(.recovery)
        defer { endFirstFetch(started) }
        return try recovery.verifyRecoveryCut(workspace: store, streams: streams, resetClock: reset, platform: platform)
    }

    public func confirmRecovery(lost: [Data], keep: [Data], cut: SyncRecoveryCut?) throws -> SyncInitialPreview? {
        let started = beginFirstFetch(.recovery)
        defer { endFirstFetch(started) }
        guard let recovery else { throw invalid("Enter the recovery phrase first.") }
        if let replaced = recoveryRestored, !lost.contains(replaced) {
            throw invalid("Confirm the restored writer's full device ID before replacing it.")
        }
        if lost.isEmpty {
            creator = false
            let preview = try preparePreview(recovery.add(platform: platform), choices: "{}")
            self.recovery = nil
            try slot.remove(.recoveryCandidate)
            return preview
        }
        let directory = try rotationDirectory()
        let prior = if recoveryRestored != nil {
            try (try? savedGroup.credentials) ?? recovery.priorCredentials()
        } else { nil as Data? }
        let selection = SyncRecoverySelection(lost: lost, keep: keep, cutoffCbor: cut?.cutoff,
                                              resetMillis: cut?.resetMillis, frozenCbor: cut?.frozen)
        let job = try recovery.beginRecoveryUpload(workspace: store, selection: selection, directory: directory, platform: platform)
        try queueRotation(SavedRotation(job: job, directory: directory, backup: backup, recovery: true,
                                        reenrollment: recoveryRestored != nil, prior: prior))
        self.recovery = nil
        try slot.remove(.recoveryCandidate)
        return nil
    }

    public func removalCandidates(lost: [Data]) throws -> [Data] {
        try requireMembershipWriter()
        let current = try requireGroup()
        let candidates = try current.removalCandidates(lost: lost)
        rotation = current
        return candidates
    }

    public func rotate(lost: [Data], keep: [Data]) throws {
        guard let rotation else { throw invalid("Review the removal candidates first.") }
        let started = beginFirstFetch()
        defer { endFirstFetch(started) }
        let directory = try rotationDirectory()
        let job = try rotation.beginRotationUpload(workspace: store, lost: lost, keep: keep, directory: directory, platform: platform)
        try queueRotation(SavedRotation(job: job, directory: directory, backup: nil, recovery: false,
                                        reenrollment: false, prior: nil))
        self.rotation = nil
    }

    public func fenceRestoredCopy() throws {
        try store.fenceSyncRestore()
        status.restoredWriter = try store.syncRestoredWriter()
        status.progress = WorkspaceSyncStatus.restored
        status.membershipAvailable = false
        emit(.status(status))
    }

    public func reviewRestoredReplacement() throws -> WorkspaceReplacementReview? {
        guard !slot.hasSaved(.replacement) && !slot.hasSaved(.rotation) else { throw invalid("A membership change is already pending.") }
        let saved = try savedGroup
        let backup = try nextBackup()
        try store.initialSyncBackup(path: backup)
        let review: SyncReplacementReview
        do {
            review = try prepareSyncReplacement(workspace: store, credentials: saved.credentials, platform: platform)
        } catch CoreError.Store(let message) where message == "Signed roster no longer admits this device" {
            if let writer = try store.syncRestoredWriter(), writer.removed {
                checkRemovedWriter(writer, at: .now)
            } else {
                try offerReset(unfinished: false)
            }
            return nil
        }
        replacement = SavedReplacement(prior: saved.credentials, backup: backup, old: review.oldDevice,
                                       new: review.newDevice, candidate: review.candidate, predecessor: review.predecessor)
        return WorkspaceReplacementReview(old: review.oldDevice, new: review.newDevice)
    }

    public func confirmRestoredReplacement() throws {
        guard let replacement else { throw invalid("Review both writer IDs before replacing the restored writer.") }
        try slot.save(JSONEncoder().encode(replacement), as: .replacement)
        self.replacement = nil
        status.replacing = true
        nextSync = .now
        emit(.status(status))
    }

    private func continueReplacement() throws {
        status.replacing = true
        let started = beginFirstFetch(.replacement)
        defer { endFirstFetch(started) }
        guard let data = try slot.read(.replacement) else { throw invalid("Pending replacement credentials are unavailable.") }
        let saved = try JSONDecoder().decode(SavedReplacement.self, from: data)
        let action = try replaceSyncWriter(workspace: store, credentials: saved.prior, review: saved.review, platform: platform)
        backup = saved.backup
        creator = false
        _ = try preparePreview(action, choices: "{}", reenrollment: true, prior: saved.prior)
        try slot.remove(.replacement)
        status.replacing = false
    }

    private func rotationDirectory() throws -> String {
        guard !slot.hasSaved(.rotation) else { throw invalid("A rotation is already pending.") }
        return try nextBackup() + ".rotation"
    }

    private func queueRotation(_ saved: SavedRotation) throws {
        try slot.save(JSONEncoder().encode(saved), as: .rotation)
        status.rotating = true
        status.membershipAvailable = false
        status.progress = "Rotation snapshot queued"
        nextSync = .now
        emit(.status(status))
    }

    private func continueRotation() throws {
        status.rotating = true
        guard let data = try slot.read(.rotation) else { throw invalid("Pending rotation credentials are unavailable.") }
        var saved = try JSONDecoder().decode(SavedRotation.self, from: data)
        if !saved.recovery, try !store.syncCanChangeMembership() {
            throw invalid("The writer was fenced before the rotation finished.")
        }
        switch try advanceSyncRotation(bytes: saved.job, directory: saved.directory, platform: platform) {
        case .progress(let job, let sent, let total):
            saved.job = job
            try slot.save(JSONEncoder().encode(saved), as: .rotation)
            status.progress = "Rotation snapshot \(sent) of \(total) chunks accepted"
            nextSync = .now.advanced(by: .seconds(5))
        case .finished(let credentials):
            if saved.recovery {
                backup = saved.backup
                creator = false
                let action = try restoreSyncGroup(bytes: credentials, platform: platform)
                _ = try preparePreview(action, choices: "{}", reenrollment: saved.reenrollment, prior: saved.prior)
            } else {
                try cycle(send: ContinuousClock.now >= pace.writesAfter)
                emit(.phraseCreated)
            }
            try finishRotation(saved)
        case .expired:
            try finishRotation(saved)
            throw invalid("The rotation lease expired or the roster changed. Review the current cut before starting a new rotation.")
        }
    }

    private func finishRotation(_ saved: SavedRotation) throws {
        try slot.remove(.rotation)
        try? FileManager.default.removeItem(atPath: saved.directory)
        status.rotating = false
        nextSync = .now
    }

    public func invite() throws -> WorkspaceSyncInvite {
        try requireMembershipWriter()
        let group = try requireGroup()
        let deadline = ContinuousClock.now.advanced(by: invitationLifetime)
        let invite = try group.createInvitation(platform: platform)
        pair = .sponsorWait(group, invite)
        pairDeadline = deadline
        status.invitationNotice = nil
        emit(.status(status))
        return WorkspaceSyncInvite(link: "ararat-sync:" + Self.base64url(invite.rendezvous),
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

    public func joinPair(deployment: SyncDeployment, link: String, code: String) throws {
        try resumeReset()
        _ = try slot.read()
        guard !slot.activated && !slot.hasSaved(.pairing) else { throw invalid("This workspace already has sync credentials or an approved pairing.") }
        let id = link.hasPrefix("ararat-sync:") ? String(link.dropFirst("ararat-sync:".count)) : link
        guard let rendezvous = Self.decodeBase64url(id, count: 16) else { throw invalid("Enter a valid pairing link or rendezvous ID.") }
        guard code.utf8.count == 8, code.utf8.allSatisfy({ (48...57).contains($0) }) else {
            throw invalid("Invalid invitation or eight-digit code")
        }
        let path = try nextBackup()
        try store.initialSyncBackup(path: path)
        backup = path
        let device = try SyncDeviceAction.generate()
        let reservation = try device.reserveInvitation(deployment: deployment, rendezvous: rendezvous, platform: platform)
        let started = try startSyncPairing(rendezvous: rendezvous, code: code, expires: reservation.expires, now: reservation.now)
        try device.sendPairingStart(deployment: deployment, rendezvous: rendezvous, slot: reservation.slot, ke1: started.ke1, platform: platform)
        pair = .joinWait(deployment, rendezvous, device, reservation, started.joiner)
        pairDeadline = .now.advanced(by: .seconds(min(reservation.expires - reservation.now, 300)))
    }

    public func cancelPairing() throws {
        if slot.hasSaved(.pairing) { try slot.remove(.pairing) }
        if status.errorFromPairing { status.error = nil }
        stopPairing()
    }

    private func stopPairing() {
        pair = nil
        pairDeadline = nil
        visiblePairApproval = nil
        status.resumingPairing = false
        emit(.pairingFinished)
        emit(.status(status))
    }

    public func approvePairing() throws {
        switch pair {
        case .sponsorConfirm(let group, let invite, let channel, let candidate):
            try requireMembershipWriter()
            let message = try channel.confirm(candidate: candidate, group: group, now: group.relaySeconds(platform: platform))
            try group.pairingSend(rendezvous: invite.rendezvous, ordinal: 2, payload: message, platform: platform)
            pair = .sponsorCommit(group, invite, channel)
        case .joinConfirm(let deployment, let rendezvous, let device, let reservation, let channel, let target):
            guard let backup else { throw invalid("The local backup is unavailable.") }
            let time = try device.pairingSeconds(deployment: deployment, platform: platform)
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
        let pending = SavedPair(origin: deployment.origin, generation: deployment.generation, operatorKey: deployment.operator,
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
                let candidate = try channel.candidate(payload: payload, now: group.relaySeconds(platform: platform))
                pair = .sponsorConfirm(group, invite, channel, candidate)
                let approval = WorkspaceSyncEvent.sponsorApproval(try syncCandidateCode(candidate: candidate))
                visiblePairApproval = approval
                emit(approval)
            }
        case .sponsorCommit(let group, let invite, let channel):
            try requireMembershipWriter()
            if let proof = try group.pairingInbox(rendezvous: invite.rendezvous, ordinal: 4, platform: platform) {
                _ = try channel.admit(payload: proof, group: group, platform: platform)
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
        if slot.activated {
            try slot.remove(.pairing)
            stopPairing()
            return
        }
        guard let data = try slot.read(.pairing) else { throw invalid("Pending pairing credentials are unavailable.") }
        let saved = try JSONDecoder().decode(SavedPair.self, from: data)
        let deployment = SyncDeployment(origin: saved.origin, generation: saved.generation, operator: saved.operatorKey)
        let device = try SyncDeviceAction.restorePairingCredential(bytes: saved.device)
        status.resumingPairing = true
        emit(.status(status))
        let action: SyncGroupAction
        do {
            action = try device.finishPairing(workspace: store, origin: saved.origin, generation: saved.generation,
                                             operator: saved.operatorKey, rendezvous: saved.rendezvous, platform: platform)
        } catch CoreError.Store(let message) where ["Relay returned HTTP 401", "Relay returned HTTP 403", "Relay returned HTTP 404"].contains(message) {
            let now = try device.pairingSeconds(deployment: deployment, platform: platform)
            guard now < saved.expires else { throw invalid("This invitation expired before admission could be verified.") }
            try device.pairingSend(deployment: deployment, rendezvous: saved.rendezvous, slot: saved.slot, ordinal: 4,
                                   payload: saved.message, platform: platform)
            nextSync = .now.advanced(by: .seconds(5))
            return
        }
        backup = saved.backup
        creator = false
        _ = try preparePreview(action, choices: "{}")
        try slot.remove(.pairing)
        stopPairing()
        status.error = nil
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

    private func requireMembershipWriter() throws {
        guard status.membershipAvailable, try store.syncCanChangeMembership() else {
            throw invalid("Membership changes require an active verified writer.")
        }
    }
}
