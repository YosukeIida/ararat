import AppKit
@testable import AraratKit
import AraratUI
import AraratEngineAPI
import ObjectiveC.runtime
import Testing
@testable import Ararat

@Test @MainActor
func onlyMultiTabArchiveRowsAskBeforeDeleting() throws {
    _ = NSApplication.shared
    #expect(Runtime.archiveDeleteAlert(tabCount: 1) == nil)
    let alert = try #require(Runtime.archiveDeleteAlert(tabCount: 3))
    #expect(alert.messageText == "Delete 3 tabs permanently?")
    #expect(alert.buttons.map(\.title) == ["Delete Tabs", "Cancel"])
    #expect(alert.buttons.first?.hasDestructiveAction == true)
}

@Test @MainActor
func failedArchiveDeleteUsesTheToastAndKeepsTheSnapshot() {
    _ = NSApplication.shared
    let before = WorkspaceSnapshot(archive: [ArchiveEntry(id: "closed", title: "Closed", url: "https://closed.test", lifecycleChangedAt: 1, tabCount: 1)], shownSpaceId: nil, selectedId: nil, spaces: [])
    let runtime = Runtime(windowID: "archive-delete-failure")
    runtime.snapshot = before
    let container = SidebarContainerView(sidebar: SidebarView(snapshot: before), page: NSView())
    runtime.container = container
    runtime.showArchiveDeleteResult(.failure(CoreError.Store(message: "database is locked")))
    #expect(runtime.snapshot == before)
    #expect(container.checkToastState.visible)
    #expect(container.checkToastState.message == "Archive unchanged. Couldn’t save the changes.")
}

@Test(arguments: [false, true]) @MainActor
func confirmingAnOutdatedArchiveDeleteShowsTheToast(rowDisappears: Bool) {
    _ = NSApplication.shared
    let row = ArchiveEntry(id: "closed", title: "Closed", url: "https://closed.test", lifecycleChangedAt: 1, tabCount: 3)
    let updated = WorkspaceSnapshot(archive: rowDisappears ? [] : [row], shownSpaceId: nil, selectedId: nil, spaces: [])
    let runtime = Runtime(windowID: "archive-delete-outdated")
    runtime.snapshot = updated
    let container = SidebarContainerView(sidebar: SidebarView(snapshot: updated), page: NSView())
    runtime.container = container

    runtime.deleteArchiveRow(id: row.id, expectedTabCount: 2)

    #expect(runtime.snapshot == updated)
    #expect(container.checkToastState.visible)
    #expect(container.checkToastState.message == "Archive changed. Try again.")
}

// The smallest host that survives the dispatcher's prologue: it answers the two closing
// questions and records what it was asked to run.
@MainActor private final class SiteCommandHost: NSObject {
    var commands: [String] = []
    @objc(isClosing) func isClosing() -> Bool { false }
    @objc(isClosingAll) func isClosingAll() -> Bool { false }
    @objc(runCommand:) func runCommand(_ command: String) -> Bool { commands.append(command); return true }
}

// P5d: Add Split View's menu item. The key, the command-bar row and the row menu item all end in
// the same dispatcher; this pins the menu's enabled state, the one claim the other two surfaces
// cannot make (the command bar has no disabled rows, and a row menu only opens on a row).
@MainActor private final class AddSplitViewHost: NSObject {
    let value = AddSplitViewKeyWindow(contentRect: NSRect(x: 0, y: 0, width: 100, height: 100), styleMask: [], backing: .buffered, defer: false)
    @objc(window) func window() -> NSWindow { value }
    @objc(isClosing) func isClosing() -> Bool { false }
    @objc(isClosingAll) func isClosingAll() -> Bool { false }
}

@MainActor private final class AddSplitViewKeyWindow: NSWindow {
    var holdsKey = true
    override var isKeyWindow: Bool { holdsKey }
}

