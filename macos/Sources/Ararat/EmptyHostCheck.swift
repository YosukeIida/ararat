import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

enum EmptyHostExit: Int32 {
    case observed = 0, setupFailed = 1, keepMissing = 3

    static func timeout(ready: Bool, keep: Bool) -> Self {
        ready && !keep ? .keepMissing : .setupFailed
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

@MainActor
final class EmptyHostCheck {
    private enum Phase {
        case start, secondWindow, ready, confirming, sample(EmptyHostSample), probe, focus, selection(String), command
    }

    private var phase = Phase.start
    private let started = ProcessInfo.processInfo.systemUptime
    private var origin: Double?
    private var deadline = 0.0
    private weak var target: Runtime?
    private var windows: [ObjectIdentifier: String] = [:]
    private let childURL = "about:blank?emptyhost"

    static func shownSpace(_ snapshot: WorkspaceSnapshot) -> SpaceSnapshot? {
        snapshot.spaces.first { $0.id == snapshot.shownSpaceId }
    }

    private var keep: Bool {
        NSApp.windows.contains { $0.isVisible && !$0.isMiniaturized && $0.title == "Ararat Keep 158" && windows[ObjectIdentifier($0)] == nil }
    }

    private var visible: [String] {
        NSApp.windows.filter { $0.isVisible && !$0.isMiniaturized }.compactMap { windows[ObjectIdentifier($0)] }
    }

    private func record(_ event: String, _ fields: [String: Any] = [:]) {
        var row = fields
        row["check"] = "screen-quit-emptyhost"
        row["phase"] = event
        row["pid"] = getpid()
        row["epoch"] = Date().timeIntervalSince1970
        row["elapsed"] = ProcessInfo.processInfo.systemUptime - (origin ?? started)
        row["keep"] = keep
        row["normal"] = visible
        do {
            FileHandle.standardOutput.write(try JSONSerialization.data(withJSONObject: row, options: [.sortedKeys]) + Data([10]))
        } catch { fail("Empty host evidence: \(error)") }
    }

    func accepted() {
        guard case .confirming = phase else { return }
        origin = ProcessInfo.processInfo.systemUptime
        phase = .sample(.early)
        record("accepted")
    }

    func engineExit(_ code: Int32) -> Bool {
        record("engine_exit", ["engine_result": code, "accepted": origin != nil])
        return origin != nil && code == 0
    }

    private func finish(_ event: String, _ result: EmptyHostExit, _ fields: [String: Any] = [:]) -> Never {
        record(event, fields.merging(["exit": result.rawValue]) { _, new in new })
        exit(result.rawValue)
    }

    private func tryCommand(_ now: Double) {
        guard let target, let host = target.host, host.window().isKeyWindow else {
            finish("cmd_t_unavailable", .observed, ["reason": "no_key_window"])
        }
        guard target.commandPresenter?.controller.isOpen != true else {
            finish("cmd_t_unavailable", .observed, ["reason": "bar_already_open"])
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
            phase = .secondWindow
            record("seed")
            root.selectCheckSeed(root.sliceRows[0])
        case .secondWindow:
            guard let host = root.host, let seed = root.sliceRows.first, host.activeItemId() == seed.id,
                  let tab = (host.tabs() as? [any ARTabAPI])?.first, !tab.isLoading, tab.navigationCount > 0 else { return }
            guard let space = Self.shownSpace(root.snapshot) else {
                finish("second_window_failed", .setupFailed, ["reason": "missing_shown_space", "space": root.snapshot.shownSpaceId ?? ""])
            }
            do {
                let child = try root.openRegularWindow(space: space.id)
                child.host?.window().makeKeyAndOrderFront(nil)
                child.adapter?.openCommandURL(childURL, expectedSpace: space.id, profile: space.profileName)
                phase = .ready
            } catch {
                finish("second_window_failed", .setupFailed, ["reason": String(describing: error), "space": space.id, "profile": space.profileName])
            }
        case .ready:
            guard let host = root.host, let child = root.children.first, let other = child.host,
                  let item = child.snapshot.selectedId, other.activeItemId() == item,
                  (other.tabs() as? [any ARTabAPI])?.contains(where: { $0.itemId == item && $0.url == childURL && !$0.isLoading }) == true else { return }
            windows = [ObjectIdentifier(host.window()): root.windowID, ObjectIdentifier(other.window()): child.windowID]
            guard NSApp.isActive, host.window().isKeyWindow else {
                NSApp.activate(ignoringOtherApps: true)
                host.window().makeKeyAndOrderFront(nil)
                return
            }
            guard visible.count == 2, keep else { return }
            phase = .confirming
            record("cmd_q")
            root.sendQuitKey(host)
        case .confirming:
            return
        case .sample(let sample):
            guard let origin, sample.due(now - origin) else { return }
            record("sample", ["seconds": sample.rawValue, "timely": sample.timely(now - origin)])
            if sample == .early { phase = .sample(.late); return }
            phase = .probe
            deadline = now + 1
        case .probe:
            guard now >= deadline else { return }
            let ids = visible
            guard let runtime = root.windowTree.first(where: { ids.contains($0.windowID) }), let host = runtime.host else {
                finish("no_target", .observed, ["reason": ids.isEmpty ? "no_visible_window" : "host_missing"])
            }
            target = runtime
            phase = .focus
            deadline = now + 3
            NSApp.activate(ignoringOtherApps: true)
            host.window().makeKeyAndOrderFront(nil)
        case .focus:
            guard let target, let host = target.host, host.window().isKeyWindow else {
                if now >= deadline { finish("focus_timeout", .observed, ["reason": "no_key_window"]) }
                return
            }
            guard let row = root.sliceRows.first(where: { $0.id != target.snapshot.selectedId && $0.id != host.activeItemId() }),
                  let select = target.sidebar?.onSelect else {
                record("no_selection_target", ["reason": target.sidebar?.onSelect == nil ? "no_sidebar_action" : "no_other_row"])
                tryCommand(now)
                return
            }
            record("select", ["window": target.windowID, "item": row.id])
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
            record("selection", ["responded": responded, "selected": selected ?? "", "active": active ?? "", "presented": presented])
            tryCommand(now)
        case .command:
            let bar = target?.commandPresenter
            let responded = bar?.controller.isOpen == true && bar?.controller.mode == .newTab && bar?.panel.isVisible == true
            guard responded || now >= deadline else { return }
            finish("command", .observed, ["responded": responded, "key": bar?.panel.isKeyWindow == true])
        }
    }
}
