import AppKit

@MainActor
final class OffscreenKeyWindow: NSWindow {
    private(set) var reportsKey = false
    override var isKeyWindow: Bool { reportsKey }

    func setKey(_ key: Bool) {
        guard reportsKey != key else { return }
        reportsKey = key
        NotificationCenter.default.post(name: key ? NSWindow.didBecomeKeyNotification : NSWindow.didResignKeyNotification, object: self)
    }
}
