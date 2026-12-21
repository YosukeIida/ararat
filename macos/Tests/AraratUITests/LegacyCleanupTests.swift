import SQLite3
import Foundation
import Testing
@testable import AraratKit
@testable import AraratUI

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
func syncResetRestartsBeforeNetworkOrSetup() async throws {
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
        _ = try WorkspaceStore.openSyncPinsFixture(path: root.appendingPathComponent("live.sqlite").path, platform: pins)
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        _ = try store.createSpaceInProfile(windowId: "w", name: "Kept", spaceId: "kept", directory: "Default")
        try store.beginSyncReset(pins: #require(try pins.pinRead()), manifest: keys.manifest())
    }
    for stop in [true, false] {
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        legacy.interrupt = stop ? .group : nil
        let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        await withCheckedContinuation { done in
            sync.perform({ $0.retry() }) { _ in done.resume() }
        }
        #expect((try store.pendingSyncReset() != nil) == stop)
        #expect(model.status.canSetUp == !stop)
        #expect(store.snapshot(windowId: "w").spaces.contains { $0.id == "kept" })
        #expect(try Data(contentsOf: backups) == Data([7]))
    }
}

private final class ResetStore: WorkspaceStore, @unchecked Sendable {
    var proof: Data? = Data([1])
    var unreachable = false
    var requests = 0
    override func syncResetProof(credentials: Data, prior: Data?, platform: SyncPlatform) throws -> Data? {
        requests += 1
        if unreachable { throw CoreError.Store(message: "Relay request failed") }
        return proof
    }
}

@Test @MainActor
func syncResetChecksProofAndKeysAgainBeforeDeletion() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let pins = MemorySlot(path)
    let current = LegacyItems()
    current.items.removeAll()
    let saved = try JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data([1]), backup: "", creator: true))
    try current.save(saved)
    let legacy = LegacyItems()
    let keys = SyncResetKeys(account: path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: MemorySlot(path + "-old"))])
    _ = try WorkspaceStore.openSyncPinsFixture(path: root.appendingPathComponent("live.sqlite").path, platform: pins)
    let db = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
    let store = ResetStore(unsafeFromHandle: db.uniffiCloneHandle())
    let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    func offer() async throws -> SyncReset {
        await withCheckedContinuation { done in
            sync.perform({ try $0.offerReset(unfinished: false) }) { _ in done.resume() }
        }
        return try #require(model.status.reset)
    }
    let first = try await offer()
    #expect(model.status.connectionStatus == "Sync can’t continue on this Mac")
    store.proof = Data([2])
    #expect(throws: (any Error).self) { try sync.resetSync(first) }
    #expect(try current.read() == saved)
    let second = try await offer()
    try current.save(Data([3]))
    #expect(throws: (any Error).self) { try sync.resetSync(second) }
    #expect(try current.read() == Data([3]))
    #expect(try db.pendingSyncReset() == nil)
    try current.save(saved)
    let last = try await offer()
    try sync.resetSync(last)
    #expect(try current.read() == nil)
    #expect(try pins.pinRead() == nil)
    #expect(try db.pendingSyncReset() == nil)
}

@Test @MainActor
func syncResetLeavesChangedCredentialsAndResumesNormalReview() async throws {
    for all in [false, true] {
        let root = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: root) }
        let path = root.appendingPathComponent("local.sqlite").path
        let pins = MemorySlot(path)
        let old = MemorySlot(path + "-old")
        let current = LegacyItems()
        let legacy = LegacyItems()
        current.items.removeAll()
        let live = try WorkspaceStore.openSyncPinsFixture(path: root.appendingPathComponent("live.sqlite").path, platform: pins)
        let keys = SyncResetKeys(account: path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: old)])
        try old.pinAdvance(expected: nil, next: Data([1]))
        try current.save(Data([2]))
        do {
            let db = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
            try db.beginSyncReset(pins: #require(try pins.pinRead()), manifest: keys.manifest())
        }
        try current.save(JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data([3]), backup: "", creator: false)))
        if all {
            let previous = try pins.pinRead()
            _ = try live.createSpaceInProfile(windowId: "w", name: "New", spaceId: "new", directory: "Default")
            try #require(try pins.pinRead() != previous)
            try old.pinAdvance(expected: Data([1]), next: Data([4]))
            for item in SyncCredentialItem.allCases { try legacy.save(Data([5]), as: item) }
        }
        let changed = try keys.manifest()
        let db = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
        let sync = WorkspaceSync(store: db, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
        let model = SyncSettingsModel(sync: sync)
        model.attach()
        defer { model.detach() }
        await withCheckedContinuation { done in sync.perform({ $0.retry() }) { _ in done.resume() } }
        #expect(try db.pendingSyncReset() == nil)
        #expect(try keys.manifest() == changed)
        #expect(model.status.error == nil)
        #expect(model.status.restoredWriter?.pinsSurvived == true)
    }
}

