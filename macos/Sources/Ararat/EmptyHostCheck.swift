import AppKit
import Carbon.HIToolbox
import AraratEngineAPI
import AraratKit
import AraratUI
import OSLog

enum EmptyHostVariant: String {
    case standard = "screen-quit-emptyhost"
    case allEmpty = "screen-quit-emptyhost-allempty"

    struct InvalidArguments: Error {}

    static func parse(_ arguments: [String]) throws -> Self? {
        let checks = arguments.filter { $0 == "--ararat-empty-host-check" || $0.hasPrefix("--ararat-empty-host-check=") }
        let variants = arguments.filter { $0 == "--ararat-empty-host-variant" || $0.hasPrefix("--ararat-empty-host-variant=") }
        if checks.isEmpty && variants.isEmpty { return nil }
        guard checks == ["--ararat-empty-host-check"],
              arguments.filter({ $0 == "--ararat-screen" || $0.hasPrefix("--ararat-screen=") }) == ["--ararat-screen=quit"],
              !arguments.contains(where: { $0 == "--ararat-check" || $0.hasPrefix("--ararat-check=") || $0.hasPrefix("--ararat-quit-confirm-check") })
        else { throw InvalidArguments() }
        if variants.isEmpty { return .standard }
        guard variants == ["--ararat-empty-host-variant=all-empty"] else { throw InvalidArguments() }
        return .allEmpty
    }
}

enum EmptyHostBranch: String {
    case reached = "branch_reached"
    case other = "branch_not_reached"
    case unknown = "branch_unverified"

    static func classify(_ messages: [String]) -> Self {
        let events = Set(messages.compactMap { $0.split(separator: " ").first })
        let reached = events.contains("quit_with_apps_close_browsers")
        let other = events.contains("quit_termination_accepted") || events.contains("quit_downloads_cancelled")
        guard reached != other else { return .unknown }
        return reached ? .reached : .other
    }
}

enum EmptyHostExit: Int32 {
    case passed = 0, failed = 1, keepMissing = 3

    static func timeout(ready: Bool, keep: Bool) -> Self {
        ready && !keep ? .keepMissing : .failed
    }
}

enum EmptyHostSample: Int {
    case early = 3, late = 30

    func due(_ elapsed: Double) -> Bool { elapsed >= Double(rawValue) }
    func timely(_ elapsed: Double) -> Bool { due(elapsed) && elapsed < Double(rawValue + 1) }

    static func selectionResponded(item: String, selected: String?, active: String?, presented: Bool) -> Bool {
        selected == item && active == item && presented
    }
}

struct EmptyHostReadiness {
    enum Result { case waiting, ready, reloadRaced }

    var discarded: Set<String> = []
    private var sawZero = false
    private var idleSince: Double?

    mutating func observe(now: Double, browsers: UInt, liveIDs: [String], hostsEmpty: Bool, key: Bool, pending: Bool) -> Result {
        guard discarded.isSuperset(of: liveIDs) else { return .reloadRaced }
        if browsers == 0 { sawZero = true }
        else if sawZero { return .reloadRaced }
        guard browsers == 0, liveIDs.isEmpty, hostsEmpty, key, !pending else {
            idleSince = nil
            return .waiting
        }
        guard let idleSince else {
            idleSince = now
            return .waiting
        }
        return now - idleSince >= 1 ? .ready : .waiting
    }
}

@MainActor
final class EmptyHostCheck {
    private enum Phase {
        case start, secondWindow, ready, emptying, confirming, sample(EmptyHostSample), probe, newWindow, selection(String), command, closed
    }

    private var phase = Phase.start
    private let started = ProcessInfo.processInfo.systemUptime
    private var origin: Double?
    private var deadline = 0.0
    private weak var target: Runtime?
    private weak var root: Runtime?
    private let windows = NSMapTable<NSWindow, NSString>.weakToStrongObjects()
    private var originals: Set<String> = []
    private var samplesPassed = true
    private let childURL = "about:blank?emptyhost"
    private let variant: EmptyHostVariant
    private var acceptedAt: Date?
    private var remainingIDs: [String]?
    private var previousEmptying: NSDictionary?
    private var readiness = EmptyHostReadiness()

