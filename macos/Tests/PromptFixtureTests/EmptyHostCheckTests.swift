import Testing
@testable import Ararat

@Test func emptyHostDoesNotProbeBeforeBothDeadlinesOrBackdateALateSample() {
    #expect(!EmptyHostSample.early.due(2.99))
    #expect(EmptyHostSample.early.timely(3))
    #expect(!EmptyHostSample.late.due(29.99))
    #expect(!EmptyHostSample.early.timely(30))
    #expect(EmptyHostSample.late.timely(30.1))
    #expect(!EmptyHostSample.late.timely(31))
}

@MainActor
@Test func emptyHostAcceptsTheRealQuitPanelWithoutEnteringTheCancelAndRetryCheck() {
    let root = Runtime()
    root.quitMode = "screen-quit"
    let args = ["--ararat-screen=quit"]
    #expect(root.bypassQuitConfirmation(args))
    root.emptyHostCheck = EmptyHostCheck()
    #expect(!root.bypassQuitConfirmation(args + ["--ararat-empty-host-check"]))
    #expect(!root.checksQuitConfirmation)
}

@Test func emptyHostSelectionNeedsBothSelectionsAndAPresentedPage() {
    let responds = EmptyHostSample.selectionResponded
    #expect(!responds("two", "one", "two", true))
    #expect(!responds("two", "two", nil, false))
    #expect(!responds("two", "two", "two", false))
    #expect(responds("two", "two", "two", true))
}

@Test func onlyMissingKeepWithReadyBrowserWindowsExitsThree() {
    #expect(EmptyHostExit.timeout(ready: true, keep: false).rawValue == 3)
    #expect(EmptyHostExit.timeout(ready: false, keep: false).rawValue == 1)
    #expect(EmptyHostExit.timeout(ready: false, keep: true).rawValue == 1)
    #expect(EmptyHostExit.timeout(ready: true, keep: true).rawValue == 1)
    #expect(EmptyHostExit.observed.rawValue == 0)
}
