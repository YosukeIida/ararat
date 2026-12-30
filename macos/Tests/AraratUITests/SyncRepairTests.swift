import AppKit
import Foundation
import SQLite3
import SwiftUI
import Testing
@testable import AraratKit
@testable import AraratUI

private let group = try! fixtureGroup()
private let interrupted = CoreError.Store(message: "Interrupted")
private let lockedKeychain = CoreError.Store(message: "Could not read sync credentials (-25308).")

private final class RepairLog: @unchecked Sendable {
    private let lock = NSLock()
    private var names: [String] = []
    private var stop: String?
    var events: [String] { lock.withLock { names } }
    func interrupt(at name: String) { lock.withLock { stop = name } }
    func record(_ name: String) throws {
        try lock.withLock {
            if stop == name { stop = nil; throw interrupted }
            names.append(name)
        }
    }
}

private final class RepairStore: WorkspaceStore, @unchecked Sendable {
    var log: RepairLog?
    var pollError: CoreError?
    var reviewError: CoreError?
    var onCheck: (() -> Void)?
    var retirement: [Result<Bool, CoreError>] = []
    override func replicaRetired() throws -> Bool {
        if retirement.count > 1 { return try retirement.removeFirst().get() }
        return try retirement.first?.get() ?? super.replicaRetired()
    }
    private let lock = NSLock()
    private var count = 0
    private var onMain = false
    var checks: Int { lock.withLock { count } }
    var checkedOnMain: Bool { lock.withLock { onMain } }

    override func replicaDamage(credentials: Data?) throws -> SyncLocalDamage? {
        lock.withLock { count += 1; onMain = onMain || Thread.isMainThread }
        onCheck?()
        return try super.replicaDamage(credentials: credentials)
    }
    override func repairReplica(credentials: Data?, approved: SyncLocalDamage) throws -> Bool {
        try log?.record("database")
        return try super.repairReplica(credentials: credentials, approved: approved)
    }
    override func replicaRotationStatus(bytes: Data) throws -> SyncReplicaRotation {
        if pollError != nil { return .idle }
        return try super.replicaRotationStatus(bytes: bytes)
    }
    override func replaceReplicaWriter(credentials: Data, review: SyncReplacementReview, platform: SyncPlatform) throws -> Data {
        if let reviewError { throw reviewError }
        return try super.replaceReplicaWriter(credentials: credentials, review: review, platform: platform)
    }
    override func scheduleReplica(bytes: Data, platform: SyncPlatform, resumed: Bool) throws -> UInt64? {
        if pollError != nil { return nil }
        return try super.scheduleReplica(bytes: bytes, platform: platform, resumed: resumed)
    }
    override func runReplicaSync(bytes: Data, platform: SyncPlatform, periodic: Bool, flush: Bool) throws -> SyncReplicaCycle {
        if let pollError { throw pollError }
        return try super.runReplicaSync(bytes: bytes, platform: platform, periodic: periodic, flush: flush)
    }
    override func reviewReplicaReplacement(credentials: Data, platform: SyncPlatform) throws -> SyncReplacementReview {
        if let reviewError { throw reviewError }
        return try super.reviewReplicaReplacement(credentials: credentials, platform: platform)
    }
}

private final class RepairSlot: SyncCredentialSlot, @unchecked Sendable {
    private let lock = NSLock()
    private var items: [SyncCredentialItem: Data] = [:]
    private var failure: CoreError?
    private var failing: SyncCredentialItem?
    var log: RepairLog?
    func fail(_ error: CoreError?, only item: SyncCredentialItem? = nil) { lock.withLock { failure = error; failing = item } }
    func contains(_ item: SyncCredentialItem) -> Bool { lock.withLock { items[item] != nil } }
    func read(_ item: SyncCredentialItem) throws -> Data? {
        try lock.withLock {
            if let failure, failing == nil || failing == item { throw failure }
            return items[item]
        }
    }
    func save(_ data: Data, as item: SyncCredentialItem) throws { lock.withLock { items[item] = data } }
    func remove(_ item: SyncCredentialItem) throws {
        try log?.record(item.rawValue)
        lock.withLock { items[item] = nil }
    }
}

private enum Break: String, CaseIterable, Sendable {
    case pin, anchor, keys, outbox, image, database

    var kind: SyncLocalDamage {
        switch self {
        case .pin, .anchor: .position
        case .keys, .outbox: .membership
        case .image, .database: .state
        }
    }
}

@MainActor private final class RepairMac {
    let path: String
    let platform: MemorySlot
    let slot = RepairSlot()
    let log = RepairLog()
    var store: RepairStore
    var sync: WorkspaceSync
    var model: SyncSettingsModel
    var seen: [String] = []
    let tabs: [String]
    let edits: UInt64

    init(_ damage: Break? = nil, prepare: (RepairMac) throws -> Void = { _ in }) throws {
        path = try testTemporaryDirectory().appendingPathComponent("workspace.sqlite").path
        platform = MemorySlot(path)
        let fixture = try WorkspaceStore.openReplicaFixture(path: path, platform: platform)
        store = RepairStore(unsafeFromHandle: fixture.uniffiCloneHandle())
        _ = try store.createSpaceInProfile(windowId: "w", name: "Unsent", spaceId: "unsent", directory: "Default")
        edits = try store.replicaPending().edits
        tabs = store.snapshot(windowId: "w").spaces.map(\.id)
        sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        model = SyncSettingsModel(sync: sync)
        platform.recoverySlot = slot
        try slot.save(group)
        if let damage { try apply(damage) }
        try prepare(self)
        try reopen()
    }

    func apply(_ damage: Break) throws {
        switch damage {
        case .pin:
            var pin = try #require(try platform.pinRead())
            pin[pin.startIndex] ^= 1
            try platform.pinAdvance(expected: platform.pinRead(), next: pin)
        case .anchor: try edit("UPDATE sync_replica SET anchor=X'00'")
        case .keys: try slot.remove(.group)
        case .outbox: try edit("UPDATE sync_outbox SET intent=X'00' WHERE status='state'")
        case .image: try edit("UPDATE sync_replica SET image=X'00'")
        case .database: try edit("DELETE FROM sync_replica")
        }
    }

    func edit(_ sql: String) throws {
        var database: OpaquePointer?
        defer { sqlite3_close(database) }
        try #require(sqlite3_open(path, &database) == SQLITE_OK)
        sqlite3_busy_timeout(database, 5000)
        try #require(sqlite3_exec(database, sql, nil, nil, nil) == SQLITE_OK)
        try #require(sqlite3_changes(database) > 0)
    }

