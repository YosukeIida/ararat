import AppKit
import AraratEngineAPI
import AraratKit
import OSLog
import os

struct QuitEvidence {
    static func isQuit(_ url: String) -> Bool { url == "chrome://quit" || url == "chrome://quit/" }

    static func commandRows(_ before: [String: String], _ after: [String: String]) -> Bool {
        let ordinary = after.filter { !isQuit($0.value) }
        return ordinary.keys == before.keys && after.count <= before.count + 1
    }

    static func recoveryRows(_ before: [String: String], _ after: [String: String]) -> Bool {
        before.keys == after.keys && !after.values.contains(where: isQuit)
    }

    static func matches(_ lines: [String], retry: Bool) -> Bool {
        let expected = ["quit_confirmation origin=engineAttemptExit outcome=bypassed", "quit_downloads_cancelled"]
            + (retry ? ["appkit_terminate", "quit_downloads_cancelled"] : [])
        return lines.map { line in
            if line.hasPrefix("quit_downloads_cancelled ") { return "quit_downloads_cancelled" }
            if line.hasPrefix("appkit_terminate origin=") { return "appkit_terminate" }
            return line
        } == expected
    }

    static func tabURLs(_ rows: [[String]]) -> [String: String]? {
        var tabs: [String: String] = [:]
        for row in rows where row.first == "item" {
            guard row.count == 3,
                  let body = try? JSONSerialization.jsonObject(with: Data(row[2].utf8)) as? [String: Any] else { return nil }
            if let name = body["kind"] as? String, name == "Container" || name == "Folder" { continue }
            guard let kind = body["kind"] as? [String: Any], kind.count == 1 else { return nil }
            if kind["Split"] is [String: Any] { continue }
            guard let tab = kind["Tab"] as? [String: Any], let url = tab["url"] as? String,
                  tabs.updateValue(url, forKey: row[1]) == nil else { return nil }
        }
        return tabs
    }
}

@MainActor
final class ClosingAllCheck {
    enum Phase: Int {
        case start, seed, windows, pause, ready, query, commit, wait, selection, selected, retry, cleanup
        case retryQuery, retryCommit, armed, firstDialog, bothClosing, secondDialog, closed, teardown
    }

    let scenario: String
    var phase = Phase.start {
        didSet { progress("enter \(phase)") }
    }
    private nonisolated static let latest = OSAllocatedUnfairLock(initialState: Data())
    private var attempts = 0
    private var condition = ""
    private var entered = 0.0
    private var returned = 0.0
    private var actionState = (name: "", started: 0.0, finished: 0.0)

    nonisolated static func watchdogDetails() -> [String: Any]? {
        let (data, now) = latest.withLock { ($0, ProcessInfo.processInfo.systemUptime) }
        guard var state = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else { return nil }
        state["watchdog_at"] = now
        return state
    }

    private var timing: [String: Any] {
        ["tick_started": entered, "tick_finished": returned, "action": actionState.name,
         "action_started": actionState.started, "action_finished": actionState.finished]
    }

    private func progress(_ wait: String, trace: Bool = false) {
        let changed = condition != wait
        condition = wait
        let state = timing.merging(["case": scenario, "pid": getpid(), "step": String(describing: phase),
            "phase": phase.rawValue, "attempts": attempts, "wait": wait, "ready": values["ready"] ?? [:]]) { _, new in new }
        guard let data = try? JSONSerialization.data(withJSONObject: state, options: .sortedKeys) else { return }
        Self.latest.withLock { $0 = data }
        if changed || trace { FileHandle.standardError.write(Data("ararat-trace: closing-all ".utf8) + data + Data([10])) }
    }
    var values: [String: Any] = [:]
    var result: [String: Any] {
        var result = values.merging(timing) { _, new in new }
        result["case"] = scenario
        result["pid"] = getpid()
        result["step"] = String(describing: phase)
        result["wait"] = condition
        return result
    }
    var offsets = [Int]()
    var downloads = [String]()
    var initial = [String: String]()
    var started = Date()
    var answers = 0
    var waitTimer: Timer?
    var seed = ""
    var childItem = ""
    var childLive = ""
    var firstAlert: NSWindow?
    var secondAlert: NSWindow?

    init(_ scenario: String) {
        self.scenario = scenario
        progress("startup")
    }

    private func views(_ view: NSView) -> [NSView] { [view] + view.subviews.flatMap(views) }

    private func buttons(_ all: [NSView]) -> [NSButton] {
        all.compactMap { $0 as? NSButton }.filter { $0.isEnabled && !$0.isHiddenOrHasHiddenAncestor }
    }

