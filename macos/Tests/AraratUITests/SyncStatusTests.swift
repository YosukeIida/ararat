import SQLite3
import AppKit
import AraratEngineAPI
import CryptoKit
import LocalAuthentication
import SwiftUI
import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

private final class StatusStore: WorkspaceStore, @unchecked Sendable {
    var recentSpace: String? = "home"
    override func mostRecentSpace() -> String? { recentSpace }

    private var expiryCalls: [String] = []
    private var subtractions: [UInt64] = []
    var expiryWindows: [String] { lock.withLock { expiryCalls } }
    var shownCounts: [UInt64] { lock.withLock { subtractions } }
    let expiryGate = DispatchSemaphore(value: 0)
    var stopRead: Int?
    private var receivedArchive: UInt64 = 0
    func receiveArchiveChange() { lock.withLock { receivedArchive += 1 } }
    override func archiveInstallCount() -> UInt64 {
        super.archiveInstallCount() + lock.withLock { receivedArchive }
    }

    override func replicaArchiveExpiry(windowId: String, nowMs: UInt64) throws -> SyncArchiveExpiry? {
        precondition(!Thread.isMainThread)
        let result = try super.replicaArchiveExpiry(windowId: windowId, nowMs: nowMs)
        let stop = lock.withLock {
            expiryCalls.append(windowId)
            return expiryCalls.count == stopRead
        }
        if stop { #expect(expiryGate.wait(timeout: .now() + 10) == .success) }
        return result
    }

    override func dismissArchiveRemovals(shown: UInt64) throws {
        precondition(!Thread.isMainThread)
        try super.dismissArchiveRemovals(shown: shown)
        lock.withLock { subtractions.append(shown) }
    }
    private let lock = NSLock()
    private var enabled = true
    var waits = false
    var recordPolls = false
    var deviceIDs: [Data] = []
    var scheduleError: CoreError?
    var limit: SyncSendLimit?
    var rotation: SyncReplicaRotation = .idle
    var recoverySteps: [Result<SyncReplicaRecoveryStep, CoreError>] = []
    var removedDuringRecovery = false
    var recoveryCalls = 0
    var recoveryRetries = 0
    var cancellable = true
    var newerWriter: Data?
    override func newerRecoveryWriter(platform: SyncPlatform) throws -> Data? { newerWriter }
    override func canCancelReplicaRecovery(platform: SyncPlatform) throws -> Bool { cancellable }
    override func previewRecoveredMerge(backup: String, choices: String, platform: SyncPlatform) throws -> SyncInitialPreview? {
        nil
    }
    override func canCancelReplicaRotation(bytes: Data) throws -> Bool { cancellable }
    override func advanceReplicaRecovery(approval: SyncInitialApproval?, platform: SyncPlatform) throws -> SyncReplicaRecoveryStep {
        recoveryCalls += 1
        if removedDuringRecovery { try platform.recoveryClear(expected: Data([9])) }
        return try recoverySteps.removeFirst().get()
    }
    override func retryReplicaRecovery(platform: SyncPlatform) throws -> SyncReplicaRecoveryStep {
        recoveryRetries += 1
        return try advanceReplicaRecovery(approval: nil, platform: platform)
    }
    var stallCancellation = false
    var cancellationCalls = 0
    var cancelStep: SyncReplicaRecoveryStep = .cancelled
    override func cancelReplicaRecovery(previous: Data?, platform: SyncPlatform) throws -> SyncReplicaRecoveryStep {
        cancellationCalls += 1
        if stallCancellation {
            guard !Thread.isMainThread else { throw CoreError.Store(message: "Main thread blocked") }
            Thread.sleep(forTimeInterval: 0.1)
            throw CoreError.Store(message: "Relay unavailable")
        }
        if cancelStep == .cancelled || cancelStep == .installed { try platform.recoveryClear(expected: Data([9])) }
        return cancelStep
    }
    var rotationError: CoreError?
    var prepareError: CoreError?
    var backupChanged = false
    override func replicaBackupMatches(path: String) throws -> Bool {
        if backupChanged { return false }
        return try super.replicaBackupMatches(path: path)
    }
    var preparedAfter: Int?
    var steps: [Bool] = []
    var completeReplacement = false
    var replacementError: CoreError?
    var reviewError: CoreError?
    var failNextFinish: MemorySlot?
    override func finishNewGroup(credentials: Data) throws -> Bool {
        let platform = failNextFinish
        failNextFinish = nil
        platform?.pinFailure = .Store(message: "Could not read sync pins (-25308).")
        defer { platform?.pinFailure = nil }
        return try super.finishNewGroup(credentials: credentials)
    }
    override func verifyGroupRetirement(credentials: Data, platform: SyncPlatform) throws {
        try super.verifyGroupRetirement(credentials: credentials, platform: platform)
        retired = try super.replicaRetired()
    }
    override func reviewReplicaReplacement(credentials: Data, platform: SyncPlatform) throws -> SyncReplacementReview {
        if let reviewError { throw reviewError }
        if let newReset {
            return SyncReplacementReview(oldDevice: try syncCredentialDevice(bytes: credentials), newDevice: Data(repeating: 7, count: 32),
                candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: newReset)
        }
        return try super.reviewReplicaReplacement(credentials: credentials, platform: platform)
    }
    var newReset: SyncCopyReset?
    var confirmations: [SyncReplacementReview] = []
    override func refreshReplicaReplacement(credentials: Data, review: SyncReplacementReview, platform: SyncPlatform) throws -> SyncReplacementReview {
        guard let newReset else {
            return try super.refreshReplicaReplacement(credentials: credentials, review: review, platform: platform)
        }
        var refreshed = review
        refreshed.reset = newReset
        return refreshed
    }
    var epochs: (before: UInt64, after: UInt64)?
    override func savedEpoch() throws -> UInt64 {
        guard let epochs else { return try super.savedEpoch() }
        return confirmations.isEmpty ? epochs.before : epochs.after
    }
    override func replaceReplicaWriter(credentials: Data, review: SyncReplacementReview, platform: SyncPlatform) throws -> Data {
        confirmations.append(review)
        if let replacementError { throw replacementError }
        if completeReplacement { return credentials }
        return try super.replaceReplicaWriter(credentials: credentials, review: review, platform: platform)
    }
    var pendingInstallation: Data?
    override func pendingReplicaInstallation() throws -> Data? { pendingInstallation }
    var retired = false
    var retiredByRemoval = false
    override func replicaWriterIdentity(bytes: Data) throws -> SyncRestoredWriter {
        var writer = try super.replicaWriterIdentity(bytes: bytes)
        if retiredByRemoval { writer.removed = true }
        return writer
    }
    var activeSuccessor: Data?
    override func activeReplicaReplacement() throws -> Data? { activeSuccessor }
    var installsWhenAsked = false
    private var installsFromQuestions: UInt64 = 0
    override func syncInstallCount() -> UInt64 {
        super.syncInstallCount() + lock.withLock { installsFromQuestions }
    }
    override func replicaRetired() throws -> Bool {
        lock.withLock {
            if installsWhenAsked { installsFromQuestions += 1 }
            installsWhenAsked = false
        }
        return retired
    }
    var rejoined = false
    var moved = false
    override func movedPairing() throws -> Bool { try moved || super.movedPairing() }
    override func replicaInstalled(bytes: Data) throws -> Bool { try rejoined || super.replicaInstalled(bytes: bytes) }
    var rotationReads = 0
    override func replicaRotationStatus(bytes: Data) throws -> SyncReplicaRotation {
        rotationReads += 1
        return rotation
    }
    override func reviewReplicaRotation(bytes: Data, lost: [Data], platform: SyncPlatform) throws -> SyncReplicaRotationReview {
        SyncReplicaRotationReview(predecessor: Data([9]), lost: lost, candidates: lost)
    }
    override func prepareReplicaRotation(bytes: Data, review: SyncReplicaRotationReview, keep: [Data], platform: SyncPlatform) throws {
        if let prepareError { throw prepareError }
        preparedAfter = polls.count
        rotation = .pending(lost: review.lost)
    }
    override func advanceReplicaRotation(bytes: Data, cancel: Bool, platform: SyncPlatform) throws -> SyncReplicaRotation {
        steps.append(cancel)
        if let rotationError { throw rotationError }
        rotation = cancel ? .idle : .unseen(hash: Data([8]))
        return cancel ? .idle : .installing
    }
    var phraseError: CoreError?
    var expectedPhraseNotice: Data? = Data([8])
    private var phraseReadCount = 0
    var phraseReads: Int { lock.withLock { phraseReadCount } }
    override func replicaPhrase(bytes: Data, notice: Data?, platform: SyncPlatform) throws -> String {
        lock.withLock { phraseReadCount += 1 }
        if let phraseError { throw phraseError }
        guard notice == expectedPhraseNotice else { throw CoreError.Store(message: "Unexpected notice") }
        return "fixture"
    }
    override func replicaPhraseSeen(hash: Data) throws {
        if let rotationError { throw rotationError }
        rotation = .idle
    }
    var pollError: CoreError?
    var beforePoll: (() -> Void)?
    var progress: SyncReplicaProgress = .current
    private(set) var schedules: [Bool] = []
    private(set) var flushes: [Bool] = []
    var matched: UInt64?
    var loss: SyncRestoreNotice?
    var readFailure: CoreError?
    var dismissFailure: CoreError?
    var dismissed: [UInt64] = []

    private var reads = 0
    var restoreReads: Int { lock.withLock { reads } }

    private var retainedDevices: [Data] = []
    var notRemoved: [Data] {
        get { lock.withLock { retainedDevices } }
        set { lock.withLock { retainedDevices = newValue } }
    }
    override func dismissReplicaNotRemoved(devices: [Data]) throws {
        if devices == notRemoved { notRemoved = [] }
    }

    override func replicaNotices() throws -> SyncNotices {
        precondition(!Thread.isMainThread)
        lock.withLock { reads += 1 }
        if let readFailure { throw readFailure }
        return SyncNotices(restore: loss, notRemoved: notRemoved)
    }

    override func dismissReplicaRestores(first: UInt64, count: UInt64) throws -> SyncRestoreNotice? {
        precondition(!Thread.isMainThread)
        if let dismissFailure { throw dismissFailure }
        guard let current = loss, current.first == first else { return loss }
        dismissed.append(count)
        loss = count == current.count ? nil : SyncRestoreNotice(first: first + count, count: current.count - count,
                                                               title: "Next", url: nil, reason: .retryDeadline)
        return loss
    }

    var sent: [UInt64]?
    var unsent: UInt64 = 0
    var unsentItems: UInt64 = 0
    var nextSend: UInt64?
    var sealed: UInt64 = 0
    private(set) var confirmed: [SyncResetReview] = []

    override func confirmReplicaReset(review: SyncResetReview) throws {
        guard progress == .review(review: review) else {
            throw CoreError.Sync(message: "Stale reset confirmation", kind: .reviewRequired)
        }
        confirmed.append(review)
        progress = .current
        matched = review.edits
    }

    override func dismissReplicaMatch() throws { matched = nil }
    private(set) var polls: [Bool] = []
    private(set) var requests = 0
    private(set) var snapshots = 0

    override func snapshot(windowId: String) -> WorkspaceSnapshot {
        snapshots += 1
        return super.snapshot(windowId: windowId)
    }

    override func scheduleReplica(bytes: Data, platform: SyncPlatform, resumed: Bool) throws -> UInt64? {
        schedules.append(resumed)
        if let scheduleError { throw scheduleError }
        if limit == .oversized { return nil }
        if recordPolls || waits { return try replicaPending().edits > 0 ? 3 : nil }
        return try super.scheduleReplica(bytes: bytes, platform: platform, resumed: resumed)
    }

    override func runReplicaSync(bytes: Data, platform: SyncPlatform, periodic: Bool, flush: Bool) throws -> SyncReplicaCycle {
        if recordPolls {
            polls.append(periodic)
            flushes.append(flush)
            beforePoll?()
            if let pollError { throw pollError }
            if sent != nil && unsent > 0 {
                sent?.append(unsent)
                unsent = 0
            }
            let counts = try replicaPending()
            return SyncReplicaCycle(group: Data(repeating: 42, count: 16), devices: deviceIDs, pending: counts.edits, pendingItems: counts.items,
                                    sealed: counts.sealed, limit: limit, installed: false, matched: matched, nextSendSeconds: nextSend, progress: progress)
        }
        if !waits { return try super.runReplicaSync(bytes: bytes, platform: platform, periodic: periodic, flush: flush) }
        requests += 1
        let counts = try replicaPending()
        return SyncReplicaCycle(group: Data(), devices: [], pending: counts.edits, pendingItems: counts.items,
                                sealed: counts.sealed, limit: limit, installed: false, matched: nil, nextSendSeconds: nil,
                                progress: .wait(retryAtSeconds: 1030, relayNowSeconds: 1000))
    }

    private var delay = false
    let reading = DispatchSemaphore(value: 0)
    let finish = DispatchSemaphore(value: 0)

    func turnOff() { lock.withLock { enabled = false } }
    func delayRead() { lock.withLock { delay = true } }
    func resumeRead() {
        lock.withLock { delay = false }
        finish.signal()
    }
    override func replicaActive() -> Bool { lock.withLock { enabled } && super.replicaActive() }

    override func replicaPending() throws -> SyncReplicaPending {
        let pending = try super.replicaPending()
        if lock.withLock({ delay }) {
            reading.signal()
            _ = finish.wait(timeout: .now() + 4)
        }
        return SyncReplicaPending(replacementEdits: pending.replacementEdits + unsent, sealed: pending.sealed + sealed, edits: pending.edits + unsent + sealed, items: pending.items + unsentItems)
    }
}

func fixtureGroup(epoch: Int = 1) throws -> Data {
    let seed = Data(repeating: 45, count: 32)
    let key = try Curve25519.Signing.PrivateKey(rawRepresentation: seed).publicKey.rawRepresentation
    let content = [Int](repeating: 44, count: 32)
    let values: [String: Any] = [
        "origin": "https://relay.test", "group": [Int](repeating: 42, count: 16),
        "generation": [Int](repeating: 43, count: 16), "genesis": Array(key), "operator": Array(key),
        "signing": Array(seed), "sealing": content, "content": content, "recovery": content, "epoch": epoch
    ]
    let credentials = try JSONSerialization.data(withJSONObject: values)
    return try JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: credentials, backup: "", creator: false, replica: true))
}

private struct FixtureCredentials: SyncCredentialSlot {
    let store: StatusStore
    let data: Data
    var marker: SyncCredentialItem?

    init(store: StatusStore) throws {
        self.store = store
        data = try fixtureGroup()
    }

    func contains(_ item: SyncCredentialItem) -> Bool { marker == item || item == .group && store.replicaActive() }
    func read(_ item: SyncCredentialItem) throws -> Data? { item == .group && contains(item) ? data : nil }
    func save(_ data: Data, as item: SyncCredentialItem) throws { Issue.record("Unexpected credential write") }
    func remove(_ item: SyncCredentialItem) throws { Issue.record("Unexpected credential removal") }
}

@Test @MainActor
func syncStatusDuringReceive() async throws {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let entered = DispatchSemaphore(value: 0)
    let resume = DispatchSemaphore(value: 0)
    platform.onRequest = {
        entered.signal()
        _ = resume.wait(timeout: .now() + 12)
    }
    defer { resume.signal() }
    let fixture = try WorkspaceStore.openReplicaFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: try FixtureCredentials(store: store), installed: {})
    let before = SyncSettingsModel(sync: sync)
    #expect(before.status.connectionStatus == "Checking…")
    var notices: [String] = []
    let observation = before.$status.sink { notices.append($0.connectionStatus) }
    defer { observation.cancel() }
    before.attach()
    sync.perform({ $0.retry() }) { _ in }
    var started = false
    try await waitUntil {
        if !started { started = entered.wait(timeout: .now()) == .success }
        return started && before.status.active
    }
    let start = try #require(before.status.receiveStarted)
    #expect(!before.status.receiving(at: start + .milliseconds(2999)))
    #expect(before.status.receiving(at: start + .seconds(3)))
    store.loss = SyncRestoreNotice(first: 0, count: 1, title: "Offline", url: nil, reason: .remoteDeletion)
    let during = SyncSettingsModel(sync: sync)
    during.attach()
    #expect(during.status.active)
    #expect(during.status.connectionStatus != "Sync is off")
    try await waitUntil { notices.contains("Receiving edits…") && during.status.restoreNotice == store.loss }
    #expect(before.status.connectionStatus == "Receiving edits…")
    #expect(during.status.connectionStatus == "Receiving edits…")
    #expect(notices.contains("Receiving edits…"))
    #expect(during.status.restoreNotice == store.loss)

    before.detach()
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    sync.workspaceChanged()
    let pending = try store.replicaPending().edits
    #expect(pending > 0)
    try await waitUntil { during.status.pending?.queued == pending }
    #expect(during.status.connectionStatus == "Waiting to send")
    #expect(during.status.pending?.queued == pending)
    var checking = during.status
    checking.pending?.items = 30
    #expect(checking.waitingEdits(1) == "1 edit waiting (30 tabs and folders left to send)")
    #expect(checking.waitingEdits(2) == "2 edits waiting (30 tabs and folders left to send)")
    let ending = SyncSettingsModel(sync: sync)
    ending.attach()
    resume.signal()
    try await waitUntil { ending.status.error != nil && during.status.error != nil }
    #expect(ending.status.error != nil)
    #expect(during.status.error != nil)
    #expect(before.status.error == nil)
    ending.detach()
    store.delayRead()
    sync.workspaceChanged()
    var waiting = false
    try await waitUntil {
        if !waiting { waiting = store.reading.wait(timeout: .now()) == .success }
        return waiting
    }
    #expect(during.status.pending?.queued == pending)
    let delayed = try #require(sync.pendingRead)
    store.turnOff()
    try platform.removePins()
    await withCheckedContinuation { done in
        sync.perform({ $0.retry() }) { _ in done.resume() }
    }
    #expect(during.status.connectionStatus == "Sync is off")
    store.resumeRead()
    await delayed.value
    #expect(!during.status.active && during.status.pending == nil)
    during.detach()
}

@Test @MainActor
func syncStatusDisabledSession() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let session = WorkspaceSession()
    _ = try session.openRegularStore(path: root.appendingPathComponent("disabled.sqlite").path)
    let disabled = SyncSettingsModel(sync: try #require(session.workspaceSync))
    #expect(disabled.status.connectionStatus == "Checking…")
    disabled.attach()
    try await waitUntil { disabled.status.connectionStatus == "Sync is off" }
    #expect(!disabled.status.active && disabled.status.pending == nil)
    disabled.detach()
}

@Test @MainActor
func syncStatusShortReceiveQueuesTheClick() async throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let resume = DispatchSemaphore(value: 0)
    let entered = DispatchSemaphore(value: 0)
    platform.onRequest = {
        entered.signal()
        _ = resume.wait(timeout: .now() + 5)
    }
    defer { resume.signal() }
    let fixture = try WorkspaceStore.openReplicaFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: try FixtureCredentials(store: store), installed: {})
    let model = SyncSettingsModel(sync: sync)
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 900), styleMask: .titled, backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = host
    defer { window.contentView = nil; model.detach() }
    model.attach()
    sync.perform({ $0.retry() }) { _ in }
    let started: @Sendable () -> Bool = { entered.wait(timeout: .now() + 2) == .success }
    let waiting = await Task.detached { started() }.value
    try #require(waiting)
    try await Task.sleep(for: .milliseconds(120))
    host.layoutSubtreeIfNeeded()
    var clicks = 0
    model.run({ _ in 1 }) { clicks += $0 }
    #expect(model.busy && clicks == 0)
    resume.signal()
    try await waitUntil { !model.busy && clicks == 1 }
}

@Test @MainActor
func syncStatusLeftoverMarksNeverResumeRecovery() async throws {
    for item in SyncCredentialItem.allCases {
        let root = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: root) }
        let path = root.appendingPathComponent("local.sqlite").path
        let platform = MemorySlot(path)
        defer { try? platform.removePins() }
        _ = try WorkspaceStore.openReplicaFixture(path: root.appendingPathComponent("live.sqlite").path, platform: platform)
        let fixture = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
        let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
        #expect(!store.replicaActive())
        var credentials = try FixtureCredentials(store: store)
        credentials.marker = item
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: credentials, installed: {})
        let model = SyncSettingsModel(sync: sync)
        #expect(model.status.connectionStatus == "Checking…")
        model.attach()
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect(!model.status.rotating && !model.status.replacing && !model.status.resumingPairing)
        #expect(model.status.restoredWriter == nil)
        #expect(!model.status.active)
        model.detach()
    }
}

private final class StatusSlot: SyncCredentialSlot, @unchecked Sendable {
    private let lock = NSLock()
    private var items: [SyncCredentialItem: Data]
    var interruptSave = false
    var interruptRemoval = false
    init(_ items: [SyncCredentialItem: Data]) { self.items = items }
    func contains(_ item: SyncCredentialItem) -> Bool { lock.withLock { items[item] != nil } }
    var readFailure: CoreError?
    func read(_ item: SyncCredentialItem) throws -> Data? {
        if let readFailure { throw readFailure }
        return lock.withLock { items[item] }
    }
    func save(_ data: Data, as item: SyncCredentialItem) throws {
        if interruptSave { throw CoreError.Store(message: "Disk full") }
        lock.withLock { items[item] = data }
    }
    func remove(_ item: SyncCredentialItem) throws {
        if interruptRemoval { throw CoreError.Store(message: "Interrupted") }
        lock.withLock { items[item] = nil }
    }
}

private func statusDatabasePath() throws -> String {
    let directory = try testTemporaryDirectory()
    return directory.appendingPathComponent("workspace.sqlite").path
}

@MainActor private func statusParts() throws -> (String, MemorySlot, StatusStore, StatusSlot) {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let fixture = try WorkspaceStore.openReplicaFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let data = try FixtureCredentials(store: store).data
    return (path, platform, store, StatusSlot([.group: data]))
}

@Test(arguments: ["current", "received", "offline", "busy"]) @MainActor
func arcImportWaitsForChangesAndAsksBeforeRiskingEdits(scenario: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let directory = URL(fileURLWithPath: path).deletingLastPathComponent()
    defer { try? FileManager.default.removeItem(at: directory) }
    let sidebar = OnboardingFixtures.showcaseSidebar.replacingOccurrences(of: "University", with: "Profile 8")
    try sidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
    let session = WorkspaceSession()
    session.connectSync(store, path: path, platform: platform, slot: slot)
    store.recordPolls = true
    store.beforePoll = { [unowned store] in
        #expect(store.snapshot(windowId: "w").spaces.isEmpty)
        switch scenario {
        case "current":
            store.progress = store.polls.count == 1 ? .wait(retryAtSeconds: 101, relayNowSeconds: 100) : .current
        case "received":
            do {
                _ = try store.importArcSidebar(windowId: "w", json: sidebar, windowsJson: nil,
                                               keyBindingsJson: nil, linkRoutingJson: nil, ownerProfile: nil)
                _ = try store.renameSpace(windowId: "w", spaceId: "space-work", name: "Edited elsewhere")
            } catch { Issue.record(error) }
        case "offline": store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
        default: store.progress = .wait(retryAtSeconds: 160, relayNowSeconds: 100)
        }
    }
    let model = OnboardingModel(storePath: path, workspace: WorkspaceAdapter(windowID: "w", session: session),
                                arcDirectory: directory, detector: OnboardingFixtures.FixtureSourceDetector(),
                                defaultBrowser: FakeSetter(), importBrowserData: { _, _, _ in [] }, workspaceChanged: { _ in })
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    try await waitUntil { model.canImport }
    model.advance()
    try await waitUntil { model.stage == .defaultBrowser }
    model.notNow()
    #expect(probe.currentImportStep == "Receiving changes from your other Macs")
    if scenario == "current" {
        try await waitUntil { model.stage == .done }
        #expect(store.polls.count == 2)
    } else {
        try await waitUntil { probe.buttonTitle("onboarding-later") == "Later" }
        #expect(probe.subtitle.contains("tab names and locations"))
        #expect(model.summary == nil)
        if scenario == "offline" {
            #expect(store.snapshot(windowId: "w").spaces.isEmpty)
            #expect(probe.click("onboarding-import-anyway"))
            try await waitUntil { model.stage == .done }
        } else {
            var closed = false
            model.onFinish = { closed = true }
            #expect(probe.click("onboarding-later"))
            #expect(closed)
            let spaces = store.snapshot(windowId: "w").spaces
            if scenario == "busy" { #expect(spaces.isEmpty) }
            else { #expect(spaces.contains { $0.title == "Edited elsewhere" }) }
            return
        }
    }
    #expect(store.snapshot(windowId: "w").spaces.contains { $0.title == "Work" })
}

@Test func syncSettingsOmitLegacyActions() throws {
    let mac = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let ui = mac.appendingPathComponent("Sources/AraratUI")
    let controls = try String(contentsOf: ui.appendingPathComponent("SyncSettingsPane.swift"), encoding: .utf8)
    #expect(!FileManager.default.fileExists(atPath: ui.appendingPathComponent("SyncHeldEdits.swift").path))
    #expect(controls.contains(#"card("Restore sync on this Mac")"#))
    let join = try #require(controls.components(separatedBy: "case .join(let removal, let preview):").last?
        .components(separatedBy: "case .replacement(let review").first)
    #expect(join.contains("SyncRemovalSummary(removal)") && !join.contains("keep"))
    for label in ["Pair a Mac", "Pair with another Mac", "Show Recovery Phrase", "Join with a recovery phrase", "Remove…", "Change Recovery Phrase…", "Review Replacement…", "Repair Sync…"] {
        #expect(controls.contains("Button(\"\(label)\""))
    }
    for action in ["Re-enroll",
                   "Confirm Rotation", "SyncHeldEdits", "SyncResetConfirmation", "Reset Sync",
                   "recoveryCard", "restoredCard", "removalReview"] {
        #expect(!controls.contains(action))
    }
}

@Test @MainActor
func unchangedForegroundReceiveDoesNotReloadTheWorkspace() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    var installs = 0
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: { installs += 1 })
    sync.changeActivity(true, wake: false)
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(now: .now + .seconds(16)) }) { _ in done.resume() }
    }
    #expect(store.polls == [true, false])
    #expect(store.schedules == [true])
    #expect(installs == 0)
    #expect(store.snapshots == 0)
    #expect(store.restoreReads == 0)
    let id = UUID()
    sync.observe(id: id) { _ in }
    try await waitUntil { store.restoreReads == 1 }
    for i in 2...3 {
        await withCheckedContinuation { done in
            sync.perform({ $0.tick(now: .now + .seconds(16 * i)) }) { _ in done.resume() }
        }
        try await waitUntil { store.restoreReads == i }
    }
    sync.observe(id: id, nil)
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(now: .now + .seconds(64)) }) { _ in done.resume() }
    }
    #expect(store.polls == [true, false, false, false, false])
    #expect(store.restoreReads == 3)
    #expect(installs == 0)
    #expect(store.snapshots == 0)
}

@Test @MainActor
func anInstallThatAQuestionFinishesReachesTheWindows() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.installsWhenAsked = true
    var installs = 0
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: { installs += 1 })
    sync.tick(now: .now)
    #expect(store.syncInstallCount() == 1 && !store.installsWhenAsked)
    #expect(installs == 1)
    sync.tick(now: .now + .seconds(16))
    #expect(installs == 1)
}

@Test @MainActor
func replicaPollsAtMostOnceInFiveMinutesAcrossEditsAndRetries() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    sync.retry()
    sync.tick(flush: true, now: start + .seconds(10))
    for second in stride(from: 15, through: 285, by: 15) {
        sync.tick(now: start + .seconds(second))
    }
    sync.tick(now: start + .seconds(299))
    sync.tick(now: start + .seconds(301))
    sync.tick(now: start + .seconds(310))
    #expect(store.polls.first == true)
    #expect(store.polls.count > 2)
    #expect(store.polls.dropFirst().filter { $0 }.count == 1)
}

@Test @MainActor
func confirmingOneCommitShowsTheFollowingSendTime() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 1
    store.sealed = 1
    store.nextSend = 1045
    store.progress = .wait(retryAtSeconds: 1013, relayNowSeconds: 1000)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    let earliest = Date().addingTimeInterval(45)
    sync.tick(now: start)
    let confirmation = ContinuousClock.now + .seconds(13)
    let latest = Date().addingTimeInterval(45)
    try await waitUntil { model.status.retryAt != nil && model.status.pending?.sealed == 1 }
    let deadline = try #require(model.status.retryAt)
    #expect(earliest <= deadline && deadline <= latest)
    store.nextSend = nil
    store.sealed = 0
    store.progress = .wait(retryAtSeconds: 1045, relayNowSeconds: 1013)
    sync.tick(now: confirmation)
    let send = max(confirmation, ContinuousClock.now) + .seconds(32)
    try await waitUntil { model.status.pending?.sealed == 0 }
    #expect(model.status.retryAt == deadline)
    store.progress = .current
    store.sent = []
    sync.tick(now: send)
    #expect(store.sent == [1])
}

@Test @MainActor
func nextSendKeepsTheSameRelayDeadlineThroughReceives() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 31
    store.progress = .wait(retryAtSeconds: 1092, relayNowSeconds: 1051)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now + .seconds(1)
    sync.tick(now: start)
    try await waitUntil { model.status.retryAt != nil && model.status.pending?.queued == 31 }
    let deadline = try #require(model.status.retryAt)
    #expect(model.status.retryMessage == "Next send at \(deadline.formatted(date: .omitted, time: .standard)).")
    store.progress = .wait(retryAtSeconds: 1092, relayNowSeconds: 1067)
    sync.tick(force: true, now: start + .milliseconds(16_500))
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    #expect(model.status.retryAt == deadline)
    sync.tick(now: start + .seconds(40))
    #expect(store.polls.count == 2)
    store.progress = .current
    store.sent = []
    sync.tick(now: start + .seconds(41))
    #expect(store.sent == [31])
}

