import AppKit
import AraratKit
import Testing
@testable import AraratUI

@MainActor
private func archiveDescendants(_ view: NSView) -> [NSView] { view.subviews.flatMap { [$0] + archiveDescendants($0) } }

@MainActor
private func archiveCells(_ library: LibraryView) -> [ArchiveRowView] {
    library.layoutSubtreeIfNeeded()
    library.table.displayIfNeeded()
    let range = library.table.rows(in: library.table.visibleRect)
    if range.location != NSNotFound {
        for row in range.location..<(range.location + range.length) { _ = library.table.view(atColumn: 0, row: row, makeIfNecessary: true) }
    }
    return (0..<library.table.numberOfRows).compactMap { library.table.view(atColumn: 0, row: $0, makeIfNecessary: false) as? ArchiveRowView }
}

@MainActor
private func focusedArchiveRow(_ window: NSWindow) -> ArchiveRowView? {
    var view = window.firstResponder as? NSView
    while let current = view { if let row = current as? ArchiveRowView { return row }; view = current.superview }
    return nil
}

@Test @MainActor
func archiveSearchFieldHasTheMeasuredHeight() throws {
    _ = NSApplication.shared
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    library.update(archive: [])
    library.layoutSubtreeIfNeeded()
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    #expect(search.frame.height == 36)
}

private func archiveDate(_ value: String) -> Date { ISO8601DateFormatter().date(from: value)! }

private func archiveEntry(_ id: String, _ title: String, _ url: String, _ time: String) -> ArchiveEntry {
    ArchiveEntry(id: id, title: title, url: url, lifecycleChangedAt: UInt64(archiveDate(time).timeIntervalSince1970 * 1000), tabCount: 1)
}

@Test @MainActor
func archiveBreaksEqualTimesByUTF8Bytes() {
    _ = NSApplication.shared
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    let ids = ["z", "e\u{301}"]
    library.update(archive: ids.map { archiveEntry($0, "Title", "https://example.test", "2026-11-02T00:01:00+09:00") })
    #expect(library.filteredEntries.map(\.id) == ["e\u{301}", "z"])
}

@Test @MainActor
func archiveFiltersTitleAndURLAndGroupsByTheInjectedLocalCalendarAcrossMidnight() throws {
    _ = NSApplication.shared
    var calendar = Calendar(identifier: .gregorian)
    calendar.timeZone = TimeZone(identifier: "Asia/Tokyo")!
    calendar.locale = Locale(identifier: "en_US_POSIX")
    var now = archiveDate("2026-11-02T00:05:00+09:00")
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720), now: { now }, calendar: calendar)
    let items = [
        archiveEntry("c", "Sketch", "https://canvas.example.net/drafts", "2026-10-31T12:00:00+09:00"),
        archiveEntry("b", "Meeting", "https://chat.example.com/REPORTS", "2026-11-01T23:59:00+09:00"),
        archiveEntry("a", "Quarterly Report", "https://docs.example.com/notes", "2026-11-02T00:01:00+09:00"),
        archiveEntry("d", "Budget", "https://finance.example.com/Q4", "2026-11-02T00:02:00+09:00"),
    ]
    library.update(archive: items)
    library.layoutSubtreeIfNeeded()
    let headings = { _ = archiveCells(library); return archiveDescendants(library).compactMap { $0 as? NSTextField }.filter { $0.identifier?.rawValue == "archive-day-heading" && !$0.isHiddenOrHasHiddenAncestor }.sorted { library.table.row(for: $0) < library.table.row(for: $1) }.map(\.stringValue) }
    #expect(headings() == ["Today", "Yesterday", "Oct 31, 2026"])
    let rows = archiveCells(library)
    #expect(rows.map { $0.entry.id } == ["d", "a", "b", "c"])
    #expect(rows.allSatisfy { $0.frame.height == 56 })
    #expect(abs(library.convert(rows[1].bounds, from: rows[1]).minY - library.convert(rows[0].bounds, from: rows[0]).minY - 56) < 0.1)
    #expect(archiveDescendants(rows[1]).compactMap { $0 as? NSTextField }.map(\.stringValue).contains("docs.example.com/notes"))
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    search.stringValue = "rEpOrT"
    library.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    #expect(library.filteredEntries.map(\.id) == ["a", "b"])
    library.setSearchQuery("CHAT.EXAMPLE")
    #expect(library.filteredEntries.map(\.id) == ["b"])
    library.setSearchQuery("QUARTERLY")
    #expect(library.filteredEntries.map(\.id) == ["a"])
    library.setSearchQuery("missing")
    #expect(library.filteredEntries.isEmpty)
    library.setSearchQuery("")
    now = archiveDate("2026-11-03T00:05:00+09:00")
    library.update(archive: items)
    #expect(headings() == ["Yesterday", "Nov 1, 2026", "Oct 31, 2026"])
    #expect(library.tableView(library.table, isGroupRow: 0))
    #expect(!library.tableView(library.table, shouldSelectRow: 0))
    now = archiveDate("2026-11-04T00:05:00+09:00")
    NotificationCenter.default.post(name: .NSCalendarDayChanged, object: nil)
    #expect(headings() == ["Nov 2, 2026", "Nov 1, 2026", "Oct 31, 2026"])
}

