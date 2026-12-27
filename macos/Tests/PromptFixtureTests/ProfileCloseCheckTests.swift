import Testing
@testable import Ararat

@Test
func switchingProfilesWaitsForThePageToBeSelectedInTheSidebar() {
    func ready(_ selected: String?, active: String = "first", pending: Bool = false) -> Bool {
        ProfileCloseCheck.canLeaveProfile(item: "first", selected: selected, active: active, pending: pending)
    }
    #expect(!ready(nil))
    #expect(!ready("other"))
    #expect(!ready("first", active: "other"))
    #expect(!ready("first", pending: true))
    #expect(ready("first"))
}

@Test
func stayingKeepsBothProfileTabsAndBothSplitPanes() {
    let originals = ["Default": "first", "Profile 1": "prompt"]
    func ready(_ items: [String?]) -> Bool {
        ProfileCloseCheck.splitTabsReady(items, originals: originals)
    }
    let opening = ["first", "prompt", "close-split-a"]
    #expect(!ready(["first", "prompt"]))
    #expect(!ready(opening))
    #expect(!ready(opening + ["unrelated"]))
    #expect(!ready(["prompt", "prompt", "close-split-a", "close-split-b"]))
    #expect(ready(["prompt", "close-split-b", "first", "close-split-a"]))
}

@Test
func profileCloseWaitsForRestoration() {
    #expect(!ProfileCloseCheck.restorationReady(selected: "item", active: "other", request: nil))
    #expect(!ProfileCloseCheck.restorationReady(selected: nil, active: nil, request: nil))
    #expect(!ProfileCloseCheck.restorationReady(selected: "item", active: "item",
        request: (nil, false, false)))
    #expect(!ProfileCloseCheck.restorationReady(selected: "item", active: "item",
        request: ("command", false, false)))
    #expect(!ProfileCloseCheck.restorationReady(selected: "item", active: "item",
        request: ("command", true, false)))
    #expect(ProfileCloseCheck.restorationReady(selected: "item", active: "item",
        request: ("command", true, true)))
    #expect(ProfileCloseCheck.restorationReady(selected: "item", active: "item", request: nil))
}
