import AppKit
import Testing
@testable import AraratUI

@Test @MainActor
func peekBarTraversesVisibleButtonsAndPressesOnce() throws {
    _ = NSApplication.shared
    let previous = URLFieldButton.fullKeyboardAccess
    defer { URLFieldButton.fullKeyboardAccess = previous }
    URLFieldButton.fullKeyboardAccess = { true }
    let frame = NSRect(x: 0, y: 0, width: 640, height: 36)
    let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
    window.isReleasedWhenClosed = false
    defer { window.close() }
    let bar = PeekBarView(frame: frame)
    window.contentView = bar
    let buttons = [bar.back, bar.forward, bar.promote, bar.close]
    for (button, name) in zip(buttons, ["Back", "Forward", "Open as Tab", "Close Peek"]) {
        let cell = try #require(NSAccessibility.unignoredDescendant(of: button) as? NSButtonCell)
        #expect(cell.accessibilityRole() == .button)
        #expect(button.accessibilityLabel() == name)
    }
    var actions: [String] = []
    bar.onBack = { actions.append("back") }
    bar.onForward = { actions.append("forward") }
    bar.onPromote = { actions.append("open") }
    bar.onDismiss = { actions.append("close") }
    var exits: [Bool] = []
    func tab(reverse: Bool = false) throws {
        let event = try #require(NSEvent.keyEvent(with: .keyDown, location: .zero,
            modifierFlags: reverse ? [.shift] : [], timestamp: 0, windowNumber: window.windowNumber,
            context: nil, characters: "\t", charactersIgnoringModifiers: "\t", isARepeat: false, keyCode: 48))
        try #require(bar.handleTab(event) { exits.append($0); return true })
    }

    try #require(bar.moveFocus(from: nil, reverse: false))
    for button in buttons {
        try #require(window.firstResponder === button)
        for (type, repeated) in [(NSEvent.EventType.keyDown, false), (.keyDown, true), (.keyUp, false)] {
            let event = try #require(NSEvent.keyEvent(with: type, location: .zero, modifierFlags: [],
                timestamp: 0, windowNumber: window.windowNumber, context: nil, characters: " ",
                charactersIgnoringModifiers: " ", isARepeat: repeated, keyCode: 49))
            window.sendEvent(event)
        }
        try tab()
    }
    #expect(actions == ["back", "forward", "open", "close"])
    #expect(exits == [false])
    try #require(bar.moveFocus(from: nil, reverse: true))
    for button in buttons.reversed() {
        try #require(window.firstResponder === button)
        try tab(reverse: true)
    }
    #expect(exits == [false, true])
    bar.back.isEnabled = false
    bar.forward.isHidden = true
    try #require(bar.moveFocus(from: nil, reverse: false))
    #expect(window.firstResponder === bar.promote)
    try tab(reverse: true)
    #expect(exits == [false, true, true])
    URLFieldButton.fullKeyboardAccess = { false }
    #expect(!bar.moveFocus(from: nil, reverse: true))
    #expect(window.firstResponder === bar.promote)
}