@Test @MainActor
func archiveRowPointerFocusAndActionButtonsUseTheSameCallbacks() throws {
    _ = NSApplication.shared
    let entry = archiveEntry("a", "Quarterly Report", "https://docs.example.com/notes", "2026-11-02T00:01:00+09:00")
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    library.update(archive: [entry])
    let window = NSWindow(contentRect: library.bounds, styleMask: [], backing: .buffered, defer: false)
    window.contentView = library
    defer { window.contentView = nil }
    library.layoutSubtreeIfNeeded()
    let row = try #require(archiveDescendants(library).compactMap { $0 as? ArchiveRowView }.first)
    let buttons = archiveDescendants(row).compactMap { $0 as? NSButton }
    let delete = try #require(buttons.first { $0.accessibilityLabel()?.hasPrefix("Delete archived tab") == true })
    let restore = try #require(buttons.first { $0.accessibilityLabel()?.hasPrefix("Restore ") == true })
    row.pointerLocation = { nil }
    row.refreshHover()
    #expect(buttons.allSatisfy { $0.alphaValue == 0 && $0.canBecomeKeyView })
    let actionPoint = delete.convert(NSPoint(x: delete.bounds.midX, y: delete.bounds.midY), to: row.superview)
    #expect(row.hitTest(actionPoint) === row)
    let pointer = row.convert(NSPoint(x: 10, y: 10), to: nil)
    row.pointerLocation = { pointer }
    row.refreshHover()
    #expect(row.hovered && buttons.allSatisfy { $0.alphaValue == 1 })
    #expect(row.hitTest(actionPoint) === delete)
    let original = row.frame.origin
    row.setFrameOrigin(NSPoint(x: original.x + 700, y: original.y))
    #expect(!row.hovered && buttons.allSatisfy { $0.alphaValue == 0 })
    row.setFrameOrigin(original)
    row.pointerLocation = { nil }
    row.refreshHover()
    #expect(window.makeFirstResponder(row))
    #expect(buttons.allSatisfy { $0.alphaValue == 1 })
    #expect(row.nextValidKeyView === delete)
    #expect(window.makeFirstResponder(delete))
    #expect(buttons.allSatisfy { $0.alphaValue == 1 })
    #expect(window.makeFirstResponder(restore))
    #expect(buttons.allSatisfy { $0.alphaValue == 1 })
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    #expect(window.makeFirstResponder(search))
    #expect(buttons.allSatisfy { $0.alphaValue == 0 })
    var deleted: [String] = [], restored: [String] = []
    library.onDelete = { deleted.append($0) }
    library.onRestore = { restored.append($0) }
    delete.performClick(nil)
    restore.performClick(nil)
    #expect(deleted == ["a"] && restored == ["a"])
    #expect(row.accessibilityPerformPress())
    #expect(restored == ["a", "a"])
    #expect(!window.isVisible)
}

@Test @MainActor
func archiveBackArrowClosesTheLibrary() throws {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.frame = NSRect(x: 0, y: 0, width: 417, height: 720)
    sidebar.setLibraryOpen(true)
    sidebar.layoutSubtreeIfNeeded()
    let back = try #require(archiveDescendants(sidebar).compactMap { $0 as? NSButton }.first { $0.accessibilityLabel() == "Exit Library" })
    #expect(back.toolTip == nil)
    var now = 0.0
    sidebar.tooltip.clock = { now }
    sidebar.tooltip.update(target: back, point: .zero)
    now = 1.6
    sidebar.tooltip.update(target: back, point: .zero)
    #expect(sidebar.tooltip.text == "Exit Library")
    back.performClick(nil)
    #expect(!sidebar.libraryOpen)
}

