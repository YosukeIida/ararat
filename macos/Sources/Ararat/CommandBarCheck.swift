import AppKit
import ApplicationServices
import AraratEngineAPI
import AraratKit
import AraratUI

extension Runtime {
  static func commandBarActivationTarget(_ windows: [[String: Any]], frontPID: pid_t?, ownPID: pid_t) -> pid_t? {
    let owners = windows.compactMap { window -> pid_t? in
      guard window[kCGWindowLayer as String] as? Int == 0,
            let pid = window[kCGWindowOwnerPID as String] as? pid_t, pid != ownPID else { return nil }
      return pid
    }
    return owners.first(where: { $0 == frontPID }) ?? owners.first
  }

  func prepareCommandBarActivation() {
    let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
      as? [[String: Any]] ?? []
    commandBarFrontPID = Self.commandBarActivationTarget(windows,
      frontPID: NSWorkspace.shared.frontmostApplication?.processIdentifier, ownPID: getpid())
    for name in [NSApplication.didBecomeActiveNotification, NSApplication.didResignActiveNotification] {
      NotificationCenter.default.addObserver(self, selector: #selector(commandBarActivationChanged(_:)), name: name, object: NSApp)
    }
    for name in [NSWorkspace.didActivateApplicationNotification, NSWorkspace.didDeactivateApplicationNotification] {
      NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(commandBarActivationChanged(_:)), name: name, object: nil)
    }
    traceCommandBarActivation("before-activate")
  }

  @objc private func commandBarActivationChanged(_ notification: Notification) {
    let app = notification.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication
    traceCommandBarActivation("\(notification.name.rawValue) event_pid=\(app?.processIdentifier ?? getpid())")
  }

  private func traceCommandBarActivation(_ event: String) {
    let front = NSWorkspace.shared.frontmostApplication?.processIdentifier
    FileHandle.standardError.write(Data("ararat-trace: commandbar activation phase=\(browserCheckPhase) event=\(event) own_pid=\(getpid()) target_pid=\(commandBarFrontPID ?? -1) front_pid=\(front ?? -1) app_active=\(NSApp.isActive) key=\(NSApp.keyWindow?.windowNumber ?? -1)\n".utf8))
  }

  static func commandBarBehindFrontApp(_ windows: [[String: Any]], frontPID: pid_t, panel: Int, parent: Int) -> Bool {
    let normal = windows.filter { $0[kCGWindowLayer as String] as? Int == 0 }
    guard let front = normal.firstIndex(where: { $0[kCGWindowOwnerPID as String] as? pid_t == frontPID }),
          let bar = normal.firstIndex(where: { $0[kCGWindowNumber as String] as? Int == panel }),
          let host = normal.firstIndex(where: { $0[kCGWindowNumber as String] as? Int == parent }) else { return false }
    return front < bar && bar < host
  }

  var commandBarConditionNames: [String] {
    ["search_first", "search_return", "settings_second", "history", "private_history", "open_url_first", "return_opens_url", "recent_space", "force_reload", "switch_previous", "switch_cancel", "url_click"]
  }

  func commandBarCheckResult(screen: Bool) -> [String: Any] {
    var conditions = Dictionary(uniqueKeysWithValues: commandBarConditionNames.map { ($0, commandBarConditions[$0] == true) })
    if screen {
      for name in ["marked_text", "marked_commands", "marked_commit", "app_switch", "ax_query", "ax_confirm",
                   "background_reopen", "background_order"] { conditions[name] = commandBarConditions[name] == true }
      conditions["capture"] = ["search", "settings", "open-url", "recent", "edit-url", "tab-switcher"]
        .allSatisfy { commandBarImages[$0] != nil }
    }
    return ["conditions": conditions, "failed_conditions": conditions.keys.sorted().filter { conditions[$0] != true },
            "images": commandBarImages]
  }