@Test @MainActor
func addSplitViewMenuNeedsASelectedTodayOrPinnedTab() throws {
    _ = NSApplication.shared
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: dir) }
    let windowID = "add-split-view-menu"
    let runtime = Runtime(windowID: windowID)
    let session = WorkspaceSession()
    let engine = try EngineAdapter(path: dir.appendingPathComponent("db").path, windowID: windowID, card: NSView(), session: session)
    runtime.adapter = engine
    defer { engine.shutdown() }
    class_addProtocol(AddSplitViewHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = AddSplitViewHost()
    runtime.host = host as? any ARWindowHostAPI
    let item = NSMenuItem(title: "Add Split View", action: #selector(Runtime.coreMenuCommand(_:)), keyEquivalent: "")
    item.representedObject = "add_split_view"
    let store = try session.queue.sync { try #require(session.store) }
    let space = try #require(session.queue.sync { store.snapshot(windowId: windowID).spaces.first })
    #expect(!runtime.validateMenuItem(item))
    let today = try session.queue.sync {
        try #require(store.createTab(windowId: windowID, url: "https://today.test").selectedId)
    }
    #expect(runtime.validateMenuItem(item) && runtime.addSplitViewTarget == today)
    let pinned = try session.queue.sync {
        let id = try #require(store.createTab(windowId: windowID, url: "https://pinned.test").selectedId)
        _ = try store.moveItem(windowId: windowID, id: id, container: space.pinnedId, index: 0, openFolder: false)
        return id
    }
    #expect(runtime.validateMenuItem(item) && runtime.addSplitViewTarget == pinned)
    let split = try session.queue.sync { try store.addSplitPane(windowId: windowID, itemId: today, side: .right) }
    let member = try session.queue.sync { try store.selectItem(windowId: windowID, id: split.pane) }
    #expect(runtime.validateMenuItem(item) && runtime.addSplitViewTarget == split.pane)
    let sidebar = SidebarView(snapshot: member)
    runtime.sidebar = sidebar
    sidebar.setLibraryOpen(true)
    #expect(!runtime.validateMenuItem(item))
    sidebar.setLibraryOpen(false)
    #expect(runtime.validateMenuItem(item))
    try session.queue.sync {
        _ = try store.moveItem(windowId: windowID, id: pinned, container: try #require(space.favoritesId), index: 0, openFolder: false)
        _ = try store.selectItem(windowId: windowID, id: pinned)
    }
    #expect(!runtime.validateMenuItem(item))
}

@Test @MainActor
func theDispatcherRunsBothSiteCommandsThroughTheHost() {
    // U27b: one dispatcher. The header … menu's ids, the View menu's items, the
    // command bar's rows and a recorded key all end in `performWorkspaceCommand`, and it hands
    // the same id to the engine's `runCommand`. The engine's own clear path is the header
    // check's `clear` and its `checkSiteClearResults`, so no new VM condition is needed here.
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "core-menu-dispatch")
    class_addProtocol(SiteCommandHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = SiteCommandHost()
    runtime.host = host as? any ARWindowHostAPI
    runtime.performWorkspaceCommand("clear_cache_site")
    runtime.performWorkspaceCommand("clear_cookies_site")
    #expect(host.commands == ["clear_cache_site", "clear_cookies_site"])
}

@Test @MainActor
func archiveActionsNeedANonemptyRegularArchive() throws {
    let runtime = Runtime(windowID: "archive-actions")
    #expect(!Runtime.archiveActionsEnabled(nil))
    #expect(!Runtime.archiveActionsEnabled(runtime))
    runtime.snapshot = WorkspaceSnapshot(archive: [ArchiveEntry(id: "closed", title: "Closed", url: "https://closed.test", lifecycleChangedAt: 1, tabCount: 1)], shownSpaceId: nil, selectedId: nil, spaces: [])
    #expect(Runtime.archiveActionsEnabled(runtime))
    runtime.isPrivateWindow = true
    #expect(!Runtime.archiveActionsEnabled(runtime))
    let binding = try #require(defaultKeyBindings().first { $0.command == "reopen_closed_tab" })
    #expect(binding.key == KeyCombination(key: "t", command: true, control: false, option: false, shift: true))
}

@Test @MainActor
func menuPagesUseAraratDestinations() throws {
    _ = NSApplication.shared
    let menu = NSMenu()
    let app = NSMenu()
    let window = NSMenu()
    let help = NSMenu()
    for (title, submenu) in [("Ararat", app), ("Window", window), ("Help", help)] {
        menu.addItem(withTitle: title, action: nil, keyEquivalent: "").submenu = submenu
    }
    func add(_ parent: NSMenu, _ tag: Int) -> NSMenuItem {
        let item = parent.addItem(withTitle: String(tag), action: NSSelectorFromString("commandDispatch:"), keyEquivalent: "")
        item.tag = tag
        return item
    }
    let about = add(app, 40018)
    about.action = NSSelectorFromString("orderFrontStandardAboutPanel:")
    let settings = add(app, 40015)
    let clear = add(app, 40013)
    let downloads = add(window, 40012)
    let extensions = add(window, 40022)
    let helpPage = add(help, 40020)
    let runtime = Runtime(windowID: "menu-pages")
    runtime.installCoreMenu(in: menu)

    for item in [about, settings, clear, downloads, extensions, helpPage] {
        try #require(item.target === runtime, "tag \(item.tag)")
    }
    #expect(runtime.validateMenuItem(about))
    #expect(about.representedObject as? SettingsModel.Page == .about)
    #expect(settings.representedObject as? String == "settings")
    #expect(clear.representedObject as? SettingsModel.Page == .privacy)
    #expect(extensions.representedObject as? SettingsModel.Page == .extensions)
    #expect(helpPage.action == #selector(Runtime.openAraratHelp(_:)))
    #expect(!runtime.validateMenuItem(downloads))

    class_addProtocol(AddSplitViewHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = AddSplitViewHost()
    runtime.host = host as? any ARWindowHostAPI
    let sidebar = SidebarView(snapshot: runtime.snapshot)
    runtime.sidebar = sidebar
    sidebar.setLibraryOpen(true)
    #expect(runtime.validateMenuItem(downloads))
    let action = try #require(downloads.action)
    #expect(NSApp.sendAction(action, to: downloads.target, from: downloads))
    #expect(sidebar.libraryOpen && sidebar.libraryPage == "Downloads")
}

@Test @MainActor
func settingsRebindingUpdatesTheInstalledAppMenu() async throws {
    _ = NSApplication.shared
    let menu = NSMenu()
    let appMenu = NSMenu()
    menu.addItem(withTitle: "Ararat", action: nil, keyEquivalent: "").submenu = appMenu
    let item = appMenu.addItem(withTitle: "Settings…", action: NSSelectorFromString("showPreferences:"), keyEquivalent: ",")
    item.tag = 40015

    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let runtime = Runtime(windowID: "settings-binding")
    let session = WorkspaceSession()
    try session.queue.sync { session.store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path) }
    let bindings = KeyBindingsModel(adapter: WorkspaceAdapter(windowID: runtime.windowID, session: session), mainMenu: { menu })
    runtime.keyBindings = bindings

    let firstKey = KeyCombination(key: "s", command: true, control: false, option: false, shift: false)
    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "settings", key: firstKey) { continuation.resume(with: $0) }
    }
    runtime.installCoreMenu(in: menu)
    #expect(item.keyEquivalent == "s" && item.keyEquivalentModifierMask == [.command])

    let key = KeyCombination(key: "y", command: false, control: true, option: false, shift: false)
    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "settings", key: key) { continuation.resume(with: $0) }
    }
    #expect(item.keyEquivalent == "y")
    #expect(item.keyEquivalentModifierMask == [.control])
}

