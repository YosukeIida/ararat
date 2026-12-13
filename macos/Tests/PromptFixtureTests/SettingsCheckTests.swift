import AppKit
import AraratKit
import Testing
@testable import Ararat
@testable import AraratUI

@Test @MainActor
func defaultDestinationPressWaitsForTheRowMenusEndNotification() throws {
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "atc-menu-order")
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path,
                                   windowID: runtime.windowID, card: NSView(), seedSidebar: true)
    defer { adapter.shutdown() }
    runtime.adapter = adapter
    let workspace = WorkspaceAdapter(windowID: runtime.windowID, session: adapter.session)
    let model = SettingsModel(snapshot: adapter.session.store!.snapshot(windowId: runtime.windowID),
        adapter: workspace, publish: { _ in }, resetWidth: {}, keyBindings: KeyBindingsModel(adapter: workspace),
        airTraffic: AirTrafficModel(adapter: workspace))
    let settings = SettingsWindowController(model: model)
    runtime.settings = settings
    defer { settings.window?.contentViewController = nil }
    let probe = try #require(settings.checkProbe())
    let check = SettingsScreenCheck()
    check.phase = 8
    var waits: [String] = []
    func tick() {
        runtime.settingsAirTrafficTick(probe, check: check, note: { waits.append($0) },
            step: { _ in Issue.record("advanced before a stored route") },
            end: { _, _ in Issue.record("ended before a stored route") },
            finish: { Issue.record("finished before a stored route") },
            capture: { _, _ in Issue.record("captured before a stored route"); return false })
    }
    tick()
    let menu = NSMenu()
    check.watchAirTrafficMenuEnd(menu, row: true)
    tick()
    NotificationCenter.default.post(name: NSMenu.didEndTrackingNotification, object: NSMenu())
    tick()
    #expect(waits == Array(repeating: "row menu tracking ended", count: 3))
    NotificationCenter.default.post(name: NSMenu.didEndTrackingNotification, object: menu)
    tick()
    #expect(waits.last == "row destination stored")
    #expect(check.phase == 8 && check.airTrafficMenuObserver == nil)
}

@Test(arguments: [false, true]) @MainActor
func spaceNameCheckCanWaitForSelectionAfterClosingTheLookPopover(screen: Bool) throws {
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "space-name-check")
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path,
        windowID: runtime.windowID, card: NSView(), seedSidebar: true, session: session)
    runtime.adapter = adapter
    var snapshot = try #require(session.store).snapshot(windowId: runtime.windowID)
    snapshot.selectedId = nil
    runtime.snapshot = snapshot
    let sidebar = SidebarView(snapshot: snapshot)
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    sidebar.onCreatePageChanged = { [weak container] in container?.selectionChanged() }
    runtime.sidebar = sidebar
    runtime.container = container
    let check = SidebarCheck()
    check.phase = 61
    var steps: [Int] = []
    var now = 10.0
    var images: [String] = []
    func tick() {
        runtime.spaceNameTickPhase(screen: screen, check: check, now: { now }, note: { _ in }, trace: { _ in },
            step: { check.phase = $0; steps.append($0) }, finish: { Issue.record("finished before create") },
            capture: { name in
                #expect(sidebar.createSpaceOpen && sidebar.checkCreateSpace.name.isEmpty)
                images.append(name)
                if name == "create-page-100ms" {
                    check.reentrantTicks += 2
                    now += 0.125
                    return false
                }
                return true
            }, click: { _, _ in false },
            row: { runtime.sidebarCheckRow(snapshot.spaces.first, $0) })
    }
    tick()
    #expect(sidebar.selectedRowID != nil)
    #expect(!sidebar.createSpaceOpen && steps.isEmpty)
    container.selectionChanged()
    tick()
    #expect(steps == [7] && sidebar.createSpaceOpen)
    #expect(images == (screen ? ["create-page"] : []))
    #expect(check.selectionReady && runtime.sharedLookProbe == nil)
    tick()
    #expect(check.conditions["create_page_selection"] == true)
    if screen {
        now = 10.09
        tick()
        #expect(images == ["create-page"])
        now = 10.125
        tick()
        now = 10.5
        tick()
        now = 11.99
        tick()
        #expect(images == ["create-page", "create-page-100ms", "create-page-500ms"])
        #expect(sidebar.checkCreateSpace.name.isEmpty)
        now = 12
        tick()
        #expect(images.last == "create-page-2000ms" && images.count == 4)
        let samples = try #require(check.details["create_page_samples"] as? [[String: Any]])
        #expect(samples.compactMap { $0["start_s"] as? Double } == [0, 0.125, 0.5, 2])
        #expect(samples.compactMap { $0["end_s"] as? Double } == [0, 0.25, 0.5, 2])
        #expect(samples.compactMap { $0["reentrant_ticks"] as? Int } == [0, 2, 0, 0])
        #expect(samples.compactMap { $0["ok"] as? Bool } == [true, false, true, true])
    } else {
        #expect(images.isEmpty)
    }
    #expect(sidebar.checkCreateSpace.name == "Research")
}

