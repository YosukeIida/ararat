@testable import AraratKit
import Foundation
import Testing
@testable import AraratUI

private let relayStart: UInt64 = 1_796_000_000

@MainActor private final class TimerMac {
    let directory: URL
    let slot: MemorySlot
    let adapter: WorkspaceAdapter
    let store: WorkspaceStore
    let idle: String
    var clock: UInt64
    private lazy var archive = AutoArchive(adapter: adapter, now: { [unowned self] in clock }) { _ in }

    init(syncing: Bool) throws {
        directory = try testTemporaryDirectory()
        let path = directory.appendingPathComponent("workspace.sqlite").path
        slot = MemorySlot(path)
        slot.onRequest = {}
        store = try syncing ? WorkspaceStore.openReplicaFixture(path: path, platform: slot)
            : WorkspaceStore.openPinnedBrowser(path: path, enableInitialShortcut: false, platform: slot)
        try store.registerRegularProfiles(directories: ["Default"])
        _ = try store.createSpace(windowId: "w", name: "Home", spaceId: "home")
        idle = try #require(store.createTab(windowId: "w", url: "https://idle.test").selectedId)
        let shown = try #require(store.createTab(windowId: "w", url: "https://shown.test").selectedId)
        let tabs = store.snapshot(windowId: "w").spaces.flatMap(\.today)
        clock = try #require(tabs.first { $0.id == shown }?.lastSelectedAt)
        let session = WorkspaceSession()
        session.store = store
        adapter = WorkspaceAdapter(windowID: "w", session: session)
    }

    func contactRelay() throws {
        slot.relay = { request in
            guard request.url.hasSuffix("/v1/time") else { throw CoreError.Store(message: "offline") }
            var body = Data([0x82, 0x1A])
            withUnsafeBytes(of: UInt32(relayStart).bigEndian) { body.append(contentsOf: $0) }
            body.append(0x50)
            body.append(Data(repeating: 43, count: 16))
            return SyncHttpResponse(retryAfter: nil, status: 200, body: body)
        }
        let group = try JSONDecoder().decode(WorkspaceSync.SavedGroup.self, from: fixtureGroup())
        #expect(throws: (any Error).self) { try restoreReplicaGroup(bytes: group.credentials, platform: slot) }
    }

    func tick() async throws -> Bool {
        archive.tick()
        let snapshot = try await withCheckedThrowingContinuation { continuation in
            adapter.snapshot { continuation.resume(with: $0) }
        }
        return snapshot.archive.contains { $0.id == idle }
    }

    func remove() { try? FileManager.default.removeItem(at: directory) }
}

private let hour: UInt64 = 3_600_000

@Test @MainActor
func archiveTimerUsesTheMacClockWithoutSync() async throws {
    let mac = try TimerMac(syncing: false)
    defer { mac.remove() }
    try mac.contactRelay()
    mac.clock += 11 * hour
    #expect(try await !mac.tick())
    mac.clock += 2 * hour
    #expect(try await mac.tick())
}

@Test @MainActor
func archiveTimerWaitsForTheRelayClockAndThenIgnoresTheMacClock() async throws {
    let mac = try TimerMac(syncing: true)
    defer { mac.remove() }
    mac.clock += 48 * hour
    #expect(try await !mac.tick())
    try mac.contactRelay()
    #expect(try await !mac.tick())
    mac.slot.millis += 13 * hour
    mac.clock -= 96 * hour
    #expect(try await mac.tick())
}

@Test @MainActor
func archiveTimerKeepsItsTimeWhenTheMacClockChanges() async throws {
    let mac = try TimerMac(syncing: true)
    defer { mac.remove() }
    try mac.contactRelay()
    #expect(try await !mac.tick())
    mac.slot.millis += 11 * hour
    for change in [48 * hour, 0] {
        mac.clock = change
        #expect(try await !mac.tick())
    }
    mac.clock = UInt64.max
    #expect(try await !mac.tick())
    mac.slot.millis += 2 * hour
    #expect(try await mac.tick())
}
