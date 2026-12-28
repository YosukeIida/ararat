import AppKit
import AraratUI
import Testing
@testable import Ararat

@Test @MainActor
func popupLightsRejectAnyMisalignedDraw() {
    let probe = PopupDrawProbe()
    let bar = CGRect(x: 0, y: 360, width: 640, height: 48)
    let aligned = [CGFloat(12.5), 35.5, 58.5].map { CGRect(x: $0, y: 377, width: 14, height: 14) } + [bar]
    probe.samples["initial"] = [aligned]
    #expect(!probe.lightsAlignedThroughout)
    probe.samples["opening"] = [aligned.map { $0 == bar ? bar : $0.offsetBy(dx: 0, dy: 11) }, aligned]
    #expect(!probe.lightsAlignedThroughout)
    probe.samples["opening"] = [aligned]
    for index in 0..<3 {
        var frames = aligned
        frames[index] = frames[index].offsetBy(dx: 0.5, dy: -0.5)
        probe.samples["reload"] = [frames]
        #expect(probe.lightsAlignedThroughout)
        frames[index] = frames[index].offsetBy(dx: 0, dy: -0.001)
        probe.samples["reload"] = [aligned, frames, aligned]
        #expect(!probe.lightsAlignedThroughout)
        frames[index] = .zero
        probe.samples["reload"] = [frames]
        #expect(!probe.lightsAlignedThroughout)
    }
}

@Test(arguments: [false, true]) @MainActor
func popupLightsAreCenteredAtFirstDisplayAndAfterRetiling(privatePopup: Bool) throws {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 360),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
                          backing: .buffered, defer: false)
    defer { window.contentView = nil }
    window.titlebarAppearsTransparent = true
    window.titleVisibility = .hidden
    let popup = PopupHost()
    popup.rootView.addSubview(popup.card)
    window.contentView = popup.rootView
    let bar: PopupBarView = privatePopup ? PrivatePopupBarView() : LittleWindowBarView()
    popup.installBar(bar, in: window, title: "Presenter", frame: LittleWindowController.popupFrame(client: window.frame), source: .page)
    let probe = PopupDrawProbe()
    probe.start(bar, window: window)
    defer { probe.removeFromSuperview() }
    for (stage, title) in [("opening", "Presenter"), ("reload", "Reloaded")] {
        window.title = title
        popup.rootView.layoutSubtreeIfNeeded()
        let close = try #require(window.standardWindowButton(.closeButton))
        #expect(!close.isDescendant(of: popup.rootView))
        let before = bar.convert(close.bounds, from: close).midY - bar.bounds.midY
        probe.stage = stage
        probe.needsDisplay = true
        let root = try #require(popup.rootView.superview)
        window.layoutIfNeeded()
        root.cacheDisplay(in: root.bounds, to: try #require(root.bitmapImageRepForCachingDisplay(in: root.bounds)))
        #expect(!window.isVisible)
        let first = try #require(probe.samples[stage]?.first)
        try #require(first.count >= 4)
        print(stage, "close offset before display", before, "at draw", first[0].midY - first[3].midY)
        #expect(probe.lightsAlignedThroughout)
    }
}

@Test @MainActor
func presenterWaitsForTheSlidesToBeSelectedAfterClosingThePlainTab() {
    #expect(!WindowDragCheckState.slidesSelected("slides", selected: "plain", active: "slides"))
    #expect(!WindowDragCheckState.slidesSelected("slides", selected: "slides", active: "plain"))
    #expect(!WindowDragCheckState.slidesSelected(nil, selected: nil, active: nil))
    #expect(WindowDragCheckState.slidesSelected("slides", selected: "slides", active: "slides"))
}

@Test @MainActor
func windowDragCheckPresentersHaveSeparateEndpoints() {
    let frame = CGRect(x: 180, y: 552, width: 640, height: 408)
    let popup = WindowDragCheckState.Step.presenter(nested: false).delta
    let step = WindowDragCheckState.Step.presenter(nested: true)
    let nested = step.delta
    #expect(frame.offsetBy(dx: popup.x, dy: popup.y).origin == CGPoint(x: 240, y: 512))
    #expect(frame.offsetBy(dx: nested.x, dy: nested.y).origin == CGPoint(x: 100, y: 432))
    let screen = CGRect(x: 0, y: 0, width: 1920, height: 1080)
    let sibling = CGRect(x: 1256, y: 24, width: 640, height: 408)
    #expect(step.hasRoom(from: frame, beside: sibling, in: screen))
    #expect(!step.hasRoom(from: frame, beside: frame.offsetBy(dx: popup.x, dy: popup.y), in: screen))
    #expect(!step.hasRoom(from: frame, beside: sibling, in: screen.insetBy(dx: 110, dy: 0)))
}

@Test @MainActor
func littleWindowPopupReservesTheBarAboveTheRequestedViewport() {
    let client = CGRect(x: 120, y: 210, width: 400, height: 240)
    let frame = LittleWindowController.popupFrame(client: client)
    #expect(frame == CGRect(x: 120, y: 162, width: 400, height: 288))
}

@Test @MainActor
func windowDragCheckAnchorDistinguishesAStillCellFromADrag() {
    let cell = WindowDragCheckState.Step(name: "cell_keeps_frame", point: "dock_cell",
                                         delta: CGPoint(x: 0, y: -6), movesWindow: false)
    let drag = WindowDragCheckState.Step(name: "header_drag", point: "header_gap",
                                         delta: CGPoint(x: 40, y: -30), movesWindow: true)
    #expect(cell.anchor(frameUnchanged: true, movedFull: false, movedFromHandOver: true) == "none")
    #expect(cell.anchor(frameUnchanged: false, movedFull: true, movedFromHandOver: false) == "full")
    #expect(drag.anchor(frameUnchanged: false, movedFull: false, movedFromHandOver: true) == "hand_over")
    #expect(drag.anchor(frameUnchanged: false, movedFull: true, movedFromHandOver: true) == "full")
}

@Test @MainActor
func windowDragCheckEventsCarryBothDeltasInCGCoordinates() throws {
    let start = CGPoint(x: 120, y: 200)
    let midway = CGPoint(x: 124.2, y: 202.8)
    let end = CGPoint(x: 180, y: 240)
    for (point, previous, dx, dy) in [(midway, start, Int64(4), Int64(3)),
                                       (end, midway, 56, 37),
                                       (start, end, -60, -40)] {
        let event = try #require(WindowDragCheckState.mouseEvent(.leftMouseDragged, at: point, from: previous))
        #expect(event.location == point)
        #expect(event.getIntegerValueField(.mouseEventDeltaX) == dx)
        #expect(event.getIntegerValueField(.mouseEventDeltaY) == dy)
        #expect(event.getIntegerValueField(.mouseEventClickState) == 1)
    }
}

@Test @MainActor
func windowDragCheckStationaryEventsHaveNoDelta() throws {
    for type: CGEventType in [.mouseMoved, .leftMouseDown, .leftMouseUp] {
        let event = try #require(WindowDragCheckState.mouseEvent(type, at: CGPoint(x: 180, y: 240)))
        #expect(event.getIntegerValueField(.mouseEventDeltaX) == 0)
        #expect(event.getIntegerValueField(.mouseEventDeltaY) == 0)
    }
}
