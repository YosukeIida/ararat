import AppKit
import Testing
@testable import Ararat

@Test @MainActor func gridPopupRequiresBothPaintedHalvesInsideTheCapture() throws {
    let bitmap = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 400, pixelsHigh: 200,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0))
    let region = NSRect(x: 100, y: 450, width: 200, height: 100)
    let popup = NSRect(x: 120, y: 500, width: 100, height: 40)
    func painted(_ frame: NSRect) -> Bool {
        ExtensionActionsCheck.popupPainted(bitmap, popup: frame, capture: region)
    }
    func paint(_ x: Int, _ rgba: [Int]) {
        var pixel = rgba
        for y in [40, 80] { bitmap.setPixel(&pixel, atX: x, y: y) }
    }
    paint(90, [255, 255, 255, 255])
    paint(190, [255, 255, 255, 255])
    #expect(!painted(popup))
    paint(90, [0, 96, 96, 255])
    #expect(!painted(popup))
    paint(190, [112, 32, 112, 255])
    #expect(painted(popup))
    #expect(!painted(popup.offsetBy(dx: -21, dy: 0)))
}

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
