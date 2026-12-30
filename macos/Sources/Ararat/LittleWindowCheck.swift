import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

/// U27h's check: the Little Window opened by the menu command on a real window — the bar's
/// geometry and colours, the profile menu, the space menu and its search, ⌘L's 504 pt command
/// bar, Copy Link's toast, the remembered frame, and Open in (⌘O and the ⌄ menu) landing the
/// page as a Today row with the same live tab and no reload.
@MainActor
final class LittleWindowCheckState {
    static let names = ["seed", "window_created", "bar_geometry", "dark_bar", "profile_chip",
                        "lights_centered", "lights_after_resize", "lights_after_title",
                        "open_disabled", "profile_menu", "space_menu", "space_search",
                        "default_destination", "command_bar_key", "command_bar_width",
                        "edit_url_selected", "new_tab_empty", "new_tab_escape", "new_tab_menu", "new_tab_remapped",
                        "new_tab_navigates", "new_tab_back", "origin_tabs_unchanged",
                        "command_bar_navigates", "origin_unchanged", "open_enabled", "copy_link", "extensions_button",
                        "frame_saved", "frame_remembered", "close_archived", "placeholder_not_archived", "open_key", "open_in", "handoff_live",
                        "handoff_no_reload", "window_closed", "menu_destination", "menu_handoff",
                        "profile_switch", "extension_fixture", "extension_row", "open_button",
                        "drag_post_permission", "drag_regions", "drag_points_inside_screen",
                        "bar_gap_drag", "bar_address_drag", "copy_drag_keeps_frame",
                        "copy_toast_geometry", "copy_toast_announcement"]
    static let screens = ["capture_bar", "capture_profile_menu", "capture_space_menu", "capture_command_bar",
                          "manage_extension_profile", "external_window_order", "external_window_key",
                          "click_cancelled_restore", "key_cancelled_restore",
                          "external_after_click", "external_after_key", "click_activation", "in_app_window_order",
                          "capture_copy_toast"]

    var conditions: [String: Bool] = [:]
    var images: [String: String] = [:]
    var capturing = false
    var waitName = ""
    var waitCount = 0
    var phaseStart = 0
    var lastPhase = -1
    var seedItem = ""
    var originTabCount = 0
    var newTabLive = ""
    var originURL = ""
    var originNavigation: UInt = 0
    var pageURL = ""
    var manageURL = ""
    var textEditPID: pid_t?
    var priorEditors: [pid_t]?
    var editors: [NSRunningApplication] {
        NSRunningApplication.runningApplications(withBundleIdentifier: "com.apple.TextEdit")
    }
    var externalCount = 0
    weak var inputWindow: NSWindow?
    var pendingCandidate: LittleWindowFront.Candidate?
    var inputMonitor: Any?
    var receivedInput = false
    var readOrderAfter: TimeInterval = 0
    let document = FileManager.default.temporaryDirectory.appendingPathComponent("little-window-\(UUID()).txt")

    func cleanup() -> Bool {
        stopMonitoring()
        var terminated = true
        if let priorEditors, let app = editors.first(where: { editor in
            let pid = editor.processIdentifier
            return !priorEditors.contains(pid) && (textEditPID == nil || textEditPID == pid)
        }) {
            terminated = app.terminate()
            if !terminated { details["cleanup_error"] = "TextEdit rejected termination" }
        }
        guard FileManager.default.fileExists(atPath: document.path) else { return terminated }
        do {
            try FileManager.default.removeItem(at: document)
            return terminated
        } catch {
            details["cleanup_error"] = error.localizedDescription
            return false
        }
    }

    func stopMonitoring() {
        if let inputMonitor { NSEvent.removeMonitor(inputMonitor) }
        inputMonitor = nil
    }

    func clickPage(_ window: NSWindow) -> Bool {
        guard let height = NSScreen.screens.first?.frame.maxY else { return false }
        let frame = window.frame.insetBy(dx: 32, dy: 80)
        for x in [frame.midX, frame.minX, frame.maxX] {
            for y in [frame.midY, frame.minY, frame.maxY] {
                let point = NSPoint(x: x, y: y)
                guard window.screen?.visibleFrame.contains(point) == true,
                      NSWindow.windowNumber(at: point, belowWindowWithWindowNumber: 0) == window.windowNumber else { continue }
                return SettingsCheckProbe.postMouseClick(at: CGPoint(x: x, y: height - y), eventNumber: nil)
            }
        }
        return false
    }

    struct StackSample {
        let numbers: [Int]
        let editor: Int?
        let existing: Int
        let new: Int?
        let active: Bool
        let key: Bool
        let uptime: TimeInterval

        var matches: Bool {
            guard active, key, let editor, let old = numbers.firstIndex(of: existing),
                  old < editor else { return false }
            guard let new else { return true }
            guard let index = numbers.firstIndex(of: new) else { return false }
            return index < old
        }

        var details: [String: Any] {
            ["front_to_back": numbers, "existing": existing, "new": new ?? -1,
             "text_edit_index": editor ?? -1, "active": active, "key": key, "uptime": uptime]
        }
    }

    private var firstStack: StackSample?

    func stackSample(_ window: NSWindow, new: NSWindow?) -> StackSample {
        let stack = LittleWindowFront.stack()
        return StackSample(numbers: stack.map(\.number), editor: stack.firstIndex { $0.pid == textEditPID },
                           existing: window.windowNumber, new: new?.windowNumber, active: NSApp.isActive,
                           key: (new ?? window).isKeyWindow, uptime: ProcessInfo.processInfo.systemUptime)
    }

    func inFrontOfEditor(_ window: NSWindow, stage: String) -> Bool {
        let sample = stackSample(window, new: nil)
        details[stage] = sample.details
        return sample.matches
    }

    func observeStack(_ sample: StackSample, stage: String,
                      timeoutContext: () -> [String: Any] = { CheckWindowWait.timeoutContext() }) -> Bool? {
        guard firstStack != nil || sample.key else { return nil }
        let first = firstStack ?? sample
        let elapsed = sample.uptime - first.uptime
        let matched = elapsed <= 2 && sample.matches
        let timedOut = !matched && elapsed >= 2
        var result = sample.details
        result["first"] = first.details
        result["elapsed"] = elapsed
        result["timed_out"] = timedOut
        if timedOut { result.merge(timeoutContext()) { earlier, _ in earlier } }
        if matched { result["matched_uptime"] = sample.uptime }
        details[stage] = result
        if matched || timedOut {
            firstStack = nil
            return matched
        }
        firstStack = first
        return nil
    }

