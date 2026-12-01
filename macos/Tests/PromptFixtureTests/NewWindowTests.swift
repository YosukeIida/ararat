import AppKit
import Testing
@testable import Ararat

private final class NewWindowTarget: NSObject, NSUserInterfaceValidations {
    var enabled = true

    func validateUserInterfaceItem(_ item: any NSValidatedUserInterfaceItem) -> Bool {
        enabled
    }
}

@Test @MainActor
func newWindowUsesChromiumOnlyWithALiveBrowserAndAValidTarget() {
    let item = NSMenuItem()
    let target = NewWindowTarget()
    #expect(Runtime.chromiumNewWindowTarget(hasLiveBrowser: false, item: item) { target } == nil)
    #expect(Runtime.chromiumNewWindowTarget(hasLiveBrowser: true, item: item) { nil } == nil)
    #expect((Runtime.chromiumNewWindowTarget(hasLiveBrowser: true, item: item) { target } as? NewWindowTarget) === target)
    target.enabled = false
    #expect(Runtime.chromiumNewWindowTarget(hasLiveBrowser: true, item: item) { target } == nil)
}
