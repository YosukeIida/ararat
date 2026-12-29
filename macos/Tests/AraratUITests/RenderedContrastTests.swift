import AppKit
import AraratKit
import Testing
import WindowGuard
@testable import AraratUI

@MainActor
private func render(_ view: NSView) throws -> NSBitmapImageRep {
    let rep = try #require(NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(view.bounds.width) * 2, pixelsHigh: Int(view.bounds.height) * 2,
        bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0))
    rep.size = view.bounds.size
    view.cacheDisplay(in: view.bounds, to: rep)
    return rep
}

private func keepShot(_ data: Data?, _ name: String) throws {
    guard let directory = ProcessInfo.processInfo.environment["ARARAT_TEST_SHOTS"] else { return }
    try data?.write(to: URL(fileURLWithPath: directory).appendingPathComponent(name))
}

private func drawnContrast(_ rep: NSBitmapImageRep, x: Int, top: Int, width: Int, height: Int) throws -> CGFloat {
    func luminance(_ color: NSColor) -> CGFloat {
        func linear(_ value: CGFloat) -> CGFloat { value <= 0.04045 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4) }
        return 0.2126 * linear(color.redComponent) + 0.7152 * linear(color.greenComponent) + 0.0722 * linear(color.blueComponent)
    }
    var counts: [CGFloat: Int] = [:]
    for row in max(0, top * 2)..<min(rep.pixelsHigh, (top + height) * 2) {
        for column in max(0, x * 2)..<min(rep.pixelsWide, (x + width) * 2) {
            counts[luminance(try #require(rep.colorAt(x: column, y: row)?.usingColorSpace(.sRGB))), default: 0] += 1
        }
    }
    let background = try #require(counts.max { $0.value < $1.value }).key
    return try #require(counts.keys.map { (max($0, background) + 0.05) / (min($0, background) + 0.05) }.max())
}

@MainActor
private func views<View: NSView>(_ type: View.Type, in root: NSView) -> [View] {
    ((root as? View).map { [$0] } ?? []) + root.subviews.filter { !($0 is NSControl) || $0 is View }.flatMap { views(type, in: $0) }
}

@Test
func promptsAndNoticeButtonsAreReadableAsTheAppDrawsThem() throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let run = try runHarness(in: directory, commands: "settings-shot \(directory.path)\n", timeoutSeconds: 60)
    let reply = try #require(run.output.split(separator: "\n").first { $0.hasPrefix("ok settings-shot ") }, "\(run.output)\(run.error)")
    let shots = reply.split(separator: " ").dropFirst(2)
    #expect(Set(shots).count == 58)
    for shot in shots {
        let parts = shot.split(separator: ":").map(String.init)
        let data = try Data(contentsOf: directory.appendingPathComponent(parts[0]))
        try keepShot(data, parts[0])
        let frame = parts.dropFirst().compactMap(Int.init)
        let rep = try #require(NSBitmapImageRep(data: data))
        let ratio = try drawnContrast(rep, x: frame[0], top: frame[1], width: frame[2], height: frame[3])
        print("contrast \(parts[0]) \(ratio)")
        #expect(ratio >= (parts[0].hasSuffix("Dismiss.png") ? 3 : 4.5), "\(parts[0]) \(ratio)")
    }
}

@Test(arguments: ["Search", "Paste pairing link"]) @MainActor
func settingsPromptLeavesRoomForTextBeingComposed(label: String) async throws {
    _ = NSApplication.shared
    try await SharedFieldEditor.settings.withLock {
        let adapter = WorkspaceAdapter(windowID: "search-composition")
        let model = SettingsModel(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []),
                                  adapter: adapter, publish: { _ in }, resetWidth: {},
                                  keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
        let controller = SettingsWindowController(model: model)
        let window = try #require(controller.window)
        if label != "Search" {
            window.contentViewController = nil
            window.contentView = SettingsCheckProbe.emptyInput(label)
        }
        defer { window.contentViewController = nil; window.contentView = nil }
        let content = try #require(window.contentView)
        try await waitUntil {
            content.layoutSubtreeIfNeeded()
            return !views(NSTextField.self, in: content).filter(\.isEditable).isEmpty
        }
        let field = try #require(views(NSTextField.self, in: content).first { $0.isEditable })
        #expect(window.makeFirstResponder(field))
        let editor = try #require(field.currentEditor() as? NSTextView)
        @MainActor func compose(_ text: String) {
            editor.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0),
                                 replacementRange: NSRange(location: NSNotFound, length: 0))
        }
        @MainActor func contrast() throws -> CGFloat {
            content.layoutSubtreeIfNeeded()
            let frame = content.convert(field.bounds, from: field)
            let top = content.isFlipped ? frame.minY : content.bounds.height - frame.maxY
            return try drawnContrast(render(content), x: Int(frame.minX) + 24, top: Int(top) + 3, width: Int(frame.width) - 30, height: Int(frame.height) - 6)
        }
        try await waitUntil { (try? contrast()).map { $0 > 3 } ?? false }
        compose("い")
        try await waitUntil { (try? contrast()).map { $0 < 1.1 } ?? false }
        compose("")
        try await waitUntil { (try? contrast()).map { $0 > 3 } ?? false }
        #expect(!window.isVisible)
    }
}

