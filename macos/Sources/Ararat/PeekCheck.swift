import AppKit
import AraratEngineAPI
import AraratKit
import ObjectiveC.runtime

@MainActor
final class PeekCheck {
    nonisolated static let mode = "peek"
    nonisolated static let reduceMotionArgument = "--ararat-peek-reduce-motion"
    private static let webAreaRole = NSAccessibility.Role(rawValue: "AXWebArea")

    nonisolated static func isFocused(_ arguments: [String]) -> Bool {
        !arguments.contains("--") && arguments.filter {
            $0.hasPrefix("--ararat-check=") || $0.hasPrefix("--ararat-screen=") || $0.hasPrefix("--ararat-measure=")
        } == ["--ararat-check=\(mode)"]
    }

    private struct CheckError: Error {
        let description: String
    }

    private let host: any ARWindowHostAPI
    private weak var root: Runtime?
    private var fixture: PromptFixtureServer?
    private var preferenceReads: [String: [String: Bool]] = [:]
    private var settingsTrace: [[String: Any]] = []
    private var pointerTraces: [[String: Any]] = []
    private var keyTraces: [[String: Any]] = []
    private var timeouts: [[String: Any]] = []
    private var focusWaits: [[String: Any]] = []
    private var focusAtTimeout: [String: Any]?
    private var routeTraces: [[String: Any]] = []
    private var printTrace: [String: Any] = [:]
    private var popupTraces: [[String: Any]] = []
    private var resizeTrace: [String: Any]?
    private var inputRouterWaits: [[String: Any]] = []
    private var mouseDownTraces: [[String: Any]] = []
    private var fullscreenTransitionTarget: Bool?
    private var keyWindowTimedOut = false

