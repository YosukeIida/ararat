import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI
import ObjectiveC.runtime

@MainActor
final class SplitFocusCheck {
  static let names = ["single_no_ring", "seed", "ring_a", "gap", "divider_edges", "url_a", "copy_a", "click_b", "ring_b", "url_b", "copy_b", "next_wrap", "previous_wrap", "divider_drag_frozen", "divider_drag", "single_after_split", "sidebar_leaves_split"]
  var conditions: [String: Bool] = [:]
  var images: [String: String] = [:]
  var capturing = false
  var waitName = ""
  var waitCount = 0
  var initialWidth: CGFloat = 0
  var dragEnd = NSPoint.zero
  var homePoint = NSPoint.zero
  let pasteboard = NSPasteboard(name: NSPasteboard.Name("ararat-split-focus-\(UUID().uuidString)"))
  var presses: [[String: String]] = []
  var observations: [[String: String]] = []
  static let nextKey = KeyCombination(key: "\u{F703}", command: true, control: false, option: true, shift: true)
  static let previousKey = KeyCombination(key: "\u{F702}", command: true, control: false, option: true, shift: true)
  static let routes: [(String, ARPaneKeyCheckRoute)] = [("pre", .pre), ("post", .post), ("redispatch", .redispatch)]
  func mark(_ name: String, _ value: Bool = true) {
    conditions[name] = value
    FileHandle.standardError.write(Data("ararat-trace: split-focus \(name)=\(value)\n".utf8))
  }
  func wait(_ name: String, _ details: String) {
    if name != waitName || waitCount % 20 == 0 { FileHandle.standardError.write(Data("ararat-trace: split-focus wait=\(name) \(details)\n".utf8)) }
    if name != waitName { waitCount = 0; waitName = name }
    waitCount += 1
  }
  func diagnostics(screen: Bool) -> [String: Any] {
    let required = Self.names + (screen ? ["sidebar_pane_input", "command_panel_pane_input", "capture_a", "capture_b", "capture_frozen", "capture_release"]
      : Self.routes.flatMap { ["single_\($0.0)", "split_\($0.0)"] })
    return ["conditions": Dictionary(uniqueKeysWithValues: required.map { ($0, conditions[$0] == true) }),
            "failed_conditions": required.filter { conditions[$0] != true }, "wait": waitName, "images": images, "presses": presses, "observations": observations]
  }

  func checkPaneKeyRoutes(_ host: any ARWindowHostAPI, adapter: EngineAdapter, split: Bool) {
    let name = "focus_next_pane"
    let window = host.window()
    // Control–Page Down produces Chromium's next-tab command even when the pane shortcut is unbound from it.
    let probe = KeyCombination(key: "\u{F72D}", command: false, control: true, option: false, shift: false)
    guard let item = NSApp.mainMenu?.item(withTag: 57323)?.submenu?.items.first(where: { $0.identifier?.rawValue == name }),
          let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.control, .function],
            timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil,
            characters: probe.key, charactersIgnoringModifiers: probe.key, isARepeat: false, keyCode: 121),
          let unrelated = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [],
            timestamp: event.timestamp, windowNumber: window.windowNumber, context: nil,
            characters: "j", charactersIgnoringModifiers: "j", isARepeat: false, keyCode: 38),
          let method = class_getInstanceMethod(NSApplication.self, #selector(getter: NSApplication.currentEvent)) else { return }
    let getter: @convention(block) (NSApplication) -> NSEvent = { _ in unrelated }
    let implementation = imp_implementationWithBlock(getter)
    let previous = method_setImplementation(method, implementation)
    let handler = adapter.onWorkspaceCommand
    var commands: [String] = []
    adapter.onWorkspaceCommand = { commands.append($0) }
    defer {
      adapter.onWorkspaceCommand = handler
      method_setImplementation(method, previous)
      imp_removeBlock(implementation)
      KeyBindingsModel.setCoreMenuShortcut(Self.nextKey, on: item)
      item.menu?.update()
    }
    guard NSApp.currentEvent === unrelated else { return }
    for (label, route) in Self.routes {
      commands.removeAll()
      KeyBindingsModel.setCoreMenuShortcut(Self.nextKey, on: item)
      let unmatched = host.checkPaneKeyEquivalent(event, route: route) && commands.isEmpty
      commands.removeAll()
      KeyBindingsModel.setCoreMenuShortcut(probe, on: item)
      item.isEnabled = !split
      let handled = host.checkPaneKeyEquivalent(event, route: route)
      mark("\(split ? "split" : "single")_\(label)", unmatched && handled && item.isEnabled == split && commands == (split ? [name] : []))
    }
  }
}