@Test @MainActor
func chromiumNewTabMenuFollowsTheCoreBinding() async throws {
    _ = NSApplication.shared
    let menu = NSMenu()
    let file = NSMenu(title: "File")
    menu.addItem(withTitle: "Ararat", action: nil, keyEquivalent: "").submenu = NSMenu()
    let fileItem = menu.addItem(withTitle: "File", action: nil, keyEquivalent: "")
    fileItem.tag = 57326
    fileItem.submenu = file
    let view = menu.addItem(withTitle: "View", action: nil, keyEquivalent: "")
    view.tag = 57327
    view.submenu = NSMenu(title: "View")
    let newTab = file.addItem(withTitle: "New Tab", action: NSSelectorFromString("commandDispatch:"), keyEquivalent: "t")
    newTab.tag = 34014

    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let runtime = Runtime(windowID: "alias-binding")
    let session = WorkspaceSession()
    let store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    let cmdJ = KeyCombination(key: "j", command: true, control: false, option: false, shift: false)
    let cmdT = KeyCombination(key: "t", command: true, control: false, option: false, shift: false)
    try session.queue.sync {
        _ = try store.setKeyBinding(command: "new_tab", key: cmdJ)
        session.store = store
    }
    let bindings = KeyBindingsModel(adapter: WorkspaceAdapter(windowID: runtime.windowID, session: session), mainMenu: { menu })
    runtime.keyBindings = bindings
    try await withCheckedThrowingContinuation { continuation in
        bindings.load { continuation.resume(with: $0) }
    }
    runtime.installCoreMenu(in: menu)
    let toggleSidebar = try #require(menu.item(withTitle: "View")?.submenu?.item(withTitle: "Toggle Sidebar"))
    #expect(bindings.binding(command: "new_tab")?.key == cmdJ)
    #expect(newTab.keyEquivalent == "j")
    #expect(newTab.keyEquivalentModifierMask == [.command])

    try await withCheckedThrowingContinuation { continuation in
        bindings.reset(command: "new_tab") { continuation.resume(with: $0) }
    }
    #expect(newTab.keyEquivalent == "t" && newTab.keyEquivalentModifierMask == [.command])
    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "toggle_sidebar", key: cmdT) { continuation.resume(with: $0) }
    }
    #expect(bindings.binding(command: "toggle_sidebar")?.key == cmdT)
    #expect(newTab.keyEquivalent == "")
    #expect(newTab.keyEquivalentModifierMask.isEmpty)
    #expect(toggleSidebar.keyEquivalent == "t")
    #expect(toggleSidebar.keyEquivalentModifierMask == [.command])

    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "new_tab", key: cmdJ) { continuation.resume(with: $0) }
    }
    #expect(newTab.keyEquivalent == "j" && newTab.keyEquivalentModifierMask == [.command])
    #expect(toggleSidebar.keyEquivalent == "t" && toggleSidebar.keyEquivalentModifierMask == [.command])

    try await withCheckedThrowingContinuation { continuation in
        bindings.resetAll { continuation.resume(with: $0) }
    }
    #expect(newTab.keyEquivalent == "t" && newTab.keyEquivalentModifierMask == [.command])
    #expect(toggleSidebar.keyEquivalent == "s" && toggleSidebar.keyEquivalentModifierMask == [.command])
    #expect(newTab.action == NSSelectorFromString("commandDispatch:"))
}

