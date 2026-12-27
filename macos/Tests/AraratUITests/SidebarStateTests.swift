import AppKit
import AraratKit
import Testing
@testable import AraratUI

@MainActor
private func hiddenSidebar() -> SidebarState {
    var state = SidebarState()
    state.hasSelection = true
    state.toggle()
    return state
}

@MainActor
private func move(_ state: inout SidebarState, x: CGFloat, y: CGFloat = 300, at time: TimeInterval,
                  active: Bool = true, key: Bool = true, windowWidth: CGFloat = 800) {
    state.update(pointer: NSPoint(x: 100 + x, y: 100 + y), now: time,
                 window: NSRect(x: 100, y: 100, width: windowWidth, height: 600), width: 240, active: active, key: key)
}

@Test @MainActor
func sidebarToggleAndRevealTransitions() {
    var state = hiddenSidebar()
    #expect(state.mode == .hidden)
    move(&state, x: 5, at: 0)
    move(&state, x: 5, at: 0.150)
    #expect(state.mode == .floating)
    state.toggle()
    #expect(state.mode == .docked)
    state.toggle()
    #expect(state.mode == .hidden)
}

@Test @MainActor
func sidebarDwellRequiresAnUninterruptedStay() {
    var state = hiddenSidebar()
    move(&state, x: 0, at: 0)
    move(&state, x: 0, at: 0.149)
    #expect(state.mode == .hidden)
    move(&state, x: 6, at: 0.149)
    #expect(state.dwellStartedAt == nil)
    move(&state, x: -47, at: 1)
    move(&state, x: -47, at: 1.149)
    #expect(state.mode == .hidden)
    move(&state, x: -47, at: 1.150)
    #expect(state.mode == .floating)
    #expect(state.dwellStartedAt == nil)
}

@Test @MainActor
func floatingSidebarAppliesThePointerLimitsInsideAndOutsideTheWindow() {
    let cases: [(CGFloat, CGFloat, Bool)] = [
        (-250, 300, true), (-251, 300, false), (317, 300, true), (318, 300, false),
        (100, 600, true), (100, 601, false), (-47, 300, true), (0, 300, true),
    ]
    for windowWidth: CGFloat in [200, 800] {
        for (x, y, stays) in cases {
            var state = hiddenSidebar()
            move(&state, x: 0, at: 0)
            move(&state, x: 0, at: 0.150)
            move(&state, x: x, y: y, at: 1, windowWidth: windowWidth)
            #expect(state.mode == (stays ? .floating : .hidden))
        }
    }
}

@Test @MainActor
func inactiveAndNonKeyWindowsCancelDwellAndHideSelectedFloatingSidebars() {
    for (active, key) in [(false, true), (true, false)] {
        var state = hiddenSidebar()
        move(&state, x: 0, at: 0)
        move(&state, x: 0, at: 0.150, active: active, key: key)
        #expect(state.mode == .hidden)
        #expect(state.dwellStartedAt == nil)
        move(&state, x: 0, at: 1)
        move(&state, x: 0, at: 1.150)
        #expect(state.mode == .floating)
        move(&state, x: 0, at: 2, active: active, key: key)
        #expect(state.mode == .hidden)
    }
}

@Test @MainActor
func noSelectionSuspendsEveryHideRuleButStillAllowsToggling() {
    var state = SidebarState()
    state.toggle()
    #expect(state.mode == .floating)
    move(&state, x: -1000, y: 1000, at: 1, active: false, key: false)
    #expect(state.mode == .floating)
    state.toggle()
    #expect(state.mode == .docked)
    state.toggle()
    state.hasSelection = true
    move(&state, x: -1000, y: 1000, at: 2, active: false, key: false)
    #expect(state.mode == .hidden)
}

@Test @MainActor
func revealDoesNotStartAboveBelowOrTooFarLeftOfTheWindow() {
    for point in [NSPoint(x: 0, y: 601), NSPoint(x: 0, y: -1), NSPoint(x: -251, y: 300)] {
        var state = hiddenSidebar()
        move(&state, x: point.x, y: point.y, at: 0)
        move(&state, x: point.x, y: point.y, at: 1)
        #expect(state.mode == .hidden)
        #expect(state.dwellStartedAt == nil)
    }
}

