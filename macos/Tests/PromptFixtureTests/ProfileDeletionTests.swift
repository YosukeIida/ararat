import SQLite3
import AraratEngineAPI
@testable import AraratKit
import AppKit
import Testing
@testable import Ararat

final class StartupProfiles: NSObject, ARProfileDeletionAPI {
    var blocked: [String] = []
    var fallback: String?
    var directories = ["Default"]
    var reused: [String] = []
    var requested: PendingProfileDeletion?
    var resuming = false
    var begin: (@MainActor () -> Bool)?
    var progress: (@MainActor (ARProfileDeletionPhase) -> Void)?
    var finish: (@MainActor (ARProfileDeletionResult, String?) -> Void)?
    func configureBlocked(_ directories: [String], pending: String?, fallback: String?, checkpointForCheck: String?) {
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

@MainActor
private final class UnopenedProfile {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    let name: String
    let folder: URL
    let store: WorkspaceStore
    let engine = StartupProfiles()
    let deletion: ProfileDeletion
    var opened: [String] = []
    var reply: (((any ARPasswordsAPI)?) -> Void)?
    var arguments: [String] { ["--ararat-db=" + root.appendingPathComponent("workspace.sqlite").path] }

    init(imported: Bool = false) throws {
        _ = NSApplication.shared
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        name = imported ? "Profile 2" : SyncProfileDirectory.newName()
        folder = root.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        let path = root.appendingPathComponent("workspace.sqlite").path
        let seed = try WorkspaceStore.open(path: path)
        _ = try seed.createSpace(windowId: "w", name: "Home", spaceId: "home")
        try seed.registerRegularProfiles(directories: [name])
        _ = try seed.renameProfile(windowId: "w", directory: name, name: "Work")
        deletion = try ProfileDeletion(engine: engine, userData: root.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
        store = try #require(deletion.session.store)
        deletion.openProfile = { [unowned self] in
            opened.append($0)
            reply = $1
        }
    }

    deinit { try? FileManager.default.removeItem(at: root) }

    func confirm() throws { try deletion.confirm(deletion.preview(directory: name)) }

    func receive(_ title: String) throws -> String {
        let directory = try SyncProfileDirectory.allocate(1, in: root, registered: engine.directories)[0]
        try store.registerRegularProfiles(directories: [directory])
        _ = try store.createSpaceInProfile(windowId: "w", name: title, spaceId: title, directory: directory)
        try store.showSpace(windowId: "w", spaceId: title)
        _ = try store.createTab(windowId: "w", url: "https://\(title).test")
        return directory
    }

    func restart() throws -> ProfileDeletion {
        let reopened = try ProfileDeletion(engine: engine, userData: root.path, arguments: arguments, checkScenario: nil)
        reopened.openProfile = { [unowned self] in
            opened.append($0)
            reply = $1
        }
        reopened.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
        return reopened
    }

    func addHistoryMarks() throws {
        try Data(String(repeating: "a", count: 32).utf8).write(to: folder.appendingPathComponent("Ararat Tab History Generation"))
        try FileManager.default.createDirectory(at: folder.appendingPathComponent("Ararat Tab History"), withIntermediateDirectories: false)
    }

    func register() throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try Data().write(to: folder.appendingPathComponent("Preferences"))
        engine.directories.append(name)
        reply?(TestPasswords())
    }

    func syncAllocates() throws -> Bool {
        try SyncProfileDirectory.allocate(0, in: root, registered: engine.directories, existing: [name]).isEmpty
    }
}

@Test(arguments: ["empty", "absent", "marks", "space", "README", "databases", "imported marks"]) @MainActor
func profileDeletionRegistersAnUnopenedProfileFirst(scenario: String) throws {
    let profile = try UnopenedProfile(imported: scenario == "imported marks")
    if scenario == "README" { try Data().write(to: profile.folder.appendingPathComponent("README")) }
    if scenario == "databases" {
        for file in ["History", "Login Data", "Web Data"] {
            try Data().write(to: profile.folder.appendingPathComponent(file))
        }
    }
    if scenario == "absent" { try FileManager.default.removeItem(at: profile.folder) }
    if scenario.hasSuffix("marks") { try profile.addHistoryMarks() }
    if scenario == "space" {
        _ = try profile.store.createSpaceInProfile(windowId: "w", name: "Work", spaceId: "work", directory: profile.name)
        try profile.store.showSpace(windowId: "w", spaceId: "work")
        _ = try profile.store.createTab(windowId: "w", url: "https://work.test")
        _ = try profile.store.liveDeleteSpace(windowId: "w", spaceId: "work")
        let purged = try profile.store.pendingHistoryPurges().map(\.profile)
        #expect(purged == [.named(profile.name)])
        try profile.addHistoryMarks()
    }
    try profile.confirm()
    #expect(profile.opened == [profile.name] && profile.engine.requested == nil)
    #expect(profile.deletion.state == .running(profile.name, .preparing) && profile.deletion.pending == nil)
    #expect(throws: CoreError.self) { try profile.confirm() }
    try profile.register()
    #expect(profile.opened.count == 1 && profile.engine.requested?.directory == profile.name && !profile.engine.resuming)
    #expect(try profile.syncAllocates())
    #expect(profile.engine.begin?() == true)
    profile.engine.finish?(.completed, nil)
    #expect(profile.deletion.pending == nil && profile.deletion.state == .deleted(profile.name, "Work"))
    #expect(profile.store.blockedProfileDirectories() == [profile.name])
}

@Test @MainActor
func profileDeletionRefusesAnUnboundDirectory() throws {
    let profile = try UnopenedProfile()
    let name = "Profile 3"
    try FileManager.default.createDirectory(at: profile.root.appendingPathComponent(name), withIntermediateDirectories: false)
    #expect(throws: CoreError.self) { try profile.deletion.preview(directory: name) }
    #expect(profile.opened.isEmpty && profile.engine.requested == nil)
}

@Test(arguments: [false, true]) @MainActor
func profileDeletionRefusesAReplacementDuringConfirmationOrRegistration(duringRegistration: Bool) throws {
    let profile = try UnopenedProfile(imported: true)
    let preview = try profile.deletion.preview(directory: profile.name)
    if duringRegistration { try profile.deletion.confirm(preview) }
    try profile.store.beginProfileDeletion(preview: preview)
    _ = try profile.store.finishProfileDeletion(directory: profile.name)
    try profile.store.reconcileRegularProfiles(directories: [], reused: [profile.name])
    #expect(profile.store.logicalProfileId(directory: profile.name) != preview.logicalProfileId)
    if duringRegistration {
        try profile.register()
        #expect(profile.engine.begin?() == false)
        profile.engine.finish?(.failed, nil)
    } else {
        #expect(throws: CoreError.self) { try profile.deletion.confirm(preview) }
        #expect(profile.opened.isEmpty && profile.engine.requested == nil)
    }
    #expect(profile.deletion.pending == nil && profile.store.isRegularProfileRegistered(directory: profile.name))
}

@Test @MainActor
func profileDeletionOfAnArcImportWithoutASpaceUsesTheIdTheImportGave() throws {
    let profile = try UnopenedProfile()
    let name = "Profile 5"
    let sidebar = #"{"sidebar":{"containers":[{"spaces":[],"items":[]}]}}"#
    let localState = #"{"profile":{"info_cache":{"Profile 5":{"name":"Imported","is_using_default_name":false}}}}"#
    _ = try profile.store.importArcSidebar(windowId: "w", json: sidebar, windowsJson: nil, keyBindingsJson: nil,
                                          linkRoutingJson: nil, ownerProfile: nil, localStateJson: localState)
    try FileManager.default.createDirectory(at: profile.root.appendingPathComponent(name), withIntermediateDirectories: false)
    let preview = try profile.deletion.preview(directory: name)
    #expect(preview.logicalProfileId?.count == 16)
    try profile.deletion.confirm(preview)
    #expect(profile.opened == [name] && profile.deletion.state == .running(name, .preparing))
}

@Test @MainActor
func profileDeletionRefusesASpaceCreatedDuringRegistration() throws {
    let profile = try UnopenedProfile(imported: true)
    try profile.confirm()
    _ = try profile.store.createSpaceInProfile(windowId: "w", name: "Work", spaceId: "work", directory: profile.name)
    try profile.register()
    #expect(profile.engine.begin?() == false)
    profile.engine.finish?(.failed, nil)
    #expect(profile.deletion.pending == nil && profile.store.isRegularProfileRegistered(directory: profile.name))
    #expect(FileManager.default.fileExists(atPath: profile.folder.path))
}

@Test @MainActor
func profileDeletionRefusesASymlinkAfterRegistration() throws {
    let profile = try UnopenedProfile(imported: true)
    try profile.confirm()
    try profile.register()
    try FileManager.default.moveItem(at: profile.folder, to: profile.root.appendingPathComponent("original"))
    try FileManager.default.createSymbolicLink(at: profile.folder, withDestinationURL: profile.root)
    #expect(profile.engine.begin?() == false)
    profile.engine.finish?(.failed, nil)
    #expect(profile.deletion.pending == nil && profile.store.isRegularProfileRegistered(directory: profile.name))
}

@Test @MainActor
func profileDeletionOfARegisteredSyncProfileSkipsRegistration() throws {
    let profile = try UnopenedProfile()
    try profile.register()
    try profile.confirm()
    #expect(profile.opened.isEmpty && profile.engine.requested?.directory == profile.name)
}

@Test(arguments: ["link", "file", "case", "alias", "root link"], [false, true]) @MainActor
func profileDeletionRefusesAnUnverifiedDirectory(scenario: String, imported: Bool) throws {
    let files = FileManager.default
    let profile = try UnopenedProfile(imported: imported)
    let moved = profile.root.appendingPathExtension("moved")
    defer { try? files.removeItem(at: moved) }
    switch scenario {
    case "link":
        try files.removeItem(at: profile.folder)
        try files.createSymbolicLink(at: profile.folder, withDestinationURL: profile.root)
    case "file":
        try files.removeItem(at: profile.folder)
        try Data().write(to: profile.folder)
    case "case":
        try files.removeItem(at: profile.folder)
        try files.createDirectory(at: profile.root.appendingPathComponent(profile.name.lowercased()), withIntermediateDirectories: false)
    case "alias": profile.engine.directories = ["Default", profile.name.lowercased()]
    default:
        try files.moveItem(at: profile.root, to: moved)
        try files.createSymbolicLink(at: profile.root, withDestinationURL: moved)
    }
    let before = try files.subpathsOfDirectory(atPath: profile.root.resolvingSymlinksInPath().path).sorted()
    #expect(throws: CoreError.self) { try profile.confirm() }
    #expect(profile.opened.isEmpty && profile.engine.requested == nil)
    #expect(profile.deletion.pending == nil && profile.deletion.state == .idle)
    #expect(try files.subpathsOfDirectory(atPath: profile.root.resolvingSymlinksInPath().path).sorted() == before)
}

@Test(arguments: ["no handle", "registered without handle", "not registered", "alias"]) @MainActor
func profileDeletionCanBeRepeatedAfterRegistrationFails(scenario: String) throws {
    let profile = try UnopenedProfile(imported: scenario == "no handle")
    let history = profile.folder.appendingPathComponent("History")
    try Data([1]).write(to: history)
    try profile.confirm()
    if scenario == "alias" { profile.engine.directories = ["Default", profile.name.lowercased()] }
    if scenario == "registered without handle" { profile.engine.directories = ["Default", profile.name] }
    profile.reply?(scenario.hasSuffix("handle") ? nil : TestPasswords())
    guard case .failed(profile.name, _) = profile.deletion.state else {
        Issue.record("Expected the registration failure to be shown")
        return
    }
    #expect(profile.deletion.pending == nil && profile.engine.requested == nil)
    #expect(try Data(contentsOf: history) == Data([1]))
    profile.engine.directories = ["Default"]
    #expect(try profile.syncAllocates())
    try profile.confirm()
    try profile.register()
    #expect(profile.opened.count == 2 && profile.engine.requested?.directory == profile.name)
}

@Test @MainActor
func profileDeletionCanceledDuringRegistrationKeepsTheProfile() throws {
    let profile = try UnopenedProfile()
    try profile.confirm()
    let late = profile.reply
    profile.deletion.cancel()
    #expect(profile.deletion.state == .cancelled(profile.name) && profile.deletion.pending == nil)
    #expect(try profile.syncAllocates())
    try profile.confirm()
    late?(nil)
    #expect(profile.deletion.state == .running(profile.name, .preparing))
    profile.deletion.cancel()
    try profile.register()
    #expect(profile.deletion.state == .cancelled(profile.name) && profile.engine.requested == nil)
    #expect(try profile.syncAllocates())
    try profile.confirm()
    #expect(profile.opened.count == 2 && profile.engine.requested?.directory == profile.name)
}

@Test @MainActor
func profileDeletionStoppedByQuittingDuringRegistrationDoesNotResume() throws {
    let profile = try UnopenedProfile()
    try profile.confirm()
    #expect(profile.deletion.cancelRegistration())
    try profile.register()
    #expect(profile.engine.requested == nil)
    let reopened = try ProfileDeletion(engine: profile.engine, userData: profile.root.path, arguments: profile.arguments, checkScenario: nil)
    reopened.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(reopened.pending == nil && reopened.state == .idle && profile.engine.requested == nil)
    #expect(try profile.syncAllocates())
    #expect(try reopened.preview(directory: profile.name).directory == profile.name)
}

@Test @MainActor
func profileDeletionResumesAcrossRestartsAndRetriesAnInaccessibleDirectory() throws {
    let profile = try UnopenedProfile()
    try profile.confirm()
    try profile.register()
    #expect(profile.engine.begin?() == true)
    profile.engine.directories = ["Default"]
    for _ in 0..<2 {
        let resumed = try profile.restart()
        #expect(profile.engine.resuming && profile.engine.begin?() == true)
        profile.engine.progress?(.deleting)
        #expect(resumed.state == .running(profile.name, .deleting))
        #expect(resumed.session.queue.sync { resumed.session.store?.snapshot(windowId: "w").deletingProfile?.name } == "Work")
    }
    let resumed = try profile.restart()
    profile.engine.finish?(.failed, "Permission denied")
    guard case .failed(profile.name, let reason) = resumed.state else {
        Issue.record("Expected a deletion failure")
        return
    }
    #expect(reason.contains("Permission denied") && resumed.pending?.directory == profile.name)
    try resumed.retry()
    try FileManager.default.removeItem(at: profile.folder)
    profile.engine.finish?(.completed, nil)
    #expect(resumed.pending == nil && resumed.state == .deleted(profile.name, "Work"))
}

@Test @MainActor
func profileDeletionResumedAfterRestartDoesNotRegisterAgain() throws {
    let profile = try UnopenedProfile()
    try profile.confirm()
    try profile.register()
    #expect(profile.engine.begin?() == true)
    try FileManager.default.removeItem(at: profile.folder)
    profile.engine.directories = ["Default"]
    let reopened = try ProfileDeletion(engine: profile.engine, userData: profile.root.path, arguments: profile.arguments, checkScenario: nil)
    reopened.openProfile = { _, _ in Issue.record("A resumed deletion must not register the profile") }
    reopened.reconcileAtStartup { Issue.record("Unexpected registration error: \($0)") }
    #expect(profile.engine.resuming && profile.engine.begin?() == true)
    profile.engine.finish?(.completed, nil)
    #expect(reopened.pending == nil && reopened.state == .deleted(profile.name, "Work"))
}

@Test @MainActor
func profileDeletionFallsBackToAProfileChromiumKnows() throws {
    let profile = try UnopenedProfile()
    for title in ["dan", "eve"] { _ = try profile.receive(title) }
    try profile.confirm()
    #expect(profile.opened == [profile.name])
    try profile.register()
    #expect(profile.engine.requested == PendingProfileDeletion(directory: profile.name, fallback: "Default"))
    #expect(profile.engine.begin?() == true)
    profile.engine.finish?(.completed, nil)
    #expect(profile.deletion.state == .deleted(profile.name, "Work"))
}

@Test(arguments: ["fails", "canceled"]) @MainActor
func profileDeletionRegistersItsFallbackWhenChromiumKnowsNone(first: String) throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    profile.engine.directories = []
    try profile.confirm()
    #expect(profile.opened == [dan] && profile.engine.requested == nil)
    if first == "canceled" {
        profile.deletion.cancel()
        #expect(profile.deletion.state == .cancelled(profile.name))
    } else {
        profile.reply?(nil)
        guard case .failed(profile.name, let message) = profile.deletion.state else {
            Issue.record("Expected the fallback registration to fail")
            return
        }
        #expect(message.contains("Open a space in another profile, then try again."))
    }
    #expect(profile.deletion.pending == nil && profile.engine.requested == nil)

    profile.opened = []
    try profile.confirm()
    profile.engine.directories = [dan]
    profile.reply?(TestPasswords())
    #expect(profile.opened == [dan, profile.name] && profile.engine.requested == nil)
    try profile.register()
    #expect(profile.engine.requested == PendingProfileDeletion(directory: profile.name, fallback: dan))
}

@Test @MainActor
func profileDeletionResumesWithAnotherFallbackWhenTheSavedOneIsUnusable() throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    profile.engine.directories = [dan]
    try profile.confirm()
    try profile.register()
    #expect(profile.engine.begin?() == true && profile.deletion.pending?.fallback == dan)