    private func hostStates(_ root: Runtime) -> [[String: Any]] {
        root.windowTree.map { runtime in
            let host = runtime.host
            let tabs = (host?.tabs() as? [any ARTabAPI])?.map { ["live": $0.liveId, "item": $0.itemId ?? ""] }
            return ["window": runtime.windowID, "browser": host?.hasBrowser() == true,
                    "tabs": tabs as Any? ?? NSNull(), "active": host?.activeItemId() ?? "",
                    "selected": runtime.snapshot.selectedId ?? "", "key": host?.window().isKeyWindow == true,
                    "closing": host?.isClosing() == true, "closing_all": host?.isClosingAll() == true,
                    "pending": runtime.adapter?.hasPendingSelectionForCheck == true]
        }
    }

    func emptyingChanged(hosts: [[String: Any]], browsers: UInt?) -> Bool {
        let state: NSDictionary = ["hosts": hosts, "browsers": browsers as Any? ?? NSNull()]
        guard previousEmptying != state else { return false }
        previousEmptying = state
        return true
    }

    private func recordEmptying(_ root: Runtime) {
        let hosts = hostStates(root)
        let event = previousEmptying == nil ? "emptying" : "emptying_state"
        if emptyingChanged(hosts: hosts, browsers: browserCount) { record(event, ["hosts": hosts]) }
    }

    private func checkEmptying(_ root: Runtime, now: Double) {
        recordEmptying(root)
        guard let host = root.host, let child = root.children.first, let other = child.host,
              let browsers = browserCount else { return }
        guard let first = host.tabs() as? [any ARTabAPI], let second = other.tabs() as? [any ARTabAPI]
        else { finish("missing_tabs", .failed) }
        let empty = !host.hasBrowser() && !other.hasBrowser() && Set(visible) == originals && keep
        let key = NSApp.isActive && host.window().isKeyWindow
        let pending = root.adapter?.hasPendingSelectionForCheck != false || child.adapter?.hasPendingSelectionForCheck != false
        switch readiness.observe(now: now, browsers: browsers, liveIDs: (first + second).map(\.liveId),
                                 hostsEmpty: empty, key: key, pending: pending) {
        case .reloadRaced:
            finish("reload_raced", .failed, ["hosts": hostStates(root)])
        case .waiting:
            return
        case .ready:
            guard let session = root.adapter?.session,
                  let current = session.queue.sync(execute: { session.store?.snapshot(windowId: root.windowID) })
            else { finish("missing_session", .failed) }
            let candidates = Self.shownSpace(current)?.today.filter { $0.url != nil }.map(\.id) ?? []
            guard !candidates.isEmpty else { finish("no_rows_after_emptying", .failed) }
            remainingIDs = candidates
            phase = .confirming
            record("cmd_q", ["candidates": candidates, "hosts": hostStates(root)])
            root.sendQuitKey(host)
        }
    }

    private func selectionState(_ root: Runtime, item: String) -> [String: Any] {
        var fields: [String: Any] = ["item": item, "hosts": hostStates(root)]
        if let target, let session = target.adapter?.session {
            let window = target.windowID
            fields["window"] = window
            session.queue.sync {
                guard let store = session.store else { return }
                fields["liveTab"] = store.liveTab(item: item) ?? ""
                fields["liveWindow"] = store.liveWindow(item: item) ?? ""
                fields["storeSelected"] = store.selectedItem(windowId: window) ?? ""
            }
        }
        return fields
    }

    init(variant: EmptyHostVariant = .standard) {
        self.variant = variant
    }

    private var browserCount: UInt? {
        guard let symbol = dlsym(Launcher.handle, "AraratBrowserCount") else { return nil }
        return unsafeBitCast(symbol, to: (@convention(c) () -> UInt).self)()
    }