@Test @MainActor
func dragCollapseUsesThePointerThreshold() {
    var state = SidebarState()
    state.hasSelection = true
    let atThreshold = state.collapseDrag(pointerX: 81)
    #expect(!atThreshold)
    #expect(state.mode == .docked)
    let belowThreshold = state.collapseDrag(pointerX: 80)
    #expect(belowThreshold)
    #expect(state.mode == .hidden)
    state.toggle()
    #expect(state.mode == .docked)
    state.hasSelection = false
    let withoutSelection = state.collapseDrag(pointerX: 0)
    #expect(withoutSelection)
    #expect(state.mode == .floating)
}

@Test @MainActor
func sidebarHitTestingLeavesThePageAccessibleOutsideThePanel() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    container.frame = NSRect(x: 0, y: 0, width: 800, height: 600)
    container.layoutSubtreeIfNeeded()
    let content = NSView(frame: page.bounds)
    page.addSubview(content)
    let panel = container.subviews.compactMap { $0 as? SidebarPanelView }.first!
    let sidebarPoint = NSPoint(x: 100, y: 300)
    let pagePoint = NSPoint(x: 590, y: 300)
    #expect(panel.hitTest(pagePoint) == nil)
    #expect(container.hitTest(pagePoint)?.isDescendant(of: content) == true)
    #expect(container.hitTest(sidebarPoint)?.isDescendant(of: panel) == true)
}

@Test @MainActor
func peekReplacesCoveredControlsUntilDismissed() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let source = NSButton(title: "Source", target: nil, action: nil)
    let container = SidebarContainerView(sidebar: sidebar, page: source)
    let root = NSView(frame: NSRect(x: 0, y: 0, width: 950, height: 700))
    container.frame = root.bounds
    root.addSubview(container)
    container.layoutSubtreeIfNeeded()
    func exposed(_ control: NSControl) -> Bool {
        NSAccessibility.unignoredChildren(from: container.accessibilityChildren() ?? []).contains { element in
            (element as AnyObject) === control || (element as AnyObject) === control.cell
        }
    }
    for parent in [nil, root] {
        let first = NSButton(title: "First Peek", target: nil, action: nil)
        let second = NSButton(title: "Second Peek", target: nil, action: nil)
        container.setPageOverlay(first, in: parent)
        #expect(exposed(first) && !exposed(source) && !exposed(container.findBar.field))
        container.findBar.isHidden = false
        #expect(exposed(container.findBar.field))
        container.findBar.isHidden = true
        container.setPageOverlay(second, in: parent)
        #expect(exposed(second) && !exposed(first) && !exposed(source))
        container.setPageOverlay(nil, in: parent)
        #expect(exposed(source) && !exposed(second))
    }
}

@Test @MainActor
func rootPageOverlayReceivesPageHitsBelowFindAndFloatingSidebar() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    let root = NSView(frame: NSRect(x: 0, y: 0, width: 950, height: 700))
    container.frame = NSRect(x: 20, y: 30, width: 870, height: 610)
    root.addSubview(container)
    let source = NSView(frame: root.bounds)
    root.addSubview(source) // C2 attaches the source above the Swift container.
    container.layoutSubtreeIfNeeded()
    container.toggleSidebar()
    #expect(container.sidebarState == "floating")
    container.placeFindBarAbovePage(in: root)
    container.findBar.isHidden = false

    let overlay = NSView()
    container.setPageOverlay(overlay, in: root)
    #expect(overlay.frame == root.convert(page.bounds, from: page))
    let middle = NSPoint(x: overlay.frame.midX, y: overlay.frame.midY)
    #expect(root.hitTest(middle) === overlay)
    let findFrame = container.findBar.frame
    #expect(root.hitTest(NSPoint(x: findFrame.midX, y: findFrame.midY))?.isDescendant(of: container.findBar) == true)
    #expect(root.hitTest(NSPoint(x: 110, y: middle.y))?.isDescendant(of: sidebar) == true)
    #expect(sidebar.superview?.nextResponder === container)

    container.frame.size.width -= 100
    container.layoutSubtreeIfNeeded()
    #expect(overlay.frame == root.convert(page.bounds, from: page))
    container.setPageOverlay(nil, in: root)
    #expect(overlay.superview == nil)
    #expect(root.hitTest(middle) === source)
    #expect(sidebar.isDescendant(of: container))
}

