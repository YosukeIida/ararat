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

@MainActor private final class PopupNavigationTab: NSObject {
    @objc dynamic var url = "https://private.test/page"
    @objc dynamic var title = "Page"
    @objc dynamic var liveId = "active"
    @objc var registrableDomain: String? { nil }
    @objc var passwordOffer: ARPasswordOfferState { ARPasswordOfferState() }
}

@MainActor private final class LittleWindowNavigationHost: NSObject {
    @objc dynamic weak var delegate: AnyObject?
    let value = LittleWindowTestWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
    var navigated: [String] = []
    var commands: [String] = []
    var pageFocus: [Bool] = []
    @objc(focusLittleWindowPageReverse:) func focusPage(_ reverse: Bool) -> Bool {
        pageFocus.append(reverse)
        return value.makeFirstResponder(nil)
    }
    @objc(runCommand:) func runCommand(_ command: String) -> Bool { commands.append(command); return true }
    var pageURL = "https://example.test/"
    var opened: [String] = []
    var openedProfiles: [String] = []
    var closing = true
    var closeRequests = 0
    var openPopup: ((String, String, NSRect, Bool, Bool) -> Bool)?
    @objc(openLittleWindow:profile:frame:external:untrusted:)
    func openLittleWindow(_ url: String, profile: String, frame: NSRect, external: Bool, untrusted: Bool) -> Bool {
        openedProfiles.append(profile)
        return openPopup?(url, profile, frame, external, untrusted) ?? false
    }
    @objc func refreshPeekPreferences() {}
    @objc(configureBlocked:pending:fallback:checkpointForCheck:)
    func configureBlocked(_ directories: [String], pending: String?, fallback: String?, checkpoint: String?) {}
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
    @objc(resolveSearchURL:completion:)
    func resolveSearchURL(_ text: String, completion: @escaping (String?) -> Void) {
        completion(text == "little window test" ? "https://search.test/results" : nil)
    }
    @objc(querySearchSuggestions:completion:)
    func querySearchSuggestions(_ text: String, completion: ([[String: String]]) -> Void) {}
    var pages: [PopupNavigationTab] = []
    @objc(tabs) func tabs() -> [Any] { pages }
    @objc(setProfileDirectory:) func setProfileDirectory(_ profile: String) -> Bool { self.profile = profile; return true }
    var browserReady = true
    @objc(hasBrowserForProfile:) func hasBrowser(forProfile name: String) -> Bool { browserReady && name == profile }
    @objc(prepareTransferProfile:) func prepareTransferProfile(_ name: String) { browserReady = true }
    var extensions: [[String: Any]] = []
    @objc(extensionActionsWithIconSize:)
    func extensionActions(withIconSize size: UInt) -> [[String: Any]] { extensions }
    @objc(setExtensionAnchor:) func setExtensionAnchor(_ rect: NSRect) {}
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
func littleWindowTabTraversal() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = LittleWindowNavigationHost()
    let api = try #require(host as? any ARWindowHostAPI)
    let popup = PopupHost()
    popup.host = api
    popup.rootView.addSubview(popup.card)
    let window = host.value
    window.contentView = popup.rootView
    let origin = Runtime(windowID: "origin")
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default",
                                            frame: .zero, url: nil, commandBarVisible: false)
    let previous = URLFieldButton.fullKeyboardAccess
    defer {
        URLFieldButton.fullKeyboardAccess = previous
        controller.close()
        popup.littleWindow = nil
    }
    let delegate: any ARWindowHostDelegate = popup
    let bar = controller.bar
    bar.model.pageURL = "about:blank"
    window.contentView?.layoutSubtreeIfNeeded()
    @MainActor func tab(_ reverse: Bool) throws -> Bool {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero,
            modifierFlags: reverse ? .shift : [], timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48))
        return controller.filterKeyDown(event) == nil
    }
    URLFieldButton.fullKeyboardAccess = { false }
    #expect(delegate.windowHost?(api, takeLittleWindowFocus: false) != true)
    URLFieldButton.fullKeyboardAccess = { true }
    #expect(try !tab(false))
    let stops = ["Profile", "Address", "Copy Link", "Extensions", "Choose a space"]
    for reverse in [false, true] {
        try #require(delegate.windowHost?(api, takeLittleWindowFocus: reverse) == true)
        for label in reverse ? Array(stops.reversed()) : stops {
            let button = try #require(window.firstResponder as? NSButton)
            #expect(button.accessibilityLabel()?.hasPrefix(label) == true)
            #expect(try tab(reverse))
        }
    }
    #expect(host.pageFocus == [false, true])
    bar.profileEnabled = false
    bar.model.pageURL = nil
    bar.model.passwordOfferTitle = "Save password"
    bar.model.updateHistory(active: "a", tabs: [["live_id": "a", "canGoBack": true]])
    try #require(delegate.windowHost?(api, takeLittleWindowFocus: false) == true)
    #expect((window.firstResponder as? NSButton)?.accessibilityLabel() == "Back")
    #expect(try tab(false))
    #expect((window.firstResponder as? NSButton)?.accessibilityLabel()?.hasPrefix("Address") == true)
    #expect(try tab(false))
    #expect(window.firstResponder === controller.checkPasswordOfferButton)
    #expect(try tab(false))
    #expect((window.firstResponder as? NSButton)?.accessibilityLabel() == "Extensions")
}

