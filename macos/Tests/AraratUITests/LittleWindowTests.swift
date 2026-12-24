import AppKit
import AraratKit
import Testing
@testable import AraratUI

/// U27h: the Little Window's bar model — the Open-in label and its disabled states, the space
/// menu's search (every space of the profile, no Most Recent), and the address rule.
@Test @MainActor
func littleWindowOpenInFollowsTheDefaultDestination() {
    var model = LittleWindowBarModel()
    model.profileName = "Default"
    model.profiles = ["Default", "Profile 1"]
    model.spaces = [.init(id: "work", title: "Work"), .init(id: "personal", title: "Personal"),
                    .init(id: "reading", title: "Reading")]
    model.defaultSpaceID = "personal"
    model.pageURL = "https://example.com/page"
    #expect(model.destination?.id == "personal")
    #expect(model.openInTitle == "Open in Personal")
    #expect(model.openEnabled)
    // A stale default (the space was deleted) falls back to the profile's first space.
    model.defaultSpaceID = "gone"
    #expect(model.destination?.id == "work")
    #expect(model.openInTitle == "Open in Work")
    // No page yet: the menu-created Little Window on about:blank has nothing to open.
    model.pageURL = "about:blank"
    #expect(!model.openEnabled)
    model.pageURL = nil
    #expect(!model.openEnabled)
    // No space at all: Open is disabled and the label drops the name.
    model.spaces = []
    model.defaultSpaceID = nil
    model.pageURL = "https://example.com/page"
    #expect(!model.openEnabled)
    #expect(model.openInTitle == "Open in")
}

@Test @MainActor
func littleWindowSpaceMenuSearchesTheProfilesSpaces() {
    var model = LittleWindowBarModel()
    model.spaces = [.init(id: "work", title: "Work"), .init(id: "personal", title: "Personal"),
                    .init(id: "reading", title: "Reading")]
    #expect(model.filteredSpaces.map(\.title) == ["Work", "Personal", "Reading"])
    model.search = "per"
    #expect(model.filteredSpaces.map(\.title) == ["Personal"])
    model.search = "REA"
    #expect(model.filteredSpaces.map(\.title) == ["Reading"])
    model.search = "  "
    #expect(model.filteredSpaces.count == 3)
    model.search = "nothing"
    #expect(model.filteredSpaces.isEmpty)
    // The menu lists the profile's spaces only: no Most Recent item exists.
    #expect(!model.spaces.contains { $0.title.localizedCaseInsensitiveContains("most recent") })
}

@Test @MainActor
func littleWindowAddressUsesTheURLFieldRule() {
    var model = LittleWindowBarModel()
    model.pageURL = "https://user:pw@real.example:8443/a"
    #expect(model.addressText == "real.example")
    #expect(model.copyEnabled)
    model.pageURL = "file:///Users/someone/Notes/spec.md"
    #expect(model.addressText == "spec.md")
    model.pageURL = "data:text/html,<title>x</title>"
    #expect(model.addressText == "data:")
    model.pageURL = "about:blank"
    #expect(model.addressText == URLFieldContent.placeholderText)
    #expect(model.copyEnabled)
    model.pageURL = "chrome://settings/"
    #expect(model.address.showsGear)
    #expect(model.addressText == "chrome://settings/")
    model.pageURL = nil
    #expect(model.addressText == URLFieldContent.placeholderText)
    #expect(!model.copyEnabled)
}

