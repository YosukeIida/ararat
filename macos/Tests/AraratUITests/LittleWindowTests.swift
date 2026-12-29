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
    model.registrableDomain = "example.com"
    bar.model = model
    bar.layoutSubtreeIfNeeded()
    let longFrames = bar.checkButtonFrames
    let address = try #require(bar.subviews.compactMap { $0 as? NSTextField }.first)
    let longGroup = try #require(longFrames["glyph"]).union(try #require(longFrames["address"]))
    #expect(address.stringValue == longHost)
    #expect(address.lineBreakMode == .byTruncatingHead)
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
    model.registrableDomain = "example.com"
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
            let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in Work" })
            #expect(!open.isHidden)
            let buttons = bar.subviews.compactMap { $0 as? NSButton }.filter { !$0.isHidden }
            for (index, button) in buttons.enumerated() {
                for other in buttons.dropFirst(index + 1) {
                    #expect(!button.frame.intersects(other.frame))
                }
            }
            #expect(buttons.allSatisfy { bar.bounds.contains($0.frame) && !$0.frame.isEmpty })
            #expect(!bar.backButton.isHidden && !bar.forwardButton.isHidden && !bar.addressButton.isHidden)
            #expect(bar.checkPasswordOfferButton.isHidden == !offer)
            if width <= 320 {
                #expect(!buttons.contains { $0.toolTip == "Copy Link" || $0.toolTip == "Extensions" })
                #expect(profile.width <= 28)
            }
            if width == 240 {
                #expect(bar.addressButton.toolTip?.contains("HTTPS") == true)
                #expect(bar.addressButton.accessibilityLabel()?.contains("HTTPS") == true)
            }
            #expect(try visibleText(address).hasSuffix("example.com"))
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

@MainActor
private func visibleText(_ field: NSTextField) throws -> String {
    let font = try #require(field.font)
    let width = try #require(field.cell).drawingRect(forBounds: field.bounds).width
    let text = field.stringValue
    for length in (0...text.count).reversed() {
        let candidate = length == text.count ? text : field.lineBreakMode == .byTruncatingHead
            ? "…" + String(text.suffix(length)) : String(text.prefix(length)) + "…"
        if (candidate as NSString).size(withAttributes: [.font: font]).width <= width {
            return candidate
        }
    }
    return ""
}

@Test @MainActor
func littleWindowShowsTheSiteAndSpaceTogether() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 640, height: 48))
    let address = try #require(bar.subviews.compactMap { $0 as? NSTextField }.first)
    let space = String(repeating: "Research ", count: 15) + "Archive"
    var model = LittleWindowBarModel()
    model.spaces = [.init(id: "work", title: space)]
    for profile in ["Default", String(repeating: "Personal", count: 12)] {
        model.profileName = profile
        for offer in [nil, "Save Password…"] {
            model.passwordOfferTitle = offer
            for width: CGFloat in [640, 480, 400, 320, 240, 800] {
                bar.setFrameSize(NSSize(width: width, height: 48))
                let prefix = "trusted.com." + String(repeating: "w", count: 63)
                model.pageURL = "https://\(prefix).example.co.uk:8443/trusted.com"
                model.registrableDomain = "example.co.uk"
                bar.model = model
                bar.layoutSubtreeIfNeeded()
                let displayed = try visibleText(address)
                #expect(displayed.hasPrefix("…") && displayed.hasSuffix(".example.co.uk"))
                let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in " + space })
                #expect(open.toolTip == "Open in " + space && !open.isHidden)
                let title = try #require(open.subviews.compactMap { $0 as? NSTextField }.first)
                #expect(title.lineBreakMode == .byTruncatingTail)
                let visible = try visibleText(title)
                #expect(open.bounds.contains(title.frame) && !title.isHidden)
                #expect(visible.hasPrefix("Open in R") && visible.hasSuffix("…"))
                #expect(!open.frame.intersects(bar.addressButton.frame))
                #expect(bar.checkPasswordOfferButton.isHidden == (offer == nil))
            }
        }
    }
    model.spaces = [.init(id: "work", title: "Work")]
    for url in ["https://127.0.0.1:8443/", "https://[2001:db8::1]:9443/", "https://مثال.إختبار/",
                "https://例え.テスト/", "file:///tmp/report.pdf", "chrome://settings/"] {
        model.pageURL = url
        model.registrableDomain = nil
        bar.model = model
        bar.layoutSubtreeIfNeeded()
        let content = URLFieldContent(url: url, hasTab: true)
        #expect(try visibleText(address) == content.text)
        #expect(address.lineBreakMode == (content.isHost ? .byTruncatingHead : .byTruncatingTail))
    }
}

