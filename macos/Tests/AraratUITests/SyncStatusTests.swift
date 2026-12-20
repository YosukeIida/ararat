import AppKit
import CryptoKit
import SwiftUI
import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

private final class StatusStore: WorkspaceStore, @unchecked Sendable {
    private let lock = NSLock()
    private var enabled = true
    var initial = false
    override func syncInitialLease() throws -> Data? {
        initial ? Data(repeating: 7, count: 16) : try super.syncInitialLease()
    }
    private var delay = false
    private var sample: SyncCheckProgress?
    func report(_ progress: SyncCheckProgress) { lock.withLock { sample = progress } }
    override func syncCheckProgress() -> SyncCheckProgress? {
        lock.withLock { sample } ?? super.syncCheckProgress()
    }
    let reading = DispatchSemaphore(value: 0)
    let finish = DispatchSemaphore(value: 0)

    func turnOff() { lock.withLock { enabled = false } }
    func delayRead() { lock.withLock { delay = true } }
    func resumeRead() {
        lock.withLock { delay = false }
        finish.signal()
    }
    override func syncActive() -> Bool { lock.withLock { enabled } && super.syncActive() }

    override func syncPending() throws -> SyncPending {
        let pending = try super.syncPending()
        if lock.withLock({ delay }) {
            reading.signal()
            _ = finish.wait(timeout: .now() + 4)
        }
        return pending
    }
}

private struct FixtureCredentials: SyncCredentialSlot {
    let store: StatusStore
    let data: Data
    var marker: SyncCredentialItem?

