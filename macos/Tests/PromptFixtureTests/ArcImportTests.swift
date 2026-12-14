import AppKit
import AraratKit
import AraratUI
import Testing
@testable import Ararat

private final class ArcImportDetector: OnboardingSourceDetector {
    let installed: Bool
    private(set) var lookups = 0

    init(installed: Bool) { self.installed = installed }

    func isArcInstalled() -> Bool {
        lookups += 1
        return installed
    }
}

@Test @MainActor
func arcImportEntryChecksForArcOnlyOutsideCheckMode() {
    let absent = ArcImportDetector(installed: false)
    #expect(Runtime.onboardingEntryVisible(checkMode: true, detector: absent))
    #expect(absent.lookups == 0)
    #expect(!Runtime.onboardingEntryVisible(checkMode: false, detector: absent))
    let installed = ArcImportDetector(installed: true)
    #expect(Runtime.onboardingEntryVisible(checkMode: false, detector: installed))
}

@Test @MainActor
func arcImportRetryLoadsFromDiskAndPublishesIntoTheOpenSidebar() async throws {
    _ = NSApplication.shared
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
    defer { try? FileManager.default.removeItem(at: directory) }

    let runtime = Runtime(windowID: "arc-import")
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let session = WorkspaceSession()
    let engine = try EngineAdapter(path: path, windowID: runtime.windowID, card: NSView(), session: session)
    defer { engine.shutdown() }
    runtime.quitPath = path
    runtime.adapter = engine
    runtime.workspace = WorkspaceAdapter(windowID: runtime.windowID, session: session)
    let initial = try session.queue.sync { try #require(session.store).snapshot(windowId: runtime.windowID) }
    let sidebar = SidebarView(snapshot: initial)
    runtime.sidebar = sidebar
    runtime.show(initial)
    engine.onSnapshot = { [weak runtime] in runtime?.show($0) }

    let detector = ArcImportDetector(installed: true)
    let model = try #require(runtime.arcImportModel(directory: directory, detector: detector))
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    func begin(_ controller: OnboardingWindowController, choices: Set<OnboardingImportChoice>,
               workspaceOnly: Bool = false) async throws {
        #expect(controller.model.stage == .whatToImport)
        try await waitFor { controller.model.canImport }
        #expect(controller.model.importChoices == choices)
        if workspaceOnly {
            #expect(controller.checkClick("onboarding-choice-History"))
            #expect(controller.checkClick("onboarding-choice-Passwords"))
        }
        #expect(controller.checkClick("onboarding-next"))
    }
    func waitFor(_ condition: () -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(5)
        while !condition(), ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
    }

    try await begin(controller, choices: Set(OnboardingImportChoice.allCases), workspaceOnly: true)
    try await waitFor { model.stage != .checkingImport }
    #expect(model.stage == .importUnavailable("StorableSidebar.json was not found. Open Arc once, then try importing again."))
    #expect(probe.buttonTitle("onboarding-start-fresh") == "Start Without Import")
    #expect(runtime.snapshot.spaces == initial.spaces)

    let file = directory.appendingPathComponent("StorableSidebar.json")
    try "{".write(to: file, atomically: true, encoding: .utf8)
    #expect(controller.checkClick("onboarding-next"))
    try await waitFor { model.stage != .checkingImport }
    guard case .importUnavailable(let reason) = model.stage else {
        Issue.record("Invalid JSON did not stop import")
        return
    }
    #expect(reason.hasPrefix("StorableSidebar.json: "))
    #expect(probe.buttonTitle("onboarding-set-default") == nil)
    #expect(runtime.snapshot.spaces == initial.spaces)

    try OnboardingFixtures.showcaseSidebar.write(to: file, atomically: true, encoding: .utf8)
    try Data([0xff]).write(to: directory.appendingPathComponent("StorableWindows.json"))
    try OnboardingFixtures.badKeyBindings.keyBindings.write(to: directory.appendingPathComponent("StorableKeyBindings.json"),
                                                            atomically: true, encoding: .utf8)
    #expect(controller.checkClick("onboarding-next"))
    try await waitFor { model.stage == .defaultBrowser }
    #expect(probe.reportLines.isEmpty)
    try "{".write(to: file, atomically: true, encoding: .utf8)
    #expect(controller.checkClick("onboarding-not-now"))
    try await waitFor { model.stage == .done && sidebar.checkDockShowsSpace("space-work") }
    #expect(model.summary?.spaces == 3)
    #expect(model.report?.missingWindows == true)
    #expect(probe.reportLines.prefix(2) == ["StorableWindows.json: The file is not UTF-8.",
                                            "StorableKeyBindings.json: unsupported key bindings version"])
    #expect(!model.lines.contains { $0.id.hasPrefix("history-") || $0.id.hasPrefix("passwords-") })
    #expect(runtime.snapshot.spaces.first { $0.id == "space-work" }?.profileName == "University")
    #expect(runtime.snapshot.spaces.count == initial.spaces.count + 3)
    #expect(sidebar.checkDockShowsSpace("space-work"))

    try OnboardingFixtures.showcaseSidebar.write(to: file, atomically: true, encoding: .utf8)
    let second = try #require(runtime.arcImportModel(directory: directory, detector: detector))
    let secondController = OnboardingWindowController(model: second)
    try await begin(secondController, choices: [.history, .passwords])
    try await waitFor { second.stage == .defaultBrowser }
    #expect(secondController.checkClick("onboarding-not-now"))
    try await waitFor { second.stage == .done }
    #expect(second.summary == nil)
    #expect(!second.lines.contains { $0.text.hasPrefix("Storable") })
    let storedIDs = try session.queue.sync {
        try #require(session.store).snapshot(windowId: runtime.windowID).spaces.map(\.id)
    }
    #expect(storedIDs.count == initial.spaces.count + 3)
    #expect(Set(storedIDs) == Set(initial.spaces.map(\.id) + ["space-work", "space-personal", "space-reading"]))

    runtime.workspace = WorkspaceAdapter(windowID: runtime.windowID)
    let storeError = try #require(runtime.arcImportModel(directory: directory, detector: detector))
    let storeErrorController = OnboardingWindowController(model: storeError)
    try await begin(storeErrorController, choices: Set(OnboardingImportChoice.allCases))
    try await waitFor { storeError.stage != .checkingImport }
    #expect(storeError.stage == .importUnavailable("workspace is not open"))
}

