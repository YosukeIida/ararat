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