    func reopen() throws {
        model.detach()
        let opened = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
        store = RepairStore(unsafeFromHandle: opened.uniffiCloneHandle())
        store.log = log
        slot.log = log
        platform.onRemovePins = { [log] in try log.record("pin") }
        sync = WorkspaceSync(store: store, path: path, platform: platform, slot: slot, installed: {})
        model = SyncSettingsModel(sync: sync)
        model.attach()
    }

    func perform(_ action: @escaping @Sendable (WorkspaceSync) throws -> Void) async -> Error? {
        await withCheckedContinuation { done in
            sync.perform(action) { result in
                if case .failure(let error) = result { done.resume(returning: error) } else { done.resume(returning: nil) }
            }
        }
    }

    func tick() async { _ = await perform { $0.tick(force: true) } }

    func shown(_ id: String) -> String? {
        let screen = SyncSettingsModel(sync: sync)
        screen.status = model.status
        return shown(id, in: SyncSettingsPane(model: screen))
    }

    func shown(_ id: String, in root: some View) -> String? {
        func find(_ view: NSView) -> String? {
            if let marker = view as? SettingsMarkerView, marker.identifier?.rawValue == id { return marker.text ?? "" }
            return view.subviews.compactMap(find).first
        }
        let host = NSHostingView(rootView: root)
        host.frame = NSRect(x: 0, y: 0, width: 700, height: 1600)
        host.layoutSubtreeIfNeeded()
        return find(host)
    }

    func expectNextScreen(_ damage: Break) throws {
        #expect(model.status.damage == nil && shown("sync-repair") == nil)
        #expect(store.snapshot(windowId: "w").spaces.map(\.id) == tabs)
        switch damage {
        case .pin:
            #expect(model.status.restoredWriter?.pinsSurvived == false && shown("sync-review-replacement") != nil)
            #expect(try slot.read(.group) == group)
            #expect(try store.replicaPending().edits == edits)
        case .anchor:
            #expect(model.status.active && model.status.restoredWriter == nil)
            #expect(try slot.read(.group) == group && platform.pinRead() != nil)
            #expect(try store.replicaPending().edits == edits)
        case .keys, .outbox:
            #expect(model.status.error == WorkspaceSyncStatus.keysMissing && model.status.canRejoin)
            #expect(shown("sync-join") != nil && shown("sync-phrase") != nil && shown("sync-create") == nil)
        case .image, .database:
            #expect(model.status.connectionStatus == "Sync is off" && model.status.canSetUp)
            #expect(shown("sync-join") != nil && shown("sync-phrase") != nil && !store.replicaActive())
        }
        if damage.kind != .position {
            for item in SyncCredentialItem.allCases { #expect(try slot.read(item) == nil) }
        }
        if damage != .anchor { #expect(try platform.pinRead() == nil) }
    }
}

private let keyOrder = ["recoveryCandidate", "replacement", "rotation", "group", "rejoin"]

@Test(arguments: Break.allCases) @MainActor
private func repairRemovesOnlyTheDamagedParts(_ damage: Break) async throws {
    let mac = try RepairMac(damage) { mac in
        for item in [SyncCredentialItem.rotation, .replacement, .recoveryCandidate] { try mac.slot.save(Data([1]), as: item) }
    }
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.damage == damage.kind)
    #expect(mac.model.status.connectionStatus == "Sync can’t continue on this Mac")
    #expect(mac.shown("sync-repair") == damage.kind.message && mac.shown("sync-error") == nil)
    #expect(mac.log.events.isEmpty)
    let kind = damage.kind
    #expect(await mac.perform { try $0.repairSync(kind) } == nil)
    #expect(mac.log.events == (damage == .anchor ? ["database"] : damage == .pin ? ["database", "pin"] : keyOrder + ["database", "pin"]))
    if damage == .pin || damage == .anchor {
        for item in [SyncCredentialItem.rotation, .replacement, .recoveryCandidate] { #expect(try mac.slot.read(item) == Data([1])) }
    }
    try mac.expectNextScreen(damage)
    for _ in 0..<3 { await mac.tick() }
    try mac.expectNextScreen(damage)
    #expect(!mac.store.checkedOnMain)
}

@Test(arguments: [Break.pin, .keys, .outbox, .image, .database], keyOrder + ["database", "pin"]) @MainActor
private func interruptedRepairOffersTheSameActionAgain(_ damage: Break, stage: String) async throws {
    if damage == .pin && keyOrder.contains(stage) { return }
    let mac = try RepairMac(damage)
    defer { mac.model.detach() }
    await mac.tick()
    let kind = damage.kind
    #expect(mac.model.status.damage == kind)
    mac.log.interrupt(at: stage)
    #expect(await mac.perform { try $0.repairSync(kind) } != nil)
    #expect(mac.model.status.damage == kind)
    try mac.reopen()
    await mac.tick()
    #expect(mac.model.status.damage == kind && mac.shown("sync-repair") != nil)
    #expect(await mac.perform { try $0.repairSync(kind) } == nil)
    try mac.expectNextScreen(damage)
}

@Test(arguments: [SyncCredentialItem.replicaRecovery, .pairing], [Break.keys, .database]) @MainActor
private func repairStaysOutOfRecoveryAndPairing(_ item: SyncCredentialItem, damage: Break) async throws {
    let kind = damage.kind
    func begin(_ mac: RepairMac) throws {
        if item == .replicaRecovery { try mac.slot.recoverySave(expected: nil, next: Data([9])) }
        else {
            try mac.slot.save(Data([9]), as: item)
            if mac.slot.contains(.group) { try mac.slot.remove(.group) }
        }
    }
    let mac = try RepairMac(damage, prepare: begin)
    defer { mac.model.detach() }
    let pin = try mac.platform.pinRead()
    for _ in 0..<2 { await mac.tick() }
    #expect(mac.model.status.damage == nil && mac.store.checks == 0 && mac.shown("sync-repair") == nil)
    #expect(await mac.perform { try $0.repairSync(kind) } != nil)

    let late = try RepairMac(damage)
    defer { late.model.detach() }
    await late.tick()
    #expect(late.model.status.damage == kind)
    try begin(late)
    let events = late.log.events
    let checks = late.store.checks
    _ = await late.perform { try $0.repairSync(kind) }
    #expect(late.model.status.damage == nil && late.store.checks == checks)
    #expect(mac.log.events.isEmpty && late.log.events == events)
    #expect(try mac.slot.read(item) != nil && late.slot.read(item) != nil && late.platform.pinRead() != nil)
    #expect(try mac.platform.pinRead() == pin)
}

@Test(arguments: ["recovery", "plan", "pairing", "signing"]) @MainActor
private func unreadableSyncRecordsShowBackupInstructions(_ record: String) async throws {
    let mac = try RepairMac(record == "pairing" ? .database : nil) { mac in
        switch record {
        case "pairing":
            try mac.slot.remove(.group)
            try mac.slot.save(Data([9]), as: .pairing)
        case "plan": try mac.slot.recoverySave(expected: nil, next: Data([9]))
        case "recovery": try mac.slot.save(Data([9]), as: .replicaRecovery)
        default:
            let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
            var keys = try #require(JSONSerialization.jsonObject(with: saved.credentials) as? [String: Any])
            keys["signing"] = [44] + Array(repeating: 45, count: 31)
            let changed = WorkspaceSync.SavedGroup(credentials: try JSONSerialization.data(withJSONObject: keys),
                                                   backup: "", creator: false, replica: true)
            try mac.slot.save(JSONEncoder().encode(changed))
        }
    }
    defer { mac.model.detach() }
    let pin = try mac.platform.pinRead()
    let items: [SyncCredentialItem] = [.group, .replicaRecovery, .pairing]
    let saved = try items.map { try mac.slot.read($0) }
    await mac.tick()
    let message = try #require(mac.shown("sync-error"))
    #expect(message.contains("sync data") && message.contains("spaces and tabs"))
    #expect(message.contains("backup of this Mac") && message.contains("github.com/YosukeIida/ararat/issues"))
    #expect(message.contains("Don’t include your recovery phrase."))
    #expect(mac.shown("sync-repair") == nil && mac.log.events.isEmpty)
    #expect(try mac.platform.pinRead() == pin)
    let after = try items.map { try mac.slot.read($0) }
    #expect(after == saved)
    #expect(mac.store.snapshot(windowId: "w").spaces.map(\.id) == mac.tabs)
}

@Test(arguments: ["keys", "group", "pin"], [Break.pin, .keys, .image, .database]) @MainActor
private func lockedKeychainOffersNoRepair(_ locked: String, damage: Break) async throws {
    func lock(_ mac: RepairMac, _ error: CoreError?) {
        switch locked {
        case "pin": mac.platform.pinFailure = error
        case "keys": mac.slot.fail(error)
        default: mac.slot.fail(error, only: SyncCredentialItem(rawValue: locked))
        }
    }
    let kind = damage.kind
    let mac = try RepairMac(damage)
    defer { mac.model.detach() }
    lock(mac, lockedKeychain)
    for _ in 0..<2 { await mac.tick() }
    if locked == "pin", damage == .pin { #expect(mac.shown("sync-error")?.contains("sync data in Keychain") == true) }
    #expect(mac.shown("sync-error")?.contains("backup of this Mac") != true)
    #expect(mac.model.status.damage == nil && mac.shown("sync-repair") == nil)
    lock(mac, nil)
    await mac.tick()
    #expect(mac.model.status.damage == kind)
    lock(mac, lockedKeychain)
    #expect(await mac.perform { try $0.repairSync(kind) } != nil)
    #expect(mac.model.status.damage == nil && mac.log.events.isEmpty)
    lock(mac, nil)
    await mac.tick()
    #expect(mac.model.status.damage == kind)
}

@Test(arguments: [
    CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork),
    .Sync(message: "Relay returned HTTP 429", kind: .relayBusy(retryAfter: 1)),
    .Sync(message: "Database is busy", kind: .temporaryDatabase),
    .Store(message: "Relay returned HTTP 409"),
]) @MainActor
private func networkFailuresSkipTheCheck(_ error: CoreError) async throws {
    let mac = try RepairMac(.image)
    defer { mac.model.detach() }
    mac.store.pollError = error
    await mac.tick()
    #expect(mac.model.status.error == error.storeMessage)
    #expect(mac.shown("sync-error")?.contains("backup of this Mac") != true)
    #expect(mac.store.checks == 0 && mac.model.status.damage == nil)
}

@Test(arguments: ["Invalid sync signature", "Damaged sync journal", "Restored sync writer"]) @MainActor
private func forgedRepliesOfferNoRepair(_ message: String) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    mac.store.pollError = .Store(message: message)
    await mac.tick()
    #expect(mac.store.checks == 1 && mac.model.status.damage == nil && mac.shown("sync-repair") == nil)
    #expect((mac.model.status.restoredWriter != nil) == (SyncIssue(message) == .restored))
    #expect(await mac.perform { try $0.repairSync(.position) } != nil)
    #expect(mac.log.events.isEmpty)
}

@Test @MainActor
private func forgedRelayBodyOffersNoRepair() async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    mac.platform.relay = { _ in SyncHttpResponse(retryAfter: nil, status: 200, body: Data([0x80])) }
    await mac.tick()
    #expect(mac.model.status.error != nil && mac.model.status.damage == nil)
    #expect(try mac.slot.read(.group) == group && mac.platform.pinRead() != nil)
}

