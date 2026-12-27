import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

extension Runtime {
    func emptyProfileQuitTick() {
        guard let host, hasUsableHost, host.window().isVisible, host.profileDirectory() == "Default",
              let seed = sliceRows.first, host.activeItemId() == seed.id, host.hasActiveTab() else { return }
        if quitPhase == 1 {
            do {
                let child = try openRegularWindow(space: snapshot.shownSpaceId)
                child.host?.window().makeKeyAndOrderFront(nil)
                child.adapter?.openCommandURL("about:blank?second", expectedSpace: snapshot.shownSpaceId, profile: "Default")
                quitPhase = 2
            } catch { fail("Cannot open second window: \(error)") }
            return
        }
        guard children.count == 1, let child = children.first, child.hasUsableHost,
              let front = child.host, front.window().isVisible else { return }
        if quitPhase == 2 {
            guard let item = child.snapshot.selectedId, front.activeItemId() == item,
                  let tab = (front.tabs() as? [any ARTabAPI])?.first(where: { $0.itemId == item }),
                  tab.url == "about:blank?second", !tab.isLoading else { return }
            quitPhase = 7
            child.switchWorkspaceSpace("work")
            return
        }
        guard quitPhase == 7 || (quitPhase == 8 && screenQuitCancelled),
              NSApp.modalWindow == nil, child.snapshot.shownSpaceId == "work", child.snapshot.selectedId == nil,
              front.profileDirectory() == "Profile 1", front.hasBrowser(), front.activeItemId() == nil,
              !front.hasActiveTab(), CheckWindowWait.keyWindowReady(NSApp.isActive && front.window().isKeyWindow, retry: {
                  front.window().makeKeyAndOrderFront(nil)
              }) else { return }
        if quitPhase == 7 { quitBefore = captureCheckRows() }
        quitPhase = quitPhase == 7 ? 8 : 4
        keyboardSend(front, command: "quit", key: "q", code: 12, flags: .command, screen: true)
    }
}

enum ScreenQuitPath: String {
    case chromium, menu

    enum Event: String {
        case flash, terminate, didSend, deferred

        init?(action: Selector?) {
            switch action {
            case #selector(NSApplication.terminate(_:)): self = .terminate
            case NSSelectorFromString("cr_executeDummyCommand:"): self = .flash
            default: return nil
            }
        }

        init?(origin: QuitConfirmation.Origin) {
            guard origin == .other || origin == .menuKeyboard else { return nil }
            self = .deferred
        }
    }

    init?(step: ScreenQuitBinding.Step, events: [Event]) {
        switch (step, events) {
        case (.shortcut, [.flash, .didSend, .deferred]): self = .chromium
        case (.shortcut, [.terminate, .deferred, .didSend]), (.menu, [.terminate, .deferred, .didSend]),
             (.shortcut, [.terminate, .didSend, .deferred]), (.menu, [.terminate, .didSend, .deferred]):
            self = .menu
        default: return nil
        }
    }

    var closing: [Bool] { self == .chromium ? [true, true] : [true] }
}

struct ScreenQuitConfirmationCheck {
    let paths: [ScreenQuitPath]

    static let standard = Self(paths: [.chromium, .chromium])

    var afterStay: [Bool]? { paths.first.map { $0.closing + [false] } }

    var retryQuit: [Bool]? {
        guard paths.count == 2, let afterStay else { return nil }
        return afterStay + paths[1].closing
    }

    func canAnswerBeforeUnload(stay: Bool, panels: [Bool], closing: [Bool], tryingToQuit: Bool) -> Bool {
        guard tryingToQuit else { return false }
        if stay { return panels == [true, true] && closing == paths.first?.closing }
        return panels == [true, true, true] && closing == retryQuit
    }
}

enum ScreenQuitBinding: String {
    case rebound, unbound

    init?(argument: String) {
        let prefix = "--ararat-quit-confirm-check="
        guard argument.hasPrefix(prefix) else { return nil }
        self.init(rawValue: String(argument.dropFirst(prefix.count)))
    }

    var key: KeyCombination? {
        self == .rebound ? KeyCombination(key: "k", command: true, control: false, option: false, shift: true) : nil
    }