    init(store: StatusStore) throws {
        self.store = store
        let seed = Data(repeating: 45, count: 32)
        let key = try Curve25519.Signing.PrivateKey(rawRepresentation: seed).publicKey.rawRepresentation
        let content = [Int](repeating: 44, count: 32)
        let values: [String: Any] = [
            "origin": "https://relay.test", "group": [Int](repeating: 42, count: 16),
            "generation": [Int](repeating: 43, count: 16), "genesis": Array(key), "operator": Array(key),
            "signing": Array(seed), "sealing": content, "content": content, "recovery": content, "epoch": 1
        ]
        let credentials = try JSONSerialization.data(withJSONObject: values)
        data = try JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: credentials, backup: "", creator: false))
    }

    func contains(_ item: SyncCredentialItem) -> Bool { marker == item || item == .group && store.syncActive() }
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
    let fixture = try WorkspaceStore.openSyncPinsFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: try FixtureCredentials(store: store), installed: {})
    store.report(SyncCheckProgress(step: "short", checked: 1, target: 2, waiting: nil))
    let before = SyncSettingsModel(sync: sync)
    #expect(before.status.connectionStatus == "Checking…")
    var notices: [String] = []
    let observation = before.$status.sink { notices.append($0.connectionStatus) }
    defer { observation.cancel() }
    before.attach()
    sync.perform({ $0.retry() }) { _ in }
    let wait: @Sendable () -> Bool = { entered.wait(timeout: .now() + 2) == .success }
    let started = await Task.detached { wait() }.value
    try #require(started, "Transport did not start: \(before.status.error ?? "no error")")
    try await Task.sleep(for: .milliseconds(150))
    #expect(before.status.active)
    #expect(before.status.connectionStatus != "Receiving edits…")
    let during = SyncSettingsModel(sync: sync)
    during.attach()
    try await Task.sleep(for: .milliseconds(100))
    #expect(during.status.active)
    #expect(during.status.connectionStatus != "Sync is off")
    try await Task.sleep(for: .seconds(3))
    #expect(before.status.connectionStatus == "Receiving edits…")
    #expect(during.status.connectionStatus == "Receiving edits…")
    try await waitUntil { during.status.check?.step == "short" }
    #expect(!during.status.checkingHistory && during.status.historyDetail == nil)
    #expect(during.status.connectionStatus == "Receiving edits…")
    #expect(notices.contains("Receiving edits…"))

    before.detach()
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    sync.workspaceChanged()
    try await Task.sleep(for: .milliseconds(250))
    let pending = try store.syncPending()
    #expect(pending.queued > 0)
    #expect(during.status.connectionStatus == "Waiting to send")
    #expect(during.status.pending?.queued == pending.queued)
    let ending = SyncSettingsModel(sync: sync)
    ending.attach()
    resume.signal()
    try await Task.sleep(for: .milliseconds(300))
    #expect(ending.status.error != nil)
    #expect(during.status.error != nil)
    #expect(before.status.error == nil)
    ending.detach()
    store.delayRead()
    sync.workspaceChanged()
    let reading: @Sendable () -> Bool = { store.reading.wait(timeout: .now() + 1) == .success }
    let waiting = await Task.detached { reading() }.value
    #expect(waiting)
    #expect(during.status.pending?.queued == pending.queued)
    store.turnOff()
    await withCheckedContinuation { done in
        sync.perform({ $0.retry() }) { _ in done.resume() }
    }
    #expect(during.status.connectionStatus == "Sync is off")
    store.finish.signal()
    try await Task.sleep(for: .milliseconds(150))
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
func syncStatusShortReceiveKeepsFocusAndQueuesTheClick() async throws {
    let path = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString).path
    defer { try? FileManager.default.removeItem(atPath: path) }
    let platform = MemorySlot(path)
    let resume = DispatchSemaphore(value: 0)
    let entered = DispatchSemaphore(value: 0)
    platform.onRequest = {
        entered.signal()
        _ = resume.wait(timeout: .now() + 5)
    }
    defer { resume.signal() }
    let fixture = try WorkspaceStore.openSyncPinsFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: try FixtureCredentials(store: store), installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.recoveryDevices = []
    model.candidates = []
    model.reviewCut = true
    let id = Data(repeating: 1, count: 32)
    model.lost = [id]
    model.recoveryStreams = [SyncRecoveryStream(device: id, head: 10, keepThrough: 7)]
    let host = NSHostingView(rootView: SyncSettingsPane(model: model))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 700, height: 900), styleMask: .titled, backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    window.contentView = host
    defer { window.contentView = nil; model.detach() }
    func field(_ view: NSView) -> NSTextField? {
        if let text = view as? NSTextField, text.isEditable { return text }
        return view.subviews.lazy.compactMap { field($0) }.first
    }
    host.layoutSubtreeIfNeeded()
    model.attach()
    let text = try #require(field(host))
    try #require(window.makeFirstResponder(text))
    let editor = try #require(text.currentEditor())
    sync.perform({ $0.retry() }) { _ in }
    let started: @Sendable () -> Bool = { entered.wait(timeout: .now() + 2) == .success }
    let waiting = await Task.detached { started() }.value
    try #require(waiting)
    try await Task.sleep(for: .milliseconds(120))
    host.layoutSubtreeIfNeeded()
    #expect(text.isEnabled && text.currentEditor() === editor)
    var clicks = 0
    model.run({ _ in 1 }) { clicks += $0 }
    #expect(model.busy && clicks == 0)
    resume.signal()
    try await Task.sleep(for: .milliseconds(300))
    #expect(!model.busy && clicks == 1)
}

@Test @MainActor
func syncStatusLeftoverMarksOfferRestoreOnlyWithGroupCredentials() async throws {
    for item in SyncCredentialItem.allCases {
        let root = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: root) }
        let path = root.appendingPathComponent("local.sqlite").path
        let platform = MemorySlot(path)
        defer { try? platform.removePins() }
        _ = try WorkspaceStore.openSyncPinsFixture(path: root.appendingPathComponent("live.sqlite").path, platform: platform)
        let fixture = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
        let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
        #expect(!store.syncActive())
        var credentials = try FixtureCredentials(store: store)
        credentials.marker = item
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: credentials, installed: {})
        let model = SyncSettingsModel(sync: sync)
        #expect(model.status.connectionStatus == "Checking…")
        model.attach()
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect(model.status.connectionStatus != "Checking…")
        if item == .group {
            #expect(!model.status.setupAvailable)
            #expect(model.status.restoredWriter?.pinsSurvived == true)
            #expect(!model.status.canSetUp)
            #expect(model.status.connectionStatus == "This Mac was restored and can’t send edits yet")
        } else {
            #expect(model.status.connectionStatus == "Sync is off")
            #expect(!model.status.rotating && !model.status.replacing && !model.status.resumingPairing)
        }
        model.detach()
    }
}

