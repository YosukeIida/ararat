import AppKit
import AraratEngineAPI
import AraratKit
import ObjectiveC.runtime
import Testing
@testable import Ararat

private final class NewWindowTarget: NSObject, NSUserInterfaceValidations {
    var enabled = true

    func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        enabled
    }
}

@MainActor
private final class NewWindowFixtureWindow: NSWindow {
    var key = false
    override var isKeyWindow: Bool { key }
}

@MainActor
private final class NewWindowFixtureHost: NSObject {
    let fixtureWindow = NewWindowFixtureWindow()
    var liveBrowser = false
    var profile = "Default"

    @objc func window() -> NSWindow { fixtureWindow }
    @objc func hasBrowser() -> Bool { liveBrowser }
    @objc func profileDirectory() -> String { profile }
    @objc func isClosing() -> Bool { false }
    @objc func isClosingAll() -> Bool { false }

    func attach(to runtime: Runtime) {
        class_addProtocol(Self.self, objc_getProtocol("ARWindowHostAPI")!)
        runtime.host = self as! any ARWindowHostAPI
    }
}

@Test @MainActor
func newWindowUsesChromiumOnlyWithALiveBrowserAndAValidTarget() {
    _ = NSApplication.shared
    let runtime = Runtime()
    let host = NewWindowFixtureHost()
    host.attach(to: runtime)
    let item = NSMenuItem()
    let target = NewWindowTarget()

    host.fixtureWindow.key = true
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } == nil)
    host.liveBrowser = true
    host.fixtureWindow.key = false
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } == nil)
    host.fixtureWindow.key = true
    runtime.isPrivateWindow = true
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } == nil)
    runtime.isPrivateWindow = false
    runtime.hostClosing = true
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } == nil)
    runtime.hostClosing = false
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { nil } == nil)
    #expect((Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } as? NewWindowTarget) === target)
    target.enabled = false
    #expect(Runtime.chromiumNewWindowTarget(windows: [runtime], item: item) { target } == nil)
}

@Test @MainActor
func newWindowUsesTheKeyWindowsProfileSpace() throws {
    _ = NSApplication.shared
    let root = Runtime(windowID: "regular")
    let host = NewWindowFixtureHost()
    host.profile = "Profile 1"
    host.attach(to: root)

    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let session = WorkspaceSession()
    try LiveBatchCheck.seed(session, path: path, window: root.windowID)
    root.adapter = try EngineAdapter(path: path, windowID: root.windowID, card: NSView(), session: session)
    try session.queue.sync {
        let store = try #require(session.store)
        try store.showSpace(windowId: root.windowID, spaceId: "named")
        let fresh = store.snapshot(windowId: "fresh")
        #expect(fresh.shownSpaceId == "default")
        let named = try #require(fresh.spaces.first { $0.id == "named" })
        #expect(named.today.isEmpty && named.pinned.isEmpty)
    }

    let privateWindow = Runtime(windowID: "private")
    privateWindow.isPrivateWindow = true
    privateWindow.privateProfile = "Profile 1"
    root.children = [privateWindow]

    #expect(root.newWindowSpace(key: root) == "named")
    #expect(root.newWindowSpace(key: privateWindow) == "named")
    #expect(root.newWindowSpace(key: nil) == nil)
}