@Test @MainActor
func retryingTheDoneScreenshotReopensTheHiddenReportOnlyOnce() throws {
    _ = NSApplication.shared
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let runtime = Runtime()
    let path = directory.appendingPathComponent("workspace.sqlite").path
    runtime.quitPath = path
    let setter = FakeDefaultBrowserSetter()
    runtime.onboardingDefaultBrowser = setter
    let check = OnboardingCheckState()
    check.realDefaultBefore = runtime.onboardingDefaultHandler()
    check.values["setter_called"] = setter.calls == 0
    runtime.onboardingCheck = check
    let model = OnboardingModel(storePath: path, data: OnboardingFixtures.showcaseWithPasswords,
                                detector: ArcImportDetector(installed: true), defaultBrowser: setter,
                                schedule: { $0() })
    runtime.onboardingWindow = OnboardingWindowController(model: model)
    model.advance()
    model.setAsDefault()
    try #require(model.stage == .done)
    runtime.browserCheckPhase = 7
    var opens = 0
    var shots: [String] = []
    for _ in 0..<3 where shots.count < 2 {
        runtime.onboardingCheckTick(screen: true, reopen: { _ in
            opens += 1
            return opens == 1
        }, screenshot: { _, name in
            shots.append(name)
            return shots.count == 1 ? nil : "done.png"
        })
    }
    #expect(opens == 1)
    #expect(shots == ["onboarding-done", "onboarding-done"])
    #expect(check.images["done"] == "done.png")
    #expect(check.values["hidden_done_reopen"] == true)
    #expect(check.values["default_request_once"] == true)
    #expect(check.values["setter_called"] == true)
    #expect(setter.calls == 1)
}
