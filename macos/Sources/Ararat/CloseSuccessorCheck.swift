import AppKit
import AraratEngineAPI
import AraratKit

@MainActor
final class CloseSuccessorCheck {
    static let mode = "close-successor"
    static let conditionNames = ["seed", "opened", "successor_selected", "successor_loaded", "no_other_row_loaded", "closed_row_archived", "pinned_opened", "pinned_selection_cleared", "empty_card", "no_imported_web_contents", "empty_space_restored", "cmd_w_closes_only_selected_tab",
                                 "shift_cmd_w_closes_window", "archive_unchanged", "today_tabs_reopened"]
    var conditions: [String: Bool] = [:]

    func mark(_ name: String, _ value: Bool = true) {
        conditions[name] = value
        FileHandle.standardError.write(Data("ararat-trace: close-successor \(name)=\(value)\n".utf8))
    }

    func diagnostics() -> [String: Any] {
        ["conditions": Dictionary(uniqueKeysWithValues: Self.conditionNames.map { ($0, conditions[$0] == true) }),
         "failed_conditions": Self.conditionNames.filter { conditions[$0] != true }]
    }

    static func seed(_ session: WorkspaceSession, path: String, window: String) throws {
        try session.queue.sync {
            let store = try session.store ?? WorkspaceStore.open(path: path)
            guard store.snapshot(windowId: window).spaces.isEmpty else { throw CoreError.Edit(message: "the close-successor check needs an empty workspace") }
            let json = #"{"sidebar":{"containers":[{},{"spaces":["space-successor",{"id":"space-successor","title":"Successor","profile":{"default":true},"containerIDs":["pinned","pin-successor","unpinned","today-successor"]}],"items":["pin-successor",{"id":"pin-successor","parentID":null,"childrenIds":["succ-pin-a","succ-pin-b"],"data":{"itemContainer":{"containerType":{"spaceItems":{"_0":"space-successor"}}}}},"today-successor",{"id":"today-successor","parentID":null,"childrenIds":["succ-a","succ-b","succ-c"],"data":{"itemContainer":{"containerType":{"spaceItems":{"_0":"space-successor"}}}}},"succ-a",{"id":"succ-a","parentID":"today-successor","childrenIds":[],"data":{"tab":{"savedURL":"about:blank?successor-a","savedTitle":"A"}}},"succ-b",{"id":"succ-b","parentID":"today-successor","childrenIds":[],"data":{"tab":{"savedURL":"about:blank?successor-b","savedTitle":"B"}}},"succ-pin-a",{"id":"succ-pin-a","parentID":"pin-successor","childrenIds":[],"data":{"tab":{"savedURL":"about:blank?successor-pin-a","savedTitle":"Pinned A"}}},"succ-pin-b",{"id":"succ-pin-b","parentID":"pin-successor","childrenIds":[],"data":{"tab":{"savedURL":"about:blank?successor-pin-b","savedTitle":"Pinned B"}}},"succ-c",{"id":"succ-c","parentID":"today-successor","childrenIds":[],"data":{"tab":{"savedURL":"about:blank?successor-c","savedTitle":"C"}}}]}]}}"#
            _ = try store.importArcSidebar(windowId: window, json: json, windowsJson: nil, keyBindingsJson: nil, linkRoutingJson: nil, ownerProfile: nil)
            try store.registerRegularProfiles(directories: ["Profile 1"])
            _ = try store.createSpaceInProfile(windowId: window, name: "Other", spaceId: "space-other", directory: "Profile 1")
            try store.showSpace(windowId: window, spaceId: "space-successor")
            session.store = store
        }
    }
}