@Test @MainActor
func shortcutCheckRequiresRecordButtonPress() {
    var conditions = Dictionary(uniqueKeysWithValues: SettingsScreenCheck.conditionNames(.shortcuts).map { ($0, true) })
    for pressed in [nil, false, true] as [Bool?] {
        conditions["record_button_pressed"] = pressed
        let result = SettingsScreenCheck.conditionResults(conditions, mode: .shortcuts)
        #expect(result.values["record_button_pressed"] == (pressed == true))
        #expect(result.failed == (pressed == true ? [] : ["record_button_pressed"]))
    }
}

@Test @MainActor
func settingsWheelsExpireThePauseBeforeReversedPaging() throws {
    let unstamped = try #require(CGEvent(scrollWheelEvent2Source: nil, units: .line, wheelCount: 2, wheel1: 0, wheel2: -5, wheel3: 0))
    #expect(try #require(NSEvent(cgEvent: unstamped)).timestamp == 0)
    let now = ProcessInfo.processInfo.systemUptime
    let live = try #require(SettingsScreenCheck.spaceWheelEvent())
    #expect(live.timestamp >= now && live.timestamp <= ProcessInfo.processInfo.systemUptime)
    var state = SpaceScrollState()
    var pause = -Double.infinity
    for (time, direction, expected) in [(100.0, SpaceScrollDirection.natural, 2), (100.25, .reversed, 0)] {
        let event = try #require(SettingsScreenCheck.spaceWheelEvent(time: time))
        #expect(event.timestamp == time)
        #expect(event.phase.isEmpty && event.momentumPhase.isEmpty)
        let input = SpaceScrollEvent(dx: event.scrollingDeltaX, dy: event.scrollingDeltaY,
                                     inverted: event.isDirectionInvertedFromDevice, time: event.timestamp)
        #expect(state.handle(input, index: 1, count: 3, pitch: 180, direction: direction,
                             wheelPausedUntil: &pause) == .settle(index: expected, offset: 0, switched: true))
        state = SpaceScrollState()
    }
}