@Test @MainActor
func littleWindowExtensionsRefreshAfterOpening() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let origin = Runtime(windowID: "origin")
    origin.browserCheckMode = "screen-little-window"
    func open(_ profile: String) throws -> (LittleWindowNavigationHost, LittleWindowController) {
        let host = LittleWindowNavigationHost()
        host.profile = profile
        let popup = PopupHost()
        popup.host = try #require(host as? any ARWindowHostAPI)
        popup.rootView.addSubview(popup.card)
        host.value.contentView = popup.rootView
        let controller = LittleWindowController(popup: popup, origin: origin, profile: profile,
                                                frame: .zero, url: nil, commandBarVisible: false)
        host.value.animationBehavior = .none
        host.value.orderFront(nil)
        return (host, controller)
    }
    let (host, controller) = try open("Profile 1")
    let popup = controller.popup
    let api = try #require(popup.host)
    defer {
        controller.close()
        popup.littleWindow = nil
        host.value.orderOut(nil)
    }

    controller.showExtensions()
    let panel = try #require(controller.checkExtensionPanel)
    try #require(panel.checkItems.isEmpty)
    let emptyLabel = try #require(panel.subviews.compactMap { $0 as? NSTextField }.first)
    #expect(emptyLabel.stringValue == "No extensions" && !emptyLabel.isHidden)
    let oneRowSize = panel.bounds.size

    let first: [String: Any] = ["id": "loaded-extension", "enabled": true]
    host.extensions = [first]
    popup.extensionActionsChanged(forWindowHost: api)
    try #require(controller.checkExtensionPanel?.checkItems == ["loaded-extension"])
    #expect(emptyLabel.isHidden)
    let row = try #require(panel.subviews.compactMap { $0 as? ExtensionActionsRow }.first)
    let button = try #require(row.checkButton("loaded-extension"))
    let panelWindow = try #require(panel.window)
    try #require(panelWindow.makeFirstResponder(button) && panelWindow.firstResponder === button)

    let extraIDs = (2...5).map { "extension-\($0)" }
    host.extensions += extraIDs.map { ["id": $0, "enabled": true] }
    popup.extensionActionsChanged(forWindowHost: api)
    #expect(panel.bounds.height == oneRowSize.height + 32)
    #expect(panel.bounds.width == oneRowSize.width)
    #expect(panel.checkItems == ["loaded-extension"] + extraIDs)
    #expect(panel.window === panelWindow && panelWindow.firstResponder === button)
    panel.layoutSubtreeIfNeeded()
    let lastTile = try #require(row.checkButton("extension-5"))
    #expect(panel.bounds.contains(panel.convert(lastTile.bounds, from: lastTile)))

    let menu = try #require(button.menuProvider?(button.item, button))
    let menuDelegate = try #require(menu.delegate)
    menuDelegate.menuWillOpen?(menu)
    host.extensions = [["id": "extension-5", "enabled": true]]
    popup.extensionActionsChanged(forWindowHost: api)
    #expect(controller.checkExtensionPanel === panel)
    #expect(panel.checkItems == ["loaded-extension"] + extraIDs)
    #expect(menu.item(withTitle: "Manage Extension")?.isEnabled == true)
    menuDelegate.menuDidClose?(menu)
    #expect(panel.bounds.size == oneRowSize)
    #expect(panel.checkItems == ["extension-5"])

    controller.closeMenus()
    #expect(controller.checkExtensionPanel == nil)
    host.extensions = []
    popup.extensionActionsChanged(forWindowHost: api)
    #expect(controller.checkExtensionPanel == nil)
    #expect(panel.checkItems == ["extension-5"])
    controller.close()
    host.value.orderOut(nil)

    let (newHost, replacement) = try open("Profile 2")
    let newPopup = replacement.popup
    defer {
        replacement.close()
        newPopup.littleWindow = nil
        newHost.value.orderOut(nil)
    }
    replacement.showExtensions()
    let replacementPanel = try #require(replacement.checkExtensionPanel)
    try #require(replacementPanel.checkItems.isEmpty)
    newHost.extensions = [["id": "replacement-extension"]]
    popup.extensionActionsChanged(forWindowHost: api)
    newPopup.extensionActionsChanged(forWindowHost: api)
    #expect(replacementPanel.checkItems.isEmpty)
    newPopup.extensionActionsChanged(forWindowHost: try #require(newPopup.host))
    #expect(replacementPanel.checkItems == ["replacement-extension"])
    #expect(panel.checkItems == ["extension-5"])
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
    #expect(controller.window?.isRestorable == false)
    defer { controller.close(); popup.littleWindow = nil }
    host.value.reportedFrame = NSRect(x: 200, y: 150, width: 720, height: 480)
    controller.saveFrame(debounced: true)
    host.value.reportedFrame = .zero
    controller.saveFrame()
    let stored = session.queue.sync { session.store?.littleWindowFrame() }
    #expect(stored == LittleWindowFrame(x: 200, y: 150, width: 720, height: 480))
}

