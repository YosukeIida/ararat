import AraratKit
import Testing
@testable import Ararat

@MainActor
@Test func emptyHostUsesTheShownSpaceAndItsProfileForTheSecondWindow() throws {
    let space = SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "named", pinnedId: "pinned", todayId: "today",
                              favoritesId: nil, archiveAfter: .hours12, profileName: "Profile 1", profile: .named("Profile 1"),
                              id: "seed", title: "Space", icon: nil, look: nil, pinnedCollapsed: false,
                              favorites: [], pinned: [], today: [])
    var snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: "seed", selectedId: nil, spaces: [space])
    let target = try #require(EmptyHostCheck.shownSpace(snapshot))
    #expect(target.id == "seed")
    #expect(target.profileName == "Profile 1")
    snapshot.shownSpaceId = "missing"
    #expect(EmptyHostCheck.shownSpace(snapshot) == nil)
}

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
