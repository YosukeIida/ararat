import AppKit

private final class FailurePrimaryButton: NSButton {
    override var acceptsFirstResponder: Bool { true }
}

public final class PageFailureView: NSView {
    private static let sadWindow: NSImage = {
        let image = NSImage(size: NSSize(width: 44, height: 44), flipped: true) { _ in
            NSGraphicsContext.saveGraphicsState()
            defer { NSGraphicsContext.restoreGraphicsState() }
            let transform = NSAffineTransform()
            transform.scale(by: 2.75)
            transform.concat()
            NSColor.black.set()
            let outline = NSBezierPath(roundedRect: NSRect(x: 1.6, y: 3, width: 12.8, height: 10.4), xRadius: 2, yRadius: 2)
            outline.move(to: NSPoint(x: 1.6, y: 6))
            outline.line(to: NSPoint(x: 14.4, y: 6))
            outline.move(to: NSPoint(x: 6, y: 11.4))
            outline.curve(to: NSPoint(x: 10, y: 11.4), controlPoint1: NSPoint(x: 7.2, y: 10.4), controlPoint2: NSPoint(x: 8.8, y: 10.4))
            outline.lineWidth = 1.1
            outline.lineCapStyle = .round
            outline.stroke()
            let eyeRadius: CGFloat = 0.85
            for x: CGFloat in [6, 10] {
                NSBezierPath(ovalIn: NSRect(x: x - eyeRadius, y: 8.6 - eyeRadius, width: 2 * eyeRadius, height: 2 * eyeRadius)).fill()
            }
            return true
        }
        image.isTemplate = true
        return image
    }()

    private let image = NSImageView()
    private let heading = NSTextField(labelWithString: "")
    private let message = NSTextField(wrappingLabelWithString: "")
    private let code = NSTextField(labelWithString: "")
    private let primary = FailurePrimaryButton(title: "", target: nil, action: nil)
    private let secondary = NSButton(title: "", target: nil, action: nil)
    public var onReload: (() -> Void)?
    public var onClose: (() -> Void)?
    public var accent = SpaceAccent.teal {
        didSet {
            guard oldValue != accent else { return }
            primary.bezelColor = accent
            setPrimaryTitle(primary.title)
        }
    }
    private weak var coveredPage: NSView?
    private var isCovering = false
    private var isFocusedPane = false
    private var pageWasHiddenFromAccessibility = false
    private var pageWasAccessibilityElement = false
    private var restorePageFocus: (() -> Void)?
    private var wasFocusedWhenDetached = false