@MainActor private final class HistoryKeyPage: NSTextView {
    var keys: [String] = []
    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        keys.append(event.charactersIgnoringModifiers ?? "")
        return true
    }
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
    class_addProtocol(PopupNavigationTab.self, objc_getProtocol("ARTabAPI")!)
    let page = PopupNavigationTab()
    page.url = "https://example.test/article?q=1"
    host.pages = [page]
    controller.refreshModel()
    let address = try #require(controller.bar.subviews.compactMap { $0 as? NSButton }.first {
        $0.accessibilityLabel()?.hasPrefix("Address") == true
    })
    #expect(address.accessibilityPerformPress())
    #expect(controller.checkCommandBar?.controller.fieldText == page.url)
    #expect(controller.checkCommandBar?.controller.fieldTextSelected == true)
    #expect(controller.checkCommandBar?.panel.isVisible == false)
    #expect(!host.value.isVisible)
    controller.checkTypeCommandBar("https://example.test/")
    controller.checkCommitCommandBar()
    try await waitUntil(interval: .milliseconds(10)) { !host.navigated.isEmpty }
    #expect(host.navigated == ["https://example.test/"])
    #expect(controller.checkCommandBar?.controller.storeReadyAtSubmission == false)
    let api = try #require(popup.host)
    popup.windowHost(api, performWorkspaceCommand: "new_tab")
    #expect(controller.checkCommandBarOpen)
    #expect(controller.checkCommandBarFieldText == "")
    #expect(controller.checkCommandBar?.controller.mode == .newTab)
    controller.checkTypeCommandBar("little window test")
    controller.checkCommitCommandBar()
    for _ in 0..<100 where host.navigated.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
    #expect(host.navigated == ["https://example.test/", "https://search.test/results"])
    origin.workspace = nil
    for mode in [CommandBarMode.newTab, .editURL] {
        let count = host.navigated.count
        controller.openCommandBar(mode)
        controller.checkTypeCommandBar("https://example.test/closed")
        controller.checkCommitCommandBar()
        for _ in 0..<100 where host.navigated.count == count { try await Task.sleep(for: .milliseconds(10)) }
        #expect(host.navigated.dropFirst(count) == ["https://example.test/closed"])
    }
    #expect(host.opened.isEmpty)
    let rows: [[String: Any]] = [["live_id": page.liveId, "canGoBack": true, "canGoForward": true]]
    controller.updateHistory(active: page.liveId, tabs: rows)
    let editor = HistoryKeyPage(frame: NSRect(x: 0, y: 0, width: 200, height: 100))
    host.value.contentView?.addSubview(editor)
    #expect(host.value.makeFirstResponder(editor))
    for enabled in [true, false] {
        controller.bar.historyEnabled = enabled
        editor.keys = []
        for (key, code) in [("[", 33), ("]", 30)] as [(String, UInt16)] {
            let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                timestamp: 0, windowNumber: host.value.windowNumber, context: nil, characters: key,
                charactersIgnoringModifiers: key, isARepeat: false, keyCode: code))
            if let passed = controller.filterKeyDown(event) {
                #expect(passed === event)
                #expect(editor.performKeyEquivalent(with: passed))
            }
        }
        #expect(editor.keys == (enabled ? ["[", "]"] : []))
        #expect(host.commands.isEmpty)
    }
    controller.bar.historyEnabled = true
    let buttons = controller.bar.subviews.compactMap { $0 as? NSButton }
    let back = try #require(buttons.first { $0.accessibilityLabel() == "Back" })
    let forward = try #require(buttons.first { $0.accessibilityLabel() == "Forward" })
    back.performClick(nil)
    forward.performClick(nil)
    page.liveId = "replaced"
    back.performClick(nil)
    #expect(host.commands == ["little_back", "little_forward"])
    controller.refreshModel()
    #expect(!back.isEnabled && !forward.isEnabled)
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
    try await waitUntil(interval: .milliseconds(10)) { !bar.controller.isOpen }
    #expect(!bar.controller.isOpen)
    #expect(host.navigated.isEmpty)
    #expect(!host.value.isVisible && !bar.panel.isVisible)
}

