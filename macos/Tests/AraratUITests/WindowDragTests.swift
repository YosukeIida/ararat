import AppKit
import AraratKit
import Testing
@testable import AraratUI

private func dragRow(_ id: String) -> Row {
    Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: id, title: "Tab \(id)",
        url: "https://example.com/\(id)", depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
}

private func dragSnapshot() -> WorkspaceSnapshot {
    let spaces = ["work", "home", "read"].enumerated().map { index, id in
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "",
                      favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .default,
                      id: id, title: id.capitalized, icon: nil, look: nil, favorites: [], pinned: [],
                      today: index == 0 ? [dragRow("a"), dragRow("b")] : [])
    }
    return WorkspaceSnapshot(archive: [], shownSpaceId: "work", selectedId: "a", spaces: spaces)
}

@MainActor
private func dragWindow() -> (NSWindow, SidebarView) {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 240, height: 720), styleMask: [],
                          backing: .buffered, defer: false)
    let sidebar = SidebarView(snapshot: dragSnapshot())
    window.contentView = sidebar
    sidebar.layoutSubtreeIfNeeded()
    window.displayIfNeeded()
    return (window, sidebar)
}

/// The four owners of a drag area (P4): the container for the card's frame, the sidebar and the
/// header for their empty gaps, the list for the space below its last row.
@Test @MainActor
func sidebarEmptyAreasBelongToTheWindowDragAndRowsDoNot() throws {
    let (window, sidebar) = dragWindow()
    defer { window.contentView = nil }
    let points = sidebar.checkDragAreaPoints()
    func hit(_ point: NSPoint) -> NSView? {
        let inSuperview = sidebar.superview.map { $0.convert(point, from: nil) } ?? point
        return sidebar.hitTest(inSuperview)
    }
    let belowRows = try #require(points["below_rows"])
    #expect(hit(belowRows) is SidebarScrollView)
    let dockGap = try #require(points["dock_gap"])
    #expect(hit(dockGap) === sidebar)
    let columnGap = try #require(points["column_gap"])
    #expect(hit(columnGap) === sidebar)
    // Controls and rows keep their own hits.
    let row = try #require(sidebar.checkRowPoint())
    #expect(!sidebar.isWindowDragArea(try #require(hit(row))))
    let cell = try #require(sidebar.checkDockCellPoint())
    #expect(hit(cell) is SpaceDockButton)
    #expect(!sidebar.isWindowDragArea(try #require(hit(cell))))
    let field = sidebar.urlFieldCheckFrame
    #expect(!sidebar.isWindowDragArea(try #require(hit(NSPoint(x: field.midX, y: field.midY)))))
}

/// A press on an overlay inside the page keeps its own click (review M1): the container only
/// starts a drag when the press resolves to the container itself, so a forwarded press from an
/// error page or the "Shown in another window" placeholder does not move or zoom the window.
@Test @MainActor
func aPressOnTheCardsOverlayDoesNotReachTheContainersDrag() throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 900, height: 600), styleMask: [],
                          backing: .buffered, defer: false)
    let sidebar = SidebarView(snapshot: dragSnapshot())
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    window.contentView = container
    let overlay = PageFailureView(frame: NSRect(x: 0, y: 0, width: 640, height: 400))
    overlay.autoresizingMask = [.width, .height]
    page.addSubview(overlay)
    container.layoutSubtreeIfNeeded()
    defer { window.contentView = nil }
    let overlayPoint = overlay.convert(NSPoint(x: 24, y: 24), to: nil)
    #expect(WindowDrag.pressTarget(in: window, at: overlayPoint) === overlay)
    #expect(WindowDrag.pressTarget(in: window, at: overlayPoint) !== container)
    // The card's own margin still resolves to the container, so its press keeps dragging.
    #expect(WindowDrag.pressTarget(in: window, at: container.checkAboveCardPoint()) === container)
    // And the sidebar's empty area resolves to the sidebar, not to something it forwards to.
    let sidebarPoint = try #require(sidebar.checkDragAreaPoints()["column_gap"])
    #expect(WindowDrag.pressTarget(in: window, at: sidebarPoint) === sidebar)
}

/// A window point in the card's margins is the container's own area; its press moves the window.
@Test @MainActor
func cardMarginsAreTheContainersDragArea() throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 900, height: 600), styleMask: [],
                          backing: .buffered, defer: false)
    let sidebar = SidebarView(snapshot: dragSnapshot())
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    window.contentView = container
    container.layoutSubtreeIfNeeded()
    defer { window.contentView = nil }
    #expect(container.checkPressTarget(at: container.checkAboveCardPoint()) == "frame")
    #expect(container.checkPressTarget(at: container.checkHeaderGapPoint()) == "header")
    let right = NSPoint(x: window.frame.width - 4, y: window.frame.height / 2)
    #expect(container.checkPressTarget(at: right) == "frame")
    // The page and the sidebar keep their hits.
    let pagePoint = page.convert(NSPoint(x: page.bounds.midX, y: page.bounds.midY), to: nil)
    #expect(container.checkPressTarget(at: pagePoint) == "NSView")
}