@Test @MainActor
func replicaWaitKeepsLocalEditsVisibleAndDefersRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.waits = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    #expect(model.status.retryAt != nil)
    _ = try store.createSpaceInProfile(windowId: "w", name: "During wait", spaceId: "wait", directory: "Default")
    sync.workspaceChanged()
    try await waitUntil { model.status.pending?.queued == 1 }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(now: .now + .seconds(5)) }) { _ in done.resume() }
    }
    #expect(store.requests == 1)
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(now: .now + .seconds(31)) }) { _ in done.resume() }
    }
    #expect(store.requests == 2)
}

@Test func syncStatusOnlyShowsTheHistoryHeadingDuringReplacement() {
    var status = WorkspaceSyncStatus()
    #expect(status.replacementCheckHeading == nil)
    status.checkingReplacement = true
    #expect(status.replacementCheckHeading == "Checking sync history…")
}

@Test @MainActor
func syncStatusAnotherStatusDoesNotBringBackAnOldCount() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try await waitUntil { model.status.active && model.status.pending != nil }
    #expect(model.status.pending?.queued == 0)
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    sync.workspaceChanged()
    let now = try store.replicaPending().edits
    try await waitUntil { model.status.pending?.queued == now }
    store.delayRead()
    defer { store.finish.signal() }
    await withCheckedContinuation { done in sync.perform({ try $0.dismissUpdateNotice() }) { _ in done.resume() } }
    let wait: @Sendable () -> Bool = { store.reading.wait(timeout: .now() + 2) == .success }
    let started = await Task.detached { wait() }.value
    try #require(started)
    #expect(model.status.connectionStatus == "Waiting to send")
    #expect(model.status.pending?.queued == now)
    model.detach()
}

@Test
func pairingMessagesOnlyAffectPairing() {
    for reason in ["Invalid pinned deletion evidence", "Pairing anchor below collection floor",
                   "Unexpected CBOR tuple length", "Sponsor pin mismatch", "Collection floor below pairing anchor"] {
        #expect(SyncSettingsPane.statusMessage(reason, pairing: true) ==
            "This Mac couldn’t finish pairing. Click Cancel Pairing, then create a new invitation on your other Mac.")
        let ordinary = SyncSettingsPane.statusMessage(reason)
        #expect(!ordinary.contains("Cancel Pairing"))
        #expect(reason == "Unexpected CBOR tuple length" || ordinary.contains("github.com/YosukeIida/ararat/issues"))
    }
    #expect(SyncSettingsPane.statusMessage("Relay request failed", pairing: true) ==
            SyncSettingsPane.statusMessage("Relay request failed"))
}

@Test @MainActor
func interruptedPairingCancellationFinishesOnRestart() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let saved = try WorkspaceSync.approvedPair(
        deployment: SyncDeployment(origin: "https://relay.test", generation: Data(repeating: 3, count: 16),
                                   operator: Data(repeating: 4, count: 32)),
        rendezvous: Data(repeating: 5, count: 16), device: SyncDeviceAction.generate(),
        reservation: SyncReservedPairing(slot: Data(repeating: 6, count: 16), expires: 4_000_000_000, now: 1),
        message: Data([1]), backup: path)
    let group = WorkspaceSync.SavedGroup(credentials: Data(), backup: path, creator: false, replica: true)
    let slot = StatusSlot([.pairing: saved, .group: try JSONEncoder().encode(group)])
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    slot.interruptRemoval = true
    #expect(throws: CoreError.self) { try sync.cancelPairing() }
    slot.interruptRemoval = false
    let restarted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    restarted.retry()
    #expect(!slot.contains(.group) && !slot.contains(.pairing))
}

@Test @MainActor
func syncStatusRejectsCancellationWithIndependentPin() throws {
    let (path, platform, store, slot) = try statusParts()
    try slot.save(Data([1]), as: .pairing)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    #expect(throws: CoreError.self) { try sync.cancelPairing() }
    #expect(slot.contains(.pairing) && slot.contains(.group))
}

@Test @MainActor
func syncStatusCancellingPairingClearsItsError() async throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let deployment = SyncDeployment(origin: "https://relay.test", generation: Data(repeating: 3, count: 16),
                                    operator: Data(repeating: 4, count: 32))
    let saved = try WorkspaceSync.approvedPair(deployment: deployment, rendezvous: Data(repeating: 5, count: 16),
        device: SyncDeviceAction.generate(),
        reservation: SyncReservedPairing(slot: Data(repeating: 6, count: 16), expires: 4_000_000_000, now: 1),
        message: Data([1]), backup: "")
    let slot = StatusSlot([.pairing: saved])
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try #require(model.status.resumingPairing && model.status.error != nil)
    await withCheckedContinuation { done in sync.perform({ try $0.cancelPairing() }) { _ in done.resume() } }
    #expect(!model.status.resumingPairing && model.status.error == nil)
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    #expect(model.status.canSetUp && model.status.connectionStatus == "Sync is off")
    #expect(model.status.error == nil)
}

@Test @MainActor
func syncStatusIgnoresSavedLegacyJobs() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.turnOff()
    try platform.removePins()
    platform.onRequest = { Issue.record("Legacy job reached the relay") }
    for item in [SyncCredentialItem.rotation, .replacement, .recoveryCandidate] {
        try slot.save(Data([1]), as: item)
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    #expect(model.status.setupAvailable && !model.status.active && !model.status.rotating && !model.status.replacing)
    #expect(model.status.error == nil)
    #expect(slot.contains(.rotation) && slot.contains(.replacement) && slot.contains(.recoveryCandidate))
}

@Test @MainActor
func syncStatusTheCountStaysOnTheScreenDuringEdits() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try await waitUntil { (model.status.pending?.queued ?? 0) > 0 }
    var shown: [String] = []
    let seen = model.$status.dropFirst().sink { shown.append("\($0.connectionStatus) \($0.pending.map { String($0.queued) } ?? "-")") }
    for i in 0..<5 {
        _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new\(i)", directory: "Default")
        sync.workspaceChanged()
        try await Task.sleep(for: .milliseconds(120))
    }
    seen.cancel()
    #expect(!shown.contains { $0.hasSuffix("-") })
    model.detach()
}

@Test @MainActor
func syncStatusStartingPairingOrRotationEndsSetup() async throws {
    let (path, platform, store, _) = try statusParts()
    store.turnOff()
    try platform.removePins()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: StatusSlot([:]), installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.canSetUp }
    var approved = model.status
    approved.resumingPairing = true
    #expect(!approved.canSetUp)
    #expect(approved.connectionStatus == "Checking…")
    var queued = model.status
    queued.rotating = true
    queued.progress = "Rotation snapshot queued"
    #expect(!queued.canSetUp)
    queued.rotating = false
    #expect(!queued.canSetUp)
}

@Test @MainActor
func earlierRecoveryShowsAndAnnouncesDevice() async throws {
    let (path, platform, store, slot) = try statusParts()
    let model = SyncSettingsModel(sync: WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}))
    var notices: [String] = []
    model.announceOperation = { message, _ in notices.append(message) }
    let id = Data([0x01, 0xa2, 0xb3, 0xcd, 0xef]) + Data(repeating: 0x55, count: 27)
    let raw = "Earlier recovery joined " + WorkspaceSync.base64url(id)
    let reason = "An earlier recovery added this Mac to the group, but it can’t be finished here. Your edits stay on this Mac. On another Mac, remove the earlier entry (01a2b3cdef) under Devices, then pair this Mac again. If you don’t have another Mac, join with your recovery phrase and select the earlier entry as lost."
    #expect(SyncDeviceList([id]).name(id) == "Mac 01a2b3cdef")
    for message in ["Finish the pending recovery first", "Recovery confirmation changed", "Relay returned HTTP 403", "Earlier recovery joined invalid", raw] {
        model.run { _ throws -> Void in throw CoreError.Store(message: message) }
        try await waitUntil { !model.busy }
        #expect((SyncSettingsPane.earlierRecovery(model.error) != nil) == (message == raw))
    }
    try await waitUntil { notices.last == reason }
    #expect(SyncSettingsPane.statusMessage(raw, pairing: true) == reason)
    model.reviewLater(restartWithPhrase: true)
    try await waitUntil { !model.busy }
    #expect(model.rootMode == .recovery && model.error == nil)
}

@Test @MainActor
func syncUpgradeRequiredDuringSyncJoiningAndRecovery() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    let failure = CoreError.Store(message: "Relay returned HTTP 426")
    let expected = "Sync is paused. Update Ararat to continue."
    var status = WorkspaceSyncStatus()
    status.active = true
    status.recordFailure(failure)
    let background = try #require(status.error)
    #expect(SyncSettingsPane.statusMessage(background) == expected)
    model.run { _ throws -> Void in throw failure }
    try await waitUntil { !model.busy }
    let operation = try #require(model.error)
    #expect(SyncSettingsPane.statusMessage(operation) == expected)
}

private let interrupted = "Pairing was interrupted. If the other Mac doesn’t appear under Devices, create a new invitation."

private let syncFailures: [(error: CoreError, automatic: Bool, temporaryInvitation: Bool)] = [
    (.Sync(message: "Relay request failed", kind: .temporaryNetwork), true, true),
    (.Sync(message: "Database busy", kind: .temporaryDatabase), true, true),
    (.Store(message: "Relay request failed"), false, true),
    (.Store(message: "Sync is busy. Retry in 60 seconds."), false, true),
    (.Store(message: "Relay returned HTTP 429"), false, true),
    (.Store(message: "Pairing authentication failed"), false, false),
    (.Store(message: "Invalid invitation or eight-digit code"), false, false),
    (.Store(message: "Relay returned HTTP 426"), false, false),
    (.Store(message: "Signed roster no longer admits this device"), false, false),
    (.Store(message: "Local sync clock is ahead of relay time"), false, false),
    (.Store(message: "Invalid invitation"), false, false),
    (.Store(message: "Invitation has already consumed its one pairing attempt"), false, false),
    (.Store(message: "The pairing invitation expired."), false, false),
    (.Store(message: "Relay returned HTTP 401"), false, false),
    (.Store(message: "Relay returned HTTP 403"), false, false),
    (.Store(message: "Candidate cannot be admitted into this roster"), false, false),
    (.Store(message: "Sync must finish before adding another Mac"), false, false)
]

private final class ApprovalChannel: SyncSponsorChannel, @unchecked Sendable {
    var approvals = 0
    var admissions = 0
    override func candidate(payload: Data, now: UInt64) throws -> Data { try SyncDeviceAction.generate().candidate() }
    override func confirmReplica(workspace: WorkspaceStore, candidate: Data, group: SyncGroupAction, platform: SyncPlatform) throws -> Data {
        approvals += 1
        return Data()
    }
    override func admitReplica(workspace: WorkspaceStore, payload: Data, group: SyncGroupAction, platform: SyncPlatform) throws {
        admissions += 1
    }
}

private final class ApprovalSponsor: SyncPairingSponsor, @unchecked Sendable {
    let channel = ApprovalChannel(noHandle: .init())
    override func startReserved(payload: Data, now: UInt64) throws -> Data { Data() }
    override func finish(ke3: Data, now: UInt64) throws -> SyncSponsorChannel { channel }
}

private final class ApprovalGroup: SyncGroupAction, @unchecked Sendable {
    override func deployment() -> SyncDeployment { defaultSyncDeployment() }
    let sponsor = ApprovalSponsor(noHandle: .init())
    override func createInvitation(platform: SyncPlatform) throws -> SyncPairingInvitation {
        SyncPairingInvitation(sponsor: sponsor, rendezvous: Data(count: 16), code: "12345678", expires: 0)
    }
    override func relaySeconds(platform: SyncPlatform) throws -> UInt64 { 1 }
    override func pairingInbox(rendezvous: Data, ordinal: UInt64, platform: SyncPlatform) throws -> Data? { Data() }
    override func pairingSend(rendezvous: Data, ordinal: UInt64, payload: Data, platform: SyncPlatform) throws {}
}

@Test @MainActor
func approveAgainAfterSyncRecovers() async throws {
    for scenario in ["edited", "offline", "cancel", "expire"] {
        let (path, platform, store, slot) = try statusParts()
        store.recordPolls = true
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                                 invitationLifetime: scenario == "expire" ? .seconds(1) : .seconds(299), installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.membershipAvailable }
        let group = ApprovalGroup(noHandle: .init())
        let channel = group.sponsor.channel
        model.invite = try sync.invite(using: group)
        model.pairing = true
        for _ in 0..<3 { sync.tick(force: true) }
        try await waitUntil { model.pairApproval != nil }
        let identity = try #require(model.pairApproval)
        if scenario == "offline" {
            store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
        } else {
            store.unsent = 1
            store.progress = .wait(retryAtSeconds: 1003, relayNowSeconds: 1000)
        }
        sync.tick(force: true)
        try await waitUntil { !model.status.membershipAvailable }
        model.approvePairing()
        try await waitUntil { !model.busy }
        #expect(model.pairing && model.pairApproval == identity)
        #expect(model.invite?.code == "12345678")
        #expect(channel.approvals == 0)
        #expect(model.status.approvalNotice == "This Mac is still syncing. When this message disappears, click Approve Pairing again.")
        if scenario == "cancel" {
            try sync.cancelPairing()
            try await waitUntil { !model.pairing }
        } else if scenario == "expire" {
            try await Task.sleep(for: .milliseconds(1100))
            sync.tick(force: true)
            try await waitUntil { !model.pairing }
            #expect(model.status.invitationNotice?.hasPrefix("The pairing invitation expired.") == true)
        } else {
            store.unsent = 0
            store.progress = .current
            store.pollError = nil
            if scenario == "offline" { sync.retry() } else { sync.tick(now: .now + .seconds(6)) }
            try await waitUntil { model.status.membershipAvailable }
            #expect(model.status.approvalNotice == nil)
            #expect(model.pairApproval == identity && channel.approvals == 0)
            model.approvePairing()
            try await waitUntil { !model.busy }
            #expect(model.pairApproval == nil && model.status.approvalNotice == nil)
            sync.tick(force: true)
            try await waitUntil { !model.pairing }
            #expect(channel.approvals == 1 && channel.admissions == 1)
        }
        #expect(model.status.approvalNotice == nil)
    }
}

private final class FailingSponsor: SyncGroupAction, @unchecked Sendable {
    override func deployment() -> SyncDeployment { defaultSyncDeployment() }
    var failure = CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork)
    private(set) var requests = 0

    override func createInvitation(platform: SyncPlatform) throws -> SyncPairingInvitation {
        SyncPairingInvitation(sponsor: SyncPairingSponsor(noHandle: .init()), rendezvous: Data(count: 16),
                              code: "12345678", expires: 0)
    }

    override func pairingInbox(rendezvous: Data, ordinal: UInt64, platform: SyncPlatform) throws -> Data? {
        requests += 1
        throw failure
    }
}

@Test @MainActor
func busyRelayShowsAutomaticRetryAndDefersActivity() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: "Relay returned HTTP 429", kind: .relayBusy(retryAfter: 60))
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick()
    try await waitUntil { model.status.error != nil }
    #expect(model.status.retriesAutomatically)
    #expect(model.status.retryMessage?.hasPrefix("Ararat will try again at ") == true)
    #expect(!model.status.canRetry)
    #expect(syncErrorText(model.status) == "The sync server is busy. Ararat will retry automatically.")
    store.pollError = nil
    sync.retry()
    sync.changeActivity(true, wake: true)
    sync.networkRestored()
    sync.flushBeforeSuspension()
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(flush: true, edited: true, now: start + .seconds(59)) }) { _ in done.resume() }
    }
    #expect(store.polls.count == 1)
    sync.tick(now: start + .seconds(65))
    try await waitUntil { model.status.membershipAvailable && model.status.retryAt == nil }
    #expect(store.polls.count == 2)
}

@Test @MainActor
func syncRetryKeepsOneConnectionMessage() async throws {
    _ = NSApplication.shared
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 900), styleMask: .titled, backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = host
    defer { window.contentView = nil; model.detach() }
    func marker(_ id: String, in view: NSView) -> SettingsMarkerView? {
        if let view = view as? SettingsMarkerView, view.identifier?.rawValue == id { return view }
        return view.subviews.lazy.compactMap { marker(id, in: $0) }.first
    }
    func shown(_ id: String) -> String? {
        host.layoutSubtreeIfNeeded()
        return marker(id, in: host)?.text
    }
    model.attach()
    sync.tick()
    try await waitUntil { model.status.membershipAvailable }
    let sponsor = FailingSponsor(noHandle: .init())
    _ = try sync.invite(using: sponsor)
    let start = ContinuousClock.now
    sync.tick(force: true)
    try await waitUntil { shown("sync-invitation-notice") != nil }
    #expect(shown("sync-invitation-notice") == interrupted)
    #expect(store.polls.count == 1)
    store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    sync.tick(now: start + .seconds(305))
    let automatic = "Can’t reach the sync server. Ararat will retry automatically."
    try await waitUntil { shown("sync-error") == automatic }
    #expect(shown("sync-invitation-notice") == interrupted)
    let resume = DispatchSemaphore(value: 0)
    store.beforePoll = { _ = resume.wait(timeout: .now() + 5) }
    sync.perform({ $0.tick(now: start + .seconds(610)) }) { _ in }
    try await waitUntil { !model.status.canRetry }
    #expect(shown("sync-error") == automatic)
    resume.signal()
    try await waitUntil { model.status.canRetry }
    #expect(shown("sync-error") == automatic)
    #expect(shown("sync-invitation-notice") == interrupted)
    store.beforePoll = nil
    store.pollError = nil
    sync.tick(now: start + .seconds(915))
    try await waitUntil { model.status.membershipAvailable && shown("sync-error") == nil }
    #expect(shown("sync-invitation-notice") == interrupted)
    #expect(sponsor.requests == 1)
}

@Test
func sponsorAlreadySeesTheAdmittedDevice() {
    var status = WorkspaceSyncStatus()
    let reason = "Admission did not extend the current state"
    let failure = CoreError.Sync(message: reason, kind: .interruptedAdmission)
    let peer = SyncDeviceStatus(id: Data(repeating: 1, count: 32), revision: 2, own: false, joinedWithPhrase: false)
    let code = String(repeating: "01", count: 32)
    status.recordInvitationFailure(failure, reason: reason, candidate: code, waiting: false)
    #expect(SyncSettingsPane.invitationMessage(status) == interrupted)
    status.devices = [peer]
    #expect(SyncSettingsPane.invitationMessage(status) == nil)
    status.recordInvitationFailure(failure, reason: reason, candidate: code, waiting: false)
    #expect(SyncSettingsPane.invitationMessage(status) == nil)
    status.recordInvitationFailure(failure, reason: reason, candidate: String(repeating: "02", count: 32), waiting: false)
    #expect(SyncSettingsPane.invitationMessage(status) == interrupted)
}

@Test @MainActor
func sponsorRecoversAfterPairingFailure() async throws {
    for (failure, _, temporary) in syncFailures {
        let (path, platform, store, slot) = try statusParts()
        store.recordPolls = true
        store.sent = []
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.membershipAvailable }
        let sponsor = FailingSponsor(noHandle: .init())
        sponsor.failure = failure
        _ = try sync.invite(using: sponsor)
        sync.tick(force: true)
        try await waitUntil { !model.status.membershipAvailable }
        let reason = try #require(failure.storeReason)
        let expected: String
        switch reason {
        case _ where temporary: expected = interrupted
        case "The pairing invitation expired.":
            expected = "Pairing failed. The invitation expired. Create a new one on a Mac that already syncs, then try again."
        case "Invitation has already consumed its one pairing attempt":
            expected = "Pairing failed. This invitation was already used. Create a new invitation and try again."
        case "Invalid invitation":
            expected = "Pairing failed. The invitation is invalid. Create a new invitation and try again."
        case "Sync must finish before adding another Mac":
            expected = "Pairing failed. Wait for sync to finish, then create a new invitation."
        case "Pairing authentication failed", "Invalid invitation or eight-digit code":
            expected = "Pairing failed. Update Ararat on both Macs, create a new invitation, and enter its code on the other Mac."
        case _ where SyncIssue(reason) == .removed, "Relay returned HTTP 401", "Relay returned HTTP 403",
             "Relay returned HTTP 426", "Local sync clock is ahead of relay time":
            expected = "Pairing failed. " + SyncSettingsPane.statusMessage(reason)
            var duplicate = model.status
            duplicate.error = reason
            #expect(SyncSettingsPane.invitationMessage(duplicate) == "Pairing failed. Try again once this Mac can sync.")
        default: expected = "Pairing failed. Create a new invitation and try again."
        }
        #expect(SyncSettingsPane.invitationMessage(model.status) == expected)
        #expect(model.status.error == nil)
        store.unsent = 2
        let start = ContinuousClock.now
        sync.tick(edited: true, now: start)
        #expect(store.polls.count == 1)
        sync.tick(now: start + .seconds(305))
        try #require(store.sent == [2])
        try await waitUntil { model.status.membershipAvailable && model.status.connectionStatus == "Up to date" }
        #expect(SyncSettingsPane.invitationMessage(model.status) == expected)
        var changed = model.status
        changed.devices.append(SyncDeviceStatus(id: Data(count: 16), revision: 1, own: false, joinedWithPhrase: false))
        #expect(SyncSettingsPane.invitationMessage(changed) == (temporary ? nil : expected))
        _ = try sync.invite(using: sponsor)
        try await waitUntil { SyncSettingsPane.invitationMessage(model.status) == nil }
        #expect(model.status.error == nil)
    }
}

@Test @MainActor
func syncFailuresOfferTheApplicableRetry() async throws {
    for (failure, automatic, _) in syncFailures {
        let (path, platform, store, slot) = try statusParts()
        store.recordPolls = true
        store.pollError = failure
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.error != nil }
        #expect(model.status.canRetry)
        #expect(model.status.canRetryAutomatically == automatic)
        store.pollError = nil
        sync.tick(now: .now + .seconds(305))
        #expect(store.polls.count == (automatic ? 2 : 1))
        if !automatic { sync.retry() }
        try await waitUntil { model.status.membershipAvailable }

        var joining = WorkspaceSyncStatus()
        joining.resumingPairing = true
        joining.recordFailure(failure)
        #expect(joining.canRetry)
        #expect(!joining.canRetryAutomatically)
        let reason = try #require(failure.storeMessage)
        #expect(!SyncSettingsPane.statusMessage(reason, pairing: true).contains("retry automatically"))
    }
}

@Test @MainActor
func replicaFailedPollKeepsTheFiveMinuteLimit() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    #expect(store.polls == [true])
    store.pollError = nil
    sync.retry()
    for second in stride(from: 15, through: 285, by: 15) { sync.tick(now: start + .seconds(second)) }
    #expect(store.polls == [true, false])
    sync.tick(now: start + .seconds(301))
    #expect(store.polls.last == true)
}

@Test @MainActor
func pendingResetIsNotRetriedWhileResumingPairing() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    try platform.removePins()
    let group = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    store.pendingInstallation = try syncCredentialDevice(bytes: group.credentials)
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    #expect(model.status.resumingPairing && model.status.restoredWriter == nil)
    #expect(model.status.error == "The installation was interrupted. Click Retry to finish it.")
    #expect(model.status.canRetry && store.polls.isEmpty)
    store.pollError = .Sync(message: "Sync stopped pending reset", kind: .reviewRequired)
    sync.retry()
    #expect(store.polls.count == 1)
    for second in stride(from: 15, through: 600, by: 15) { sync.tick(now: start + .seconds(second)) }
    #expect(store.polls.count == 1)
    store.pollError = nil
    sync.retry()
    #expect(store.polls.count == 1)
}

@Test(arguments: ["Conflicting membership manifest", "Invalid roster transition"]) @MainActor
func rejectedHeadRetriesAtNextReceive(reason: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: reason, kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.error != nil }
    #expect(syncErrorText(model.status) == "Ararat couldn’t verify the list of devices. Ararat will retry automatically.")
    store.pollError = nil
    sync.tick(edited: true, now: start + .seconds(15))
    #expect(store.polls == [true])
    sync.tick(now: start + .seconds(301))
    try await waitUntil { model.status.membershipAvailable }
    #expect(store.polls == [true, true])
    #expect(model.status.error == nil)
}

@Test @MainActor
func idleReplicaOnlyReceivesEveryFiveMinutesInBackground() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    for second in 1...299 { sync.tick(now: start + .seconds(second)) }
    #expect(store.polls == [true])
    sync.tick(now: start + .seconds(301))
    #expect(store.polls == [true, true])
    #expect(store.schedules == [true])
}

@Test @MainActor
func replicaSchedulesEditsAndWake() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    sync.changeActivity(true, wake: true)
    let editTime = try await withCheckedThrowingContinuation { done in
        sync.perform({ _ in ContinuousClock.now }) { done.resume(with: $0) }
    }
    #expect(store.schedules == [true, true])
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    sync.tick(edited: true, now: editTime)
    #expect(store.schedules == [true, true, false])
    #expect(store.polls == [true, false])
    sync.tick(now: editTime + .seconds(2))
    #expect(store.polls == [true, false])
    sync.tick(now: editTime + .seconds(4))
    #expect(store.polls == [true, false, false])
}

@Test @MainActor
func ownerEditAdvancesTheNextVisitSend() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 1
    store.progress = .wait(retryAtSeconds: 1300, relayNowSeconds: 1000)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    store.unsent = 2
    store.sent = []
    store.progress = .current
    sync.tick(edited: true, now: start + .seconds(1))
    sync.tick(now: start + .seconds(3))
    #expect(store.sent == [])
    sync.tick(now: start + .seconds(4))
    #expect(store.sent == [2])
}

@Test @MainActor
func flushSendsDuringEditWindow() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    sync.tick(edited: true, now: start + .seconds(1))
    #expect(store.polls == [true])
    sync.tick(flush: true, now: start + .seconds(2))
    #expect(store.polls == [true, false])
    #expect(store.flushes == [false, true])
}

@Test @MainActor
func heldEditsDoNotConnectOnSnapshotsOrBackgroundChecks() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    store.limit = .oversized
    for i in 1...50 { sync.tick(edited: true, now: start + .milliseconds(i * 100)) }
    for i in 6...299 { sync.tick(now: start + .seconds(i)) }
    #expect(store.polls == [true])
    sync.tick(now: start + .seconds(301))
    #expect(store.polls == [true, true])
}

@Test @MainActor
func snapshotsDuringSchedulingLeaveOneMoreCheck() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    store.delayRead()
    sync.workspaceChanged()
    let reading: @Sendable () -> Bool = { store.reading.wait(timeout: .now() + 2) == .success }
    let started = await Task.detached { reading() }.value
    try #require(started)
    for _ in 1...50 { sync.workspaceChanged() }
    store.resumeRead()
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    #expect(store.schedules == [true, false, false])
}

@Test @MainActor
func scheduleFailureBacksOffBeforeNextEdit() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now
    sync.tick(now: start)
    _ = try store.createSpaceInProfile(windowId: "w", name: "Editing", spaceId: "edit", directory: "Default")
    store.scheduleError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    sync.tick(edited: true, now: start + .seconds(1))
    store.scheduleError = nil
    sync.tick(edited: true, now: start + .seconds(2))
    #expect(store.schedules == [true, false])
    #expect(store.polls == [true])
    sync.tick(now: start + .seconds(305))
    #expect(store.polls.count == 2)
}

@Test @MainActor
func capacityWaitShowsLimitAndSchedulesRetryWithoutAnotherEdit() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.waits = true
    store.limit = .capacity(reset: UInt64(Date().timeIntervalSince1970) + 3600)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    #expect(model.status.sendLimit == store.limit)
    #expect(model.status.retryAt == nil)
    await withCheckedContinuation { done in
        sync.perform({ $0.tick(now: .now + .seconds(31)) }) { _ in done.resume() }
    }
    #expect(store.requests == 2)
}

@Test @MainActor
func stoppedMacWaitsForAMatchingConfirmation() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let shown = SyncResetReview(reason: .clockConflict, edits: 1, generation: 7)
    let newer = SyncResetReview(reason: .clockConflict, edits: 2, generation: 7)
    store.progress = .review(review: shown)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.resetReview == shown }
    #expect(!model.status.canRetry && !model.status.membershipAvailable)
    store.progress = .review(review: newer)
    let schedules = store.schedules.count
    sync.tick(edited: true, now: start + .seconds(20))
    try await waitUntil { model.status.resetReview == newer }
    #expect(store.schedules.count == schedules)
    for second in stride(from: 305, through: 900, by: 5) { sync.tick(now: start + .seconds(second)) }
    sync.tick(flush: true, now: start + .seconds(901))
    #expect(store.polls.count == 2)
    #expect(store.confirmed.isEmpty)
    let latest = SyncResetReview(reason: .clockConflict, edits: 3, generation: 7)
    store.progress = .review(review: latest)
    model.run { try $0.confirmReset(newer) }
    try await waitUntil { !model.busy }
    #expect(model.error == nil)
    #expect(model.status.resetReview == latest)
    #expect(store.confirmed.isEmpty)
    let polls = store.polls.count
    model.run { try $0.confirmReset(latest) }
    try await waitUntil { !model.busy && model.status.matched != nil }
    #expect(store.confirmed == [latest])
    #expect(store.polls.count == polls + 1)
    #expect(model.status.resetReview == nil)
    #expect(model.status.matched == WorkspaceSyncStatus.matchMessage(discarded: 3))
    model.run { try $0.dismissMatch() }
    try await waitUntil { !model.busy && model.status.matched == nil }
    let next = store.polls.count
    sync.tick(now: .now + .seconds(400))
    #expect(store.polls.count == next + 1)
    #expect(store.matched == nil)
    #expect(model.status.matched == nil)
}

@Test @MainActor
func staleConfirmationClearsReviewWhenAlreadyCurrent() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let shown = SyncResetReview(reason: .clockConflict, edits: 1, generation: 7)
    store.progress = .review(review: shown)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.resetReview == shown }
    store.progress = .current
    model.run { try $0.confirmReset(shown) }
    try await waitUntil { !model.busy }
    #expect(model.error == nil)
    #expect(store.confirmed.isEmpty)
    #expect(model.status.resetReview == nil)
    #expect(model.status.membershipAvailable)
}