/// The bar's geometry follows the design's step rule: 48 pt tall, the ⌘L bar 504 pt, the
/// board's colours and radii.
@Test @MainActor
func littleWindowBarLaysOutTheBoardsBand() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 640, height: LittleWindowMetrics.barHeight))
    var model = LittleWindowBarModel()
    model.profileName = "Default"
    model.profiles = ["Default", "Profile 1"]
    model.spaces = [.init(id: "work", title: "Work")]
    model.defaultSpaceID = "work"
    model.pageURL = "https://example.com/page"
    bar.model = model
    bar.layoutSubtreeIfNeeded()
    #expect(LittleWindowMetrics.barHeight == 48)
    #expect(LittleWindowMetrics.commandBarWidth == 504)
    #expect(LittleWindowMetrics.contentRadius == 10)
    #expect(bar.checkProfileTitle == "Default")
    #expect(bar.checkOpenTitle == "Open in Work")
    #expect(bar.checkOpenEnabled)
    #expect(bar.checkCopyEnabled)
    #expect(bar.checkAddressText == "example.com")
    // The chip starts clear of the traffic lights and the buttons end at the trailing inset.
    let frames = bar.checkButtonFrames
    #expect((frames["profile"]?.minX ?? 0) >= 80)
    let profile = try #require(frames["profile"])
    let copy = try #require(frames["copy"])
    let regionCentre = (LittleWindowMetrics.addressInset + copy.minX) / 2
    let group = try #require(frames["glyph"]).union(try #require(frames["address"]))
    #expect(abs(group.minX - max(profile.maxX + 16, regionCentre - group.width / 2)) <= 1)
    #expect(abs((frames["chevron"]?.maxX ?? 0) - (640 - LittleWindowMetrics.trailingInset)) <= 1)
    #expect((frames["open"]?.maxX ?? 0) <= (frames["chevron"]?.minX ?? 0))
    #expect((frames["copy"]?.maxX ?? 0) <= (frames["open"]?.minX ?? 0))
    #expect((frames["address"]?.maxX ?? 0) <= (frames["copy"]?.minX ?? 0))
    let colour = bar.layer?.backgroundColor.flatMap { NSColor(cgColor: $0) }
    #expect(abs((colour?.redComponent ?? 0) - 0x23 / 255) < 0.01)
    #expect(abs((colour?.blueComponent ?? 0) - 0x27 / 255) < 0.01)

    let longHost = Array(repeating: String(repeating: "a", count: 50), count: 3).joined(separator: ".") + ".example.com"
    model.pageURL = "https://\(longHost)/page"
    bar.model = model
    bar.layoutSubtreeIfNeeded()
    let longFrames = bar.checkButtonFrames
    let address = try #require(bar.subviews.compactMap { $0 as? NSTextField }.first)
    let longGroup = try #require(longFrames["glyph"]).union(try #require(longFrames["address"]))
    #expect(address.stringValue == longHost)
    #expect(address.lineBreakMode == .byTruncatingTail)
    #expect(address.frame.width < address.intrinsicContentSize.width)
    #expect(longGroup.minX >= profile.maxX + 16)
    #expect(longGroup.maxX <= copy.minX - 16)

    model.profileName = "University Research and Teaching"
    bar.model = model
    bar.layoutSubtreeIfNeeded()
    let longProfileFrames = bar.checkButtonFrames
    let longProfile = try #require(longProfileFrames["profile"])
    let longProfileAddress = try #require(longProfileFrames["address"])
    let shiftedGroup = try #require(longProfileFrames["glyph"]).union(longProfileAddress)
    #expect(abs(shiftedGroup.minX - (longProfile.maxX + 16)) <= 1)
    #expect(longProfileAddress.width >= 72)
    #expect(longProfileAddress.width < address.intrinsicContentSize.width)
}

