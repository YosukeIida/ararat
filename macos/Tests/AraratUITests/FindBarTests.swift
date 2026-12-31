import AppKit
import AraratKit
import Testing
@testable import AraratUI

@Test @MainActor
func findOverlayTracksThePageRectWhenItResizes() {
    let snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [])
    let page = NSView()
    let container = SidebarContainerView(sidebar: SidebarView(snapshot: snapshot), page: page)
    container.frame = NSRect(x: 0, y: 0, width: 1000, height: 700)
    container.layoutSubtreeIfNeeded()
    let first = NSRect(x: 0, y: 0, width: 600, height: 500)
    container.setFindPageRect(first)
    let firstFrame = container.findBar.convert(container.findBar.bounds, to: page)
    #expect(firstFrame.maxX == first.maxX - 8 && firstFrame.maxY == first.maxY - 8 && firstFrame.height == 40 && firstFrame.width == 380)
    let second = NSRect(x: 0, y: 0, width: 220, height: 300)
    container.setFindPageRect(second)
    let secondFrame = container.findBar.convert(container.findBar.bounds, to: page)
    #expect(secondFrame.maxX == second.maxX - 8 && secondFrame.width == 204)
}

@Test @MainActor
func findOverlayRemainsAboveASeparateHostedPage() {
    _ = NSApplication.shared
    let snapshot = WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [])
    let root = NSView(frame: NSRect(x: 0, y: 0, width: 800, height: 600))
    let host = NSWindow(contentRect: root.frame, styleMask: .borderless, backing: .buffered, defer: false)
    host.contentView = root
    let page = NSView()
    let container = SidebarContainerView(sidebar: SidebarView(snapshot: snapshot), page: page)
    container.frame = root.bounds
    root.addSubview(container)
    container.layoutSubtreeIfNeeded()
    container.setFindPageRect(NSRect(x: 0, y: 0, width: 150, height: 580))
    let hostedPage = NSView(frame: container.convert(page.bounds, from: page))
    root.addSubview(hostedPage)
    container.placeFindBarAbovePage(in: root)
    var targets: [ObjectIdentifier] = []
    container.findBar.postAccessibility = { element, _, _ in targets.append(ObjectIdentifier(element)) }
    container.findBar.update(state: ["visible": true, "text": "needle", "matches": 1, "ordinal": 1, "request_id": 1, "final_update": true])
    #expect(targets == [ObjectIdentifier(host)])
    let frame = container.findBar.frame
    let hit = root.hitTest(NSPoint(x: frame.midX, y: frame.midY))
    #expect(hit?.isDescendant(of: container.findBar) == true)
    #expect(container.findBar.convert(container.findBar.bounds, to: page).width == 134)
    container.setFindPageRect(NSRect(x: 0, y: 0, width: 100, height: 400))
    #expect(container.findBar.convert(container.findBar.bounds, to: page).width == 84)
}

@Test @MainActor
func announcementsFollowTheSourceBetweenWindowsAndUseTheAppBeforeAttachment() {
    let app = NSApplication.shared
    let source = NSView()
    let frame = NSRect(x: 0, y: 0, width: 400, height: 300)
    let panel = NSPanel(contentRect: frame, styleMask: .nonactivatingPanel, backing: .buffered, defer: false)
    let settings = NSWindow(contentRect: frame, styleMask: .titled, backing: .buffered, defer: false)
    var targets: [ObjectIdentifier] = []
    let post: ToastPresentation.Post = { element, _, _ in targets.append(ObjectIdentifier(element)) }
    ToastPresentation.announce("Starting", from: source, post: post)
    panel.contentView?.addSubview(source)
    ToastPresentation.announce("Search unavailable", from: source, post: post)
    settings.contentView?.addSubview(source)
    ToastPresentation.announce("Connected", from: source, post: post)
    #expect(targets == [ObjectIdentifier(app), ObjectIdentifier(panel), ObjectIdentifier(settings)])
}