  func commandBarCheckDiagnostics() -> [String: Any] {
    let bar = commandPresenter?.controller
    let keyWindow = NSApp.keyWindow
    return ["phase": browserCheckPhase,
            "bar_open": bar?.isOpen ?? false,
            "bar_mode": bar.map { String(describing: $0.mode) } as Any? ?? NSNull(),
            "bar_query": bar?.query as Any? ?? NSNull(),
            "bar_rows": bar?.result.rows.map { ["target": String(describing: $0.target), "url": $0.url as Any? ?? NSNull()] } ?? [],
            "bar_selected_index": bar?.selectedIndex as Any? ?? NSNull(),
            "key_window": keyWindow?.windowNumber as Any? ?? NSNull(),
            "host_window": host?.window().windowNumber as Any? ?? NSNull(),
            "host_key": host?.window().isKeyWindow ?? false,
            "app_active": NSApp.isActive,
            "front_pid": NSWorkspace.shared.frontmostApplication?.processIdentifier as Any? ?? NSNull(),
            "target_pid": commandBarFrontPID as Any? ?? NSNull(),
            "first_responder": keyWindow?.firstResponder.map { String(describing: type(of: $0)) } as Any? ?? NSNull(),
            "switcher_open": tabSwitcher?.isOpen ?? false,
            "switcher_rows": tabSwitcher?.rows.count ?? 0,
            "switcher_selected_index": tabSwitcher?.selectedIndex as Any? ?? NSNull(),
            "active_item": host?.activeItemId() as Any? ?? NSNull(),
            "selected_item": snapshot.selectedId as Any? ?? NSNull(),
            "fixture_error": promptFixtureError as Any? ?? NSNull()]
  }