@Test @MainActor
func littleWindowAddressUsesTheAvailableWidthAndAppearsOnce() throws {
    let root = NSView(frame: NSRect(x: 0, y: 0, width: 640, height: 48))
    let bar = LittleWindowBarView(frame: .zero)
    root.addSubview(bar)
    NSLayoutConstraint.activate([
        bar.leadingAnchor.constraint(equalTo: root.leadingAnchor), bar.trailingAnchor.constraint(equalTo: root.trailingAnchor),
        bar.topAnchor.constraint(equalTo: root.topAnchor), bar.heightAnchor.constraint(equalToConstant: 48),
    ])
    var model = LittleWindowBarModel()
    model.profileName = "Default"
    model.pageURL = "https://accounts.example.com/path"
    model.spaces = [.init(id: "work", title: "Work")]
    let address = try #require(bar.subviews.compactMap { $0 as? NSTextField }.first)
    for offer in [false, true] {
        model.passwordOfferTitle = offer ? "Save Password…" : nil
        bar.model = model
        for width: CGFloat in [640, 480, 400, 320, 240, 640] {
            root.frame.size.width = width
            root.layoutSubtreeIfNeeded()
            let frames = bar.checkButtonFrames
            let profile = try #require(frames["profile"])
            let glyph = try #require(frames["glyph"])
            let end = offer ? bar.checkPasswordOfferButton.frame.minX : bar.checkCopyFrame.minX
            if width == 640 {
                let space = end - profile.maxX - 32 - (address.frame.minX - glyph.minX)
                #expect(address.frame.width >= min(space, address.intrinsicContentSize.width) - 1)
                #expect(address.frame.width > 100)
            }
            let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in" })
            #expect(open.isHidden == (width < 640))
            let buttons = bar.subviews.compactMap { $0 as? NSButton }.filter { !$0.isHidden }
                .sorted { $0.frame.minX < $1.frame.minX }
            for (left, right) in zip(buttons, buttons.dropFirst()) {
                #expect(left.frame.maxX <= right.frame.minX)
            }
            #expect(buttons.allSatisfy { bar.bounds.contains($0.frame) && !$0.frame.isEmpty })
            #expect(!bar.backButton.isHidden && !bar.forwardButton.isHidden && !bar.addressButton.isHidden)
            #expect(bar.checkPasswordOfferButton.isHidden == !offer)
            #expect(address.frame.width >= (width == 240 && offer ? 40 : 72))
            if width == 400 && !offer {
                #expect(profile.width <= 28)
                #expect(buttons.contains { $0.toolTip == "Extensions" })
            }
            if width == 480 {
                #expect(profile.width > 28)
                #expect(buttons.contains { $0.toolTip == "Copy Link" })
            }
            if width <= 320 {
                #expect(!buttons.contains { $0.toolTip == "Copy Link" || $0.toolTip == "Extensions" })
                #expect(profile.width <= 28)
            }
            if width == 240 {
                #expect(bar.addressButton.toolTip?.contains("HTTPS") == true)
                #expect(bar.addressButton.accessibilityLabel()?.contains("HTTPS") == true)
            }
            let font = try #require(address.font)
            let host = address.stringValue
            let usable = address.cell?.drawingRect(forBounds: address.bounds).width ?? 0
            let displayed = (0...host.count).reversed().compactMap { length -> String? in
                let text = String(host.prefix(length)) + (length < host.count ? "…" : "")
                return (text as NSString).size(withAttributes: [.font: font]).width <= usable ? text : nil
            }.first ?? ""
            #expect(!displayed.isEmpty)
            print("Little Window measured=\(displayed) usable=\(usable)")
            print("Little Window width=\(width) password=\(offer) address=\(address.frame.width) profile=\(profile.width)")
        }
    }
    let children = NSAccessibility.unignoredChildren(from: bar.accessibilityChildren() ?? [])
    let parts = children.compactMap { $0 as? any NSAccessibilityProtocol }.filter {
        $0.accessibilityRole() == .image || $0.accessibilityRole() == .staticText
            || $0.accessibilityLabel()?.hasPrefix("Address") == true
    }
    #expect(parts.count == 1)
    #expect(parts.first?.accessibilityRole() == .button)
}

