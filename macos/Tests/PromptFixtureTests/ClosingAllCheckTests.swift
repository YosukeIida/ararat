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
        ["item", "folder", #"{"kind":{"Folder":{}}}"#],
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