@Test @MainActor
func syncStatusFirstPublicationAndPreview() async throws {
    for publishing in [true, false] {
        let path = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString).path
        defer { try? FileManager.default.removeItem(atPath: path) }
        let platform = MemorySlot(path)
        let entered = DispatchSemaphore(value: 0)
        let resume = DispatchSemaphore(value: 0)
        platform.onRequest = {
            entered.signal()
            _ = resume.wait(timeout: .now() + 8)
        }
        defer { resume.signal() }
        let fixture = try WorkspaceStore.openSyncPinsFixture(path: path, platform: platform)
        let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
        store.initial = publishing
        let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: try FixtureCredentials(store: store), installed: {})
        var finished = false
        sync.perform({ sync in
            if publishing { sync.retry() } else { try sync.resumePreview() }
        }) { _ in finished = true }
        let started: @Sendable () -> Bool = { entered.wait(timeout: .now() + 2) == .success }
        let waiting = await Task.detached { started() }.value
        try #require(waiting)
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        try await Task.sleep(for: .milliseconds(3200))
        #expect(model.status.connectionStatus == (publishing ? "First sync" : "Receiving edits…"))
        resume.signal()
        try await waitUntil { finished }
        #expect(model.status.connectionStatus != "Receiving edits…")
        model.detach()
    }
}

private final class StatusSlot: SyncCredentialSlot, @unchecked Sendable {
    private let lock = NSLock()
    private var items: [SyncCredentialItem: Data]
    init(_ items: [SyncCredentialItem: Data]) { self.items = items }
    func contains(_ item: SyncCredentialItem) -> Bool { lock.withLock { items[item] != nil } }
    func read(_ item: SyncCredentialItem) throws -> Data? { lock.withLock { items[item] } }
    func save(_ data: Data, as item: SyncCredentialItem) throws { lock.withLock { items[item] = data } }
    func remove(_ item: SyncCredentialItem) throws { lock.withLock { items[item] = nil } }
}

@MainActor private func statusParts(full: Bool = false) throws -> (String, MemorySlot, StatusStore, StatusSlot) {
    let path = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString).path
    let platform = MemorySlot(path)
    let fixture = try WorkspaceStore.openSyncPinsFixture(path: path, platform: platform)
    let store = StatusStore(unsafeFromHandle: fixture.uniffiCloneHandle())
    let data = try FixtureCredentials(store: store).data
    var saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: data)
    if full { saved.storageFull = true }
    return (path, platform, store, StatusSlot([.group: try JSONEncoder().encode(saved)]))
}

@Test @MainActor
func syncStatusHistoryDuringBlockedReceive() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    let resume = DispatchSemaphore(value: 0)
    let entered = DispatchSemaphore(value: 0)
    platform.onRequest = {
        entered.signal()
        _ = resume.wait(timeout: .now() + 12)
    }
    defer { resume.signal(); store.resumeRead() }
    store.report(SyncCheckProgress(step: "logs", checked: 256, target: 800, waiting: nil))
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let first = SyncSettingsModel(sync: sync)
    let second = SyncSettingsModel(sync: sync)
    first.attach()
    defer { first.detach(); second.detach() }
    sync.perform({ $0.retry() }) { _ in }
    let wait: @Sendable () -> Bool = { entered.wait(timeout: .now() + 2) == .success }
    let started = await Task.detached { wait() }.value
    try #require(started)
    #expect(!first.status.checkingHistory)
    try await waitUntil { first.status.checkingHistory }
    #expect(first.status.connectionStatus == "Checking history…")
    #expect(first.status.historyDetail?.hasPrefix("256 of 800 changes checked.") == true)
    first.detach()
    store.delayRead()
    second.attach()
    first.attach()
    let reading: @Sendable () -> Bool = { store.reading.wait(timeout: .now() + 1) == .success }
    let blocked = await Task.detached { reading() }.value
    try #require(blocked)
    store.report(SyncCheckProgress(step: "logs", checked: 512, target: 800, waiting: nil))
    let message = "512 of 800 changes checked. You can quit Ararat or close your Mac. The check will continue from here."
    try await waitUntil { second.status.historyDetail == message && first.status.historyDetail == message }
    #expect(second.status.waitingEdits(2) == "2 edits waiting. They’ll be sent when the check finishes.")
    store.report(SyncCheckProgress(step: "proofs", checked: 64, target: 128, waiting: nil))
    try await waitUntil { first.status.check?.step == "proofs" }
    #expect(first.status.connectionStatus == "Checking history…")
    #expect(first.status.historyDetail == nil)
    store.resumeRead()
    resume.signal()
    try await waitUntil { second.status.error != nil }
    try await Task.sleep(for: .milliseconds(600))
    #expect(first.status.check == nil && second.status.check == nil)
}