@Test @MainActor
func failedPollRequiresExplicitRetryOrReview() async throws {
    for (canRetry, result, error) in [
        (true, SyncReplicaProgress.current, CoreError.Sync(message: "Unexpected error", kind: .other) as CoreError?),
        (true, .current, .Sync(message: "Writer sequence rejected", kind: .other)),
        (false, .current, .Sync(message: "Conflicting history", kind: .reviewRequired))
    ] {
        let (path, platform, store, slot) = try statusParts()
        store.recordPolls = true
        store.progress = result
        store.pollError = error
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        let start = ContinuousClock.now
        sync.tick(now: start)
        try await waitUntil { model.status.error != nil }
        store.progress = .current
        store.pollError = nil
        for second in stride(from: 15, through: 900, by: 15) { sync.tick(edited: second % 60 == 0, now: start + .seconds(second)) }
        #expect(store.polls.count == 1)
        #expect(model.status.canRetry == canRetry)
        if model.status.issue == .rejected {
            #expect(syncErrorText(model.status) == "Ararat couldn’t send this Mac’s edits. They’re still on this Mac. Click Retry to check again.")
        }
        sync.retry()
        #expect(store.polls.count == (canRetry ? 2 : 1))
    }
}

@Test(arguments: [false, true]) @MainActor
func editsResumeAfterStaleConfirmation(wake: Bool) async throws {
    let shown = SyncResetReview(reason: .clockConflict, edits: 1, generation: 7)
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.progress = .review(review: shown)
    store.limit = .validation
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.resetReview != nil }
    #expect(model.status.dailyLimitMessage == nil)
    if wake {
        sync.changeActivity(false, wake: true)
        await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    }
    store.progress = .current
    try sync.confirmReset(shown)
    let lifted = ContinuousClock.now
    try await waitUntil { model.status.dailyLimitMessage == SyncSendLimit.validation.message() }
    store.unsent = 1
    let schedules = store.schedules.count
    let polls = store.polls.count
    sync.tick(edited: true, now: lifted + .seconds(10))
    #expect(store.schedules.count == schedules + 1)
    sync.tick(now: lifted + .seconds(14))
    #expect(store.polls.count == polls + 1)
}

@Test(arguments: [false, true]) @MainActor
func validationHoldKeepsPendingCountWhenSyncStops(fork: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 2
    store.limit = .validation
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.pending?.queued == 2 && model.status.sendLimit == .validation }
    #expect(model.status.connectionStatus == "Waiting to send")
    #expect(model.status.waitingEdits(2) == "2 edits waiting")
    if fork {
        store.pollError = .Sync(message: "Sync stopped because the history conflicts with this Mac. Edits are saved here.", kind: .reviewRequired)
    } else {
        store.progress = .review(review: SyncResetReview(reason: .missingProofs, edits: 2, generation: 7))
    }
    sync.tick(now: start + .seconds(301))
    try await waitUntil { model.status.error != nil || model.status.resetReview != nil }
    #expect(model.status.pending?.queued == 2)
    #expect(model.status.canRetry == fork && !model.status.membershipAvailable)
    #expect(model.status.matched == nil)
    #expect(model.status.dailyLimitMessage == nil)
    if fork {
        #expect(model.status.resetReview == nil)
        #expect(model.status.connectionStatus == "Sync can’t continue on this Mac")
    } else {
        let choice = try #require(model.status.resetReview?.choice)
        #expect(choice.title == "Discard 2 local edits and match your other Macs?")
        #expect(choice.confirm == "Discard and Match" && choice.cancel == "Cancel")
    }
}

@Test @MainActor
func syncProfileRemovalsKeepLaterArrivals() async throws {
    let (path, platform, store, slot) = try statusParts()
    var db: OpaquePointer?
    #expect(sqlite3_open(path, &db) == SQLITE_OK)
    defer { sqlite3_close(db) }
    #expect(sqlite3_exec(db, "INSERT INTO sync_profile_removals(message) VALUES('Travel'),('maps.test')", nil, nil, nil) == SQLITE_OK)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.profileRemovals?.message == "Travel\nmaps.test" }
    let shown = try #require(model.status.profileRemovals)
    #expect(sqlite3_exec(db, "INSERT INTO sync_profile_removals(message) VALUES('Work')", nil, nil, nil) == SQLITE_OK)
    model.run { try $0.dismissProfileRemovals(through: shown.through) }
    try await waitUntil { model.status.profileRemovals?.message == "Work" && !model.busy }
    let next = try #require(model.status.profileRemovals)
    model.run { try $0.dismissProfileRemovals(through: next.through) }
    try await waitUntil { model.status.profileRemovals == nil && !model.busy }
}

@Test @MainActor
func aDiscardedFolderNameKeepsTheNoticeShort() async throws {
    let (path, platform, store, slot) = try statusParts()
    let notice = SyncRestoreNotice(first: 0, count: 1, title: String(repeating: "Long name ", count: 20_000), url: nil, reason: .remoteDeletion)
    store.loss = notice
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.restoreNotice == notice }
    #expect(notice.heading == "Folder deleted on another Mac")
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    host.frame = NSRect(x: 0, y: 0, width: 580, height: 900)
    host.layoutSubtreeIfNeeded()
    #expect(host.fittingSize.height > 0 && host.fittingSize.height < 2000)
}

@Test(arguments: [false, true]) @MainActor
func lostRestoresStayLocalUntilOpeningSucceeds(local: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let notice = SyncRestoreNotice(first: 3, count: 500, title: "Notes", url: "https://notes.test/a", reason: local ? .localClear : .remoteDeletion)
    store.loss = notice
    store.recordPolls = true
    store.pollError = .Sync(message: "Offline", kind: .temporaryNetwork)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick(now: .now)
    try await waitUntil { model.status.restoreNotice == notice && model.status.error == "Offline" }
    let start = ContinuousClock.now
    let host = NSHostingView(rootView: SyncSettingsPane(model: model, openTab: { _, _ in Issue.record("Opened automatically") }))
    host.frame = NSRect(x: 0, y: 0, width: 580, height: 900)
    host.layoutSubtreeIfNeeded()
    #expect(host.fittingSize.height > 0 && host.fittingSize.height < 2000)
    print("Sync pane with 500 notices, first layout: \(start.duration(to: .now))")
    if local {
        #expect(notice.heading == "Tab permanently deleted")
        #expect(notice.message == "“Notes” was already being deleted from Archive when you restored it.")
    } else {
        #expect(notice.heading == "Tab deleted on another Mac")
        #expect(notice.message == "“Notes” was deleted on another Mac before your change was sent.")
    }
    #expect(notice.selectableURL == notice.url)
    #expect(store.dismissed.isEmpty)
    var finish: ((Bool) -> Void)?
    var opened: [String] = []
    func open(_ url: String, done: @escaping (Bool) -> Void) { opened.append(url); finish = done }
    model.openRestore(notice, using: open)
    model.openRestore(notice, using: open)
    #expect(opened == ["https://notes.test/a"] && store.dismissed.isEmpty)
    finish?(false)
    #expect(model.status.restoreNotice == notice && store.dismissed.isEmpty && !model.busy)
    model.openRestore(notice, using: open)
    #expect(store.dismissed.isEmpty)
    finish?(true)
    try await waitUntil { model.status.restoreNotice?.count == 499 && !model.busy }
    #expect(store.dismissed == [1])
    let next = try #require(model.status.restoreNotice)
    #expect(next.heading == "Restore not completed")
    #expect(next.message == "“Next” couldn’t be restored. Ararat stopped trying to send restores from this Mac after 23 days.")
    #expect(next.openableURL == nil)
    model.openRestore(notice, using: open)
    #expect(opened.count == 2)
    model.dismissRestore(next, all: true)
    try await waitUntil { model.status.restoreNotice == nil && !model.busy }
    #expect(store.dismissed == [1, 499])
}

@Test @MainActor
func lostRestoreCanBeDismissedWhileStopped() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.matched = 2
    let review = SyncResetReview(reason: .missingProofs, edits: 1, generation: 3)
    store.progress = .review(review: review)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    store.loss = SyncRestoreNotice(first: 0, count: 1, title: "Lost", url: nil, reason: .remoteDeletion)
    sync.tick(now: .now)
    try await waitUntil { model.status.restoreNotice != nil }
    #expect(model.status.resetReview == review)
    let notice = try #require(model.status.restoreNotice)
    model.dismissRestore(notice, all: false)
    try await waitUntil { model.status.restoreNotice == nil && !model.busy }
    #expect(store.dismissed == [1] && store.polls.count == 1)
    #expect(model.status.matched == WorkspaceSyncStatus.matchMessage(discarded: 2))
}

@Test @MainActor
func lostRestoreRejectsNonWebAddresses() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    store.loss = SyncRestoreNotice(first: 0, count: 1, title: "Unsafe", url: "javascript:alert(1)", reason: .remoteDeletion)
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.restoreNotice != nil }
    for suffix in ["?family=A|B", "?a[]=1", "?q={x}", "?q=^", "?q=100%", "#/x|y"] {
        let url = "https://a.test/" + suffix
        #expect(SyncRestoreNotice(first: 0, count: 1, title: "Tab", url: url, reason: .remoteDeletion).openableURL == url)
    }
    for url in ["view-source:https://a.test/", "blob:https://a.test/x", " https://a.test/", "https://a.test/\nx",
                "java\nscript:alert(1)", "javascript:alert(1)", "data:text/plain,a", "file:///tmp/a", "chrome://settings", "mailto:a@test", "https:", "http:///path", "bad"] {
        let notice = SyncRestoreNotice(first: 0, count: 1, title: "Unsafe", url: url, reason: .remoteDeletion)
        #expect(notice.openableURL == nil)
        model.openRestore(notice) { _, _ in Issue.record("Opened a non-web address") }
    }
    #expect(store.dismissed.isEmpty && !model.busy)
}

@Test @MainActor
func remainingItemsFollowPendingRereads() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 1
    store.unsentItems = 30
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.pending?.items == 30 }
    #expect(model.status.waitingEdits(1) == "1 edit waiting (30 tabs and folders left to send)")
    for count: UInt64 in [12, 1, 0] {
        store.unsentItems = count
        sync.workspaceChanged()
        try await waitUntil { model.status.pending?.items == count }
        #expect(model.status.waitingEdits(1) == (count == 12 ? "1 edit waiting (12 tabs and folders left to send)" : "1 edit waiting"))
    }
    store.unsent = 0
    store.sealed = 1
    sync.workspaceChanged()
    try await waitUntil { model.status.pending?.sealed == 1 }
    #expect(model.status.pending?.queued == 0)
    var confirmations: [UInt64?] = []
    let seen = model.$status.dropFirst().sink { confirmations.append($0.pending?.sealed) }
    store.unsent = 1
    sync.workspaceChanged()
    try await waitUntil { model.status.pending?.queued == 1 }
    seen.cancel()
    #expect(!confirmations.isEmpty && confirmations.allSatisfy { $0 == 1 })
}

@Test func nextSendRequiresAnUninterruptedQueue() {
    var status = WorkspaceSyncStatus()
    let date = Date().addingTimeInterval(3600)
    let time = date.formatted(date: .omitted, time: .standard)
    let retry = "Ararat will try again at \(time)."
    #expect(status.retryMessage == nil)
    status.retryAt = date
    status.pending = SyncPending(items: 2, visitsOnly: false, visitsFirst: false, queued: 0, sealed: 1,
                                 oversized: 0, blocked: 0, dependent: 0, examples: [], first: nil, paused: false)
    #expect(status.retryMessage == retry)
    status.pending?.queued = 2
    #expect(status.waitingEdits(2) == "2 edits waiting")
    #expect(status.retryMessage == "Next send at \(time).")
    status.error = "Network error"
    #expect(status.retryMessage == retry)
    status.error = nil
    status.pending?.paused = true
    #expect(status.retryMessage == retry)
    status.pending?.paused = false
    let reset = UInt64(date.timeIntervalSince1970)
    for limit: SyncSendLimit in [.ordinary(reset: reset), .capacity(reset: reset), .interval(reset: reset), .oversized, .validation] {
        status.sendLimit = limit
        #expect(status.dailyLimitMessage != nil)
        #expect(status.retryMessage == retry)
    }
    status.error = "Relay returned HTTP 403"
    #expect(status.dailyLimitMessage == nil && status.retryMessage == nil)
}

@Test @MainActor
func restoreFailureIsVisibleEvenWhenPaused() async throws {
    for kind in ["normal", "review"] {
        let (path, platform, store, slot) = try statusParts()
        store.recordPolls = true
        store.recentSpace = kind == "review" ? nil : "home"
        store.progress = kind == "review" ? .review(review: SyncResetReview(reason: .missingProofs, edits: 1, generation: 3)) : .current
        store.loss = SyncRestoreNotice(first: 0, count: 2, title: "Lost", url: "https://a.test/", reason: .remoteDeletion)
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick(now: .now)
        try await waitUntil { model.status.restoreNotice != nil && model.status.active && !model.status.receiving }
        let notice = try #require(model.status.restoreNotice)
        let host = NSHostingView(rootView: SyncSettingsPane(model: model, openTab: { _, done in done(false) }))
        host.frame = NSRect(x: 0, y: 0, width: 580, height: 900)
        func height() -> CGFloat {
            host.layoutSubtreeIfNeeded()
            return host.fittingSize.height
        }
        let before = height()
        model.openRestore(notice) { _, done in done(false) }
        try await waitUntil { height() > before }
        let expected = kind == "review" ? "Couldn’t open the tab. Create a space, then try again." : "Couldn’t open the tab. Try again."
        #expect(model.status.restoreError == expected)
        store.dismissFailure = .Store(message: "Could not save")
        for all in [false, true] {
            model.dismissRestore(notice, all: all)
            try await waitUntil { !model.busy }
            #expect(model.status.restoreError == "Could not save" && model.error == nil)
            #expect(height() > before && model.status.restoreNotice == notice)
        }
    }
}

@Test @MainActor
func reopeningSettingsWhileDismissingDoesNotOpenTwice() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.loss = SyncRestoreNotice(first: 0, count: 1, title: "Lost", url: "https://a.test/", reason: .remoteDeletion)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let first = SyncSettingsModel(sync: sync), second = SyncSettingsModel(sync: sync)
    first.attach()
    try await waitUntil { first.status.restoreNotice != nil }
    let notice = try #require(first.status.restoreNotice)
    let gate = DispatchSemaphore(value: 0)
    sync.perform({ _ in _ = gate.wait(timeout: .now() + 5) }) { _ in }
    var opened = 0
    first.openRestore(notice) { _, done in opened += 1; done(true) }
    first.detach()
    second.attach()
    second.openRestore(try #require(second.status.restoreNotice)) { _, done in opened += 1; done(true) }
    gate.signal()
    try await waitUntil { second.status.restoreNotice == nil && !second.busy }
    #expect(opened == 1 && store.dismissed == [1])
    second.detach()
}

@Test func restoreControlsDescribeTheNoticeAndUseALiveWindow() throws {
    let sources = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Sources")
    let pane = try String(contentsOf: sources.appendingPathComponent("AraratUI/SyncSettingsPane.swift"), encoding: .utf8)
    #expect(pane.contains("card(notice.heading)"))
    let address = try #require(pane.components(separatedBy: "if let url = notice.selectableURL {").last?.components(separatedBy: "}").first)
    #expect(address.contains("Text(verbatim: url)"))
    #expect(address.contains(".lineLimit(1)"))
    #expect(address.contains(".truncationMode(.middle)"))
    #expect(address.contains(".help(Text(verbatim: url))"))
    #expect(address.contains(".accessibilityLabel(Text(verbatim: url))"))
    #expect(pane.contains(".accessibilityHint(Text(verbatim: matched))"))
    #expect(pane.contains(".accessibilityHint(Text(verbatim: notice.message))"))
    let app = try String(contentsOf: sources.appendingPathComponent("Ararat/main.swift"), encoding: .utf8)
    let action = try #require(app.components(separatedBy: "owner.settings?.setWorkspaceSync").last?.components(separatedBy: "owner.settings?.setArcImport").first)
    #expect(action.contains("[weak owner]"))
    #expect(action.contains("openRegularWindow"))
    #expect(action.contains("openExternalSpace((url, true)"))
}

@Test func alreadyOpenPageKeepsTheNameAndAddressWithoutOfferingAnotherTab() {
    let notice = SyncRestoreNotice(first: 0, count: 1, title: "Draft", url: "https://example.test/", reason: .pageAlreadyOpen)
    #expect(notice.heading == "Page already open on this Mac")
    #expect(notice.message.contains("Draft"))
    #expect(notice.selectableURL == notice.url)
    #expect(notice.openableURL == nil)
}

@Test func restoreURLRemainsSelectableEvenWhenItCanOpen() {
    let url = "file:///local"
    var notice = SyncRestoreNotice(first: 0, count: 1, title: "Local", url: url, reason: .remoteDeletion)
    #expect(notice.selectableURL == url)
    notice.title = url
    #expect(notice.selectableURL == url)
    notice.url = "https://example.test/" + String(repeating: "long/", count: 100) + "end"
    #expect(notice.openableURL != nil)
    #expect(notice.selectableURL == notice.url)
    notice.url = nil
    #expect(notice.selectableURL == nil)
}

@Test(arguments: ["normal", "review", "fork", "offline"]) @MainActor
func restoreReadFailureUsesAnExistingErrorWhenVisible(kind: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    switch kind {
    case "review": store.progress = .review(review: SyncResetReview(reason: .missingProofs, edits: 1, generation: 3))
    case "fork": store.pollError = .Sync(message: "Conflicting history", kind: .reviewRequired)
    case "offline": store.pollError = .Sync(message: "Offline", kind: .temporaryNetwork)
    default: break
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    let model = SyncSettingsModel(sync: sync)
    store.readFailure = .Store(message: "Cannot read local state")
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.restoreReadFailed }
    let other = kind == "offline" || kind == "fork"
    #expect((model.status.error != nil) == other)
    #expect(model.status.restoreReadMessage == (other ? nil : "Cannot read local state"))
    model.detach()
    store.readFailure = nil
    store.loss = SyncRestoreNotice(first: 0, count: 1, title: "Lost", url: nil, reason: .remoteDeletion)
    model.attach()
    try await waitUntil { model.status.restoreNotice != nil }
    model.detach()
    store.readFailure = .Store(message: "Cannot read local state")
    model.attach()
    try await waitUntil { model.status.restoreReadFailed }
    #expect(model.status.restoreReadMessage == (other ? nil : "Couldn’t read restore notices. Reopen Sync settings to try again."))
}

@MainActor
private func syncErrorText(_ status: WorkspaceSyncStatus) -> String? {
    let host = NSHostingView(rootView: SyncConnectionStatus(status: status))
    host.frame = NSRect(x: 0, y: 0, width: 600, height: 300)
    host.layoutSubtreeIfNeeded()
    func errorText(_ view: NSView) -> String? {
        if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == "sync-error" { return marker.text }
        return view.subviews.lazy.compactMap(errorText).first
    }
    return errorText(host)
}

@Test @MainActor
func previewUsesTheRelayDelay() async throws {
    for delay: UInt64 in [10, 300] {
        let (_, _, _, slot) = try statusParts()
        let root = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: root) }
        let path = root.appendingPathComponent("workspace.sqlite").path
        let platform = MemorySlot(path)
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
        var requests = 0
        platform.onRequest = { requests += 1 }
        platform.retryAfter = delay
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        let start = ContinuousClock.now
        let before = Date()
        sync.retry()
        let after = Date()
        let finish = ContinuousClock.now
        try await waitUntil { model.status.retryAt != nil }
        #expect(syncErrorText(model.status) == "The sync server is busy. Ararat will retry automatically.")
        #expect(!model.status.canRetry)
        var expired = model.status
        let changed = expired.expireWait(at: .distantFuture)
        #expect(changed)
        #expect(expired.retryAt == nil)
        #expect(expired.connectionStatus == model.status.connectionStatus)
        #expect(syncErrorText(expired) == "The sync server is busy. Ararat will retry automatically.")
        #expect(!expired.canRetry)
        var manual = expired
        manual.retryInitialPreview = false
        #expect(manual.canRetry)
        #expect(syncErrorText(manual) == "The sync server is busy. Please retry later.")
        let deadline = try #require(model.status.retryAt)
        #expect(deadline.timeIntervalSince(before) >= Double(delay))
        #expect(deadline.timeIntervalSince(after) < Double(delay) + 4)
        platform.retryAfter = nil
        platform.millis += delay * 1000 - 1000
        sync.tick(now: start + .seconds(Double(delay) - 1))
        #expect(requests == 1)
        platform.millis += 5000
        sync.tick(now: finish + .seconds(Double(delay) + 4))
        #expect(requests == 2)
        sync.tick(now: finish + .seconds(310 + Double(delay)))
        #expect(requests == 3)
    }
}

@Test @MainActor
func joinWaitEndsOnCancellation() async throws {
    let (_, _, _, slot) = try statusParts()
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    var requests = 0
    platform.onRequest = { requests += 1 }
    platform.retryAfter = 60
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    try sync.refreshPreview(choices: "{}", answers: nil)
    #expect(requests == 1)
    try sync.cancelPairing()
    platform.millis += 70000
    sync.tick(now: .now + .seconds(70))
    #expect(requests == 1)
    #expect(!slot.contains(.group) && !slot.contains(.pairing))
    #expect(!store.replicaActive())
}

@Test @MainActor
func dailyPagesClearAtMidnight() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let reset = UInt64(Date().timeIntervalSince1970) + 60
    store.progress = .wait(retryAtSeconds: reset, relayNowSeconds: reset - 60)
    store.limit = .pages(reset: reset)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now + .seconds(1)
    sync.tick(now: start)
    try await waitUntil { model.status.dailyLimitMessage != nil }
    #expect(model.status.error == nil && model.status.retryAt == nil)
    store.progress = .current
    store.limit = nil
    sync.tick(now: start + .seconds(60))
    try await waitUntil { model.status.membershipAvailable }
    #expect(model.status.dailyLimitMessage == nil && model.status.error == nil)
}

private final class ChangingJoin: SyncGroupAction, @unchecked Sendable {
    var requests: [String] = []
    var change: (@Sendable () throws -> Void)?
    var removeAnswers = false
    var changesRemaining = 0
    var installed: (() -> Void)?
    override func deployment() -> SyncDeployment {
        SyncDeployment(origin: "https://relay.test", generation: Data(count: 16), operator: Data(count: 32))
    }
    override func joinReplicaPreview(workspace: WorkspaceStore, backup: String, choices: String,
                                     platform: SyncPlatform) throws -> SyncInitialPreview {
        requests.append(choices)
        if changesRemaining > 0 {
            changesRemaining -= 1
            throw CoreError.Sync(message: "The group changed", kind: .joinChanged)
        }
        let current = removeAnswers ? try SyncSettingsChoices().json() : choices
        return SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: "{\"choices\":" + current + "}")
    }
    override func installReplica(workspace: WorkspaceStore, backup: String, approval: Data,
                                 choices: String, platform: SyncPlatform) throws {
        if let change {
            try change()
            throw CoreError.Sync(message: "The local or remote inputs need a new preview approval", kind: .joinChanged)
        }
        installed?()
    }
}

@Test(arguments: ["local", "remote", "removed", "unchanged", "download", "repeated"]) @MainActor
func changedJoinReview(scenario: String) async throws {
    let slot = StatusSlot([:])
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let backup = root.appendingPathComponent("before.sqlite").path
    try store.initialSyncBackup(path: backup)
    let saved = WorkspaceSync.SavedGroup(credentials: Data(), backup: backup, creator: false, replica: true)
    try slot.save(JSONEncoder().encode(saved), as: .group)
    let group = ChangingJoin(noHandle: .init())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                             restoreGroup: { _, _ in group }, installed: {})
    sync.tick()
    let model = SyncSettingsModel(sync: sync)
    var announcements = [String]()
    model.announceReview = { announcements.append($0) }
    model.attach()
    defer { model.detach() }
    var choices = SyncSettingsChoices()
    let key = SyncRecordKey(kind: "profile_name", schema: 1, id: "profile")
    choices.profiles["profile"] = "remote"
    choices.resolve(key: key, field: "name", choice: "Remote")
    choices.answers = [.init(key: key, field: "name", text: "Profile name: Work")]
    group.changesRemaining = scenario == "download" ? 1 : scenario == "repeated" ? 20 : 0
    model.refreshPreview(choices)
    if scenario == "repeated" {
        try await waitUntil { !model.busy }
        for attempt in 2...4 {
            let due = sync.joinRetry
            sync.tick(flush: true, now: due - .milliseconds(1))
            #expect(group.requests.count == attempt - 1)
            sync.tick(flush: true, now: due)
            #expect(group.requests.count == attempt)
            if attempt < 4 { #expect(sync.joinRetry >= due + .seconds(5)) }
        }
        sync.tick(flush: true, now: sync.joinRetry + .seconds(25))
        #expect(group.requests.count == 4)
        try await waitUntil { model.status.error != nil }
        #expect(model.preview == nil)
        return
    }
    if scenario == "download" {
        try await waitUntil { !model.busy }
        #expect(model.error == nil && model.preview == nil)
        sync.tick(now: .now + .seconds(6))
        try await waitUntil { model.preview != nil }
        #expect(group.requests.count == 2 && group.requests.first == group.requests.last)
        #expect(model.reviewNotice == nil && announcements.isEmpty)
        return
    }
    try await waitUntil { model.preview != nil && !model.busy }
    #expect(model.reviewNotice == nil)
    if scenario != "unchanged" {
        group.change = {
            if scenario == "local" { _ = try store.createSpace(windowId: "w", name: "New", spaceId: "new") }
            group.removeAnswers = scenario == "removed"
        }
    }
    model.approvePreview()
    try await waitUntil { !model.busy && model.preview == nil }
    group.change = nil
    sync.tick(now: .now + .seconds(6))
    if scenario == "unchanged" {
        #expect(group.requests.count == 1)
        #expect(announcements.isEmpty)
        return
    }
    try await waitUntil { model.preview != nil }
    let last = try #require(group.requests.last)
    let sent = try JSONDecoder().decode(SyncSettingsChoices.self, from: Data(last.utf8))
    #expect(sent.profiles == choices.profiles && sent.values.first?.choice == "Remote")
    let current = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    #expect((current.backup != backup) == (scenario == "local"))
    let draft = try #require(SyncReviewDraft.read(backup: current.backup))
    let kept = scenario != "removed"
    let restored = try JSONDecoder().decode(SyncSettingsChoices.self, from: Data(draft.choices.utf8))
    #expect(restored.values.count == (kept ? 1 : 0))
    #expect(model.choices.answers.first?.text == (kept ? "Profile name: Work" : nil))
    let notice = "This Mac or the sync group changed during your review. Check the updated merge before you approve it."
        + (kept ? " Answers that still apply were kept." : "")
    #expect(model.reviewNotice == notice)
    #expect(announcements == [notice])
    if scenario == "local" { model.approvePreview() } else { model.reviewLater() }
    try await waitUntil { !model.busy && model.preview == nil }
    #expect(model.reviewNotice == nil)
}

private final class DeletedProfiles: @unchecked Sendable {
    let labels: [String: String]
    let live: Bool
    var requests: [SyncSettingsChoices] = []
    var unavailable = false
    private var issued = 0

    init(_ labels: [String: String], live: Bool) {
        self.labels = labels
        self.live = live
    }

    func preview(_ json: String) throws -> SyncInitialPreview {
        var choices = try json == "{}" ? SyncSettingsChoices() : JSONDecoder().decode(SyncSettingsChoices.self, from: Data(json.utf8))
        requests.append(choices)
        if unavailable { choices.kept = nil }
        for (id, value) in (choices.kept ?? [:]).sorted(by: { $0.key < $1.key }) where value.isEmpty {
            issued += 1
            choices.kept?[id] = "issued-\(issued)"
        }
        choices.inputs = choices.kept == nil ? [:] : ["kept": "digest"]
        let deleted = unavailable ? [:] : labels.filter { choices.profiles[$0.key] == nil }
        let blockers = deleted.filter { choices.kept?[$0.key] == nil }.map { "\($0.value) was deleted from sync. Choose Review Later to keep your local data." }
        let review: [String: Any] = [
            "choices": try JSONSerialization.jsonObject(with: Data(choices.json().utf8)),
            "kept_profiles": deleted.mapValues { ["label": $0, "spaces": 1, "tabs": 2, "folders": 0, "splits": 0, "rules": 0, "from_archive": 3, "recreated": 0] as [String: Any] },
            "mapping_options": ["local": ["profiles": labels.map { ["id": $0.key, "label": $0.value] }],
                                "shared": ["profiles": live ? [["id": "live", "label": "Personal"]] : []]],
            "profiles": choices.profiles, "missing": [], "summary": [], "questions": [], "oversized": [], "blockers": blockers
        ]
        return SyncInitialPreview(approval: Data(count: 32), readiness: blockers.isEmpty,
                                  previewJson: String(decoding: try JSONSerialization.data(withJSONObject: review), as: UTF8.self))
    }
}

private final class DeletedProfilesJoin: SyncGroupAction, @unchecked Sendable {
    var core: DeletedProfiles!
    var installed: String?
    var changesBeforeInstall = 1
    override func deployment() -> SyncDeployment {
        SyncDeployment(origin: "https://relay.test", generation: Data(count: 16), operator: Data(count: 32))
    }
    override func joinReplicaPreview(workspace: WorkspaceStore, backup: String, choices: String,
                                     platform: SyncPlatform) throws -> SyncInitialPreview { try core.preview(choices) }
    override func installReplica(workspace: WorkspaceStore, backup: String, approval: Data,
                                 choices: String, platform: SyncPlatform) throws {
        if changesBeforeInstall > 0 {
            changesBeforeInstall -= 1
            throw CoreError.Sync(message: "The local or remote inputs need a new preview approval", kind: .joinChanged)
        }
        installed = choices
    }
}

