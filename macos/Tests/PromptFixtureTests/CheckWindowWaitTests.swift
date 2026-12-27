import Foundation
import Testing
@testable import Ararat

@MainActor @Test func httpWarningAcceptsClicksWithParentKeyOnlyWhenTheButtonIsExposed() {
    defer { CheckWindowWait.beginTick() }
    func ready(key: Int?, hit: Int = 2, active: Bool = true) -> Bool {
        CheckWindowWait.httpWarningReady(active: active, key: key, parent: 1, warning: 2, hit: hit)
    }
    #expect(ready(key: 1))
    #expect(ready(key: 2))
    #expect(!ready(key: 1, hit: 3))
    #expect(!ready(key: 3))
    #expect(!ready(key: nil))
    #expect(!ready(key: 1, active: false))
}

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

@Test func timeoutReportsOnlyNotificationCenterTitlesInScreenOrder() throws {
    let context = CheckWindowWait.timeoutContext(bundleID: "example.editor", windows: [
        ["kCGWindowOwnerPID": NSNumber(value: 8), "kCGWindowOwnerName": "Editor",
         "kCGWindowLayer": 3, "kCGWindowName": "Private", "kCGWindowNumber": 12],
        ["kCGWindowOwnerPID": Int32(7), "kCGWindowOwnerName": "Ararat"],
        ["kCGWindowOwnerName": "Unknown"],
        ["kCGWindowOwnerPID": Int32(8), "kCGWindowLayer": 0],
        ["kCGWindowOwnerPID": Int32(9), "kCGWindowOwnerName": "Other"],
        ["kCGWindowOwnerPID": Int32(10), "kCGWindowOwnerName": "UserNotificationCenter",
         "kCGWindowLayer": 8, "kCGWindowName": "Local Network"],
        ["kCGWindowOwnerPID": Int32(10), "kCGWindowOwnerName": "UserNotificationCenter", "kCGWindowLayer": 8]
    ], ownPID: 7)
    let data = try JSONSerialization.data(withJSONObject: context)
    let json = try JSONSerialization.jsonObject(with: data) as? NSDictionary
    let expected: [String: Any] = ["frontmost_bundle_id": "example.editor", "other_windows": [
        ["owner": "Editor", "layer": 3], ["owner": NSNull(), "layer": 0], ["owner": "Other", "layer": NSNull()],
        ["owner": "UserNotificationCenter", "layer": 8, "title": "Local Network"],
        ["owner": "UserNotificationCenter", "layer": 8, "title": NSNull()]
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

@Test func timeoutCapturesTheMainDisplayOnce() throws {
    let screen = TimeoutScreen()
    #expect(screen.fields.isEmpty)
    let first = screen.capture(allowed: { true }) { task, path in
        #expect(task.executableURL?.path == "/usr/sbin/screencapture")
        #expect(task.arguments == ["-x", "-m", path])
        return .success(path)
    }
    let path = try #require(first["timeout_screen"] as? String)
    #expect(path.hasSuffix(".png"))
    #expect(first["timeout_screen_failure"] == nil)
    let next = screen.capture(allowed: { false }) { _, _ in .failure(.launch) }
    #expect(next["timeout_screen"] as? String == path)
    #expect(screen.fields["timeout_screen"] as? String == path)
}

@Test func timeoutReportsDeniedAccessWithoutStartingCapture() {
    let denied = TimeoutScreen().capture(allowed: { false }) { _, _ in
        Issue.record("Unexpected capture without permission")
        return .failure(.launch)
    }
    #expect(denied["timeout_screen"] is NSNull)
    #expect(denied["timeout_screen_failure"] as? String == "permission_denied")
    let failed = TimeoutScreen().capture(allowed: { true }) { _, _ in .failure(.invalidPNG) }
    #expect(failed["timeout_screen"] is NSNull)
    #expect(failed["timeout_screen_failure"] as? String == "invalid_png")
    #expect(JSONSerialization.isValidJSONObject(failed))
}

@Test func timeoutReturnsWhileScreenCaptureIsBlocked() {
    let release = DispatchSemaphore(value: 0)
    defer { release.signal() }
    let start = ContinuousClock.now
    let fields = TimeoutScreen().capture(allowed: { true }) { _, _ in
        _ = release.wait(timeout: .now() + 5)
        return .failure(.launch)
    }
    #expect(ContinuousClock.now - start < .seconds(5))
    #expect(fields["timeout_screen"] is NSNull)
    #expect(fields["timeout_screen_failure"] as? String == "timeout")
}