@Test @MainActor
func findResultsShowTheTrailingCountAndDisableNavigationForEmptyOrMissingText() throws {
    _ = NSApplication.shared
    let view = FindBarView(frame: NSRect(x: 0, y: 0, width: 380, height: 40))
    let window = NSWindow(contentRect: view.frame, styleMask: .borderless, backing: .buffered, defer: false)
    window.contentView?.addSubview(view)
    defer { view.removeFromSuperview() }
    view.layoutSubtreeIfNeeded()
    let colors = PageOverlayColors(view.effectiveAppearance)
    var announcements: [String] = []
    let count = try #require(view.subviews.compactMap { $0 as? NSTextField }
        .first { $0.identifier?.rawValue == "find-match-count" })
    view.postAccessibility = { element, notification, info in
        #expect(element === window)
        #expect(notification == .announcementRequested)
        #expect(info[.priority] as? Int == NSAccessibilityPriorityLevel.medium.rawValue)
        announcements.append(info[.announcement] as? String ?? "")
    }
    let spinner = try #require(view.subviews.compactMap { $0 as? NSProgressIndicator }.first)
    let buttons = view.subviews.compactMap { $0 as? NSButton }
    #expect(buttons.count == 3)
    #expect(buttons.allSatisfy { $0.image != nil && $0.imagePosition == .imageOnly })
    #expect(!view.field.isBezeled && !view.field.drawsBackground)
    #expect(view.field.focusRingType == .none)
    #expect(view.layer?.shadowOpacity == 0.26)
    #expect(buttons.map(\.isEnabled) == [false, false, true])
    #expect(count.alignment == .right)
    #expect(view.field.frame.maxX <= count.frame.minX)
    #expect(count.frame.maxX <= buttons[0].frame.minX)
    #expect(view.bounds.contains(count.frame))
    #expect(spinner.isHidden)
    view.update(state: ["visible": true, "text": "needle", "matches": 0, "request_id": -1, "final_update": false])
    #expect(spinner.isHidden)
    view.update(state: ["visible": true, "text": "needle", "matches": 0, "request_id": 7, "final_update": false])
    #expect(view.requestID == 7 && !view.finalUpdate)
    #expect(spinner.isHidden)
    #expect(count.stringValue.isEmpty && buttons.map(\.isEnabled) == [true, true, true])
    view.update(state: ["visible": true, "text": "needle", "matches": 0, "request_id": 7, "final_update": true])
    #expect(view.requestID == 7 && view.finalUpdate && view.matches == 0)
    #expect(spinner.isHidden)
    #expect(count.stringValue == "Not found" && count.textColor == colors.warning)
    #expect(buttons.map(\.isEnabled) == [false, false, true])
    view.field.stringValue = "need"
    view.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: view.field))
    #expect(count.stringValue.isEmpty && count.textColor == colors.secondary)
    #expect(buttons.map(\.isEnabled) == [true, true, true])
    view.update(state: ["visible": true, "text": "need", "matches": 0, "request_id": 7, "final_update": true])
    #expect(count.stringValue.isEmpty && buttons.map(\.isEnabled) == [true, true, true])
    view.update(state: ["visible": true, "text": "need", "matches": 2, "request_id": 6, "final_update": false])
    #expect(spinner.isHidden && count.stringValue.isEmpty)
    view.update(state: ["visible": true, "text": "need", "matches": 2, "request_id": 8, "final_update": false])
    #expect(spinner.isHidden && count.stringValue.isEmpty)
    view.update(state: ["visible": true, "text": "need", "matches": 12, "ordinal": 3, "request_id": 8, "final_update": true])
    #expect(spinner.isHidden)
    #expect(count.stringValue == "3 of 12" && count.textColor == colors.secondary)
    #expect(buttons.map(\.isEnabled) == [true, true, true])
    view.update(state: ["visible": true, "text": "need", "matches": 12, "ordinal": 3, "request_id": 8, "final_update": true])
    view.update(state: ["visible": true, "text": "need", "matches": 12, "ordinal": 4, "request_id": 8, "final_update": true])
    #expect(announcements == ["Not found", "3 of 12", "4 of 12"])
    view.update(state: ["visible": true, "text": "", "matches": 0, "request_id": 9, "final_update": true])
    #expect(count.stringValue.isEmpty && buttons.map(\.isEnabled) == [false, false, true])
}

