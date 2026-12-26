import AppKit
import AraratKit
import Testing
@testable import AraratUI

@MainActor
private func creationDescendants(_ view: NSView) -> [NSView] { view.subviews.flatMap { [$0] + creationDescendants($0) } }

@MainActor
private func creationSnapshot() -> WorkspaceSnapshot {
    WorkspaceSnapshot(archive: [], shownSpaceId: "space-1", selectedId: nil, spaces: (0..<3).map {
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Research", profile: .named("Research"), id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: [])
    })
}

@Test @MainActor
func archiveOffersNewSpaceForTheProfileUntilASpaceArrives() throws {
    _ = NSApplication.shared
    var snapshot = creationSnapshot()
    let work = WorkspaceProfile(directory: "Profile 1", name: "Work")
    snapshot.profiles = [WorkspaceProfile(directory: "Research", name: "Research"), work]
    snapshot.spacelessArchives = [SpacelessArchive(profile: work, tabCount: 3, searchTerms: ["Notes", "https://docs.test"])]
    let privateSidebar = SidebarView(snapshot: snapshot)
    privateSidebar.privateWindow = true
    privateSidebar.setLibraryOpen(true)
    #expect(!privateSidebar.libraryOpen)
    let sidebar = SidebarView(snapshot: snapshot)
    sidebar.setLibraryOpen(true)
    let library = try #require(creationDescendants(sidebar).compactMap { $0 as? LibraryView }.first)
    #expect(!library.clearArchiveButton.isEnabled)
    #expect(library.filteredEntries.isEmpty)
    #expect(library.table.numberOfRows == 1)
    library.setSearchQuery("unrelated")
    #expect(library.table.enclosingScrollView?.isHidden == true)
    for query in ["notes", "DOCS.test", " woRK "] {
        library.setSearchQuery(query)
        #expect(library.table.enclosingScrollView?.isHidden == false)
        #expect(library.filteredEntries.isEmpty)
    }
    let row = try #require(library.table.view(atColumn: 0, row: 0, makeIfNecessary: true))
    let hint = "To restore tabs, choose New Space… first."
    #expect(creationDescendants(row).compactMap { $0 as? NSTextField }.contains { $0.stringValue == hint && !$0.isHidden })
    #expect(row.accessibilityLabel() == "Work has 3 archived tabs. \(hint)")
    let button = try #require(creationDescendants(row).compactMap { $0 as? NSButton }.first)
    #expect(button.title == "New Space…")
    button.performClick(nil)
    #expect(sidebar.createSpaceOpen && !sidebar.libraryOpen)
    let page = try #require(creationDescendants(sidebar).compactMap { $0 as? CreateSpaceView }.first)
    #expect(page.directory == work.directory)
    sidebar.setLibraryOpen(true)
    snapshot.spacelessArchives = []
    sidebar.update(snapshot: snapshot)
    #expect(library.table.enclosingScrollView?.isHidden == true)
    snapshot.archive = [ArchiveEntry(id: "a", title: "Work", url: "https://example.test", lifecycleChangedAt: 1, tabCount: 1)]
    snapshot.spacelessArchives = [SpacelessArchive(profile: work, tabCount: 1, searchTerms: [])]
    sidebar.update(snapshot: snapshot)
    #expect(library.table.numberOfRows == 3)
    let last = try #require(library.table.view(atColumn: 0, row: 2, makeIfNecessary: true))
    #expect(last.accessibilityLabel() == "Work has 1 archived tab. \(hint)")
    library.setSearchQuery("Work")
    #expect(library.table.numberOfRows == 3)
    #expect(library.filteredEntries == snapshot.archive)
}