private final class DeletedProfilesRecovery: SyncReplicaRecoveryProtocol, @unchecked Sendable {
    let core: DeletedProfiles
    var confirmed: String?
    init(_ core: DeletedProfiles) { self.core = core }
    func preview(backup: String, choices: String, lost: [Data], platform: SyncPlatform) throws -> SyncReplicaRecoveryReview {
        SyncReplicaRecoveryReview(devices: [], removals: lost, initial: try core.preview(choices))
    }
    func confirm(workspace: WorkspaceStore, approval: SyncInitialApproval, selection: SyncReplicaRecoverySelection,
                 platform: SyncPlatform) throws {
        confirmed = approval.choices
        throw CoreError.Store(message: "Stop after recording the choices")
    }
}

@MainActor private func reviewControls(_ model: SyncSettingsModel) throws -> [String: SettingsMarkerView] {
    let host = NSHostingView(rootView: SyncReviewCard(preview: try #require(model.preview), notice: nil, choices: model.choices,
                                                      update: { _ in }, later: {}, approve: {}))
    host.frame = NSRect(x: 0, y: 0, width: 700, height: 900)
    host.layoutSubtreeIfNeeded()
    var found: [String: SettingsMarkerView] = [:]
    func visit(_ view: NSView) {
        if let marker = view as? SettingsMarkerView, let id = marker.identifier?.rawValue, id.hasPrefix("sync-") { found[id] = marker }
        view.subviews.forEach(visit)
    }
    visit(host)
    return found
}

@Test(arguments: [["old": "Work"], ["old": "Work (Profile 1)", "second": "Work (Profile 2)"]], [false, true]) @MainActor
func deletedProfilesAreSharedOnlyAfterAnExplicitChoice(labels: [String: String], live: Bool) async throws {
    let slot = StatusSlot([:])
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let backup = root.appendingPathComponent("before.sqlite").path
    try store.initialSyncBackup(path: backup)
    let saved = WorkspaceSync.SavedGroup(credentials: Data(), backup: backup, creator: false, replica: true)
    try slot.save(JSONEncoder().encode(saved), as: .group)
    let core = DeletedProfiles(labels, live: live)
    let group = DeletedProfilesJoin(noHandle: .init())
    group.core = core
    func open() -> (WorkspaceSync, SyncSettingsModel) {
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                                 restoreGroup: { _, _ in group }, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        sync.tick()
        return (sync, model)
    }
    let (_, first) = open()
    defer { first.detach() }
    first.run { try $0.resumePreview() }
    try await waitUntil { first.preview != nil && !first.busy }
    #expect(first.choices.kept == nil && first.preview?.readiness == false)
    #expect(core.requests.count == 1 && core.requests[0].kept == nil)
    var shown = try reviewControls(first)
    #expect(shown["sync-approve-preview"]?.isEnabled == false)
    let counts = "1 space · 2 tabs\n3 items will move from Archive into the new profile."
    for (id, label) in labels { #expect(shown["sync-deleted-\(id)"]?.text == "\(label)\n\(counts)") }

    for id in labels.keys.sorted() {
        #expect(first.preview?.readiness == false)
        var next = first.choices
        next.share(deleted: id, shared: true)
        first.refreshPreview(next)
        try await waitUntil { !first.busy && first.choices.kept?[id]?.isEmpty == false }
    }
    let identities = try #require(first.choices.kept)
    #expect(Set(identities.keys) == Set(labels.keys) && Set(identities.values).count == labels.count)
    #expect(first.choices.inputs == ["kept": "digest"])
    #expect(core.requests.flatMap { ($0.kept ?? [:]).values }.filter(\.isEmpty).count == labels.count)
    shown = try reviewControls(first)
    #expect(shown["sync-approve-preview"]?.isEnabled == true)
    for id in labels.keys { #expect(shown["sync-deleted-\(id)"]?.text?.hasSuffix("sign-ins.") == true) }
    #expect(try store.replicaBackupMatches(path: backup) && group.installed == nil)

    first.reviewLater()
    try await waitUntil { !first.busy && first.preview == nil }
    #expect(first.choices.kept == nil)
    let (sync, second) = open()
    defer { second.detach() }
    second.announceReview = { _ in }
    second.run { try $0.resumePreview() }
    try await waitUntil { second.preview != nil && !second.busy }
    #expect(second.choices.kept == identities && core.requests.last?.kept == identities)
    #expect(core.requests.last?.inputs == ["kept": "digest"])

    var changed = second.choices
    changed.share(deleted: "old", shared: false)
    second.refreshPreview(changed)
    try await waitUntil { !second.busy && second.choices.kept?["old"] == nil }
    #expect(second.preview?.readiness == false && second.choices.kept?["second"] == identities["second"])
    #expect(try reviewControls(second)["sync-approve-preview"]?.isEnabled == false)
    changed.share(deleted: "old", shared: true)
    second.refreshPreview(changed)
    try await waitUntil { !second.busy && second.preview?.readiness == true }
    let final = second.choices
    second.approvePreview()
    try await waitUntil { !second.busy && second.preview == nil }
    sync.tick(now: .now + .seconds(6))
    try await waitUntil { second.preview != nil }
    #expect(second.choices.kept == final.kept && core.requests.last?.kept == final.kept)
    #expect(second.reviewNotice?.hasSuffix("Answers that still apply were kept.") == true)
    second.approvePreview()
    try await waitUntil { group.installed != nil }
    let installed = try JSONDecoder().decode(SyncSettingsChoices.self, from: Data(#require(group.installed).utf8))
    #expect(installed.kept == final.kept && installed.inputs == ["kept": "digest"])
}

@Test(arguments: [false, true]) @MainActor
func returnReviewsLaterWhileADeletedProfileIsUndecided(shared: Bool) throws {
    _ = NSApplication.shared
    let core = DeletedProfiles(["old": "Work"], live: false)
    let preview = try core.preview(shared ? #"{"kept":{"old":"new"},"profiles":{},"directories":{},"inputs":{},"values":[],"keep_local":[]}"# : "{}")
    var later = 0
    let host = NSHostingView(rootView: SyncReviewCard(preview: preview, notice: nil, choices: try .restored(preview, answers: nil),
                                                      update: { _ in }, later: { later += 1 }, approve: { Issue.record("Enabled sync") }))
    let window = OffscreenKeyWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 900), styleMask: .borderless, backing: .buffered, defer: false)
    window.contentView = host
    defer { window.contentView = nil }
    host.layoutSubtreeIfNeeded()
    let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                            windowNumber: window.windowNumber, context: nil, characters: "\r",
                                            charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36))
    _ = window.performKeyEquivalent(with: event)
    #expect(later == (shared ? 0 : 1))
}

@Test @MainActor
func deletedProfilesAreAbsentWithoutADeletion() async throws {
    let (path, platform, store, slot) = try statusParts()
    let model = SyncSettingsModel(sync: WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}))
    model.preview = try DeletedProfiles([:], live: true).preview("{}")
    let shown = try reviewControls(model)
    #expect(Array(shown.keys) == ["sync-approve-preview"] && shown["sync-approve-preview"]?.isEnabled == true)
}

@Test @MainActor
func deletingAProfileLocallyDropsItsSavedShareChoice() async throws {
    let slot = StatusSlot([:])
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let backup = root.appendingPathComponent("before.sqlite").path
    try store.initialSyncBackup(path: backup)
    let saved = WorkspaceSync.SavedGroup(credentials: Data(), backup: backup, creator: false, replica: true)
    try slot.save(JSONEncoder().encode(saved), as: .group)
    var choices = SyncSettingsChoices()
    choices.kept = ["old": "new"]
    choices.profiles = ["mine": "live"]
    try SyncReviewDraft(choices: choices.json(), answers: Data("[]".utf8)).save(backup: backup)
    let core = DeletedProfiles(["old": "Work"], live: true)
    core.unavailable = true
    let group = DeletedProfilesJoin(noHandle: .init())
    group.core = core
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                             restoreGroup: { _, _ in group }, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.announceReview = { _ in }
    model.attach()
    defer { model.detach() }
    sync.tick()
    model.run { try $0.resumePreview() }
    try await waitUntil { !model.busy && (model.preview != nil || model.error != nil) }
    #expect(model.error == nil && model.preview?.readiness == true)
    #expect(model.choices.kept == nil && model.choices.profiles == ["mine": "live"])
    #expect(try #require(SyncReviewDraft.read(backup: backup)).choices.contains("kept") == false)
}

@Test @MainActor
func deletedProfilesAreOfferedWhenJoiningWithAPhrase() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    store.retired = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    let action = DeletedProfilesRecovery(DeletedProfiles(["old": "Work"], live: false))
    _ = try sync.beginRecovery { action }
    _ = try sync.reviewRecovery(lost: [])
    try sync.reviewRecoveryMerge(keep: [])
    try await waitUntil { model.preview != nil }
    let before = try reviewControls(model)
    #expect(before["sync-deleted-old"] != nil && before["sync-approve-preview"]?.isEnabled == false)
    var choices = model.choices
    choices.share(deleted: "old", shared: true)
    model.refreshPreview(choices)
    try await waitUntil { !model.busy && model.choices.kept?["old"] == "issued-1" }
    #expect(try reviewControls(model)["sync-approve-preview"]?.isEnabled == true)
    model.approvePreview(removal: model.status.removal)
    try await waitUntil { action.confirmed != nil }
    let confirmed = try JSONDecoder().decode(SyncSettingsChoices.self, from: Data(#require(action.confirmed).utf8))
    #expect(confirmed.kept == ["old": "issued-1"] && confirmed.inputs == ["kept": "digest"])
}

@Test @MainActor func signedRosterDepartureMessages() {
    for (reason, message) in [
        ("Signed roster no longer admits this device", "This Mac was removed from the sync group. Your spaces, tabs and unsent edits stay on this Mac. To sync again, pair this Mac from another Mac in the group."),
        ("Writer replaced", "This Mac was replaced by a restored copy. Its workspace and unsent edits stay on this Mac. To sync again, pair it from another Mac.")
    ] {
        var status = WorkspaceSyncStatus()
        status.recordFailure(CoreError.Sync(message: reason, kind: .reviewRequired))
        #expect(status.authorizationRefused)
        #expect(!status.canRetry)
        #expect(SyncSettingsPane.statusMessage(reason) == message)
        #expect(SyncSettingsPane.statusMessage("Relay returned HTTP 401") != message)
        #expect(SyncSettingsPane.statusMessage("Relay returned HTTP 403") != message)
    }
}

@Test(arguments: [401, 409, 503]) @MainActor
func rotationRetryWithoutUserAction(code: Int) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 1
    store.pollError = code == 503 ? .Sync(message: "Relay request failed", kind: .temporaryNetwork)
        : .Sync(message: "Relay returned HTTP \(code)", kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.error != nil }
    store.pollError = nil
    store.sent = []
    for minute in 1...10 { sync.tick(now: start + .seconds(minute * 60)) }
    if code == 401 {
        #expect(store.polls.count == 1)
        #expect(store.unsent == 1 && model.status.authorizationRefused)
    } else {
        try await waitUntil { model.status.membershipAvailable }
        #expect(store.sent == [1])
        #expect((2...4).contains(store.polls.count))
    }
}

@Test @MainActor
func repeatedRotationsResumeAtNextPoll() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.unsent = 1
    store.progress = .rotated(credentials: Data([4]))
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.error != nil }
    #expect(store.polls.count == 3)
    let bytes = try #require(try slot.read(.group))
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: bytes)
    #expect(saved.credentials == Data([4]))
    store.progress = .current
    store.sent = []
    sync.tick(now: start + .seconds(600))
    try await waitUntil { model.status.membershipAvailable }
    #expect(store.polls.count == 4)
    #expect(store.sent == [1])
}

@Test @MainActor
func rotationResumesAndKeepsNoticeUntilDisplayed() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    let request = try first.reviewRotation(lost: [])
    try first.confirmRotation(request, keep: [])
    #expect(store.preparedAfter == 2)
    let second = make()
    let model = SyncSettingsModel(sync: second)
    model.attach()
    defer { model.detach() }
    second.tick()
    try await waitUntil { model.status.rotation == .pending(lost: []) }
    #expect(store.steps.isEmpty)
    #expect(try second.advanceRotation(cancel: true) == .idle)
    let removal = try second.reviewRotation(lost: [Data([3])])
    try second.confirmRotation(removal, keep: [])
    #expect(try second.advanceRotation() == .unseen(hash: Data([8])))
    let third = make()
    third.tick()
    #expect(try third.showPhrase().words == "fixture")
    try third.phraseSeen(Data([7]))
    store.rotationError = .Store(message: "Disk full")
    #expect(throws: CoreError.self) { try third.phraseSeen(Data([8])) }
    #expect(store.rotation == .unseen(hash: Data([8])))
    store.rotationError = nil
    try third.phraseSeen(Data([8]))
    #expect(store.rotation == .idle)
}

@Test func rotationLimitTimeAndReason() throws {
    let now = Calendar.current.startOfDay(for: Date())
    for seconds: UInt64? in [nil, 0, 86401] {
        let limit = SyncRotationLimit(retryAfter: seconds, received: now)
        #expect(limit.retryAt == nil)
        #expect(limit.message(for: .changePhrase) == "The recovery phrase wasn’t changed. The sync server couldn’t complete the change. Your current phrase still works. Try again later.")
        #expect(limit.message(for: .recover) == "Recovery didn’t finish. The sync server couldn’t complete the change. Try again later.")
        #expect(limit.message(for: .remove("Mac")) == "“Mac” wasn’t removed. The sync server couldn’t complete the change. “Mac” can keep syncing until you remove it. Try again later.")
    }
    for (offset, seconds, minutes): (Double, UInt64, Double) in [
        (0, 1, 1), (0, 60, 1), (0, 61, 2), (0, 300, 5), (0, 86400, 1440),
        (57_570, 1, 960), (86_340, 29, 1440), (86_370, 29, 1440), (86_370, 30, 1440),
    ] {
        let now = now.addingTimeInterval(offset)
        let limit = SyncRotationLimit(retryAfter: seconds, received: now)
        #expect(limit.retryAt == now.addingTimeInterval(Double(seconds)))
        let end = Calendar.current.startOfDay(for: now).addingTimeInterval(minutes * 60)
        let day = Calendar.current.isDate(now, inSameDayAs: end)
        let time = end.formatted(date: day ? .omitted : .abbreviated, time: .shortened)
        #expect(limit.message(for: .remove("Mac")) == "“Mac” wasn’t removed. The sync server reached its daily limit. “Mac” can keep syncing until you remove it. Try again after \(time).")
        #expect(limit.message(for: .recover).hasSuffix("Try again after \(time)."))
        #expect(limit.groupBusyMessage.hasSuffix("Try again after \(time)."))
    }
}

@Test func groupBusyErrorSaysOnceWhenToTryAgain() {
    let error = CoreError.Sync(message: "Relay returned HTTP 409", kind: .groupBusy(retryAfter: nil))
    #expect(error.storeMessage == "Another change to the sync group is still in progress. Your edits stay on this Mac. Try again in a few minutes. It can take up to 30 minutes.")
}

@Test @MainActor
func rotationRefusalSurvivesRestartWithoutRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    try first.confirmRotation(first.reviewRotation(lost: []), keep: [])
    store.rotationError = .Sync(message: "Relay returned HTTP 507", kind: .relayLimit(retryAfter: 300))
    #expect(throws: CoreError.self) { try first.advanceRotation() }
    let next = make()
    let model = SyncSettingsModel(sync: next)
    model.attach()
    defer { model.detach() }
    next.tick()
    try await waitUntil { model.status.rotationLimit != nil }
    let limit = try #require(model.status.rotationLimit)
    #expect(limit.retryAt == limit.received.addingTimeInterval(300))
    next.tick(now: .now + .seconds(3600))
    #expect(store.steps == [false])
    store.rotationError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    #expect(throws: CoreError.self) { try next.advanceRotation() }
    try await waitUntil { model.status.rotationLimit == nil }
    store.rotationError = .Sync(message: "Signed roster no longer admits this device", kind: .reviewRequired)
    #expect(throws: CoreError.self) { try next.advanceRotation(cancel: true) }
    try await waitUntil { model.status.authorizationRefused }
    #expect(model.status.rotation == .idle && !model.status.rotating)
}

@Test(arguments: ["tick", "remove", "phrase", "confirm", "advance"]) @MainActor
func restoredWriterInterruptsRotation(route: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let reason = "Restored sync writer"
    let notice = "This Mac was restored from a backup. It can’t send edits yet. Review the replacement to reconnect this Mac."
    let lost = route == "phrase" ? [] : [Data([3])]
    let first = make()
    let review = try first.reviewRotation(lost: lost)
    if route == "advance" { try first.confirmRotation(review, keep: []) }
    store.pollError = .Sync(message: reason, kind: .other)
    for restart in [false, true] {
        let sync = restart ? make() : first
        let model = SyncSettingsModel(sync: sync)
        var spoken: [String] = []
        model.announceOperation = { message, _ in spoken.append(message) }
        model.attach()
        defer { model.detach() }
        if restart || route == "tick" { sync.tick(force: true, now: .now + .seconds(60)) }
        else if route == "advance" { model.run { try $0.runRotation() } }
        else if route == "confirm" { model.run { try $0.confirmRotation(review, keep: []) } }
        else { model.run { _ = try $0.reviewRotation(lost: lost) } }
        try await waitUntil { !model.busy && (model.status.restoredWriter != nil || model.error != nil || model.status.error != nil) }
        #expect(model.error == nil && model.status.error == nil && syncErrorText(model.status) == nil)
        #expect(!spoken.contains(reason) && spoken.filter { $0 == notice }.count == 1)
        #expect(model.status.operationMessage == notice && !model.status.replacing && !model.status.canRetry)
        let old = try #require(model.status.restoredWriter?.device)
        let host = NSHostingView(rootView: SyncSettingsPane(model: model))
        host.frame = NSRect(x: 0, y: 0, width: 700, height: 1200)
        host.layoutSubtreeIfNeeded()
        func button(_ view: NSView) -> Bool {
            view.identifier?.rawValue == "sync-review-replacement" || view.subviews.contains(where: button)
        }
        #expect(button(host))
        let polls = store.polls.count
        sync.tick(edited: true, now: .now + .seconds(900))
        #expect(store.polls.count == polls && store.confirmations.isEmpty)
        #expect(store.steps == (route == "advance" ? [false] : []))
        #expect((store.preparedAfter != nil) == (route == "advance"))
        if route == "advance" { #expect(store.rotation == .unseen(hash: Data([8]))) }
        if restart {
            store.completeReplacement = true
            let replacement = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
                candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
            try sync.confirmReplacement(replacement)
            store.pollError = nil
            sync.tick(force: true)
            try await waitUntil { model.status.restoredWriter == nil && model.status.membershipAvailable }
            #expect(store.confirmations.count == 1 && model.status.rotation == store.rotation)
            if route == "advance" { #expect(try sync.showPhrase().words == "fixture") }
        }
    }
}

@Test @MainActor
func replacementNeedsFreshConfirmationBeforeDiscardingEdits() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil }
    #expect(model.status.operationMessage == "This Mac was restored from a backup. It can’t send edits yet. Review the replacement to reconnect this Mac.")
    let old = try #require(model.status.restoredWriter?.device)
    let keep = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
    #expect(!keep.discards && keep.detail.hasPrefix("This copy will keep its unsent edits."))
    store.replacementError = .Sync(message: "Stale reset confirmation", kind: .reviewRequired)
    #expect(throws: CoreError.self) { try sync.confirmReplacement(keep) }
    try await waitUntil { model.status.operationMessage == "This copy or the sync group changed. Review the replacement again." }
    #expect(model.status.error == "The sync group changed. Click Review Replacement… to try again.")
    #expect(model.status.failureKind == .reviewRequired)
    #expect(!model.status.replacing)
    store.newReset = SyncCopyReset(revision: 4, edits: 2, pinPresent: false)
    let discard = try sync.reviewReplacement()
    #expect(discard.discards && discard.title == "Discard 2 local edits and match the sync group?")
    #expect(discard.discardWarning == "The discarded edits can’t be recovered.")
    #expect(throws: CoreError.self) { try sync.confirmReplacement(keep) }
    #expect(store.confirmations.count == 1 && store.confirmations.first?.reset == nil)
    store.replacementError = .Store(message: "Relay request failed")
    #expect(throws: CoreError.self) { try sync.confirmReplacement(discard) }
    #expect(store.confirmations.count == 2 && store.confirmations.last?.reset?.edits == 2)
}

@Test(arguments: ["Signed roster no longer admits this device", "Writer replaced"]) @MainActor
func secondRestoreReviewText(reason: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    for restart in [false, true] {
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick(force: true)
        if !restart {
            try await waitUntil { model.status.restoredWriter != nil }
            store.reviewError = .Sync(message: reason, kind: .reviewRequired)
            store.retired = true
            #expect(throws: CoreError.self) { try sync.reviewReplacement() }
        }
        try await waitUntil { model.status.canRejoin && model.status.error != nil }
        #expect(model.status.error == (restart ? "Writer replaced" : reason))
        #expect(syncErrorText(model.status) == (model.status.issue == .replaced
            ? "This Mac was replaced by a restored copy. Its workspace and unsent edits stay on this Mac. To sync again, pair it from another Mac."
            : "This Mac was removed from the sync group. Your spaces, tabs and unsent edits stay on this Mac. To sync again, pair this Mac from another Mac in the group."))
    }
}

@MainActor private func markerText(_ id: String, _ model: SyncSettingsModel) -> String? {
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    host.frame = NSRect(x: 0, y: 0, width: 700, height: 1400)
    host.layoutSubtreeIfNeeded()
    func find(_ view: NSView) -> String? {
        if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == id { return marker.text }
        return view.subviews.compactMap(find).first
    }
    return find(host)
}

@Test @MainActor
func setUpCardSaysWhatPairingWaitsFor() async throws {
    let session = WorkspaceSession()
    _ = try session.openRegularStore(path: statusDatabasePath())
    let model = SyncSettingsModel(sync: try #require(session.workspaceSync))
    model.attach()
    defer { model.detach() }
    try await waitUntil { model.status.canSetUp }
    model.rootMode = .pairing
    #expect(markerText("sync-setup-waiting", model) == nil)
    model.pairing = true
    #expect(markerText("sync-setup-waiting", model) == "Waiting for your other Mac to finish pairing.")
    model.pairApproval = "0123456789"
    #expect(markerText("sync-setup-waiting", model) == "Click Approve Pairing to continue.")
}

@Test(arguments: [(UInt64(0), nil), (1, "1 edit waiting"), (6, "6 edits waiting")] as [(UInt64, String?)]) @MainActor
func reviewedOldCopyShowsOneEditCount(edits: UInt64, expected: String?) async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    store.unsent = edits
    store.sealed = 1
    store.pollError = .Store(message: "Restored sync writer")
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil && model.status.pending?.queued == edits }
    #expect(markerText("sync-waiting-edits", model) == expected)
    #expect(markerText("sync-sealed-edits", model) == nil)
    let old = try #require(model.status.restoredWriter?.device)
    model.replacement = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: SyncCopyReset(revision: 4, edits: edits, pinPresent: true)))
    #expect(markerText("sync-waiting-edits", model) == expected)
    #expect(markerText("sync-sealed-edits", model) == nil)
    model.replacement = nil
    #expect(markerText("sync-waiting-edits", model) == expected)
    #expect(markerText("sync-sealed-edits", model) == nil)
}

@Test(arguments: [false, true]) @MainActor
func emptyWorkspaceOffersNewSpaceAfterOfflineRecovery(recovering: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    if recovering {
        try slot.recoverySave(expected: nil, next: Data([9]))
        store.recoverySteps = [.success(.installed)]
        store.removedDuringRecovery = true
    }
    store.recordPolls = true
    store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [],
        profiles: [WorkspaceProfile(directory: "Default", name: "Personal")]))
    sidebar.setArchiveSync(sync, windowID: "w")
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    container.frame = NSRect(x: 0, y: 0, width: 960, height: 580)
    sidebar.onCreatePageChanged = { [weak container] in container?.selectionChanged() }
    func views(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(views) }
    let hints = try #require(views(container).compactMap { $0 as? EmptyPageHints }.first)
    func words() -> [String] { views(hints).compactMap { ($0 as? NSTextField)?.stringValue } }
    func buttons() -> [String] { views(hints).compactMap { ($0 as? NSButton)?.title } }
    let empty = ["No spaces", "Create a space to open tabs."]
    #expect(words() == empty)
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    sync.tick(force: true)
    try await waitUntil { model.status.active && model.status.error != nil }
    #expect(words() == empty)
    #expect(views(hints).compactMap { ($0 as? NSTextField)?.accessibilityLabel() } == words())
    #expect(buttons() == ["New Space…"])
    store.pollError = nil
    sync.retry()
    try await waitUntil { model.status.lastVerified != nil }
    #expect(words() == empty && buttons() == ["New Space…"])
}

@Test(arguments: ["listed", "removed", "replaced"], [false, true]) @MainActor
func stoppedSecondRestoreNamesItsEarlierEntry(entry: String, restart: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    let model = SyncSettingsModel(sync: first)
    model.attach()
    defer { model.detach() }
    first.tick(force: true)
    try await waitUntil { model.status.restoredWriter != nil }
    #expect(model.status.earlierEntryNotice == nil)
    let own = try #require(model.status.restoredWriter?.device)
    store.activeSuccessor = entry == "listed" ? own : entry == "replaced" ? Data(repeating: 9, count: 32) : nil
    store.retired = true
    store.reviewError = .Sync(message: "Writer replaced", kind: .reviewRequired)
    #expect(throws: CoreError.self) { try first.reviewReplacement() }
    let next = restart ? make() : first
    let shown = SyncSettingsModel(sync: next)
    shown.attach()
    defer { shown.detach() }
    next.tick(force: true)
    try await waitUntil { shown.status.canRejoin }
    #expect(markerText("sync-join", shown) != nil)
    let id = own.prefix(5).map { String(format: "%02x", $0) }.joined()
    #expect(markerText("sync-earlier-entry", shown) == (entry == "listed"
        ? "This Mac’s earlier entry (\(id)) is still in the group. On another Mac, remove it under Devices. If the group already has 8 Macs, do this before you pair. If you join with a recovery phrase, select this entry in the list instead."
        : nil))
}

@Test @MainActor
func rejoiningKeepsTheSavedServerWhenALinkNamesAnother() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.retired = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick(force: true)
    try await waitUntil { model.status.canRejoin }
    #expect(model.status.deployment?.origin == "https://relay.test")
    let link = try syncPairingLink(deployment: defaultSyncDeployment(), rendezvous: Data(count: 16))
    #expect(throws: CoreError.Store(message: "Use a link from another Mac on your sync server.")) {
        try sync.joinPair(link: link, code: "12345678")
    }
    #expect(model.status.deployment?.origin == "https://relay.test")
    #expect(!slot.contains(.pairing) && !slot.contains(.rejoin))
}

@Test @MainActor
func removedMacCanPairWithTheSameOperatorsNewGeneration() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.retired = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick(force: true)
    try await waitUntil { model.status.canRejoin }
    var deployment = try #require(model.status.deployment)
    deployment.generation = Data(repeating: 9, count: 16)
    let link = try syncPairingLink(deployment: deployment, rendezvous: Data(count: 16))
    var requested = false
    platform.onRequest = { requested = true }
    #expect(throws: (any Error).self) { try sync.joinPair(link: link, code: "12345678") }
    #expect(requested)
}

@Test @MainActor
func returningToGroupCreationKeepsTheRequestWaitingForItsProof() throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: StatusSlot([:]), installed: {})
    var deployment = defaultSyncDeployment()
    let first = try sync.prepareCreate(deployment: deployment, choices: "{}")
    let again = try sync.prepareCreate(deployment: deployment, choices: "{}")
    #expect(again.command == first.command && again.number == first.number)
    deployment.generation = Data(repeating: 9, count: 16)
    let other = try sync.prepareCreate(deployment: deployment, choices: "{}")
    #expect(other.command != first.command)
}

private func creationProof(_ provision: SyncProvision, key: Curve25519.Signing.PrivateKey) throws -> String {
    let fields = provision.command.split(separator: " ")
    try #require(fields.count >= 3 && fields[0] == "sync-operator" && fields[1] == "approve")
    let statement = try decodeSyncProof(proof: String(fields[2]))
    let proof = Data([0x82]) + statement + Data([0x58, 0x40]) + (try key.signature(for: statement))
    return WorkspaceSync.base64url(proof)
}

@Test @MainActor
func firstGroupKeepsTheApprovedRequestAcrossRelaunchBeforeReview() async throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let slot = StatusSlot([:])
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let key = Curve25519.Signing.PrivateKey()
    var deployment = defaultSyncDeployment()
    deployment.operator = key.publicKey.rawRepresentation
    let first = try sync.prepareCreate(deployment: deployment, choices: "{}")
    let proof = try creationProof(first, key: key)
    var requested = false
    platform.onRequest = {
        requested = true
        #expect(slot.contains(.replacement) && slot.contains(.recoveryCandidate))
    }
    slot.interruptSave = true
    #expect(throws: CoreError.self) { try sync.importProof(proof, choices: "{}") }
    #expect(!requested)
    slot.interruptSave = false
    #expect(throws: CoreError.self) { try sync.importProof(proof, choices: "{}") }
    #expect(requested && !slot.activated)
    let restarted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: restarted)
    model.attach()
    defer { model.detach() }
    restarted.tick()
    try await waitUntil { model.status.canSetUp }
    let retry = try restarted.prepareCreate(deployment: deployment, choices: "{}")
    #expect(retry.command == first.command && retry.number == first.number)
}