@Test @MainActor
private func changedDamageNeedsANewConfirmation() async throws {
    let mac = try RepairMac(.pin)
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.damage == .position)
    try mac.apply(.image)
    _ = await mac.perform { try $0.repairSync(.position) }
    #expect(mac.model.status.damage == .state && mac.log.events.isEmpty)
    #expect(await mac.perform { try $0.repairSync(.position) } != nil)
    #expect(mac.log.events.isEmpty)
    #expect(try mac.slot.read(.group) == group && mac.platform.pinRead() != nil)
}

@Test @MainActor
private func failedReplacementChecksLocalData() async throws {
    let mac = try RepairMac { try $0.platform.removePins() }
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.restoredWriter != nil)
    mac.store.reviewError = .Sync(message: "Relay request failed", kind: .temporaryNetwork)
    let checks = mac.store.checks
    #expect(await mac.perform { _ = try $0.reviewReplacement() } != nil)
    #expect(mac.store.checks == checks && mac.model.status.damage == nil)
    try mac.apply(.image)
    mac.store.reviewError = .Store(message: "Invalid saved sync state")
    #expect(await mac.perform { _ = try $0.reviewReplacement() } is WorkspaceSync.ReplacementRequired)
    #expect(mac.model.status.damage == .state && mac.shown("sync-repair") != nil)
}

@Test(arguments: ["launch", "identity", "resume"]) @MainActor
private func approvedReplacementChecksLocalData(_ stage: String) async throws {
    let mac = try RepairMac { mac in
        var saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
        let id = try syncCredentialDevice(bytes: saved.credentials)
        saved.replacement = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: id, newDevice: Data(repeating: 7, count: 32),
            candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
        try mac.slot.save(JSONEncoder().encode(saved))
        if stage == "launch" { try mac.apply(.image) }
    }
    defer { mac.model.detach() }
    await mac.tick()
    if stage != "launch" {
        #expect(mac.model.status.replacing && mac.model.status.damage == nil)
        if stage == "identity" { try mac.apply(.image) } else {
            try mac.apply(.pin)
            mac.store.reviewError = .Store(message: "Invalid saved sync state")
        }
        #expect(await mac.perform { try $0.resumeReplacement() } is WorkspaceSync.ReplacementRequired)
    }
    #expect(mac.model.status.damage == (stage == "resume" ? .position : .state))
    #expect(mac.shown("sync-repair") != nil)
}