@Test func syncStatusHistoryMessages() {
    var status = WorkspaceSyncStatus()
    status.check = SyncCheckProgress(step: "logs", checked: 0, target: 0, waiting: nil)
    status.checkPurpose = .recovery
    #expect(status.historyHeading == "Checking history for recovery…")
    #expect(status.historyDetail == "If you quit, you’ll need to enter your recovery phrase again. The check continues from here.")
    status.checkPurpose = .replacement
    status.check?.target = 800
    status.check?.checked = 512
    #expect(status.historyHeading == "Checking history before replacing this Mac’s key…")
    #expect(status.historyDetail == "512 of 800 changes checked.")
    status.error = "Waiting for the exclusive sync lease. It expires in 137 seconds unless renewed."
    #expect(status.connectionStatus == "Waiting to send")
    #expect(SyncSettingsPane.statusMessage(status.error!) == "Another Mac is updating the group. Your edits will be sent when it finishes.")
    status.error = nil
    status.waitingForLease = true
    #expect(status.connectionStatus == "Waiting to send")
}

@Test @MainActor
func syncStatusAnotherStatusDoesNotBringBackAnOldCount() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try await waitUntil { model.status.active && model.status.pending != nil }
    #expect(model.status.pending?.queued == 0)
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    sync.workspaceChanged()
    let now = try store.syncPending().queued
    try await waitUntil { model.status.pending?.queued == now }
    store.delayRead()
    defer { store.finish.signal() }
    await withCheckedContinuation { done in sync.perform({ try $0.cancelPairing() }) { _ in done.resume() } }
    let wait: @Sendable () -> Bool = { store.reading.wait(timeout: .now() + 2) == .success }
    let started = await Task.detached { wait() }.value
    try #require(started)
    #expect(model.status.connectionStatus == "Waiting to send")
    #expect(model.status.pending?.queued == now)
    model.detach()
}

@Test @MainActor
func syncStatusCancellingPairingClearsItsError() async throws {
    let (path, platform, store, _) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    store.turnOff()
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
func syncStatusReplacementDropsTheOldCountBeforeReviewAndPublication() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    try await waitUntil { model.status.pending?.queued == 1 }
    store.turnOff()
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    #expect(model.status.connectionStatus == "Review Workspace Merge")
    #expect(model.status.pending == nil)
    store.initial = true
    var counts: [UInt64] = []
    let seen = model.$status.sink { if let pending = $0.pending { counts.append(pending.queued) } }
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    seen.cancel()
    #expect(model.status.publishing)
    #expect(counts.isEmpty)
}

@Test @MainActor
func syncStatusAnErrorStaysWhenTheUnfinishedStepIsGone() async throws {
    let (path, platform, store, _) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    store.turnOff()
    let slot = StatusSlot([.rotation: Data("{}".utf8)])
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    await Task.yield()
    let first = model.status.error
    try slot.save(Data(), as: .pairing)
    await withCheckedContinuation { done in sync.perform({ try $0.cancelPairing() }) { _ in done.resume() } }
    #expect(model.status.error == first)
    try slot.remove(.rotation)
    await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
    await Task.yield()
    #expect(first != nil && model.status.error == first)
    model.detach()
}

