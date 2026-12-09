import Foundation

public enum PeekLinkPreferences {
    public static let shiftClick = "peek-shift-click"
    public static let automatic = "peek-cross-site"

    public static func enabled(_ key: String) -> Bool {
        UserDefaults.standard.object(forKey: key) as? Bool ?? true
    }
}