@Test @MainActor
private func repairKeepsTheKeysOfAFinishedRejoin() async throws {
    let mac = try RepairMac(.pin) { mac in
        try mac.slot.save(group, as: .rejoin)
        try mac.slot.save(Data([1]))
    }
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.damage == .position)
    #expect(await mac.perform { try $0.repairSync(.position) } == nil)
    let kept = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: #require(try mac.slot.read(.group)))
    let expected = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
    #expect(try kept.credentials == expected.credentials && mac.slot.read(.rejoin) == nil)
    #expect(mac.model.status.restoredWriter != nil && mac.model.status.damage == nil)
}

@Test @MainActor
private func cancelledPairingDoesNotMeanThisMacWasRemoved() async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    try mac.recordMovedPairing()
    try mac.platform.removePins()
    await mac.tick()
    #expect(mac.model.status.restoredWriter != nil && !mac.model.status.canRejoin)
    #expect(mac.shown("sync-error") == nil)
    #expect(try mac.slot.read() == group)
    #expect(mac.store.snapshot(windowId: "w").spaces.map(\.id) == mac.tabs)
}

private extension RepairMac {
    func recordMovedPairing() throws {
        let credentials = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group).credentials
        let id = try syncCredentialDevice(bytes: credentials).map { String(format: "%02x", $0) }.joined()
        let proof = "829820" + String(repeating: "00", count: 32) + "80"
        try edit("INSERT INTO sync_retirement VALUES(1, X'\(id)', X'\(proof)')")
    }
}

@Test(arguments: ["both", "group", "different"]) @MainActor
private func recoveryAfterKeysReturn(_ returned: String) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    try mac.recordMovedPairing()
    try mac.slot.remove(.group)
    try mac.slot.recoverySave(expected: nil, next: Data([9]))
    if returned == "group" { try mac.platform.removePins() }
    let data = returned == "different" ? Data([0]) : group
    try mac.slot.save(data)
    try mac.reopen()
    await mac.tick()
    #expect(try mac.slot.read() == data)
    #expect(try mac.slot.recoveryRead() == Data([9]))
    if returned == "different" {
        #expect(throws: (any Error).self) { try mac.slot.recoverySave(expected: Data([9]), next: Data([10])) }
    } else {
        try mac.slot.recoverySave(expected: Data([9]), next: Data([10]))
        #expect(try mac.slot.recoveryRead() == Data([10]))
    }
    #expect(mac.store.snapshot(windowId: "w").spaces.map(\.id) == mac.tabs)
}

@Test @MainActor
private func cancelPairingBeforeTheRosterArrivesKeepsTheOriginalKeys() async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    let pin = try mac.platform.pinRead()
    let credentials = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group).credentials
    let pending = try WorkspaceSync.approvedPair(
        deployment: syncCredentialDeployment(bytes: credentials), rendezvous: Data(count: 16),
        device: SyncDeviceAction.generate(), reservation: SyncReservedPairing(slot: Data(count: 16), expires: 400, now: 100),
        message: Data([1]), backup: mac.path + ".backup")
    try mac.slot.save(pending, as: .pairing)
    await mac.tick()
    #expect(mac.shown("sync-cancel-pairing") != nil)
    #expect(try mac.slot.read(.pairing) == pending)
    #expect(await mac.perform { try $0.cancelPairing() } == nil)
    #expect(try mac.slot.read() == group && mac.platform.pinRead() == pin)
    #expect(!mac.slot.contains(.pairing))
    #expect(try mac.store.replicaPending().edits == mac.edits)
}

@Test(arguments: ["both", "group", "pin", "restart", "changed"]) @MainActor
private func cancelPairingAfterKeysReturn(_ returned: String) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    try mac.recordMovedPairing()
    mac.serveRetirement(nil)
    var joining = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
    var keys = try #require(JSONSerialization.jsonObject(with: joining.credentials) as? [String: Any])
    keys["signing"] = [Int](repeating: 9, count: 32)
    joining.credentials = try JSONSerialization.data(withJSONObject: keys)
    joining.backup = mac.path + ".backup"
    try mac.slot.save(JSONEncoder().encode(joining), as: .rejoin)
    if returned == "pin" { try mac.slot.remove(.group) }
    if returned == "group" { try mac.platform.removePins() }
    let pin = try mac.platform.pinRead()
    let original = try mac.slot.read()
    let events = mac.log.events
    await mac.tick()
    #expect(mac.shown("sync-cancel-pairing") != nil && !mac.model.status.setupAvailable)
    #expect(mac.shown("sync-error")?.contains("Cancel Pairing") == true)
    #expect(mac.slot.contains(.rejoin) && mac.log.events == events)
    if returned == "restart" || returned == "changed" {
        mac.log.interrupt(at: "rejoin")
        #expect(await mac.perform { try $0.cancelPairing() } != nil)
        if returned == "changed" {
            keys["signing"] = [Int](repeating: 10, count: 32)
            joining.credentials = try JSONSerialization.data(withJSONObject: keys)
            try mac.slot.save(JSONEncoder().encode(joining), as: .rejoin)
        }
        try mac.reopen()
        await mac.tick()
        if returned == "changed" {
            #expect(mac.slot.contains(.rejoin) && !mac.slot.contains(.pairing))
            await mac.tick()
            #expect(mac.shown("sync-cancel-pairing") != nil)
            #expect(await mac.perform { try $0.cancelPairing() } == nil)
        }
    } else {
        #expect(await mac.perform { try $0.cancelPairing() } == nil)
    }
    await mac.tick()
    #expect(!mac.slot.contains(.rejoin) && !mac.slot.contains(.pairing))
    #expect(try mac.slot.read() == original && mac.platform.pinRead() == pin)
    #expect(mac.store.snapshot(windowId: "w").spaces.map(\.id) == mac.tabs)
    switch returned {
    case "group": #expect(mac.model.status.restoredWriter != nil)
    case "pin": #expect(mac.model.status.damage == .membership)
    default:
        #expect(mac.model.status.active && !mac.model.status.canRejoin)
        #expect(try mac.store.replicaPending().edits == mac.edits)
    }
}

private let retirementNotice = Data(hex: "8285756172617261742d73796e632f76312f7265746972657268747470733a2f2f72656c61792e74657374502b2b2b2b2b2b2b2b2b2b2b2b2b2b2b2b502a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2af6584041a20a235435720eba6f62e68c488e44556fc40cfcf1a6781c5f586c25f147f0149c928bd30dea6be787e7d542f2e9b0d341e36262d813129a886b8ccfbecf07")

