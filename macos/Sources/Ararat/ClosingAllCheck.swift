import AppKit
import AraratEngineAPI
import AraratKit
import OSLog
import os

struct QuitEvidence {
    static func isQuit(_ url: String) -> Bool { url == "chrome://quit" || url == "chrome://quit/" }

    static func commandRows(_ before: [String: String], _ after: [String: String]) -> Bool {
        let ordinary = after.filter { category($0.value) != "downloads" }
        return ordinary == before && after.count == before.count + 1 && !after.values.contains(where: isQuit)
    }

    static func modalQuit(added: [String], selected: String, core: [String: [String: String]],
                          strips: [String: [[String: String]]], window: String) -> (item: String, live: String)? {
        guard !selected.isEmpty, added == [selected], core[selected]?["category"] == "quit",
              let live = core[selected]?["live"], !live.isEmpty,
              binding(item: selected, live: live, owner: window, strips: strips) == "matched" else { return nil }
        return (selected, live)
    }

    static func commandIssue(_ modal: (item: String, live: String)?, selected: String, live: String?) -> String? {
        guard let modal else { return "missing modal quit tab" }
        guard selected == modal.item else { return "command item changed" }
        guard live == modal.live else { return "command live changed" }
        return nil
    }

    static func ordinaryTab(_ item: String, selected: String, active: String, snapshot: String?, space: String?) -> Bool {
        selected == item && active == item && snapshot == item && space == "default"
    }

    static func commandNative(_ strips: [String: [[String: String]]], core: [String: [String: String]],
                              window: String, selected: String, active: String) -> Bool {
        guard core.values.allSatisfy({ $0["binding"] == "matched" || $0["binding"] == "unmapped" }) else { return false }
        let tabs = strips.values.joined()
        let downloads = tabs.filter { $0["category"] == "downloads" }
        guard downloads.count == 1, let item = downloads.first?["item"],
              !item.isEmpty, item == selected, item == active, core[item]?["owner"] == window,
              core[item]?["category"] == "downloads", core[item]?["binding"] == "matched" else { return false }
        return tabs.allSatisfy { tab in
            guard let id = tab["item"], !id.isEmpty, core[id]?["binding"] == "matched" else { return false }
            return tab["category"] != "quit" && tab["category"] != "empty"
        }
    }

    static func reuseNative(_ strips: [String: [[String: String]]], core: [String: [String: String]],
                            expected: [String: [String: String]], item: String, window: String) -> Bool {
        guard core == expected, core[item]?["category"] == "downloads", core[item]?["owner"] == window,
              core[item]?["binding"] == "matched", strips.values.joined().count == 3,
              strips.values.joined().filter({ $0["category"] == "downloads" }).count == 1,
              core.values.allSatisfy({ $0["binding"] == "matched" || $0["binding"] == "unmapped" }) else { return false }
        return strips.values.joined().allSatisfy { tab in
            guard let id = tab["item"], !id.isEmpty, let url = tab["url"], !url.isEmpty else { return false }
            return core[id]?["binding"] == "matched" && core[id]?["url"] == url
        }
    }

    static func sampleDue(_ delay: Double, continuedAt: Double, now: Double) -> Bool {
        continuedAt > 0 && now - continuedAt >= delay
    }

    static func recoveryRows(_ before: [String: String], _ after: [String: String]) -> Bool {
        before.keys == after.keys && !after.values.contains(where: isQuit)
    }

    static func category(_ url: String) -> String {
        if isQuit(url) { return "quit" }
        switch url {
        case "chrome://downloads", "chrome://downloads/": return "downloads"
        case "": return "empty"
        case "about:blank": return "blank"
        case "about:blank?closing-b": return "child"
        case "chrome://newtab", "chrome://newtab/": return "newtab"
        default: return "other"
        }
    }

    static func binding(item: String, live: String, owner: String, strips: [String: [[String: String]]]) -> String {
        let matches = strips.flatMap { window, tabs in
            tabs.filter { $0["item"] == item || (!live.isEmpty && $0["live"] == live) }.map { (window, $0) }
        }
        if matches.isEmpty { return live.isEmpty && owner.isEmpty ? "unmapped" : "missing_native" }
        guard matches.count == 1, !live.isEmpty, matches[0].0 == owner,
              matches[0].1["item"] == item, matches[0].1["live"] == live else { return "mismatch" }
        return "matched"
    }

