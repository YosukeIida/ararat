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

        try write([0, 0])
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write([128, 254])
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write([0, 255])
        XCTAssertTrue(hasOpaquePixel(inPNG: url))
        try write(nil)
        XCTAssertTrue(hasOpaquePixel(inPNG: url))
        try Data(contentsOf: url).dropLast(12).write(to: url)
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
        try write(nil, type: .tiff)
        XCTAssertFalse(hasOpaquePixel(inPNG: url))
    }
}