@Test @MainActor
func reopenedFindAnnouncesOnlyFinalResultsAndUsesTheSelectedPosition() throws {
    let view = FindBarView()
    let count = try #require(view.subviews.compactMap { $0 as? NSTextField }
        .first { $0.identifier?.rawValue == "find-match-count" })
    var announcements: [String] = []
    view.postAccessibility = { _, _, info in announcements.append(info[.announcement] as? String ?? "") }
    @MainActor func update(_ request: Int, _ matches: Int, _ ordinal: Int, final: Bool = true, visible: Bool = true) {
        view.update(state: ["visible": visible, "text": "apple", "request_id": request,
                            "matches": matches, "ordinal": ordinal, "final_update": final])
    }
    update(1, 3, 2)
    update(-1, 0, 0, final: false, visible: false)
    update(-1, 0, 0, final: false)
    #expect(count.stringValue.isEmpty)
    update(2, 3, 0, final: false)
    #expect(count.stringValue.isEmpty)
    update(2, 3, 0)
    #expect(count.stringValue == "3 matches")
    update(2, 3, 0)
    update(3, 3, 1)
    #expect(count.stringValue == "1 of 3")
    update(4, 1, 0)
    update(5, 0, 0)
    #expect(announcements == ["2 of 3", "3 matches", "1 of 3", "1 match", "Not found"])
}

@Test @MainActor
func findSpinnerWaitsForAnUnfinishedRequest() throws {
    let view = FindBarView()
    let spinner = try #require(view.subviews.compactMap { $0 as? NSProgressIndicator }.first)
    var starts: [DispatchWorkItem] = []
    view.scheduleSpinnerStart = { delay, work in
        #expect(delay == 0.25)
        starts.append(work)
    }
    func update(_ request: Int, final: Bool = false, visible: Bool = true) {
        view.update(state: ["visible": visible, "text": "needle", "request_id": request, "final_update": final])
    }
    func takeStart() throws -> DispatchWorkItem {
        let work = starts.popLast()
        return try #require(work)
    }

    #expect(view.requestID == -1)
    update(-1)
    #expect(starts.isEmpty)
    update(0)
    let cleared = try takeStart()
    update(-1)
    #expect(cleared.isCancelled && view.requestID == -1)
    update(0)
    let zero = try takeStart()
    #expect(spinner.isHidden)
    zero.perform()
    #expect(!spinner.isHidden && view.requestID == 0)
    view.update(state: ["visible": true, "text": "needle"])
    #expect(view.requestID == -1 && spinner.isHidden && starts.isEmpty)

    update(7)
    #expect(spinner.isHidden)
    let fast = try takeStart()
    update(7, final: true)
    #expect(fast.isCancelled)
    fast.perform()
    #expect(spinner.isHidden)

    update(8)
    let first = try takeStart()
    update(8)
    #expect(!first.isCancelled)
    #expect(starts.isEmpty)
    first.perform()
    #expect(!spinner.isHidden)
    update(8, final: true)
    #expect(spinner.isHidden)

    update(9)
    let superseded = try takeStart()
    update(10)
    #expect(superseded.isCancelled)
    let pending = try takeStart()
    update(10, visible: false)
    #expect(pending.isCancelled)
    pending.perform()
    #expect(spinner.isHidden)
    #expect(starts.isEmpty)
}

@Test @MainActor
func findFocusFollowsTheFieldAndAppearance() {
    let frame = NSRect(x: 0, y: 0, width: 380, height: 40)
    let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
    let bar = FindBarView(frame: frame)
    window.contentView = bar
    for mode in [NSAppearance.Name.aqua, .darkAqua] {
        window.appearance = NSAppearance(named: mode)
        bar.update(state: ["visible": true, "focus": true])
        #expect(bar.hasFocus)
        #expect(bar.layer?.borderWidth == 2)
        #expect(bar.layer?.borderColor == PageOverlayColors(bar.effectiveAppearance).accent.cgColor)
        #expect(window.makeFirstResponder(nil))
        NotificationCenter.default.post(name: NSWindow.didUpdateNotification, object: window)
        #expect(bar.layer?.borderWidth == 1)
    }
}

