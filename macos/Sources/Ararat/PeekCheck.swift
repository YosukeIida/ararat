import AppKit
import AraratEngineAPI
import AraratKit

@MainActor
final class PeekCheck {
    nonisolated static let mode = "peek"

    private struct CheckError: Error {
        let description: String
    }

    private let host: any ARWindowHostAPI
    private var focusWaits: [[String: Any]] = []
    private var focusAtTimeout: [String: Any]?
    private var keyWindowTimedOut = false

    private init(host: any ARWindowHostAPI) {
        self.host = host
    }

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI) async {
        await PeekCheck(host: host).run(runtime)
    }

    private func run(_ runtime: Runtime) async {
        var conditions: [String: Bool] = [:]
        var errorMessage: String?
        var inactivePinnedSplitClick: String?
        defer {
            runtime.finishBrowserCheck(ok: errorMessage == nil && !conditions.values.contains(false),
                                       values: ["conditions": conditions, "error": errorMessage as Any? ?? NSNull(),
                                                "inactive_pinned_split_click": inactivePinnedSplitClick as Any? ?? NSNull(),
                                                "focus_waits": focusWaits, "focus_at_timeout": focusAtTimeout as Any? ?? NSNull()],
                                       keyWindowTimedOut: keyWindowTimedOut)
        }
        do {
            let defaults = UserDefaults.standard
            let preferences = [PeekLinkPreferences.automatic, PeekLinkPreferences.shiftClick]
            let saved = preferences.map { defaults.object(forKey: $0) }
            defer {
                for (key, value) in zip(preferences, saved) { defaults.set(value, forKey: key) }
            }
            for key in preferences { defaults.set(true, forKey: key) }
            let fixture = try PromptFixtureServer()
            defer { fixture.stop() }
            let port = try await withCheckedThrowingContinuation { continuation in
                fixture.start { continuation.resume(with: $0) }
            }
            let base = "http://127.0.0.1:\(port)/peek/"
            let remote = "http://localhost:\(port)/peek/"
            let sourceURL = base + "source"
            let otherURL = "about:blank?peek-switch"
            let source = try await create(sourceURL, in: runtime)
            let other = try await create(otherURL, in: runtime)
            let initialRows = Set((host.tabs() as? [any ARTabAPI] ?? []).map(\.liveId))

            let sourceTab = try await select(source, url: sourceURL, in: runtime)
            try await focusSourceInput(sourceTab, milestone: "source input")
            try click(sourceTab.view, y: 70, flags: .shift)
            try await wait("Shift-click preview loaded") {
                runtime.peek.checkPresented?.url == base + "shift" &&
                    runtime.peek.checkPresented?.title == "peek-preview::0:visible" &&
                    runtime.peek.checkPresented?.readyForFocus == true
            }
            let live = runtime.peek.checkPresented?.liveId
            conditions["shift_click"] = sourceTab.url == sourceURL &&
                Set((host.tabs() as? [any ARTabAPI] ?? []).map(\.liveId)).isSubset(of: initialRows.union([sourceTab.liveId]))
            try click(runtime.peek.checkPresented?.view, y: 25)
            try key("k", code: 40, in: host.window())
            let formAndScroll = "peek-preview:k:420:visible"
            try await wait("preview form and scroll") { runtime.peek.checkPresented?.title == formAndScroll }

            _ = try await select(other, url: otherURL, in: runtime)
            try await wait("hidden preview") { runtime.peek.checkPresented == nil }
            conditions["hidden"] = true
            _ = try await select(source, url: sourceURL, in: runtime)
            try await wait("same preview after switch") {
                runtime.peek.checkPresented?.liveId == live && runtime.peek.checkPresented?.title == formAndScroll
            }
            conditions["retained_form_and_scroll"] = true
            try await wait("unpromoted regular history") {
                await host.queryHistory("peek").contains { $0["url"] as? String == base + "shift" }
            }
            conditions["regular_history_before_promotion"] = true

            runtime.peek.checkOpenAsTab()
            try await wait("promotion at the top of Today") {
                guard let space = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId }),
                      let first = space.today.first, first.url == base + "shift", host.activeItemId() == first.id,
                      space.today.filter({ $0.url == first.url }).count == 1 else { return false }
                let matches = tabs(host).filter { $0.itemId == first.id || $0.liveId == live }
                guard matches.count == 1, let promoted = matches.first, promoted.itemId == first.id else { return false }
                return promoted.liveId == live && promoted.url == base + "shift" && !promoted.isLoading &&
                    promoted.title == formAndScroll &&
                    runtime.peek.checkPresented == nil && space.today.contains { $0.id == source }
            }
            conditions["open_as_tab_same_page"] = true

            try await pinSource(source, in: runtime)
            let pinnedTab = try await select(source, url: sourceURL, in: runtime)
            try await focusSourceInput(pinnedTab, milestone: "pinned source input")
            try click(pinnedTab.view, y: 110)
            try await waitForFocus("automatic Peek takes source focus", tab: { pinnedTab }) {
                runtime.peek.checkPresented?.url == remote + "automatic" &&
                    Self.fixtureFocus(pinnedTab.title).documentHasFocus == false
            }
            conditions["cross_site_from_pin"] = true
            try key("\u{1b}", code: 53, in: host.window())
            try await waitForFocus("Esc restores source focus", tab: { pinnedTab }) {
                runtime.peek.checkPresented == nil && host.activeItemId() == source &&
                    pinnedTab.url == sourceURL && Self.fixtureControlHasFocus(pinnedTab)
            }
            conditions["escape_and_focus"] = true

            try click(pinnedTab.view, y: 110)
            try await wait("reopen from pinned source") { runtime.peek.checkPresented?.title.hasPrefix("peek-preview") == true }
            weak let retained = runtime.peek.checkPresented as AnyObject?
            _ = try await select(other, url: otherURL, in: runtime)
            try await wait("parked preview before source archive") { runtime.peek.checkPresented == nil && retained != nil }
            runtime.adapter?.close(id: source, archive: true)
            try await wait("hidden preview released on archive") {
                retained == nil && runtime.snapshot.archive.contains { $0.url == sourceURL }
            }
            conditions["source_archive_releases_preview"] = true

            try await checkRoutes(runtime, fixtureServer: fixture, base: base, remote: remote, conditions: &conditions)
            let split = try await checkHandoffAndPresentation(runtime, base: base, conditions: &conditions)

            host.checkNewIncognitoWindow()
            try await wait("private workspace window") { runtime.children.contains { $0.isPrivateWindow && $0.hasUsableHost } }
            guard let child = runtime.children.first(where: { $0.isPrivateWindow && $0.hasUsableHost }),
                  let privateHost = child.host else { throw CheckError(description: "Missing private host") }
            let privateURL = sourceURL + "?private=1"
            let privateItem = try await create(privateURL, in: child)
            let privateTab = try await select(privateItem, url: privateURL, in: child)
            let privateWindow = privateHost.window()
            let privateFocus = { self.focusSnapshot(window: privateWindow, tab: privateTab) }
            try await waitForFocus("private key window", window: { privateWindow }, tab: { privateTab })
            try click(privateTab.view, y: 70, flags: .shift)
            try await wait("private Peek load", onTimeout: privateFocus) {
                child.peek.checkPresented?.url == base + "private" &&
                    child.peek.checkPresented?.title.hasPrefix("peek-preview") == true
            }
            let privateHistory = await privateHost.queryHistory("peek")
            let regularHistory = await host.queryHistory("peek")
            conditions["private_peek_has_no_history"] = privateHistory.isEmpty &&
                !regularHistory.contains { $0["url"] as? String == base + "private" }
            try key("\u{1b}", code: 53, in: privateWindow)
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

    private func checkRoutes(_ runtime: Runtime, fixtureServer: PromptFixtureServer, base: String, remote: String,
                             conditions: inout [String: Bool]) async throws {
        let window = host.window()
        func fixture(_ name: String, pin: Bool = true) async throws -> any ARTabAPI {
            let url = base + "route?case=" + name
            let id = try await create(url, in: runtime)
            if pin { try await pinSource(id, in: runtime) }
            let tab = try await select(id, url: url, in: runtime)
            try await waitForFocus("fixture \(name)", tab: { tab }) { tab.url == url }
            return tab
        }
        func open(_ url: String, from tab: any ARTabAPI, flags: NSEvent.ModifierFlags = []) async throws {
            let count = tabs(host).count
            let source = tab.url
            try click(tab.view, y: 70, flags: flags)
            try await wait("Peek \(url)") {
                runtime.peek.checkPresented?.url == url && runtime.peek.checkPresented?.readyForFocus == true
            }
            guard host.activeItemId() == tab.itemId, tab.url == source, tabs(host).count == count else {
                throw CheckError(description: "Peek changed the source or strip for \(url)")
            }
        }
        func dismiss() async throws {
            try key("\u{1b}", code: 53, in: window)
            try await wait("dismiss after route") { runtime.peek.checkPresented == nil }
        }
        func foreground(_ url: String, from tab: any ARTabAPI, flags: NSEvent.ModifierFlags) async throws {
            let original = tab.url
            let existing = Set(tabs(host).map(\.liveId))
            try click(tab.view, y: 70, flags: flags)
            try await wait("foreground tab for \(url)") {
                tabs(host).contains { !existing.contains($0.liveId) && $0.url == url &&
                    $0.itemId != nil && host.activeItemId() == $0.itemId }
            }
            guard runtime.peek.checkPresented == nil, tab.url == original else {
                throw CheckError(description: "Foreground tab changed its source or left a Peek")
            }
        }

        let blankCases: [(String, NSEvent.ModifierFlags)] = [("blank", []), ("shift-blank", .shift)]
        for (name, flags) in blankCases {
            let tab = try await fixture(name)
            try await open((flags.contains(.shift) ? base : remote) + name, from: tab, flags: flags)
            conditions[name] = true
            try await dismiss()
        }

        let keyboard = try await fixture("keyboard")
        try await waitForFocus("keyboard fixture rendered", tab: { keyboard }) {
            Self.fixtureFocus(keyboard.title).documentHasFocus != nil
        }
        try click(keyboard.view, y: 25)
        try await waitForFocus("link has keyboard focus", tab: { keyboard }) { Self.fixtureControlHasFocus(keyboard) }
        try key("\r", code: 36, in: window)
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
            try click(tab.view, y: 70)
            try await wait("ordinary navigation for \(name)") { !tab.isLoading && tab.url == expected }
            conditions[name + "_stays_in_source"] = runtime.peek.checkPresented == nil &&
                tabs(host).count == count && host.activeItemId() == tab.itemId
        }
        let command = try await fixture("command")
        let existing = Set(tabs(host).map(\.liveId))
        try click(command.view, y: 70, flags: .command)
        try await wait("Command-click background tab") {
            tabs(host).contains { !existing.contains($0.liveId) && $0.url == remote + "command" && $0.itemId != nil }
        }
        conditions["command_click_background"] = runtime.peek.checkPresented == nil &&
            host.activeItemId() == command.itemId && command.url == base + "route?case=command"

        let popupSource = try await fixture("popup")
        let popupCount = runtime.popups.count
        try click(popupSource.view, y: 70)
        try await wait("sized window.open popup with opener") {
            runtime.popups.count == popupCount + 1 &&
                runtime.popups.last?.host.map { tabs($0).contains { $0.title == "peek-popup:opener" } } == true
        }
        conditions["scripted_popup_with_opener"] = runtime.peek.checkPresented == nil && popupSource.url == base + "route?case=popup"
        runtime.popups.last?.host?.close()
        try await waitForFocus("popup closed and source window key", tab: { popupSource }) {
            runtime.popups.count == popupCount
        }

        try await open(base + "redirected", from: fixture("redirect"))
        conditions["redirect_stays_in_peek"] = true
        try await dismiss()

        let beforeUnload = try await fixture("beforeunload")
        try await open(base + "beforeunload", from: beforeUnload, flags: .shift)
        guard let guarded = runtime.peek.checkPresented else { throw CheckError(description: "Missing beforeunload page") }
        try click(guarded.view, y: 70)
        try await waitForFocus("beforeunload armed", tab: { beforeUnload }) { guarded.title == "peek-beforeunload:armed" }
        for accept in [false, true] {
            try key("\u{1b}", code: 53, in: window)
            try await wait("beforeunload dialog") { guarded.hasModalDialog }
            guard guarded.checkRespond(toBeforeUnload: accept) else { throw CheckError(description: "Could not answer beforeunload") }
            if !accept {
                try await waitForFocus("beforeunload cancelled", tab: { beforeUnload }) {
                    !guarded.hasModalDialog && !runtime.peek.checkClosing &&
                        runtime.peek.checkPresented?.liveId == guarded.liveId
                }
            }
        }
        try await wait("beforeunload confirmed") { runtime.peek.checkPresented == nil }
        conditions["beforeunload_cancel_and_confirm"] = true

        try await open(base + "close", from: fixture("close"), flags: .shift)
        try click(runtime.peek.checkPresented?.view, y: 70)
        try await wait("window.close dismisses Peek") { runtime.peek.checkPresented == nil }
        conditions["window_close_dismisses_peek"] = true

        let download = try await fixture("download")
        guard !host.prepareDownloadsCheckDirectory("standard").isEmpty else {
            throw CheckError(description: "Missing scratch download directory")
        }
        let attachment = base.replacingOccurrences(of: "/peek/", with: "/complete-download?peek=1")
        try click(download.view, y: 70, flags: .shift)
        try await wait("pending download in Peek") {
            runtime.peek.checkPresented?.url == attachment && fixtureServer.releasePeekDownload()
        }
        try await wait("download and blank Peek dismissal") {
            host.downloads().contains { $0["url"] as? String == attachment } &&
                runtime.peek.checkPresented == nil
        }
        conditions["download_dismisses_blank_peek"] = host.activeItemId() == download.itemId &&
            download.url == base + "route?case=download"

        let defaults = UserDefaults.standard
        defaults.set(false, forKey: PeekLinkPreferences.automatic)
        defaults.set(false, forKey: PeekLinkPreferences.shiftClick)
        let off = try await fixture("off-auto")
        try click(off.view, y: 70)
        try await wait("automatic setting off") { !off.isLoading && off.url == remote + "off-auto" }
        conditions["automatic_off"] = runtime.peek.checkPresented == nil && host.activeItemId() == off.itemId
        let shiftOff = try await fixture("off-shift")
        let childCount = runtime.children.count
        try click(shiftOff.view, y: 70, flags: .shift)
        try await wait("Shift setting off keeps Chromium's window disposition") {
            runtime.children.dropFirst(childCount).contains { child in
                child.host.map { tabs($0).contains { $0.url == remote + "off-shift" } } == true
            }
        }
        conditions["shift_off"] = runtime.peek.checkPresented == nil && shiftOff.url == base + "route?case=off-shift"
        for child in Array(runtime.children.dropFirst(childCount)) { child.host?.close() }
        try await waitForFocus("workspace key after child window closes", tab: { shiftOff })

        let menu = try await fixture("menu")
        runtime.watchLinkMenu(title: "Open Link in Peek")
        try click(menu.view, y: 70, right: true)
        try await wait("explicit context-menu Peek with both switches off") {
            runtime.peek.checkPresented?.url == base + "shift"
        }
        conditions["explicit_context_menu_with_switches_off"] = true
        try await dismiss()
        defaults.set(true, forKey: PeekLinkPreferences.automatic)
        defaults.set(true, forKey: PeekLinkPreferences.shiftClick)
    }

    private func checkHandoffAndPresentation(_ runtime: Runtime, base: String,
                                             conditions: inout [String: Bool]) async throws -> (source: any ARTabAPI, sibling: String)? {
        let window = host.window()
        for name in ["loading", "stale"] {
            let url = base + "route?case=" + name
            let item = try await create(url, in: runtime)
            let tab = try await select(item, url: url, in: runtime)
            try click(tab.view, y: 70, flags: .shift)
            let pending = base.replacingOccurrences(of: "/peek/", with: "/switcher/slow?peek=" + name)
            try await wait("pending load for \(name)") { runtime.peek.checkPresented?.url == pending }
            guard let live = runtime.peek.checkPresented?.liveId else { throw CheckError(description: "Missing pending Peek") }
            runtime.peek.checkOpenAsTab()
            guard runtime.peek.checkPromoting else { throw CheckError(description: "Pending Peek did not begin promotion") }
            if name == "stale" {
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
                try await wait("same loading WebContents at the top of Today") {
                    let matches = tabs(host).filter { $0.liveId == live || $0.url == pending }
                    guard matches.count == 1, let promoted = matches.first,
                          promoted.liveId == live, promoted.isLoading, let row = promoted.itemId else { return false }
                    let space = runtime.snapshot.spaces.first { $0.id == runtime.snapshot.shownSpaceId }
                    return space?.today.first?.id == row && space?.today.filter { $0.url == pending }.count == 1 &&
                        host.activeItemId() == row && runtime.peek.checkPresented == nil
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
                adapter.makeSplit(dragged: other, target: source, side: .right) { continuation.resume(returning: $0) }
            }
            guard made else { throw CheckError(description: "Failed to make split") }
            _ = try await select(source, url: sourceURL, in: runtime)
            try await wait("source and sibling both presented") {
                adapter.checkSplitLayout().panes == 2 && tabs(host).first { $0.itemId == other }?.view?.window === window
            }
            sibling = other
        }

        window.toggleFullScreen(nil)
        try await waitForFocus("browser fullscreen", tab: { tab }) { window.styleMask.contains(.fullScreen) }
        try click(tab.view, y: 70, flags: .shift)
        try await wait("Peek presented in fullscreen") { runtime.peek.checkPresented != nil }
        if NSWorkspace.shared.accessibilityDisplayShouldReduceMotion {
            conditions["reduce_motion_skips_open_animation"] = !runtime.peek.checkOpeningAnimation
        }
        try await wait("preview visible over \(c2 ? "C2 page" : "C1 split")") {
            guard let preview = runtime.peek.checkPresented, preview.title.hasPrefix("peek-preview"),
                  let view = preview.view, let page = runtime.container?.pageCard else { return false }
            return view.window === window && view.bounds.width >= min(360, page.bounds.width - 24)
        }
        conditions[c2 ? "c2_single_pane" : "c1_split_source"] = true
        try key("\u{1b}", code: 53, in: window)
        try await wait("Esc dismissed Peek in fullscreen") { runtime.peek.checkPresented == nil }
        conditions["escape_leaves_browser_fullscreen"] = window.styleMask.contains(.fullScreen)
        if window.styleMask.contains(.fullScreen) { window.toggleFullScreen(nil) }
        try await waitForFocus("exit from fullscreen", tab: { tab }) { !window.styleMask.contains(.fullScreen) }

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
            return page.url == littleURL && !page.isLoading
        }
        guard let little = runtime.littleWindows.last, let page = little.checkPasswordTab else {
            throw CheckError(description: "Missing Little Window page")
        }
        try click(page.view, y: 70, flags: .shift)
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
                    host.activeItemId() == sibling && tab.view?.window === window &&
                    tab.view?.isHiddenOrHasHiddenAncestor == false
            }
            try click(tab.view, y: 110)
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
        try click(tab.view, y: 22)
        try await waitForFocus("\(milestone) focused", tab: { tab }) { Self.fixtureControlHasFocus(tab) }
    }

    private static func fixtureControlHasFocus(_ tab: any ARTabAPI) -> Bool {
        let dom = fixtureFocus(tab.title)
        return dom.documentHasFocus == true && dom.activeElementIsSource == true
    }

    static func fixtureFocus(_ title: String) -> (documentHasFocus: Bool?, activeElementIsSource: Bool?, mouseDownTarget: String?) {
        let fields = title.split(separator: ":", maxSplits: 3, omittingEmptySubsequences: false)
        guard fields.count == 4, fields[0] == "peek-source" || fields[0] == "peek-link" else { return (nil, nil, nil) }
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
                focusAtTimeout = onTimeout() ?? focusSnapshot(window: host.window(), tab: active)
                focusAtTimeout?["milestone"] = milestone
                throw CheckError(description: "Timed out: \(milestone)")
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

    private func click(_ view: NSView?, y: CGFloat, flags: NSEvent.ModifierFlags = [], right: Bool = false) throws {
        guard let view, let window = view.window, window.isKeyWindow else { throw CheckError(description: "Missing key page view") }
        let point = view.convert(NSPoint(x: 70, y: view.isFlipped ? y : view.bounds.height - y), to: nil)
        for type in right ? [NSEvent.EventType.rightMouseDown, .rightMouseUp] : [.leftMouseDown, .leftMouseUp] {
            if let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: flags,
                                              timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                              context: nil, eventNumber: 0, clickCount: 1, pressure: 1) { NSApp.sendEvent(event) }
        }
    }

    private func key(_ text: String, code: UInt16, in window: NSWindow) throws {
        guard window.isKeyWindow, let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                               context: nil, characters: text, charactersIgnoringModifiers: text,
                                                               isARepeat: false, keyCode: code) else { throw CheckError(description: "Missing key event") }
        NSApp.sendEvent(event)
    }
}