    profile.opened = []
    profile.engine.directories = ["Default"]
    let resumed = try profile.restart()
    let intent = PendingProfileDeletion(directory: profile.name, fallback: "Default")
    #expect(profile.opened.isEmpty && profile.engine.resuming && profile.engine.requested == intent)
    #expect(resumed.pending == intent && profile.engine.begin?() == true)
    profile.engine.finish?(.completed, nil)
    #expect(resumed.pending == nil && resumed.state == .deleted(profile.name, "Work"))
}

@Test @MainActor
func profileDeletionKeepsTheSavedFallbackWhenTheNextOneHasTwoSpellings() throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    profile.engine.directories = [dan]
    try profile.confirm()
    try profile.register()
    #expect(profile.engine.begin?() == true)
    try profile.store.registerRegularProfiles(directories: ["default"])

    profile.engine.requested = nil
    profile.engine.directories = ["Default", "default"]
    for _ in 0..<2 {
        let resumed = try profile.restart()
        guard case .failed(profile.name, _) = resumed.state else {
            Issue.record("Expected the ambiguous fallback to be refused")
            return
        }
        #expect(resumed.pending?.fallback == dan && profile.engine.requested == nil)
    }
}

@Test @MainActor
func profileDeletionDoesNotOpenASymlinkFallback() throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    let fallback = profile.root.appendingPathComponent(dan)
    try FileManager.default.removeItem(at: fallback)
    try FileManager.default.createSymbolicLink(at: fallback, withDestinationURL: profile.folder)
    profile.engine.directories = []
    #expect(throws: CoreError.self) { try profile.confirm() }
    #expect(profile.opened.isEmpty && profile.engine.requested == nil && profile.deletion.pending == nil)
}