    private init(host: any ARWindowHostAPI) {
        self.host = host
    }

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI, expectedReduceMotion: Bool?) async {
        await PeekCheck(host: host).run(runtime, expectedReduceMotion: expectedReduceMotion)
    }

    private func run(_ runtime: Runtime, expectedReduceMotion: Bool?) async {
        let window = host.window()
        root = runtime
        if expectedReduceMotion == true { runtime.peek.useReducedOpeningMotionForCheck() }
        runtime.adapter?.onCheckPeekPreferenceRead = { [weak self] item, key, enabled in
            if let item { self?.preferenceReads[item, default: [:]][key] = enabled }
        }
        defer { runtime.adapter?.onCheckPeekPreferenceRead = nil }
        let fullscreenObservers = [(NSWindow.didEnterFullScreenNotification, true), (NSWindow.didExitFullScreenNotification, false)]
            .map { notification, fullscreen in
                NotificationCenter.default.addObserver(forName: notification, object: window, queue: .main) { [weak self] _ in
                    MainActor.assumeIsolated {
                        if self?.fullscreenTransitionTarget == fullscreen { self?.fullscreenTransitionTarget = nil }
                    }
                }
            }
        defer { fullscreenObservers.forEach(NotificationCenter.default.removeObserver) }
        var conditions: [String: Bool] = [:]
        var errorMessage: String?
        var overlayError: String?
        var overlayFocusAtTimeout: [String: Any]?
        var presentationError: String?
        var inactivePinnedSplitClick: String?
        defer {
            var values: [String: Any] = [
                "conditions": conditions, "error": errorMessage as Any? ?? NSNull(),
                "inactive_pinned_split_click": inactivePinnedSplitClick as Any? ?? NSNull(),
                "focus_waits": focusWaits, "focus_at_timeout": focusAtTimeout as Any? ?? NSNull(),
                "blank_routes": routeTraces.filter { ["blank", "shift-blank"].contains($0["case"] as? String ?? "") },
                "same_site_route": routeTraces.first { $0["case"] as? String == "same" } as Any? ?? NSNull(),
                "meeting_routes": routeTraces.filter { $0["case"] as? String == "meeting" },
                "redirect_route": routeTraces.first { $0["case"] as? String == "redirect" } as Any? ?? NSNull(),
                "download_route": routeTraces.first { $0["case"] as? String == "download" } as Any? ?? NSNull(),
                "fixture_requests": fixture?.peekRouteRequests() ?? [],
                "route_traces": routeTraces, "key_traces": keyTraces, "pointer_traces": pointerTraces,
                "settings_trace": settingsTrace, "menu_trace": runtime.linkMenuReadout, "timeouts": timeouts,
                "print_trace": printTrace,
                "popup_traces": popupTraces,
                "resize_trace": resizeTrace as Any? ?? NSNull(),
                "mouse_down_traces": mouseDownTraces, "input_router_waits": inputRouterWaits,
                "overlay_error": overlayError as Any? ?? NSNull(),
                "overlay_focus_at_timeout": overlayFocusAtTimeout as Any? ?? NSNull(),
                "presentation_error": presentationError as Any? ?? NSNull(),
            ]
            if let expectedReduceMotion {
                values["reduce_motion_source"] = expectedReduceMotion ? "override" : "system"
            }
            runtime.finishBrowserCheck(ok: errorMessage == nil && !conditions.values.contains(false), values: values,
                                       keyWindowTimedOut: keyWindowTimedOut)
        }
        do {
            let defaults = UserDefaults.standard
            let preferences = [PeekLinkPreferences.automatic, PeekLinkPreferences.shiftClick]
            let saved = preferences.map { defaults.object(forKey: $0) }
            defer {
                for (key, value) in zip(preferences, saved) { defaults.set(value, forKey: key) }
                settingsTrace.append(["step": "restore original defaults", "settings": settings])
            }
            let fixture = try PromptFixtureServer()
            self.fixture = fixture
            defer { fixture.stop() }
            let port = try await withCheckedThrowingContinuation { continuation in
                fixture.start { continuation.resume(with: $0) }
            }
            if runtime.browserCheckMode == "copy-menu" {
                try await checkCopyMenu(runtime, url: "http://127.0.0.1:\(port)/copy-menu", conditions: &conditions)
                return
            }
            let base = "http://127.0.0.1:\(port)/peek/"
            let remote = "http://localhost:\(port)/peek/"
            let sourceURL = base + "source"
            let otherURL = "about:blank?peek-switch"
            let source = try await create(sourceURL, in: runtime)
            let other = try await create(otherURL, in: runtime)
            let initialRows = Set((host.tabs() as? [any ARTabAPI] ?? []).map(\.liveId))

            let sourceTab = try await select(source, url: sourceURL, in: runtime)
            try await setPreferences(true, for: sourceTab, pinned: false)
            try await focusSourceInput(sourceTab, milestone: "source input")
            try await pageClick(sourceTab, y: 70, source: sourceURL, target: "shift", flags: .shift,
                                href: base + "shift", trace: "initial Shift-click")
            try await wait("Shift-click preview loaded") {
                runtime.peek.checkPresented?.url == base + "shift" &&
                    runtime.peek.checkPresented?.title == "peek-preview::0:visible::0" &&
                    runtime.peek.checkPresented?.readyForFocus == true
            }
            if let expectedReduceMotion {
                let condition = expectedReduceMotion ? "reduce_motion_skips_open_animation" : "normal_motion_installs_open_animation"
                conditions[condition] = runtime.peek.checkOpeningAnimation == !expectedReduceMotion
                return
            }
            guard let live = runtime.peek.checkPresented?.liveId else { throw CheckError(description: "Missing Peek page") }
            conditions["shift_click"] = sourceTab.url == sourceURL &&
                Set((host.tabs() as? [any ARTabAPI] ?? []).map(\.liveId)).isSubset(of: initialRows.union([sourceTab.liveId]))
            try await pageClick(runtime.peek.checkPresented, y: 25, source: base + "shift", target: "value", trace: "initial Peek input")
            try await wait("Peek input received mouse-down") {
                runtime.peek.checkPresented?.title == "peek-preview::0:visible:input#value:1"
            }
            conditions["peek_input_mouse_down"] = true
            let formOffset = fixture.peekRouteRequests().count
            try key("k", code: 40, in: host.window(), trace: "type into Peek form")
            try await confirmInput(since: formOffset, source: base + "shift", target: "value", event: "keydown", step: "type into Peek form")
            let formAndScroll = "peek-preview:k:420:visible:input#value"
            try await wait("preview form and scroll") { runtime.peek.checkPresented?.title == formAndScroll + ":1" }

            _ = try await select(other, url: otherURL, in: runtime)
            try await wait("hidden preview") { runtime.peek.checkPresented == nil }
            conditions["hidden"] = true
            _ = try await select(source, url: sourceURL, in: runtime)
            try await wait("same preview after switch") {
                runtime.peek.checkPresented?.liveId == live && runtime.peek.checkPresented?.title == formAndScroll + ":1"
            }
            conditions["retained_form_and_scroll"] = true
            try await waitForFocus("retained Peek focused before click", tab: { sourceTab }) {
                guard let view = runtime.peek.checkPresented?.view,
                      let responder = window.firstResponder as? NSView else { return false }
                return responder === view || responder.isDescendant(of: view)
            }
            try await pageClick(runtime.peek.checkPresented, y: 25, source: base + "shift", target: "value", trace: "retained Peek input")
            try await wait("retained Peek input received mouse-down") { runtime.peek.checkPresented?.title == formAndScroll + ":2" }
            conditions["retained_peek_input_mouse_down"] = true
            try await wait("unpromoted regular history") {
                await host.queryHistory("peek").contains { $0["url"] as? String == base + "shift" }
            }
            conditions["regular_history_before_promotion"] = true

            try await clickOpenAsTab(in: runtime)
            try await wait("promotion at the top of Today") {
                guard let space = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId }),
                      let first = space.today.first, first.url == base + "shift", host.activeItemId() == first.id,
                      space.today.filter({ $0.url == first.url }).count == 1 else { return false }
                let matches = tabs(host).filter { $0.itemId == first.id || $0.liveId == live }
                guard matches.count == 1, let promoted = matches.first, promoted.itemId == first.id else { return false }
                return promoted.liveId == live && promoted.url == base + "shift" && !promoted.isLoading &&
                    promoted.title == formAndScroll + ":2" && host.checkPagePresentation(live)["presented"] as? Bool == true &&
                    runtime.peek.checkPresented == nil && space.today.contains { $0.id == source }
            }
            conditions["open_as_tab_same_page"] = true
            guard let promoted = tabs(host).first(where: { $0.liveId == live }) else {
                throw CheckError(description: "Missing promoted Peek tab")
            }
            try await pageClick(promoted, y: 25, source: promoted.url, target: "value", trace: "promoted Peek input")
            try await wait("promoted Peek input received mouse-down") { promoted.title == formAndScroll + ":3" }
            conditions["promoted_tab_receives_mouse_down"] = true

            try await pinSource(source, in: runtime)
            let pinnedTab = try await select(source, url: sourceURL, in: runtime)
            try await confirmPreferences(true, for: pinnedTab, pinned: true)
            try await focusSourceInput(pinnedTab, milestone: "pinned source input")
            try await pageClick(pinnedTab, y: 110, source: sourceURL, target: "auto", href: remote + "automatic", trace: "pinned automatic link")
            try await waitForFocus("automatic Peek takes source focus", tab: { pinnedTab }) {
                runtime.peek.checkPresented?.url == remote + "automatic" &&
                    Self.fixtureFocus(pinnedTab.title).documentHasFocus == false
            }
            conditions["cross_site_from_pin"] = true
            try key("\u{1b}", code: 53, in: host.window(), trace: "dismiss pinned Peek")
            try await waitForFocus("Esc restores source focus", tab: { pinnedTab }) {
                runtime.peek.checkPresented == nil && host.activeItemId() == source &&
                    pinnedTab.url == sourceURL && Self.fixtureControlHasFocus(pinnedTab)
            }
            conditions["escape_and_focus"] = true

            try await pageClick(pinnedTab, y: 110, source: sourceURL, target: "auto", href: remote + "automatic", trace: "pinned automatic link")
            try await wait("reopen from pinned source") { runtime.peek.checkPresented?.url == remote + "automatic" && runtime.peek.checkPresented?.title.hasPrefix("peek-preview:") == true }
            weak let retained = runtime.peek.checkPresented as AnyObject?
            _ = try await select(other, url: otherURL, in: runtime)
            try await wait("parked preview before source archive") { runtime.peek.checkPresented == nil && retained != nil }
            runtime.adapter?.close(id: source, archive: true)
            try await wait("hidden preview released on archive") {
                retained == nil && runtime.snapshot.archive.contains { $0.url == sourceURL }
            }
            conditions["source_archive_releases_preview"] = true

            do {
                try await checkOverlay(runtime, base: base, conditions: &conditions)
            } catch {
                overlayError = String(describing: error)
                overlayFocusAtTimeout = focusAtTimeout
                focusAtTimeout = nil
                conditions["overlay_checks_completed"] = false
                runtime.commandPresenter?.close()
                runtime.peek.clear()
            }
            var split: (source: any ARTabAPI, sibling: String)?
            do {
                split = try await checkHandoffAndPresentation(runtime, base: base, conditions: &conditions)
            } catch {
                presentationError = String(describing: error)
                conditions["presentation_checks_completed"] = false
                runtime.peek.clear()
                try await wait("fullscreen transition settled after failed presentation") { fullscreenTransitionTarget == nil }
                try await setFullscreen(false, in: window)
            }
            try await checkRoutes(runtime, fixtureServer: fixture, base: base, remote: remote, conditions: &conditions)

            let existingChildren = Set(runtime.children.map(\.windowID))
            func newPrivateChild() -> Runtime? {
                runtime.children.first {
                    !existingChildren.contains($0.windowID) && $0.isPrivateWindow && $0.hasUsableHost &&
                        $0.host?.isPrivateWindow() == true
                }
            }
            try await waitForFocus("workspace key before new private window", tab: { nil }) { NSApp.isActive }
            try key("n", code: 45, flags: [.command, .shift], charactersIgnoringModifiers: "N", in: window, trace: "open private window")
            try await wait("private workspace window") { newPrivateChild() != nil }
            guard let child = newPrivateChild(),
                  let privateHost = child.host else { throw CheckError(description: "Missing private host") }
            let privateWindow = privateHost.window()
            try await waitForFocus("new private workspace is key", window: { privateWindow }, tab: { nil })
            conditions["new_private_workspace_is_key"] = true
            try await wait("private workspace adopted its initial tab") {
                guard let item = privateHost.activeItemId(), child.snapshot.selectedId == item else { return false }
                return tabs(privateHost).contains { $0.itemId == item && !$0.isLoading }
            }
            let privateURL = sourceURL + "?private=1"
            let privateItem = try await create(privateURL, in: child)
            let privateTab = try await select(privateItem, url: privateURL, in: child)
            let privateFocus = { self.focusSnapshot(window: privateWindow, tab: privateTab) }
            try await waitForFocus("private fixture rendered in key window", window: { privateWindow }, tab: { privateTab }) {
                Self.fixtureFocus(privateTab.title).documentHasFocus != nil
            }
            try await pageClick(privateTab, y: 70, source: privateURL, target: "shift", flags: .shift, href: base + "private", trace: "private Shift-click")
            try await wait("private Peek load", onTimeout: privateFocus) {
                child.peek.checkPresented?.url == base + "private" &&
                    child.peek.checkPresented?.title.hasPrefix("peek-preview:") == true
            }
            let privateHistory = await privateHost.queryHistory("peek")
            let regularHistory = await host.queryHistory("peek")
            conditions["private_peek_has_no_history"] = privateHistory.isEmpty &&
                !regularHistory.contains { $0["url"] as? String == base + "private" }
            try key("\u{1b}", code: 53, in: privateWindow, trace: "dismiss private Peek")
            try await wait("private Peek dismissed", onTimeout: privateFocus) { child.peek.checkPresented == nil }

            if let split {
                inactivePinnedSplitClick = await observeInactivePinnedSplitClick(
                    runtime, tab: split.source, sibling: split.sibling, destination: remote + "automatic"
                )
            }
        } catch {
            errorMessage = String(describing: error)
        }
    }

    private func checkPeekAccessibility(in window: NSWindow, pages expected: [String]?, presented: Bool, docked: Bool) async throws {
        func value(_ element: AXUIElement, _ attribute: String) -> CFTypeRef? {
            var value: CFTypeRef?
            return AXUIElementCopyAttributeValue(element, attribute as CFString, &value) == .success ? value : nil
        }
        let peekButtons: Set = ["Back", "Forward", "Close Peek", "Open as Tab"]
        let workspaceButtons: Set = ["Go Back", "Go Forward", "More", "Library"]
        var buttons = Set<String>()
        var pages = [String]()
        try await wait("window accessibility tree with \(presented ? "Peek" : "no Peek")", onTimeout: {
            self.focusSnapshot(window: window, tab: nil).merging(
                ["accessibility_pages": pages, "accessibility_buttons": buttons.sorted()]) { _, new in new }
        }) {
            buttons = []
            pages = []
            let app = AXUIElementCreateApplication(getpid())
            guard value(app, kAXRoleAttribute) != nil, let focused = value(app, kAXFocusedWindowAttribute) else { return false }
            var pending = [focused as! AXUIElement]
            while let element = pending.popLast() {
                let role = value(element, kAXRoleAttribute) as? String
                if role == Self.webAreaRole.rawValue {
                    pages.append((value(element, kAXURLAttribute) as? URL)?.absoluteString ?? "")
                    continue
                }
                if role == kAXButtonRole {
                    buttons.formUnion([kAXDescriptionAttribute, kAXTitleAttribute].compactMap { value(element, $0) as? String })
                }
                pending += value(element, kAXChildrenAttribute) as? [AXUIElement] ?? []
            }
            return (expected == nil || pages == expected) && (!docked || buttons.isSuperset(of: workspaceButtons)) &&
                (presented ? buttons.isSuperset(of: peekButtons) : buttons.isDisjoint(with: peekButtons))
        }
    }

    private func checkOverlay(_ runtime: Runtime, base: String, conditions: inout [String: Bool]) async throws {
        let window = host.window()
        guard let container = runtime.container, let sidebar = runtime.sidebar else {
            throw CheckError(description: "Missing workspace views")
        }
        let sourceURL = base + "route?case=layers"
        let source = try await create(sourceURL, in: runtime)
        let tab = try await select(source, url: sourceURL, in: runtime)
        try await waitForFocus("overlay source fixture rendered", tab: { tab }) { tab.title.hasPrefix("peek-link:") }
        try await pageClick(tab, y: 70, source: sourceURL, target: "link", flags: .shift, href: base + "layers", trace: "open layers")
        try await wait("overlay preview drawn") {
            runtime.peek.checkPresented?.title == "peek-layers:ready" && runtime.peek.checkPresented?.readyForFocus == true
        }
        guard let preview = runtime.peek.checkPresented, let view = preview.view else {
            throw CheckError(description: "Missing overlay preview")
        }
        let overlay = runtime.peek.checkOverlay
        func hits(_ target: NSView, at point: NSPoint) -> Bool {
            guard let hit = nativeHit(at: point, in: window) else { return false }
            return hit === target || hit.isDescendant(of: target)
        }
        func pageBounds() -> NSRect { container.pageCard.convert(container.pageCard.bounds, to: nil) }
        let savedFrame = window.frame
        func resizeState() -> (windowChanged: Bool, aligned: Bool, hitPreview: Bool) {
            (window.frame.size != savedFrame.size, overlay.convert(overlay.bounds, to: nil) == pageBounds(),
             hits(view, at: pagePoint(view, y: 25)))
        }
        func resizeSnapshot() -> [String: Any] {
            let state = resizeState()
            let point = pagePoint(view, y: 25)
            return [
                "window_size_changed": state.windowChanged, "peek_matches_page": state.aligned, "hit_preview": state.hitPreview,
                "window_frame": runtime.rectFields(window.frame), "root_bounds": runtime.rectFields(window.contentView?.bounds ?? .zero),
                "page_frame": runtime.rectFields(pageBounds()),
                "veil_frame": runtime.rectFields(overlay.convert(overlay.bounds, to: nil)),
                "preview_frame": runtime.rectFields(view.convert(view.bounds, to: nil)),
                "click_point": ["x": point.x, "y": point.y], "hit_chain": hitChain(from: nativeHit(at: point, in: window)),
            ]
        }
        let beforeResize = resizeSnapshot()
        let titlePrefix = "peek-layers:"
        func clickResizeProbe(_ stage: String) async throws -> String {
            let previousTitle = preview.title
            try await pageClick(preview, y: 25, source: preview.url, target: "resize", trace: stage)
            try await wait("\(stage) received a new DOM mouse-down") {
                runtime.peek.checkPresented?.liveId == preview.liveId &&
                    preview.title != previousTitle && preview.title.hasPrefix(titlePrefix)
            }
            return preview.title.dropFirst(titlePrefix.count).split(separator: ":").first.map(String.init) ?? ""
        }
        var beforeTarget: String?
        var beforeFocusAtTimeout: [String: Any]?
        do {
            beforeTarget = try await clickResizeProbe("Peek before resize")
        } catch is CheckError {
            beforeFocusAtTimeout = focusAtTimeout
            focusAtTimeout = nil
        }
        let minimum = window.frameRect(forContentRect: NSRect(origin: .zero, size: window.contentMinSize)).size
        var target = savedFrame.insetBy(dx: 24, dy: 20)
        target.size = NSSize(width: max(target.width, minimum.width), height: max(target.height, minimum.height))
        window.setFrame(target, display: true)
        defer { window.setFrame(savedFrame, display: true) }
        do {
            var nativeHitBeforeClick: Bool?
            var afterTarget: String?
            defer {
                resizeTrace = ["before": beforeResize, "requested_window_frame": runtime.rectFields(target),
                               "after": resizeSnapshot(), "hit_preview_before_click": nativeHitBeforeClick as Any? ?? NSNull(),
                               "mouse_down_target_before_resize": beforeTarget as Any? ?? NSNull(),
                               "focus_at_timeout_before_resize": beforeFocusAtTimeout as Any? ?? NSNull(),
                               "mouse_down_target": afterTarget as Any? ?? NSNull()]
            }
            try await wait("resized Peek aligned to page") {
                let state = resizeState()
                return state.windowChanged && state.aligned
            }
            nativeHitBeforeClick = resizeState().hitPreview
            afterTarget = try await clickResizeProbe("Peek after resize")
            guard beforeTarget == "button#resize", afterTarget == "button#resize" else {
                throw CheckError(description: "The resize probe did not receive both clicks")
            }
        }
        conditions["peek_resize"] = true

        let previousPointer = NSEvent.mouseLocation
        let wasDocked = container.sidebarState == "docked"
        defer {
            if let screenTop = NSScreen.screens.first?.frame.maxY {
                CGWarpMouseCursorPosition(CGPoint(x: previousPointer.x, y: screenTop - previousPointer.y))
            }
            if (container.sidebarState == "docked") != wasDocked { container.toggleSidebar() }
        }
        if wasDocked {
            try key("s", code: 1, flags: .command, in: window, trace: "undock sidebar")
            try await wait("sidebar undocked") { container.sidebarState != "docked" && !container.sidebarAnimating }
        }
        let edge = NSPoint(x: window.frame.minX + 2, y: window.frame.midY)
        try postPointer(at: edge, in: window, types: [.mouseMoved], step: "reveal floating sidebar")
        try await wait("floating sidebar above Peek") {
            guard container.sidebarState == "floating", !container.sidebarAnimating else { return false }
            let overlap = sidebar.convert(sidebar.bounds, to: nil).intersection(pageBounds())
            return !overlap.isEmpty && hits(sidebar, at: NSPoint(x: overlap.midX, y: overlap.midY))
        }
        conditions["floating_sidebar_above_peek"] = true
        try key("s", code: 1, flags: .command, in: window, trace: "dock sidebar")
        try await wait("sidebar docked again") { container.sidebarState == "docked" && !container.sidebarAnimating }
        try await checkPeekAccessibility(in: window, pages: [preview.url], presented: true, docked: true)
        conditions["peek_accessibility"] = true

        try key("l", code: 37, flags: .command, in: window, trace: "open command bar")
        func abovePeek(_ child: NSWindow) -> Bool {
            guard child.isVisible, child.isKeyWindow, child.parent === window || child.sheetParent === window,
                  child.frame.intersects(window.convertToScreen(overlay.convert(overlay.bounds, to: nil))) else { return false }
            var sawChild = false
            var childAboveParent = false
            NSApp.enumerateWindows(options: .orderedFrontToBack) { candidate, stop in
                if candidate === child { sawChild = true }
                if candidate === window {
                    childAboveParent = sawChild
                    stop.pointee = true
                }
            }
            return childAboveParent
        }
        try await wait("command bar above Peek") {
            runtime.commandPresenter.map { abovePeek($0.panel) && $0.view.field.currentEditor() != nil } ?? false
        }
        conditions["command_bar_above_peek"] = true
        guard let panel = runtime.commandPresenter?.panel else { throw CheckError(description: "Missing command panel") }
        try key("\u{1b}", code: 53, in: panel, trace: "close command bar")
        try await waitForFocus("workspace key after command bar", tab: { tab }) { runtime.commandPresenter == nil && !panel.isVisible }

        let find = container.findBar
        guard let sourceView = tab.view else { throw CheckError(description: "Missing overlay source view") }
        let findTargets = [("peek", view, "Resize probe", preview.focus),
                           ("source", sourceView, "Test link", tab.focus)]
        for (target, targetView, query, focus) in findTargets {
            focus()
            try await waitForFocus("\(target) focused with Peek open", tab: { tab }) {
                guard let responder = window.firstResponder as? NSView else { return false }
                return runtime.peek.checkPresented?.liveId == preview.liveId &&
                    (responder === targetView || responder.isDescendant(of: targetView))
            }
            try key("f", code: 3, flags: .command, in: window, trace: "Find in \(target)")
            try await wait("Find field above Peek with \(target) focused") {
                guard !find.isHidden, find.hasFocus else { return false }
                let frame = find.field.convert(find.field.bounds, to: nil)
                let point = NSPoint(x: frame.midX, y: frame.midY)
                return pageBounds().contains(point) && hits(find, at: point)
            }
            guard let editor = find.field.currentEditor() as? NSTextView else {
                throw CheckError(description: "Missing Find editor")
            }
            try key("a", code: 0, flags: .command, in: window, trace: "select \(target) Find query")
            try await wait("Find query selected") {
                find.hasFocus && editor.selectedRange() == NSRange(location: 0, length: (editor.string as NSString).length)
            }
            guard CheckWindowWait.canPostHID(), let events = SettingsATCInput.events(code: 0, text: query) else {
                throw CheckError(description: "Could not type the Find query")
            }
            keyTraces.append(["step": "type \(target) Find query", "characters": query, "key_code": 0, "modifiers": 0,
                              "window": window.windowNumber, "target": NSStringFromClass(type(of: editor)), "delivery": "HID"])
            for event in events { CheckWindowWait.postHID(event) }
            try await wait("Find matches the \(target) page") {
                find.hasFocus && find.finalUpdate && find.matches == 1 && find.field.stringValue == query &&
                    runtime.peek.checkPresented?.liveId == preview.liveId
            }
            conditions["find_targets_" + target] = true
            try key("\u{1b}", code: 53, in: window, trace: "close \(target) Find field")
            try await wait("Find closed with Peek still open") { find.isHidden && runtime.peek.checkPresented?.liveId == preview.liveId }
        }
        conditions["find_above_peek"] = true

        try await waitForFocus("workspace key for veil click", tab: { tab }) {
            Self.fixtureFocus(tab.title).mouseDownTarget == "a#link"
        }
        let veil = NSPoint(x: pageBounds().maxX - 4, y: pageBounds().midY)
        guard nativeHit(at: veil, in: window) === overlay else { throw CheckError(description: "Veil click was not owned by Peek") }
        try click(veil, in: window, trace: "veil", expectedView: overlay)
        try await waitForFocus("veil click dismissed Peek without reaching source", tab: { tab }) {
            runtime.peek.checkPresented == nil && host.activeItemId() == source && tab.url == sourceURL &&
                Self.fixtureFocus(tab.title).documentHasFocus == true && Self.fixtureFocus(tab.title).mouseDownTarget == "a#link"
        }
        conditions["veil_consumes_click"] = true
        let c2 = CommandLine.arguments.contains("--ararat-compositor=c2")
        try await checkPeekAccessibility(in: window, pages: c2 ? nil : [sourceURL], presented: false, docked: true)
        conditions["peek_accessibility_dismissed"] = true
    }

    private func checkRoutes(_ runtime: Runtime, fixtureServer: PromptFixtureServer, base: String, remote: String,
                             conditions: inout [String: Bool]) async throws {
        let window = host.window()
        func fixture(_ name: String, pin: Bool = true) async throws -> any ARTabAPI {
            let url = base + "route?case=" + name
            let id = try await create(url, in: runtime)
            if pin { try await pinSource(id, in: runtime) }
            let tab = try await select(id, url: url, in: runtime)
            try await waitForFocus("fixture \(name) rendered", tab: { tab }) {
                tab.url == url && Self.routeRendered(tab.title)
            }
            return tab
        }
        func open(_ url: String, from tab: any ARTabAPI, flags: NSEvent.ModifierFlags = []) async throws {
            let count = tabs(host).count
            let source = tab.url
            try await traceClick(URLComponents(string: source)?.queryItems?.first { $0.name == "case" }?.value ?? source,
                                 from: tab, to: url, flags: flags, milestone: "Peek \(url)") {
                runtime.peek.checkPresented?.url == url && runtime.peek.checkPresented?.readyForFocus == true
            }
            guard host.activeItemId() == tab.itemId, tab.url == source, tabs(host).count == count else {
                throw CheckError(description: "Peek changed the source or strip for \(url)")
            }
        }
        func dismiss() async throws {
            try await wait("route Peek ready for Escape") {
                window.isKeyWindow && runtime.peek.checkPresented.map { !$0.hasModalDialog && !$0.title.isEmpty } == true
            }
            try key("\u{1b}", code: 53, in: window, trace: "dismiss \(runtime.peek.checkPresented?.url ?? "")")
            try await wait("dismiss after route") { runtime.peek.checkPresented == nil }
        }
        func traceClick(_ name: String, from tab: any ARTabAPI, to destination: String, flags: NSEvent.ModifierFlags = [],
                        milestone: String, afterReady: () throws -> Void = {}, until ready: () -> Bool) async throws {
            let shifted = flags.contains(.shift)
            let tracksPeek = name == "redirect" || name == "download"
            let step = name == "meeting" ? (shifted ? "Meet Shift-click" : "Meet click") : name
            let existing = Set(tabs(host).map(\.liveId))
            let childIDs = Set(runtime.children.map(\.windowID))
            let requestCount = fixtureServer.peekRouteRequests().count
            let sourceURL = tab.url
            var beforeClick = focusSnapshot(window: window, tab: tab)
            var clickPoint: NSPoint?
            var clickHit: [String] = []
            var peekStates: [[String: AnyHashable]] = []
            func recordPeekState() {
                let preview = runtime.peek.checkPresented
                var state: [String: AnyHashable] = ["presented": preview != nil, "hint": runtime.peek.checkShowsHint]
                if name == "download" { state["attachment_held"] = fixtureServer.hasPendingPeekDownload }
                if let preview {
                    state["live"] = preview.liveId
                    state["url"] = preview.url
                    state["title"] = preview.title
                    state["painted"] = preview.readyForFocus
                }
                if peekStates.last != state { peekStates.append(state) }
            }
            func snapshot() -> [String: Any] {
                let strip = tabs(host)
                let active = strip.first { $0.itemId != nil && $0.itemId == host.activeItemId() }
                func row(_ tab: (any ARTabAPI)?) -> [String: Any]? {
                    tab.map { ["item": $0.itemId as Any? ?? NSNull(), "live": $0.liveId, "url": $0.url,
                               "title": $0.title, "loading": $0.isLoading] }
                }
                let preview = runtime.peek.checkPresented.map {
                    ["live": $0.liveId, "url": $0.url, "title": $0.title, "painted": $0.readyForFocus] as [String: Any]
                }
                var result = focusSnapshot(window: window, tab: tab)
                result["case"] = name
                result["shift_click"] = shifted
                result["destination"] = destination
                result["settings"] = settings
                result["engine_read"] = preferenceReads[tab.itemId ?? ""]
                result["before_click"] = beforeClick
                result["original"] = row(tab) as Any? ?? NSNull()
                result["active_item"] = host.activeItemId() as Any? ?? NSNull()
                result["active"] = row(active) as Any? ?? NSNull()
                result["new_tabs"] = strip.filter { !existing.contains($0.liveId) }.compactMap { row($0) }
                result["new_windows"] = runtime.children.filter { !childIDs.contains($0.windowID) }.flatMap { child in
                    child.host.map { tabs($0).compactMap { row($0) } } ?? []
                }
                result["peek"] = preview as Any? ?? NSNull()
                result["click_point"] = clickPoint.map { ["x": $0.x, "y": $0.y] } as Any? ?? NSNull()
                result["click_hit"] = clickHit
                result["fixture_requests"] = Array(fixtureServer.peekRouteRequests().dropFirst(requestCount))
                if tracksPeek {
                    recordPeekState()
                    result["peek_states"] = peekStates
                    result["source_presentation"] = host.checkPagePresentation(tab.liveId)
                }
                return result
            }
            defer { routeTraces.append(snapshot()) }
            try await waitForFocus("\(name) fixture rendered", tab: { tab }) { Self.routeRendered(tab.title) }
            try await waitForHit(tab, y: 70, step: step)
            beforeClick = focusSnapshot(window: window, tab: tab)
            beforeClick["title"] = tab.title
            if tracksPeek {
                beforeClick["source_presentation"] = host.checkPagePresentation(tab.liveId)
                recordPeekState()
            }
            if let point = tab.view.map({ pagePoint($0, y: 70) }) {
                clickPoint = point
                clickHit = hitChain(from: nativeHit(at: point, in: window))
            }
            try click(tab, y: 70, flags: flags, trace: step)
            try await wait(milestone, onTimeout: snapshot) {
                if tracksPeek { recordPeekState() }
                return ready()
            }
            if tracksPeek { recordPeekState() }
            try afterReady()
            let target = name == "synthetic" ? "trigger" : "link"
            let href = name == "redirect" ? remote + "redirect" : (name == "synthetic" ? "" : destination)
            try await confirmInput(since: requestCount, source: sourceURL, target: target, flags: flags, href: href, step: step)
            if name != "meeting" {
                try await wait("\(step) fixture destination received GET", onTimeout: snapshot) {
                    fixtureServer.receivedPeekGET(destination, since: requestCount)
                }
            }
        }

        func foreground(_ url: String, from tab: any ARTabAPI, flags: NSEvent.ModifierFlags) async throws {
            let original = tab.url
            let existing = Set(tabs(host).map(\.liveId))
            let step = flags.contains(.shift) ? "Meet Shift-click" : "Meet click"
            try await traceClick("meeting", from: tab, to: url, flags: flags, milestone: "\(step) opens a foreground tab") {
                tabs(host).contains { !existing.contains($0.liveId) && $0.url == url &&
                    $0.itemId != nil && host.activeItemId() == $0.itemId }
            }
            guard runtime.peek.checkPresented == nil, tab.url == original else {
                throw CheckError(description: "\(step) changed its source or left a Peek")
            }
        }

        let blankCases: [(String, NSEvent.ModifierFlags)] = [("blank", []), ("shift-blank", .shift)]
        for (name, flags) in blankCases {
            let tab = try await fixture(name)
            let destination = (flags.contains(.shift) ? base : remote) + name
            let existing = Set(tabs(host).map(\.liveId))
            try await traceClick(name, from: tab, to: destination, flags: flags, milestone: "Peek \(destination)") {
                runtime.peek.checkPresented?.url == destination && runtime.peek.checkPresented?.readyForFocus == true
            }
            guard host.activeItemId() == tab.itemId, tab.url == base + "route?case=" + name,
                  Set(tabs(host).map(\.liveId)) == existing else {
                throw CheckError(description: "Peek changed the source or strip for \(destination)")
            }
            conditions[name] = true
            try await dismiss()
        }

        let keyboard = try await fixture("keyboard")
        try await waitForFocus("keyboard fixture rendered", tab: { keyboard }) {
            Self.fixtureFocus(keyboard.title).documentHasFocus != nil
        }
        try await pageClick(keyboard, y: 25, source: keyboard.url, target: "trigger", trace: "focus keyboard link")
        try await waitForFocus("link has keyboard focus", tab: { keyboard }) { Self.fixtureControlHasFocus(keyboard) }
        let keyboardOffset = fixtureServer.peekRouteRequests().count
        try key("\r", code: 36, in: window, trace: "activate focused link")
        try await confirmInput(since: keyboardOffset, source: keyboard.url, target: "link", event: "keydown",
                               href: remote + "keyboard", step: "Enter on link")
        try await wait("keyboard Peek") { runtime.peek.checkPresented?.url == remote + "keyboard" }
        conditions["enter_on_focused_link"] = keyboard.url == base + "route?case=keyboard" && host.activeItemId() == keyboard.itemId
        try await dismiss()

        let meeting = try await fixture("meeting")
        let meetingURL = "https://meet.google.com/abc-defg-hij"
        guard let meetingItem = meeting.itemId else { throw CheckError(description: "Missing meeting source item") }
        try await foreground(meetingURL, from: meeting, flags: [])
        _ = try await select(meetingItem, url: meeting.url, in: runtime)
        try await foreground(meetingURL, from: meeting, flags: .shift)
        conditions["meeting_foreground_tabs"] = true

        for name in ["same", "today", "synthetic"] {
            let tab = try await fixture(name, pin: name != "today")
            let count = tabs(host).count
            let expected = (name == "same" ? base : remote) + name
            let milestone = "ordinary navigation for \(name)"
            try await traceClick(name, from: tab, to: expected, milestone: milestone) { !tab.isLoading && tab.url == expected }
            conditions[name + "_stays_in_source"] = runtime.peek.checkPresented == nil &&
                tabs(host).count == count && host.activeItemId() == tab.itemId
        }
        let command = try await fixture("command")
        let existing = Set(tabs(host).map(\.liveId))
        try await traceClick("command", from: command, to: remote + "command", flags: .command, milestone: "Command-click background tab") {
            tabs(host).contains { !existing.contains($0.liveId) && $0.url == remote + "command" && $0.itemId != nil }
        }
        conditions["command_click_background"] = runtime.peek.checkPresented == nil &&
            host.activeItemId() == command.itemId && command.url == base + "route?case=command"

        func checkPopup(from source: any ARTabAPI, preview: (any ARPeekAPI)? = nil) async throws {
            let step = preview == nil ? "ordinary tab popup" : "Peek popup"
            func windowTabs() -> [any ARTabAPI] {
                tabs(host) + runtime.children.flatMap { child in child.host.map(tabs) ?? [] }
            }
            let existingTabs = Set(windowTabs().map(\.liveId))
            let existingPopups = Set(runtime.popups.map(ObjectIdentifier.init))
            func newPopups() -> [PopupHost] {
                runtime.popups.filter { !existingPopups.contains(ObjectIdentifier($0)) }
            }
            let requestCount = fixtureServer.peekRouteRequests().count
            func title() -> String { preview?.title ?? source.title }
            let page: any ARCheckPageAPI
            if let preview { page = preview } else { page = source }
            func snapshot() -> [String: Any] {
                func page(_ tab: any ARTabAPI) -> [String: String] { ["url": tab.url, "title": tab.title] }
                let requests = fixtureServer.peekRouteRequests().dropFirst(requestCount).filter { $0.hasPrefix("GET /peek/popup ") }
                var result = focusSnapshot(window: window, tab: source)
                result["case"] = step
                result["source_title"] = title()
                result["click"] = Self.popupClick(title()) as Any? ?? NSNull()
                result["popup_get_requests"] = requests
                result["new_tabs"] = windowTabs().filter { !existingTabs.contains($0.liveId) }.map(page)
                result["new_popups"] = newPopups().map { popup in
                    popup.host.map { tabs($0).map(page) } ?? []
                }
                return result
            }
            defer { popupTraces.append(snapshot()) }
            try await wait("\(step) fixture rendered", onTimeout: snapshot) {
                title() == "peek-popup:ready" && page.view?.window?.isKeyWindow == true &&
                    (preview == nil || !runtime.peek.checkShowsHint)
            }
            try await pageClick(page, y: 70, source: preview?.url ?? source.url, target: "trigger", trace: step)
            let milestone = preview == nil ? "sized window.open popup with opener" : "Peek opens a sized window with its opener"
            do {
                try await wait(milestone, onTimeout: snapshot) {
                    let result = Self.popupClick(title())?["open_return"] as? String
                    return runtime.popups.count == existingPopups.count + 1 &&
                        runtime.popups.last?.host.map { tabs($0).contains { $0.title == "peek-popup:opener" } } == true &&
                        result == "window_proxy"
                }
            } catch let error as CheckError {
                if Self.popupTimeoutIsBlocked(title(), hasNewPopup: !newPopups().isEmpty) {
                    throw CheckError(description: "BLOCKED: no popup after a trusted button#trigger click with user activation")
                }
                throw error
            }
        }

        let popupSource = try await fixture("popup")
        let popupCount = runtime.popups.count
        try await checkPopup(from: popupSource)
        conditions["scripted_popup_with_opener"] = runtime.peek.checkPresented == nil && popupSource.url == base + "route?case=popup"
        runtime.popups.last?.host?.close()
        try await waitForFocus("popup closed and source window key", tab: { popupSource }) {
            runtime.popups.count == popupCount
        }

        let redirect = try await fixture("redirect")
        let redirectSource = redirect.url
        let redirectTabCount = tabs(host).count
        let redirectedURL = base + "redirected"
        try await traceClick("redirect", from: redirect, to: redirectedURL,
                             milestone: "redirect Peek shows \(redirectedURL) and reaches first paint") {
            runtime.peek.checkPresented?.url == redirectedURL && runtime.peek.checkPresented?.readyForFocus == true
        }
        guard host.activeItemId() == redirect.itemId, redirect.url == redirectSource, tabs(host).count == redirectTabCount else {
            throw CheckError(description: "Peek changed the source or strip for \(redirectedURL)")
        }
        conditions["redirect_stays_in_peek"] = true
        try await dismiss()

        let beforeUnload = try await fixture("beforeunload")
        try await open(base + "beforeunload", from: beforeUnload, flags: .shift)
        guard let guarded = runtime.peek.checkPresented else { throw CheckError(description: "Missing beforeunload page") }
        try await wait("beforeunload fixture rendered") { guarded.title == "peek-beforeunload:ready" }
        try await pageClick(guarded, y: 70, source: guarded.url, target: "edit", trace: "arm beforeunload")
        try await wait("beforeunload armed", onTimeout: {
            var state = focusSnapshot(window: window, tab: beforeUnload)
            state["peek_title"] = guarded.title
            return state
        }) { window.isKeyWindow && guarded.title == "peek-beforeunload:armed:button#edit" }
        try await dismiss()
        conditions["beforeunload_dismisses_without_prompt"] = !guarded.hasModalDialog &&
            !guarded.showsOpenAsTabHint && window.attachedSheet == nil && host.activeItemId() == beforeUnload.itemId

        try await open(base + "close", from: fixture("close"), flags: .shift)
        try await wait("window.close button rendered") { runtime.peek.checkPresented?.title == "peek-close:ready" }
        try await pageClick(runtime.peek.checkPresented, y: 70, source: base + "close", target: "close", trace: "window.close")
        try await wait("window.close dismisses Peek") { runtime.peek.checkPresented == nil }
        conditions["window_close_dismisses_peek"] = true

        let download = try await fixture("download")
        guard !host.prepareDownloadsCheckDirectory("standard").isEmpty else {
            throw CheckError(description: "Missing scratch download directory")
        }
        let attachment = base.replacingOccurrences(of: "/peek/", with: "/complete-download?peek=1")
        try await traceClick("download", from: download, to: attachment, flags: .shift,
                             milestone: "pending download in Peek", afterReady: {
            guard fixtureServer.releasePeekDownload() else { throw CheckError(description: "Missing held Peek attachment") }
        }) {
            runtime.peek.checkPresented?.url == attachment && !runtime.peek.checkShowsHint &&
                fixtureServer.hasPendingPeekDownload
        }
        try await wait("download and blank Peek dismissal", onTimeout: {
            let presented = runtime.peek.checkPresented
            return ["attachment": attachment, "download_urls": host.downloads().compactMap { $0["url"] as? String },
                    "peek_live": presented?.liveId as Any? ?? NSNull(), "peek_url": presented?.url as Any? ?? NSNull()]
        }) {
            host.downloads().contains { $0["url"] as? String == attachment } &&
                runtime.peek.checkPresented == nil
        }
        conditions["download_dismisses_blank_peek"] = host.activeItemId() == download.itemId &&
            download.url == base + "route?case=download"

        func requestFixture(_ name: String) async throws -> (any ARTabAPI, any ARPeekAPI) {
            let tab = try await fixture("request-" + name, pin: false)
            try await open(base + "request?case=" + name, from: tab, flags: .shift)
            guard let preview = runtime.peek.checkPresented else {
                throw CheckError(description: "Missing request fixture for \(name)")
            }
            return (tab, preview)
        }

        func openRequest(_ name: String) async throws -> (any ARTabAPI, any ARPeekAPI) {
            let (tab, preview) = try await requestFixture(name)
            try await wait("Fresh Peek request fixture for \(name)") {
                preview.title == "peek-request:ready" && !runtime.peek.checkShowsHint
            }
            let target = name == "file" ? "file" : (["blank", "download"].contains(name) ? "link" : "trigger")
            try await pageClick(preview, y: 70, source: preview.url, target: target, trace: "Peek request \(name)")
            return (tab, preview)
        }

        let requests = [
            ("alert", "dismissed", true), ("confirm", "false", true), ("prompt", "null", true),
            ("file", "cancelled", true), ("picker", "NotAllowedError", true), ("media", "NotAllowedError", true),
            ("location", "denied", true), ("notification", "denied", true),
            ("fullscreen", "refused", false), ("back", "stayed", false),
        ]
        for (name, result, hint) in requests {
            let (tab, preview) = try await openRequest(name)
            try await wait("Peek answers \(name)", onTimeout: {
                ["title": preview.title, "hint": runtime.peek.checkShowsHint, "modal": preview.hasModalDialog]
            }) {
                runtime.peek.checkPresented?.liveId == preview.liveId && preview.url == base + "request?case=" + name &&
                    preview.title == "peek-request:\(name):\(result)" &&
                    runtime.peek.checkShowsHint == hint && !preview.hasModalDialog &&
                    window.attachedSheet == nil && window.isKeyWindow
            }
            conditions["peek_request_" + name] = host.activeItemId() == tab.itemId &&
                !window.styleMask.contains(.fullScreen) && !preview.canGoBack
            try await dismiss()
        }

        let existingWindows = Set(NSApp.windows.map(\.windowNumber))
        let (alertSource, alertPeek) = try await openRequest("source-alert")
        var sourceDialog: NSWindow?
        try await wait("Source alert reachable while Peek is open") {
            guard runtime.peek.checkPresented?.liveId == alertPeek.liveId,
                  host.activeItemId() == alertSource.itemId else { return false }
            sourceDialog = window.childWindows?.first { dialog in
                guard dialog.isVisible, !existingWindows.contains(dialog.windowNumber) else { return false }
                let center = NSPoint(x: dialog.frame.midX, y: dialog.frame.midY)
                return NSWindow.windowNumber(at: center, belowWindowWithWindowNumber: 0) == dialog.windowNumber
            }
            return sourceDialog != nil && alertSource.title != "peek-source-alert:answered"
        }
        guard let sourceDialog else { throw CheckError(description: "Missing source alert window") }
        if !sourceDialog.isKeyWindow {
            let margin = NSPoint(x: sourceDialog.frame.midX, y: sourceDialog.frame.maxY - 8)
            try postPointer(at: margin, in: sourceDialog, types: [.leftMouseDown, .leftMouseUp], step: "activate source alert")
        }
        try await wait("Source alert takes keyboard focus") { sourceDialog.isKeyWindow }
        try key("\r", code: 36, in: sourceDialog, trace: "answer source alert")
        try await wait("Source alert answered with Peek still open") {
            alertSource.title == "peek-source-alert:answered" && !sourceDialog.isVisible &&
                runtime.peek.checkPresented?.liveId == alertPeek.liveId && window.isKeyWindow
        }
        try await dismiss()
        conditions["source_alert_reachable_during_peek"] = host.activeItemId() == alertSource.itemId && NSApp.isActive

        let (_, auth) = try await openRequest("auth")
        try await wait("Peek cancels HTTP authentication") {
            runtime.peek.checkPresented?.liveId == auth.liveId && auth.url == base + "auth" &&
                auth.title == "peek-auth-cancelled" && runtime.peek.checkShowsHint && !auth.hasModalDialog && window.attachedSheet == nil && window.isKeyWindow
        }
        conditions["peek_request_http_auth"] = true
        try await dismiss()

        let (_, downloading) = try await openRequest("download")
        let committedDownload = attachment.replacingOccurrences(of: "peek=1", with: "peek=committed")
        try await wait("Download from a committed Peek leaves it open") {
            host.downloads().contains { $0["url"] as? String == committedDownload } &&
                runtime.peek.checkPresented?.liveId == downloading.liveId && !runtime.peek.checkShowsHint
        }
        conditions["download_preserves_committed_peek"] = true
        try await dismiss()

        let popupCountBeforePeek = runtime.popups.count
        let (popupOpener, peekOpener) = try await requestFixture("popup")
        try await checkPopup(from: popupOpener, preview: peekOpener)
        runtime.popups.last?.host?.close()
        try await waitForFocus("Peek survives closing its popup", tab: { popupOpener }) {
            runtime.popups.count == popupCountBeforePeek && runtime.peek.checkPresented?.liveId == peekOpener.liveId
        }
        conditions["peek_request_window_open"] = !runtime.peek.checkShowsHint
        try await dismiss()

        let (blankOpener, blankPeek) = try await openRequest("blank")
        try await wait("Peek target blank opens a foreground tab") {
            runtime.peek.checkPresented == nil &&
                tabs(host).contains { $0.itemId == host.activeItemId() && $0.url == base + "popup" } &&
                blankPeek.title == "peek-request:blank:clicked"
        }
        guard let blankOpenerId = blankOpener.itemId else { throw CheckError(description: "Missing target-blank source") }
        _ = try await select(blankOpenerId, url: blankOpener.url, in: runtime)
        try await wait("Peek returns with its source after target blank") {
            runtime.peek.checkPresented?.liveId == blankPeek.liveId
        }
        conditions["peek_request_target_blank"] = !runtime.peek.checkShowsHint
        try await dismiss()

        let (printSource, printing) = try await requestFixture("print")
        try await checkPrint(printing, in: runtime, conditions: &conditions)
        conditions["peek_request_print"] = !runtime.peek.checkShowsHint
        try await dismiss()

        try await setPreferences(false, for: printSource, pinned: false)
        let off = try await fixture("off-auto")
        try await confirmPreferences(false, for: off, pinned: true)
        try await traceClick("off-auto", from: off, to: remote + "off-auto", milestone: "automatic setting off") {
            !off.isLoading && off.url == remote + "off-auto"
        }
        conditions["automatic_off"] = runtime.peek.checkPresented == nil && host.activeItemId() == off.itemId
        let shiftOff = try await fixture("off-shift")
        try await confirmPreferences(false, for: shiftOff, pinned: true)
        let priorChildren = Set(runtime.children.map(\.windowID))
        func newWindows() -> [Runtime] { runtime.children.filter { !priorChildren.contains($0.windowID) } }
        try await traceClick("off-shift", from: shiftOff, to: remote + "off-shift", flags: .shift,
                             milestone: "Shift setting off keeps Chromium's window disposition") {
            newWindows().contains { child in
                child.host.map { tabs($0).contains { $0.url == remote + "off-shift" } } == true
            }
        }
        conditions["shift_off"] = runtime.peek.checkPresented == nil && shiftOff.url == base + "route?case=off-shift"
        for child in newWindows() { child.host?.close() }
        try await waitForFocus("workspace key after child window closes", tab: { shiftOff }) { newWindows().isEmpty }

        let menu = try await fixture("menu")
        try await confirmPreferences(false, for: menu, pinned: true)
        try await waitForHit(menu, y: 70, step: "Peek link context menu")
        let menuTitle = "Open Link in Peek"
        let requestOffset = fixtureServer.peekRouteRequests().count
        let menuTabs = Set(tabs(host).map(\.liveId))
        let menuWindows = Set(runtime.children.map(\.windowID))
        let menuSource = menu.url
        guard let adapter = runtime.adapter, let route = adapter.onPeekRoute else {
            throw CheckError(description: "Missing link-menu router")
        }
        var explicitDestination: String?
        adapter.onPeekRoute = { tab, activation, crossSite, destination in
            if activation == .contextMenu, tab.liveId == menu.liveId { explicitDestination = destination }
            return route(tab, activation, crossSite, destination)
        }
        defer { adapter.onPeekRoute = route }
        runtime.watchLinkMenu(title: menuTitle)
        defer { runtime.stopWatchingLinkMenu() }
        try click(menu, y: 70, right: true, trace: "Peek link context menu")
        try await confirmInput(since: requestOffset, source: menuSource, target: "link", event: "contextmenu",
                               href: base + "shift", step: "Peek link context menu")
        try await wait("explicit context-menu Peek with both switches off", onTimeout: {
            ["menu": runtime.linkMenuReadout, "routed_destination": explicitDestination as Any? ?? NSNull(),
             "fixture_requests": Array(fixtureServer.peekRouteRequests().dropFirst(requestOffset))]
        }) {
            runtime.linkMenuConfirmedTitle == menuTitle && explicitDestination == base + "shift" &&
                runtime.peek.checkPresented?.url == explicitDestination && fixtureServer.receivedPeekGET(base + "shift", since: requestOffset)
        }
        conditions["explicit_context_menu_with_switches_off"] = host.activeItemId() == menu.itemId && menu.url == menuSource &&
            Set(tabs(host).map(\.liveId)) == menuTabs && Set(runtime.children.map(\.windowID)) == menuWindows
        try await dismiss()
        try await setPreferences(true, for: menu, pinned: true)
    }

    private func checkPrint(_ printing: any ARPeekAPI, in runtime: Runtime, conditions: inout [String: Bool]) async throws {
        let parent = host.window()
        let liveID = printing.liveId
        let existingWindows = Set(NSApp.windows.map(\.windowNumber))
        weak var dialog: NSWindow?
        var dialogNumber: Int?
        var inputReady: Bool?
        weak var renderer: NSView?
        var activationPoint: NSPoint?
        var activationClick: [String: Any] = [:]

        func newChildren() -> [NSWindow] {
            (parent.childWindows ?? []).filter { !existingWindows.contains($0.windowNumber) }
        }
        func outcomes() -> [String: Bool] {
            ["peek_print_modal_gone": !printing.hasModalDialog && dialog?.isVisible != true,
             "peek_print_afterprint": printing.title == "peek-request:print:finished",
             "peek_print_same_peek": runtime.peek.checkPresented?.liveId == liveID,
             "peek_print_parent_key": parent.isKeyWindow]
        }
        func snapshot() -> [String: Any] {
            func responderClass(_ window: NSWindow?) -> Any {
                window?.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull()
            }
            let presented = runtime.peek.checkPresented
            let previewVisible = dialogNumber.map { _ in dialog?.isVisible == true }
            return ["parent_window": parent.windowNumber, "dialog_window": dialogNumber as Any? ?? NSNull(),
                    "key_window": NSApp.keyWindow?.windowNumber as Any? ?? NSNull(),
                    "first_responder": responderClass(NSApp.keyWindow),
                    "dialog_first_responder": responderClass(dialog), "parent_first_responder": responderClass(parent),
                    "new_child_windows": newChildren().map(\.windowNumber),
                    "preview_candidates": NSApp.windows.filter { !existingWindows.contains($0.windowNumber) }.map { candidate in
                        ["window": candidate.windowNumber, "parent_window": candidate.parent?.windowNumber as Any? ?? NSNull(),
                         "visible": candidate.isVisible, "renderers": printRenderers(in: candidate).map { view in
                             let children = printAccessibilityChildren(of: view)
                             return ["child_count": children.count, "children": children.map { child in
                                 let element = child as? NSAccessibilityProtocol
                                 return ["role": element?.accessibilityRole()?.rawValue as Any? ?? NSNull(),
                                         "url": element?.accessibilityURL()?.absoluteString as Any? ?? NSNull()]
                             }] as [String: Any]
                         }] as [String: Any]
                    },
                    "preview_visible": previewVisible as Any? ?? NSNull(),
                    "input_router": printing.checkPrintPreviewInputRouter(),
                    "input_ready": inputReady as Any? ?? NSNull(), "app_is_active": NSApp.isActive,
                    "modal": printing.hasModalDialog, "requesting_peek_live": liveID, "requesting_peek_title": printing.title,
                    "presented_peek_live": presented?.liveId as Any? ?? NSNull(),
                    "presented_peek_title": presented?.title as Any? ?? NSNull(), "outcomes": outcomes()]
        }
        func timeout() -> [String: Any] {
            let state = snapshot()
            printTrace["at_timeout"] = state
            return state
        }

        try await wait("Fresh Peek request fixture for print", onTimeout: timeout) {
            printing.title == "peek-request:ready" && !runtime.peek.checkShowsHint
        }
        // Why not an engine probe: querying the app role enables the WebContents accessibility tree in the running engine.
        _ = NSApp.accessibilityRole()
        try await pageClick(printing, y: 70, source: printing.url, target: "trigger", trace: "Peek request print")
        try await wait("Peek print preview renders an activation target", onTimeout: timeout) {
            guard runtime.peek.checkPresented?.liveId == liveID, printing.hasModalDialog else { return false }
            for candidate in newChildren() {
                guard let (view, webArea) = printPreview(in: candidate) else { continue }
                dialog = candidate
                dialogNumber = candidate.windowNumber
                guard candidate.isVisible,
                      let heading = Self.printPreviewHeading(in: webArea, router: printing.checkPrintPreviewInputRouter()) else { continue }
                let frame = heading.accessibilityFrame()
                let point = NSPoint(x: frame.midX, y: frame.midY)
                let hitWindow = NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0)
                let hit = nativeHit(at: candidate.convertPoint(fromScreen: point), in: candidate)
                activationClick = ["window": candidate.windowNumber, "hit_window": hitWindow,
                                   "point": ["x": point.x, "y": point.y], "role": Self.printHeadingRole.rawValue,
                                   "hit_chain": hitChain(from: hit), "posted": false]
                printTrace["activation_click"] = activationClick
                guard !frame.isEmpty, hitWindow == candidate.windowNumber,
                      let hit, hit === view || hit.isDescendant(of: view) else { continue }
                renderer = view
                activationPoint = point
                return true
            }
            return false
        }
        guard let dialog, let activationPoint else {
            throw CheckError(description: "Missing Peek print activation target")
        }
        printTrace["before_activation"] = snapshot()
        guard runtime.peek.checkPresented?.liveId == liveID, printing.hasModalDialog, dialog.isVisible else {
            throw CheckError(description: "Could not post Peek print activation click")
        }
        try postPointer(at: activationPoint, in: dialog, types: [.leftMouseDown, .leftMouseUp], step: "activate print preview")
        activationClick["posted"] = true
        printTrace["activation_click"] = activationClick
        try await wait("Peek print preview accepts keyboard input", onTimeout: {
            let state = timeout()
            printTrace["after_activation"] = state
            return state
        }) {
            inputReady = false
            guard runtime.peek.checkPresented?.liveId == liveID, printing.hasModalDialog, dialog.isVisible,
                  NSApp.keyWindow === dialog, dialog.isKeyWindow, let renderer, renderer.acceptsFirstResponder,
                  let responder = dialog.firstResponder as? NSView,
                  responder === renderer || responder.isDescendant(of: renderer),
                  Self.mouseRouterReady(printing.checkPrintPreviewInputRouter()) else { return false }
            inputReady = true
            return true
        }
        let ready = snapshot()
        printTrace["after_activation"] = ready
        printTrace["at_escape"] = ready
        try key("\u{1b}", code: 53, in: dialog, trace: "close print preview") { phase, event in
            let keyWindow = NSApp.keyWindow
            let kind = event.type == .keyDown ? "keyDown" : String(event.type.rawValue)
            let line = "ararat-trace: peek-print-escape \(phase) kind=\(kind) code=\(event.keyCode)" +
                " target_window=\(event.windowNumber) key_window=\(keyWindow.map { String($0.windowNumber) } ?? "none")" +
                " app_is_active=\(NSApp.isActive) observed_print_host=true" +
                " \(Self.printResponder(dialog.firstResponder, renderer: renderer, prefix: "target"))" +
                " \(Self.printResponder(keyWindow?.firstResponder, renderer: renderer, prefix: "key"))\n"
            FileHandle.standardError.write(Data(line.utf8))
        }
        inputReady = nil
        defer { conditions.merge(outcomes()) { _, new in new } }
        try await wait("Closing Peek print preview", onTimeout: timeout) { outcomes().values.allSatisfy { $0 } }
        printTrace["after_escape"] = snapshot()
    }

    static func printResponder(_ responder: NSResponder?, renderer: NSView?, prefix: String) -> String {
        let name = responder.map { NSStringFromClass(type(of: $0)) } ?? "none"
        let view = responder as? NSView
        let matches = renderer.map { view === $0 || view?.isDescendant(of: $0) == true } ?? false
        return "\(prefix)_first_responder=\(name) \(prefix)_in_print_renderer=\(matches)"
    }

    private func printRenderers(in window: NSWindow) -> [NSView] {
        var views = window.contentView.map { [$0] } ?? []
        var renderers: [NSView] = []
        while let view = views.popLast() {
            views.append(contentsOf: view.subviews)
            if NSStringFromClass(type(of: view)) == "RenderWidgetHostViewCocoa" { renderers.append(view) }
        }
        return renderers
    }

    private func printAccessibilityChildren(of view: NSView) -> [Any] {
        _ = view.accessibilityRole()
        return view.accessibilityChildren() ?? []
    }

    private func printPreview(in window: NSWindow) -> (NSView, any NSAccessibilityProtocol)? {
        for view in printRenderers(in: window) {
            for case let area as NSAccessibilityProtocol in printAccessibilityChildren(of: view) {
                let url = area.accessibilityURL()
                if area.accessibilityRole() == Self.webAreaRole, url?.scheme == "chrome", url?.host == "print" {
                    return (view, area)
                }
            }
        }
        return nil
    }

    private static let printHeadingRole = NSAccessibility.Role(rawValue: "AXHeading")

    static func printPreviewHeading(in webArea: any NSAccessibilityProtocol, router: [String: Any]) -> (any NSAccessibilityProtocol)? {
        guard mouseRouterReady(router) else { return nil }
        var heading: (any NSAccessibilityProtocol)?
        var hasEnabledButton = false
        var elements = webArea.accessibilityChildren() ?? []
        while let element = elements.popLast() {
            guard let element = element as? NSAccessibilityProtocol, let role = element.accessibilityRole(),
                  role != Self.webAreaRole else { continue }
            if role == Self.printHeadingRole, heading == nil { heading = element }
            if role == .button, element.isAccessibilityEnabled() { hasEnabledButton = true }
            if hasEnabledButton, let heading { return heading }
            elements.append(contentsOf: element.accessibilityChildren() ?? [])
        }
        return nil
    }

    private func checkHandoffAndPresentation(_ runtime: Runtime, base: String,
                                             conditions: inout [String: Bool]) async throws -> (source: any ARTabAPI, sibling: String)? {
        let window = host.window()
        for name in ["loading", "stale"] {
            let url = base + "route?case=" + name
            let item = try await create(url, in: runtime)
            let tab = try await select(item, url: url, in: runtime)
            try await wait("rendered \(name) promotion link") { Self.fixtureFocus(tab.title).documentHasFocus != nil }
            let pending = base.replacingOccurrences(of: "/peek/", with: "/switcher/slow?peek=" + name)
            try await pageClick(tab, y: 70, source: url, target: "link", flags: .shift, href: pending, trace: "\(name) promotion link")
            try await wait("pending load for \(name)") { runtime.peek.checkPresented?.url == pending }
            guard let live = runtime.peek.checkPresented?.liveId else { throw CheckError(description: "Missing pending Peek") }
            if name == "stale" {
                try key("o", code: 31, flags: .command, in: window, trace: "promote stale Peek")
                guard runtime.peek.checkPromoting else { throw CheckError(description: "Pending Peek did not begin promotion") }
                // Advance the selection in the same turn so the workspace callback cannot win the race.
                runtime.selectionGeneration += 1
                runtime.adapter?.close(id: item, archive: true)
                try await wait("stale promotion rolled back after source close") {
                    guard let workspace = runtime.workspace, runtime.peek.checkPresented == nil,
                          runtime.snapshot.archive.contains(where: { $0.url == url }) else { return false }
                    let latest = await withCheckedContinuation { continuation in
                        workspace.snapshot { continuation.resume(returning: try? $0.get()) }
                    }
                    guard let latest else { return false }
                    return !latest.archive.contains { $0.url == pending } &&
                        !latest.spaces.contains { $0.today.contains { $0.url == pending } } &&
                        !tabs(host).contains { $0.liveId == live || $0.url == pending }
                }
            } else {
                try await clickOpenAsTab(in: runtime, twice: true)
                try await wait("same loading WebContents at the top of Today") {
                    let matches = tabs(host).filter { $0.liveId == live || $0.url == pending }
                    guard matches.count == 1, let promoted = matches.first,
                          promoted.liveId == live, promoted.url == pending, promoted.isLoading, let row = promoted.itemId,
                          host.activeItemId() == row, runtime.peek.checkPresented == nil,
                          let workspace = runtime.workspace else { return false }
                    let latest = await withCheckedContinuation { continuation in
                        workspace.snapshot { continuation.resume(returning: try? $0.get()) }
                    }
                    guard let latest, let space = latest.spaces.first(where: { $0.id == latest.shownSpaceId }) else { return false }
                    return space.today.first?.id == row && latest.spaces.flatMap(\.today).filter { $0.url == pending }.count == 1 &&
                        space.today.contains { $0.id == item && $0.url == url } && !latest.archive.contains { $0.url == pending }
                }
            }
            conditions[name + "_promotion"] = true
        }

        let sourceURL = base + "source"
        let source = try await create(sourceURL, in: runtime)
        let tab = try await select(source, url: sourceURL, in: runtime)
        let c2 = CommandLine.arguments.contains("--ararat-compositor=c2")
        var sibling: String?
        if !c2 {
            let otherURL = "about:blank?peek-sibling"
            let other = try await create(otherURL, in: runtime)
            _ = try await select(other, url: otherURL, in: runtime)
            guard let adapter = runtime.adapter else { throw CheckError(description: "Missing split adapter") }
            let made = await withCheckedContinuation { continuation in
                adapter.makeSplit(dragged: other, target: source, side: .right) { continuation.resume(returning: $0 != nil) }
            }
            guard made else { throw CheckError(description: "Failed to make split") }
            _ = try await select(source, url: sourceURL, in: runtime)
            try await wait("source and sibling both presented") {
                adapter.checkSplitLayout().panes == 2 && tabs(host).first { $0.itemId == other }?.view?.window === window
            }
            sibling = other
        }

        try await setFullscreen(true, in: window)
        try await waitForFocus("fullscreen source fixture rendered", tab: { tab }) {
            Self.fixtureFocus(tab.title).documentHasFocus != nil
        }
        try await waitForHit(tab, y: 70, step: "fullscreen Shift-click")
        let fullscreenOffset = fixture?.peekRouteRequests().count ?? 0
        try click(tab, y: 70, flags: .shift, trace: "fullscreen Shift-click")
        try await wait("Peek presented in fullscreen") { runtime.peek.checkPresented != nil }
        try await confirmInput(since: fullscreenOffset, source: sourceURL, target: "shift", flags: .shift,
                               href: base + "shift", step: "fullscreen Shift-click")
        try await wait("preview visible over \(c2 ? "C2 page" : "C1 split")") {
            guard let preview = runtime.peek.checkPresented, preview.title.hasPrefix("peek-preview:"),
                  let view = preview.view, let page = runtime.container?.pageCard else { return false }
            let overlay = runtime.peek.checkOverlay
            guard view.window === window, view.bounds.width >= min(360, page.bounds.width - 24),
                  overlay.convert(overlay.bounds, to: nil) == page.convert(page.bounds, to: nil) else { return false }
            guard let sibling else { return true }
            guard let adapter = runtime.adapter, adapter.checkSplitFocus().ringAbovePage,
                  let layers = page.superview?.subviews,
                  let ringIndex = layers.firstIndex(of: adapter.checkSplitFocusRing),
                  let overlayIndex = layers.firstIndex(of: overlay), ringIndex < overlayIndex else { return false }
            guard let sourceView = tab.view, let siblingView = tabs(host).first(where: { $0.itemId == sibling })?.view else { return false }
            return [sourceView, siblingView].allSatisfy { pane in
                let point = pane.convert(NSPoint(x: pane.bounds.midX, y: pane.bounds.midY), to: nil)
                return nativeHit(at: point, in: window)?.isDescendant(of: overlay) == true
            }
        }
        conditions[c2 ? "c2_single_pane" : "c1_split_source"] = true
        try await checkPeekAccessibility(in: window, pages: [base + "shift"], presented: true, docked: false)
        conditions["fullscreen_peek_accessibility"] = true
        try key("\u{1b}", code: 53, in: window, trace: "dismiss fullscreen Peek")
        try await wait("Esc dismissed Peek in fullscreen") { runtime.peek.checkPresented == nil }
        if sibling != nil {
            try await wait("focus ring on source after dismissing Peek") {
                guard let state = runtime.adapter?.checkSplitFocus() else { return false }
                return state.ringAbovePage && state.ring == state.panes[source]
            }
        }
        conditions["escape_leaves_browser_fullscreen"] = window.styleMask.contains(.fullScreen)
        try await setFullscreen(false, in: window)

        let littleCount = runtime.littleWindows.count
        let littleURL = base + "route?case=menu"
        runtime.openLittleWindow(url: littleURL)
        func newLittleWindow() -> LittleWindowController? {
            guard runtime.littleWindows.count == littleCount + 1 else { return nil }
            return runtime.littleWindows.last
        }
        try await waitForFocus("Little Window fixture", window: { newLittleWindow()?.window },
                               tab: { newLittleWindow()?.checkPasswordTab }) {
            guard let page = newLittleWindow()?.checkPasswordTab else { return false }
            return page.url == littleURL && !page.isLoading && Self.fixtureFocus(page.title).documentHasFocus != nil
        }
        guard let little = runtime.littleWindows.last, let page = little.checkPasswordTab else {
            throw CheckError(description: "Missing Little Window page")
        }
        try await pageClick(page, y: 70, source: littleURL, target: "link", flags: .shift, href: base + "shift", trace: "Little Window Shift-click")
        try await wait("Shift-click in Little Window", onTimeout: { focusSnapshot(window: little.window, tab: page) }) {
            !page.isLoading && page.url == base + "shift"
        }
        conditions["little_window_shift_click_in_place"] = runtime.littleWindows.count == littleCount + 1 &&
            runtime.peek.checkPresented == nil && little.checkPasswordTab?.liveId == page.liveId
        little.close(archive: false)
        try await waitForFocus("Little Window closed", tab: { tab }) { runtime.littleWindows.count == littleCount }
        return sibling.map { (tab, $0) }
    }

    private func observeInactivePinnedSplitClick(_ runtime: Runtime, tab: any ARTabAPI,
                                                 sibling: String, destination: String) async -> String {
        guard let item = tab.itemId, let siblingTab = tabs(host).first(where: { $0.itemId == sibling }),
              let space = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId }) else {
            return "missing split fixture"
        }
        let split = splitOwner(item, rows: space.today)
        guard split != item else { return "missing split owner" }
        let window = host.window()
        let sourceURL = tab.url
        defer { runtime.peek.dismiss() }
        do {
            try await pinSource(split, in: runtime)
            window.makeKeyAndOrderFront(nil)
            _ = try await select(sibling, url: siblingTab.url, in: runtime)
            try await waitForFocus("visible inactive pane in pinned split", tab: { tab }) {
                let pinned = runtime.snapshot.spaces.first { $0.id == runtime.snapshot.shownSpaceId }?.pinned ?? []
                return splitOwner(item, rows: pinned) == split &&
                    host.activeItemId() == sibling && Self.fixtureFocus(tab.title).documentHasFocus != nil && tab.view?.window === window &&
                    tab.view?.isHiddenOrHasHiddenAncestor == false
            }
            try await pageClick(tab, y: 110, source: sourceURL, target: "auto", href: destination, trace: "inactive pinned split")
            try await wait("first click in inactive pinned split pane") {
                (runtime.peek.checkPresented?.url == destination && tab.url == sourceURL) ||
                    (tab.url == destination && !tab.isLoading)
            }
            return tab.url == destination ? "same_tab" : "peek"
        } catch {
            return String(describing: error)
        }
    }

    private func tabs(_ host: any ARWindowHostAPI) -> [any ARTabAPI] {
        host.tabs() as? [any ARTabAPI] ?? []
    }

    static func popupClick(_ title: String) -> [String: Any]? {
        let prefix = "peek-popup-click:"
        guard title.hasPrefix(prefix) else { return nil }
        return (try? JSONSerialization.jsonObject(with: Data(title.dropFirst(prefix.count).utf8))) as? [String: Any]
    }

    static func popupTimeoutIsBlocked(_ title: String, hasNewPopup: Bool) -> Bool {
        let click = popupClick(title)
        return !hasNewPopup && click?["target"] as? String == "button#trigger" &&
            click?["is_trusted"] as? Bool == true && click?["user_activation"] as? Bool == true
    }

    private func pinSource(_ id: String, in runtime: Runtime) async throws {
        guard let workspace = runtime.workspace,
              let space = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId }) else {
            throw CheckError(description: "Missing workspace or space")
        }
        let pinned = try await withCheckedThrowingContinuation { continuation in
            workspace.move(id: id, container: space.pinnedId, index: 0, openFolder: false) {
                continuation.resume(with: $0)
            }
        }
        runtime.show(pinned)
    }

    private func focusSourceInput(_ tab: any ARTabAPI, milestone: String) async throws {
        try await waitForFocus("\(milestone) rendered in key window", tab: { tab }) {
            Self.fixtureFocus(tab.title).documentHasFocus != nil
        }
        try await pageClick(tab, y: 22, source: tab.url, target: "source", trace: milestone)
        try await waitForFocus("\(milestone) focused", tab: { tab }) { Self.fixtureControlHasFocus(tab) }
    }

    private static func fixtureControlHasFocus(_ tab: any ARTabAPI) -> Bool {
        let dom = fixtureFocus(tab.title)
        return dom.documentHasFocus == true && dom.activeElementIsSource == true
    }

    private static func routeRendered(_ title: String) -> Bool {
        title == "peek-route:ready" || title == "peek-popup:ready" || fixtureFocus(title).documentHasFocus != nil
    }

    static func fixtureFocus(_ title: String) -> (documentHasFocus: Bool?, activeElementIsSource: Bool?, mouseDownTarget: String?) {
        let fields = title.split(separator: ":", maxSplits: 3, omittingEmptySubsequences: false)
        guard fields.count == 4, ["peek-source", "peek-link", "peek-blank"].contains(fields[0]) else { return (nil, nil, nil) }
        func flag(_ field: Substring) -> Bool? {
            switch field {
            case "1": true
            case "0": false
            default: nil
            }
        }
        return (flag(fields[1]), flag(fields[2]), fields[3].isEmpty ? nil : String(fields[3]))
    }

    private func focusSnapshot(window: NSWindow?, tab: (any ARTabAPI)?) -> [String: Any] {
        let responder = window?.firstResponder
        let rendererViewFocused = tab?.view.map { view in
            guard let responder = responder as? NSView else { return false }
            return responder === view || responder.isDescendant(of: view)
        }
        let dom = Self.fixtureFocus(tab?.title ?? "")
        return [
            "key_window": window?.isKeyWindow as Any? ?? NSNull(),
            "first_responder": responder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
            "renderer_view_focused": rendererViewFocused as Any? ?? NSNull(),
            "document_has_focus": dom.documentHasFocus as Any? ?? NSNull(),
            "active_element_is_source": dom.activeElementIsSource as Any? ?? NSNull(),
            "mouse_down_target": dom.mouseDownTarget as Any? ?? NSNull(),
        ]
    }

    private var settings: [String: Bool] {
        [PeekLinkPreferences.automatic: PeekLinkPreferences.enabled(PeekLinkPreferences.automatic),
         PeekLinkPreferences.shiftClick: PeekLinkPreferences.enabled(PeekLinkPreferences.shiftClick)]
    }

    private func workspaceSnapshot() -> [String: Any] {
        func strip(_ host: any ARWindowHostAPI) -> [[String: Any]] {
            tabs(host).map { ["item": $0.itemId as Any? ?? NSNull(), "live": $0.liveId, "url": $0.url, "title": $0.title] }
        }
        let workspaces = ([root].compactMap { $0 } + (root?.children ?? [])).filter(\.hasUsableHost)
        return ["windows": NSApp.windows.map { ["number": $0.windowNumber, "visible": $0.isVisible] },
                "key_window": NSApp.keyWindow?.windowNumber as Any? ?? NSNull(), "settings": settings,
                "engine_preference_reads": preferenceReads, "workspaces": workspaces.compactMap { runtime -> [String: Any]? in
                    guard let host = runtime.host else { return nil }
                    let peek = runtime.peek.checkPresented
                    return ["window": host.window().windowNumber, "active_item": host.activeItemId() as Any? ?? NSNull(),
                            "peek_live": peek?.liveId as Any? ?? NSNull(), "peek_url": peek?.url as Any? ?? NSNull(),
                            "peek_title": peek?.title as Any? ?? NSNull(), "tabs": strip(host)]
                }, "popup_tabs": root?.popups.compactMap { $0.host.map(strip) } ?? [],
                "little_window_urls": root?.littleWindows.compactMap { $0.checkPasswordTab?.url } ?? []]
    }

    private func setPreferences(_ enabled: Bool, for tab: any ARTabAPI, pinned: Bool) async throws {
        if settings.values.contains(!enabled), let item = tab.itemId { preferenceReads[item] = nil }
        for key in [PeekLinkPreferences.automatic, PeekLinkPreferences.shiftClick] {
            UserDefaults.standard.set(enabled, forKey: key)
        }
        try await confirmPreferences(enabled, for: tab, pinned: pinned)
    }

    private func confirmPreferences(_ enabled: Bool, for tab: any ARTabAPI, pinned: Bool) async throws {
        let expected = [PeekLinkPreferences.automatic: enabled && pinned, PeekLinkPreferences.shiftClick: enabled]
        defer {
            settingsTrace.append(["item": tab.itemId as Any? ?? NSNull(), "url": tab.url, "requested": enabled,
                                  "settings": settings, "engine_read": preferenceReads[tab.itemId ?? ""] ?? [:]])
        }
        try await wait("engine reads Peek settings for selected source \(tab.url)") {
            host.activeItemId() == tab.itemId && settings.values.allSatisfy { $0 == enabled } &&
                preferenceReads[tab.itemId ?? ""] == expected
        }
    }

    private func waitForFocus(_ milestone: String, window: (() -> NSWindow?)? = nil,
                              tab: () -> (any ARTabAPI)?, until ready: () -> Bool = { true }) async throws {
        func targetWindow() -> NSWindow? { window == nil ? host.window() : window?() }
        let start = focusSnapshot(window: targetWindow(), tab: tab())
        var completed = false
        defer {
            focusWaits.append(["milestone": milestone, "start": start, "ready": completed,
                               "end": focusSnapshot(window: targetWindow(), tab: tab())])
        }
        try await wait(milestone, onTimeout: {
            let window = targetWindow()
            keyWindowTimedOut = window?.isKeyWindow != true
            return focusSnapshot(window: window, tab: tab())
        }) {
            targetWindow()?.isKeyWindow == true && ready()
        }
        completed = true
    }

    private func wait(_ milestone: String, onTimeout: () -> [String: Any]? = { nil },
                      until ready: () async -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(10)
        while !(await ready()) {
            guard ContinuousClock.now < deadline else {
                let active = host.activeItemId().flatMap { item in tabs(host).first { $0.itemId == item } }
                var snapshot = onTimeout() ?? focusSnapshot(window: host.window(), tab: active)
                snapshot["milestone"] = milestone
                snapshot["workspace"] = workspaceSnapshot()
                snapshot["request_count"] = fixture?.peekRouteRequests().count
                timeouts.append(snapshot)
                focusAtTimeout = snapshot
                let router = snapshot["input_router"].map { " input_router=\($0)" } ?? ""
                throw CheckError(description: "Timed out: \(milestone)\(router)")
            }
            try await Task.sleep(for: .milliseconds(25))
        }
    }

    private func create(_ url: String, in runtime: Runtime) async throws -> String {
        guard let workspace = runtime.workspace else { throw CheckError(description: "Missing workspace") }
        let change = try await withCheckedThrowingContinuation { continuation in
            workspace.createTab(url: url, completion: { continuation.resume(with: $0) })
        }
        guard let item = change.id else { throw CheckError(description: "Missing item for \(url)") }
        runtime.show(change.snapshot)
        return item
    }

    private func select(_ item: String, url: String, in runtime: Runtime) async throws -> any ARTabAPI {
        guard let host = runtime.host else { throw CheckError(description: "Missing host") }
        runtime.adapter?.select(id: item, url: url)
        var selected: (any ARTabAPI)?
        try await wait("source tab \(item)") {
            selected = (host.tabs() as? [any ARTabAPI])?.first { $0.itemId == item && !$0.isLoading && $0.navigationCount > 0 }
            return host.activeItemId() == item && selected?.view?.window != nil
        }
        guard let selected else { throw CheckError(description: "Selection did not provide a tab") }
        return selected
    }

    private func pagePoint(_ view: NSView, y: CGFloat) -> NSPoint {
        view.convert(NSPoint(x: 70, y: view.isFlipped ? y : view.bounds.height - y), to: nil)
    }

    static func matchesInput(_ request: String, source: String, target: String, event: String,
                             flags: NSEvent.ModifierFlags, href: String? = nil) -> Bool {
        let parts = request.split(separator: " ", maxSplits: 2)
        guard parts.count == 3, parts[0] == "POST", let url = URLComponents(string: String(parts[1])),
              url.path == "/peek/route-click" else { return false }
        let fields = url.queryItems ?? []
        func value(_ key: String) -> String? { fields.first { $0.name == key }?.value }
        return value("source") == source && value("event") == event && value("target") == target &&
            value("trusted") == "true" && (href == nil || value("href") == href) &&
            value("shift") == String(flags.contains(.shift)) && value("meta") == String(flags.contains(.command)) &&
            value("alt") == String(flags.contains(.option)) && value("ctrl") == String(flags.contains(.control))
    }

    private func confirmInput(since offset: Int, source: String, target: String, event: String = "click",
                              flags: NSEvent.ModifierFlags = [], href: String? = nil, step: String) async throws {
        try await wait("\(step) delivered to \(target)", onTimeout: {
            ["source": source, "target": target, "event": event, "href": href as Any? ?? NSNull(),
             "modifiers": flags.rawValue, "fixture_requests": Array((self.fixture?.peekRouteRequests() ?? []).dropFirst(offset))]
        }) {
            fixture?.peekRouteRequests().dropFirst(offset).contains {
                Self.matchesInput($0, source: source, target: target, event: event, flags: flags, href: href)
            } == true
        }
    }

    nonisolated static func mouseRouterReady(_ state: [String: Any]) -> Bool {
        state["widget_present"] as? Bool == true && state["active"] as? Bool == true &&
            state["blocked"] as? Bool == false && state["ignoring"] as? Bool == false &&
            state["context_menu_open"] as? Bool == false
    }

    private func waitForHit(_ page: (any ARCheckPageAPI)?, y: CGFloat, step: String) async throws {
        var held: [String: Any]?
        var state: [String: Any] = [:]
        defer { inputRouterWaits.append(["step": step, "held": held as Any? ?? NSNull(), "last": state]) }
        try await wait("\(step) page receives input at click point", onTimeout: {
            var snapshot: [String: Any] = ["input_router": state, "page_attached": false]
            if let view = page?.view, let window = view.window {
                let point = self.pagePoint(view, y: y)
                snapshot["page_attached"] = true
                snapshot["window"] = window.windowNumber
                snapshot["click_point"] = ["x": point.x, "y": point.y]
                snapshot["hit_chain"] = self.hitChain(from: self.nativeHit(at: point, in: window))
            }
            return snapshot
        }) {
            state = page?.checkMouseInputRouter() ?? [:]
            guard let view = page?.view, let window = view.window, window.isKeyWindow,
                  let hit = nativeHit(at: pagePoint(view, y: y), in: window),
                  hit === view || hit.isDescendant(of: view) else { return false }
            if Self.mouseRouterReady(state) { return true }
            if held == nil { held = state }
            return false
        }
    }

    private func pageClick(_ page: (any ARCheckPageAPI)?, y: CGFloat, source: String, target: String,
                           flags: NSEvent.ModifierFlags = [], href: String? = nil, trace: String) async throws {
        try await waitForHit(page, y: y, step: trace)
        let offset = fixture?.peekRouteRequests().count ?? 0
        try click(page, y: y, flags: flags, trace: trace)
        try await confirmInput(since: offset, source: source, target: target, flags: flags, href: href, step: trace)
    }

    private func postPointer(at point: NSPoint, in window: NSWindow, types: [CGEventType], step: String) throws {
        let hitWindow = NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0)
        var trace: [String: Any] = ["step": step, "window": window.windowNumber, "hit_window": hitWindow,
                                    "point": ["x": point.x, "y": point.y], "posted": false,
                                    "hit_chain": hitChain(from: nativeHit(at: window.convertPoint(fromScreen: point), in: window))]
        defer { pointerTraces.append(trace) }
        guard hitWindow == window.windowNumber, let top = NSScreen.screens.first?.frame.maxY, CheckWindowWait.canPostHID() else {
            throw CheckError(description: "Could not target \(step)")
        }
        let events = types.compactMap { WindowDragCheckState.mouseEvent($0, at: CGPoint(x: point.x, y: top - point.y)) }
        guard events.count == types.count else { throw CheckError(description: "Could not create \(step) events") }
        for event in events { CheckWindowWait.postHID(event) }
        trace["posted"] = true
    }

    private func nativeHit(at point: NSPoint, in window: NSWindow) -> NSView? {
        guard let root = window.contentView, let parent = root.superview else { return nil }
        return root.hitTest(parent.convert(point, from: nil))
    }

    private func hitChain(from hit: NSView?) -> [String] {
        var chain: [String] = []
        var current = hit
        while let view = current {
            chain.append(NSStringFromClass(type(of: view)))
            current = view.superview
        }
        return chain
    }

    private func setFullscreen(_ enabled: Bool, in window: NSWindow) async throws {
        if window.styleMask.contains(.fullScreen) != enabled {
            fullscreenTransitionTarget = enabled
            window.toggleFullScreen(nil)
        }
        let transition = enabled ? "enter fullscreen" : "exit fullscreen"
        try await wait("window completed \(transition)") {
            fullscreenTransitionTarget == nil && window.styleMask.contains(.fullScreen) == enabled && window.isKeyWindow
        }
    }

    private func clickOpenAsTab(in runtime: Runtime, twice: Bool = false) async throws {
        let button = runtime.peek.checkOpenAsTabButton
        let window = host.window()
        func center() -> NSPoint { button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil) }
        try await wait("Open as Tab button is ready") {
            button.window === window && window.isKeyWindow && button.isEnabled && nativeHit(at: center(), in: window) === button
        }
        try click(center(), in: window, trace: "Open as Tab", expectedView: button)
        if twice {
            guard runtime.peek.checkPromoting, nativeHit(at: center(), in: window) === button else {
                throw CheckError(description: "First Open as Tab did not leave the promotion pending")
            }
            try click(center(), in: window, trace: "Open as Tab during pending promotion", expectedView: button)
        }
    }

    private func click(_ page: (any ARCheckPageAPI)?, y: CGFloat, flags: NSEvent.ModifierFlags = [], right: Bool = false,
                       trace: String) throws {
        let state = page?.checkMouseInputRouter() ?? [:]
        guard Self.mouseRouterReady(state), let view = page?.view, let window = view.window, window.isKeyWindow,
              let hit = nativeHit(at: pagePoint(view, y: y), in: window), hit === view || hit.isDescendant(of: view) else {
            throw CheckError(description: "\(trace) page lost input readiness: \(state)")
        }
        try click(pagePoint(view, y: y), in: window, flags: flags, right: right, trace: trace, expectedView: view)
    }

    private func click(_ point: NSPoint, in window: NSWindow, flags: NSEvent.ModifierFlags = [], right: Bool = false,
                       trace: String, expectedView: NSView? = nil) throws {
        let types: [NSEvent.EventType] = right ? [.rightMouseDown, .rightMouseUp] : [.leftMouseDown, .leftMouseUp]
        let events = try types.map { type -> NSEvent in
            guard let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: flags,
                                                 timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                 context: nil, eventNumber: 0, clickCount: 1, pressure: 1) else {
                throw CheckError(description: "Missing mouse event")
            }
            return event
        }
        // NSButton tracks the release inside mouseDown's nested event loop.
        let tracksRelease = expectedView is NSButton
        if tracksRelease { NSApp.postEvent(events[1], atStart: true) }
        recordMouseDown(events[0], in: window, expectedView: expectedView, trace: trace)
        if !tracksRelease { NSApp.sendEvent(events[1]) }
    }

    private func recordMouseDown(_ event: NSEvent, in window: NSWindow, expectedView: NSView?, trace: String) {
        let point = event.locationInWindow
        var result: [String: Any] = [
            "step": trace, "window": window.windowNumber, "event_window": event.windowNumber,
            "key_window": NSApp.keyWindow.map(\.windowNumber) as Any? ?? NSNull(), "window_is_key": window.isKeyWindow,
            "app_is_active": NSApp.isActive, "fullscreen": window.styleMask.contains(.fullScreen),
            "fullscreen_transition_target": fullscreenTransitionTarget as Any? ?? NSNull(),
            "first_responder_before": window.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
            "click_point": ["x": point.x, "y": point.y], "hit_chain": hitChain(from: nativeHit(at: point, in: window)),
        ]
        result["button"] = event.type == .rightMouseDown ? "right" : "left"
        result["modifiers"] = event.modifierFlags.rawValue
        result["request_offset"] = fixture?.peekRouteRequests().count ?? 0
        let selector = event.type == .rightMouseDown ? #selector(NSResponder.rightMouseDown(with:)) : #selector(NSResponder.mouseDown(with:))
        var methods = Set<Method>()
        var candidates: [NSResponder] = [window]
        if let root = window.contentView { candidates.append(root.superview ?? root) }
        while let candidate = candidates.popLast() {
            if let method = class_getInstanceMethod(type(of: candidate), selector) { methods.insert(method) }
            if let view = candidate as? NSView { candidates.append(contentsOf: view.subviews) }
        }
        var receivers: [[String: Any]] = []
        typealias MouseDown = @convention(c) (AnyObject, Selector, NSEvent) -> Void
        let hooks = methods.map { method in
            let original = method_getImplementation(method)
            let callOriginal = unsafeBitCast(original, to: MouseDown.self)
            let block: @convention(block) (AnyObject, NSEvent) -> Void = { receiver, delivered in
                if delivered.timestamp == event.timestamp {
                    let view = receiver as? NSView
                    receivers.append(["class": NSStringFromClass(type(of: receiver)), "view_chain": self.hitChain(from: view),
                                      "in_expected_view": expectedView.map { view === $0 || view?.isDescendant(of: $0) == true } as Any? ?? NSNull()])
                }
                callOriginal(receiver, selector, delivered)
            }
            let hook = imp_implementationWithBlock(block)
            method_setImplementation(method, hook)
            return (method, original, hook)
        }
        defer {
            for (method, original, hook) in hooks {
                method_setImplementation(method, original)
                imp_removeBlock(hook)
            }
        }
        NSApp.sendEvent(event)
        if receivers.isEmpty, let button = expectedView as? NSButton, nativeHit(at: point, in: window) === button {
            result["dispatch"] = "direct_fallback"
            button.mouseDown(with: event)
        }
        result["mouse_down_receivers"] = receivers
        result["first_responder_after"] = window.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull()
        mouseDownTraces.append(result)
    }

    private func key(_ text: String, code: UInt16, flags: NSEvent.ModifierFlags = [],
                     charactersIgnoringModifiers: String? = nil, in window: NSWindow, trace: String,
                     traceDispatch: ((String, NSEvent) -> Void)? = nil) throws {
        guard window.isKeyWindow, let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                               context: nil, characters: text,
                                                               charactersIgnoringModifiers: charactersIgnoringModifiers ?? text,
                                                               isARepeat: false, keyCode: code) else { throw CheckError(description: "Missing key event") }
        keyTraces.append(["step": trace, "key_code": code, "characters": text, "modifiers": flags.rawValue,
                          "window": window.windowNumber, "key_window": NSApp.keyWindow?.windowNumber as Any? ?? NSNull(),
                          "target": window.firstResponder.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
                          "request_offset": fixture?.peekRouteRequests().count ?? 0])
        traceDispatch?("before", event)
        NSApp.sendEvent(event)
        traceDispatch?("after", event)
    }
}