private func virtualArchiveEntries(_ count: Int) -> [ArchiveEntry] {
    (0..<count).map { ArchiveEntry(id: "archive-\($0)", title: "Entry \($0)", url: "https://example.com/\($0)", lifecycleChangedAt: UInt64(1_790_000_000_000 - ($0 / 40) * 86_400_000), tabCount: 1) }
}

@Test @MainActor
func archiveVirtualListBudgetsAndDeferredUpdates() throws {
    _ = NSApplication.shared
    for count in [50, 200, 500, 2000] {
        let ordinary = (0..<17).map { Row(folderHasTabs: false, parentId: "", siblingIndex: 0, collapsed: false, id: "tab-\($0)", title: "Tab \($0)", url: "https://tabs.example/\($0)", depth: 0, kind: .tab, unloaded: false, lastSelectedAt: nil) }
        let spaces = [SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "work", title: "Work", icon: nil, look: nil, favorites: [], pinned: Array(ordinary.prefix(8)), today: []), SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Default", profile: .`default`, id: "home", title: "Home", icon: nil, look: nil, favorites: [], pinned: Array(ordinary.suffix(9)), today: [])]
        var snapshot = WorkspaceSnapshot(archive: virtualArchiveEntries(count), shownSpaceId: "work", selectedId: "tab-0", spaces: spaces)
        let sidebar = SidebarView(snapshot: snapshot)
        sidebar.frame = NSRect(x: 0, y: 0, width: 417, height: 720)
        let window = NSWindow(contentRect: sidebar.bounds, styleMask: [], backing: .buffered, defer: false)
        window.contentView = sidebar
        defer { window.contentView = nil }
        sidebar.layoutSubtreeIfNeeded()
        func render(_ action: () -> Void) {
            action(); sidebar.layoutSubtreeIfNeeded(); sidebar.displayIfNeeded()
            if sidebar.libraryOpen, let library = archiveDescendants(sidebar).compactMap({ $0 as? LibraryView }).first { _ = archiveCells(library) }
        }
        render { sidebar.setLibraryOpen(true) }
        let library = try #require(archiveDescendants(sidebar).compactMap { $0 as? LibraryView }.first)
        #expect(archiveCells(library).count < 40 && library.rowCreationCount < 40)
        render { sidebar.setLibraryOpen(false) }
        let revision = library.listRevision, creations = library.rowCreationCount, headings = library.headingCreationCount
        render { snapshot.selectedId = "tab-1"; sidebar.applySelection(snapshot: snapshot) }
        #expect(library.listRevision == revision && library.rowCreationCount == creations && library.headingCreationCount == headings)
        snapshot.archive.append(ArchiveEntry(id: "deferred", title: "Deferred", url: "https://deferred.example", lifecycleChangedAt: 1_800_000_000_000, tabCount: 1))
        sidebar.applySelection(snapshot: snapshot)
        #expect(library.listRevision == revision && library.rowCreationCount == creations && library.headingCreationCount == headings)
        render { sidebar.setLibraryOpen(true) }
        #expect(library.filteredEntries.count == count + 1 && library.filteredEntries.first?.id == "deferred")
        let reopenedRevision = library.listRevision
        #expect(reopenedRevision == revision + 1)
        let reopenedCreations = library.rowCreationCount, reopenedHeadings = library.headingCreationCount
        render { sidebar.frame.size.width += 8 }
        #expect(library.listRevision == reopenedRevision && library.rowCreationCount == reopenedCreations && library.headingCreationCount == reopenedHeadings)
        var keystrokeMax = 0.0
        var createdPerKey: [Int] = []
        for query in ["E", "En", "Ent", "Entry", "Entry 1", "Entry", "site", "no-match", ""] {
            let before = library.rowCreationCount
            render {
                let start = Date.timeIntervalSinceReferenceDate
                _ = sidebar.searchArchive(query)
                keystrokeMax = max(keystrokeMax, (Date.timeIntervalSinceReferenceDate - start) * 1000)
            }
            createdPerKey.append(library.rowCreationCount - before)
        }
        #expect(createdPerKey.allSatisfy { $0 <= 2 })
        // Why not rely only on counters: filtering, sorting and diffing create no rows; this loose bound catches only order-of-magnitude slowdowns.
        if count == 2000 { #expect(keystrokeMax < 150) }
        render {
            library.table.enclosingScrollView?.contentView.scroll(to: NSPoint(x: 0, y: 560))
            library.table.enclosingScrollView?.reflectScrolledClipView(library.table.enclosingScrollView!.contentView)
        }
        #expect(archiveCells(library).count < 40 && library.rowCreationCount < 150)
    }
}

@Test @MainActor
func archiveArrowsSkipHeadingsAndNavigateActionsAndEscapeClearsBeforeExit() throws {
    _ = NSApplication.shared
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    let items = [
        archiveEntry("a", "Alpha", "https://alpha.example", "2026-11-02T12:00:00Z"),
        archiveEntry("b", "Beta", "https://beta.example", "2026-11-01T12:00:00Z"),
        archiveEntry("c", "Gamma", "https://gamma.example", "2026-10-31T12:00:00Z"),
    ]
    library.isHidden = true
    library.update(archive: items)
    #expect(library.rowCreationCount == 0 && library.headingCreationCount == 0 && library.listRevision == 0)
    library.isHidden = false
    let window = NSWindow(contentRect: library.bounds, styleMask: [], backing: .buffered, defer: false)
    window.contentView = library
    defer { window.contentView = nil }
    library.layoutSubtreeIfNeeded()
    let rows = archiveCells(library)
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    func key(_ code: UInt16, _ characters: String = "") throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: characters, charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code))
        window.firstResponder?.keyDown(with: event)
    }
    #expect(window.makeFirstResponder(rows[0]))
    try key(125)
    #expect(window.firstResponder === rows[1])
    try key(126)
    #expect(window.firstResponder === rows[0])
    try key(126)
    #expect(window.firstResponder === rows[0])
    let buttons = archiveDescendants(rows[0]).compactMap { $0 as? NSButton }
    try key(124)
    #expect(window.firstResponder === buttons[0])
    try key(124)
    #expect(window.firstResponder === buttons[1])
    try key(123)
    #expect(window.firstResponder === buttons[0])
    try key(123)
    #expect(window.firstResponder === rows[0])
    var restored: [String] = [], deleted: [String] = []
    library.onRestore = { restored.append($0) }
    library.onDelete = { deleted.append($0) }
    try key(36, "\r")
    try key(124)
    try key(49, " ")
    try key(124)
    try key(36, "\r")
    #expect(restored == ["a", "a"] && deleted == ["a"])
    try key(125)
    #expect(window.firstResponder === rows[1])
    library.setSearchQuery("Gamma")
    #expect(focusedArchiveRow(window)?.entry.id == "c")
    try key(125)
    #expect(focusedArchiveRow(window)?.entry.id == "c")
    var exits = 0
    library.onExit = { exits += 1 }
    #expect(library.control(search, textView: NSTextView(), doCommandBy: #selector(NSResponder.cancelOperation(_:))))
    #expect(search.stringValue.isEmpty && exits == 0 && library.filteredEntries.count == 3)
    #expect(library.control(search, textView: NSTextView(), doCommandBy: #selector(NSResponder.cancelOperation(_:))))
    #expect(exits == 1)
    var renamed = items[0]
    renamed.title = "Renamed"
    renamed.url = "https://changed.example/path"
    library.update(archive: [renamed, items[2]])
    let surviving = archiveCells(library)
    #expect(surviving.map { $0.entry.id } == ["a", "c"])
    #expect(surviving[0].entry == renamed)
    #expect(surviving[0].accessibilityLabel() == "Renamed, changed.example/path")
    var moved = items[2]
    moved.lifecycleChangedAt = renamed.lifecycleChangedAt + 1000
    library.update(archive: [renamed, moved])
    #expect(archiveCells(library).map { $0.entry.id } == ["c", "a"])
    #expect(surviving.allSatisfy { $0.subviews.allSatisfy { !$0.translatesAutoresizingMaskIntoConstraints } })
    library.update(archive: [])
    #expect((window.firstResponder as? NSButton)?.accessibilityLabel() == "Exit Library")
    #expect(archiveDescendants(library).compactMap { $0 as? NSTextField }.contains { !$0.isHiddenOrHasHiddenAncestor && $0.stringValue == "No archived tabs" })
    #expect(!window.isVisible)
}