@Test @MainActor
func syncStatusTheCountStaysOnTheScreenDuringEdits() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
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
func syncStatusFullStorageDuringALongReceive() async throws {
    let (path, platform, store, slot) = try statusParts(full: true)
    defer { try? FileManager.default.removeItem(atPath: path) }
    let resume = DispatchSemaphore(value: 0)
    platform.onRequest = { _ = resume.wait(timeout: .now() + 8) }
    defer { resume.signal() }
    _ = try store.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    sync.perform({ $0.retry() }) { _ in }
    try await Task.sleep(for: .seconds(1))
    let early = model.status.connectionStatus
    try await Task.sleep(for: .seconds(3))
    #expect(early == "Sending stopped" && model.status.connectionStatus == "Sending stopped")
    model.detach()
}

@Test @MainActor
func syncStatusStartingPairingOrRotationEndsSetup() async throws {
    let (path, platform, store, _) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    store.turnOff()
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
func escapeCancelsSyncResetConfirmation() throws {
    _ = NSApplication.shared
    var cancelled = false
    let host = NSHostingView(rootView: SyncResetConfirmation(unfinished: false, cancel: { cancelled = true },
                                                              confirm: { Issue.record("Escape confirmed reset") }))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 504, height: 260), styleMask: [], backing: .buffered, defer: false)
    window.contentView = host
    defer { window.contentView = nil }
    host.layoutSubtreeIfNeeded()
    let escape = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
        windowNumber: window.windowNumber, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}",
        isARepeat: false, keyCode: 53))
    #expect(window.performKeyEquivalent(with: escape))
    #expect(cancelled)
}

@Test @MainActor
func escapeDismissesAttachedSyncResetSheetAfterEditingText() async throws {
    _ = NSApplication.shared
    let parent = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 720, height: 480), styleMask: [], backing: .buffered, defer: false)
    let field = NSTextField(string: "Edited")
    parent.contentView = field
    let sheet = NSWindow()
    for window in [parent, sheet] {
        window.alphaValue = 0
        window.animationBehavior = .none
        window.setFrameOrigin(NSPoint(x: -50000, y: -50000))
    }
    defer {
        if sheet.sheetParent === parent { parent.endSheet(sheet) }
        sheet.contentViewController = nil
        sheet.orderOut(nil)
        parent.orderOut(nil)
    }
    try #require(parent.makeFirstResponder(field))
    try #require((parent.firstResponder as? NSTextView)?.isFieldEditor == true)
    var cancelled = false
    sheet.contentViewController = NSHostingController(rootView: SyncResetConfirmation(unfinished: false) {
        cancelled = true
        parent.endSheet(sheet)
    } confirm: {
        Issue.record("Escape confirmed reset")
    })
    parent.beginSheet(sheet, completionHandler: nil)
    try #require(parent.attachedSheet === sheet)
    sheet.contentView?.layoutSubtreeIfNeeded()
    let escape = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
        windowNumber: sheet.windowNumber, context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}",
        isARepeat: false, keyCode: 53))
    sheet.sendEvent(escape)
    try await waitUntil { parent.attachedSheet == nil }
    #expect(cancelled)
    #expect(field.stringValue == "Edited")
}

@Test @MainActor
func syncHistoryLimitDuringSetupAndRecovery() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    let reset: UInt64 = 1_999_987_200
    let date = Date(timeIntervalSince1970: Double(reset))
    let failure = CoreError.Sync(message: "raw", kind: .historyLimit(reset: reset))
    var status = WorkspaceSyncStatus()
    status.historyResume = date
    let cycle = try #require(status.historyMessage(at: date.addingTimeInterval(-1)))
    #expect(cycle.contains(date.formatted(date: .abbreviated, time: .shortened)))
    let expected = cycle + " You can try again then. Your edits stay on this Mac."
    status.recordFailure(failure)
    let background = try #require(status.error)
    #expect(SyncSettingsPane.statusMessage(background) == expected)
    model.run { _ throws -> Void in throw failure }
    try await waitUntil { !model.busy }
    let foreground = try #require(model.error)
    #expect(SyncSettingsPane.statusMessage(foreground) == expected)
}

@Test @MainActor
func syncUpgradeRequiredDuringSyncJoiningAndRecovery() async throws {
    let (path, platform, store, slot) = try statusParts()
    defer { try? FileManager.default.removeItem(atPath: path) }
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