private extension Data {
    init(hex: String) {
        self.init(stride(from: 0, to: hex.count, by: 2).map { at in
            let start = hex.index(hex.startIndex, offsetBy: at)
            return UInt8(hex[start..<hex.index(start, offsetBy: 2)], radix: 16)!
        })
    }
}

private extension RepairMac {
    func serveRetirement(_ notice: Data?) {
        platform.relay = { request in
            guard request.url.contains("/v1/retired/") else { throw CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork) }
            return SyncHttpResponse(retryAfter: nil, status: notice == nil ? 404 : 200, body: notice ?? Data())
        }
    }

    func joinNewGroup() throws {
        var joining = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
        var keys = try #require(JSONSerialization.jsonObject(with: joining.credentials) as? [String: Any])
        keys["signing"] = [Int](repeating: 9, count: 32)
        keys["generation"] = [Int](repeating: 44, count: 16)
        joining.credentials = try JSONSerialization.data(withJSONObject: keys)
        joining.backup = path + ".backup"
        try slot.save(JSONEncoder().encode(joining), as: .rejoin)
    }
}

@Test(arguments: ["none", "replaced", "cancelled"], [false, true]) @MainActor
private func rejoiningAfterTheGroupRetiredContinuesOnRelaunch(_ history: String, cancel: Bool) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    if history == "replaced" { try mac.edit("INSERT INTO sync_retirement VALUES(1, zeroblob(32), X'80')") }
    if history == "cancelled" { try mac.recordMovedPairing() }
    mac.serveRetirement(retirementNotice)
    try mac.joinNewGroup()
    try mac.reopen()
    if cancel {
        let error = await mac.perform { try $0.cancelPairing() }
        #expect(error == nil && !mac.slot.contains(.rejoin))
        return
    }
    await mac.tick()
    #expect(mac.model.status.setupAvailable && mac.shown("sync-error") == nil)
}

@Test(arguments: [false, true], [false, true]) @MainActor
private func pairingWithANewGroupRetriesWhileOffline(_ cancelled: Bool, busy: Bool) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    if cancelled { try mac.recordMovedPairing() }
    try mac.slot.save(mac.approvedPair(), as: .pairing)
    if busy { mac.platform.retryAfter = 60 }
    try mac.reopen()
    await mac.tick()
    let expected = busy ? "The sync server is busy. Please retry later." : "Can’t reach the sync server. Check your internet connection and try syncing again."
    #expect(mac.shown("sync-error") == expected)
    if busy { #expect(mac.model.status.retryAt != nil) }
    #expect(mac.slot.contains(.pairing) && mac.shown("sync-cancel-pairing") != nil)
}

@Test @MainActor
private func returnedKeysWaitAMinuteBetweenAutomaticRetirementChecks() async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    try mac.recordMovedPairing()
    try mac.joinNewGroup()
    let checks = RepairLog()
    mac.platform.relay = { request in
        if request.url.contains("/v1/retired/") { try checks.record("retired") }
        return SyncHttpResponse(retryAfter: nil, status: 404, body: Data())
    }
    let start = ContinuousClock.now
    for i in 0..<12 { _ = await mac.perform { $0.tick(now: start + .seconds(5 * i)) } }
    #expect(mac.model.status.error == WorkspaceSyncStatus.keysReturned)
    #expect(checks.events.count == 1)
    _ = await mac.perform { $0.tick(now: start + .seconds(60)) }
    #expect(checks.events.count == 2)
    await mac.tick()
    #expect(checks.events.count == 3)
    #expect(await mac.perform { try $0.cancelPairing() } == nil)
}

@Test(arguments: ["offline", "500", "401", "403", "426", "429", "forged"]) @MainActor
private func returnedKeysCanBeKeptWhenTheRetirementCheckFails(_ failure: String) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    try mac.recordMovedPairing()
    try mac.joinNewGroup()
    mac.platform.relay = { _ in
        if failure == "offline" { throw CoreError.Sync(message: "Relay request failed", kind: .temporaryNetwork) }
        if failure == "forged" {
            return SyncHttpResponse(retryAfter: nil, status: 200, body: retirementNotice.dropLast() + [0])
        }
        return SyncHttpResponse(retryAfter: 60, status: UInt16(failure)!, body: Data())
    }
    let pin = try mac.platform.pinRead()
    try mac.reopen()
    await mac.tick()
    #expect(mac.shown("sync-error") != nil)
    #expect(mac.slot.contains(.rejoin) && mac.shown("sync-cancel-pairing") != nil)
    #expect(await mac.perform { try $0.cancelPairing() } == nil)
    #expect(!mac.slot.contains(.rejoin) && !mac.slot.contains(.pairing))
    #expect(try mac.slot.read() == group && mac.platform.pinRead() == pin)
    #expect(try mac.store.replicaPending().edits == mac.edits)
}

private extension RepairMac {
    func approvedPair() throws -> Data {
        let joining = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: slot.read(.rejoin) ?? group)
        let device = Data(repeating: 9, count: 32) + Data(repeating: 44, count: 32)
        return try WorkspaceSync.approvedPair(
            deployment: syncCredentialDeployment(bytes: joining.credentials), rendezvous: Data(count: 16),
            device: SyncDeviceAction.restorePairingCredential(bytes: device),
            reservation: SyncReservedPairing(slot: Data(count: 16), expires: 400, now: 100),
            message: Data([1]), backup: path + ".backup")
    }
}

private enum JoinStage: String, CaseIterable, Sendable { case waiting, admitted, saving, reviewing }

@Test(arguments: JoinStage.allCases, ["both", "group", "pin"]) @MainActor
private func cancellingAnyStageKeepsWhatReturned(_ stage: JoinStage, _ returned: String) async throws {
    for interruption in [nil, "rejoin", "pairing"] {
        let mac = try RepairMac()
        defer { mac.model.detach() }
        if stage != .waiting { try mac.recordMovedPairing() }
        if stage == .saving || stage == .reviewing { try mac.joinNewGroup() }
        if stage != .reviewing { try mac.slot.save(mac.approvedPair(), as: .pairing) }
        if returned == "pin" { try mac.slot.remove(.group) }
        if returned == "group" { try mac.platform.removePins() }
        let pin = try mac.platform.pinRead()
        let original = try mac.slot.read()
        mac.serveRetirement(nil)
        await mac.tick()
        #expect(mac.shown("sync-cancel-pairing") != nil)
        #expect(mac.shown("sync-error")?.contains("Cancel Pairing") == true)
        mac.platform.relay = nil
        if let interruption { mac.log.interrupt(at: interruption) }
        let first = await mac.perform { try $0.cancelPairing() }
        if first != nil {
            try mac.reopen()
            await mac.tick()
        }
        #expect(!mac.slot.contains(.rejoin) && !mac.slot.contains(.pairing))
        #expect(try mac.slot.read() == original && mac.platform.pinRead() == pin)
        await mac.tick()
        #expect(mac.store.snapshot(windowId: "w").spaces.map(\.id) == mac.tabs)
        switch returned {
        case "group": #expect(mac.model.status.restoredWriter != nil && !mac.model.status.canRejoin)
        case "pin": #expect(mac.model.status.damage == .membership)
        default: #expect(try mac.model.status.active && mac.store.replicaPending().edits == mac.edits)
        }
    }
}