@Test(arguments: [true, false]) @MainActor
func settingsManageOpensOnlyAfterShowingTheProfileSpace(succeeds: Bool) async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let runtime = Runtime(windowID: "origin")
    let adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin",
                                    card: NSView(), seedLittleWindow: true, session: session)
    let host = LittleWindowNavigationHost()
    host.closing = false
    runtime.host = host as? any ARWindowHostAPI
    runtime.adapter = adapter
    adapter.attach(try #require(runtime.host))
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
        workspace.snapshot { _ in
            session.queue.async {
                DispatchQueue.main.async { done.resume() }
            }
        }
    }
    let snapshot = try session.queue.sync { try #require(session.store).snapshot(windowId: "origin") }
    let after = try #require(snapshot.spaces.first { $0.id == "named" })
    #expect(snapshot.shownSpaceId == "named")
    #expect(after.todayCount == before.todayCount + (succeeds ? 1 : 0))
    #expect(host.opened == (succeeds ? ["chrome://extensions/?id=extension-id"] : []))
    #expect(host.openedProfiles == (succeeds ? ["Profile 1"] : []))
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
    try await waitUntil(interval: .milliseconds(10)) { !originHost.opened.isEmpty }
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
func littleWindowReportsTheAddressWhenTheStoreIsUnavailable() async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let origin = Runtime(windowID: "origin")
    origin.workspace = WorkspaceAdapter(windowID: "origin")
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default",
                                            frame: .zero, url: host.pageURL, commandBarVisible: false)
    var address: String?
    controller.presentArchiveFailure = { address = $0.informativeText }
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    try await waitUntil(interval: .milliseconds(10)) { address != nil }
    #expect(address == host.pageURL)
}