private func serveCreation(_ provision: SyncProvision, on platform: MemorySlot, generation: Data, status: UInt16) throws {
    let statement = try decodeSyncProof(proof: String(provision.command.split(separator: " ")[2]))
    platform.relay = { request in
        if request.url.hasSuffix("/v1/time") {
            return SyncHttpResponse(retryAfter: nil, status: 200, body: Data([0x82, 0x19, 0x03, 0xe8, 0x50]) + generation)
        }
        guard request.url.hasSuffix("/v2/groups") else { throw CoreError.Store(message: "offline") }
        return SyncHttpResponse(retryAfter: nil, status: status, body: Data([0x82]) + statement.suffix(51))
    }
}

@Test @MainActor
func leavingARefusedCreationAllowsAnotherServerOrPairingAndComingBack() throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let slot = StatusSlot([:])
    let key = Curve25519.Signing.PrivateKey()
    var deployment = defaultSyncDeployment()
    deployment.operator = key.publicKey.rawRepresentation
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let first = try sync.prepareCreate(deployment: deployment, choices: "{}")
    try serveCreation(first, on: platform, generation: deployment.generation, status: 409)
    #expect(throws: CoreError.self) { try sync.importProof(creationProof(first, key: key), choices: "{}") }
    #expect(!slot.activated)
    var other = deployment
    other.generation = Data(repeating: 9, count: 16)
    let restarted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    #expect(try restarted.prepareCreate(deployment: other, choices: "{}").number != first.number)
    #expect(try restarted.prepareCreate(deployment: deployment, choices: "{}").command == first.command)
    platform.relay = nil
    var requested = false
    platform.onRequest = { requested = true }
    let link = try syncPairingLink(deployment: deployment, rendezvous: Data(count: 16))
    #expect(throws: (any Error).self) { try restarted.joinPair(link: link, code: "12345678") }
    #expect(requested)
}

@Test @MainActor
func creationInterruptedAfterSavingTheGroupResumesAtTheReview() async throws {
    let path = try statusDatabasePath()
    let platform = MemorySlot(path)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let slot = StatusSlot([:])
    let key = Curve25519.Signing.PrivateKey()
    var deployment = defaultSyncDeployment()
    deployment.operator = key.publicKey.rawRepresentation
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let first = try sync.prepareCreate(deployment: deployment, choices: "{}")
    try serveCreation(first, on: platform, generation: deployment.generation, status: 200)
    slot.interruptRemoval = true
    #expect(throws: CoreError.Store(message: "Interrupted")) {
        try sync.importProof(creationProof(first, key: key), choices: "{}")
    }
    #expect(slot.contains(.group) && slot.contains(.recoveryCandidate))
    slot.interruptRemoval = false
    let restarted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: restarted)
    model.attach()
    defer { model.detach() }
    restarted.tick()
    try await waitUntil { model.status.setupAvailable }
    #expect(!model.status.canSetUp && !model.status.resumingPairing && !store.replicaActive())
    let group = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    let staged = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.recoveryCandidate)))
    #expect(group.creator && group.credentials == staged.credentials)
}

@Test(arguments: [true, false]) @MainActor
func pairingAgainNamesTheEarlierEntryInDevices(listed: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.retired = true
    let credentials = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group))).credentials
    let own = try syncCredentialDevice(bytes: credentials)
    store.activeSuccessor = own
    let backup = URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("before.sqlite").path
    try store.initialSyncBackup(path: backup)
    try slot.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: credentials, backup: backup, creator: false, replica: true)), as: .rejoin)
    let group = ChangingJoin(noHandle: .init())
    group.installed = {
        store.retired = false
        store.activeSuccessor = nil
        store.rejoined = true
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                             restoreGroup: { _, _ in group }, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.setupAvailable }
    model.refreshPreview(SyncSettingsChoices())
    try await waitUntil { model.preview != nil && !model.busy }
    #expect(model.error == nil)
    model.approvePreview()
    try await waitUntil { !model.busy && model.status.active }
    #expect(model.error == nil)
    #expect(model.status.earlierDevice == own)
    var status = model.status
    status.devices = [SyncDeviceStatus(id: listed ? own : Data(repeating: 9, count: 32), revision: 2, own: false, joinedWithPhrase: false)]
    let id = own.prefix(5).map { String(format: "%02x", $0) }.joined()
    #expect(status.movedNotice == (listed ? "This Mac’s earlier entry (\(id)) is still in the group. Remove it under Devices." : nil))
    #expect(status.earlierEntryNotice == nil)
}

@Test @MainActor
func manualReplacementRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var spoken: [String] = []
    model.announceOperation = { message, _ in spoken.append(message) }
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    store.unsent = 1
    store.pollError = .Store(message: "Restored sync writer")
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil }
    let history = "Ararat couldn’t verify all the changes this Mac had already seen. Sync is paused. Keep your backup and check your latest edits on another Mac before continuing. To sync again, remove this Mac under Devices on another Mac, then click Review Replacement… here and pair it."
    store.reviewError = .Sync(message: "Missing verified manifest", kind: .replacementHistoryNotCovered)
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.failureKind == .replacementHistoryNotCovered }
    #expect(model.status.operationMessage == history && spoken.last == history)
    #expect(syncErrorText(model.status) == nil && !model.status.retriesAutomatically)
    let preview = "The local or remote inputs need a new preview approval"
    store.reviewError = .Sync(message: preview, kind: .joinChanged)
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.failureKind == .joinChanged }
    #expect(spoken.contains("Checking sync history…"))
    #expect(model.status.operationMessage != "Checking sync history…")
    #expect(model.status.error == "The sync group changed. Click Review Replacement… to try again.")
    #expect(SyncSettingsPane.statusMessage(preview, pairing: true).contains("Review Workspace Merge"))
    store.reviewError = .Sync(message: "Relay returned HTTP 429", kind: .relayBusy(retryAfter: 60))
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.failureKind == .relayBusy(retryAfter: 60) }
    #expect(syncErrorText(model.status) == "The sync server is busy. Try again in a minute.")
    #expect(!model.status.replacing && !model.status.retriesAutomatically)
    let old = try #require(model.status.restoredWriter?.device)
    let review = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
    spoken.removeAll()
    store.replacementError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    #expect(throws: CoreError.self) { try sync.confirmReplacement(review) }
    try await waitUntil { model.status.failureKind == .temporaryNetwork }
    #expect(spoken.contains("Checking sync history…"))
    #expect(model.status.operationMessage != "Checking sync history…")
    #expect(model.status.operationMessage != history)
    #expect(syncErrorText(model.status) == "Can’t reach the sync server. Check your internet connection and try syncing again.")
    for delay: UInt64 in [61, 3599, 3601, 86400] {
        store.replacementError = .Sync(message: "Relay returned HTTP 429", kind: .relayBusy(retryAfter: delay))
        let start = Date()
        #expect(throws: CoreError.self) { try sync.resumeReplacement() }
        let end = Date()
        try await waitUntil { model.status.failureKind == .relayBusy(retryAfter: delay) }
        let expected = [start, end].map { now in
            let retry = Date(timeIntervalSinceReferenceDate: ((now.timeIntervalSinceReferenceDate + Double(delay)) / 60).rounded(.up) * 60)
            let sameDay = Calendar.current.isDate(now, inSameDayAs: retry)
            let time = retry.formatted(date: sameDay ? .omitted : .abbreviated, time: .shortened)
            return "This sync group can’t replace more Macs today. Your edits stay on this Mac. Try again after \(time)."
        }
        let message = try #require(syncErrorText(model.status))
        #expect(expected.contains(message))
        #expect(model.status.replacing && !model.status.retriesAutomatically)
    }
    sync.tick(now: .now + .seconds(86401))
    #expect(store.confirmations.count == 5 && store.unsent == 1)
    store.replacementError = nil
    store.completeReplacement = true
    slot.interruptSave = true
    #expect(throws: CoreError.self) { try sync.resumeReplacement() }
    try await waitUntil { model.status.error == "Disk full" }
    slot.interruptSave = false
    model.run { try $0.resumeReplacement() }
    try await waitUntil { !model.busy && model.status.restoredWriter == nil }
    #expect(store.confirmations.count == 7 && store.unsent == 1)
}

@Test @MainActor
func stoppedHistoryResume() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    try sync.confirmRotation(sync.reviewRotation(lost: []), keep: [])
    store.rotationError = .Sync(message: WorkspaceSyncStatus.historyConflict, kind: .reviewRequired)
    #expect(throws: CoreError.self) { try sync.runRotation() }
    try await waitUntil { model.status.error == WorkspaceSyncStatus.historyConflict }
    #expect(model.status.rotating && !model.status.advancingRotation)
    #expect(syncErrorText(model.status)?.hasSuffix("then click Resume here.") == true)
    store.retired = true
    store.rotationError = .Sync(message: "Signed roster no longer admits this device", kind: .reviewRequired)
    model.run { try $0.runRotation() }
    try await waitUntil { !model.busy && model.status.canRejoin }
    #expect(!model.status.rotating)
}

@Test @MainActor
func failedReplacementChecksExplainHowToSyncAgain() async throws {
    let text = "Ararat couldn’t verify this Mac’s sync data. Your spaces, tabs and unsent edits stay on this Mac. If you have another Mac in the group, remove this Mac there under Devices, then click Resume Replacement here and pair it."
    let phrase = "This copy of your data was made before the recovery phrase changed, so this Mac can’t resume sync with it. Your spaces, tabs and unsent edits stay on this Mac. If you have another Mac in the group, remove this Mac there under Devices, then click Resume Replacement here and pair it."
    let changed = "The sync group changed. Click Resume Replacement to try again."
    let changing = phrase.replacingOccurrences(of: "before the recovery phrase changed", with: "while the recovery phrase was changing")
    let fallback = "Ararat couldn’t finish replacing this Mac. Your spaces, tabs and unsent edits stay on this Mac."
    for (reason, expected) in [("Invalid prior content key", phrase), ("The copy has a pending rotation handoff", changing), ("Invalid item order", text), ("Finish pending sync recovery first", fallback), ("Invalid replacement rotation", text), ("Invalid replacement history", text),
                               ("Invalid sync signature", text), ("Collection boundary conflicts with pin", text), ("Invalid base chunk", text),
                               ("Bootstrap did not reach the advertised roster", text), ("Unauthorized state writer", fallback), ("Roster does not extend pinned authority", fallback),
                               ("Invalid reset root", changed), ("Stale sync writer", changed),
                               ("The local or remote inputs need a new preview approval", changed),
                               ("Sync stopped pending reset", text), ("Conflicting sync history", text),
                               ("database or disk is full", "database or disk is full"), ("Relay request failed", "Relay request failed"),
                               ("Missing replacement rotation proofs", changed), ("Unknown roster revision", changed),
                               ("Missing verified manifest", fallback), ("Invalid saved sync state", fallback), ("Relay returned HTTP 404", "Relay returned HTTP 404"),
                               ("store failed: Restore the missing profile folder “Sync-1” in User Data, then click Retry.", "Restore the missing profile folder “Sync-1” in User Data, then click Resume Replacement."),
                               ("store failed: A new profile folder disappeared or is no longer empty. Retry will create fresh folders.", "A new profile folder disappeared or is no longer empty. Resume Replacement will create fresh folders."),
                               ("store failed: Could not create an empty profile. No space left on device.", "Could not create an empty profile. No space left on device.")] {
        let (path, platform, store, slot) = try statusParts()
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        store.recordPolls = true
        store.pollError = .Store(message: "Restored sync writer")
        sync.tick()
        try await waitUntil { model.status.restoredWriter != nil }
        store.reviewError = .Store(message: reason)
        #expect(throws: CoreError.self) { try sync.reviewReplacement() }
        try await waitUntil { model.status.error != nil }
        #expect(model.status.error == expected.replacingOccurrences(of: "Resume Replacement", with: "Review Replacement…"))
        #expect(!model.status.replacing)
        store.replacementError = .Store(message: reason)
        let old = try #require(model.status.restoredWriter?.device)
        let review = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
            candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
        #expect(throws: CoreError.self) { try sync.confirmReplacement(review) }
        try await waitUntil { model.status.replacing && model.status.error != nil }
        #expect(model.status.error == expected && model.status.replacing)
        #expect(model.status.canStartNewGroup == (expected == phrase || expected == changing))
        store.retired = true
        #expect(throws: CoreError.self) { try sync.resumeReplacement() }
        try await waitUntil { model.status.canRejoin }
        #expect(!model.status.replacing && model.status.restoredWriter == nil)
        #expect(model.status.canStartNewGroup)
    }
}

@Test(arguments: [(UInt64(1), UInt64(2), false, true), (1, 1, false, false), (1, 2, true, false)]) @MainActor
func replacingACopyFromBeforeAPhraseChangeAsksToCheckThePhrase(before: UInt64, after: UInt64, unseen: Bool, shown: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil }
    let old = try #require(model.status.restoredWriter?.device)
    store.epochs = (before, after)
    store.completeReplacement = true
    if unseen { store.rotation = .unseen(hash: Data([8])) }
    try sync.confirmReplacement(WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil)))
    store.pollError = nil
    sync.tick(force: true)
    try await waitUntil { model.status.restoredWriter == nil && model.status.membershipAvailable && model.status.rotation == store.rotation }
    #expect(model.status.phraseNotice == (shown ? "The recovery phrase changed after this backup was made. Check that you have the current phrase in Sync settings." : nil))
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    host.frame = NSRect(x: 0, y: 0, width: 700, height: 1200)
    host.layoutSubtreeIfNeeded()
    func marked(_ view: NSView) -> Bool {
        view.identifier?.rawValue == "sync-phrase-notice" || view.subviews.contains(where: marked)
    }
    #expect(marked(host) == shown)
}

@Test @MainActor
func confirmedReplacementFencesOrdinarySyncAcrossRestart() async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    first.tick()
    let snapshot = try #require(try slot.read(.group))
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: snapshot)
    let old = try syncCredentialDevice(bytes: saved.credentials)
    let fresh = try SyncDeviceAction.generate()
    let id = try syncCandidateCode(candidate: fresh.candidate())
    let new = Data(stride(from: 0, to: id.count, by: 2).map { UInt8(id.dropFirst($0).prefix(2), radix: 16)! })
    let approved = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: new,
        candidate: fresh.pairingCredential(), predecessor: Data(repeating: 3, count: 32),
        reset: SyncCopyReset(revision: 3, edits: 1, pinPresent: false)))
    #expect(approved.reset?.edits == 1 && approved.reset?.pinPresent == false)
    #expect(approved.reason == "This copy of your data is too old to catch up with the sync group.")
    var requests = 0
    platform.onRequest = { requests += 1 }
    slot.interruptSave = true
    #expect(throws: CoreError.self) { try first.confirmReplacement(approved) }
    #expect(requests == 0)
    slot.interruptSave = false
    #expect(throws: CoreError.self) { try first.confirmReplacement(approved) }
    #expect(requests > 0)
    let retained = try #require(try slot.read(.group))
    let resumed = make()
    let model = SyncSettingsModel(sync: resumed)
    model.attach()
    defer { model.detach() }
    store.pollError = nil
    resumed.tick()
    try await waitUntil { model.status.replacing }
    #expect(model.status.replacementDevice == new && model.status.restoredWriter?.device == old)
    #expect(model.status.replacementReason == approved.reason)
    let persisted = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: retained)
    #expect(persisted.backup != saved.backup && FileManager.default.fileExists(atPath: persisted.backup))
    resumed.tick(force: true)
    #expect(store.polls.count == 1)
    #expect(throws: CoreError.self) { try resumed.resumeReplacement() }
    let after = try slot.read(.group)
    #expect(after == retained)
    store.replacementError = .Sync(message: "Stale reset confirmation", kind: .reviewRequired)
    #expect(throws: CoreError.self) { try resumed.resumeReplacement() }
    let stale = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    #expect(stale.replacement?.newDevice == approved.newDevice && stale.credentials == saved.credentials)
    #expect(FileManager.default.fileExists(atPath: stale.backup))
}

@Test @MainActor
func recoveryPrecedesRejoinAndReplacement() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    store.retired = true
    store.pollError = .Sync(message: "Writer replaced", kind: .reviewRequired)
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(.review)]
    try slot.save(Data([2]), as: .rejoin)
    sync.tick(force: true)
    #expect(store.polls.isEmpty)
    try slot.remove(.replicaRecovery)
    sync.tick(force: true)
    try await waitUntil { model.status.resumingPairing }
    #expect(!model.status.canStartNewGroup)
    #expect(store.polls.isEmpty)
    try slot.remove(.rejoin)
    sync.tick(force: true)
    try await waitUntil { model.status.canRejoin }
    #expect(model.status.error == "Writer replaced")
    #expect(model.status.restoredWriter == nil && !model.status.replacing)
}

@Test @MainActor
func retiredGroupWhileReviewingMergeOffersCancellation() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    let initial = SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: "{}")
    store.recoverySteps = [.success(.needsApproval(initial: initial, notRemoved: []))]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.recoveryAction == .reviewMerge }
    try sync.resumePreview()
    try await waitUntil { model.status.recovery == .retired }
    #expect(model.status.canCancelRecovery && model.status.recoveryAction == nil)
}

@Test @MainActor
func retiredRecoveryOffersCancellationAfterRestart() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(.retired), .success(.retired)]
    for _ in 0..<2 {
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.rootMode = .recovery
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.recovery == .retired }
        #expect(model.status.operationMessage == "This sync group has been retired. Click Cancel Recovery so you can start a new sync group without losing your edits on this Mac.")
        #expect(model.status.canCancelRecovery && model.status.recoveryAction == nil)
        #expect(model.rootMode == nil && !model.status.offerNewPhrase)
    }
}

@Test @MainActor
func recoveryRefusalAndReviewSurviveRestart() async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    platform.recoverySlot = slot
    let original = try slot.read()
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recordPolls = true
    store.recoverySteps = [.success(.pending), .failure(.Sync(message: "507", kind: .relayLimit(retryAfter: 300))), .success(.review)]
    let first = make()
    first.tick()
    first.tick()
    let second = make()
    let model = SyncSettingsModel(sync: second)
    model.attach()
    defer { model.detach() }
    second.tick()
    second.tick(now: .now + .seconds(3600))
    try await waitUntil { model.status.rotationLimit != nil }
    #expect(store.recoveryCalls == 2 && store.polls.isEmpty)
    #expect(throws: CoreError.self) { try second.reviewRotation(lost: []) }
    try second.resumeRecovery()
    try await waitUntil { model.status.recovery == .review }
    #expect(model.status.rotationLimit == nil)
    #expect(model.status.recoveryAction == .reviewDevices)
    #expect(model.status.canCancelRecovery)
    try await second.cancelRecovery()
    try await waitUntil { model.status.recovery == .cancelled }
    #expect(try slot.read() == original)
    #expect(try slot.recoveryRead() == nil)
    #expect(store.polls.isEmpty && store.steps.isEmpty)
}

@Test @MainActor
func recoveryShowsMacNotRemovedUntilOK() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    let devices = [Data(repeating: 0xab, count: 32)]
    let initial = SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: "{}")
    store.recoverySteps = [.success(.needsApproval(initial: initial, notRemoved: devices)), .success(.installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    sync.tick()
    try await waitUntil { model.status.recoveryAction == .reviewMerge }
    let message = "Mac ababababab was not removed. In Devices, click Remove…"
    #expect(model.status.notRemovedMessage == "Mac ababababab was not removed. When recovery finishes, you can remove it in Devices.")
    #expect(model.status.removal == nil)
    store.notRemoved = devices
    store.removedDuringRecovery = true
    try sync.resumeRecovery()
    try await waitUntil { model.status.recovery == .installed && model.status.notRemovedMessage == message }
    #expect(model.status.phraseNotice == nil)
    #expect(model.status.rotation == .idle)
    model.detach()
    let reopened = SyncSettingsModel(sync: WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}))
    reopened.attach()
    defer { reopened.detach() }
    try await waitUntil { reopened.status.notRemovedMessage == message }
    reopened.run { try $0.dismissNotRemoved(devices) }
    try await waitUntil { reopened.status.notRemovedMessage == nil && !reopened.busy }
    #expect(store.notRemoved.isEmpty)
}

@Test @MainActor
func confirmedRecoveryBlocksCancellation() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.cancellable = false
    store.recoverySteps = [.success(.review), .success(.installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.recovery == .review }
    #expect(!model.status.canCancelRecovery)
    #expect(!model.status.canStartNewGroup)
    await #expect(throws: CoreError.self) { try await sync.cancelRecovery() }
    try sync.resumeRecovery()
    try await waitUntil { model.status.recovery == .installed }
}

@Test(arguments: ["remove", "phrase", "poll", "activePoll"]) @MainActor
func groupConflictAppearsOnceAndDoesNotReplacePollErrors(place: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.attach()
    defer { model.detach() }
    let raw = "Relay returned HTTP 409"
    let wait = "Another change to the sync group is still in progress. Your edits stay on this Mac. Try again in a few minutes. It can take up to 30 minutes."
    if place == "poll" || place == "activePoll" {
        if place == "activePoll" {
            sync.tick()
            try await waitUntil { model.status.active && model.status.membershipAvailable }
        }
        store.pollError = .Store(message: raw)
        sync.tick(force: true)
        try await waitUntil { model.status.error == raw }
        #expect(model.error == nil)
        #expect(syncErrorText(model.status) == "Sync server returned HTTP 409")
        #expect(SyncSettingsPane.statusMessage(raw, groupChange: model.status.changingGroup) == "Sync server returned HTTP 409")
        #expect(!announced.contains(wait))
        return
    }
    try sync.confirmRotation(sync.reviewRotation(lost: place == "remove" ? [Data([3])] : []), keep: [])
    store.rotationError = .Store(message: raw)
    model.run { try $0.runRotation() }
    try await waitUntil { !model.busy && model.status.error == raw && model.error != nil }
    #expect(model.error == model.status.error)
    #expect(SyncSettingsPane.statusMessage(raw, groupChange: model.status.changingGroup) == wait)
    #expect(announced.filter { $0 == wait } == [wait])
}

@Test(arguments: ["Finish the pending recovery first", "Relay returned HTTP 409"]) @MainActor
func pendingRecoveryErrorWithoutJoinedNoticeIsPresented(message: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.rootMode = .recovery
    model.run { _ -> Void in throw CoreError.Store(message: message) }
    try await waitUntil { !model.busy }
    let wait = "Another change to the sync group is still in progress. Your edits stay on this Mac. Try again in a few minutes. It can take up to 30 minutes."
    #expect(model.error == message)
    try await waitUntil { announced == [wait] }
    #expect(model.operationMessage(message) == wait)
    announced.removeAll()
    model.run { _ -> Void in throw CoreError.Sync(message: message, kind: .groupBusy(retryAfter: 120)) }
    try await waitUntil { !model.busy }
    let shown = try #require(model.error)
    #expect(shown.hasPrefix("Another change to the sync group is still in progress. Your edits stay on this Mac. Try again after "))
    try await waitUntil { announced == [shown] }
}

@Test @MainActor
func uncertainRecoveryStaysPendingUntilResumed() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.cancellable = false
    let message = "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."
    store.recoverySteps = [.failure(.Store(message: message)), .success(.installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == message }
    #expect(announced.contains(message))
    var locked = model.status
    locked.error = "Keychain locked"
    #expect(!locked.offerNewPhrase)
    locked.error = "Ararat can’t verify the old sync group. Your edits stay on this Mac. Resume recovery to check again. If this continues, ask your sync server operator whether the group was retired. For the Ararat sync server, open an issue at github.com/YosukeIida/ararat/issues."
    #expect(!locked.offerNewPhrase)
    #expect(syncErrorText(locked) == locked.error)
    locked.error = "This sync group has been retired. Ararat can’t match the saved recovery record to this plan. Your edits stay on this Mac. Keep a backup of this Mac and report the problem at github.com/YosukeIida/ararat/issues. Don’t include your recovery phrase."
    #expect(!locked.offerNewPhrase && syncErrorText(locked) == locked.error)
    model.rootMode = .newPhrase
    model.run { _ -> Void in throw CoreError.Store(message: "Wrong phrase") }
    try await waitUntil { model.error == "Wrong phrase" }
    #expect(model.rootMode == nil)
    #expect(try slot.recoveryRead() == Data([9]))
    #expect(model.status.offerNewPhrase && model.status.operationMessage == message)
    #expect(model.status.recovery == .pending && !model.status.canCancelRecovery)
    sync.tick()
    #expect(store.recoveryCalls == 1 && store.polls.isEmpty)
    try sync.resumeRecovery()
    try await waitUntil { model.status.recovery == .installed }
    #expect(model.status.error == nil && store.recoveryCalls == 2)
}

@Test @MainActor
func invalidSyncSignatureDoesNotOfferNewPhrase() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.cancellable = false
    store.unsent = 1
    let server = "Ararat couldn’t verify the sync data from the server. Your edits stay on this Mac. Ararat will try again later."
    var database: OpaquePointer?
    #expect(sqlite3_open(path, &database) == SQLITE_OK)
    #expect(sqlite3_exec(database, "INSERT OR REPLACE INTO sync_rotation VALUES(-1, X'000102')", nil, nil, nil) == SQLITE_OK)
    sqlite3_close(database)
    let group = try slot.read(.group)
    let plan = try slot.recoveryRead()
    let pin = try platform.pinRead()
    store.recoverySteps = [.failure(.Store(message: "Invalid sync signature"))]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error != nil }
    #expect(model.status.error == server)
    #expect(!model.status.offerNewPhrase)
    #expect(model.status.recovery == .pending && !model.status.canCancelRecovery)
    #expect(announced.contains(server) && !announced.contains("Invalid sync signature"))
    #expect(try slot.read(.group) == group)
    #expect(try slot.recoveryRead() == plan)
    #expect(try platform.pinRead() == pin)
    #expect(store.unsent == 1)
    #expect(try store.replicaPending().edits == 1)
    #expect(store.recoveryCalls == 1 && store.polls.isEmpty)
    #expect(WorkspaceSyncStatus.knownStatusMessage("Invalid sync signature") == server)
    #expect(SyncSettingsPane.statusMessage("Invalid sync signature") == server)
    var idle = WorkspaceSyncStatus()
    idle.error = "Invalid sync signature"
    #expect(!idle.offerNewPhrase)
    database = nil
    #expect(sqlite3_open(path, &database) == SQLITE_OK)
    var statement: OpaquePointer?
    #expect(sqlite3_prepare_v2(database, "SELECT data FROM sync_rotation WHERE slot=-1", -1, &statement, nil) == SQLITE_OK)
    #expect(sqlite3_step(statement) == SQLITE_ROW)
    let record = sqlite3_column_blob(statement, 0).map { Data(bytes: $0, count: Int(sqlite3_column_bytes(statement, 0))) }
    #expect(record == Data([0, 1, 2]))
    sqlite3_finalize(statement)
    sqlite3_close(database)
}

@Test @MainActor
func unreadableSyncRecordOffersNewPhrase() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.cancellable = false
    let message = "Ararat can’t read the unfinished recovery on this Mac. Enter your recovery phrase again to continue. Your edits stay on this Mac."
    store.recoverySteps = [.failure(.Store(message: "Unreadable sync record")), .success(.pending)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.offerNewPhrase }
    #expect(model.status.error == message)
    #expect(model.status.operationMessage == message)
    #expect(model.status.recovery == .pending && !model.status.canCancelRecovery)
    #expect(announced.contains(message) && !announced.contains("Unreadable sync record"))
    #expect(WorkspaceSyncStatus.knownStatusMessage("Unreadable sync record", recovery: true) == message)
    #expect(WorkspaceSyncStatus.knownStatusMessage("Unreadable sync record") == nil)
    var idle = WorkspaceSyncStatus()
    idle.error = "Unreadable sync record"
    #expect(!idle.offerNewPhrase)
}

@Test @MainActor
func recoveryCancellationWaitsOffMainThreadAndCanRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(.review)]
    store.stallCancellation = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.canCancelRecovery }
    await #expect(throws: CoreError.self) { try await sync.cancelRecovery() }
    try await waitUntil { model.status.error == "Relay unavailable" }
    #expect(try slot.recoveryRead() == Data([9]))
    #expect(model.status.canCancelRecovery)
    store.stallCancellation = false
    try await sync.cancelRecovery()
    try await waitUntil { model.status.recovery == .cancelled }
    #expect(try slot.recoveryRead() == nil)
}

@Test @MainActor
func recoveryRemovedAfterAdmissionOffersRejoin() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.removedDuringRecovery = true
    store.recoverySteps = [.success(.review)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.canRejoin }
    #expect(!model.status.recovery.blocksSync)
    #expect(try slot.recoveryRead() == nil)
}

private final class AdmittedRecovery: SyncReplicaRecoveryProtocol, @unchecked Sendable {
    var kept: [Data]?
    var lost: [Data]?
    var previewError: CoreError?
    var confirmationError: CoreError?
    var admitted = true
    var devices: [SyncDeviceStatus] = []
    func preview(backup: String, choices: String, lost: [Data], platform: SyncPlatform) throws -> SyncReplicaRecoveryReview {
        if let previewError { throw previewError }
        let initial = SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: try "{\"choices\":\(SyncSettingsChoices().json())}")
        return SyncReplicaRecoveryReview(devices: devices, removals: lost + devices.filter { $0.joinedWithPhrase }.map(\.id), initial: initial)
    }
    func confirm(workspace: WorkspaceStore, approval: SyncInitialApproval, selection: SyncReplicaRecoverySelection,
                 platform: SyncPlatform) throws {
        kept = selection.keep
        lost = selection.lost
        if let confirmationError { throw confirmationError }
        if admitted { throw CoreError.Store(message: "Finish the pending recovery first") }
        try platform.recoverySave(expected: Data([9]), next: Data([10]))
    }
}