@Test @MainActor
func widthChangesRelayoutACleanContainerWithoutToggling() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
    container.layoutSubtreeIfNeeded()
    #expect(!container.needsLayout)
    let panel = container.subviews.compactMap { $0 as? SidebarPanelView }.first!
    for width: CGFloat in [320, 164] {
        container.resizeHandle.sidebarWidth = width
        #expect(panel.frame.width == width)
        #expect(page.frame.minX == width)
        #expect(!container.needsLayout)
        container.resizeHandle.resetWidth()
        #expect(panel.frame.width == SidebarMetrics.defaultWidth)
        #expect(page.frame.minX == SidebarMetrics.defaultWidth)
        #expect(!container.needsLayout)
    }
    #expect(container.resizeHandle.accessibilityPerformIncrement())
    #expect(panel.frame.width == SidebarMetrics.defaultWidth + 1)
    #expect(page.frame.minX == SidebarMetrics.defaultWidth + 1)
    #expect(container.resizeHandle.accessibilityPerformDecrement())
    #expect(panel.frame.width == SidebarMetrics.defaultWidth)
    #expect(page.frame.minX == SidebarMetrics.defaultWidth)
}

@Test @MainActor
func windowFullscreenHidesAndRestoresSidebar() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
    container.layoutSubtreeIfNeeded()
    container.windowFullscreen = true
    #expect(container.sidebarState == "hidden")
    #expect(page.frame == NSRect(x: 10, y: 10, width: 1080, height: 700))
    container.pageFullscreen = true
    #expect(page.frame == container.bounds)
    container.pageFullscreen = false
    #expect(container.sidebarState == "hidden")
    container.windowFullscreen = false
    #expect(container.sidebarState == "docked")
    #expect(page.frame == NSRect(x: SidebarMetrics.defaultWidth, y: 10, width: 1090 - SidebarMetrics.defaultWidth, height: 700))
}

@Test @MainActor
func pageFullscreenFillsWindowAndRestoresSidebar() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
    container.layoutSubtreeIfNeeded()
    let original = page.frame
    let panel = container.subviews.compactMap { $0 as? SidebarPanelView }.first!
    container.pageFullscreen = true
    #expect(page.frame == container.bounds)
    #expect(page.layer?.mask == nil)
    #expect(panel.isHidden)
    container.toggleSidebar()
    container.pageFullscreen = false
    #expect(page.frame == original)
    #expect(!panel.isHidden)
    #expect(container.sidebarState == "docked")
}

@Test @MainActor
func floatingPanelGeometryAndDragCollapseKeepTheExistingSidebar() {
    let row = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab", title: "Title", url: nil, depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space", title: "Work", icon: nil, look: nil, favorites: [], pinned: [row], today: [])
    ]))
    let page = NSView()
    let container = SidebarContainerView(sidebar: sidebar, page: page)
    container.reduceMotion = { false }
    container.frame = NSRect(x: 0, y: 0, width: 1100, height: 720)
    container.layoutSubtreeIfNeeded()
    #expect(page.frame == NSRect(x: SidebarMetrics.defaultWidth, y: 10, width: 1090 - SidebarMetrics.defaultWidth, height: 700))
    container.toggleSidebar()
    let panel = container.subviews.compactMap { $0 as? SidebarPanelView }.first!
    #expect(panel.frame == NSRect(x: 5, y: 5, width: SidebarMetrics.defaultWidth, height: 710))
    #expect(panel.layer?.cornerCurve == .continuous)
    #expect(panel.layer?.cornerRadius == 11)
    #expect(panel.layer?.borderWidth == 1)
    #expect(page.frame == NSRect(x: 10, y: 10, width: 1080, height: 700))
    #expect(sidebar.superview === panel)
    container.toggleSidebar()
    container.resizeHandle.sidebarWidth = 320
    container.layoutSubtreeIfNeeded()
    #expect(panel.frame.width == 320)
    #expect(page.frame.minX == 320)
    container.resizeHandle.resetWidth()
    container.layoutSubtreeIfNeeded()
    #expect(sidebar.selectRow(id: "tab"))
    container.selectionChanged()
    let down = NSEvent.mouseEvent(with: .leftMouseDown, location: NSPoint(x: SidebarMetrics.defaultWidth - 2, y: 300), modifierFlags: [], timestamp: 0,
                                  windowNumber: 0, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)!
    let drag = NSEvent.mouseEvent(with: .leftMouseDragged, location: NSPoint(x: 80, y: 300), modifierFlags: [], timestamp: 1,
                                  windowNumber: 0, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)!
    container.resizeHandle.mouseDown(with: down)
    container.resizeHandle.mouseDragged(with: drag)
    #expect(container.sidebarState == "hidden")
    #expect(container.resizeHandle.sidebarWidth == 164)
    #expect(page.frame == NSRect(x: 10, y: 10, width: 1080, height: 700))
    let animation = panel.layer?.animation(forKey: "sidebar.position") as? CABasicAnimation
    #expect(animation?.duration == SidebarMetrics.dockHideDuration)
    #expect((animation?.fromValue as? NSValue)?.pointValue != (animation?.toValue as? NSValue)?.pointValue)
    let returnDrag = NSEvent.mouseEvent(with: .leftMouseDragged, location: NSPoint(x: 400, y: 300), modifierFlags: [], timestamp: 2,
                                        windowNumber: 0, context: nil, eventNumber: 2, clickCount: 1, pressure: 1)!
    container.resizeHandle.mouseDragged(with: returnDrag)
    #expect(container.resizeHandle.sidebarWidth == 164)
    container.toggleSidebar()
    #expect(container.sidebarState == "docked")
    #expect(page.frame.minX == 164)
    #expect(container.resizeHandle.sidebarWidth == 164)
}

