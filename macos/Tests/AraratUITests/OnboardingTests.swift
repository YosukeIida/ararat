import AppKit
import AraratKit
import Testing
@testable import AraratUI

// U27j: the onboarding model. The fixture's numbers must be what the core import produces, the
// report's lines must come from its counters, the two error screens from its two kinds of error,
// and the default-browser button from the injected setter.

@MainActor
private func onboardingTestModel(_ data: OnboardingData = OnboardingFixtures.showcase,
                                 setter: DefaultBrowserSetter = FakeSetter()) throws -> (OnboardingModel, URL) {
    let directory = try testTemporaryDirectory()
    let model = OnboardingModel(storePath: directory.appendingPathComponent("onboarding.sqlite").path,
                                data: data, detector: OnboardingFixtures.FixtureSourceDetector(),
                                defaultBrowser: setter)
    return (model, directory)
}

@MainActor
private func runImport(_ model: OnboardingModel) {
    model.advance()   // what to import → default browser
    model.notNow()    // default browser → progress; the import is scheduled
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
}

final class FakeSetter: DefaultBrowserSetter {
    private(set) var calls = 0
    func requestDefaultBrowser() { calls += 1 }
}

@Test @MainActor
func onboardingRendersFixturePasswordProfilesAndReports() throws {
    let (model, directory) = try onboardingTestModel(OnboardingFixtures.showcaseWithPasswords)
    defer { try? FileManager.default.removeItem(at: directory) }
    let controller = OnboardingWindowController(model: model)
    controller.checkRender()
    let probe = try #require(controller.checkProbe())
    probe.layout()
    #expect(probe.importChoices == ["Workspace", "History", "Passwords"])
    model.advance()
    model.notNow()
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    probe.render()
    probe.layout()
    #expect(probe.reportLines.suffix(3) == [
        "Default passwords: 2 added, 1 existing, 1 conflict.",
        "1 Never row skipped, 2 unreadable, 1 invalid.",
        "University: Access to Arc Safe Storage was not allowed",
    ])
    #expect(OnboardingPasswordResult(profile: "Default",
        outcome: .imported(added: 0, existing: 0, conflicts: 2, neverSaved: 2, undecryptable: 0, invalid: 0))
        .reportLines.map(\.text) == [
            "Default passwords: 0 added, 0 existing, 2 conflicts.",
            "2 Never rows skipped, 0 unreadable, 0 invalid.",
        ])
    #expect(OnboardingPasswordResult(profile: "University", outcome: .unsupportedVersion)
        .reportLines.map(\.text) == ["University: Unsupported Arc password database version"])
}

@Test @MainActor
func theDefaultBrowserSetterRequestsHTTPExactlyOnce() {
    var apps: [URL] = []
    var schemes: [String] = []
    let setter = LaunchServicesDefaultBrowser(setDefaultApplication: { app, scheme, completion in
        apps.append(app)
        schemes.append(scheme)
        completion(nil)
    })

    setter.requestDefaultBrowser()

    #expect(apps == [Bundle.main.bundleURL])
    #expect(schemes == ["http"])
}

/// F-Import screen 6's numbers are the fixture's: the report counts what the import produced, not
/// the store's totals. The summary text is the board's line.
@Test @MainActor
func theShowcaseFixtureImportsTheBoardsNumbers() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    runImport(model)
    let expectation = OnboardingFixtures.expected
    let summary = try #require(model.summary)
    #expect(summary.spaces == expectation.spaces)
    #expect(summary.pinnedTabs == expectation.pinnedTabs)
    #expect(summary.folders == expectation.folders)
    #expect(summary.favourites == expectation.favourites)
    #expect(summary.looks == expectation.looks)
    #expect(summary.routes == expectation.routes)
    #expect(summary.line == "3 spaces · 21 pinned tabs · 5 folders · 8 favourites · 3 looks · 6 routes")
    #expect(model.stage == .done)
    // The report's own counters are the fixture's too.
    let report = try #require(model.report)
    #expect(Int(report.peekedFolders) == expectation.peekedFolders)
    #expect(Int(report.differingFolderStates) == expectation.differingFolderStates)
    #expect(Int(report.skippedKeyBindings) == expectation.skippedKeyBindings)
    #expect(Int(report.skippedProfileDestinations) == expectation.skippedProfileDestinations)
    #expect(report.windowsError == nil && report.keyBindingsError == nil && report.linkRoutingError == nil)
}

