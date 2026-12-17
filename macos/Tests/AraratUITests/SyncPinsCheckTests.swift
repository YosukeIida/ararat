import Foundation
import Testing
@testable import AraratKit

final class MemorySlot: SyncPinsSlot, @unchecked Sendable {
    static let lock = NSLock()
    nonisolated(unsafe) static var slots: [String: Data] = [:]
    let path: String
    var failAfterAdvance = false

    init(_ path: String) { self.path = path }

    func allocateProfiles(count: UInt64, registered: [String], existing: [String]) throws -> [String] {
        try SyncProfileDirectory.allocate(count, in: URL(fileURLWithPath: path).deletingLastPathComponent(), registered: registered, existing: existing)
    }

    func removeLegacySync() {}
    func pinRead() throws -> Data? { Self.lock.withLock { Self.slots[path] } }

    func pinAdvance(expected: Data?, next: Data) throws {
        try Self.lock.withLock {
            guard Self.slots[path] == expected else { throw CoreError.Store(message: "changed") }
            Self.slots[path] = next
        }
        if failAfterAdvance { throw CoreError.Store(message: "interrupted after the pin advanced") }
    }

    func removePins() throws { Self.lock.withLock { Self.slots[path] = nil } }
    var onRequest: (() -> Void)?
    func clock() -> SyncClockReading? { onRequest == nil ? nil : SyncClockReading(boot: "test", monotonicMillis: 1000) }
    func request(request: SyncHttpRequest) throws -> SyncHttpResponse { onRequest?(); throw CoreError.Store(message: "offline") }
}

private func interruptedEdit(_ path: String) throws -> Bool {
    let slot = MemorySlot(path)
    slot.failAfterAdvance = true
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
    do {
        _ = try store.createSpaceInProfile(windowId: "w", name: "Crash", spaceId: "crash", directory: "Default")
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