@Test @MainActor
func profileDeletionChecksTheTargetAgainAfterOpeningTheFallback() throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    profile.engine.directories = []
    try profile.confirm()
    #expect(profile.opened == [dan])
    try FileManager.default.removeItem(at: profile.folder)
    try FileManager.default.createSymbolicLink(at: profile.folder, withDestinationURL: profile.root)
    profile.engine.directories = [dan]
    profile.reply?(TestPasswords())
    guard case .failed(profile.name, _) = profile.deletion.state else {
        Issue.record("Expected the changed folder to be refused")
        return
    }
    #expect(profile.opened == [dan] && profile.engine.requested == nil && profile.deletion.pending == nil)
}

@Test @MainActor
func profileDeletionResumesByRegisteringTheSavedFallbackWhenChromiumKnowsNone() throws {
    let profile = try UnopenedProfile()
    let dan = try profile.receive("dan")
    profile.engine.directories = [dan]
    try profile.confirm()
    try profile.register()
    #expect(profile.engine.begin?() == true)

    profile.opened = []
    profile.engine.requested = nil
    profile.engine.directories = []
    let resumed = try profile.restart()
    #expect(profile.opened == [dan] && profile.engine.requested == nil)
    profile.reply?(nil)
    guard case .failed(profile.name, _) = resumed.state else {
        Issue.record("Expected the fallback registration to fail")
        return
    }
    #expect(resumed.pending?.fallback == dan)
    try resumed.retry()
    profile.engine.directories = [dan]
    profile.reply?(TestPasswords())
    #expect(profile.opened == [dan, dan] && profile.engine.resuming)
    #expect(profile.engine.requested == PendingProfileDeletion(directory: profile.name, fallback: dan))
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
    let preview = try store.previewProfileDeletion(directory: "Unused", registered: [])
    try store.beginProfileDeletion(preview: preview)

    let engine = StartupProfiles()
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    #expect(engine.blocked == ["Unused"])
    #expect(engine.fallback == "Default")
    #expect(startup.pending?.directory == "Unused")

    engine.directories = ["Default", "Chromium only"]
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
    let preview = try store.previewProfileDeletion(directory: "Unused", registered: [])
    try store.beginProfileDeletion(preview: preview)

    let engine = StartupProfiles()
    let startup = try ProfileDeletion(engine: engine, userData: directory.path, arguments: ["--ararat-db=" + path], checkScenario: nil)
    let intent = try #require(startup.pending)
    engine.directories = ["Default", "unused"]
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
    try store.beginProfileDeletion(preview: store.previewProfileDeletion(directory: "Unused", registered: []))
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
        try store.beginProfileDeletion(preview: store.previewProfileDeletion(directory: deleted, registered: []))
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
        let alert = workspaceAlert(CoreError.NewerData(message: message))
        #expect(alert.messageText == "This data was saved by a newer version of Ararat.")
        #expect(alert.informativeText == "Your data hasn’t changed. Use the newer version of Ararat to open it.")
        #expect(alert.buttons.map(\.title) == ["Quit"])
    }
    #expect(try files.contentsOfDirectory(atPath: root.path) == ["workspace.sqlite"])
    #expect(try Data(contentsOf: path) == before)
}