@Test @MainActor
func archiveTwoThousandEntriesKeepOnlyVisibleViews() throws {
    _ = NSApplication.shared
    let items = (0..<2000).map { ArchiveEntry(id: "archive-\($0)", title: "Entry \($0)", url: "https://example.com/\($0)", lifecycleChangedAt: UInt64(1_790_000_000_000 - ($0 / 40) * 86_400_000), tabCount: 1) }
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: items, shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.frame = NSRect(x: 0, y: 0, width: 417, height: 720)
    let window = NSWindow(contentRect: sidebar.bounds, styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.layoutSubtreeIfNeeded()
    sidebar.setLibraryOpen(true)
    sidebar.layoutSubtreeIfNeeded()
    let library = try #require(archiveDescendants(sidebar).compactMap { $0 as? LibraryView }.first)
    let cells = archiveDescendants(library).compactMap { $0 as? ArchiveRowView }
    #expect(cells.count < 40)
    #expect(library.rowCreationCount < 40)
}

@Test @MainActor
func archiveFocusAndKeyboardSurviveOffscreenCellReuseAndCloseClearsSearch() throws {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: virtualArchiveEntries(2000), shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.frame = NSRect(x: 0, y: 0, width: 417, height: 720)
    let window = NSWindow(contentRect: sidebar.bounds, styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.setLibraryOpen(true)
    sidebar.layoutSubtreeIfNeeded()
    let library = try #require(archiveDescendants(sidebar).compactMap { $0 as? LibraryView }.first)
    let first = try #require(archiveCells(library).first)
    let originalID = first.entry.id
    #expect(window.makeFirstResponder(first.focusTarget(1)))
    let initial = Set(archiveCells(library).map(ObjectIdentifier.init))
    let clip = try #require(library.table.enclosingScrollView?.contentView)
    for y: CGFloat in [20000, 40000, 60000, 80000] {
        clip.scroll(to: NSPoint(x: 0, y: y))
        library.table.enclosingScrollView?.reflectScrolledClipView(clip)
        library.table.layoutSubtreeIfNeeded()
        _ = archiveCells(library)
    }
    #expect(window.firstResponder === library.table || focusedArchiveRow(window)?.entry.id == originalID)
    #expect(library.rowCreationCount < 45)
    #expect(archiveCells(library).count < 25)
    let later = Set(archiveCells(library).map(ObjectIdentifier.init))
    #expect(!later.isDisjoint(with: initial))
    clip.scroll(to: .zero)
    library.table.enclosingScrollView?.reflectScrolledClipView(clip)
    library.table.layoutSubtreeIfNeeded()
    _ = archiveCells(library)
    #expect(focusedArchiveRow(window)?.entry.id == originalID)
    #expect(window.firstResponder === focusedArchiveRow(window)?.focusTarget(1))
    func key(_ code: UInt16, _ text: String = "", shift: Bool = false) throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: shift ? .shift : [], timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: text, charactersIgnoringModifiers: text, isARepeat: false, keyCode: code))
        window.firstResponder?.keyDown(with: event)
    }
    var deleted: [String] = [], restored: [String] = []
    library.onDelete = { deleted.append($0) }; library.onRestore = { restored.append($0) }
    try key(49, " ")
    #expect(deleted == [originalID])
    try key(125)
    #expect(focusedArchiveRow(window)?.entry.id == "archive-1")
    try key(48, "\t")
    #expect(window.firstResponder === focusedArchiveRow(window)?.focusTarget(1))
    try key(48, "\t")
    try key(48, "\t")
    #expect(focusedArchiveRow(window)?.entry.id == library.filteredEntries[2].id)
    try key(48, "\t", shift: true)
    #expect(focusedArchiveRow(window)?.entry.id == "archive-1")
    #expect(window.firstResponder === focusedArchiveRow(window)?.focusTarget(2))
    try key(36, "\r")
    #expect(restored == ["archive-1"])
    if let row = focusedArchiveRow(window) {
        let next = row.focusTarget(2).nextValidKeyView
        #expect((next as? ArchiveRowView)?.entry.id == library.filteredEntries[2].id)
        window.selectNextKeyView(row.focusTarget(2))
        #expect(focusedArchiveRow(window)?.entry.id == library.filteredEntries[2].id)
        window.selectPreviousKeyView(window.firstResponder as? NSView)
        #expect(focusedArchiveRow(window)?.entry.id == "archive-1")
        #expect(window.firstResponder === focusedArchiveRow(window)?.focusTarget(2))
    }
    _ = sidebar.searchArchive("Entry 123")
    #expect(library.filteredEntries.count < 20)
    sidebar.setLibraryOpen(false)
    sidebar.setLibraryOpen(true)
    sidebar.layoutSubtreeIfNeeded()
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    #expect(search.stringValue.isEmpty && library.filteredEntries.count == 2000)
    #expect(!window.isVisible)
}