@Test @MainActor
func recoveryKeepsMarkedMac() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    store.retired = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    let action = AdmittedRecovery()
    let lost = Data([1]), marked = Data([2])
    action.devices = [lost, marked].map { SyncDeviceStatus(id: $0, revision: 1, own: false, joinedWithPhrase: $0 == marked) }
    _ = try sync.beginRecovery { action }
    _ = try sync.reviewRecovery(lost: [lost])
    try sync.reviewRecoveryMerge(keep: [marked])
    try await waitUntil { model.preview != nil }
    let selection = try #require(model.status.removal)
    #expect(selection.selection.keep == [marked])
    for name in ["Work", "Personal"] {
        var choices = SyncSettingsChoices()
        choices.profiles["shared"] = name
        model.refreshPreview(choices)
        try await waitUntil { !model.busy }
        #expect(model.status.removal == selection)
        let summary = SyncRemovalSummary(try #require(model.status.removal))
        #expect(summary.removal.removing(summary.keep) == [lost])
        #expect(summary.removal.related.filter(summary.keep.contains) == [marked])
    }
    action.previewError = .Store(message: "Offline")
    #expect(throws: CoreError.self) { try sync.refreshPreview(choices: "{}", answers: nil) }
    action.previewError = nil
    let shown = try #require(model.preview)
    var changed = selection.selection
    changed.keep = []
    for stale in [WorkspaceSyncStatus.Removal(selection: changed, devices: selection.devices),
                  WorkspaceSyncStatus.Removal(selection: selection.selection, devices: [lost])] {
        #expect(throws: CoreError.self) { try sync.approvePreview(shown, choices: "{}", removal: stale) }
        #expect(action.kept == nil)
    }
    action.confirmationError = .Store(message: "Stop after recording the selection")
    model.approvePreview(removal: selection)
    try await waitUntil { !model.busy }
    #expect(action.kept == [marked] && action.lost == [lost])
}

@Test(arguments: [false, true]) @MainActor
func recoveryRestartOnlyAfterUncertainResult(rotate: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.retired = true
    store.cancellable = false
    let message = "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."
    store.recoverySteps = [.success(.pending), .failure(.Store(message: message)), .success(.installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let action = AdmittedRecovery()
    sync.tick()
    #expect(throws: CoreError.self) { _ = try sync.beginRecovery { action } }
    sync.tick()
    try await waitUntil { model.status.error == message }
    #expect(throws: CoreError.self) {
        _ = try sync.beginRecovery { throw CoreError.Store(message: "Invalid English recovery phrase") }
    }
    _ = try sync.beginRecovery { action }
    sync.closePreview()
    #expect(model.status.recovery == .pending && model.status.error == message)
    #expect(try slot.recoveryRead() == Data([9]))
    _ = try sync.beginRecovery { action }
    let lost = rotate ? [Data(count: 32)] : []
    let review = try sync.reviewRecovery(lost: lost)
    try sync.reviewRecoveryMerge(keep: [])
    try await waitUntil { model.status.recoverySelection?.lost == lost }
    #expect(throws: CoreError.self) { try sync.approvePreview(review.initial, choices: "{}", removal: model.status.removal) }
    #expect(action.lost == lost)
    #expect(try slot.recoveryRead() == Data([9]))
    try sync.resumeRecovery()
    try await waitUntil { model.status.recovery == .installed }
}

@Test(arguments: [false, true]) @MainActor
func recoveryAfterUnlock(limited: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    let limit = SyncRotationLimit(retryAfter: 300)
    if limited { try slot.saveRecoveryLimit(limit) }
    platform.failRecoveryRead = true
    store.recoverySteps = [.success(.review)]
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == "Keychain is locked." }
    #expect(model.status.recovery.blocksSync && model.status.operationMessage == nil)
    #expect(model.status.recoveryAction == nil && !model.status.canCancelRecovery)
    platform.failRecoveryRead = false
    sync.tick()
    if limited {
        #expect(store.recoveryCalls == 0)
        try await waitUntil { model.status.rotationLimit == limit }
        #expect(model.status.error == nil)
        try sync.resumeRecovery()
    }
    #expect(store.recoveryCalls == 1 && store.polls.isEmpty)
    #expect(store.recoveryRetries == (limited ? 1 : 0))
    try await waitUntil { model.status.recovery == .review }
}

@Test @MainActor
func stoppedRotationAfterReadFailure() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    try sync.confirmRotation(sync.reviewRotation(lost: []), keep: [])
    platform.failRecoveryRead = true
    #expect(throws: CoreError.self) { try sync.runRotation() }
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    #expect(model.status.rotating && !model.status.advancingRotation && store.steps.isEmpty)
    platform.failRecoveryRead = false
    try sync.runRotation()
    try await waitUntil { model.status.rotation == .unseen(hash: Data([8])) }
    #expect(!model.status.advancingRotation && store.steps == [false])
}

@Test(arguments: [false, true]) @MainActor
func retiredReplacementOffersRejoin(resume: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    first.tick()
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    let old = try syncCredentialDevice(bytes: saved.credentials)
    let fresh = try SyncDeviceAction.generate()
    let approved = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: fresh.pairingCredential(), predecessor: Data(repeating: 3, count: 32), reset: nil))
    #expect(throws: CoreError.self) { try first.confirmReplacement(approved) }
    #expect(try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group))).replacement != nil)
    store.retiredByRemoval = true
    store.retired = !resume
    store.replacementError = .Sync(message: "Signed roster no longer admits this device", kind: .reviewRequired)
    let next = make()
    let model = SyncSettingsModel(sync: next)
    model.attach()
    defer { model.detach() }
    next.tick(force: true)
    if resume {
        store.retired = true
        #expect(throws: CoreError.self) { try next.resumeReplacement() }
    }
    next.tick(force: true)
    try await waitUntil { model.status.replacing || model.status.canRejoin }
    #expect(model.status.canRejoin)
    #expect(!model.status.replacing)
}

@MainActor
private func stoppedReplacement(_ store: StatusStore, _ make: () -> WorkspaceSync, _ slot: StatusSlot) throws -> WorkspaceSync.Replacement {
    let first = make()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    first.tick()
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    let old = try syncCredentialDevice(bytes: saved.credentials)
    let fresh = try SyncDeviceAction.generate()
    let approved = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: fresh.pairingCredential(), predecessor: Data(repeating: 3, count: 32), reset: nil))
    #expect(throws: CoreError.self) { try first.confirmReplacement(approved) }
    #expect(try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group))).replacement != nil)
    return approved
}

@Test(arguments: ["own", "other"]) @MainActor
func failedReplacementReviewChecksActiveSuccessor(successor: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let approved = try stoppedReplacement(store, make, slot)
    store.retired = true
    store.activeSuccessor = approved.newDevice
    let next = make()
    let model = SyncSettingsModel(sync: next)
    model.attach()
    defer { model.detach() }
    next.tick(force: true)
    store.replacementError = .Sync(message: "Review the edits on the replaced Mac again.", kind: .reviewRequired)
    #expect(throws: CoreError.self) { try next.resumeReplacement() }
    try await waitUntil { model.status.reviewReplacementAgain }
    if successor == "other" { store.activeSuccessor = Data(repeating: 9, count: 32) }
    #expect(throws: (any Error).self) { try next.reviewReplacement() }
    try await waitUntil { !model.status.reviewReplacementAgain }
    #expect(model.status.canRejoin == (successor == "other"))
}

@Test(arguments: ["own", "other", "successorReplaced"]) @MainActor
func replacementAfterRestart(outcome: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let approved = try stoppedReplacement(store, make, slot)
    store.retired = true
    store.activeSuccessor = outcome == "own" ? approved.newDevice : outcome == "other" ? Data(repeating: 8, count: 32) : nil
    let next = make()
    let model = SyncSettingsModel(sync: next)
    model.attach()
    defer { model.detach() }
    next.tick(force: true)
    try await waitUntil { model.status.replacing || model.status.canRejoin }
    guard outcome == "own" else {
        #expect(model.status.canRejoin && !model.status.replacing)
        return
    }
    #expect(model.status.replacing && !model.status.canRejoin)
    #expect(model.status.operationMessage == "Replacing this Mac in Devices…")
    store.replacementError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    #expect(throws: CoreError.self) { try next.resumeReplacement() }
    try await waitUntil { model.status.failureKind == .temporaryNetwork }
    #expect(model.status.replacing && !model.status.canRejoin)
    store.replacementError = nil
    store.completeReplacement = true
    try next.resumeReplacement()
    try await waitUntil { !model.status.replacing }
    #expect(!model.status.canRejoin && model.status.restoredWriter == nil)
}

@Test @MainActor
func unreadableRotationDoesNotAssumeAPhraseChange() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.rotation = .pending(lost: nil)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.membershipAvailable }
    #expect(model.status.rotationLost == nil)
    #expect(model.status.operationMessage == "Ararat can’t read which devices were selected. Resume to check the change.")
}

@Test(arguments: [true, false]) @MainActor
func pendingRotationAfterRestart(completed: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.rotation = .pending(lost: [])
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    if completed { store.beforePoll = { [weak store] in store?.rotation = .unseen(hash: Data([8])) } }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.membershipAvailable }
    #expect(model.status.rotation == store.rotation)
    if completed {
        #expect(model.status.operationMessage == "Save your new recovery phrase. Your previous phrase no longer works.")
        #expect(!model.status.canCancelRotation)
        #expect(try sync.showPhrase().notice == Data([8]))
    }
    let reads = store.rotationReads
    sync.tick(now: start + .seconds(600))
    #expect(store.polls.count == 2 && store.rotationReads == reads)
}

@Test(arguments: ["failed", "waiting"]) @MainActor
func pendingRotationUntilFirstCompletedSync(first: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.rotation = .pending(lost: [])
    if first == "failed" {
        store.pollError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    } else {
        store.progress = .wait(retryAtSeconds: 1030, relayNowSeconds: 1000)
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { first == "failed" ? model.status.failureKind == .temporaryNetwork : model.status.progress == "Waiting to send" }
    #expect(model.status.rotation == .pending(lost: []))
    store.pollError = nil
    store.progress = .current
    store.beforePoll = { [weak store] in store?.rotation = .unseen(hash: Data([8])) }
    sync.tick(force: true, now: start + .seconds(600))
    try await waitUntil { model.status.membershipAvailable }
    #expect(model.status.rotation == .unseen(hash: Data([8])))
    #expect(!model.status.canCancelRotation)
    #expect(model.status.operationMessage == "Save your new recovery phrase. Your previous phrase no longer works.")
}

@Test(arguments: [false, true]) @MainActor
func laterReplacementTextAfterRestart(removed: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let first = make()
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    first.tick()
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    let approved = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: try syncCredentialDevice(bytes: saved.credentials),
        newDevice: Data(repeating: 7, count: 32), candidate: try SyncDeviceAction.generate().pairingCredential(),
        predecessor: Data(repeating: 3, count: 32), reset: nil))
    #expect(throws: CoreError.self) { try first.confirmReplacement(approved) }
    store.retired = true
    store.retiredByRemoval = removed
    let next = make()
    let model = SyncSettingsModel(sync: next)
    model.attach()
    defer { model.detach() }
    next.tick(force: true)
    try await waitUntil { model.status.canRejoin }
    #expect(model.status.error == (removed ? "Signed roster no longer admits this device" : "Writer replaced"))
    #expect(!model.status.replacing)
    #expect(throws: CoreError.self) { try next.resumeReplacement() }
}

@Test(arguments: ["active", "restored", "removed"]) @MainActor
func installedPairingRejectsCancellationAndClearsInterruptedMarker(state: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let original = try #require(try slot.read(.group))
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: original)
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    store.recordPolls = true
    if state != "active" { try platform.removePins() }
    store.retired = state == "removed"
    if state == "restored" { store.pollError = .Store(message: "Restored sync writer") }
    #expect(throws: CoreError.self) { try make().cancelPairing() }
    #expect(!slot.contains(.pairing))
    let mark = WorkspaceSync.Cancellation.admitted(saved.credentials)
    try slot.save(JSONEncoder().encode(mark), as: .pairing)
    let sync = make()
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    #expect(!slot.contains(.pairing))
    #expect(try slot.read(.group) == original)
    sync.tick(now: .now + .seconds(6))
    try await waitUntil {
        switch state {
        case "removed": model.status.canRejoin
        case "restored": model.status.restoredWriter != nil
        default: model.status.active
        }
    }
    #expect(!model.status.resumingPairing && !model.status.setupAvailable)
    #expect(!slot.contains(.pairing) && slot.contains(.group))
}

@Test func relatedDevicesKeepTheirFullIDsAndOnlyIndirectDevicesCanStay() {
    let ids = (1...8).map { Data(repeating: UInt8($0), count: 32) }
    let long = String(repeating: "Office ", count: 100)
    let samePrefix = [ids[0], ids[0] + Data([2])]
    let labels = SyncDeviceList(samePrefix)
    #expect(Set(samePrefix.map(labels.name)).count == 2)
    let devices = SyncDeviceList(ids) { _ in long }
    #expect(Set(ids.map(devices.name)).count == 8)
    #expect(devices.name(ids[0]) == long + " · 01010101")
    #expect(SyncDeviceList.hex(ids[7]) == String(repeating: "08", count: 32))
    let removal = SyncRemoval(devices: devices, lost: [ids[0]], candidates: ids)
    #expect(removal.related == Array(ids.dropFirst()))
    #expect(removal.removing(Set(ids)) == [ids[0]])
    #expect(removal.removing([]) == ids)
    #expect(SyncRemoval(devices: devices, lost: ids, candidates: ids).related.isEmpty)
}

@Test func deviceConfirmationKeepsKeyboardActionsOutsideScrollingContent() throws {
    let mac = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let source = try String(contentsOf: mac.appendingPathComponent("Sources/AraratUI/SyncDeviceReview.swift"), encoding: .utf8)
    #expect(source.contains("Button(\"Cancel\", role: .cancel, action: cancel).keyboardShortcut(.defaultAction)"))
    #expect(source.contains(".onExitCommand(perform: cancel)"))
    #expect(source.contains("ScrollView {") && source.contains("}\n            HStack {\n                Spacer()\n                Button(\"Cancel\""))
}

@Test @MainActor
func recoveryCardWaitsForCancelAndOffersRetryAfterRestart() async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(.review), .failure(.Store(message: "Relay unavailable"))]
    store.stallCancellation = true
    func open() -> SyncSettingsModel {
        let model = SyncSettingsModel(sync: WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}))
        model.attach()
        model.sync.tick()
        return model
    }
    let first = open()
    try await waitUntil { first.status.recoveryAction == .reviewDevices }
    first.cancelRecovery()
    #expect(first.busy)
    first.cancelRecovery()
    try await waitUntil { !first.busy }
    #expect(first.error == "Relay unavailable" && first.status.canCancelRecovery)
    #expect(store.cancellationCalls == 1)
    first.detach()
    let second = open()
    defer { second.detach() }
    try await waitUntil { second.status.recoveryAction == .resume }
    #expect(second.status.canCancelRecovery)
    store.stallCancellation = false
    second.cancelRecovery()
    try await waitUntil { !second.busy && second.status.recovery == .cancelled }
    #expect(try slot.recoveryRead() == nil)
}

@Test(arguments: [SyncReplicaRecoveryStep.pending, .installed, .needsApproval(initial:
    SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: "{}"), notRemoved: [])]) @MainActor
func recoveryCommitWinsWhileCancelling(step: SyncReplicaRecoveryStep) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(.review), .success(.installed)]
    store.cancelStep = step
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.canCancelRecovery }
    model.cancelRecovery()
    try await waitUntil { !model.busy }
    if case .needsApproval = step {
        #expect(model.status.recoveryAction == .reviewMerge)
        #expect(model.status.notRemovedMessage == nil)
    } else {
        if step == .pending { sync.tick() }
        try await waitUntil { model.status.recovery == .installed }
    }
}

@Test @MainActor
func cancelledRecoveryWithNewerPinOffersReplacement() async throws {
    let (path, platform, store, slot) = try statusParts()
    let group = try #require(try slot.read(.group))
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
    let id = try syncCredentialDevice(bytes: saved.credentials)
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.moved = true
    store.newerWriter = id
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error?.contains("Cancel Recovery") == true }
    #expect(model.status.canCancelRecovery && model.status.restoredWriter == nil)
    try await sync.cancelRecovery()
    try await waitUntil { model.status.restoredWriter?.device == id }
    #expect(!model.status.replacing && model.status.recovery == .cancelled)
    #expect(try slot.read(.group) == group)
    #expect(try slot.recoveryRead() == nil)
}

@Test @MainActor
func recoveryKeepsPreviousDeviceAfterKeysReturn() async throws {
    let (path, platform, store, slot) = try statusParts()
    let group = try #require(try slot.read(.group))
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
    let id = try syncCredentialDevice(bytes: saved.credentials)
    platform.recoverySlot = slot
    try slot.remove(.group)
    try slot.recoverySave(expected: nil, next: Data([9]))
    try slot.save(group, as: .group)
    store.moved = true
    store.recoverySteps = [.success(.pending), .success(.installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    try sync.resumeRecovery()
    try sync.resumeRecovery()
    try await waitUntil { model.status.recovery == .installed }
    #expect(model.status.previousDevice == id)
}

@Test(arguments: ["wrong", "cancel", "joined", "removed", "new", "late", "abort"]) @MainActor
func newPhraseFromRecoveryCard(outcome: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.retired = true
    store.cancellable = outcome == "abort"
    let message = "Ararat couldn’t confirm whether this Mac joined. Resume recovery to check."
    store.recoverySteps = [.failure(.Store(message: message)), .success(outcome == "removed" ? .review : .installed)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announcements: [String] = []
    model.announceOperation = { message, _ in announcements.append(message) }
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.offerNewPhrase }
    model.rootMode = .newPhrase
    let action = AdmittedRecovery()
    let pending = "Finish the pending recovery first"
    if outcome == "abort" { action.confirmationError = .Store(message: message) }
    if outcome == "joined" { action.previewError = .Store(message: pending) }
    if outcome == "removed" {
        action.previewError = .Store(message: "Signed roster no longer admits this device")
        store.removedDuringRecovery = true
    }
    action.admitted = outcome != "new"
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    defer { withExtendedLifetime(host) {} }
    if outcome == "new" {
        let expected = "The sync server didn’t accept this recovery phrase. Your edits stay on this Mac. If the phrase was changed on another Mac, enter the new one. If the phrase is correct, check this Mac’s date and time, then try again."
        let normal = "The sync server could not verify this Mac. Your edits stay on this Mac. Try again in five minutes. If this continues, check Devices on another Mac."
        for pairing in [false, true] {
            #expect(SyncSettingsPane.statusMessage("Relay returned HTTP 401", pairing: pairing) == normal)
        }
        announcements.removeAll()
        model.run { sync in
            _ = try sync.beginRecovery { throw CoreError.Store(message: "Recovery phrase rejected") }
        }
        try await waitUntil { !model.busy }
        #expect(model.rootMode == .newPhrase)
        try await waitUntil { announcements == [expected] }
        #expect(model.status.operationMessage == message)
        host.frame = NSRect(x: 0, y: 0, width: 700, height: 1600)
        host.layoutSubtreeIfNeeded()
        func errors(_ view: NSView) -> [String] {
            if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == "sync-error" {
                return [marker.text ?? ""]
            }
            return view.subviews.flatMap(errors)
        }
        #expect(errors(host) == [expected])
        #expect(try slot.recoveryRead() == Data([9]))
    }
    model.run { sync in
        _ = try sync.beginRecovery {
            if outcome == "wrong" { throw CoreError.Store(message: "Invalid English recovery phrase") }
            return action
        }
    }
    try await waitUntil { !model.busy }
    if outcome == "removed" {
        #expect(model.status.canRejoin && model.status.error == "Signed roster no longer admits this device")
        #expect(try slot.recoveryRead() == nil)
        return
    }
    if outcome == "cancel" {
        model.reviewLater()
        model.rootMode = nil
        try await waitUntil { !model.busy }
    }
    if outcome == "new" || outcome == "late" || outcome == "abort" {
        model.run { try $0.reviewRecoveryMerge(keep: []) }
        try await waitUntil { !model.busy }
        try #require(model.preview != nil)
        model.rootMode = nil
        model.approvePreview()
        try await waitUntil { !model.busy }
    }
    #expect(model.rootMode == nil && model.preview == nil)
    #expect(model.error != pending && !announcements.contains(pending))
    if outcome == "abort" {
        #expect(model.status.operationMessage == message)
        #expect(model.status.offerNewPhrase && model.status.canCancelRecovery)
        #expect(!announcements.contains(WorkspaceSyncStatus.alreadyJoined))
        #expect(try slot.recoveryRead() == Data([9]))
        return
    }
    if outcome == "joined" || outcome == "late" {
        #expect(model.status.operationMessage == "This Mac has already joined the sync group. Resume recovery to finish setup.")
        #expect(!model.status.offerNewPhrase && !model.status.canCancelRecovery)
    }
    if outcome == "new" {
        try #require(try slot.recoveryRead() == Data([10]))
        sync.tick()
    } else {
        #expect(model.status.recoveryAction == .resume)
        #expect(try slot.recoveryRead() == Data([9]))
        if outcome == "wrong" || outcome == "cancel" { return }
        model.run { try $0.resumeRecovery() }
    }
    try await waitUntil { model.status.recovery == .installed }
}

@Test(arguments: ["cancelled", "installed"]) @MainActor
func recoveryFormAfterPreviousOperation(_ prior: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    try slot.recoverySave(expected: nil, next: Data([9]))
    store.recoverySteps = [.success(prior == "installed" ? .installed : .review)]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    if prior == "cancelled" { try await sync.cancelRecovery() }
    else { try slot.remove(.replicaRecovery) }
    try await waitUntil { model.status.recovery == .installed || model.status.recovery == .cancelled }
    store.retired = true
    model.rootMode = .recovery
    model.run { _ = try $0.beginRecovery { throw CoreError.Store(message: "Invalid English recovery phrase") } }
    try await waitUntil { !model.busy }
    #expect(model.error == "Invalid English recovery phrase" && model.rootMode == .recovery)
}

@Test(arguments: ["local", "roster", "head"]) @MainActor
func recoveryApprovalChecksDeviceListAndLocalChanges(change: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    store.retired = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    let action = AdmittedRecovery()
    _ = try sync.beginRecovery { action }
    try sync.reviewRecoveryMerge(keep: [])
    try await waitUntil { model.preview != nil }
    #expect(model.status.connectionStatus == "Review first sync")
    if change == "roster" {
        action.devices = [SyncDeviceStatus(id: Data([1]), revision: 1, own: false, joinedWithPhrase: false)]
        model.refreshPreview(SyncSettingsChoices())
    } else {
        if change == "head" { action.confirmationError = .Sync(message: "Review changed", kind: .joinChanged) }
        else { store.backupChanged = true }
        model.approvePreview()
    }
    try await waitUntil { !model.busy }
    #expect((action.lost == nil) == (change != "head"))
    if change == "roster" {
        #expect(model.preview == nil && model.status.recoverySelection == nil)
        #expect(model.status.connectionStatus == "Sync can’t continue on this Mac")
        #expect(model.error == "Devices changed. Review the list again before continuing.")
    } else {
        #expect(model.preview != nil)
        #expect(model.reviewNotice == "This Mac or the sync group changed during your review. Check the updated merge before you approve it.")
    }
}

@Test(arguments: [true, false]) @MainActor
func recoveryAndRotationAnnounceBackgroundErrorsOnce(recovery: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    platform.recoverySlot = slot
    store.recordPolls = true
    let offline = CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork)
    if recovery {
        try slot.recoverySave(expected: nil, next: Data([9]))
        store.recoverySteps = [.success(.pending), .failure(offline)]
    } else { store.rotation = .pending(lost: [Data([1])]) }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var said: [String] = []
    model.announceOperation = { message, _ in said.append(message) }
    model.attach()
    defer { model.detach() }
    sync.tick(force: true)
    if recovery { sync.tick(force: true) }
    else { store.rotationError = offline; try? sync.runRotation() }
    try await waitUntil { model.status.error == "Relay request failed" }
    await withCheckedContinuation { done in sync.perform({ _ in }) { _ in done.resume() } }
    #expect(said.filter { $0 == SyncSettingsPane.statusMessage("Relay request failed") }.count == 1)
}

@Test(arguments: ["The roster changed. Review the devices again.", "Rotation review does not match verified roster"]) @MainActor
func rosterChangeOnlyAppearsOnceDuringRemoval(reason: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var spoken: [String] = []
    model.announceOperation = { message, _ in spoken.append(message) }
    model.attach()
    defer { model.detach() }
    let fallback = WorkspaceSyncStatus.devicesChanged
    model.run { _ in throw CoreError.Store(message: reason) }
    try await waitUntil { !model.busy }
    #expect(model.error == reason)
    try await waitUntil { spoken == [fallback] }
    #expect(model.operationMessage(reason) == fallback)
    let lost = [Data([1])]
    let review = try sync.reviewRotation(lost: lost)
    store.prepareError = .Store(message: reason)
    spoken = []
    model.run { try $0.confirmRotation(review, keep: []) }
    try await waitUntil { !model.busy }
    let message = "Devices changed. Review the list again before continuing."
    #expect(model.status.operationMessage == message && spoken == [message])
    #expect(model.error == nil && syncErrorText(model.status) == nil)
    #expect(model.status.rotation == .review && model.status.rotationLost == lost)
    store.prepareError = nil
    let selected = try #require(model.status.rotationLost)
    let next = try sync.reviewRotation(lost: selected)
    #expect(next.lost == lost)
    model.run { try $0.confirmRotation(next, keep: []); try $0.runRotation() }
    try await waitUntil { !model.busy }
    #expect(model.error == nil && store.steps == [false])
}

@Test @MainActor
func rotationPreparationNetworkFailureLeavesTheRosterAlone() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let review = try sync.reviewRotation(lost: [])
    store.prepareError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    model.run { try $0.confirmRotation(review, keep: []) }
    try await waitUntil { !model.busy }
    #expect(model.error == "Relay request failed" && model.status.rotation == .idle)
}

@MainActor
final class PhraseAuthenticationFixture: RecoveryPhraseAuthentication {
    var available = true
    var availabilityError: Error?
    var replies: [@Sendable (Bool, Error?) -> Void] = []
    var invalidations = 0

    func availability() -> (available: Bool, error: Error?) { (available, availabilityError) }
    func authenticate(reply: @escaping @Sendable (Bool, Error?) -> Void) { replies.append(reply) }
    func invalidate() { invalidations += 1 }
}

@Test(arguments: [true, false]) @MainActor
func recoveryPhraseAuthenticationPreflightShowsReason(hasError: Bool) throws {
    let (path, platform, store, slot) = try statusParts()
    let context = PhraseAuthenticationFixture()
    context.available = false
    let reason = LAError(.notInteractive)
    if hasError { context.availabilityError = reason }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { context })
    model.revealPhrase()
    guard case .failed(let message) = model.phraseReveal else {
        Issue.record("Show Recovery Phrase did not explain why authentication is unavailable")
        return
    }
    #expect(message == (hasError ? reason.localizedDescription : "This Mac can’t authenticate you."))
    #expect(context.replies.isEmpty && !model.busy && model.error == nil)
    #expect(model.phrase == nil && store.phraseReads == 0)
}

@Test(arguments: [true, false]) @MainActor
func recoveryPhraseAuthenticationIgnoresLateSuccess(closePane: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.expectedPhraseNotice = nil
    let first = PhraseAuthenticationFixture()
    let second = PhraseAuthenticationFixture()
    var contexts = [first, second]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { contexts.removeFirst() })
    model.revealPhrase()
    model.revealPhrase()
    let reply = try #require(first.replies.first)
    try #require(first.replies.count == 1 && contexts.count == 1)
    guard case .authenticating = model.phraseReveal else {
        Issue.record("The pending request is missing its authentication status")
        return
    }
    #expect(model.busy && store.phraseReads == 0 && model.phrase == nil)
    if closePane { model.detach() }
    else { model.cancelPhraseAuthentication() }
    #expect(first.invalidations == 1 && !model.busy)

    model.revealPhrase()
    reply(true, nil)
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async {
            sync.perform({ _ in }) { _ in continuation.resume() }
        }
    }
    #expect(model.busy && model.phrase == nil && store.phraseReads == 0)
    let retry = try #require(second.replies.first)
    retry(true, nil)
    try await waitUntil { !model.busy }
    #expect(model.phrase?.words == "fixture" && store.phraseReads == 1)
}

@MainActor
private func phraseWindow(_ model: SyncSettingsModel) -> NSWindow {
    let window = SettingsWindow(contentRect: NSRect(x: -20000, y: -20000, width: 700, height: 900),
                                styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.animationBehavior = .none
    window.contentViewController = NSHostingController(rootView: SyncSettingsPane(model: model))
    window.orderFront(nil)
    window.contentView?.layoutSubtreeIfNeeded()
    return window
}

@Test(arguments: ["Relay request failed", "The initial group changed. Review the workspace again."]) @MainActor
func recoveryPhraseReadFailure(reason: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.expectedPhraseNotice = nil
    store.phraseError = .Store(message: reason)
    let context = PhraseAuthenticationFixture()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { context })
    var spoken: [String] = []
    model.announceOperation = { message, _ in spoken.append(message) }
    model.status.active = true
    model.revealPhrase()
    let reply = try #require(context.replies.first)
    reply(true, nil)
    try await waitUntil { !model.busy }
    let changed = reason != "Relay request failed"
    let expected = changed ? "The recovery phrase changed again. Sync this Mac before showing it."
        : "Can’t reach the sync server. Check your internet connection and try syncing again."
    #expect(spoken == [expected])
    #expect(model.phrase == nil && store.phraseReads == 1)
    guard case .loadFailed(let message, let syncRequired) = model.phraseReveal else {
        Issue.record("The read failure was missing from Devices")
        return
    }
    #expect(message == expected && syncRequired == changed)
    model.status.lastVerified = Date()
    guard case .idle = model.phraseReveal else { Issue.record("The failure survived a successful sync"); return }
}

