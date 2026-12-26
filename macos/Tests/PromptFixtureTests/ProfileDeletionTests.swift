import SQLite3
import AraratEngineAPI
@testable import AraratKit
import AppKit
import Testing
@testable import Ararat

final class StartupProfiles: NSObject, ARProfileDeletionAPI {
    var blocked: [String] = []
    var fallback: String?
    var directories: [String] = []
    var reused: [String] = []
    var requested: PendingProfileDeletion?
    var resuming = false
    var begin: (@MainActor () -> Bool)?
    var progress: (@MainActor (ARProfileDeletionPhase) -> Void)?
    var finish: (@MainActor (ARProfileDeletionResult, String?) -> Void)?
    func configureBlocked(_ directories: [String], pending: String?, fallback: String?, crashAfterDrainForCheck: Bool) {
        blocked = directories
        self.fallback = fallback
    }
    func regularDirectories() -> [String] { directories }
    func reconcileReusedDirectories(_ confirmed: [String], commit: @escaping @MainActor ([String]) -> Bool) {
        MainActor.assumeIsolated {
            let candidates = reused.filter { confirmed.contains($0) }
            if !candidates.isEmpty, commit(candidates) { blocked.removeAll { candidates.contains($0) } }
        }
    }
    func deleteDirectory(_ directory: String, fallback: String, resume: Bool, begin: @escaping @MainActor () -> Bool,
                         progress: @escaping @MainActor (ARProfileDeletionPhase) -> Void,
                         completion: @escaping @MainActor (ARProfileDeletionResult, String?) -> Void) {
        requested = PendingProfileDeletion(directory: directory, fallback: fallback)
        resuming = resume
        self.begin = begin
        self.progress = progress
        self.finish = completion
    }
    var keptDirectory: String?
    var registered = true
    func cancelBlockedDirectory(_ directory: String, keepState: @escaping @MainActor (Bool) -> Bool,
                                completion: @escaping @MainActor (String?) -> Void) {
        MainActor.assumeIsolated {
            keptDirectory = directory
            completion(keepState(registered) ? nil : "Could not cancel deletion.")
        }
    }
    func cancel() { MainActor.assumeIsolated { finish?(.cancelled, nil) } }
}