/// The four drag areas refuse AppKit's own window drag: `WindowDrag` hands the stored press to
/// `performDrag(with:)`, and a full-size content view would otherwise let AppKit start a second
/// drag on the same gesture from its title strip (design's VM run, 2026-11-16).
@Test @MainActor
func theDragAreasRefuseAppKitsOwnWindowDrag() throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 300, height: 300),
                          styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
    // The premise: in this window a plain view is AppKit's own drag area.
    window.contentView = NSView(frame: NSRect(x: 0, y: 0, width: 300, height: 300))
    #expect(try #require(window.contentView).mouseDownCanMoveWindow)
    window.contentView = SidebarHeaderView(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
    #expect(!(try #require(window.contentView)).mouseDownCanMoveWindow)
    window.contentView = SidebarScrollView(frame: NSRect(x: 0, y: 0, width: 300, height: 200))
    #expect(!(try #require(window.contentView)).mouseDownCanMoveWindow)
    let sidebar = SidebarView(snapshot: dragSnapshot())
    window.contentView = sidebar
    #expect(!sidebar.mouseDownCanMoveWindow)
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    window.contentView = container
    #expect(!container.mouseDownCanMoveWindow)
    defer { window.contentView = nil }
}

@Test
func fullScreenWindowsRefuseTheDrag() {
    #expect(WindowDrag.allowsDrag(styleMask: [.titled, .resizable]))
    #expect(WindowDrag.allowsDrag(styleMask: [.borderless]))
    #expect(!WindowDrag.allowsDrag(styleMask: [.titled, .fullScreen]))
}

/// The setting's value is read on each press; the test pins every stored value without touching
/// the host's defaults (review L4).
@Test
func doubleClickFollowsTheTitleBarSetting() {
    #expect(WindowDoubleClickAction.fromSetting("Maximize") == .zoom)
    #expect(WindowDoubleClickAction.fromSetting("Minimize") == .minimize)
    #expect(WindowDoubleClickAction.fromSetting("None") == .nothing)
    // A Mac that never changed the setting has no key, and an unknown value (macOS 15's "Fill")
    // behaves as the system's default zoom.
    #expect(WindowDoubleClickAction.fromSetting(nil) == .zoom)
    #expect(WindowDoubleClickAction.fromSetting("Fill") == .zoom)
}

/// A drag area's press is stored and follows one rule (design, 2026-11-16): within the threshold
/// nothing happens, past it the stored press is handed to the window server exactly once, with the
/// event the view kept. The two effectful steps are injected, so no event goes through `NSApp` and
/// no window is ordered front.
@MainActor
private func dragPress(clickCount: Int = 1, at point: NSPoint = NSPoint(x: 100, y: 100)) throws
    -> (window: NSWindow, view: NSView, event: NSEvent, held: WindowDrag.Held, handed: () -> [NSEvent], acted: () -> Int) {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled],
                          backing: .buffered, defer: false)
    let view = NSView(frame: NSRect(x: 0, y: 0, width: 400, height: 300))
    window.contentView = view
    let event = try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [],
                                                timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                                eventNumber: 0, clickCount: clickCount, pressure: 1))
    var handed: [NSEvent] = []
    var acts = 0
    let held = try #require(WindowDrag.Held(in: view, with: event, action: .zoom,
                                            hand: { handed.append($0) },
                                            run: { _ in acts += 1 }))
    return (window, view, event, held, { handed }, { acts })
}

@Test @MainActor
func aStoredPressAsksForOneDragPastTheThresholdWithThePressItKept() throws {
    let press = try dragPress()
    defer { press.window.contentView = nil }
    let origin = press.held.origin
    // A point or two of hand movement is still a click.
    press.held.dragged(to: NSPoint(x: origin.x + 2, y: origin.y + 1))
    #expect(press.handed().isEmpty)
    #expect(!press.held.handedOver)
    // Past 3 pt it is a drag, asked for once, with the stored mouse-down event itself.
    press.held.dragged(to: NSPoint(x: origin.x + 40, y: origin.y - 10))
    #expect(press.handed().count == 1)
    #expect(press.handed().first === press.event)
    #expect(press.held.handedOver)
    // Later points ask for nothing more, and the system's release runs no action.
    press.held.dragged(to: NSPoint(x: origin.x + 80, y: origin.y - 20))
    press.held.released(at: NSPoint(x: origin.x + 80, y: origin.y - 20))
    #expect(press.handed().count == 1)
    #expect(press.acted() == 0)
}