extension PeekCheck {
    private func checkCopyMenu(_ runtime: Runtime, url: String, conditions: inout [String: Bool]) async throws {
        let board = NSPasteboard.general
        runtime.savedCopyItems = try (board.pasteboardItems ?? []).map { item in
            let snapshot = NSPasteboardItem()
            for type in item.types {
                guard let data = item.data(forType: type), snapshot.setData(data, forType: type) else {
                    throw CheckError(description: "Cannot preserve clipboard type \(type.rawValue)")
                }
            }
            return snapshot
        }

        func matches(_ command: String, pageURL: String) -> Bool {
            switch command {
            case "link": return board.string(forType: .string) == url + "?target"
            case "highlight": return board.string(forType: .string) == pageURL + "#:~:text=" + PromptFixtureServer.copyHighlight
            default:
                guard let image = NSImage(pasteboard: board), let data = image.tiffRepresentation,
                      let bitmap = NSBitmapImageRep(data: data), bitmap.pixelsHigh == (command == "image" ? 32 : 48),
                      bitmap.pixelsWide == (command == "image" ? 64 : 200),
                      let color = bitmap.colorAt(x: 16, y: 16)?.usingColorSpace(.sRGB) else { return false }
                return command == "image" ? color.redComponent > 0.9 && color.blueComponent < 0.1
                                          : color.blueComponent > 0.9 && color.redComponent < 0.1
            }
        }

        func exercise(_ page: any ARCheckPageAPI, _ window: String) async throws {
            let pageURL = (page as? any ARPeekAPI)?.url ?? url
            let targets: [(String, CGFloat)] = [("image", 24), ("link", 72), ("frame", 120), ("highlight", 168)]
            for (command, y) in targets {
                for attempt in 1...2 {
                    let step = "\(window)_\(command)_\(attempt)"
                    try await waitForHit(page, y: y, step: step)
                    if command == "highlight" { try click(page, y: y, trace: step + " select") }
                    board.clearContents()
                    runtime.watchLinkMenu(copyCommand: command)
                    defer { runtime.stopWatchingLinkMenu() }
                    try click(page, y: y, right: true, trace: step)
                    try await wait(step, onTimeout: {
                        var snapshot = focusSnapshot(window: page.view?.window, tab: page as? any ARTabAPI)
                        snapshot["input_router"] = page.checkMouseInputRouter()
                        snapshot["tracking_ended"] = runtime.linkMenuObserver == nil
                        snapshot["clipboard_matches"] = matches(command, pageURL: pageURL)
                        return snapshot
                    }) {
                        runtime.linkMenuConfirmedTitle == command && runtime.linkMenuObserver == nil &&
                            Self.mouseRouterReady(page.checkMouseInputRouter()) &&
                            matches(command, pageURL: pageURL)
                    }
                    conditions[step] = true
                }
            }
        }

        let item = try await create(url, in: runtime)
        let tab = try await select(item, url: url, in: runtime)
        try await wait("regular video") { tab.title == "Copy ready" }
        try await exercise(tab, "regular")
        conditions["auto_sign_in"] = host.checkAutoSignInToast()
        try await setPreferences(true, for: tab, pinned: false)
        try click(tab, y: 72, flags: .shift, trace: "open copy fixture in Peek")
        try await wait("Peek video") { runtime.peek.checkPresented?.title == "Copy ready" }
        guard let peek = runtime.peek.checkPresented else { throw CheckError(description: "Peek closed") }
        try await exercise(peek, "peek")
        runtime.peek.dismiss()
        try await wait("Peek dismissed") { runtime.peek.checkPresented == nil }

        try key("n", code: 45, flags: [.command, .shift], charactersIgnoringModifiers: "N",
                in: host.window(), trace: "open private window")
        try await wait("private tab") {
            guard let child = runtime.children.first(where: { $0.isPrivateWindow }),
                  let host = child.host, host.isPrivateWindow() else { return false }
            if !host.window().isVisible { host.window().makeKeyAndOrderFront(nil) }
            guard host.window().isKeyWindow, let item = host.activeItemId(), child.snapshot.selectedId == item else { return false }
            return tabs(host).contains { $0.itemId == item && !$0.isLoading }
        }
        guard let child = runtime.children.first(where: { $0.isPrivateWindow }) else {
            throw CheckError(description: "Private window closed")
        }
        let privateItem = try await create(url, in: child)
        let privateTab = try await select(privateItem, url: url, in: child)
        try await wait("private video") { privateTab.title == "Copy ready" }
        try await exercise(privateTab, "private")

        runtime.openLittleWindow(url: url) { $0?.makeKeyAndOrderFront(nil) }
        var little: (any ARTabAPI)?
        try await wait("Little Window video") {
            guard let host = runtime.popups.first(where: { $0.littleWindow != nil })?.host else { return false }
            little = tabs(host).first
            return little?.title == "Copy ready"
        }
        guard let little else { throw CheckError(description: "Little Window closed") }
        try await exercise(little, "little")
    }
}