@Test(arguments: [false, true]) @MainActor
func littleWindowPersistenceAfterCloseAndRelaunch(pagePopup: Bool) throws {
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
    let original = LittleWindowFrame(x: 100, y: 120, width: 520, height: 360)
    origin.workspace?.setLittleWindowFrame(original)
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default",
                                            frame: .zero, url: "https://closed.test",
                                            source: pagePopup ? .page : .user, commandBarVisible: false)
    defer { popup.littleWindow = nil }
    host.value.reportedFrame = NSRect(x: 200, y: 150, width: 640, height: 408)
    controller.saveFrame()
    let expected = pagePopup ? original : LittleWindowFrame(x: 200, y: 150, width: 640, height: 408)
    #expect(session.queue.sync { session.store?.littleWindowFrame() } == expected)
    func restoredWindows(_ kept: [KeptWindow]) -> [String] {
        let plan = origin.windowPlan(startup: .restoreWindows, kept: kept, openIDs: [],
                                     reopening: false, newWindow: false)
        return plan.restores.map(\.id)
    }
    #expect(restoredWindows(session.queue.sync { session.store!.keptWindows() }) == ["origin"])
    let count = session.queue.sync { session.store!.snapshot(windowId: "origin").archive.count }
    controller.close()
    #expect(host.closeRequests == 1)
    #expect(session.queue.sync { session.store!.snapshot(windowId: "origin").archive.count } == count)
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    let archive = session.queue.sync { session.store!.snapshot(windowId: "origin").archive }
    let expectedCount = pagePopup ? count : count + 1
    #expect(archive.count == expectedCount)
    #expect(archive.contains { $0.url == "https://closed.test" } == !pagePopup)
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    adapter.shutdown()
    let reopened = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    #expect(reopened.littleWindowFrame() == expected)
    #expect(reopened.snapshot(windowId: "origin").archive.count == expectedCount)
    #expect(restoredWindows(reopened.keptWindows()) == ["origin"])
}

@Test @MainActor
func littleWindowCopyToastShowsAndAnnouncesLinkCopiedOnce() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let origin = Runtime()
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = host as? any ARWindowHostAPI
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    var announcements: [String] = []
    controller.checkToastAnnouncement = { announcements.append($0) }
    popup.rootView.frame = NSRect(x: 0, y: 0, width: 640, height: 400)

    controller.showLinkCopied()
    popup.rootView.layoutSubtreeIfNeeded()

    #expect(popup.card.frame.width == 640)
    #expect(popup.card.frame.contains(controller.checkToastFrame))
    #expect(controller.checkToastVisible)
    #expect(controller.checkToastMessage == "Link copied")
    #expect(controller.checkToastFrame.height == 40)
    let windowToastIcon = controller.checkToastIcon
    let label = try #require(windowToastIcon?.superview?.subviews.compactMap { $0 as? NSTextField }.first)
    #expect(!label.isSelectable)
    #expect(windowToastIcon.map { $0.alignmentRect(forFrame: $0.frame).size } == NSSize(width: 14, height: 14))
    #expect(windowToastIcon?.isAccessibilityHidden() == true)
    #expect(announcements == ["Link copied"])

    popup.rootView.setFrameSize(LittleWindowMetrics.minimumSize)
    let notice = try #require(SpotifyPlayback.proxy.notice)
    controller.showAnnouncedToast(notice, seconds: 5)
    popup.rootView.layoutSubtreeIfNeeded()
    #expect(label.stringValue == notice && !label.isSelectable)
    #expect(popup.card.frame.contains(controller.checkToastFrame))
    let cell = try #require(label.cell)
    #expect(cell.cellSize(forBounds: label.bounds).height <= label.bounds.height + 1)
}

