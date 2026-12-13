import AraratKit
import AppKit
import Testing
@testable import Ararat

@Test func waitRequiresTheActualOriginAndCancellationForEachAttempt() {
    let engine = "quit_confirmation origin=engineAttemptExit outcome=bypassed"
    let wait = "quit_downloads_cancelled quit_armed=0 browsers=2"
    let appkit = "appkit_terminate origin=other"
    #expect(QuitEvidence.matches([engine, wait], retry: false))
    #expect(QuitEvidence.matches([engine, wait, appkit, wait], retry: true))
    for incomplete in [[], [engine], [wait], [wait, engine], [appkit, wait], [engine, wait, wait]] {
        #expect(!QuitEvidence.matches(incomplete, retry: false))
    }
    #expect(!QuitEvidence.matches([engine, wait, appkit], retry: true))
    #expect(!QuitEvidence.matches([engine, wait, engine, wait], retry: true))
}

@Test func quitTabEvidenceUsesPersistedRowsAndWindowSelection() throws {
    let rows = [
        ["item", "a", #"{"kind":{"Tab":{"url":"about:blank"}}}"#],
        ["item", "b", #"{"kind":{"Tab":{"url":"chrome://quit/"}}}"#],
        ["item", "folder", #"{"kind":"Folder"}"#],
        ["window", "A", #"{"selected":"b"}"#],
        ["window", "B", #"{"selected":"a"}"#]
    ]
    let urls = try #require(QuitEvidence.tabURLs(rows))
    #expect(urls.count == 2)
    #expect(urls[try #require(checkWindowSelection(rows, windowID: "A"))] == "chrome://quit/")
    #expect(urls[try #require(checkWindowSelection(rows, windowID: "B"))] == "about:blank")
    #expect(QuitEvidence.tabURLs(rows + [["item", "bad", "{}"]]) == nil)
}

@Test func recoveryRejectsExtraOrReplacedTabsAndQuitURLs() {
    let before = ["a": "about:blank"]
    #expect(QuitEvidence.recoveryRows(before, before))
    #expect(!QuitEvidence.recoveryRows(before, ["a": "about:blank", "b": "about:blank"]))
    #expect(!QuitEvidence.recoveryRows(before, ["b": "about:blank"]))
    #expect(!QuitEvidence.recoveryRows(before, ["a": "chrome://quit/"]))
    #expect(!QuitEvidence.recoveryRows(before, ["a": "chrome://quit"]))
}

@Test func quitTabsFromWorkspaceStore() throws {
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let store = try WorkspaceStore.open(path: path)
    _ = try store.createSpace(windowId: "A", name: "Work", spaceId: "work")
    _ = try store.createFolder(windowId: "A", id: "folder", name: "Folder", container: "work:pinned", index: 0, wrapping: [])
    let id = try #require(store.createTab(windowId: "A", url: "about:blank").selectedId)
    try store.flush()
    let rows = try #require(checkRecords(path))
    let kinds = try rows.filter { $0.first == "item" }.compactMap { row in
        (try JSONSerialization.jsonObject(with: Data(row[2].utf8)) as? [String: Any])?["kind"] as? String
    }
    #expect(Set(kinds) == ["Container", "Folder"])
    #expect(QuitEvidence.tabURLs(rows) == [id: "about:blank"])
    #expect(checkWindowSelection(rows, windowID: "A") == id)
}

@Test func quitTabsRejectMalformedOrUnknownItems() {
    for body in ["{", "{}", #"{"kind":"Other"}"#, #"{"kind":{"Other":{}}}"#, #"{"kind":{"Tab":{}}}"#] {
        #expect(QuitEvidence.tabURLs([["item", "bad", body]]) == nil)
    }
}

@Test func commandRequiresOneAdditionalDownloadsRowAndNoQuitRow() {
    let before = ["a": "about:blank"]
    let downloads = "chrome://downloads/"
    #expect(QuitEvidence.commandRows(before, ["a": "about:blank", "d": downloads]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank?changed", "d": downloads]))
    #expect(!QuitEvidence.commandRows(before, before))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "q": "chrome://quit/"]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "b": "about:blank"]))
    #expect(!QuitEvidence.commandRows(before, ["a": "chrome://quit", "d": downloads]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "d": downloads, "e": downloads]))
    #expect(!QuitEvidence.commandRows(before, ["b": "about:blank", "d": downloads]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "q": "chrome://quit", "d": downloads]))
}

@Test @MainActor func closingActionsCanAdvanceInsideNestedModalLoop() throws {
    let check = ClosingAllCheck("overlap")
    var steps = [String]()
    let deadline = Date(timeIntervalSinceNow: 1)
    check.perform(.firstDialog) {
        check.perform(.bothClosing) {
            let nested = ClosingAllCheck.watchdogDetails()
            steps.append(nested?["step"] as? String ?? "")
            #expect(nested?["action"] as? String == "bothClosing")
            #expect(nested?["action_finished"] as? Double == 0)
        }
        while steps.isEmpty && Date() < deadline {
            _ = RunLoop.main.run(mode: .modalPanel, before: Date(timeIntervalSinceNow: 0.01))
        }
        let outer = ClosingAllCheck.watchdogDetails()
        #expect(outer?["action"] as? String == "firstDialog")
        #expect(outer?["action_finished"] as? Double == 0)
        steps.append("returned")
    }
    while steps.isEmpty && Date() < deadline {
        _ = RunLoop.main.run(mode: .modalPanel, before: Date(timeIntervalSinceNow: 0.01))
    }
    #expect(steps == ["bothClosing", "returned"])
    let details = try #require(ClosingAllCheck.watchdogDetails())
    #expect(details["case"] as? String == "overlap")
    #expect(details["pid"] as? Int32 == getpid())
    let start = try #require(details["action_started"] as? Double)
    let finish = try #require(details["action_finished"] as? Double)
    let observed = try #require(details["watchdog_at"] as? Double)
    #expect(start > 0 && start <= finish && finish <= observed)
}

@Test @MainActor func closingWatchdogRetainsPartialEvidence() throws {
    let check = ClosingAllCheck("recovery")
    let lines = ["quit_downloads_cancelled quit_armed=0 browsers=2"]
    check.values["lifecycle"] = lines
    check.values["wait_A"] = ["events": [true, false]]
    check.phase = .wait
    let evidence = try #require(ClosingAllCheck.watchdogDetails())
    #expect(evidence["lifecycle"] as? [String] == lines)
    #expect((evidence["wait_A"] as? [String: [Bool]])?["events"] == [true, false])
}

@Test func quitEvidenceIdentifiesMissingEventsAndRepeatedCancellation() {
    let engine = "quit_confirmation origin=engineAttemptExit outcome=bypassed"
    let wait = "quit_downloads_cancelled quit_armed=0"
    #expect(QuitEvidence.missing([wait], retry: false) == [engine])
    #expect(QuitEvidence.missing([engine], retry: false) == ["quit_downloads_cancelled"])
    #expect(QuitEvidence.missing([engine, wait, "appkit_terminate origin=other"], retry: true) == ["quit_downloads_cancelled"])
}

@Test func quitEvidenceDistinguishesDownloadsAndUnboundRows() {
    let strips = ["A": [["item": "d", "live": "chrome-1"]], "B": [["item": "b", "live": "cmd-2"]]]
    #expect(QuitEvidence.category("chrome://downloads/") == "downloads")
    #expect(QuitEvidence.category("chrome://downloads.example/") == "other")
    #expect(QuitEvidence.binding(item: "d", live: "chrome-1", owner: "A", strips: strips) == "matched")
    #expect(QuitEvidence.binding(item: "d", live: "chrome-1", owner: "B", strips: strips) == "mismatch")
    #expect(QuitEvidence.binding(item: "q", live: "cmd-2", owner: "B", strips: strips) == "mismatch")
    #expect(QuitEvidence.binding(item: "q", live: "cmd-3", owner: "A", strips: strips) == "missing_native")
    #expect(QuitEvidence.binding(item: "q", live: "", owner: "", strips: strips) == "unmapped")
}

@Test func commandFollowsTheProvisionalQuitTabIntoDownloads() throws {
    let core = ["q": ["category": "quit", "live": "cmd-1", "owner": "", "binding": "mismatch"]]
    let tab = ["item": "q", "live": "cmd-1", "url": ""]
    func modal(_ added: [String], selected: String = "q", window: String = "A",
               live: String = "cmd-1") -> (item: String, live: String)? {
        var rows = core
        rows["q"]?["live"] = live
        return QuitEvidence.modalQuit(added: added, selected: selected, core: rows, strips: [window: [tab]], window: "A")
    }
    let quit = try #require(modal(["q"]))
    #expect(QuitEvidence.commandIssue(quit, selected: "q", live: "cmd-1") == nil)
    #expect(QuitEvidence.commandIssue(nil, selected: "q", live: "cmd-1") == "missing modal quit tab")
    #expect(QuitEvidence.commandIssue(quit, selected: "d", live: "cmd-1") == "command item changed")
    #expect(QuitEvidence.commandIssue(quit, selected: "q", live: "chrome-2") == "command live changed")
    #expect(modal([]) == nil)
    #expect(modal(["q", "extra"]) == nil)
    #expect(modal(["q"], selected: "a") == nil)
    #expect(modal(["q"], window: "B") == nil)
    #expect(modal(["q"], live: "") == nil)
    #expect(modal(["q"], live: "other") == nil)
}

@Test(arguments: ["seed", "child"])
func nonOwnerKeepsItsOrdinaryTab(_ item: String) {
    #expect(QuitEvidence.ordinaryTab(item, selected: item, active: item, snapshot: item, space: "default"))
    #expect(!QuitEvidence.ordinaryTab(item, selected: "quit", active: item, snapshot: item, space: "default"))
    #expect(!QuitEvidence.ordinaryTab(item, selected: item, active: "quit", snapshot: item, space: "default"))
    #expect(!QuitEvidence.ordinaryTab(item, selected: item, active: item, snapshot: "quit", space: "default"))
    #expect(!QuitEvidence.ordinaryTab(item, selected: item, active: item, snapshot: item, space: "closing-downloads"))
}

@Test func commandRequiresTheSameSelectedDownloadsTabInA() {
    let tab = ["item": "d", "live": "chrome-1", "category": "downloads"]
    func valid(_ strips: [String: [[String: String]]], owner: String = "A", selected: String = "d",
               active: String = "d", binding: String = "matched", other: String = "unmapped") -> Bool {
        let core = ["d": ["binding": binding, "category": "downloads", "owner": owner],
                    "a": ["binding": "matched", "category": "blank"],
                    "sleeping": ["binding": other, "category": "blank"]]
        return QuitEvidence.commandNative(strips, core: core, window: "A", selected: selected, active: active)
    }
    let original = ["item": "a", "category": "blank"]
    let strips = ["A": [original, tab], "B": []]
    #expect(valid(strips))
    #expect(!valid(strips, selected: "a", active: "a"))
    #expect(!valid(strips, active: ""))
    #expect(!valid(strips, selected: "a"))
    #expect(!valid(strips, binding: "mismatch"))
    #expect(!valid(strips, other: "missing_native"))
    #expect(!valid(strips, other: "mismatch"))
    #expect(!valid(["B": [tab]], owner: "B"))
    #expect(!valid(["A": [tab], "B": [tab]]))
    #expect(!valid(["A": [tab], "B": [["category": "quit"]]]))
    #expect(!valid(["A": [["item": "d", "category": "empty"]]]))
    #expect(!valid(["A": [tab, ["item": "", "category": "blank"]]]))
    #expect(!valid(["A": [tab], "B": [["item": "extra", "category": "blank"]]]))
    #expect(!valid(["A": [tab, ["item": "a", "category": "empty"]]]))
}

@Test @MainActor func invalidSnapshotReportsCurrentPhase() throws {
    let check = ClosingAllCheck("overlap")
    check.values["bad"] = Double.nan
    check.phase = .closed
    let evidence = try #require(ClosingAllCheck.watchdogDetails())
    #expect(evidence["snapshot_error"] as? Bool == true)
    #expect(evidence["step"] as? String == "closed")
}

@Test func commandSamplesRequireTheContinueClick() {
    for delay in [1.0, 3.0] {
        #expect(!QuitEvidence.sampleDue(delay, continuedAt: 0, now: 100))
        #expect(!QuitEvidence.sampleDue(delay, continuedAt: 100, now: 99.9 + delay))
        #expect(QuitEvidence.sampleDue(delay, continuedAt: 100, now: 100 + delay))
    }
}

@Test func lifecycleRequiresTheCurrentMarkerAndPreservesOrder() {
    let engine = "quit_confirmation origin=engineAttemptExit outcome=bypassed"
    let cancel = "quit_downloads_cancelled quit_armed=0"
    let lines = [engine, cancel, "begin", "unrelated", engine, cancel]
    #expect(QuitEvidence.lifecycle(lines, after: "begin") == [engine, cancel])
    #expect(QuitEvidence.lifecycle(lines, after: "missing").isEmpty)
    #expect(QuitEvidence.lifecycle(["begin", cancel, engine, cancel], after: "begin") == [cancel, engine, cancel])
}

@Test func leaveRequiresASelectedVisibleItemStillOwnedByB() {
    var state: [String: Any] = ["selected": "child", "snapshot_selected": "child", "shown": true,
                                "closing": false, "closing_all": false, "owner": "B", "mapped_live": "live"]
    func ready(_ result: String = "child") -> Bool {
        QuitEvidence.canLeave(state, selection: result, item: "child", live: "live", owner: "B")
    }
    #expect(ready())
    #expect(!ready("seed"))
    for key in Array(state.keys) {
        let saved = state[key]
        state[key] = nil
        #expect(!ready())
        state[key] = saved
    }
    state["selected"] = "seed"
    state["snapshot_selected"] = "seed"
    #expect(!ready())
}

@Test func selectionReturningToSeedDoesNotInvalidateALiveTransfer() {
    func issue(_ selected: String, _ owner: String, hasLive: Bool, ownedByA: Bool) -> String? {
        QuitEvidence.transferIssue(atClose: ["selected": selected, "owner": owner], item: "child",
                                   hasLive: hasLive, ownedByA: ownedByA)
    }
    #expect(issue("seed", "A", hasLive: true, ownedByA: true) == nil)
    #expect(issue("seed", "", hasLive: true, ownedByA: true) == nil)
    #expect(issue("seed", "", hasLive: false, ownedByA: false) == "selection_changed_and_unowned_at_close")
    #expect(issue("child", "", hasLive: false, ownedByA: false) == "live_missing_in_A")
    #expect(issue("seed", "A", hasLive: true, ownedByA: false) == "owner_mismatch")
}

@Test func reuseKeepsTheSameLiveTabsAndLeavesDormantDownloadsUnloaded() {
    let a = ["item": "a", "live": "1", "url": "about:blank", "category": "blank"]
    let b = ["item": "b", "live": "2", "url": "about:blank?closing-b", "category": "child"]
    let d = ["item": "d", "live": "3", "url": "chrome://downloads/", "category": "downloads"]
    let dormant = ["item": "pin", "live": "4", "url": "chrome://downloads/", "category": "downloads"]
    for window in ["A", "B"] {
        let original = ["A": window == "A" ? [a, d] : [a], "B": window == "B" ? [b, d] : [b]]
        func core(_ strips: [String: [[String: String]]]) -> [String: [String: String]] {
            var rows = [String: [String: String]]()
            for tab in [a, b, d, dormant] {
                let id = tab["item"]!
                let owner = strips.first { $0.value.contains { $0["item"] == id } }?.key ?? ""
                let live = strips[owner]?.first { $0["item"] == id }?["live"] ?? ""
                rows[id] = ["url": tab["url"]!, "category": tab["category"]!, "owner": owner, "live": live,
                            "binding": QuitEvidence.binding(item: id, live: live, owner: owner, strips: strips)]
            }
            return rows
        }
        let expected = core(original)
        func valid(_ strips: [String: [[String: String]]]) -> Bool {
            QuitEvidence.reuseNative(strips, core: core(strips), expected: expected, item: "d", window: window)
        }
        #expect(valid(original))
        #expect(!valid(["A": [a], "B": [b]]))
        #expect(!valid(["A": [a, d], "B": [b, d]]))
        #expect(!valid(["A": [a, dormant], "B": [b]]))
        var moved = original
        moved[window]!.removeLast()
        moved[window == "A" ? "B" : "A"]!.append(d)
        #expect(!valid(moved))
        var replaced = original
        replaced[window]![1]["live"] = "new"
        #expect(!valid(replaced))
        var changed = original
        changed["A"]![0]["url"] = "about:blank?changed"
        #expect(!valid(changed))
        var orphan = original
        orphan["A"]![0]["item"] = "unknown"
        #expect(!valid(orphan))
        var extra = original
        extra["A"]!.append(a)
        #expect(!valid(extra))
    }
}
