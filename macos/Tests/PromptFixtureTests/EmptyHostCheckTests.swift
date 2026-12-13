import AppKit
import AraratEngineAPI
@testable import AraratKit
import AraratUI
import ObjectiveC.runtime
import Testing
@testable import Ararat

@Test func allEmptyOnlyExtendsTheDedicatedQuitCheck() throws {
    let base = ["--ararat-screen=quit", "--ararat-empty-host-check"]
    let flag = "--ararat-empty-host-variant=all-empty"
    #expect(try EmptyHostVariant.parse([]) == nil)
    #expect(try EmptyHostVariant.parse(base) == .standard)
    #expect(try EmptyHostVariant.parse(base + [flag]) == .allEmpty)
    for args in [[flag], [base[0], flag], [base[1], flag], base + [flag, flag], base + [flag, base[1]],
                 base + ["--ararat-empty-host-variant"], base + ["--ararat-empty-host-variant=other"],
                 base + [flag, "--ararat-check=empty"], base + [flag, "--ararat-screen=downloads"],
                 base + [flag, "--ararat-quit-confirm-check"]] {
        #expect(throws: EmptyHostVariant.InvalidArguments.self) { try EmptyHostVariant.parse(args) }
    }
}

@Test func missingOrConflictingLifecycleEvidenceDoesNotProveAnotherQuitBranch() {
    let event = "quit_with_apps_close_browsers quit_armed=0 browsers=0"
    #expect(EmptyHostBranch.classify([event]) == .reached)
    #expect(EmptyHostBranch.classify(["quit_termination_accepted quit_armed=0"]) == .other)
    #expect(EmptyHostBranch.classify(["quit_downloads_cancelled"]) == .other)
    #expect(EmptyHostBranch.classify([]) == .unknown)
    #expect(EmptyHostBranch.classify(["quit_confirmation origin=other outcome=accepted"]) == .unknown)
    #expect(EmptyHostBranch.classify([event, "quit_termination_accepted"]) == .unknown)
}

@Test func bothHostsMustStayEmptyAndIdleForASecondAfterTheKeyWindowReturns() {
    var state = EmptyHostReadiness()
    func observe(_ time: Double, empty: Bool = true, key: Bool = true, pending: Bool = false) -> EmptyHostReadiness.Result {
        state.observe(now: time, browsers: 0, liveIDs: [], hostsEmpty: empty, key: key, pending: pending)
    }
    #expect(observe(0, empty: false) == .waiting)
    #expect(observe(1) == .waiting)
    #expect(observe(2, key: false) == .waiting)
    #expect(observe(3, pending: true) == .waiting)
    #expect(observe(4) == .waiting)
    #expect(observe(4.99) == .waiting)
    #expect(observe(5) == .ready)
}

@Test func browserReturningWhileASelectionIsPendingFailsBeforeQuit() {
    var state = EmptyHostReadiness()
    #expect(state.observe(now: 0, browsers: 1, liveIDs: [], hostsEmpty: false, key: true, pending: false) == .waiting)
    #expect(state.observe(now: 1, browsers: 0, liveIDs: [], hostsEmpty: false, key: true, pending: false) == .waiting)
    #expect(state.observe(now: 2, browsers: 1, liveIDs: [], hostsEmpty: false, key: false, pending: true) == .reloadRaced)
}

@Test func replacementTabRevealsAReloadEvenWhenNoSampleSawZeroBrowsers() {
    var state = EmptyHostReadiness()
    state.discarded = ["a", "b"]
    #expect(state.observe(now: 0, browsers: 2, liveIDs: ["a", "b"], hostsEmpty: false, key: true, pending: false) == .waiting)
    #expect(state.observe(now: 1, browsers: 1, liveIDs: ["b"], hostsEmpty: false, key: true, pending: false) == .waiting)
    #expect(state.observe(now: 2, browsers: 1, liveIDs: ["new"], hostsEmpty: false, key: true, pending: false) == .reloadRaced)
}

@MainActor
@Test func emptyingReportsReplacementEvenWhenBrowserCountIsUnchanged() {
    let check = EmptyHostCheck(variant: .allEmpty)
    let hosts = [["window": "A", "tabs": [["live": "first", "item": "one"]]]] as [[String: Any]]
    #expect(check.emptyingChanged(hosts: hosts, browsers: 1))
    #expect(!check.emptyingChanged(hosts: hosts, browsers: 1))
    #expect(check.emptyingChanged(hosts: [["window": "A", "tabs": [["live": "second", "item": "one"]]]], browsers: 1))
    #expect(check.emptyingChanged(hosts: [], browsers: 1))
    #expect(check.emptyingChanged(hosts: [], browsers: 0))
}

