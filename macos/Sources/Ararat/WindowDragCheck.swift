import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

private final class PopupDrawProbe: NSView {
    var stage = "initial"
    var reachedTitle = false
    var drewTitle = false
    var samples: [String: [[NSRect]]] = [:]
    private var views: [NSView] = []

    func start(_ bar: PopupBarView, window: NSWindow) {
        let types: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]
        views = types.compactMap { window.standardWindowButton($0) }
        views.append(bar)
        if let little = bar as? LittleWindowBarView {
            views += little.focusButtons.prefix(3).map { $0 as NSView }
        }
        views += bar.subviews.filter { $0 is NSTextField || $0 is NSImageView }
        for view in views {
            NotificationCenter.default.addObserver(self, selector: #selector(invalidateSample),
                name: NSView.frameDidChangeNotification, object: view)
        }
        frame = NSRect(x: 0, y: bar.frame.minY, width: 1, height: 1)
        bar.superview?.addSubview(self)
        needsDisplay = true
    }

    @objc private func invalidateSample() { needsDisplay = true }

    override func viewWillDraw() {
        super.viewWillDraw()
        drewTitle = reachedTitle
        samples[stage, default: []].append(views.map {
            $0.isHiddenOrHasHiddenAncestor || $0.alphaValue == 0 || $0.window !== window
                ? .zero : $0.convert($0.bounds, to: nil)
        })
    }
}

/// P4 item 1: the window moves from the sidebar's empty areas and from the frame around the page
/// card, and not from a row, a dock cell or a control (the owner, 2026-11-15). Each step posts a
/// press, two moves and a release at the window server and reads the window's frame: the first
/// move is just past 3 pt and is what hands the press over, and the second is the motion the
/// window follows after it. The events go to the HID tap because `NSWindow.performDrag(with:)`
/// does not start from an event injected into the app's own queue: measured on the host
/// (2026-11-16), a pre-pressed event returns at once and the frame stays, while an event the
/// window server delivers starts the drag and follows the later moves.
///
/// The drag views store the press on `mouseDown` and hand it to `performDrag(with:)` on the first
/// `mouseDragged` past 3 pt (design, 2026-11-16), so this check's posted sequence is the whole
/// model: without the move nothing moves, and a stationary second press is what runs the
/// title-bar action.
/// The check also captures the row list's scroller after a scroll (P4 item 5), which needs the
/// same drawn sidebar.
@MainActor
final class WindowDragCheckState {
    struct PrivateLights {
        struct Button {
            let visible: Bool
            let offset: CGFloat?

            var details: [String: Any] {
                ["present": offset != nil, "visible": visible, "offset_y": offset.map { $0 as Any } ?? NSNull()]
            }
        }

        enum Result { case waiting, ready, timedOut }

        private(set) var start: TimeInterval?
        private var samples = 0
        private(set) var details: [String: Any] = [:]

        mutating func sample(_ buttons: [String: Button], at now: TimeInterval) -> Result {
            let elapsed = now - (start ?? now)
            let current = buttons.mapValues(\.details)
            if start == nil {
                start = now
                details["first"] = current
            }
            samples += 1
            details["last"] = current
            details["samples"] = samples
            details["elapsed_seconds"] = elapsed
            details["timed_out"] = elapsed >= 2
            if elapsed >= 2 { return .timedOut }
            let centered = buttons.count == 3 && buttons.values.allSatisfy { button in
                guard button.visible, let offset = button.offset else { return false }
                return abs(offset) <= 0.5
            }
            return centered ? .ready : .waiting
        }
    }

    var privateLights = PrivateLights()
    fileprivate var drawProbe: PopupDrawProbe?

    /// One posted gesture: where the press lands, how far the pointer travels, and whether the
    /// window is expected to follow it.
    struct Step {
        var name: String
        var point: String
        var delta: NSPoint
        var movesWindow: Bool

        static func presenter(nested: Bool, fullscreen: Bool = false) -> Step {
            let name = nested ? "nested" : (fullscreen ? "fullscreen_popup" : "popup")
            let delta = nested ? NSPoint(x: -80, y: -120) : NSPoint(x: 60, y: -40)
            return Step(name: "\(name)_drag", point: name, delta: delta, movesWindow: true)
        }

        func hasRoom(from frame: NSRect, beside sibling: NSRect, in visible: NSRect) -> Bool {
            let path = frame.union(frame.offsetBy(dx: delta.x, dy: delta.y))
            return visible.contains(path) && visible.contains(sibling) && !path.intersects(sibling)
        }

        func anchor(frameUnchanged: Bool, movedFull: Bool, movedFromHandOver: Bool) -> String {
            if !movesWindow && frameUnchanged { return "none" }
            return movedFull ? "full" : (movedFromHandOver ? "hand_over" : "none")
        }
    }

