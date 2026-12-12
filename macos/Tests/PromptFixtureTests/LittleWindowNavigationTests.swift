import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import ObjectiveC.runtime
import Testing
@testable import Ararat

@MainActor private final class LittleWindowTestWindow: NSWindow {
    var reportedFrame: NSRect?
    override var frame: NSRect { reportedFrame ?? super.frame }
}

@MainActor private final class LittleWindowNavigationHost: NSObject {
    @objc dynamic weak var delegate: AnyObject?
    let value = LittleWindowTestWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
    var navigated: [String] = []
    var pageURL = "https://example.test/"
    var opened: [String] = []
    var openedProfiles: [String] = []
    var closing = true
    var closeRequests = 0
    @objc(close) func close() { closeRequests += 1 }
    @objc(window) func window() -> NSWindow { value }
    @objc(isClosing) func isClosing() -> Bool { closing }
    @objc(isClosingAll) func isClosingAll() -> Bool { false }
    var profile = "Default"
    @objc(profileDirectory) func profileDirectory() -> String { profile }
    @objc func isPrivateWindow() -> Bool { false }
    @objc(faviconForPageURL:profileDirectory:completion:)
    func favicon(_ url: String, profile: String, completion: @escaping (NSImage?) -> Void) -> Bool { false }
    @objc func cancelSearchSuggestions() {}
    @objc(querySearchSuggestions:completion:)
    func querySearchSuggestions(_ text: String, completion: ([[String: String]]) -> Void) {}
    @objc(tabs) func tabs() -> [Any] { [] }
    @objc(setProfileDirectory:) func setProfileDirectory(_ profile: String) -> Bool { true }
    @objc(extensionManagementURL:) func extensionManagementURL(_ id: String) -> String? { "chrome://extensions/?id=\(id)" }
    @objc(navigationTarget) func navigationTarget() -> NSDictionary? { nil }
    @objc(navigateLittleWindow:) func navigateLittleWindow(_ url: String) -> Bool { navigated.append(url); pageURL = url; return true }
    @objc(openURL:commandId:itemId:profile:external:untrusted:historyStamp:)
    func openURL(_ url: String, commandId: String, itemId: String, profile: String, external: Bool, untrusted: Bool, historyStamp: UInt64) -> Bool {
        opened.append(url)
        openedProfiles.append(profile)
        return true
    }
}

@Test @MainActor
func littleWindowIgnoresAnEmptyFrameAfterClosing() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin", card: NSView(), seedCheck: true, session: session)
    let origin = Runtime(windowID: "origin")
    origin.adapter = adapter
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    host.value.reportedFrame = NSRect(x: 200, y: 150, width: 720, height: 480)
    controller.saveFrame(debounced: true)
    host.value.reportedFrame = .zero
    controller.saveFrame()
    let stored = session.queue.sync { session.store?.littleWindowFrame() }
    #expect(stored == LittleWindowFrame(x: 200, y: 150, width: 720, height: 480))
}

@Test @MainActor
func littleWindowCommandBarSubmitsToItsPopupHost() async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin", card: NSView(), seedCheck: true, session: session)
    let origin = Runtime(windowID: "origin")
    origin.adapter = adapter
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    controller.openCommandBar()
    #expect(controller.checkCommandBar?.panel.isVisible == false)
    #expect(!host.value.isVisible)
    controller.checkTypeCommandBar("https://example.test/")
    controller.checkCommitCommandBar()
    for _ in 0..<100 where host.navigated.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
    #expect(host.navigated == ["https://example.test/"])
    #expect(controller.checkCommandBar?.controller.storeReadyAtSubmission == false)
}

@Test @MainActor
func littleWindowFixtureAndWebAddressAreOpenURLInTheRealStore() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin", card: NSView(), seedCheck: true, session: session)
    defer { _ = adapter }
    let index = try session.queue.sync { try #require(session.store).commandBarSession(windowId: "origin", privateWindow: false) }
    let store = LittleWindowCommandStore(session: index)
    let bar = CommandBarController()
    bar.open(mode: .editURL, prefill: nil, store: store)
    for url in [LittleWindowCheckState.fixtureURL(port: 12345), "https://example.test/"] {
        bar.update(query: url)
        #expect(bar.result.rows.first?.target == .openUrl(url: url))
        #expect(!URLFieldContent(url: url, hasTab: true).showsPlaceholder)
    }
    bar.update(query: "data:text/html,<title>Little Window page</title>")
    if case .searchTerms = bar.result.rows.first?.target {} else { Issue.record("The old fixture must be classified as search") }
    bar.update(query: "https://example.test/")
    bar.commit(forceNewTab: false)
    #expect(bar.storeReadyAtSubmission)
    bar.open(mode: .editURL, prefill: "https://example.test/", store: store)
    bar.commit(try #require(bar.result.rows.first))
    #expect(bar.storeReadyAtSubmission)
}

@Test @MainActor
func littleWindowCommandBarSessionFailureClosesThePendingCommit() async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let origin = Runtime(windowID: "unopened")
    origin.workspace = WorkspaceAdapter(windowID: "unopened")
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    controller.openCommandBar()
    let bar = try #require(controller.checkCommandBar)
    controller.checkTypeCommandBar("https://example.test/")
    controller.checkCommitCommandBar()
    for _ in 0..<100 where bar.controller.isOpen { try await Task.sleep(for: .milliseconds(10)) }
    #expect(!bar.controller.isOpen)
    #expect(host.navigated.isEmpty)
    #expect(!host.value.isVisible && !bar.panel.isVisible)
}