    func open(_ app: String, _ item: String) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        process.arguments = ["-a", app, item]
        try process.run()
    }

    var archiveCountBeforePlaceholder = 0
    static func fixtureURL(port: UInt16) -> String { "http://127.0.0.1:\(port)/search?little-window" }
    var handoffLive = ""
    var handoffNavigation: UInt = 0
    // p4checks: the Open button's page live id, read before the press so the handoff can be
    // told apart.
    var openButtonLive = ""
    var targetFrame = NSRect(x: 200, y: 150, width: 720, height: 480)
    var savedFrame: LittleWindowFrame?
    var commandBarViaKey = false
    var openViaKey = false
    var details: [String: Any] = [:]
    var dragIndex = 0
    var dragFrame = NSRect.zero
    var dragDeadline: TimeInterval = 0
    var dragMoved = false
    let dragDelta = NSPoint(x: 40, y: -30)
    let dragHandover = NSPoint(x: 4, y: -3)
    static let dragNames = ["bar_gap_drag", "bar_address_drag", "copy_drag_keeps_frame"]

    func mark(_ name: String, _ value: Bool = true) {
        conditions[name] = value
        FileHandle.standardError.write(Data("ararat-trace: little-window \(name)=\(value)\n".utf8))
    }

    func checkLights(_ name: String, in window: NSWindow, bar: LittleWindowBarView) {
        window.layoutIfNeeded()
        window.update()
        let types: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]
        let frames = types.compactMap { type -> NSRect? in
            guard let button = window.standardWindowButton(type), button.window === window,
                  !button.isHiddenOrHasHiddenAncestor else { return nil }
            return bar.convert(button.bounds, from: button)
        }
        details[name] = frames.map { ["x": $0.midX, "y": $0.midY] }
        mark(name, frames.count == 3 && zip(frames, [CGFloat(19.5), 42.5, 65.5]).allSatisfy { frame, x in
            abs(frame.midX - x) <= 0.5 && abs(frame.midY - bar.bounds.midY) <= 0.5
        })
    }

    func wait(_ name: String, _ value: @autoclosure () -> String) {
        if waitName != name || waitCount % 20 == 0 {
            FileHandle.standardError.write(Data("ararat-trace: little-window wait=\(name) \(value())\n".utf8))
        }
        if waitName != name { waitName = name; waitCount = 0 }
        waitCount += 1
    }

    static func conditionNames(screen: Bool) -> [String] {
        names + (screen ? screens : [])
    }

    func diagnostics(screen: Bool) -> [String: Any] {
        let names = Self.conditionNames(screen: screen)
        var result: [String: Any] = ["conditions": Dictionary(uniqueKeysWithValues: names.map { ($0, conditions[$0] == true) }),
                                     "failed_conditions": names.filter { conditions[$0] != true },
                                     "wait": waitName, "images": images, "details": details]
        if screen { result["unverified"] = [
            "A Little Window with no extensions: the Extensions popover shows \"No extensions\"",
            "The hover and pressed fills (no cursor in the VM)",
        ] }
        return result
    }
}

@MainActor
extension Runtime {
    var checkNewTabMenuItem: NSMenuItem? {
        let file = NSApp.mainMenu?.item(withTag: 57326)?.submenu
        file?.update()
        return file?.item(withTag: 34014)
    }

    func littleWindowCheckDiagnostics(screen: Bool) -> [String: Any] {
        (littleWindowCheck ?? LittleWindowCheckState()).diagnostics(screen: screen)
    }

    func littleWindowCheckTick(_ host: any ARWindowHostAPI, screen: Bool) {
        if littleWindowCheck == nil { littleWindowCheck = LittleWindowCheckState() }
        guard let check = littleWindowCheck, !check.capturing else { return }
        let window = host.window()
        func wait(_ name: String) {
            check.wait(name, "phase=\(browserCheckPhase) key=\(window.isKeyWindow) little=\(littleWindows.count) shown=\(snapshot.shownSpaceId ?? "nil") selected=\(snapshot.selectedId ?? "nil") active=\(host.activeItemId() ?? "nil")")
        }
        func capture(_ target: NSWindow?, _ name: String) -> Bool {
            guard screen else { return true }
            guard let target else { return false }
            check.capturing = true
            defer { check.capturing = false }
            guard let path = promptScreenScreenshot(target, name: "little-window-\(name)", withoutShadow: true) else { return false }
            check.images[name] = path
            return true
        }
        if check.lastPhase != browserCheckPhase {
            check.lastPhase = browserCheckPhase
            check.phaseStart = browserCheckAttempts
        }
        func phaseTicks() -> Int { max(0, browserCheckAttempts - check.phaseStart) }
        func controller() -> LittleWindowController? { littleWindows.first }
        func popupWindow() -> NSWindow? { controller()?.window }
        func popupTab() -> (any ARTabAPI)? {
            (controller()?.popup.host?.tabs() as? [any ARTabAPI])?.first
        }
        func row(_ id: String) -> Row? {
            snapshot.spaces.flatMap { $0.today + $0.pinned + $0.favorites }.first { $0.id == id }
        }
        func failTimedOutStep(_ name: String) {
            check.details["\(name)_timeout"] = CheckWindowWait.timeoutContext()
            check.mark(name, false)
        }
        func finish(timedOut: Bool = false) {
            var result = check.diagnostics(screen: screen)
            if timedOut { result["timeout"] = true }
            finishBrowserCheck(ok: (result["failed_conditions"] as? [String] ?? ["invalid"]).isEmpty,
                               values: result, keyWindowTimedOut: timedOut && CheckWindowWait.isWaitingForKeyWindow)
        }
        func key(_ code: UInt16, chars: String, flags: NSEvent.ModifierFlags, target: NSWindow? = nil) {
            guard let window = target ?? popupWindow(),
                  let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: flags,
                                               timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: window.windowNumber, context: nil,
                                               characters: chars, charactersIgnoringModifiers: chars,
                                               isARepeat: false, keyCode: code) else { return }
            NSApp.sendEvent(event)
        }