extension Runtime {
    func closeSuccessorCheckTick() {
        if closeSuccessorCheck == nil { closeSuccessorCheck = CloseSuccessorCheck() }
        guard let check = closeSuccessorCheck, let adapter else { return }
        if browserCheckPhase == 12 {
            guard host == nil, let symbol = dlsym(Launcher.handle, "AraratBrowserCount"),
                  unsafeBitCast(symbol, to: (@convention(c) () -> UInt).self)() == 0 else { return }
            check.mark("shift_cmd_w_closes_window")
            check.mark("archive_unchanged", adapter.session.queue.sync {
                adapter.session.store?.snapshot(windowId: windowID).archive.map(\.id) == ["succ-c"]
            })
            browserCheckPhase = 13
            _ = NSApp.delegate?.applicationShouldHandleReopen?(NSApp, hasVisibleWindows: false)
            return
        }
        guard let host else { return }
        let tabs = (host.tabs() as? [any ARTabAPI]) ?? []
        func mark(_ name: String, _ value: Bool = true) { check.mark(name, value) }
        func liveTab(_ id: String) -> String? { adapter.session.queue.sync { adapter.session.store?.liveTab(item: id) } }
        func row(_ id: String) -> Row? { snapshot.spaces.flatMap { $0.today + $0.pinned + $0.favorites }.first { $0.id == id } }
        func finish() {
            let result = check.diagnostics()
            finishBrowserCheck(ok: (result["failed_conditions"] as? [String])?.isEmpty == true, values: result)
        }
        switch browserCheckPhase {
        case 0:
            guard host.window().isVisible, let space = snapshot.spaces.first(where: { $0.id == "space-successor" }),
                  space.today.map(\.id) == ["succ-a", "succ-b", "succ-c"] else { return }
            mark("seed", space.pinned.map(\.id) == ["succ-pin-a", "succ-pin-b"]
                 && (space.today + space.pinned).allSatisfy(\.unloaded) && snapshot.selectedId == nil)
            NSApp.activate(ignoringOtherApps: true)
            host.window().makeKeyAndOrderFront(nil)
            adapter.select(id: "succ-a", url: "about:blank?successor-a")
            browserCheckPhase = 1
        case 1:
            guard liveTab("succ-a") != nil, host.activeItemId() == "succ-a",
                  tabs.contains(where: { $0.itemId == "succ-a" && !$0.isLoading }), tabs.count == 1 else { return }
            mark("opened")
            adapter.close(id: "succ-a")
            browserCheckPhase = 2
        case 2:
            guard snapshot.selectedId == "succ-b" else { return }
            mark("successor_selected")
            // The selection reaches this window before the load the close started does: the
            // request, the page and its load end follow on later turns, so wait for them
            // instead of judging the row on the tick that sees it selected.
            guard liveTab("succ-b") != nil, tabs.contains(where: { $0.itemId == "succ-b" && !$0.isLoading }) else { return }
            mark("successor_loaded", row("succ-b")?.unloaded == false)
            mark("no_other_row_loaded", liveTab("succ-a") == nil && liveTab("succ-c") == nil && tabs.count == 1)
            mark("closed_row_archived", snapshot.archive.contains { $0.id == "succ-a" })
            adapter.close(id: "succ-c", archive: true)
            adapter.close(id: "succ-b", archive: true)
            browserCheckPhase = 3
        case 3:
            guard tabs.isEmpty, snapshot.selectedId == nil,
                  snapshot.archive.contains(where: { $0.id == "succ-b" }),
                  snapshot.archive.contains(where: { $0.id == "succ-c" }) else { return }
            adapter.select(id: "succ-pin-a", url: "about:blank?successor-pin-a")
            browserCheckPhase = 4
        case 4:
            let window = host.window()
            guard CheckWindowWait.keyWindowReady(window.isKeyWindow), snapshot.selectedId == "succ-pin-a", host.activeItemId() == "succ-pin-a",
                  tabs.count == 1, let tab = tabs.first, tab.itemId == "succ-pin-a", !tab.isLoading,
                  liveTab("succ-pin-a") != nil, row("succ-pin-b")?.unloaded == true,
                  let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: .command,
                      timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                      context: nil, characters: "w", charactersIgnoringModifiers: "w", isARepeat: false, keyCode: 13) else { return }
            mark("pinned_opened")
            tab.focusCheckPage()
            NSApp.sendEvent(event)
            browserCheckPhase = 5
        case 5:
            guard snapshot.selectedId == nil, row("succ-pin-a")?.unloaded == true,
                  row("succ-pin-b")?.unloaded == true, liveTab("succ-pin-a") == nil, tabs.isEmpty, !host.hasBrowser() else { return }
            mark("pinned_selection_cleared", host.activeItemId() == nil && adapter.session.queue.sync {
                adapter.session.store?.selectedItem(windowId: windowID) == nil
            })
            mark("empty_card", container?.checkEmptyCardVisible == true)
            mark("no_imported_web_contents", ["succ-a", "succ-b", "succ-c", "succ-pin-b"].allSatisfy { liveTab($0) == nil })
            browserCheckPhase = 6
            performWorkspaceCommand("next_space")
        case 6:
            guard snapshot.shownSpaceId == "space-other", host.hasBrowser(forProfile: "Profile 1"), tabs.isEmpty else { return }
            browserCheckPhase = 7
            performWorkspaceCommand("previous_space")
        case 7:
            guard snapshot.shownSpaceId == "space-successor" else { return }
            mark("empty_space_restored", snapshot.selectedId == nil && container?.checkEmptyCardVisible == true
                 && tabs.isEmpty && ["succ-pin-a", "succ-pin-b"].allSatisfy { row($0)?.unloaded == true && liveTab($0) == nil })
            restoreWorkspaceItem("succ-a")
            browserCheckPhase = 8
        case 8:
            guard snapshot.selectedId == "succ-a", host.activeItemId() == "succ-a", liveTab("succ-a") != nil else { return }
            restoreWorkspaceItem("succ-b")
            browserCheckPhase = 9
        case 9, 11:
            guard CheckWindowWait.keyWindowReady(host.window().isKeyWindow), host.hasBrowser(forProfile: "Profile 1"),
                  snapshot.selectedId == "succ-b", host.activeItemId() == "succ-b", liveTab("succ-b") != nil, tabs.count == 2,
                  let tab = tabs.first(where: { $0.itemId == "succ-b" && !$0.isLoading }) else { return }
            tab.focusCheckPage()
            let closeWindow = browserCheckPhase == 11
            browserCheckPhase += 1
            keyboardSend(host, command: "close", key: closeWindow ? "W" : "w", code: 13,
                         flags: closeWindow ? [.command, .shift] : .command, screen: true)
        case 10:
            guard snapshot.archive.contains(where: { $0.id == "succ-b" }), !tabs.contains(where: { $0.itemId == "succ-b" }) else { return }
            mark("cmd_w_closes_only_selected_tab", snapshot.selectedId == "succ-a" && host.activeItemId() == "succ-a"
                 && tabs.count == 1 && tabs.first?.itemId == "succ-a" && !snapshot.archive.contains { $0.id == "succ-a" })
            restoreWorkspaceItem("succ-b")
            browserCheckPhase = 11
        case 13:
            guard host.window().isVisible, host.activeItemId() == "succ-b", snapshot.selectedId == "succ-b",
                  tabs.contains(where: { $0.itemId == "succ-b" && !$0.isLoading }) else { return }
            let today = snapshot.spaces.first { $0.id == "space-successor" }?.today ?? []
            mark("today_tabs_reopened", Set(today.map(\.id)) == ["succ-a", "succ-b"] && snapshot.archive.map(\.id) == ["succ-c"])
            finish()
        default: break
        }
    }
}