@Test @MainActor
func littleWindowKeepsTheDestinationWhenOnlyTheKeyHintNeedsToHide() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 640, height: 48))
    var model = LittleWindowBarModel()
    model.profileName = "Personal"
    model.pageURL = "https://accounts.example.com/"
    model.spaces = [.init(id: "read", title: "Reading List"), .init(id: "work", title: "Work")]
    let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in" })
    let arrow = try #require(bar.subviews.first { $0.accessibilityLabel()?.hasPrefix("Choose a space") == true })
    let labels = open.subviews.compactMap { $0 as? NSTextField }
    let caps = try #require(labels.first { $0.stringValue == "⌘O" })
    for offer in [false, true, false] {
        model.passwordOfferTitle = offer ? "Save Password…" : nil
        bar.model = model
        bar.layoutSubtreeIfNeeded()
        let text = try #require(labels.first { $0.stringValue == "Open in Reading List" })
        #expect(!open.isHidden && !text.isHidden && open.bounds.contains(text.frame))
        #expect(caps.isHidden == offer)
        if !offer { #expect(text.frame.maxX <= caps.frame.minX && open.bounds.contains(caps.frame)) }
        let frames = bar.subviews.compactMap { $0 as? NSButton }.filter { !$0.isHidden }.map(\.frame)
            .sorted { $0.minX < $1.minX }
        for (left, right) in zip(frames, frames.dropFirst()) { #expect(left.maxX <= right.minX) }
        #expect(try #require(bar.checkButtonFrames["address"]).width >= 72)
        #expect(arrow.toolTip == "Choose a space. ⌘O opens in Reading List")
        #expect(arrow.accessibilityLabel() == arrow.toolTip)
    }
    model.defaultSpaceID = "work"
    bar.model = model
    #expect(arrow.toolTip == "Choose a space. ⌘O opens in Work")
    #expect(arrow.accessibilityLabel() == arrow.toolTip)
    model.spaces = []
    bar.model = model
    #expect(arrow.toolTip == "Choose a space")
    #expect(arrow.accessibilityLabel() == arrow.toolTip)
    for (url, suffix) in [("about:blank", ""), ("chrome://settings", ""), ("http://example.org/", ", HTTP"),
                          ("https://example.org/", ", HTTPS")] {
        model.pageURL = url
        bar.model = model
        #expect(bar.addressButton.accessibilityLabel() == "Address, \(model.addressText)\(suffix)")
        #expect(bar.addressButton.toolTip == "Edit Address (⌘L)\(suffix)")
    }
}

@Test @MainActor
func littleWindowBarRoutesOnlyItsDragAreasToTheBar() throws {
    let root = NSView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
    let bar = LittleWindowBarView(frame: NSRect(x: 30, y: 500, width: 720, height: 48))
    root.addSubview(bar)
    NSLayoutConstraint.activate([
        bar.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 30),
        bar.topAnchor.constraint(equalTo: root.topAnchor, constant: 52),
        bar.widthAnchor.constraint(equalToConstant: 720),
        bar.heightAnchor.constraint(equalToConstant: 48),
    ])
    var model = LittleWindowBarModel()
    model.profileName = "Default"
    model.spaces = [.init(id: "work", title: "Work")]
    model.defaultSpaceID = "work"
    model.pageURL = "https://example.com/page"
    bar.model = model
    root.layoutSubtreeIfNeeded()
    for name in ["address", "glyph", "profile", "back", "forward", "copy", "extensions", "open", "chevron"] {
        let frame = try #require(bar.checkButtonFrames[name])
        #expect(!frame.isEmpty)
        let point = bar.convert(NSPoint(x: frame.midX, y: frame.midY), to: root)
        let target = try #require(root.hitTest(point))
        if name == "address" || name == "glyph" {
            #expect(target === bar.addressButton)
        } else {
            #expect(target is NSControl)
            #expect(target !== bar)
        }
    }
    #expect(root.hitTest(bar.convert(NSPoint(x: 360, y: 40), to: root)) === bar)
    #expect(root.hitTest(NSPoint(x: 360, y: 499)) === root)
    #expect(bar.acceptsFirstMouse(for: nil))
    #expect(!bar.mouseDownCanMoveWindow)
}

@Test @MainActor
func littleWindowBarButtonsDrawOnlyTheirIntendedText() {
    let profile = LittleWindowProfileChip()
    #expect(profile.title.isEmpty)
    let open = LittleWindowBarButton(style: .text, symbol: nil, title: "Open in Work", caps: "⌘O")
    #expect(open.title.isEmpty)
    #expect(open.subviews.compactMap { ($0 as? NSTextField)?.stringValue } == ["Open in Work", "⌘O"])
    for style: LittleWindowBarButton.Style in [.icon, .chevron] {
        let button = LittleWindowBarButton(style: style, symbol: "chevron.down", title: "Choose a space")
        #expect(button.title.isEmpty)
        #expect(button.image != nil)
        #expect(button.imagePosition == .imageOnly)
        #expect(button.subviews.allSatisfy { !($0 is NSTextField) })
    }
}

