import AppKit
import AraratKit
import Testing
@testable import AraratUI

@MainActor
private struct LibraryScrollFixture {
    let window: NSWindow
    let sidebar: SidebarView
    let scroll: NSScrollView

    init(space: Int, floating: Bool, looks: [Look?] = Array(repeating: nil, count: 4)) throws {
        _ = NSApplication.shared
        let spaces = looks.enumerated().map { index, look in
            SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "space-\(index)", title: "Space \(index)", icon: nil, look: look, favorites: [], pinned: [], today: [])
        }
        sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: "space-\(space)", selectedId: nil, spaces: spaces))
        let container = SidebarContainerView(sidebar: sidebar, page: NSView())
        container.resizeHandle.sidebarWidth = 240
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1000, height: 720), styleMask: [], backing: .buffered, defer: false)
        window.contentView = container
        if floating { container.toggleSidebar() }
        container.layoutSubtreeIfNeeded()
        window.displayIfNeeded()
        scroll = try #require(libraryScrollDescendants(sidebar).compactMap { $0 as? NSScrollView }.first)
        #expect(!window.isVisible)
    }

    func send(_ dx: Int32, phase: CGScrollPhase?, time: Double) {
        let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: 0, wheel2: dx, wheel3: 0)!
        cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase?.rawValue ?? 0))
        cg.timestamp = UInt64(time * 1_000_000_000)
        scroll.scrollWheel(with: NSEvent(cgEvent: cg)!)
    }

    func expectLibraryAbsent() {
        #expect(libraryScrollDescendants(sidebar).allSatisfy { !($0 is LibraryView) })
        #expect(libraryScrollDescendants(sidebar).allSatisfy { !($0 is CreateSpaceView) })
        #expect(!sidebar.libraryOpen)
        #expect(!sidebar.createSpaceOpen)
        #expect(!window.isVisible)
    }
}

@MainActor
private func libraryScrollDescendants(_ view: NSView) -> [NSView] {
    view.subviews.flatMap { [$0] + libraryScrollDescendants($0) }
}

@MainActor
private func checkOrdinarySpaceSwitch(from source: Int, to target: Int, floating: Bool, wheel: Bool) async throws {
    let fixture = try LibraryScrollFixture(space: source, floating: floating)
    defer { fixture.window.contentView = nil }
    let direction: Int32 = target > source ? -1 : 1
    fixture.expectLibraryAbsent()
    if wheel { fixture.send(direction * 5, phase: nil, time: 100) }
    else {
        fixture.send(direction * 40, phase: .began, time: 100)
        fixture.expectLibraryAbsent()
        fixture.send(direction * 280, phase: .changed, time: 100.02)
        fixture.expectLibraryAbsent()
        fixture.send(0, phase: .ended, time: 100.04)
    }
    fixture.expectLibraryAbsent()
    #expect(fixture.sidebar.spaceShown == target)
    for _ in 0..<50 {
        try await Task.sleep(for: .milliseconds(10))
        fixture.window.displayIfNeeded()
        CATransaction.flush()
        fixture.expectLibraryAbsent()
        #expect(fixture.sidebar.spaceShown == target)
    }
}

@Test @MainActor
func ordinarySpaceSwitchesNeverAttachLibrary() async throws {
    for floating in [false, true] {
        for wheel in [false, true] {
            for (source, target) in [(0, 1), (1, 2), (1, 0)] {
                try await checkOrdinarySpaceSwitch(from: source, to: target, floating: floating, wheel: wheel)
            }
        }
    }
}

@Test @MainActor
func switchesBeyondFirstSpaceNeverAttachLibraryInEitherDirection() async throws {
    for floating in [false, true] {
        for wheel in [false, true] {
            for (source, target) in [(1, 2), (2, 1)] {
                try await checkOrdinarySpaceSwitch(from: source, to: target, floating: floating, wheel: wheel)
            }
        }
    }
}

@Test @MainActor
func longDragPlacesLibraryAtItsAbsolutePageIndex() throws {
    for floating in [false, true] {
        let fixture = try LibraryScrollFixture(space: 1, floating: floating)
        defer { fixture.window.contentView = nil }
        fixture.send(400, phase: .began, time: 100)
        fixture.expectLibraryAbsent()
        fixture.send(200, phase: .changed, time: 100.02)
        let library = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? LibraryView }.first)
        #expect(abs(try #require(library.layer).transform.m41 - (-180)) < 0.01)
        #expect(!fixture.sidebar.libraryOpen)
    }
}

