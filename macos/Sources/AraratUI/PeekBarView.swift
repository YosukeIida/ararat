import AppKit

private final class PeekAddress: NSTextField {
    override func accessibilityValue() -> String? { toolTip }
}

@MainActor
package final class PeekBarView: NSView, KeyboardNavigableBar {
    package let address: NSTextField = PeekAddress(labelWithString: "")
    package let back = PageOverlayButton(frame: .zero)
    package let forward = PageOverlayButton(frame: .zero)
    package let promote = PageOverlayButton(frame: .zero)
    package let close = PageOverlayButton(frame: .zero)
    package var onBack: (() -> Void)?
    package var onForward: (() -> Void)?
    package var onPromote: (() -> Void)?
    package var onDismiss: (() -> Void)?

    package override init(frame: NSRect) {
        super.init(frame: frame)
        for (button, symbol, label, action) in [
            (back, "chevron.left", "Back", #selector(goBack)),
            (forward, "chevron.right", "Forward", #selector(goForward)),
            (close, "xmark", "Close Peek", #selector(dismiss)),
        ] {
            button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)?
                .withSymbolConfiguration(.init(pointSize: 13, weight: .medium))
            button.imagePosition = .imageOnly
            button.target = self
            button.action = action
            button.toolTip = label
            button.setAccessibilityLabel(label)
            addSubview(button)
        }
        close.identifier = NSUserInterfaceItemIdentifier("peek-close")
        promote.identifier = NSUserInterfaceItemIdentifier("peek-open-as-tab")
        close.takesInitialFocus = true
        promote.title = "Open as Tab"
        promote.shortcut = "⌘O"
        promote.toolTip = "Open as Tab (⌘O)"
        promote.setAccessibilityLabel("Open as Tab")
        promote.setAccessibilityHelp("⌘O")
        promote.target = self
        promote.action = #selector(openAsTab)
        addSubview(promote)
        address.setAccessibilityLabel("Preview address")
        address.font = .systemFont(ofSize: 13)
        addSubview(address)
    }

    required init?(coder: NSCoder) { nil }

    package override func layout() {
        super.layout()
        let width = bounds.width
        back.frame = NSRect(x: 6, y: 4, width: 28, height: 28)
        forward.frame = NSRect(x: 38, y: 4, width: 28, height: 28)
        close.frame = NSRect(x: width - 34, y: 4, width: 28, height: 28)
        let buttonWidth = promote.labelWidth
        promote.frame = NSRect(x: close.frame.minX - 4 - buttonWidth, y: 4, width: buttonWidth, height: 28)
        address.frame = NSRect(x: 96, y: 9, width: max(0, promote.frame.minX - 106), height: 18)
    }

    package var focusButtons: [NSButton] { [back, forward, promote, close] }

    @objc private func goBack() { onBack?() }
    @objc private func goForward() { onForward?() }
    @objc private func openAsTab() { onPromote?() }
    @objc private func dismiss() { onDismiss?() }
}
