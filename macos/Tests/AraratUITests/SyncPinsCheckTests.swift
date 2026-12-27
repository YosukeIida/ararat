import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

final class MemorySlot: SyncPinsSlot, @unchecked Sendable {
    var recoverySlot: (any SyncCredentialSlot)?
    var failRecoveryRead = false
    func recoveryRead() throws -> Data? {
        if failRecoveryRead { throw CoreError.Store(message: "Keychain is locked.") }
        return try recoverySlot?.recoveryRead()
    }
    func recoverySave(expected: Data?, next: Data) throws {
        guard let recoverySlot else { throw CoreError.Store(message: "Recovery unavailable in this check.") }
        try recoverySlot.recoverySave(expected: expected, next: next)
    }
    func recoveryInstall(expected: Data, credentials: Data, backup: String) throws { throw CoreError.Store(message: "Recovery unavailable in this check.") }
    func recoveryClear(expected: Data) throws { try recoverySlot?.recoveryClear(expected: expected) }
    static let lock = NSLock()
    nonisolated(unsafe) static var slots: [String: Data] = [:]
    let path: String
    var failAfterAdvance = false

    init(_ path: String) { self.path = path }

    func allocateProfiles(count: UInt64, registered: [String], existing: [String]) throws -> [String] {
        try SyncProfileDirectory.allocate(count, in: URL(fileURLWithPath: path).deletingLastPathComponent(), registered: registered, existing: existing)
    }

    var cleanup: ((String?) -> Bool)?
    func removeLegacySync(backup: String?) -> Bool { cleanup?(backup) ?? true }
    var pinFailure: CoreError?
    func pinRead() throws -> Data? {
        if let pinFailure { throw pinFailure }
        return Self.lock.withLock { Self.slots[path] }
    }

    func pinAdvance(expected: Data?, next: Data) throws {
        try Self.lock.withLock {
            guard Self.slots[path] == expected else { throw CoreError.Store(message: "changed") }
            Self.slots[path] = next
        }
        if failAfterAdvance { throw CoreError.Store(message: "interrupted after the pin advanced") }
    }

    var onRemovePins: (() throws -> Void)?
    func removePins() throws {
        try onRemovePins?()
        Self.lock.withLock { Self.slots[path] = nil }
    }
    var relay: ((SyncHttpRequest) throws -> SyncHttpResponse)?
    var onRequest: (() -> Void)?
    var retryAfter: UInt64?
    var millis: UInt64 = 1000
    private let samples = SyncRelayClock()
    func relayClock() -> SyncRelayClock { samples }
    func clock() -> SyncClockReading? { onRequest == nil ? nil : SyncClockReading(boot: "test", monotonicMillis: millis) }
    func request(request: SyncHttpRequest) throws -> SyncHttpResponse {
        if let relay { return try relay(request) }
        onRequest?()
        if let retryAfter { return SyncHttpResponse(retryAfter: retryAfter, status: 429, body: Data()) }
        throw CoreError.Store(message: "offline")
    }
}

private func interruptedEdit(_ path: String) throws -> Bool {
    let slot = MemorySlot(path)
    slot.failAfterAdvance = true
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
    do {
        _ = try store.createSpaceInProfile(windowId: "w", name: "Crash", spaceId: "crash", directory: "Default")
        try store.saveReplicaPending()
        return false
    } catch {
        return true
    }
}

@Test
func syncPinsCheckPassesEveryConditionWithIndependentPins() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let result = SyncPinsCheck(root: root, platform: { MemorySlot($0) }, crash: interruptedEdit).run()
    let conditions = try #require(result["conditions"] as? [String: Bool])
    #expect(Set(conditions.keys) == [
        "keychain_available", "crash_between_pin_and_commit", "restore_older_backup_fenced", "migration_from_schema5",
        "migration_synced_schema5_reset", "rollback_older_keychain_fenced", "rollback_missing_keychain_fenced",
        "keychain_items_removed",
    ])
    #expect(result["failed_conditions"] as? [String] == [], "\(result)")
    #expect(result["ok"] as? Bool == true)
    #expect(MemorySlot.lock.withLock { MemorySlot.slots.keys.filter { $0.hasPrefix(root.path) } }.isEmpty)
}