/// A store that already held a space does not change the done line, and the check's store
/// keeps both spaces — the report counts the import, never the store.
@Test @MainActor
func theDoneLineCountsOnlyWhatTheImportBrought() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    let before = try WorkspaceStore.open(path: model.storePath)
    _ = try before.createSpace(windowId: "before", name: "Before the import", spaceId: "before-space")
    runImport(model)
    #expect(model.summary?.line == "3 spaces · 21 pinned tabs · 5 folders · 8 favourites · 3 looks · 6 routes")
    let reopened = try WorkspaceStore.open(path: model.storePath)
    let titles = Set(reopened.snapshot(windowId: "after").spaces.map(\.title))
    #expect(titles == Set(["Before the import", "Work", "Personal", "Reading"]))
}

/// The progress screen hands the import to the injected scheduler, so a caller can
/// draw (and screenshot) the progress screen before the import runs. The default scheduler is the
/// next main run-loop turn.
@Test @MainActor
func theProgressImportWaitsForTheScheduler() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    var held: (@MainActor () -> Void)?
    let model = OnboardingModel(storePath: directory.appendingPathComponent("held.sqlite").path,
                                data: OnboardingFixtures.showcase,
                                detector: OnboardingFixtures.FixtureSourceDetector(),
                                defaultBrowser: FakeSetter(), schedule: { held = $0 })
    model.advance()
    model.notNow()
    #expect(model.stage == .progress)
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(model.stage == .progress && model.summary == nil)
    let block = try #require(held)
    block()
    #expect(model.stage == .done)
    #expect(model.summary?.spaces == 3)
}

@Test @MainActor
func progressShowsTheWorkInItsActualOrder() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let model = OnboardingModel(storePath: directory.appendingPathComponent("rows.sqlite").path,
                                data: OnboardingFixtures.showcase,
                                detector: OnboardingFixtures.FixtureSourceDetector(),
                                defaultBrowser: FakeSetter(), schedule: { _ in })
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    var steps: [String] = []
    model.onChange = {
        controller.checkRender()
        if model.stage == .checkingImport {
            #expect(probe.title == "Choose what comes along")
        }
        if let step = model.currentImportStep { steps.append(step) }
    }
    defer { model.onChange = nil }
    model.advance()
    model.notNow()
    probe.layout()
    #expect(steps == ["Checking Arc files", "Importing workspace"])
    #expect(probe.currentImportStep == "Importing workspace")
}

/// The store the flow wrote is the one it was given: a fresh open at the same path reads the three
/// spaces back, so a check's `--ararat-db` is the destination and nothing else is.
@Test @MainActor
func theImportWritesTheStoreAtTheGivenPath() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    runImport(model)
    #expect(model.storePath == directory.appendingPathComponent("onboarding.sqlite").path)
    let reopened = try WorkspaceStore.open(path: model.storePath)
    let snapshot = reopened.snapshot(windowId: "onboarding-test")
    #expect(snapshot.spaces.map(\.title) == ["Work", "Personal", "Reading"])
    #expect(snapshot.spaces.map(\.profileName) == ["University", "Default", "Default"])
}

