import AppKit

enum CheckWindowWait {
    @MainActor private static var postEventAccess: Bool?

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

    @MainActor
    static func resultContext(failed: Bool) -> [String: Any] {
        var context: [String: Any] = [:]
        if let postEventAccess { context["post_event_access"] = postEventAccess }
        guard failed else { return context }
        let front = NSWorkspace.shared.frontmostApplication
        let ownPID = ProcessInfo.processInfo.processIdentifier
        let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            as? [[String: Any]] ?? []
        let ownerPID = kCGWindowOwnerPID as String
        let ownerName = kCGWindowOwnerName as String
        let foreign = front.flatMap { $0.processIdentifier == ownPID ? nil : $0 }
        let window = if let foreign {
            windows.first {
                ($0[ownerPID] as? Int32) == foreign.processIdentifier &&
                    (($0[kCGWindowLayer as String] as? Int) == 0 || ($0[ownerName] as? String) == "UserNotificationCenter")
            }
        } else {
            windows.prefix { ($0[ownerPID] as? Int32) != ownPID }.first {
                ($0[ownerName] as? String) == "UserNotificationCenter"
            }
        }
        let owner = (window?[ownerName] as? String) ?? foreign?.localizedName ?? foreign?.bundleIdentifier
        let title = window?[kCGWindowName as String] as? String
        let key = NSApp?.keyWindow?.windowNumber
        context["window_focus_at_failure"] = describe(owner: owner, title: title, key: key, active: NSApp?.isActive == true)
        return context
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
