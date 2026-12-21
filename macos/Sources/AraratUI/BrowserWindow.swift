import AppKit
import AraratKit

@MainActor
public final class BrowserWindow: NSWindow {
    weak var sidebarLights: SidebarWindowButtons?

    override public init(contentRect: NSRect, styleMask: NSWindow.StyleMask, backing: NSWindow.BackingStoreType, defer flag: Bool) {
        super.init(contentRect: contentRect, styleMask: styleMask, backing: backing, defer: flag)
        isRestorable = false
    }

    override public func performKeyEquivalent(with event: NSEvent) -> Bool {
        // A table command rebound without Command yields to one of our text fields: the key is
        // claimed here (AppKit's menu pass would sink or fire it) and typed into the field.
        if let host = delegate as? MenuCommandHost, WorkspaceCommands.yieldsToOwnField(host.menuCommandBindings, event: event, in: self) {
            firstResponder?.keyDown(with: event)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }
    override public func update() {
        super.update()
        // Don't rely on layout invalidation: title changes can re-tile during update.
        layoutIfNeeded()
    }

    override public func layoutIfNeeded() {
        super.layoutIfNeeded()
        WindowChrome.layout(window: self, lights: sidebarLights)
    }
}

@MainActor
enum WindowChrome {
    static let types: [NSWindow.ButtonType] = [.closeButton, .miniaturizeButton, .zoomButton]
    static let leading: CGFloat = 12.5
    static let pitch: CGFloat = 23

    static func buttonFrames(windowHeight: CGFloat, centerFromTop: CGFloat = 23.5) -> [NSRect] {
        types.indices.map { index in
            NSRect(x: leading + CGFloat(index) * pitch, y: windowHeight - centerFromTop - 7, width: 14, height: 14)
        }
    }

    static func button(at point: NSPoint, in view: NSView) -> NSButton? {
        let local = view.convert(point, from: view.superview)
        if !view.isHiddenOrHasHiddenAncestor, view.bounds.contains(local), let window = view.window {
            for type in types {
                guard let button = window.standardWindowButton(type), button.window === window,
                      !button.isHiddenOrHasHiddenAncestor else { continue }
                if view.convert(button.bounds, from: button).contains(local) { return button }
            }
        }
        return nil
    }

    static func pressButton(with event: NSEvent, in view: NSView) -> Bool {
        guard let parent = view.superview,
              let button = button(at: parent.convert(event.locationInWindow, from: nil), in: view) else { return false }
        if button.isEnabled { button.mouseDown(with: event) }
        return true
    }

    static func layout(window: NSWindow, lights: SidebarWindowButtons?, centerFromTop: CGFloat = 23.5) {
        let fullScreen = window.styleMask.contains(.fullScreen)
        lights?.isHidden = fullScreen || lights?.sidebarHidden == true
        let host = window.standardWindowButton(.closeButton)?.window ?? window
        let frames = buttonFrames(windowHeight: host.frame.height, centerFromTop: centerFromTop)
        for (type, target) in zip(types, frames) {
            guard let button = window.standardWindowButton(type), let parent = button.superview else { continue }
            // Keep the standard buttons at full alpha, hidden while the sidebar's lights stand in.
            if button.alphaValue != 1 { button.alphaValue = 1 }
            let hidden = !fullScreen && lights != nil
            if button.isHidden != hidden { button.isHidden = hidden }
            if !fullScreen {
                let frame = parent.convert(target, from: nil)
                if button.frame != frame { button.frame = frame }
            }
        }
    }
}