@Test(arguments: ["empty", "absent", "unknown", "link", "case", "alias", "registered", "restart", "replaced"]) @MainActor
func profileDeletionOfSyncAllocation(scenario: String) throws {
    let files = FileManager.default
    let root = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try files.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? files.removeItem(at: root) }
    let name = try SyncProfileDirectory.allocate(1, in: root, registered: ["Default"])[0]
    let folder = root.appendingPathComponent(name)
    let unknown = folder.appendingPathComponent(".unknown")
    let path = root.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    _ = try store.createSpace(windowId: "w", name: "Home", spaceId: "home")
    try store.registerRegularProfiles(directories: [name])
    _ = try store.renameProfile(windowId: "w", directory: name, name: "Work")
    let engine = StartupProfiles()
    let arguments = ["--ararat-db=" + path]
    let deletion = try ProfileDeletion(engine: engine, userData: root.path, arguments: arguments, checkScenario: nil)
    switch scenario {
    case "unknown": try Data([1]).write(to: unknown)
    case "link":
        try files.removeItem(at: folder)
        try files.createSymbolicLink(at: folder, withDestinationURL: root)
    case "case":
        try files.removeItem(at: folder)
        try files.createDirectory(at: root.appendingPathComponent(name.lowercased()), withIntermediateDirectories: false)
    case "alias": engine.directories = [name.lowercased()]
    case "absent": try files.removeItem(at: folder)
    case "registered": engine.directories = [name]
    default: break
    }
    let preview = try deletion.preview(directory: name)
    if ["unknown", "link", "case", "alias"].contains(scenario) {
        #expect(throws: CoreError.self) { try deletion.confirm(preview) }
        #expect(engine.requested == nil && deletion.pending == nil)
        if scenario == "unknown" { #expect(try Data(contentsOf: unknown) == Data([1])) }
        if scenario == "link" { #expect(try files.destinationOfSymbolicLink(atPath: folder.path) == root.path) }
        if scenario == "case" { #expect(try files.contentsOfDirectory(atPath: root.path).contains(name.lowercased())) }
        if scenario == "alias" { #expect(files.fileExists(atPath: folder.path)) }
        return
    }
    try deletion.confirm(preview)
    if scenario == "registered" {
        #expect(engine.requested?.directory == name && files.fileExists(atPath: folder.path))
        return
    }
    try #require(!files.fileExists(atPath: folder.path))
    try #require(engine.begin?() == true)
    let active: ProfileDeletion
    if scenario == "restart" || scenario == "replaced" {
        if scenario == "replaced" { try files.createDirectory(at: folder, withIntermediateDirectories: false) }
        active = try ProfileDeletion(engine: engine, userData: root.path, arguments: arguments, checkScenario: nil)
        active.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
        if scenario == "replaced" {
            #expect(engine.resuming && files.fileExists(atPath: folder.path))
            engine.finish?(.blocked, "The profile directory changed.")
            #expect(active.pending?.directory == name)
            return
        }
        #expect(engine.resuming && engine.begin?() == true)
    } else {
        active = deletion
    }
    engine.finish?(.completed, nil)
    #expect(active.pending == nil)
    #expect(active.state == .deleted(name, "Work"))
    #expect(active.session.queue.sync { active.session.store?.confirmedProfileDirectories() } == [name])
}

@Test @MainActor
func profileDeletionResumesThePersistedIntentAtStartup() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    _ = try store.createSpace(windowId: "window", name: "Work", spaceId: "work")
    try store.registerRegularProfiles(directories: ["Unused"])
    let original = try #require(store.logicalProfileId(directory: "Unused"))
    let preview = try store.previewProfileDeletion(directory: "Unused")
    try store.beginProfileDeletion(preview: preview)

    let engine = StartupProfiles()
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    #expect(engine.blocked == ["Unused"])
    #expect(engine.fallback == "Default")
    #expect(startup.pending?.directory == "Unused")

    engine.directories = ["Chromium only"]
    startup.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(startup.session.queue.sync { startup.session.store?.isRegularProfileRegistered(directory: "Chromium only") } == true)
    #expect(engine.resuming && engine.requested == startup.pending)
    #expect(engine.begin?() == true)
    engine.finish?(.completed, nil)
    #expect(startup.state == .deleted("Unused", "Unused"))
    let reopened = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    #expect(reopened.pending == nil)
    #expect(engine.blocked == ["Unused"])
    #expect(engine.fallback == "Default")
    engine.reused = ["Unused"]
    reopened.reconcileAtStartup { Issue.record("Unexpected reuse error: \($0)") }
    let replacement = try #require(reopened.session.queue.sync { reopened.session.store?.logicalProfileId(directory: "Unused") })
    #expect(replacement.count == 16 && replacement != original)
    #expect(engine.blocked.isEmpty)
}

@Test @MainActor
func profileDeletionStartupFailureKeepsThePendingIntentForSettings() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    _ = try store.createSpace(windowId: "window", name: "Work", spaceId: "work")
    try store.registerRegularProfiles(directories: ["Unused"])
    let preview = try store.previewProfileDeletion(directory: "Unused")
    try store.beginProfileDeletion(preview: preview)

    let engine = StartupProfiles()
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    let intent = try #require(startup.pending)
    engine.directories = ["unused"]
    startup.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(startup.session.workspaceSync?.isStarted == true)
    guard case .failed("Unused", let message) = startup.state else {
        Issue.record("Expected startup to publish the profile deletion failure")
        return
    }
    #expect(message.contains("more than one registered spelling"))
    #expect(startup.pending == intent)
    #expect(engine.requested == nil)
    #expect(throws: CoreError.self) { try startup.retry() }
}

@Test @MainActor
func profileDeletionRegistryErrorDoesNotStopStartup() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let engine = StartupProfiles()
    engine.directories = ["Chromium only"]
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: [], checkScenario: nil)
    let store = WorkspaceStore.openPrivate(profile: .default)
    startup.session.queue.sync { startup.session.store = store }
    var errors: [Error] = []

    startup.reconcileAtStartup { errors.append($0) }

    #expect(errors.count == 1)
    #expect(errors.first is CoreError)
    #expect(startup.session.queue.sync { startup.session.store === store })
    #expect(startup.state == .idle)
}