// U27a: the `--ararat-screen=` argument reaches the mode through the same two steps `main.swift`
// uses — argument to `screenMode`, then `checkMode`, and every later site parses that check mode
// with `mode`. A name that never maps leaves every settings registration site dark, which is what
// happened before review 1's B1 fix.
@Test @MainActor
func aSettingsScreenArgumentReachesItsModeAndBackThroughTheCheckMode() {
    #expect(SettingsScreenCheck.Mode.screenMode("settings-tabs") == .tabs)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-about") == .about)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-passwords") == .passwords)
    #expect(SettingsScreenCheck.Mode.passwords.paneID == "passwords")
    #expect(SettingsScreenCheck.Mode.screenMode("passwords-real-auth") == .passwordsRealAuth)
    #expect(SettingsScreenCheck.Mode.passwordsRealAuth.paneID == "passwords")
    #expect(SettingsScreenCheck.conditionNames(.passwordsRealAuth).contains("touch_id_hook_off"))
    #expect(SettingsScreenCheck.Mode.screenMode("passwords-touch-id") == .passwordsTouchID)
    #expect(SettingsScreenCheck.Mode.passwordsTouchID.paneID == "passwords")
    #expect(SettingsScreenCheck.conditionNames(.passwordsTouchID).suffix(11) == [
        "fake_auth_off", "list_fixture", "fill_switch_visible", "failure_keeps_locked",
        "unresolved_keeps_locked", "cancel_keeps_locked", "success_unlocks", "fill_fixture",
        "fill_refusal", "fill_success", "capture",
    ])
    #expect(SettingsScreenCheck.conditionNames(.passwords).suffix(11) == [
        "fake_auth", "fixtures", "locked", "search", "detail", "discard_password_edit", "header_fade", "discard_prompt", "keep_editing", "filtered_back", "capture",
    ])
    #expect(SettingsScreenCheck.Mode.about.paneID == "about")
    #expect(SettingsScreenCheck.conditionNames(.about).suffix(2) == ["rows", "capture"])
    #expect(SettingsScreenCheck.Mode.screenMode("settings-shortcuts") == .shortcuts)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-air-traffic") == .airTraffic)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-appearance") == .appearance)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-spaces") == .spaces)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-little-window") == .littleWindow)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-frame") == .frame)
    #expect(SettingsScreenCheck.Mode.screenMode("settings-search") == .search)
    let checkMode = SettingsScreenCheck.Mode.screenMode("settings-tabs")?.checkMode
    #expect(checkMode == "screen-settings-tabs")
    #expect(checkMode.flatMap(SettingsScreenCheck.Mode.mode) == .tabs)
    // Every mode round-trips through both steps, so the argument, the mode and the check mode
    // cannot disagree.
    for mode in SettingsScreenCheck.Mode.allCases {
        #expect(mode.checkMode == "screen-" + mode.rawValue)
        #expect(SettingsScreenCheck.Mode.screenMode(mode.screenArgument) == mode)
        #expect(SettingsScreenCheck.Mode.mode(mode.checkMode) == mode)
        #expect(mode.screenArgument == mode.rawValue)
    }
    // A bare argument is not a check mode, another family's check mode is not a settings mode, and
    // a check mode is not an argument: the two forms stay apart.
    #expect(SettingsScreenCheck.Mode.mode("settings-tabs") == nil)
    #expect(SettingsScreenCheck.Mode.mode("screen-header") == nil)
    #expect(SettingsScreenCheck.Mode.screenMode("screen-settings-tabs") == nil)
    #expect(SettingsScreenCheck.Mode.screenMode("header") == nil)
}

@Test @MainActor
func systemPasswordSubmissionMapsToFailedOrUnverified() {
    let mode = SettingsScreenCheck.Mode.passwordsRealAuth
    let required = SettingsScreenCheck.conditionNames(mode).filter { $0 != "password_unlocks" }
    let passed = Dictionary(uniqueKeysWithValues: required.map { ($0, true) })

    var accepted = PasswordsAuthPrompt.Result()
    let closed = accepted.recordSubmission(.submitted, waitForClose: { true })
    #expect(closed && accepted.actionError == nil && accepted.inputRefusal == nil)

    var rejected = PasswordsAuthPrompt.Result()
    let closedAfterSubmission = rejected.recordSubmission(.submitted, waitForClose: { false })
    #expect(!closedAfterSubmission)
    #expect(rejected.actionError?.contains("stayed open after submission") == true)
    #expect(rejected.inputRefusal == nil)
    var conditions = passed
    conditions["password_unlocks"] = false
    let failed = SettingsScreenCheck.conditionResults(conditions, mode: mode)
    #expect(failed.failed == ["password_unlocks"])

    var refused = PasswordsAuthPrompt.Result()
    let closedAfterRefusal = refused.recordSubmission(.writeRefused(.cannotComplete)) {
        Issue.record("A refused AX write must not wait for submission")
        return false
    }
    #expect(!closedAfterRefusal)
    #expect(refused.actionError == nil)
    let unavailable = SettingsScreenCheck.conditionResults(
        passed, mode: mode, unverified: refused.inputRefusal.map { ["password_unlocks": $0] } ?? [:])
    #expect(unavailable.failed.isEmpty)
    #expect(unavailable.values["password_unlocks"] == nil)
}