    enum Step: String {
        case saved, oldKey, shortcut, menu, panel, escape, cancelled, repeatKey, enter, accepted
    }

    func passed(_ steps: [Step]) -> Bool {
        let open: Step = self == .rebound ? .shortcut : .menu
        let confirm: [Step] = self == .rebound ? [.repeatKey, .shortcut] : [.enter]
        let attempt = [open, .panel, .oldKey] + confirm + [.accepted]
        return steps == [.saved, .oldKey, open, .panel, .escape, .cancelled] + attempt + attempt
    }
}

@MainActor
final class ScreenQuitBindingCheck: NSObject {
    typealias Step = ScreenQuitBinding.Step
    let binding: ScreenQuitBinding
    private(set) var steps: [Step] = []
    private(set) var paths: [ScreenQuitPath] = []
    private var openingItem: NSMenuItem?
    private var pendingPath: ScreenQuitPath?
    private var events: [ScreenQuitPath.Event] = []
    private(set) var dispatches: [[String]] = []
    private weak var hostWindow: NSWindow?
    var closingAfterAcceptance: [[Bool]] = []
    private var waitingForPanelKey = false

    init(_ binding: ScreenQuitBinding) { self.binding = binding }

    private var quitItem: NSMenuItem? {
        NSApp.mainMenu?.items.compactMap { $0.submenu?.item(withTag: 34031) }.first
    }

