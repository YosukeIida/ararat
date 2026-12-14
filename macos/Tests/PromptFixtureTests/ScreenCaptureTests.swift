import AppKit
import XCTest
@testable import Ararat

final class ScreenCaptureTests: XCTestCase {
    func testCaptureRequiresAnOpaquePixelInAReadablePNG() throws {
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".png")
        defer { try? FileManager.default.removeItem(at: url) }
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try Data("broken".utf8).write(to: url)
        XCTAssertFalse(hasOpaquePixel(inPNG: url))

        func write(_ alpha: [UInt8]?, type: NSBitmapImageRep.FileType = .png) throws {
            let channels = alpha == nil ? 3 : 4
            let bitmap = try XCTUnwrap(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 2, pixelsHigh: 1,
                bitsPerSample: 8, samplesPerPixel: channels, hasAlpha: alpha != nil, isPlanar: false,
                colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0))
            let pixels = try XCTUnwrap(bitmap.bitmapData)
            for x in 0..<2 {
                let value = alpha?[x] ?? 255
                for c in 0..<channels { pixels[x * channels + c] = value }
            }
            try XCTUnwrap(bitmap.representation(using: type, properties: [:])).write(to: url)
        }

        func attempt(_ executable: String, writeTree: Bool = false) -> [String: Any] {
            let task = Process()
            task.executableURL = URL(fileURLWithPath: executable)
            let state: [String: Any] = ["visible": true, "frame": "{{0, 0}, {2, 1}}"]
            let capture = RestoreBubbleCapture(state: state, nearAnchor: { _ in true }, findWindow: { _ in 42 }) { _ in
                runScreenCapture(task, path: url.path) { writeTree }
            }
            XCTAssertTrue(JSONSerialization.isValidJSONObject(capture.diagnostics))
            return capture.diagnostics
        }

        XCTAssertEqual(attempt(url.path)["screenshot_failure"] as? String, "launch")
        let exited = attempt("/usr/bin/false")
        XCTAssertEqual(exited["screenshot_failure"] as? String, "exit")
        XCTAssertEqual(exited["screenshot_exit_status"] as? Int32, 1)
        try write([0, 0])
        XCTAssertEqual(attempt("/usr/bin/true")["screenshot_failure"] as? String, "no_opaque_pixel")
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write([128, 254])
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write([0, 255])
        XCTAssertEqual(attempt("/usr/bin/true")["screenshot_failure"] as? String, "json_write")
        XCTAssertEqual(attempt("/usr/bin/true", writeTree: true)["screenshot"] as? String, url.path)
        XCTAssertTrue(hasOpaquePixel(inPNG: url))
        try write(nil)
        XCTAssertTrue(hasOpaquePixel(inPNG: url))
        try Data(contentsOf: url).dropLast(12).write(to: url)
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write(nil, type: .tiff)
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
    }
}
