import CoreGraphics
import Foundation

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

let display = CGMainDisplayID()
let options = [kCGDisplayShowDuplicateLowResolutionModes: true] as CFDictionary
let modes = CGDisplayCopyAllDisplayModes(display, options) as? [CGDisplayMode] ?? []
guard let mode = modes.first(where: { $0.width == 1920 && $0.height == 1080 && $0.pixelWidth == 1920 }) else {
    fail("No 1920x1080 mode at 1x: " + modes.map { "\($0.width)x\($0.height)/\($0.pixelWidth)" }.joined(separator: " "))
}
var config: CGDisplayConfigRef?
guard CGBeginDisplayConfiguration(&config) == .success else { fail("CGBeginDisplayConfiguration failed") }
guard CGConfigureDisplayWithDisplayMode(config, display, mode, nil) == .success else {
    CGCancelDisplayConfiguration(config)
    fail("CGConfigureDisplayWithDisplayMode failed")
}
guard CGCompleteDisplayConfiguration(config, .permanently) == .success else {
    fail("CGCompleteDisplayConfiguration failed")
}
let current = CGDisplayCopyDisplayMode(display)
print("\(current?.width ?? 0)x\(current?.height ?? 0)/\(current?.pixelWidth ?? 0)")