    private func waitButton(_ window: NSWindow) -> NSButton? {
        guard window.isVisible, window.sheetParent == nil, let content = window.contentView else { return nil }
        let all = views(content)
        let labels = all.compactMap { ($0 as? NSTextField)?.stringValue }
        let choices = buttons(all)
        guard labels.contains("Downloads are in progress"), labels.contains("Quit Ararat anyway?"),
              choices.contains(where: { $0.title == "Quit" }) else { return nil }
        return choices.first { $0.keyEquivalent == "\r" && $0.title.lowercased() == "continue downloading" }
    }

    private func armWait() {
        let timer = Timer(timeInterval: 0.05, repeats: true) { [weak self] timer in
            MainActor.assumeIsolated {
                guard let self, let modal = NSApp.modalWindow else { return }
                guard let button = self.waitButton(modal) else {
                    self.progress("unmatched download modal \(modal.windowNumber)")
                    return
                }
                timer.invalidate()
                self.answers += 1
                self.values["wait_answers"] = self.answers
                self.progress("dismiss download modal")
                button.performClick(nil)
            }
        }
        waitTimer = timer
        RunLoop.main.add(timer, forMode: .modalPanel)
    }

    private func unloadDialog(for owner: NSWindow, matching known: NSWindow? = nil,
                              excluding excluded: NSWindow? = nil) -> (window: NSWindow, leave: NSButton, stay: NSButton)? {
        let matches = NSApp.windows.compactMap { window -> (NSWindow, NSButton, NSButton)? in
            guard window.isVisible, window !== owner, window !== excluded, known == nil || window === known,
                  let content = window.contentView else { return nil }
            if let parent = window.sheetParent ?? window.parent, parent !== owner { return nil }
            let choices = buttons(views(content))
            guard let leave = choices.first(where: { $0.title == "Leave" }),
                  let stay = choices.first(where: { $0.title == "Cancel" && $0.keyEquivalent == "\u{1b}" }) else { return nil }
            return (window, leave, stay)
        }
        return matches.count == 1 ? matches[0] : nil
    }

    private func lifecycle(retry: Bool) throws -> Bool {
        let store = try OSLogStore(scope: .currentProcessIdentifier)
        let entries = try store.getEntries(at: store.position(date: started))
        let lines = entries.compactMap { entry -> String? in
            guard let log = entry as? OSLogEntryLog, log.processIdentifier == getpid(), log.date >= started,
                  log.subsystem == "net.iodine2.ararat", log.category == "lifecycle" else { return nil }
            let line = log.composedMessage
            return line.hasPrefix("quit_confirmation origin=engineAttemptExit ") ||
                line.hasPrefix("quit_downloads_cancelled ") || line.hasPrefix("appkit_terminate ") ? line : nil
        }
        values["lifecycle"] = lines
        return QuitEvidence.matches(lines, retry: retry)
    }

    private func record(_ key: String, _ hosts: [any ARWindowHostAPI], expected: [Bool], closing: [Bool]) -> Bool {
        var valid = true
        for (index, host) in hosts.enumerated() {
            let events = host.checkClosingEvents().dropFirst(offsets[index]).map(\.boolValue)
            let trying = host.checkTryingToQuit(), all = host.isClosingAll(), individual = host.isClosing()
            values[key + (index == 0 ? "_A" : "_B")] = [
                "events": events, "trying_to_quit": trying, "closing_all": all, "closing": individual,
                "blocking": host.checkInProgressDownloadCount(), "active": host.activeItemId() ?? ""]
            if events != expected || trying || all || individual != closing[index] { valid = false }
        }
        return valid
    }

    func perform(_ next: Phase, _ action: @escaping @MainActor () -> Void) {
        phase = next
        let timer = Timer(timeInterval: 0, repeats: false) { _ in
            MainActor.assumeIsolated {
                let outer = self.actionState
                self.actionState = (String(describing: next), ProcessInfo.processInfo.systemUptime, 0)
                self.progress(self.condition, trace: true)
                action()
                self.actionState.finished = ProcessInfo.processInfo.systemUptime
                self.progress(self.condition, trace: true)
                if outer.started > outer.finished {
                    self.actionState = outer
                    self.progress(self.condition, trace: true)
                }
            }
        }
        RunLoop.main.add(timer, forMode: .common)
        RunLoop.main.add(timer, forMode: .modalPanel)
    }