/// The done screen's report lines stay inside the card and each row is the height its text needs:
/// 31 pt for one line and 48 for two, as F-Import's "Imported differently" card draws them.
@Test @MainActor
func theCompletionReportRowsWrapInsideTheCardAndSizeToTheirText() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    runImport(model)
    let controller = OnboardingWindowController(model: model)
    controller.checkRender()
    let probe = try #require(controller.checkProbe())
    probe.render()
    probe.layout()
    #expect(!model.lines.isEmpty)
    var frames: [(row: NSRect, title: NSRect)] = []
    for line in model.lines {
        let rowID = "onboarding-line-\(line.id)"
        let row = try #require(probe.frame(rowID))
        let title = try #require(probe.titleFrame(of: rowID))
        // The drawn label, not a string measurement, says how many lines it took.
        let wraps = title.height > 17
        #expect(abs(title.width - (row.width - 32)) <= 1)
        #expect(title.maxX <= row.maxX - 15, "the line stops inside the card: \(title) in \(row)")
        #expect(abs(title.minX - (row.minX + 16)) <= 1)
        #expect(abs(title.minY - (row.minY + 7)) <= 1, "the text starts at the board's 7 pt padding")
        // The row and the label are the board's heights for the line count the text needs.
        #expect(abs(row.height - (wraps ? OnboardingRowView.twoLineHeight : OnboardingRowView.oneLineHeight)) <= 1,
                "\(line.id): \(row.height) for \(wraps ? 2 : 1) line(s)")
        #expect(abs(title.height - (wraps ? 34 : 17)) <= 1)
        frames.append((row, title))
    }
    // The rows share edges inside the card, so no gap and no overlap is left between them.
    #expect(zip(frames, frames.dropFirst()).allSatisfy { abs($0.row.maxY - $1.row.minY) <= 1 })
    let longest = try #require(model.lines.max { $0.text.count < $1.text.count })
    let longestIndex = try #require(model.lines.firstIndex { $0.id == longest.id })
    #expect(frames[longestIndex].row.height == OnboardingRowView.twoLineHeight, "the longest line wraps onto a second line")
    #expect(frames.contains { $0.row.height == OnboardingRowView.oneLineHeight }, "a short line keeps the one-line row")
}

/// A row whose string just fits its label still wraps, because the cell breaks earlier than the
/// string's own width: the row height has to come from the cell, or the second line is clipped.
@Test @MainActor
func aReportRowAtTheCellsWrapPointTakesTheTwoLineHeight() throws {
    _ = NSApplication.shared
    let text = "2 folders were open in one Arc window and closed in another. Here they follow the first window."
    let stringWidth = (text as NSString).size(withAttributes: [.font: NSFont.systemFont(ofSize: 13, weight: .semibold)]).width
    var wrapped = 0
    for extra in stride(from: CGFloat(0), through: 4, by: 0.5) {
        let fieldWidth = stringWidth + extra
        let row = OnboardingRowView(id: "band", title: text, subtitle: "", wraps: true)
        let rowWidth = fieldWidth + 32
        row.frame = NSRect(x: 0, y: 0, width: rowWidth, height: row.height(forWidth: rowWidth))
        row.layoutSubtreeIfNeeded()
        let field = try #require(row.subviews.compactMap { $0 as? NSTextField }.first)
        // The cell's own answer for this width is the independent measure the row must follow.
        let cellHeight = field.cell?.cellSize(forBounds: NSRect(x: 0, y: 0, width: fieldWidth,
                                                               height: .greatestFiniteMagnitude)).height ?? 0
        let wraps = cellHeight > 17
        if wraps { wrapped += 1 }
        #expect(abs(row.bounds.height - (wraps ? OnboardingRowView.twoLineHeight : OnboardingRowView.oneLineHeight)) <= 1,
                "extra \(extra): row \(row.bounds.height), cell \(cellHeight)")
        #expect(abs(field.frame.height - (wraps ? 34 : 17)) <= 1, "extra \(extra): field \(field.frame.height)")
        #expect(field.frame.maxY <= row.bounds.maxY - 7 + 1, "extra \(extra): the field stays inside the row")
    }
    // The band exists: inside the first 4 pt past the string's width the cell already wraps.
    #expect(wrapped > 0)
}