@Test @MainActor
func profileDeletionCancelsBeforeBeginAndRetriesAfterFinishFailure() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let seed = try WorkspaceStore.open(path: path)
    _ = try seed.createSpace(windowId: "window", name: "Work", spaceId: "work")
    try seed.registerRegularProfiles(directories: ["Unused", "Café", "Cafe\u{301}", "Mail", "mail"])
    let engine = StartupProfiles()
    let deletion = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    #expect(throws: CoreError.self) { try deletion.preview(directory: "mail") }
    #expect(throws: CoreError.self) { try deletion.preview(directory: "Café") }
    let preview = try deletion.preview(directory: "Unused")
    try deletion.confirm(preview)
    engine.finish?(.failed, "The profile directory could not be verified.")
    guard case .failed("Unused", let message) = deletion.state else {
        Issue.record("Expected verification to fail before the deletion began")
        return
    }
    #expect(message.contains("could not be verified"))
    #expect(deletion.pending == nil)
    #expect(try deletion.preview(directory: "Unused") == preview)
    try deletion.confirm(preview)
    engine.progress?(.downloads)
    #expect(deletion.state == .running("Unused", .downloads))
    deletion.cancel()
    #expect(deletion.pending == nil && deletion.state == .cancelled("Unused"))
    try deletion.confirm(preview)
    engine.finish?(.cancelled, nil)
    #expect(deletion.pending == nil && deletion.state == .cancelled("Unused"))

    try deletion.confirm(preview)
    #expect(engine.begin?() == true)
    let intent = try #require(deletion.pending)
    engine.finish?(.failed, "Chromium is still closing the profile.")
    #expect(deletion.pending == intent)
    try deletion.retry()
    #expect(engine.resuming && engine.requested == intent && engine.begin?() == true)
    let store = deletion.session.queue.sync { () -> WorkspaceStore? in
        defer { deletion.session.store = nil }
        return deletion.session.store
    }
    engine.finish?(.completed, nil)
    guard case .failed("Unused", _) = deletion.state else { Issue.record("Expected a store failure"); return }
    deletion.session.queue.sync { deletion.session.store = store }
    #expect(deletion.pending == intent)
    try deletion.retry()
    #expect(engine.begin?() == true)
    engine.finish?(.completed, nil)
    #expect(deletion.state == .deleted("Unused", "Unused") && deletion.pending == nil)
    #expect(store?.blockedProfileDirectories() == ["Unused"])
}

@Test(arguments: [true, false]) @MainActor
func profileDeletionWithUnverifiedDirectoryCanBeCanceled(registered: Bool) throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    _ = try store.createSpace(windowId: "window", name: "Work", spaceId: "work")
    try store.registerRegularProfiles(directories: ["Unused", "Another"])
    try store.beginProfileDeletion(preview: store.previewProfileDeletion(directory: "Unused"))
    let engine = StartupProfiles()
    engine.registered = registered
    let deletion = try ProfileDeletion(engine: engine, userData: directory.path,
                                       arguments: ["--ararat-db=" + path], checkScenario: nil)
    deletion.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    engine.finish?(.blocked, "Ararat cannot verify this profile directory.")
    #expect(deletion.state == .blocked("Unused", "Ararat cannot verify this profile directory."))
    #expect(deletion.pending?.directory == "Unused")
    engine.requested = nil
    #expect(throws: CoreError.self) { try deletion.retry() }
    #expect(engine.requested == nil)
    deletion.cancel()
    #expect(engine.keptDirectory == "Unused")
    #expect(deletion.pending == nil)
    #expect(deletion.state == .cancellationCompleted("Unused", registered: registered))
    let reopened = try WorkspaceStore.open(path: path)
    #expect(reopened.pendingProfileDeletion() == nil)
    #expect(reopened.isRegularProfileRegistered(directory: "Unused") == registered)
    let target = registered ? "Unused" : "Another"
    let next = try deletion.preview(directory: target)
    try deletion.confirm(next)
    #expect(engine.begin?() == true)
    engine.finish?(.completed, nil)
    #expect(deletion.state == .deleted(target, target))
}

@Test @MainActor
func existingWorkspaceKeepsSyncAndStoreAtLaunch() throws {
    _ = NSApplication.shared
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    _ = try WorkspaceStore.open(path: path)
    let startup = try ProfileDeletion(engine: StartupProfiles(), userData: directory.path,
                                      arguments: ["--ararat-db=" + path], checkScenario: nil)
    let session = startup.session
    let existing = try #require(session.store)
    let sync = try #require(session.workspaceSync)
    #expect(!sync.isStarted)
    let launched = try session.queue.sync { try session.openRegularStore(path: path) }
    #expect(launched === existing)
    #expect(session.workspaceSync === sync)
    #expect(!sync.isStarted)
    startup.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(sync.isStarted)
    #expect(!launched.replicaActive())
}