@Test @MainActor
func recoveryPhraseWaitEndsWithTheOperation() async throws {
    let (path, platform, store, slot) = try statusParts()
    let context = PhraseAuthenticationFixture()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { context })
    let resume = DispatchSemaphore(value: 0)
    defer { resume.signal() }
    model.run { _ in _ = resume.wait(timeout: .now() + 5) }
    model.revealPhrase()
    let reply = try #require(context.replies.first)
    reply(true, nil)
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async { continuation.resume() }
    }
    guard case .waitingForOperation = model.phraseReveal else {
        Issue.record("The operation blocking the read was not explained")
        return
    }
    #expect(model.busy && store.phraseReads == 0)
    resume.signal()
    try await waitUntil { !model.busy }
    guard case .idle = model.phraseReveal else { Issue.record("Still asking the user to wait"); return }
}

@Test @MainActor
func recoveryPhraseAuthenticationEndsWhenDevicesDisappears() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.expectedPhraseNotice = nil
    store.recordPolls = true
    let context = PhraseAuthenticationFixture()
    let retry = PhraseAuthenticationFixture()
    var contexts = [context, retry]
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { contexts.removeFirst() })
    let window = phraseWindow(model)
    defer { window.close(); model.detach() }
    model.attach()
    sync.tick()
    try await waitUntil { model.status.membershipAvailable }
    window.contentView?.layoutSubtreeIfNeeded()
    model.revealPhrase()
    let reply = try #require(context.replies.first)
    model.status.rotating = true
    try await waitUntil { !model.busy }
    #expect(!model.busy && context.invalidations == 1)
    reply(true, nil)
    await withCheckedContinuation { continuation in
        DispatchQueue.main.async {
            sync.perform({ _ in }) { _ in continuation.resume() }
        }
    }
    #expect(model.phrase == nil && store.phraseReads == 0)
    model.status.rotating = false
    window.contentView?.layoutSubtreeIfNeeded()
    model.revealPhrase()
    let success = try #require(retry.replies.first)
    success(true, nil)
    try await waitUntil { window.attachedSheet != nil }
    model.status.active = false
    window.contentView?.layoutSubtreeIfNeeded()
    await Task.yield()
    #expect(model.phrase?.words == "fixture")
}

private final class PhraseCreationGroup: SyncGroupAction, @unchecked Sendable {
    override func replicaPreview(backup: String, choices: String, platform: SyncPlatform) throws -> SyncInitialPreview {
        let encoded = try SyncSettingsChoices().json()
        return SyncInitialPreview(approval: Data(count: 32), readiness: true, previewJson: "{\"choices\":\(encoded)}")
    }

    override func installReplica(workspace: WorkspaceStore, backup: String, approval: Data,
                                 choices: String, platform: SyncPlatform) throws {}

    override func deployment() -> SyncDeployment {
        SyncDeployment(origin: "https://relay.test", generation: Data(count: 16), operator: Data(count: 32))
    }
}

@Test(arguments: [true, false]) @MainActor
func recoveryPhraseAuthenticationCanRetryAfterCreation(closeWindow: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.expectedPhraseNotice = nil
    let data = try #require(try slot.read(.group))
    let original = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: data)
    let backup = URL(fileURLWithPath: path).deletingLastPathComponent().appendingPathComponent("before.sqlite").path
    try store.initialSyncBackup(path: backup)
    let saved = WorkspaceSync.SavedGroup(credentials: original.credentials, backup: backup, creator: true, replica: true)
    try slot.save(JSONEncoder().encode(saved), as: .group)
    let group = PhraseCreationGroup(noHandle: .init())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                             restoreGroup: { _, _ in group }, installed: {})
    let first = PhraseAuthenticationFixture()
    let second = PhraseAuthenticationFixture()
    var contexts = [first, second]
    let model = SyncSettingsModel(sync: sync, makePhraseAuthentication: { contexts.removeFirst() })
    let window = phraseWindow(model)
    defer { if window.isVisible { window.close() } }
    model.attach()
    defer { model.detach() }
    model.run({ try $0.preview(choices: "{}") })
    try await waitUntil { model.preview != nil && !model.busy }
    model.approvePreview()
    if closeWindow {
        window.close()
        try await waitUntil { model.preview == nil }
        #expect(first.replies.isEmpty && !model.busy && store.phraseReads == 0)
        return
    }
    try await waitUntil { first.replies.count == 1 && model.preview == nil }
    let failure = LAError(.authenticationFailed)
    let reply = try #require(first.replies.first)
    reply(false, failure)
    try await waitUntil { !model.busy }
    guard case .failed(let message) = model.phraseReveal else {
        Issue.record("The authentication failure after creation did not explain how it ended")
        return
    }
    #expect(message == failure.localizedDescription && model.error == nil)
    #expect(model.status.active && model.phrase == nil && store.phraseReads == 0)

    model.revealPhrase()
    let retry = try #require(second.replies.first)
    retry(true, nil)
    try await waitUntil { !model.busy }
    #expect(model.phrase?.words == "fixture" && store.phraseReads == 1)
}

@Test(arguments: ["done", "unchecked", "escape", "close", "quit", "changed"]) @MainActor
func phraseNoticeFollowsTheDisplayedHash(exit: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.rotation = .unseen(hash: Data([8]))
    let make = { WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}) }
    let sync = make()
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    model.phrase = try sync.showPhrase()
    #expect(store.rotation == .unseen(hash: Data([8])))
    switch exit {
    case "escape": model.phrase = nil
    case "close": model.detach()
    case "quit":
        let next = make()
        next.tick()
        #expect(try next.showPhrase().notice == Data([8]))
    case "changed":
        store.rotation = .unseen(hash: Data([7]))
        sync.tick(force: true)
        model.finishPhrase(saved: true)
    default: model.finishPhrase(saved: exit == "done")
    }
    try await waitUntil { !model.busy }
    let expected: SyncReplicaRotation = exit == "done" ? .idle : .unseen(hash: Data([exit == "changed" ? 7 : 8]))
    #expect(store.rotation == expected)
    if exit == "changed" { #expect(model.status.rotation == expected) }
}

@Test(.enabled(if: ProcessInfo.processInfo.environment["ARARAT_RECOVERY_FIXTURE"] != nil)) @MainActor
func cancelRecoveryWithChangedPhrase() async throws {
    struct Fixture: Decodable {
        let path, phrase, origin: String
        let plan, `operator`: [UInt8]
        let now: UInt64
    }
    let raw = try #require(ProcessInfo.processInfo.environment["ARARAT_RECOVERY_FIXTURE"])
    let f = try JSONDecoder().decode(Fixture.self, from: Data(raw.utf8))
    let deployment = SyncDeployment(origin: f.origin, generation: Data(repeating: 43, count: 16), operator: Data(f.operator))
    let slot = StatusSlot([:])
    try slot.recoverySave(expected: nil, next: Data(f.plan))
    var saved: Data?
    for cancel in [true, false] {
        let platform = MemorySlot(f.path)
        platform.recoverySlot = slot
        let transport = SyncPlatformAdapter(path: f.path)
        platform.relay = { request in
            var q = request
            try #require(URL(string: q.url)?.host == "127.0.0.1")
            q.headers["X-Test-Clock"] = String(f.now)
            return try transport.request(request: q)
        }
        let store = try WorkspaceStore.openPinnedBrowser(path: f.path, enableInitialShortcut: false, platform: platform)
        let sync = WorkspaceSync(store: store, path: f.path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.error != nil }
        try #require(model.status.canCancelRecovery)
        if cancel {
            model.cancelRecovery()
            try await waitUntil { !model.busy }
        }
        try #require(model.status.canCancelRecovery && model.status.offerNewPhrase)
        if cancel { saved = try #require(try slot.recoveryRead()) }
        #expect(try slot.recoveryRead() == saved)
        model.rootMode = .newPhrase
        model.run { _ = try $0.beginRecovery(phrase: "wrong", deployment: deployment) }
        try await waitUntil { !model.busy }
        #expect(model.rootMode == nil && model.status.offerNewPhrase)
        #expect(try slot.recoveryRead() == saved)
        if cancel { continue }
        model.rootMode = .newPhrase
        model.run { _ = try $0.beginRecovery(phrase: f.phrase, deployment: deployment) }
        try await waitUntil { !model.busy }
        try #require(model.rootMode == .newPhrase)
        model.reviewLater()
        model.rootMode = nil
        try await waitUntil { !model.busy }
        #expect(model.status.offerNewPhrase)
        #expect(try slot.recoveryRead() == saved)
    }
}

@Test(arguments: ["absent", "group", "rejoin", "pins", "locked", "denied", "damaged", "lockAfter", "pinAfter", "groupAfter"])
@MainActor func movedKeysMustBeAbsent(_ state: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let original = try #require(try slot.read(.group))
    let pin = try #require(try platform.pinRead())
    if state != "pins" { try platform.removePins() }
    if state != "group" { try slot.remove(.group) }
    let locked = CoreError.Store(message: "Could not read sync credentials (-25308).")
    switch state {
    case "locked": slot.readFailure = locked
    case "denied": slot.readFailure = .Store(message: "Could not read sync credentials (-34018).")
    case "damaged": try slot.save(Data([1]))
    case "rejoin": try slot.save(Data([1]), as: .rejoin)
    default: break
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error != nil || model.status.active || model.status.setupAvailable || model.status.damage != nil }
    #expect(model.status.damage == (state == "pins" ? .membership : nil))
    let offered = state == "absent" || state.hasSuffix("After")
    #expect(model.status.canRejoin == offered)
    #expect(model.status.canStartNewGroup == offered)
    #expect((model.status.error == WorkspaceSyncStatus.keysMissing) == offered)
    #expect(model.status.movedNotice == nil)
    switch state {
    case "absent":
        let host = NSHostingView(rootView: SyncSettingsPane(model: model))
        host.frame = NSRect(x: 0, y: 0, width: 700, height: 1400)
        host.layoutSubtreeIfNeeded()
        func shown(_ id: String, in view: NSView) -> String? {
            if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == id { return marker.text }
            return view.subviews.compactMap { shown(id, in: $0) }.first
        }
        #expect(shown("sync-error", in: host) == WorkspaceSyncStatus.keysMissing)
        #expect(shown("sync-join", in: host) != nil && shown("sync-phrase", in: host) != nil)
        #expect(shown("sync-create", in: host) == nil)
        #expect(shown("sync-new-group", in: host) == SyncSettingsPane.newGroupConfirmation)
        #expect(shown("sync-group-id", in: host) == WorkspaceSync.base64url(Data(repeating: 42, count: 16)))
    case "lockAfter": slot.readFailure = locked
    case "pinAfter": try platform.pinAdvance(expected: nil, next: pin)
    case "groupAfter": try slot.save(original)
    default: break
    }
    var started = false
    #expect(throws: CoreError.self) {
        try sync.beginRecovery { started = true; throw CoreError.Store(message: "Interrupted") }
    }
    #expect(started == (state == "absent"))
    if state != "absent" {
        let deployment = SyncDeployment(origin: "http://127.0.0.1:1", generation: Data(count: 16), operator: Data(count: 32))
        #expect(throws: CoreError.self) {
            try sync.joinPair(link: syncPairingLink(deployment: deployment, rendezvous: Data(count: 16)), code: "00000000")
        }
    }
    #expect(model.status.movedNotice == nil)
}

@Test @MainActor func movedNoticeFollowsVerifiedDevices() {
    var status = WorkspaceSyncStatus()
    let id = Data(repeating: 171, count: 32)
    let device = SyncDeviceStatus(id: id, revision: 2, own: false, joinedWithPhrase: false)
    status.previousDevice = id
    #expect(status.movedNotice == nil)
    status.devices = [device]
    #expect(status.movedNotice == "If you no longer use your previous Mac (ababababab), remove it under Devices.")
    status.devices = []
    status.devices = [device]
    #expect(status.movedNotice == nil)
    #expect(SyncSettingsPane.statusMessage("Sync group is full") == "This group already has 8 Macs. Remove one under Devices, then create a new invitation.")
    #expect(SyncSettingsPane.statusMessage("Recovery needs a free slot or an explicit removal") == "This group already has 8 Macs. Select a Mac you no longer use, then continue.")
    let expired = "The pairing invitation expired."
    #expect(SyncSettingsPane.statusMessage(expired, pairing: true) == "The invitation expired. Create a new one on a Mac that already syncs, then try again.")
    #expect(SyncSettingsPane.statusMessage("Pairing invitation expired") == "The invitation expired. Create a new one on a Mac that already syncs, then try again.")
}

@Test func approvedPairingWaitsOnlyWhileTheInvitationCanStillWork() {
    var status = WorkspaceSyncStatus()
    status.resumingPairing = true
    status.error = "Relay request failed"
    #expect(status.canRetry && status.pairingWaitMessage == nil)
    status.error = nil
    #expect(!status.canRetry)
    #expect(status.pairingWaitMessage == "Waiting for your other Mac to finish pairing.")
    status.error = WorkspaceSyncStatus.invitationUnavailable
    #expect(!status.canRetry && status.pairingWaitMessage == nil)
    #expect(status.error == "This invitation is no longer valid. Click Cancel Pairing, then create a new invitation on your other Mac.")
    status.error = nil
    status.setupAvailable = true
    #expect(status.pairingWaitMessage == nil)
}

@Test @MainActor
func groupConflictDuringReplacementOrInvitationAsksToWait() async throws {
    let (path, platform, store, slot) = try statusParts()
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    var announced: [String] = []
    model.announceOperation = { message, _ in announced.append(message) }
    model.attach()
    defer { model.detach() }
    store.recordPolls = true
    let raw = "Relay returned HTTP 409"
    let wait = SyncRotationLimit(retryAfter: nil).groupBusyMessage
    sync.tick()
    try await waitUntil { model.status.active && model.status.membershipAvailable }
    model.run { _ -> Void in throw CoreError.Store(message: raw) }
    try await waitUntil { model.error != nil }
    #expect(model.operationMessage(raw) == wait)
    try await waitUntil { announced.filter { $0 == wait }.count == 1 }
    announced.removeAll()
    store.pollError = .Store(message: "Restored sync writer")
    sync.tick(force: true)
    try await waitUntil { model.status.restoredWriter != nil }
    let old = try #require(model.status.restoredWriter?.device)
    let review = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: old, newDevice: Data(repeating: 7, count: 32),
        candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
    store.replacementError = .Store(message: raw)
    model.run { try $0.confirmReplacement(review) }
    try await waitUntil { !model.busy && model.status.error == raw && model.error != nil }
    #expect(model.status.replacing)
    #expect(SyncSettingsPane.statusMessage(raw, groupChange: model.status.changingGroup) == wait)
    try await waitUntil { announced.filter { $0 == wait }.count == 1 }
}

private final class FullSyncGroup: SyncGroupAction, @unchecked Sendable {
    let ids = (1...8).map { Data(repeating: UInt8($0), count: 32) }
    override func replicaDevices() throws -> [SyncDeviceStatus] {
        ids.map { SyncDeviceStatus(id: $0, revision: 1, own: $0 == ids.first, joinedWithPhrase: false) }
    }
    override func deployment() -> SyncDeployment {
        SyncDeployment(origin: "http://127.0.0.1:1", generation: Data(count: 16), operator: Data(count: 32))
    }
    override func epochNumber() -> UInt64 { 1 }
    override func createInvitation(platform: SyncPlatform) throws -> SyncPairingInvitation {
        Issue.record("A full group must not create an invitation")
        throw CoreError.Store(message: "Unexpected invitation")
    }
}

@Test @MainActor func fullGroupStopsBeforeCreatingAnInvitation() async throws {
    let (path, platform, store, slot) = try statusParts()
    let group = FullSyncGroup(noHandle: .init())
    store.recordPolls = true
    store.deviceIDs = group.ids
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot,
                             restoreGroup: { _, _ in group }, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.membershipAvailable && model.status.devices.count == 8 }
    model.run({ try $0.invite() }) { model.invite = $0; model.pairing = true }
    try await waitUntil { !model.busy }
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    host.frame = NSRect(x: 0, y: 0, width: 700, height: 1600)
    host.layoutSubtreeIfNeeded()
    func messages(_ view: NSView) -> [String] {
        if let marker = view as? SettingsMarkerView, ["sync-error", "sync-invitation-notice"].contains(marker.identifier?.rawValue ?? "") {
            return [marker.text ?? ""]
        }
        return view.subviews.flatMap(messages)
    }
    #expect(messages(host) == ["This group already has 8 Macs. Remove one under Devices, then create a new invitation."])
    #expect(model.invite == nil && !model.pairing)
    #expect(SyncSettingsPane.invitationMessage(model.status) == nil)
}

@Test(arguments: ["sync", "reset", "rotation", "recovery"], [400, 404]) @MainActor
func oldRelayStopsUntilRetry(operation: String, code: Int) async throws {
    let (path, platform, store, slot) = try statusParts()
    let group = try slot.read(.group)
    let pin = try platform.pinRead()
    store.recordPolls = true
    store.unsent = 1
    let raw = "Relay returned HTTP \(code)"
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    switch operation {
    case "recovery":
        platform.recoverySlot = slot
        try slot.recoverySave(expected: nil, next: Data([9]))
        store.recoverySteps = [code == 400 ? .success(.review) : .failure(.Store(message: raw)), .success(.installed)]
        sync.tick()
    case "rotation":
        try sync.confirmRotation(sync.reviewRotation(lost: []), keep: [])
        store.rotationError = .Store(message: raw)
        #expect(throws: CoreError.self) { try sync.runRotation() }
    case "reset":
        let review = SyncResetReview(reason: .clockConflict, edits: 1, generation: 7)
        store.progress = .review(review: review)
        sync.tick()
        try await waitUntil { model.status.resetReview == review }
        store.pollError = .Sync(message: raw, kind: .other)
        try sync.confirmReset(review)
    default:
        store.pollError = .Sync(message: raw, kind: .other)
        sync.tick()
    }
    let reviewAgain = operation == "recovery" && code == 400
    if reviewAgain {
        try await waitUntil { model.status.recovery == .review }
        #expect(model.status.operationMessage == "Review the sync group again. Enter your recovery phrase to check the device list.")
        #expect(model.status.recoveryAction == .reviewDevices)
    } else {
        try await waitUntil { model.status.error == raw }
        #expect(syncErrorText(model.status) == "Sync server returned HTTP \(code)")
    }
    let calls = store.polls.count + store.steps.count + store.recoveryCalls
    for minute in 1...10 { sync.tick(now: .now + .seconds(minute * 60)) }
    #expect(store.polls.count + store.steps.count + store.recoveryCalls == calls)
    #expect(try slot.read(.group) == group)
    #expect(try platform.pinRead() == pin)
    #expect(store.unsent == 1)
    switch operation {
    case "recovery":
        #expect(try slot.recoveryRead() == Data([9]))
        if reviewAgain { return }
        try sync.resumeRecovery()
        try await waitUntil { model.status.recovery == .installed }
    case "rotation":
        store.rotationError = nil
        try sync.runRotation()
        try await waitUntil { model.status.error == nil && store.steps.count == 2 }
    default:
        #expect(model.status.canRetry)
        store.pollError = nil
        store.sent = []
        sync.retry()
        try await waitUntil { model.status.membershipAvailable }
        #expect(store.sent == [1])
    }
}

@Test(arguments: ["refused", "focused", "failed", "closed"]) @MainActor
func recoveryPhraseStaysOnlyToCorrectIt(_ outcome: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let model = SyncSettingsModel(sync: WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {}))
    let window = SettingsWindow(contentRect: NSRect(x: -20000, y: -20000, width: 700, height: 900),
                                styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.contentViewController = NSHostingController(rootView: SyncSettingsPane(model: model))
    defer { window.contentViewController = nil }
    func field(_ view: NSView?) -> NSSecureTextField? {
        (view as? NSSecureTextField) ?? view?.subviews.lazy.compactMap { field($0) }.first
    }
    model.rootMode = .newPhrase
    try await waitUntil { field(window.contentView) != nil }
    let input = try #require(field(window.contentView))
    try #require(window.makeFirstResponder(input))
    let editor = try #require(input.currentEditor())
    editor.insertText("not a phrase")
    if outcome != "focused" {
        try #require(window.makeFirstResponder(nil))
        try #require(input.stringValue == "not a phrase")
    }
    var spoken: [String] = []
    var priorities: [NSAccessibilityPriorityLevel] = []
    var fieldEnabled: [Bool] = []
    model.announceOperation = { text, priority in
        spoken.append(text)
        priorities.append(priority)
        fieldEnabled.append(input.isEnabled)
    }
    let message = outcome == "failed" ? "Relay request failed" : "Recovery phrase rejected"
    model.run { _ in throw CoreError.Store(message: message) }
    try await waitUntil { !model.busy }
    try await waitUntil { !spoken.isEmpty }
    #expect(priorities == [.high])
    if outcome != "failed" { #expect(fieldEnabled == [true]) }
    #expect(spoken == [SyncSettingsPane.statusMessage(message)])
    #expect(!spoken.contains { $0.contains("not a phrase") })
    if outcome == "focused" {
        #expect(!(input.accessibilityValue() as? String ?? "").contains("not a phrase"))
        return
    }
    #expect(input.stringValue == "not a phrase")
    if outcome == "closed" { window.close() }
    if outcome == "failed" {
        try await waitUntil { field(window.contentView) == nil }
        model.rootMode = .recovery
    }
    let expected = outcome == "refused" ? "not a phrase" : ""
    try await waitUntil { field(window.contentView)?.stringValue == expected }
}

@Test @MainActor
func stoppedHistoryRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let original = "Sync stopped because the history conflicts with this Mac. Edits are saved here."
    store.pollError = .Sync(message: original, kind: .reviewRequired)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    sync.tick(now: start)
    try await waitUntil { model.status.error == original }
    #expect(model.status.canRetry)
    #expect(syncErrorText(model.status) == "Sync stopped because this Mac’s history doesn’t match the group. Your edits stay on this Mac. To sync again, remove this Mac under Devices on another Mac, then click Retry here.")
    for minute in 1...10 { sync.tick(edited: true, now: start + .seconds(60 * minute)) }
    #expect(store.polls.count == 1)
    model.run { $0.retry() }
    model.run { $0.retry() }
    try await waitUntil { !model.busy }
    #expect(store.polls.count == 2 && model.status.canRetry)
    #expect(model.status.error == original && !model.status.canRejoin)
    store.retired = true
    store.pollError = .Sync(message: "Signed roster no longer admits this device", kind: .reviewRequired)
    model.run { $0.retry() }
    try await waitUntil { !model.busy }
    #expect(model.status.canRejoin && !model.status.canRetry)
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    host.frame = NSRect(x: 0, y: 0, width: 700, height: 1400)
    host.layoutSubtreeIfNeeded()
    func shown(_ id: String, in view: NSView) -> String? {
        if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == id { return marker.text }
        return view.subviews.compactMap { shown(id, in: $0) }.first
    }
    #expect(shown("sync-join", in: host) != nil && shown("sync-phrase", in: host) != nil)
}

@Test @MainActor
func invalidProposedTransitionRetry() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: "Invalid proposed transition", kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == "Invalid proposed transition" && !model.status.receiving }
    let message = syncErrorText(model.status)
    try #require(model.status.canRetry && !model.status.rotating)
    try #require(!model.status.recovery.blocksSync && model.status.restoredWriter == nil)
    try #require(!model.busy && !model.status.receiving)
    store.pollError = nil
    model.run { $0.retry() }
    try await waitUntil { !model.busy && model.status.error == nil }
    #expect(store.polls.count == 2)
    #expect(message == "Ararat couldn’t prepare this Mac’s edits to send. Your edits stay on this Mac. Click Retry. If this continues, remove this Mac under Devices on another Mac, then pair it again.")
}

@Test(arguments: ["Reset verification failed", "Invalid reset root"]) @MainActor
func resetVerificationFailureMessage(_ reason: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: reason, kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == reason && !model.status.receiving }
    #expect(syncErrorText(model.status) == "Ararat couldn’t verify the sync data from the server. Your edits stay on this Mac. Ararat will try again later.")
    #expect(model.status.canRetryAutomatically)
    store.pollError = nil
    sync.tick(now: .now + .seconds(305))
    try await waitUntil { model.status.error == nil && model.status.membershipAvailable }
    #expect(store.polls.count == 2)
}

@Test @MainActor
func reimportExplainsWhySendingWaitsAndRetriesAutomatically() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: "Waiting for deletion collection", kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error != nil && !model.status.receiving }
    #expect(syncErrorText(model.status) == "The sync server still has a deletion record for an item you imported again. Your edits stay on this Mac. Ararat will retry automatically.")
    store.pollError = nil
    sync.tick(now: .now + .seconds(305))
    try await waitUntil { model.status.error == nil && model.status.membershipAvailable }
    #expect(store.polls.count == 2)
}

@Test @MainActor
func signedRosterDepartureFloorMessage() async throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    store.pollError = .Sync(message: "Invalid collection floor", kind: .other)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == "Invalid collection floor" }
    #expect(syncErrorText(model.status) == "This Mac can’t send edits because the sync server reported an older state. Your edits stay on this Mac. Ararat may be able to send them after 30 days. To sync sooner, set up another Mac with your recovery phrase and remove this Mac there.")
}

@Test(arguments: ["removed", "replaced", "fork", "copy", "off"]) @MainActor
func connectionHeadingAfterRelaunch(_ state: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let stopped = "Sync can’t continue on this Mac"
    let expected: String
    store.recordPolls = true
    switch state {
    case "off":
        store.turnOff()
        try platform.removePins()
        try slot.remove(.group)
        expected = "Sync is off"
    case "copy":
        store.pollError = .Store(message: "Restored sync writer")
        expected = WorkspaceSyncStatus.restored
    case "fork":
        store.pollError = .Sync(message: WorkspaceSyncStatus.historyConflict, kind: .reviewRequired)
        expected = stopped
    default:
        store.retiredByRemoval = state == "removed"
        store.beforePoll = { [weak store] in store?.retired = true }
        let message = state == "removed" ? "Signed roster no longer admits this device" : "Writer replaced"
        store.pollError = .Sync(message: message, kind: .reviewRequired)
        expected = stopped
    }
    for _ in 0..<2 {
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        sync.tick()
        try await waitUntil { model.status.canSetUp || model.status.restoredWriter != nil || model.status.error != nil }
        #expect(model.status.connectionStatus == expected)
        #expect(model.status.groupID == (state == "off" ? nil : Data(repeating: 42, count: 16)))
        #expect(model.status.canRetry == (state == "fork"))
        #expect(!model.status.retriesAutomatically)
        if state == "removed" || state == "replaced" {
            #expect(model.status.error == store.pollError?.storeReason)
            #expect(store.polls.count == 1)
        }
    }
}

@Test @MainActor
func archiveExpiryThroughTwoWindows() async throws {
    _ = NSApplication.shared
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    func settle() async {
        for _ in 0..<5 {
            await withCheckedContinuation { done in sync.perform({ _ in () }) { _ in done.resume() } }
        }
    }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    var db: OpaquePointer?
    #expect(sqlite3_open(path, &db) == SQLITE_OK)
    defer { sqlite3_close(db) }
    #expect(sqlite3_exec(db, "INSERT OR REPLACE INTO sync_removals VALUES(1,2)", nil, nil, nil) == SQLITE_OK)
    var snapshot = try store.createSpaceInProfile(windowId: "a", name: "One", spaceId: "one", directory: "Default")
    snapshot.archive = (0..<10).map { ArchiveEntry(id: String($0), title: "Tab", url: "https://example.com", lifecycleChangedAt: UInt64($0), tabCount: 1) }
    func makeWindow(_ id: String) -> (NSWindow, SidebarView) {
        let sidebar = SidebarView(snapshot: snapshot)
        sidebar.setArchiveSync(sync, windowID: id)
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 417, height: 620),
                              styleMask: [], backing: .buffered, defer: false)
        window.contentView = sidebar
        return (window, sidebar)
    }
    let (left, a) = makeWindow("a")
    let (right, b) = makeWindow("b")
    defer { left.contentView = nil; right.contentView = nil }
    a.setLibraryOpen(true)
    b.setLibraryOpen(true)
    await settle()
    let first = try #require(a.subviews.compactMap { $0 as? LibraryView }.first)
    let second = try #require(b.subviews.compactMap { $0 as? LibraryView }.first)
    #expect(first.expiryLabel.stringValue == "2 tabs archived more than a year ago were removed.")
    #expect(second.expiryLabel.isHidden)
    #expect(store.shownCounts == [2])
    #expect(store.expiryWindows == ["a", "b"])
    let remaining = try await withCheckedThrowingContinuation { done in
        sync.perform({ _ in try store.replicaArchiveExpiry(windowId: "a", nowMs: 0)?.removed }) { done.resume(with: $0) }
    }
    #expect(remaining == 0)
    guard store.shownCounts == [2] else { return }
    b.setLibraryOpen(false)
    let before = store.expiryWindows.count
    var clock: TimeInterval = 0
    first.expiryClock = { clock }
    for i in 0..<10 {
        clock = Double(i) * 1.625
        snapshot.archive.removeLast()
        a.update(snapshot: snapshot)
        b.update(snapshot: snapshot)
        #expect(first.refreshAt == clock + 2)
        #expect(second.refreshAt == nil)
    }
    #expect(store.expiryWindows.count == before)
    first.refreshTimer?.fire()
    await settle()
    print("Reads for 10 deletions: \(store.expiryWindows.count - before)")
    #expect(Array(store.expiryWindows.dropFirst(before)) == ["a"])
    #expect(first.filteredEntries.isEmpty)
    #expect(first.refreshAt == nil)
    store.stopRead = store.expiryWindows.count + 1
    defer { store.expiryGate.signal() }
    for i in 0..<13 {
        clock = 20 + Double(i) * 1.625
        NotificationCenter.default.post(name: .NSCalendarDayChanged, object: nil)
        #expect(first.refreshAt == min(clock + 2, 40))
    }
    first.refreshTimer?.fire()
    try await waitUntil { store.expiryWindows.count == before + 2 }
    for _ in 0..<3 {
        NotificationCenter.default.post(name: .NSSystemClockDidChange, object: nil)
        first.refreshTimer?.fire()
    }
    store.expiryGate.signal()
    await settle()
    #expect(Array(store.expiryWindows.dropFirst(before)) == ["a", "a", "a"])
    func receive() async {
        store.receiveArchiveChange()
        await withCheckedContinuation { done in sync.perform({ $0.tick(force: true) }) { _ in done.resume() } }
        await settle()
    }
    await receive()
    let pending = try #require(first.refreshTimer)
    a.setLibraryOpen(false)
    #expect(!pending.isValid)
    #expect(first.refreshAt == nil)
    let closed = store.expiryWindows
    await receive()
    NotificationCenter.default.post(name: .NSCalendarDayChanged, object: nil)
    snapshot.archive = [ArchiveEntry(id: "new", title: "New", url: "https://example.com", lifecycleChangedAt: 1, tabCount: 1)]
    a.update(snapshot: snapshot)
    await settle()
    #expect(first.refreshTimer == nil)
    #expect(store.expiryWindows == closed)
}

