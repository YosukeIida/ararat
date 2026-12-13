import AppKit
import AraratEngineAPI
import AraratKit
import OSLog

struct QuitEvidence {
    static func isQuit(_ url: String) -> Bool { url == "chrome://quit" || url == "chrome://quit/" }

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
                  let body = try? JSONSerialization.jsonObject(with: Data(row[2].utf8)) as? [String: Any],
                  let kind = body["kind"] as? [String: Any] else { return nil }
            if let tab = kind["Tab"] {
                guard let url = (tab as? [String: Any])?["url"] as? String else { return nil }
                tabs[row[1]] = url
            }
        }
        return tabs
    }
}

@MainActor
final class ClosingAllCheck {
    enum Phase {
        case start, seed, windows, pause, ready, query, commit, wait, selection, selected, retry, cleanup
        case retryQuery, retryCommit, armed, firstDialog, bothClosing, secondDialog, closed, teardown
    }

    let scenario: String
    var phase = Phase.start
    var values: [String: Any] = [:]
    var result: [String: Any] {
        values.merging(["case": scenario, "pid": getpid(), "step": String(describing: phase)]) { _, new in new }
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

    init(_ scenario: String) { self.scenario = scenario }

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
                guard let self, let modal = NSApp.modalWindow,
                      let button = self.waitButton(modal) else { return }
                timer.invalidate()
                self.answers += 1
                self.values["wait_answers"] = self.answers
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

    func tick(_ root: Runtime, _ a: any ARWindowHostAPI) {
        guard let adapter = root.adapter else { return }
        let session = adapter.session
        func fail(_ reason: String) {
            waitTimer?.invalidate()
            values["error"] = reason
            root.finishBrowserCheck(ok: false, values: result)
        }
        func kept() -> [String] { session.queue.sync { session.store?.keptWindows().map(\.id).sorted() ?? [] } }
        func tabs(_ host: any ARWindowHostAPI) -> [any ARTabAPI] { host.tabs() as? [any ARTabAPI] ?? [] }
        func active(_ host: any ARWindowHostAPI) -> (any ARTabAPI)? {
            tabs(host).first { $0.itemId != nil && $0.itemId == host.activeItemId() && !$0.isLoading }
        }
        let overlap = scenario == "overlap"
        do {
            if phase == .start {
                guard ["command", "recovery", "overlap"].contains(scenario) else { fail("unknown case"); return }
                guard a.hasBrowser(), let row = root.snapshot.spaces.first(where: { $0.id == "default" })?.today.first,
                      let url = row.url else { return }
                seed = row.id
                adapter.select(id: seed, url: url)
                phase = .seed
                return
            }
            if phase == .seed {
                guard active(a)?.itemId == seed else { return }
                let child = try root.openRegularWindow(space: "default")
                child.adapter?.openCommandURL("about:blank?closing-b", expectedSpace: "default", profile: "Default")
                phase = .windows
                return
            }
            if phase == .closed {
                values["kept_after"] = kept()
                guard root.children.isEmpty, kept() == [root.windowID], !a.isClosing(), !a.isClosingAll(),
                      let rows = root.captureCheckRows(), let urls = QuitEvidence.tabURLs(rows),
                      urls[childItem] != nil else { return }
                if overlap {
                    guard tabs(a).contains(where: { $0.liveId == childLive && $0.itemId == childItem }),
                          session.queue.sync(execute: { session.store?.liveWindow(item: childItem) }) == root.windowID else { return }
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
            let items = a.downloads()
            func paused() -> Bool {
                hosts.allSatisfy { $0.checkInProgressDownloadCount() == 2 } && downloads.count == 2 &&
                    downloads.allSatisfy { id in items.contains { $0["id"] as? String == id && $0["paused"] as? Bool == true && $0["state"] as? Int == 0 } }
            }
            switch phase {
            case .windows:
                guard let first = active(a), let second = active(b), let item = second.itemId,
                      item != seed, first.itemId == seed, kept() == [root.windowID, child.windowID].sorted(),
                      let port = root.promptFixturePort else { return }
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
                guard paused() else { return }
                values["downloads"] = downloads
                a.window().makeKeyAndOrderFront(nil)
                phase = .ready
            case .ready:
                guard a.window().isKeyWindow, let rows = root.captureCheckRows(), let urls = QuitEvidence.tabURLs(rows) else { return }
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
                    phase = .wait
                    a.checkNavigate("chrome://quit", disposition: "current")
                }
            case .query:
                guard let bar = root.commandPresenter?.controller, bar.isOpen else { return }
                bar.update(query: "chrome://quit")
                phase = .commit
            case .commit:
                guard let bar = root.commandPresenter?.controller, bar.result.rows.indices.contains(bar.selectedIndex),
                      case .openUrl(let url) = bar.result.rows[bar.selectedIndex].target, QuitEvidence.isQuit(url) else { return }
                started = Date()
                armWait()
                phase = .wait
                bar.commit(forceNewTab: false)
            case .wait, .retry:
                let retry = phase == .retry
                guard answers == (retry ? 2 : 1), NSApp.modalWindow == nil else { return }
                let restored = record(retry ? "retry" : "wait", hosts, expected: retry ? [] : [true, false], closing: [false, false])
                let logged = try lifecycle(retry: retry)
                if !retry {
                    guard let rows = root.captureCheckRows(), let urls = QuitEvidence.tabURLs(rows),
                          let selected = checkWindowSelection(rows, windowID: root.windowID) else { return }
                    let quit = urls.filter { QuitEvidence.isQuit($0.value) }
                    values["tabs_after"] = urls.count
                    values["quit_rows"] = quit.count
                    values["selected_id"] = selected
                    values["quit_selected"] = quit[selected] != nil
                    guard initial.keys.allSatisfy({ urls[$0] != nil }), urls[selected] != nil,
                          scenario == "command" ? quit.count <= 1 : QuitEvidence.recoveryRows(initial, urls)
                    else { fail("tab records"); return }
                }
                guard restored, paused() else { fail("Wait state"); return }
                guard logged else {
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
                guard let rows = root.captureCheckRows(), let urls = QuitEvidence.tabURLs(rows) else { return }
                for (index, runtime) in [root, child].enumerated() {
                    guard let id = active(hosts[index])?.itemId, urls[id] == "about:blank?after-wait-\(index)",
                          checkWindowSelection(rows, windowID: runtime.windowID) == id else { return }
                }
                guard let first = initial[seed], let second = initial[childItem] else { fail("missing initial tabs"); return }
                adapter.select(id: seed, url: first)
                child.adapter?.select(id: childItem, url: second)
                phase = .selected
            case .selected:
                guard let rows = root.captureCheckRows(), active(a)?.itemId == seed, active(b)?.itemId == childItem,
                      checkWindowSelection(rows, windowID: root.windowID) == seed,
                      checkWindowSelection(rows, windowID: child.windowID) == childItem else { return }
                guard record("selected", hosts, expected: [true, false], closing: [false, false]), paused()
                    else { fail("selection"); return }
                a.window().makeKeyAndOrderFront(nil)
                root.openCommandBar(.newTab)
                phase = .retryQuery
            case .retryQuery:
                guard let bar = root.commandPresenter?.controller, bar.isOpen else { return }
                bar.update(query: "quit")
                phase = .retryCommit
            case .retryCommit:
                guard let bar = root.commandPresenter?.controller, let row = bar.result.rows.first(where: {
                    if case .command(let id) = $0.target { return id == "quit" }
                    return false
                }) else { return }
                phase = .retry
                offsets = hosts.map { $0.checkClosingEvents().count }
                armWait()
                bar.commit(row)
            case .cleanup:
                guard hosts.allSatisfy({ $0.checkInProgressDownloadCount() == 0 }),
                      downloads.allSatisfy({ id in items.contains { $0["id"] as? String == id && $0["state"] as? Int == 2 } }) else { return }
                values["cancelled"] = downloads
                if scenario == "command" { root.finishBrowserCheck(ok: true, values: result); return }
                phase = .closed
                b.close()
            case .armed:
                guard active(a)?.checkHasBeforeUnload() == true, active(b)?.checkHasBeforeUnload() == true,
                      unloadDialog(for: a.window()) == nil, unloadDialog(for: b.window()) == nil else { return }
                a.close()
                phase = .firstDialog
            case .firstDialog:
                guard a.isClosing(), !b.isClosing(), let dialog = unloadDialog(for: a.window()) else { return }
                firstAlert = dialog.window
                values["alert_A"] = dialog.window.windowNumber
                values["has_parent_A"] = dialog.window.sheetParent != nil || dialog.window.parent != nil
                b.close()
                phase = .bothClosing
            case .bothClosing:
                guard let dialog = unloadDialog(for: a.window(), matching: firstAlert), b.isClosing() else { return }
                secondAlert = unloadDialog(for: b.window(), excluding: firstAlert)?.window
                if dialog.window.sheetParent != nil || dialog.window.parent != nil, secondAlert == nil { return }
                values["early_B"] = secondAlert != nil
                guard record("pending", hosts, expected: [], closing: [true, true]) else { fail("overlap"); return }
                phase = .secondDialog
                dialog.stay.performClick(nil)
            case .secondDialog:
                guard !a.isClosing(), firstAlert?.isVisible == false,
                      let dialog = unloadDialog(for: b.window(), matching: secondAlert, excluding: firstAlert) else { return }
                secondAlert = dialog.window
                values["alert_B"] = dialog.window.windowNumber
                values["has_parent_B"] = dialog.window.sheetParent != nil || dialog.window.parent != nil
                guard record("stay", hosts, expected: [false], closing: [false, true]) else { fail("Stay state"); return }
                adapter.beginTabHandoff()
                _ = try session.queue.sync { try session.store?.selectItem(windowId: root.windowID, id: childItem) }
                values["source_live"] = childLive
                phase = .closed
                dialog.leave.performClick(nil)
            default: break
            }
        } catch { fail(String(describing: error)) }
    }

}