@Test @MainActor
func findFieldPreservesMarkedTextDuringUpdates() throws {
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 500, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
    let view = FindBarView(frame: NSRect(x: 0, y: 0, width: 380, height: 40))
    window.contentView = view
    let field = try #require(view.subviews.compactMap { $0 as? NSTextField }.first)
    #expect(window.makeFirstResponder(field))
    let editor = try #require(field.currentEditor() as? NSTextView)
    editor.setMarkedText("こん", selectedRange: NSRange(location: 2, length: 0), replacementRange: NSRange(location: NSNotFound, length: 0))
    #expect(editor.hasMarkedText())
    view.update(state: ["visible": true, "text": "old result", "matches": 1])
    #expect(editor.hasMarkedText())
    #expect(field.stringValue != "old result")
    #expect(view.control(field, textView: editor, doCommandBy: #selector(NSResponder.cancelOperation(_:))) == false)
    let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
        timestamp: 0, windowNumber: 0, context: nil, characters: "\r", charactersIgnoringModifiers: "\r", isARepeat: false, keyCode: 36))
    #expect(!view.performKeyEquivalent(with: event))
}

@Test @MainActor
func findEditRejectsRequestZeroUntilTheTabOrProfileChanges() {
    let view = FindBarView()
    for (live, profile) in [("a", "one"), ("b", "one"), ("b", "two")] {
        let result: [String: Any] = ["live": live, "profile": profile, "visible": true, "text": "needle",
                                     "request_id": 0, "matches": 3, "final_update": true]
        view.update(state: result)
        #expect(view.finalUpdate && view.matches == 3)
        view.field.stringValue = "need"
        view.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: view.field))
        view.update(state: ["live": live, "profile": profile, "request_id": -1])
        view.update(state: result)
        #expect(!view.finalUpdate && view.matches == 0)
    }
}

@Test @MainActor
func findDefaultNotificationPreservesTextWithoutConsumingRequestZero() throws {
    let view = FindBarView()
    let spinner = try #require(view.subviews.compactMap { $0 as? NSProgressIndicator }.first)
    var start: DispatchWorkItem?
    view.scheduleSpinnerStart = { _, work in start = work }
    let idle: [String: Any] = ["visible": true, "text": "needle", "request_id": 0,
                               "matches": -1, "ordinal": -1, "final_update": false]
    view.update(state: idle)
    #expect(view.requestID == -1 && view.matches == 0 && view.ordinal == 0)
    #expect(start == nil)
    view.field.stringValue = "need"
    view.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification, object: view.field))
    view.update(state: ["visible": true, "request_id": 0, "matches": 0, "ordinal": -1, "final_update": false])
    #expect(view.requestID == 0)
    try #require(start).perform()
    #expect(!spinner.isHidden)
    view.update(state: ["visible": true, "request_id": 0, "matches": 3, "ordinal": -1, "final_update": false])
    #expect(view.requestID == 0 && view.matches == 3 && !spinner.isHidden)
    view.update(state: idle)
    #expect(view.field.stringValue == "needle" && view.requestID == -1 && spinner.isHidden)
}

@Test @MainActor
func findInNarrowPanesKeepsTheQueryAndResultVisible() throws {
    for width in [240.0, 260, 280, 300] {
        let page = NSRect(x: 0, y: 0, width: width, height: 400)
        let bar = FindBarView(frame: FindBarView.frame(in: page, flipped: true))
        let count = try #require(bar.subviews.compactMap { $0 as? NSTextField }
            .first { $0.identifier?.rawValue == "find-match-count" })
        for (matches, ordinal, result) in [(0, 0, "Not found"), (128, 12, "12 of 128"), (999, 123, "123 of 999")] {
            bar.update(state: ["visible": true, "text": "needle", "matches": matches, "ordinal": ordinal,
                               "request_id": matches + 1, "final_update": true])
            bar.layoutSubtreeIfNeeded()
            #expect(count.stringValue == result)
            #expect(count.frame.width >= count.intrinsicContentSize.width)
            #expect(bar.field.frame.width >= width - 175)
            #expect(bar.field.frame.maxX <= count.frame.minX)
            for button in bar.subviews.compactMap({ $0 as? NSButton }) {
                #expect(count.frame.maxX <= button.frame.minX)
                #expect(bar.bounds.contains(button.frame))
            }
        }
    }
}
