import AppKit
import AraratEngineAPI
import AraratKit
import QuartzCore

private final class PeekCloseButton: NSButton {
    override var acceptsFirstResponder: Bool { true }
}

@MainActor
final class PeekCard: NSView {
    private let card = NSView()
    private let clippingView = NSView()
    private let bar = NSView()
    private let page = NSView()
    private let hint = NSTextField(labelWithString: "Open as Tab to use this")
    private let address = NSTextField(labelWithString: "")
    private let back = NSButton()
    private let forward = NSButton()
    private let promote = NSButton(title: "Open as Tab", target: nil, action: nil)
    private let close = PeekCloseButton()
    private var failure: PageFailureView?
    private weak var nativePage: NSView?
    private var web: (any ARPeekAPI)?
    var veilColor: NSColor? {
        didSet { if oldValue != veilColor { updateColors() } }
    }
    var onDismiss: (() -> Void)?
    var onPromote: (() -> Void)?
    var reduceOpeningMotion: () -> Bool = { NSWorkspace.shared.accessibilityDisplayShouldReduceMotion }

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        card.wantsLayer = true
        card.layer?.shadowOpacity = 0.26
        card.layer?.shadowRadius = 12
        card.layer?.shadowOffset = NSSize(width: 0, height: -4)
        clippingView.wantsLayer = true
        clippingView.layer?.cornerRadius = 8
        clippingView.layer?.masksToBounds = true
        addSubview(card)
        card.addSubview(clippingView)
        clippingView.addSubview(page)
        clippingView.addSubview(bar)
        clippingView.addSubview(hint)
        hint.font = .systemFont(ofSize: NSFont.smallSystemFontSize)
        hint.alignment = .center
        hint.lineBreakMode = .byTruncatingTail
        hint.isHidden = true
        for (button, symbol, label, action) in [
            (back, "chevron.left", "Back", #selector(goBack)),
            (forward, "chevron.right", "Forward", #selector(goForward)),
            (close, "xmark", "Close Peek", #selector(dismiss)),
        ] {
            button.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
            button.imagePosition = .imageOnly
            button.isBordered = false
            button.target = self
            button.action = action
            button.toolTip = label
            button.setAccessibilityLabel(label)
            bar.addSubview(button)
        }
        close.identifier = NSUserInterfaceItemIdentifier("peek-close")
        promote.identifier = NSUserInterfaceItemIdentifier("peek-open-as-tab")
        promote.bezelStyle = .rounded
        promote.controlSize = .small
        promote.target = self
        promote.action = #selector(openAsTab)
        bar.addSubview(promote)
        address.lineBreakMode = .byTruncatingMiddle
        address.setAccessibilityLabel("Preview address")
        address.font = .systemFont(ofSize: 12)
        bar.addSubview(address)
        updateColors()
    }

    required init?(coder: NSCoder) { nil }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        updateColors()
    }

    private func updateColors() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = (veilColor ?? .windowBackgroundColor).withAlphaComponent(0.72).cgColor
            clippingView.layer?.backgroundColor = NSColor.windowBackgroundColor.cgColor
        }
    }

    func display(_ preview: (any ARPeekAPI)?) {
        if (web as AnyObject?) !== (preview as AnyObject?) {
            failure?.uncover(restoreFocus: false)
            failure?.removeFromSuperview()
            failure = nil
            if nativePage?.superview === page { nativePage?.removeFromSuperview() }
            web = preview
            alphaValue = 1
            nativePage = preview?.view
            if let nativePage {
                page.addSubview(nativePage)
                nativePage.isHidden = false
                nativePage.nextKeyView = back
                back.nextKeyView = forward
                forward.nextKeyView = promote
                promote.nextKeyView = close
                close.nextKeyView = nativePage
            }
        }
        hint.isHidden = preview?.showsOpenAsTabHint != true
        guard let web else { return }
        address.stringValue = web.url
        address.toolTip = web.url
        back.isEnabled = web.canGoBack
        forward.isEnabled = web.canGoForward
        if web.failed {
            if failure == nil {
                let failure = PageFailureView(frame: page.bounds)
                failure.onReload = { [weak self] in self?.web?.reload() }
                failure.onClose = { [weak self] in self?.dismiss() }
                failure.update(crashed: true, error: 0, host: URL(string: web.url)?.host ?? "", archive: false)
                page.addSubview(failure)
                self.failure = failure
            }
            failure?.cover(nativePage, focus: window?.isKeyWindow == true) { [weak self] in self?.web?.focus() }
        } else if !web.failed {
            failure?.uncover(restoreFocus: true)
            failure?.removeFromSuperview()
            failure = nil
        }
        needsLayout = true
    }

    func animateOpen(at point: NSPoint?) {
        guard !reduceOpeningMotion() else { return }
        let animation = CABasicAnimation(keyPath: point == nil ? "opacity" : "transform")
        if let point {
            let offset = NSPoint(x: point.x - card.frame.midX, y: point.y - card.frame.midY)
            let translation = CATransform3DMakeTranslation(offset.x, offset.y, 0)
            animation.fromValue = NSValue(caTransform3D: CATransform3DScale(translation, 0.08, 0.08, 1))
            animation.toValue = NSValue(caTransform3D: CATransform3DIdentity)
        } else {
            animation.fromValue = 0
            animation.toValue = 1
        }
        animation.duration = 0.205
        animation.timingFunction = CAMediaTimingFunction(name: .easeOut)
        card.layer?.add(animation, forKey: "peek.open")
    }

    var checkOpeningAnimation: Bool? {
        guard card.window != nil, let layer = card.layer else { return nil }
        return layer.animation(forKey: "peek.open") != nil
    }

    func animateDismissal(completion: @escaping @MainActor () -> Void) {
        guard !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion else { completion(); return }
        NSAnimationContext.runAnimationGroup { context in
            context.duration = 0.16
            context.timingFunction = CAMediaTimingFunction(name: .easeOut)
            animator().alphaValue = 0
        } completionHandler: {
            MainActor.assumeIsolated { completion() }
        }
    }

    func focusCloseForLoading() -> Bool { window?.makeFirstResponder(close) == true }
    var closeHasFocus: Bool { window?.firstResponder === close }

    override func layout() {
        super.layout()
        let width = max(0, min(bounds.width - 24, max(360, bounds.width * 0.8)))
        card.frame = NSRect(x: bounds.midX - width / 2, y: 12,
                            width: width, height: max(0, bounds.height - 24))
        clippingView.frame = card.bounds
        card.layer?.shadowPath = CGPath(roundedRect: card.bounds, cornerWidth: 8, cornerHeight: 8, transform: nil)
        bar.frame = NSRect(x: 0, y: max(0, card.bounds.height - 32), width: width, height: 32)
        let hintHeight: CGFloat = hint.isHidden ? 0 : 22
        let pageHeight = max(0, bar.frame.minY - hintHeight)
        hint.frame = NSRect(x: 8, y: pageHeight + 4, width: max(0, width - 16), height: 16)
        page.frame = NSRect(x: 0, y: 0, width: width, height: pageHeight)
        if nativePage?.superview === page { nativePage?.frame = page.bounds }
        failure?.frame = page.bounds
        back.frame = NSRect(x: 6, y: 2, width: 27, height: 28)
        forward.frame = NSRect(x: 33, y: 2, width: 27, height: 28)
        close.frame = NSRect(x: width - 33, y: 2, width: 27, height: 28)
        promote.frame = NSRect(x: close.frame.minX - 104, y: 4, width: 100, height: 24)
        address.frame = NSRect(x: 67, y: 8, width: max(0, promote.frame.minX - 74), height: 16)
    }

    override func mouseDown(with event: NSEvent) {
        if !card.frame.contains(convert(event.locationInWindow, from: nil)) { dismiss() }
    }

    func containsFocus(in window: NSWindow) -> Bool {
        guard let responder = window.firstResponder as? NSView else { return false }
        return responder.isDescendant(of: self)
    }

    @objc private func goBack() { web?.goBack() }
    @objc private func goForward() { web?.goForward() }
    @objc private func openAsTab() { onPromote?() }
    @objc private func dismiss() { onDismiss?() }

    var checkShowsHint: Bool { !hint.isHidden && hint.window != nil }
    var checkOpenAsTabButton: NSButton { promote }
}