@Test(arguments: [NSAppearance.Name.aqua, .darkAqua]) @MainActor
func siteControlsShowWrappedPermissionNamesAsDrawn(name: NSAppearance.Name) throws {
    _ = NSApplication.shared
    let rows: [[String: Any]] = ["auto-picture-in-picture", "geolocation", "protected-media-identifier"].map {
        ["type": $0, "requestingOrigin": "", "embeddingOrigin": "https://example.org", "setting": NSNull(),
         "defaultSetting": ["kind": "content", "value": "ask"], "source": "user", "mutable": true,
         "allowed": [["kind": "content", "value": "allow"], ["kind": "content", "value": "ask"]], "siteSpecificBlock": false]
    }
    let state = try #require(SiteState(["document": "1", "origin": "https://example.org", "security": "secure", "permissions": rows]))
    let content = SiteControlsContent(model: state, includesFullPage: true)
    let window = NSWindow(contentRect: NSRect(origin: .zero, size: content.preferredSize), styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    window.appearance = NSAppearance(named: name)
    let backdrop = NSBox(frame: NSRect(origin: .zero, size: content.preferredSize))
    backdrop.boxType = .custom
    backdrop.borderWidth = 0
    backdrop.fillColor = .windowBackgroundColor
    window.contentView = backdrop
    backdrop.addSubview(content)
    defer { window.contentView = nil }
    content.frame = backdrop.bounds
    backdrop.layoutSubtreeIfNeeded()
    let rep = try render(backdrop)
    try keepShot(rep.representation(using: .png, properties: [:]), "site-controls-\(name == .aqua ? "light" : "dark").png")
    for permission in state.permissions {
        let label = try #require(views(NSTextField.self, in: content).first { $0.stringValue == permission.displayName })
        let frame = backdrop.convert(label.bounds, from: label)
        let ratio = try drawnContrast(rep, x: Int(frame.minX), top: Int(backdrop.bounds.height - frame.maxY), width: Int(frame.width), height: Int(frame.height))
        #expect(ratio >= 4.5, "\(permission.displayName) \(ratio)")
    }
    #expect(!window.isVisible)
}

@Test(arguments: [NSAppearance.Name.aqua, .darkAqua]) @MainActor
func historyFailureNoticeIsReadableInEveryAppearanceAsDrawn(system: NSAppearance.Name) throws {
    let app = NSApplication.shared
    let appearance = app.appearance
    app.appearance = NSAppearance(named: system)
    defer { app.appearance = appearance }
    let other = try #require(NSAppearance(named: system == .aqua ? .darkAqua : .aqua))
    for dark in [Bool?.none, false, true] {
        let level = dark == true ? 0.05 : 0.95
        let look = dark.map { Look(colors: [LookColor(red: level, green: level, blue: level, x: 0.5, y: 0.5)],
                                   opacity: 1, grain: 0, glass: false, appearance: $0 ? .dark : .light) }
        let space = SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "",
                                  favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .default,
                                  id: "work", title: "Work", icon: nil, look: look, favorites: [], pinned: [], today: [])
        var created: SidebarView?
        other.performAsCurrentDrawingAppearance {
            created = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: "work", selectedId: nil, spaces: [space]))
        }
        let sidebar = try #require(created)
        let container = SidebarContainerView(sidebar: sidebar, page: NSView())
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 640, height: 480), styleMask: [.borderless], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        window.contentView = container
        defer { window.contentView = nil }
        sidebar.showHistoryFailure(true)
        container.layoutSubtreeIfNeeded()
        let rep = try render(container)
        let name = "history-\(system == .aqua ? "light" : "dark")-system-\(dark.map { $0 ? "dark" : "light" } ?? "no")-look.png"
        try keepShot(rep.representation(using: .png, properties: [:]), name)
        let labels = views(NSTextField.self, in: sidebar.historyBanner)
        #expect(labels.count == 2)
        for label in labels {
            let frame = container.convert(label.bounds, from: label)
            let top = container.isFlipped ? frame.minY : container.bounds.height - frame.maxY
            let ratio = try drawnContrast(rep, x: Int(frame.minX), top: Int(top), width: Int(frame.width), height: Int(frame.height))
            #expect(ratio >= 4.5, "\(name) \(label.stringValue) \(ratio)")
        }
        #expect(!window.isVisible)
    }
}