@Test @MainActor
func newSpaceMenuCancelEscapeAndReturnUseTheCreationPage() throws {
    _ = NSApplication.shared
    let sidebar = SidebarView(snapshot: creationSnapshot())
    let container = SidebarContainerView(sidebar: sidebar, page: NSView())
    container.frame = NSRect(x: 0, y: 0, width: 1000, height: 720)
    container.layoutSubtreeIfNeeded()
    #expect(sidebar.newSpaceMenu.items.map(\.title) == ["New Space", "New Folder"])
    sidebar.setLibraryOpen(true)
    let menuItem = try #require(sidebar.newSpaceMenu.items.first)
    #expect(NSApp.sendAction(try #require(menuItem.action), to: menuItem.target, from: menuItem))
    container.layoutSubtreeIfNeeded()
    #expect(sidebar.createSpaceOpen && !sidebar.libraryOpen && sidebar.spaceShown == 1)
    #expect(sidebar.frame.width == container.resizeHandle.sidebarWidth)
    let plus = try #require(sidebar.subviews.compactMap { $0 as? NSButton }.first {
        $0.accessibilityLabel() == "New Space menu"
    })
    #expect(sidebar.libraryButton.isHidden && sidebar.dockCheckView.isHidden && plus.isHidden)
    var page = try #require(creationDescendants(sidebar).compactMap { $0 as? CreateSpaceView }.first)
    let cancel = try #require(creationDescendants(page).compactMap { $0 as? NSButton }.first { $0.accessibilityLabel() == "Cancel space creation" })
    cancel.performClick(nil)
    #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 1)
    #expect(!sidebar.libraryButton.isHidden && !sidebar.dockCheckView.isHidden && !plus.isHidden)
    sidebar.showCreateSpace()
    sidebar.cancelOperation(nil)
    #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 1)
    sidebar.showCreateSpace()
    container.layoutSubtreeIfNeeded()
    page = try #require(creationDescendants(sidebar).compactMap { $0 as? CreateSpaceView }.first)
    let field = try #require(creationDescendants(page).compactMap { $0 as? NSTextField }.first { $0.accessibilityLabel() == "Space name" })
    let create = try #require(creationDescendants(page).compactMap { $0 as? NSButton }.first { $0.accessibilityLabel() == "Create Space" })
    let profile = try #require(creationDescendants(page).compactMap { $0 as? NSTextField }.first { $0.accessibilityLabel() == "Current profile: Research" })
    #expect(!profile.isEditable && profile.stringValue == "Research")
    #expect(create.frame.height == 36)
    #expect(field.focusRingType == .none && !field.isBezeled && !field.isBordered && !field.drawsBackground)
    let nameCard = try #require(field.superview)
    #expect(nameCard.frame.height == 36)
    for x in [1.0, nameCard.bounds.midX, nameCard.bounds.maxX - 1] {
        for y in [1.0, nameCard.bounds.midY, nameCard.bounds.maxY - 1] {
            let point = nameCard.convert(NSPoint(x: x, y: y), to: nameCard.superview)
            #expect(nameCard.hitTest(point) === field)
        }
    }
    #expect(nameCard.layer?.cornerRadius == SidebarMetrics.createSpaceCardRadius)
    #expect(abs(field.frame.minX - 10) < 0.1)
    #expect(abs(page.convert(field.bounds, from: field).minX - 24) < 0.1)
    let profileValue = try #require(profile.superview as? NSStackView)
    let person = try #require(profileValue.arrangedSubviews.first as? NSImageView)
    #expect(person.image != nil && person.frame.maxX < profile.frame.minX)
    let card = try #require(profileValue.superview?.superview)
    #expect(card.frame.height == 59)
    #expect(card.layer?.cornerRadius == 11)
    #expect(nameCard.layer?.backgroundColor == card.layer?.backgroundColor)
    #expect(card.layer?.cornerCurve == .continuous)
    #expect(abs(page.convert(card.bounds, from: card).minY - page.convert(field.bounds, from: nameCard).maxY - 6) < 0.1)
    #expect(!create.isEnabled)
    field.stringValue = " \t\n"
    page.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    #expect(!create.isEnabled)
    field.stringValue = "  Project Notes  "
    page.controlTextDidChange(Notification(name: NSControl.textDidChangeNotification))
    #expect(create.isEnabled)
    var names: [String] = []
    sidebar.onCreateSpace = { name, _ in names.append(name) }
    #expect(NSApp.sendAction(try #require(field.action), to: field.target, from: field))
    create.performClick(nil)
    #expect(names == ["Project Notes"])
    #expect(!create.isEnabled)
    sidebar.creationFailed("Try again")
    #expect(create.isEnabled && field.isEditable)
    var created = creationSnapshot()
    created.spaces.append(SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Research", profile: .named("Research"), id: "new", title: "Project Notes", icon: nil, look: nil, favorites: [], pinned: [], today: []))
    created.shownSpaceId = "new"
    sidebar.applyCreatedSpace(snapshot: created)
    #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 3)
}

