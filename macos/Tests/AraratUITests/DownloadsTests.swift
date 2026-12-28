import AppKit
import Testing
import AraratKit
@testable import AraratUI

private func download(_ id: String, start: Double = 0, running: Bool = false, received: Int64 = 0, total: Int64 = 0, actions: [String] = [], restored: Bool = false, state: Int? = nil, profile: String = "Default") -> [String: Any] {
    ["id": id, "profile": profile, "name": id, "url": "", "path": "", "paused": false, "state": state ?? (running ? 0 : 1), "running": running, "restored": restored,
     "start": start, "received": received, "total": total, "status": "", "actions": actions]
}

@Test @MainActor func restoredHistoryOnlyActivatesTheListWhenResumable() {
    let model = DownloadsModel()
    model.update([download("history", restored: true)])
    #expect(!model.hasSessionDownloads)
    model.update([download("interrupted", actions: ["resume"], restored: true, state: 3)])
    #expect(model.hasSessionDownloads)
}

@Test @MainActor func downloadsSortAndWeightOnlyRunningItems() {
    let model = DownloadsModel()
    #expect(model.progress == .none)
    model.update([download("old", start: 1, running: true, received: 20, total: 100),
                  download("new", start: 2, running: true, received: 150, total: 300),
                  download("done", start: 3, received: 1000, total: 1000)])
    #expect(model.items.map(\.id) == ["done", "new", "old"])
    #expect(model.progress == .fraction(0.425))
    model.update([download("unknown", running: true, total: 0)])
    #expect(model.progress == .indeterminate)
    model.update([download("done")])
    #expect(model.progress == .none)
}

@Test @MainActor func downloadActionsRequireAnAvailableCurrentItem() {
    let model = DownloadsModel()
    var received: [String] = []
    model.onAction = { action, id in received.append("\(id):\(action)"); return true }
    model.update([download("one", actions: ["show", "cancel"])])
    #expect(model.perform("cancel", id: "one"))
    #expect(!model.perform("keep", id: "one"))
    model.update([])
    #expect(!model.perform("show", id: "one"))
    #expect(received == ["one:cancel"])
}