        switch browserCheckPhase {
        case 0:
            guard let port = promptFixturePort else { wait("fixture server"); return }
            check.pageURL = LittleWindowCheckState.fixtureURL(port: port)
            guard let row = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId })?.today.first,
                  let url = row.url, url.hasPrefix("data:") else {
                if phaseTicks() > 200 { check.mark("seed", false); finish(timedOut: true); return }
                wait("seed row"); return
            }
            if host.activeItemId() != row.id || snapshot.selectedId != row.id {
                if check.seedItem != row.id {
                    check.seedItem = row.id
                    adapter?.select(id: row.id, url: url)
                }
                wait("seed selection"); return
            }
            guard let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == row.id }),
                  !tab.isLoading, tab.navigationCount > 0, window.isVisible, CheckWindowWait.keyWindowReady(window.isKeyWindow) else {
                if phaseTicks() > 200 { check.mark("seed", false); finish(timedOut: true); return }
                wait("seed page"); return
            }
            check.seedItem = row.id
            check.originTabCount = host.tabs().count
            check.originURL = tab.url
            check.originNavigation = tab.navigationCount
            check.mark("seed")
            // The menu command, the same path the File > New Little Window item runs.
            openLittleWindow()
            browserCheckPhase = 1
        case 1:
            if !screen, let controller = controller(), controller.popup.host?.hasBrowser() == true,
               let popup = popupWindow(), !popup.isVisible {
                popup.makeKeyAndOrderFront(nil)
            }
            guard let controller = controller(), let popup = popupWindow(),
                  controller.popup.host?.hasBrowser() == true, popup.isVisible, CheckWindowWait.keyWindowReady(popup.isKeyWindow),
                  controller.model.destination != nil,
                  let tab = popupTab(), tab.url == "about:blank", !tab.isLoading else {
                if phaseTicks() > 300 { check.mark("window_created", false); finish(timedOut: true); return }
                check.details["window_wait"] = ["browser": controller()?.popup.host?.hasBrowser() == true,
                    "visible": popupWindow()?.isVisible == true, "key": popupWindow()?.isKeyWindow == true,
                    "destination": controller()?.model.destination?.id ?? "nil",
                    "url": popupTab()?.url ?? "nil", "loading": popupTab()?.isLoading ?? false]
                wait("little window"); return
            }
            let bar = controller.bar
            controller.popup.rootView.layoutSubtreeIfNeeded()
            let content = popup.contentView?.bounds ?? .zero
            let barFrame = bar.convert(bar.bounds, to: popup.contentView)
            let cardFrame = controller.popup.card.convert(controller.popup.card.bounds, to: popup.contentView)
            check.details["bar"] = ["height": barFrame.height, "width": barFrame.width, "content": content.width]
            check.details["card"] = ["minY": cardFrame.minY, "maxY": cardFrame.maxY, "barMinY": barFrame.minY]
            check.mark("window_created")
            check.checkLights("lights_centered", in: popup, bar: bar)
            check.mark("bar_geometry", abs(barFrame.height - LittleWindowMetrics.barHeight) <= 0.5
                       && abs(barFrame.width - content.width) <= 1
                       && abs(barFrame.maxY - content.maxY) <= 1
                       && abs(cardFrame.maxY - barFrame.minY) <= 1)
            let barColor = bar.layer?.backgroundColor.flatMap { NSColor(cgColor: $0) }
            let radius = controller.popup.rootView.layer?.cornerRadius ?? 0
            check.details["colour"] = barColor.map { "\($0.redComponent),\($0.greenComponent),\($0.blueComponent)" } ?? "nil"
            check.details["radius"] = radius
            check.mark("dark_bar", barColor.map { abs($0.redComponent - 0x23 / 255) < 0.01 && abs($0.greenComponent - 0x23 / 255) < 0.01
                && abs($0.blueComponent - 0x27 / 255) < 0.01 } == true && abs(radius - LittleWindowMetrics.contentRadius) <= 0.5)
            check.mark("profile_chip", bar.checkProfileTitle == "Default" && controller.model.profiles.count >= 2)
            check.mark("open_disabled", !bar.checkOpenEnabled && bar.checkOpenTitle == "Open in Work")
            check.mark("default_destination", controller.model.destination?.title == "Work")
            check.mark("capture_bar", capture(popup, "bar"))
            bar.checkClickProfile()
            browserCheckPhase = 2
        case 2:
            guard let controller = controller(), let panel = controller.checkProfilePanel else {
                if phaseTicks() > 60 { failTimedOutStep("profile_menu"); browserCheckPhase = 3; return }
                wait("profile menu"); return
            }
            let titles = panel.checkRowTitles.map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "✓ ")) }
            check.details["profile_menu"] = titles
            check.mark("profile_menu", titles.contains("Default") && titles.contains("Profile 1") && titles.count >= 2)
            check.mark("capture_profile_menu", capture(panel.window, "profile-menu"))
            controller.closeMenus()
            browserCheckPhase = 3
        case 3:
            guard let controller = controller(), controller.checkProfilePanel == nil else {
                wait("profile menu closed"); return
            }
            controller.bar.checkClickChevron()
            browserCheckPhase = 4
        case 4:
            guard let controller = controller(), let panel = controller.checkSpacePanel else {
                if phaseTicks() > 60 { failTimedOutStep("space_menu"); browserCheckPhase = 5; return }
                wait("space menu"); return
            }
            let titles = panel.checkRowTitles.map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "✓ ")) }
            check.details["space_menu"] = titles
            check.mark("space_menu", Set(["Work", "Personal", "Reading"]).isSubset(of: Set(titles))
                       && !titles.contains(where: { $0.localizedCaseInsensitiveContains("most recent") }))
            check.mark("capture_space_menu", capture(panel.window, "space-menu"))
            panel.checkTypeSearch("per")
            browserCheckPhase = 5
        case 5:
            guard let controller = controller(), let panel = controller.checkSpacePanel else {
                if phaseTicks() > 60 { failTimedOutStep("space_search"); browserCheckPhase = 6; return }
                wait("space search"); return
            }
            let titles = panel.checkRowTitles.map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "✓ ")) }
            check.details["space_search"] = titles
            check.mark("space_search", titles == ["Personal"])
            controller.closeMenus()
            browserCheckPhase = 6
        case 6:
            guard controller() != nil else { wait("little window"); return }
            // ⌘L's real key path: the local monitor opens the bar at 504 pt.
            check.commandBarViaKey = true
            key(37, chars: "l", flags: .command)
            browserCheckPhase = 7
        case 7:
            if let controller = controller(), controller.checkCommandBarOpen, let width = controller.checkCommandBarWidth {
                let panelWindow = controller.checkCommandBar?.panel
                check.details["command_bar"] = ["width": width, "parent": panelWindow?.parent.map { $0 === controller.window } ?? false,
                                                "key": check.commandBarViaKey]
                check.mark("command_bar_key", check.commandBarViaKey)
                check.mark("command_bar_width", abs(width - LittleWindowMetrics.commandBarWidth) <= 0.5)
                check.mark("capture_command_bar", capture(panelWindow, "command-bar"))
                controller.checkTypeCommandBar(check.pageURL)
                controller.checkCommitCommandBar()
                browserCheckPhase = 8
                return
            }
            // The posted event may not reach a local monitor in the VM; the same action runs
            // directly and the key path stays a named failure.
            if phaseTicks() > 40, let controller = controller(), !controller.checkCommandBarOpen {
                check.commandBarViaKey = false
                controller.openCommandBar()
                return
            }
            wait("command bar")
        case 8:
            guard let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL, tab.navigationCount > 0 else {
                if phaseTicks() > 200 { check.mark("command_bar_navigates", false); finish(timedOut: true); return }
                wait("command bar navigation"); return
            }
            check.mark("command_bar_navigates")
            let originTab = (host.tabs() as? [any ARTabAPI])?.first { $0.itemId == check.seedItem }
            check.mark("origin_unchanged", originTab?.url == check.originURL && originTab?.navigationCount == check.originNavigation)
            guard let controller = controller() else { wait("little window"); return }
            controller.update()
            check.mark("open_enabled", controller.bar.checkOpenEnabled)
            if let popup = controller.window, !popup.isKeyWindow {
                let foreign = CheckWindowWait.foreignWindow()
                if foreign.isOnScreen, let owner = foreign.owner {
                    let title = foreign.title.flatMap { $0.isEmpty ? nil : $0 } ?? "unavailable"
                    check.details["foreign_foreground_window"] = ["owner": owner, "title": title]
                    check.wait("foreign foreground window before drag", "\(owner), title \(title)")
                    finish()
                    return
                }
            }
            check.newTabLive = tab.liveId
            key(37, chars: "l", flags: .command)
            browserCheckPhase = 41
        case 41:
            guard let presenter = controller()?.checkCommandBar, presenter.panel.isKeyWindow,
                  let editor = presenter.view.field.currentEditor() as? NSTextView else { wait("URL selection"); return }
            check.mark("edit_url_selected", editor.string == check.pageURL &&
                       editor.selectedRange() == NSRange(location: 0, length: check.pageURL.utf16.count))
            key(53, chars: "\u{1b}", flags: [], target: presenter.panel)
            browserCheckPhase = 42
        case 42, 44, 46:
            guard let controller = controller(), popupWindow()?.isKeyWindow == true, !controller.checkCommandBarOpen,
                  let item = checkNewTabMenuItem, let file = item.menu else { wait("New Tab menu"); return }
            if browserCheckPhase == 42 {
                key(17, chars: "t", flags: .command)
            } else if browserCheckPhase == 44 {
                check.mark("new_tab_escape", popupTab()?.url == check.pageURL && popupTab()?.liveId == check.newTabLive)
                guard item.isEnabled else { finish(); return }
                file.performActionForItem(at: file.index(of: item))
            } else {
                let oldKey = item.keyEquivalent
                let oldFlags = item.keyEquivalentModifierMask
                defer { item.keyEquivalent = oldKey; item.keyEquivalentModifierMask = oldFlags }
                let shortcut = KeyCombination(key: "j", command: true, control: true, option: true, shift: false)
                KeyBindingsModel.setCoreMenuShortcut(shortcut, on: item)
                key(38, chars: "j", flags: [.command, .control, .option])
            }
            browserCheckPhase += 1
        case 43, 45, 47:
            guard let controller = controller(), let presenter = controller.checkCommandBar, presenter.panel.isKeyWindow,
                  controller.checkCommandBarOpen else { wait("New Tab command bar"); return }
            let name = switch browserCheckPhase {
            case 43: "new_tab_empty"
            case 45: "new_tab_menu"
            default: "new_tab_remapped"
            }
            check.mark("origin_tabs_unchanged", check.conditions["origin_tabs_unchanged"] != false &&
                       host.tabs().count == check.originTabCount && host.activeItemId() == check.seedItem &&
                       snapshot.selectedId == check.seedItem)
            check.mark(name, controller.checkCommandBarFieldText == "" && presenter.panel.parent === controller.window &&
                       abs(presenter.panel.frame.width - LittleWindowMetrics.commandBarWidth) <= 0.5)
            if browserCheckPhase == 47 {
                controller.checkTypeCommandBar(check.pageURL + "&second")
                controller.checkCommitCommandBar()
            } else {
                key(53, chars: "\u{1b}", flags: [], target: presenter.panel)
            }
            browserCheckPhase += 1
        case 48:
            guard let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL + "&second", tab.canGoBack,
                  popupWindow()?.isKeyWindow == true else { wait("New Tab navigation"); return }
            check.mark("new_tab_navigates", tab.liveId == check.newTabLive)
            key(33, chars: "[", flags: .command)
            browserCheckPhase = 49
        case 49:
            guard let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL else { wait("New Tab back"); return }
            check.mark("new_tab_back", tab.liveId == check.newTabLive)
            browserCheckPhase = 28
        case 28:
            guard let controller = controller(), let popup = popupWindow(), CheckWindowWait.keyWindowReady(popup.isKeyWindow) else {
                wait("key little window for drag"); return
            }
            let canPost = CheckWindowWait.canPostHID()
            check.mark("drag_post_permission", canPost)
            guard canPost else { finish(); return }
            let bar = controller.bar
            controller.popup.rootView.layoutSubtreeIfNeeded()
            let frames = bar.checkButtonFrames
            guard let address = frames["address"], let copy = frames["copy"] else { finish(); return }
            let points = [NSPoint(x: bar.bounds.midX, y: bar.bounds.maxY - 8),
                          NSPoint(x: address.midX, y: address.midY),
                          NSPoint(x: copy.midX, y: copy.midY)]
            let targets = points.map { bar.hitTest(bar.convert($0, to: bar.superview)) }
            check.mark("drag_regions", targets[0] === bar && targets[1] is NSButton && targets[2] is NSControl
                       && check.conditions["drag_regions"] != false)
            check.dragFrame = popup.frame
            let start = popup.convertPoint(toScreen: bar.convert(points[check.dragIndex], to: nil))
            let midway = NSPoint(x: start.x + check.dragHandover.x, y: start.y + check.dragHandover.y)
            let end = NSPoint(x: start.x + check.dragDelta.x, y: start.y + check.dragDelta.y)
            let neutral = popup.convertPoint(toScreen: NSPoint(x: popup.frame.width / 2, y: 60))
            let visible = popup.screen?.visibleFrame ?? .zero
            let inside = [start, midway, end, neutral].allSatisfy { visible.contains($0) }
            check.mark("drag_points_inside_screen", inside && check.conditions["drag_points_inside_screen"] != false)
            guard inside else { finish(); return }
            let screenHeight = NSScreen.screens.first?.frame.height ?? 0
            func cg(_ point: NSPoint) -> CGPoint { CGPoint(x: point.x, y: screenHeight - point.y) }
            let startCG = cg(start), midwayCG = cg(midway), endCG = cg(end), neutralCG = cg(neutral)
            func post(_ type: CGEventType, _ point: CGPoint, from previous: CGPoint? = nil) {
                if let event = WindowDragCheckState.mouseEvent(type, at: point, from: previous) {
                    CheckWindowWait.postHID(event)
                }
            }
            let gap = max(0.9, NSEvent.doubleClickInterval + 0.3)
            post(.mouseMoved, neutralCG)
            DispatchQueue.main.asyncAfter(deadline: .now() + gap) { post(.leftMouseDown, startCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.15) { post(.leftMouseDragged, midwayCG, from: startCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.30) { post(.leftMouseDragged, endCG, from: midwayCG) }
            DispatchQueue.main.asyncAfter(deadline: .now() + gap + 0.45) { post(.leftMouseUp, endCG) }
            check.dragDeadline = ProcessInfo.processInfo.systemUptime + gap + 0.9
            browserCheckPhase = 29
        case 29:
            guard ProcessInfo.processInfo.systemUptime >= check.dragDeadline else { wait("posted drag"); return }
            guard let popup = popupWindow() else { wait("drag window"); return }
            let after = popup.frame
            let full = NSPoint(x: check.dragFrame.minX + check.dragDelta.x, y: check.dragFrame.minY + check.dragDelta.y)
            let handed = NSPoint(x: full.x - check.dragHandover.x, y: full.y - check.dragHandover.y)
            let moved = after.size == check.dragFrame.size &&
                ((abs(after.minX - full.x) <= 2 && abs(after.minY - full.y) <= 2) ||
                 (abs(after.minX - handed.x) <= 3 && abs(after.minY - handed.y) <= 3))
            let name = LittleWindowCheckState.dragNames[check.dragIndex]
            check.mark(name, check.dragIndex < 2 ? moved : check.dragMoved && after == check.dragFrame)
            if check.dragIndex < 2 { check.dragMoved = check.dragMoved || moved }
            check.details[name] = ["before": NSStringFromRect(check.dragFrame), "after": NSStringFromRect(after),
                                   "expected": NSStringFromPoint(full), "expected_from_hand_over": NSStringFromPoint(handed)]
            popup.setFrame(check.dragFrame, display: false)
            check.dragIndex += 1
            browserCheckPhase = check.dragIndex < LittleWindowCheckState.dragNames.count ? 28 : 30
        case 30:
            guard let controller = controller() else { wait("little window"); return }
            var announcements: [String] = []
            controller.checkToastAnnouncement = { announcements.append($0) }
            controller.bar.checkClickCopy()
            controller.checkToastAnnouncement = nil
            controller.popup.rootView.layoutSubtreeIfNeeded()
            check.mark("copy_link", NSPasteboard.general.string(forType: .string) == check.pageURL
                       && controller.checkToastVisible && controller.checkToastMessage == "Link copied")
            let frame = controller.checkToastFrame
            let card = controller.popup.card.frame
            let icon = controller.checkToastIcon
            let iconSize = icon.map { $0.alignmentRect(forFrame: $0.frame).size }
            check.mark("copy_toast_geometry", frame.height == 40 && iconSize == NSSize(width: 14, height: 14)
                       && card.contains(frame) && abs(card.midX - frame.midX) < 1 && abs(frame.minY - card.minY - 16) < 1)
            check.mark("copy_toast_announcement", announcements == ["Link copied"] && icon?.isAccessibilityHidden() == true)
            if screen {
                let popup = controller.window
                popup?.displayIfNeeded()
                CATransaction.flush()
                check.mark("capture_copy_toast", capture(popup, "copy-toast"))
            }
            controller.bar.checkClickExtensions()
            browserCheckPhase = 9
        case 9:
            guard let controller = controller(), let panel = controller.checkExtensionPanel else {
                if phaseTicks() > 60 { failTimedOutStep("extensions_button"); browserCheckPhase = 10; return }
                wait("extensions popover"); return
            }
            check.mark("extensions_button")
            check.details["extension_items"] = panel.checkItems
            // Why not accept an empty list: this run loads the windows fixture and must exercise its action.
            let items = panel.checkItems
            FileHandle.standardError.write(Data("ararat-trace: little-window extension fixture=engine/ararat/test_extensions/windows profile=\(controller.popup.host?.profileDirectory() ?? "nil") popup_actions=\(items) origin_actions=\(host.extensionActions(withIconSize: 16).count)\n".utf8))
            check.mark("extension_fixture", !items.isEmpty)
            if let first = items.first {
                let before = controller.checkActions["extension_action"] ?? 0
                panel.checkClick(first)
                check.mark("extension_row", (controller.checkActions["extension_action"] ?? 0) == before + 1)
                FileHandle.standardError.write(Data("ararat-trace: little-window extension row \(first) action ran\n".utf8))
            } else {
                check.mark("extension_row", false)
            }
            controller.closeMenus()
            // The frame survives a reopen: set one, close, reopen from the menu command.
            if let window = popupWindow() {
                window.setFrame(check.targetFrame, display: true)
                check.checkLights("lights_after_resize", in: window, bar: controller.bar)
                let title = window.title
                window.title = title + " (check)"
                check.checkLights("lights_after_title", in: window, bar: controller.bar)
                window.title = title
                let frame = window.frame
                check.details["set_frame"] = ["x": frame.minX, "y": frame.minY, "width": frame.width, "height": frame.height]
                controller.saveFrame()
            }
            browserCheckPhase = 10
            DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { [weak self] in
                self?.littleWindows.first?.close()
            }
        case 10:
            guard littleWindows.isEmpty else { wait("little window closed"); return }
            guard snapshot.archive.contains(where: { $0.url == check.pageURL }) else { wait("Little Window archive entry"); return }
            check.mark("close_archived")
            guard let adapter = workspace else { wait("adapter"); return }
            adapter.littleWindowFrame { [weak self] result in
                guard let self, let check = self.littleWindowCheck else { return }
                check.savedFrame = (try? result.get()) ?? nil
                let saved = check.savedFrame
                var details: [String: Any] = [:]
                if let saved { details = ["x": saved.x, "y": saved.y, "width": saved.width, "height": saved.height] }
                check.details["saved_frame"] = details
                let matches = saved.map { abs($0.width - check.targetFrame.width) <= 1 && abs($0.height - check.targetFrame.height) <= 1 } ?? false
                check.mark("frame_saved", matches)
                self.openLittleWindow()
                self.browserCheckPhase = 11
            }
        case 11:
            guard let controller = controller(), let window = popupWindow(), controller.popup.host?.hasBrowser() == true else {
                if phaseTicks() > 300 { check.mark("frame_remembered", false); finish(timedOut: true); return }
                wait("reopened little window"); return
            }
            let saved = check.savedFrame
            check.details["reopened_frame"] = ["x": window.frame.minX, "y": window.frame.minY,
                                               "width": window.frame.width, "height": window.frame.height]
            check.mark("frame_remembered", saved.map { frame in
                abs(window.frame.width - frame.width) <= 1 && abs(window.frame.height - frame.height) <= 1
            } == true)
            // Navigate the reopened window to the check page through the command bar.
            controller.openCommandBar()
            browserCheckPhase = 12
        case 12:
            guard let controller = controller(), controller.checkCommandBarOpen else { wait("command bar"); return }
            controller.checkTypeCommandBar(check.pageURL)
            controller.checkCommitCommandBar()
            browserCheckPhase = 13
        case 13:
            guard let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL else {
                if phaseTicks() > 200 { check.mark("open_in", false); finish(timedOut: true); return }
                wait("reopened page"); return
            }
            check.handoffLive = tab.liveId
            check.handoffNavigation = tab.navigationCount
            // ⌘O's real key path.
            check.openViaKey = true
            key(31, chars: "o", flags: .command)
            browserCheckPhase = 14
        case 14:
            if let controller = controller(), !littleWindows.isEmpty, phaseTicks() > 40 {
                // The posted event may not reach a local monitor in the VM; the same action runs
                // directly and the key path stays a named failure.
                check.openViaKey = false
                controller.performOpenIn()
            }
            guard littleWindows.isEmpty, let openedIn = littleWindowCheckController?.checkOpenedIn,
                  let todayRow = row(openedIn.item) else {
                if phaseTicks() > 300 { check.mark("open_in", false); finish(timedOut: true); return }
                wait("open in destination row"); return
            }
            check.mark("open_key", check.openViaKey)
            let tab = (host.tabs() as? [any ARTabAPI])?.first { $0.liveId == check.handoffLive }
            let tabsWithLive = (host.tabs() as? [any ARTabAPI])?.filter { $0.liveId == check.handoffLive } ?? []
            var mapped: String?
            if let adapter {
                mapped = adapter.session.queue.sync { adapter.session.store?.liveTab(item: openedIn.item) }
            }
            var details: [String: Any] = [:]
            details["space"] = openedIn.space
            details["item"] = openedIn.item
            details["row"] = todayRow.url ?? ""
            details["same_live"] = tab != nil
            details["handoff_live"] = check.handoffLive
            details["tabs_with_live"] = tabsWithLive.count
            details["mapped_live"] = mapped ?? "nil"
            details["navigation"] = tab.map { Int($0.navigationCount) } ?? -1
            details["shown"] = snapshot.shownSpaceId ?? ""
            check.details["open_in"] = details
            check.mark("open_in", todayRow.url == check.pageURL && snapshot.shownSpaceId == openedIn.space)
            // L2: the live tab is the only tab with that id, and the core maps the row to it.
            check.mark("handoff_live", tab != nil && tabsWithLive.count == 1
                       && mapped == check.handoffLive)
            // A moved tab is a new ARTab wrapper in the destination, so its own navigation
            // count starts at zero: any count there would be a navigation the app made (the
            // reload this check rules out). The live id proves it is the same contents.
            check.mark("handoff_no_reload", tab != nil && tab?.navigationCount == 0
                       && check.handoffNavigation > 0)
            check.mark("window_closed", littleWindows.isEmpty)
            browserCheckPhase = 15
        case 15:
            // The ⌄ menu picks a destination for this page only: a third Little Window lands in
            // Reading through the menu's search.
            guard let row = snapshot.spaces.flatMap({ $0.today }).first(where: { $0.url == check.pageURL }),
                  let url = row.url else { wait("first handoff row"); return }
            openLittleWindow(url: url)
            browserCheckPhase = 16
        case 16:
            guard let controller = controller(), let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL else {
                if phaseTicks() > 300 { check.mark("menu_handoff", false); finish(timedOut: true); return }
                wait("third little window"); return
            }
            if !screen, let popup = controller.window, !popup.isVisible {
                popup.makeKeyAndOrderFront(nil)
            }
            controller.bar.checkClickChevron()
            browserCheckPhase = 17
        case 17:
            guard let controller = controller(), let panel = controller.checkSpacePanel else {
                if phaseTicks() > 60 { check.mark("menu_destination", false); finish(timedOut: true); return }
                wait("space menu"); return
            }
            panel.checkTypeSearch("read")
            browserCheckPhase = 18
        case 18:
            guard let controller = controller(), let panel = controller.checkSpacePanel else { wait("space search"); return }
            let titles = panel.checkRowTitles.map { $0.trimmingCharacters(in: CharacterSet(charactersIn: "✓ ")) }
            check.mark("menu_destination", titles == ["Reading"])
            check.handoffLive = popupTab()?.liveId ?? ""
            check.handoffNavigation = popupTab()?.navigationCount ?? 0
            panel.checkClickRow(controller.model.filteredSpaces.first(where: { $0.title == "Reading" })?.id ?? "")
            browserCheckPhase = 19
        case 19:
            guard littleWindows.isEmpty, let opened = littleWindowCheckController?.checkOpenedIn,
                  let todayRow = row(opened.item) else {
                if phaseTicks() > 300 { check.mark("menu_handoff", false); finish(timedOut: true); return }
                wait("menu handoff destination row"); return
            }
            let reading = snapshot.spaces.first { $0.title == "Reading" }
            let tab = (host.tabs() as? [any ARTabAPI])?.first { $0.liveId == check.handoffLive }
            let tabsWithLive = (host.tabs() as? [any ARTabAPI])?.filter { $0.liveId == check.handoffLive } ?? []
            var mapped: String?
            if let adapter {
                mapped = adapter.session.queue.sync { adapter.session.store?.liveTab(item: opened.item) }
            }
            var details: [String: Any] = [:]
            details["space"] = opened.space
            details["reading"] = reading?.id ?? ""
            details["row"] = todayRow.url ?? ""
            details["live"] = tab != nil
            details["handoff_live"] = check.handoffLive
            details["tabs_with_live"] = tabsWithLive.count
            details["mapped_live"] = mapped ?? "nil"
            details["navigation"] = tab.map { Int($0.navigationCount) } ?? -1
            check.details["menu_handoff"] = details
            check.mark("menu_handoff", opened.space == reading?.id && todayRow.url == check.pageURL
                       && tab != nil && tab?.navigationCount == 0
                       && tabsWithLive.count == 1 && mapped == check.handoffLive)
            // The profile switch: the Little Window reopens in the chosen profile and the
            // origin window keeps its own profile (H1).
            openLittleWindow(url: check.pageURL)
            browserCheckPhase = 20
        case 20:
            guard let controller = controller(), let tab = popupTab(), !tab.isLoading,
                  tab.url == check.pageURL else {
                if phaseTicks() > 300 { check.mark("profile_switch", false); finish(timedOut: true); return }
                wait("fourth little window"); return
            }
            if !screen, let popup = controller.window, !popup.isVisible {
                popup.makeKeyAndOrderFront(nil)
            }
            controller.bar.checkClickProfile()
            browserCheckPhase = 21
        case 21:
            guard let controller = controller(), let panel = controller.checkProfilePanel else {
                if phaseTicks() > 60 { check.mark("profile_switch", false); finish(timedOut: true); return }
                wait("profile menu"); return
            }
            let originProfile = host.profileDirectory()
            let before = littleWindows.count
            panel.checkClickRow("Profile 1")
            check.details["profile_switch"] = ["origin_before": originProfile, "windows_before": before]
            browserCheckPhase = 22
        case 22:
            // The old window stays until the new one exists; then only the Profile 1 one is left
            // and the origin window still shows Default.
            guard let controller = controller(), controller.profileName == "Profile 1",
                  let tab = popupTab(), !tab.isLoading, tab.url == check.pageURL,
                  littleWindows.count == 1 else {
                if phaseTicks() > 400 {
                    let names = littleWindows.map(\.profileName)
                    check.details["profile_switch_after"] = ["windows": names, "origin": host.profileDirectory()]
                    check.mark("profile_switch", false)
                    finish(timedOut: true)
                    return
                }
                wait("profile switch"); return
            }
            var details = check.details["profile_switch"] as? [String: Any] ?? [:]
            details["origin_after"] = host.profileDirectory()
            details["new_profile"] = controller.profileName
            details["windows_after"] = littleWindows.count
            details["url"] = tab.url
            check.details["profile_switch"] = details
            check.mark("profile_switch", host.profileDirectory() == "Default"
                       && controller.profileName == "Profile 1" && tab.url == check.pageURL)
            if screen {
                controller.bar.checkClickExtensions()
                browserCheckPhase = 34
            } else {
                browserCheckPhase = 36
            }
        case 34:
            guard let controller = controller(), let panel = controller.checkExtensionPanel,
                  let id = panel.checkItems.first else {
                if phaseTicks() > 60 { finish(timedOut: true); return }
                wait("Profile 1 extension"); return
            }
            check.manageURL = "chrome://extensions/?id=" + id
            guard panel.checkManage(id) else { finish(); return }
            controller.closeMenus()
            browserCheckPhase = 35
        case 35:
            guard let page = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.url == check.manageURL }),
                  let item = page.itemId, let space = snapshot.spaces.first(where: { space in
                      space.today.contains { $0.id == item }
                  }) else {
                if phaseTicks() > 120 { finish(timedOut: true); return }
                wait("extension management tab"); return
            }
            check.details["manage_extension_profile"] = ["url": page.url, "space": space.id,
                                                        "profile": space.profileName, "host": host.profileDirectory()]
            check.mark("manage_extension_profile", space.profileName == "Profile 1"
                       && host.profileDirectory() == "Profile 1" && snapshot.shownSpaceId == space.id
                       && popupTab()?.url == check.pageURL)
            browserCheckPhase = 36
        case 36:
            guard let controller = controller(), let tab = popupTab() else { finish(); return }
            // p4checks: the bar's own Open button (onOpen → performOpenIn), not ⌘O's monitor.
            check.openButtonLive = tab.liveId
            FileHandle.standardError.write(Data("ararat-trace: little-window press the Open button \(controller.bar.checkOpenTitle)\n".utf8))
            guard controller.bar.checkOpenEnabled else {
                check.mark("open_button", false); finish(); return
            }
            controller.bar.checkClickOpen()
            browserCheckPhase = 23
        case 23:
            guard littleWindows.isEmpty, let opened = littleWindowCheckController?.checkOpenedIn,
                  let todayRow = row(opened.item) else {
                if phaseTicks() > 300 { check.mark("open_button", false); finish(timedOut: true); return }
                wait("open button destination row"); return
            }
            let tab = (host.tabs() as? [any ARTabAPI])?.first { $0.liveId == check.openButtonLive }
            check.details["open_button"] = ["space": opened.space, "item": opened.item,
                                            "url": todayRow.url ?? "",
                                            "live": tab != nil,
                                            "navigation": tab.map { Int($0.navigationCount) } ?? -1]
            check.mark("open_button", todayRow.url == check.pageURL && tab != nil
                       && tab?.navigationCount == 0)
            check.archiveCountBeforePlaceholder = snapshot.archive.count
            openLittleWindow()
            browserCheckPhase = 24
        case 24:
            guard let controller = controller(), let tab = popupTab(), tab.url == "about:blank", !tab.isLoading else { wait("placeholder window"); return }
            controller.close()
            browserCheckPhase = 25
        case 25:
            guard littleWindows.isEmpty else { wait("placeholder closed"); return }
            browserCheckPhase = 26
            workspace?.snapshot { [weak self] result in
                guard let self, case .success(let current) = result else { return }
                self.showResult(.success(current))
                check.mark("placeholder_not_archived", current.archive.count == check.archiveCountBeforePlaceholder)
                self.browserCheckPhase = 27
            }
        case 27:
            guard screen else { finish(); return }
            do {
                if littleWindows.isEmpty {
                    try "Little Window".write(to: check.document, atomically: true, encoding: .utf8)
                    check.priorEditors = check.editors.map(\.processIdentifier)
                }
                try check.open("TextEdit", check.document.path)
                browserCheckPhase = 31
            } catch {
                check.details["open_error"] = error.localizedDescription
                finish()
            }
        case 31:
            guard let app = NSWorkspace.shared.frontmostApplication, app.bundleIdentifier == "com.apple.TextEdit",
                  LittleWindowFront.stack().first?.pid == app.processIdentifier else { wait("TextEdit in front"); return }
            check.textEditPID = app.processIdentifier
            if check.externalCount == 4 {
                guard let existing = littleWindows.last?.window, !NSApp.isActive,
                      check.clickPage(existing) else { wait("exposed inactive Little Window"); return }
                browserCheckPhase = 39
                return
            }
            guard !openingExternalURL, externalURLs.isEmpty else { wait("idle external URL queue"); return }
            do {
                check.externalCount += 1
                openingExternalURL = check.externalCount > 2
                try check.open(Bundle.main.bundlePath, check.pageURL + "&front=\(check.externalCount)")
                browserCheckPhase = openingExternalURL ? 37 : 32
            } catch {
                check.details["open_error"] = error.localizedDescription
                finish()
            }
        case 32:
            guard littleWindows.count == check.externalCount, let latest = littleWindows.last,
                  latest.initialURL == check.pageURL + "&front=\(littleWindows.count)",
                  let new = latest.window else { wait("external Little Window"); return }
            if check.externalCount > 2 {
                guard !openingExternalURL, externalURLs.isEmpty else { wait("external URL completion"); return }
                let name = check.externalCount == 3 ? "external_after_click" : "external_after_key"
                guard let existing = check.inputWindow else {
                    check.details["\(name)_error"] = "missing input window"
                    finish()
                    return
                }
                let sample = check.stackSample(existing, new: new)
                guard let matched = check.observeStack(sample, stage: name) else { wait(name); return }
                check.mark(name, matched)
                if check.externalCount == 4, let visible = new.screen?.visibleFrame {
                    new.setFrameOrigin(visible.origin)
                }
                browserCheckPhase = 27
                return
            }
            guard new.isKeyWindow else { wait("external Little Window"); return }
            check.readOrderAfter = ProcessInfo.processInfo.systemUptime + 3
            browserCheckPhase = 33
        case 33:
            guard ProcessInfo.processInfo.systemUptime >= check.readOrderAfter else { return }
            if littleWindows.count == 1 { browserCheckPhase = 27; return }
            guard littleWindows.count == 2, let first = littleWindows.first?.window,
                  let second = littleWindows.last?.window else { finish(); return }
            let stack = LittleWindowFront.stack()
            let numbers = stack.map(\.number)
            let editor = stack.firstIndex { $0.pid == check.textEditPID }
            check.details["external_stack"] = ["front_to_back": numbers, "first": first.windowNumber,
                                               "second": second.windowNumber, "text_edit_index": editor ?? -1] as [String: Any]
            if let editor, let old = numbers.firstIndex(of: first.windowNumber),
               let new = numbers.firstIndex(of: second.windowNumber) {
                check.mark("external_window_order", new < editor && editor < old)
            }
            check.mark("external_window_key", NSApp.isActive && second.isKeyWindow)
            browserCheckPhase = 27
        case 37:
            guard let entry = externalURLs.first, let existing = littleWindows.last?.window,
                  NSApp.isActive else { wait("queued external URL"); return }
            let click = check.externalCount == 3
            let stage = click ? "before_click" : "before_key"
            check.details["\(stage)_candidate"] = entry.candidate?.pid ?? -1
            guard entry.url == check.pageURL + "&front=\(check.externalCount)",
                  let candidate = entry.candidate, candidate.pid == check.textEditPID,
                  Launcher.littleWindowFront.canRestore(candidate, active: NSApp.isActive) else { finish(); return }
            guard check.inFrontOfEditor(existing, stage: stage) else {
                check.details["\(stage)_forced"] = true
                existing.makeKeyAndOrderFront(nil)
                wait(stage)
                return
            }
            check.inputWindow = existing
            check.pendingCandidate = candidate
            check.receivedInput = false
            check.inputMonitor = NSEvent.addLocalMonitorForEvents(matching: click ? .leftMouseDown : .keyDown) { event in
                if event.window === existing && (click || event.keyCode == 124) { check.receivedInput = true }
                return event
            }
            if click {
                guard check.clickPage(existing) else { finish(); return }
            } else {
                for down in [true, false] {
                    guard let event = CGEvent(keyboardEventSource: nil, virtualKey: 124, keyDown: down) else { finish(); return }
                    CheckWindowWait.postHID(event)
                }
            }
            browserCheckPhase = 38
        case 38:
            guard check.receivedInput else { wait("input in existing Little Window"); return }
            check.stopMonitoring()
            guard let candidate = check.pendingCandidate, NSApp.isActive else { finish(); return }
            check.mark(check.externalCount == 3 ? "click_cancelled_restore" : "key_cancelled_restore",
                       !Launcher.littleWindowFront.canRestore(candidate, active: true))
            guard let existing = check.inputWindow,
                  check.inFrontOfEditor(existing, stage: "before_route_\(check.externalCount)") else { finish(); return }
            openingExternalURL = false
            browserCheckPhase = 32
            openNextExternalURL()
        case 39:
            guard let existing = littleWindows.last?.window,
                  check.inFrontOfEditor(existing, stage: "click_activation") else { wait("click activation"); return }
            check.mark("click_activation")
            check.inputWindow = existing
            browserCheckPhase = 40
            newLittleWindow(nil)
        case 40:
            guard littleWindows.count == check.externalCount + 1,
                  let existing = check.inputWindow,
                  let new = littleWindows.last?.window, new.isKeyWindow else { wait("in-app Little Window"); return }
            guard let matched = check.observeStack(check.stackSample(existing, new: new), stage: "in_app_window_order")
            else { wait("in-app Little Window order"); return }
            check.mark("in_app_window_order", matched)
            finish()
        default:
            break
        }
    }

    /// The last Little Window the check opened (the list is empty once it closes).
    var littleWindowCheckController: LittleWindowController? { lastLittleWindow }
}