@Test(arguments: ["net.iodine2.ararat", "net.iodine2.ararat.preview"]) @MainActor
func newWorkspaceStartsSyncAfterReconciliationAndUsesChannelShortcut(bundleIdentifier: String) throws {
    _ = NSApplication.shared
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let startup = try ProfileDeletion(engine: StartupProfiles(), userData: directory.path,
                                      arguments: ["--ararat-db=" + path], checkScenario: nil)
    let session = startup.session
    #expect(session.workspaceSync == nil)
    let store = try session.queue.sync { try session.openRegularStore(path: path, bundleIdentifier: bundleIdentifier) }
    #expect((store.littleWindowDevice().hotKey != nil) == (bundleIdentifier == "net.iodine2.ararat"))
    let sync = try #require(session.workspaceSync)
    #expect(!sync.isStarted)
    startup.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(sync.isStarted)
}

@Test(arguments: ["Default", "Work"]) @MainActor
func profileDeletionStartupWithoutSpaces(deleted: String) throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let survivor = deleted == "Default" ? "Work" : "Default"
    do {
        let store = try WorkspaceStore.open(path: path)
        try store.registerRegularProfiles(directories: ["Default", "Work"])
        _ = try store.createSpaceInProfile(windowId: "w", name: "Last", spaceId: "last", directory: survivor)
        let tab = try store.createTab(windowId: "w", url: "https://kept.test")
        _ = try store.closeItem(windowId: "w", id: #require(tab.selectedId))
        try store.beginProfileDeletion(preview: store.previewProfileDeletion(directory: deleted))
        try store.finishProfileDeletion(directory: deleted)
    }
    var db: OpaquePointer?
    try #require(sqlite3_open(path, &db) == SQLITE_OK)
    defer { sqlite3_close(db) }
    try #require(sqlite3_exec(db, "DELETE FROM records WHERE kind = 'space'", nil, nil, nil) == SQLITE_OK)
    let engine = StartupProfiles()
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    let adapter = try EngineAdapter(path: path, windowID: "launch", card: NSView(), session: startup.session)
    defer { adapter.shutdown() }
    let snapshot = try #require(startup.session.store?.snapshot(windowId: "launch"))
    #expect(snapshot.spaces.isEmpty)
    #expect(snapshot.hasArchivedItems)
    #expect(engine.blocked == [deleted])
    #expect(engine.fallback == survivor)
}

@Test @MainActor
func newerWorkspaceStopsBeforeProfileCreation() throws {
    let files = FileManager.default
    let root = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try files.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? files.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite")
    _ = try WorkspaceStore.open(path: path.path)
    var db: OpaquePointer?
    try #require(sqlite3_open(path.path, &db) == SQLITE_OK)
    var statement: OpaquePointer?
    try #require(sqlite3_prepare_v2(db, "PRAGMA user_version", -1, &statement, nil) == SQLITE_OK)
    try #require(sqlite3_step(statement) == SQLITE_ROW)
    let newer = sqlite3_column_int(statement, 0) + 1
    sqlite3_finalize(statement)
    try #require(sqlite3_exec(db, "PRAGMA user_version = \(newer)", nil, nil, nil) == SQLITE_OK)
    sqlite3_close(db)
    let before = try Data(contentsOf: path)
    do {
        _ = try ProfileDeletion(engine: StartupProfiles(), userData: root.appendingPathComponent("profile").path,
                                arguments: ["--ararat-db=" + path.path], checkScenario: nil)
        Issue.record("Opened a newer workspace")
    } catch CoreError.NewerData(let message) {
        #expect(newerWorkspaceMessage(path: path.path) == message)
        let alert = newerDataAlert(message)
        #expect(alert.messageText == "This data was saved by a newer version of Ararat.")
        #expect(alert.informativeText == "Your data hasn’t changed. Use the newer version of Ararat to open it.")
        #expect(alert.buttons.map(\.title) == ["Quit"])
    }
    #expect(try files.contentsOfDirectory(atPath: root.path) == ["workspace.sqlite"])
    #expect(try Data(contentsOf: path) == before)
}
