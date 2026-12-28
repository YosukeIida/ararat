import SQLite3
import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

private func legacyDatabase(_ path: String, pins: any SyncPlatform) throws {
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
    try store.registerRegularProfiles(directories: ["Default"])
    try SyncPinsCheck.execute(path, """
        INSERT INTO sync_configuration (only_row, scope, clock) VALUES (1, '{}', '{}');
        INSERT INTO sync_anchor VALUES (1, X'09');
        """)
    try pins.pinAdvance(expected: nil, next: Data([9]))
}

private final class LegacyItems: SyncCredentialSlot {
    var items = Dictionary(uniqueKeysWithValues: SyncCredentialItem.allCases.map { ($0, Data()) })
    var interrupt: SyncCredentialItem?

    func contains(_ item: SyncCredentialItem) -> Bool { items[item] != nil }
    func read(_ item: SyncCredentialItem) throws -> Data? { items[item] }
    func save(_ data: Data, as item: SyncCredentialItem) throws { items[item] = data }
    func remove(_ item: SyncCredentialItem) throws {
        items[item] = nil
        if interrupt == item { throw CocoaError(.fileWriteUnknown) }
    }
}

@Test
func legacyCleanupResumesAfterEachRemoval() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let directory = root.appendingPathComponent("Sync Backups")
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    let backup = directory.appendingPathComponent(UUID().uuidString + ".sqlite").path
    let review = backup + ".review"
    let saved = WorkspaceSync.SavedGroup(credentials: Data(), backup: backup, creator: true)
    let items = LegacyItems()
    try items.save(JSONEncoder().encode(saved))
    func clean(_ stop: String? = nil) throws {
        try SyncPlatformAdapter.cleanLegacyPublication(directory: directory, backup: backup, credentials: items) { path in
            try SyncPlatformAdapter.removeLegacyFile(in: directory, path: path)
            if stop == path { throw CocoaError(.fileWriteUnknown) }
        }
    }
    for path in [backup, review] { try Data().write(to: URL(fileURLWithPath: path)) }
    for path in [review, backup] {
        #expect(throws: CocoaError.self) { try clean(path) }
        #expect(!FileManager.default.fileExists(atPath: path))
        #expect(items.activated)
    }
    for item in SyncCredentialItem.allCases {
        items.interrupt = item
        #expect(throws: CocoaError.self) { try clean() }
        #expect(!items.contains(item))
    }
    items.interrupt = nil
    try clean()
    #expect(items.items.isEmpty)
}

@Test
func legacyCleanupKeepsCompletedOrUnrelatedBackups() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let directory = root.appendingPathComponent("Sync Backups")
    let outside = root.appendingPathComponent(UUID().uuidString + ".sqlite").path
    let inside = directory.appendingPathComponent(UUID().uuidString + ".sqlite").path
    let other = directory.appendingPathComponent(UUID().uuidString + ".sqlite").path
    let cases: [(String, String?)] = [(inside, nil), (inside, other), (outside, outside)]
    for (saved, pending) in cases {
        let items = LegacyItems()
        try items.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data(), backup: saved, creator: false)))
        try SyncPlatformAdapter.cleanLegacyPublication(directory: directory, backup: pending, credentials: items) { _ in
            Issue.record("Unexpected file removal")
        }
        #expect(items.items.isEmpty)
    }
}

@Test
func syncResetResumesWithoutRemovingChangedKeys() throws {
    for item in SyncCredentialItem.allCases {
        let current = LegacyItems()
        let legacy = LegacyItems()
        let pins = MemorySlot(UUID().uuidString)
        let old = MemorySlot(UUID().uuidString)
        try pins.pinAdvance(expected: nil, next: Data([1]))
        try old.pinAdvance(expected: nil, next: Data([2]))
        let keys = SyncResetKeys(account: pins.path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: old)])
        let manifest = try keys.manifest()
        let other = SyncResetKeys(account: old.path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: old)])
        #expect(throws: (any Error).self) { try other.remove(manifest) }
        #expect(try old.pinRead() == Data([2]))
        legacy.interrupt = item
        #expect(throws: CocoaError.self) { try keys.remove(manifest) }
        legacy.interrupt = nil
        try current.save(Data([3]))
        try keys.remove(manifest)
        #expect(try current.read() == Data([3]))
        try current.save(Data())
        try keys.remove(manifest)
        try keys.remove(manifest)
        #expect(current.items.isEmpty && legacy.items.isEmpty)
        #expect(try pins.pinRead() == nil)
        #expect(try old.pinRead() == nil)
    }
}