    private func recordBranch(exiting: Bool = false) {
        guard variant == .allEmpty, let acceptedAt else { return }
        do {
            let store = try OSLogStore(scope: .currentProcessIdentifier)
            let entries = try store.getEntries(at: store.position(date: acceptedAt))
            let messages = entries.compactMap { entry -> String? in
                guard let log = entry as? OSLogEntryLog, log.date >= acceptedAt, log.processIdentifier == getpid(),
                      log.subsystem == "net.iodine2.ararat", log.category == "lifecycle" else { return nil }
                return log.composedMessage
            }
            let branch = EmptyHostBranch.classify(messages)
            if branch == .other && !exiting { finish(branch.rawValue, .failed, ["lifecycle": messages]) }
            record(branch.rawValue, ["lifecycle": messages])
        } catch {
            record(EmptyHostBranch.unknown.rawValue, ["reason": String(describing: error)])
        }
    }

    static func shownSpace(_ snapshot: WorkspaceSnapshot) -> SpaceSnapshot? {
        snapshot.spaces.first { $0.id == snapshot.shownSpaceId }
    }

    private var keep: Bool {
        NSApp.windows.contains { $0.isVisible && !$0.isMiniaturized && $0.title == "Ararat Keep 158" && windows.object(forKey: $0) == nil }
    }

    private var visible: [String] {
        for runtime in root?.windowTree ?? [] where !runtime.isPrivateWindow {
            if let window = runtime.host?.window() { windows.setObject(runtime.windowID as NSString, forKey: window) }
        }
        return NSApp.windows.filter { $0.isVisible && !$0.isMiniaturized }.compactMap { windows.object(forKey: $0) as String? }
    }

    private func verifyRecords(_ root: Runtime, _ event: String, expected: Set<String>) {
        guard let rows = root.captureCheckRows() else { finish("records_unavailable", .failed, ["waiting": event]) }
        let ids = rows.filter { $0[0] == "window" }.map { $0[1] }
        let fields: [String: Any] = ["records": ids, "expected": expected.sorted()]
        guard Set(ids) == expected else { finish(event, .failed, fields) }
        record(event, fields)
    }