/// A second click that never moved runs the title-bar action on its release, once (review H1 of
/// review 6): a third press is a fresh one and does nothing, and a release after the action owes
/// nothing.
@Test @MainActor
func aStationarySecondClickRunsTheActionOnce() throws {
    let press = try dragPress(clickCount: 2)
    defer { press.window.contentView = nil }
    let origin = press.held.origin
    // A point of movement, and then the release, still a click.
    press.held.dragged(to: NSPoint(x: origin.x + 1, y: origin.y))
    press.held.released(at: NSPoint(x: origin.x + 1, y: origin.y))
    #expect(press.acted() == 1)
    press.held.released(at: NSPoint(x: origin.x + 1, y: origin.y))
    #expect(press.acted() == 1)
    // A third press is a fresh press, not another double click: nothing acts on its release.
    let triple = try dragPress(clickCount: 3)
    defer { triple.window.contentView = nil }
    triple.held.released(at: triple.held.origin)
    #expect(triple.acted() == 0)
    #expect(triple.handed().isEmpty)
    // A single click on the title bar does nothing on its release.
    let single = try dragPress(clickCount: 1)
    defer { single.window.contentView = nil }
    single.held.released(at: single.held.origin)
    #expect(single.acted() == 0)
}

/// The threshold is exactly 3 pt: a point 3 pt from the press is still a click (and a second
/// click released there acts), and a point 3.1 pt away is a drag.
@Test @MainActor
func theThresholdIsExactlyThreePoints() throws {
    let atLimit = try dragPress(clickCount: 2)
    defer { atLimit.window.contentView = nil }
    let origin = atLimit.held.origin
    atLimit.held.dragged(to: NSPoint(x: origin.x + 3, y: origin.y))
    #expect(atLimit.handed().isEmpty)
    #expect(!atLimit.held.handedOver)
    atLimit.held.released(at: NSPoint(x: origin.x + 3, y: origin.y))
    #expect(atLimit.acted() == 1)
    let past = try dragPress()
    defer { past.window.contentView = nil }
    past.held.dragged(to: NSPoint(x: past.held.origin.x + 3.1, y: past.held.origin.y))
    #expect(past.handed().count == 1)
    #expect(past.held.handedOver)
}

/// A second press that moves drags the window and never runs the action (review H1), including a
/// release past the threshold whose dragged events were lost: the release point decides too.
@Test @MainActor
func aSecondClickThatMovesNeverActs() throws {
    let press = try dragPress(clickCount: 2)
    defer { press.window.contentView = nil }
    let origin = press.held.origin
    press.held.dragged(to: NSPoint(x: origin.x + 30, y: origin.y))
    #expect(press.handed().count == 1)
    press.held.released(at: NSPoint(x: origin.x + 30, y: origin.y))
    #expect(press.acted() == 0)
    // A release that jumped with no dragged event at all is a move as well.
    let jumped = try dragPress(clickCount: 2)
    defer { jumped.window.contentView = nil }
    jumped.held.released(at: NSPoint(x: jumped.held.origin.x + 60, y: jumped.held.origin.y))
    #expect(jumped.acted() == 0)
    #expect(jumped.handed().isEmpty)
}

/// A press that landed on a view inside the drag area keeps its own click: the press is not the
/// area's to take, so no held press is made for it (review M1 of review 5).
@Test @MainActor
func aPressOnAnInnerViewIsNotTheDragAreasToTake() throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 400, height: 300), styleMask: [.titled],
                          backing: .buffered, defer: false)
    let area = NSView(frame: NSRect(x: 0, y: 0, width: 400, height: 300))
    window.contentView = area
    defer { window.contentView = nil }
    let inner = NSView(frame: NSRect(x: 0, y: 0, width: 120, height: 120))
    area.addSubview(inner)
    func mouseDown(_ point: NSPoint) throws -> NSEvent {
        try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: point, modifierFlags: [], timestamp: 0,
                                        windowNumber: window.windowNumber, context: nil, eventNumber: 0,
                                        clickCount: 1, pressure: 1))
    }
    #expect(WindowDrag.Held(in: area, with: try mouseDown(NSPoint(x: 60, y: 60))) == nil)
    #expect(WindowDrag.Held(in: area, with: try mouseDown(NSPoint(x: 300, y: 200))) != nil)
}

@MainActor
private final class PopupDragWindow: NSWindow {
    var presses: [NSEvent] = []
    var actions: [WindowDoubleClickAction] = []
    override func performDrag(with event: NSEvent) { presses.append(event) }
    override func zoom(_ sender: Any?) { actions.append(.zoom) }
    override func performMiniaturize(_ sender: Any?) { actions.append(.minimize) }
}