@MainActor
private func windowedSidebar(selected: Bool = false, look: Look? = nil, windowWidth: CGFloat = 1100)
    -> (NSWindow, SidebarView, SidebarContainerView, SidebarPanelView) {
    _ = NSApplication.shared
    let row = Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab", title: "Tab", url: nil,
                  depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil)
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: "space", selectedId: selected ? "tab" : nil, spaces: [
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil,
                      archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space", title: "Space",
                      icon: nil, look: look, favorites: [], pinned: [], today: [row])
    ]))
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    container.applicationActive = { true }
    container.windowKey = { true }
    container.pressedButtons = { 0 }
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: windowWidth, height: 720),
                          styleMask: [], backing: .buffered, defer: false)
    container.pointerLocation = { NSPoint(x: window.frame.minX + 600, y: window.frame.midY) }
    window.contentView = container
    container.layoutSubtreeIfNeeded()
    container.selectionChanged()
    let panel = container.subviews.compactMap { $0 as? SidebarPanelView }.first!
    return (window, sidebar, container, panel)
}

@Test @MainActor
func minimumWindowWidthFollowsTheSidebarAndTheHiddenCard() {
    let (window, _, container, panel) = windowedSidebar()
    defer { window.contentView = nil }
    #expect(container.sidebarState == "docked")
    // The rule is sidebar + the 240 pt card + the 10 pt card inset.
    #expect(window.contentMinSize.width == SidebarMetrics.defaultWidth + 240 + 10)
    #expect(container.frame.width == 1100)
    for (width, minimum) in [(164, 414), (240, 490), (500, 750)] as [(CGFloat, CGFloat)] {
        container.resizeHandle.sidebarWidth = width
        container.layoutSubtreeIfNeeded()
        #expect(panel.frame.width == width)
        #expect(window.contentMinSize.width == minimum)
    }
    container.toggleSidebar()
    #expect(container.sidebarState == "floating")
    // Hidden or floating, the card keeps its 240 pt between two 10 pt insets, so the sidebar's width drops out.
    #expect(window.contentMinSize.width == 260)
    container.toggleSidebar()
    #expect(container.sidebarState == "docked")
    #expect(window.contentMinSize.width == 750)
}

@Test @MainActor
func hiddenSidebarKeepsThePageCardAtItsMinimumWindowWidth() {
    let (window, _, container, _) = windowedSidebar(selected: true)
    defer { window.contentView = nil }
    #expect(container.sidebarState == "docked")
    #expect(window.contentMinSize.width == SidebarMetrics.defaultWidth + 240 + 10)
    container.toggleSidebar()
    #expect(container.sidebarState == "hidden")
    #expect(window.contentMinSize.width == 260)
}

