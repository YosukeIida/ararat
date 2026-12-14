import Foundation
import Testing
@testable import Ararat

@MainActor @Test func windowWaitRetriesFocusAndRequiresANewObservation() {
    var hostIsKey = false
    var requests = 0
    func tick() -> Bool {
        CheckWindowWait.keyWindowReady(hostIsKey) {
            requests += 1
            hostIsKey = true
        }
    }
    CheckWindowWait.beginTick()
    #expect(!tick())
    #expect(CheckWindowWait.isWaitingForKeyWindow)
    CheckWindowWait.beginTick()
    #expect(tick())
    #expect(!CheckWindowWait.isWaitingForKeyWindow)
    #expect(requests == 1)
}

@Test func windowWaitNamesForeignTitleAndOwner() {
    #expect(CheckWindowWait.describe(owner: "UserNotificationCenter", title: "Local Network dialog",
                                    key: nil, active: false) ==
            "Foreign foreground window: Local Network dialog (UserNotificationCenter)")
    #expect(CheckWindowWait.describe(owner: "TextEdit", title: nil, key: nil, active: false) ==
            "Foreign foreground window: TextEdit")
}

@Test func windowWaitReportsMissingKeyWindowAfterFocusReturns() {
    #expect(CheckWindowWait.describe(owner: nil, title: nil, key: nil, active: true) ==
            "Ararat is active, no key window")
}

@Test func windowWaitSelectsFrontWindow() {
    let ararat: [String: Any] = ["kCGWindowOwnerPID": Int32(1), "kCGWindowOwnerName": "Ararat", "kCGWindowLayer": 0]
    let floating: [String: Any] = ["kCGWindowOwnerPID": Int32(2), "kCGWindowOwnerName": "Editor", "kCGWindowLayer": 3, "kCGWindowName": "Palette"]
    let document: [String: Any] = ["kCGWindowOwnerPID": Int32(2), "kCGWindowOwnerName": "Editor", "kCGWindowLayer": 0, "kCGWindowName": "Document"]
    let alert: [String: Any] = ["kCGWindowOwnerPID": Int32(3), "kCGWindowOwnerName": "UserNotificationCenter", "kCGWindowLayer": 8, "kCGWindowName": "Local Network"]

    let editor = CheckWindowWait.foreignWindow(in: [ararat, floating, document], frontPID: 2, frontName: "Editor", ownPID: 1)
    #expect(editor.owner == "Editor")
    #expect(editor.title == "Document")

    let frontAlert = CheckWindowWait.foreignWindow(in: [alert, ararat], frontPID: 3, frontName: nil, ownPID: 1)
    #expect(frontAlert.owner == "UserNotificationCenter")
    #expect(frontAlert.title == "Local Network")

    let alertAboveArarat = CheckWindowWait.foreignWindow(in: [alert, ararat], frontPID: 1, frontName: "Ararat", ownPID: 1)
    #expect(alertAboveArarat.isOnScreen)
    #expect(alertAboveArarat.owner == "UserNotificationCenter")
    #expect(alertAboveArarat.title == "Local Network")
    var untitledAlert = alert
    untitledAlert.removeValue(forKey: "kCGWindowName")
    let untitledAboveArarat = CheckWindowWait.foreignWindow(in: [untitledAlert, ararat], frontPID: 1, frontName: "Ararat", ownPID: 1)
    #expect(untitledAboveArarat.isOnScreen)
    #expect(untitledAboveArarat.owner == "UserNotificationCenter")
    #expect(untitledAboveArarat.title == nil)
    let alertBelowArarat = CheckWindowWait.foreignWindow(in: [ararat, alert], frontPID: 1, frontName: "Ararat", ownPID: 1)
    #expect(alertBelowArarat.owner == nil)

    let noWindow = CheckWindowWait.foreignWindow(in: [ararat, floating], frontPID: 2, frontName: "Editor", ownPID: 1)
    #expect(!noWindow.isOnScreen)
    #expect(noWindow.owner == "Editor")
    #expect(noWindow.title == nil)
}

@Test func timeoutReportsOnlyOtherOwnersAndLayersInScreenOrder() throws {
    let context = CheckWindowWait.timeoutContext(bundleID: "example.editor", windows: [
        ["kCGWindowOwnerPID": NSNumber(value: 8), "kCGWindowOwnerName": "Editor",
         "kCGWindowLayer": 3, "kCGWindowName": "Private", "kCGWindowNumber": 12],
        ["kCGWindowOwnerPID": Int32(7), "kCGWindowOwnerName": "Ararat"],
        ["kCGWindowOwnerName": "Unknown"],
        ["kCGWindowOwnerPID": Int32(8), "kCGWindowLayer": 0],
        ["kCGWindowOwnerPID": Int32(9), "kCGWindowOwnerName": "Other"]
    ], ownPID: 7)
    let data = try JSONSerialization.data(withJSONObject: context)
    let json = try JSONSerialization.jsonObject(with: data) as? NSDictionary
    let expected: [String: Any] = ["frontmost_bundle_id": "example.editor", "other_windows": [
        ["owner": "Editor", "layer": 3], ["owner": NSNull(), "layer": 0], ["owner": "Other", "layer": NSNull()]
    ] as [[String: Any]]]
    #expect(json == expected as NSDictionary)
}

@Test func unavailableWindowListDiffersFromEmptyList() {
    let missing = CheckWindowWait.timeoutContext(bundleID: nil, windows: nil, ownPID: 7)
    #expect(missing["frontmost_bundle_id"] is NSNull)
    #expect(missing["other_windows"] is NSNull)
    let empty = CheckWindowWait.timeoutContext(bundleID: nil, windows: [], ownPID: 7)
    #expect((empty["other_windows"] as? NSArray)?.count == 0)
}