@Test(arguments: [8, 12]) @MainActor
private func restoringADatabaseFromBeforeSyncCanSetUpAgain(version: Int) async throws {
    let mac = try RepairMac()
    defer { mac.model.detach() }
    let pin = try mac.platform.pinRead()
    let path = try testTemporaryDirectory().appendingPathComponent("restored.sqlite").path
    let platform = MemorySlot(path)
    do {
        let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
        _ = try store.createSpaceInProfile(windowId: "w", name: "Kept", spaceId: "kept", directory: "Default")
    }
    try SyncPinsCheck.execute(path, "PRAGMA user_version = \(version)")
    try platform.pinAdvance(expected: nil, next: #require(pin))
    let store = try WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: platform)
    let sync = WorkspaceSync(store: store, path: path, platform: platform, slot: mac.slot, installed: {})
    let model = SyncSettingsModel(sync: sync)
    model.attach()
    defer { model.detach() }
    func perform(_ action: @escaping @Sendable (WorkspaceSync) throws -> Void) async -> Error? {
        await withCheckedContinuation { done in
            sync.perform(action) { result in
                if case .failure(let error) = result { done.resume(returning: error) } else { done.resume(returning: nil) }
            }
        }
    }
    _ = await perform { $0.tick(force: true) }
    #expect(model.status.damage == .state)
    #expect(try mac.slot.read() == group && platform.pinRead() == pin)
    #expect(await perform { try $0.repairSync(.state) } == nil)
    #expect(try mac.slot.read() == nil && platform.pinRead() == nil)
    #expect(model.status.canSetUp && model.status.connectionStatus == "Sync is off")
    let deployment = try syncCredentialDeployment(bytes: JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group).credentials)
    #expect(await perform { _ = try $0.prepareCreate(deployment: deployment, choices: "{}") } == nil)
    let join = await perform { try $0.joinPair(link: "", code: "") } as? CoreError
    #expect(join != nil && join?.storeMessage?.contains("already has sync credentials") == false)
    #expect(store.snapshot(windowId: "w").spaces.contains { $0.id == "kept" })
}

@Test @MainActor
private func rejoiningWithoutAPinSkipsTheCheck() async throws {
    let mac = try RepairMac(.outbox) { mac in
        try mac.slot.save(group, as: .rejoin)
        try mac.slot.remove(.group)
        try mac.platform.removePins()
    }
    defer { mac.model.detach() }
    for _ in 0..<2 { await mac.tick() }
    #expect(mac.store.checks == 0 && mac.model.status.damage == nil)
    #expect(try mac.slot.read(.rejoin) == group)
}

@Test @MainActor
private func removedMacKeepsItsNewKeysWhileRejoining() async throws {
    let mac = try RepairMac(.outbox) { try $0.slot.save(group, as: .rejoin) }
    defer { mac.model.detach() }
    mac.store.retirement = [.failure(.Store(message: "Invalid saved sync state")), .success(true)]
    await mac.tick()
    #expect(mac.model.status.error == "Invalid saved sync state")
    #expect(mac.store.checks == 0 && mac.model.status.damage == nil)
    #expect(try mac.slot.read(.rejoin) == group)
}

@Test @MainActor
private func missingDatabaseIsFoundBeforeSyncIsOff() async throws {
    let mac = try RepairMac(.database) { try $0.slot.remove(.group) }
    defer { mac.model.detach() }
    var titles: [String] = []
    let observation = mac.model.$status.sink { titles.append($0.connectionStatus) }
    defer { observation.cancel() }
    _ = await mac.perform { _ in }
    try await waitUntil { mac.model.status.damage == .state }
    #expect(!titles.contains("Sync is off") && !mac.model.status.canSetUp)
}

@Test @MainActor
private func checkingIsShownWhileTheDataIsRead() async throws {
    let mac = try RepairMac(.image)
    defer { mac.model.detach() }
    let resume = DispatchSemaphore(value: 0)
    mac.store.onCheck = { _ = resume.wait(timeout: .now() + 10) }
    mac.sync.perform({ $0.tick(force: true) }) { _ in }
    try await waitUntil { mac.model.status.connectionStatus == "Checking sync data on this Mac…" }
    #expect(mac.store.checks == 1 && mac.model.status.damage == nil)
    resume.signal()
    try await waitUntil { mac.model.status.damage == .state }
    #expect(!mac.store.checkedOnMain)
}

@Test func repairExplainsWhatIsNeededAndLost() {
    #expect(SyncLocalDamage.position.message == "Ararat can’t read some of the sync data saved on this Mac. Your spaces, tabs and unsent edits stay on this Mac.")
    for damage in [SyncLocalDamage.membership, .state] {
        #expect(damage.message == "Ararat can’t read some of the sync data saved on this Mac. Your spaces and tabs stay on this Mac, including tabs you added.")
        #expect(damage.consequence.hasPrefix("Ararat will remove any sync keys saved on this Mac. You’ll need another Mac in the group or the recovery phrase. If this is the only Mac in the group, you’ll need the recovery phrase."))
        let moved = damage == .state ? "moved, archived or restored" : "moved or archived"
        #expect(damage.consequence.contains("If your latest changes weren’t sent, tabs you \(moved) may appear twice, items you deleted may come back, and settings and shortcuts you reset may change back."))
        #expect(damage.phraseNotice(saved: true)?.hasSuffix("If the phrase was changed on another Mac, the one saved here may no longer work.") == true)
        #expect(damage.phraseNotice(saved: false)?.hasPrefix("Ararat can’t read a recovery phrase on this Mac.") == true)
        #expect(damage.consequence.hasSuffix("Afterward, remove this Mac’s earlier entry under Devices."))
        #expect(damage.consequence.contains("Tabs you deleted on other Macs may also come back on all your Macs.") == (damage == .state))
    }
    #expect(!SyncLocalDamage.position.consequence.contains("recovery phrase"))
    #expect(SyncLocalDamage.position.consequence.contains("If this Mac hasn’t synced for a long time, the next step may ask you to discard its unsent edits to match the sync group."))
    #expect(SyncLocalDamage.position.phraseNotice(saved: true) == nil)
}