/// The done screen's rows each have a producer: the showcase fixture produces exactly four, the
/// sign-in line (O5) and the unread-look line (no unknown look here) are dropped.
@Test @MainActor
func theReportLinesComeOnlyFromTheReportsCounters() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    runImport(model)
    let texts = model.lines.map(\.text)
    #expect(texts == [
        "2 folders were peeked in Arc. They are closed here.",
        "2 folders were open in one Arc window and closed in another. Here they follow the first window.",
        "1 route sent links to a profile. It was skipped.",
        "3 custom keyboard shortcuts were not imported.",
    ])
    #expect(!texts.contains { $0.lowercased().contains("sign-in") })
    #expect(!texts.contains { $0.lowercased().contains("password") })
    // A zero counter draws no row, and every counter has its own wording.
    let empty = ImportReport(missingLinkRouting: false, linkRoutingError: nil, importedRules: 0,
                             skippedProfileDestinations: 0, skippedUnknownDestinations: 0,
                             skippedUnknownStyles: 0, malformedRules: 0,
                             missingKeyBindings: false, keyBindingsError: nil, skippedKeyBindings: 0,
                             unknownSpaceLooks: 0, skippedFavouritesByProfile: [:], missingWindows: false, windowsError: nil,
                             differingFolderStates: 0, skippedDates: 0, peekedFolders: 0,
                             unknownWindowIds: 0, malformedWindowEntries: 0,
                             spaces: 0, pinnedTabs: 0, folders: 0, favouriteTabs: 0, spacesWithLook: 0)
    #expect(OnboardingModel.reportLines(empty).isEmpty)
}

@Test @MainActor
func onboardingReportsSkippedFavouritesWithTheirCountAndProfile() throws {
    let fixture = OnboardingFixtures.showcase
    let sidebar = fixture.sidebar.replacingOccurrences(of: #"[{"default":true},"fav-default"]"#,
        with: #"[{"custom":{"_0":{"directoryBasename":"Missing Profile"}}},"fav-default"]"#)
    let data = OnboardingData(sidebar: sidebar, windows: fixture.windows,
                              keyBindings: fixture.keyBindings, routing: fixture.routing, spaces: fixture.spaces)
    let (model, directory) = try onboardingTestModel(data)
    defer { try? FileManager.default.removeItem(at: directory) }
    runImport(model)
    #expect(model.stage == .done)
    #expect(model.summary?.spaces == 3)
    #expect(model.summary?.favourites == 0)
    #expect(model.report?.skippedFavouritesByProfile == ["Missing Profile": 8])
    #expect(model.lines.map(\.text).contains("8 favourites were skipped from “Missing Profile” because the profile had no imported space."))
}

/// Screen 3 previews workspace spaces and requires at least one selected kind.
@Test @MainActor
func theImportScreenListsTheFixturesSpacesAndWhatTheImporterCarries() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    #expect(model.spaceRows.map { "\($0.title) · \($0.profileName) · \($0.pinnedCount)" }
            == ["Work · University · 6", "Personal · Default · 4", "Reading · Default · 11"])
    #expect(model.stage == .whatToImport)
    #expect(model.importChoices == Set(OnboardingImportChoice.allCases))
    for choice in OnboardingImportChoice.allCases {
        model.setImportChoice(choice, enabled: false)
    }
    #expect(!model.canImport)
    model.advance()
    #expect(model.stage == .whatToImport)
    model.setImportChoice(.history, enabled: true)
    model.advance()
    #expect(model.stage == .defaultBrowser)
}

@Test @MainActor
func aMalformedSidebarStopsBeforeTheDefaultBrowserStep() throws {
    let setter = FakeSetter()
    let (model, directory) = try onboardingTestModel(OnboardingFixtures.malformedSidebar, setter: setter)
    defer { try? FileManager.default.removeItem(at: directory) }
    model.advance()
    let failed = OnboardingModel.Stage.importUnavailable("StorableSidebar.json: sidebar.containers has no container with spaces")
    #expect(model.stage == failed)
    #expect(model.dotIndex == 2)
    #expect(model.summary == nil && model.lines.isEmpty)
    #expect(model.finishWithoutImportTitle == "Start Without Import")
    model.setAsDefault()
    #expect(model.stage == failed && setter.calls == 0)
    model.data = OnboardingFixtures.showcase
    model.advance()
    #expect(model.stage == .defaultBrowser)
}