@Test @MainActor
func legacyResetDoesNotRestartOrRemoveKeys() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let pins = MemorySlot(path)
    pins.onRequest = { Issue.record("Unexpected relay request") }
    let current = LegacyItems()
    let legacy = LegacyItems()
    let keys = SyncResetKeys(account: path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: MemorySlot(path + "-old"))])
    let backups = root.appendingPathComponent("Sync Backups")
    let outside = root.appendingPathComponent("kept")
    try Data([7]).write(to: outside)
    try FileManager.default.createSymbolicLink(at: backups, withDestinationURL: outside)
    do {
        try pins.pinAdvance(expected: nil, next: Data([9]))
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        _ = try store.createSpaceInProfile(windowId: "w", name: "Kept", spaceId: "kept", directory: "Default")
    }
    let manifest = try keys.manifest()
    let hex = manifest.map { String(format: "%02x", $0) }.joined()
    try SyncPinsCheck.execute(path, "INSERT INTO sync_reset VALUES (1, X'\(hex)')")
    for stop in [true, false] {
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        legacy.interrupt = stop ? .group : nil
        let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect(try SyncPinsCheck.query(path, "SELECT manifest FROM sync_reset") == manifest)
        #expect(try pins.pinRead() != nil)
        #expect(store.snapshot(windowId: "w").spaces.contains { $0.id == "kept" })
        #expect(try Data(contentsOf: backups) == Data([7]))
    }
}

@Test
func pendingResetPreservesARecoveryCandidateCreatedAfterConfirmation() throws {
    let current = LegacyItems()
    let legacy = LegacyItems()
    try current.remove(.recoveryCandidate)
    try legacy.remove(.recoveryCandidate)
    let pins = MemorySlot(UUID().uuidString)
    let keys = SyncResetKeys(account: pins.path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: MemorySlot(UUID().uuidString))])
    let json = try JSONSerialization.jsonObject(with: keys.manifest())
    var pending = try #require(json as? [String: Any])
    pending["candidates"] = nil
    let saved = try JSONSerialization.data(withJSONObject: pending)
    try current.save(Data([1]), as: .recoveryCandidate)
    try keys.remove(saved)
    #expect(current.contains(.group))
    try current.remove(.recoveryCandidate)
    try keys.remove(saved)
    #expect(current.items.isEmpty)
}

@Test
func pendingResetKeepsTheCandidateWhenOnlyItsRecoveryGroupChanged() throws {
    let current = LegacyItems()
    let pins = MemorySlot(UUID().uuidString)
    let keys = SyncResetKeys(account: pins.path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: LegacyItems(), pins: MemorySlot(UUID().uuidString))])
    func candidate(_ group: Int) throws -> Data {
        let key = Array(repeating: 1, count: 32)
        return try JSONSerialization.data(withJSONObject: [
            "origin": "https://example.test", "operator": key, "genesis": key,
            "generation": Array(key.prefix(16)), "group": Array(repeating: group, count: 16),
            "signing": key, "sealing": key
        ], options: .sortedKeys)
    }
    try current.save(candidate(1), as: .recoveryCandidate)
    let old = try keys.manifest()
    let changed = try candidate(2)
    try current.save(changed, as: .recoveryCandidate)
    try keys.remove(old)
    #expect(try current.read(.recoveryCandidate) == changed)
    #expect(current.contains(.group))
    try keys.remove(keys.manifest())
    #expect(current.items.isEmpty)
}

@Test(arguments: [9, 10])
@MainActor func schemaUpdateCleansOldAccountsAndOffersSetup(version: Int) async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let accounts = SyncAccounts(path: path)
    #expect(accounts.current == accounts.base + "-v12")
    try #require(accounts.legacy == [accounts.base, accounts.base + "-v9", accounts.base + "-v11"])
    let current = LegacyItems()
    current.items.removeAll()
    let pins = MemorySlot(accounts.current)
    let legacy = accounts.legacy.map { LegacySyncSlot(credentials: LegacyItems(), pins: MemorySlot($0)) }
    try legacyDatabase(path, pins: legacy[1].pins)
    try legacy[2].pins.pinAdvance(expected: nil, next: Data([11]))
    try legacy[0].pins.pinAdvance(expected: nil, next: Data([8]))
    try SyncPinsCheck.execute(path, "PRAGMA user_version = \(version)")
    let directory = root.appendingPathComponent("Sync Backups")
    pins.cleanup = { backup in
        SyncPlatformAdapter.removeLegacySync(legacy, directory: directory, backup: backup)
    }
    for pending in [true, false] {
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        for old in legacy {
            #expect(try old.pins.pinRead() == nil)
            for item in SyncCredentialItem.allCases {
                #expect(!old.credentials.contains(item))
                #expect(try old.credentials.read(item) == nil)
            }
        }
        let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect(model.status.canSetUp)
        #expect(model.status.progress == "Sync is off")
        #expect(model.status.restoredWriter == nil)
        #expect(model.status.updateNotice == pending)
        if pending {
            try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
                sync.perform({ try $0.dismissUpdateNotice() }) { done.resume(with: $0) }
            }
            #expect(!model.status.updateNotice)
        }
    }
    try pins.pinAdvance(expected: nil, next: Data([12]))
    try current.save(Data([12]))
    #expect(pins.removeLegacySync(backup: nil))
    #expect(try pins.pinRead() == Data([12]))
    #expect(try current.read() == Data([12]))
    try pins.removePins()
}

