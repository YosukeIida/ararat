import AppKit
import AraratEngineAPI
import AraratKit

@MainActor
enum PeekCheck {
    nonisolated static let mode = "peek"

    private struct CheckError: Error {
        let description: String
    }

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI) async {
        var conditions: [String: Bool] = [:]
        var errorMessage: String?
        defer {
            runtime.finishBrowserCheck(ok: errorMessage == nil && !conditions.values.contains(false),
                                       values: ["conditions": conditions, "error": errorMessage as Any? ?? NSNull()])
        }
        do {
            let fixture = try PromptFixtureServer()
            defer { fixture.stop() }
            let port = try await withCheckedThrowingContinuation { continuation in
                fixture.start { continuation.resume(with: $0) }
            }
            let base = "http://127.0.0.1:\(port)/peek/"
            let sourceURL = base + "source"
            let otherURL = "about:blank?peek-switch"
            let source = try await create(sourceURL, in: runtime)
            let other = try await create(otherURL, in: runtime)
            let initialRows = Set((host.tabs() as? [any ARTabAPI] ?? []).map(\.liveId))

            let sourceTab = try await select(source, url: sourceURL, in: runtime)
            try await wait("source focus") { host.window().isKeyWindow && sourceTab.title == "peek-source-focused" }
            try click(sourceTab.view, y: 70, flags: .shift)
            try await wait("Shift-click preview") {
                runtime.peek.checkPresented?.url == base + "shift" &&
                    runtime.peek.checkPresented?.title.hasPrefix("peek-preview") == true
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
                      let promoted = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == first.id }) else { return false }
                return promoted.liveId == live && promoted.title == formAndScroll &&
                    runtime.peek.checkPresented == nil && space.today.contains { $0.id == source }
            }
            conditions["open_as_tab_same_page"] = true

            guard let workspace = runtime.workspace,
                  let space = runtime.snapshot.spaces.first(where: { $0.id == runtime.snapshot.shownSpaceId }) else {
                throw CheckError(description: "Missing workspace or space")
            }
            let pinned = try await withCheckedThrowingContinuation { continuation in
                workspace.move(id: source, container: space.pinnedId, index: 0, openFolder: false) {
                    continuation.resume(with: $0)
                }
            }
            runtime.show(pinned)
            _ = try await select(source, url: sourceURL, in: runtime)
            try click(sourceTab.view, y: 110)
            try await wait("automatic Peek from pinned tab") {
                runtime.peek.checkPresented?.url == "http://localhost:\(port)/peek/automatic"
            }
            conditions["cross_site_from_pin"] = true
            try key("\u{1b}", code: 53, in: host.window())
            try await wait("Esc and source focus") {
                runtime.peek.checkPresented == nil && host.activeItemId() == source &&
                    sourceTab.url == sourceURL && sourceTab.title == "peek-source-focused"
            }
            conditions["escape_and_focus"] = true

            try click(sourceTab.view, y: 110)
            try await wait("reopen from pinned source") { runtime.peek.checkPresented?.title.hasPrefix("peek-preview") == true }
            weak let retained = runtime.peek.checkPresented as AnyObject?
            _ = try await select(other, url: otherURL, in: runtime)
            try await wait("parked preview before source archive") { runtime.peek.checkPresented == nil && retained != nil }
            runtime.adapter?.close(id: source, archive: true)
            try await wait("hidden preview released on archive") {
                retained == nil && runtime.snapshot.archive.contains { $0.url == sourceURL }
            }
            conditions["source_archive_releases_preview"] = true

            host.checkNewIncognitoWindow()
            try await wait("private workspace window") { runtime.children.contains { $0.isPrivateWindow && $0.hasUsableHost } }
            guard let child = runtime.children.first(where: { $0.isPrivateWindow && $0.hasUsableHost }),
                  let privateHost = child.host else { throw CheckError(description: "Missing private host") }
            let privateURL = sourceURL + "?private=1"
            let privateItem = try await create(privateURL, in: child)
            let privateTab = try await select(privateItem, url: privateURL, in: child)
            try await wait("private key window") { privateHost.window().isKeyWindow }
            try click(privateTab.view, y: 70, flags: .shift)
            try await wait("private Peek load") {
                child.peek.checkPresented?.url == base + "private" &&
                    child.peek.checkPresented?.title.hasPrefix("peek-preview") == true
            }
            let privateHistory = await privateHost.queryHistory("peek")
            let regularHistory = await host.queryHistory("peek")
            conditions["private_peek_has_no_history"] = privateHistory.isEmpty &&
                !regularHistory.contains { $0["url"] as? String == base + "private" }
            try key("\u{1b}", code: 53, in: privateHost.window())
            try await wait("private Peek dismissed") { child.peek.checkPresented == nil }
        } catch {
            errorMessage = String(describing: error)
        }
    }

    private static func wait(_ milestone: String, until ready: () async -> Bool) async throws {
        let deadline = ContinuousClock.now + .seconds(10)
        while !(await ready()) {
            guard ContinuousClock.now < deadline else { throw CheckError(description: "Timed out: \(milestone)") }
            try await Task.sleep(for: .milliseconds(25))
        }
    }

    private static func create(_ url: String, in runtime: Runtime) async throws -> String {
        guard let workspace = runtime.workspace else { throw CheckError(description: "Missing workspace") }
        let change = try await withCheckedThrowingContinuation { continuation in
            workspace.createTab(url: url, completion: { continuation.resume(with: $0) })
        }
        guard let item = change.id else { throw CheckError(description: "Missing item for \(url)") }
        runtime.show(change.snapshot)
        return item
    }

    private static func select(_ item: String, url: String, in runtime: Runtime) async throws -> any ARTabAPI {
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

    private static func click(_ view: NSView?, y: CGFloat, flags: NSEvent.ModifierFlags = []) throws {
        guard let view, let window = view.window, window.isKeyWindow else { throw CheckError(description: "Missing key page view") }
        let point = view.convert(NSPoint(x: 70, y: view.isFlipped ? y : view.bounds.height - y), to: nil)
        for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
            if let event = NSEvent.mouseEvent(with: type, location: point, modifierFlags: flags,
                                              timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                              context: nil, eventNumber: 0, clickCount: 1, pressure: 1) { NSApp.sendEvent(event) }
        }
    }

    private static func key(_ text: String, code: UInt16, in window: NSWindow) throws {
        guard window.isKeyWindow, let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
                                                               timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                                               context: nil, characters: text, charactersIgnoringModifiers: text,
                                                               isARepeat: false, keyCode: code) else { throw CheckError(description: "Missing key event") }
        NSApp.sendEvent(event)
    }
}