@Test(arguments: ["allowed", "refused", "unreachable"]) @MainActor
func removedMacOffersResetWithInstalledDatabase(result: String) async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("removed.sqlite").path
    let pins = MemorySlot(path)
    let current = LegacyItems()
    current.items.removeAll()
    let saved = try JSONEncoder().encode(WorkspaceSync.SavedGroup(credentials: Data([1]), backup: "", creator: false))
    try current.save(saved)
    let keys = SyncResetKeys(account: path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: LegacyItems(), pins: MemorySlot(path + "-old"))])
    let db = try WorkspaceStore.openSyncPinsFixture(path: path, platform: pins)
    let store = ResetStore(unsafeFromHandle: db.uniffiCloneHandle())
    try store.fenceSyncRestore()
    var connection: OpaquePointer?
    try #require(sqlite3_open(path, &connection) == SQLITE_OK)
    defer { sqlite3_close(connection) }
    try #require(sqlite3_exec(connection, "INSERT INTO sync_removed VALUES (1)", nil, nil, nil) == SQLITE_OK)
    if result == "refused" { store.proof = nil }
    store.unreachable = result == "unreachable"
    let sync = WorkspaceSync(store: store, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    let start = ContinuousClock.now
    func tick(_ seconds: Int) async {
        await withCheckedContinuation { done in
            sync.perform({ $0.tick(now: start + .seconds(seconds)) }) { _ in done.resume() }
        }
    }
    await tick(0)
    if result != "allowed" {
        #expect(model.status.connectionStatus == "This Mac was restored and can’t send edits yet")
        #expect(model.status.error == nil)
        #expect(model.status.reset == nil)
        #expect(model.status.restoredWriter?.removed == true)
        #expect(store.requests == 1)
        let id = UUID()
        sync.observe(id: id) { event in
            if case .status(let status) = event {
                #expect(status.connectionStatus != "Checking…")
            }
        }
        defer { sync.observe(id: id, nil) }
        store.proof = Data([1])
        store.unreachable = false
        await tick(5)
        await tick(299)
        #expect(store.requests == 1)
        #expect(model.status.reset == nil)
        await tick(300)
        #expect(store.requests == 2)
    }
    #expect(model.status.connectionStatus == "Sync can’t continue on this Mac")
    #expect(model.status.restoredWriter == nil)
    let reset = try #require(model.status.reset)
    #expect(!reset.unfinished)
    #expect(try current.read() == saved)
    try sync.resetSync(reset)
    #expect(!db.syncActive())
    #expect(try current.read() == nil)
    #expect(try pins.pinRead() == nil)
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

@Test @MainActor
func recoveryCandidateSurvivesAnotherPhraseUntilConfirmedReset() async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("candidate.sqlite").path
    let pins = MemorySlot(path)
    let current = LegacyItems()
    let legacy = LegacyItems()
    current.items.removeAll()
    legacy.items.removeAll()
    let keys = SyncResetKeys(account: path, current: current, pins: pins, legacy: [LegacySyncSlot(credentials: legacy, pins: MemorySlot(path + "-old"))])
    let db = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: pins)
    let sync = WorkspaceSync(store: db, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    func candidate(_ group: Int) throws -> Data {
        let key = Array(repeating: group, count: 32)
        let values: [String: Any] = [
            "origin": "https://example.test", "operator": Array(repeating: 1, count: 32), "genesis": key,
            "generation": Array(repeating: 1, count: 16), "group": Array(key.prefix(16)),
            "signing": key, "sealing": key
        ]
        return try JSONSerialization.data(withJSONObject: values, options: .sortedKeys)
    }
    let a = try candidate(1)
    let b = try candidate(2)
    try sync.recoveryCandidate { _ in ((), a) }
    func refuseB() async throws -> SyncReset {
        let error: String? = await withCheckedContinuation { done in
            sync.perform({ try $0.recoveryCandidate { _ in ((), b) } }) { result in
                if case .failure(CoreError.Store(let message)) = result { done.resume(returning: message) }
                else { done.resume(returning: nil) }
            }
        }
        #expect(error == "This Mac is still joining another sync group. Enter that group’s recovery phrase to finish, or reset sync on this Mac to start over.")
        #expect(try current.read(.recoveryCandidate) == a)
        return try #require(model.status.candidateReset)
    }
    let stale = try await refuseB()
    try sync.recoveryCandidate { saved in
        #expect(saved == a)
        return ((), a)
    }
    #expect(throws: (any Error).self) { try sync.resetSync(stale) }
    let changed = try await refuseB()
    try current.save(Data([3]), as: .recoveryCandidate)
    #expect(throws: (any Error).self) { try sync.resetSync(changed) }
    #expect(try current.read(.recoveryCandidate) == Data([3]))
    try current.save(a, as: .recoveryCandidate)
    let reset = try await refuseB()
    current.interrupt = .recoveryCandidate
    #expect(throws: (any Error).self) { try sync.resetSync(reset) }
    #expect(try db.pendingSyncReset() != nil)
    current.interrupt = nil
    let restarted = WorkspaceSync(store: db, path: path, platform: pins, slot: current, resetKeys: keys, installed: {})
    let result: Result<Void, Error> = await withCheckedContinuation { done in
        restarted.perform({ try $0.recoveryCandidate { saved in
            #expect(saved == nil)
            return ((), b)
        } }) { done.resume(returning: $0) }
    }
    try result.get()
    #expect(try db.pendingSyncReset() == nil)
    #expect(try current.read(.recoveryCandidate) == b)
}

@Test(arguments: [9, 10])
@MainActor func schemaUpdateCleansBothOldAccountsAndOffersSetup(version: Int) async throws {
    let root = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("local.sqlite").path
    let accounts = SyncAccounts(path: path)
    #expect(accounts.current == accounts.base + "-v11")
    #expect(accounts.legacy == [accounts.base, accounts.base + "-v9"])
    let current = LegacyItems()
    current.items.removeAll()
    let pins = MemorySlot(accounts.current)
    let legacy = accounts.legacy.map { LegacySyncSlot(credentials: LegacyItems(), pins: MemorySlot($0)) }
    _ = try WorkspaceStore.openSyncPinsFixture(path: path, platform: legacy[1].pins)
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
    try pins.pinAdvance(expected: nil, next: Data([11]))
    try current.save(Data([11]))
    #expect(pins.removeLegacySync(backup: nil))
    #expect(try pins.pinRead() == Data([11]))
    #expect(try current.read() == Data([11]))
    try pins.removePins()
}
