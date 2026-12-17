import Foundation
import Testing
@testable import AraratKit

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