@Test @MainActor
func chromiumCloseShortcutFollowsTheActiveCloseMenuItem() throws {
    let file = NSMenu(title: "File")
    let closeWindowAction = NSSelectorFromString("performClose:")
    let closeTabAction = NSSelectorFromString("commandDispatch:")
    let secondary = file.addItem(withTitle: "", action: nil, keyEquivalent: "W")
    secondary.tag = 0
    secondary.isHidden = true
    let primary = file.addItem(withTitle: "Close Window", action: closeWindowAction, keyEquivalent: "w")
    primary.tag = 34012
    primary.identifier = NSUserInterfaceItemIdentifier("close_tab")

    var binding = try #require(defaultKeyBindings().first { $0.command == "close_tab" })
    KeyBindingsModel.apply([binding], to: file)
    #expect(primary.keyEquivalent == "w" && primary.keyEquivalentModifierMask == [.command])
    #expect(primary.action == closeWindowAction)

    binding.key = KeyCombination(key: "j", command: true, control: false, option: false, shift: false)
    KeyBindingsModel.apply([binding], to: file)
    #expect(primary.keyEquivalent == "j" && primary.keyEquivalentModifierMask == [.command])
    #expect(primary.action == closeWindowAction)

    // Chromium changes the menu items' roles when a tabbed window becomes active.
    primary.title = "Close Tab"
    primary.tag = 34015
    primary.action = closeTabAction
    secondary.title = "Close Window"
    secondary.tag = 34012
    secondary.action = closeWindowAction
    secondary.isHidden = false
    KeyBindingsModel.apply([binding], to: file)
    #expect(primary.keyEquivalent == "j" && primary.keyEquivalentModifierMask == [.command])
    #expect(primary.action == closeTabAction)
    #expect(secondary.keyEquivalent == "W" && secondary.keyEquivalentModifierMask == [.command])

    binding.key = binding.defaultKey
    KeyBindingsModel.apply([binding], to: file)
    #expect(primary.keyEquivalent == "w" && primary.keyEquivalentModifierMask == [.command])

    binding.key = nil
    KeyBindingsModel.apply([binding], to: file)
    #expect(primary.keyEquivalent.isEmpty)
    #expect(secondary.keyEquivalent == "W" && secondary.keyEquivalentModifierMask == [.command])
}