@Test @MainActor
func littleWindowRefusedProfileSwitchKeepsThePage() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let origin = Runtime()
    let host = LittleWindowNavigationHost()
    host.closing = false
    origin.host = host as? any ARWindowHostAPI
    origin.workspace = WorkspaceAdapter(windowID: "origin")
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    popup.host = origin.host
    let controller = LittleWindowController(popup: popup, origin: origin, profile: "Default", frame: .zero, url: host.pageURL, commandBarVisible: false)
    defer { controller.close(); popup.littleWindow = nil }
    controller.reopenInProfile("Removed")
    #expect(controller.checkToastVisible)
    #expect(controller.checkToastMessage == "Couldn’t switch profiles")
    #expect(controller.bar.profileEnabled)
    controller.showLinkCopied()
    controller.reopenInProfile("Removed")
    #expect(controller.checkToastMessage == "Couldn’t switch profiles")
    #expect(controller.checkToastIcon == nil)
    #expect(host.closeRequests == 0)
    #expect(controller.profileName == "Default")
}

@Test(arguments: ["close", "willClose", "retry", "page"]) @MainActor
func littleWindowProfileSwitchRetriesOnlyWhileOpen(action: String) throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARProfileDeletionAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let host = LittleWindowNavigationHost()
    host.closing = false
    let previous = Launcher.profileDeletion
    defer { Launcher.profileDeletion = previous }
    let deletion = try ProfileDeletion(engine: try #require(host as? any ARProfileDeletionAPI),
                                       userData: directory.path, arguments: [], checkScenario: nil)
    Launcher.profileDeletion = deletion
    let origin = Runtime(windowID: "origin")
    origin.adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin",
                                       card: NSView(), seedLittleWindow: true, session: deletion.session)
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: deletion.session)
    origin.host = host as? any ARWindowHostAPI
    var retries: [(DispatchTime) -> Void] = []
    origin.scheduleLittleWindowRetry = { retries.append($0) }
    func popup(_ host: LittleWindowNavigationHost) -> PopupHost {
        let popup = PopupHost()
        popup.rootView.addSubview(popup.card)
        popup.host = host as? any ARWindowHostAPI
        return popup
    }
    let old = LittleWindowNavigationHost()
    old.closing = false
    let page = action == "page"
    let controller = LittleWindowController(popup: popup(old), origin: origin, profile: "Default",
                                            frame: page ? NSRect(x: 80, y: 100, width: 400, height: 288) : .zero,
                                            url: old.pageURL, source: page ? .page : .user, commandBarVisible: false)
    defer {
        host.openPopup = nil
        controller.close()
        controller.popup.littleWindow = nil
        for window in origin.littleWindows { window.close(); window.popup.littleWindow = nil }
    }
    controller.reopenInProfile("Profile 1")
    controller.reopenInProfile("Removed")
    controller.reopenInProfile("Profile 1")
    #expect(!controller.bar.profileEnabled)
    #expect(!controller.checkToastVisible)
    #expect(old.closeRequests == 0)
    #expect(host.openedProfiles == ["Profile 1"])
    try #require(retries.count == 1)
    if action == "close" || action == "willClose" {
        if action == "close" { controller.close() }
        else { NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: old.value) }
        retries.removeFirst()(.now())
        #expect(host.openedProfiles == ["Profile 1"])
        #expect(retries.isEmpty)
        #expect(!controller.checkToastVisible)
        return
    }
    retries.removeFirst()(.distantFuture)
    #expect(controller.checkToastVisible)
    #expect(controller.checkToastMessage == "Couldn’t switch profiles")
    #expect(controller.bar.profileEnabled)
    #expect(old.closeRequests == 0)
    controller.reopenInProfile("Profile 1")
    try #require(retries.count == 1)
    let externalHost = LittleWindowNavigationHost()
    let replacement = LittleWindowNavigationHost()
    let frame = old.value.frame
    var externalWindow: NSWindow?
    host.openPopup = { url, profile, bounds, external, untrusted in
        #expect(external == untrusted)
        #expect(url == (external ? "https://external.test/" : old.pageURL))
        if !external || !page { #expect(bounds == frame) }
        #expect(old.closeRequests == (external ? 1 : 0))
        if !external {
            origin.openLittleWindow(url: "https://external.test/", profile: "Default", frame: frame,
                                    external: true, untrusted: true) { externalWindow = $0 }
        }
        #expect(Launcher.installLittleWindow(popup(external ? externalHost : replacement), profile: profile))
        return true
    }
    retries.removeFirst()(.now())
    #expect(old.closeRequests == 1)
    #expect(origin.littleWindows.map(\.profileName) == ["Profile 1"])
    #expect(origin.littleWindows.first?.window === replacement.value)
    #expect(origin.littleWindows.first?.initialURL == old.pageURL)
    #expect(origin.littleWindows.first?.window?.frame == frame)
    #expect(host.profile == "Default")
    try #require(retries.count == 1)
    retries.removeFirst()(.now())
    #expect(externalWindow === externalHost.value)
    #expect(origin.littleWindows.map(\.profileName) == ["Profile 1", "Default"])
    #expect(retries.isEmpty)
    if page {
        #expect(frame.size == NSSize(width: 400, height: 288))
        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: replacement.value)
        let session = deletion.session
        #expect(session.queue.sync { session.store?.littleWindowFrame() } == nil)
        #expect(session.queue.sync { session.store?.snapshot(windowId: "origin").archive.isEmpty } == true)
        #expect(session.queue.sync { session.store?.keptWindows().map(\.id) } == ["origin"])
    }
}