@Test @MainActor
func aMissingSidebarDirectoryStopsBeforeTheDefaultBrowserStep() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let setter = FakeSetter()
    let model = OnboardingModel(storePath: directory.appendingPathComponent("onboarding.sqlite").path,
                                workspace: WorkspaceAdapter(windowID: "onboarding"), arcDirectory: directory,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: setter,
                                importBrowserData: { _, _, _ in [] }, workspaceChanged: { _ in })
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(model.canImport)
    model.advance()
    #expect(model.stage == .checkingImport)
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(model.stage == .importUnavailable("StorableSidebar.json was not found. Open Arc once, then try importing again."))
    #expect(setter.calls == 0)
}

@Test @MainActor
func arcNotInstalledIsReportedOnTheImportStep() throws {
    final class MissingArc: OnboardingSourceDetector {
        var installed = false
        func isArcInstalled() -> Bool { installed }
    }
    let detector = MissingArc()
    let model = OnboardingModel(storePath: "", data: OnboardingFixtures.showcase,
                                detector: detector, defaultBrowser: FakeSetter())
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    #expect(probe.title == "Arc was not found on this Mac")
    #expect(model.dotIndex == 2)
    #expect(probe.buttonTitle("onboarding-start-fresh") == "Start Without Import")
    detector.installed = true
    #expect(probe.click("onboarding-next"))
    #expect(model.stage == .whatToImport)
    #expect(probe.buttonTitle("onboarding-back") == nil)
}

@Test @MainActor
func restartingChecksTheArcFilesAgainAndIgnoresAbandonedChecks() async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let sidebar = directory.appendingPathComponent("StorableSidebar.json")
    try OnboardingFixtures.showcaseSidebar.write(to: sidebar, atomically: true, encoding: .utf8)
    let path = directory.appendingPathComponent("onboarding.sqlite").path
    let session = WorkspaceSession()
    session.store = try WorkspaceStore.open(path: path)
    let workspace = WorkspaceAdapter(windowID: "onboarding", session: session)
    let model = OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: FakeSetter(),
                                importBrowserData: { _, _, _ in [] }, workspaceChanged: { _ in })
    func drainChecks() async {
        await withCheckedContinuation { continuation in
            workspace.enqueue({}) { _ in continuation.resume() }
        }
    }

    #expect(!model.canImport)
    await drainChecks()
    model.advance()
    await drainChecks()
    try #require(model.stage == .defaultBrowser)
    model.restart()
    await drainChecks()
    #expect(model.stage == .whatToImport)
    try FileManager.default.removeItem(at: sidebar)
    model.advance()
    #expect(model.stage == .checkingImport)
    await drainChecks()
    #expect(model.stage == .importUnavailable("StorableSidebar.json was not found. Open Arc once, then try importing again."))

    model.advance()
    model.restart()
    await drainChecks()
    #expect(model.stage == .whatToImport)
    model.restart()
    workspace.enqueue({
        try OnboardingFixtures.showcaseSidebar.write(to: sidebar, atomically: true, encoding: .utf8)
    }) { result in
        #expect((try? result.get()) != nil)
    }
    model.restart()
    await drainChecks()
    model.advance()
    await drainChecks()
    #expect(model.stage == .defaultBrowser)
}

@Test @MainActor
func earlierArcSpacesDefaultToImportingHistoryAndPasswords() async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let sidebar = OnboardingFixtures.showcaseSidebar
    try sidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
    let session = WorkspaceSession()
    let store = try WorkspaceStore.open(path: path)
    session.store = store
    _ = try store.importArcSidebar(windowId: "onboarding", json: sidebar, windowsJson: nil,
                                   keyBindingsJson: nil, linkRoutingJson: nil, ownerProfile: nil)
    let workspace = WorkspaceAdapter(windowID: "onboarding", session: session)
    let model = OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: FakeSetter(),
                                importBrowserData: { _, _, _ in [] }, workspaceChanged: { _ in })
    await withCheckedContinuation { completion in
        workspace.enqueue({}) { _ in completion.resume() }
    }
    #expect(model.canImport)
    #expect(model.importChoices == [.history, .passwords])
}