  func commandBarCheckTick(_ host: any ARWindowHostAPI, screen: Bool) {
    guard !commandBarCapturing, let port = promptFixturePort, let adapter, let workspace else { return }
    let url = "http://127.0.0.1:\(port)/keyboard"
    let axURL = url + "?ax=\(commandBarAXCommits + 1)"
    func checkOrder(_ panel: NSPanel) {
      let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
        as? [[String: Any]] ?? []
      guard let pid = commandBarFrontPID else { return }
      commandBarConditions["background_order"] = commandBarConditions["background_order"] != false
        && Self.commandBarBehindFrontApp(windows, frontPID: pid, panel: panel.windowNumber, parent: host.window().windowNumber)
    }
    func capture(_ name: String, _ window: NSWindow?) {
      guard screen, let window, window.isVisible else { return }
      commandBarCapturing = true
      defer { commandBarCapturing = false }
      window.contentView?.layoutSubtreeIfNeeded()
      window.displayIfNeeded()
      commandBarImages[name] = promptScreenScreenshot(host.window(), name: "commandbar-\(name)", overlay: window)
    }
    func trace(_ name: String) { FileHandle.standardError.write(Data("ararat-trace: commandbar begin \(name)\n".utf8)) }
    func step(_ next: Int, _ name: String) {
      FileHandle.standardError.write(Data("ararat-trace: commandbar \(name)\n".utf8))
      browserCheckPhase = next
    }
    func setQuery(_ text: String, _ presenter: CommandBarPresenter) -> Bool {
      if screen {
        guard let editor = presenter.view.field.currentEditor() as? NSTextView else { return false }
        editor.selectAll(nil)
        editor.insertText(text, replacementRange: editor.selectedRange())
      } else { presenter.controller.update(query: text) }
      return true
    }
    func key(_ code: UInt16, chars: String, flags: NSEvent.ModifierFlags = [], type: NSEvent.EventType = .keyDown, post: Bool = false, panel: NSPanel? = nil) {
      guard let event = NSEvent.keyEvent(with: type, location: .zero, modifierFlags: flags,
        timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: (panel ?? NSApp.keyWindow ?? host.window()).windowNumber,
        context: nil, characters: chars, charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code) else { return }
      if let panel { panel.sendEvent(event) }
      else if post { NSApp.postEvent(event, atStart: false) } else { NSApp.sendEvent(event) }
    }
    switch browserCheckPhase {
    case 0:
      guard let row = sliceRows.first, let initialURL = row.url else { return }
      commandBarInitialID = row.id
      trace("select seed")
      adapter.select(id: row.id, url: initialURL)
      step(1, "select seed")
    case 1:
      guard host.activeItemId() == commandBarInitialID, let tab = (host.tabs() as? [any ARTabAPI])?.first,
            !tab.isLoading, host.checkUseSearchSuggestionFixture(port) else { return }
      trace("navigate fixture")
      host.checkNavigate(url, disposition: "current")
      step(2, "navigate fixture")
    case 2:
      guard let tab = (host.tabs() as? [any ARTabAPI])?.first, tab.url == url, !tab.isLoading else { return }
      trace("leave fixture")
      host.checkNavigate("about:blank", disposition: "current")
      step(3, "leave fixture")
    case 3:
      guard let tab = (host.tabs() as? [any ARTabAPI])?.first, tab.url == "about:blank", !tab.isLoading,
            snapshot.spaces.flatMap(\.today).contains(where: { $0.id == commandBarInitialID && $0.url == "about:blank" }) else { return }
      trace("open history query")
      openCommandBar(.newTab)
      step(4, "open history query")
    case 4:
      guard let presenter = commandPresenter, presenter.controller.isOpen else { return }
      if screen {
        guard let editor = presenter.view.field.currentEditor() as? NSTextView else { return }
        editor.setMarkedText("どら", selectedRange: NSRange(location: 2, length: 0), replacementRange: editor.selectedRange())
        step(41, "set marked text")
        return
      }
      guard setQuery("keyboard", presenter) else { return }
      step(5, "query history")
    case 41:
      guard let presenter = commandPresenter, let editor = presenter.view.field.currentEditor() as? NSTextView else { return }
      let bar = presenter.controller
      guard editor.hasMarkedText(), bar.result.rows.first?.title == "どら" else { return }
      let query = "どらえもん"
      let converted = NSAttributedString(string: query, attributes: [.underlineStyle: NSUnderlineStyle.thick.rawValue])
      editor.setMarkedText(converted, selectedRange: NSRange(location: 0, length: converted.length), replacementRange: editor.markedRange())
      let rows = bar.result.rows
      let generation = bar.queryGeneration
      let selection = bar.selectedIndex
      if let first = rows.first, case .searchTerms = first.target {
        commandBarConditions["marked_text"] = editor.hasMarkedText() && bar.query == query && first.title == query
      }
      for selector in [#selector(NSResponder.moveUp(_:)), #selector(NSResponder.moveDown(_:)),
                       #selector(NSResponder.insertNewline(_:)), #selector(NSResponder.cancelOperation(_:))] {
        editor.doCommand(by: selector)
      }
      let stayed = bar.isOpen && editor.hasMarkedText()
        && bar.result.rows == rows && bar.selectedIndex == selection && bar.queryGeneration == generation
      editor.insertText(query, replacementRange: editor.markedRange())
      commandBarConditions["marked_commit"] = !editor.hasMarkedText() && editor.string == query
        && bar.query == query && bar.result.rows == rows && bar.selectedIndex == selection && bar.queryGeneration == generation
      let raw = NSAttributedString(string: query, attributes: [.underlineStyle: NSUnderlineStyle.thick.rawValue])
      editor.setMarkedText(raw, selectedRange: NSRange(location: raw.length, length: 0), replacementRange: NSRange(location: 0, length: raw.length))
      let suggestion = Suggestion(title: "どらえもん 映画", subtitle: "", url: nil, key: nil,
                                  target: .searchTerms(terms: "どらえもん 映画"), score: 0)
      bar.updateSearchSuggestions([suggestion], generation: bar.queryGeneration)
      bar.predictionsAreOff = { true }
      key(125, chars: "\u{F701}", flags: [.function, .numericPad], panel: presenter.panel)
      commandBarConditions["marked_commands"] = stayed && bar.isOpen && !editor.hasMarkedText()
        && bar.query == query && bar.selectedIndex == 1
      guard setQuery("keyboard", presenter) else { return }
      step(5, "query history")
    case 5:
      guard let presenter = commandPresenter else { return }
      let rows = presenter.controller.result.rows
      guard let first = rows.first else { return }
      guard rows.contains(where: { if case .history = $0.target { return $0.url == url }; return false }) else { return }
      if case .searchTerms = first.target { commandBarConditions["search_first"] = true }
      commandBarConditions["history"] = true
      capture("search", presenter.panel)
      trace("return runs search")
      if screen { key(36, chars: "\r") } else { presenter.controller.commit(forceNewTab: false) }
      step(51, "return runs search")
    case 51:
      let searchURL = "http://127.0.0.1:\(port)/search?q=keyboard"
      guard let id = snapshot.selectedId, id != commandBarInitialID,
            host.activeItemId() == id,
            snapshot.spaces.flatMap(\.today).contains(where: { $0.id == id && $0.url == searchURL }),
            let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == id }),
            tab.url == searchURL, !tab.isLoading,
            promptFixture?.suggestRequests().searches == ["keyboard"] else { return }
      commandBarSearchID = id
      commandBarConditions["search_return"] = true
      trace("open settings query")
      openCommandBar(.newTab)
      step(52, "open settings query")
    case 52:
      guard let presenter = commandPresenter, presenter.controller.isOpen else { return }
      guard setQuery("set", presenter) else { return }
      workspace.commandBarSession(privateWindow: true) { [weak self] result in
        guard let self, let session = try? result.get() else { return }
        self.commandBarPrivateResult = session.query(text: "keyboard", history: [HistoryEntry(title: "keyboard", url: url, lastVisit: 1)])
      }
      step(6, "query settings and private session")
    case 6:
      guard let presenter = commandPresenter, let privateResult = commandBarPrivateResult else { return }
      let rows = presenter.controller.result.rows
      guard rows.count >= 2 else { return }
      if case .command(let id) = rows[1].target { commandBarConditions["settings_second"] = id == "settings" }
      commandBarConditions["private_history"] = privateResult.privateWindow && !privateResult.rows.contains { if case .history = $0.target { return true }; return false }
      capture("settings", presenter.panel)
      guard setQuery(url, presenter) else { return }
      step(7, "enter fixture URL")
    case 7:
      guard let presenter = commandPresenter, let row = presenter.controller.result.rows.first else { return }
      if case .openUrl = row.target { commandBarConditions["open_url_first"] = true } else { return }
      capture("open-url", presenter.panel)
      trace("return opens URL")
      if screen { key(36, chars: "\r") } else { presenter.controller.commit(forceNewTab: false) }
      step(8, "return opens URL")
    case 8:
      guard let id = snapshot.selectedId, id != commandBarInitialID, id != commandBarSearchID, host.activeItemId() == id,
            let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == id }), tab.url == url, !tab.isLoading else { return }
      commandBarFixtureID = id
      commandBarConditions["return_opens_url"] = true
      trace("open recent tabs")
      openCommandBar(.newTab)
      step(9, "open recent tabs")
    case 9:
      guard let presenter = commandPresenter, let first = presenter.controller.result.rows.first else { return }
      let rows = presenter.controller.result.rows
      guard case .tab = first.target else { return }
      commandBarConditions["recent_space"] = rows.count <= 5 && rows.allSatisfy { row in
        if case .tab(let id, let space) = row.target { return id != commandBarFixtureID && space == snapshot.shownSpaceId }
        return false
      }
      capture("recent", presenter.panel)
      presenter.close()
      commandBarReloadCount = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == commandBarFixtureID })?.navigationCount ?? 0
      trace("force reload")
      performWorkspaceCommand("force_reload")
      step(10, "force reload")
    case 10:
      guard let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == commandBarFixtureID }), tab.navigationCount > commandBarReloadCount, !tab.isLoading else { return }
      commandBarConditions["force_reload"] = true
      trace("control tab")
      if screen {
        // Why include the menu item: the shortcut is reserved only while its binding is enabled.
        let responder = NSApp.keyWindow?.firstResponder.map { String(describing: type(of: $0)) } ?? "-"
        let item = NSApp.mainMenu?.items.flatMap { ($0.submenu?.items ?? []) + [$0] }
          .first { $0.identifier?.rawValue == "cycle_tabs_next" }
        FileHandle.standardError.write(Data("ararat-trace: commandbar control-tab key=\(NSApp.keyWindow?.windowNumber ?? -1) host=\(host.window().windowNumber) host_key=\(host.window().isKeyWindow) app_active=\(NSApp.isActive) responder=\(responder) menu_item=\(item != nil) menu_key=\(item?.keyEquivalent ?? "-") menu_mods=\(item?.keyEquivalentModifierMask.rawValue ?? 0)\n".utf8))
      }
      if screen { key(48, chars: "\t", flags: .control, post: true) } else { cycleTabs(backwards: false, holdingControl: true) }
      step(11, "control tab")
    case 11:
      guard let switcher = tabSwitcher, !switcher.rows.isEmpty else { return }
      if screen && switcher.visibleWindow == nil { return }
      capture("tab-switcher", switcher.visibleWindow)
      if screen { key(59, chars: "", type: .flagsChanged, post: true) } else { switcher.commit() }
      step(12, "release control")
    case 12:
      guard host.activeItemId() == commandBarSearchID else { return }
      commandBarConditions["switch_previous"] = true
      if screen { key(48, chars: "\t", flags: .control, post: true) } else { cycleTabs(backwards: false, holdingControl: true) }
      step(13, "open switcher for escape")
    case 13:
      guard let switcher = tabSwitcher, !switcher.rows.isEmpty else { return }
      if screen { key(53, chars: "\u{1b}", post: true) } else { switcher.cancel() }
      step(131, "send escape")
    case 131:
      guard tabSwitcher == nil else { return }
      commandBarConditions["switch_cancel"] = host.activeItemId() == commandBarSearchID
      guard let sidebar else { return }
      trace("click URL field")
      if screen {
        let p = NSPoint(x: sidebar.urlFieldCheckFrame.midX, y: sidebar.urlFieldCheckFrame.midY)
        func mouse(_ type: NSEvent.EventType) -> NSEvent? {
          NSEvent.mouseEvent(with: type, location: p, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: host.window().windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseUp ? 0 : 1)
        }
        if let down = mouse(.leftMouseDown), let up = mouse(.leftMouseUp) {
          NSApp.postEvent(up, atStart: false)
          NSApp.sendEvent(down)
        }
      } else { sidebar.clickURLForCheck() }
      step(14, "click URL field")
    case 14:
      guard let presenter = commandPresenter else { return }
      if screen, let opened = presenter.controller.openedAt, Date().timeIntervalSince(opened) < CommandBarController.resignGrace { return }
      commandBarConditions["url_click"] = presenter.controller.mode == .editURL
      capture("edit-url", presenter.panel)
      if screen {
        traceCommandBarActivation("before-deactivate")
        NSApp.deactivate()
        step(15, "deactivate before AX")
        return
      }
      presenter.close()
      step(18, "finish URL click")
    case 15:
      guard commandPresenter == nil else { return }
      step(150, "panel dismissed on deactivation")
      guard let pid = commandBarFrontPID, let target = NSRunningApplication(processIdentifier: pid) else {
        traceCommandBarActivation("no-target")
        step(18, "missing foreground application with a normal window")
        return
      }
      traceCommandBarActivation("panel-dismissed")
      if NSWorkspace.shared.frontmostApplication?.processIdentifier != pid {
        NSApp.yieldActivation(to: target)
        let accepted = target.activate(from: .current, options: [])
        traceCommandBarActivation("request accepted=\(accepted)")
      }
    case 150:
      guard let pid = commandBarFrontPID, NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else {
        if browserCheckAttempts.isMultiple(of: 20) { traceCommandBarActivation("waiting") }
        return
      }
      traceCommandBarActivation("target-front")
      commandBarConditions["app_switch"] = true
      openCommandBar(.editURL)
      step(16, "open background URL field")
    case 151:
      guard let presenter = commandPresenter, let opened = presenter.controller.openedAt,
            Date().timeIntervalSince(opened) >= CommandBarController.resignGrace,
            NSWorkspace.shared.frontmostApplication?.processIdentifier == commandBarFrontPID else { return }
      checkOrder(presenter.panel)
      key(7, chars: "x", panel: presenter.panel)
      NSApp.deactivate()
      step(152, "deactivate during background input")
    case 152:
      guard let presenter = commandPresenter, !presenter.panel.isKeyWindow, presenter.controller.isOpen,
            presenter.controller.query == "x", presenter.panel.isVisible else { return }
      step(16, "background panel stayed open")
    case 16:
      guard let presenter = commandPresenter, presenter.controller.hasStore,
            let screenHeight = NSScreen.screens.first?.frame.maxY else { return }
      let field = presenter.view.field
      checkOrder(presenter.panel)
      let frame = presenter.panel.convertToScreen(field.convert(field.bounds, to: nil))
      let app = AXUIElementCreateApplication(getpid())
      var element: AXUIElement?
      let hit = AXUIElementCopyElementAtPosition(app, Float(frame.midX), Float(screenHeight - frame.midY), &element)
      guard let element else { step(18, "AX hit failed \(hit.rawValue)"); return }
      let set = AXUIElementSetAttributeValue(element, kAXValueAttribute as CFString, axURL as CFString)
      let bar = presenter.controller
      commandBarConditions["ax_query"] = commandBarConditions["ax_query"] != false
        && NSWorkspace.shared.frontmostApplication?.processIdentifier == commandBarFrontPID
        && set == .success && bar.query == axURL
        && bar.result.rows.first?.target == .openUrl(url: axURL)
      let confirm = AXUIElementPerformAction(element, kAXConfirmAction as CFString)
      step(confirm == .success ? 17 : 18, "AX set \(set.rawValue) confirm \(confirm.rawValue)")
    case 17:
      guard let tab = (host.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == commandBarSearchID }),
            tab.url == axURL, !tab.isLoading else { return }
      commandBarConditions["ax_confirm"] = commandBarConditions["ax_confirm"] != false && commandPresenter == nil
        && NSWorkspace.shared.frontmostApplication?.processIdentifier == commandBarFrontPID
      commandBarAXCommits += 1
      if commandBarAXCommits <= 6 {
        openCommandBar(.editURL)
        step(151, "reopen after commit \(commandBarAXCommits)")
        return
      }
      commandBarConditions["background_reopen"] = true
      step(18, "AX opened URL")
    case 18:
      let result = commandBarCheckResult(screen: screen)
      finishBrowserCheck(ok: (result["failed_conditions"] as? [String])?.isEmpty == true, values: result)
    default: break
    }
  }
}