@Test @MainActor
func unreadableWorkspaceOffersQuitAndFinder() throws {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: root) }
    let path = root.appendingPathComponent("workspace.sqlite")
    _ = try WorkspaceStore.openBrowser(path: path.path, enableInitialShortcut: false)
    var db: OpaquePointer?
    try #require(sqlite3_open(path.path, &db) == SQLITE_OK)
    var statement: OpaquePointer?
    let sql = "SELECT (rootpage - 1) * page_size FROM sqlite_schema, pragma_page_size WHERE name='records'"
    try #require(sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK)
    try #require(sqlite3_step(statement) == SQLITE_ROW)
    let offset = Int(sqlite3_column_int(statement, 0))
    sqlite3_finalize(statement)
    sqlite3_close(db)
    let original = try Data(contentsOf: path)
    var header = original
    header[0] = 0xff
    var records = original
    records[offset] = 0xff
    for bytes in [header, records, Data("not a database".utf8)] {
        try bytes.write(to: path)
        do {
            _ = try WorkspaceStore.openBrowser(path: path.path, enableInitialShortcut: false)
            Issue.record("Opened an unreadable workspace")
        } catch {
            let alert = workspaceAlert(error)
            #expect(alert.messageText == "Ararat couldn’t read your saved workspace.")
            #expect(alert.informativeText.contains("hasn’t changed your workspace files"))
            #expect(alert.buttons.map(\.title) == ["Quit", "Show in Finder"])
        }
        #expect(try Data(contentsOf: path) == bytes)
        #expect(try FileManager.default.contentsOfDirectory(atPath: root.path) == ["workspace.sqlite"])
    }
    let accessErrors: [Error] = [CoreError.Store(message: "database is locked"), POSIXError(.EACCES)]
    for error in accessErrors {
        #expect(workspaceAlert(error).messageText == "Ararat couldn’t read your saved workspace.")
    }
    for flag in ["--ararat-check=slice", "--ararat-screen=quit", "--ararat-measure=startup",
                 "--ararat-sbperf-check", "--ararat-browser-perf"] {
        #expect(automatedLaunch(["Ararat", flag]))
    }
    #expect(!automatedLaunch(["Ararat", "--ararat-db=" + path.path]))
}