@Test @MainActor
func dataOnlyImportSkipsArcProfilesAbsentFromTheWorkspace() async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let sidebar = OnboardingFixtures.showcaseSidebar.replacingOccurrences(of: "University", with: "Profile 1")
    try sidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
    let session = WorkspaceSession()
    let store = try WorkspaceStore.open(path: path)
    session.store = store
    #expect(store.snapshot(windowId: "onboarding").profiles.map(\.directory) == ["Default"])

    var targets: [String] = []
    let workspace = WorkspaceAdapter(windowID: "onboarding", session: session)
    let model = OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: FakeSetter(),
                                importBrowserData: { choices, profiles, _ in
        #expect(choices == [.history, .passwords])
        targets = profiles.map(\.directory)
        return []
    }, workspaceChanged: { _ in Issue.record("Data-only import wrote the workspace") })

    func drainChecks() async {
        await withCheckedContinuation { completion in
            workspace.enqueue({}) { _ in completion.resume() }
        }
    }
    await drainChecks()
    try #require(model.canImport)
    model.setImportChoice(.workspace, enabled: false)
    model.advance()
    await drainChecks()
    try #require(model.stage == .defaultBrowser)
    model.notNow()
    let deadline = ContinuousClock.now + .seconds(5)
    while model.stage != .done, ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(10))
    }

    #expect(model.stage == .done)
    #expect(targets == ["Default"])
    #expect(model.lines == [.init(id: "profile-skipped-Profile 1",
                                  text: "Profile 1: import the workspace first to bring this profile’s history and passwords.")])
    let controller = OnboardingWindowController(model: model)
    #expect(controller.checkProbe()?.title == "Arc import complete")
}

@Test @MainActor
func anOptionalFileErrorAppearsOnlyInTheFinalReport() throws {
    let setter = FakeSetter()
    let (model, directory) = try onboardingTestModel(OnboardingFixtures.badKeyBindings, setter: setter)
    defer { try? FileManager.default.removeItem(at: directory) }
    model.advance()
    #expect(model.lines.isEmpty)
    #expect(model.stage == .defaultBrowser)
    model.setAsDefault()
    #expect(model.stage == .progress && setter.calls == 0)
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(model.stage == .done)
    #expect(model.summary?.spaces == 3)
    #expect(setter.calls == 1 && model.defaultBrowserCalls == 1)
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    #expect(probe.reportLines.first == "StorableKeyBindings.json: unsupported key bindings version")
    #expect(probe.buttonTitle("onboarding-continue") == "Continue")
    #expect(probe.buttonTitle("onboarding-start-fresh") == nil)
}

@Test @MainActor
func theDefaultBrowserButtonActsOnceAfterTheImportSucceeds() throws {
    let setter = FakeSetter()
    let (model, directory) = try onboardingTestModel(setter: setter)
    defer { try? FileManager.default.removeItem(at: directory) }
    model.advance()
    #expect(model.stage == .defaultBrowser)
    model.notNow()
    #expect(setter.calls == 0 && model.stage == .progress)
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(setter.calls == 0 && model.stage == .done)
    model.restart()
    model.advance()
    model.setAsDefault()
    #expect(setter.calls == 0 && model.stage == .progress)
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(setter.calls == 1 && model.defaultBrowserCalls == 1 && model.stage == .done)
}

@Test @MainActor
func aWorkspaceFailureDoesNotRequestTheDefaultBrowserChange() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let setter = FakeSetter()
    let model = OnboardingModel(storePath: directory.path, data: OnboardingFixtures.showcase,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: setter)
    model.advance()
    #expect(model.stage == .defaultBrowser)
    model.setAsDefault()
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    guard case .error = model.stage else {
        Issue.record("Expected workspace error, got \(model.stage)")
        return
    }
    #expect(setter.calls == 0)
}