@MainActor
private final class EmptyHostTab: NSObject {
    @objc var itemId: String?
    @objc var liveId = ""
    var command: String?
    @objc(closeWithCommandId:) func close(_ id: String) { command = id }
}

@MainActor
@Test func emptyingBothBrowsersLeavesUnloadedRowsForTheNewWindow() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let path = directory.appendingPathComponent("db").path
    let a = try EngineAdapter(path: path, windowID: "A", card: NSView(), seedCheck: true, session: session)
    let b = try EngineAdapter(path: path, windowID: "B", card: NSView(), session: session)
    let store = try #require(session.store)
    let space = try #require(EmptyHostCheck.shownSpace(store.snapshot(windowId: "A")))
    try store.showSpace(windowId: "B", spaceId: space.id)
    let first = try #require(space.today.first)
    let second = try #require(store.createTab(windowId: "B", url: "about:blank?emptyhost").selectedId)
    let tabs = [("A", first.id, a), ("B", second, b)]
    let strips = tabs.map { window, item, _ in
        LiveStrip(window: window, tabs: [LiveTab(offTheRecord: false, profile: .default, liveId: window,
            item: item, opener: nil, navigated: false, url: nil, title: nil)], active: window)
    }
    _ = try store.liveApply(transaction: LiveTransaction(offTheRecord: false, epoch: 1, rev: 0, cause: .engine, strips: strips))
    class_addProtocol(EmptyHostTab.self, objc_getProtocol("ARTabAPI")!)
    for (index, entry) in tabs.enumerated() {
        let (window, item, adapter) = entry
        let tab = EmptyHostTab()
        tab.itemId = item
        tab.liveId = window
        let host = EmptyHostFixture()
        host.all = false
        adapter.windowHost(host.api, discardQuitTab: tab as! any ARTabAPI)
        let command = try #require(tab.command)
        let result = try store.liveApply(transaction: LiveTransaction(offTheRecord: false, epoch: 1, rev: UInt64(index + 1),
            cause: .command(command), strips: [LiveStrip(window: window, tabs: [], active: nil)]))
        #expect(result.applied)
    }
    try store.showSpace(windowId: "C", spaceId: space.id)
    let current = store.snapshot(windowId: "C")
    let rows = try #require(EmptyHostCheck.shownSpace(current)?.today)
    #expect(Set(rows.map(\.id)) == Set(space.today.dropFirst().map(\.id)))
    let row = try #require(rows.first { $0.id != current.selectedId && $0.url != nil })
    #expect(store.liveTab(item: row.id) == nil)
    #expect(try store.selectItem(windowId: "C", id: row.id).selectedId == row.id)
}

@MainActor
private final class EmptyHostFixture: NSObject {
    var all = true
    var closing = false
    var browser = false
    var closes = 0
    @objc func isClosingAll() -> Bool { all }
    @objc func isClosing() -> Bool { closing }
    @objc func hasBrowser() -> Bool { browser }
    @objc func profileDirectory() -> String { "Default" }
    @objc func setWorkspacePageHidden(_ hidden: Bool) {}
    @objc func setProfileDirectory(_ name: String) -> Bool { false }
    @objc func close() { closes += 1 }
    var api: any ARWindowHostAPI {
        class_addProtocol(Self.self, objc_getProtocol("ARWindowHostAPI")!)
        return self as! any ARWindowHostAPI
    }
}

@MainActor
@Test func confirmedBrowsersOnlyCloseRechecksTheHostOnTheNextMainQueueTurn() async throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let engine = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "A", card: NSView())
    let original = EmptyHostFixture()
    let replacement = EmptyHostFixture()
    engine.host = original.api
    func deliver(_ change: () -> Void) async {
        engine.windowHostBrowsersOnlyClosed(original.api)
        #expect(original.closes == 0)
        change()
        await withCheckedContinuation { continuation in DispatchQueue.main.async { continuation.resume() } }
    }
    await deliver { original.all = false }
    original.all = true
    await deliver {
        original.all = false
        engine.windowHostClosingAllCancelled(original.api)
        original.all = true
        engine.windowHostWillBeginClosing(original.api)
    }
    await deliver { original.browser = true }
    original.browser = false
    await deliver { original.closing = true }
    original.closing = false
    await deliver { engine.host = replacement.api }
    #expect(original.closes == 0 && replacement.closes == 0 && !engine.closedWithBrowsers)
    engine.host = original.api
    await deliver {}
    #expect(original.closes == 1 && engine.closedWithBrowsers)
}