@Test @MainActor
func privatePagePopupLeavesTheRegularFrameArchiveAndRestorePlanUntouched() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("db").path
    let session = WorkspaceSession()
    let origin = Runtime(windowID: "origin")
    origin.adapter = try EngineAdapter(path: path, windowID: "origin", card: NSView(), seedCheck: true, session: session)
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    let original = LittleWindowFrame(x: 100, y: 120, width: 520, height: 360)
    origin.workspace?.setLittleWindowFrame(original)
    let archive = session.queue.sync { session.store!.snapshot(windowId: "origin").archive }
    let host = LittleWindowNavigationHost()
    let popup = PopupHost()
    popup.host = try #require(host as? any ARWindowHostAPI)
    popup.rootView.addSubview(popup.card)
    host.value.contentView = popup.rootView
    origin.installPagePopup(popup, offTheRecord: true, profile: "Default")
    let bar = try #require(popup.privateBar)
    class_addProtocol(PopupNavigationTab.self, objc_getProtocol("ARTabAPI")!)
    let page = PopupNavigationTab()
    host.pages = [page]
    let api = try #require(popup.host)
    popup.windowHost(api, didReceiveTransaction: [:])
    #expect(bar.checkAddressText == "private.test")
    page.url = "https://private.test@next.test:8443/other"
    popup.siteStateChanged(forWindowHost: api)
    #expect(bar.checkAddressText == "next.test")
    #expect(popup.littleWindow == nil)
    #expect(host.value.appearance?.name == .darkAqua)
    #expect(!host.value.isRestorable)
    host.value.setFrameOrigin(NSPoint(x: 200, y: 150))
    NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: host.value)
    origin.adapter?.shutdown()
    let reopened = try WorkspaceStore.open(path: path)
    #expect(reopened.littleWindowFrame() == original)
    #expect(reopened.snapshot(windowId: "origin").archive == archive)
    let plan = origin.windowPlan(startup: .restoreWindows, kept: reopened.keptWindows(), openIDs: [],
                                 reopening: false, newWindow: false)
    #expect(plan.restores.map(\.id) == ["origin"])
}