@Test func schemaElevenGroupIsRemovedBeforeCreationAndPairing() throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let accounts = SyncAccounts(path: path)
    let oldAccount = accounts.base + "-v11"
    let old = LegacyItems()
    old.items.removeAll()
    try old.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data([1]), backup: "", creator: true)))
    let oldPins = MemorySlot(oldAccount)
    try legacyDatabase(path, pins: oldPins)
    try SyncPinsCheck.execute(path, "PRAGMA user_version = 11")
    let current = accounts.current == oldAccount ? old : LegacyItems()
    if current !== old { current.items.removeAll() }
    let pins = MemorySlot(accounts.current)
    let legacy = accounts.legacy.map {
        LegacySyncSlot(credentials: $0 == oldAccount ? old : LegacyItems(), pins: MemorySlot($0))
    }
    pins.cleanup = { backup in
        SyncPlatformAdapter.removeLegacySync(legacy, directory: root, backup: backup)
    }
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
    #expect(try SyncPinsCheck.userVersion(path) == 12)
    #expect(try oldPins.pinRead() == nil)
    #expect(try old.read() == nil)
    #expect(!old.activated)
    #expect(!store.replicaActive())
    #expect(try store.syncUpdateNotice())
    let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, installed: {})
    let deployment = SyncDeployment(origin: "https://relay.test", generation: Data(repeating: 3, count: 16),
                                    operator: Data(repeating: 4, count: 32))
    let provision = try sync.prepareCreate(deployment: deployment, choices: "{}")
    #expect(provision.command.hasPrefix("sync-operator approve "))
    let link = try syncPairingLink(deployment: deployment, rendezvous: Data(count: 16))
    var requested = false
    pins.onRequest = { requested = true }
    #expect(throws: CoreError.self) { try sync.importProof("unrelated text", choices: "{}") }
    #expect(throws: CoreError.self) { try sync.joinPair(link: "ararat-sync:AAAAAAAAAAAAAAAAAAAAAA", code: "12345678") }
    #expect(throws: CoreError.self) { try sync.joinPair(link: link, code: "") }
    #expect(!requested)
    #expect(throws: (any Error).self) {
        try sync.joinPair(link: link, code: "12345678")
    }
    #expect(requested)
}

@Test
func legacyCleanupPreservesReplicaRecovery() throws {
    let accounts = SyncAccounts(path: "/synthetic/workspace")
    #expect(!accounts.legacy.contains(accounts.current))
    let legacy = LegacyItems()
    let current = LegacyItems()
    current.items = [:]
    let plan = Data([1, 2])
    try current.save(plan, as: .recoveryCandidate)
    #expect(try current.recoveryRead() == nil)
    try current.recoverySave(expected: nil, next: plan)
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    try SyncPlatformAdapter.cleanLegacyPublication(directory: directory, backup: nil, credentials: legacy) { _ in }
    #expect(try current.recoveryRead() == plan)
    #expect(try current.read(.recoveryCandidate) == plan)
    #expect(throws: CoreError.self) { try current.recoveryClear(expected: Data()) }
    #expect(throws: CoreError.self) { try current.recoverySave(expected: nil, next: Data()) }
    for _ in 0..<2 { try current.recoveryInstall(expected: plan, credentials: Data([3]), backup: "backup") }
    #expect(throws: CoreError.self) { try current.recoveryInstall(expected: plan, credentials: Data([4]), backup: "backup") }
    try current.recoveryClear(expected: plan)
    #expect(try current.recoveryRead() == nil)
    #expect(current.activated)
}

@Test
func rejoinCredentialsSurviveCancellationAndInterruptedInstallation() throws {
    let slot = LegacyItems()
    slot.items = [:]
    let old = Data([1])
    let plan = Data([2])
    let next = Data([3])
    try slot.save(old)
    try slot.save(old, as: .rotation)
    try slot.recoverySave(expected: nil, next: plan)
    try slot.recoveryClear(expected: plan)
    #expect(try slot.read() == old)
    #expect(try slot.read(.rotation) == old)
    try slot.recoverySave(expected: nil, next: plan)
    slot.interrupt = .rotation
    #expect(throws: CocoaError.self) { try slot.recoveryInstall(expected: plan, credentials: next, backup: "backup") }
    #expect(try slot.recoveryRead() == plan)
    slot.interrupt = nil
    try slot.recoveryInstall(expected: plan, credentials: next, backup: "backup")
    try slot.recoveryClear(expected: plan)
    let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try slot.read()))
    #expect(saved.credentials == next)
    #expect(try slot.read(.rotation) == nil)
}