@MainActor
@Test func emptyHostUsesTheShownSpaceAndItsProfileForTheSecondWindow() throws {
    let space = SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "named", pinnedId: "pinned", todayId: "today",
                              favoritesId: nil, archiveAfter: .hours12, profileName: "Profile 1", profile: .named("Profile 1"),
                              id: "seed", title: "Space", icon: nil, look: nil, pinnedCollapsed: false,
                              favorites: [], pinned: [], today: [])
    var snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: "seed", selectedId: nil, spaces: [space])
    let target = try #require(EmptyHostCheck.shownSpace(snapshot))
    #expect(target.id == "seed")
    #expect(target.profileName == "Profile 1")
    snapshot.shownSpaceId = "missing"
    #expect(EmptyHostCheck.shownSpace(snapshot) == nil)
}

@Test func emptyHostDoesNotProbeBeforeBothDeadlinesOrBackdateALateSample() {
    #expect(!EmptyHostSample.early.due(2.99))
    #expect(EmptyHostSample.early.timely(3))
    #expect(!EmptyHostSample.late.due(29.99))
    #expect(!EmptyHostSample.early.timely(30))
    #expect(EmptyHostSample.late.timely(30.1))
    #expect(!EmptyHostSample.late.timely(31))
}

@MainActor
@Test func emptyHostAcceptsTheRealQuitPanelWithoutEnteringTheCancelAndRetryCheck() {
    let root = Runtime()
    root.quitMode = "screen-quit"
    let args = ["--ararat-screen=quit"]
    #expect(root.bypassQuitConfirmation(args))
    root.emptyHostCheck = EmptyHostCheck()
    #expect(!root.bypassQuitConfirmation(args + ["--ararat-empty-host-check"]))
    #expect(!root.checksQuitConfirmation)
}

@Test func emptyHostSelectionNeedsBothSelectionsAndAPresentedPage() {
    let responds = EmptyHostSample.selectionResponded
    #expect(!responds("two", "one", "two", true))
    #expect(!responds("two", "two", nil, false))
    #expect(!responds("two", "two", "two", false))
    #expect(responds("two", "two", "two", true))
}

@Test func onlyMissingKeepWithReadyBrowserWindowsExitsThree() {
    #expect(EmptyHostExit.timeout(ready: true, keep: false).rawValue == 3)
    #expect(EmptyHostExit.timeout(ready: false, keep: false).rawValue == 1)
    #expect(EmptyHostExit.timeout(ready: false, keep: true).rawValue == 1)
    #expect(EmptyHostExit.timeout(ready: true, keep: true).rawValue == 1)
    #expect(EmptyHostExit.passed.rawValue == 0)
}

@MainActor
@Test func newWindowNormallyAdoptsTheSavedWindowWhenNoWindowIsOpen() {
    let kept = KeptWindow(id: "A", changedAt: 1, presentation: WindowPresentation(frame: nil, sidebarWidth: nil, sidebarHidden: false), shownSpace: nil)
    let root = Runtime()
    let plan = root.windowPlan(startup: .restoreWindows, kept: [kept], openIDs: [], reopening: true, newWindow: true)
    #expect(plan.adopted?.id == "A")
}

@MainActor
@Test func browsersOnlyQuitKeepsBothWindowsAndClosingANewWindowDeletesOnlyItsRecord() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    let root = Runtime()
    func close(_ id: String, browsersOnly: Bool) throws {
        root.recordWindowClose(id, browsersOnly: browsersOnly)
        try store.closeWindow(windowId: id, quitting: WindowCloseState(closing: true, closingAll: browsersOnly) == .quitting)
        try store.flush()
    }
    func plan(newWindow: Bool) -> LaunchPlan {
        root.windowPlan(startup: .restoreWindows, kept: store.keptWindows(), openIDs: [], reopening: true, newWindow: newWindow)
    }
    _ = try store.createSpace(windowId: "A", name: "Space", spaceId: "space")
    try store.showSpace(windowId: "B", spaceId: "space")
    try close("A", browsersOnly: true)
    try close("B", browsersOnly: true)
    #expect(Set(store.keptWindows().map(\.id)) == ["A", "B"])
    #expect(plan(newWindow: true).adopted == nil)
    try store.showSpace(windowId: "C", spaceId: "space")
    #expect(Set(store.keptWindows().map(\.id)) == ["A", "B", "C"])
    try close("C", browsersOnly: false)
    #expect(Set(store.keptWindows().map(\.id)) == ["A", "B"])
    let adopted = try #require(plan(newWindow: false).adopted)
    try close(adopted.id, browsersOnly: false)
    #expect(Set(store.keptWindows().map(\.id)) == Set(["A", "B"]).subtracting([adopted.id]))
}