    func prepare(_ model: KeyBindingsModel, window: NSWindow) {
        guard let item = quitItem, item.keyEquivalent == "q", item.keyEquivalentModifierMask == .command,
              let current = model.binding(command: "quit"), current.key == current.defaultKey,
              let event = binding == .rebound ? keyEvent(.shortcut, window) :
                NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: 0,
                                 windowNumber: window.windowNumber, context: nil, characters: "\u{7f}",
                                 charactersIgnoringModifiers: "\u{7f}", isARepeat: false, keyCode: 51)
        else { fail("Expected the default Quit binding") }
        model.toggleRecording("quit")
        guard model.handle(event), model.recording == nil, model.error == nil else {
            fail(model.error ?? "Quit shortcut conflicts with another command")
        }
        model.load { [weak self] result in
            guard let self else { return }
            guard case .success = result, let row = model.binding(command: "quit"), row.key == self.binding.key,
                  row.customized, !row.conflicting, let item = self.quitItem,
                  item.keyEquivalent == (self.binding == .rebound ? "K" : ""),
                  item.keyEquivalentModifierMask == (self.binding == .rebound ? .command : []) else {
                fail("Saved Quit binding or menu equivalent did not match")
            }
            self.steps.append(.saved)
        }
    }

    private func keyEvent(_ step: Step, _ window: NSWindow) -> NSEvent? {
        let input: (String, UInt16, NSEvent.ModifierFlags)
        switch step {
        case .oldKey: input = ("q", 12, .command)
        case .shortcut, .repeatKey: input = ("K", 40, [.command, .shift])
        case .escape: input = ("\u{1b}", 53, [])
        case .enter: input = ("\r", 36, [])
        default: return nil
        }
        return NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: input.2,
                                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                context: nil, characters: input.0, charactersIgnoringModifiers: input.0,
                                isARepeat: step == .repeatKey, keyCode: input.1)
    }

    func send(_ step: Step, to window: NSWindow) {
        guard NSApp.isActive, window.isKeyWindow, let event = keyEvent(step, window) else {
            fail("Cannot send \(step.rawValue) \(state)")
        }
        steps.append(step)
        if NSApp.modalWindow === window {
            waitingForPanelKey = true
            NSApp.postEvent(event, atStart: true)
        } else {
            NSApp.sendEvent(event)
        }
    }

    var state: String {
        let item = quitItem
        return "binding=\(binding.rawValue) step=\(steps.last?.rawValue ?? "none") accepted=\(paths.count) " +
            "active=\(NSApp.isActive) host=\(hostWindow?.windowNumber ?? -1) key=\(NSApp.keyWindow?.windowNumber ?? -1) " +
            "isKey=\(hostWindow?.isKeyWindow == true) enabled=\(item?.isEnabled == true) " +
            "equivalent=\(String(reflecting: item?.keyEquivalent)) action=\(String(describing: item?.action)) " +
            "opening=\(openingItem != nil) pending=\(String(describing: pendingPath)) events=\(events.map(\.rawValue))"
    }

    func ready(_ window: NSWindow) -> Bool {
        hostWindow = window
        guard NSApp.isActive, NSApp.modalWindow == nil else { return false }
        if !window.isKeyWindow { window.makeKeyAndOrderFront(nil) }
        guard window.isKeyWindow else { return false }
        guard let menu = quitItem?.menu else { fail("Missing Quit menu \(state)") }
        menu.update()
        return window.isKeyWindow && quitItem?.isEnabled == true
    }

    @objc private func menuAction(_ notification: Notification) {
        guard let item = notification.userInfo?["MenuItem"] as? NSMenuItem, item === openingItem else {
            fail("Unexpected menu item at \(notification.name.rawValue) \(state)")
        }
        if notification.name == NSMenu.didSendActionNotification {
            events.append(.didSend)
        } else if let event = ScreenQuitPath.Event(action: item.action) {
            events.append(event)
        } else {
            fail("Unexpected Quit action \(state)")
        }
    }

    func deferred(origin: QuitConfirmation.Origin) {
        guard let item = openingItem, item === quitItem, let event = ScreenQuitPath.Event(origin: origin) else {
            fail("Unexpected Quit confirmation origin=\(origin) \(state)")
        }
        events.append(event)
    }

    func open(_ window: NSWindow) {
        guard openingItem == nil, pendingPath == nil else { fail("Overlapping Quit attempts \(state)") }
        guard let item = quitItem, let menu = item.menu, item.action == #selector(NSApplication.terminate(_:)) else {
            fail("Missing Quit item, menu or terminate action \(state)")
        }
        guard NSApp.isActive, window.isKeyWindow, item.isEnabled else { fail("Lost Quit readiness \(state)") }
        openingItem = item
        events = []
        let center = NotificationCenter.default
        for name in [NSMenu.willSendActionNotification, NSMenu.didSendActionNotification] {
            center.addObserver(self, selector: #selector(menuAction), name: name, object: menu)
        }
        if binding == .rebound {
            send(.shortcut, to: window)
        } else {
            guard item.keyEquivalent.isEmpty else { fail("Unbound Quit has a shortcut \(state)") }
            steps.append(.menu)
            menu.performActionForItem(at: menu.index(of: item))
        }
    }

    func panelReadBinding() {
        waitingForPanelKey = false
    }

    func inspect(_ panel: NSPanel, cancel: Bool, ready: @escaping @MainActor () -> Bool) {
        guard let step = steps.last, let path = ScreenQuitPath(step: step, events: events) else {
            fail("Invalid Quit dispatch sequence \(state)")
        }
        NotificationCenter.default.removeObserver(self)
        dispatches.append(events.map(\.rawValue))
        pendingPath = path
        openingItem = nil
        steps.append(.panel)
        var keys: [Step] = cancel ? [.escape] : binding == .rebound ? [.oldKey, .repeatKey, .shortcut] : [.oldKey, .enter]
        func advance() {
            guard NSApp.modalWindow === panel, ready() else { fail("Quit advanced before confirmation \(state)") }
            if !waitingForPanelKey { send(keys.removeFirst(), to: panel) }
            if !keys.isEmpty {
                let timer = Timer(timeInterval: 0.05, repeats: false) { _ in
                    MainActor.assumeIsolated { advance() }
                }
                RunLoop.main.add(timer, forMode: .modalPanel)
            }
        }
        advance()
    }

    func completed(accepted: Bool) {
        guard !waitingForPanelKey else { fail("Quit panel did not receive the key \(state)") }
        guard let pendingPath else { fail("Quit confirmation has no entry point \(state)") }
        if accepted { paths.append(pendingPath) }
        self.pendingPath = nil
        steps.append(accepted ? .accepted : .cancelled)
    }
}