@Test @MainActor
func archiveKeyViewQueriesDoNotScrollButFocusDoes() throws {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: WorkspaceSnapshot(archive: virtualArchiveEntries(200), shownSpaceId: nil, selectedId: nil, spaces: []))
    sidebar.frame = NSRect(x: 0, y: 0, width: 417, height: 720)
    let window = NSWindow(contentRect: sidebar.bounds, styleMask: [], backing: .buffered, defer: false)
    window.contentView = sidebar
    defer { window.contentView = nil }
    sidebar.setLibraryOpen(true)
    sidebar.layoutSubtreeIfNeeded()
    let library = try #require(archiveDescendants(sidebar).compactMap { $0 as? LibraryView }.first)
    let search = try #require(archiveDescendants(library).compactMap { $0 as? NSSearchField }.first)
    let back = try #require(archiveDescendants(library).compactMap { $0 as? NSButton }.first { $0.accessibilityLabel() == "Exit Library" })
    let clip = try #require(library.table.enclosingScrollView?.contentView)
    clip.scroll(to: NSPoint(x: 0, y: 5000))
    library.table.enclosingScrollView?.reflectScrolledClipView(clip)
    _ = archiveCells(library)
    let position = clip.bounds.origin
    let responder = window.firstResponder
    let first = search.nextValidKeyView
    #expect(clip.bounds.origin == position && window.firstResponder === responder)
    let last = back.previousValidKeyView
    #expect(clip.bounds.origin == position && window.firstResponder === responder)
    #expect((first as? ArchiveRowView)?.entry.id == library.filteredEntries.first?.id)
    #expect(last === library.clearArchiveButton)
    #expect(library.clearArchiveButton.previousValidKeyView?.accessibilityLabel() == "Restore \(library.filteredEntries.last!.title)")
    #expect(library.control(search, textView: NSTextView(), doCommandBy: #selector(NSResponder.insertTab(_:))))
    #expect(focusedArchiveRow(window)?.entry.id == library.filteredEntries.first?.id)
    #expect(clip.bounds.minY < position.y)
    let tab = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .shift, timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48))
    back.keyDown(with: tab)
    #expect(window.firstResponder === library.clearArchiveButton)
    library.clearArchiveButton.keyDown(with: tab)
    #expect(focusedArchiveRow(window)?.entry.id == library.filteredEntries.last?.id)
    #expect(clip.bounds.minY > position.y)
    #expect(window.firstResponder === focusedArchiveRow(window)?.focusTarget(2))
    #expect(!window.isVisible)
}