@Test @MainActor
func theFlowWalksTheBoardsScreensAndTheProgressScreenRunsTheImport() throws {
    let (model, directory) = try onboardingTestModel()
    defer { try? FileManager.default.removeItem(at: directory) }
    #expect(model.stage == .whatToImport)
    model.advance()
    #expect(model.stage == .defaultBrowser)
    model.advance()
    #expect(model.stage == .progress)
    #expect(model.dotIndex == 4)
    #expect(model.summary == nil)
    // Nothing else calls the import: the progress screen scheduled it.
    RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
    #expect(model.stage == .done)
    #expect(model.summary?.spaces == 3)
    #expect(model.dotIndex == nil)
    // A second run over the same store is the core's idempotent override path.
    model.restart()
    runImport(model)
    #expect(model.summary?.spaces == 3)
}

/// O7: the command bar row is the app's, not the core table's, so a shipping build can hide it.
/// Its matcher is the core's (title prefix or word prefix), not a substring.
@Test @MainActor
func theCommandBarRowMatchesItsWordsAndOnlyCarriesTheCommand() {
    let store = OnboardingCommandStore(base: StubStore())
    #expect(OnboardingCommandStore.commandID == "import_from_arc")
    for query in ["import", "arc", "from", "Import from Arc…"] {
        let rows = store.query(query, history: []).rows
        #expect(rows.count == 1)
        #expect(rows.first?.title == "Import from Arc…")
        if case .command(let id)? = rows.first?.target { #expect(id == "import_from_arc") }
        else { Issue.record("row is not the command") }
    }
    #expect(store.query("settings", history: []).rows.isEmpty)
    #expect(store.query("", history: []).rows.isEmpty)
    // A substring the core would not match stays out.
    #expect(store.query("rom", history: []).rows.isEmpty)
    #expect(store.query("port", history: []).rows.isEmpty)
}

@MainActor
private final class StubStore: CommandBarStore {
    func query(_ text: String, history: [HistoryEntry]) -> CommandBarResult {
        CommandBarResult(rows: [], privateWindow: false)
    }
    func searchTerms(_ text: String) -> String { text }
}

@Test @MainActor
func closingDuringImportKeepsTheReportUntilDismissal() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    var pending: (@MainActor () -> Void)?
    let setter = FakeSetter()
    let model = OnboardingModel(storePath: directory.appendingPathComponent("import.sqlite").path,
                                data: OnboardingFixtures.showcase, detector: OnboardingFixtures.FixtureSourceDetector(),
                                defaultBrowser: setter, schedule: { pending = $0 })
    let controller = OnboardingWindowController(model: model)
    let probe = try #require(controller.checkProbe())
    var dismissed = false
    controller.onDismiss = { dismissed = true }
    #expect(probe.click("onboarding-next"))
    #expect(probe.click("onboarding-set-default"))
    let window = try #require(controller.window)
    window.performClose(nil)
    #expect(!dismissed && model.stage == .progress && controller.window === window)
    let finish = try #require(pending)
    finish()
    #expect(probe.stage == .done && setter.calls == 1 && !dismissed)
    window.performClose(nil)
    #expect(dismissed && setter.calls == 1)
}

@Test(arguments: [false, true]) @MainActor
func syncImportNoticeAppearsOnlyWhileSyncIsOn(active: Bool) async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    try OnboardingFixtures.showcaseSidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"),
                                                atomically: true, encoding: .utf8)
    let session = WorkspaceSession()
    session.store = try active ? WorkspaceStore.openReplicaFixture(path: path, platform: MemorySlot(path))
                               : WorkspaceStore.open(path: path)
    let workspace = WorkspaceAdapter(windowID: "onboarding", session: session)
    let model = OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory,
                                detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: FakeSetter(),
                                importBrowserData: { _, _, _ in [] }, workspaceChanged: { _ in })
    await withCheckedContinuation { completion in
        workspace.enqueue({}) { _ in completion.resume() }
    }
    let view = OnboardingContentView(model: model)
    view.render()
    let message = "Sync is on. Import your workspace on one Mac only. It appears on your other Macs."
    let notices = view.subviews.compactMap { $0 as? NSTextField }.filter { $0.stringValue == message }
    #expect(notices.count == (active ? 1 : 0))
    if let notice = notices.first {
        let workspace = try #require(view.markerFrame("onboarding-choice-Workspace"))
        #expect(workspace.maxX <= notice.frame.minX && workspace.contains(NSPoint(x: workspace.midX, y: notice.frame.midY)))
        #expect(notice.intrinsicContentSize.width <= notice.frame.width)
    }
    #expect(model.canImport && model.importChoices.contains(.workspace))
}

