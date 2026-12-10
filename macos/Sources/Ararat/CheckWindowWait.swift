import AppKit
import os

enum CheckWindowWait {
    @MainActor private static var postEventAccess: Bool?
    private static let waitingForKeyWindow = OSAllocatedUnfairLock(initialState: false)

    @MainActor
    static func canPostHID() -> Bool {
        let allowed = CGPreflightPostEventAccess()
        postEventAccess = allowed
        return allowed
    }

    @MainActor
    static func postHID(_ event: CGEvent) {
        if postEventAccess == nil { _ = canPostHID() }
        event.post(tap: .cghidEventTap)
    }

    static func beginTick() {
        waitingForKeyWindow.withLock { $0 = false }
    }

    @MainActor
    static func keyWindowReady(_ ready: Bool, retry: () -> Void = {}) -> Bool {
        if !ready {
            waitingForKeyWindow.withLock { $0 = true }
            retry()
        }
        return ready
    }

    static var isWaitingForKeyWindow: Bool { waitingForKeyWindow.withLock { $0 } }

    @MainActor
    static func resultContext(keyWindowTimedOut: Bool = false) -> [String: Any] {
        var context: [String: Any] = [:]
        if keyWindowTimedOut {
            context["window_focus_at_failure"] = foreignFocus() ?? araratFocus()
        }
        if let access = postEventAccess ?? (keyWindowTimedOut ? canPostHID() : nil) {
            context["post_event_access"] = access
        }
        return context
    }

    static func watchdogContext() -> [String: Any] {
        let focusTimedOut = isWaitingForKeyWindow
        let completed = DispatchSemaphore(value: 0)
        let snapshot = OSAllocatedUnfairLock(initialState: (focus: nil as String?, access: nil as Bool?))
        DispatchQueue.main.async {
            let context = resultContext(keyWindowTimedOut: focusTimedOut)
            snapshot.withLock {
                $0 = (context["window_focus_at_failure"] as? String, context["post_event_access"] as? Bool)
            }
            completed.signal()
        }
        // Why bound the wait: the watchdog must still exit if AppKit is hung.
        _ = completed.wait(timeout: .now() + .milliseconds(500))
        let observed = snapshot.withLock { $0 }
        var context: [String: Any] = [:]
        if focusTimedOut {
            context["window_focus_at_failure"] = observed.focus ?? foreignFocus() ?? "Ararat key window unavailable to watchdog"
        }
        if let access = observed.access ?? (focusTimedOut ? CGPreflightPostEventAccess() : nil) {
            context["post_event_access"] = access
        }
        return context
    }

    private static func araratFocus() -> String {
        describe(owner: nil, title: nil, key: NSApp?.keyWindow?.windowNumber, active: NSApp?.isActive == true)
    }

    private static func foreignFocus() -> String? {
        let identity = foreignWindow()
        guard let owner = identity.owner else { return nil }
        return describe(owner: owner, title: identity.title, key: nil, active: false)
    }

    static func foreignWindow() -> (owner: String?, title: String?, isOnScreen: Bool) {
        let front = NSWorkspace.shared.frontmostApplication
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]] ?? []
        return foreignWindow(in: windows, frontPID: front?.processIdentifier,
                             frontName: front?.localizedName ?? front?.bundleIdentifier,
                             ownPID: ProcessInfo.processInfo.processIdentifier)
    }

    static func foreignWindow(in windows: [[String: Any]], frontPID: Int32?, frontName: String?, ownPID: Int32)
        -> (owner: String?, title: String?, isOnScreen: Bool) {
        let ownerPID = kCGWindowOwnerPID as String
        let ownerName = kCGWindowOwnerName as String
        let foreignPID = frontPID == ownPID ? nil : frontPID
        let window = if let foreignPID {
            windows.first {
                ($0[ownerPID] as? Int32) == foreignPID &&
                    (($0[kCGWindowLayer as String] as? Int) == 0 || ($0[ownerName] as? String) == "UserNotificationCenter")
            }
        } else {
            windows.prefix { ($0[ownerPID] as? Int32) != ownPID }.first {
                ($0[ownerName] as? String) == "UserNotificationCenter"
            }
        }
        return ((window?[ownerName] as? String) ?? (foreignPID == nil ? nil : frontName),
                window?[kCGWindowName as String] as? String, window != nil)
    }

    static func describe(owner: String?, title: String?, key: Int?, active: Bool) -> String {
        if let owner {
            let window = title.flatMap { $0.isEmpty ? nil : "\($0) (\(owner))" } ?? owner
            return "Foreign foreground window: \(window)"
        }
        let app = active ? "Ararat is active" : "Ararat is inactive"
        return key.map { "\(app), key window \($0)" } ?? "\(app), no key window"
    }
}
