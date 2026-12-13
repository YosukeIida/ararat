import Foundation
import Testing
@testable import Ararat

@Test @MainActor func twoOverflowRequiresBothTilesInsideTheRowWithAGap() {
    let row = NSRect(x: 8, y: 60, width: 183, height: 32)
    let first = NSRect(x: 8, y: 60, width: 40, height: 32)
    let second = first.offsetBy(dx: 48, dy: 0)
    func visible(_ tiles: [NSRect]) -> Bool {
        ExtensionActionsCheck.twoOverflowVisible(row: row, tiles: tiles, expectedWidth: 40)
    }
    #expect(visible([first, second]))
    #expect(visible([second, first]))
    #expect(!visible([first]))
    #expect(!visible([first, first]))
    #expect(!visible([first, second.offsetBy(dx: 0, dy: 1)]))
    #expect(!visible([first, second.offsetBy(dx: 4, dy: 0)]))
    #expect(!visible([first, second.insetBy(dx: 2, dy: 0)]))
}

@Test @MainActor func twoOverflowCaptureIsRequiredOnlyForScreens() {
    let check = ExtensionActionsCheck()
    func failures(_ screen: Bool) -> [String] {
        check.diagnostics(screen: screen)["failed_conditions"] as? [String] ?? []
    }
    #expect(!failures(false).contains("capture_two_overflow"))
    #expect(failures(true).contains("capture_two_overflow"))
    check.mark("capture_two_overflow")
    #expect(!failures(true).contains("capture_two_overflow"))
    #expect(failures(true).contains("capture_three_actions"))
}