@Test @MainActor func downloadRowButtonsSendTheirActionAndIdentifier() throws {
    let model = DownloadsModel()
    var received: [String] = []
    model.onAction = { action, id in received.append("\(id):\(action)"); return true }
    model.update([download("one", actions: ["show", "cancel"])])
    let popover = DownloadsPopover(model: model, anchor: NSView())
    let row = popover.row(try #require(model.items.first))
    func buttons(_ view: NSView) -> [NSButton] { (view as? NSButton).map { [$0] } ?? view.subviews.flatMap(buttons) }
    let cancel = try #require(buttons(row).first { $0.title == "Cancel" })
    cancel.performClick(nil)
    #expect(received == ["one:cancel"])
}

@Test @MainActor func riskyFileTypeOffersKeepOrDeleteInsteadOfReportingFailure() throws {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let model = DownloadsModel()
    sidebar.setDownloadsModel(model)
    var item = download("app.dmg", actions: ["show", "keep", "discard"], state: 0)
    item["danger"] = 1
    model.update([item])
    let row = DownloadRowView(item: try #require(model.items.first), model: model)
    #expect(row.status.stringValue == "Risky file type.\nKeep or Delete?")
    #expect(row.actionButtons.map(\.title) == ["Show in Finder", "Keep", "Delete"])
    #expect(sidebar.libraryButton.accessibilityValue() as? String == "Risky file type. Keep or Delete?")
    for (libraryPage, width, height) in [(false, DownloadsPopover.contentWidth, DownloadsPopover.rowHeight),
                                         (true, 240, DownloadsPageView.rowHeight)] {
        let shown = DownloadRowView(item: try #require(model.items.first), model: model, libraryPage: libraryPage)
        shown.frame = NSRect(x: 0, y: 0, width: width, height: height)
        shown.layoutSubtreeIfNeeded()
        let text = shown.status.attributedStringValue.size()
        #expect(text.width <= shown.status.bounds.width && text.height <= shown.status.bounds.height, "\(libraryPage) \(text) \(shown.status.bounds)")
        #expect(shown.statusFits)
    }
    item["danger"] = 2
    item["status"] = "Blocked: unsafe file"
    model.update([item])
    row.update(item: try #require(model.items.first))
    #expect(row.status.stringValue == "Blocked: unsafe file")
    #expect(row.actionButtons.last?.title == "Discard")
}

@Test @MainActor func libraryButtonOpensLibraryOnlyWhenTheListIsEmpty() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let model = DownloadsModel()
    sidebar.setDownloadsModel(model)
    model.update([download("item", running: true, received: 1, total: 2)])
    #expect(sidebar.libraryButton.progress == .fraction(0.5))
    sidebar.libraryButton.performClick(nil)
    #expect(!sidebar.libraryOpen)
    model.update([])
    #expect(sidebar.libraryButton.progress == .none)
    sidebar.libraryButton.performClick(nil)
    #expect(sidebar.libraryOpen)
}

@Test(.enabled(if: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion))
@MainActor func downloadFlightUsesTheObservedDuration() throws {
    _ = NSApplication.shared
    let frame = NSRect(x: 0, y: 0, width: 400, height: 300)
    let window = NSWindow(contentRect: frame, styleMask: [.borderless], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    let root = try #require(window.contentView)
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    root.addSubview(sidebar)
    sidebar.flyDownload(from: sidebar, name: "sample.pdf")
    let icon = root.subviews.first { $0.identifier?.rawValue == "download-flight" }
    let flight = try #require(icon?.layer?.animation(forKey: "flight"))
    #expect(flight.duration == 1.10)
}

@Test @MainActor func downloadHoverWaitsAndExitCancels() {
    let button = DownloadsButton(frame: NSRect(x: 0, y: 0, width: 32, height: 32))
    var tasks: [DispatchWorkItem] = []
    var opened = 0
    button.scheduleHover = { tasks.append($0) }
    button.onHover = { opened += 1 }
    let event = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
    button.mouseEntered(with: event)
    #expect(opened == 0)
    button.mouseExited(with: event)
    tasks[0].perform()
    #expect(opened == 0)
    button.mouseEntered(with: event)
    tasks[1].perform()
    #expect(opened == 1)
    var fired = false
    button.checkHover { fired = true }
    #expect(!fired)
    tasks[2].perform()
    #expect(fired && opened == 2)
}

@Test @MainActor func popoverKeepsRowsAndActionsDuringProgressUpdates() throws {
    let model = DownloadsModel()
    model.update([download("a", running: true, received: 1, total: 100, actions: ["cancel"])])
    let popover = DownloadsPopover(model: model, anchor: NSView())
    popover.refresh(limit: 10)
    let row = try #require(popover.rows["a"])
    let button = try #require(row.actionButtons.first)
    model.update([download("a", running: true, received: 2, total: 100, actions: ["cancel"])])
    popover.refresh(limit: 10)
    #expect(popover.rows["a"] === row)
    #expect(row.actionButtons.first === button)
    model.update([download("b", start: 2), download("a", running: true, received: 3, total: 100, actions: ["cancel"])])
    popover.refresh(limit: 10)
    #expect(popover.rows["a"] === row)
}

@Test @MainActor func indeterminateRingKeepsItsAnimationAcrossUpdatesAndLayout() throws {
    let button = DownloadsButton(frame: NSRect(x: 0, y: 0, width: 32, height: 32))
    button.reduceMotion = { false }
    button.progress = .indeterminate
    let initial = try #require(button.ring.animation(forKey: "spin")).beginTime
    button.progress = .indeterminate
    button.layout()
    #expect(button.ring.animation(forKey: "spin")?.beginTime == initial)
    #expect(button.accessibilityValue() as? String == "Downloading")
    button.progress = .fraction(0.42)
    #expect(button.ring.animation(forKey: "spin") == nil)
    #expect(button.accessibilityValue() as? String == "Downloading, 42 %")
}

@Test @MainActor func runningRingHasVisibleGeometryEvenAtLowProgress() {
    let button = DownloadsButton(frame: .zero)
    button.progress = .fraction(0.004)
    button.frame = NSRect(x: 0, y: 0, width: 32, height: 32)
    button.layout()
    #expect(!button.ring.isHidden && button.ring.opacity > 0)
    #expect(button.ring.bounds.width > 0 && button.ring.bounds.height > 0)
    #expect(button.ring.strokeEnd >= 0.12 && button.ring.path != nil)
    #expect(button.accessibilityValue() as? String == "Downloading, 0 %")
}

@Test @MainActor func downloadsPopoverPreparesThreeRowsWithoutShowingAWindow() throws {
    _ = NSApplication.shared
    #expect(DownloadsPopover.edge(flipped: true) == .minY)
    #expect(DownloadsPopover.edge(flipped: false) == .maxY)
    let screen = try #require(NSScreen.main)
    let window = NSWindow(contentRect: NSRect(x: screen.visibleFrame.minX + 40, y: screen.visibleFrame.minY, width: 400, height: 400), styleMask: [.titled], backing: .buffered, defer: false)
    let anchor = DownloadsButton(frame: NSRect(x: 9, y: 9, width: 32, height: 32))
    window.contentView?.addSubview(anchor)
    let model = DownloadsModel()
    model.update([download("a"), download("b"), download("c")])
    let popover = DownloadsPopover(model: model, anchor: anchor)
    popover.show(present: false)
    defer { popover.close() }
    #expect(popover.checkWindow == nil)
    #expect(popover.rows.count == 3)
    let metrics = popover.checkMetrics
    #expect(metrics["content_width"] as? CGFloat == 240)
    #expect(metrics["title_font"] as? CGFloat == 13)
    #expect((metrics["title_height"] as? CGFloat ?? 0) >= 13)
    #expect(metrics["rows_leading_and_status_fit"] as? Bool == true)
    #expect(metrics["header_layout"] as? Bool == true)
}

@Test @MainActor func downloadsPageAndPopoverKeepTheirOwnRowHeights() {
    _ = NSApplication.shared
    let page = DownloadsPageView(frame: .zero)
    #expect(page.table.rowHeight == 56)
    #expect(DownloadsPopover.rowHeight == 48)
}

@Test @MainActor func downloadsPageUsesAvailableWidthForStatus() throws {
    _ = NSApplication.shared
    let model = DownloadsModel()
    var item = download("a", actions: ["show", "cancel"])
    item["name"] = "sidebar-measurements.csv"
    item["status"] = "4.0/1,024 KB, 9 minutes left"
    model.update([item])
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    let window = NSWindow(contentRect: page.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = page
    defer { window.contentView = nil }
    page.setModel(model)
    page.layoutSubtreeIfNeeded()
    page.table.layoutSubtreeIfNeeded()
    let row = try #require(page.table.view(atColumn: 0, row: 0, makeIfNecessary: true) as? DownloadRowView)
    row.layoutSubtreeIfNeeded()
    func labels(_ view: NSView) -> [NSTextField] { (view as? NSTextField).map { [$0] } ?? view.subviews.flatMap(labels) }
    let status = try #require(labels(row).first { $0.stringValue == "4.0/1,024 KB, 9 minutes left" })
    let name = try #require(labels(row).first { $0.stringValue == "sidebar-measurements.csv" })
    let title = try #require(labels(page).first { $0.stringValue == "Downloads" })
    #expect(title.frame.minY >= SidebarMetrics.libraryContentTop)
    #expect(row.bounds.width > 300)
    #expect(status.bounds.width > 250)
    #expect(page.actionButtonsFit)
    #expect(row.actionButtons.allSatisfy { $0.image != nil && $0.accessibilityLabel()?.contains("a") == true })
    let clip = try #require(page.table.enclosingScrollView?.contentView)
    for width: CGFloat in [197, 164, 400] {
        window.setContentSize(NSSize(width: width, height: 400))
        page.layoutSubtreeIfNeeded()
        page.table.layoutSubtreeIfNeeded()
        row.layoutSubtreeIfNeeded()
        let visible = clip.bounds
        let rowFrame = clip.convert(row.bounds, from: row)
        let statusFrame = row.statusFrame(in: clip)
        #expect(abs((page.table.tableColumns.first?.width ?? 0) - visible.width) <= 1)
        #expect(rowFrame.maxX <= visible.maxX + 1)
        #expect(statusFrame.maxX <= visible.maxX + 1)
        #expect(page.actionButtonsFit)
        #expect(page.rowsLeadingAndStatusFit)
        #expect(row.statusTruncates)
        #expect(status.cell?.lineBreakMode == .byTruncatingMiddle)
        if width >= 197 { #expect(name.bounds.width >= name.intrinsicContentSize.width) }
    }
}

@Test @MainActor func libraryDownloadsIncludesRestoredAndFollowsProfileUpdates() throws {
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 640, height: 600))
    let model = DownloadsModel()
    library.setDownloadsModel(model)
    #expect(library.page == .archive)
    library.showDownloads()
    #expect(library.downloadsPage.emptyVisible)
    model.update([download("old", start: 1, restored: true), download("new", start: 2, actions: ["show"])])
    library.refreshDownloads()
    #expect(library.downloadsPage.entries.map(\.id) == ["new", "old"])
    #expect(!library.downloadsPage.emptyVisible)
    model.update([download("other-profile", start: 3, profile: "Profile 1")])
    library.refreshDownloads()
    #expect(library.downloadsPage.entries.map(\.id) == ["other-profile"])
    #expect(library.downloadsPage.entries.first?.profile == "Profile 1")
    model.update([])
    library.refreshDownloads()
    #expect(library.downloadsPage.entries.isEmpty && library.downloadsPage.emptyVisible)
}

@Test @MainActor func libraryAndPopoverUseTheSameRowActions() throws {
    let model = DownloadsModel()
    var called: [String] = []
    model.onAction = { action, id in called.append("\(id):\(action)"); return true }
    model.update([download("one", actions: ["show", "cancel"])])
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    page.setModel(model)
    page.layoutSubtreeIfNeeded()
    let row = try #require(page.tableView(page.table, viewFor: page.table.tableColumns.first, row: 0) as? DownloadRowView)
    try #require(row.actionButtons.first { $0.downloadAction == "cancel" }).performClick(nil)
    #expect(called == ["one:cancel"])
}

@Test @MainActor func downloadsPageArrowAndTabNavigateRows() throws {
    _ = NSApplication.shared
    let model = DownloadsModel()
    model.update([download("first", start: 2, actions: ["show", "cancel"]), download("second", start: 1, actions: ["open"])])
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    let window = NSWindow(contentRect: page.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = page
    defer { window.contentView = nil }
    page.setModel(model)
    page.layoutSubtreeIfNeeded()
    page.focusFirst()
    func key(_ code: UInt16, _ text: String = "") throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
        window.firstResponder?.keyDown(with: event)
    }
    #expect((window.firstResponder as? DownloadActionButton)?.downloadAction == "show")
    try key(48, "\t")
    #expect((window.firstResponder as? DownloadActionButton)?.downloadAction == "cancel")
    try key(125)
    #expect((window.firstResponder as? DownloadActionButton)?.downloadID == "second")
    try key(126)
    #expect((window.firstResponder as? DownloadActionButton)?.downloadID == "first")
}

@Test @MainActor func downloadRowClickTakesFocusAndBacktabVisitsHeaderControls() throws {
    _ = NSApplication.shared
    let model = DownloadsModel()
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    let window = NSWindow(contentRect: page.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = page
    defer { window.contentView = nil }
    page.setModel(model)
    #expect(page.search.nextKeyView === page.clear)
    #expect(page.clear.previousKeyView === page.search)
    #expect(page.clear.nextKeyView === page.table)
    let click = try #require(NSEvent.mouseEvent(with: .leftMouseDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1))
    let backtab = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.shift], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48))
    for clearable in [true, false] {
        model.update([download("first", actions: clearable ? ["remove"] : ["cancel"])])
        page.refresh()
        page.layoutSubtreeIfNeeded()
        page.focusFirst()
        let button = try #require(window.firstResponder as? DownloadActionButton)
        button.keyDown(with: backtab)
        #expect(clearable ? window.firstResponder === page.clear : window.firstResponder === page.search.currentEditor())
        let row = try #require(page.table.view(atColumn: 0, row: 0, makeIfNecessary: true) as? DownloadRowView)
        page.focusSearch()
        row.mouseDown(with: click)
        #expect(window.firstResponder === row)
        row.mouseUp(with: click)
        row.keyDown(with: backtab)
        #expect(clearable ? window.firstResponder === page.clear : window.firstResponder === page.search.currentEditor())
        window.makeFirstResponder(page.table)
        page.table.keyDown(with: backtab)
        #expect(clearable ? window.firstResponder === page.clear : window.firstResponder === page.search.currentEditor())
    }
}

@Test @MainActor func downloadsPageKeepsLongHistoryInAVirtualTable() {
    _ = NSApplication.shared
    let model = DownloadsModel()
    model.update((0..<2000).map { download("item-\($0)", start: Double($0), restored: true) })
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    let window = NSWindow(contentRect: page.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = page
    defer { window.contentView = nil }
    page.setModel(model)
    page.layoutSubtreeIfNeeded()
    page.table.layoutSubtreeIfNeeded()
    var visible = 0
    page.table.enumerateAvailableRowViews { _, _ in visible += 1 }
    #expect(page.table.numberOfRows == 2000)
    #expect(visible < 30)
}

@Test @MainActor func libraryEntryPointsSelectTheRequestedPage() throws {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let model = DownloadsModel()
    sidebar.setDownloadsModel(model)
    sidebar.setLibraryOpen(true)
    #expect(sidebar.libraryPage == "Archive")
    try #require(sidebar.downloadsPopover).library.performClick(nil)
    #expect(sidebar.libraryPage == "Downloads")
    sidebar.setLibraryOpen(false)
    sidebar.libraryButton.performClick(nil)
    #expect(sidebar.libraryOpen && sidebar.libraryPage == "Archive")
    try #require(sidebar.downloadsPopover).library.performClick(nil)
    sidebar.setLibraryOpen(false)
    sidebar.setLibraryOpen(true)
    #expect(sidebar.libraryPage == "Archive")
}

@Test @MainActor func removingFocusedDownloadKeepsTheNearestRow() throws {
    _ = NSApplication.shared
    let model = DownloadsModel()
    model.update([download("first", start: 3, actions: ["remove"]), download("middle", start: 2, actions: ["remove"]), download("last", start: 1, actions: ["remove"])])
    let page = DownloadsPageView(frame: NSRect(x: 0, y: 0, width: 400, height: 400))
    let window = NSWindow(contentRect: page.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.contentView = page
    defer { window.contentView = nil }
    page.setModel(model)
    page.layoutSubtreeIfNeeded()
    page.focusFirst()
    let down = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "", charactersIgnoringModifiers: "", isARepeat: false, keyCode: 125))
    window.firstResponder?.keyDown(with: down)
    #expect((window.firstResponder as? DownloadActionButton)?.downloadID == "middle")
    model.update([download("first", start: 3, actions: ["remove"]), download("last", start: 1, actions: ["remove"])])
    page.refresh()
    #expect((window.firstResponder as? DownloadActionButton)?.downloadID == "last")
    model.update([download("first", start: 3, actions: ["remove"])])
    page.refresh()
    #expect((window.firstResponder as? DownloadActionButton)?.downloadID == "first")
    model.update([])
    page.refresh()
    #expect((window.firstResponder as? NSView)?.accessibilityLabel() == "Exit Library")
}

@Test @MainActor func downloadsSearchNamesAndSourceURLsAndDistinguishNoMatches() {
    let model = DownloadsModel()
    var source = download("report.pdf")
    source["url"] = "https://example.org/Research"
    model.update([source, download("other")])
    #expect(model.filteredItems("REPORT").map(\.id) == ["report.pdf"])
    #expect(model.filteredItems("research").map(\.id) == ["report.pdf"])
    #expect(model.filteredItems("   ").count == 2)
    let page = DownloadsPageView(frame: .zero)
    page.setModel(model)
    page.search.stringValue = "absent"
    page.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    #expect(page.entries.isEmpty && page.emptyVisible)
    #expect(page.subviews.compactMap { $0 as? NSTextField }.contains { $0.stringValue == "No matching downloads" })
}

@Test @MainActor func clearDownloadsRemovesOnlyTerminalItemsFromTheCurrentModel() {
    let model = DownloadsModel()
    var paused = download("paused", actions: ["resume"], state: 0)
    paused["paused"] = true
    model.update([download("running", running: true), paused,
                  download("done", actions: ["remove"]), download("cancelled", actions: ["remove"], state: 2),
                  download("interrupted", actions: ["resume", "remove"], state: 3),
                  download("security-terminal", actions: ["discard", "remove"], state: 3),
                  download("scanning", actions: ["keep", "discard"], state: 0)])
    var removed: [String] = []
    model.onAction = { action, id in
        #expect(action == "remove")
        removed.append(id)
        return true
    }
    let page = DownloadsPageView(frame: .zero)
    page.setModel(model)
    page.clear.performClick(nil)
    #expect(Set(removed) == ["done", "cancelled", "interrupted", "security-terminal"])
    #expect(model.clearableItems().count == 4)
}

@Test @MainActor func clearShownRemovesOnlyRemovableSearchMatches() {
    let model = DownloadsModel()
    model.update([download("report-done", actions: ["remove"]),
                  download("report-running", running: true, actions: ["cancel"]),
                  download("hidden-done", actions: ["remove"])])
    var removed: [String] = []
    model.onAction = { action, id in
        #expect(action == "remove")
        removed.append(id)
        return true
    }
    let page = DownloadsPageView(frame: .zero)
    page.setModel(model)
    func search(_ query: String) {
        page.search.stringValue = query
        page.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    }
    for query in ["no match", "running"] {
        search(query)
        #expect(page.clear.title == "Clear Shown")
        #expect(!page.clear.isEnabled)
    }
    search(" REPORT ")
    #expect(page.clear.title == "Clear Shown")
    #expect(page.clear.accessibilityLabel() == "Clear Shown Downloads")
    #expect(page.clear.isEnabled)
    page.clear.performClick(nil)
    #expect(removed == ["report-done"])
    search("   ")
    #expect(page.clear.title == "Clear All")
    #expect(page.clear.isEnabled)
}

@Test @MainActor func privatePopoverClearAllUsesOnlyItsOwnList() throws {
    let regular = DownloadsModel()
    regular.update([download("regular", actions: ["remove"])])
    var regularActions = 0
    regular.onAction = { _, _ in regularActions += 1; return true }
    let model = DownloadsModel()
    model.update([download("private-done", actions: ["remove"], profile: "private"),
                  download("private-running", running: true, actions: ["cancel"], profile: "private")])
    var removed: [String] = []
    model.onAction = { [weak model] action, id in
        guard let model else { return false }
        #expect(action == "remove")
        removed.append(id)
        model.update(model.items.filter { $0.id != id }.map { download($0.id, running: $0.running, actions: $0.actions, profile: $0.profile) })
        return true
    }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.privateWindow = true
    sidebar.setDownloadsModel(model)
    let popover = try #require(sidebar.downloadsPopover)
    popover.refresh(limit: 10)
    #expect(popover.library.isHidden && !popover.clear.isHidden && popover.clear.isEnabled)
    popover.clear.performClick(nil)
    popover.refresh(limit: 10)
    #expect(removed == ["private-done"])
    #expect(model.items.map(\.id) == ["private-running"])
    #expect(regularActions == 0 && regular.items.map(\.id) == ["regular"])
    #expect(!popover.clear.isEnabled && !sidebar.libraryOpen)
}

@Test @MainActor func pausedDownloadsKeepAStationaryProgressRingAndResumeButton() throws {
    let model = DownloadsModel()
    var paused = download("paused", received: 25, total: 100, actions: ["resume", "cancel"], state: 0)
    paused["paused"] = true
    model.update([paused])
    #expect(model.progress == .paused(0.25))
    let button = DownloadsButton(frame: NSRect(x: 0, y: 0, width: 32, height: 32))
    button.progress = .indeterminate
    button.progress = model.progress
    #expect(button.ring.animation(forKey: "spin") == nil)
    #expect(!button.ring.isHidden && button.ring.strokeEnd == 0.25)
    #expect(button.accessibilityValue() as? String == "Paused, 25 %")
    let row = DownloadRowView(item: try #require(model.items.first), model: model)
    #expect(row.actionButtons.map(\.title) == ["Resume", "Cancel"])
    paused["paused"] = false; paused["running"] = true; paused["actions"] = ["pause", "cancel"]
    model.update([paused]); row.update(item: try #require(model.items.first))
    #expect(row.actionButtons.map(\.title) == ["Pause", "Cancel"])
}

/// A popover whose anchor sits in a window (so `show(present: false)` prepares its rows) but is
/// never ordered front.
@MainActor private func preparedPopover(_ model: DownloadsModel) throws -> (DownloadsPopover, NSWindow) {
    _ = NSApplication.shared
    let screen = try #require(NSScreen.main)
    let window = NSWindow(contentRect: NSRect(x: screen.visibleFrame.minX + 40, y: screen.visibleFrame.minY, width: 400, height: 400),
                          styleMask: [.titled], backing: .buffered, defer: false)
    let anchor = DownloadsButton(frame: NSRect(x: 9, y: 9, width: 32, height: 32))
    window.contentView?.addSubview(anchor)
    let popover = DownloadsPopover(model: model, anchor: anchor)
    popover.show(present: false)
    _ = popover.checkMetrics
    return (popover, window)
}

private func labels(_ view: NSView) -> [NSTextField] { (view as? NSTextField).map { [$0] } ?? view.subviews.flatMap(labels) }

@Test @MainActor func downloadRowActionsSitAtTheTrailingEdgeAtTheBarButtonSize() throws {
    let model = DownloadsModel()
    var item = download("a", actions: ["show", "open", "remove"])
    item["status"] = "1.0/2.0 MB, 9 minutes left"
    model.update([item])
    let (popover, window) = try preparedPopover(model)
    defer { popover.close(); window.contentView = nil }
    let row = try #require(popover.rows["a"])
    #expect(row.actionButtons.map(\.title) == ["Show in Finder", "Open", "Remove"])
    for (index, button) in row.actionButtons.enumerated() {
        #expect(abs(button.frame.width - DownloadRowMetrics.actionSize) < 0.01)
        #expect(abs(button.frame.height - DownloadRowMetrics.actionSize) < 0.01)
        #expect(button.isBordered == false)
        #expect(button.image != nil && button.toolTip == button.title)
        #expect(abs(button.frame.midY - row.bounds.midY) <= 0.5)
        #expect(button.frame.maxX <= row.bounds.maxX + 0.5)
        if index + 1 < row.actionButtons.count {
            #expect(abs(row.actionButtons[index + 1].frame.minX - button.frame.maxX - DownloadRowMetrics.gap) <= 0.5)
        }
    }
    let last = try #require(row.actionButtons.last)
    #expect(abs(last.frame.maxX - (row.bounds.maxX - DownloadRowMetrics.inset)) <= 0.5)
    let name = try #require(labels(row).first { $0.stringValue == "a" })
    #expect(abs(name.frame.minX - DownloadRowMetrics.textLeading) <= 0.5)
    #expect(name.frame.maxX <= last.frame.minX + 0.5)
    #expect(row.statusFits)
}

@Test @MainActor func downloadActionButtonFillsOnHover() throws {
    let button = DownloadActionButton(frame: NSRect(x: 0, y: 0, width: 28, height: 28))
    func fill() -> CGFloat { button.layer?.backgroundColor.flatMap { NSColor(cgColor: $0)?.alphaComponent } ?? -1 }
    #expect(button.fillAlpha == 0 && fill() == 0 && !button.isHovering)
    let entered = NSEvent.enterExitEvent(with: .mouseEntered, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
    let exited = NSEvent.enterExitEvent(with: .mouseExited, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: 0, context: nil, eventNumber: 0, trackingNumber: 0, userData: nil)!
    button.mouseEntered(with: entered)
    #expect(button.isHovering && button.fillAlpha == 0.08 && abs(fill() - 0.08) < 0.005)
    button.mouseExited(with: exited)
    #expect(!button.isHovering && button.fillAlpha == 0 && fill() == 0)
}

@Test @MainActor func popoverHeaderShowsTitleBeforeTheAvailableAction() throws {
    let model = DownloadsModel()
    model.update([download("a")])
    let (popover, window) = try preparedPopover(model)
    defer { popover.close(); window.contentView = nil }
    #expect(popover.title.stringValue == "Downloads")
    #expect(popover.library.title == "Open in Library")
    #expect(popover.checkMetrics["header_layout"] as? Bool == true)
    popover.showsLibrary = false
    #expect(popover.library.isHidden)
    #expect(!popover.clear.isHidden)
    #expect(popover.clear.title == "Clear All")
    #expect(popover.checkMetrics["header_layout"] as? Bool == true)
}

@Test @MainActor func popoverRowsShowTransferProgressAndCompletionDetails() throws {
    let model = DownloadsModel()
    var item = download("a", running: true, received: 31_000_000, total: 96_000_000, actions: ["pause", "cancel"])
    item["secondsRemaining"] = 20
    model.update([item])
    let (popover, window) = try preparedPopover(model)
    defer { popover.close(); window.contentView = nil }
    let row = try #require(popover.rows["a"])
    let received = ByteCountFormatter.string(fromByteCount: 31_000_000, countStyle: .file)
    let total = ByteCountFormatter.string(fromByteCount: 96_000_000, countStyle: .file)
    #expect(row.status.stringValue == "\(received) of \(total) · 20 s left")
    #expect(!row.progress.isHidden)
    row.layoutSubtreeIfNeeded()
    #expect(row.progress.frame.height == 3)
    #expect(row.progress.frame.minY > row.status.frame.maxY)
    let fill = try #require(row.progress.layer?.sublayers?.first)
    #expect(abs(fill.frame.width / row.progress.bounds.width - 31.0 / 96.0) < 0.001)

    item["total"] = Int64(0)
    item["secondsRemaining"] = -1
    row.update(item: try #require(DownloadEntry(item)))
    row.layoutSubtreeIfNeeded()
    #expect(row.status.stringValue == received)
    #expect(fill.frame.width == 0)

    item["total"] = Int64(96_000_000)
    item["paused"] = true
    item["running"] = false
    item["actions"] = ["resume", "cancel"]
    row.update(item: try #require(DownloadEntry(item)))
    #expect(!row.progress.isHidden)
    #expect(row.status.stringValue == "Paused · \(received) of \(total)")

    item["state"] = 1
    item["paused"] = false
    item["url"] = "https://docs.example.org/file"
    item["actions"] = ["show", "open", "remove"]
    row.update(item: try #require(DownloadEntry(item)))
    #expect(row.progress.isHidden)
    #expect(row.status.stringValue == "\(received) · docs.example.org")
    #expect(row.actionButtons.map(\.downloadAction) == ["show", "open", "remove"])

    item["status"] = "Blocked: unsafe file"
    item["actions"] = ["discard", "remove"]
    row.update(item: try #require(DownloadEntry(item)))
    #expect(row.status.stringValue == "Blocked: unsafe file")
}

@Test @MainActor func downloadActionButtonTracksHoverWhileThePopoverIsNotKey() throws {
    _ = NSApplication.shared
    let button = DownloadActionButton(frame: NSRect(x: 0, y: 0, width: 28, height: 28))
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 120, height: 56), styleMask: [.titled], backing: .buffered, defer: false)
    defer { window.contentView = nil }
    window.contentView?.addSubview(button)
    button.updateTrackingAreas()
    #expect(!window.isKeyWindow)
    #expect(button.trackingAreas.contains { $0.options.contains(.mouseEnteredAndExited) && $0.options.contains(.activeAlways) })
}

@Test @MainActor func libraryTooltipStaysDismissedWhileTheDownloadsPopoverIsOpen() throws {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.setDownloadsModel(DownloadsModel())
    let popover = try #require(sidebar.downloadsPopover)
    // The first target call moves the button's native toolTip into SidebarTooltip's map, as the
    // window attach does in the app.
    #expect(sidebar.tooltipTarget(for: sidebar.libraryButton) === sidebar.libraryButton)
    sidebar.tooltip.update(target: sidebar.libraryButton, point: NSPoint(x: 20, y: 20))
    #expect(sidebar.tooltip.idleTimer != nil && sidebar.tooltip.text == nil)
    popover.popoverDidShow(Notification(name: NSPopover.didShowNotification))
    #expect(popover.isOpen)
    #expect(sidebar.tooltip.idleTimer == nil && sidebar.tooltip.text == nil)
    #expect(sidebar.tooltipTarget(for: sidebar.libraryButton) == nil)
    popover.popoverDidClose(Notification(name: NSPopover.didCloseNotification))
    #expect(!popover.isOpen)
    #expect(sidebar.tooltipTarget(for: sidebar.libraryButton) === sidebar.libraryButton)
}

@Test @MainActor func downloadDragProviderWritesOnlyAnExistingCompletedFileURL() throws {
    let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + " download.txt")
    try Data("download".utf8).write(to: url)
    defer { try? FileManager.default.removeItem(at: url) }
    let model = DownloadsModel()
    var item = download("file", actions: ["open", "show", "remove"])
    item["path"] = url.path
    model.update([item])
    let row = DownloadRowView(item: try #require(model.items.first), model: model)
    let drag = try #require(row.draggingItem())
    let writer = try #require(drag.item as? NSPasteboardWriting)
    let pasteboard = NSPasteboard.withUniqueName()
    defer { pasteboard.releaseGlobally() }
    #expect(writer.writableTypes(for: pasteboard).contains(.fileURL))
    #expect(pasteboard.writeObjects([writer]))
    #expect(pasteboard.string(forType: .fileURL).flatMap(URL.init(string:)) == url)
    let value = try #require(writer.pasteboardPropertyList(forType: .fileURL) as? String)
    #expect(URL(string: value) == url)
    item["state"] = 0; model.update([item])
    #expect(row.draggingItem() == nil)
    item["state"] = 1; item["path"] = url.path + ".missing"; model.update([item])
    #expect(row.draggingItem() == nil)
}

@Test @MainActor func downloadsPopoverOpensOnItsContentViewNotOnAControl() throws {
    _ = NSApplication.shared
    let model = DownloadsModel()
    model.update([download("a")])
    let popover = DownloadsPopover(model: model, anchor: NSView())
    let content = try #require(popover.checkContentView)
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: DownloadsPopover.contentWidth, height: 88), styleMask: [.borderless], backing: .buffered, defer: false)
    window.contentView = content
    defer { window.contentView = nil }
    window.layoutIfNeeded()
    // The popover's initial first responder is its content, so it opens with no control focused
    // (Arc shows no focus ring on open). The header's button stays a first-responder candidate,
    // which is what the window's key loop offers once Full Keyboard Access is on.
    #expect(content.acceptsFirstResponder)
    #expect(window.initialFirstResponder === content)
    #expect(window.firstResponder === content)
    #expect(!(window.firstResponder is NSControl))
    #expect(popover.library.acceptsFirstResponder)
    // A reused popover window is reset the same way when it is shown again: focus the button
    // first, as a previous showing could have left it there.
    #expect(window.makeFirstResponder(popover.library))
    #expect(window.firstResponder === popover.library)
    popover.popoverDidShow(Notification(name: NSPopover.didShowNotification))
    #expect(popover.isOpen)
    #expect(window.initialFirstResponder === content)
    #expect(window.firstResponder === content)
}

@Test @MainActor func libraryMarksUnseenDownloadResultsUntilDownloadsOpens() {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let model = DownloadsModel()
    sidebar.setDownloadsModel(model)
    let button = sidebar.libraryButton
    model.update([download("history", restored: true), download("old", restored: true, state: 3)])
    #expect(button.ring.isHidden)
    model.update([download("file", running: true)])
    model.update([download("file")])
    #expect(!button.ring.isHidden && button.ring.strokeEnd == 1)
    #expect(button.accessibilityValue() as? String == "Download complete")
    sidebar.setLibraryOpen(true)
    #expect(!button.ring.isHidden)
    sidebar.setLibraryOpen(true, downloads: true)
    #expect(button.ring.isHidden)
    model.update([download("file"), download("second")])
    sidebar.setLibraryOpen(false)
    model.update([download("file"), download("second")])
    #expect(button.ring.isHidden)
    model.update([download("failed", state: 3)])
    #expect(button.accessibilityValue() as? String == "Download failed or blocked")
}

@Test @MainActor func downloadDotTracksProblemsProgressAndPopoverVisibility() throws {
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    let model = DownloadsModel()
    sidebar.setDownloadsModel(model)
    let button = sidebar.libraryButton
    let popover = try #require(sidebar.downloadsPopover)
    var scan = download("scan", actions: ["discard"], state: 0)
    scan["scanning"] = true
    model.update([scan, download("cancelled", state: 2)])
    #expect(button.resultDot.isHidden)
    let blocked = download("scan", actions: ["discard"], state: 0)
    let active = download("other", running: true, received: 1, total: 2)
    model.update([blocked, active, download("done")])
    #expect(!button.resultDot.isHidden && !button.ring.isHidden && button.ring.strokeEnd == 0.5)
    #expect(button.accessibilityValue() as? String == "Downloading, 50 %, Download failed or blocked")
    let red = button.resultDot.backgroundColor
    model.update([download("done")])
    #expect(!button.resultDot.isHidden && button.resultDot.backgroundColor == SpaceAccent.teal.cgColor)
    #expect(red != button.resultDot.backgroundColor)
    button.performClick(nil)
    #expect(!button.resultDot.isHidden)
    popover.popoverDidShow(Notification(name: NSPopover.didShowNotification))
    #expect(button.resultDot.isHidden && button.ring.isHidden)
    model.update([blocked])
    popover.popoverDidClose(Notification(name: NSPopover.didCloseNotification))
    model.update([blocked])
    #expect(button.resultDot.isHidden)
    model.update([download("scan")])
    #expect(!button.resultDot.isHidden && !button.ring.isHidden)
}

@Test @MainActor func downloadResultsTrackProfileSwitchesRetriesAndRestoredTransfers() {
    let model = DownloadsModel()
    let other = DownloadsModel()
    let failed = download("same", state: 3)
    model.update([failed])
    model.markResultsSeen()
    other.update([failed])
    #expect(other.resultMark == .problem)
    model.update([download("same", profile: "Work")])
    #expect(model.resultMark == .complete)
    model.update([])
    #expect(model.resultMark == nil)
    model.update([failed])
    #expect(model.resultMark == nil)
    model.update([download("same", running: true)])
    model.update([failed])
    #expect(model.resultMark == .problem)
    model.update([download("resume", actions: ["resume"], restored: true, state: 3)])
    #expect(model.resultMark == nil)
    model.update([download("resume", running: true, restored: true)])
    model.update([download("resume", restored: true)])
    #expect(model.resultMark == .complete)
}

@Test @MainActor func downloadListsAcknowledgeOnlyTheirProfileAcrossRegularAndPrivateWindows() throws {
    let regular = WorkspaceSession()
    let otr = WorkspaceSession()
    func window(_ session: WorkspaceSession, profile: String = "Default") -> SidebarView {
        let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
        sidebar.privateWindow = session === otr
        let model = DownloadsModel(session: session)
        sidebar.setDownloadsModel(model)
        model.update([download("same", profile: profile)])
        return sidebar
    }
    let first = window(regular)
    let second = window(regular)
    let work = window(regular, profile: "Work")
    let privateFirst = window(otr)
    let privateSecond = window(otr)
    #expect(!second.libraryButton.resultDot.isHidden)
    first.setLibraryOpen(true, downloads: true)
    #expect(second.libraryButton.resultDot.isHidden && second.libraryButton.ring.isHidden)
    #expect(window(regular).libraryButton.resultDot.isHidden)
    #expect(!work.libraryButton.resultDot.isHidden)
    #expect(!privateSecond.libraryButton.resultDot.isHidden)
    try #require(privateFirst.downloadsPopover).popoverDidShow(Notification(name: NSPopover.didShowNotification))
    #expect(privateSecond.libraryButton.resultDot.isHidden)
    #expect(window(otr).libraryButton.resultDot.isHidden)
    #expect(!window(WorkspaceSession()).libraryButton.resultDot.isHidden)
}
