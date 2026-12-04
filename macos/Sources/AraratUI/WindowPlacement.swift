import AppKit

public enum WindowPlacement {
    public enum Opening {
        case ararat
        case chromium(bounds: NSRect)
    }

    @MainActor
    public static func placeNewWindow(_ window: NSWindow, opening: Opening, private isPrivate: Bool, cascadingFrom reference: NSRect?,
                                      lastClosed: @autoclosure () -> NSRect?, screens: [NSRect], main: NSRect?) {
        guard !isPrivate else { return }
        switch opening {
        case .chromium(let bounds):
            if valid(bounds), let desktopTop = NSScreen.screens.first?.frame.maxY {
                let frame = NSRect(x: bounds.minX, y: desktopTop - bounds.maxY,
                                   width: bounds.width, height: bounds.height)
                window.setFrame(clamped(frame, screens: screens, main: main), display: false)
            }
            return
        case .ararat:
            break
        }
        if let reference, valid(reference) {
            window.setFrame(reference, display: false)
            let next = window.cascadeTopLeft(from: .zero)
            _ = window.cascadeTopLeft(from: next)
        } else if let frame = lastClosed(), valid(frame) {
            window.setFrame(clamped(frame, screens: screens, main: main), display: false)
        }
    }

    public static func valid(_ frame: NSRect) -> Bool {
        [frame.minX, frame.minY, frame.width, frame.height].allSatisfy(\.isFinite) && frame.width > 0 && frame.height > 0
    }

    public static func clamped(_ frame: NSRect, screens: [NSRect], main: NSRect?) -> NSRect {
        guard valid(frame) else { return frame }
        let intersecting = screens.filter { $0.intersects(frame) }.max { lhs, rhs in
            let left = lhs.intersection(frame), right = rhs.intersection(frame)
            return left.width * left.height < right.width * right.height
        }
        guard let screen = intersecting ?? main ?? screens.first else { return frame }
        let width = min(frame.width, screen.width), height = min(frame.height, screen.height)
        return NSRect(x: min(max(frame.minX, screen.minX), screen.maxX - width),
                      y: min(max(frame.minY, screen.minY), screen.maxY - height), width: width, height: height)
    }
}