@Test
func escapeCancellationRequiresTheAuthorizationWindowToClose() {
    let refusal = "AXCancelButton unavailable"
    #expect(PasswordsAuthPrompt.escapeCancellationError(after: refusal, windowClosed: true) == nil)
    #expect(PasswordsAuthPrompt.escapeCancellationError(after: refusal, windowClosed: false)
        == "AXCancelButton unavailable; the authorization window stayed open after process-directed Escape")
}

@Test @MainActor
func searchSuggestionsSettingsReadAndWriteWithoutABrowserWindowHost() throws {
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "search-suggestions-settings")
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path,
                                   windowID: runtime.windowID, card: NSView(), seedSidebar: true)
    defer { adapter.shutdown() }
    let workspace = WorkspaceAdapter(windowID: runtime.windowID, session: adapter.session)
    let keyBindings = KeyBindingsModel(adapter: workspace)
    let airTraffic = AirTrafficModel(adapter: workspace)
    runtime.workspace = workspace
    runtime.keyBindings = keyBindings
    runtime.airTraffic = airTraffic
    runtime.snapshot = try #require(adapter.session.store).snapshot(windowId: runtime.windowID)
    let model = SettingsModel(snapshot: runtime.snapshot, adapter: workspace, publish: { _ in },
                              resetWidth: {}, keyBindings: keyBindings, airTraffic: airTraffic)
    let settings = SettingsWindowController(model: model, orderWindowFront: { _ in })
    defer { settings.window?.contentViewController = nil }
    runtime.settings = settings

    var stored = false
    var writes: [Bool] = []
    let engine = EngineSearchSuggestionsSettings(isEnabled: { stored }, setEnabled: {
        writes.append($0)
        stored = $0
    })
    #expect(runtime.host == nil)
    runtime.openSettings(searchSuggestions: engine)
    let probe = try #require(settings.checkProbe())
    #expect(!probe.searchSuggestionsEnabled)

    probe.setSearchSuggestionsEnabled(true)
    #expect(stored && probe.searchSuggestionsEnabled)
    probe.setSearchSuggestionsEnabled(false)
    #expect(!stored && !probe.searchSuggestionsEnabled)
    #expect(writes == [true, false])

    runtime.openSettings(searchSuggestions: engine)
    #expect(!probe.searchSuggestionsEnabled)
}

@Test(arguments: [nil, "about", "about-downloading"] as [String?])
@MainActor
func aboutCapturesRestoreTheUpdater(failure: String?) throws {
    _ = NSApplication.shared
    let adapter = WorkspaceAdapter(windowID: "about")
    let model = SettingsModel(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []),
                              adapter: adapter, publish: { _ in }, resetWidth: {},
                              keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
    let settings = SettingsWindowController(model: model, orderWindowFront: { _ in })
    defer { settings.window?.contentViewController = nil }
    let probe = try #require(settings.checkProbe())
    let original = failure == nil ? nil : AboutCheckUpdater(.unavailable)
    model.aboutUpdater = original
    let check = SettingsScreenCheck()
    var names: [String] = []
    var result: Bool?
    for _ in 0..<10 where result == nil {
        result = check.captureAbout(probe) { name in
            names.append(name)
            let updater = model.aboutUpdater
            if name == "about" { #expect(updater === original) }
            else { #expect(updater?.automaticallyChecks == true) }
            switch name {
            case "about-downloading": #expect(updater?.state == .downloading("1.2", 0.45))
            case "about-downloading-unknown": #expect(updater?.state == .downloading("1.2", nil))
            case "about-ready": #expect(updater?.canCheck == false)
            case "about-failed": #expect(updater?.canCheck == true)
            default: break
            }
            return name != failure
        }
    }
    let expected = ["about", "about-notChecked", "about-checking", "about-upToDate", "about-available",
                    "about-downloading", "about-downloading-unknown", "about-ready", "about-failed", "about-noCompatibleUpdate"]
    if let failure {
        let last = try #require(expected.firstIndex(of: failure))
        #expect(names == Array(expected[...last]))
    } else {
        #expect(names == expected)
    }
    #expect(result == (failure == nil))
    #expect(model.aboutUpdater === original)
}
