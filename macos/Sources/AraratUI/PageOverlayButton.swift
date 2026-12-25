import AppKit

@MainActor
package struct PageOverlayColors {
    let dark: Bool

    package init(_ appearance: NSAppearance) {
        dark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
    }

    private func ink(_ rgb: Int) -> NSColor {
        NSColor(srgbRed: CGFloat(rgb >> 16) / 255, green: CGFloat(rgb >> 8 & 255) / 255,
                blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }

    package var veil: NSColor { LittleWindowMetrics.barBackground.withAlphaComponent(dark ? 0.56 : 0.28) }
    package var surface: NSColor { dark ? LittleWindowMetrics.barBackground : ink(0xffffff) }
    package var text: NSColor { dark ? LittleWindowMetrics.barText : LittleWindowMetrics.barBackground }
    package var secondary: NSColor { ink(dark ? 0xb9b9bd : 0x58585d) }
    package var edge: NSColor { text.withAlphaComponent(dark ? 0.34 : 0.24) }
    package var accent: NSColor { ink(dark ? 0x5aa7e8 : 0x3478f6) }
    package var warning: NSColor { ink(dark ? 0xff8a80 : 0xb3261e) }

    func fill(pressed: Bool, hovered: Bool) -> NSColor {
        let alpha: CGFloat = dark ? (pressed ? 0.30 : hovered ? 0.20 : 0.12)
                                  : (pressed ? 0.20 : hovered ? 0.12 : 0.07)
        return (dark ? NSColor.white : .black).withAlphaComponent(alpha)
    }
}

@MainActor
package final class PageOverlayButton: SpacePressButton {
    private let focus = CALayer()
    private var hover: NSTrackingArea?
    private var inside = false { didSet { needsDisplay = true } }
    package var shortcut = ""
    package var takesInitialFocus = false
    override var handlesSpace: Bool { superview is PeekBarView && URLFieldButton.fullKeyboardAccess() }

    package override var acceptsFirstResponder: Bool {
        if takesInitialFocus { return true }
        guard handlesSpace else { return super.acceptsFirstResponder }
        return isEnabled && !refusesFirstResponder && NSApp.currentEvent?.type != .leftMouseDown
    }

    package override init(frame: NSRect) {
        super.init(frame: frame)
        isBordered = false
        focusRingType = .none
        wantsLayer = true
        layer?.masksToBounds = false
        focus.borderWidth = 2
        focus.isHidden = true
        layer?.addSublayer(focus)
    }

    required init?(coder: NSCoder) { nil }

    package override func updateTrackingAreas() {
        super.updateTrackingAreas()
        if let hover { removeTrackingArea(hover) }
        let area = NSTrackingArea(rect: .zero, options: [.activeAlways, .inVisibleRect, .mouseEnteredAndExited],
                                  owner: self, userInfo: nil)
        addTrackingArea(area)
        hover = area
    }

    package override func mouseEntered(with event: NSEvent) { inside = true }
    package override func mouseExited(with event: NSEvent) { inside = false }

    private func resetPointerState() {
        focus.isHidden = true
        inside = false
        highlight(false)
    }

    package override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil { resetPointerState() }
    }

    package override func viewDidHide() {
        super.viewDidHide()
        resetPointerState()
    }

    package override func becomeFirstResponder() -> Bool {
        guard super.becomeFirstResponder() else { return false }
        focus.isHidden = false
        return true
    }

    package override func resignFirstResponder() -> Bool {
        guard super.resignFirstResponder() else { return false }
        focus.isHidden = true
        return true
    }

    private var radius: CGFloat {
        shortcut.isEmpty ? LittleWindowMetrics.buttonRadius : LittleWindowMetrics.openRadius
    }

    package override func layout() {
        super.layout()
        focus.frame = bounds.insetBy(dx: -3, dy: -3)
        focus.cornerRadius = radius + 3
        focus.borderColor = PageOverlayColors(effectiveAppearance).accent.cgColor
    }

    package override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        needsLayout = true
        needsDisplay = true
    }

    private var labels: (NSAttributedString, NSAttributedString) {
        let colors = PageOverlayColors(effectiveAppearance)
        let name = NSAttributedString(string: title, attributes: [
            .font: NSFont.systemFont(ofSize: 12, weight: .medium), .foregroundColor: colors.text])
        let key = NSAttributedString(string: shortcut, attributes: [
            .font: NSFont.systemFont(ofSize: 12), .foregroundColor: inside || isHighlighted ? colors.text : colors.secondary])
        return (name, key)
    }

    package var labelWidth: CGFloat {
        let (name, key) = labels
        return ceil(name.size().width + key.size().width) + 25
    }

    package override func draw(_ dirtyRect: NSRect) {
        let colors = PageOverlayColors(effectiveAppearance)
        let active = isEnabled && (inside || isHighlighted)
        if active || !shortcut.isEmpty {
            colors.fill(pressed: isHighlighted, hovered: inside).setFill()
            NSBezierPath(roundedRect: bounds, xRadius: radius, yRadius: radius).fill()
        }
        if shortcut.isEmpty {
            let tint = isEnabled ? colors.text : colors.text.withAlphaComponent(0.60)
            let config = NSImage.SymbolConfiguration(paletteColors: [tint])
            if let glyph = image?.withSymbolConfiguration(config) {
                let origin = NSPoint(x: bounds.midX - glyph.size.width / 2, y: bounds.midY - glyph.size.height / 2)
                glyph.draw(in: NSRect(origin: origin, size: glyph.size), from: .zero, operation: .sourceOver,
                           fraction: 1, respectFlipped: true, hints: nil)
            }
        } else {
            let (name, key) = labels
            let y = bounds.midY - name.size().height / 2
            name.draw(at: NSPoint(x: 10, y: y))
            key.draw(at: NSPoint(x: 15 + name.size().width, y: y))
        }
    }
}