@Test @MainActor
func aWindowNarrowerThanTheRuleGrowsOnTheNextLayout() {
    let (window, _, container, panel) = windowedSidebar(windowWidth: 300)
    defer { window.contentView = nil }
    #expect(window.contentMinSize.width == SidebarMetrics.defaultWidth + 240 + 10)
    #expect(container.frame.width == SidebarMetrics.defaultWidth + 240 + 10)
    container.layoutSubtreeIfNeeded()
    #expect(panel.frame.width == SidebarMetrics.defaultWidth)
    container.resizeHandle.sidebarWidth = 500
    window.layoutIfNeeded()
    container.layoutSubtreeIfNeeded()
    #expect(window.contentMinSize.width == 750)
    #expect(container.frame.width == 750)
    #expect(panel.frame.width == 500)
}

@Test @MainActor
func nonMainSidebarKeepsItsGradientGrainAndMaterialAcrossAppActivation() throws {
    let look = Look(colors: [LookColor(red: 0.05, green: 0.08, blue: 0.1, x: 0, y: 0),
                             LookColor(red: 0.3, green: 0.2, blue: 0.1, x: 1, y: 1)],
                    opacity: 0.5, grain: 0.4, glass: false, appearance: .light)
    let (window, _, container, panel) = windowedSidebar(selected: true, look: look)
    defer { window.contentView = nil }
    panel.reduceTransparency = { false }
    panel.updateLook(look, look, fraction: 0)
    #expect(!window.isMainWindow)
    let colors = try #require(panel.gradient.colors as? [CGColor])
    #expect(colors.count == 3 && colors.first != colors.last)
    #expect(colors.allSatisfy { $0.alpha == 0.5 })
    for active in [true, false, true] {
        container.applicationActive = { active }
        let notification = active ? NSApplication.didBecomeActiveNotification : NSApplication.didResignActiveNotification
        NotificationCenter.default.post(name: notification, object: NSApp)
        #expect(!panel.coating.isHidden)
        #expect(panel.gradient.colors as? [CGColor] == colors)
        #expect(panel.grain.opacity == 0.4)
        #expect(!panel.vibrancy.isHidden && panel.vibrancy.state == .active)
    }
}

@Test @MainActor
func commandBarChildTakingKeyKeepsTheSidebarLook() {
    let look = Look(colors: [LookColor(red: 0.1, green: 0.2, blue: 0.3, x: 0.5, y: 0.5)],
                    opacity: 1, grain: 0.5, glass: false, appearance: .dark)
    let (window, _, container, panel) = windowedSidebar(selected: true, look: look)
    defer { window.contentView = nil }
    let presenter = CommandBarPresenter(parent: window, visible: false, bindings: [], highlight: .clear)
    defer { presenter.close(restoreFocus: false) }
    presenter.open(mode: .newTab, prefill: nil)
    window.addChildWindow(presenter.panel, ordered: .above)
    #expect(presenter.controller.isOpen && presenter.panel.parent === window)
    #expect(presenter.panel.canBecomeKey && !presenter.panel.canBecomeMain)
    container.windowKey = { false }
    NotificationCenter.default.post(name: NSWindow.didResignKeyNotification, object: window)
    #expect(!panel.vibrancy.isHidden && panel.grain.opacity == 0.5)
}

@Test @MainActor
func nonMainSidebarKeepsGlassAcrossAppActivation() throws {
    guard #available(macOS 26.0, *) else { return }
    let look = Look(colors: [LookColor(red: 0, green: 0, blue: 1, x: 0.5, y: 0.5)],
                    opacity: 0, grain: 0.5, glass: true, appearance: .dark)
    let (window, _, container, panel) = windowedSidebar(selected: true, look: look)
    defer { window.contentView = nil }
    panel.reduceTransparency = { false }
    panel.updateLook(look, look, fraction: 0)
    let glass = try #require(panel.subviews.compactMap { $0 as? NSGlassEffectView }.first)
    #expect(!window.isMainWindow)
    for active in [true, false, true] {
        container.applicationActive = { active }
        let notification = active ? NSApplication.didBecomeActiveNotification : NSApplication.didResignActiveNotification
        NotificationCenter.default.post(name: notification, object: NSApp)
        #expect(glass.superview === panel && !glass.isHidden)
        #expect(glass.style == .regular)
        #expect(glass.appearance == NSAppearance(named: .darkAqua))
        #expect(panel.vibrancy.isHidden)
        #expect(panel.grain.opacity == 0.5)
    }
}
