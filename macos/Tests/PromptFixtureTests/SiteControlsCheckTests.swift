import AppKit
import AraratUI
import Testing
@testable import Ararat

@Test @MainActor
func siteControlsWaitsForDidCloseBeforeClickingAgain() {
    _ = NSApplication.shared
    let check = SiteControlsCheck()
    let controls = SiteControlsPopover()
    var clicks = 0
    func open(isShown: Bool) -> Bool {
        check.openPopover(isShown: isShown) {
            clicks += 1
            return controls
        }
    }
    #expect(!open(isShown: false))
    #expect(open(isShown: true))
    #expect(clicks == 1)
    controls.popoverWillClose(Notification(name: NSPopover.willCloseNotification))
    #expect(!open(isShown: true))
    #expect(!open(isShown: false))
    #expect(clicks == 1)
    controls.popoverDidClose(Notification(name: NSPopover.didCloseNotification))
    #expect(!open(isShown: false))
    #expect(clicks == 2)
    #expect(open(isShown: true))
}