    static func lifecycle(_ messages: [String], after marker: String) -> [String] {
        guard let start = messages.firstIndex(of: marker) else { return [] }
        return messages.dropFirst(start + 1).filter { line in
            line.hasPrefix("quit_confirmation origin=engineAttemptExit ") ||
                line.hasPrefix("quit_downloads_cancelled ") || line.hasPrefix("appkit_terminate ")
        }
    }

    static func canLeave(_ state: [String: Any], selection: String?, item: String, live: String, owner: String) -> Bool {
        selection == item && state["selected"] as? String == item && state["snapshot_selected"] as? String == item &&
            state["shown"] as? Bool == true && state["closing"] as? Bool == false && state["closing_all"] as? Bool == false &&
            state["owner"] as? String == owner && state["mapped_live"] as? String == live
    }

    static func transferIssue(atClose: [String: Any], item: String, hasLive: Bool, ownedByA: Bool) -> String? {
        if hasLive && ownedByA { return nil }
        if let selected = atClose["selected"] as? String, selected != item, atClose["owner"] as? String == "" {
            return "selection_changed_and_unowned_at_close"
        }
        return hasLive ? "owner_mismatch" : "live_missing_in_A"
    }

    static func expected(retry: Bool) -> [String] {
        ["quit_confirmation origin=engineAttemptExit outcome=bypassed", "quit_downloads_cancelled"]
            + (retry ? ["appkit_terminate", "quit_downloads_cancelled"] : [])
    }

    static func events(_ lines: [String]) -> [String] {
        lines.map { line in
            if line.hasPrefix("quit_downloads_cancelled ") { return "quit_downloads_cancelled" }
            if line.hasPrefix("appkit_terminate origin=") { return "appkit_terminate" }
            return line
        }
    }

    static func missing(_ lines: [String], retry: Bool) -> [String] {
        var remaining = expected(retry: retry)
        for event in events(lines) {
            if let index = remaining.firstIndex(of: event) { remaining.remove(at: index) }
        }
        return remaining
    }