@Test @MainActor
func refusedWorkspaceStillImportsExistingProfilesData() async throws {
    let cases: [(Int, Set<OnboardingImportChoice>, String)] = [
        (1, [.history], "history was"),
        (1, [.passwords], "passwords were"),
        (1, [.history, .passwords], "history and passwords were"),
        (3, [.history, .passwords], "history and passwords were")
    ]
    for (count, selected, subject) in cases {
        let result = selected == [.passwords] ? "Default passwords: 1 added." : "Default history: 1 added."
        let directory = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let path = directory.appendingPathComponent("workspace.sqlite").path
        let session = WorkspaceSession()
        let store = try WorkspaceStore.openReplicaFixture(path: path, platform: MemorySlot(path))
        session.store = store
        let sidebar = OnboardingFixtures.showcaseSidebar.replacingOccurrences(of: "University", with: "Profile 8")
        let original = sidebar.replacingOccurrences(of: #"{"custom":{"_0":{"directoryBasename":"Profile 8"}}}"#, with: #"{"default":true}"#)
        let seed = count == 1 ? original : original.replacingOccurrences(of: #"{"default":true}"#, with: #"{"custom":{"_0":{"directoryBasename":"Profile 7"}}}"#)
        _ = try store.importArcSidebar(windowId: "w", json: seed, windowsJson: nil, keyBindingsJson: nil,
                                       linkRoutingJson: nil, ownerProfile: nil)
        try sidebar.write(to: directory.appendingPathComponent("StorableSidebar.json"), atomically: true, encoding: .utf8)
        let files = try FileManager.default.contentsOfDirectory(atPath: directory.path).sorted()
        var targets: [String] = []
        let workspace = WorkspaceAdapter(windowID: "w", session: session)
        let model = OnboardingModel(storePath: path, workspace: workspace, arcDirectory: directory,
                                    detector: OnboardingFixtures.FixtureSourceDetector(), defaultBrowser: FakeSetter(),
                                    importBrowserData: { choices, profiles, _ in
            #expect(choices == selected)
            targets = profiles.map(\.directory)
            return [.init(id: "default", text: result)]
        }, workspaceChanged: { _ in Issue.record("Refusal triggered workspace refresh or favicon import") })
        func drain() async {
            await withCheckedContinuation { completion in
                workspace.enqueue({}) { _ in completion.resume() }
            }
        }
        await drain()
        model.setImportChoice(.workspace, enabled: true)
        model.setImportChoice(.history, enabled: selected.contains(.history))
        model.setImportChoice(.passwords, enabled: selected.contains(.passwords))
        model.advance()
        await drain()
        try #require(model.stage == .defaultBrowser)
        model.notNow()
        try await waitUntil { model.stage == .confirmImport("Sync couldn’t finish") }
        model.importAnyway()
        let deadline = ContinuousClock.now + .seconds(5)
        while model.stage != .done, ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(10))
        }
        try #require(model.stage == .done)
        let spaces = count == 1 ? "Work" : "Work and 2 other spaces"
        #expect(model.summary == nil)
        #expect(targets == ["Default"])
        #expect(model.lines.map(\.text) == [
            "Workspace was not imported. It would change the profile of \(spaces), and that isn't possible while sync is on. If you already imported it on another Mac, you don't need to import it here. Otherwise, change the profile back in Arc and import again.",
            result,
            "Profile 8: \(subject) not imported, because this profile isn't on this Mac."
        ])
        #expect(try FileManager.default.contentsOfDirectory(atPath: directory.path).sorted() == files)
        let controller = OnboardingWindowController(model: model)
        let probe = try #require(controller.checkProbe())
        probe.layout()
        #expect(probe.title == "Arc import finished")
        let title = try #require(probe.titleFrame(of: "onboarding-line-workspace-refused"))
        #expect(title.height > 34)
    }
}