@MainActor
private func phraseModel(_ mac: RepairMac, _ contexts: [PhraseAuthenticationFixture]) -> SyncSettingsModel {
    var remaining = contexts
    let model = SyncSettingsModel(sync: mac.sync, makePhraseAuthentication: { remaining.removeFirst() })
    model.status = mac.model.status
    model.attach()
    return model
}

@MainActor
private func repairView(_ model: SyncSettingsModel, _ damage: SyncLocalDamage) -> SyncRepairConfirmation {
    SyncRepairConfirmation(model: model, damage: damage) {}
}

@Test(arguments: Break.allCases, [false, true]) @MainActor
private func phraseIsOfferedWhenTheKeysAreReadable(_ damage: Break, corrupt: Bool) async throws {
    if corrupt && damage != .image && damage != .database { return }
    let mac = try RepairMac(damage) { if corrupt { try $0.slot.save(Data([0])) } }
    defer { mac.model.detach() }
    await mac.tick()
    let kind = damage.kind
    #expect(mac.model.status.damage == kind)
    let saved = !corrupt && damage != .keys
    let view = repairView(mac.model, kind)
    #expect(mac.shown("sync-repair-phrase-notice", in: view) == kind.phraseNotice(saved: saved))
    #expect((mac.shown("sync-repair-phrase", in: view) != nil) == (saved && kind != .position))
}

@Test(arguments: [Break.outbox, .image, .database]) @MainActor
private func phraseIsShownBeforeTheKeysAreRemoved(_ damage: Break) async throws {
    let mac = try RepairMac(damage)
    defer { mac.model.detach() }
    await mac.tick()
    let kind = damage.kind
    let refused = PhraseAuthenticationFixture()
    let cancelled = PhraseAuthenticationFixture()
    let accepted = PhraseAuthenticationFixture()
    let model = phraseModel(mac, [refused, cancelled, accepted])
    defer { model.detach() }

    model.revealPhrase()
    let refusedReply = try #require(refused.replies.first)
    refusedReply(false, nil)
    try await waitUntil { !model.busy }
    guard case .failed = model.phraseReveal else { Issue.record("The refusal was not explained"); return }
    model.revealPhrase()
    model.cancelPhraseAuthentication()
    let cancelledReply = try #require(cancelled.replies.first)
    cancelledReply(true, nil)
    _ = await mac.perform { _ in }
    let hidden = model.phrase == nil
    #expect(hidden && cancelled.invalidations == 1 && !model.busy)

    model.revealPhrase()
    let acceptedReply = try #require(accepted.replies.first)
    acceptedReply(true, nil)
    try await waitUntil { !model.busy }
    let credentials = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group).credentials
    let words = try #require(model.phrase?.words)
    let matches = try words == syncSavedPhrase(bytes: credentials) && words.split(separator: " ").count == 24
    #expect(matches)
    let leaked = String(reflecting: model.status).contains(words)
    #expect(!leaked)
    #expect(try mac.log.events.isEmpty && mac.slot.read(.group) == group)
    model.finishPhrase(saved: true)
    let closed = model.phrase == nil
    #expect(closed && mac.log.events.isEmpty && model.status.damage == kind)

    model.repair(kind)
    try await waitUntil { !model.busy && mac.model.status.damage == nil }
    #expect(mac.log.events == keyOrder + ["database", "pin"])
    try mac.expectNextScreen(damage)
}

@Test @MainActor
private func repairWithoutSavingThePhraseEndsAuthentication() async throws {
    let mac = try RepairMac(.image)
    defer { mac.model.detach() }
    await mac.tick()
    let context = PhraseAuthenticationFixture()
    let model = phraseModel(mac, [context])
    defer { model.detach() }
    model.revealPhrase()
    model.repair(.state)
    #expect(context.invalidations == 1)
    try await waitUntil { !model.busy && mac.model.status.damage == nil }
    let contextReply = try #require(context.replies.first)
    contextReply(true, nil)
    _ = await mac.perform { _ in }
    let hidden = model.phrase == nil
    #expect(hidden)
    try mac.expectNextScreen(.image)
}

@Test @MainActor
private func interruptedRepairStopsOfferingARemovedPhrase() async throws {
    let mac = try RepairMac(.image)
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.phraseSaved)
    mac.log.interrupt(at: "database")
    #expect(await mac.perform { try $0.repairSync(.state) } != nil)
    #expect(mac.model.status.damage == .state && !mac.model.status.phraseSaved)
}

@Test(arguments: ["group", "rejoin", "database", "pin"]) @MainActor
private func unlockedKeychainOffersTheInterruptedRepairAgain(_ stage: String) async throws {
    let mac = try RepairMac(.image)
    defer { mac.model.detach() }
    await mac.tick()
    #expect(mac.model.status.damage == .state)
    mac.log.interrupt(at: stage)
    let slot = mac.slot
    mac.store.onCheck = { slot.fail(lockedKeychain) }
    #expect(await mac.perform { try $0.repairSync(.state) } != nil)
    mac.store.onCheck = nil
    let start = ContinuousClock.now
    _ = await mac.perform { $0.tick(now: start + .seconds(30)) }
    #expect(mac.model.status.damage == nil)
    slot.fail(nil)
    _ = await mac.perform { $0.tick(now: start + .seconds(31)) }
    #expect(mac.model.status.damage == nil)
    _ = await mac.perform { $0.tick(now: start + .seconds(60)) }
    #expect(mac.model.status.damage == .state && mac.shown("sync-repair") != nil)
    #expect(await mac.perform { try $0.repairSync(.state) } == nil)
    try mac.expectNextScreen(.image)
}

@Test @MainActor
private func unreadableApprovedReplacementIsCheckedOnce() async throws {
    let mac = try RepairMac { mac in
        var saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
        saved.credentials = Data([0])
        saved.replacement = WorkspaceSync.Replacement(SyncReplacementReview(oldDevice: Data(repeating: 1, count: 32), newDevice: Data(repeating: 7, count: 32),
            candidate: Data([2]), predecessor: Data(repeating: 3, count: 32), reset: nil))
        try mac.slot.save(JSONEncoder().encode(saved))
        try mac.platform.removePins()
    }
    defer { mac.model.detach() }
    let start = ContinuousClock.now
    for i in 0..<60 { _ = await mac.perform { $0.tick(now: start + .seconds(5 * i)) } }
    #expect(mac.store.checks == 1 && mac.model.status.damage == nil && mac.model.status.error != nil)
    await mac.tick()
    #expect(mac.store.checks == 2)
}

private enum Stopped: String, CaseIterable, Sendable {
    case review, recovery, keysMissing, keysBroken, pin, keys, outbox, image