@Test @MainActor
func engineWindowsDisableAppKitRestoration() throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let browser = Runtime()
    let ordinary = LittleWindowNavigationHost()
    browser.installWindowHost(try #require(ordinary as? any ARWindowHostAPI))
    #expect(!ordinary.value.isRestorable)

    let popup = PopupHost()
    let page = LittleWindowNavigationHost()
    popup.host = try #require(page as? any ARWindowHostAPI)
    #expect(!page.value.isRestorable)
}

@Test @MainActor
func littleWindowHistoryFollowsOnlyTheActivePage() {
    var model = LittleWindowBarModel()
    let rows: [[String: Any]] = [
        ["live_id": "one", "canGoBack": true, "canGoForward": false],
        ["live_id": "two", "canGoBack": false, "canGoForward": true]
    ]
    model.updateHistory(active: "two", tabs: rows)
    #expect(!model.canGoBack && model.canGoForward)
    model.updateHistory(active: "one", tabs: rows)
    #expect(model.canGoBack && !model.canGoForward)
    model.updateHistory(active: nil, tabs: rows)
    #expect(!model.canGoBack && !model.canGoForward)
    model.updateHistory(active: "gone", tabs: rows)
    #expect(!model.canGoBack && !model.canGoForward)
}

@Test(arguments: ["Default", "Profile 1", "Without spaces"]) @MainActor
func littleWindowCommandLinkUsesTheDestinationShownInTheBar(profile: String) async throws {
    _ = NSApplication.shared
    class_addProtocol(LittleWindowNavigationHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    let origin = Runtime(windowID: "origin", awaitingInitialTabStrip: true)
    let main = LittleWindowNavigationHost()
    main.closing = false
    main.browserReady = false
    origin.host = try #require(main as? any ARWindowHostAPI)
    origin.adapter = try EngineAdapter(path: directory.appendingPathComponent("db").path, windowID: "origin",
                                       card: NSView(), seedLittleWindow: true, session: session)
    origin.workspace = WorkspaceAdapter(windowID: "origin", session: session)
    origin.snapshot = try session.queue.sync { try #require(session.store).snapshot(windowId: "origin") }
    let page = LittleWindowNavigationHost()
    page.closing = false
    page.profile = profile
    let popup = PopupHost()
    let source = try #require(page as? any ARWindowHostAPI)
    popup.host = source
    popup.rootView.addSubview(popup.card)
    let controller = LittleWindowController(popup: popup, origin: origin, profile: profile,
                                           frame: .zero, url: nil, commandBarVisible: false)
    defer { controller.close(archive: false); popup.littleWindow = nil }
    let space = profile == "Default" ? "little-reading" : "named"
    controller.apply(openIn: .space(space), rememberFrame: false, closeAfter: true)
    let url = "https://example.test/result"
    var calls = 0
    let delegate: any ARWindowHostDelegate = popup
    delegate.windowHost?(source, openLittleLink: url) { destination, row in
        calls += 1
        let snapshot = session.queue.sync { session.store!.snapshot(windowId: "origin") }
        if profile == "Without spaces" {
            #expect(destination === source && row == nil)
            #expect(snapshot.shownSpaceId == "little-work")
        } else {
            #expect(destination === origin.host && destination.profileDirectory() == profile)
            #expect(snapshot.shownSpaceId == space && snapshot.selectedId == row)
            #expect(snapshot.spaces.first { $0.id == space }?.today.first { $0.id == row }?.url == url)
        }
        return nil
    }
    try await waitUntil(interval: .milliseconds(10)) { calls == 1 }
    try await waitUntil(interval: .milliseconds(10)) {
        session.queue.sync {
            !session.store!.snapshot(windowId: "origin").spaces.contains { $0.today.contains { $0.url == url } }
        }
    }
    #expect(page.closeRequests == 0)
}