@Test @MainActor
func reusedArchiveRowHelpFollowsTheDisplayedTab() {
    _ = NSApplication.shared
    let first = archiveEntry("a", "Fold2", "https://example.test/Fold2", "2026-11-02T00:01:00+09:00")
    let next = archiveEntry("b", "Page Fay1", "https://example.test/Fay1", "2026-11-02T00:02:00+09:00")
    let row = ArchiveRowView(entry: first, restore: { _ in }, delete: { _ in })
    let tooltip = SidebarTooltip()
    tooltip.capture(in: row)
    #expect(row.accessibilityHelp() == first.url)
    row.update(entry: next)
    _ = tooltip.target(at: row)
    #expect(row.accessibilityHelp() == next.url)
}

@Test @MainActor
func archiveRowAnnouncesProfileSelectionAndDispatchesTheSameRestoreID() throws {
    _ = NSApplication.shared
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    var entry = archiveEntry("a", "Quarterly Report", "https://docs.example.com/notes", "2026-11-02T00:01:00+09:00")
    entry.restoreProfiles = [WorkspaceProfile(directory: "Profile 1", name: "Work")]
    var restored: String?
    library.onRestore = { restored = $0 }
    library.update(archive: [entry])
    let row = try #require(archiveCells(library).first)
    #expect(row.focusTarget(2).accessibilityLabel() == "Choose a profile to restore Quarterly Report")
    #expect(row.accessibilityPerformPress())
    #expect(restored == entry.id)
}

@Test @MainActor
func clearArchiveConfirmationStartsAtTheFirstUnclippedLabel() throws {
    for count in [1, 3000] {
        let labels = (0..<count).map { "First letter \($0)" }
        let scroll = clearArchiveList(labels)
        scroll.layoutSubtreeIfNeeded()
        let list = try #require(scroll.documentView as? NSTextView)
        #expect(list.accessibilityLabel() == "Items to clear from Archive")
        let manager = try #require(list.layoutManager)
        let container = try #require(list.textContainer)
        manager.ensureLayout(for: container)
        let first = manager.boundingRect(forGlyphRange: NSRange(location: 0, length: 1), in: container)
            .offsetBy(dx: list.textContainerOrigin.x, dy: list.textContainerOrigin.y)
        let visible = scroll.documentVisibleRect
        #expect(first.minX >= visible.minX + 8)
        #expect(visible.contains(first))
        #expect(list.string == labels.joined(separator: "\n"))
        #expect(list.frame.width <= scroll.contentSize.width)
        #expect(list.selectedRange().location == 0)
        if count > 1 {
            #expect(list.frame.height > visible.height)
            let last = manager.boundingRect(forGlyphRange: NSRange(location: manager.numberOfGlyphs - 1, length: 1), in: container)
            #expect(last.maxY + list.textContainerOrigin.y <= list.frame.height)
        }
    }
}

