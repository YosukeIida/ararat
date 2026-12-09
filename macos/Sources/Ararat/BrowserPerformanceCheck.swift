import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class PerformanceHitches {
    private var samples: [(start: TimeInterval, end: TimeInterval)] = []
    private var queueSamples: [(start: TimeInterval, end: TimeInterval)] = []
    private var busySince: TimeInterval?
    private var atIdle: CheckedContinuation<Void, Never>?

    func start() {
        busySince = ProcessInfo.processInfo.systemUptime
        let wake = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.afterWaiting.rawValue, true, Int.min) { [self] _, _ in
            MainActor.assumeIsolated {
                busySince = ProcessInfo.processInfo.systemUptime
            }
        }
        let sleep = CFRunLoopObserverCreateWithHandler(nil, CFRunLoopActivity.beforeWaiting.rawValue, true, Int.max) { [self] _, _ in
            MainActor.assumeIsolated {
                let end = ProcessInfo.processInfo.systemUptime
                if let start = busySince, end - start >= 0.008 { samples.append((start, end)) }
                busySince = nil
                atIdle?.resume()
                atIdle = nil
            }
        }
        CFRunLoopAddObserver(CFRunLoopGetMain(), wake, .commonModes)
        CFRunLoopAddObserver(CFRunLoopGetMain(), sleep, .commonModes)

        Thread.detachNewThread { [self] in
            let receipt = DispatchSemaphore(value: 0)
            while true {
                let enqueued = ProcessInfo.processInfo.systemUptime
                DispatchQueue.main.async {
                    queueSamples.append((enqueued, ProcessInfo.processInfo.systemUptime))
                    receipt.signal()
                }
                receipt.wait()
                Thread.sleep(forTimeInterval: 0.002)
            }
        }
    }

    func maximum(from start: TimeInterval, through end: TimeInterval) async -> (busy: Double, queue: Double) {
        if busySince != nil {
            await withCheckedContinuation { atIdle = $0 }
        }
        await withCheckedContinuation { (drained: CheckedContinuation<Void, Never>) in
            DispatchQueue.main.async { drained.resume() }
        }
        func maximum(_ intervals: [(start: TimeInterval, end: TimeInterval)]) -> Double {
            intervals.lazy.filter { $0.end >= start && $0.start <= end }
                .map { ($0.end - $0.start) * 1_000 }.max() ?? 0
        }
        return (maximum(samples), maximum(queueSamples))
    }
}

@MainActor
enum BrowserPerformanceCheck {
    nonisolated static let argument = "--ararat-browser-perf"
    nonisolated static let seed = "--ararat-browser-perf-seed"
    static let hitches = PerformanceHitches()

    private struct Failed: Error {
        let endpoint: String
    }

    private static var now: TimeInterval { ProcessInfo.processInfo.systemUptime }

    private static func wait(_ endpoint: String, seconds: TimeInterval = 25, until ready: () -> Bool) async throws {
        let deadline = now + seconds
        while !ready() {
            guard now < deadline else { throw Failed(endpoint: endpoint) }
            try await Task.sleep(for: .milliseconds(5))
        }
    }