@Test @MainActor
func swipeFeedsDockAndLibraryBeforeAndAfterSettleWithoutLookObserver() throws {
    for towardLibrary in [false, true] {
        let fixture = try LibraryScrollFixture(space: 0, floating: false)
        defer { fixture.window.contentView = nil }
        fixture.sidebar.onLookChanged = nil
        let dock = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? SpaceDockView }.first)
        fixture.send(towardLibrary ? 144 : -144, phase: .began, time: 100)
        #expect(abs(dock.cellStates[0].openFraction - 0.7) < 0.01)
        if towardLibrary { #expect(abs(fixture.sidebar.libraryOpenFraction - 0.3) < 0.01) }
        else { #expect(abs(dock.cellStates[1].openFraction - 0.3) < 0.01) }
        fixture.send(0, phase: .ended, time: 100.02)
        fixture.sidebar.finishScrollPresentation()
        if towardLibrary {
            #expect(fixture.sidebar.libraryOpenFraction == 1)
            #expect(dock.cellStates[0].openFraction == 0)
        } else {
            #expect(dock.cellStates[1].openFraction == 1)
            #expect(dock.cellStates[0].openFraction == 0)
        }
    }
}

@Test @MainActor
func hiddenDockCheckObservesFollowThenWheelLanding() async throws {
    let fixture = try LibraryScrollFixture(space: 0, floating: false)
    defer { fixture.window.contentView = nil }
    let dock = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? SpaceDockView }.first)
    fixture.send(-144, phase: .began, time: 100)
    #expect(abs(dock.cellStates[0].openFraction - 0.7) < 0.01)
    #expect(abs(dock.cellStates[1].openFraction - 0.3) < 0.01)
    fixture.send(0, phase: .cancelled, time: 100.02)
    for _ in 0..<100 where dock.cellStates[0].openFraction < 0.999 {
        try await Task.sleep(for: .milliseconds(10))
        CATransaction.flush()
    }
    #expect(dock.cellStates[0].openFraction > 0.999)
    fixture.send(-5, phase: nil, time: 101)
    #expect(fixture.sidebar.spaceShown == 1)
    #expect(dock.cellStates[0].openFraction > 0.999 && dock.cellStates[1].openFraction < 0.001)
    fixture.sidebar.finishScrollPresentation()
    #expect(dock.cellStates[1].openFraction == 1)
}

@Test @MainActor
func dockCheckSampleLookStaysOffOutsideTheScreenCheck() throws {
    let fixture = try LibraryScrollFixture(space: 0, floating: false)
    defer { fixture.window.contentView = nil }
    let dock = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? SpaceDockView }.first)
    let before = dock.cellStates.map(\.openFraction)
    #expect(fixture.sidebar.dockCheckSampleLook() == 0)
    #expect(dock.cellStates.map(\.openFraction) == before)
}

@Test @MainActor
func springDockRefreshesOnlyCellsWithChangedFill() throws {
    let fixture = try LibraryScrollFixture(space: 0, floating: false)
    defer { fixture.window.contentView = nil }
    let dock = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? SpaceDockView }.first)
    let cells = dock.subviews.compactMap { $0 as? SpaceDockButton }
    try #require(cells.count >= 2)
    func markGlyphs() {
        for cell in cells {
            cell.attributedTitle = NSAttributedString(string: cell.title,
                attributes: [.foregroundColor: NSColor.magenta])
        }
    }

    dock.updateSelection(at: -0.5, sampling: false)
    markGlyphs()
    dock.updateSelection(at: -0.5, sampling: true)
    #expect(cells.allSatisfy { $0.checkGlyphColor == .magenta })

    dock.updateSelection(at: -0.25, sampling: true)
    #expect(cells[0].openFraction == 0.75)
    #expect(cells[0].checkGlyphColor != .magenta)
    #expect(cells.dropFirst().allSatisfy { $0.checkGlyphColor == .magenta })

    markGlyphs()
    dock.updateSelection(at: -0.25, sampling: true)
    #expect(cells.allSatisfy { $0.checkGlyphColor == .magenta })
}

@Test @MainActor
func springDockUpdatesLibraryFillWhenTheLibraryEntersOrLeaves() throws {
    let fixture = try LibraryScrollFixture(space: 0, floating: false)
    defer { fixture.window.contentView = nil }
    let library = try #require(libraryScrollDescendants(fixture.sidebar).compactMap { $0 as? DownloadsButton }.first)
    let marker = NSColor.magenta.cgColor
    library.libraryFill.backgroundColor = marker

    fixture.sidebar.updateDockSelection(sampling: true)
    #expect(library.libraryFill.backgroundColor == marker)

    fixture.sidebar.updateDockSelection(offset: Double(fixture.sidebar.bounds.width) / 2, sampling: true)
    #expect(fixture.sidebar.libraryOpenFraction == 0.5)
    #expect(library.libraryFill.backgroundColor != marker)
    fixture.sidebar.updateDockSelection(sampling: true)
    #expect(library.libraryFill.backgroundColor?.alpha == 0)
}

