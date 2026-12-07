import AppKit
import Testing
import AraratKit
@testable import AraratUI

@Test func restoredFramesStayOnAnAvailableScreen() {
    let main = NSRect(x: 0, y: 24, width: 1440, height: 876)
    let left = NSRect(x: -1280, y: 0, width: 1280, height: 800)
    let frame = NSRect(x: -1200, y: 100, width: 1000, height: 650)
    #expect(WindowPlacement.clamped(frame, screens: [main, left], main: main) == frame)
    #expect(WindowPlacement.clamped(frame, screens: [main], main: main) == NSRect(x: 0, y: 100, width: 1000, height: 650))
    #expect(WindowPlacement.clamped(NSRect(x: 1300, y: -200, width: 2000, height: 1200), screens: [main], main: main) == main)
    let straddling = NSRect(x: -100, y: 100, width: 1000, height: 650)
    #expect(WindowPlacement.clamped(straddling, screens: [left, main], main: left) == NSRect(x: 0, y: 100, width: 1000, height: 650))
    #expect(!WindowPlacement.valid(.zero))
    #expect(!WindowPlacement.valid(NSRect(x: CGFloat.infinity, y: 0, width: 100, height: 100)))
}

@Test @MainActor func newWindowUsesTheRegularReferenceOrClampedLastClosedFrame() throws {
    _ = NSApplication.shared
    let main = try #require(NSScreen.main?.visibleFrame)
    let window = NSWindow(contentRect: .zero, styleMask: [.titled, .resizable], backing: .buffered, defer: false)
    let defaultFrame = NSRect(x: main.minX, y: main.minY, width: 800, height: 600)
    let reference = NSRect(x: main.minX + 60, y: main.maxY - 460, width: 500, height: 350)
    let closed = NSRect(x: main.maxX + 100, y: main.minY + 30, width: 600, height: 450)
    func place(opening: WindowPlacement.Opening = .ararat, reference: NSRect? = nil,
               closed: @autoclosure () -> NSRect?, isPrivate: Bool = false) {
        window.setFrame(defaultFrame, display: false)
        WindowPlacement.placeNewWindow(window, opening: opening, private: isPrivate, cascadingFrom: reference,
                                       lastClosed: closed(), screens: [main], main: main)
    }
    func unexpectedRead() -> NSRect? {
        Issue.record("Unexpected read of the last closed frame")
        return nil
    }

    place(reference: reference, closed: unexpectedRead())
    #expect(window.frame.size == reference.size)
    #expect(window.frame.minX > reference.minX)
    #expect(window.frame.maxY < reference.maxY)

    place(closed: closed)
    #expect(window.frame == NSRect(x: main.maxX - closed.width, y: closed.minY, width: closed.width, height: closed.height))

    place(closed: nil)
    #expect(window.frame == defaultFrame)

    place(opening: .chromium(bounds: .zero), reference: reference, closed: unexpectedRead())
    #expect(window.frame == defaultFrame)
    let desktopTop = try #require(NSScreen.screens.first?.frame.maxY)
    let bounds = NSRect(x: reference.minX - 20, y: desktopTop - reference.maxY, width: 450, height: reference.height)
    place(opening: .chromium(bounds: bounds), reference: reference, closed: unexpectedRead())
    #expect(window.frame == NSRect(x: bounds.minX, y: reference.minY, width: bounds.width, height: bounds.height))

    let offscreen = NSRect(x: main.maxX + 100, y: desktopTop - reference.maxY, width: bounds.width, height: bounds.height)
    place(opening: .chromium(bounds: offscreen), reference: reference, closed: unexpectedRead())
    #expect(window.frame == NSRect(x: main.maxX - bounds.width, y: reference.minY, width: bounds.width, height: bounds.height))

    place(reference: reference, closed: unexpectedRead(), isPrivate: true)
    #expect(window.frame == defaultFrame)
    place(closed: unexpectedRead(), isPrivate: true)
    #expect(window.frame == defaultFrame)
}

@Test @MainActor func sidebarPersistsHiddenThroughTransientRevealAndFullscreen() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    var saves = 0
    container.onPresentationChanged = { saves += 1 }
    container.resizeHandle.sidebarWidth = 280
    #expect(saves > 0)
    #expect(container.savedPresentation.sidebarWidth == 280)
    container.toggleSidebar()
    #expect(container.sidebarState == "floating")
    #expect(container.savedPresentation.sidebarHidden)
    container.windowFullscreen = true
    #expect(container.savedPresentation.sidebarHidden)
    container.windowFullscreen = false
    container.restorePresentation(WindowPresentation(frame: nil, sidebarWidth: 250, sidebarHidden: true))
    #expect(container.sidebarState == "hidden")
    container.restorePresentation(WindowPresentation(frame: nil, sidebarWidth: 240, sidebarHidden: false))
    #expect(container.sidebarState == "docked")
    #expect(container.resizeHandle.sidebarWidth == 240)
    container.resizeHandle.resetWidth()
    #expect(container.resizeHandle.sidebarWidth == SidebarMetrics.defaultWidth)
}

@Test @MainActor func crashRecoveryWaitsForEveryRestoredWorkspace() {
    let session = WorkspaceSession()
    var completions = 0
    session.finishCrashRecovery = { completions += 1 }
    session.restoringWindows = ["first", "second", "third"]
    session.finishedRestoring(window: "second")
    session.finishedRestoring(window: "second")
    session.finishedRestoring(window: "unrelated")
    session.finishedRestoring(window: "first")
    #expect(completions == 0)
    session.finishedRestoring(window: "third")
    session.finishedRestoring(window: "third")
    #expect(completions == 1)
}

@Test @MainActor func failedRestoredChildDoesNotBlockCrashRecovery() {
    let session = WorkspaceSession()
    var completions = 0
    session.finishCrashRecovery = { completions += 1 }
    session.restoringWindows = ["root", "failed-child", "last-child"]
    session.finishedRestoring(window: "failed-child")
    session.finishedRestoring(window: "root")
    #expect(completions == 0)
    session.finishedRestoring(window: "last-child")
    session.finishedRestoring(window: "failed-child")
    #expect(completions == 1)
}