    var knowsRelay: Bool { ![.keysMissing, .keysBroken, .keys].contains(self) }
}

@MainActor private final class StoppedMac {
    let mac: RepairMac
    let idle: String
    private(set) var requests = 0
    private(set) var retirementChecks = 0
    var respond: () throws -> SyncHttpResponse = { throw CoreError.Store(message: "offline") }
    private var now = ContinuousClock.now

    init(_ state: Stopped) throws {
        var tab = ""
        mac = try RepairMac { mac in
            mac.platform.onRequest = {}
            tab = try #require(mac.store.createTab(windowId: "w", url: "https://idle.test").selectedId)
            _ = try mac.store.createTab(windowId: "w", url: "https://shown.test")
            switch state {
            case .review: break
            case .recovery: try mac.slot.recoverySave(expected: nil, next: Data([9]))
            case .keysMissing:
                try mac.slot.remove(.group)
                try mac.platform.removePins()
            case .keysBroken: try mac.slot.save(Data([1]))
            case .pin, .keys, .outbox, .image: try mac.apply(#require(Break(rawValue: state.rawValue)))
            }
        }
        idle = tab
        if state == .review { mac.store.pollError = .Sync(message: "Sync stopped", kind: .reviewRequired) }
        mac.platform.relay = { [unowned self] request in
            #expect(request.headers.isEmpty && request.body.isEmpty)
            return try MainActor.assumeIsolated {
                if state == .recovery, request.url.hasPrefix("https://relay.test/v1/retired/") {
                    retirementChecks += 1
                    return SyncHttpResponse(retryAfter: nil, status: 404, body: Data())
                }
                #expect(request.url == "https://relay.test/v1/time")
                requests += 1
                return try respond()
            }
        }
    }

    func pass(seconds: Int, step: Int = 1) {
        for _ in 0..<(seconds / step) {
            now += .seconds(step)
            mac.platform.millis += UInt64(step) * 1000
            mac.sync.tick(now: now)
        }
    }

    func archived(after hours: UInt64, wallOnly: Bool = false) throws -> Bool {
        if !wallOnly { mac.platform.millis += hours * 3_600_000 }
        let wall = UInt64(Date().timeIntervalSince1970 * 1000) + hours * 3_600_000
        _ = try mac.store.liveAutoArchive(windowId: "w", now: wall, media: [])
        return mac.store.snapshot(windowId: "w").archive.contains { $0.id == idle }
    }

    static func time() -> SyncHttpResponse {
        var body = Data([0x82, 0x1A])
        withUnsafeBytes(of: UInt32(Date().timeIntervalSince1970).bigEndian) { body.append(contentsOf: $0) }
        body.append(0x50)
        body.append(Data(repeating: 43, count: 16))
        return SyncHttpResponse(retryAfter: nil, status: 200, body: body)
    }
}

@Test(arguments: Stopped.allCases) @MainActor
private func stoppedSyncAsksOnlyItsOwnRelayForTheArchiveTimer(_ state: Stopped) throws {
    let stopped = try StoppedMac(state)
    defer { stopped.mac.model.detach() }
    #expect(try !stopped.archived(after: 0))
    stopped.respond = { StoppedMac.time() }
    stopped.pass(seconds: 900)
    #expect(stopped.requests == (state.knowsRelay ? 1 : 0))
    #expect(stopped.retirementChecks == (state == .recovery ? 1 : 0))
    #expect(try !stopped.archived(after: 0))
    #expect(try stopped.archived(after: 13))
}

@Test(arguments: [Stopped.review, .outbox, .keys]) @MainActor
private func aLockedKeychainHoldsTheArchiveTimerUntilItOpens(_ state: Stopped) throws {
    let stopped = try StoppedMac(state)
    defer { stopped.mac.model.detach() }
    stopped.respond = { StoppedMac.time() }
    stopped.mac.slot.fail(lockedKeychain)
    stopped.pass(seconds: 900)
    #expect(stopped.requests == 0)
    #expect(try !stopped.archived(after: 13, wallOnly: true))
    stopped.mac.slot.fail(nil)
    stopped.pass(seconds: 900)
    #expect(stopped.requests == (state.knowsRelay ? 1 : 0))
    #expect(try !stopped.archived(after: 0))
    #expect(try stopped.archived(after: 13))
}

@Test @MainActor
private func aRelayTimeWithoutAContinuousClockIsRequestedAgain() throws {
    let stopped = try StoppedMac(.review)
    defer { stopped.mac.model.detach() }
    stopped.respond = { [unowned stopped] in
        stopped.mac.platform.onRequest = stopped.requests == 1 ? nil : {}
        return StoppedMac.time()
    }
    stopped.pass(seconds: 900)
    #expect(stopped.requests == 2)
    #expect(try !stopped.archived(after: 0))
    #expect(try stopped.archived(after: 13))
}

@Test(arguments: Stopped.allCases.filter(\.knowsRelay), ["offline", "unavailable", "busy", "refused"]) @MainActor
private func failedRelayTimeRequestsKeepTheRetryPace(_ state: Stopped, failure: String) throws {
    let stopped = try StoppedMac(state)
    defer { stopped.mac.model.detach() }
    switch failure {
    case "unavailable": stopped.respond = { SyncHttpResponse(retryAfter: nil, status: 503, body: Data()) }
    case "busy": stopped.respond = { SyncHttpResponse(retryAfter: 600, status: 429, body: Data()) }
    case "refused": stopped.respond = { SyncHttpResponse(retryAfter: nil, status: 404, body: Data()) }
    default: break
    }
    stopped.pass(seconds: 3600)
    let limit = failure == "busy" ? 6 : failure == "refused" ? 24 : 12
    #expect((2...limit).contains(stopped.requests), "\(stopped.requests)")
    stopped.respond = { StoppedMac.time() }
    let before = stopped.requests
    stopped.pass(seconds: 1200)
    #expect(stopped.requests == before + 1)
    #expect(stopped.retirementChecks == (state == .recovery ? 1 : 0))
}

@Test @MainActor private func damageIsFoundAfterAnUnfinishedNewGroup() async throws {
    let mac = try RepairMac(.image) { mac in
        let saved = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: group)
        let creator = WorkspaceSync.SavedGroup(credentials: saved.credentials, backup: "", creator: true, replica: true)
        try mac.slot.save(JSONEncoder().encode(creator), as: .recoveryCandidate)
        try mac.slot.save(Data([1]), as: .replacement)
    }
    defer { mac.model.detach() }
    for _ in 0..<3 { await mac.tick() }
    #expect(mac.model.status.damage == .state)
    #expect(mac.shown("sync-repair") == SyncLocalDamage.state.message)
}