@Test @MainActor
func littleWindowWrapsAnOversizedRegisteredLabel() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 480, height: 48))
    var model = LittleWindowBarModel()
    let domain = String(repeating: "w", count: 63) + ".com"
    model.pageURL = "https://\(domain):8080/"
    model.registrableDomain = domain
    model.spaces = [.init(id: "work", title: "Work")]
    bar.model = model
    bar.setFrameSize(NSSize(width: 480, height: bar.intrinsicContentSize.height))
    bar.layoutSubtreeIfNeeded()
    let address = try #require(bar.subviews.compactMap { $0 as? NSTextField }.first)
    #expect(address.stringValue == domain)
    #expect(address.lineBreakMode == .byCharWrapping)
    #expect(address.frame.height >= 2 * 13)
    #expect(bar.bounds.contains(address.frame))
    #expect(!bar.addressButton.frame.intersects(bar.checkOpenFrame))
    bar.setFrameSize(NSSize(width: 1200, height: 48))
    bar.layoutSubtreeIfNeeded()
    #expect(bar.intrinsicContentSize.height == 48)
    #expect(try visibleText(address) == domain)
}

@Test @MainActor
func littleWindowKeepsTheDestinationWhenOnlyTheKeyHintNeedsToHide() throws {
    let bar = LittleWindowBarView(frame: NSRect(x: 0, y: 0, width: 800, height: 48))
    var model = LittleWindowBarModel()
    model.profileName = "Personal"
    model.pageURL = "https://accounts.example.com/"
    model.spaces = [.init(id: "read", title: "Reading List"), .init(id: "work", title: "Work")]
    bar.model = model
    let open = try #require(bar.subviews.first { $0.accessibilityLabel() == "Open in Reading List" })
    let arrow = try #require(bar.subviews.first { $0.accessibilityLabel()?.hasPrefix("Choose a space") == true })
    let labels = open.subviews.compactMap { $0 as? NSTextField }
    let caps = try #require(labels.first { $0.stringValue == "⌘O" })
    bar.layoutSubtreeIfNeeded()
    while !caps.isHidden && bar.frame.width > 480 {
        bar.setFrameSize(NSSize(width: bar.frame.width - 4, height: 48))
        bar.layoutSubtreeIfNeeded()
    }
    bar.setFrameSize(NSSize(width: bar.frame.width + 4, height: 48))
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
    #expect(open.accessibilityLabel() == "Open in Work" && open.toolTip == "Open in Work")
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
    #expect(field.placeholderAttributedString?.string == "Search spaces")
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
func littleWindowSpacePressesOnlyTheFocusedButtonOnce() throws {
    _ = NSApplication.shared
    let previous = URLFieldButton.fullKeyboardAccess
    URLFieldButton.fullKeyboardAccess = { true }
    defer { URLFieldButton.fullKeyboardAccess = previous }
    let frame = NSRect(x: 0, y: 0, width: 800, height: 48)
    let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    let bar = LittleWindowBarView(frame: frame)
    window.contentView = bar
    bar.model.pageURL = "https://example.org/"
    bar.model.passwordOfferTitle = "Save Password…"
    var actions: [String] = []
    bar.onPasswordOffer = { actions.append("save") }
    bar.onCopy = { actions.append("copy") }
    bar.onChooseSpace = { actions.append("choose") }

    func space() throws {
        for (type, repeated) in [(NSEvent.EventType.keyDown, false), (.keyDown, true), (.keyUp, false)] {
            let event = try #require(NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: " ",
                charactersIgnoringModifiers: " ", isARepeat: repeated, keyCode: 49))
            window.sendEvent(event)
        }
    }
    try #require(bar.moveFocus(from: bar.addressButton, reverse: false))
    try #require(window.firstResponder === bar.checkPasswordOfferButton)
    try space()
    #expect(actions == ["save"])
    try #require(bar.moveFocus(from: bar.checkPasswordOfferButton, reverse: false))
    try space()
    #expect(actions == ["save", "copy"])
    try #require(bar.moveFocus(from: nil, reverse: true))
    try space()
    #expect(actions == ["save", "copy", "choose"])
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
    let extensions = try #require(bar.subviews.first { $0.accessibilityLabel() == "Extensions" })
    let save = bar.checkPasswordOfferButton
    let event = try #require(NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [],
        timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil))
    try #require(!extensions.isHidden && !save.isHidden)
    let plain = extensions.layer?.backgroundColor
    extensions.mouseEntered(with: event)
    #expect(extensions.layer?.backgroundColor != plain)
    let saveFill = save.layer?.backgroundColor
    save.mouseEntered(with: event)
    #expect(save.layer?.backgroundColor != saveFill)
    bar.setFrameSize(NSSize(width: 320, height: 48))
    bar.layout()
    #expect(extensions.isHidden)
    model.passwordOfferTitle = nil
    bar.model = model
    #expect(save.isHidden)
    bar.setFrameSize(NSSize(width: 800, height: 48))
    model.passwordOfferTitle = "Save Password…"
    bar.model = model
    bar.layout()
    #expect(!save.isHidden && !extensions.isHidden)
    #expect(save.layer?.backgroundColor == saveFill)
    #expect(extensions.layer?.backgroundColor == plain)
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