@Test @MainActor
func nativeMenuKeepsTheCoreBindingsInTheirNewHomes() throws {
    _ = NSApplication.shared
    let menu = NSMenu(title: "Main")
    for (title, tag) in [("Ararat", 0), ("File", 57326), ("Edit", 57343), ("View", 57327), ("Tab", 57323), ("Window", 0), ("Help", 0)] {
        let item = menu.addItem(withTitle: title, action: nil, keyEquivalent: "")
        item.tag = tag
        item.submenu = NSMenu(title: title)
    }
    let file = try #require(menu.item(withTitle: "File")?.submenu)
    let chromiumReopen = file.addItem(withTitle: "Reopen Closed Tab", action: NSSelectorFromString("commandDispatch:"), keyEquivalent: "T")
    chromiumReopen.tag = 34028
    let view = try #require(menu.item(withTitle: "View")?.submenu)
    let dispatch = NSSelectorFromString("commandDispatch:")
    let back = view.addItem(withTitle: "Back", action: dispatch, keyEquivalent: "[")
    back.tag = 33000
    back.keyEquivalentModifierMask = .command
    let forward = view.addItem(withTitle: "Forward", action: dispatch, keyEquivalent: "]")
    forward.tag = 33001
    forward.keyEquivalentModifierMask = .command
    let stop = view.addItem(withTitle: "Stop", action: dispatch, keyEquivalent: ".")
    stop.tag = 33006
    let chromiumReload = view.addItem(withTitle: "Force Reload This Page", action: NSSelectorFromString("commandDispatch:"), keyEquivalent: "R")
    chromiumReload.tag = 33007
    chromiumReload.isAlternate = true
    let tabs = try #require(menu.item(withTitle: "Tab")?.submenu)
    tabs.addItem(withTitle: "Mute Site", action: nil, keyEquivalent: "").tag = 35012
    tabs.addItem(withTitle: "Move Tab to New Window", action: nil, keyEquivalent: "").tag = 34056

    let runtime = Runtime(windowID: "archive-menu")
    class_addProtocol(AddSplitViewHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = AddSplitViewHost()
    runtime.host = host as? any ARWindowHostAPI
    runtime.installCoreMenu(in: menu)

    #expect(menu.items.map(\.title) == ["Ararat", "File", "Edit", "View", "Spaces", "Tabs", "Archive", "Window", "Help"])
    #expect(view.index(of: back) + 1 == view.index(of: forward))
    #expect(view.index(of: forward) + 1 == view.index(of: stop))
    #expect(back.tag == 33000 && forward.tag == 33001)
    #expect(back.action == dispatch && forward.action == dispatch)
    #expect(back.keyEquivalent == "[" && back.keyEquivalentModifierMask == [.command])
    #expect(forward.keyEquivalent == "]" && forward.keyEquivalentModifierMask == [.command])
    let byMenu = [
        "File": ["reopen_closed_tab"],
        "Edit": ["copy_link"],
        "View": ["toggle_sidebar", "toggle_library", "reset_sidebar_width", "force_reload", "clear_cache_site", "clear_cookies_site"],
        "Tabs": ["cycle_tabs_next", "cycle_tabs_previous", "pin_tab", "duplicate", "add_split_view", "focus_next_pane", "focus_previous_pane", "new_folder", "rename", "delete_folder"],
        "Archive": ["clear_archive"],
    ]
    let bindings = defaultKeyBindings()
    func check(_ items: [NSMenuItem], ids: [String]) throws {
        let registered = items.filter {
            $0.action == #selector(Runtime.coreMenuCommand(_:)) && $0.identifier?.rawValue == $0.representedObject as? String
        }
        #expect(registered.compactMap { $0.identifier?.rawValue } == ids)
        for item in registered {
            let row = try #require(bindings.first { $0.command == item.identifier?.rawValue })
            let expected = NSMenuItem()
            KeyBindingsModel.setCoreMenuShortcut(row.key, on: expected)
            #expect(item.keyEquivalent == expected.keyEquivalent)
            #expect(item.keyEquivalentModifierMask == expected.keyEquivalentModifierMask)
            #expect(item.target === runtime)
        }
    }
    for (title, ids) in byMenu {
        let submenu = try #require(menu.item(withTitle: title)?.submenu)
        try check(submenu.items, ids: ids)
    }
    let move = try #require(menu.item(withTitle: "Tabs")?.submenu?.item(withTitle: "Move to Space")?.submenu)
    #expect(move.items.map(\.title) == (1...9).map(String.init))
    try check(move.items, ids: (1...9).map { "move_to_space_\($0)" })
    let library = try #require(menu.item(withTitle: "Archive")?.submenu?.item(withTitle: "Show Library"))
    #expect(library.representedObject as? String == "toggle_library")
    #expect(library.keyEquivalent.isEmpty)
    #expect(chromiumReopen.representedObject as? String == "reopen_closed_tab")
    #expect(chromiumReload.representedObject as? String == "force_reload" && !chromiumReload.isAlternate)
    #expect(runtime.displacedMenuItems["force_reload"]?.action == NSSelectorFromString("commandDispatch:"))
    #expect(!runtime.validateMenuItem(chromiumReopen))
    runtime.snapshot = WorkspaceSnapshot(archive: [ArchiveEntry(id: "closed", title: "Closed", url: "https://closed.test", lifecycleChangedAt: 1, tabCount: 1)], shownSpaceId: nil, selectedId: nil, spaces: [])
    #expect(runtime.validateMenuItem(chromiumReopen))
    runtime.isPrivateWindow = true
    #expect(!Runtime.archiveActionsEnabled(runtime))
}

@Test @MainActor
func spacesMenuTracksTheKeyWindowAndKeepsTheNumberedBindings() async throws {
    _ = NSApplication.shared
    let menu = NSMenu()
    let view = menu.addItem(withTitle: "View", action: nil, keyEquivalent: "")
    view.tag = 57327
    view.submenu = NSMenu(title: "View")
    let tabs = menu.addItem(withTitle: "Tab", action: nil, keyEquivalent: "")
    tabs.tag = 57323
    tabs.submenu = NSMenu(title: "Tab")
    let chromeNext = try #require(tabs.submenu).addItem(withTitle: "Select Next Tab", action: nil, keyEquivalent: "\u{F703}")
    chromeNext.keyEquivalentModifierMask = [.command, .option]

    let runtime = Runtime(windowID: "spaces-menu")
    class_addProtocol(AddSplitViewHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = AddSplitViewHost()
    runtime.host = host as? any ARWindowHostAPI
    let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: directory) }
    let session = WorkspaceSession()
    try session.queue.sync {
        session.store = try WorkspaceStore.open(path: directory.appendingPathComponent("db").path)
    }
    let bindings = KeyBindingsModel(adapter: WorkspaceAdapter(windowID: runtime.windowID, session: session), mainMenu: { menu })
    runtime.keyBindings = bindings

    func space(_ id: String, _ title: String, icon: String? = nil) -> SpaceSnapshot {
        SpaceSnapshot(pinnedCount: 0, todayCount: 0, profileKey: "default", pinnedId: "pin-\(id)",
                      todayId: "today-\(id)", favoritesId: nil, archiveAfter: .hours12, profileName: "Default",
                      profile: .default, id: id, title: title, icon: icon, look: nil, pinnedCollapsed: false,
                      favorites: [], pinned: [], today: [])
    }
    runtime.snapshot.spaces = [space("work", "Work"), space("research", "Research", icon: "🔬"), space("personal", "Personal")]
    runtime.snapshot.shownSpaceId = "research"
    runtime.installCoreMenu(in: menu)
    let spaces = try #require(menu.item(withTitle: "Spaces")?.submenu)
    let commandIDs = ["new_space", "rename_space", "next_space", "previous_space"]
    let commandItems = try commandIDs.map { id in try #require(spaces.items.first { $0.identifier?.rawValue == id }) }
    #expect(spaces.items.map { $0.isSeparatorItem ? nil : $0.title } ==
            ["New Space…", "Rename Space", nil, "Next Space", "Previous Space", nil, "Work", "🔬 Research", "Personal", nil, "Space Settings…", "Manage Spaces…"])
    #expect(commandItems.map(\.keyEquivalent) == ["", "", "\u{F703}", "\u{F702}"])
    #expect(commandItems.suffix(2).allSatisfy { $0.keyEquivalentModifierMask == [.command, .option] })
    #expect(commandItems.allSatisfy { runtime.validateMenuItem($0) })
    #expect(chromeNext.keyEquivalent.isEmpty)
    #expect(spaces.items.filter { $0.state == .on }.map(\.title) == ["🔬 Research"])
    #expect(spaces.items.allSatisfy { $0.submenu == nil })
    let numbered = spaces.items.filter { $0.identifier?.rawValue.hasPrefix("show_space_") == true }
    #expect(numbered.compactMap { $0.identifier?.rawValue } == ["show_space_1", "show_space_2", "show_space_3"])
    #expect(numbered.map(\.keyEquivalent) == ["1", "2", "3"])
    #expect(numbered.allSatisfy { $0.keyEquivalentModifierMask == .control })

    let sidebar = SidebarView(snapshot: runtime.snapshot)
    runtime.sidebar = sidebar
    var visited: [Int] = []
    sidebar.onShowSpace = { [weak sidebar] _ in if let sidebar { visited.append(sidebar.spaceShown) } }
    for commandIndex in [2, 2, 3, 3, 3] { runtime.coreMenuCommand(commandItems[commandIndex]) }
    #expect(visited == [2, 1, 0])
    runtime.coreMenuCommand(commandItems[0])
    #expect(sidebar.checkCreateSpace.open)

    let rebound = KeyCombination(key: "j", command: false, control: true, option: false, shift: false)
    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "next_space", key: rebound) { continuation.resume(with: $0) }
    }
    let next = try #require(spaces.items.first { $0.identifier?.rawValue == "next_space" })
    #expect(next.keyEquivalent == "j" && next.keyEquivalentModifierMask == .control)

    try await withCheckedThrowingContinuation { continuation in
        bindings.set(command: "show_space_1", key: nil) { continuation.resume(with: $0) }
    }
    let first = try #require(spaces.items.first { $0.identifier?.rawValue == "show_space_1" })
    #expect(first.keyEquivalent.isEmpty)
    runtime.snapshot.spaces.removeLast()
    runtime.snapshot.spaces[1].title = "Lab"
    runtime.snapshot.spaces.swapAt(0, 1)
    runtime.snapshot.spaces += (3...10).map { space("extra-\($0)", "Extra \($0)") }
    #expect(spaces.items.filter { $0.state == .on }.map(\.title) == ["🔬 Lab"])
    let numberedIDs = spaces.items.compactMap { $0.identifier?.rawValue }.filter { $0.hasPrefix("show_space_") }
    #expect(numberedIDs == (1...9).map { "show_space_\($0)" })
    #expect(spaces.item(withTitle: "🔬 Lab")?.keyEquivalent == "")
    #expect(spaces.item(withTitle: "Work")?.keyEquivalent == "2")
    #expect(spaces.item(withTitle: "Extra 10")?.keyEquivalent == "")
    #expect(spaces.item(withTitle: "Personal") == nil)

    let privateWindow = Runtime()
    let privateHost = AddSplitViewHost()
    privateWindow.root = runtime
    privateWindow.host = privateHost as? any ARWindowHostAPI
    privateWindow.isPrivateWindow = true
    privateWindow.snapshot.spaces = [space("private", "Private")]
    privateWindow.snapshot.shownSpaceId = "private"
    host.value.holdsKey = false
    runtime.children = [privateWindow]
    NotificationCenter.default.post(name: NSWindow.didBecomeKeyNotification, object: privateHost.value)
    #expect(spaces.items.map { $0.isSeparatorItem ? nil : $0.title } ==
            ["New Space…", "Rename Space", nil, "Next Space", "Previous Space", nil, "Private", nil, "Manage Spaces…"])
    #expect(spaces.items.filter { commandIDs.contains($0.identifier?.rawValue ?? "") }.allSatisfy { !runtime.validateMenuItem($0) })
    let privateItem = try #require(spaces.item(withTitle: "Private"))
    #expect(privateItem.state == .on)
    #expect(!runtime.validateMenuItem(privateItem))
}

@Test @MainActor
func noSpacesDisablesTabAndSpaceCommandsButKeepsWindowActions() {
    _ = NSApplication.shared
    let runtime = Runtime(windowID: "empty")
    runtime.snapshot.profiles = [WorkspaceProfile(directory: "Work", name: "Work")]
    class_addProtocol(AddSplitViewHost.self, objc_getProtocol("ARWindowHostAPI")!)
    let host = AddSplitViewHost()
    runtime.host = host as? any ARWindowHostAPI
    let item = NSMenuItem(title: "", action: #selector(Runtime.coreMenuCommand(_:)), keyEquivalent: "")
    let enabled = ["settings", "import_from_arc", "quit", "toggle_library", "toggle_sidebar", "reset_sidebar_width", "new_space"]
    for command in defaultKeyBindings().map(\.command) + ["import_from_arc"] {
        item.representedObject = command
        #expect(runtime.validateMenuItem(item) == enabled.contains(command))
        if !enabled.contains(command) { runtime.performWorkspaceCommand(command) }
    }
    #expect(runtime.commandPresenter == nil)
}