@Test @MainActor
func clearArchiveSheetOpensOnTheFirstArchiveRow() throws {
    let app = NSApplication.shared
    let previousAppearance = app.appearance
    defer { app.appearance = previousAppearance }
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("workspace.sqlite").path)
    _ = try store.createSpace(windowId: "w", name: "Work", spaceId: "work")
    let ids = try (0..<64).map { index in
        try #require(store.createTab(windowId: "w", url: "https://example.test/\(index)").selectedId)
    }
    for id in ids.sorted() { _ = try store.archiveItem(windowId: "w", id: id) }
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 417, height: 720))
    library.update(archive: store.snapshot(windowId: "w").archive)
    let first = try #require(library.filteredEntries.first)
    let items = try store.replicaClearArchivePreview(windowId: "w")
    let window = NSWindow(contentRect: library.bounds, styleMask: [.titled], backing: .buffered, defer: false)
    window.alphaValue = 0
    window.animationBehavior = .none
    window.setFrameOrigin(NSPoint(x: -50000, y: -50000))
    defer { window.orderOut(nil) }
    window.contentView = library
    window.orderFront(nil)
    library.focusSearch()
    try #require((window.firstResponder as? NSTextView)?.isFieldEditor == true)
    let alert = NSAlert()
    alert.messageText = "Clear Archive?"
    alert.informativeText = "Only listed items still in Archive when you confirm will be deleted."
    alert.addButton(withTitle: "Clear Archive").hasDestructiveAction = true
    alert.addButton(withTitle: "Cancel")
    final class RecordingClipView: NSClipView {
        var requestedOrigins: [NSPoint] = []

        override func scroll(to point: NSPoint) {
            requestedOrigins.append(point)
            super.scroll(to: point)
        }
    }
    let scroll = clearArchiveList(items.map(\.label))
    let document = scroll.documentView
    let clip = RecordingClipView(frame: scroll.contentView.frame)
    scroll.contentView = clip
    scroll.documentView = document
    alert.accessoryView = scroll
    alert.window.alphaValue = 0
    alert.window.animationBehavior = .none
    library.onClearArchive = { beginArchiveDeleteSheet(alert, for: window) { _ in } }
    defer { library.onClearArchive = nil }
    library.layoutSubtreeIfNeeded()
    let button = library.clearArchiveButton
    let point = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
    func click(at point: NSPoint, in window: NSWindow, handle: @escaping (NSEvent) -> Void) throws {
        func event(_ type: NSEvent.EventType) throws -> NSEvent {
            try #require(NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                            windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1))
        }
        let down = try event(.leftMouseDown)
        let up = try event(.leftMouseUp)
        var handled = false
        CFRunLoopPerformBlock(CFRunLoopGetMain(), RunLoop.Mode.eventTracking.rawValue as CFString) {
            NSApp.postEvent(up, atStart: true)
            handle(down)
            handled = true
            CFRunLoopStop(CFRunLoopGetMain())
        }
        let deadline = ContinuousClock.now + .seconds(30)
        while !handled && ContinuousClock.now < deadline {
            _ = RunLoop.main.run(mode: .eventTracking, before: Date(timeIntervalSinceNow: 0.01))
        }
        try #require(handled)
    }
    let cell = try #require(button.cell)
    try click(at: point, in: window) { down in
        _ = cell.trackMouse(with: down, in: button.bounds, of: button, untilMouseUp: true)
    }
    defer { window.endSheet(alert.window) }
    alert.window.contentView?.layoutSubtreeIfNeeded()
    try #require(alert.window.sheetParent === window)
    let list = try #require(scroll.documentView as? NSTextView)
    let cancel = try #require(alert.buttons.last)
    let clear = try #require(alert.buttons.first)
    #expect(alert.window.firstResponder === cancel)
    #expect(list.selectedRange() == NSRange(location: 0, length: 0))
    #expect(list.accessibilityLabel() == "Items to clear from Archive")
    #expect(cancel.keyEquivalent == "\u{1b}")
    #expect(clear.keyEquivalent != "\r")
    #expect(items.first?.id == first.id)
    #expect(scroll.documentVisibleRect.minY == 0)
    #expect(list.string.components(separatedBy: "\n").first == first.url)
    #expect(items.map(\.id) == library.filteredEntries.map(\.id))
    clip.requestedOrigins.removeAll()
    let tab = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                                           windowNumber: alert.window.windowNumber, context: nil, characters: "\t", charactersIgnoringModifiers: "\t",
                                           isARepeat: false, keyCode: 48))
    func edgeColors() throws -> [NSColor] {
        let layer = try #require(scroll.layer)
        let width = Int(scroll.bounds.width), height = Int(scroll.bounds.height)
        let bitmap = try #require(NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: width, pixelsHigh: height,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
            bytesPerRow: 0, bitsPerPixel: 0))
        let context = try #require(NSGraphicsContext(bitmapImageRep: bitmap)?.cgContext)
        layer.render(in: context)
        return try [(1, height / 2), (width - 2, height / 2), (width / 2, 1), (width / 2, height - 2)].map {
            try #require(bitmap.colorAt(x: $0.0, y: $0.1))
        }
    }
    let backtab = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .shift, timestamp: ProcessInfo.processInfo.systemUptime,
                                               windowNumber: alert.window.windowNumber, context: nil, characters: "\u{19}", charactersIgnoringModifiers: "\u{19}",
                                               isARepeat: false, keyCode: 48))
    let keyboardNavigation = app.isFullKeyboardAccessEnabled
    let forward: [NSView] = keyboardNavigation ? [clear, list, cancel] : [list, cancel]
    let backward: [NSView] = keyboardNavigation ? [list, clear, cancel] : [list, cancel]
    func checkCycles() throws {
        let origin = scroll.documentVisibleRect.origin
        for (event, stops) in [(tab, forward), (backtab, backward)] {
            for _ in 0..<3 {
                for stop in stops {
                    app.sendEvent(event)
                    try #require(alert.window.firstResponder === stop)
                    #expect(scroll.documentVisibleRect.origin == origin)
                }
            }
        }
    }
    try checkCycles()
    func checkRing(_ appearance: NSAppearance) throws {
        alert.window.displayIfNeeded()
        #expect(alert.window.firstResponder === list)
        let actual = try edgeColors()
        let layer = try #require(scroll.layer)
        #expect(layer.borderWidth > 0)
        let original = layer.borderColor
        defer { layer.borderColor = original }
        appearance.performAsCurrentDrawingAppearance {
            layer.borderColor = NSColor.keyboardFocusIndicatorColor.cgColor
        }
        let expected = try edgeColors()
        #expect(actual == expected)
    }
    let light = try #require(NSAppearance(named: .aqua))
    let dark = try #require(NSAppearance(named: .darkAqua))
    for (sheet, ambient) in [(light, dark), (dark, light)] {
        app.appearance = ambient
        alert.window.appearance = sheet
        alert.window.displayIfNeeded()
        let unfocused = try edgeColors()
        ambient.performAsCurrentDrawingAppearance {
            if keyboardNavigation { app.sendEvent(tab) }
            app.sendEvent(tab)
        }
        try #require(alert.window.firstResponder === list)
        #expect(list.selectedRange() == NSRange(location: 0, length: 0))
        #expect(scroll.documentVisibleRect.minY == 0)
        #expect(clip.requestedOrigins.allSatisfy { $0.y == 0 })
        let focused = try edgeColors()
        #expect(zip(focused, unfocused).allSatisfy { $0 != $1 })
        try checkRing(sheet)
        alert.window.appearance = ambient
        try checkRing(ambient)
        alert.window.appearance = sheet
        try checkRing(sheet)
        scroll.layer?.borderColor = nil
        NotificationCenter.default.post(name: NSColor.systemColorsDidChangeNotification, object: nil)
        try checkRing(sheet)
        app.sendEvent(tab)
        #expect(alert.window.firstResponder === cancel)
        #expect(try edgeColors() == unfocused)
        #expect(scroll.documentVisibleRect.minY == 0)
    }
    let location = list.convert(NSPoint(x: 12, y: 10), to: nil)
    try click(at: location, in: alert.window) { alert.window.sendEvent($0) }
    try #require(alert.window.firstResponder === list)
    app.sendEvent(tab)
    try #require(alert.window.firstResponder === cancel)
    clip.scroll(to: NSPoint(x: 0, y: 120))
    try #require(scroll.documentVisibleRect.minY > 0)
    try checkCycles()
}
