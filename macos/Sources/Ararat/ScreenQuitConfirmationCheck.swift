import AppKit
import AraratKit
import AraratUI

enum ScreenQuitPath: String {
    case chromium, menu

    init?(step: ScreenQuitBinding.Step?, menuDispatch: Bool, origin: QuitConfirmation.Origin) {
        guard origin == .other || origin == .menuKeyboard else { return nil }
        switch (step, menuDispatch) {
        case (.shortcut, false): self = .chromium
        case (.shortcut, true), (.menu, true): self = .menu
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
    private var menuDispatch = false
    private var pendingPath: ScreenQuitPath?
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
            fail("Quit check has no active key window or event")
        }
        steps.append(step)
        if NSApp.modalWindow === window {
            waitingForPanelKey = true
            NSApp.postEvent(event, atStart: true)
        } else {
            NSApp.sendEvent(event)
        }
    }

    @objc private func menuWillSend(_ notification: Notification) {
        guard !menuDispatch, let item = notification.userInfo?["MenuItem"] as? NSMenuItem,
              item === openingItem else { fail("Unexpected Quit menu dispatch") }
        menuDispatch = true
    }

    @objc private func menuDidSend(_ notification: Notification) {
        fail("Menu dispatch ended without a Quit confirmation")
    }

    func deferred(origin: QuitConfirmation.Origin) {
        guard let item = openingItem, item === quitItem,
              let path = ScreenQuitPath(step: steps.last, menuDispatch: menuDispatch, origin: origin) else {
            fail("Missing Quit dispatch")
        }
        NotificationCenter.default.removeObserver(self)
        pendingPath = path
        openingItem = nil
    }

    func open(_ window: NSWindow) {
        guard openingItem == nil, pendingPath == nil, let item = quitItem, let menu = item.menu,
              item.action == #selector(NSApplication.terminate(_:)) else { fail("Quit menu item unavailable") }
        openingItem = item
        menuDispatch = false
        let center = NotificationCenter.default
        center.addObserver(self, selector: #selector(menuWillSend), name: NSMenu.willSendActionNotification, object: menu)
        center.addObserver(self, selector: #selector(menuDidSend), name: NSMenu.didSendActionNotification, object: menu)
        if binding == .rebound {
            send(.shortcut, to: window)
        } else {
            guard window.isKeyWindow, item.isEnabled, item.keyEquivalent.isEmpty else { fail("Quit menu item unavailable") }
            steps.append(.menu)
            menu.performActionForItem(at: menu.index(of: item))
        }
    }

    func panelReadBinding() {
        waitingForPanelKey = false
    }

    func inspect(_ panel: NSPanel, cancel: Bool, ready: @escaping @MainActor () -> Bool) {
        steps.append(.panel)
        var keys: [Step] = cancel ? [.escape] : binding == .rebound ? [.oldKey, .repeatKey, .shortcut] : [.oldKey, .enter]
        func advance() {
            guard NSApp.modalWindow === panel, ready() else { fail("Quit advanced before confirmation") }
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
        guard !waitingForPanelKey else { fail("Quit panel did not receive the key") }
        guard let pendingPath else { fail("Quit confirmation has no entry point") }
        if accepted { paths.append(pendingPath) }
        self.pendingPath = nil
        steps.append(accepted ? .accepted : .cancelled)
    }
}