@Test @MainActor
func addingSpaceDockButtonsKeepsTheSidebarWidthAndShowsTheSelectedSpace() throws {
    _ = NSApplication.shared
    var snapshot = creationSnapshot()
    snapshot.spaces = (0..<12).map {
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "", todayId: "", favoritesId: nil, archiveAfter: .hours12, profileName: "Research", profile: .named("Research"), id: "space-\($0)", title: "Space \($0)", icon: nil, look: nil, favorites: [], pinned: [], today: [])
    }
    snapshot.shownSpaceId = "space-11"
    let sidebar = SidebarView(snapshot: snapshot)
    sidebar.frame = NSRect(x: 0, y: 0, width: 178, height: 720)
    sidebar.layoutSubtreeIfNeeded()
    #expect(sidebar.frame.width == 178)
    let selected = try #require(creationDescendants(sidebar).compactMap { $0 as? NSButton }.first { $0.accessibilityLabel() == "Space 11" })
    let dock = try #require(selected.superview)
    #expect(dock.enclosingScrollView == nil)
    #expect(dock.bounds.contains(selected.frame))
    #expect(selected.frame.width == 22)
    sidebar.showCreateSpace()
    sidebar.layoutSubtreeIfNeeded()
    #expect(sidebar.frame.width == 178 && sidebar.createSpaceOpen)
}

@Test @MainActor
func trackpadCreationUsesTheAbsoluteLastPageAndWheelReturnsInward() async throws {
    _ = NSApplication.shared
    for floating in [false, true] {
        let sidebar = SidebarView(snapshot: creationSnapshot())
        let container = SidebarContainerView(sidebar: sidebar, page: NSView())
        let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1000, height: 720), styleMask: [], backing: .buffered, defer: false)
        window.contentView = container
        defer { window.contentView = nil }
        if floating { container.toggleSidebar() }
        container.layoutSubtreeIfNeeded()
        sidebar.showSpace(at: 2)
        let scroll = try #require(creationDescendants(sidebar).compactMap { $0 as? NSScrollView }.first)
        let send: (Int32, CGScrollPhase?, Double) -> Void = { dx, phase, time in
            let cg = CGEvent(scrollWheelEvent2Source: nil, units: .pixel, wheelCount: 2, wheel1: 0, wheel2: dx, wheel3: 0)!
            cg.setIntegerValueField(.scrollWheelEventScrollPhase, value: Int64(phase?.rawValue ?? 0))
            cg.timestamp = UInt64(time * 1_000_000_000)
            scroll.scrollWheel(with: NSEvent(cgEvent: cg)!)
        }
        send(-330, .began, 101)
        #expect(!creationDescendants(sidebar).contains { $0 is CreateSpaceView })
        #expect(!sidebar.createSpaceOpen)
        send(0, .ended, 101.2)
        #expect(sidebar.createSpaceOpen)
        let preview = try #require(creationDescendants(sidebar).compactMap { $0 as? CreateSpaceView }.first)
        #expect(preview.layer?.animation(forKey: "space.scroll") == nil)
        try await waitUntil { !creationDescendants(sidebar).compactMap { $0 as? SpacePullIndicator }.contains { !$0.isHidden } }
        #expect(sidebar.createSpaceOpen && sidebar.frame.width == container.resizeHandle.sidebarWidth)
        send(5, nil, 103)
        #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 2)
        sidebar.showCreateSpace()
        send(300, .began, 104)
        send(0, .ended, 104.2)
        #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 2)
        sidebar.showCreateSpace()
        sidebar.cancelOperation(nil)
        #expect(!sidebar.createSpaceOpen && sidebar.spaceShown == 2)
        #expect(!window.isVisible)
    }
}

