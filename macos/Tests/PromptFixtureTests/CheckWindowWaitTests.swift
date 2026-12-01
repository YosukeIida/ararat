import Testing
@testable import Ararat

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