    static func run(_ runtime: Runtime, host: any ARWindowHostAPI, arguments: [String]) async {
        var measurements: [[String: Any]] = []
        var failure: String?
        defer {
            var values: [String: Any] = ["measurements": measurements]
            if let failure { values["error"] = failure }
            runtime.finishBrowserCheck(ok: failure == nil, values: values)
        }
        do {
            guard let sidebar = runtime.sidebar, let adapter = runtime.adapter else {
                throw Failed(endpoint: "browser host")
            }
            let window = host.window()
            func tabs() -> [any ARTabAPI] { host.tabs() as? [any ARTabAPI] ?? [] }
            func page(_ id: String) -> (any ARTabAPI)? {
                guard runtime.snapshot.selectedId == id, host.activeItemId() == id,
                      let tab = tabs().first(where: { $0.itemId == id && $0.title == "Ready \(id)" }),
                      let view = tab.view, view.window === window, !view.isHiddenOrHasHiddenAncestor,
                      !view.visibleRect.isEmpty else { return nil }
                return tab
            }
            let first = "tab-0-0"
            if arguments.contains(seed) {
                guard let fixture = arguments.first(where: { $0.hasPrefix(SidebarPerformanceCheck.fixtureOption) }) else {
                    throw Failed(endpoint: "fixture path")
                }
                let directory = URL(fileURLWithPath: String(fixture.dropFirst(SidebarPerformanceCheck.fixtureOption.count)))
                let json = try String(contentsOf: directory.appendingPathComponent("StorableSidebar.json"), encoding: .utf8)
                let windowID = runtime.windowID
                try adapter.session.queue.sync {
                    guard let store = adapter.session.store else { throw Failed(endpoint: "fixture store") }
                    let spaces = store.snapshot(windowId: windowID).spaces
                    guard spaces.count == 1, let initial = spaces.first, initial.today.isEmpty,
                          initial.pinned.isEmpty, initial.favorites.isEmpty else { throw Failed(endpoint: "fresh fixture store") }
                    let fixture = json.replacingOccurrences(of: "perf-seed-space", with: initial.id)
                    let imported = try store.importArcSidebar(windowId: windowID, json: fixture, windowsJson: nil,
                                                              keyBindingsJson: nil, linkRoutingJson: nil, ownerProfile: nil)
                    guard imported.snapshot.spaces.count == 9 else { throw Failed(endpoint: "fixture space count") }
                }
                adapter.refresh()
                try await wait("fixture published") {
                    runtime.snapshot.spaces.filter { $0.title.hasPrefix("Perf ") }.map(\.today.count).reduce(0, +) == 448
                }
                guard sidebar.selectRow(id: first) else { throw Failed(endpoint: "seed selection") }
                try await wait("seed page") { page(first) != nil }
                guard let tab = page(first), await tab.checkFlushHistory() else {
                    throw Failed(endpoint: "seed history write")
                }
                try adapter.session.queue.sync { try adapter.session.store?.flush() }
                return
            }

            guard let timestamp = ProcessInfo.processInfo.environment["ARARAT_PERF_LAUNCH"],
                  let launched = Double(timestamp), launched.isFinite else {
                throw Failed(endpoint: "launch timestamp")
            }
            let launch = now - (Date().timeIntervalSince1970 - launched)
            func observe(_ endpoint: String, from start: TimeInterval, _ fields: [String: Any] = [:],
                         through pageReady: TimeInterval? = nil) async {
                let end = pageReady ?? now
                var sample = fields
                sample["endpoint"] = endpoint
                sample["ms"] = (end - start) * 1_000
                let maximum = await hitches.maximum(from: start, through: end)
                sample["hitch_ms"] = maximum.busy
                sample["queue_delay_ms"] = maximum.queue
                measurements.append(sample)
            }
            func ensureKeyWindow() async throws {
                if window.isKeyWindow { return }
                NSApp.activate(ignoringOtherApps: true)
                window.makeKeyAndOrderFront(nil)
                try await wait("key window") { window.isKeyWindow }
            }

            try await wait("key window") { window.isVisible && window.isKeyWindow && sidebar.window === window }
            await observe("key_window", from: launch)
            try await wait("restored page") { page(first) != nil }
            await observe("restored_page", from: launch)
            var painted = false
            var capturePending = false
            var lastPixel = "surface unavailable"
            do {
                try await wait("restored surface", seconds: 3) {
                    guard !painted, !capturePending, let tab = page(first) else { return painted }
                    capturePending = true
                    tab.captureSnapshot { image in
                        defer { capturePending = false }
                        guard let image, let cgImage = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else { return }
                        let bitmap = NSBitmapImageRep(cgImage: cgImage)
                        guard let color = bitmap.colorAt(x: bitmap.pixelsWide / 2, y: bitmap.pixelsHigh / 2)?
                            .usingColorSpace(.sRGB) else { return }
                        lastPixel = "\(color.redComponent),\(color.greenComponent),\(color.blueComponent)"
                        painted = color.greenComponent > 0.8 &&
                            color.greenComponent - color.redComponent > 0.3 &&
                            color.greenComponent - color.blueComponent > 0.45
                    }
                    return painted
                }
                await observe("restored_surface", from: launch)
            } catch is Failed {
                measurements.append(["endpoint": "restored_surface", "unavailable": lastPixel])
            }

            let digitCodes: [UInt16] = [18, 19, 20, 21, 23, 22, 26, 28, 25]
            let spaces = runtime.snapshot.spaces.filter { $0.title.hasPrefix("Perf ") }
            guard spaces.count == 9, spaces.first?.today.count == 320,
                  spaces.map(\.today.count).reduce(0, +) == 448 else { throw Failed(endpoint: "workspace shape") }
            let forward = Array(1..<spaces.count)
            let order = arguments.contains("--ararat-browser-perf-reverse") ? Array(forward.reversed()) : forward
            for pass in 0..<2 {
                for index in order + [0] {
                    let space = spaces[index]
                    guard let slot = runtime.snapshot.spaces.firstIndex(where: { $0.id == space.id }), slot < 9 else {
                        throw Failed(endpoint: "workspace slot")
                    }
                    let keyboard = (index + pass) % 2 == 0
                    if keyboard { try await ensureKeyWindow() }
                    let before = host.checkTabSyncCounts()
                    runtime.keyboardSelectionMark = runtime.keyboardCommandTx
                    let start = now
                    if keyboard {
                        runtime.keyboardSend(host, command: "", key: String(slot + 1), code: digitCodes[slot],
                                             flags: .control, screen: true)
                    } else if !sidebar.clickSpaceForPerformanceCheck(space.id) {
                        throw Failed(endpoint: "space dock input \(slot + 1)")
                    }
                    guard let id = space.today.first?.id else { throw Failed(endpoint: "space tab") }
                    try await wait("space \(space.id)") { page(id) != nil }
                    let pageReady = now
                    try await wait("selection reply for \(id)") { runtime.keyboardSelectionSettled(id) }
                    var fields: [String: Any] = ["pass": pass + 1, "input": keyboard ? "keyboard" : "dock",
                                                 "space_slot": slot + 1, "rows": space.today.count]
                    if keyboard {
                        let after = host.checkTabSyncCounts()
                        let calls = after.syncTabsCalls - before.syncTabsCalls
                        let transitions = after.visibilityTransitions - before.visibilityTransitions
                        fields["sync_tabs_calls"] = calls
                        fields["visibility_transitions"] = transitions
                        guard pass == 0 || (calls > 0 && transitions >= 2) else {
                            throw Failed(endpoint: "loaded key switch to \(id): \(calls) syncTabs calls, \(transitions) visibility transitions")
                        }
                    }
                    await observe(index == 0 && pass == 1 ? "return_320" : "space_switch", from: start, fields, through: pageReady)
                }
            }

            for (endpoint, id) in [("select_unloaded", "tab-0-1"), ("select_live", first)] {
                let start = now
                guard sidebar.selectRow(id: id) else { throw Failed(endpoint: endpoint) }
                try await wait(endpoint) { page(id) != nil }
                await observe(endpoint, from: start)
            }

            try await ensureKeyWindow()
            var start = now
            runtime.keyboardSend(host, command: "", key: "t", code: 17, flags: .command, screen: true)
            try await wait("focused command editor") {
                guard let presenter = runtime.commandPresenter else { return false }
                return presenter.panel.isKeyWindow && presenter.view.field.currentEditor() != nil
            }
            await observe("command_focus", from: start)
            try await wait("recent command rows") {
                runtime.commandPresenter?.controller.result.rows.contains {
                    if case .tab = $0.target { return true }
                    return false
                } == true
            }
            await observe("command_recent", from: start)
            guard let presenter = runtime.commandPresenter, let editor = presenter.view.field.currentEditor() else {
                throw Failed(endpoint: "history query input")
            }
            start = now
            editor.insertText("history")
            try await wait("first history result") {
                presenter.controller.result.rows.contains {
                    if case .history(let url) = $0.target { return url.contains("/synthetic-history/") }
                    return false
                }
            }
            await observe("history_first", from: start)
            presenter.close()

            start = now
            for index in 0..<30 {
                sidebar.checkScrollList(dx: 0, dy: index < 15 ? -18 : 18)
                try await Task.sleep(for: .milliseconds(16))
            }
            await observe("scroll_30", from: start)

            let dragged = "tab-0-2"
            guard let from = sidebar.rowFrameForCheck(dragged), let to = sidebar.rowFrameForCheck("tab-0-4") else {
                throw Failed(endpoint: "drag rows")
            }
            let origin = NSPoint(x: from.midX, y: from.midY)
            let target = NSPoint(x: to.midX, y: to.midY + to.height * 0.35)
            start = now
            guard sidebar.beginDragForCheck(id: dragged, at: origin) else { throw Failed(endpoint: "drag begin") }
            sidebar.moveDragForCheck(to: target)
            guard sidebar.dragStateForCheck.active, sidebar.dragStateForCheck.drop == "insert" else {
                throw Failed(endpoint: "drag target")
            }
            await observe("drag_begin", from: start)
            start = now
            guard sidebar.releaseDragForCheck(at: target) else { throw Failed(endpoint: "drag release") }
            try await wait("drag settled") { !sidebar.dragStateForCheck.active && !sidebar.dragStateForCheck.settling }
            await observe("drag_release", from: start)

            for id in (5..<45).map({ "tab-0-\($0)" }) {
                guard let row = spaces[0].today.first(where: { $0.id == id }), let url = row.url else {
                    throw Failed(endpoint: "memory fixture")
                }
                if tabs().count == 50 { break }
                adapter.select(id: id, url: url)
                try await wait("memory tab \(id)") { page(id) != nil }
            }
            guard tabs().count == 50 else { throw Failed(endpoint: "50 live tabs (\(tabs().count))") }
            var usage = rusage_info_v4()
            let status = withUnsafeMutablePointer(to: &usage) {
                proc_pid_rusage(getpid(), RUSAGE_INFO_V4, UnsafeMutableRawPointer($0).assumingMemoryBound(to: rusage_info_t?.self))
            }
            guard status == 0 else { throw Failed(endpoint: "process memory") }
            measurements.append(["endpoint": "memory_50", "rss_mib": Double(usage.ri_resident_size) / 1_048_576,
                                 "footprint_mib": Double(usage.ri_phys_footprint) / 1_048_576])
            let calls = host.checkTabSyncCounts().syncTabsCalls
            guard host.setSplitFrames([:], frozen: false), host.checkTabSyncCounts().syncTabsCalls == calls else {
                throw Failed(endpoint: "empty split frames resynced tabs")
            }
        } catch {
            failure = (error as? Failed)?.endpoint ?? String(describing: error)
        }
    }
}