    static let names = ["seed", "post_permission", "regions", "frame_stable", "points_inside_screen", "header_point",
                        "sidebar_drag", "header_drag", "above_card_drag", "cell_keeps_frame",
                        "row_keeps_frame", "scroller_overlay", "scroller_after_scroll",
                        "scroller_hidden_immediately"]
    static let probes = ["popup=1", "toolbar=no", "plain"]
    static let screens = probes + ["capture_sidebar", "capture_scroller", "capture_scroller_later",
                          "capture_scroller_horizontal", "little_window_only",
                          "fullscreen_popup", "fullscreen_popup_drag", "capture_fullscreen_popup",
                          "popup", "popup_drag", "capture_popup", "nested", "nested_drag", "capture_nested",
                          "nested_drag_room", "sibling_keeps_frame",
                          "private_popup", "private_drag", "capture_private", "private_no_frame_save",
                          "private_no_archive", "private_no_restore", "private_draw_frames", "popup_draw_frames"]

    var conditions: [String: Bool] = [:]
    var images: [String: String] = [:]
    var details: [String: Any] = [:]
    var waitName = ""
    var waitTicks = 0
    var baseFrame = NSRect.zero
    var siblingBefore = NSRect.zero
    /// A point on the page, away from every drag area: each gesture parks the pointer there, so
    /// the window server cannot chain two presses into a double click.
    var neutralPoint = NSPoint.zero
    /// False when a step started from a frame other than `baseFrame` (a leftover zoom).
    var frameStable = true
    var frameBefore = NSRect.zero
    var dragDelta = NSPoint.zero
    /// The offset from the press to the dragged point that hands the drag over: the window server
    /// may catch the window up from it, or move it only with the motion after it (review M1 of
    /// review 8).
    var handover = NSPoint.zero
    var points: [String: NSPoint] = [:]
    var targets: [String: String] = [:]
    var steps: [Step] = []
    var stepIndex = 0
    var dragDeadline: TimeInterval = 0
    var laterDeadline: TimeInterval = 0
    /// Set once a positive step moved the window, so a "no frame change" step cannot pass when
    /// nothing was delivered at all.
    var movedPositive = false
    var capturing = false
    var opener: (any ARTabAPI)?
    var openerProfile = ""
    typealias Persistence = (frame: LittleWindowFrame?, archive: [ArchiveEntry], windows: Set<String>)
    var beforePrivate: Persistence?

    func mark(_ name: String, _ value: Bool = true) {
        conditions[name] = value
        FileHandle.standardError.write(Data("ararat-trace: window-drag \(name)=\(value)\n".utf8))
    }

    func wait(_ name: String, _ value: String) {
        if waitName != name || waitTicks % 20 == 0 {
            FileHandle.standardError.write(Data("ararat-trace: window-drag wait=\(name) current=\(value)\n".utf8))
        }
        if waitName != name { waitTicks = 0; waitName = name }
        waitTicks += 1
    }

    static func conditionNames(screen: Bool) -> [String] {
        names + (screen ? screens : [])
    }

    static func slidesSelected(_ item: String?, selected: String?, active: String?) -> Bool {
        item != nil && selected == item && active == item
    }

    static func mouseEvent(_ type: CGEventType, at point: CGPoint, from previous: CGPoint? = nil) -> CGEvent? {
        guard let source = CGEventSource(stateID: .hidSystemState),
              let event = CGEvent(mouseEventSource: source, mouseType: type,
                                  mouseCursorPosition: point, mouseButton: .left) else { return nil }
        let previous = previous ?? point
        // Do not rely on source state for deltas; each drag follows the previous posted point.
        event.setIntegerValueField(.mouseEventDeltaX, value: Int64((point.x - previous.x).rounded()))
        event.setIntegerValueField(.mouseEventDeltaY, value: Int64((point.y - previous.y).rounded()))
        if type != .mouseMoved { event.setIntegerValueField(.mouseEventClickState, value: 1) }
        return event
    }

    func diagnostics(screen: Bool) -> [String: Any] {
        let names = Self.conditionNames(screen: screen)
        return ["conditions": Dictionary(uniqueKeysWithValues: names.map { ($0, conditions[$0] == true) }),
                "failed_conditions": names.filter { conditions[$0] != true },
                "images": images, "details": details, "targets": targets, "steps": steps.map(\.name),
                "points": points.mapValues { ["x": $0.x, "y": $0.y] }, "wait": waitName,
                "unverified": ["A double-click on the title bar areas (the check posts one stationary press per drag; the rule is a pure test)",
                               "A full-screen window's refusal (pinned as a pure rule)",
                               "The knob's drawn shape and its fade (design reads the captures)"]]
    }
}

