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

@Test func commandAllowsOnlyOneAdditionalQuitRow() {
    let before = ["a": "about:blank"]
    #expect(QuitEvidence.commandRows(before, before))
    #expect(QuitEvidence.commandRows(before, ["a": "about:blank", "b": "chrome://quit/"]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "b": "about:blank"]))
    #expect(!QuitEvidence.commandRows(before, ["a": "chrome://quit", "b": "about:blank"]))
    #expect(!QuitEvidence.commandRows(before, ["a": "about:blank", "b": "chrome://quit/", "c": "chrome://quit"]))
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