@Test(arguments: [true, false]) @MainActor
func settingsManageOpensOnlyAfterShowingTheProfileSpace(succeeds: Bool) async throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let runtime = Runtime(windowID: "origin")
    runtime.adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin",
                                        card: NSView(), seedLittleWindow: true, session: session)
    let workspace = WorkspaceAdapter(windowID: "origin", session: succeeds ? session : WorkspaceSession())
    runtime.workspace = workspace
    runtime.snapshot = try session.queue.sync { try #require(session.store).snapshot(windowId: "origin") }
    #expect(runtime.snapshot.shownSpaceId == "little-work")
    if !succeeds {
        try session.queue.sync { try #require(session.store).showSpace(windowId: "origin", spaceId: "named") }
    }
    let before = try #require(runtime.snapshot.spaces.first { $0.id == "named" })
    runtime.manageExtensionFromSettings(profile: "Profile 1", id: "extension-id")
    await withCheckedContinuation { done in
        workspace.snapshot { _ in done.resume() }
    }
    let snapshot = try session.queue.sync { try #require(session.store).snapshot(windowId: "origin") }
    let after = try #require(snapshot.spaces.first { $0.id == "named" })
    #expect(snapshot.shownSpaceId == "named")
    #expect(after.todayCount == before.todayCount + (succeeds ? 1 : 0))
    if succeeds {
        #expect(after.today.first { $0.id == snapshot.selectedId }?.url == "chrome://extensions/?id=extension-id")
    }
}

@Test(arguments: ["Default", "Profile 1"]) @MainActor
func managingAnExtensionOpensAnOriginTabAndKeepsTheLittleWindowPage(profile: String) async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin", card: NSView(), seedLittleWindow: true, session: session)
    let originHost = LittleWindowNavigationHost()
    originHost.closing = false
    let origin = Runtime(windowID: "origin")
    origin.host = originHost as? any ARWindowHostAPI
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    origin.adapter = adapter
    adapter.attach(origin.host!)
    origin.snapshot = try session.queue.sync { try #require(session.store).snapshot(windowId: "origin") }

    let popupHost = LittleWindowNavigationHost()
    popupHost.profile = profile
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = popupHost as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: profile, frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    let item = NSMenuItem()
    item.representedObject = "extension-id"
    controller.perform(NSSelectorFromString("menuManageExtension:"), with: item)
    for _ in 0..<100 where originHost.opened.isEmpty { try await Task.sleep(for: .milliseconds(10)) }
    #expect(originHost.opened == ["chrome://extensions/?id=extension-id"])
    #expect(originHost.openedProfiles == [profile])
    let shown = session.queue.sync { session.store?.snapshot(windowId: "origin").shownSpaceId }
    #expect(shown == (profile == "Default" ? "little-work" : "named"))
    #expect(popupHost.pageURL == "https://example.test/")
}

@Test @MainActor
func littleWindowNavigatesItsOwnPopupWithoutAWorkspaceTarget() {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let origin = Runtime(windowID: "origin")
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    controller.navigate(to: "https://example.test/")
    #expect(host.navigated == ["https://example.test/"])
}

@Test @MainActor
func littleWindowArchivesOnlyAfterTheWindowActuallyCloses() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin", card: NSView(), seedCheck: true, session: session)
    let origin = Runtime(windowID: "origin")
    origin.adapter = adapter
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    let host = LittleWindowNavigationHost()
    host.closing = false
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: "https://closed.test", commandBarVisible: false)
    defer { popup.littleWindow = nil }
    let count = session.queue.sync { session.store!.snapshot(windowId: "origin").archive.count }
    controller.close()
    #expect(host.closeRequests == 1)
    #expect(session.queue.sync { session.store!.snapshot(windowId: "origin").archive.count } == count)
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    let archive = session.queue.sync { session.store!.snapshot(windowId: "origin").archive }
    #expect(archive.count == count + 1)
    #expect(archive.first?.url == "https://closed.test")
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    #expect(session.queue.sync { session.store!.snapshot(windowId: "origin").archive.count } == count + 1)
}