@Test @MainActor
func equalLookFollowColorsNewPreviewAndSkipsRepeatedRecolors() throws {
    let fixture = try LibraryScrollFixture(space: 1, floating: false)
    defer { fixture.window.contentView = nil }
    let sidebar = fixture.sidebar
    let panel = try #require(sidebar.superview as? SidebarPanelView)
    var snapshot = scrollTestSnapshot()
    snapshot.shownSpaceId = "space-1"
    sidebar.update(snapshot: snapshot)
    sidebar.layoutSubtreeIfNeeded()
    sidebar.refreshLook()
    sidebar.workCountsForCheck = .init()
    var renders = 0
    panel.reduceTransparency = { renders += 1; return false }
    fixture.send(-40, phase: .began, time: 100)
    let preview = try #require(libraryScrollDescendants(sidebar).compactMap { $0 as? SidebarView }.first { $0.spaceShown == 2 })
    #expect(libraryScrollDescendants(preview).contains { $0 is SidebarRowView })
    #expect(preview.workCountsForCheck?.rowColorPasses == 1)
    for i in 1...4 { fixture.send(-10, phase: .changed, time: 100 + Double(i) * 0.01) }
    #expect(renders == 0)
    #expect(sidebar.workCountsForCheck?.rowColorPasses == 0)
    #expect(preview.workCountsForCheck?.rowColorPasses == 1)
}

@Test @MainActor
func sampledSwitchWorkCounts() throws {
    let first = Look(colors: [LookColor(red: 0.1, green: 0, blue: 0, x: 0.5, y: 0.5)],
                     opacity: 1, grain: 0, glass: false, appearance: .dark)
    let second = Look(colors: [LookColor(red: 0, green: 0, blue: 0.1, x: 0.5, y: 0.5)],
                      opacity: 1, grain: 0, glass: false, appearance: .dark)
    let spaceFrames: [CGFloat] = [0.25, 0.5, 0.75, 1]
    let libraryFrames: [CGFloat] = [0, -0.25, -0.5, 0]
    for (name, nextLook, positions, expected) in [
        ("equal Looks", first, spaceFrames, [0, 8, 0]),
        ("different Looks", second, spaceFrames, [4, 16, 0]),
        ("Library edge", first, libraryFrames, [0, 3, 3]),
    ] {
        let fixture = try LibraryScrollFixture(space: 0, floating: false, looks: [first, nextLook, nil, nil])
        let container = try #require(fixture.window.contentView)
        fixture.window.contentView = nil
        let sidebar = fixture.sidebar
        container.layoutSubtreeIfNeeded()
        let panel = try #require(sidebar.superview as? SidebarPanelView)
        let column = try #require(fixture.scroll.superview as? NSStackView)
        let layer = try #require(column.layer)
        let descendants = libraryScrollDescendants(sidebar)
        let dock = try #require(descendants.compactMap { $0 as? SpaceDockView }.first)
        let cells = dock.subviews.compactMap { $0 as? SpaceDockButton }
        let library = try #require(descendants.compactMap { $0 as? DownloadsButton }.first)
        try #require(cells.count == 4 && cells.allSatisfy { $0.glyph != .dot && $0.attributedTitle.length > 0 })
        try #require(sidebar.bounds.width > 0)
        sidebar.refreshLook()
        sidebar.updateDockSelection()

        var renders = 0
        var refreshedCells = 0
        var fillUpdates = 0
        panel.reduceTransparency = { renders += 1; return false }
        let marker = NSColor.magenta
        for position in positions {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.transform = CATransform3DMakeTranslation(-position * sidebar.bounds.width, 0, 0)
            for cell in cells {
                let title = NSMutableAttributedString(attributedString: cell.attributedTitle)
                title.addAttribute(.foregroundColor, value: marker, range: NSRange(location: 0, length: title.length))
                cell.attributedTitle = title
            }
            library.libraryFill.backgroundColor = marker.cgColor
            CATransaction.commit()

            // Why not wait for the display link? A model transform gives the sampler fixed positions.
            #expect(NSApp.sendAction(NSSelectorFromString("sampleLook"), to: sidebar, from: nil))
            #expect(dock.selectionPosition == position)
            refreshedCells += cells.filter { $0.checkGlyphColor != marker }.count
            if library.libraryFill.backgroundColor != marker.cgColor { fillUpdates += 1 }
        }
        let counts = [renders, refreshedCells, fillUpdates]
        #expect(counts == expected, "\(name): panel renders, dock cells recolored per frame, Library fill updates")
    }
}