@Test @MainActor
func littleWindowSpaceSearchKeepsTextAfterItsSearchButton() {
    let panel = LittleWindowMenuPanel(width: LittleWindowMetrics.menuWidth, rows: [], showsSearch: true)
    panel.layoutSubtreeIfNeeded()
    let field = panel.checkSearchField
    #expect(field.placeholderString == "Search spaces")
    for text in ["", "per"] {
        field.stringValue = text
        #expect(field.searchTextBounds.minX >= field.searchButtonBounds.maxX + 4)
        #expect(field.searchTextBounds.width > 0)
        #expect(field.bounds.contains(field.searchTextBounds))
    }
}

/// The space menu's panel: a search field and the rows it filters, at the board's width.
@Test @MainActor
func littleWindowMenuPanelFiltersItsRows() {
    let panel = LittleWindowMenuPanel(width: LittleWindowMetrics.menuWidth, rows: [
        .init(id: "work", title: "Work", selected: true),
        .init(id: "personal", title: "Personal"),
        .init(id: "reading", title: "Reading"),
    ], showsSearch: true)
    panel.layoutSubtreeIfNeeded()
    #expect(panel.checkWidth == 210)
    #expect(panel.checkRowTitles == ["Work", "Personal", "Reading"])
    #expect(panel.checkHeight == 118)
    var selected: String?
    panel.onSelect = { selected = $0 }
    panel.checkClickRow("reading")
    #expect(selected == "reading")
    var query: String?
    panel.onSearch = { query = $0 }
    panel.checkTypeSearch("per")
    #expect(query == "per")
    panel.rows = []
    panel.layoutSubtreeIfNeeded()
    #expect(panel.checkHeight == 42)
}

@Test @MainActor
func littleWindowProfileMenuUsesItsEntireHeightForRows() throws {
    let panel = LittleWindowMenuPanel(width: LittleWindowMetrics.profileMenuWidth, rows: [
        .init(id: "default", title: "Default", selected: true),
        .init(id: "client", title: "Client work"),
    ], showsSearch: false)
    panel.layoutSubtreeIfNeeded()
    let stack = try #require(panel.subviews.compactMap { $0 as? NSStackView }.first)
    #expect(panel.checkSearchField.superview == nil)
    #expect(panel.checkHeight == 60)
    #expect(stack.frame == NSRect(x: 5, y: 5, width: 190, height: 50))
    #expect(stack.arrangedSubviews.allSatisfy { $0.frame.width == 190 && $0.frame.height == 24 })
}

/// The ⌘L bar sits inside the Little Window (the board's 78 pt below the top, rounded to 80)
/// and keeps the design's 504 pt width.
@Test @MainActor
func littleWindowCommandBarSitsInsideTheWindow() {
    let window = NSRect(x: 100, y: 100, width: 640, height: 400)
    let frame = CommandBarMetrics.littleWindowPanelFrame(windowFrame: window, width: LittleWindowMetrics.commandBarWidth, rows: 0)
    #expect(frame.width == 504)
    #expect(abs(frame.midX - window.midX) <= 0.5)
    #expect(abs(frame.maxY - (window.maxY - 80)) <= 0.5)
    #expect(frame.minY >= window.minY)
    #expect(CommandBarMetrics.littleWindowPanelFrame(windowFrame: window, width: 504, rows: 5).height
            == CommandBarMetrics.height(forRows: 5))

    let parent = NSWindow(contentRect: window, styleMask: [.titled], backing: .buffered, defer: false)
    parent.appearance = NSAppearance(named: .aqua)
    let presenter = CommandBarPresenter(parent: parent, visible: false, bindings: [], highlight: .systemBlue,
                                        width: LittleWindowMetrics.commandBarWidth)
    #expect(presenter.panel.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua)
}