@Test @MainActor
func privatePopupBarDragsFromBlankSpaceAndFollowsTheSystemDoubleClickSetting() throws {
    _ = NSApplication.shared
    let window = PopupDragWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 48),
                                 styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
    let bar = PrivatePopupBarView()
    window.contentView = bar
    defer { window.contentView = nil }
    bar.update(url: "https://pretend.test@actual.test:8443/path")
    bar.layoutSubtreeIfNeeded()
    #expect(bar.checkAddressText == "actual.test")
    #expect(bar.checkMaskVisible)
    #expect(!bar.subviews.contains { $0 is NSButton })
    #expect(bar.subviews.compactMap { $0 as? NSTextField }.map(\.isEditable) == [false])
    #expect(bar.acceptsFirstMouse(for: nil))
    #expect(!bar.mouseDownCanMoveWindow)
    func event(_ type: NSEvent.EventType, x: CGFloat, count: Int) throws -> NSEvent {
        try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: x, y: 24), modifierFlags: [],
                                         timestamp: 0, windowNumber: window.windowNumber, context: nil,
                                         eventNumber: 0, clickCount: count, pressure: 1))
    }
    let down = try event(.leftMouseDown, x: 600, count: 1)
    #expect(WindowDrag.pressTarget(in: window, at: down.locationInWindow) === bar)
    bar.mouseDown(with: down)
    bar.mouseDragged(with: try event(.leftMouseDragged, x: 596, count: 1))
    bar.mouseUp(with: try event(.leftMouseUp, x: 590, count: 1))
    #expect(window.presses.count == 1 && window.presses.first === down)
    #expect(window.actions.isEmpty)
    bar.mouseDown(with: try event(.leftMouseDown, x: 600, count: 2))
    bar.mouseUp(with: try event(.leftMouseUp, x: 600, count: 2))
    let action = WindowDoubleClickAction.fromDefaults()
    #expect(window.actions == (action == .nothing ? [] : [action]))
    bar.update(url: "https://next.test")
    #expect(bar.checkAddressText == "next.test")
    bar.update(url: nil)
    #expect(bar.checkAddressText.isEmpty)
    bar.update(url: "about:blank")
    #expect(bar.checkAddressText.isEmpty)
}

@Test @MainActor
func littleWindowAddressWaitsForReleaseAndHandsDragsToWindow() throws {
    _ = NSApplication.shared
    let window = PopupDragWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 48),
                                 styleMask: [.titled, .fullSizeContentView], backing: .buffered, defer: false)
    let bar = LittleWindowBarView()
    window.contentView = bar
    defer { window.contentView = nil }
    bar.model.pageURL = "https://example.test/"
    bar.layoutSubtreeIfNeeded()
    var clicks = 0
    bar.onAddress = { clicks += 1 }
    for (index, key) in ["address", "glyph"].enumerated() {
        let frame = try #require(bar.checkButtonFrames[key])
        let point = bar.convert(NSPoint(x: frame.midX, y: frame.midY), to: nil)
        func event(_ type: NSEvent.EventType, _ dx: CGFloat = 0) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: NSPoint(x: point.x + dx, y: point.y),
                modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil,
                eventNumber: 0, clickCount: 1, pressure: 1))
        }
        let target = try #require(WindowDrag.pressTarget(in: window, at: point))
        #expect(target === bar.addressButton)
        target.mouseEntered(with: try event(.leftMouseDown))
        #expect(target.layer?.backgroundColor == LittleWindowMetrics.buttonHoverFill.cgColor)
        target.mouseExited(with: try event(.leftMouseUp))
        #expect(target.layer?.backgroundColor == nil)
        for dx: CGFloat in [0, 2, 3] {
            let before = clicks
            target.mouseDown(with: try event(.leftMouseDown))
            target.mouseDragged(with: try event(.leftMouseDragged, dx))
            #expect(clicks == before)
            #expect(window.presses.count == index * 2)
            target.mouseUp(with: try event(.leftMouseUp, dx))
            #expect(clicks == before + 1)
        }
        for end: CGFloat in [4, 0] {
            let down = try event(.leftMouseDown)
            target.mouseDown(with: down)
            target.mouseDragged(with: try event(.leftMouseDragged, 3))
            target.mouseDragged(with: try event(.leftMouseDragged, 4))
            target.mouseDragged(with: try event(.leftMouseDragged, end))
            target.mouseUp(with: try event(.leftMouseUp, end))
            #expect(window.presses.last === down)
            #expect(clicks == (index + 1) * 3)
        }
        #expect(window.presses.count == (index + 1) * 2)
    }
    #expect(bar.addressButton.accessibilityPerformPress())
    #expect(clicks == 7)
}