@Test @MainActor
func noSpacesFollowsBothWindowsAndKeepsTheDraftAcrossReceive() throws {
    _ = NSApplication.shared
    var empty = WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: [], profiles: [
        WorkspaceProfile(directory: "Default", name: "Personal"),
        WorkspaceProfile(directory: "Work", name: "Research")
    ], suggestedProfile: "Work")
    var one = creationSnapshot()
    one.spaces = [one.spaces[1]]
    one.profiles = empty.profiles
    let windows = (0..<2).map { _ in
        let sidebar = SidebarView(snapshot: empty)
        let container = SidebarContainerView(sidebar: sidebar, page: NSView())
        container.frame = NSRect(x: 0, y: 0, width: 960, height: 580)
        sidebar.onCreatePageChanged = { [weak container] in container?.selectionChanged() }
        return (sidebar, container)
    }
    for (sidebar, container) in windows {
        let hints = try #require(creationDescendants(container).compactMap { $0 as? EmptyPageHints }.first)
        func words() -> [String] { creationDescendants(hints).compactMap { ($0 as? NSTextField)?.stringValue } }
        #expect(words() == ["No spaces", "Create a space to open tabs."])
        #expect(creationDescendants(hints).compactMap { ($0 as? NSTextField)?.accessibilityLabel() } == words())
        #expect(sidebar.newSpaceMenu.item(withTitle: "New Folder")?.isEnabled == false)
        let button = try #require(creationDescendants(hints).compactMap { $0 as? NSButton }.first)
        #expect(button.accessibilityLabel() == "New Space…")
        #expect(button.keyEquivalent == "\r")
        container.restorePresentation(WindowPresentation(frame: nil, sidebarWidth: nil, sidebarHidden: true))
        container.finishMotion()
        #expect(container.sidebarState == "hidden")
        button.performClick(nil)
        container.finishMotion()
        #expect(container.sidebarState == "docked")
        #expect(sidebar.createSpaceOpen)
        #expect(!sidebar.isHiddenOrHasHiddenAncestor)
        let picker = try #require(creationDescendants(sidebar).compactMap { $0 as? NSPopUpButton }.first { $0.accessibilityLabel() == "Profile" })
        #expect(picker.titleOfSelectedItem == "Research")
        picker.selectItem(at: 0)
        sidebar.checkTypeSpaceName("Draft")
        sidebar.update(snapshot: one)
        container.selectionChanged()
        #expect(!words().contains("No spaces"))
        #expect(sidebar.checkCreateSpace.name == "Draft")
        #expect(picker.titleOfSelectedItem == "Personal")
        var changed = empty
        changed.profiles.removeFirst()
        changed.profiles.insert(WorkspaceProfile(directory: "Other", name: "Other"), at: 0)
        sidebar.update(snapshot: changed)
        #expect(picker.titleOfSelectedItem == "Research")
        #expect(sidebar.checkCreateSpace.errorShown)
        #expect(sidebar.checkCreateSpace.name == "Draft")
        sidebar.setCreateSpaceOpen(false)
        var archived = empty
        archived.hasArchivedItems = true
        sidebar.update(snapshot: archived)
        container.selectionChanged()
        #expect(words().last == "Your tabs are kept. After you create a space, restore them from Library › Archive.")
        #expect(!hints.isHidden)
    }
    empty.profiles.removeFirst()
    let sidebar = windows[0].0
    sidebar.update(snapshot: empty)
    sidebar.showCreateSpace()
    var submitted: String?
    sidebar.onCreateSpace = { _, directory in submitted = directory }
    sidebar.checkTypeSpaceName("Next")
    #expect(sidebar.checkSubmitSpaceName())
    #expect(submitted == "Work")
}

@Test @MainActor
func pairedWindowsWaitForExplicitCreationAndSelectTheChosenProfileAfterReceive() async throws {
    let directory = try testTemporaryDirectory()
    defer { try? FileManager.default.removeItem(at: directory) }
    let path = directory.appendingPathComponent("workspace.sqlite").path
    let slot = MemorySlot(path)
    defer { try? slot.removePins() }
    let session = WorkspaceSession()
    let store = try WorkspaceStore.openReplicaFixture(path: path, platform: slot)
    session.store = store
    let first = try EngineAdapter(path: path, windowID: "first", card: NSView(), session: session)
    defer { first.shutdown() }
    let second = try EngineAdapter(path: path, windowID: "second", card: NSView(), session: session)
    defer { second.shutdown() }
    #expect(store.snapshot(windowId: "first").spaces.isEmpty)
    try store.registerRegularProfiles(directories: ["Work"])
    _ = try store.createSpaceInProfile(windowId: "second", name: "Received", spaceId: "received", directory: "Default")
    let adapter = WorkspaceAdapter(windowID: "first", session: session)
    let next: WorkspaceSnapshot = try await withCheckedThrowingContinuation { continuation in
        adapter.createSpace(name: "Draft", selectingProfile: "Work") { continuation.resume(with: $0) }
    }
    let shown = try #require(next.spaces.first { $0.id == next.shownSpaceId })
    #expect(shown.title == "Draft" && shown.profileName == "Work")
    #expect(store.snapshot(windowId: "second").spaces.count == 2)
}