    static func matches(_ lines: [String], retry: Bool) -> Bool {
        events(lines) == expected(retry: retry)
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
        case retryQuery, retryCommit, armed, firstDialog, bothClosing, secondDialog, closed, teardown, openDownloads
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
        var state = result
        state["phase"] = phase.rawValue
        state["attempts"] = attempts
        if !JSONSerialization.isValidJSONObject(state) {
            state = ["snapshot_error": true, "phase": phase.rawValue, "attempts": attempts, "wait": wait,
                     "case": scenario, "pid": getpid(), "step": String(describing: phase)]
        }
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
    private let marker = "closing_all_begin " + UUID().uuidString
    var answers = 0
    var waitTimer: Timer?
    var seed = ""
    var childItem = ""
    var childLive = ""
    private let otherSpace = "closing-downloads"
    private var reuseItem = ""
    private var reuseLive = ""
    private var baselineCore = [String: [String: String]]()
    private var modalQuit: (item: String, live: String)?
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

    private func armWait(observe: (() -> Void)? = nil) {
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
                observe?()
                self.progress("dismiss download modal")
                self.continuedAt = ProcessInfo.processInfo.systemUptime
                self.values["continued_at"] = self.continuedAt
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

    private var continuedAt = 0.0
    private var reading = false
    private var nextRead = 0.0
    private var readDelay = 1.0

    private struct LifecycleRead {
        var count = 0
        var first: Date?
        var entries: [(date: Date, message: String)] = []
    }

    private nonisolated static func lifecycle() throws -> LifecycleRead {
        let store = try OSLogStore(scope: .currentProcessIdentifier)
        var read = LifecycleRead()
        for entry in try store.getEntries() {
            if read.count == 0 { read.first = entry.date }
            read.count += 1
            guard let log = entry as? OSLogEntryLog, log.processIdentifier == getpid(),
                  log.subsystem == "net.iodine2.ararat", log.category == "lifecycle" else { continue }
            read.entries.append((log.date, log.composedMessage))
        }
        return read
    }

    private func markQuit() {
        values["lifecycle_marker"] = marker
        values["lifecycle_started"] = Date().formatted(Date.ISO8601FormatStyle(includingFractionalSeconds: true))
        lifecycleLog.notice("\(self.marker, privacy: .public)")
    }

    private func readLifecycle(retry: Bool) {
        guard !reading, entered >= nextRead else { return }
        reading = true
        values["lifecycle_reading"] = true
        values["lifecycle_missing"] = QuitEvidence.missing(values["lifecycle"] as? [String] ?? [], retry: retry)
        values["lifecycle_reads"] = (values["lifecycle_reads"] as? Int ?? 0) + 1
        Task {
            do {
                let read = try await Task.detached { try Self.lifecycle() }.value
                let format = Date.ISO8601FormatStyle(includingFractionalSeconds: true)
                values["lifecycle_entry_count"] = read.count
                values["lifecycle_first"] = read.first?.formatted(format)
                values["lifecycle_entries"] = read.entries.map { ["date": $0.date.formatted(format), "message": $0.message] }
                let lines = QuitEvidence.lifecycle(read.entries.map { $0.message }, after: marker)
                values["lifecycle"] = lines
                values["lifecycle_missing"] = QuitEvidence.missing(lines, retry: retry)
            } catch {
                values["lifecycle_error"] = String(describing: error)
            }
            reading = false
            values["lifecycle_reading"] = false
            nextRead = ProcessInfo.processInfo.systemUptime + readDelay
            readDelay = min(16, readDelay * 2)
            progress(condition, trace: true)
        }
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
        func strip(_ host: any ARWindowHostAPI) -> [[String: String]] {
            tabs(host).map { ["item": $0.itemId ?? "", "live": $0.liveId, "url": $0.url, "category": QuitEvidence.category($0.url)] }
        }
        func transferState() -> [String: Any] {
            var state: [String: Any] = ["tabs": strip(a), "active": a.activeItemId() ?? "",
                                        "closing": a.isClosing(), "closing_all": a.isClosingAll()]
            session.queue.sync {
                guard let store = session.store else { return }
                let snapshot = store.snapshot(windowId: root.windowID)
                state["selected"] = store.selectedItem(windowId: root.windowID) ?? ""
                state["snapshot_selected"] = snapshot.selectedId ?? ""
                state["shown"] = snapshot.spaces.contains { space in
                    space.id == snapshot.shownSpaceId && (space.today + space.pinned + space.favorites).contains { $0.id == childItem }
                }
                state["owner"] = store.liveWindow(item: childItem) ?? ""
                state["mapped_live"] = store.liveTab(item: childItem) ?? ""
            }
            return state
        }
        let reuse = scenario == "reusespace" || scenario == "reusewindow"
        let command = scenario == "command" || reuse
        let overlap = scenario == "overlap"
        do {
            if phase == .start {
                guard command || overlap || scenario == "recovery" else { fail("unknown case"); return }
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
                if overlap, values["transfer_at_close"] == nil {
                    values["transfer_at_close"] = transferState()
                    adapter.endTabHandoff(replayKeySelection: true)
                    values["transfer_after_replay"] = transferState()
                }
                let remaining = kept()
                values["kept_after"] = remaining
                guard remaining == [root.windowID], !a.isClosing(), !a.isClosingAll() else { progress("A only"); return }
                guard let rows = root.captureCheckRows() else { progress("read after close"); return }
                guard let urls = QuitEvidence.tabURLs(rows) else { fail("invalid item after close"); return }
                guard urls[childItem] != nil else { progress("retained B item"); return }
                if overlap {
                    let transfer = transferState()
                    values["transfer_after"] = transfer
                    let hasLive = tabs(a).contains { $0.liveId == childLive && $0.itemId == childItem }
                    values["a_has_live"] = hasLive
                    values["store_live_window"] = transfer["owner"]
                    let ownedByA = transfer["owner"] as? String == root.windowID
                    values["transfer_issue"] = QuitEvidence.transferIssue(
                        atClose: values["transfer_at_close"] as? [String: Any] ?? [:],
                        item: childItem, hasLive: hasLive, ownedByA: ownedByA)
                    guard hasLive else { progress("a_has_live"); return }
                    guard ownedByA else { progress("store_live_window"); return }
                    values["transferred_live"] = childLive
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
            let target = scenario == "reusewindow" ? child : root
            let targetHost = scenario == "reusewindow" ? b : a
            func observe(_ stage: String, rows: [[String]], urls: [String: String]) {
                let strips = [root.windowID: strip(a), child.windowID: strip(b)]
                let nativeOnly = strips.values.joined().filter { urls[$0["item"] ?? ""] == nil }
                var core = [String: [String: String]]()
                session.queue.sync {
                    guard let store = session.store else { return }
                    for (item, url) in urls {
                        let owner = store.liveWindow(item: item) ?? ""
                        let live = store.liveTab(item: item) ?? ""
                        core[item] = ["url": url, "category": QuitEvidence.category(url), "owner": owner, "live": live,
                                      "binding": QuitEvidence.binding(item: item, live: live, owner: owner, strips: strips)]
                    }
                }
                let selected = checkWindowSelection(rows, windowID: root.windowID) ?? ""
                let active = a.activeItemId() ?? ""
                let selectedB = checkWindowSelection(rows, windowID: child.windowID) ?? ""
                let activeB = b.activeItemId() ?? ""
                let added = urls.keys.filter { self.initial[$0] == nil }.sorted()
                let baseline = stage == "tabs_baseline"
                if baseline { self.baselineCore = core }
                let ordinaryB = QuitEvidence.ordinaryTab(self.childItem, selected: selectedB, active: activeB,
                    snapshot: child.snapshot.selectedId, space: child.snapshot.shownSpaceId)
                if reuse {
                    let ordinaryA = QuitEvidence.ordinaryTab(self.seed, selected: selected, active: active,
                        snapshot: root.snapshot.selectedId, space: root.snapshot.shownSpaceId)
                    let otherOK = scenario == "reusewindow" ? ordinaryA : ordinaryB
                    let window = target.windowID
                    let snapshot = target.snapshot
                    let space = snapshot.spaces.first { $0.id == self.otherSpace }
                    let front = NSApp.orderedWindows.first { $0 === a.window() || $0 === b.window() }
                    let expectedFront = baseline ? a.window() : targetHost.window()
                    let focus = NSApp.isActive && front === expectedFront && NSApp.keyWindow === expectedFront
                    let profiles = hosts.map { $0.profileDirectory() }
                    let sameProfile = profiles == ["Default", "Default"] && space?.profileName == "Default"
                    let selection = checkWindowSelection(rows, windowID: window) ?? ""
                    let shown = snapshot.shownSpaceId ?? ""
                    let storedSpace = session.queue.sync { session.store?.snapshot(windowId: window).shownSpaceId }
                    let present = space?.today.contains { $0.id == self.reuseItem } == true
                    let ownerOK = core[self.reuseItem]?["owner"] == window && core[self.reuseItem]?["live"] == self.reuseLive
                        && core[self.reuseItem]?["binding"] == "matched"
                    self.values[stage + "_reuse"] = [
                        "profiles": profiles, "space": shown, "stored_space": storedSpace ?? "",
                        "in_other_space": present, "owner_ok": ownerOK, "other_ok": otherOK,
                        "snapshot_selected": snapshot.selectedId ?? "", "front": front?.windowNumber ?? -1,
                        "key": NSApp.keyWindow?.windowNumber ?? -1, "focus_ok": focus
                    ] as [String: Any]
                    if baseline || stage == "tabs_3s" {
                        let native = ownerOK && QuitEvidence.reuseNative(strips, core: core, expected: self.baselineCore,
                            item: self.reuseItem, window: window)
                        let valid = focus && sameProfile && present && storedSpace == shown && root.children.count == 1 &&
                            kept() == [root.windowID, child.windowID].sorted()
                        if baseline {
                            self.values["reuse_ready"] = valid && native && self.seed != self.reuseItem &&
                                self.childItem != self.reuseItem && core[self.seed]?["category"] == "blank" &&
                                core[self.childItem]?["category"] == "child" && ordinaryA && ordinaryB
                        } else {
                            self.values["tab_records_ok"] = self.initial == urls && selection == self.reuseItem &&
                                (scenario == "reusewindow" ? selected == self.seed : selectedB == self.childItem)
                            self.values["native_ok"] = valid && native && otherOK && self.values["reuse_owner_preserved"] as? Bool == true &&
                                shown == self.otherSpace &&
                                snapshot.selectedId == self.reuseItem && targetHost.activeItemId() == self.reuseItem
                        }
                    }
                    if baseline { self.values["reuse_owner_preserved"] = ownerOK }
                    if !ownerOK { self.values["reuse_owner_preserved"] = false }
                } else if stage == "tabs_modal" {
                    self.modalQuit = QuitEvidence.modalQuit(added: added, selected: selected, core: core,
                        strips: strips, window: root.windowID)
                } else if stage == "tabs_3s" {
                    let issue = QuitEvidence.commandIssue(self.modalQuit, selected: selected, live: core[selected]?["live"])
                    self.values["command_issue"] = issue
                    self.values["tab_records_ok"] = QuitEvidence.commandRows(self.initial, urls)
                        && urls[selected].map(QuitEvidence.category) == "downloads" && selected == self.modalQuit?.item
                    self.values["native_ok"] = issue == nil && ordinaryB &&
                        core.filter { $0.key != selected } == self.baselineCore &&
                        QuitEvidence.commandNative(strips, core: core,
                        window: root.windowID, selected: selected, active: active)
                }
                self.values[stage] = [
                    "at": ProcessInfo.processInfo.systemUptime, "core": core, "native": strips,
                    "native_only": nativeOnly.map { $0["live"] ?? "" },
                    "active_A": active, "active_B": activeB,
                    "selected_A": selected, "selected_B": selectedB, "added": added,
                    "removed": self.initial.keys.filter { urls[$0] == nil }.sorted()
                ] as [String: Any]
            }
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
                if reuse {
                    guard let next = try session.queue.sync(execute: {
                        try session.store?.createSpace(windowId: target.windowID, name: "Downloads", spaceId: otherSpace)
                    }) else { fail("create Downloads space"); return }
                    target.show(next)
                    target.adapter?.openCommandURL("chrome://downloads/", expectedSpace: otherSpace, profile: "Default")
                    phase = .openDownloads
                    return
                }
                a.window().makeKeyAndOrderFront(nil)
                phase = .ready
            case .openDownloads:
                guard let tab = active(targetHost), let item = tab.itemId, QuitEvidence.category(tab.url) == "downloads",
                      target.snapshot.shownSpaceId == otherSpace, target.snapshot.selectedId == item,
                      targetHost.profileDirectory() == "Default" else { progress("committed Downloads in other space"); return }
                reuseItem = item
                reuseLive = tab.liveId
                values["reuse_item"] = item
                values["reuse_live"] = reuseLive
                values["reuse_window"] = target.windowID
                let original = target === root ? seed : childItem
                guard let next = try session.queue.sync(execute: {
                    try session.store?.showSpaceSelectingTab(windowId: target.windowID, spaceId: "default", itemId: original)
                }) else { fail("restore ordinary tab"); return }
                target.showAndSelect(.success(next))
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
                guard let rows else { progress("read baseline"); return }
                guard let urls else { fail("invalid baseline item"); return }
                guard urls[seed] != nil, urls[childItem] != nil else { progress("persisted A and B tabs"); return }
                initial = urls
                observe("tabs_baseline", rows: rows, urls: urls)
                if reuse, values["reuse_ready"] as? Bool != true { progress("reuse baseline"); return }
                values["tabs_before"] = urls.count
                guard paused(), !urls.values.contains(where: QuitEvidence.isQuit),
                      record("before", hosts, expected: [], closing: [false, false]) else { fail("baseline"); return }
                if command {
                    root.openCommandBar(.newTab)
                    phase = .query
                } else {
                    armWait()
                    perform(.wait) { self.markQuit(); a.checkNavigate("chrome://quit", disposition: "current") }
                }
            case .query:
                guard let bar = root.commandPresenter?.controller, bar.isOpen else { progress("command bar open"); return }
                bar.update(query: "chrome://quit")
                phase = .commit
            case .commit:
                guard let bar = root.commandPresenter?.controller, bar.result.rows.indices.contains(bar.selectedIndex),
                      case .openUrl(let url) = bar.result.rows[bar.selectedIndex].target, QuitEvidence.isQuit(url) else { progress("selected quit URL"); return }
                armWait {
                    guard let rows = root.captureCheckRows(), let urls = QuitEvidence.tabURLs(rows) else {
                        self.values["tabs_modal_error"] = true
                        return
                    }
                    observe("tabs_modal", rows: rows, urls: urls)
                }
                perform(.wait) { self.markQuit(); bar.commit(forceNewTab: false) }
            case .wait, .retry:
                let retry = phase == .retry
                let restored = record(retry ? "retry" : "wait", hosts, expected: retry ? [] : [true, false], closing: [false, false])
                let lines = values["lifecycle"] as? [String] ?? []
                let logged = QuitEvidence.matches(lines, retry: retry)
                if !logged, values["lifecycle_error"] == nil, lines.count < QuitEvidence.expected(retry: retry).count {
                    readLifecycle(retry: retry)
                }
                let validState = restored && paused()
                if !retry { values["quit_reached"] = logged && validState }
                if !retry, !command || values["tabs_3s"] == nil {
                    guard let rows = root.captureCheckRows() else { progress("read after Wait"); return }
                    guard let urls = QuitEvidence.tabURLs(rows) else { fail("invalid item after Wait"); return }
                    let quit = urls.filter { QuitEvidence.isQuit($0.value) }
                    values["tabs_after"] = urls.count
                    if values["tabs_immediate"] == nil {
                        observe("tabs_immediate", rows: rows, urls: urls)
                    }
                    if command, QuitEvidence.sampleDue(1, continuedAt: continuedAt, now: entered), values["tabs_1s"] == nil {
                        observe("tabs_1s", rows: rows, urls: urls)
                    }
                    if command, QuitEvidence.sampleDue(3, continuedAt: continuedAt, now: entered), values["tabs_3s"] == nil {
                        observe("tabs_3s", rows: rows, urls: urls)
                    }
                    let selected = checkWindowSelection(rows, windowID: root.windowID) ?? ""
                    values["quit_rows"] = quit.count
                    values["selected_id"] = selected
                    values["quit_selected"] = quit[selected] != nil
                    values["downloads_rows"] = urls.values.filter { QuitEvidence.category($0) == "downloads" }.count
                    if scenario == "recovery" {
                        guard !selected.isEmpty else { progress("A selection"); return }
                        let valid = urls[selected] != nil && QuitEvidence.recoveryRows(initial, urls)
                        if !valid, values["tabs_invalid"] == nil { observe("tabs_invalid", rows: rows, urls: urls) }
                        values["tab_records_ok"] = valid && values["tabs_invalid"] == nil
                    }
                }
                guard validState else { fail("Wait state"); return }
                guard values["lifecycle_error"] == nil else { fail("lifecycle read"); return }
                guard logged else {
                    let count = QuitEvidence.expected(retry: retry).count
                    progress("lifecycle \(lines.count)/\(count)")
                    if lines.count >= count { fail("lifecycle order") }
                    return
                }
                if command, values["tabs_3s"] == nil { progress("observe command tabs"); return }
                if let issue = values["command_issue"] as? String { fail(issue); return }
                guard values["tab_records_ok"] as? Bool == true else { fail("tab records"); return }
                if command, values["native_ok"] as? Bool != true { fail("native tabs"); return }
                if retry || command {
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
                nextRead = 0
                readDelay = 1
                perform(.retry) { bar.commit(row) }
            case .cleanup:
                guard hosts.allSatisfy({ $0.checkInProgressDownloadCount() == 0 }),
                      downloads.allSatisfy({ id in items.contains { $0["id"] as? String == id && $0["state"] as? Int == 2 } }) else { progress("cancelled downloads"); return }
                values["cancelled"] = downloads
                if command { root.finishBrowserCheck(ok: true, values: result); return }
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
                values["source_live"] = childLive
                values["source_item"] = childItem
                perform(.closed) {
                    self.values["source_tabs"] = strip(b)
                    adapter.beginTabHandoff()
                    let selected: String?
                    do {
                        selected = try session.queue.sync {
                            try session.store?.selectItem(windowId: root.windowID, id: self.childItem).selectedId
                        }
                    } catch {
                        adapter.endTabHandoff()
                        fail(String(describing: error))
                        return
                    }
                    self.values["selection_result"] = selected ?? ""
                    let before = transferState()
                    self.values["transfer_before"] = before
                    guard QuitEvidence.canLeave(before, selection: selected, item: self.childItem,
                                                live: self.childLive, owner: child.windowID) else {
                        adapter.endTabHandoff()
                        fail("handoff selection or ownership changed before Leave B")
                        return
                    }
                    self.progress("Leave B", trace: true)
                    dialog.leave.performClick(nil)
                }
            default: break
            }
        } catch { fail(String(describing: error)) }
    }

}