    private func record(_ event: String, _ fields: [String: Any] = [:]) {
        var row = fields
        row["check"] = variant.rawValue
        row["phase"] = event
        row["pid"] = getpid()
        let timestamp = Date()
        if event == "accepted" { acceptedAt = timestamp }
        row["epoch"] = timestamp.timeIntervalSince1970
        row["elapsed"] = ProcessInfo.processInfo.systemUptime - (origin ?? started)
        row["keep"] = keep
        row["normal"] = visible
        if variant == .allEmpty && (origin == nil || event == "accepted") && event != "engine_exit" {
            row["browsers"] = browserCount
        }
        do {
            FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject: row, options: [.sortedKeys]) + Data([10]))
        } catch { fail("Empty host evidence: \(error)") }
    }

    func accepted() {
        guard case .confirming = phase else { return }
        guard keep, Set(visible) == originals else { finish("windows_changed_before_acceptance", .failed) }
        if variant == .allEmpty && browserCount != 0 { finish("reload_raced", .failed) }
        origin = ProcessInfo.processInfo.systemUptime
        phase = .sample(.early)
        record("accepted")
    }

    func engineExit(_ code: Int32) -> Bool {
        record("engine_exit", ["engine_result": code, "accepted": origin != nil])
        recordBranch(exiting: true)
        return false
    }

    private func finish(_ event: String, _ result: EmptyHostExit, _ fields: [String: Any] = [:]) -> Never {
        record(event, fields.merging(["exit": result.rawValue, "ok": result == .passed]) { _, new in new })
        exit(result.rawValue)
    }

    private func tryCommand(_ now: Double) {
        guard let target, let host = target.host, host.window().isKeyWindow else {
            finish("cmd_t_unavailable", .failed, ["reason": "no_key_window"])
        }
        guard target.commandPresenter?.controller.isOpen != true else {
            finish("cmd_t_unavailable", .failed, ["reason": "bar_already_open"])
        }
        phase = .command
        deadline = now + 3
        record("cmd_t", ["window": target.windowID])
        target.keyboardSend(host, command: "new", key: "t", code: 17, flags: .command, screen: true)
    }

    func tick(_ root: Runtime) {
        let now = ProcessInfo.processInfo.systemUptime
        if origin == nil && now - started > 35 {
            var ready = false
            if case .ready = phase {
                ready = visible.count == 2 && NSApp.isActive && root.host?.window().isKeyWindow == true
                    && root.children.first?.host?.activeItemId() != nil
            }
            let result = EmptyHostExit.timeout(ready: ready, keep: keep)
            let child = root.children.first
            finish(result == .keepMissing ? "keep_missing" : "setup_timeout", result, [
                "waiting": String(describing: phase), "space": root.snapshot.shownSpaceId ?? "",
                "child_space": child?.snapshot.shownSpaceId ?? "", "child_selected": child?.snapshot.selectedId ?? "",
                "child_active": child?.host?.activeItemId() ?? "", "root_key": root.host?.window().isKeyWindow == true
            ])
        }
        switch phase {
        case .start:
            guard root.sliceRows.count == 3 else { return }
            self.root = root
            phase = .secondWindow
            record("seed")
            root.selectCheckSeed(root.sliceRows[0])
        case .secondWindow:
            guard let host = root.host, let seed = root.sliceRows.first, host.activeItemId() == seed.id,
                  let tab = (host.tabs() as? [any ARTabAPI])?.first, !tab.isLoading, tab.navigationCount > 0 else { return }
            guard let space = Self.shownSpace(root.snapshot) else {
                finish("second_window_failed", .failed, ["reason": "missing_shown_space", "space": root.snapshot.shownSpaceId ?? ""])
            }
            do {
                let child = try root.openRegularWindow(space: space.id)
                child.host?.window().makeKeyAndOrderFront(nil)
                child.adapter?.openCommandURL(childURL, expectedSpace: space.id, profile: space.profileName)
                phase = .ready
            } catch {
                finish("second_window_failed", .failed, ["reason": String(describing: error), "space": space.id, "profile": space.profileName])
            }
        case .ready:
            guard let host = root.host, let child = root.children.first, let other = child.host,
                  let item = child.snapshot.selectedId, other.activeItemId() == item,
                  (other.tabs() as? [any ARTabAPI])?.contains(where: { $0.itemId == item && $0.url == childURL && !$0.isLoading }) == true else { return }
            guard NSApp.isActive, host.window().isKeyWindow else {
                NSApp.activate(ignoringOtherApps: true)
                host.window().makeKeyAndOrderFront(nil)
                return
            }
            originals = [root.windowID, child.windowID]
            guard Set(visible) == originals, originals.count == 2, keep else { return }
            if variant == .allEmpty {
                guard browserCount != nil else { finish("browser_count_unavailable", .failed) }
                guard root.adapter?.hasPendingSelectionForCheck == false,
                      child.adapter?.hasPendingSelectionForCheck == false else { return }
                phase = .emptying
                recordEmptying(root)
                for runtime in [root, child] {
                    guard let owner = runtime.host, let adapter = runtime.adapter,
                          let tabs = owner.tabs() as? [any ARTabAPI], !tabs.isEmpty else { finish("missing_tabs", .failed) }
                    for tab in tabs {
                        readiness.discarded.insert(tab.liveId)
                        record("discard", ["window": runtime.windowID, "live": tab.liveId, "item": tab.itemId ?? ""])
                        adapter.windowHost(owner, discardQuitTab: tab)
                    }
                }
                checkEmptying(root, now: ProcessInfo.processInfo.systemUptime)
                return
            }
            phase = .confirming
            record("cmd_q", ["hosts": hostStates(root)])
            root.sendQuitKey(host)
        case .emptying:
            checkEmptying(root, now: now)
        case .confirming:
            if variant == .allEmpty && browserCount != 0 { finish("reload_raced", .failed) }
            return
        case .sample(let sample):
            guard let origin, sample.due(now - origin) else { return }
            let timely = sample.timely(now - origin)
            let passed = timely && keep && visible.isEmpty
            samplesPassed = samplesPassed && passed
            record("sample", ["seconds": sample.rawValue, "timely": timely, "ok": passed])
            if sample == .early { phase = .sample(.late); return }
            phase = .probe
            deadline = now + 1
        case .probe:
            guard now >= deadline else { return }
            recordBranch()
            guard samplesPassed, keep, visible.isEmpty, root.host == nil, root.children.isEmpty else {
                finish("browsers_only_failed", .failed)
            }
            verifyRecords(root, "kept_after_quit", expected: originals)
            let active = NSApp.isActive
            guard let menu = NSApp.mainMenu,
                  let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                      timestamp: now, windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil,
                      characters: "n", charactersIgnoringModifiers: "n", isARepeat: false, keyCode: UInt16(kVK_ANSI_N)) else {
                finish("cmd_n_unavailable", .failed, ["app_active": active, "menu": NSApp.mainMenu != nil])
            }
            phase = .newWindow
            deadline = now + 5
            let handled = menu.performKeyEquivalent(with: event)
            record("cmd_n", ["app_active": active, "handled": handled])
            guard handled else { finish("cmd_n_unhandled", .failed) }
        case .newWindow:
            guard let runtime = root.windowTree.first(where: { $0.hasUsableHost && !$0.isPrivateWindow }),
                  let host = runtime.host, host.window().isKeyWindow, visible == [runtime.windowID],
                  let space = Self.shownSpace(runtime.snapshot) else {
                if now >= deadline {
                    finish("new_window_timeout", .failed, ["app_active": NSApp.isActive,
                        "usable": root.hasUsableHost, "key": root.host?.window().isKeyWindow == true])
                }
                return
            }
            guard !originals.contains(runtime.windowID) else { finish("reused_window_id", .failed) }
            target = runtime
            guard let row = space.today.first(where: {
                $0.url != nil && $0.id != runtime.snapshot.selectedId && $0.id != host.activeItemId()
                    && remainingIDs?.contains($0.id) != false
            }),
                  let select = runtime.sidebar?.onSelect else {
                finish("no_selection_target", .failed)
            }
            record("select", selectionState(root, item: row.id))
            phase = .selection(row.id)
            deadline = now + 3
            select(row)
        case .selection(let item):
            let selected = target?.snapshot.selectedId
            let active = target?.host?.activeItemId()
            let host = target?.host
            let tab = (host?.tabs() as? [any ARTabAPI])?.first { $0.itemId == item }
            let presented = tab.map { host?.checkPagePresentation($0.liveId)["presented"] as? Bool == true } ?? false
            let responded = EmptyHostSample.selectionResponded(item: item, selected: selected, active: active, presented: presented)
            guard responded || now >= deadline else { return }
            var fields = selectionState(root, item: item)
            fields["responded"] = responded
            fields["selected"] = selected ?? ""
            fields["active"] = active ?? ""
            fields["presented"] = presented
            record("selection", fields)
            guard responded else { finish("selection_failed", .failed) }
            tryCommand(now)
        case .command:
            let bar = target?.commandPresenter
            let responded = bar?.controller.isOpen == true && bar?.controller.mode == .newTab && bar?.panel.isVisible == true
            let key = bar?.panel.isKeyWindow == true
            guard (responded && key) || now >= deadline else { return }
            record("command", ["responded": responded, "key": key])
            guard responded, key, let target, let host = target.host, keep else { finish("command_failed", .failed) }
            verifyRecords(root, "kept_with_new_window", expected: originals.union([target.windowID]))
            phase = .closed
            deadline = now + 5
            bar?.close(restoreFocus: false)
            host.close()
        case .closed:
            guard target?.host == nil, visible.isEmpty else {
                if now >= deadline { finish("close_timeout", .failed) }
                return
            }
            verifyRecords(root, "kept_after_close", expected: originals)
            finish("complete", keep ? .passed : .failed)
        }
    }
}