@Test @MainActor
func littleWindowAddressAndHistoryAtMinimumWidth() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 480, height: 48))
    var model = LittleWindowBarModel()
    model.profileName = String(repeating: "Work", count: 10)
    model.pageURL = "http://example.test/path"
    model.spaces = [.init(id: "work", title: model.profileName)]
    model.passwordOfferTitle = "Save Password…"
    bar.model = model
    bar.layoutSubtreeIfNeeded()
    #expect(model.addressSymbol == "globe")
    #expect(bar.addressButton.accessibilityRole() == .button)
    #expect(bar.addressButton.accessibilityLabel()?.contains("example.test") == true)
    let frames = bar.checkButtonFrames
    #expect(try #require(frames["address"]).width > 0)
    #expect(try #require(frames["forward"]).maxX <= #require(frames["profile"]).minX)
    #expect(try #require(frames["profile"]).maxX <= bar.addressButton.frame.minX)
    #expect(bar.addressButton.frame.maxX <= bar.checkPasswordOfferButton.frame.minX)
    #expect(!bar.backButton.isEnabled && !bar.forwardButton.isEnabled)
    model.pageURL = "https://example.test/"
    model.updateHistory(active: "page", tabs: [["live_id": "page", "canGoBack": true]])
    bar.model = model
    #expect(model.addressSymbol == "lock")
    #expect(bar.backButton.isEnabled && !bar.forwardButton.isEnabled)
    #expect(bar.backButton.accessibilityRole() == .button)
    #expect(bar.forwardButton.accessibilityRole() == .button)
    #expect(bar.backButton.accessibilityLabel() == "Back")
    #expect(bar.forwardButton.accessibilityLabel() == "Forward")
    var steps: [Bool] = []
    bar.onHistory = { steps.append($0) }
    #expect(bar.backButton.accessibilityPerformPress())
    model.updateHistory(active: "page", tabs: [["live_id": "page", "canGoForward": true]])
    bar.model = model
    #expect(bar.forwardButton.accessibilityPerformPress())
    #expect(steps == [false, true])
    bar.historyEnabled = false
    #expect(!bar.forwardButton.isEnabled)
    #expect(!bar.forwardButton.accessibilityPerformPress())
    #expect(steps == [false, true])
    bar.historyEnabled = true
    #expect(bar.forwardButton.isEnabled)
}

@Test @MainActor
func littleWindowButtonsClearPointerColorWhenHidden() throws {
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 800, height: 48), styleMask: [.titled],
                          backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 800, height: 48))
    window.contentView?.addSubview(bar)
    var model = LittleWindowBarModel()
    model.profileName = "Personal"
    model.pageURL = "https://example.org/"
    model.spaces = [.init(id: "work", title: "Work")]
    model.passwordOfferTitle = "Save Password…"
    bar.model = model
    bar.layout()
    let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in" })
    let save = try #require(bar.subviews.compactMap { $0 as? URLFieldButton }.first { $0.role == .passwordOffer })
    let event = try #require(NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [],
        timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil))
    try #require(!open.isHidden && !save.isHidden)
    let plain = open.layer?.backgroundColor
    open.mouseEntered(with: event)
    #expect(open.layer?.backgroundColor != plain)
    save.mouseEntered(with: event)
    save.isPressed = true
    bar.setFrameSize(NSSize(width: 480, height: 48))
    bar.layout()
    #expect(open.isHidden)
    model.passwordOfferTitle = nil
    bar.model = model
    #expect(save.isHidden)
    bar.setFrameSize(NSSize(width: 800, height: 48))
    model.passwordOfferTitle = "Save Password…"
    bar.model = model
    bar.layout()
    #expect(!save.isHidden && !open.isHidden)
    #expect(!save.isHovered && !save.isPressed)
    #expect(open.layer?.backgroundColor == plain)
}