@Test @MainActor
func archiveExpirySwitchesProfileWithoutWaiting() async throws {
    _ = NSApplication.shared
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try store.registerRegularProfiles(directories: ["Default", "Profile 2"])
    _ = try store.createSpaceInProfile(windowId: "w", name: "One", spaceId: "one", directory: "Default")
    _ = try store.createSpaceInProfile(windowId: "w", name: "Two", spaceId: "two", directory: "Profile 2")
    let sidebar = SidebarView(snapshot: try store.showSpaceSelecting(windowId: "w", spaceId: "one"))
    sidebar.setArchiveSync(sync, windowID: "w")
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 417, height: 620),
                          styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.setLibraryOpen(true)
    let library = try #require(sidebar.subviews.compactMap { $0 as? LibraryView }.first)
    await withCheckedContinuation { done in sync.perform({ _ in () }) { _ in done.resume() } }
    #expect(store.expiryWindows == ["w"])
    library.displayExpiry(SyncArchiveExpiry(withinWeek: 1, otherProfiles: 2, nextWarningMs: nil, removed: 3), opening: true)
    #expect(library.expiryLabel.stringValue.contains("Restore a tab"))
    store.stopRead = 2
    defer { store.expiryGate.signal() }
    sidebar.update(snapshot: try store.showSpaceSelecting(windowId: "w", spaceId: "two"))
    #expect(library.expiryLabel.stringValue == "3 tabs archived more than a year ago were removed.")
    #expect(library.refreshAt == nil)
    try await waitUntil { store.expiryWindows.count == 2 }
    store.expiryGate.signal()
    await withCheckedContinuation { done in sync.perform({ _ in () }) { _ in done.resume() } }
    #expect(store.expiryWindows == ["w", "w"])
}

@Test func lostTabReasonsIdentifyExpiryAndAutomaticMatching() {
    let expiry = SyncRestoreNotice(first: 0, count: 1, title: "Notes", url: nil, reason: .localExpiry)
    #expect(expiry.heading == "Tab expired in Archive")
    #expect(expiry.message == "“Notes” expired in Archive on this Mac before your change was sent.")
    let reset = SyncRestoreNotice(first: 1, count: 1, title: "Trip", url: nil, reason: .automaticReset)
    #expect(reset.heading == "Tab lost during sync")
    #expect(reset.message == "“Trip” was lost during sync before this Mac could send your changes.")
}

@Test @MainActor
func retryWithoutTheRelayFillsTheOpenWindow() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let source = root.appendingPathComponent("source.sqlite").path
    do {
        let other = try WorkspaceStore.openPinnedBrowser(path: source, enableInitialShortcut: false, platform: MemorySlot(source))
        _ = try other.createSpaceInProfile(windowId: "other", name: "Received", spaceId: "received", directory: "Default")
    }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let platform = MemorySlot(path)
    defer { try? platform.removePins() }
    platform.failAfterAdvance = true
    #expect(throws: (any Error).self) { try WorkspaceStore.openReplicaFixture(path: path, platform: platform) }
    platform.failAfterAdvance = false
    try platform.removePins()
    try SyncPinsCheck.execute(path, """
        INSERT INTO sync_pair_anchor VALUES (zeroblob(16), X'\(fixtureDevice())', zeroblob(1));
        ATTACH '\(source)' AS source;
        CREATE TABLE received AS SELECT * FROM source.records;
        CREATE TRIGGER install AFTER UPDATE OF slot ON sync_replica
        BEGIN INSERT OR REPLACE INTO records SELECT * FROM received; END;
        """)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let session = WorkspaceSession()
    session.connectSync(store, path: path, platform: platform, slot: StatusSlot([.group: try fixtureGroup()]))
    let engine = try EngineAdapter(path: path, windowID: "w", card: NSView(), session: session)
    defer { engine.shutdown() }
    let sidebar = SidebarView(snapshot: store.snapshot(windowId: "w"))
    session.register(engine, window: "w")
    var shown: WorkspaceSnapshot?
    engine.onSnapshot = { shown = $0; sidebar.update(snapshot: $0) }
    engine.refresh()
    try await waitUntil { shown != nil }
    #expect(shown?.spaces.isEmpty == true)
    let model = SyncSettingsModel(sync: try #require(session.workspaceSync))
    model.attach()
    defer { model.detach() }
    session.workspaceSync?.perform({ $0.tick() }) { _ in }
    try await waitUntil { model.status.error == "The installation was interrupted. Click Retry to finish it." }
    session.workspaceSync?.perform({ $0.retry() }) { _ in }
    try await waitUntil { (try? store.pendingReplicaInstallation()) == .some(nil) }
    #expect(try SyncPinsCheck.query(path, "SELECT id FROM records WHERE kind='space'") == Data("received".utf8))
    try await waitUntil { shown?.spaces.map(\.id) == ["received"] }
}

private func fixtureDevice() throws -> String {
    let key = try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 45, count: 32)).publicKey.rawRepresentation
    return SHA256.hash(data: key).map { String(format: "%02x", $0) }.joined()
}

@MainActor private final class PageTab: NSObject {
    @objc let liveId: String
    @objc var itemId: String?
    @objc let view = NSView()
    @objc let isLoading = false
    @objc let crashed = false
    @objc let networkError = 0
    @objc let url = "about:blank"
    @objc let title = ""
    @objc let navigationCount: UInt = 0
    init(item: String, live: String) { itemId = item; liveId = live }
    @objc(captureSnapshot:) func capture(_ completion: @escaping (NSImage?) -> Void) { completion(nil) }
}

@MainActor private final class PageHost: NSObject {
    @objc weak var delegate: AnyObject?
    var defersOpens = false
    var pages: [PageTab] = []
    var pending: [(command: String, item: String)] = []
    var discarded: [String] = []
    var active: String?
    private let shown = NSWindow(contentRect: .zero, styleMask: [], backing: .buffered, defer: true)
    @objc func window() -> NSWindow { shown }
    @objc func isClosing() -> Bool { false }
    @objc func isClosingAll() -> Bool { false }
    @objc func hasBrowser() -> Bool { !pages.isEmpty }
    @objc func profileDirectory() -> String { "Default" }
    @objc(setProfileDirectory:) func setProfile(_ name: String) -> Bool { true }
    @objc func activeItemId() -> String? { active }
    @objc func tabs() -> [Any] { pages }
    @objc(setWorkspacePageHidden:) func setHidden(_ hidden: Bool) {}
    @objc(setWorkspaceRemote:) func setRemote(_ remote: Bool) {}
    @objc(setSplitFrames:frozen:) func setSplitFrames(_ frames: [String: NSValue], frozen: Bool) -> Bool { true }
    @objc(cancelPendingOpen:) func cancelPendingOpen(_ command: String) -> Bool {
        let count = pending.count
        pending.removeAll { $0.command == command }
        return pending.count != count
    }
    @objc(discardProfileTab:) func discard(_ live: String) {
        guard let page = pages.first(where: { $0.liveId == live }) else { return }
        pages.removeAll { $0 === page }
        discarded.append(live)
        if active == page.itemId { active = nil }
    }
    @objc(openURL:commandId:itemId:profile:external:untrusted:historyStamp:)
    func open(_ url: String, command: String, item: String, profile: String, external: Bool, untrusted: Bool, historyStamp: UInt64) -> Bool {
        if defersOpens { pending.append((command, item)); return true }
        pages.append(PageTab(item: item, live: command))
        active = item
        return true
    }
}

enum SelectedPage: CaseIterable { case restoreWaiting, restoreOpened, clickWaiting, clickOpened, loaded, anotherChosen }

@Test(arguments: SelectedPage.allCases) @MainActor
func syncLoadsTheTabThatReplacedTheSelectedOne(_ scene: SelectedPage) async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite").path
    let source = root.appendingPathComponent("source.sqlite").path
    let url = "https://page.test/"
    let old: String, other: String, new: String
    do {
        let before = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: MemorySlot(path))
        _ = try before.createSpaceInProfile(windowId: "w", name: "Home", spaceId: "home", directory: "Default")
        _ = try before.showSpaceSelecting(windowId: "w", spaceId: "home")
        other = try #require(before.createTab(windowId: "w", url: "https://other.test/").selectedId)
        old = try #require(before.createTab(windowId: "w", url: url).selectedId)
        try before.flush()
    }
    try SyncPinsCheck.execute(path, "VACUUM INTO '\(source)'")
    do {
        let remote = try WorkspaceStore.openPinnedBrowser(path: source, enableInitialShortcut: false, platform: MemorySlot(source))
        new = try #require(remote.createTab(windowId: "w", url: url).selectedId)
        _ = try remote.archiveItem(windowId: "w", id: old)
        _ = try remote.selectItem(windowId: "w", id: new)
        try remote.flush()
    }
    try SyncPinsCheck.execute(source, "DELETE FROM records WHERE id='\(old)'")
    let platform = MemorySlot(path)
    defer { try? platform.removePins() }
    platform.failAfterAdvance = true
    #expect(throws: (any Error).self) { try WorkspaceStore.openReplicaFixture(path: path, platform: platform) }
    platform.failAfterAdvance = false
    try platform.removePins()
    try SyncPinsCheck.execute(path, """
        INSERT INTO sync_pair_anchor VALUES (zeroblob(16), X'\(fixtureDevice())', zeroblob(1));
        ATTACH '\(source)' AS source;
        CREATE TABLE received AS SELECT * FROM source.records;
        CREATE TRIGGER install AFTER UPDATE OF slot ON sync_replica
        BEGIN DELETE FROM records; INSERT INTO records SELECT * FROM received; END;
        """)
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let session = WorkspaceSession()
    session.connectSync(store, path: path, platform: platform, slot: StatusSlot([.group: try fixtureGroup()]))
    let engine = try EngineAdapter(path: path, windowID: "w", card: NSView(), session: session)
    defer { engine.shutdown() }
    class_addProtocol(PageHost.self, objc_getProtocol("ARWindowHostAPI")!)
    class_addProtocol(PageTab.self, objc_getProtocol("ARTabAPI")!)
    let host = PageHost()
    let api = try #require(host as? any ARWindowHostAPI)
    engine.attach(api)
    var revision = 0
    func report(_ command: String?) async {
        let tabs: [[String: Any]] = host.pages.map {
            ["off_the_record": false, "profile": "Default", "live_id": $0.liveId, "item": $0.itemId as Any? ?? NSNull(),
             "opener": NSNull(), "url": NSNull(), "title": NSNull(), "navigated": false, "crashed": false]
        }
        let active = host.pages.first { $0.itemId == host.active }?.liveId
        engine.windowHost(api, didReceiveTransaction: ["off_the_record": false, "epoch": 1, "rev": revision,
            "cause": command.map { ["Command": $0] } as Any? ?? "Engine",
            "strips": [["window": "w", "tabs": tabs, "active": active as Any? ?? NSNull()]]])
        revision += 1
        await withCheckedContinuation { done in session.queue.async { DispatchQueue.main.async { done.resume() } } }
    }
    await report(nil)

    let chosen = scene == .anotherChosen ? other : old
    host.defersOpens = [.restoreWaiting, .clickWaiting, .anotherChosen].contains(scene)
    switch scene {
    case .restoreWaiting, .restoreOpened, .loaded: engine.restoreSelection()
    case .clickWaiting, .clickOpened: engine.select(id: old, url: url)
    case .anotherChosen: engine.select(id: other, url: "https://other.test/")
    }
    try await waitUntil { host.pending.map(\.item) == [chosen] || host.pages.map(\.itemId) == [chosen] }
    let first = try #require(host.pending.first?.command ?? host.pages.first?.liveId)
    if scene == .loaded { await report(first) }

    session.workspaceSync?.perform({ $0.tick() }) { _ in }
    session.workspaceSync?.perform({ $0.retry() }) { _ in }
    try await waitUntil { store.selectedItem(windowId: "w") == new }
    #expect(store.itemProfile(itemId: old) == nil)
    if scene == .anotherChosen {
        await withCheckedContinuation { done in session.workspaceSync?.perform({ _ in () }) { _ in done.resume() } }
        await withCheckedContinuation { done in session.queue.async { DispatchQueue.main.async { done.resume() } } }
        #expect(host.pending.map(\.command) == [first] && host.pages.isEmpty)
        return
    }
    if !host.defersOpens { try await waitUntil { host.discarded == [first] } }
    try await waitUntil { host.pending.map(\.item) == [new] || host.pages.map(\.itemId) == [new] }
    if let open = host.pending.first {
        #expect(engine.windowHost(api, shouldOpenCommand: open.command, itemId: new))
        host.pending = []
        host.pages = [PageTab(item: new, live: open.command)]
        host.active = new
    }
    await report(host.pages.first?.liveId)
    #expect(store.snapshot(windowId: "w").selectedId == new)
    #expect(host.active == new && host.pages.count == 1 && host.pending.isEmpty)
    #expect(!engine.hasPendingSelectionForCheck)
}

@Test @MainActor func newGroupNeedsConfirmationAndKeepsTheOldWorkspaceOnFailure() async throws {
    let (path, platform, store, slot) = try statusParts()
    try store.registerRegularProfiles(directories: ["Default"])
    _ = try store.createSpaceInProfile(windowId: "w", name: "Home", spaceId: "home", directory: "Default")
    try platform.removePins()
    try slot.remove(.group)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.canStartNewGroup }
    let message = SyncSettingsPane.newGroupConfirmation
    #expect(message.hasPrefix("If you have another Mac in the group or your recovery phrase"))
    #expect(message.contains("Review Replacement…") && message.contains("Match Sync Group…"))
    #expect(message.contains("can’t go back") && message.contains("unsent edits") && message.contains("Pair each other Mac again"))
    let before = store.snapshot(windowId: "w").spaces.map(\.id)
    let deployment = SyncDeployment(origin: "https://relay.example", generation: Data(repeating: 12, count: 16), operator: Data(count: 32))
    let snapshot = try store.createTab(windowId: "w", url: "data:text/html," + String(repeating: "x", count: 1_100_000))
    let tab = try #require(snapshot.selectedId)
    _ = try store.renameTab(windowId: "w", id: tab, title: "Large report")
    model.beginCreation(.restart)
    try await waitUntil { !model.busy }
    for title in ["Sync server origin", "Deployment generation", "Operator public key"] {
        #expect(markerText("sync-field-\(title)", model) == title)
    }
    #expect(model.oversized.first?.name.contains("Large report") == true)
    #expect(!model.canRequestApproval)
    _ = try store.setTabUrl(windowId: "w", id: tab, url: "https://report.test")
    model.beginCreation(.restart)
    try await waitUntil { !model.busy }
    #expect(model.oversized.isEmpty && model.canRequestApproval)
    model.createRequest(deployment)
    try await waitUntil { !model.busy }
    try #require(model.provision != nil)
    model.run { try $0.startNewGroup(proof: "") }
    try await waitUntil { !model.busy }
    #expect(model.error != nil && model.status.canStartNewGroup && model.rootMode == .restart)
    #expect(model.operationMessage("Relay returned HTTP 409").contains("operator must set up a new generation"))
    #expect(try platform.pinRead() == nil)
    #expect(!slot.contains(.group) && !slot.contains(.recoveryCandidate))
    #expect(store.snapshot(windowId: "w").spaces.map(\.id) == before)
    _ = try store.createSpaceInProfile(windowId: "w", name: "After failure", spaceId: "after", directory: "Default")
    #expect(store.snapshot(windowId: "w").spaces.contains { $0.id == "after" })
}

@Test(arguments: [false, true]) @MainActor
func newGroupResumesAfterCredentialWriteFailure(_ afterSave: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let previous = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: fixtureGroup())
    let creator = WorkspaceSync.SavedGroup(credentials: previous.credentials, backup: path, creator: true, replica: true)
    try slot.remove(.group)
    try slot.save(JSONEncoder().encode(creator), as: .recoveryCandidate)
    try slot.save(Data([1]), as: .replacement)
    slot.interruptSave = !afterSave
    slot.interruptRemoval = afterSave
    let interrupted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    interrupted.tick()
    #expect(slot.contains(.group) == afterSave)
    #expect(slot.contains(.recoveryCandidate))
    slot.interruptSave = false
    slot.interruptRemoval = false
    let restarted = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: restarted)
    model.attach()
    defer { model.detach() }
    restarted.tick()
    try await waitUntil { model.status.active }
    #expect(!model.status.canStartNewGroup && model.status.damage == nil)
    #expect(slot.contains(.group) && !slot.contains(.recoveryCandidate) && !slot.contains(.replacement))
}

@Test @MainActor func syncStartsAfterTheKeychainWasLockedAtLaunch() throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    platform.failRecoveryRead = true
    slot.readFailure = .Store(message: "Could not read sync credentials (-25308).")
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    #expect(store.polls.isEmpty)
    platform.failRecoveryRead = false
    slot.readFailure = nil
    for second in 1...3 { sync.tick(now: .now + .seconds(second * 60)) }
    #expect(!store.polls.isEmpty)
}

@Test @MainActor func aCopyThatCanMatchTheGroupCannotStartANewOne() async throws {
    let (path, platform, store, slot) = try statusParts()
    try platform.removePins()
    try slot.save(fixtureGroup(epoch: 2))
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil }
    let deployment = SyncDeployment(origin: "https://relay.test", generation: Data(repeating: 44, count: 16),
        operator: try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 45, count: 32)).publicKey.rawRepresentation)
    #expect(!model.status.canStartNewGroup)
    #expect(throws: CoreError.self) { try sync.prepareNewGroup(deployment: deployment) }
    store.reviewError = .Store(message: "Relay generation changed")
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.error?.contains("couldn’t verify") == true }
    #expect(!model.status.canStartNewGroup)
    store.reviewError = .Store(message: "Invalid prior content key")
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.error?.contains("before the recovery phrase changed") == true }
    #expect(model.status.canStartNewGroup)
    _ = try sync.prepareNewGroup(deployment: deployment)
    store.reviewError = nil
    store.newReset = SyncCopyReset(revision: 4, edits: 0, pinPresent: false)
    let review = try sync.reviewReplacement()
    #expect(review.reset != nil)
    try await waitUntil { !model.status.canStartNewGroup }
    #expect(throws: CoreError.self) { try sync.prepareNewGroup(deployment: deployment) }
    store.reviewError = .Store(message: "Relay generation changed")
    try serveRetirement(on: platform)
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    try await waitUntil { model.status.canStartNewGroup && model.status.canRejoin }
    _ = try sync.prepareNewGroup(deployment: deployment)
}

private func serveRetirement(on platform: MemorySlot) throws {
    let key = try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 45, count: 32))
    var statement = Data([0x85, 0x75]) + Data("ararat-sync/v1/retire".utf8)
    statement += Data([0x72]) + Data("https://relay.test".utf8)
    statement += Data([0x50]) + Data(repeating: 43, count: 16)
    statement += Data([0x50]) + Data(repeating: 42, count: 16) + Data([0xf6])
    let proof = Data([0x82]) + statement + Data([0x58, 0x40]) + (try key.signature(for: statement))
    platform.relay = { request in
        guard request.url.contains("/v1/retired/") else { throw CoreError.Store(message: "offline") }
        return SyncHttpResponse(retryAfter: nil, status: 200, body: proof)
    }
}

@Test(arguments: ["other", "corrupt", "undecodable"]) @MainActor
func syncStartsWithAnUnusedNewGroupInTheKeychain(_ kind: String) throws {
    let (path, platform, store, slot) = try statusParts()
    store.recordPolls = true
    let group = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: fixtureGroup())
    var keys = try #require(JSONSerialization.jsonObject(with: group.credentials) as? [String: Any])
    keys["signing"] = [Int](repeating: 9, count: 32)
    let credentials = kind == "corrupt" ? Data([1]) : try JSONSerialization.data(withJSONObject: keys)
    let unused = WorkspaceSync.SavedGroup(credentials: credentials, backup: "", creator: true, replica: true)
    try slot.save(kind == "undecodable" ? Data([1]) : JSONEncoder().encode(unused), as: .recoveryCandidate)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    #expect(!store.polls.isEmpty)
}

@Test(arguments: [false, true]) @MainActor func newGroupRetriesAfterOneFailedPinRead(_ hadKeys: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let previous = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: fixtureGroup())
    let creator = WorkspaceSync.SavedGroup(credentials: previous.credentials, backup: path, creator: true, replica: true)
    if hadKeys {
        var json = try #require(try JSONSerialization.jsonObject(with: previous.credentials) as? [String: Any])
        json["signing"] = [Int](repeating: 9, count: 32)
        let old = WorkspaceSync.SavedGroup(credentials: try JSONSerialization.data(withJSONObject: json), backup: "", creator: true, replica: true)
        try slot.save(JSONEncoder().encode(old))
    } else { try slot.remove(.group) }
    try slot.save(JSONEncoder().encode(creator), as: .recoveryCandidate)
    try slot.save(Data([1]), as: .replacement)
    store.failNextFinish = platform
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    for second in 1...3 { sync.tick(now: .now + .seconds(second * 60)) }
    try await waitUntil { model.status.damage != nil || model.status.active }
    #expect(model.status.damage == nil)
    #expect(slot.contains(.group) && !slot.contains(.recoveryCandidate))
    let installed = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    #expect(installed.credentials == creator.credentials)
}

@Test @MainActor func unlockingTheKeychainRestoresTheNewGroupOffer() async throws {
    let (path, platform, store, slot) = try statusParts()
    try platform.removePins()
    try slot.save(fixtureGroup(epoch: 2))
    store.recordPolls = true
    store.pollError = .Store(message: "Restored sync writer")
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.restoredWriter != nil }
    store.reviewError = .Store(message: "Invalid prior content key")
    #expect(throws: CoreError.self) { try sync.reviewReplacement() }
    let key = try Curve25519.Signing.PrivateKey(rawRepresentation: Data(repeating: 45, count: 32))
    let deployment = SyncDeployment(origin: "https://relay.test", generation: Data(repeating: 44, count: 16), operator: key.publicKey.rawRepresentation)
    let first = try sync.prepareNewGroup(deployment: deployment)
    let again = try sync.prepareNewGroup(deployment: deployment)
    #expect(first.command == again.command && first.number == again.number)
    let proof = try creationProof(first, key: key)
    #expect(throws: CoreError.self) { try sync.startNewGroup(proof: proof) }
    #expect(slot.contains(.recoveryCandidate))
    let locked = CoreError.Store(message: "Could not read sync credentials (-25308).")
    slot.readFailure = locked
    sync.tick(now: .now + .seconds(60))
    try await waitUntil { model.status.error == locked.storeMessage }
    slot.readFailure = nil
    for second in 2...4 { sync.tick(now: .now + .seconds(second * 60)) }
    try await waitUntil { model.status.error != locked.storeMessage }
    #expect(model.status.canStartNewGroup)
}

@Test(arguments: ["Relay returned HTTP 403", "Relay generation changed"]) @MainActor
func signedRetirementLetsAnExistingMemberPairAgain(_ refusal: String) async throws {
    let (path, platform, store, slot) = try statusParts()
    let old = try slot.read(.group)
    let pin = try platform.pinRead()
    store.recordPolls = true
    store.pollError = .Store(message: refusal)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error == refusal }
    #expect(!model.status.canRejoin && model.status.active)
    var requested = false
    platform.onRequest = { requested = true }
    var deployment = try syncCredentialDeployment(bytes: JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(old)).credentials)
    deployment.generation = Data(repeating: 44, count: 16)
    let link = try syncPairingLink(deployment: deployment, rendezvous: Data(count: 16))
    func tryPair() {
        #expect(throws: CoreError.self) {
            try sync.joinPair(link: link, code: "00000000")
        }
    }
    tryPair()
    #expect(!requested)
    try serveRetirement(on: platform)
    sync.tick(force: true, now: .now + .seconds(60))
    platform.relay = nil
    requested = false
    tryPair()
    #expect(requested)
    try await waitUntil { model.status.canRejoin }
    #expect(model.status.error?.contains("operator retired") == true)
    #expect(model.status.error?.contains("Pair with another Mac") == true)
    #expect(try slot.read(.group) == old)
    #expect(try platform.pinRead() == pin)
}

@Test @MainActor func interruptedRejoinWaitsForTheSignedRetirementBeforeReview() async throws {
    let (path, platform, store, slot) = try statusParts()
    let original = try #require(try slot.read(.group))
    var joining = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: original)
    var keys = try #require(JSONSerialization.jsonObject(with: joining.credentials) as? [String: Any])
    keys["signing"] = [Int](repeating: 9, count: 32)
    joining.credentials = try JSONSerialization.data(withJSONObject: keys)
    joining.backup = path + ".backup"
    try store.initialSyncBackup(path: joining.backup)
    try slot.save(JSONEncoder().encode(joining), as: .rejoin)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    try await waitUntil { model.status.error != nil }
    #expect(!model.status.setupAvailable && model.status.damage == nil)
    #expect(slot.contains(.rejoin))
    try serveRetirement(on: platform)
    sync.tick(force: true, now: .now + .seconds(600))
    try await waitUntil { model.status.setupAvailable && model.status.resumingPairing }
    #expect(model.status.error == nil)
    #expect(try slot.read(.group) == original)
    #expect(slot.contains(.rejoin))
}

private func joiningCredentials(_ slot: StatusSlot, store: StatusStore, path: String) throws -> Data {
    var joining = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read(.group)))
    var keys = try #require(JSONSerialization.jsonObject(with: joining.credentials) as? [String: Any])
    keys["signing"] = [Int](repeating: 9, count: 32)
    joining.credentials = try JSONSerialization.data(withJSONObject: keys)
    joining.backup = path + ".backup"
    try store.initialSyncBackup(path: joining.backup)
    return try JSONEncoder().encode(joining)
}

@Test(arguments: [false, true]) @MainActor
func anUnsignedRetirementNeitherRetiresNorDamagesThisMac(_ rejoining: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    let old = try slot.read(.group)
    let pin = try platform.pinRead()
    if rejoining { try slot.save(joiningCredentials(slot, store: store, path: path), as: .rejoin) }
    store.recordPolls = true
    store.pollError = .Store(message: "Relay returned HTTP 403")
    try serveRetirement(on: platform)
    let signed = try #require(platform.relay)
    var checks = 0
    platform.relay = { request in
        let reply = try signed(request)
        checks += 1
        var body = reply.body
        body[body.count - 1] ^= 1
        return SyncHttpResponse(retryAfter: nil, status: 200, body: body)
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    for second in 0..<60 { sync.tick(edited: true, now: .now + .seconds(second * 10)) }
    try await waitUntil { model.status.error != nil }
    #expect(!model.status.canRejoin && !model.status.canStartNewGroup && model.status.damage == nil)
    #expect(try slot.read(.group) == old)
    #expect(try platform.pinRead() == pin)
    #expect(slot.contains(.rejoin) == rejoining)
    if rejoining { #expect(checks > 0) } else { #expect(checks == 1) }
}

@Test(arguments: [false, true]) @MainActor
func interruptedRejoinWaitsBetweenRetirementChecks(_ missing: Bool) async throws {
    let (path, platform, store, slot) = try statusParts()
    try slot.save(joiningCredentials(slot, store: store, path: path), as: .rejoin)
    var checks = 0
    platform.relay = { request in
        guard request.url.contains("/v1/retired/") else { throw CoreError.Store(message: "offline") }
        checks += 1
        return SyncHttpResponse(retryAfter: nil, status: missing ? 404 : 200, body: Data([0x80]))
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let start = ContinuousClock.now + .seconds(600)
    for (second, expected) in [(0, 1), (5, 1), (10, 2), (15, 2), (20, 2), (25, 3), (45, 3), (55, 4)] {
        sync.tick(now: start + .seconds(second))
        #expect(checks == expected, "After \(second) seconds")
    }
}

@Test func aSlowRetirementCheckWaitsAfterTheFailureBeforeRetrying() async throws {
    let (path, platform, store, slot) = try await statusParts()
    try slot.save(joiningCredentials(slot, store: store, path: path), as: .rejoin)
    var checks = 0
    platform.relay = { request in
        guard request.url.contains("/v1/retired/") else { throw CoreError.Store(message: "offline") }
        checks += 1
        if checks == 1 { Thread.sleep(forTimeInterval: 10) }
        return SyncHttpResponse(retryAfter: nil, status: 404, body: Data())
    }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    sync.tick()
    let failed = ContinuousClock.now
    sync.tick(now: failed + .seconds(5))
    #expect(checks == 1)
    sync.tick(now: failed + .seconds(10))
    #expect(checks == 2)
}

@Test @MainActor func aRelaunchedMacCanCancelAnInterruptedRejoin() async throws {
    let (path, platform, store, slot) = try statusParts()
    let old = try slot.read(.group)
    try slot.save(joiningCredentials(slot, store: store, path: path), as: .rejoin)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    sync.tick()
    #expect { try sync.cancelPairing() } throws: { ($0 as? CoreError)?.storeMessage == "Relay request failed" }
    #expect(slot.contains(.rejoin))
    try serveRetirement(on: platform)
    try sync.cancelPairing()
    #expect(!slot.contains(.rejoin) && !slot.contains(.pairing))
    #expect(try slot.read(.group) == old)
    sync.tick(force: true, now: .now + .seconds(600))
    try await waitUntil { model.status.canRejoin }
    #expect(model.status.error?.contains("operator retired") == true, "\(model.status.error ?? "nil")")
}