@Test
func syncPinsCheckFailsTheCrashConditionWhenThePinDoesNotSurvive() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let result = SyncPinsCheck(root: root, platform: { MemorySlot($0) }, crash: { _ in true }).run()
    #expect(result["ok"] as? Bool == false)
    #expect(result["failed_conditions"] as? [String] == ["crash_between_pin_and_commit"])
}

@Test
func syncPinsCheckAcceptsOnlyOneScratchProfileAndDatabase() throws {
    let temporary = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: temporary) }
    let run = temporary.appendingPathComponent("ararat-m.1")
    try FileManager.default.createDirectory(at: run, withIntermediateDirectories: false)
    let valid = ["Ararat", SyncPinsCheck.argument, "--user-data-dir=\(run.path)/profile", "--ararat-db=\(run.path)/db.sqlite",
                 "--use-mock-keychain", "--disable-features=SystemNotifications"]
    let root = try SyncPinsCheck.scratch(arguments: valid, temporaryRoots: [temporary.path])
    #expect(root.deletingLastPathComponent().path == run.resolvingSymlinksInPath().path && root.lastPathComponent.hasPrefix("syncpins-"))
    #expect(SyncPinsCheck.scratchRoot(forDatabase: root.appendingPathComponent("crash/db.sqlite").path, named: "crash",
                                      temporaryRoots: [temporary.path]) != nil)
    #expect(SyncPinsCheck.scratchRoot(forDatabase: "/Users/me/db.sqlite", named: "crash", temporaryRoots: [temporary.path]) == nil)
    #expect(throws: (any Error).self) { try SyncPinsCheck.scratch(arguments: valid + ["--extra"], temporaryRoots: [temporary.path]) }
    #expect(throws: (any Error).self) {
        try SyncPinsCheck.scratch(arguments: valid.map { $0.replacingOccurrences(of: run.path, with: "/Users/me") },
                                  temporaryRoots: [temporary.path])
    }
}

private final class GroupSlot: SyncCredentialSlot {
    var data: Data?
    func contains(_ item: SyncCredentialItem) -> Bool { item == .group && data != nil }
    func read(_ item: SyncCredentialItem) throws -> Data? { contains(item) ? data : nil }
    func save(_ data: Data, as item: SyncCredentialItem) throws { self.data = data }
    func remove(_ item: SyncCredentialItem) throws { data = nil }
}

@Test(arguments: [8, 9, 12])
@MainActor func restoredBeforeSetupKeepsCredentialsWithoutReplacement(version: Int) async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let pins = MemorySlot(path)
    defer { try? pins.removePins() }
    do {
        let local = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        _ = try local.createSpaceInProfile(windowId: "w", name: "Kept", spaceId: "kept", directory: "Default")
    }
    try SyncPinsCheck.execute(path, "PRAGMA user_version = \(version)")
    _ = try WorkspaceStore.openReplicaFixture(path: root.appendingPathComponent("live.sqlite").path, platform: pins)
    let before = try #require(try pins.pinRead())
    let slot = GroupSlot()
    let saved = try JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data([1]), backup: "", creator: true))
    try slot.save(saved)
    let deployment = SyncDeployment(origin: "https://relay.test", generation: Data(), operator: Data())
    for _ in 0..<2 {
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: slot, installed: {})
        #expect(!store.replicaActive())
        #expect(try !store.syncUpdateNotice())
        #expect(try store.missingKeyWriter() == nil)
        #expect(store.snapshot(windowId: "w").spaces.contains { $0.id == "kept" })
        func refusesOverwrite(_ attempt: () throws -> Void) throws {
            do {
                try attempt()
                Issue.record("Existing credentials can be overwritten")
            } catch CoreError.Store(let message) {
                #expect(message.contains("already has sync credentials"))
            }
        }
        try refusesOverwrite { _ = try sync.prepareCreate(deployment: deployment, choices: "{}") }
        try refusesOverwrite { try sync.joinPair(link: "", code: "") }
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect(model.status.restoredWriter == nil)
        #expect(model.status.damage == .state)
        #expect(!model.status.setupAvailable)
        #expect(try pins.pinRead() == before)
        #expect(slot.data == saved)
    }
}