    func tick(_ root: Runtime, _ a: any ARWindowHostAPI) {
        attempts = root.browserCheckAttempts
        entered = ProcessInfo.processInfo.systemUptime
        progress(condition)
        defer {
            returned = ProcessInfo.processInfo.systemUptime
            progress(condition)
        }
        if phase == .wait || phase == .retry {
            guard NSApp.modalWindow == nil else { return }
            guard answers == (phase == .retry ? 2 : 1) else { progress("download confirmation"); return }
        }
        guard let adapter = root.adapter else { progress("adapter"); return }
        let session = adapter.session
        func fail(_ reason: String) {
            waitTimer?.invalidate()
            values["error"] = reason
            root.finishBrowserCheck(ok: false, values: result)
        }
        func kept() -> [String] { session.queue.sync { session.store?.keptWindows().map(\.id).sorted() ?? [] } }
        func tabs(_ host: any ARWindowHostAPI) -> [any ARTabAPI] { host.tabs() as? [any ARTabAPI] ?? [] }
        func active(_ host: any ARWindowHostAPI) -> (any ARTabAPI)? {
            tabs(host).first { $0.itemId != nil && $0.itemId == host.activeItemId() && !$0.isLoading && $0.navigationCount > 0 }
        }
        let overlap = scenario == "overlap"
        do {
            if phase == .start {
                guard ["command", "recovery", "overlap"].contains(scenario) else { fail("unknown case"); return }
                guard a.window().isKeyWindow else {
                    NSApp.activate(ignoringOtherApps: true)
                    a.window().makeKeyAndOrderFront(nil)
                    progress("initial key window")
                    return
                }
                guard a.hasBrowser(), let row = root.snapshot.spaces.first(where: { $0.id == "default" })?.today.first,
                      row.url != nil else { progress("seed"); return }
                seed = row.id
                root.selectCheckSeed(row)
                phase = .seed
                return
            }
            if phase == .seed {
                guard active(a)?.itemId == seed, root.snapshot.selectedId == seed else {
                    progress("seed navigation \(root.checkSeedSelectionStage)"); return
                }
                let child = try root.openRegularWindow(space: "default")
                child.adapter?.openCommandURL("about:blank?closing-b", expectedSpace: "default", profile: "Default")
                phase = .windows
                return
            }
            if phase == .closed {
                guard root.children.isEmpty else { progress("B close"); return }
                let remaining = kept()
                values["kept_after"] = remaining
                guard remaining == [root.windowID], !a.isClosing(), !a.isClosingAll() else { progress("A only"); return }
                guard let rows = root.captureCheckRows() else { progress("read after close"); return }
                guard let urls = QuitEvidence.tabURLs(rows) else { fail("invalid item after close"); return }
                guard urls[childItem] != nil else { progress("retained B item"); return }
                if overlap {
                    guard tabs(a).contains(where: { $0.liveId == childLive && $0.itemId == childItem }),
                          session.queue.sync(execute: { session.store?.liveWindow(item: childItem) }) == root.windowID else { progress("live transfer to A"); return }
                    values["transferred_live"] = childLive
                    adapter.endTabHandoff(replayKeySelection: false)
                }
                values["child_item_kept"] = childItem
                phase = .teardown
                if overlap {
                    let timer = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self, weak root] timer in
                        MainActor.assumeIsolated {
                            guard let self, let host = root?.host else { timer.invalidate(); return }
                            if host.isClosingAll(), let dialog = self.unloadDialog(for: host.window(), excluding: self.secondAlert) {
                                dialog.leave.performClick(nil)
                            }
                        }
                    }
                    RunLoop.main.add(timer, forMode: .modalPanel)
                }
                root.finishBrowserCheck(ok: true, values: result)
                return
            }
            guard let child = root.children.first, let b = child.host else { fail("missing B"); return }
            let hosts = [a, b]
            let items = overlap ? [] : a.downloads()
            func paused() -> Bool {
                hosts.allSatisfy { $0.checkInProgressDownloadCount() == 2 } && downloads.count == 2 &&
                    downloads.allSatisfy { id in items.contains { $0["id"] as? String == id && $0["paused"] as? Bool == true && $0["state"] as? Int == 0 } }
            }
            switch phase {
            case .windows:
                guard let first = active(a), let second = active(b), let item = second.itemId,
                      item != seed, first.itemId == seed, kept() == [root.windowID, child.windowID].sorted(),
                      second.url == "about:blank?closing-b" else { progress("two committed tabs and kept windows"); return }
                childItem = item
                childLive = second.liveId
                values["A"] = root.windowID
                values["B"] = child.windowID
                values["kept_before"] = kept()
                offsets = hosts.map { $0.checkClosingEvents().count }
                if overlap {
                    first.prepareCheckBeforeUnload()
                    second.prepareCheckBeforeUnload()
                    phase = .armed
                    return
                }
                if let error = root.promptFixtureError { fail(error); return }
                guard let port = root.promptFixturePort else { progress("fixture port"); return }
                guard !a.prepareDownloadsCheckDirectory("custom").isEmpty else { fail("download directory"); return }
                for host in hosts { host.checkNavigate("http://127.0.0.1:\(port)/pausable-download", disposition: "current") }
                phase = .pause
            case .pause:
                for item in items {
                    guard let id = item["id"] as? String, !downloads.contains(id),
                          (item["name"] as? String)?.contains("pausable-check") == true,
                          (item["received"] as? Int64 ?? 0) > 0, item["running"] as? Bool == true else { continue }
                    guard a.performDownloadAction("pause", identifier: id) else { fail("pause"); return }
                    downloads.append(id)
                }
                guard paused() else { progress("paused \(downloads.count)/2 blocking \(a.checkInProgressDownloadCount())"); return }
                values["downloads"] = downloads
                a.window().makeKeyAndOrderFront(nil)
                phase = .ready
            case .ready:
                let rows = root.captureCheckRows()
                let urls = rows.flatMap(QuitEvidence.tabURLs)
                let key = a.window().isKeyWindow
                values["ready"] = ["is_key": key, "app_active": NSApp.isActive,
                    "key_window": NSApp.keyWindow?.windowNumber ?? -1, "rows_nil": rows == nil, "urls_nil": urls == nil] as [String: Any]
                guard key else {
                    progress("A key window")
                    NSApp.activate(ignoringOtherApps: true)
                    a.window().makeKeyAndOrderFront(nil)
                    return
                }
                guard rows != nil else { progress("read baseline"); return }
                guard let urls else { fail("invalid baseline item"); return }
                guard urls[seed] != nil, urls[childItem] != nil else { progress("persisted A and B tabs"); return }
                initial = urls
                values["tabs_before"] = urls.count
                guard paused(), !urls.values.contains(where: QuitEvidence.isQuit),
                      record("before", hosts, expected: [], closing: [false, false]) else { fail("baseline"); return }
                if scenario == "command" {
                    root.openCommandBar(.newTab)
                    phase = .query
                } else {
                    started = Date()
                    armWait()
                    perform(.wait) { a.checkNavigate("chrome://quit", disposition: "current") }
                }
            case .query:
                guard let bar = root.commandPresenter?.controller, bar.isOpen else { progress("command bar open"); return }
                bar.update(query: "chrome://quit")
                phase = .commit
            case .commit:
                guard let bar = root.commandPresenter?.controller, bar.result.rows.indices.contains(bar.selectedIndex),
                      case .openUrl(let url) = bar.result.rows[bar.selectedIndex].target, QuitEvidence.isQuit(url) else { progress("selected quit URL"); return }
                started = Date()
                armWait()
                perform(.wait) { bar.commit(forceNewTab: false) }
            case .wait, .retry:
                let retry = phase == .retry
                let restored = record(retry ? "retry" : "wait", hosts, expected: retry ? [] : [true, false], closing: [false, false])
                let logged = try lifecycle(retry: retry)
                if !retry {
                    guard let rows = root.captureCheckRows() else { progress("read after Wait"); return }
                    guard let urls = QuitEvidence.tabURLs(rows) else { fail("invalid item after Wait"); return }
                    guard let selected = checkWindowSelection(rows, windowID: root.windowID) else { progress("A selection"); return }
                    let quit = urls.filter { QuitEvidence.isQuit($0.value) }
                    values["tabs_after"] = urls.count
                    values["quit_rows"] = quit.count
                    values["selected_id"] = selected
                    values["quit_selected"] = quit[selected] != nil
                    guard urls[selected] != nil,
                          scenario == "command" ? QuitEvidence.commandRows(initial, urls) : QuitEvidence.recoveryRows(initial, urls)
                    else { fail("tab records"); return }
                }
                guard restored, paused() else { fail("Wait state"); return }
                guard logged else {
                    progress("lifecycle \((values["lifecycle"] as? [String])?.count ?? 0)/\(retry ? 4 : 2)")
                    if let lines = values["lifecycle"] as? [String], lines.count >= (retry ? 4 : 2) { fail("lifecycle order") }
                    return
                }
                if retry || scenario == "command" {
                    phase = .cleanup
                    for id in downloads where !a.performDownloadAction("cancel", identifier: id) { fail("cancel"); return }
                } else {
                    for (index, runtime) in [root, child].enumerated() {
                        runtime.adapter?.openCommandURL("about:blank?after-wait-\(index)", expectedSpace: "default", profile: "Default")
                    }
                    phase = .selection
                }
            case .selection:
                guard let rows = root.captureCheckRows() else { progress("read selection"); return }
                guard let urls = QuitEvidence.tabURLs(rows) else { fail("invalid selection item"); return }
                for (index, runtime) in [root, child].enumerated() {
                    guard let id = active(hosts[index])?.itemId, urls[id] == "about:blank?after-wait-\(index)",
                          checkWindowSelection(rows, windowID: runtime.windowID) == id else { progress("new selection \(index)"); return }
                }
                guard let first = initial[seed], let second = initial[childItem] else { fail("missing initial tabs"); return }
                adapter.select(id: seed, url: first)
                child.adapter?.select(id: childItem, url: second)
                phase = .selected
            case .selected:
                guard let rows = root.captureCheckRows(), active(a)?.itemId == seed, active(b)?.itemId == childItem,
                      checkWindowSelection(rows, windowID: root.windowID) == seed,
                      checkWindowSelection(rows, windowID: child.windowID) == childItem else { progress("original selections"); return }
                guard record("selected", hosts, expected: [true, false], closing: [false, false]), paused()
                    else { fail("selection"); return }
                a.window().makeKeyAndOrderFront(nil)
                root.openCommandBar(.newTab)
                phase = .retryQuery
            case .retryQuery:
                guard let bar = root.commandPresenter?.controller, bar.isOpen else { progress("command bar open"); return }
                bar.update(query: "quit")
                phase = .retryCommit
            case .retryCommit:
                guard let bar = root.commandPresenter?.controller, let row = bar.result.rows.first(where: {
                    if case .command(let id) = $0.target { return id == "quit" }
                    return false
                }) else { progress("Quit command"); return }
                offsets = hosts.map { $0.checkClosingEvents().count }
                armWait()
                perform(.retry) { bar.commit(row) }
            case .cleanup:
                guard hosts.allSatisfy({ $0.checkInProgressDownloadCount() == 0 }),
                      downloads.allSatisfy({ id in items.contains { $0["id"] as? String == id && $0["state"] as? Int == 2 } }) else { progress("cancelled downloads"); return }
                values["cancelled"] = downloads
                if scenario == "command" { root.finishBrowserCheck(ok: true, values: result); return }
                perform(.closed) { b.close() }
            case .armed:
                guard active(a)?.checkHasBeforeUnload() == true, active(b)?.checkHasBeforeUnload() == true,
                      unloadDialog(for: a.window()) == nil, unloadDialog(for: b.window()) == nil else { progress("beforeunload handlers"); return }
                perform(.firstDialog) { a.close() }
            case .firstDialog:
                guard a.isClosing(), !b.isClosing(), let dialog = unloadDialog(for: a.window()) else { progress("A alert closing=\(a.isClosing())"); return }
                firstAlert = dialog.window
                values["alert_A"] = dialog.window.windowNumber
                values["has_parent_A"] = dialog.window.sheetParent != nil || dialog.window.parent != nil
                perform(.bothClosing) { b.close() }
            case .bothClosing:
                guard let dialog = unloadDialog(for: a.window(), matching: firstAlert), b.isClosing() else { progress("A alert and B closing=\(b.isClosing())"); return }
                secondAlert = unloadDialog(for: b.window(), excluding: firstAlert)?.window
                if dialog.window.sheetParent != nil || dialog.window.parent != nil, secondAlert == nil { progress("parented B alert"); return }
                values["early_B"] = secondAlert != nil
                guard record("pending", hosts, expected: [], closing: [true, true]) else { fail("overlap"); return }
                perform(.secondDialog) { dialog.stay.performClick(nil) }
            case .secondDialog:
                guard !a.isClosing(), firstAlert?.isVisible == false else { progress("A Cancel"); return }
                guard let dialog = unloadDialog(for: b.window(), matching: secondAlert, excluding: firstAlert) else {
                    progress("distinct B alert closing=\(b.isClosing())"); return
                }
                secondAlert = dialog.window
                values["alert_B"] = dialog.window.windowNumber
                values["has_parent_B"] = dialog.window.sheetParent != nil || dialog.window.parent != nil
                guard record("stay", hosts, expected: [false], closing: [false, true]) else { fail("Stay state"); return }
                progress("set handoff selection")
                adapter.beginTabHandoff()
                _ = try session.queue.sync { try session.store?.selectItem(windowId: root.windowID, id: childItem) }
                values["source_live"] = childLive
                perform(.closed) { dialog.leave.performClick(nil) }
            default: break
            }
        } catch { fail(String(describing: error)) }
    }

}