extension Runtime {
  func splitFocusCheckTick(_ host: any ARWindowHostAPI, screen: Bool) {
    if splitFocusCheck == nil { splitFocusCheck = SplitFocusCheck() }
    guard let check = splitFocusCheck, !check.capturing, let adapter, let sidebar, let workspace, let container else { return }
    let window = host.window()
    let tabs = (host.tabs() as? [any ARTabAPI]) ?? []
    let state = adapter.checkSplitFocus()
    func record(_ stage: String) {
      let pending = snapshot.selectedId.flatMap { adapter.checkInFlightSelection(item: $0) }
      check.observations.append(["stage": stage, "phase": String(browserCheckPhase),
        "selected": snapshot.selectedId ?? "nil", "active": host.activeItemId() ?? "nil",
        "focused_pane_id": sidebar.focusedPane?.id ?? "nil", "focused_pane_url": sidebar.focusedPane?.url ?? "nil",
        "tab_url": tabs.first(where: { $0.itemId == snapshot.selectedId })?.url ?? "nil",
        "url_host": sidebar.urlHostForCheck, "clipboard": check.pasteboard.string(forType: .string) ?? "nil",
        "pending": pending.map { "command=\($0.command ?? "nil") resolved=\($0.resolved) activated=\($0.activated)" } ?? "nil"])
    }
    func wait(_ name: String) {
      if name != check.waitName || check.waitCount % 20 == 0 { record("wait \(name)") }
      check.wait(name, "phase=\(browserCheckPhase) selected=\(snapshot.selectedId ?? "nil") active=\(host.activeItemId() ?? "nil") dispatches=\(splitFocusDispatches) tabs=\(tabs.map { $0.itemId ?? "nil" }) observations=\(check.observations.last ?? [:])")
    }
    func fail(_ message: String) { var result = check.diagnostics(screen: screen); result["error"] = message; finishBrowserCheck(ok: false, values: result) }
    func select(_ id: String, next: Int) {
      browserCheckPhase = 100
      workspace.select(id: id) { result in
        guard case .success = result else { fail("select \(id)"); return }
        self.showAndSelect(result)
        self.browserCheckPhase = next
      }
    }
    func key(_ right: Bool) {
      check.presses.append(["action": right ? "next" : "previous", "selected": snapshot.selectedId ?? "nil", "active": host.activeItemId() ?? "nil"])
      let character = (right ? SplitFocusCheck.nextKey : SplitFocusCheck.previousKey).key
      guard let event = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [.command, .option, .shift, .function, .numericPad], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, characters: character, charactersIgnoringModifiers: character, isARepeat: false, keyCode: right ? 124 : 123) else { return }
      NSApp.postEvent(event, atStart: false)
    }
    func mouse(_ type: NSEvent.EventType, _ point: NSPoint) -> NSEvent? {
      NSEvent.mouseEvent(with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber, context: nil, eventNumber: 1, clickCount: 1, pressure: 1)
    }
    func postClick(_ point: NSPoint) -> Bool {
      check.presses.append(["action": "pane_click", "selected": snapshot.selectedId ?? "nil", "active": host.activeItemId() ?? "nil"])
      guard let down = mouse(.leftMouseDown, point), let up = mouse(.leftMouseUp, point) else { return false }
      NSApp.postEvent(down, atStart: false); NSApp.postEvent(up, atStart: false); return true
    }
    func ring(_ id: String) -> Bool { state.ring == state.panes[id] && state.ringWidth == 2 && state.ringPassesHits && state.ringAbovePage }
    func capture(_ name: String) {
      guard screen else { return }
      check.capturing = true; defer { check.capturing = false }
      if let path = promptScreenScreenshot(window, name: "split-focus-\(name)", withoutShadow: true) { check.images[name] = path; check.mark("capture_\(name)") }
    }
    switch browserCheckPhase {
    case 0:
      guard CheckWindowWait.keyWindowReady(window.isKeyWindow), window.isVisible, host.hasBrowser(), promptFixturePort != nil,
            let row = snapshot.spaces.first(where: { $0.id == snapshot.shownSpaceId })?.today.first, row.url != nil else { wait("single seed"); return }
      guard let keyBindings else { wait("shortcut catalog"); return }
      browserCheckPhase = 100
      keyBindings.set(command: "focus_next_pane", key: SplitFocusCheck.nextKey) { result in
        guard case .success = result else { fail("bind Focus Next Pane"); return }
        keyBindings.set(command: "focus_previous_pane", key: SplitFocusCheck.previousKey) { result in
          guard case .success = result else { fail("bind Focus Previous Pane"); return }
          sidebar.pasteboard = check.pasteboard
          self.browserCheckSeedID = row.id
          self.selectCheckSeed(row)
          self.browserCheckPhase = 1
        }
      }
    case 1:
      guard let id = browserCheckSeedID, snapshot.selectedId == id, host.activeItemId() == id,
            tabs.contains(where: { $0.itemId == id && !$0.isLoading }) else { wait("single active"); return }
      check.mark("single_no_ring", state.ring == nil)
      if !screen { check.checkPaneKeyRoutes(host, adapter: adapter, split: false) }
      select("close-split-a", next: 2)
    case 2:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a",
            ["close-split-a", "close-split-b"].allSatisfy({ id in tabs.contains { $0.itemId == id && !$0.isLoading } }),
            state.panes.count == 2, let port = promptFixturePort else { wait("split pages a"); return }
      check.mark("seed"); check.mark("ring_a", ring("close-split-a"))
      capture("a")
      check.mark("gap", state.dividers.count == 1 && abs(state.dividers[0].width - 10) < 0.01)
      check.mark("divider_edges", state.dividerEdgesHit)
      host.checkNavigate("http://127.0.0.1:\(port)/\(screen ? "split-keyboard" : "search")", disposition: "current")
      browserCheckPhase = 3
    case 3:
      guard let tab = tabs.first(where: { $0.itemId == "close-split-a" }), tab.url.hasPrefix("http://127.0.0.1:"), !tab.isLoading else { wait("navigate a"); return }
      select("close-split-b", next: 4)
    case 4:
      guard snapshot.selectedId == "close-split-b", host.activeItemId() == "close-split-b", let port = promptFixturePort else { wait("select b"); return }
      host.checkNavigate("http://localhost:\(port)/search", disposition: "current"); browserCheckPhase = 5
    case 5:
      guard let tab = tabs.first(where: { $0.itemId == "close-split-b" }), tab.url.hasPrefix("http://localhost:"), !tab.isLoading else { wait("navigate b"); return }
      select("close-split-a", next: 6)
    case 6:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a", let pane = state.panes["close-split-b"] else { wait("restore a"); return }
      check.mark("url_a", sidebar.urlHostForCheck == "127.0.0.1")
      sidebar.checkClickCopyLink()
      record("copy_a")
      check.mark("copy_a", check.pasteboard.string(forType: .string) == tabs.first(where: { $0.itemId == "close-split-a" })?.url && container.checkToastState.visible)
      guard postClick(NSPoint(x: pane.midX, y: pane.midY)) else { fail("click event"); return }
      browserCheckPhase = 7
    case 7:
      guard snapshot.selectedId == "close-split-b", host.activeItemId() == "close-split-b" else { wait("click b"); return }
      check.mark("click_b"); check.mark("ring_b", ring("close-split-b"))
      check.mark("url_b", sidebar.urlHostForCheck == "localhost")
      sidebar.checkClickCopyLink()
      record("copy_b")
      check.mark("copy_b", check.pasteboard.string(forType: .string) == tabs.first(where: { $0.itemId == "close-split-b" })?.url && container.checkToastState.visible)
      capture("b")
      guard let page = tabs.first(where: { $0.itemId == "close-split-b" })?.view,
            let responder = window.firstResponder as? NSView, responder === page || responder.isDescendant(of: page) else { wait("page first responder"); return }
      if screen {
        guard let target = tabs.first(where: { $0.itemId == "close-split-a" }) else { fail("missing pane A"); return }
        adapter.select(id: "close-split-a", url: target.url, wholeSplit: false)
        browserCheckPhase = 70
        return
      }
      check.checkPaneKeyRoutes(host, adapter: adapter, split: true)
      key(true); browserCheckPhase = 8
    case 70:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a",
            CheckWindowWait.keyWindowReady(window.isKeyWindow) else { wait("sidebar select a"); return }
      keyboardSend(host, command: "", key: "j", code: 38, flags: [], screen: true)
      browserCheckPhase = 71
    case 71:
      guard tabs.first(where: { $0.itemId == "close-split-a" })?.title == "Split input: j" else { wait("typing in pane a"); return }
      check.mark("sidebar_pane_input")
      guard let target = tabs.first(where: { $0.itemId == "close-split-b" }) else { fail("missing pane B"); return }
      adapter.select(id: "close-split-b", url: target.url, wholeSplit: false)
      browserCheckPhase = 72
    case 72:
      guard snapshot.selectedId == "close-split-b", host.activeItemId() == "close-split-b" else { wait("sidebar select b"); return }
      if check.conditions["command_panel_pane_input"] != true {
        guard let page = tabs.first(where: { $0.itemId == "close-split-b" })?.view,
              let responder = window.firstResponder as? NSView, responder === page || responder.isDescendant(of: page) else { wait("pane b first responder"); return }
        openCommandBar(.newTab)
        browserCheckPhase = 73
        return
      }
      key(true); browserCheckPhase = 8
    case 73:
      guard let presenter = commandPresenter, let target = tabs.first(where: { $0.itemId == "close-split-a" }) else { fail("open command panel for pane A"); return }
      guard presenter.panel.isKeyWindow else { wait("command panel key"); return }
      // The controller normally closes the panel before dispatching a suggestion.
      presenter.onCommit(Suggestion(title: target.title, subtitle: "", url: target.url, key: nil,
                                    target: .tab(id: "close-split-a", spaceId: nil), score: 0), .newTab, false)
      browserCheckPhase = 74
    case 74:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a" else { wait("command panel select a"); return }
      guard commandPresenter?.panel.isKeyWindow == true else { fail("command panel lost key during pane switch"); return }
      keyboardSend(host, command: "", key: "\u{1b}", code: 53, flags: [], screen: true)
      browserCheckPhase = 75
    case 75:
      guard commandPresenter == nil, CheckWindowWait.keyWindowReady(window.isKeyWindow) else { wait("close command panel"); return }
      keyboardSend(host, command: "", key: "k", code: 40, flags: [], screen: true)
      browserCheckPhase = 76
    case 76:
      guard tabs.first(where: { $0.itemId == "close-split-a" })?.title == "Split input: jk" else { wait("typing in pane a after command panel"); return }
      check.mark("command_panel_pane_input")
      guard let target = tabs.first(where: { $0.itemId == "close-split-b" }) else { fail("missing pane B"); return }
      adapter.select(id: "close-split-b", url: target.url, wholeSplit: false)
      browserCheckPhase = 72
    case 8:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a" else {
        wait("next wraps")
        if check.waitCount >= 30 { check.mark("next_wrap", false); select("close-split-a", next: 81) }
        return
      }
      check.mark("next_wrap", ring("close-split-a") && splitFocusDispatches["focus_next_pane"] == 1); key(false); browserCheckPhase = 9
    case 81:
      guard snapshot.selectedId == "close-split-a", host.activeItemId() == "close-split-a" else { wait("restore a after next"); return }
      key(false); browserCheckPhase = 9
    case 9:
      guard snapshot.selectedId == "close-split-b", host.activeItemId() == "close-split-b", let divider = state.dividers.first,
            let pane = state.panes["close-split-a"] else {
        wait("previous wraps")
        if check.waitCount >= 30 { check.mark("previous_wrap", false); select("close-split-b", next: 91) }
        return
      }
      check.mark("previous_wrap", ring("close-split-b") && splitFocusDispatches["focus_previous_pane"] == 1); check.initialWidth = pane.width
      beginDividerDrag(divider)
    case 91:
      guard snapshot.selectedId == "close-split-b", host.activeItemId() == "close-split-b", let divider = state.dividers.first,
            let pane = state.panes["close-split-a"] else { wait("restore b for divider"); return }
      check.initialWidth = pane.width
      beginDividerDrag(divider)
    case 10:
      guard let width = state.panes["close-split-a"]?.width, abs(width - check.initialWidth) > 1 else { wait("divider drag"); return }
      check.mark("divider_drag_frozen", state.frozen && ring("close-split-b"))
      capture("frozen")
      guard let up = mouse(.leftMouseUp, check.dragEnd) else { fail("divider release"); return }
      NSApp.postEvent(up, atStart: false); browserCheckPhase = 11
    case 11:
      guard !state.frozen, let width = state.panes["close-split-a"]?.width, abs(width - check.initialWidth) > 1,
            adapter.checkSplitFactors().contains(where: { abs($0 - 0.5) > 0.001 }) else { wait("divider release and saved factors"); return }
      check.mark("divider_drag", ring("close-split-b"))
      capture("release")
      guard let id = browserCheckSeedID else { fail("single seed missing"); return }
      select(id, next: 12)
    case 12:
      guard let id = browserCheckSeedID, snapshot.selectedId == id, host.activeItemId() == id,
            let tab = tabs.first(where: { $0.itemId == id }),
            host.checkPagePresentation(tab.liveId)["presented"] as? Bool == true else { wait("single after split"); return }
      let state = adapter.checkSplitFocus()
      check.mark("single_after_split", state.ring == nil)
      record("single_after_split")
      guard let port = promptFixturePort else { fail("missing split fixture"); return }
      adapter.openCommandURL("http://127.0.0.1:\(port)/Home1", expectedSpace: snapshot.shownSpaceId, profile: host.profileDirectory())
      browserCheckPhase = 13
    case 13...15:
      let names = ["Home1", "Home2", "Left"]
      let index = browserCheckPhase - 13
      guard let port = promptFixturePort, let active = host.activeItemId(), snapshot.selectedId == active,
            tabs.contains(where: { $0.itemId == active && $0.title == names[index] && !$0.isLoading }) else { wait(names[index]); return }
      if index < 2 {
        adapter.openCommandURL("http://127.0.0.1:\(port)/\(names[index + 1])", expectedSpace: snapshot.shownSpaceId, profile: host.profileDirectory())
      } else {
        window.setFrame(NSRect(origin: window.frame.origin, size: NSSize(width: 1200, height: 800)), display: true)
        guard let menu = NSApp.mainMenu?.item(withTag: 57323)?.submenu,
              let item = menu.items.first(where: { $0.identifier?.rawValue == "add_split_view" }) else { fail("Tabs > Add Split View"); return }
        menu.update()
        guard item.isEnabled else { fail("Add Split View disabled"); return }
        menu.performActionForItem(at: menu.index(of: item))
      }
      browserCheckPhase += 1
    case 16:
      guard let port = promptFixturePort, state.panes.count == 2, let active = host.activeItemId(),
            adapter.checkSplitMembers(active).last == active, ring(active),
            tabs.contains(where: { $0.itemId == active && !$0.isLoading }) else { wait("new right pane"); return }
      host.checkNavigate("http://127.0.0.1:\(port)/Right", disposition: "current")
      browserCheckPhase = 17
    case 17:
      guard let active = host.activeItemId(), snapshot.selectedId == active, ring(active),
            tabs.contains(where: { $0.itemId == active && $0.title == "Right" && !$0.isLoading }),
            let home = tabs.first(where: { $0.title == "Home2" })?.itemId,
            let frame = sidebar.rowFrameForCheck(home) else { wait("Right and Home2"); return }
      check.homePoint = NSPoint(x: frame.midX, y: frame.midY)
      guard let down = mouse(.leftMouseDown, check.homePoint) else { fail("Home2 press"); return }
      NSApp.sendEvent(down)
      browserCheckPhase = 18
    case 18:
      guard let home = tabs.first(where: { $0.title == "Home2" })?.itemId, host.activeItemId() == home,
            adapter.checkInFlightSelection(item: home) == nil else { wait("Home2 activation"); return }
      record("Home2 pressed")
      guard let up = mouse(.leftMouseUp, check.homePoint) else { fail("Home2 release"); return }
      NSApp.sendEvent(up)
      browserCheckPhase = 19
    case 19:
      guard let home = tabs.first(where: { $0.title == "Home2" }), let id = home.itemId,
            sidebar.selectedRowID == id, snapshot.selectedId == id, host.activeItemId() == id,
            state.panes.isEmpty, state.ring == nil, state.dividers.isEmpty,
            host.checkPagePresentation(home.liveId)["presented"] as? Bool == true else {
        wait("Home2 page after one click")
        if check.waitCount >= 30 { fail("Home2 page missing after one sidebar click") }
        return
      }
      check.mark("sidebar_leaves_split")
      record("Home2 shown")
      let result = check.diagnostics(screen: screen)
      finishBrowserCheck(ok: (result["failed_conditions"] as? [String] ?? ["invalid"]).isEmpty, values: result)
    default: break
    }
    func beginDividerDrag(_ divider: NSRect) {
      check.presses.append(["action": "divider_drag", "selected": snapshot.selectedId ?? "nil", "active": host.activeItemId() ?? "nil"])
      let start = NSPoint(x: divider.midX, y: divider.midY), end = NSPoint(x: divider.midX + 30, y: divider.midY)
      guard let down = mouse(.leftMouseDown, start), let drag = mouse(.leftMouseDragged, end) else { fail("divider events"); return }
      check.dragEnd = end
      NSApp.postEvent(down, atStart: false); NSApp.postEvent(drag, atStart: false); browserCheckPhase = 10
    }
  }
}
