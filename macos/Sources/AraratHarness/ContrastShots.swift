import AppKit
import AraratKit
import AraratUI

extension HarnessDelegate {
    func settingsShot(directory: String) throws -> String {
        let settings = prepareSettings()
        settings.prepare(shownSpaceID: nil, page: .shortcuts)
        let appearance = NSApp.appearance
        let bounds = NSRect(x: 0, y: 0, width: 960, height: 680)
        let window = NSWindow(contentRect: bounds, styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        let backdrop = NSBox(frame: bounds)
        backdrop.boxType = .custom
        backdrop.borderWidth = 0
        backdrop.fillColor = .windowBackgroundColor
        window.contentView = backdrop
        defer { window.contentView = nil; NSApp.appearance = appearance }

        func views(_ root: NSView) -> [NSView] {
            [root] + root.subviews.filter { !$0.isHidden }.flatMap(views)
        }
        func settle(_ root: NSView) {
            for _ in 0..<20 {
                root.layoutSubtreeIfNeeded()
                RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            }
        }
        NSApp.accessibilitySetValue(true, forAttribute: NSAccessibility.Attribute(rawValue: "AXEnhancedUserInterface"))
        var shots: [String] = []
        func capture(_ root: NSView, _ control: NSView?, _ id: String) throws {
            guard let control, !control.isHiddenOrHasHiddenAncestor else { throw CocoaError(.fileReadUnknown, userInfo: [NSLocalizedDescriptionKey: id]) }
            let frame = root.convert(control.bounds, from: control)
            let left: CGFloat = control is NSSearchField ? 26 : 5
            let top = root.isFlipped ? frame.minY : root.bounds.height - frame.maxY
            guard root.bounds.contains(frame), frame.width > left + 5, frame.height > 6 else {
                throw CocoaError(.fileReadCorruptFile, userInfo: [NSLocalizedDescriptionKey: "\(id) \(frame)"])
            }
            let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(root.bounds.width) * 2,
                                       pixelsHigh: Int(root.bounds.height) * 2, bitsPerSample: 8, samplesPerPixel: 4,
                                       hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
            rep.size = root.bounds.size
            root.cacheDisplay(in: root.bounds, to: rep)
            let file = "\(id).png"
            try rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: directory).appendingPathComponent(file))
            shots.append("\(file):\(Int(frame.minX + left)):\(Int(top) + 3):\(Int(frame.width - left) - 5):\(Int(frame.height) - 6)")
        }
        func input(_ view: NSView, _ id: String) throws {
            view.setFrameOrigin(NSPoint(x: 16, y: 16))
            backdrop.addSubview(view)
            defer { view.removeFromSuperview() }
            settle(backdrop)
            func named(_ element: any NSAccessibilityProtocol) -> Bool {
                if element.accessibilityRole() == .textField,
                   [element.accessibilityLabel(), element.accessibilityTitle(), element.accessibilityPlaceholderValue()]
                       .contains(where: { $0?.isEmpty == false }) { return true }
                return (element.accessibilityChildren() ?? []).compactMap { $0 as? any NSAccessibilityProtocol }.contains(where: named)
            }
            guard named(view) else {
                throw CocoaError(.fileReadUnknown, userInfo: [NSLocalizedDescriptionKey: "no accessible name: \(id)"])
            }
            let field = views(view).compactMap { $0 as? NSTextField }.first { $0.isEditable }
            try capture(backdrop, field, id)
        }
        for (name, theme) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: theme)
            let content = settings.window!.contentView!
            settle(content)
            for field in views(content).compactMap({ $0 as? NSTextField }).filter({ $0.isEditable }) {
                for state in ["idle", "focused"] {
                    settings.window!.makeFirstResponder(state == "focused" ? field : nil)
                    settle(content)
                    let x = content.convert(field.bounds, from: field).minX
                    try capture(content, field, "settings-\(name)-\(state)-\(Int(x))")
                }
            }
            for label in ["Search passwords", "User name", "Website", "Paste pairing link", "8-digit code",
                          "Sync server origin", "Deployment generation", "Operator public key", "24-word recovery phrase",
                          "Space icon", "URL", "https://…", "Profile name", "Space name"] {
                let view = SettingsCheckProbe.emptyInput(label)
                view.setFrameSize(NSSize(width: 260, height: 64))
                let id = label == "https://…" ? "test-link" : label.replacingOccurrences(of: " ", with: "-")
                try input(view, "\(name)-\(id)")
            }
            try input(FindBarView(frame: FindBarView.frame(in: bounds, flipped: false)), "\(name)-find")
            try input(LittleWindowMenuPanel(width: 260, rows: [], showsSearch: true), "\(name)-spaces")
            for mode in [CommandBarMode.newTab, .editURL, .search] {
                let command = CommandBarController()
                command.open(mode: mode, prefill: "", store: nil)
                try input(CommandBarView(controller: command), "\(name)-\(mode)")
            }

            let space = SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "",
                                      favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .default,
                                      id: "work", title: "Work", icon: nil, look: nil, pinnedCollapsed: false,
                                      favorites: [], pinned: [], today: [])
            let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: space.id, selectedId: nil, spaces: [space]))
            let container = SidebarContainerView(sidebar: sidebar, page: NSView())
            container.frame = bounds
            backdrop.addSubview(container)
            sidebar.showHistoryFailure(true)
            container.showTabsCleared {}
            settle(backdrop)
            let buttons = views(container).compactMap { $0 as? NSButton }
            for title in ["Try Again", "Undo", "Dismiss"] {
                let button = buttons.first { $0.title == title || $0.accessibilityLabel() == title }
                try capture(backdrop, button, "\(name)-\(title.replacingOccurrences(of: " ", with: "-"))")
            }
            for label in ["Name", "Search Archived Tabs", "Search Downloads"] {
                switch label {
                case "Name": sidebar.showCreateSpace()
                case "Search Archived Tabs": sidebar.setLibraryOpen(true)
                default: sidebar.showDownloads()
                }
                settle(backdrop)
                let field = views(sidebar).compactMap { $0 as? NSTextField }.first { $0.placeholderAttributedString?.string == label }
                let id = label.replacingOccurrences(of: " ", with: "-")
                try capture(backdrop, field, "\(name)-\(id)")
                guard let search = field as? NSSearchField else { continue }
                guard search.accessibilityLabel() == label else {
                    throw CocoaError(.fileReadUnknown, userInfo: [NSLocalizedDescriptionKey: label])
                }
                for (tint, hue, red, green, blue) in [
                    ("blue", 0.6, 0.175, 0.435, 0.825), ("red", 0.0, 0.825, 0.175, 0.175),
                    ("yellow", 1.0 / 6, 0.825, 0.825, 0.175), ("green", 1.0 / 3, 0.175, 0.825, 0.175)
                ] {
                    let color = LookColor(red: red, green: green, blue: blue, x: hue, y: 0.5)
                    let look = Look(colors: [color], opacity: 0.45, grain: 0, glass: false,
                                    appearance: theme == .aqua ? .light : .dark)
                    sidebar.previewLook(spaceID: space.id, look: look)
                    settle(backdrop)
                    try capture(backdrop, search, "\(name)-\(tint)-\(id)")
                }
                sidebar.previewLook(spaceID: space.id, look: nil, active: false)
            }
            container.removeFromSuperview()
        }
        return shots.joined(separator: " ")
    }
}