@Test @MainActor
func littleWindowSymbolsContrastWithTheirBackground() throws {
    func luminance(_ color: NSColor) -> CGFloat {
        func linear(_ c: CGFloat) -> CGFloat {
            c <= 0.04045 ? c / 12.92 : pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * linear(color.redComponent) + 0.7152 * linear(color.greenComponent)
            + 0.0722 * linear(color.blueComponent)
    }

    let frame = NSRect(x: 0, y: 0, width: 800, height: 48)
    for name in [NSAppearance.Name.aqua, .darkAqua] {
        let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
        window.isReleasedWhenClosed = false
        defer { window.close() }
        window.appearance = NSAppearance(named: name)
        let bar = LittleWindowBarView(frame: frame)
        window.contentView = bar
        var model = LittleWindowBarModel()
        model.pageURL = "https://example.org/"
        model.spaces = [.init(id: "work", title: "Work")]
        model.updateHistory(active: "page", tabs: [["live_id": "page", "canGoBack": true, "canGoForward": true]])
        bar.model = model
        bar.layoutSubtreeIfNeeded()
        let buttons = bar.subviews.compactMap { $0 as? LittleWindowBarButton }
        for label in ["Back", "Forward", "Copy Link", "Extensions", "Choose a space"] {
            let button = try #require(buttons.first { $0.accessibilityLabel()?.hasPrefix(label) == true })
            #expect(button.isEnabled && !button.isHidden)
            let rect = button.frame
            let image = try #require(bar.bitmapImageRepForCachingDisplay(in: rect))
            bar.cacheDisplay(in: rect, to: image)
            let w = image.pixelsWide, h = image.pixelsHigh
            func pixel(_ x: Int, _ y: Int) throws -> CGFloat {
                let color = try #require(image.colorAt(x: x, y: y)?.usingColorSpace(.sRGB))
                return luminance(color)
            }
            let background = try pixel(1, h / 2)
            var ratio: CGFloat = 1
            for y in h / 5 ..< h * 4 / 5 {
                for x in w / 5 ..< w * 4 / 5 {
                    let ink = try pixel(x, y)
                    ratio = max(ratio, (max(ink, background) + 0.05) / (min(ink, background) + 0.05))
                }
            }
            print(name.rawValue, label, ratio)
            #expect(ratio >= 3, "\(name.rawValue) \(label)")
        }
    }
}

@Test @MainActor
func littleWindowAppearanceStaysLocalToTheBar() throws {
    for name in [NSAppearance.Name.aqua, .darkAqua] {
        let root = NSView()
        root.appearance = NSAppearance(named: name)
        root.addSubview(LittleWindowBarView())
        let privateBar = PrivatePopupBarView()
        root.addSubview(privateBar)
        #expect(privateBar.effectiveAppearance.name == name)
        let mask = try #require(privateBar.subviews.compactMap { $0 as? NSImageView }.first)
        #expect(mask.contentTintColor == LittleWindowMetrics.barSecondaryText)
        #expect(privateBar.layer?.backgroundColor == LittleWindowMetrics.barBackground.cgColor)
        #expect(root.effectiveAppearance.name == name)
        for search in [false, true] {
            let panel = LittleWindowMenuPanel(width: LittleWindowMetrics.menuWidth, rows: [], showsSearch: search)
            let popover = NSPopover()
            popover.appearance = panel.appearance
            #expect(panel.effectiveAppearance.name == .darkAqua)
            #expect(popover.appearance?.name == .darkAqua)
        }
    }
}

@Test @MainActor
func littleWindowDisabledIconsHaveNoFill() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 800, height: 48))
    var model = LittleWindowBarModel()
    model.updateHistory(active: "page", tabs: [["live_id": "page", "canGoBack": true, "canGoForward": false]])
    bar.model = model
    #expect(bar.backButton.isEnabled && !bar.forwardButton.isEnabled)
    #expect(try #require(bar.backButton.layer?.backgroundColor).alpha == 0)
    #expect(try #require(bar.forwardButton.layer?.backgroundColor).alpha == 0)
    let open = LittleWindowBarButton(style: .text, symbol: nil, title: "Open in Work", caps: "⌘O")
    open.isEnabled = false
    #expect(open.layer?.backgroundColor == LittleWindowMetrics.disabledFill.cgColor)
}