    public override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        image.symbolConfiguration = NSImage.SymbolConfiguration(pointSize: 44, weight: .light)
        image.contentTintColor = .secondaryLabelColor
        heading.font = .systemFont(ofSize: 20, weight: .semibold)
        heading.alignment = .center
        heading.setAccessibilityRole(NSAccessibility.Role(rawValue: "AXHeading"))
        message.font = .systemFont(ofSize: 13)
        message.textColor = .secondaryLabelColor
        message.alignment = .center
        code.font = .monospacedSystemFont(ofSize: 11, weight: .regular)
        code.textColor = .tertiaryLabelColor
        primary.bezelStyle = .rounded
        primary.bezelColor = accent
        primary.target = self
        primary.action = #selector(reload)
        primary.keyEquivalent = "\r"
        secondary.bezelStyle = .rounded
        secondary.target = self
        secondary.action = #selector(close)
        let buttons = NSStackView(views: [primary, secondary])
        buttons.orientation = .horizontal
        buttons.spacing = 8
        let content = NSStackView(views: [image, heading, message, buttons, code])
        content.orientation = .vertical
        content.alignment = .centerX
        content.spacing = 10
        content.translatesAutoresizingMaskIntoConstraints = false
        addSubview(content)
        NSLayoutConstraint.activate([
            content.centerXAnchor.constraint(equalTo: centerXAnchor),
            content.centerYAnchor.constraint(equalTo: centerYAnchor),
            content.leadingAnchor.constraint(greaterThanOrEqualTo: leadingAnchor, constant: 16),
            content.trailingAnchor.constraint(lessThanOrEqualTo: trailingAnchor, constant: -16),
            message.widthAnchor.constraint(lessThanOrEqualToConstant: 420),
        ])
    }

    public required init?(coder: NSCoder) { fatalError("init(coder:) is not used") }

    public override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
    }

    public override func viewWillMove(toWindow newWindow: NSWindow?) {
        if newWindow == nil {
            wasFocusedWhenDetached = (window?.firstResponder as? NSView).map { $0 === self || $0.isDescendant(of: self) } ?? false
        }
        super.viewWillMove(toWindow: newWindow)
    }

    public func cover(_ page: NSView?, focus: Bool, restoreFocus: @escaping () -> Void) {
        let newlyFocused = focus && !isFocusedPane
        let restoreDetachedFocus = focus && wasFocusedWhenDetached
        isFocusedPane = focus
        primary.keyEquivalent = focus ? "\r" : ""
        if !isCovering || coveredPage !== page {
            uncover(restoreFocus: false)
            isCovering = true
            isFocusedPane = focus
            primary.keyEquivalent = focus ? "\r" : ""
            coveredPage = page
            if let page {
                pageWasHiddenFromAccessibility = page.isAccessibilityHidden()
                pageWasAccessibilityElement = page.isAccessibilityElement()
                page.setAccessibilityElement(true)
                page.setAccessibilityHidden(true)
            }
            self.restorePageFocus = restoreFocus
            if focus { window?.makeFirstResponder(primary) }
        } else if newlyFocused || restoreDetachedFocus {
            window?.makeFirstResponder(primary)
        }
        if window != nil { wasFocusedWhenDetached = false }
    }

    public func uncover(restoreFocus: Bool) {
        let focused = wasFocusedWhenDetached || ((window?.firstResponder as? NSView).map { $0 === self || $0.isDescendant(of: self) } ?? false)
        coveredPage?.setAccessibilityHidden(pageWasHiddenFromAccessibility)
        coveredPage?.setAccessibilityElement(pageWasAccessibilityElement)
        coveredPage = nil
        isCovering = false
        isFocusedPane = false
        wasFocusedWhenDetached = false
        if restoreFocus && focused { restorePageFocus?() }
        restorePageFocus = nil
    }

    public func update(crashed: Bool, error: Int, host: String, archive: Bool) {
        let host = host.isEmpty ? "this page" : host
        image.image = crashed ? Self.sadWindow : NSImage(systemSymbolName: "wifi.slash", accessibilityDescription: nil)
        heading.stringValue = crashed ? "This page crashed" : (error == -106 ? "You’re offline" : "This site can’t be reached")
        message.stringValue = crashed
            ? "Something went wrong while showing \(host). Reloading usually brings it back."
            : "Ararat can’t reach \(host). Check your network connection and try again."
        setPrimaryTitle(crashed ? "Reload" : "Try Again")
        secondary.title = archive ? "Archive Tab" : "Close Tab"
        secondary.isHidden = !crashed
        code.stringValue = error == -106 ? "ERR_INTERNET_DISCONNECTED" : (error == -137 ? "ERR_NAME_RESOLUTION_FAILED" : "ERR_NAME_NOT_RESOLVED")
        code.isHidden = crashed
    }

    private func setPrimaryTitle(_ title: String) {
        // contentTintColor only applies to borderless buttons.
        let paragraph = NSMutableParagraphStyle()
        paragraph.alignment = .center
        primary.attributedTitle = NSAttributedString(string: title, attributes: [
            .foregroundColor: SpaceAccent.foreground(on: accent),
            .font: NSFont.systemFont(ofSize: NSFont.systemFontSize),
            .paragraphStyle: paragraph,
        ])
    }

    @objc private func reload() { onReload?() }
    @objc private func close() { onClose?() }

    public var checkState: [String: Any] {
        ["heading": heading.stringValue, "primary": primary.title,
         "secondary": secondary.isHidden ? "" : secondary.title, "code": code.isHidden ? "" : code.stringValue]
    }

    func checkScreenTarget(for button: NSButton) -> (window: NSWindow, point: NSPoint, hit: NSView?)? {
        guard let window, window.isKeyWindow else { return nil }
        window.layoutIfNeeded()
        guard button.window === window, let root = window.contentView else { return nil }
        let point = button.convert(NSPoint(x: button.bounds.midX, y: button.bounds.midY), to: nil)
        let hit = root.hitTest(root.superview?.convert(point, from: nil) ?? point)
        return (window, point, hit)
    }

    func checkPress(secondary: Bool, screen: Bool, recordHit: ([String: Any]) -> Void) -> Bool {
        let button = secondary ? self.secondary : primary
        guard !button.isHidden else { return false }
        if !screen { button.performClick(nil); return true }
        guard let target = checkScreenTarget(for: button) else { return false }
        recordHit(["window_point": NSStringFromPoint(target.point), "button": button.title,
                   "hit_view": target.hit.map { NSStringFromClass(type(of: $0)) } as Any? ?? NSNull(),
                   "hit_button": target.hit?.isDescendant(of: button) == true,
                   "card_subviews": superview?.subviews.map { NSStringFromClass(type(of: $0)) } ?? []])
        func mouse(_ type: NSEvent.EventType) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: target.point, modifierFlags: [],
                timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: target.window.windowNumber,
                context: nil, eventNumber: 0, clickCount: 1, pressure: type == .leftMouseDown ? 1 : 0)
        }
        guard let down = mouse(.leftMouseDown), let up = mouse(.leftMouseUp) else { return false }
        NSApp.postEvent(down, atStart: false)
        NSApp.postEvent(up, atStart: false)
        return true
    }
}