extension Runtime {
    func windowDragCheckTick(screen: Bool) {
        if windowDragCheck == nil { windowDragCheck = WindowDragCheckState() }
        let child = children.first { $0.isPrivateWindow }
        let target: (any ARWindowHostAPI)?
        switch browserCheckPhase {
        case 6...8, 11...15, 17, 18: target = popups.last?.host
        case 4, 5: target = child?.host
        default: target = host
        }
        guard let check = windowDragCheck, !check.capturing, let window = target?.window() else { return }
        func wait(_ name: String) {
            check.wait(name, "phase=\(browserCheckPhase) step=\(check.stepIndex) frame=\(window.frame) key=\(window.isKeyWindow) visible=\(window.isVisible)")
        }
        func capture(_ name: String) -> Bool {
            guard screen else { return true }
            // The screenshot spins the run loop; a tick arriving inside it must not start another
            // step (the other checks' `capturing` flag).
            check.capturing = true; defer { check.capturing = false }
            guard let path = promptScreenScreenshot(window, name: "window-drag-\(name)", withoutShadow: true) else { return false }
            check.images[name] = path
            return true
        }
        /// A real event at the HID tap, at a CG screen point (top-left origin) computed once
        /// before anything is posted: a point converted later would follow a window the first
        /// event has already moved (review M1).
        func post(_ type: CGEventType, at point: CGPoint, from previous: CGPoint? = nil) {
            guard let event = WindowDragCheckState.mouseEvent(type, at: point, from: previous) else { return }
            CheckWindowWait.postHID(event)
        }
        /// The window point in AppKit screen coordinates and in CG's top-left screen coordinates.
        func appKitScreen(_ point: NSPoint) -> NSPoint { window.convertPoint(toScreen: point) }
        func cgScreen(_ point: NSPoint) -> CGPoint {
            let flipped = (NSScreen.screens.first?.frame.height ?? 0) - point.y
            return CGPoint(x: point.x, y: flipped)
        }
        /// Press, move and release over time: the drag session needs the press delivered before
        /// the move, and the frame is read after the release. Every point is fixed in screen
        /// coordinates first. A gesture starts with the pointer parked on the page, inside the
        /// screen's visible frame, and waits longer than the double-click interval, so the window
        /// server sees one lone click rather than the second of a pair. A drag that reached the
        /// menu bar, or left the visible frame, would fill the screen instead of moving the
        /// window by design's rerun (review H2).
        func start(_ step: WindowDragCheckState.Step) {
            let startPoint = check.points[step.point] ?? .zero
            let endPoint = NSPoint(x: startPoint.x + step.delta.x, y: startPoint.y + step.delta.y)
            check.frameBefore = window.frame
            check.dragDelta = step.delta
            // The check's precondition: a leftover zoom or a failed restore must not decide this
            // step, so the frame is asserted and named before anything is posted.
            let stable = check.frameBefore.origin == check.baseFrame.origin && check.frameBefore.size == check.baseFrame.size
            if !stable {
                check.frameStable = false
                check.details["frame_mismatch_\(step.name)"] = ["expected": ["x": check.baseFrame.origin.x, "y": check.baseFrame.origin.y,
                                                                          "width": check.baseFrame.width, "height": check.baseFrame.height],
                                                                 "before": ["x": check.frameBefore.origin.x, "y": check.frameBefore.origin.y,
                                                                            "width": check.frameBefore.width, "height": check.frameBefore.height]]
            }
            let startScreen = appKitScreen(startPoint)
            let endScreen = appKitScreen(endPoint)
            let neutralScreen = appKitScreen(check.neutralPoint)
            let visible = (window.screen ?? NSScreen.screens.first)?.visibleFrame ?? .zero
            let inside = visible.contains(startScreen) && visible.contains(endScreen) && visible.contains(neutralScreen)
            if !inside {
                check.mark("points_inside_screen", false)
                check.details["outside_screen_\(step.name)"] = ["visible": ["x": visible.minX, "y": visible.minY,
                                                                           "width": visible.width, "height": visible.height],
                                                                 "start": ["x": startScreen.x, "y": startScreen.y],
                                                                 "end": ["x": endScreen.x, "y": endScreen.y]]
            }
            // Every posted point stays inside the screen's visible frame: a drag that reached the
            // menu bar or an edge would fill the screen instead of moving the window (review H2).
            // A point that had to be pulled in is recorded; `points_inside_screen` has already
            // named the step whose intended geometry was outside.
            let safe = visible.insetBy(dx: 1, dy: 1)
            func posted(_ point: NSPoint) -> NSPoint {
                let clamped = NSPoint(x: min(max(point.x, safe.minX), safe.maxX),
                                      y: min(max(point.y, safe.minY), safe.maxY))
                if clamped != point {
                    check.details["clamped_\(step.name)"] = ["intended": ["x": point.x, "y": point.y],
                                                             "posted": ["x": clamped.x, "y": clamped.y]]
                }
                return clamped
            }
            let startCG = cgScreen(posted(startScreen)), endCG = cgScreen(posted(endScreen)), neutralCG = cgScreen(posted(neutralScreen))
            // A dragged point just past 3 pt comes first: that point is what hands the press to
            // the window server, and the end point is the motion that follows the hand-over, so
            // the drag is not left with only the release to come (review M1 of review 8).
            let length = hypot(step.delta.x, step.delta.y)
            let handover = length > 0 ? NSPoint(x: step.delta.x * min(5, length) / length,
                                                y: step.delta.y * min(5, length) / length) : .zero
            let midwayScreen = NSPoint(x: startScreen.x + handover.x, y: startScreen.y + handover.y)
            // The window server may catch the window up from the press at the hand-over, or move
            // it only with the motion after it: both are accepted, and which one happened is
            // recorded, so a shortfall of up to the hand-over offset is not read as a fault.
            check.handover = handover
            let midwayCG = cgScreen(posted(midwayScreen))
            let gap = max(0.9, NSEvent.doubleClickInterval + 0.3)
            post(.mouseMoved, at: neutralCG)
            DispatchQueue.main.asyncAfter(deadline: .now() + gap) { post(.leftMouseDown, at: startCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.15) { post(.leftMouseDragged, at: midwayCG, from: startCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.30) { post(.leftMouseDragged, at: endCG, from: midwayCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.45) { post(.leftMouseUp, at: endCG) }
            check.dragDeadline = ProcessInfo.processInfo.systemUptime + gap + 0.9
        }
        /// Back to the frame phase 0 recorded, origin and size: a leftover zoom from one step must
        /// not make the next step fail or pass for the wrong reason.
        func restore() {
            window.setFrame(check.baseFrame, display: false)
        }
        func persistence() -> WindowDragCheckState.Persistence? {
            guard let session = adapter?.session else { return nil }
            return session.queue.sync {
                guard let store = session.store else { return nil }
                return (store.littleWindowFrame(), store.snapshot(windowId: windowID).archive,
                        Set(store.keptWindows().map(\.id)))
            }
        }
        func finish() {
            let result = check.diagnostics(screen: screen)
            finishBrowserCheck(ok: (result["failed_conditions"] as? [String] ?? ["invalid"]).isEmpty, values: result)
        }
        func openPresenter(_ tab: any ARTabAPI) -> Bool {
            guard let view = tab.view, view.window === window, window.isKeyWindow else { return false }
            let point = appKitScreen(view.convert(NSPoint(x: view.bounds.midX, y: view.bounds.midY), to: nil))
            guard NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0) == window.windowNumber else { return false }
            check.opener = tab
            post(.leftMouseDown, at: cgScreen(point))
            post(.leftMouseUp, at: cgScreen(point))
            return true
        }
        if browserCheckPhase == 6 || browserCheckPhase == 11 {
            let name = browserCheckPhase == 6 ? "private_draw_frames" : "popup_draw_frames"
            if check.conditions[name] == nil {
                guard let popup = popups.last, let bar = (popup.littleWindow?.bar as PopupBarView?) ?? popup.privateBar,
                      let tab = (target?.tabs() as? [any ARTabAPI])?.first, let view = tab.view,
                      !tab.isLoading, window.isKeyWindow, bar.checkAddressText == "127.0.0.1" else { return }
                let slide = "Slide 7 640x360"
                guard let probe = check.drawProbe else {
                    guard tab.title == slide else { return }
                    let probe = PopupDrawProbe()
                    check.drawProbe = probe
                    probe.start(bar, window: window)
                    return
                }
                let stages = [("initial", slide), ("title", "Title only"), ("push", "Second"),
                              ("back", "Back"), ("forward", "Forward"), ("reload", slide)]
                guard let i = stages.firstIndex(where: { $0.0 == probe.stage }), tab.title == stages[i].1 else {
                    probe.needsDisplay = true
                    wait("\(name) \(probe.stage) \(tab.title)")
                    return
                }
                guard probe.drewTitle else {
                    probe.reachedTitle = true
                    probe.needsDisplay = true
                    return
                }
                if i + 1 < stages.count {
                    let next = stages[i + 1].0
                    let history = next == "back" || next == "forward"
                        ? popup.littleWindow?.bar.focusButtons[next == "back" ? 0 : 1] : nil
                    guard history?.isEnabled != false else { return }
                    let point = appKitScreen(view.convert(NSPoint(x: 40, y: view.bounds.midY), to: nil))
                    guard NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0) == window.windowNumber else { return }
                    probe.stage = next
                    probe.reachedTitle = false
                    probe.drewTitle = false
                    probe.needsDisplay = true
                    if next == "reload" {
                        tab.reload()
                    } else if let history {
                        history.performClick(nil)
                    } else {
                        post(.leftMouseDown, at: cgScreen(point))
                        post(.leftMouseUp, at: cgScreen(point))
                    }
                    return
                }
                let baseline = probe.samples["initial"]?.first ?? []
                check.details[name] = probe.samples.mapValues { $0.map { $0.map(NSStringFromRect) } }
                check.mark(name, baseline.count == (popup.littleWindow == nil ? 6 : 9)
                    && !baseline.contains(.zero) && probe.samples.values.allSatisfy { $0.allSatisfy { $0 == baseline } })
                probe.removeFromSuperview()
                check.drawProbe = nil
            }
        }
        switch browserCheckPhase {
        case 0:
            guard let sidebar, let container, window.isVisible, CheckWindowWait.keyWindowReady(window.isKeyWindow), !sidebar.checkCreateSpace.open,
                  let rowPoint = sidebar.checkRowPoint(), let cellPoint = sidebar.checkDockCellPoint() else {
                wait("key window, row and dock cell"); return
            }
            // Why first: without permission to post events at the window server every gesture
            // below is dropped silently, and the "no frame change" steps would pass for the wrong
            // reason (review M2).
            let canPost = CheckWindowWait.canPostHID()
            check.mark("post_permission", canPost)
            guard canPost else { finish(); return }
            check.points = sidebar.checkDragAreaPoints()
            check.points["header_gap"] = container.checkHeaderGapPoint()
            check.points["above_card"] = container.checkAboveCardPoint()
            check.points["row"] = rowPoint
            check.points["dock_cell"] = cellPoint
            for (name, point) in check.points {
                check.targets[name] = container.checkPressTarget(at: point)
            }
            // The empty sidebar areas reach the sidebar (or its list), the header's gap its own
            // view and the card's margins the container: all of them are the title bar.
            let empty = ["below_rows", "dock_gap", "column_gap"].compactMap { check.targets[$0] }
            check.mark("regions", check.targets["above_card"] == "frame"
                       && check.targets["header_gap"] == "header"
                       && empty.allSatisfy { $0 == "sidebar" || $0 == "list" }
                       && check.targets["row"] != "frame" && check.targets["row"] != "sidebar"
                       && check.targets["dock_cell"] != "frame" && check.targets["dock_cell"] != "sidebar")
            check.mark("header_point", check.targets["header_gap"] == "header")
            check.mark("seed", !empty.isEmpty)
            check.mark("points_inside_screen", true)
            // The frame every step starts from, and the pointer's parking place on the page.
            window.center()
            check.baseFrame = window.frame
            check.neutralPoint = NSPoint(x: max(60, window.frame.width - 60), y: 60)
            if screen { check.mark("capture_sidebar", capture("sidebar")) }
            let sidebarPoint = check.points["below_rows"] != nil ? "below_rows"
                : (check.points["dock_gap"] != nil ? "dock_gap" : "column_gap")
            check.steps = [
                .init(name: "sidebar_drag", point: sidebarPoint,
                      delta: NSPoint(x: 60, y: -40), movesWindow: true),
                .init(name: "header_drag", point: "header_gap", delta: NSPoint(x: 40, y: -30), movesWindow: true),
                // Downward on purpose (review H2): a drag up into the menu bar fills the
                // screen on this macOS, which is not our window drag at all.
                .init(name: "above_card_drag", point: "above_card", delta: NSPoint(x: -40, y: -30), movesWindow: true),
                .init(name: "cell_keeps_frame", point: "dock_cell", delta: NSPoint(x: 0, y: -6), movesWindow: false),
                .init(name: "row_keeps_frame", point: "row", delta: NSPoint(x: 0, y: -20), movesWindow: false),
            ]
            start(check.steps[0])
            browserCheckPhase = 1
        case 1, 7, 12, 15, 18:
            guard ProcessInfo.processInfo.systemUptime >= check.dragDeadline else { wait("drag \(check.stepIndex)"); return }
            let step = check.steps[check.stepIndex]
            let after = window.frame
            // The window follows the motion after the hand-over; whether the window server also
            // catches it up from the press is not known, so the full delta and the delta less the
            // hand-over offset are both accepted, and the anchor is recorded (review M1 of
            // review 8). A real hand loses the same few points.
            let full = NSPoint(x: check.frameBefore.origin.x + check.dragDelta.x,
                               y: check.frameBefore.origin.y + check.dragDelta.y)
            let handOver = NSPoint(x: full.x - check.handover.x, y: full.y - check.handover.y)
            let movedFull = abs(after.origin.x - full.x) <= 2 && abs(after.origin.y - full.y) <= 2
            let movedFromHandOver = abs(after.origin.x - handOver.x) <= 3 && abs(after.origin.y - handOver.y) <= 3
            let moved = movedFull || movedFromHandOver
            if step.movesWindow {
                check.movedPositive = check.movedPositive || moved
                check.mark(step.name, moved)
            } else {
                // A "no frame change" step only means something once a posted gesture has moved
                // the window in this run; otherwise it passes because nothing was delivered.
                check.mark(step.name, check.movedPositive && after == check.frameBefore)
            }
            var details: [String: Any] = ["from": step.point, "moves": step.movesWindow,
                                        "before": ["x": check.frameBefore.origin.x, "y": check.frameBefore.origin.y],
                                        "expected": ["x": full.x, "y": full.y],
                                        "expected_from_hand_over": ["x": handOver.x, "y": handOver.y],
                                        "anchor": step.anchor(frameUnchanged: after == check.frameBefore,
                                                              movedFull: movedFull, movedFromHandOver: movedFromHandOver),
                                        "after": ["x": after.origin.x, "y": after.origin.y],
                                        "delta": ["x": check.dragDelta.x, "y": check.dragDelta.y]]
            if browserCheckPhase == 15 {
                let sibling = littleWindows.first?.window?.frame
                details["sibling_before"] = NSStringFromRect(check.siblingBefore)
                details["sibling_after"] = sibling.map(NSStringFromRect) ?? "missing"
                check.mark("sibling_keeps_frame", sibling == check.siblingBefore)
            }
            check.details[step.name] = details
            if browserCheckPhase != 1 {
                let name = step.point
                check.mark("capture_\(name)", capture(name))
                if browserCheckPhase == 18 {
                    littleWindows.last?.close()
                    browserCheckPhase = 19
                    return
                }
                check.opener = nil
                if browserCheckPhase == 7 {
                    browserCheckPhase = 8
                    child?.host?.close()
                    return
                }
                if browserCheckPhase == 15 { finish(); return }
                guard let visible = window.screen?.visibleFrame else { finish(); return }
                window.setFrameOrigin(NSPoint(x: visible.maxX - after.width - 24, y: visible.minY + 24))
                browserCheckPhase = 13
                host?.close()
                return
            }
            guard let sidebar else { return }
            restore()
            check.stepIndex += 1
            guard check.stepIndex < check.steps.count else {
                check.mark("frame_stable", check.frameStable)
                // P4 item 5: the row list is always the overlay knob, and a vertical scroll shows it.
                check.mark("scroller_overlay", sidebar.checkListScroller.style == .overlay)
                sidebar.checkScrollList(dx: 0, dy: -24)
                check.mark("scroller_after_scroll", sidebar.checkListScroller.hasVerticalScroller)
                if screen { check.mark("capture_scroller", capture("scroller-scroll")) }
                check.laterDeadline = ProcessInfo.processInfo.systemUptime + 2.0
                browserCheckPhase = 2
                return
            }
            start(check.steps[check.stepIndex])
        case 2:
            guard let sidebar else { return }
            guard ProcessInfo.processInfo.systemUptime >= check.laterDeadline else { wait("the overlay's fade"); return }
            // Two seconds after the scroll the system's overlay scroller has faded: the capture
            // must show no knob (design reads it).
            if screen { check.mark("capture_scroller_later", capture("scroller-later")) }
            sidebar.checkScrollList(dx: 20, dy: 0)
            check.mark("scroller_hidden_immediately", !sidebar.checkListScroller.hasVerticalScroller)
            if screen { check.mark("capture_scroller_horizontal", capture("scroller-horizontal")) }
            guard screen else { finish(); return }
            browserCheckPhase = 3
        case 3:
            guard window.isKeyWindow,
                  let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.command, .shift],
                      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                      context: nil, characters: "n", charactersIgnoringModifiers: "N", isARepeat: false, keyCode: 45)
            else { wait("regular window before private shortcut"); return }
            check.beforePrivate = persistence()
            browserCheckPhase = 4
            NSApp.sendEvent(event)
        case 4:
            guard let port = promptFixturePort, let target, target.isPrivateWindow(), target.hasBrowser() else {
                wait("private browser"); return
            }
            guard window.isKeyWindow else {
                window.makeKeyAndOrderFront(nil)
                NSApp.activate(ignoringOtherApps: true)
                wait("private key window"); return
            }
            guard let selected = child?.snapshot.selectedId, target.activeItemId() == selected,
                  let navigation = target.navigationTarget(),
                  target.navigateURL("http://127.0.0.1:\(port)/private-slides", target: navigation)
            else { wait("private slides navigation"); return }
            browserCheckPhase = 5
        case 5:
            guard let tab = (target?.tabs() as? [any ARTabAPI])?.first(where: { $0.title == "Slides ready" }),
                  !tab.isLoading, openPresenter(tab) else { wait("private slides"); return }
            browserCheckPhase = 6
        case 6:
            guard popups.count == 1, let popup = popups.last, let bar = popup.privateBar, let target, window.isKeyWindow,
                  let tab = (target.tabs() as? [any ARTabAPI])?.first, !tab.isLoading,
                  let opener = check.opener, opener.title == "Presenter acknowledged",
                  tab.title == "Slide 7 640x360", bar.checkAddressText == "127.0.0.1",
                  let visible = window.screen?.visibleFrame else { wait("private presenter"); return }
            if check.privateLights.start == nil { popup.rootView.layoutSubtreeIfNeeded() }
            let card = popup.card.frame
            let step = WindowDragCheckState.Step(name: "private_drag", point: "private",
                                                 delta: NSPoint(x: 60, y: -40), movesWindow: true)
            let room = visible.contains(window.frame.union(window.frame.offsetBy(dx: step.delta.x, dy: step.delta.y)))
            let press = bar.convert(NSPoint(x: bar.bounds.maxX - 40, y: bar.bounds.midY), to: nil)
            guard NSWindow.windowNumber(at: appKitScreen(press), belowWindowWithWindowNumber: 0) == window.windowNumber else {
                wait("private bar unobstructed"); return
            }
            let controls = bar.subviews.contains { $0 is NSButton || ($0 as? NSTextField)?.isEditable == true }
            let lights: [String: NSWindow.ButtonType] = ["close": .closeButton, "miniaturize": .miniaturizeButton, "zoom": .zoomButton]
            let buttons = lights.mapValues { type in
                let button = window.standardWindowButton(type)
                return WindowDragCheckState.PrivateLights.Button(
                    visible: button?.isHiddenOrHasHiddenAncestor == false,
                    offset: button.map { bar.convert($0.bounds, from: $0).midY - bar.bounds.midY })
            }
            let result = check.privateLights.sample(buttons, at: ProcessInfo.processInfo.systemUptime)
            check.details["private_lights"] = check.privateLights.details
            guard result != .waiting else { wait("private lights"); return }
            let centered = result == .ready
            check.details["private"] = ["opener": opener.title, "viewport": tab.title, "address": bar.checkAddressText,
                                        "mask": bar.checkMaskVisible, "controls": controls, "room": room, "lights": centered,
                                        "card": NSStringFromRect(card), "bar": NSStringFromRect(bar.frame)]
            check.mark("private_popup", room && centered && target.isPrivateWindow() && child?.host?.isPrivateWindow() == true &&
                       target.profileDirectory() == child?.host?.profileDirectory() && target.checkStockBrowsers() == 0 &&
                       opener.liveId != tab.liveId && opener.view?.window === child?.host?.window() &&
                       popup.littleWindow == nil && littleWindows.isEmpty && !controls && bar.checkMaskVisible &&
                       window.appearance?.name == .darkAqua && !window.isRestorable &&
                       card == NSRect(x: 0, y: 0, width: 640, height: 360) &&
                       bar.frame == NSRect(x: 0, y: 360, width: 640, height: 48))
            guard room else { finish(); return }
            check.baseFrame = window.frame
            check.neutralPoint = NSPoint(x: card.midX, y: card.midY)
            check.points[step.point] = press
            check.stepIndex = check.steps.count
            check.steps.append(step)
            browserCheckPhase = 7
            start(step)
        case 8:
            guard children.isEmpty, let target, target.isPrivateWindow(), window.isVisible,
                  popups.last?.privateBar?.checkAddressText == "127.0.0.1",
                  (target.tabs() as? [any ARTabAPI])?.first?.title == "Slide 7 640x360" else {
                wait("private presenter after opener close"); return
            }
            browserCheckPhase = 9
            target.close()
            host?.window().makeKeyAndOrderFront(nil)
        case 9:
            guard children.isEmpty, popups.isEmpty, window.isKeyWindow,
                  let symbol = dlsym(Launcher.handle, "AraratBrowserCount"),
                  unsafeBitCast(symbol, to: (@convention(c) () -> UInt).self)() == 1 else {
                wait("regular window after private close"); return
            }
            guard let before = check.beforePrivate, let after = persistence() else { finish(); return }
            check.mark("private_no_frame_save", after.frame == before.frame)
            check.mark("private_no_archive", after.archive == before.archive)
            check.mark("private_no_restore", after.windows == before.windows)
            guard let port = promptFixturePort, let host, let target = host.navigationTarget(),
                  host.navigateURL("http://127.0.0.1:\(port)/slides", target: target) else {
                wait(promptFixtureError ?? "slides navigation"); return
            }
            check.openerProfile = host.profileDirectory()
            browserCheckPhase = 10
        case 10:
            let tabs = host?.tabs() as? [any ARTabAPI] ?? []
            let probe = WindowDragCheckState.probes.first { check.conditions[$0] == nil }
            if let probe, let opener = check.opener {
                if probe == "plain" {
                    guard let adapter, let tab = tabs.first(where: { $0.title == probe }), let item = tab.itemId,
                          snapshot.selectedId == item, host?.activeItemId() == item, tab.view?.window === window else {
                        wait("unfeatured window.open tab"); return
                    }
                    check.mark(probe, popups.isEmpty && tab.liveId != opener.liveId)
                    adapter.close(id: item)
                } else {
                    guard popups.count == 1, let controller = popups.first?.littleWindow, controller.window?.isVisible == true,
                          controller.checkPasswordTab?.title == probe,
                          controller.bar.checkAddressText == "127.0.0.1" else { wait(probe); return }
                    check.mark(probe, controller.window !== window && controller.profileName == check.openerProfile)
                    controller.close()
                }
                check.opener = nil
                return
            }
            guard popups.isEmpty, let tab = tabs.first(where: { $0.title == "Slides ready" }),
                  WindowDragCheckState.slidesSelected(tab.itemId, selected: snapshot.selectedId, active: host?.activeItemId()),
                  !tab.isLoading, tab.view?.window === window, window.isKeyWindow else { wait("slides"); return }
            if let probe {
                if !openPresenter(tab) { wait(probe) }
            } else {
                tab.focusCheckPage()
                tab.checkFullscreenRequest(true)
                browserCheckPhase = 16
            }
        case 16:
            guard let state = host?.checkFullscreenState(), state["tab"] as? Bool == true,
                  state["transitioning"] as? Bool == false, window.styleMask.contains(.fullScreen),
                  let tab = (host?.tabs() as? [any ARTabAPI])?.first(where: { $0.title == "Slides ready" }),
                  openPresenter(tab) else { wait("fullscreen slides"); return }
            browserCheckPhase = 17
        case 19:
            guard popups.isEmpty, littleWindows.isEmpty, !window.styleMask.contains(.fullScreen),
                  let tab = check.opener,
                  WindowDragCheckState.slidesSelected(tab.itemId, selected: snapshot.selectedId, active: host?.activeItemId()),
                  openPresenter(tab) else { wait("windowed slides"); return }
            browserCheckPhase = 11
        case 13:
            guard host == nil, children.isEmpty, popups.count == 1,
                  let symbol = dlsym(Launcher.handle, "AraratBrowserCount"),
                  unsafeBitCast(symbol, to: (@convention(c) () -> UInt).self)() == 1,
                  let tab = littleWindows.first?.checkPasswordTab, openPresenter(tab) else {
                wait("only the presenter remains"); return
            }
            check.mark("little_window_only")
            browserCheckPhase = 14
        case 11, 14, 17:
            let nested = browserCheckPhase == 14
            let fullscreen = browserCheckPhase == 17
            let width: CGFloat = fullscreen ? 1400 : 640
            let height: CGFloat = fullscreen ? 820 : 360
            let step = WindowDragCheckState.Step.presenter(nested: nested, fullscreen: fullscreen)
            let name = step.point
            guard littleWindows.count == (nested ? 2 : 1), popups.count == littleWindows.count,
                  let controller = littleWindows.last, controller.window === window, window.isKeyWindow,
                  let tab = controller.checkPasswordTab, !tab.isLoading,
                  let opener = check.opener, opener.title == "Presenter acknowledged",
                  tab.title == "Slide 7 \(Int(width))x\(Int(height))", controller.bar.checkAddressText == "127.0.0.1" else {
                wait("\(name) opener=\(check.opener?.title ?? "-") page=\(littleWindows.last?.checkPasswordTab?.title ?? "-")")
                return
            }
            let popup = controller.popup
            popup.rootView.layoutSubtreeIfNeeded()
            let bar = controller.bar
            let card = popup.card.frame
            check.details[name] = ["opener": opener.title, "viewport": tab.title, "address": bar.checkAddressText,
                                   "profile": controller.profileName, "card": NSStringFromRect(card),
                                   "bar": NSStringFromRect(bar.frame), "window": NSStringFromRect(window.frame)]
            check.mark(name, opener.liveId != tab.liveId && opener.view?.window !== window &&
                       controller.profileName == check.openerProfile && popup.host?.profileDirectory() == check.openerProfile &&
                       popup.host?.checkStockBrowsers() == 0 && (!nested || host == nil && children.isEmpty) &&
                       !window.styleMask.contains(.fullScreen) &&
                       window.frame.size == NSSize(width: width, height: height + 48) &&
                       card == NSRect(x: 0, y: 0, width: width, height: height) &&
                       bar.frame == NSRect(x: 0, y: height, width: width, height: 48))
            if fullscreen { window.center() }
            check.baseFrame = window.frame
            if nested {
                guard let sibling = littleWindows.first?.window, let visible = window.screen?.visibleFrame else {
                    finish(); return
                }
                check.siblingBefore = sibling.frame
                let room = step.hasRoom(from: window.frame, beside: sibling.frame, in: visible)
                check.mark("nested_drag_room", room)
                check.details["nested_drag_room"] = ["visible": NSStringFromRect(visible),
                                                     "sibling": NSStringFromRect(sibling.frame),
                                                     "target": NSStringFromRect(window.frame.offsetBy(dx: step.delta.x, dy: step.delta.y))]
                guard room else { finish(); return }
            }
            check.neutralPoint = NSPoint(x: card.midX, y: card.midY)
            check.points[name] = bar.convert(NSPoint(x: bar.bounds.midX, y: bar.bounds.maxY - 8), to: nil)
            check.stepIndex = check.steps.count
            check.steps.append(step)
            browserCheckPhase += 1
            start(step)
        default:
            break
        }
    }
}
